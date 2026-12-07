# ADR 0005：SQLite 权威记录与可恢复 Mock Runtime

日期：2026-12-03。状态：已接受（Accepted），适用于 Phase 1 的首个持久化切片。

本文承接 [ADR 0003](0003-scoped-authorization-and-lifecycle-evidence.md) 的领域与授权合同，以及 [ADR 0004](0004-isolated-codex-protocol-acceptance.md) 的取消边界。本文记录设计决策，不代替 [持久化切片验收记录](../PHASE-1-PERSISTENCE-ACCEPTANCE.md)。测试源码存在、数据库可打开和事务可提交，都不等于完整 Phase 1 或真实执行环境已经验收。

## 1. 问题与范围

Phase 0 的 `dispatch_mock` 在内存中验证单 Action 合成闭环。进程退出后，实体、状态历史、Action 消费记录和排队信息不能恢复。只在执行结束后保存快照，会留下执行已经发生、执行意图尚未落盘的窗口。重启后不能据此证明同一动作尚未执行。

本切片将 Agent、Session、Task、Run、Action、生命周期事件、执行意图、队列、资源预留和 Outbox 放入一个 SQLite 权威存储。通过合成 Mock 验证提交、领取、执行、查询、取消、重启恢复和显式核验。每个 Task 仍只有一个 Run 和一个 Action。

本切片不启用真实 Codex Adapter、真实 Provider、远程 Worker、GUI、账号或生产操作；不实现完整 HTTP/SSE 服务、定时器或外部事件投递器。原有内存 dispatcher 保留其 Phase 0 范围，持久入口独立使用 `pap_runtime::durable`。

## 2. 分层与依赖

- `pap-domain` 保持纯领域代码。新增经过验证的历史恢复接口，不依赖数据库或网络。
- `pap-runtime::durable` 定义 `TaskSubmission`、`TaskRecord`、`ClaimTicket`、`Reconciliation`、`TaskStore` 和合成执行入口。存储实现与调用者属于可信 host，不能作为模型工具直接暴露。
- 新增一个有实际实现的 `pap-storage` crate。它依赖领域层和应用层接口，实现 `SqliteStore`。应用层不依赖 SQLite 实现。

本轮采用以下固定依赖：

```toml
rusqlite = { version = "=0.43.0", default-features = false, features = ["bundled"] }
```

初版设计中的 SQLx 是候选选型。本切片使用同步、短生命周期的显式事务，选用 rusqlite 使事务边界与失败路径保持集中，不为尚未实现的异步 Server 引入连接池和额外执行模型。未来接入异步 Server 时，必须隔离阻塞数据库 I/O，不能直接阻塞异步执行线程。是否改用异步驱动，应由实际负载和架构需求决定。

