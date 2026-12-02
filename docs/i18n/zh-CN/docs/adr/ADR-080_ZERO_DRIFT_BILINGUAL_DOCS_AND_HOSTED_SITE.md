> **语言**: [English](../../../../../docs/adr/ADR-080_ZERO_DRIFT_BILINGUAL_DOCS_AND_HOSTED_SITE.md) | **简体中文**

# ADR-080：零漂移中英双语文档宪法与托管 VitePress 文档站架构

- **状态**：`accepted`（`v0.2.0` 基线）
- **日期**：`2026-12-03`
- **承接自**：[`ADR-077`](../../../../../docs/adr/ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md)
- **权威锚点**：[`DOCS_ARCHITECTURE.md`](../../../../../docs/governance/DOCS_ARCHITECTURE.md) · [`GLOSSARY.toml`](../../../../../docs/i18n/GLOSSARY.toml) · [`website/.vitepress/config.mts`](../../../../../website/.vitepress/config.mts) · [`website/scripts/prepare_site.py`](../../../../../website/scripts/prepare_site.py) · [`.github/workflows/pages.yml`](../../../../../.github/workflows/pages.yml)

## 1. 背景与动机

早期仓库卫生规则曾强制实施纯英文单语文档限制，以避免临时拼凑、缺乏维护的译本与中英混杂的规范文档。该限制在原型期有效防止了文档碎片化，但对于面向全球工程社区的系统编程语言带来了两项实际工程障碍：

1. **可读性与协作门槛**：中文开发者、审计者与贡献者缺乏与规范英文技术标准、治理宪章及架构决策记录（ADR）保持结构同步的权威简体中文（`zh-CN`）参考文档。
2. **静态托管与交互发现缺口**：直接在 GitHub 浏览上百份 Markdown 规范文档缺乏本地全文检索、统一 Diátaxis 导航、暗黑/亮色主题切换以及一键直达浏览器端 WebAssembly（`playground/gift_wasm_client_bg.wasm`）在线演练场的入口。

与此同时，单纯依靠人工维护译本或复制双份文档目录必然导致标题层级、代码块、线协议标签与链接漂移。Gift 需要一套由机械化 CI 门禁强制保障的零漂移双语文档体系，并与零双份维护的静态文档站无缝耦合。

## 2. 架构决策

### 2.1 正式废止纯英文单语限制与规范双语拓扑

正式废止早期纯英文单语文档限制，确立**单一规范权威、零漂移中英双语架构**：

1. **规范英文源文档（Normative）**：仓库根宪章、`spec/**/*.md` 以及 `docs/**/*.md`（不含 `docs/i18n/**`）继续作为唯一规范性事实源，采用纯英文撰写（正文与注释**零** CJK 字符；仅允许顶部语言切换链接标签 `[简体中文](...)`）。
2. **100% 同构简体中文镜像（`zh-CN`）**：每份受控英文 Markdown 文档在 `docs/i18n/zh-CN/<relpath>` 下维护严格同构的简体中文镜像（仓库根目录的 `README.zh-CN.md` 镜像 `README.md`）。所有镜像文档原样保留标题层级、围栏代码块数量、LaTeX 数学公式、表格结构、线协议标签（`GFC1`、`GFC3`、`GFI1`、`GFTSPAN1`、`GFTREC01`、`GFCBOR1`、`GSP2`）、诊断码前缀及 crate/符号名称，并明确声明一切规范性定义以英文原件为准。

### 2.2 机械化零漂移门禁

零漂移约束由四项确定性、失败关闭的 CI 门禁工件强制执行，而非依赖人工自觉：

| 门禁工件 | 职责 | 失败关闭强制规则 |
| :--- | :--- | :--- |
| **`docs/i18n/I18N_LOCK.json`** | 双哈希同步锁文件 | 为每对镜像文档锁定精确的 `(en_sha256, zh_sha256)` 摘要对；修改英文源文档而未同步更新对应 `zh-CN` 镜像与锁文件将触发 CI 失败。 |
| **`docs/i18n/GLOSSARY.toml`** | 规范双语术语宪法 | 锁定不可翻译词元（21 关键字、线协议格式、证明层级 `T0`–`L3`、诊断码前缀、crate 名称）以及标准 EN ↔ `zh-CN` 架构术语映射。 |
| **`scripts/check_i18n_sync.py`** | 结构、链接、CJK 与锁文件门禁 | 校验规范英文文件零 CJK 泄漏、中英标题与代码块数量严格一致、不同目录深度下的相对链接全部有效，以及 `I18N_LOCK.json` 哈希完整一致。 |
| **`scripts/check_doc_codeblocks.py`** | 文档可执行代码块门禁 | 提取文档中的 `gift` 围栏代码示例并实跑 `giftc check`，确保文档示例语法与冻结的 21 词解析器及类型检查器零漂移。 |

### 2.3 零双份维护的静态文档站与 Wasm Playground

在不向 Git 提交第二份 Markdown 副本的前提下发布可检索双语文档站：

1. **构建期静态投影器（`website/scripts/prepare_site.py`）**：构建时将仓库根 `README.md` 与根宪章、`docs/`（排除 `docs/i18n/`）及 `spec/` 确定性投影至 `website/src/`（英文根路径），将 `README.zh-CN.md` 与 `docs/i18n/zh-CN/` 投影至 `website/src/zh-CN/`，并将现成 `playground/`（`index.html`、`app.js`、`presets.json`、`gift_wasm_client_bg.wasm`）完整复制到 `website/src/public/playground/`。`website/src/` 严格作为临时构建产物，绝不纳入版本控制。
2. **VitePress 站点配置（`website/.vitepress/config.mts`）**：内置离线本地全文检索（`provider: 'local'`，含中英文界面文案）、中英双语切换（`root` + `zh-CN`）、Diátaxis 侧边栏、暗黑/亮色主题切换，以及顶部导航 **Live Playground** 直达 `/playground/index.html`。
3. **GitHub Pages 自动部署（`.github/workflows/pages.yml`）**：在 `main` 分支文档/Playground 变更或手动触发 `workflow_dispatch` 时，自动执行 `prepare_site.py` 与 `npm run docs:build`，并通过官方 Actions（`actions/configure-pages@v5`、`actions/upload-pages-artifact@v3`、`actions/deploy-pages@v4`）发布 `website/.vitepress/dist`。

## 3. 影响与权衡

- **收益**：全球开发者同时获得结构同步的完整 `zh-CN` 文档、支持本地全文检索的托管站点以及浏览器端 Wasm 演练场，且仓库内零双份文档源维护成本。
- **权衡**：修改规范英文文档的 Pull Request 必须在同一次变更集中同步更新对应 `zh-CN` 镜像并刷新 `docs/i18n/I18N_LOCK.json`。
- **信任边界保持不变**：`website/` 与 `docs/i18n/` 与 Wall 1 编译 crate 及零依赖 Wall-2 TCB（`crates/gift-tcb-core`、`tcb/*`、`bin/gift-verifier`）保持完全物理隔离。
