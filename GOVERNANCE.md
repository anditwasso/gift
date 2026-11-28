# Gift Project Governance

This charter is the **sole authoritative governance document** (`governance_compliance` domain in [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml)) for the Gift project (`https://github.com/gift-lang/gift`). It unifies open-source community stewardship, decision-making procedures, maintainer lifecycle, and internal repository/documentation sovereignty under a single authority. The key words **MUST**, **MUST NOT**, **SHOULD**, and **MAY** in this document are to be interpreted as described in RFC 2119 and RFC 8174.

## 1. Scope and Unified Governance Authority

This document governs both **community stewardship** (decision authority, consensus, RFCs, maintainer lifecycle, security/conduct escalation) and **repository engineering and documentation sovereignty** (the Thin 3-View information architecture, 12-domain single-sovereignty rules, anti-entropy mechanical ratchets, change closure, and CI/release discipline). It supersedes the historical split between root `GOVERNANCE.md` and `docs/GOVERNANCE.md` and eliminates the conflicting `Layer 0–3` vs. `Layer 1–4` numbering schemes.

Companion governance and operational pointers:

- [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml) — Machine-readable **12-domain single-sovereignty registry** binding every normative domain to its canonical file and machine-readable SSOTs.
- [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md) — Thin compatibility redirect pointer (`thin_view`) retained for existing `docs/` links and static checks; it carries no independent normative authority.
- [`MAINTAINERS.md`](./MAINTAINERS.md) — Current subsystem ownership mapping and code-review escalation aligned with [`.github/CODEOWNERS`](./.github/CODEOWNERS).
- [`STABILITY.md`](./STABILITY.md) — Semantic Versioning 2.0.0 guarantees, frozen vs. experimental surfaces at `v0.1.0`, and post-`1.0.0` edition evolution rules.
- [`rfcs/README.md`](./rfcs/README.md) — Community Request for Comments (RFC) process for substantial language, compiler, TCB, and formal-verification changes.
- [`TRADEMARK.md`](./TRADEMARK.md) — Trademark and brand usage policy.

Source code and executable artifacts (including machine-readable normative reference assets under `docs/spec/ref/**`) are licensed under MPL-2.0 ([`LICENSE`](./LICENSE)); documentation and prose specifications are licensed under CC-BY-4.0, as mapped in [`REUSE.toml`](./REUSE.toml) and summarized in [`NOTICE`](./NOTICE).

## 2. Guiding Technical Principles

Governance decisions MUST uphold the project's foundational engineering invariants:

