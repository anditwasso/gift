# 105. Class B Track B3: Micro-Architecture, Portable SIMD, Sub-Microsecond HFT In-Place Undo-Journal, Lock-Free SPSC & NUMA Runtime

**Document ID:** `105_CLASS_B_MICROARCH_SIMD_HFT_LOCKFREE_AND_NUMA_RUNTIME.md`  
**Milestone:** Milestone 43 — Class B Swappable Internals (Track B3)  
**Target Release:** Gift v1.5 / v2.0 (Post-v1.0 Swappable Backend & Runtime Frontier)  
**Mode:** Pure Design Specification Only (Zero Implementation Code)  
**Proposed ADR Lock:** `ADR-125` (Portable Bit-Exact `Simd<T, const W: UInt>` Lowering, Thread-Per-Core NUMA-Aware `io_uring` + Wait-Free SPSC Share-Nothing Runtime, `repr(gift)` 64/128-Byte Cache-Line Isolation, Sub-Microsecond MVS-2A + Perceus `rc == 1` In-Place Undo-Journal Execution, and Hardware P99.99 Tail-Latency & Fuel-to-Cycle Calibration)  

**Authoritative Cross-References:**
- `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution)
- `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` (MVS-2A `L1-MemIR` & Perceus `CowArc` Lowering)
- `66_V1_LOCK_LITERALS_COLLECTIONS_MAPS_BYTES_AND_FORMATTING.md` (`Bounded*` SoA Layout, `NonZeroU16` Niche, `GFCBOR1` Codec)
- `73_V1_LOCK_EVALUATION_ORDER_AND_SIDE_EFFECT_SEQUENCING.md` (Strict Left-to-Right Evaluation & Reverse-LIFO Destruction)
- `86_CLASS_A_MEMORY_LAYOUT_ZST_NICHE_AND_ABI_CONTRACT.md` (`ADR-107`: Two-Tier `repr(gift)` Freedom & Non-Leakage Theorem)
- `94_FORMAL_MVS2A_OWNERSHIP_STACK_BOUND_AND_PERCEUS_PROOF.md` (Theorems M1–M5: MVS-2A, DRF, Zone A Stack Bound, Perceus Equivalence)
- `95_FORMAL_WALL2_TCB_SOUNDNESS_AND_GFC1_PROOF_KERNEL.md` (Wall 2 `GFC1 v2` Topological-DAG Proof Kernel)
- `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (Unified Diagnostic Registry v3 — 466 Canonical v1.0 Codes)
- `99_FORMAL_COMPILER_PASS_SIMULATION_AND_SEMANTIC_PRESERVATION.md` (5-Tier IR Forward/Backward Simulation & Trace Preservation)
- `100_FORMAL_SECURITY_IFC_TINI_AND_CONSTANT_TIME_PROOF.md` (Mode 3 Constant-Time `Secret<T>` & Branchless CT-IR)
- `101_FORMAL_ARITHMETIC_DECIMAL_DIMENSIONS_AND_TOTALF64_PROOF.md` (`I256` Single-Rounding `Decimal<S>` & `TotalF64` Total Order)

**Constitutional Compliance Locks (Zero Class A Surface Drift):**
- **+0 Global Keywords (Law 6):** Strictly within Gift v1.0's 30 frozen reserved words. Zero new keywords are added for SIMD, NUMA, undo-journals, or branchless lowering.
- **+0 `@` Attributes (Law 4):** `TokenKind::At` remains permanently banned (`E-LEX-NO-AT`). Every Class B micro-architecture capability is accessed strictly through standard library types (`std.simd`, `std.ring`, `std.numa`, `std.hft`), frozen `effect`/`handle` swaps, and `gift.toml` runtime/codegen policy tables.
- **+0 Top-Level Constructs (Law 5):** Strictly within the 7 frozen constructs (`use, type, effect, fn, handle, spec, design`).
- **+0 Wall 2 v1.0 TCB (Law 12):** `gift-verifier` v1.0 remains strictly `{syn, sha2}` with `+0` LOC and `+0` crates. Class B micro-architecture verification passes (undo-journal bijectivity, `cmov` branchless audit, cache-miss & fuel-to-cycle envelope checks) operate in `L1-MemIR`/`GFIR1` and emit optional `GFC1 v2` extension records without altering the v1.0 TCB kernel.
- **Naming Constitution (Law 7):** `UpperIdent` (`PascalCase`, no `_`) for 100% of types, effects, and capabilities (`Simd<T, const W: UInt>`, `CacheLinePadded<T>`, `SpscTx<T>`, `SpscRx<T>`, `UndoJournal<E, const K: UInt>`, `FixedSlab<T, const N: UInt>`, `PriceLadder<L, const T: UInt>`, `ShardCap`); `LowerIdent` (`snake_case`) for 100% of values, fields, functions, and modules.
- **Non-Leakage Theorem Preservation (`ADR-107`):** `repr(gift)` 64/128-byte cache-line padding, SIMD register alignment, and undo-journal scratch layouts NEVER leak into `GFI1 v2`, `GSP2`, `GFC1 v2` semantic hashes, or `GFCBOR1` wire encodings.

---

## 0. Executive Summary & The Four Micro-Architectural Walls

Gift v1.0 establishes mathematically proven memory safety, deterministic replay, and zero-`unsafe` codegen across Zones A, B, and C. However, achieving **sub-microsecond (`< 1 μs`) P99.99 wire-to-wire latency** and **multi-million operations per second per core** for high-frequency trading (HFT) matching engines, real-time pre-trade risk, and ultra-low-latency telemetry hits four physical hardware walls in a naive v1.0 runtime:

1. **The Double-Buffered `clone_from` Wall (L1d Spill & Write Amplification):** Copy-on-commit state transitions over a 16 KiB live `State` copy 256 cache lines (512× write amplification for a 32-byte order-book update) and double the L1d working-set footprint to 32 KiB, spilling into L2 and costing **~0.8–2.5 μs** (16 KiB) or **~3.5–8.0 μs** (64 KiB) per `Commit`.
2. **The Async Scheduler + Codec + Disk Wall:** General-purpose work-stealing runtimes (`tokio` scheduling: ~2–15 μs median, 50–200 μs P99), general wire codecs (`GFCBOR1`: ~15–40 μs), and synchronous `fsync` commits (~150–800 μs median, 2–5 ms P99) sit 2,000×–5,000× above a `< 1 μs` budget.
3. **The Cross-Core Coherence & NUMA Interconnect Wall:** Shared queues, atomic contention, false sharing across adjacent 64/128-byte cache lines, and cross-socket QPI/UPI/Infinity-Fabric hops trigger MESI/MOESI invalidation storms (~40–140 ns per cross-socket cache miss), destroying P99.99 tail latency.
4. **The Scalar Analytics & Non-Deterministic SIMD Wall:** Scalar pre-trade risk loops over 4,096 positions require ~6.1 μs versus ~0.5–0.9 μs vectorized, yet raw platform intrinsics (`std::arch`), implicit FMA contraction, and platform-divergent NaN/reduction ordering shatter Gift's cross-architecture Tier 2 Deterministic Simulation Testing (DST) guarantee.

Track B3 solves all four walls purely inside **Class B swappable compiler and runtime internals**—requiring **zero changes to v1.0 Class A surface syntax** and preserving **100% bit-exact DST parity** between production hardware and `SimRuntime`.

### Comparative Architecture Landscape

