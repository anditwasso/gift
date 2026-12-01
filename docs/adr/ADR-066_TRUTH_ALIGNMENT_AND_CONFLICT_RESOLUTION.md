---
id: ADR-066
status: frozen
cell: I1..I5->O1..O4/Pareto
discipline: Meta/Truth-Alignment
axis: Conflict-Resolution
---

# ADR-066：全仓真理对齐、设计冲突权衡与遗留资产分层收口

- **状态**：`已采纳（Mainline 唯一真相；工作区退役后续已由 ADR-070 完成，v1.0 表层收敛见 ADR-072 / ADR-074）`
- **日期**：2026-11-26（2026-11-27 对齐 11-Crate 宪法基线与 `ADR-070`/`ADR-072`/`ADR-074`）
- **裁决范围**：`docs/`、`crates/`、`proofs/lean4/`、`.github/`、`config/`、`BOUNDARY_MANIFEST.json`（历史 `legacy/` 与 `schema/` 已按 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 物理退役）

---

## 背景

将独立演进的 **Gift 纯 Rust + Lean `4.36.0`** 单仓合入主仓后，工作区同时并存了多个历史代际的冲突口径与庞大历史残留：包括旧版 `v2.0` 文档口径（`12` 关键词、`48` LL(1)、双模式 `:` 缩进、`9` 个 crate）、历史语言草案与 `ripgrep` `.roff` 杂项、以及原自托管 TypeScript 控制面与纯 Rust 控制面原语（`gift-ops`）。

