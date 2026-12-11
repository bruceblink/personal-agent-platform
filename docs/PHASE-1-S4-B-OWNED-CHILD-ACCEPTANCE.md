# Phase 1-S4-B — Linux 独占直接子进程与 pidfd 回收合同

日期：2026-12-11。状态：PR #35 已合并，独占直接子进程与 pidfd 回收子切片正式验收关闭。基线 main `63a95bd0d1e5a306b5b05466ff400c649938ddb7`（PR #33 两套主线 CI 48708618849/48708618842 全部通过，PR #34 纯文档收口已合并为 4bc5e040e8eab2a3b2e598012800ad5b3c727b93；源码基线不变）。本模块不启动 Harness，不是可信 Launcher 或完整 S4-B/C 回收证明。

## 实现合同

- Linux-only OwnedDirectChild 消费可信 host 刚创建且独占的 std::process::Child，不接受外部任意 PID、命令、路径、Shell 或启动参数。host 保证无竞争 wait、SIGCHLD 自动回收及其他执行器，另行拥有完整独立 PID namespace。若已由 Child 确认退出，保留真实退出状态，不重新查询数字 PID。否则取得 CLOEXEC pidfd，通过 waitid(P_PIDFD, WEXITED|WNOHANG|WNOWAIT) 验证直接子进程关系且不消耗退出。失败返回原 Child 与明确错误，host 必须处置原子进程；无裸 PID kill 或宿主执行回退。
- 单次取得 Child 三个 piped stdio 并移交既有 StdioTransport，保留原有 framing、绝对时间和队列配额。停止开始/已回收/所有权丢失后拒绝新绑定；重复绑定拒绝。管道缺失或构造失败仍保留进程所有权，失败的已消费 pipe 不重新绑定。driver 必须管理已移交 transport 的生命周期与关闭。
- 明确区分 Running、StopRequested、ReapDeadlineExceeded、Reaped(Exited/Signaled)、OwnershipLost。使用 retained pidfd 的 waitid(WEXITED|WNOHANG) 实际消耗直接子进程退出证据；只缓存真实退出码/信号，不根据 EOF、interrupt ack、kill 请求或 ESRCH 推断回收。ECHILD 表示无法由当前 owner 取得退出证明，不记为成功。自然退出优先，不把正常退出改写成取消。
- request_stop 是强制关闭直接子进程的固定 SIGKILL 请求，非协议 interrupt 或用户任务取消成功。仅 retained pidfd 定向发送，不选择任意 signal、进程组或其他 PID。首次停止建立5秒单调回收期限，不因后续调用刷新；每次 poll 最多50ms并受剩余时间限制，随后非阻塞 waitid。超时保留句柄并允许之后观察真实迟到退出，绝不将超时当回收。该期限不是自动 watchdog；可信 driver 必须主动轮询并管理更外层资源。
- Drop 只对尚未回收且仍拥有的直接子进程尝试关闭未移交管道、固定 stop 和最多200ms best-effort poll/reap；不能返回失败，也不是完整清理保证。host 必须显式核验退出并独立监督整个 namespace/进程树；异常、超时、panic 和无法取得证据时必须保持未知结果，不提交业务取消/完成或 ResourcesReclaimed。
- 复用固定 rustix=1.1.6，Linux 启用 process feature；无新增依赖包、根/桌面锁变化，未修改工作流、Policy、SQLite Schema、桌面产品源码或现有挂载探针。非 Linux 不编译该模块。

## 实际 Sprite 验收

Rust 1.100.1，pap-phase0，工作目录 /workspace/personal-agent-platform-s4b-owned-child。逐 Git blob 核对 main 68 个源码/构建文件。实际 root fmt/check/Clippy/test 200/200（原191+9），挂载例程 parser 3/3，独立 desktop fmt/check/Clippy/test 27/27，零失败、零忽略。第一次编译测试使用 assert_eq 比较不实现 PartialEq 的 WaitIdStatus，改为 matches! 后全部成功。

九项新回归使用真实 Linux pidfd、真实匿名管道及固定本地合成 test-only 子进程（cat、true、sleep，或固定 shell 仅关闭输出并 exec sleep）。不启动任何 Harness、外部网络、真实账户或用户任意命令：

