# Phase 1-S4-B — 固定合成可执行安装冻结与运行时身份核验

日期：2026-12-12。状态：本地实现候选，待精确候选普通审查、PR CI、合并及主线实际隔离验收。基线为 PR #54 文档收口后 main d446e3be4185c53ac540e20b082684e57a60131c（tree bf439162ae49a59277d1c8e885821ead3762f84c）。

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
