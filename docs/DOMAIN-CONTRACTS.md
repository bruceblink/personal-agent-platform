# Phase 0 领域与授权合同

日期：2026-12-03。范围：`pap-domain` 的进程内领域合同，以及 `pap-runtime::dispatch_mock` 的单 Action 合成执行闭环。

本文描述当前代码的行为及其成立前提。本文不替代 [Phase 0 验收记录](PHASE-0-ACCEPTANCE.md)，也不宣布完整 Phase 0、真实 Harness 或生产执行通过验收。架构决策见 [ADR 0003](adr/0003-scoped-authorization-and-lifecycle-evidence.md)。长期目标仍以 [系统设计](DESIGN.md) 和 [开发计划](DEVELOPMENT_PLAN.md) 为准。

## 1. 可信 host 与权威记录

可信 host 是持有 `Policy` 和当前实体记录的宿主应用代码。它负责配置身份、能力、授权和预算，并提供可信时间及当前负载。以下操作属于控制平面：注册 Agent、注册能力、签发 Grant、撤销 Grant、禁用 Agent、创建实体、关闭 Session、推进状态和提交核验证据。模型输入、工具返回和外部文档不能直接调用这些操作。

`AgentId` 等标识只表达领域身份。它们不验证网络调用者，也不证明操作系统身份。公开的实体构造方法与 `Evidence::new` 是可信 host 的编程接口，不是可以直接暴露给模型的授权接口。

host 必须为每个实体维护唯一的当前权威记录。Task、Run、Action 的 `Clone` 用于暂存变更或读取快照。克隆不会创建第二份权威状态。host 不得使用旧快照替换当前记录，不得用旧快照绕过取消或终态检查，也不得把同一实体 ID 分配给一个新的实体。当前库检查标识格式和显式关联，不提供持久实体注册表，也不能自行识别 host 重建的同 ID 对象。

当前闭环要求 host 串行协调控制操作与同步 dispatch。`Policy::consume` 需要独占可变引用；`ExecutionEntities` 为 Task、Run、Action 提供可变引用。Session 的关闭标记由共享原子变量保存，但这个原子变量不提供关闭操作与 dispatch 之间的事务隔离。host 必须把 Session 关闭和 dispatch 放在同一串行控制顺序中。

源码：[model.rs](../crates/pap-domain/src/model.rs)、[policy.rs](../crates/pap-domain/src/policy.rs)、[dispatch.rs](../crates/pap-runtime/src/dispatch.rs)。

## 2. 实体与关联

| 实体 | 当前字段与职责 | 创建或执行条件 |
| --- | --- | --- |
| Agent | `AgentId`、名称、安全域；表达长期身份的领域基础 | 名称非空，不超过 128 个 UTF-8 字节，不能包含控制字符；当前没有持久化注册服务 |
| Session | `SessionId`、所属 Agent、安全域、共享关闭标记 | 从 Agent 创建；关闭后不可重新打开；所有克隆共享关闭状态 |
| Task | `TaskId`、所属 Agent、安全域、生命周期 | 表达逻辑任务；从 `Created` 开始 |
| Run | `RunId`、所属 Task、Session、Agent、安全域、生命周期 | 表达一次执行尝试；Task 必须为 `Queued`，Session 必须开放，双方 Agent 和安全域必须相同；新 Run 从 `Queued` 开始 |
| Action | 完整 Invocation 与独立生命周期 | 表达 Run 的一次调用；Run 必须为 `Queued`，能力版本必须大于零；新 Action 从 `Created` 开始 |
| CapabilityDescriptor | 能力 ID、版本、种类 | 由可信 host 注册；当前可授权的种类只有 `SyntheticRead` |

Invocation 包含 Agent、Session、Task、Run、Action 的全部 ID、安全域、能力 ID、能力版本、资源 ID 和参数。字段私有，创建 Action 后不能直接改写这些关联。

执行前，`Action::validate_ready` 使用当前 Task、Run 和 Session 重新检查所有关联及安全域。它还要求 Action 为 `Created`、Task 和 Run 为 `Queued`、Session 仍开放。只检查构造时的状态不够。

