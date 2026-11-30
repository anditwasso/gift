# Gift `v0.2.0` Benchmarks & Artifact Footprints

Reproducible engineering benchmark, binary footprint, Wall 2 Trusted Computing Base (TCB) SLOC, and compiler optimization report for **Gift `v0.2.0`** (Star-11 27-crate Rust 2024 workspace, MSRV `1.100`, `0` external crate dependencies).

Every number in this report corresponds directly to the checked-in `v0.2.0` Star-11 workspace and can be reproduced locally with the commands in [Reproducible Verification Commands](#reproducible-verification-commands).

---

## 1. 0-`rustc` Native & Wasm32 Binary Footprints

Measured on `examples/v1_showcase/02_fib_compute.gift` compiled directly from `UpqModule` via `giftc build` with zero external assembler, linker, or `rustc` invocation:

| Target Lane | CLI Flag (`--target`) | Output Format | Measured Size | Budget / Alignment Notes |
| :--- | :--- | :--- | ---: | :--- |
| **Linux x86-64** | `elf64` (`linux-x86_64`) | ELF64 executable | **4,763 B** (4.65 KiB) | `< 16 KiB` budget (`PASS`) |
| **Windows x86-64** | `pe64` (`win64`) | PE32+ `.exe` | **2,048 B** (2.00 KiB) | `< 16 KiB` budget (`PASS`) |
| **Linux AArch64** | `aarch64-elf64` (`linux-aarch64`) | ELF64 AArch64 executable | **4,608 B** (4.50 KiB) | `< 16 KiB` budget (`PASS`) |
| **macOS ARM64** | `aarch64-macho64` (`macho64`, `macos-arm64`) | Mach-O64 ARM64 executable | **49,152 B** (48.00 KiB) | 3 × 16 KiB Apple Silicon page-aligned segments |
| **WebAssembly 32** | `wasm` (`wasm32`) | Deterministic Wasm32 (`.wasm`) | **252 B** (0.25 KiB) | `< 16 KiB` budget (`PASS`) |

> **Note on macOS ARM64 (`49,152 B`)**: Apple Silicon (`arm64`) Mach-O executables require `16,384 B` (16 KiB) page alignment per load segment, yielding an exact minimum 3-page layout (`3 × 16,384 B = 49,152 B`). All other native and Wasm32 targets emit well below the `16 KiB` target ceiling.

---

## 2. Release Toolchain Binary Footprints

Built via `cargo build --release -p giftc -p gift-verifier -p gift-ops` across the 27-crate Star-11 workspace with **`0` external Cargo dependencies**:

| Binary | Crate Path | Role | Release Size | External Crates |
| :--- | :--- | :--- | ---: | ---: |
| `giftc` | `bin/giftc` | Compiler, optimizer, 6-lane backend (`elf64`, `pe64`, `aarch64-elf64`, `aarch64-macho64`, `wasm`, `rust0`), `UpqVm`, formatter, LSP/MCP, bindgen | **~1.9 MB** | `0` |
| `gift-verifier` | `bin/gift-verifier` | Independent Wall 2 4-Gate TCB auditor (`GFC3-v1` + 12 `#![no_std]` microkernels) | **~501 KB** | `0` |
| `gift-ops` | `bin/gift-ops` | Supply-chain, SBOM, DDC, sysroot, PITR, chaos, telemetry, and calibration CLI | **~667 KB** | `0` |

---

## 3. Wall 2 TCB SLOC Audit (`scripts/check_tcb_sloc.py`)

Non-empty, non-comment Rust source lines (SLOC) under `src/**/*.rs`, mechanically enforced against hard constitutional ceilings by `scripts/check_tcb_sloc.py`:

### Constitutional Core & Verifier Crates

| Crate | Path | Measured SLOC | Hard Budget | Headroom | `#![no_std]` | `#![forbid(unsafe_code)]` |
| :--- | :--- | ---: | ---: | ---: | :---: | :---: |
| `gift-tcb-core` | `crates/gift-tcb-core` (`5` files) | **1,695** | `<= 2,000` | `305` | Yes | Yes |
| `gift-verdict-mux` | `tcb/gift-verdict-mux` (`1` file) | **158** | `<= 220` | `62` | Yes | Yes |
| `gift-verifier` | `bin/gift-verifier` (`1` file) | **315** | `<= 400` | `85` | `std` CLI | Yes |

### 12 Independent `#![no_std]` TCB Microkernels (`<= 450 SLOC` each)

All 12 microkernels are strictly bounded to `182–349 / 450 SLOC` (`3,504 / 5,400 SLOC` combined), `#![no_std]`, `#![forbid(unsafe_code)]`, and `0` external dependencies:

| Microkernel Crate | Path | Measured SLOC | Hard Budget | Headroom |
| :--- | :--- | ---: | ---: | ---: |
| `gift-mk-crypto-ct` | `tcb/gift-mk-crypto-ct` | **343** | `<= 450` | `107` |
| `gift-mk-epoch-lens` | `tcb/gift-mk-epoch-lens` | **272** | `<= 450` | `178` |
| `gift-mk-gpu-spirv` | `tcb/gift-mk-gpu-spirv` | **349** | `<= 450` | `101` |
| `gift-mk-mach-a64` | `tcb/gift-mk-mach-a64` | **182** | `<= 450` | `268` |
| `gift-mk-mach-rv64` | `tcb/gift-mk-mach-rv64` | **332** | `<= 450` | `118` |
| `gift-mk-mach-wasm` | `tcb/gift-mk-mach-wasm` | **322** | `<= 450` | `128` |
| `gift-mk-mach-x86` | `tcb/gift-mk-mach-x86` | **324** | `<= 450` | `126` |
| `gift-mk-memir` | `tcb/gift-mk-memir` | **293** | `<= 450` | `157` |
| `gift-mk-mmio-svd` | `tcb/gift-mk-mmio-svd` | **259** | `<= 450` | `191` |
| `gift-mk-mpk-x86` | `tcb/gift-mk-mpk-x86` | **241** | `<= 450` | `209` |
| `gift-mk-rtic-srp` | `tcb/gift-mk-rtic-srp` | **336** | `<= 450` | `114` |
| `gift-mk-src-za` | `tcb/gift-mk-src-za` | **251** | `<= 450` | `199` |
| **Total Wall 2 TCB (15 crates)** | `gift-tcb-core` + `verdict-mux` + `verifier` + 12 `gift-mk-*` | **5,672** | `<= 8,020` | `2,348` |

---

## 4. Compiler Optimization Pipeline Summary

All IR optimization and register-allocation passes are implemented in pure, zero-dependency, `#![forbid(unsafe_code)]` Rust using deterministic `BTreeMap`/`BTreeSet` structures (zero `HashMap`/`RandomState` nondeterminism):

| Stage | Passes & Algorithms | Implementation |
| :--- | :--- | :--- |
| **1. Dataflow & Loop Invariants** | Sparse Conditional Constant Propagation (**SCCP**), Global Value Numbering (**GVN**), and Loop-Invariant Code Motion (**LICM**) over SSA `UpqModule` | `crates/gift-ir/src/sccp_gvn_licm.rs` |
| **2. Equality Saturation** | Deterministic **E-Graph** equality saturation with algebraic rewrites and cost-guided extraction | `crates/gift-ir/src/egraph.rs` |
| **3. Scheduling & Vectorization** | **Click Global Code Motion (GCM)**, **Polyhedral GCD / Banerjee** loop-dependence tests, and Superword-Level Parallelism (**SLP**) vectorization | `crates/gift-ir/src/opt.rs`, `crates/gift-ir/src/dom.rs` |
| **4. Liveness & Code Layout** | Exact dataflow liveness analysis and **Pettis-Hansen** profile/structure-guided basic-block layout | `crates/gift-ir/src/liveness_layout.rs` |
| **5. Register Allocation** | **Linear-Scan** fast allocator and **George-Appel Iterated Register Coalescing (IRC)** graph-coloring allocator | `crates/gift-codegen/src/regalloc.rs` |
| **6. Multi-Target Codegen** | Direct 0-`rustc` emitters (`x86_64.rs`, `elf64.rs`, `pe64.rs`, `aarch64.rs`, `macho64.rs`, `wasm_emit.rs`, `wasm_spirv.rs`) plus 3-Zone ejectable Rust 2024 (`rust0_masterpiece.rs`) | `crates/gift-codegen/src/` |

Pass `--no-opt` to `giftc build` to compare unoptimized vs. optimized codegen, or `--verify-diff` to cross-check semantic equivalence against the deterministic `UpqVm` interpreter.

---

## 5. Reproducible Verification Commands

Run the following commands from the repository root to re-verify every footprint, SLOC ceiling, and constitutional gate locally:

```bash
# 1. Build the 3 zero-dependency release binaries and inspect their footprints
cargo build --release -p giftc -p gift-verifier -p gift-ops
ls -lh target/release/giftc target/release/gift-verifier target/release/gift-ops

# 2. Emit all 5 binary targets for 02_fib_compute.gift and measure exact byte sizes
mkdir -p target/bench
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target elf64           -o target/bench/fib.elf64
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target pe64            -o target/bench/fib.exe
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target aarch64-elf64   -o target/bench/fib.aarch64.elf64
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target aarch64-macho64 -o target/bench/fib.aarch64.macho64
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target wasm            -o target/bench/fib.wasm
wc -c target/bench/fib.*

# 3. Reproduce the exact Wall 2 TCB SLOC audit table
python3 scripts/check_tcb_sloc.py

# 4. Run the unified v0.2 world-standard preflight, lint, and workspace test gates
python3 scripts/verify_v02_world_standard.py
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
