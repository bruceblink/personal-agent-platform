# Phase 1-S4-B — 固定清单有界安全暂存

日期：2026-12-10。状态：PR #31 已合并并通过主线验收，安全暂存子切片已关闭。基线为 D3 修复组合候选 `64c618b5019baadce5da41d0e4b4775997e23bf6`，包含已合并 PR #30（main `8f78a9564e237ff5ddc459cb5aa1be6c8f399fd7`）。待 D3 完成 PR/主线验收后同步并提交独立 S4-B PR，避免同时修改共享依赖与桌面锁。完整 S4-B 未关闭。

## 合同

- 只接受已验证且内核密封的 SealedArchive。复用 PR #30 固定官方归档身份、精确压缩长度、Linux NOEXEC_SEAL 与字节不可变证据。gzip 采用固定 flate2 =1.1.11，显式 rust_backend，默认 feature 关闭。固定归档不是任意 TAR 安装器。
- 编译期清单来源为精确 SHA-256 官方归档，52 个逻辑条目（8 个目录、44 个文件），累计文件内容 540530246 字节。实际包每个条目前有单一只记录 mtime 的 PAX 头。逐条校验 1536 字节原始前缀（PAX 头、完整填充 PAX 内容、USTAR 头）SHA-256，再依据固定清单路径、大小、内容 SHA-256 写入，不解释归档动态 path、mode、link、UID/GID、timestamp 或扩展属性；严格顺序、每文件 padding、9728 字节终结零填充、gzip CRC/length 与压缩 EOF，拒绝额外 gzip member/尾部数据、截断、重复及非固定布局。独立清单生成器仅读取精确固定归档，使用第二种 Python tarfile 逻辑解析及每文件摘要交叉核验，rustfmt 后输出与编译清单逐字节相同。
- 输入清单内部校验限制最多 128 条、每文件最大 512 MiB、总文件 payload 不超过 1 GiB、尾部 ≤16 KiB；实际运行只接受固定 52 条和固定压缩归档。64 KiB 内容缓冲，不将整个展开包载入用户态内存。禁止绝对路径、空组件、.、..、反斜杠等；父目录必须在清单之前出现，禁止重复或未列父目录。
- 可信 host 移交独占、已创建、空的 0700 本地目录 OwnedFd，保持可信 parent、稳定文件系统和独占 mutation；逐单组件 dirfd 相对 O_NOFOLLOW、独占 O_EXCL/CREATE 与 mkdirat。拒绝原有内容；所有文件初始 0600，写入并校验后 0400，目录 0700 最终 0500；不复制执行位/特殊权限，不执行任何包内程序。归档权限仅为固定清单的记录；后续 launcher 需在可信隔离安装阶段单独处理最小必需执行位。任何错误不返回 StagedPackage，host 必须丢弃整个部分暂存目录，不能复用。当前不执行递归自动清理或发布，不提供 crash-durability。
- 最终枚举每个目录的精确成员集合；验证每个文件 regular、单硬链接、准确大小、SHA-256、模式，拒绝额外/缺失/符号链接/内容变化。StagedPackage 持私有根 FD，仅返回统计和 recheck；无执行授权。权限 0400/0500 不能阻止可信 owner 重新 chmod，不是内核不可变挂载。host 在完整操作期间必须独占；不声称抵御同 UID 恶意并发修改、宿主或任意恶意设备文件系统。没有独立 I/O watchdog、总 RSS/磁盘配额或运行时资源隔离证明。

## 实际 Sprite 验收

Rust 1.100.1，pap-phase0，工作目录 `/workspace/personal-agent-platform-s4b-staging`。新增七项 Linux staging 专项测试，完整根 Workspace 179/179（172+7），独立桌面 27/27，零失败、零忽略。实际 fmt/check/Clippy -D warnings 通过。首次 rustfmt 因根 crate Rust 2021 不支持 let chain 而失败，已修复为 is_some_and；最终门禁全部通过。

