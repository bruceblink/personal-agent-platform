# Phase 1-S4-B — 固定合成程序最小执行验证

日期：2026-12-12。状态：实现候选，待最终普通源码复审、适用 PR CI、合并与真实主线验收。本切片基线为 PR #51 的已验收代码及纯文档 PR #52 收口后的 main 9142d7afd4dbfc2a0105fed99358c6410f7f6042（tree 47f76f107d98b6a968fcfec203b1323b6635f552）。本切片验证固定合成程序从启动到直接子进程回收，不关闭真实 Harness 最小执行入口、可信 Launcher 或完整 S4-B。

## 合同与范围

- 仅 Linux x86-64、reviewed-main 的一次性受控 CI。新增固定源文件 synthetic_entry_fixture.S，非特权编译生成无外部解释器/动态依赖的静态 ELF。固定程序拒绝额外 argv 和非空环境，关闭自身大于2的文件描述符，仅写入一条合成 readiness notification，等待 stdin EOF；读到任何输入字节或遇到错误则非零退出。不接受调用者代码、命令或任意目标路径，不访问网络、模型、真实账户或外部数据。
- 非特权 build_synthetic_entry_fixture.sh 创建新的独占输出目录，验证 ELF64/x86-64/EXEC、无 INTERP/DYNAMIC/NEEDED、无 W+X LOAD、非执行栈；真实执行固定正向和额外 argv/环境/输入负向，逐字节核对输出、stderr 与退出码，并记录构建摘要。该构建摘要是可信 CI 的本次产物身份，不是生产授权或跨环境固定二进制摘要。
- reviewed-main-only synthetic_entry_probe.sh 在实际不同的 mount/net/PID/IPC/UTS namespace 内构建独立有界 tmpfs root、固定 /work、现有合成只读 /usr 视图和新 procfs。确认实际私有网络身份后仅启用本次 lo；pivot_root 后卸载旧根。固定路径 /entry-fixture 是本次可信编译产物，root:root 0555，非一般用途可执行目录。合成 /usr 视图用于已验收的固定 prlimit/setpriv 测试工具及 probe 运行时，不是生产 root 布局；其 backing filesystem 不保证全局不可写。未改变原发行包 readonly/noexec mount。
- verify_synthetic_entry.rs 在私有 PID1 与 RootScope/SyntheticMountAllowlist/LoopbackScope 通过之后才检查固定入口和启动固定测试命令。固定 dirfd/openat2 限制路径、禁止 symlink/跨 mount，先用 O_PATH 检查普通文件，再读取不超过64KiB并比较 inode/device/length/mode/uid/gid/nlink 与可信 SHA-256；显式错误摘要拒绝；执行后再次核对入口。依赖独占可信父进程，不证明 hostile host 或实际 exec FD 与 /proc/PID/exe 身份绑定。
- 固定 prlimit/setpriv 凭据、能力、五项 per-process RLIMIT、空环境与 /work；OwnedDirectChild 独占接管，使用有界 StdioTransport 读取一条固定通知（128字节流预算、最多1帧、8秒总传输期限），实际核对子进程 stdio/profile、root/cwd、mount 与 loopback 范围；关闭 stdin，要求 stdout/stderr EOF、无额外通知/错误输出、pidfd 等待取得自然退出0。外层45秒+5秒限时及私有 PID namespace 回收负责失败边界。直接子进程成功退出仍不是任意进程树回收、真实业务成功或持续隔离证据。
- 新真实验收标记 PAP_SYNTHETIC_MINIMAL_ENTRY=PASS 与 PAP_SYNTHETIC_ENTRY_OUTER_UNCHANGED=PASS 仅在实际 reviewed-main 特权脚本中接受。保留全部历史门禁。非特权 Linux PR 增加真实固定程序执行与专项测试，不在 PR 中提升权限。无生产执行 API、真实 Harness、真实账户、远程 Shell 或新增依赖。

## 本地实际验收

Sprite pap-phase0，Rust 1.100.1。候选目录 /workspace/personal-agent-platform-s4b-minimal-exec。写入前逐一核对当前主线93个工程 blob；仅 .github/workflows/ci.yml 修改，新增 Rust acceptance example、三份 fixture/probe 源/脚本和本记录。两套 Cargo.lock、生产 Runtime/Policy/Schema/桌面源码不变。

- 根 Workspace fmt/check/Clippy (-D warnings)/test 均通过，254/254（无新增生产模块测试）；独立挂载 parser 3/3；新增 example 专项 2/2（可信摘要形态及固定 readiness frame）；两个 probe 例程构建成功，bash 语法检查通过。根日志 /tmp/pap-synthetic-entry-root.log。
- 非特权实际编译并执行固定 ELF 成功，输出逐字节匹配，额外 argv、环境、输入字节均拒绝，正常 EOF 退出0，无 stderr。实际证据目录 /tmp/pap-synthetic-entry-final.MqaGus6Y；SHA-256 1d4c0b8eafb2ae7138dd737cb9362d68d61cf5bdb32b6c9f397009b4536ca16b。本次链接器输出非生产固定包摘要。
- 直接在普通 Sprite 进程中运行新 Rust probe，实际返回退出1，supervisor rejected: NotSupervisorPid1，发生在固定入口读取及进程启动之前。日志 /tmp/pap-synthetic-entry-reject.log。

```text
PAP_SYNTHETIC_ENTRY_LOCAL=PASS fixed_output=true argv_rejected=true env_rejected=true input_rejected=true eof_exit=true
supervisor rejected: NotSupervisorPid1
non_private_exit=1
```

## 退出条件与限制

本地未执行需要真实 root/mount/pivot/procfs 权限的完整 PID1 合成执行脚本，不声明两个主线专用 marker 已通过；本轮未重跑本地 GUI 原生窗口（生产桌面/Runtime 库未变）。必须取得精确候选普通源码审查、适用 Rust/Desktop PR CI，合并后实际 main 全部历史门禁以及新真实合成执行/外部环境不变证据，才能关闭本子切片。后续需要独立的冻结可执行安装、实际进程 executable identity、可信 Launcher 与独占 Supervisor、aggregate 资源、持续网络/FD 与进程树回收、协议 driver 验收。保持 S4-C/D、S5/D4 的依赖顺序。
