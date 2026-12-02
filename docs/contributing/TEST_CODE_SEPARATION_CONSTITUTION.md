> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md)

# Gift Test & Production Code Physical Separation Constitution

- **Status**: Normative (RFC-2119)
- **Scope**: All Rust workspace crates (`crates/`, `tcb/`, `bin/`), root integration/adversarial test suites (`tests/`), and the Lean 4 formal proof library (`proofs/lean4/`)
- **Baseline Audit Snapshot**: Git commit `da24c036` (27 Rust workspace crates, 139 `src/*.rs` files, 22 external `tests/*.rs` files, 96 `.lean` files)
- **Keywords**: The key words **MUST**, **MUST NOT**, **REQUIRED**, **SHALL**, **SHALL NOT**, **SHOULD**, **SHOULD NOT**, **RECOMMENDED**, **MAY**, and **OPTIONAL** in this document are to be interpreted as described in BCP 14 (RFC 2119 and RFC 8174) when, and only when, they appear in all capitals.

## 1. Purpose and Normative Rationale

Production source trees (`src/`) and verification suites (`tests/`, `benches/`, `fuzz/`, and Lean 4 test libraries) serve fundamentally different trust, compilation, and audit lifecycles. Mixing inline test blocks into production Rust files creates four systemic engineering defects documented in the `da24c036` baseline audit:

1. **SLOC Distortion and Brittle Strippers**: Standard third-party metrics tools (`tokei`, `cloc`, `scc`, `git diff --stat`) cannot separate inline `#[cfg(test)]` blocks from production code. At `da24c036`, `src/` contains 113,312 raw SLOC of which 30,948 SLOC (27.3%) are inline tests, leaving 82,364 true production SLOC. In the 15 Wall 2 Trusted Computing Base (TCB) crates, inline tests inflate apparent `src/` SLOC by 1.38x (+37.6%, from 5,703 true production SLOC to 7,849 apparent SLOC). Workaround line-based brace strippers (`scripts/check_tcb_sloc.py::strip_cfg_test_blocks`) fail on string literals, raw strings, and multiline attributes, miscounting 17 files by `>= 5` SLOC (up to +226 SLOC in `crates/gift-lsp/src/stdio_servers.rs` and +115 SLOC in `crates/gift-syntax/src/lexer.rs`).
2. **Incremental Recompilation Fan-Out**: Cargo records `src/*.rs` as dep-info inputs to the non-test `rlib` target. Editing a single line inside an inline `#[cfg(test)] mod tests { ... }` block invalidates the `rlib` fingerprint and triggers cascading rebuilds across all downstream crates (`gift-tcb-core`: 14 transitive dependents; `gift-ir`: 11 transitive dependents; `gift-syntax`: 3 transitive dependents). Moving tests to `tests/` or external `#[cfg(test)] mod tests;` files excludes test edits from non-test `rlib` dep-info.
3. **Wall 2 TCB Hash Pollution**: Security audits, SLSA provenance, and `T2.5`/`T3` formal extraction require stable SHA-256 digests over `tcb/*/src/lib.rs` and `crates/gift-tcb-core/src/*.rs`. Inline tests force production TCB hashes to churn whenever a regression or adversarial test vector is added.
4. **Source-View and Review Pollution**: Ten production files at `da24c036` exceed 40% inline test ratio (peaking at 80.1% in `crates/gift-codegen/src/elf64.rs`: 130 production lines vs. 524 test lines), polluting `cargo doc` `[src]` pages, `git blame`, and pull-request diffs.

## 2. Article I: Zero-Bloat `src/` Policy and Tiered `tests/` Matrix

Production `src/` directories **MUST** remain dedicated strictly to shipping runtime, compiler, or verifier logic (aligned with the assurance tiers in [Verification & Proof Matrix](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)). The following seven categories of test assets **MUST NOT** appear anywhere inside any crate's `src/` directory:

- Category `T1` — **Public-API & Cross-Module Integration Tests**: Calls only `pub` APIs with zero references to private functions, fields, or helpers (covers 107 of 132 inline-test files at `da24c036`). Canonical location: `<crate>/tests/main.rs` aggregating `<crate>/tests/<module>.rs` submodules (`cargo test -p <crate> --test main`).
- Category `T2` — **Red-Team & Adversarial Security Vectors**: Malformed wire payloads, forged certificates, privilege/isolation bypasses, and the 64-vector security manifest. Canonical location: workspace Cargo test target `<crate>/tests/redteam/` or dedicated workspace test crate (Edition 2024; bare `rustc --edition 2021` invocations **MUST** be removed; `cargo test --workspace --test '*redteam*'`).
- Category `T3` — **Differential & Property Tests**: Cross-backend semantic equivalence (Cranelift vs. native vs. Rust-0 vs. VM) and randomized `proptest`/`quickcheck` suites. Canonical location: `tests/differential/` or `crates/gift-codegen/tests/differential/` (dedicated CI job; slow suites gated behind `RUN_SLOW_TESTS=1`).
- Category `T4` — **End-to-End & CLI Subprocess Tests**: Spawns `std::process::Command`, reads/writes temporary directories, and exercises full `parse -> typeck -> codegen -> exec` pipelines. Canonical location: `bin/<cli>/tests/cli_e2e.rs` or `crates/<crate>/tests/e2e.rs` (`cargo test --test '*e2e*'`).
- Category `T5` — **Fuzz Targets & Seed Corpora**: `cargo-fuzz`, `libFuzzer`, or `bolero` harnesses and binary seed corpora. Canonical location: top-level `fuzz/fuzz_targets/` and `fuzz/corpus/` in an isolated Cargo workspace to keep root `Cargo.lock` clean (scheduled Fuzz CI / OSS-Fuzz).
- Category `T6` — **Golden / Snapshot Fixtures**: Expected bytecode, IR text snapshots, diagnostic transcripts, and negative `.gft` corpus files. Canonical location: `<crate>/tests/fixtures/` or top-level `tests/golden/` with data files separated from `.rs` drivers; multi-hundred-line embedded string fixtures in `src/*.rs` are prohibited (`UPDATE_EXPECT=1` / snapshot review workflow).
- Category `T7` — **Microbenchmarks & Perf Regressions**: `Instant::now()` timing assertions and throughput/latency regression harnesses. Canonical location: `<crate>/benches/<name>.rs` with `[[bench]] harness = false` (`cargo bench`, excluded from `cargo test`).

