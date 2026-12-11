# Phase 1-S4-B — 安装树挂载视图与身份校验

日期：2026-12-11。状态：PR #31 已合并并通过主线验收，挂载身份检查子切片已关闭。基于 D3 修复组合候选 `64c618b5019baadce5da41d0e4b4775997e23bf6` 与上一轮安全暂存候选，包含已合并 PR #30（main `8f78a9564e237ff5ddc459cb5aa1be6c8f399fd7`）。完整 S4-B 未关闭。

## 实现合同

- 固定清单解压仍从密封归档读取，全部文件最终 0400、目录 0500，不设置执行位，不复制归档权限。加强逐组件 dirfd 路径解析为 Linux openat2，要求 BENEATH、NO_XDEV、NO_SYMLINKS、NO_MAGICLINKS；缺少内核支持时拒绝，无普通 open 路径回退。保持 O_NOFOLLOW、O_EXCL/CREATE 与 CLOEXEC 等原边界。
- TreeIdentity 从实际打开的 FD 使用 statx(AT_EMPTY_PATH) 获取 mount ID、设备 major/minor、inode、UID/GID，核验返回字段有效，不以路径字符串或 chmod 结果替代挂载信息。所有解压创建项、父目录与最终复核条目必须与根处于同一 mount/device/UID/GID。根身份在成功返回和后续复核时保持不变。mount ID 仅用于当前受信 namespace 与持有的 FD，不是跨重启稳定标识。
- 对完整树重新读内容前，O_PATH 先观察实际对象类型与硬链接数，拒绝非 regular file 或多硬链接；随后实际读取 FD 必须与观察对象的设备、inode、模式、所有者、大小和链接数一致。仍要求可信 host 禁止并发替换；不声称能消除同 UID 恶意 host 的所有竞态。逐文件内容 SHA-256、模式、大小、目录精确成员、禁止额外文件与原有限额均保留。
- StagedPackage::into_readonly_view 消费原暂存句柄，接收可信 host 新打开的已挂载根 FD。先复核原树；新根必须具备内核确认的 MOUNT_ROOT 属性，fstatvfs 必须同时返回 RDONLY/NOSUID/NODEV/NOEXEC，并与原暂存根设备、inode、UID/GID 相同。复核新视图全部内容、成员、模式与同挂载身份，并在内容读取后重新核验根挂载属性。成功仅返回私有 FD 的 ReadOnlyPackageView 与复核接口；不返回可执行句柄、路径、权限或运行许可。原暂存 FD 在消费后释放。
- ReadOnlyPackageView 证明的是指定时刻、指定 FD 所见的只读非执行挂载视图。它不证明 backing filesystem 无其他可写别名，不自动创建/附加/重挂载 namespace，不等同于整个安装树不可变或 Launcher 已通过验收。可信 host 必须拥有 backing storage 与 namespace 的独占控制，后续必须提供真实隔离、无可写别名、最小必要执行位和进程资源/回收证据。当前不执行程序，不扩大 Policy 权限。

## 实际验收

Sprite pap-phase0，Linux 6.12.119-fly，Rust 1.100.1；独立目录 `/workspace/personal-agent-platform-s4b-mount-view`。在已完成的 staging 七项回归上新增六项：

1. 所有四种 mount flag 与 MOUNT_ROOT 属性分别必需。
2. 真实根和 proc mount 的 statx mount ID 不同，NO_XDEV 拒绝跨 mount 的目录打开，根身份复核成功。
3. inode、设备、UID/GID 和 mount ID 的分别绑定。
4. 仅 chmod 到 0400/0500 的实际普通暂存目录不能通过只读挂载要求。
5. 内容、模式均正确但存在外部硬链接别名的文件拒绝。
6. 真实 FIFO 替换普通文件，拒绝在内容 I/O 前发生。

