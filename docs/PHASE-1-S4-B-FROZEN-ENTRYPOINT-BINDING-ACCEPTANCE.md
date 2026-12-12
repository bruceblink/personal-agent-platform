# Phase 1-S4-B — 固定发行包执行前入口身份绑定

日期：2026-12-12。状态：本子切片已验收关闭；不关闭完整 S4-B。基线为 PR #56 验收收口后的 main 68689f60b1c5e7e2cf153ef53af0bdc9f3021f36（tree 651b2625f4e241ece2eb09f0565a88484f6c489a）。

## 范围与合同

- 复用固定发行包、密封归档、完整 manifest、ReadOnlyPreparedLayout、FrozenPackageMount 和 ELF profile 合同。现有发行包仍为 root-owned readonly/noexec/nosuid/nodev tmpfs。旧的 staging ELF 检查不改变权限，不取消原检查。
- 从已核验的固定发行包根依次打开三个固定入口 bin/codex、bin/codex-exec-server、codex-resources/bwrap。在同一打开文件上核对 manifest 大小、SHA-256、固定 ELF profile、所有者/设备/inode/mount ID、权限及单硬链接。BoundEntrypoints 保留三个只读描述符及其身份，不仅保留摘要。
- FrozenEntrypointBinding 借用已核验的 FrozenPackageMount 和冻结 layout；以独立重新打开的固定安装根和固定文件路径与保留描述符进行身份比较。前后重核 namespace、root/cwd、mount allowlist、完整发行包内容、只读 superblock 和固定挂载。拒绝同字节不同 inode、替换后的固定名称、模式变化、额外根目录及堆叠替换挂载；恢复原挂载后重新验收。
- 所有观察仅限既有可信宿主与本次实际冻结安装。API 不返回原始 FD、任意路径、执行命令或授权，不改变 mount 标志，不启动任何包内程序。不是 exec FD 原子绑定、可信 Launcher、持续隔离或真实 Harness 运行证明。

## 本地实际验收

Sprite pap-phase0，Rust/Cargo 1.100.1。工作目录 /workspace/pap-s4b-close.3WBDKefJ/repo。实际执行：

- cargo fmt --all -- --check；cargo check --workspace --all-targets --locked --offline；cargo clippy --workspace --all-targets --locked --offline -- -D warnings；cargo test --workspace --locked --offline：均通过。Workspace 258/258（新增实际文件身份负向测试1项），零失败零忽略。
- cargo test -p pap-runtime --example verify_staged_mount --locked --offline：3/3；cargo test -p pap-runtime --example verify_synthetic_entry --locked --offline：2/2。两个隔离验收例程构建、脚本 bash -n 和 git diff --check 通过。
- 实际普通临时文件测试只使用合成字节，保留原始描述符后拒绝相同字节的另一 inode、重命名替换和模式变更。生产冻结入口仍必须满足真正专用 readonly/noexec mount 门禁。
- 使用缓存的固定官方归档 /tmp/pap-pinned-package.43Hc4HH5/codex.tar.gz，重新核对 SHA-256 3bbf75e83de6b58aed28f2cf6e33ad423ec31fd4700a1457b94be557ea5a7c6e。实际执行既有 scripts/frozen_installation_probe.sh，在隔离的 mount/net/PID/IPC/UTS namespace 内完成固定发行包安装冻结、身份绑定、负向及恢复，退出0。未运行包内程序。

实际原始输出：

```text
PAP_FROZEN_EXECUTABLE_PROFILE=PASS entries=3 noexec=true
PAP_FROZEN_ENTRYPOINT_BINDING=PASS entries=3 digest_elf_checked=true retained_fd_identity_bound=true fixed_path_recheck=true replacement_rejected=true extra_root_entry_rejected=true recovery_verified=true noexec=true
PAP_FROZEN_PACKAGE_MOUNT=PASS entries=52 mounts=3 package_identity_bound=true noexec=true superblock_ro=true kernel_create_denied=EROFS replacement_rejected=true extra_root_entry_rejected=true root_budget_verified=true recovery_verified=true host_usr_absent=true
PRIVILEGED_PROBE_EXIT=0
```

日志：/tmp/pap-s4b-entry-binding-check.log、/tmp/pap-s4b-entry-binding-clippy.log、/tmp/pap-s4b-entry-binding-test.log、/tmp/pap-s4b-entry-binding-privileged.log。两套 Cargo.lock、数据库、Policy、桌面及 CI 工作流未修改。macOS/Windows、桌面原生窗口及其他历史主线专用探针未在本轮本地复跑，不计为通过。

