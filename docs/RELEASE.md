# Personal Agent Platform — Release 规范

状态：发布治理规范；目前没有正式 Tag、GitHub Release、OCI 镜像、具备发布写权限的工作流或受验收的生产分发包。规则适用于后续每次实际版本准备及发布。现行工程版本为 0.1.0，不等同于已发布版本。

当前优先验收 Linux 服务端。若分发桌面端，当前只以 macOS 为交付目标。Windows 与 Linux 桌面端暂缓分发，保留后续计划。工程回归矩阵不等于发布平台清单，仍执行以下全部适用检查。

本规范不改变 [主线开发计划](DEVELOPMENT_PLAN.md) 的功能依赖及验收门禁，也不扩大 [AGENTS.md](../AGENTS.md) 的权限。自有代码与文档继续使用 GPL-3.0-only。不得擅自改变仓库可见性、引入发布目标、上传私密资料或注册生产凭据。

## 1. 版本与发布范围

- 统一 SemVer：MAJOR.MINOR.PATCH，可选预发布后缀（例如 0.1.0-alpha.1 或 0.1.0-rc.1）；Tag 形式为 v 加完整版本。示例不是选定的发行版本。
- 根 Cargo.toml 的 workspace.package.version、apps/desktop/Cargo.toml 与 apps/desktop/rune-du0/Cargo.toml 的 package.version、三个工作区 Cargo.lock 的所有第一方包版本，以及 README、CHANGELOG 对应发行记录必须一致。工具链及依赖变更单独审查，不用版本准备掩盖依赖升级。
- 由唯一发布责任主体选择版本和范围；没有明确范围、兼容性说明、授权或真实验收证据时禁止创建正式 Tag。
- 当前完整 MVP 未验收；若所有者批准早期开发预览，只能按已验收范围明确标注预发布及非生产用途。不得发布或宣传尚未完成的生产功能。
- CHANGELOG 的 Unreleased 在版本准备 PR 中转为选定版本的有日期候选条目，并保留新的 Unreleased；版本未实际发布前在 README、候选条目与 Release 记录注明待发布，不虚构发布日期。正式发布日期记录在实际 GitHub Release 和发布证据；版本准备日期与实际发布日期不同则明确区分。
- 已发布版本和 Tag 不覆盖、不复用。修复必须走新版本和完整门禁。

## 2. 版本准备（先提交，再验收）

唯一责任主体检查 main、在途 PR、现有 Tag/Release、发布工作流及目标，确认无并行发布者或未解决的版本准备冲突。建立独立版本准备 PR：

1. 确定版本和范围；同步根、旧桌面工作区（含 GPUI 历史演示） 和 Rune 三个工作区的 Cargo 清单与 Cargo.lock、README、CHANGELOG、开发计划、部署手册及必要发布说明。
2. 记录新增/变更/修复、安全问题、兼容性、迁移、已知限制和回滚办法。明确签名主体、预期产物、适用平台与可核查验收证据。
3. 执行正常代码审查、差异核对、版本一致性检查、相关测试；处理实质缺陷。PR 的普通 Rust CI 和 Desktop CI 必须实际完成适用检查。
4. 合并至唯一 main 后获取确切 release SHA。冻结候选；检查工作树干净、远端 main 身份与版本一致。特权作业仅在可信 main push/dispatch 上运行，不绕过现有触发和权限规则。

纯文档规则仅适用于普通开发文档变更；即使版本不变或准备提交是纯文档，也不能免除正式发布所需的同一 SHA 验收。禁止将父提交、旧成功、PR 的 synthetic merge commit、skipped 或单纯 workflow conclusion 当作正式 Tag 的完整通过证据。

## 3. 正式 Tag 前的 CI 门禁

必须确认 release SHA 是最终待标记的 main 提交。Rust CI 和 Desktop CI 均须对这个确切 SHA 实际完成；检查每个必需作业及适用的步骤，不只看总体绿标。

- Rust CI：Linux 执行一次 fmt，Linux、macOS、Windows 均执行 Clippy --all-targets（含类型检查）与 test，固定 Codex 隔离协议及 Linux 特权只读挂载/namespace/凭据/FD/root/cwd/网络等现行 probe，含已新增的实际安全回归。
- Desktop CI：Linux 执行一次 fmt，Linux/macOS 均执行 Clippy/test/build，以及 Linux 原生窗口、导航、历史快照与相关数据不变专项回归。没有实际运行的窗口平台明确记录。
- 功能、负向、权限、资源回收和持久状态的验收范围不得低于对应已关闭切片；实际产物/候选镜像的 smoke test、数据恢复、许可及安全要求按发行范围补充。
- CI 取消、失败、缺失、仍在排队或必需作业 skipped，均为阻塞。非适用项必须说明原因，不能记为成功。

