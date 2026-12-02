> **Language**: **English** | [简体中文](docs/i18n/zh-CN/GOVERNANCE.md)

# Gift Project Governance

This charter is the sole authoritative governance document for Gift. The project's private repository is [sec-platform/gift](https://github.com/sec-platform/gift). It governs project stewardship, decision-making, maintainer lifecycle, and repository ownership. The key words **MUST**, **MUST NOT**, **SHOULD**, and **MAY** are used as defined in RFC 2119 and RFC 8174.

## 1. Scope and Unified Governance Authority

This document governs both **community stewardship** (decision authority, consensus, RFCs, maintainer lifecycle, security/conduct escalation) and **repository engineering and documentation sovereignty** across the **27-crate acyclic workspace**.

Companion governance and operational pointers:

- [`docs/governance/DOCS_ARCHITECTURE.md`](docs/governance/DOCS_ARCHITECTURE.md) & [`docs/ARCHITECTURE.toml`](docs/ARCHITECTURE.toml) — Five-plane documentation standard and single-owner registry.
- [`docs/governance/WORLD_STANDARD_ENGINEERING_RULES.md`](docs/governance/WORLD_STANDARD_ENGINEERING_RULES.md) & [`docs/governance/REPOSITORY_HYGIENE.md`](docs/governance/REPOSITORY_HYGIENE.md) — Engineering quality gates and release hygiene procedures.
- [`docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md) & [`docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md`](docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md) — Documentation tone discipline and Wall 1 / Wall 2 test-code physical separation rules.
- [`docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) — Dual-Axis MECE concept boundary constitution across specifications, IR, runtime, and documentation.
- [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md) & [`docs/reference/SECURITY_AND_THREAT_MODEL.md`](docs/reference/SECURITY_AND_THREAT_MODEL.md) — Wall 1 / Wall 2 trust boundary, 6-layer runtime stack, Dual Taint Lattice, and threat model reference.
- [`MAINTAINERS.md`](MAINTAINERS.md) — Current subsystem ownership mapping and code-review escalation aligned with [`.github/CODEOWNERS`](.github/CODEOWNERS).
- [`STABILITY.md`](STABILITY.md) — Semantic Versioning 2.0.0 guarantees, stability classifications for the current workspace, and post-`1.0.0` edition evolution rules.
- [`SECURITY.md`](SECURITY.md) — Private vulnerability disclosure and TCB security response policy.
- [`rfcs/README.md`](rfcs/README.md) — Community Request for Comments (RFC) process for substantial language, compiler, TCB, and formal-verification changes.
- [`TRADEMARK.md`](TRADEMARK.md) — Trademark and brand usage policy.

Code and executable artifacts use MPL-2.0. Documentation and prose specifications use CC-BY-4.0. See [REUSE.toml](REUSE.toml) for path-specific terms and [NOTICE](NOTICE) for notices.

## 2. Guiding Technical Principles

Governance decisions MUST uphold the project's foundational engineering invariants:

1. **Deterministic Verification Sovereignty**: Language legality, type/effect soundness, and safety guarantees are decided exclusively by deterministic static analysis, independent verification, and explicit human review. Non-deterministic heuristics or external LLM inference MUST NOT enter the compiler hot path or Trusted Computing Base (TCB).
2. **Minimal Orthogonal Surface (`Clean Spec v1.0`)**: The user-facing language surface remains anchored at the frozen zero-overload **21-keyword** LL(1) grammar (`17` global + `2` contextual + `2` loop-domain keywords; zero `@`, `;`, `/* */`, `?.`, `usize`, `unsafe`, or `rustc` on the primary compilation path).
3. **Zero-Dependency Independent TCB (`tcb_island`)**: The independent TCB (`crates/gift-tcb-core/`, `tcb/gift-verdict-mux/`, `bin/gift-verifier/`, and 12 `#![no_std]` microkernels in `tcb/gift-mk-*`) MUST enforce Wall-2 hard security invariants (**zero** external crate dependencies, `#![no_std]` across all 14 library crates, `#![forbid(unsafe_code)]`, **zero** inline `#[cfg(test)]` code in `src/`, and complete reachability isolation from all 12 non-TCB compiler/runtime crates; zero arbitrary LOC/SLOC caps).
4. **Mechanized Formal Soundness**: Formal proofs in [`proofs/README.md`](proofs/README.md) MUST maintain `0 sorry`, `0 admit`, `0 custom axiom`, and acyclic domain structure as audited by [`proofs/lean4/Audit/AxiomCheck.lean`](proofs/lean4/Audit/AxiomCheck.lean).
5. **Dual-Axis MECE & Engineering Honesty**: Specifications and code MUST preserve pairwise-disjoint ownership and fail-closed internal boundaries ([`RFC-005`](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)), and public claims MUST distinguish verified implementations, frozen specifications, unified `T0`–`T3` proof tiers, decidability limits, and open gaps ([`OPEN_GAPS.md`](OPEN_GAPS.md), [`PROJECT_STATUS.md`](PROJECT_STATUS.md)).

