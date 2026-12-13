# Phase 1-S4-B — 固定 App Server 启动合同与运行中身份核验

日期：2026-12-13。状态：受限合同与观察子切片已验收关闭；真实 Launcher/实际启动仍未验收。前置：[固定执行视图验收](PHASE-1-S4-B-FIXED-EXECUTABLE-VIEW-ACCEPTANCE.md)，ADR [0008](adr/0008-fixed-codex-executable-view-and-trusted-launcher.md)。

## 实现范围

- Linux 固定程序 /opt/pap-exec/bin/codex，参数 app-server --listen stdio://，工作目录 /work。拟定启动环境仅 HOME=/work、CODEX_HOME=/work/.codex、PATH=/opt/pap-exec/bin、LANG=C.UTF-8、TMPDIR=/work；这些固定值尚未经过真实 Codex 启动兼容性验收。不得继承宿主环境或模型账户。未来 Launcher 必须实际构造清洁环境及一次性工作目录。
- 从现有 OwnedDirectChild 保留的独占进程归属读取固定 procfs exe、cmdline、environ；不接受公共裸 PID、任意程序路径、命令、参数、原始 FD 或环境输入。procfs 记录读取上限 4096 字节，NUL 格式严格，环境无额外项或重复项；错误不含实际环境内容。
- 核验实际运行对象为已绑定的第一个固定执行别名：设备、inode、mount ID、UID/GID、0555、单硬链接、大小、只读执行挂载；原始 noexec mount 和其他别名不等价。身份及记录重复观察，前后保留 namespace、固定凭据/每进程限额、root/cwd、Loopback 及冻结挂载核验。失败保留所有权并返回错误。
- 新增四项回归：固定 argv、环境精确白名单、异常/超长记录、执行别名身份不一致。数据均为合成。

## 验收与边界

[PR #61](https://github.com/bruceblink/personal-agent-platform/pull/61) 的固定 App Server 启动合同与运行中身份核验子切片已合并并按受限范围验收；受测 main [b797d6766fd7c5c75b7ba47c07012c695252d91d](https://github.com/bruceblink/personal-agent-platform/commit/b797d6766fd7c5c75b7ba47c07012c695252d91d)，[Rust CI 49065261260](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260) 五作业和 [Desktop CI 49065261290](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261290) 两作业均成功；Linux 新增四项合成回归均通过，既有真实特权隔离探针保留。只关闭合同/观察子切片，不证明真实启动、原子执行绑定、持续隔离或完整回收。

Linux PR job [150850423402](https://github.com/bruceblink/personal-agent-platform/actions/runs/49042014290/job/150850423402) 与主线 job [150925963940](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260/job/150925963940) 均记录四项新增合成测试通过。主线 [真实特权作业](https://github.com/bruceblink/personal-agent-platform/actions/runs/49065261260/job/150925964440) 实际出现 PAP_FROZEN_EXEC_VIEW、PAP_FROZEN_EXEC_VIEW_NEGATIVE、PAP_FROZEN_ENTRYPOINT_BINDING、PAP_STDIO_BOUNDARY、PAP_SYNTHETIC_MINIMAL_ENTRY 等 PASS marker；保留旧门禁，不将既有探针冒充真实 Codex 启动验证。

在 Sprite pap-phase0、Rust 1.100.1 执行 cargo fmt --all -- --check、cargo check --workspace --all-targets --locked --offline、cargo clippy --workspace --all-targets --locked --offline -- -D warnings 和 git diff --check。全部退出0。按现行分工，本地未运行 Workspace 测试、桌面或真实特权探针，交给现有 CI。

本切片不实现 spawn，不执行任何固定发行包程序，不提供启动授权。cmdline/environ 可以在进程运行时被改变，重复观察不证明原子执行绑定、清洁初始环境的强制执行、持续隔离、FD 安全或完整进程树回收。实际启动时必须先有可信降权与资源/继承 FD 构造路径，实际验证新固定配置、合成本地协议和关闭回收；不得以本次单元测试或既有探针代替。S4-B 不关闭，D4 仍依赖 S5。无依赖、锁文件、Schema、Policy、CI 配置或生产权限变化。

回滚：移除新增启动合同与运行中观察入口，恢复前置固定执行视图；不修改已验收发行包和隔离门禁。
