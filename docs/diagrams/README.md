# Gift Architecture Diagrams (G01–G30)

This directory contains the curated, source-controlled visual architecture system for Gift. All 30 diagrams are authored as plain-text, pure-English Mermaid (v10/v11) sources under [`mmd/`](mmd/) and validated by [`scripts/render_and_verify_diagrams.py`](../../scripts/render_and_verify_diagrams.py).

## Full 30-Diagram Master Index (L0–L4)

### L0 · Entry, Mental Model & Global Domain Closure (G01–G04, G29)

| ID | Title | Source | Diagram Type | Target Documents |
| :---: | :--- | :--- | :--- | :--- |
| **G01** | Gift Hero Architecture (Single-Spine, Dual-Wall & 96-Module Lean 4) | [`G01_hero_architecture.mmd`](mmd/G01_hero_architecture.mmd) | `flowchart TB` | `README.md` |
| **G02** | Selective Control Tripartition (Partition A / B1–B3 / C) | [`G02_selective_control_tripartition.mmd`](mmd/G02_selective_control_tripartition.mmd) | `flowchart LR` | `README.md`, `docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md` |
| **G03** | Cognitive Tax vs. Formal Guarantee Quadrant (C / Rust / Go / Python / Gift) | [`G03_cognitive_tax_quadrant.mmd`](mmd/G03_cognitive_tax_quadrant.mmd) | `quadrantChart` | `docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`, `docs/guides/POLYGLOT_MIGRATION.md` |
| **G04** | Five-Minute Developer Workflow (`check -> run -> inspect -> build -> verify -> eject`) | [`G04_quickstart_workflow.mmd`](mmd/G04_quickstart_workflow.mmd) | `flowchart LR` | `docs/tutorials/QUICKSTART.md`, `docs/reference/CLI_REFERENCE.md` |
| **G29** | World 10-Industry Zero-Keyword Domain Closure (`D01`–`D10`, `+0` Keywords / `+0` Wall 2 SLOC) | [`G29_world_ten_industry_domains.mmd`](mmd/G29_world_ten_industry_domains.mmd) | `flowchart TB` | `docs/domains/README.md`, `docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`, `docs/architecture/README.md` |

### L1 · Language Surface & Core Algebra (G05–G09)

| ID | Title | Source | Diagram Type | Target Documents |
| :---: | :--- | :--- | :--- | :--- |
| **G05** | 4+1 Orthogonal Core Algebra (`λ_GUA`) & Three Canonical Bridge Laws | [`G05_lambda_gua_algebra.mmd`](mmd/G05_lambda_gua_algebra.mmd) | `flowchart TB` | `spec/00_CONSTITUTION_AND_BOUNDARIES.md`, `docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md` |
| **G06** | Three-Zone Antichain (`Z_A <: Z_B <: Z_C`) & Frozen ABI Seams S1–S5 | [`G06_three_zone_antichain_seams.mmd`](mmd/G06_three_zone_antichain_seams.mmd) | `flowchart TB` | `spec/00_CONSTITUTION_AND_BOUNDARIES.md`, `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` |
| **G07** | Ejectable Rust 2024 Three-Zone Workspace Isolation Boundary | [`G07_rust2024_ejectable_workspace.mmd`](mmd/G07_rust2024_ejectable_workspace.mmd) | `flowchart TB` | `docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`, `docs/adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md` |
| **G08** | Frozen 21-Word LL(1) Lexer, Deterministic ASI & Lossless CST Pipeline | [`G08_frozen_21word_lexer_cst.mmd`](mmd/G08_frozen_21word_lexer_cst.mmd) | `flowchart LR` | `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`, `docs/guides/AUTHORING_IDIOMATIC_GIFT.md` |
| **G09** | 5-Axis Negative Capability Lattice (`B^5`) & `Outcome4` Recovery Semilattice | [`G09_cap_lattice_outcome4.mmd`](mmd/G09_cap_lattice_outcome4.mmd) | `flowchart LR` | `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`, `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` |

### L2 · Compiler Spine, Memory, Wall 2 TCB & MECE Constitution (G10–G14, G30)

