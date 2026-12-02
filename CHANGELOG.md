> **Language**: **English** | [简体中文](docs/i18n/zh-CN/CHANGELOG.md)

# Changelog

All notable changes to Gift are documented in this file.

The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning 2.0.0](https://semver.org/). Version entries record changes at the time. See [project status](PROJECT_STATUS.md) for the current checkout and the [release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) for publication status.

## [0.3.0] - Technical Preview

The preview includes compound-value code generation and generic instantiation, 63 standard-library modules, bilingual documentation, and additional verifier and runtime checks. The technical notes describe the available evidence, license scopes, and open gaps. [Gift v0.3.0 technical release notes](docs/releases/v0.3.0.md)

## Engineering Baseline After 0.2.0

This section records the earlier development baseline. See the 0.3.0 entry for the current decisions and verification scope.

### Added

- **Lean 4.36.0 L2 Wire/IR Refinement (`95` modules / `1,820` theorems)**:
  - Added `proofs/lean4/Gift/Refinement/Gfc3WireRefinement.lean` and `proofs/lean4/Gift/Refinement/BackendBisimulation.lean`, bringing the verified Lean 4.36.0 library to **95** modules and **1,820** theorems (**1,771** public + **49** private; `lake build` **193** jobs, `lake exe axiom-check` **27,337** declarations, `0 sorry`, `0` custom `axiom`), spanning **L1 Abstract Model** + **L2 Wire/IR Refinement** (L3 mechanical Rust extraction remains open in [OPEN_GAPS.md](OPEN_GAPS.md)).
- **6/6 Live Cross-Target Showcase Matrix (`61/61` Checks PASS)**:
  - Expanded `examples/v1_showcase/` to **6** programs (`01_payment_ledger`, `02_fib_compute`, `03_outcome4_async`, `04_ct_mac`, `05_multifile_stdlib_app` linking `std.core.{math,num}` with `9/17` tree-shaking, `06_crypto_ledger_e2e`) verified by [`scripts/verify_cross_target_live.py`](scripts/verify_cross_target_live.py): **61/61** live checks PASS across x86_64 ELF64 live, Node Wasm32 live, `rustc -O3 -D warnings` Rust-0 live, Cranelift, AArch64, RISC-V 64, Mach-O64 ad-hoc SHA-256 `LC_CODE_SIGNATURE`, PE32+, and Wall 2 GFC3 (`10,168/10,168` exhaustive 1-bit tamper rejection).
- **Stage-1/Stage-2 Self-Hosting Bootstrap (`10/10` `compiler/**/*.gift`)**:
  - Added `compiler/bootstrap_driver.gift` and [`scripts/verify_bootstrap.py`](scripts/verify_bootstrap.py): all **10/10** `compiler/**/*.gift` modules pass `giftc check`, producing identical 4-target deterministic verdict `108` and bit-exact Pass 1 == Pass 2 SHA-256 across `elf64`, `wasm`, `gfc3`, and `rust0` (full compiler self-compilation replacing Rust `giftc` remains open in `GAP-V3-02`).
- **Runtime, Stdlib, Wall 2 TCB, SRE Ops, LSP & Editor Closure**:
  - Delivered **58/58** real `std/*/*.gift` domain modules, **Wall 2 TCB** enforcing hard security invariants (`0` external deps, `#![no_std]`, `#![forbid(unsafe_code)]`, `0` inline tests; zero arbitrary LOC/SLOC caps), and 12 real micro-kernels wired in `gift-verifier --self-test`.
  - Added `gift-runtime` production primitives (`GenerationalArena`, `OsIoHost`, `StructuredScheduler`), **Day-2 SRE `gift-ops`** (`GFTREC01`, `/metrics`, `/livez`/`/readyz`, `doctor`), **polyglot `Secret` redaction**, full **LSP 3.17** IDE suite, and **VS Code extension v1.0**.

## [0.2.0] - 2026-11-30

### Added

- **All 5/5 `λ_GUA` Lower-Bound-Saturated Optimal Algorithms (LIVE & Unit-Tested in Rust 2024)**:
  1. **SSA Chordal `O(|V| + |E|)` LexBFS-PEO Exact Coloring** (`crates/gift-codegen/src/ssa_graph_color.rs`: `lex_bfs_peo`, `is_perfect_elimination_order`, `color_chordal_ssa_peo`, paired with George-Appel IRC `allocate_registers_irc` and `verify_irc_coloring`).
  2. **On-Demand Local CEGAR Packed-Octagon (`±x ± y <= c`) Domain Lifting** (`crates/gift-verify/src/range_cert.rs`: `OctagonZone`, `DEFAULT_OCTAGON_FUEL`, `lift_cegar_octagon_refinement`).
  3. **Fixed-Degree `d` AARA Binomial-Basis LP Cost Semantics** (`crates/gift-verify/src/smtlib.rs`: `AaraBinomialPotential`, `AaraCostConstraint`, `AaraCostCertificate`, `verify_aara_binomial_cost_bound`).
  4. **CALM 3-Tier Automatic RTT Lower-Bound Synthesis** (`crates/gift-effect/src/persisted_cps.rs`: `CalmRttTier`, `classify_effect_label_tier`, `CalmSynthesisVerdict`, `synthesize_calm_rtt_tier` for `0 RTT` monotone / `0 RTT` Escrow bounded / `>= 1 RTT` coordination barriers).
  5. **Zero-Proof-Tax Principal Inference** (`crates/gift-typeck/src/jpi5.rs`: `Multiplicity::{Zero, One, Omega}`, `PrincipalJudgment`, `infer_zero_tax_principal`).
- **Shared `gift-ir::unified_kernel` (`crates/gift-ir/src/unified_kernel.rs`, `501` LOC)**:
  - Unified `UnionFind`, `MonotoneLattice` (`Lattice` + `solve_monotone_fixed_point` / `FixedPointOutcome`), `ClosedInterval`, and `node_operand_ids` across `egraph`, `sccp_gvn_licm`, `alias_escape_sroa`, `liveness_layout`, `structurizer`, `sea_of_nodes_gcm`, `loop_opt`, `ipo_inliner`, `polyhedral_vec`, `persisted_cps_emit`, `jpi5`, and `congruence_euf_arith` (plus `isel_sched` and `range_cert`).
- **Dual-Wall Clean Spec v1.0 Overhaul Across 27 Crates**:
  - Re-architected the workspace into 27 Rust 2024 crates (`MSRV 1.100`, `resolver = "3"`, `#![forbid(unsafe_code)]`, deterministic `BTreeMap`/`BTreeSet` data structures with zero `HashMap`/`RandomState`), pairing a strict zero-external-dep Wall 2 TCB (`15` crates) with Wall 1 (`12` crates, supporting both `--no-default-features` self-contained builds and feature-gated Cranelift/Wasm/CLI libraries in `Cargo.lock`):
    - **11 Core Crates (`crates/`)**: `gift-tcb-core`, `gift-ir`, `gift-syntax`, `gift-typeck`, `gift-mem`, `gift-effect`, `gift-verify`, `gift-codegen`, `gift-runtime`, `gift-lsp`, and `gift-ops-core`.
    - **13 Wall 2 TCB Crates (`tcb/`)**: 12 `#![no_std]` microkernels (`gift-mk-src-za`, `gift-mk-memir`, `gift-mk-mach-rv64`, `gift-mk-mach-a64`, `gift-mk-mach-x86`, `gift-mk-mach-wasm`, `gift-mk-epoch-lens`, `gift-mk-gpu-spirv`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp`, `gift-mk-mpk-x86`, `gift-mk-crypto-ct`) plus `gift-verdict-mux`.
    - **3 CLI Binaries (`bin/`)**: `giftc`, `gift-verifier`, and `gift-ops`.
  - Locked the 21-word Clean Spec v1.0 (`202` expanded BNF rules, `0` LL(1) conflicts, `128-bit` `UpqNode` IR with `101` opcodes, `17` byte-exact wire structs, `98` diagnostics, and `64/64` adversarial Red-Team vectors in `tests/redteam/manifest_check.rs`), verified by [spec/machine/check_clean_spec.py](spec/machine/check_clean_spec.py) and [scripts/verify_v02_world_standard.py](scripts/verify_v02_world_standard.py).
  - Published architectural standards [docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md](docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md), [docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md](docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md), [docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md](docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md), and [docs/architecture/MULTI_TARGET_CODEGEN_STANDARD.md](docs/architecture/MULTI_TARGET_CODEGEN_STANDARD.md).
- **0-`rustc` 8-Target Native, Wasm32, SPIR-V & Handcrafted Rust-0 Backends (`crates/gift-codegen`)**:
  - Direct machine-code, bytecode, and Rust-0 emission from `UpqModule` without invoking `rustc` (measured on `examples/v1_showcase/02_fib_compute.gift`):
    - **Linux x86-64 ELF64** (`--target elf64`, `4,513 B`, `crates/gift-codegen/src/elf64.rs` + `x86_64.rs`)
    - **Windows x86-64 PE32+ `.exe`** (`--target pe64`, `2,048 B`, `crates/gift-codegen/src/pe64.rs`)
    - **Linux AArch64 ELF64** (`--target aarch64-elf64`, `4,608 B`, `crates/gift-codegen/src/aarch64.rs`)
    - **macOS ARM64 Mach-O64** (`--target aarch64-macho64`, `49,152 B`, `crates/gift-codegen/src/macho64.rs`)
    - **Linux RISC-V 64 ELF64** (`--target riscv64-elf64`, `4,700 B`, `crates/gift-codegen/src/riscv64.rs`)
    - **Deterministic WebAssembly 32 (`Wasm-Det`)** (`--target wasm`, `252 B`, `crates/gift-codegen/src/wasm_emit.rs`)
    - **SPIR-V GPU Bytecode** (`--target spirv`, `876 B`, `crates/gift-codegen/src/spirv_emit.rs`)
    - **Handcrafted Rust-0 (Rust 2024)** (`--target rust0`, `2,843 B` with `2` `VerifiedRange` certs and real parameter names, `crates/gift-codegen/src/rust0_masterpiece.rs`)
- **Complete 12-Pass Optimization & Synthesis Pipeline (`crates/gift-ir`, `crates/gift-verify`, `crates/gift-effect`, `crates/gift-codegen`)**:
  - Wired the deterministic 12-pass pipeline: `IPO L1i Inliner -> SCCP/GVN/LICM -> E-Graph -> Click GCM -> Polyhedral GCD/Banerjee + SLP -> Pettis-Hansen -> LexBFS-PEO Chordal & George-Appel IRC -> ReprSynth -> VerifiedRange/CEGAR Octagon Proof Erasure -> Native AVX2/NEON + PersistedCps/CALM + Handcrafted Rust-0`.
- **3-Zone Ejectable Rust 2024 Workspace (`giftc eject`) & 4-Language Polyglot Bindgen (`giftc bindgen`)**:
  - Added `giftc eject` for 3-Zone ejectable Rust 2024 workspace generation and automated soundness auditing (`emit_masterpiece_rust0`, `emit_single_crate_rust0`, `audit_rust0_masterpiece` in `crates/gift-codegen/src/rust0_masterpiece.rs`) with `VerifiedRange` proof erasure and preserved parameter names.
  - Added 4-language polyglot FFI binding generation via `giftc bindgen --lang rust|ts|python|wit` (`crates/gift-codegen/src/rust_bindgen.rs`, `crates/gift-codegen/src/polyglot_bindgen.rs`).
- **Representation Inspection (`giftc inspect`) & Differential Oracle Verification (`--verify-diff`)**:
  - Added `giftc inspect <file.gift>` to inspect compiler-synthesized representations (`ReprSynth`), `VerifiedRange` proof-erasure certificates, and optimization passes per the Observability Symmetry Law.
  - Added `--verify-diff` on `giftc build` to cross-check semantic equivalence of compiled outputs against the deterministic `UpqVm` oracle (`crates/gift-runtime/src/diff_oracle.rs`).
- **Wall 2 Zero-Dependency TCB (`L2`) & 93 Lean 4.36.0 Proof Modules (`L1`)**:
  - Delivered `crates/gift-tcb-core` (`1,695 / 2,000 SLOC`, `#![no_std]`, out-degree `0`, `GFC3-v1` proof-certificate verifier + SHA-256 kernel), `tcb/gift-verdict-mux` (`158 / 220 SLOC`), `bin/gift-verifier` (`315 / 400 SLOC`), and all 12 `#![no_std]` `tcb/gift-mk-*` microkernels (`182–349 / 450 SLOC` each), mechanically enforced by [scripts/check_tcb_sloc.py](scripts/check_tcb_sloc.py) and [scripts/check_star11_dag.py](scripts/check_star11_dag.py).
  - Expanded the Lean 4.36.0 formal proof library under `proofs/lean4/` to **93 modules / 1,736 public theorems / `0 sorry` / `0 admit` / `0 custom axiom`** (`L1` abstract-model proofs; expanded to 95 modules / 1,820 theorems with L2 Wire/IR Refinement).
- **Deterministic `UpqVm`, `58` `std.*` Modules, `9` Bootstrap Sources & `4` Showcase Programs**:
  - Added deterministic `UpqVm` execution, `SimRuntime` (`GFTREC01`), and deny-by-default `CapabilityGate` flags (`--allow-net`, `--allow-fs`, `--allow-clock`, `--allow-env`, `--allow-ai`) in `crates/gift-runtime`.
  - Populated `58` standard library modules under `std/`, `9` 3-zone bootstrap compiler files under `compiler/` (`zone_a`, `zone_b`, `zone_c`), and `4` showcase programs under `examples/v1_showcase/` (`01_payment_ledger.gift`, `02_fib_compute.gift`, `03_outcome4_async.gift`, `04_ct_mac.gift`).
  - Wired unified developer and ops CLIs: `giftc` (`build` with `--verify-diff`, `check`, `run`, `verify`, `inspect`, `eject`, `doctor`, `test`, `fmt`, `doc`, `lint`, `fix`, `lsp`, `pkg`, `compat-check`, `bindgen`, `mcp`), `gift-verifier` (`--gates`, `--self-test`, `--verify-gfc3`), and `gift-ops` (`pkg`, `sysroot`, `ddc`, `publish`, `pitr`, `chaos`, `telemetry`, `sbom`, `calibrate`).

### Changed

- **Cumulative Net Code Reduction (`121,597 -> 81,962` LOC across `crates+bin`, `-39,635` net LOC, `-32.6%`)**:
  - Unified duplicate lattice, union-find, interval, and operand-extraction paths onto `gift-ir::unified_kernel`, compressed `opt.rs` (`1,396 -> 344` LOC), `regalloc.rs` (`924 -> 249` LOC), and `wasm_spirv.rs` (`610 -> 159` LOC) into thin compatibility facades, deduplicated `rust0_masterpiece.rs` (`5,106 -> 3,654` LOC), and applied table-driven ISA/frontend compression while keeping Wall 2 `tcb/` untouched.
- Isolated Wall 2 (`crates/gift-tcb-core`, `tcb/*`, `bin/gift-verifier`) with `0` external Cargo dependencies while enabling feature-gated third-party libraries (Cranelift, Wasm encoder/parser, `egg`, `blake3`, `clap`, `miette`, `lsp-types`, `serde`, `toml`) on Wall 1 (`Cargo.toml`, `Cargo.lock`).
- Consolidated repository documentation under the [five-plane documentation architecture](docs/governance/DOCS_ARCHITECTURE.md), with deterministic projections and [Git provenance for retired material](docs/archive/README.md).
- Consolidated preflight enforcement under [scripts/verify_v02_world_standard.py](scripts/verify_v02_world_standard.py) and [justfile](justfile).

### Removed / Archived

- Archived the predecessor 14-crate workspace snapshot (`94d27b90`) in Git provenance and removed superseded legacy tutorial directories and the retired CI workflow (`.github/workflows/rust-lean-ci.yml`) from the active `v0.2.0` workspace.

## [0.1.0] - 2026-11-27

First public release candidate establishing the initial Gift P-1 surface grammar, 11-crate Rust 2024 workspace, 21 `sota-wheels` ecosystem dependencies, 9-pass Rust-0 codegen pipeline, `{syn, sha2}` Wall 2 verifier, 67 Lean 4.36.0 proof modules (`1,794` theorems, `0 sorry`), and 8-gate CI preflight.

### Added

- **P-1 LL(1) Surface Grammar**: Frozen 22-keyword surface (`ADR-072`/`ADR-074`), 80 tokens, 150 conflict-free LL(1) productions, 7 literal forms, and Unicode NFC / Bidi security guards.
- **11-Crate Rust 2024 Workspace**: Initial `#![forbid(unsafe_code)]` workspace (`gift-numerics`, `gift-codec`, `gift-security`, `gift-kernel-checker`, `gift-vm`, `gift-runtime-ledger`, `gift-v1-frontend`, `gift-verifier`, `gift-ops`, `gift-client-wasm`, `gift-cli`) with `21/21` `sota-wheels` dependencies and 9-pass Rust-0 codegen.
- **Lean 4.36.0 Formal Proof Library (Initial Release)**: 67 leaf proof modules across 7 domains (`0 sorry`, `0 admit`, `0 custom axiom`).
- **CI Static Gates & Diátaxis Governance**: 8 Python preflight gates, single diagnostics registry, and separated manual docs vs. generated projections.

## [0.1.0-preview] - 2026-11-27

Initial pre-release baseline establishing the single-spine compiler architecture, 11-crate Rust 2024 workspace, initial 57 Lean 4.36.0 proof modules, and static SSOT verification scripts.
