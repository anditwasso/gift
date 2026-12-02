> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR_LINEAGE_MASTER.md)

# Architecture Decision Lineage Master (ADR-056 .. ADR-077)

This document records the historical numbering namespaces and evolutionary lineage of Gift's retained Architecture Decision Records. Look up individual record status in the [ADR Catalog](README.md#adr-catalog) and current normative language rules in [Clean Spec v1.0](../../spec/README.md).

## 1. Historical Numbering Namespaces and Active Records

Identical numeric IDs carried different meanings across early research and engineering series; always cite both namespace and Git commit when referencing archived decisions.

| Namespace | Original Range | Authoritative Lookup |
| :--- | :--- | :--- |
| `HIST-ADR` | Early research `001`–`134` | [Historical namespace index](https://github.com/sec-platform/gift/blob/c2c3374bfda5dc15207fe225610cc3b05104b138/docs/adr/ADR_LINEAGE.md) and its archived research governance volumes. |
| `ENG-ADR` | Early engineering `001`–`055` | [Archived engineering decision registry](https://github.com/sec-platform/gift/blob/c2c3374bfda5dc15207fe225610cc3b05104b138/docs/engineering/00_constitution_and_adrs/ADR_REGISTRY.md). |
| `ADR` | Retained individual records `056`–`077` | [Active ADR Catalog](README.md#adr-catalog) (`19` accepted + `3` superseded). |

## 2. Complete Retained ADR Inventory (`ADR-056` .. `ADR-077`)

- **Gen 5 (`ADR-056`–`ADR-063`)**: [`ADR-056`](ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md), [`ADR-057`](ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md), [`ADR-058`](ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md), [`ADR-059`](ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md), [`ADR-060`](ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md), [`ADR-061` *(superseded)*](superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md), [`ADR-062`](ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md), [`ADR-063`](ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md).
- **Gen 6 (`ADR-064`–`ADR-075`)**: [`ADR-064`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md), [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md), [`ADR-066`](ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md), [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md), [`ADR-068` *(superseded)*](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md), [`ADR-069`](ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md), [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md), [`ADR-071` *(superseded)*](superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md), [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md), [`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md).
- **Gen 7 (`ADR-076`–`ADR-077`)**: [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md), [`ADR-077`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md).

## 3. Core Evolutionary Chains (Gen 5 -> Gen 7 -> Normative RFCs)

- **Surface Syntax & Specification Core**: `ADR-056..058` -> `ADR-063` -> `ADR-067` -> `ADR-072` / `ADR-073` / `ADR-074` -> [**Clean Spec v1.0 & 27-Crate Dual-Wall Isolation (`ADR-076`)**](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) -> [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md).
- **Workspace Topology, Codegen & Wall 2 TCB**: `ADR-059` / `ADR-060` / `ADR-065` -> [`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) -> [**Dual-Lane Backends & Wall 2 TCB (`ADR-076`)**](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) -> [`RFC-001`](../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) / [`RFC-002`](../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) / [`RFC-003`](../rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md).
- **Information Architecture, Documentation & Industry Closure**: `ADR-062` / `ADR-066` / `ADR-069` / `ADR-070` / `ADR-072` -> [**Five-Plane SSOT & Diátaxis IA (`ADR-077`)**](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md) -> [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) & [`docs/domains/README.md`](../domains/README.md).

## 4. Normative RFC and Domain Cross-References

- [`RFC-001`](../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) — Generic `TypeTable`, fixed-width layouts, and backend consolidation
- [`RFC-002`](../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) — Typed contract lowering into Wall 2 `GFC3-v1` and `T3` extraction roadmap
- [`RFC-003`](../rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) — Runtime C-ABI firewall, `SecretArena` zeroization, and bounded Wasm memory
- [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) — Ten-industry domain closure and Dual Taint Lattice
- [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) — Dual-Axis MECE Concept Boundary Constitution
- [`docs/domains/README.md`](../domains/README.md) — Ten-industry zero-keyword domain architecture atlas (`D01`–`D10`)
