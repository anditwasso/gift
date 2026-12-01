# Gift Language and Architecture RFC Process

The Request for Comments (RFC) process provides a structured path for proposing, reviewing, and reaching consensus on substantial changes to the Gift language, compiler architecture, isolated Wall 2 Trusted Computing Base (TCB), formal proof obligations, wire formats, and governance.

This process operates under [GOVERNANCE.md](../GOVERNANCE.md) and enforces invariants defined in [STABILITY.md](../STABILITY.md) and [Clean Spec v1.0](../spec/00_CONSTITUTION_AND_BOUNDARIES.md).

## 1. When an RFC Is Required

An RFC is **required** before merging implementation code for any change that:

- Modifies the **21-keyword Clean Spec v1.0 surface** (`17` global + `2` contextual `in`/`by` + `2` loop-only `break`/`continue`), forbidden lexemes (`;`, `?.`, `@`, `/*`), or LL(1) grammar productions in [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) and [`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf).
- Alters **Wall 2 TCB boundaries** (`crates/gift-tcb-core`, `tcb/*`, `bin/gift-verifier`), [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json), Wall 2 `0`-external-dep/SLOC constraints, Zone A/B/C isolation, or the evidence lattice (`Trust ⊑ Dst ⊑ Proven`).
- Changes **Lean 4.36.0 soundness obligations**, axiom audit rules ([`AxiomCheck.lean`](../proofs/lean4/Audit/AxiomCheck.lean)), or the proof domain DAG in [`proofs/README.md`](../proofs/README.md).
- Modifies **frozen surfaces** or introduces **source-breaking / edition-gated changes** under [`STABILITY.md`](../STABILITY.md).
- Changes public **wire or certificate ABIs** (`GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFABI1`, `GFTREC01`) once stabilized, or introduces major new `giftc` CLI/LSP architectural contracts.
- Amends [`GOVERNANCE.md`](../GOVERNANCE.md) or this RFC process.

An RFC is **not required** for bug fixes restoring spec compliance, internal optimizations preserving semantics/Wall 2 bounds, positive examples/benchmarks/theorems strengthening existing invariants, or non-normative doc clarifications.

## 2. RFC Lifecycle

1. **Pre-RFC Discussion**: Open a GitHub Issue or Discussion summarizing the problem before drafting a full proposal.
2. **Drafting**: Copy [`0000-template.md`](0000-template.md) to `rfcs/0000-short-descriptive-name.md` (ASCII kebab-case), complete all four mandatory architectural gates (§3), and open a PR titled `RFC: <concise title>`.
3. **Technical Review**: Address feedback against spec minimality, orthogonality, and Wall 2 TCB safety.
4. **Final Comment Period (FCP)**: When review converges on **merge**, **close**, or **postpone**, a Maintainer initiates a **10-calendar-day FCP** (or **14 days** for governance/constitutional invariants per [GOVERNANCE.md](../GOVERNANCE.md#43-constitutional-floor-non-waivable-invariants)).
5. **Disposition & Numbering**: Accepted proposals receive sequential `NNNN` numbering (`rfcs/NNNN-short-descriptive-name.md`), track an implementation issue, and pair with an ADR under [`docs/adr/`](../docs/adr/README.md) when specifications update.

## 3. Mandatory Architectural Gates

| Gate | Requirement | Authoritative Reference |
| :--- | :--- | :--- |
| **1. Clean Spec Keyword & LL(1) Impact** | Declare exact keyword delta (`17 + 2 + 2 = 21`), preserve zero LL(1) conflicts and forbidden lexemes (`;`, `?.`, `@`, `/*`), and verify with `just spec-check`. | [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf) |
| **2. Wall 2 TCB & Security Impact** | Declare impact on `crates/gift-tcb-core/`, `tcb/`, `bin/gift-verifier/`, [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json), `#![forbid(unsafe_code)]`, Zone A/B/C isolation, and the evidence lattice. | [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md) · [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json) |
| **3. Lean 4 Soundness Obligation** | Specify required Lean 4.36.0 modules/theorems, keep `0 sorry`/`0 admit`/standard axioms, and verify with `just proofs`. | [`proofs/README.md`](../proofs/README.md) · [`proofs/lean4/Audit/AxiomCheck.lean`](../proofs/lean4/Audit/AxiomCheck.lean) |
| **4. Compatibility & Edition Analysis** | Classify impact against frozen vs experimental surfaces, SemVer rules, `GFC3-v1`/`GFI2`/`GFABI1` compatibility, and migration support. | [`STABILITY.md`](../STABILITY.md) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) |

## 4. Relationship Between RFCs and ADRs

- **RFCs (`rfcs/`)**: Pre-implementation design proposals and public consensus record.
- **ADRs (`docs/adr/`)**: Post-acceptance normative decision records referenced by [`docs/ARCHITECTURE.toml`](../docs/ARCHITECTURE.toml). Accepted RFCs touching specs or frozen bounds MUST add a corresponding ADR and pass `just wave0-gate`.

## 5. RFC Index

| RFC | Title | Status | File |
| :--- | :--- | :--- | :--- |
| `0000` | Standard RFC Proposal Template | Template | [`0000-template.md`](0000-template.md) |
