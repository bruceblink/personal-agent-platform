# Phase 1-D2 — 合成交互与客户端合同

日期：2026-12-10。状态：D2 已正式验收关闭。

## 1. 基线与实际实现

基线为已完成 D1/S4-A 组合验收的 main `054fca73b36aa295ea0c28d6365c8cf0cc231809`。D1 与 S4-A 已在 main `054fca73b36aa295ea0c28d6365c8cf0cc231809` 完成组合验收：[主线 Rust CI 48465473317](https://github.com/bruceblink/personal-agent-platform/actions/runs/48465473317) 三平台各 137 项（含 S3 15 项、S4-A 17 项）和 Linux 隔离协议 10 项，[主线 Desktop CI 48465473324](https://github.com/bruceblink/personal-agent-platform/actions/runs/48465473324) Linux/macOS 各 3 项及 Linux 原生导航通过。 不重复 D1 或 S4-A，服务端仍按 S4-B/C/D 顺序实施。

- 独立桌面 Workspace 通过 `../../crates/pap-domain` 复用 AgentId、TaskId 与 TaskState，穷尽全部 13 种状态标签，明确区分 Cancelling/Cancelled、OutcomeUnknown/Succeeded。保留 GPUI Kit =0.13.0、Rust 1.100.1、GPL-3.0-only。桌面锁仅新增本地 pap-domain 0.1.0，原 807 个非应用依赖记录不变；服务端 Cargo.lock、Schema、Policy 与原 Rust CI 不变。
- client.rs 定义只读 ClientBackend、版本 1 Snapshot、Agent/Task/Event/Metric view model、SyntheticDemo 来源、Disconnected 连接、fixture 更新时间与独立本地加载时刻。快照限 32 Agent、64 Task、128 Event、3 Metric，文本字段最大 512 UTF-8 字节；标识、引用、事件递增、去重和百分比校验不通过时拒绝数据。边界约束已分配的视图，不是未来网络流或 OS 内存的上限。
- MockBackend 仅支持 Normal、Empty、Unavailable 三种固定合成场景。Normal 为 3 Agent、5 Task、3 Event、3 Metric；不进行文件、网络或真实系统读取，不签发授权、不执行任务、不连接账户、数据库或 Manager。
- GPUI 六页共用同一只读客户端快照。任务页面支持 All/Queued/Running/Succeeded/Outcome unknown 筛选、按强类型 ID 查看任务详情，筛选后不可见详情清除；Agent 列表与详情可点击；总览、资源和事件基于同一快照派生。全局刷新、空数据和错误演示按钮可操作。刷新使用 GPUI 异步 timer 700 ms（仅演示等待，非 I/O 延迟测量），保存至多一个刷新 task；新刷新取消旧 future，代次拒绝迟到/重复结果，加载和错误时不保留旧成功快照。生成时钟异常显示不可用，代次溢出拒绝。真实操作持续不可用；不声称当前包含所有任务状态筛选选项。
- Desktop CI 的 push/PR 触发同时覆盖 crates/pap-domain，保留该路径已知 README/AGENTS 排除。原服务端工作流、既有 D1 驱动和六页面验收保留，新增 D2 实际窗口交互断言。

## 2. 实际 Sprite 验收

使用现有 pap-phase0 Sprite（Ubuntu 26.04.1 LTS，x86_64），从原组合目录逐 blob 验证 main 45 个源/构建文件，建立 /workspace/personal-agent-platform-d2 独立工作区，复用既有构建缓存，不改变原候选源码。实际通过：

- Desktop Rustfmt、Check、Clippy -D warnings、build、test：15/15，新增 12 项 client 合同与状态回归，零失败、零忽略。覆盖固定来源、所有状态、选择/筛选、刷新旧状态失效、乱序/重复结果、空/错误与恢复、版本/引用/ID/顺序/列表/字节/百分比限制、无效响应及代次溢出。
- Server 根 Workspace Rustfmt、Clippy 与 137/137 测试回归通过。旧根锁与原服务端源保持不变。
- bash -n；五组 Lavapipe 路径回归、实际 1100 × 760 Xvfb 原生窗口六页切换与返回；扩展烟测对实际输入后的稳定像素区域比较，验证任务详情变化、Queued 筛选、无匹配、清除选择、Agent 详情、异步加载、空态、错误、恢复与快速连续刷新后最新错误生效。原 D1 检查保留；记录 D1_NATIVE_WINDOW_NAVIGATION=PASS 和 D2_NATIVE_INTERACTION=PASS。最终证据目录 .pap-d2-evidence/interactive，包含 7 张 D1 与 14 张 D2 原生窗口截图和日志。截图为实际程序画面，不是设计图。已人工查看筛选详情、加载、错误三幅实际截图，确认对应界面内容；自动化采用固定几何与区域像素比较，不等同于全量可访问性、所有 DPI 或视觉审校。
- macOS/Windows 原生窗口尚未实测；本候选 GitHub CI 待执行，macOS 编译/测试与 Linux 窗口待正式 CI 验收。

![任务筛选与详情实际截图](screenshots/desktop-d2-queued-selected.png)

![加载状态实际截图](screenshots/desktop-d2-loading.png)

![错误状态实际截图](screenshots/desktop-d2-error.png)

截图 SHA-256：

- queued-selected: `dc24d819a755392867c9b60533b30e009074e4d02f02c1c06c7efca1705d9322`
- loading: `b673fa1973fc2b6f738a40825d98133752a2e628511a8b83b5eaf3f22ad6af68`
- error: `958e2e69ad2e5290dfe074432f25d2c501abe8d8b74f7d21e751f483436672a6`

## 3. 复跑与关闭条件

```sh
cargo fetch --manifest-path apps/desktop/Cargo.toml --locked
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
cargo build --manifest-path apps/desktop/Cargo.toml --locked --offline
bash apps/desktop/scripts/smoke.sh
```

受测 Git blob：

- `.github/workflows/desktop-ci.yml` — `93d4b66f8603fbc112f5c8b94215876b60bca70e`
- `apps/desktop/Cargo.toml` — `c6c7ecb95752c51fc471670fd89541d238f2e4f0`
- `apps/desktop/src/lib.rs` — `8f775b7fc6beae40780c1f5431445e38b141aa44`
- `apps/desktop/src/main.rs` — `a839c01ca04aa67b9aea740f75cd8323f0dba75c`
- `apps/desktop/src/client.rs` — `517e6464358f6f9f4ade6665713e168a7326051c`
- `apps/desktop/src/client/tests.rs` — `c2d473f9d11d5421537de09f53dcc0b446f0ec07`
- `apps/desktop/scripts/smoke.sh` — `c9f538c487983d93bc7a5a0fed7aea6f6eb4db20`
- `apps/desktop/Cargo.lock` — `6a25110b8e09725e1a91fa82f290498035f4ce12`

最终普通审查与两套适用 CI、合并及 main 复验通过后关闭 D2，随后 D3 复用已验收 ReadOnlySqliteStore、稳定独立 rollback-mode 只读快照、64 MiB 和分页限制。D4 依赖已验收 Manager API/SSE；S4-B/C/D、S5–S7 保持既定安全/实际证据边界。回滚仅撤销 D2 客户端与相应桌面依赖、测试及文档，不影响已验收数据库或 Runtime。

## 4. 2026-12-10 正式合并与烟测时序修复

[PR #25](https://github.com/bruceblink/personal-agent-platform/pull/25) 合并为 `060168da76e172169c0d06b23bf1a646ddace807`，普通源码复审及两套 PR CI 通过；[主线 Rust CI 48500461599](https://github.com/bruceblink/personal-agent-platform/actions/runs/48500461599) 三平台各 137 项、历史限定 Linux 协议 10 项通过，[主线 Desktop CI 48500461283](https://github.com/bruceblink/personal-agent-platform/actions/runs/48500461283) Linux/macOS 各 15 项及 Linux 原生窗口交互通过。D2 功能验收完成，独立加载态烟测时序修复候选待 PR/main 验收后关闭阶段。

最终 [普通源码复审](https://github.com/bruceblink/personal-agent-platform/pull/25#pullrequestreview-6275913272) 由获授权研发会话完成，非独立第三方审核；自动审查当时仍 running，不记为通过。合并树与最终受测候选一致，源分支清理。

在 D2/S4-B 组合 Sprite 工程复验中，48 个源码/构建文件逐 blob 与远端一致，root 157/157、desktop 15/15、fmt/check/Clippy/build 通过；原生窗口导航及驱动检查通过，但第一次加载态截图与旧任务页的主体像素完全相同，随后空态截图已出现。原烟测正确失败，不能改写失败结论；未确认产品存在状态机缺陷。证据保留于 `/workspace/personal-agent-platform-s4b-transport/.pap-combined-evidence`。

本次独立修复仅修改 smoke.sh：当加载态首次截图仍等于旧任务列表时，在最多四次截图内等待实际重绘；仍必须与随后空态和旧列表不同，未观察到中间态即失败。未增加产品延迟、删除断言或改动客户端源码。bash -n 通过，修复候选 `0eb1092f81bcb9e3cf8f472ae893d583bab64828` 在同一受测 native binary 上连续三次 D1 导航和 D2 交互完整通过；三个独立日志与截图目录为 `/workspace/personal-agent-platform-d2-smoke-repair/attempt-1.log` 至 `attempt-3.log` 及 `evidence-1` 至 `evidence-3`。固定分辨率和有限重试不能保证所有负载/DPI 下均捕获到中间态。候选通过普通审查、两套 CI 和合并后主线验收后关闭 D2；D3 不提前启动。

## 5. 正式关闭记录（2026-12-10）

D2 已完成 PR #25 功能与 [PR #27](https://github.com/bruceblink/personal-agent-platform/pull/27) 烟测时序修复验收，合并提交 `02d5a2333861a54c9cae92b04f2a0634dcdd7f58`；[Rust CI 48505943754](https://github.com/bruceblink/personal-agent-platform/actions/runs/48505943754) Linux 157、macOS/Windows 各 144 项、固定隔离协议 10 项，[Desktop CI 48505943680](https://github.com/bruceblink/personal-agent-platform/actions/runs/48505943680) Linux/macOS 各 15 项、Linux 原生交互均通过。 PR #27 最终 head `34b03a372a2821c5b77afbdb787dc0f7b8f69fc2`，普通源码复审（非独立第三方），PR Rust/Desktop CI 48502058620/48502058352 全部通过，合并树 `47929ef4e8e5d2fd30ec57f0b18053c71951e5ac` 与候选一致，源分支清理。实际主线日志核验零失败/忽略。历史失败证据与 macOS/Windows 原生窗口未验收边界保留。关闭 D2，进入 D3。