| Dimension | C++23 + DPDK / Custom | Rust + `unsafe` SPSC | Java LMAX Disruptor | **Gift v1.5/v2.0 (Track B3)** |
| :--- | :--- | :--- | :--- | :--- |
| **SIMD Portability & DST** | Manual `#ifdef` intrinsics; FMA/NaN drift across x86/ARM | Nightly `std::simd` or `unsafe` `std::arch`; no DST bit-exactness lock | Vector API (JIT-dependent, warmup jitter) | **`Simd<T, const W: UInt>`**: static alignment, zero-UB lanes, bit-exact across AVX2/AVX-512/NEON/SVE/Wasm128 |
| **Core Isolation & IPC** | Manual `pthread` pinning + lock-free ring (`unsafe` UB risk) | Crate-assembled (`crossbeam`/`rtrb` + `io-uring`); manual padding | Thread affinity + GC-free ring; JVM safepoint/JIT tail risk | **Thread-Per-Core NUMA `io_uring` + Wait-Free SPSC** + compiler-enforced `repr(gift)` 64/128B padding |
| **Atomic State Rollback** | Manual undo logic (error-prone, silent state corruption) | Manual undo or double-buffer clone (L1d spill) | Mutable POJOs; rollback is ad-hoc | **MVS-2A + Perceus `rc == 1` In-Place Undo-Journal**: `~0.3 ns` commit, $O(k)$ atomic rollback on `! Fail`, 0 heap allocs |
| **Tail-Latency Verification** | Post-hoc profiling (`perf` / `vtune`) only | Post-hoc profiling; no static fuel-to-cycle link | GC pause monitoring; non-deterministic | **Static L1d cache model + `cmov` branchless audit + `WCF_upper` fuel-to-cycle calibration** |

### End-to-End Target Latency Envelope (Single Matching Shard)

| Pipeline Stage | Median (P50) | Tail (P99) | Extreme Tail (P99.99) | Mechanism |
| :--- | :---: | :---: | :---: | :--- |
| **Ingress (`AF_XDP` / `io_uring` zero-copy -> SPSC)** | ~20–45 ns | ~60–110 ns | ~120–180 ns | Pinned Ingress Core, registered buffers, batch-amortized SPSC |
| **Matching Core (`core_m0` `step_in_place` + Undo-Journal)** | ~15–45 ns | ~40–90 ns | ~80–150 ns | `FixedSlab` / `PriceLadder`, L1d-resident state, `cmov` branchless |
| **Pre-Trade Risk (`Simd<I64, 4>` / `Simd<Decimal<4>, 4>`)** | ~10–30 ns | ~25–60 ns | ~50–100 ns | Aligned AVX2/AVX-512/NEON vectorized risk checks |
| **Egress (SPSC -> Pinned Egress Core -> NIC / Async WAL)** | ~20–40 ns | ~60–110 ns | ~130–210 ns | Wait-free SPSC + `io_uring` SQPOLL / `O_DIRECT` async WAL |
| **Total Wire-to-Wire (`AsyncWal` / `ReplicatedRam` Tier)** | **~65–160 ns** | **~185–370 ns** | **~380–640 ns (`< 1 μs`)** | **2M–5M ops/sec/core**; **32M–80M ops/sec** across 16 shards |

---

## 1. Portable SIMD Vectorization (`Simd<T, const W: UInt>`)

Gift v1.5/v2.0 introduces compile-time length-indexed portable SIMD through the standard library module `std.simd`, backed by dedicated `GFIR1` vector IR nodes (`VecLoad`, `VecStore`, `VecBinOp`, `VecFma`, `VecSelect`, `VecReduce`, `VecShuffle`, `VecGather`, `VecScatter`).

### 1.1 Surface Type Model & Closed `SimdLane` Element Domain

Without adding any keywords or attributes, `std.simd` exports two primary parameterized value types:

```gift
// Surface API signature in std.simd (pure design — zero new keywords)
type Simd<T: SimdLane, const W: UInt>
type SimdMask<T: SimdLane, const W: UInt>
```

#### Closed `SimdLane` Domain & Zone Containment
The set of valid lane element types `T: SimdLane` is closed and strictly respects Gift's 3-Zone containment boundary:

| Lane Type `T` | Bit Width | Allowed Zones | Valid Lane Counts `W` | Register Width `W * sizeof(T)` | Overflow / Special Semantics |
| :--- | :---: | :---: | :---: | :---: | :--- |
| `I8`, `U8` | 8-bit | Zone A, B, C | `16, 32, 64` | 16 B, 32 B, 64 B | Explicit `.add_sat`, `.add_wrap`, or `.add_checked` (`! Overflow`) |
| `I16`, `U16` | 16-bit | Zone A, B, C | `8, 16, 32` | 16 B, 32 B, 64 B | Explicit `.add_sat`, `.add_wrap`, or `.add_checked` (`! Overflow`) |
| `I32`, `U32` | 32-bit | Zone A, B, C | `4, 8, 16` | 16 B, 32 B, 64 B | Explicit `.add_sat`, `.add_wrap`, or `.add_checked` (`! Overflow`) |
| `I64`, `U64` | 64-bit | Zone A, B, C | `2, 4, 8` | 16 B, 32 B, 64 B | Explicit `.add_sat`, `.add_wrap`, or `.add_checked` (`! Overflow`) |
| `ScaledI64<S>` | 64-bit | Zone A, B, C | `2, 4, 8` | 16 B, 32 B, 64 B | Fixed-scale $10^{-S}$ exact decimal lanes; checked/saturating |
| `F32` | 32-bit | **Zone B, C only** | `4, 8, 16` | 16 B, 32 B, 64 B | IEEE-754-2019 bit-exact; `fp-contract=off`; canonical qNaN |
| `F64`, `TotalF64` | 64-bit | **Zone B, C only** | `2, 4, 8` | 16 B, 32 B, 64 B | IEEE-754-2019 bit-exact; `TotalF64` carries total-order `cmp` |

- **Compile-Time Width Validation:** Any instantiation `Simd<T, W>` where $W$ is not a power of two or $W \cdot \mathrm{sizeof}(T) \notin \{16, 32, 64\}$ bytes is rejected statically during type checking with `E-SIMD-INVALID-WIDTH`.
- **Zone A Float Ban Preserved:** Instantiating `Simd<F32, W>` or `Simd<F64, W>` inside Zone A (`core_m0`) is rejected with the existing Zone A float-prohibition diagnostic. Quantitative finance and risk inside Zone A use `Simd<I64, W>` and `Simd<ScaledI64<S>, W>`.
- **Zone A Stack-Bound Compatibility:** Because `Simd<T, W>` is a fixed-size value type of 16, 32, or 64 bytes with zero heap indirection, Wall 2's conservative stack-frame bound (`<= 16 KiB` in `core_m0`) accounts for `Simd<T, W>` identically to a fixed-size byte array of size $W \cdot \mathrm{sizeof}(T)$.

### 1.2 Static Alignment, `repr(gift)` Vector Packing & Zero-UB Lane Operations

1. **Natural Alignment Guarantee:**
   In `repr(gift)`, every `Simd<T, W>` value has exact size and alignment:
   $$\mathrm{sizeof}(\mathsf{Simd}\langle T, W \rangle) = W \cdot \mathrm{sizeof}(T), \qquad \mathrm{alignof}(\mathsf{Simd}\langle T, W \rangle) = W \cdot \mathrm{sizeof}(T) \in \{16, 32, 64\}\text{ bytes}$$
   `L1-MemIR` guarantees that stack frames holding `Simd<T, W>` locals are dynamically or statically aligned to $\max(16, \mathrm{alignof}(\text{locals}))$ (32-byte stack alignment for AVX2, 64-byte for AVX-512), enabling aligned vector instructions (`vmovdqa` / `vmovapd`) without split-cache-line penalties.
