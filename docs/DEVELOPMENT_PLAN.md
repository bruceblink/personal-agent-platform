# Personal Agent Platform — 主线开发计划

版本：v0.6
2026-12-30 本次审查的代码基线为 `dff27ab14197ee19c873c4f5f4235605394b3dee`。[PR #90](https://github.com/bruceblink/personal-agent-platform/pull/90) 已合并。

**2026-12-29 工具链决定。** 开发、验收和 CI 固定使用 [Rust 1.101.0](https://blog.rust-lang.org/2026/12/24/Rust-1.101.0/)。该版本为本次核对的官方稳定版。此决定更新 [ADR 0010](adr/0010-rune-desktop-rewrite.md) 中 Rust 1.100.1 的当前工具链约束。ADR 和既有验收记录保留原测试版本。各 Cargo 清单声明的最低版本 `rust-version = "1.100.1"` 保持不变。本次不更新依赖或锁文件。

Phase 0 / 0-G、服务端 S1–S3 / S4-A，以及 GPUI 桌面的 D1–D3 已验收。当前工程版本为 `0.1.0`，尚无正式发布。

| 开发方向 | 当前状态 | 下一步及前置 |
| --- | --- | --- |
| 服务端 | S4-B 仍在进行。固定 Linux App Server 探针已有启动、传输和每进程文件描述符上限证据 | 所有者仍须决定生产监督器的安装信任、生命周期、如何限制 App Server 及全部后代的资源用量，以及完整回收责任。审阅期间只继续既定范围的固定探针。S4 完整验收后依次推进 S5 Manager / REST / SSE、S6 调度、S7 MVP 验收。[待审阅的提案](PHASE-1-S4-B-SUPERVISOR-OWNER-REVIEW.md#owner-review-and-freeze-gate) |
| 桌面 | Rune DU1 合成和离屏范围已验收关闭。DU2 只读历史适配器及相关 CI 输入范围已合并。GPUI D1–D3 为等价基线 | 下一步接入单个后台读取、窗口交互和来源切换。验证合成只读快照后，分别完成 Linux、macOS、Windows 原生等价验收，再进入 DU3。D4 仍依赖 S5 的 API/SSE。 |
| CI 与发布 | `dff27ab` 的 Rust 五作业成功。Desktop 和 Rune 的 Linux 作业成功，macOS 作业均取消且未执行步骤，两次工作流整体为 failure。Release 一致性和合成检查成功 | 本次文档审查采用本机 Mac 验证。精确 SHA 发布检查按条件跳过，未发布。正式发布须对版本准备后的确切主线提交取得完整证据。 |

**长期发展方向**

长期方向仍以 PAP 独立产品、Runtime、Gateway 和 Rune 为基础。Phase 2 扩展个人能力，Phase 3 推进事件自动化，Phase 4/5 处理远端设备与受控桌面，Phase 6/7 完善原生桌面并推进产品化。各阶段按原有依赖验收。

Query Runtime 是待研究的可选方向。PR #91 的文档已审定，未授权实现。研究先比较类型化查询与现有固定读取。QR0 需独立授权，尚未启动。QR1 依赖有价值的 QR0 实测、Phase 1-S7 完整验收和明确立项决策。后续阶段仍须各自满足前置条件。PAP 不绑定 Operlith，也不恢复 Ramag 路线。见 [PR #91](https://github.com/bruceblink/personal-agent-platform/pull/91)、[ADR 0011](adr/0011-resource-query-runtime.md) 和 [查询设计](RESOURCE-QUERY-DESIGN.md)。

产品与架构边界以 [DESIGN.md](DESIGN.md) 为准；本文件仍为唯一实施队列。

**2026-12-29 所有者决定结束与 Ramag 的联合开发。** J0–J7 联合路线已撤回，停止规划 Ramag Provider、Worker 适配、跨仓库协议和联合验收。PAP 的服务端、桌面和通用 Worker 按本计划独立推进。[历史决策 ADR 0009](adr/0009-ramag-desktop-worker-integration.md)

当前服务端仍为 S4-B 所有者审阅与限定探针，桌面仍为 DU2 只读后台与原生验收。DU1 已关闭的合成范围保持，D4 仍依赖 S5。查询研究不改变现有实施顺序。

## 1. 执行原则

以端到端、可验证的功能切片推进。每个切片记录范围、变更、实际测试命令、结果、未验证项和回滚方法。优先保障权限、资源预算、取消、故障恢复和数据一致性。重大决策记录 ADR。按各轨的依赖顺序推进。允许 Phase 1 的受限桌面切片提前实施，不视为授权提前实现 Phase 2–7 的真实能力。

本文件为唯一权威实施队列。自 2026-12-09 起维护两条依赖有序的实施轨：服务端 S3→S7，桌面端 D1→D4；桌面优先交付可运行的最小可见窗口，服务端同步推进。每轨只实施最早满足前置且获准的切片，共享接口、Cargo workspace/lockfile、开发计划和 main 集成由唯一责任主体协调；允许独立临时 PR，不允许两个执行者同时修改同一文件或未经协调地合并。已合并成果保留，不回退、不重复实施。

分别登记已实现、已合并、历史验收通过和当前门禁关闭。切片关闭需记录最终提交、普通代码审查及实质缺陷处置、适用 CI、实际功能和负向回归、未运行项及回滚条件。2026-12-04 所有者取消 Codex 独立 Security Review 常规门禁；保留普通审查、实际安全回归及缺陷处理，不移除产品 Harness。

dot 是唯一长期功能研发责任主体；周期核查只核验与增量交接。所有者明确授权的当前会话可实施指定切片，须先核对在途任务及远端分支，确保无并行写入者。双轨是产品工程分工，不是新增未经协调的代理写入权限。不以本次计划文档更新和合并授权扩大代码、设置、真实账户、部署或发布权限。不以 Issue 评论代表 dot 已接收或启动。

2026-12-08 所有者决定：纯文档与已知非执行文件变更不触发 GitHub Actions Rust CI。push/main 和 pull_request 均以 .github/workflows/ci.yml 的 paths-ignore 为唯一过滤配置；仅当完整 diff 全部匹配过滤规则时才不启动工作流。范围为根目录 Markdown/MDX、各级 README.md/AGENTS.md、docs 内 Markdown/MDX 与静态图片、docs/evidence 内 JSON/TXT 历史证据以及根目录 LICENSE/NOTICE（含扩展名）。不使用 docs/** 或全部 JSON/YAML/TXT 的宽泛排除。任意代码、测试、脚本、Schema、依赖、锁文件、构建/工具链、工作流及未知路径变更均保留适用 CI；混合变更必须运行。workflow_dispatch 保留，特权协议仍限定 main push/dispatch。纯文档 PR 保留最终普通审查、完整 diff、链接/格式与事实一致性验收；不要求新 Rust CI，不将未触发记作通过，也不阻塞合并。若存在影响构建/运行的文档输入、实质缺陷或证据疑问，必须执行相关专项验证，必要时手动 CI。此规则仅适用于 PAP，不改写历史失败记录或取消实际功能、安全隔离验收。

2026-12-13 CI 触发优化（所有者明确要求）：保留上述文档规则，额外将独立桌面目录 `apps/desktop/**`、Desktop CI 工作流，以及只读 Release 预检脚本/测试/工作流的纯独立变更从根 Rust CI 排除；这些路径由各自工作流负责，混合根代码/未知路径仍触发根 CI。三工作流的 PR 仅针对 main，main push 与 PR 路径规则一致；保留手动完整验收。Desktop CI 保留共享 crate 源码、清单及配置，排除已确认不属于桌面依赖构建的 pap-runtime/examples、pap-storage/examples 与 pap-storage/tests；根 CI 仍完整覆盖它们。各 Workspace 的 fmt 在 Linux 执行一次；根 CI 以三平台 Clippy --all-targets（含类型检查）替代重复 cargo check，保留三平台测试、真实 Linux 特权探针与桌面原生测试。Sprite 本地 fmt/check/clippy 分工不变。任何依赖/触发契约变化须同步检查 Release preflight；版本发布必须手动取得同一最终 main SHA 的全部适用 Rust/Desktop CI、安全及签名证据。跳过或未触发不是通过。

版本准备和发布采用 [Release 规范](RELEASE.md)；开发文档过滤不免除正式发布确切 SHA 的 CI/安全门禁。

## 2. Phase 0 — 架构初始化

- [x] GPL-3.0-only 完整许可、Cargo workspace 许可声明与两个聚焦 crate。
- [x] Cargo.lock 与 Rust 1.100.1 固定；fmt、check、Clippy 及离线测试通过。
- [x] 完整 Agent、Session、Task、Run、Action、Capability、安全域及关系合同。
- [x] 私有 AuthorizedContext，绑定签发者、策略版本、实体、资源、参数、能力版本、预算及准入有效期；执行前复核撤销和一次性消费。
- [x] 有界内存状态合同、乐观版本、共享会话关闭、带实体主体的取消及核验证据；普通活动 61 条后保留 3 条关闭容量。
- [x] 授权 Mock 闭环；逻辑并发、队列、成本准入；输入/输出字节、完成/失败/超时/取消竞争顺序。
- [x] Linux、macOS、Windows 原生工程检查；每个平台 48 项单元测试和 2 项编译约束文档测试通过。
- [x] 细化威胁模型、可信 host 前提、真实执行隔离与预算边界。
- [x] Codex 0.167.0 真实二进制 schema、握手、流事件、审批拒绝、运行中 interrupt 与完整受控回收流程；10 组 Linux 协议检查通过。
- [x] 固定 SuperBot、岛仔、Arcane、Codex 来源，登记 22 个代表文件的版本及许可；明确参考模块、适配成本与禁止继承的行为。
- [x] ADR 0001 至 0004，失败记录、源码指纹、原始结果与阶段交接。
- [x] 项目所有者于 2026-12-03 确认正式沿用 Personal Agent Platform（PAP）。商标清查尚未完成。

以上是历史技术验收与正式名称确认成果，不等于当前完整阶段门禁关闭。详见 [验收记录](PHASE-0-ACCEPTANCE.md)、[领域合同](DOMAIN-CONTRACTS.md)、[威胁模型](THREAT-MODEL.md)、[来源清单](UPSTREAM-REFERENCES.md) 与 [协议基线](CODEX-PROTOCOL-BASELINE.md)。

实测 Codex 的 interrupted 事件之后，工具父子进程仍可存在。本次在关闭独占 App Server 并回收后确认没有剩余进程。后续 Adapter 必须实现完整取消边界；不得把 interrupt 响应当作资源回收证据。当前不启用生产 Harness，也不把有界内存合同当作持久化 Runtime。

### Phase 0-G — 单一主线治理（政策变更关闭）

- [x] 所有者明确决定只保留唯一长期 main；临时 PR 分支在验收合并后清理，不删除未合并工作。
- [x] 2026-12-06 核验 main `8ccc73aa750819b1928e60fd43a05b44ccffbddd` 为唯一分支、开放 PR 为零，[主线 CI 47651893210](https://github.com/bruceblink/personal-agent-platform/actions/runs/47651893210) 四作业成功。
- [x] 不要求 GitHub 分支保护、Rulesets、订阅升级或独立可信验收入口；保留普通代码审查、必要 CI、实际授权、隔离、固定二进制摘要及回收验收。

依据 [所有者治理决策记录](https://github.com/bruceblink/personal-agent-platform/issues/1#issuecomment-7458726074) 关闭原仓库治理要求，而非声称原 P1 的所有技术风险已经修复。main-only 特权触发只是触发约束，不能证明任意不可信 PR 已被强制隔离；依赖获授权可信维护者、审查及证据核验，实际未经授权来源或特权路径/证据问题仍必须处理。不改变仓库设置。原治理与历史验收证据保留在 ADR 0004、威胁模型与 Phase 0 验收记录。

## 3. Phase 1 — Agent Runtime MVP

### 3.1 已交付基线（不重复实施）

- [x] Agent 注册、持久身份、名称/安全域配置和启用状态，合成 Mock 路径。
- [x] SQLite migration 1、Task/Run/Action、受校验历史、持久队列、事务 Outbox、事件游标和单事件 ACK。
- [x] 每 Agent 串行、全局并发、队列硬上限、持久成本预留、Mock 时长及输出预算。
- [x] 合成路径取消、OutcomeUnknown、显式恢复、迟到写拒绝、结果与回收证据核验。
- [x] CLI 的 events、ack、get、cancel、submit 已合并；不代表参数、权限、文件级只读和完整 CLI 验收已经关闭。
- [x] Workspace 应用入口迁移至 apps/cli（pap-cli 包，保留 pap-storage 二进制），共享库仍为 pap-domain、pap-runtime、pap-storage；CompanyOS 仅为组织参考。ADR 0006 记录边界和分支历史整合。

持久化首切片的历史本地与三平台各 88 项测试见 [验收记录](PHASE-1-PERSISTENCE-ACCEPTANCE.md)、[ADR 0005](adr/0005-durable-mock-runtime.md)。PR #6–#10 合并现有 CLI，PR #11 完成迁移与两项进程级回归，PR #12 整合历史。2026-12-06 基线 [CI 47629727108](https://github.com/bruceblink/personal-agent-platform/actions/runs/47629727108) 四作业成功。Rust 1.100.1、rusqlite 0.43.0 bundled 及 Cargo.lock 固定。历史结果不能代替新增切片验收。Mock 实时时钟、零工作量取消和 PR #10 已关闭的编译缺陷不重复实施。

### 3.2 服务端执行轨（原 S1–S7 依赖保留）

服务端严格依赖：Phase 0-G → Phase 1-S1 → Phase 1-S2 → Phase 1-S3 → Phase 1-S4 → Phase 1-S5 → Phase 1-S6 → Phase 1-S7。S4-B 之后，S4-C 验收真实取消、完整进程树回收及结果持久化。S4-D 验收产品 Adapter 的端到端行为。随后推进 S5 Manager / REST / SSE、S6 调度和 S7 MVP 验收。桌面端不阻塞 S3–S7 的独立 Runtime MVP 验收。D4 依赖 S5 对应 API/SSE 验收。分片边界见 [S4 验收记录](PHASE-1-S4-HARNESS-ACCEPTANCE.md)。

#### Phase 1-S1 — SQLite 初始化与打开合同

状态：已完成。[PR #14](https://github.com/bruceblink/personal-agent-platform/pull/14) 已合并（`8e85e797a7b6409c12c753dcf7aabc5a5a66423d`），[PR #15](https://github.com/bruceblink/personal-agent-platform/pull/15) 完成阶段收口。最终普通审查与 PR/主线实际 CI 证据见 [S1 验收记录](PHASE-1-S1-OPENING-ACCEPTANCE.md)。

- [x] 修复 PR #7 P1：不再依赖被丢弃的 SQLite 错误文本；结构化版本、migration 1 schema 与持久 limits 判定。
- [x] 显式初始化、已有库可写打开、兼容打开与有界只读快照接口；不静默重建损坏库或未知 schema。
- [x] CI 三平台各 98 项、8 项新增专项回归通过，覆盖新库、非默认 limits、缺表、缺失元数据、并发、拒绝干净外部库前不切换 WAL、只读快照与辅助文件拒绝；既有持久任务和 Outbox 回归保留。

验收范围：严格只读仅支持可信 host 提供的稳定独立 rollback-mode 快照；直接读取活动 WAL、任意脏库的字节不变、跨平台生产隔离及独立本地 Rust 复跑未获验收。S1 关闭不改变这些条件；S2 复用已验收快照入口，不重复 S1。

#### Phase 1-S2 — CLI 合同与完整回归

状态：已完成并关闭。PR #16 已合并为 `689f2168a5908765c6cfa0c27feb5a051d3bcf01`。PR CI [47723173481](https://github.com/bruceblink/personal-agent-platform/actions/runs/47723173481)、合并后主线 CI [47732553535](https://github.com/bruceblink/personal-agent-platform/actions/runs/47732553535) 成功；最终普通代码审查无重大问题。详见 [S2 合同与验收](PHASE-1-S2-CLI-ACCEPTANCE.md)。本地 Rust 测试未运行。

- [x] 所有命令及参数在打开数据库前完成数量、类型、范围预检；补完整 usage 和稳定错误分类。
- [x] events/get 复用 S1 有界只读入口，仅接受可信稳定独立 rollback-mode 快照（CLI 固定 64 MiB 输入上限）；ack/cancel/submit 显式受控写入已存在的权威数据库，不隐式创建。拒绝 WAL 格式及 sidecar，不使用 immutable/nolock；查询结果代表快照而非实时状态。
- [x] 保留二进制名称、事件游标、ACK 幂等、取消 revision、合成提交契约。提交不授权或执行，取消意图不证明资源回收，成本输入由可信 host 提供。
- [x] 五项命令进程级验收：成功、拒绝、重启、无效参数与缺失库无持久副作用、陈旧 revision、排队/运行取消、幂等/冲突、未登记或禁用 Agent、非 Sandbox/非合成资源、队列及成本上限。处理 PR #7 P1 与 [PR #8 P2](https://github.com/bruceblink/personal-agent-platform/pull/8#discussion_r4795426312) 实质内容；迁移测试不代替全面回归。

#### Phase 1-S3 — Capability Gateway 与 Tasks/System

状态：已完成并关闭。[PR #23](https://github.com/bruceblink/personal-agent-platform/pull/23) 最终候选 `8e0e3b71723b3d4c0aa41e12db3f99db28bc07c4` 普通审查无未解决问题，合并为 `834d2c55a79a04ebcbc3eb637df8503f3d93a16e`。PR CI [48246400929](https://github.com/bruceblink/personal-agent-platform/actions/runs/48246400929) 与 [主线 CI 48262297635](https://github.com/bruceblink/personal-agent-platform/actions/runs/48262297635) 均通过：三平台各 120 项（含 15 项网关回归），主线限定 Linux 协议 10 项通过。详见 [S3 验收记录](PHASE-1-S3-GATEWAY-ACCEPTANCE.md)。进程内合成合同已验收；持久能力审计、真实 Harness 和 Manager 联调仍在后续阶段。

- [x] 最小 Capability Gateway、Provider 接口、细粒度授权、撤销、主体/参数/资源绑定、默认拒绝、隔离要求和有界审计。
- [x] Tasks/System 只读合成工具及结构化有界输出；不接入真实私人账户。
- [x] 验收正向调用、越权、撤销、过期、重放、篡改、超时、字节及并发预算、审计增长边界；拒绝无外部副作用。

#### Phase 1-S4 — 固定 Harness Adapter 与真实进程生命周期

状态：S4-A 已验收关闭；S4-B 传输、固定发行包与密封归档已验收。D3 [PR #29](https://github.com/bruceblink/personal-agent-platform/pull/29) 与 S4-B 归档密封 [PR #30](https://github.com/bruceblink/personal-agent-platform/pull/30) 已合并，组合主线 `6ff799a793f4e552d0889cef95aa729ea7ba32c6` 的 [Rust CI 48677094588](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094588) Linux 172、macOS/Windows 各144、固定隔离协议10项，[Desktop CI 48677094498](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094498) Linux/macOS 各27及 Linux 原生 D1/D2/D3、WAL/X11/文件字节不变验证均成功。 S4-B [PR #31](https://github.com/bruceblink/personal-agent-platform/pull/31) 已合并并完成安全暂存、挂载身份检查及真实只读 tmpfs 子切片验收。main `b6d9bd9b793ec9c6cb95d8c96659e9bb210b7991` 的 [Rust CI 48681180287](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287) Linux Workspace 185 + parser 3、macOS/Windows 各144、既有固定隔离协议10项；[Desktop CI 48681180346](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180346) Linux/macOS 各27及 Linux D1/D2/D3、WAL/X11/文件字节不变均成功。[真实挂载 job 149632135003](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287/job/149632135003) 实际验证52条目、540530246字节、superblock ro 和内核 EROFS，未执行包内程序。[PR #33](https://github.com/bruceblink/personal-agent-platform/pull/33) 最小权限准备与只读冻结子切片已验收关闭。main `63a95bd0d1e5a306b5b05466ff400c649938ddb7`，[Rust CI 48708618849](https://github.com/bruceblink/personal-agent-platform/actions/runs/48708618849) Linux Workspace191+parser3、macOS/Windows 各144、既有隔离协议10项；[Desktop CI 48708618842](https://github.com/bruceblink/personal-agent-platform/actions/runs/48708618842) 两平台各27，Linux D1/D2/D3、WAL/X11/文件字节不变通过。[真实挂载 job 149726016846](https://github.com/bruceblink/personal-agent-platform/actions/runs/48708618849/job/149726016846) 原52条目只读暂存与新52条目三入口模式冻结均通过，仍 noexec、superblock ro、EROFS。该结果不证明真实 Harness 执行。[PR #35](https://github.com/bruceblink/personal-agent-platform/pull/35) Linux 独占直接子进程与 pidfd 回收子切片已验收关闭。main `d546840f5b1d2c503775f51e1aee3053bddf1f42`，[Rust CI 48717430857](https://github.com/bruceblink/personal-agent-platform/actions/runs/48717430857) Linux Workspace200+parser3、macOS/Windows各144、原隔离协议10项和两个真实只读 mount 场景；[Desktop CI 48717430852](https://github.com/bruceblink/personal-agent-platform/actions/runs/48717430852) 两平台各27，Linux D1/D2/D3/WAL/X11/文件字节不变均通过。直接子进程退出并非完整进程树回收证据。[PR #37](https://github.com/bruceblink/personal-agent-platform/pull/37) 真实 namespace 身份与监督器直接子进程归属子切片已验收关闭。main `4d5060186e76a746e9c3d9469fa30987133f259e`，[Rust CI 48725012495](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012495) Linux Workspace206+parser3、macOS/Windows各144、原隔离协议10项、两个真实 mount 和新 namespace probe；[Desktop CI 48725012468](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012468) 两平台各27，Linux 原生 D1/D2/D3/WAL/X11/fixture bytes 均通过。[真实 namespace job149780291051](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012495/job/149780291051) 已实际核验五类身份、PID1、同 scope、foreign mount 拒绝及直接回收。[PR #39](https://github.com/bruceblink/personal-agent-platform/pull/39) 固定子进程凭据与 per-process 资源限额核验子切片已验收关闭。main `ab84ef1e01129f285a844894bef6030d5ce8afbe`，[Rust CI 48731414556](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414556) Linux Workspace213+parser3、macOS/Windows各144、原协议10项及两个真实 mount、namespace 与新 profile；[Desktop CI 48731414545](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414545) 两平台各27及 Linux native/WAL/X11/fixture bytes 均通过。[真实降权 job149801401420](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414556/job/149801401420) 实际验证固定 UID/GID、五零能力集、NoNewPrivs、五组 RLIMIT，root/错误 NOFILE 拒绝及直接回收。该配置非真实 Harness 容量或 aggregate 限额证明。[PR #41](https://github.com/bruceblink/personal-agent-platform/pull/41) 继承 stdio 文件描述符边界核验子切片已验收关闭。main `e00082fff9130a2b84e4d9a1eccdd65cbdfb774f`，[Rust CI 48788358275](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358275) Linux Workspace218+parser3、macOS/Windows各144、原协议10项、两个真实 mount、namespace、profile 和新 FD probe；[Desktop CI 48788358276](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358276) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实 FD job149994512579](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358275/job/149994512579) 实际确认三匿名管道 identity/方向、错误 transport 与额外 FD 拒绝、直接回收。[PR #43](https://github.com/bruceblink/personal-agent-platform/pull/43) 文件系统根与工作目录身份子切片已验收关闭。main `6ced9fac2dc6e58975f5bc5286b429c4789e43aa`，[Rust CI 48794907624](https://github.com/bruceblink/personal-agent-platform/actions/runs/48794907624) Linux Workspace223+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD 和新 root scope；[Desktop CI 48794907646](https://github.com/bruceblink/personal-agent-platform/actions/runs/48794907646) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实 root job150017375441](https://github.com/bruceblink/personal-agent-platform/actions/runs/48794907624/job/150017375441) 已实际 pivot_root/detach old-root、固定 /work、共享根及错误 cwd 拒绝、stdio 与直接回收。[PR #45](https://github.com/bruceblink/personal-agent-platform/pull/45) 固定合成根挂载白名单子切片已验收关闭。main `9016d3c1dac07b7993887836688676b089be50f5`，[Rust CI 48799504846](https://github.com/bruceblink/personal-agent-platform/actions/runs/48799504846) Linux Workspace229+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD/root scope 和新合成挂载白名单；[Desktop CI 48799504918](https://github.com/bruceblink/personal-agent-platform/actions/runs/48799504918) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过，macOS 重跑实际成功。[真实 mount job150033430007](https://github.com/bruceblink/personal-agent-platform/actions/runs/48799504846/job/150033430007) 实际核验三挂载、父挂载身份、private propagation、/usr 只读视图、额外挂载拒绝及恢复、子进程挂载范围。[PR #47](https://github.com/bruceblink/personal-agent-platform/pull/47) 固定冻结发行包安装位置与挂载身份绑定子切片已验收关闭。main `966836a47665f9251f8e8d568660249112e29f95`，[Rust CI 48817763253](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763253) Linux Workspace236+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD/root scope、合成挂载白名单及新冻结安装树；[Desktop CI 48817763292](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763292) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实冻结安装树 job150097990813](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763253/job/150097990813) 实际核验固定52条目、三挂载、noexec、包 superblock ro、EROFS、错误替换挂载及额外根目录拒绝、根预算与恢复、无宿主 /usr。冻结安装树未授权执行。[PR #49](https://github.com/bruceblink/personal-agent-platform/pull/49) 固定 Loopback 网络拓扑与单播策略路由核验子切片已验收关闭。main `341c423a128c1e8b539dc1bb470f0d54c6a8421d`，[Rust CI 48906998587](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998587) Linux Workspace249+parser3、macOS/Windows各144、原协议10项及既有特权探针；[Desktop CI 48906998475](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998475) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实网络 job150412391929](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998587/job/150412391929) 实际核验私有 PID1/降权独占子进程网络范围、IPv4-only、IPv4/IPv6 单播策略、非法接口/地址/路由/组播路由拒绝及恢复、合成 TCP 与外部 netns 身份不变。该结果仅为受控时点观察，不证明持续网络隔离、任意 socket family/继承 socket 安全或完整进程树回收。 [PR #51](https://github.com/bruceblink/personal-agent-platform/pull/51) 固定执行入口 ELF 格式核验子切片已验收关闭。main `db8a16057b9dab5f3a3f6e05d5e62958d49abff8`，[Rust CI 48924871625](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871625) 五作业通过，Linux Workspace254+parser3、macOS/Windows各144、固定协议10项；[Desktop CI 48924871652](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871652) 两平台各27，Linux 原生 D1/D2/D3、WAL 和快照字节完整性通过。[真实特权 job150472792739](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871625/job/150472792739) 实际验证 `PAP_FROZEN_EXECUTABLE_PROFILE=PASS entries=3 noexec=true`，保留全部旧挂载、namespace、profile、FD、root/cwd、网络验收。该结果只证明固定 ELF 格式和冻结安装绑定，不证明实际执行、可信 Launcher 或完整隔离。 [PR #53](https://github.com/bruceblink/personal-agent-platform/pull/53) 固定合成程序最小执行验证子切片已验收关闭。main `532317996e4c02ddf3bd73b16132e66fbbe61261` 与受测候选树 `1311786744f641f45a63ff44d55c4373177f664f` 一致；[Rust CI 48937693678](https://github.com/bruceblink/personal-agent-platform/actions/runs/48937693678) 五作业成功，Linux Workspace254+parser3+新例程2、macOS/Windows各144、固定协议10项；[Desktop CI 48937693685](https://github.com/bruceblink/personal-agent-platform/actions/runs/48937693685) 两平台各27、Linux 原生 D1/D2/D3/WAL/X11/快照字节完整性通过。[真实特权 job 150514889901](https://github.com/bruceblink/personal-agent-platform/actions/runs/48937693678/job/150514889901) 两个新增 PASS marker 实际出现，核验固定摘要、错误摘要拒绝、readiness、固定 profile/stdio/root/mount/loopback、自然直接子进程回收、入口及外部环境不变。仅证明固定 Linux x86-64 合成程序的一次受控执行；不授权执行冻结发行包，不证明真实 Harness、持续隔离或任意进程树回收。 [PR #55](https://github.com/bruceblink/personal-agent-platform/pull/55) 固定合成可执行安装冻结与运行时身份核验子切片已验收关闭。main `cba36df1cf68298733a62b88699e48155af42d27` 与受测候选 tree `4cdb786edf3dd4c0d903ca4ae798c9d792ac8235` 一致；[Rust CI 48951062972](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062972) 五作业成功，Linux Workspace257+parser3+example2、macOS/Windows各144、固定协议10项；[Desktop CI 48951062993](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062993) 两平台各27、Linux 原生 D1/D2/D3/WAL/X11/fixture bytes PASS。[真实特权 job 150558147588](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062972/job/150558147588) 实际核验 `PAP_SYNTHETIC_ROOT_FROZEN=PASS` 和 `PAP_SYNTHETIC_FROZEN_IDENTITY=PASS`，root mount/superblock ro、EROFS、运行中身份绑定、同字节异 inode 拒绝、两个直接子进程自然退出回收及回收后拒绝；保留旧门禁。仅限固定合成程序，不证明原子 exec FD 绑定、真实 Harness、完整进程树回收或持续隔离。 [PR #57](https://github.com/bruceblink/personal-agent-platform/pull/57) 固定发行包执行前入口身份绑定子切片已验收关闭。main `aef973325206e645d398836362c9bf16a43471f7`，受测候选 tree `7e4999a803096b7d8007e2b8e41c09965fe6901e` 与合并后 main tree 一致；[Rust CI 48961385234](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385234) 五作业成功，Linux Workspace258+parser3+example2、macOS/Windows各144、固定协议10项；[Desktop CI 48961385249](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385249) 两平台各27，Linux 原生 D1/D2/D3/WAL/X11/fixture bytes PASS。[真实特权 job 150591162926](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385234/job/150591162926) 实际验证 `PAP_FROZEN_ENTRYPOINT_BINDING=PASS`、`PAP_FROZEN_EXECUTABLE_PROFILE=PASS`、`PAP_FROZEN_PACKAGE_MOUNT=PASS`，拒绝额外根目录和替换挂载并恢复；同时保留全部历史 namespace/profile/FD/root/mount/network/frozen identity/合成入口门禁。实际包保持 readonly/noexec，未运行包内程序。 [PR #59](https://github.com/bruceblink/personal-agent-platform/pull/59) 固定三入口只读执行视图子切片已验收关闭。main `561715280e3afe8a7a1df7d37bf19f2d7cf13561` 与候选 tree `0c2ec0ea3f70470459349c2ea2f302180279eb6f` 一致；[Rust CI 48977477717](https://github.com/bruceblink/personal-agent-platform/actions/runs/48977477717) 五作业成功，Linux Workspace259+parser3+example2、macOS/Windows各144、固定协议10项；[Desktop CI 48977477732](https://github.com/bruceblink/personal-agent-platform/actions/runs/48977477732) 两平台各27及 Linux D1/D2/D3/WAL/X11/fixture bytes PASS。[真实特权 job 150642179908](https://github.com/bruceblink/personal-agent-platform/actions/runs/48977477717/job/150642179908) 实际核验 `PAP_FROZEN_EXEC_VIEW=PASS`、`PAP_FROZEN_EXEC_VIEW_NEGATIVE=PASS`、七挂载、原始包/第二目录 noexec、三文件只读 exec、额外挂载与 flags 变更拒绝及恢复；保留旧门禁，未执行任何包内程序。 完整 S4-B 仍需可信 Launcher、独占 supervisor、持续网络/FD 安全、aggregate 资源限制及真实协议 driver。 详见 [S4-A 验收](PHASE-1-S4-HARNESS-ACCEPTANCE.md)、[S4-B 传输验收](PHASE-1-S4-B-TRANSPORT-ACCEPTANCE.md)、[发行包验收](PHASE-1-S4-B-PACKAGE-ACCEPTANCE.md)、[密封归档验收](PHASE-1-S4-B-SEALED-ARCHIVE-ACCEPTANCE.md) 、[安全暂存及挂载验收](PHASE-1-S4-B-MOUNT-PROBE-ACCEPTANCE.md) 、[最小权限准备与冻结验收](PHASE-1-S4-B-INSTALL-LAYOUT-ACCEPTANCE.md) 、[独占直接子进程验收](PHASE-1-S4-B-OWNED-CHILD-ACCEPTANCE.md) 、[Namespace 身份验收](PHASE-1-S4-B-NAMESPACE-ACCEPTANCE.md) 、[固定子进程凭据和资源限额验收](PHASE-1-S4-B-CHILD-PROFILE-ACCEPTANCE.md) 、[继承 FD 边界验收](PHASE-1-S4-B-FD-BOUNDARY-ACCEPTANCE.md) 、[文件系统根与工作目录验收](PHASE-1-S4-B-ROOT-SCOPE-ACCEPTANCE.md) 、[固定合成根挂载白名单验收](PHASE-1-S4-B-SYNTHETIC-MOUNT-ALLOWLIST-ACCEPTANCE.md) 与 [冻结发行包安装位置与挂载绑定验收](PHASE-1-S4-B-FROZEN-PACKAGE-MOUNT-ACCEPTANCE.md)、[固定 Loopback 网络拓扑核验](PHASE-1-S4-B-LOOPBACK-NETWORK-ACCEPTANCE.md)、[固定执行入口 ELF 格式核验](PHASE-1-S4-B-EXECUTABLE-PROFILE-ACCEPTANCE.md)、[固定合成程序最小执行验证](PHASE-1-S4-B-SYNTHETIC-MINIMAL-ENTRY-ACCEPTANCE.md)、[固定合成可执行安装冻结与运行时身份核验](PHASE-1-S4-B-SYNTHETIC-FROZEN-IDENTITY-ACCEPTANCE.md)、[固定发行包执行前入口身份绑定](PHASE-1-S4-B-FROZEN-ENTRYPOINT-BINDING-ACCEPTANCE.md)、[固定三入口只读执行视图](PHASE-1-S4-B-FIXED-EXECUTABLE-VIEW-ACCEPTANCE.md)。

- [ ] 固定 Codex 0.167.0 Harness Adapter 和 Agent Harness 配置；复用 ADR 0004 的协议，在已授权隔离环境连接合成模型服务；限制真实时长、输出、进程资源和成本。
- [ ] 独占 App Server 的关联 interrupt、等待终态、关闭、回收进程树与核验；拒绝迟到结果。无回收证据保持 Cancelling/OutcomeUnknown；不自动重试未知副作用。
- [ ] 验收真实执行、审批拒绝、故障、超时、取消、进程树回收、进程崩溃和预算。Linux 探针不是产品 Adapter 证据；共享 App Server 及其他操作系统 sandbox 单独验证。不访问真实账户或办公环境。

#### Phase 1-S5 — Manager、REST/CLI 与 SSE

状态：待实施；前置 Phase 1-S4。

- [ ] 按需创建 apps/manager，组合既有 Runtime/Gateway/Storage；最小 Agent 管理、任务提交/查询/取消 REST 及兼容 CLI。
- [ ] SSE 权威事件日志、游标/快照恢复、Outbox 至少一次投递与确认、断线、背压、慢消费者和有界队列。
- [ ] 采用受控阻塞执行边界隔离同步 rusqlite I/O，不默认换驱动。
- [ ] 验收提交至执行、查询、取消及结果核验；权限拒绝、并发、断线、重复/乱序事件和慢消费者。复用持久化合同，不提前创建 Worker；与桌面 D4 联调时保持 API 契约及权威状态一致。

#### Phase 1-S6 — 持久化调度器

状态：待实施；前置 Phase 1-S5。

- [ ] 单个可恢复定时任务、模拟时钟、事务触发、原子去重、重启恢复、准入及预算。
- [ ] 验收时钟变化、重启、重复触发、事务失败均无重复副作用，输出与结构化工具证据关联。

#### Phase 1-S7 — 完整 MVP 验收

状态：待实施；前置 Phase 1-S6。

- [ ] 创建 Agent → 配置授权 → 定时触发 → 持久化队列 → Runtime → Capability Gateway → 查询合成待办与允许的系统指标 → 工作准备报告 → 持久化结果与证据 → CLI/REST/SSE。额度字段若需要则标记测试数据；真实 AI Quota 在 Phase 2。
- [ ] 完成第 10 节退出条件及全部适用门禁、实际命令、普通审查、CI、未验证平台和回滚记录。Mock 只作为中间里程碑，不替代真实隔离 Adapter 验收。全部关闭后进入 Phase 2。

### 3.3 桌面端提前实施轨 — Phase 1-D1 至 D4

目标：在服务端完整 MVP 之前交付可见、可操作、可演示的原生桌面工作台。该轨提前实施 Phase 6 中可解耦的展示与交互子集，不提前关闭 Phase 6，不改变服务端安全门禁。架构决策见 [ADR 0007](adr/0007-desktop-first-dual-track.md)。

**2026-12-25 所有者决策：Rune 原生界面重写。** [ADR 0010](adr/0010-rune-desktop-rewrite.md) 替代原 GPUI Kit 优先选型，不改变 D1–D3 历史验收、服务端 S3–S7、安全门禁或 D4 必须等待 S5 的顺序。现有 GPUI 客户端保持暂时可用，不开第二长期 UI 开发路线。PAP 不依赖外部产品的界面或模板。

当前唯一新增桌面实施队列：

- [x] DU0：独立 Rune Workspace、固定研究兼容候选、六页合成 D1/D2 默认行为验证。仅合成输入，不接入 Manager 或历史数据库；不冻结三产品共同生产版本。
  - 2026-12-26：[PR #82](https://github.com/bruceblink/personal-agent-platform/pull/82) 合并后确切主线 `4808af66ba0225041a1329fe85ff165cbae80737`。独立核验 [Rune DU0 51923978728](https://github.com/bruceblink/personal-agent-platform/actions/runs/51923978728) 的 Linux/macOS 两份产物，记录的 checkout 均为该提交，合计 24 次 headless capture 的 JSON 与 PNG SHA-256 全部匹配；[Desktop 51923978719](https://github.com/bruceblink/personal-agent-platform/actions/runs/51923978719) 两作业通过，[Rust 51923978678](https://github.com/bruceblink/personal-agent-platform/actions/runs/51923978678) 三平台及原隔离探针通过（macOS 初次零步骤取消，attempt 2 实际 Clippy 与 test 通过），[Release preflight 51923978673](https://github.com/bruceblink/personal-agent-platform/actions/runs/51923978673) 一项合成检查通过、正式确切主线发布检查按触发条件跳过。只关闭 DU0 合成/离屏范围，不代表真实窗口、用户输入、三平台原生验收、正式发布或 S4-B 完成。
- [x] DU1：D2 列表、筛选、状态、刷新、错误及后台任务生命周期的合成与离屏范围已验收关闭。真实窗口、读屏、历史 I/O 和 Manager 未验收。见 [DU1 验收记录](PHASE-1-DU1-RUNE-ACCEPTANCE.md)。
  - DU1-A（已验收）：复用现有 `ClientState` 的五种筛选和 Agent/Task 详情选择，核对可见身份与顺序、筛选计数、匹配为空、隐藏后清除详情、返回全部不恢复旧选择、按键语义与焦点。保留 DU0 默认导航及投影回归，实际验收由 Linux/macOS Rune CI 执行。2026-12-26：PR #83 合并至 `c8311ba8387a813af5d20ea5a20713ad8b462a88`，[Rune 51956733523](https://github.com/bruceblink/personal-agent-platform/actions/runs/51956733523) 与 [Desktop 51956733316](https://github.com/bruceblink/personal-agent-platform/actions/runs/51956733316) 两平台均实际成功；仅关闭 DU1-A 合成/离屏范围。
  - DU1-B（合成和离屏验收通过）：合成 refresh worker 最多一个运行线程及一个最新等待代次，回收后释放 slot，拒绝过期结果；Rune host 在任务存在时非阻塞轮询，刷新、空数据、错误恢复及窗口关闭/退出回收已接入。2026-12-28：[PR #87](https://github.com/bruceblink/personal-agent-platform/pull/87) 已合并至 `bda13dd36c36d930e12332063bab30aca31c693f`；[Rune 52147454486](https://github.com/bruceblink/personal-agent-platform/actions/runs/52147454486) 与 [Desktop 52147454510](https://github.com/bruceblink/personal-agent-platform/actions/runs/52147454510) 四作业成功。Rune 两平台各 20 项测试实际通过；不代表真实原生窗口、GPU、输入法、辅助技术或 Manager 验收。
  - DU1-C（合成和离屏验收通过）：主线 `1ec44ef` 修复快速合成刷新跳过 Loading 的情况，覆盖连续刷新、详情清理、错误与空数据恢复，以及关闭/退出时回收。Rune CI 的 Linux 和 macOS 各通过 22 项测试，旧 Desktop CI 两平台均通过。真实窗口、输入法、无障碍及性能证据留到 DU2。[Rune CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52190370380) · [Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/52190370369)
  - DU1 收口验证：对照 D2 的固定合成行为，沿用共享 `ClientState` 的身份、筛选、详情、来源和失败策略。刷新状态使用同一个键，加载与失败均为 `Status` 和 `Polite`，空数据或正常恢复清除通知。Linux Rust 1.100.1 下 Rune Workspace 格式、锁定依赖构建、严格 Clippy 和 22 项测试通过。离屏脚本的 12 个导航、9 个选择/筛选场景及 9 项证据反向检查通过。真实窗口及读屏验证归 DU2。
  - 2026-12-29：主线 `ef1a615000bb23bdc0e70f884bb9a27bf1b502dc` 增加刷新状态通知。[Rune DU0 52436107609](https://github.com/bruceblink/personal-agent-platform/actions/runs/52436107609) 的 Linux/macOS 各通过 18 + 4 项 Rust 测试、六页离屏、快速导航焦点、DU1 选择筛选标记和 9 项 Python 反向检查。[Desktop CI 52436107605](https://github.com/bruceblink/personal-agent-platform/actions/runs/52436107605) 两平台通过，Linux 原生证据属于旧客户端。该提交未触发根 Rust CI。当时 DU1 仍待按 ADR 0010 的 D2 清单完成普通审查、差异核对和验收记录。
  - 2026-12-29：`d981a7f` 补齐总览资源、任务和空态。[首轮验收记录](PHASE-1-DU1-RUNE-ACCEPTANCE.md) 记载 Rune 两平台通过及旧 Desktop macOS 作业取消的证据。
  - `800468c` 按 [任务工作台设计](WORKBENCH-DESIGN.md) 调整布局和任务关联交互。总览和事件可打开对应任务。筛选仅在隐藏目标时清除，详情只显示关联事件。主会话完成普通审查、适用 CI 和产物核验，关闭 DU1 合成与离屏范围。证据见 [DU1 验收记录](PHASE-1-DU1-RUNE-ACCEPTANCE.md)。
- [ ] DU2：仅使用合成稳定独立快照。核对分页、拒绝 WAL/sidecar、文件字节不变及异步读取回收。分别验证 Linux、macOS、Windows 的原生窗口、输入法、无障碍和性能对照。未取得的平台证据保持待验收。
  - [PR #90](https://github.com/bruceblink/personal-agent-platform/pull/90) 已合并默认关闭的 `history` 库功能，复用共享启动参数解析、`HistorySession` 和 `HistoricalBackend`。合成快照测试覆盖参数到分页的读取流程、单票据和文件字节不变。默认构建不链接存储或运行时，两个模式均不链接 GPUI。Rune CI 输入已覆盖相关共享源码和构建配置。
  - 下一步接入单个后台读取、来源切换和窗口交互。读取线程结束并确认回收后才释放读取名额。此次合并未改变 GUI，不打开用户文件，不创建快照，不启用写入或 Manager。DU2 保持开放。
- [ ] DU3：D1–D3 Rune 等价及回滚演习验收通过后，独立评审默认入口切换、CI 覆盖迁移与旧 GPUI 依赖退役。不改变业务数据。

D4 在 S5 验收后依既定顺序接入 Manager；不重复原有功能验收或提前宣告 Phase 6 完成。详见 ADR 0010 的具体行为合同和证据标准。

#### Phase 1-D1 — 最小原生桌面工作台（第一可见交付）

状态：已完成并关闭。[PR #22](https://github.com/bruceblink/personal-agent-platform/pull/22) 最终候选 `ecc7918b30aae20c26b67ec76adfe240c4f23cd1` 普通审查与适用 CI 通过，合并为 `054fca73b36aa295ea0c28d6365c8cf0cc231809`。D1 与 S4-A 已在 main `054fca73b36aa295ea0c28d6365c8cf0cc231809` 完成组合验收：[主线 Rust CI 48465473317](https://github.com/bruceblink/personal-agent-platform/actions/runs/48465473317) 三平台各 137 项（含 S3 15 项、S4-A 17 项）和 Linux 隔离协议 10 项，[主线 Desktop CI 48465473324](https://github.com/bruceblink/personal-agent-platform/actions/runs/48465473324) Linux/macOS 各 3 项及 Linux 原生导航通过。 实际 Linux 原生窗口、截图、交互与工程检查通过；macOS/Windows 原生窗口未实测，完整分发许可审计待产品化。见 [D1 验收记录](PHASE-1-D1-DESKTOP-ACCEPTANCE.md)。

- [x] 核对 GPUI Kit 的当前可用版本、上游许可、固定 Rust 1.100.1 兼容性及平台构建依赖；固定通过验证的版本，不引入整个上游应用。
- [x] 按实际使用创建 apps/desktop（pap-desktop），建立可启动原生主窗口、应用导航、总览和 Agent/任务/系统页面入口。优先 macOS 实际窗口效果；Linux Sprite 用于编译、测试及具备图形条件时的窗口烟测，Windows 兼容性按实际证据登记。
- [x] 总览显示明确标注“合成演示”的 Agent 状态、待办/任务示例、资源概览和连接状态；不可用能力显示未接入，不伪造在线服务或实时系统数据。可切换导航，不仅提供静态截图。
- [x] 通过独立构建、格式/Clippy/测试、至少一个实际支持的图形环境窗口启动和截图/交互证据验收；没有实际窗口时只标记编译或 headless 通过。GUI 依赖不应阻断既有服务端测试；明确 CI 的平台覆盖及工作区检查方式，不能通过移除已验收检查解决依赖问题。

#### Phase 1-D2 — 合成交互与客户端合同

状态：已验收关闭。D2 已完成 PR #25 功能与 [PR #27](https://github.com/bruceblink/personal-agent-platform/pull/27) 烟测时序修复验收，合并提交 `02d5a2333861a54c9cae92b04f2a0634dcdd7f58`；[Rust CI 48505943754](https://github.com/bruceblink/personal-agent-platform/actions/runs/48505943754) Linux 157、macOS/Windows 各 144 项、固定隔离协议 10 项，[Desktop CI 48505943680](https://github.com/bruceblink/personal-agent-platform/actions/runs/48505943680) Linux/macOS 各 15 项、Linux 原生交互均通过。 见 [D2 验收记录](PHASE-1-D2-CLIENT-ACCEPTANCE.md)。

- [x] 定义最小有版本的客户端视图模型与接口：总览、Agent/Task 列表及详情、事件、连接/错误、数据来源、更新时间；复用 pap-domain 的标识与状态含义。避免预建无使用方的公共 crate 或锁死未实现的 HTTP 路由。
- [x] Mock Backend 提供确定性、有限合成 fixture；允许本地演示筛选、刷新、详情、加载/空态/错误与受控演示交互，不写权威数据库，不签发授权、不产生真实执行/取消成功。演示状态不自动迁移为真实任务。
- [x] 验收异步 UI、有界列表、导航、状态标记、错误和不可用操作；可复现窗口截图和 headless 测试分别登记。

#### Phase 1-D3 — 接入现有只读能力

状态：已验收关闭。D3 [PR #29](https://github.com/bruceblink/personal-agent-platform/pull/29) 与 S4-B 归档密封 [PR #30](https://github.com/bruceblink/personal-agent-platform/pull/30) 已合并，组合主线 `6ff799a793f4e552d0889cef95aa729ea7ba32c6` 的 [Rust CI 48677094588](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094588) Linux 172、macOS/Windows 各144、固定隔离协议10项，[Desktop CI 48677094498](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094498) Linux/macOS 各27及 Linux 原生 D1/D2/D3、WAL/X11/文件字节不变验证均成功。 见 [D3 验收记录](PHASE-1-D3-READONLY-ACCEPTANCE.md)。

- [x] 通过独立适配器读取用户/可信 host 显式提供的稳定独立 rollback-mode 快照，复用 ReadOnlySqliteStore；64 MiB 输入上限、分页上限、后台阻塞 I/O 边界及拒绝 WAL/sidecar/非授权输入保持不变。仅展示现有 API 可查询的任务详情和事件，不把尚无列表 API 的能力冒充真实 Agent 列表。
- [x] 区分合成演示、历史快照、未连接、加载失败与未来实时服务；显示数据来源及陈旧状态。没有快照不自动回退为伪造在线数据。不隐式创建快照，不直接连接活动 SQLite，不修改权威库。
- [x] 验收源文件和 sidecar 无变更、缺失/损坏/超限输入、刷新错误和数据来源切换；不启用真实写入、授权修改或执行。

#### Phase 1-D4 — Manager 服务集成

状态：待实施；前置 D3（或经验收确认的等价只读客户端路径）及 S5 相应 API/SSE。

- [ ] 以真实 Manager 客户端替换或扩展数据源适配器，复用现有界面与视图模型。服务端为身份、权限、预算、任务状态和审计唯一权威；不能直接绕过 Manager 写 SQLite。
- [ ] 实现实际连接状态、断线、SSE 游标恢复、快照刷新、迟到事件拒绝；仅启用已验收且被授权的提交、取消等操作，错误/结果未知不被显示为成功；未实现能力保持禁用。
- [ ] 验收实际 API 合同、权限拒绝、重连、重复/乱序事件、取消意图与结果核验。桌面退出不等于任务终止。真实个人能力、远程设备、Computer Use 和完整桌面产品化仍依赖其原阶段。

## 4. Phase 2 — Personal Capabilities

- [ ] Capability Registry、Provider 契约、MCP Adapter 与细粒度权限。
- [ ] Calendar、AI Quota 只读提供器；按需扩展 Mail、Files、Documents。
- [ ] 请求超时、并发上限、合并、独立退避、缓存、代次和陈旧状态。
- [ ] macOS、Windows、Linux 平台边界；只实现已验证能力。

验收：Agent 可以在明确授权范围内执行跨能力查询。使用合成接口验证权限、未知/零额度、过期、超时、乱序结果与撤销。真实账号必须有独立授权。未经批准不增加写操作。

### 4.1 Query Runtime 条件研究路线

本节仅记录可能的依赖关系。各编号均未立项，不代表排期或实施授权。现有固定读取保持为基线。Phase 0–7 和 S/D/DU 的原有顺序不变。详见 [查询设计](RESOURCE-QUERY-DESIGN.md)。

- QR0 为独立研究，须另行授权。比较类型化查询与现有固定读取的需求、语义、开销和权限边界。
- QR1 依赖有价值的 QR0 实测、Phase 1-S7 完整验收和明确立项决策。获准后再考虑最小合成资源模型及授权读取接口。
- QR2 依赖 QR1 验收。候选范围包括有界 Query IR、拒绝、分页、预算、取消回收及固定接口对照。
- QR3 依赖 QR2 和 Phase 2 Gateway/MCP 的身份与策略验收。仅评估合成结构化查询、审计、断开回收和错误脱敏。
- QR4 依赖 QR3。仅在文本表达有实测收益时评估 AQL，未达要求保持入口关闭。
- QR5 依赖 QR2、Phase 3/6 和 DU2 的对应验收。Rune 查询交互还须满足 DU3、D4 的前置条件。
- QR6 依赖 QR3、相关 Phase 2/4/5/7 验收和独立需求评审。外部来源及多设备须单独授权，不默认出站。

QR0–QR6 不构成 Phase 1 退出条件。PAP 不默认引入通用 SQL、完整 PromQL、Prometheus、DataFusion、Dolt 或独立时序库。具体预算须经实测和决策确认。

## 5. Phase 3 — Event-driven Automation

- [ ] 结构化事件、持久日志、订阅、确定性过滤和 Routine。
- [ ] 去重、冷却、限流、触发预算和循环检测。
- [ ] 事务性任务投递、断点恢复、重试退避、审计。
- [ ] 精确审批协议；受控草稿写入；禁用未获授权外部副作用。

验收：重复或乱序事件、时钟变化、重启、临时故障不造成无界增长或重复副作用；审批过期、参数改变、重放、撤销均被拒绝。

## 6. Phase 4 — Remote Worker

- [ ] 设备配对、mTLS、独立身份、证书轮换及撤销。
- [ ] Worker 能力与版本协商、心跳、readiness、重连与背压。
- [ ] 安全域准入、能力路由、执行租约和 fencing token。
- [ ] 本地日志、结果 ACK、断线对账、取消传播。
- [ ] 冻结 PAP 自有 Worker 消息 Schema、规范化请求绑定、租约/状态/错误语义和回归向量；不建立外部产品兼容合同。
- [ ] 隔离的 Home/Office/Cloud 测试节点；不连接真实办公设备。

验收：远程执行一个合成只读任务；验证断线、网络分区、重复分发、旧租约、设备撤销、Manager/Worker 重启。跨域请求与数据传输默认拒绝；未知外部结果进入核验状态。

## 7. Phase 5 — Computer Use

- [ ] 首先实现隔离浏览器环境中的结构化读取。
- [ ] Windows Session Worker、UI Automation；随后按需实现 macOS/Linux Adapter。PAP 管理 Computer Use 控制协议、租约和全局状态；保留隔离浏览器及既定隔离 Windows 合成 Office 闭环，各平台分别验收。
- [ ] 本地策略、目标应用允许列表、Desktop Lease、输入和屏幕权限。
- [ ] Observe、Live View、Pause、Take Over、Resume、Emergency Stop。
- [ ] 目标窗口变化、锁屏、注销、权限撤销和进程回收。
- [ ] 核验受控文档草稿输出；审计动作与产物。

首个办公闭环：隔离 Windows 测试环境内读取合成日程和邮件、汇总测试 Excel、生成 Word 日报草稿，用户审核。禁止真实企业数据和自动发送。

验收：流程有可验证产物；人工接管后无新 Agent 输入；未授权应用、锁屏和撤销均被拒绝；中断后不盲目重放提交操作；屏幕与产物不越过安全域。

## 8. Phase 6 — Rune Desktop

- [ ] 在已验收 D1–D4 的基础上扩展完成 DU0–DU3 等价验收后的 Rune 客户端、Agent/Task/Routine/Worker/审批与能力管理；不重复提前交付的窗口、客户端合同或已完成联调。
- [ ] SSE 事件、连接恢复和权威状态快照。
- [ ] PAP Desktop 管理全局 Agent/Task/Worker/Routine/审批；保持权威状态来源，不复制 Runtime 或共享活动数据库。
- [ ] 任务结果、产物、审计与人工接管界面。
- [ ] 有界列表、异步 UI、隐私与连接状态提示。

验收：客户端退出不影响独立远程已授权任务；重开后恢复状态；状态、审批和接管交互正确。实际窗口验证与 Headless 测试分别记录。不默认实现灵动岛或桌面宠物。

## 9. Phase 7 — Productization

- [ ] 自托管部署、安装、配置、诊断、备份与恢复。
- [ ] 升级、兼容性、签名与发布流程。版本准备 PR 同步 README、CHANGELOG、两个 Cargo 清单及锁文件、开发计划、部署手册；合并后的确切 main SHA 必须通过 Rust CI、Desktop CI 与适用实际验收，方可按 [Release 规范](RELEASE.md) 创建签名正式 Tag、核验适用产物/镜像 digest/签名及 GitHub Release；纯文档过滤不免除发布门禁，发布自动化仍待本阶段验收。
- [ ] 独立安装、升级、发布与回滚；按 PAP 自身固定 SHA 和协议版本维护兼容矩阵，验证研发环境报告及故障恢复。
- [ ] 安全审计、使用文档、数据保留和删除策略。
- [ ] 用户工作流、商标清查、品牌与分发及商业化验证。

验收：新用户可按文档独立完成安装、设备配对、授权及首个实际工作流；升级与恢复可复现。安全审计和商店审核的结果如实记录。未通过验收不得声称生产可用。

## 10. MVP 退出条件

1. 可创建长期 Agent，在已授权的隔离合成环境验证一个真实 Harness Adapter；Mock 路径仅为中间里程碑。
2. 持久任务和执行记录，严格状态机，支持可靠取消和重启恢复。
3. Tasks/System 只读能力有真实授权检查和有界结果。
4. 执行环境和工具权限不可由模型绕过；缺少隔离时拒绝真实敏感操作。
5. 一个定时任务具备可验证的原子触发与去重。
6. REST/CLI 与实时事件闭环，不依赖完整 GUI。
7. 具备确定性测试和可验证工作准备报告。
8. Phase 0-G 和 Phase 1-S1 至 S7 全部适用门禁关闭；未验证平台真实执行能力默认不启用。

首期不做插件市场、多租户、通用远程 Shell、企业生产环境操作、任意高风险写入、完整 Computer Use 或全部跨平台集成。

## 11. 测试与质量

| 范围 | 验收重点 |
| --- | --- |
| Runtime | 会话恢复、取消传播、进程树回收 |
| Scheduler | 准入、并发限制、重复触发、时间变化 |
| Storage | 事务、崩溃恢复、迁移、备份 |
| Event Engine | 重复、乱序、失败投递、限流 |
| Worker | 断网、重连、撤销、过期租约 |
| Capability | 超时、权限拒绝、响应上限、陈旧结果 |
| Security | 提示注入、越权、凭据泄露、跨域数据、资源耗尽 |
| Approval | 过期、参数变化、重复使用、撤销 |
| Computer Use | 锁屏、焦点变化、接管、输入冲突、结果未知 |
| Desktop | 断线恢复、状态一致性、窗口和性能 |

测试设施：Mock Harness、Fake Worker、模拟时钟、合成邮件/日历、临时目录和故障注入。不得使用未经授权的私人账号、真实企业环境或用户桌面。

初始化 Rust 工程后执行格式化、workspace check、Clippy 和测试。记录实际工具链和结果，不把跨目标编译当作真实平台运行验收。性能基线包含排队与投递延迟、重连时间、取消响应、内存、模型成本、任务成功率与人工介入率；先测量后定义指标目标，不提前承诺 SLA。

## 12. 研究与治理

优先研究 SuperBot 运行时、岛仔 Provider 和 Arcane 远程管理；Svix、Unkernel 和 GPUI Kit 按具体问题引入。禁止直接合并完整上游项目。对第三方代码保留必要版权与许可。

ForgeLab 继续作为当前主力产品开发项目；PAP 为独立孵化项目。许可证为 GPL-3.0-only；正式名称已确认为 Personal Agent Platform（PAP）；商标清查、商业模式及商店分发仍待后续处理。

## 13. 当前执行队列与文档职责

2026-12-30 核对 PR #90 合并后的主线证据。

- 主线 `dff27ab14197ee19c873c4f5f4235605394b3dee` 固定 Rust 1.101.0。[Rust CI 52558738052](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558738052) 五作业成功。
- [Desktop CI 52558737858](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737858) 和 [Rune CI 52558737897](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737897) 的 Linux 作业成功。两个 macOS 作业均取消，执行 0 个步骤。注释均说明托管 ARM64 运行器未接单。两次工作流整体均为 failure。[Desktop 作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737858/job/162650900500) · [Rune 作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737897/job/162650934678)
- [Release preflight 52558737854](https://github.com/bruceblink/personal-agent-platform/actions/runs/52558737854) 的一致性和合成检查成功。精确 SHA 发布检查按条件跳过，未正式发布。
- 本机 macOS ARM64 使用 Rust 1.101.0 验证该提交。根 Workspace 146 项、GPUI 28 项、Rune 默认 24 项和 history 37 项测试通过。24 组离屏检查和 11 项反向检查通过。本次文档审查不继续监听托管 macOS 作业。正式发布仍按 Release 规范验收。

2026-12-29 核对 S4-B 证据。传输和启动预算已进入主线，固定探针采用 30 秒启动/初始化时限、120 秒会话上限、1 MiB 单帧、8 MiB stdout、1 MiB stderr 和最多 8 个待发请求。`669683b` 的 Rust 五项与 Desktop 两项通过。`a1306d0` 的 Rust 五项通过，特权作业实际记录 `PAP_TRUSTED_APP_SERVER_TRIAL_NOFILE=PASS soft=128 hard=128 pre_exec_observed=true post_init_observed=true`。该提交的 Desktop Linux 成功，macOS 取消。后续 `4808af6` 的 Rust 与 Desktop 均通过。固定探针仍使用直接 SIGKILL 和 5 秒直接子进程回收预算。取消宽限 2 秒、2 秒回收确认、cgroup 聚合配额和完整进程树回收仍待实现及验收。[传输 Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/51787586684) · [128 上限特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/51822207453/job/160211557791) · [该提交 Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/51822207452) · [后续 Rust CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/51923978678) · [后续 Desktop CI](https://github.com/bruceblink/personal-agent-platform/actions/runs/51923978719)

`dea0cdd` 已对齐 Release preflight 与 Rust CI 特权作业名称。发布一致性和合成检查成功，正式发布的确切 SHA 检查按触发条件跳过。PR #84 的主线合并提交只有研究文档变更。现行触发规则以工作流文件为准。[Release preflight](https://github.com/bruceblink/personal-agent-platform/actions/runs/52033964779) · [桌面 CI 边界研究](DESKTOP-CI-WORKSPACE-BOUNDARIES.md)

2026-12-30 核对结果如下。

- `800468c8715e0cf41c09535ec98976b618cf0d89` 的 [Rune DU0 52546223078](https://github.com/bruceblink/personal-agent-platform/actions/runs/52546223078) Linux/macOS 均通过，各 18 + 6 项 Rust 测试、11 项 Python 检查和四个离屏标记通过。主会话核对两平台完整提交标识及各 24 组 PNG/JSON 摘要，下载产物上的 11 项反向检查均通过。
- [Desktop CI 52546222988](https://github.com/bruceblink/personal-agent-platform/actions/runs/52546222988) 两平台各 27 项测试通过。Linux 的 GPUI 原生交互与历史检查通过，macOS 仅编译和测试。[Release preflight 52546222979](https://github.com/bruceblink/personal-agent-platform/actions/runs/52546222979) 的一致性作业及 13 项测试通过，精确 SHA 发布检查按 push 条件跳过。未发布。根 Rust CI 未触发。

- 当前 Rune 任务工作台候选为 `800468c8715e0cf41c09535ec98976b618cf0d89`。本机 macOS ARM64 的 Rust 1.100.1 验证通过 18 + 6 项测试、12 组导航、9 组筛选、3 组跨页离屏检查及 11 项反向检查。已核对 24 组 PNG 与 JSON 摘要。Release preflight 的版本一致性及 13 项测试通过。主会话已核对适用托管 CI 和产物，DU1 合成与离屏范围已关闭。见 [DU1 验收记录](PHASE-1-DU1-RUNE-ACCEPTANCE.md)。
- `d981a7f` 的 [Rune CI 52542255672](https://github.com/bruceblink/personal-agent-platform/actions/runs/52542255672) 两平台通过。[Desktop CI 52542255648](https://github.com/bruceblink/personal-agent-platform/actions/runs/52542255648) 整体为 failure。Linux 通过。[macOS 作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/52542255648/job/162562795263) 最终为 cancelled，执行 0 个步骤。作业注释说明托管 ARM64 运行器未接单。

- `ef1a615000bb23bdc0e70f884bb9a27bf1b502dc` 的 [Rune CI 52436107609](https://github.com/bruceblink/personal-agent-platform/actions/runs/52436107609) 在 Linux/macOS 通过合成和离屏检查。[Desktop CI 52436107605](https://github.com/bruceblink/personal-agent-platform/actions/runs/52436107605) 两平台通过。Linux 原生检查属于旧 GPUI 客户端，不能替代 Rune 原生验收。该提交未触发根 Rust CI。
- `50203146eeaac6edcfe28209b33a7cad5b0c64a5` 的 [Desktop CI 52427147675](https://github.com/bruceblink/personal-agent-platform/actions/runs/52427147675) 两平台通过。[Rust CI 52427147727](https://github.com/bruceblink/personal-agent-platform/actions/runs/52427147727) 整体为 failure。Linux、Windows、协议和特权四项成功。两次 macOS ARM64 作业均在执行步骤前取消，注释均说明托管 runner 未接单。[首次作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/52427147727/job/162177367434) · [重跑作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/52427147727/job/162500042483)。该提交的 macOS 验证仍待恢复，尚无代码测试失败或通过的结果。

### 历史验收与变更记录

以下按各次实施时的范围和证据记录。涉及已撤回联合方案的描述只用于回溯。

状态：Phase 0、Phase 0-G、S1、S2、S3、S4-A、D1、D2 与 D3 已验收关闭。D3 [PR #29](https://github.com/bruceblink/personal-agent-platform/pull/29) 与 S4-B 归档密封 [PR #30](https://github.com/bruceblink/personal-agent-platform/pull/30) 已合并，组合主线 `6ff799a793f4e552d0889cef95aa729ea7ba32c6` 的 [Rust CI 48677094588](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094588) Linux 172、macOS/Windows 各144、固定隔离协议10项，[Desktop CI 48677094498](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094498) Linux/macOS 各27及 Linux 原生 D1/D2/D3、WAL/X11/文件字节不变验证均成功。 S4-B [PR #31](https://github.com/bruceblink/personal-agent-platform/pull/31) 已合并并完成安全暂存、挂载身份检查及真实只读 tmpfs 子切片验收。main `b6d9bd9b793ec9c6cb95d8c96659e9bb210b7991` 的 [Rust CI 48681180287](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287) Linux Workspace 185 + parser 3、macOS/Windows 各144、既有固定隔离协议10项；[Desktop CI 48681180346](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180346) Linux/macOS 各27及 Linux D1/D2/D3、WAL/X11/文件字节不变均成功。[真实挂载 job 149632135003](https://github.com/bruceblink/personal-agent-platform/actions/runs/48681180287/job/149632135003) 实际验证52条目、540530246字节、superblock ro 和内核 EROFS，未执行包内程序。[PR #33](https://github.com/bruceblink/personal-agent-platform/pull/33) 最小权限准备与只读冻结子切片已验收关闭。main `63a95bd0d1e5a306b5b05466ff400c649938ddb7`，[Rust CI 48708618849](https://github.com/bruceblink/personal-agent-platform/actions/runs/48708618849) Linux Workspace191+parser3、macOS/Windows 各144、既有隔离协议10项；[Desktop CI 48708618842](https://github.com/bruceblink/personal-agent-platform/actions/runs/48708618842) 两平台各27，Linux D1/D2/D3、WAL/X11/文件字节不变通过。[真实挂载 job 149726016846](https://github.com/bruceblink/personal-agent-platform/actions/runs/48708618849/job/149726016846) 原52条目只读暂存与新52条目三入口模式冻结均通过，仍 noexec、superblock ro、EROFS。该结果不证明真实 Harness 执行。[PR #35](https://github.com/bruceblink/personal-agent-platform/pull/35) Linux 独占直接子进程与 pidfd 回收子切片已验收关闭。main `d546840f5b1d2c503775f51e1aee3053bddf1f42`，[Rust CI 48717430857](https://github.com/bruceblink/personal-agent-platform/actions/runs/48717430857) Linux Workspace200+parser3、macOS/Windows各144、原隔离协议10项和两个真实只读 mount 场景；[Desktop CI 48717430852](https://github.com/bruceblink/personal-agent-platform/actions/runs/48717430852) 两平台各27，Linux D1/D2/D3/WAL/X11/文件字节不变均通过。直接子进程退出并非完整进程树回收证据。[PR #37](https://github.com/bruceblink/personal-agent-platform/pull/37) 真实 namespace 身份与监督器直接子进程归属子切片已验收关闭。main `4d5060186e76a746e9c3d9469fa30987133f259e`，[Rust CI 48725012495](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012495) Linux Workspace206+parser3、macOS/Windows各144、原隔离协议10项、两个真实 mount 和新 namespace probe；[Desktop CI 48725012468](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012468) 两平台各27，Linux 原生 D1/D2/D3/WAL/X11/fixture bytes 均通过。[真实 namespace job149780291051](https://github.com/bruceblink/personal-agent-platform/actions/runs/48725012495/job/149780291051) 已实际核验五类身份、PID1、同 scope、foreign mount 拒绝及直接回收。[PR #39](https://github.com/bruceblink/personal-agent-platform/pull/39) 固定子进程凭据与 per-process 资源限额核验子切片已验收关闭。main `ab84ef1e01129f285a844894bef6030d5ce8afbe`，[Rust CI 48731414556](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414556) Linux Workspace213+parser3、macOS/Windows各144、原协议10项及两个真实 mount、namespace 与新 profile；[Desktop CI 48731414545](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414545) 两平台各27及 Linux native/WAL/X11/fixture bytes 均通过。[真实降权 job149801401420](https://github.com/bruceblink/personal-agent-platform/actions/runs/48731414556/job/149801401420) 实际验证固定 UID/GID、五零能力集、NoNewPrivs、五组 RLIMIT，root/错误 NOFILE 拒绝及直接回收。该配置非真实 Harness 容量或 aggregate 限额证明。[PR #41](https://github.com/bruceblink/personal-agent-platform/pull/41) 继承 stdio 文件描述符边界核验子切片已验收关闭。main `e00082fff9130a2b84e4d9a1eccdd65cbdfb774f`，[Rust CI 48788358275](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358275) Linux Workspace218+parser3、macOS/Windows各144、原协议10项、两个真实 mount、namespace、profile 和新 FD probe；[Desktop CI 48788358276](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358276) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实 FD job149994512579](https://github.com/bruceblink/personal-agent-platform/actions/runs/48788358275/job/149994512579) 实际确认三匿名管道 identity/方向、错误 transport 与额外 FD 拒绝、直接回收。[PR #43](https://github.com/bruceblink/personal-agent-platform/pull/43) 文件系统根与工作目录身份子切片已验收关闭。main `6ced9fac2dc6e58975f5bc5286b429c4789e43aa`，[Rust CI 48794907624](https://github.com/bruceblink/personal-agent-platform/actions/runs/48794907624) Linux Workspace223+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD 和新 root scope；[Desktop CI 48794907646](https://github.com/bruceblink/personal-agent-platform/actions/runs/48794907646) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实 root job150017375441](https://github.com/bruceblink/personal-agent-platform/actions/runs/48794907624/job/150017375441) 已实际 pivot_root/detach old-root、固定 /work、共享根及错误 cwd 拒绝、stdio 与直接回收。[PR #45](https://github.com/bruceblink/personal-agent-platform/pull/45) 固定合成根挂载白名单子切片已验收关闭。main `9016d3c1dac07b7993887836688676b089be50f5`，[Rust CI 48799504846](https://github.com/bruceblink/personal-agent-platform/actions/runs/48799504846) Linux Workspace229+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD/root scope 和新合成挂载白名单；[Desktop CI 48799504918](https://github.com/bruceblink/personal-agent-platform/actions/runs/48799504918) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过，macOS 重跑实际成功。[真实 mount job150033430007](https://github.com/bruceblink/personal-agent-platform/actions/runs/48799504846/job/150033430007) 实际核验三挂载、父挂载身份、private propagation、/usr 只读视图、额外挂载拒绝及恢复、子进程挂载范围。[PR #47](https://github.com/bruceblink/personal-agent-platform/pull/47) 固定冻结发行包安装位置与挂载身份绑定子切片已验收关闭。main `966836a47665f9251f8e8d568660249112e29f95`，[Rust CI 48817763253](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763253) Linux Workspace236+parser3、macOS/Windows各144、既有协议10项、两真实 mount、namespace/profile/FD/root scope、合成挂载白名单及新冻结安装树；[Desktop CI 48817763292](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763292) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实冻结安装树 job150097990813](https://github.com/bruceblink/personal-agent-platform/actions/runs/48817763253/job/150097990813) 实际核验固定52条目、三挂载、noexec、包 superblock ro、EROFS、错误替换挂载及额外根目录拒绝、根预算与恢复、无宿主 /usr。冻结安装树未授权执行。[PR #49](https://github.com/bruceblink/personal-agent-platform/pull/49) 固定 Loopback 网络拓扑与单播策略路由核验子切片已验收关闭。main `341c423a128c1e8b539dc1bb470f0d54c6a8421d`，[Rust CI 48906998587](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998587) Linux Workspace249+parser3、macOS/Windows各144、原协议10项及既有特权探针；[Desktop CI 48906998475](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998475) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实网络 job150412391929](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998587/job/150412391929) 实际核验私有 PID1/降权独占子进程网络范围、IPv4-only、IPv4/IPv6 单播策略、非法接口/地址/路由/组播路由拒绝及恢复、合成 TCP 与外部 netns 身份不变。该结果仅为受控时点观察，不证明持续网络隔离、任意 socket family/继承 socket 安全或完整进程树回收。 [PR #51](https://github.com/bruceblink/personal-agent-platform/pull/51) 固定执行入口 ELF 格式核验子切片已验收关闭。main `db8a16057b9dab5f3a3f6e05d5e62958d49abff8`，[Rust CI 48924871625](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871625) 五作业通过，Linux Workspace254+parser3、macOS/Windows各144、固定协议10项；[Desktop CI 48924871652](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871652) 两平台各27，Linux 原生 D1/D2/D3、WAL 和快照字节完整性通过。[真实特权 job150472792739](https://github.com/bruceblink/personal-agent-platform/actions/runs/48924871625/job/150472792739) 实际验证 `PAP_FROZEN_EXECUTABLE_PROFILE=PASS entries=3 noexec=true`，保留全部旧挂载、namespace、profile、FD、root/cwd、网络验收。该结果只证明固定 ELF 格式和冻结安装绑定，不证明实际执行、可信 Launcher 或完整隔离。 [PR #53](https://github.com/bruceblink/personal-agent-platform/pull/53) 固定合成程序最小执行验证子切片已验收关闭。main `532317996e4c02ddf3bd73b16132e66fbbe61261` 与受测候选树 `1311786744f641f45a63ff44d55c4373177f664f` 一致；[Rust CI 48937693678](https://github.com/bruceblink/personal-agent-platform/actions/runs/48937693678) 五作业成功，Linux Workspace254+parser3+新例程2、macOS/Windows各144、固定协议10项；[Desktop CI 48937693685](https://github.com/bruceblink/personal-agent-platform/actions/runs/48937693685) 两平台各27、Linux 原生 D1/D2/D3/WAL/X11/快照字节完整性通过。[真实特权 job 150514889901](https://github.com/bruceblink/personal-agent-platform/actions/runs/48937693678/job/150514889901) 两个新增 PASS marker 实际出现，核验固定摘要、错误摘要拒绝、readiness、固定 profile/stdio/root/mount/loopback、自然直接子进程回收、入口及外部环境不变。仅证明固定 Linux x86-64 合成程序的一次受控执行；不授权执行冻结发行包，不证明真实 Harness、持续隔离或任意进程树回收。 [PR #55](https://github.com/bruceblink/personal-agent-platform/pull/55) 固定合成可执行安装冻结与运行时身份核验子切片已验收关闭。main `cba36df1cf68298733a62b88699e48155af42d27` 与受测候选 tree `4cdb786edf3dd4c0d903ca4ae798c9d792ac8235` 一致；[Rust CI 48951062972](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062972) 五作业成功，Linux Workspace257+parser3+example2、macOS/Windows各144、固定协议10项；[Desktop CI 48951062993](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062993) 两平台各27、Linux 原生 D1/D2/D3/WAL/X11/fixture bytes PASS。[真实特权 job 150558147588](https://github.com/bruceblink/personal-agent-platform/actions/runs/48951062972/job/150558147588) 实际核验 `PAP_SYNTHETIC_ROOT_FROZEN=PASS` 和 `PAP_SYNTHETIC_FROZEN_IDENTITY=PASS`，root mount/superblock ro、EROFS、运行中身份绑定、同字节异 inode 拒绝、两个直接子进程自然退出回收及回收后拒绝；保留旧门禁。仅限固定合成程序，不证明原子 exec FD 绑定、真实 Harness、完整进程树回收或持续隔离。 [PR #57](https://github.com/bruceblink/personal-agent-platform/pull/57) 固定发行包执行前入口身份绑定子切片已验收关闭。main `aef973325206e645d398836362c9bf16a43471f7`，受测候选 tree `7e4999a803096b7d8007e2b8e41c09965fe6901e` 与合并后 main tree 一致；[Rust CI 48961385234](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385234) 五作业成功，Linux Workspace258+parser3+example2、macOS/Windows各144、固定协议10项；[Desktop CI 48961385249](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385249) 两平台各27，Linux 原生 D1/D2/D3/WAL/X11/fixture bytes PASS。[真实特权 job 150591162926](https://github.com/bruceblink/personal-agent-platform/actions/runs/48961385234/job/150591162926) 实际验证 `PAP_FROZEN_ENTRYPOINT_BINDING=PASS`、`PAP_FROZEN_EXECUTABLE_PROFILE=PASS`、`PAP_FROZEN_PACKAGE_MOUNT=PASS`，拒绝额外根目录和替换挂载并恢复；同时保留全部历史 namespace/profile/FD/root/mount/network/frozen identity/合成入口门禁。实际包保持 readonly/noexec，未运行包内程序。 [PR #59](https://github.com/bruceblink/personal-agent-platform/pull/59) 固定三入口只读执行视图子切片已验收关闭。main `561715280e3afe8a7a1df7d37bf19f2d7cf13561` 与候选 tree `0c2ec0ea3f70470459349c2ea2f302180279eb6f` 一致；[Rust CI 48977477717](https://github.com/bruceblink/personal-agent-platform/actions/runs/48977477717) 五作业成功，Linux Workspace259+parser3+example2、macOS/Windows各144、固定协议10项；[Desktop CI 48977477732](https://github.com/bruceblink/personal-agent-platform/actions/runs/48977477732) 两平台各27及 Linux D1/D2/D3/WAL/X11/fixture bytes PASS。[真实特权 job 150642179908](https://github.com/bruceblink/personal-agent-platform/actions/runs/48977477717/job/150642179908) 实际核验 `PAP_FROZEN_EXEC_VIEW=PASS`、`PAP_FROZEN_EXEC_VIEW_NEGATIVE=PASS`、七挂载、原始包/第二目录 noexec、三文件只读 exec、额外挂载与 flags 变更拒绝及恢复；保留旧门禁，未执行任何包内程序。 完整 S4-B 仍需可信 Launcher、独占 supervisor、持续网络/FD 安全、aggregate 资源限制及真实协议 driver。 完整 S4 与 MVP 尚未验收，原安全及依赖门禁保留。

2026-12-13 增量：[PR #61](https://github.com/bruceblink/personal-agent-platform/pull/61) 的固定 App Server 启动合同与运行中身份核验子切片已合并并按受限范围验收；受测 main [b797d6766fd7c5c75b7ba47c07012c695252d91d](https://github.com/bruceblink/personal-agent-platform/commit/b797d6766fd7c5c75b7ba47c07012c695252d91d)，[Rust CI 49065261260](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260) 五作业和 [Desktop CI 49065261290](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261290) 两作业均成功；Linux 新增四项合成回归均通过，既有真实特权隔离探针保留。只关闭合同/观察子切片，不证明真实启动、原子执行绑定、持续隔离或完整回收。

2026-12-24 增量：PAP [PR #76](https://github.com/bruceblink/personal-agent-platform/pull/76) 已 Rebase 合并至 `db8389bd4706b727a64fba157bc70a243f32a387`。[主线 Rust CI #49423742068](https://github.com/bruceblink/personal-agent-platform/actions/runs/49423742068) 五项全部成功；Linux 特权 job [152130569211](https://github.com/bruceblink/personal-agent-platform/actions/runs/49423742068/job/152130569211) 实际出现 `PAP_SYNTHETIC_REJECTION_REAP=PASS wrong_inode_rejected=true stdin_open_until_signal_exit=true rejected_direct_children_reaped=true output_drained=true natural_positive_exit=true`。关闭固定合成拒绝回收子切片；不关闭完整 S4-B。同期 Ramag main `b2aa13e8b5344762b04ea97d1f604ad63ea67e74` 的 macOS 摘要采样已由 [Desktop CI #51508238443](https://github.com/bruceblink/ramag-platform/actions/runs/51508238443) 四作业验收，J1-A 仍未关闭。下一项仍是可信 Linux Launcher 的无账户合成 App Server 启动，完整进程树与持续隔离门禁保留。

2026-12-24 PAP 主线候选 `36bd1fb4e9fd624f90fcc6bb89325a0ffdc61715` 已通过 Sprite Rust 1.100.1 fmt、Workspace Check、严格 Clippy、`trusted-app-server-probe` 189 项测试和 Linux musl 静态构建；[Desktop CI #51529808194](https://github.com/bruceblink/personal-agent-platform/actions/runs/51529808194) Ubuntu/macOS 两项成功。[Rust CI #51529808224](https://github.com/bruceblink/personal-agent-platform/actions/runs/51529808224) 中 Ubuntu、Windows 与协议验收成功；特权 job [159253198485](https://github.com/bruceblink/personal-agent-platform/actions/runs/51529808224/job/159253198485) 实际到达 `PAP_TRUSTED_APP_SERVER_HELPER=LAUNCH_PASS`，但随后以 `App Server initialize send: DeadlineExceeded` 失败。原因是例程把 stdio handoff 后的 helper gate、启动及身份复核一并计入 30 秒 transport wall-time，发送 initialize 前即耗尽；不代表 initialize 回复或成功握手。后续候选只把 main-only acceptance probe 的 wall-time 调至合同上限 120 秒，协议及生产策略不变；需用新主线 CI 重验实际 initialize/initialized、EOF 和回收，之前不关闭本切片或 S4-B。

2026-12-24 PAP 后续 main `823761e5b611ca025b3e4513aa965fe2172332f1` 将受限 transport budget 提至 120 秒后，[Rust CI #51532021408](https://github.com/bruceblink/personal-agent-platform/actions/runs/51532021408) Ubuntu、Windows 和独立协议 job 通过；特权 job [159260373271](https://github.com/bruceblink/personal-agent-platform/actions/runs/51532021408/job/159260373271) 已实际启动 App Server 并收到 initialize 回复，失败于 initialized 写入时发现 `Protocol(InvalidEnvelope)`。这将首个时限问题推进到实际协议输出校验，不计为握手成功。当前仅在 `trusted-app-server-probe` 下加入 512 字节上限的失效 stdout 帧预览及十六进制诊断，避免输出原始控制字符；回归、Workspace Check、两项严格 Clippy 与 Linux musl 静态构建通过，特性库测试 190 项通过。下一次主线特权 job 需查明被拒绝帧并验证握手；不能放宽通用协议 parser 或据此关闭 S4-B。

2026-12-24 PAP main `bbe6b72678ee89247fdfe3e3a50cccadcefef5cd` 的 [Rust CI #51534479485](https://github.com/bruceblink/personal-agent-platform/actions/runs/51534479485) 常规 Linux/Windows/macOS 与固定协议作业通过；[Desktop CI #51534479496](https://github.com/bruceblink/personal-agent-platform/actions/runs/51534479496) Linux 通过、macOS 取消。特权 job [159268368657](https://github.com/bruceblink/personal-agent-platform/actions/runs/51534479485/job/159268368657) 已推进至真实 `initialized` 写入，随后在刷新输出时以 `Protocol(InvalidEnvelope)` 失败；有界诊断捕获到 Codex v0.167.0 的有效 `configWarning` 通知，其信封包含可选 `emittedAtMs`。固定上游 `ServerNotificationEnvelope` 确认该字段是可选时间戳。下一候选仅允许非负 `emittedAtMs` 出现在通知信封，并且 main-only 启动 smoke 只容忍最多四条、按固定 schema 校验的 `configWarning`；其他帧、通知或多余字段仍拒绝，刷新阶段非告警帧立即失败。Sprite Rust 1.100.1 的特性库测试 191 项、全工作区测试、fmt、workspace check、严格 Clippy、特性 Clippy 与 Linux musl 静态构建通过。新主线 CI 及真实 initialize/initialized、EOF 和直接回收仍待复验；不关闭本启动切片、J1-A 或 S4-B。

2026-12-24 PAP main `fdc4c5e2b825d23fe6c517170ed7c875485b111f` 的 [Rust CI #51538332277](https://github.com/bruceblink/personal-agent-platform/actions/runs/51538332277) Linux、macOS、Windows 与固定协议作业全部通过；[Desktop CI #51538332368](https://github.com/bruceblink/personal-agent-platform/actions/runs/51538332368) 两平台通过。真实特权 job [159280911047](https://github.com/bruceblink/personal-agent-platform/actions/runs/51538332277/job/159280911047) 通过既有挂载/namespace/root 前置并到达 `PAP_TRUSTED_APP_SERVER_HELPER=LAUNCH_PASS`，但 EOF drain 收到一帧未分类协议输出并以 `unexpected App Server protocol output after EOF` 拒绝，未产生最终启动/回收 PASS。下一候选在有界 EOF drain 中仍只接受最多四条 schema 合法的 `configWarning`，并延后输出计数 marker；其他帧继续 fail-closed，同时新增不含 payload、method 最多 64 字符的拒绝诊断。Sprite 全工作区与 191 项特性测试、fmt、workspace check、严格/特性 Clippy 和 Linux musl 静态构建通过；新主线特权 CI 待跑，不关闭启动切片、J1-A 或 S4-B。

2026-12-24 PAP main `9c5022a62a4aace54211e79a36dd1be3b60b6e61` 的 [Rust CI #51540469170](https://github.com/bruceblink/personal-agent-platform/actions/runs/51540469170) 常规 Linux/macOS/Windows 与固定协议作业全部成功；真实特权 job [159287892756](https://github.com/bruceblink/personal-agent-platform/actions/runs/51540469170/job/159287892756) 通过原挂载、namespace 与冻结 root 门禁并到达 `LAUNCH_PASS`，随后在握手阶段拒绝一条受限启动告警。日志没有暴露载荷或 method，故原因尚未确定。下一候选为启动通知拒绝增加只记录 kind、截断 method、静态拒绝原因与最多八个字段名的诊断，并按固定 schema 允许空字符串 summary（仍有长度上限）；未知 method、未知字段、其他类型及不合 schema 的值继续 fail-closed。Sprite 全工作区与 191 项特性测试、fmt、workspace check、严格/特性 Clippy 和 Linux musl 静态构建通过，新主线特权 CI 待跑；不关闭启动切片、J1-A 或 S4-B。

2026-12-24 PAP #157 的特权 job [159292348356](https://github.com/bruceblink/personal-agent-platform/actions/runs/51541819212/job/159292348356) 已记录安全的 method/字段诊断：Codex v0.167.0 在初始化阶段发送 `remoteControl/status/changed`，schema 为 `environmentId`、`installationId`、`serverName`、`status`。固定版本 schema 将状态限制为 disabled/connecting/connected/errored；上游无 enrollment 测试明确确认 disabled 且 `environmentId=null`。本地候选仅在四键闭集、两个身份字段为有界字符串、状态恰为 disabled 且环境 ID 明确为 null 时接受该通知；其余状态、环境 ID、字段和 method 仍拒绝，通知与 `configWarning` 共享最多四条预算，不记录身份值。Sprite Rust 1.100.1 的全 workspace 测试、191 项 probe 库测试、新增例程 2 项正反向测试、fmt、workspace check、严格 workspace/feature Clippy 和 Linux musl 静态构建均通过；此候选的 main Rust/特权 CI 仍待执行，启动 smoke、S4-B、J1-A 均未关闭。

2026-12-24 PAP main `22688f2baa76d8a75c70f4604d3277d5e683e972` 增加 feature-gated 固定 helper 错误 gate 负向验收。其 [Rust CI #160](https://github.com/bruceblink/personal-agent-platform/actions/runs/51556154188) 的 Ubuntu、Windows、macOS、协议 job 成功；特权 job [159339771474](https://github.com/bruceblink/personal-agent-platform/actions/runs/51556154188/job/159339771474) 已记录错误 gate 拒绝、双流 EOF、helper 实际 wait/reap、`codex_exec=false`，随后正常 Codex 启动与网络复核也成功，但最外层 360 秒探针预算在结束时以 exit 124 截断。main `6c6caf24dedd6b198c59d160b938da3fa27d573f` 只将该有界 shell 总时限调至 420 秒；随后 [Rust CI #161](https://github.com/bruceblink/personal-agent-platform/actions/runs/51558039974) 五项全部成功，特权 job [159346043484](https://github.com/bruceblink/personal-agent-platform/actions/runs/51558039974/job/159346043484) 再次实际验证 `PAP_TRUSTED_APP_SERVER_GATE_REJECT=PASS fixed_helper=true wrong_gate_rejected=true stdout_eof=true stderr_eof=true helper_wait_reaped=true codex_exec=false exit=7` 及正常无账户启动、EOF 双流排空、直接退出 0 和退出后的 LoopbackScope 时点复核。Sprite Rust 1.100.1 的 fmt、workspace check/Clippy、feature Clippy、feature 库测试 192 项和例程测试 2 项均通过；Desktop CI #51556154463 Linux/macOS 均通过。该 feature-only negative path 不增加生产启动 API；测试只证明固定探针路径，不证明产品级 Launcher、持续隔离或完整进程树回收。S4-B/J1-A 仍未关闭。

现有 `codex_protocol_isolated.sh` 使用独立 Python `Popen` 验证正式包、本地合成模型及 `initialize`/`initialized`，不使用账户或密钥；它不经过 Rust `PreparedAppServerCommand`、`OwnedDirectChild` 或冻结执行视图，不能代替下一切片的集成验收。

下一 PAP 切片（代码前固定范围、验收和回滚）：
- 范围：仅增加 feature-gated、main-only Linux acceptance launcher。它通过固定 `/proc/self/exe` self-image 入口重新启动本工程静态探针作为一次性 helper；helper 在现有私有 namespace 和受限 noexec tmpfs root 中应用既有 UID/GID、能力、NoNewPrivs 和 per-process 限额后，等待父监督器完成实际 profile/stdio 核验；收到固定启动 gate 后仅创建固定 `/work/.codex` 会话目录，失败即关闭，再通过固定参数和清洁五项环境 exec 只读执行视图中的 App Server。root 下的 `/work` 为无账户 smoke session 保持可写；正式发行包及其非入口别名保持 readonly/noexec。执行前严格核验没有额外继承 FD 且 0/1/2 与三条匿名管道匹配；exec 后核验 0/1/2 仍保持原管道身份与方向，允许 App Server 自己打开的运行时 FD。Rust 父端必须经 `PreparedAppServerCommand`、`OwnedDirectChild` 和 `StdioTransport` 启动，核验实际固定 inode、argv、environment、cwd、进程身份与 stdio 合同；只做无账户 `initialize`/`initialized`，EOF 后要求双流排空且直接子进程自然退出 0。拒绝任意程序、路径、argv、环境、工具调用、模型请求和宿主凭据。
- 验收：Sprite stable 1.100.1 下 fmt、workspace check、严格 Clippy、feature-enabled tests 与 Linux musl 静态构建通过；main-only Linux privileged job 下载并校验现有 pinned release，在冻结安装探针中实际启动上述固定入口，确认 profile/身份、exec 前继承 FD 边界、exec 后 stdio 身份、固定 `CODEX_HOME`、初始化、EOF、双流排空及直接 wait，并保留原有 mount、namespace、profile、FD 和 PAP_SYNTHETIC_REJECTION_REAP 标记。常规 Rust CI 全平台测试通过。实际启动结果仅证明本固定合成用例，不证明任意运行、真实账号/模型、持续隔离、完整后代树回收或 S4-B 关闭。
- 回滚：移除此 feature、固定 helper/transport 启动入口、探针子模式、目标构建/CI 命令及本候选记录；保留既有固定准备合同与全部旧特权门禁。不得回滚已有接受的前置子切片。

2026-12-15：PAP [PR #75](https://github.com/bruceblink/personal-agent-platform/pull/75) 已 Rebase 合并为 `8aae45945ce4972b804481fa58770393b9c43c1c`，受测树一致；[主线 Rust CI 49302251127](https://github.com/bruceblink/personal-agent-platform/actions/runs/49302251127) 五项通过，[真实特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49302251127/job/151697334619) 已实际出现 PAP_NATIVE_SYNTHETIC_EXEC_FD=PASS 及既有标记，关闭固定合成执行描述符子切片。Desktop CI 按既有 examples 路径规则未触发，不计为通过。Ramag PR #80 保持已验收基线；PR #81 的 macOS 作业已取消并单独重新执行，未关闭验收。

本轮 PAP 候选：固定错误 inode 运行时拒绝后保持 stdin 打开，经原 OwnedDirectChild 的 pidfd 显式停止并实际消费信号退出，再有界排空；正例仍正常 EOF 退出。预检与正常结束失败保留原错误，清理未确认附加错误，不恢复授权。四个普通回归覆盖信号回收、原错误、正常退出仍失败和竞争等待者造成所有权丢失。私有 example 模块，不变更生产 API/依赖/CI。Sprite fmt、Workspace Check、严格 Clippy 与 diff 已复验；新 PAP_SYNTHETIC_REJECTION_REAP 实际标记待主线 CI。完整 S4-B、持续隔离和整树回收不关闭，详见[合成身份验收](PHASE-1-S4-B-SYNTHETIC-FROZEN-IDENTITY-ACCEPTANCE.md)。

2026-12-14：PAP [PR #74](https://github.com/bruceblink/personal-agent-platform/pull/74) 已 Rebase 合并为 `5f984580048279ea9ec051623917e56982f6eafb`，主线 [Rust CI 49243675220](https://github.com/bruceblink/personal-agent-platform/actions/runs/49243675220)、[Desktop CI 49243675181](https://github.com/bruceblink/personal-agent-platform/actions/runs/49243675181) 和 [Release preflight 49243675213](https://github.com/bruceblink/personal-agent-platform/actions/runs/49243675213) 全部成功；[特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49243675220/job/151496102980) 实际出现 PAP_NATIVE_SYNTHETIC_PROFILE=PASS，关闭受限原生 profile 子切片。Ramag [PR #80](https://github.com/bruceblink/ramag-platform/pull/80) 四门禁通过并 Rebase 合并为 `f45d533af718f08d1f519c54084c5c7550e3ffbc`，J1-A 仍开放。

本轮候选：固定合成 ELF 持有已校验只读 CLOEXEC FD 至 exec，闭集选择真实目标摘要，自身 procfs PID 视图和 FD magic link 身份/挂载 ID 核验，拒绝同字节不同 inode 的描述符替换及两个固定镜像的错误摘要；保留旧包装路径独立对照、父端运行中镜像与三个标准流核验及直接子进程回收。提取 example 私有镜像模块，不增加依赖或生产 API。Sprite fmt、Workspace Check、严格 Clippy 通过，新增 PAP_NATIVE_SYNTHETIC_EXEC_FD 标记待主线实际验收。仅固定静态 ELF、可信冻结根和单线程上下文；不把 procfs FD 路径等同 execveat 原子性、真实发行包启动或完整树回收。详见[合成身份验收](PHASE-1-S4-B-SYNTHETIC-FROZEN-IDENTITY-ACCEPTANCE.md)。

2026-12-14：PAP [PR #73](https://github.com/bruceblink/personal-agent-platform/pull/73) Rebase 合并为 `fc9d1414f030adb4154957fbe7bc34244bbef83e`，主线 [Rust CI 49239369933](https://github.com/bruceblink/personal-agent-platform/actions/runs/49239369933) 五项与 [Desktop CI 49239370011](https://github.com/bruceblink/personal-agent-platform/actions/runs/49239370011) 两项均成功；[特权作业 151481878519](https://github.com/bruceblink/personal-agent-platform/actions/runs/49239369933/job/151481878519) 实际记录 `PAP_PREPARED_COMMAND_SCOPE=PASS original_evidence_bound=true noexec_change_rejected=true recovery_verified=true no_spawn=true`，关闭原始作用域绑定子切片。Ramag [PR #77](https://github.com/bruceblink/ramag-platform/pull/77) 四门禁通过并 Rebase 合并为 `bca6ca7c5efc477d5724afbb4a0c258e189aee4e`，J1-A 仍开放。

本轮恢复原生固定合成子进程 profile 候选，基于已验收主线独立工作树，不改原暂存区；在固定合成 probe 内拒绝非私有 scope、非单线程、非固定 root/cwd 和可继承额外 FD，应用固定资源限额与降权后独立观察实际状态。保留旧 prlimit/setpriv 对照、错误 inode 拒绝、标准流绑定及直接子进程回收。复验 Sprite fmt、Workspace Check、严格 Clippy 与 diff；实际 CI、特权 marker 尚待验收。详见[合成身份验收](PHASE-1-S4-B-SYNTHETIC-FROZEN-IDENTITY-ACCEPTANCE.md)。不新增真实 Codex 启动或生产执行入口，不关闭完整 S4-B，不越级 J4。

2026-12-14 固定 App Server 准备命令作用域绑定候选：在 main `245526cb1ffdbb04d91e6df9358618085a528b8f` 上恢复既有独立候选。`PreparedAppServerCommand` 持有准备时借用的 SupervisorScope、RootScope 和 FrozenExecutableView，禁止 recheck 参数替换；冻结安装特权探针增加命令存活期间 noexec 变更拒绝、恢复复核与端点释放验证。Sprite fmt、Workspace Check、严格 Clippy 和 diff check 通过，实际特权标记待主线 CI 验收。仅准备与复核，无生产启动、持续隔离或完整回收证明；S4-B 保持开放。详见[固定启动合同验收](PHASE-1-S4-B-APP-SERVER-LAUNCH-PREFLIGHT.md)。

2026-12-13 增量：[PR #70](https://github.com/bruceblink/personal-agent-platform/pull/70) 已验收合并；确切受测 main `63476278ee5fb0bbc5258f33aadd2407288d2bf0` 的 [Rust CI 49096374300](https://github.com/bruceblink/personal-agent-platform/actions/runs/49096374300) 与 [Desktop CI 49096374315](https://github.com/bruceblink/personal-agent-platform/actions/runs/49096374315) 七项作业全部成功；PR Linux Runtime 185 项测试通过。[主线特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49096374300/job/151024211431) 实际出现 `PAP_FIXED_APP_SERVER_COMMAND=PASS fixed_path=true exact_argv=true explicit_env=true fixed_cwd=true prepared_stdio=true no_spawn=true` 及原隔离标记。仅关闭固定命令准备子切片。

本轮候选：将 PreparedStdio 移交与 OwnedDirectChild 绑定实际接入既有特权合成固定入口 probe。新增有界、非消费 stdout 就绪观察，拒绝提前 stderr、HUP/ERR/NVAL；就绪帧在固定子进程 profile 和实际三管道身份核验后才读取。保留合成根、固定 prlimit/setpriv 降权包装、身份/错误 inode、挂载、网络、直接 child 回收及旧验收标记；不改变生产安全策略，不执行发行包程序。Sprite fmt/check/clippy 通过，新增合成回归和主线特权 marker 待 CI。见[合成固定入口身份验收](PHASE-1-S4-B-SYNTHETIC-FROZEN-IDENTITY-ACCEPTANCE.md)。S4-B 仍未关闭。


2026-12-13 增量：[PR #69](https://github.com/bruceblink/personal-agent-platform/pull/69) 已合并，候选五项适用 PR 作业通过、Linux Runtime 184 项测试通过。受测 main `c1f8b8ddaf3c3fd46aa2b522f5caa8f066618114` 的 [Rust CI 49094056214](https://github.com/bruceblink/personal-agent-platform/actions/runs/49094056214) 五作业全部成功，Linux Runtime 184 项通过；[真实特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49094056214/job/151016854832) 实际出现 `PAP_PREPARED_STDIO_HANDOFF=PASS parent_and_child_halves_consumed=true dropped=true` 和既有隔离标记。[Desktop CI 49094056232](https://github.com/bruceblink/personal-agent-platform/actions/runs/49094056232) Linux、macOS 两作业成功；不提前关闭完整 S4-B 或真实 Launcher。

本轮候选：`PreparedAppServerCommand` 组合已验证冻结执行视图、SupervisorScope/RootScope、PreparedStdio 移交和固定 App Server 配置；私有构造器清空继承环境，仅填固定 path/argv/五环境变量/cwd，检查精确元数据，持有父端及 Command 中的子端，准备/再核验/释放，不提供 Command 访问器或 spawn。新增负向配置检查和 main-only 冻结探针。真实启动仍需可信执行前降权、资源限制、持续隔离、实际 post-exec 核验与完整回收，未开放任何真实 Agent 运行。


2026-12-13 增量：PR #68 已合并，确切受测 main `6736fc4cd74bcb1d6c87076d0b36b4fd9239f7ad` 的 [Rust CI 49092323387](https://github.com/bruceblink/personal-agent-platform/actions/runs/49092323387) 与 [Desktop CI 49092323418](https://github.com/bruceblink/personal-agent-platform/actions/runs/49092323418) 七作业全部通过；PR Linux Runtime 183 项回归通过，main 特权作业 [151011427564](https://github.com/bruceblink/personal-agent-platform/actions/runs/49092323387/job/151011427564) 实际出现 `PAP_PREPARED_STDIO=PASS pipes=3 endpoints=6 cloexec=true identities_bound=true dropped=true`，保留原 FD、冻结根、七挂载与合成执行验收。关闭受限管道准备子切片，不关闭真实 Launcher。

本轮端点移交与绑定候选：`PreparedStdio::into_handoff` 经作用域/端点再核验后消耗六端点，返回不透明、单次消费的父端与有序子端标准流。`OwnedDirectChild::take_prepared_transport` 只在可信稳定预检点绑定保留的直接子进程，先后核验固定 profile 和实际管道身份，拒绝混用普通 Child 管道、错误配对和重复尝试；失败保留 child 所有权。增加实际合成子进程与错误配对/回收测试、冻结安装探针的移交与释放检查。Sprite 仅执行 fmt/check/clippy，实际测试及新特权 marker 待适用 CI。不新增生产 spawn、不运行 Codex、不关闭 S4-B；后续仍需固定受信任启动、降权、连续隔离与整树回收。


2026-12-13 增量：PR #67 已合并。受测 main `b0e97b56334c6417f41522826dec4d0109375e32` 的 [Rust CI 49089322331](https://github.com/bruceblink/personal-agent-platform/actions/runs/49089322331) 五作业及 [Desktop CI 49089322444](https://github.com/bruceblink/personal-agent-platform/actions/runs/49089322444) 两作业全部通过；Linux Runtime 181 项测试通过，原自身 FD 回归通过。[特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49089322331/job/151001997007) 实际出现 `PAP_SUPERVISOR_FD_PREFLIGHT=PASS inheritable_non_stdio=0` 和七挂载/冻结入口等既有标记。关闭受限自身 FD 预检子切片，不关闭完整 S4-B。

下一实现子切片：可信监督进程预先构造三条独立匿名标准输入/输出/错误管道，六端点保持 CLOEXEC，保存并复核配对身份、方向和作用域。新增实际合成子进程继承与 EOF 回收回归，以及既有冻结安装探针中的管道预构造/释放检查。该候选不启动 Codex，不构造通用命令执行入口，不把普通合成子进程当作冻结根内真实启动。生产集成到 OwnedDirectChild、可信降权、实际固定入口执行、协议与整树回收仍待后续。详见[FD 边界验收记录](PHASE-1-S4-B-FD-BOUNDARY-ACCEPTANCE.md)。


2026-12-13：主线 e96428d140e697ae31b33a5c202207c1d800e342 的 Linux Rust CI 自身 FD 正向回归失败，先修复隔离测试夹具并复验；生产 FD 门禁、可信 Launcher 前置与完整 S4-B 退出条件不变。详见[自身 FD 回归修复候选](PHASE-1-S4-B-FD-BOUNDARY-ACCEPTANCE.md)。独立发布预检 PR #65 不属于此切片。

2026-12-13 本轮协同分工：所有者要求两个项目由子代理并行开发。PAP 子代理只修改本仓库，Ramag 子代理只修改 Ramag 仓库；主会话核对依赖并审查结果，不同时修改实现者负责的文件。

- `PAP-S4B-LAUNCH-001` 先核验监督进程启动前的文件描述符（FD）。冻结根中的 PID 1 必须在独占、静止期间核对标准输入、输出和错误以外的每个 FD，发现可跨执行继承的句柄或无法核验时立即失败。后续仍要构造三条独立管道并验证实际子进程的继承结果。
- Ramag 本轮收敛 J0 关闭证据与 J1 设计、验收方法。0.11.0 正式发布验收、在途维护收口（含 PR #49 处置）均完成后才启动原型。PAP S4-B 独立推进。
- 两边均在 Windows 工作区编辑和执行常规开发检查，使用 PowerShell 与 stable MSVC；执行 Cargo 前初始化 MSVC/CMake 环境，并核验 `rustup run stable rustc -Vv`。WSL 仅用于 Docker 或 Linux namespace 等特定测试环境，不作为常规开发环境。Windows 检查不能证明 Linux 隔离通过；Linux 专项测试单独记录环境、命令、结果和清理。
- 本轮 Windows 会话按风险执行本地检查；先前仅针对 Sprite 环境的执行地点分工不作为跳过 Windows 验收的理由。保留全部实际功能、安全与回收验收条件。常规开发不监测 GitHub CI；本次协同不自动合并、不创建 Tag 或 Release。

2026-12-13 本轮 Windows 使用 Ramag 的 `F:\project\ramag-platform\scripts\windows\enable-msvc-toolchain.ps1` 初始化 MSVC/CMake，在同一 PowerShell 中确认 `rustup run stable rustc -Vv` 为 stable 1.100.1、`x86_64-pc-windows-msvc`，并将 `CARGO_TARGET_DIR` 固定到 PAP 仓库的 `target`。`cargo +stable fmt --all -- --check`、`cargo +stable check --workspace --all-targets --locked`、`cargo +stable clippy --workspace --all-targets --locked -- -D warnings`、`cargo +stable build --locked -p pap-runtime --example verify_frozen_installation` 和 `cargo +stable test --locked -p pap-runtime --lib -- --test-threads=1` 均通过，库测试 60 项通过。

Ubuntu-24.04 WSL2 使用 stable 1.100.1、`x86_64-unknown-linux-gnu` 和内核 6.6.114.1。原临时 Cargo target `/tmp/pap-j1-acceptance-20261213-02` 已删除；本次复用前确认 `/tmp/pap-j1-acceptance.SpEYl9eO` 不存在，专项测试后已删除。`cargo +stable test --offline --locked -p pap-runtime --lib -- harness::fd_boundary:: harness::owned_child:: harness::app_server_launch:: --test-threads=1` 的 21 项通过，`cargo +stable clippy --offline --locked -p pap-runtime --example verify_frozen_installation --tests -- -D warnings` 通过。专项用例通过 Linux `/proc/<pid>/fdinfo/<fd>` 核对 `CLOEXEC` 正反例，并核验三条实际子进程管道、直接子进程退出和回收。新增隔离测试进程自身 FD 表正反例：带 `CLOEXEC` 的额外 `/dev/null` FD 允许，清除该标志后拒绝；用例恢复标志后退出，不改变父测试进程环境。该用例核验普通测试进程中的枚举函数，不是 PID 1 监督进程实测。

`verify_frozen_installation` 在 `pivot_root`、卸载旧根并进入 `/work` 后调用 `verify_supervisor_inheritance`。调用前已核验七个挂载点及 `/usr` 不存在。对应一次性入口 `scripts/frozen_installation_probe.sh` 在私有 PID namespace 中以 PID 1 运行此探针。Ubuntu 本地 `sudo -n` 要求密码，因此本轮未执行该特权入口，也没有产生七挂载场景下的实际 FD 预检结果。上述 FD 单测核对普通测试进程自身 FD 表和合成子进程，不能替代 PID 1、七挂载环境下的特权入口验收。未下载或启动 Codex 发行包中的程序。该主线探针仍须在受审查的一次性环境实际通过。

回滚仅移除本轮检查、测试、探针调用和相应记录。后续仍须在保留七个挂载点、原始包只读且禁止执行、Rust 禁止 `unsafe` 的条件下验证固定入口的降权与资源限制。真实启动还须验证既定五项环境、参数、工作目录、运行身份、`initialize` 及 `initialized`、输入结束后的正常退出和失败回收。

本轮代码与合成用例通过本地检查。冻结安装探针的特权一体运行仍未验证。完整 S4-B 仍等待真实启动、持续隔离、协议驱动与整棵进程树回收验收。

下一可见交付：D3 已关闭；D4 等待 S5 对应 Manager API/SSE。服务端 S4-B 安全暂存、挂载身份检查、真实只读 tmpfs 与最小权限准备/冻结子切片已验收关闭；独占直接子进程所有权及 stdio 绑定子切片已验收；真实 namespace 身份与监督器子进程归属子切片已验收；固定降权与 per-process 资源限额观察子切片已验收；继承 stdio FD 边界核验子切片已验收；实际文件系统 root/cwd 身份与合成 pivot_root 验收子切片已关闭；固定合成根挂载白名单核验子切片已关闭；固定冻结包安装位置与挂载身份绑定子切片已关闭；固定 Loopback 网络拓扑与单播策略路由核验子切片已关闭；固定执行入口 ELF 格式核验已关闭；固定合成程序最小执行验证已关闭；固定合成可执行安装冻结与运行时身份核验、固定发行包执行前入口身份绑定、固定三入口只读执行视图已验收；main-only 无账户固定 App Server 启动 smoke 已由 Rust CI #158 按受限范围验收；后续 main `b729b4d` 的 Rust CI #159 验收退出后网络拓扑时点复核；main `22688f2` 增加 feature-only 错误 gate 拒绝和 helper 回收验收，随后 main `6c6caf2` 修正有界探针总预算后 Rust CI #161 五项通过。特权 marker 确认 `wrong_gate_rejected=true`、双流 EOF、`helper_wait_reaped=true`、`codex_exec=false`，正常无账户启动仍 exit 0。这不等同于产品级 Launcher、持续隔离或完整 S4-B。下一步进入生产 supervisor 前，所有者须先冻结四组合同：可信安装/Launcher 身份及 UID/GID、namespace、FD 构造边界；App Server 事件、interrupt、turn 终态、直接 child exit、EOF、deadline 与取消竞争状态机及 OutcomeUnknown 规则；单调时限、输出/帧和 aggregate CPU、memory、PID、FD 数值及强制机制；唯一 reaper 的后代终止/wait 与 PID namespace 空集成功条件。合同冻结前不实现生产 Launcher；冻结后仍须保留 S4-C/D 与 S5–S7 原依赖和实际隔离回收门禁。

供所有者审阅的 [S4-B production supervisor 合同提案](PHASE-1-S4-B-SUPERVISOR-OWNER-REVIEW.md) 汇总建议原则与仍需 owner 决定的身份、生命周期、数值预算和回收合同；该提案未冻结，也未授权生产实现。Linux 固定 probe 的退出后 PID namespace census 已由特权 CI marker 验收通过（`only_pid1=true census_at_exit=true`），但它只是单一时点观察，不证明 `ResourcesReclaimed`。

- DEVELOPMENT_PLAN.md：唯一实施队列及阶段退出条件。
- AGENTS.md：执行规则及当前门禁摘要。
- DESIGN.md：说明产品与架构。ADR 0005 固定数据库驱动，ADR 0006 固定 Workspace 边界，ADR 0007 记录桌面双轨。ADR 0009 的联合路线已撤回，ADR 0010 记录 Rune 桌面方向。设计文档不另建实施队列。
- RELEASE.md、DEPLOYMENT.md 与 CHANGELOG.md：发布门禁、部署方法与发行记录，不替代本计划或真实验收。
- DOMAIN-CONTRACTS.md、THREAT-MODEL.md：合同、威胁及验收边界。
- ADR 与阶段验收文档：实际决策、历史证据及增量记录，不改写原测试提交或数据。
- [Issue #1](https://github.com/bruceblink/personal-agent-platform/issues/1)：长期交接入口，保留历史评论；以现行计划与实际 main 为准，交接不代表 dot 已接收。

关闭切片时同步本文件的状态和下一指针、相关合同、ADR、AGENTS 及验收记录。保持 PAP 独立和 GPL-3.0-only。仓库实际可见性为 Public（2026-12-13 核对）；本次不改变所有者的仓库设置或可见性。不授权真实账户、办公系统、生产部署或其他项目操作。

2026-12-24 PAP feature-only S4-B 切片：固定 App Server smoke 在 direct child wait/reap、EOF 双流 drain 和退出后网络复核之后，使用原 `SupervisorScope`/`/proc` identity 做一次 PID namespace census，仅观察 PID 1 才继续；额外 PID、缺少 PID 1、读取/解析错误均 fail-closed。Sprite pap-phase0 / Rust 1.100.1 的 feature library tests 196 项、冻结安装 example tests 2 项、fmt、workspace check、默认与 feature Clippy、Linux musl 静态 build、无 `INTERP` 与 `git diff --check` 均通过。主线 Rust CI #162 [run 51563868012](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012) 中 Ubuntu、Windows、协议、特权 job 均成功；特权 job [159365474434](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159365474434) 的成功日志实际记录 `PAP_TRUSTED_APP_SERVER_POST_EXIT_PID_CENSUS=PASS only_pid1=true census_at_exit=true`，并保留 gate-rejection、正常 `PAP_TRUSTED_APP_SERVER_START=PASS ... direct_child_reaped=true network_topology_after_exit=true exit=0` marker。Rust macOS job [159365474665](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159365474665) 截至 2026-12-24 10:29 UTC 仍 queued，故不把 Rust CI 整体记作全绿。Desktop CI #84 [run 51563868110](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868110) Linux/macOS 两 job 均成功。该 feature-only marker 是退出时点的 procfs 列表观察，不终止或回收后代，不证明持续隔离或 `ResourcesReclaimed`；feature 默认关闭，不启用生产 Launcher，不扩大执行权限、白名单或 CI 配置。

2026-12-24 10:39 UTC PAP Rust macOS 重跑状态：首次 job `159365474665` 后续以 `cancelled` 结束；只重跑该 macOS job 后，新 job `159374208967` 仍为 `queued`。其他 Rust CI job 及特权 marker、Desktop CI #84 Linux/macOS 均保持成功；在 macOS job 实际完成前，不记 Rust CI 全绿。

2026-12-24 10:51 UTC 更新：job `159374208967` 后续也以 `cancelled` 结束，GitHub 返回的 job steps 为空且无 job log，未开始执行。再次只重跑 macOS 后，新 job `159383123691` 仍排队；该情况按 runner 未启动记录，不记作代码测试失败或通过。Rust 其余 jobs、特权 marker 与 Desktop CI #84 两平台仍成功。

2026-12-24 11:11 UTC 更新：仅重跑的 macOS job [159383123691](https://github.com/bruceblink/personal-agent-platform/actions/runs/51563868012/job/159383123691) 已成功；Rust CI #162 五个 jobs 全部 success。该 macOS job 的 Clippy 与 Test steps 均成功，之前的 cancelled/queued attempts 均未执行步骤。Desktop CI #84 Linux/macOS 与特权 census marker 保持成功。Rust CI #162 现可记为全绿。

2026-12-24 所有者选择 Option A（Linux 固定本地受控试验），仅冻结试验默认值，不冻结生产 supervisor 合同或授权生产 Launcher/PAP Worker。试验目标为启动/initialize 30 秒、单次调用上限 120 秒、取消宽限 2 秒后 force-stop、再以 2 秒确认直接子进程回收；未确认时保留 `OutcomeUnknown`。协议帧上限 1 MiB、stdout 8 MiB、stderr 1 MiB、最多缓存 8 帧；cgroup v2 `cpu.max=200000 100000`、`memory.max=1 GiB`、`pids.max=32`；每进程 `RLIMIT_NOFILE=128`。cgroup v2、pidfd、`clone3`、可执行 sealed memfd 或所需隔离能力缺失时 fail closed。每次调用由唯一 custodian 独占实际 wait/reaper；guardian 只观察/fence，任一失联或回收证据缺失均为 `OutcomeUnknown`、拒绝新调用，不自动接管或恢复授权。固定摘要只为可复现试验输入；Worker 在线注册/发现与发布物身份/更新信任分属不同合同。详见 [S4-B supervisor owner-review 提案](PHASE-1-S4-B-SUPERVISOR-OWNER-REVIEW.md)。

代码候选现已实现 feature-only 传输部分：主线无账户 App Server probe 显式选择累计 stdout/decoder stream 上限 8 MiB、每帧 1 MiB 和最多 8 个待发帧；传输在进入 decoder 前核对累计 stdout，超限即 fail closed。启动 gate 后到 launch identity checks 及 `initialize/initialized` 共用 30 秒绝对 deadline；120 秒 session 上限没有扩大。新增精确 8 MiB 接受与 8 MiB+1 拒绝回归，但未在本地运行测试，CI 验收待执行；Rust 1.100.1 的 fmt、workspace check、默认和 feature Clippy 已通过，这些不计为测试通过。

其他 Option A 目标尚未实现：当前 transport/decoder 默认仍为 4 MiB stdout/stream，decoder 可配置 ceiling 为 8 MiB；App Server probe 的 stderr 先前配置为 64 KiB（本轮候选显式对齐 1 MiB），默认请求队列64帧（probe显式8帧）。`request_stop` 当前立即发送 SIGKILL，无2秒 graceful-cancel 阶段；直接子进程 reap budget 仍为5秒。合成 profile 的 per-process `RLIMIT_NOFILE` 仍为256；cgroup v2 `cpu.max=200000 100000`、`memory.max=1 GiB`、`pids.max=32` 尚未强制。生产安装身份、生命周期状态机、aggregate 资源执行方式、完整后代树回收和 observer/reaper 合同仍未冻结；不得以本地 Clippy 或本试验选择关闭 S4-B。


2026-12-25 Option A 传输增量候选：固定 feature-only App Server probe 显式采用既有 1 MiB stderr 累计上限；不改变默认 transport 上限、启动/会话 deadline、4 KiB 诊断前缀或许可范围。新增实际 Linux 非阻塞管道回归，精确 1 MiB 与 EOF 成功、超出 1 字节时拒绝并抑制同批 stdout 帧，诊断前缀保持有界。Dot Linux / Rust 1.100.1：feature library 200/200、传输专项 17/17、feature all-targets 严格 Clippy、格式和 diff 检查通过。尚未运行托管原生/特权 probe，不关闭 S4-B；取消宽限、整树回收和 aggregate 强制预算仍待实现。


2026-12-25 Option A 前一传输候选验收：main `669683b0bf2fb62d346121c6a60f4df4142f0517` 的 [Rust CI 51787586684](https://github.com/bruceblink/personal-agent-platform/actions/runs/51787586684) 五项和 [Desktop CI 51787586604](https://github.com/bruceblink/personal-agent-platform/actions/runs/51787586604) 两项均通过。特权 job [160101210665](https://github.com/bruceblink/personal-agent-platform/actions/runs/51787586684/job/160101210665) 实际记录错误启动门控拒绝、无账户 App Server 初始化/退出与直接 child 回收、退出后 PID census。该证据仍不证明 aggregate 限额或整树回收。

本轮 Option A 候选：只将固定 feature-only App Server helper（包括错误 gate）的 `RLIMIT_NOFILE` 软、硬上限明确设为已批准试验值 128。封闭的内部 profile 在可信 helper 自身应用和实际 direct child owner 上绑定，不接受用户可选限额；不允许提高继承软/硬上限，保留普通合成 profile 256、其它四项 per-process 限额、原隔离/身份/stdio/挂载及协议门禁。新增精确 128/256 profile 交叉拒绝和独立 Linux `prlimit` 真实进程回读；main-only 特权候选增加 pre-exec 与 post-initialize exact profile 证据 marker。Dot Linux / Rust 1.100.1 本地 feature library 202/202（profile 专项 9/9，含独立真实 128/256 内核观察）、默认 runtime 196/196、默认与 feature all-targets 严格 Clippy 通过；Mac ARM64 workspace 146/146（含 doc tests）、严格 Clippy、fmt 与 diff check 通过。未获得该候选的 Linux CI 和主线特权证据前不得记为验收通过。本轮不改变 `request_stop`、2 秒取消宽限/回收上限、cgroup aggregate、生产 Launcher 或 Worker 信任合同；S4-B 保持开放。外部产品集成不在当前实施范围。
