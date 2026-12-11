# Phase 1-S4-B — 安全暂存与真实只读挂载验收入口

日期：2026-12-11。状态：PR #31 已合并；安全暂存、挂载身份检查及真实只读挂载子切片已验收关闭。基线为已完成组合验收的 main `6ff799a793f4e552d0889cef95aa729ea7ba32c6`（PR #29 D3 与 PR #30 归档密封）。D3 主线 Rust CI 48677094588、Desktop CI 48677094498 均成功，历史固定隔离协议 10/10；两阶段已验收子切片不重复开发。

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

## 2026-12-11 正式合并及主线验收关闭

S4-B [PR #31](https://github.com/bruceblink/personal-agent-platform/pull/31) 已合并并完成安全暂存、挂载身份检查及真实只读 tmpfs 子切片验收。main `b6d9bd9b793ec9c6cb95d8c96659e9bb210b7991` 的 [Rust CI 48681180287](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287) Linux Workspace 185 + parser 3、macOS/Windows 各144、既有固定隔离协议10项；[Desktop CI 48681180346](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180346) Linux/macOS 各27及 Linux D1/D2/D3、WAL/X11/文件字节不变均成功。[真实挂载 job 149632135003](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287/job/149632135003) 实际验证52条目、540530246字节、superblock ro 和内核 EROFS，未执行包内程序。完整 S4-B 仍需可信 installer 最小执行入口、实际隔离、独占进程、资源限额及协议 driver。

最终 head `ef62dea240ebacbc2877c55983534eb0113541a8`，普通源码复审 [6290656117](https://github.com/bruceblink/personal-agent-platform/pull/31#pullrequestreview-6290656117) 由获授权研发会话完成，非独立第三方审核；自动审查未计为成功。PR Rust/Desktop CI 48679567216/48679567316 全部适用作业成功。合并 tree `2e92c60909bd482ea2b88ae541fc2768c7dd044b` 与受测候选完全一致，PR #31 源分支清理。PR #30 的旧已合并源分支仍存在，连接器无删除 ref 接口，待清理。

实际主线 Rust 五作业全 success，Linux 185+3、macOS/Windows 各144，原隔离协议10/10；Desktop 两作业 success，实际日志 Linux job 149632134056 与 macOS job 149632134501 各27/27，零失败零忽略，Linux D1/D2/D3/WAL header/sidecar/X11/fixture bytes 全 PASS。真实 mount job 149632135003 于 2026-12-11T00:25:10.1324924Z 输出原文：

```text
PINNED_READONLY_MOUNT=PASS entries=52 payload_bytes=540530246 kernel_create_denied=EROFS superblock_ro=true
```

此前 Sprite 正向挂载失败是历史本地限制，不改写。实际通过的是受信 main 独立 tmpfs 只读非执行挂载和文件完整性验收，不是产品 Harness 执行、完整隔离或回收证明。此子切片正式关闭；下一切片可信 installer 最小执行入口，保持 S4-B/C/D 其他门禁与 D4 依赖 S5。
