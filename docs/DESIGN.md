# Personal Agent Platform — 产品与系统架构设计

- 版本：v0.1
- 日期：2026-12-01
- 状态：初始设计草案，不是已实现功能清单。
- 正式项目名称：Personal Agent Platform（PAP），由项目所有者于 2026-12-03 确认。此决定不代表完成商标清查或注册。

## 查询相关术语与职责

| 名称 | 负责 | 不负责 |
| --- | --- | --- |
| 固定读取 Fixed read | 通过现有类型化接口读取限定数据 | 不提供任意查询 |
| 查询运行时 Query Runtime | 候选的有界只读查询 | 不签发权限，不执行操作 |
| 策略 Policy | 核验主体和能力权限 | 不由查询条件替代 |
| 管理服务 Manager | 协调服务请求和持久记录 | 不直接运行执行器 |

## 1. 产品战略

### 1.1 愿景

构建一个可自托管、长期运行、具有个人数字环境感知能力、可以跨设备完成真实工作且始终受用户控制的 Agent 平台。用户拥有具有持久身份、职责、权限和记忆的 AI 团队；Agent 感知数据和事件，根据用户目标决策，通过授权工具执行并返回可验证结果。用户可以观察、取消、审批和接管。

SuperBot 是 Agent Runtime 的主要参考。岛仔（xiaotang-daozai）的邮件、日历、待办、AI 额度、系统监控、媒体与设备等功能将作为 Agent 可访问的能力，而不是仅作为桌面组件。Computer Use 是长期核心能力，用于经授权操作缺少结构化接口的应用。产品不局限于灵动岛、桌面宠物或聊天界面。

```mermaid
flowchart LR
    E[环境数据和事件] --> P[感知]
    P --> D[Agent 决策]
    D --> G[权限与审批]
    G --> X[工具与设备执行]
    X --> V[结果核验与反馈]
    V --> P
    U[用户目标与监督] --> D
    U --> G
```

### 1.2 用户与产品边界

| 阶段 | 目标用户 | 主要价值 |
| --- | --- | --- |
| 1 | 开发者与技术人员 | 工作准备报告、研发任务、AI 用量与系统资源 |
| 2 | 个人生产力用户 | 邮件、日历、待办与个人事务 |
| 3 | 办公人员 | 文档、报表、受控办公系统与远程任务 |
| 4 | 小型团队 | 共享工作流与协作，后续评估 |

首期面向单用户、自托管场景，不建设多租户 SaaS。PAP 独立开发、部署和发布，不依赖外部产品的源码、运行时或内部协议；没有当前外部产品集成计划。

2026-12-29 所有者决策：结束与 Ramag 的联合开发及 Worker 集成路线。PAP 保持独立产品，当前开发计划不含该产品的 provider、worker adapter、跨仓库协议或联合验收；旧设计仅作历史记录，已在 [ADR 0009](adr/0009-ramag-desktop-worker-integration.md) 标记撤回。未来外部集成须另行形成产品决策并完成独立安全审查。

不属于首期的范围：自研大模型推理循环、任意远程 Shell、提权、无人监督高风险写操作、真实企业生产自动化、插件市场、复杂微服务集群、Kubernetes、独立向量数据库。远程办公必须获得设备所有者、用户及组织的适当授权。

## 2. 总体架构

采用 Control Plane、Capability Plane 与 Execution Plane 三平面逻辑模型。先采用模块化单体与受限本地 Worker，后续独立部署远程 Worker。逻辑分层不等于必须拆分微服务。

```mermaid
flowchart TB
    U[Desktop / Web / Mobile / CLI] --> API[Authenticated API]
    subgraph CP[Control Plane]
        M[Manager]
        R[Agent Runtime / Registry / Scheduler]
        E[Event Engine / Memory / Worker Registry]
        M --> R
        M --> E
        E --> R
        DB[(SQLite / Journal / Outbox)]
        M --> DB
    end
    API --> M
    R --> H[Harness Adapter]
    H --> G[Policy and Capability Gateway]
    subgraph CAP[Capability Plane]
        P[Personal Capability Providers]
        C[Computer Use Adapters]
    end
    G --> P
    G --> C
    P --> T[Local Dispatch / Authenticated Transport]
    C --> T
    subgraph EXEC[Execution Plane]
        W[Worker Local Policy]
        L[Local APIs / Application Session / Sandbox]
        W --> L
    end
    T --> W
    W --> M
```

