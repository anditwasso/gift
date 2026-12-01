# Changelog

All notable changes to Gift are documented in this file.

The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning 2.0.0](https://semver.org/). Live engineering status is tracked in [PROJECT_STATUS.md](PROJECT_STATUS.md), measured footprints are tracked in [BENCHMARKS.md](BENCHMARKS.md), and remaining `v0.3 -> v1.0` gaps and honest CI/proof boundaries are tracked in [OPEN_GAPS.md](OPEN_GAPS.md).

## [Unreleased] - Wave 25 (Production Readiness & Ecosystem Polish)

### Added

- **Multi-File `std.*` Linking**: Wired multi-file `std.*` module resolution and linking across the 58 `std/*.gift` standard library modules in the compiler pipeline.
- **OS, Async & Arena Runtime (`crates/gift-runtime`)**: Added OS runtime services (`os_runtime.rs`), cooperative deterministic async scheduler (`async_sched.rs`), and bump/region arena allocator (`arena.rs`) alongside `UpqVm`, `SimRuntime`, and deny-by-default `CapabilityGate`.
- **Multi-Target Binary Parity (`crates/gift-codegen`)**: Added ad-hoc `LC_CODE_SIGNATURE` signing support for macOS ARM64 Mach-O64 (`--target aarch64-macho64`), hardened Windows x86-64 PE64 (`--target pe64`), and verified headless Node.js Wasm32 (`--target wasm`) execution parity against Linux x86-64 ELF64 and `UpqVm`. *(Note: native macOS ARM64 and Windows x86-64 host CI runners remain open; see [OPEN_GAPS.md](OPEN_GAPS.md).)*
- **Full LSP 3.17 & VS Code Extension (`crates/gift-lsp`, `editors/`)**: Expanded `giftc lsp --stdio` to full LSP 3.17 diagnostics, navigation, hover, and completion capabilities, paired with a packaged VS Code extension.
- **Stage-1/2 Bootstrap Wiring & Lean 4 L2 Refinement (`compiler/`, `proofs/lean4/`)**: Advanced Stage-1/2 self-hosting bootstrap compilation over `compiler/zone_{a,b,c}/*.gift` and added Lean 4.36.0 L2 refinement bridges on top of the `0 sorry` / `0 custom axiom` L1 meta-theory. *(L3 mechanical Rust-to-Lean extraction via Charon/Aeneas remains open.)*
- **Day-2 SRE Tooling (`bin/gift-ops`, `crates/gift-ops-core`)**: Hardened Day-2 operations, telemetry export, chaos/PITR workflows, and SBOM/provenance workflows.
- **6th Flagship E2E Showcase (`examples/v1_showcase/06_crypto_ledger_e2e.gift`)**: Added a self-contained authenticated crypto vault ledger combining wire-tagged structs (`AuthTag`, `VaultLedger`), `match` tier fee dispatch, bounded `for` loops, inline `always`/`keep`/`never` contracts, and branchless constant-time 256-bit tag verification (`giftc run` exit `998`, verified across `giftc check`, `giftc verify`, Linux ELF64, Node.js Wasm32, Cranelift, PE64, Mach-O64, and Rust-0).

### Changed

- **Browser Playground (`playground/index.html`, `playground/README.md`)**: Upgraded the offline zero-CDN playground from legacy `0.1.0` P-1 22-keyword syntax to **Gift `v0.2.0` Clean Spec v1.0 (21-word lexicon: 17 global + 2 contextual + 2 loop-only)**, added `#` wire-tag and bitwise/implication operator lexing (`#`, `^`, `&`, `<<`, `>>`, `==>`, `<==>`), and replaced stale presets with 5 live compiler-verified `examples/v1_showcase/` presets (defaulting to `06_crypto_ledger_e2e.gift`).
- **Synchronized Top-Level Governance Docs**: Updated `OPEN_GAPS.md`, `PROJECT_STATUS.md`, `ROADMAP.md`, and `CHANGELOG.md` to reflect Wave 24–25 engineering reality and explicit L3/CI boundaries.

## [0.2.0] - 2026-11-30 (Waves 22–24)

### Added

- **Wave 24 — 14-Track Total P0/P1 Red-Team Purge**:
  - Upgraded Wall 2 verification to real cryptographic **`GFC3-CERT-v1`** proof-certificate verification and substantive logic across all **12 `#![no_std]` microkernels** (`tcb/gift-mk-*`), with **0 external dependencies** in Wall 2 (`gift-tcb-core`, `tcb/gift-mk-*`, `gift-verdict-mux`, `bin/gift-verifier`).
  - Achieved **4/4 semantic parity** across Linux x86-64 ELF64, Cranelift (`--target cranelift`), Wasm32 (`--target wasm`), and Masterpiece Rust-0 (`--target rust0`).
  - Wired real type checking (`gift-typeck`), linear memory/Perceus checking (`gift-mem`), capability/effect checking (`gift-effect`), and VCGen (`gift-verify`), and activated live `egg`, `blake3`, and `wasm-encoder` passes in Wall 1.
  - Upgraded all **58 `std/*.gift`** modules and **9 `compiler/zone_{a,b,c}/*.gift`** bootstrap sources; purged ICU4X completely.
- **Wave 22–23 — Full Anti-NIH Industrial Wheel Stack & Release Size Optimization**:
  - Enabled audited industrial wheels by default in Wall 1 (`cranelift-*`, `wasm-encoder`, `wasmparser`, `egg`, `blake3`, `lsp-types`, `serde`, `serde_json`, `toml`, `clap`, `miette`) while preserving `--no-default-features` for 0-dep Tier-1 bootstrap and keeping Wall 2 strictly 0-dep and air-gapped.
  - Applied L1–L4 release size optimization (`12M -> 3.1M` `giftc`, `302 KB` stripped / `132 KB` xz `gift-verifier`) and source-faithful Rust-0 variable naming and struct lowering.
- **All 5/5 `λ_GUA` Lower-Bound-Saturated Optimal Algorithms (LIVE & Unit-Tested in Rust 2024)**:
  1. **SSA Chordal `O(|V| + |E|)` LexBFS-PEO Exact Coloring** (`crates/gift-codegen/src/ssa_graph_color.rs`: `lex_bfs_peo`, `is_perfect_elimination_order`, `color_chordal_ssa_peo`, paired with George-Appel IRC `allocate_registers_irc` and `verify_irc_coloring`).
  2. **On-Demand Local CEGAR Packed-Octagon (`±x ± y <= c`) Domain Lifting** (`crates/gift-verify/src/range_cert.rs`: `OctagonZone`, `DEFAULT_OCTAGON_FUEL`, `lift_cegar_octagon_refinement`).
  3. **Fixed-Degree `d` AARA Binomial-Basis LP Cost Semantics** (`crates/gift-verify/src/smtlib.rs`: `AaraBinomialPotential`, `AaraCostConstraint`, `AaraCostCertificate`, `verify_aara_binomial_cost_bound`).
  4. **CALM 3-Tier Automatic RTT Lower-Bound Synthesis** (`crates/gift-effect/src/persisted_cps.rs`: `CalmRttTier`, `classify_effect_label_tier`, `CalmSynthesisVerdict`, `synthesize_calm_rtt_tier` for `0 RTT` monotone / `0 RTT` Escrow bounded / `>= 1 RTT` coordination barriers).
  5. **Zero-Proof-Tax Principal Inference** (`crates/gift-typeck/src/jpi5.rs`: `Multiplicity::{Zero, One, Omega}`, `PrincipalJudgment`, `infer_zero_tax_principal`).
- **Shared `gift-ir::unified_kernel` (`crates/gift-ir/src/unified_kernel.rs`, `501` LOC)**:
  - Unified `UnionFind`, `MonotoneLattice` (`Lattice` + `solve_monotone_fixed_point` / `FixedPointOutcome`), `ClosedInterval`, and `node_operand_ids` across `egraph`, `sccp_gvn_licm`, `alias_escape_sroa`, `liveness_layout`, `structurizer`, `sea_of_nodes_gcm`, `loop_opt`, `ipo_inliner`, `polyhedral_vec`, `persisted_cps_emit`, `jpi5`, and `congruence_euf_arith` (plus `isel_sched` and `range_cert`).
- **Star-11 Clean Spec v1.0 Overhaul Across 27 Rust 2024 Crates**:
  - Re-architected the workspace into 27 Rust 2024 crates (`MSRV 1.100`, `resolver = "3"`, `27/27` `#![forbid(unsafe_code)]`, `0` cycles, `0` Layer-2 lateral edges):
    - **11 Core Crates (`crates/`)**: `gift-tcb-core`, `gift-ir`, `gift-syntax`, `gift-typeck`, `gift-mem`, `gift-effect`, `gift-verify`, `gift-codegen`, `gift-runtime`, `gift-lsp`, and `gift-ops-core`.
    - **13 Wall 2 TCB Crates (`tcb/`)**: 12 `#![no_std]` microkernels (`gift-mk-src-za`, `gift-mk-memir`, `gift-mk-mach-rv64`, `gift-mk-mach-a64`, `gift-mk-mach-x86`, `gift-mk-mach-wasm`, `gift-mk-epoch-lens`, `gift-mk-gpu-spirv`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp`, `gift-mk-mpk-x86`, `gift-mk-crypto-ct`) plus `gift-verdict-mux`.
    - **3 CLI Binaries (`bin/`)**: `giftc`, `gift-verifier`, and `gift-ops`.
  - Locked the 21-word Clean Spec v1.0 (`202` expanded BNF rules, `0` LL(1) conflicts, `128-bit` `UpqNode` IR with `101` opcodes, `17` byte-exact wire structs, `98` diagnostics, and `64/64` adversarial Red-Team vectors in `tests/redteam/manifest_check.rs`).
- **Multi-Target Native, Wasm32, SPIR-V & Handcrafted Rust-0 Backends (`crates/gift-codegen`)**:
  - Supported Linux x86-64 ELF64, Cranelift host/cross objects, Windows x86-64 PE32+ (`.exe`), Linux AArch64 ELF64, macOS ARM64 Mach-O64, Linux RISC-V 64 ELF64, Wasm32 (`wasm-encoder` + `wasmparser`), SPIR-V GPU bytecode, Handcrafted Rust-0 (`giftc eject`), and 4-language polyglot bindgen (`rust` | `ts` | `python` | `wit`).
- **Representation Inspection (`giftc inspect`) & Differential Oracle Verification (`--verify-diff`)**:
  - Added `giftc inspect <file.gift>` and `giftc build --verify-diff` against the deterministic `UpqVm` oracle (`crates/gift-runtime/src/diff_oracle.rs`).
- **Lean 4.36.0 Formal Proof Library (`proofs/lean4/`)**:
  - Expanded to **93 modules / 1,790 theorems (`1,745` public + `45` private) / `0 sorry` / `0 admit` / `0 custom axiom`** (`L1` abstract-model proofs).

### Changed

- **Cumulative Waves 14–18 Net Code Reduction (`121,597 -> 81,962` LOC across `crates+bin`, `-39,635` net LOC, `-32.6%`)**:
  - Unified duplicate lattice, union-find, interval, and operand-extraction paths onto `gift-ir::unified_kernel`, compressed `opt.rs`, `regalloc.rs`, and `wasm_spirv.rs` into thin compatibility facades, and deduplicated `rust0_masterpiece.rs` while keeping Wall 2 `tcb/` isolated.
- Consolidated preflight enforcement under [scripts/verify_v02_world_standard.py](scripts/verify_v02_world_standard.py) and [justfile](justfile) (`just wave0-gate`).

### Removed / Archived

- Archived the legacy v0.1 14-crate workspace snapshot under `archive/v0.1-14crate-94d27b90` and removed superseded legacy directories (`examples/basics/`, `.github/workflows/rust-lean-ci.yml`) from the active v0.2.0 workspace.

## [0.1.0] - 2026-11-27

First public release candidate establishing the initial Gift P-1 surface grammar, 11-crate Rust 2024 workspace, 21 `sota-wheels` ecosystem dependencies, 9-pass Rust-0 codegen pipeline, `{syn, sha2}` Wall 2 verifier, 67 Lean 4.36.0 proof modules (`1,794` theorems, `0 sorry`), and 8-gate CI preflight.

### Added

- **P-1 LL(1) Surface Grammar**: Frozen 22-keyword surface (`ADR-072`/`ADR-074`), 80 tokens, 150 conflict-free LL(1) productions, 7 literal forms, and Unicode NFC / Bidi security guards.
- **11-Crate Rust 2024 Workspace**: Initial `#![forbid(unsafe_code)]` workspace (`gift-numerics`, `gift-codec`, `gift-security`, `gift-kernel-checker`, `gift-vm`, `gift-runtime-ledger`, `gift-v1-frontend`, `gift-verifier`, `gift-ops`, `gift-client-wasm`, `gift-cli`) with `21/21` `sota-wheels` dependencies and 9-pass Rust-0 codegen.
- **Lean 4.36.0 Formal Proof Library (Initial Release)**: 67 leaf proof modules across 7 domains (`0 sorry`, `0 admit`, `0 custom axiom`).
- **CI Static Gates & Diátaxis Governance**: 8 Python preflight gates, single diagnostics registry, and separated manual docs vs. generated projections.

## [0.1.0-preview] - 2026-11-27

Initial pre-release baseline establishing the single-spine compiler architecture, 11-crate Rust 2024 workspace, initial 57 Lean 4.36.0 proof modules, and static SSOT verification scripts.
