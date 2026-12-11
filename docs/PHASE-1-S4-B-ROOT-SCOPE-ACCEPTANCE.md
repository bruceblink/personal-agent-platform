# Phase 1-S4-B — 文件系统根与工作目录身份核验

日期：2026-12-11。状态：实现候选，待普通源码审查、适用 PR CI、合并及真实主线 root/cwd 探针验收。功能基线 main e00082fff9130a2b84e4d9a1eccdd65cbdfb774f（PR #41，两套主线 CI 48788358275/48788358276 全部通过）；纯文档收口 PR #42 已合并为 8c02b34b46d349847c01d17d25906f019572fefe，源码基线不变。本子切片不关闭完整 S4-B。

## 固定合同

- Linux-only OuterRoot 观察可信 host 在转换前真实打开的根目录设备 major/minor 与 inode。固定 pap-root-v1 记录，最长96字节、规范十进制、设备字段 u32、inode 非零，拒绝缺失、溢出、多余及异常格式。跨 namespace 不以 mount ID 不同代替 backing root 不同。交接记录的来源仍是可信 host 前提，不可作为任意用户、模型或外部文件提供的授权。
- RootScope 必须复用已验收实际 PID-1 SupervisorScope。固定打开 / 的 O_PATH 根，核验 statx 类型、inode、device、mount ID、uid/gid/mode，要求不同外部 backing inode、真实 MOUNT_ROOT、tmpfs magic、nosuid/nodev、root:root 0755。固定 dirfd 相对 openat2 打开 work，禁止跨 mount、symlink 或 magic link；工作目录与根同 mount/device、不同 inode、65534:65534 0700。持有两个 CLOEXEC FD，前后重复核验真实 / 与 /work、retained FD 和监督器实际 /proc/PID/root、cwd。仅固定内核 proc magic link 通过 O_PATH 观察对象身份，不读取任意子进程文件内容。
- OwnedDirectChild::verify_filesystem_scope 复用 live retained pidfd、实际 namespace/固定凭据和 per-process 资源 profile 前后核验，读取同一 child 的 root/cwd 内核对象，要求对应 mount/device/inode/owner/mode 与 RootScope 一致；重复观察拒绝不同 root 或 cwd，失败保留 owner。真实 root scope probe 另先调用已验收 verify_stdio_boundary。没有任意 PID、根路径或工作目录输入，没有新的进程启动授权。
- 新 scripts/root_scope_probe.sh 仅在已审查 main 的 disposable Linux CI 执行。真实外部 namespace/root capture；独立 private mount/net/pid/ipc/uts namespace、45秒+5秒外层时限。新128 MiB/256 inode tmpfs，固定 /work owner/mode，固定只读 /usr bind 供合成动态解释器和 reviewed Rust probe 使用、标准 usr-merge symlink、私有 procfs。实际 pivot_root 并 detach/remove old-root，监督器在 /work 执行固定 probe。没有绑定完整宿主根、home、etc、dev、run；不运行发行包内程序，不启动 Harness 或真实账户，不增加任意命令入口。外部 mount namespace、namespace baseline、root baseline 和空临时目录须保持不变。原 mount、namespace/profile/FD 和固定协议验收步骤保留。
- 实际正向：不同外部根、当前共享根 baseline 拒绝、实际已降权且固定资源/stdio 的合成 child root/cwd 匹配；负向：同 root 的实际 child cwd 为 /，且固定凭据与 stdio 正常，必须明确 ChildWorkingDirectoryMismatch；两个 child 实际回收。测试还检查 /old-root 不存在。此证据不证明所有 descendant mount 内容或无可写 backing alias、所有 host 文件不可达、全线程/连续隔离、网络出站策略或完整进程树回收；/usr 仅为合成验收的只读视图，不是生产包树。真正产品 launcher 仍须独立检查完整 mount allowlist、根切换与 package exec 入口、FD 及网络边界、资源/回收；不允许宿主执行回退。

## Sprite 实际验收

pap-phase0，Rust 1.100.1，独立目录 /workspace/personal-agent-platform-s4b-root-scope；78 个已合并主线工程 blob 核验。新增五项专项：真实外部根 record 与共享 backing root 拒绝；异常 record；真实 child root/cwd 观察及错误期望身份拒绝；普通目录不能冒充私有 mount root；固定 work 缺失或 symlink 拒绝。实际 root Workspace 223/223（218+5）、挂载 parser 3/3、独立桌面27/27，零失败零忽略；fmt/check/Clippy -D warnings 和脚本 bash -n 通过。实际 Linux D1/D2/D3 原生窗口、WAL header/sidecar、X11 repeated launch、fixture bytes 全通过；证据 /tmp/pap-root-scope-native.yH1ChdYT。日志 /tmp/pap-root-scope-workspace.log、/tmp/pap-root-scope-desktop.log。

真实 --capture-root 成功；在普通同 namespace 执行 --verify-root 实际拒绝 NotSupervisorPid1（exit1）。真实私有 user/mount/net/pid/ipc/uts 新 procfs 前置试验失败：mount /proc Operation not permitted（exit1），外部 mount namespace 身份不变。未执行新正向 privileged pivot_root probe，不宣称 PAP_ROOT_SCOPE=PASS。实际 root/cwd 正向及 wrong cwd 负向须合并后主线执行。日志 /tmp/pap-root-scope-same.log、/tmp/pap-root-scope-preflight.log。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test -p pap-runtime --locked --offline harness::root_scope -- --nocapture
cargo test --workspace --locked --offline
cargo test -p pap-runtime --example verify_staged_mount --locked --offline
cargo build -p pap-runtime --example verify_namespace_scope --locked --offline
bash -n scripts/root_scope_probe.sh
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
```

根及桌面 Cargo.lock 逐字节不变；无新依赖、Policy、Schema 或桌面产品源码变化。工作流仅在既有受信 main-only mount 作业追加独立合成 root probe、在正常 PR 检查增加脚本语法；原门禁不变。

## 退出条件

精确候选普通代码审查、全部适用 Rust/Desktop PR CI、合并、真实 main root scope 和原 stdio/profile/namespace/mount/协议以及全部工程 CI 通过后才关闭本子切片。后续完整 mount allowlist 与网络边界、可信 Launcher/独占 supervisor、aggregate 资源限制、协议 driver，保留 S4-C 进程树/取消回收与 S4-D 产品 Adapter 端到端验收、D4 依赖 S5。不得以此子切片授予真实执行或生产账户权限。