| ID | Title | Source | Diagram Type | Target Documents |
| :---: | :--- | :--- | :--- | :--- |
| **G10** | Single-Spine `UpqModule` Compilation Pipeline & Three-Lane Codegen | [`G10_single_spine_pipeline.mmd`](mmd/G10_single_spine_pipeline.mmd) | `flowchart TB` | `ARCHITECTURE.md`, `docs/architecture/README.md` |
| **G11** | Wall 1 vs. Wall 2 Four-Gate 12-Microkernel Zero-Trust Dataflow (`GFC3-v1`) | [`G11_wall1_wall2_gfc3_dataflow.mmd`](mmd/G11_wall1_wall2_gfc3_dataflow.mmd) | `flowchart LR` | `TRUST_BOUNDARY.md`, `spec/06_VERIFICATION_AND_WALL2_TCB.md` |
| **G12** | MVS-2A Three-State Monotonic Perceus `rc_word` State Machine | [`G12_mvs2a_perceus_state_machine.mmd`](mmd/G12_mvs2a_perceus_state_machine.mmd) | `stateDiagram-v2` | `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` |
| **G13** | Five-Kernel Algebraic Compression Map (K1–K5) | [`G13_five_kernel_algebra_map.mmd`](mmd/G13_five_kernel_algebra_map.mmd) | `flowchart LR` | `docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`, `docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md` |
| **G14** | IR Lowering, `ReprSynth` Narrowing & `GFTSPAN1` Bidirectional Traceability | [`G14_ir_gftspan1_traceability.mmd`](mmd/G14_ir_gftspan1_traceability.mmd) | `flowchart TB` | `spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`, `docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md` |
| **G30** | Dual-Axis MECE Concept Boundary Constitution (10 Pillars: Containing × Intrinsic Closure) | [`G30_mece_boundary_constitution.mmd`](mmd/G30_mece_boundary_constitution.mmd) | `flowchart TB` | `docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`, `ARCHITECTURE.md`, `GOVERNANCE.md` |

### L3 · Formal Proofs, Verification & Security (G15–G21)

| ID | Title | Source | Diagram Type | Target Documents |
| :---: | :--- | :--- | :--- | :--- |
| **G15** | Honest Proof-Tier Refinement Ladder (`T0 -> T1 -> T2 -> T2.5 -> T3`) | [`G15_proof_tier_ladder.mmd`](mmd/G15_proof_tier_ladder.mmd) | `flowchart TB` | `TRUST_BOUNDARY.md`, `proofs/README.md`, `docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md` |
| **G16** | 96-Module Lean 4 Dependency DAG & Kernel Axiom Audit | [`G16_lean4_dependency_dag.mmd`](mmd/G16_lean4_dependency_dag.mmd) | `flowchart TB` | `proofs/README.md`, `proofs/THEOREM_INDEX.md` |
| **G17** | Monotonic Evidence Lattice Ratchet & Zero Proof Laundering | [`G17_evidence_lattice_ratchet.mmd`](mmd/G17_evidence_lattice_ratchet.mmd) | `flowchart TB` | `spec/06_VERIFICATION_AND_WALL2_TCB.md`, `docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md` |
| **G18** | 4-Hop x 4-Axiom 16-Cell Proof Closure Matrix | [`G18_sixteen_cell_proof_closure.mmd`](mmd/G18_sixteen_cell_proof_closure.mmd) | `flowchart LR` | `docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md` |
| **G19** | Six Trust Cycles (`AC-1`–`AC-6`) & Depth-2 Acyclic TCB Topology | [`G19_trust_cycle_breakers.mmd`](mmd/G19_trust_cycle_breakers.mmd) | `flowchart TB` | `spec/06_VERIFICATION_AND_WALL2_TCB.md`, `TRUST_BOUNDARY.md` |
| **G20** | Security Threat Model & Defense-in-Depth Architecture | [`G20_security_threat_defense_depth.mmd`](mmd/G20_security_threat_defense_depth.mmd) | `flowchart TB` | `SECURITY.md`, `docs/reference/SECURITY_AND_THREAT_MODEL.md`, `docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md` |
| **G21** | CALM 3-Tier RTT, Zero-Downtime `EpochLens` & 6-Way DDC Bootstrap | [`G21_calm_epoch_and_ddc_bootstrap.mmd`](mmd/G21_calm_epoch_and_ddc_bootstrap.mmd) | `flowchart TB` | `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`, `docs/architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md` |

### L4 · AI Synergy, Benchmarks, Hygiene & Documentation IA (G22–G28)

| ID | Title | Source | Diagram Type | Target Documents |
| :---: | :--- | :--- | :--- | :--- |
| **G22** | Dual-Track Visibility Regulator & Cross-Layer Causal 4-Tuple Flow | [`G22_dual_track_causal_quadruple.mmd`](mmd/G22_dual_track_causal_quadruple.mmd) | `flowchart TB` | `spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md`, `docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`, `spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md` |
| **G23** | `decide("reason")` Typed Proof-Hole Lifecycle & Resolution Flow | [`G23_decide_hole_workflow.mmd`](mmd/G23_decide_hole_workflow.mmd) | `flowchart LR` | `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`, `spec/06_VERIFICATION_AND_WALL2_TCB.md` |
| **G24** | C vs. Rust vs. Gift Four-Dimensional Falsifiable Benchmark Profile | [`G24_four_dim_benchmarks.mmd`](mmd/G24_four_dim_benchmarks.mmd) | `flowchart TB` | `BENCHMARKS.md`, `spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md` |
| **G25** | Salsa Incremental Pipeline & `GFI2-GUA` 0/1-Hop Early Cutoff | [`G25_incremental_salsa_gfi2.mmd`](mmd/G25_incremental_salsa_gfi2.mmd) | `sequenceDiagram` | `spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md` |
| **G26** | Test / Production Code Separation Topology & Post-`rustfmt` SLOC Gate | [`G26_test_code_separation_topology.mmd`](mmd/G26_test_code_separation_topology.mmd) | `flowchart TB` | `ARCHITECTURE.md`, `CONTRIBUTING.md`, `docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md` |
| **G27** | Day-2 SRE Observability, `GFTREC01` Replay & Strangler Fig Migration | [`G27_sre_observability_and_strangler.mmd`](mmd/G27_sre_observability_and_strangler.mmd) | `flowchart LR` | `docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md`, `docs/guides/POLYGLOT_MIGRATION.md` |
| **G28** | Diátaxis Documentation Architecture & SSOT Navigation Map | [`G28_diataxis_docs_map.mmd`](mmd/G28_diataxis_docs_map.mmd) | `flowchart TB` | `README.md`, `docs/README.md` |

