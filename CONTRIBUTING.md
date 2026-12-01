# Contributing to Gift

Thank you for contributing to Gift (`v0.2.0`). Before opening a pull request, please review [GOVERNANCE.md](GOVERNANCE.md), [STABILITY.md](STABILITY.md), and [.github/CODE_OF_CONDUCT.md](.github/CODE_OF_CONDUCT.md). To report a security vulnerability, **do not** open a public issue; follow [SECURITY.md](SECURITY.md) instead.

The [Rust toolchain](rust-toolchain.toml) and [Lean toolchain](proofs/lean4/lean-toolchain) are pinned in the repository.

---

## Hard Architectural Invariants (Star-11 DAG, Determinism & TCB Rules)

Pull requests are mechanically rejected by CI if they violate any of the following constitutional invariants:

1. **Star-11 Acyclic DAG (27 Crates — `scripts/check_star11_dag.py`)**:
   - **Strictly Acyclic**: The 27-crate workspace (`11` core crates in `crates/`, `13` Wall 2 TCB crates in `tcb/`, `3` CLI binaries in `bin/`) must contain `0` dependency cycles.
   - **TCB Root (`crates/gift-tcb-core`)**: Out-degree MUST remain `0` (zero workspace and zero external dependencies).
   - **TCB Microkernels (`tcb/gift-mk-*`)**: Each of the 12 microkernels may depend ONLY on `gift-tcb-core` (zero lateral microkernel-to-microkernel edges and zero non-TCB workspace dependencies).
   - **Layer-2 Orthogonality**: `gift-mem`, `gift-effect`, and `gift-verify` MUST maintain `0` lateral dependencies (direct or transitive); shared IR structures flow through `crates/gift-ir`.
   - **Strict `tcb_island` Isolation**: All non-TCB workspace crates (including `bin/giftc` and `bin/gift-ops`) MUST have `0` dependency paths reaching `tcb_island` (`tcb/gift-mk-*` and `tcb/gift-verdict-mux`). Only `bin/gift-verifier` wires the Wall 2 TCB gates.
2. **Memory Safety & `#![no_std]` Discipline**:
   - Every workspace crate MUST enforce `#![forbid(unsafe_code)]`, `unsafe_op_in_unsafe_fn = "deny"`, `non_ascii_idents = "forbid"`, and the workspace Clippy lints (`undocumented_unsafe_blocks`, `todo`, `unimplemented`, `dbg_macro`, `mem_forget`, `rc_mutex`, `empty_drop`, `lossy_float_literal`, `mutex_atomic` denied in root `Cargo.toml`).
   - `crates/gift-tcb-core`, all 12 `tcb/gift-mk-*` microkernels, and `tcb/gift-verdict-mux` MUST remain `#![no_std]` with `0` `unsafe` tokens in `src/**/*.rs`.
