# ADR-076：Clean Spec v1.0 21 词终态收口、Star-11 27-Crate 分离与 Dual-Lane Anti-NIH 架构

- **状态**：`accepted`（Gen 7 · `v0.2.0` 现行基准）
- **日期**：`2026-12-01`
- **前序决策**：[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)、[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md)
- **权威落脚**：[`Clean Spec v1.0`](../../spec/README.md) · [`Cargo.toml`](../../Cargo.toml) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](../architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md)

## 1. 背景与决策动因

`v0.1` 时期采用 11/14-Crate 结构和 22 关键字探索词表（部分前端原型与文档长期混用早期内部架构命名）。随着 `UpqNode` 128-bit GPQ-SSA 脊柱定型、独立 12 个 `#![no_std]` 领域验证微内核落地以及多目标直出/Cranelift 工业后端集成，工作区、规范与信任边界需要一次彻底正交收敛。

## 2. 核心架构裁决

1. **规范表层收敛至 Clean Spec v1.0（21 关键字、`17 + 2 + 2`）**：
   - 将 `within` 正式确定为第 17 个全局关键字以消除 `within (...) { ... }` 下的 LL(1) 前瞻歧义；`in`/`by` 为 2 个上下文关键字，`break`/`continue` 为 2 个循环关键字；舍入等能力下沉至类型/标准库原语，实现 `202` 条展开产生式 **0 LL(1) 冲突**。
   - 全部规范文档与机读清单统一收口至 [`spec/`](../../spec/README.md) 与 [`spec/machine/`](../../spec/machine/)。
2. **Star-11 27-Crate 双墙拓扑（Wall 1 $\perp$ Wall 2）**：
   - **Wall 1（12 Crates）**：`crates/gift-{ir,syntax,typeck,mem,effect,verify,codegen,runtime,lsp,ops-core}` 与 `bin/{giftc,gift-ops}`，默认按显式 Cargo 特性启用工业级依赖（Cranelift、`wasm-encoder`/`wasmparser`、`egg`、`blake3`、`clap`、`miette`、`lsp-types`、`serde`、`toml`），并保留 `--no-default-features` 零第三方依赖自举编译路径。
   - **Wall 2（15 Crates，严格 0 外部依赖）**：`crates/gift-tcb-core`（出度 `0`、`<= 2,000 SLOC`）、`12` 个 `tcb/gift-mk-*`（各 `<= 450 SLOC`）、`tcb/gift-verdict-mux`（`<= 220 SLOC`）与 `bin/gift-verifier`（`<= 400 SLOC`），库 Crate 全部 `#![no_std]`，全工作区 27/27 根模块强制 `#![forbid(unsafe_code)]`。
   - 由 [`scripts/check_star11_dag.py`](../../scripts/check_star11_dag.py)（`just dag`）与 [`scripts/check_tcb_sloc.py`](../../scripts/check_tcb_sloc.py)（`just sloc`）机械强制。
3. **诚实证明分层（L1 / L2 / L3）与缺口透明**：
   - Lean 4（93 模块）覆盖 L1 抽象形式模型；`gift-verifier` Gate 1 与 `--verify-diff` 构成当前 L2 检查路径；源码全自动证明下降、Gate 2–4 端到端接线、Stage-2 自举与 `gift-ops` 真实持久化统一登记于 [`OPEN_GAPS.md`](../../OPEN_GAPS.md)。

## 3. 后果与门禁

- 任何恢复 `v0.1` 退休命名、削弱 Wall 2 零外部依赖边界或越界宣称未闭环能力的提交均由 `scripts/verify_v02_world_standard.py`、`just dag`、`just sloc` 与 `just spec-check` 立即拒绝。
