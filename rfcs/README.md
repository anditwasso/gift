> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/rfcs/README.md)

# Gift Language and Architecture RFC Process

The Request for Comments (RFC) process provides a structured path for proposing, reviewing, and reaching consensus on substantial changes to the Gift language, compiler architecture, isolated Wall 2 Trusted Computing Base (TCB), formal proof obligations, wire formats, domain closure libraries, and governance.

This process operates under [GOVERNANCE.md](../GOVERNANCE.md) and enforces invariants defined in [STABILITY.md](../STABILITY.md), [Clean Spec v1.0](../spec/00_CONSTITUTION_AND_BOUNDARIES.md), and the [MECE Concept Boundary Constitution (`RFC-005`)](../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md).

## 1. When an RFC Is Required

An RFC is **required** before merging implementation code for any change that:

- Modifies the **21-keyword Clean Spec v1.0 surface** (`17` global + `2` contextual `in`/`by` + `2` loop-only `break`/`continue`), forbidden lexemes (`;`, `?.`, `@`, `/*`), or LL(1) grammar productions in [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) and [`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf).
- Alters **Wall 2 TCB boundaries** (`crates/gift-tcb-core`, `tcb/*`, `bin/gift-verifier`), [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json), Wall 2 `0`-external-dep/SLOC constraints, Zone A/B/C isolation, or the evidence lattice (`Trust ⊑ Dst ⊑ Proven`).
- Changes **Lean 4.36.0 soundness obligations**, axiom audit rules ([`AxiomCheck.lean`](../proofs/lean4/Audit/AxiomCheck.lean)), or the proof domain DAG in [`proofs/README.md`](../proofs/README.md).
- Modifies **frozen surfaces**, **MECE concept boundaries** ([`RFC-005`](../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)), or **source-breaking / edition-gated changes** under [`STABILITY.md`](../STABILITY.md).
- Changes public **wire or certificate ABIs** (`GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFABI1`, `GFTREC01`) once stabilized, or introduces major new `giftc` / `gift-verifier` / `gift-ops` architectural contracts.
- Amends [`GOVERNANCE.md`](../GOVERNANCE.md) or this RFC process.

An RFC is **not required** for bug fixes restoring spec compliance, internal optimizations preserving semantics and Wall 2 bounds, positive examples/benchmarks/theorems strengthening existing invariants, or non-normative documentation clarifications.

## 2. RFC Lifecycle

1. **Pre-RFC Discussion**: Open a GitHub Issue or Discussion summarizing the problem before drafting a full proposal.
2. **Drafting**: Copy [`0000-template.md`](0000-template.md) to `rfcs/0000-short-descriptive-name.md` (ASCII kebab-case), complete all four mandatory architectural gates (§3), and open a PR titled `RFC: <concise title>`.
3. **Technical Review**: Address feedback against spec minimality, orthogonality, MECE boundary discipline, and Wall 2 TCB safety.
4. **Final Comment Period (FCP)**: When review converges on **merge**, **close**, or **postpone**, a Maintainer initiates a **10-calendar-day FCP** (or **14 days** for governance/constitutional invariants per [GOVERNANCE.md](../GOVERNANCE.md#43-constitutional-floor-non-waivable-invariants)).
5. **Disposition & Numbering**: Accepted proposals receive sequential numbering, move to the normative catalog under [`docs/rfcs/`](../docs/rfcs/), track an implementation issue, and pair with an ADR under [`docs/adr/`](../docs/adr/README.md) when specifications update.

## 3. Mandatory Architectural Gates

| Gate | Requirement | Authoritative Reference |
| :--- | :--- | :--- |
| **1. Clean Spec Keyword & LL(1) Impact** | Declare exact keyword delta (`17 + 2 + 2 = 21`), preserve zero LL(1) conflicts and forbidden lexemes (`;`, `?.`, `@`, `/*`), and verify with `just spec-check`. | [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf) |
| **2. Wall 2 TCB & Security Impact** | Declare impact on `crates/gift-tcb-core/`, `tcb/`, `bin/gift-verifier/`, [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json), `#![forbid(unsafe_code)]`, Zone A/B/C isolation, and the evidence lattice. | [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md) · [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json) |
| **3. Lean 4 Soundness Obligation** | Specify required Lean 4.36.0 modules/theorems, keep `0 sorry`/`0 admit`/standard axioms, and verify with `just proofs`. | [`proofs/README.md`](../proofs/README.md) · [`proofs/lean4/Audit/AxiomCheck.lean`](../proofs/lean4/Audit/AxiomCheck.lean) |
| **4. Compatibility, MECE & Edition Analysis** | Classify impact against frozen vs experimental surfaces, MECE concept boundaries, SemVer rules, `GFC3-v1`/`GFI2`/`GFABI1` compatibility, and migration support. | [`STABILITY.md`](../STABILITY.md) · [`RFC-005`](../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) |

## 4. Relationship Between RFCs and ADRs

- **Proposal Workspace (`rfcs/`)**: Standard proposal template ([`0000-template.md`](0000-template.md)), process rules, and incoming community draft proposals.
- **Normative RFC Catalog (`docs/rfcs/`)**: Active architectural and constitutional RFC specifications (`RFC-001` through `RFC-005`) integrated into the documentation SSOT.
- **ADRs (`docs/adr/`)**: Post-acceptance normative decision records referenced by [`docs/ARCHITECTURE.toml`](../docs/ARCHITECTURE.toml). Accepted RFCs touching specifications or frozen bounds MUST add a corresponding ADR and pass `just gates`.

## 5. RFC Index

| RFC | Title | Status | File |
| :--- | :--- | :--- | :--- |
| `0000` | Standard RFC Proposal Template | Template | [`0000-template.md`](0000-template.md) |
| `RFC-001` | Escaping the `I64` Scalar Universe and Consolidating Native Code Generation | Normative Pre-Implementation Specification | [`../docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md`](../docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) |
| `RFC-002` | True GFC3 Contract Lowering, Physically Independent Wall 2 Verification, and Charon/Aeneas Level-3 Extraction | Normative Pre-Implementation Specification | [`../docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md`](../docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) |
| `RFC-003` | Zero-Vulnerability Runtime, True C-ABI Firewall, Side-Channel Elimination, and SSOT Governance Closure | Normative Pre-Implementation Specification | [`../docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md`](../docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) |
| `RFC-004` | Ten-Domain Industrial Closure, Dual Taint Lattice, and Zero-Keyword Library Extensions | Normative Architecture & Library Closure Specification | [`../docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`](../docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |
| `RFC-005` | Dual-Axis MECE Concept Boundary Constitution | Normative Constitution (`Gift Core v1.0`) | [`../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) |
