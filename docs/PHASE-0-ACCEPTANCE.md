# Phase 0 验收记录

本记录只接受实际执行的命令结果。实现范围是最小 Rust workspace、领域状态机和无外部副作用 Mock Harness。

## 已实现

- `pap-domain`：Id、CapabilityId、SecurityDomain、Budget、TaskState 及合法状态转换。
- `pap-runtime`：能力白名单、输出预算、超时、协作式取消和结构化 RunOutcome。
- 测试仅使用合成请求，不访问真实 Harness、账号、设备、网络或文件系统。

## 工具链与命令

执行环境：Linux x86_64，Rust 1.100.1，Cargo 1.100.1，stable 工具链，rustfmt 与 clippy 已安装。

- `cargo fmt --all -- --check`：通过。
- `cargo check --workspace --all-targets`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过。
- `cargo test --workspace`：通过。`pap-domain` 1 项单元测试、`pap-runtime` 5 项单元测试、文档测试均通过。

测试只覆盖合成输入和无外部副作用 Mock Harness，不代表真实 Harness 或生产环境验收。

## 未覆盖风险

真实 Harness 协议、进程树回收、持久化队列、SQLite 崩溃恢复、跨进程取消、审批签名及真实平台权限均未在 Phase 0 验收。

