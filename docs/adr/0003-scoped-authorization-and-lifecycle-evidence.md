# ADR 0003：限定范围的授权上下文与生命周期证据

日期：2026-12-03。状态：已接受（Accepted），适用于当前 Phase 0 领域代码和同步合成 Mock。

“已接受”表示采用本文的代码决策，不表示完整 Phase 0 或真实执行已经通过验收。实际验证结果见 [Phase 0 验收记录](../PHASE-0-ACCEPTANCE.md)。本文补充 [ADR 0001](0001-phase-0-foundation.md)，并落实 [ADR 0002](0002-deterministic-mock-timeline.md) 中留待后续切片的进程内关联、取消确认、核验和授权合同。ADR 0002 的虚拟时间规则保持有效。

## 1. 问题

原始 Mock 的能力白名单不能表达 Agent、Session、Task、Run、Action 之间的完整关系。白名单由调用者传入，不能单独充当可信授权系统。领域层还需要防止同版本的不同策略互相接受授权、参数被替换、撤销后继续使用旧 Context，以及同一个 Action 被重复消费。

生命周期需要区分取消请求、执行资源回收确认和未知结果核验。内存日志也必须有界。如果普通活动耗尽全部日志容量，系统会无法记录后续停止或结案。

Phase 0 的实现需要验证上述合同，同时保留 Phase 1 的持久化 Runtime 边界。进程内类型检查不能被描述为网络认证、OS 沙箱或持久状态恢复。

## 2. 决策

### 2.1 分离实体身份与权威控制

Agent、Session、Task、Run、Action 使用独立的类型化 ID。Invocation 固定绑定全部实体关联、安全域、能力版本、资源和参数。执行前用当前实体重新检查关联与状态。

可信 host 持有唯一权威记录，并串行协调控制操作与 dispatch。注册、授权、撤销、实体创建、状态转换和证据提交都是 host 控制平面接口，不能作为模型可调用的工具直接暴露。

Task、Run、Action 克隆只用于暂存或快照。host 不得把旧快照当作独立权威源，不得重用实体 ID。Session 克隆共享 `Arc<AtomicBool>` 关闭状态。host 仍需串行协调 Session 关闭与 dispatch；原子关闭标记不提供跨操作事务。

### 2.2 使用受限的进程内 AuthorizedContext

`Policy` 是默认拒绝的授权入口。当前只允许 Sandbox 内、已注册的 `SyntheticRead` 能力和 `synthetic:` 资源。Read、Write、Execute 和跨安全域授权继续拒绝。

Context 的字段私有，不实现 Clone，不提供序列化入口。它绑定同一个 Policy 的私有 issuer、策略 revision、GrantId、完整 Invocation、预算和到期时间。issuer 使用对象身份检查，避免仅比较 revision 时发生跨策略重放。

Grant 是可信 host 的配置，不是 Agent 自报的授权。签发 Context 时检查当前 Grant，消费时再次检查。任何成功的策略变更都推进 revision，使待消费 Context 失效。revision 溢出时不修改策略。

消费成功后把 ActionId 写入有界集合。该集合不淘汰旧 Action 来接受新请求；满额时拒绝。即使提前签发多个 Context，同一 Action 也只能消费一次。此保证限定于当前 Policy 实例生命周期，不构成跨重启或跨进程的持久单次执行保证。

参数采用有界的精确字节比较。当前 Mock 使用带版本和长度前缀的编码，覆盖输入、合成输出与虚拟工作时间，避免依赖调用方提供的摘要。`Arguments` 和 Context 的 Debug 不输出参数内容。

### 2.3 分离准入有效期与执行预算

`expires_at_ms` 只约束签发及消费时的准入有效性。到达截止时间即失效。它不是运行时租约，不触发对已开始工作的中止，也不替代 `max_duration_ms`。

并发、队列和成本预算通过可信负载快照做检查溢出的准入计算。输入、输出和时长由各自预算约束。当前 dispatcher 仅接受立即开始；排队决定返回 `WouldQueue`。当前代码不建立真正的队列，不更新全局预留，也不计量实际模型费用。

### 2.4 取消与核验使用实体证据

运行中的取消先进入 Cancelling。只有 `confirm_cancel` 接收 ResourcesReclaimed 证据后，实体才进入 Cancelled。OutcomeUnknown 只能通过 VerifiedSuccess 或 VerifiedFailure 证据结案。

Evidence 保存引用、种类和带类型的 subject。Task、Run、Action 分别核对 subject 的类型与 ID，拒绝把另一实体的证据用于当前记录。Evidence 由可信执行器或核验器提供。其构造方法不证明外部动作真实发生。

当前 dispatcher 使用 `mock:no-execution-resources` 作为 Mock 范围的取消证据，并分别绑定三个实体。其含义仅为该 Mock 没有分配真实执行资源。该引用不能用于证明 OS 进程回收或真实外部副作用未发生。

