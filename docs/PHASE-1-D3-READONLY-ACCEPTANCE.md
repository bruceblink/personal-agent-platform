# Phase 1-D3 — 历史快照只读客户端

日期：2026-12-10。状态：D3 已完成正式验收并关闭。基线 main `f807d96a04eddd54265d810ff58911ff6b90037f`。D2 已完成 PR #27 主线复验（Rust CI 48505943754、Desktop CI 48505943680），S4-B package 子切片 PR #28 已完成主线 CI 48510461591。逐 Git blob 核对最新 main 51 个工程源和构建文件。

## 合同与边界

- 独立 HistoricalBackend 直接复用 ReadOnlySqliteStore::open_snapshot；仅接收显式可信 host 提供的稳定独立 rollback-mode 快照，64 MiB 输入上限，无 SQLite URI、内存伪路径、自动快照或活动 WAL 回退。任务与事件使用同一读入内存的只读数据库镜像；继承 S1/S2 稳定路径及文件前提，不声称可安全接收任意攻击者控制的目录或活动数据库。
- 仅查询指定 TaskId 的任务、关联 Agent 身份、状态/revision、Run 与 Action 标识及状态。事件为全局历史日志，不冒充任务专属事件或完整 Agent/Task 目录。不展示原始 request/input/output、授权或真实资源指标。事件 ID/subject/revision/from/to，单页 1–128 项，加一条 lookahead（不超过原 200 上限），next_cursor 仅在有下一条时存在。每次分页重新读取同一显式路径，host 必须维持快照稳定。无可靠源生成时间；loaded_at 仅本地读取时间，始终标记 Historical not live/可能陈旧/Manager not connected。
- HistorySession 初始 Unconfigured/Idle，不隐式读取；显式 refresh/next/task/reset 产生单票据，Loading 时拒绝再分配，清除旧结果；代次及查询绑定、拒绝重复/迟到结果，校验页面契约，失败不保留旧成功。Reset 保留已授权路径并清空选择、游标归零，恢复缺失任务。
- GPUI 窗口使用真实 background_spawn 执行阻塞读取，持有单个任务直至完成；错误与 panic 映射失败，禁止自动切换为 demo。切换来源仅显式操作；不会提前释放在途历史 worker 的槽位，也不会把历史结果渲染为 demo 数据。后台读取不是独立 I/O watchdog，不承诺任意文件系统响应时间。
- 默认启动为 Synthetic Demo；`--history` 为未配置历史模式；`--snapshot <path> [--task <id>] [--limit <1..128>]` 为配置历史模式，点击 Read / refresh 才读取。参数预检先于 GUI/文件 I/O。历史模式可显式切换 demo，demo Settings 可返回历史；路径变更需重新启动，不实现任意文件浏览器、自动发现、自动快照、写操作或 Manager。
- 六页保留；历史 Overview/Tasks/Events 展示数据，Agents/System/Settings 明确未支持完整目录、指标或真实能力。原 D2 合成交互与测试保留，固定通用窗口标题与动态来源标签。
- 桌面独立 Workspace 新增 pap-storage 路径依赖，测试/fixture 示例复用 pap-runtime 与固定 rusqlite 0.43.0（bundled、serialize）；新增 7 个锁定记录，仅修改 pap-desktop 的原依赖清单，其他原 GPUI 依赖记录不变。Desktop CI 触发覆盖共享 domain/runtime/storage 路径，保留 README/AGENTS 排除，Linux 新增 fixture 构建及原生历史交互。根 Workspace/锁/CI/SQLite Schema/Policy 不变。

## 运行与验证

```sh
cargo run --manifest-path apps/desktop/Cargo.toml --locked
cargo run --manifest-path apps/desktop/Cargo.toml --locked -- --history
cargo run --manifest-path apps/desktop/Cargo.toml --locked -- --snapshot /path/to/stable-snapshot.sqlite3 --task task-id --limit 20
```

请由可信且已授权的 host 另行生成稳定独立快照。应用不执行快照创建，不读取活动 WAL。

Rust 1.100.1，Sprite pap-phase0，工作目录 /workspace/personal-agent-platform-d3-adapter。实际完成根 Workspace fmt/check/Clippy/test 167/167，独立桌面 fmt/check/Clippy/test 27/27（历史 10 项、启动参数 2 项新增），零失败零忽略。真实 SQLite 临时目录 fixture 验证文件字节及目录条目不变、任务和事件、分页拼接及空页、历史数据不因权威库取消而改变、缺失文件/任务、损坏、超 64 MiB、WAL/sidecar、Unix symlink、无配置、单票据、无效页面、重复/迟到结果、Reset 恢复。初次 Clippy collapsible_if 与 GPUI Disableable 导入问题已修正；最终 fmt/check/Clippy 通过。

```sh
cargo build --manifest-path apps/desktop/Cargo.toml --locked --offline
cargo build --manifest-path apps/desktop/Cargo.toml --example history_fixture --locked --offline
bash apps/desktop/scripts/smoke.sh
bash apps/desktop/scripts/history-smoke.sh
```

