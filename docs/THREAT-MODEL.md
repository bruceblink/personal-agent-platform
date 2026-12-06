# Phase 0 最小威胁模型与验收映射

日期：2026-12-03。范围：领域对象、进程内授权、同步 Mock 分发，以及固定 Codex 版本的隔离协议探针。

本文件记录控制的位置、现有测试和结论边界。测试名存在于源码，不等于该提交的测试已经通过。实际命令、工具链、退出状态与 CI 提交以 [Phase 0 验收记录](PHASE-0-ACCEPTANCE.md) 为准。固定 Codex 的隔离协议验收已通过；该结论来自实际 CI，不以脚本审查、语法检查或 Mock 结果替代。

## 1. 资产与信任边界

需要保护的资产是授权范围、Task/Run/Action 的关联与状态、参数内容、执行预算、主机凭据、隔离环境外的文件和网络，以及验收记录的真实性。

可信主机持有 `Policy`，登记 Agent、能力与 Grant，并提供当前时间、准入快照和执行证据。模型文本、网页、邮件、文件、截图、插件结果及记忆属于不可信数据。它们不能调用策略登记接口，不能提供可信时钟或预算，不能自行签发执行证据。当前实现没有面向模型的控制面 RPC。

`AuthorizedContext` 是同一进程内的不可直接构造、不可序列化授权对象。它使用私有字段和签发者实例绑定来限制误用。它不是加密令牌，也不能隔离同一进程内的恶意 Rust 代码。`Evidence` 由可信执行器或核验器提供；其类型和主体绑定不证明观察内容真实。后续接入外部进程时必须验证证据来源。

当前 `Policy` 仅允许 `Sandbox` 域、`SyntheticRead` 类型和 `synthetic:` 资源。`Read`、`Write`、`Execute` 均不能获得 Grant。安全域枚举是策略输入，不代表操作系统隔离。低层 `MockHarness` 是测试模拟器；应用授权入口是 `dispatch_mock`。

## 2. 源码与测试定位

以下简称只用于压缩表格；`简称::名称` 表示对应文件中的真实测试函数。

| 简称 | 源码或测试位置 |
| --- | --- |
| `identity` | [pap-domain/src/identity.rs](../crates/pap-domain/src/identity.rs) |
| `model` | [pap-domain/src/model.rs](../crates/pap-domain/src/model.rs) |
| `lifecycle` | [pap-domain/src/lifecycle.rs](../crates/pap-domain/src/lifecycle.rs) |
| `policy` | [pap-domain/src/policy/tests.rs](../crates/pap-domain/src/policy/tests.rs)，实现见 [policy.rs](../crates/pap-domain/src/policy.rs) |
| `dispatch` | [pap-runtime/src/dispatch/tests.rs](../crates/pap-runtime/src/dispatch/tests.rs)，实现见 [dispatch.rs](../crates/pap-runtime/src/dispatch.rs) |
| `mock` | [pap-runtime/src/lib.rs](../crates/pap-runtime/src/lib.rs) |
| `probe` | [codex_protocol_probe.py](../scripts/codex_protocol_probe.py)；表格引用函数及 `passed(...)` 的场景名称 |
| `isolation` | [codex_protocol_isolated.sh](../scripts/codex_protocol_isolated.sh)；仅用于一次性 Linux runner |

## 3. 威胁、控制与现有测试

