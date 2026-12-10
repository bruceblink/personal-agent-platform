# Phase 1-S4-B — 有界报文缓冲与非阻塞 stdio 传输

日期：2026-12-10。状态：独立基础设施已合并并通过主线验收；非完整 S4-B。基线 main `054fca73b36aa295ea0c28d6365c8cf0cc231809`（D1/S4-A 已验收）。与 D2 PR #25 不交叠；不修改共享计划、桌面锁、授权、SQLite Schema 或 CI。

## 实现与边界

- 上一轮本地 EarlyTurnInbox：保持单一会话解码器的累计限制，等待已发送固定 turn/start 的匹配 reply；早到报文 FIFO、最多 128 帧和 1 MiB 原始线字节（含 LF/CRLF），默认 30 秒单调绑定期限。错误响应、未知请求、超限、超时永久关闭；不在绑定前响应审批。绑定返回观察器与待分类报文，后续 driver 必须按顺序分类并处理，不能将该接口当成结果 API。
- Linux-only StdioTransport 消费可信 host 移交的三个独立 FIFO OwnedFd；校验读写方向、设备与 inode 不复用、NONBLOCK 与 CLOEXEC。host 必须独占对应端点，不保留别名；类型/身份检查不构成进程或隔离证明。
- 使用 rustix 的安全 poll/文件操作，每次 poll 至多等待 50 ms，按 stdout/stderr/stdin 各执行至多一次 16 KiB 非阻塞 I/O；使用单会话 JsonlDecoder 保留原 1 MiB 帧、4 MiB 流、4096 帧硬上限（可更小）。stdin 队列最多 64 帧、256 KiB 整体保留长度，累计接收发送数据最多 512 KiB；部分写入保留 offset 与整个已分配缓冲记账。队列满不消耗累计额度；累计超限关闭。不暴露原始 stderr；仅计数，最多 1 MiB。
- 绝对单调时钟会话期限最大 120 秒（可更小），有流量不刷新；poll 前后与 I/O 边界复核。失败释放本组件持有的端点和发送队列，不返回当批部分观察。stdout EOF 后不继续发送，仍可读完 stderr；若有待写输入则失败关闭。Drained 仅说明传输端点排空，并不证明进程退出。构造、调用与调度由可信 host 负责；这是主动轮询的 I/O deadline，不是独立 watchdog、进程资源上限或 OS 实时调度保证。
- transport 入口不创建子进程，不访问宿主机路径，不提供模型可调用的发送入口；enqueue 只执行单帧边界和预算检查，可信 host 仅应提供固定 codec 生成的报文。完整 driver 必须负责分类、关联、发送路径约束、授权、取消和进程生命周期。
- Linux 专用固定依赖 rustix =1.1.6（features event/fs/pipe，声明 Rust 1.65，Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT），新锁定 errno 0.3.15、libc 0.2.191、linux-raw-sys 0.12.1、windows-link 0.2.1、windows-sys 0.61.2；已有 25 个非 pap-runtime package 记录完全保留，Rust 1.100.1、SQLite、桌面独立锁不变。Linux 缓存源码的三项传递依赖均有 MIT 或 Apache-2.0 选项；未读取 Windows-only 锁记录源码或执行分发许可审计。macOS/Windows 不启用 transport 模块。

## 实际 Sprite 验收

pap-phase0，独立目录 /workspace/personal-agent-platform-s4b-transport，Rust 1.100.1，真实 Linux 内核匿名管道、合成 JSONL 报文；没有启动任何 Harness 或真实账户。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

全部通过。完整 Workspace 157/157（历史 137 + inbox 7 + transport 13），零失败、零忽略。13 项新增 Linux 管道回归覆盖并发读写、分片 EOF、部分写入、背压/累计配额、静默及持续输出真实时钟超时、stderr 与 stdout 累计超限、截断和断管、stdout EOF 不发送待写输入、端点身份/方向/类型、无效帧和限制。实际完整测试日志 /tmp/pap-s4b-transport-full-test.log。

原 Sprite 隔离预检 unshare --user --map-root-user --mount --pid --fork --mount-proc true 拒绝挂载 /proc；保留失败记录，无宿主执行回退。以上不是进程隔离、真实 App Server、取消回收或 macOS/Windows 运行验收。

## 剩余条件与回滚

等待本基础设施 PR 精确 head 的最终普通审查与适用 CI、合并后 main 验收。完整 S4-B 仍需固定包及伴随程序摘要验证、可信一次性 launcher、独占进程所有权、实际资源预算、早到与后续通知分类和 transport/协议 driver 集成。S4-C/D 的真实取消、回收及隔离端到端验收维持原门禁。不得提前关闭 S4-B 或进入 S5。回滚仅撤销本 PR 的协议缓冲、Linux transport、固定依赖和专项记录，不改变持久化合同。

## 合并记录（2026-12-10）

[PR #26](https://github.com/bruceblink/personal-agent-platform/pull/26) 的早到报文缓冲与 Linux 非阻塞 stdio 基础设施已合并为 `351a40a7f626098e1d31265953c008c0ea1b1a5b`，[最终 PR CI 48500668609](https://github.com/bruceblink/personal-agent-platform/actions/runs/48500668609) Linux 157、macOS/Windows 各 144 项通过；[主线 CI 48501656735](https://github.com/bruceblink/personal-agent-platform/actions/runs/48501656735) 待复验。完整 S4-B 的可信 launcher、进程所有权与 driver 集成尚未实现。

最终 [普通源码复审](https://github.com/bruceblink/personal-agent-platform/pull/26#pullrequestreview-6276001656) 由获授权研发会话完成，非独立第三方审核。最终候选 `65c92cb379c363242a5bacaffe7d0fc6c42f8b44` 已同步 D2 main，组合树 `a9b978237cae08c2ab8cd525c23f5fc2b5c5feca` 与合并树一致；完整比较两轨 19 与 8 路径无交叠，48 个组合工程文件逐 blob 核验，Sprite root 157/157、desktop 15/15、fmt/check/Clippy/build 成功。D2 组合原烟测出现一次加载截图时序失败，单独修复且记录在 [D2 验收](PHASE-1-D2-CLIENT-ACCEPTANCE.md)，未修改本服务端 PR。源分支已清理。不以合并替代主线复验，不关闭 S4-B。

## 主线验收收口（2026-12-10）

main `351a40a7f626098e1d31265953c008c0ea1b1a5b` 的 [Rust CI 48501656735](https://github.com/bruceblink/personal-agent-platform/actions/runs/48501656735) Linux 157、macOS/Windows 各 144 项，既有固定隔离协议 10/10，四作业成功、实际日志零失败/忽略。完成传输子切片验收；不关闭完整 S4-B。随后固定发行包校验见 [package 验收](PHASE-1-S4-B-PACKAGE-ACCEPTANCE.md)。
