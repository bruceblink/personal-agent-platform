# ADR 0010：使用 Rune 重写 PAP 原生桌面客户端

2027-01-02 修订：桌面只开发 Rune，不再以 GPUI 作为对照、发布或回退入口。原决策日期为 2026-12-25。所有者已批准 Rune 重写方向，本 ADR 已随 `8b51082` 进入主线。实施状态与验收证据见 [主线开发计划](../DEVELOPMENT_PLAN.md#33-桌面端提前实施轨--phase-1-d1-至-d4)。

## 1. 决策与边界

PAP 的后续原生界面采用 Rune。只重写 UI 和宿主适配，不重写 PAP 的领域模型、SQLite、Capability Gateway、Harness Adapter、Manager、调度、远程 Worker、授权或审计系统。

本决策替代 [ADR 0007](0007-desktop-first-dual-track.md) 中 GPUI Kit 优先选型，保留其桌面/服务端双轨、数据来源合同、独立 Workspace 和所有安全规定。实施队列仍由 [主线开发计划](../DEVELOPMENT_PLAN.md) 维护。D1–D3 历史验收仍有效，但不能当作 Rune 验收。D4 继续依赖已验收 S5；本迁移不关闭或延迟 S4-B、S5–S7 的既有安全门禁，不提前实施 Phase 6 或真实操作。

PAP 桌面客户端属于 PAP 自身产品。Rune 组件可复用，但不依赖外部产品的 UI 源码或运行时，也不要求安装其他产品。服务端可以在未安装 GUI 的情况下独立运行。

## 2. 可复核现状与版本决策

以下为研究固定提交，不是兼容性或性能实测结论：

- [PAP main 669683b0bf2fb62d346121c6a60f4df4142f0517](https://github.com/bruceblink/personal-agent-platform/tree/669683b0bf2fb62d346121c6a60f4df4142f0517)。[apps/desktop/Cargo.toml](https://github.com/bruceblink/personal-agent-platform/blob/669683b0bf2fb62d346121c6a60f4df4142f0517/apps/desktop/Cargo.toml) 使用独立 Workspace 与锁、Rust 1.100.1、GPUI Kit =0.13.0。该历史提交的 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/51787586684) 及 [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/51787586604) 成功；该提交改变 runtime 测试而非 Rune。D1–D3 的 Linux 原生交互、历史快照与 WAL 拒绝见 [D3 验收](../PHASE-1-D3-READONLY-ACCEPTANCE.md)，不等于 macOS/Windows 原生窗口已经全部验收。
- [Rune dev fe9b5cfd5409a32d66958d3ecad4645197ae2c75](https://github.com/anomalyco/rune/tree/fe9b5cfd5409a32d66958d3ecad4645197ae2c75) 使用 MIT，README 明确为 pre-release。源码具备 [虚拟数据表](https://github.com/anomalyco/rune/blob/fe9b5cfd5409a32d66958d3ecad4645197ae2c75/crates/rune-kit-core/src/containers/table.rs)、[Markdown](https://github.com/anomalyco/rune/blob/fe9b5cfd5409a32d66958d3ecad4645197ae2c75/crates/rune-kit-core/src/markdown.rs)、代码编辑、原生窗口、菜单和无障碍后端；跨平台能力仍需实测。
- [Rune Components main 76f03286c2d715700f2954274367765aee7808b2](https://github.com/bruceblink/rune-components/tree/76f03286c2d715700f2954274367765aee7808b2) 为未发布的 0.1.0，GPL-3.0-or-later，具有 Button、TextInput、Progress、Notice、语义主题及 Gallery；固定 Rune/Rune Kit Core `080b6271e3f0d3e15b2d7c0a718265217a6a8084` 和 Rust 1.99.1。[Siftivra main 08224deeff12a51ee028ba9f5d123c44a2afcb7b](https://github.com/bruceblink/Siftivra/blob/08224deeff12a51ee028ba9f5d123c44a2afcb7b/apps/desktop/Cargo.toml) 则固定 Rune `32ca207562f0f043d00773373f914f389ac7dc34`、Rust 1.100.1，尚无三产品共同固定兼容版本。
- [RoamSend R0 PR #12](https://github.com/bruceblink/roamsend/pull/12#issuecomment-8070352822) 的 exact head `b25873616c3359647dbdf1903591a58f0a063e02`，在 Mac ARM64 的固定 Rust 1.99.1 已实测 20 项测试、headless、双语 Metal 正常退出与 pending-worker 程序化退出；托管验收及真实系统关闭路径仍未完成。它只提供相邻产品的监督者设计证据，不是 PAP 测试。

选择共同依赖版本之前，核验 Siftivra、RoamSend 与 Rune Components 的固定提交、canonical Git URL、锁、Rust 工具链、源码 API、实际上游许可证及真实构建。PAP 继续保留 Rust 1.100.1 及根 Workspace 四成员，不能擅自降级；候选只在 Rust 1.100.1 实际兼容后纳入。首个隔离实验可固定一组明确的研究依赖，不宣布共同生产版本。选择后须验证三产品各自干净构建，拒绝重复 Rune 源或浮动 HEAD；不得修改其他仓库依赖。

PAP 自有代码继续 GPL-3.0-only。MIT Rune 与 GPL-3.0-or-later Rune Components 可按 GPLv3 组合分发；保留原版权、许可证与第三方通知，不将 GPL-3.0-only 改为 later。实际 lockfile、所有平台依赖（字体、资产也包括在内）、分发义务须在正式分发前核验。无新版本或发布动作授权。

## 3. 架构与数据所有权

现有 `apps/desktop/src/lib.rs` 的六页导航和 `client.rs` 的只读 v1 视图合同、`historical.rs` 的历史只读查询、`launch.rs` 的显式启动参数是复用边界。现有 `main.rs` 绑定 GPUI view、Task、Context 与窗口。按实际复用需要提取 UI 无关模块至独立 desktop client crate，不复制状态机或为形式预建多个空 crate。

Rune 采用单一 UI 状态所有者：typed Command -> existing ClientState/HistorySession -> immutable ViewState -> keyed Rune view。后台任务使用有界消息队列、明确 generation/ticket、任务所有权和可 join 句柄；UI 线程不执行阻塞 SQLite I/O、不等待 join。历史读取 slot 必须在实际完成或确认回收后释放。切换页/来源不隐式取消阻塞读取或释放 slot；迟到结果只能被拒绝，不能当作真实 I/O 已停止。关闭窗口、退出、重复关闭、超时与取消竞争须明确结算，未回收时呈现未知或失败，不宣称成功。保留现有 client 状态、权限、不能显示的真实操作及错误分类。

Rune 使用独立工作区及 Cargo.lock。既有 Desktop CI、Rune CI、Rust 安全检查和共享代码检查仍适用。旧工作区的保留不代表继续开发旧界面。

## 4. Rune 行为清单

以下行为通过合成数据和预期结果独立核对，不能以删减能力换取通过。

- Overview：展示数据来源、连接、加载时间、任务状态统计；真实缺失状态与演示明确区分。
- Agents：合成列表/详情、空列表、历史来源无完整目录的明确不可用提示；不能合成真实 Agent。
- Tasks：合成筛选与详情、历史明确 Task/Run/Action 状态和版本；不新增真实执行、取消、授权写入。
- System：演示值标注合成且非设备测量；历史模式明确无实时指标。
- Events：有界有序合成事件、历史分页/cursor、任务关联和拒绝错误页；不把全局历史假装任务筛选。
- Settings：Manager not connected、真实操作不可用、显式快照来源；不创建隐含配置或真实凭据。

演示状态包含 Normal/Empty/Unavailable、Loading、刷新代次、错误无假回退。历史模式仍支持 `--history` 或显式 `--snapshot <stable-snapshot-path> [--task <id>] [--limit <1..128>]`；仅 standalone rollback-mode SQLite、64 MiB 上限、页大小最多 128、拒绝 WAL/sidecar/URI/未经授权输入；复用 `ReadOnlySqliteStore`，保持快照/sidecar 字节一致。无文件、损坏、超限、更改竞态、分页错误、双来源切换均须测试。只使用合成 fixture，不读取实际用户或活动数据库。

## 5. 验收边界

阶段顺序、DU2 原生验证、DU3 回退及 D4 联调均以[主线开发计划](../DEVELOPMENT_PLAN.md)为准。当前优先 macOS；Windows 和 Linux 桌面保留已有回归，不作为首发前置。

验收区分 L0（纯状态、合同、确定性回归）、L1（headless 布局/语义树/截图/脚本）与 L2（真实操作系统窗口、键盘、CJK IME、读屏、焦点、缩放、长名称、主题切换、关闭/重开）。按 macOS 优先，Windows 与 Linux 分平台记录；虚拟 compositor 与物理设备不同，缺证据不得称验收。显示任务真实来源、不可用/拒绝/链接状态；不能将渲染树存在当作实际读屏结果。使用 GitHub Actions 的适用窗口和原生门禁、独立合成环境，不自动操作真实主机桌面或使用私人账户。

性能比较须在相同固定硬件、工具链、同等可见页面、主题、列表规模、同等输入/事件频率与场景下进行，至少三轮有效测量，记录冷启动、CPU/RSS、空闲与更新、滚动/输入响应 P50/P95/P99、资源回收和 GPU/CPU fallback。使用同条件的 Rune 版本建立基线，记录预算依据。保留原始日志、源码/锁/二进制摘要、环境、测试退出值及对照；失败、不支持、未验证与实际通过分开。

本 ADR 记录技术选择和验收边界。各切片的实现顺序和验收结果由 [主线开发计划](../DEVELOPMENT_PLAN.md) 维护。