| 编号与威胁 | 当前控制 | 现有测试或探针场景 | 结论边界 |
| --- | --- | --- | --- |
| T01：主体混淆、错误父对象、关闭会话继续分发 | 独立 ID 类型；Run 校验 Agent/域/Session；Action 在分发前重验父对象和状态；Session 克隆共享关闭标志 | `identity::identifiers_reject_ambiguous_and_unbounded_values`；`model::run_requires_same_agent_domain_and_an_open_session`；`model::action_rechecks_parent_state_and_relationships`；`model::closing_a_session_invalidates_all_shared_handles`；`dispatch::authorized_dispatch_correlates_entities_and_records_all_transitions` | ID 解析不等于身份认证。分发前拒绝已关闭会话不等于关闭会话能终止正在运行的真实进程。 |
| T02：提示注入或请求数据自行扩大权限 | 策略由可信主机维护；未登记能力与未授权调用默认拒绝；禁止真实 Read/Write/Execute Grant；请求文本不修改能力白名单 | `policy::empty_policy_is_default_deny`；`policy::capabilities_are_registered_and_real_read_write_execute_are_not_enabled`；`mock::capability_matching_is_exact_and_input_cannot_grant_permissions`；`mock::empty_allowlist_rejects_without_advancing_time` | 当前没有解析外部文档、执行插件或暴露控制面。后续 Provider 必须保持这个边界，不能把模型生成的 Grant 交给主机执行。 |
| T03：授权后替换资源、参数或目标动作 | Context 绑定完整 Invocation；资源、能力版本和规范参数字节精确匹配；Mock 请求编码包含输入、输出与工作量；分发在消费授权前核对请求 | `policy::resource_arguments_and_version_must_match_exactly`；`policy::every_entity_identity_and_domain_is_bound_to_the_context`；`dispatch::request_tampering_is_rejected_before_consuming_or_transitioning`；`dispatch::canonical_request_encoding_is_unambiguous_and_bounded` | `ResourceId` 是不透明标识。字符串相等不证明文件路径规范化、符号链接安全、SSRF 防护或 TOCTOU 安全。真实路径和地址解析尚未接入。 |
| T04：过期、撤销后使用或重复消费授权 | 消费前重验签发者实例、策略修订、到期时刻、Grant 与当前负载；每个 Action 仅消费一次；账本满时拒绝新动作，不淘汰重放记录 | `policy::equal_revision_does_not_allow_cross_policy_replay`；`policy::revocation_disable_and_registry_changes_invalidate_pending_authorization`；`policy::expiry_is_exclusive_and_rechecked_at_dispatch`；`policy::one_action_cannot_be_replayed_even_with_multiple_contexts`；`policy::action_ledger_is_bounded_and_fails_closed_without_evicting_replay_history`；`dispatch::revoked_expired_and_closed_session_requests_do_not_execute` | 这是单进程内语义。账本尚未持久化；没有分布式撤销、执行租约、fencing 或重启后的去重保证。消费前撤销不证明已运行外部动作已经停止。 |
| T05：跨安全域调用与数据外传 | Grant 与 Agent、Invocation 的域必须一致；只接受 Sandbox 合成资源；当前 Mock 分发路径没有外部 I/O | `policy::cross_domain_and_input_over_budget_grants_are_rejected`；`policy::every_entity_identity_and_domain_is_bound_to_the_context`；`model::run_requires_same_agent_domain_and_an_open_session` | 尚无真实 Personal/Development/Office Provider、跨域传输或 Worker。今后必须在文件、网络、凭据和目标设备层实施域边界。 |
| T06：把取消请求、进程退出或未知结果误报为完成 | 生命周期区分 Cancelling、Cancelled、TimedOut、Failed、OutcomeUnknown；运行中取消必须由单独资源回收证据确认；证据绑定实体种类与 ID；未知结果只能显式核验，不能直接重排队 | `lifecycle::running_cancellation_requires_a_separate_acknowledgement`；`model::cancellation_and_reconciliation_evidence_are_bound_to_the_entity`；`lifecycle::unknown_outcome_only_closes_through_explicit_reconciliation`；`model::unknown_task_cannot_be_automatically_retried`；`lifecycle::terminal_outcomes_reject_late_events_and_revival`；`dispatch::failure_timeout_and_cancel_are_distinct_and_cancel_has_mock_evidence` | Mock 取消证据仅表示没有分配真实执行资源。成功字符串不证明业务完成；超时不证明副作用未发生。真实进程和外部结果必须单独观察。 |
| T07：无界输入、输出、并发、排队、耗时、成本或历史增长 | 参数字节上限；可信 ResourceBudget；消费前重验准入；整数溢出拒绝；Mock 使用确定性时限和 UTF-8 字节计数；历史有界并为取消/核验保留记录；协议探针限制帧、总输出与等待时间 | `identity::argument_storage_is_bounded_and_debug_is_redacted`；`policy::queue_concurrency_and_cost_admission_are_bounded`；`policy::load_is_rechecked_before_consuming_an_authorization`；`policy::revision_overflow_does_not_partially_mutate_policy`；`dispatch::live_admission_is_rechecked_without_changing_entity_records`；`dispatch::trusted_output_budget_blocks_output_and_consumes_the_attempt_once`；`mock::output_limit_counts_utf8_bytes`；`mock::deadline_is_exclusive_for_success`；`mock::extreme_time_values_neither_overflow_nor_iterate_per_millisecond`；`lifecycle::waiting_and_suspension_are_bounded_and_versioned` | 准入快照仍由可信主机提供，不是实际调度器或原子费用预留。Mock 在模拟执行前检查结果大小，不证明真实流式内存上限。探针限时不代替产品 CPU、内存、磁盘和模型计费控制。 |
| T08：继承主机凭据、读取宿主文件或访问外网 | Mock 无 OS 执行；协议探针要求新 mount/network/PID namespace、独立 procfs、切换并卸载旧根、最小环境、空合成 home、非特权 UID、无 capabilities 和 no_new_privs；不支持即失败 | `probe::isolation_checks`：`isolated unprivileged process, filesystem, credentials and network`；`probe::test_protocol`：`real sandbox starts a successful read-only control command`、`read-only sandbox rejects a controlled workspace write`、`networkAccess=false blocks tool networking while the local model peer remains available` | 这些断言已由限定 Linux 环境的真实 CI 验证，结果见验收记录。只读策略本身不能阻止读取敏感文件；外层文件系统隔离必须独立成立。该 Linux 探针不证明跨平台产品沙箱。 |
| T09：混淆协议、错误关联取消或未知审批自动放行 | 固定版本、release 摘要与导出 schema；区分响应、通知和服务端请求；检查 thread/turn/item/request ID；仅允许预期合成审批并返回 decline；异常请求中止；取消后另行记录进程观察与关闭回收 | `probe::schemas`：`fixed real binary exports the expected protocol schemas`；`probe::test_protocol`：`initialize ordering, repeated initialize and unknown-thread rejection`、`real model transport produces correlated streamed events and a completed turn`、`approval request is correlated, declined, and cannot perform its synthetic write`、`wrong-turn interrupt is rejected and the real active turn becomes interrupted`、`EOF shuts down the owned App Server and the controlled descendants are reaped` | 固定版本的真实协议 CI 已通过。`turn/interrupt` 的响应或 interrupted 状态不等于子进程已消失；探针分别保存 interrupt 后和服务关闭后的观察。CLI JSON 事件与 App Server 报文需分别解码；当前没有生产 Adapter。 |
| T10：照搬上游绕过策略、错误租约语义或不完整许可结论 | 固定来源与 blob SHA；独立实现；明确排除 SuperBot 的 bypass 参数和环境继承；不把 Arcane readiness lease 当执行租约；保留 PAP GPL-3.0-only | [上游参考登记](UPSTREAM-REFERENCES.md) 与 [机器可读来源证据](evidence/upstream-source-evidence.json) 的逐文件审查；此项没有冒充单元测试的自动许可认证 | 根许可证不覆盖所有依赖、vendor、素材和品牌。本次复制第三方实现范围为无。后续复用与二进制分发需要按实际内容重新审查。 |

