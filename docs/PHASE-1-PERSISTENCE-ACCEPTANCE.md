# Phase 1 首个持久化切片验收

日期：2026-12-03（Asia/Hong_Kong）。

**验收结论：持久合成任务闭环通过本地和三平台 Rust 检查。完整 Phase 1 尚未完成。** 三平台 CI 与合并状态在本文件的交付记录中单独登记，不以配置存在代替实际运行。

基线为主线 `c71356817be53c312cac7a36e14b27a6acbd0a72`，源码树 `73f4deb71f650aa9de0c031697f8a2dfaf4442a5`。开始前核实主线 CI [46984453733](https://github.com/bruceblink/personal-agent-platform/actions/runs/46984453733) 的四个作业全部成功，且无开放 PR。复用已有隔离开发环境，在检查点 v15 后使用独立工作目录；既有 Phase 0 工作区保留。

## 1. 交付范围

- 新增一个有实际实现的基础设施 crate `pap-storage`。领域层仍不依赖 SQLite；应用层通过 `TaskStore` 访问基础设施。
- 固定 Rust 1.100.1、rusqlite 0.43.0、Cargo.lock。禁用不需要的驱动默认功能，启用 bundled SQLite。
- migration 1 使用 WAL、`synchronous=FULL`、外键和 `BEGIN IMMEDIATE`。不同连接必须使用一致的持久配置上限。
- 最小 Agent 配置与身份、Session、Task、Run、Action、生命周期与证据、队列、资源预留、永久 ActionId 账本、事务 Outbox 均持久化。
- 完整请求相同的 TaskId 重投幂等；同 ID 改参数及复用 RunId/ActionId 被拒绝。队列使用显式递增序号。
- 状态与证据恢复逐条重放领域合同，并核对数据库快照、关系、安全域、参数和资源物化记录。
- 领取意图先落盘，模拟执行不持有 SQLite 事务，完成状态和资源释放再原子提交。
- 结果未知的执行保留 Agent、全局并发和成本占用；明确核验结果与回收证据后才能释放。
- 队首任务授权失效不会阻塞其他合法候选；损坏数据立即拒绝，不跳过为正常任务。

详见 [ADR 0005](adr/0005-durable-mock-runtime.md) 和 [领域合同第 11 节](DOMAIN-CONTRACTS.md#11-phase-1-首个持久化切片的独立合同)。

## 2. 本地实际验证

运行环境：Linux x86_64。工具链实际输出：

```text
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c0c 2026-11-05)
```

以下命令实际退出 0：

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo run --package pap-storage --example recovery --locked --offline -- /workspace/pap-phase1-acceptance-demo.sqlite3
```

测试合计 **88 项通过、0 失败、0 ignored**：领域 34 项，原运行时 21 项，存储内部故障注入 10 项，文件数据库集成 21 项，编译约束文档 2 项。集成套件包含一个子进程入口；父测试实际启动该入口，子进程提交领取后直接以退出码 71 退出，不执行析构，然后由父进程验证持久意图与恢复。

完整输出见 [Linux 原始记录](evidence/phase-1-persistence-linux-20261203.txt)。构建源码指纹见 [来源指纹](evidence/phase-1-persistence-sources-20261203.json)。锁定的 11 个第三方包及其元数据见 [依赖记录](evidence/phase-1-persistence-dependencies-20261203.json)。依赖声明为 MIT 或提供 MIT 选项；SQLite 交付源码采用 public domain，分发时仍需保留所用依赖的原许可文件。

## 3. 关键验收结果

### 事务一致性

在提交、领取、完成和对账的 Outbox 或证据写入点注入数据库拒绝。每个事务均完整回滚。没有观察到部分实体、部分事件、提前释放成本或已消费 Action 缺失执行意图。

### 恢复和并发

排队记录在关闭数据库后重新打开，仍可用新 Policy 执行。真实子进程直接退出后，已提交的领取保持 Running；显式恢复将其改为 OutcomeUnknown，不重排。旧代次结果被拒绝。两条独立数据库连接竞争同一任务时只有一个领取成功。每 Agent 串行和全局活动限制跨连接生效。

### 授权、取消和结果

撤销、过期、持久禁用和 Session 关闭阻止执行。领取后、执行前失权的已知未开始任务以 RejectedUnauthorized 原子结束并释放占用。不同任务的票据与执行主体混配被拒绝。排队取消与领取竞争只有一个有效先行结果。运行取消保持 Cancelling，合成回收证据写入后才成为 Cancelled；迟到成功不能覆盖已记录的取消。

### 损坏数据和资源边界

断裂历史、快照状态不符、参数错配、跨实体关系、缺失执行意图、代次错误和伪造结果均拒绝加载。未知 schema 和配置上限冲突拒绝打开。超过输入、输出、队列、成本及总任务上限的请求被拒绝。未知任务继续占用资源，不因重开数据库而释放。

### Outbox

重复读取返回相同事件 ID。逐条 ACK 可重复执行，重开数据库后仍有效。事件日志保留供游标恢复；没有真实网络投递或“外部恰好一次”承诺。

## 4. 实际恢复示例

示例使用新建临时数据库，全部输入和结果均明确标为合成。实际输出：

```text
interrupted: Running; execution intent committed
interrupted: OutcomeUnknown; waiting for explicit reconciliation
interrupted: Failed; verified no execution resources remain
queued-after-restart: Succeeded
SYNTHETIC REPORT: two tasks prepared; no real accounts queried
23 durable events pending; repeated reads preserve event IDs
0 pending after acknowledgement
```

示例本身验证数据库重新打开；操作系统进程直接退出由独立集成测试覆盖。没有把正常关闭连接冒充断电试验。

## 5. 独立审查与修正记录

独立只读审查发现并复核关闭了三个具体 P2：领取后授权失效造成占用遗留、领取票据与执行主体可混配、失权队首阻塞其他合法任务。对应回归均已运行通过。最终审查范围内无剩余 P1/P2；这不是生产安全认证。

首次 Clippy 因测试中不必要的 clone 未通过，已修正后复跑。首次存储套件有一项故障注入被真实外键提前拒绝，导致测试尚未进入读取校验。现仅在该损坏模拟测试中暂时关闭外键进行注入，再恢复外键并调用公开接口；生产连接与约束未放宽。最终完整套件通过，未跳过失败项。

CI 的特权协议启动器现在只在 main 的 push 或 main 的手动运行中执行。PR 保留三平台 Rust 门槛和脚本语法检查。启动器及 workflow 属于可信设施，这个变更不宣称为恶意 PR 代码提供 runner 隔离，也不把 PR 的协议 skipped 记为通过。详见 [威胁模型](THREAT-MODEL.md)。

## 6. 未验证事项与回滚

- 此切片只有合成 Mock。生产 Codex Adapter、真实 OS 资源回收、跨平台 sandbox、Tasks/System 实际工具、CLI/REST/SSE 和定时任务尚未完成。
- 恢复必须由可信 host 在旧执行器已停止后调用。generation 只能拒绝迟到状态写入，不能停止进程或外部副作用。
- 没有做机器断电、故障存储硬件或性能 SLA 验证。FULL 的持久性仍依赖文件系统和存储设备正确履行同步。
- 没有运行真实账号、办公数据、远程桌面、Worker 或跨安全域传输。
- 数据保留采用容量硬上限。还没有自动归档、压缩或删除 ID 账本的策略。
- 回退代码时保留 v1 数据库及 WAL/SHM。旧版本没有持久 Runtime，不允许将未知任务手动改回排队或手工降低 schema 版本。备份和迁移遵循 ADR 0005。

## 7. 交付记录

本地验证与独立审查已经完成。[PR #5](https://github.com/bruceblink/personal-agent-platform/pull/5) 交付此切片。首次三平台 CI 针对提交 `82f58f65c8570e35a2939f320bb0deb644a55143`、源码树 `e30a77702854cce975316ae317eb6cd89c4aaf57`，运行 [46998494469](https://github.com/bruceblink/personal-agent-platform/actions/runs/46998494469) 已实际完成。

| 平台 | 原生 target | 实际测试结果 | 作业 |
| --- | --- | --- | --- |
| Linux | `x86_64-unknown-linux-gnu` | 88 通过，0 失败，0 ignored | [143884318650](https://github.com/bruceblink/personal-agent-platform/actions/runs/46998494469/job/143884318650) |
| macOS | `aarch64-apple-darwin` | 88 通过，0 失败，0 ignored | [143884318545](https://github.com/bruceblink/personal-agent-platform/actions/runs/46998494469/job/143884318545) |
| Windows | `x86_64-pc-windows-msvc` | 88 通过，0 失败，0 ignored | [143884318052](https://github.com/bruceblink/personal-agent-platform/actions/runs/46998494469/job/143884318052) |

三个作业的 fmt、锁定依赖获取、check、Clippy 和 test 均成功。Linux 另通过协议脚本语法检查。同一套测试分别在三个平台运行，不计为 264 个不同测试。已读取完整作业日志，逐项核对测试汇总；结构化记录见 [CI 验收快照](evidence/phase-1-persistence-ci-20261203.json)。

本次 PR 的特权 Codex 协议作业按触发边界跳过；这不是协议通过。本文件记录合并前验收。最终主线提交、合并状态和主线真实协议结果，以 PR 合并元数据及对应 Actions 运行记录为准。补充交付记录的文档提交不改变已验收的构建源码指纹。

在本切片交付期间，主线于 2026-12-03 08:00:55（Asia/Hong_Kong）并行提交了 [8e40742e99c542c00063c9f36b796338c95d2479](https://github.com/bruceblink/personal-agent-platform/commit/8e40742e99c542c00063c9f36b796338c95d2479)，记录所有者确认正式名称，并关闭 Phase 0 命名项。本切片整合并完整保留该提交在八份文档中的名称、商标边界和 Phase 0 最终 CI 补充，同时保留 Phase 1 实现与验收记录。本文开头的原始开发基线、上述测试提交、源码树和 CI 运行仍是各自时点的真实记录，不替换成并行主线提交，也不把已有测试直接记为整合后提交的新测试结果。

项目正式名称为 Personal Agent Platform（PAP），已由项目所有者于 2026-12-03 确认。商标清查和注册尚未完成；许可证保持 GPL-3.0-only。

## 8. 2026-12-06 增量记录：CLI 与 Workspace

PR #6–#10 合并 events、ack、get、cancel、submit 及相关修订，PR #11 完成 apps/cli 迁移与两项进程级回归，PR #12 整合历史。基线 [68bf2a4](https://github.com/bruceblink/personal-agent-platform/commit/68bf2a44b16fc79c83112010238455af9ba72c94) 的 [CI 47629727108](https://github.com/bruceblink/personal-agent-platform/actions/runs/47629727108) 四作业成功。本次只核对工作流与作业结论，未独立复跑；原 88 项测试记录保留。

已合并不等于全面 CLI 验收。PR #7 P1 SQLite 初始化仍依赖丢失的错误文本；CLI 先打开可写可创建连接再校验参数；文件级只读及专项回归未关闭。查询任务状态不等于数据库文件无副作用。真实 Adapter、Capability Gateway/Tasks/System、REST/SSE、调度及完整 MVP 待验收。按 [开发计划](DEVELOPMENT_PLAN.md) 先关闭 Phase 0-G，再推进 Phase 1-S1/S2 及余下切片。不重复目录重构或历史整合。

## 9. 后续 Phase 1-S1

原第 8 节记录历史未关闭事项。所有者随后变更单一 main 治理政策；Phase 0-G 不再作为分支保护阻断。S1 存储打开合同、候选实现边界及专项验收见 [Phase 1-S1 验收](PHASE-1-S1-OPENING-ACCEPTANCE.md)。完整 CLI 参数预检和严格只读命令接入仍属 S2；不将新增测试源码计作实际通过。

## 10. Phase 1-S2

S1 已由 PR #14 合并，并经 PR #15 关闭。当前 CLI 参数预检和只读快照/写入合同候选见 [Phase 1-S2 合同与验收](PHASE-1-S2-CLI-ACCEPTANCE.md)。原第 8、9 节是对应历史时点记录，不重新计作当前验收；不改变现有 migration 1、Runtime 和 Outbox 语义。
