---
name: gift-ssot-docs
description: 在 Gift 单仓中编写、修订或重构 Thin 3-View 12 域主权文档体系（docs/DOMAIN_OWNERSHIP.toml）、TRUST_BOUNDARY.md、OPEN_GAPS.md、规范文档（docs/spec/，含 CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md）、治理合规矩阵（docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md，覆盖 WS-01..WS-43）、架构决策记录（docs/adr/，含 ADR-072/ADR-074）、演进提案（RFC）及唯一机读契约 Schema（docs/spec/ref/diagnostics.json 等）时强制加载本技能。严禁用于跨语言存量仓库迁移、修改 Rust 编译器代码、编写原生 Gift 代码、编写 Lean 4 定理证明或执行发版 ZIP 打包。
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout. Do not invoke cargo, rustc, lean, or lake.
---

# Gift Thin 3-View 12 域 SSOT、ADR/RFC 与文档零漂移规范

本技能统一治理 Gift 单体仓库的 **Thin 3-View 12 域主权体系（`docs/DOMAIN_OWNERSHIP.toml`）**、`TRUST_BOUNDARY.md`、`OPEN_GAPS.md`、唯一诊断注册表 `docs/spec/ref/diagnostics.json`、四阶段闭环工程工作流规范（`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`）、43 项国际与工程标准合规矩阵（`WS-01..WS-43`，`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`）、**10-Pillar 宪法与 `L1`–`L7` 代码布局/永恒语义命名律**（[`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节；`scripts/check_ssot.py` `28/28`，含 `Check 25` `11/11` 零 panic crate 与 `Check 27–28`）、ADR/RFC 生命周期（含 `ADR-072`/`ADR-074`）及核心指标同步（Lean 4 `-35.6%` 精简后 `1,434` 条实质定理、68 个叶模块、0 `sorry`）。文中「必须（MUST）」「严禁（MUST NOT）」「应当（SHOULD）」按 RFC 2119 解释。

## 1. 适用范围与负向排除

### 1.1 适用场景
- 维护 `docs/DOMAIN_OWNERSHIP.toml`（Thin 3-View 12 域主权登记）、`TRUST_BOUNDARY.md` 与 `OPEN_GAPS.md`。
- 新增、修订或整合 `docs/spec/` 规范文档（含 `CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`）、`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`（`WS-01..WS-43`）或 `docs/spec/ref/`、`contracts/` 机读契约（唯一诊断注册表为 `docs/spec/ref/diagnostics.json`）。
- 起草、评审或归档 `docs/adr/` 架构决策记录（含将已取代 ADR 迁入 `docs/adr/superseded/`）或编写语言/工具链 RFC 提案。
- 刷新 `docs/generated/SSOT_METRICS_SNAPSHOT.md` 与 `proofs/THEOREM_INDEX.md` 等机生投影，并核对核心状态文档间的零漂移一致性。

### 1.2 负向排除（严禁触发本技能的场景）
- **外部多语言仓库迁移、空洞分诊或影子对拍**：应使用 `gift-polyglot-migration`。
- **发版全量预检、Cargo/Lockfile/SPDX/Actions SHA 审计或双版本 ZIP 打包**：应使用 `gift-release-audit`。
- **修改 `crates/` 编译器/运行时源码或 Wall 2 验证器**：应使用 `gift-compiler-tcb`。
- **编写原生 `.gift` 领域程序或 `tests/ui/fail/` 负向固件**：应使用 `gift-author`。
- **修改或新增 `proofs/lean4/` 机械化证明**：应使用 `gift-formal-proofs`。

## 2. Thin 3-View 12 域主权与单向 SSOT 权威链

全仓文档严格服从 `docs/DOMAIN_OWNERSHIP.toml` 声明的 **Thin 3-View 12 域主权**与自顶向下的单向权威链（完整所有权映射见 `references/ssot-ownership-matrix.md`）：

1. **机器可执行真源（Truth / View 0）**：`docs/DOMAIN_OWNERSHIP.toml`、`Cargo.toml`、`BOUNDARY_MANIFEST.json`、`docs/spec/ref/`（`grammar.ebnf`、`tokens.json`、`stdlib.sig`、`diagnostics.json`、`wire_formats.schema.json`）、`contracts/`、`proofs/lean4/`。拥有最高裁决权。
2. **人工编写规范、信任边界与现行裁决（Spec & Governance / View 1）**：`TRUST_BOUNDARY.md`、`OPEN_GAPS.md`、`docs/spec/*.md`（含 `CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`）、`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`（`WS-01..WS-43`）、现行 `docs/adr/*.md`（含 `ADR-072`/`ADR-074`，已取代裁决必须迁入只读 `docs/adr/superseded/` 并在 frontmatter 标明 `superseded_by`）与 `docs/GOVERNANCE.md`。
3. **自动投影与只读派生视图（Projections & Views / View 2）**：`docs/generated/SSOT_METRICS_SNAPSHOT.md`、`proofs/THEOREM_INDEX.md`、`docs/MASTER_STATUS_TABLE.md`、`llms.txt`、`docs/.sync_lock.json` 及 `docs/generated/views/`、`docs/generated/contracts/` 下的派生图（标记 `linguist-generated=true`）。严禁手工篡改统计数字，严禁被上层反向依赖。

**核心红线**：
- **单概念唯一所有者**：每个注册表、主表与状态台账在全仓仅允许唯一权威文件（以 `docs/DOMAIN_OWNERSHIP.toml` 为准）；诊断码唯一注册表为 `docs/spec/ref/diagnostics.json`，已删除的 3 个旧诊断 JSON 与 5 个平行双语镜像严禁被引用或重建；其余文档必须用相对路径链接引用，严禁跨文档复制粘贴整表或硬编码易失计数。
- **零幻觉冻结技术锚点**：所有文档与规范必须统一对齐 `ADR-072`/`ADR-074`（P-1 `22 keywords` `16 + 4 + 2` 与 `TRAP-1..7`）、Wall 2 `{syn, sha2}` 纯 SHA-256（严禁写 `blake3`）、`GFC1 v2` 22 操作码、`GFTSPAN2`、目标派生栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，严禁写硬编码全局栈红线与任意 LOC 上限）及唯一命令 `just check` / `just verify`。
- **结构与命名纪律**：活跃路径纯 ASCII、禁止 `_V29` 等版本号后缀；规范正文二级标题必须从 `## 1.` 起连续递增，最后一个二级标题必须为 `## 知识图谱关联边` 且其后严禁追加正文。
- **公开学术单语权威规范**：根目录英文入口与法律合规文件（`README.md`、`LICENSE`、`NOTICE`、`CITATION.cff`、`.github/SECURITY.md`、`.github/CODE_OF_CONDUCT.md`）保持英文；`docs/` 下规范、ADR、架构与指南使用冷静、精确、可证伪的学术简体中文，不维护平行双语镜像文件；严禁夸张营销修辞、内部冲刺黑话、对话历史引用或本机绝对路径。

### 2.1 工程治理增量标准（`WS-39..WS-43`，纳入 `WS-01..WS-43`）

编写、修订治理矩阵、规则手册、预检说明或工程规范时，必须保持与以下五条工程硬约束一致：

- **`WS-39`（命名卫生棘轮）**：严禁在活跃代码、测试与文档路径中新增或回流版本号后缀（如 `_v24`、`_v27`、`_V29`）、时序波次/门禁前缀（如 `wave_*_cmds.rs`、`gate[0-9]+_*.rs`）及已退役仓库标识；命名卫生为单向棘轮，只进不退。
- **`WS-40`（测试分层 SLA）**：预检与测试必须按耗时与职责严格分层——默认快速静态门禁（`just check`）须控制在亚秒至 `< 1.2s` 端到端反馈，全仓完整验证统一经 `just verify` 执行，重型集成/模糊/DST 套件隔离至专项轨道。
- **`WS-41`（工作区 MSRV 一致性）**：文档与示例须引用根 `Cargo.toml` 声明的最低支持版本，并要求 `rust-toolchain.toml`、Clippy、Dev Container、CI 与 Rust-0 生成器通过 `scripts/check_ssot.py` Check 35 保持一致。
- **`WS-42`（容器单线程/低资源构建规范）**：在受限容器与低资源宿主环境中规范声明单线程/低并发构建参数（如 `CARGO_BUILD_JOBS=1`、`--test-threads=1` 配合 `just verify`）以防 OOM 与抖动；在离线智能体环境中严禁调用 `cargo`、`rustc`、`lean`、`lake`，仅允许执行带 `PYTHONDONTWRITEBYTECODE=1` 的纯 Python 离线校验。
- **`WS-43`（零垃圾测试与零表演式门禁铁律）**：严禁保留或新增无实效的表演式门禁或垃圾测试（如盲 `.is_err()`、纯 `.contains()` 或仅做形式化存在性检查却不验证语义的空壳脚本）；每条门禁与测试必须可证伪且验证真实不变量。

## 3. ADR、RFC 与边缘帕累托裁决流程

1. **新建 ADR**：必须基于 `assets/ADR-template.md`（与 `docs/adr/ADR-000_TEMPLATE.md` 对齐）填写完整 YAML frontmatter（`id`、`status`、`supersedes`/`superseded_by`、`depends_on`），并在被否决方案章节记录可复现反例。
2. **新建 RFC**：重大表层语法、标准库模块或 CLI 契约演进须先按 `assets/RFC-template.md` 提交 RFC，明确第一优先级核心意图硬约束（Core Human Intent）、第二优先级边缘帕累托权衡（摊销 KL 税 vs 永久结构税）以及与 `CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` 一致的四阶段闭环验证计划，禁止将硬约束混入线性加权打分。
3. **归档取代**：新 ADR 生效后，必须将旧 ADR 移入 `docs/adr/superseded/`，更新双方 frontmatter 与 `docs/adr/ADR_LINEAGE_MASTER.md`，禁止平行共存。

## 4. 一键同步与四文档零漂移校验门禁

修改任何规范、ADR、机读 Schema 或核心状态文档后，必须执行本技能自带的校验脚本（强制 `PYTHONDONTWRITEBYTECODE=1` 防止 `.pyc` 残留；宿主统一入口为 `just check` / `just verify`）：

```bash
# 1. 刷新投影并执行 SSOT + 核心四文档指标零漂移全量校验
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-ssot-docs/scripts/sync_and_verify_ssot.py

# 2. 仅检查模式（CI / 只读审计，不改写投影文件）
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-ssot-docs/scripts/sync_and_verify_ssot.py --check
```

脚本依次执行：
1. `scripts/gen_ssot_projections.py`（刷新或 `--check` 校验机生投影）；
2. `scripts/check_ssot.py`（`28/28` 全仓 SSOT、Thin 3-View 12 域主权、断链、DAG、`11/11` 零 panic crate `Check 25`、`L1`–`L7` 代码布局/永恒语义命名与 10-Pillar 宪法 `Check 27–28`、WS-39/41/42 命名与 MSRV/构建资源卫生门禁）；
3. **核心四文档指标一致性审计**：比对真源实测值（Lean 4 `68` 叶模块与 `1,434` 条实质定理 / `0 sorry`、正向示例数、`std` 模块数、`giftc` CLI 子命令数）与 `README.md`、`PROJECT_STATUS.md`、`docs/MASTER_STATUS_TABLE.md`、`docs/spec/00_CONSTITUTION_AND_NUMBERS.md` 中的声明数值，发现任何漂移立即以非零退出码阻断。

## 5. 随附资源索引

- **同步与零漂移校验脚本**：`scripts/sync_and_verify_ssot.py`。
- **概念唯一归属矩阵与域边界**：`references/ssot-ownership-matrix.md`。
- **标准模板**：`assets/ADR-template.md`、`assets/RFC-template.md`。

## Gotchas

- **禁止手工改写机生投影**：`docs/generated/SSOT_METRICS_SNAPSHOT.md` 与 `proofs/THEOREM_INDEX.md` 必须通过 `scripts/gen_ssot_projections.py` 自动生成，手改会在 `--check` 阶段立刻漂移失败。
- **末尾章节顺序**：规范文档最后一个二级标题必须为 `## 知识图谱关联边`，严禁在其后追加补充段落，否则触发 `check_ssot.py` 结构校验失败。
- **零孤儿可达性**：新增 `docs/` 文档（如规范、治理矩阵或 ADR）必须从 `docs/README.md` 经相对链接可达，并在 `docs/DOMAIN_OWNERSHIP.toml` 明确唯一归属，否则被孤儿文档门禁阻断。
- **防止 `.pyc` 残留（`WS-42`）**：运行任何 Python 校验脚本必须前缀 `PYTHONDONTWRITEBYTECODE=1`（或 `python3 -B`），避免污染工作树。
- **受限环境不运行编译/证明工具（`WS-42`）**：仅执行纯 Python 离线校验脚本，严禁调用 `cargo`、`rustc`、`lean`、`lake`；宿主统一验证命令为 `just check` / `just verify`。
- **拒绝表演式门禁与垃圾测试（`WS-43`）**：新增任何文档/治理检查项均须具备明确可证伪反例与真实不变量，严禁堆砌无实效的空壳门禁。
