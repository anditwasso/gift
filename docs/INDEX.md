# Gift Documentation Index

**Master Navigation Hub for Gift `v0.2.0` (Star-11 27-Crate Workspace · Clean Spec v1.0 · 93 Lean 4.36.0 Proof Modules)**

> **Single Source of Truth (SSOT) Precedence:**
> 1. **Normative `v0.2.0` Specification**: [`spec/`](../spec/) (`00`–`09` + Appendices A–C + machine manifests verified by [`spec/machine/check_clean_spec.py`](../spec/machine/check_clean_spec.py) and locked by [`spec/SSOT_LOCK.json`](../spec/SSOT_LOCK.json)).
> 2. **Executable Ground Truth**: [`Cargo.toml`](../Cargo.toml) (`27` zero-dependency Rust 2024 crates), [`justfile`](../justfile) (mechanical CI gates), and [`proofs/lean4/`](../proofs/lean4/) (`93` Lean 4.36.0 modules, `1,736` theorems, `0 sorry`).
> 3. **Historical Design & Architecture Lineage**: [`docs/architecture/`](./architecture/) and [`docs/adr/`](./adr/) preserve the full design rationale, formal optimality proofs, and architectural evolution. Where any historical `v0.1` note differs from `v0.2.0`, [`spec/`](../spec/) and the executable workspace take precedence.

---

## 1. Clean Spec v1.0 — Normative Specification (`spec/`)

### Core Specification Chapters (10)

