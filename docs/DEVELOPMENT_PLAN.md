# Personal Agent Platform — 主线开发计划

版本：v0.2
日期：2026-12-03
状态：Phase 0 虚拟时间 Mock、19 项回归与本地工具链验收已完成；完整 Phase 0 与真实 Harness 验收仍未完成。
产品与架构边界以 [DESIGN.md](DESIGN.md) 为准。

## 1. 执行原则

以端到端、可验证的功能切片推进。每个切片记录范围、变更、实际测试命令、结果、未验证项和回滚方法。优先保障权限、资源预算、取消、故障恢复和数据一致性。重大决策记录 ADR。按 Phase 0 至 Phase 7 推进，可提前研究后续技术，但不视为授权扩大实施范围。

## 2. Phase 0 — 架构初始化

- [x] GPL-3.0-only 完整许可、Cargo workspace 许可声明与两个聚焦 crate。
- [x] Cargo.lock 与 Rust 1.100.1 固定工具链；Linux 隔离环境 fmt、check、Clippy、19 项单元测试实际通过。
- [x] 纯虚拟时间 Mock、前置能力与字节预算检查、完成/超时/取消竞争顺序。
- [x] TaskState 同步 Mock 子集的准入、取消、终态与非法转换回归。
- [x] Linux、macOS、Windows CI 配置及三平台原生运行通过；固定提交与运行结果见验收记录。
- [x] ADR 0001（基础切片）、ADR 0002（Mock 时间契约）；核对 Codex 0.167.0 固定协议来源。
- [ ] 完整 Agent、Session、Task、Run、Action、Capability、安全域及其关联契约。
- [ ] 细化威胁模型、真实 Harness 隔离、授权与资源预算。
- [ ] 完成 Codex 二进制 schema、握手、事件、审批、真实取消和资源回收验证。当前完整隔离探针在独立 procfs 挂载阶段受限，未启动 App Server。
- [ ] 核对参考项目固定提交的可复用模块、许可清单和适配成本。
- [ ] 正式产品名称与商标由项目所有者决定，不在本轮自行更名。

本轮验收只覆盖 Mock 与工程门槛，不能替代完整 Phase 0。详见 [PHASE-0-ACCEPTANCE.md](PHASE-0-ACCEPTANCE.md)、[Codex 协议基线](CODEX-PROTOCOL-BASELINE.md) 和 [ADR 0002](adr/0002-deterministic-mock-timeline.md)。

## 3. Phase 1 — Agent Runtime MVP

- [ ] Agent 注册、持久身份和配置；一个 Codex Adapter，先用 Mock Harness 验证。
- [ ] SQLite migrations、Task/Run/Action、持久队列、事务 Outbox、事件记录。
- [ ] 每 Agent 串行、全局并发、队列、时长、输出和成本预算。
- [ ] 取消传播、进程树回收、失败与 OutcomeUnknown 状态。
- [ ] Capability Gateway、最小权限、实际执行隔离与有界审计。
- [ ] Tasks、System 只读工具，REST/CLI 提交/查询/取消和 SSE 状态恢复。
- [ ] 一个可恢复定时任务；原子触发去重，模拟时钟验证。

首个闭环：根据合成待办与允许的本机系统指标生成工作准备报告；如需额度字段，使用明确标注的测试数据。真实 AI Quota 在 Phase 2 加入。结果关联结构化工具输出，不将 Mock 结果冒充真实数据。

验收：可提交、执行、查询、取消并核验任务；重启后恢复等待任务；未知副作用不自动重复执行；无授权调用无副作用；超时、取消、重启和有界输出均有测试。真实 Harness 只有在隔离和权限验收完成后启用。

## 4. Phase 2 — Personal Capabilities

- [ ] Capability Registry、Provider 契约、MCP Adapter 与细粒度权限。
- [ ] Calendar、AI Quota 只读提供器；按需扩展 Mail、Files、Documents。
- [ ] 请求超时、并发上限、合并、独立退避、缓存、代次和陈旧状态。
- [ ] macOS、Windows、Linux 平台边界；只实现已验证能力。

验收：Agent 可以在明确授权范围内执行跨能力查询。使用合成接口验证权限、未知/零额度、过期、超时、乱序结果与撤销。真实账号必须有独立授权。未经批准不增加写操作。

## 5. Phase 3 — Event-driven Automation

- [ ] 结构化事件、持久日志、订阅、确定性过滤和 Routine。
- [ ] 去重、冷却、限流、触发预算和循环检测。
- [ ] 事务性任务投递、断点恢复、重试退避、审计。
- [ ] 精确审批协议；受控草稿写入；禁用未获授权外部副作用。

验收：重复或乱序事件、时钟变化、重启、临时故障不造成无界增长或重复副作用；审批过期、参数改变、重放、撤销均被拒绝。

## 6. Phase 4 — Remote Worker

- [ ] 设备配对、mTLS、独立身份、证书轮换及撤销。
- [ ] Worker 能力与版本协商、心跳、readiness、重连与背压。
- [ ] 安全域准入、能力路由、执行租约和 fencing token。
- [ ] 本地日志、结果 ACK、断线对账、取消传播。
- [ ] 隔离的 Home/Office/Cloud 测试节点；不连接真实办公设备。

验收：远程执行一个合成只读任务；验证断线、网络分区、重复分发、旧租约、设备撤销、Manager/Worker 重启。跨域请求与数据传输默认拒绝；未知外部结果进入核验状态。

