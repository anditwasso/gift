# Gift Verified Footprints & Reproducible Benchmarks (`v0.2.0`)

This document records **reproducible `v0.2.0` binary size footprints and timing commands** for the Star-11 workspace. To avoid split conflicting tables:
- **Live Crate Topology, External Dependencies & Wall 2 TCB SLOC**: generated automatically in [`SYSTEM_SNAPSHOT.md`](docs/generated/SYSTEM_SNAPSHOT.md#workspace-topology).
- **12-Pass Mid-End Pipeline & Target Comparison**: maintained canonically in [`docs/architecture/README.md`](docs/architecture/README.md) and [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md#3-unified-single-entry-passmanager--middle-end-wheels-gift-ir).

---

## 1. Recorded `--no-default-features` Release Binary Footprints

These are historical footprints from before Wall 1 enabled industrial features by default. Measure the current checkout using the commands below and record the revision, target, profile, and resolved features with the result. [Build profiles](docs/reference/TOOLCHAIN.md#2-build-feature-profiles-wall-1-dual-lane-vs-wall-2-zero-dep)

| Measurement Artifact (`--no-default-features`) | Recorded Release Size | Profile Notes & Authority Pointer |
| :--- | ---: | :--- |
| **`target/release/giftc`** | **~1.9 MB** | Historical compiler/runtime/bindgen baseline. [Current workspace snapshot](docs/generated/SYSTEM_SNAPSHOT.md) |
| **`target/release/gift-verifier`** | **~501 KB** | Air-gapped Wall 2 TCB verifier (`0` external crates in all profiles; [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md)). |
| **`target/release/gift-ops`** | **~667 KB** | Standalone ops/SBOM/DDC binary baseline (`GAP-V3-04` scope in [`CLI_REFERENCE.md`](docs/reference/CLI_REFERENCE.md)). |

> Default builds (`cargo build --release --locked -p giftc`) include Wall 1 feature-gated industrial dependencies (`cranelift-*`, `wasm-*`, `egg`, `blake3`, `clap`, `miette`, `serde`, `lsp-types`); `gift-verifier` remains strictly zero external dependencies in all profiles.

---

## 2. Reproducible Benchmark & Inspection Commands

```sh
# 1. Measure release binary sizes with defaults disabled for the selected packages
cargo build --release --locked --no-default-features -p giftc -p gift-verifier -p gift-ops
ls -lh target/release/giftc* target/release/gift-verifier* target/release/gift-ops*

# 2. Inspect compiler IR and optimization counters, including Wall 1 range records
cargo run --release --locked -p giftc -- inspect examples/v1_showcase/02_fib_compute.gift

# 3. Verify 0-diff optimization equivalence on UpqVm and emit native/wasm/rust0 artifacts
cargo run --release --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target elf64 -o target/fib.out --verify-diff
cargo run --release --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target wasm -o target/fib.wasm --verify-diff
```

For cross-target machine verification gates (`--verify-diff`, `audit_rust0_masterpiece == 10_000`, `validate_wasm_binary`), see [`MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md §8`](docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md#8-unified-mechanical-verification-gate-matrix) and [`scripts/README.md`](scripts/README.md).

For a performance comparison, pin the revisions, machine and target, compiler and options, workload, warmup, samples, and statistic. Verify final values and separately record observable effects before comparing speed. Declare whether allocation, stack and artifact size are measured, derived or fixture inputs, with units and method. Handwritten comparisons can isolate a design choice. A compiler claim needs the emitted artifact and equivalent execution on the claimed target. [Rust-0 evidence boundary](docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary)
