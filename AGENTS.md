# Gift Monorepo Agent Operating Index (`v0.2.0`)

This repository ships **6 orthogonal, executable Agent Skills** under `.agents/skills/`. Each skill follows progressive disclosure (`SKILL.md` < 250 lines + deterministic `scripts/` + on-demand `references/` + `assets/` templates) with explicit negative boundaries (`Do NOT use when...`).

| # | Skill | Domain & Trigger Boundary | Executable Script |
| :-: | :--- | :--- | :--- |
| 1 | [`gift-author`](.agents/skills/gift-author/SKILL.md) | Authoring/debugging `.gift` programs (21-word Clean Spec v1.0), **58 `std.*` modules**, **9 `compiler/zone_*/*.gift`** bootstrap files, and `tests/redteam/` fixtures | `.agents/skills/gift-author/scripts/check_gift_surface.py` |
| 2 | [`gift-compiler-tcb`](.agents/skills/gift-compiler-tcb/SKILL.md) | Modifying/auditing **27-crate Star-11** Rust 2024 workspace (`0` external deps, `27/27` `#![forbid(unsafe_code)]`), Wall 2 TCB (`gift-tcb-core` `1,695/2,000 SLOC`, 12 `#![no_std]` microkernels `<= 450 SLOC`, `gift-verdict-mux` `158/220 SLOC`, `bin/gift-verifier` `315/400 SLOC`), 0-`rustc` 6-lane Direct-IR + optional `giftc bindgen --lang rust`, `UpqVm`, `bin/{giftc,gift-verifier,gift-ops}` & `crates/gift-lsp` | `.agents/skills/gift-compiler-tcb/scripts/audit_rust_tcb.py` |
| 3 | [`gift-formal-proofs`](.agents/skills/gift-formal-proofs/SKILL.md) | Authoring/auditing Lean 4.36.0 proofs (**93 files**, **1,736 public theorems**, `0 sorry`, `0 admit`, `0 custom axiom`), axiom whitelist & honest boundaries (`TRUST_BOUNDARY.md`, `OPEN_GAPS.md`) | `.agents/skills/gift-formal-proofs/scripts/audit_lean_quality.py` |
| 4 | [`gift-polyglot-migration`](.agents/skills/gift-polyglot-migration/SKILL.md) | Interop bindings (`giftc bindgen --lang rust`) and lifting/reconciling external repos | `.agents/skills/gift-polyglot-migration/scripts/triage_lift_holes.py` |
| 5 | [`gift-ssot-docs`](.agents/skills/gift-ssot-docs/SKILL.md) | Maintaining Thin 3-View 12-domain SSOT (`docs/DOMAIN_OWNERSHIP.toml`), `BOUNDARY_MANIFEST.json`, ADRs, Clean Spec v1.0 & `llms.txt` | `.agents/skills/gift-ssot-docs/scripts/sync_and_verify_ssot.py` |
| 6 | [`gift-release-audit`](.agents/skills/gift-release-audit/SKILL.md) | Pre-release verification (`just wave0-gate`), `bin/gift-ops` SBOM/DDC supply-chain audit & release packaging | `.agents/skills/gift-release-audit/scripts/preflight_and_package.py` |

## Canonical Truth Anchors (Zero-Hallucination Context)

- **Workspace & Boundary Manifest**: [`Cargo.toml`](Cargo.toml) and [`BOUNDARY_MANIFEST.json`](BOUNDARY_MANIFEST.json) define the exact **27-crate Star-11** topology: 11 `crates/gift-*`, 12 `tcb/gift-mk-*`, `tcb/gift-verdict-mux`, and 3 `bin/{giftc,gift-verifier,gift-ops}` with **0 external crate dependencies** and **`27/27` `#![forbid(unsafe_code)]`**.
- **Domain Ownership**: [`docs/DOMAIN_OWNERSHIP.toml`](docs/DOMAIN_OWNERSHIP.toml) (Thin 3-View 12-domain sovereignty; no duplicate bilingual mirrors).
- **Trust Boundary & Open Gaps**: [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md) and [`OPEN_GAPS.md`](OPEN_GAPS.md) are the sole authoritative records for Wall 2 TCB scope and unclosed `v0.3 -> v1.0` gaps.
- **Frozen `v0.2.0` Architecture Locks**:
  - **Language & Spec**: 21-word Clean Spec v1.0 (`spec/machine/check_clean_spec.py`), `128-bit` `UpqNode` IR (`101` opcodes), **58 `std.*` modules**, **9 `compiler/zone_*/*.gift`** bootstrap files, and **64/64 Red-Team vectors**.
  - **Codegen Pipeline**: **0-`rustc` primary 6-lane Direct-IR** (Linux ELF64, Windows PE32+ `.exe`, Wasm-Det, RV64, A64, SPIR-V) in `crates/gift-codegen`, plus optional `giftc bindgen --lang rust` Rust 2024 interop.
  - **Wall 2 TCB Hard Budgets**: `crates/gift-tcb-core` (`1,695 / 2,000 SLOC`, `#![no_std]`, `#![forbid(unsafe_code)]`, `0` deps), `tcb/gift-verdict-mux` (`158 / 220 SLOC`, `#![no_std]`), `bin/gift-verifier` (`315 / 400 SLOC`), and 12 `#![no_std]` microkernels (`tcb/gift-mk-*`, `<= 450 SLOC` each). Zero dependency paths from Wall 1 (`bin/giftc`, `bin/gift-ops`, `crates/gift-ir`..`crates/gift-ops-core`) to the TCB island.
  - **Formal Proofs**: **93 Lean 4.36.0 files**, **1,736 public theorems**, `0 sorry`, `0 admit`, `0 custom axiom` (`proofs/lean4/Audit/AxiomCheck.lean`).

## Engineering & Star-11 Discipline

- **Zero External Dependencies**: Never add third-party crates to root `Cargo.toml` or any of the 27 member crates.
- **Strict TCB Isolation & SLOC Caps**: Enforced by [`scripts/check_star11_dag.py`](scripts/check_star11_dag.py) and [`scripts/check_tcb_sloc.py`](scripts/check_tcb_sloc.py). Never introduce lateral dependencies among `gift-mem`, `gift-effect`, and `gift-verify`, or any edge from Wall 1 to `gift-tcb-core`/`tcb/*`.
- **Clean Spec & Red-Team Integrity**: Enforced by [`spec/machine/check_clean_spec.py`](spec/machine/check_clean_spec.py) and `tests/redteam/manifest_check.rs` (`64/64` vectors).

## Single Verification Entrypoints

Use the unified `just` entrypoints (`PYTHONDONTWRITEBYTECODE=1` whenever invoking Python helpers directly):

```bash
just wave0-gate   # Full mechanical gate suite (check, clippy, test, dag, sloc, spec-check, proofs)
just dag          # Star-11 27-crate DAG, TCB isolation, 0-ext-dep, #![forbid(unsafe_code)]/#![no_std]
just sloc         # Wall 2 TCB hard SLOC ceilings
just spec-check   # 21-word Clean Spec v1.0 + 64/64 Red-Team vector consistency
just proofs       # 93 Lean 4.36.0 files (1,736 public theorems, 0 sorry)
```