当前 dispatcher 一个调用只执行一个 Action，然后同步关闭对应 Task、Run 和 Action。多个 Action 的编排、暂停后继续执行和多 Run 调度不属于当前闭环。共同使用 `TaskState` 词汇不表示这三个实体具有同一个身份或共享状态记录。

源码与关联测试：[model.rs](../crates/pap-domain/src/model.rs)。

## 3. 类型化标识与参数

`AgentId`、`SessionId`、`TaskId`、`RunId`、`ActionId`、`GrantId`、`EvidenceId`、`CapabilityId` 和 `ResourceId` 是不同的 Rust 类型。相同字符串的 Run ID 不能作为 Task ID 使用。

标识采用精确比较。构造时拒绝空白值、首尾空白、控制字符及超过 128 个 UTF-8 字节的值。构造方法不会自动裁剪、改变大小写或规范化标识。`ResourceId` 是不透明的资源身份，不解释为文件路径、URL、通配符或目录权限。

`Arguments` 保存不可变字节，最多 16 KiB。`Arguments::new` 只验证长度，不替调用方解析 JSON 或生成规范编码。调用方必须使用与具体能力一致的编码方式。其 `Debug` 只显示字节数。

Mock 使用 `MockRequest::canonical_arguments`：编码版本、虚拟工作时间、输入长度及字节、输出长度及字节依次写入。固定整数使用小端编码。长度前缀避免拼接歧义。总长度包含 25 字节编码开销，并受 16 KiB 上限约束。capability 在 dispatch 时另行精确比较。请求中的输出也是合成行为输入，因此必须被授权参数覆盖。

参数脱敏只针对 `Arguments` 和 `AuthorizedContext` 的调试输出。它不意味着 `MockRequest`、成功输出或 host 的其他日志自动脱敏。当前请求和结果只能使用合成数据。

源码：[identity.rs](../crates/pap-domain/src/identity.rs)、[MockRequest 编码](../crates/pap-runtime/src/lib.rs)。类型不互换的编译失败示例见 [pap-domain 入口](../crates/pap-domain/src/lib.rs)。

## 4. 安全域与能力范围

`SecurityDomain` 定义 Personal、Development、Office、Sandbox 和兼容原型的 System。枚举值不赋予权限，System 也不代表系统权限。

当前 Policy 仅接受 Sandbox Agent 的 Sandbox Grant。能力必须已按 ID 和版本注册，且种类为 `SyntheticRead`。资源标识必须位于 `synthetic:` 命名空间。随后仍需对完整 ResourceId 精确匹配，前缀检查不形成通配授权。

`Read`、`Write` 和 `Execute` 作为能力种类保留，但当前 Policy 拒绝为这些种类授予执行权限。跨安全域授权也被拒绝。此处的拒绝规则不实现 OS 沙箱、文件权限、网络隔离或凭据隔离。

源码：[安全域定义](../crates/pap-domain/src/lib.rs)、[Policy](../crates/pap-domain/src/policy.rs)。

## 5. Grant、AuthorizedContext 与消费

Grant 是可信 host 的授权配置。它限定 Agent、安全域、能力及版本、资源、精确参数、预算和到期时间。Grant 可以用于符合条件的不同 Action；每个已签发的 `AuthorizedContext` 则绑定一个具体 Invocation。

| 绑定项 | 当前保证 |
| --- | --- |
| 签发方 | Context 持有私有 issuer 引用；消费时验证同一 Policy 实例。另一份 Policy 即使 revision 相同也不能消费它 |
| 策略版本 | Context 保存签发时的 revision；任何成功的注册、授予、撤销或禁用变更都会推进 revision，使待消费 Context 失效 |
| 授权配置 | Context 保存 GrantId；消费时重新查找当前 Grant，并检查 Agent 状态与能力注册信息 |
| 调用身份 | Agent、Session、Task、Run、Action ID 与安全域全部绑定 |
| 具体操作 | 能力 ID、版本、资源 ID 和完整参数字节全部绑定 |
| 预算与到期 | Context 保存预算及到期值；消费时重新检查预算一致性、当前负载与到期时间 |
| 重放 | Policy 记录已消费的 ActionId；同一 Action 的其他已签发 Context 也不能再次使用 |