2. **Aligned Chunk Decomposition (Zero Unaligned UB):**
   Converting a contiguous slice `Slice<T>` or `BoundedVec<T, N>` into SIMD chunks uses a safe structural decomposition:
   ```gift
   // Returns (scalar_prefix, aligned_simd_body, scalar_suffix)
   fn as_simd_chunks<T: SimdLane, const W: UInt>(
     xs: Slice<T>
   ) -> (Slice<T>, Slice<Simd<T, W>>, Slice<T>)
   ```
   The middle slice is guaranteed by construction to start on a `W * sizeof(T)`-byte boundary and have length a multiple of `W`. For `FixedSlab` and `BoundedVec` arrays where the backing storage is `repr(gift)`-aligned to 64 bytes, `scalar_prefix` is statically proven empty (`len == 0`) and eliminated by dead-code elimination.
3. **Zero-UB Lane Operations:**
   - **No Out-of-Bounds Swizzles/Extracts:** `extract<const IDX: UInt>(v)` and `shuffle<const MAP: [UInt; W]>(a, b)` validate `IDX < W` and $\forall i,\; \mathrm{MAP}[i] < 2W$ at compile time (`E-SIMD-LANE-OOB`).
   - **Fault-Free Masked Loads & Stores:** `load_masked(slice, offset, mask, fallback)` and `store_masked(slice, offset, mask, val)` guarantee that lanes where `mask[i] == false` NEVER trigger memory faults (even across an unmapped 4 KiB page boundary) by lowering to hardware masked loads (`vpmaskmovd` / `vmovdqu32 {k1}{z}` / SVE `ld1w {p0/z}`) or statically bounds-clamped scalar fallbacks on targets without fault-suppressing masked loads (NEON, Wasm SIMD128).
   - **Bounds-Checked Gather/Scatter:** `gather(table, indices, mask, fallback)` validates every active lane index against `table.len` using vector unsigned comparison (`idx <u len`) and folds out-of-bounds bits out of `mask` (or returns `! IndexOutOfBounds` in checked mode), guaranteeing zero memory unsafety.
   - **Zero Division-by-Zero / Signed-Overflow UB:** Integer lane division (`div_checked`) checks for zero divisors and `(MIN / -1)` across all lanes in parallel using a vector mask test (`any_zero || any_min_neg1`) before executing, returning `! DivByZero | Overflow` cleanly.

### 1.3 Target Lowering Matrix (x86_64 AVX2/AVX-512, ARM64 NEON/SVE, Wasm SIMD128)

`GFIR1` represents all SIMD operations in target-independent canonical vector SSA form (`Vec<T, W>`). The Class B backend (`P7` LLVM/Cranelift/Direct-Asm) lowers `Vec<T, W>` according to the target hardware register width $R_{\text{hw}}$:

| `GFIR1` Logical Type | **x86_64 AVX2** ($R_{\text{hw}}=256\text{b}$) | **x86_64 AVX-512** ($R_{\text{hw}}=512\text{b}$) | **ARM64 NEON** ($R_{\text{hw}}=128\text{b}$) | **ARM64 SVE / SVE2** ($R_{\text{hw}}\ge 128\text{b}$) | **Wasm SIMD128** ($R_{\text{hw}}=128\text{b}$) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `Simd<T, W>` (16 B) | 1× `XMM` (128-bit) | 1× `XMM` + `k`-mask | 1× `V` (128-bit) | 1× `Z` predicated (`P0`, `vl16`) | 1× `v128` |
| `Simd<T, W>` (32 B) | 1× `YMM` (256-bit) | 1× `YMM` (EVEX + `k`-mask) | 2× `V` (unrolled pair) | 1× `Z` if `VL >= 256`, else 2× `Z` | 2× `v128` (unrolled pair) |
| `Simd<T, W>` (64 B) | 2× `YMM` (unrolled pair) | 1× `ZMM` (512-bit + `k`-mask) | 4× `V` (unrolled quad) | $\lceil 512 / \mathrm{VL} \rceil \times Z$ | 4× `v128` (unrolled quad) |
| `SimdMask<T, W>` | All-1s/All-0s lane vector | Native opmask `k1..k7` | All-1s/All-0s `V` vector | Native predicate `P0..P15` | All-1s/All-0s `v128` |
| **Conditional Select** | `vpblendvb` / `vblendvpd` | `vpblendmq` / `{k1}` merge | `bsl` / `bit` | `sel z0, p0, z1, z2` | `v128.bitselect` |
| **Masked Load/Store** | `vpmaskmovd/q` | `vmovdqu32/64 {k1}{z}` | Clamped/branchless scalar or padded buffer | Native `ld1d`/`st1d {p0/z}` | Bounds-clamped scalar fallback |
| **64-bit Lane Multiply** | Emulated 2× `vpmuludq` + shift | Native `vpmullq` (AVX-512DQ) | Emulated 2× `umull`/`umlal` | Native `mul z0.d` | Native `i64x2.mul` |

#### Compile-Time vs. Multi-Versioned Dispatch
- **Static Target Profile (`gift.toml` `[codegen.simd] target_isa = "avx512" | "avx2" | "neon" | "sve" | "wasm128"`):** Emits optimal instructions directly with zero dispatch overhead—the default for pinned HFT servers where deployment hardware is homogeneous.
- **Portable Multi-Versioned Binary (`target_isa = "portable_multiversion"`):** `P7` compiles hot SIMD kernels into up to three micro-arch clones (e.g., `x86_64-v2` SSE4.2 baseline, `x86_64-v3` AVX2, `x86_64-v4` AVX-512) resolved once at process startup via CPUID into an immutable function-pointer table (zero per-call branch overhead).

### 1.4 Bit-Exact Cross-Architecture Determinism & DST Parity

A defining requirement of Gift is that **a program's observable output must never depend on which CPU architecture or vector width executes it**. To preserve 100% bit-exact parity across AVX2, AVX-512, NEON, SVE, Wasm SIMD128, and Tier 2 `SimRuntime` DST:

1. **Zero Implicit FMA Contraction (`fp-contract=off`):** The backend MUST NEVER fuse `a * b + c` into a single-rounding hardware FMA instruction. Single-rounding FMA is invoked strictly via the explicit method `Simd.fma_exact(a, b, c)`, which lowers to hardware FMA3/NEON `fmla`/SVE `fmla` where supported and to a bit-exact IEEE-754 Dekker/Veltkamp software FMA on Wasm SIMD128 (when `relaxed-simd` is disabled, as required for determinism).
2. **Canonical Pairwise Reduction Trees:** Horizontal reductions (`reduce_sum`, `reduce_mul`, `reduce_min`, `reduce_max`) are defined by a **fixed balanced binary tree** over the logical width `W`:
   $$\mathrm{reduce}_{\oplus}([v_0, \dots, v_{W-1}]) = \mathrm{reduce}_{\oplus}([v_0, \dots, v_{W/2-1}]) \oplus \mathrm{reduce}_{\oplus}([v_{W/2}, \dots, v_{W-1}])$$
   For $W = 4$, `reduce_sum` ALWAYS evaluates $(v_0 + v_1) + (v_2 + v_3)$, never $(((v_0 + v_1) + v_2) + v_3)$. This guarantees bit-identical floating-point rounding across 128-bit (NEON/Wasm), 256-bit (AVX2), and 512-bit (AVX-512) backends.
