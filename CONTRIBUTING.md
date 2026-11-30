# Contributing to Gift

Thank you for contributing to Gift (`v0.2.0`). Before opening a pull request, please review [GOVERNANCE.md](GOVERNANCE.md) and [.github/CODE_OF_CONDUCT.md](.github/CODE_OF_CONDUCT.md). To report a security vulnerability, **do not** open a public issue; follow [SECURITY.md](SECURITY.md) instead.

Repository: [`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift) · Toolchain: Rust `1.100.0` (Edition `2024`, MSRV `1.100`) & Lean `4.36.0`

---

## Development Workflow (Trunk-Based Development)

Gift uses **Trunk-Based Development** with short-lived, focused topic branches:

1. **Branch from `main`**: Create a concise branch per change (for example, `feat/codegen-pe64-reloc`, `fix/tcb-gfc3-bounds`, `proof/lean4-memir`). Keep PRs small, single-purpose, and rebase cleanly onto `main`.
2. **Run mechanical gates locally**: Every PR must pass `just wave0-gate` before review.
3. **Commit format (Conventional Commits)**: Use `<type>(<scope>): <subject>` with types `feat`, `fix`, `proof`, `docs`, `refactor`, `test`, `ci`, or `chore` and concrete scopes (for example, `gift-tcb-core`, `gift-codegen`, `gift-mk-src-za`, `lean4`, `spec`).
4. **PR checklist**: Link the relevant issue, RFC, ADR, or open gap in [OPEN_GAPS.md](OPEN_GAPS.md), and include the local `just wave0-gate` summary.

---

## Local Verification (`just` Recipes)

All developer and CI gates are defined in [justfile](justfile):

| Command | Purpose |
| :--- | :--- |
| `just check` | Type-check all 27 workspace crates and targets (`cargo check --workspace --all-targets`). |
| `just clippy` | Run Clippy with `-D warnings` across all 27 crates and targets. |
| `just test` | Run `cargo test --workspace` plus the 64-vector Red-Team manifest check (`tests/redteam/manifest_check.rs`). |
| `just dag` | Run [scripts/check_star11_dag.py](scripts/check_star11_dag.py) to verify the 27-crate Star-11 DAG, zero external deps in TCB, and `#![forbid(unsafe_code)]` / `#![no_std]` invariants. |
| `just sloc` | Run [scripts/check_tcb_sloc.py](scripts/check_tcb_sloc.py) to verify hard TCB SLOC budgets. |
| `just spec-check` | Run [spec/machine/check_clean_spec.py](spec/machine/check_clean_spec.py) and the 64-vector Red-Team consistency check. |
| `just proofs` | Verify all `93` Lean 4.36.0 modules contain `0 sorry`/`admit` and run `lake build` when `lake` is installed. |
| `just wave0-gate` | Execute all 7 gates end-to-end (`check`, `clippy`, `test`, `dag`, `sloc`, `spec-check`, `proofs`). |

---

## Hard Architectural Invariants (Star-11 DAG & TCB Rules)

Pull requests are mechanically rejected if they violate any of the following invariants:

1. **Star-11 Acyclic DAG (27 Crates)**:
   - **Layer 0 (`crates/gift-tcb-core`)**: Out-degree MUST remain `0` (zero workspace or external dependencies).
   - **Layer 1 (`crates/gift-ir`)**: May depend only on `gift-tcb-core`.
   - **Layer 2 (9 core crates)**: `gift-syntax`, `gift-typeck`, `gift-mem`, `gift-effect`, `gift-verify`, `gift-codegen`, `gift-runtime`, `gift-lsp`, and `gift-ops-core` MUST have **`0` lateral dependencies** on one another. All shared data structures flow through `gift-ir`.
   - **Strict CLI / TCB Separation**: `bin/giftc` and `bin/gift-ops` MUST NOT depend on (or transitively reach) any `tcb/gift-mk-*` microkernel or `tcb/gift-verdict-mux`. Only `bin/gift-verifier` wires the Wall 2 TCB gates.
2. **Zero External Dependencies**:
   - The `v0.2.0` workspace maintains `0` external third-party crates across all 27 members (`Cargo.toml` / `Cargo.lock`). In particular, all 15 TCB crates (`gift-tcb-core`, 12 `tcb/gift-mk-*`, `tcb/gift-verdict-mux`, `bin/gift-verifier`) are mechanically locked to `0` external dependencies by `just dag`.
3. **Hard TCB SLOC Ceilings (`just sloc`)**:
   - `crates/gift-tcb-core` `<= 2,000 SLOC` (currently `1,695 SLOC`).
   - `tcb/gift-verdict-mux` `<= 220 SLOC` (currently `192 SLOC`).
   - `bin/gift-verifier` `<= 400 SLOC` (currently `258 SLOC`).
4. **Memory Safety & `#![no_std]` Discipline**:
   - All 27 workspace crates enforce `#![forbid(unsafe_code)]`, `unsafe_op_in_unsafe_fn = "deny"`, `non_ascii_idents = "forbid"`, and workspace Clippy lints (`todo`, `unimplemented`, `dbg_macro`, `mem_forget`, `rc_mutex`, `empty_drop`, `lossy_float_literal`, `mutex_atomic` denied).
   - `crates/gift-tcb-core`, all 12 `tcb/gift-mk-*` microkernels, and `tcb/gift-verdict-mux` MUST remain `#![no_std]`.
5. **Formal Proofs & Clean Spec Parity**:
   - All `93` Lean 4.36.0 modules under `proofs/lean4/` (`1,736` public theorems) MUST maintain `0 sorry`, `0 admit`, and `0 custom axiom`.
   - Any syntax, IR, wire-struct, or diagnostic change MUST update the machine manifests under `spec/machine/` and pass `just spec-check`.