3. **Zero External Dependencies**:
   - The `Cargo.lock` dependencies include approved Wall 1 libraries. All 15 Wall 2 members remain isolated from third-party dependencies. Requirements for introducing dependencies are in [governance](GOVERNANCE.md#43-constitutional-floor-non-waivable-invariants).
4. **Bit-for-Bit Determinism (Zero `HashMap` / `RandomState`)**:
   - Do **not** use `std::collections::HashMap`, `std::collections::HashSet`, or `std::collections::hash_map::RandomState` in compiler passes, IR transforms, optimizers, codegen emitters, runtime tables, or TCB crates.
   - Use ordered deterministic collections (`BTreeMap`, `BTreeSet`, sorted `Vec`) or explicitly seeded deterministic hashers so IR hashes, `GFC3-v1` certificates, and emitted binaries are bit-for-bit identical across platforms and runs.
5. **Hard Wall 2 TCB SLOC Ceilings (`scripts/check_tcb_sloc.py`)**:
   - `crates/gift-tcb-core`: `<= 2,000 SLOC` (currently `1,695 SLOC`).
   - `tcb/gift-verdict-mux`: `<= 220 SLOC` (currently `158 SLOC`).
   - `bin/gift-verifier`: `<= 400 SLOC` (currently `315 SLOC`).
   - All 12 `tcb/gift-mk-*` microkernels: `<= 450 SLOC` each (currently `182–349 SLOC`).
6. **Formal Proofs & Clean Spec Parity**:
   - All `93` Lean 4.36.0 modules under `proofs/lean4/` (`1,736` public theorems) MUST maintain `0 sorry`, `0 admit`, and `0 custom axiom`.
   - Any change to the 21-word Clean Spec v1.0 grammar, `UpqNode` opcodes, wire structs, or diagnostics MUST update `spec/machine/` and pass `spec/machine/check_clean_spec.py`.

---

## Local Preflight Commands

Before opening or updating a pull request, run the exact local preflight suite from the repository root:

```bash
# 1. Unified v0.2 world-standard hygiene, Star-11 DAG, TCB SLOC, Clean Spec & asset-count audit
python3 scripts/verify_v02_world_standard.py

# 2. Workspace-wide Clippy check with all warnings denied
cargo clippy --workspace --all-targets -- -D warnings

# 3. Full workspace unit and integration test suite
cargo test --workspace
```

All developer and CI gates are also available via [justfile](justfile):

| Command | Purpose |
| :--- | :--- |
| `just check` | Type-check all 27 workspace crates and targets (`cargo check --workspace --all-targets`). |
| `just clippy` | Run Clippy with `-D warnings` across all 27 crates and targets. |
| `just test` | Run `cargo test --workspace` plus the 64-vector Red-Team manifest check (`tests/redteam/manifest_check.rs`). |
| `just dag` | Run [scripts/check_star11_dag.py](scripts/check_star11_dag.py) to verify the 27-crate Star-11 DAG, zero third-party Wall 2 dependencies, `tcb_island` isolation, and Wall 2 source attributes. |
| `just sloc` | Run [scripts/check_tcb_sloc.py](scripts/check_tcb_sloc.py) to verify hard Wall 2 TCB SLOC budgets. |
| `just spec-check` | Run [spec/machine/check_clean_spec.py](spec/machine/check_clean_spec.py) and the 64-vector Red-Team consistency check. |
| `just proofs` | Run the Lean build and axiom audit in the pinned proof workspace. Use the [local setup instructions](scripts/README.md#local-tool-setup) to prepare the tools. |
| `just release-bins` | Build the three release binaries (`giftc`, `gift-verifier`, `gift-ops`). |
| `just docs-check` | Verify repository-local Markdown targets and reachability from the [documentation index](docs/README.md). |
| `just wave0-gate` | Run check, Clippy, tests, DAG, TCB SLOC, Clean Spec, documentation, and proof checks. |

---

## Trunk-Based Development Workflow

Gift uses **Trunk-Based Development** with small, focused, short-lived topic branches:

1. **Branch from `main`**: Create a single-purpose branch per change (for example, `feat/codegen-macho64-reloc`, `fix/tcb-gfc3-bounds`, `proof/lean4-memir`, `docs/benchmarks`). Rebase cleanly onto `main` before requesting review.
2. **Conventional Commits**: Format commit messages as `<type>(<scope>): <subject>` using `feat`, `fix`, `proof`, `docs`, `refactor`, `test`, `ci`, or `chore` and a concrete scope (for example, `gift-tcb-core`, `gift-codegen`, `gift-ir`, `gift-mk-src-za`, `lean4`, `spec`).
3. **Keep PRs Scoped**: Avoid bundling unrelated refactors with semantic or TCB changes. Update tests, specs, and docs in the same PR.

### Pull Request Checklist

Before marking a PR ready for review, confirm every item below:

- [ ] `just docs-check` and `python3 -B scripts/verify_v02_world_standard.py` pass.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes with `0` warnings.
- [ ] `cargo test --workspace` passes (and `just wave0-gate` passes if touching specs, TCB, or proofs).
- [ ] Zero `unsafe`, zero external crate dependencies, and zero `HashMap`/`RandomState` introduced.
- [ ] All Star-11 DAG boundaries (`scripts/check_star11_dag.py`) and Wall 2 TCB SLOC ceilings (`scripts/check_tcb_sloc.py`) remain green.
- [ ] Relevant issue, ADR (`docs/adr/`), RFC (`rfcs/`), or gap in [OPEN_GAPS.md](OPEN_GAPS.md) is linked in the PR description.

---

## RFC Process

Substantive changes to the 21-keyword Clean Spec v1.0 grammar, `UpqNode` IR, wire/ABI contracts (`GFC3-v1`, `GFABI1`, `GFTREC01`), `tcb_island` boundaries, Lean 4 soundness obligations, or frozen surfaces in [STABILITY.md](STABILITY.md) **must** go through the RFC process before implementation:

- Read the full proposal, Final Comment Period (FCP), and disposition rules in **[rfcs/README.md](rfcs/README.md)**.
- Start new proposals from **[rfcs/0000-template.md](rfcs/0000-template.md)**.
- Constitutional invariants and voting thresholds are governed by **[GOVERNANCE.md](GOVERNANCE.md)**.
