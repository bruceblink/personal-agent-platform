# Personal Agent Platform — 主线开发计划

2027-01-02 更新。本文件是唯一实施队列。[产品与系统架构设计](DESIGN.md)定义产品边界。验收记录和架构决策不另行排期。

## 当前执行状态

首版仍以 Linux 服务端独立完成一次定时任务并在重启后恢复为目标。服务端与桌面并行推进，不把桌面离屏测试当作服务端或原生窗口验收。

- **服务端 S4-B：等待具体设计决定。** [PR #97](https://github.com/bruceblink/personal-agent-platform/pull/97) 已细化四项原则。下一步按第 3.1 节确认安装身份、终态顺序、资源限制和回收证据；在此之前不启动生产监督器或 S4-C。
- **桌面 DU2：只读历史已接入，macOS 原生交互待验收。** [PR #93](https://github.com/bruceblink/personal-agent-platform/pull/93) 接入可选窗口，[PR #95](https://github.com/bruceblink/personal-agent-platform/pull/95) 补齐异常恢复和分页提示。后续离屏进展见第 3.3 节。下一步在独立 macOS 环境验证 Rune 原生交互、性能与退出回收。仅开发 Rune，不再要求运行旧客户端。
- **发布准备：** [PR #96](https://github.com/bruceblink/personal-agent-platform/pull/96) 已将独立 Rune 工作区纳入版本核查。这不代表最终提交已通过发布预检。完整 Runtime MVP 和桌面产品均未验收。

### 首次发布目标与验收顺序

工程版本 0.1.0 尚未发布。以可独立使用的 Phase 1 服务端 MVP 为首个正式版本的建议范围。版本号、具体系统版本和架构、签名主体与分发物待确认。不以开发预览代替正式版。

1. 服务端已完成 S1、S2、S3 和 S4-A。先取得第 3.1 节的四项决定，完成 S4-B 的隔离和回收验证，再依次完成 S4-C 中断、S4-D 真实适配器、S5 管理接口和 S6 定时任务。
2. 按第 3.2 节逐项验收 S7。必须实际完成定时触发、工作准备报告、持久化与重启恢复，不能用 Mock 结果代替。
3. 桌面并行推进 DU2。优先离屏回归，不操作用户前台。DU3 和 D4 分别遵守第 3.3 节的前置条件。S7 不依赖完整桌面；若首发包含桌面资产，须另验收实际分发的入口和平台。
4. 发布准备先核对根、桌面共享库与 Rune 三个现存工作区清单和锁文件。范围获批后再单独提交版本准备 PR。按 [Release 规范](RELEASE.md) 在同一最终 main 提交上取得 Rust CI、Desktop CI、只读预检、实际安全记录、产物复验和签名证据。分发 Rune 时另核对同一提交的 Rune CI 和原生证据。未获授权不创建标签或发布。

第 4 至 9 节保持原顺序。后续功能不提前纳入首版；安装、恢复、回滚和许可等实际发行要求不推迟。第 10 节的查询研究不阻塞首版。

## 1. 执行与验收规则

- PAP 是独立产品。保持领域、应用、基础设施和组合入口的依赖方向。首期采用模块化单体，按实际职责增加库。
- 双轨并行。服务端从 S4-B 继续。桌面只推进 Rune：DU2 原生验收、DU3 启动与回退验证；D4 联调还需 S5。
- 每轨只执行最早满足前置且获准的切片。共享接口、工作区、锁文件和 main 由唯一责任主体协调。
- dot 是长期研发责任主体。所有者明确授权的当前会话可执行指定切片。开始前核对在途工作，避免并行写入。
- 任务、执行尝试、操作和会话分别记录。进程退出不证明业务成功，超时不证明副作用未发生。
- 默认拒绝，按主体、能力、资源、参数、安全域和期限检查授权。模型输入和外部数据不能授予权限。
- 并发、队列、时间、字节与成本均有上限。取消须传播并确认资源回收。结果未知时保留证据，不自动重试。
- 不用真实办公账户、私人凭据、企业生产数据或主机桌面做自动化测试。真实外部操作须独立授权。
- 每个切片记录范围、提交、普通审查、实际测试命令与结果、未验证项和回滚条件。修复实质缺陷后重跑受影响检查。
- Codex 独立 Security Review 常规检查已按所有者决定取消。普通审查、实际安全回归和缺陷处理仍须保留。
- 已合并、历史通过、取消和跳过分别记录。未执行的检查不能记为通过。发布另按 [Release 规范](RELEASE.md) 核验确切 SHA。

### 工具与边界

- 开发和验收固定 Rust 1.101.0。桌面清单的最低 Rust 版本仍为 1.100.1。
- 工程版本为 0.1.0，尚无正式发布。自有代码与文档采用 GPL-3.0-only。
- 根工作区包含 apps/cli 和三个共享库。Rune 位于 apps/desktop/rune-du0。父目录 apps/desktop 只提供共享库和合成快照示例。三个工作区各有锁文件。
- SQLite 使用 rusqlite 0.43.0 bundled，migration 1 保持不变。异步服务须隔离同步数据库读取。
- 按风险运行格式、检查、严格 Clippy、测试与构建。桌面分别验证默认与 history 功能。原生窗口证据单独记录。
- CI 路径以工作流为准。纯文档变更按现有规则处理。正式发布仍须取得 Release 规范要求的全部实际证据。

## 2. 已交付基线

下表只列已验收范围。旧版完整提交、失败记录和测试日志见各阶段记录和第 11 节。DU1 的受测提交为 800468c。

| 范围 | 已验收内容 | 证据 |
| --- | --- | --- |
| Phase 0 | 领域、授权、Mock 与限定 Linux 协议验证 | [Phase 0](PHASE-0-ACCEPTANCE.md) |
| Phase 0-G | 单一 main 治理决定已关闭，不证明新的隔离能力 | [旧版记录](https://github.com/bruceblink/personal-agent-platform/blob/56a92f25a7a274e71f1506cf05a1ee3a250af9cc/docs/DEVELOPMENT_PLAN.md) |
| S1 | SQLite 显式初始化、已有库打开、有界只读快照 | [S1](PHASE-1-S1-OPENING-ACCEPTANCE.md) |
| S2 | CLI 参数预检、提交、查询、取消与确认 | [S2](PHASE-1-S2-CLI-ACCEPTANCE.md) |
| S3 | 合成 Gateway、Tasks/System 与权限拒绝 | [S3](PHASE-1-S3-GATEWAY-ACCEPTANCE.md) |
| S4-A | 固定 Codex 协议解码、关联与拒绝 | [S4](PHASE-1-S4-HARNESS-ACCEPTANCE.md) |
| D1 | GPUI 原生窗口和六页导航 | [D1](PHASE-1-D1-DESKTOP-ACCEPTANCE.md) |
| D2 | GPUI 合成筛选、详情、刷新和错误 | [D2](PHASE-1-D2-CLIENT-ACCEPTANCE.md) |
| D3 | GPUI 显式稳定快照只读、分页和来源切换 | [D3](PHASE-1-D3-READONLY-ACCEPTANCE.md) |
| DU0–DU1 | Rune 六页、合成任务工作台、筛选、关联事件、刷新与退出的合成和离屏范围 | [DU1](PHASE-1-DU1-RUNE-ACCEPTANCE.md) |

S4-B 的安全暂存、只读冻结、直接子进程、身份、描述符、根目录、挂载、网络及固定入口探针已有分项证据。参见 [传输](PHASE-1-S4-B-TRANSPORT-ACCEPTANCE.md)、[冻结视图](PHASE-1-S4-B-FIXED-EXECUTABLE-VIEW-ACCEPTANCE.md)、[入口绑定](PHASE-1-S4-B-FROZEN-ENTRYPOINT-BINDING-ACCEPTANCE.md) 和 [合成身份](PHASE-1-S4-B-SYNTHETIC-FROZEN-IDENTITY-ACCEPTANCE.md)。这些结果不证明生产监督器或整树回收。

## 3. Phase 1 — Agent Runtime MVP

### 3.1 服务端执行轨

S1–S3 和 S4-A 不重复实施。S4 完整验收后推进 S5、S6、S7。桌面联调不阻塞服务端 MVP。

#### S4-B — 固定探针与生产决定

生产方案尚未冻结。所有者已同意按四项原则细化设计。[生产监督器提案](PHASE-1-S4-B-SUPERVISOR-OWNER-REVIEW.md) 增加 2027-01-02 评审建议、候选数值、状态规则及待执行验收矩阵。具体安装与信任身份、资源预算、回收与观察机制仍需确认。设计确认不等于授权生产启动。

1. 确定可信安装和更新来源、Launcher 身份，以及隔离、凭据和描述符由谁构造。
2. 确定协议终态、取消、超时、EOF 和退出的优先顺序，以及未知结果的持久恢复。
3. 确定 App Server 与全部后代的资源范围、数值和内核强制方式。限制不可用时拒绝启动。
4. 确定唯一等待与回收者、后代归属、观察者及完整进程树为空的证明。证据丢失时拒绝新调用。

所有者记录决定后，才可按批准范围实现。决定前只允许既定固定探针。固定时点检查不能证明持续网络或描述符隔离。

已验证的存储行为（不代表生产进程已回收）：[PR #98](https://github.com/bruceblink/personal-agent-platform/pull/98) 验证取消中断后重启，结果保持未知，不接受旧领取凭据返回的成功。[PR #99](https://github.com/bruceblink/personal-agent-platform/pull/99) 验证 SQLite 恢复写入失败时整笔事务回滚。清除故障后可重新恢复，重复恢复不追加事件，已占用的资源额度仍保留。见[持久化测试](../crates/pap-storage/tests/durable.rs)。

S4-B 退出须验证产品隔离、独占监督器和协议 driver。验证有界 stdio、单调时钟和队列，以及持续网络、FD 和进程组资源控制。正向、拒绝、故障与回收测试都须有实际证据。未通过时不进入 S4-C。

Linux Option A 只用于固定本地试验。现有固定探针的启动和初始化时限为 30 秒，会话上限为 120 秒。单帧 1 MiB，stdout 8 MiB，stderr 1 MiB，等待队列最多 8 帧。

固定 App Server 探针已验证每进程 RLIMIT_NOFILE 为 128。现有 request_stop 直接发送 SIGKILL，直接子进程回收预算为 5 秒。

试验目标为先给取消 2 秒宽限，再强制停止并用 2 秒确认直接子进程回收。cgroup v2 的试验目标为 cpu.max=200000 100000、memory.max=1 GiB、pids.max=32。尚未据此证明聚合限制或完整后代回收。

试验目标要求缺少所需隔离、pidfd、clone3、可执行 sealed memfd 或资源限制时拒绝启动。Cancelled 须有实际停止与资源回收证据。无法确认结果或回收时保留 OutcomeUnknown，不恢复授权。见 [固定试验记录](PHASE-1-S4-B-SUPERVISOR-OWNER-REVIEW.md)。

#### S4-C 至 S6 的前置与验收

后续服务端切片按下列前置推进。

- S4-C 在 S4-B 完整验收后验证真实 interrupt、终态竞争、双流 EOF、受控终止、整树回收和结果持久化。崩溃、超时和迟到结果须明确处理。未知结果不自动重试。
- S4-D 在 S4-C 通过后，用获准的隔离 Linux 启动路径和本机合成模型验收 Codex 0.167.0 产品 Adapter、审批拒绝、预算、故障、取消和整树回收。保留原协议探针，其他平台隔离分别验证。
- S5 在完整 S4 通过后组合 Runtime、Gateway 和 Storage，提供 Agent 管理及任务提交、查询、取消。REST/CLI 与 SSE 支持游标、快照恢复、Outbox 至少一次投递和确认。验证重复、乱序、断线、背压及慢消费者。隔离同步 SQLite I/O，明确拒绝、版本冲突和未知结果。
- S6 在 S5 通过后实现单个可恢复定时任务、模拟时钟、事务触发、去重和预算。验证时钟变化、重启、重复触发和事务失败不产生重复副作用。

### 3.2 S7 与 MVP 退出条件

S6 通过后执行 S7。S7 不依赖 D4 或完整 GUI。完整 Computer Use、真实 AI Quota 和多租户不属于首期。

1. 创建长期 Agent，在授权隔离的合成环境验收一个真实 Harness Adapter。Mock 只作中间证据。
2. 持久保存任务和执行记录，验证严格状态转换、取消、资源回收和重启恢复。
3. Tasks/System 只读能力执行真实授权检查并限制结果。
4. 模型不能绕过工具权限与隔离。隔离不足时拒绝敏感操作。
5. 一个定时任务具备可核验的原子触发与去重。
6. REST/CLI 与实时事件形成闭环，不依赖完整 GUI。
7. 验收定时触发、持久队列、Runtime/Gateway、工作准备报告和 CLI/REST/SSE 的端到端流程。报告由合成待办和允许的系统指标生成，结果与证据持久保存。
8. 核对 Phase 0-G、S1–S6 和本节证据后关闭 S7。完成普通审查、负向回归、适用 CI 和回滚记录。未验证平台不启用真实执行。

[工作准备报告的产品验收样例](DESIGN.md#长期职责与每日工作准备)使用五条合成项目线，区分报告生成、信息覆盖和待决定事项。首版验证报告与重启恢复，不要求真实仓库、审批写入或桌面联调。其余样例仅用于后续设计评审。

### 3.3 桌面端提前实施轨 — Phase 1-D1 至 D4

Rune 是唯一桌面开发路线。D1–D3 仅保留历史证据及仍适用的功能要求，不作对照或回退目标。复用客户端状态、只读适配器与领域标识，不在界面实现任务执行或权限判断。现有共享代码、锁文件、CI 与发布检查不因路线调整而删除。

DU0–DU1 只关闭合成和离屏范围。真实窗口、读屏、输入法与性能尚未验收。

#### DU2 — 只读快照与 macOS 原生验收

- [PR #90](https://github.com/bruceblink/personal-agent-platform/pull/90) 已合并默认关闭的 history 库功能，复用 HistorySession、HistoricalBackend 和启动参数解析。
- 默认构建不链接存储或运行时。两种构建均不链接 GPUI。相关 CI 输入覆盖共享源码和构建配置。
- 后台读取由 `HistoryReader` 独占，不排队。失效后丢弃迟到结果，读取线程结束并经 `join` 确认回收后才能再次请求。关闭后拒绝新读取；超时不能视为已回收。
- 该对象由非 UI 线程持有。窗口退出时应先调用 `begin_close`，继续轮询至 `is_closed`。底层文件读取没有强制取消保证，不能在 UI 线程等待或销毁仍有任务的对象。
- [Rune 历史窗口](../apps/desktop/rune-du0/README.md) 通过独立线程管理读取。已接入刷新、翻页、任务选择、重置、来源切换和关闭处理。Rune 离屏回归覆盖损坏文件、超过 64 MiB 的文件、重置后恢复至空页，以及翻页时的无障碍状态。继续验证 macOS 原生交互与性能。不得自动回退为合成成功。
- 只接受可信调用方显式提供的稳定独立 rollback-mode 快照。上限 64 MiB，每页 1–128 条。拒绝 WAL、sidecar 和 URI。--history 无路径时显示未配置，不读取文件。
- 历史事件是全局记录，不能冒充任务专属事件。路径变更需重新启动。客户端不创建快照、不写库、不启用 Manager。

**离屏已验证的范围**

- PR #100 至 #102：合成快照出现 SQLite 附属文件或在翻页间消失时拒绝读取，恢复后可重试。首批 128 条、末批 2 条分别核对。保留对快照与附属文件字节不变、重复请求、迟到结果、来源切换和退出回收的回归检查。
- PR #103 至 #107：[历史窗口测试](../apps/desktop/rune-du0/src/history_host_tests.rs) 隔离并发样本，核查刷新成功、失败及连续刷新后停止定时轮询。[离屏工作流](../.github/workflows/rune-du0.yml) 每个平台运行三轮，每轮刷新 100 次，每页 128 条；[核验脚本](../apps/desktop/rune-du0/scripts/verify_refresh.py) 从原始样本复算分位数。此结果不能证明原生界面延迟或整机空闲功耗。
- [PR #107](https://github.com/bruceblink/personal-agent-platform/pull/107) 的 [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/53233661259) 和 [Rune DU0](https://github.com/bruceblink/personal-agent-platform/actions/runs/53233661132) 在 Ubuntu 与 macOS 上共四项通过。此处只记录 PR 检查，不替代最终发布提交验收。

**下一步：独立环境原生验收**

- 不操作用户前台。在 Rune 使用同一份 130 条事件的合成快照，按 128 条分页，依次验证满页、末页、刷新失败后恢复、切换来源和退出，记录平台、提交、工具链、输入与实际结果。缺少独立环境时记录待测项目，不重复采样来代替原生验证。
- 在 macOS 验证原生窗口、键盘、中文输入法、VoiceOver、焦点、缩放及关闭后重开。固定 Mac、提交、工具链、构建模式、主题与输入序列，至少三轮。分别记录样本数、冷启动、滚动与输入延迟 P50/P95/P99、CPU、峰值内存和线程回收。首轮建立 Rune 自身基线，后续对比同条件已验收的 Rune 版本；不从三轮总耗时推算操作延迟分位数。证据不足时 DU2 保持开放。
- Windows 和 Linux 桌面端放缓，不取消。保留现有适配、回归检查和验收记录，暂不新增原生环境建设任务。两端原生验收不作为当前 DU2 或首发的前置条件，也不标为已通过。恢复排期后分别补验。Linux 服务端验收和仓库必需的 CI 检查不变。

#### DU3 — Rune 启动与回退

- DU2 通过后验证 Rune 独立构建、启动参数、默认演示与显式只读历史模式。核对依赖、许可证和发布清单；此项不授权发布。
- 回退演习只恢复先前已验收的 Rune 构建；首次无可用版本时停止分发，保留业务数据。逐项核对共享库、Rune 两种构建、测试覆盖与发布预检。

#### D4 — Manager 联调

- 前提为 DU2 的 Rune 只读路径验收通过，以及 S5 对应 API/SSE 验收。D4 不额外依赖 DU3。
- 验证连接、断线恢复、游标、重复事件、权限拒绝、提交和取消回执。真实状态由 Manager 提供。
- 客户端退出不表示任务终止。未知结果须核查，不自动重新提交。

## 4. Phase 2 — 个人能力

在 S7 完整验收后扩展 Capability Registry、Provider、MCP Adapter 和细粒度授权。先实现 Calendar 与 AI Quota 只读能力。按需求评估 Mail、Files、Documents。

验证超时、并发、请求合并、退避、缓存、陈旧结果和撤销。未知额度与真实零额度分别表示。真实账户须独立授权。

## 5. Phase 3 — 事件自动化

在 Phase 2 对应能力验收后实现事件日志、订阅、确定性过滤和 Routine。

验证事务触发、去重、冷却、限流、循环检测、重试退避、重启和失败恢复。受控草稿写入须单独授权。审批绑定具体操作及参数。过期、撤销、重放或参数变化均拒绝。

## 6. Phase 4 — 远程设备

按前序能力与调度验收推进设备配对、mTLS、独立身份、版本协商、心跳和重连。

使用 PAP 自有 Worker 和隔离合成节点验收只读任务。验证断线恢复、重复分发、结果确认、安全域准入、过期执行权限、撤销和取消。未知副作用先核验，不自动重试。

## 7. Phase 5 — Computer Use

在已授权隔离环境先验证浏览器结构化读取，再按需求验证 Windows 交互会话及 macOS、Linux 适配。

限制目标应用、输入、屏幕和数据范围。验证锁屏、注销、焦点变化、人工接管、紧急停止和回收。

首个办公闭环只用隔离 Windows 合成数据。查询日程与邮件，汇总测试表格，生成文档草稿并由用户审核。禁止自动发送。

## 8. Phase 6 — Rune Desktop

在 D4 联调和 Rune DU0–DU3 验收基础上扩展 Agent、任务、Routine、Worker、审批、能力、产物和审计界面。

验证异步交互、事件恢复、来源与隐私提示、人工接管及客户端关闭后任务继续。复用 Manager 状态，不直接写活动数据库。

## 9. Phase 7 — 产品化

完成自托管安装、配置、诊断、备份恢复、升级回滚、许可、安全审计和使用文档。验证新用户按文档完成安装、配对、授权和首个工作流，升级与故障恢复可复现。

版本准备核对清单、锁文件、变更记录和部署说明。按 [Release 规范](RELEASE.md) 对最终 main SHA 验收适用产物与签名。未获授权不创建正式发布。

## 10. 研究与质量

### Query Runtime 条件研究路线

现有固定读取是基线。QR0 需独立授权，尚未启动。前置概念验证不等于 QR0 通过。

- QR1 依赖有价值的 QR0 实测、S7 完整验收和明确立项决策。若获准，先验证最小资源目录与授权读取。
- QR2 依赖 QR1，研究有界 Query IR、取消回收与直接接口对照。
- QR3 依赖 QR2 和 Phase 2 对应身份及策略验收，再评估合成 MCP。
- QR4 依赖 QR3，只有文本表达确有收益才评估语法入口。
- QR5 依赖 QR2 和 Phase 3/6 对应验收。历史读取另依赖 DU2 只读验收。Rune 查询交互另依赖 Manager、DU3 和 D4 对应验收。
- QR6 依赖 QR3、相关 Phase 2/4/5/7 验收和独立需求决策。

查询须先在源端核验主体、行和字段权限，再排序、聚合和输出。取消须确认任务回收。拒绝和超限不返回不可见数据，不回退到无界读取。

所有编号仅表示条件关系，未排期。PAP 不绑定 Operlith，不恢复 Ramag 路线。详见 [ADR 0011](adr/0011-resource-query-runtime.md)、[查询设计](DESIGN.md#资源查询运行时) 和 [前置实验](QUERY-FEASIBILITY-ASSESSMENT.md)。

### 验证方法

- 领域与存储检查事务、迁移、重启、幂等和终态保护。
- Runtime 检查权限撤销、并发、超时、取消竞争、进程树回收及未知结果。
- 桌面检查来源切换、焦点、无障碍顺序、空态、错误和原生窗口。离屏不证明读屏或实际 GPU。
- 使用合成数据、模拟时钟、隔离测试服务与故障注入。记录实际平台和命令退出状态。
- 性能记录延迟分位数、峰值内存、资源回收和成本。先测量，再决定目标。

## 11. 证据与回滚

最近的桌面功能基线为 [eab57ccf52e2f77066e8a8ca634208298d3efba2](https://github.com/bruceblink/personal-agent-platform/commit/eab57ccf52e2f77066e8a8ca634208298d3efba2)。[Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/53090410263) 和 [Rune CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/53090410275) 通过。这些运行不能替代最终发布提交的验收。

此前的代码基线为 [878eec8ac0f42e4a1e232020fdeaed6605d33907](https://github.com/bruceblink/personal-agent-platform/commit/878eec8ac0f42e4a1e232020fdeaed6605d33907)。[Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52982547867) 与 [Rune CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52982547812) 在 Ubuntu 和 macOS 上共四项通过。这不代表原生窗口、输入法、辅助功能或 Windows 已通过验收。

历史失败与固定版本证据可从 [Git 历史](https://github.com/bruceblink/personal-agent-platform/blob/878eec8ac0f42e4a1e232020fdeaed6605d33907/docs/DEVELOPMENT_PLAN.md) 追溯，不作为当前待办。

回滚只撤销当前切片及其依赖变更。先核对共享调用方，保留已验收功能、持久数据和历史证据。失败时保留当前轨道状态，修复后复验，不自动进入下一切片。
