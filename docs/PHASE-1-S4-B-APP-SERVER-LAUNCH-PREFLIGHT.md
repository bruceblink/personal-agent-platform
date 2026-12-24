# Phase 1-S4-B — 固定 App Server 启动合同与运行中身份核验

日期：2026-12-24 更新。状态：固定启动合同/观察及 main-only 无账户 App Server 启动 smoke 已按受限范围验收；生产级 Launcher、持续隔离和完整进程树回收仍未验收。前置：[固定执行视图验收](PHASE-1-S4-B-FIXED-EXECUTABLE-VIEW-ACCEPTANCE.md)，ADR [0008](adr/0008-fixed-codex-executable-view-and-trusted-launcher.md)。

## 实现范围

- Linux 固定程序 /opt/pap-exec/bin/codex，参数 app-server --listen stdio://，工作目录 /work。拟定启动环境仅 HOME=/work、CODEX_HOME=/work/.codex、PATH=/opt/pap-exec/bin、LANG=C.UTF-8、TMPDIR=/work；这些固定值尚未经过真实 Codex 启动兼容性验收。不得继承宿主环境或模型账户。未来 Launcher 必须实际构造清洁环境及一次性工作目录。
- 从现有 OwnedDirectChild 保留的独占进程归属读取固定 procfs exe、cmdline、environ；不接受公共裸 PID、任意程序路径、命令、参数、原始 FD 或环境输入。procfs 记录读取上限 4096 字节，NUL 格式严格，环境无额外项或重复项；错误不含实际环境内容。
- 核验实际运行对象为已绑定的第一个固定执行别名：设备、inode、mount ID、UID/GID、0555、单硬链接、大小、只读执行挂载；原始 noexec mount 和其他别名不等价。身份及记录重复观察，前后保留 namespace、固定凭据/每进程限额、root/cwd、Loopback 及冻结挂载核验。失败保留所有权并返回错误。
- 新增四项回归：固定 argv、环境精确白名单、异常/超长记录、执行别名身份不一致。数据均为合成。

## 验收与边界