## Color & Typography Design Tokens

All 30 diagrams follow a color-blind-safe semantic palette meeting WCAG AA (`>= 4.5:1` text-to-fill contrast) across both Light and Dark themes.

| Semantic Role | `classDef` Name | Light Theme (Fill / Stroke / Text) | Dark Theme (Fill / Stroke / Text) | Intended Usage |
| :--- | :--- | :--- | :--- | :--- |
| **Zone A / Pure Kernel / Wall 2 TCB** | `zoneA` | `#E8F5E9` / `#2E7D32` / `#1B5E20` | `#122B1A` / `#66BB6A` / `#C8E6C9` | `gift-tcb-core`, 12 microkernels, `core_domain`, closed `T0`–`T2.5` tiers |
| **Zone B / Orchestration / Mid-End IR** | `zoneB` | `#E3F2FD` / `#1565C0` / `#0D47A1` | `#0F233A` / `#42A5F5` / `#BBDEFB` | `UpqModule`, `gift-ir`, `app_workflow`, `Dst` verification, X-Ray track |
| **Zone C / Untrusted Host / Boundary** | `zoneC` | `#FFF3E0` / `#E65100` / `#BF360C` | `#331E0B` / `#FFA726` / `#FFE0B2` | `host_runtime`, `port` FFI, `Untrusted<T>`, `Trust` evidence tier |
| **Security Redline / Fail-Closed / Ban** | `danger` | `#FFEBEE` / `#C62828` / `#B71C1C` | `#351215` / `#EF5350` / `#FFCDD2` | Proof-laundering blocks, forbidden reverse edges, anti-cycle barriers |
| **Open Gap / Planned `T3` / Dashed State** | `openGap` | `#F3E5F5` / `#6A1B9A` (dashed) / `#4A148C` | `#261333` / `#BA68C8` (dashed) / `#E1BEE7` | `T3` Charon/Aeneas extraction gap, `decide("reason")` holes, ABI seams |

### Typography & Layout Budgets

- **Font stack**: `Inter, ui-sans-serif, system-ui, -apple-system, Segoe UI, sans-serif` at `14px` base node text; monospace tokens (`JetBrains Mono, ui-monospace, monospace`) for wire formats and CLI commands.
- **Stroke widths**: `2px` for primary trust boundaries and TCB nodes; `1.5px` for secondary pipeline stages; `stroke-dasharray: 5 5` strictly reserved for open gaps and dashed feedback edges.
- **Node ceiling**: Hard maximum of **28 core nodes** per diagram. Complex subsystems decompose across C4 layers rather than dumping raw symbol tables.
- **Rendered SVG bounds**: Aspect ratio between `1:2.2` and `2.6:1`, canvas width `<= 3,200 px`, and file size `<= 120 KB`.
- **SSOT anchor**: Every `.mmd` file begins with a `%% Source: ...` comment pointing to its authoritative specification or manifest files.

## Light & Dark Mode Adaptation

### Embedding in GitHub Markdown

Use GitHub's native `<picture>` media-query syntax so readers automatically receive the matching Light or Dark SVG with zero flicker, while linking back to the editable `.mmd` source:

```html
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/diagrams/rendered/G15_proof_tier_ladder.dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/diagrams/rendered/G15_proof_tier_ladder.light.svg">
    <img alt="Gift Honest Proof-Tier Refinement Ladder (T0 to T3)" src="docs/diagrams/rendered/G15_proof_tier_ladder.light.svg" width="920">
  </picture>
</p>
```

### CI Static Verification & Dual-Theme Rendering

Run static syntax validation, zero-jargon linting, and documentation mount verification (no browser or Node.js required):

```bash
python3 scripts/render_and_verify_diagrams.py --check
```

Batch-render Light and Dark SVGs via `@mermaid-js/mermaid-cli` (`mmdc`) and enforce canvas width (`<= 3,200 px`) and file size (`<= 120 KB`) limits:

```bash
python3 scripts/render_and_verify_diagrams.py --render --check --require-rendered
```

During `--render`, the script automatically generates `gift-light.json` and `gift-dark.json` theme configurations from the Design Tokens table above and remaps inline `classDef` light hex colors to their dark-mode counterparts before invoking `mmdc` with transparent backgrounds.
