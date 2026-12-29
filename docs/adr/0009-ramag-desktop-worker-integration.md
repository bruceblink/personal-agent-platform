# ADR 0009（已撤回）：PAP 与 Ramag Platform 的联合执行架构

- 日期：2026-12-13
- 状态：已由所有者于 2026-12-29 撤回；仅保留历史审计用途，不是当前产品方向、合同或实施授权。
- 撤回决定：PAP 停止与 Ramag 联合开发，取消全部 J 阶段和 Worker/provider 集成路线。PAP 当前没有对此产品的运行时、协议或发布依赖。
- 原提案版本：J0/0.2（仅代表 2026-12-13 的历史产品方向和架构可行性审查）。
- 以下设计、检查和验收记录均为历史内容；原 J0/J1 状态不表示当前阶段仍在进行。
- 审计基线：PAP [aa445b80](https://github.com/bruceblink/personal-agent-platform/commit/aa445b80a7792ae2b3f8b1d0b5dd97a773546a95)，Ramag [af3010af](https://github.com/bruceblink/ramag-platform/commit/af3010af233cd81c97680f8b1124a6dfaf25f59b)。
- Ramag 实施设计：[Ramag Desktop Worker 集成](https://github.com/bruceblink/ramag-platform/blob/main/docs/09-pap-desktop-worker-integration.md)（[Ramag #45](https://github.com/bruceblink/ramag-platform/pull/45) 已合并）。
- 本 ADR 是联合架构的决策来源，不是第二份实施队列。PAP 以 [DEVELOPMENT_PLAN.md](../DEVELOPMENT_PLAN.md) 为实施队列，Ramag 以其 docs/01-development-plan.md 为实施队列。

> **已撤回：以下正文仅留作历史审计记录。** 不得将其当作当前产品合同、开发路线或跨项目实施授权。

## 1. 决策与非目标

PAP 是个人智能体的控制与编排平台；Ramag 是面向人和 AI 的本地专业能力平台，也是可选的 PAP Desktop Worker。保留独立仓库、进程、发布、工具链、用户数据及凭据。允许唯一明确例外：通过公开、版本化、经过授权的执行合同通信。PAP 不要求安装 Ramag；Ramag 不要求 PAP 在线或安装。两者不共享活动数据库、密钥或私有 Rust 类型。PAP Desktop 保留已验收的 D1–D3 成果与待完成的 D4 路线，管理全局 Agent、Task、Run、Worker、Routine 和审批；Ramag Desktop 管理专业工具、设备上的资源授权、执行和接管。不复制全局 Agent、记忆、模型、调度；不在 PAP 重做数据库、Git、SSH 工作台。首期不开发任意 Shell、生产写入、真实办公账号、通用远程文件系统、自动操作其他应用、动态插件执行或直接互联网监听。无需新协议仓库、共享 Cargo.lock、升级 GPUI 或替换 SQLite/redb。

## 2. 代码审计及可行性

PAP crates/pap-domain/src/policy.rs 已有 CapabilityDescriptor、ResourceBudget、Policy、私有 AuthorizedContext、authorize/consume；crates/pap-runtime/src/gateway.rs 的 CapabilityRequest 是 TasksList/SystemMetrics 固定合成枚举，明确无 OS/账号 I/O。不得把合成 Gateway 或内部 AuthorizedContext 作为网络授权凭证。新增经审查的 Provider 边界与远程授权适配；保持现有 S3 测试与原授权/隔离语义。根 Cargo workspace 及独立 apps/desktop 不变；S4-B 仍在真实 Harness 执行安全收敛中。

Ramag crates/ramag-app/Cargo.toml 无直接 GPUI Kit 依赖；ramag-app/src/lib.rs 有 ConnectionService、SshService、PluginTask、进程外插件协议等，ToolRegistry 管理工具可见性/顺序而非 AI 调用权限；ramag-domain/src/traits/git_driver.rs 有 RepoId 绑定 status；ramag-infra-system/src/service.rs 有独立采集线程及有界最新快照；ramag-bin/src/composition.rs 目前装配服务并打开 redb；ramag-infra-storage/src/lib.rs 的 RedbStorage 由系统凭据库管理密钥。可增量建设独立组合根与 capability 执行门面。不能推断现有 GUI 用例、插件宿主或取消接口已满足 Agent 安全。PAP 和 Ramag 均 GPL-3.0-only；仍须检查新增依赖与分发许可。Rust Edition/GPUI/存储差异由进程协议隔离，不要求统一。

J1 各自在隔离环境验证工程可行性。Ramag 独立构建无 GUI 入口，验证本地授权、真实只读采集、输出上限和实际回收。J1 隔离测试不得打开正常用户存储。正常用户存储的唯一运行时所有者、进程间通信身份及恢复验证安排在 J2。无法证明权限或回收安全时，禁用相应能力。

## 3. 权威合同与信任边界

PAP 维护 Worker transport/状态机/安全域与授权信封的唯一规范；Ramag 维护具体能力 ID、输入/输出、版本与副作用语义；MCP 是第三方客户端适配协议，不承担 Worker 租约或持久任务语义。双方通过 schema、固定编码/摘要/错误/状态测试向量、版本协商和兼容矩阵交付；禁止直接共享数据库或把内部类型序列化为协议。J0/0.2 是设计版本，不是已经冻结的 wire v1。J3 完成机器可读 schema、固定测试向量、规范化及认证输入设计，J4 实际接入前冻结并通过双端合同测试；明确区分可忽略的已声明扩展字段和未知必需字段，拒绝重复 JSON 键/非法 UTF-8/超量/不兼容主版本；不接受调用者声称的参数摘要。能力版本采用明确整数版本，PAP 的 u32 与 Ramag 映射；不以项目 Release 版本决定兼容性。

设备默认不连接，用户本地发起配对并核对 Manager 身份；Phase 4 使用已规划的 mTLS 独立设备身份、轮换和撤销。连接建立不是授权；出站连接为首选，不开放入站公网端口。配对密钥/证书与数据库/SSH 凭据隔离。Manager 只保存可公开且经授权的设备与资源句柄，凭据留在本机。鉴权、工具权限、资源权限、执行预算、数据出站权限分别检查，实际权限为 PAP 全局策略与 Ramag 本地策略交集。撤销、版本变更、租约过期在实际调用前重验。审批绑定 agent、worker、action、能力版本、资源句柄/代次、规范化参数摘要、预算、有效期和一次性消费；本地拒绝不能被 Manager、GUI、模型或 MCP 覆盖。全局审计与本地审计以 action ID 关联；不记录密码、Token、私钥、原始查询结果或未经许可的屏幕内容。结果中不可信日志、Diff、数据库内容不得作为系统指令。

## 4. Worker 合同设计（待 J3/Phase 4 冻结）

控制消息：Pair/Hello、CapabilitySnapshot、Heartbeat/Readiness、Dispatch、Accepted/Rejected、Cancel、CancelAck、Result/ResultAck、Reconcile、Revoke。名称为设计候选，不是已实现 API。Handshake 协商协议主版本、能力版本、平台、设备 ID、启动 epoch；能力/资源仅发布允许的元数据，明确离线/不支持/不可授权。Dispatch 至少绑定 protocol_version、request_id、task_id、run_id、action_id、attempt、agent_id、worker_id、worker_epoch、capability_id/version、resource_id/generation、security_domain、normalized_arguments、deadline、lease_id、fencing_token、budget、grant/approval reference、egress policy；服务端产生可信授权，客户端不自行填写权限。预算包含输入/输出字节、执行时长、并发/队列和能力专用限制。相对超时用单调时钟，绝对过期用明确时钟偏差界限；断线时默认不接受新调用或扩大授权。

Manager 拥有 Task/Run 状态、分配及 fencing 单调递增；Worker 持久化执行去重键、租约与本地状态，收到 Dispatch 先鉴权/校验并记账，再执行。相同 action/attempt + 规范参数摘要可返回既有记录；同键不同参数、旧 fencing、错误节点/epoch 必须拒绝。事件序号及结果摘要关联，Manager 持久化结果后 ACK，Worker 保留有界 outbox 并重送，不重新执行。状态至少区分 accepted、running、cancel_requested、cancelled（实际停止证据）、succeeded、failed、timed_out、rejected、outcome_unknown；取消请求/ACK 不等于停止或回收。断线、崩溃或副作用不确定进入核验，不承诺 exactly-once；未证明幂等的写操作不得自动重试。重新连接先对账再派发。超期、撤销、会话锁定、资源失效或审批拒绝不自动转为 Shell/Computer Use。具体持久化事务边界、崩溃点、事件大小、重试与时钟策略需通过 Phase 4 合同与负向测试固定。

## 5. 初始能力与最小原型

Ramag 在 0.11.0 正式发布验收和在途维护收口后，先验收 J1-A 的 `ramag.system.get_metrics`，再验收 J1-B 的 `ramag.git.status`。前者只输出 CPU 和内存摘要、采集时间与可用性，后者仅访问显式注册的临时仓库，以 `RepoId` 定位。候选预算为单并发、5 秒、输入 8 KiB、输出 64 KiB，待实测确认。授权拒绝、过期缓存、超限、取消竞争、资源回收和仓库文件一致性检查见 [Ramag 集成设计第 6 节](https://github.com/bruceblink/ramag-platform/blob/main/docs/09-pap-desktop-worker-integration.md#6-阶段对齐与验收)。

PAP Phase 1 的 `system.get_metrics` 仅返回标明 `source: synthetic` 的合成数据，绑定 `synthetic:system`。即使测试策略明确批准相同资源和参数，合成网关也必须拒绝上述两个 Ramag 能力 ID，任务保持排队，执行次数不增加。J2 再评估 `ramag.git.list_repositories`、`ramag.git.diff` 和 `ramag.database.describe_table` 的独立授权范围。

## 6. 交付顺序及验收

J0：双方审查/合并一致架构决策并更新各自主线计划；不等同于协议冻结。J1：PAP 按 S4-B→S5→S6→S7 推进，D4 仍依赖 S5；Ramag 完成 0.11.0 发布门禁及在途维护，随后按只读原型验证独立组合根、实际执行、取消、凭据和存储独占。J2：PAP Phase 2 Capability Registry/Provider；Ramag 本地 CLI、能力门面和可选 MCP stdio，统一权限、结构化错误、版本与结果。J3：PAP Phase 3 自动化/审批，双方制定 Worker wire 合同及测试向量，J4 实际接入前冻结并通过双端合同测试，验证有界状态、重放/过期/重复/参数变化/拒绝。J4：仅在 Phase 4 前置通过后接入 Ramag Worker，隔离测试设备实现 mTLS 配对、能力协商、租约、状态与结果 ACK、断线恢复。J5：Phase 5，保留 PAP 隔离浏览器路线；Ramag 提供已获授权桌面执行适配，优先结构化接口，必要时 Accessibility/视觉输入；平台逐一验收，锁屏、焦点变化、用户接管、停止后输入必须拒绝。J6：Phase 6 扩展 PAP 全局客户端与 Ramag 本地授权/监控，不重复 D1–D4。J7：Phase 7 产品化、安装、升级、兼容矩阵、独立发布和回滚。

联合 MVP：在隔离设备上由 PAP 发出一个经过双层授权的只读任务，Ramag 真实采集系统摘要及临时 Git 仓库状态，PAP 生成带设备/时间/能力版本/执行证据的报告；不需要真实 Harness 获准前越级调用，不把模拟/编译当联合验收。分别测试错误身份/资源/域、撤销、预算溢出、超时、取消及回收、断线、重复/乱序、旧租约、双端重启、结果未知、数据拒绝出站、无 PAP 独立运行。后续数据库等能力逐一另行验收。原 S4-B 真实 Harness 安全门禁、D4 依赖、各仓库 CI 及 Release 门禁保持不变。

### 6.1 J1 原型的独立验收约束（J0/0.2 审查增量）

Ramag Git 现有机器命令设置 GIT_OPTIONAL_LOCKS=0、core.fsmonitor=false，且有 64 MiB stdout 上限；这些是有用的既有防护，但当前 status 路径未提供请求级 5 秒终止或 64 KiB 采集上限。其共享阻塞线程池经 oneshot 回传，取消等待不能取消已经入队/启动的任务。系统 SamplingService 的 Drop 等待当前采集线程退出，不能据此证明有限时间抢占。J1 应在隔离环境证明更细粒度限额、子进程/线程回收、拒绝路径无副作用；若不可证明则缩小能力语义（例如使用明确时效的已有摘要）或保持禁用，不把超时/取消意图当作实际回收。详细源码位置与测试条件见 Ramag 实施设计。独立原型不要求 PAP Worker 已完成；J4 真实联合执行仍依赖 PAP Phase 1–3 和 Worker 前置门禁。

J5 保留 PAP 已规划的隔离 Windows 合成 Office 闭环；Ramag 的 macOS 优先原生验证仅是独立平台研发顺序，不替代该验收。

## 7. 实施队列同步与治理

保留 PAP DEVELOPMENT_PLAN.md 与 Ramag docs/01-development-plan.md 为各自唯一实施队列，不另建计划。原阶段候选先归档、不提前执行的历史决策见合并 PR #63；联合里程碑采用固定 SHA、合同版本、实际正负向证据、未验证项及回滚条件。独立存储、凭据、发布和安全门禁不变。

2026-12-13 联合 J0 验收（设计版本 J0/0.2，非 wire v1）：PAP [#63](https://github.com/bruceblink/personal-agent-platform/pull/63)、[#64](https://github.com/bruceblink/personal-agent-platform/pull/64) 与 Ramag [#45](https://github.com/bruceblink/ramag-platform/pull/45)、[#47](https://github.com/bruceblink/ramag-platform/pull/47) 已合并。固定回读基线 PAP [47730b435c5a64e55f335987a4e9851bd1b1e07a](https://github.com/bruceblink/personal-agent-platform/commit/47730b435c5a64e55f335987a4e9851bd1b1e07a)、Ramag [521f09992b265f01bb107d6e93e8c2290cf1e1fe](https://github.com/bruceblink/ramag-platform/commit/521f09992b265f01bb107d6e93e8c2290cf1e1fe)；两份权威计划、README、架构设计及 J0–J7 依赖一致。PAP #61 受测 b797d6766fd7c5c75b7ba47c07012c695252d91d 的 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260) 五作业及 [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261290) 两作业全部成功；真实 Launcher 和完整 S4-B 仍未验收。Ramag #46 受测 6bee18590234b3c382d04c149f2c42c54611e0a1 的 [主线 CI](https://github.com/bruceblink/ramag-platform/actions/runs/49067652576) 四作业全部成功，三个平台 Kafka 64 项回归各通过，#44/#46 P2 已关闭。CI 证据仅对应各自受测 SHA；后续纯文档不触发新 CI，不是 Release SHA 证据。

### 7.1 2026-12-13 配对关闭核验

双方已回读各自 `origin/main`，核对下列关闭提交均为主线祖先，且两份第 7 节中的设计基线和关闭记录一致。J0/0.2 的设计与计划验收已关闭。协议字段及跨仓库测试向量留到 J3 确定。

- PAP [0485e6d](https://github.com/bruceblink/personal-agent-platform/commit/0485e6da3830409a7a0e79baa58f78b4417c425f)，核对时主线为 `2c5542e4bb801e5769cc8ff6898a3e1f905ed742`。
- Ramag [f9012b3c](https://github.com/bruceblink/ramag-platform/commit/f9012b3c9496542b202d63bf885da733a81a2333)，核对时主线为 `0f292dbfea7d5154c83b2d2010428b48b24b376f`。

J1 两边独立验收，PAP S4-B 与 Ramag J1-A 中不依赖真实 Worker/J4 的切片可并行实施；交叉调用和真实 Worker 仍受各自前置及 J4 门禁约束。各自记录受测提交、平台、命令、实际输入与结果、失败路径、回收证据及未验证项。联合状态以两边实际结果为准，任一侧缺少证据时 J1 保持未完成。


2026-12-24 联合进度：PAP main `61d0486ad0305d96279807e7724c56d7b8edb9bf` 的 Rust CI #51544657306 五项成功，特权 job 159301702533 实际通过固定 Codex v0.167.0 无账户启动、initialize/initialized、EOF 双流排空及直接子进程退出 0；只关闭 main-only startup smoke 子切片，不关闭完整 S4-B 或 J1-A。后续 PAP 与 Ramag 可并行推进各自不依赖 J4 的安全实现与验收；真实 Worker 联调仍须等待双方前置。

2026-12-24 联合进度更新：PAP main `22688f2` 加入 feature-only 固定 helper 错误 gate 拒绝路径；特权 Rust CI #160 的正反向 markers 均通过，但外层 360 秒预算导致 step exit 124。main `6c6caf2` 将特权脚本总时限有界调整至 420 秒后，[Rust CI #161](https://github.com/bruceblink/personal-agent-platform/actions/runs/51558039974) 五项全部成功；特权 job [159346043484](https://github.com/bruceblink/personal-agent-platform/actions/runs/51558039974/job/159346043484) 实际核验 `wrong_gate_rejected=true`、EOF、helper 回收和 `codex_exec=false`，正常无账户启动亦通过。PAP S4-B、Ramag J1-A 和 J4 联合验收仍开放；该 probe 不是产品级 Launcher 或完整进程树回收证明。
