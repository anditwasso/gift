> **Language**: **English** | [简体中文](docs/i18n/zh-CN/BENCHMARKS.md)

# Gift Verified Footprints & Reproducible Benchmarks (`v0.2.0`)

This document records **reproducible `v0.2.0` binary size footprints, baseline cross-target verification results, and timing commands** for the Gift Workspace. To avoid split conflicting tables:
- **Live Crate Topology, External Dependencies & Wall 2 TCB SLOC**: generated automatically in [`SYSTEM_SNAPSHOT.md`](docs/generated/SYSTEM_SNAPSHOT.md#workspace-topology).
- **12-Pass Mid-End Pipeline & Target Comparison**: maintained canonically in [`docs/architecture/README.md`](docs/architecture/README.md) and [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md#3-unified-single-entry-passmanager--middle-end-wheels-gift-ir).

---

## 1. Recorded `--no-default-features` Release Binary Footprints

These are historical footprints from before Wall 1 enabled industrial features by default. Measure the current checkout using the commands below and record the revision, target, profile, and resolved features with the result. [Build profiles](docs/reference/TOOLCHAIN.md#2-build-feature-profiles-wall-1-dual-lane-vs-wall-2-zero-dep)

| Measurement Artifact (`--no-default-features`) | Recorded Release Size | Profile Notes & Authority Pointer |
| :--- | ---: | :--- |
| **`target/release/giftc`** | **~1.9 MB** | Historical compiler/runtime/bindgen baseline. [Current workspace snapshot](docs/generated/SYSTEM_SNAPSHOT.md) |
| **`target/release/gift-verifier`** | **~501 KB** | Air-gapped Wall 2 TCB verifier (`0` external crates in all profiles; 15/15 SLOC budgets; 12 real micro-kernels wired in `--self-test`; [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md)). |
| **`target/release/gift-ops`** | **~667 KB** | Standalone Day-2 SRE ops/SBOM/DDC binary baseline (`GFTREC01`, `/metrics`, `/livez`/`/readyz`, `doctor`; `GAP-V3-04` scope in [`CLI_REFERENCE.md`](docs/reference/CLI_REFERENCE.md)). |

> Default builds (`cargo build --release --locked -p giftc`) include Wall 1 feature-gated industrial dependencies (`cranelift-*`, `wasm-*`, `egg`, `blake3`, `clap`, `miette`, `serde`, `lsp-types`); `gift-verifier` remains strictly zero external dependencies in all profiles.

---

## 2. Verified Baseline Live Execution & Determinism Matrix

- **Cross-Target Showcase (`scripts/verify_cross_target_live.py`)**: **6/6** `examples/v1_showcase/*.gift` (`01_payment_ledger`, `02_fib_compute`, `03_outcome4_async`, `04_ct_mac`, `05_multifile_stdlib_app` linking `std.core.{math,num}` with `9/17` tree-shaking, `06_crypto_ledger_e2e`) achieve **61/61 live cross-target checks PASS** across:
  - Live native Linux x86-64 ELF64 execution, live Node Wasm32 `WebAssembly.instantiate`, and live `rustc -O3 -D warnings` Rust-0 execution;
  - Cranelift ELF64 object, AArch64 ELF64, RISC-V 64 ELF64, Mach-O64 ad-hoc SHA-256 `LC_CODE_SIGNATURE`, and PE32+ binary-format verification;
  - Wall 2 `GFC3-v1` certificate verification + **`10,168/10,168`** exhaustive 1-bit tamper rejection.
- **Stage-1/Stage-2 Bootstrap (`scripts/verify_bootstrap.py`)**: **10/10** `compiler/**/*.gift` modules pass `giftc check`; `compiler/bootstrap_driver.gift` achieves identical 4-target deterministic verdict **`108`** across native `elf64`, `rust0`, Node `wasm`, and `UpqVm`, with bit-exact **Pass 1 == Pass 2 SHA-256** reproducibility across `elf64`, `wasm`, `gfc3`, and `rust0`.
- **Lean 4.36.0 Formal Kernel (`proofs/lean4/`)**: **95** modules, **1,820** theorems (**1,771** public + **49** private; `lake build` **193** jobs, `lake exe axiom-check` **27,337** decls, `0 sorry`, `0` custom `axiom`), covering L1 Abstract Model + L2 Wire/IR Refinement (`Gfc3WireRefinement.lean`, `BackendBisimulation.lean`).

---

## 3. Reproducible Benchmark & Inspection Commands

```sh
# 1. Measure release binary sizes with defaults disabled for the selected packages
cargo build --release --locked --no-default-features -p giftc -p gift-verifier -p gift-ops
ls -lh target/release/giftc* target/release/gift-verifier* target/release/gift-ops*

# 2. Inspect compiler IR and optimization counters, including Wall 1 range records
cargo run --release --locked -p giftc -- inspect examples/v1_showcase/02_fib_compute.gift

# 3. Verify 0-diff optimization equivalence on UpqVm and emit native/wasm/rust0 artifacts
cargo run --release --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target elf64 -o target/fib.out --verify-diff
cargo run --release --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target wasm -o target/fib.wasm --verify-diff

# 4. Run the full 61/61 live cross-target showcase matrix and Stage-1/Stage-2 bootstrap check
python3 -B scripts/verify_cross_target_live.py
python3 -B scripts/verify_bootstrap.py
```

For cross-target machine verification gates (`--verify-diff`, `audit_rust0_masterpiece == 10_000`, `validate_wasm_binary`), see [`MULTI_TARGET_CODEGEN_STANDARD.md §8`](docs/architecture/MULTI_TARGET_CODEGEN_STANDARD.md#8-unified-mechanical-verification-gate-matrix) and [`scripts/README.md`](scripts/README.md).

For a performance comparison, pin the revisions, machine and target, compiler and options, workload, warmup, samples, and statistic. Verify final values and separately record observable effects before comparing speed. Declare whether allocation, stack and artifact size are measured, derived or fixture inputs, with units and method. Handwritten comparisons can isolate a design choice. A compiler claim needs the emitted artifact and equivalent execution on the claimed target. [Rust-0 evidence boundary](docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary)