经全仓行级实测审计后，确立了以下 5 项冲突设计的帕累托权衡裁决，并与 [`00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition) 及 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 保持完全一致。

---

## 冲突设计权衡与最终裁决

### 冲突 1：表层语法定型（`12+3` / `48 LL(1)` / 双模式 `:` vs `14+3+2` / `<=44 LL(1)` / 单一 `{ ... }`）
- **冲突来源**：早期 `v2.0` 工程文档（早期版本总账、`REQUIREMENTS_TRACEABILITY_MATRIX.md`、`ARCHITECTURE_STANDARD.md` 及重复旧 Lean 文件 `Gift14_Omega48_LL1MachineCheck.lean`）主张 `12+3` 关键词、`48` 条 LL(1) 产生式与双模式 `{ ... }` / `:` 缩进。
- **代码与形式证明实测真相**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)、[`grammar.ebnf`](../archive/README.md#v01-corpus-disposition)、[`proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`](../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean) 与 `crates/gift-v1-frontend` 冻结的活体实现为 **`14` 全局 + `3` 上下文 + `2` 循环（共 `19`）关键词**、**单一 `{ ... }` 块定界**、**`<-` 唯一状态跃迁**及 **$\le 44$ 条严格 LL(1) 产生式**（`ll1ConflictCount = 0`）。
- **裁决结果**：以现役活体实现与 Lean `4.36.0` 机检证明为准；删除 `docs/generated/lean4_omega_bridge/` 过期重复 Lean 文件，全面修正 `docs/generated/` 中矛盾数字与断链；统一 v1.0 极简正交表层与 16 格封闭证明收敛进一步由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 承接锁定（最终收敛为 `22` 关键字与 `150` 条零冲突 LL(1) 产生式）。

### 冲突 2：Workspace Crate 数量与拓扑（`9 Crates` / 规划中的 `gift-diagrams`/`gift-conformance` / 历史 `12` 个 Crate vs `Cargo.toml` 现役 `11` 个 Crate）
- **冲突来源**：历史 `ARCHITECTURE_STANDARD.md` 曾写 `9-Crate`；过渡期清单曾将规划中的 `gift-diagrams`、`gift-conformance` 写成既成事实；合仓初期工作区曾短暂保留第 12 个冻结兼容核 `gift-author-kernel`。
- **实测真相**：依据根目录 [`Cargo.toml`](../../Cargo.toml) 与 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)（`N-10`），现役工作区共 **`11` 个纯 Rust 2024 Crate**：`gift-numerics`、`gift-codec`、`gift-security`、`gift-verifier`、`gift-ops`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-client-wasm` 与 `gift-cli`。早期过渡期曾短暂保留的 `gift-author-kernel` 以及 `schema/`、`legacy/` 已由 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 物理退役（完整历史保留于 Git 提交）。
- **裁决结果**：全仓架构文档严格对齐 `Cargo.toml` 与 `00_CONSTITUTION_AND_NUMBERS.md` 的 **`11` Crate** 拓扑；将 [`ARCHITECTURE_STANDARD.md`](../archive/README.md#v01-corpus-disposition) 明确与现役 11-Crate 结构对齐，不将未落地的规划拆分写成既成事实。

### 冲突 3：原 TypeScript 资产处置与纯 Rust 迁移范围
- **实测代码盘点**：原 TS 源码明确分成两类不同性质的资产：
  1. **语言前端 / 语义分析 / 业务目录 / 文档脚本**：已被纯 Rust 工作区与 `57` 个 Lean `4.36.0` 模块彻底重写替代；
  2. **自托管研发控制面 + GitHub CI 会话编排 + 宿主/环境管理**：纯 Rust 侧 [`crates/gift-ops`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-ops/src/lib.rs) 已实现核心控制面原语（`atomic_publish`、`worktree_settle`、`control_plane_rt`、`pitr_gdpr`），其余分期迁移参考已提炼归档。
- **裁决结果**：**保持活跃工作树 100% 纯 Rust + Lean**：
  - 过渡期曾作为只读参考隔离的 `legacy/` 目录及其 TS 控制面副本，在设计不变量提炼入 [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/README.md) 与现役规范后，已按 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 从活跃工作树物理退役（完整只读历史保留于 Git 提交 `2157b750`、`1e1258e5` 与 `a691c990`）；
  - 彻底剪枝已被替代的旧 TS 语言编译器/业务目录/TS 测试，活跃 `.github/workflows/` 仅保留纯 Rust + Lean CI，严禁任何 Bun/TS 执行。

### 冲突 4：双作者前端边界（`gift-author-kernel` 退役收口）
- **裁决结果**：严格单一主干——`gift-v1-frontend` + `gift-kernel-checker` + `gift-verifier` 承担唯一活跃 Gift 语言编译与 Wall 2 验证主干。历史过渡期曾以 `FROZEN_COMPAT_ONLY` 冻结隔离的 `gift-author-kernel` 与 `schema/`，在全部持久不变量 100% 吸收至现役 Crate 与 `SPEC-M3`/`SPEC-INFO-01` 后，已按 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 完成物理退役。

### 冲突 5：旧语言历史大归档瘦身 vs 有效知识无损压缩
- **裁决结果**：将原体系真正具备工程价值的规则（7 层认知分离、6 态模型、`P0–P7` 方法选择先硬后软、不确定性区间传播、定量误差合同、工作流绑定、`D01–D84` 精华、打包与路径卫生）全部压缩收口进 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../archive/README.md#v01-corpus-disposition)；将已完全被替代的旧语言多卷宗草案与杂项安全剪枝（完整历史仍保留于 Git 提交 `2157b750`）。

---

## 执行后果

1. 活跃规范、ADR、工程图谱、Lean `4.36.0` 证明（`57` 模块 0 `sorry`）与 **`11` 个现役 Rust 2024 Crate** 在关键数字上与 [`00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition) 及根目录 [`Cargo.toml`](../../Cargo.toml) 完全闭合一致，消除跨文档矛盾；
2. `giftc docs-sync --verify-ssot .` 与 `scripts/check_ssot.py` 共同守门全仓 Markdown 断链检查，硬约束 `broken_active_links == 0` 与全仓零非 ASCII 路径；
3. 在不丢失自托管控制面与历史设计追溯的前提下（Git 历史完整留存），彻底清除活跃工作树中的 `gift-author-kernel`、`schema/` 与 `legacy/` 残留，确保全仓纯 Rust/Lean 构建与校验零失步，并平稳衔接 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)（`22` 关键字、`150` 条 LL(1) 产生式）。
