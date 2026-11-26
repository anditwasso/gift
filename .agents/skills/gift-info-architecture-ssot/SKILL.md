---
name: gift-info-architecture-ssot
description: 指导本地 AI 编程代理在 Gift 单体仓库中维护正交四层信息架构、单一归属概念矩阵、自动化 SSOT 投影纪律、四阶段闭环研发管线及核心意图与边界帕累托决策协议。凡涉及重组文档目录、核查概念唯一归属、归档已取代 ADR、生成自动化投影快照、裁决边缘设计边界或推进规范-证明-实现-证伪闭环时，必须加载本技能。
---

# Gift 正交信息架构、单一归属与四阶段闭环规范

本技能规定 Gift 单体仓库的信息架构分层、概念单一归属（Single-Owner SSOT）、自动化投影纪律、四阶段闭环研发流程及核心意图与边界帕累托决策协议。文中「必须」「严禁」「应当」按 RFC 2119 解释。

## 1. 正交四层信息架构

全仓文档严格按职责正交划分为四层，并服从自顶向下的单向权威链（机器可执行真相源 `Cargo.toml` / `docs/spec/ref/` / `contracts/` / `proofs/lean4/` > `docs/spec/` 与 `docs/adr/` > `docs/architecture/` > `docs/generated/`）：

| 层次 | 路径 | 职责边界与强制约束 |
| :--- | :--- | :--- |
| **Layer 1：唯一规范真相源** | `docs/spec/`（含机读契约 `docs/spec/ref/`） | 全仓唯一的规范性真相源（Sole SSOT）；集中定义语言文法、语义、类型系统、证明矩阵与冻结数值。规范文档须使用连续阿拉伯数字二级标题（`## 1.`..`## N.`）并以 `## 知识图谱关联边` 收尾。 |
| **Layer 2：架构决策演进层** | `docs/adr/`（现行）与 `docs/adr/superseded/`（历史） | `docs/adr/` 仅保留现行生效裁决与谱系索引 `ADR_LINEAGE_MASTER.md`；已被后续裁决取代的 ADR 必须迁入 `docs/adr/superseded/` 并在 frontmatter 标明取代关系，保持只读，禁止与现行规范混置。 |
| **Layer 3：纯工程架构蓝图层** | `docs/architecture/` | 仅阐述单主干编译器管线、工作区拓扑与子系统工程协作（`ARCHITECTURE_STANDARD.md`、`SINGLE_SPINE_COMPILER_SPEC.md`）；**严禁复制 `docs/spec/` 中的任何规范主表或易失数值（0 重复规范表）**，一律通过相对路径引用。 |
| **Layer 4：100% 机生投影层** | `docs/generated/` | 完全由确定性脚本自动生成的只读投影（含 `SSOT_METRICS_SNAPSHOT.md`、`engineering_manifest.json` 及 ISO 42010 视图），标记 `linguist-generated=true`；严禁人工编辑，可随时销毁重建，严禁被上层规范反向依赖。 |

## 2. 单一归属概念矩阵（Single-Owner Concept Matrix）

全仓每个概念定义、注册表、指标台账与主表**仅允许存在唯一权威归属文件**；其余任何文档（含架构蓝图、指南、ADR 与 README）引用时必须链接至归属文件，严禁镜像复制整表或硬编码易失计数：

| 概念 / 主表 | 唯一权威归属文件 |
| :--- | :--- |
| 11-Crate 工作区成员与无环 DAG 边界 | `Cargo.toml`、`BOUNDARY_MANIFEST.json` |
| 全局宪法参数与冻结数值总表 | `docs/spec/00_CONSTITUTION_AND_NUMBERS.md` |
| 机器可读文法、词法、AST、标准库与诊断契约 | `docs/spec/ref/`（`grammar.ebnf`、`tokens.json`、`ast.schema.json`、`stdlib.sig`、`error_codes.json`） |
| 词法规则与物理格式规范 | `docs/spec/M1_LEXER_PHYSICAL.md` |
| 表层文法、无损 CST 与格式化规范 | `docs/spec/M2_SYNTAX_CST_FMT.md` |
| 作用域、模块解析与版次演进规范 | `docs/spec/M3_SCOPE_MODULE_EDITION.md` |
| 核心语义、类型检查与证明契约 | `docs/spec/M4_SEMANTICS_TYPES_PROOFS.md` |
| CLI/LSP 工具链与 LLM 评估指标主表 | `docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md` |
| 16 单元证明矩阵与 30 项理论主表 | `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md` |
| 架构裁决全谱系与取代关系 | `docs/adr/ADR_LINEAGE_MASTER.md` |
| 单主干编译器与工程拓扑蓝图 | `docs/architecture/ARCHITECTURE_STANDARD.md`、`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md` |
| Lean 4 定理索引与全仓 SSOT 指标快照 | `proofs/THEOREM_INDEX.md`、`docs/generated/SSOT_METRICS_SNAPSHOT.md`（仅限脚本生成） |

## 3. 自动化投影纪律

- **唯一投影入口**：统一使用 `scripts/gen_ssot_projections.py` 从机器可执行源码与规范真相源确定性生成两类核心投影：
  - `proofs/THEOREM_INDEX.md`：扫描 `proofs/lean4/` 生成按领域分组的定理与模块索引；
  - `docs/generated/SSOT_METRICS_SNAPSHOT.md`：汇总工作区 crate 拓扑、规范契约、ADR 谱系与证明覆盖率的只读指标快照。
