# ADR 0006 — Workspace 应用入口与共享库边界

- 日期：2026-12-06
- 状态：设计决策已采纳；本次实现及验收以关联 PR 实际状态为准。
- 基线：`1c556ee8fdb722a452a050b06f9b75c7ec9b78b5`。
- 依据：项目所有者明确要求参考 CompanyOS 并同步完成目录重构、提交和合并本次独立 PR。

## 背景

PAP 原有 pap-domain、pap-runtime、pap-storage 三个 Rust crate；唯一可执行 CLI 位于 pap-storage 的 src/bin。随着 Manager、Worker 和 GPUI Desktop 演进，可执行组合入口不应继续归属持久化库。

参考 [CompanyOS 固定提交 a0b75dd](https://github.com/kortix-ai/CompanyOS/tree/a0b75dd4ce01835d6b4865aea078ae5e266dd6d9) 的 apps/packages、测试及基础设施组织方式。PAP 仍是个人、自托管、模块化单体优先的平台。

## 决策

1. 使用 apps 放实际可执行组合入口、crates 放共享 Rust 库，保留根 Cargo Workspace；依赖只从应用指向库。
2. 移动既有 CLI 源文件至 apps/cli/src/main.rs，新增 pap-cli 包并保留 pap-storage 二进制名。现有三个库、持久化示例和测试继续留在其所属 crate。
3. 不修改 CLI 源文件字节、现有命令参数、任务状态语义、数据库 Schema、授权及执行边界。无新增第三方依赖。
4. 单应用进程级测试在其所属包；跨应用 tests、adapters、infra 以及未来应用仅在实际使用时创建。不预建大量空 crate。
5. 不复制 CompanyOS 实现、配置、素材、品牌或许可证；保留 PAP 私有仓库和 GPL-3.0-only。

## 兼容性及迁移

原二进制名及用户命令不变。Cargo 开发入口由 `cargo run -p pap-storage --bin pap-storage -- ...` 迁移为 `cargo run -p pap-cli --bin pap-storage -- ...`。库的 `cargo run -p pap-storage --example recovery -- ...` 不变。无需数据库迁移。不创建重复的兼容二进制目标，避免 Workspace 输出冲突。

## 验收与未验证范围

- 对比迁移前后 CLI blob SHA，确认源代码逐字节不变。
- 核对 Workspace 成员和 Cargo.lock，锁定依赖版本保持不变；执行原三平台 fmt/check/clippy/test。
- 新增 apps/cli/tests/control_plane.rs，通过 Cargo 提供的二进制路径执行 CLI。使用独立临时合成数据库，验证缺参退出码、submit/get/events/ack/cancel 的既有正向路径与持久状态。
- 实际测试、CI 和普通代码审查结果必须绑定最终 PR head 并记录；本文件不提前宣告通过。PR 的特权协议检查按现行规则跳过。
- 本次不解决 Phase 0 可信主线治理缺口、SQLite 新库初始化缺陷、CLI 完整参数预检、文件级只读边界或全面功能与安全回归。不扩大到真实 Harness、账户、Worker、GUI、远程办公、部署或跨安全域传输。

## 回滚

通过反向提交恢复原 CLI 路径、Workspace 成员、锁文件和对应文档；保留历史验收证据。因为未改变 Schema 或数据格式，不需要数据库回滚。已建立的外部 Cargo 调用按兼容性说明同步调整。
