# S4-B Production Supervisor Contract Proposal

> **Status: proposal, not frozen, and not authorization for production implementation.**
> This document is for owner review. It does not change ADR 0008 or authorize a
> production Launcher, process-spawn API, or production task execution.

> **Selected local-trial baseline:** the owner selected Option A for a bounded
> Linux-only local trial. The values and role split below apply only to fixed,
> isolated acceptance probes. They do not freeze the production supervisor
> contract or authorize a production Launcher or external Worker integration.
> Production installation trust, lifecycle semantics, aggregate enforcement,
> and complete process-tree reclamation remain open.

The existing fixed helper probes establish bounded evidence for individual
properties. They do not define the complete production supervisor contract.
Before implementation, the owner should decide and freeze the contracts below.
The recommendations describe evidence that should be reviewable and testable;
they do not select the owner's unresolved identities, values, or mechanisms.

## 1. Trusted Launcher and installation identity

**Recommended principle:** launch only a fixed, owner-trusted installation
whose identity is bound to the object actually used for execution. Define a
trust root for installation and updates, and verify the pinned version and
installation identity immediately before use. Keep executable, argv, cwd,
environment, inherited descriptors, and credential setup as closed sets, as
required by ADR 0008. Any mismatch or incomplete identity check must reject the
launch.

For the selected local trial, use only the exact fixed fixture digest supplied
by the test setup and verify that the sealed object is the object actually
executed. This is a reproducibility input, not a release trust root or a rule
that production Workers cannot update. Runtime worker discovery and artifact
release/update trust are separate concerns; neither registry discovery nor a
self-reported capability snapshot authenticates executable bytes.

**Production owner decisions remain required:** who installs and updates the
Launcher and how that identity is trusted; which actor constructs the
namespaces and lowers UID/GID/groups; which namespace, root/cwd, and descriptor
boundary is required; and whether a separate trusted Guardian/Custodian
participates in launch or observation. Do not infer these choices from the
current acceptance helper.

**Reviewable evidence:** positive and negative tests bind the trusted
installation to the executed object and reject changed/replaced identities,
unexpected credentials, namespace/root/cwd, or descriptors. A configuration
object or pre-exec check alone is not evidence of the post-exec identity.

## 2. Lifecycle and `OutcomeUnknown`

**Recommended principle:** freeze an explicit state machine for protocol
initialization, requests and notifications, interrupt acknowledgement, turn
terminal events, stdout/stderr EOF and drain, direct-child exit/wait, deadlines,
cancellation, and completion races. Specify which observations are required
for every externally visible terminal result and how simultaneous or late
events are resolved. An interrupt acknowledgement is not a turn terminal;
turn terminal is not process exit; process exit is not resource reclamation.

If the supervisor cannot prove which side effect or lifecycle transition
occurred, preserve `OutcomeUnknown`. A deadline, lost supervisor, ambiguous
race, or unproven stop/reap must not be rewritten as success or `Cancelled`.
Any retry behavior for `OutcomeUnknown` must follow the existing domain
contract, not infer that no side effect occurred.

For the selected local trial, one short-lived custodian exclusively owns the
direct child and performs the actual wait/reap. A guardian may observe and
fence, but does not take over reaping. Loss of either role or missing custody
evidence yields `OutcomeUnknown`, denies new trial calls, and does not
automatically transfer ownership or restore authorization. Cancellation gets
a 2-second grace period, then force-stop; allow 2 seconds to confirm direct
child reaping. If it is not confirmed, retain `OutcomeUnknown`.

**Production owner decisions remain required:** event precedence and allowed
transitions; whether a result can be reported before complete resource
reclamation evidence; which additional failures produce `OutcomeUnknown`; and
how restart/recovery records that state. The trial rule above is not proof of
full descendant-tree reclamation.

**Reviewable evidence:** deterministic transition tests for each event order,
including acknowledgement without terminal completion, EOF before/after child
exit, cancellation racing completion, and timeout while the child's state is
uncertain. Invalid or missing evidence must fail closed.

