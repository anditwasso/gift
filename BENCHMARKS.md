# Gift `v0.2.0` Benchmarks & Artifact Footprints

Reproducible Wave 23/24 engineering benchmark, multi-target binary & Rust-0 footprint, L1–L4 release toolchain size, Wall 2 Trusted Computing Base (TCB) SLOC, and 12-pass compiler optimization & synthesis report for **Gift `v0.2.0`** (Star-11 27-crate Rust 2024 workspace, MSRV `1.100`, strictly `0` external dependencies on Wall 2 TCB).

Every number in this report corresponds directly to the checked-in `v0.2.0` Star-11 workspace and can be reproduced locally with the commands in [Reproducible Verification Commands](#5-reproducible-verification-commands).

---

## 1. Multi-Target Native, Cranelift, Wasm32, SPIR-V & Handcrafted Rust-0 Footprints

Measured on `examples/v1_showcase/02_fib_compute.gift` compiled directly from `UpqModule` via `giftc build` (Wave 23/24 verified measurements):

| Target Lane | CLI Flag (`--target`) | Output Format | Measured Size | Budget / Verification Notes |
| :--- | :--- | :--- | ---: | :--- |
| **Cranelift x86-64 (Default)** | `cranelift` | Relocatable ELF64 `.o` (`ISLE` + `regalloc2`) | **1,008 B** (0.98 KiB) | Host-arch default (`--features cranelift-cross` enables `cranelift-aarch64` / `cranelift-riscv64`) |
| **Linux x86-64** | `elf64` (`linux-x86_64`) | ELF64 executable (0-`rustc`) | **4,369 B** (4.27 KiB) | `< 16 KiB` budget (`PASS`, `-144 B` vs. v0.2 initial) |
| **Windows x86-64** | `pe64` (`win64`) | PE32+ `.exe` (0-`rustc`) | **2,048 B** (2.00 KiB) | `< 16 KiB` budget (`PASS`) |
| **Linux AArch64** | `aarch64-elf64` (`linux-aarch64`) | ELF64 AArch64 executable (0-`rustc`) | **4,484 B** (4.38 KiB) | `< 16 KiB` budget (`PASS`, `-124 B` vs. v0.2 initial) |
| **macOS ARM64** | `aarch64-macho64` (`macho64`, `macos-arm64`) | Mach-O64 ARM64 executable (0-`rustc`) | **49,152 B** (48.00 KiB) | 3 × 16 KiB Apple Silicon page-aligned segments |
| **Linux RISC-V 64** | `riscv64-elf64` (`riscv64`, `rv64`) | ELF64 RV64 executable (0-`rustc`) | **4,700 B** (4.59 KiB) | `< 16 KiB` budget (`PASS`) |
| **WebAssembly 32** | `wasm32` (`wasm`) | Deterministic Wasm32 (`.wasm`, `wasm-encoder` + `wasmparser`) | **163 B** (0.16 KiB) | `< 16 KiB` budget (`PASS`, `-35.3%` vs. `252 B`) |
| **SPIR-V GPU** | `spirv` (`spv`) | SPIR-V binary (`.spv`) | **876 B** (0.86 KiB) | `< 16 KiB` budget (`PASS`) |
| **Handcrafted Rust-0** | `rust0` | Ejectable Rust 2024 source (`.rs`) | **2,843 B** (2.78 KiB) | `2` `VerifiedRange` certs + real parameter names (`PASS`) |

> **Note on Cranelift Host-Arch Default (`1,008 B`)**: Default `giftc` enables host-arch Cranelift (`--target cranelift`) to keep release binary size `<= 3.1 MB`. Cross-arch Cranelift targets (`--target cranelift-aarch64`, `--target cranelift-riscv64`) are enabled on demand with `--features cranelift-cross`.
>
> **Note on macOS ARM64 (`49,152 B`)**: Apple Silicon (`arm64`) Mach-O executables require `16,384 B` (16 KiB) page alignment per load segment, yielding an exact minimum 3-page layout (`3 × 16,384 B = 49,152 B`). All other native, Wasm32, SPIR-V, and Handcrafted Rust-0 targets emit well below the `16 KiB` target ceiling.
>
> **Note on Handcrafted Rust-0 (`2,843 B`)**: Emits human-readable, `#![forbid(unsafe_code)]` Rust 2024 with preserved source parameter names and `2` Wall 2 `VerifiedRange` proof-erasure certificates on `02_fib_compute.gift` (and full 3-Zone workspace ejection via `giftc eject`).

---

## 2. Release Toolchain Binary Footprints (Wave 23/24 L1–L4 Measured)

Built via `bash scripts/build_min_size_release.sh` (L1 `opt-level="z"` + fat LTO + `panic="abort"`, L2 `default-features = false` pruning across the 5 external-dep Tier-2 crates / 16 industrial wheels, L3 host-arch Cranelift default, L4 `--gc-sections` + ELF strip). Wall 2 TCB (`gift-verifier`, `gift-tcb-core`, and all 13 `tcb/*` crates) has strictly **`0` external dependencies**:

| Binary | Crate Path | Role | Stripped Size | `xz` Size | External Crates |
| :--- | :--- | :--- | ---: | ---: | :--- |
| `giftc` | `bin/giftc` | Compiler, 12-pass optimizer & synthesizer, Cranelift host-arch + 8 Direct-IR/Rust-0 targets (`--features cranelift-cross` for 3-arch Cranelift), `UpqVm`, `eject`, `inspect`, formatter, LSP/MCP, 4-language bindgen | **`<= 3.1 MB`** | **`<= 1.2 MB`** | Wall 1 industrial wheels (`--no-default-features` = `0`) |
| `gift-ops` | `bin/gift-ops` | Supply-chain, SBOM, DDC, sysroot, PITR, chaos, telemetry, and calibration CLI | **`333 KB`** | **`147 KB`** | Wall 1 `serde` + `toml` (`--no-default-features` = `0`) |
| `gift-verifier` | `bin/gift-verifier` | Independent Wall 2 4-Gate TCB auditor (`GFC3-v1` + 12 `#![no_std]` microkernels) | **`302 KB`** | **`132 KB`** | **`0` (Wall 2 TCB air-gapped)** |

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

## 4. Complete 12-Pass Optimization & Synthesis Pipeline

All IR optimization, representation synthesis, proof-erasure, and register-allocation passes are implemented in `#![forbid(unsafe_code)]` Rust using deterministic `BTreeMap`/`BTreeSet` structures (zero `HashMap`/`RandomState` nondeterminism; Wall 1 enables `egg` E-Graph + `blake3` by default, with `--no-default-features` preserving a 0-dep bootstrap build):

```text
IPO L1i Inliner -> SCCP/GVN/LICM -> E-Graph -> Click GCM -> Polyhedral GCD/Banerjee + SLP
  -> Pettis-Hansen -> Linear-Scan & George-Appel IRC -> ReprSynth
  -> VerifiedRange Proof Erasure -> Native AVX2/NEON + PersistedCps + Handcrafted Rust-0
```

| Pass | Name & Algorithm | Implementation |
| :-: | :--- | :--- |
| **1** | **IPO L1i Inliner** — Interprocedural call-graph inlining bounded by L1i cache-footprint budgets | `crates/gift-ir/src/ipo_inliner.rs` |
| **2** | **SCCP / GVN / LICM** — Sparse Conditional Constant Propagation, Global Value Numbering, and Loop-Invariant Code Motion over SSA `UpqModule` | `crates/gift-ir/src/sccp_gvn_licm.rs` |
| **3** | **E-Graph** — Fuel-bounded equality saturation with algebraic rewrites and cost-guided extraction | `crates/gift-ir/src/egraph.rs` |
| **4** | **Click GCM** — Click Global Code Motion over sea-of-nodes / dominator trees | `crates/gift-ir/src/sea_of_nodes_gcm.rs`, `crates/gift-ir/src/dom.rs`, `crates/gift-ir/src/opt.rs` |
| **5** | **Polyhedral GCD / Banerjee + SLP** — Loop-dependence analysis and Superword-Level Parallelism vectorization | `crates/gift-ir/src/polyhedral_vec.rs`, `crates/gift-ir/src/opt.rs` |
| **6** | **Pettis-Hansen** — Exact dataflow liveness analysis and profile/structure-guided basic-block layout | `crates/gift-ir/src/liveness_layout.rs` |
| **7** | **Linear-Scan & George-Appel IRC** — Fast Linear-Scan and George-Appel Iterated Register Coalescing graph-coloring allocators | `crates/gift-codegen/src/regalloc.rs`, `crates/gift-codegen/src/ssa_graph_color.rs` |
| **8** | **ReprSynth** — Deterministic compiler synthesis of wire tags, integer widths, and cache-line struct layouts | `crates/gift-ir/src/repr_synth.rs` |
| **9** | **VerifiedRange Proof Erasure** — Interval-certificate derivation (`2` certs on `02_fib_compute.gift`) to discharge overflow/bounds traps | `crates/gift-verify/src/range_cert.rs` |
| **10** | **Native AVX2 / NEON** — Architecture-specific SIMD vector lowering for x86-64 AVX2 and AArch64 NEON | `crates/gift-codegen/src/simd_native.rs` |
| **11** | **PersistedCps** — Zero-`async`-coloring state-machine splitting and continuation emission | `crates/gift-codegen/src/persisted_cps_emit.rs`, `crates/gift-effect/src/persisted_cps.rs` |
| **12** | **Cranelift, Handcrafted Rust-0 & 0-`rustc` Codegen** — Cranelift (`cranelift_backend.rs`), Wasm32 (`wasm-encoder` + `wasmparser`), direct 0-`rustc` emitters (`elf64.rs`, `pe64.rs`, `aarch64.rs`, `macho64.rs`, `riscv64.rs`, `wasm_emit.rs`, `spirv_emit.rs`), plus Handcrafted Rust-0 with real parameter names (`rust0_masterpiece.rs`) | `crates/gift-codegen/src/` |

Pass `--no-opt` to `giftc build` to compare unoptimized vs. optimized codegen, `--verify-diff` to cross-check semantic equivalence against the deterministic `UpqVm` interpreter, or run `giftc inspect <file.gift>` to inspect `ReprSynth` decisions and `VerifiedRange` certificates.

---

## 5. Reproducible Verification Commands

Run the following commands from the repository root to re-verify every footprint, SLOC ceiling, and constitutional gate locally:

```bash
# 1. Build the 3 size-optimized release binaries (L1-L4) and inspect their footprints
bash scripts/build_min_size_release.sh
ls -lh target/release/giftc target/release/gift-verifier target/release/gift-ops

# 2. Emit Cranelift + all 8 Direct-IR / Rust-0 targets for 02_fib_compute.gift with differential VM verification
mkdir -p target/bench
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target cranelift       -o target/bench/fib.clif.o          --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target elf64           -o target/bench/fib.elf64           --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target pe64            -o target/bench/fib.exe             --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target aarch64-elf64   -o target/bench/fib.aarch64.elf64   --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target aarch64-macho64 -o target/bench/fib.aarch64.macho64 --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target riscv64-elf64   -o target/bench/fib.rv64.elf64      --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target wasm32          -o target/bench/fib.wasm            --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target spirv           -o target/bench/fib.spv             --verify-diff
./target/release/giftc build examples/v1_showcase/02_fib_compute.gift --target rust0           -o target/bench/fib_rust0.rs        --verify-diff
wc -c target/bench/fib.* target/bench/fib_rust0.rs

# 3. Inspect ReprSynth decisions and VerifiedRange proof certificates
./target/release/giftc inspect examples/v1_showcase/02_fib_compute.gift

# 4. Reproduce the exact Wall 2 TCB SLOC audit table
python3 scripts/check_tcb_sloc.py

# 5. Run the unified v0.2 world-standard preflight, lint, and workspace test gates
python3 scripts/verify_v02_world_standard.py
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
