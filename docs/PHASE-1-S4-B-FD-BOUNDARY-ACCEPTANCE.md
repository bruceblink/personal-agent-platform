# Phase 1-S4-B — 继承 stdio 文件描述符边界核验

日期：2026-12-11。状态：实现候选，待普通源码审查、适用 PR CI、合并及实际主线正向/负向 FD 边界验收。功能基线 main ab84ef1e01129f285a844894bef6030d5ce8afbe（PR #39 全部主线验收通过）；纯文档收口 PR #40 已合并为 88395478a2bd50409325f0d365758bb4e5606807，源码基线不变。完整 S4-B 未关闭。

## 固定合同

- Linux-only FD 观察，复用已验收的 live OwnedDirectChild、SupervisorScope 和固定凭据/资源 profile 前后复核。无外部任意 PID、FD 数值、路径、命令或执行许可输入。只有当前 owner 一次性取得的、三个端点仍开放的 StdioTransport 才可进行核验。失败保留 owner 供可信外层终止及回收。
- 从实际 parent pipe FD 观察 pipefs magic、FIFO 类型、非零 inode、device/inode 身份、CLOEXEC 及 parent 读写方向；三个匿名管道必须互异。保留私有 PipeContract，与传输对象仍持有的实际端点重新比较，不暴露可伪造的序列化身份或 FD；不将其他 transport 作为本 child 的证据。关闭/失败 transport 不可使用。
- 使用既有实际 procfs 根与固定进程目录检查、openat2 固定 fd/fdinfo 目录。逐项枚举仅允许 0、1、2 三个描述符，遇到额外项立即拒绝，无任意目录内容读取。固定 kernel procfs fd magic-link 仅用 O_PATH 获取内核对象身份，不打开 child 描述符进行内容读写。验证 pipefs/FIFO/device/inode 与对应 parent pipe 一致、kernel 链接为 pipe:[inode]；固定 fdinfo 每条最多4096字节、规范八进制 flags、拒绝重复/异常字段、核验 child stdin 读与 stdout/stderr 写方向。
- 重复核验描述符集合、三个 pipe identity/方向，再核验集合；scope、固定 profile 与 live pidfd owner 在外层前后复核。仅证明受控 preflight 时点的 leader 描述符观察，不是原子快照、全线程/完整进程树或持续强制隔离。可信 host 必须独占控制 child、禁止竞态/未经授权的 FD 创建或传递；未来真正 Launcher 必须在最终执行入口重新核验，不能依赖早期观察。此模块不关闭其他进程的 FD，不启动 Harness，不授予文件系统、网络或真实账户权限。
- 扩展既有 reviewed-main-only namespace probe，在原 namespace/降权/限额场景后加入固定合成数据 echo：实际降权的两个独立 clean stdio fixture 应通过，互换 transport 应明确 WrongTransport；另一个保留额外 /dev/null FD 的 fixture 应明确 UnexpectedDescriptor，全部实际直接回收。合成 Python 程序仅关闭自身非 stdio 描述符，再处理固定管道字节；负向样本显式创建一个额外只读 FD，不执行任意命令。沿用原 namespace probe 30秒+5秒外层时限与既有 main-only 作业；不改变工作流或权限。
- 不新增依赖、锁文件、Policy、SQLite Schema、工作流或桌面产品源码。原低层 StdioTransport API 保留，新增真实匿名管道 contract 在 OwnedDirectChild 取得 transport 时记录；真正产品 launcher 必须强制执行完整前置核验。

## Sprite 实际验收

pap-phase0，Rust 1.100.1，独立工作目录 /workspace/personal-agent-platform-s4b-fd-boundary。逐 Git blob 核对76个已验收源码与构建文件。新增五项测试：实际三匿名管道身份/方向；实际额外 FD 拒绝；实际其他 pipe contract 拒绝；已关闭 transport 拒绝；八进制 flags 与唯一字段严格解析。

首次正向及错误 pipe contract 用例失败，实际诊断合成 cat 进程存在 FD 3、4（FIFO）。在测试专用 Python 中关闭非 stdio 后 exec cat，仍实际观察 FD 3、4；原因未确认，不据此声称产品漏洞或修改宿主执行环境。最终改为固定测试程序在自身清理后直接 echo 数据，不二次 exec；负向 fixture 显式保留额外 FD。产品校验未放宽。最终五项专项及根 Workspace 218/218（原213+5）、挂载 parser 3/3、桌面27/27，零失败零忽略。实际 fmt/check/Clippy -D warnings 全通过；D1/D2/D3 原生窗口、WAL header/sidecar、X11 repeated launch、fixture bytes PASS，证据 /tmp/pap-fd-boundary-native.YWHkXQU1。日志 /tmp/pap-fd-boundary-root.log、/tmp/pap-fd-boundary-desktop.log。根及桌面 Cargo.lock 逐字节不变。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test -p pap-runtime --locked --offline harness::fd_boundary -- --nocapture
cargo test --workspace --locked --offline
cargo test -p pap-runtime --example verify_staged_mount --locked --offline
cargo build -p pap-runtime --example verify_namespace_scope --locked --offline
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
```

## 退出条件

精确候选普通源码审查、全部适用 Rust/Desktop PR CI、合并后实际主线 PAP_STDIO_BOUNDARY=PASS 与原 profile/namespace/mount/协议及完整工程 CI 均通过后，才关闭此子切片。Sprite 既有私有 procfs mount 权限限制未解除，新的完整 PID-1 降权正向/负向集成 probe 未在本地运行，不计为通过。下一步仍需独立文件系统根与 cwd 身份、完整根切换及网络边界、可信 Launcher、aggregate 资源限制、独占 supervisor 与协议 driver，保留 S4-C 完整进程树/取消回收、S4-D 真实产品 Adapter 门禁。D4 依赖 S5。不得宿主回退或授权真实账户。