3. **IEEE-754-2019 `min`/`max` & Canonical Quiet NaN:** Because x86 `vminpd`/`vmaxpd` returns the second operand on NaN while ARM64 `fminnm`/`fmaxnm` implements IEEE-754-2019 `minimumNumber`/`maximumNumber`, `Simd<F32|F64, W>.min`/`max` explicitly specifies IEEE-754-2019 semantics and canonicalizes quiet NaNs (`0x7FF8_0000_0000_0000` for `F64`, `0x7FC0_0000` for `F32`) at any boundary where bit representation is observable (`TotalF64`, `to_bits`, `GFCBOR1`).
4. **Strict Subnormal Preservation (Zero FTZ/DAZ):** Shard startup asserts that Flush-to-Zero (FTZ) and Denormals-Are-Zero (DAZ) bits in `MXCSR` (x86_64) and `FPCR` (ARM64) are cleared (`0`). Any FFI call into Zone C (`QuarantineGuard`) saves and restores `MXCSR`/`FPCR` on exit.

**Theorem B3.1 (Cross-Architecture SIMD Observational Equivalence):**  
*For every well-typed Gift function $f$ using `std.simd` with `fp-contract=off`, canonical pairwise reductions, IEEE-754-2019 min/max, and FTZ/DAZ disabled, for all inputs $x$ and any two supported targets $T_1, T_2 \in \{\text{Scalar-DST}, \text{AVX2}, \text{AVX-512}, \text{NEON}, \text{SVE}, \text{Wasm128}\}$:*
$$\llbracket f \rrbracket_{T_1}(x) =_{\text{bit}} \llbracket f \rrbracket_{T_2}(x)$$

---

## 2. Thread-Per-Core NUMA-Aware Runtime (`io_uring` & Share-Nothing Shards)

To eliminate scheduler jitter, lock contention, and cross-socket cache-line bouncing, Gift v1.5/v2.0 replaces work-stealing thread pools with a **Share-Nothing Thread-Per-Core NUMA Runtime** (`std.numa` + `std.ring`) selectable via `gift.toml` and `handle` effect binding.

### 2.1 Share-Nothing Shard Topology & Physical Core Pinning

In HFT and ultra-low-latency deployments, the runtime partitions work into independent **Shards** (`ShardId`), each owning a disjoint subset of domain state (e.g., symbol partition `AAPL..GOOG` on Shard 0, `META..TSLA` on Shard 1). No two shards ever share mutable heap memory—extending MVS-2A's single-owner invariant from variables to physical CPU cores.

#### Canonical 3-Core Pipeline Topology per Shard Group
```text
┌─────────────────────────── NUMA Node 0 (Socket 0) ───────────────────────────┐
│                                                                              │
│  [Physical Core 1: Ingress]     [Physical Core 2: Matching]   [Core 3: WAL]  │
│   • isolcpus, nohz_full          • isolcpus, nohz_full         • O_DIRECT    │
│   • AF_XDP / io_uring SQPOLL     • core_m0 step_in_place       • io_uring    │
│   • Zero-copy packet decode      • L1d-resident OrderBook      • Group WAL   │
│   • NIC IRQ pinned to Core 1     • Zero syscalls, 0 allocs     • Egress NIC  │
│            │                              │                          ▲       │
│            ▼                              ▼                          │       │
│   ┌──────────────────┐           ┌──────────────────┐                │       │
│   │ Ingress SPSC Ring│           │ Egress/WAL SPSC  │────────────────┘       │
│   │ (align 128B,     │──────────▶│ (align 128B,     │                        │
│   │  NUMA Node 0)    │           │  NUMA Node 0)    │                        │
│   └──────────────────┘           └──────────────────┘                        │
└──────────────────────────────────────────────────────────────────────────────┘
```

#### OS & Hardware Isolation Contract
At runtime initialization (before entering the event loop), the Class B shard bootstrapper enforces the following topology contract declared in `gift.toml` `[runtime.numa]`:
1. **1:1 Physical Core Pinning:** Each shard thread is bound to a distinct physical core (`sched_setaffinity` / `pthread_setaffinity_np`) with Hyper-Threading/SMT sibling either disabled in BIOS or left strictly idle (never co-scheduled with noisy neighbors).
2. **NUMA-Local Memory Binding:** All shard-owned memory—`State`, `InPlaceScratch`, `UndoJournal`, `SpscRing` slabs, and `io_uring` registered buffer pools—is allocated via `mbind(..., MPOL_BIND | MPOL_MF_STRICT)` from pre-faulted **2 MiB or 1 GiB HugePages** on the exact NUMA node of the pinned core, followed by `mlockall(MCL_CURRENT | MCL_FUTURE)` to eliminate minor/major page faults and TLB misses on the hot path.
3. **Zero Syscalls on the Matching Core:** The Matching Core NEVER invokes kernel syscalls, `malloc`/`free`, mutexes, or `futex` wakeups. It runs a tight user-space busy-spin loop (`pause` on x86_64 / `yield` or `wfe` on ARM64 only when idle beyond `spin_yield_threshold_ns`) draining the Ingress SPSC ring and publishing to the Egress/WAL SPSC ring.
4. **Cross-NUMA Hop Guardrail:** If a ring buffer connects a producer on `NumaNode(A)` and a consumer on `NumaNode(B)` where $A \neq B$, startup emits `W-NUMA-CROSS-SOCKET-RING` (or fails hard with `E-NUMA-CROSS-SOCKET-FORBIDDEN` when `strict_numa_locality = true`).

### 2.2 `io_uring` Zero-Copy Reactor (SQPOLL & Registered Buffers)

For Ingress and Egress/WAL cores on Linux (`>= 6.1`), the Class B runtime binds Gift's Zone B I/O effects (`effect Net`, `effect WalDurability`) to a dedicated per-core `io_uring` instance:

- **Single-Issuer Lock-Free Ring Flags:** Configured with `IORING_SETUP_SINGLE_ISSUER | IORING_SETUP_DEFER_TASKRUN | IORING_SETUP_COOP_TASKRUN` (eliminating kernel-side atomic locks and inter-processor interrupts on the ring) and optional `IORING_SETUP_SQPOLL` (kernel submission-queue polling thread pinned to a dedicated housekeeping core so user-space submission requires **0 syscalls**).
- **Pre-Registered Fixed Buffers & Files:** Network receive/transmit slabs and `O_DIRECT` WAL segment descriptors are registered once at startup (`IORING_REGISTER_BUFFERS`, `IORING_REGISTER_FILES`). Submission Queue Entries (SQEs) reference buffers by `u16` fixed index—eliminating per-I/O page-pinning (`get_user_pages`) and `fdget`/`fdput` atomic refcount bouncing.
- **Zero-Copy Networking:** Supports `AF_XDP` UMEM rings (kernel bypass) or `IORING_OP_RECV_MULTISHOT` + `IORING_OP_SEND_ZC` directly into NUMA-local pre-allocated packet slots, decoding fixed binary protocols (FIX/SBE/ITCH/OUCH) directly into Zone A `Event` structs with zero intermediate copies.
- **Dual-Mode DST Parity:** Because I/O enters Gift code strictly through frozen `effect` interfaces, swapping `handle Net with IoUringShardRuntime` (production) for `handle Net with SimShardRuntime` (Tier 2 DST) replaces `io_uring` + SPSC rings with deterministic single-threaded `VecDeque` queues and a virtual nanosecond clock—recording every event in `GFTREC01` with zero source-code edits.

### 2.3 Wait-Free SPSC Ring Buffers (`std.ring`)

Communication between pinned cores (Ingress -> Matching, Matching -> Egress/WAL, or Shard $i$ -> Shard $j$ point-to-point mesh) uses bounded, single-producer single-consumer (SPSC) wait-free ring buffers modeled on the LMAX Disruptor.

