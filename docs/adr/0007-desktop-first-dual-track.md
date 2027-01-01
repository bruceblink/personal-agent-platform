# ADR 0007：桌面优先与服务端双轨推进

> 本记录只保留双轨决策及其背景。桌面选型以 [ADR 0010](0010-rune-desktop-rewrite.md) 为准，工具链和实施顺序见[主线开发计划](../DEVELOPMENT_PLAN.md)。

日期：2026-12-09。状态：双轨计划已由 [PR #20](https://github.com/bruceblink/personal-agent-platform/pull/20) 合并生效；D1 实现候选的工程与窗口证据见 [D1 验收记录](../PHASE-1-D1-DESKTOP-ACCEPTANCE.md)，不代表完整桌面产品验收。

## 背景

现有 S1/S2 与 [PR #19 主线恢复](https://github.com/bruceblink/personal-agent-platform/pull/19) 已验收。原计划要求完整 Runtime MVP 后才开始 Phase 6 桌面端，导致用户较晚看到产品交互。所有者希望桌面与服务端并行、先交付可见效果。

## 决策

保留 [ADR 0006](0006-workspace-application-boundaries.md) 的 Workspace 和分层边界、Rust 1.100.1、SQLite 及 GPL-3.0-only。桌面应用按实际需要创建 apps/desktop；GPUI Kit 仍为优先选型，具体版本、许可证兼容性、依赖与实际平台可用性须 D1 核实，不把上游 GUI 框架选择当成已完成验收。优先 macOS 原生体验；Linux Sprite 用于编译与具备图形条件时的窗口验证。Windows 支持按实际检查登记。

服务端维持 S3→S4→S5→S6→S7 的依赖；桌面提前实施 D1→D2→D3→D4（D4 依赖 S5 已验收服务）。详见 [主线开发计划](../DEVELOPMENT_PLAN.md)。Phase 6 保留完整产品能力，不重复已验收桌面子集，不提前实施真实账户、远程 Worker 或 Computer Use。

客户端只负责展示和交互。通过窄接口接入明确标记的 Mock Backend、现有稳定独立快照及未来 Manager 客户端；不在 UI 中实现第二套 Runtime、权限系统或权威状态。D1/D2 合成演示不产生真实外部副作用；D3 复用 S1/S2 有界只读合同；D4 通过 Manager 对每个操作授权、验证并返回实际状态。区分历史快照、演示、在线与未知结果，禁用未接入或未授权功能。界面不能把取消意图显示为回收成功。

## 执行与验收

桌面优先可见交付，服务端并行推进，仍由唯一责任主体协调。临时 PR 各自聚焦，不允许未协调写入同一文件或同一共享依赖锁；按普通审查、适用 CI、实际验收与 main 集成顺序合并。无新授权不改变真实生产权限。不使用真实办公数据或真实账号测试。纯文档过滤沿用 PR #21，不影响代码和构建配置验收。

实际窗口启动、交互和截图证据与 Rust 编译、headless 测试分别登记。至少一个受支持的图形环境通过 D1 窗口验收才标记 D1 完成；macOS/Windows 未实测则明确记录。桌面依赖不得削弱原服务端检查。只读查询、连接恢复和真实操作按各自切片验收。完整 Runtime MVP 仍可独立于 GUI 运行和验收。

## 取舍与回滚

提前展示有助于确认产品交互与数据契约，但 Mock 与真实服务之间可能产生契约漂移。使用最小有版本的客户端视图合同、明确数据来源和联调回归减小返工。若 GUI 依赖不兼容，暂停该桌面切片并保留服务端顺序；不降低固定工具链或改写业务数据。回滚仅撤销对应 UI/计划代码，保留已验收 Runtime、数据库和历史证据。

## D1 实现增量

固定 GPUI Kit 0.13.0，采用 gpui-pre、component、assets 和 x11 特性。`apps/desktop` 是独立 Cargo Workspace，独立 Cargo.lock；根 Workspace 明确 exclude，保持服务端锁、四个成员、工具链与现有 CI 不变。新增仅针对桌面和相关构建变更的 Desktop CI（Linux/macOS），Linux 使用独立 Xvfb 与软件 Vulkan 实际运行窗口。桌面目前仅通过有限合成 fixture 展示数据，不读取或修改权威存储。未来跨 Workspace 共享领域库依赖时须同步对应 CI 触发边界，不假设当前 CI 覆盖尚未接入的合同。

## D2 实现增量

D1/S4-A 已完成主线验收。D2 候选复用 pap-domain 的 AgentId、TaskId 和 TaskState，采用独立桌面 Workspace 内的相对路径依赖，锁文件仅新增本地 pap-domain；Desktop CI 触发扩展至共享领域变更，保留纯 README/AGENTS 排除。客户端只读 v1 快照及确定性有限 Mock；状态机与刷新代次控制合成展示，任何错误或加载均不保留伪装当前的数据。不连接 Manager、不授予权限、不启动执行、不读写数据库。详见 [D2 验收记录](../PHASE-1-D2-CLIENT-ACCEPTANCE.md)。
