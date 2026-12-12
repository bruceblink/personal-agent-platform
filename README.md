# personal-agent-platform

**Personal Agent Platform（PAP）— 个人智能代理平台**

构建一个可自托管、长期运行、能够感知个人数字环境并在授权范围内跨设备完成真实工作的 Agent 平台。SuperBot 提供运行时参考，岛仔提供个人能力参考，Computer Use 扩展受控办公自动化能力。产品不限定灵动岛或任何固定 GUI 形态。

## 当前状态

截至 2026-12-12，PAP 处于 **Agent 基础设施与原生工作台阶段**。Phase 0、S1、S2、S3、S4-A、D1、D2 与 D3 已验收。S4-B 有界传输和固定发行包校验已验收。D3 [PR #29](https://github.com/bruceblink/personal-agent-platform/pull/29) 与 S4-B 归档密封 [PR #30](https://github.com/bruceblink/personal-agent-platform/pull/30) 已合并，组合主线 `6ff799a793f4e552d0889cef95aa729ea7ba32c6` 的 [Rust CI 48677094588](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094588) Linux 172、macOS/Windows 各144、固定隔离协议10项，[Desktop CI 48677094498](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094498) Linux/macOS 各27及 Linux 原生 D1/D2/D3、WAL/X11/文件字节不变验证均成功。 S4-B [PR #31](https://github.com/bruceblink/personal-agent-platform/pull/31) 已合并并完成安全暂存、挂载身份检查及真实只读 tmpfs 子切片验收。main `b6d9bd9b793ec9c6cb95d8c96659e9bb210b7991` 的 [Rust CI 48681180287](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287) Linux Workspace 185 + parser 3、macOS/Windows 各144、既有固定隔离协议10项；[Desktop CI 48681180346](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180346) Linux/macOS 各27及 Linux D1/D2/D3、WAL/X11/文件字节不变均成功。[真实挂载 job 149632135003](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287/job/149632135003) 实际验证52条目、540530246字节、superblock ro 和内核 EROFS，未执行包内程序。[PR #33](https://github.com/bruceblink/personal-agent-platform/pull/33) 最小权限准备与只读冻结子切片已验收关闭。main `63a95bd0d1e5a306b5b05466ff400c649938ddb7`，[Rust CI 48708618849](https://github.com/bruceblink/personal-agent-platform/actions/runs/48708618849) Linux Workspace191+parser3、macOS/Windows 各144、既有隔离协议10项；[Desktop CI 48708618842](https://github.com/bruceblink/personal-agent-platform/actions/runs/48708618842) 两平台各27，Linux D1/D2/D3、WAL/X11/文件字节不变通过。[真实挂载 job 149726016846](https://github.com/bruceblink/personal-agent-platform/actions/runs/48708618849/job/149726016846) 原52条目只读暂存与新52条目三入口模式冻结均通过，仍 noexec、superblock ro、EROFS。该结果不证明真实 Harness 执行。[PR #35](https://github.com/bruceblink/personal-agent-platform/pull/35) Linux 独占直接子进程与 pidfd 回收子切片已验收关闭。main `d546840f5b1d2c503775f51e1aee3053bddf1f42`，[Rust CI 48717430857](https://github.com/bruceblink/personal-agent-platform/actions/runs/48717430857) Linux Workspace200+parser3、macOS/Windows各144、原隔离协议10项和两个真实只读 mount 场景；[Desktop CI 48717430852](https://github.com/bruceblink/personal-agent-platform/actions/runs/48717430852) 两平台各27，Linux D1/D2/D3/WAL/X11/文件字节不变均通过。直接子进程退出并非完整进程树回收证据。[PR #37](https://github.com/bruceblink/personal-agent-platform/pull/37) 真实 namespace 身份与监督器直接子进程归属子切片已验收关闭。main `4d5060186e76a746e9c3d9469fa30987133f259e`，[Rust CI 48725012495](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012495) Linux Workspace206+parser3、macOS/Windows各144、原隔离协议10项、两个真实 mount 和新 namespace probe；[Desktop CI 48725012468](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012468) 两平台各27，Linux 原生 D1/D2/D3/WAL/X11/fixture bytes 均通过。[真实 namespace job149780291051](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012495/job/149780291051) 已实际核验五类身份、PID1、同 scope、foreign mount 拒绝及直接回收。[PR #39](https://github.com/bruceblink/personal-agent-platform/pull/39) 固定子进程凭据与 per-process 资源限额核验子切片已验收关闭。main `ab84ef1e01129f285a844894bef6030d5ce8afbe`，[Rust CI 48731414556](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414556) Linux Workspace213+parser3、macOS/Windows各144、原协议10项及两个真实 mount、namespace 与新 profile；[Desktop CI 48731414545](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414545) 两平台各27及 Linux native/WAL/X11/fixture bytes 均通过。[真实降权 job149801401420](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414556/job/149801401420) 实际验证固定 UID/GID、五零能力集、NoNewPrivs、五组 RLIMIT，root/错误 NOFILE 拒绝及直接回收。该配置非真实 Harness 容量或 aggregate 限额证明。[PR #41](https://github.com/bruceblink/personal-agent-platform/pull/41) 继承 stdio 文件描述符边界核验子切片已验收关闭。main `e00082fff9130a2b84e4d9a1eccdd65cbdfb774f`，[Rust CI 48788358275](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358275) Linux Workspace218+parser3、macOS/Windows各144、原协议10项、两个真实 mount、namespace、profile 和新 FD probe；[Desktop CI 48788358276](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358276) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实 FD job149994512579](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358275/job/149994512579) 实际确认三匿名管道 identity/方向、错误 transport 与额外 FD 拒绝、直接回收。[PR #43](https://github.com/bruceblink/personal-agent-platform/pull/43) 文件系统根与工作目录身份子切片已验收关闭。main `6ced9fac2dc6e58975f5bc5286b429c4789e43aa`，[Rust CI 48794907624](https://github.com/bruceblink/personal-agent-platform/actions/runs/48794907624) Linux Workspace223+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD 和新 root scope；[Desktop CI 48794907646](https://github.com/bruceblink/personal-agent-platform/actions/runs/48794907646) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实 root job150017375441](https://github.com/bruceblink/personal-agent-platform/actions/runs/48794907624/job/150017375441) 已实际 pivot_root/detach old-root、固定 /work、共享根及错误 cwd 拒绝、stdio 与直接回收。[PR #45](https://github.com/bruceblink/personal-agent-platform/pull/45) 固定合成根挂载白名单子切片已验收关闭。main `9016d3c1dac07b7993887836688676b089be50f5`，[Rust CI 48799504846](https://github.com/bruceblink/personal-agent-platform/actions/runs/48799504846) Linux Workspace229+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD/root scope 和新合成挂载白名单；[Desktop CI 48799504918](https://github.com/bruceblink/personal-agent-platform/actions/runs/48799504918) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过，macOS 重跑实际成功。[真实 mount job150033430007](https://github.com/bruceblink/personal-agent-platform/actions/runs/48799504846/job/150033430007) 实际核验三挂载、父挂载身份、private propagation、/usr 只读视图、额外挂载拒绝及恢复、子进程挂载范围。[PR #47](https://github.com/bruceblink/personal-agent-platform/pull/47) 固定冻结发行包安装位置与挂载身份绑定子切片已验收关闭。main `966836a47665f9251f8e8d568660249112e29f95`，[Rust CI 48817763253](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763253) Linux Workspace236+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD/root scope、合成挂载白名单及新冻结安装树；[Desktop CI 48817763292](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763292) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实冻结安装树 job150097990813](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763253/job/150097990813) 实际核验固定52条目、三挂载、noexec、包 superblock ro、EROFS、错误替换挂载及额外根目录拒绝、根预算与恢复、无宿主 /usr。冻结安装树未授权执行。[PR #49](https://github.com/bruceblink/personal-agent-platform/pull/49) 固定 Loopback 网络拓扑与单播策略路由核验子切片已验收关闭。main `341c423a128c1e8b539dc1bb470f0d54c6a8421d`，[Rust CI 48906998587](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998587) Linux Workspace249+parser3、macOS/Windows各144、原协议10项及既有特权探针；[Desktop CI 48906998475](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998475) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实网络 job150412391929](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998587/job/150412391929) 实际核验私有 PID1/降权独占子进程网络范围、IPv4-only、IPv4/IPv6 单播策略、非法接口/地址/路由/组播路由拒绝及恢复、合成 TCP 与外部 netns 身份不变。该结果仅为受控时点观察，不证明持续网络隔离、任意 socket family/继承 socket 安全或完整进程树回收。 [PR #51](https://github.com/bruceblink/personal-agent-platform/pull/51) 固定执行入口 ELF 格式核验子切片已验收关闭。main `db8a16057b9dab5f3a3f6e05d5e62958d49abff8`，[Rust CI 48924871625](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871625) 五作业通过，Linux Workspace254+parser3、macOS/Windows各144、固定协议10项；[Desktop CI 48924871652](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871652) 两平台各27，Linux 原生 D1/D2/D3、WAL 和快照字节完整性通过。[真实特权 job150472792739](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871625/job/150472792739) 实际验证 `PAP_FROZEN_EXECUTABLE_PROFILE=PASS entries=3 noexec=true`，保留全部旧挂载、namespace、profile、FD、root/cwd、网络验收。该结果只证明固定 ELF 格式和冻结安装绑定，不证明实际执行、可信 Launcher 或完整隔离。 [PR #53](https://github.com/bruceblink/personal-agent-platform/pull/53) 固定合成程序最小执行验证子切片已验收关闭。main `532317996e4c02ddf3bd73b16132e66fbbe61261` 与受测候选树 `1311786744f641f45a63ff44d55c4373177f664f` 一致；[Rust CI 48937693678](https://github.com/bruceblink/personal-agent-platform/actions/runs/48937693678) 五作业成功，Linux Workspace254+parser3+新例程2、macOS/Windows各144、固定协议10项；[Desktop CI 48937693685](https://github.com/bruceblink/personal-agent-platform/actions/runs/48937693685) 两平台各27、Linux 原生 D1/D2/D3/WAL/X11/快照字节完整性通过。[真实特权 job 150514889901](https://github.com/bruceblink/personal-agent-platform/actions/runs/48937693678/job/150514889901) 两个新增 PASS marker 实际出现，核验固定摘要、错误摘要拒绝、readiness、固定 profile/stdio/root/mount/loopback、自然直接子进程回收、入口及外部环境不变。仅证明固定 Linux x86-64 合成程序的一次受控执行；不授权执行冻结发行包，不证明真实 Harness、持续隔离或任意进程树回收。 [PR #55](https://github.com/bruceblink/personal-agent-platform/pull/55) 固定合成可执行安装冻结与运行时身份核验子切片已验收关闭。main `cba36df1cf68298733a62b88699e48155af42d27` 与受测候选 tree `4cdb786edf3dd4c0d903ca4ae798c9d792ac8235` 一致；[Rust CI 48951062972](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062972) 五作业成功，Linux Workspace257+parser3+example2、macOS/Windows各144、固定协议10项；[Desktop CI 48951062993](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062993) 两平台各27、Linux 原生 D1/D2/D3/WAL/X11/fixture bytes PASS。[真实特权 job 150558147588](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062972/job/150558147588) 实际核验 `PAP_SYNTHETIC_ROOT_FROZEN=PASS` 和 `PAP_SYNTHETIC_FROZEN_IDENTITY=PASS`，root mount/superblock ro、EROFS、运行中身份绑定、同字节异 inode 拒绝、两个直接子进程自然退出回收及回收后拒绝；保留旧门禁。仅限固定合成程序，不证明原子 exec FD 绑定、真实 Harness、完整进程树回收或持续隔离。 完整 S4-B 仍需真实 Harness 最小执行入口、可信 Launcher、独占 supervisor、持续网络/FD 安全、aggregate 资源限制及协议 driver。 完整 Runtime MVP 尚未验收。 [PR #59](https://github.com/bruceblink/personal-agent-platform/pull/59) 固定三入口只读执行视图子切片已验收关闭。main `561715280e3afe8a7a1df7d37bf19f2d7cf13561` 与候选 tree `0c2ec0ea3f70470459349c2ea2f302180279eb6f` 一致；[Rust CI 48977477717](https://github.com/bruceblink/personal-agent-platform/actions/runs/48977477717) 五作业成功，Linux Workspace259+parser3+example2、macOS/Windows各144、固定协议10项；[Desktop CI 48977477732](https://github.com/bruceblink/personal-agent-platform/actions/runs/48977477732) 两平台各27及 Linux D1/D2/D3/WAL/X11/fixture bytes PASS。[真实特权 job 150642179908](https://github.com/bruceblink/personal-agent-platform/actions/runs/48977477717/job/150642179908) 实际核验 `PAP_FROZEN_EXEC_VIEW=PASS`、`PAP_FROZEN_EXEC_VIEW_NEGATIVE=PASS`、七挂载、原始包/第二目录 noexec、三文件只读 exec、额外挂载与 flags 变更拒绝及恢复；保留旧门禁，未执行任何包内程序。

- 技术基线：Rust 1.100.1、rusqlite 0.43.0（bundled SQLite）、单用户、本地优先、模块化单体；桌面端固定 GPUI Kit 0.13.0（独立锁文件）。
- 最近功能验收通过主线提交：[966836a47665f9251f8e8d568660249112e29f95](https://github.com/bruceblink/personal-agent-platform/commit/966836a47665f9251f8e8d568660249112e29f95)。
- 最近主线 Rust CI：Linux Workspace 236、parser 3、macOS/Windows 各144、固定隔离协议10项、两个真实 tmpfs、namespace/profile/FD、root/cwd、合成挂载白名单与冻结安装树均通过。D2 已完成 PR #25 功能与 [PR #27](https://github.com/bruceblink/personal-agent-platform/pull/27) 烟测时序修复验收，合并提交 `02d5a2333861a54c9cae92b04f2a0634dcdd7f58`；[Rust CI 48505943754](https://github.com/bruceblink/personal-agent-platform/actions/runs/48505943754) Linux 157、macOS/Windows 各 144 项、固定隔离协议 10 项，[Desktop CI 48505943680](https://github.com/bruceblink/personal-agent-platform/actions/runs/48505943680) Linux/macOS 各 15 项、Linux 原生交互均通过。
- 唯一长期分支为 main；临时 PR 分支通过普通审查和 CI 后合并并清理。PR #19 已合并源分支不再出现在 2026-12-09 的分支核查中。不要求 GitHub 分支保护或 Rulesets，不取消实际隔离、权限和证据要求。
- 独立于 Ramag Platform、Diskloom 和 ForgeLab；自有代码采用 GPL-3.0-only。正式名称已确认，商标清查、商业化及分发策略待确定。

实施以 [主线开发计划 v0.6](docs/DEVELOPMENT_PLAN.md) 与 [ADR 0007](docs/adr/0007-desktop-first-dual-track.md) 为准。主线恢复已在 [S2 验收记录](docs/PHASE-1-S2-CLI-ACCEPTANCE.md) 收口；桌面提前开发不改变原服务端依赖、安全和 CI 门禁。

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

## 桌面工作台（D1/D2/D3 已验收）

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
- [ ] **Phase 1-S4 — 固定 Harness Adapter 与真实进程生命周期：** S4-A 已验收；S4-B 传输、发行包校验和归档密封已验收，安全暂存、真实只读 tmpfs、最小权限布局冻结、独占直接子进程、namespace 身份、固定子进程降权/资源核验、继承 FD 边界、root/cwd 身份、固定合成根挂载白名单、冻结包挂载合同及固定 Loopback 网络拓扑与单播策略路由核验、固定执行入口 ELF 格式核验与固定合成程序最小执行验证、固定合成可执行安装冻结与运行时身份核验、固定发行包执行前入口身份绑定、固定三入口只读执行视图已验收；可信隔离 Launcher、持续网络/FD 安全、aggregate 资源限额、独占 supervisor 及 driver 待完成，保留 S4-C/D。
- [ ] Phase 1-S5 — Manager、REST/CLI 与 SSE。
- [ ] Phase 1-S6 — 持久化调度器。
- [ ] Phase 1-S7 — 完整 MVP 验收。

### 桌面端提前实施轨

- [x] Phase 1-D1 — 最小原生桌面工作台（PR #22，主线验收通过）。
- [x] Phase 1-D2 — 合成交互与客户端合同（PR #25、#27，主线验收通过）。
- [x] Phase 1-D3 — 接入现有只读快照能力（PR #29，主线验收通过）。
- [ ] Phase 1-D4 — Manager REST/SSE 联调（依赖 S5 对应服务端验收）。

D1–D3 不等待完整 Runtime MVP；真实 Manager 集成依赖实际服务端合同及授权。优先 macOS 原生窗口效果，Sprite 用于 Linux 开发验证。展示数据必须标明来源，未接入的真实操作保持不可用。

### 后续产品阶段

- [ ] Phase 2 — Personal Capabilities：真实个人能力及相关授权。
- [ ] Phase 3 — Event-driven Automation：事件引擎与自动化。
- [ ] Phase 4 — Remote Worker：远程设备、身份与可靠执行。
- [ ] Phase 5 — Computer Use：受控计算机及办公操作。
- [ ] Phase 6 — GPUI Desktop：在提前交付的 D1–D4 基础上完善完整桌面产品。
- [ ] Phase 7 — Productization：产品化及交付。

长期记忆、真实大模型 Provider、多 Action 编排、多 Agent 协作和移动端等尚未实现；不将设计图或协议探针视为实际产品交付。后续各阶段的详细范围与退出条件见 [开发计划](docs/DEVELOPMENT_PLAN.md)。

## 仓库结构

```text
personal-agent-platform/
├── apps/
│   ├── cli/              # pap-cli 包；pap-storage 可执行文件
│   └── desktop/          # pap-desktop；独立 Workspace 与 Cargo.lock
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

本项目自有代码和文档采用 [GNU General Public License version 3](LICENSE)（SPDX：`GPL-3.0-only`）。第三方材料保留其原有版权声明和许可证。仓库仍为私有；许可证选择不代表立即公开仓库。
