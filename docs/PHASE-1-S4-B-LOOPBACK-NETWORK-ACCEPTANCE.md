# Phase 1-S4-B — 固定 Loopback 网络拓扑核验

日期：2026-12-11；验收关闭日期：2026-12-12。状态：本网络子切片已验收关闭。前置 PR #47 经 PR #48 收口；本切片 PR #49 精确 head `5599c6a340a6d0a6fa28ce97a6f4cb65d375d8f6` 合并为 main `341c423a128c1e8b539dc1bb470f0d54c6a8421d`。两套 PR CI 与两套实际主线 CI 通过。保留以下历史候选、失败与重跑记录。完整 S4-B 尚未关闭。

## 实现合同

- Linux-only LoopbackTopology 通过固定只读 NETLINK_ROUTE 查询 RTM_GETLINK、RTM_GETADDR、RTM_GETROUTE、RTM_GETRULE（显式 IPv4/IPv6 两次）；不暴露任意 netlink 消息、网络修改、外部地址连接、FD 转移或进程启动接口。每个查询实际独立 CLOEXEC/NONBLOCK socket，绑定 kernel-assigned port id、仅发送固定 request+dump，接收必须来自 kernel port0/groups0，核验消息 sequence/接收 port、multipart flags、完整对齐长度、无中断/错误/额外终止数据。每 datagram 32 KiB，每 dump 64 KiB/128 message，五次查询共用2秒单调期限，每次 poll 最多50ms。任何格式、资源或内核错误拒绝，不回退到字符串声明或宿主连接。
- 仅允许一个实际 ARPHRD_LOOPBACK、IFF_UP/IFF_LOOPBACK 的 lo 接口、非零 index，无 master/link 关系；要求固定 IPv4 127.0.0.1/8 host address，可有 IPv6 ::1/128 host address，拒绝额外接口/地址、错误 prefix/index。AF_UNSPEC 路由 dump 必须仅含 canonical kernel local table 255 的 127.0.0.0/8、127.0.0.1/32、本地广播 127.255.255.255/32；IPv6 ::1/128 路由与地址存在性一致，拒绝其他 table、prefix、gateway、multipath、nexthop 或未知路由 metadata。固定合成配置，不支持任意用户指定网络策略。实际 kernel 返回的记录可能因版本/配置而变化，未识别格式按拒绝处理。
- LoopbackScope 只绑定已验证 PID-1 SupervisorScope，前后复核实际私有 namespace 与完整 topology。OwnedDirectChild::verify_loopback_scope 在前后复核已验收的 live owner / namespace / fixed credential+RLIMIT profile，失败保留进程所有权。仅受信受控时点观察，不证明未来网络不变、其他协议族/组播策略或 seccomp、预先打开/跨 namespace socket、主机外部引用、任意进程树无出口；后续可信 Launcher 必须独占并控制 namespace、FD、capability、网络及真实资源边界。该模块不签发执行 token。
- 新 scripts/loopback_topology_probe.sh 在独立新 User/Network Namespace（非 root Sprite）或受信 root CI 私有 Network Namespace 中执行固定试验。首先确认与外部 netns 不同；lo down 必须拒绝，启用 lo 正向；在该私有 ns 中添加测试地址 192.0.2.1/32 及 table123 中 blackhole 198.51.100.0/24，分别必须明确拒绝并清理恢复；固定 IPv4 loopback TCP fixture 仅交换合成字节，非外网请求。验证外部 namespace identity 不变。20秒+2秒外层时限，无宿主回退。
- 既有 reviewed-main-only namespace probe 在原所有验收之后新增固定 lo setup、LoopbackScope 与已降权独占 synthetic child / stdio 绑定及直接回收。新增一个既有 main-only job 内的独立实际网络拓扑试验步骤与非特权构建、PR shell syntax；不取消历史 gate，不新增工作流作业。实际 PID1/降权集成探针仍须前置合并后主线执行；本轮 Sprite 能独立创建 user/netns，但既有私有 procfs mount 限制未解除，未在 Sprite 运行该 PID1 集成。无真实 Harness 执行、真实模型或账户、外部网络服务。
- 仅在已有 rustix 1.1.6 启用 Linux net feature；Cargo.lock 和独立 desktop Cargo.lock 逐字节不变，无新增包、Policy、Schema 或桌面产品源码变更。

### 2026-12-11 补齐 unicast policy routing