两个编译失败文档测试还检查：`TaskId` 不能直接接收 `RunId`，调用方不能以公开字段构造 `AuthorizedContext`。它们只证明 Rust 类型边界。

参数内容从 `Arguments` 与 `AuthorizedContext` 的 Debug 输出中排除，对应 `identity::argument_storage_is_bounded_and_debug_is_redacted` 和 `policy::debug_does_not_expose_authorized_argument_contents`。这不是全局日志脱敏保证。`MockRequest` 和合成协议 trace 仍可包含测试内容，不得用于真实秘密或账户数据。

## 4. 验收证据与执行条件

实际协议证据见 [CI 46982947643](https://github.com/bruceblink/personal-agent-platform/actions/runs/46982947643/job/143828803273) 与 [结构化记录](evidence/phase-0-codex-protocol-20261203.json)。该次 interrupt 后三秒仍有真实父子进程，关闭本次独占 App Server 后才完成回收。通过结论要求保留这条完整边界，不能推广为 interrupt 自身终止工具。

领域与 Mock 验收使用仓库固定工具链，执行 `cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo clippy --workspace --all-targets -- -D warnings` 和 `cargo test --workspace`。各平台真实结果应绑定提交 SHA；跨目标编译不能替代原生运行。此文不固定测试数量，避免把旧批次结果当作新增测试已通过。

协议验收只从 [隔离探针说明](CODEX-PROTOCOL-PROBE.md) 指定的 CI job 进入。合成模型端点位于独立网络 namespace；不连接真实账户，不使用私人凭据、企业数据、真实桌面或付费模型额度。不得为了跑通而去掉 procfs、根目录、网络或用户权限隔离。

协议通过至少需要同一执行的版本和摘要、隔离断言、schema 摘要、关联协议帧、审批拒绝、真实父子进程启动与回收观察，以及正常 EOF 关闭记录。只检查写入失败而没有成功命令对照，会把“沙箱未启动”误判成权限保护；当前探针包含这个对照，已在实际 CI 中通过。

若真实执行缺少证据，应保留失败或未运行状态。不得把人工命名决策、许可证判断、单元测试和实际隔离结果合并为一个无条件的“全部通过”。项目所有者已于 2026-12-03 确认正式项目名称为 Personal Agent Platform（PAP）；商标清查未完成。

### 4.1 CI 启动器的信任边界

创建隔离的 CI 工作流和 `codex_protocol_isolated.sh` 属于可信测试设施。启动器先以 root 准备 namespace，再切换根目录和用户身份。探针中的降权与隔离断言约束受测 Codex 及其工具进程，不能约束启动器自身，也不能证明恶意 PR 代码受到 runner 沙箱保护。

特权协议作业只在 `main` 的 push 或选择 `main` 的 workflow_dispatch 上运行。PR 保留三平台 Rust 检查，并在 Linux 上执行 Bash 和 Python 语法检查；PR 中跳过的协议作业不算协议验收通过。启动器或探针变更合并后，必须读取该主线提交的实际协议结果，再更新验收证据。Rust 检查先用 `cargo fetch --locked` 获取锁定依赖，随后执行带 `--locked --offline` 的检查和测试。

此触发限制用于控制正常工作流的执行范围。它不阻止能够修改 workflow 或其他构建代码的贡献者改变运行命令。GitHub 托管 Linux runner 本身提供免密码 sudo；`contents: read` 和 `persist-credentials: false` 也不构成操作系统隔离。当前作业不引用业务 secrets，不使用自托管生产 runner。不得改为在高权限事件中检出并执行未经审查的 PR 代码。

2026-12-06 历史核查：main 分支元数据 protected=false，rulesets 查询 403；main-only 条件不是强制可信主线或不可信 PR 隔离证明。随后所有者明确只保留唯一长期 main，不要求分支保护、Rulesets 或另建独立可信入口，Phase 0-G 仓库治理要求据此关闭。现行信任假设是获授权维护者、普通审查、真实 CI 与证据核验；若未经授权来源影响工作流、特权准备或可信证据，必须按实际缺陷处置。不能推导任意不可信 PR 已被 runner 隔离。参见 [开发计划](DEVELOPMENT_PLAN.md)。不擅自公开仓库、改变订阅或削弱实际隔离。

后续如需运行不可信贡献者代码，必须另外设计可信启动器和独立执行环境，并验证宿主文件、网络、凭据及资源边界。不得把当前协议 fixture 的隔离结论推广到整个 CI。GitHub 行为依据官方的 [托管 runner 管理权限](https://docs.github.com/en/actions/reference/runners/github-hosted-runners#administrative-privileges) 与 [受损 runner 风险说明](https://docs.github.com/en/actions/concepts/security/compromised-runners)。

## 5. 后续真实能力的启用门槛

Phase 1 的持久化 Runtime 需要事务性状态记录、持久去重与预算预留、重启恢复和可信时钟契约。真实 Harness 需要平台对应的隔离与资源回收证据。现有进程内授权对象不跨进程传递。

文件和网络 Provider 需要在执行端解析并约束实际对象，防止路径逃逸、符号链接竞争、SSRF 与重定向外传。授权必须绑定操作和参数；执行时重新校验。不能只检查 `ResourceId` 的文本。

远程 Worker 需要独立设备身份、域绑定、执行租约、撤销、旧执行者隔离和网络分区恢复。Computer Use 需要输入仲裁与人工接管。它们均未由本阶段 Mock 或 Linux 协议探针实现或验收。

本威胁模型是本阶段的设计与覆盖记录。它不声称完成生产安全审计，也不把合成测试的成功推广到真实账户、外部副作用或未验证平台。
