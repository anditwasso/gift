---
id: ADR-066
status: frozen
cell: I1..I5->O1..O4/Pareto
discipline: Meta/Truth-Alignment
axis: Conflict-Resolution
---

# ADR-066：全仓真理对齐、设计冲突权衡与遗留资产分层收口

- **状态**：`已采纳（Mainline v2.9 唯一真相）`
- **日期**：2026-11-26
- **裁决范围**：`docs/`、`crates/`、`proofs/lean4/`、`legacy/`、`.github/`、`config/`、`BOUNDARY_MANIFEST.json`

---

## 背景

将独立演进的 **Gift `v2.9` 纯 Rust + Lean `4.36.0`** 单仓合入原 `sec` 主仓后，工作区同时并存了多个历史代际的冲突口径与庞大历史残留：包括旧版 `v2.0` 文档口径（`12` 关键词、`48` LL(1)、双模式 `:` 缩进、`9` 个 crate）、`~27 MB` 历史语言草案与 `2 MB` ripgrep `.roff` 杂项、以及原 `sec` 自托管 TypeScript 控制面（`src/` 1,320 文件、`16.6 MB`）与纯 Rust 控制面原语（`gift-ops`）。

经全仓行级实测审计后，我们确立了以下 5 项冲突设计的帕累托权衡裁决。

---

## 冲突设计权衡与最终裁决

### 冲突 1：表层语法定型（`12+3` / `48 LL(1)` / 双模式 `:` vs `14+3+2` / `<=44 LL(1)` / 单一 `{ ... }`）
- **冲突来源**：早期 `v2.0` 工程文档（`00_constitution_and_adrs/CONSTITUTION.md`、`REQUIREMENTS_TRACEABILITY_MATRIX.md`、`ARCHITECTURE_STANDARD.md` 及重复旧 Lean 文件 `Gift14_Omega48_LL1MachineCheck.lean`）主张 `12+3` 关键词、`48` 条 LL(1) 产生式与双模式 `{ ... }` / `:` 缩进。
- **代码与形式证明实测真相**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`grammar_44.ebnf`](../spec/ref/grammar_44.ebnf)、[`proofs/lean4/Gift14_Complete44LL1Grammar.lean`](../../proofs/lean4/Gift14_Complete44LL1Grammar.lean) 与 `crates/gift-v1-frontend` 冻结的活体实现为 **`14` 全局 + `3` 上下文 + `2` 循环（共 `19`）关键词**、**单一 `{ ... }` 块定界**、**`<-` 唯一状态跃迁**及 **$\le 44$ 条严格 LL(1) 产生式**（`ll1ConflictCount = 0`）。
- **裁决结果**：以 **`v2.9` 活体实现与 Lean `4.36.0` 机检证明为准**；删除 `docs/engineering/lean4_omega_bridge/` 过期重复 Lean 文件，全面修正 `docs/engineering/` 中矛盾数字与 20 处断链。