`AuthorizedContext` 的字段私有，不实现 `Clone`，也不提供序列化入口。它是进程内凭据，不是签名网络令牌。空 Policy 默认拒绝请求。签发 Context 不预留 worker 或并发额度。

`consume` 在执行前重新验证上述条件。只有全部检查成功，才把 ActionId 写入已消费集合并返回可信预算。集合达到 `max_tracked_actions` 后拒绝新消费；它不会通过淘汰旧记录重新允许重放。策略版本使用检查溢出的递增方式。版本耗尽时，控制操作失败且不会部分修改策略。

撤销 Grant 或禁用 Agent 会使尚未消费的旧 Context 失效。这些操作不取消已经开始的工作。当前同步 Mock 没有后台运行进程。

### 到期时间仅约束准入

`expires_at_ms` 是可信单调时钟纪元中的排他截止时间。签发和消费都要求 `now_ms < expires_at_ms`。host 必须使用一致的时钟纪元，不能接收 Agent 自报的时间。

该截止时间只检查进入执行时的有效性。它不是运行时租约，不会把已开始的 Mock 时长截断到 Grant 到期时刻。Mock 执行时长由独立的 `max_duration_ms` 控制。跨进程租约、fencing、运行中撤销和强制停止需单独实现及验收。

源码与测试：[policy.rs](../crates/pap-domain/src/policy.rs)、[policy/tests.rs](../crates/pap-domain/src/policy/tests.rs)。

## 6. 预算是逻辑准入合同

`ResourceBudget` 包含并发、排队、时长、输入字节、输出字节及成本上限。`AdmissionSnapshot` 由可信 host 提供，包含当前活动数、排队数、已预留成本及本次预计成本。

准入按以下顺序计算：

1. 对已预留成本与本次预计成本做检查溢出的加法。总额超过成本上限则拒绝。
2. 对活动数加一。结果不超过并发上限则返回 `Start`。
3. 否则对排队数加一。结果不超过队列上限则返回 `Queue`，超过则拒绝。

所有上述计数加法遇到溢出都拒绝。Policy 在签发与消费时都重新执行准入计算。当前 dispatcher 只接受 `Start`。`Queue` 被报告为 `WouldQueue`，不会真正创建等待队列。

输入字节预算约束完整的 Invocation 参数编码。对于 Mock，它包含输入、合成输出及编码开销。输出预算单独约束返回字符串的 UTF-8 字节数。时长预算作用于本次 Mock 的相对逻辑时间。

这些方法不更新外部计数器，不持有全局资源预留，不创建队列，也不计量实际模型费用。正确的负载快照和原子预留属于 host 与后续调度器的职责。输出检查不限制调用方已经分配的内存，也不提供流式输出背压。逻辑预算通过不代表 OS CPU、内存、进程数或网络配额已经实施。

源码：[预算与准入](../crates/pap-domain/src/policy.rs)、[Mock 执行预算](../crates/pap-runtime/src/lib.rs)。

## 7. 生命周期、取消与核验

Task、Run、Action 分别持有私有生命周期。每次转换要求调用者提供当前 revision。成功转换递增 revision，并追加一条 `StateTransition`。旧 revision、非法转换、错误证据和容量限制均不会部分修改当前生命周期。

| 当前状态 | 一般转换可到达的状态 |
| --- | --- |
| Created | Admitted、Rejected、Cancelled |
| Admitted | Queued、Cancelled |
| Queued | Running、Cancelled |
| Running | WaitingApproval、Suspended、Cancelling、Succeeded、Failed、TimedOut、OutcomeUnknown |
| WaitingApproval、Suspended | Running、Cancelling、OutcomeUnknown |
| Cancelling | OutcomeUnknown；进入 Cancelled 必须调用独立确认方法 |
| OutcomeUnknown | 不能使用一般转换结案；只能经核验方法进入 Succeeded 或 Failed |
| Succeeded、Failed、Rejected、Cancelled、TimedOut | 不接受后续转换 |

