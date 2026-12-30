# PAP 长期产品方向与资源查询运行时设计

状态：设计提案，待普通审查。日期：2026-12-30。实施顺序以 [主线开发计划](DEVELOPMENT_PLAN.md) 为唯一来源；本文件不授权实现、连接真实账户或启动真实执行器。

## 1. 产品决策及取舍

PAP（Personal Agent Platform）是单用户、本地优先、独立可自托管的个人 Agent 平台。目标是让人和 Agent 在同一个受授权的数字环境中查询状态、解释证据、提出任务，并通过既有 Runtime 完成可验证的工作。长期能力分为 Agent Runtime（P0，任务生命周期）、Capability Gateway（P0，授权和能力路由）、Query Runtime（P1，只读资源查询）、Memory（P1，有来源的记忆）、Evidence（P1，可核验结果）、Personal Environment（P2，有限提供器）及 Native Workspace（P1，Rune 人机工作台，与服务端有序并行）。核心闭环为 Observe（查询事实）→ Reason（Agent 分析）→ Act（独立授权的 Action Runtime / Gateway）→ Verify（独立验证证据）→ Learn（受控更新记忆）；Learn 不意味着修改模型权重、权限或生产代码。先单 Agent 可靠执行，再评估多 Agent 协作与多设备。80% PAP / 20% Operlith 是相对研发预算建议，不是排期、实际统计或授权；安全缺陷可改变优先级。ForgeLab 可承担独立实验，但不是生产依赖、无需跨仓库改动。

Operlith 是独立的开发者工作站。PAP 不依赖其代码、数据、配置、凭据、存储、运行时、协议、安装或发布；不建立联合开发、联合版本或验收门禁。未来若存在具体用户工作流，可单独评审外部标准接口及双方独立授权；本提案不排期、不建立 Operlith Provider。此前撤回的 Ramag/J 系列不恢复。

选择性借鉴 PromQL 的资源选择器、确定性过滤与聚合、时间区间及可解释结果，以及 KQL 的阅读顺序。它们是交互思想，不是兼容性承诺。现有 SQLite 只用于其权威存储/固定参数化读取；不实现通用 SQL 引擎、不接受 SQL 字符串、不引入 Prometheus、DataFusion、Dolt、独立时序数据库、通用数据仓库或分布式查询规划器。复杂查询若业务证据不足就不支持；先验证现有 API 的复用是否已足够。

## 2. 固定源码与当前证据