## 3. Community Roles

### 3.1 Community Participants

Anyone who uses Gift, files issues, participates in discussions, reviews proposals, or attends community events is a Community Participant. All participants MUST adhere to [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md).

### 3.2 Contributors

Contributors submit pull requests, bug reports, tests, Lean 4 proofs, documentation improvements, or RFCs in accordance with [`CONTRIBUTING.md`](CONTRIBUTING.md). Contributors have no standing administrative permissions but may participate in all public design and RFC reviews.

### 3.3 Reviewers

Reviewers are regular contributors recognized by Maintainers for domain expertise in one or more subsystems (Compiler, Formal Proofs, Security / TCB, Runtime / Ops, Docs & Specs). Reviewers triage issues, provide technical reviews on pull requests and RFCs, and help verify compliance with static and formal gates.

### 3.4 Maintainers

Maintainers are the stewards of the repository and hold merge, release, and governance voting authority. The current code owners are recorded in [CODEOWNERS](.github/CODEOWNERS). Maintainers are responsible for:

- Reviewing and approving pull requests across covered paths in [`.github/CODEOWNERS`](.github/CODEOWNERS) and [`MAINTAINERS.md`](MAINTAINERS.md).
- Shepherding RFCs, initiating Final Comment Periods (FCPs), and recording formal dispositions.
- Enforcing stability guarantees ([`STABILITY.md`](STABILITY.md)), security boundaries ([`BOUNDARY_MANIFEST.json`](BOUNDARY_MANIFEST.json), [`SECURITY_AND_THREAT_MODEL.md`](docs/reference/SECURITY_AND_THREAT_MODEL.md)), and static/formal CI gates.
- Coordinating private security advisories under [`SECURITY.md`](SECURITY.md) and enforcing [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md).

### 3.5 Bootstrap Phase and Future Working Groups

The project currently has one active maintainer. As the maintainer group grows, it MAY charter subsystem working groups by consensus while retaining cross-cutting constitutional oversight.

## 4. Decision-Making Process

Gift uses a tiered, consensus-seeking model modeled after Rust and CNCF project governance:

### 4.1 Routine Technical Changes

Bug fixes, test additions, documentation updates, internal refactorings that preserve semantics, and non-breaking improvements to experimental tooling are decided by **lazy consensus** among relevant subsystem reviewers and require:

1. Approval from at least one maintainer, with a second review for changes to core compiler semantics or proofs when at least two maintainers are active. A sole maintainer MUST record their review and exact-revision CI evidence in the pull request before merging. The record MUST identify any review that could not be independent.
2. Passing all constitutional workspace gates (`python -B scripts/verify_v02_world_standard.py`, `just docs-check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`).
3. Cross-layer closure across code, tests, and documentation ([documentation registry](docs/ARCHITECTURE.toml)).

### 4.2 Substantive Language, TCB, Proof, and Architecture Changes

Changes that alter the 21-keyword grammar, modify `tcb_island` bounds or `BOUNDARY_MANIFEST.json`, change Lean 4 soundness obligations, alter frozen surfaces in [`STABILITY.md`](STABILITY.md), or introduce new public wire/ABI contracts (`GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFABI1`) MUST follow the RFC process in [`rfcs/README.md`](rfcs/README.md):

