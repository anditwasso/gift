# Gift Monorepo Agent Operating Index

This repository ships **6 orthogonal, executable Agent Skills** under `.agents/skills/`. Each skill follows progressive disclosure (`SKILL.md` < 250 lines + deterministic `scripts/` + on-demand `references/` + `assets/` templates) with explicit negative boundaries (`Do NOT use when...`).

| # | Skill | Domain & Trigger Boundary | Executable Script |
| :-: | :--- | :--- | :--- |
| 1 | [`gift-author`](.agents/skills/gift-author/SKILL.md) | Authoring/debugging `.gift` programs, `std/*.gift`, and `tests/ui/` fixtures | `.agents/skills/gift-author/scripts/check_gift_surface.py` |
| 2 | [`gift-compiler-tcb`](.agents/skills/gift-compiler-tcb/SKILL.md) | Modifying/auditing 11-crate Rust compiler, Wall 2, VM, Wire formats, CLI & LSP | `.agents/skills/gift-compiler-tcb/scripts/audit_rust_tcb.py` |
| 3 | [`gift-formal-proofs`](.agents/skills/gift-formal-proofs/SKILL.md) | Authoring/auditing Lean 4 proofs, 7-domain DAG & honest boundaries | `.agents/skills/gift-formal-proofs/scripts/audit_lean_quality.py` |
| 4 | [`gift-polyglot-migration`](.agents/skills/gift-polyglot-migration/SKILL.md) | Lifting & reconciling external Rust/Go/TS/Python/C repos (`lift-repo`/`sync-upstream`) | `.agents/skills/gift-polyglot-migration/scripts/triage_lift_holes.py` |
| 5 | [`gift-ssot-docs`](.agents/skills/gift-ssot-docs/SKILL.md) | Maintaining 4-layer SSOT specs, ADRs, RFCs, machine schemas & bilingual docs | `.agents/skills/gift-ssot-docs/scripts/sync_and_verify_ssot.py` |
| 6 | [`gift-release-audit`](.agents/skills/gift-release-audit/SKILL.md) | Pre-release verification, supply-chain/SPDX audit & dual ZIP packaging | `.agents/skills/gift-release-audit/scripts/preflight_and_package.py` |

## Single Preflight Entrypoint

Always run with `PYTHONDONTWRITEBYTECODE=1` to keep `scripts/__pycache__` clean:

```bash
PYTHONDONTWRITEBYTECODE=1 python3 scripts/gen_ssot_projections.py
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py --all
```