- **零手工编辑红线**：严禁手工修改 `proofs/THEOREM_INDEX.md`、`docs/generated/SSOT_METRICS_SNAPSHOT.md` 或 `docs/generated/` 下任何机生产物；任何定理、规范、ADR 或工作区变更必须在同一原子提交中重新执行投影脚本。
- **确定性与防漂移校验**：投影脚本须保持纯标准库、稳定排序与无非确定性时间戳漂移；每次刷新后必须运行静态门禁核验零断链、零重复主表、零本机路径泄露与学术中文规范合规。

```bash
python3 scripts/gen_ssot_projections.py
python3 scripts/check_ssot.py
```

## 4. 四阶段闭环研发管线

任何语言特性、编译器子系统或安全不变量的演进，必须严格按以下四阶段闭环推进，禁止跳过前置阶段直接编码或宣称闭环：

1. **Stage 1 — 目标函数与约束形式化（Objective Function & Constraints）**：从第一性原理明确人类意图控制目标函数、硬性安全与物理边界（可判定性、TCB 上限、内存与时延预算）及被否决备选方案，冻结于 `docs/spec/` 与 `docs/adr/`。
2. **Stage 2 — Lean 4 机械化证明（Mechanized Lean 4 Proof）**：在 `proofs/lean4/`（Lean 4.36.0，`autoImplicit = false`、`warningAsError = true`）中完成核心性质的机械化证明，严格满足零 `sorry`、零 `admit`、零 `unsafe` 与零自定义 `axiom`（允许白名单仅限 `propext`、`Classical.choice`、`Quot.sound`）。
3. **Stage 3 — Rust 实现与自动生成 SSOT（Rust Implementation & Auto-Generated SSOT）**：在 11-crate Rust 2024 单仓中按 `#![forbid(unsafe_code)]` 与 100% `@spec(...)` 追溯头完成实现，同步更新 `docs/spec/ref/` 机读契约，并执行 `scripts/gen_ssot_projections.py` 与 `scripts/check_ssot.py` 闭合文档与投影。
4. **Stage 4 — 经验可证伪验证（Empirical Falsification）**：通过三类独立实证通道主动尝试证伪实现假设——
   - **自举一致性验证（Self-Hosting）**：基于 `tests/conformance/crucible/` 校验前端文法、类型与代码生成的自举一致性；
   - **确定性仿真测试（DST）**：通过确定性随机种子回放、故障注入与守恒断言检验运行时及分布式状态迁移；
   - **Gift-Eval-50 基准评测（Gift-Eval-50）**：在 50 项标准化任务集上量化检验表层语法表达力、一次性编译通过率与诊断自愈闭环。
   - **反例回流约束**：Stage 4 暴露的任何反例或退化必须回流至 Stage 1 修正约束或在 Stage 2 补全形式化定理，不得仅以局部补丁掩盖根因。

## 5. 核心意图与边界帕累托决策协议（Core-Intent vs Edge-Pareto-Boundary Decision Protocol）

在 Stage 1 冻结规范边界与裁决架构争议时，必须严格区分**核心人类意图硬约束**与**边缘边界模糊项**，禁止将二者混入同一线性加权评分模型：

1. **第一优先级词典序硬约束（Core Human Intent = Priority-1 Lexicographic Hard Ground）**：
   - 直接表征核心人类意图的宪法原则（包括选择性控制下的最小必要人类介入、零非必要控制税、显式安全与守恒不变量边界、可判定核心与最小 TCB 分离）构成词典序第一优先级硬底座。
   - 任何候选方案只要违背核心意图硬约束，无论其在局部便利性、模型预训练先验契合度或短期实现成本上带来何种收益，必须直接否决，严禁通过次级指标补偿。
2. **边缘边界模糊项界定（Edge Ambiguities，如 `EB-1`–`EB-3`）**：
   - 仅当多个候选方案均严格满足第一优先级核心意图硬约束，且争议位于核心语义与工程外围之间的边缘接口或归属区间（例如 `EB-1`–`EB-3` 类边界模糊项）时，方可进入帕累托边界权衡流程。
3. **冻结前显式帕累托权衡分析（Explicit Pareto Trade-off Analysis）**：
   - 在冻结任何边缘边界前，必须建立显式多目标帕累托权衡分析，重点对比**摊销 KL 税（Amortized KL Tax）**与**永久结构税（Permanent Structural Tax）**：
     - **摊销 KL 税**：一次性或随生态演进逐步衰减的分布偏移成本（如模型提示适应、少量语料迁移或工具链文档引导成本）；
     - **永久结构税**：一旦写入表层文法或核心契约即长期不可逆累积的系统性成本（如文法熵增、非正交关键字扩张、解析器与证明内核复杂度膨胀、长期维护与审计负担）。
   - 当某项决策仅需支付有限且可摊销的 KL 税即可消除永久结构税，且满足最小描述长度（MDL）净收益与帕累托非支配条件时，应当优先拒绝引入永久结构税。
4. **边界冻结与可追溯裁决**：
   - 严禁未经显式帕累托对比即隐式冻结边缘边界；所有经该协议裁决的边界项（含 `EB-1`–`EB-3` 等编号项）必须在对应 `docs/spec/` 与 `docs/adr/` 中完整记录候选方案、耦合代价对照与否决理由，方可冻结并进入 Stage 2 机械化证明与 Stage 3 实现。

## 6. 诚实校验与零伪造门禁

- 变更完成后必须运行 `python3 scripts/check_ssot.py`，仅当全部静态门禁以退出码 `0` 通过时方可提交。
- 严格遵守零伪造验证原则：仅汇报实际执行并观察到完整退出码的命令结果；当运行环境禁止调用 `cargo` 或 `lean` 时，明确声明未执行编译器与定理证明器构建，并提供完整本地复现命令。
