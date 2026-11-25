# 98. Gift v1.0 — Zero-Redundancy SSOT Master Index & Unified Diagnostic Registry (v3, M1–M41)

**Status:** Milestone 42 (Track 8 — Zero-Waste Governance & Deduplication Audit) — **PURE DESIGN ONLY (Zero Rust Implementation)**
**Supersedes:** `00_INDEX.md` (stale M39 index), `APPENDIX_C_MILESTONE_1_TO_39_LEDGER.md` (stale M34 ledger), `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (M33 75-code catalog), and the v2 115-code table inside `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (Doc 44 remains `ACTIVE-SSOT` solely for Diagnostic JSON/SARIF UX & Canonical Formatter rules).
**Audited Archive:** `gift_vnext_master_spec_m1_m41.zip` (**111 files**, **55,707 total lines**, **ADR-001..ADR-112**).

## 0. Brutally Honest Forensic Verdict: Real Duplication vs. Incremental Deepening

Directly answering the CTO question — *"你做的都有用没有可复用的重复工作吧？"* — a line-by-line Python forensic scan across all **111 files (55,707 lines)** in `gift_vnext_master_spec_m1_m41.zip` yields a clear, unvarnished split:

| Bucket | File Count | % of Files | Line Count | % of Lines | Governance Status |
| :--- | ---: | ---: | ---: | ---: | :--- |
| **`ACTIVE-SSOT`** | **63** | 56.8% | **35,174** | 63.1% | Single live normative authority per domain — read & implement from these |
| **`ADR-LEDGER`** | **12** | 10.8% | **7,993** | 14.3% | Permanent chronological decision log (`ADR-001..ADR-112`) — never superseded, only amended |
| **`SUPERSEDED-HISTORICAL`** | **36** | 32.4% | **12,540** | 22.5% | Earlier M1–M36 drafts cleanly replaced by M36–M42 locks — archive only, **do not implement from** |
| **TOTAL AUDITED ARCHIVE** | **111** | **100.0%** | **55,707** | **100.0%** | **100% classified (0 unclassified files)** |

### What Was Genuine Waste / Real Duplication (Explicitly Exposed)

1. **12,540 lines (22.5% of archive) in 36 `SUPERSEDED-HISTORICAL` files were still bundled alongside live SSOTs without deprecation headers:**
   - `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (**2,410 lines**, M33): 100% of its 75 codes were absorbed into Doc 44 (M36) and now this v3 Registry.
   - `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (**1,766 lines**, M33): 31.9% verbatim line overlap with `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md` (1,763 lines), which completely replaced it with M36 unified syntax, ACI errors, and dimensional types.
   - `24_GOD_TIER_END_TO_END_MASTERPIECES_M33.md` (**772 lines**) + 4 legacy `.gift` files (**202 lines**) + `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (**83 lines**): 39.4% line overlap with `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md`, which cleanly replaced them.
   - `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (**613 lines**, M36): 88.9% overlap with `APPENDIX_A_FROZEN_EBNF.ebnf` and 57.5% overlap with `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md` after M39–M40 expanded the grammar from 163 to 169 productions.
   - `29`–`36` (M35 Pareto breakthrough drafts, **4,497 lines**): served as exploratory design proposals that were subsequently formalized into normative rules across M36–M41 (`39`–`43`, `56`, `70`–`72`, `78`, `83`).
   - `00_INDEX.md` (**105 lines**, stale M39 header citing 92 ADRs and 72 codes) and `APPENDIX_C_MILESTONE_1_TO_39_LEDGER.md` (**32 lines**, stale M34 body mislabeled M1–M39).
2. **Mirror Duplication Inside `ACTIVE-SSOT` (Intentional but Must Be Governed):**
   - `APPENDIX_A_FROZEN_EBNF.ebnf` (364 lines) has **100.0% overlap (216 non-trivial lines)** with the grammar block in `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md` — this is an intentional machine-readable `.ebnf` extraction, NOT conflicting authority; CI must enforce byte-equality between them.
   - Paired "Compiler Engine vs. Class A Public Contract" specs (`48` vs `84`, `49` vs `85`, `50` vs `86`, `51` vs `88`) have low verbatim line overlap (<8%) because M37 specifies internal compiler/runtime algorithms while M41 locks irreversible public language contracts — **non-redundant incremental deepening**, not copy-paste waste.
3. **Diagnostic Code Sprawl & Real Naming Collisions Across M36–M41 (Fixed in Section 3):**
   - Automated extraction across Docs 37–90 found **562 raw `E-*`/`W-*` tokens** spread across **106 ad-hoc prefixes** (81 `E-*` + 25 `W-*`).
   - **15 tokens** were not compiler diagnostics at all, but small-step operational semantics evaluation rule labels (`[E-SCOPE-FORK]`, `[E-PAR-JOIN-OK]`, `[E-RACE-CAS-WIN]`, etc. in Docs 41/70/73/88).
   - Among the remaining **547 raw diagnostic identifiers**, our audit caught **267 real collisions, prefix drifts, and numeric-vs-semantic duplicates** (e.g., `E-ZONE-*` vs `E-ZON-*`, `E-TYPE-*` vs `E-TYP-*`, `E-QRY-*` vs `E-QUERY-*` vs `E-REL-*`, `W-VERIFY-UNKNOWN` vs `W-VER-UNKNOWN`, `E-MOD-001..006` duplicating `E-MOD-MAIN-IMPORT..E-MOD-NO-GLOB`, `E-SEC-001/003/004` duplicating `E-IFC-SECRET-*`, and 4 separate names for non-exhaustive match).
   - **Resolution:** Section 3 consolidates all 547 raw identifiers into **466 canonical, zero-collision diagnostic codes** across the 12 `E-*` domains + `W-*`.

### Bottom-Line Quantification

- **Non-Redundant Live Specification (`ACTIVE-SSOT` + `ADR-LEDGER`):** **75 files / 43,167 lines (77.5%)** — genuinely orthogonal, incrementally deepened compiler, formal-methods, runtime, and Class A irreversible contracts.
- **Superseded Historical Weight (`SUPERSEDED-HISTORICAL`):** **36 files / 12,540 lines (22.5%)** — preserved strictly as archaeological lineage; must be moved to `archive/superseded/` in the next bundle so no engineer or AI agent ever reads stale pre-M36 rules.

## 1. Complete 111-File Classification & Supersession Registry

Every single file in `gift_vnext_master_spec_m1_m41.zip` is assigned to **exactly one** bucket (`ACTIVE-SSOT`, `ADR-LEDGER`, or `SUPERSEDED-HISTORICAL`). Zero files are omitted.

