# Phase 1-S4-B — Linux namespace 身份与监督器直接子进程归属

日期：2026-12-11。状态：PR #37 已合并，真实 namespace 身份与监督器子进程归属子切片正式验收关闭。基线为已验收功能 main d546840f5b1d2c503775f51e1aee3053bddf1f42（PR #35），纯文档收口 PR #36 已合并为 2ff51ec99ee387d4233833ad68b5f85d8a8f9e50，源码基线不变。完整 S4-B 未关闭。

## 合同

- Linux-only NamespaceSnapshot 观察固定 PID、mount、network、IPC、UTS 五种实际内核 namespace 对象的 device/inode。固定打开 /proc，校验 procfs magic 与内核 self 链接对应当前 getpid；使用 openat2 BENEATH/NO_XDEV/NO_SYMLINKS/NO_MAGICLINKS 逐项打开实际进程目录及 ns 目录。仅在固定 kernel ns 链接有意跟随 magic link；校验 nsfs magic、regular type、实际 inode 与固定 kind 的内核链接值。额外核验 pid_for_children 与当前 pid namespace 一致。无外部调用者路径或公开任意 PID 输入。
- 固定 pap-ns-v1 交接记录，最长256字节、精确五对 device:inode、规范十进制、拒绝零 inode、溢出/截断/多余/异常字段。只接受可信 host 在实际转换前的短期记录；序列化不认证来源，不能接收模型输入、任意文件或伪造记录作为授权。可信 host 必须保持基线 namespace 存活并控制 procfs 与 mount 变更。
- SupervisorScope::verify_current 要求真实 getpid=1、父 PID 在当前 namespace 不可见、实际 procfs 视图一致，且五种 namespace 分别不同于可信外部 baseline。recheck 重读全部实际身份、拒绝变化。不是 filesystem 根隔离、无继承 FD、网络无出口、降权、cgroup/资源限额或进程树清空证明；不改变 namespace、不启动进程、不构造执行或回收 token。
- OwnedDirectChild::verify_namespace_membership 仅在实际 retained pidfd、Running、未开始停止的独占 Child 上执行。内部读取对应实际进程的固定 procfs namespace，前后复核 supervisor，后续 waitid 检查子进程仍 Running。拒绝外部 scope、pending child PID namespace、已退出或丢失所有权。失败保留 Child owner 供可信外层处理。继承已验收的无竞争 wait/无 SIGCHLD 自动回收前提，数字 PID 不对外开放，不能代替持续监控或阻止被观察子进程稍后改变 namespace。既有底层 transport API 仍可独立使用，未来产品 launcher 必须强制先做 scope/权限/资源前置。
- 新增开发者例程 verify_namespace_scope 及 scripts/namespace_scope_probe.sh：仅在已审查主线 disposable Linux runner，以实际外部 Rust capture 记录、独立 mount/net/pid/ipc/uts namespace、private propagation 和新 procfs 启动 Rust probe 为 PID1。30秒+5秒固定外层时限，无宿主回退。probe 仅固定合成 cat 与固定 unshare mount + cat 两个直接子进程，不启动发行包、网络服务、外部模型、真实账户或任意命令。前者核验真实同 scope、一次性 stdio、正常退出与已回收拒绝，后者通过固定 echo 确认实际进入不同 mount namespace 后明确拒绝，二者实际直接回收；真实 shared baseline 拒绝、外部 namespace 前后不变均必须通过。
- 扩展既有 main-only pinned-package-mount 作业，非特权阶段构建两个 probe，保留原两种真实 mount 验收及原隔离协议作业，仅在其后新增实际 namespace scope 测试；PR 仅工程检查和脚本语法，不在未审查 PR 执行特权。该 probe 不 pivot_root 或隔离完整 host 文件树，不授予生产执行权限。下一步仍需可信 Launcher 与降权/根隔离/网络策略/资源证明/driver；S4-C/D 原完整回收及真实运行门禁保留。

## Sprite 实际验收

pap-phase0，Rust 1.100.1，工作目录 /workspace/personal-agent-platform-s4b-namespace。逐 Git blob 核对已验收功能 main 70 个源码和构建文件；PR #36 文档收口不改变源码。第一次编译 readlinkat_raw 输出类型判断错误，改为实际返回字节数并按长度切片，最终 fmt/check/Clippy 全部通过。新增六项真实/合成专项回归：

