> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/README.md)

# Architecture Decision Records (ADR-056 .. ADR-083)

This index tracks Gift's retained Architecture Decision Records, their lifecycle status, and explicit supersession targets. Historical records capture the engineering constraints at decision time; current normative behavior is governed by [Clean Spec v1.0](../../spec/README.md) and the live codebase. See also [ADR Lineage Master](ADR_LINEAGE_MASTER.md), [ADR Template](ADR-000_TEMPLATE.md), and the [RFC Process](../../rfcs/README.md).

## 1. ADR Catalog

<a id="adr-catalog"></a>

| ID | Status | File & Decision Topic | Generation | Explicit Supersession Target |
| :---: | :---: | :--- | :---: | :--- |
| `ADR-056` | `accepted` | [`ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md`](ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md) · Parenthesized constructor vs. brace block syntax orthogonality | Gen 5 | — |
| `ADR-057` | `accepted` | [`ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md`](ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md) · Deterministic three-law newline continuation rules | Gen 5 | — |
| `ADR-058` | `accepted` | [`ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md`](ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md) · Lexical zero-shadowing and entity locality | Gen 5 | — |
| `ADR-059` | `accepted` | [`ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md`](ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md) · Cross-boundary contract firewall | Gen 5 | — |
| `ADR-060` | `accepted` | [`ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md`](ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md) · $N$-ary conservation, bitwidth bounds, and `QF_NIA` honesty boundary | Gen 5 | — |
| `ADR-061` | `superseded` | [`superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md`](superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md) · Unified CLI and LSP inlay hints | Gen 5 | `SPEC-08` · [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) · [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) |
| `ADR-062` | `accepted` | [`ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md`](ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md) · Knowledge graph and deterministic BLAKE3 SSOT projection | Gen 5 | — |
| `ADR-063` | `accepted` | [`ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md`](ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md) · Frontend surface syntax convergence and 16-cell proof closure | Gen 5 | — |
| `ADR-064` | `accepted` | [`ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) · Shannon intent-slot model and 20 proof goals | Gen 6 | — |
| `ADR-065` | `accepted` | [`ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) · Full-domain requirement convergence and Zone C boundary | Gen 6 | — |
| `ADR-066` | `accepted` | [`ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md`](ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md) · Specification truth alignment and cross-document conflict resolution | Gen 6 | — |
| `ADR-067` | `accepted` | [`ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) · Syntax Pareto knee analysis and rejected alternatives | Gen 6 | — |
| `ADR-068` | `superseded` | [`superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) · Single surface syntax and legacy removal | Gen 6 | [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) |
| `ADR-069` | `accepted` | [`ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md`](ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md) · Cross-specification unification and legacy asset disposition | Gen 6 | — |
| `ADR-070` | `accepted` | [`ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) · Legacy compatibility retirement and implementation gate | Gen 6 | — |
| `ADR-071` | `superseded` | [`superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`](superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) · 28-keyword exploration and 16-cell closure | Gen 6 | Soundness fixes retained; surface converged to frozen 21-word Clean Spec v1.0 in [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) |
| `ADR-072` | `accepted` | [`ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · Zero-overload keyword self-hosting knee, orthogonal SSOT IA, and global Pareto framework | Gen 6 | — |
| `ADR-073` | `accepted` | [`ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) · Lexicographic constrained Pareto theory and edge-boundary locks (`EB-1`–`EB-3`) | Gen 6 | — |
| `ADR-074` | `accepted` | [`ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · Global syntax refinement, human/AI/LSP Pareto simplification, and migration boundaries | Gen 6 | — |
| `ADR-075` | `accepted` | [`ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) · Three-zone ejectable Rust-0 spine and semantic outlining | Gen 6 | — |
| `ADR-076` | `accepted` | [`ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) · 27-crate dual-wall isolation, frozen 21-word Clean Spec v1.0, and dual-lane backend architecture | Gen 7 (`v0.2.0`) | — |
| `ADR-077` | `accepted` | [`ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md) · Five-plane orthogonal SSOT, Diátaxis, and ISO 42010 documentation architecture | Gen 7 (`v0.2.0`) | — |
| `ADR-078` | `accepted` | [`ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md`](ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) · Permanent Rust compiler and non-self-hosting architecture | Gen 8 (`v0.3.0`) | — |
| `ADR-079` | `accepted` | [`ADR-079_LAYERED_MECE_OPEN_SOURCE_LICENSING_AND_CLA.md`](ADR-079_LAYERED_MECE_OPEN_SOURCE_LICENSING_AND_CLA.md) · Layered MECE open-source licensing and CLA governance | Gen 8 (`v0.3.0`) | — |
| `ADR-080` | `accepted` | [`ADR-080_ZERO_DRIFT_BILINGUAL_DOCS_AND_HOSTED_SITE.md`](ADR-080_ZERO_DRIFT_BILINGUAL_DOCS_AND_HOSTED_SITE.md) · Zero-drift bilingual documentation and hosted docs site | Gen 8 (`v0.3.0`) | — |
| `ADR-081` | `accepted` | [`ADR-081_BACKEND_CONSOLIDATION_AND_TIERED_EMITTER_ROLES.md`](ADR-081_BACKEND_CONSOLIDATION_AND_TIERED_EMITTER_ROLES.md) · Backend consolidation and tiered emitter roles | Gen 8 (`v0.3.0`) | — |
| `ADR-082` | `accepted` | [`ADR-082_PROOF_TIER_HONESTY_AND_EPISTEMIC_BOUNDARIES.md`](ADR-082_PROOF_TIER_HONESTY_AND_EPISTEMIC_BOUNDARIES.md) · Proof-tier honesty and epistemic boundaries | Gen 8 (`v0.3.0`) | — |
| `ADR-083` | `accepted` | [`ADR-083_READABLE_SUBTRACTIVE_COMPRESSION_AND_NO_SLOC_CAPS.md`](ADR-083_READABLE_SUBTRACTIVE_COMPRESSION_AND_NO_SLOC_CAPS.md) · Readable subtractive compression and abolition of arbitrary SLOC caps | Gen 8 (`v0.3.0`) | — |

## 2. Normative RFCs and Domain Architecture Cross-References

Architectural evolution beyond `ADR-083` is governed through normative RFCs and zero-keyword industry domain blueprints:

- [`RFC-001`](../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) — Full generic `TypeTable`, fixed-width scalar/array layouts, monomorphization, and backend consolidation
- [`RFC-002`](../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) — Typed contract lowering into Wall 2 `GFC3-v1` and mechanical `T3` extraction roadmap
- [`RFC-003`](../rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) — Runtime C-ABI firewall, `SecretArena` volatile zeroization, and bounded Wasm memory
- [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) — Ten-industry domain closure (`+0` keywords, `+0` Wall 2 SLOC) and Dual Taint Lattice (`Clean`, `Untrusted`, `PrivacyPhi`, `CryptoSecret`)
- [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) — Dual-Axis MECE Concept Boundary Constitution across all ten architectural pillars
- [`docs/domains/README.md`](../domains/README.md) — Master index of all ten MECE industry domain specifications (`D01`–`D10`)
