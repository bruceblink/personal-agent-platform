# PAP 桌面双 Workspace 的 CI 输入边界研究

2026-12-26。研究基线为 `4808af66ba0225041a1329fe85ff165cbae80737`。以下为该基线的源码、实验和迁移建议。

2026-12-29 核对。PR #84 已以文档变更合并，路径调整仍是研究建议。PR #83 后续已取得适用 CI 证据。第 3 节发现的发布作业名称差异已由 `dea0cdd` 修复，合成预检成功。当前实施和发布状态见 [主线开发计划](DEVELOPMENT_PLAN.md)。

## 1. 源码与实测

- `apps/desktop/Cargo.toml` 是 GPUI 桌面独立 Workspace，成员仅 `pap-desktop`，本地依赖 `pap-domain`、`pap-storage`、测试依赖 `pap-runtime`。CI 还构建历史测试数据，并执行 Linux 原生窗口、导航和历史快照脚本。
- `apps/desktop/rune-du0/Cargo.toml` 为独立 Rune Workspace，成员仅 `pap-rune-du0`，本地依赖仅 `pap-domain`；其 `src/lib.rs` 通过显式路径读取旧桌面的 `client.rs`、`navigation.rs`，客户端测试又引用 `client/tests.rs`。
- `crates/pap-domain/Cargo.toml` 从根 Workspace 继承 package 元数据及 lint。根 `Cargo.toml`、`rust-toolchain.toml` 对两个桌面 Workspace 均构成输入。还要考虑各 Workspace 的祖先目录中新增的 Cargo 配置或工具链文件。
- 当前 Desktop CI 的 `apps/desktop/**` 包含嵌套 Rune Workspace，当前 Rune CI 却没有根 Cargo 和工具链的触发路径。两者 push 和 pull_request 路径规则各自一致，并保留 workflow_dispatch。

在独立、干净的 macOS ARM64 Git 副本中，Rust 1.100.1 实际运行：

```bash
cargo metadata --locked --manifest-path apps/desktop/Cargo.toml --format-version 1 > legacy.json
cargo metadata --offline --locked --manifest-path apps/desktop/rune-du0/Cargo.toml --format-version 1 > rune.json
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
# 在仓库外临时保存整个 rune-du0 目录；再次执行同一命令。
cargo metadata --offline --locked --manifest-path apps/desktop/Cargo.toml --format-version 1 > legacy-without-rune.json
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cmp legacy.json legacy-without-rune.json
# 恢复临时目录；验证 git diff 与 status 均无变化。
```

最初 offline 缓存缺失 gpui-pre 0.3.16；一次正常锁定依赖下载后命令成功。旧桌面完整 metadata 有 816 个包，Rune 78 个包；移动嵌套目录前后旧桌面完整 metadata 字节一致，两个 fmt 检查成功。旧桌面 metadata SHA-256（含实验绝对目录，不能作为可移植黄金值）：`e8adc1f7602f4f0123f53e45fc42e6ec9a47f79451e20db5d06480100aa3a3ba`。本实验不是 GPUI 原生编译、窗口或功能验收，不证明 hosted runner 恢复。

## 2. 四种变更及建议的检查范围

- Rune 独有源码、脚本、清单、锁：未来仅 Rune 对应工作流负责，不重复构建旧 GPUI。实际旧 Desktop CI 当前仍触发。
- 共享 `client.rs`、`client/**`、`navigation.rs`、`pap-domain/**`、根 Cargo / 工具链：两工作流均负责。根 Rust CI 原有规则不变。
- 旧桌面独有源码、脚本、历史快照、存储或 Runtime 测试依赖：旧 Desktop 继续负责。
- 混合变更、影响未知、祖先构建配置、工作流或门禁迁移：保留全部实际适用检查；不可因某个文件属于 Rune 而忽略同一 diff 内旧桌面或根构建输入。纯 Markdown 过滤保留。

建议后续专门进行输入路径治理：旧 Desktop 在正向 `apps/desktop/**` 后排除 `apps/desktop/rune-du0/**`；Rune 补充根与祖先 `.cargo/**`、根 Cargo 清单、root/祖先工具链路径，两端补 `apps/.cargo/**` 等共同祖先路径。若将来 Rune 直接引用更多旧桌面或存储模块，应先调整共同输入路由再实现。不要修改任何实际测试步骤、Runner 平台、依赖或 release preflight 规则以解决排队。

利用 Ruby YAML 解析两个实际工作流，核对 push/PR 路径数组完全相同；在本地按目前仅用的 `*`、`**`、`**/` 与按序 `!` 排除模式建模，15 组代表路径结果符合预期：Rune 源码、Rune 锁、共同 client、client 测试、navigation、domain、旧源、runtime、根 manifest、根 toolchain、根 Cargo config、旧桌面祖先 config、apps 共同祖先 config、混合 diff、Rune README。该模型不是 GitHub Actions 路径过滤实测。

正式落地需独立 PR：核对正负向与混合 diff 的 push/PR 规则，保留手动整体验收和现有发布检查，运行两端实际 CI，观察新规则下真实触发结果。GitHub 路径过滤的大 diff 边界同样须保留安全处理。研究时 PR #83 的旧 Desktop macOS 作业曾排队取消，后续按原规则完成验收。

## 3. 独立发布阻塞诊断（不在本研究中修复）

`scripts/release_preflight.py` 的 `RUST_JOBS` 固定键为 `Pinned package / read-only mount acceptance`，当前真实 Rust CI 作业名已为 `Pinned package / trusted App Server launch acceptance`。从官方 API 只读取得真实主线 [Rust CI 51923978678 attempt 2](https://github.com/bruceblink/personal-agent-platform/actions/runs/51923978678/attempts/2)，实际五项全部 success。将响应交给该提交的原始 `validate_jobs(payload, "ci.yml")` 实际复现：

```text
GateError: ci.yml: missing, duplicate or changed job set; review gate
```

对前一份真实完整运行 51822207453 attempt 1 同样复现。该拒绝是预检严格匹配所致，不代表原 CI 功能失败，也未创建 Tag、发布或改变门禁。应在独立治理切片核对全部必需现行步骤并同步固定名称、补真实证据回归；不得放宽为任意成功作业。发布前仍须实际运行确切 main SHA 的原 Rust/Desktop 全部适用验收，不能将未触发的工作流记为成功。
