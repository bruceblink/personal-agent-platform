# Phase 1-S3 — Capability Gateway 与 Tasks/System

日期：2026-12-09。状态：已合并并完成 S3 验收。合并提交 `834d2c55a79a04ebcbc3eb637df8503f3d93a16e`；保留原始 Sprite 验收及残余限制。

## 1. 基线、范围与依赖

基线 main `df692904ecb67a597539f8f571237ff6d3db0698`，v0.6 双轨计划已合并。桌面 D1 的 [PR #22](https://github.com/bruceblink/personal-agent-platform/pull/22) 独立验收中；本候选只修改 pap-runtime 与本合同、验收记录，不修改 D1 源码、Cargo workspace/锁、README 或共享开发计划，以避免同时写入 D1 正在审查的文件。完成 D1 及 S3 的实际验收后按最新 main 同步状态与下一指针，不提前勾选阶段完成。

新增 `pap_runtime::gateway`，复用既有领域标识、Policy、AuthorizedContext、ExecutionEntities、DispatchControl、MockHarness 与单 Action 生命周期。把原 dispatch_mock 的授权消费及状态收口抽取为 crate-private dispatch_authorized；保留原 Mock 参数预检、错误顺序、逻辑时间、生命周期及取消证据语义。无新第三方依赖，无 SQLite migration、持久 TaskStore、CLI、真实 Harness 或网络接口变更。

## 2. 固定 Provider 合同

- tasks.list：version 1；resource = synthetic:tasks；仅接收 1–3 的无符号 limit。返回 schema_version=1、source=synthetic 和确定性 items（id、title、status）。逻辑工作时间 2 ms。
- system.get_metrics：version 1；resource = synthetic:system；无额外参数。返回 schema_version=1、source=synthetic，以及固定 CPU 24%、memory 58%、disk 37%。逻辑工作时间 1 ms。
- CapabilityRequest 是封闭 Rust 枚举；CapabilityGateway::descriptors 返回两份能力与资源描述，host 必须显式注册并签发授权。Provider 接口为私有 SyntheticProvider，仅可选择两个固定实现，不接受任意回调、Shell、路径、网络访问或真实采集。
- 请求规范字节：tasks.list 为 [2,1,limit]，system.get_metrics 为 [2,2]。不同于旧 MockRequest 的 version 1 编码；字节不是哈希，无隐式默认参数、拼接或未知字段。Provider 结果是固定、结构化 JSON；调用方不能提供或覆盖输出。返回字节上限为 min(授权 max_output_bytes,1024)，无截断冒充成功。只返回 synthetic fixture，不代表实时设备或真实待办。

## 3. 授权、生命周期及审计

可信 host 独占当前 Policy、Task/Run/Action，串行控制 Session 状态与 dispatch。入口支持 GatewayAuthorization::Grant（现行 GrantId，内部 authorize）及 Context（已签发、非序列化一次性 AuthorizedContext；再次 consume）。依次检查审计容量、当前实体关联与状态、固定路由、资源、能力版本、完整规范参数，然后执行既有授权与负载复核。只有 consume 成功后才构造/调用合成 Provider。默认拒绝、Sandbox/SyntheticRead 边界、禁用 Agent、撤销、独占到期、issuer/revision、完整 Invocation、输入/成本/并发预算和重放均由原 Policy 强制检查，不建立第二授权系统。

通过授权后的结果复用原生命周期合同。成功、失败、超时、取消、输出超限分别处理；取消证据仅表示合成执行没有真实资源。逻辑时间遵循现有 timeout > cancel > completion 同时刻优先级，不能解释为真实时钟或 OS 资源限制。拒绝前不消费 Action、不提交实体状态，不执行 Provider；允许写入有界拒绝审计。

审计为进程内尝试记录，容量由可信 host 配置 1–4096，满时在授权消费及执行前拒绝（AuditFull），不淘汰旧记录。每项记录稳定顺序、尝试 Invocation 的实体 ID、domain、capability/version、resource 和结果分类，不保存原始参数或输出。拒绝时的关联字段来自尝试的 Invocation，不是已认证身份；审计本身不授予权限。满容量后的拒绝不会增加记录。host 不能重建空 Policy 或使用旧权威状态绕过防重放。

旧 dispatch_mock/持久 Mock 仍是合成测试执行合同，不是 Gateway 调用；仅凭 capability 字符串不能认定为真实 Provider 输出。Gateway v2 请求与旧 v1 请求/授权不可混用，合法的旧 Mock 授权也不能进入新网关。本候选不把进程内审计扩展为持久审计，也不把授权快照当作实际并发预留。后续真实 Harness/Manager 路径必须显式接入 Gateway、持久结果和真实资源隔离；仍按 S4–S7 验收，不宣称当前已经实现该闭环。

## 4. 实际 Sprite 验收

复用 pap-phase0 Sprite（Ubuntu 26.04.1 LTS、Linux x86_64、Rust 1.100.1），工作目录 `/workspace/personal-agent-platform-s3`。从已逐 blob 验证的 D1 基线副本恢复 37 个原始构建及文档 blob（根 Cargo.toml 恢复为基线精确字节），不修改 D1 工作目录。原根 Cargo.lock blob `439391cf3f2bcc6f20c139b5e4916566fda6c8db` 不变。修正首轮 Clippy large_enum_variant：GatewayAuthorization::Context 改为 Box，不放宽 lint。最终实际通过：

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

完整 Workspace 120/120，零失败、零忽略，其中 Runtime 36 项（原 21 + Gateway 15）。Gateway 专项覆盖两类固定结构化输出、limit 边界、资源/版本/未知路由（即使匹配 Policy Grant 也拒绝）、参数篡改、缺失/撤销/过期 Grant、不同 issuer、关闭 Session、Agent 禁用、跨域、绑定其他 Action、输入/输出字节精确边界、并发/成本重新核验、超时和取消、旧 Mock 授权隔离、旧状态重放以及满审计拒绝。既有 CLI 9、domain 34、storage 单测 10、durable 集成 29 和编译合同文档测试 2 均保留通过。日志位于 Sprite 的 /tmp/pap-s3-check.log、/tmp/pap-s3-clippy.log 与 /tmp/pap-s3-test.log；最终受测源 blob：

- `crates/pap-runtime/src/dispatch.rs` — `c966ca8179ca791de1cd977ad40bf2b81bab11a2`
- `crates/pap-runtime/src/lib.rs` — `93203b063fa7f97afbb33fb54cff24a4e4961cb2`
- `crates/pap-runtime/src/gateway.rs` — `8f469360c616feffb3a93a7340014f1df46e22ed`
- `crates/pap-runtime/src/gateway/tests.rs` — `d843ffa7f4843bef1477458c2ab69aecacbf9dc6`

本轮尚未执行 Windows/macOS 本地复跑；GitHub 三平台 CI 和 main-only 真实隔离协议检查等待对应提交验收。不新增真实账户、采集、网络工具、部署或发布。回滚仅撤销此网关模块、共享 dispatcher 抽取及相应文档；无数据迁移。

## 5. 关闭门禁

最终候选普通代码审查、适用三平台 CI、实际回归、合并及 main CI 通过后，核对和关闭 S3；同步 README、DEVELOPMENT_PLAN.md、AGENTS.md 的阶段状态，不提前开启 S4。D2 在 D1 正式关闭后独立推进。保留单一长期 main、自动验收合并与安全清理临时分支原则。

## 6. 2026-12-09 最终合并与主线验收

- [PR #23](https://github.com/bruceblink/personal-agent-platform/pull/23) 最终 head `8e0e3b71723b3d4c0aa41e12db3f99db28bc07c4`：[普通审查](https://github.com/bruceblink/personal-agent-platform/pull/23#issuecomment-7542874126) completed、无 findings、无未解决线程；[PR CI 48246400929](https://github.com/bruceblink/personal-agent-platform/actions/runs/48246400929) 三平台各 120 项（含 15 项 Gateway）通过，零失败、零忽略。
- main `834d2c55a79a04ebcbc3eb637df8503f3d93a16e` 的 [主线 CI 48262297635](https://github.com/bruceblink/personal-agent-platform/actions/runs/48262297635) 全部四作业成功；实际日志复核 Linux 148158937280、Windows 148158937613、macOS 148158937701 各 120/120，网关 15/15；限定 Linux 真实隔离协议作业 148158937738 十项 PASS。原候选源码树与合并树一致，源分支已清理。
- S3 关闭范围仅为已有 Policy 下的进程内固定合成网关；真实执行、实际资源隔离、持久能力审计及 Manager 仍按 S4–S7 验收。S4 现满足前置条件。D1 组合候选单独验收。
