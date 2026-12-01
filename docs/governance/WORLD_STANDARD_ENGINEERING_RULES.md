# Gift World-Standard Engineering Rules (Unified SSOT)

This document is the single repository-level constitution consolidating all mandatory formatting, code-commenting, subtractive-compression, formal-verification, Anti-NIH, and CI-gate standards for the Gift monorepo.

## 1. Formatting & Readable Subtractive Compression (Zero Formatting-Cramping)

- **Hard Ban on Fake Line Compression**: Never collapse multi-line structs, `if/else` blocks, `match` arms, or Lean `cases ... with | ... | ...` branches onto long single lines to artificially shrink SLOC.
- **Rust Canonical Formatting**: Every `.rs` file across all workspace crates MUST pass `cargo fmt --all -- --check` (max line width 100). All Wall 2 TCB SLOC budgets (`scripts/check_tcb_sloc.py`) are measured strictly *after* `cargo fmt`.
- **Lean 4 Readable GRH Standard**: Follow the readable proof-compression discipline (`lsernau/grh-lean` readable standard, never minified single-line exports):
  - **Statement Immutability**: Public theorem, lemma, definition, and structure signatures are immutable during compression.
  - **True Structural Reduction Only**: Apply Profile -> Flatten -> Simplify (`simp`/`omega`/`decide` fusion) -> Refold shared helpers -> Prune dead private lemmas -> Narrow imports.
  - **Readable Layout**: Keep lines `<= 100` characters with idiomatic multi-line indentation and each `| branch =>` on its own indented line when multiple branches or long terms appear.
  - **Kernel Hygiene**: Zero `sorry`, `admit`, custom `axiom`, `unsafe`, `partial`, or `native_decide`; never raise `maxHeartbeats`; always verify via `LEAN_ABORT_ON_PANIC=1 lake build && lake exe axiom-check`.

## 2. World-Standard Code Commenting & Documentation

- **Why, Not What (Google Engineering Practices)**: Comments explain invariants, non-obvious rationale, boundary conditions, safety/performance trade-offs, and normative spec references—never restate what the code literally does. If code is unclear, refactor naming and structure first.
- **Timeless Truth Only**: Comments describe current behavior only. Do not leave chronological wave/milestone diaries ("Wave XX fixed ...") or commented-out dead code blocks in source files. Every `TODO` must state concrete intent and completion criteria.
- **Rust Documentation (RFC 1574 & Rust API Guidelines)**:
  - Provide crate/module-level `//!` summaries and self-contained `///` docs on public items.
  - Lead module/type summaries with a noun phrase and method summaries with a third-person singular verb (`Returns ...`, `Verifies ...`), avoiding filler like `This method ...`.
  - Include `# Errors`, `# Panics`, `# Examples`, and `// SAFETY:` proofs where applicable.
  - Enforce zero warnings and zero broken intra-doc links via `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`.
- **Lean 4 Documentation (Lean 4 / Mathlib Style)**:
  - Use `/-! ... -/` for module overviews and `/-- ... -/` for declarations (with `/--` and `-/` on their own lines for multi-line docstrings, wrapped at `<= 100` chars).
  - State the mathematical or engineering meaning of predicates, types, and theorems in plain prose rather than parroting Lean syntax; keep public declarations compatible with `linter.missingDocs`.

## 3. Anti-NIH Wheel-First & Two-Wall Trust Boundary

- **Wall 1 (`giftc`, `gift-runtime`, tooling)**: Reuse battle-tested industrial crates (`cranelift`, `egg`, `wasm-encoder`/`wasmparser`, `blake3`, `object`, `lsp-types`, `clap`, etc.). Keep custom emitters strictly scoped to minimal zero-dependency bootstrap/diagnostic targets.
- **Wall 2 (`gift-verifier`, `gift-tcb-core`, `gift-verdict-mux`, 12 micro-kernels)**: Strictly air-gapped, `0` external dependencies, `#![no_std]` libraries, `#![forbid(unsafe_code)]`, strictly within post-`rustfmt` SLOC budgets.

## 4. Proof-Tier Honesty

- **L1 (Abstract Model)**: Standalone Lean 4 design consistency proof (does not prove Rust implementation correctness).
- **L2 (Exported VC / Wire Refinement)**: Machine-checked proofs over GFC3 wire format and backend bisimulation.
- **L2.5 (Cross-Extracted Equivalence)**: Mechanical Rust-to-Lean verification of wire constants and kernel invariants (`proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean` + `scripts/verify_l25_tcb_equivalence.py`).
- **L3 (Certified Rust-to-Lean Extraction)**: Full mechanical extraction (e.g., Charon/Aeneas) or machine-checked translation validation. Never claim L3 until mechanically verified end-to-end.

## 5. Mandatory Machine-Enforced Gates

All changes must pass the unified gate suite before commit or release packaging:

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`
5. `LEAN_ABORT_ON_PANIC=1 lake build && lake exe axiom-check` (in `proofs/lean4`)
6. `python3 scripts/verify_l25_tcb_equivalence.py`
7. `python3 scripts/extract_constitution_and_standards.py --check`
8. `python3 scripts/verify_v02_world_standard.py` (enforces legacy hygiene, Star-11 DAG, post-`rustfmt` TCB SLOC, clean spec, asset counts, formatting, Lean `<= 100`-char readability, and `rustdoc`)
9. `python3 scripts/verify_bootstrap.py` & `python3 scripts/verify_cross_target_live.py` & `python3 scripts/test_gift_release.py`