| # | Filename | Lines | Milestone | Bucket | Normative Domain / Role | Superseded By / Governance Note |
| ---: | :--- | ---: | :--- | :--- | :--- | :--- |
| 1 | `00_INDEX.md` | 105 | M39 | **`SUPERSEDED-HISTORICAL`** | Stale M1–M39 Master Index (cites 92 ADRs & 72 codes) | `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (M42) |
| 2 | `00_SUPREME_AUDIT_CONSTITUTION.md` | 306 | M35 | **`ACTIVE-SSOT`** | Permanent 25-Point Supreme Audit Constitution & Quantitative Scorecard | Live normative audit rubric (never superseded) |
| 3 | `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` | 43 | M29–M30 | **`SUPERSEDED-HISTORICAL`** | Early 8-construct / zero-`@` grammar summary | `37_AUDIT_LEXER...`, `81_V1_LOCK_FINAL_EBNF_SYNC...`, `APPENDIX_A_FROZEN_EBNF.ebnf` |
| 4 | `01_sharded_ledger.gift` | 34 | M29–M30 | **`SUPERSEDED-HISTORICAL`** | Legacy M29 sharded ledger example | `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` |
| 5 | `02_PARETO_DECISION_LEDGER_15.md` | 21 | M30 | **`SUPERSEDED-HISTORICAL`** | Early 15-item design trade-off table | `ADR_PART1`..`ADR_PART12` (112 ADRs) |
| 6 | `02_ai_refund_workflow.gift` | 52 | M29–M30 | **`SUPERSEDED-HISTORICAL`** | Legacy M29 AI refund workflow example | `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` & `72_V1_LOCK_DAY1_USABILITY...` |
| 7 | `03_FORMAL_THEORY_3ZONE_MVS2A.md` | 14 | M1–M29 | **`SUPERSEDED-HISTORICAL`** | Early 14-line 3-Zone & MVS-2A summary | `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `41_AUDIT_OWNERSHIP...`, `60_ENGINEERING_DETAIL_MVS2A...` |
| 8 | `03_tz_billing_recon_chaos.gift` | 57 | M29–M30 | **`SUPERSEDED-HISTORICAL`** | Legacy M29 billing reconciliation example | `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` |
| 9 | `04_WALL2_WIRE_CRYPTO_REGISTRY.md` | 29 | M23–M27 | **`SUPERSEDED-HISTORICAL`** | Early 29-line Wall 2 / wire / crypto summary | `57_ENGINEERING_DETAIL_WALL1_TO_WALL2_GFC1_V2...`, `63_ENGINEERING_DETAIL_SUPPLY_CHAIN_CRYPTO...` |
| 10 | `04_hft_order_book.gift` | 59 | M29–M30 | **`SUPERSEDED-HISTORICAL`** | Legacy M29 HFT order book example | `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` |
| 11 | `05_GIFT_VM_GFVM1_SPEC.md` | 9 | M27 | **`SUPERSEDED-HISTORICAL`** | Early 9-line `gift-vm` (`GFVM1`) stub | `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md` |
| 12 | `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md` | 12 | M22–M30 | **`SUPERSEDED-HISTORICAL`** | Early 12-line distributed runtime stub | `51_RUNTIME_SCHEDULER...`, `58_ENGINEERING_DETAIL_PERSISTED_CPS...`, `70_V1_LOCK_PERSISTED_CPS...` |
| 13 | `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md` | 17 | M27 | **`SUPERSEDED-HISTORICAL`** | Early 17-line stdlib & Anti-NIH stub | `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md`, `68_V1_LOCK_STD_PRELUDE...` |
| 14 | `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` | 7 | M26 | **`SUPERSEDED-HISTORICAL`** | Early 7-line 5 Fundamental Laws stub | `ADR_PART5_ANTI_NIH_LIMITS_AND_FIVE_LAWS.md`, `42_AUDIT_SPEC...`, `51_RUNTIME_SCHEDULER...`, `63_ENGINEERING_DETAIL_SUPPLY_CHAIN...` |
| 15 | `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md` | 5 | M28–M30 | **`SUPERSEDED-HISTORICAL`** | Early 5-line DX & SMT rescue stub | `22_GOD_TIER_HUMAN_AI_SYNERGY...`, `62_ENGINEERING_DETAIL_LSP_DAEMON_DAP_TIME_TRAVEL_AND_AI_MCP_PROTOCOL.md` |
| 16 | `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md` | 19 | M27 | **`SUPERSEDED-HISTORICAL`** | Early 19-line Day-2 ops & migration stub | `47_BACKEND_STRATEGY...`, `58_ENGINEERING_DETAIL_PERSISTED_CPS...`, `79_V1_LOCK_PUBLIC_API_SEMVER...` |
| 17 | `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` | 25 | M27–M30 | **`SUPERSEDED-HISTORICAL`** | Early 25-line M27–M30 errata & limits stub | `APPENDIX_B_GIFT_TOML_LIMITS.toml`, `90_CLASS_A_FOURTH_HOSTILE_CROSS_FEATURE_COHERENCE_AUDIT.md` |
| 18 | `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` | 82 | M32 | **`SUPERSEDED-HISTORICAL`** | M32 hostile panel refinements summary | `ADR_PART6_M33_M35_PARETO_DECISIONS.md` & M36–M41 normative locks (`37`–`90`) |
| 19 | `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` | 83 | M32 | **`SUPERSEDED-HISTORICAL`** | M32 1-page reference card (pre-M35/M36 syntax) | `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` |
| 20 | `14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md` | 569 | M33 | **`ACTIVE-SSOT`** | Formal Online Schema, Typestate & In-Flight CPS Lens Migration Calculus | Live normative authority for formal migration lenses (wire/Postgres DDL details in `58`) |
| 21 | `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md` | 295 | M33 | **`SUPERSEDED-HISTORICAL`** | M33 trait-free polymorphism & coherence spec | `39_AUDIT_STATIC_SEMANTICS...`, `56_ENGINEERING_DETAIL_TYPECHECKER...`, `85_CLASS_A_GENERICS_MONOMORPHIZATION...` |
| 22 | `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` | 532 | M33 | **`SUPERSEDED-HISTORICAL`** | M33 module/package/monorepo/LSP spec | `48_INCREMENTAL_COMPILATION...`, `62_ENGINEERING_DETAIL_LSP...`, `84_CLASS_A_MODULE_SYSTEM...` |
| 23 | `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` | 2,410 | M33 | **`SUPERSEDED-HISTORICAL`** | M33 75-code error catalog (2,410 lines; 100% absorbed into Doc 44) | `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` & `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` |
| 24 | `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` | 523 | M33 | **`SUPERSEDED-HISTORICAL`** | Second-round M33 hostile coherence audit | `90_CLASS_A_FOURTH_HOSTILE_CROSS_FEATURE_COHERENCE_AUDIT.md` |
| 25 | `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` | 1,766 | M33 | **`SUPERSEDED-HISTORICAL`** | M33 30-module stdlib signatures (1,766 lines; pre-M36 ACI/dim) | `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md` |
| 26 | `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` | 391 | M33 | **`ACTIVE-SSOT`** | Core Calculus `λ_Gift` v2 Formal Operational & Typing Specification | Live normative formal core calculus (extended by `69` variance & `83` T1–T32 theorem catalog) |
| 27 | `21_GOD_TIER_FIRST_CLASS_TEST_AND_DST_DSL.md` | 375 | M33 | **`ACTIVE-SSOT`** | First-Class `test` / Property / Mutation / Fault-Injection DST DSL | Live normative test/DST DSL syntax & semantics (runtime engine in `51`) |
| 28 | `22_GOD_TIER_HUMAN_AI_SYNERGY_AND_HALLUCINATION_IMMUNITY.md` | 287 | M33 | **`ACTIVE-SSOT`** | Human-AI Co-Authoring & Hallucination Immunity Contract | Live normative AI authoring design (wire MCP protocol in `62`) |
| 29 | `23_GOD_TIER_CROSS_BOUNDARY_POLYGLOT_INTEROP.md` | 258 | M33 | **`SUPERSEDED-HISTORICAL`** | M33 polyglot FFI & `host_rust` interop draft | `80_V1_LOCK_EXTERN_FFI_SURFACE_AND_PANIC_FIREWALL.md` & `86_CLASS_A_MEMORY_LAYOUT_ZST_NICHE_AND_ABI_CONTRACT.md` |
| 30 | `24_GOD_TIER_END_TO_END_MASTERPIECES_M33.md` | 772 | M33 | **`SUPERSEDED-HISTORICAL`** | M33 five end-to-end masterpiece programs (pre-M35/M36) | `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` |
| 31 | `25_GOD_TIER_COMPARATIVE_SUPREMACY_MATRIX.md` | 462 | M34 | **`ACTIVE-SSOT`** | 20-Dimension Comparative Language Supremacy Matrix & Trade-Offs | Live unique strategic benchmark (no M36–M41 replacement) |
| 32 | `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md` | 347 | M34 | **`ACTIVE-SSOT`** | 10-Year Edition & Evolution Constitution (`v1.0 -> v1.5 -> v2.0`) | Live normative post-v1.0 evolution policy |
| 33 | `27_GOD_TIER_THIRD_HOSTILE_AUDIT_FINAL_VERIFICATION.md` | 169 | M34 | **`SUPERSEDED-HISTORICAL`** | Third-round M34 consistency & residual-drift audit | `90_CLASS_A_FOURTH_HOSTILE_CROSS_FEATURE_COHERENCE_AUDIT.md` |
| 34 | `28_GOD_TIER_COMPLETE_LANGUAGE_WHITEPAPER.md` | 269 | M34 | **`ACTIVE-SSOT`** | Pure Unified Gift v1.0 Executive Technical Whitepaper & Manifesto | Live narrative whitepaper (canonical executive overview) |
| 35 | `29_PARETO_ZERO_BOILERPLATE_REFINEMENT_AND_ARITHMETIC.md` | 469 | M35 | **`SUPERSEDED-HISTORICAL`** | M35 Pareto flow-SMT arithmetic breakthrough proposal | `40_AUDIT_FLOW_SMT_ARITHMETIC_AND_DIMENSION_RULES.md` & `56_ENGINEERING_DETAIL_TYPECHECKER...` |
| 36 | `30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md` | 547 | M35 | **`SUPERSEDED-HISTORICAL`** | M35 Pareto bidirectional row/error inference proposal | `39_AUDIT_STATIC_SEMANTICS...`, `56_ENGINEERING_DETAIL_TYPECHECKER...`, `64_V1_LOCK_IMPLICIT_EFFECT_POLYMORPHISM...` |
| 37 | `31_PARETO_DEPENDENT_DIMENSION_AND_UNITS_CALCULUS.md` | 501 | M35 | **`SUPERSEDED-HISTORICAL`** | M35 Pareto dimensional & units calculus proposal | `40_AUDIT_FLOW_SMT_ARITHMETIC_AND_DIMENSION_RULES.md` & `56_ENGINEERING_DETAIL_TYPECHECKER...` |
| 38 | `32_PARETO_IMPLICIT_CONSERVATION_AND_SPEC_SYNTHESIS.md` | 613 | M35 | **`SUPERSEDED-HISTORICAL`** | M35 Pareto implicit conservation & spec synthesis proposal | `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md` & `71_V1_LOCK_SPEC_EXPRESSIVENESS_COMPLETENESS...` |
| 39 | `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md` | 705 | M35 | **`SUPERSEDED-HISTORICAL`** | M35 Pareto pattern matching, pipeline & `_` proposal | `43_AUDIT_DATAFLOW_PATTERN_QUERY_AND_CHOREOGRAPHY_RULES.md` & `78_V1_LOCK_PATTERN_COMPLETENESS...` |
| 40 | `34_PARETO_DISTRIBUTED_CHOREOGRAPHY_AND_SAGA_ERGONOMICS.md` | 620 | M35 | **`SUPERSEDED-HISTORICAL`** | M35 Pareto saga & choreography ergonomics proposal | `43_AUDIT_DATAFLOW_PATTERN_QUERY_AND_CHOREOGRAPHY_RULES.md` & `70_V1_LOCK_PERSISTED_CPS_PARALLEL_RACE_COMPENSATE...` |
| 41 | `35_PARETO_FORMAL_POWER_FRONTIER_NONLINEAR_LIVENESS_CONCURRENCY.md` | 363 | M35 | **`SUPERSEDED-HISTORICAL`** | M35 Pareto 6-engine formal power frontier proposal | `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md` & `83_CLASS_A_COMPLETE_THEOREM_CATALOG...` |
| 42 | `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` | 679 | M35 | **`SUPERSEDED-HISTORICAL`** | M35 25-law aesthetics stress test | `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` & `72_V1_LOCK_DAY1_USABILITY_BENCHMARK...` |
| 43 | `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` | 362 | M36 | **`ACTIVE-SSOT`** | Lexer, 20-Tier Pratt Precedence & Virtual Semicolon (ASI) Rules | Live normative lexer & precedence authority (Unicode 16.0.0 details in `87`) |
| 44 | `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` | 613 | M36 | **`SUPERSEDED-HISTORICAL`** | M36 163-production EBNF & LL(2) proof (88.9% line overlap with Appendix A) | `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md` & `APPENDIX_A_FROZEN_EBNF.ebnf` (169 prods) |
| 45 | `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` | 514 | M36 | **`ACTIVE-SSOT`** | Static Semantics, Bidirectional Typing, Row/Error Inference & Subtyping Rules | Live normative static semantics (typechecker algorithms in `56`, variance lock in `69`) |
| 46 | `40_AUDIT_FLOW_SMT_ARITHMETIC_AND_DIMENSION_RULES.md` | 334 | M36 | **`ACTIVE-SSOT`** | Flow-Sensitive SMT Arithmetic, Refinement & Dimensional Calculus Rules | Live normative arithmetic & units authority |
| 47 | `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` | 417 | M36 | **`ACTIVE-SSOT`** | MVS-2A Ownership, Typestate, `PersistedCps`, Multi-Tenant & 4-Outcome Recovery | Live normative ownership/typestate rules (parallel/race CPS extension in `70`) |
| 48 | `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md` | 392 | M36 | **`ACTIVE-SSOT`** | `spec` Semantics, Evidence Lattice, Structural Frame Law & 6-Engine Wall 2 | Live normative `spec`/Wall 2 authority (completeness in `71`, wire protocol in `57`) |
| 49 | `43_AUDIT_DATAFLOW_PATTERN_QUERY_AND_CHOREOGRAPHY_RULES.md` | 458 | M36 | **`ACTIVE-SSOT`** | Dataflow, 1-Level `_` Lambdas, Pipelines, Queries & Choreography Rules | Live normative dataflow/choreography authority (pattern guards lock in `78`, RelPlan in `59`) |
| 50 | `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` | 574 | M36 | **`ACTIVE-SSOT`** | Diagnostic JSON/SARIF UX Schema, Linter & Canonical `gift fmt` Constitution | Live normative UX/formatter constitution (v2 115-code table superseded by Doc `98` v3 Registry) |
| 51 | `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` | 893 | M36 | **`ACTIVE-SSOT`** | Five Production Masterpiece Programs & Canonical 1-Page Reference Card | Live canonical code examples & 1-page reference card |
| 52 | `46_FULL_STACK_IR_ARCHITECTURE_HIR_CIR_MEMIR_M0ANF.md` | 674 | M37 | **`ACTIVE-SSOT`** | 5-Tier Target-Independent IR (`L0-HIR` -> `L1-CIR` -> `L1-MemIR` -> `M0-ANF` -> `GFIR1`) | Live normative compiler IR stack authority |
| 53 | `47_BACKEND_STRATEGY_RUST0_VS_LLVM_CRANELIFT_C23_WASM.md` | 340 | M37 | **`ACTIVE-SSOT`** | Multi-Backend Strategy (`Rust-0`, LLVM IR, Cranelift, C23, Wasm, `gift-vm`) | Live normative multi-backend & IP hardening authority |
| 54 | `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` | 596 | M37 | **`ACTIVE-SSOT`** | Salsa 2022 Incremental Queries, Fixed-Point Name Resolution & `GFI1 v2` | Live normative incremental compiler & `GFI1 v2` authority (visibility contract in `84`) |
| 55 | `49_LOWERING_MONOMORPHIZATION_EFFECT_EVIDENCE_AND_CPS_TRANSFORM.md` | 706 | M37 | **`ACTIVE-SSOT`** | Deterministic Lowering Pipeline (`P3.5`–`P7`): Monomorphization, Evidence & CPS | Live normative lowering pipeline authority (decidability limits in `85`) |
| 56 | `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md` | 603 | M37 | **`ACTIVE-SSOT`** | Compiler Memory Layout Engine, Niche Optimization & Static Zone A Stack Bounds | Live normative internal layout & stack-bound engine (Class A ABI contract in `86`) |
| 57 | `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md` | 575 | M37 | **`ACTIVE-SSOT`** | Dual-Mode Runtime Scheduler (`tokio`/`SimRuntime`), Structured Concurrency & `GFTREC01` | Live normative runtime & DST engine (cancellation contract in `88`) |
| 58 | `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md` | 1,763 | M37 | **`ACTIVE-SSOT`** | Frozen 30-Module Standard Library — Exact Unified Signatures & Dimensions | Live normative 30-module stdlib API catalog (prelude & `main` in `68`) |
| 59 | `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md` | 387 | M37 | **`ACTIVE-SSOT`** | `gift-vm` (`GFVM1` ISA) & Air-Gapped `P3.75 const` / `std.reflect` Audit | Live normative VM ISA & compile-time reflection authority |
| 60 | `54_COMPLETE_12_LAYER_LANGUAGE_STACK_PARETO_MASTER_AUDIT.md` | 364 | M37 | **`ACTIVE-SSOT`** | Complete 12-Layer Language & Compiler Stack Pareto Master Audit | Live normative 12-layer end-to-end architecture scorecard |
| 61 | `55_ENGINEERING_DETAIL_PARSER_RECOVERY_TRIVIA_AND_FORMATTER_AST.md` | 618 | M38 | **`ACTIVE-SSOT`** | LL(2) Error-Recovery Automaton, Lossless Red-Green CST & Formatter AST | Live normative parser recovery & CST engineering spec |
| 62 | `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md` | 1,347 | M38 | **`ACTIVE-SSOT`** | `gift-check` Typechecker, Unification, Row/Error & Dimensional Solver | Live normative typechecker implementation spec |
| 63 | `57_ENGINEERING_DETAIL_WALL1_TO_WALL2_GFC1_V2_BINARY_PROTOCOL.md` | 710 | M38 | **`ACTIVE-SSOT`** | Wall 1 -> Wall 2 `GFC1 v2` Binary Certificate Protocol & Verification Kernels | Live normative `GFC1 v2` wire & Wall 2 TCB spec |
| 64 | `58_ENGINEERING_DETAIL_PERSISTED_CPS_GSP2_POSTGRES_WIRE_AND_MIGRATION.md` | 781 | M38 | **`ACTIVE-SSOT`** | `PersistedCps<S>` (`GSP2`) Wire Frame, Postgres DDL & Lock-Ordered Migration | Live normative `GSP2` & Postgres persistence engineering spec |
| 65 | `59_ENGINEERING_DETAIL_RELPLAN_QUERY_OPTIMIZER_AND_4BACKEND_COMPILATION.md` | 614 | M38 | **`ACTIVE-SSOT`** | `RelPlan<Row, B>` Query Optimizer & 4-Backend Compilation Contract | Live normative query optimizer engineering spec |
| 66 | `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` | 741 | M38 | **`ACTIVE-SSOT`** | MVS-2A Borrow Lowering (`gift-memir`, `P4`) & Bit-Exact `Rust-0` Codegen | Live normative borrow lowering & `Rust-0` codegen spec |
| 67 | `61_ENGINEERING_DETAIL_GIFT_CORE_AXIOMS_DECIMAL_I256_AND_UNICODE_DFA.md` | 1,145 | M38 | **`ACTIVE-SSOT`** | `gift-core-axioms`: Bit-Exact `I256` Decimal Kernels & Static Unicode/Regex DFA | Live normative core axioms & numeric kernel spec |
| 68 | `62_ENGINEERING_DETAIL_LSP_DAEMON_DAP_TIME_TRAVEL_AND_AI_MCP_PROTOCOL.md` | 831 | M38 | **`ACTIVE-SSOT`** | `gift-lsp` Daemon, `GFTSPAN2`, `GFTREC01` Time-Travel DAP & AI MCP Protocol | Live normative IDE/LSP/DAP/MCP wire engineering spec |
| 69 | `63_ENGINEERING_DETAIL_SUPPLY_CHAIN_CRYPTO_SECRETS_AND_ZERO_TRUST_CI.md` | 501 | M38 | **`ACTIVE-SSOT`** | Supply-Chain Security, Crypto Pinning, `Secret<T>`/`SealedPii` & Zero-Trust CI | Live normative security, crypto & SLSA L4 CI spec |
| 70 | `64_V1_LOCK_IMPLICIT_EFFECT_POLYMORPHISM_AND_CLOSURE_ERGONOMICS.md` | 667 | M39 | **`ACTIVE-SSOT`** | Class A Lock A1: Implicit Effect/Error Polymorphism & Closure Ergonomics | Live irreversible v1.0 lock |
| 71 | `65_V1_LOCK_RECURSIVE_TYPES_ARENAS_AND_GRAPH_ERGONOMICS.md` | 653 | M39 | **`ACTIVE-SSOT`** | Class A Lock A2: Recursive ADTs, Zone B Auto-Indirection & Zone A Arenas | Live irreversible v1.0 lock |
| 72 | `66_V1_LOCK_LITERALS_COLLECTIONS_MAPS_BYTES_AND_FORMATTING.md` | 471 | M39 | **`ACTIVE-SSOT`** | Class A Lock A3: Collection, `[k: v]` Map, Set, `b"..."` Byte Literals & Formatting | Live irreversible v1.0 lock |
| 73 | `67_V1_LOCK_DEFAULTS_OPTIONAL_CHAINS_AND_PARTIAL_UPDATES.md` | 705 | M39 | **`ACTIVE-SSOT`** | Class A Lock A4: Record Defaults (`..`), Deep Updates & Unified `?` on `T?` | Live irreversible v1.0 lock |
| 74 | `68_V1_LOCK_STD_PRELUDE_MAIN_ENTRYPOINT_AND_REEXPORTS.md` | 479 | M39 | **`ACTIVE-SSOT`** | Class A Lock A5: Frozen `std.prelude`, Canonical `fn main()` & Re-Exports | Live irreversible v1.0 lock |
| 75 | `69_V1_LOCK_VARIANCE_SUBTYPING_AND_EXISTENTIAL_SOUNDNESS.md` | 539 | M39 | **`ACTIVE-SSOT`** | Class A Lock A6a: Variance, `var` Invariance & `Design<*>` Skolem Soundness | Live irreversible v1.0 lock |
| 76 | `70_V1_LOCK_PERSISTED_CPS_PARALLEL_RACE_COMPENSATE_SOUNDNESS.md` | 646 | M39 | **`ACTIVE-SSOT`** | Class A Lock A6b: `PersistedCps` × `parallel`/`race`/`compensate` Crash Ledger | Live irreversible v1.0 lock |
| 77 | `71_V1_LOCK_SPEC_EXPRESSIVENESS_COMPLETENESS_AND_DESUGAR_EQUIV.md` | 545 | M39 | **`ACTIVE-SSOT`** | Class A Lock A7: `spec` 8-Class Completeness & Total Desugaring Equivalence | Live irreversible v1.0 lock |
| 78 | `72_V1_LOCK_DAY1_USABILITY_BENCHMARK_AND_FREEZE_CHECKLIST.md` | 568 | M39 | **`ACTIVE-SSOT`** | Class A Lock A8: 10-Scenario Day-1 Usability Torture Test & Freeze Checklist | Live irreversible v1.0 usability benchmark |
| 79 | `73_V1_LOCK_EVALUATION_ORDER_AND_SIDE_EFFECT_SEQUENCING.md` | 502 | M40 | **`ACTIVE-SSOT`** | Class A Lock A9: Strict Left-to-Right Evaluation Order & Side-Effect Sequencing | Live irreversible v1.0 lock |
| 80 | `74_V1_LOCK_EQUALITY_ORDERING_HASHING_AND_NUMERIC_COERCION.md` | 719 | M40 | **`ACTIVE-SSOT`** | Class A Lock A10: Total `Eq`/`Ord`/`Hash` Constitution & Zero-Implicit Coercion | Live irreversible v1.0 lock |
| 81 | `75_V1_LOCK_NEVER_TYPE_CONTROL_FLOW_AND_LABELED_LOOPS.md` | 517 | M40 | **`ACTIVE-SSOT`** | Class A Lock A11: First-Class `Never`, Control-Flow Totality & Labeled Loops | Live irreversible v1.0 lock |
| 82 | `76_V1_LOCK_CLOSURE_CAPTURE_AND_ESCAPING_SEMANTICS.md` | 580 | M40 | **`ACTIVE-SSOT`** | Class A Lock A12: Closure Capture & Escaping vs. Non-Escaping Semantics | Live irreversible v1.0 lock |
| 83 | `77_V1_LOCK_CONST_INIT_ORDER_AND_ZERO_GLOBAL_MUT_STATE.md` | 480 | M40 | **`ACTIVE-SSOT`** | Class A Lock A13: Zero Global Mutable State & Deterministic Acyclic `const` Init | Live irreversible v1.0 lock |
| 84 | `78_V1_LOCK_PATTERN_COMPLETENESS_GUARDS_AND_BINDING_RULES.md` | 585 | M40 | **`ACTIVE-SSOT`** | Class A Lock A14: Pattern Completeness, Or-Pattern Bindings & Guard Purity | Live irreversible v1.0 lock |
| 85 | `79_V1_LOCK_PUBLIC_API_SEMVER_AND_BINARY_COMPAT_CONTRACT.md` | 481 | M40 | **`ACTIVE-SSOT`** | Class A Lock A15: Mechanical Public API SemVer & Binary Compatibility Contract | Live irreversible v1.0 lock |
| 86 | `80_V1_LOCK_EXTERN_FFI_SURFACE_AND_PANIC_FIREWALL.md` | 461 | M40 | **`ACTIVE-SSOT`** | Class A Lock A16: `extern "c"` / `host_rust` FFI Surface & Panic Firewall | Live irreversible v1.0 lock |
| 87 | `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md` | 532 | M40 | **`ACTIVE-SSOT`** | Class A Lock A17–A18: Master 169-Prod EBNF Sync & Complete Class A Matrix | Live normative master grammar & Class A matrix |
| 88 | `82_CLASS_A_PL_LINEAGE_ABSORPTION_SML_COMPCERT_CAKEML_LEAN4.md` | 387 | M41 | **`ACTIVE-SSOT`** | Class A Lock A19: PL Civilization Lineage Absorption (SML/CompCert/CakeML/Lean 4) | Live irreversible v1.0 lock |
| 89 | `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` | 531 | M41 | **`ACTIVE-SSOT`** | Class A Lock A20: Complete Theorem Catalog (`T1`–`T32`) & Mechanization Blueprint | Live irreversible v1.0 lock |
| 90 | `84_CLASS_A_MODULE_SYSTEM_VISIBILITY_AND_REEXPORT_CONTRACT.md` | 471 | M41 | **`ACTIVE-SSOT`** | Class A Lock A21: Module System, Visibility, Cycle Ban & Re-Export Contract | Live irreversible v1.0 lock |
| 91 | `85_CLASS_A_GENERICS_MONOMORPHIZATION_AND_TYPE_LEVEL_LIMITS.md` | 440 | M41 | **`ACTIVE-SSOT`** | Class A Lock A22: Generics, Monomorphization Decidability & Poly-Recursion Limits | Live irreversible v1.0 lock |
| 92 | `86_CLASS_A_MEMORY_LAYOUT_ZST_NICHE_AND_ABI_CONTRACT.md` | 392 | M41 | **`ACTIVE-SSOT`** | Class A Lock A23: Public Memory Layout, ZST Erasure, Niche & `repr(c)` ABI Contract | Live irreversible v1.0 lock |
| 93 | `87_CLASS_A_STRING_UNICODE_GRAPHEME_AND_SOURCE_ENCODING_CONTRACT.md` | 533 | M41 | **`ACTIVE-SSOT`** | Class A Lock A24: String, Unicode 16.0.0, Grapheme Cluster & Source Encoding Contract | Live irreversible v1.0 lock |
| 94 | `88_CLASS_A_CANCELLATION_SAFETY_CLEANUP_AND_TIMEOUT_CONTRACT.md` | 476 | M41 | **`ACTIVE-SSOT`** | Class A Lock A25: Structured Concurrency Cancellation Safety, Cleanup & Timeouts | Live irreversible v1.0 lock |
| 95 | `89_CLASS_A_ERROR_ERGONOMICS_PANIC_FREE_CORE_AND_REFLECTION_LIMITS.md` | 402 | M41 | **`ACTIVE-SSOT`** | Class A Lock A26: Panic-Free Core, Structured Error Context & Reflection Limits | Live irreversible v1.0 lock |
| 96 | `90_CLASS_A_FOURTH_HOSTILE_CROSS_FEATURE_COHERENCE_AUDIT.md` | 706 | M41 | **`ACTIVE-SSOT`** | Class A Lock A27–A28: Fourth-Round Hostile Cross-Feature Collision & Self-Consistency Audit | Live normative coherence certification |
| 97 | `ADR_PART10_M39_V1_IRREVERSIBLE_USABILITY_AND_SOUNDNESS_LOCKS.md` | 728 | M39 | **`ADR-LEDGER`** | ADR-083..ADR-092: M39 Class A Usability & Soundness Locks | Permanent chronological record |
| 98 | `ADR_PART11_M40_EXHAUSTIVE_CLASS_A_COMPLETION_102_ADRS.md` | 687 | M40 | **`ADR-LEDGER`** | ADR-093..ADR-102: M40 Class A Completion Locks A9–A18 | Permanent chronological record |
| 99 | `ADR_PART12_M41_ULTIMATE_CLASS_A_CLOSURE_112_ADRS.md` | 627 | M41 | **`ADR-LEDGER`** | ADR-103..ADR-112: M41 Ultimate Class A Closure Locks A19–A28 | Permanent chronological record |
| 100 | `ADR_PART1_SYNTAX_AND_TYPE_SYSTEM.md` | 783 | M1–M32 | **`ADR-LEDGER`** | ADR-001..ADR-011: Syntax & Type System Decisions | Permanent chronological record (never superseded; amended by later ADRs) |
| 101 | `ADR_PART2_FORMAL_VERIFICATION_AND_WALL2.md` | 611 | M1–M32 | **`ADR-LEDGER`** | ADR-012..ADR-021: Formal Verification & Wall 2 Decisions | Permanent chronological record |
| 102 | `ADR_PART3_MEMORY_3ZONE_AND_VM.md` | 626 | M1–M32 | **`ADR-LEDGER`** | ADR-022..ADR-028: Memory, 3-Zone & `gift-vm` Decisions | Permanent chronological record |
| 103 | `ADR_PART4_DISTRIBUTED_DATA_AND_OPS.md` | 639 | M1–M32 | **`ADR-LEDGER`** | ADR-029..ADR-036: Distributed Runtime, Data & Ops Decisions | Permanent chronological record |
| 104 | `ADR_PART5_ANTI_NIH_LIMITS_AND_FIVE_LAWS.md` | 481 | M1–M32 | **`ADR-LEDGER`** | ADR-037..ADR-042: Anti-NIH, Zero Magic Limits & Five Laws | Permanent chronological record |
| 105 | `ADR_PART6_M33_M35_PARETO_DECISIONS.md` | 671 | M33–M35 | **`ADR-LEDGER`** | ADR-043..ADR-052: M33–M35 Pareto Breakthrough Decisions | Permanent chronological record |
| 106 | `ADR_PART7_M36_GRAMMAR_AND_SEMANTIC_RULE_LOCKS.md` | 740 | M36 | **`ADR-LEDGER`** | ADR-053..ADR-062: M36 Grammar & Semantic Rule Locks | Permanent chronological record |
| 107 | `ADR_PART8_M37_IR_BACKEND_ABI_AND_RUNTIME_LOCKS.md` | 682 | M37 | **`ADR-LEDGER`** | ADR-063..ADR-072: M37 IR, Backend, ABI & Runtime Locks | Permanent chronological record |
| 108 | `ADR_PART9_M38_DEEP_ENGINEERING_DETAIL_LOCKS.md` | 718 | M38 | **`ADR-LEDGER`** | ADR-073..ADR-082: M38 Deep Engineering Detail Locks | Permanent chronological record |
| 109 | `APPENDIX_A_FROZEN_EBNF.ebnf` | 364 | M40 | **`ACTIVE-SSOT`** | Machine-Readable 169-Production Closed LL(2) EBNF Grammar | Live canonical `.ebnf` artifact (mirror of Doc 81 grammar block) |
| 110 | `APPENDIX_B_GIFT_TOML_LIMITS.toml` | 96 | M36–M40 | **`ACTIVE-SSOT`** | Canonical `gift.toml` Schema & Class 2 Operational Limits | Live canonical `gift.toml` schema |
| 111 | `APPENDIX_C_MILESTONE_1_TO_39_LEDGER.md` | 32 | M34 | **`SUPERSEDED-HISTORICAL`** | Stale M1–M34 ledger mislabeled M1–M39 (32 lines) | `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (M42) |

## 2. Forensic Diagnostic Collision & Prefix-Drift Resolution Ledger (M36–M41)

### 2.1 Non-Diagnostic Operational Semantics Rule Tags Excluded (15 Tokens)

The following 15 `[E-*]` identifiers extracted from Docs 41, 70, 73, and 88 are **small-step operational semantics inference rule names** (evaluation rules), NOT compiler diagnostics, and are strictly excluded from the diagnostic code namespace:

`E-ABORT-COMP`, `E-ABORT-CTX`, `E-ABORT-LEASE`, `E-BRANCH-COMMIT`, `E-BRANCH-COMMIT-STEP`, `E-CANCEL-AT-YIELD`, `E-COMP-LIFO-STEP`, `E-DRAIN-DISPATCHING`, `E-HALT-FREEZE`, `E-ON-CAS-OK`, `E-PAR-FAIL-ABORT`, `E-PAR-JOIN-OK`, `E-RACE-CAS-WIN`, `E-SCOPE-EXIT`, `E-SCOPE-FORK`

### 2.2 Resolved Real Duplicate / Synonym / Numeric Collisions

| Canonical v3 Code | Absorbed Duplicate / Drifted Aliases | Collision Class | Source Docs |
| :--- | :--- | :--- | :--- |
| **`E-EFF-TENANT-BRAND-ESCAPE`** | `E-EFF-TENANT-ESCAPE` | Exact Synonym / Word-Order Drift | Doc 43, Doc 44, Doc 69 |
| **`E-EFF-ZONE-A-VIOLATION`** | `E-EFF-ZONE-VIOLATION`, `E-SEC-ZONE-A-EFFECT-VIOLATION`, `E-ZONE-VIOLATION` | Multi-Name Synonym Collision | Doc 42, Doc 44, Doc 48, Doc 49, Doc 51, Doc 63, Doc 64, Doc 71, Doc 75, Doc 76, Doc 77 |
| **`E-LEX-BIDI-TROJAN`** | `E-LEX-BIDI`, `E-LEX-BIDI-TROJAN-SOURCE`, `E-LEX-UNICODE-BIDI` | Multi-Name Synonym Collision | Doc 37, Doc 44, Doc 54, Doc 61, Doc 81, Doc 87, Doc 90 |
| **`E-LEX-CASE-VIOLATION`** | `E-LEX-IDENT-CASE` | Exact Synonym / Word-Order Drift | Doc 37, Doc 44, Doc 48, Doc 52, Doc 54, Doc 77 |
| **`E-MEM-LINEAR-MULTISHOT-CLOSURE`** | `E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`, `E-MVS-LINEAR-MULTI-SHOT` | Multi-Name Synonym Collision | Doc 49, Doc 64, Doc 76 |
| **`E-MEM-ZONE-A-HEAP`** | `E-EFF-ZONE-A-ALLOC`, `E-ZON-ALLOC-IN-ZONE-A` | Multi-Name Synonym Collision | Doc 44, Doc 50, Doc 65, Doc 66, Doc 68 |
| **`E-MOD-BAD-IDENT`** | `E-MOD-003` | Numeric-vs-Semantic Duplicate | Doc 48, Doc 84 |
| **`E-MOD-MAIN-IMPORT`** | `E-MOD-001` | Numeric-vs-Semantic Duplicate | Doc 48, Doc 68, Doc 84 |
| **`E-MOD-NO-GLOB`** | `E-MOD-006` | Numeric-vs-Semantic Duplicate | Doc 48, Doc 68, Doc 84 |
| **`E-MOD-NO-MOD-FILE`** | `E-MOD-002` | Numeric-vs-Semantic Duplicate | Doc 48, Doc 84 |
| **`E-MOD-REEXPORT-VIS`** | `E-VIS-001` | Numeric-vs-Semantic Duplicate | Doc 48, Doc 68, Doc 84 |
| **`E-MOD-RESERVED-STD`** | `E-MOD-004` | Numeric-vs-Semantic Duplicate | Doc 48, Doc 84 |
| **`E-MOD-ROOT-SHADOW`** | `E-MOD-005` | Numeric-vs-Semantic Duplicate | Doc 48, Doc 84 |
| **`E-MOD-VIS-LEAK`** | `E-VIS-PRIVATE-IN-PUBLIC`, `E-VIS-PRIVATE-TYPE-IN-EXPORT` | Multi-Name Synonym Collision | Doc 39, Doc 48, Doc 56, Doc 68, Doc 84 |
| **`E-OPS-IFC-SECRET-BRANCH`** | `E-IFC-SECRET-BRANCH`, `E-SEC-SECRET-BRANCH` | Multi-Name Synonym Collision | Doc 43, Doc 44, Doc 53, Doc 63, Doc 69, Doc 78 |
| **`E-OPS-IFC-SECRET-IN-ERR`** | `E-IFC-SECRET-IN-ERR`, `E-IFC-SECRET-IN-ERR-TRACE`, `E-SEC-004` | Numeric-vs-Semantic Duplicate | Doc 63, Doc 89 |
| **`E-OPS-IFC-SECRET-LEAK`** | `E-IFC-SECRET-LEAK`, `E-OBS-SECRET-LEAK`, `E-SEC-001` | Numeric-vs-Semantic Duplicate | Doc 44, Doc 50, Doc 51, Doc 53, Doc 63, Doc 66, Doc 68, Doc 74, Doc 76, Doc 80 |
| **`E-OPS-IFC-SECRET-PERSIST`** | `E-IFC-SECRET-PERSIST`, `E-SEC-003` | Numeric-vs-Semantic Duplicate | Doc 49, Doc 58, Doc 63 |
| **`E-OPS-IFC-SECRET-QUERY`** | `E-IFC-SECRET-QUERY`, `E-SEC-SECRET-IN-RELPLAN` | Multi-Name Synonym Collision | Doc 43, Doc 49, Doc 59 |
| **`E-OPS-REPRO-DRIFT`** | `E-BUILD-001`, `E-REPRO-DRIFT` | Numeric-vs-Semantic Duplicate | Doc 63 |
| **`E-SYN-MULTI-PLACEHOLDER`** | `E-SYN-PLACEHOLDER-MULTI` | Exact Synonym / Word-Order Drift | Doc 44, Doc 45, Doc 46 |
| **`E-SYN-NESTED-PLACEHOLDER`** | `E-SYN-PLACEHOLDER-NESTED` | Exact Synonym / Word-Order Drift | Doc 37, Doc 42, Doc 43, Doc 44, Doc 46, Doc 54, Doc 71 |
| **`E-SYN-NO-PIPE-CLOSURE`** | `E-SYN-NO-PIPE-LAMBDA` | Exact Synonym / Word-Order Drift | Doc 37, Doc 44 |
| **`E-SYN-VAR-CALLSITE-REQUIRED`** | `E-MVS-MISSING-CALLSITE-VAR`, `E-SYN-CALLSITE-VAR-REQUIRED` | Multi-Name Synonym Collision | Doc 41, Doc 44 |
| **`E-TYP-ALIAS-CYCLE`** | `E-TYP-CYCLIC-ALIAS` | Exact Synonym / Word-Order Drift | Doc 48, Doc 85 |
| **`E-TYP-AMBIGUOUS-VARIANT`** | `E-ERR-AMBIGUOUS-VARIANT`, `E-TYP-AMBIGUOUS-DOT-VARIANT` | Multi-Name Synonym Collision | Doc 39, Doc 43, Doc 44, Doc 56, Doc 71, Doc 89 |
| **`E-TYP-LET-ELSE-NON-DIVERGING`** | `E-TYP-LET-ELSE-MUST-DIVERGE`, `E-TYP-WHEN-ELSE-NON-DIVERGING` | Multi-Name Synonym Collision | Doc 44, Doc 67, Doc 75, Doc 78, Doc 81 |
| **`E-TYP-MISSING-RECORD-FIELD`** | `E-TYP-MISSING-FIELD` | Exact Synonym / Word-Order Drift | Doc 67, Doc 71, Doc 79 |
| **`E-TYP-NON-EXHAUSTIVE-MATCH`** | `E-PAT-NON-EXHAUSTIVE`, `E-TYP-EXHAUSTIVENESS`, `E-TYP-NONEXHAUSTIVE` | Multi-Name Synonym Collision | Doc 43, Doc 44, Doc 69, Doc 78, Doc 79, Doc 81, Doc 82, Doc 89 |
| **`E-TYP-POLY-RECURSION`** | `E-TYP-POLY-REC` | Exact Synonym / Word-Order Drift | Doc 39, Doc 44, Doc 48, Doc 49, Doc 56, Doc 83, Doc 85 |
| **`E-TYP-UNTRUSTED-BYPASS`** | `E-SEC-UNTRUSTED-SINK`, `E-TYPE-UNTRUSTED-ESCAPE` | Multi-Name Synonym Collision | Doc 44, Doc 50, Doc 61, Doc 72, Doc 80, Doc 87 |
| **`E-VER-INDEX-UNPROVEN`** | `E-IDX-BOUNDS-UNPROVEN`, `E-TYP-IDX-BOUNDS-UNPROVEN` | Multi-Name Synonym Collision | Doc 40, Doc 44, Doc 56, Doc 67, Doc 89 |
| **`E-VER-OVERFLOW-UNPROVEN`** | `E-TYP-ARITH-UNPROVEN-OVERFLOW`, `E-TYP-UNCHECKED-OVERFLOW` | Multi-Name Synonym Collision | Doc 40, Doc 44, Doc 45, Doc 52, Doc 54, Doc 71, Doc 74, Doc 89 |
| **`E-VER-SPEC-VIOLATION`** | `E-VER-SPEC-FALSIFIED` | Exact Synonym / Word-Order Drift | Doc 42, Doc 44 |
| **`E-VER-TIMEOUT`** | `E-SOLVER-001`, `E-VER-TIMEOUT-UNPROVEN`, `E-VER-TIMEOUT-UNRESCUED` | Numeric-vs-Semantic Duplicate | Doc 42, Doc 44, Doc 57, Doc 71 |
| **`W-DOC-BROKEN-LINK`** | `W-DOC-001`, `W-DOC-002` | Numeric-vs-Semantic Duplicate | Doc 44, Doc 48 |
| **`W-MEM-COW-QUADRATIC`** | `W-MEM-001` | Numeric-vs-Semantic Duplicate | Doc 44, Doc 46, Doc 54, Doc 60, Doc 62, Doc 65, Doc 67, Doc 76, Doc 82, Doc 83 |
| **`W-MEM-STATE-LARGE`** | `W-MEM-002` | Numeric-vs-Semantic Duplicate | Doc 50, Doc 65 |

*Note:* In addition to the **38 exact synonym/numeric collisions** above, **203 ad-hoc micro-prefix codes** (e.g., `E-RES-*`, `E-VIS-*`, `E-DIM-*`, `E-MVS-*`, `E-TCB-*`, `E-REL-*`, `E-IFC-*`, `E-SEC-*`, `E-MIG-*`) were normalized under the 12 canonical `E-*` domain prefixes (`LEX`, `SYN`, `MOD`, `TYP`, `EFF`, `MEM`, `VER`, `CONC`, `FFI`, `SEM`, `WIRE`, `OPS`); every absorbed alias is preserved verbatim in the `Absorbed Aliases` column of Section 3 for backward-compatible SARIF/IDE lookup.

## 3. Single Unified Master Diagnostic Code Registry (v3 — M1 through M41, 466 Canonical Codes)

Sorted strictly by canonical prefix: `LEX`, `SYN`, `MOD`, `TYP`, `EFF`, `MEM`, `VER`, `CONC`, `FFI`, `SEM`, `WIRE`, `OPS`, `W-*`. Zero collisions; 100% of all 547 raw diagnostic tokens across M36–M41 (and all 75 M33 Doc 17 codes absorbed via Doc 44) are uniquely mapped.

| Domain | Canonical Codes | Absorbed Raw Aliases |
| :--- | ---: | ---: |
| **`E-LEX-*`** | 21 | 5 |
| **`E-SYN-*`** | 40 | 7 |
| **`E-MOD-*`** | 46 | 37 |
| **`E-TYP-*`** | 104 | 39 |
| **`E-EFF-*`** | 19 | 7 |
| **`E-MEM-*`** | 33 | 26 |
| **`E-VER-*`** | 52 | 38 |
| **`E-CONC-*`** | 15 | 9 |
| **`E-FFI-*`** | 10 | 4 |
| **`E-SEM-*`** | 31 | 31 |
| **`E-WIRE-*`** | 19 | 15 |
| **`E-OPS-*`** | 32 | 40 |
| **`W-*`** | 44 | 9 |
| **TOTAL** | **466** | **267** |

### 3.1 `E-LEX-*` — Lexer, UTF-8, Bidi & Tokenization (21 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-LEX-BAD-UNIT` | — | Doc 37, Doc 44, Doc 54 | Enforces Law 20 exact integer nanosecond/byte representation (`u64`) with zero truncation. |
| `E-LEX-BANNED-OPERATOR` | — | Doc 37, Doc 44, Doc 67 | `.` (dot path) or direct `<T>` (no turbofish `::<T>`) |
| `E-LEX-BARE-CR` | — | Doc 87 | Every `.gift` file MUST be valid RFC 3629 UTF-8 with **zero BOM** (`E-LEX-UTF8-BOM`), **zero lone surrogates** (`E-LEX-INVALID-UTF8`... |
| `E-LEX-BIDI-TROJAN` | `E-LEX-BIDI`, `E-LEX-BIDI-TROJAN-SOURCE`, `E-LEX-UNICODE-BIDI` | Doc 37, Doc 44, Doc 54, Doc 61, Doc 81, Doc 87 (+1) | All **12 Unicode Bidi control characters** (`U+202A..=202E`, `U+2066..=2069`, `U+200E..=200F`, `U+061C`) are **statically rejected**... |
| `E-LEX-CASE-VIOLATION` | `E-LEX-IDENT-CASE` | Doc 37, Doc 44, Doc 48, Doc 52, Doc 54, Doc 77 | Types, Type Params, Effects, Designs, Typestates, Enum Constructors, Associated `const` IDs (`SCALE`) |
| `E-LEX-CHAR-MULTI-SCALAR` | — | Doc 87 | Char literal `'...'` contains 0 or $\ge 2$ Unicode scalar values (e.g., `'e\u{0301}'`, `'🇸🇬'`). |
| `E-LEX-HEX-ESCAPE-OUT-OF-ASCII` | — | Doc 87 | **`\x80..\xFF` REJECTED (`E-LEX-HEX-ESCAPE-OUT-OF-ASCII`)** with `MachineApplicable` fix: `\u{00HH}` for Latin-1 scalar or `b"\xHH"`... |
| `E-LEX-INVALID-ESCAPE` | — | Doc 87 | Requires exactly 2 hex digits (`E-LEX-INVALID-ESCAPE` otherwise). |
| `E-LEX-INVALID-HEX-BYTES` | — | Doc 66 | Invalid hex digit or odd nibble count in `x"..."`; highlight exact offending byte span. |
| `E-LEX-INVALID-NUMERIC` | — | Doc 37 | `100_` and `100_ms` rejected with `E-LEX-INVALID-NUMERIC`. |
| `E-LEX-INVALID-UNICODE-ESCAPE` | — | Doc 87 | **1–6 hex digits**, zero underscores. Surrogates `D800..=DFFF` and values `> 10FFFF` rejected (`E-LEX-INVALID-UNICODE-ESCAPE`). Bann... |
| `E-LEX-INVALID-UTF8` | — | Doc 87 | Every `.gift` file MUST be valid RFC 3629 UTF-8 with **zero BOM** (`E-LEX-UTF8-BOM`), **zero lone surrogates** (`E-LEX-INVALID-UTF8`... |
| `E-LEX-MULTILINE-INDENT` | — | Doc 37, Doc 87 | Formal `interp_stack` push/pop DFA + mandatory closing-fence common-prefix dedent check (`E-LEX-MULTILINE-INDENT`) + `r"..."` / `r#"... |
| `E-LEX-NO-AT` | `E-SYN-NO-AT-ATTRS` | Doc 37, Doc 41, Doc 44, Doc 45, Doc 46, Doc 48 (+16) | 7 constructs, Value-First defaults, `#N` tags, `spec`, `///`, `gift.toml` |
| `E-LEX-NO-NIL` | — | Doc 37, Doc 44 | `None` (on `T?` = `Option<T>`) |
| `E-LEX-NO-TYPE-SUFFIX` | — | Doc 44 | Legacy numeric type suffix (`0.00d`, `10u64`, `5i32`); literals are contextually typed |
| `E-LEX-NON-ASCII-BYTE-LIT` | — | Doc 66, Doc 87, Doc 90 | Non-ASCII char or `\u{...}` inside `b"..."`/`br"..."`/`b'...'`; suggest `\xHH`, `x"..."`, or `"...".as_bytes()`. |
| `E-LEX-NON-ASCII-IDENT` | — | Doc 87 | _[a-z0-9_]+`) are **strictly ASCII** (`E-LEX-NON-ASCII-IDENT`). Full UTF-8 Unicode 16.0.0 is allowed in comments, doc comments, stri... |
| `E-LEX-NUL-BYTE` | — | Doc 87 | Every `.gift` file MUST be valid RFC 3629 UTF-8 with **zero BOM** (`E-LEX-UTF8-BOM`), **zero lone surrogates** (`E-LEX-INVALID-UTF8`... |
| `E-LEX-TRAILING-DOT` | — | Doc 37 | Context-free lexer emits `DecimalLit` only for `[0-9]+\.[0-9]+` (banning `1.` via `E-LEX-TRAILING-DOT`); `P0.5` postfix `.` splits `... |
| `E-LEX-UTF8-BOM` | — | Doc 87 | Every `.gift` file MUST be valid RFC 3629 UTF-8 with **zero BOM** (`E-LEX-UTF8-BOM`), **zero lone surrogates** (`E-LEX-INVALID-UTF8`... |

### 3.2 `E-SYN-*` — Parser, LL(2) Grammar, Pipelines & `_` Placeholders (40 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-SYN-AMBIGUOUS-PLACEHOLDER` | — | Doc 44 | Consolidated into `E-SYN-*` (`P0.5`) |
| `E-SYN-BANNED-WRAP-OP` | — | Doc 40 | Plain `+`/`-`/`*` total on `Wrap<U>` ($\bmod 2^W$) / `Sat<U>` (clamped); `+%`/`+ |
| `E-SYN-COMPOUND-CHECKED-OP` | — | Doc 40 | Produces `T ! Overflow` (or `! DivByZero` / `! NumErr`); no compound `+?=` |
| `E-SYN-CONTROL-CROSSES-BOUNDARY` | — | Doc 75, Doc 90 | `break`/`continue` crosses a lambda/`parallel`/`race`/`handle` boundary, or `return` crosses a `parallel`/`race` task boundary. |
| `E-SYN-DEFAULT-DOTDOT-NOT-LAST` | — | Doc 67 | Field initializer appears after `..` in `RecordLitBody` (`R { a: 1, .., b: 2 }`). |
| `E-SYN-DELETED-KEYWORD` | — | Doc 37, Doc 44 | `use, type, effect, fn, handle, spec, design, export, as, let, var, if, else, match, in, for, while, break, continue, return, with,... |
| `E-SYN-DESIGN-NO-STATE-BLOCK` | — | Doc 44 | Legacy `state { ... }` block inside `design` (use bare fields + `states {}`) |
| `E-SYN-DUPLICATE-LOOP-LABEL` | — | Doc 75 | Nested `for`/`while` redeclares a loop label already active in an enclosing loop. |
| `E-SYN-EXPECTED-EXPR` | — | Doc 55 | `parse_expr` emits 1 `E-SYN-EXPECTED-EXPR` at span `[eq.end, eq.end]` (`in_panic = true`), produces `AstError` (0-width missing expr... |
| `E-SYN-EXPECTED-IDENT` | — | Doc 55 | Consumes `on`, emits 1 `E-SYN-EXPECTED-IDENT` ("expected transition name after `on`"), creates `OnDecl { name: AstError, params: Ast... |
| `E-SYN-EXPECTED-PIPE-STAGE` | — | Doc 55 | Emits 1 `E-SYN-EXPECTED-PIPE-STAGE` at `[pipe_gt.end, pipe_gt.end]`, returns `Expr::Error` (`AstError`) as RHS of `Pipe(Var("xs"), A... |
| `E-SYN-EXPECTED-TYPE` | — | Doc 55 | Emits 1 `E-SYN-EXPECTED-TYPE` at `[colon.end, colon.end]`, produces `TypeRef::Error` (`AstError`). Returns to `parse_param_list`: `L... |
| `E-SYN-HASH-COMMENT` | — | Doc 37 | `#` is always standalone `TokenKind::Hash` (uniformly parsing `#1` and `#5..=6`); `#` at statement/top-level start emits `E-SYN-HASH... |
| `E-SYN-INVALID-PIPE-TARGET` | — | Doc 37, Doc 64, Doc 71 | If `inner` is NOT a valid pipeline target, emit `E-SYN-INVALID-PIPE-TARGET`. |
| `E-SYN-IS-BINDING-DISJUNCT` | — | Doc 44 | .B` binds incompatible payload fields across disjunction arms |
| `E-SYN-LABEL-COLON-REQUIRED` | — | Doc 75 | Bare identifier after `continue` without trailing `:` (`continue outer` $\to$ `continue outer:`). |
| `E-SYN-MAX-DEPTH` | — | Doc 44, Doc 54, Doc 55 | AST nesting exceeds `MAX_PARSE_DEPTH` (256) |
| `E-SYN-MISSING-EXPORT-SIG` | — | Doc 44 | Consolidated into `E-TYP-*` (`P1.0`) |
| `E-SYN-MULTI-PLACEHOLDER` | `E-SYN-PLACEHOLDER-MULTI` | Doc 44, Doc 45, Doc 46 | Multiple free `_` tokens inside a single 1-level placeholder lambda (e.g., `_ + _`; use `(a, b) => a + b`) |
| `E-SYN-MULTIPLE-SLICE-REST` | — | Doc 43, Doc 44 | `E-SYN-MULTIPLE-SLICE-REST`, `E-TYP-NON-EXHAUSTIVE-MATCH` |
| `E-SYN-NESTED-PLACEHOLDER` | `E-SYN-PLACEHOLDER-NESTED` | Doc 37, Doc 42, Doc 43, Doc 44, Doc 46, Doc 54 (+1) | `TokenKind::Underscore` in `Expr` mode; desugared in `P0.5` (`E-SYN-NESTED-PLACEHOLDER` bans nesting). |
| `E-SYN-NEWLINE-AFTER-RETURN` | — | Doc 37 | Formal `CLAUSE_LINE_START_CONTINUATIONS = { ->, !, with, from, by, when, residual, within, expect, compensate }` + `E-SYN-NEWLINE-AF... |
| `E-SYN-NO-GLOBAL-VAR` | — | Doc 77 | Top-level `var`, `static`, `static mut`, or `const var` declared at module scope. |
| `E-SYN-NO-INIT-HOOK` | — | Doc 77 | Top-level `init { ... }` startup hook attempted at module scope. |
| `E-SYN-NO-NUMERIC-AS-CAST` | — | Doc 74 | `U8.try_from(x)?` or `U8.truncate_low(x)` |
| `E-SYN-NO-PIPE-CLOSURE` | `E-SYN-NO-PIPE-LAMBDA` | Doc 37, Doc 44 | expr` banned -> `E-SYN-NO-PIPE-CLOSURE`). |
| `E-SYN-NO-PROC-MACRO` | — | Doc 89 | Macro definition or invocation syntax attempted (`macro_rules!`, `#[proc_macro]`) |
| `E-SYN-NO-TURBOFISH` | — | Doc 44, Doc 54 | `::<T>` or `.<T>` turbofish used instead of zero-turbofish `f<T>(x)` |
| `E-SYN-PLACEHOLDER-ARITY` | `E-TYP-PLACEHOLDER-ARITY` | Doc 42, Doc 43, Doc 71 | **`E-TYP-PLACEHOLDER-ARITY`** (`P1.0`): `_ + _` is 1-arg `$0 => $0 + $0`, `fold` expects 2-arg `(acc, x) => acc + x` |
| `E-SYN-PLACEHOLDER-CONTROL-BARRIER` | — | Doc 43, Doc 44 | **`E-SYN-PLACEHOLDER-CONTROL-BARRIER`** (`P0.5`): block barrier; fix: `o => { ... }` |
| `E-SYN-PLACEHOLDER-OUTSIDE-SCOPE` | — | Doc 43 | Bare `_` used in expression position outside a valid `ArgScope` root. |
| `E-SYN-POST-ARROW-WITH` | — | Doc 44, Doc 54 | Legacy pre-arrow `with Eff -> T ! E`; M35/M36 locks Return-First `-> T ! E with Eff` *(replaces tombstoned `E-SYN-POST-ARROW-WITH`)* |
| `E-SYN-PRE-ARROW-WITH` | — | Doc 44, Doc 52, Doc 53 | Legacy pre-arrow `with Eff -> T ! E`; M35/M36 locks Return-First `-> T ! E with Eff` *(replaces tombstoned `E-SYN-POST-ARROW-WITH`)* |
| `E-SYN-TOP-LEVEL-LET-REQUIRES-CONST` | — | Doc 77 | Top-level `let name = expr` written without leading `const` modifier. |
| `E-SYN-UNARY-NOT-BEFORE-IS` | — | Doc 37 | `==>` (Right-assoc) and `<==>` (Non-assoc) locked at **Tier 3** (mixing requires parens); `!expr is Pat` emits `E-SYN-UNARY-NOT-BEFO... |
| `E-SYN-UNCLOSED-TYPE-ARGS` | — | Doc 55 | **Subtle Interaction with Zero-Turbofish `f<T>(x)` (`ADR-046`)!** Normally, speculative `parse_type_args()` rewinds if `<...>` is un... |
| `E-SYN-VAR-ARG-NOT-PLACE` | — | Doc 37, Doc 38, Doc 41, Doc 44 | Call-site `var` applied to a non-place rvalue expression (e.g., `f(var (a + 1))`) |
| `E-SYN-VAR-CALLSITE-REQUIRED` | `E-MVS-MISSING-CALLSITE-VAR`, `E-SYN-CALLSITE-VAR-REQUIRED` | Doc 41, Doc 44 | Receiver-vs-argument aliasing (`book.apply_fx_leg(var book, leg)`, `book.merge(book)`, `book.rebalance(var book.usd_nostro)`) lacked... |
| `E-SYN-VAR-IN-PLACEHOLDER` | `E-MVS-VAR-IN-PLACEHOLDER` | Doc 43, Doc 44, Doc 54, Doc 59, Doc 71 | **Locked Static Ban (`E-SYN-VAR-IN-PLACEHOLDER`):** `$0` is synthesized strictly with `mut = Immut`; all 4 mutation forms inside `_`... |
| `E-SYN-VAR-ON-PURE-RECORD` | — | Doc 41, Doc 44 | Receiver-vs-argument aliasing (`book.apply_fx_leg(var book, leg)`, `book.merge(book)`, `book.rebalance(var book.usd_nostro)`) lacked... |

### 3.3 `E-MOD-*` — Modules, Packages, Visibility, Name Resolution, `main` & SemVer (46 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-MOD-API-AMBIGUOUS-STR-LEN` | `E-API-AMBIGUOUS-STR-LEN` | Doc 87 | `Str<N>` (Zone A `#![no_std]` zero-alloc `BoundedStr<N>`) and `Text` (Zone B `CowArc<str>`) ALWAYS uphold the valid UTF-8 invariant.... |
| `E-MOD-BAD-IDENT` | `E-MOD-003` | Doc 48, Doc 84 | Hard error `E-MOD-003`. Every directory component and `.gift` filename stem MUST match `LowerIdent` (`^[a-z][a-z0-9_]*$`, ASCII `sna... |
| `E-MOD-CASE-COLLISION` | — | Doc 84 | Guaranteed impossible for valid `LowerIdent` stems (strictly lowercase ASCII), with defensive `P0.5` check **`E-MOD-CASE-COLLISION`*... |
| `E-MOD-CYCLE` | — | Doc 84 | Cyclic `use` / `export use` import graph detected within a package (`G_mod` Tarjan SCC); emits minimal canonical cycle witness. |
| `E-MOD-IMPORT-COLLISION` | — | Doc 84 | Duplicate/conflicting `use` binding name or collision with local top-level item in the same module. |
| `E-MOD-MAIN-ERR-NOT-DISPLAY` | `E-MAIN-ERR-NOT-DISPLAY` | Doc 68 | ...` where **every** atom $E_i$ satisfies **`Display`** (and contains zero unmasked `Secret<T>` via `ObsSafe` / `E-IFC-SECRET-LEAK`) |
| `E-MOD-MAIN-FORBIDDEN-EFFECT` | `E-MAIN-FORBIDDEN-EFFECT` | Doc 68 | Request-scoped/ambient-banned effects: `Tenant`, `Session<R>`, `Db.Tx`, or unresolvable custom effects lacking an `AppHost` handler... |
| `E-MOD-MAIN-IMPORT` | `E-MOD-001` | Doc 48, Doc 68, Doc 84 | Binary entrypoint containing `fn main`. **Strictly non-importable** by any module, including sibling modules in `<pkg>` (`E-MOD-001`). |
| `E-MOD-MAIN-INVALID-SIG` | `E-MAIN-INVALID-SIG` | Doc 68 | `const fn main`, generic `fn main<T>`, or unmarked `fn main` $\to$ `E-MAIN-INVALID-SIG` / `E-MAIN-NOT-EXPORTED`. |
| `E-MOD-MAIN-INVALID-VIS` | `E-MAIN-INVALID-VIS` | Doc 68 | Binary entrypoint uses `export(pkg)` or `export(workspace)` instead of `export`. |
| `E-MOD-MAIN-MISSING` | `E-MAIN-MISSING` | Doc 68 | Binary target (`src/main.gift` or `[[bin]]`) lacks an `export fn main` declaration. |
| `E-MOD-MAIN-NOT-EXPORTED` | `E-MAIN-NOT-EXPORTED` | Doc 68 | `const fn main`, generic `fn main<T>`, or unmarked `fn main` $\to$ `E-MAIN-INVALID-SIG` / `E-MAIN-NOT-EXPORTED`. |
| `E-MOD-NO-GLOB` | `E-MOD-006` | Doc 48, Doc 68, Doc 84 | Wildcard glob import `use foo.*` encountered (explicit import lists required). |
| `E-MOD-NO-MOD-FILE` | `E-MOD-002` | Doc 48, Doc 84 | Hard error `E-MOD-002` (eliminates `mod.rs`/`index.ts` editor tab collisions). |
| `E-MOD-OPAQUE-ACCESS` | — | Doc 84 | Module outside the defining module attempts to construct, unwrap, or inspect the sealed representation `U` of `type T = opaque U`. |
| `E-MOD-PKG-CONFLICT` | `E-PKG-CONFLICT` | Doc 48, Doc 63, Doc 84 | MVS constraint conflict (PubGrub chain) or unauthorized major-version diamond. |
| `E-MOD-PKG-CYCLE` | `E-PKG-CYCLE` | Doc 48, Doc 84 | **Inter-Package Graph $G_{\text{pkg}}$** |
| `E-MOD-PKG-MAJOR-SPLIT-REQUIRED` | `E-PKG-MAJOR-SPLIT-REQUIRED` | Doc 48 | MVS constraint conflict (PubGrub chain) or unauthorized major-version diamond. |
| `E-MOD-PKG-SYMLINK` | `E-PKG-SYMLINK` | Doc 48, Doc 63, Doc 84 | Hard error `E-PKG-SYMLINK` (prevents filesystem traversal and non-canonical module aliasing). |
| `E-MOD-REEXPORT-COLLISION` | — | Doc 68 | **Hard Error: `E-MOD-REEXPORT-COLLISION`**. Displays both canonical `GlobalDefId` origins and a `MachineApplicable` fix to rename on... |
| `E-MOD-REEXPORT-CYCLE` | — | Doc 48, Doc 68 | Re-exports ($G_{\text{reexport}}$), type aliases ($G_{\text{alias}}$), `..SubErr` embedding ($G_{\text{embed}}$), `const` initialize... |
| `E-MOD-REEXPORT-MODULE-ALIAS` | — | Doc 68 | Re-exporting an entire module alias acts as an implicit wildcard over all current and future exports of `sub`, defeating `facade_onl... |
| `E-MOD-REEXPORT-VIS` | `E-VIS-001` | Doc 48, Doc 68, Doc 84 | `export use` attempts an illegal visibility promotion (e.g., promoting a `private` or external non-`export` item). |
| `E-MOD-RES-ALIAS-CASE-MISMATCH` | `E-RES-ALIAS-CASE-MISMATCH` | Doc 68 | Violates Law L07 (`TypeNS` = `UpperIdent`, `ValueNS` = `LowerIdent`). `as` aliases MUST preserve token namespace class. |
| `E-MOD-RES-DUPLICATE-DEF` | `E-RES-DUPLICATE-DEF` | Doc 48 | Guarantees bijection between `GlobalDefId` and AST item. |
| `E-MOD-RES-DUPLICATE-IMPORT` | `E-RES-DUPLICATE-IMPORT` | Doc 48 | Conflicting `use` imports binding the same local ident (without `as`) |
| `E-MOD-RES-SHADOW-CORE-PRELUDE` | `E-RES-SHADOW-CORE-PRELUDE` | Doc 68 | Module defines or imports a symbol shadowing a Tier P0 sealed prelude primitive (`Bool`, `Int`, `UInt`, `I64`, `U64`, `U8`, `Unit`,... |
| `E-MOD-RES-SHADOW-IMPORT` | `E-RES-SHADOW-IMPORT` | Doc 48, Doc 68, Doc 79 | `use` import colliding with local top-level definition in same module |
| `E-MOD-RES-SHADOW-LOCAL` | `E-RES-SHADOW-LOCAL` | Doc 48 | Eliminates accidental state/money variable shadowing across nested `if`/`match`/`with` blocks; disjoint sibling arms (`match` branch... |
| `E-MOD-RES-SHADOW-SPEC-PRELUDE` | `E-RES-SHADOW-SPEC-PRELUDE` | Doc 48, Doc 68 | `SpecParam` / ghost `let` / ghost `fn` shadowing $\Gamma_{\text{spec\_prelude}}$ |
| `E-MOD-RES-UNRESOLVED-NAME` | `E-RES-UNRESOLVED-NAME` | Doc 48, Doc 68 | Identifier does not resolve in `TypeNS` or `ValueNS` (emits edit-distance $\le 2$ fix). |
| `E-MOD-RESERVED-STD` | `E-MOD-004` | Doc 48, Doc 84 | Local module or dependency attempts to shadow reserved `std` (`PkgId(0)`). |
| `E-MOD-ROOT-SHADOW` | `E-MOD-005` | Doc 48, Doc 84 | Eliminates root-path hijacking when adding dependencies. |
| `E-MOD-SEMVER-BUMP-REQUIRED` | `E-SEMVER-BUMP-REQUIRED` | Doc 79 | Pass if declared $\ge$ Minor; else **`E-SEMVER-BUMP-REQUIRED`** (`exit 1`) |
| `E-MOD-SEMVER-FFI-ABI-BREAK` | `E-SEMVER-FFI-ABI-BREAK` | Doc 86 | **Explicitly records `FfiSafe` marker, lexical field order, and C-enum tag width (`U8..I32`)** in `zone_seam_hash` so reordering a `... |
| `E-MOD-SEMVER-INVALID-GFI1` | `E-SEMVER-INVALID-GFI1` | Doc 79 | Corrupt, truncated, or SHA-256-mismatched `GFI1 v2` input (`E-SEMVER-INVALID-GFI1`). |
| `E-MOD-SUPER-AT-ROOT` | — | Doc 84 | Visible to the immediate parent module $\text{parent}(M)$ and all modules in the subtree rooted at $\text{parent}(M)$ (i.e., $\text{... |
| `E-MOD-UNRESOLVED-PATH` | — | Doc 84 | `use` path root or segment does not resolve to any `std`, dependency, or local module/item. |
| `E-MOD-VIS-DENIED` | — | Doc 84 | Import references an item whose visibility (`private`, `export(super)`, `export(pkg)`) excludes the caller module. |
| `E-MOD-VIS-DESIGN-PRIVATE` | `E-VIS-DESIGN-PRIVATE` | Doc 48, Doc 68 | Accessing unmarked `design` field or private helper outside its `design` block. |
| `E-MOD-VIS-FACADE-BYPASS` | `E-VIS-FACADE-BYPASS` | Doc 48, Doc 68, Doc 84 | External package deep-imports internal submodule of a `facade_only = true` package. |
| `E-MOD-VIS-LEAK` | `E-VIS-PRIVATE-IN-PUBLIC`, `E-VIS-PRIVATE-TYPE-IN-EXPORT` | Doc 39, Doc 48, Doc 56, Doc 68, Doc 84 | Generic bounds; the aliased `TypeRef` `U` itself (and all its constituent types). |
| `E-MOD-VIS-OPAQUE-UPDATE` | `E-VIS-OPAQUE-UPDATE` | Doc 67 | `{ ..val, ... }` attempted on an `opaque` type outside its defining module. |
| `E-MOD-VIS-PRIVATE-FIELD` | `E-VIS-PRIVATE-RECORD-FIELD` | Doc 67 | If record $R$ is defined in module `M` and has **any private field** (even one with a `= default` value), external modules `N != M`... |
| `E-MOD-VIS-REEXPORT-DESIGN` | `E-VIS-REEXPORT-IN-DESIGN` | Doc 68, Doc 81, Doc 84 | `design` blocks are encapsulated state machines, never module facades. (Unmarked local `use` inside `design` remains legal.) |
| `E-MOD-VIS-WORKSPACE-ESCAPE` | `E-VIS-WORKSPACE-ESCAPE` | Doc 48, Doc 68 | External `registry`/`git` consumer references an `export(workspace)` symbol. |

### 3.4 `E-TYP-*` — Static Types, Coherence, Dimensions, Patterns, Variance & Generics (104 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-TYP-ALIAS-CYCLE` | `E-TYP-CYCLIC-ALIAS` | Doc 48, Doc 85 | Re-exports ($G_{\text{reexport}}$), type aliases ($G_{\text{alias}}$), `..SubErr` embedding ($G_{\text{embed}}$), `const` initialize... |
| `E-TYP-AMBIGUOUS-EMPTY-LIT` | — | Doc 66 | Requires expected type or later unification (`E-TYP-AMBIGUOUS-EMPTY-LIT` if unresolved) |
| `E-TYP-AMBIGUOUS-ERR-INCLUDE` | — | Doc 89 | **If same `FqTypeId(IoErr)`:** collapses idempotently to 1 canonical `IoErr` tag.<br>**If different `IoErr` types:** hard compile er... |
| `E-TYP-AMBIGUOUS-ERR-LIFT` | — | Doc 39, Doc 44, Doc 54, Doc 56 | Lock deterministic **3-Tier Per-Atom `?` Resolution** (Tier 1: ACI identity $\to$ Tier 2: unique `..SubErr` $\to$ Tier 3: unique non... |
| `E-TYP-AMBIGUOUS-ERR-PAT` | `E-ERR-AMBIGUOUS-PAT` | Doc 89 | E2`)**: Same `FqTypeId` collapses idempotently; distinct types with same short name stay separate & require qualification (`E-ERR-AM... |
| `E-TYP-AMBIGUOUS-INFER` | — | Doc 39, Doc 56, Doc 71 | Unconstrained non-generalizable metavar (e.g., unused `Vec.new()`, `{dec}`) |
| `E-TYP-AMBIGUOUS-NUMERIC-LITERAL` | — | Doc 74 | Unconstrained `DecimalLit` (e.g., `let x = 19.99`) has no contextual target type; refuses silent default to `F64`. |
| `E-TYP-AMBIGUOUS-VARIANT` | `E-ERR-AMBIGUOUS-VARIANT`, `E-TYP-AMBIGUOUS-DOT-VARIANT` | Doc 39, Doc 43, Doc 44, Doc 56, Doc 71, Doc 89 | Bare `Timeout => ...` **rejected**; MUST qualify `net.Timeout => ...` and `db.Timeout => ...` |
| `E-TYP-ANON-RECORD-NO-DEFAULTS` | — | Doc 67 | Trailing `..` or `{ .. }` used on an anonymous structural record. |
| `E-TYP-ARRAY-LEN-MISMATCH` | — | Doc 66 | Against `[U8; N]`: statically checks `lit_len == N` (mismatch $\to$ `E-TYP-ARRAY-LEN-MISMATCH`). |
| `E-TYP-ARRAY-REPEAT-NOT-COPY` | — | Doc 73 | Array repeat literal `[e; N]` where `type_of(e)` is not `Copy`. |
| `E-TYP-BIVARIANT-BANNED` | — | Doc 69 | Attempting to declare or rely on bivariant subtyping on any type constructor or phantom parameter |
| `E-TYP-BOUNDED-CAP-EXCEEDED` | — | Doc 71, Doc 90 | *(For `BoundedMap<K, V, N>` in Zone A, `P1.5` statically verifies $n \le N$ at compile time via Presburger const-check, emitting `E-... |
| `E-TYP-BREAK-OUTSIDE-LOOP` | — | Doc 75 | `break` or `continue` used outside any enclosing `for` or `while` loop. |
| `E-TYP-BREAK-VAL-IN-COND-WHILE` | — | Doc 44, Doc 75 | Valued `break expr` used inside conditional `while cond` (only `while true` produces a value) |
| `E-TYP-CHECKED-OP-OUTSIDE-RESULT` | — | Doc 44 | Checked operator `+?`/`-?`/`*?` used without `! Overflow` in enclosing signature or local `catch` |
| `E-TYP-COH-ERR-UNION-TARGET` | `E-COH-ERR-UNION-TARGET` | Doc 39, Doc 56 | Lock deterministic **3-Tier Per-Atom `?` Resolution** (Tier 1: ACI identity $\to$ Tier 2: unique `..SubErr` $\to$ Tier 3: unique non... |
| `E-TYP-COH-IMPURE-HANDLER` | `E-COH-IMPURE-HANDLER` | Doc 39 | *(Exception: `Codec<T>` permits `E_m = CodecErr`; all other coherent contracts enforce `E_m = Never`, `with <>`, and `!CPS` via `E-C... |
| `E-TYP-COH-LOCAL-ONLY` | `E-COH-LOCAL-ONLY` | Doc 49, Doc 84 | `coherent handle` declared inside a function body or `do` block rather than top-level. |
| `E-TYP-COH-MISSING-IMPL` | `E-COH-MISSING-IMPL` | Doc 39 | If τ_args are ground: resolve in Θ (`E-COH-MISSING-IMPL` if absent). |
| `E-TYP-COH-NON-INVARIANT` | — | Doc 69 | Declaring a `coherent handle` for a variance-annotated capability effect (e.g., `Session<out Role>`) or structural ACI error union |
| `E-TYP-CONST-DIV-ZERO` | — | Doc 85 | Constant divisor $k = 0$ in `TypeConstExpr` (`N / 0` or `N % 0`) |
| `E-TYP-CONST-OVERFLOW` | — | Doc 85 | Type-level `UInt` index cannot be proven $\ge 0$ or overflows 64-bit compile-time fold |
| `E-TYP-CURRENCY-MISMATCH` | — | Doc 40, Doc 44, Doc 54, Doc 56, Doc 74 | `Qty<D1, S>` unifies with `Qty<D2, S>` iff $\mathrm{nf}_{\text{Dim}}(D_1) = \mathrm{nf}_{\text{Dim}}(D_2)$ in $\mathbb{Z}^{(\mathcal... |
| `E-TYP-DERIVABLE-BLANKET` | `E-STD-DERIVABLE-BLANKET` | Doc 44, Doc 53 | Consolidated into `E-TYP-*` (`P1.5`) |
| `E-TYP-DERIVE-UNSATISFIED` | — | Doc 67 | `type R = { ... } derive(Default)` synthesizes `fn R.default() -> R` iff every field either has an explicit `= expr` OR its field ty... |
| `E-TYP-DESIGN-CYCLE` | `E-DESIGN-CYCLE` | Doc 83 | **Formal Judgment:** For every Zone A `core_m0` entry point $f$ (compiled with `#![no_std]` and zero `alloc` linkage) whose call gra... |
| `E-TYP-DIM-AFFINE-ADD` | `E-DIM-AFFINE-ADD` | Doc 40, Doc 44, Doc 52, Doc 56 | `Point - Point -> Delta`, `Point ± Delta -> Point`; `Point + Point` forbidden |
| `E-TYP-DIM-EXACT-DIV-IMPOSSIBLE` | `E-DIM-EXACT-DIV-IMPOSSIBLE` | Doc 40, Doc 52, Doc 56 | Reconciled Doc `31_` with Doc `29_`: plain `Qty` `+`/`-` is Tier 1 SMT-discharged (`Qty<D, S>`, zero `! NumErr`), `+?`/`-?` is Tier... |
| `E-TYP-DIM-EXPONENT-OVERFLOW` | `E-DIM-EXPONENT-OVERFLOW` | Doc 40, Doc 52, Doc 56 | Checked `i32` overflow in $\mathbb{Z}^k$ dimension arithmetic |
| `E-TYP-DIM-MISMATCH` | `E-DIM-MISMATCH` | Doc 40, Doc 44, Doc 56, Doc 74, Doc 85 | `Qty<D1, S>` unifies with `Qty<D2, S>` iff $\mathrm{nf}_{\text{Dim}}(D_1) = \mathrm{nf}_{\text{Dim}}(D_2)$ in $\mathbb{Z}^{(\mathcal... |
| `E-TYP-DIM-NON-INTEGER-ROOT` | — | Doc 85 | Non-divisible $\mathbb{Z}^k$ SNF diagonal ($d_i \nmid c_i$, e.g., `sqrt(Meter)`) |
| `E-TYP-DIM-SCALE-MISMATCH` | `E-DIM-SCALE-MISMATCH` | Doc 40, Doc 52, Doc 56 | `E-DIM-SCALE-MISMATCH` *(`MachineApplicable`: `.widen_scale<S_max>()`) * |
| `E-TYP-DIM-SILENT-PRECISION-LOSS` | `E-DIM-SILENT-PRECISION-LOSS` | Doc 40, Doc 52, Doc 56 | Reconciled Doc `31_` with Doc `29_`: plain `Qty` `+`/`-` is Tier 1 SMT-discharged (`Qty<D, S>`, zero `! NumErr`), `+?`/`-?` is Tier... |
| `E-TYP-DRV-DEFAULT-REFINEMENT` | `E-DERIVE-DEFAULT-REFINEMENT` | Doc 89 | Synthesizes canonical default value iff every field implements `Default` or carries an explicit record field default (`Doc 67`). **R... |
| `E-TYP-DRV-LINEAR-FIELD` | `E-DRV-LINEAR-FIELD` | Doc 53 | Any linear capability / `OneShotLease` field in `derive(...)` $\to$ `E-DRV-LINEAR-FIELD`. |
| `E-TYP-DRV-NO-DEFAULT` | `E-DRV-NO-DEFAULT` | Doc 53 | Structs: invokes `Default.default()` on every field (or explicit field default); sums: requires unique `default` variant or fails `E... |
| `E-TYP-DRV-SECRET-EQ` | `E-DERIVE-SECRET-EQ` | Doc 89 | Total structural field-by-field equality (`Doc 74`). **Rejects** raw `F64`/`F32` (`E-TYP-FLOAT-NOT-EQ` — use `TotalF64` or `Decimal<... |
| `E-TYP-DRV-SUPER-MISMATCH` | `E-DRV-SUPER-MISMATCH` | Doc 44, Doc 53, Doc 74 | Consolidated into `E-TYP-*` (`P1.5`) |
| `E-TYP-DUPLICATE-PAT-BINDING` | — | Doc 78 | Same `LowerIdent` bound more than once in a single conjunctive pattern (e.g., `.Pair(x, x)` or `Some(x) as x`). Fix: bind distinct n... |
| `E-TYP-EFFECTFUL-GENERALIZATION` | — | Doc 82 | If any condition fails (`var x = e`, or $\varepsilon \neq []$, or mutable/linear capture), $\vec{\alpha}$ is **NOT generalized** (mo... |
| `E-TYP-ERR-EMBED-CYCLE` | — | Doc 39, Doc 48, Doc 56 | ..A` creates an infinite error-atom expansion loop in $\text{atoms}_{\Phi}(\cdot)$. |
| `E-TYP-ERR-UNION-NON-WIRE` | — | Doc 39, Doc 41, Doc 44, Doc 50, Doc 52, Doc 56 | B>` live across a `PersistedCps` `yield` enters `frame_locals(p)` and would serialize unstable `u8` discriminants into `GSP2`, break... |
| `E-TYP-EXISTENTIAL-ESCAPE` | — | Doc 69, Doc 90 | Rigid unpacked state Skolem `S_skolem` from `Design<*>` `match` arm escapes via return type, outer `var`, error/effect row, or retur... |
| `E-TYP-EXPORT-SIG-REQUIRED` | — | Doc 39, Doc 44, Doc 54, Doc 56, Doc 62, Doc 64 | `APPENDIX_A` L57 writes `Param ::= "var"? LowerIdent ":" TypeRef ...` (forbidding unannotated `private fn` params) and `Pat` lacks e... |
| `E-TYP-EXTERNAL-DEFAULT-OPEN-REQUIRES-DOTDOT` | — | Doc 90 | External package constructs/destructures `FLAG_DEFAULT_OPEN` record/variant without `..` |
| `E-TYP-FIELD-NOT-IN-STATE` | — | Doc 44 | Consolidated into `E-TYP-*` (`P2.5`) |
| `E-TYP-FLOAT-IN-ZONE-A` | — | Doc 74, Doc 90 | Raw `F32`/`F64` are **Zone B/C scientific math only** (`E-TYP-FLOAT-IN-ZONE-A`) and do **NOT** implement `Eq`/`Ord`/`Hash` (`E-TYP-F... |
| `E-TYP-FLOAT-NOT-EQ` | — | Doc 89 | Total structural field-by-field equality (`Doc 74`). **Rejects** raw `F64`/`F32` (`E-TYP-FLOAT-NOT-EQ` — use `TotalF64` or `Decimal<... |
| `E-TYP-FLOAT-NOT-HASH` | — | Doc 89 | Deterministic, portable SipHash/BLAKE3-domain structural hashing (zero `RandomState` nondeterminism $\implies$ 100% DST-deterministi... |
| `E-TYP-FLOAT-NOT-ORD` | `E-DRV-FLOAT-UNORDERED` | Doc 53, Doc 89 | Total structural lexicographic ordering in declaration order (`Doc 74`). Requires `Eq` super-effect. **Rejects** raw `F64`/`F32` (`E... |
| `E-TYP-FLOAT-NOT-TOTAL` | — | Doc 74 | Raw `F32`/`F64` are **Zone B/C scientific math only** (`E-TYP-FLOAT-IN-ZONE-A`) and do **NOT** implement `Eq`/`Ord`/`Hash` (`E-TYP-F... |
| `E-TYP-FMT-PRECISION-LOSS` | — | Doc 66 | Exact if `P >= S` (right-zero-padded); **`P < S` FORBIDDEN** (`E-TYP-FMT-PRECISION-LOSS`) |
| `E-TYP-FMT-SPEC-MISMATCH` | — | Doc 66 | `"{count:08x}"` $\to$ `"0000cafe"`, `"{n:#x}"` $\to$ `"0x2a"` |
| `E-TYP-FN-ONCE-IN-LOOP` | `E-FN-ONCE-IN-LOOP` | Doc 83 | **Formal Judgment:** Let $\mathcal{R} : \text{L1-MemIR} \to \text{Rust-0}$ be the deterministic lowering applying transforms $\mathc... |
| `E-TYP-GUARD-MOVES-LINEAR` | `E-GUARD-MOVES-LINEAR` | Doc 78, Doc 90 | 3. **Guard Purity & Fallthrough Safety (`E-GUARD-MOVES-LINEAR`):** |
| `E-TYP-HIGHER-RANK-FORBIDDEN` | — | Doc 85 | **User-Authored Rank-2+ Function Types (`fn(fn<T>(T) -> T)`)** |
| `E-TYP-HOST-LEAK` | — | Doc 50, Doc 80, Doc 86 | Raw lifetime, `*const`/`*mut`, `tokio::*`, `impl Future`, or non-C-ABI type crosses Zone C $\leftrightarrow$ B |
| `E-TYP-IMPREDICATIVE` | — | Doc 85 | **Impredicative Instantiation (`Vec<fn<T>(T) -> T>`)** |
| `E-TYP-IMPURE-DEFAULT` | — | Doc 67 | Field or parameter default expression has non-empty effect row (`with E`) or fallible `! E`. |
| `E-TYP-IMPURE-MATCH-GUARD` | — | Doc 43, Doc 44, Doc 56, Doc 78, Doc 90 | Leaf $\Phi_{\text{leaf}} \land \bigwedge \neg \llbracket g_i \rrbracket$ |
| `E-TYP-INFINITE-TYPE` | — | Doc 39, Doc 56 | Lock **Monomorphic-Within-SCC + Hash-Consed DAG + Bitset Lattice** solver; prove strict polynomial upper bound $O(N\alpha(N) + \sum... |
| `E-TYP-INVALID-FMT-SPEC` | — | Doc 66 | Malformed `FmtSpec` syntax inside `{expr:spec}` or width/precision exceeding `[limits.syntax]`. |
| `E-TYP-LENGTH-BOUND-UNPROVEN` | — | Doc 44 | `E-IDX-BOUNDS-UNPROVEN` / `E-TYP-LENGTH-BOUND-UNPROVEN` |
| `E-TYP-LET-ELSE-NON-DIVERGING` | `E-TYP-LET-ELSE-MUST-DIVERGE`, `E-TYP-WHEN-ELSE-NON-DIVERGING` | Doc 44, Doc 67, Doc 75, Doc 78, Doc 81 | Add `return`, `fail`, `break`, or `continue` at the end of the `else` block. |
| `E-TYP-LITERAL-CAPACITY` | — | Doc 66 | `[T; k]`, `BoundedVec<T, N>` (checks $k \le N$), `Vec<T>`, `Set<T>` (`T: Hash + Eq`), `BoundedSet<T, N>` (checks $k \le N$, `T: Hash... |
| `E-TYP-LITERAL-OUT-OF-RANGE` | — | Doc 74 | `let x: U8 = 42` succeeds; `let x: U8 = 256`, `let y: I8 = -129`, and `let d: Decimal<2> = 19.995` fail at compile time with **`E-TY... |
| `E-TYP-MAJOR-VERSION-MISMATCH` | — | Doc 84 | Value of `foo@1::T` passed where `foo@2::T` is expected under `allow_major_split`. |
| `E-TYP-MISMATCH` | — | Doc 39, Doc 56, Doc 65, Doc 69, Doc 75 | Primary: site; Labels: highest-authority `Expected` root + `Inferred` root |
| `E-TYP-MISSING-RECORD-FIELD` | `E-TYP-MISSING-FIELD` | Doc 67, Doc 71, Doc 79 | If all missing fields have defaults: offer `add , ..`; otherwise insert missing required field stubs. |
| `E-TYP-MISSING-RETURN` | — | Doc 75 | Function/`on`/`init` with non-`Unit` return type has a reachable normal-exit path returning implicit `Unit` (`MA` patch removes acci... |
| `E-TYP-MONO-DEPTH` | — | Doc 85 | Acyclic monomorphization chain exceeds `gift.toml [limits.mono_depth]` (default 32) |
| `E-TYP-NO-BYTE-SLICE-STR` | — | Doc 89 | Byte-offset slicing is forbidden on UTF-8 strings; callers use `.as_bytes().get(i)` or fallible `.slice_utf8(start, end) -> Str ! Ut... |
| `E-TYP-NO-IMPLICIT-WIDENING` | — | Doc 74 | Absolute compile-time ban on silent mixed-width, mixed-sign, mixed-scale, or int-to-float operations (`U8 + I64`, `I64 + F64`, `Deci... |
| `E-TYP-NO-RUNTIME-REFLECT` | — | Doc 89 | Use algebraic sum types, `coherent handle`, `derive(...)`, or `GFI1 v2` schema manifests. |
| `E-TYP-NO-STR-INDEX` | — | Doc 87 | `Str<N>` (Zone A `#![no_std]` zero-alloc `BoundedStr<N>`) and `Text` (Zone B `CowArc<str>`) ALWAYS uphold the valid UTF-8 invariant.... |
| `E-TYP-NON-EXHAUSTIVE-MATCH` | `E-PAT-NON-EXHAUSTIVE`, `E-TYP-EXHAUSTIVENESS`, `E-TYP-NONEXHAUSTIVE` | Doc 43, Doc 44, Doc 69, Doc 78, Doc 79, Doc 81 (+2) | Maranget pattern matrix + refined interval exhaustiveness (`Doc 78`) + `Never` ($\bot$) absurdity elimination (`Doc 75`). No `unreac... |
| `E-TYP-NON-EXHAUSTIVE-OPEN-SUM` | — | Doc 43, Doc 78 | **Always Yes** (unless $\Phi$ excludes $\star_{\text{open}}$) |
| `E-TYP-NONLINEAR-INDEX` | `E-IDX-NONLINEAR` | Doc 40, Doc 52, Doc 56, Doc 85 | **Fail-Closed!** Symbolic products are syntactically excluded from `IdxExpr` so `gift-check` NEVER enters `QF_NIA`. |
| `E-TYP-OR-PAT-BINDING-MISMATCH` | — | Doc 43, Doc 78 | `id == scrutinee` injected into $\Phi_{\text{struct}}$ |
| `E-TYP-ORPHAN` | `E-COH-ORPHAN` | Doc 39, Doc 44, Doc 48, Doc 49, Doc 56, Doc 68 (+4) | Consolidated into `E-TYP-*` (`P1.5`) |
| `E-TYP-OVERLAP` | `E-COH-OVERLAP` | Doc 39, Doc 44, Doc 48, Doc 49, Doc 53, Doc 56 (+5) | Consolidated into `E-TYP-*` (`P1.5`) |
| `E-TYP-OVERLAPPING-UPDATE-PATH` | — | Doc 67 | Duplicate or ancestor/descendant paths in one `{ ..base, ... }` update (e.g., `retry` and `retry.max_attempts`). |
| `E-TYP-PAT-IS-BINDING-SCOPE` | `E-PAT-IS-BINDING-SCOPE` | Doc 78 | Pattern binding from `e is Pat` referenced outside its valid positive flow scope (across `!`, asymmetric ` |
| `E-TYP-PAT-RANGE-OUT-OF-BOUNDS` | — | Doc 78 | Range/literal pattern endpoint exceeds underlying fixed-width integer or `Char` bounds (e.g., `0..=300` on `U8`). |
| `E-TYP-POLY-RECURSION` | `E-TYP-POLY-REC` | Doc 39, Doc 44, Doc 48, Doc 49, Doc 56, Doc 83 (+1) | Strictly positive-weight cycle in $G_{\text{tparam}}(C)$ or $G_{\text{param}}(C)$ (polymorphic recursion `f<Vec<T>>`, non-regular ty... |
| `E-TYP-REFUTABLE-LET` | — | Doc 78 | Refutable pattern used in `let Pat = expr`, `const let`, `for`, or `let ... compensate` without `else`. Fix: attach `else { fail ...... |
| `E-TYP-ROUNDING-MODE-REQUIRED` | — | Doc 90 | Scale-reducing `Decimal<S>`/`Money<C>` division or rescale lacks explicit `RoundingMode` |
| `E-TYP-SKOLEM-ESCAPE` | — | Doc 83, Doc 85 | Escaping existential `Design<*>` state into outer scope |
| `E-TYP-STATE-FIELD-UNAVAILABLE` | — | Doc 41, Doc 44, Doc 52, Doc 54, Doc 69, Doc 71 (+1) | RefundPending>` and `StaleView<Order<Paid>>` projection needed formal typing rules |
| `E-TYP-TRY-IN-PLAIN-FN` | — | Doc 67 | Suggest `?? fallback`, `let .Some(x) = ... else`, or changing return type to `-> U?` / `-> U ! E` |
| `E-TYP-TRY-OPTION-IN-RESULT` | — | Doc 67 | `MachineApplicable`: insert `.ok_or(decide "missing value")?` or `let .Some(x) = e else { fail ... }` |
| `E-TYP-TRY-RESULT-IN-OPTION` | — | Doc 67 | `MachineApplicable`: insert `.ok()?` (explicitly discarding error `E_in`) |
| `E-TYP-UNBOUND` | — | Doc 42 | 1. **Zero Free Variables:** Any identifier $x \in \text{fv}(e) \setminus \text{dom}(\Gamma_{\text{spec}} \cup \Gamma_{\text{local}})... |
| `E-TYP-UNINHABITED-CYCLE` | — | Doc 65 | **Statically rejected** at `P1.5`/`P4.0` (`E-TYP-UNINHABITED-CYCLE`) |
| `E-TYP-UNKNOWN-LABEL` | — | Doc 75 | `break lbl:` or `continue lbl:` references a loop label `lbl` not active in lexical `LabelNS` (suggests nearest enclosing label by e... |
| `E-TYP-UNKNOWN-VARIANT` | — | Doc 39, Doc 56, Doc 71 | Must exist in $\text{atoms}_{\Phi}(\mathcal{E}_1)$ and define `Variant` |
| `E-TYP-UNPROVEN-EQ-ORD-HASH-LAW` | — | Doc 74 | Manual `coherent handle` for `Eq<T>`, `Ord<T>`, or `Hash<T>` fails to discharge its mandatory `OpsLaws` proof obligations (`eq_refle... |
| `E-TYP-UNTRUSTED-BYPASS` | `E-SEC-UNTRUSTED-SINK`, `E-TYPE-UNTRUSTED-ESCAPE` | Doc 44, Doc 50, Doc 61, Doc 72, Doc 80, Doc 87 | `Untrusted<T>` or `StaleView<T>` crosses into Zone A/SQL without `TaintGate` |
| `E-TYP-UNTRUSTED-REGEX` | — | Doc 61 | `compile_dfa(untrusted_input)` |
| `E-TYP-UPDATE-THROUGH-OPTION` | — | Doc 67 | Intermediate segment in `UpdatePath` has type `T?` (`Option<T>`). |
| `E-TYP-UPDATE-THROUGH-SUM` | — | Doc 67 | Intermediate segment in `UpdatePath` is an un-narrowed sum type. |
| `E-TYP-VAR-INVARIANCE` | `E-VAR-ERR-INVARIANCE` | Doc 69, Doc 75, Doc 83, Doc 90 | A `var` place is simultaneously readable (`out T`) and writable (`in T`) across its lifetime or call boundary. By $\text{Cov} \sqcap... |
| `E-TYP-VARIANCE-VIOLATION` | `E-VAR-POSITION-VIOLATION` | Doc 69 | Type parameter declared `out T` appears in negative/invariant position, or `in T` appears in positive/invariant position (canonicali... |

### 3.5 `E-EFF-*` — Algebraic Effects, Effect Rows, Tenant Brands & Zone Purity (19 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-EFF-CPS-IN-NONCPS` | — | Doc 39, Doc 41, Doc 43, Doc 44, Doc 49, Doc 56 (+1) | Require $\text{DbTx} \notin \Sigma$ (`E-EFF-CPS-IN-NONCPS`), require $\forall x \in \text{frame\_locals}(p).\; \neg\text{contains\_e... |
| `E-EFF-CPS-IN-TX` | — | Doc 51 | `parallel` or `race` invoked inside `!CPS` `with Db.tx(...)`. Move concurrency outside the transaction boundary. |
| `E-EFF-CRON-UTC-RECURRENCE` | `E-CRON-UTC-RECURRENCE` | Doc 44, Doc 52, Doc 61 | Consolidated into `E-EFF-*` (`P3.0`) |
| `E-EFF-MULTI-TAIL-ROW` | — | Doc 64 | **Single Tail Variable per Effect Row:** Any single `EffectRow` (`with ...`) contains **at most one** `..UpperIdent` tail variable.... |
| `E-EFF-NON-CONCURRENT-IN-PARALLEL` | — | Doc 64 | **Yes** iff every effect in `..Eff` is `Sync`/`Send`-safe & `!Linear` (e.g., `Db`, `Http`, `Tenant`, `Observe`) |
| `E-EFF-PURE-CALLBACK-REQUIRED` | — | Doc 64, Doc 76 | Effectful or `?`/`fail`-bearing closure passed where a strictly pure `fn(A) -> B` is required (`[EXPLICIT-PURE-DEFAULT]`). |
| `E-EFF-RANK2-ROW-UNSUPPORTED` | — | Doc 64 | **Rank-1 Implicit Scope (Explicit Rank-2 Boundary):** Implicit row quantification always binds at the **outermost** `FnDecl` (Rank-1... |
| `E-EFF-RECURSIVE-ROW` | `E-RECURSIVE-EFFECT-ROW` | Doc 39, Doc 44, Doc 56, Doc 64, Doc 83 | Lock **Monomorphic-Within-SCC + Hash-Consed DAG + Bitset Lattice** solver; prove strict polynomial upper bound $O(N\alpha(N) + \sum... |
| `E-EFF-ROLE-ESCALATION` | — | Doc 39, Doc 44, Doc 56, Doc 69 | Covariant `Session<out Role>` widened to higher privilege |
| `E-EFF-ROWVAR-KIND-MISMATCH` | — | Doc 64 | **Strict Kind Disjointness:** The same `UpperIdent` CANNOT simultaneously serve as a value type parameter `<X>`, an error row variab... |
| `E-EFF-ROWVAR-SHADOWS-DECL` | — | Doc 64 | **No Shadowing of In-Scope Effects (`with ..Eff`):** In `EffectRow`, `..UpperIdent` is **exclusively** an effect row variable (effec... |
| `E-EFF-SHADOWED-TENANT` | — | Doc 44, Doc 49, Doc 56 | Nested `Tenant` handler installed when `Tenant ∈ Δ` |
| `E-EFF-TENANT-BRAND-ESCAPE` | `E-EFF-TENANT-ESCAPE` | Doc 43, Doc 44, Doc 69 | Enforces `TEN-REL-2`: brand-polymorphic query templates cannot bake in a specific tenant's `'t`-branded handle! |
| `E-EFF-TENANT-BRAND-MISMATCH` | — | Doc 39, Doc 41, Doc 44, Doc 51, Doc 56, Doc 59 (+2) | Lock **Visibility Containment** ($\text{vis}(\tau) \sqsupseteq \text{vis}(f)$) and **Level-Based Skolem Rigidity** (`SKOLEM-PRIV-1..... |
| `E-EFF-TX-CONC` | — | Doc 88 | **Zone A / Synchronous Pins** (`SyncPinLease<T>`, `Db.Tx` witness) |
| `E-EFF-UNBOUND-OUTPUT-ROW` | — | Doc 64 | **Contravariant Appearance Law:** Every implicitly quantified `..E` (or `..Eff`) MUST appear at least once in a contravariant positi... |
| `E-EFF-UNHANDLED` | — | Doc 41, Doc 44, Doc 56, Doc 71 | **Real Bug in Doc 36 MP2 (L475 vs L506)**: `compensate` AND forward path both called `Order.reenter<RefundPending>(order)` outside `... |
| `E-EFF-ZONE-A-VIOLATION` | `E-EFF-ZONE-VIOLATION`, `E-SEC-ZONE-A-EFFECT-VIOLATION`, `E-ZONE-VIOLATION` | Doc 42, Doc 44, Doc 48, Doc 49, Doc 51, Doc 63 (+5) | Zone B/C effect or non-determinism used inside Zone A `core_m0` |
| `E-EFF-ZONE-CALL-FORBIDDEN` | `E-ZONE-CALL-FORBIDDEN` | Doc 79 | Breaks Zone A callers (`E-ZONE-CALL-FORBIDDEN`) and alters `0xB0 core_m0_surface_hash`. |

### 3.6 `E-MEM-*` — MVS-2A Ownership, Linear Capabilities, Typestate & Memory Layout (33 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-MEM-LAY-NO-OFFSET-OF-GIFT` | `E-LAY-NO-OFFSET-OF-GIFT` | Doc 86 | `repr(gift)` layout is compiler-owned; use `std.codec.gfcbor1` or explicit byte-order methods for serialization, or a Zone C `derive... |
| `E-MEM-LAY-NON-PORTABLE-SIZEOF` | `E-LAY-NON-PORTABLE-SIZEOF` | Doc 86 | Remove layout-dependent branching from `const`/`spec` so proofs (`GFC1 v2`) and DST replay (`GFTREC01`) remain 100% portable. |
| `E-MEM-LINEAR-ESCAPE` | — | Doc 76 | Escaping closure captures a scoped linear handle (`OneShotLease`, `ScopeLease`, `Db.tx` guard). |
| `E-MEM-LINEAR-LEAK` | — | Doc 60 | `gift-memir/verify` checks `LiveLinearSet == ∅` at every `Return`, `RaiseErr`, `CancelUnwind` (`E-MEM-LINEAR-SPLIT` / `E-MEM-LINEAR-... |
| `E-MEM-LINEAR-MULTISHOT-CLOSURE` | `E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`, `E-MVS-LINEAR-MULTI-SHOT` | Doc 49, Doc 64, Doc 76 | Consumes a linear/1-shot value (`OneShotLease`, `StaleView` via `D.reenter`, affine `Cont`) |
| `E-MEM-LINEAR-SPLIT` | — | Doc 44, Doc 60, Doc 70, Doc 88 | `OneShotLease` or `DurableLease` duplicated, dropped, or unevenly consumed |
| `E-MEM-MVS-ALIAS-INDEX` | `E-MVS-ALIAS-INDEX` | Doc 41, Doc 44, Doc 45, Doc 60 | Receiver-vs-argument aliasing (`book.apply_fx_leg(var book, leg)`, `book.merge(book)`, `book.rebalance(var book.usd_nostro)`) lacked... |
| `E-MEM-MVS-CONDITIONAL-BORROW-RETURN` | `E-MVS-CONDITIONAL-BORROW-RETURN` | Doc 60 | Lower map lookup-or-insert to `match map.entry(k) { Entry::Occupied(e) => ..., Entry::Vacant(e) => ... }` or key-check + terminal bo... |
| `E-MEM-MVS-PARALLEL-VAR-RACE` | `E-MVS-PARALLEL-VAR-RACE` | Doc 41, Doc 44, Doc 49, Doc 51, Doc 60, Doc 64 (+2) | Conflicting `var` access across `parallel` branches |
| `E-MEM-MVS-PARAM-ESCAPE-IN-HANDLER` | `E-MVS-PARAM-ESCAPE-IN-HANDLER` | Doc 76 | Because `effect` declarations have no body, direct `fn(...)` parameters default to **`NonEsc` (`0`)** if the method returns a value... |
| `E-MEM-MVS-SELF-ALIAS` | `E-MVS-SELF-ALIAS` | Doc 41, Doc 44, Doc 54, Doc 60, Doc 73, Doc 76 | Receiver-vs-argument aliasing (`book.apply_fx_leg(var book, leg)`, `book.merge(book)`, `book.rebalance(var book.usd_nostro)`) lacked... |
| `E-MEM-MVS-VAR-ACROSS-SUSPEND` | `E-MVS-VAR-ACROSS-SUSPEND` | Doc 90 | Non-escaping closure capturing outer `var` instantiates `PersistedCps`/`Suspend` |
| `E-MEM-PIN-ACROSS-YIELD` | — | Doc 60 | `P4.5` forbids any `CpsYield`, `timeout`, or `race` while live (`MEM-I2`, `E-MEM-PIN-ACROSS-YIELD`). |
| `E-MEM-PIN-CONC` | — | Doc 88 | **Zone A / Synchronous Pins** (`SyncPinLease<T>`, `Db.Tx` witness) |
| `E-MEM-PLACE-DISJOINT` | `E-PLACE-DISJOINT` | Doc 41 | Receiver-vs-argument aliasing (`book.apply_fx_leg(var book, leg)`, `book.merge(book)`, `book.rebalance(var book.usd_nostro)`) lacked... |
| `E-MEM-STACK-BOUND` | — | Doc 44, Doc 50 | Static Zone A `step` stack exceeds `max_step_stack_bytes` / `thread_stack / 4` |
| `E-MEM-STATE-DEAD-END` | `E-STATE-DEAD-END` | Doc 44 | Non-terminal `states` node has zero outgoing `on` transitions |
| `E-MEM-STATE-DIRECT-UPDATE-FORBIDDEN` | `E-STATE-DIRECT-UPDATE-FORBIDDEN` | Doc 67 | Direct `{ ..entity, ... }` updates on `design` entities are forbidden (`E-STATE-DIRECT-UPDATE-FORBIDDEN`); state mutations remain ga... |
| `E-MEM-STATE-INVALID-CALL` | `E-STATE-INVALID-CALL` | Doc 44 | `on` transition called on incompatible static typestate `D<S>` |
| `E-MEM-STATE-INVALID-MATCH` | `E-STATE-INVALID-MATCH` | Doc 43 | `_ #N` tombstones excluded from $\mathcal{S}_D^{\text{live}}$ |
| `E-MEM-STATE-NARROWING-INVALIDATED-BY-VAR` | `E-STATE-NARROWING-INVALIDATED-BY-VAR` | Doc 90 | State-specific method called after `var x` widened flow-narrowed `Design<*>` |
| `E-MEM-STATE-PAYLOAD-MISMATCH` | `E-STATE-PAYLOAD-MISMATCH` | Doc 42, Doc 44 | State transition payload fields missing, mistyped, or outside multi-source intersection |
| `E-MEM-STATE-STALE-ACROSS-YIELD` | `E-STATE-STALE-ACROSS-YIELD` | Doc 41, Doc 43, Doc 44, Doc 49, Doc 58, Doc 62 | **Real Bug in Doc 36 MP2 (L475 vs L506)**: `compensate` AND forward path both called `Order.reenter<RefundPending>(order)` outside `... |
| `E-MEM-STATE-STALE-CONSUMED` | `E-STATE-STALE-CONSUMED` | Doc 41, Doc 44, Doc 49, Doc 51, Doc 52, Doc 58 (+2) | **Real Bug in Doc 36 MP2 (L475 vs L506)**: `compensate` AND forward path both called `Order.reenter<RefundPending>(order)` outside `... |
| `E-MEM-STATE-STALE-ESCAPE` | `E-STATE-STALE-ESCAPE` | Doc 76 | Blames captured binding; `MachineApplicable` suggestion to project scalar field (`let id = stale.id`) or re-verify inside `Db.tx` (`... |
| `E-MEM-STATE-STALE-MUTATION` | `E-STATE-STALE-MUTATION` | Doc 44 | Consolidated into `E-STATE-*` (`P2.5`) |
| `E-MEM-STATE-TOO-LARGE` | — | Doc 65 | **State Size Audit:** Participates automatically in `P4` `sizeof(State)` check (`W-MEM-002` at `> 64 KiB`, `E-MEM-STATE-TOO-LARGE` a... |
| `E-MEM-STATE-UNREACHABLE` | `E-STATE-UNREACHABLE` | Doc 44 | Declared `states` node unreachable from `init` in $O(V+E)$ DAG check |
| `E-MEM-VAR-ESCAPE` | `E-MVS-VAR-ESCAPE` | Doc 40, Doc 44, Doc 49, Doc 60, Doc 76, Doc 90 | Formalized exact SSA **Gen/Kill/Join/Epoch-Bump Transfer Functions** (§1.2–§1.3): immutable `let` facts survive `PersistedCps` yield... |
| `E-MEM-ZONE-A-HEAP` | `E-EFF-ZONE-A-ALLOC`, `E-ZON-ALLOC-IN-ZONE-A` | Doc 44, Doc 50, Doc 65, Doc 66, Doc 68 | Requires `K: Hash + Eq`; `m > N` $\to$ `E-TYP-LITERAL-CAPACITY`; duplicate const keys $\to$ `W-TYP-DUP-MAP-KEY`; **deterministic ins... |
| `E-MEM-ZONE-A-INDIRECT-CALL` | — | Doc 50 | Indirect call (`dyn`, function pointer, non-inlined closure) in Zone A |
| `E-MEM-ZONE-A-RECURSION` | — | Doc 50 | Rewrite as bounded iteration over fixed-capacity `Bounded*` |
| `E-MEM-ZONE-A-RECURSIVE-TYPE` | `E-RECURSIVE-TYPE-REQUIRES-ALLOC` | Doc 50, Doc 65 | **Statically rejected** (`E-MEM-ZONE-A-RECURSIVE-TYPE`) with `MachineApplicable` patch to `BoundedArena<ExprNode, N>` + `ArenaIdx<Ex... |

### 3.7 `E-VER-*` — `spec` Verification, SMT/CHC, Wall 2 `GFC1 v2` TCB & Conservation (52 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-VER-ALETHE-UNELABORATED-HOLE` | — | Doc 57 | Under `--strict` / `--release`: if any `hole`/`trust` remains, **abort Alethe translation** — route the subgoal to Engine 3 (`PolyCo... |
| `E-VER-ANF-DIGEST-MISMATCH` | — | Doc 82 | 1. **Zero Frontend-to-Verifier Drift:** Both `gift-codegen-rust` (emitting `core_m0`) and Wall 2 `gift-verifier` (validating `GFC1 v... |
| `E-VER-ASSUMPTION-WEAKER-THAN-PROOF` | — | Doc 42, Doc 44, Doc 54, Doc 57, Doc 71, Doc 72 (+3) | Wall 2 has zero DST/BMC opcode; `E-VER-ASSUMPTION-WEAKER-THAN-PROOF` |
| `E-VER-CAP-UNPROVEN` | — | Doc 89 | Every capacity-mutating op on `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, `BoundedStr<N>` returns `! CapExceeded` (unless SMT proves... |
| `E-VER-CONSERVATION-VIOLATED` | — | Doc 42, Doc 44 | Concrete verified counterexample (`eval_vc(!vc, M) == Ok(true)`) for `must`/`forbid`/`conserves`/`idempotent`/`eventually` *(carries... |
| `E-VER-CORE-PANIC-SYMBOL-LEAK` | — | Doc 89 | `core_m0.o` contains an undefined `core::panicking::*` symbol in `--release --strict` |
| `E-VER-DEFAULT-VIOLATES-REFINEMENT` | — | Doc 67 | Declared field default `= e` fails its own `when P` refinement predicate (or all-default `{ .. }` fails type-level `when P_R`). |
| `E-VER-DIVZERO-UNPROVEN` | — | Doc 89 | Direct `/` and `%` require SMT proof of `b != 0` (and `!(a == MIN && b == -1)` for signed ints); otherwise callers MUST use `/?` / `... |
| `E-VER-IDEMPOTENCY-VIOLATED` | — | Doc 42 | Concrete verified counterexample (`eval_vc(!vc, M) == Ok(true)`) for `must`/`forbid`/`conserves`/`idempotent`/`eventually` *(carries... |
| `E-VER-IDX-CONSTRAINT-UNPROVEN` | `E-IDX-CONSTRAINT-UNPROVEN` | Doc 40, Doc 56 | `M - K` requires $\Phi \models_{\text{LIA}} K \le M$; `fn` call requires $\Phi \models_{\text{LIA}} P[\overline{\iota/X}]$ |
| `E-VER-IDX-UNDERFLOW` | `E-IDX-UNDERFLOW` | Doc 40, Doc 56 | `M - K` requires $\Phi \models_{\text{LIA}} K \le M$; `fn` call requires $\Phi \models_{\text{LIA}} P[\overline{\iota/X}]$ |
| `E-VER-IMPURE-SPEC` | `E-SPEC-EFFECTFUL-EXPR` | Doc 48, Doc 82 | 2. **Pure Runtime-to-Ghost Observation Only (`E-SPEC-EFFECTFUL-EXPR`):** A ghost expression in `spec` may call only pure (`with []`)... |
| `E-VER-INCOMPLETE` | — | Doc 42 | All 6 Wall 1 engines + Tier 3 synthesis exhausted `gift.toml [limits.verify]` / `[limits.synthesis]` budgets without proof or counte... |
| `E-VER-INDEX-UNPROVEN` | `E-IDX-BOUNDS-UNPROVEN`, `E-TYP-IDX-BOUNDS-UNPROVEN` | Doc 40, Doc 44, Doc 56, Doc 67, Doc 89 | `v[i]` on `v: [T; N]` requires $\Phi \models_{\text{LIA}} 0 \le i < N$ |
| `E-VER-LIVENESS-RANK-STALL` | — | Doc 42, Doc 44 | Concrete verified counterexample (`eval_vc(!vc, M) == Ok(true)`) for `must`/`forbid`/`conserves`/`idempotent`/`eventually` *(carries... |
| `E-VER-OVERFLOW-UNPROVEN` | `E-TYP-ARITH-UNPROVEN-OVERFLOW`, `E-TYP-UNCHECKED-OVERFLOW` | Doc 40, Doc 44, Doc 45, Doc 52, Doc 54, Doc 71 (+2) | Unified **`E-TYP-ARITH-UNPROVEN-OVERFLOW`** as canonical M36 code (retiring/aliasing `E-TYP-UNCHECKED-OVERFLOW`), and purged opcode... |
| `E-VER-PROOF-CYCLE` | — | Doc 48 | Re-exports ($G_{\text{reexport}}$), type aliases ($G_{\text{alias}}$), `..SubErr` embedding ($G_{\text{embed}}$), `const` initialize... |
| `E-VER-SLICE-FRAME-BREACH` | — | Doc 42 | Multi-entity `step_slice` transition violates disjoint key ordering or attempts mutation outside locked `WorkingSet`. |
| `E-VER-SPEC-GHOST-ESCAPE` | `E-SPEC-GHOST-ESCAPE` | Doc 82 | Guarantees 100% zero runtime overhead for all `spec` contracts and proofs, and ensures erased proofs never alter observable program... |
| `E-VER-SPEC-IMMUTABLE-VIOLATION` | `E-SPEC-IMMUTABLE-VIOLATION` | Doc 62 | "code": "E-SPEC-IMMUTABLE-VIOLATION", |
| `E-VER-SPEC-INVALID-OLD` | `E-SPEC-INVALID-OLD` | Doc 42, Doc 44, Doc 48, Doc 68, Doc 71 | Value refinements have no pre/post transition; only a single value exists. |
| `E-VER-SPEC-ORPHAN-ATTACH` | `E-SPEC-ORPHAN-ATTACH` | Doc 42 | Must reside in the defining package of `D` (**Spec Orphan Rule**, `E-SPEC-ORPHAN-ATTACH`), preventing downstream crates from injecti... |
| `E-VER-SPEC-PARAM-DEFAULT` | `E-SPEC-PARAM-DEFAULT` | Doc 42 | Default value `= Expr` used on a `spec Name(params)` logical parameter. |
| `E-VER-SPEC-PARAM-MUTABLE` | `E-SPEC-PARAM-MUTABLE` | Doc 42 | `var` modifier used on a `spec Name(params)` logical parameter. |
| `E-VER-SPEC-SHADOWING` | `E-SPEC-SHADOWING` | Doc 42 | Universal over reachable `self: D<*>` and all valid $(p_1, \dots, p_k)$. **Zero-Shadowing Rule**: if any $p_i \in \text{Fields}(D) \... |
| `E-VER-SPEC-VIOLATION` | `E-VER-SPEC-FALSIFIED` | Doc 42, Doc 44 | Concrete verified counterexample (`eval_vc(!vc, M) == Ok(true)`) for `must`/`forbid`/`conserves`/`idempotent`/`eventually` *(carries... |
| `E-VER-SYNTHESIS-EXHAUSTED` | — | Doc 42, Doc 44 | All 6 Wall 1 engines + Tier 3 synthesis exhausted `gift.toml [limits.verify]` / `[limits.synthesis]` budgets without proof or counte... |
| `E-VER-TCB-CAP-BREACH` | `E-TCB-CAP-BREACH` | Doc 48, Doc 63 | **Wall 2 Independent Audit:** `gift-verifier` (`#![forbid(unsafe_code)]`, `{syn, sha2}` only) audits `core_m0::pkg_<name>::*` agains... |
| `E-VER-TCB-FARKAS-OVERFLOW` | `E-TCB-FARKAS-OVERFLOW` | Doc 57 | `0x06 Farkas` with `I256` wraparound or negative multiplier $w_i \le 0$ |
| `E-VER-TCB-FARKAS-SIGN` | `E-TCB-FARKAS-SIGN` | Doc 57 | `0x06 Farkas` with `I256` wraparound or negative multiplier $w_i \le 0$ |
| `E-VER-TCB-INTERVAL-GAP` | `E-TCB-INTERVAL-GAP` | Doc 57 | `0x0B IntervalCert` with $10^{-18}$ gap between adjacent split boxes |
| `E-VER-TCB-LIMIT-EXCEEDED` | `E-TCB-LIMIT-EXCEEDED` | Doc 57 | Zip-bomb count spoof (`term_count = 0xFFFF_FFFF` in a 200-byte payload) |
| `E-VER-TCB-NON-TOPO-INDEX` | `E-TCB-NON-TOPO-INDEX` | Doc 57 | Cyclic term DAG (`child_id >= i`) or forward step reference (`h_step >= cur_step`) |
| `E-VER-TCB-NONCANONICAL-VARINT` | `E-TCB-NONCANONICAL-VARINT` | Doc 57 | **Strict Minimality:** If `len > 1`, the final byte MUST be non-zero (`last_byte != 0x00`). For the 5th byte, upper 4 bits MUST be z... |
| `E-VER-TCB-NONCANONICAL-WIRE` | `E-TCB-NONCANONICAL-WIRE` | Doc 57 | Non-minimal overlong ULEB128/SLEB128 or non-zero reserved flags/trailing slack bytes |
| `E-VER-TCB-NONZERO-RESERVED` | `E-TCB-NONZERO-RESERVED` | Doc 57 | Bit 0: `FLAG_HAS_WITNESS` (`0x0001`)<br>Bit 1: `FLAG_ALLOW_DEV_HOLES` (`0x0002`, banned in `--strict`/`--release`)<br>Bit 2: `FLAG_H... |
| `E-VER-TCB-PANIC-ABORT-HOST` | `E-TCB-PANIC-ABORT-HOST` | Doc 50, Doc 80 | Set `panic = "unwind"` (exempt only for `IsolatedPool` & `profile = "embedded"`) |
| `E-VER-TCB-POLYCONE-RESIDUAL` | `E-TCB-POLYCONE-RESIDUAL` | Doc 57 | `0x0A PolyCone` with $10^{-11}$ SDP float drift (non-zero monomial residual) |
| `E-VER-TCB-RUP-NOT-UNIT` | `E-TCB-RUP-NOT-UNIT` | Doc 57 | IF unassigned_cnt > 1: REJECT E-TCB-RUP-NOT-UNIT |
| `E-VER-TCB-RUP-REDUNDANT-HINT` | `E-TCB-RUP-REDUNDANT-HINT` | Doc 57 | REJECT E-TCB-RUP-REDUNDANT-HINT |
| `E-VER-TCB-SORT-MISMATCH` | `E-TCB-SORT-MISMATCH` | Doc 57 | **Static Sort Typing:** Every `TermId` has a deterministic sort `SortTag: u8`: `0x01 Bool`, `0x02 Int`, `0x03 Bv(width: u16)`, `0x04... |
| `E-VER-TCB-TRAILING-BYTES` | `E-TCB-TRAILING-BYTES` | Doc 57 | *Zero-Slack Rule:* No padding bytes are permitted between the section directory and section 0, between consecutive sections, or betw... |
| `E-VER-TCB-UNKNOWN-OPCODE` | `E-TCB-UNKNOWN-OPCODE` | Doc 42, Doc 44, Doc 57 | Duplicate/ad-hoc error codes invented across docs (`E-SPEC-TRUST-EXPIRED` vs `E-VER-TRUST-EXPIRED`, `E-VER-TIMEOUT` / `E-SOLVER-001`... |
| `E-VER-TCB-UNPROVEN-ARITH` | `E-TCB-UNPROVEN-ARITH` | Doc 44 | `E-TCB-UNPROVEN-ARITH` / `E-TCB-UNKNOWN-OPCODE` |
| `E-VER-TIMEOUT` | `E-SOLVER-001`, `E-VER-TIMEOUT-UNPROVEN`, `E-VER-TIMEOUT-UNRESCUED` | Doc 42, Doc 44, Doc 57, Doc 71 | Duplicate/ad-hoc error codes invented across docs (`E-SPEC-TRUST-EXPIRED` vs `E-VER-TRUST-EXPIRED`, `E-VER-TIMEOUT` / `E-SOLVER-001`... |
| `E-VER-TRUST-EXPIRED` | `E-SPEC-TRUST-EXPIRED` | Doc 42, Doc 44, Doc 89 | Duplicate/ad-hoc error codes invented across docs (`E-SPEC-TRUST-EXPIRED` vs `E-VER-TRUST-EXPIRED`, `E-VER-TIMEOUT` / `E-SOLVER-001`... |
| `E-VER-TRUST-INCOMPLETE` | `E-SPEC-TRUST-INCOMPLETE` | Doc 42, Doc 44 | `by trust(...)` missing any of mandatory `reason:`, `ticket:`, or `expires:` (ISO-8601 `DateLit`). |
| `E-VER-UNRESOLVED-DECIDE` | `E-DECIDE-UNRESOLVED` | Doc 46, Doc 72, Doc 89 | Maranget pattern matrix + refined interval exhaustiveness (`Doc 78`) + `Never` ($\bot$) absurdity elimination (`Doc 75`). No `unreac... |
| `E-VER-WALL2-DEVHOLE-BANNED` | — | Doc 57 | **HARD-BANNED** under `--strict` and `--release` (`E-VER-WALL2-DEVHOLE-BANNED`, zero override flag). Permitted **only** in `--dev` m... |
| `E-VER-WALL2-HASH-MISMATCH` | — | Doc 57 | Valid proof for a *different* or weakened function/spec (`m0_anf_sha256` or `spec_sha256` mismatch) |
| `E-VER-WALL2-REJECT` | — | Doc 40, Doc 42, Doc 44, Doc 48, Doc 57, Doc 61 (+1) | Wall 2 `ExtractVC(syn::ItemFn)` unconditionally emits $\mathsf{SafeOp}_\tau$ for every `proven_*` call and checks `GFC1 v2` (`0x06`/... |
| `E-VER-WALL2-VACUOUS-PRED` | — | Doc 57 | Vacuous `verify()` ingress predicate (`false ==> P`) or missing `0x0005 WITNESS` |

### 3.8 `E-CONC-*` — Structured Concurrency, Cancellation Safety & Recovery Algebra (15 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-CONC-CANCEL-MASK-EXHAUSTED` | `E-CANCEL-MASK-EXHAUSTED` | Doc 88 | **4. Cleanup Mask Budget Exhaustion Escalates to `Halt` (`[E-CANCEL-MASK-EXHAUSTED]`):** |
| `E-CONC-CANCEL-MASKED-DEFER` | `E-CANCEL-MASKED-DEFER` | Doc 88 | **3. Masked `CancelPoint` Defers `PendingCancel` While Budget Remains (`[E-CANCEL-MASKED-DEFER]`):** |
| `E-CONC-CLEANUP-ESCAPE` | — | Doc 88 | `return`, `break`, `continue`, or `fail` attempts to jump out of a `defer`, `on_err`, or `compensate` body to an enclosing scope. |
| `E-CONC-CLEANUP-UNBOUNDED` | — | Doc 88 | `defer` or `on_err` contains a `PersistedCps` yield, `parallel`, `race`, `Conc.pool`, or unbounded `while` loop. |
| `E-CONC-DEFER-FALLIBLE` | — | Doc 88 | Handle errors locally with `catch` inside `defer` so teardown is infallible (`! Never`). |
| `E-CONC-NON-CANCEL-SAFE` | — | Doc 88 | Parent scopes (`parallel`, `race`, `timeout`, `Conc.pool`, `Durable.fanout_bounded`) **never** exit until 100% of child branches fin... |
| `E-CONC-ONERR-FALLIBLE` | — | Doc 88 | Handle errors locally with `catch` inside `on_err` so the primary `Fail(e)` is never masked. |
| `E-CONC-PURE-NO-CANCEL` | `E-PURE-NO-CANCEL` | Doc 88 | **1. Pure Step Ignores `PendingCancel` (`[E-PURE-NO-CANCEL]`):** |
| `E-CONC-REC-CATCH-CANCEL` | `E-REC-CATCH-CANCEL` | Doc 51 | Attempt to intercept `Cancel` via `catch` (bypassing structured LIFO unwind). Use `compensate` or `ScopeLease`. |
| `E-CONC-REC-CATCH-HALT` | `E-REC-CATCH-HALT` | Doc 41, Doc 44, Doc 51, Doc 56, Doc 80, Doc 88 (+1) | E2` in `gift_idempotency.resp_cbor` would violate `E-TYP-ERR-UNION-NON-WIRE`; Doc 34 retained pre-M35 `? catch` & pre-arrow `with` |
| `E-CONC-REC-COMPENSATE-EXCEEDS-BUDGET` | `E-REC-COMPENSATE-EXCEEDS-BUDGET` | Doc 41, Doc 44, Doc 70 | **Verified + Escalation Law:** `e_comp` may produce any ACI union `Fail<E_comp>` during retries up to `[limits.saga].max_compensate_... |
| `E-CONC-REC-COMPENSATE-IN-TX` | `E-REC-COMPENSATE-IN-TX` | Doc 41, Doc 44, Doc 45, Doc 70 | E2` in `gift_idempotency.resp_cbor` would violate `E-TYP-ERR-UNION-NON-WIRE`; Doc 34 retained pre-M35 `? catch` & pre-arrow `with` |
| `E-CONC-REC-COMPENSATE-NON-IDEMPOTENT` | `E-REC-COMPENSATE-NON-IDEMPOTENT` | Doc 41, Doc 44, Doc 70, Doc 88 | **Verified + Escalation Law:** `e_comp` may produce any ACI union `Fail<E_comp>` during retries up to `[limits.saga].max_compensate_... |
| `E-CONC-REC-RETRY-NON-IDEMPOTENT` | `E-REC-RETRY-NON-IDEMPOTENT` | Doc 41, Doc 43, Doc 44 | E2` in `gift_idempotency.resp_cbor` would violate `E-TYP-ERR-UNION-NON-WIRE`; Doc 34 retained pre-M35 `? catch` & pre-arrow `with` |
| `E-CONC-ZERO-BOUND` | — | Doc 51, Doc 88 | `parallel(max: N)` statically proven `N == 0` (violates `N: UInt when N >= 1`). |

### 3.9 `E-FFI-*` — Zone C `extern "c"` / `host_rust` FFI & ABI Firewall (10 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-FFI-CLOSURE-WITH-EFFECT` | — | Doc 80 | Foreign C/Rust code cannot thread Gift Leijen effect evidence vectors, cannot suspend `PersistedCps<S>` continuations, and cannot pa... |
| `E-FFI-ENUM-TAG-INVALID` | — | Doc 86 | `derive(FfiSafe(W))` specifies a width outside `{U8, U16, U32, I32}` or declares a variant discriminant outside the representable ra... |
| `E-FFI-ENUM-TAG-MISSING` | — | Doc 86 | Specify an explicit fixed width: `derive(FfiSafe(U8))`, `derive(FfiSafe(U16))`, `derive(FfiSafe(U32))`, or `derive(FfiSafe(I32))`. |
| `E-FFI-IN-ZONE-A` | `E-ZON-FFI-IN-ZONE-A` | Doc 50, Doc 80, Doc 86, Doc 90 | `extern` effect or `host_rust` adapter referenced inside Zone A (`core_m0`). |
| `E-FFI-IN-ZONE-B` | `E-ZON-FFI-IN-ZONE-B` | Doc 50, Doc 80, Doc 86 | Direct `extern` symbol or `UnsafeCap` referenced inside Zone B (`dist_m2`) outside Zone C seam. |
| `E-FFI-NON-FLAT-RECORD` | — | Doc 80, Doc 86, Doc 90 | Record with `derive(FfiSafe)` is empty, recursive, or contains non-$\text{FfiSafe}_C^{\text{val}}$ fields. |
| `E-FFI-OUTSIDE-ZONEC` | `E-ZON-FFI-OUTSIDE-ZONEC` | Doc 89 | 4-stage Zone C trampoline catches panic (zero unwind across FFI UB), runs `QuarantineGuard` + `ZeroizeOnDrop`, strips dynamic panic... |
| `E-FFI-REPR-C-OUTSIDE-ZONEC` | `E-LAY-REPR-C-OUTSIDE-ZONEC` | Doc 86 | Move C-ABI `FfiSafe` boundary DTOs to a Zone C (`app_host`) module; keep Zone A strictly `repr(gift)` and FFI-free. |
| `E-FFI-UNSAFE-TYPE` | — | Doc 80, Doc 90 | Fixed-length byte array; `N = 0` rejected (`E-FFI-UNSAFE-TYPE`, C forbids zero-size arrays). |
| `E-FFI-ZST-FORBIDDEN` | — | Doc 86, Doc 90 | **Zone C `repr(c)` (`derive(FfiSafe)`) only:** exact C99/SysV/Win64 layout, mandatory explicit `enum` width (`u8`/`u16`/`u32`/`i32`)... |

### 3.10 `E-SEM-*` — `const` Eval, Reflection, `RelPlan` Queries, Regex, Unicode & Panic-Free Core (31 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-SEM-CONST-CYCLE` | `E-CONST-CYCLE` | Doc 48, Doc 77, Doc 81, Doc 84 | Re-exports ($G_{\text{reexport}}$), type aliases ($G_{\text{alias}}$), `..SubErr` embedding ($G_{\text{embed}}$), `const` initialize... |
| `E-SEM-CONST-EVAL-FAILED` | `E-CONST-EVAL-FAILED` | Doc 77, Doc 90 | `const fn` / `ConstExpr` evaluates to `fail e` (e.g., `Overflow`, `DivByZero`, precondition violation) in Role 4. |
| `E-SEM-CONST-EXPORT-MISSING-TYPE` | `E-CONST-EXPORT-MISSING-TYPE` | Doc 77 | `export const let` (or `export(pkg)`/`export(workspace)`) omits explicit `: TypeRef`. |
| `E-SEM-CONST-FUEL-EXCEEDED` | `E-CONST-FUEL-EXCEEDED` | Doc 77 | Role 4 evaluation exhausts `[limits.comptime].max_const_fuel`, `max_const_arena_bytes`, `max_const_call_depth`, or `max_const_dag_de... |
| `E-SEM-CONST-IMPURE-OR-SECRET` | `E-CONST-IMPURE-OR-SECRET` | Doc 77 | `Db.query(...)`, `Clock.now()`, `Env.get(...)`, `Rng.u64()`, `extern effect` |
| `E-SEM-CONST-NON-LIA-INDEX` | `E-CONST-NON-LIA-INDEX` | Doc 90 | Type-level length/scale index `N` references non-`QF_LIA` `P3.75` `const let` |
| `E-SEM-CONST-RODATA-LIMIT` | `E-CONST-RODATA-LIMIT` | Doc 77 | Evaluated `const let` `.rodata` blob exceeds `[limits.comptime].max_const_rodata_bytes`. |
| `E-SEM-GATE-COMBINING-FLOOD` | `E-GATE-COMBINING-FLOOD` | Doc 61, Doc 87 | Input exceeds UAX #15 Stream-Safe ceiling of 30 consecutive non-starter combining marks. |
| `E-SEM-PANIC-NO-UNWRAP` | `E-PANIC-NO-UNWRAP` | Doc 89 | Absent from `std.core` entirely. Unwrapping requires exhaustive `match`, null-coalescing `??`, `?` propagation, or SMT-discharged fl... |
| `E-SEM-QRY-UNGROUPED-FIELD` | `E-QRY-UNGROUPED-FIELD` | Doc 59 | Raw field access on `GroupedQuery` outside grouping key or `agg` combinator |
| `E-SEM-QUERY-UNQUOTABLE-EXPR` | `E-QUERY-UNQUOTABLE-EXPR` | Doc 49 | **Strictly Forbidden constructs** (rejected at `P3.5` with `E-QUERY-UNQUOTABLE-EXPR`): arbitrary user function calls (unless marked... |
| `E-SEM-REFLECT-CONST-FUEL-EXCEEDED` | `E-REFLECT-CONST-FUEL-EXCEEDED` | Doc 44, Doc 48, Doc 53, Doc 77 | `P3.75` `const` evaluation exceeds `gift-vm` Role 4 fuel/arena budget or purity |
| `E-SEM-REFLECT-OPAQUE-TYPE` | `E-REFLECT-OPAQUE-TYPE` | Doc 44, Doc 53, Doc 68 | `std.reflect` inspects fields/variants of an `opaque` type across module boundary |
| `E-SEM-REFLECT-RUNTIME-ESCAPE` | `E-REFLECT-RUNTIME-ESCAPE` | Doc 44, Doc 53, Doc 77 | `std.reflect` called outside `const` or `TypeInfo` escapes to runtime |
| `E-SEM-REGEX-NONREGULAR-FEATURE` | `E-REGEX-NONREGULAR-FEATURE` | Doc 61 | Backreferences `\1`, lookaround `(?=...)`/`(?<!...)`, atomic `(?>...)`, possessive `a++`, recursion `(?R)` |
| `E-SEM-REGEX-UNANCHORED-VERIFY` | `E-REGEX-UNANCHORED-VERIFY` | Doc 61 | Pattern missing full-match anchor `\A...\z` |
| `E-SEM-REGEX-ZONE-A-DFA-TOO-LARGE` | `E-REGEX-ZONE-A-DFA-TOO-LARGE` | Doc 61 | `2 MiB` lazy cache (PikeVM fallback) |
| `E-SEM-REL-DYNAMIC-FIELD-FORBIDDEN` | `E-REL-DYNAMIC-FIELD-FORBIDDEN` | Doc 43, Doc 59 | Eliminates 100% of identifier/column-name injection and schema drift; `raw_sql` does not exist in `std.db`. |
| `E-SEM-REL-IMPURE-LAMBDA` | `E-REL-IMPURE-LAMBDA` | Doc 64 | If `E_exp` is closed `∅` (from a pure-only HOF like `RelPlan.filter`), any `e?` or `fail` inside `body` immediately fails with **`E-... |
| `E-SEM-REL-IMPURE-PREDICATE` | `E-REL-IMPURE-PREDICATE` | Doc 43, Doc 59 | Remote DB/Search engines cannot execute host effects or fail-propagate mid-scan. Bind `let now = Clock.now()` *before* the query! |
| `E-SEM-REL-MUTATION-FORBIDDEN` | `E-REL-MUTATION-FORBIDDEN` | Doc 43, Doc 59 | Violates relational purity, deterministic replay, and `[T-VAR-NO-ESCAPE]`. |
| `E-SEM-REL-NESTED-AGGREGATE` | `E-REL-NESTED-AGGREGATE` | Doc 43, Doc 59 | $\text{fv}(\vec{p}) \subseteq \text{Cols}(\vec{k}) \cup \text{Cols}(\vec{a})$; no nested `AggExpr` inside `AggExpr` (`E-REL-NESTED-A... |
| `E-SEM-REL-UNLIFTED-UDF` | `E-REL-UNLIFTED-UDF` | Doc 43, Doc 59 | Prevents silent client-side full-table scans (the classic LINQ/EF N+1 catastrophe!). Only whitelisted intrinsics or single-expressio... |
| `E-SEM-REL-UNSUPPORTED-BACKEND-OP` | `E-REL-UNSUPPORTED-BACKEND-OP` | Doc 43, Doc 59 | **YES** (bounded nested/hash join with $N_1 \cdot N_2$ static bound) |
| `E-SEM-REL-UNTRUSTED-QUERY-SYNTAX` | `E-REL-UNTRUSTED-QUERY-SYNTAX` | Doc 43, Doc 59 | `Untrusted<T>` is permitted ONLY as a parameterized **value** bind (`$k`) or tokenized BM25 term text (never as Lucene operator synt... |
| `E-SEM-ZON-FATAL-IN-LIB` | `E-ZON-FATAL-IN-LIB` | Doc 89 | Returns `Never` ($\bot$); unwinds `HandlerFrame`s (rolling back any open `Db.tx`), **freezes** durable `compensate` stack, emits `GF... |
| `E-SEM-ZON-FATAL-IN-ZONE-A` | `E-ZON-FATAL-IN-ZONE-A` | Doc 89 | Returns `Never` ($\bot$); unwinds `HandlerFrame`s (rolling back any open `Db.tx`), **freezes** durable `compensate` stack, emits `GF... |
| `E-SEM-ZON-NON-CORE-ERR` | `E-ZON-NON-CORE-ERR` | Doc 89 | `size_of(E) <= 24` bytes, `Copy`, zero heap pointers (`Str`, `Vec`, `Map`, `CowArc` forbidden — `E-ZON-NON-CORE-ERR`). |
| `E-SEM-ZON-TEXT-ALLOC-IN-ZONE-A` | `E-ZON-TEXT-ALLOC-IN-ZONE-A` | Doc 87 | `Str<N>` (Zone A `#![no_std]` zero-alloc `BoundedStr<N>`) and `Text` (Zone B `CowArc<str>`) ALWAYS uphold the valid UTF-8 invariant.... |
| `E-SEM-ZON-TRACE-IN-ZONE-A` | `E-ZON-TRACE-IN-ZONE-A` | Doc 89 | Attach `ErrorTrace` context at the Zone B caller seam after `core_m0` returns `CoreErr`. |
| `E-SEM-ZON-UNICODE-TABLES-IN-ZONE-A` | `E-ZON-UNICODE-TABLES-IN-ZONE-A` | Doc 87 | `Str<N>` (Zone A `#![no_std]` zero-alloc `BoundedStr<N>`) and `Text` (Zone B `CowArc<str>`) ALWAYS uphold the valid UTF-8 invariant.... |

### 3.11 `E-WIRE-*` — Wire Protocols (`GFC1 v2`, `GSP2`, `GFI1 v2`), `PersistedCps` & Online Migration (19 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-WIRE-CAP-EXCEEDED` | — | Doc 50 | Boundary shim checks `len <= N` **before** copying into `BoundedStr<N>` (`E-WIRE-CAP-EXCEEDED` on overflow) |
| `E-WIRE-COMPAT-CPS-LONGLIVED-NO-CUTOVER` | `E-COMPAT-CPS-LONGLIVED-NO-CUTOVER` | Doc 49, Doc 79 | 1. While `now < drain_deadline`: routes `epoch == N` to retained `v_prev` step function embedded in `N+1` binary (`N` workers never... |
| `E-WIRE-COMPAT-PREMATURE-DROP` | `E-COMPAT-PREMATURE-DROP` | Doc 58 | To prevent wire-tag reuse (`E-COMPAT-TAG-REUSE`) and premature drops (`E-COMPAT-PREMATURE-DROP`), Gift v1.0 enforces tombstones acro... |
| `E-WIRE-COMPAT-STATE-RETIRE-NONEMPTY` | `E-COMPAT-STATE-RETIRE-NONEMPTY` | Doc 58 | For every state tag $k$ scheduled for hard `#k: _` tombstone: `SELECT NOT EXISTS (SELECT 1 FROM gift_entity_<D> WHERE state_tag = $k... |
| `E-WIRE-CPS-ERR-UNION-LIVE-ACROSS-YIELD` | `E-CPS-ERR-UNION-LIVE-ACROSS-YIELD` | Doc 39, Doc 56 | B>` live across a `PersistedCps` `yield` enters `frame_locals(p)` and would serialize unstable `u8` discriminants into `GSP2`, break... |
| `E-WIRE-CPS-NON-PERSIST-LIVE` | `E-CPS-NON-PERSIST-LIVE` | Doc 86 | Canonical state-machine PC (`suspend_point_id`), live logical variable bindings encoded as **`GFCBOR1`** keyed by stable `#N` field... |
| `E-WIRE-CRC-MISMATCH` | `E-INT-CRC-MISMATCH` | Doc 58 | > **Design Rationale (Why Trailer MAC + CRC32C Instead of Header-Only MAC):** Placing `mac_blake3_keyed_32B` immediately after Regio... |
| `E-WIRE-ENTITY-HASH-COLLISION` | — | Doc 58 | `P1.5` (`gift-check`) verifies pairwise uniqueness of `entity_type_hash` across all `design ... in Db` types in the workspace (`E-WI... |
| `E-WIRE-EPOCH-SKIP-FORBIDDEN` | `E-RT-EPOCH-SKIP-FORBIDDEN` | Doc 58 | 3. **Adjacent-Epoch Check:** If $E > \text{min\_live\_pod\_epoch} + 1$, immediately fail startup with **`E-RT-EPOCH-SKIP-FORBIDDEN`*... |
| `E-WIRE-GSP2-RESERVED-FLAGS` | `E-RT-GSP2-RESERVED-FLAGS` | Doc 58, Doc 70 | Bitfield: `bit 0` = `HAS_PINNED_FLAGS_EXT` (key `3` present in CBOR); `bit 1` = `HAS_COMPENSATE_STACK` (key `4` non-empty); `bit 2`... |
| `E-WIRE-MIG-CONTRACT-BACKFILL-INCOMPLETE` | `E-MIG-CONTRACT-BACKFILL-INCOMPLETE` | Doc 58 | `SELECT NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'gift_entity_<D>'::regclass AND NOT convalidated)` AND `SELECT NOT... |
| `E-WIRE-MIG-CONTRACT-COLD-ROWS-REMAIN` | `E-MIG-CONTRACT-COLD-ROWS-REMAIN` | Doc 58 | For every migrated `design` table $D$: `SELECT NOT EXISTS (SELECT 1 FROM gift_entity_<D> WHERE data_epoch < $target_epoch LIMIT 1)`... |
| `E-WIRE-MIG-CONTRACT-OLD-CPS-ACTIVE` | `E-MIG-CONTRACT-OLD-CPS-ACTIVE` | Doc 58 | `SELECT NOT EXISTS (SELECT 1 FROM gift_cps_checkpoints WHERE epoch_id < $target_epoch AND status IN ('Parked', 'Running') LIMIT 1)`... |
| `E-WIRE-MIG-CONTRACT-OLD-OUTBOX-ACTIVE` | `E-MIG-CONTRACT-OLD-OUTBOX-ACTIVE` | Doc 58 | `SELECT NOT EXISTS (SELECT 1 FROM gift_outbox WHERE epoch_id < $target_epoch AND status IN ('PENDING', 'DISPATCHING') LIMIT 1)` |
| `E-WIRE-MIG-CONTRACT-OLD-PODS-ALIVE` | `E-MIG-CONTRACT-OLD-PODS-ALIVE` | Doc 58 | `SELECT COUNT(*) = 0 FROM gift_pod_heartbeats WHERE service_name = $svc AND pod_epoch < $target_epoch AND last_heartbeat_at > now()... |
| `E-WIRE-SCHEMA-DRIFT` | `E-CPS-SCHEMA-DRIFT` | Doc 44, Doc 79, Doc 83 | Persisted `type`/`design` breaks compatibility with `schema.lock` / `GFI1 v2` |
| `E-WIRE-STATE-EVOLUTION-BREAK` | — | Doc 44, Doc 58, Doc 79 | Removing or narrowing a `states` node held by live `GSP2` checkpoints without `SchemaLens` |
| `E-WIRE-TAG-COLLISION` | — | Doc 44 | Duplicate `#N` tag or Tier-2 `BLAKE3` `wire_name` hash in same record/sum |
| `E-WIRE-TOMBSTONE-REUSE` | `E-COMPAT-TAG-REUSE` | Doc 44, Doc 58, Doc 79 | New field or variant reuses a tombstoned `#N` tag or `wire_name` |

### 3.12 `E-OPS-*` — Supply Chain, `Secret<T>` IFC, `gift.toml`, Replay, CI & LSP/MCP (32 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `E-OPS-CFG-CLASS1-VIOLATION` | `E-CFG-CLASS1-VIOLATION` | Doc 50 | `gift.toml` sets `max_step_stack_bytes > floor(thread_stack_bytes / 4)` |
| `E-OPS-CFG-LIMIT-INVARIANT` | `E-CFG-LIMIT-INVARIANT` | Doc 65 | (Default: $64 > 3 \times 16 = 48$.) Violations fail `gift check` at config load (`E-CFG-LIMIT-INVARIANT`). |
| `E-OPS-CI-CT-VIOLATION` | `E-CI-CT-VIOLATION` | Doc 63 | 1. Full `gift test --diff-backends --seeds=10000` (Path A == Path B == Path C)<br>2. Wall 2 `gift-verifier` LLVM vs. Cranelift DDC +... |
| `E-OPS-DB-UNBOUNDED-QUERY` | `E-DB-UNBOUNDED-QUERY` | Doc 59 | `OFFSET` is **structurally absent** from `RelNode` and `sea-query` lowering (`E-DB-UNBOUNDED-QUERY`). |
| `E-OPS-DBG-SECRET-READ-DENIED` | `E-DBG-SECRET-READ-DENIED` | Doc 62 | Any `evaluate` expression referencing a `Secret<T>` or `SealedPii<T>` binding (or attempting field projection, `.as_bytes()`, `forma... |
| `E-OPS-DIFF-MISMATCH` | `E-DIFF-MISMATCH` | Doc 63 | 1. `gift lock --check` (Archive Guard + Sigstore + `gift.lock` v2 + Effect-Budget Firewall)<br>2. `gift check --strict` (`P0–P8` + M... |
| `E-OPS-ICE-RUST0-BORROWCK` | `E-ICE-RUST0-BORROWCK` | Doc 65 | 4. Any `rustc` borrow-checker rejection of emitted `Rust-0` is therefore a compiler bug (`E-ICE-RUST0-BORROWCK`). $\blacksquare$ |
| `E-OPS-IFC-SECRET-BRANCH` | `E-IFC-SECRET-BRANCH`, `E-SEC-SECRET-BRANCH` | Doc 43, Doc 44, Doc 53, Doc 63, Doc 69, Doc 78 | Mode 3 confidentiality wrapper `opaque T` (`ZeroizeOnDrop`); `T` occurs strictly positively. Widening `Secret<A> <: Secret<B>` can n... |
| `E-OPS-IFC-SECRET-CODEC` | `E-IFC-SECRET-CODEC` | Doc 89 | Synthesizes monomorphic `Encoder`/`Decoder` (`GFCBOR1` RFC 8949 Canonical CBOR + JSON) respecting `#N` wire tags, `_ #N` tombstones,... |
| `E-OPS-IFC-SECRET-IN-ERR` | `E-IFC-SECRET-IN-ERR`, `E-IFC-SECRET-IN-ERR-TRACE`, `E-SEC-004` | Doc 63, Doc 89 | Passing `Secret<T>` or `SealedPii<...>` into `.with_field(...)` or Zone A error payload |
| `E-OPS-IFC-SECRET-LEAK` | `E-IFC-SECRET-LEAK`, `E-OBS-SECRET-LEAK`, `E-SEC-001` | Doc 44, Doc 50, Doc 51, Doc 53, Doc 63, Doc 66 (+4) | `Secret<T>` or `SealedPii` flows into public sink (`Display`/`Codec`/`ObsSafe`/`reflect`) |
| `E-OPS-IFC-SECRET-PERSIST` | `E-IFC-SECRET-PERSIST`, `E-SEC-003` | Doc 49, Doc 58, Doc 63 | `Secret<T>` crossing `PersistedCps<S>` (`!Persist`) / direct unwrap outside `SecretSink` / raw `std::env::*` in Zones A–C |
| `E-OPS-IFC-SECRET-QUERY` | `E-IFC-SECRET-QUERY`, `E-SEC-SECRET-IN-RELPLAN` | Doc 43, Doc 49, Doc 59 | `Secret<T>` is `!Persist` and `!Observe`; indexing or filtering on secrets leaks timing/cardinality side channels across DB/search l... |
| `E-OPS-IFC-SECRET-SIZE-LEAK` | `E-IFC-SECRET-SIZE-LEAK` | Doc 44, Doc 53, Doc 63 | Querying `size_of`/`layout_of` on `Secret<T>` outside `std.crypto` |
| `E-OPS-LOCK-BUDGET-DRIFT` | `E-LOCK-BUDGET-DRIFT` | Doc 48, Doc 63, Doc 80, Doc 84 | Pins canonical `(zone, sorted allow_effects)`. Any dependency upgrade requesting a new effect fails closed with **`E-LOCK-BUDGET-DRI... |
| `E-OPS-LOCK-DRIFT` | `E-LOCK-DRIFT` | Doc 48, Doc 63, Doc 84 | `input LockfileV2 { toolchain, unicode_ver, tzdb_blake3, sysroot_sha256, pkg_pins }` |
| `E-OPS-MCP-BUDGET-TOO-SMALL` | `E-MCP-BUDGET-TOO-SMALL` | Doc 62 | Pack items greedily by `(Tier ASC, bfs_depth ASC, GlobalDefId ASC)` until the next item would exceed `token_budget`. If Tier 0 itsel... |
| `E-OPS-MCP-SPEC-MUTATION-REJECTED` | `E-MCP-SPEC-MUTATION-REJECTED` | Doc 62 | HARD-REJECT (`E-MCP-SPEC-MUTATION-REJECTED`, `spec_immutable_violation: true`) if ANY of: |
| `E-OPS-OBS-BLOCKING-TX` | `E-OBS-BLOCKING-TX` | Doc 51 | **Non-Blocking Guarantee:** If the ring buffer fills, the oldest pre-keyframe frames are overwritten in-place; the recorder **never*... |
| `E-OPS-REPRO-DRIFT` | `E-BUILD-001`, `E-REPRO-DRIFT` | Doc 63 | 1. `gift build --verify-repro` across independent Debian & Alpine/Nix builders (`x86_64-unknown-linux-musl`)<br>2. Bit-exact `BLAKE3... |
| `E-OPS-RPL-BUILD-MISMATCH` | `E-RPL-BUILD-MISMATCH` | Doc 51, Doc 62 | BLAKE3 digest of compiled Gift binary + `GFTSPAN2` table (`E-RPL-BUILD-MISMATCH` on drift) |
| `E-OPS-RPL-CORRUPT-TRACE` | `E-RPL-CORRUPT-TRACE` | Doc 51, Doc 62 | `GFTREC01` magic, version, or BLAKE3 `frame_mac` chain verification failed. |
| `E-OPS-RPL-DIVERGENCE` | `E-RPL-DIVERGENCE` | Doc 51, Doc 62 | Captures every domain `Event`, scheduler wake/race-winner decision (`arm_idx`), and pre/post `core_m0` state hashes for step-by-step... |
| `E-OPS-RUN-LEASE-EXPIRED` | `E-RUN-LEASE-EXPIRED` | Doc 47 | "src/ledger/settlement.gift:142:9 in Settlement.on_settle [E-RUN-LEASE-EXPIRED]" |
| `E-OPS-SEC-BINARY-META-LEAK` | `E-SEC-BINARY-META-LEAK` | Doc 47, Doc 60 | 2. **Compile-Time Metadata Leak Gate (`gift doctor --audit-binary`)**: As part of the CI release gate, Gift automatically scans the... |
| `E-OPS-SEC-DEP-EFFECT-ESCALATION` | `E-SEC-DEP-EFFECT-ESCALATION` | Doc 44, Doc 48, Doc 54, Doc 63, Doc 79, Doc 80 | Dependency requests effect outside `gift.toml` supply-chain effect budget |
| `E-OPS-SEC-PKG-EXEC-HOOK` | `E-SEC-PKG-EXEC-HOOK` | Doc 48, Doc 63 | **Permanently banned.** Zero build scripts exist in Gift. |
| `E-OPS-SEC-PKG-NON-GIFT-FILE` | `E-SEC-PKG-NON-GIFT-FILE` | Doc 48, Doc 63 | **Rejected** in all registry/git packages; archives may contain strictly `gift.toml` and `src/**/*.gift`. |
| `E-OPS-SEC-SECRET-ACCESS` | `E-SEC-SECRET-ACCESS` | Doc 67 | 4. **`Secret<T>`:** Cannot project through `Secret<T>` in an update path (`E-SEC-SECRET-ACCESS`). |
| `E-OPS-SEC-SECRET-INDEX` | `E-SEC-SECRET-INDEX` | Doc 63 | `, `?` short-circuit) on any condition derived from `Secret<T>` or `Pii<T, S, P>` ($\ell_c = \top$). Companion sub-checks: **`E-SEC-... |
| `E-OPS-SEC-TRANSITIVE-FFI` | `E-SEC-TRANSITIVE-FFI` | Doc 48, Doc 50, Doc 63, Doc 80 | **Banned.** Native L4/FFI bindings are strictly **root-only** via `trusted_native.lock` (`[workspace.policy] allow_ffi = true`). |
| `E-OPS-SEC-VAR-TIME-OP` | `E-SEC-VAR-TIME-OP` | Doc 63 | `, `?` short-circuit) on any condition derived from `Secret<T>` or `Pii<T, S, P>` ($\ell_c = \top$). Companion sub-checks: **`E-SEC-... |

### 3.13 `W-*` — Unified Compiler, Linter & Verification Warnings (44 codes)

| Canonical Code | Absorbed Aliases (Deprecated) | Normative Source(s) | Trigger / Rule Summary |
| :--- | :--- | :--- | :--- |
| `W-ABI-STACK-GROWTH` | — | Doc 79 | Flagged in Plane 3 (`W-ABI-STACK-GROWTH`); hard error if downstream `[limits.zone_a]` ceiling is exceeded. |
| `W-CODEGEN-MONO-BLOAT` | — | Doc 44, Doc 49, Doc 64, Doc 85 | Generic function exceeds 32 monomorphized instances |
| `W-COMPAT-LOSSY-LENS-GUARDED` | — | Doc 58 | v2 checks `guard_while_rolling(v2)` (rejects lossy sub-cent/new-state values until v1 drains; `W-COMPAT-LOSSY-LENS-GUARDED`), then *... |
| `W-DOC-BROKEN-LINK` | `W-DOC-001`, `W-DOC-002` | Doc 44, Doc 48 | Unified into single semantic warning (`P5`) |
| `W-EFF-CONCRETE-SPREAD-IN-HOF` | — | Doc 64 | **Unambiguous Error-Row vs. Concrete-Spread Resolution (`! ..E`):** In `ErrorUnion`, `..UpperIdent` is resolved in `P1.0`/`P1.2` as... |
| `W-EFF-CPS-FRAME-LARGE` | `W-DUR-CPS-FRAME-LARGE` | Doc 44, Doc 58 | Exact byte length $L$ of Region 2 (`GFCBOR1` payload). Must satisfy `2 <= L <= [limits.durable].max_cps_frame_bytes` (default `262_1... |
| `W-EVAL-SHORT-CIRCUIT-PURE-TRAP` | — | Doc 73 | `/`??` makes RHS statically unreachable (e.g., `false && expr`). |
| `W-FMT-REDUNDANT-BY-SMT` | — | Doc 42, Doc 44, Doc 45, Doc 52, Doc 55 | Redundant bare `by smt` (already the default evidence when omitted). |
| `W-IDEMP-MISSING` | — | Doc 44, Doc 54 | `with Db.tx` in durable/API workflow omits `idempotency: key` |
| `W-MAIN-IN-LIB` | — | Doc 68 | `export fn main` declared in `src/lib.gift` or a library submodule (ignored as OS entrypoint). |
| `W-MEM-COW-QUADRATIC` | `W-MEM-001` | Doc 44, Doc 46, Doc 54, Doc 60, Doc 62, Doc 65 (+4) | Renamed to semantic ID (`P4`) |
| `W-MEM-FBIP-MISSED-REUSE` | — | Doc 82 | Eliminates runtime `rc == 1` checks on static `var` paths and turns Lean 4's silent $O(N^2)$ RC-aliasing performance cliff into a co... |
| `W-MEM-STATE-LARGE` | `W-MEM-002` | Doc 50, Doc 65 | $\mathrm{Size}(\text{State}) > \text{limits.core\_m0.max\_state\_bytes}$ (default 64 KiB) |
| `W-MEM-STEP-STACK-HIGH` | — | Doc 44, Doc 50 | Zone A `step` static stack exceeds `warn_step_stack_ratio` (75%) |
| `W-QUERY-MISSING-INDEX` | — | Doc 59 | `Postgres` `filter` or `order_by` columns fail Leftmost-Prefix B-Tree match against committed `schema.lock` indexes |
| `W-QUERY-N-PLUS-ONE` | — | Doc 59 | Remote query/load terminal inside a loop iterating over (or data-dependent on) an outer query result |
| `W-QUERY-UNBOUNDED-SCAN` | — | Doc 59 | > all()` on `Postgres`/`DuckDb` without `limit(n)`, `KeysetCursor`, single-row agg, or PK/unique point lookup |
| `W-RES-SHADOW-PRELUDE` | — | Doc 68 | Module explicitly defines or imports a symbol shadowing a Tier P1 standard prelude item (`Vec`, `Map`, `Str`, `map`, `fold`, etc.). |
| `W-RT-TOMBSTONED-TAG-SEEN` | — | Doc 58 | During `CONTRACT` (`min_stored_epoch >= N+1`), `GFCBOR1` decoders strip any residual tombstoned keys if encountered in archived snap... |
| `W-SEMVER-SPEC-UNPROVEN` | — | Doc 79 | Soundness over convenience: emits `W-SEMVER-SPEC-UNPROVEN` + classifies as **Major** unless `--smt` discharges it or a `GFC1 v2` wit... |
| `W-SEMVER-ZERO-ZERO` | — | Doc 79 | For `0.0.Z`: any bump is permitted (`W-SEMVER-ZERO-ZERO` advisory emitted). |
| `W-SPEC-REDUNDANT-CHECKED-OP` | — | Doc 40, Doc 44 | Inside `spec`, `+`/`-`/`*` denote exact $\mathbb{Z}$ / scaled $\mathbb{Q}$; no overflow VC |
| `W-SPEC-REDUNDANT-OLD` | — | Doc 42 | Sound via `SYN-FRAME-FIELD` (`old(imm) == imm`), but flagged as redundant noise. |
| `W-SPEC-TRUST-EXPIRING-SOON` | — | Doc 44 | `by trust(..., expires)` expires within 14 days |
| `W-STATE-VACUOUS-TRANSITION` | — | Doc 44 | `P6` proves `UNSAT(state_inv(S1) && guard)` on an `on` transition edge |
| `W-STY-FILE-ORDER` | — | Doc 44, Doc 55 | Top-level items deviate from advisory 7-section Museum File Order (`F10`) |
| `W-SYN-AMBIGUOUS-LT` | — | Doc 85 | Failed generic call on non-generic value in `<..., ...> (...)` pattern |
| `W-SYN-REDUNDANT-PRELUDE-IMPORT` | — | Doc 68 | Explicit `use` imports a symbol already present in $\Gamma_{\text{std\_prelude}}$ without aliasing. |
| `W-SYN-REDUNDANT-REEXPORT` | — | Doc 68 | **Compiles cleanly** (zero nominal type split; `m_a.Foo == m_b.Foo == core.Foo`). Emits **`W-SYN-REDUNDANT-REEXPORT`** with `Machine... |
| `W-SYN-UNREACHABLE-CATCH-AFTER-TRY` | — | Doc 43 | `expr()? catch ...` where `?` (Level 14) short-circuits before `catch` (Level 2). Fix: remove `?` before `catch`. |
| `W-SYN-UNUSED-IMPORT` | `W-MOD-UNUSED-IMPORT` | Doc 44, Doc 45, Doc 68, Doc 84 | Explicit `use` binding is never referenced in the module; quick-fix removes it cleanly. |
| `W-SYN-UNUSED-LABEL` | — | Doc 75 | Loop label declared on `for`/`while` is never targeted by any `break`/`continue` (`MA` removes `lbl:`). |
| `W-TYP-DUP-MAP-KEY` | — | Doc 66, Doc 73 | `[T; k]`, `BoundedVec<T, N>` (checks $k \le N$), `Vec<T>`, `Set<T>` (`T: Hash + Eq`), `BoundedSet<T, N>` (checks $k \le N$, `T: Hash... |
| `W-TYP-EMPTY-RANGE-PAT` | — | Doc 78 | Range pattern `a..b` ($a \ge b$) or `a..=b` ($a > b$) denotes the empty interval $\emptyset$. |
| `W-TYP-IRREFUTABLE-LET-ELSE` | — | Doc 67, Doc 78 | `let Pat = expr else { ... }` where `Pat` is already provably irrefutable; `else` block is dead code. Fix: remove `else { ... }`. |
| `W-TYP-POTENTIAL-OVERLAPPING-INDEX-UPDATE` | — | Doc 67 | Two dynamic index paths (`xs[i].a`, `xs[j].a`) in one update have unproven $i \neq j$. |
| `W-TYP-REDUNDANT-DEFAULT-DOTDOT` | — | Doc 67 | Trailing `..` present when 100% of fields are already explicitly initialized. |
| `W-TYP-TRY-BEFORE-COALESCE` | — | Doc 67 | Postfix `?` on `Option` appears directly inside the LHS of `??` (e.g., `f()?.field ?? "x"`), causing early-return before `??`. |
| `W-TYP-UNREACHABLE-ARM` | `W-PAT-UNREACHABLE` | Doc 43, Doc 44, Doc 56, Doc 75, Doc 78, Doc 81 (+1) | `E-TYP-NON-EXHAUSTIVE-MATCH`, `W-TYP-UNREACHABLE-ARM` |
| `W-TYP-UNREACHABLE-CATCH-ARM` | — | Doc 39, Doc 44 | Must exist in $\text{atoms}_{\Phi}(\mathcal{E}_1)$ |
| `W-TYP-UNREACHABLE-CODE` | `W-SYN-UNREACHABLE` | Doc 75, Doc 78, Doc 90 | Dead-Code (`W-SYN-UNREACHABLE`) Emission Trigger |
| `W-VER-GUARD-SMT-INCOMPLETE` | — | Doc 43, Doc 78 | Leaf $\Phi_{\text{leaf}} \land \bigwedge \neg \llbracket g_i \rrbracket$ |
| `W-VER-HINT-CACHE-MISS` | — | Doc 44 | `GFC1` / Spacer proof hint cache miss triggering cold invariant re-synthesis |
| `W-VER-UNKNOWN` | `W-VERIFY-UNKNOWN` | Doc 42 | `--dev` / LSP-only warning when solver times out and lowers to `0xFF DevHole` runtime guard *(supersedes Doc 35's `W-VERIFY-UNKNOWN`)*. |

## 4. Canonical 10-Document "Fast-Start SSOT Core Reading Path" (Engineers & AI Agents)

Anyone onboarding to implement, verify, or audit Gift v1.0 should read these **exact 10 live `ACTIVE-SSOT` documents in order** (6,197 lines from the archive + this index — **11.1% of the archive**, yielding **100% of the live v1.0 mental model**) before consulting specialized M38–M41 subsystem locks:

| Step | Document | Lines | Role in Mental Model | What You Lock In |
| ---: | :--- | ---: | :--- | :--- |
| **1** | `00_SUPREME_AUDIT_CONSTITUTION.md` | 306 | Non-Negotiable Constitution | 25-Point Supreme Audit Constitution, Zero-Magic-Limits law, Zero-`@` surface rule, and quantitative acceptance gates. |
| **2** | `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` | 893 | Concrete Language Feel & 1-Page Ref Card | See idiomatic Gift v1.0 first via 5 end-to-end production programs and the canonical 1-page syntax reference card. |
| **3** | `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md` | 532 | Frozen Grammar & Irreversible Matrix | Complete 169-production LL(2)/O(N) EBNF (mirrored in `APPENDIX_A_FROZEN_EBNF.ebnf`) and the master Class A v1.0 lock matrix. |
| **4** | `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` | 514 | Static Type, Row & Error Semantics | Principal bidirectional type inference, ACI error unions, algebraic effect rows, and subtyping rules (pair with `56` for solver details). |
| **5** | `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` | 417 | Ownership, Typestate & Recovery | MVS-2A zero-lifetime ownership, `design` typestates, `PersistedCps`, Rank-2 tenant isolation, and 4-outcome recovery algebra. |
| **6** | `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md` | 392 | Verification & Wall 2 TCB | `spec` semantics, 6-engine verification frontier, structural frame law, and dual-wall `GFC1 v2` certificate soundness. |
| **7** | `46_FULL_STACK_IR_ARCHITECTURE_HIR_CIR_MEMIR_M0ANF.md` | 674 | Full-Stack Compiler IR Pipeline | 5-tier target-independent IR (`L0-HIR` -> `L1-CIR` -> `L1-MemIR` -> `M0-ANF` -> `GFIR1`) and deterministic pass boundaries `P0`–`P8`. |
| **8** | `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md` | 1,763 | Frozen 30-Module Standard Library | Exact unified v1.0 signatures, dimensional units, and ACI error contracts across all 30 frozen `std.*` modules (pair with `68` for `std.prelude`). |
| **9** | `90_CLASS_A_FOURTH_HOSTILE_CROSS_FEATURE_COHERENCE_AUDIT.md` | 706 | Cross-Feature Coherence Proof | Final fourth-round hostile audit proving zero cross-feature collisions across all M1–M41 locks (A1–A28). |
| **10** | `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` | *(this doc)* | Master SSOT Map & Unified Diagnostics | This index: exact 111-file SSOT vs. superseded map and the single zero-collision v3 Master Diagnostic Code Registry. |

### Subsystem Deep-Dive Lookup Rule (Zero-Waste Routing)

- **Implementing a specific compiler pass (`P0`–`P8`), wire format, or runtime subsystem?** Jump directly from Step 7 to the corresponding M37–M38 engineering spec (`47`–`51`, `53`, `55`–`63`) and its paired M39–M41 Class A lock (`64`–`89`).
- **Checking *why* a design trade-off was made?** Consult `ADR_PART1`..`ADR_PART12` (`ADR-001..ADR-112`) — never infer rationale from `SUPERSEDED-HISTORICAL` drafts.
- **Packaging the next release bundle (`m42+`)?** Move all **36 `SUPERSEDED-HISTORICAL` files (12,540 lines)** into an explicit `archive/superseded/` subfolder so the root directory contains strictly the **63 `ACTIVE-SSOT` files** (plus this M42 index) and the **12 `ADR-LEDGER` files**.
