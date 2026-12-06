# ADR 0004 — 固定 Codex 的隔离协议验收

日期：2026-12-03。状态：接受。适用范围：Phase 0 验收设施。

## 问题

固定协议源码只能说明接口合同。它不能证明本项目能够正确驱动真实二进制，也不能证明审批拒绝、取消和进程回收的实际行为。

最初的 Sprite 探针在挂载独立 procfs 时被环境拒绝。该探针没有启动 App Server。移除 procfs 隔离会改变威胁边界，因此不作为解决办法。历史记录保留在 [协议基线](../CODEX-PROTOCOL-BASELINE.md)。

## 决策

使用一次性的 Ubuntu 22.04 GitHub Actions runner。下载官方 `codex-cli 0.167.0` Linux release，检查固定 SHA-256 后才执行。Checkout 和 artifact action 固定完整提交。受测源码与 [固定来源](../UPSTREAM-REFERENCES.md) 一起登记。

受测 Codex 连接同一独立 network namespace 中的合成 Responses SSE 服务。该服务输出固定文本和固定工具调用。它不连接外部模型，不使用账户或 API key。由此验证真实 App Server 对协议输入的处理，不将合成响应当作模型能力结果。

执行前创建独立 mount、network、PID、IPC 和 UTS namespace。根文件系统只包含所需系统运行时、二进制、合成 fixture 和空 home。使用 `pivot_root` 并卸载旧根。`chroot` 会限制后续 user namespace 创建，因此不使用它包裹 Codex 的内部 sandbox。

外层 root 仅用于一次性 runner 的隔离准备。探针与 Codex 使用 uid 65534，清空 capabilities，启用 `no_new_privs`，清空继承环境。网络只保留 loopback。Codex 工具同时使用 `readOnly`、`networkAccess=false` 和用户审批策略。隔离条件不满足时，验收失败。

## 验收准则

- 从固定二进制导出 schema，并记录版本、摘要及关键字段。
- 初始化前业务请求、重复初始化和无效 interrupt 必须明确拒绝。
- 先运行正常只读命令作为正向对照，再验证可写 fixture 受到只读限制。工具网络拒绝也有可访问本地端点作为正向对照。
- 流式事件与完成事件必须关联正确 thread 和 turn。
- 真实审批请求只能收到 `decline`。必须观察拒绝状态、拒绝结果回传以及写入标记不存在。
- 先观察实际父子进程运行，再发送错误和正确的 interrupt。分别记录 turn 中断状态与实际进程状态。
- EOF 后服务必须在预算内正常退出。记录任何强制信号。回收孤儿进程后，独立 PID namespace 内不得留下其他进程。

脚本有总时限、协议行长上限、总输出上限和有界清理。成功摘要写入 CI 日志。完整合成证据作为保留 14 天的 CI artifact 上传。仓库中的最终验收记录保留固定运行链接与结构化摘要，不依赖 artifact 永久存在。

## 边界与后果

此设施没有成为产品 Provider，也没有向 Agent 开放远程 Shell。固定命令仅用于受控验收。Linux 测试成功不能推导出 macOS 或 Windows sandbox 已验收。

`turn/interrupt` 成功不是进程树回收证明。实际成功运行中，父进程 200 和子进程 201 在 interrupt 后三秒仍然运行。关闭本次独占 App Server 的 stdin 后，服务以退出码 0 结束，没有使用强制信号；reap 后没有剩余 namespace 进程。证据见 [协议记录](../evidence/phase-0-codex-protocol-20261203.json)。

本阶段采用的受控取消边界是 interrupt、等待 turn 终态、关闭本次独占 App Server、等待退出、回收后代、核验没有剩余进程。生产 Adapter 完成并验证这条边界之前，不得确认资源已回收。若将来复用 App Server，必须额外验证单个 Run 的资源归属、取消范围和其他 Run 不受影响，不能直接复用本测试的整服务关闭策略。

此决策不启用真实账户、办公数据、生产 Harness 或部署。原协议验收结果以 [验收记录](../PHASE-0-ACCEPTANCE.md) 中绑定实际提交的 CI 为准；完整阶段门禁以现行开发计划为准。

## 2026-12-06 增量记录：验收设施信任前提

保留原隔离、协议和回收决策。历史 main protected=false、rulesets 查询 403；main-only 特权触发不是任意不可信 PR 的隔离证明。其后所有者明确只保留唯一长期 main，不要求 GitHub 分支保护、Rulesets 或另建独立可信验收入口。Phase 0-G 仓库治理按政策变更关闭，信任假设为获授权可信维护者流程；保留普通审查、证据核验、固定二进制摘要、最小权限、合成数据与独占实例回收。实际未经授权来源、特权路径或证据缺陷仍须处置。此变更不等于新增强制隔离证据。

补记仅对齐状态，不声称已修复 P1、修改 CI 或复跑协议。完整退出条件见 [开发计划](../DEVELOPMENT_PLAN.md) 与 [威胁模型](../THREAT-MODEL.md)。取消独立 Security Review 常规门禁不影响普通审查、实际缺陷和安全回归。