路由表之外，固定检查实际 IPv4/IPv6 单播路由策略规则。IPv4 仅允许 local/main/default 对应优先级0/32766/32767，IPv6 仅允许 local/main 对应0/32766；不存在 IPv6 地址时允许 IPv6 完整默认规则或空规则表。未知族/动作、非规范顺序、缺失/重复默认规则、额外选择器、非默认 table/priority、启用 suppress、非内核来源标记均拒绝。显式分开 AF_INET/AF_INET6 查询；实际 AF_UNSPEC 的规则 dump 还包含内核组播族128/129，不把它们错误解释成单播默认规则。旧查询的字节/条目/时间界限不放宽。LoopbackScope 保留创建时真实 NamespaceSnapshot，前后重核同一身份，拒绝相同拓扑却更换 namespace 的情况。

实际私有 User/Network Namespace 中分别添加 IPv4 与 IPv6 的 priority100 lookup123 规则（table123 为空，不新增路由），均明确 UnexpectedRule；逐次删除后恢复通过，合成 TCP 与外部 namespace identity 不变证据仍成功。固定脚本标记 PAP_LOOPBACK_POLICY_RULES=PASS。此证据仅覆盖单播策略，不等于所有 socket family 或持续网络隔离。

## 实际本地验收

pap-phase0，Rust 1.100.1；工作目录 /workspace/personal-agent-platform-s4b-loopback-network。逐一核对 PR #47 受测工程 blob。执行通道初次出现502，exec_list 出现401 relay authentication failed；Sprite metadata 同一 ID 为 cold，通过带原 sprite_id 的最小 /bin/true 实际恢复成功，未重建/重启/修改授权。恢复后核对候选源码并完成开发和实际测试。

新增6项回归：multipart 成功/完成状态、内核 seq/port 与中断/错误终止拒绝、截断/属性/字节预算、实际 loopback type/up/master 条件、固定地址与 index/prefix、禁止额外路由及 gateway/nexthop。根 Workspace 242/242（PR47 236+6），挂载 parser 3/3，独立桌面27/27，零失败零忽略。fmt/check/Clippy -D warnings、新例程构建及脚本语法通过；实际 D1/D2/D3 原生窗口、WAL header/sidecar、X11 repeated launch、fixture bytes PASS，证据 /tmp/pap-loopback-native.GkOgCKjO。

