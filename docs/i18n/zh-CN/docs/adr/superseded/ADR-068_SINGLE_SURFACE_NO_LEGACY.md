> **语言**: [English](../../../../../adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) | **简体中文**

---
id: ADR-068
status: superseded
cell: I1,I4->O1,O3/Safety+Pareto
discipline: Compiler/Surface-Consolidation
axis: Single-Surface-No-Legacy
---

# ADR-068：单一表层终态——删除 30 关键字 legacy 与 `v27_*` 对照实现

- **状态**：`已取代（Superseded；单一表层收口与 GAP-01..03 规范层现由 ADR-072 / ADR-074 正式承接闭合）`
- **日期**：2026-11-26（2026-11-27 校准集成测试与 `v27_*` 盘点；历史指针统一指向 [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)）
- **裁决**：Gift 的**唯一表层**是原生极简正交语法（`unit` / `decide` / `port` / `bind` / `always` / `keep` / `never` / `check` / `for` / `match` / `when`，唯一 `{ ... }` 块，`=` 与 `<-` 分区）。以下三类资产**在终态必须全部不存在**：
  1. **30 关键字 legacy 表面**（`module` / `type` / `fn` / `let` / `effect` / `spec` / `design` / `use` / `pub` 等）及其解析、降级、格式化路径；
  2. **`--legacy-ir` 逃生门**（`is_legacy_ir_source` 的拒绝提示与 `cmd_check_legacy` 分支）；
  3. **`v27_*` 对照实现**（收敛期用于验证原生语义的第二套管线及辅助导出模块，终态须更名并入唯一主干命名）。

## 1. 为什么不能一次性直接删除

删除是**动作**，不是**决策**。当前实测依赖面：

| 依赖对象 | 数量 | 说明 |
| :--- | :---: | :--- |
| 领域集成测试套件 | **16** 个文件（`crates/gift-cli/tests/integration/*.rs`） | 单一 CLI 测试入口 `main.rs` 及 15 个领域集成测试模块，覆盖 CLI、DST、差分、fuzz 与一致性证据（部分用例仍覆盖兼容表面） |
| 正向示例程序 | **17** 个文件（`examples/{basics,blueprints,workspaces}/**/*.gift`） | `basics/` 8 个、`blueprints/` 6 个、`workspaces/vault_ledger/` 3 个；原历史 `examples/v1_0_*` 中的负向用例已按正负分离规则迁至 `tests/` |
| legacy 专用前端模块 | **5** 个核心模块（`crates/gift-v1-frontend/src/frontend/` 下 `error_recovering_cst.rs`、`omega_lexer.rs`、`omega_elaborator.rs`、`omega_fmt.rs`、`formatter.rs`） | 另有 `codegen/` 2 个与 `fuzzers/` 2 个历史 `omega_*` 辅助模块，仍被既有回归用例引用 |
| `v27_*` 模块文件 | **9** 个文件（全位于 `crates/gift-v1-frontend/src/`） | `frontend/` 3 个（`v27_unified_lexer.rs`、`v27_unified_cst.rs`、`v27_unified_direct_lower.rs`）、`codegen/` 4 个（`v27_interp.rs`、`v27_lean_exporter.rs`、`v27_polyglot_sdk_bindgen.rs`、`v27_quint_exporter.rs`）、`fuzzers/` 2 个（`v27_backend_compiles_tests.rs`、`v27_final_paradigm_checker.rs`）；`gift-cli` 中已无 `v27_*` 分发文件 |

直接删除会使 `crates/gift-cli/tests/integration/*.rs` 中的既有门禁与部分多文件夹具同时变红，等价于**用删证据代替删债**。这与“不削弱断言、不跳过测试”的红线正面冲突，因此终态目标必须分期达成，且**每一期结束时全量套件必须为绿**。

## 2. 三期实施与每期验收判据

**关键事实（本 ADR 修订依据）**：原生完整管线（`v27_unified_lexer` → `v27_unified_cst` → `v27_unified_direct_lower` → `emit_rust0`）**已经能端到端跑通全部三份自举 Crucible 程序**——实测 `crucible_01_lexer_fsm_end_to_end`、`crucible_02_ledger_transition_end_to_end`、`crucible_03_rule_engine_timeout_and_check` 与 6 条负向用例共 **9 passed / 0 failed**。因此终态**不需要**把原生能力“移植进旧 `unified_direct_lower`”——那是重复劳动，且会把已完成的实现再写一遍。

真正的工程缺口只有一个：**将剩余依赖旧表面的集成测试与工作区示例完成等价迁移，并把 9 个 `v27_*` 模块正式更名并入唯一主干**。

| 期 | 目标 | 完成判据（机器可验） |
| :---: | :--- | :--- |
| **P1 · 主链换向（已完成）** | `check` 默认走原生管线；旧 30 关键字表面经 `is_legacy_ir_source` 要求 `--legacy-ir`；v1.0-unified 表面保留为 `cmd_check_unified` 供既有门禁使用，不再作为 CLI 默认 | 实测：`tests/conformance/crucible/` 全部用例在默认 `giftc check` 下通过；旧语法源码默认返回 `E-IR-LEGACY-REQUIRES-FLAG`、加 `--legacy-ir` 返回 `OK`；全量套件绿 |
| **P2 · 表面迁移** | 逐项迁移 `crates/gift-cli/tests/integration/*.rs`（16 个文件）与 `examples/`（17 个正向 `.gift` 文件）中仍依赖旧表面的用例，按“等价重写 / 保留为词法拒绝负例”分类收口 | 全量套件绿；`grep -rl '^module \|^fn \|^effect ' examples/ crates/gift-cli/tests/integration/` 仅命中显式标注的 `--legacy-ir` 兼容用例；每处负例具备对应词法/句法拒绝断言 |
| **P3 · 删除与主干归一** | 删除 v1.0-unified 解析/降级路径（`unified_direct_lower` 的 legacy 分支、`error_recovering_cst`、`omega_*`、`formatter`）、`--legacy-ir` 全部分支，并将 `crates/gift-v1-frontend/src/` 下 9 个 `v27_*` 模块更名并入唯一主干命名 | 全量套件绿；`grep -rn "legacy-ir\|v27_unified\|omega_lexer\|error_recovering_cst" crates/` 为 0 命中；`docs-sync --verify-ssot` 返回 `IN_SYNC` |