现有工作流支持 main 上的 workflow_dispatch。若推送因路径过滤未触发，维护者在确认 main 未变后手动启动两个工作流，随后逐项检查返回运行的 head SHA、事件、状态、conclusion、job/step 和验收产物。以下为获授权维护者的操作示例，不表示自动执行已实现：

```sh
git fetch origin main --tags
git rev-parse origin/main
gh workflow run ci.yml --ref main
gh workflow run desktop-ci.yml --ref main
```

若在验收期间 main 前进或最终版本准备内容改变，重新确认候选 SHA，重新取得对应 CI；不得将旧结果迁移到新 SHA。记录两个工作流 run ID、各必需作业结果与安全 marker、审查结论、未验证项。

### 3.1 只读自动预检

[Release preflight](../.github/workflows/release-preflight.yml) 增加版本一致性与合成回归检查。该工作流不创建 Tag、Release 或镜像。普通纯文档变更不触发其 PR 检查；清单、锁文件、发布脚本/测试及三套工作流的相关变更触发 main push 与 PR 检查。独立桌面和发布工具变更按 AGENTS 中的触发规则避免启动无关根 CI；仅为常规开发优化，正式发布仍必须进行独立预检和完整验收。

- 根、旧桌面工作区（含 GPUI 历史演示） 与 Rune 三个工作区的第一方包版本必须一致。Rune 是唯一桌面开发目标。核对旧工作区不表示发行旧客户端；分发 Rune 仍需独立验收与授权。已知第一方包集合变化时拒绝，须同步审查门禁。README、CHANGELOG、部署手册、Release 规范保留各自现行工程版本标记。
- CHANGELOG 保留唯一 `## Unreleased`，另建 `## [版本] - YYYY-MM-DD (待发布)` 候选标题（日期为版本准备日期，不是发布日）。当前工程版本标记始终保留在 Unreleased。本预检不接受 SemVer build metadata。
- 仅在经授权、最终 main SHA 的实际 Rust CI 与 Desktop CI 完成后，使用两项确切 run ID 手动启动 Release preflight：

```sh
gh workflow run release-preflight.yml --ref main \
  -f version="$VERSION" -f rust_run_id="$RUST_RUN_ID" \
  -f desktop_run_id="$DESKTOP_RUN_ID"
```

预检拒绝旧 SHA、PR 事件、错误工作流、失败或未完成的 run、缺失/重复/跳过的必需 job/step、已存在的 Tag、运行 attempt 变化及 main 漂移。预检检查精确工作流作业集合；CI 作业或必需步骤变更时同步审查门禁。只读输出包含所检查的 SHA、版本、run ID 和 attempt。无法读取证据即拒绝。

自动预检成功只证明部分机器可检查的前置条件，不代表正式发版获授权、实际安全 marker/日志已核验、审批、签名身份、发行资产或 GitHub Release 已完成。继续执行第 4–7 节所有适用人工门禁。Tag、Release 与镜像操作仍无自动写入路径。

## 4. 产物准备与签名

默认当前无镜像或二进制发行资产；实际发版前逐项确认并登记，不适用时写明原因。任何资产仅从同一受测 SHA 构建，固定工具链与依赖，记录平台、构建命令、文件名、SHA-256、来源及构建记录。签名密钥由获授权维护者或可信发布环境管理；不得将密钥写入仓库或 CI 日志。

- 只有源码的发行：至少签名 annotated Tag，并验证可信签名身份及所指提交；自动生成的 GitHub 源码归档不冒充另行构建并签名的资产。
- 发行二进制/安装包：验收每个声明支持的平台；提供文件 SHA-256 清单、可信签名、SBOM、构建 provenance 及 GPLv3 对应源码和许可说明。验证下载所得资产与已验收字节一致，不仅检查文件名。
- OCI 镜像（仅在实现并授权后适用）：先构建候选镜像，锁定 manifest/index digest 及平台 digest，按 digest 拉取烟测，核对 OCI version/revision、SBOM、provenance；用 Cosign 或经批准的等价机制签名，验证指定可信证书身份与 issuer 或可信公钥。候选及正式标签必须解析到同一已验收 digest；不得用重新构建或 latest 漂移代替经验证候选。镜像未实现时登记 N/A，不创建空镜像或虚构签名。