### 2.5 为生命周期关闭流程保留容量

每个生命周期最多保存 64 条 StateTransition。普通活动最多使用前 61 条。剩余三条可用于 Cancelling、OutcomeUnknown 和核验终态。合法的直接终态或取消确认可以提前结束该路径。

StateTransition 只是一份内存 journal。它记录 revision、起始状态、目标状态及可选 Evidence，不提供持久化、事务恢复或防篡改审计。状态转换使用预期 revision，拒绝旧版本并保持当前对象不变。

### 2.6 通过单 Action Mock 验证闭环

新增 `dispatch_mock`。它先校验当前实体与规范请求，在克隆中暂存状态，再消费 Context。执行使用消费所得的能力与预算。结果确定后提交三份实体状态，并返回关联实体的报告。

前置拒绝不部分修改实体，也不消费 Action。已通过授权的失败、超时、取消或输出超限都消耗本次 Action。低层 MockHarness 保持测试模拟器定位；它不能替代授权 dispatcher。

## 3. 备选方案与取舍

| 方案 | 决定与理由 |
| --- | --- |
| 只传入能力白名单 | 保留为低层 Mock 输入。它缺少可信签发方、实体和参数绑定，不能作为授权边界 |
| 只绑定策略 revision | 不采用。不同 Policy 可以具有相同 revision，必须同时检查 issuer 身份 |
| 只让 Context 不可克隆 | 不足以防止重放。可以在消费前签发多个 Context，因此还需要 Action 消费记录 |
| 用同一份无实体标记的 Evidence 确认所有对象 | 不采用。证据必须区分 Task、Run、Action，并绑定具体 ID |
| 日志达到 64 条后拒绝所有事件 | 不采用。普通活动可能使取消确认和核验无法记录，因此预留三条关闭容量 |
| Phase 0 直接引入数据库和真实调度器 | 延后。当前先固定纯领域合同和合成闭环；持久化与运行恢复属于 Phase 1 |

## 4. 后果与限制

当前代码可以在无外部副作用的条件下验证默认拒绝、精确绑定、撤销、重放、预算准入、生命周期关联和证据范围。纯 Rust 领域层不需要数据库、网络或操作系统执行权限。

其保证依赖可信 host 正确管理权威记录、唯一 ID、时间和负载。库不阻止可信调用方主动重建同 ID 对象，也不验证外部证据内容。公开控制平面接口不能直接接受模型指令。共享 Session 关闭标记也不消除并发调度中的时序问题。

Policy、消费记录和 StateTransition 均在内存中。进程退出后不能依靠这些对象恢复任务或证明动作已经执行。未消费 Context 也不能跨进程继续使用。当前逻辑预算不是 OS 资源限制，SyntheticRead 分类不是沙箱。

Phase 1 需要持久 Agent 注册、SQLite 权威记录、版本及证据持久化、事务队列与 Outbox、原子资源预留、重启核验和真实取消传播。任何真实 Harness 或 Provider 启用前，都需要独立的权限、隔离和资源生命周期验收。

## 5. 验证依据

详细合同及测试映射见 [DOMAIN-CONTRACTS.md](../DOMAIN-CONTRACTS.md)。主要代码与测试入口如下：

- [identity.rs](../../crates/pap-domain/src/identity.rs) 与 [lib.rs](../../crates/pap-domain/src/lib.rs)：标识边界、参数大小、调试脱敏及类型不互换的编译失败示例。
- [model.rs](../../crates/pap-domain/src/model.rs)：实体关联、当前父状态、共享 Session 关闭及 Evidence subject。
- [lifecycle.rs](../../crates/pap-domain/src/lifecycle.rs)：状态转换、revision、取消确认、未知结果核验、终态及 61 + 3 容量。
- [policy.rs](../../crates/pap-domain/src/policy.rs) 与 [policy/tests.rs](../../crates/pap-domain/src/policy/tests.rs)：私有 Context、跨策略拒绝、完整绑定、撤销、到期、重放和预算。
- [dispatch.rs](../../crates/pap-runtime/src/dispatch.rs) 与 [dispatch/tests.rs](../../crates/pap-runtime/src/dispatch/tests.rs)：授权闭环、参数篡改、拒绝无部分提交、失败分类和 Mock 取消证据。

独立静态审查发现并推动修复了日志关闭容量、Session 克隆关闭传播和 Evidence 实体绑定三项问题。修复后，在本文约定的 Phase 0 范围内未发现剩余静态审查阻塞。测试与 CI 的实际执行结果由验收记录单独维护；本 ADR 不把测试源码的存在视为已执行证据。

## 6. 回退

如撤回本决策，必须同时停用依赖它的授权 dispatcher，并回退对应领域代码和文档。低层 MockHarness 可以继续用于独立的合成时间测试，但不能替代本决策提供的授权检查。当前没有需要迁移的持久数据库或真实执行资源。该回退说明不授予删除用户数据或操作外部系统的权限。
