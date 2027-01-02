# 桌面工作区的职责

共享库仅维护客户端状态、导航、参数、历史读取与合成数据示例。Rune 工作区负责唯一窗口。实际依赖方向见[桌面数据流与失败处理](DESIGN.md#桌面数据流与失败处理)。历史工作区的依赖规模与触发建议不再适用，见[原研究记录](https://github.com/bruceblink/personal-agent-platform/blob/3673083051202d46c000b21b9cc7fa21d7965e18/docs/DESKTOP-CI-WORKSPACE-BOUNDARIES.md)。