[PR #61](https://github.com/bruceblink/personal-agent-platform/pull/61) 的固定 App Server 启动合同与运行中身份核验子切片已合并并按受限范围验收；受测 main [b797d6766fd7c5c75b7ba47c07012c695252d91d](https://github.com/bruceblink/personal-agent-platform/commit/b797d6766fd7c5c75b7ba47c07012c695252d91d)，[Rust CI 49065261260](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260) 五作业和 [Desktop CI 49065261290](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261290) 两作业均成功；Linux 新增四项合成回归均通过，既有真实特权隔离探针保留。只关闭合同/观察子切片，不证明真实启动、原子执行绑定、持续隔离或完整回收。

Linux PR job [150850423402](https://github.com/bruceblink/personal-agent-platform/actions/runs/49042014290/job/150850423402) 与主线 job [150925963940](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260/job/150925963940) 均记录四项新增合成测试通过。主线 [真实特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260/job/150925964440) 实际出现 PAP_FROZEN_EXEC_VIEW、PAP_FROZEN_EXEC_VIEW_NEGATIVE、PAP_FROZEN_ENTRYPOINT_BINDING、PAP_STDIO_BOUNDARY、PAP_SYNTHETIC_MINIMAL_ENTRY 等 PASS marker；保留旧门禁，不将既有探针冒充真实 Codex 启动验证。

在 Sprite pap-phase0、Rust 1.100.1 执行 cargo fmt --all -- --check、cargo check --workspace --all-targets --locked --offline、cargo clippy --workspace --all-targets --locked --offline -- -D warnings 和 git diff --check。全部退出0。按现行分工，本地未运行 Workspace 测试、桌面或真实特权探针，交给现有 CI。

本切片不实现 spawn，不执行任何固定发行包程序，不提供启动授权。cmdline/environ 可以在进程运行时被改变，重复观察不证明原子执行绑定、清洁初始环境的强制执行、持续隔离、FD 安全或完整进程树回收。实际启动时必须先有可信降权与资源/继承 FD 构造路径，实际验证新固定配置、合成本地协议和关闭回收；不得以本次单元测试或既有探针代替。S4-B 不关闭，D4 仍依赖 S5。无依赖、锁文件、Schema、Policy、CI 配置或生产权限变化。

回滚：移除新增启动合同与运行中观察入口，恢复前置固定执行视图；不修改已验收发行包和隔离门禁。

## 2026-12-24：无账户固定 App Server 启动 smoke 验收

PAP main `61d0486ad0305d96279807e7724c56d7b8edb9bf` 的 [Rust CI #51544657306](https://github.com/bruceblink/personal-agent-platform/actions/runs/51544657306) 五项作业全部成功；特权 job [159301702533](https://github.com/bruceblink/personal-agent-platform/actions/runs/51544657306/job/159301702533) 使用已校验的固定 Codex v0.167.0 Linux 发行包，在原冻结只读视图、私有 namespace/root、固定权限和 stdio 前置中实际启动 App Server。

特权日志实际记录 `PAP_TRUSTED_APP_SERVER_STARTUP_NOTICE=PASS config_warning_count=1 remote_control_disabled_count=1 total=2`，以及 `PAP_TRUSTED_APP_SERVER_START=PASS fixed_image=true exact_argv=true explicit_env=true fixed_cwd=true profile_verified=true stdio_verified=true initialize_initialized=true account_free=true model_request=false tools=false eof=true streams_drained=true direct_child_reaped=true exit=0`。其中远程控制状态仅接受 `disabled` 且 `environmentId=null`；没有账号登录、模型请求或工具调用。保留的挂载、namespace、FD、执行视图和拒绝回收标记亦通过。

Sprite pap-phase0、Rust 1.100.1：`cargo fmt --all -- --check`、`cargo test --workspace --all-targets --locked --offline`、`cargo test -p pap-runtime --features trusted-app-server-probe --lib --locked --offline -- --test-threads=1`（191 项）、新增例程测试（2 项）、workspace check、workspace/feature 严格 Clippy 和 Linux musl 静态构建均通过；`readelf -l` 确认无 `INTERP`。本地源码与 Sprite 文件 SHA-256 一致。

仅关闭固定 Linux main-only acceptance probe 的无账户 App Server 启动 smoke 子切片。它不关闭完整 S4-B/J1-A，也不证明产品级 launcher 安装信任、持续网络/FD 隔离、aggregate 资源限额、完整进程树回收或生产任务执行。下一步继续补齐独占 supervisor、协议驱动生命周期/取消与终态竞争、资源预算及整树回收证据；任何前置失败仍须默认拒绝。

## 2026-12-24：App Server 退出后的网络拓扑时点复核

主线提交 `b729b4d1493eb924332d1ce899a90d488438a154` 的 [Rust CI #51546875385](https://github.com/bruceblink/personal-agent-platform/actions/runs/51546875385) 五项全部成功。特权 job [159317926917](https://github.com/bruceblink/personal-agent-platform/actions/runs/51546875385/job/159317926917) 使用固定 Codex v0.167.0 实际记录 `PAP_TRUSTED_APP_SERVER_STARTUP_NOTICE=PASS config_warning_count=1 remote_control_disabled_count=1 total=2`，以及 `PAP_TRUSTED_APP_SERVER_START=PASS fixed_image=true exact_argv=true explicit_env=true fixed_cwd=true profile_verified=true stdio_verified=true initialize_initialized=true account_free=true model_request=false tools=false eof=true streams_drained=true direct_child_reaped=true network_topology_after_exit=true exit=0`。macOS job 首次取消后，重跑 job [159317925326](https://github.com/bruceblink/personal-agent-platform/actions/runs/51546875385/job/159317925326) 成功，其余四项也成功。

新增检查只在 App Server EOF、双流排空且直接子进程自然退出后，基于原 LoopbackScope/namespace 证据复核一次网络拓扑。它是退出后的时点观察，不证明存活期间持续隔离、任意后代进程行为或完整进程树回收；完整 S4-B 仍开放。

## 2026-12-24：固定 helper 错误 gate 拒绝与回收

主线提交 `22688f2baa76d8a75c70f4604d3277d5e683e972` 在仅编译于 `trusted-app-server-probe` feature 的 acceptance 路径增加等长错误 gate 负向场景。父进程先核验 helper 固定 profile 和 stdio，再送入固定错误 gate；helper 在创建 Codex 工作目录或 exec Codex 前以 exit 7 拒绝。Rust CI #160 的 Linux/Windows/macOS 与协议 job 均成功，特权 job [159339771474](https://github.com/bruceblink/personal-agent-platform/actions/runs/51556154188/job/159339771474) 实际记录 gate 拒绝、stdout/stderr EOF、helper wait/reap、`codex_exec=false`，随后正确 gate 的无账户启动与网络时点复核也全部 PASS。该 job 最后因外层 360 秒总预算耗尽而 exit 124；main `6c6caf24dedd6b198c59d160b938da3fa27d573f` 将 shell 总预算有界调整为 420 秒（App Server 自身 TransportLimits 未变）。后续 [Rust CI #161](https://github.com/bruceblink/personal-agent-platform/actions/runs/51558039974) 五作业全部成功，特权 job [159346043484](https://github.com/bruceblink/personal-agent-platform/actions/runs/51558039974/job/159346043484) 实际记录 `PAP_TRUSTED_APP_SERVER_GATE_REJECT=PASS fixed_helper=true wrong_gate_rejected=true stdout_eof=true stderr_eof=true helper_wait_reaped=true codex_exec=false exit=7`，并保留正常 Codex v0.167.0 无账户启动 marker。Desktop CI [#51556154463](https://github.com/bruceblink/personal-agent-platform/actions/runs/51556154463) Linux/macOS 两项成功。

Sprite `pap-phase0`、Rust 1.100.1：fmt、workspace all-target check、默认 Clippy、feature Clippy、feature 库测试 192 项、例程测试 2 项及 `git diff --check` 全部通过。负向场景只验证固定 acceptance helper 的拒绝和回收；不增加生产 spawn API、不提供任意参数/路径/环境，不证明产品级 Launcher、持续隔离或任意进程树回收。完整 S4-B/J1-A 继续开放。

## 2026-12-24：App Server 退出后的 PID namespace census（特权 marker 已验收）

feature-only 固定启动 smoke 在 EOF、双流排空、直接 App Server child wait/reap 和原 LoopbackScope 退出后复核完成后，基于同一个 `SupervisorScope` 与经 `/proc/self` 校验的当前 procfs 做一次只读 PID namespace census。只有观察到 `PID 1` 时打印 `PAP_TRUSTED_APP_SERVER_POST_EXIT_PID_CENSUS=PASS only_pid1=true census_at_exit=true`；额外数字 PID、缺少 PID 1、重复/非规范/溢出 PID 名、procfs 读取错误或 census 前后作用域复核失败都必须 fail-closed。错误日志不输出其他 PID 值。

该 marker 描述直接 App Server 退出后某一次 procfs 列表观测；它不终止或 wait/reap 任意后代，不证明过去或后续没有后代，不代表持续网络/FD 隔离，也不是 `ResourcesReclaimed`。新增 helper 仅受 `trusted-app-server-probe` feature 控制，默认构建不包含；不增加生产 spawn/Launcher API、任意程序/参数、外部网络或账号权限。Sprite `pap-phase0` / Rust 1.100.1 已通过 feature library tests 196 项、冻结安装 example tests 2 项、fmt、workspace check、默认/feature 严格 Clippy、Linux musl 静态 build（`readelf -l` 无 `INTERP`）及 `git diff --check`。Rust CI #162 [run 51563868012](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012) 的 Ubuntu、Windows、protocol 与特权 jobs 成功；特权 job [159365474434](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159365474434) 的成功日志实际记录精确 marker `PAP_TRUSTED_APP_SERVER_POST_EXIT_PID_CENSUS=PASS only_pid1=true census_at_exit=true`，并保留错误 gate 拒绝（`codex_exec=false`、双流 EOF、helper wait/reap）及正常启动、EOF/stream drain、direct-child wait 和退出后网络复核 marker。Rust macOS job [159365474665](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159365474665) 截至 2026-12-24 10:29 UTC 仍 queued，所以 Rust CI 整体尚不记作全绿。Desktop CI #84 [run 51563868110](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868110) 的 Linux/macOS jobs 均成功。完整 S4-B、持续隔离和 `ResourcesReclaimed` 仍未验收。

2026-12-24 10:39 UTC 更新：首次 Rust/macOS job [159365474665](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159365474665) 最终取消。通过 GitHub Actions 仅重跑该 job 后，新 attempt job [159374208967](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159374208967) 仍 queued；其余四个 Rust CI jobs、特权 census marker 和 Desktop CI #84 两平台保持成功。等待该重跑实际结束后再更新全平台验收状态。

2026-12-24 10:51 UTC 更新：job [159374208967](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159374208967) 后续被取消；GitHub 返回空 steps 且无 job log，说明它未开始执行。只重跑该 macOS job 后，新 job [159383123691](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159383123691) 仍 queued。将其视为 hosted runner 未启动，不视为代码失败或通过；等实际开始后再更新验收状态。

2026-12-24 11:11 UTC 最终状态：单 job macOS 重跑 [159383123691](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159383123691) 已通过 Clippy 和 Test。Rust CI #162 [run 51563868012](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012) 五项全部成功；Ubuntu、Windows、protocol、特权 job 及精确 census marker 均保持通过。此前取消 job 均在执行前结束。Desktop CI #84 两平台也成功；本候选的自动 CI 验收已全绿。

## 后续生产 supervisor 的合同冻结门槛（开放）

生产 Linux supervisor 的代码切片开始前，需先由所有者冻结以下可验收合同；现有 ADR 与固定 acceptance probe 尚未确定其全部数值和失败边界：

1. **可信启动边界**：Worker/Launcher 安装身份、入口与版本来源；固定 UID/GID、私有 namespace、root/cwd 和完整 FD 清单的构造/复核顺序。
2. **生命周期状态机**：protocol event、interrupt acknowledgement、turn terminal、直接 child exit、stdout/stderr EOF、deadline 与 cancellation/completion race 的状态转换；无法证明停止或回收时必须保留 `OutcomeUnknown`，不得报告 `Cancelled`。
3. **预算与强制方式**：单调总 deadline、stdout/stderr 与单帧上限、aggregate CPU/memory/PID/FD 限额及实际 enforcing mechanism；不要把 per-process RLIMIT 或当前 probe 默认值当作 aggregate 合同。
4. **完整回收证明**：唯一实际 reaper 的权限与所有权，受控后代的终止/wait 顺序，双流关闭、PID namespace census/空集检查，以及何时可发布成功/取消结果。Custodian/Guardian 角色失联时如何失败关闭也需明确。

这些合同冻结后，才能把固定 helper smoke 拆成生产 supervisor 的最小受控启动切片；feature-only probe、PID namespace 时点 census 或单次直接 child wait 均不能替代完整后代回收证据。


## 2026-12-13：管道移交验收与固定命令准备候选

[PR #69](https://github.com/bruceblink/personal-agent-platform/pull/69) 已验收合并。确切受测 main `c1f8b8ddaf3c3fd46aa2b522f5caa8f066618114` 的 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49094056214) 五作业通过，Linux Runtime 184 项通过；[特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49094056214/job/151016854832) 实际记录 PAP_PREPARED_STDIO_HANDOFF、原管道准备、自身 FD、七挂载和合成执行 PASS。[Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49094056232) Linux、macOS 两作业均成功。现有代码及探针不启动固定发行包。

新增不透明 `PreparedAppServerCommand`，先 recheck 固定 FrozenExecutableView（含 RootScope 与 SupervisorScope），准备三条管道后单次移交子流，保留父端。私有构造器以 /opt/pap-exec/bin/codex、app-server --listen stdio://、/work 和既定五环境变量调用 env_clear 后构造 Command，不接受外部路径、参数、环境或工作目录。元数据核验拒绝其他 program、argv、cwd、额外/缺失/改变的环境项；父端再次核验身份、方向和 CLOEXEC；作用域及 FD 预检在准备/核验前后复查。Command 保持私有，无 spawn、访问器或调用者修改接口。配置检查不能证明 post-exec 实际环境、原子执行绑定、降权、资源限制、持续网络/FD 安全、就绪或完整资源回收。

新增固定元数据正负测试，现有 main-only 冻结安装探针追加预期 `PAP_FIXED_APP_SERVER_COMMAND=PASS fixed_path=true exact_argv=true explicit_env=true fixed_cwd=true prepared_stdio=true no_spawn=true`，实际新标记待 CI；原探针不移除。Sprite Linux stable 1.100.1 执行 Rustfmt、Workspace Check、严格 Clippy 和 git diff check，通过；按分工不重复运行 Workspace 或特权测试。未执行真实 Codex，未关闭 Launcher 或 S4-B。回滚仅撤销命令准备、父端复核提取、对应测试/探针和本记录。

## 2026-12-14：固定准备命令的原始作用域绑定候选

在最新 main `245526cb1ffdbb04d91e6df9358618085a528b8f` 的独立工作树恢复既有未提交候选，保留原工作树不变。`PreparedAppServerCommand` 在准备时借用并保留原 SupervisorScope、RootScope 与 FrozenExecutableView，`recheck()` 不再接收可替换的作用域参数；仍保持私有 Command、固定配置与无 spawn 边界。现有特权冻结安装探针在命令存活期间仅将原固定执行别名改为 noexec，要求原绑定重新核验拒绝，恢复后再次通过并关闭端点。新增预期标记 `PAP_PREPARED_COMMAND_SCOPE=PASS original_evidence_bound=true noexec_change_rejected=true recovery_verified=true no_spawn=true`；实际特权运行及标记待合并后主线 CI 验收，不能作为已经通过的证据。

Sprite Linux / Rust stable 1.100.1 执行 `cargo fmt --all -- --check`、`cargo check --workspace --all-targets --locked --offline`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 及 `git diff --check`，全部通过。按本仓库现行 Sprite 分工，本地未运行 Workspace 测试或特权探针。保留原始冻结包 noexec、固定权限、无真实账户、无实际启动与完整回收待验收边界；不新增依赖、锁文件或 CI 配置，不关闭 S4-B。

## 2026-12-14：原始作用域绑定主线验收

[PR #73](https://github.com/bruceblink/personal-agent-platform/pull/73) 已 Rebase 合并至 `fc9d1414f030adb4154957fbe7bc34244bbef83e`，受测树一致。主线 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49239369933) 五项、[Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49239370011) 两项均成功；[特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49239369933/job/151481878519) 已实际出现 `PAP_PREPARED_COMMAND_SCOPE=PASS original_evidence_bound=true noexec_change_rejected=true recovery_verified=true no_spawn=true` 与原固定准备命令标记。只关闭准备命令原始作用域绑定子切片；真实 Launcher、持续隔离和完整树回收仍未验收。
