# Phase 1-S2 — CLI 合同与完整回归

日期：2026-12-07。状态：已完成并关闭。PR #16 已以 Rebase 合并为 `689f2168a5908765c6cfa0c27feb5a051d3bcf01`。PR CI 47723173481、合并后主线 CI 47732553535 成功；最终普通代码审查无重大问题。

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

本会话容器未检测到 rustc/cargo/rustfmt，未独立执行 Rust 测试。最终 CI 和普通审查绑定实际提交，测试源码不等于已通过。合并后需核对主线 CI 及清理临时分支。不使用独立 Security Review 作为常规门禁。

## 5. 限制与回滚

不支持实时活动 WAL 的严格文件级只读查询，不提供自动快照、生产 Adapter、真实账户、REST/SSE 或 Capability Gateway。未修改 migration 1、存储实现、Runtime、工作流、工具链版本、许可或仓库设置；仅增加已锁定依赖的 CLI 测试引用。回滚代码与 CLI 文档时保留所有数据库及备份，不删除数据。S2 已关闭，下一执行切片为 S3。
