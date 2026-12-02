# Phase 0 验收记录

日期：2026-12-03（北京时间）。状态：本轮 Mock 与工程检查切片已验证；完整 Phase 0 尚未完成。

## 基线与范围

基于 main 的 `76c557aeea43ba784b060b75263e190808275b2b`，对应已合并的 [PR #2](https://github.com/bruceblink/personal-agent-platform/pull/2)。隔离副本的初始 Git tree 与主线 `40eb9dccf2f9881b1a42dced7a2f2c0bcb53510f` 一致。旧隔离工作区保留，修改前已建立检查点 v8。

本轮范围：

- `pap-runtime`：纯虚拟时间、明确截止边界与竞争顺序；默认拒绝、精确能力匹配、输出字节上限。
- `pap-domain`：准入顺序、开始运行前取消、非法转换不改变状态、结束状态拒绝迟到消息。
- 固定 Rust 1.100.1、三平台 CI、更新事实状态及 ADR。
- 核对 Codex 0.167.0 官方协议来源；记录实际探针阻塞，未启用真实 Harness。

## Linux 隔离环境的实际结果

环境：Linux x86_64，独立源码副本；Rust 1.100.1（20ddd0171 2026-11-25）、Cargo 1.100.1（3acc79c0c 2026-11-05）。

下列检查均实际执行并退出 0：

- `cargo fmt --all -- --check`。
- `cargo check --workspace --all-targets --locked --offline`。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`。
- `cargo test --workspace --locked --offline`：19 项单元测试通过，其中领域层 5 项，运行时 14 项；文档测试 0 项。

原始输出摘要见 [Linux 检查记录](evidence/phase-0-linux-20261203.txt)。这里的通过结论不包含未执行的跨平台检查。

## GitHub Actions

`.github/workflows/ci.yml` 定义 Linux、macOS、Windows 矩阵，以及 fmt、check、Clippy、test 四项门槛。工具链固定为 1.100.1；checkout 固定提交，仓库 Token 只读且不持久化到工作区。

已完成的运行：[Rust CI 46976327859](https://github.com/bruceblink/personal-agent-platform/actions/runs/46976327859)，PR #3 的代码提交为 `41161d233900acbafc6d1866ffb27f609d45f9c2`。

Linux、macOS、Windows 三个平台的 fmt、check、Clippy、test 全部成功。已读取三个作业的实际日志：每个平台均运行领域层 5 项、运行时 14 项测试，失败数为零。三个 runner 的目标分别为 x86_64-unknown-linux-gnu、aarch64-apple-darwin、x86_64-pc-windows-msvc；这是原生运行结果，不是交叉编译替代。

结构化证据见 [CI 记录](evidence/phase-0-ci-20261203.json)。后续仅回填文档的提交另由 PR 检查验证，不把本条记录的成功结果移用到不同代码版本。

独立只读审查未发现阻塞问题，并核对审查副本与已运行副本的两个 crate 源码、Cargo.toml、Cargo.lock、rust-toolchain.toml SHA-256 一致。该审查不等于真实 Harness 的安全认证。

## 时间与取消契约

所有场景时间从本次调用的逻辑时间零开始。能力与输出检查在模拟工作之前执行。最早事件确定结果；同刻优先级为超时、取消、完成。到达截止时间即超时。工作完成后发生的取消不能改变已有结果。

`run_scenario` 是确定性测试入口。`run` 只读取启动时取消快照；它不再等待真实时间或轮询运行中的取消。详情见 [ADR 0002](adr/0002-deterministic-mock-timeline.md)。

测试覆盖截止前、截止同刻、截止之后的完成与取消；完成与取消同刻；三者同刻；零预算；极大 u64；前置拒绝顺序；输出精确上限和 UTF-8 字节数；重复调用；迟到取消；各类结束状态保护。

## Codex 协议核对与阻塞

已实际读取 `codex-cli 0.167.0` 版本和 App Server 帮助，并核对固定上游提交。详细依据见 [Codex 协议基线](CODEX-PROTOCOL-BASELINE.md)。

无模型协议探针要求独立 user、mount、network、PID namespace 和独立 procfs。环境在 `unshare --mount-proc` 阶段返回 `Operation not permitted`。探针在启动 App Server 前失败关闭。

因此本轮没有完成二进制 schema 导出、stdio 握手、未知线程拒绝或 EOF 回收验收。官方 schema 阅读不是运行时协议验收。未发送 thread/start 或 turn/start，未使用真实账户或模型额度。没有为通过探针放宽隔离要求。

## 尚未覆盖

- 完整 Agent、Session、Task、Run、Action 契约及其关联；持久化状态与证据。
- 真实安全域、资源范围、参数绑定、授权撤销、凭据和 OS 沙箱。
- 真实 Harness 的流式事件、审批拒绝、运行中取消和进程树回收。
- SQLite、持久队列、崩溃恢复、并发与成本预算、Worker、GUI。
- OutcomeUnknown 的核验结案路径和真实执行器的 Cancelling 确认。
- 正式产品名称，以及上游可复用模块的完整许可清单。

Mock 不创建真实工具或执行资源；其取消结果不能作为资源回收的证明。输出预算约束返回字符串，不约束调用者已分配的内存。没有部署、发布、公开仓库或接入真实办公数据。

