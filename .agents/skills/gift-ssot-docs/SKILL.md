---
name: gift-ssot-docs
description: 在 Gift 单仓中编写、修订或重构规范文档（docs/spec/，含 CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md）、治理合规矩阵（docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md，覆盖 WS-01..WS-43）、架构决策记录（docs/adr/）、演进提案（RFC）、机读契约 Schema（docs/spec/ref/ 与 contracts/）及中英双语状态文档时强制加载本技能；维护正交四层单向 SSOT 权威链、概念唯一归属矩阵、53 个 CLI 命令指标、自动化投影与零漂移双语同步。严禁用于跨语言存量仓库迁移、修改 Rust 编译器代码、编写原生 Gift 代码、编写 Lean 4 定理证明或执行发版 ZIP 打包。
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout. Do not invoke cargo, rustc, lean, or lake.
---

# Gift 四层 SSOT、ADR/RFC 与双语文档零漂移规范

本技能统一治理 Gift 单体仓库的正交四层单向 SSOT 权威链、单一归属概念矩阵、四阶段闭环工程工作流规范（`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`）、43 项国际与工程标准合规矩阵（`WS-01..WS-43`，`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`）、ADR/RFC 生命周期、机读 Schema 契约及中英双语指标同步。文中「必须（MUST）」「严禁（MUST NOT）」「应当（SHOULD）」按 RFC 2119 解释。

## 1. 适用范围与负向排除

### 1.1 适用场景
- 新增、修订或整合 `docs/spec/` 规范文档（含 `CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` 四阶段闭环工作流规范）、`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`（`WS-01..WS-43`）、冻结数值总账或 `docs/spec/ref/`、`contracts/` 机读契约。
- 起草、评审或归档 `docs/adr/` 架构决策记录（含将已取代 ADR 迁入 `docs/adr/superseded/`）或编写语言/工具链 RFC 提案。
- 刷新 `docs/generated/SSOT_METRICS_SNAPSHOT.md` 与 `proofs/THEOREM_INDEX.md` 等机生投影。
- 核对并同步 `README.md`、`README.zh-CN.md`、`PROJECT_STATUS.md`、`docs/MASTER_STATUS_TABLE.md` 与 `docs/spec/00_CONSTITUTION_AND_NUMBERS.md` 之间的双语指标一致性（含 Lean 4 `1,824` 条定理与四阶段闭环 `53` 个 `giftc` CLI 命令：`spec-trace`、`evidence-gate`、`feedback-ingest`）。

### 1.2 负向排除（严禁触发本技能的场景）
- **外部多语言仓库迁移、空洞分诊或影子对拍**：应使用 `gift-polyglot-migration`。
- **发版全量预检、Cargo/Lockfile/SPDX/Actions SHA 审计或双版本 ZIP 打包**：应使用 `gift-release-audit`。
- **修改 `crates/` 编译器/运行时源码或 Wall 2 验证器**：应使用 `gift-compiler-tcb`。
- **编写原生 `.gift` 领域程序或 `tests/ui/fail/` 负向固件**：应使用 `gift-author`。
- **修改或新增 `proofs/lean4/` 机械化证明**：应使用 `gift-formal-proofs`。

## 2. 正交四层单向 SSOT 权威链与唯一归属纪律

全仓文档严格服从自顶向下的四层单向权威链（完整所有权映射见 `references/ssot-ownership-matrix.md`）：