- Control Plane：持久身份、会话、任务生命周期、调度、事件、记忆、授权策略和设备管理。
- Capability Plane：工具契约、能力注册、输入输出校验、授权、提供器、采集与缓存。提供器可在 Manager 或 Worker 运行，实际位置由数据驻留和能力要求决定。
- Execution Plane：实际执行 Harness、结构化工具、浏览器与桌面操作；Worker 独立复核本地策略。
- Presentation：负责交互、观察、审批、人工接管与状态同步。客户端关闭后，远程已授权任务可以继续。

控制消息、任务内容、产物与屏幕流分别约束认证、授权、传输大小、生命周期和数据安全域。连接建立不表示授权任意数据传输。

## 3. Agent Runtime

### 3.1 领域模型

| 实体 | 定义 |
| --- | --- |
| Agent | 具有持久身份、职责、记忆范围、Harness、工具授权和预算的逻辑执行单元 |
| Session | 一个 Harness 会话；与 Agent 持久身份分离 |
| Task | 用户、定时器或事件提交的逻辑任务 |
| Run | Task 的一次实际执行尝试 |
| Action | Run 中的具体工具调用或外部副作用 |
| Worker | 具有独立身份、平台、能力、资源和安全域的执行节点 |
| Routine | 按时间或事件触发的授权自动化配置 |
| Artifact | 带有来源、权限、校验摘要和生命周期的任务产物 |

建议接口（均为设计示意，尚未实现）：

```rust
pub struct AgentSpec {
    pub id: AgentId,
    pub name: String,
    pub description: String,
    pub role: AgentRole,
    pub harness: HarnessConfig,
    pub memory_scope: MemoryScope,
    pub allowed_capabilities: Vec<CapabilityId>,
    pub execution_policy: ExecutionPolicy,
    pub budget: AgentBudget,
}
```

Personal、Developer、Research、Office、System 作为角色模板。角色不是权限授予。Agent 执行进程退出后，身份、记忆及任务记录应保留。每 Agent 默认一个活动 Run，另外设置全局并发、队列、时长、结果字节与模型成本预算。

多 Agent 委派保留父任务关联、授权交集、共享预算与截止时间；限制深度、并行数并检测循环。跨 Agent 调用不能扩大权限。

### 3.2 Harness Adapter

采用 Harness Agnostic 设计。Runtime 管理状态、策略、调度与恢复；Harness 负责模型推理循环、会话和上下文。优先验证 Codex App Server，Codex CLI 用于受限的非交互任务；Claude Code、Pi Agent 为后续适配候选。不假定不同 Harness 都支持暂停、恢复或审批。

```rust
#[async_trait]
pub trait AgentHarness: Send + Sync {
    fn capabilities(&self) -> HarnessCapabilities;
    async fn start_session(&self, config: SessionConfig)
        -> Result<SessionHandle>;
    async fn resume_session(&self, id: &SessionId)
        -> Result<SessionHandle>;
    async fn submit(&self, session: &SessionHandle, input: AgentInput)
        -> Result<RunHandle>;
    async fn cancel(&self, run: &RunHandle) -> Result<()>;
}
```

完整契约还需事件订阅、审批响应、心跳和关闭。将 session、run、text、tool request/result、approval、error 与 terminal outcome 规范化为结构化事件。版本固定后通过契约测试验证真实协议与错误语义。没有可强制执行的隔离和权限机制时，拒绝涉及敏感数据或高风险操作的真实任务。

取消传播至实际执行器；不能只取消 UI 或 RPC 等待。回收进程树、文件句柄和资源，并核验取消后是否仍存在副作用。

## 4. Personal Capability Providers

### 4.1 能力域

| 能力域 | 典型操作 | 优先级 |
| --- | --- | --- |
| Tasks | 查询待办、期限和状态，后续受控创建与完成 | P0 |
| System | CPU、内存、磁盘、网络 | P0 |
| Calendar | 日程、空闲时间，后续受控修改 | P0 |
| AI Quota | 额度、余额、重置时间 | P0 |
| Mail | 查询、分类、草稿、经审批发送 | P1 |
| Files | 经授权发现、读取和整理文件 | P1 |
| Documents | Word、Excel、PDF 与报表 | P1 |
| Notifications | 经授权通知与重要事件 | P1 |
| Browser | 受控网页查询与操作 | P1 |
| Devices | 蓝牙、USB、设备电量 | P2 |
| Media | 播放状态和经授权控制 | P2 |
| Clipboard | 经授权临时上下文，默认关闭 | P2 |
| Weather | 天气和日程关联 | P2 |
| Desktop | 原生控件与视觉操作 | P2 |

