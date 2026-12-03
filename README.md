# personal-agent-platform

**Personal Agent Platform（PAP）— 个人智能代理平台**

构建一个可自托管、长期运行、能够感知个人数字环境并在授权范围内跨设备完成真实工作的 Agent 平台。SuperBot 提供运行时参考，岛仔提供个人能力参考，Computer Use 扩展受控办公自动化能力。产品不限定灵动岛或任何固定 GUI 形态。

## 当前状态

2026-12-03：Phase 0 开发与验收全部完成。项目所有者于 2026-12-03 确认正式沿用 Personal Agent Platform（PAP）。当前交付包含领域与授权合同、合成 Mock 闭环，以及固定 Codex 的隔离协议验收设施。

- Rust 为主要语言，GPUI Kit 为原生桌面客户端的优先技术选型。
- 当前 workspace 包含 `pap-domain`（实体、状态、证据与进程内授权）和 `pap-runtime`（授权检查后的无副作用 Mock 闭环）。
- Mock 通过相对逻辑时间模拟完成、超时和取消；不依赖线程休眠，不代表真实执行或进程取消。
- Rust 固定为 `1.100.1`。48 项单元测试和 2 项编译约束文档测试已在 Linux、macOS 和 Windows CI 原生运行通过。
- Codex `0.167.0` 在隔离 Linux 中通过 10 组真实协议检查，使用本地合成模型。取消验收依赖 interrupt、关闭独占 App Server 和后代回收的完整流程。仅收到 interrupted 事件不能确认资源已释放。
- 单用户、本地优先、模块化单体，逐步扩展至远程 Worker。
- 首期仅允许明确授权的有界只读能力；安全隔离从第一阶段开始。
- 独立于 Ramag Platform、Diskloom 和 ForgeLab。
- 项目许可证：GNU General Public License v3.0 only（`GPL-3.0-only`）。
- 正式项目名称已确认；商标清查、商业化及分发策略待确定。

## 文档

- [产品与系统架构设计 v0.1](docs/DESIGN.md)
- [主线开发计划与验收](docs/DEVELOPMENT_PLAN.md)
- [开发代理工作约束](AGENTS.md)
- [Phase 0 验收与证据](docs/PHASE-0-ACCEPTANCE.md)
- [领域与授权合同](docs/DOMAIN-CONTRACTS.md)
- [威胁模型](docs/THREAT-MODEL.md)
- [固定上游来源与许可边界](docs/UPSTREAM-REFERENCES.md)
- [Codex 隔离协议探针](docs/CODEX-PROTOCOL-PROBE.md)

## 参考项目

[SuperBot](https://github.com/davidondrej/superbot) · [岛仔](https://github.com/Renly1994/xiaotang-daozai) · [Arcane](https://github.com/getarcaneapp/arcane) · [Svix](https://github.com/svix/svix-webhooks) · [Unkernel](https://github.com/pithings/unkernel) · [GPUI Kit](https://github.com/longbridge/gpui-kit)

当前仓库不包含第三方复制实现、凭据或生产服务。SQLite、持久调度、生产 Harness、真实 Provider、Worker 和 GUI 仍属于后续阶段。原始 MockHarness 是测试模拟器；授权入口为 dispatch_mock。适用前提与实际运行结果见验收记录。

## 开发检查

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

当前两个 crate 没有外部依赖，因此安装固定工具链后可以离线检查。CI 配置覆盖 Linux、macOS 和 Windows；配置存在与远端实际运行通过分别记录。

## 许可证

本项目自有代码和文档采用 [GNU General Public License version 3](LICENSE)（SPDX：`GPL-3.0-only`）。第三方材料保留其原有版权声明和许可证。仓库仍为私有；许可证选择不代表立即公开仓库。