1. **Layer 0（机器可执行真源）**：`Cargo.toml`、`BOUNDARY_MANIFEST.json`、`docs/spec/ref/`（`grammar.ebnf`、`tokens.json`、`stdlib.sig`、`diagnostics.json`、`wire_formats.schema.json`）、`contracts/`、`proofs/lean4/`。拥有最高裁决权。
2. **Layer 1（人工编写规范与现行裁决层）**：`docs/spec/*.md`（含四阶段闭环规范 `docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`）、`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`（`WS-01..WS-43`）、现行 `docs/adr/*.md`（已取代裁决必须迁入只读 `docs/adr/superseded/` 并在 frontmatter 标明 `superseded_by`）与 `docs/GOVERNANCE.md`。
3. **Layer 2（自动指标快照与状态投影层）**：`docs/generated/SSOT_METRICS_SNAPSHOT.md`、`proofs/THEOREM_INDEX.md`、`docs/MASTER_STATUS_TABLE.md`、`llms.txt`、`docs/.sync_lock.json`。严禁手工篡改统计数字。
4. **Layer 3（只读派生工程视图层）**：`docs/generated/views/`、`docs/generated/contracts/` 下的 SVG/DOT/MMD 视图，标记 `linguist-generated=true`，严禁被上层反向依赖。

**核心红线**：
- **单概念唯一所有者**：每个注册表、主表与状态台账在全仓仅允许唯一权威文件，其余文档必须用相对路径链接引用，严禁跨文档复制粘贴整表或硬编码易失计数。
- **结构与命名纪律**：活跃路径纯 ASCII、禁止 `_V29` 等版本号后缀；规范正文二级标题必须从 `## 1.` 起连续递增，最后一个二级标题必须为 `## 知识图谱关联边` 且其后严禁追加正文。
- **公开学术双语规范**：根目录英文入口与法律合规文件（`README.md`、`LICENSE`、`NOTICE`、`CITATION.cff`、`.github/SECURITY.md`、`.github/CODE_OF_CONDUCT.md`）保持英文；`docs/` 下规范、ADR、架构与指南使用冷静、精确、可证伪的学术简体中文；严禁夸张营销修辞、内部冲刺黑话、对话历史引用或本机绝对路径。

### 2.1 工程治理增量标准（`WS-39..WS-43`，纳入 `WS-01..WS-43`）

编写、修订治理矩阵、规则手册、预检说明或工程规范时，必须保持与以下五条工程硬约束一致：

- **`WS-39`（命名卫生棘轮）**：严禁在活跃代码、测试与文档路径中新增或回流版本号后缀（如 `_v24`、`_v27`、`_V29`）、时序波次/门禁前缀（如 `wave_*_cmds.rs`、`gate[0-9]+_*.rs`）及已退役仓库标识；命名卫生为单向棘轮，只进不退。
- **`WS-40`（测试分层 SLA）**：预检与测试必须按耗时与职责严格分层——默认纯 Python 核心硬门禁（`scripts/preflight.py`）须控制在亚秒至 `< 1.2s` 端到端反馈，快速单测与不变量门禁在宿主 CI 即时运行，重型集成/模糊/DST 套件隔离至专项轨道。
- **`WS-41`（MSRV 1.85 兼容铁律，禁止 `&& let`）**：文档与示例引用的 Rust 2024 实现必须严格遵守 MSRV `1.85` 语法上限，严禁出现 `if let ... && let ...`（Rust 1.88+ 才稳定）等超 MSRV 语法。
- **`WS-42`（容器单线程/低资源构建规范）**：在受限容器与低资源宿主环境中规范声明单线程/低并发构建参数（如 `CARGO_BUILD_JOBS=1`、`--test-threads=1`）以防 OOM 与抖动；在离线智能体环境中严禁调用 `cargo`、`rustc`、`lean`、`lake`，仅允许执行带 `PYTHONDONTWRITEBYTECODE=1` 的纯 Python 离线校验。
- **`WS-43`（零垃圾测试与零表演式门禁铁律）**：严禁保留或新增无实效的表演式门禁或垃圾测试（如盲 `.is_err()`、纯 `.contains()` 或仅做形式化存在性检查却不验证语义的空壳脚本）；每条门禁与测试必须可证伪且验证真实不变量，已标记弃用的历史审计必须严格隔离于默认核心硬门禁之外（仅在显式 `--all` 时运行）。

## 3. ADR、RFC 与边缘帕累托裁决流程