**禁止的顺序错误**：P3 不得早于 P2 完成。P2 未完成即删 legacy，会使既有集成测试与工作区夹具失去可运行的表面——那是用删证据代替删债，与“不削弱断言”红线正面冲突。

**已废弃的早期 P1 方案**：早期草案曾计划把原生能力反向移植进 3,359 行的旧 `unified_direct_lower` 后再删除 `v27_*`；该方案属于重复实现且需复刻 15 类原生构造，已正式废弃，以本节三期方案为准。

## 3. 终态的架构约束

1. **唯一管线**：`unified_lexer` → `unified_cst` → `unified_direct_lower` → `emit_rust0`；任何第二条解析路径视为架构债。
2. **单一表层**：[`docs/spec/M2_SYNTAX_CST_FMT.md`](../../archive/README.md#v01-corpus-disposition) 与 `ADR-071`（`docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`）构成表层语法的权威定义；`SPEC-M1` 的封禁表（`fn`/`let`/`module`/`@`/`;`/`:` 缩进/手写位宽/尾随闭包）在终态由**词法级拒绝**实现，而非“解析后降级”。
3. **负例的身份**：验证“旧表面被拒绝”的测试在终态仍然存在，但其断言对象从“降级后可运行”改为“词法/句法阶段直接拒绝”，并统一指向词法封禁族（如 `E-LEX-NO-FN-KW`、`E-LEX-NO-MODULE-KW`、`E-LEX-NO-MANUAL-BITWIDTH`）。
4. **删除的证据义务**：每次删除前须给出反事实——被删对象是否有独立价值、真实消费者、失败恢复成本；删除后须以 `docs-sync --verify-ssot`、`scripts/check_ssot.py` 与全量套件回读。

## 4. 与既有裁决及 `ADR-071` 的关系

- 本 ADR 裁决**实现层面允许存在几套解析路径**，表层语法由 `SPEC-M2`、`ADR-063`/`ADR-064`/`ADR-066`/`ADR-067` 确立，并由 **`ADR-071`（`docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`）在规范层面完成单一极简正交表层、16 格证明闭环与 `GAP-01..03` 的正式收口**。
- `ADR-067` §2.2/§2.3/§2.4 已否决的双模式 `:`、尾随闭包、手写位宽，在本 ADR 的终态下由词法拒绝兜底，不再需要“降级后报错”的中间态。

## 5. 已知语言级缺口（规范层已由 `ADR-071` 闭合，实现贯通追踪表）

本节登记“规范层已由 `ADR-071`（`docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`）正式闭合、编译器主干实现尚待全链路贯通”的条目。在对应实现接线完成并通过集成测试验证前，**发布说明与对外陈述不得声称运行时已具备该能力**：

| 编号 | 缺口 | 规范层闭环状态 | 实现现状证据与接通所需的贯通改动 |
| :---: | :--- | :--- | :--- |
| **GAP-01** | 量纲数值（`100USD`、`10.50d`）表层入口 | **规范已闭合**（`ADR-071`：`docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`） | 原生词法器当前仅产出 `IntLit`/`FloatLit`/`DurationLit`（后缀 `ns/us/ms/s/m`）；`HirType` 仅有 `Int`/`Float`/`Duration`；`decimal_units_lowering.rs` 的 `UnitDim`/`QuantityType`/`SurfaceQtyExpr`→`ErasedI128Expr` 尚无表层入口。接通需完成：词法加单位后缀 → `CstType`/`HirType` 加 `Decimal<C, scale>` → 发射 `i128` + 标度对齐的 checked 运算 → `v27_interp` 同步 → 新增义务（同名单位才可加减比较、标度必须对齐）。`examples/basics/` 中的金额当前为 `Int`，属迁移过渡现状 |
| **GAP-02** | 原生管线 HIR 类型检查器接线 | **规范已闭合**（`ADR-071`：`docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`） | `cmd_check` 当前仅执行 lex→parse→lower；`v27_final_paradigm_checker` 具备独立 AST 与 `E-PAR-*`/`E-TYP-*` 族，但尚未接入 HIR。接通需增加 HIR→检查器适配层；当前以各阶段降级期义务（操作数相容、未知类型名、未绑定变量、空集合歧义、非穷尽匹配）兜底覆盖常见错误 |
| **GAP-03** | 多文件模块装配层接线 | **规范已闭合**（`ADR-071`：`docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md` 与 [`SPEC-M3`](../../archive/README.md#v01-corpus-disposition) §2） | 原生顶层项当前仅含 `unit`/`port`/`decide`/不变式/`bind`；`examples/workspaces/vault_ledger` 的多文件结构在原生管线尚待接入文件即模块与 `gift.toml` 工作区装配层；在此之前多文件示例保留为兼容夹具 |

> **历史指针注记**：本文件正文保留为历史档案；现行唯一表层与规范闭环统一以 [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 为准。