## 7. Phase 5 — Computer Use

- [ ] 首先实现隔离浏览器环境中的结构化读取。
- [ ] Windows Session Worker、UI Automation；随后按需实现 macOS/Linux Adapter。
- [ ] 本地策略、目标应用允许列表、Desktop Lease、输入和屏幕权限。
- [ ] Observe、Live View、Pause、Take Over、Resume、Emergency Stop。
- [ ] 目标窗口变化、锁屏、注销、权限撤销和进程回收。
- [ ] 核验受控文档草稿输出；审计动作与产物。

首个办公闭环：隔离 Windows 测试环境内读取合成日程和邮件、汇总测试 Excel、生成 Word 日报草稿，用户审核。禁止真实企业数据和自动发送。

验收：流程有可验证产物；人工接管后无新 Agent 输入；未授权应用、锁屏和撤销均被拒绝；中断后不盲目重放提交操作；屏幕与产物不越过安全域。

## 8. Phase 6 — GPUI Desktop

- [ ] GPUI Kit 客户端、Agent/Task/Routine/Worker/审批与能力管理。
- [ ] SSE 事件、连接恢复和权威状态快照。
- [ ] 任务结果、产物、审计与人工接管界面。
- [ ] 有界列表、异步 UI、隐私与连接状态提示。

验收：客户端退出不影响独立远程已授权任务；重开后恢复状态；状态、审批和接管交互正确。实际窗口验证与 Headless 测试分别记录。不默认实现灵动岛或桌面宠物。

## 9. Phase 7 — Productization

- [ ] 自托管部署、安装、配置、诊断、备份与恢复。
- [ ] 升级、兼容性、签名与发布流程。
- [ ] 安全审计、使用文档、数据保留和删除策略。
- [ ] 用户工作流、产品命名、分发与商业化验证。

验收：新用户可按文档独立完成安装、设备配对、授权及首个实际工作流；升级与恢复可复现。安全审计和商店审核的结果如实记录。未通过验收不得声称生产可用。

## 10. MVP 退出条件

1. 可创建长期 Agent，验证一个 Harness 的真实执行或明确标注的 Mock 路径。
2. 持久任务和执行记录，严格状态机，支持可靠取消和重启恢复。
3. Tasks/System 只读能力有真实授权检查和有界结果。
4. 执行环境和工具权限不可由模型绕过；缺少隔离时拒绝真实敏感操作。
5. 一个定时任务具备可验证的原子触发与去重。
6. REST/CLI 与实时事件闭环，不依赖完整 GUI。
7. 具备确定性测试和可验证工作准备报告。

首期不做插件市场、多租户、通用远程 Shell、企业生产环境操作、任意高风险写入、完整 Computer Use 或全部跨平台集成。

## 11. 测试与质量

| 范围 | 验收重点 |
| --- | --- |
| Runtime | 会话恢复、取消传播、进程树回收 |
| Scheduler | 准入、并发限制、重复触发、时间变化 |
| Storage | 事务、崩溃恢复、迁移、备份 |
| Event Engine | 重复、乱序、失败投递、限流 |
| Worker | 断网、重连、撤销、过期租约 |
| Capability | 超时、权限拒绝、响应上限、陈旧结果 |
| Security | 提示注入、越权、凭据泄露、跨域数据、资源耗尽 |
| Approval | 过期、参数变化、重复使用、撤销 |
| Computer Use | 锁屏、焦点变化、接管、输入冲突、结果未知 |
| Desktop | 断线恢复、状态一致性、窗口和性能 |

测试设施：Mock Harness、Fake Worker、模拟时钟、合成邮件/日历、临时目录和故障注入。不得使用未经授权的私人账号、真实企业环境或用户桌面。

初始化 Rust 工程后执行格式化、workspace check、Clippy 和测试。记录实际工具链和结果，不把跨目标编译当作真实平台运行验收。性能基线包含排队与投递延迟、重连时间、取消响应、内存、模型成本、任务成功率与人工介入率；先测量后定义指标目标，不提前承诺 SLA。

## 12. 研究与治理

优先研究 SuperBot 运行时、岛仔 Provider 和 Arcane 远程管理；Svix、Unkernel 和 GPUI Kit 按具体问题引入。禁止直接合并完整上游项目。对第三方代码保留必要版权与许可。

ForgeLab 继续作为当前主力产品开发项目；PAP 为独立孵化项目。许可证已确定为 GPL-3.0-only；正式名称、商业模式及商店分发仍待用户决策。

## 13. 当前执行队列

2026-12-03，用户明确要求本会话接续 PAP 开发。本轮以最新 main 为基线完成确定性 Mock 与工程验收补强，保留旧开发工作区，并把实际结果记录在仓库。GitHub 交接 Issue 或周期核查存在，不代表 dot 已接收或持续执行；不能据此宣称 dot 内部状态。

下一切片继续留在 Phase 0：完善 Agent/Session/Task/Run/Action 的关联与可信授权上下文，补齐威胁模型和固定来源清单；在满足隔离条件的环境完成 Codex 协议与资源生命周期验证。完整 Phase 0 验收之前不进入持久化 Runtime、Worker 或 GUI 实现。

当前已有真实 Rust 工程和测试证据。CI 文件与各次运行结果分别记录；真实账户、生产部署、发布和跨安全域传输仍不在已实施范围。