## 退出条件

精确候选普通源码审查、三平台 Rust CI、Linux/macOS Desktop CI 后才允许合并。合并后须实际核对主线新增 PAP_FROZEN_ENTRYPOINT_BINDING=PASS 及全部既有实际特权探针和桌面门禁，才关闭本执行前身份绑定子切片。若发现阻塞缺陷，独立修复或必要时回退本候选。后续需可信的实际执行入口与 Launcher、独占 supervisor、持续隔离、资源总量、完整进程树回收和协议 driver。完整 S4-B、真实 Harness 执行权限及 S5/D4 尚未关闭。

## 2026-12-12 PR 与主线最终验收

- [PR #57](https://github.com/bruceblink/personal-agent-platform/pull/57) 精确候选 head `b56eaf66ee01273d6683f150535ef057f3ef8e4e`、base `68689f60b1c5e7e2cf153ef53af0bdc9f3021f36`。完整八文件候选 tree `7e4999a803096b7d8007e2b8e41c09965fe6901e` 与实际 Sprite 受测树一致。普通代码复核 [6311968339](https://github.com/bruceblink/personal-agent-platform/pull/57#pullrequestreview-6311968339) 与自动代码审查均完成，自动代码审查明确无发现及无未解决发现；无 review threads。独立 Security Review 已完成，但未提供独立发现计数；按现行治理政策不作为独立强制门禁。
- 候选 [Rust CI 48953064033](https://github.com/bruceblink/personal-agent-platform/actions/runs/48953064033) 与 [Desktop CI 48953063969](https://github.com/bruceblink/personal-agent-platform/actions/runs/48953063969) 全部成功。Linux Workspace258+parser3+entry binding 负向测试、macOS/Windows各144、Desktop两平台各27、Linux原生D1/D2/D3/WAL/X11/fixture bytes通过；PR 专用特权作业按合同 skipped，不计为通过。
- Rebase 合并为 main `aef973325206e645d398836362c9bf16a43471f7`，源分支已清理。主线 [Rust CI 48961385234](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385234) 五作业成功，Linux Workspace258/258、mount parser3/3、合成入口2/2、macOS/Windows各144/144；固定协议 [job 150591162997](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385234/job/150591162997) 成功。
- [Desktop CI 48961385249](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385249) 两平台各27/27；Linux [job 150591163128](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385249/job/150591163128) 原生D1导航、D2交互、D3历史交互与 fixture bytes 不变均通过；macOS构建和测试成功，macOS原生窗口未实测。
- [主线特权 job 150591162926](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385234/job/150591162926) 原始日志包含：

```text
PAP_FROZEN_EXECUTABLE_PROFILE=PASS entries=3 noexec=true
PAP_FROZEN_ENTRYPOINT_BINDING=PASS entries=3 digest_elf_checked=true retained_fd_identity_bound=true fixed_path_recheck=true replacement_rejected=true extra_root_entry_rejected=true recovery_verified=true noexec=true
PAP_FROZEN_PACKAGE_MOUNT=PASS entries=52 mounts=3 package_identity_bound=true noexec=true superblock_ro=true kernel_create_denied=EROFS replacement_rejected=true extra_root_entry_rejected=true root_budget_verified=true recovery_verified=true host_usr_absent=true
PAP_SYNTHETIC_ROOT_FROZEN=PASS root_mount_ro=true superblock_ro=true kernel_write_denied=EROFS
PAP_SYNTHETIC_FROZEN_IDENTITY=PASS root_mount_ro=true superblock_ro=true kernel_write_denied=EROFS running_image_bound=true same_bytes_other_inode_rejected=true both_children_reaped=true reaped_child_rejected=true
PAP_SYNTHETIC_MINIMAL_ENTRY=PASS fixed_image=true wrong_digest_rejected=true readiness=true fixed_profile=true stdio_verified=true root_mounts_verified=true loopback_verified=true natural_direct_child_reaped=true image_unchanged=true
```

结论：只关闭固定发行包执行前入口身份绑定子切片。固定发行包原安装仍 readonly/noexec；本切片未运行任何 Codex 包内程序，不证明真实 App Server 启动、可信 Launcher、持续隔离或完整进程树回收。下一切片采用 ADR 0008 的固定三入口只读执行别名与受控 Launcher，先在独立 Linux namespace 中执行固定 Codex `--version`/App Server 本地合成协议，不接真实账户、API key 或外部模型。若门禁失败，保持 noexec 并停止，不回退已验收的包身份绑定。
