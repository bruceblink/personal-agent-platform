# Phase 1-S2 — CLI 合同与完整回归

日期：2026-12-07。状态：已完成并关闭。PR #16 已合并为 `689f2168a5908765c6cfa0c27feb5a051d3bcf01`。PR CI 47723173481、合并后主线 CI 47732553535 成功；最终普通代码审查无重大问题。

实施基线：main `77232626fa9d386798dade2e904ae24120856ca7`；合并结果：main `689f2168a5908765c6cfa0c27feb5a051d3bcf01`。PR #14 已完成 S1，PR #15 已关闭该阶段，PR #16 完成 S2 实现。PR CI [47723173481](https://github.com/bruceblink/personal-agent-platform/actions/runs/47723173481) 与合并后主线 CI [47732553535](https://github.com/bruceblink/personal-agent-platform/actions/runs/47732553535) 成功。用户要求在当前会话继续，不另建长期写入者。

## 1. 命令合同

```text
pap-storage events <snapshot-path> [cursor [limit]]
pap-storage get <snapshot-path> <task-id>
pap-storage ack <db-path> <event-id>
pap-storage cancel <db-path> <task-id> <expected-revision>
pap-storage submit <db-path> <agent-id> <task-id> <session-id> <run-id> <action-id> <grant-id> <capability> <capability-version> <resource> <input> <work-ms> <output> <estimated-cost-microunits>
pap-storage --help
```

先完成整个命令的数量、类型及静态语义校验，再访问文件系统或 SQLite。数值为无符号 ASCII 十进制，cursor 默认 0、范围 0..=i64::MAX，limit 默认 100、范围 1..=200；ACK ID 为 1..=i64::MAX；revision 为 0..=64（migration 1 持久上限）；capability-version 为 1..=u32::MAX；work/cost 为 0..=i64::MAX。领域 ID 由现有构造器验证；资源必须为 synthetic: 前缀，输入与输出须通过现有 canonical_arguments 字节预算。允许 OS 原生路径；文本参数要求 UTF-8；空路径、:memory:、file: URI、非普通文件和符号链接拒绝。路径属于可信 host 管理的稳定路径，不宣称检查可防御恶意并发替换。

## 2. 读写与授权边界

- events/get：只调用 S1 的只读快照入口。最大 64 MiB 输入镜像，不是进程总内存保证。仅接收可信 host 已生成并保持稳定的独立 rollback-mode 快照，拒绝直接 WAL 格式及任何 journal/WAL/SHM sidecar，不打开源路径 SQLite 连接。快照结果是历史状态，不宣称实时读取。生成快照属于另行授权的 host 操作（例如 VACUUM INTO 新文件）；禁止复制活动 WAL 主文件、以 immutable/nolock 绕过锁或隐式生成快照。
- ack/cancel/submit：只调用 open_existing，对已存在权威数据库显式变更，不初始化。调用者必须选择权威库而不是快照。ACK 对同一事件幂等、事件日志保留；cancel 使用预期 revision，运行中的 Cancelling 是意图而非进程回收证明；submit 仅持久化合成请求，不授权、领取或执行。Agent 状态、领域、请求幂等与容量由现有权威事务核验，成本由可信 host 提供。未知外部结果不自动重试。
- 无效命令和参数在任何文件操作之前拒绝；有效命令的存储错误不承诺任意脏库物理字节不变或 I/O 失败时事务必未发生，沿用 S1 及持久事务合同。禁止因返回失败自动重试未知外部结果。

## 3. 退出状态与错误分类

0 为成功，2 为参数错误（stderr 以 usage_error: 开头并输出完整 usage），1 为文件/存储/领域/授权等执行错误（stderr 为 "<command> failed: <category>"）。稳定分类为 stale_revision、domain、authorization_denied、not_found、conflict、capacity、invalid_input、corrupt_data、unsupported_schema、configuration_mismatch、busy、storage。错误输出不回显完整请求或原始 SQLite 错误消息。无参数失败，--help 单独调用成功，不访问数据库。

## 4. 实施与专项验收

原有迁移与缺失库测试由更完整的进程级测试替代。测试仅使用私有临时合成数据库，通过固定 rusqlite 0.43.0（仅 CLI dev-dependency，既有锁定版本不变）创建一致快照。覆盖五命令成功与缺失库不创建、所有参数预检和文件字节/目录保留、事件分页与 ACK 幂等、陈旧 revision 与排队取消、快照历史与活动 WAL/sidecar 拒绝、64 MiB 限额、未登记/禁用/非 Sandbox Agent、非合成资源、同请求幂等与冲突、队列/成本准入、运行中取消意图及重启后状态。保留现有存储、领域及 Runtime 回归。

实际验收命令：