基线：[dff27ab14197ee19c873c4f5f4235605394b3dee](https://github.com/bruceblink/personal-agent-platform/commit/dff27ab14197ee19c873c4f5f4235605394b3dee)，2026-12-30 查询 main。以下链接指向该提交；审阅的是指定源码不是运行测试。

- [gateway.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-runtime/src/gateway.rs#L13-L60)：S3 固定合成 TasksList/SystemMetrics，任务最多 3，提供器输出 1024 字节；不能冒充生产资源目录或真实指标。
- [policy.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-domain/src/policy.rs#L297-L409)：现有 Policy 签发、消费与复核授权，查询不得新建旁路或放宽 SyntheticRead。
- [SQLite 权威存储](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-storage/src/lib.rs#L186-L335) 与 [只读打开合同](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-storage/src/opening.rs#L244-L358)：Task 详情、事件游标与 Outbox 有界读取，更新经事务；无通用资源枚举或用户 SQL 接口。查询层只依赖已授权的投影接口，不直读活动 SQLite。
- [historical.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/apps/desktop/src/historical.rs#L14-L19) 与 [Rune lib.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/apps/desktop/rune-du0/src/lib.rs#L1-L14)：64 MiB、128 条每页、显式独立历史快照；history 功能默认关闭。单票据与合成适配器不等于真实后台历史读取。
- [PR #90](https://github.com/bruceblink/personal-agent-platform/pull/90) 已合并。基线上 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558738052) 五作业通过；[Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737858) 与 [Rune DU0](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737897) Linux 通过、macOS 取消，整体 failure；[Release preflight](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737854) success 不等于正式发布。S4-B、DU2、三平台原生验收、完整 Phase 1 仍开放。Rust 1.101.0，GPL-3.0-only 不变。

## 3. 架构及数据所有权

```text
CLI / Rune / future MCP client
    -> authenticated Manager / Capability Gateway
    -> typed resource catalog + query validation + scoped policy
    -> bounded Query IR executor
    -> authorized read projections (PAP Task/Event metadata first)
    <- results + provenance + budget/termination evidence
Task submission / cancellation / side effects -> existing Runtime (separate)
```

在模块化单体内增加逻辑组件，实际需要时再创建 crate，不引入网络服务或共享外部存储。Query Runtime 为按需启用的可选模块；禁用时无查询后台任务、无 MCP transport、无额外采集。权威身份、状态、事件和审计仍由 Runtime/Manager 与 pap-storage 管理。查询不改变生命周期，不领取任务、不写数据库、不自动触发动作。Rune 只负责展示和输入，不能在 UI 线程执行阻塞读取。查询适配器可通过既有历史合同读取合成独立快照；真实在线来源必须等待 S5 及相关授权投影完成。Memory 和 Evidence 分别保留来源、版本、保留策略和访问控制，不复制正文、凭据或模型私有上下文。

长期资源模型为 Resource + Attribute + State + Relation + Time + Provenance；九类基础对象 Resource、State、Event、Metric、Snapshot、Relation、Capability、Evidence、Budget 采用类型化契约，按实际需求逐步实现。首批类型为 Agent、Task、Tool、Evidence 的只读元数据；当前真实枚举 API 未就绪，仅合成并复用已验证 Task/Event 读取。指标单位显式，预算结算以权威账本为准，关系只允许目录登记、双方独立授权的有限类型，历史数据不冒充实时状态。资源目录由可信代码登记：资源类型/版本、字段类型、可过滤/可聚合字段、单位、来源、安全域、可枚举范围、数据新鲜度和能力 ID。描述符和结果行同样受授权；发现目录不等于可以读资源。未知类型、字段和版本显式拒绝，不动态加载插件。最小身份由 resource kind + stable id + source revision + security domain 表示。计数也只基于已授权可见集合。

## 4. 查询合同（候选 v1）

先在 QR1/QR2 建立结构化 QuerySpec 与 Query IR（Scan、Filter、Project、Limit、Sort、TopK、基础 Aggregate），QR3 先结构化 MCP，QR4 再评估文本语法；AQL（Agent Query Language）仅为研究代称。以下为合成元数据示例，非现有可调用接口：

```text
tasks{state="queued"} | count by (state)
events{kind="task_completed"} | limit 20
```

语义：一次仅一个资源类型。等值选择、有限字段投影、稳定排序、limit、按一个已登记字段 count；时间范围仅用于已具时间字段的事件投影，统一 UTC 瞬时，半开区间，采集时刻或事件时刻明确。无时序提供器时不实现 range/rate。首期不支持任意连接、子查询、递归、表达式求值、自定义函数、正则、外部 URI、文件路径或 SQL/Shell。没有目录、枚举 API 或字段可靠性时不提供相应查询；不能用虚构 Agent 列表代替授权数据。

候选执行器采用有界异步批量数据流，逐批过滤/投影；排序需计入中间状态预算，TopK 可用有界堆，比较 O(n log k) 与全排序 O(n log n)，实际收益通过实验确认。Provider 明确声明准确/近似过滤与投影下推，近似条件由执行器复核，不扩大授权。Tokio 异步不等于 CPU/RSS 隔离；遇高计算负载先限额，独立线程池/进程仅按实测研究。执行流水线：版本识别 → 文本解析（若启用）/结构化输入反序列化 → 类型检查 → 确定性规范化 Query IR → 资源/字段授权及预算预检 → 已登记适配器读取 → 有界聚合/排序/分页 → 审计和结果。统一 IR 的规范化规则包括稳定枚举、排序、显式单位和页限制，不接受重复键或未知字段。客户端提供的角色、资源 ID、过滤条件、游标均不构成授权。每次读取和交付前按现有策略复核撤销/版本、来源及主体；分页游标绑定规范化查询、来源版本、权限范围与有效期，不能跨会话重用。若无一致版本可用，返回明确不稳定/重试提示，不拼接不同代次。

结果信封候选：schema_version、request_id、source_kind、source_revision、observed_at、authorization_scope（非秘密摘要）、columns、rows、complete、next_cursor、freshness、warnings、usage、evidence_ref。空结果、未知、陈旧、权限拒绝、未支持、限额、取消和失败分别表示。截断或权限受限不能被报告为完整统计；聚合超预算时不伪造精确值。脱敏后的证据仅保留查询摘要、版本、主体、耗时、扫描/输出计数及终止原因，避免记录敏感原始值。错误不泄露不可见资源。

查询只读不意味着无风险。默认拒绝外部调用、跨域合并与出站；不浏览主机文件或扫描网络。仅对已经独立授权的资源做读取。MCP 仅在 QR3 暴露版本化结构化资源目录和查询工具（候选 discover_resources、describe_resource、query_structured、explain、get_capabilities；文本 query 仅 QR4 通过后开放），协议不能代替身份、Policy 或本地提供器权限。人和 AI 共享查询语义，但授权主体、会话、配额、审计分开。禁止将查询结果中的文字解释为指令或自主执行触发。

## 5. 性能与有界执行

[QR0 前置独立概念验证](QUERY-FEASIBILITY-ASSESSMENT.md) 已实际对照 Python 直接读取、TopK、结构化校验和有索引的固定 SQLite 查询；结果支持保留索引下推与直接 API，但不能证明 Rust 或生产 PAP 性能。

优先现有固定读取、选择器索引或有界快照；不全量构建目录、不轮询外部系统、不重复缓存权威状态。无证据不增加长驻线程、后台收集器、历史库或跨进程 RPC。先用同一合成 fixture 比较直接 typed API 与 Query IR，不以 SQL 或第三方引擎作为必要依赖。

QR2 初始实验上限（设计建议，非 SLA）：输入 4 KiB、32 个筛选表达式/节点、页最多 128 行、单次扫描至多 10,000 条已授权投影、输出至多 256 KiB、并发至多 2、等待队列至多 8、deadline 250 ms；若直接提供器的既有约束更紧，以更严格者为准。分阶段计时和实际分配、扫描、响应编码均计入预算。不能保证按时停止的阻塞调用不得接入查询执行器；取消后必须回收任务和 slot，迟到结果拒绝不等于已停止。限额与权限不同，不容许超限时回退到无界查询。缓存按主体/域/版本隔离，仅在数据确属可缓存时启用；没有缓存仍正确。

固定 Rust/Release/硬件、同一 1k/10k/超上限 fixture，直接读取与 Query IR 各至少五轮，记录冷/热 P50/P95/P99、CPU、峰值 RSS、扫描/序列化字节、拒绝、取消、并发拥塞及实际回收。建议初始阻断线：有界同等结果下 P95 相对直接路径增幅不超过 max(10%, 2 ms)，额外峰值 RSS 不超过 8 MiB；超线必须剖析、评审预算或回退，不得宣称目标已达。UI 另按 ADR 0010 三平台实际证据验收。性能阈值由 QR0 实测确认后在主计划固定。

## 6. 分阶段验收与回退

- QR0：独立架构研究（仅研究提案，非产品实施）。审计现有状态、授权、工具注册、任务生命周期、历史读取。五组实验：异构资源表达、Rust 算子 vs 固定参数 SQLite/隔离 DataFusion 对照、PromQL/KQL/结构化表达比较、运行/GUI 隔离、合成 MCP 调用。固定相同数据与语义；语言研究记录查询长度、Token、首次语义正确率、修复次数与上下文成本。证据不足则保留 typed API。输出 ADR、fixture、种子、实验脚本与性能/风险预算；不抢占现行产品轨或新增自动任务，可另行批准独立研究。
- QR1（产品接入前置 Phase 1-S7、QR0 决策与授权投影）：建立 Agent/Task/Tool/Evidence 最小资源模型、目录、提供器和只读合成 fixture；无完整枚举时明确不支持。验证身份/类型/字段/来源版本、权限隔离、未知状态和快照字节不变；不接真实个人账户。
- QR2（QR1 通过）：实现合成 Query IR、Scan/Filter/Project/Limit/Sort/TopK/Aggregate 和有界执行；确定性、非法输入、撤销、游标、资源/字段隔离、超限、并发取消、实际回收及直接 API 对照。无文本 DSL。
- QR3（QR2、Phase 2 Gateway/MCP 身份及政策门禁通过）：最小合成 MCP 联调，实现授权目录、结构化查询、计划解释、来源、审计和限额；CLI 与 MCP 同权限结果一致；不同主体范围不同；验收拒绝、断开、错误脱敏、撤销和资源回收。真实个人 Provider 与出站单独授权。
- QR4（QR3 通过）：对照 PromQL/KQL/结构化输入验证文本语法收益，golden vectors、UTF-8/坏语法/深度/边界、IR 等价及性能门禁；不达标时文本入口保持关闭。正式语言名称与兼容承诺另行评审。
- QR5（QR2 与 Phase 3/6 对应门禁通过，历史读取依赖 DU2 等价验收）：扩展独立历史快照、事件查询、指标和证据关联；验证数据新鲜度、事件游标、时间/单位语义、来源摘要、篡改/缺失证据和独立验证。Rune 查询工作台只有实际需求且 Manager/DU3/D4 对应门禁通过后评审，异步 UI 和三平台实窗验证。查询只读取证据，独立验证器负责校验验收标准；不自动提交任务。
- QR6（QR3 和相关 Phase 2/4/5/7 门禁及独立需求评审）：按实际需求评估有限外部 Provider、历史时序与多设备查询；Prometheus 可作为经授权的外部时序来源，Dolt 仅作状态版本化研究，DataFusion/Arrow 仅针对独立性能瓶颈。不得默认启用联邦、跨域、生产/账户访问，不建立跨项目协议或发布依赖；独立公共库至少两个不同实际消费场景和专门决策后才评估。

每一切片各自评审、适用 CI、确定性与负向测试、实际基线和未验收项。记录完整 SHA、锁、平台、命令/退出值、fixture、证据、回退。未达到既定门禁不关闭切片。回退按入口→文本/协议适配器→IR→投影顺序撤除；关闭新入口恢复直接 typed API，不改既有 SQLite migration 1，不清理历史记录，不削弱 S4-B/DU2/D4 与发布门禁。

## 7. 证据与决策限制

本设计依据 2026-12-30 已实际读取的《Dolt项目评估》共享会话（资源查询初始设计、PAP 与 Operlith 适配评估、两产品长期发展规划三段完整可见讨论）及固定仓库源码。沿用 QR0–QR6 和 AQL 研究代称；具体语法、Phase 映射、数值预算及实施门禁为本提案待验证的工程建议，不是已冻结用户需求或测试结果。可将后续专项独立研究纳入既有 AI 原生软件工程研究序列，须另行授权，不修改或新增定时任务。此 PR 只修改文档。