实际 private Xvfb 1100 × 760 原生窗口：D1_NATIVE_WINDOW_NAVIGATION=PASS、D2_NATIVE_INTERACTION=PASS、D3_NATIVE_HISTORY_INTERACTION=PASS、D3_FIXTURE_BYTES_UNCHANGED=PASS。历史烟测验证显式加载、下一页、选中任务、Reset、双向来源切换、缺失路径与重试、缺失 task 后恢复、空页 disabled next、损坏文件、原 WAL 候选文件（该项旧烟测仅比较像素，后续补强见下文）、未配置模式及启动参数拒绝。fixture 仅开发示例创建新临时目录，源文件 SHA-256 列表前后完全相同。最初 D3 烟测因 Settings 按钮点击坐标不正确失败；保留 .pap-d3-history-first，修正实际坐标后通过 .pap-d3-history-second，新增损坏及原 WAL 候选场景的旧烟测也通过 .pap-d3-final-history。测试使用有限重试与稳定像素比较，不是全 DPI 或可访问性证明；快速 SQLite 读取的中间 Loading 渲染没有强制人工延迟，单 worker/Loading 状态由专项测试验证。

日志 /tmp/pap-d3-final-all.log、/tmp/pap-d3-root-final.log、/tmp/pap-d3-final-demo.log、/tmp/pap-d3-final-history.log。实际合成 fixture 窗口截图：

![历史任务详情实际窗口](screenshots/desktop-d3-task.png)

![历史事件分页实际窗口](screenshots/desktop-d3-events.png)

![缺失快照错误实际窗口](screenshots/desktop-d3-error.png)

截图 SHA-256：任务详情 `a2de84b3f6df5cfa512a4e1c40cd97d596e93d74ff64e186b89d0b6e7c3c59b0`；事件 `763a438d5edc4979456b8a05f25d85f0f90365ac2748e57f5c034830d60baef9`；错误 `f97d65ef37658cfa59b294b1754792dba6f4354bf8643df01e044eb4e3d0d854`。

## 退出条件与回滚

待精确 PR 普通审查、Rust/Desktop CI、合并/main 复验。macOS 原生窗口和 Windows 桌面尚未实际运行，不以构建替代窗口证据。D4 必须等待 S5 对应 Manager API/SSE 验收；完整 S4-B 仍需可信 launcher、完整安全解压和不可变包安装、实际隔离、独占进程及协议 driver，不回退宿主执行。回滚仅撤销 D3 历史视图、只读适配器、桌面依赖与 CI/测试证据，不变更权威库或服务端合同。


## 2026-12-10 审查修复：WAL 格式与辅助文件独立拒绝证明