执行前的取消不需要执行器回收确认。已经进入运行阶段后，取消先进入 `Cancelling`。`confirm_cancel` 仅接受 `ResourcesReclaimed` 证据，之后才能进入 `Cancelled`。取消请求本身不能充当回收完成证明。

`OutcomeUnknown` 表示结果尚未核验，不属于可自动重试的状态。当前 Task 处于该状态时不能创建新的 Run。`reconcile` 只接受 `VerifiedSuccess` 或 `VerifiedFailure`，并记录证据后结案。当前没有自动重试器。

### 证据必须绑定具体实体

Evidence 保存 `EvidenceId`、`EvidenceKind` 和 `EvidenceSubject`。subject 是带类型的 `Task(TaskId)`、`Run(RunId)` 或 `Action(ActionId)`。实体的确认及核验方法同时检查实体类型和 ID。因此，另一 Task 的证据不能结案当前 Task，相同字符串的 Run ID 也不能替代 Task ID。

Evidence 是可信执行器或核验器提供的引用。当前类型不会核查引用指向的外部产物，也不构成密码学证明。host 必须保证引用真实、适用且没有将不同实体或重建实体混用。

Mock 取消使用 `mock:no-execution-resources` 引用，并分别创建绑定 Task、Run 和 Action 的证据。这份证据的范围仅为“该 Mock 没有分配执行进程或 worker”。它不证明真实进程终止、进程树回收、文件写入撤回或外部副作用不存在。Mock 超时同样不能作为真实业务没有发生的证明。

### 61 条普通活动与 3 条关闭预留

每个生命周期的内存日志最多保存 64 条转换。达到 61 条后，新的普通活动转换被拒绝。合法的取消、未知结果及终态转换仍可使用剩余容量。

最长关闭路径保留三条记录：第 62 条进入 `Cancelling`，第 63 条进入 `OutcomeUnknown`，第 64 条经核验进入终态。直接确认取消使用更少记录。这个规则避免暂停与恢复循环用尽容量后无法记录停止或结案。host 应处理容量拒绝并停止继续安排普通活动。

`StateTransition` 仅记录内存中的 revision、起始状态、目标状态和可选证据。它不是持久事件日志，不提供崩溃恢复、事务提交或防篡改审计。Phase 1 需要把权威状态与证据关联持久化。

源码与状态测试：[lifecycle.rs](../crates/pap-domain/src/lifecycle.rs)、[实体证据测试](../crates/pap-domain/src/model.rs)。

## 8. 授权 Mock 闭环

`dispatch_mock` 按以下顺序执行：

1. 校验当前实体关联、Session 开放状态和准入状态。
2. 精确比较请求 capability 与规范参数。
3. 在 Task、Run、Action 克隆中暂存进入运行的转换。
4. 消费 Context，重新验证策略、绑定、到期和当前负载。
5. 只使用消费所得的能力范围与预算构造 MockHarness，并计算合成结果。
6. 暂存对应终态。取消路径先记录 `Cancelling`，再附带各实体的 Mock 范围证据确认取消。
7. 生成关联所有实体的 DispatchReport，然后提交三份当前记录。

前置拒绝不会执行 Mock，也不会部分提交实体状态或消费 Action 记录。通过授权后，合成失败、超时、取消及输出超限都属于已消费的执行尝试。输出超限映射为生命周期 `Failed`，即使它发生在逻辑时间零，也不能重放同一个 Action。

原始 `MockHarness` 仍是公开的测试模拟器。调用者可自行构造其白名单，因此不能把它单独当作可信授权入口。授权闭环入口是 `dispatch_mock`。可信 `DispatchControl` 提供时钟、负载、取消时间线和故障注入；这些值不能直接取自模型请求。