## 3. Numerical budgets and enforcement

**Recommended principle:** define finite budgets before production launch and
enforce them at the scope the contract claims. Use monotonic deadlines for
elapsed time. Do not describe per-process RLIMITs or current probe defaults as
aggregate limits.

The owner selected the following limits for the fixed Linux trial. Main has
accepted a subset for the no-account App Server probe. Production resource
accounting remains open.

| Budget | Selected Linux local-trial value |
| --- | --- |
| Time | startup/initialize 30 s; one run at most 120 s; 2 s cancel grace before force-stop; then 2 s to confirm direct-child reaping |
| Protocol and output | maximum frame 1 MiB; stdout 8 MiB; stderr 1 MiB; at most 8 queued frames; overflow or unavailable enforcement fails closed |
| Compute and kernel resources | Linux cgroup v2 `cpu.max=200000 100000` (2 CPU quota), `memory.max=1 GiB`, `pids.max=32`; per-process `RLIMIT_NOFILE=128` |

This profile applies only to the fixed Linux local acceptance path. Fail closed
if required Linux facilities (cgroup v2 delegation, pidfd, `clone3`, executable
sealed memfd, or the selected isolation capabilities) are unavailable. Do not
fall back to path execution or silently omit a limit. Capability-specific
budgets may be narrower than the 120-second outer run ceiling.

The fixed probe limits stdout and its decoder stream to 8 MiB, stderr to
1 MiB, each frame to 1 MiB, and the pending queue to eight request frames.
`StdioTransport` checks the stdout budget before decoding. A single 30-second
deadline runs from before helper spawn through the start gate, identity checks,
and `initialize/initialized`. The transport session ceiling is 120 seconds.
The fixed helper uses an exact per-process `RLIMIT_NOFILE` of 128. Other
synthetic paths default to 4 MiB for stdout and the decoder stream, 64 pending
requests, and 256 open files in the ordinary synthetic child profile.

`request_stop` sends SIGKILL directly and allows five seconds to reap the direct
child. The selected two-second cancellation grace and two-second reap
confirmation, cgroup v2 CPU/memory/PID enforcement, and complete descendant
reclamation still require implementation and evidence.

Production aggregate CPU/memory/PID/FD enforcement, scope/accounting rules, and
unavailable-mechanism behavior still require separate review and evidence.

The contract should say when accounting begins and ends, whether limits include
the supervisor/Guardian, and what evidence shows that the selected kernel
mechanism enforced each limit. Limit exhaustion or unavailable enforcement must
have a specified fail-closed result; it must not silently disable the budget.

## 4. Unique reaper and descendant reclamation

**Recommended principle:** assign exactly one authority to own child wait/reap
and reaper state transitions. Define an enforceable membership containing all
descendants, including a rule preventing them from escaping that membership.
The owner should choose the concrete mechanism and trusted actors; a PID
namespace census or direct-child wait by itself is not proof that every
descendant was terminated and reaped.

Define the termination order, who drains and closes both output streams, who
waits for each child, and what independently observable evidence establishes
that the full membership is empty. The owner must decide how an observer can
prove emptiness if PID 1 cannot prove its own post-exit state, including whether
a trusted Guardian/Custodian is required. Publish success or `Cancelled` only
after the frozen completion conditions and reclamation evidence hold. If a
descendant remains, the observer is lost, or emptiness cannot be proved, retain
an unknown/non-success outcome.

**Reviewable evidence:** exercise zero, one, and multiple descendants; delayed
exit; failed termination; stream EOF ordering; reaper errors; and observer loss.
Assert that success is impossible until every required wait and the selected
full-membership-empty evidence have succeeded.

## Owner review and freeze gate

The following production choices are proposed for review. The owner can accept
or revise each choice before the corresponding implementation starts.

