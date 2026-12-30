# PAP 长期产品方向与资源查询运行时设计

状态为已审定的研究方向，日期为 2026-12-30。实施顺序以 [主线开发计划](DEVELOPMENT_PLAN.md) 为准。本文不授权实现、连接真实账户或启动真实执行器。

## 术语与职责

| 名称 | 负责 | 不负责 |
| --- | --- | --- |
| 固定读取 Fixed read | 通过现有类型化接口读取限定数据 | 不执行任意查询 |
| 查询运行时 Query Runtime | 候选的有界只读查询 | 不签发权限，不执行操作 |
| 查询中间表示 Query IR | 表达类型化查询步骤 | 不授予访问权限 |
| 策略 Policy | 核验主体、资源及字段权限 | 不信任客户端过滤条件 |
| 读取适配器 Read adapter | 在数据源端核验权限并读取允许的数据 | 不扩大授权 |

## 1. 产品决策及取舍

PAP（Personal Agent Platform）是单用户、本地优先、可独立自托管的个人 Agent 平台。Runtime 负责任务生命周期，Gateway 负责能力授权与路由，Rune 提供人机工作台。Memory、Evidence 和 Personal Environment 按既定阶段扩展。先验证单 Agent 的可靠执行，再评估多 Agent 与多设备。Query Runtime 仅为可选研究方向，现有固定读取保持为基线。

Operlith 是独立产品。PAP 不依赖其代码、数据、配置、凭据、存储、运行时、协议、安装或发布。PAP 不建立联合开发或联合版本计划，不启用 Operlith Provider。此前撤回的 Ramag 路线不恢复。

PromQL 的资源选择和 KQL 的阅读顺序可作为交互研究参考。PAP 不承诺兼容这些语言。现有 SQLite 保存可信记录，并提供固定参数读取。PAP 不建设通用 SQL 引擎，不接受 SQL 字符串，也不默认引入外部查询引擎或存储。复杂查询缺少需求证据时继续使用现有接口。

## 2. 固定源码与当前证据