### 2.1 Cargo Linker Aggregation Rule

Each crate's `tests/` directory **SHOULD** use the single-binary multi-module aggregation pattern (`tests/main.rs` declaring `mod wire; mod egraph; ...`) rather than dozens of top-level `tests/*.rs` binaries. This eliminates redundant linker invocations per test file and allows shared test helpers under `tests/common/mod.rs` without dead-code warnings.

### 2.2 Internal Crate Doctest Pruning

Internal compiler crates that are not published as standalone public libraries **SHOULD** set `[lib] doctest = false` in `Cargo.toml` unless they explicitly maintain runnable API doctests, avoiding redundant `rustdoc` compilation units during `cargo test`.

## 3. Article II: Private White-Box Unit Test Exception Red-Line (Dual-Track)

### 3.1 Wall 2 TCB Crates (15 Crates) — Absolute Zero Tolerance

Wall 2 comprises `crates/gift-tcb-core`, all 12 `tcb/gift-mk-*` microkernels, `tcb/gift-verdict-mux`, and `bin/gift-verifier`.

- `src/` directories in Wall 2 crates **MUST** contain **0 lines** of `#[cfg(test)]` code, **0** `#[test]` functions, and **0** `tests.rs` / `*_tests.rs` files.
- All unit tests, boundary vectors, and negative certificate checks **MUST** reside in `<tcb-crate>/tests/`.
- Wall 2 production crates **MUST NOT** export placeholder `verify_stub` functions and **MUST** enforce `#![forbid(unsafe_code)]`, `#![deny(missing_docs)]`, and `#![cfg_attr(not(test), deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable))]`.
- If a Wall 2 test requires inspecting an internal protocol constant (at `da24c036`, there is exactly one such case: `STORAGE_CLASS_WORKGROUP` in `tcb/gift-mk-gpu-spirv/src/lib.rs`), that constant **MUST** be promoted to a read-only `pub const` (or moved to the shared `gift-tcb-core` wire-constant table). Crates **MUST NOT** retain inline tests or expose mutable internal state to satisfy a test.
- Once Wall 2 `src/` contains zero test code, `scripts/check_tcb_sloc.py` **MUST** drop `strip_cfg_test_blocks()` and measure `src/` directly so external tools (`tokei`, `cloc`) match official TCB SLOC budgets with 0.0% discrepancy.

### 3.2 Wall 1 Crates (12 Non-TCB Crates) — Zero Inline Blocks, Strict External File Red-Line

Wall 1 comprises all non-TCB library crates under `crates/` and non-TCB binaries under `bin/` (`bin/giftc`, `bin/gift-ops`).

- Production `.rs` files in Wall 1 **MUST NOT** contain any inline `#[cfg(test)] mod <name> { ... }` block or bare `#[test] fn` item (hard ceiling: **0 inline test lines**).
- When a module genuinely requires white-box access to private functions, internal state machines, or private struct fields that cannot be tested through `pub` APIs without weakening encapsulation, **ONLY** the following external-file form is permitted:
  1. The production file `src/foo.rs` (or `src/foo/mod.rs`) **MAY** end with a single-line module declaration:
     - `#[cfg(test)] mod tests;` resolving to `src/foo/tests.rs` (supported natively in Rust 2018/2024 without renaming `src/foo.rs` to `mod.rs`), OR
     - `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;` resolving to `src/foo_tests.rs`.
  2. The external white-box file (`src/<mod>/tests.rs` or `src/<mod>_tests.rs`) **MUST** contain only minimal white-box unit tests that directly reference at least one private symbol of the parent module.
  3. Each white-box test file **MUST NOT** exceed **250 SLOC** (hard ceiling enforced in CI). All black-box, integration, golden, and E2E tests for the same module **MUST** be placed in `<crate>/tests/`.
  4. White-box test files **MUST NOT** be created when zero private symbols are accessed (the 107 zero-private-symbol files at `da24c036` **MUST** move directly to `<crate>/tests/`).

## 4. Article III: Lean 4 Theorem vs. Test and Counterexample Separation

Modeled on Mathlib4's Lake library topology, `proofs/lean4/lakefile.toml` **MUST** physically partition core formal theory from executable vectors and counterexamples into four distinct Lake libraries:

| Lake Target (`lakefile.toml`) | In `defaultTargets`? | Permitted Content | Prohibited Content |
| :--- | :--- | :--- | :--- |
| `lean_lib Gift` | **Yes** | Formal definitions, axiomatic specifications, core metatheorems, and `T1`/`T2`/`T2.5`/`T3` refinement proofs. | `#eval`, `#check`, `#guard_msgs`, concrete byte-array golden vectors, counterexample constructions, tutorial `example` blocks, or `import GiftTest` / `import Counterexamples`. |
| `lean_lib Audit` (`Audit.AxiomCheck` only) | **Yes** | `#print axioms` hygiene audits verifying zero `sorryAx`, zero custom axioms, zero `unsafe`, and zero `partial` across `Gift` theorems. | Concrete test vectors or computational regression suites. |
| `lean_lib GiftTest` | **No** (built via `lake build GiftTest`) | Golden byte/protocol vectors migrated from `Audit/GoldenVectors.lean`, `#guard_msgs` diagnostic regressions, and `by decide` finite-model unit tests. | **MUST NOT** be imported by `Gift`; **MUST NOT** be counted in `proofs/THEOREM_INDEX.md` core theorem totals. |
| `lean_lib Counterexamples` | **No** (built via `lake build Counterexamples`) | Explicit countermodels (e.g., violations of linearity, monotonicity, or BFT `3f+1` bounds) and red-team attack counterexamples. | **MUST NOT** be imported by `Gift`; **MUST NOT** be counted in core theorem totals. |

### 4.1 Required `da24c036` Lean 4 Remediation Actions