实际根 Workspace 185/185（上一轮 179 + 6），独立桌面 27/27，零失败零忽略。根和桌面 fmt/check/Clippy -D warnings 均成功。真实固定官方归档完整暂存、逐内容复核再次通过（52 条目、540530246 payload bytes）。另用独立 Python tarfile/SHA-256 对照全部 8 目录、44 文件，模式、硬链接数、所有者和 device 一致；输出 INDEPENDENT_TREE_AND_OWNERSHIP=PASS。实际日志 /tmp/pap-s4b-mount-view-root.log、/tmp/pap-s4b-mount-view-desktop.log、.pap-mount-view-real.log。真实暂存位置记录于 .pap-real-tree-dir。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
cargo run -p pap-runtime --example stage_pinned_package --locked --offline -- /trusted/path/codex.tar.gz /trusted/private-parent/new-directory
```

新增挂载校验无额外依赖、无锁文件变化（保留前一 staging 切片固定 flate2 与既有锁变更），无 SQLite schema、Policy、工作流或桌面产品源码修改。实际 namespace 权限预检 `unshare --user --map-root-user --mount --pid --fork --mount-proc true` 仍失败（Operation not permitted）。没有创建或挂载真实隔离安装树，未取得正向 ReadOnlyPackageView 的真实特权 mount 证据，未启动 Harness。不得把 flag 单元测试或普通暂存验收宣称为特权隔离通过。

## 退出条件与后续

D3 PR #29 修复候选 Rust CI 48560331111 和 Linux Desktop CI 已成功，macOS Desktop job 149200630992 在取得运行证据前 cancelled；2026-12-11 已请求单作业重跑，job 149552975655 等待 Runner。自动普通审查认证失败，旧 P2 已实际处理并关闭，当前会话普通源码复审保留；不把自动审查失败当成成功。不提前合并 D3。PR #30 已合并，但独立主线 CI 记录与源分支清理尚未完成。保持单一 main 约束和原验收门禁。

待 D3 主线收口后核对合并树与本地 staging/mount-view 组合补丁、同步根/桌面锁并提交独立 PR。后续实现可信 installer 的实际独占 backing filesystem、隔离只读挂载与最小可执行入口；使用具备权限的独立 Linux CI 验收真实正向挂载和负向可写/跨挂载场景，再接可信 Launcher、独占进程、真实资源限额、协议 driver。不回退宿主执行、不提前关闭 S4-B/C/D 或进入 S5；D4 仍依赖 S5。

## 2026-12-11 合并后基线同步

PR #29 重跑 macOS job 149552975655 成功；最终合并 `6ff799a793f4e552d0889cef95aa729ea7ba32c6`，组合主线 Rust CI 48677094588、Desktop CI 48677094498 全通过。前述 D3 Runner 等待状态为历史记录。下一候选已按该 main 对齐，新增独立受信任 main-only 正向 mount 验收入口。见 [实际 mount 验收入口](PHASE-1-S4-B-MOUNT-PROBE-ACCEPTANCE.md)；实际特权验收仍待 CI，不提前关闭。

## 2026-12-11 正式验收

S4-B [PR #31](https://github.com/bruceblink/personal-agent-platform/pull/31) 已合并并完成安全暂存、挂载身份检查及真实只读 tmpfs 子切片验收。main `b6d9bd9b793ec9c6cb95d8c96659e9bb210b7991` 的 [Rust CI 48681180287](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287) Linux Workspace 185 + parser 3、macOS/Windows 各144、既有固定隔离协议10项；[Desktop CI 48681180346](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180346) Linux/macOS 各27及 Linux D1/D2/D3、WAL/X11/文件字节不变均成功。[真实挂载 job 149632135003](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287/job/149632135003) 实际验证52条目、540530246字节、superblock ro 和内核 EROFS，未执行包内程序。完整 S4-B 仍需可信 installer 最小执行入口、实际隔离、独占进程、资源限额及协议 driver。 详细实际日志与最终合并/主线关闭证据见 [挂载验收](PHASE-1-S4-B-MOUNT-PROBE-ACCEPTANCE.md)。前述候选、Runner 等待和 Sprite 无权限记录保留为历史；本子切片关闭，不关闭完整 S4-B。