1. 实际当前 kernel namespace 对象、canonical record roundtrip、自身 baseline 拒绝。
2. 五种身份逐一必须与 baseline 不同的确定性边界。
3. 非规范、截断、溢出与超长交接记录拒绝。
4. 当前普通进程不具备 PID-1 supervisor 身份。
5. 固定实际 cat 子进程的 kernel procfs namespace 身份读取与正常回收。
6. 监督器前置拒绝保留实际 child owner，可真实终止/回收，并拒绝已回收进程的新成员核验。

实际根 Workspace 206/206（原200+6），独立挂载 parser 3/3，独立 desktop 27/27，零失败零忽略。桌面实际 D1/D2/D3 原生窗口、WAL header/sidecar、X11 repeated launch、fixture bytes PASS。证据 /tmp/pap-namespace-native.nRYBoHe2，日志 /tmp/pap-namespace-root.log、/tmp/pap-namespace-desktop.log。实际 probe --capture 成功，普通同 namespace --verify 返回 NotSupervisorPid1、退出1；真实私有 user/mount/net/pid/ipc/uts 与新 procfs 前置 unshare 失败（mount /proc Operation not permitted，exit1），外部 mount namespace 身份不变。未运行新正向特权 namespace probe，不宣称 PAP_NAMESPACE_SCOPE=PASS；需合并后由独立可信 Linux CI 实际运行。日志 /tmp/pap-namespace-same-scope.log、/tmp/pap-namespace-preflight.log。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test -p pap-runtime --locked --offline harness::namespace -- --nocapture
cargo test --workspace --locked --offline
cargo test -p pap-runtime --example verify_staged_mount --locked --offline
cargo build -p pap-runtime --example verify_namespace_scope --locked --offline
bash -n scripts/namespace_scope_probe.sh
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
```

未增加依赖、根/桌面锁、Policy、Schema 或桌面产品源码。工作流仅扩展已有 reviewed-main-only 作业与 PR 语法检查；不降低历史门禁。

## 退出条件

精确候选普通源码审查、适用 Rust/Desktop PR CI、合并、主线原真实隔离协议与两只读 mount 场景、新 namespace scope 正向/负向实际探针及完整工程 CI 均通过后关闭本切片。实际隔离 Launcher、降权、完整文件根与网络/资源边界、真实协议 driver、S4-C 进程树与结果回收、S4-D 产品 Adapter 端到端仍待开发，D4 依赖 S5。不在宿主执行 Harness，不提前授予生产/真实账户权限。回滚仅撤销本观察模块、OwnedDirectChild 扩展、六项测试、固定 probe/script、现有工作流新增步骤及本记录。

## 2026-12-11 最终合并及主线验收

[PR #37](https://github.com/bruceblink/personal-agent-platform/pull/37) 真实 namespace 身份与监督器直接子进程归属子切片已验收关闭。main `4d5060186e76a746e9c3d9469fa30987133f259e`，[Rust CI 48725012495](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012495) Linux Workspace206+parser3、macOS/Windows各144、原隔离协议10项、两个真实 mount 和新 namespace probe；[Desktop CI 48725012468](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012468) 两平台各27，Linux 原生 D1/D2/D3/WAL/X11/fixture bytes 均通过。[真实 namespace job149780291051](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012495/job/149780291051) 已实际核验五类身份、PID1、同 scope、foreign mount 拒绝及直接回收。完整 S4-B 仍需可信隔离 Launcher、降权和资源限制、完整文件根/网络/独占 supervisor 与协议 driver；不以身份观察代替完整隔离。

精确 head `0bc0f23aeeb4bdc10638660c4e30e43ca52efc82`，普通源码复审6293380595为当前获授权研发会话，非独立第三方；自动 Code Review completed/no findings，无未解决线程；Security Review completed，摘要未列明确发现数量（既有非阻塞配置）。PR Rust/Desktop CI 48719374331/48719374419 全部适用作业通过，合并 tree `00ce3ac20b751cc23797efc7f2502a9a6e1544ce` 与受测候选一致，源分支已清理。主线五个 Rust 作业、两个 Desktop 作业全部实际成功，测试零失败零忽略；原固定隔离协议10/10，无真实账户；原两项 mount PASS、新探针实际日志：

```text
PAP_NAMESPACE_SCOPE=PASS kinds=5 pid1=true shared_rejected=true same_child_verified=true foreign_mount_rejected=true reaped_child_rejected=true direct_children_reaped=true
```

保留 Sprite 私有 procfs 挂载失败历史。本结果为真实 namespace 身份及固定合成子进程归属、直接回收，不证明整个文件根、凭据、网络策略或完整树回收，不授予真实 Harness 执行权限。下一切片固定凭据与 per-process 资源限额核验。PR #30 已合并旧源分支仍待清理。