| Decision | Proposed default | Evidence to require |
| --- | --- | --- |
| Installation and launch | A trusted installer provisions an approved pinned Launcher and App Server release. The Launcher constructs isolation, applies credentials and binds execution to the verified object. Keep update approval separate from launch. | Substitution after verification, wrong entry point, or incomplete isolation rejects launch. Observe the executed identity and credentials after exec. |
| Terminal result and cancellation | Use the durable cancellation revision to settle races. If cancellation commits first, retain late success evidence for reconciliation and keep the attempt on the cancellation path. Publish `Cancelled` only after confirming the stop and cleanup. Publish success after correlating the protocol terminal event and verifying cleanup. Preserve `OutcomeUnknown` when the result or cleanup remains uncertain. | Replay completion before and after the cancellation revision, acknowledge interruption without terminal completion, and exercise EOF before exit. Check that restart preserves the outcome and evidence. |
| Accounting scope | Keep the observer outside the per-run execution scope. Bind the App Server and all descendants to the scope before execution. Approve production limits separately from the trial values. | Observe kernel-enforced limits, overflow rejection, and absence of launch when delegation or required controls are unavailable. |
| Wait and cleanup ownership | One custodian owns wait and reaping. A separate observer checks scope emptiness and fences admissions on evidence loss. Recovery requires an explicit reconciliation record. | Exercise delayed descendants and custodian or observer loss. A direct-child reap and stream EOF alone must never produce a `ResourcesReclaimed` record. |

The fixed probe has main CI evidence for transport, startup/initialize, and
the per-process open-file ceiling. The production freeze gate still requires
resolving the identity/trust root and launch actor,
lifecycle precedence and unknown-state rules, aggregate enforcement, and the
unique-reaper/membership/empty-state observer contract. Record those decisions
in the appropriate ADR/plan before production-supervisor implementation. Until
then, continue only bounded feature-only acceptance probes that do not add
production launch or execution behavior.

The accepted Linux fixed-probe marker
`only_pid1=true census_at_exit=true` is a single procfs census at one point in
time after the direct child exits. It is useful bounded evidence, but does not
prove sustained isolation or `ResourcesReclaimed`.


## 2027-01-02 四项原则细化（待最终决定）

所有者同意按上述四项原则细化方案。此决定仅授权设计。具体安装身份、资源上限、生产实现范围、启动能力和发布仍未获批准。以下内容是建议，不是已经实现的行为。现有 [ADR 0008](adr/0008-fixed-codex-executable-view-and-trusted-launcher.md) 与 [领域状态规则](DOMAIN-CONTRACTS.md) 不变。

### A. 安装身份与职责

- 建议首版仅支持维护者通过独立安装流程批准的固定版本。运行期不自行下载、更新或选择可执行文件，不接受模型或客户端提供的执行路径。版本、发布来源、制品摘要、安装身份与批准记录必须匹配。
- 候选方案 A：本机维护者通过独立操作确认安装源和摘要，记录固定版本。候选方案 B：由签名发行与受信更新组件维护批准记录。建议首版采用 A，避免在信任根未确定时引入自动更新。具体安装者身份及签名根待定；仅有版本号或本地路径不是信任证明。
- Manager 负责批准记录、持久状态、并发准入及最终结果；Launcher 仅负责执行已批准的固定入口并核验隔离条件；Custodian 独占等待和回收职责；Observer 独立确认全部资源释放与准入封锁。上述职责划分仅是逻辑设计，不预设进程数量或平台实现。
- 任一身份、批准、隔离或观察条件缺失时不启动。已启动但证据丢失时，不授予下一次执行权限。原始凭据、模型输入及协议载荷不得进入日志或审计字段。

### B. 状态、并发与持久化规则

以现有 Task/Run/Action 的持久 revision 判定取消与终态竞争。监督器内部观察阶段不是新领域状态，不向 UI 增加未经确认的枚举。建议每条观察记录关联 Run、启动代次、事件编号、证据类型及必要时序，拒绝旧代次与重复结果。

