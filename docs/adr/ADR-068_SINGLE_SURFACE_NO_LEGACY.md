---
id: ADR-068
status: frozen
cell: I1,I4->O1,O3/Safety+Pareto
discipline: Compiler/Surface-Consolidation
axis: Single-Surface-No-Legacy
---

# ADR-068：单一表层终态——删除 30 关键字 legacy 与 `v27_*` 对照实现

- **状态**：`已采纳（终态目标，分期实施）`
- **日期**：2026-11-26
- **裁决**：Gift 的**唯一表层**是 v2.4 原生语法（`unit` / `decide` / `port` / `bind` / `always` / `keep` / `never` / `check` / `for` / `match` / `when`，唯一 `{ ... }` 块，`=` 与 `<-` 分区）。以下三类资产**在终态必须全部不存在**：
  1. **30 关键字 legacy 表面**（`module` / `type` / `fn` / `let` / `effect` / `spec` / `design` / `use` / `pub` 等）及其解析、降级、格式化路径；
  2. **`--legacy-ir` 逃生门**（`is_legacy_ir_source` 的拒绝提示与 `cmd_check_legacy` 分支）；
  3. **`v27_*` 对照实现**（收敛期用第二套管线验证 v2.4 语义，终态不得与主链并存）。

## 1. 为什么不能"今晚直接删"

删除是**动作**，不是**决策**。当前实测依赖面：

| 依赖对象 | 数量 | 说明 |
| :--- | :---: | :--- |
| 使用旧表面语法的 gate 测试 | **19** 个文件（`crates/gift-cli/tests/*.rs`） | 覆盖 CLI、DST、差分、fuzz 等既有证据 |
| 使用旧表面语法的示例程序 | **24** 个文件（`examples/v1_0_*`） | 含"应被拒绝"的负例（`04_reject_at_attr`、`05_reject_pure_io` 等），其**存在意义就是被拒** |
| legacy 专用模块 | 5 个（`error_recovering_cst`、`omega_lexer`、`omega_elaborator`、`omega_fmt`、`formatter`） | 生产代码引用数分别 6 / 4 / 5 / 3 / 3 |
| `v27_*` 文件 | 5 个 | 前端 4 个 + `gift-cli/src/v27_cli_dispatch.rs` |

直接删除会使 19 个 gate 与 24 个示例同时变红，等价于**用删证据代替删债**。这与"不削弱断言、不跳过测试"的红线正面冲突，因此终态目标必须分期达成，且**每一期结束时全量套件必须为绿**。

## 2. 三期实施与每期验收判据

**关键事实（本 ADR 修订依据）**：v2.4 原生的完整管线（`v27_unified_lexer` → `v27_unified_cst` → `v27_unified_direct_lower` → `emit_rust0`）**已经能端到端跑通全部三份自举 Crucible 程序**——实测 `crucible_01_lexer_fsm_end_to_end`、`crucible_02_ledger_transition_end_to_end`、`crucible_03_rule_engine_timeout_and_check` 与 6 条负向用例共 **9 passed / 0 failed**。因此终态**不需要**把 v2.4 能力"移植进旧 `unified_direct_lower`"——那是重复劳动，且会把已完成的实现再写一遍。

真正的缺口只有一个：**默认入口仍指向 v1.0-unified 管线，而 43 个文件仍依赖该表面**。

| 期 | 目标 | 完成判据（机器可验） |
| :---: | :--- | :--- |
| **P1 · 主链换向（已完成）** | `check` 默认走 v2.4 原生管线；旧 30 关键字表面经 `is_legacy_ir_source` 要求 `--legacy-ir`；v1.0-unified 表面保留为 `cmd_check_unified` 供既有门禁使用，不再作为 CLI 默认 | 实测：`examples/self_host_crucible/` 六份在默认 `giftc check` 下全部退出码 0；`07_real_ledger_engine.gift` 默认返回 `E-IR-LEGACY-REQUIRES-FLAG`、加 `--legacy-ir` 返回 `OK`；全量套件绿 |
| **P2 · 表面迁移** | 43 个依赖 v1.0-unified 的文件按"等价重写 / 保留为负例"分类迁移：`examples/v1_0_*` 24 个、`crates/gift-cli/tests/*.rs` 19 个。负例的断言对象从"降级后可运行"改为"词法/句法阶段直接拒绝" | 全量套件绿；`grep -rl '^module \|^fn \|^effect ' examples/ crates/gift-cli/tests/` 仅命中显式标注的 `--legacy-ir` 兼容用例；每处负例有对应断言 |
| **P3 · 删除** | 删除 v1.0-unified 解析/降级路径（`unified_direct_lower` 的 legacy 分支、`error_recovering_cst`、`omega_*`、`formatter`）、`--legacy-ir` 全部分支，并把 `v27_*` 更名并入唯一管线命名 | 全量套件绿；`grep -rn "legacy-ir\|v27_unified\|omega_lexer\|error_recovering_cst" crates/` 为 0 命中；`docs-sync --verify-ssot` 返回 `IN_SYNC` |

