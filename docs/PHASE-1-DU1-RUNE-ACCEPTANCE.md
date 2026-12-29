# Phase 1-DU1 Rune 验收记录

日期为 2026-12-29。首轮候选已完成本地合成和离屏验证及主会话普通审查。Rune 托管作业和 Desktop Linux 作业已核对。Desktop macOS 作业在核对时仍排队。DU1 尚未正式关闭。

## 1. 范围与审查

对比基线为 DU0 主线 `4808af66ba0225041a1329fe85ff165cbae80737`。受测提交为 `d981a7fd424247a3663258e99b24ffdb2550298f`。

本次只核对 Rune 的 D2 合成列表、筛选、详情、刷新、错误提示和后台任务生命周期。沿用共享 `ClientState`，不建立第二套任务状态。主会话已对照 [D2 基线](PHASE-1-D2-CLIENT-ACCEPTANCE.md)、现有 GPUI 实现和 [ADR 0010](adr/0010-rune-desktop-rewrite.md) 完成普通审查。修复后未发现其他阻塞 DU1 的差异。此审查没有替代托管 CI。

本记录只适用于上述提交。[任务工作台设计](WORKBENCH-DESIGN.md) 描述用户要求的后续界面和功能。该变更仍属同阶段工作，须按变更范围重新验证。新界面和 DU2 不在本次证据范围内。

## 2. 行为核对

| 范围 | 核对内容 | 本地证据 |
| --- | --- | --- |
| 总览 | 数据来源、连接、时间、状态计数、合成资源摘要和任务名称、状态、所属 Agent。空数据显示明确提示。 | 离屏精确行、无障碍顺序和 1000 × 720 范围检查。已查看总览截图。 |
| Agent | 合成列表和详情使用共享身份。切换详情后只保留当前内容。 | 离屏选择场景核对按钮、详情、选中状态和焦点。 |
| 任务 | 五种筛选、数量、详情和无匹配提示。隐藏选中项时清除详情，返回全部不恢复旧选择。 | 离屏筛选与选择场景，及共享状态测试。 |
| 系统和事件 | 资源值标明合成。空资源和空事件显示提示。事件保持原有顺序。 | 正常数据离屏行检查。Rust headless 测试等待刷新完成后核对空态及无障碍文本。 |
| 设置和导航 | 保留未连接与真实操作不可用提示。六页切换只保留当前页，快速切换后焦点留在导航按钮。 | 六页和快速导航离屏场景。 |
| 刷新与退出 | 加载时移除旧数据和详情。拒绝过期结果。最多保留一个运行线程及一个最新等待代次。关闭和退出等待已拥有的线程结束。 | Rust headless 和刷新测试覆盖成功、空数据、失败、恢复、连续刷新、关闭和退出。 |

GPUI 演示使用 700 ms 异步等待，让加载状态可见。Rune 在首次加载状态提交后轮询有限的合成线程，并在完成后发布结果。两者都用于演示状态变化。该差异不能作为真实 I/O 耗时或性能比较结果。

## 3. 发现与修复

审查发现 Rune 总览缺少资源摘要和任务列表，系统与事件空数据时缺少提示。总览的任务行使用独立文本前缀，避免与任务页标签混淆。

新增离屏检查后，原二进制在总览行核对处失败。新增 Rust headless 空态测试也因缺少 `overview-resources` 失败，退出码为 101。修复后补齐总览资源、任务及空态，并补齐系统和事件空态。正常数据、选择筛选和空态回归均在本机通过。刷新失败、过期结果拒绝及恢复由现有状态和线程测试覆盖。

## 4. 本地验证

环境为 macOS ARM64、Rust 1.100.1。以下检查均已执行。构建、检查、测试和 Clippy 使用锁定的离线依赖。

```sh
rustup run stable rustc -Vv
cargo fmt --manifest-path apps/desktop/rune-du0/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/rune-du0/Cargo.toml --workspace --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/rune-du0/Cargo.toml --workspace --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/rune-du0/Cargo.toml --workspace --locked --offline
cargo build --manifest-path apps/desktop/rune-du0/Cargo.toml --locked --offline
```

格式、检查、严格 Clippy 和构建均通过。Rust 测试共 18 + 5 项通过，无失败或忽略。

在 `apps/desktop/rune-du0` 下运行 `python3 scripts/verify.py` 和 `python3 -O scripts/test_verify.py`。前者完成 12 次导航和 9 次选择筛选离屏检查。后者 9 项反向检查通过。已核对本机 21 份 PNG 和 JSON 的 SHA-256 与结果记录一致，并查看总览截图。产物保存在本机 `evidence/`，本记录未提交这些产物。

旧 GPUI 客户端另在 macOS ARM64、Rust 1.100.1 下验证。其工作区输入与受测提交一致。以下检查均通过，Rust 测试共 27 项。

```sh
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --workspace --all-targets --locked
cargo clippy --manifest-path apps/desktop/Cargo.toml --workspace --all-targets --locked -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --workspace --locked --offline
cargo build --manifest-path apps/desktop/Cargo.toml --locked --offline
```

本地 GPUI 检查不替代托管作业，也不证明 Rune 原生窗口通过。

## 5. 回滚与未验证事项

回滚限于 Rune DU1 候选及其共享客户端错误标签。回滚前核对后续调用方，再恢复受影响的代码和测试。保留 GPUI 入口、独立锁文件及既有业务数据。若共享错误标签已有其他使用方，须先处理这些依赖。

本次没有启动真实桌面窗口，没有验证读屏、输入法、GPU、系统窗口关闭或物理设备性能。无历史数据库 I/O、真实 Manager、账户或外部操作。历史只读快照和三平台原生等价验收留待 DU2。

## 6. 托管证据与待补事项

以下为 2026-12-29 14:46 UTC 核对时的状态。

- [Rune DU0 52542255672](https://github.com/bruceblink/personal-agent-platform/actions/runs/52542255672) 的 [Linux 作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/52542255672/job/162562793379) 和 [macOS 作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/52542255672/job/162562794098) 均成功。两平台日志各记录 18 + 5 项 Rust 测试、9 项 Python 反向检查及三个离屏标记通过。
- 主会话下载两平台产物，独立核对 checkout SHA 为 `d981a7f`。每平台 12 组导航和 9 组选择场景的 PNG 与 JSON 摘要均匹配结果记录。在两份下载产物上重新运行 `python3 -O scripts/test_verify.py`，各 9 项通过。
- [Desktop CI 52542255648](https://github.com/bruceblink/personal-agent-platform/actions/runs/52542255648) 的 [Linux 作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/52542255648/job/162562794631) 已通过 27 项测试及 GPUI D1/D2/D3、WAL、X11 和文件字节不变检查。这是旧客户端证据。
- 同次 Desktop CI 的 [macOS 作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/52542255648/job/162562795263) 在核对时排队。最终状态须另行核对并记录。未运行或取消的作业不能记为通过。

主会话须核对剩余作业结果及本次后续变更的适用验证，再决定是否关闭 DU1。