- 准入：尚未运行且取消已提交，沿用现有执行前取消；没有有效批准或身份不匹配时拒绝启动。
- 启动与运行：先完成持久运行意图记录，再进入受控初始化。初始化确认不代表业务成功。任何中间结果均不能作为终态。
- 完成先提交：只有已关联的协议终态、所需输出记录及完整资源回收证据齐备，才能按真实结果提交终态。终态已提交后，迟到取消不改写结果。
- 取消先提交：保持 Cancelling，停止接收新的执行活动；迟到成功只作为核验材料，不直接改变本次状态。只有证明停止、回收和取消结果成立后才调用 confirm_cancel。不能确认副作用或回收时进入 OutcomeUnknown。
- 异常：interrupt ack、单路 EOF、直接子进程退出、时限到达均不能单独证明结束。缺失必要证据、存在无法解释的冲突或观察者丢失时记录 OutcomeUnknown；已知失败或超时也要符合其领域证据规则。
- 恢复：重启不自动接管仍可能运行的活动。不自动重试未知结果。先取得旧执行范围已停止的独立证据，再按现有恢复流程保留未知结果及代次。经明确核验后仅使用现有 reconcile 的 VerifiedSuccess 或 VerifiedFailure；不新增 OutcomeUnknown 到 Cancelled 的非法转换。

### C. 资源预算与首版候选

所有执行子进程必须一同受控；观察者和 Manager 使用独立预算。现有试验数值不得直接写为生产默认；下面仅作为下一次评审的测量起点。

- 时间：初始化 30 秒，单次运行上限 120 秒，取消宽限 2 秒，回收确认 2 秒。现有探针的实际停止行为仍与建议不同。
- 传输：单帧 1 MiB、stdout 8 MiB、stderr 1 MiB、等待队列 8 帧。取消与清理控制不得被正常使用的数据队列阻塞。超过预算记录真实失败状态；若无法证明最终结果则保留未知。
- 聚合资源：试验起点为 2 CPU 配额、1 GiB 内存、32 PID；每进程 FD 128。FD 上限不是整树共享上限，不能用 PID 与 FD 上限简单相乘宣称已具备实际聚合 FD 控制。生产数值及所需聚合指标待批准。
- 并发：首版建议默认最多一个本地运行，待实际测量并批准后确定并发与排队上限；不扩大现有调用权限。
- 备选：固定统一预算利于首版验收；按能力配置更灵活但增加配置和测试成本。建议首版优先统一有界预算，保留能力可进一步收紧的现有规则。
- 所有必要限制应在新活动开始前生效并持续到独立复核确认结束。平台不能提供所需保证时不启用真实执行，不降级为无约束模式。

### D. 单一回收者与独立核实

建议维持一名独占回收责任主体、一名独立观察责任主体。回收主体提交真实等待结果、关闭输出记录和停止确认；观察主体只读核实完整执行范围为空并确认该范围与原启动代次一致，不代替回收主体等待。Manager 仅在证据完整后提交 ResourcesReclaimed。不因观察者丢失而临时转移等待职责，不因直接子进程结束或单次进程列表为空而判定整树回收通过。

待确认：具体平台上的可信观察机制、独占职责归属、证据留存期限、观察或回收失效时人工恢复流程。建议首版先核验受控 Linux 配置，在其他平台证据不足时明确禁用真实执行。其他平台不阻塞文档设计，也不得被标为通过。

### E. 可独立复核的验证矩阵

所有新增验证使用固定合成数据和受授权隔离测试环境。优先后台测试，不使用真实账户、凭据、生产业务或主机前台。下列均是待执行的验收项目，不是通过结果。