```sh
cargo fetch --locked
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

本会话容器未检测到 rustc/cargo/rustfmt，未独立执行 Rust 测试。最终 CI 和普通审查绑定实际提交，测试源码不等于已通过。PR #16 合并后的主线 CI 与源分支清理均已核验。见下列验收补记。不使用独立 Security Review 作为常规门禁。

## 5. 限制与回滚

不支持实时活动 WAL 的严格文件级只读查询，不提供自动快照、生产 Adapter、真实账户、REST/SSE 或 Capability Gateway。未修改 migration 1、存储实现、Runtime、工作流、工具链版本、许可或仓库设置；仅增加已锁定依赖的 CLI 测试引用。回滚代码与 CLI 文档时保留所有数据库及备份，不删除数据。S2 已关闭，下一执行切片为 S3。

## 6. 2026-12-08 主线恢复与竞争回归

### S2 历史验收证据

- [PR #16 最终普通代码审查](https://github.com/bruceblink/personal-agent-platform/pull/16#issuecomment-7469205194) 绑定 `33014e1077b366e894922e3acdc3b5deafb3091d`，无实质意见与未解决线程。
- [PR CI 47723173481](https://github.com/bruceblink/personal-agent-platform/actions/runs/47723173481) 与 [合并后 CI 47732553535](https://github.com/bruceblink/personal-agent-platform/actions/runs/47732553535)：此前核查记录为三个平台各 104/104，包含 9 项 CLI 进程级回归，主线限定 Linux 合成协议 10 项通过，详见 [实际日志核查记录](https://github.com/bruceblink/personal-agent-platform/issues/1#issuecomment-7470398741)。本地 Rust 未独立复跑。源分支已清理，PR #17 收口文档、PR #18 修正历史合并措辞。S2 功能不重复实施。

### 本轮最新主线阻断

- [CI 47776085813](https://github.com/bruceblink/personal-agent-platform/actions/runs/47776085813)：Windows durable 测试 `two_connections_cannot_claim_the_same_task` 在 claim_next 返回 Busy 时 unwrap panic；27/28 通过。该 run 对应合并文档的 main `9fdae66e9c7a4f8f4ca9d4a9f038a429f3b2f56d`。
- 当前开发基线 main `d0d466b1e2d788683815d0fcb99cb6286cc71359` 的 [CI 47889027727](https://github.com/bruceblink/personal-agent-platform/actions/runs/47889027727) 为 failure：Linux、Windows、限定 Linux 协议成功，macOS 作业 cancelled。macOS 原始日志端点返回 BlobNotFound/404，无法判定取消原因。不得以此前绿灯替代当前基线。

### 恢复候选范围

ADR 0005 与既有实现允许 SQLite IMMEDIATE 事务在 250 ms busy timeout 后返回 Busy。原竞争测试误将返回 Busy 当作必定不可能发生的错误；另一处取消竞争测试使用 is_ok，无法区分陈旧 revision 与其他异常。现有日志不能证明实际发生重复领取或事务一致性损坏。

本候选只修改存储测试及相关状态文档，不修改生产存储、busy timeout、Runtime、schema、依赖、工作流或仓库设置。测试专用重试仅针对合成数据、尚未执行外部操作的 Busy 事务竞争，最多 8 次尝试，前 7 次 Busy 间隔 10 ms；耗尽仍失败，不吞掉 Busy 或将其当作空队列。其他错误直接失败，取消竞争仅将明确 StaleRevision 视为合法落败。生产调用者不得从测试重试推导外部未知结果可重试。

新增持有独立写锁的确定性测试：领取返回 Busy，释放锁后核对队列、claims、spent_actions、预留成本、generation、任务状态、revision、事件与 Outbox 无部分变更，随后确认唯一领取。原两连接竞争测试执行 4 轮独立临时数据库，并保留唯一领取、generation、预留、事件增量、Outbox 与取消互斥断言。不增加生产等待预算，不降低断言。

状态：恢复验收已完成。PR #19 最终候选 `73cbd695ad92ffcc4e82e9767038c36dce7a4e73` 的[普通审查](https://github.com/bruceblink/personal-agent-platform/pull/19#issuecomment-7507797541) 完成且无未解决意见，[PR CI 47999448560](https://github.com/bruceblink/personal-agent-platform/actions/runs/47999448560) 三平台各 105 项通过。合并提交 `51991e8026502671840f198eac2ca509f1f5998b` 的 [main CI 48046520796](https://github.com/bruceblink/personal-agent-platform/actions/runs/48046520796) 四作业成功；已核验三平台各 105/105、零失败/忽略、三项竞争回归及限定 Linux 协议 10/10。见[实际验收记录](https://github.com/bruceblink/personal-agent-platform/issues/1#issuecomment-7514988197)。当时未独立复跑本地 Rust，保留历史失败记录；当前主线恢复不再阻塞下一切片。后续按 [开发计划 v0.6](DEVELOPMENT_PLAN.md) 的桌面 D1 与服务端 S3 双轨推进。
