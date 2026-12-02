# ADR 0001: Phase 0 foundation

状态：已接受；首个切片已随 PR #2 合并。Mock 时间语义由 ADR 0002 进一步明确。

## 决策

采用 GPL-3.0-only 的 Rust workspace、领域层 `pap-domain` 与运行时验证层 `pap-runtime`。Phase 0 只允许确定性 Mock Harness 和合成输入；真实 Harness、网络、文件写入、远程 Shell、凭据和办公数据不进入首个切片。

领域层只表达标识、安全域、预算和 Task 合法状态转换。运行时在调用前检查能力白名单与输出预算，并显式返回授权拒绝、超时、取消和输出超限结果。

## 理由与风险

先固定状态和安全边界，再接入 Codex App Server 或其他 Harness，避免把模型协议误当作授权系统。当前 Mock 不证明真实进程树回收、跨进程取消或真实 Harness 语义；这些风险保留到隔离契约测试。

## 回滚

删除本 ADR、workspace 与两个 crate 即可回滚；不触及用户数据或外部系统。

