> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)

---
id: ADR-062
status: frozen
cell: I1,I2,I5->O1,O4/Safety+Pareto
discipline: Toolchain/Information-Org
axis: Zero-Drift-Projection
---

# ADR-062: Obsidian Knowledge Graph, Pure-Rust BLAKE3 `docs-sync`, and Dual Orthogonal Completeness Rulers

- **Status**: Accepted & Locked
- **Refines**: [SPEC-M5](../archive/README.md#v01-corpus-disposition) · [Core Constitution](../archive/README.md#v01-corpus-disposition)

## Context & Core Conflict
Monolithic specification files cause single-line edits to invalidate the entire document and waste massive token budgets; mixing historical archives into active retrieval directories poisons AI context; hand-maintained status tables drift from code and Lean proofs almost immediately upon commit; and introducing Python/Node build scripts violates the single-engine, zero-heavy-runtime rule.

## Decision
1. **Single-Topic Small Files + Physical Archive Isolation**: Split active specifications into 100–300 line `docs/spec/*.md` files (with 3–5 line YAML frontmatter) and `docs/adr/`, while physically isolating 136 historical `Vol0`–`Vol9` documents inside `docs/archive/`.
2. **Pure-Rust BLAKE3 Three-Way Drift Guard (`docs/.sync_lock.json`)**:
   - In `docs_publisher.rs`, directly adopt pure `#![forbid(unsafe_code)]` Rust ecosystem crates `blake3`, `sha2`, and `serde_yaml_ng` (never hand-rolling cryptography or YAML parsers, while completely eliminating Python/Node/Go/.NET external runtimes);
   - Automatically scan YAML frontmatter and `.lean`/`.rs` `@spec(ID)` anchors to lock three-way hashes; if any side changes without synchronization, flag `OUT_OF_SYNC` and fail with a non-zero exit code under `--verify-ssot`.
3. **Layer 0 Automated Projection Tables & Navigation**:
   - Generate a `< 800`-token `llms.txt` (including domain synonym retrieval hints and a 1-line warning prohibiting treating `docs/archive/` as active normative specifications);
   - Generate read-only `docs/MASTER_STATUS_TABLE.md`: projecting the **20-cell external completeness matrix ($I_5 \times O_4 \times 4$)** + the **6 disciplines $\times$ 7 axes + 2 reality dimensions theory matrix** + full measured metrics tables.

## Rejected Alternatives & Minimal Counterexample
- **Rejected Option A (Continuing to use Python scripts for doc sync or hand-writing `PROJECT_STATUS.md`)**: Cannot eliminate external interpreter dependencies, and hand-edited theorem counts or pass rates easily retain stale hallucinated numbers.

## Pareto-Optimality Rationale & Honesty Boundary
Zero external runtime dependencies, cryptographic-grade Spec–Lean–Rust three-way alignment, native Obsidian knowledge-graph visualization, and honest reporting of live local `lean` toolchain availability.

## Knowledge Graph Edges
- `[refines]` $\to$ [SPEC-M5](../archive/README.md#v01-corpus-disposition)
- `[refines]` $\to$ `crates/gift-cli/src/docs_publisher.rs`

## MECE & Normative Cross-References

- **Current Documentation Architecture & Single-Owner Registry**: [`../governance/DOCS_ARCHITECTURE.md`](../governance/DOCS_ARCHITECTURE.md) · [`../ARCHITECTURE.toml`](../ARCHITECTURE.toml) · [`../../llms.txt`](../../llms.txt)
- **MECE Concept Boundary Constitution**: [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Live Generated Projections**: [`../generated/SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md) · [`../../proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)