虚拟事件的竞争顺序继续遵守 [ADR 0002](adr/0002-deterministic-mock-timeline.md)。当前闭环不创建线程、worker、子进程或真实外部工具调用，也不证明真实取消传播或 OS 安全能力。

源码与闭环测试：[dispatch.rs](../crates/pap-runtime/src/dispatch.rs)、[dispatch/tests.rs](../crates/pap-runtime/src/dispatch/tests.rs)。

## 9. 回归证据与静态审查

下表列出当前可执行测试与合同的对应关系。测试存在不等于测试已在每个目标平台运行。实际命令、工具链、提交和结果以 [验收记录](PHASE-0-ACCEPTANCE.md) 为准。

| 合同 | 测试或编译失败示例 |
| --- | --- |
| 标识长度、空白、控制字符与参数脱敏 | [identity.rs](../crates/pap-domain/src/identity.rs)：`identifiers_reject_ambiguous_and_unbounded_values`、`argument_storage_is_bounded_and_debug_is_redacted` |
| 不同实体 ID 不能互换；Context 不能直接构造 | [lib.rs](../crates/pap-domain/src/lib.rs) 与 [policy.rs](../crates/pap-domain/src/policy.rs) 的 `compile_fail` 示例 |
| 关联、当前父状态、共享 Session 关闭 | [model.rs](../crates/pap-domain/src/model.rs)：`run_requires_same_agent_domain_and_an_open_session`、`action_rechecks_parent_state_and_relationships`、`closing_a_session_invalidates_all_shared_handles` |
| 未知结果不能自动新建 Run；证据类型及 ID 绑定 | [model.rs](../crates/pap-domain/src/model.rs)：`unknown_task_cannot_be_automatically_retried`、`cancellation_and_reconciliation_evidence_are_bound_to_the_entity` |
| 独立取消确认、显式核验、终态保护与 61 + 3 容量 | [lifecycle.rs](../crates/pap-domain/src/lifecycle.rs)：`running_cancellation_requires_a_separate_acknowledgement`、`unknown_outcome_only_closes_through_explicit_reconciliation`、`terminal_outcomes_reject_late_events_and_revival`、`waiting_and_suspension_are_bounded_and_versioned` |
| 默认拒绝、能力与范围、完整绑定、撤销、到期、重放和准入 | [policy/tests.rs](../crates/pap-domain/src/policy/tests.rs)：包括 `equal_revision_does_not_allow_cross_policy_replay`、`every_entity_identity_and_domain_is_bound_to_the_context`、`expiry_is_exclusive_and_rechecked_at_dispatch`、`action_ledger_is_bounded_and_fails_closed_without_evicting_replay_history` |
| 请求篡改、拒绝无部分变更、闭环关联与结果分类 | [dispatch/tests.rs](../crates/pap-runtime/src/dispatch/tests.rs)：包括 `request_tampering_is_rejected_before_consuming_or_transitioning`、`authorized_dispatch_correlates_entities_and_records_all_transitions`、`failure_timeout_and_cancel_are_distinct_and_cancel_has_mock_evidence` |
| 虚拟时间边界、竞争顺序与 UTF-8 输出上限 | [pap-runtime/src/lib.rs](../crates/pap-runtime/src/lib.rs) 的 Mock 测试 |

本轮独立静态审查识别并复核了三项修复：为关闭流程预留日志容量、让 Session 克隆共享关闭状态、把 Evidence 绑定到带类型的实体。最终静态审查未发现当前范围内的剩余阻塞问题。此结论以本文的可信 host 和串行操作前提为条件，不扩展为生产安全结论。

## 10. Phase 1 的持久化与运行边界

后续 Runtime 必须实现并单独验收以下内容：

- 持久 Agent 注册表和不可复用的实体身份管理。
- SQLite 权威 Task、Run、Action 记录、版本检查、证据索引、事务事件和 Outbox。
- 持久队列、每 Agent 串行、全局并发及原子预算预留。
- 崩溃后的运行状态核验、重启恢复和持久重放控制。
- 真实 Harness 的取消传播、进程树回收、流式输出限制和未知结果处理。
- 真实 Provider 前的有效授权复核，以及与实际平台匹配的 OS 隔离。