1. **新建 ADR**：必须基于 `assets/ADR-template.md`（与 `docs/adr/ADR-000_TEMPLATE.md` 对齐）填写完整 YAML frontmatter（`id`、`status`、`supersedes`/`superseded_by`、`depends_on`），并在被否决方案章节记录可复现反例。
2. **新建 RFC**：重大表层语法、标准库模块或 CLI 契约演进须先按 `assets/RFC-template.md` 提交 RFC，明确第一优先级核心意图硬约束（Core Human Intent）、第二优先级边缘帕累托权衡（摊销 KL 税 vs 永久结构税）以及与 `CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` 一致的四阶段闭环验证计划，禁止将硬约束混入线性加权打分。
3. **归档取代**：新 ADR 生效后，必须将旧 ADR 移入 `docs/adr/superseded/`，更新双方 frontmatter 与 `docs/adr/ADR_LINEAGE_MASTER.md`，禁止平行共存。

## 4. 一键同步与五文档零漂移校验门禁

修改任何规范、ADR、机读 Schema 或双语状态文档后，必须执行本技能自带的校验脚本（强制 `PYTHONDONTWRITEBYTECODE=1` 防止 `.pyc` 残留）：

```bash
# 1. 刷新投影并执行 SSOT + 五文档指标零漂移全量校验
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-ssot-docs/scripts/sync_and_verify_ssot.py

# 2. 仅检查模式（CI / 只读审计，不改写投影文件）
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-ssot-docs/scripts/sync_and_verify_ssot.py --check
```

脚本依次执行：
1. `scripts/gen_ssot_projections.py`（刷新或 `--check` 校验机生投影）；
2. `scripts/check_ssot.py`（17 项全仓 SSOT、断链、DAG、WS-39/41/42 命名与 MSRV/构建资源卫生门禁）；
3. **五文档跨语言指标一致性审计**：比对 Layer 0 实测值（Lean 模块数、与 `scripts/gen_ssot_projections.py` 100% 同口径的 `1,824` 条定理数、正向示例数、`std` 模块数、含 `spec-trace`/`evidence-gate`/`feedback-ingest` 在内的 53 个 `giftc` CLI 子命令数）与 `README.md`、`README.zh-CN.md`、`PROJECT_STATUS.md`、`docs/MASTER_STATUS_TABLE.md`、`docs/spec/00_CONSTITUTION_AND_NUMBERS.md` 中的声明数值，发现任何漂移立即以非零退出码阻断。

## 5. 随附资源索引

- **同步与零漂移校验脚本**：`scripts/sync_and_verify_ssot.py`。
- **概念唯一归属矩阵与四层边界**：`references/ssot-ownership-matrix.md`。
- **标准模板**：`assets/ADR-template.md`、`assets/RFC-template.md`。

## Gotchas

- **禁止手工改写 Layer 2 机生投影**：`docs/generated/SSOT_METRICS_SNAPSHOT.md` 与 `proofs/THEOREM_INDEX.md` 必须通过 `scripts/gen_ssot_projections.py` 自动生成，手改会在 `--check` 阶段立刻漂移失败。
- **末尾章节顺序**：规范文档最后一个二级标题必须为 `## 知识图谱关联边`，严禁在其后追加补充段落，否则触发 `check_ssot.py` 结构校验失败。
- **零孤儿可达性**：新增 `docs/` 文档（如规范、治理矩阵或 ADR）必须从 `docs/README.md` 经相对链接可达，否则被孤儿文档门禁阻断。
- **防止 `.pyc` 残留（`WS-42`）**：运行任何 Python 校验脚本必须前缀 `PYTHONDONTWRITEBYTECODE=1`（或 `python3 -B`），避免污染工作树。
- **受限环境不运行编译/证明工具（`WS-42`）**：仅执行纯 Python 离线校验脚本，严禁调用 `cargo`、`rustc`、`lean`、`lake`。
- **拒绝表演式门禁与垃圾测试（`WS-43`）**：新增任何文档/治理检查项均须具备明确可证伪反例与真实不变量，严禁堆砌无实效的空壳门禁。
