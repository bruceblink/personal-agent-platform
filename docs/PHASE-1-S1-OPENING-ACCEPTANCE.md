# Phase 1-S1 — SQLite 初始化与打开合同及验收

日期：2026-12-06。状态：已完成并关闭。PR #14 合并提交为 `8e85e797`；适用 CI 已通过，本地 Rust 测试未运行。

基线：main `8e85e797`。依据 [v0.5](DEVELOPMENT_PLAN.md) 及 [用户治理决定](https://github.com/bruceblink/personal-agent-platform/issues/1#issuecomment-7458726074)、[S1 增量问题](https://github.com/bruceblink/personal-agent-platform/issues/1#issuecomment-7458759342)。本次由所有者明确要求在当前会话实施这一切片，不建立永久并行功能研发者。

## 合同

- `SqliteStore::initialize(path, limits)`：显式初始化新建或空白、version 0 且无用户对象的库；不重置现有库。相同已初始化库返回 Conflict，配置不同返回 ConfigurationMismatch。
- `SqliteStore::open_existing(path)`：读写打开已存在库、恢复持久 limits；不使用 CREATE 标志、不隐式初始化。
- `SqliteStore::open(path, limits)` 与 `open_persisted(path)` 保留既有兼容打开/初始化语义；后者新空库使用默认 limits。旧 CLI 只替换为 open_existing，避免修复兼容 API 后错误命令意外初始化库。完整参数预检、events/get 严格只读命令及其他专项功能仍属 S2。
- 在同一连接和 IMMEDIATE 事务中判定版本及空白状态，验证 migration 1 的完整非内部 schema 对象和 DDL、唯一 limits 行与约束、quick_check(1) 和外键。精确 DDL 以现有 schema.sql 为权威；不接受任意手工修改/不同 DDL 的兼容声称。已有不匹配配置、缺表、额外 schema、损坏、未知版本失败，不静默重建。
- 在准入前不请求持久 journal_mode=WAL 修改。通过准入后如需切换 WAL，在事务提交后切换并重验；WAL 切换失败时可能留下合法已初始化的库，应重开而非删除重建。竞争或锁失败可返回 Busy，库内不无限重试。读写 API 属可信 host 对获授权数据库的操作；SQLite 本身可能恢复热 journal 或 WAL、回收 sidecar。拒绝干净外部库的测试不构成对任意脏库字节不变的保证。
- `SqliteStore::open_read_only(path, max_bytes)` 返回 `ReadOnlySqliteStore`。仅接受可信 host 提供的稳定独立 rollback-mode 快照（例如已完成的 VACUUM INTO 输出），读取受限长度到 SQLite 只读内存镜像，源路径不建立 SQLite 连接；只提供 limits、get、events_after、pending_outbox。拒绝符号链接、非普通文件、无效格式、WAL 格式和存在 journal/WAL/SHM 文件的输入，不借助 immutable/nolock。文件长度、mtime 及 sidecar 前后检查是辅助检测，不能证明并发写入时的原子快照；host 必须先保证快照稳定，不把活动数据库的普通文件拷贝当作快照。max_bytes 限制镜像输入字节，不等于 SQLite 总内存上限。
- WAL 格式活动库的直接严格文件级只读访问不在此切片支持范围。SQLite 即使 READ_ONLY 也可能需要创建或写入 WAL 索引辅助文件，参见 [SQLite WAL 只读条件](https://sqlite.org/wal.html#read_only_databases)；[固定 rusqlite API](https://docs.rs/rusqlite/0.43.0/rusqlite/struct.Connection.html#method.deserialize_read_exact)。

## 专项验收

测试仅使用临时合成数据库：显式初始化、空库与缺失文件、默认和非默认 limits、重复初始化、拒绝外部库后完整文件字节/目录不变、version 1 缺表、缺 limits/额外 schema、并发初始化与恢复、独立快照的限额/重放/无源文件修改、活动/干净 WAL 格式及辅助文件拒绝，CLI 缺失库不隐式创建。保留既有持久任务、恢复及 Outbox 回归。

复跑命令（固定 Rust 1.100.1、Cargo.lock）：

```sh
cargo fetch --locked
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

本会话本地容器没有 Rust 工具链，联网安装不可用；未独立复跑 Rust 测试。Python SQLite 3.46.1 临时库诊断确认 VACUUM INTO 从 WAL 库产生 header version 1/1 的 rollback-mode 快照；该诊断不代替固定 bundled SQLite 或三平台 Rust 验收。最终普通审查、PR CI、专项测试结果、合并与主线 CI 绑定实际提交记录。PR CI `47661824676` 与合并后 push CI `47670064562` 成功；本地 Rust 测试未运行，不记为本地通过。

## S1 关闭记录

- 实施基线：`8ccc73aa750819b1928e60fd43a05b44ccffbddd`；PR #14 最终候选：`676090168c05f8e230775f515828e37bcc524535`。
- 合并提交：`8e85e797a7b6409c12c753dcf7aabc5a5a66423d`。
- [最终普通代码审查回执](https://github.com/bruceblink/personal-agent-platform/pull/14#issuecomment-7459710527)：通过，无实质意见或未关闭线程。
- PR CI：[47661824676](https://github.com/bruceblink/personal-agent-platform/actions/runs/47661824676)。
- 合并后 push CI：[47670064562](https://github.com/bruceblink/personal-agent-platform/actions/runs/47670064562)。
- PR 和合并后 CI 均为 Linux、macOS、Windows 每平台 98/98，8 项新增回归通过，零失败/忽略。合并后限定 Linux 合成协议 10 项通过；PR 协议跳过不计通过。证据范围和历史记录见 [S1 合并核查](https://github.com/bruceblink/personal-agent-platform/issues/1#issuecomment-7460330553)。本地 Rust 未独立复跑；任意脏库字节不变、活动 WAL 直接只读、生产 Adapter、真实外部账户和跨平台原生隔离均未验收。
- 下一切片：Phase 1-S2 CLI 合同与完整回归。

## 回滚与范围

保留 schema.sql 和 Cargo.lock，不迁移既有业务数据或修改 Runtime 语义。不改变 CI、仓库设置、许可、真实账户或部署。回滚代码须保留现存数据库及备份，旧 API 的已知缺陷会重新出现；不得删除数据库作为回滚措施。不提前进入 S2 全面 CLI 改造或后续功能。
