# Gift Project Governance

This charter is the **sole authoritative governance document** for the Gift project (`https://github.com/gift-lang/gift`, current release **`v0.2.0`**). It unifies open-source community stewardship, decision-making procedures, maintainer lifecycle, and internal repository/documentation sovereignty under a single authority. The key words **MUST**, **MUST NOT**, **SHOULD**, and **MAY** in this document are to be interpreted as described in RFC 2119 and RFC 8174.

## 1. Scope and Unified Governance Authority

This document governs both **community stewardship** (decision authority, consensus, RFCs, maintainer lifecycle, security/conduct escalation) and **repository engineering and documentation sovereignty** across the **Star-11 27-crate workspace**.

Companion governance and operational pointers:

- [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md) — Thin compatibility redirect pointer retained for existing `docs/` links.
- [`MAINTAINERS.md`](./MAINTAINERS.md) — Current subsystem ownership mapping and code-review escalation aligned with [`.github/CODEOWNERS`](./.github/CODEOWNERS).
- [`STABILITY.md`](./STABILITY.md) — Semantic Versioning 2.0.0 guarantees, frozen vs. experimental surfaces at `v0.2.0`, and post-`1.0.0` edition evolution rules.
- [`SECURITY.md`](./SECURITY.md) — Private vulnerability disclosure and TCB security response policy.
- [`rfcs/README.md`](./rfcs/README.md) — Community Request for Comments (RFC) process for substantial language, compiler, TCB, and formal-verification changes.
- [`TRADEMARK.md`](./TRADEMARK.md) — Trademark and brand usage policy.

Source code and executable artifacts (including machine-readable normative reference assets under `docs/spec/ref/**`) are licensed under MPL-2.0 ([`LICENSE`](./LICENSE)); documentation and prose specifications are licensed under CC-BY-4.0, as mapped in [`REUSE.toml`](./REUSE.toml) and summarized in [`NOTICE`](./NOTICE).

## 2. Guiding Technical Principles

Governance decisions MUST uphold the project's foundational engineering invariants:

1. **Deterministic Verification Sovereignty**: Language legality, type/effect soundness, and safety guarantees are decided exclusively by deterministic static analysis, independent verification, and explicit human review. Non-deterministic heuristics or external LLM inference MUST NOT enter the compiler hot path or Trusted Computing Base (TCB).
2. **Minimal Orthogonal Surface (`Clean Spec v1.0`)**: The user-facing language surface remains anchored at the frozen zero-overload **21-keyword** LL(1) grammar (`17` global + `2` contextual + `2` loop-domain keywords; zero `@`, `;`, `/* */`, `?.`, `usize`, `unsafe`, or `rustc` on the primary compilation path).
3. **Zero-Dependency Independent TCB (`tcb_island`)**: The independent TCB (`crates/gift-tcb-core/` `<= 2,000 SLOC`, `crates/gift-verdict-mux/` `<= 220 SLOC`, `bin/gift-verifier/` `<= 400 SLOC`, and 12 `#![no_std]` microkernels in `tcb/gift-mk-*` `<= 450 SLOC` each) MUST maintain **zero external crate dependencies**, `#![forbid(unsafe_code)]`, and complete reachability isolation from all 12 non-TCB compiler/runtime crates.
4. **Mechanized Formal Soundness**: Formal proofs in [`proofs/`](./proofs/README.md) MUST maintain `0 sorry`, `0 admit`, `0 custom axiom`, and acyclic domain structure as audited by [`proofs/lean4/Audit/AxiomCheck.lean`](./proofs/lean4/Audit/AxiomCheck.lean).
5. **Engineering Honesty**: Public claims MUST distinguish verified implementations, frozen specifications, decidability limits, and open gaps (`OPEN_GAPS.md`, `PROJECT_STATUS.md`).

## 3. Community Roles

### 3.1 Community Participants

Anyone who uses Gift, files issues, participates in discussions, reviews proposals, or attends community events is a Community Participant. All participants MUST adhere to [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md).

### 3.2 Contributors

Contributors submit pull requests, bug reports, tests, Lean 4 proofs, documentation improvements, or RFCs in accordance with [`CONTRIBUTING.md`](./CONTRIBUTING.md). Contributors have no standing administrative permissions but may participate in all public design and RFC reviews.

