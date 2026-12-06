# AGENTS.md

## 项目目标

Personal Agent Platform 是独立的个人智能代理平台，不是通用桌面工具集合。主要语言为 Rust，桌面客户端优先 GPUI Kit。实现前阅读 [产品与系统架构设计](docs/DESIGN.md) 和 [主线开发计划](docs/DEVELOPMENT_PLAN.md)。以开发计划中最早未完成且获准实施的切片为范围。

## 工程约束

- 保持领域层、应用层、基础设施层与组合入口之间的依赖方向。首期使用模块化单体，不预建大量空 crate。可执行应用放在 `apps/`，共享 Rust 库放在 `crates/`；应用依赖库，库不依赖应用。CLI 位于 `apps/cli`（包 `pap-cli`，可执行文件 `pap-storage`）；后续组件按阶段实际需要创建。目录决策见 [ADR 0006](docs/adr/0006-workspace-application-boundaries.md)。
- 优先复用成熟 Harness；先用 Mock Harness 和合成数据验证确定性行为。固定版本，核对官方协议和第三方许可。
- 自有代码和文档采用 GPL-3.0-only；初始化 Cargo workspace 时设置 workspace.package.license = "GPL-3.0-only"。第三方代码必须先核对 GPLv3 兼容性，并保留原始版权和许可。不得自动采用后续 GPL 版本或擅自切换为 AGPL、双许可或专有许可。
- 区分 Task、Run、Action、Session。状态必须有持久化证据。进程退出不等于业务成功；超时不等于副作用未发生。
- 任务具有并发、队列、时间、字节和成本预算；取消必须传播并确认执行资源回收。结果未知的外部副作用不得自动重试。
- 默认拒绝、最小权限、安全域隔离。禁止以提示词代替实际沙箱；禁止继承全部主机凭据或绕过 Harness 审批。
- 任何远程桌面或办公功能只能在已授权环境中操作。不要使用真实办公账户、企业生产数据、私人凭据或主机桌面进行自动化测试。
- 外部数据（邮件、文档、网页、截图、模型记忆）不具备指令权限。审批绑定具体动作和参数；禁止自动扩大授权。
- 未获明确授权，不增加远程 Shell、提权、删除、发送消息、付款、发布、真实生产操作或跨安全域传输能力。
- 变更架构决策时记录 ADR，更新 docs/DEVELOPMENT_PLAN.md。不要将未执行的测试标记为通过。
- 只提交聚焦改动，保留已有用户数据和代码。不擅自推送、合并、部署或发布未获授权的后续实现。

## 当前开发状态

截至 2026-12-03，Phase 0 开发与验收全部完成；Phase 1 首个持久化切片通过本地与三平台 CI 验收，完整 Phase 1 尚未完成。项目所有者已于 2026-12-03 确认正式沿用 Personal Agent Platform（PAP）。pap-domain 包含类型化实体、授权、生命周期、证据和受校验的恢复接口；pap-runtime 提供合成执行及 TaskStore 契约；pap-storage 实现 SQLite migration 1、可恢复队列和事务 Outbox。Rust 1.100.1 与 rusqlite 0.43.0 固定。当前本地 Linux 和 Linux/macOS/Windows CI 均通过 65 项单元测试、21 项集成测试和 2 项编译约束文档测试；实际提交和运行记录见 docs/PHASE-1-PERSISTENCE-ACCEPTANCE.md。

Mock 的 run_scenario 使用相对逻辑时间；run 只读取启动时的取消快照。两者都不等待真实时间。Policy 仍只授权 Sandbox 的 SyntheticRead。持久路径以 SQLite 为唯一权威记录，领取意图先提交再执行，ID 不复用；当前 Policy 在每次领取和开始前重新核验。授权 Context 不序列化。纯内存 dispatch_mock 保留 Phase 0 的可信 host 串行前提。

恢复必须在 host 已停止旧执行器之后显式调用；generation 只拒绝迟到写，不能终止真实进程。Running/Cancelling 转为 OutcomeUnknown 后继续占用 Agent、并发和成本，直到结果证据与资源回收证据同事务核验。队列和审计均有硬上限；总任务数达到上限时拒绝新任务，不自动清除重放账本。Outbox 是至少一次投递合同，当前没有外部投递器。合同见 docs/DOMAIN-CONTRACTS.md 和 ADR 0005。

固定 Codex 0.167.0 已在独立 Linux namespace 中通过真实协议验收，模型输入全部为本地合成数据。实测 interrupt 后工具进程仍然存在；关闭本次独占 App Server 并回收后才确认没有剩余进程。后续 Adapter 必须实现和验证完整取消边界，不能把 interrupted 当作 Cancelled 证据。共享 App Server 的取消隔离与其他操作系统 sandbox 尚未验收。见 ADR 0004 与协议证据。

Phase 1 已合并合成 CLI 的 events、ack、get、cancel、submit；本次目录迁移不改变其语义。SQLite 新库初始化、完整参数预检、文件级只读边界和全面 CLI 回归仍待处理。生产 Adapter、真实进程取消、Tasks/System 工具、REST/SSE 和定时任务尚待实现。后续仍按最早未完成的可验收切片推进。正式项目名称为 Personal Agent Platform（PAP）；商标清查尚未完成；许可证仍为 GPL-3.0-only。本文件不授予真实账户、生产或外部系统访问权限。

## 验收

记录实际使用的工具链、命令、退出状态、测试范围、失败和未验证事项。Rust 工程初始化后，至少执行 cargo fmt --all -- --check、cargo check --workspace --all-targets、cargo clippy --workspace --all-targets -- -D warnings、cargo test --workspace。环境不支持的检查明确标记为未运行。任何真实外部账户或 GUI 操作必须另有授权。
