# Phase 1-S4-B — 固定子进程凭据与资源限额核验

日期：2026-12-11。状态：PR #39 已合并，固定子进程凭据与资源限额核验子切片正式验收关闭。功能基线 main 4d5060186e76a746e9c3d9469fa30987133f259e（PR #37 全部主线验收通过）；纯文档收口 PR #38 合并为 232716e6765e14440d95458d948549b34accc8fa，源码基线不变。本子切片不关闭完整 S4-B。

## 固定合同

- 仅 Linux；复用已验收的 SupervisorScope 与 OwnedDirectChild 的独占、实际 pidfd 与子进程归属验证。核验前后要求 live Running 且未启动停止，失败不释放进程 owner。没有公共任意 PID、路径、命令或预算输入。
- 复用真实 /proc 根与 procfs magic/self 检查、固定进程目录。openat2 BENEATH/NO_XDEV/NO_SYMLINKS/NO_MAGICLINKS 打开固定 status、limits，要求真实 procfs 普通文件；单记录至多64 KiB，UTF-8 严格解析，不输出原始状态或路径内容。身份字段和限额字段缺失、重复、格式异常、溢出均拒绝。
- 固定合成 launcher 候选要求 UID 和 GID 的 real/effective/saved/filesystem 四个字段均为65534，补充组为空，CapInh/CapPrm/CapEff/CapBnd/CapAmb 五个能力集均为零，NoNewPrivs=1。读取限额前后重新核对凭据，使用原 scope 前后复核；只观察真实进程 leader 的当前状态，不构成持续监控、全线程或 seccomp 证明。
- 五项固定 per-process soft/hard RLIMIT 均要求精确匹配：CPU 120秒、单文件64 MiB、core 0字节、打开文件256、虚拟地址空间2 GiB。无限、过大、过小或非规范字段均拒绝。该配置是固定合成验收候选，并非已经验证足以运行真实 Harness 的最终容量。CPU 时间不等于 wall clock；FSIZE 非磁盘总额、AS 非 RSS/aggregate 内存、NOFILE 非整个进程树 FD 数量。后续仍需 cgroup/aggregate 实际资源与进程树回收证据。
- 产品库不调用 setuid/setgid/prlimit，不启动程序，不授予执行权限。扩展已审查 main-only 的固定 namespace probe：保留原 same/foreign mount、shared baseline、reaped child 场景，再使用固定 prlimit 与 setpriv 建立三个数据-only cat fixture（root 凭据应拒绝；固定 UID/GID、空组、五能力集清空、NoNewPrivs 与五精确 RLIMIT 应通过；NOFILE 257 负向应明确拒绝）。先通过固定 JSONL echo 证明到达合成程序，再核对真实内核数据，全部实际直接回收。沿用原 private namespace 与外层30秒+5秒时限，不增加 CI 作业、特权入口或任意输入。原 mount、namespace、固定协议验收不删除。探针未建立完整隔离文件根或启动 Harness。
- 无新增依赖、根/桌面锁、工作流、Policy、SQLite Schema 或桌面产品源码变化。真实降权和所有限额只在合并后可信正向探针确认。

## Sprite 实际验收

pap-phase0，Rust 1.100.1，工作目录 /workspace/personal-agent-platform-s4b-child-profile。逐 Git blob 核对74个已验收工程文件。根 Workspace 213/213（原206+7），独立 mount parser 3/3，桌面27/27；零失败零忽略。实际 fmt/check/Clippy -D warnings 通过。新增七项测试：精确 profile、四 UID/GID 字段、各能力集/空组/NoNewPrivs 独立拒绝、缺失重复异常凭据、每个 soft/hard RLIMIT、异常限额字段、实际固定 prlimit 合成进程的五项内核限额观察（有界 JSONL echo、实际 pidfd 回收）。实际 D1/D2/D3 原生窗口、WAL header/sidecar、X11 repeated launch、fixture bytes 全通过，证据 /tmp/pap-child-profile-native.07vXIes2。日志 /tmp/pap-child-profile-root.log、/tmp/pap-child-profile-desktop.log。根及桌面 Cargo.lock 逐字节不变。正向降权 namespace probe 未在 Sprite 实际运行（既有私有 procfs mount 权限限制），不宣称 PAP_CHILD_PROFILE=PASS；该证据必须由已审查合并主线取得。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test -p pap-runtime --locked --offline harness::child_profile -- --nocapture
cargo test --workspace --locked --offline
cargo test -p pap-runtime --example verify_staged_mount --locked --offline
cargo build -p pap-runtime --example verify_namespace_scope --locked --offline
bash -n scripts/namespace_scope_probe.sh
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
```

## 退出条件

精确候选普通源码审查、全部适用 Rust/Desktop PR CI、合并、真实主线正向/负向凭据和限额探针、既有真实 namespace/mount/协议与完整工程 CI 均通过后关闭本子切片。仍需可信 Launcher 的完整根隔离、网络和继承 FD 边界、独占 supervisor、实际 aggregate 资源限制与协议 driver，及 S4-C 完整进程树/取消回收、S4-D 真实产品 Adapter 验收。D4 仍依赖 S5。无宿主执行回退或真实账户权限。

## 2026-12-11 最终验收关闭

[PR #39](https://github.com/bruceblink/personal-agent-platform/pull/39) 固定子进程凭据与 per-process 资源限额核验子切片已验收关闭。main `ab84ef1e01129f285a844894bef6030d5ce8afbe`，[Rust CI 48731414556](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414556) Linux Workspace213+parser3、macOS/Windows各144、原协议10项及两个真实 mount、namespace 与新 profile；[Desktop CI 48731414545](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414545) 两平台各27及 Linux native/WAL/X11/fixture bytes 均通过。[真实降权 job149801401420](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414556/job/149801401420) 实际验证固定 UID/GID、五零能力集、NoNewPrivs、五组 RLIMIT，root/错误 NOFILE 拒绝及直接回收。该配置非真实 Harness 容量或 aggregate 限额证明。完整 S4-B 仍需可信 Launcher、继承 FD/完整文件根/网络隔离、独占 supervisor、aggregate 资源限制和协议 driver。

精确 head `cd1fe87cbc10dc9ac97df637937290293c2defbf`，普通源码复审6293951460（获授权研发会话，非独立第三方），自动 Code Review completed/no findings，零未解决线程；Security Review completed，摘要未列明确发现数量（既有非阻塞配置）。两套 PR CI 48726646344/48726646322 实际通过。合并 tree `12887f7fe20b5f250905826bd8fc1f2cd5335497` 与受测候选一致，#39 源分支清理。主线 Rust 五作业、Desktop 两作业全成功，实际日志零失败零忽略，原隔离协议10/10无真实账户，两项 mount、namespace 与 Linux D1/D2/D3/WAL/X11/fixture bytes PASS。新正向/负向实际日志：

```text
PAP_CHILD_PROFILE=PASS uid=65534 gid=65534 capability_sets=0 no_new_privs=true limits=5 root_rejected=true wrong_nofile_rejected=true direct_children_reaped=true
```

保留 Sprite 私有 procfs 挂载限制历史。本子切片正式关闭，不证明完整根隔离、真实 Harness 容量、aggregate 或完整进程树回收。下一切片继承 stdio FD 边界核验。PR #30 旧已合并源分支仍待清理。