1. Move `proofs/lean4/Audit/GoldenVectors.lean` (918 raw lines, 35 theorems, 22 `by decide`/`by rfl` golden vectors) to `proofs/lean4/GiftTest/GoldenVectors.lean` under non-default `lean_lib GiftTest`.
2. Update `scripts/sync_docs.py` to report `Core Theorems (Gift)` and `Verification Vectors (GiftTest)` separately so test vectors never inflate core theorem metrics.
3. Split the `justfile` proof target into `lake build` (core `Gift` + `Audit.AxiomCheck`) and `lake build GiftTest Counterexamples` (formal test suite).

## 5. Article IV: Automated CI Enforcement Gates & PR/RFC Review Checklist

All six test-separation gates plus the documentation and static-analysis gates below **MUST** run as fail-closed CI checks (implemented in `scripts/check_professionalism_and_hygiene.py` and workspace CI workflows):

1. **`G-TS-1` (Wall 2 Zero-Test Gate)**: Any `#[cfg(test)]`, `#[test]`, `tests.rs`, or `*_tests.rs` under `src/` in any of the 15 Wall 2 TCB crates fails the build.
2. **`G-TS-2` (Wall 1 Zero-Inline-Block Gate)**: Any inline `#[cfg(test)] mod <name> { ... }` block or bare `#[test] fn` in a production `src/*.rs` file fails the build. Only single-line `#[cfg(test)] mod tests;` (or `#[path = "*_tests.rs"]`) external declarations are permitted.
3. **`G-TS-3` (White-Box Red-Line Gate)**: Any `src/**/tests.rs` or `src/**/*_tests.rs` file in Wall 1 exceeding 250 SLOC or lacking private-symbol justification fails the build.
4. **`G-TS-4` (Direct TCB SLOC Measurement)**: `scripts/check_tcb_sloc.py` measures `src/` directly without `strip_cfg_test_blocks()`, achieving 0-line divergence from `tokei`/`cloc`.
5. **`G-TS-5` (Unified Edition 2024 Red-Team Targets)**: Root `tests/redteam/` files are migrated into Cargo Edition 2024 workspace test targets; bare `rustc --edition 2021` commands and legacy zero-test stub files under `tests/redteam/` are eliminated.
6. **`G-TS-6` (Lean 4 Library Isolation Gate)**: `proofs/lean4/Gift/` **MUST NOT** contain `#eval`, `#check`, `#guard_msgs`, `import GiftTest`, or `import Counterexamples`.
7. **Unified Clippy, Rustdoc, and Hygiene Gate**: Every PR **MUST** pass `cargo clippy --workspace --all-targets -- -D warnings`, `RUSTDOCFLAGS="-D warnings -D rustdoc::broken_intra_doc_links" cargo doc --workspace --no-deps`, and the MECE Boundary Review Checklist in `docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md` §2.

## 6. Complete 27-Crate Summary and 132-File Migration Ledger (`da24c036`)

### 6.1 Crate-Level Baseline Matrix (All 27 Workspace Crates + Root Red-Team)