1. 固定 JSONL 管道往返、唯一 stdio 绑定、自然退出及真实 wait/reap、终态不重写。
2. 真实 pidfd SIGKILL、停止期限不刷新、二次 wait 返回 ECHILD 证明实际消耗直接子进程状态。
3. 已等待 Child 保留真实缓存退出且不再次打开数字 PID。
4. 缺失/拒绝 transport 不丢进程所有权；失败后显式终止。
5. 确定性期限边界过期保留句柄、迟到实际退出可恢复（不是5秒内核延迟测量）。
6. 模拟违反独占前提的竞争回收，明确 OwnershipLost 不计成功。
7. 正常合成子进程 Drop best-effort 终止；独立测试监督者确保最终实际回收。
8. 实际 stdout/stderr EOF 而进程仍 Running，EOF 不能代替退出或树回收。
9. 停止开始或已经回收后拒绝绑定 transport。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test -p pap-runtime --locked --offline harness::owned_child -- --nocapture
cargo test --workspace --locked --offline
cargo test -p pap-runtime --example verify_staged_mount --locked --offline
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
```

日志 /tmp/pap-owned-child-root.log、/tmp/pap-owned-child-desktop.log。实际重新构建桌面和 fixture，D1/D2/D3 原生窗口、WAL header/sidecar、X11 repeated launch、fixture bytes 全通过，证据 /tmp/pap-owned-child-native.jxcLG4iD；未证明真实 Harness 隔离/启动、进程资源限额、协议 driver、取消传播或完整 PID namespace 回收。原 Sprite 隔离挂载限制仍在。

## 退出条件与后续

精确 PR head 普通审查、适用 Rust/Desktop CI、合并与实际完整主线验收通过，才关闭此直接子进程子切片。下一步实现可信隔离 Launcher、独占 supervisor 与已验收的 PreparedPackageLayout 绑定、资源与协议 driver；S4-C 完成真实 interrupt/进程树与持久结果关联，S4-D 真实产品 Adapter 端到端。保留原所有实际验收门禁，不允许真实账户或宿主执行回退。回滚仅撤销本模块、9项测试、固定依赖 feature 和文档，不改变 S4-A/B 已验收基础合同。

## 2026-12-11 最终验收关闭

[PR #35](https://github.com/bruceblink/personal-agent-platform/pull/35) Linux 独占直接子进程与 pidfd 回收子切片已验收关闭。main `d546840f5b1d2c503775f51e1aee3053bddf1f42`，[Rust CI 48717430857](https://github.com/bruceblink/personal-agent-platform/actions/runs/48717430857) Linux Workspace200+parser3、macOS/Windows各144、原隔离协议10项和两个真实只读 mount 场景；[Desktop CI 48717430852](https://github.com/bruceblink/personal-agent-platform/actions/runs/48717430852) 两平台各27，Linux D1/D2/D3/WAL/X11/文件字节不变均通过。直接子进程退出并非完整进程树回收证据。完整 S4-B 仍需实际可信隔离 Launcher、namespace 身份、独占 supervisor、资源限额及协议 driver。

精确 head `0d9662468062393de9a3cbe6602a4a8fa0f372ec`，普通源码复审6292705149（获授权研发会话，非独立第三方）；自动 Code Review 已完成，无发现/未解决项。合并时独立 Security Review 尚运行，既有非阻塞配置不计为通过；随后显示完成，未报告明确安全发现数量。两套 PR CI 48710172830/48710172636 实际通过。合并 tree `cde94630ab997a13b37ca750dec7949e16933f99` 与受测候选相同，#35源分支已清理。主线 Rust 五作业、Desktop 两作业均成功，Linux 200+3、macOS/Windows各144、桌面各27项，实际日志零失败零忽略，旧隔离协议10/10，无真实账户，两个真实 mount 标记与原验收合同一致。Linux Desktop job149755307280 D1/D2/D3/WAL/X11/fixture bytes PASS；macOS job149755307750 27/27。直接子进程子切片关闭，不授予真实 Harness 启动权限，不宣称完整进程树回收。下一切片真实 namespace 身份核验及监督器归属。PR #30 已合并旧源分支仍待清理。