P0 是早期研究优先项。Phase 1 只接入 Tasks 和 System 只读能力；Calendar 与真实 AI Quota 查询在 Phase 2 加入。其他能力逐步实现。AI 额度区分未知、限流、登录过期、无限和真实零额度；不得通过不受支持的私有登录接口绕过权限或服务条款。

### 4.2 Provider 契约

```rust
#[async_trait]
pub trait CapabilityProvider: Send + Sync {
    fn descriptor(&self) -> ProviderDescriptor;
    async fn health(&self) -> Result<ProviderHealth>;
    async fn invoke(
        &self,
        context: AuthorizedContext,
        request: CapabilityRequest,
    ) -> Result<CapabilityResult>;
}
```

Descriptor 声明稳定 ID、版本、平台、能力、输入输出 schema、风险、读写执行权限、资源范围、超时、结果大小、取消、幂等和事件支持、安全域及可用节点。AuthorizedContext 由可信授权层生成，不能由模型自行伪造；Provider 验证其当前有效性。

典型工具：calendar.list_events、calendar.find_free_slots、calendar.create_event、mail.list_unread、mail.draft_reply、mail.send、tasks.list、system.get_metrics、quota.get_usage。读取和写入是不同权限。每个工具必须验证目标账号、资源和参数。

优先研究岛仔的采集、独立后台队列、请求合并、退避、缓存、旧结果代次过滤、陈旧标记和响应上限。可复用纯业务逻辑；Win32/WinRT 专有模块通过平台接口重新适配，不引入其 GUI 作为核心依赖。

### 4.3 Capability Gateway 与 MCP

MCP Adapter 将不同 Harness 的工具调用交给统一 Capability Gateway，内部保留 Rust 业务接口。MCP 是工具协议，不是内部业务架构、授权系统或沙箱。

调用流程：身份与安全域验证 → 能力版本和参数校验 → 资源/预算检查 → 风险决策与必要审批 → Worker 本地策略复核 → 执行 → 核验及审计。拒绝必须无外部副作用。不能经直接 Shell、文件、浏览器或网络接口绕过 Gateway。

### 4.4 资源查询方向

现有固定读取是基线。Query Runtime 是 Capability Plane 中待研究的只读方向。先比较类型化查询与固定读取的用户收益和开销。若后续立项，须在查询源端核验主体及行、字段权限，再排序、聚合和生成输出。查询不执行操作，也不改变 Policy。CLI、Rune 与未来 MCP 的一致语义需要分别验证。PAP 不构建通用 SQL 引擎，不默认采集外部系统或引入新的存储引擎。Operlith 保持独立，不建立跨产品依赖。

详见 [资源查询运行时设计](RESOURCE-QUERY-DESIGN.md) 与 [ADR 0011](adr/0011-resource-query-runtime.md)。实际排期、前置、验收与回退以主线计划为准。

## 5. Event Engine 与 Routine

事件是结构化事实，不是高权限指令。事件包含 event_id、source、type、schema_version、occurred_at、received_at、security_domain、correlation_id、causation_id、dedup_key 和有界 payload。

示例：mail.received、calendar.event_upcoming、task.deadline_approaching、system.disk_space_low、quota.threshold_reached、device.battery_low、worker.disconnected、agent.run_completed、approval.requested。

处理顺序：Provider 采集 → 持久化事件日志 → 订阅/规则匹配 → 确定性过滤、去重、冷却与限流 → 准入 → 原子创建 Task 和 Outbox → 执行。不能对每个高频指标采样调用模型。设置触发预算、循环抑制、迟到事件处理和失败退避；敏感原始内容默认留在来源安全域。

Routine 支持用户、时间和事件触发。定义时区、Cron、错过调度处理、最大并发、窗口、目标 Agent、能力需求、预算及授权。触发记录和任务入队使用同一事务。默认不补跑可能产生未核验副作用的错过任务。

配置示意（不可直接运行）：

```yaml
id: daily-office-summary
agent: office-agent
trigger:
  type: cron
  expression: "30 17 * * 1-5"
  timezone: Asia/Shanghai
conditions:
  worker_online: true
task:
  instruction: 整理今日工作事项并生成日报草稿
  required_capabilities:
    - calendar.read
    - mail.read
    - documents.create_draft
policy:
  external_send: require_approval
  max_concurrent_runs: 1
  catch_up: latest
```