| Crate Path | Trust Domain | `src/` Files | Prod Raw | Prod SLOC | Inline Test Raw | Inline Test SLOC | Inline Share | Ext `tests/` Files | Ext Test Raw | Ext Test SLOC | Inline `#[test]` | Ext `#[test]` |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `bin/gift-ops` | Wall 1 | 1 | 555 | 501 | 188 | 172 | 25.3% | 0 | 0 | 0 | 9 | 0 |
| `bin/gift-verifier` | Wall 2 TCB | 1 | 340 | 318 | 62 | 60 | 15.4% | 0 | 0 | 0 | 2 | 0 |
| `bin/giftc` | Wall 1 | 1 | 1,603 | 1,453 | 407 | 384 | 20.2% | 0 | 0 | 0 | 16 | 0 |
| `crates/gift-codegen` | Wall 1 | 26 | 24,480 | 21,848 | 11,205 | 10,462 | 31.4% | 4 | 2,946 | 2,560 | 174 | 20 |
| `crates/gift-effect` | Wall 1 | 7 | 3,658 | 3,203 | 1,733 | 1,631 | 32.1% | 1 | 875 | 695 | 35 | 12 |
| `crates/gift-ir` | Wall 1 | 24 | 18,700 | 16,679 | 6,742 | 6,298 | 26.5% | 1 | 459 | 396 | 168 | 2 |
| `crates/gift-lsp` | Wall 1 | 6 | 2,486 | 2,244 | 480 | 421 | 16.2% | 2 | 408 | 349 | 12 | 7 |
| `crates/gift-mem` | Wall 1 | 6 | 3,129 | 2,792 | 1,037 | 965 | 24.9% | 1 | 275 | 208 | 30 | 4 |
| `crates/gift-ops-core` | Wall 1 | 7 | 2,004 | 1,698 | 760 | 674 | 27.5% | 1 | 137 | 127 | 25 | 4 |
| `crates/gift-runtime` | Wall 1 | 14 | 6,767 | 5,583 | 3,368 | 2,935 | 33.2% | 1 | 86 | 74 | 76 | 4 |
| `crates/gift-syntax` | Wall 1 | 12 | 10,727 | 9,620 | 2,009 | 1,788 | 15.8% | 0 | 0 | 0 | 72 | 0 |
| `crates/gift-tcb-core` | Wall 2 TCB | 5 | 1,970 | 1,814 | 802 | 732 | 28.9% | 2 | 1,398 | 1,149 | 13 | 12 |
| `crates/gift-typeck` | Wall 1 | 8 | 5,677 | 5,159 | 1,616 | 1,520 | 22.2% | 1 | 667 | 518 | 35 | 12 |
| `crates/gift-verify` | Wall 1 | 8 | 6,484 | 5,881 | 1,655 | 1,552 | 20.3% | 1 | 1,308 | 1,086 | 53 | 11 |
| `tcb/gift-mk-crypto-ct` | Wall 2 TCB | 1 | 394 | 357 | 185 | 178 | 32.0% | 0 | 0 | 0 | 5 | 0 |
| `tcb/gift-mk-epoch-lens` | Wall 2 TCB | 1 | 278 | 242 | 70 | 65 | 20.1% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-mk-gpu-spirv` | Wall 2 TCB | 1 | 462 | 427 | 94 | 87 | 16.9% | 0 | 0 | 0 | 3 | 0 |
| `tcb/gift-mk-mach-a64` | Wall 2 TCB | 1 | 200 | 159 | 104 | 81 | 34.2% | 0 | 0 | 0 | 5 | 0 |
| `tcb/gift-mk-mach-rv64` | Wall 2 TCB | 1 | 326 | 279 | 83 | 67 | 20.3% | 0 | 0 | 0 | 5 | 0 |
| `tcb/gift-mk-mach-wasm` | Wall 2 TCB | 1 | 383 | 331 | 82 | 74 | 17.6% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-mk-mach-x86` | Wall 2 TCB | 1 | 377 | 326 | 133 | 119 | 26.1% | 0 | 0 | 0 | 6 | 0 |
| `tcb/gift-mk-memir` | Wall 2 TCB | 1 | 311 | 269 | 150 | 143 | 32.5% | 0 | 0 | 0 | 3 | 0 |
| `tcb/gift-mk-mmio-svd` | Wall 2 TCB | 1 | 296 | 257 | 149 | 143 | 33.5% | 0 | 0 | 0 | 5 | 0 |
| `tcb/gift-mk-mpk-x86` | Wall 2 TCB | 1 | 228 | 189 | 120 | 106 | 34.5% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-mk-rtic-srp` | Wall 2 TCB | 1 | 405 | 369 | 206 | 201 | 33.7% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-mk-src-za` | Wall 2 TCB | 1 | 213 | 172 | 97 | 90 | 31.3% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-verdict-mux` | Wall 2 TCB | 1 | 212 | 194 | 0 | 0 | 0.0% | 1 | 68 | 65 | 0 | 1 |
| `tests/redteam/` (root) | Root Tests | 0 | 0 | 0 | 0 | 0 | 0.0% | 6 | 2,346 | 2,081 | 0 | 23 |
| **Workspace Total (27 Crates)** | **Wall 1 + Wall 2 + Root** | **139** | **92,665** | **82,364** | **33,537** | **30,948** | **26.6%** | **22** | **10,973** | **9,308** | **772** | **112** |

### 6.2 Already-Compliant `src/*.rs` Files (7 of 139 Files, Zero Action Required)

The following 7 files already contain 0 inline test lines at `da24c036`:
- `crates/gift-codegen/src/lib.rs` (30 raw / 27 SLOC)
- `crates/gift-ir/src/lib.rs` (38 raw / 24 SLOC)
- `crates/gift-lsp/src/lib.rs` (13 raw / 10 SLOC)
- `crates/gift-ops-core/src/lib.rs` (35 raw / 28 SLOC)
- `crates/gift-runtime/src/lib.rs` (37 raw / 28 SLOC)
- `crates/gift-tcb-core/src/mux_types.rs` (54 raw / 45 SLOC)
- `tcb/gift-verdict-mux/src/lib.rs` (212 raw / 194 SLOC; reference Wall 2 crate with external `tests/mux_tests.rs`)

### 6.3 Migration Strategy Distribution (All 132 Non-Compliant `src/*.rs` Files)

| Strategy Code | Definition | Files | Inline Test Raw | Inline Test SLOC | `#[test]` Count |
| :--- | :--- | ---: | ---: | ---: | ---: |
| `A-DIRECT-EXT` | Wall 1 public-API-only tests: move directly to `<crate>/tests/main.rs` submodule with zero visibility changes. | 92 | 19,049 | 17,591 | 498 |
| `B-TCB-PURE` | Wall 2 TCB public-API-only tests: move directly to `<tcb-crate>/tests/` (`src/` reduced to 0 test lines). | 15 | 2,181 | 1,999 | 62 |
| `B-TCB-CONST` | Wall 2 TCB single protocol-constant reference: promote to read-only `pub const`, then move to `<tcb-crate>/tests/`. | 1 | 94 | 87 | 3 |
| `B-TCB-CLI` | Wall 2 TCB CLI (`bin/gift-verifier`): move to `bin/gift-verifier/tests/cli_verify.rs` (subprocess or thin `lib.rs` dispatch). | 1 | 62 | 60 | 2 |
| `C1-CONST-EXT` | Wall 1 internal-constant references only: move black-box tests to `<crate>/tests/`; isolate minimal constant checks in `src/<mod>/tests.rs` only if encapsulation requires it. | 6 | 2,926 | 2,634 | 39 |
| `C2-SPLIT-MOD` | Wall 1 private-helper references: move black-box/E2E tests to `<crate>/tests/main.rs`; isolate minimal private white-box unit tests (`<= 250 SLOC`) in `src/<mod>/tests.rs`. | 15 | 8,630 | 8,021 | 143 |
| `D-BIN-CLI` | Wall 1 CLI binaries (`giftc`, `gift-ops`): move CLI/E2E tests to `tests/cli_integration.rs`; isolate argument-parsing unit tests in `src/tests.rs`. | 2 | 595 | 556 | 25 |
| **Total** | **All `src/*.rs` files with inline tests** | **132** | **33,537** | **30,948** | **772** |

### 6.4 Complete File-by-File Migration Table (All 132 Files)

| # | Source File (`da24c036`) | Prod Raw | Inline Test Raw | Inline % | `#[test]` | Priv Syms | Strategy | Target Destination & Action |
| ---: | :--- | ---: | ---: | ---: | ---: | ---: | :--- | :--- |
| 1 | `bin/gift-ops/src/main.rs` | 555 | 188 | 25.3% | 9 | 4 | `D-BIN-CLI` | `bin/gift-ops/tests/cli_integration.rs` + `src/tests.rs` (CLI arg-parser white-box only) |
| 2 | `bin/gift-verifier/src/main.rs` | 340 | 62 | 15.4% | 2 | 7 | `B-TCB-CLI` | `bin/gift-verifier/tests/cli_verify.rs` (zero tests in `src/`; subprocess or thin `lib.rs` dispatch) |
| 3 | `bin/giftc/src/main.rs` | 1,603 | 407 | 20.2% | 16 | 23 | `D-BIN-CLI` | `bin/giftc/tests/cli_integration.rs` + `src/tests.rs` (CLI arg-parser white-box only) |
| 4 | `crates/gift-codegen/src/aarch64.rs` | 1,755 | 1,412 | 44.6% | 14 | 8 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs` (`mod aarch64;`) + `src/aarch64/tests.rs` (`BranchFixupKind`, `ET_EXEC`, `LowerCtx`) |
| 5 | `crates/gift-codegen/src/abi_gfabi1.rs` | 144 | 52 | 26.5% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod abi_gfabi1;` |
| 6 | `crates/gift-codegen/src/arch_synth.rs` | 749 | 309 | 29.2% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod arch_synth;` |
| 7 | `crates/gift-codegen/src/backend_common.rs` | 478 | 387 | 44.7% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod backend_common;` |
| 8 | `crates/gift-codegen/src/cranelift_backend.rs` | 915 | 497 | 35.2% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod cranelift_backend;` |
| 9 | `crates/gift-codegen/src/ct_closure.rs` | 140 | 58 | 29.3% | 2 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod ct_closure;` |
| 10 | `crates/gift-codegen/src/elf64.rs` | 130 | 524 | 80.1% | 3 | 7 | `C1-CONST-EXT` | `crates/gift-codegen/tests/main.rs` (`mod elf64;`) + optional `src/elf64/tests.rs` (internal constants only) |
| 11 | `crates/gift-codegen/src/isel_sched.rs` | 1,223 | 376 | 23.5% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod isel_sched;` |
| 12 | `crates/gift-codegen/src/lanes.rs` | 183 | 32 | 14.9% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod lanes;` |
| 13 | `crates/gift-codegen/src/macho64.rs` | 887 | 291 | 24.7% | 3 | 2 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs` (`mod macho64;`) + `src/macho64/tests.rs` (`CS_DEFAULT_IDENT`, `parse_fixed_cstr`) |
| 14 | `crates/gift-codegen/src/native_isa.rs` | 235 | 38 | 13.9% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod native_isa;` |
| 15 | `crates/gift-codegen/src/pe64.rs` | 902 | 886 | 49.6% | 10 | 3 | `C1-CONST-EXT` | `crates/gift-codegen/tests/main.rs` (`mod pe64;`) + optional `src/pe64/tests.rs` (internal constants only) |
| 16 | `crates/gift-codegen/src/persisted_cps_emit.rs` | 956 | 282 | 22.8% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod persisted_cps_emit;` |
| 17 | `crates/gift-codegen/src/pgo_bolt_layout.rs` | 550 | 218 | 28.4% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod pgo_bolt_layout;` |
| 18 | `crates/gift-codegen/src/polyglot_bindgen.rs` | 1,640 | 603 | 26.9% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod polyglot_bindgen;` |
| 19 | `crates/gift-codegen/src/regalloc.rs` | 148 | 212 | 58.9% | 2 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod regalloc;` |
| 20 | `crates/gift-codegen/src/riscv64.rs` | 2,185 | 1,581 | 42.0% | 15 | 13 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs` (`mod riscv64;`) + `src/riscv64/tests.rs` (`LowerCtx`, `OPCODE_AUIPC`, `OPCODE_BRANCH`) |
| 21 | `crates/gift-codegen/src/rust0_emitter.rs` *(renamed)* | 3,369 | 710 | 17.4% | 9 | 4 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs` (`mod rust0_emitter;`) + `src/rust0_emitter/tests.rs` (`I64_MAX_128`, `I64_MIN_128`, `RUST_2024_KEYWORDS`) |
| 22 | `crates/gift-codegen/src/rust_bindgen.rs` | 592 | 279 | 32.0% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod rust_bindgen;` |
| 23 | `crates/gift-codegen/src/simd_native.rs` | 438 | 220 | 33.4% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod simd_native;` |
| 24 | `crates/gift-codegen/src/crate_catalog_synth.rs` *(renamed)* | 460 | 167 | 26.6% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod crate_catalog_synth;` |
| 25 | `crates/gift-codegen/src/spirv_emit.rs` | 1,322 | 337 | 20.3% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod spirv_emit;` |
| 26 | `crates/gift-codegen/src/ssa_graph_color.rs` | 1,202 | 390 | 24.5% | 13 | 1 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs` (`mod ssa_graph_color;`) + `src/ssa_graph_color/tests.rs` (`IrcState`) |
| 27 | `crates/gift-codegen/src/wasm_emit.rs` | 1,760 | 684 | 28.0% | 12 | 8 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs` (`mod wasm_emit;`) + `src/wasm_emit/tests.rs` (`OP_END`, `SEC_CODE`, `SEC_FUNCTION`) |
| 28 | `crates/gift-codegen/src/x86_64.rs` | 2,087 | 660 | 24.0% | 9 | 3 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs` (`mod x86_64;`) + `src/x86_64/tests.rs` (`FnStorage`, `is_callee_saved_reg`, `lower_function`) |
| 29 | `crates/gift-effect/src/buf_lease.rs` | 733 | 287 | 28.1% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod buf_lease;` |
| 30 | `crates/gift-effect/src/driver.rs` | 316 | 401 | 55.9% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod driver;` |
| 31 | `crates/gift-effect/src/lib.rs` | 244 | 96 | 28.2% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod lib;` |
| 32 | `crates/gift-effect/src/outcome4.rs` | 527 | 200 | 27.5% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod outcome4;` |
| 33 | `crates/gift-effect/src/persisted_cps.rs` | 1,127 | 359 | 24.2% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod persisted_cps;` |
| 34 | `crates/gift-effect/src/recovery.rs` | 392 | 242 | 38.2% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod recovery;` |
| 35 | `crates/gift-effect/src/row_effects.rs` | 319 | 148 | 31.7% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod row_effects;` |
| 36 | `crates/gift-ir/src/alias_escape_sroa.rs` | 800 | 296 | 27.0% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod alias_escape_sroa;` |
| 37 | `crates/gift-ir/src/cytron_ssa.rs` | 403 | 205 | 33.7% | 10 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod cytron_ssa;` |
| 38 | `crates/gift-ir/src/diag.rs` | 747 | 168 | 18.4% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod diag;` |
| 39 | `crates/gift-ir/src/dom.rs` | 690 | 138 | 16.7% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod dom;` |
| 40 | `crates/gift-ir/src/egraph.rs` | 2,475 | 417 | 14.4% | 14 | 3 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs` (`mod egraph;`) + `src/egraph/tests.rs` (`const_int_value`, `make_const_int`, `make_inline_op`) |
| 41 | `crates/gift-ir/src/hash.rs` | 369 | 180 | 32.8% | 8 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod hash;` |
| 42 | `crates/gift-ir/src/ipo_inliner.rs` | 937 | 366 | 28.1% | 7 | 1 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs` (`mod ipo_inliner;`) + `src/ipo_inliner/tests.rs` (`clone_callee_body`) |
| 43 | `crates/gift-ir/src/jump_table_match.rs` | 424 | 259 | 37.9% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod jump_table_match;` |
| 44 | `crates/gift-ir/src/liveness_layout.rs` | 787 | 353 | 31.0% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod liveness_layout;` |
| 45 | `crates/gift-ir/src/loop_opt.rs` | 1,061 | 409 | 27.8% | 8 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod loop_opt;` |
| 46 | `crates/gift-ir/src/module.rs` | 408 | 230 | 36.1% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod module;` |
| 47 | `crates/gift-ir/src/opt.rs` | 238 | 139 | 36.9% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod opt;` |
| 48 | `crates/gift-ir/src/pass_manager.rs` | 371 | 449 | 54.8% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod pass_manager;` |
| 49 | `crates/gift-ir/src/polyhedral_vec.rs` | 584 | 231 | 28.3% | 11 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod polyhedral_vec;` |
| 50 | `crates/gift-ir/src/repr_synth.rs` | 474 | 287 | 37.7% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod repr_synth;` |
| 51 | `crates/gift-ir/src/sccp_gvn_licm.rs` | 1,729 | 555 | 24.3% | 10 | 3 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs` (`mod sccp_gvn_licm;`) + `src/sccp_gvn_licm/tests.rs` (`block_range`, `const_bool_value`, `const_int_value`) |
| 52 | `crates/gift-ir/src/sea_of_nodes_gcm.rs` | 1,092 | 516 | 32.1% | 9 | 2 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs` (`mod sea_of_nodes_gcm;`) + `src/sea_of_nodes_gcm/tests.rs` (`build_cfg_from_arena`, `try_apply_gcm_reorder`) |
| 53 | `crates/gift-ir/src/span.rs` | 314 | 132 | 29.6% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod span;` |
| 54 | `crates/gift-ir/src/structurizer.rs` | 876 | 345 | 28.3% | 7 | 1 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs` (`mod structurizer;`) + `src/structurizer/tests.rs` (`v_let`) |
| 55 | `crates/gift-ir/src/test_support.rs` | 290 | 122 | 29.6% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod test_support;` |
| 56 | `crates/gift-ir/src/unified_kernel.rs` | 472 | 111 | 19.0% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod unified_kernel;` |
| 57 | `crates/gift-ir/src/upq.rs` | 976 | 282 | 22.4% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod upq;` |
| 58 | `crates/gift-ir/src/wire.rs` | 2,145 | 552 | 20.5% | 11 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod wire;` |
| 59 | `crates/gift-lsp/src/ide_features.rs` | 936 | 54 | 5.5% | 3 | 7 | `C1-CONST-EXT` | `crates/gift-lsp/tests/main.rs` (`mod ide_features;`) + optional `src/ide_features/tests.rs` (internal constants only) |
| 60 | `crates/gift-lsp/src/json_rpc.rs` | 565 | 83 | 12.8% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-lsp/tests/main.rs` -> `mod json_rpc;` |
| 61 | `crates/gift-lsp/src/mcp_bridge.rs` | 68 | 17 | 20.0% | 1 | 0 | `A-DIRECT-EXT` | `crates/gift-lsp/tests/main.rs` -> `mod mcp_bridge;` |
| 62 | `crates/gift-lsp/src/stdio_servers.rs` | 638 | 270 | 29.7% | 1 | 1 | `C1-CONST-EXT` | `crates/gift-lsp/tests/main.rs` (`mod stdio_servers;`) + optional `src/stdio_servers/tests.rs` (internal constants only) |
| 63 | `crates/gift-lsp/src/workspace_index.rs` | 266 | 56 | 17.4% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-lsp/tests/main.rs` -> `mod workspace_index;` |
| 64 | `crates/gift-mem/src/bounded.rs` | 532 | 110 | 17.1% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod bounded;` |
| 65 | `crates/gift-mem/src/driver.rs` | 829 | 341 | 29.1% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod driver;` |
| 66 | `crates/gift-mem/src/lib.rs` | 263 | 123 | 31.9% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod lib;` |
| 67 | `crates/gift-mem/src/nll.rs` | 613 | 168 | 21.5% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod nll;` |
| 68 | `crates/gift-mem/src/perceus.rs` | 398 | 154 | 27.9% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod perceus;` |
| 69 | `crates/gift-mem/src/place_trie.rs` | 494 | 141 | 22.2% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod place_trie;` |
| 70 | `crates/gift-ops-core/src/ddc_audit.rs` | 98 | 79 | 44.6% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod ddc_audit;` |
| 71 | `crates/gift-ops-core/src/doctor.rs` | 250 | 28 | 10.1% | 1 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod doctor;` |
| 72 | `crates/gift-ops-core/src/flight_recorder.rs` | 416 | 147 | 26.1% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod flight_recorder;` |
| 73 | `crates/gift-ops-core/src/health_metrics.rs` | 475 | 125 | 20.8% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod health_metrics;` |
| 74 | `crates/gift-ops-core/src/mvs_pkg.rs` | 197 | 191 | 49.2% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod mvs_pkg;` |
| 75 | `crates/gift-ops-core/src/sre_ops.rs` | 533 | 190 | 26.3% | 8 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod sre_ops;` |
| 76 | `crates/gift-runtime/src/arena.rs` | 316 | 345 | 52.2% | 10 | 1 | `C2-SPLIT-MOD` | `crates/gift-runtime/tests/main.rs` (`mod arena;`) + `src/arena/tests.rs` (`zeroize_bytes`) |
| 77 | `crates/gift-runtime/src/async_sched.rs` | 1,078 | 469 | 30.3% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod async_sched;` |
| 78 | `crates/gift-runtime/src/c_abi.rs` | 738 | 393 | 34.7% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod c_abi;` |
| 79 | `crates/gift-runtime/src/det_collections.rs` | 119 | 24 | 16.8% | 1 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod det_collections;` |
| 80 | `crates/gift-runtime/src/diff_oracle.rs` | 177 | 249 | 58.5% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod diff_oracle;` |
| 81 | `crates/gift-runtime/src/dst_runtime.rs` | 240 | 72 | 23.1% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod dst_runtime;` |
| 82 | `crates/gift-runtime/src/jepsen_linearizability.rs` | 521 | 146 | 21.9% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod jepsen_linearizability;` |
| 83 | `crates/gift-runtime/src/os_runtime.rs` | 747 | 426 | 36.3% | 10 | 1 | `C1-CONST-EXT` | `crates/gift-runtime/tests/main.rs` (`mod os_runtime;`) + optional `src/os_runtime/tests.rs` (internal constants only) |
| 84 | `crates/gift-runtime/src/secret_arena.rs` | 194 | 63 | 24.5% | 4 | 1 | `C2-SPLIT-MOD` | `crates/gift-runtime/tests/main.rs` (`mod secret_arena;`) + `src/secret_arena/tests.rs` (`ArenaInner`) |
| 85 | `crates/gift-runtime/src/signal_coord.rs` | 97 | 27 | 21.8% | 1 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod signal_coord;` |
| 86 | `crates/gift-runtime/src/std_host_bridge.rs` | 1,406 | 356 | 20.2% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod std_host_bridge;` |
| 87 | `crates/gift-runtime/src/std_registry.rs` | 157 | 32 | 16.9% | 2 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod std_registry;` |
| 88 | `crates/gift-runtime/src/vm.rs` | 940 | 766 | 44.9% | 12 | 1 | `C1-CONST-EXT` | `crates/gift-runtime/tests/main.rs` (`mod vm;`) + optional `src/vm/tests.rs` (internal constants only) |
| 89 | `crates/gift-syntax/src/asi.rs` | 388 | 186 | 32.4% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod asi;` |
| 90 | `crates/gift-syntax/src/cst.rs` | 855 | 186 | 17.9% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod cst;` |
| 91 | `crates/gift-syntax/src/doc.rs` | 367 | 153 | 29.4% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod doc;` |
| 92 | `crates/gift-syntax/src/fmt.rs` | 1,441 | 252 | 14.9% | 11 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod fmt;` |
| 93 | `crates/gift-syntax/src/lexer.rs` | 639 | 205 | 24.3% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod lexer;` |
| 94 | `crates/gift-syntax/src/lib.rs` | 240 | 89 | 27.1% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod lib;` |
| 95 | `crates/gift-syntax/src/lint.rs` | 875 | 70 | 7.4% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod lint;` |
| 96 | `crates/gift-syntax/src/lower.rs` | 2,320 | 295 | 11.3% | 7 | 3 | `C2-SPLIT-MOD` | `crates/gift-syntax/tests/main.rs` (`mod lower;`) + `src/lower/tests.rs` (`child_of_kind`, `children_of_kind`, `synthesize_record_wire_tags`) |
| 97 | `crates/gift-syntax/src/migrate.rs` | 539 | 136 | 20.1% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod migrate;` |
| 98 | `crates/gift-syntax/src/module_loader.rs` | 854 | 231 | 21.3% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod module_loader;` |
| 99 | `crates/gift-syntax/src/parser.rs` | 1,820 | 132 | 6.8% | 8 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod parser;` |
| 100 | `crates/gift-syntax/src/token.rs` | 389 | 74 | 16.0% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod token;` |
| 101 | `crates/gift-tcb-core/src/gfc3.rs` | 1,504 | 684 | 31.3% | 8 | 0 | `B-TCB-PURE` | `crates/gift-tcb-core/tests/main.rs` -> `mod gfc3;` (zero tests in `src/`) |
| 102 | `crates/gift-tcb-core/src/i256.rs` | 174 | 81 | 31.8% | 3 | 0 | `B-TCB-PURE` | `crates/gift-tcb-core/tests/main.rs` -> `mod i256;` (zero tests in `src/`) |
| 103 | `crates/gift-tcb-core/src/lib.rs` | 112 | 21 | 15.8% | 1 | 0 | `B-TCB-PURE` | `crates/gift-tcb-core/tests/main.rs` -> `mod lib;` (zero tests in `src/`) |
| 104 | `crates/gift-tcb-core/src/sha256.rs` | 126 | 16 | 11.3% | 1 | 0 | `B-TCB-PURE` | `crates/gift-tcb-core/tests/main.rs` -> `mod sha256;` (zero tests in `src/`) |
| 105 | `crates/gift-typeck/src/decimal_unit.rs` | 845 | 159 | 15.8% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod decimal_unit;` |
| 106 | `crates/gift-typeck/src/driver.rs` | 736 | 466 | 38.8% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod driver;` |
| 107 | `crates/gift-typeck/src/exhaustiveness.rs` | 573 | 112 | 16.4% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod exhaustiveness;` |
| 108 | `crates/gift-typeck/src/jpi5.rs` | 1,597 | 257 | 13.9% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod jpi5;` |
| 109 | `crates/gift-typeck/src/lattice.rs` | 459 | 172 | 27.3% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod lattice;` |
| 110 | `crates/gift-typeck/src/lib.rs` | 306 | 126 | 29.2% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod lib;` |
| 111 | `crates/gift-typeck/src/module_graph.rs` | 543 | 147 | 21.3% | 2 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod module_graph;` |
| 112 | `crates/gift-typeck/src/visibility.rs` | 618 | 177 | 22.3% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod visibility;` |
| 113 | `crates/gift-verify/src/congruence_euf_arith.rs` | 676 | 240 | 26.2% | 15 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod congruence_euf_arith;` |
| 114 | `crates/gift-verify/src/e2e_bridge.rs` | 92 | 98 | 51.6% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod e2e_bridge;` |
| 115 | `crates/gift-verify/src/gfc3_emit.rs` | 1,484 | 283 | 16.0% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod gfc3_emit;` |
| 116 | `crates/gift-verify/src/lib.rs` | 214 | 82 | 27.7% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod lib;` |
| 117 | `crates/gift-verify/src/marco_mus.rs` | 443 | 151 | 25.4% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod marco_mus;` |
| 118 | `crates/gift-verify/src/portfolio.rs` | 579 | 197 | 25.4% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod portfolio;` |
| 119 | `crates/gift-verify/src/range_cert.rs` | 1,320 | 469 | 26.2% | 12 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod range_cert;` |
| 120 | `crates/gift-verify/src/smtlib.rs` | 1,676 | 135 | 7.5% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod smtlib;` |
| 121 | `tcb/gift-mk-crypto-ct/src/lib.rs` | 394 | 185 | 32.0% | 5 | 0 | `B-TCB-PURE` | `tcb/gift-mk-crypto-ct/tests/lib_tests.rs` (zero tests in `src/`) |
| 122 | `tcb/gift-mk-epoch-lens/src/lib.rs` | 278 | 70 | 20.1% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-epoch-lens/tests/lib_tests.rs` (zero tests in `src/`) |
| 123 | `tcb/gift-mk-gpu-spirv/src/lib.rs` | 462 | 94 | 16.9% | 3 | 1 | `B-TCB-CONST` | `tcb/gift-mk-gpu-spirv/tests/lib_tests.rs` (export read-only `pub const STORAGE_CLASS_WORKGROUP`) |
| 124 | `tcb/gift-mk-mach-a64/src/lib.rs` | 200 | 104 | 34.2% | 5 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mach-a64/tests/lib_tests.rs` (zero tests in `src/`) |
| 125 | `tcb/gift-mk-mach-rv64/src/lib.rs` | 326 | 83 | 20.3% | 5 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mach-rv64/tests/lib_tests.rs` (zero tests in `src/`) |
| 126 | `tcb/gift-mk-mach-wasm/src/lib.rs` | 383 | 82 | 17.6% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mach-wasm/tests/lib_tests.rs` (zero tests in `src/`) |
| 127 | `tcb/gift-mk-mach-x86/src/lib.rs` | 377 | 133 | 26.1% | 6 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mach-x86/tests/lib_tests.rs` (zero tests in `src/`) |
| 128 | `tcb/gift-mk-memir/src/lib.rs` | 311 | 150 | 32.5% | 3 | 0 | `B-TCB-PURE` | `tcb/gift-mk-memir/tests/lib_tests.rs` (zero tests in `src/`) |
| 129 | `tcb/gift-mk-mmio-svd/src/lib.rs` | 296 | 149 | 33.5% | 5 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mmio-svd/tests/lib_tests.rs` (zero tests in `src/`) |
| 130 | `tcb/gift-mk-mpk-x86/src/lib.rs` | 228 | 120 | 34.5% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mpk-x86/tests/lib_tests.rs` (zero tests in `src/`) |
| 131 | `tcb/gift-mk-rtic-srp/src/lib.rs` | 405 | 206 | 33.7% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-rtic-srp/tests/lib_tests.rs` (zero tests in `src/`) |
| 132 | `tcb/gift-mk-src-za/src/lib.rs` | 213 | 97 | 31.3% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-src-za/tests/lib_tests.rs` (zero tests in `src/`) |

## 7. Quantified Impact & Rollout Sequence

| Engineering Metric | `da24c036` Baseline | Post-Constitution Target | Net Improvement |
| :--- | ---: | ---: | :--- |
| Total raw lines in `src/*.rs` | 126,202 | 92,665 | -33,537 lines (-26.6%) |
| Total SLOC in `src/*.rs` | 113,312 | 82,364 | -30,948 SLOC (-27.3%) |
| `src/*.rs` files with inline `#[cfg(test)]` blocks | 132 / 139 (95.0%) | 0 / 139 (0.0%) | 100% eliminated |
| Wall 2 TCB `src/` inline test lines (raw / SLOC) | 2,337 / 2,146 | 0 / 0 | 100% eliminated |
| External tool (`tokei`/`cloc`) TCB SLOC inflation | 1.38x (+37.6%) | 1.00x (0.0% error) | Exact audit parity |
| `check_tcb_sloc.py` files with `>= 5` SLOC error | 17 (max +226 SLOC) | 0 | Brittle stripper removed |
| Transitive hub recompilation edges on test edits | 28 (`tcb-core` 14 + `ir` 11 + `syntax` 3) | 0 | Non-test `rlib` dep-info isolated |
| Production files with `> 40%` test ratio | 10 (max `elf64.rs` 80.1%) | 0 | Clean `cargo doc` & `git blame` |
| Lean 4 golden vectors inside default Lake targets | 918 lines / 35 theorems | 0 lines | Isolated into `lean_lib GiftTest` |

### Phased Rollout

1. **Phase 1 (Wall 2 TCB Closure)**: Migrate all 14 non-compliant Wall 2 TCB crates (2,337 raw test lines, `B-TCB-*`), remove `strip_cfg_test_blocks()` from `scripts/check_tcb_sloc.py`, and enable `G-TS-1` in CI.
2. **Phase 2 (Zero-Visibility-Change Wall 1 Migration)**: Move all 92 `A-DIRECT-EXT` Wall 1 files into `<crate>/tests/main.rs` submodules and configure `[lib] doctest = false` on internal crates.
3. **Phase 3 (White-Box Split, Lean 4 Isolation & Gate Lock)**: Split the remaining 23 `C1`/`C2`/`D` files into `<crate>/tests/main.rs` plus `<= 250` SLOC `src/<mod>/tests.rs`, move `Audit/GoldenVectors.lean` to `GiftTest/GoldenVectors.lean`, migrate `tests/redteam/` to Edition 2024 Cargo targets, and lock `G-TS-1` through `G-TS-6` in CI.