当前内存对象不满足这些持久化与执行要求。接入真实 Harness 或 Provider 前，必须保留默认拒绝，并完成对应权限、隔离和生命周期验收。具体阶段与授权范围仍由开发计划确定。

## 11. Phase 1 首个持久化切片的独立合同

本节新增于 2026-12-03。第 1 至第 10 节保留 Phase 0 进程内合同和原有 `dispatch_mock` 的适用范围。本节描述独立的 `pap_runtime::durable` 与 `pap-storage` 路径；不能把前文的内存对象或直接调用 MockHarness 自动视为持久执行。

设计决策见 [ADR 0005](adr/0005-durable-mock-runtime.md)。实际测试、平台和 CI 结果以 [持久化切片验收记录](PHASE-1-PERSISTENCE-ACCEPTANCE.md) 为准。本节不宣布完整 Phase 1 或真实 Harness 已通过验收。

### 11.1 权威存储与依赖方向

`pap-runtime::durable` 定义 `TaskStore` 等应用接口，`pap-storage` 实现 SQLite 基础设施。领域层仍不依赖数据库。SQLite 使用 migration 1，持久文件数据库启用 WAL、FULL 同步与外键。变更通过 `BEGIN IMMEDIATE` 将状态复核和写入放在同一事务；独立连接之间的领取与容量协调由数据库承担。具体配置和前提见 ADR 0005。

`TaskId` 是提交幂等键。重复提交必须匹配完整不可变请求，包括所有实体 ID、GrantId、能力与版本、资源、Mock 请求和可信成本估计。相同 ID 配不同内容拒绝；相同请求返回已有记录，不再次创建执行。

提交、领取、取消、结果提交和核验分别具有明确事务边界。实体快照、生命周期事件、队列成员关系、资源预留及对应 Outbox 作为相关事务的一部分共同提交。执行本身发生在领取事务提交之后，不把 SQLite 写事务保持到执行结束。

### 11.2 历史恢复不授予执行权限

`Task::restore`、`Run::restore` 和 `Action::restore` 通过生命周期重放恢复历史。它们校验连续 revision、每条记录的 `from`/`to`、合法状态转换、证据类型与主体，以及重放结果和原始事件的完全一致性。普通活动最多 61 条、总量最多 64 条的规则在恢复时仍然生效。

Run 历史恢复可以读取终态 Task 和关闭的 Session，但仍要求 Agent 与安全域相符。Action 恢复绑定指定 Run，能力版本不能为零。恢复函数不是新执行或重试入口，也不能用来绕过 `validate_ready`。

存储层必须另外验证数据库中独立保存的父子 ID、安全域、最终状态与 revision，并比较持久参数和 `MockRequest::canonical_arguments`。调用者传入一个内部一致但错误的父实体，不能仅凭领域恢复函数识别，因此这项责任不能省略。

### 11.3 准入、资源预留与重新授权

数据库保存 Agent 身份、名称、安全域与启用状态，Session 开放状态，以及不可复用的 Task/Run/Action 关联。每 Agent 最多一个活动领取；全局活动数、队列、任务保留总量和成本分别有上限。独立连接不能通过各自的过期内存快照突破这些限制。

队列提交时即预留可信 host 给定的估计成本。成本不等于实际模型账单。`StoreLimits` 持久保存，打开已有数据库时配置不一致即拒绝，不静默改变原有容量假设。

`AuthorizedContext`、Policy issuer 和一次性令牌不保存到数据库。GrantId 也不是授权证明。领取时使用当前可信 Policy 和时间重新授权，执行前由 `Policy::consume` 再次复核；重启不能延续旧进程的 Context。持久 Agent 停用与 Session 关闭也参与执行前检查。

领取事务保存 `spent_actions` 执行意图，再调用合成 Mock。记录意图不代表执行已经发生；但发生中断时，它足以禁止把同一个 Action 当作从未领取而自动重试。领取后明确知道尚未启动的授权失败，可以记录失败并释放占用；结果未知必须走独立恢复与核验流程。

