# Phase 1-S4-B — 固定执行入口 ELF 格式核验

日期：2026-12-12。状态：实现候选，Sprite 本地验收通过，待普通复审、适用 PR CI、合并及真实主线验收。前置 PR #49 主线 341c423a128c1e8b539dc1bb470f0d54c6a8421d 两套 CI 及实际网络门禁已通过，纯文档 PR #50 收口为 main 4206d46d84b066d402efd230882e2ed42118be11（tree 8f7fa709f4b370d700016ff409c55c7efc88fc39）。本切片是受控最小执行入口的前置格式核验，不关闭整个执行入口或完整 S4-B。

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
