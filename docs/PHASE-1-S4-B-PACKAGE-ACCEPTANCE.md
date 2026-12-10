# Phase 1-S4-B — 固定发行包与伴随程序摘要校验

日期：2026-12-10。状态：独立 S4-B 固定发行包校验子切片已合并并通过主线验收，不是完整 S4-B。基线 main `02d5a2333861a54c9cae92b04f2a0634dcdd7f58`（D2 修复 PR #27 已合并，main 复验待完成）。本次不改变桌面端、SQLite Schema、权限或 CI。

## 实现合同

- Linux 专用 `harness::package` 复用原 S4-A 固定版本、官方归档摘要和严格拒绝重复 JSON 键的解析器。固定 Codex 0.167.0、x86_64-unknown-linux-musl、layoutVersion=1；八项 package metadata 字段必须精确匹配，拒绝未知、重复或篡改字段。
- 独立归档校验：可信 host 提供已打开的本地稳定 regular file，自偏移零流式计算 SHA-256；归档硬上限 512 MiB。64 KiB 读块，不保留整个归档，不执行或自动解压。文件身份、大小、模式、mtime/ctime（含纳秒）在前后复核，拒绝读中变化或增长。
- 固定入口校验：可信 host 移交已打开的稳定 package directory OwnedFd，固定单组件 openat 和 NOFOLLOW、NONBLOCK、CLOEXEC、NOCTTY；拒绝非目录、符号链接、缺失文件、非 regular file、零长度、缺少执行位、超限或摘要不一致。codex 主程序 512 MiB 上限，exec-server 与 bwrap 各 128 MiB，metadata 16 KiB。仅检查固定三可执行文件与 metadata；不证明其余目录项、整个已解压文件树或后续路径重新打开的身份。
- 返回的 VerifiedArchiveDigest 与 VerifiedEntrypointDigests 是只读核验结果（字节数），不是可执行授权或隔离证据。可信 host 必须保证源目录、路径及文件描述符稳定、独占且位于可信本地文件系统；下一 launcher 必须绑定归档与完整安全解压、只读包安装及真实隔离，不允许宿主回退。文件元数据检查不是不可变证明；本切片无独立 I/O watchdog、不保证任意恶意设备文件系统读时限。
- Linux 专用固定 sha2 =0.10.9（MIT OR Apache-2.0）；新增 9 个锁定包，现有 31 个非 pap-runtime package 记录保持一致。核对缓存源码许可均有 MIT 或 Apache-2.0 选项（generic-array 为 MIT）。不升级现有依赖；未做完整发布许可审计。非 Linux 不编译该模块，例程明确返回不可用。

## 实际验收

Sprite pap-phase0，独立工作目录 `/workspace/personal-agent-platform-s4b-package`，Rust 1.100.1；逐 Git blob 核对 main 的 48 个工程源与构建文件。首次编译发现 serde derive 未启用，改为复用既有严格 JSON 解析器，不增加 derive feature；首次 Clippy 的 needless borrow 已修复。最终命令均通过：

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo build -p pap-runtime --example verify_pinned_package --locked --offline
```

Workspace 167/167，零失败、零忽略（原 157 + 新增 10）；覆盖标准 SHA-256 测试向量、精确大小、从零偏移计算、三独立摘要、真实生产 digest 拒绝合成 fixture、执行位和空文件、严格 metadata、超限/缺失、符号链接、FIFO/目录、读取前后元数据变化。

使用既有 CI 固定的 [官方发行归档](https://github.com/openai/codex/releases/download/rust-v0.167.0/codex-package-x86_64-unknown-linux-musl.tar.gz) 进行实际字节验收。仅在 Sprite 私有临时目录下载（curl 512 MiB 限额），先用已固定 SHA-256 做独立 sha256sum 核对，再使用 Python tarfile data filter 解压（52 个归档项，regular file 累计上限 1 GiB）；没有启动任何被检查程序、没有登录或使用真实账户。以开发者只读预检例程执行：

```sh
cargo run -p pap-runtime --example verify_pinned_package --locked --offline -- \
  <trusted-archive> <trusted-extracted-directory>
```

实测 PINNED_RELEASE_DIGESTS=PASS，归档 200178910 字节，codex 320575976 字节，exec-server 81940392 字节，bwrap 529776 字节。另在独立临时目录的 bwrap 副本翻转一个字节（保持文件长度/执行位），真实预检拒绝 DigestMismatch，退出码 1；恢复原始文件后预检再次通过。固定摘要与历史 [Phase 0 证据](evidence/phase-0-codex-protocol-20261203.json) 一致：

- Archive: `3bbf75e83de6b58aed28f2cf6e33ad423ec31fd4700a1457b94be557ea5a7c6e`
- codex: `cdcb45aaa01d0f14e298985e09465aebccd47f64ecd298aea44814af7b62bbda`
- codex-exec-server: `43376b1af843ffc71726a35d53b6e2241cbe1e8c9e8ec758402460295eec2107`
- bwrap: `77360cb751ccedc5971391444ac86a8a33c15b04d6b4a6fe45f5d25496e62c4c`

本地日志 `.pap-release-test.log`、`.pap-release-negative.log`、`.pap-release-restored.log`、`/tmp/pap-s4b-package-final-test.log`。未提交归档或二进制，仅提交代码、测试与文档。

## 剩余条件

需要精确 PR head 的普通审查及适用 CI、合并与主线验收。可信 launcher 必须把已验证归档绑定完整安全解压、完整包不可变、权限降级和实际 namespace 证据；还需独占进程所有权、协议 driver 和实际资源预算。Sprite 独立 /proc 挂载失败限制仍在；未启动任何 Harness。不能以本字节校验代替实际进程隔离、取消回收或生产能力。回滚仅撤销本切片固定校验、例程、专项测试及新增锁定记录，不影响 S4-A、现有 inbox/transport 或持久状态。

## 合并与主线验收（2026-12-10）

[PR #28](https://github.com/bruceblink/personal-agent-platform/pull/28) 精确 head `53b3eee005b5258506bca3d1b03689956805817c`，[普通源码复审](https://github.com/bruceblink/personal-agent-platform/pull/28#pullrequestreview-6276468346) 由获授权研发会话完成，非独立第三方；[PR CI 48507402995](https://github.com/bruceblink/personal-agent-platform/actions/runs/48507402995) Linux 167、macOS/Windows 各 144，合并为 `f807d96a04eddd54265d810ff58911ff6b90037f`，合并树 `ddbd7cc93a1caa8e912e9e0f35dd93ccdd05c0e6` 与受测候选完全一致，源分支清理。[主线 CI 48510461591](https://github.com/bruceblink/personal-agent-platform/actions/runs/48510461591) 四作业通过，Linux 167、macOS/Windows 各 144 项、历史限定隔离协议 10/10；实际日志零失败/忽略。固定归档与入口摘要校验子切片验收完成。完整 S4-B 仍未关闭。