#### Surface API (`std.ring` — Zero New Keywords)
```gift
type SpscTx<T>    // Linear/affine producer endpoint (pinned to producer core)
type SpscRx<T>    // Linear/affine consumer endpoint (pinned to consumer core)

fn spsc_channel<T>(const cap_pow2: UInt) -> (SpscTx<T>, SpscRx<T>)
fn try_push<T>(mut tx: SpscTx<T>, item: T) -> Unit ! RingFull<T>
fn try_pop_batch<T, const B: UInt>(mut rx: SpscRx<T>, mut out: BoundedVec<T, B>) -> UInt
```

#### Memory Ordering & Shadow-Cursor Fast Path
1. **Capacity Invariant:** `cap = 2^k` (validated at compile time via `E-RING-NOT-POW2`), enabling index masking via `idx & (cap - 1)` (1-cycle `and`, zero integer division).
2. **Locally Cached Shadow Cursors:**
   - The producer maintains a private, non-atomic `cached_head: U64` alongside its atomic `tail: AtomicU64`. On `try_push`, it checks `tail - cached_head < cap` purely in L1d/register—performing **zero cross-core atomic reads** until the cached window appears full, at which point it refreshes `cached_head = head.load(Acquire)` once per batch.
   - Symmetrically, the consumer maintains a private `cached_tail: U64` alongside its atomic `head: AtomicU64`, refreshing `cached_tail = tail.load(Acquire)` only when its local batch is exhausted.
3. **Batch Drain ($B \le 64$):** The consumer pops up to `B` items in a single contiguous slice copy/move and publishes a single `head.store(new_head, Release)` at the end of the batch, amortizing cache-line transfer overhead to **~2–5 ns per event**.

**Theorem B3.2 (Wait-Freedom & Happens-Before Memory Safety of `SpscRing`):**  
*Under the C11/Rust memory model (lowered to `mov` + compiler barrier on x86_64 TSO and `ldar`/`stlr` on ARM64):*
1. **Wait-Freedom:** Both `try_push` and `try_pop_batch` execute in $O(1)$ / $O(B)$ straight-line instructions with zero CAS loops, zero locks, and zero unbounded retries.
2. **Data-Race Freedom:** For every slot $s = i \bmod 2^k$, the producer writes slot $s$ strictly before `tail.store(i + 1, Release)`; the consumer reads slot $s$ strictly after observing `tail.load(Acquire) >= i + 1` and strictly before `head.store(i + 1, Release)`. By transitivity of synchronizes-with ($\xrightarrow{\text{sw}}$), producer write $\xrightarrow{\text{hb}}$ consumer read $\xrightarrow{\text{hb}}$ producer overwrite of slot $s$ on the next wraparound. Zero torn reads or aliasing mutations are possible.

### 2.4 False-Sharing Elimination via 64/128-Byte Cache-Line Padding in `repr(gift)`

