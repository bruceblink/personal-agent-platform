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

## 2026-12-06 分支历史整合

项目所有者要求仅保留 main。采用保留父提交的历史整合，而不是再次引入已经取代的代码或旧版文档。

- 历史归档 [archive/pr-5-before-name-confirmation-20261203](https://github.com/bruceblink/personal-agent-platform/tree/974e0d7dfcc01b63ab70d2de21af2b1680a61554) 与 [PR #5 最终候选](https://github.com/bruceblink/personal-agent-platform/tree/7c4c3c565e76c3268ad261d4b055057f79943be4) 的非目录 Git 树仅有九份文档差异。差异属于正式命名确认、Phase 0 CI 记录补充及相关交接说明；源代码、构建配置与原始验收证据相同。采用已合并的最新文档，保留归档父提交，不重复合并旧内容。
- 备选 [refactor/companyos-aligned-layout](https://github.com/bruceblink/personal-agent-platform/tree/11c41d99eda6adc5889c5b0f103d0af4d193ef51) 在 PR #11 之前创建了 apps/pap-control-plane，仅实现 events、ack、get，并另建同编号 ADR 0006。已合并的 [PR #11](https://github.com/bruceblink/personal-agent-platform/pull/11) 在 apps/cli 保留原有五项命令及二进制兼容性，且通过三平台 CI。备选方案已被取代；保留历史，不引入第二套 CLI、重复 ADR 或另一套 Workspace 配置。
- 整合提交以当前 main 为第一父提交，另外两个分支的原始 head 为父提交。除本段决策记录外，文件树与整合前 main 完全一致。PR 必须以保留提交历史的 merge commit 方式合并；不得 squash 或 rebase 丢弃归档父提交。合并后核对原始分支 head 均为 main 的祖先、最终树与审查候选一致，再删除对应远程分支。未完成这些检查不得宣称已清理。

本次仅做仓库历史和分支治理，不改变 GPL-3.0-only、私有仓库、现有测试及运行时合同，不宣告已关闭任何既有功能或安全缺陷。

## 2026-12-09 桌面提前实施增量

[ADR 0007](0007-desktop-first-dual-track.md) 明确桌面优先双轨。为隔离大型原生 GUI 依赖，D1 在 `apps/desktop` 创建有实际应用的独立 Cargo Workspace 和锁文件；根 Workspace 仅增加 exclude，原有四成员、根 Cargo.lock、CLI 路径及所有服务端检查保持不变。此增量不是恢复已经取代的另一套 CLI，也不创建第二套 Runtime、Storage 或权限系统。实际验收与未验证平台见 [D1 验收记录](../PHASE-1-D1-DESKTOP-ACCEPTANCE.md)。
