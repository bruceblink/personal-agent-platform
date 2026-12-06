# Phase 0 上游来源与复用边界

核对日期：2026-12-03。PAP 研究起点：`7ed345d71389632a7d798943c0446c1ab8b27eb7`。

本清单记录已实际读取的固定提交、根许可证和代表模块。这里的“参考”指阅读接口与架构后独立实现。本次研究没有复制上游实现、素材、品牌或凭据。根许可证不自动覆盖仓库中的第三方代码、依赖和素材。本文件不构成法律认证。逐文件路径、固定提交、blob SHA 和来源链接见 [机器可读证据](evidence/upstream-source-evidence.json)。

## 1. SuperBot

固定提交：[`652e100fc3412239fd5a07ca7bb8566213c5b6fa`](https://github.com/davidondrej/superbot/tree/652e100fc3412239fd5a07ca7bb8566213c5b6fa)。

已读取 [LICENSE](https://github.com/davidondrej/superbot/blob/652e100fc3412239fd5a07ca7bb8566213c5b6fa/LICENSE)：MIT，版权归属为 David Ondrej，2026。许可证 blob 为 `aa4c3084927af513046779215f66b022e7602af0`。

可参考模块：

- [server/src/adapters/mod.rs](https://github.com/davidondrej/superbot/blob/652e100fc3412239fd5a07ca7bb8566213c5b6fa/server/src/adapters/mod.rs)：统一 Harness 事件、启动、流处理和终止责任。PAP 可参考边界拆分，自己定义 Session、Run、Action 和终态证据。
- [server/src/runner.rs](https://github.com/davidondrej/superbot/blob/652e100fc3412239fd5a07ca7bb8566213c5b6fa/server/src/runner.rs)：每 Bot 串行队列和运行状态。PAP 后续需要加入持久队列、准入预算、事务和重启恢复，不能把内存队列直接当可靠任务系统。
- [server/src/cron.rs](https://github.com/davidondrej/superbot/blob/652e100fc3412239fd5a07ca7bb8566213c5b6fa/server/src/cron.rs)：五字段 Cron 解析与调度入口。PAP 还需明确时区、重复触发、错过触发和事务性入队。

明确排除：

- [server/src/adapters/codex.rs](https://github.com/davidondrej/superbot/blob/652e100fc3412239fd5a07ca7bb8566213c5b6fa/server/src/adapters/codex.rs) 在该固定提交中加入 `--dangerously-bypass-approvals-and-sandbox`。PAP 不继承此参数。
- 通用 Adapter 的进程组与 `kill_on_drop` 只能作为终止机制参考，不能单独证明所有后代已经回收。
- `Command.envs` 不等于清空继承环境。PAP 应独立实施最小环境、文件和网络边界，不继承主机认证状态。

适配成本判断：中。Rust 接口与事件归一化便于研究；可靠性、安全策略、存储和取消确认需要独立实现。该判断是设计估计，不是工时承诺。

## 2. 岛仔（xiaotang-daozai）

固定提交：[`d7659dc647293a3465897c13800e5dc9f9a778fb`](https://github.com/Renly1994/xiaotang-daozai/tree/d7659dc647293a3465897c13800e5dc9f9a778fb)。

已读取 [LICENSE](https://github.com/Renly1994/xiaotang-daozai/blob/d7659dc647293a3465897c13800e5dc9f9a778fb/LICENSE)：MIT，版权归属为小唐的Token及 Daozai contributors，2026。许可证 blob 为 `bbe362d219c9e5e68ad4d0e83aa34fb916e916f4`。

可参考模块：

- [src/quota.rs](https://github.com/Renly1994/xiaotang-daozai/blob/d7659dc647293a3465897c13800e5dc9f9a778fb/src/quota.rs)：按提供器组织后台 worker，用容量为一的触发通道合并重复唤醒，并保留独立退避。PAP 可参考请求合并、未知额度与结果状态的表达。
- [src/calendar.rs](https://github.com/Renly1994/xiaotang-daozai/blob/d7659dc647293a3465897c13800e5dc9f9a778fb/src/calendar.rs)：超时、服务发现限制、错误分类和部分读取报告。PAP 可参考可见的不完整性，而不是把读取失败表示为空日程。
- [src/api_quota.rs](https://github.com/Renly1994/xiaotang-daozai/blob/d7659dc647293a3465897c13800e5dc9f9a778fb/src/api_quota.rs)：连接验证、取消与凭据引用的分离。PAP 不接入其中的真实登录或账户发现路径。
- [src/poll_clock.rs](https://github.com/Renly1994/xiaotang-daozai/blob/d7659dc647293a3465897c13800e5dc9f9a778fb/src/poll_clock.rs)：轮询节奏的小型封装。PAP 测试仍使用自己的虚拟时间契约。

明确排除：

- 本次不复制平台 GUI、Win32/WinRT 绑定、登录自动化、凭据发现或品牌图标。
- 已读取 [THIRD_PARTY_NOTICES.txt](https://github.com/Renly1994/xiaotang-daozai/blob/d7659dc647293a3465897c13800e5dc9f9a778fb/THIRD_PARTY_NOTICES.txt)。其中单独登记品牌素材和第三方实现。固定树还含 vendor 和素材目录的独立许可证，因此不能以根 MIT 声明覆盖全部输入。

适配成本判断：中至高。纯状态与队列模式可独立实现；平台、凭据、外部服务协议和 API 使用条件需要按能力另行验证。真实 Calendar 和 AI Quota 仍属于 PAP 后续阶段。

## 3. Arcane

固定提交：[`e48ad82dc0ff0531e909bf86006a251b4112b416`](https://github.com/getarcaneapp/arcane/tree/e48ad82dc0ff0531e909bf86006a251b4112b416)。

已读取 [LICENSE](https://github.com/getarcaneapp/arcane/blob/e48ad82dc0ff0531e909bf86006a251b4112b416/LICENSE)：BSD-3-Clause，版权归属为 Kyle Mendell，2025。许可证 blob 为 `141b82f44811a44423f4227d0c73914e4627fec5`。

可参考模块：

- [backend/pkg/agent/client.go](https://github.com/getarcaneapp/arcane/blob/e48ad82dc0ff0531e909bf86006a251b4112b416/backend/pkg/agent/client.go)：主动连接、注册超时、指数退避和传输选择。
- [backend/pkg/agent/lease.go](https://github.com/getarcaneapp/arcane/blob/e48ad82dc0ff0531e909bf86006a251b4112b416/backend/pkg/agent/lease.go)：区分连接存在和 readiness，并在等待重连时限制时间。
- [backend/pkg/agent/tls.go](https://github.com/getarcaneapp/arcane/blob/e48ad82dc0ff0531e909bf86006a251b4112b416/backend/pkg/agent/tls.go)：设备注册、证书管理和身份检查的流程参考。
- [backend/pkg/agent/event_sync.go](https://github.com/getarcaneapp/arcane/blob/e48ad82dc0ff0531e909bf86006a251b4112b416/backend/pkg/agent/event_sync.go)：节点事件验证与向 Manager 提交的边界。

明确排除：

- readiness lease 不等于执行租约或 fencing token。PAP 不能据此声称旧执行者已经失去外部系统权限。
- Docker 管理命令、远程执行面、管理令牌与证书配置不直接引入 PAP。
- 不将 Go 代码整包移植成 Rust，也不继承 Arcane 的产品权限模型。

适配成本判断：高。分布式机制值得研究，但需要重建 PAP 的设备主体、安全域、授权、日志与故障恢复语义。具体 Worker 实现仍属于 Phase 4。

## 4. Codex

固定提交：[`086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a`](https://github.com/openai/codex/tree/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a)，对应验证基线 `codex-cli 0.167.0`。

已读取 [LICENSE](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/LICENSE)：Apache-2.0，许可证 blob 为 `4606e72e042564097e8780d66c1d4dcb611869bd`。同时已读取 [NOTICE](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/NOTICE)，其中保留 Codex 和 Ratatui 的归属声明，NOTICE blob 为 `2805899d56d0332d175cfc613c67d45d6f006db7`。

可参考模块：

- [codex-rs/app-server-protocol/schema/json/v1/InitializeParams.json](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server-protocol/schema/json/v1/InitializeParams.json)：核对初始化所需字段及显式能力协商。PAP 保持实验接口关闭，不把客户端声明当作授权。
- [codex-rs/app-server-protocol/schema/json/v2/TurnInterruptParams.json](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server-protocol/schema/json/v2/TurnInterruptParams.json)：核对取消请求同时绑定 `threadId` 与 `turnId`。schema 本身不证明取消后子进程已回收。
- [codex-rs/app-server/tests/common/responses.rs](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server/tests/common/responses.rs)：参考合成 Responses SSE、工具请求和审批测试的协议形状。PAP 的 Python fixture 独立实现，不复制这些 Rust 辅助函数。

本阶段优先使用固定版本二进制及其官方协议做独立适配与合成测试，不复制 Codex 实现。协议来源由 [Codex 协议基线](CODEX-PROTOCOL-BASELINE.md) 登记；运行方法和断言见 [协议验收探针](CODEX-PROTOCOL-PROBE.md)，实际状态以 [Phase 0 验收记录](PHASE-0-ACCEPTANCE.md) 及对应提交的 CI 证据为准。未来如分发上游二进制或派生文件，需核对其实际打包内容、第三方许可与 NOTICE，不能只随附 PAP 的 GPL 文本。

适配成本判断：中至高。初始化与事件解码较小；取消确认、审批、权限和进程生命周期验证是主要工作。模型推理质量、真实服务认证和费用不由本阶段合成测试验证。

## 5. 与 GPL-3.0-only 的边界

GNU 项目的许可证清单将 [Expat/MIT](https://www.gnu.org/licenses/license-list.html#Expat)、[BSD-3-Clause](https://www.gnu.org/licenses/license-list.html#ModifiedBSD) 列为与 GNU GPL 兼容，并明确 [Apache-2.0](https://www.gnu.org/licenses/license-list.html#apache2) 与 GPLv3 兼容。这是这些许可证类型的一般说明，不是对以上仓库所有文件、素材和依赖的完整结论。

PAP 自有代码与文档继续使用 GPL-3.0-only。本清单不授权改成 GPL-3.0-or-later、AGPL、双许可或专有许可。若后续决定复制第三方代码，应先登记精确路径与提交、逐文件许可、原版权和 NOTICE、修改说明、依赖闭包及分发方式，再审查组合软件的义务。

本轮参考决策：四个项目均允许作为架构或协议研究来源；没有批准复制其实现或品牌资产。需要新增第三方依赖时，使用独立依赖清单登记实际锁定版本和许可证，不把本参考清单当作依赖审计替代。

## 6. 名称与范围

项目所有者于 2026-12-03 确认正式沿用 Personal Agent Platform（PAP）。本次未确定目标商标类别或发行市场，也未完成商标清查。来源研究、代码测试和许可证登记不构成商标许可或注册。

本次第三方实现复制范围为 **无**。本次没有新增真实账户、远程 Worker、GUI、生产 Adapter 或跨安全域传输能力。后续阶段的参考价值不表示其实现已经纳入 Phase 0 验收。

## 7. 2026-12-06 补充目录组织参考：Kortix CompanyOS

固定来源：[kortix-ai/CompanyOS a0b75dd4ce01835d6b4865aea078ae5e266dd6d9](https://github.com/kortix-ai/CompanyOS/tree/a0b75dd4ce01835d6b4865aea078ae5e266dd6d9)。参考根目录的 apps、packages、tests、evals、infra、self-host 分区。PAP 独立设计为 apps 与 crates 的 Rust Workspace，按实际阶段补充测试、适配及部署设施。

此次仅借鉴通用目录组织思想。未复制上游代码、素材、品牌、配置、依赖或许可证，不对 CompanyOS 的逐文件许可或 GPL 兼容性作结论。Phase 0 原始来源证据文件保持历史状态。若未来复用具体文件，必须另行完成逐文件来源与许可证审查。见 [ADR 0006](adr/0006-workspace-application-boundaries.md)。
