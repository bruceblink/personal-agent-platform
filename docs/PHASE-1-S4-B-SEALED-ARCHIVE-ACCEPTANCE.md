# Phase 1-S4-B — 固定归档的内核密封读取

日期：2026-12-10。状态：独立实现候选；非完整 S4-B。基线 main `f807d96a04eddd54265d810ff58911ff6b90037f`，PR #28 已完成固定发行包摘要校验；D3 PR #29 独立验收。无新依赖、无根锁或桌面锁修改。

## 实现与边界

- `harness::package::seal_pinned_archive` 只接受可信 host 显式提供的稳定本地 regular file。固定已验收官方归档 SHA-256 和精确压缩字节数 200178910；在复制前检查文件类型与长度，固定 64 KiB 复制缓冲，拒绝增长、截断、元数据变化或摘要不符。保留既有 512 MiB 归档硬上限。
- 使用 Linux `memfd_create`，要求 CLOEXEC、ALLOW_SEALING 与 NOEXEC_SEAL。复制后设置并读取复核 F_SEAL_WRITE、F_SEAL_GROW、F_SEAL_SHRINK、F_SEAL_EXEC、F_SEAL_SEAL，同时核对执行位为零。要求支持 NOEXEC_SEAL/EXEC seal 的 Linux 内核（主线自 6.3 引入，或具备等效支持）；不可用即 SealUnavailable，不降级为普通临时文件或可执行 memfd。
- SHA-256 直接计算密封后的目标文件，而非仅计算原路径；成功后返回已重绕到偏移 0 的 `SealedArchive`，仅实现 Read/Seek 和 byte_len，私有文件描述符不暴露，无 Write/Clone/路径接口。即使源文件后来改变或删除，返回的已验证字节仍相同。保留原 `verify_pinned_archive` 的独立诊断用途。
- 内核 seal 保护压缩归档字节和禁止增加执行位，不证明解压目录完整性或进程隔离。内存/存储需由可信 host 预留固定归档规模（约 191 MiB，内核匿名文件可能被换页），不是总 RSS 硬上限，不提供独立 I/O watchdog。还需对该 reader 完成有界安全解压、完整条目检查、安装树不可变与真实可信 launcher；不启动被检查程序、不签发授权、不回退宿主执行。固定平台产物仍为 x86_64 Linux。

## 实际验收

Sprite pap-phase0，独立目录 /workspace/personal-agent-platform-s4b-sealed，Linux 6.12.119-fly，Rust 1.100.1。逐 blob 验证已接受 main 51 个源码/构建文件。首次编译出现 Read::bytes 与自定义 accessor 方法名冲突，改为 byte_len 后通过。实际 fmt/check/Clippy/test，完整根 Workspace 172/172（167 + 5），零失败、零忽略；五项 Linux 专项测试：

1. SHA-256 正确的合成字节从偏移零读取、完整 seals、CLOEXEC、无执行位及重绕读。
2. 内核拒绝已密封文件的写、扩展、截断及新增执行位，复读内容不变。
3. 源文件修改或删除不改变已验证 reader。
4. 同长度错误摘要、长度不符、零/超限预算和公共固定归档身份拒绝。
5. 目录与空文件拒绝。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo run -p pap-runtime --example seal_pinned_archive --locked --offline -- /trusted/path/codex.tar.gz
```

使用 PR #28 同一真实官方归档，实际输出 PINNED_ARCHIVE_SEALED=PASS bytes=200178910。仅在新建私有临时目录复制并翻转首字节（保留精确长度），实际预检以 DigestMismatch 退出 1；原归档再次通过。没有启动任何 Harness 或真实账户，也未提交归档或二进制。日志 .pap-sealed-real.log、.pap-sealed-negative.log、/tmp/pap-s4b-sealed-full-test.log。既有 Cargo.lock、桌面锁均逐字节未变。

## 下一步与退出条件

本候选须普通审查、适用 CI、合并和主线验收；未关闭完整 S4-B。下一切片使用密封 reader 实施完整有界安全解压与安装树校验，再推进可信 Launcher、独占进程、资源限额、协议 driver；实际不可变挂载和独立 PID namespace 仍须在有权限的隔离 CI 验证，Sprite 原 /proc 挂载限制未解除。回滚仅撤销本子切片文件及测试/验收记录，不改变已验收摘要或传输合同。
