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
