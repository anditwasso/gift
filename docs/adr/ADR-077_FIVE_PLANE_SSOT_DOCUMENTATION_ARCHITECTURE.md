> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md)

# ADR-077: Five-Plane Orthogonal SSOT, Causal Spine Unification, and Diátaxis Documentation Architecture

- **Status**: `accepted` (`v0.2.0` baseline)
- **Date**: `2026-12-01`
- **Builds On**: [`ADR-062`](ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md), [`ADR-066`](ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md), [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)
- **Authoritative Anchors**: [`DOCS_ARCHITECTURE.md`](../governance/DOCS_ARCHITECTURE.md) · [`ARCHITECTURE.toml`](../ARCHITECTURE.toml) · [`Domain Atlas`](../domains/README.md) · [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)

## 1. Context and Root-Cause Analysis

Earlier iterations of the repository documentation suffered from three structural defects:

1. **Cross-Generation Drift and Duplicated Facts**: Draft `v0.1` notes (22-keyword / 14-crate prototypes), legacy design manifestos, and `v0.2.0` 27-crate workspace inventories coexisted without clear authority, causing identical facts (crate counts, external dependencies, Wall 2 security invariants, CLI targets, wheel inventories, and diagnostic registries) to be hand-maintained across more than a dozen files.
2. **Collapse Anti-Patterns**: Collapsing root guides and subsystem READMEs into one-line redirect stubs pointing at a single catch-all index—or dumping uncurated historical drafts into static archive folders—degraded navigation and buried essential design rationale.
3. **Horizontal Table Fragmentation**: Entities bound by strict one-to-many or causal relationships were split across disconnected flat tables (for example, separating crate dependency matrices from Wall 2 security-invariant checks, fragmenting verification command tables across four files, or scattering status, gap, and benchmark tracking without a single unidirectional ledger).

## 2. Core Architectural Decision

Partition every document by **purpose, authority, and MECE boundary** under the [Five-Plane SSOT Architecture](../governance/DOCS_ARCHITECTURE.md) and the [Dual-Axis MECE Concept Boundary Constitution (`RFC-005`)](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md):

1. **Five Orthogonal Authority Planes**:
   - **Normative Specification (`spec/`, `docs/rfcs/`)**: Frozen language, type/effect, wire, runtime, and constitutional contracts (`Clean Spec v1.0`, `RFC-001`–`RFC-005`).
   - **Executable Implementation & Machine Projection (`crates/`, `tcb/`, `bin/`, `scripts/sync_docs.py`)**: Computed workspace metrics, crate graphs, and manifests projected mechanically rather than hand-copied.
   - **Architectural Decisions (`docs/adr/`, `docs/ARCHITECTURE.toml`)**: Immutable decision records (`ADR-*`) and the machine-checked registry mapping page ownership, relation owners, and finite enumerated sets.
   - **Domain Architecture Atlas (`docs/domains/`)**: The 10-industry zero-keyword Domain Atlas ([`docs/domains/README.md`](../domains/README.md), `D01`–`D10`, aligned with [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)) serving as the single canonical home for vertical domain mappings without duplicating core language rules.
   - **Diátaxis Navigation & Operational Evidence (`docs/tutorials/`, `docs/how-to/`, `docs/reference/`, `docs/architecture/`, `OPEN_GAPS.md`)**: Reader-oriented tutorials, task guides, references, and ISO/IEC/IEEE 42010 architecture viewpoints paired with an honest, reproducible gap ledger.
2. **Entity-Centric Relational Modeling**: Consolidate attributes of the same entity into a single table with stable keys, express cross-entity links as explicit hyperlinks or registered relations, and enforce zero duplicate prose ownership across planes.
3. **Provenance and Honest Gap Tracking**: Delegate computed workspace facts to [`scripts/sync_docs.py`](../../scripts/sync_docs.py), register page ownership and finite sets in [`docs/ARCHITECTURE.toml`](../ARCHITECTURE.toml), preserve retired historical documents via [exact Git provenance](../archive/README.md), and track all unclosed requirements in [`OPEN_GAPS.md`](../../OPEN_GAPS.md).

## 3. Consequences and Enforcement

- `just docs-check` mechanically verifies registered ownership, relational links, and coverage invariants declared in [`docs/ARCHITECTURE.toml`](../ARCHITECTURE.toml).
- Changes introducing new classifications, historical obligations, or cross-plane fact ownership must pass the semantic, evidence, and scope checklist in [`DOCS_ARCHITECTURE.md`](../governance/DOCS_ARCHITECTURE.md#2-relations-and-mece-review) and uphold [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md).
