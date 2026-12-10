# Phase 1-D1 — 最小原生桌面工作台

日期：2026-12-09；2026-12-10 完成正式合并及主线验收。状态：D1 已关闭；历史候选记录保留。

## 1. 基线与实现

实施基线为 [main df692904ecb67a597539f8f571237ff6d3db0698](https://github.com/bruceblink/personal-agent-platform/commit/df692904ecb67a597539f8f571237ff6d3db0698)。PR #20 已合并 v0.6；PR #21 后的主线 CI [48202317095](https://github.com/bruceblink/personal-agent-platform/actions/runs/48202317095) 成功。PR #20 仅修改文档，没有新的 CI 运行，不将未触发计作测试通过。

- 新建 apps/desktop，包和可执行文件均为 pap-desktop。原生主窗口 1100 × 760；总览、Agents、Tasks、System、Events、Settings 可切换，正文可滚动。显示固定合成 Agent、任务、资源与事件；所有页面标记 SYNTHETIC DEMO，Manager 未连接，真实操作不可用。当前为英文界面。
- Rust 1.100.1，GPUI Kit =0.13.0，特性 gpui-pre/component/assets/x11；选择发布于 crates.io 的固定版本，不复制完整上游项目。独立 GUI Cargo.lock（blob a2c60cdf23471991f43ae6010c252d027129ceec）。根 Workspace 明确 exclude，四个原成员和根 Cargo.lock（blob 439391cf3f2bcc6f20c139b5e4916566fda6c8db）不变。
- D1 不接入 pap-storage、Policy、真实账户、主机指标、真实 Harness、网络服务或 Manager。没有提交、取消、授权签发或执行入口。D2 才建立可替换客户端合同，D3 接入已验收的只读快照。

## 2. Sprite 实际证据

复用既有 Sprite pap-phase0（Ubuntu 26.04.1 LTS，x86_64，Rust 1.100.1）。旧工作树未配置私有 Git 远端且无认证；通过获授权 GitHub 接口复制 main 的 37 个构建及相关文档 blob 到独立工作目录，逐个核对 Git blob SHA，不修改旧工作树。根 Cargo.toml 是原基线 37 个 blob 中唯一代码/配置差异。检查点 v18 保存经实际验证的开发状态，工作目录 /workspace/personal-agent-platform-d1。

| 检查 | 实际结果 |
| --- | --- |
| Desktop Rustfmt | 通过 |
| Desktop Clippy（all-targets，-D warnings） | 通过 |
| Desktop build（锁定依赖） | 通过 |
| Desktop 单元测试 | 3/3，零失败、零忽略 |
| 原生 Xvfb 窗口 | 1100 × 760，Mesa 软件 Vulkan，实际运行 |
| 导航 | 六个页面正文像素各异，返回总览正文一致；原生输入与截图 |
| Server 根 Workspace | 4 个原成员，fmt/Clippy、105/105 测试通过，零失败、零忽略 |

初次 Sprite exec 安装/编译响应遇到 transport_error；后续读取实际进程和日志确认操作继续且编译成功，没有重启或重复安装。首次主题按钮与深色背景不一致，设置 GPUI Kit Dark theme 后重新编译并采集最终截图。原生窗口退出由烟测回收该次专用进程；不声明真实业务任务回收。macOS、Windows 原生窗口尚未实际验证；macOS 编译/测试等待适用 CI，Windows 本切片未纳入桌面矩阵。

![D1 总览实际运行截图](screenshots/desktop-d1-overview.png)

最终截图 SHA-256：`328a6c11bbc3a16e7aa4b858a437c44dff4b51930fff171e168ef6afe6bac852`。上图直接来自实际 Sprite 窗口，非合成设计图片；窗口中显示的是合成数据。烟测脚本保存各页 PNG、窗口几何和结果；CI 上传证据。实际页面交互在固定窗口几何下验收，不代表任意 DPI、字体与窗口大小已通过。

## 3. 构建与复跑

Linux 需要 clang/libclang、Fontconfig、FreeType、Wayland/X11/XCB、xkbcommon、OpenSSL、zstd 和 Vulkan 运行环境。烟测另需要 Xvfb、xauth、xdotool、X11 工具、ImageMagick、DejaVu 字体和 Mesa 软件驱动。安装命令以 [Desktop CI](../.github/workflows/desktop-ci.yml) 为准。macOS 需要平台开发工具，尚待实际构建验收。

```sh
cargo fetch --manifest-path apps/desktop/Cargo.toml --locked
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
cargo build --manifest-path apps/desktop/Cargo.toml --locked --offline
bash apps/desktop/scripts/smoke.sh
cargo run --manifest-path apps/desktop/Cargo.toml --locked
```

最后一个命令要求实际图形环境。无 GUI 环境只记录编译或单元测试。根 Workspace 继续执行既有 Rust CI 与 main-only 隔离协议检查，不删除旧作业或改变安全权限。Desktop CI 为单独 Linux/macOS 矩阵；只在桌面和相关构建配置变更或手动调度运行，README/AGENTS 等既有纯文档规则仍适用。Windows 服务端检查不受影响。

## 4. 上游许可与边界

[GPUI Kit 0.13.0](https://crates.io/crates/gpui-kit/0.13.0) 发布包声明 Apache-2.0；PAP 自有代码继续 GPL-3.0-only。实际 Linux normal/build 依赖树列出 514 个唯一条目（含 PAP），扫描锁定发布包许可证表达式；主要为 MIT、Apache-2.0、BSD、Unicode-3.0、ISC、Zlib、0BSD、CC0、BSL-1.0 等。双许可 self_cell 选择 Apache-2.0；option-ext 0.2.0 为 MPL-2.0，源码未发现 Incompatible With Secondary Licenses 声明。保留上游文件及许可证，未将依赖源码重新许可。此为当前 Linux 开发依赖的初步许可核对，不是完整跨平台分发审计；其他平台依赖、字体/素材、完整第三方通知及发布义务须在分发前复核。本次不发布或分发应用二进制。

## 5. 关闭条件

最终 head 普通审查与适用 Server/Desktop CI 全部通过、实质问题已解决、合并及 main 复验通过后关闭 D1，更新 README 和开发计划。D2 再增加客户端视图模型、筛选/刷新/详情与加载/错误状态；S3 继续既定服务端顺序。保持 GPL-3.0-only、Rust 1.100.1、SQLite migration 1 与安全域不变。回滚仅撤销本桌面候选与对应文档，不触及现有数据库、Runtime 或其他 Sprite。

## 6. 2026-12-09 Lavapipe ICD 兼容修复

[PR #22 的 P1 普通审查意见](https://github.com/bruceblink/personal-agent-platform/pull/22#discussion_r4853021261) 指出 Linux 烟测固定使用 lvp_icd.json，不能覆盖 Ubuntu 的架构后缀布局 lvp_icd.x86_64.json。初始提交的 Desktop CI 和 Rust CI 已实际通过；该结果不能证明其他驱动安装布局兼容。

新增 `apps/desktop/scripts/lavapipe.sh`：按当前 uname -m 优先选择可读的本机架构清单，其次选择架构中立清单；缺失时明确失败，不降级到其他架构或 GPU 驱动。烟测在启动 Xvfb 前执行五组文件名回归，并记录实际选中路径；子进程使用明确选中的 VK_DRIVER_FILES，不沿用外部 VK_ICD_FILENAMES。保留所有实际窗口、六页面及返回总览断言。

在既有 pap-phase0 Sprite 的 D1 工作目录，最终版本 `bash -n` 两个脚本均通过，五组文件名回归通过（架构后缀、双文件优先级、通用文件、错误架构/驱动拒绝、空目录拒绝），并用实际安装的 /usr/share/vulkan/icd.d/lvp_icd.json 重新运行完整原生窗口烟测通过，七张截图均为 1100 × 760。架构后缀布局通过文件名 fixture 验证，未在另一台 Ubuntu 主机实际安装该布局。日志 /tmp/pap-d1-icd-fix-final.log，窗口证据 .pap-d1-evidence/icd-fix-final/。应用源码和两个 Cargo.lock 保持原 SHA。此次修改仅测试基础设施及验收记录；最终提交仍需重新取得适用 GitHub CI 和普通审查。

受测脚本 blob：
- smoke.sh：`f2f6eb5100606dbd2f0900ffed36d074bf9bb822`
- lavapipe.sh：`9b55660ace633332bf39154f608fa15e8802b01b`

## 7. 2026-12-09 与 S4-A 主线组合验收

[PR #24](https://github.com/bruceblink/personal-agent-platform/pull/24) 已完成最终普通审查及 PR CI 后合并为 `eb718b1ac78c132723462b7b64d1065a78f4dbda`；合并树与该候选树一致，S4-A 远端源分支已清理。服务端主线验收见 [主线 CI 48314443238](https://github.com/bruceblink/personal-agent-platform/actions/runs/48314443238)，不以合并替代主线验收。

D1 原组合候选 `780e612b7c95497932115a090af6495f072936f9` 的 Rust CI 48294420520 三平台各 120 项、Desktop CI 48294420548 Linux/macOS 各 3 项均通过，Linux 窗口导航通过；原 P1 线程已关闭。两轨组合的 45 个代码、配置、锁文件及构建相关文件已在 pap-phase0 独立工作目录 `/workspace/personal-agent-platform-integration` 实测：根 Workspace 137 项、桌面 3 项、Lavapipe 五组回归、六页 Xvfb 导航和返回总览均通过。见 [组合工程验收](https://github.com/bruceblink/personal-agent-platform/issues/1#issuecomment-7550496593)。本次重新核对该目录的 45 个 Git blob 与最新 main 和 D1 的组合内容一致。无交叠的功能变更；D1 应用及独立桌面锁不变，根锁变化只来自 S4-A 的固定解析依赖。该本地证据不替代最新组合 head 的普通审查、适用 CI 或合并后验收。macOS/Windows 原生窗口仍未实测，D2 尚未实施。

## 8. 2026-12-10 正式验收关闭

[PR #22](https://github.com/bruceblink/personal-agent-platform/pull/22) 最终 head `ecc7918b30aae20c26b67ec76adfe240c4f23cd1` [普通审查](https://github.com/bruceblink/personal-agent-platform/pull/22#issuecomment-7542482889) completed、无发现、无未解决意见，原 P1 线程 resolved。PR Rust CI [48315452312](https://github.com/bruceblink/personal-agent-platform/actions/runs/48315452312) 三平台各 137 项通过；Desktop CI [48315452269](https://github.com/bruceblink/personal-agent-platform/actions/runs/48315452269) Linux/macOS 各 3 项通过，Linux 五组驱动回归与六页面窗口交互通过。采用保留历史 merge 合并为 `054fca73b36aa295ea0c28d6365c8cf0cc231809`，合并树与最终候选无差异，源分支已清理。

D1 与 S4-A 已在 main `054fca73b36aa295ea0c28d6365c8cf0cc231809` 完成组合验收：[主线 Rust CI 48465473317](https://github.com/bruceblink/personal-agent-platform/actions/runs/48465473317) 三平台各 137 项（含 S3 15 项、S4-A 17 项）和 Linux 隔离协议 10 项，[主线 Desktop CI 48465473324](https://github.com/bruceblink/personal-agent-platform/actions/runs/48465473324) Linux/macOS 各 3 项及 Linux 原生导航通过。 已复核实际日志，零失败、零忽略。历史 S4-A 主线两次 macOS 作业因未获 Runner 而取消，不修改其失败记录；D1 候选已具备完整三平台及桌面适用 CI，合并后在新 main 完成两者联合验收。D1 仅限原生合成工作台；macOS 原生窗口、Windows 桌面、任意 DPI、完整分发许可审计和真实 Manager/执行尚未验收。
