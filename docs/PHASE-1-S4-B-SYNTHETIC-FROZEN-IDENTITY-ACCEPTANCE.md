# Phase 1-S4-B — 固定合成可执行安装冻结与运行时身份核验

日期：2026-12-12。状态：本子切片已验收关闭；不关闭完整 S4-B。基线为 PR #54 文档收口后 main d446e3be4185c53ac540e20b082684e57a60131c（tree bf439162ae49a59277d1c8e885821ead3762f84c）。

## 范围与合同

- 保留原三挂载合成可写根核验与固定发行包 readonly/noexec 合同。新增独立合成冻结根模式，要求 tmpfs 根挂载和 superblock 同时为 ro，仍有 nosuid/nodev 且不放宽 /usr、/proc、挂载身份及 private propagation 核验。此模式中的 /work 同样只读，仅适用于固定无文件写入的合成程序。
- 既有 reviewed-main 专用脚本在已隔离的 tmpfs 中安装原固定静态 ELF 和一个同字节、不同 inode 的固定负向副本；脱离旧根后冻结整个合成 tmpfs 根。实际非截断写打开与独占创建均须由内核拒绝为 EROFS。保留原 readiness、错误摘要、凭据、RLIMIT、stdio、root/cwd、loopback、自然退出及外部环境不变验收。
- OwnedDirectChild 新增固定合成 executable identity 时点观察。调用者必须保留已核对摘要的文件描述符和冻结挂载证据。固定路径通过 openat2 禁止 symlink、跨 mount 和 magic link；实际 /proc/PID/exe 仅通过经核验的 procfs 与已独占的活子进程读取 O_PATH 对象。比较设备、inode、mount ID、大小以及 root:root 0555、单硬链接、普通文件、tmpfs 与只读可执行标志。前后复核实际子进程、namespace、profile、root/cwd 与 mount 范围；不接受外部 PID 或任意路径，不增加 spawn 权限。
- 固定同字节副本在同一合成只读根中启动，必须明确返回 RunningMismatch，不能以摘要或路径相同的假设接受。两个固定子进程各自 EOF 自然退出并回收，回收后再次观察必须拒绝。该副本不接受用户输入，不是生产执行入口。生产发行包仍不执行。
- 本合同不证明实际 exec FD 原子绑定、持续隔离、恶意 host 下不可篡改、资源总量或进程树回收。/usr 是历史合成测试辅助视图，不是生产根策略。没有真实 Harness、真实模型、真实账户、任意命令或新增授权。

## 本地验收与环境限制

Sprite pap-phase0，Rust 1.100.1。工作目录 /workspace/pap-s4b-close.3WBDKefJ/repo。实际执行 fmt、check --workspace --all-targets --locked --offline、Clippy --workspace --all-targets --locked --offline -- -D warnings、test --workspace --locked --offline：全部成功，Workspace 257/257（新增冻结模式及身份比较共3项）、独立 mount parser 3/3、新例程2/2，零失败零忽略。两个例程构建、脚本 bash -n、git diff --check 通过。原固定 ELF 非特权构建、固定输出、argv/env/input 负向及 EOF exit 通过。两个 Cargo.lock 不变；没有新增依赖或数据库、Policy、桌面源码变更。

第一次本地实际隔离脚本退出127，缺少 pivot_root。经 Ubuntu 26.04.1 官方软件包核对，在 Sprite 安装 util-linux-extra 2.41.3-3ubuntu2.4 后复跑。实际 root mount 与 superblock ro 及 EROFS 成功；后续既有固定降权子进程 namespace/stdio 验证因缺少 CAP_SYS_PTRACE 失败。未放宽凭据、内核权限或隔离规则。相同环境的未修改基线 d446e3be4185c53ac540e20b082684e57a60131c 也在同一位置失败；CAP_SYS_PTRACE_EFFECTIVE=False、CAP_SYS_ADMIN_EFFECTIVE=True。不是新完整子切片通过证据。

实际候选最终日志：

```text
PAP_SYNTHETIC_ROOT_FROZEN=PASS root_mount_ro=true superblock_ro=true kernel_write_denied=EROFS
synthetic stdio and profile: Namespace(Io(PermissionDenied))
PRIVILEGED_PROBE_EXIT=1
```