1. A complete RFC proposal is opened using [`rfcs/0000-template.md`](rfcs/0000-template.md).
2. Once technical review converges, a Maintainer initiates a **10-calendar-day Final Comment Period (FCP)** announcing the proposed disposition (merge, close, or postpone).
3. Any unresolved, technically substantiated objection raised during FCP pauses the disposition until addressed.
4. Acceptance requires maintainer consensus (with no unresolved formal veto) and, upon merge, a corresponding normative ADR under [`docs/adr/README.md`](docs/adr/README.md) when specifications are updated.

### 4.3 Constitutional Floor (Non-Waivable Invariants)

Routine pull requests and standard lazy consensus MUST NOT:

- Bypass or remove `#![forbid(unsafe_code)]` in active workspace crates.
- Introduce external crate dependencies or inline `#[cfg(test)]` code into **Wall 2** `src/` (`crates/gift-tcb-core`, `tcb/`, `bin/gift-verifier`), introduce unreviewed external crates into Wall 1 outside explicit Cargo feature gates in `Cargo.toml`, or violate `tcb_island` DAG isolation (`scripts/check_star11_dag.py`) or Wall-2 hard security invariants (`scripts/check_tcb_sloc.py`: `0` external deps, `#![no_std]`, `#![forbid(unsafe_code)]`, `0` inline tests; zero arbitrary LOC/SLOC caps).
- Introduce `sorry`, `admit`, or custom axioms in `proofs/lean4/`.
- Weaken the three-tier evidence lattice (`Trust ⊑ Dst ⊑ Proven` in `crates/gift-tcb-core` & Clean Spec `06`) or permit proof laundering.
- Collapse Zone A/B/C isolation, Dual-Axis MECE concept boundaries ([`RFC-005`](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)), or independent `GFC3-v1` verification (`crates/gift-tcb-core/`, `tcb/gift-mk-*`, `bin/gift-verifier/`).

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
3. Written acceptance by the nominee, followed by an update to [`MAINTAINERS.md`](MAINTAINERS.md) and [`.github/CODEOWNERS`](.github/CODEOWNERS).

### 5.2 Voluntary Stepping Down and Emeritus Status

A Maintainer may step down at any time by notifying the other maintainers. Maintainers who step down in good standing may be listed as **Emeritus** in recognition of their past service and have repository write permissions removed while retaining community voice.

### 5.3 Inactivity

If a Maintainer has had no visible project activity (commits, reviews, RFC participation, or security/governance duties) for **6 consecutive months**, remaining Maintainers will attempt private contact. If there is no response within 30 days, or if the Maintainer confirms they cannot remain active, they transition to Emeritus status to keep quorum and security permissions accurate. An Emeritus Maintainer may request reinstatement by simple consensus of active Maintainers.

### 5.4 Removal

A Maintainer may be removed for serious violations of [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md), willful breach of private vulnerability disclosure in [`SECURITY.md`](SECURITY.md), or sustained actions contrary to the project's technical integrity. Removal requires a two-thirds (2/3) supermajority vote of all other active Maintainers.

## 6. Executable Truth & Repository Hygiene

All repository knowledge is anchored to the **Dual-Core Executable Truth** (the **27-crate acyclic Rust 2024 workspace** in [`Cargo.toml`](Cargo.toml) and the Lean 4 proof suite in [`proofs/lean4/Gift.lean`](proofs/lean4/Gift.lean)):

1. **Documentation authority**. [Clean Spec](spec/README.md) defines normative behavior. Cargo manifests, CLI implementations, the Lean project, and executable checks provide implementation evidence. Record gaps between specification and implementation in [OPEN_GAPS.md](OPEN_GAPS.md). The [documentation index](docs/README.md) describes the lifecycle of preserved records.
2. **Research and decision provenance.** Preserve exact source revisions and paths for retired material. Carry applicable decisions and unverified obligations forward under current owners. [Documentation architecture](docs/governance/DOCS_ARCHITECTURE.md) · [Git provenance](docs/archive/README.md)
3. **Mechanical Verification Ratchets**: Every PR MUST pass `scripts/check_star11_dag.py`, `scripts/check_tcb_sloc.py`, `spec/machine/check_clean_spec.py`, `scripts/check_documentation.py`, `scripts/verify_v02_world_standard.py`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.

