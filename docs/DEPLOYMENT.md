# Personal Agent Platform — 本地构建与部署手册

状态：开发阶段，仅限可信开发主机及合成环境。工程版本 0.1.0；尚无正式发行版本。本手册记录已存在的运行入口，不宣称生产部署能力。详细架构与实施边界以 [设计](DESIGN.md)、[开发计划](DEVELOPMENT_PLAN.md) 和 [AGENTS.md](../AGENTS.md) 为准。

## 1. 支持范围与前置条件

根 Workspace 使用 Rust 1.101.0，包含 pap-cli、pap-domain、pap-runtime、pap-storage。SQLite 通过固定的 rusqlite bundled 构建，迁移版本为 1。GPUI Kit 0.13.0 和 Rune 各使用独立的桌面 Workspace。根、GPUI 和 Rune 各有独立的 Cargo.lock。

根 CI 覆盖 Linux、macOS、Windows；桌面 CI 覆盖 Linux、macOS。Linux 原生窗口与历史快照交互已有专项验收；macOS 的 CI 检查不等同于人工原生窗口验收。具体系统依赖和验收脚本以 [Rust CI](../.github/workflows/ci.yml)、[Desktop CI](../.github/workflows/desktop-ci.yml) 为准。

仅使用可信主机、临时目录和合成数据；不向 Harness 继承真实主机凭据。生产账户、办公数据、任意外部调用与生产网络均不属于此运行手册的授权范围。

## 2. 获取代码与核对版本

在新工作目录克隆仓库。开发环境必须明确记录检出的完整 SHA；正式发行版本只能从已验证的签名 Tag 取得。

```sh
git clone https://github.com/bruceblink/personal-agent-platform.git
cd personal-agent-platform
git rev-parse HEAD
git status --short
rustup toolchain install 1.101.0 --profile minimal --component clippy --component rustfmt
rustc --version
cargo --version
```

若目标为正式发行版本，先核对 [Release 规范](RELEASE.md) 所要求的签名和提交 SHA，再在干净工作树中检出该版本。不将 main 的任意 HEAD 当作发行版。

## 3. 构建与验证根 Workspace

```sh
cargo fetch --locked
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo build -p pap-cli --bin pap-storage --locked --offline
cargo run -p pap-cli --bin pap-storage --locked --offline -- --help
```

上述命令验证本地构建和合成 CLI；不替代 main 上的固定 Linux 隔离协议及特权挂载/namespace/网络等验收。禁止在生产主机上直接运行特权 CI 探针。

## 4. CLI 与 SQLite 数据边界

`pap-storage` 是 pap-cli 包的可执行文件。命令、退出码、参数与授权见 [S2 合同](PHASE-1-S2-CLI-ACCEPTANCE.md) 和 [S1 初始化合同](PHASE-1-S1-OPENING-ACCEPTANCE.md)。

```sh
cargo run -p pap-cli --bin pap-storage --locked --offline -- events /path/to/snapshot.sqlite3 0 100
cargo run -p pap-cli --bin pap-storage --locked --offline -- get /path/to/snapshot.sqlite3 task-id
```

events/get 只接受由可信 host 生成的稳定、独立 rollback-mode SQLite 快照，输入镜像最多 64 MiB；不直接复制正在活动的 WAL 数据库，不视为实时查询。ack/cancel/submit 写入已存在的权威库，需满足当前 Policy 和完整参数合同；不得写快照。当前 CLI 不提供生产数据库初始化或 Manager 服务。

可用新临时目录执行合成恢复示例；路径必须尚不存在，不使用已有数据：

```sh
demo_dir="$(mktemp -d)"
cargo run -p pap-storage --example recovery --locked --offline -- "$demo_dir/pap-demo.sqlite3"
```

该示例演示 OutcomeUnknown 与合成证据下的恢复、资源占用及 Outbox，不执行真实外部副作用。保留输出及数据库以便审计。

## 5. 桌面工作台

Linux 构建依赖见 [Desktop CI](../.github/workflows/desktop-ci.yml)（clang、libclang、Fontconfig、FreeType、Wayland/X11、OpenSSL、Vulkan 及图形烟测工具等）。macOS 使用原生系统工具链；未验证的平台不作支持承诺。

```sh
cargo fetch --manifest-path apps/desktop/Cargo.toml --locked
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
cargo build --manifest-path apps/desktop/Cargo.toml --locked --offline
cargo run --manifest-path apps/desktop/Cargo.toml --locked --offline
```

默认 Synthetic Demo。历史模式启动示例：

```sh
cargo run --manifest-path apps/desktop/Cargo.toml --locked --offline -- --history
cargo run --manifest-path apps/desktop/Cargo.toml --locked --offline -- --snapshot /path/to/stable-snapshot.sqlite3 --limit 20
```

使用 Read / refresh 显式查询稳定快照。不得使用权威实时 WAL 数据库或生产数据。桌面仅为合成/只读客户端，不直接执行真实任务。详见 [D3 合同及验收](PHASE-1-D3-READONLY-ACCEPTANCE.md)。

Linux 图形专项烟测按 CI 先构建程序与 history_fixture，再执行对应脚本。需 Xvfb 等图形依赖及实际证据；编译成功不等于真实窗口操作成功。

```sh
bash apps/desktop/scripts/smoke.sh
cargo build --manifest-path apps/desktop/Cargo.toml --example history_fixture --locked --offline
bash apps/desktop/scripts/history-smoke.sh
```

## 6. 停止、备份与恢复

停止桌面不意味着 Runtime 中的运行任务已取消。备份前确认旧执行器及相关进程已停止，使用 SQLite 支持的一致备份方式创建新目标文件；不得直接复制活动 WAL 主库并宣称完整。保留原始文件、版本、SHA、迁移版本及校验摘要；在独立临时位置检查恢复。未经授权不删除数据库、WAL、SHM 或审计证据。

旧执行器停止后才允许显式恢复。OutcomeUnknown 保留资源占用，直到核验结果与回收证据；未知外部副作用不得自动重试。回滚首先停止受影响进程，保存证据，选择已验证的旧提交/版本和兼容备份；无已验证迁移回滚时阻断，不覆盖数据。详见 [领域合同](DOMAIN-CONTRACTS.md) 与 [持久化验收](PHASE-1-PERSISTENCE-ACCEPTANCE.md)。

## 7. 未实现的生产部署

当前仓库没有 Dockerfile、Compose、OCI 发布工作流、生产 Manager、REST/SSE、Worker、生产配置或安装包。不存在可用的容器启动命令、生产端口、生产健康检查或升级迁移承诺。

后续按开发计划补齐真实能力、最小权限服务配置、持久卷、密钥管理、readiness、监控、备份恢复、安全回归、发行签名与分发许可审查。发布镜像时按 [Release 规范](RELEASE.md) 对固定 digest 执行验证，不以浮动标签代替身份。未实现项不得描述为可用能力。

## 8. 诊断记录

报告问题时记录完整 SHA/Tag、操作系统与架构、工具链、执行命令和退出码、数据库模式/迁移版本、合成或真实数据来源、相关 CI 与日志链接。不得附带账户凭据、真实业务数据或未获授权的秘密。区分未运行、通过、失败和不适用。
