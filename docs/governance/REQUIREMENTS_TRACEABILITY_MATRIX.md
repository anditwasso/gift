# Gift 端到端需求可追溯矩阵（`GIFT-REQ-*` SSOT）

- **文档编号**：`GIFT-RTM-SSOT-2026`
- **遵循标准**：ISO/IEC/IEEE 42010:2022 Clause 5.7、ISO/IEC/IEEE 29148:2018、RFC 2119
- **对齐基线**：实时版本、Crate/测试计数与 Lean 4 叶模块清单唯一委托至 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)（`26` 算法 · `4` 项发明 · `10` 项外部契约 · `24` 张 SVG · [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 三大边缘边界 `EB-1`–`EB-3` · [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 全局语法精炼与人机 LSP 帕累托决策）

## 1. 主需求可追溯矩阵（正向：`GIFT-REQ-*` $\to$ 规范 / 定理 / 实现 / 验证）

| 需求 ID | 规范性要求摘要（RFC 2119） | 宪法与 ADR | 算法/发明 | 证明层级与 Lean 模块（实测清单见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)） | Rust Crate 与核心模块（`crates/`） | SVG 与自动生成产物（`docs/generated/`） | 集成验证模块（`crates/gift-cli/tests/integration/` 及 `scripts/`） |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`GIFT-REQ-LEX-01`** | 词法器强制 UTF-8 NFC（$K \le 30$）、拒绝 BOM/NUL/CR/12 Bidi 控制符、禁 `@`/`;`/`?.`/`/*`，并按 `ADR-072/073` 向 P-1 零重载 22 词表（`16+4+2`）演进收敛。 | `SPEC-M1`, `ADR-045/063/072`, [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) | `ALG-01`, `INV-01` | **P1**：`Gift14_Complete44LL1Grammar`, `Gift56`, `Gift60` | `gift-v1-frontend`: `unified_lexer.rs`, `error_recovering_cst.rs` | `views/01_architecture/arch_module_dependency_dag.svg`, `docs/spec/ref/tokens.json` | `native_surface_conformance_e2e`, `conformance_e2e`, `single_spine_oracle_e2e` |
| **`GIFT-REQ-SYN-01`** | 表层暴露正交构词原语、0 冲突 LL(1) 文法（`ll1ConflictCount = 0`）、统一 `{ ... }` 块与 14 级 Pratt 表达式解析。 | `SPEC-M2`, `ADR-043/063/064/072` | `ALG-02`, `INV-01` | **P1**：`Gift14_Complete44LL1Grammar`, `Gift01`, `Gift51`, `Gift60` | `gift-v1-frontend`: `unified_cst.rs`, `unified_direct_lower.rs`, `spine_stage1_cst_hir.rs` | `views/01_architecture/arch_domain_type_hierarchy.svg`, `views/02_behavior_and_protocols/control_flow_graph.svg` | `native_surface_conformance_e2e`, `single_spine_oracle_e2e`, `compiler_root_fixes_e2e` |
| **`GIFT-REQ-SYN-02`** | 格式化器保持无损注释与严格幂等性 `fmt(fmt(x)) == fmt(x)`。 | `SPEC-M2`, `ADR-057/063` | `ALG-03` | **P3**：CST 等价 + 幂等模糊测验 | `gift-v1-frontend`: `spine_fmt_idempotence_fuzzer.rs`; `gift-cli`: `tools/fmt_and_doctor.rs` | `contracts/traceability_index.json` | `cross_mod_fmt_lsp_repro_e2e`, `cli_toolchain_e2e` |
| **`GIFT-REQ-SYN-03`** | 模块链接器强制 Tarjan SCC 无环 DAG + 字典序 Kahn $O(V \log V + E)$ 与可见性格。 | `SPEC-M3`, `ADR-024/039` | `ALG-04` | **P3**：DAG 定理 + `Gift12`, `Gift19` | `gift-v1-frontend`: `cross_module_linker.rs`, `spine_workspace_compiler.rs` | `views/01_architecture/arch_module_dependency_dag.svg` | `cross_mod_fmt_lsp_repro_e2e`, `nostd_workspace_cli_e2e`, `workspace_quality_e2e` |
| **`GIFT-REQ-SYN-04`** | **`ADR-074` 六项三方双赢语法优化、7 项伪优雅陷阱封禁（`TRAP-1`–`TRAP-7`）与十域意图图谱对齐**：在维持 P-1 零重载 22 词表与 LL(1) 零冲突约束的前提下，落地 `ADR-074` 锁定的 6 项人类/AI/编译器三方双赢表层语法精炼并永久封禁 `TRAP-1`–`TRAP-7`（零新增保留字、零 Wall 2 TCB 扩充），与十域意图建模图谱保持双向一致。 | `SPEC-M1/M2`, [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md), [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](../guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) | `ALG-01/02`, `INV-01` | **P1**：`Gift14_Complete44LL1Grammar`, `Gift56`, `Gift59_ParetoOptimalityFoundations`, `Gift60`, `Gift64` | `gift-v1-frontend`: `unified_lexer.rs`, `unified_cst.rs`, `surface_desugarer.rs`, `spine_stage1_cst_hir.rs` | `docs/spec/ref/tokens.json`, `docs/spec/ref/grammar.ebnf`, `llms.txt` | `scripts/check_ll1_grammar.py`, `scripts/check_examples_p1.py`, `native_surface_conformance_e2e`, `single_spine_oracle_e2e` |
| **`GIFT-REQ-TYP-01`** | 类型系统运行 DK 双向推导 + Rank-1 HM + RFC-2451 一致性，强制 `port`/导出边界契约签名。 | `SPEC-M3/M4`, `ADR-046/049/059` | `ALG-05` | **P1**：`Gift32`, `Gift49`, `Gift10`, `Gift27`, `Gift61` | `gift-v1-frontend`: `type_inference_engine.rs`, `unifier_mgu.rs`, `spine_stage3_thir.rs` | `views/01_architecture/arch_domain_type_hierarchy.svg` | `single_spine_oracle_e2e`, `nested_generics_effects_e2e`, `differential_e2e` |
| **`GIFT-REQ-TYP-02`** | `match` 编译为 DAG 共享 Maranget 决策树，具静态穷尽性与 `when` 守卫回溯。 | `SPEC-M4` | `ALG-06` | **P1**：`Gift28`, `Gift29` | `gift-v1-frontend`: `maranget_matrix.rs`, `pattern_decision_tree.rs` | `views/02_behavior_and_protocols/control_flow_graph.svg` | `differential_e2e`, `compiler_root_fixes_e2e`, `native_surface_conformance_e2e` |
| **`GIFT-REQ-TYP-03`** | 泛型按需单态化并去重布局，静态拒绝多态递归。 | `ADR-046` | `ALG-07` | **P3**：有限调用图 + `Gift16`, `Gift30` | `gift-v1-frontend`: `protocol_monomorphizer.rs`, `spine_generics_fuzzer.rs` | `views/05_enterprise_views/call_graph.svg` | `generics_diamond_perf_e2e`, `nested_generics_effects_e2e`, `fuzz_rustc_diag_e2e` |
| **`GIFT-REQ-TYP-04`** | 数值/单位引擎强制 $\mathbb{Z}^7$ 量纲代数、单舍入 `Decimal<S>`、零 ReDoS 与 Zone C 隔离。 | `ADR-026..027` | `ALG-10` | **P1**：`Gift08`, `Gift35` | `gift-numerics`; `gift-v1-frontend`: `spine_decimal_duration_fuzzer.rs` | `views/03_data_security_and_proofs/erd_schema_epoch.svg` | `generics_diamond_perf_e2e`, `conformance_e2e` |
| **`GIFT-REQ-VER-01`** | 区间与守恒引擎合成紧致位宽 `u8..i128` 与溢出擦除。 | `SPEC-M4`, `ADR-047/048/060` | `ALG-08`, `INV-02` | **P1**：`Gift49`, `Gift22`, `Gift40` | `gift-v1-frontend`: `omega_bitwidth_synth.rs`, `spine_stage5_verify.rs` | `views/03_data_security_and_proofs/wall2_gfc1_proof_dag.svg` | `compiler_root_fixes_e2e`, `differential_e2e`, `native_surface_conformance_e2e` |
| **`GIFT-REQ-VER-02`** | 双墙验证隔离 Wall 1 与极简独立 Wall 2（`gift-verifier` 仅 `{syn, sha2}` 纯 SHA-256、零 LOC 上限 + `gift-kernel-checker` `GFC1 v2` 完整 22 操作码，严格模式禁 `TrustHole` `0xFF`，`0x00` 失效封闭）。 | `SPEC-M7`, `ADR-052/065` | `ALG-09`, `DEL-10` | **P1/P2**：`Gift02`, `Gift37..39`, `Gift41`, `Gift49`, `Gift54`, `Gift63` | `gift-verifier`; `gift-kernel-checker`（原 `gift-author-kernel` 已按 ADR-070 退役） | `views/03_data_security_and_proofs/wall2_gfc1_proof_dag.svg` | `monorepo_complete_e2e`, `nested_generics_effects_e2e`, `conformance_e2e` |
| **`GIFT-REQ-VER-03`** | 诊断系统运行 MARCO MUS + Belnap 四值双格，8 前缀零泄露码与 SARIF 2.1.0。 | `SPEC-M5`, `ADR-036/061` | `ALG-11` | **P1**：`Gift31`, `Gift43..45` | `gift-v1-frontend`: `diagnostic_mutation_suite.rs`; `gift-runtime-ledger` | `views/05_enterprise_views/fault_tree_fta.svg` | `fuzz_rustc_diag_e2e`, `compiler_root_fixes_e2e` |
| **`GIFT-REQ-MEM-01/02/03`** | 证明携带优化、MVS-2A + Perceus 就地复用、目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例）与 `#![forbid(unsafe_code)]` Rust-0 生成。 | `SPEC-M7/M8`, `ADR-063/065` | `ALG-12..14`, `INV-02/03` | **P1/P2/P3**：`Gift03`, `Gift23`, `Gift36`, `Gift57` | `gift-v1-frontend`: `perceus_reuse_lower.rs`, `rust_codegen_quality_auditor.rs`; `gift-vm` | `views/03_data_security_and_proofs/{mvs2a_borrow_lifetime.svg,stack_redline_fuel_heatmap.svg}` | `nostd_workspace_cli_e2e`, `workspace_quality_e2e`, `atlas_perf_e2e` |
| **`GIFT-REQ-BND-01/02/03`** | 3-Zone 隔离、Zone C 防火墙、IFC/TINI、`PersistedCps<S>`、四态恢复、Belnap/PITR、`GFCBOR1`、`< 16 KiB` Wasm 与 `StaleView<E>`。 | `SPEC-M6`, `ADR-065` | `ALG-15..16`, `INV-04` | **P1**：`Gift04..07`, `Gift09`, `Gift19..21`, `Gift25`, `Gift33..34`, `Gift42`, `Gift62` | `gift-security`; `gift-codec`; `gift-runtime-ledger`; `gift-client-wasm`; `gift-ops` | `views/01_architecture/arch_zone_security_topology.svg`, `views/02_behavior_and_protocols/saga_outcome_recovery.svg` | `monorepo_complete_e2e`, `conformance_e2e`, `nostd_workspace_cli_e2e` |
| **`GIFT-REQ-INC-01/02`** | Salsa 2022 + `GFI1` 四哈希函数体级早停、LSP、`GFTSPAN2` 双向追溯（域分隔 `SHA-256`）、可复现构建与 Merkle/SLSA。 | `SPEC-M5`, `ADR-062/074`, [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §3.2 | `ALG-04`, `ALG-17/18` | **P3**：`Gift13`, `Gift15`, `Gift18` | `gift-v1-frontend`: `salsa_incremental_engine.rs`, `spine_incremental_salsa_bridge.rs`; `gift-cli`: `lsp/server.rs`, `tools/ops_repro.rs` | `views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.svg` | `cross_mod_fmt_lsp_repro_e2e`, `cli_toolchain_e2e`, `workspace_quality_e2e` |
| **`GIFT-REQ-LSP-01`** | **常驻 LSP 实时联想补全、错误恢复与有界内存治理**：`giftc lsp` 必须依托错误恢复 CST 与增量 Salsa/`GFI1` 状态在不完整源码编辑期间提供实时符号联想补全，并对文档缓存、符号表与诊断状态强制有界内存上限及关闭回收，严禁常驻会话内存无界增长。 | `SPEC-M5`, [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md), [`SINGLE_SPINE_COMPILER_SPEC.md`](../architecture/SINGLE_SPINE_COMPILER_SPEC.md) §9.1 | `ALG-02`, `ALG-17/18` | **P3**：`Gift13`, `Gift14`, `Gift18` + 跨度界限与有界内存回归测试 | `gift-cli`: `lsp/server.rs`; `gift-v1-frontend`: `error_recovering_cst.rs`, `spine_incremental_salsa_bridge.rs` | `docs/generated/SSOT_METRICS_SNAPSHOT.md`, `contracts/traceability_index.json` | `cross_mod_fmt_lsp_repro_e2e`, `cli_toolchain_e2e` |
| **`GIFT-REQ-STD-01`** | **`CORE_P1_PRELUDE_SYMBOLS` 统一预导入符号单一来源**：前端名称解析、静态检查、`giftc lsp` 实时联想补全与 `std/` 核心模块必须共享单一权威符号表 `CORE_P1_PRELUDE_SYMBOLS`，禁止前端与工具链各自维护漂移副本。 | `SPEC-M2/M3/M5`, [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md), [`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](../guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) | `ALG-04/05`, `ALG-17` | **P1/P3**：`Gift12`, `Gift14`, `Gift60` | `gift-v1-frontend`: `CORE_P1_PRELUDE_SYMBOLS`（预导入符号单一定义）; `gift-cli`: `lsp/server.rs` | `docs/spec/ref/tokens.json`, `llms.txt` | `native_surface_conformance_e2e`, `cross_mod_fmt_lsp_repro_e2e`, `scripts/check_examples_p1.py` |
| **`GIFT-REQ-OPS-01/02/03`** | Code-as-SSOT 24 SVG ISO 42010 零漂移投影（画布仅作受控投影）、Lean 4 全量叶模块（实时版本与数量见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)）、三路 DDC、`giftc docs-sync . --out docs/generated`、`docs-sync --verify-ssot` 与全仓零断链门禁。 | `SPEC-INFO-02`, `ADR-062/066`, [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §2 | `ALG-17..26` | **P1/P2/P3**：全量 Lean 4 模块 `0 sorry`（见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)） | `gift-v1-frontend`: `diagrams/graph_projector.rs`, `diagrams/ast_graph_extract.rs`; `gift-cli`: `docs/docs_publisher.rs`, `ssot/ssot_sync.rs`, `tools/fmt_and_doctor.rs` | 全部 24 张 SVG + `docs/MASTER_STATUS_TABLE.md` + `docs/generated/SSOT_METRICS_SNAPSHOT.md` + `llms.txt` | `inrepo_docs_e2e`, `monorepo_complete_e2e`, `atlas_perf_e2e`, `scripts/check_ssot.py` |
| **`GIFT-REQ-CMP-01`** | **单一装配根与默认最优轮子**：全工作区端口绑定收敛至 `gift.toml` `[bind]` + 34 项 `One-Best-Default` 默认最优轮子、编译期 Coherence 唯一性门禁（零孤儿覆写、菱形隔离、零 RCE 能力预算）与单向自动生成隐藏 `.gift-build/Cargo.toml`。 | `SPEC-M3`, `ADR-065/072`, [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §1, [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) | `ALG-04/05`, `DEL-01..10` | **P1/P3**：`Gift11`（Coherence 唯一性）, `Gift12`, `Gift19` | `gift-v1-frontend`: `workspace/workspace_manifest.rs`, `analysis/coherence_orphan.rs`; `gift-ops`: `pkg_resolver.rs` | `views/01_architecture/arch_module_dependency_dag.svg`, `views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.svg` | `cli_toolchain_e2e`, `nested_generics_effects_e2e`, `workspace_quality_e2e`, `scripts/check_ssot.py` |
| **`GIFT-REQ-CLS-01`** | **全目标后端闭环、三层 SMT Portfolio 与 `GFTREC01` 时间旅行回放**：单主干同步发射 `#![no_std]`（目标派生静态栈界 `<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式 `PTR=4 <= 16 KiB` 仅作档位示例）、`wasm32-wasip2` WIT 与 TS/Py/Go 零漂移 SDK；Stage 5 实行三层 SMT Portfolio + Assume-Guarantee 摘要（与 `GFI1` `proof_hash` 协同，禁 `TrustHole`）；生产/仿真采用 `GFTREC01` 逐比特时间旅行确定性回放。 | `SPEC-M4/M6/M7`, `ADR-060/065`, [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §3, `docs/spec/ref/wire_formats.schema.json` | `ALG-08/09`, `ALG-14..16` | **P1/P2/P3**：`Gift02`, `Gift23`, `Gift37..39`, `Gift63` | `gift-v1-frontend`: `spine/spine_multitarget_emitter.rs`, `codegen/polyglot_sdk_bindgen.rs`, `fuzzers/spine_nostd_live_verifier.rs`; `gift-verifier`: `smt_worker_pool.rs`; `gift-runtime-ledger`: `distributed/dst_1000_harness.rs` | `contracts/{embedded_no_std.rs,component.wit,client.d.ts,client.py,openapi_3_1.json,service.proto}`, `views/03_data_security_and_proofs/wall2_gfc1_proof_dag.svg` | `nostd_workspace_cli_e2e`, `workspace_quality_e2e`, `monorepo_complete_e2e`, `gate66_v28_dst_and_perf` |
| **`GIFT-REQ-EPI-01`** | 设计认识论与词典序约束多目标帕累托统一框架：硬约束可行域 $F$ 必须作为 Priority-1 词典序特例不可妥协，意图边界分解导出唯一帕累托前沿，且四阶段闭环严格归约为两段词典序帕累托优化。 | `SPEC-CONST-00` §1.6, [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), `ADR-072`, `docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md` | `G-20`, `O1..O8`, $\mathcal{T}_2/\mathcal{T}_3/\mathcal{T}_{11}$ | **P1**：`Gift59_ParetoOptimalityFoundations`（`core_ground_is_lexicographic_pareto_special_case`、`intent_boundary_decomposition_unique_frontier`、`four_phase_reduces_to_two_part_lexicographic_pareto`）、`Gift64_Grand16CellAndParetoMasterTheorem` | `gift-cli`: `ssot/ssot_sync.rs`; `gift-v1-frontend`: `unified_lexer.rs`, `unified_cst.rs` | `docs/generated/SSOT_METRICS_SNAPSHOT.md`, `proofs/THEOREM_INDEX.md`, [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md) | `scripts/check_pareto_16cell.py`, `scripts/check_ssot.py`, `inrepo_docs_e2e` |
| **`GIFT-REQ-EB-01`** | **边缘边界 `EB-1`（原生正交语法 vs LLM 预训练先验）**：必须坚守 P-1 零重载 `16+4+2 = 22` 词表与 0 冲突 LL(1) 文法，保留 `when`/`bind` 永久结构收益，禁止为迎合历史统计先验回退冗余关键字；全部 LLM 先验偏移必须由 `< 450`-Token `llms.txt` 与 1-step JSON 诊断修复以摊销 $O(1)$ 成本吸收，并严守 $\mathcal{T}_{11}$ 经验诚实边界。 | `SPEC-CONST-00` §1.6, `SPEC-M1/M2/M5`, [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), `ADR-067/072`, `docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md` | `ALG-01/02`, `INV-01`, `EB-1` | **P1**：`Gift59_ParetoOptimalityFoundations`（`core_ground_is_lexicographic_pareto_special_case`、`amortized_kl_tax_dominated_by_permanent_structural_gain`）、`Gift14`, `Gift56`, `Gift60`, `Gift64` | `gift-v1-frontend`: `v27_unified_lexer.rs`, `v27_unified_cst.rs`; `gift-cli`: `tools/fmt_and_doctor.rs` | `llms.txt`, `docs/spec/ref/tokens.json`, `docs/spec/ref/grammar.ebnf` | `scripts/check_ll1_grammar.py`, `scripts/check_pareto_16cell.py`, `native_surface_conformance_e2e` |
| **`GIFT-REQ-EB-02`** | **边缘边界 `EB-2`（混合自举三区切分 `60% / 30% / 10%`）**：编译器自举必须按 Zone A（`core_m0` ~60% 纯核判定与 Wall 2 复验核）、Zone B（`dist_m2` ~30% 托管增量图遍与诊断渲染）、Zone C（`app_host` ~10% 薄宿主 I/O、LSP 与外部 SMT/后端桥接）正交切分，强制单向依赖与零职责越界。 | `SPEC-CONST-00` §1.6, `SPEC-M6/M7`, [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), `ADR-065/072`, `docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md` | `ALG-09`, `ALG-15/16`, `INV-04`, `EB-2` | **P1**：`Gift59_ParetoOptimalityFoundations`（`eb2_hybrid_three_zone_self_hosting_optimal`）、`Gift02`, `Gift20`, `Gift57`, `Gift63`, `Gift64` | `gift-kernel-checker`, `gift-verifier`, `gift-v1-frontend`, `gift-security`, `gift-ops` | `views/01_architecture/arch_zone_security_topology.svg`, `views/03_data_security_and_proofs/wall2_gfc1_proof_dag.svg` | `scripts/check_pareto_16cell.py`, `monorepo_complete_e2e`, `nostd_workspace_cli_e2e` |
| **`GIFT-REQ-EB-03`** | **边缘边界 `EB-3`（分阶段工程切线）**：必须严格按 `v0.1` 五目标垂直脊柱 $\to$ `v0.5` 生产核心与 Zone A 首批自举 $\to$ `v1.0` 全生态与完整 `EB-2` 混合自举单调推进，并维持每阶段单调健全性；`v0.1` 闭环未全绿前严禁向主干合入横向扩张特性。 | `SPEC-CONST-00` §1.6, [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), [`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md), [`ENGINEERING_ROADMAP_45_CLOSURE.md`](./ENGINEERING_ROADMAP_45_CLOSURE.md) | `ALG-01..09`, `EB-3` | **P1**：`Gift59_ParetoOptimalityFoundations`（`eb3_vertical_spine_monotonic_soundness`）、`Gift48`, `Gift58`, `Gift64` | 11-Crate 工作区纵贯主干（`gift-v1-frontend` $\to$ `gift-kernel-checker` $\to$ `gift-verifier` $\to$ `gift-vm` $\to$ `gift-cli`） | [`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md), `docs/generated/SSOT_METRICS_SNAPSHOT.md` | `scripts/check_ssot.py`, `scripts/check_ll1_grammar.py`, `scripts/check_pareto_16cell.py`, `scripts/gen_ssot_projections.py`, `single_spine_oracle_e2e` |
| **`GIFT-REQ-CLO-01`** | **全量 Lean 4 边界与自举闭合总门禁**：必须将 16 单元主定理、词典序硬底座特例、摊销 KL 税支配、意图边界唯一前沿分解、四阶段归约、`EB-2` 混合三区自举最优与 `EB-3` 垂直脊柱单调健全性统一闭合为全量总定理，并通过 `AxiomCheck` 零自定义公理、零 `unsafe` 与 `0 sorry` 审计。 | `SPEC-CONST-00` §1.6, [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), `ADR-072`, `docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md` | `G-01..20`, `EB-1..3` | **P1**：`Gift64_Grand16CellAndParetoMasterTheorem`（`grand_full_boundary_and_self_hosting_closure`、`grand_lexicographic_and_edge_boundary_closure`）、`Gift59_ParetoOptimalityFoundations`、`Audit.AxiomCheck` | `gift-verifier`, `gift-kernel-checker`, `gift-cli`: `ssot/ssot_sync.rs` | `proofs/THEOREM_INDEX.md`, `docs/generated/SSOT_METRICS_SNAPSHOT.md`, [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md) | `scripts/check_pareto_16cell.py`, `scripts/verify_lean_zero_sorry.sh`, `monorepo_complete_e2e` |

## 2. 反向可追溯索引（`ADR-073` / `ADR-074` / `EB-1..3` / 核心架构规范 / Lean 4 全量边界闭合定理 $\to$ `GIFT-REQ-*`）

| 溯源对象（决策 / 边界 / 规范 / Lean 4 定理） | 规范载体与模块位置 | 关联需求 ID（反向映射） | 验证与门禁锚点 |
| :--- | :--- | :--- | :--- |
| **`ADR-073`**（词典序约束多目标帕累托统一理论与三大边缘边界锁定） | [`docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) | `GIFT-REQ-EPI-01`, `GIFT-REQ-EB-01`, `GIFT-REQ-EB-02`, `GIFT-REQ-EB-03`, `GIFT-REQ-CLO-01` | `scripts/check_ssot.py`, `scripts/check_pareto_16cell.py` |
| **`ADR-074`**（全局语法精炼与人机 LSP 帕累托决策） | [`docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) | `GIFT-REQ-SYN-04`, `GIFT-REQ-LSP-01`, `GIFT-REQ-STD-01`, `GIFT-REQ-LEX-01`, `GIFT-REQ-SYN-01`, `GIFT-REQ-INC-01/02` | `scripts/check_ssot.py`, `scripts/check_ll1_grammar.py`, `cross_mod_fmt_lsp_repro_e2e` |
| **6 项三方双赢语法优化（`ADR-074`）** | [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](../architecture/SINGLE_SPINE_COMPILER_SPEC.md) §1.5 / §9.1 · `crates/gift-v1-frontend`（`surface_desugarer.rs`, `unified_cst.rs`） | `GIFT-REQ-SYN-04`, `GIFT-REQ-LEX-01`, `GIFT-REQ-SYN-01`, `GIFT-REQ-EB-01` | `scripts/check_ll1_grammar.py`, `scripts/check_examples_p1.py`, `native_surface_conformance_e2e`, `single_spine_oracle_e2e` |
| **LSP 实时联想补全、错误恢复与有界内存治理** | [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](../architecture/SINGLE_SPINE_COMPILER_SPEC.md) §6.3 / §9.1 · `crates/gift-cli/src/lsp/server.rs` | `GIFT-REQ-LSP-01`, `GIFT-REQ-INC-01/02`, `GIFT-REQ-STD-01` | `cross_mod_fmt_lsp_repro_e2e`, `cli_toolchain_e2e` |
| **全局十域意图与语法图谱（`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`）** | [`docs/guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](../guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) | `GIFT-REQ-SYN-04`, `GIFT-REQ-STD-01`, `GIFT-REQ-EB-01`, `GIFT-REQ-EPI-01` | `scripts/check_ssot.py`, `scripts/check_examples_p1.py`, `inrepo_docs_e2e` |
| **`CORE_P1_PRELUDE_SYMBOLS`**（P-1 核心预导入符号单一来源） | `crates/gift-v1-frontend`（前端符号表） · `crates/gift-cli/src/lsp/server.rs`（LSP 联想源） · [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) | `GIFT-REQ-STD-01`, `GIFT-REQ-LSP-01`, `GIFT-REQ-SYN-04` | `native_surface_conformance_e2e`, `cross_mod_fmt_lsp_repro_e2e`, `scripts/check_examples_p1.py` |
| **`EB-1`**（原生正交 22 词语法 vs 通用 LLM 预训练先验边界） | [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §3 · `docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md` | `GIFT-REQ-EB-01`, `GIFT-REQ-LEX-01`, `GIFT-REQ-SYN-01` | `scripts/check_ll1_grammar.py`, `llms.txt` (`< 450` Token) |
| **`EB-2`**（混合自举三区切分 `60% / 30% / 10%` 边界） | [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §4 · `docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md` | `GIFT-REQ-EB-02`, `GIFT-REQ-VER-02`, `GIFT-REQ-BND-01/02/03` | `monorepo_complete_e2e`, `nostd_workspace_cli_e2e` |
| **`EB-3`**（`v0.1` 垂直脊柱 / `v0.5` 生产核心 / `v1.0` 全生态阶段切线） | [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §5 · [`V01_VERTICAL_SPINE_CHECKLIST.md`](../architecture/V01_VERTICAL_SPINE_CHECKLIST.md) · [`ENGINEERING_ROADMAP_45_CLOSURE.md`](./ENGINEERING_ROADMAP_45_CLOSURE.md) | `GIFT-REQ-EB-03`, `GIFT-REQ-OPS-01/02/03` | 4 项 Python 静态门禁 (`G1`–`G4`), `single_spine_oracle_e2e` |
| **单一装配根、零漂移投影与全目标闭环规范** | [`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) | `GIFT-REQ-CMP-01`, `GIFT-REQ-OPS-01/02/03`, `GIFT-REQ-INC-01/02`, `GIFT-REQ-CLS-01` | `scripts/check_ssot.py`, `nostd_workspace_cli_e2e`, `workspace_quality_e2e`, `inrepo_docs_e2e` |
| **认识论与意图边界指南** | [`docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](../guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md) | `GIFT-REQ-EPI-01`, `GIFT-REQ-EB-01`, `GIFT-REQ-EB-02`, `GIFT-REQ-CLO-01` | `scripts/check_ssot.py`, `inrepo_docs_e2e` |
| **`core_ground_is_lexicographic_pareto_special_case`** | `proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean` | `GIFT-REQ-EPI-01`, `GIFT-REQ-EB-01`, `GIFT-REQ-CLO-01` | `Audit.AxiomCheck`, `scripts/check_pareto_16cell.py` |
| **`amortized_kl_tax_dominated_by_permanent_structural_gain`** | `proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean` | `GIFT-REQ-EB-01`, `GIFT-REQ-CLO-01` | `Audit.AxiomCheck`, `scripts/check_pareto_16cell.py` |
| **`intent_boundary_decomposition_unique_frontier`** | `proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean` | `GIFT-REQ-EPI-01`, `GIFT-REQ-CLO-01` | `Audit.AxiomCheck`, `scripts/check_pareto_16cell.py` |
| **`four_phase_reduces_to_two_part_lexicographic_pareto`** | `proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean` | `GIFT-REQ-EPI-01`, `GIFT-REQ-CLO-01` | `Audit.AxiomCheck`, `scripts/check_pareto_16cell.py` |
| **`eb2_hybrid_three_zone_self_hosting_optimal`** | `proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean` | `GIFT-REQ-EB-02`, `GIFT-REQ-CLO-01` | `Audit.AxiomCheck`, `scripts/check_pareto_16cell.py` |
| **`eb3_vertical_spine_monotonic_soundness`** | `proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean` | `GIFT-REQ-EB-03`, `GIFT-REQ-CLO-01` | `Audit.AxiomCheck`, `scripts/check_pareto_16cell.py` |
| **`grand_full_boundary_and_self_hosting_closure`** | `proofs/lean4/Gift/Integration/Gift64_Grand16CellAndParetoMasterTheorem.lean` | `GIFT-REQ-CLO-01`, `GIFT-REQ-EPI-01`, `GIFT-REQ-EB-01`, `GIFT-REQ-EB-02`, `GIFT-REQ-EB-03` | `Audit.AxiomCheck`, `scripts/verify_lean_zero_sorry.sh`, `scripts/check_pareto_16cell.py` |

## 3. 历史工程义务与现行消费者映射

本节登记历史编号的承接关系、实施所有者和验收义务。每行末列关联 [OPEN_GAPS.md §3.8](../../OPEN_GAPS.md#38-历史义务的现行状态与验收边界) 中的唯一现行状态。历史完成措辞及测试数量保留为当时声明，当前验收须绑定源码内容、依赖锁、工具链、目标、编译参数和产物摘要。一个历史编号涉及多个责任域时，只有各项证据全部成立才能关闭。

### 3.1 来源与历史边界

- `H45` 来自 [历史 45 项台账 §2](./ENGINEERING_ROADMAP_45_CLOSURE.md#2-全部-45-项历史工程条目精要台账)，其路径首次可达提交为 `ffaee6d5`，最近修改提交为 `5b69f340e567d26ca619f0dc9c3979290bd5f7d4`。本矩阵追加前的最近修改提交为 `9a2835f1c5da1ff785d9bf65be9754ccb5c0a421`。这些提交定位记录来源，具体能力首次实现的提交仍按文件历史逐项核对。
- `W37`、`W38`、`W39` 来自外部执行规格 `Gift_Unified_Monorepo_Wave37_39_Master_Architecture_And_Execution_Spec_20261129.md` 的 §11.2–11.4，内容 SHA-256 为 `5b19b64d564a0421ac4681571cdd2c57d733e688d4efdf10c22778ae46fc2756`。`W39-S1` 至 `W39-S6` 按原规格六个步骤编号。规格中的旧目录名映射到实际所有者，源码映射统一承接现行 `GFTSPAN2`。
- 本次历史扫描基线为 `6d94d232674f28506e6a784b38f30a195c403a7d`，本地全部 refs 可达提交共 1,581 个，当前 HEAD 可达提交共 372 个。其他端点为 `main` / `origin/main` / `origin/HEAD` 的 `b70912ae61ba27dedbe211205f872e93f7cee46d`，以及 `origin/chore/dedupe-failure-inspection-tests` 的 `139666fef3aeb18fcf6b50128298e43cdf98fa91`。逐提交行为审查的当前状态见 `GIFT-GAP-HISTORY`。
- 承接的历史锚点包括 `23aac532` 的 GAP-01–03 声明、`2876dcae` 的布局与特性隔离、`0c8fe181` 的验证集、`4c9a5e21` 的 CLI/调试/标准库和 `6d94d232` 的后续执行修复。锚点仅用于检索相关代码和证据。原始 ADR 的取代链由 [ADR_LINEAGE_MASTER.md](../adr/ADR_LINEAGE_MASTER.md) 拥有。

### 3.2 历史 45 项逐项承接

`GIFT-REQ-*` 表示本文件 §1 的现行需求。所有者使用当前 crate 和子域，公开消费者与验收产物必须一同复核。

| 历史 ID | 现行需求与责任所有者 | 公开消费者及必需验收证据 | 状态引用 |
| :--- | :--- | :--- | :--- |
| `H45-01` | `GIFT-REQ-EB-03`，frontend 布局与 Cargo 工作区 | 默认依赖闭包、最小公开 IR API、拆分收益与无环图，依现行裁决决定物理拆分 | `GIFT-GAP-TOPOLOGY` |
| `H45-02` | `GIFT-REQ-SYN-01`，frontend 统一 CST/降级 | 所有公开 check/build/run 调用者迁入主干后，旧文件引用闭包归零 | `GIFT-GAP-SEMANTICS` |
| `H45-03` | `GIFT-REQ-SYN-01`，frontend 主干 | 原生语料经词法、CST、类型、VM/Rust-0 的正负与边界对拍 | `GIFT-GAP-SEMANTICS` |
| `H45-04` | `GIFT-REQ-OPS-01/02/03`，gift-ops | 运维 CLI 真实调用、退出码与持久状态读回，原 TS 消费者迁移清单 | `GIFT-GAP-HISTORY` |
| `H45-05` | `GIFT-REQ-VER-02`，gift-kernel-checker | 旧核退役引用闭包与新核证书拒绝/接受证据，ADR-070 继承链 | `GIFT-GAP-HISTORY` |
| `H45-06` | `GIFT-REQ-TYP-01`，Stage 3 | 范式错误经 giftc check 的精准诊断和 source span | `GIFT-GAP-SEMANTICS` |
| `H45-07` | `GIFT-REQ-VER-02`，gift-verifier | giftc build 最终产物独立验证，跨文件调用、同名符号和资源累计 | `GIFT-GAP-WALL2` |
| `H45-08` | `GIFT-REQ-MEM-01/02/03`，MIR 所有权/优化 | Perceus 唯一所有权复用与索引擦除前后值、效果和内存证据 | `GIFT-GAP-SEMANTICS` |
| `H45-09` | `GIFT-REQ-BND-01/02/03`，gift-client-wasm | 锁定目标和优化参数下的 Wasm 大小、实际 UI 消费与 ABI 往返 | `GIFT-GAP-TARGETS` |
| `H45-10` | `GIFT-REQ-SYN-01` / `GIFT-REQ-CLO-01`，Lean Frontend 域 | 文法检查与锁定 Lean 内核构建、声明公理审计的同树证据 | `GIFT-GAP-PROOFS` |
| `H45-11` | `GIFT-REQ-VER-03`，gift-cli 诊断 | --llm-compact 在失败入口返回精确码、span、修复信息和退出状态 | `GIFT-GAP-TOOLS` |
| `H45-12` | `GIFT-REQ-CLS-01`，frontend 迁移与 gift-cli | migrate 前后 AST/合同映射及值和效果一致性，歧义失败关闭 | `GIFT-GAP-HISTORY` |
| `H45-13` | `GIFT-REQ-SYN-03`，workspace_manifest / linker | 跨包别名、可见性、菱形依赖及循环的正负端到端案例 | `GIFT-GAP-SEMANTICS` |
| `H45-14` | `GIFT-REQ-CMP-01`，gift-ops 解析与 gift-security 能力 | gift.lock 可复现解析、依赖变更失效和运行态预算拒绝 | `GIFT-GAP-CAPABILITIES` |
| `H45-15` | `GIFT-REQ-STD-01`，docs/spec/ref 所有者 | 文法、符号、诊断及线协议的所有消费者从同源读取，变更触发真实拒绝 | `GIFT-GAP-VERIFICATION` |
| `H45-16` | `GIFT-REQ-STD-01`，StdBinding / 标准库执行 | 原 30 模块承接至现行标准库，各导出纯值或效果轨迹差分 | `GIFT-GAP-STDLIB` |
| `H45-17` | `GIFT-REQ-BND-01/02/03`，gift-runtime-ledger 持久化 | WAL 提交确认、fsync、重启及逐提交边界断电恢复读回 | `GIFT-GAP-PERSISTENCE` |
| `H45-18` | `GIFT-REQ-BND-01/02/03`，runtime 与装配根 | 生产 GSP2 内嵌、SIGTERM 排空与取消后已提交前缀读回 | `GIFT-GAP-PERSISTENCE` |
| `H45-19` | `GIFT-REQ-CLS-01`，frontend SDK/FFI 与 Zone C | 跨进程多语言实际请求响应、畸形输入、超时和错误传播 | `GIFT-GAP-CAPABILITIES` |
| `H45-20` | `GIFT-REQ-LSP-01`，gift-cli LSP / 增量引擎 | 100K LOC 编辑冷/热延迟、p95、内存界及关闭回收，绑定机器与语料 | `GIFT-GAP-TOOLS` |
| `H45-21` | `GIFT-REQ-CLS-01`，统一验收所有者 | 公开入口全语料、Rust 原生产物执行与失败语义差分 | `GIFT-GAP-VERIFICATION` |
| `H45-22` | `GIFT-REQ-VER-02`，gift-verifier | 历史三依赖合同按现行 {syn, sha2} 承接，Cargo/lock 独立闭包与凭据 | `GIFT-GAP-WALL2` |
| `H45-23` | `GIFT-REQ-OPS-01/02/03`，图谱投影器 | docs-sync 从工作区元数据生成实际架构及边关系，变更后验证漂移 | `GIFT-GAP-HISTORY` |
| `H45-24` | `GIFT-REQ-OPS-01/02/03`，文档治理 | 历史流水账的逐条现行承接、日期与证据出处 | `GIFT-GAP-HISTORY` |
| `H45-25` | `GIFT-REQ-EB-03`，仓库布局治理 | 跟踪文件及产物路径的命名卫生、公开内容扫描 | `GIFT-GAP-HISTORY` |
| `H45-26` | `GIFT-REQ-VER-02`，SMT worker / 证书检查 | 实际 cvc5/Z3 有界进程池、支持片段 Alethe 导入及伪证书拒绝 | `GIFT-GAP-PROOFS` |
| `H45-27` | `GIFT-REQ-OPS-01/02/03`，引导构建所有者 | 独立引导编译与同源产物收敛、路径重映射，保留输入和产物摘要 | `GIFT-GAP-SUPPLYCHAIN` |
| `H45-28` | `GIFT-REQ-BND-01/02/03`，gift-security | zeroize 最终汇编与目标机器 dudect 实测，编译参数与样本绑定 | `GIFT-GAP-SUPPLYCHAIN` |
| `H45-29` | `GIFT-REQ-CLS-01`，VM/插件与 comptime 所有者 | GFPLG1 规范字节、解码拒绝、气隙执行及资源耗尽合同 | `GIFT-GAP-TARGETS` |
| `H45-30` | `GIFT-REQ-CMP-01`，gift-ops pkg_resolver | PubGrub 真消费者、不可解解释、离线 sysroot 校验和锁重放 | `GIFT-GAP-STDLIB` |
| `H45-31` | `GIFT-REQ-LSP-01`，gift-cli 与编辑器集成 | VS Code/Tree-sitter/DAP 的安装产物、文法及真实协议会话 | `GIFT-GAP-TOOLS` |
| `H45-32` | `GIFT-REQ-BND-01/02/03`，DST 调度/缩例 | .dst.gift 注入失败，确定性重放与 ddmin 后仍复现同一违反 | `GIFT-GAP-PERSISTENCE` |
| `H45-33` | `GIFT-REQ-MEM-01/02/03`，目标后端与独立验证 | ARM Cortex-M / RISC-V 编译、ELF 栈证据及真实目标预算 | `GIFT-GAP-TARGETS` |
| `H45-34` | `GIFT-REQ-BND-01/02/03`，关系查询与 Zone C DB | Postgres/SQLite 参数化 SQL、租户隔离、越权拒绝与持久读回 | `GIFT-GAP-CAPABILITIES` |
| `H45-35` | `GIFT-REQ-OPS-01/02/03`，发布所有者 | cargo-dist 归档、签名/透明日志验证及浏览器 Playground 实际消费者 | `GIFT-GAP-SUPPLYCHAIN` |
| `H45-36` | `GIFT-REQ-CLS-01`，GFTREC01 recorder/replayer | 生产录制、脱敏、giftc replay 逐步状态及效果顺序对拍 | `GIFT-GAP-PERSISTENCE` |
| `H45-37` | `GIFT-REQ-MEM-01/02/03`，编译请求/资源计量 | 深度、展开与内存预算在所有入口一致，极值输入确定性拒绝 | `GIFT-GAP-SEMANTICS` |
| `H45-38` | `GIFT-REQ-OPS-01/02/03`，平台 CI 所有者 | ARM64 / Windows MSVC / Linux musl 的锁定环境构建与执行报告 | `GIFT-GAP-TARGETS` |
| `H45-39` | `GIFT-REQ-BND-01/02/03`，结构化并发 / Zone C | Tokio/Embassy 实际执行、超时取消、资源回收与四态传播 | `GIFT-GAP-CAPABILITIES` |
| `H45-40` | `GIFT-REQ-BND-01/02/03`，MIR CPS / 持久化 | PersistedCps 状态机发射与多次重启只重放提交前缀 | `GIFT-GAP-PERSISTENCE` |
| `H45-41` | `GIFT-REQ-BND-01/02/03`，FFI 防火墙/装配根 | 外部 panic、畸形字节与 Untrusted 校验失败的跨区拒绝 | `GIFT-GAP-CAPABILITIES` |
| `H45-42` | `GIFT-REQ-BND-01/02/03`，gift-security / KMS 端口 | GFENV1 规范向量、密钥销毁后读回失败、真实 KMS/HSM 权限与审计 | `GIFT-GAP-EXTERNAL` |
| `H45-43` | `GIFT-REQ-INC-01/02`，Salsa/GFI1 / 磁盘缓存 | 跨进程缓存重用、依赖变化失效、破损恢复及并发提交 | `GIFT-GAP-TOOLS` |
| `H45-44` | `GIFT-REQ-CLS-01`，fuzz 语料所有者 | cargo-fuzz/libFuzzer 实际预算运行、最小失败语料和回归归档 | `GIFT-GAP-VERIFICATION` |
| `H45-45` | `GIFT-REQ-CLS-01`，黑盒一致性/DST | 编译器无关测试、72 小时运行及调度种子、事件和失败计数 | `GIFT-GAP-VERIFICATION` |

### 3.3 执行规格逐轨承接

下表使用原规格任务 ID 作为历史检索键。实现路径服从本矩阵的当前所有者。高层函数值和宿主效果属于 Stage 6 VM，现有 GFVM1 的任何扩展须独立完成版本化字节码、Lean 与拒绝语义验收。

| 历史 ID | 现行需求与责任所有者 | 公开消费者及必需验收证据 | 状态引用 |
| :--- | :--- | :--- | :--- |
| `W37-T1` | `GIFT-REQ-EB-03`，Cargo feature 所有者 | 默认/无默认/专项特性依赖闭包与对应命令，链接器选择可复现测量 | `GIFT-GAP-TOPOLOGY` |
| `W37-T2` | `GIFT-REQ-CLS-01`，Rust-0 主干/三区 | 同一计划的单 crate/三区编译执行、原业务算术及正确入口与目标门控 | `GIFT-GAP-SEMANTICS` |
| `W37-T3` | `GIFT-REQ-MEM-01/02/03`，MIR 外提 | helper 与新调用真实进入产物，效果/早退保持及全图栈重算 | `GIFT-GAP-OUTLINING` |
| `W37-T4` | `GIFT-REQ-CLO-01`，Lean Integration 域 | Gift70 内核构建、抽象模型至实现的对应及当前字节协议对拍 | `GIFT-GAP-PROOFS` |
| `W37-T5` | `GIFT-REQ-CMP-01`，CLI/解析器/Zone C | 锁定 wheel 的正常入口真实调用，production 特性组合拒绝/接受 | `GIFT-GAP-STDLIB` |
| `W37-T6` | `GIFT-REQ-STD-01`，gift-codec standards | 九项标准的支持范围、正式向量、边界/畸形输入及实际消费者 | `GIFT-GAP-STDLIB` |
| `W37-T7` | `GIFT-REQ-STD-01`，security/numerics/ops | Unicode、HKDF、HTTP 签名、UCUM、观测标准的实际消费与规范向量 | `GIFT-GAP-STDLIB` |
| `W37-T8` | `GIFT-REQ-CLS-01`，CLI scaffold/build | 五类 new/init、目标编译与执行/库 API harness，四例实际执行 | `GIFT-GAP-VERIFICATION` |
| `W37-T9` | `GIFT-REQ-LSP-01`，REPL/DAP | 共享类型推断与正式 VM 调试，反向步进、变量脱敏和失败 cell 原子性 | `GIFT-GAP-TOOLS` |
| `W37-T10` | `GIFT-REQ-CLS-01`，统一验收所有者 | WF-01–12 分项行为与精确诊断，报告绑定输入和产物 | `GIFT-GAP-VERIFICATION` |
| `W38-T1` | `GIFT-REQ-SYN-01`，统一 CST / canonical Program | 结构化 Fn、Lambda、方法/默认值/不变量贯通，文法恢复和冲突验收 | `GIFT-GAP-SEMANTICS` |
| `W38-T2` | `GIFT-REQ-TYP-01`，THIR/MIR/Stage 5 | 真实函数类型、显式接收者、捕获拒绝、不变量义务与完整调用语义 | `GIFT-GAP-SEMANTICS` |
| `W38-T3` | `GIFT-REQ-CLS-01`，Rust-0 发射器 | 由同一签名发射函数值、有限目标间接调用与方法，独立验证最终代码 | `GIFT-GAP-SEMANTICS` |
| `W38-T4` | `GIFT-REQ-CLS-01`，Stage 6 VM / capability policy | 函数帧、签名拒绝、效果与能力单调衰减，字节码版本边界 | `GIFT-GAP-CAPABILITIES` |
| `W38-T5` | `GIFT-REQ-STD-01`，VM intrinsic 前半域 | 数学、文本、字节、浮点、路径、JSON、正则等逐符号结果与燃料 | `GIFT-GAP-STDLIB` |
| `W38-T6` | `GIFT-REQ-STD-01`，VM intrinsic 后半域 | 密码、集合、安全、CPS、内存、观测、Saga 等逐符号结果与燃料 | `GIFT-GAP-STDLIB` |
| `W38-T7` | `GIFT-REQ-CMP-01`，Rust-0 标准库发射 | 按需裁剪双模式实现、正常/错误返回与依赖闭包 | `GIFT-GAP-STDLIB` |
| `W38-T8` | `GIFT-REQ-CLS-01`，标准库差分所有者 | 全部模块纯值规范序列化、效果请求/响应轨迹及后端支持范围 | `GIFT-GAP-VERIFICATION` |
| `W38-T9` | `GIFT-REQ-LSP-01`，正式 VM 调试接口 | 检查点资源界、精确帧/变量表、反向重放和脱敏 | `GIFT-GAP-TOOLS` |
| `W38-T10` | `GIFT-REQ-CMP-01`，runtime-ledger Zone C | 生产能力注册、真实 provider 调用、默认拒绝、超时与取消 | `GIFT-GAP-CAPABILITIES` |
| `W39-S1` | `GIFT-REQ-EB-03`，frontend IR 公开接口 | 最小只读 API 闭包与反向依赖测量，形成拆分裁决 | `GIFT-GAP-TOPOLOGY` |
| `W39-S2` | `GIFT-REQ-OPS-01/02/03`，图谱域 | 图谱公开 API 和消费者迁移证据，再决定独立 crate | `GIFT-GAP-TOPOLOGY` |
| `W39-S3` | `GIFT-REQ-CLS-01`，fuzz 域 | 专项语料和测试消费者闭包、默认构建隔离与迁移测量 | `GIFT-GAP-TOPOLOGY` |
| `W39-S4` | `GIFT-REQ-CLS-01`，interop 域 | FFI/lifter/bindgen API 闭包和真实跨进程调用，再决定拆分 | `GIFT-GAP-TOPOLOGY` |
| `W39-S5` | `GIFT-REQ-EB-03`，工作区治理 | Cargo、boundary manifest、domain ownership、锁与门禁的同一事务 | `GIFT-GAP-TOPOLOGY` |
| `W39-S6` | `GIFT-REQ-OPS-01/02/03`，发布所有者 | 完整验收、双归档摘要、签发及外部分发读回 | `GIFT-GAP-SUPPLYCHAIN` |

### 3.4 证据结案合同

每项证据记录应包含义务 ID、消费者入口、源码内容摘要、锁文件摘要、工具链版本、目标与参数、产物摘要、执行结果及适用范围。性能证据另含机器、语料、冷/热条件和分位数。失败、超时、跳过与外部阻塞单独记录。纯计算比较规范值，效果比较类型化请求、响应及持久状态。抽象模型定理、静态检查、编译、执行和外部服务接受分别签发其覆盖范围。当前变更只有在对应消费者完成验收后才能更新状态。

## 知识图谱关联边

- [OPEN_GAPS.md](../../OPEN_GAPS.md) — 唯一现行状态与关闭规则。
- [ENGINEERING_ROADMAP_45_CLOSURE.md](./ENGINEERING_ROADMAP_45_CLOSURE.md) — 历史编号及原始切线。
- [ADR_LINEAGE_MASTER.md](../adr/ADR_LINEAGE_MASTER.md) — 规范取代链。
- [WAVE37_39_CLOSEOUT_DECISIONS.md](../architecture/WAVE37_39_CLOSEOUT_DECISIONS.md) — 当前编译数据流、边界与物理拆分前置条件。
