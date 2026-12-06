# Phase 0 开发与验收记录

日期：2026-12-03（Asia/Hong_Kong）。

> 当前状态提示（2026-12-06）：以下正文保留当日历史技术验收及命名结论。第 6 节保留当时未关闭的治理门禁；其后所有者采用单一 main 政策，现行状态见第 7 节及 [开发计划](DEVELOPMENT_PLAN.md)。

**结论：Phase 0 开发与验收全部完成。项目所有者于 2026-12-03 确认正式沿用 Personal Agent Platform（PAP），原清单中的命名待决项关闭。** 技术验收不包含商标清查、生产可用性或后续阶段功能。

本次从已合并 [PR #3](https://github.com/bruceblink/personal-agent-platform/pull/3) 的 main `7ed345d71389632a7d798943c0446c1ab8b27eb7` 继续。变更集中在 [PR #4](https://github.com/bruceblink/personal-agent-platform/pull/4)。旧开发工作区保留；验证使用独立源码副本，开始前保留检查点 v11。

## 1. 验收矩阵

| Phase 0 项目 | 结论 | 实现与证据 |
| --- | --- | --- |
| 许可、workspace、锁文件与工具链 | 通过 | GPL-3.0-only；两个聚焦 crate；Rust 1.100.1；无外部 Rust 依赖；离线检查 |
| Agent、Session、Task、Run、Action 与能力关系 | 通过 | 独立 ID 类型、私有关联、创建与执行前关系检查；[领域合同](DOMAIN-CONTRACTS.md) |
| 安全域与可信授权 | 通过，限进程内合成能力 | 签发者实例、revision、完整 Invocation、资源、参数、能力版本、预算和准入有效期绑定；撤销、重放与过期拒绝 |
| 生命周期与证据 | 通过，限内存合同 | 版本检查、共享 Session 关闭、带实体类型和 ID 的 Evidence、取消确认、未知结果核验、61 + 3 有界记录 |
| 预算与 Mock 闭环 | 通过 | 并发/队列/成本逻辑准入；输入/输出字节及虚拟时长；成功、失败、超时、取消；授权后篡改拒绝 |
| 三平台 Rust 工程门槛 | 通过 | Linux、macOS、Windows 原生 fmt/check/Clippy；每个平台 48 项单元测试和 2 项编译失败文档测试 |
| 固定 Codex 真实协议与受控回收 | 通过，限已测 Linux 环境 | 真实 0.167.0 二进制；10 组隔离、schema、握手、读写/网络、流、审批、取消和 EOF 回收检查 |
| 威胁模型、来源、许可与适配边界 | 完成 | [威胁模型](THREAT-MODEL.md)；四个固定上游及 22 个代表文件来源记录；[来源清单](UPSTREAM-REFERENCES.md) |
| ADR 与阶段交接 | 完成 | ADR 0001 至 0004；Phase 1 的持久化、调度和真实 Adapter 保留独立验收边界 |
| 项目名称确认 | 完成 | 项目所有者于 2026-12-03 确认正式沿用 Personal Agent Platform（PAP）；商标清查和注册不属于本次验收 |

## 2. Rust 实际验证

本地隔离验证使用 Linux x86_64、Rust `1.100.1 (20ddd0171 2026-11-25)`、Cargo `1.100.1 (3acc79c0c 2026-11-05)`。以下命令均实际退出 0：

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

领域层 27 项、运行时 21 项单元测试通过；领域层 2 项 compile_fail 文档测试通过。失败数为零。文档测试验证不同实体 ID 不能互换，以及外部代码不能直接构造 AuthorizedContext。

原始输出见 [Linux 记录](evidence/phase-0-complete-linux-20261203.txt)。源码、Cargo 文件和工具链 SHA-256 见 [Rust 来源指纹](evidence/phase-0-complete-rust-sources.json)。更严格的标识构造最初触发了旧空格能力测试的 unwrap 失败。修复后重新执行全部四项检查，没有跳过失败测试。

三平台实际运行：[CI 46982730169](https://github.com/bruceblink/personal-agent-platform/actions/runs/46982730169)，提交 `c211bc1f3a1576b5781059647ddf6b7bb5382255`。

| 平台 | 实际 target | Rust 作业 | 结果 |
| --- | --- | --- | --- |
| Linux | x86_64-unknown-linux-gnu | 143828012798 | fmt、check、Clippy、27 + 21 + 2 测试全部通过 |
| macOS | aarch64-apple-darwin | 143828012959 | 同上，原生运行 |
| Windows | x86_64-pc-windows-msvc | 143828012267 | 同上，原生运行 |

已读取三个作业的实际日志，汇总见 [结构化 CI 记录](evidence/phase-0-complete-ci-20261203.json)。该轮整体工作流因协议环境缺项失败，不能称为整条工作流通过。其后只修改了 Linux 探针的 /dev/full 准备，Rust 源码和工具链未变。协议通过结果单独登记如下。验收文档回填提交继续由 PR CI 检查。

最终 PR #4 的 [CI 46984183301](https://github.com/bruceblink/personal-agent-platform/actions/runs/46984183301) 四个作业全部通过。合并后的主线 `c71356817be53c312cac7a36e14b27a6acbd0a72` 的 [CI 46984453733](https://github.com/bruceblink/personal-agent-platform/actions/runs/46984453733) 也已完成并成功。命名确认仅更新文档，不改变已验收的运行时代码。

## 3. Codex 真实协议验收

成功运行：[CI 46982947643](https://github.com/bruceblink/personal-agent-platform/actions/runs/46982947643)，协议作业 `143828803273`。分支提交为 `82e2f5257177d3c7993fffb6800ce06c29b902d9`；实际测试的 PR 合并提交为 `2b6ea1026a381684615f8d398d1903b5a5ec6cb6`。源码树为 `d2f7e42fbdc6603aba56c0eb3020d3ba8d6f5f83`。

固定版本为 codex-cli 0.167.0，上游提交为 `086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a`。官方完整包为 codex-package-x86_64-unknown-linux-musl.tar.gz，SHA-256 为 `3bbf75e83de6b58aed28f2cf6e33ad423ec31fd4700a1457b94be557ea5a7c6e`。

真实主二进制 SHA-256 为 `cdcb45aaa01d0f14e298985e09465aebccd47f64ecd298aea44814af7b62bbda`。伴随 bwrap、exec-server 和六个 schema 的摘要保存在 [协议证据](evidence/phase-0-codex-protocol-20261203.json)。[完整合成 artifact](https://github.com/bruceblink/personal-agent-platform/actions/runs/46982947643/artifacts/15658833289) 保留 14 天；长期摘要同时保存在仓库和 CI 日志。

实际通过的 10 组检查：

1. 独立 mount/network/PID namespace、最小文件系统、空 home、清空环境、uid 65534、无有效 capabilities、no_new_privs、仅 loopback。
2. 固定真实二进制导出 schema，并检查版本、摘要和关键必需字段。
3. 初始化前拒绝、正确初始化、重复初始化拒绝、未知 thread interrupt 拒绝及连接继续可用。
4. 真实只读 sandbox 中的成功命令正向对照。
5. 原本 OS 可写的合成工作目录，在工具只读策略下写入被拒绝；写入标记不存在。
6. 工具 networkAccess=false 阻止连接本地端点；探针自身可以访问该端点作为正向对照。
7. 本地合成 SSE 经真实 App Server 生成三段正确关联的文本 delta 和完成事件。
8. 真实审批请求绑定 thread/turn/item/request；返回 decline 后，命令状态 declined、拒绝结果回传、没有写入副作用。
9. 先观察真实父、子进程运行；错误 turn ID 被拒绝；正确 interrupt 使该 turn 进入 interrupted。
10. 关闭本次 App Server 的 stdin 后正常退出，回收被接管的孤儿进程，独立 PID namespace 不再包含其他进程。

模型传输共收到 4 次合成请求，fixture 错误为零。没有使用真实模型账户、API key 或外部模型端点。通过结论不涉及模型推理质量和真实认证。

### 取消与资源回收的重要发现

本次观察到父进程 PID 200、子进程 PID 201 已真实运行。正确 turn/interrupt 和 interrupted 事件之后，等待三秒仍能观察到这两个进程。

随后关闭本次拥有的 App Server stdin。服务退出码为 0，forced_signals 和 cleanup_errors 均为空。回收后，已观察 PID 列表为空，整个私有 PID namespace 的剩余进程列表也为空。

因此，通过的是 **interrupt → 关闭本次 App Server → 回收后代并核验** 的完整受控流程。不能把 interrupt 的成功回复或 interrupted 事件当成工具已经停止。后续真实 Adapter 必须保留资源所有权和关闭边界。未确认资源回收前，PAP 应保持 Cancelling 或 OutcomeUnknown，不能先报告 Cancelled。共享多个任务的长期 App Server 还需单独设计，不能直接继承该单实例关闭策略。

### 失败记录与修复

历史 Sprite 探针因独立 procfs 挂载被拒绝，在 App Server 启动前停止。没有删除隔离要求。

本轮 CI 前两次协议失败也已保留：第一轮使用官方单文件 tar，缺少 bwrap；第二轮完整包正确加载，但最小 /dev 缺少 bwrap 所需的 /dev/full。修复分别为保留已校验的官方完整包布局，以及添加标准 full 设备。没有放宽沙箱或审批策略。三次结构化记录见 [协议尝试记录](evidence/phase-0-protocol-attempts-20261203.json)。

## 4. 独立审查

领域与 dispatcher 的独立只读审查提出并复核三项修复：日志容量为关闭流程保留空间；Session 克隆共享关闭状态；Evidence 同时绑定实体类型与 ID。当前同步合成闭环范围内未发现剩余代码阻塞。

协议脚本另经独立静态审查。修正了根文件系统切换、写拒绝错误分类、网络 socket 创建拒绝和异常帧后的有界清理。真实成功日志又经独立复核；复核明确保留 interrupt 后仍有进程的事实，不以静态审查代替运行结果。

文档检查确认新增领域、威胁、来源、协议和 ADR 文档的相对链接有效，JSON 可解析，Python 与 Bash 语法通过。来源文件没有作为产品实现复制入库。

## 5. 适用边界与后续阶段

- host 必须串行管理唯一权威记录，实体 ID 不复用。Task/Run/Action 克隆只是暂存或快照。原子 Session 关闭标记不提供事务隔离。
- 授权上下文是同一进程内的一次性凭据。有效期只约束准入，不是运行期租约。撤销检查不证明已开始的外部动作被停止。
- StateTransition 是有界内存合同。SQLite、持久任务/队列、事务 Outbox、崩溃恢复和持久重放账本属于 Phase 1。
- 并发、队列和成本是可信快照上的逻辑准入合同；尚未实现实际资源预留或计费。Mock 输出预算不约束调用者已分配内存。
- Policy 只授权 Sandbox 的 SyntheticRead。没有启用真实 Provider、账户、办公数据、远程 Worker 或 GUI。
- Rust 三平台通过不代表三个操作系统的真实 sandbox 通过。协议与回收仅验证该固定 Linux 环境。
- 仓库仍为私有，许可证仍为 GPL-3.0-only。没有部署、公开发布或生产操作。

工程交付可作为 Phase 1 设计与实现的基线。正式命名已获所有者确认；商标清查仍未完成。

## 6. 2026-12-06 增量记录：治理门禁尚未关闭

历史测试与命名记录不变。主线 [68bf2a4](https://github.com/bruceblink/personal-agent-platform/commit/68bf2a44b16fc79c83112010238455af9ba72c94) 的 [CI 47629727108](https://github.com/bruceblink/personal-agent-platform/actions/runs/47629727108) 四作业成功。现有 main-only 特权启动是触发约束；main 分支 API protected=false，rulesets API 403，不能证明可信主线或任意不可信 PR 的隔离。原 [P1](https://github.com/bruceblink/personal-agent-platform/pull/4#discussion_r4776884164) 治理前提未关闭。未观察到实际攻击或泄漏，本次文档修订未独立复跑测试或更改设置。

Phase 0-G 以 [开发计划](DEVELOPMENT_PLAN.md)、[ADR 0004](adr/0004-isolated-codex-protocol-acceptance.md) 和 [威胁模型](THREAT-MODEL.md) 为准。实际信任边界、普通审查和可信协议验收具备证据后才关闭；取消独立 Security Review 常规步骤不撤销缺陷及验收要求。

## 7. 2026-12-06 后续治理决策

依据 [所有者决定](https://github.com/bruceblink/personal-agent-platform/issues/1#issuecomment-7458726074)，仅保留唯一长期 main，不要求分支保护、Rulesets 或另建独立可信验收入口。实际核验 main 8ccc73aa750819b1928e60fd43a05b44ccffbddd、开放 PR 为零、[CI 47651893210](https://github.com/bruceblink/personal-agent-platform/actions/runs/47651893210) 四项成功。Phase 0-G 仓库治理缺口按政策变更关闭，保留第 6 节历史事实。现有 main-only 触发并非任意不可信 PR 的隔离；信任假设为获授权维护者流程，实际隔离、证据、普通审查及缺陷处理要求不变。下一切片为 Phase 1-S1；本段不声称产生新的协议测试。
