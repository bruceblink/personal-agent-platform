# Personal Agent Platform — 产品与系统架构设计

2027-01-02 更新。本文件是唯一产品设计。实现顺序、完成范围与待验收项以[主线开发计划](DEVELOPMENT_PLAN.md)为准。设计目标不等于已交付功能。

当前桌面客户端以 macOS 为首要平台，服务端以 Linux 为首要平台。Windows 和 Linux 桌面适配保留，后续再推进。远程 Worker 的操作系统、工程回归环境与桌面客户端的支持范围分别定义。

- [任务工作台](#任务工作台)：Rune 的目标交互、来源切换和错误处理。
- [资源查询运行时](#资源查询运行时)：研究方案，尚未立项。
- 正式项目名称：Personal Agent Platform（PAP），由项目所有者于 2026-12-03 确认。此决定不代表完成商标清查或注册。

## 从一个实际任务定义首版

用户只配置一次「每天早上生成工作准备报告」。Mac 合盖后，Linux 服务端仍要按时触发。再次打开 Mac，用户可以看到任务是否执行、数据来自哪里、缺少哪些输入、是否需要处理异常。若同一时刻重复收到触发信号，系统不能再生成一份任务。

首版验收用合成待办和获准的系统指标，要求真实执行适配器在隔离环境内完成报告。不连接私人邮箱、不控制真实桌面、不向外发送。首版要证明可信执行，不追求接入的工具数量。

## 长期职责与每日工作准备

以下为交互评审方案，项目情况均为模拟。首版不接入真实项目或自动写入。只读报告沿用 S7 范围，交互决策和自动恢复动作按 D4、授权与后续能力分别验收。

### 1. 用户交付的是职责，系统执行的是任务

设想你交代：「关注我的五个项目，工作日早上告诉我发生了什么，哪些事需要我决定。没有变化就别打扰我。」

第一次配置时，助手把这句话整理成可编辑的工作约定。用户不用先选模型、建五个 Agent、写提示词或画工作流。

- **目标**：发现影响下一步工作的变化。产物是一份可追溯的工作准备报告，不是聊天摘要。
- **对象**：五条项目线。Keylo 与 Keylo Console 是一项工作、两个独立仓库。每个仓库单独核对，不能用其中一个的结果代表整项工作。
- **范围**：本轮用合成待办和允许读取的系统指标。未来接入真实数据时，每个来源单独授权，按组织、仓库、分支和提交限定，不凭名字相似推断。
- **时间**：例设工作日 08:30，Asia/Shanghai。先显示未来三次实际执行时间及离线处理方式。它不是对现有定时任务的修改。
- **成果**：说清变化、影响、证据、建议、下一步和未确认范围。无变化时记录一次检查结果，不追加重复通知。
- **限制**：默认只读。不得因为“负责这个项目”就取得合并、删除、发送、部署或付费权限。
- **暂停与结束**：暂停只阻止未来触发。停止本次执行、撤销某个来源和结束长期职责是不同操作，界面逐项说明影响。

建议把“职责”作为用户看到的配置视图，复用 Agent 的职责说明、Routine 的规则、授权范围和交付约定。首版不为它新增一套调度器或执行状态。

### 2. 一次完整的早晨体验

**08:30 · 5 条项目线，1 项待决定，1 项暂时无法核实。**

**待决定｜Keylo 与 Keylo Console**

模拟输入：后端已提供新接口，前端仍按旧格式读取。两仓各自测试通过，联合流程没有验证。建议先用合成账号验证登录、进入租户与退出，不把单仓通过写成可发布。

可选回答：「先准备联调清单」「先看两边差异」「今天不安排」。前两项仅整理已授权材料。选择准备清单后，下一次打开能看到清单和证据，不能显示“联调通过”。

**新变化｜ForgeLab**

模拟输入：示例已能打开入口文件，但页面刷新后未保留所选文件。把“入口可见”和“刷新恢复”分别标记。点击查看复现步骤，不必翻完整运行日志。

**待核实｜Siftivra**

模拟输入：订阅预览检查缺少最新结果。显示最后成功时间、缺少的证据和下次允许重查的时间。不能显示“没有问题”，也不能用旧记录填补今天的空白。

**无变化｜Operlith、PAP**

两项均有本轮成功读取记录，且与上次可比。默认收起，仍可展开查看检查时间、范围和来源。若本轮全部无变化，首页只显示最后检查时间，不推送五条“运行成功”。

### 3. 只在用户能改变结果时打断

每个发现分别判断三件事：证据是否完整、是否影响当前目标、是否必须由用户决定。重要程度与报道数量、日志数量、重试次数无关。

1. **后台处理**：已授权的只读检查、归类、去重和可安全重试的读取。正常成功不打扰。
2. **汇总展示**：已完成、一般变化、短暂失败后已恢复。只保留最终变化，过程留在时间线。
3. **请求判断**：产品取舍、范围变化、需要追加权限、没有替代路径的阻塞。说明推荐选项、不处理的影响和决定有效期。未回复不等于同意。
4. **暂停并核实**：目标身份不一致、结果未知或外部动作可能已经发生。先核实，不把“重试”作为默认主按钮。无依赖的其他任务继续。

同一问题使用稳定的对象标识和问题类型聚合；证据版本变化单独记录。仅在出现新影响、需要不同决定或达到事先约定的时间时再次通知。静音只是减少通知，不等于问题解决。

#### 观察记录与阅读进度必须分开

- **上次成功观察**用于计算数据变化。读取失败时不前移；首次读取只建基线，不把所有历史条目当作新事件。
- **上次用户已读**用于判断哪些变化尚未看过。后台多跑一次不能把未读变化清走。
- **上次已通知**用于控制提醒。通知发送成功不等于用户看过，更不等于用户已决定。
- **尚未解决的决定**独立保留。即使已读、今天无新变化，也留在待决定区，直到解决、明确拒绝或失效。

一个关键反例：周五任务失败，周六恢复，周一才打开。用户应看到一条“周五失败，周六已恢复”的记录，而不是一条过期告警，也不是一片空白。

### 4. 从用户回答到实际完成

「我同意你的建议」与「允许执行某项写操作」不是同一件事。决策页先明确此次回答会产生什么结果。

- 方向选择：改变后续安排。只记录选择及理由，不创建外部副作用。
- 一次性授权：必须绑定具体目标、参数、对象版本、有效期和授权主体。批准前后如果目标变了，显示差异并停止旧操作。
- 用户接管：暂停相关自动动作，展示已经完成、尚未执行和无法确认的部分。用户完成后重新读取结果，再决定是否恢复。
- 拒绝或过期：关闭本次提议，不把拒绝自动解释为永久规则。若提议过期，原按钮不可继续使用。

**模拟例子**：早上根据提交 A 准备了合并建议。午后目标已变为提交 B。此时即使用户点击早上的确认，系统也只能展示变化，不能把 A 的批准转移给 B。首版只模拟这个判断，不调用真实合并接口。

服务端收到重复回答时，只接受一次有效决定。相同请求返回原回执；不同回答使用过期版本时显示当前决定。若执行结果无法确认，保留“结果未知”，不得因界面超时再次执行。

### 5. 工作台怎样组织

保留总览、Agent、任务、系统、事件、设置六个区域，不再新增同级导航。

- **总览**：按“需要你决定、需要核实、已经变化、正在继续”排序。每条先展示影响和下一步，详细日志按需展开。无变化项目折叠，不让正常运行计数占满首页。
- **Agent**：展示负责什么、可以读取什么、何时交付、何时停止。模型和执行器放入高级设置。建议先由一个研发助理处理五个独立项目范围，不让多个角色重复读取同一份材料。
- **任务**：一项任务下可以有多次执行。保留已失败的尝试，最近一次成功不能抹掉之前的失败。长时间线保留起点、最近变化、所有未决事项和结果未知记录，折叠连续的重复检查。
- **系统**：区分服务离线、某个来源不可用和执行器无法启动。不要用一个红点代表三种不同的问题。
- **事件**：从一句结论跳到对应来源、时间和原始证据。标注“已观察”“推断”“建议”，推断不得伪装成事实。
- **设置**：按职责控制通知、预算、来源和权限。提供“查看将受影响的任务”，撤销不应误停无关工作。

Mac 窄窗口采用列表到详情的单列导航。返回保留焦点和筛选。只读历史与合成演示均明确标示来源，隐藏真实执行按钮。断线时保留可读内容，标出时间，禁用依赖最新状态的操作。

### 6. 程序和模型各自做什么

程序负责确认身份、取数范围、时间、版本、状态迁移、去重、授权和结果回读。模型负责解释变化、归纳相关材料、提出选择和撰写报告。模型不能把缺失信息补成成功，也不能靠自然语言自行扩大权限。

建议先用确定性规则生成事实清单，再让模型只引用清单中的证据编号。保存报告前核对引用是否属于本次授权范围。引用存在不代表推论正确，涉及发布判断时仍要逐项核对必要条件。模型不可用时交付结构化事实和缺失项，标记“未生成分析”。

职责、证据和个人偏好分开存储。一次决定有作用范围和来源，例如“这个项目只更新网站”不等于“其他项目全部禁止发布”。切换执行器时只交接完成目标所需的记录、限制、未完成事项和证据引用，不能把完整会话、凭据或其他项目的私人资料作为默认上下文。

### 7. 设计如何落到现有架构

- 一条 Routine 在一个应触发时间创建一项 Task。首版只有一条计划任务，不为五条模拟项目线建立五个常驻进程。
- 同一 Task 可关联多个 Run。一次失败重试不创建第二份业务目标。每次 Action 仍由 Capability Gateway 检查。
- 一次合成报告可以生成成功，但其中某项输入缺失。将“任务执行结果”“报告覆盖范围”“用户下一步”分开显示。报告生成成功不表示所有项目都正常。
- “需要你决定”是界面分类，不强行写入新的任务状态。只有真实执行正在等待授权时才使用 WaitingApproval。报告中一条可选建议不应阻止整份报告完成。
- SQLite 保存可恢复的任务和事件。Rune 只保留选择、焦点和显示缓存。服务端重启后按已提交记录恢复，不能依据界面显示或模型记忆重建成功状态。
- 未来切换到 Manager 实时来源时，命令通过 REST 提交，事件通过 SSE 续读。断线、重复、权限变更和游标失效分别处理。进入只读历史不能继承实时操作资格。

### 8. 用哪些场景判断产品有用

以下是建议的验收用例，尚未执行，不是通过报告。

1. 第一次接入五条模拟项目线，不产生五条历史告警。
2. 相同输入连续运行三次，不新增重复决定或重复通知。
3. 一个来源读取失败，其余四条正常交付；失败项不能进入“无变化”。
4. 用户两天没有打开工作台。问题先出现再恢复，只显示一次完整经过。
5. 用户已读但没有决定。待决定事项留在首页，不重复推送。
6. 用户选择准备联调清单。交付物是清单，不能误报联调完成。
7. 目标从 A 改成 B，旧授权失效。连续点击、断线重试只产生一次有效决定。
8. 运行中关闭 Mac，Linux 继续执行。服务端重启后同一触发不产生第二个任务。
9. 外部结果未知，不再提交相同动作；其他无依赖任务照常推进。
10. 每条重要结论都能回到证据。没有模型时仍能查看事实清单。

**建议验收指标**：在五条项目线的模拟报告中，用户能否在 30 秒内找到唯一需要判断的事项、说清原因并知道不处理的影响。另记错误完成声明、漏掉的重要变化、无变化打扰和重复执行次数。不能靠少报问题提高安静程度。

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

2026-12-29 所有者决策：结束与 Ramag 的联合开发及 Worker 集成路线。PAP 保持独立产品，当前开发计划不含该产品的 provider、worker adapter、跨仓库协议或联合验收；撤回决定见 [ADR 0009](adr/0009-ramag-desktop-worker-integration.md)。未来外部集成须另行形成产品决策并完成独立安全审查。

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

详见 [资源查询运行时设计](#资源查询运行时) 与 [ADR 0011](adr/0011-resource-query-runtime.md)。实际排期、前置、验收与回退以主线计划为准。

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
| 桌面 GUI | Rune（唯一桌面路线，见 ADR 0010） |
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
│   └── desktop/                # 共享客户端模块与合成示例；Rune 位于 rune-du0/
│       └── rune-du0/           # Rune 候选独立 Workspace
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
- `apps/desktop` 是无 GUI 的共享库，保留导航、客户端状态、启动参数和只读快照适配器，`examples/history_fixture.rs` 只生成合成测试数据。唯一窗口由 Rune 提供。见[桌面数据流与失败处理](#桌面数据流与失败处理)。
- Rune 候选位于 `apps/desktop/rune-du0`，使用独立 Workspace 和锁文件。DU1 的合成列表、筛选、任务选择、事件关联和刷新已通过合成与离屏验收。默认关闭的 `history` 功能复用 D3 库代码。HistoryReader 在界面线程之外管理单次后台读取，回收后才允许下一次读取。窗口通过有界通道请求读取。切换至演示时立即清空历史视图，丢弃尚未显示的结果；切回后须显式刷新。关闭时断开请求通道，等后台线程回收读取任务并退出；界面只在协调线程已结束时调用 join 并消费句柄。异常终止报告失败原因，不记录历史内容，再完成关闭。Rune 原生验收尚未完成。Desktop CI 和 Rune CI 按各自范围检查共享源码和构建输入。
- 单应用测试放在应用包的 tests 下，库的测试和示例留在其所属 crate；跨应用测试及公共 fixture 出现后再创建根 tests，并由明确的 Workspace 测试目标执行。部署设施在对应阶段增加。
- CLI 入口移至 apps/cli，包名 pap-cli，保留 pap-storage 二进制名称和现有命令合同。原 Cargo 包级运行入口迁移，数据库 Schema、执行行为、权限、安全域与许可证不变。完整验收缺口仍按开发计划关闭。
- 不提前创建空 crate、空应用、生产部署或真实执行器。不复制 CompanyOS 代码、素材、品牌或许可证，不继承其多租户或云部署模型。

详细决策、兼容性与验证范围见 [ADR 0006](adr/0006-workspace-application-boundaries.md)。

持久化实体候选：agents、sessions、tasks、runs、actions、workers、routines、subscriptions、events、approvals、permissions、outbox、artifacts。迁移脚本管理 schema，唯一约束支持事件去重、幂等与租约。验证 SQLite 写入并发、事务边界及备份恢复。Worker 与 Manager 各自保存本地状态，通过协议协调。

## 12. 客户端与产品交付

桌面工作台包含总览、Agent、任务、系统、事件和设置。Rune 工作台已通过合成与离屏范围的验收。总览和事件可打开对应任务，详情只显示关联事件。Rune 的历史窗口默认关闭。历史页面可从全局事件选择任务，任务详情不改变全局事件范围。原生验收仍待完成。Rune 尚未接入真实 Manager。见 [任务工作台设计](#任务工作台)。客户端通过共享视图和服务接口读取状态，不复制 Runtime，也不直接写存储。

桌面与服务端按依赖顺序并行推进。D4 的 Manager REST/SSE 联调须等待 S5 对应服务验收。完整桌面产品仍需 Phase 6 验收。未来按需求扩展 Routine、Worker、审批、能力与授权、记忆、产物、审计及 Computer Use 观察和人工接管。Web、移动端、菜单栏与轻量悬浮窗口按需求扩展。见 [ADR 0007](adr/0007-desktop-first-dual-track.md)、[ADR 0010](adr/0010-rune-desktop-rewrite.md) 和 [开发计划](DEVELOPMENT_PLAN.md)。

商业化候选：GPLv3 自托管 Manager、基础 Worker 与能力；可选付费分发、托管服务、支持服务或高级工作流。先验证可靠性、用户信任、节省时间、人工介入率与运行成本，再确定收费模式。GPLv3 允许收费分发，但分发受 GPL 约束的组合软件时须遵守对应源码、许可等义务；专有模块、双许可及商店分发的兼容性需单独审查，不默认授权。

Mac App Store 是可选分发渠道，不继承 Diskloom 的商店优先约束。商店客户端和高权限独立 Worker 的审核、安全与分发可行性需独立验证，不以外部 Worker 绕过商店或系统政策。

## 13. 上游参考与复用策略

以下提交为此前分析基线，不声称是当前最新。实际复用前重新核对主线与许可证。

- [SuperBot 652e100](https://github.com/davidondrej/superbot/commit/652e100fc3412239fd5a07ca7bb8566213c5b6fa)：Harness Adapter、Runner、SQLite、Cron、Agent 委派和虚拟桌面生命周期。共享用户、绕过审批和简单任务状态不直接继承。
- [岛仔 d7659dc](https://github.com/Renly1994/xiaotang-daozai/commit/d7659dc647293a3465897c13800e5dc9f9a778fb)：系统能力、采集与缓存、插件 SDK、Codex 任务状态。现有 Codex 插件不等于完整通用 Agent Runtime。
- [Arcane e48ad82](https://github.com/getarcaneapp/arcane/commit/e48ad82dc0ff0531e909bf86006a251b4112b416)：Manager-Agent 隧道、readiness lease、重连、调度准入和持久化协调。
- [Svix](https://github.com/svix/svix-webhooks)：事件可靠投递、幂等与重试。
- [Unkernel](https://github.com/pithings/unkernel)：受约束执行环境研究候选，不作为 MVP 强制依赖。
- [Kortix CompanyOS a0b75dd](https://github.com/kortix-ai/CompanyOS/tree/a0b75dd4ce01835d6b4865aea078ae5e266dd6d9)：仅参考 Monorepo 的应用、共享库、测试与基础设施分区；不复用上游实现或产品部署模型。
- [Codex App Server](https://developers.openai.com/codex/app-server/)、[MCP](https://modelcontextprotocol.io/)、[Windows Interactive Services](https://learn.microsoft.com/en-us/windows/win32/services/interactive-services)、[Apple ScreenCaptureKit](https://developer.apple.com/documentation/screencapturekit/)：实现前核对官方当前契约及授权条件。

SuperBot 与岛仔声明 MIT，但代码复用仍需逐文件核对许可证、vendored 代码、素材、品牌、接口授权和兼容性。本文仅提交原创设计，不复制上游代码或资源。本项目自有代码和文档采用 GNU General Public License version 3 only（SPDX：GPL-3.0-only），完整许可见 [LICENSE](../LICENSE)。复用第三方代码时须保留原始版权和许可声明，并核对与 GPLv3 的兼容性。

## 14. 决策与不确定项

PAP 保持独立产品、Rust、模块化单体、SQLite、Capability Gateway、MCP、事件与时间触发、远程 Worker、分层 Computer Use、单用户优先和独立安全域的设计方向。Rune 是唯一桌面路线。旧窗口已移除。许可证为 GPL-3.0-only。

尚需按阶段验证依赖与 Harness 兼容性、上游代码复用成本、完整进程隔离与回收、跨平台 Worker、真实 GUI 权限、原生无障碍和性能。企业授权、商店审核及市场需求仍需独立评估。本文不构成安全认证或可用性承诺。

实施顺序、当前阻塞和阶段验收统一见 [主线开发计划](DEVELOPMENT_PLAN.md)。完整 S4-B 尚未完成。QR0 尚未启动，需单独授权。QR1 依赖 QR0 实测、Phase 1-S7 验收和明确立项决定。本文不另建实施队列。

## 桌面数据流与失败处理

Rune 是唯一界面实现。默认启动合成演示；启用 history 才能显式读取历史。未来接入 Manager 后才具备实时状态。三种来源不能互相冒充。

- **来源与导航。** 左侧固定显示当前来源和连接状态，提供总览、Agent、任务、系统、事件、设置。断线显示最后成功时间，不自动换成演示数据。
- **主视图。** 中部优先展示正在运行、需要核实和失败的任务。点击任务在右侧查看本次执行、操作、证据和事件。窄窗口改为单列详情，返回时恢复原来的筛选、滚动位置与焦点。这是目标交互，不是所有页面都已实现。
- **只读历史。** 显式指定独立 SQLite 快照，最大 64 MiB，每页 1 至 128 条。拒绝活动 WAL、附属文件和 URI。没有路径时显示未配置。刷新保留查询条件但不沿用旧结果，重置清除选择。全局事件分页不随任务详情筛选而改变。
- **异步读取。** 窗口通过容量各为 1 的命令与结果通道交给协调线程。HistoryReader 管理真实读取。切换来源立即清除旧视图，不把丢弃回复当作读取已经停止。关闭先断开请求，再确认读取和协调线程已退出。界面线程不等待运行中的线程。
- **代码归属。** apps/desktop/src 内的 navigation.rs、client.rs、historical.rs 和 launch.rs 提供共享逻辑。apps/desktop/rune-du0/src/main.rs 持有唯一窗口，history_host.rs 处理交互和回收，history_reader.rs 管理读取。保留父库不代表存在第二套界面。
- **原生验收。** 在独立 macOS 会话用同一份 130 条事件的合成快照验证 128＋2 分页、失效与恢复、来源切换和关闭重开。核对键盘、中文输入法、VoiceOver、焦点和缩放。固定硬件、构建和输入，至少三轮，记录操作样本数、延迟分位数、内存和线程回收。以后只与相同条件的 Rune 版本对比。离屏结果不能替代这些证据。

## 任务工作台

实施顺序和验收状态以 [主线开发计划](DEVELOPMENT_PLAN.md) 为准。本文不授权新增执行能力、外部访问或发布。

### 1. 术语与职责

| 名称 | 负责 | 不负责 |
| --- | --- | --- |
| 工作台 Workbench | 展示来源、任务、事件和可用操作 | 不执行任务，不决定权限 |
| 任务 Task | 表达用户提交的逻辑目标 | 不等同于一次执行 |
| 执行尝试 Run | 记录 Task 的一次执行及结果 | 不代表全部重试 |
| 操作 Action | 记录 Run 中的一次工具调用或副作用 | 不等同于审批 |
| 会话 Session | 关联同一 Agent、安全域和 Harness 会话 | 不等同于 Task 或 Run |
| 审批 Approval | 记录对具体操作及参数的决定 | 不授予其他操作权限 |
| 管理服务 Manager | 协调任务、策略、存储和事件 | 不直接运行执行器 |
| 事件 Event | 记录带身份和顺序的状态变化 | 不自动授予执行权限 |

领域关系与现有约束见 [领域记录](DOMAIN-CONTRACTS.md)。Task、Run、Action 各有自己的标识和状态。Run 同时关联 Task 和 Session。创建 Run 时 Session 必须开放，Agent 和安全域必须相同。界面按实际关联展示。缺少关联时显示不可用，不推断归属。

### 2. 工作台目标布局

以下布局细化后续工作台交互。Rune 候选支持合成列表与详情，也可显式启用只读历史窗口。原生交互尚待验收，未接入 Manager。

左侧保持导航和来源。导航包含总览、Agent、任务、系统、事件和设置。来源区始终显示合成演示、历史快照或 Manager 连接状态。断线时保留来源标识，标出最后加载时间和数据可能过期。

中心区域显示当前页面。总览提供任务数量、状态分布和有限的任务列表。选择任务后进入任务详情，保留返回总览的位置。任务列表支持现有状态筛选和明确的无匹配提示。默认按来源提供的稳定顺序展示，不在客户端猜测优先级。

右侧显示当前任务的上下文，包括任务标识、所属 Agent、关联 Run、Action 和事件。只显示来源确实提供的关联。选择事件可查看类型、时间和关联标识。无关联时显示空态。需要更多宽度时将上下文改为可展开的详情区，保持选中任务与焦点。

演示刷新、空数据和错误按钮放在次要区域，标注仅对合成来源生效。真实来源不显示演示操作。操作按钮根据来源、权限和状态启用，禁用时说明原因。不可用功能保留说明，避免提供无效果的按钮。

键盘按导航、中心内容、上下文的顺序移动。进入详情后焦点移至详情标题，返回时恢复到原任务行。切换筛选后若选中项消失，清除详情并将焦点移至筛选控件。加载和错误使用可朗读的状态通知。状态同时使用文字和颜色。长名称允许换行，窄窗口保持内容可滚动。

### 3. 工作准备报告示例

以下流程用于说明未来交互。当前合成页面只展示固定数据，不生成报告。

1. 用户在总览看到工作准备任务及状态，选择后进入详情。中心显示 Task，右侧显示最近 Run 和相关事件。
2. 用户查看步骤中的合成待办查询和系统指标查询。每一步关联 Action，显示开始、完成或失败的实际记录。
3. 如某一步需要审批，界面展示目标、参数摘要、影响范围和到期时间。用户只对该次操作作出决定。参数改变或审批过期后重新请求决定。
4. 用户提交决定后显示等待服务确认。服务确认后刷新关联记录。拒绝时显示拒绝原因，不继续执行该操作。
5. 报告结果经核验后才显示成功。若连接中断或结果无法确认，显示最后已知状态和核查提示。用户可刷新查询，界面不自动再次提交。

### 4. 数据来源与能力

| 来源 | 当前范围 | 后续前提 |
| --- | --- | --- |
| 合成 Mock | 固定六页数据、筛选、详情、刷新及错误演示 | 始终标为合成，不执行真实操作 |
| 历史快照 | 可选的 Rune 历史窗口支持只读查询 | Rune 需 DU2 原生验收，只用合成测试数据 |
| Manager | 尚未接入 Rune，当前显示未连接 | S5 服务与 D4 联调验收后接入 |

历史快照只显示可查询的任务和事件，不能展示为实时状态。沿用只读存储入口、大小与分页限制，拒绝 WAL 和 sidecar。没有文件、读取失败或来源不受支持时显示原因，不回退到合成成功状态。读取线程结束并确认回收后才允许下一次读取。切换来源只拒绝旧结果，不释放读取名额。

当前 Rune 的列表、选择和刷新沿用共享 `ClientState`。未来服务数据应使用独立来源适配器，将查询结果转换为有版本的只读视图。界面只保存选择、筛选和焦点。任务状态由 Manager 的持久记录提供，客户端重启后重新查询。

### 5. 服务与事件

PAP 保留模块化单体。Manager 组合 Runtime、Gateway 和 Storage。桌面通过 S5 的 REST 查询和命令、SSE 事件接口交互。同步 SQLite 读取由受控后台执行边界处理。客户端不直接写数据库，也不持有授权策略。

```mermaid
flowchart TB
    UI[工作台] -->|查询与命令| M[Manager]
    M -->|查询结果与命令回执| UI
    M -->|调度请求| R[Runtime]
    R -->|执行状态| M
    R -->|能力调用| G[Gateway]
    G -->|核验结果| R
    M -->|事务读写| S[Storage]
    S -->|持久事件| M
    M -->|SSE 事件| UI
```

查询按用户可访问范围返回任务详情、关联事件和分页信息。建议在一致的读取范围内返回快照版本及事件游标。客户端从该游标之后接收事件，按事件标识去重。查询失败时保留明确的旧数据标记，避免将空响应当作无任务。

命令包含目标标识、预期版本和请求幂等键。Manager 按调用主体、操作和幂等键查找记录。每次重试前重新检查当前权限。相同键和相同内容返回已记录的回执。相同键对应不同内容时拒绝。服务保留完成或失败的回执，便于断线后核查。版本冲突时客户端重新查询，展示变化后由用户决定是否再次操作。具体接口由 S5 验收确定。

SSE 断线后保留最后确认的续读游标。游标属于同一授权视图，服务提供可核验的前序关联。全局事件 ID 可能因权限过滤而不连续，客户端不能据此认定缺口。重连先尝试从该位置继续。重复事件不重复更新，前序关联不匹配时暂停应用增量。游标过期、缺口无法补齐或版本不兼容时重新获取快照和对应游标。慢消费者超过缓冲上限时断开并要求恢复。事件流用于通知，最终结果以持久记录为准。

审批绑定 Agent、Session、安全域、Task、Run、Action、能力及版本、资源、参数摘要、有效期和策略版本。审批记录用户决定，策略仍负责授权。服务在执行前复核。过期、撤销、参数变化和重复使用均拒绝。取消命令只确认取消意图。运行中的任务取得实际停止和资源回收证据后才能显示已取消。结果未知时保留 `OutcomeUnknown`，不自动重试副作用。核验后只能进入 `Succeeded` 或 `Failed`。

### 6. 故障时序与验收

一次取消请求到达 Manager 后，服务记录取消意图，随后连接中断。客户端只显示请求结果待核查。重连后发现同一授权视图的前序关联不匹配，客户端停止增量更新并重新查询。若记录为 `Cancelling`，继续显示正在取消。若执行器失联且无法确认回收，服务保留 `OutcomeUnknown`。客户端显示核查入口，不自行改为 `Cancelled`。重试前服务复核权限，随后返回同一请求的原回执。未知结果只有经核验才能进入 `Succeeded` 或 `Failed`。

可测条件如下。

- 使用同一合成快照核对总览到详情的任务标识、关联事件和返回焦点。切换来源后旧结果不得覆盖新页面。
- 空列表、读取失败、未连接和权限拒绝分别显示不同状态。错误恢复后清除旧提示。
- 在 1000 × 720 下检查关键内容可见。窄窗口检查滚动、键盘顺序、焦点恢复和无障碍名称。
- 模拟重复、乱序、断线和游标过期。核对去重、缺口停止和快照恢复，不重复执行命令。
- 模拟审批过期、参数变化、版本冲突和取消后失联。核对拒绝、重新查询和未知结果，不显示虚假成功。
- 分别记录合成、历史快照和真实服务的验证证据。离屏结果不能证明原生读屏、输入法或设备性能。

### 7. 开源参考与取舍

- [OpenCode 快捷键](https://opencode.ai/docs/cli/keybinds/) 提供分栏聚焦、侧栏切换和最近会话入口。其[固定侧栏源码](https://github.com/anomalyco/opencode/blob/6e1dd374bd36bc06de68ebb0790ffed2a2f9d0c6/packages/tui/src/routes/session/sidebar.tsx) 按 Session ID 读取标题并组织内容和页脚。PAP 借鉴上下文跟随选中项的方式，以 Task ID 选择任务。OpenCode 的 [API](https://opencode.ai/docs/build/api) 区分 Session、Permission 和 Event，并标记实验接口。PAP 不采用其接口作为兼容目标。
- [OpenHands 架构](https://docs.openhands.dev/sdk/arch/overview) 将 SDK、Agent Server 和客户端分开。PAP 保持领域与运行时职责，由 Manager 提供服务，桌面负责交互。首期继续使用模块化单体，不引入另一套执行框架。
- [LangGraph 中断说明](https://docs.langchain.com/oss/python/langgraph/interrupts) 提醒恢复时节点从头执行。PAP 对有副作用的操作保留持久记录和幂等检查，未知结果先核查。
- [OpenClaw 架构](https://docs.openclaw.ai/concepts/architecture) 明确事件不重放，出现缺口后刷新状态。PAP 保留持久事件与游标恢复方向，无法续读时重新获取快照。无需引入其网关实现。

以上借鉴设计原则，不复制上游源码或界面素材。UI 使用锁定的 Rune MIT 主题包提供的通用图标。服务端不引入这些外部 Agent 框架。架构决策仍见 [ADR 0007](adr/0007-desktop-first-dual-track.md) 和 [ADR 0010](adr/0010-rune-desktop-rewrite.md)。实施范围与顺序由主线开发计划维护。

## 资源查询运行时

状态为已审定的研究方向，日期为 2026-12-30。实施顺序以 [主线开发计划](DEVELOPMENT_PLAN.md) 为准。本文不授权实现、连接真实账户或启动真实执行器。

### 术语与职责

| 名称 | 负责 | 不负责 |
| --- | --- | --- |
| 固定读取 Fixed read | 通过现有类型化接口读取限定数据 | 不执行任意查询 |
| 查询运行时 Query Runtime | 候选的有界只读查询 | 不签发权限，不执行操作 |
| 查询中间表示 Query IR | 表达类型化查询步骤 | 不授予访问权限 |
| 策略 Policy | 核验主体、资源及字段权限 | 不信任客户端过滤条件 |
| 读取适配器 Read adapter | 在数据源端核验权限并读取允许的数据 | 不扩大授权 |

### 1. 产品决策及取舍

PAP（Personal Agent Platform）是单用户、本地优先、可独立自托管的个人 Agent 平台。Runtime 负责任务生命周期，Gateway 负责能力授权与路由，Rune 提供人机工作台。Memory、Evidence 和 Personal Environment 按既定阶段扩展。先验证单 Agent 的可靠执行，再评估多 Agent 与多设备。Query Runtime 仅为可选研究方向，现有固定读取保持为基线。

Operlith 是独立产品。PAP 不依赖其代码、数据、配置、凭据、存储、运行时、协议、安装或发布。PAP 不建立联合开发或联合版本计划，不启用 Operlith Provider。此前撤回的 Ramag 路线不恢复。

PromQL 的资源选择和 KQL 的阅读顺序可作为交互研究参考。PAP 不承诺兼容这些语言。现有 SQLite 保存可信记录，并提供固定参数读取。PAP 不建设通用 SQL 引擎，不接受 SQL 字符串，也不默认引入外部查询引擎或存储。复杂查询缺少需求证据时继续使用现有接口。

### 2. 固定源码与实验依据

源码基线为 [dff27ab14197ee19c873c4f5f4235605394b3dee](https://github.com/bruceblink/personal-agent-platform/commit/dff27ab14197ee19c873c4f5f4235605394b3dee)。以下链接指向该提交。源码审查与运行测试分别记录。

[gateway.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-runtime/src/gateway.rs#L13-L60) 提供 S3 固定合成 TasksList/SystemMetrics，任务最多 3，提供器输出 1024 字节。它不提供生产资源目录或真实指标。
[policy.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-domain/src/policy.rs#L297-L409) 负责现有 Policy 的签发、消费与复核。查询不得建立旁路或放宽 SyntheticRead。
- [SQLite 存储](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-storage/src/lib.rs#L186-L335) 和 [只读打开接口](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/crates/pap-storage/src/opening.rs#L244-L358) 提供 Task 详情、事件游标与 Outbox 有界读取。更新经事务完成。当前没有通用资源枚举或用户 SQL 接口。
- [historical.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/apps/desktop/src/historical.rs#L14-L19) 与 [Rune lib.rs](https://github.com/bruceblink/personal-agent-platform/blob/dff27ab14197ee19c873c4f5f4235605394b3dee/apps/desktop/rune-du0/src/lib.rs#L1-L14)：64 MiB、128 条每页、显式独立历史快照；history 功能默认关闭。单票据与合成适配器不等于真实后台历史读取。
[PR #90](https://github.com/bruceblink/personal-agent-platform/pull/90) 已合并。源码核对基于上述提交。该次分平台 CI 和本机验证结果见[当时的验收记录](https://github.com/bruceblink/personal-agent-platform/blob/878eec8ac0f42e4a1e232020fdeaed6605d33907/docs/DEVELOPMENT_PLAN.md)。
候选结果包含 schema_version、request_id、source_kind、source_revision、observed_at、authorization_scope、columns、rows、complete、next_cursor、freshness、warnings、usage、evidence_ref。authorization_scope 只保留非秘密摘要。分别表示空结果、未知、陈旧、拒绝、未支持、限额、取消和失败。截断结果不能报告为完整统计。超预算时不生成虚假的精确值。审计只保留必要的查询摘要、版本、主体、耗时、计数和终止原因。错误不泄露不可见资源。
### 3. 候选架构与数据职责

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

### 4. 候选查询接口

若立项，QR1/QR2 可验证结构化 QuerySpec 与 Query IR，包括 Scan、Filter、Project、Limit、Sort、TopK 和基础 Aggregate。后续才评估结构化 MCP 与文本语法。AQL 仅为研究代称。以下示例不可直接调用。

```text
tasks{state="queued"} | count by (state)
events{kind="task_completed"} | limit 20
```

候选语义一次只处理一种资源。支持已登记字段的等值选择、字段选择、稳定排序、limit 和计数。时间范围仅适用于具有明确时间字段的事件，使用 UTC 半开区间。没有时序来源时不提供 range/rate。首期不支持任意连接、子查询、递归、自定义函数、正则、外部 URI、文件路径或 SQL/Shell。缺少可靠枚举接口时拒绝查询。

候选读取采用有界批次。排序中间状态计入预算，TopK 可研究有界堆。读取适配器先核验主体、安全域、资源行和字段权限，再过滤、排序、聚合并生成输出。拒绝时不返回不可见数据。客户端提供的角色、资源 ID、过滤条件和游标不能授予权限。读取和交付前复核撤销、版本与来源。游标绑定查询、来源版本、权限范围及有效期。无法取得一致版本时返回明确错误，不拼接不同代次。异步调用不保证 CPU 或内存隔离。

结果信封候选：schema_version、request_id、source_kind、source_revision、observed_at、authorization_scope（非秘密摘要）、columns、rows、complete、next_cursor、freshness、warnings、usage、evidence_ref。空结果、未知、陈旧、权限拒绝、未支持、限额、取消和失败分别表示。截断或权限受限不能被报告为完整统计；聚合超预算时不伪造精确值。脱敏后的证据仅保留查询摘要、版本、主体、耗时、扫描/输出计数及终止原因，避免记录敏感原始值。错误不泄露不可见资源。

只读查询仍需限制资源和出站。默认拒绝外部调用、跨域合并和出站，不浏览主机文件或扫描网络。MCP 只在后续条件满足时评估结构化目录和查询入口。协议不能代替身份、Policy 或提供器权限。人和 Agent 可共享查询语义，但分别核验主体、配额和审计记录。查询结果中的文字不能触发操作。

### 5. 性能与有界执行

[前置概念验证](QUERY-FEASIBILITY-ASSESSMENT.md) 只验证合成数据分组、结果一致和非法请求拒绝。实验中的域来自测试传参，不能证明 PAP Policy 生效。该实验不等于 QR0 完整研究，也不证明 Rust 或生产性能。

优先使用现有固定读取、索引或有界快照。无证据时不增加长驻线程、后台采集、历史库或跨进程调用。使用同一合成数据比较类型化查询与现有固定接口。

以下数值仅供未来实验讨论。输入 4 KiB、32 个筛选节点、每页 128 行、扫描 10,000 条、输出 256 KiB、并发 2、等待队列 8、时限 250 ms。现有提供器约束更紧时使用更紧的限制。取消须传播到读取端并确认任务结束，之后才释放名额。无法有界停止的调用不得接入。超限或权限拒绝时不回退到无界读取。

未来若获授权，在固定 Rust、构建模式、硬件和同等数据下比较直接读取与候选查询。记录冷热 P50/P95/P99、CPU、峰值内存、扫描和输出字节、拒绝、取消及实际回收。原数值预算仅供研究，不构成服务承诺。阈值需依据实测和明确决策确定。原生界面另按 ADR 0010 验收。

### 6. 分阶段验收与回退

- QR0 是尚未启动的独立研究，需单独授权。先比较类型化查询与固定读取的实际需求、语义、资源开销和权限边界。可研究异构数据、算子、表达方式、运行隔离与合成 MCP。证据不足时保留现有接口。
- QR1 依赖有价值的 QR0 实测、Phase 1-S7 完整验收和明确立项决策。若获批准，再考虑最小资源模型、目录和只读合成数据。缺少枚举接口时明确不支持。
- QR2 以 QR1 验收为前提。若获批准，再验证有界 Query IR、非法输入、撤销、游标、资源及字段权限、取消回收和固定接口对照。
- QR3 以 QR2 和 Phase 2 Gateway/MCP 身份与策略验收为前提。若获批准，再验证合成结构化查询、来源、审计、限额和断开处理。真实个人能力与出站须单独授权。
- QR4 以 QR3 通过为前提。仅在语法收益、等价性及性能证据充分时评估文本入口。名称和兼容承诺另行决定。
- QR5 以 QR2 和 Phase 3/6 对应验收为前提，历史读取还依赖 DU2。按实际需求评估历史事件、指标与证据查询。Rune 查询交互须等待 Manager、DU3 和 D4 对应验收。
- QR6 以 QR3、相关 Phase 2/4/5/7 验收和独立需求评审为前提。外部来源、多设备和独立引擎须单独评估与授权。默认禁用跨域、生产账户和出站访问，不建立跨产品依赖。

上述编号仅说明可能的依赖顺序，尚未排期。每项须记录提交、工具链、平台、测试数据、命令、结果和回退条件。回退时关闭新入口，恢复现有固定读取，保留数据库和历史记录。S4-B、DU2、D4 与发布要求保持不变。

### 7. 证据与决策限制

本文依据固定仓库源码与合成实验。QR0–QR6 和 AQL 为研究代称，语法、预算及阶段范围均需实测和独立决策。当前未授权 QR0，也未启动产品实现。
