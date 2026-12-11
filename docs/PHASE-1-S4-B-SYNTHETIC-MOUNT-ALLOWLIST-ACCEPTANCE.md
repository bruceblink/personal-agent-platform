# Phase 1-S4-B — 固定合成根挂载白名单

日期：2026-12-11。状态：实现候选，待普通源码审查、适用 PR CI、合并及真实主线挂载白名单验收。功能基线 main 6ced9fac2dc6e58975f5bc5286b429c4789e43aa（PR #43，两套主线 CI 48794907624/48794907646 均通过）；纯文档收口 PR #44 合并为 7a7aafd076b0881498fe6700853128562944d8f1，源码基线不变。本子切片不关闭完整 S4-B。

## 固定合成验收合同

- Linux-only SyntheticMountAllowlist 复用已验收 SupervisorScope 与 RootScope，不创建挂载、不启动进程、不签发执行许可。只检查现有固定合成根：/、/usr、/proc 恰好三个挂载；禁止其他挂载、重复路径、重复 mount ID/device、错误父挂载关系及可见 optional propagation 字段。要求 /usr 与 /proc 的 parent mount ID 为根 mount ID，根的 parent 允许不可见外部 ID 或自身 ID，不得指向两个子挂载。
- 实际 procfs /proc/PID/mountinfo 通过固定 procfs dirfd、openat2 BENEATH/NO_XDEV/NO_SYMLINKS/NO_MAGICLINKS、真实 procfs 普通文件打开，最多64 KiB，严格 UTF-8；规范十进制 ID 与 major/minor，固定 mount point、完整字段、文件系统根及读写标志核验。只允许 root tmpfs、proc procfs 与固定合成 /usr 只读 bind view；/usr filesystem root 限定 /usr 或 /，禁止明显非预期的 proc/sysfs/devtmpfs/devpts/cgroup 类型。该 /usr 视图来源由受信 fixture host 保证，不是生产包身份凭据或完整内容校验。
- 实际 root、/usr、/proc O_PATH FD/statx MOUNT_ROOT、mount/device/inode/owner/mode 与 fstatvfs 观察相互绑定；固定三个 mount ID/device 必须与真实 mountinfo 匹配，要求 nosuid/nodev，root 与 proc 为 rw，/usr mount 为 ro，proc noexec、root/usr 可供固定探针运行。root/proc superblock rw，/usr superblock 可以 rw 或 ro；只读 bind 视图不证明其他 namespace 或 backing filesystem 没有可写别名。观察前后复核三挂载身份、已验收 root/cwd 和 supervisor scope。
- OwnedDirectChild::verify_synthetic_mount_allowlist 仅针对实际 live retained-pidfd owner；前后通过 verify_filesystem_scope 复核原 namespace/凭据/限额及 root/cwd，比较实际 child mountinfo 与固定三 mount identity/parent/flags。错误保留 owner，不接受外部任意 PID、路径、策略或命令。仅受信静止 preflight 时点观察，不是原子快照或持续强制隔离。
- 扩展原 reviewed-main-only root scope probe：已实际 pivot_root 的固定合成 namespace 内，对当前 supervisor 和已降权、已有 stdio/profile/root-cwd 正向证明的 child 核验三挂载；保留原 shared root/wrong cwd 负向与直接回收。新增实际创建 1 MiB/8 inode 的 nosuid/nodev/noexec 私有 tmpfs 作为额外挂载，必须明确 UnexpectedMount，正常 unmount/remove 后重核原清单。只在独立合成根、受信 PID1 探针执行；继承原45秒+5秒时限，不改工作流、不增加新的特权 CI 作业。挂载失败或清理失败即验收失败，不回退宿主执行。没有真实 Harness、账户或外部命令输入。
- 此合同是现有合成 /usr 动态解释器探针的精确挂载拓扑，未建立生产 Harness 只读安装树、生产执行入口或网络/aggregate 资源/完整进程树回收。不能将合成 /usr 的 ro bind 视图推广为产品可访问宿主 /usr 的授权。下一步继续生产包挂载合同和网络边界；保留完整 S4-B/C/D 真实验收。

## Sprite 实际验收

pap-phase0，Rust 1.100.1，独立目录 /workspace/personal-agent-platform-s4b-mount-allowlist。核对81个已验收基线工程 blob。新增六项测试：固定三挂载及 ro bind；额外/重复/缺失/alias 拒绝；父关系/传播拒绝；mount 与 superblock 权限分别核验；异常格式/错误文件系统拒绝；实际普通进程内核 mountinfo 读取且不可冒充固定合成拓扑。首次 Clippy 冗余类型转换已修复，最终 fmt/check/Clippy 全通过。根 Workspace 229/229（223+6），挂载 parser 3/3，独立 desktop27/27，零失败零忽略。实际 Linux D1/D2/D3、WAL header/sidecar、X11 repeated launch、fixture bytes PASS；证据 /tmp/pap-mount-allowlist-native.zjbhqSGP。日志 /tmp/pap-mount-allowlist-root.log、/tmp/pap-mount-allowlist-desktop.log。实际构建 verify_namespace_scope 通过。根/桌面 Cargo.lock 逐字节与基线相同；无新增依赖、Policy、SQLite Schema、工作流、桌面产品源码变化。Sprite 既有私有 procfs 挂载权限限制未解除，新真实正向/负向额外挂载集成 probe 未运行，不宣称 PAP_SYNTHETIC_MOUNT_ALLOWLIST=PASS。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test -p pap-runtime --locked --offline harness::root_scope::mount_allowlist -- --nocapture
cargo test --workspace --locked --offline
cargo test -p pap-runtime --example verify_staged_mount --locked --offline
cargo build -p pap-runtime --example verify_namespace_scope --locked --offline
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
```

## 退出条件

普通源码复审、精确候选全部适用 Rust/Desktop PR CI、合并、主线实际 PAP_SYNTHETIC_MOUNT_ALLOWLIST=PASS 与原 root/cwd/FD/profile/namespace/mount/协议及完整工程 CI 均通过后才关闭本子切片。生产包 mount allowlist/exec 合同、网络、可信 Launcher、独占 supervisor、aggregate 资源限制、driver 和 S4-C/D 真实回收/端到端证据仍待完成；S5/D4 原依赖不变。不授予真实账户或生产执行权限。
