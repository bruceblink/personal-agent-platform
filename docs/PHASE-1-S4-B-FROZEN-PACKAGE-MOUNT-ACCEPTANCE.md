# Phase 1-S4-B — 固定安装位置与冻结发行包挂载绑定

日期：2026-12-11。状态：PR #47 已合并，固定冻结发行包安装位置与挂载绑定子切片正式验收关闭。功能基线为 PR #45 精确候选 tree 35fe4194999d223d31b13bd04a01ee83bdcf1349，已合并 main 9016d3c1dac07b7993887836688676b089be50f5；真实合成 mount allowlist 正向/负向验收及两套主线 CI 48799504846/48799504918 全部通过，macOS Desktop 重跑 job150043349660 实际27/27。纯文档 PR #46 已合并为 b87ede4a2e4fdb0dcd024dbabb8019de6a276264，已核对全部83个工程 blob 不变。本切片按该 main 同步提交；不关闭完整 S4-B。

## 合同

- Linux-only FrozenPackageMount 接受已验证 SupervisorScope、RootScope 和借用的 ReadOnlyPreparedLayout。只核验固定根中的 /opt/codex-package，不提供任意路径、任意 mount policy、执行句柄、进程启动或授权 token。复用已有 parser/identity 及完整固定52条目内容/模式复读。
- 固定挂载集合为 /、/opt/codex-package、/proc；禁止其他挂载、重复 mount/device/path、错误 parent、传播 optional fields 和不符 backing root。根与 proc 为 rw，发行包 mount 与 superblock 均必须 ro；三个挂载均 nosuid/nodev/noexec，根/发行包为 tmpfs，proc 为 procfs。不同于合成 /usr bind profile，不允许挂载宿主解释器。
- /opt 必须是与私有根同 mount/device 的 root:root 0755 普通目录，固定 openat2 BENEATH/NO_XDEV/NO_SYMLINKS/NO_MAGICLINKS；仅对子目录 codex-package 跨预期 mount 边界，并通过 O_PATH/statx MOUNT_ROOT、实际 fstatvfs/fs magic、procfs mountinfo（原64KiB限额）核验 mount ID/device/parent 及 flags。
- ReadOnlyPreparedLayout::verify_bound_root 为 harness 内部方法，要求实际打开的固定路径与原冻结布局 retained FD 的 TreeIdentity（mount/device/inode/UID/GID）完全一致，先拒绝错误对象再完整复读固定发行包全部字节和精确投影权限。复读后再打开实际固定位置并检查挂载表及 RootScope，避免只检查旧句柄。所有检查仍要求可信 host 独占 namespace/backing FS，不能证明 hostile host/外部 namespace、全线程、持续监控或进程树回收。
- 新 main-only disposable probe 由可信脚本在独立 mount/net/pid/ipc/uts namespace 与实际新 procfs 中创建128 MiB/256 inode 私有根、768 MiB/128 inode 独立 package tmpfs、固定 /work 与 /opt。Rust 先验证实际 PID1 scope 及外部根，密封同一官方归档、固定安全暂存/最小权限投影、整个 package superblock 只读 remount，持有冻结布局完成 pivot_root/detach old-root、进入 /work。核验固定三挂载及完整包、实际 EROFS；在固定路径叠加1 MiB/8 inode的空只读 noexec tmpfs作为错误替换负向，必须拒绝，卸载后复验原树。检查 /usr 不存在及外部 baseline/临时目录不变。独立180秒+5秒时限；复用原 main-only CI 作业及下载的固定归档；不启动任何包内程序、无宿主回退。
- 本切片明确只接受 noexec 安装布局，不能证明真正生产 Launcher 可执行、包内三个入口足以支持实际协议、网络访问控制、aggregate 资源或取消/完整树回收。后续独立实际最小执行入口、完整网络/资源边界、Launcher 和 driver 必须验收。保持 S4-C/D 与 S5/D4 依赖，不改变 Policy/Schema/权限。

- 私有根目录成员必须精确为 work、opt、proc，/opt 仅允许 codex-package；不枚举或限制受信 task fixture 的 /work 内容，包内成员由原冻结布局完整验证。使用已核验 O_PATH dirfd 相对 "." 打开可读目录，再比较实际 DirectoryIdentity 并有界枚举；拒绝缺失和任何额外成员（包括普通文件/目录和无独立挂载的 /usr）。根 tmpfs fstatvfs 必须匹配128 MiB、256 inode，乘法溢出或不符即拒绝。额外实际普通目录负向探针与原叠加替换挂载负向分别执行，删除测试目录/卸载测试挂载后再次复验；仍不执行包内程序。固定根预算是合成预执行配置，不代表进程 aggregate RSS 限额或真实 Harness 容量。

## 本地验收

Sprite pap-phase0，Rust 1.100.1，工作目录 /workspace/personal-agent-platform-s4b-frozen-package-mount；84个上一候选源/证据文件及83个实际合并 main 工程 blob 逐一核验。新增7项回归：固定 noexec/superblock ro；拒绝宿主 /usr 与错误固定路径/FS root；拒绝 alias/文件系统/parent 错误；真实普通 mountinfo 不可冒充；两个实际目录 FD 即使模式一致也不能替代原 backing inode。其中 backing inode 测试仅在单元测试内部构造合成 handle，未向生产暴露构造方法。另新增128 MiB/256 inode 的精确根预算、真实普通目录成员枚举与额外成员拒绝两项回归。

