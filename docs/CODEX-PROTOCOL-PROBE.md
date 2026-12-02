# Phase 0 Codex 协议验收探针

## 用途与执行入口

本探针使用固定的真实 Codex 二进制和本机合成模型端点，验证 Phase 0 的协议、审批、取消与进程回收契约。

执行入口为 `.github/workflows/ci.yml` 中的 `codex-protocol` job。该 job 调用 `scripts/codex_protocol_isolated.sh`，随后在隔离环境内运行 `scripts/codex_protocol_probe.py`。原有 Rust 三平台矩阵继续独立运行。

**真实 Codex 验收必须以对应提交的 CI 执行结果为准。** 脚本存在、语法检查通过或探针自身的合成自检，都不能替代真实二进制的验收证据。

固定版本的 10 组真实协议检查已在 [运行 46982947643](https://github.com/bruceblink/personal-agent-platform/actions/runs/46982947643/job/143828803273) 通过。[完整验收记录](PHASE-0-ACCEPTANCE.md) 保留了 interrupt 后进程仍运行、EOF 后才完整回收的事实。修改后的版本仍须由对应 CI 检查。

该 job 使用新的 Ubuntu 22.04 runner。不要在有私人凭证的开发机上执行。若 namespace、procfs、用户权限或 Codex sandbox 不可用，验收必须失败。不得增加宿主机执行的回退路径。

## 固定输入

| 输入 | 固定值 |
| --- | --- |
| CLI 版本 | `codex-cli 0.167.0` |
| 上游 tag | `rust-v0.167.0` |
| 上游 commit | `086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a` |
| Linux release | `codex-package-x86_64-unknown-linux-musl.tar.gz` |
| release SHA-256 | `3bbf75e83de6b58aed28f2cf6e33ad423ec31fd4700a1457b94be557ea5a7c6e` |
| 模型端点 | 同一独立 network namespace 内的随机 loopback 端口 |
| 模型实现 | 本机 Python 标准库 HTTP 服务；输出固定的合成 Responses SSE |
| 账户与密钥 | 无 |

下载 release 时允许 runner 访问公开 GitHub。执行 Codex 之前必须完成摘要校验和隔离。

必须使用官方完整包，并保留 `bin/`、`codex-resources/`、`codex-path/` 和 `codex-package.json` 的布局。`codex-x86_64-unknown-linux-musl.tar.gz` 仅包含单个二进制，不包含 Linux sandbox 所需的 `bwrap`。完整包内的 `codex-resources/bwrap` 和 `bin/codex-exec-server` 与入口一起只读挂载。探针还记录两个伴随程序的 SHA-256。不得通过关闭 sandbox 来补偿缺失的运行资源。

## 隔离条件

外层脚本只在一次性 runner 中使用 root。root 负责创建 mount、network、PID、IPC 和 UTS namespace，并准备最小根文件系统。脚本通过 `pivot_root` 切换根目录，随后卸载旧根。不能替换成单独的 `chroot`；Linux 会限制 chroot 中的用户 namespace 创建，从而阻止 Codex 建立内部 sandbox。

实际验收进程和 Codex 进程使用 uid 65534。它们没有有效 Linux capabilities。`no_new_privs` 必须启用。环境仅包含 `PATH` 和 `LANG`。脚本不设置或覆盖 `HOME`、`CODEX_HOME`。

最小根文件系统包含只读系统运行时、只读 Codex 二进制、只读探针和合成 fixture。它不包含宿主机的 home、仓库 `.git`、CI token、账户凭证或用户数据。默认 home 由隔离的 `/etc/passwd` 指向新的 `/home/pap-probe`。

网络 namespace 只有 loopback。它没有外部网络接口或 IPv4 route。Codex 的模型请求只能到达本机合成端点。工具执行仍使用 Codex 的 `readOnly` 和 `networkAccess=false` 策略。

外层总时限为 180 秒，随后执行有界终止。namespace 的 PID 1 退出时，namespace 中的进程必须被回收。该基础设施用于协议验收，不代表产品已经实现跨平台安全 Harness。

## 必须检查的行为

1. 固定二进制可以导出 schema。关键字段与固定版本合同相符。保存 schema 摘要。
2. `initialize` 之前的业务请求被拒绝。正常初始化成功。重复初始化和不存在的 thread interrupt 返回明确的 `-32600`。
3. 同一只读 sandbox 中的正常命令可以运行。此正向对照用于排除“sandbox 根本没有启动”的假通过。
4. fixture 目录在操作系统层面可写。Codex 的只读命令仍必须收到真实写权限拒绝。写入标记不得存在。
5. 模型端点在验收进程中可访问。禁用网络的 Codex 工具不能连接该端点。
6. 真实 App Server 必须产生带 thread/turn 关联的 `item/agentMessage/delta` 和 `turn/completed`。拼接结果必须与合成 SSE 完全一致。
7. 合成的升级工具调用必须产生 `item/commandExecution/requestApproval`。客户端只回复 `decline`。对应 command item 必须变为 `declined`。模型后续请求必须包含拒绝结果。不得产生写入标记。
8. 取消测试必须先观察到真实父、子进程都已运行。错误的 turn ID 不能取消该工作。正确的 `turn/interrupt` 必须使 turn 进入 `interrupted`。
9. 单独记录 interrupt 后仍运行的 fixture 子进程。不得把 `interrupted` 等同于资源已经回收。
10. 关闭 App Server stdin 后，服务必须在预算内正常退出，不依赖强杀。探针还会回收被 namespace PID 1 接管的孤儿进程。此前实际观察到的 fixture PID 必须完全消失，不能留下 zombie。

## 证据

CI artifact 包含：

- `evidence.json`：真实结果、固定版本、摘要、隔离条件、各项断言、取消及关闭观察。
- `app-server.jsonl`：双向协议帧；所有内容来自合成输入。
- `app-server.stderr`：真实二进制诊断输出。
- `synthetic-model-requests.json`：真实 Codex 向本机 fixture 发送的请求；不包含真实数据或 API key。
- `schemas/`：固定二进制导出的协议 schema。
- `failure.txt`：仅失败时生成的诊断。

成功结果仅证明该固定版本在此 Linux 隔离环境中的协议与进程行为。它不证明真实模型能力、付费模型接口、用户账户登录、多租户隔离、其他操作系统 sandbox 或生产 Harness 已通过。

## 上游核对来源

这些脚本是本项目的独立实现。研究缓存不应加入仓库。

- [固定 release](https://github.com/openai/codex/releases/tag/rust-v0.167.0)
- [固定协议 schema](https://github.com/openai/codex/tree/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server-protocol/schema/json)
- [固定版本官方包布局](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/scripts/codex_package/layout.py)
- [固定版本发布构建流程](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/.github/workflows/rust-release.yml)
- [上游合成 Responses 测试辅助函数](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server/tests/common/responses.rs)
- [上游审批拒绝测试](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server/tests/suite/v2/turn_start.rs)
- [上游真实 turn interrupt 测试](https://github.com/openai/codex/blob/086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a/codex-rs/app-server/tests/suite/v2/turn_interrupt.rs)