### 冲突 2：Workspace Crate 数量与拓扑（`9 Crates` vs 规划拆分的 `gift-diagrams`/`gift-conformance` vs `Cargo.toml` 实有 `12` 个 Crate）
- **冲突来源**：`ARCHITECTURE_STANDARD.md` 仍写 `9-Crate`；`CROSS_TRACK_WIRING_CHECKLIST.md` 将尚在规划中的 `gift-diagrams`、`gift-conformance` 写成既成事实并宣称已删除 `gift-author-kernel`。
- **实测真相**：根目录 `Cargo.toml` 现役共 **`12` 个 Crate**：`gift-numerics`、`gift-codec`、`gift-security`、`gift-verifier`、`gift-ops`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-client-wasm`、`gift-author-kernel`（冻结兼容核）与 `gift-cli`。
- **裁决结果**：现行架构文档严格对齐 `Cargo.toml` 的真实 `12` Crate 拓扑；把 [`WORKSPACE_MODULARIZATION_BLUEPRINT.md`](../engineering/WORKSPACE_MODULARIZATION_BLUEPRINT.md) 明确标识为后续低内存拆分规划，不与现状混淆。

### 冲突 3：原 `sec` TS 资产保留与纯 Rust 迁移范围（双轨兼得裁决）
- **实测代码盘点**：原 `sec` TS 源码（`1,320` 文件 / `16.60 MB`）明确分成两类完全不同性质的资产：
  1. **语言前端 / 语义分析 / 业务目录 / 文档脚本**：已被 **`~23.8 万行 Rust`（`gift-v1-frontend` `173,534` 行、`gift-author-kernel` `32,148` 行、`gift-cli` `13,151` 行等）+ `57` 个 Lean `4.36.0` 模块** 彻底重写超越；
  2. **自托管研发控制面 + GitHub CI 会话编排 + 宿主/环境管理**（`src/adapters/{self-hosting,verification,runtime-state,repository,providers,toolchain,...}/`、`src/bootstrap/development/`、`src/application/`、`src/execution/` 及 5 个编排 `.yml`，共 `1,044` 文件 / `~14 MB`）：目前 Rust 侧 [`crates/gift-ops`](../../crates/gift-ops/src/lib.rs)（`1,836` 行）仅实现了 4 个基础本地原语（`atomic_publish`、`worktree_settle`、`control_plane_rt`、`pitr_gdpr`），**尚未完成 `1:1` 迁移**。
- **裁决结果**：**只读归档保留控制面参考，同时保持活跃工作流 100% 纯 Rust + Lean**：
  - 将自托管控制面/GitHub CI/宿主环境管理的 `1,044` 个 TS 参考文件、5 个原 GitHub 编排工作流（`legacy/sec-ts-control-plane/workflows/`）、动态工作选择模板（`config-repository/`）与 11 份控制面设计规范（[`docs/archive/sec_control_plane_design/`](../archive/sec_control_plane_design/README.md)）作为只读归档保留，供后续分期迁入 `crates/gift-ops`；
  - 彻底剪枝已被超越的旧 TS 语言编译器/业务目录/TS 测试（`src/compiler/`、`src/semantics/`、`catalog/`、`tests/`、`node_modules/`），活跃 `.github/workflows/` 仅保留纯 Rust + Lean CI（`rust-lean-ci.yml` + `codeql-analysis.yml`），严禁任何 Bun/TS 执行。

### 冲突 4：双作者前端边界（`gift-author-kernel` vs `gift-v1-frontend`）
- **裁决结果**：严格职责分离——`gift-v1-frontend` + `gift-kernel-checker` + `gift-verifier` 承担唯一活跃 Gift 语言编译与 Wall 2 验证主干；`gift-author-kernel` 维持 `FROZEN_COMPAT_ONLY`，仅承接 `schema/author/first-layer/codec-parameters.json` 兼容格式、M0 `core_closure_lock` 及历史门禁回归（`reader.rs` 测试仅保留 3 个最小 `.py` 参照脚本）。

### 冲突 5：旧语言历史大归档瘦身 vs 有效知识无损压缩
- **裁决结果**：将 `sec` 原体系真正具备工程价值的规则（7 层认知分离、6 态模型、`P0–P7` 方法选择先硬后软、不确定性区间传播、定量误差合同、工作流绑定、`D01–D84` 精华、打包与路径卫生）全部压缩收口进 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)；将已完全被超越的旧语言多卷宗草案（`Vol0–Vol9`、`superseded_*`、`sec_alternatives`、原旧语言设计长文、`examples/完整工程/ripgrep/`）安全剪枝（完整历史仍保留于 Git 提交 `2157b750`）。

---

## 执行后果

1. 活跃规范、ADR、工程图谱、Lean 4.36.0 证明与 12 个 Rust Crate 在关键数字上完全闭合一致，消除了一切跨文档矛盾；
2. `giftc docs-sync --verify-ssot .` 的断链检查范围扩展至 `README.md`、`CONTRIBUTING.md`、`docs/engineering/`、`docs/开发/`、`docs/维护/`，硬约束 `broken_active_links == 0`；
3. 在不丢失自托管控制面/CI 编排/宿主管理分期迁移蓝图的前提下，清除无效垃圾与旧语言冗余文本，确保全仓纯 Rust/Lean 构建与校验零失步。