| # | Document | Scope |
| :-: | :--- | :--- |
| `00` | [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../spec/00_CONSTITUTION_AND_BOUNDARIES.md) | Constitutional invariants, Wall 1 / Wall 2 trust boundaries, and decidability limits |
| `01` | [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | 21-word strict LL(1) grammar (`202` expanded BNF rules, `0` conflicts) and `WillBreak` canonical formatter |
| `02` | [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) | Type system, algebraic effect rows, capability gates, and operational semantics |
| `03` | [`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`](../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) | MVS-2A ownership, linear resources, structured concurrency, and deterministic isolation |
| `04` | [`spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`](../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) | `128-bit` `UpqNode` GPQ-SSA IR (`101` opcodes), dominators, SCCP/GVN/LICM, and E-Graph optimization |
| `05` | [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) | 0-`rustc` Direct-IR native/Wasm backends (ELF64, PE64, AArch64 ELF64/Mach-O64, Wasm32, RV64, SPIR-V) and `GFABI1` |
| `06` | [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../spec/06_VERIFICATION_AND_WALL2_TCB.md) | `SolverPortfolio`, `GFC3-v1` proof certificates, `gift-tcb-core` (`<= 2,000 SLOC`), and 12 `#![no_std]` microkernels |
| `07` | [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) | `17` byte-exact wire structs (`GFC3-v1`, `GFTSPAN1`, `GFTREC01`, `Outcome4`, `PrefixVarint-4`) |
| `08` | [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) | `giftc` / `gift-verifier` / `gift-ops` CLI separation, LSP/MCP, MVS package manager, and deterministic testing |
| `09` | [`spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) | Star-11 27-crate acyclic workspace topology, mechanical gates, and execution roadmap |

### Appendices & Machine-Checked Manifests (`spec/appendices/`, `spec/machine/`)

| Artifact | Purpose |
| :--- | :--- |
| [`spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md`](../spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md) | 64-vector Red-Team adversarial matrix and benchmark targets |
| [`spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md`](../spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) | 24 extension algorithms and `decide` hole lifecycle |
| [`spec/appendices/C_REPO_REALITY_DELTA_94D27B90.md`](../spec/appendices/C_REPO_REALITY_DELTA_94D27B90.md) | Repository reality delta anchor |
| [`spec/SSOT_LOCK.json`](../spec/SSOT_LOCK.json) · [`spec/machine/check_clean_spec.py`](../spec/machine/check_clean_spec.py) | Cryptographic SSOT lock and automated spec consistency verifier |
| [`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf) · [`spec/machine/upq_spine_v1.json`](../spec/machine/upq_spine_v1.json) | Machine-readable 21-word EBNF grammar and 101-opcode `UpqNode` spine manifest |
| [`spec/machine/diagnostics_v1.json`](../spec/machine/diagnostics_v1.json) · [`spec/machine/wire_protocols_v1.json`](../spec/machine/wire_protocols_v1.json) | 98-code diagnostic registry and 17-struct wire protocol schemas |
| [`spec/machine/proof_registry_v1.json`](../spec/machine/proof_registry_v1.json) · [`spec/machine/redteam_64_manifest.json`](../spec/machine/redteam_64_manifest.json) | Lean 4 proof registry and 64-vector Red-Team manifest |

---

## 2. Architectural Research Papers (`docs/architecture/` — 17 Documents)

All 17 preserved engineering architecture and compiler-theory documents under [`docs/architecture/`](./architecture/):

| # | Document | Focus |
| :-: | :--- | :--- |
| 1 | [`docs/architecture/README.md`](./architecture/README.md) | Architecture layer index and ISO/IEC/IEEE 42010:2022 viewpoint taxonomy |
| 2 | [`docs/architecture/ARCHITECTURE_STANDARD.md`](./architecture/ARCHITECTURE_STANDARD.md) | Global system engineering blueprint, Zone A/B/C boundaries, and 24-diagram projection matrix |
| 3 | [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](./architecture/SINGLE_SPINE_COMPILER_SPEC.md) | Unbypassable single-spine compiler pipeline, zero-fallback invariants, and differential oracles |
| 4 | [`docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) | 50-dimension completeness matrix (Gate 7 base 10 + Gate 8 lifecycle #11–#50) |
| 5 | [`docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md) | 9-pass Rust-0 masterpiece codegen pipeline, Clippy pedantic contracts, and Wall 2 closure |
| 6 | [`docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) | Three-tier decidability spectrum (Halting, Rice, QF_NIA) and SSA/CFG/E-Graph optimization theory |
| 7 | [`docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](./architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md) | Zero-`'a` surface lifetime elision, runtime-speed Pareto cost model, and 3-Zone ejectable Rust 2024 |
| 8 | [`docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) | Asymptotic compiler complexity contracts, Rust-0 zero-overhead metrics, and Zone C isolation |
| 9 | [`docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) | Anti-NIH ecosystem strategy, core self-built boundaries, and upstream formal-proof reuse policy |
| 10 | [`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](./architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) | Single composition root (`gift.toml`), compile-time coherence gates, and zero-drift diagram projection |
| 11 | [`docs/architecture/PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION.md`](./architecture/PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION.md) | 10 LOC to 100M LOC scaling, boilerplate-free automation, and compile-time privacy/energy guardrails |
| 12 | [`docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md`](./architecture/V01_VERTICAL_SPINE_CHECKLIST.md) | Historical `v0.1` vertical spine (`EB-3`) falsifiable acceptance ledger |
| 13 | [`docs/architecture/WAVE37_39_CLOSEOUT_DECISIONS.md`](./architecture/WAVE37_39_CLOSEOUT_DECISIONS.md) | Wave 37–39 closeout architecture decisions and component ownership invariants |
| 14 | [`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](./architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) | Selective Control Axiom, pure human intent vs. compiler representation plumbing (`ReprSynth`, `VerifiedRange`), and Observability Symmetry (`giftc inspect`) |
| 15 | [`docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](./architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md) | Multi-target 0-`rustc` codegen quality standard across x86-64/AArch64/RV64, Wasm32, SPIR-V, and Handcrafted Rust-0 with 12-pass optimization & Wall 2 TCB closure |
| 16 | [`docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](./architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) | Complete 95-algorithm master ledger across all 27 Star-11 crates |
| 17 | [`docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](./architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) | Grand Unification & Radical Subtraction Manifesto: collapsing 95 algorithms into 5 irreducible algebraic kernels, 4-tier `sota-wheels` pruning, Wave 14 subtraction ledger, and `< 25k LOC` consolidation roadmap |

---

## 3. Architecture Decision Records (`docs/adr/` — 21 ADRs)

Index and lineage: [`docs/adr/README.md`](./adr/README.md) · [`docs/adr/ADR_LINEAGE_MASTER.md`](./adr/ADR_LINEAGE_MASTER.md) · Template: [`docs/adr/ADR-000_TEMPLATE.md`](./adr/ADR-000_TEMPLATE.md)

### Accepted ADRs (17)

| ID | Document | Decision Topic |
| :--- | :--- | :--- |
| `ADR-056` | [`ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md`](./adr/ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md) | FE-01: Parenthesized constructor vs. brace-block orthogonality |
| `ADR-057` | [`ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md`](./adr/ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md) | FE-02: Deterministic three-law line continuation |
| `ADR-058` | [`ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md`](./adr/ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md) | FE-03: Lexical zero-shadowing and entity locality |
| `ADR-059` | [`ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md`](./adr/ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md) | FE-04: Cross-boundary contract firewall |
| `ADR-060` | [`ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md`](./adr/ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md) | FE-05: $N$-ary conservation, bitwidth bounds, and QF_NIA honesty |
| `ADR-062` | [`ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md`](./adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md) | Knowledge graph and BLAKE3 SSOT projection |
| `ADR-063` | [`ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md`](./adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md) | Frontend surface syntax convergence and 16-cell proof closure |
| `ADR-064` | [`ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md`](./adr/ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) | Shannon intent slot model and 20 proof goals |
| `ADR-065` | [`ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md`](./adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) | v2.7 all-45 convergence and Zone C boundary |
| `ADR-066` | [`ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md`](./adr/ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md) | Cross-document truth alignment and conflict resolution |
| `ADR-067` | [`ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md`](./adr/ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) | Syntax Pareto knee analysis and rejected alternatives |
| `ADR-069` | [`ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md`](./adr/ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md) | Cross-spec unification and legacy disposition |
| `ADR-070` | [`ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md`](./adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) | Final legacy retirement and implementation greenlight |
| `ADR-072` | [`ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md`](./adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) | Surgical self-hosting keyword budget and universal global Pareto framework |
| `ADR-073` | [`ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md`](./adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) | Lexicographic constrained Pareto theory and edge-boundary locks (`EB-1`/`EB-2`/`EB-3`) |
| `ADR-074` | [`ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md`](./adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) | Global syntax refinement and human/AI/LSP Pareto simplification |
| `ADR-075` | [`ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md`](./adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) | 3-Zone ejectable Rust-0 single emission spine and `SEME-Result` semantic outlining |

### Superseded ADRs (3 — Preserved in `docs/adr/superseded/`)

| ID | Document | Superseded By |
| :--- | :--- | :--- |
| `ADR-061` | [`superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md`](./adr/superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md) | `ADR-068` / `ADR-072` / `ADR-074` (`--legacy-ir` retired) |
| `ADR-068` | [`superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md`](./adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) | `ADR-072` / `ADR-074` |
| `ADR-071` | [`superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`](./adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) | `ADR-072` / `ADR-074` (Class B expansion retired; Class A LL(1) fixes absorbed) |

---

## 4. Formal Verification Suite (`proofs/lean4/`)

Pinned to `leanprover/lean4:v4.36.0` with `0` external `lake` dependencies, `autoImplicit = false`, `warningAsError = true`, and strict axiom whitelist `[propext, Classical.choice, Quot.sound]` (`93` modules · `1,736` public theorems · `0 sorry`).

| Entry Point | Description |
| :--- | :--- |
| [`proofs/README.md`](../proofs/README.md) | Top-10 crown theorems, 7-domain acyclic DAG (`Core <- {Frontend, Semantics, Distributed, Security, Wall2} <- Integration`), and TCB methodology |
| [`proofs/THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md) | Complete module-by-module theorem index and domain counts |
| [`proofs/lean4/Gift.lean`](../proofs/lean4/Gift.lean) | Umbrella Lean 4 root importing all 7 verification domains |
| [`proofs/lean4/Audit/AxiomCheck.lean`](../proofs/lean4/Audit/AxiomCheck.lean) | Transitive axiom whitelist auditor (`lake exe axiom-check`) |
| [`proofs/lean4/lakefile.toml`](../proofs/lean4/lakefile.toml) · [`proofs/lean4/lean-toolchain`](../proofs/lean4/lean-toolchain) | Offline build manifest and pinned Lean `4.36.0` toolchain |

---

## 5. Root Engineering, Security & Governance Guides

| Category | Documents |
| :--- | :--- |
| **Overview & Status** | [`README.md`](../README.md) · [`ARCHITECTURE.md`](../ARCHITECTURE.md) · [`BENCHMARKS.md`](../BENCHMARKS.md) · [`PROJECT_STATUS.md`](../PROJECT_STATUS.md) · [`OPEN_GAPS.md`](../OPEN_GAPS.md) · [`ROADMAP.md`](../ROADMAP.md) · [`CHANGELOG.md`](../CHANGELOG.md) |
| **Trust & Security** | [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md) · [`SECURITY.md`](../SECURITY.md) · [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json) · [`deny.toml`](../deny.toml) |
| **Governance & Legal** | [`GOVERNANCE.md`](../GOVERNANCE.md) · [`CONTRIBUTING.md`](../CONTRIBUTING.md) · [`MAINTAINERS.md`](../MAINTAINERS.md) · [`STABILITY.md`](../STABILITY.md) · [`TRADEMARK.md`](../TRADEMARK.md) · [`LICENSE`](../LICENSE) · [`REUSE.toml`](../REUSE.toml) · [`CITATION.cff`](../CITATION.cff) |
| **Developer & AI Guides** | [`docs/guides/README.md`](./guides/README.md) · [`docs/guides/QUICKSTART_HUMAN_5MIN.md`](./guides/QUICKSTART_HUMAN_5MIN.md) · [`docs/guides/EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](./guides/EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md) · [`docs/guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md) · [`docs/reference/CLI_REFERENCE.md`](./reference/CLI_REFERENCE.md) · [`llms.txt`](../llms.txt) · [`AGENTS.md`](../AGENTS.md) |
| **Subsystem Entry Points** | [`std/README.md`](../std/README.md) (`58` modules) · [`compiler/README.md`](../compiler/README.md) (`9` bootstrap files) · [`examples/README.md`](../examples/README.md) · [`playground/README.md`](../playground/README.md) · [`rfcs/README.md`](../rfcs/README.md) |
| **Historical `v0.1` Reference** | [`docs/README.md`](./README.md) · [`docs/MASTER_STATUS_TABLE.md`](./MASTER_STATUS_TABLE.md) · [`docs/DOMAIN_OWNERSHIP.toml`](./DOMAIN_OWNERSHIP.toml) · [`docs/spec/README.md`](./spec/README.md) · [`docs/governance/`](./governance/) · [`docs/archive/00_ARCHIVE_INDEX.md`](./archive/00_ARCHIVE_INDEX.md) |
