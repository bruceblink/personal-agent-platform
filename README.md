# personal-agent-platform

**Personal Agent Platform（PAP）— 个人智能代理平台**

构建一个可自托管、长期运行、能够感知个人数字环境并在授权范围内跨设备完成真实工作的 Agent 平台。SuperBot 提供运行时参考，岛仔提供个人能力参考，Computer Use 扩展受控办公自动化能力。产品不限定灵动岛或任何固定 GUI 形态。

## 当前状态

2026-12-08：Phase 0 历史技术验收及正式命名完成；所有者采用唯一长期 main 分支，保留可信维护者假设及实际隔离要求。Phase 1-S1、Phase 1-S2 已合并验收。下一功能切片为 Phase 1-S3 Capability Gateway 与 Tasks/System，先恢复当前主线 CI；完整 MVP 尚未验收。以 [主线开发计划 v0.5](docs/DEVELOPMENT_PLAN.md)、[S1 验收记录](docs/PHASE-1-S1-OPENING-ACCEPTANCE.md) 和 [S2 合同与验收](docs/PHASE-1-S2-CLI-ACCEPTANCE.md) 为准。

- Rust 为主要语言，GPUI Kit 为原生桌面客户端的优先技术选型。
- Workspace 按 `apps/`（可执行应用）与 `crates/`（可复用库）组织。`apps/cli` 的 `pap-cli` 包提供既有 `pap-storage` 命令；库仍为 `pap-domain`（实体、历史重放、证据与进程内授权）、`pap-runtime`（合成执行与持久存储接口）和 `pap-storage`（SQLite、队列、预算预留、事件与事务 Outbox）。
- Mock 通过相对逻辑时间模拟完成、超时和取消；不依赖线程休眠，不代表真实执行或进程取消。
- Rust 固定为 `1.100.1`；rusqlite 固定为 `0.43.0`，使用 bundled SQLite。历史本地 Linux 通过 65 项单元测试、21 项集成测试和 2 项编译约束文档测试。后续 CLI 迁移增加两项进程级回归，2026-12-06 计划修订前的主线 CI 47629727108 成功；各次实际提交和结果见阶段验收记录。
- 排队任务重启后可以恢复。已领取但缺失结果的任务，由可信 host 在停止旧执行器后显式恢复为 `OutcomeUnknown`，保留 Agent、并发与成本占用，直到明确核验结果和资源回收。不会自动重放未知执行。
- Codex `0.167.0` 在隔离 Linux 中通过 10 组真实协议检查，使用本地合成模型。取消验收依赖 interrupt、关闭独占 App Server 和后代回收的完整流程。仅收到 interrupted 事件不能确认资源已释放。
- 单用户、本地优先、模块化单体，逐步扩展至远程 Worker。
- 首期仅允许明确授权的有界只读能力；安全隔离从第一阶段开始。
- 独立于 Ramag Platform、Diskloom 和 ForgeLab。
- 项目许可证：GNU General Public License v3.0 only（`GPL-3.0-only`）。
- 正式项目名称已确认；商标清查、商业化及分发策略待确定。

## 仓库结构

```text
personal-agent-platform/
├── apps/
│   └── cli/              # pap-cli 包；pap-storage 可执行文件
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

组织方式参考 [Kortix CompanyOS](https://github.com/kortix-ai/CompanyOS/tree/a0b75dd4ce01835d6b4865aea078ae5e266dd6d9)；不引入其实现或技术栈。Manager、Worker、Desktop、跨应用测试和部署设施按实际阶段增加，不预建空模块。详见 [ADR 0006](docs/adr/0006-workspace-application-boundaries.md)。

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
- [领域与授权合同](docs/DOMAIN-CONTRACTS.md)
- [威胁模型](docs/THREAT-MODEL.md)
- [固定上游来源与许可边界](docs/UPSTREAM-REFERENCES.md)
- [Codex 隔离协议探针](docs/CODEX-PROTOCOL-PROBE.md)

## 参考项目

[SuperBot](https://github.com/davidondrej/superbot) · [岛仔](https://github.com/Renly1994/xiaotang-daozai) · [Arcane](https://github.com/getarcaneapp/arcane) · [Svix](https://github.com/svix/svix-webhooks) · [Unkernel](https://github.com/pithings/unkernel) · [GPUI Kit](https://github.com/longbridge/gpui-kit)

当前仓库不包含主机凭据或生产服务。持久化路径仍只运行合成 Mock；生产 Harness、真实 Provider、定时任务、REST/SSE、Worker 和 GUI 尚未完成。原始 MockHarness 是测试模拟器；持久执行入口为 `durable::execute_next` / `execute_claim`，需要当前 Policy 授权。适用前提与实际运行结果见验收记录。

## 开发检查

```text
cargo fetch --locked
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

首次检查前需要获取锁定依赖；获取后可执行离线检查。CI 覆盖 Linux、macOS 和 Windows。现行特权 Codex 协议作业限制为 main push/dispatch；PR 检查脚本语法，协议 skipped 不计为通过。该触发约束不证明任意不可信 PR 的隔离；当前采用获授权可信维护者流程，不以分支保护为前置条件，实际隔离与证据核验要求保留。

## 合成恢复示例

为示例指定一个尚不存在的数据库路径，保留已有数据：

```text
cargo run -p pap-storage --example recovery --locked --offline -- /tmp/pap-demo.sqlite3
```

示例持久提交两个任务，领取第一个后重新打开数据库，将不确定执行转为 `OutcomeUnknown`。它验证同 Agent 的后续任务仍被阻塞，再以明确标注的合成证据结束第一个任务，执行第二个并逐条确认 Outbox。进程直接退出、不运行析构的情况另由集成测试验证。

## 许可证

本项目自有代码和文档采用 [GNU General Public License version 3](LICENSE)（SPDX：`GPL-3.0-only`）。第三方材料保留其原有版权声明和许可证。仓库仍为私有；许可证选择不代表立即公开仓库。