1. **Deterministic Verification Sovereignty**: Language legality, type/effect soundness, and safety guarantees are decided exclusively by deterministic static analysis, independent verification, and explicit human review. Non-deterministic heuristics or external LLM inference MUST NOT enter the compiler hot path or Trusted Computing Base (TCB).
2. **Minimal Orthogonal Surface (`P-1`)**: The user-facing language surface remains anchored at the frozen zero-overload 22-keyword LL(1) grammar (`16` global + `4` contextual + `2` loop-domain keywords; zero `;`, `?.`, `@`, `/*`) defined in [`docs/spec/ref/tokens.json`](./docs/spec/ref/tokens.json) and [`docs/spec/ref/grammar.ebnf`](./docs/spec/ref/grammar.ebnf).
3. **Minimal Independent TCB**: The Wall 2 verifier (`crates/gift-verifier/`) MUST remain dependency-minimal (2 direct dependencies `{syn, sha2}`, SHA-256 only, zero LOC cap), `#![forbid(unsafe_code)]` MUST hold across all active workspace crates, and the four-tier evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`) MUST prevent proof laundering.
4. **Mechanized Formal Soundness**: Formal proofs in [`proofs/`](./proofs/README.md) MUST maintain `0 sorry`, `0 admit`, `0 custom axiom`, and 7-domain DAG acyclicity as audited by [`proofs/lean4/Audit/AxiomCheck.lean`](./proofs/lean4/Audit/AxiomCheck.lean).
5. **Engineering Honesty**: Public claims MUST distinguish verified implementations, frozen specifications, decidability limits, and open gaps.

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
- Enforcing stability guarantees ([`STABILITY.md`](./STABILITY.md)), security boundaries ([`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json)), documentation sovereignty ([`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml)), and static/formal CI gates.
- Coordinating private security advisories under [`.github/SECURITY.md`](./.github/SECURITY.md) and enforcing [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md).

### 3.5 Bootstrap Phase and Future Working Groups

During the pre-`1.0.0` (`v0.1.x`) baseline, `@gift-lang/maintainers` operates as a single unified steering and subsystem-maintenance team. As contributor diversity grows toward `v1.0.0`, Maintainers MAY charter dedicated Working Groups or Sub-Teams (for example: Language, Compiler, Formal Proofs, Security/TCB, and Tooling) by consensus, delegating subsystem review authority while retaining cross-cutting constitutional oversight.

## 4. Decision-Making Process

Gift uses a tiered, consensus-seeking model modeled after Rust and CNCF project governance:

### 4.1 Routine Technical Changes

Bug fixes, test additions, documentation updates, internal refactorings that preserve semantics, and non-breaking improvements to experimental tooling are decided by **lazy consensus** among relevant subsystem reviewers and require:

1. Approval from at least one member of `@gift-lang/maintainers` (and a second review for changes touching core compiler semantics or proofs whenever two or more maintainers are active).
2. Passing all 5 core static verification gates (`just gates`, or `just gates-all` for all 8 including the 3 legacy matrix/Pareto audits) and applicable Rust 2024 / Lean 4.36.0 checks defined in [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md).
3. Cross-layer change closure and Thin 3-View admission compliance per §6.

### 4.2 Substantive Language, TCB, Proof, and Architecture Changes

Changes that alter the P-1 keyword budget or LL(1) grammar, modify Wall 2 TCB bounds or `BOUNDARY_MANIFEST.json`, change Lean 4 soundness obligations, alter frozen surfaces in [`STABILITY.md`](./STABILITY.md), or introduce new public wire/ABI contracts MUST follow the RFC process in [`rfcs/README.md`](./rfcs/README.md):

1. A complete RFC proposal is opened using [`rfcs/0000-template.md`](./rfcs/0000-template.md).
2. Once technical review converges, a Maintainer initiates a **10-calendar-day Final Comment Period (FCP)** announcing the proposed disposition (merge, close, or postpone).
3. Any unresolved, technically substantiated objection raised during FCP pauses the disposition until addressed.
4. Acceptance requires consensus of `@gift-lang/maintainers` (with no unresolved formal veto) and, upon merge, results in a corresponding normative ADR under [`docs/adr/README.md`](./docs/adr/README.md) when specifications are updated.

### 4.3 Constitutional Floor (Non-Waivable Invariants)

Routine pull requests and standard lazy consensus MUST NOT:

- Bypass or remove `#![forbid(unsafe_code)]` in active workspace crates.
- Introduce `sorry`, `admit`, or custom axioms in `proofs/lean4/`.
- Weaken the four-tier evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`) or permit proof laundering.
- Collapse Zone A/B/C isolation or bypass Wall 2 independent verification (`crates/gift-verifier/`).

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

A Maintainer may be removed for serious violations of [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md), willful breach of private vulnerability disclosure in [`.github/SECURITY.md`](./.github/SECURITY.md), or sustained actions contrary to the project's technical integrity. Removal requires a two-thirds (2/3) supermajority vote of all other active Maintainers.

## 6. Thin 3-View Documentation Sovereignty and Admission Rules

To eliminate dual governance and historical `Layer 0–3` vs. `Layer 1–4` numbering drift, the repository enforces the **Dual-Core Truth + Thin 3-View + In-Repo Deterministic Projections + Anti-Entropy Mechanical Ratchets** information architecture registered in [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml) (`architecture_model = "thin-3-view"`, `single_monorepo_zero_loss = true`, `deletion_rules_allowed = false`).

### 6.1 Thin 3-View Tiers and 12-Domain Single Sovereignty

All repository knowledge is partitioned into three strictly ordered views anchored to the **Dual-Core Executable Truth** (the 11-crate Rust 2024 workspace in [`Cargo.toml`](./Cargo.toml) and the 7-domain Lean 4.36.0 proof suite in [`proofs/lean4/Gift.lean`](./proofs/lean4/Gift.lean)):

| View Tier | Normative | Scope & Representative Paths | Sovereignty & Change Rule |
| :--- | :---: | :--- | :--- |
| **`core`** | Yes | Exactly **12 authoritative domains** registered in [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml) (`constitution`, `lexer_syntax`, `semantics_modules`, `toolchain_client`, `wall2_rust0`, `formal_proofs`, `interop_supply_chain`, `system_architecture`, `compiler_pipeline`, `cli_reference`, `governance_compliance`, `decision_ledger`) and their bound machine-readable SSOTs (`Cargo.toml`, `docs/spec/ref/*`, `proofs/lean4/lakefile.toml`, `BOUNDARY_MANIFEST.json`, `REUSE.toml`, `deny.toml`). | `max_authoritative_domains = 12`. Machine-readable SSOTs arbitrate prose; each normative concept has exactly one canonical owner. |
| **`thin_view`** | No | Thin navigation indexes, Diátaxis Explanation/Tutorial/How-to guides, READMEs, theorem indexes, and AI entrypoints (`README.md`, `ARCHITECTURE.md`, `AGENTS.md`, `llms.txt`, `docs/README.md`, `docs/GOVERNANCE.md`, `docs/MASTER_STATUS_TABLE.md`, `docs/guides/*`, `proofs/THEOREM_INDEX.md`). | MUST link to `core` via relative paths; MUST NOT duplicate normative master tables, invent parallel authority tiers, or hardcode volatile counts. |
| **`in_repo_projection`** | No | Deterministic generated projections preserved in-repo (`docs/generated/` including all 24 SVGs, `contracts/`, `docs/.sync_lock.json`). | Read-only and regenerable via `giftc docs-sync`; MUST NOT be hand-edited or depended upon upstream by `core`. |

### 6.2 Three First-Principles Meta-Judgment Laws

Every documentation, architecture, and repository-organization decision MUST satisfy three first-principles meta-judgment laws:

1. **Executability Supremacy (Executable Truth over Prose)**: Machine-checked artifacts (Rust 2024 compiler/tests, Lean 4 proof kernel, `Cargo.toml`, EBNF/JSON schemas, `BOUNDARY_MANIFEST.json`) hold ultimate arbitration over prose. Whenever prose diverges from executable truth, prose MUST be corrected to match.
2. **Single Sovereignty & Zero-Duplication**: Every normative concept, frozen numeric ledger, and master table MUST belong to exactly one canonical owner among the 12 domains in [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml). All other files MUST reference that owner by relative link rather than duplicating tables or hardcoding volatile metrics.
3. **Deep Fusion over File Sprawl & Zero-Loss Preservation**: New design conclusions MUST be fused into the owning domain's canonical document rather than creating parallel or version-suffixed files. Superseded decisions and historical assets MUST be preserved in-repo (`docs/adr/superseded/`, `docs/archive/`, or thin redirect pointers) with zero knowledge loss.

### 6.3 Six Anti-Entropy Mechanical Ratchets

The following six mechanical ratchets are enforced offline and in CI via `python3 scripts/check_ssot.py` and `giftc docs-sync --verify-ssot .`:

1. **12-Domain Registry & Zero Duplicate Master Tables**: Normative ownership is capped at the 12 domains in [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml); duplicate `LLM-*` or `T-*` master tables outside their canonical owners are rejected (`check_ssot.py` Check 4).
2. **Pure ASCII Paths & Unversioned Naming Hygiene**: All active paths MUST be pure ASCII (`check_ssot.py` Check 9), free of versioned filename suffixes (such as `_V29` or `_v24`) and new versioned crates, with legacy codename `.rs` counts locked to a strictly non-increasing ratchet (`check_ssot.py` Checks 13, 15, 16).
3. **Zero Broken Links & Zero Unreachable Docs Orphans**: Every internal Markdown relative link MUST resolve (`check_ssot.py` Check 7) and every active `docs/**/*.md` file outside `docs/archive/` MUST be reachable from [`docs/README.md`](./docs/README.md) (`check_ssot.py` Check 14).
4. **Deterministic BLAKE3 Projection Freshness**: Derived projections (`docs/MASTER_STATUS_TABLE.md`, `llms.txt`, `docs/generated/`, `docs/.sync_lock.json`) MUST remain BLAKE3 hash-synchronized with upstream sources via `giftc docs-sync --verify-ssot .`.
5. **Structural, Traceability & Public-Prose Discipline**: Specs under `docs/spec/` MUST use sequential Arabic H2 headings (`## 1.`..`## N.`) ending with `## 知识图谱关联边` (`check_ssot.py` Check 3); active Rust sources MUST maintain 100% `@spec(...)` traceability (`check_ssot.py` Check 8); active files MUST contain zero local path leaks (`check_ssot.py` Check 5), zero banned promotional or colloquial terms (`check_ssot.py` Check 6), and zero stale crate-count or retired-crate claims (`check_ssot.py` Checks 1, 2).
6. **Cross-Layer Closure, Single-Writer Integration & CI Resource Discipline**:
   - **Cross-Layer Closure**: Code changes MUST update corresponding tests, specs/ADRs, and `docs/MASTER_STATUS_TABLE.md` in the same change set. Retiring any module requires 100% invariant absorption and zero active consumers prior to removal (per [`ADR-070`](./docs/adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)).
   - **Single-Writer Integration**: Broad audits and drafting MAY run in parallel, while all disk writes, static gate executions, and Conventional Commits atomic commits MUST be serialized by a single integrator.
   - **Language & Release Hygiene**: Specifications, ADRs, and engineering guides use formal Simplified Chinese; legal, compliance, and community governance charters remain in English. Default PR gates stay lightweight (formatting, `clippy -D warnings`, core tests, `check_ssot.py`), decoupling heavy fuzzing; constrained containers MUST use `CARGO_BUILD_JOBS=1` and `RUST_TEST_THREADS=1` with shared build caches and MSRV/low-resource profile guards (`check_ssot.py` Check 17). Release archives MUST NOT contain `target/` or untracked temporary files.

## 7. Security, Conduct, and Brand Authority

- **Security**: Vulnerability intake, embargo coordination, and advisory publication follow [`.github/SECURITY.md`](./.github/SECURITY.md). Security advisories MAY be developed privately prior to public disclosure.
- **Code of Conduct**: Enforcement follows [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md). Maintainers recuse themselves from any conduct matter in which they have a direct conflict of interest.
- **Trademarks**: Use of the Gift name, `giftc` mark, and official logos is governed by [`TRADEMARK.md`](./TRADEMARK.md).

## 8. Amendments

Amendments to this charter MUST be proposed via pull request or RFC, undergo a minimum **14-calendar-day public comment period**, and receive approval by a **two-thirds (2/3) supermajority** of active Maintainers.