### 6.1 Branches, Git tags, and releases

- `main` is the sole long-lived branch. Each remote topic branch MUST have a maintainer or an active pull request. Merge via pull request with exact-head CI evidence and resolve active review threads before merging. GitHub deletes merged topic branches automatically. Read the remote tip and all open PR head and base refs before deleting any other branch.
- Published version tags MUST retain their original object IDs. An `archive/*` tag MUST identify a preserved source tip and its reason for retention. Re-read the tag from the remote and check its target before deleting a branch that uniquely reaches that history. The [repository closeout record](docs/governance/REPOSITORY_HYGIENE.md) records the retained references.
- Use the [release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) for canonical release tags and assets. Keep an existing tag and its publication status distinct. GitHub must confirm immutability before publishing a draft.
- Keep the repository private. Account permissions, enabled workflows, and the active code scanning rule come from GitHub. The current plan limits mandatory branch protection and private scanning/attestation services. Report unavailable provider controls as unavailable and retain the evidence from repository checks.

### 6.2 Issues, reviews, and discussion

- Each open issue MUST describe one actionable Gift outcome and have an owner, current evidence or consumer, and observable acceptance criteria. Preserve superseded issues with a closure reason and evidence or a successor link. The existing issue forms collect the revision and observed problem.
- Keep previous PR conversations and author credit accessible to authorized readers. Use Checks for automation status and update the existing summary when a bot needs a comment. Use moderation only when a specific incident justifies it. Keep historical labels attached and remove unused labels only after checking their history and current consumers.
- Normalize verified historic author aliases through [`.mailmap`](.mailmap). Use the verified repository identity for new commits and preserve existing objects and bot attribution.

## 7. Security, Conduct, and Brand Authority

- **Security**: Vulnerability intake, embargo coordination, and advisory publication follow [`SECURITY.md`](SECURITY.md) and [`docs/reference/SECURITY_AND_THREAT_MODEL.md`](docs/reference/SECURITY_AND_THREAT_MODEL.md). Security advisories MAY be developed privately prior to public disclosure.
- **Code of Conduct**: Enforcement follows [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md). Maintainers recuse themselves from any conduct matter in which they have a direct conflict of interest.
- **Trademarks**: Use of the Gift name, `giftc` mark, and official logos is governed by [`TRADEMARK.md`](TRADEMARK.md).

### 7.1 Layered MECE Licensing & Contributor License Agreement (CLA)

Gift maintains a strict four-layer MECE open-source licensing boundary defined in [`REUSE.toml`](REUSE.toml), [`NOTICE`](NOTICE), and [`LICENSES/`](LICENSES/):

| Layer | Paths | License |
| :--- | :--- | :--- |
| **Core Compiler, Toolchain, Wall-2 TCB & Scripts** | `crates/*` (except `gift-runtime`), `tcb/*`, `bin/*`, `compiler/*`, `scripts/*`, `spec/machine/*` | **MPL-2.0** |
| **User-Artifact Layer** | `std/*`, `crates/gift-runtime/*`, `contracts/*`, `examples/*`, `benchmarks/*`, `playground/*`, and compiler-generated / ejected `rust0` outputs | **Apache-2.0 WITH LLVM-exception** |
| **Formal Proof Suite** | `proofs/lean4/*` | **Apache-2.0** |
| **Documentation & Normative Prose Specs** | `docs/*`, `spec/*.md`, `*.md` | **CC-BY-4.0** (embedded code snippets dual-available under **MIT-0** / **Apache-2.0**) |

Every Contributor MUST accept [`CLA.md`](CLA.md) (ICLA for individuals, CCLA for corporate entities) in addition to DCO `Signed-off-by:` trailers so the Project can maintain clean cross-layer license compliance, safety-critical qualification kits, and optional commercial dual-licensing.

## 8. Amendments

Amendments to this charter MUST be proposed via pull request or RFC, undergo a minimum **14-calendar-day public comment period**, and receive approval by a **two-thirds (2/3) supermajority** of active Maintainers.
