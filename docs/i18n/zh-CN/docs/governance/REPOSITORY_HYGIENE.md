> **语言**: [English](../../../../governance/REPOSITORY_HYGIENE.md) | **简体中文**

# 仓库卫生收尾记录

仓库最初从 `sec-platform/sec` 原地重命名为 `sec-platform/gift`，随后通过组织改名迁移至 [`anditwasso/gift`](https://github.com/anditwasso/gift)，保留 GitHub ID `1216913442`。仓库现为公开状态，默认分支为 `main`，并配置了 `programming-language`、`systems-programming`、`compiler`、`formal-verification`、`design-by-contract`、`code-generation`、`webassembly`、`rust` Topics 与 `good first issue` 标签。[GOVERNANCE.md](../../../../../GOVERNANCE.md) 定义本记录所适用的政策。

## 保留的 Git 引用

| 引用 | 对象 ID | 提交 ID | 证据 |
| --- | --- | --- | --- |
| `refs/tags/archive/dedupe-failure-inspection-tests-139666fe` | `befb7a6fa53bb877574cc36aa3d951bb9824a805` | `139666fef3aeb18fcf6b50128298e43cdf98fa91` | 已关闭的 [PR #867](https://github.com/sec-platform/gift/pull/867) 与退役分支末端 |
| `refs/tags/archive/local-drafts-20261105` | `97fa017a61f1e86ad7d3ddcbd38ef76fcd8c85b1` | `31dea933bfa6452847b0ecd83ec5d7f69df9a37d` | 保留的本地 SEC 草稿 |
| `refs/tags/archive/research-gift-unified-77f4dccc` | `7c3f8f71c8ac98f6b06ac9817a1ccd802f187f47` | `7c3f8f71c8ac98f6b06ac9817a1ccd802f187f47` | 保留的研究历史 |
| `refs/tags/archive/sec-main-c1fb3e99` | `f90b6e71408027ac85299392f00d56ddf9e17e38` | `c1fb3e99d004c8c5ac7fd1dc89e9f4f335ba29a3` | 截至 [PR #903](https://github.com/sec-platform/gift/pull/903) 的原 SEC 默认主线 |
| `refs/tags/archive/v0.1-14crate` *（归档引用）* | `a85868f5e66290182e3c0b6a76ddd48cce5a5222` | *（归档前代提交；见 Git 引用）* | 保留的前代工作区 |
| `refs/tags/v0.2.0` | `83d859634573298a1afdf3d3450105dd41b2cd8d` | `570196f5f4e85eef35631dec85c9cdad4d666389` | 历史版本标签；无对应 GitHub Release |

在冻结基线 `570196f5` 时，远端共有 6 个分支、4 个标签以及从这些引用可达的 1,607 个唯一提交。原 SEC 主分支经独立恢复包含 281 个提交。在比对精确远端末端并确认无开放 PR 依赖后，退役了 3 个分支。完成上述操作后，3 个分支与 6 个标签共覆盖 1,887 个唯一提交。保留的 3 个分支为 `main` 以及 Cargo 和 Actions 依赖更新分支；实现提交与新建拉取请求分支另行计数。

## Issue 与 PR 处置记录

全部 17 个遗留开放 Issue 均已对照[活跃 Gift 基线](https://github.com/sec-platform/gift/tree/570196f5f4e85eef35631dec85c9cdad4d666389)与归档 SEC 主线完成评估，并逐一附带理由以 `not planned` 关闭。这些 Issue 涉及的旧 TypeScript SEC 入口均不在当前 Gift 实现范围内，且评审未发现需要后续新建 Issue 跟进的现行缺陷。

| Issue | 归档范围 |
| --- | --- |
| [#244](https://github.com/sec-platform/gift/issues/244) | GitHub 协作提供方与授权准入。 |
| [#288](https://github.com/sec-platform/gift/issues/288) | `applyEngineeringOperations` 与 `sec.yaml` Plan 写入器。 |
| [#291](https://github.com/sec-platform/gift/issues/291) | TypeScript 规范数据内核及其 JavaScript 对象契约。 |
| [#292](https://github.com/sec-platform/gift/issues/292) | 不透明模块暂存与 SEC 连接点生命周期。 |
| [#293](https://github.com/sec-platform/gift/issues/293) | `validateEngineeringIR` 断言与证据契约。 |
| [#294](https://github.com/sec-platform/gift/issues/294) | 多源清单注册表与资源解析器。 |
| [#296](https://github.com/sec-platform/gift/issues/296) | `loadWorkspaceEngineeringIRBuildInput` 与物理快照获取。 |
| [#297](https://github.com/sec-platform/gift/issues/297) | SEC Plan 策略输入与 `validatePolicyReport`。 |
| [#299](https://github.com/sec-platform/gift/issues/299) | 继 PR #859 部分修复后的 SEC 清单提供方绑定。 |
| [#300](https://github.com/sec-platform/gift/issues/300) | `composeProject` 工作区生成事务。 |
| [#303](https://github.com/sec-platform/gift/issues/303) | `initializePreparedWorkspace` CLI 事务。 |
| [#304](https://github.com/sec-platform/gift/issues/304) | `runCli` 与 `reportCliFailure` 传输契约。 |
| [#306](https://github.com/sec-platform/gift/issues/306) | `normalizeSemanticContract` 模式与场景契约。 |
| [#493](https://github.com/sec-platform/gift/issues/493) | `lockProject` 与 `Lock.passStatus` 管线。 |
| [#835](https://github.com/sec-platform/gift/issues/835) | SEC 工作树收尾适配器。PR #860 在旧主线上部分解决了该问题，剩余端到端验证保留于该历史记录。 |
| [#836](https://github.com/sec-platform/gift/issues/836) | SEC TypeScript 写租约适配器及其观测契约。 |
| [#837](https://github.com/sec-platform/gift/issues/837) | SEC 工作包执行契约与激活夹具。 |

- [PR #905](https://github.com/sec-platform/gift/pull/905) 在确认其 Bun 文件已从 Gift `main` 移除后关闭，并删除了对应分支。
- [PR #906](https://github.com/sec-platform/gift/pull/906) 更新了 Actions：治理变更采纳了保留的 Action 更新、锁定了缓存 SHA，并移除了已退役的发布 Action。
- [PR #907](https://github.com/sec-platform/gift/pull/907) 提出了九项超出声明兼容范围的 Rust 依赖更新。其头部提交 `567f934980977e144775cb0bf8af535db27aea4b` 在 Cargo 1.100.0 下执行 `cargo check --workspace --locked` 失败，因为 `gift-ops-core` 无法解析 `toml::from_str` 或 `toml::to_string_pretty`；拟议的锁文件还引入了 28 个外部 crate 名称。对同一批九个包执行 Cargo 演练确认在现行清单范围内无可更新项，该批次已被否决。

Cargo Dependabot 在[其配置](../../../../../.github/dependabot.yml)中使用 `lockfile-only`。清单文件始终是兼容版本的唯一权威。任何需要调整清单版本范围或特性的变更（包括需要超出当前版本范围的安全公告修复），均须通过维护者 PR，并经过精确头部提交 CI 与依赖边界评审。

基线盘点包含 204 个 Issue、703 个 PR、2,025 条讨论评论、586 条评审、1,071 个评审线程、1,318 条行内评审评论以及 0 条提交评论。收尾阶段为全部 17 个遗留 Issue 与 PR #905 各添加了一条结案评论；在核查历史挂载与当前消费者后移除了 6 个未使用的 GitHub 标签，保留 14 个标签。所有历史讨论与评审内容均保持可查阅状态。

## 发布流程

<a id="release-procedure"></a>

1. 将仓库变量 `GIFT_RELEASE_ALLOWED_SIGNERS` 设置为 Git allowed-signers 格式的授权 SSH 公钥（包含主体 `gift-release`），并配置 Git 使用该密钥签署 SSH 签名附注标签；私钥仅保留在维护者的签名设备上。
2. 合并版本变更并等待主 CI 工作流在待打标提交上通过，然后推送稳定版本标签。Release Gift 在构建前会校验签名、工作区版本、`main` 祖先关系与精确 CI 结果。手动触发（manual dispatch）仅构建用于测试的只读候选包；正式发布仅接受标签触发成功运行的产物。
3. 使用具备仓库管理权限的已认证 GitHub CLI，运行 `python -B scripts/gift_release.py publish <tag> <run-id> --key <local-ssh-signing-key>`。该命令下载精确候选包、校验清单与构建记录、在本地签署清单、核验完整远端草稿并在发布前检查发布不可变性。若草稿已存在，命令会续传缺失文件并校验全部远端资产；对已发布的不可变版本重新运行该命令可执行复核。
4. 在授权 GitHub CLI 会话中运行 `scripts/install.sh` 或 `scripts/install.ps1`。安装器默认解析最新发布版本，对照不可变发布核验资产，并在解压前校验归档摘要。

GitHub Release 不可变性已启用并回读确认。`v0.2.0` 仍保持仅标签状态。维护者对发布资产记录签名；GitHub 私有 Actions 构建证明（attestation）需要符合条件的套餐计划。

可复现性证据记录源码修订版、锁定依赖、工具链、宿主、目标、特性、构建配置与可观测环境。对于归档包，记录条目顺序、路径、时间戳与权限模式的规范化方式。按摘要比对独立构建输出，并在分发边界验证回读。签名、校验和核验与独立重建一致性回答的是彼此独立的问题。[可复现性义务](../../../../../OPEN_GAPS.md#historical-obligation-routing)

## 公开发现与发布验收

<a id="public-discovery-and-release-acceptance"></a>

公开上线、仓库身份变更或发布改变用户发现和获取 Gift 的方式时，记录受影响的入口，对实际公开部署或发布逐项验收。在仓库描述和网站入口中把产品名和类别写在一起，使用 **Gift programming language**。从相应服务回读当前状态，并记录所用的修订版、发布标签或公开 URL。

| 入口 | 验收证据 |
| --- | --- |
| GitHub 搜索与主页 | 回读公开描述、官网地址与 Topics。Topics 应描述已发布的语言、编译器、验证器与支持的目标。退出登录查看组织主页，沿链接进入 Gift，并核对仓库分享预览。 |
| 网站与搜索 | 访问规范的 HTTPS 首页、文档、快速入门、示例与 Playground。核对渲染后的标题、描述、抓取权限、站点地图、分享元数据、重定向和译文的语言关联。通过公开 URL 或搜索引擎检查工具验证发现入口。 |
| 首次成功使用 | 以新用户身份沿 README 和网站操作。核实浏览器中的示例实际运行 WASM，并在每个宣称支持的宿主和目标上验证安装入口。公开下载和需要登录的安装流程分别验证。 |
| 宣传声明的证据 | 用同一构建或部署复现宣传中承诺的成功和拒绝路径。演示证书绑定时，原始源码通过验证，修改后的源码使用原证书时被拒绝。各项证明的范围以[信任边界](../../../../../TRUST_BOUNDARY.md)为准。 |
| 版本与分发 | 执行签名[发布流程](#release-procedure)，核对不可变发布页、发行说明、资产、校验和与下载路径。保留既有历史标签的可访问性。对宣传中的包或编辑器扩展，核对发布者、版本、安装路径及回到官方项目的链接。 |
| 参与与公告 | 核对支持入口、Issue 表单和贡献入口。把 `good first issue` 用于范围和验收明确的实际任务。公告、社区收录和演示都指向读者可以立即使用的入口。 |
| 后续验证 | 在有相应数据时，分别观察搜索曝光、引荐流量、演示成功运行、资产下载及可复现报告。调整文案、分发或入门流程前，先记录已经观测到的流失环节。 |

### GitHub 命名空间变更

<a id="github-namespace-changes"></a>

更改组织或仓库命名空间之前，盘点当前仓库 ID、组织下的仓库、规范网站地址，以及安装器、编辑器包、文档、Git 远端、工作流、集成、包注册表和组织提及使用的地址。记录新旧入口的对应关系及各自的修改责任。历史链接应继续可追溯至原始记录。

变更后回读仓库 ID 和新的组织及仓库名。使用新命名空间验证公开网页、Git 端点、网站、安装器默认值、最新发布与资产链接及相关集成。凡承诺公开访问的入口，都以未登录身份验证。更新规范链接期间，GitHub 仓库重定向有助于现有访客继续访问。旧组织主页、组织级 API 路由和团队提及需要各自核对。[GitHub 组织改名规则](https://docs.github.com/en/organizations/managing-organization-settings/renaming-an-organization)

## Actions 清单

GitHub 已接受退役全部 131 个旧仓库自定义工作流，但仍保留三个由 GitHub 托管的条目（Dependabot 更新、依赖图与默认 CodeQL），仓库工作流 API 拒绝禁用这些条目。`main` 分支上定义的三个工作流为 CI、CodeQL 与 Release。私有代码扫描返回了权限计划错误，既有 `main-code-scanning` 规则予以保留。

ARM 宿主 CI 测试命令启用了现有的 `cranelift-cross` 特性，因为其目标文件测试会演练 x86 ELF。发布构建保持默认特性集；Linux ARM 发布运行器会同时安装目标交叉编译器与 libc 开发头文件。

CI 与发布工作流通过同一 GitHub release 下载步骤安装校验和锁定的 `elan` 资产；该步骤在校验和验证前会对失败下载重试，并使用证明工作区指定的 Lean 版本。
