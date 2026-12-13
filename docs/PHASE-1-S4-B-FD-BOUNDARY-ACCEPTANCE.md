# Phase 1-S4-B — 继承 stdio 文件描述符边界核验

日期：2026-12-11。状态：PR #41 已合并，继承 stdio 文件描述符边界核验子切片正式验收关闭。功能基线 main ab84ef1e01129f285a844894bef6030d5ce8afbe（PR #39 全部主线验收通过）；纯文档收口 PR #40 已合并为 88395478a2bd50409325f0d365758bb4e5606807，源码基线不变。完整 S4-B 未关闭。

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

## 2026-12-11 最终验收关闭

[PR #41](https://github.com/bruceblink/personal-agent-platform/pull/41) 继承 stdio 文件描述符边界核验子切片已验收关闭。main `e00082fff9130a2b84e4d9a1eccdd65cbdfb774f`，[Rust CI 48788358275](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358275) Linux Workspace218+parser3、macOS/Windows各144、原协议10项、两个真实 mount、namespace、profile 和新 FD probe；[Desktop CI 48788358276](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358276) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实 FD job149994512579](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358275/job/149994512579) 实际确认三匿名管道 identity/方向、错误 transport 与额外 FD 拒绝、直接回收。完整 S4-B 仍需真实文件系统根/cwd/完整 mount allowlist 与网络边界、可信 Launcher、独占 supervisor、aggregate 资源限制和协议 driver；不把 FD 时点观察代替完整隔离。

精确 head `1c8c9b6722c1f0105daf3023451ef73c22dcdab4`，普通源码复审6294465289（获授权研发会话，非独立第三方），自动 Code Review completed/no findings，无未解决线程；Security Review completed，摘要未列明确发现数（既有非阻塞配置）。PR Rust/Desktop CI 48733399203/48733399021 实际成功。合并 tree `fb3f2f61b73b5c902f79ec2c96c50b9755bdc4ea` 与受测候选一致，#41 源分支清理。主线五 Rust 作业、两 Desktop 作业均成功，实际日志零失败零忽略；原10协议无真实账户、两mount、namespace、profile、Linux native D1/D2/D3/WAL/X11/fixture bytes PASS。新实际主线日志：

```text
PAP_STDIO_BOUNDARY=PASS descriptors=3 pipe_identities_bound=true directions_verified=true wrong_transport_rejected=true extra_fd_rejected=true direct_children_reaped=true
```

保留初始 Sprite 额外 FD3/4 的真实失败及本地私有 mount 限制历史；不宣称最终 exec 边界、连续隔离、全部进程树回收或真实 Harness 运行已经证明。下一切片为文件系统 root/cwd 身份。PR #30 旧已合并源分支仍待清理。

## 2026-12-13 监督进程自身 FD 表补充核验

`verify_supervisor_inheritance` 的枚举对象是当前监督进程；此前 CLOEXEC 正反例只把同一枚举函数用于合成 child PID。本次新增 `supervisor_preflight_checks_its_own_descriptor_flags`，通过 `--exact` 单独启动测试二进制两次，并在每个隔离测试进程内创建额外 `/dev/null` FD：默认 `CLOEXEC` 时枚举成功，清除 `CLOEXEC` 后枚举返回 `UnexpectedDescriptor`。用例清除子测试环境中的其他变量，只向子测试传入固定模式；父测试进程不修改环境。两个子测试均退出成功。

Ubuntu-24.04 WSL2、stable 1.100.1、Linux 内核 6.6.114.1：针对 `fd_boundary`、`owned_child` 与 `app_server_launch` 过滤运行 21 项，全部通过；冻结安装探针 example 与测试的 Linux Clippy `-D warnings` 通过。独立 Cargo target `/tmp/pap-j1-acceptance.SpEYl9eO` 使用前确认不存在，验收后已删除。Windows stable MSVC 的 workspace fmt、check、Clippy、冻结安装探针 example build 和 pap-runtime 60 项测试通过；Linux-only FD 模块不在 Windows 目标编译。

这补充只在普通 Linux 测试进程中验证当前进程 FD 表扫描器的两种标志状态。它没有建立私有 PID namespace，也没有以 PID 1 调用 `verify_supervisor_inheritance`。实际七挂载环境的固定入口依旧未运行；不得把本次单测作为该特权入口或真实 Launcher 验收。

## 2026-12-13：自身 FD 回归的测试夹具修复候选

主线 e96428d140e697ae31b33a5c202207c1d800e342 的 [Linux Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49083866774/job/150984725900) 自身 FD 正向用例返回 UnexpectedDescriptor；同提交的固定包/只读挂载专项作业成功。推断为测试启动器的额外可继承 FD 污染测试夹具；不据此放松生产拒绝条件。本次只在一次性 Python 测试子进程中关闭 0/1/2 之外的继承 FD，再执行固定 Rust 自身回归；夹具主动创建额外可继承 FD 以覆盖干净 runner 的场景；核验基线、CLOEXEC 正例、清除标志反例及恢复后通过。父测试进程与生产 supervisor 的描述符均不修改。不新增执行权限，不关闭完整 S4-B；Sprite Linux stable 1.100.1 的 cargo fmt --all -- --check、cargo check --workspace --all-targets --locked --offline、cargo clippy --workspace --all-targets --locked --offline -- -D warnings 与 git diff --check 均通过。按 Sprite 验收分工不重复执行 Workspace/特权测试；待精确候选 PR/main Linux CI 复验。


## 2026-12-13：自身 FD 主线验收与独立管道准备候选

[PR #67](https://github.com/bruceblink/personal-agent-platform/pull/67) 已合并；确切受测主线 `b0e97b56334c6417f41522826dec4d0109375e32` 的 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49089322331) 与 [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49089322444) 共七作业成功，Linux 原自身 FD 回归和 181 项 Runtime 测试全部通过。[真实特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49089322331/job/151001997007) 记录 `PAP_SUPERVISOR_FD_PREFLIGHT=PASS inheritable_non_stdio=0`、七挂载及既有合成隔离标记。关闭受限自身 FD 预检，不证明冻结发行包实际启动。

新子切片 `PreparedStdio` 仅在经验证的 SupervisorScope 内准备三条匿名管道，使用原子 CLOEXEC 创建、六端点归属、父端独立 pipefs 身份、子端与对应父端配对、方向及非 0/1/2 FD 核验；构造和复核前后保持原自身 FD 预检。所有端点由 OwnedFd 持有，失败和 drop 释放；尚无生产 spawn 或端点移交接口。负向测试在独立测试进程内交换配对、改变 CLOEXEC 后恢复，避免污染并行父测试；固定合成 Python 子进程回归验证对应 0/1/2 身份、实际输入/输出/错误流及输入 EOF 后直接子进程回收。隔离测试启动器还要求恰好一项真实测试通过，禁止零测试成功冒充验收。

现有 main-only 冻结安装探针新增三管道准备、复核、drop 和原 FD 预检再检查；预期标记 `PAP_PREPARED_STDIO=PASS pipes=3 endpoints=6 cloexec=true identities_bound=true dropped=true`。该标记尚未运行，不启动发行包程序；普通合成测试也不证明冻结根内实际 post-exec 身份、降权、FD 连续隔离或完整进程树回收。

Sprite Linux stable 1.100.1 执行 cargo fmt --all -- --check、cargo check --workspace --all-targets --locked --offline、cargo clippy --workspace --all-targets --locked --offline -- -D warnings 及 git diff --cached --check。按 Sprite 分工不重复运行 Workspace/特权测试；待本候选的实际 PR 和 main CI。Windows/MSVC 未在本次 Sprite 本地执行。回滚仅撤销准备管道模块增量、测试、探针调用和相关记录，不改变既有隔离门禁。


## 2026-12-13：独立管道准备主线验收与端点移交候选

[PR #68](https://github.com/bruceblink/personal-agent-platform/pull/68) 已合并，确切受测 main `6736fc4cd74bcb1d6c87076d0b36b4fd9239f7ad` 的 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49092323387) 和 [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49092323418) 七项作业全部成功。PR Linux Runtime 183 项回归通过；[主线特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49092323387/job/151011427564) 实际出现 `PAP_PREPARED_STDIO=PASS pipes=3 endpoints=6 cloexec=true identities_bound=true dropped=true` 和既有 FD、七挂载、固定入口与合成执行标记。只关闭管道准备子切片。

新候选经 `PreparedStdio::into_handoff` 消耗端点，保留不透明 PreparedParentStdio 和按 stdin/stdout/stderr 顺序移交的子流。可信 Launcher 仍须独立建立稳定预检点；本 API 不提供命令或 spawn 权限。OwnedDirectChild 的一次性绑定拒绝普通 Child 管道混用，核验父端保存身份、转换后的 transport、实际存活 child 的 0/1/2 身份与前后固定 profile，失败不释放 child 所有权、不允许再次绑定。固定普通 Python 夹具先发送有界 readiness 标记，验证正确绑定、实际传输、重复拒绝、错 child 配对拒绝及直接回收；测试辅助绕过固定 profile 只在 cfg(test) 中存在。无生产 readiness、实际固定包启动、连续隔离或整树回收证明。

冻结安装探针保留既有 PASS 并增加预期 `PAP_PREPARED_STDIO_HANDOFF=PASS parent_and_child_halves_consumed=true dropped=true`，不执行包内程序。Sprite Linux stable 1.100.1 仅执行 Rustfmt、Workspace Check、严格 Clippy 和 diff check；新实际测试和主线特权探针待 CI。回滚限于本次端点移交、绑定、测试与记录。
