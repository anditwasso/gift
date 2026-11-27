# Gift Language and Architecture RFC Process

The Request for Comments (RFC) process provides a structured, transparent path for proposing, reviewing, and reaching consensus on substantial changes to the Gift programming language, compiler architecture, Wall 2 verifier Trusted Computing Base (TCB), formal proof obligations, wire formats, and project governance.

This process operates under [`GOVERNANCE.md`](../GOVERNANCE.md) and enforces the frozen invariants defined in [`STABILITY.md`](../STABILITY.md) and [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../docs/spec/00_CONSTITUTION_AND_NUMBERS.md).

## 1. When an RFC Is Required

An RFC is **required** before merging implementation code for any change that:

- Modifies the **P-1 22-keyword surface** (`16` global + `4` contextual + `2` loop-domain keywords), forbidden lexemes (`;`, `?.`, `@`, `/*`), or LL(1) grammar productions in [`docs/spec/ref/tokens.json`](../docs/spec/ref/tokens.json) and [`docs/spec/ref/grammar.ebnf`](../docs/spec/ref/grammar.ebnf).
- Alters **Wall 2 TCB boundaries**, the `crates/gift-verifier/` dependency budget, [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json), Zone A/B/C isolation, or the four-tier evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`).
- Changes **Lean 4.36.0 soundness obligations**, axiom audit rules ([`proofs/lean4/Audit/AxiomCheck.lean`](../proofs/lean4/Audit/AxiomCheck.lean)), or the 7-domain proof DAG structure in [`proofs/README.md`](../proofs/README.md).
- Modifies **frozen surfaces** or introduces **source-breaking / edition-gated changes** under [`STABILITY.md`](../STABILITY.md).
- Changes public **wire or certificate ABIs** (`GFC1`, `GFI1`) once stabilized, or introduces major new `giftc` CLI/LSP architectural contracts.
- Amends [`GOVERNANCE.md`](../GOVERNANCE.md) or this RFC process.

An RFC is **not required** for:

- Bug fixes that restore compliance with existing specifications.
- Internal compiler or runtime optimizations that preserve P-1 semantics, `#![forbid(unsafe_code)]`, and Wall 2 TCB bounds.
- Additional positive examples, diagnostic tests, benchmarks, or Lean 4 lemmas strengthening existing theorems without altering axiom policy.
- Documentation clarifications and non-normative tooling improvements.

If you are unsure whether a change requires an RFC, open an issue to consult `@gift-lang/maintainers` (see [`MAINTAINERS.md`](../MAINTAINERS.md)).

## 2. RFC Lifecycle

1. **Pre-RFC Discussion (Recommended)**: Before drafting a full RFC, open a GitHub Issue or Discussion summarizing the problem and proposed direction so maintainers and community members can identify architectural conflicts early.
2. **Drafting**:
   - Copy [`0000-template.md`](./0000-template.md) to `rfcs/0000-short-descriptive-name.md` (pure-ASCII, lowercase kebab-case).
   - Complete every required section, including the four mandatory architectural gate assessments (§3 below).
   - Open a Pull Request against the default branch with the title `RFC: <concise title>`.
3. **Technical Review**:
   - Community participants and `@gift-lang/maintainers` review the proposal for technical soundness, minimality, orthogonality, and alignment with the project's Lexicographic Pareto hard feasibility rules.
   - Authors update the PR in response to feedback and record unresolved questions transparently.
4. **Final Comment Period (FCP)**:
   - When review converges on a disposition (**merge**, **close**, or **postpone**), a Maintainer initiates a **10-calendar-day FCP** (or **14 calendar days** for governance or constitutional changes per [`GOVERNANCE.md`](../GOVERNANCE.md)).
   - Any substantive, technically grounded objection raised during FCP pauses the timer until resolved or formally adjudicated under [`GOVERNANCE.md`](../GOVERNANCE.md) §4.4.
5. **Disposition and Numbering**:
   - **Accepted (`Active`)**: Upon passing FCP, the RFC is assigned the next sequential 4-digit number (`NNNN`), renamed to `rfcs/NNNN-short-descriptive-name.md`, merged into `rfcs/`, and linked to a tracking implementation Issue.
   - **Postponed**: Closed without prejudice for consideration in a later milestone (for example, post-`v1.0.0`).
   - **Rejected**: Closed with a clear written summary of the technical rationale on the PR.
   - **Implemented / Superseded**: Once implementation, static gates, and required Lean 4 proofs are merged, the RFC status is updated to `Implemented` (or `Superseded` if replaced by a later RFC).

## 3. Mandatory Architectural Gates

Every RFC proposal MUST explicitly evaluate and pass four non-negotiable gates documented in [`0000-template.md`](./0000-template.md):

| Gate | Requirement | Authoritative Reference |
| :--- | :--- | :--- |
| **1. P-1 Keyword-Budget & LL(1) Impact** | Must declare exact keyword delta (`16 + 4 + 2 = 22`), prove zero LL(1) conflicts, preserve forbidden lexemes (`;`, `?.`, `@`, `/*`), and justify against `EB-1` orthogonality. | [`docs/spec/ref/tokens.json`](../docs/spec/ref/tokens.json) · [`docs/spec/ref/grammar.ebnf`](../docs/spec/ref/grammar.ebnf) |
| **2. Wall 2 TCB & Security Impact** | Must declare exact impact on `crates/gift-verifier/`, [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json), `#![forbid(unsafe_code)]`, Zone A/B/C isolation, and the four-tier evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`). | [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json) · [`STABILITY.md`](../STABILITY.md) |
| **3. Lean 4 Soundness Obligation** | Must specify required Lean 4.36.0 modules/theorems, maintain 7-domain DAG acyclicity, and guarantee `0 sorry` / `0 admit` / `0 custom axiom`. | [`proofs/README.md`](../proofs/README.md) · [`proofs/lean4/Audit/AxiomCheck.lean`](../proofs/lean4/Audit/AxiomCheck.lean) |
| **4. Backward-Compatibility & Edition Analysis** | Must classify impact against frozen vs. experimental surfaces, SemVer rules, `GFC1`/`GFI1` wire compatibility, deprecation timelines, and automated `giftc` migration. | [`STABILITY.md`](../STABILITY.md) |

## 4. Relationship Between RFCs and ADRs

- **RFCs (`rfcs/`)** are the **pre-implementation proposal and community consensus mechanism**. They capture motivation, design alternatives, gate analyses, and public review history before work is committed.
- **ADRs (`docs/adr/`)** are the **post-acceptance normative architecture decision record** integrated into Layer 2 of the four-layer SSOT ([`docs/GOVERNANCE.md`](../docs/GOVERNANCE.md)). When an accepted RFC modifies normative specifications or frozen invariants, the implementation closure MUST record or update the corresponding ADR in [`docs/adr/README.md`](../docs/adr/README.md) and pass all static gates in [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](../docs/governance/LOCAL_VERIFICATION_CHECKLIST.md).

## 5. RFC Index

| RFC | Title | Status | File |
| :--- | :--- | :--- | :--- |
| `0000` | Standard RFC Proposal Template | Template | [`0000-template.md`](./0000-template.md) |
