# Phase 1-S4-B — 固定三入口只读执行视图

日期：2026-12-12。状态：实现候选；本地静态检查已通过，待普通代码审查、PR CI 及 main 实际验收。基线为 PR #58 后 main `a3d5441da01c8f7bb6cf2a0bf0a0c4b89921b9de`。设计依据：[ADR 0008](adr/0008-fixed-codex-executable-view-and-trusted-launcher.md)。

## 范围

- 保持原始固定发行包 /opt/codex-package 和第二目录视图 /opt/pap-exec 的只读、nosuid、nodev、noexec 边界。只检查三个固定 ELF 文件的只读执行别名，严格核验七挂载拓扑、设备、inode、mount ID、所有者、权限、大小、单硬链接及原发行包摘要/ELF。
- 新增 FrozenExecutableView，保留固定挂载身份和描述符；不提供任意路径、命令、原始 FD 或生产执行授权。验收辅助程序由受信宿主在一次性私有 namespace 中准备固定文件级视图；不运行发行包程序，不接入真实账户或外部模型。
- 更新固定挂载正向及拒绝额外挂载、替换、错误标志和恢复的检查。现有独立只读/noexec 暂存和合成执行验收继续由 CI 执行。完整可信 Launcher、独占 supervisor、持续隔离和资源回收尚未完成。

## 普通代码审查修订

- 恢复并扩展固定路径重新观察前后与已保存 mount ID、设备和 inode 的比较；持有的执行别名描述符再次与摘要/ELF 已绑定的源文件核验。该证据仍限定为可信宿主控制的时点观察。
- 拒绝无效、溢出或零 mount ID 与 parent ID，恢复不同 inode 的实际 verifier 回归，并覆盖异常设备视图。保留原始包完整摘要校验；消除同次 recheck 的重复全树散列，不降低内容或拓扑约束。
- 特权探针增加固定文件别名临时切换 noexec 后的显式拒绝及恢复；只有真实 main 作业通过后才记录这一检查成功。本地未运行特权探针。

## 本地与 CI 分工

按所有者 2026-12-12 的新要求，本候选在 Sprite pap-phase0 上仅执行以下最终检查，Rust 1.100.1，退出状态均为 0：

```sh
cargo fmt --all
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
```

本轮未执行最终候选的 Workspace 测试、桌面测试或真实隔离探针。此前开发中的测试结果不计为最终候选通过。完整测试和实际功能验收由既有 GitHub Actions 作业承担。不得把主线专用特权作业在 PR 上的 skipped 状态视为通过。

## 退出条件

普通代码审查和适用 PR CI 通过后才能合并。main 必须核验原有实际隔离验收、三平台 Rust 与桌面回归，以及新 PAP_FROZEN_EXEC_VIEW=PASS 和 PAP_FROZEN_EXEC_VIEW_NEGATIVE=PASS 实际标记。若发现代码缺陷、证据不一致、挂载不兼容或超时，停止后续启动切片，修复并复验，不放宽门禁。未实际执行包内程序；不将执行视图核验表述为可信 Launcher 或完整 Harness 已验收。
