# Phase 1-S4-B — 固定执行入口 ELF 格式核验

日期及验收关闭日期：2026-12-12。状态：本 ELF 格式核验子切片已验收关闭。PR #51 head `ca2382f838f090f150618a4f03c786ae801943f9` 合并为 main `db8a16057b9dab5f3a3f6e05d5e62958d49abff8`；tree `61d43daa7d20b5b23fa084176770ce9fadb5f62b` 与候选一致。完整最小执行入口和 S4-B 尚未关闭。以下保留原候选及本地验收历史。

## 合同

- 固定三项入口：bin/codex、bin/codex-exec-server、codex-resources/bwrap；复用已验收编译期归档清单、相对 dirfd/openat2、挂载/文件身份、精确模式、长度、SHA-256，不接受调用者指定入口、预期摘要或 ELF 策略。已冻结只读安装仍为 noexec；未增加启动、挂载修改、执行句柄或授权接口。
- 只解析固定版本 x86_64-unknown-linux-musl 的 ELF64、小端、ET_DYN 静态 PIE 格式。64 字节 ELF header、9 个 56 字节 program header、400 字节 dynamic table；读长固定，文件偏移/虚拟地址范围使用受检加法，拒绝未知格式、越界、错误架构、错误段类型/权限、非规范 LOAD 对齐、非 file-backed RX 入口、W+X LOAD、可执行栈、PT_INTERP、外部动态依赖/未知动态 tag 及 NULL 后异常数据。dynamic segment 必须与实际 RW LOAD 文件及虚拟地址映射一致。该 profile 非通用 ELF 解析器/加载器，不证明运行期间无 dlopen、系统调用、外部依赖或完整隔离。
- StagedPackage 诊断路径在完整 staged tree 复核前后读取固定入口；保持原非执行权限模式。FrozenPackageMount 新方法在固定根/挂载/完整发行包前后复核间，通过 ReadOnlyPreparedLayout 对固定入口再次核验；保持已冻结 tmpfs 的 read-only/noexec/nosuid/nodev 和原根、身份、网络边界。
- 复用既有 reviewed-main-only verify_frozen_installation 例程。新实际 marker 为 PAP_FROZEN_EXECUTABLE_PROFILE=PASS entries=3 noexec=true；仍需原所有正负向冻结挂载及其他历史门禁成功，不能只凭 marker 关闭切片。

## 实际本地验收

Sprite pap-phase0，Rust 1.100.1，候选目录 /workspace/personal-agent-platform-s4b-entrypoint-profile。精确比较 PR #50 合并后的 91 个工程 blob；新候选仅 5 个现有工程文件修改、2 个新增源码/测试文件和本记录。根及独立桌面 Cargo.lock、依赖、工作流、Policy、Schema 不变。

通过 readelf -hW/-lW/-dW 和 SHA-256 独立核对本地实际固定发行包的三个入口；三个摘要分别为 cdcb45aaa01d0f14e298985e09465aebccd47f64ecd298aea44814af7b62bbda、43376b1af843ffc71726a35d53b6e2241cbe1e8c9e8ec758402460295eec2107、77360cb751ccedc5971391444ac86a8a33c15b04d6b4a6fe45f5d25496e62c4c。实际三个均为上述固定静态 PIE 形态，无 PT_INTERP 或 DT_NEEDED；动态段含 21 个 tag（含 DT_NULL）及零填充。

- 新 ELF 专项 5/5（包含在根 Workspace）：固定形态正向；架构/解释器拒绝；W+X/入口范围拒绝；可执行栈、动态依赖和终止后数据拒绝；溢出、越界、动态映射不符及截断拒绝。
- 根 fmt/check/Clippy (-D warnings)/test 全通过，254/254（249+5）；独立 mount parser 3/3；stage_pinned_package、verify_frozen_installation 例程构建通过。首次 Clippy 发现两处 chunks_exact_to_as_chunks，改为固定 as_chunks 后全量通过，未禁用 lint。
- 实际读取固定官方归档 /tmp/pap-pinned-package.43Hc4HH5/codex.tar.gz，重新密封、解压、验证 52 条目/540530246 字节，在新独立 staging 目录对三个真实 ELF 入口验证成功。未启动包内程序。实际耗时 104.556 秒；证据 /tmp/pap-entrypoint-profile-stage.P9pQHR6h/probe.log。
- 独立桌面 fmt/check/Clippy/test 全通过，27/27；本轮未重新启动本地原生窗口。日志 /tmp/pap-entrypoint-profile-root.log、/tmp/pap-entrypoint-profile-desktop.log。