创建 Routine 不表示永久授予任意操作权限。每次执行前重新检查授权和目标安全域。

## 6. Distributed Worker

### 6.1 部署

| 模式 | 说明 |
| --- | --- |
| Local | 本机 Manager 和受限本地 Worker；设备休眠或关机后不保证执行 |
| Remote | Manager/Cloud Worker 在授权 Linux 环境持续运行，客户端可断开 |
| Hybrid | 后续按能力、安全域和资源选择 Home、Office、Cloud Worker |

```mermaid
flowchart TB
    U[Desktop / Mobile / CLI] --> M[Agent Manager]
    M <-->|Authenticated Tunnel| H[Home Worker / macOS]
    M <-->|Authenticated Tunnel| O[Office Worker / Windows]
    M <-->|Authenticated Tunnel| C[Cloud Worker / Linux]
```

Worker 主动连接 Manager，无需直接暴露办公电脑入站端口。建议验证 gRPC 双向流与 mTLS；代理兼容性不足时再研究 WebSocket 回退。参考 Arcane 的主动隧道、能力协商、就绪检测和指数退避。首期单 Manager，不承诺集群高可用。

Worker 是 PAP 架构中的通用执行角色。当前没有外部 Worker 产品适配或跨项目协议合同；未来若启动外部集成，必须先单独审查身份、授权、资源边界和结果出站规则。配对、mTLS 与节点身份只证明通信主体，不授予资源操作或结果出站权限。PAP 的全局授权与执行端本地授权同时成立才可执行，失败关闭。

### 6.2 设备身份与协议

配对由设备用户或企业管理方在可信环境确认；每设备独立证书和身份，支持轮换、撤销、重连与协议版本协商。不共享永久 Token，私钥和管理凭据不交给 Agent。

```rust
pub struct WorkerDescriptor {
    pub id: WorkerId,
    pub name: String,
    pub platform: Platform,
    pub capabilities: Vec<CapabilityId>,
    pub resources: ResourceCapacity,
    pub security_domain: SecurityDomain,
    pub protocol_version: u32,
}
```

任务协议包含版本、Task/Run/Action ID、序号、租约代次、期限、身份、大小限制与追踪 ID。Worker 维护有界本地日志和待确认结果，Manager 明确 ACK 及重传语义。不跨网络直接共享 SQLite 文件。

连接状态（Registered、Connecting、Online、Offline）、就绪状态（Ready、Degraded、Unavailable）与调度状态（Idle、Busy、Draining）分别建模。心跳正常不等于桌面可用。锁屏、注销或权限撤销应关闭相应能力，而非错误认定整机离线。

### 6.3 调度与租约

硬约束：安全域、授权、能力和版本、操作系统、资源准入、期限、数据驻留和必要的交互会话。软约束：负载、延迟、缓存位置与成本。优先本地合法数据源，避免不必要的跨域移动。

每 Run 使用执行租约和单调 fencing token，拒绝重复分发、延迟消息与旧租约。断线时 Worker 遵守租约失效和本地策略。对不能检查 fencing 的外部系统不承诺严格单次执行；租约过期后先核验副作用，再决定是否重试。

Office 属于独立安全域；个人 Manager 不默认获得企业文件、屏幕或登录会话。必要时部署企业批准的独立 Manager、Worker 和模型服务。

## 7. Computer Use

### 7.1 分层执行

默认按可验证性、成本和能力优先级选择 Native API/SDK、MCP/CLI、Browser Automation（DOM）、Accessibility Automation（控件树）、Vision Computer Use（截图与输入）。降级必须重新检查授权，不能通过换执行路径扩大权限。

| 平台 | 候选实现 |
| --- | --- |
| Windows | UI Automation、Win32、Office 受控 API |
| macOS | Accessibility API、ScreenCaptureKit、应用专用 API |
| Linux | AT-SPI、隔离虚拟桌面、浏览器自动化 |
| Browser | Playwright、CDP、agent-browser |

SuperBot 的 Xvfb、Openbox 和 voxl 是 Linux 虚拟桌面参考，不是安全隔离或 Windows 会话的直接替代。

PAP 保留隔离浏览器执行路径。任何原生桌面适配器和真实桌面输入能力都必须纳入 PAP 自身的阶段计划并通过对应平台安全验证；当前没有外部产品提供的桌面适配器或联合验收安排。

### 7.2 Office Worker