False sharing occurs when two cores modify independent variables residing on the same cache line (or adjacent cache-line pair under Intel's L2 spatial prefetcher), forcing the hardware coherence protocol (MESI/MOESI) to bounce the line between L1d caches (~40–140 ns stall per bounce).

#### Why 128-Byte Isolation Is the Track B3 Default
- **x86_64 (Intel Xeon / AMD EPYC):** L1d cache lines are 64 bytes, **but** Intel's L2 spatial prefetcher aggressively fetches 128-byte aligned pairs (`[addr & ~127, (addr & ~127) + 64]`). Padding hot cross-core atomics to 64 bytes still suffers adjacent-line false sharing on Xeon.
- **ARM64 (Apple Silicon M-series / Neoverse):** Native L1/L2 cache-line granularity is **128 bytes** on Apple Silicon and 64 bytes on Neoverse.
- **Policy:** `repr(gift)` defaults `CacheLinePadded<T>` and `SpscRing` cursor isolation to **128 bytes** (`cache_line_pad_bytes = 128`), overridable to `64` in `gift.toml` `[codegen.microarch]` for 64-byte-strict targets.

#### Physical Layout of `SpscRing<T, const CAP: UInt>` under `repr(gift)`
```text
Offset (Bytes)   Size    Owner Core       Fields & Alignment
───────────────────────────────────────────────────────────────────────────────
0x000            128 B   Immutable        cap_mask: U64, numa_node: U16, pad[118]
0x080            128 B   Producer Core    tail: AtomicU64, cached_head: U64, pad[112]
0x100            128 B   Consumer Core    head: AtomicU64, cached_tail: U64, pad[112]
0x180            CAP*SZ  Shared Ring      slots: [MaybeUninit<T>; CAP] (align 128B)
```
- **Compiler-Enforced Isolation (`L1-MemIR` Pass 4.7):** `std.numa.CacheLinePadded<T>` is a compiler-recognized `repr(gift)` wrapper whose alignment is promoted to `max(cache_line_pad_bytes, alignof(T))` and whose size is rounded up to a multiple of `cache_line_pad_bytes`.
- **Zero Wire-Format Leakage (`ADR-107`):** Per Doc 86's Non-Leakage Theorem, `CacheLinePadded<T>` is transparent to `GFCBOR1`, `GSP2`, `GFI1 v2`, and `GFC1 v2`—serializing `CacheLinePadded<T>` encodes strictly `T` with zero padding bytes written to the wire or included in schema fingerprints.

---

## 3. Sub-Microsecond (`< 1 μs`) HFT In-Place Undo-Journal Execution

### 3.1 Why Double-Buffering Breaks the `< 1 μs` Barrier

In standard v1.0 Zone A `core_m0` execution, transactional atomicity on `! Fail` can be implemented by staging mutations on a shadow copy of `State` and committing via `clone_from`. For HFT order books, this hits a physical memory-bandwidth wall:

| Live `State` Size | Cache Lines Copied per `Commit` | L1d Footprint (Double-Buffered) | `clone_from` Latency | In-Place Undo-Journal `Commit` Latency | Speedup |
| :---: | :---: | :---: | :---: | :---: | :---: |
| **4 KiB** | 64 lines | 8 KiB (L1d resident) | ~220–450 ns | **~0.3 ns (`journal.len = 0`)** | **~700×–1,500×** |
| **16 KiB** | 256 lines | 32 KiB (L1d capacity limit) | ~800–2,500 ns | **~0.3 ns (`journal.len = 0`)** | **~2,600×–8,300×** |
| **64 KiB** | 1,024 lines | 128 KiB (spills into L2) | ~3,500–8,000 ns | **~0.3 ns (`journal.len = 0`)** | **~11,000×–26,000×** |

### 3.2 MVS-2A Uniqueness + Perceus `rc == 1` + Deterministic Undo-Journal

Gift's ownership model uniquely enables **zero-copy in-place mutation with provably atomic rollback** without garbage collection or manual undo code:

1. **Static Uniqueness Foundation:**
   - **In Zone A (`core_m0`):** MVS-2A (Doc 94, Theorem M1) guarantees that `mut state: State` is uniquely owned with zero live aliases during the execution of `step`.
   - **In Zone B (`CowArc`):** Perceus reference-counting reuse (Doc 94, Theorem M4) guarantees that when `rc == 1`, a `CowArc<State>` payload is mutated in-place with zero heap allocation and zero observational difference from value-copy semantics.
   - Because no other thread, closure, or alias can read `state` during the step, mutating `state` directly in-place and undoing on `! Fail` is **100% observationally equivalent** to pure functional copy-on-abort.
2. **Compiler-Synthesized Closed `State::UndoEntry` Enum:**
   When a `design` / `core_m0` state machine is compiled under `[runtime.hft] execution_mode = "in_place_undo"` (with `max_diffs = K`, e.g., `K = 64`), `L1-MemIR` automatically synthesizes a closed, stack-sized sum type `State::UndoEntry` containing one variant per mutated field or collection primitive in `State`.
3. **Pre-Allocated Fixed `InPlaceScratch` (Zero Heap Allocation, Zero GC):**
   The Matching Core allocates a single NUMA-local, L1d-resident `InPlaceScratch<State::UndoEntry, MAX_DIFFS, MAX_OUTBOX>` once at shard startup and reuses it across millions of steps:
   ```text
   step_in_place(
     mut state: State,                                         // Unique MVS-2A / rc == 1
     event: Event,                                             // Decoded from SPSC ring
     lease: OneShotLease<StepCap>,                             // Single-step linear capability
     mut scratch: InPlaceScratch<UndoEntry, K, MAX_OUTBOX>     // Pre-allocated, 0 heap allocs
   ) -> StepDecision ! Fail
   ```
4. **Structural Inverse Logging ($O(1)$ per Mutation) & Zero-Shift HFT Data Structures:**
   Logging raw byte ranges for array-shifted collections (`BoundedMap` insert/remove) would require $O(N)$ journal entries. Instead, `L1-MemIR` logs **bijective structural inverses** in 1 entry:

| Collection / Field Operation | Mutated In-Place Action | Recorded `UndoEntry` (1 Entry) | Reverse-Replay Inverse ($O(1)$ / $O(N)$) |
| :--- | :--- | :--- | :--- |
| Scalar field write `s.best_bid = p` | Overwrite `s.best_bid` | `SetBestBid { prev: old_p }` | `s.best_bid = prev` ($O(1)$, ~1 ns) |
| `FixedSlab<Order, N>.insert(ord)` | Pop free-list head `idx`, write `ord` | `SlabInsert { idx }` | Clear `idx`, push `idx` back to free-list head ($O(1)$, ~2 ns) |
| `FixedSlab<Order, N>.remove(idx)` | Read `prev`, push `idx` to free-list | `SlabRemove { idx, prev }` | Pop `idx` from free-list, restore `prev` ($O(1)$, ~2 ns) |
| `FixedSlab<Order, N>.update(idx, v)` | Overwrite `slots[idx]` | `SlabUpdate { idx, prev }` | `slots[idx] = prev` ($O(1)$, ~2 ns) |
| `PriceLadder<Lvl, T>.add_qty(t, q)` | `levels[t].qty += q` | `LadderSubQty { tick: t, delta: q }` | `levels[t].qty -= delta` ($O(1)$, ~1 ns) |
| `BoundedMap<K, V, N>.insert(k, v)` | Shift right at `idx`, write `(k, v)` | `MapInsertAt { idx }` | Shift left from `idx` (`rotate_left(1)`) |
| `BoundedMap<K, V, N>.remove(k)` | Read `(k, v)` at `idx`, shift left | `MapRemoveAt { idx, k, v }` | Shift right at `idx`, restore `(k, v)` |

   For HFT order books, `std.hft` provides **`FixedSlab<T, const N: UInt>`** (intrusive free-list + generational handle, $O(1)$ insert/remove/lookup, zero shifts) and **`PriceLadder<Level, const TICKS: UInt>`** (tick-indexed dense array + 64-bit hierarchical occupancy bitset using `tzcnt`/`lzcnt` for $O(1)$ best-bid/best-ask discovery in 1–3 cycles).

### 3.3 Atomic Rollback Protocol on `! Fail` & `old(...)` Pre-State Capture

Every `step_in_place` invocation follows a strict four-phase protocol verified at compile time by `L1-MemIR` (`Pass 4.8: Undo-Journal Verification`):

1. **Phase 1 — `old(...)` Pre-State Capture:** Any `spec` postcondition referencing `old(state.expr)` is hoisted into SSA local registers *before* the first in-place write to `state`.
2. **Phase 2 — Record-Before-Mutate Execution:** Before every mutation site $m_j$ on `state`, the compiler emits `scratch.journal.try_push(inverse(m_j))`.
   - If `scratch.journal.len == K` (journal capacity exceeded), the step immediately branches to Phase 4 (`! UndoJournalOverflow`), rolling back all prior $K$ entries cleanly.
   - Any outbound messages (fills, acks, WAL records) are staged into `scratch.outbox` (never published to the Egress SPSC ring until Phase 3 succeeds).
3. **Phase 3 — Zero-Copy Commit (`Ok(decision)`):**
   - `spec` postconditions are checked (if runtime-checked in debug/audit profile; statically discharged in verified `core_m0`).
   - `scratch.journal.len = 0` (**~0.3 ns, 0 bytes copied, 0 cache lines dirtied**).
   - Staged `scratch.outbox` entries are moved into the Egress/WAL SPSC ring.
4. **Phase 4 — Deterministic Reverse-LIFO Rollback (`! Fail`):**
   - On *any* `! Fail` return (e.g., `OrderRejected`, `InsufficientMargin`, `SelfTradePrevented`, `BookFull`, `UndoJournalOverflow`):
   - `scratch.outbox.clear()` (drops all staged outbound messages).
   - Replay `scratch.journal` in strict reverse order `for i in (0..journal.len).rev()`, applying each bijective inverse operation (**$O(k)$, ~10–50 ns** for typical $k \in [1, 16]$ mutations).
   - Reset `scratch.journal.len = 0` and return `! Fail`.

**Theorem B3.3 (Atomic Undo-Journal Rollback Soundness):**  
*Let $S_0$ be the pre-step state and $\sigma = [m_1, m_2, \dots, m_k]$ be any prefix of mutations applied to $S_0$ producing intermediate state $S_k = (m_k \circ \dots \circ m_1)(S_0)$ with recorded inverse log $L = [m_1^{-1}, \dots, m_k^{-1}]$. Because every primitive operation in `gift-core-axioms` satisfies the bijective inverse axiom $m_j^{-1}(m_j(S)) =_{\text{bit}} S$ and MVS-2A / Perceus `rc == 1` guarantees exclusive ownership (zero external mutation or aliasing), reverse replay satisfies:*
$$(m_1^{-1} \circ m_2^{-1} \circ \dots \circ m_k^{-1})(S_k) =_{\text{bit}} S_0$$
*Consequently, `step_in_place` is observationally indistinguishable from pure functional copy-on-abort execution under both `Ok` and `! Fail` outcomes, with zero heap allocation and zero GC pauses.*

### 3.4 Type-Explicit Durability Tiers

HFT systems trade synchronous disk latency against crash-recovery window. Gift makes this trade-off **type-explicit** via `effect WalDurability` handlers (zero hidden durability downgrades):

| Durability Handler | Semantics & Recovery Guarantee | Wire-to-Wire Latency (P99) | Use Case |
| :--- | :--- | :---: | :--- |
| **`DurableGroupCommit`** (Default) | Strict `E2` Outbox: egress release gated on `wal_flushed_seq >= event_seq` (`io_uring` `O_DIRECT` + `fdatasync` / NVMe FUA) | ~20–80 μs | Regulated settlement, custody ledgers, zero-data-loss banking |
| **`ReplicatedRam`** | In-memory synchronous RDMA / fast-path replication to standby shard before egress release; async `O_DIRECT` WAL | ~1.5–4.0 μs | High-availability matching engines with zero-RPO failover |
| **`AsyncWal`** (Opt-in HFT) | Egress released immediately upon Matching Core commit; async batched `io_uring` `O_DIRECT` WAL + deterministic `GFTREC01` event-log replay on recovery | **~250–600 ns (`< 1 μs`)** | Ultra-low-latency matching, market making, pre-trade risk |

---

## 4. Hardware Performance & Tail-Latency P99.99 Verification

Sub-microsecond median latency is meaningless if P99.99 spikes to 50 μs due to L1d cache thrashing, branch mispredictions, or uncalibrated worst-case execution paths. Track B3 integrates three compile-time and CI-verified hardware performance guarantees into the Class B toolchain.

### 4.1 Static & Profile-Guided Cache-Miss Modeling

1. **Working-Set Footprint Analysis (`L1-MemIR` Pass 4.9):**
   Using the exact `repr(gift)` sizes and alignments of `State`, `Event`, `InPlaceScratch`, and hot-loop locals, the compiler computes a static working-set upper bound:
   $$W_{\text{hot}}(f) = \mathrm{sizeof}(\text{HotStateFields}(f)) + \mathrm{sizeof}(\mathrm{InPlaceScratch}) + \mathrm{MaxStack}(f)$$
   - If $W_{\text{hot}}(f) > L_{1d}^{\text{budget}}$ (default **24 KiB**, leaving 8–24 KiB headroom on 32/48 KiB L1d caches), the compiler emits **`W-MICROARCH-L1D-SPILL`** with the top-5 cache-line consumers (mirroring `E-MEM-STACK-OVERFLOW`'s diagnostic style).
   - If $W_{\text{hot}}(f) > L_2^{\text{budget}}$ (default **192 KiB**), it emits **`W-MICROARCH-L2-SPILL`** and recommends horizontal symbol sharding or hot/cold field splitting (`StateHot` vs `StateCold`).
2. **Cache-Line-Aware Field Splitting & Prefetch Emission:**
   - Under `repr(gift)` (Doc 86), the compiler freely groups fields accessed in the hot matching path into contiguous 64-byte cache lines while segregating cold audit/metadata fields into trailing cache lines—improving L1d density without changing source field order.
   - For predictable multi-step traversals (e.g., walking a `FixedSlab` price-level queue or `BoundedMap` binary search), `GFIR1` emits non-faulting software prefetch hints (`prefetcht0` on x86_64, `prfm pldl1keep` on ARM64) at lookahead distance $d = \lceil L_{\text{L2}} / C_{\text{iter}} \rceil$ iterations.

### 4.2 Branch-Misprediction Elimination (`cmov` / Predicated Lowering)

A single branch misprediction on modern out-of-order CPUs (Skylake/Sapphire Rapids, Zen 4/5, Neoverse V2) flushes a 14–19 stage pipeline, costing **~15–20 cycles (~4–6 ns)**—which can double the latency of a 25 ns order-book step and dominate P99.99 jitter when order flow switches between bid/ask sides or partial/full fills.

1. **Predictable vs. Unpredictable Branch Classification:**
   - **Cold/Predictable Branches** (e.g., `! Fail` rollback entry, `UndoJournalOverflow`, `RingFull`): Lowered with explicit cold-block layout (`.text.unlikely` out-of-line placement) so the hardware branch predictor stays >99.99% accurate and the hot path stays dense in L1i (instruction cache).
   - **Data-Dependent Unpredictable Branches** (e.g., `if order.qty <= level.qty`, `if bid_price >= ask_price`, `if side == Side.Bid`, `Option` value selects, risk-limit clamping): Lowered in `GFIR1` to **`Select(cond, true_val, false_val)`** nodes.
2. **Guaranteed Hardware Predication (`cmov` / `csel`):**
   - `P7` lowers `GFIR1::Select` directly to **branchless conditional moves** (`cmovcc` / `setcc` on x86_64; `csel` / `cinc` / `csinc` on ARM64; `v128.bitselect` / `{k1}` masked ops in SIMD loops), with backend heuristics overridden (`-mllvm -x86-cmov-converter=false` or explicit `cmov` intrinsic barrier) so LLVM/Cranelift cannot silently revert a branchless `Select` back into a speculative branch.
   - **Alignment with Mode 3 Constant-Time Security (Doc 100):** `GFIR1::Select` shares the exact branchless lowering machinery required for `Secret<T>` constant-time execution—unifying HFT jitter elimination and cryptographic side-channel defense in a single verified IR node.
3. **Static Branchless Audit (`cmov_audit`):**
   Functions designated in `gift.toml` `[verify.latency] branchless_hotpaths = ["orderbook.match_order"]` are verified post-codegen (disassembly/MC-layer CFG inspection) to contain **zero** data-dependent conditional jumps (`jcc`/`b.cond`) inside the hot matching loop—failing CI with **`E-MICROARCH-BRANCH-LEAK`** if an optimization pass re-introduces a speculative branch.

### 4.3 Deterministic Fuel-to-Cycle Calibration & P99.99 Tail-Latency Certification

Gift's `M0-ANF` / `gift-vm` architecture already computes an exact, acyclic **Worst-Case Fuel Upper Bound** $\mathrm{WCF}_{\text{upper}}(f)$ via $O(|V| + |E|)$ topological dynamic programming. Track B3 bridges this abstract compiler metric to physical nanosecond P99.99 guarantees through a calibrated linear hardware envelope:

#### Hardware Cycle Envelope Model
For a calibrated target hardware profile $\mathcal{H}$ (`gift.hwcal.toml`), the worst-case cycle bound of a Zone A `core_m0` function $f$ is modeled as:

$$C_{\text{wcet}}(f, \mathcal{H}) = \alpha_{\mathcal{H}} \cdot \mathrm{WCF}_{\text{upper}}(f) + \beta_{\mathcal{H}}^{\text{L1}} \cdot M_{\text{L1}}^{\text{upper}}(f) + \beta_{\mathcal{H}}^{\text{L2}} \cdot M_{\text{L2}}^{\text{upper}}(f) + \gamma_{\mathcal{H}} \cdot F_{\text{fence}}(f) + \delta_{\mathcal{H}}^{\text{br}} \cdot B_{\text{unpred}}(f)$$

where:
- $\alpha_{\mathcal{H}}$: calibrated cycles per abstract fuel unit (measured on target CPU micro-architecture at locked base frequency $f_{\text{clk}}$ with turbo disabled).
- $M_{\text{L1}}^{\text{upper}}(f), M_{\text{L2}}^{\text{upper}}(f)$: static upper bounds on L1d and L2 cache misses from Pass 4.9.
- $\beta_{\mathcal{H}}^{\text{L1}}, \beta_{\mathcal{H}}^{\text{L2}}$: measured L2-hit (~12–14 cycles) and L3-hit (~40–50 cycles) miss penalties.
- $F_{\text{fence}}(f), \gamma_{\mathcal{H}}$: count and cycle cost of `Acquire`/`Release` memory orderings (zero on x86_64 TSO fast path, `ldar`/`stlr` cost on ARM64).
- $B_{\text{unpred}}(f), \delta_{\mathcal{H}}^{\text{br}}$: count of uneliminated unpredictable branches (0 when `cmov_audit` passes) × misprediction penalty (~18 cycles).

The certified nanosecond execution envelope is then $T_{\text{wcet}}(f, \mathcal{H}) = C_{\text{wcet}}(f, \mathcal{H}) / f_{\text{clk}}$. If $T_{\text{wcet}}(f, \mathcal{H})$ exceeds the configured budget (`max_step_ns` in `gift.toml`), the build fails deterministically with **`E-LATENCY-BUDGET-EXCEEDED`**.

#### Calibration & P99.99 CI Verification Protocol (`gift bench --calibrate`)
1. **Hardware Calibration Run:** Executes a suite of isolated-core microbenchmarks (`RDTSCP` on x86_64 / `CNTVCT_EL0` on ARM64 paired with Linux `perf_event_open` hardware PMU counters: `cycles`, `instructions`, `L1-dcache-load-misses`, `LLC-load-misses`, `branch-misses`) to fit $(\alpha_{\mathcal{H}}, \beta_{\mathcal{H}}^{\text{L1}}, \beta_{\mathcal{H}}^{\text{L2}}, \gamma_{\mathcal{H}}, \delta_{\mathcal{H}}^{\text{br}})$ with a 99.99th-percentile upper safety margin and writes a signed `gift.hwcal.toml`.
2. **OS Jitter Pre-Flight Checklist:** Before certifying P99.99, the harness verifies: CPU frequency governor locked (`performance`, turbo off), C-states capped (`intel_idle.max_cstate=0` / `processor.max_cstate=1`), Transparent Huge Pages (`THP`) set to `never` (preventing compaction stalls), `isolcpus`/`nohz_full` active on shard cores, and zero System Management Interrupt (SMI) counts during the measurement window.
3. **Outlier Replay via `GFTREC01`:** Any production or CI staging event whose measured latency exceeds the P99.99 threshold automatically captures its exact `GFTREC01` event sequence and hardware PMU snapshot, allowing developers to replay the exact offending order-book state deterministically in `gift replay` to distinguish micro-architectural jitter (OS/SMI) from algorithmic worst-case paths.

---

## 5. Configuration Surface, Diagnostics & Proposed ADR-125

### 5.1 Zero-Syntax-Change `gift.toml` Policy Surface

All Track B3 Class B features are configured declaratively in `gift.toml`—preserving 100% Class A `.gift` source compatibility:

```toml
[codegen.simd]
target_isa = "avx2"                # "portable_multiversion" | "avx2" | "avx512" | "neon" | "sve" | "wasm128"
fp_contract = "off"                # Locked "off" for bit-exact cross-arch DST parity

[codegen.microarch]
cache_line_pad_bytes = 128         # 64 | 128 (default 128 for Intel spatial prefetcher & Apple Silicon)
force_cmov_select = true           # Prevent backend reversion of GFIR1::Select to conditional jumps

[runtime.numa]
enabled = true
strict_numa_locality = true        # Reject cross-socket SPSC rings at startup
hugepage_size = "2MiB"             # "none" | "2MiB" | "1GiB"
io_backend = "io_uring_sqpoll"     # "sim" | "io_uring" | "io_uring_sqpoll" | "af_xdp"
shards = [
  { id = 0, numa_node = 0, ingress_core = 1, match_core = 2, wal_core = 3 }
]

[runtime.hft]
execution_mode = "in_place_undo"   # "double_buffer" | "in_place_undo"
max_undo_diffs = 64                # Compile-time K for UndoJournal<UndoEntry, K>
durability_tier = "async_wal"      # "durable_group_commit" | "replicated_ram" | "async_wal"

[verify.latency]
hwcal_profile = "gift.hwcal.toml"
max_step_ns = 150                  # Certified core_m0 WCET budget
l1d_budget_bytes = 24576           # 24 KiB L1d working-set warning threshold
branchless_hotpaths = ["orderbook.match_order"]
```

### 5.2 Class B Track B3 Diagnostic Codes (Zero Collision with Doc 98 v1.0 Registry)

| Code | Severity | Trigger Condition | Remediation |
| :--- | :---: | :--- | :--- |
| `E-SIMD-INVALID-WIDTH` | Error | `Simd<T, W>` has non-power-of-two `W` or `W * sizeof(T) ∉ {16, 32, 64}` | Choose valid power-of-two lane count `W` |
| `E-SIMD-LANE-OOB` | Error | Compile-time `extract`/`shuffle` lane index $\ge W$ (or $\ge 2W$) | Fix constant lane index within vector bounds |
| `E-RING-NOT-POW2` | Error | `SpscRing` capacity is not a power of two | Set `cap_pow2` to $2^k$ (e.g., 1024, 4096) |
| `W-NUMA-CROSS-SOCKET-RING` | Warning | SPSC ring spans distinct NUMA nodes (`strict_numa_locality = false`) | Co-locate producer/consumer on same NUMA node |
| `E-NUMA-CROSS-SOCKET-FORBIDDEN` | Error | SPSC ring spans distinct NUMA nodes (`strict_numa_locality = true`) | Reassign shard cores in `gift.toml` `[runtime.numa]` |
| `E-UNDO-NON-BIJECTIVE-MUT` | Error | In-place mutation inside `core_m0` lacks a registered bijective inverse | Use `FixedSlab`, `PriceLadder`, or `Bounded*` primitives |
| `W-MICROARCH-L1D-SPILL` | Warning | Hot-path working set $W_{\text{hot}}(f)$ exceeds `l1d_budget_bytes` | Split cold fields out of `State` or shard state |
| `E-MICROARCH-BRANCH-LEAK` | Error | Post-codegen `cmov_audit` detected data-dependent branch in hot path | Replace control-flow branch with `select` / SIMD mask |
| `E-LATENCY-BUDGET-EXCEEDED` | Error | Calibrated $T_{\text{wcet}}(f, \mathcal{H}) > \text{max\_step\_ns}$ | Reduce `WCF_upper`, L1d misses, or raise budget |

### 5.3 Swappability & Non-Lock-In Guarantee (Class B Invariant)

Every mechanism in Track B3 is strictly **Class B swappable**:
- **Zero Backend Lock-In:** `GFIR1` vector ops, `Select`, and `UndoJournal` lower cleanly to LLVM, Cranelift, or direct machine-code backends without altering `L0-HIR`, `L1-CIR`, or `GFI1 v2`.
- **Zero OS Lock-In:** `io_uring` and `AF_XDP` live strictly behind Zone B `effect` handlers; macOS (`kqueue`), Windows (`IORING` / RIO), Wasm, and Tier 2 DST (`SimShardRuntime`) execute the exact same `.gift` source code.
- **Zero Wire/Proof Drift:** All v1.0 formal guarantees (Doc 91–102) remain untouched; `GFCBOR1`, `GSP2`, `GFI1 v2`, and `GFC1 v2` remain 100% invariant to SIMD width, cache-line padding, and undo-journal execution mode.

### 5.4 Proposed ADR-125 Summary

- **Decision (`ADR-125`):** Adopt Track B3's four-pillar Class B micro-architecture for Gift v1.5/v2.0: (1) compile-time length-indexed `std.simd.Simd<T, const W: UInt>` with `fp-contract=off`, canonical pairwise reductions, and bit-exact cross-arch lowering across AVX2/AVX-512/NEON/SVE/Wasm128; (2) thread-per-core NUMA-aware `io_uring` + wait-free SPSC share-nothing runtime with 128-byte `repr(gift)` cache-line isolation; (3) MVS-2A + Perceus `rc == 1` in-place undo-journal execution (`~0.3 ns` commit, $O(k)$ atomic rollback on `! Fail`, zero heap allocation) with `FixedSlab`/`PriceLadder` and type-explicit durability tiers; and (4) static L1d cache-miss modeling, guaranteed `cmov`/`csel` branchless lowering (`cmov_audit`), and calibrated `WCF_upper`-to-cycle P99.99 verification—with **+0 keywords, +0 `@` attributes, +0 top-level constructs, and +0 Wall 2 v1.0 TCB LOC**.