源码基线为 [dff27ab14197ee19c873c4f5f4235605394b3dee](https://github.com/bruceblink/personal-agent-platform/commit/dff27ab14197ee19c873c4f5f4235605394b3dee)。以下链接指向该提交。源码审查与运行测试分别记录。

[gateway.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-runtime/src/gateway.rs#L13-L60) 提供 S3 固定合成 TasksList/SystemMetrics，任务最多 3，提供器输出 1024 字节。它不提供生产资源目录或真实指标。
[policy.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-domain/src/policy.rs#L297-L409) 负责现有 Policy 的签发、消费与复核。查询不得建立旁路或放宽 SyntheticRead。
- [SQLite 存储](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-storage/src/lib.rs#L186-L335) 和 [只读打开接口](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-storage/src/opening.rs#L244-L358) 提供 Task 详情、事件游标与 Outbox 有界读取。更新经事务完成。当前没有通用资源枚举或用户 SQL 接口。
- [historical.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/apps/desktop/src/historical.rs#L14-L19) 与 [Rune lib.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/apps/desktop/rune-du0/src/lib.rs#L1-L14)：64 MiB、128 条每页、显式独立历史快照；history 功能默认关闭。单票据与合成适配器不等于真实后台历史读取。
[PR #90](https://github.com/bruceblink/personal-agent-platform/pull/90) 已合并。源码核对基于上述提交。分平台 CI 和本机验证结果见 [主线开发计划](DEVELOPMENT_PLAN.md)。
候选结果包含 schema_version、request_id、source_kind、source_revision、observed_at、authorization_scope、columns、rows、complete、next_cursor、freshness、warnings、usage、evidence_ref。authorization_scope 只保留非秘密摘要。分别表示空结果、未知、陈旧、拒绝、未支持、限额、取消和失败。截断结果不能报告为完整统计。超预算时不生成虚假的精确值。审计只保留必要的查询摘要、版本、主体、耗时、计数和终止原因。错误不泄露不可见资源。
## 3. 候选架构与数据职责

下图只描述立项后需要验证的请求路径。现有固定读取继续作为默认路径。

```mermaid
flowchart TB
    C[CLI 或 Rune] -->|查询请求| M[Manager]
    M -->|主体与查询| S[读取适配器]
    S -->|权限核验| P[Policy]
    P -->|允许范围或拒绝| S
    S -->|已授权数据| Q[候选查询执行器]
    Q -->|有界结果| M
    M -->|结果或拒绝| C
```

若研究证明有价值，可在模块化单体内增加逻辑组件。实际需要时再创建 crate。禁用候选功能时不启动查询后台任务，不启用 MCP 传输，不增加采集。Runtime、Manager 和 pap-storage 保留现有状态与事件职责。查询不改变生命周期、不领取任务、不写数据库、不触发动作。Rune 不在 UI 线程执行阻塞读取。真实在线来源须等待 S5 和对应授权读取能力。Memory 与 Evidence 各自保留来源、版本、保留策略和访问控制。

候选资源描述包括类型、版本、字段、时间和来源。可先研究 Agent、Task、Tool、Evidence 元数据。当前没有完整真实枚举接口，优先复用已验证的 Task/Event 固定读取。可信代码登记字段类型、可过滤和聚合字段、单位、来源、安全域及能力 ID。目录和结果行都需授权。未知类型、字段和版本明确拒绝。计数只基于主体可见的数据。

## 4. 候选查询接口

若立项，QR1/QR2 可验证结构化 QuerySpec 与 Query IR，包括 Scan、Filter、Project、Limit、Sort、TopK 和基础 Aggregate。后续才评估结构化 MCP 与文本语法。AQL 仅为研究代称。以下示例不可直接调用。

```text
tasks{state="queued"} | count by (state)
events{kind="task_completed"} | limit 20
```

候选语义一次只处理一种资源。支持已登记字段的等值选择、字段选择、稳定排序、limit 和计数。时间范围仅适用于具有明确时间字段的事件，使用 UTC 半开区间。没有时序来源时不提供 range/rate。首期不支持任意连接、子查询、递归、自定义函数、正则、外部 URI、文件路径或 SQL/Shell。缺少可靠枚举接口时拒绝查询。

候选读取采用有界批次。排序中间状态计入预算，TopK 可研究有界堆。读取适配器先核验主体、安全域、资源行和字段权限，再过滤、排序、聚合并生成输出。拒绝时不返回不可见数据。客户端提供的角色、资源 ID、过滤条件和游标不能授予权限。读取和交付前复核撤销、版本与来源。游标绑定查询、来源版本、权限范围及有效期。无法取得一致版本时返回明确错误，不拼接不同代次。异步调用不保证 CPU 或内存隔离。

结果信封候选：schema_version、request_id、source_kind、source_revision、observed_at、authorization_scope（非秘密摘要）、columns、rows、complete、next_cursor、freshness、warnings、usage、evidence_ref。空结果、未知、陈旧、权限拒绝、未支持、限额、取消和失败分别表示。截断或权限受限不能被报告为完整统计；聚合超预算时不伪造精确值。脱敏后的证据仅保留查询摘要、版本、主体、耗时、扫描/输出计数及终止原因，避免记录敏感原始值。错误不泄露不可见资源。

只读查询仍需限制资源和出站。默认拒绝外部调用、跨域合并和出站，不浏览主机文件或扫描网络。MCP 只在后续条件满足时评估结构化目录和查询入口。协议不能代替身份、Policy 或提供器权限。人和 Agent 可共享查询语义，但分别核验主体、配额和审计记录。查询结果中的文字不能触发操作。

## 5. 性能与有界执行

[前置概念验证](QUERY-FEASIBILITY-ASSESSMENT.md) 只验证合成数据分组、结果一致和非法请求拒绝。实验中的域来自测试传参，不能证明 PAP Policy 生效。该实验不等于 QR0 完整研究，也不证明 Rust 或生产性能。

优先使用现有固定读取、索引或有界快照。无证据时不增加长驻线程、后台采集、历史库或跨进程调用。使用同一合成数据比较类型化查询与现有固定接口。

以下数值仅供未来实验讨论。输入 4 KiB、32 个筛选节点、每页 128 行、扫描 10,000 条、输出 256 KiB、并发 2、等待队列 8、时限 250 ms。现有提供器约束更紧时使用更紧的限制。取消须传播到读取端并确认任务结束，之后才释放名额。无法有界停止的调用不得接入。超限或权限拒绝时不回退到无界读取。

未来若获授权，在固定 Rust、构建模式、硬件和同等数据下比较直接读取与候选查询。记录冷热 P50/P95/P99、CPU、峰值内存、扫描和输出字节、拒绝、取消及实际回收。原数值预算仅供研究，不构成服务承诺。阈值需依据实测和明确决策确定。原生界面另按 ADR 0010 验收。

## 6. 分阶段验收与回退

- QR0 是尚未启动的独立研究，需单独授权。先比较类型化查询与固定读取的实际需求、语义、资源开销和权限边界。可研究异构数据、算子、表达方式、运行隔离与合成 MCP。证据不足时保留现有接口。
- QR1 依赖有价值的 QR0 实测、Phase 1-S7 完整验收和明确立项决策。若获批准，再考虑最小资源模型、目录和只读合成数据。缺少枚举接口时明确不支持。
- QR2 以 QR1 验收为前提。若获批准，再验证有界 Query IR、非法输入、撤销、游标、资源及字段权限、取消回收和固定接口对照。
- QR3 以 QR2 和 Phase 2 Gateway/MCP 身份与策略验收为前提。若获批准，再验证合成结构化查询、来源、审计、限额和断开处理。真实个人能力与出站须单独授权。
- QR4 以 QR3 通过为前提。仅在语法收益、等价性及性能证据充分时评估文本入口。名称和兼容承诺另行决定。
- QR5 以 QR2 和 Phase 3/6 对应验收为前提，历史读取还依赖 DU2。按实际需求评估历史事件、指标与证据查询。Rune 查询交互须等待 Manager、DU3 和 D4 对应验收。
- QR6 以 QR3、相关 Phase 2/4/5/7 验收和独立需求评审为前提。外部来源、多设备和独立引擎须单独评估与授权。默认禁用跨域、生产账户和出站访问，不建立跨产品依赖。

上述编号仅说明可能的依赖顺序，尚未排期。每项须记录提交、工具链、平台、测试数据、命令、结果和回退条件。回退时关闭新入口，恢复现有固定读取，保留数据库和历史记录。S4-B、DU2、D4 与发布要求保持不变。

## 7. 证据与决策限制

本文依据固定仓库源码与合成实验。QR0–QR6 和 AQL 为研究代称，语法、预算及阶段范围均需实测和独立决策。当前未授权 QR0，也未启动产品实现。