```mermaid
flowchart TB
    M[Authorized Manager] --> B[Background Service]
    B --> S[Session Worker]
    S --> G[Local Policy / Desktop Lease]
    G --> A[Office / Browser / Business Apps]
    U[Human Takeover / Emergency Stop] --> G
```

后台服务管理连接、任务与状态；交互 Session Worker 在授权用户会话中执行。Windows 服务与交互进程分离。macOS 屏幕与辅助功能权限由操作系统授予，不得以内部授权代替。检测锁屏、注销、焦点、目标窗口与权限变化；不绕过认证或锁屏。

单个交互桌面同时只有一个有效 Desktop Lease。输入网关逐次验证租约、目标应用、会话代次和操作范围。人工接管原子撤销输入权并丢弃排队输入；恢复前重新识别环境。支持 Observe、授权 Live View、Pause、Take Over、Resume、Emergency Stop。优先独立会话或虚拟机，不与用户同时争抢输入。

录屏默认关闭；截图、剪贴板、屏幕流、产物与模型输入遵守安全域及企业数据驻留策略。仅向有权观看的用户提供受控画面，不能默认跨域传输。

首个远程办公闭环使用隔离 Windows 环境和合成数据：查询测试日程和邮件 → 汇总 Excel → 生成 Word 日报草稿 → 用户审核。不自动发送，不访问真实办公系统。无法确认提交结果时停止并核验，不自动重复点击。

## 8. 可靠任务执行

Task、Run、Action 分别记录。Action 保存稳定 ID、目标、参数摘要、风险、审批、执行状态、结果与核验依据。

```mermaid
stateDiagram-v2
    [*] --> Created
    Created --> Queued
    Queued --> Scheduled
    Scheduled --> Running
    Queued --> Cancelled
    Scheduled --> Cancelled
    Running --> WaitingApproval
    WaitingApproval --> Running
    WaitingApproval --> Cancelled
    Running --> Suspended
    Suspended --> Running
    Suspended --> OutcomeUnknown
    Running --> Succeeded
    Running --> Failed
    Running --> Cancelling
    Cancelling --> Cancelled
    Cancelling --> OutcomeUnknown
    Running --> OutcomeUnknown
    OutcomeUnknown --> Succeeded: verified
    OutcomeUnknown --> Failed: verified
```

状态机以事务和版本检查保证合法转换；迟到消息不能回退终态。取消请求不是取消完成，超时不是副作用未发生，进程正常退出也不是业务成功。

可靠性机制：

| 机制 | 责任 |
| --- | --- |
| Durable Queue | 重启后恢复等待任务 |
| Execution Lease / fencing | 防止旧执行者继续获得权限 |
| Idempotency Key | 有条件抑制重复副作用 |
| Event Journal | 记录状态变化 |
| Transactional Outbox | 协调状态提交和事件投递 |
| Checkpoint | 保存可核验恢复点 |
| Retry Policy | 有限次数、截止时间、退避 |
| Cancellation | 传播取消并确认资源释放 |
| Reconciliation | 核验外部实际结果 |

至少一次投递是候选语义。任意 GUI 操作和外部副作用不承诺 exactly-once。只有可确认幂等或已核验未发生的操作才允许重试。结果未知进入 OutcomeUnknown 并等待对账。Checkpoint 恢复必须校验版本、环境、权限和副作用状态；不能假定 GUI 操作可重放。

服务重启恢复 queued 任务；对运行中任务与 Worker 日志核验。成功要有结构化工具结果、产物摘要或业务校验等证据。事件、队列和日志设置保留期限及大小预算。

## 9. 长期记忆

- Working Memory：当前任务临时上下文。
- Agent Memory：角色、经验、规则及可审查记录。
- User Memory：授权的用户偏好。
- Knowledge Store：文档和结构化知识。
- Execution History：操作、产物和验收证据。

首期 SQLite 维护索引与元数据，Markdown 保存可读记忆，受控文件目录保存产物。不默认引入向量数据库。记录来源、时间、版本、安全域和授权范围，支持更新、删除与有界检索。Agent 写入的记忆不自动提升为系统指令。不得保存密码、Cookie、API Key、验证码及私钥。个人记忆与办公室记忆不默认共享；明确模型数据流向。

## 10. 安全治理

从 Phase 0 起建立最小权限和隔离。SuperBot 当前部分 Harness 跳过审批或沙箱，Bot 共享 Linux 用户；不能直接继承为安全基线。

### 10.1 安全域与信任边界