日志：/tmp/pap-s4b-frozen-identity-check.log、/tmp/pap-s4b-frozen-identity-clippy.log、/tmp/pap-s4b-frozen-identity-test.log、/tmp/pap-s4b-frozen-identity-privileged.log、/tmp/pap-s4b-frozen-identity-privileged-retry.log、/tmp/pap-s4b-frozen-identity-final-privileged.log、/tmp/pap-s4b-frozen-identity-baseline-privileged.log。未在本地执行 macOS/Windows 或桌面 GUI 回归。

## 退出条件

精确候选必须完成普通源码审查、三平台 Rust CI、Linux/macOS Desktop CI；主线真实特权作业需实际出现 PAP_SYNTHETIC_ROOT_FROZEN=PASS、PAP_SYNTHETIC_FROZEN_IDENTITY=PASS（运行中身份绑定、同字节不同 inode 拒绝、两个直接子进程回收与回收后拒绝）以及原 PAP_SYNTHETIC_MINIMAL_ENTRY=PASS 和 PAP_SYNTHETIC_ENTRY_OUTER_UNCHANGED=PASS。不得用部分冻结 PASS 代替运行时身份验收。历史固定协议、挂载和桌面实际门禁保留。遇到实质缺陷通过独立修复或回退本候选，不回退已关闭子切片。完整 S4-B、真实 Harness Launcher/supervisor 与 S5/D4 均未关闭。

## 2026-12-12 最终 PR 与主线验收

