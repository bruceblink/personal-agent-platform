# ADR 0011：PAP 资源查询运行时与独立产品边界

日期：2026-12-30。状态：提议，待所有者审查；不授权代码实现。

## 背景

PAP 已有合成 Capability Gateway、SQLite 权威记录和受限历史读取，而非通用查询平台。人在原生工作台、AI 在授权工具中需要一致、可解释的资源查询语义。将其放入已有开发者工作站会增加长期耦合、执行面和维护成本。

## 决策提案

PAP 先提出 QR0 独立研究，正式产品接入在 Phase 2 起按实际需求验证类型化资源目录、统一 Query IR、有界只读 Rust 执行和后续 MCP 结构化入口。先 PAP 自身已授权元数据；无 SQL 引擎、完整 PromQL/KQL 兼容、外部 TSDB 或默认外部 Provider。保留既有 Agent Runtime、Capability Gateway、Policy、Storage、Evidence 和 Rune 的责任；查询不执行副作用，不改变授权，不绕过 Manager。两项目独立部署、版本、数据、凭据、验收，不依赖 Operlith 或恢复撤回的 Ramag 路线。

## 后果与复核

复用成熟读接口、可控预算和共同语义，代价是解析、投影、政策、版本与测试维护。先测量直接 API 对照，只有证明用户收益与可控开销才继续；不达标保留直接接口。未改动 S4-B、DU2/DU3、D4、Phase 1 或发布门禁。详细合同与验收见 [资源查询设计](../RESOURCE-QUERY-DESIGN.md)，唯一实施队列见 [主线开发计划](../DEVELOPMENT_PLAN.md)。