覆盖固定清单计数与主/伴随摘要、成功暂存/完整复读、篡改原始前缀/文件/填充、非空根/不安全路径/重复/缺失父目录/特殊模式、展开/压缩尾部/截断、owner 篡改/额外文件/符号链接拒绝。真实官方归档通过密封与安全暂存，输出 PINNED_PACKAGE_STAGING=PASS entries=52 payload_bytes=540530246。独立 Python tarfile/sha256 完整逐项核验 INDEPENDENT_COMPLETE_TREE=PASS dirs=8 files=44 bytes=540530246 executable_files=0。未启动任何程序或访问真实账户。实际新建私有临时目录由 .pap-staged-release-dir 记录，未提交真实发行包与解压文件。

锁变更：根新增 flate2 1.1.11、adler2 2.0.1、crc32fast 1.5.6、miniz_oxide 0.9.1、simd-adler32 0.3.10；既有记录仅 pap-runtime 依赖列表改变，无旧依赖升级。桌面锁原来已有相应压缩依赖，仅增加 pap-runtime 对 flate2 的引用，无新记录。缓存源码声明许可均有 MIT/Apache-2.0/0BSD 等兼容选项，不等同于完整分发许可审计。无 SQLite Schema/Policy/CI 修改。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
cargo run -p pap-runtime --example stage_pinned_package --locked --offline -- /trusted/path/codex.tar.gz /trusted/private-parent/new-directory
```

最后一项需要不存在的新目录、可信本地父目录与足够资源；只用于开发预检，不运行包内文件。复现生成器：`python3 scripts/pinned_package_manifest.py /trusted/path/codex.tar.gz > /tmp/manifest.rs`，再 `rustfmt --edition 2021 /tmp/manifest.rs`，与 `crates/pap-runtime/src/harness/package/staging/manifest.rs` 比较。实测 MANIFEST_REPRODUCIBLE=PASS。日志 /tmp/pap-s4b-staging-full-test.log、/tmp/pap-s4b-staging-desktop-test.log、.pap-staged-real.log。

## 下一步

完成 D3 修复候选及 main 集成后，重核两套锁及全部适用 CI，再提交本切片。后续仍需实际可信不可变安装（只读 mount/namespace、权限与最小执行位）、固定 launcher、独占进程与资源限额、协议 driver；原 Sprite /proc 隔离挂载限制未解除，不回退宿主执行。S4-C/D 真实取消/回收/隔离验收保持原门禁。D4 依赖 S5。

## 2026-12-11 基线同步

PR #29 已合并为 `6ff799a793f4e552d0889cef95aa729ea7ba32c6`，主线 Rust CI 48677094588、Desktop CI 48677094498 成功；D3 与已合并的 PR #30 归档密封组合验收关闭。安全暂存候选与挂载身份检查及正向验收入口作为同一独立 PR 推进，保持两套锁协调。见 [实际 mount 验收入口](PHASE-1-S4-B-MOUNT-PROBE-ACCEPTANCE.md)。未宣称真实特权 mount 已通过。

## 2026-12-11 正式验收

S4-B [PR #31](https://github.com/bruceblink/personal-agent-platform/pull/31) 已合并并完成安全暂存、挂载身份检查及真实只读 tmpfs 子切片验收。main `b6d9bd9b793ec9c6cb95d8c96659e9bb210b7991` 的 [Rust CI 48681180287](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287) Linux Workspace 185 + parser 3、macOS/Windows 各144、既有固定隔离协议10项；[Desktop CI 48681180346](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180346) Linux/macOS 各27及 Linux D1/D2/D3、WAL/X11/文件字节不变均成功。[真实挂载 job 149632135003](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287/job/149632135003) 实际验证52条目、540530246字节、superblock ro 和内核 EROFS，未执行包内程序。完整 S4-B 仍需可信 installer 最小执行入口、实际隔离、独占进程、资源限额及协议 driver。 详细合并与实际正向挂载证据见 [挂载验收](PHASE-1-S4-B-MOUNT-PROBE-ACCEPTANCE.md)。前述未推送/等待状态为历史记录；本子切片关闭，不关闭完整 S4-B。