根 Workspace 236/236（229+7），旧 mount parser 3/3，独立 desktop27/27，零失败零忽略；fmt/check/Clippy -D warnings 和新探针编译、脚本 bash -n 均通过。普通非PID1执行新 probe 实际退出1，明确 scope rejected: NotSupervisorPid1，发生在 archive/target 路径打开之前。实际 D1/D2/D3 原生窗口、WAL header/sidecar、X11、fixture bytes 全通过，最终完整候选原生复验 /tmp/pap-frozen-package-native-final.zYHe2FDE；前一轮证据 /tmp/pap-frozen-package-native.9RkRfK9H 保留。日志 /tmp/pap-frozen-installation-root.log、/tmp/pap-frozen-installation-desktop.log、/tmp/pap-frozen-installation-non-pid1.log。两套锁逐字节不变；无新增依赖、Policy、Schema 或桌面产品源码修改。工作流仅新增受信 main-only 正向/负向实际探针与非特权构建/语法检查，原验收保留。

Sprite 既有私有 mount/procfs 权限限制未解除，完整真实冻结安装位置/pivot/叠加替换 probe 未运行，不宣称 PAP_FROZEN_PACKAGE_MOUNT=PASS。需待前置 PR #45 完成主线收口后提交并经普通审查、适用 PR CI、主线实际全部验收，不提前合并或关闭本切片。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo test -p pap-runtime --example verify_staged_mount --locked --offline
cargo build -p pap-runtime --example verify_frozen_installation --locked --offline
cargo build -p pap-runtime --example verify_namespace_scope --locked --offline
bash -n scripts/frozen_installation_probe.sh
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
```

## 2026-12-11 本轮追加验收与提交前限制

PR #45 主线 Rust CI 48799504846 五个作业均成功；原协议10/10，实际合成 mount job150033430007 的三挂载、额外挂载拒绝及恢复通过。Linux Desktop job150033428664 实际27/27且D1/D2/D3/WAL/X11/fixture bytes PASS；macOS Desktop 作业尚未取得结果时不关闭前置切片，也不触发新的竞争 CI。本地新增目录成员与预算核验首次 Clippy 报 needless_borrows_for_generic_args，已修复；专项运行发现直接对 O_PATH 使用 Dir::read_from 返回 I/O 错误，已改为固定 dirfd 相对 "." 重新打开只读目录并复核实际身份。最终12项 mount_allowlist 专项（既有6、新6）和根 Workspace236/236、独立 inode binding 测试、parser3/3、desktop27/27、实际原生窗口、fmt/check/Clippy 全部通过，锁文件不变。未取得实际特权 frozen installation 正向验收，不能报告新探针成功。后续须重新确认最新 main 与前置收口，再精确提交本候选及完整 CI。

## 2026-12-11 前置收口与候选同步

PR #45 全部主线验收已通过，macOS Desktop 重跑取得实际27/27，原取消记录保留。PR #46 仅四个 Markdown 文件变更，不触发新代码 CI；合并后 main b87ede4a2e4fdb0dcd024dbabb8019de6a276264，全部83个工程 blob 已与本地基线逐一核对。本候选含前述9文件改动，根236/236、parser3/3、desktop27/27、最终原生窗口及静态检查通过，实际特权 frozen probe 尚待主线，不宣称成功。

## 2026-12-11 最终验收关闭

[PR #47](https://github.com/bruceblink/personal-agent-platform/pull/47) 固定冻结发行包安装位置与挂载身份绑定子切片已验收关闭。main `966836a47665f9251f8e8d568660249112e29f95`，[Rust CI 48817763253](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763253) Linux Workspace236+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD/root scope、合成挂载白名单及新冻结安装树；[Desktop CI 48817763292](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763292) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实冻结安装树 job150097990813](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763253/job/150097990813) 实际核验固定52条目、三挂载、noexec、包 superblock ro、EROFS、错误替换挂载及额外根目录拒绝、根预算与恢复、无宿主 /usr。完整 S4-B 仍需最小执行入口、网络边界、可信 Launcher、独占 supervisor、aggregate 资源限制及协议 driver；冻结安装树未授权执行，不证明持续隔离或完整进程树回收。

精确 head `e2e6928e7d4c930997ea90a697bbb5a2f3111b09`，普通源码复审6300826339（获授权研发会话，非独立第三方），无未解决线程。合并时自动 Code Review 仍运行，Security Review completed 摘要未列明确发现数，不计自动审查成功（既有非阻塞配置）。适用 PR Rust CI48807339392 与 Desktop CI48807339442 实际成功；原 macOS Desktop job150061152434、150071750420 被取消、日志缺失，第三次 job150087475085 实际27/27且构建成功。合并 tree `13f5fde0be0dd95cbf201e18b324ac7c768951ef` 与受测候选完全一致，源分支已清理。主线 Rust 五作业、Desktop 两作业全通过；Linux Desktop job150097991043 实际27/27，native D1/D2/D3/WAL/X11/fixture bytes PASS；macOS Desktop job150097990641 实际27/27且 native build 成功。全部测试零失败零忽略，原10协议无真实账户。真实挂载日志：

```text
PAP_FROZEN_PACKAGE_MOUNT=PASS entries=52 mounts=3 package_identity_bound=true noexec=true superblock_ro=true kernel_create_denied=EROFS replacement_rejected=true extra_root_entry_rejected=true root_budget_verified=true recovery_verified=true host_usr_absent=true
```

保留 Sprite 私有 procfs/挂载限制与原本地失败历史。正式关闭本子切片，下一切片固定 loopback 网络拓扑及单播策略路由核验，不授予真实执行或账户权限。完整 S4-B/C/D 与 S5/D4 原依赖不变。PR #30 已合并旧源分支仍待清理。
