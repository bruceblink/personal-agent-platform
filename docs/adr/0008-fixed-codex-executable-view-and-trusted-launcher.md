# ADR 0008 — 固定 Codex 入口的只读执行视图与可信 Launcher

日期：2026-12-12。状态：接受；固定三入口只读执行视图已验收关闭，可信 Launcher 启动及后续隔离合同待实施与实际验收。适用范围：Phase 1-S4-B trusted Linux launcher 的第一执行切片。

## 背景

固定 Codex 0.167.0 Linux 发行包已经完成归档摘要、manifest、ELF profile、固定安装位置、只读 superblock、noexec、执行前文件身份和三个入口描述符绑定验收。当前原始发行包安装必须继续保持 readonly/noexec。身份绑定本身不是执行授权，也不证明启动时仍使用相同 inode。

真实 App Server 还需要独占进程、固定 stdio、最小权限、隔离 namespace、真实时限和资源预算。不能通过将整个发行包或宿主 /usr 改成 exec 来简化启动。

## 决策

1. 原始固定安装 `/opt/codex-package` 保持 root-owned、readonly、nosuid、nodev、noexec；其 tmpfs superblock 保持只读。完整发行包内容与三个入口身份在创建执行视图前重新核验。
2. 在同一可信私有根内创建固定的第二目录视图，`/opt/pap-exec`（已验收固定位置）。该目录视图绑定同一发行包树，整体仍为 readonly、nosuid、nodev、noexec。
3. 仅为固定三个已核验入口建立文件级 bind mount：`bin/codex`、`bin/codex-exec-server`、`codex-resources/bwrap`。每个文件级 mount 必须保持同一设备与 inode、root:root、0555、单硬链接、固定大小和摘要；挂载点自身为只读、nosuid、nodev、exec。其他包文件、目录和根目录继续 noexec。不得为整个目录树清除 noexec。
4. 执行前由固定路径和已保留文件描述符再次核验 mount ID、设备、inode、owner、mode、size、摘要、ELF profile、父包 mount 和 superblock 状态。mountinfo 必须只包含声明的固定执行别名；额外 mount、符号链接、替换 inode、可写别名或意外 exec 路径一律拒绝。
5. Trusted Launcher 只提供固定 Codex 0.167.0 App Server 启动面。argv 固定为 `app-server --listen stdio://`；环境、工作目录、Home、stdio、UID/GID、capability、no_new_privs、RLIMIT、墙钟时间和输出预算由受信宿主明确构造。不得接受模型或外部调用者提供的任意可执行路径、命令、参数、环境变量、工作目录或原始 FD。
6. 先在一次性 Linux mount/net/PID/IPC/UTS namespace 中启动固定二进制，使用本地合成模型端点与合成数据。不得访问真实账户、API key、外部模型或办公数据。第一步仅验证固定二进制启动和 App Server 协议，不把它视为完整工具沙箱或生产 Adapter。
7. 进程由独占 supervisor 持有。App Server stdout、stderr、stdin 必须与固定 FIFO/pipe identity 绑定；所有输出同时排空并受总量和单帧预算约束。interrupt ack、turn 终态和直接子进程退出分别记录。只有 supervisor 回收私有 PID namespace 内全部后代并核验空 namespace 后，才可记录资源回收。
8. 任一 namespace、mount、摘要、身份、权限、预算、FD 或回收条件不能证明时，默认拒绝启动或保持 OutcomeUnknown。禁止在宿主机、共享 App Server 或其他未验收平台回退执行。

## 实施进度

2026-12-13 核对 [PR #59](https://github.com/bruceblink/personal-agent-platform/pull/59) 主线验收：固定三入口只读执行视图已关闭，详见 [专项验收](../PHASE-1-S4-B-FIXED-EXECUTABLE-VIEW-ACCEPTANCE.md)。后续启动、运行时身份、协议驱动与回收仍待验证。

## 不在本 ADR 内

- 不允许通用 Shell、远程命令、真实 Provider、真实用户账户、外部网络、自动审批或真实办公系统访问。
- 不证明 macOS/Windows 的执行隔离；各平台须独立设计和验收。
- 不将固定三个可执行文件视为全部功能已支持；若真实协议需要新增入口，必须先更新 manifest/profile/ADR 和专项负向验收。
- 不将文件级只读 exec mount 视为进程树回收、持续隔离、模型可信或业务成功证据。

## 验收要求

- 证明原始包 mount 和第二目录视图仍 noexec；只有三个固定文件级 mount exec。
- 正向验证三个入口的 mount ID、设备/inode、owner/mode/size/digest/ELF 与保留描述符一致。
- 负向验证其他包路径不能执行；错误 inode、相同字节不同 inode、额外 mount、symlink、可写 mount、缺少 ro/nosuid/nodev/noexec/exec 标志均拒绝。
- 使用固定 App Server argv 和合成本地协议端点实际启动；无真实账户、密钥或外部连接。启动前后核验 namespace、root/cwd、network、FD、credentials 和资源预算。
- 真实 stdout/stderr/stdin 并发与限额、单调 deadline、早到通知缓存、协议关联、审批拒绝、取消与竞争终态、EOF 关闭、完整进程树回收须分别给出实际证据。第一切片只关闭它实际覆盖的子合同。
- 保留主线 Rust/Desktop CI 和所有历史特权门禁。PR CI 不运行 main-only 特权探针；合并后必须核验主线实际特权日志。失败不改变原 noexec 边界。

## 回滚

移除新执行别名与 Launcher 子切片，不修改原固定包安装、manifest、只读/noexec 验收、数据库或持久化状态。若启动过程中发生身份或隔离不一致，停止并销毁一次性 namespace；不能继续运行或回退到宿主机执行。
