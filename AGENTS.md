# Gift Monorepo Agent Operating Index

This repository ships **6 orthogonal, executable Agent Skills** under `.agents/skills/`. Each skill follows progressive disclosure (`SKILL.md` < 250 lines + deterministic `scripts/` + on-demand `references/` + `assets/` templates) with explicit negative boundaries (`Do NOT use when...`).

| # | Skill | Domain & Trigger Boundary | Executable Script |
| :-: | :--- | :--- | :--- |
| 1 | [`gift-author`](.agents/skills/gift-author/SKILL.md) | Authoring/debugging `.gift` programs (`ADR-072`/`ADR-074` P-1 `22 keywords`, `TRAP-1..7`), `std/*.gift`, and `tests/ui/` fixtures | `.agents/skills/gift-author/scripts/check_gift_surface.py` |
| 2 | [`gift-compiler-tcb`](.agents/skills/gift-compiler-tcb/SKILL.md) | Modifying/auditing 11-crate Rust compiler (`11/11` zero-panic crates), Wall 2 (`{syn, sha2}` pure SHA-256), VM, `GFC1 v2` (22 opcodes) / `GFTSPAN2` wire formats, CLI & LSP | `.agents/skills/gift-compiler-tcb/scripts/audit_rust_tcb.py` |
| 3 | [`gift-formal-proofs`](.agents/skills/gift-formal-proofs/SKILL.md) | Authoring/auditing Lean 4 proofs (`69` leaf modules incl. `proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean`, `0 sorry`, `0 custom axiom`), 7-domain DAG & honest boundaries (`TRUST_BOUNDARY.md`, `OPEN_GAPS.md`) | `.agents/skills/gift-formal-proofs/scripts/audit_lean_quality.py` |
| 4 | [`gift-polyglot-migration`](.agents/skills/gift-polyglot-migration/SKILL.md) | Lifting & reconciling external Rust/Go/TS/Python/C repos (`lift-repo`/`sync-upstream`) | `.agents/skills/gift-polyglot-migration/scripts/triage_lift_holes.py` |
| 5 | [`gift-ssot-docs`](.agents/skills/gift-ssot-docs/SKILL.md) | Maintaining Thin 3-View 12-domain SSOT (`docs/DOMAIN_OWNERSHIP.toml`), ADRs, RFCs & single machine schemas (`docs/spec/ref/diagnostics.json`) | `.agents/skills/gift-ssot-docs/scripts/sync_and_verify_ssot.py` |
| 6 | [`gift-release-audit`](.agents/skills/gift-release-audit/SKILL.md) | Pre-release verification (`29/29` SSOT checks), supply-chain/SPDX audit & dual ZIP packaging | `.agents/skills/gift-release-audit/scripts/preflight_and_package.py` |

## Canonical Truth Anchors (Zero-Hallucination Context)

- **Domain Ownership**: [`docs/DOMAIN_OWNERSHIP.toml`](docs/DOMAIN_OWNERSHIP.toml) (Thin 3-View 12-domain sovereignty; no duplicate bilingual mirrors).
- **Trust Boundary & Open Gaps**: [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md) and [`OPEN_GAPS.md`](OPEN_GAPS.md) are the sole authoritative records for TCB scope and unclosed gaps.
- **Sole Diagnostic Registry**: [`docs/spec/ref/diagnostics.json`](docs/spec/ref/diagnostics.json) (all retired split diagnostic JSONs and bilingual mirror files are removed and must never be referenced or recreated).
- **Frozen Architecture Locks**:
  - **Surface Syntax**: `ADR-072` & `ADR-074` — P-1 `22 keywords` (`16 + 4 + 2`) and `TRAP-1..7` rejected pseudo-elegance traps.
  - **Wall 2 TCB**: strictly `{syn, sha2}` (pure SHA-256); zero arbitrary LOC caps.
  - **Wire Contracts**: `GFC1 v2` (22 proof opcodes) and `GFTSPAN2`.
  - **Stack Bound**: target-derived `<= target.thread_stack_bytes / 4` configured via `gift.toml [limits.core_m0]` (no hardcoded global stack ceiling).
  - **10-Pillar Baseline**: `11/11` zero-panic crates, `WS-39 = 0/0` timeless naming hygiene, `100%` feature-gated `fuzzers`/`diagrams`/`experimental-passes`, Lean 4 `69` leaf modules (incl. `proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean` — `Target-Language-Derived Quotient & Zero-Conditional-Entropy Syntax Optimality`, `0 sorry`, `0 custom axiom`), and `29/29` SSOT checks (incl. **Check 29** Dependency Governance & 100% Workspace Inheritance across 27 latest stable deps).

## Code Layout, Naming & 10-Pillar Engineering Constitution

Authoritative rules: [`docs/architecture/ARCHITECTURE_STANDARD.md`](docs/architecture/ARCHITECTURE_STANDARD.md) (Sections 13–14) and [`docs/DOMAIN_OWNERSHIP.toml`](docs/DOMAIN_OWNERSHIP.toml) (`[code_layout]`).

- **No Arbitrary LOC Splitting**: Never split Rust files by arbitrary LOC caps; split ONLY along Parnas orthogonal change axes, trust boundaries, or prod-vs-test boundaries.
- **Trust-Boundary & Feature-Gate Placement**: `100%` feature-gated `fuzzers`, `diagrams`, and `experimental-passes`; core compiler modules MUST NOT import optional feature-gated domains.
- **Directory Fan-Out, Naming & Test Isolation**: Keep flat domain directories `<= 16` direct `.rs` files (use cohesive sub-domains), keep `*_tests.rs` out of flat production directories, enforce `WS-39 = 0/0` timeless semantic naming, and uphold WS-43 conformance discipline (zero junk/theatrical tests).
- **Automated Gate**: Verified automatically by [`scripts/check_ssot.py`](scripts/check_ssot.py) **`29/29`** checks (including **Check 27** Code Layout/Naming, **Check 28** WS-43/Conformance & **Check 29** Dependency Governance & 100% Workspace Inheritance across 27 latest stable deps).

## Single Verification Entrypoints

Use the unified `just` entrypoints (`PYTHONDONTWRITEBYTECODE=1` whenever invoking Python helpers directly):

```bash
just check    # Fast static SSOT (29/29), surface & hygiene checks
just verify   # Full repository verification pipeline
```