**禁止的顺序错误**：P3 不得早于 P2 完成。P2 未完成即删 legacy，会使 19 个 gate 与 24 个示例同时失去可运行的表面——那是用删证据代替删债，与"不削弱断言"红线正面冲突。

**曾经写过一版错误的 P1**（把 v2.4 能力移植进 `unified_direct_lower` 后再删 v27）：该方案把已完成的工作重做一遍，且要在 3359 行面向旧表面的降级器里复刻 15 类 v2.4 构造（`unit Name(fields)`、`decide`、`port ... within`、顶层 `always/keep/never`、`bind`、`Set([...])`、`[:]`、`when ... else when`、`match` 逗号臂、`for ... by ... within`、`break/continue`、`<-` 复合路径、具名构造、方法调用、区间）。已废弃，以本节为准。


## 3. 终态的架构约束

1. **唯一管线**：`unified_lexer` → `unified_cst` → `unified_direct_lower` → `emit_rust0`；任何第二条解析路径视为架构债。
2. **单一表层**：`docs/spec/M2_SYNTAX_CST_FMT.md` 是表层语法的唯一权威；`SPEC-M1` 的封禁表（`fn`/`let`/`module`/`@`/`;`/`:` 缩进/手写位宽/尾随闭包）在终态由**词法级拒绝**实现，而非"解析后降级"。
3. **负例的身份**：验证"旧表面被拒绝"的测试在终态仍然存在，但其断言对象从"降级后可运行"改为"词法/句法阶段直接拒绝"，并统一指向词法封禁族（如 `E-LEX-NO-FN-KW`、`E-LEX-NO-MODULE-KW`、`E-LEX-NO-MANUAL-BITWIDTH`）。
4. **删除的证据义务**：每次删除前须给出反事实——被删对象是否有独立价值、真实消费者、失败恢复成本；删除后须以 `docs-sync --verify-ssot` 与全量套件回读。

## 4. 与既有裁决的关系

- 本 ADR 不改变任何表层语法（表层由 `SPEC-M2` 与 `ADR-063`/`ADR-064`/`ADR-066`/`ADR-067` 决定），只裁决**实现层面允许存在几套解析路径**。
- `ADR-067` §2.2/§2.3/§2.4 已否决的双模式 `:`、尾随闭包、手写位宽，在本 ADR 的终态下由词法拒绝兜底，不再需要"降级后报错"的中间态。

## 6. 已知语言级缺口（按影响排序，不得当作已实现）

本节登记"设计已冻结、实现尚未接通"的条目。写入此处即表示：**发布说明与对外陈述不得声称具备该能力**。

| 编号 | 缺口 | 现状证据 | 接通所需的贯通改动 |
| :---: | :--- | :--- | :--- |
| **GAP-01** | 量纲数值（`100USD`、`10.50d`）不在表层 | v2.4 词法器只产出 `IntLit`/`FloatLit`/`DurationLit`（后缀 `ns/us/ms/s/m`）；`HirType` 只有 `Int`/`Float`/`Duration`；`decimal_units_lowering.rs` 的 `UnitDim`/`QuantityType`/`SurfaceQtyExpr`→`ErasedI128Expr` 无任何表层入口 | 词法加单位后缀 → `CstType`/`HirType` 加 `Decimal<C, scale>` → 发射 `i128` + 标度对齐的 checked 运算 → `v27_interp` 同步 → 新增义务：同名单位才可加减比较、标度必须对齐。**后果**：`examples/v2_4_programs/` 的金额目前一律 `Int`，属迁移遗留，不是设计裁决 |
| **GAP-02** | v2.4 无类型检查器 | `cmd_check` 只做 lex→parse→lower；`v27_final_paradigm_checker` 有独立 AST 与 `E-PAR-*`/`E-TYP-*` 族，但未接入 HIR | 增加 HIR→检查器适配层；当前已用降级期义务（操作数相容、未知类型名、未绑定变量、空集合歧义、非穷尽匹配）覆盖最常见错误 |
| **GAP-03** | 无模块系统 | v2.4 顶层项只有 `unit`/`port`/`decide`/不变式/`bind`；`examples/v1_0_workspace_demo` 的多文件结构在 v2.4 无对应物 | 需要 `use`/`module` 或等价的工作区装配层；在此之前多文件示例保留为 v1.0-unified 夹具 |
