# Codex App Server 协议基线与实际验收

日期：2026-12-03。范围：Phase 0 研究与后续适配契约，尚无生产 Adapter。

## 固定来源

本地实际读取的版本为 `codex-cli 0.167.0`。对应官方 tag 为 `rust-v0.167.0`，源码提交为 `086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a`。本轮没有升级二进制或复制上游实现。

- [固定源码提交](https://github.com/openai/codex/commit/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a)。
- [InitializeParams](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server-protocol/schema/json/v1/InitializeParams.json)。
- [TurnStartParams](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server-protocol/schema/json/v2/TurnStartParams.json)。
- [TurnInterruptParams](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server-protocol/schema/json/v2/TurnInterruptParams.json)。
- [TurnCompletedNotification](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server-protocol/schema/json/v2/TurnCompletedNotification.json)。
- [取消实现](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server/src/request_processors/turn_processor.rs)。
- [CLI JSON 事件](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/exec/src/exec_events.rs)。
- [上游许可](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/LICENSE)。

## 适配契约

App Server stdio 使用 JSONL：每行一个 JSON 对象；报文不包含 jsonrpc 字段。v0.167.0 的服务端通知允许带可选 `emittedAtMs`（非负 Unix 毫秒）信封元数据；它只适用于通知，不接受为其他类型消息添加未知字段。先发送 initialize 请求并收到响应，再发送 initialized 通知，之后才能使用业务请求。客户端要区分请求响应、通知和服务端发起的审批请求，按关联 ID 处理，而不是把每一行当作上一个请求的返回值。

固定源码的 [`ServerNotificationEnvelope`](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server-protocol/src/protocol/common.rs) 对该字段定义为可选时间戳。受限 Linux 启动 smoke 另会校验并忽略符合固定 schema 的 `configWarning` 通知；未知通知、额外字段和服务端请求仍拒绝。该启动提示不表示模型或账户已连接，也不提供策略/隔离证据。

PAP 拟将 threadId 关联到 Harness Session、turnId 关联到 Run，将工具 item 关联到 Action。长期 Agent 身份独立于线程和进程。文本 item 不能自动变成已核验业务结果。

turn/interrupt 需要 threadId 和 turnId。该版本的活动 turn 取消回复会等待 TurnAborted；启动阶段取消存在不同回复时机。空对象响应不包含进程树回收证据。后续 Adapter 必须核对关联终态，并单独确认资源回收。完成与取消竞争时，保留真实终态；连接中断或缺少证据不能当作成功取消。

CLI 的 `codex exec --json` 使用 type 字段和 `turn.completed` 等点号事件名；App Server 使用 method 和斜杠事件名。两者需要独立解码，再转换为 PAP 事件。

## 权限与隔离

固定版本的 SandboxPolicy.readOnly 包含 networkAccess，默认 false；它没有当前网页后续版本新增的 restricted-read 字段。只读不能证明敏感文件不可读。不能给 0.167.0 发送新版本字段并宣称权限已经收紧。

独立工作目录、清空环境、能力白名单和模型提示都不能替代 OS 强制隔离。PAP 不应向模型直接开放完整 RPC 面。后续适配须默认拒绝未列入白名单的工具、执行接口、未知审批类型和实验 API。

初始化中的 experimentalApi 应为 false；explicitGatewayOauth 可用于要求 Gateway OAuth 显式登录。它不是凭据隔离措施。本轮未做登录或认证测试。

## 初次探针记录

实际成功：读取二进制版本、App Server 与 schema 生成子命令帮助；检查 user/mount/network/PID namespace 的基础创建能力。

完整探针尝试增加独立 procfs 时，执行入口拒绝：

```text
unshare: mount /proc failed: Operation not permitted
```

失败发生在 Codex App Server 启动之前。为避免继承外层 /proc 暴露进程或文件路径，未移除该要求。没有生成二进制 schema 验收结果，没有完成握手或真实 turn 测试。

## 已完成的隔离 CI 验收

后续改用支持独立 procfs 的一次性 Ubuntu 22.04 runner。使用固定官方完整包，保留 bwrap 与 exec-server 布局；在最小文件系统内以 uid 65534 运行，清空环境和 capabilities，仅保留独立网络 namespace 的 loopback。

[CI 46982947643](https://github.com/bruceblink/personal-agent-platform/actions/runs/46982947643/job/143828803273) 的 10 组协议检查全部通过。真实二进制完成 schema 导出、握手与错误拒绝、只读及网络限制、正确关联的流式事件、审批 decline、真实父子进程取消及 EOF 回收。模型端点是本地合成 Responses SSE，不使用真实账户或模型。

关键实测结果：父进程 200 和子进程 201 在正确 interrupt 后三秒仍然运行。关闭本次独占 App Server 的 stdin 后，服务正常退出且未使用强制信号；回收后所有已观察 PID 和其他 namespace 进程均不存在。该结果要求后续 Adapter 把取消请求、协议终态、服务关闭和资源核验分开处理。

固定包与二进制摘要、schema 摘要、隔离及回收观察见 [机器可读证据](evidence/phase-0-codex-protocol-20261203.json)。前两次 CI 的缺失 bwrap 和 /dev/full 失败记录见 [尝试记录](evidence/phase-0-protocol-attempts-20261203.json)。执行方法见 [探针说明](CODEX-PROTOCOL-PROBE.md)，决策见 [ADR 0004](adr/0004-isolated-codex-protocol-acceptance.md)。

这里完成了固定版本在限定环境中的协议与受控回收验收。生产 Adapter 尚未实现；真实认证、模型能力、共享 App Server 的取消范围，以及 macOS/Windows sandbox 均不在这份通过结论内。完整 Phase 0 清单和名称确认记录以 [验收记录](PHASE-0-ACCEPTANCE.md) 为准。
