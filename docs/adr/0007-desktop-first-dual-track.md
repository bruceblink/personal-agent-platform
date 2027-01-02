# ADR 0007：桌面与服务端并行开发

保留独立工作区、只读来源隔离和客户端不决定权限的原则。桌面框架和原入口方案已由 [ADR 0010](0010-rune-desktop-rewrite.md) 取代。服务端 S7 不依赖完整桌面，桌面 D4 依赖对应的 S5 接口。后续工作只按[开发计划](../DEVELOPMENT_PLAN.md)安排。

原决策与旧版试验见[历史版本](https://github.com/bruceblink/personal-agent-platform/blob/3673083051202d46c000b21b9cc7fa21d7965e18/docs/adr/0007-desktop-first-dual-track.md)。