原 [PR #29 Rust CI 48513371727](https://github.com/bruceblink/personal-agent-platform/actions/runs/48513371727) 成功；[Desktop CI 48513371845](https://github.com/bruceblink/personal-agent-platform/actions/runs/48513371845) Linux 作业成功、macOS 作业取消，整体失败。保留历史结果，不将取消计为通过。[P2 审查](https://github.com/bruceblink/personal-agent-platform/pull/29#discussion_r4870875940) 指出最后连接关闭可能移除 WAL/SHM，旧窗口像素差异不能证明实际拒绝。本地旧 fixture 的 live.sqlite3 实测头部 2,2，不能据此推断所有 CI 环境；旧窗口拒绝证据不再作为唯一验收依据。

修复后测试生成器先创建独立 rollback 正向快照（头部 1,1），另建单连接 SQLite WAL producer，关闭自动 checkpoint，提交真实修改并保持连接打开。核验其 WAL 字节数大于 32，再分别生成仅含 WAL 格式头部 2,2 的拒绝样本（确认无三个 sidecar）与 rollback 头部 1,1 但带真实非空 WAL 辅助文件的拒绝样本。两者是刻意不受支持的测试输入，不是生产快照生成方法。生成器与烟测各自检查格式及非空 WAL；生成器调用实际 HistoricalBackend 确认两者均为 SnapshotUnsupported。专项单元回归也显式复制 SQLite 生成的 WAL 格式主文件、核验 header/sidecar 隔离，保留原三种辅助文件拒绝测试。

GPUI 接受后台结果后仅输出固定 outcome code，不记录路径、Task ID、SQL 错误或快照内容。窗口烟测在稳定像素比较之外，强制核对每次 READY 或具体 FAILED 结果及次数；两类 WAL 样本必须各自实际 FAILED:SnapshotUnsupported，并显示一致的历史错误主体；未配置与 disabled next 不得产生额外完成事件。错误、恢复、分页和源切换原断言全部保留。fixture 完整文件摘要前后必须一致。

Sprite pap-phase0 独立目录 /workspace/personal-agent-platform-d3-wal-repair，Rust 1.100.1。实际 WAL header=2,2、sidecar_header=1,1、真实 WAL 长度 4152 字节；D3_WAL_FIXTURE_PREFLIGHT=PASS、D3_WAL_HEADER_REJECTED=PASS、D3_WAL_SIDECAR_REJECTED=PASS、D3_NATIVE_HISTORY_INTERACTION=PASS、D3_FIXTURE_BYTES_UNCHANGED=PASS；D1/D2 原生窗口回归通过。独立桌面 fmt/check/Clippy/test 27/27，零失败零忽略；根 Workspace/根锁/权限/SQLite Schema 不改变。日志 /tmp/pap-d3-wal-repair-test.log、/tmp/pap-d3-wal-repair-history.log、/tmp/pap-d3-wal-repair-demo.log；最终 .pap-wal-history-evidence 与 .pap-wal-demo-evidence。需修复 head 两套 CI 全部成功、最终审查、精确合并及主线复验后关闭 D3；不关闭完整 S4-B。

## 2026-12-10 X Server 生命周期修复

WAL 审查修复 head `e378091027f9576e94df43c0abbc96e30fdb499a` 的 [Rust CI 48556883930](https://github.com/bruceblink/personal-agent-platform/actions/runs/48556883930) 全部适用作业成功；[Desktop CI 48556883932 Linux job 149188444018](https://github.com/bruceblink/personal-agent-platform/actions/runs/48556883932/job/149188444018) 的 27 项测试、D1/D2 窗口与真实 WAL fixture 预检成功，但 D3 多次启动窗口期间 GPUI 报 `failed to connect to X server ":99": Unknown connection error` 并退出。macOS 作业尚在排队。旧 Linux 作业失败，不计作 D3 窗口通过；未确定底层 X Server 故障的唯一原因。最后客户端退出后的 X Server reset 是有依据的可能原因。

D3 历史窗口脚本使用独立 Xvfb 增加 -noreset，禁止最后连接断开时服务器 reset；保持 -nolisten tcp，不使用宿主显示。每次启动前（以及最后一次退出后）使用有界 xdpyinfo readiness 检查并记录 scenario，保存 Xvfb error log。每个场景只启动一次应用；应用退出、窗口缺失、X Server 不可用、原像素/结果码/文件摘要断言失败仍立即失败，不重试应用或跳过场景。

由于 D3 须生成修复 head 并重新验收，独立无路径交叠的 PR #30 已先合并为 `8f78a9564e237ff5ddc459cb5aa1be6c8f399fd7`。其 [Rust PR CI 48558098614](https://github.com/bruceblink/personal-agent-platform/actions/runs/48558098614) Linux 172、macOS/Windows 各 144 项成功、普通源码复审已登记；合并树与受测候选一致。该提交独立主线 CI 记录尚未出现，不提前关闭子切片。此次 D3 修复同步其完整 Runtime 变更，根/桌面锁不变。

Sprite `/workspace/personal-agent-platform-d3-xserver-repair`：56 个旧修复 head 工程 blob 已核对，组合候选实际 fmt/check/Clippy/test root 172/172、desktop 27/27，D1/D2 原生回归通过。修复后独立 D3 原生窗口烟测连续两次成功，8 个真实应用启动及最终断开后共 9 次 X Server readiness 成功，D3_X11_REPEATED_LAUNCH=PASS，WAL header/sidecar 两独立拒绝、D3 交互及完整 fixture 字节不变全部通过。证据 .pap-xserver-history-first、.pap-xserver-history-second、.pap-xserver-demo；日志 /tmp/pap-d3-xserver-repair-first.log、/tmp/pap-d3-xserver-repair-second.log、/tmp/pap-d3-xserver-demo.log、/tmp/pap-d3-xserver-root.log。尚需最终 head 的完整 Rust/Desktop CI 及主线复验。

## 2026-12-11 最终合并及组合主线验收

D3 [PR #29](https://github.com/bruceblink/personal-agent-platform/pull/29) 与 S4-B 归档密封 [PR #30](https://github.com/bruceblink/personal-agent-platform/pull/30) 已合并，组合主线 `6ff799a793f4e552d0889cef95aa729ea7ba32c6` 的 [Rust CI 48677094588](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094588) Linux 172、macOS/Windows 各144、固定隔离协议10项，[Desktop CI 48677094498](https://github.com/bruceblink/personal-agent-platform/actions/runs/48677094498) Linux/macOS 各27及 Linux 原生 D1/D2/D3、WAL/X11/文件字节不变验证均成功。 精确 D3 head `64c618b5019baadce5da41d0e4b4775997e23bf6`，PR Rust CI 48560331111 与 Desktop CI 48560331121 成功，macOS 重跑 job 149552975655、Linux job 149552979932 各27项零失败零忽略。普通源码复审 6281050678 为获授权研发会话，非独立第三方审核；自动 Codex 复审因仓库认证失败未通过，原 P2 实质修复、线程已解决，未将自动失败计成功。合并树 `b3e34757130f757d3ca05a74decdb694db46c8a5` 与最终受测候选相同，D3 临时分支已清理。保留原 CI 失败和取消记录；macOS/Windows 原生窗口未验证。D3 正式关闭，D4 依赖 S5。