### 11.4 恢复、取消与未知结果

打开数据库不自动改变任务状态。尚未领取的队列任务可以保留并重新授权。host 必须先停止旧执行器，然后显式调用有界 `recover_interrupted`，将 `Running` 或 `Cancelling` 转为 `OutcomeUnknown`，并推进领取代次。

代次用于拒绝旧 ticket 的迟到结果写入。它不能终止真实进程、撤销外部副作用或证明执行资源已经释放。真实 Adapter 仍需独立实现取消传播与回收核验。

未知任务继续持有该 Agent 的串行名额、全局活动名额和成本预留，不自动重新入队。只有提供 Task、Run、Action 各自匹配的结果证据与 `ResourcesReclaimed` 证据，才能通过 `Reconciliation` 关闭并释放占用。结果证据保存在生命周期事件中，资源回收证据另外持久保存。核验不会补造遗失的输出或时长。

排队取消可以直接终结；运行中取消先进入 `Cancelling`。持久 Mock 的取消确认仍限定为 `mock:no-execution-resources` 的合成范围，不能证明真实操作系统资源回收。

### 11.5 有界记录与 Outbox

`max_tasks` 是保留任务的总量硬上限，包含已终结任务。每个 Task 只有一个 Run 和一个 Action，三个实体各自最多 64 条历史。请求、结果、Agent 数量和分页也分别有界。当前没有自动删除或归档流程，不通过淘汰消费账本重新允许旧 ID 执行。

Outbox 和对应事件同事务写入。重复读取可返回同一个稳定 event ID，调用者通过单事件 ACK 确认。ACK 可幂等重做，移除待投递标记但不删除事件；它不会隐式确认游标之前的其他事件。

当前 Outbox 仅提供至少一次交付所需的重放与确认基础，没有外部投递器或消费者完成证据。事件可读取不能当作已经发送，更不代表外部副作用 exactly-once。

### 11.6 本切片边界与验证入口

持久入口仍只执行 Sandbox 内的合成 Mock 和 `SyntheticRead`。原有时长为逻辑时间、输出预算不约束调用者已分配内存、证据由可信 host 提供等前提保持有效。真实模型、Provider、OS 沙箱、长期进程、定时任务、REST/SSE 与完整 Agent 配置不属于本切片已完成声明。

核心验证包括事务失败回滚、两连接领取竞争、容量与成本预留、精确幂等、授权撤销、取消竞争、进程中断后的未知状态、领取代次、完整核验、损坏历史、未知 schema、Outbox 重放与单事件 ACK。测试实现与实际通过结果分别记录，不能相互替代。

源码：[持久应用合同](../crates/pap-runtime/src/durable.rs)、[SQLite 实现](../crates/pap-storage/src/lib.rs)、[数据恢复](../crates/pap-storage/src/data.rs)、[集成测试](../crates/pap-storage/tests/durable.rs)。

## 12. Phase 1-S3 合成 Capability Gateway（已验收）

`pap_runtime::gateway` 新增固定 tasks.list / system.get_metrics 只读合成路由。请求采用与既有 Mock 不同的 version 2 规范字节；能力版本仍为 1。Gateway 复用 Policy、AuthorizedContext 和现有单 Action 生命周期，在执行前核对实体、路由、资源、版本与完整参数并消费授权；仅封闭内置 Provider，输出明确标注 synthetic。进程内有界尝试审计达到容量后拒绝，不保存原始输入或结果。原持久 Mock 合同不变，不能将其结果冒充 Gateway 或真实 Provider。可信 host 串行前提、Sandbox/SyntheticRead、逻辑预算与非序列化授权边界保持不变。

完整请求与结果、拒绝和审计语义、实际测试与未验收范围见 [S3 网关合同及验收](PHASE-1-S3-GATEWAY-ACCEPTANCE.md)。S3 的进程内固定合成网关已由 PR #23 和主线 CI 48262297635 验收关闭；不代表持久 Gateway、真实 Harness 或完整 Runtime MVP 已验收。