1. **身份一致性**：正确固定版本接受；错误版本、缺失批准及不一致身份拒绝；核对运行记录与批准对象的一致性。版本更新需要独立批准。
2. **状态转换**：覆盖成功先提交、取消先提交、二者竞争、重复/迟到/旧代次事件、确认中断但结果缺失、两路 EOF 与退出不同顺序。核对最终状态、连续 revision、持久证据和禁止自动重试。
3. **恢复**：覆盖持久状态提交失败、进程异常退出、损失观察证据及重启。核对新准入被拒绝、旧记录保留，不凭空补造结果或恢复授权。
4. **预算**：正向证明限制实际生效；分别覆盖时限、单帧、累计输出、队列及聚合资源耗尽。未获得所需限制能力时拒绝执行。仅有配置数值不能通过。
5. **回收**：覆盖无后代、单个后代、多个后代、延迟结束和观察主体异常。只有完整独立证据才能记录资源回收；缺失证据不提交成功或已取消。
6. **门禁**：记录确切提交、配置与工具链、测试环境、实际命令、输出及失败项；旧探针证据不得替代真实生产路径验收。回退关闭候选入口，保持现有固定探针、业务数据与历史记录。

实施顺序：先确认 A–D 的待定决定，再分别建立有限、确定性的验证切片；每个切片验收后再进入下一项。S4-B 仍开放，不启动 S4-C。正式版本仍按 [Release 规范](RELEASE.md) 执行。

### 2027-01-02 取消中断恢复前置回归

复用现有 SQLite 存储与隔离合成数据。新增 [持久化回归](../crates/pap-storage/tests/durable.rs) 中的 `interrupted_cancellation_remains_unknown_after_abrupt_exit`。父测试先领取任务，独立测试进程持久化 Cancelling 后直接退出，不执行析构。重新打开数据库并执行现有恢复方法，验证进入 OutcomeUnknown；重复恢复不追加记录；拒绝旧领取凭据的迟到成功及不完整回收证据；再次打开后仍保持未知结果、未产生虚假执行结果、同 Agent 的待运行任务仍受阻。

macOS ARM64 / Rust 1.101.0 本地根工作区格式、编译、严格 Clippy 和测试均通过；其中 pap-storage 持久化测试 31 项。此证据仅证明实际 SQLite 事务、跨进程持久化及状态约束。该测试进程未运行 Harness 或其他执行子进程，不能证明生产监督器、操作系统整树回收、真实副作用结果或独立观察机制。S4-B 保持开放。

### 2027-01-02 恢复事务失败回归

新增 [持久化回归](../crates/pap-storage/tests/durable.rs) 中的 `recovery_write_failure_rolls_back_unknown_state_and_retains_claim`。仅在独立临时数据库安装测试触发器，令恢复事务更新领取代次时产生真实 SQLite 约束错误。移除触发器并重新打开数据库，核对取消状态、版本、事件、待发事件、领取记录、任务代次及预算保留；失败不得留下部分恢复写入。清除故障后恢复为 OutcomeUnknown，领取资源仍保留，重复恢复不产生新事件。macOS ARM64 / Rust 1.101.0 根工作区格式、编译、严格 Clippy 及 149 项测试通过，其中持久化测试 32 项。此验证不使用 Harness，不证明生产回收能力，也不修改正式 Schema、运行逻辑或隔离配置。

### Fixed trial CI evidence

The preceding fixed probe with the explicit 1 MiB stderr limit was accepted
on main `669683b0bf2fb62d346121c6a60f4df4142f0517`; [Rust CI 51787586684](https://github.com/bruceblink/personal-agent-platform/actions/runs/51787586684)
has five successful jobs including the actual main-only no-account probe.
Main `a1306d0` passed all five Rust CI jobs. The Linux privileged probe logged
`PAP_TRUSTED_APP_SERVER_TRIAL_NOFILE=PASS soft=128 hard=128 pre_exec_observed=true post_init_observed=true`.
These observations verify the direct child's per-process open-file ceiling at
both points. [Linux privileged job](https://github.com/bruceblink/personal-agent-platform/actions/runs/51822207453/job/160211557791)