Personal、Development、Office、Sandbox 独立约束身份、数据、文件、凭据、模型、记忆、事件与产物传输。个人授权不能代替组织政策。Office 数据不得默认发送到个人 VPS、个人设备或未经批准的模型服务。

默认拒绝；授权可撤销。Agent 与 Manager 使用不同凭据；通过细粒度能力令牌调用 Provider。禁止继承完整环境变量或用户权限。通过 OS 沙箱、进程身份及文件/网络白名单强制执行；条件不足时拒绝敏感任务。

### 10.2 风险与审批

| 等级 | 例子 | 默认策略 |
| --- | --- | --- |
| R0 | 公开或低敏系统指标 | 授权后自动 |
| R1 | 指定日历或邮件读取 | 明确账号和资源范围 |
| R2 | 指定目录创建草稿 | 受控写入及核验 |
| R3 | 发送邮件、提交表单 | 精确动作人工审批 |
| R4 | 删除或修改生产系统 | 严格限制，首期拒绝 |
| R5 | 绕过策略、非法提权 | 禁止 |

由可信策略根据工具、目标、参数和环境独立分级。审批绑定 approval_id、agent_id、task_id、run_id、action_id、capability、resource、arguments_digest、worker_id、安全域、策略版本、expires_at 与一次性标识。执行前复核；参数改变、过期、撤销或重复使用均拒绝。预览必须展示真实影响（收件人、正文、附件等），而非仅展示模型摘要。

### 10.3 威胁与凭据

不可信数据包括网页、邮件、文档、屏幕、插件结果和记忆。威胁覆盖提示注入、越权调用、Confused Deputy、SSRF、路径逃逸、凭据泄露、跨域外传、重放、重复副作用、资源耗尽与输入争抢。外部内容不能扩大权限。以独立策略和有界资源约束控制实际操作，不以提示词代替安全机制。

凭据候选：macOS Keychain、Windows Credential Manager/DPAPI、Linux Secret Service 或企业秘密管理服务。使用短期、最小作用域凭据；Provider 持有服务密钥，Agent 获得有界结果而非密钥。浏览器登录状态视为敏感凭据；不默认共享用户浏览器配置。日志不记录完整敏感正文、令牌、验证码或截图。

审计记录请求者、Agent、Run、Action、目标、策略判断、审批、Worker、时间、参数摘要、结果和证据索引。审计记录本身也受访问控制、留存与脱敏策略约束。

## 11. 技术基线与 Workspace

| 组件 | 候选选型 |
| --- | --- |
| 核心语言 | Rust |
| 桌面 GUI | Rune（迁移方向，旧 GPUI Kit 客户端暂时保留，见 ADR 0010） |
| Manager | Axum、Tokio |
| Worker RPC | Tonic/gRPC、rustls、mTLS |
| 对外 API | REST、SSE，断线后快照或游标恢复 |
| 数据库 | 当前 SQLite / rusqlite 0.43.0（bundled）；SQLx 与 PostgreSQL 为未来按需求评估候选 |
| 数据与配置 | Serde、TOML |
| 工具接口 | 内部 Capability 契约 + MCP |
| 可观测性 | tracing、OpenTelemetry |
| 系统/GUI | windows-rs、objc2、Playwright/agent-browser 候选 |

当前开发与验收固定 Rust 1.101.0。rusqlite 0.43.0 bundled 及 Cargo.lock 以 [ADR 0005](adr/0005-durable-mock-runtime.md) 为准。历史 Rust 版本见各次验收记录。未来组件不预设版本、MSRV 或跨平台兼容性，按实测决定。异步 Manager 必须隔离同步 SQLite I/O，不默认更换驱动。

### 11.1 仓库组织与应用边界