如果实际产物、烟测、签名、SBOM、provenance 或许可要求失败，阻断发布；未具备可信签名身份也不得用未签名 Tag 临时代替。

## 5. 创建正式 Tag（所有前置门禁通过后）

确认发布授权、目标版本唯一、最终 main SHA、必要 CI、安全回归、候选产物验证、签名身份及 Release notes 均符合要求。复核远端不存在同名 Tag 或 Release。使用已批准的 GPG 签名身份（或经审查的等效签名机制）。以下示例要求维护者事先设置已验收完整 SHA 和选定版本的 TAG；禁止直接复制示例版本作为真实发布决策。

```sh
set -eu
: "${RELEASE_SHA:?set validated full commit SHA}"
: "${TAG:?set approved vMAJOR.MINOR.PATCH or prerelease tag}"
git fetch origin main --tags
test "$(git rev-parse origin/main)" = "$RELEASE_SHA"
test -z "$(git status --porcelain)"
remote_tag="$(git ls-remote --refs --tags origin "refs/tags/$TAG")"
test -z "$remote_tag"
# git tag -s 必须使用已经批准的签名密钥。
git tag -s "$TAG" "$RELEASE_SHA" -m "Personal Agent Platform $TAG"
git verify-tag "$TAG"
test "$(git rev-parse "$TAG^{commit}")" = "$RELEASE_SHA"
git fetch origin main --tags
test "$(git rev-parse origin/main)" = "$RELEASE_SHA"
git push origin "refs/tags/$TAG"
```

推送前按可信密钥指纹复核验证结果；推送后重新从远端读取 Tag、验证签名及解析后的 commit，必须与 RELEASE_SHA 一致。若任一检查失败，立即停止；不使用 force，不移动或删除已公开 Tag 来掩盖错误。

## 6. GitHub Release 与发布后验收

只有签名 Tag 已经存在且远端核验通过，才允许创建对应 GitHub Release。使用 Tag 作为唯一版本身份，明确预发布标记、变更日志、适用环境、限制、迁移、回滚和资产。以 draft 创建记录，核对全部资产、校验、签名、SBOM 与 provenance 后，再发布；禁止依赖 GitHub Release 隐式创建 Tag。

```sh
gh release create "$TAG" --verify-tag --draft --title "Personal Agent Platform $TAG" --notes-file release-notes.md
```

预发布应额外传入 --prerelease；release-notes.md 为经审查的实际候选说明，不是仓库现有文件。需要时上传经验证的资产，不使用覆盖选项。正式发布前验证 draft 与 Tag 对应及全部资产；获授权后解除 draft。

```sh
gh release edit "$TAG" --draft=false
gh release view "$TAG" --json tagName,url,isDraft,isPrerelease,publishedAt,assets
```

发布后重新核验远端签名 Tag、Release 的 tagName/draft/prerelease 状态、资产下载字节与签名，以及适用的正式镜像 digest、签名和 attestations；验证失败不得报告发布完成。记录 GitHub Release URL 和实际发布时间。

## 7. 失败处置与审计

- Tag 前失败：不创建 Tag/Release，不晋升镜像，保留失败证据并修复后重新验收。
- Tag 后失败：暂停 Release 发布及镜像晋升；保留审计证据，不移动已发布 Tag、不覆盖产物；记录撤回或修复策略并使用新版本。若 Release 已公开但有风险，按获授权事故流程公告并处置，不悄悄替换。
- 发布成功需同时满足：版本一致、main SHA 和 CI、普通审查与专项验收、可信签名 Tag、适用资产/镜像验证、GitHub Release、发布后复核。当前仅引入只读预检，不提供自动发布流水线；以上为强制人工门禁，仍须审查实际证据。具备写权限的发布自动化须经独立审查与实际 CI 验收，不能假定本规范已完全由程序强制执行。

每次发行记录完整版本、批准范围、版本准备 PR、release SHA、CI run/job ID、签名类型/身份及验证结果、Tag 解析结果、资产摘要、镜像 digest/签名（如适用）、Release URL/时间、失败/未运行/N/A 项和回滚说明。无证据不得标记通过。
