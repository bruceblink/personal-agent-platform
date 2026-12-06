# Personal Agent Platform — 主线开发计划

版本：v0.4
日期：2026-12-03
状态：Phase 0 开发与验收全部完成；Phase 1 首个持久化切片通过本地与三平台 CI 验收；正式项目名称已确认。
产品与架构边界以 [DESIGN.md](DESIGN.md) 为准。

## 1. 执行原则

以端到端、可验证的功能切片推进。每个切片记录范围、变更、实际测试命令、结果、未验证项和回滚方法。优先保障权限、资源预算、取消、故障恢复和数据一致性。重大决策记录 ADR。按 Phase 0 至 Phase 7 推进，可提前研究后续技术，但不视为授权扩大实施范围。

## 2. Phase 0 — 架构初始化

- [x] GPL-3.0-only 完整许可、Cargo workspace 许可声明与两个聚焦 crate。
- [x] Cargo.lock 与 Rust 1.100.1 固定；fmt、check、Clippy 及离线测试通过。
- [x] 完整 Agent、Session、Task、Run、Action、Capability、安全域及关系合同。
- [x] 私有 AuthorizedContext，绑定签发者、策略版本、实体、资源、参数、能力版本、预算及准入有效期；执行前复核撤销和一次性消费。
- [x] 有界内存状态合同、乐观版本、共享会话关闭、带实体主体的取消及核验证据；普通活动 61 条后保留 3 条关闭容量。
- [x] 授权 Mock 闭环；逻辑并发、队列、成本准入；输入/输出字节、完成/失败/超时/取消竞争顺序。
- [x] Linux、macOS、Windows 原生工程检查；每个平台 48 项单元测试和 2 项编译约束文档测试通过。
- [x] 细化威胁模型、可信 host 前提、真实执行隔离与预算边界。
- [x] Codex 0.167.0 真实二进制 schema、握手、流事件、审批拒绝、运行中 interrupt 与完整受控回收流程；10 组 Linux 协议检查通过。
- [x] 固定 SuperBot、岛仔、Arcane、Codex 来源，登记 22 个代表文件的版本及许可；明确参考模块、适配成本与禁止继承的行为。
- [x] ADR 0001 至 0004，失败记录、源码指纹、原始结果与阶段交接。
- [x] 项目所有者于 2026-12-03 确认正式沿用 Personal Agent Platform（PAP）。商标清查尚未完成。

Phase 0 工程开发、技术验收与项目名称确认全部完成。详见 [验收记录](PHASE-0-ACCEPTANCE.md)、[领域合同](DOMAIN-CONTRACTS.md)、[威胁模型](THREAT-MODEL.md)、[来源清单](UPSTREAM-REFERENCES.md) 与 [协议基线](CODEX-PROTOCOL-BASELINE.md)。

实测 Codex 的 interrupted 事件之后，工具父子进程仍可存在。本次在关闭独占 App Server 并回收后确认没有剩余进程。后续 Adapter 必须实现完整取消边界；不得把 interrupt 响应当作资源回收证据。当前不启用生产 Harness，也不把有界内存合同当作持久化 Runtime。

## 3. Phase 1 — Agent Runtime MVP

- [x] 最小 Agent 注册、持久身份、名称/安全域配置与启用状态；合成 Mock 路径。
- [x] SQLite migration 1、Task/Run/Action、受校验历史、持久队列、事务 Outbox、事件游标与单事件 ACK。
- [x] 每 Agent 串行、全局并发、队列硬上限、持久成本预留；Mock 时长与输出预算。
- [x] 合成路径取消、OutcomeUnknown、显式恢复、迟到写拒绝、结果与回收证据核验。
- [ ] 生产 Codex Adapter、实际执行时长/输出/成本约束与完整 Agent Harness 配置。
- [ ] 真实执行路径的取消传播、进程树回收、失败与 OutcomeUnknown 状态。
- [ ] Capability Gateway、最小权限、实际执行隔离与有界审计。
- [ ] Tasks、System 只读工具，REST/CLI 提交/查询/取消和 SSE 状态恢复。
- [ ] 一个可恢复定时任务；原子触发去重，模拟时钟验证。

首个闭环：根据合成待办与允许的本机系统指标生成工作准备报告；如需额度字段，使用明确标注的测试数据。真实 AI Quota 在 Phase 2 加入。结果关联结构化工具输出，不将 Mock 结果冒充真实数据。

验收：可提交、执行、查询、取消并核验任务；重启后恢复等待任务；未知副作用不自动重复执行；无授权调用无副作用；超时、取消、重启和有界输出均有测试。真实 Harness 只有在隔离和权限验收完成后启用。