本轮依赖核对记录 `rusqlite 0.43.0` 的许可为 MIT、最低 Rust 版本为 1.89；项目继续固定 Rust 1.100.1。`bundled` 使用随依赖构建的 SQLite。SQLite 官方将其交付代码和文档声明为 public domain。依赖和构建输入仍以 Cargo.lock 为准，保留第三方许可；PAP 自有代码继续采用 GPL-3.0-only。参见 [rusqlite 固定版本文档](https://docs.rs/rusqlite/0.43.0/rusqlite/) 与 [SQLite 版权说明](https://sqlite.org/copyright.html)。

## 3. 数据库与迁移

初始 schema 为 migration 1，通过 `PRAGMA user_version = 1` 记录。空白且版本为 0 的数据库可以初始化。未知版本、版本为 0 但已有业务对象的数据库，均拒绝作为本切片数据库打开。schema 使用外键、唯一约束、检查约束和 STRICT 表。

`StoreLimits` 随数据库保存。重新打开时，调用者传入的配置必须与持久配置一致，不能静默更改既有容量假设。Agent 注册保存身份、名称和安全域；启用状态单独持久化。相同 Agent 的重复注册幂等，不重新启用已停用的 Agent，也不允许用同一个 ID 替换另一份身份配置。

持久文件数据库启用并检查 `journal_mode=WAL`、`synchronous=FULL` 和外键。内存数据库仅用于合成测试，不具备重启持久性。SQLite 官方说明，WAL 模式下 FULL 会在每次事务提交后额外同步 WAL；这是一项耐久性配置，不替代实际文件系统、存储设备和故障注入验收。参见 [SQLite synchronous 文档](https://sqlite.org/pragma.html#pragma_synchronous)。

变更操作使用 `BEGIN IMMEDIATE`。容量统计、状态复核与对应写入属于同一事务，不依赖进程内互斥锁来协调独立连接。SQLite 同时只允许一个写事务；IMMEDIATE 在开始时取得写事务资格，竞争时仍可能返回 `SQLITE_BUSY`。本实现使用有限 busy timeout，并向调用者返回明确失败，不在库内进行无限重试。参见 [SQLite 事务文档](https://sqlite.org/lang_transaction.html)。

读操作在一致的读事务中恢复相关实体。数据库事务不跨越 Mock 执行，避免执行过程长期占有写事务。

## 4. 完整请求幂等与原子提交

`TaskId` 是提交幂等键。相同 ID 只有在完整不可变请求匹配时才返回已有记录。匹配项包括 Agent、Session、Run、Action、Grant、能力与版本、资源、完整 Mock 请求及可信 host 提供的成本估计。同一 ID 配不同内容返回冲突。完成、取消或失败后重复提交，也不能创建第二次尝试。

新任务提交在一个事务内完成实体记录、Task 初始状态事件、队列、成本预留与 Outbox 的写入。Task 处于 `Queued`，Run 的初始状态为 `Queued`，Action 的初始状态为 `Created`。不因这三个实体使用共同的状态词汇而合并其身份。

每次生命周期变更与对应事件、Outbox 一起提交。保存结果时重新读取权威记录并检查 revision、领取代次及状态，不接受调用者拿旧快照覆盖当前记录。读取时，SQL 中的快照状态、实体关联、队列成员关系、预留和领取记录必须与历史重放结果一致；不一致时报告损坏。

## 5. 原子领取、授权与执行

可信 host 调用 `claim_next` 时，存储在同一事务内完成：

1. 检查全局容量和该 Agent 是否已有未关闭的领取记录。
2. 读取队列中的权威实体、Agent 启用状态与 Session 开放状态。
3. 根据当前 Policy、Grant、精确参数、能力、预算与可信时钟重新签发 Context。
4. 将三个实体推进到 `Running`，记录领取代次及 Action 执行意图，移除队列项，并写入事件和 Outbox。
5. 提交事务后才返回领取结果，由应用层消费 Context 并调用 Mock。

`AuthorizedContext` 和 Policy issuer 不持久化。数据库中的 GrantId 只是关联，不能独自授予权限。重启后，host 必须重新提供可信策略配置；排队任务重新授权。执行入口还会复核持久启用与 Session 状态，并由 `Policy::consume` 复核撤销、过期、完整绑定与一次性消费。

`spent_actions` 在领取事务中持久记录执行意图。它不证明 Mock 已经运行，但可以阻止不确定动作再次被自动执行。领取后、Mock 调用前发生的明确授权拒绝，可以记录为已知未启动的失败并释放占用；已经提交但结果遗失的意图不能按同样方式推定为未执行。

本轮只支持同进程、无外部副作用的合成 Mock。上述前置复核没有解决真实长任务在复核之后发生撤销的所有时序问题，不能直接作为生产 Adapter 的取消或隔离保证。

## 6. 队列、串行与预算

数据库通过领取记录中 AgentId 的唯一约束保持每 Agent 最多一个活动领取。全局活动上限、队列上限、Agent 上限、任务总量上限和成本预留上限由持久 `StoreLimits` 约束。独立连接在同一数据库事务规则下竞争，不能仅凭各自的内存负载快照领取任务。

成本在排队时即预留。这里保存的是可信 host 的估计成本，不是模型自报值或实际费用。队列取消、已知终态和经过完整核验的关闭流程才能释放对应预留。授权预算仍参与领取和消费检查，不能由数据库容量配置扩大授权。

`OutcomeUnknown` 继续占用 Agent 串行名额、全局活动名额和成本预留。这样会降低可用并发，但避免旧执行仍有未知影响时开始同 Agent 的后续任务。只有结果证据与资源回收证据明确后，才能释放这些占用。

Mock 的时长仍是相对逻辑时间；输出和输入按 UTF-8 字节及规范参数编码约束。上述预算不构成 OS CPU、内存、进程数或真实模型费用控制。

## 7. 恢复、取消与核验

打开数据库只进行配置、迁移和完整性检查，不自动改变任务结果。未领取的排队任务继续保留，待重新授权后执行。

host 在明确停止旧执行器后，显式调用有界的 `recover_interrupted`。该操作将已有 `Running` 或 `Cancelling` 的 Task、Run、Action 转为 `OutcomeUnknown`，推进持久领取代次，并写入事件和 Outbox。重复恢复不会重复转换已经未知的记录，也不会重新入队。

领取代次只用于拒绝旧 ticket 的迟到写入。**代次变化不能终止真实进程，不能撤销已经发生的外部副作用，也不能证明旧执行器已经退出。** 可信 host 停止旧执行器是恢复调用的前提。真实 Adapter 仍需实现独立的执行资源所有权、取消传播、回收与核验。

排队任务可以直接取消并释放队列及成本预留。已运行任务先进入 `Cancelling`。Mock 的取消确认只能使用限定为合成执行的 `mock:no-execution-resources` 证据；它不能被解释为操作系统进程已回收。

未知结果只能通过 `Reconciliation` 关闭。调用者必须提供 Task、Run、Action 各自的结果证据与资源回收证据。结果种类必须一致，主体的类型和 ID 必须逐项匹配。状态、结果证据、单独保存的回收证据、事件、Outbox 及资源释放在同一事务提交。核验成功不伪造遗失的输出内容或执行时长。

## 8. 经过验证的领域恢复

`Task::restore`、`Run::restore` 与 `Action::restore` 逐条重放完整生命周期历史，不直接反序列化私有状态。恢复检查连续 revision、准确起始状态、合法转换、证据类型与主体，以及记录目标和实际重放目标是否一致。

Task/Action 从 `Created` 重放，Run 从 `Queued` 重放。Run 历史恢复允许父 Task 已终结或 Session 已关闭，但关系必须相符；这只允许读取已有历史，不授予创建或重试资格。Action 恢复仍绑定到传入的权威 Run。存储层另行核对持久化的 owner、domain、父子 ID、最终状态、revision 和规范请求参数。

每个实体仍保留最多 64 条记录，普通活动最多使用前 61 条。恢复不能绕过为取消、未知结果和核验预留的关闭容量。

## 9. 有界历史与 Outbox

本切片不自动删除任务、事件或 Action 消费账本，不复用实体 ID。`max_tasks` 是保留任务总量的硬上限；即使任务均已完成，到达上限后也拒绝新任务。每 Task 只有三个生命周期，每个最多 64 条记录，因此生命周期事件和对应 Outbox 有明确总量上限。Agent 数量、请求大小、结果大小和分页大小也分别有界。

这是一种明确的容量策略，不是长期运行的数据保留方案。后续若增加归档、删除或容量变更，必须同时设计身份不复用、重放防护、证据保留与迁移规则，不能通过淘汰旧消费记录重新允许动作执行。

Outbox 与生命周期事件同事务写入。`pending_outbox` 返回有界待确认事件；重复读取可以再次返回同一个稳定 event ID。`acknowledge` 只确认一个已存在的事件，并且可幂等重复调用。ACK 移除待投递标记，保留事件本身；不能把确认某个 ID 解释为确认它之前的全部事件。

该接口支持至少一次交付所需的重放与确认语义。当前没有外部投递器、网络 ACK 或消费者执行证据。不能因此宣称外部消息已送达，更不能承诺外部副作用 exactly-once。

## 10. 验证与限制

核心验证包含：完整请求幂等、事务失败回滚、两个独立连接的领取竞争、Agent 串行与全局容量、排队成本预留、排队取消与领取竞争、授权撤销与关闭 Session、终态一致性、恢复隔离、迟到 ticket 拒绝、完整核验证据、损坏历史与 schema 拒绝，以及 Outbox 单事件 ACK 和游标读取。

重启案例区分正常关闭后重开，与领取事务已提交后子进程直接退出的情况。两者都不等于存储设备断电、内核崩溃、网络文件系统或真实 Harness 的验收。具体命令、工具链、平台、失败与通过结果统一记录在 [持久化切片验收记录](../PHASE-1-PERSISTENCE-ACCEPTANCE.md)。本文不预先填写测试数量或 CI 通过结论。

后续工作仍包括完整 Agent 配置、真实 Harness 与 Provider、运行中资源控制、跨平台隔离、定时任务、REST/CLI/SSE、备份升级与长期保留策略。这个切片是 Phase 1 的持久化基础，不是完整 Phase 1 或生产可用声明。

## 11. 回退

回退代码前先停止新增提交和执行，保留数据库及其日志文件。Phase 0 代码不认识 schema 1，不能读取该数据库来继续执行旧任务。不得通过手工降低 `user_version`、删除消费账本或把未知任务改回排队来实现回退。

当前不提供自动降级迁移或删除用户数据的接口。需要恢复到旧程序时，应先定义和验证独立的数据恢复方案；保留未知结果与核验证据，不能把代码回退当作外部动作回滚。

## 12. 实现与依据

- [应用层持久合同](../../crates/pap-runtime/src/durable.rs)、[SQLite 实现](../../crates/pap-storage/src/lib.rs)、[schema 1](../../crates/pap-storage/src/schema.sql)。
- [权威数据恢复与验证](../../crates/pap-storage/src/data.rs)、[持久 Runtime 集成测试](../../crates/pap-storage/tests/durable.rs)。
- [领域恢复](../../crates/pap-domain/src/model.rs)、[生命周期重放](../../crates/pap-domain/src/lifecycle.rs)、[领域与授权合同](../DOMAIN-CONTRACTS.md)。
- [SQLite 事务](https://sqlite.org/lang_transaction.html)、[SQLite synchronous](https://sqlite.org/pragma.html#pragma_synchronous)、[rusqlite 0.43.0](https://docs.rs/rusqlite/0.43.0/rusqlite/)。

## 2026-12-06 Phase 1-S1：明确数据库打开合同

保留 migration 1、固定 rusqlite 0.43.0、同步事务与已有数据。开启该固定依赖的 serialize feature，以安全的 deserialize_read_exact 实现有字节预算的只读内存快照（不引入 PAP unsafe 代码）。详细 API、信任前提、并发及失败语义见 [Phase 1-S1 合同及验收](../PHASE-1-S1-OPENING-ACCEPTANCE.md)。保留原 ADR 正文对应的历史实现与证据，不把候选实现视作已经通过验收。

## 2026-12-07 Phase 1-S2：CLI 查询与变更边界

复用 S1 的 ReadOnlySqliteStore 与 open_existing。events/get 只读稳定独立快照，固定 64 MiB 输入预算；ack/cancel/submit 是可信 host 对已有权威库的明确变更。先完成全部静态参数和范围校验，后访问路径；不使用 URI/immutable/nolock，不自动初始化或生成快照。详情见 [S2 合同与验收](../PHASE-1-S2-CLI-ACCEPTANCE.md)。此边界不授权真实账户或执行能力。
