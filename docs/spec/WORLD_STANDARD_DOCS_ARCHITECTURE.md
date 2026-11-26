---
id: SPEC-INFO-02
status: frozen
cell: I1..I5->O4/ISO42010-SSOT
discipline: Information-Architecture
axis: 6Dim-Zero-Drift
---


# Gift Monorepo World-Standard Information Architecture & Zero-Drift Documentation Spec (`SPEC-INFO-02`)


> **Standards Baseline**: ISO/IEC/IEEE 42010:2022 (Architecture Description) · RFC 2119 / RFC 8174 · MADR v3.0
> **Authority**: Builds on [Constitution `SPEC-CONST-00`](./00_CONSTITUTION_AND_NUMBERS.md) and [Information Representation `SPEC-INFO-01`](./INFORMATION_REPRESENTATION_STANDARD.md) to freeze the **6-Dimensional Orthogonal Information Representation**, **ISO 42010 Viewpoint Map**, **BLAKE3 Auto-Projection Loop**, and **Zero Broken-Link Iron Laws**.


## 1. Unidirectional 4-Layer Authority Chain


```text
Layer 1 · Normative SSOT (Human Decisions + Machine-Readable Contracts)
  docs/spec/*.md + docs/spec/ref/* + docs/adr/ADR-*.md
        │
        ├──[ -- @spec(ID) ]──▶ Layer 2 · Formal Proofs (proofs/lean4/Gift01..Gift57.lean, 0 sorry)
        ├──[ // @spec(ID) ]──▶ Layer 3 · Pure Rust Workspace (crates/*, 12 crates, #![forbid(unsafe_code)])
        ▼ (Pure Rust `giftc docs-sync` + BLAKE3 deterministic projection; NEVER hand-edited)
Layer 0 · Read-Only Auto-Projections & ISO 42010 Views
  llms.txt + docs/MASTER_STATUS_TABLE.md + docs/.sync_lock.json + docs/engineering/ (24 SVGs)
```


## 2. Six-Dimensional Orthogonal Information Representation


| Dim | Carrier Type | Mathematical / Engineering Essence | Authoritative Location |
| :---: | :--- | :--- | :--- |
| **Dim 1** | **2D Proof & Coverage Matrices** | Static completeness, gap discovery, honest boundaries ($4\times 4$ 16-cell, $I_5\times O_4\times 4$ 20-cell, $6\times 7+2$) | `docs/spec/00_CONSTITUTION_AND_NUMBERS.md`, `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`, `docs/MASTER_STATUS_TABLE.md` |
| **Dim 2** | **Typed Knowledge Graph DAG** | Causal dependencies (`[depends_on]`, `[refines]`, `[proves]`, `[mitigates]`, `[supersedes]`) | Obsidian-compatible `docs/` edges + `docs/engineering/01_architecture/arch_module_dependency_dag.svg` |
| **Dim 3** | **Immutable ADR Lineage** | Chronological Pareto decisions, rejected alternatives, minimal counterexamples | `docs/adr/ADR_LINEAGE_MASTER_001_TO_065.md`, `docs/adr/ADR-*.md` |
| **Dim 4** | **State Machines & Wire Protocols** | Concurrency ordering, crash bisimulation, `StaleView<E>`, `GFTSPAN1`/`GFI1`/`GFC1`/`GFCBOR1`/`GFVM1` | `docs/engineering/02_behavior_and_protocols/INDEX.md`, `docs/spec/ref/wire_formats.schema.json` |
| **Dim 5** | **Machine-Readable 4-Pack** | `grammar_44.ebnf`, `stdlib_30.sig`, `wire_formats.schema.json`, `diagnostics_catalog.json` | `docs/spec/ref/*`, `BOUNDARY_MANIFEST.json` |
| **Dim 6** | **BLAKE3 Auto-Projection Ledger** | Real measured counts, 3-way Spec–Lean–Rust drift detection, `< 800`-token AI index | `docs/.sync_lock.json`, `docs/MASTER_STATUS_TABLE.md`, `llms.txt` |


## 3. ISO/IEC/IEEE 42010:2022 Stakeholder → Viewpoint Mapping


- **Constitution & Info-Arch Viewpoint** → `SPEC-CONST-00`, `SPEC-INFO-02`, `docs/MASTER_STATUS_TABLE.md`
- **Compiler Spine & Modularity Viewpoint** → `SPEC-M1..M3`, `docs/spec/ref/grammar_44.ebnf`, `docs/engineering/01_architecture/`
- **Verification & Trust-Boundary Viewpoint** → `SPEC-M4`, `SPEC-M7`, `SPEC-M8`, `proofs/lean4/`, `crates/gift-verifier/`
- **Behavior, Protocol & Recovery Viewpoint** → `docs/engineering/02_behavior_and_protocols/INDEX.md`, `crates/gift-runtime-ledger/`
- **Boundary Contract & Operations Viewpoint** → `SPEC-M6`, `docs/engineering/ARCHITECTURE_RUNBOOK_V29.md`, `crates/gift-ops/`
- **AI-Native Cognitive Projection Viewpoint** → `llms.txt`, `SPEC-M5`, `docs/spec/ref/diagnostics_catalog.json`


## 4. Six Zero-Broken-Link & Zero-Drift Iron Laws


1. **L1 (`broken_active_links == 0`)**: Every relative Markdown link in active docs MUST resolve to a real file/dir; never link from active docs into quarantined `docs/archive/` or `legacy/`.
2. **L2 (5-Field YAML Frontmatter)**: Every `docs/spec/*.md` MUST declare `id`, `status`, `cell`, `discipline`, `axis`, and bind `@spec(<ID>)` in Lean 4 & Rust.
3. **L3 (Read-Only Auto-Projections)**: Never hand-edit `llms.txt`, `docs/MASTER_STATUS_TABLE.md`, or `docs/.sync_lock.json`.
4. **L4 (Deterministic Path Hygiene)**: Pure ASCII paths, UTF-8 no-BOM, LF line endings, `BTreeMap`/`BTreeSet` serialization.
5. **L5 (Single-Topic Granularity & Monolingual Discipline)**: Keep specs modular and single-language without duplicate bilingual drift unless explicitly requested.
6. **L6 (Single-Writer Serial Gate)**: Run `giftc docs-sync --verify-ssot .` centrally in serial mode before packaging; require `IN_SYNC` + `broken_active_links == 0`.