- [PR #55](https://github.com/bruceblink/personal-agent-platform/pull/55) 精确 head `0720e2257bb5fb8420a95be4ede2e975c6b5b1a4`、base `d446e3be4185c53ac540e20b082684e57a60131c`。本地与远端七文件候选 tree `4cdb786edf3dd4c0d903ca4ae798c9d792ac8235` 一致。普通源码复核 [6311630642](https://github.com/bruceblink/personal-agent-platform/pull/55#pullrequestreview-6311630642) 和最终复审 [6311868861](https://github.com/bruceblink/personal-agent-platform/pull/55#pullrequestreview-6311868861) 已登记，未发现阻塞缺陷，未解决 review threads 为零；自动普通审查与独立 Security Review 仍 running，未计为通过。
- 精确候选 [Rust CI 48946446035](https://github.com/bruceblink/personal-agent-platform/actions/runs/48946446035) 与 [Desktop CI 48946446025](https://github.com/bruceblink/personal-agent-platform/actions/runs/48946446025) 实际成功。Linux 257+parser3+example2、macOS/Windows 各144、Desktop 两平台各27、Linux 原生 D1/D2/D3/WAL/X11/fixture bytes 通过；两个 main 专用特权作业 skipped，不计为通过。额外 Sprite 同 UID 固定程序与同字节副本的实际 O_PATH /proc/PID/exe 身份比较、自然退出与回收通过，不替代降权隔离验收。
- Rebase 合并为 main `cba36df1cf68298733a62b88699e48155af42d27`，实际 fetch tree 与受测候选一致、diff 为空，源分支已清理。主线 [Rust CI 48951062972](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062972) 五作业全部通过：Linux Workspace 257/257、挂载 parser 3/3、合成例程 2/2、macOS/Windows 各144/144，零失败零忽略。固定协议 [job 150558147400](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062972/job/150558147400) 原始日志十项 PASS。
- [Desktop CI 48951062993](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062993) 两平台各27/27，Linux [job 150558147213](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062993/job/150558147213) 原生 D1/D2/D3、WAL header/sidecar 拒绝、X11 重复启动、fixture bytes 不变均有实际 PASS；macOS 构建和测试成功，原生窗口未实测。
- [主线特权 job 150558147588](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062972/job/150558147588) 实际保留全部历史 mount、namespace、profile、FD、root/cwd、固定 ELF、冻结发行包及 loopback 证据，新增原始日志（UTC）如下。

```text
2026-12-12T08:16:51.1843665Z PAP_SYNTHETIC_ROOT_FROZEN=PASS root_mount_ro=true superblock_ro=true kernel_write_denied=EROFS
2026-12-12T08:16:51.2033110Z PAP_SYNTHETIC_FROZEN_IDENTITY=PASS root_mount_ro=true superblock_ro=true kernel_write_denied=EROFS running_image_bound=true same_bytes_other_inode_rejected=true both_children_reaped=true reaped_child_rejected=true
2026-12-12T08:16:51.2034713Z PAP_SYNTHETIC_MINIMAL_ENTRY=PASS fixed_image=true wrong_digest_rejected=true readiness=true fixed_profile=true stdio_verified=true root_mounts_verified=true loopback_verified=true natural_direct_child_reaped=true image_unchanged=true
2026-12-12T08:16:51.2123061Z PAP_SYNTHETIC_ENTRY_OUTER_UNCHANGED=PASS
```

仅关闭本固定合成子切片。Sprite 缺少 CAP_SYS_PTRACE 的失败记录保留。实际发行包仍为 readonly/noexec，未开启真实 Harness 执行权限。下一切片为真实 Harness 最小执行入口的固定发行包执行前身份绑定，之后可信 Launcher、独占 supervisor、持续网络/FD 隔离、aggregate 资源限制、完整进程树回收和协议 driver。若后续发现实质缺陷或证据不符，重开本子切片，提交独立修复或必要时回退 PR #55，不回退既有验收成果。纯文档收口遵循既定过滤规则，不把未触发代码 CI 当作通过。


## 2026-12-13：真实特权合成准备管道移交候选

[PR #70](https://github.com/bruceblink/personal-agent-platform/pull/70) 已合并，确切受测 main `63476278ee5fb0bbc5258f33aadd2407288d2bf0` 的 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49096374300) 与 [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49096374315) 七项全部通过，PR Linux Runtime 185 项测试通过。[主线特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49096374300/job/151024211431) 实际记录 PAP_FIXED_APP_SERVER_COMMAND、PAP_PREPARED_STDIO_HANDOFF、PAP_FROZEN_PACKAGE_MOUNT 和 PAP_SYNTHETIC_MINIMAL_ENTRY PASS。固定命令准备不等于实际 Codex 启动。

本候选新增 PreparedParentStdio::poll_stdout_ready：持有父端身份、前后核验监督作用域和 FD 边界，单次 poll 最多 50 ms，只观察 stdout 可读性，不返回数据或原始 FD；提前 stderr 活动、输出关闭或错误一律拒绝。整体就绪 deadline 由已有固定合成探针管理。负向普通测试验证未消费字节、提前错误流和关闭流拒绝。

现有 reviewed-main verify_synthetic_entry 探针改为准备三条匿名管道、单次移交 child 标准流，固定 prlimit/setpriv 合成包装启动仍保持原参数和清洁环境。在稳定就绪点以 retained owner 绑定实际固定凭据/资源 profile、三管道身份和已准备父端，随后解析合成就绪帧，执行原 root/mount/network/固定镜像身份检查、同字节不同 inode 反例、EOF/直接子进程回收及原始镜像不变验证。两个 fixture 均完成后追加预期 `PAP_SYNTHETIC_PREPARED_HANDOFF=PASS prebind_no_read=true actual_profile=true actual_pipes_bound=true both_children_reaped=true`；未删除原标记。未运行此新特权路径，不将编译当验收。

Sprite Linux stable 1.100.1：cargo fmt --all -- --check、cargo check --workspace --all-targets --locked --offline、cargo clippy --workspace --all-targets --locked --offline -- -D warnings 与 git diff --check 通过。按既定分工实际 Workspace/特权验收由适用 PR/main CI 执行。未执行固定发行包、未证明生产启动前约束、真实 Agent 权限或整树回收；回滚限本次 readiness 与合成 probe 组合、测试和记录。


## 2026-12-13：合成管道绑定主线验收与 native 固定子进程 profile 候选

[PR #71](https://github.com/bruceblink/personal-agent-platform/pull/71) 已合并，受测 main `f245a83c0285c71805650345cf4cee2355a17d33` 的 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49100573082) 五项及 [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/49100573084) 两项均成功；PR Linux Runtime 186 项通过。[真实特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49100573082/job/151037490620) 实际记录 PAP_SYNTHETIC_PREPARED_HANDOFF、PAP_SYNTHETIC_FROZEN_IDENTITY、PAP_SYNTHETIC_MINIMAL_ENTRY 和 PAP_SYNTHETIC_ENTRY_OUTER_UNCHANGED PASS。只关闭受限合成组合，不证明真实发行包启动。

本候选增加 `apply_fixed_synthetic_child_profile`：限已生成、可信、静止的单线程合成直接子进程，要求父进程为私有 PID namespace 中的 PID 1、实际五 namespace 与父一致且与可信外层基线各自不同，实际私有 readonly tmpfs 根及 /work 与父一致，调用进程为 root、无额外线程且无非标准可继承 FD；不以序列化记录作为授权。使用已有 Rustix 版本的 thread feature，在修改前逐项拒绝提高继承软硬限额，设置现有固定 CPU/文件/核心/FD/地址空间限额，设置 no_new_privs、清除 ambient/bounding capability、附加组，设置实际/有效/保存 UID/GID 65534 并清除其余 capability。随后以已有严格 procfs profile 解析器核验实际四 UID/GID 字段、五组 capability、附加组、no_new_privs 和五项精确资源限额。任何错误必须退出当前 disposable child（可能已部分降低权限），不是可恢复的事务。

原特权合成 probe 保留 prlimit/setpriv 正例和同字节错误 inode 反例；另由固定 /probe 的闭集 child 模式运行 native profile、复查合成镜像摘要后仅 exec 固定两个合成路径，父端保持 prepared handoff、实际 post-exec profile/pipe/挂载/网络/镜像身份和直接回收检查。新预期 `PAP_NATIVE_SYNTHETIC_PROFILE=PASS` 必须在真实 main-only 作业中出现才验收，不移除原证据。普通测试只验证当前 namespace 不能作为外层基线，拒绝上下文不调用权限变更。Sprite Rust 1.100.1 执行 cargo fmt --all -- --check、cargo check --workspace --all-targets --locked --offline、cargo clippy --workspace --all-targets --locked --offline -- -D warnings、git diff check，通过；按分工尚未执行本候选 Workspace/特权测试。

限制：可信外层记录、独占单线程 child、受控冻结根与父进程前后 recheck 是必要前提；不保证恶意并发线程、真实包内入口原子执行绑定、生产启动前持续网络/FD 限制、aggregate 预算或整树回收。不运行真实 Codex、不开放 Agent，不关闭 S4-B。回滚限本次合成 native profile、上下文检查、测试与记录。

### 权威计划同步交接

独立 PR #65 当前候选 6f295cb93d3106a29d7ec0e8413e6c842f1d82d8 同时修改 DEVELOPMENT_PLAN.md，本切片不交叉改写该文件。以下增量仅作为后续同步的验收证据，不是第二份实施队列；S4-B 原顺序和安全门禁不变。待 #65 收口后统一登记。

2026-12-13 增量：[PR #71](https://github.com/bruceblink/personal-agent-platform/pull/71) 已合并，确切 main `f245a83c0285c71805650345cf4cee2355a17d33` 的 [Rust CI 49100573082](https://github.com/bruceblink/personal-agent-platform/actions/runs/49100573082) 与 [Desktop CI 49100573084](https://github.com/bruceblink/personal-agent-platform/actions/runs/49100573084) 七项作业全部成功；PR Linux Runtime 186 项通过。[真实特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49100573082/job/151037490620) 实际出现 `PAP_SYNTHETIC_PREPARED_HANDOFF=PASS prebind_no_read=true actual_profile=true actual_pipes_bound=true both_children_reaped=true`，保留冻结身份、错误 inode、原镜像及外层不变检查。关闭合成 prepared handoff 组合子切片，不关闭真实 Launcher。

本轮候选：在已验收合成冻结根内，固定 /probe 的单线程直接子进程模式通过安全 Rustix API 实际构造固定 UID/GID、空附加组、空五类 capability、no_new_privs 与精确五类资源软硬限额（拒绝提高继承限额）；先验证 PID-1 父进程/私有 namespace、冻结根及 /work、单线程和可继承 FD。仅对固定合成镜像 exec，保留 prlimit/setpriv 独立对照与错误 inode 反例。新增 context 负向测试及预期 PAP_NATIVE_SYNTHETIC_PROFILE marker；本地 fmt/check/clippy 通过，真实 CI 待验收。此路径不运行发行包内 Codex，不是生产 Launcher；真实启动、持续隔离、整树与 aggregate 资源回收仍未完成。见[合成身份验收](PHASE-1-S4-B-SYNTHETIC-FROZEN-IDENTITY-ACCEPTANCE.md)。

## 2026-12-14：候选恢复与前置验收

在独立工作树以已验收 main `fc9d1414f030adb4154957fbe7bc34244bbef83e` 重新应用原生固定合成子进程 profile 候选，保留原工作树及其暂存区不变。PAP [PR #73](https://github.com/bruceblink/personal-agent-platform/pull/73) 的 [Rust CI 49239369933](https://github.com/bruceblink/personal-agent-platform/actions/runs/49239369933) 五项及 [Desktop CI 49239370011](https://github.com/bruceblink/personal-agent-platform/actions/runs/49239370011) 两项成功；特权作业 151481878519 实际出现 `PAP_PREPARED_COMMAND_SCOPE=PASS original_evidence_bound=true noexec_change_rejected=true recovery_verified=true no_spawn=true`。原计划同步所涉 #65 已合并，本候选同步 DEVELOPMENT_PLAN.md。

恢复候选经 Sprite Linux / Rust stable 1.100.1 的 fmt、Workspace all-targets Check、严格 Clippy、diff check 重新验证；修正恢复文档末尾空行，Cargo.lock 不变。按本仓库分工，实际 Workspace 测试及特权 probe 由适用 CI 执行。`PAP_NATIVE_SYNTHETIC_PROFILE=PASS` 仍是待实际验证的预期标记，不能据编译宣布成功。仅限固定合成程序、受控一次性子进程及既有隔离边界；不增加真实 Codex 或生产启动入口，不关闭完整 S4-B。

## 2026-12-14：原生 profile 主线验收与固定合成执行描述符候选

[PR #74](https://github.com/bruceblink/personal-agent-platform/pull/74) 已 Rebase 合并为 `5f984580048279ea9ec051623917e56982f6eafb`，合并树 `25925a2d095b6f4473c809a0265192133a508a30` 与受测树一致。主线 [Rust CI 49243675220](https://github.com/bruceblink/personal-agent-platform/actions/runs/49243675220)、[Desktop CI 49243675181](https://github.com/bruceblink/personal-agent-platform/actions/runs/49243675181) 和 [Release preflight 49243675213](https://github.com/bruceblink/personal-agent-platform/actions/runs/49243675213) 均成功；[特权作业 151496102980](https://github.com/bruceblink/personal-agent-platform/actions/runs/49243675220/job/151496102980) 已实际出现 `PAP_NATIVE_SYNTHETIC_PROFILE=PASS exact_credentials=true exact_limits=true caps_empty=true no_new_privs=true image_bound=true wrong_inode_rejected=true both_native_children_reaped=true legacy_control_passed=true`，关闭该受限原生 profile 子切片。Ramag [PR #80](https://github.com/bruceblink/ramag-platform/pull/80) 已合并，联合 J1-A/S4-B 阶段仍开放。

新候选仅修改 reviewed-main 合成执行例程：抽取固定镜像校验模块，两个闭集 fixture 分别核验实际被选择的 ELF 的 SHA-256、root:root 0555、单硬链接、设备/inode/大小和有界读取；原固定路径仍由 openat2 拒绝跨挂载、symlink 和 magic link。执行前保留已校验的只读 CLOEXEC 文件，核验 tmpfs、ro/nosuid/nodev、允许执行、内核 procfs 的 PID 视图，以及自身描述符 magic link 对应相同设备/inode/大小和 statx mount ID。仅在已验收单线程、固定降权、可信冻结根的合成 child 中，从自身持有的 FD 构造 /proc/self/fd 路径并保持文件所有权直到 exec；不再关闭已校验文件后按安装文件名重新查找。保留固定 argv0、清洁环境与 /work。预检拒绝以同字节不同 inode 的 FD 替换原身份，两个固定路径均增加错误摘要负例；native 同字节副本仍只作为父端 RunningMismatch 反例。保留旧 prlimit/setpriv 对照、父端实际运行镜像/stdio（仅三个匹配管道）/凭据/限额/namespace/mount/network 核验及直接 child 回收。

新增预期 `PAP_NATIVE_SYNTHETIC_EXEC_FD=PASS verified_descriptor_retained=true wrong_inode_descriptor_rejected=true procfs_mount_identity_checked=true post_exec_image_checked=true cloexec_stdio_checked=true legacy_control_passed=true`。必须在本候选合并后的真实特权作业中出现；不能以编译或 #74 历史标记替代。Sprite Linux Rust stable 1.100.1 的 fmt、Workspace Check、严格 Clippy、diff 检查通过；按分工未本地运行 Workspace 测试或特权 probe。无 Cargo.lock 或依赖变更，无 unsafe、生产 launch API、真实 Codex 执行。此方案依赖可信且不变的 procfs 挂载与独占描述符表，只证明受控静态 ELF 的候选描述符绑定路径，不等价于 execveat(AT_EMPTY_PATH)，不证明对恶意 host、动态解释器、真实发行包、持续隔离或完整进程树回收的安全性。保留完整 S4-B 退出条件。

## 2026-12-15：固定合成执行描述符主线验收与显式拒绝回收候选

[PR #75](https://github.com/bruceblink/personal-agent-platform/pull/75) 已 Rebase 合并至 `8aae45945ce4972b804481fa58770393b9c43c1c`，合并文件树 `f1f36ce2c5742e0d7285cf75d9b298a097f4541a` 与受测候选一致。[主线 Rust CI 49302251127](https://github.com/bruceblink/personal-agent-platform/actions/runs/49302251127) 五项全部通过；[特权作业 151697334619](https://github.com/bruceblink/personal-agent-platform/actions/runs/49302251127/job/151697334619) 实际出现 `PAP_NATIVE_SYNTHETIC_EXEC_FD=PASS verified_descriptor_retained=true wrong_inode_descriptor_rejected=true procfs_mount_identity_checked=true post_exec_image_checked=true cloexec_stdio_checked=true legacy_control_passed=true`、原 profile 及 outer unchanged 标记。Desktop CI 按既有 examples 路径排除规则未触发，不计为通过。关闭固定合成执行描述符子切片，不关闭完整 S4-B。

新候选仅限现有 reviewed-main 合成执行例程。将同字节错误 inode 的运行中拒绝与正常结束分开：旧 prlimit/setpriv 对照和原生描述符路径的两个错误 inode 夹具，在 `RunningMismatch` 被确认后保留 stdin 打开，通过原 OwnedDirectChild 的 pidfd 请求停止并实际消费 `Signaled(9)` 终态，随后关闭输入并有界排空输出。成功镜像仍以 stdin EOF 自然退出且必须实际回收。已接管直接子进程的预检失败及正常结束路径失败均显式尝试有界停止和回收；保留原始错误，若无法确认回收则同时报告清理失败，不将自然退出或所有权丢失解释为验收成功。未能取得 pidfd 所有权的失败仍由一次性 PID namespace 的外层监督者处理，不增加数字 PID 信号回退。

抽取 example 私有 `fixture_lifecycle` 模块，新增四个非特权回归，覆盖显式信号退出及输出排空、预检失败的原始错误保留、已自然退出的失败不变为成功、竞争等待者导致所有权丢失时拒绝确认清理。新增预期 `PAP_SYNTHETIC_REJECTION_REAP=PASS wrong_inode_rejected=true stdin_open_until_signal_exit=true rejected_direct_children_reaped=true output_drained=true natural_positive_exit=true`；须在合并后实际特权 probe 出现。Sprite Linux Rust stable 1.100.1 已执行 fmt、Workspace Check（含所有目标）、严格 Clippy 和 diff 检查，均通过。模块拆分后首次 Clippy 检出遗留未使用导入，已修复并复验；依照本仓库分工未本地运行 Workspace/特权测试。无依赖、锁文件、CI 或生产 API 变更。仅证明固定直接子进程的显式失败回收候选，不证明整棵进程树回收、持续隔离、真实 Harness 取消完成或生产 Launcher；完整 S4-B 保持开放。

## 2026-12-24：显式拒绝回收主线验收

[PR #76](https://github.com/bruceblink/personal-agent-platform/pull/76) 已 Rebase 合并至 `db8389bd4706b727a64fba157bc70a243f32a387`。主线 [Rust CI #49423742068](https://github.com/bruceblink/personal-agent-platform/actions/runs/49423742068) 五项全部成功；Linux 特权 job [152130569211](https://github.com/bruceblink/personal-agent-platform/actions/runs/49423742068/job/152130569211) 实际出现 `PAP_SYNTHETIC_REJECTION_REAP=PASS wrong_inode_rejected=true stdin_open_until_signal_exit=true rejected_direct_children_reaped=true output_drained=true natural_positive_exit=true`，既有执行描述符、profile、冻结身份和外层不变门禁通过。关闭固定合成直接子进程显式拒绝回收子切片。

本结果不证明完整进程树回收、生产 Launcher、持续隔离、真实 Harness 取消或业务终态。S4-B 仍开放；下一窄切片按主线计划验证可信 Linux Launcher 的无账户合成 App Server 实际启动。