参考 [Kortix CompanyOS 固定提交](https://github.com/kortix-ai/CompanyOS/tree/a0b75dd4ce01835d6b4865aea078ae5e266dd6d9) 的 apps、packages、tests、infra 分区，PAP 保留 Rust Workspace 和 crates 命名。当前实际组件与未来布局如下（标注“计划”的目录尚不存在）：

```text
personal-agent-platform/
├── apps/
│   ├── cli/                    # pap-cli；现有 pap-storage 可执行文件
│   ├── manager/                # 计划：控制平面组合入口
│   ├── worker/                 # 计划：本地与远程执行节点
│   └── desktop/                # 独立 GPUI Kit Workspace
├── crates/
│   ├── pap-domain/             # 已有：领域、授权与证据合同
│   ├── pap-runtime/            # 已有：运行时与持久化接口
│   ├── pap-storage/            # 已有：SQLite 实现
│   └── ...                     # 稳定职责出现时再拆库
├── adapters/                   # 计划：独立 Harness/Provider/Computer Use 集成
├── tests/                      # 计划：跨应用集成、合同、恢复与安全测试
├── infra/                      # 计划：自托管与部署
├── docs/                       # 权威设计、计划、ADR、原始证据
├── scripts/
├── .github/
├── Cargo.toml
└── Cargo.lock
```

- 可执行组合入口依赖共享库；共享库不得反向依赖应用。领域层不依赖数据库、网络、GUI 或 OS API；应用层通过接口访问基础设施，组合入口注入实现。
- 保持模块化单体。Manager 可在单一进程中组合 Runtime、Policy、Capability、Storage 和 Scheduler；目录边界不等于部署边界。独立模块达到稳定职责和接口后，才考虑 pap-api、pap-policy、pap-capability、pap-harness、pap-scheduler、pap-protocol 等 crate。
- Adapter 按职责归属，先在相关 crate 内实现；确有独立构建或运行需求时才提升为 adapters 下的独立模块，避免与共享库重复。
- D1 将原生 GUI 依赖放在独立 `apps/desktop` Workspace 与锁文件，根 Workspace 明确排除该目录，保留原有四成员、根 Cargo.lock 和服务端 CI。桌面独立构建与验收详见 [D1 验收记录](PHASE-1-D1-DESKTOP-ACCEPTANCE.md)。D2 已通过本地相对路径依赖共享 pap-domain 标识和 TaskState，保留独立桌面锁；Desktop CI 同时覆盖共享领域源码/构建合同。D2 仅使用版本化有界合成快照、异步刷新和只读交互，不建立第二套权威状态；D3 通过独立 HistoricalBackend 复用 pap-storage::ReadOnlySqliteStore，独立历史视图与单个后台阻塞读取；仅显式稳定独立 rollback-mode 快照、64 MiB、分页任务详情与事件，不访问活动 WAL 或写库。Desktop CI 扩展共享 Runtime/Storage 依赖路径。见 [D2 验收记录](PHASE-1-D2-CLIENT-ACCEPTANCE.md) 与 [D3 验收记录](PHASE-1-D3-READONLY-ACCEPTANCE.md)。
- 单应用测试放在应用包的 tests 下，库的测试和示例留在其所属 crate；跨应用测试及公共 fixture 出现后再创建根 tests，并由明确的 Workspace 测试目标执行。部署设施在对应阶段增加。
- CLI 入口移至 apps/cli，包名 pap-cli，保留 pap-storage 二进制名称和现有命令合同。原 Cargo 包级运行入口迁移，数据库 Schema、执行行为、权限、安全域与许可证不变。完整验收缺口仍按开发计划关闭。
- 不提前创建空 crate、空应用、生产部署或真实执行器。不复制 CompanyOS 代码、素材、品牌或许可证，不继承其多租户或云部署模型。

详细决策、兼容性与验证范围见 [ADR 0006](adr/0006-workspace-application-boundaries.md)。

持久化实体候选：agents、sessions、tasks、runs、actions、workers、routines、subscriptions、events、approvals、permissions、outbox、artifacts。迁移脚本管理 schema，唯一约束支持事件去重、幂等与租约。验证 SQLite 写入并发、事务边界及备份恢复。Worker 与 Manager 各自保存本地状态，通过协议协调。

## 12. 客户端与产品交付

Rune 原生客户端是 Agent 工作台，现有 GPUI Kit 客户端在等价迁移验收前保留。总览、Agent、任务、系统、事件和设置是当前页面。Rune 当前仅使用合成数据，尚未接入历史快照和 Manager。任务选择、上下文、事件恢复及故障交互是后续目标，见 [任务工作台设计](WORKBENCH-DESIGN.md)。客户端通过共享视图和服务接口读取状态，不复制 Runtime，也不直接写存储。

2026-12-09 采用桌面优先双轨开发。Phase 1-D1–D4 提前交付窗口、合成交互、受限只读快照及 Manager 联调。D4 依赖 S5 验收。Phase 6 保留完整桌面产品能力与验收。未来按需求扩展 Routine、Worker、审批、能力与授权、记忆、产物、审计及 Computer Use 观察和人工接管。Web、移动端、菜单栏与轻量悬浮窗口按需求扩展。详见 [ADR 0007](adr/0007-desktop-first-dual-track.md)、[ADR 0010](adr/0010-rune-desktop-rewrite.md) 和 [开发计划](DEVELOPMENT_PLAN.md)。

商业化候选：GPLv3 自托管 Manager、基础 Worker 与能力；可选付费分发、托管服务、支持服务或高级工作流。先验证可靠性、用户信任、节省时间、人工介入率与运行成本，再确定收费模式。GPLv3 允许收费分发，但分发受 GPL 约束的组合软件时须遵守对应源码、许可等义务；专有模块、双许可及商店分发的兼容性需单独审查，不默认授权。

Mac App Store 是可选分发渠道，不继承 Diskloom 的商店优先约束。商店客户端和高权限独立 Worker 的审核、安全与分发可行性需独立验证，不以外部 Worker 绕过商店或系统政策。

## 13. 上游参考与复用策略

以下提交为此前分析基线，不声称是当前最新。实际复用前重新核对主线与许可证。

- [SuperBot 652e100](https://github.com/davidondrej/superbot/commit/652e100fc3412239fd5a07ca7bb8566213c5b6fa)：Harness Adapter、Runner、SQLite、Cron、Agent 委派和虚拟桌面生命周期。共享用户、绕过审批和简单任务状态不直接继承。
- [岛仔 d7659dc](https://github.com/Renly1994/xiaotang-daozai/commit/d7659dc647293a3465897c13800e5dc9f9a778fb)：系统能力、采集与缓存、插件 SDK、Codex 任务状态。现有 Codex 插件不等于完整通用 Agent Runtime。
- [Arcane e48ad82](https://github.com/getarcaneapp/arcane/commit/e48ad82dc0ff0531e909bf86006a251b4112b416)：Manager-Agent 隧道、readiness lease、重连、调度准入和持久化协调。
- [Svix](https://github.com/svix/svix-webhooks)：事件可靠投递、幂等与重试。
- [Unkernel](https://github.com/pithings/unkernel)：受约束执行环境研究候选，不作为 MVP 强制依赖。
- [GPUI Kit](https://github.com/longbridge/gpui-kit)：原生客户端。
- [Kortix CompanyOS a0b75dd](https://github.com/kortix-ai/CompanyOS/tree/a0b75dd4ce01835d6b4865aea078ae5e266dd6d9)：仅参考 Monorepo 的应用、共享库、测试与基础设施分区；不复用上游实现或产品部署模型。
- [Codex App Server](https://developers.openai.com/codex/app-server/)、[MCP](https://modelcontextprotocol.io/)、[Windows Interactive Services](https://learn.microsoft.com/en-us/windows/win32/services/interactive-services)、[Apple ScreenCaptureKit](https://developer.apple.com/documentation/screencapturekit/)：实现前核对官方当前契约及授权条件。

SuperBot 与岛仔声明 MIT，但代码复用仍需逐文件核对许可证、vendored 代码、素材、品牌、接口授权和兼容性。本文仅提交原创设计，不复制上游代码或资源。本项目自有代码和文档采用 GNU General Public License version 3 only（SPDX：GPL-3.0-only），完整许可见 [LICENSE](../LICENSE)。复用第三方代码时须保留原始版权和许可声明，并核对与 GPLv3 的兼容性。

## 14. 决策与不确定项

初始决策包括独立产品、Rust、成熟 Harness、模块化单体、SQLite、Capability Gateway、MCP、事件与时间触发、远程 Worker、分层 Computer Use、单用户优先和独立安全域。桌面后续采用 Rune，原 GPUI Kit 客户端保留至等价替换验收。许可证已确定为 GPL-3.0-only。

尚需按阶段验证依赖与 Harness 兼容性、上游代码复用成本、完整进程隔离与回收、跨平台 Worker、真实 GUI 权限、原生无障碍和性能。企业授权、商店审核及市场需求仍需独立评估。本文不构成安全认证或可用性承诺。

实施顺序、当前阻断及阶段验收统一见 [DEVELOPMENT_PLAN.md](DEVELOPMENT_PLAN.md)。Phase 0 历史技术验收保留；Phase 0-G 仓库治理按所有者单一 main 新政策关闭，不等于获得新的不可信代码隔离证据；保留现有 Phase 1 成果，服务端继续按 Gateway、Harness、Manager/SSE、调度与 MVP 的原依赖推进；桌面端按 v0.6 的 D1–D4 提前交付，Phase 6 不提前关闭。本文件不另建实施队列。
