# Phase 0 验收记录

本记录只接受实际执行的命令结果。实现范围是最小 Rust workspace、领域状态机和无外部副作用 Mock Harness。

## 已实现

- `pap-domain`：Id、CapabilityId、SecurityDomain、Budget、TaskState 及合法状态转换。
- `pap-runtime`：能力白名单、输出预算、超时、协作式取消和结构化 RunOutcome。
- 测试仅使用合成请求，不访问真实 Harness、账号、设备、网络或文件系统。

## 工具链与命令

执行环境与命令结果由本轮 Codex 运行后填写。任何未运行项必须标记为未运行，不得推断通过。

## 未覆盖风险

真实 Harness 协议、进程树回收、持久化队列、SQLite 崩溃恢复、跨进程取消、审批签名及真实平台权限均未在 Phase 0 验收。

