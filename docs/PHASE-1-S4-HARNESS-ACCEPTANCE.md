# Phase 1-S4 — 固定 Harness Adapter 与真实进程生命周期

日期：2026-12-09；2026-12-10 完成组合主线验收。状态：S4-A 已验收关闭，完整 S4 未关闭。本记录不授予真实执行权限。

## 1. 基线与分片

以已合并验收的 S3 主线 `834d2c55a79a04ebcbc3eb637df8503f3d93a16e` 为基础。[PR #23](https://github.com/bruceblink/personal-agent-platform/pull/23) 已合并，[主线 CI 48262297635](https://github.com/bruceblink/personal-agent-platform/actions/runs/48262297635) 三平台各 120 项测试（含 15 项 Gateway）、限定 Linux 真实隔离协议 10 项通过。v0.6 允许独立桌面与服务端轨道；[PR #22](https://github.com/bruceblink/personal-agent-platform/pull/22) 正在同步 S3 并单独验收 D1。本候选不修改其文件、独立桌面锁、README、AGENTS 或共享计划。后续按实际 main 合并验收同步进度。

按可独立验证的技术边界分片，不改变 S4 原退出条件：

- S4-A：固定 App Server 的有界 JSONL 解码、握手、请求及 turn 关联、输出和审批拒绝合同。本次实现。
- S4-B：可信 launcher 与独占进程所有权，固定包/伴随程序摘要、真实隔离前置检查、进程 stdio、实际单调时钟/队列/输出资源上限、早到通知的有界缓冲与分类。缺少隔离必须拒绝，不在宿主机回退执行。
- S4-C：真实 interrupt、竞争终态、EOF、受控终止与独立 PID namespace 的完整回收证据；崩溃、超时、迟到帧及无法核验时的 Cancelling/OutcomeUnknown，接入 PAP 授权/执行/持久结果边界。
- S4-D：在现有可信一次性 Linux launcher 内，用产品 Adapter 与本机合成模型进行端到端真实二进制验收，核验审批拒绝、时限、预算、故障、取消及进程树；保留原 Phase 0 协议探针及其十项回归。macOS/Windows 实际隔离执行分别验收，不默认启用。

## 2. S4-A 实际合同

`pap_runtime::harness` 固定 Codex 0.167.0 与 Linux 官方完整包摘要常量，依据 [固定协议基线](CODEX-PROTOCOL-BASELINE.md)、[现有隔离探针](CODEX-PROTOCOL-PROBE.md) 和 ADR 0004 的已核实请求字段。不启动 Codex、不读取宿主机凭据、不改变现有 Sandbox/SyntheticRead 授权。

- JsonlDecoder 累积逐字节解码 UTF-8 JSONL；帧上限 1 MiB（不含 LF），流总上限 4 MiB（含 LF）、帧数上限 4096，host 可选更小正值。支持分块、多帧及 CRLF；拒绝截断 EOF、空/非法 JSON、递归对象重复键（含转义等价键）、非对象、歧义 envelope、jsonrpc 字段、未知顶层字段和无效 ID。使用 serde_json 默认递归边界；输入/帧数上限不是进程 RSS 或真实 I/O 限额。解析或限额失败后永久关闭该 decoder，不恢复、重试或输出当次部分结果。
- IncomingFrame 只由 decoder 生成；明确区分 reply、notification 和 server request；错误回复只保留错误码，不暴露任意请求发送面或打印原始负载。
- CodexHandshake 单实例只允许一条 thread 和一个 turn：initialize(id=1)→匹配 reply→initialized→thread/start(id=2)→匹配并验证 readOnly、networkAccess=false、approvalPolicy=on-request、approvalsReviewer=user、modelProvider=pap_fixture→turn/start(id=3)→匹配回复及关联 ID。只能发送固定合成场景提示；不接受任意 model、Provider、目录、Shell 或通用 RPC。初始化回复只是协议应答，固定二进制摘要和实际环境身份仍必须由后续可信 launcher 验证。早于回复到达的通知须由后续 driver 独立分类、限额缓存、绑定后处理；本模块不实现该 I/O 调度队列。
- TurnObserver 验证 thread/turn、item ID 和 UTF-8 输出字节（最多 1 MiB，允许 0）后追加文本，关联完成/失败/interrupted 终态，拒绝错误关联、重复终态、迟到目标帧及输出超限；不把 untracked notification 当作工具授权或结果证据，后续 driver 必须显式分类或中止。转发或观察到的文本仍为未核验内容，不能直接产生业务成功。
- interrupt(id=4) 精确绑定当前 thread/turn，仅发送一次；ack 与终态分别记录，兼容两种到达顺序，完成竞争不被重写成取消。只允许为关联的 item/commandExecution/requestApproval 产生固定 decline；请求 ID 去重且最多 64 项，拒绝未知 server request、错误作用域及迟到审批。观察失败后不再提供有效文本/终态。
- EOF、interrupt ack、interrupted、completed 及固定摘要常量都不能构造 ResourcesReclaimed、真实任务完成、授权或 OS 隔离证据。没有 Child/process launcher、真实 wall-clock deadline、stdout/stderr 并发 drain、真实资源预算、实际进程树回收、外部 Provider 或真实账户。S4-A 不接入生产或持久执行路径。保留原 TaskStore、Policy、SQLite schema 及 S3 网关行为。

## 3. 实际验收

Sprite pap-phase0（Ubuntu 26.04.1 LTS, x86_64），工作目录 `/workspace/personal-agent-platform-s4`，从 S3 工作区复制并逐 blob 核对最新 main 的 35 个代码、构建及相关治理文件；不修改 D1/S3 工作目录。Rust 1.100.1。实际命令：

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

全部通过；完整 Workspace 137/137，零失败、零忽略；Runtime 53 项（原 36 + S4-A 17），S3 15 项保留。新增 17 项覆盖分块/UTF-8/多帧/CRLF、精确帧及流字节界限、帧数和截断 EOF、重复键与错误 envelope、握手顺序和请求 ID、远端错误及固定策略验证、ID 限制、流式与终态、字节边界、跨 turn 和迟到帧、取消 ack 与终态顺序及完成竞争、关联审批仅拒绝、审批去重与容量，以及未分类通知不授予权限。实际日志位于 /tmp/pap-s4-check.log、/tmp/pap-s4-clippy.log、/tmp/pap-s4-full-test.log。以上测试采用本地构造的合成协议报文；**不是新 Rust Adapter 的真实二进制或进程隔离验收**。

新增直接依赖 serde =1.0.230、serde_json =1.0.157；发布包均为 MIT OR Apache-2.0，声明 Rust 1.71。实际离线解析新增 11 个锁定包（含直接依赖），原 15 个锁定 package 键全部保留；除 pap-runtime 的依赖清单外原 lock package 记录完全一致，不升级 SQLite、Rust 或已有依赖。新包许可表达式为 MIT/Apache-2.0、Unlicense OR MIT 或 Unicode-3.0 组合，保留上游许可。未作分发审计。

受测文件 blob：

- `Cargo.lock` — `ea0b945ba5dae816b95bbd1db51284f1a1178cd0`
- `crates/pap-runtime/Cargo.toml` — `775d367c2147f76a824ea745014829f7d9e19669`
- `crates/pap-runtime/src/lib.rs` — `00770eec7e059cadef82a80725a05fd004c8557d`
- `crates/pap-runtime/src/harness.rs` — `715bb51f0b1c4e5c4809064e779844ec42ab2adf`
- `crates/pap-runtime/src/harness/framing.rs` — `f7c5e0ed791f6ec3e3cafb27aa682ad2c9653c30`
- `crates/pap-runtime/src/harness/tests.rs` — `05329e41fde00ebdfac4a64311e07f4b96dc4a3f`

## 4. 收口与回滚

S4-A 只在精确最终提交通过普通审查、适用三平台 CI、合并与 main CI 后记录该子片完成；不提前勾选完整 S4 或启动 S5。S4-B/C/D 保持可信 launcher、真实预算与回收证明前置；真实 Provider/账户/办公环境、共享 App Server 和其他系统实际 sandbox 均未验收。回滚只撤销该协议模块、其测试和两项直接依赖及相应新增锁定项；不改变现有持久数据或隔离基础设施。

## 5. 2026-12-09 S4-A 合并证据

[PR #24](https://github.com/bruceblink/personal-agent-platform/pull/24) 最终 head `d77c57e250a083bd8485f99fc741a1098fb596d5` 的 [普通审查](https://github.com/bruceblink/personal-agent-platform/pull/24#issuecomment-7550183044) 已完成，无发现、无未解决意见；[PR CI 48296398993](https://github.com/bruceblink/personal-agent-platform/actions/runs/48296398993) 三平台实际日志各 137 项通过（含 17 项 S4-A 及 15 项 S3），零失败、零忽略。使用精确 head 保留历史合并为 `eb718b1ac78c132723462b7b64d1065a78f4dbda`，候选与合并树无文件差异，源分支已清理。[主线 CI 48314443238](https://github.com/bruceblink/personal-agent-platform/actions/runs/48314443238) 已启动，完整通过前不宣告 S4-A 关闭。D1 与此候选的 [组合工程验收](https://github.com/bruceblink/personal-agent-platform/issues/1#issuecomment-7550496593) 在同一 Sprite 上通过 137 项服务端、3 项桌面、五组驱动路径和六页面窗口导航；该证据不是新 Rust Harness 的真实进程验收。S4-B/C/D 和完整 Runtime MVP 保持原退出条件。

## 6. 2026-12-10 S4-A 主线恢复与收口

旧 [主线 CI 48314443238](https://github.com/bruceblink/personal-agent-platform/actions/runs/48314443238) attempt 1 与 attempt 2 的 macOS 作业分别为 148339965004、148357168836，均 cancelled、无 Runner、无执行步骤；其余作业成功，工作流仍为失败，不追认通过，取消具体原因未确认。D1 PR #22 精确组合候选三平台各 137 项及桌面 CI、最终普通审查通过，随后合并为 `054fca73b36aa295ea0c28d6365c8cf0cc231809`。S4-A 的七个代码/依赖/文档变更中，全部实际代码及锁文件 blob 保留；D1 仅添加独立桌面及状态文档，未改变 Harness 或服务端 CI。D1 与 S4-A 已在 main `054fca73b36aa295ea0c28d6365c8cf0cc231809` 完成组合验收：[主线 Rust CI 48465473317](https://github.com/bruceblink/personal-agent-platform/actions/runs/48465473317) 三平台各 137 项（含 S3 15 项、S4-A 17 项）和 Linux 隔离协议 10 项，[主线 Desktop CI 48465473324](https://github.com/bruceblink/personal-agent-platform/actions/runs/48465473324) Linux/macOS 各 3 项及 Linux 原生导航通过。 据实际合并后日志关闭 S4-A，下一切片 S4-B。十项固定协议检查仍为历史探针回归，不是产品 Rust Adapter 的真实执行证明。