首个持久化切片的实际命令、每平台 88 项测试、独立审阅及恢复示例见 [验收记录](PHASE-1-PERSISTENCE-ACCEPTANCE.md) 和 [ADR 0005](adr/0005-durable-mock-runtime.md)。上述已完成项只覆盖合成执行，不表示完整 Agent Runtime MVP 已完成。

### Phase 1 CLI / event recovery slice

- Added a minimal pap-storage control-plane CLI with two explicit commands: `events <db-path> [cursor] [limit]` for bounded event replay inspection and `ack <db-path> <event-id>` for idempotent Outbox acknowledgement.
- Event inspection and Outbox ACK do not submit tasks, execute Mock work, invoke capabilities, or mutate task state. ACK only removes the matching durable Outbox entry; the event journal remains replayable.
- This slice does not claim REST, SSE, task submission, or full Phase 1 completion.

### Phase 1 CLI task control slice

- Extends the bounded control-plane CLI with `get <db-path> <task-id>`, `cancel <db-path> <task-id> <expected-revision>`, and explicit synthetic `submit` of a queued TaskSubmission.
- `get` is read-only. `cancel` is an explicit durable state mutation through the authoritative store and requires an exact optimistic revision. `submit` persists a synthetic request for an already registered Sandbox Agent; it does not authorize, claim, execute, or invoke capabilities.
- Query/cancellation entered main in PR #8; synthetic submit entered main in PR #10. Existing CI was green, but CLI-specific functional and permission regression coverage was incomplete. REST, SSE, scheduling, and real Harness execution remain outside this slice.

### Phase 1 — Workspace 应用边界重构（2026-12-06）

- 依据项目所有者本次明确要求，将唯一既有可执行入口从 `crates/pap-storage/src/bin/pap-storage.rs` 迁移至 `apps/cli/src/main.rs`，新增 `pap-cli` Workspace 包，保留二进制名称 `pap-storage`。
- 保留原三个库、SQLite Schema、运行时行为、所有依赖版本、安全合同和历史验收证据；新增 CLI 进程级迁移回归，使用临时合成数据库覆盖既有五项命令。真实 CI 及审查结果以本次 PR 的最终提交和工作流记录为准；未运行的检查不得记为通过。
- 将 [CompanyOS](https://github.com/kortix-ai/CompanyOS/tree/a0b75dd4ce01835d6b4865aea078ae5e266dd6d9) 组织方式登记为设计参考，见 [ADR 0006](adr/0006-workspace-application-boundaries.md)。不预建后续应用或空 crate，不改变 Phase 0–7 顺序，不视为 Phase 1 完整验收。
- Phase 0 可信主线治理前提，以及 SQLite 新库初始化、完整参数预检、文件级只读边界、全面 CLI 回归仍待处理。迁移测试不关闭这些缺陷。原 Mock 实时时钟问题不重复实施。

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
- [ ] 用户工作流、商标清查、品牌与分发及商业化验证。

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

ForgeLab 继续作为当前主力产品开发项目；PAP 为独立孵化项目。许可证为 GPL-3.0-only；正式名称已确认为 Personal Agent Platform（PAP）；商标清查、商业模式及商店分发仍待后续处理。

## 13. 当前执行队列

2026-12-03，用户要求完成 PAP 的 Phase 0 开发与验收。本次在最新 main 基础上完成全部工程项，并在 PR #4 留存代码与真实结果。此前工作区和检查点保留。项目所有者随后于 2026-12-03 确认正式沿用 Personal Agent Platform（PAP），原 Phase 0 命名待决项据此关闭。

已完成技术验收的结果包括：48 项单元测试、2 项编译约束文档测试的三平台原生运行，以及固定 Codex 的 10 组 Linux 协议与回收检查。参考来源、威胁模型、领域合同和 ADR 已交付。准确提交及 CI 运行见验收记录。

本轮已实施 Phase 1 的首个切片：持久化权威实体、状态与证据、事务 Outbox 和可恢复队列。实际完成文件数据库重开、子进程退出、并发领取、事务故障注入、授权撤销、取消竞争、损坏数据与未知结果占用验证。仍使用合成 Mock；没有扩大到真实执行器。

已有 CLI 提交/查询/取消及事件恢复切片进入主线；下一最小切片优先核实 Phase 0 CI 信任前提、修复 SQLite 初始化与 CLI 参数预检和文件级只读边界、完成专项回归并同步验收记录，然后再推进 Tasks/System 只读工具合同。生产 Codex Adapter 接入前，必须落实 ADR 0004 发现的完整取消和资源回收边界。REST/SSE、定时触发去重及其他 Phase 1 退出条件仍未完成。

没有开展生产部署、发布、真实账户接入、Worker、GUI 或跨安全域传输。GitHub 交接 Issue 或周期核查存在，不代表 dot 已接收或持续执行，不能据此宣称 dot 内部状态。