实际 Sprite 私有 User/Network Namespace 前置成功（/tmp/pap-private-net-preflight.log），固定脚本完整正负向实际成功：
```text
loopback topology rejected: UnexpectedInterface
PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=true
loopback topology rejected: UnexpectedAddress
loopback topology rejected: UnexpectedRoute
PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=true
PAP_LOOPBACK_TCP_FIXTURE=PASS
PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=true
PAP_OUTER_NETNS_UNCHANGED=PASS
```
普通 Sprite 网络中的其他接口被只读检查明确拒绝（/tmp/pap-loopback-outer-negative.log），不修改外部网络。实际脚本日志 /tmp/pap-loopback-final-probe.log，工程日志 /tmp/pap-loopback-final-root.log、/tmp/pap-loopback-desktop.log。

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo test -p pap-runtime --example verify_staged_mount --locked --offline
cargo build -p pap-runtime --example verify_loopback_topology --locked --offline
cargo build -p pap-runtime --example verify_namespace_scope --locked --offline
bash -n scripts/loopback_topology_probe.sh
bash scripts/loopback_topology_probe.sh /absolute/path/to/verify_loopback_topology
cargo fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo check --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets --locked --offline -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml --locked --offline
```

## 退出条件

PR #47 完整主线验收关闭后，将独立候选精确同步至新 main；普通源码审查、适用 Rust/Desktop PR CI、合并后实际 main PAP_LOOPBACK_TOPOLOGY/PAP_LOOPBACK_TCP_FIXTURE/PAP_OWNED_LOOPBACK_SCOPE 与全部既有门禁通过才关闭网络拓扑子切片。本地实际网络证据不代替未执行 PID1 集成、未来可信 Launcher、完整网络策略、最小真实执行入口、aggregate 资源、协议 driver、S4-C/D 与 S5/D4。未推送、未开放真实账户/执行权限。

## 2026-12-11 本轮同步与最终复验

重新读取 main b87ede4a2e4fdb0dcd024dbabb8019de6a276264 的 AGENTS.md、DESIGN.md、DEVELOPMENT_PLAN.md，核对 PR #47 head e2e6928e7d4c930997ea90a697bbb5a2f3111b09 未变化；前一版本10个本地候选 blob 与记录一致，已保留 .pap-loopback-network-before-rules.patch 和对应 manifest。macOS Desktop attempt2 job150071750420 cancelled、无运行步骤、日志404 BlobNotFound；仅重跑该作业，attempt3 job150087475085 最后核查 queued。原 Rust 和 Linux Desktop 成功证据保留；没有更改门禁或合并前置。

新增四项测试（默认规则、选择器/动作/suppress 拒绝、table/priority/重复属性、完整规则集合），网络专项10/10，最终根 Workspace246/246（PR47 236+10），独立挂载parser3/3、桌面27/27，零失败零忽略；fmt/check/Clippy、实际新例程构建、固定脚本完整试验、Linux D1/D2/D3/WAL/X11/fixture bytes 均通过。实际日志 /tmp/pap-loopback-policy-probe.log、/tmp/pap-loopback-policy-root.log、/tmp/pap-loopback-policy-desktop.log，原生证据 /tmp/pap-loopback-policy-native.qNd1yWOx。真实脚本日志新增：
```text
loopback topology rejected: UnexpectedRule
PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=true
loopback topology rejected: UnexpectedRule
PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=true
PAP_LOOPBACK_POLICY_RULES=PASS ipv4_extra_rejected=true ipv6_extra_rejected=true recovery_verified=true
PAP_LOOPBACK_TCP_FIXTURE=PASS
PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=true
PAP_OUTER_NETNS_UNCHANGED=PASS
```
两套锁逐字节不变。本轮未运行完整 PID1 私有 procfs 集成探针、未启动 Harness、未访问外部网络，未推送或合并新候选。PR #47 完成实际冻结安装树主线验收后，重新同步、审查并提交独立候选，增加实际主线 policy rule marker 的验收要求。

## 2026-12-11 合并基线同步与真实接口边界补测

PR #47 的第三次 macOS Desktop 重跑 job150087475085 实际27/27；Rust CI48807339392 和 Desktop CI48807339442 均成功，普通复审6300826339、无未解决线程。合并时自动 Code Review 仍运行，未计成功；Security Review completed 摘要未列明确发现数量（既有非阻塞配置）。已合并为 main 966836a47665f9251f8e8d568660249112e29f95，tree13f5fde0be0dd95cbf201e18b324ac7c768951ef 与受测候选完全一致，源分支清理。87个远端工程 blob 与本地上一冻结安装树基线逐一匹配，网络候选全部10个 blob 与上轮 manifest 一致，锁不变。主线 Rust CI48817763253 五作业成功，实际 job150097990813 的 PAP_FROZEN_PACKAGE_MOUNT=PASS；Desktop CI48817763292 尚待最后核验，不提前关闭前置或提交新竞争 CI。

新增真实接口/IPv4-only 边界试验：仅在独立 User/Network Namespace 内创建一对均处于同一私有 namespace 的 veth 接口，不将端点移到外部或连接其他网络；必须明确 UnexpectedInterface，删除后恢复。实际删除 ::1/128 及相应 local 路由后，IPv4-only profile 通过。首次尝试手动 re-add ::1 时实际返回 UnexpectedRoute；诊断得到额外 main table 单播 ::1 路由（metric256），与原 kernel local table metric0 合同不同。保留失败与诊断日志 /tmp/pap-loopback-interface-v4only.log 和 /tmp/pap-loopback-v6-readd-diagnosis.log，不放宽生产解析器。固定脚本将该行为作为负向试验，再仅在私有测试 ns 内重新启用 lo，实际恢复 canonical local route。新增1项实际报文形态回归，网络专项11/11；最终脚本证据：
```text
PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=false
loopback topology rejected: UnexpectedRoute
PAP_LOOPBACK_INTERFACE_AND_IPV4_ONLY=PASS extra_interface_rejected=true ipv4_only_verified=true manual_ipv6_route_rejected=true ipv6_restored=true
PAP_LOOPBACK_POLICY_RULES=PASS ipv4_extra_rejected=true ipv6_extra_rejected=true recovery_verified=true
PAP_LOOPBACK_TCP_FIXTURE=PASS
PAP_OUTER_NETNS_UNCHANGED=PASS
```
实际 /tmp/pap-loopback-interface-final-probe.log、/tmp/pap-loopback-interface-final-root.log；根 Workspace247/247（236+11）、挂载parser3/3，fmt/check/Clippy -D warnings、新例程构建、脚本语法通过。生产网络核验代码未改变，仅新增测试与脚本、证据。桌面同生产源码的上一轮27/27及实际原生证据仍保留；未声称本轮新增真实 PID1/降权集成已运行。不启动 Harness 或外部服务，不发送外网流量。两套锁逐字节不变。

## 2026-12-11 前置正式收口与最终候选同步

PR #47 合并主线 966836a47665f9251f8e8d568660249112e29f95 的 Rust CI48817763253 五作业、Desktop CI48817763292 两作业均实际成功。Linux Workspace236+parser3、macOS/Windows各144、desktop各27，Linux原生D1/D2/D3/WAL/X11/fixture bytes PASS，历史10协议无真实账户，真实冻结安装树 job150097990813 已通过。纯文档 PR #48 已合并为 3a2f39d0bf8255e8022489e2aad1b7dc2bc5c48d，源码与两锁不变；重新核对其完整87个工程 blob 与10个本地候选文件。本候选按此 main 提交，保留246项回归到247项的实际增量和所有失败/诊断历史。最终新增接口/IPv4-only/手动IPv6额外路由拒绝脚本、实际网络11项专项、root247/247、parser3/3已验证；完整PID1/降权网络集成待主线实际验收。

## 2026-12-11 当前会话普通源码审查与复验

重新读取精确 main 3a2f39d0bf8255e8022489e2aad1b7dc2bc5c48d 的开发计划与设计，逐一核对87个远端工程 blob，确认5个现有文件改变、5个新增文件（含本验收文档），无其他工程变化。进入工作前远端无开放 PR、Sprite 无活动 exec session 或 cargo/rustc/git/Codex 进程；保留历史分支和原候选 manifest，不声明已证明外部所有执行者状态。

普通源码审查后收紧共享2秒 netlink dump 时间预算：在创建 socket 前和完整解析终止报文后重新核对单调截止时间，防止超期后的最终成功；新增过期入口、终止报文后的额外记录和消息数量越界回归。修正本记录首段已过时的前置状态，保留历史失败、重跑及证据。无新依赖或权限；根与独立桌面 Cargo.lock 不变。

Rust 1.100.1，实际运行根 Workspace fmt/check/Clippy (-D warnings)/test、网络专项12/12、根248/248、独立挂载parser3/3、两个例程构建及脚本语法检查，全部通过，零失败零忽略。使用既有共享构建缓存；日志 /tmp/pap-loopback-review-root.log。独立桌面 fmt/check/Clippy/test 全部通过，27/27，日志 /tmp/pap-loopback-review-desktop.log。实际 private user/netns probe 重新执行成功：lo down、额外接口、额外地址、额外路由、两族额外规则及非规范IPv6路由均拒绝，IPv4-only 与恢复后的IPv4/IPv6 profile、固定合成TCP fixture、外部netns身份不变均通过，日志 /tmp/pap-loopback-review-probe.log。上一轮真实桌面原生窗口证据保留，当前轮未重新执行原生窗口。尚未执行完整 PID1/降权网络集成或候选远端CI；必须经精确候选PR普通审查和适用CI、合并后真实main全部门禁，才能关闭此子切片。不执行真实Harness，不开放外部网络、账户或新权限。

## 2026-12-12 IPv6 组播审查核验与补测

前一 PR #49 head fbf8217bbe50045d971c19cd28ffe9819f253dad、tree 022e13fceddd170689cef88d68d7ecd917e6c5b7；main 仍为 3a2f39d0bf8255e8022489e2aad1b7dc2bc5c48d。写入前逐一核对远端候选92个工程/验收 blob，全部与 Sprite 一致，远端仅该开放 PR，Sprite 无其他活动 exec session 或 cargo/rustc/git/Codex 进程。原 Rust CI 48821228350 的 Linux/Windows 检查成功，macOS job150110296127 cancelled；Desktop CI 48821228321 的 Linux 成功、macOS job150110296747 cancelled。两项取消作业均无执行步骤，日志读取返回404 BlobNotFound，原因无法确定；不计为测试通过或代码测试失败。特权作业按原合同在 PR 跳过，不能作为主线证据。

自动源码审查 thread PRRT_kwDOWCLAUc7C-Gqa（comment 4890540654）提出 fresh namespace 会自动产生 ff00::/8 本地组播路由。复核 Linux 上游固定源码 [net/ipv6/addrconf.c](https://linux.googlesource.com/linux/kernel/git/torvalds/linux/+/cdb3033e191fd03da2d7da23b9cd448dfa180a8e/net/ipv6/addrconf.c)：addrconf_add_dev 仅在非 IFF_LOOPBACK 且非 L3 master 时调用 addrconf_add_mroute；不将默认组播路由视为纯 lo profile 必须允许的内容。实际 Sprite kernel 6.12.119-fly 的独立 user/net namespace 启用 lo 后，IPv6 全表仅有 local ::1/128（table local，proto kernel，metric 0），原程序通过。随后在该一次性私有 namespace 显式添加 multicast ff00::/8 dev lo table local proto kernel metric 256，实际内核显示该路由，程序准确返回 UnexpectedRoute；移除后恢复通过。proto kernel 标记并非来源证明。故不采纳扩大白名单或按类型忽略路由的建议；不同内核若确有差异，仍 fail closed，须依据实际 CI 证据另行审查。未修改运行时判定逻辑。

在 parser 中增加原因注释、新增一项 IPv6 RTN_MULTICAST 合成拒绝回归，并扩展原真实私有 namespace 脚本，要求 PAP_LOOPBACK_MULTICAST_ROUTE=PASS explicit_multicast_rejected=true recovery_verified=true。全部实际验收：Rust 1.100.1，root fmt/check/Clippy -D warnings/test 249/249；网络专项13/13（含于 root）；独立 mount parser3/3；两个例程构建与 bash -n 成功。真实完整网络 probe 含上述新 marker、原接口/地址/路由/策略规则负向、IPv4-only/恢复、合成 TCP、外部 namespace 身份不变全部通过。独立桌面 fmt/check/Clippy/test 27/27。日志 /tmp/pap-loopback-multicast-root.log、/tmp/pap-loopback-multicast-probe.log、/tmp/pap-loopback-multicast-desktop.log。两套 Cargo.lock、CI 配置、Policy、Schema 不变；未重新执行本地原生窗口及完整 PID1 降权子进程真实集成，仍需新精确候选 PR CI 和合并后真实主线验收。不重复重跑旧 head 的已取消作业，修订 head 触发两套完整 PR CI。


## 2026-12-12 主线正式验收与收口

[PR #49](https://github.com/bruceblink/personal-agent-platform/pull/49) 固定 Loopback 网络拓扑与单播策略路由核验子切片已验收关闭。main `341c423a128c1e8b539dc1bb470f0d54c6a8421d`，[Rust CI 48906998587](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998587) Linux Workspace249+parser3、macOS/Windows各144、原协议10项及既有特权探针；[Desktop CI 48906998475](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998475) 两平台各27、Linux native/WAL/X11/fixture bytes 均通过。[真实网络 job150412391929](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998587/job/150412391929) 实际核验私有 PID1/降权独占子进程网络范围、IPv4-only、IPv4/IPv6 单播策略、非法接口/地址/路由/组播路由拒绝及恢复、合成 TCP 与外部 netns 身份不变。该结果仅为受控时点观察，不证明持续网络隔离、任意 socket family/继承 socket 安全或完整进程树回收。

- 合并前 PR CI [Rust 48877483144](https://github.com/bruceblink/personal-agent-platform/actions/runs/48877483144) 与 [Desktop 48877483102](https://github.com/bruceblink/personal-agent-platform/actions/runs/48877483102) 全部适用作业通过；最终普通复审 6306731114，自动 Code Review 对精确 head 无发现，审查线程全部解决。旧 Security Review 非当前 head、非强制门禁，不计作新验收；PR 的两项 main-only 作业 skipped 不计通过。
- 受测 tree `23de7a11e1bc6b170704b38e35b7ca51c2402cd5` 与合并 main tree 完全一致；92个工程/验收 blob 与 Sprite 逐一一致。源分支已删除。[合并回执](https://github.com/bruceblink/personal-agent-platform/pull/49#issuecomment-7640222584)。
- main Rust 5/5、Desktop 2/2。实际日志核验 Linux root249（其中网络13）+parser3、macOS/Windows root各144、独立 Desktop两平台各27；既有固定协议 [job150412391446](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998587/job/150412391446) 10/10；[Linux Desktop job150412391302](https://github.com/bruceblink/personal-agent-platform/actions/runs/48906998475/job/150412391302) 原生 D1/D2/D3、WAL、X11 与 fixture bytes 不变通过。
- 实际特权 job150412391929 同时保留原 namespace/profile/stdio/root scope/合成挂载/冻结安装树门禁，新增下列实际标记：

```text
PAP_OWNED_LOOPBACK_SCOPE=PASS pid1=true private_namespace=true owned_child_profile=true stdio_verified=true direct_child_reaped=true
PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=false
PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=true
PAP_LOOPBACK_MULTICAST_ROUTE=PASS explicit_multicast_rejected=true recovery_verified=true
PAP_LOOPBACK_POLICY_RULES=PASS ipv4_extra_rejected=true ipv6_extra_rejected=true recovery_verified=true
PAP_LOOPBACK_TCP_FIXTURE=PASS
PAP_OUTER_NETNS_UNCHANGED=PASS
```

- 关闭本子切片，不开放生产 Harness 执行。下一切片为受控最小执行入口，仍需可信 Launcher、独占 supervisor、持续网络/FD 安全、aggregate 资源限制与协议 driver；S4-C/D、S5/D4 原依赖不变。