### 3.3 Reviewers

Reviewers are regular contributors recognized by Maintainers for domain expertise in one or more subsystems (Compiler, Formal Proofs, Security / TCB, Runtime / Ops, Docs & Specs). Reviewers triage issues, provide technical reviews on pull requests and RFCs, and help verify compliance with static and formal gates.

### 3.4 Maintainers

Maintainers (`@gift-lang/maintainers`) are the stewards of the repository and hold merge, release, and governance voting authority. Maintainers are responsible for:

- Reviewing and approving pull requests across covered paths in [`.github/CODEOWNERS`](./.github/CODEOWNERS) and [`MAINTAINERS.md`](./MAINTAINERS.md).
- Shepherding RFCs, initiating Final Comment Periods (FCPs), and recording formal dispositions.
- Enforcing stability guarantees ([`STABILITY.md`](./STABILITY.md)), security boundaries ([`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json)), and static/formal CI gates.
- Coordinating private security advisories under [`SECURITY.md`](./SECURITY.md) and enforcing [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md).

### 3.5 Bootstrap Phase and Future Working Groups

During the pre-`1.0.0` (`v0.2.x`) baseline, `@gift-lang/maintainers` operates as a single unified steering and subsystem-maintenance team. As contributor diversity grows toward `v1.0.0`, Maintainers MAY charter dedicated Working Groups or Sub-Teams (Language, Compiler, Formal Proofs, Security/TCB, Tooling) by consensus, delegating subsystem review authority while retaining cross-cutting constitutional oversight.

## 4. Decision-Making Process

Gift uses a tiered, consensus-seeking model modeled after Rust and CNCF project governance:

### 4.1 Routine Technical Changes

Bug fixes, test additions, documentation updates, internal refactorings that preserve semantics, and non-breaking improvements to experimental tooling are decided by **lazy consensus** among relevant subsystem reviewers and require:

1. Approval from at least one member of `@gift-lang/maintainers` (and a second review for changes touching core compiler semantics or proofs whenever two or more maintainers are active).
2. Passing all Star-11 constitutional gates (`python3 scripts/verify_v02_world_standard.py`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`).
3. Cross-layer closure across code, tests, and documentation.

### 4.2 Substantive Language, TCB, Proof, and Architecture Changes

Changes that alter the 21-keyword grammar, modify `tcb_island` bounds or `BOUNDARY_MANIFEST.json`, change Lean 4 soundness obligations, alter frozen surfaces in [`STABILITY.md`](./STABILITY.md), or introduce new public wire/ABI contracts (`GFC3-v1`, `GFABI1`, `GFTREC01`) MUST follow the RFC process in [`rfcs/README.md`](./rfcs/README.md):

1. A complete RFC proposal is opened using [`rfcs/0000-template.md`](./rfcs/0000-template.md).
2. Once technical review converges, a Maintainer initiates a **10-calendar-day Final Comment Period (FCP)** announcing the proposed disposition (merge, close, or postpone).
3. Any unresolved, technically substantiated objection raised during FCP pauses the disposition until addressed.
4. Acceptance requires consensus of `@gift-lang/maintainers` (with no unresolved formal veto) and, upon merge, results in a corresponding normative ADR under [`docs/adr/README.md`](./docs/adr/README.md) when specifications are updated.

### 4.3 Constitutional Floor (Non-Waivable Invariants)

Routine pull requests and standard lazy consensus MUST NOT:

- Bypass or remove `#![forbid(unsafe_code)]` in active workspace crates.
- Introduce external crate dependencies into the 27-crate workspace or violate `tcb_island` DAG isolation (`scripts/check_star11_dag.py`) or SLOC ceilings (`scripts/check_tcb_sloc.py`).
- Introduce `sorry`, `admit`, or custom axioms in `proofs/lean4/`.
- Weaken the four-tier evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`) or permit proof laundering.
- Collapse Zone A/B/C isolation or bypass independent `GFC3-v1` verification (`crates/gift-tcb-core/`, `tcb/gift-mk-*`, `bin/gift-verifier/`).

Any proposal seeking to modify these constitutional invariants requires a formal RFC, a minimum **14-calendar-day FCP**, and **unanimous approval** of all active Maintainers.

### 4.4 Voting and Escalation

When consensus cannot be reached after good-faith technical discussion, any Maintainer may call a formal vote:

- **Quorum**: At least two-thirds (2/3) of active Maintainers must participate (abstain or vote).
- **Threshold**: Standard governance and RFC escalations pass with a **two-thirds (2/3) supermajority** of votes cast (excluding abstentions), except for Constitutional Floor changes (§4.3), which require unanimity.
- **Record**: Votes and written rationales MUST be recorded publicly on the relevant RFC, issue, or pull request (except for confidential security or Code of Conduct matters).

## 5. Maintainer Lifecycle

### 5.1 Nomination and Onboarding

Any active Maintainer may nominate a contributor for Maintainer status based on sustained, high-quality contributions across code, formal proofs, specifications, or community reviews. Nomination requires:

1. Written endorsement summarizing the nominee's technical track record and subsystem focus.
2. Approval by two-thirds (2/3) supermajority of active Maintainers with no unresolved conduct or security concerns.
3. Written acceptance by the nominee, followed by an update to [`MAINTAINERS.md`](./MAINTAINERS.md) and [`.github/CODEOWNERS`](./.github/CODEOWNERS).

### 5.2 Voluntary Stepping Down and Emeritus Status

A Maintainer may step down at any time by notifying `@gift-lang/maintainers`. Maintainers who step down in good standing may be listed as **Emeritus** in recognition of their past service and have repository write permissions removed while retaining community voice.

### 5.3 Inactivity

If a Maintainer has had no visible project activity (commits, reviews, RFC participation, or security/governance duties) for **6 consecutive months**, remaining Maintainers will attempt private contact. If there is no response within 30 days, or if the Maintainer confirms they cannot remain active, they transition to Emeritus status to keep quorum and security permissions accurate. An Emeritus Maintainer may request reinstatement by simple consensus of active Maintainers.

### 5.4 Removal

A Maintainer may be removed for serious violations of [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md), willful breach of private vulnerability disclosure in [`SECURITY.md`](./SECURITY.md), or sustained actions contrary to the project's technical integrity. Removal requires a two-thirds (2/3) supermajority vote of all other active Maintainers.

## 6. Executable Truth & Repository Hygiene

All repository knowledge is anchored to the **Dual-Core Executable Truth** (the **27-crate Star-11 Rust 2024 workspace** in [`Cargo.toml`](./Cargo.toml) and the Lean 4 proof suite in [`proofs/lean4/Gift.lean`](./proofs/lean4/Gift.lean)):

1. **Executability Supremacy**: Machine-checked artifacts (Rust 2024 workspace, Lean 4 proof kernel, `BOUNDARY_MANIFEST.json`, `scripts/verify_v02_world_standard.py`) arbitrate prose. Whenever prose diverges from executable truth, prose MUST be corrected to match.
2. **Zero-Loss Research Preservation**: Historical architecture research papers (`docs/architecture/*`) and ADRs (`docs/adr/*`) are preserved in-repo with zero knowledge loss while active root/index documents accurately reflect the current `v0.2.0` implementation.
3. **Mechanical Verification Ratchets**: Every PR MUST pass `scripts/check_star11_dag.py`, `scripts/check_tcb_sloc.py`, `scripts/check_no_legacy_syntax.py`, `scripts/verify_v02_world_standard.py`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.

## 7. Security, Conduct, and Brand Authority

- **Security**: Vulnerability intake, embargo coordination, and advisory publication follow [`SECURITY.md`](./SECURITY.md). Security advisories MAY be developed privately prior to public disclosure.
- **Code of Conduct**: Enforcement follows [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md). Maintainers recuse themselves from any conduct matter in which they have a direct conflict of interest.
- **Trademarks**: Use of the Gift name, `giftc` mark, and official logos is governed by [`TRADEMARK.md`](./TRADEMARK.md).

## 8. Amendments

Amendments to this charter MUST be proposed via pull request or RFC, undergo a minimum **14-calendar-day public comment period**, and receive approval by a **two-thirds (2/3) supermajority** of active Maintainers.