```text
PAP_STAGED_EXECUTABLE_PROFILE=PASS entries=3
PINNED_PACKAGE_STAGING=PASS entries=52 payload_bytes=540530246
```

本地未运行需要私有 procfs、pivot_root 与真实只读挂载的完整特权入口探针，不宣称 PAP_FROZEN_EXECUTABLE_PROFILE=PASS。需新精确候选普通审查、适用 PR CI、合并后实际主线全部门禁；完整最小执行入口、可信 Launcher、独占 Supervisor、aggregate 资源限制、持续网络/FD 安全及协议 driver 仍待验收，不改变 S4-C/D、S5/D4 依赖。


## 2026-12-12 主线正式验收与收口

[PR #51](https://github.com/bruceblink/personal-agent-platform/pull/51) 固定执行入口 ELF 格式核验子切片已验收关闭。main `db8a16057b9dab5f3a3f6e05d5e62958d49abff8`，[Rust CI 48924871625](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871625) 五作业通过，Linux Workspace254+parser3、macOS/Windows各144、固定协议10项；[Desktop CI 48924871652](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871652) 两平台各27，Linux 原生 D1/D2/D3、WAL 和快照字节完整性通过。[真实特权 job150472792739](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871625/job/150472792739) 实际验证 `PAP_FROZEN_EXECUTABLE_PROFILE=PASS entries=3 noexec=true`，保留全部旧挂载、namespace、profile、FD、root/cwd、网络验收。该结果只证明固定 ELF 格式和冻结安装绑定，不证明实际执行、可信 Launcher 或完整隔离。

- 合并前 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/48918048692) 和 [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/48918048686) 全部适用作业通过；普通自动审查对精确 head 无发现，无未解决线程。非强制 Security Review 不作独立通过结论。PR main-only 作业 skipped 不计实际通过。
- 候选 94 个工程/验收 blob 与 Sprite 一致，合并树与候选一致；源分支已清理。[补充原生窗口验收](https://github.com/bruceblink/personal-agent-platform/pull/51#pullrequestreview-6309735821)、[合并回执](https://github.com/bruceblink/personal-agent-platform/pull/51#issuecomment-7643352877)。
- main 5/5 Rust 作业和 2/2 Desktop 作业实际通过；固定协议 job150472793023 十项 PASS。Linux Desktop job150472792922 原生 D1/D2/D3、WAL header/sidecar 拒绝与 fixture bytes unchanged PASS；macOS Desktop job150472792707 27/27。
- 主线特权 job150472792739 的实际标记：

```text
PAP_FROZEN_EXECUTABLE_PROFILE=PASS entries=3 noexec=true
PAP_FROZEN_PACKAGE_MOUNT=PASS entries=52 mounts=3 package_identity_bound=true noexec=true superblock_ro=true kernel_create_denied=EROFS replacement_rejected=true extra_root_entry_rejected=true root_budget_verified=true recovery_verified=true host_usr_absent=true
PAP_OWNED_LOOPBACK_SCOPE=PASS pid1=true private_namespace=true owned_child_profile=true stdio_verified=true direct_child_reaped=true
```

- 关闭本子切片，下一步是独立的受控最小执行验证；固定合成程序先行，不启动真实发行包，不改变原冻结 noexec 合同。仍需可信 Launcher、独占 supervisor、aggregate 资源、持续网络/FD 安全、协议 driver 与真实回收证据。
