# personal-agent-platform

**Personal Agent Platform（PAP）— 个人智能代理平台**

构建一个可自托管、长期运行、能够感知个人数字环境并在授权范围内跨设备完成真实工作的 Agent 平台。SuperBot 提供运行时参考，岛仔提供个人能力参考，Computer Use 扩展受控办公自动化能力。产品不限定灵动岛或任何固定 GUI 形态。

## 当前状态

截至 2026-12-30，PAP 处于 **Agent 基础设施与原生工作台阶段**，工程版本为 `0.1.0`（开发版本，尚无正式 Tag 或 GitHub Release）。

- Phase 0、Phase 0-G、Phase 1-S1/S2/S3/S4-A 与 Phase 1-D1/D2/D3 已验收关闭；S4-B 已验收多个有界子切片，完整 S4、Runtime MVP 与完整桌面产品仍未验收。
- 服务端当前推进 S4-B。固定 Linux App Server 探针已验证无账户启动和每进程 `RLIMIT_NOFILE=128`。生产监督器的安装信任、生命周期、进程组资源限制和完整回收责任仍待所有者决定。S5 Manager / REST / SSE 依赖 S4 验收。[Linux 特权验收](https://github.com/bruceblink/personal-agent-platform/actions/runs/51822207453/job/160211557791)
- 桌面后续采用 Rune。DU1 合成与离屏范围已验收关闭。DU2 的只读历史适配器和 CI 输入范围已合并。下一步接入单个后台读取、窗口交互和来源切换，再验证合成只读快照与三平台原生交互。DU3 评审入口切换与回滚。D4 的 Manager 联调依赖 S5。[DU1 验收记录](docs/PHASE-1-DU1-RUNE-ACCEPTANCE.md)
- 2026-12-30 核对主线 `dff27ab` 的 [Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558738052) 五作业成功。[Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737858) 和 [Rune CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737897) 的 Linux 作业成功，macOS 作业因托管 ARM64 运行器未接单而取消，均执行 0 个步骤。两次工作流整体为 failure。本次文档审查采用本机 Mac 验证，发布要求不变。
- PAP 独立推进服务端与桌面路线；当前没有跨项目联合开发或外部 Worker 集成任务。历史联合设计记录已撤回，不作为产品合同或实施前置。
- 开发与验收使用固定的 Rust 1.101.0，技术基线包括 rusqlite 0.43.0（bundled SQLite）、单用户、本地优先、模块化单体。GPUI Kit 0.13.0 客户端是桌面等价验收基线，Rune 候选使用独立 Workspace 和锁文件。[桌面架构决策](docs/adr/0010-rune-desktop-rewrite.md)
- 唯一长期分支为 main。普通审查、适用 CI、实际安全回归及单一责任主体协调规则不变；详见 [AGENTS.md](AGENTS.md)。
- PAP 保持独立产品与发布周期，不依赖外部产品的源码、运行时或协议。自有代码采用 GPL-3.0-only；商标清查与产品分发策略待确定。

历史验收、在途工作、依赖及下一实施切片以 [主线开发计划](docs/DEVELOPMENT_PLAN.md) 为唯一实施队列。合成探针不代表已交付的真实执行功能。

## 长期发展方向

PAP 独立推进 Agent Runtime、Capability Gateway、Memory、Evidence、Personal Environment 与 Rune Native Workspace。现有固定读取保持为基线。Query Runtime 先研究类型化查询是否带来实际收益，取得明确立项决定后才考虑实施。QR0 需另行授权。QR1 依赖 QR0 实测、Phase 1-S7 完整验收和立项决策。当前 S4-B 和 DU2 的优先级不变。见 [资源查询设计](docs/RESOURCE-QUERY-DESIGN.md) 与 [ADR 0011](docs/adr/0011-resource-query-runtime.md)。

## 安装与发布

当前只支持开发环境中的本地合成 CLI、合成原生工作台和受限历史快照查询。尚无可部署的生产 Manager、Worker、真实 Provider 或容器镜像。

- [本地构建与部署手册](docs/DEPLOYMENT.md)
- [CHANGELOG](CHANGELOG.md)
- [Release 规范](docs/RELEASE.md)

正式版本须在版本准备提交进入 main 后，通过同一提交的 Rust CI、Desktop CI 和适用安全验收，才能创建签名 Tag。当前无正式版本，不应把 Cargo 工程版本或 CI 成功视为 Release。

## 产品架构与实现范围

下图为目标产品架构及当前实现范围，不表示所有模块均已存在于代码库。绿色实线框为已实现的基础能力，蓝色框为下一服务端切片，灰色虚线框为待开发模块。

```mermaid
flowchart TB
    Desktop["GPUI Desktop — D1/D2/D3 已验收"]
    Fixture["合成演示数据"]
    Client["D2 客户端接口 v1"]
    Mock["Mock Backend：合成演示"]
    Snapshot["D3 只读历史快照"]
    Mobile["移动端 Mobile"]
    Web["Web 客户端"]
    Manager["Manager / REST API / SSE"]
    Scheduler["Event Engine / 持久化调度"]
    Memory["长期记忆"]
    CLI["CLI 控制平面"]
    subgraph Core["Agent Runtime 基础内核"]
        Runtime["pap-runtime：Mock Harness 与持久执行"]
        Domain["pap-domain：领域模型与授权"]
        Storage["pap-storage：SQLite / 队列 / Outbox"]
        Runtime --> Domain
        Storage --> Runtime
        Storage --> Domain
    end
    Gateway["Capability Gateway：S3 合成只读"]
    SyntheticTools["tasks.list / system.get_metrics"]
    Adapter["真实 Harness Adapter"]
    Providers["Tasks / System 与个人能力"]
    Worker["Remote Worker / Computer Use"]

    Desktop --> Fixture
    Desktop --> Client
    Client --> Mock
    Client --> Snapshot
    Snapshot --> Storage
    Client -.-> Manager
    Mobile -.-> Manager
    Web -.-> Manager
    Manager -.-> Runtime
    Manager -.-> Scheduler
    Manager -.-> Memory
    Scheduler -.-> Runtime
    CLI --> Storage
    Runtime --> Gateway
    Gateway --> SyntheticTools
    Runtime -.-> Adapter
    Gateway -.-> Providers
    Adapter -.-> Worker

    classDef implemented fill:#dcfce7,stroke:#15803d,color:#14532d,stroke-width:2px
    classDef next fill:#dbeafe,stroke:#2563eb,color:#1e3a8a,stroke-width:2px
    classDef planned fill:#f3f4f6,stroke:#6b7280,color:#374151,stroke-dasharray:5 3
    class CLI,Runtime,Domain,Storage,Gateway,SyntheticTools implemented
    class Desktop,Fixture,Client,Mock,Snapshot implemented
    class Adapter next
    class Mobile,Web,Manager,Scheduler,Memory,Providers,Worker planned
```

当前根 Cargo Workspace 仍有三个共享 Rust 库和一个 CLI 应用；桌面端为独立 `apps/desktop` Workspace。D2 复用 pap-domain 标识和 TaskState；D3 通过 pap-storage 的 ReadOnlySqliteStore 读取显式稳定独立快照，不直接连接活动库或写权威状态；D4 依赖 Manager 联调。真实 Provider、远程设备与办公操作仍待对应阶段。

## 桌面工作台

Rune 任务工作台候选使用合成数据。总览可打开对应任务，详情显示关联事件。以下图片来自 1000 × 720 离屏运行，不代表原生窗口或读屏验收。

![PAP Rune 合成总览离屏截图](docs/screenshots/rune-du1-overview.png)

![PAP Rune 从总览打开任务的离屏截图](docs/screenshots/rune-du1-task.png)

```sh
cargo run --manifest-path apps/desktop/rune-du0/Cargo.toml --locked
```

Rune 候选尚未切换为默认入口。现行 GPUI 客户端仍为默认桌面入口。目标交互见 [任务工作台设计](docs/WORKBENCH-DESIGN.md)。

DU1 受测提交 `800468c` 的 [Rune CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52546223078) 和 [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52546222988) 均通过。Rune 证据限于合成和离屏。Desktop 的 Linux 原生检查属于 GPUI，macOS 仅编译和测试。

DU2 已合并默认关闭的 `history` 库功能。合成快照测试覆盖共享读取适配器、单票据、分页和文件字节不变。单个后台读取、来源切换和原生窗口仍待实现与验收。

### GPUI 桌面工作台（D1/D2/D3 已验收）

![PAP D1 原生桌面工作台实际运行截图](docs/screenshots/desktop-d1-overview.png)

以上为 Sprite Ubuntu 26.04.1 LTS 的独立 Xvfb 会话中运行实际 GPUI 原生窗口所采集的截图（1100 × 760），不是设计图。总览、Agent、任务、系统、事件、设置六页可实际切换；页面明确标记 SYNTHETIC DEMO 和 Manager not connected。资源指标、任务与 Agent 均为固定合成数据；无真实执行、账户访问、数据库写入或在线服务。

```sh
cargo run --manifest-path apps/desktop/Cargo.toml --locked
```

Linux 原生依赖、独立构建、实际窗口烟测及平台边界见 [D1 验收记录](docs/PHASE-1-D1-DESKTOP-ACCEPTANCE.md)。macOS、Windows 原生窗口尚未验收；独立 Desktop CI 包含 Linux 窗口烟测及 macOS 构建测试候选，不以编译替代窗口验收。

D2 的实际任务筛选与详情截图：

![PAP D2 任务筛选与详情实际运行截图](docs/screenshots/desktop-d2-queued-selected.png)

新增版本化只读客户端、任务状态筛选、Agent/Task 详情、异步刷新、加载/空态/错误恢复和刷新代次检查。D2 数据统一来自有界合成快照，不接入 Manager 或真实账户。详见 [D2 验收记录](docs/PHASE-1-D2-CLIENT-ACCEPTANCE.md)；macOS 及 Windows 原生窗口仍未实际验证。

D3 只读历史快照的实际任务详情：

![PAP D3 历史任务详情实际窗口](docs/screenshots/desktop-d3-task.png)

```sh
cargo run --manifest-path apps/desktop/Cargo.toml --locked -- --snapshot /path/to/stable-snapshot.sqlite3 --task task-id --limit 20
```

点击 Read / refresh 显式读取稳定独立 rollback-mode 快照，最大 64 MiB。支持历史任务详情、事件分页、Reset、错误恢复与双向来源切换；历史数据不是实时数据。路径变更需重新启动。没有自动生成快照、活动 WAL 查询、真实写入或执行。见 [D3 验收记录](docs/PHASE-1-D3-READONLY-ACCEPTANCE.md)。

## 已实现功能

- **领域模型（pap-domain）：** Agent、Session、Task、Run、Action、Capability、Grant 与 Evidence；强类型标识、关联校验、独立生命周期、revision、历史重放和终态保护。
- **授权系统：** Policy 与私有 AuthorizedContext，绑定签发者、策略版本、主体、能力版本、资源、参数及预算；支持授权撤销、过期拒绝、一次性消费、防重放及执行前复核。目前仅 Sandbox 的 SyntheticRead 可授权执行；Personal、Development、Office、System 安全域尚不开放真实执行。
- **合成执行（pap-runtime）：** 确定性 Mock Harness，单 Task、单 Run、单 Action 闭环；逻辑时间、成功/失败/超时/取消/输出超限；并发、队列、输入输出字节、时长与成本准入。逻辑预算不等于 OS 资源隔离，成本预留不等于实际账单。
- **合成 Capability Gateway（pap-runtime）：** 固定 `tasks.list` 与 `system.get_metrics`，复用 Policy、一次性授权与实体生命周期，规范参数字节、逻辑资源预算、拒绝优先与有界进程内审计。尚未接入持久化能力审计或真实 Harness。见 [S3 验收记录](docs/PHASE-1-S3-GATEWAY-ACCEPTANCE.md)。
- **Harness 协议基础（S4-A）：** 固定 Codex 0.167.0，有界 JSONL、初始化与请求关联、输出预算、仅拒绝审批、取消应答及独立终态；不启动真实进程、不提供隔离或资源回收证明。[PR #24](https://github.com/bruceblink/personal-agent-platform/pull/24) 已合并，主线验收见 [S4 验收记录](docs/PHASE-1-S4-HARNESS-ACCEPTANCE.md)。
- **持久队列与 SQLite（pap-storage）：** migration 1、WAL、FULL 同步、外键、完整性与 Schema 校验、持久配置恢复、显式初始化、已有库打开、严格只读快照、幂等提交、每 Agent 串行、全局并发、队列及成本预留。默认配置为 64 个 Agent、10,000 个保留任务、256 个排队任务、4 个全局活动任务；可由 StoreLimits 配置，不是产品固定容量。
- **恢复与一致性：** 原子记录执行意图；显式恢复中断任务为 OutcomeUnknown，保持资源占用直到核验结果和回收证据；generation 拒绝迟到写入。排队取消可以终结，运行中 Cancelling 只是取消意图。未知结果不自动重放。并发写锁冲突通过 Busy 回归验证，不吞掉错误或增加生产超时。
- **事件与事务 Outbox：** 事件、状态和资源变更同事务提交；稳定事件 ID、游标分页、重放、单事件幂等 ACK。尚无外部事件投递器，不承诺外部副作用 exactly-once。
- **CLI 控制平面（apps/cli）：** submit、get、events、ack、cancel；参数预检、稳定错误分类、完整 usage、缺失库不隐式创建。get/events 只读稳定独立快照，最大 64 MiB 输入镜像；其余三项显式写入已有权威库。
- **真实协议验证：** 固定 Codex 0.167.0 在隔离 Linux 环境与本地合成模型进行 10 项真实协议检查，包括握手、流事件、审批拒绝、只读和网络限制、中断及独占 App Server 关闭后进程回收。interrupted 不等于后代进程已退出。该探针不是已经接入 Runtime 的生产 Harness Adapter。

[领域与授权合同](docs/DOMAIN-CONTRACTS.md) · [持久化验收](docs/PHASE-1-PERSISTENCE-ACCEPTANCE.md) · [S1 验收](docs/PHASE-1-S1-OPENING-ACCEPTANCE.md) · [S2 验收](docs/PHASE-1-S2-CLI-ACCEPTANCE.md)

## 开发进度

### Phase 0 与 Phase 1 — Agent Runtime MVP

- [x] Phase 0 — 架构初始化、领域模型、授权 Mock 与限定 Linux 真实协议验证。
- [x] Phase 0-G — 单一主线治理（按所有者政策变更关闭，不代表新增不可信代码隔离证明）。
- [x] Phase 1-S1 — SQLite 初始化与打开合同（PR #14、#15）。
- [x] Phase 1-S2 — CLI 合同与完整回归（PR #16、#17、#18）。
- [x] 主线并发竞争回归修复与验收（PR #19）。
- [x] Phase 1-S3 — Capability Gateway 与 Tasks/System（PR #23，主线验收通过）。
- [ ] **Phase 1-S4 — 固定 Harness Adapter 与真实进程生命周期：** S4-A 已验收；S4-B 传输、发行包校验和归档密封已验收，安全暂存、真实只读 tmpfs、最小权限布局冻结、独占直接子进程、namespace 身份、固定子进程降权/资源核验、继承 FD 边界、root/cwd 身份、固定合成根挂载白名单、冻结包挂载合同及固定 Loopback 网络拓扑与单播策略路由核验、固定执行入口 ELF 格式核验与固定合成程序最小执行验证、固定合成可执行安装冻结与运行时身份核验、固定发行包执行前入口身份绑定、固定三入口只读执行视图、固定 App Server 启动合同与运行中身份核验、main-only 无账户启动 smoke 子切片已验收；生产级 Launcher、持续网络/FD 安全、aggregate 资源限额、协议 driver、独占 supervisor 与完整进程树回收仍待完成，保留 S4-C/D。
- [ ] Phase 1-S5 — Manager、REST/CLI 与 SSE。
- [ ] Phase 1-S6 — 持久化调度器。
- [ ] Phase 1-S7 — 完整 MVP 验收。

### 桌面端提前实施轨

- [x] Phase 1-D1 — 最小原生桌面工作台（PR #22，主线验收通过）。
- [x] Phase 1-D2 — 合成交互与客户端合同（PR #25、#27，主线验收通过）。
- [x] Phase 1-D3 — 接入现有只读快照能力（PR #29，主线验收通过）。
- [x] DU0 — Rune 合成与离屏范围验收通过。
- [x] DU1 — 任务工作台合成与离屏范围已验收关闭。真实窗口与历史快照仍待验收。
- [ ] DU2 — 只读历史适配器已合并。继续验证后台读取、来源切换、合成只读快照及三平台原生交互。
- [ ] DU3 — 等价验收和回滚演习通过后，再评审入口切换。
- [ ] Phase 1-D4 — Manager REST/SSE 联调（依赖 S5 对应服务端验收）。

D1–D3 不等待完整 Runtime MVP；真实 Manager 集成依赖实际服务端合同及授权。优先 macOS 原生窗口效果，Sprite 用于 Linux 开发验证。展示数据必须标明来源，未接入的真实操作保持不可用。

### 后续产品阶段

- [ ] Phase 2 — Personal Capabilities：真实个人能力及相关授权。
- [ ] Phase 3 — Event-driven Automation：事件引擎与自动化。
- [ ] Phase 4 — Remote Worker：远程设备、身份与可靠执行。
- [ ] Phase 5 — Computer Use：受控计算机及办公操作。
- [ ] Phase 6 — Rune Desktop，在 D1–D4 和 DU0–DU3 验收基础上完善桌面产品。
- [ ] Phase 7 — Productization：产品化及交付。

长期记忆、真实大模型 Provider、多 Action 编排、多 Agent 协作和移动端等尚未实现；不将设计图或协议探针视为实际产品交付。后续各阶段的详细范围与退出条件见 [开发计划](docs/DEVELOPMENT_PLAN.md)。

## 仓库结构

```text
personal-agent-platform/
├── apps/
│   ├── cli/              # pap-cli 包；pap-storage 可执行文件
│   └── desktop/          # pap-desktop，保留 GPUI 演示及独立 Workspace 与锁文件
│       └── rune-du0/     # Rune 候选，使用独立 Workspace 与锁文件
├── crates/
│   ├── pap-domain/
│   ├── pap-runtime/
│   └── pap-storage/
├── docs/                 # 设计、计划、ADR 与验收证据
├── scripts/
├── .github/
├── Cargo.toml
└── Cargo.lock
```

组织方式参考 [Kortix CompanyOS](https://github.com/kortix-ai/CompanyOS/tree/a0b75dd4ce01835d6b4865aea078ae5e266dd6d9)；不引入其实现或技术栈。Desktop 已创建，根 Workspace 成员不变；Manager、Worker、跨应用测试和部署设施按实际阶段增加，不预建空模块。详见 [ADR 0006](docs/adr/0006-workspace-application-boundaries.md)。

## CLI

`pap-storage` 仅用于可信本地 host 的合成控制平面。五项命令保留原位置参数；查询与变更必须使用不同的目标路径。

```sh
cargo run -p pap-cli --bin pap-storage --locked --offline -- --help
cargo run -p pap-cli --bin pap-storage --locked --offline -- events /path/to/snapshot.sqlite3 0 100
cargo run -p pap-cli --bin pap-storage --locked --offline -- get /path/to/snapshot.sqlite3 task-id
```

events/get 仅接受可信 host 提供的稳定独立 rollback-mode 快照，最大 64 MiB；查询为历史快照，不是实时 WAL 查询。由有权限的 host 另行生成一致快照，例如使用 SQLite 的 VACUUM INTO 创建尚不存在的输出文件；完成后保持该快照稳定，禁止直接复制活动数据库。生成快照属于独立受控操作，不计作 CLI 只读查询。不得将快照作为权威数据库提交任务或取消。ack/cancel/submit 写入已有权威数据库，不创建库。完整命令、错误分类、边界与验收见 [S2 合同与验收](docs/PHASE-1-S2-CLI-ACCEPTANCE.md)。

## 文档

- [产品与系统架构设计 v0.1](docs/DESIGN.md)
- [主线开发计划与验收](docs/DEVELOPMENT_PLAN.md)
- [变更日志](CHANGELOG.md)
- [本地构建与部署手册](docs/DEPLOYMENT.md)
- [Release 规范](docs/RELEASE.md)
- [开发代理工作约束](AGENTS.md)
- [Phase 0 验收与证据](docs/PHASE-0-ACCEPTANCE.md)
- [Phase 1 持久化切片验收](docs/PHASE-1-PERSISTENCE-ACCEPTANCE.md)
- [Phase 1-S1 SQLite 初始化与打开合同](docs/PHASE-1-S1-OPENING-ACCEPTANCE.md)
- [Phase 1-S2 CLI 合同与完整回归](docs/PHASE-1-S2-CLI-ACCEPTANCE.md)
- [持久 Runtime 决策 ADR 0005](docs/adr/0005-durable-mock-runtime.md)
- [桌面优先双轨决策 ADR 0007](docs/adr/0007-desktop-first-dual-track.md)
- [Phase 1-D1 桌面工作台验收](docs/PHASE-1-D1-DESKTOP-ACCEPTANCE.md)
- [Phase 1-D2 客户端合同与交互验收](docs/PHASE-1-D2-CLIENT-ACCEPTANCE.md)
- [Phase 1-D3 历史快照验收](docs/PHASE-1-D3-READONLY-ACCEPTANCE.md)
- [Phase 1-S4-B 传输验收](docs/PHASE-1-S4-B-TRANSPORT-ACCEPTANCE.md)
- [Phase 1-S4-B 固定发行包验收](docs/PHASE-1-S4-B-PACKAGE-ACCEPTANCE.md)
- [Phase 1-S4-B 归档密封验收](docs/PHASE-1-S4-B-SEALED-ARCHIVE-ACCEPTANCE.md)
- [Phase 1-S4-B 安全暂存验收](docs/PHASE-1-S4-B-STAGING-ACCEPTANCE.md)
- [Phase 1-S4-B 挂载身份校验验收](docs/PHASE-1-S4-B-MOUNT-VIEW-ACCEPTANCE.md)
- [Phase 1-S4-B 真实只读挂载验收](docs/PHASE-1-S4-B-MOUNT-PROBE-ACCEPTANCE.md)
- [Phase 1-S4-B 最小权限准备与冻结验收](docs/PHASE-1-S4-B-INSTALL-LAYOUT-ACCEPTANCE.md)
- [Phase 1-S4-B 独占直接子进程与 pidfd 验收](docs/PHASE-1-S4-B-OWNED-CHILD-ACCEPTANCE.md)
- [Phase 1-S4-B Namespace 身份与监督器归属验收](docs/PHASE-1-S4-B-NAMESPACE-ACCEPTANCE.md)
- [Phase 1-S4-B 固定子进程凭据与资源限额验收](docs/PHASE-1-S4-B-CHILD-PROFILE-ACCEPTANCE.md)
- [Phase 1-S4-B 继承文件描述符边界验收](docs/PHASE-1-S4-B-FD-BOUNDARY-ACCEPTANCE.md)
- [Phase 1-S4-B 文件系统根与工作目录验收](docs/PHASE-1-S4-B-ROOT-SCOPE-ACCEPTANCE.md)
- [Phase 1-S4-B 固定合成根挂载白名单验收](docs/PHASE-1-S4-B-SYNTHETIC-MOUNT-ALLOWLIST-ACCEPTANCE.md)
- [Phase 1-S4-B 固定冻结发行包挂载绑定验收](docs/PHASE-1-S4-B-FROZEN-PACKAGE-MOUNT-ACCEPTANCE.md)
- [Phase 1-S4-B 固定 Loopback 网络拓扑核验](docs/PHASE-1-S4-B-LOOPBACK-NETWORK-ACCEPTANCE.md)
- [Phase 1-S4-B 固定执行入口 ELF 格式核验](docs/PHASE-1-S4-B-EXECUTABLE-PROFILE-ACCEPTANCE.md)
- [Phase 1-S4-B 固定合成程序最小执行验证](docs/PHASE-1-S4-B-SYNTHETIC-MINIMAL-ENTRY-ACCEPTANCE.md)
- [Phase 1-S4-B 固定合成可执行安装冻结与运行时身份核验](docs/PHASE-1-S4-B-SYNTHETIC-FROZEN-IDENTITY-ACCEPTANCE.md)
- [Phase 1-S4-B 固定发行包执行前入口身份绑定](docs/PHASE-1-S4-B-FROZEN-ENTRYPOINT-BINDING-ACCEPTANCE.md)
- [Phase 1-S4-B 固定三入口只读执行视图](docs/PHASE-1-S4-B-FIXED-EXECUTABLE-VIEW-ACCEPTANCE.md)
- [Phase 1-S4 Harness 验收](docs/PHASE-1-S4-HARNESS-ACCEPTANCE.md)
- [Phase 1-S3 Capability Gateway 验收](docs/PHASE-1-S3-GATEWAY-ACCEPTANCE.md)
- [领域与授权合同](docs/DOMAIN-CONTRACTS.md)
- [威胁模型](docs/THREAT-MODEL.md)
- [固定上游来源与许可边界](docs/UPSTREAM-REFERENCES.md)
- [Codex 隔离协议探针](docs/CODEX-PROTOCOL-PROBE.md)

## 参考项目

[SuperBot](https://github.com/davidondrej/superbot) · [岛仔](https://github.com/Renly1994/xiaotang-daozai) · [Arcane](https://github.com/getarcaneapp/arcane) · [Svix](https://github.com/svix/svix-webhooks) · [Unkernel](https://github.com/pithings/unkernel) · [GPUI Kit](https://github.com/longbridge/gpui-kit)

当前仓库不包含主机凭据或生产服务。持久化路径仍只运行合成 Mock；生产 Harness、真实 Provider、定时任务、REST/SSE、Worker 和完整 GUI 尚未完成；D1/D2 已验收合成工作台，D3 历史快照只读能力已验收。原始 MockHarness 是测试模拟器；持久执行入口为 `durable::execute_next` / `execute_claim`，需要当前 Policy 授权。适用前提与实际运行结果见验收记录。

## 开发检查

```text
cargo fetch --locked
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

以上为根服务端 Workspace 检查。桌面端另行执行 `cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check`、`cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings` 和 `cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline`；原生窗口烟测使用 `bash apps/desktop/scripts/smoke.sh` 与 `bash apps/desktop/scripts/history-smoke.sh`（先构建 history_fixture 示例），需要已构建的程序和 Linux 图形依赖。首次检查前需要获取锁定依赖；获取后可执行离线检查。CI 覆盖 Linux、macOS 和 Windows。现行特权 Codex 协议作业限制为 main push/dispatch；PR 检查脚本语法，协议 skipped 不计为通过。该触发约束不证明任意不可信 PR 的隔离；当前采用获授权可信维护者流程，不以分支保护为前置条件，实际隔离与证据核验要求保留。

## 合成恢复示例

为示例指定一个尚不存在的数据库路径，保留已有数据：

```text
cargo run -p pap-storage --example recovery --locked --offline -- /tmp/pap-demo.sqlite3
```

示例持久提交两个任务，领取第一个后重新打开数据库，将不确定执行转为 `OutcomeUnknown`。它验证同 Agent 的后续任务仍被阻塞，再以明确标注的合成证据结束第一个任务，执行第二个并逐条确认 Outbox。进程直接退出、不运行析构的情况另由集成测试验证。

## 许可证

本项目自有代码和文档采用 [GNU General Public License version 3](LICENSE)（SPDX：`GPL-3.0-only`）。第三方材料保留其原有版权声明和许可证。2026-12-13 核查时 GitHub 仓库实际可见性为 Public；这不代表已完成正式发布、产品分发或商标审查。仓库可见性变更另行授权。
