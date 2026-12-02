> **Language**: **English** | [简体中文](i18n/zh-CN/docs/README.md)

# Gift Documentation & Engineering Navigation Hub

Navigate Gift documentation by your role, by task type using the [Diátaxis](https://diataxis.fr/) four-quadrant model, or directly through the normative specifications, ten-domain architecture atlas, 28-diagram visual system, and active RFCs.

Documentation ownership and verification gates are defined in [`DOCS_ARCHITECTURE.md`](governance/DOCS_ARCHITECTURE.md) and [`ARCHITECTURE.toml`](ARCHITECTURE.toml). Live implementation status and open engineering items are tracked in [`PROJECT_STATUS.md`](../PROJECT_STATUS.md), [`OPEN_GAPS.md`](../OPEN_GAPS.md), and [`ROADMAP.md`](../ROADMAP.md).

## 1. Role-Based Reading Paths

Choose the progression that matches your goal to move from orientation to deep technical reference without unnecessary detours.

| Role | Progressive Reading Path |
| :--- | :--- |
| **Newcomer / App Developer** | [When Not to Use Gift](concepts/WHEN_NOT_TO_USE_GIFT.md) -> [Browser Wasm Playground](../playground/index.html) -> [5-Minute Quickstart](tutorials/01_five_minute_quickstart.md) -> [Your First Verified State Machine](tutorials/02_your_first_verified_state_machine.md) -> [Authoring Idiomatic Gift](guides/AUTHORING_IDIOMATIC_GIFT.md) -> [Standard Library Catalog](reference/STDLIB_CATALOG.md) -> [Showcase Examples](../examples/README.md) |
| **Systems / Security Engineer** | [`ARCHITECTURE.md`](../ARCHITECTURE.md) -> [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md) -> [Embed Gift in Rust Cargo](how-to/embed_gift_in_rust_cargo.md) -> [Rust 2024 Zone Partition](reference/RUST_2024_ZONE_PARTITION.md) -> [Security & Threat Model](reference/SECURITY_AND_THREAT_MODEL.md) -> [Threat Model & Trust Boundary](reference/THREAT_MODEL_AND_TRUST_BOUNDARY.md) -> [Security Ops & Supply Chain](guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) -> [Domain Architecture Atlas](domains/README.md) |
| **Compiler / Formal Verification Researcher** | [Clean Spec v1.0](../spec/README.md) -> [Formal Type & Effect System](../spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md) -> [Verification & Proof Matrix](concepts/VERIFICATION_AND_PROOF_MATRIX.md) -> [Compiler Architecture Hub](architecture/README.md) -> [RFC-002 (GFC3 & Wall 2)](rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) -> [RFC-005 (MECE Constitution)](rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) -> [Lean 4 Theorem Index](../proofs/THEOREM_INDEX.md) |
| **AI Agent / LLM Tooling** | [`llms.txt`](../llms.txt) -> [`llms-spec.txt`](../llms-spec.txt) -> [`AGENTS.md`](../AGENTS.md) -> [Dual-Regulator Causal Quadruple](../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md) -> [`causal_quadruple.schema.json`](../spec/causal_quadruple.schema.json) -> [CLI Reference](reference/CLI_REFERENCE.md) -> [Error Code Encyclopedia](reference/ERROR_CODE_ENCYCLOPEDIA.md) |

## 2. Diátaxis Four-Quadrant Map

See the top-level overview in [`README.md`](../README.md#documentation--architecture-navigation) or jump straight into each quadrant below:

- **Tutorials** *(learning-oriented — build, check, verify, and run your first end-to-end programs)*: [5-Minute Quickstart](tutorials/01_five_minute_quickstart.md) · [Your First Verified State Machine](tutorials/02_your_first_verified_state_machine.md) · [Extended Quickstart](tutorials/QUICKSTART.md) · [Browser Wasm Playground](../playground/index.html) · [Showcase Examples](../examples/README.md)
- **How-To Guides** *(task-oriented — accomplish a concrete engineering, build, or operational task)*: [Embed Gift in Rust Cargo](how-to/embed_gift_in_rust_cargo.md) · [Authoring Idiomatic Gift](guides/AUTHORING_IDIOMATIC_GIFT.md) · [Codegen & Targets](guides/CODEGEN_AND_TARGETS.md) · [Testing & Diagnostics](guides/TESTING_AND_DIAGNOSTICS.md) · [Polyglot Migration](guides/POLYGLOT_MIGRATION.md) · [Security Ops & Supply Chain](guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md)
- **Explanation** *(understanding-oriented — understand language design rationale, compiler architecture, and proof boundaries)*: [When Not to Use Gift](concepts/WHEN_NOT_TO_USE_GIFT.md) · [Language Philosophy & Selective Control](concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [Verification & Proof Matrix](concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [Compiler Architecture Hub](architecture/README.md) · [Multi-Target Codegen Standard](architecture/MULTI_TARGET_CODEGEN_STANDARD.md) · [Intent vs. Representation](architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [Unified Minimal Compiler Algebra](architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [Bootstrap & Trust Boundary Strategy](architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md) · [WASM Playground G1 Spec](architecture/WASM_PLAYGROUND_G1_SPEC.md) · [MECE Hard-Proof Master Blueprint](architecture/MECE_HARD_PROOF_MASTER_BLUEPRINT.md) · [ADR-078: Permanent Rust Compiler & Non-Self-Hosting](adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) · [Architecture Decision Records](adr/README.md)
- **Reference** *(lookup-oriented — look up exact language rules, CLI flags, stdlib APIs, error codes, and snapshots)*: [Clean Spec v1.0](../spec/README.md) · [CLI Reference](reference/CLI_REFERENCE.md) · [Toolchain Reference](reference/TOOLCHAIN.md) · [Standard Library Catalog](reference/STDLIB_CATALOG.md) · [Error Code Encyclopedia](reference/ERROR_CODE_ENCYCLOPEDIA.md) · [Glossary & Terminology](reference/GLOSSARY_AND_TERMINOLOGY_CONSTITUTION.md) · [Rust 2024 Zone Partition](reference/RUST_2024_ZONE_PARTITION.md) · [Security & Threat Model](reference/SECURITY_AND_THREAT_MODEL.md) · [Threat Model & Trust Boundary](reference/THREAT_MODEL_AND_TRUST_BOUNDARY.md) · [4-Dim Benchmark Protocol](benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md) · [v0.3.0 Release Notes](releases/v0.3.0.md) · [Live System Snapshot](generated/SYSTEM_SNAPSHOT.md) · [Verification Scripts](../scripts/README.md)

## 3. Normative & Architectural Atlas

### 3.1 Normative Specifications (`spec/`) & Formal Proofs (`proofs/`)

| Specification Area | Authoritative Documents & Machine Registries |
| :--- | :--- |
| **Clean Spec v1.0 Index & Core Chapters** | [Spec Index](../spec/README.md) · [00 Constitution & Boundaries](../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [01 Lexer, 21-Word Grammar & Fmt](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [02 Type System & Effects](../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [03 MVS-2A & Concurrency](../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) · [04 GPQ-SSA IR & Algorithms](../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) · [05 Direct Backends & ABI](../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [06 Verification & Wall 2 TCB](../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [07 Wire Protocols & Seams](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [08 Toolchain, LSP & Pkg](../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) |
| **Formal Semantics & Causal Model** | [01 Formal Type & Effect System](../spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md) · [02 Operational & Cost Semantics](../spec/02_OPERATIONAL_AND_COST_SEMANTICS.md) · [03 Memory, Concurrency & ABI Model](../spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md) · [04 Dual-Regulator Causal Quadruple](../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md) |
| **Appendices & Machine SSOT** | [Appendix A: Red-Team 64 & Benchmarks](../spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md) · [Appendix B: 24 Algorithms & `decide`](../spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) · [`grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf) · [`diagnostics_v1.json`](../spec/machine/diagnostics_v1.json) · [`upq_spine_v1.json`](../spec/machine/upq_spine_v1.json) · [`wire_protocols_v1.json`](../spec/machine/wire_protocols_v1.json) · [`rust2024_zone_abc_matrix.json`](../spec/rust2024_zone_abc_matrix.json) · [`SSOT_LOCK.json`](../spec/SSOT_LOCK.json) |
| **Lean 4 Formal Models** | [Proofs Overview](../proofs/README.md) · [Live Theorem Index](../proofs/THEOREM_INDEX.md) |

### 3.2 Ten-Domain Industry Architecture Atlas (`docs/domains/`)

See the canonical [Domain Architecture Atlas Index](domains/README.md) for cross-domain synthesis across all ten production domains (`D01–D10`):

- [D01 · Finance, Payments & Clearing](domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md)
- [D02 · Cloud Backend, SaaS & Distributed Systems](domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md)
- [D03 · Cryptography, Security & LangSec](domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md)
- [D04 · Embedded, Real-Time & Safety-Critical](domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md)
- [D05 · E-Commerce, Supply Chain & Enterprise](domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md)
- [D06 · Scientific Computing, AI Tensors & Data Eng](domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md)
- [D07 · Games, Simulation, Graphics & DSP](domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md)
- [D08 · Healthcare, MedTech & Life Sciences](domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md)
- [D09 · Telecom, Networking & Storage Engines](domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md)
- [D10 · Local-First UI, Mobile, Media & DevTools](domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md)

### 3.3 28-Diagram Visual Architecture System (`docs/diagrams/`)

All 28 Mermaid architecture diagrams are indexed in the [28-Diagram Master Index](diagrams/README.md) and [L0–L2 Diagram Catalog](diagrams/DIAGRAM_CATALOG_L0_L2.md), validated by [`scripts/render_and_verify_diagrams.py`](../scripts/render_and_verify_diagrams.py) (see also [`ARCHITECTURE.md`](../ARCHITECTURE.md)):

- **Layer L0 · Entry & Mental Model (`G01–G04`)** — System overview, Selective Control, cognitive tax, developer workflow: [G01](diagrams/mmd/G01_hero_architecture.mmd) · [G02](diagrams/mmd/G02_selective_control_tripartition.mmd) · [G03](diagrams/mmd/G03_cognitive_tax_quadrant.mmd) · [G04](diagrams/mmd/G04_quickstart_workflow.mmd)
- **Layer L1 · Language & Core Algebra (`G05–G09`)** — `λ_GUA` algebra, three-zone seams, ejectable Rust 2024, 21-word lexer, capability lattice: [G05](diagrams/mmd/G05_lambda_gua_algebra.mmd) · [G06](diagrams/mmd/G06_three_zone_antichain_seams.mmd) · [G07](diagrams/mmd/G07_rust2024_ejectable_workspace.mmd) · [G08](diagrams/mmd/G08_frozen_21word_lexer_cst.mmd) · [G09](diagrams/mmd/G09_cap_lattice_outcome4.mmd)
- **Layer L2 · Compiler Spine & Wall 2 (`G10–G14`)** — Single-spine pipeline, Wall 1/Wall 2 `GFC3-v1`, MVS-2A Perceus, K1–K5 kernels, `GFTSPAN1`: [G10](diagrams/mmd/G10_single_spine_pipeline.mmd) · [G11](diagrams/mmd/G11_wall1_wall2_gfc3_dataflow.mmd) · [G12](diagrams/mmd/G12_mvs2a_perceus_state_machine.mmd) · [G13](diagrams/mmd/G13_five_kernel_algebra_map.mmd) · [G14](diagrams/mmd/G14_ir_gftspan1_traceability.mmd)
- **Layer L3 · Formal Proofs & Security (`G15–G21`)** — Proof-tier ladder, Lean 4 DAG, evidence ratchet, 16-cell closure, trust breakers, defense depth, CALM/DDC: [G15](diagrams/mmd/G15_proof_tier_ladder.mmd) · [G16](diagrams/mmd/G16_lean4_dependency_dag.mmd) · [G17](diagrams/mmd/G17_evidence_lattice_ratchet.mmd) · [G18](diagrams/mmd/G18_sixteen_cell_proof_closure.mmd) · [G19](diagrams/mmd/G19_trust_cycle_breakers.mmd) · [G20](diagrams/mmd/G20_security_threat_defense_depth.mmd) · [G21](diagrams/mmd/G21_calm_epoch_and_ddc_bootstrap.mmd)
- **Layer L4 · AI Synergy, Benchmarks & IA (`G22–G28`)** — Causal quadruple, `decide` holes, 4-dim benchmarks, Salsa/`GFI2`, test separation, SRE, Diátaxis: [G22](diagrams/mmd/G22_dual_track_causal_quadruple.mmd) · [G23](diagrams/mmd/G23_decide_hole_workflow.mmd) · [G24](diagrams/mmd/G24_four_dim_benchmarks.mmd) · [G25](diagrams/mmd/G25_incremental_salsa_gfi2.mmd) · [G26](diagrams/mmd/G26_test_code_separation_topology.mmd) · [G27](diagrams/mmd/G27_sre_observability_and_strangler.mmd) · [G28](diagrams/mmd/G28_diataxis_docs_map.mmd)

### 3.4 Active RFCs (`docs/rfcs/`), ADRs, Governance & Contributing

| Area | Authoritative Documents |
| :--- | :--- |
| **Active RFCs (`RFC-001`–`RFC-005`)** | [RFC-001: Escape `i64` & Backend Consolidation](rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [RFC-002: True `GFC3`, Independent Wall 2 & Aeneas L3](rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) · [RFC-003: Zero-Vulnerability Runtime, C-ABI & SSOT](rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) · [RFC-004: Ten-Domain Industry Closure](rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [RFC-005: Dual-Axis MECE Concept Boundary Constitution](rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) · [RFC Process](../rfcs/README.md) · [RFC Template](../rfcs/0000-template.md) |
| **Architecture Decision Records (`docs/adr/`)** | [ADR Index](adr/README.md) · [ADR-078: Permanent Rust Compiler & Non-Self-Hosting](adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) · [ADR Lineage Master](adr/ADR_LINEAGE_MASTER.md) · [ADR Template](adr/ADR-000_TEMPLATE.md) |
| **Governance & Standards (`docs/governance/`)** | [Docs Architecture](governance/DOCS_ARCHITECTURE.md) · [Repository Hygiene](governance/REPOSITORY_HYGIENE.md) · [Extracted Principles & Standards SSOT](governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md) · [Project Governance](../GOVERNANCE.md) · [Stability Policy](../STABILITY.md) · [Security Policy](../SECURITY.md) |
| **Contributing, Releases, Snapshots & Archive** | [v0.3.0 Release Notes](releases/v0.3.0.md) · [Professionalism & Doc Style Guide](contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md) · [Test/Code Separation Constitution](contributing/TEST_CODE_SEPARATION_CONSTITUTION.md) · [Generated Snapshots](generated/README.md) · [Historical Archive](archive/README.md) |
