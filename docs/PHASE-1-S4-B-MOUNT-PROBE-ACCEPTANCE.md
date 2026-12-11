# Phase 1-S4-B — 安全暂存与真实只读挂载验收入口

日期：2026-12-11。状态：实现候选，已纳入 PR #31；真实特权正向挂载待合并后 CI。基线为已完成组合验收的 main `6ff799a793f4e552d0889cef95aa729ea7ba32c6`（PR #29 D3 与 PR #30 归档密封）。D3 主线 Rust CI 48677094588、Desktop CI 48677094498 均成功，历史固定隔离协议 10/10；两阶段已验收子切片不重复开发。

## 合同与变更

本候选包含前两轮已经完成 Sprite 验收的 [安全暂存](PHASE-1-S4-B-STAGING-ACCEPTANCE.md) 和 [挂载身份校验](PHASE-1-S4-B-MOUNT-VIEW-ACCEPTANCE.md)，并新增独立的 main-only 正向 mount 验收入口。

- 仅受信任的已审查 main push/dispatch 执行特权测试，独立 disposable Ubuntu 24.04 runner，构建阶段无权限提升；PR 仅执行正常工程测试、脚本语法和挂载信息解析测试。保留既有 Ubuntu 22.04 固定隔离协议作业和文档过滤，不移除门禁。
- `scripts/pinned_package_mount_probe.sh` 要求受信任 host 的精确归档和已构建 probe。只创建新私有临时目录，`unshare --mount --propagation private --fork --kill-child=KILL` 内检查 namespace 与外部不同，建立独占 tmpfs（768 MiB、128 inode、0700、nosuid,nodev,noexec）。外部 namespace 不执行 mount；任何失败无宿主回退。固定总时限 180 秒、5 秒强制终止宽限；正常 umount，命令失败保留失败状态，外层仅 rmdir 空目录。
- `verify_staged_mount` 开发者例程首先验证真实 namespace、root-owned tmpfs 根、容量及 flags。对实际 `/proc/self/mountinfo` 进行最多 1 MiB 的解析，要求同 device 仅一个 mount、精确 mount ID、根为 /、无传播别名、tmpfs 类型、mount 与 superblock 读写属性一致。此检查是当前 namespace 的观察，不证明宿主或其他 namespace 不存在恶意引用。host 必须保持独占新 filesystem。
- 密封并安全暂存真实发行包；复核挂载身份；对整个独占 tmpfs 执行只读 remount（不是仅只读 bind view），保留 nosuid/nodev/noexec。随后消费 StagedPackage，验证实际 ReadOnlyPackageView，复读完整树并复核 mount/superblock 与 inode。只在该临时测试树尝试创建新 sentinel，必须实际返回内核 EROFS；再次复读全部树确认没有额外条目。没有执行任何发行包内程序，不授予产品执行权限。root/host 仍是可信前提。
- 新增 rustix 的 mount feature 仅在 Linux dev-dependencies 中使用；产品库不调用 mount API。根和桌面锁仅保留 staging 前置的 flate2 固定依赖变化；无新增版本或权限策略/SQLite Schema 变化。正向 mount 作业为实际功能验收，而非独立 Security Review。

## 本地实际验收

Sprite pap-phase0，Rust 1.100.1，工作目录 `/workspace/personal-agent-platform-s4b-mount-probe`。与最终合并主线逐 blob 核对 59 个源码/构建文件，预期变化仅本切片。实际执行：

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
python3 -m py_compile scripts/pinned_package_manifest.py
```

全部通过。根 Workspace 185/185，独立例程 parser 3/3，桌面 27/27，零失败零忽略。三项 parser 回归验证 mount/superblock 读写属性、所有必需 flags、别名/传播/错误根/错误 fs 类型、无关 mount 与格式错误。直接以当前同一 namespace 调用 probe，实际返回 private mount namespace required，退出 1。前一 staging/mount-view 真实归档 52 项、540530246 payload bytes 及 13 项专项回归保留；未修改其受测算法。初次 Sprite exec 短暂 transport_error，重新连接核验实际保存文件与已完成测试日志，再跑最终两套工程门禁；未重复启动并行写入者。

本轮新私有 user/mount namespace 中 1 MiB tmpfs 挂载前置试验实际失败，exit=32；外部 namespace 身份前后相同，未尝试宿主挂载或扩大 Sprite 权限。故未运行正向完整 mount probe，不报告 PINNED_READONLY_MOUNT=PASS。日志 /tmp/pap-tmpfs-preflight.log、/tmp/pap-staged-mount-same-namespace.log、/tmp/pap-s4b-mount-probe-final-root.log、/tmp/pap-s4b-mount-probe-final-desktop.log。

## 退出条件

普通源码审查、适用 PR Rust/Desktop CI（特权两项作业按原规则 skipped）、精确合并、主线全部实际作业（含既有固定隔离协议和新真实 tmpfs probe）成功后，才关闭本暂存/只读视图子切片。即使 probe 通过也不代表允许执行包内程序或已完整 S4-B。后续可信 installer 的最小执行权限、真实 namespace/独占进程、实际资源限额与协议 driver 仍需实现，保留 S4-C/D 真实取消回收与产品端到端验收。回滚仅撤销本切片代码、测试工作流新增项、依赖及验收文档，不改变历史协议 probe、Policy 或存储合同。
