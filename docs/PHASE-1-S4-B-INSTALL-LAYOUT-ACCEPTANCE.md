# Phase 1-S4-B — 可信安装器最小权限准备与冻结

日期：2026-12-11。状态：实现候选；实际特权正向准备/冻结验收待 PR 合并后主线 CI。基线为已验收功能主线 `b6d9bd9b793ec9c6cb95d8c96659e9bb210b7991` 与纯文档收口 [PR #32](https://github.com/bruceblink/personal-agent-platform/pull/32) 合并提交 `172fb9428a6c3eedf7eeb4d5257e300cec9876fe`。已验收安全暂存及真实只读 mount 不重复开发。完整 S4-B 未关闭。

## 固定合同

- StagedPackage::prepare_minimal_layout 消费已验证完整暂存树。只接受实际 root-owned 专用 tmpfs mount root，UID/GID 均为 0，容量 540530246 至 805306368 字节、inode 1 至128，必须实际 nosuid/nodev/noexec 且为读写准备阶段。通过实际 statx FD identity、fstatvfs 和最多1 MiB 的 kernel procfs mountinfo 核验同一 device 仅一个可见 mount、精确 mount ID、tmpfs、根为 /、无传播别名及 mount/superblock 属性一致；普通暂存目录拒绝。可信 host 必须控制独立 backing filesystem/namespace，不声称证明其他 namespace 无恶意引用。
- 固定 synthetic App Server 候选权限 profile：仅 bin/codex、bin/codex-exec-server、codex-resources/bwrap 设0555；codex-package.json 设0444；根及 bin/codex-path/codex-resources 目录设0555；其余目录0500、文件0400。实际仍保持 noexec，任何包内文件均不启动。Code Mode host、rg、Voice host、Voice 资源均保持 root-only 非执行权限；该三入口候选是否足够支持最终真实协议，须在后续可信 launcher 实际验证，不能推断其他功能已支持。需要新增入口时必须显式调整固定 profile 与专项验收。
- 仅按编译期固定清单和内部模式表执行 FD fchmod，不采纳归档的动态路径或权限；入口必须唯一且 manifest 原本具备执行位，所有成员保持同 mount/device/UID/GID，拒绝符号链接、跨挂载、硬链接及特殊文件。执行准备前后复核完整树及实际 mount 属性。任何失败不返回 PreparedPackageLayout，host 必须丢弃整个私有 backing filesystem。
- PreparedPackageLayout 只暴露完整复核与固定入口数量，不提供 FD、path、进程启动或授权 token。host 在独立受信验收内将整个 backing tmpfs remount 为 ro/nosuid/nodev/noexec，再移交同根身份的 FD 给 into_readonly_layout；旧/新 FD 均要求实际同一 mount 和 superblock ro，拒绝仅 bind view 只读、挂载替换和可见同 device alias。ReadOnlyPreparedLayout 复核完整成员、精确投影模式及全部 SHA-256；两种 handle 都不授予执行权。整个安装器阶段仍不允许在宿主回退启动。
- 不改变已验收 ReadOnlyPackageView 的0400/0500模式合同。复用同一 verify_tree_modes 完整复读实现；原 staging 验收保留。扩展 existing main-only mount probe：两次独立 private mount namespace、各自新建768 MiB/128 inode tmpfs、各自180秒+5秒原时限；第一场景执行历史无执行位 staging 验收，第二场景执行新 minimal layout 准备、同 filesystem 只读冻结、完整复读和实际 EROFS。两次均 noexec、不执行包内二进制；任何一次失败则主线作业失败。原固定隔离协议 job 与 PR/主线 CI 门禁不变。
- 无新增依赖、Cargo.lock、桌面锁或工作流变更；既有 rustix mount feature 仍只用于开发者特权 probe。产品库不调用 mount/remount。未改变 SQLite Schema、Policy 或桌面产品源码。权限投影针对仅受信固定合成路径，不代表生产执行、权限授予或真实隔离回收。

## 本地实际验收

Sprite pap-phase0，Rust 1.100.1，独立工作目录 `/workspace/personal-agent-platform-s4b-install-layout`。逐 Git blob 核对收口后 main 67 个源码、构建文件。实际 fmt/check/Clippy -D warnings、根 Workspace 191/191（原185+6）、例程 mount parser 3/3、独立桌面27/27，零失败零忽略。19项 staging/mount/layout 专项包含新6项：固定三入口与其他模式、缺失入口/原不可执行入口拒绝、实际 NOEXEC 等 flags 与阶段、mount/superblock/alias/传播/类型解析、普通目录拒绝不改变模式、临时合成文件真实 FD 权限投影及额外 X 位/内容篡改拒绝。合成文件仅为 abc 字节，不启动任何程序。

实际同 namespace 调用新 probe 退出1，明确 private mount namespace required。脚本 bash -n 通过，原两锁逐字节不变。桌面实际 Linux D1/D2/D3、WAL header/sidecar、X11、fixture bytes PASS，证据 `/tmp/pap-install-layout-native.utGSLPaL`。日志 /tmp/pap-s4b-install-layout-root.log、/tmp/pap-s4b-install-layout-desktop.log、/tmp/pap-s4b-layout-same-namespace.log。最终新增的合成文件测试仅影响 #[cfg(test)]，未修改已通过桌面原生烟测的生产代码。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo test -p pap-runtime --example verify_staged_mount --locked --offline
cargo build -p pap-runtime --example verify_staged_mount --locked --offline
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
bash -n scripts/pinned_package_mount_probe.sh
```

## 退出条件

Sprite 仍无真实 tmpfs mount 所需权限，未执行新正向 privileged probe，不能宣称 PINNED_MINIMAL_LAYOUT=PASS。原 PR #31 正向 PINNED_READONLY_MOUNT=PASS 为已验收历史子切片证据，不替代新权限准备/冻结。须完成普通源码复审、适用 Rust/Desktop PR CI、精确合并及主线实际两场景 tmpfs、旧真实协议、完整工程 CI 后关闭本子切片。下一步建立实际独占进程与可信 launcher 的 namespace、降权、最小执行与 I/O/资源合同；保持 S4-C/D 真实取消/回收和端到端验收，不提前启动 S5 或 D4。回滚仅本权限 profile、共享完整树模式复核扩展与新增验收场景，不撤销历史已验收无执行位只读 mount。
