# Codex App Server 协议基线与未完成验收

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

App Server stdio 使用 JSONL：每行一个 JSON 对象；报文不包含 jsonrpc 字段。先发送 initialize 请求并收到响应，再发送 initialized 通知，之后才能使用业务请求。客户端要区分请求响应、通知和服务端发起的审批请求，按关联 ID 处理，而不是把每一行当作上一个请求的返回值。

PAP 拟将 threadId 关联到 Harness Session、turnId 关联到 Run，将工具 item 关联到 Action。长期 Agent 身份独立于线程和进程。文本 item 不能自动变成已核验业务结果。

turn/interrupt 需要 threadId 和 turnId。该版本的活动 turn 取消回复会等待 TurnAborted；启动阶段取消存在不同回复时机。空对象响应不包含进程树回收证据。后续 Adapter 必须核对关联终态，并单独确认资源回收。完成与取消竞争时，保留真实终态；连接中断或缺少证据不能当作成功取消。

CLI 的 `codex exec --json` 使用 type 字段和 `turn.completed` 等点号事件名；App Server 使用 method 和斜杠事件名。两者需要独立解码，再转换为 PAP 事件。

## 权限与隔离

固定版本的 SandboxPolicy.readOnly 包含 networkAccess，默认 false；它没有当前网页后续版本新增的 restricted-read 字段。只读不能证明敏感文件不可读。不能给 0.167.0 发送新版本字段并宣称权限已经收紧。

独立工作目录、清空环境、能力白名单和模型提示都不能替代 OS 强制隔离。PAP 不应向模型直接开放完整 RPC 面。后续适配须默认拒绝未列入白名单的工具、执行接口、未知审批类型和实验 API。

初始化中的 experimentalApi 应为 false；explicitGatewayOauth 可用于要求 Gateway OAuth 显式登录。它不是凭据隔离措施。本轮未做登录或认证测试。

## 实际探针记录

实际成功：读取二进制版本、App Server 与 schema 生成子命令帮助；检查 user/mount/network/PID namespace 的基础创建能力。

完整探针尝试增加独立 procfs 时，执行入口拒绝：

```text
unshare: mount /proc failed: Operation not permitted
```

失败发生在 Codex App Server 启动之前。为避免继承外层 /proc 暴露进程或文件路径，未移除该要求。没有生成二进制 schema 验收结果，没有完成握手或真实 turn 测试。

## 后续验收顺序

1. 在支持独立 procfs 的隔离环境固定同一二进制，清空继承环境，隐藏真实用户配置和凭据，并禁用外部网络。
2. 导出本地二进制 schema，保存版本与 SHA-256；对照固定源码核验。
3. 验证初始化前请求拒绝、initialize/initialized、空 thread/loaded/list、重复 initialize 拒绝、未知 threadId 的 interrupt 拒绝，再次查询确认连接仍可用。
4. 对错误检查关联 ID、结构和错误码，不能只检查存在 error，也不依赖完整错误文字。全程限制响应行长、总量与等待时间。
5. 验证 EOF 和探针进程回收。此步骤仍不等于真实运行中工具进程树回收。
6. 真实流式 turn、审批、取消竞争与资源回收使用单独获准的测试条件。条件不足时继续保留 Mock，不降级隔离要求。

本文件是可审计的研究记录，不表示真实 Harness 已启用或完整 Phase 0 已通过。
