# Changelog

本文件记录 Personal Agent Platform（PAP）面向使用者和维护者的变更。日期采用 YYYY-MM-DD；版本采用 SemVer。未正式发布的内容保留在 Unreleased，不以合并 PR、工程版本或历史 CI 代替发布记录。正式发布规则见 [Release 规范](docs/RELEASE.md)。详细实施队列及验收证据见 [主线开发计划](docs/DEVELOPMENT_PLAN.md)。

## Unreleased

当前 Cargo 工程版本：0.1.0。没有已发布版本或正式 Tag。本节为截至 2026-12-13 的已合并开发基线，不构成发布声明。

### Added

- Phase 0：领域实体、授权合同、有界 Mock Harness、状态与取消边界。
- Phase 1-S1/S2：SQLite 初始化、existing-only 打开、受限稳定历史快照、CLI 的 submit/get/events/ack/cancel 与稳定错误合同。
- Phase 1-S3：固定合成 Tasks/System Capability Gateway。
- Phase 1-S4-A：固定 Harness 适配合同；S4-B 已逐步验收有界传输、固定发行包校验、密封、安全暂存与只读挂载、最小权限冻结、进程身份及直接回收、namespace、固定凭据与资源限制、stdio FD、root/cwd、挂载白名单、冻结安装绑定及 Loopback 拓扑。
- Phase 1-S4-B：固定 ELF 入口核验、固定合成程序受控执行、合成程序冻结和运行时身份、发行包执行前入口绑定、固定三入口只读执行视图（[PR #59](https://github.com/bruceblink/personal-agent-platform/pull/59)）。固定发行包内程序未执行。
- Phase 1-S4-B：固定 App Server 启动合同与运行中身份核验（[PR #61](https://github.com/bruceblink/personal-agent-platform/pull/61)）；仅合成合同及既有隔离回归，不启动发行包程序。
- Phase 1-D1/D2/D3：GPUI Kit 原生窗口、合成交互及受限 SQLite 历史快照只读模式；桌面依赖与锁文件独立。

### Changed

- 确立单一 main、普通代码审查、适用 CI 与实际安全回归；已知纯文档 diff 不触发普通 Rust CI，不视为通过。
- 服务端 S3–S7 与桌面 D1–D4 按依赖双轨推进；D4 依赖 S5。桌面状态不得替代权威 Runtime 状态。
- 建立版本、部署和发布文档入口；引入只读 Release 预检、版本一致性及确切 CI 证据验证。
- 按根 Workspace、独立 Desktop Workspace 与 Release 工具路径收敛 CI 触发；合并重复类型检查、跨平台格式化，保留全部适用跨平台测试和实际特权安全验收。
- PAP 与 Ramag 已核对主线记录并关闭 J0/0.2 设计与计划验收，明确 J1 两边独立验收的范围和启动条件。

### Fixed

- 主线并发竞争回归（[PR #19](https://github.com/bruceblink/personal-agent-platform/pull/19)）与桌面原生烟测时序（[PR #27](https://github.com/bruceblink/personal-agent-platform/pull/27)）；相关回归证据保留在开发计划和专项验收记录。

### Security

- 保留 Policy 授权、硬预算、未知结果不自动重放、明确取消与回收证据。
- Linux 特权验证仅使用固定包及合成环境；当前结果不证明真实 Harness 全生命周期、持续网络/FD 安全或 aggregate 资源隔离。
- 自有代码及文档许可保持 GPL-3.0-only；第三方材料遵循原许可及兼容性审查。

### Known limitations

- 完整 S4-B、S4-C/D、S5/S6/S7、D4、生产 Manager/Worker、真实 Provider、自动化及 Computer Use 尚未验收。
- 未建立生产部署、发行二进制/镜像构建与签名流水线、商店分发或版本升级支持。
- 未合并工作不列入已交付变更。当前未指定下一个发行版本。

### Evidence

最近已关闭功能子切片的受测主线为 [b797d6766fd7c5c75b7ba47c07012c695252d91d](https://github.com/bruceblink/personal-agent-platform/commit/b797d6766fd7c5c75b7ba47c07012c695252d91d)，对应 [Rust CI 49065261260](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260) 和 [Desktop CI 49065261290](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261290)，七项作业成功。[特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260/job/150925964440) 保留既有隔离探针；新增四项合成回归通过。该证据仅覆盖此 SHA 的受测范围，不是后续正式版本的门禁证据。
