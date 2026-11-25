# 106. Class B Architecture: GPU / TPU / NPU Heterogeneous Compute, `L1-TensorIR` & Deterministic Accelerator Lowering

> **Milestone:** M43 — Class B Swappable Internals, Track B4 (Gift v1.5 / v2.0 — Pure Design Only, Zero Implementation Code)  
> **Status:** `v1.5/v2.0-class-b-design-lock` (Swappable Post-v1.0 Backend & Library Architecture; Zero Class A Surface Breakage)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Cross-References:**  
> - `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (`std.num`, `std.money`, `Decimal<S>`, `TotalF64`)  
> - `75_V1_LOCK_NEVER_TYPE_CONTROL_FLOW_AND_LABELED_LOOPS.md` (Zone A `for` $\to$ Total `BoundedFold` Lowering)  
> - `85_CLASS_A_GENERICS_MONOMORPHIZATION_AND_TYPE_LEVEL_LIMITS.md` (`const N: UInt` Linear Indices & `QF_NIA` Exclusion)  
> - `88_CLASS_A_CANCELLATION_SAFETY_CLEANUP_AND_TIMEOUT_CONTRACT.md` (Structured Cancellation & `!CPS` Resource Draining)  
> - `94_FORMAL_MVS2A_OWNERSHIP_STACK_BOUND_AND_PERCEUS_PROOF.md` (MVS-2A Invariants `I1`–`I4` & Aliasing XOR Mutability)  
> - `95_FORMAL_WALL2_TCB_SOUNDNESS_AND_GFC1_PROOF_KERNEL.md` (Wall 2 `GFC1 v2` `0x05 LinearIneq`, `0x0B IntervalCert`)  
> - `96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md` (`PersistedCps` & `!CPS` Pinning Discipline)  
> - `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (Unified Diagnostic Registry v3 — 466 Canonical Codes)  
> - `99_FORMAL_COMPILER_PASS_SIMULATION_AND_SEMANTIC_PRESERVATION.md` (5-Tier IR Pipeline & Backward Simulation)  
> - `101_FORMAL_ARITHMETIC_DECIMAL_DIMENSIONS_AND_TOTALF64_PROOF.md` (Theorem A1 `Decimal<S>`, Theorem A3 `TotalF64`)  
> **TCB & Surface Cost:** **+0 Global Keywords** · **+0 `@` Attributes** · **+0 LOC Wall 2 (`gift-verifier`) TCB** · **Strict Zone A / Mode 0 Zero-Float Isolation**

---

## 0. Executive Architecture & Class B Swappability Contract

Mainstream heterogeneous compute ecosystems suffer from four systemic pathologies:
1. **Language Fragmentation & Keyword Bloat:** Splitting host and device into incompatible dialects (`__global__`, `__shared__`, `__device__`, WGSL vs. MSL vs. PTX vs. HLSL) duplicates type systems, breaks IDE tooling, and forces unsafe FFI boundaries.
2. **Silent Out-of-Bounds & Synchronization UB:** GPU kernels routinely read past buffer bounds, overflow shared memory, or deadlock warps by placing barriers inside divergent branches—failures that corrupt device memory silently with no stack trace.
3. **Host–Device Data Races & Use-After-Free (UAF):** Launching an asynchronous CUDA/Vulkan/Metal kernel while host code continues mutating or freeing the backing buffer causes non-deterministic memory corruption and DMA-into-freed-RAM faults.
4. **Non-Deterministic Floating-Point Drift:** Parallel `atomicAdd` reductions, vendor FMA contraction, and schedule-dependent tree reassociation break bit-exact reproducibility, disqualifying GPU acceleration from Deterministic Simulation Testing (`@dst`), regulated financial risk modeling, and reproducible ML evaluation.

Gift v1.5/v2.0 resolves all four failures **without adding a single global keyword, `@` attribute, or line of Wall 2 TCB**. Because Gift v1.0 already locks `Matrix<R, C>`, linear `const N: UInt` indices, pure total `BoundedFold`, MVS-2A ownership (`read`/`mut`/`take`/`out`), algebraic `effect` capabilities (`uses [...]` / `handle`), and `TotalF64` / `Decimal<S>`, heterogeneous acceleration is purely a **Class B swappable compiler-and-library extension** (`std.tensor`, `std.gpu`, `L1-TensorIR`, and swappable Zone C/MLIR/CubeCL backends).

### 0.1 Pipeline Placement & Three-Zone Isolation Map

```text
+-----------------------------------------------------------------------------------------+
|                        GIFT v1.0 FROZEN SURFACE SYNTAX (+0 KEYWORDS)                    |
|   Matrix<R, C>  |  Tensor<DType, Shape>  |  const N: UInt  |  BoundedFold  |  effect Gpu |
+--------------------------------------------+--------------------------------------------+
                                             |
                                             v  (P0..P3: HIR -> Typed L1-CIR; unchanged v1.0)
                      +----------------------+----------------------+
                      |                                             |
                      v (CPU / Core Path: v1.0 Frozen)              v (Class B Accelerator Branch)
     +-----------------------------------+         +--------------------------------------------+
     |  L1-MemIR (MVS-2A + Perceus)      |         |  L1-TensorIR (Structured Polyhedral/MLIR)  |
     |   -> Zone A: M0-ANF + GFC1 v2     |         |   Stage 1: TensorGraph (Op Fusion / Alg)   |
     |   -> Zone B: PersistedCps         |         |   Stage 2: TileSchedule (Affine Loop Nest) |
     |   -> Zone C: Rust-0 / GFVM1       |         |   Stage 3: KernelIR (Grid/Block/Barrier)   |
     +-----------------+-----------------+         +---------------------+----------------------+
                       |                                                 |
                       |   MVS-2A Ownership Transfer (Buffer<T, N>)      |  Tier 1 SMT Gate
                       |<====== effect Gpu / InFlight<Buf> Lease =======>|  (QF_LIA + QF_BV:
                       |   + Deterministic Discretization at Zone A      |   Bounds, SharedMem,
                       |     (ScaledI64 / Decimal<S> / Bool)             |   Workgroup, UCF)
                       |                                                 v
                       |                           +--------------------------------------------+
                       |                           |     SWAPPABLE CLASS B TARGET BACKENDS      |
                       |                           |  Vulkan/SPIR-V | CUDA/PTX | Metal/MSL      |
                       |                           |  WebGPU/WGSL   | TPU/NPU (StableHLO/TOSA)  |
                       |                           |  SimGpu (Bit-Exact CPU DST Reference)      |
                       +---------------------------+--------------------------------------------+
```

### 0.2 Master Theorem & Invariant Index

| ID | Pillar | Formal Guarantee | Verification Mechanism |
| :--- | :--- | :--- | :--- |
| **Theorem H1** (§1.4) | `L1-TensorIR` | Every polyhedral tile/fusion transformation $\tau : \mathcal{G} \to \mathcal{G}'$ preserves exact denotational semantics of pure `BoundedFold` / `Matrix<R, C>` / `Tensor<DType, Shape>` pipelines under `Deterministic` mode (and algebraic equivalence under `FastMath`). | Affine dependence polyhedra ($\Delta_{\text{dep}} \subseteq \mathcal{C}_{\text{lex}}^+$) + backward simulation (`Doc 99`) |
| **Theorem H2** (§2.3) | Multi-Target SMT Gate | Every accepted `KernelIR` program satisfies: (a) workgroup hardware limits, (b) static shared-memory byte budget, (c) zero out-of-bounds global/shared memory accesses, and (d) barrier uniform control flow (zero warp deadlock). | Tier 1 Wall 1 `QF_LIA` + `QF_BV` VC discharge (optional `GFC1 v2` `0x05`/`0x0B` export) |
| **Theorem H3** (§3.4) | Host–Device Safety | MVS-2A ownership transfer of `Buffer<T, N, Space>` across `effect Gpu` boundaries with linear `InFlight<B>` leases guarantees zero host–device data races, zero UAF on DMA buffers, and bounded cancellation drain. | MVS-2A Invariants `I1`–`I4` (`Doc 94`) + `!CPS` pinning (`Doc 96`) + `QF_LIA` disjoint slices |
| **Theorem H4** (§4.3) | Numerical Determinism | Under `NumericMode.Deterministic` (Tier D1 `BitExactTree`) or `NumericMode.ExactFixed` (Tier D2 `SuperAccum`), parallel reductions produce bit-identical outputs across Vulkan, CUDA, Metal, WebGPU, and `SimGpu` CPU regardless of SM/CU count or warp scheduling. | Canonical logical-index reduction tree + disabled FMA contraction + `TotalF64` normalization (`Doc 101`) |

### 0.3 Strict Zone A / Mode 0 Zero-Float Isolation Rule

- **Zone A (`core_m0`, `#![no_std]`):** Never imports `std.gpu`, never links accelerator runtimes, and never executes hardware floating-point kernels. Pure Zone A integer/fixed-point `BoundedFold` and `Matrix<R, C>` definitions over `I32`/`I64`/`Decimal<S>` **may** be lowered to accelerators only when invoked from Zone C (or Zone B orchestrators delegating to Zone C compute handlers) through an explicit `uses [Gpu]` capability.
- **Zone C $\to$ Zone A Boundary:** Any floating-point tensor result produced on a GPU/TPU/NPU is quarantined in Zone C (`Tensor<TotalF32, Shape>` / `Tensor<TotalF64, Shape>`). Entering Zone A `control` state or `@conservation` invariants requires an explicit, total, deterministic discretization function (e.g., `discretize_bps(x: TotalF64) -> Result<Money<Usd>, DiscretizeErr>` or `threshold_bool(score: TotalF32, cutoff: TotalF32) -> Bool`).

---

## 1. Pillar 1: Structured Tensor & Kernel IR (`L1-TensorIR`)

### 1.1 Zero-Keyword Surface Reuse (`std.tensor` & `std.gpu`)

Gift v1.5/v2.0 introduces **no** `kernel`, `gpu`, `shared`, `device`, or `tensor` keywords. Every accelerator program is authored using Gift v1.0's existing 8-construct grammar (`fn`, `type`, `effect`, `handle`, `uses [...]`, `for` $\to$ `BoundedFold`, `const N: UInt`, and MVS-2A parameter modes `read`/`mut`/`take`/`out`):

```text
// Surface library types in std.tensor (pure Gift v1.0 syntax; no new grammar productions)

// Fixed-rank 2D Matrix (v1.0 existing type alias / newtype over rank-2 Tensor)
type Matrix<T: Numeric, const R: UInt, const C: UInt> = Tensor<T, [R, C]>

// Generalized N-D static-shape Tensor (rank <= 8, linear const dims; Dyn for runtime-checked boundary)
type Dim = | Static(const N: UInt) | Dyn(UInt)
type Tensor<T: ScalarElem, const SHAPE: [UInt]>      // Static-shape fast path (zero runtime dim tags)
type DynTensor<T: ScalarElem, const RANK: UInt>      // Gradual boundary; validates into Tensor via QF_LIA/Result

// Allowed scalar element types (sealed std.tensor capability set)
//   TotalF32, TotalF64, F16, Bf16, Fp8E4M3, Fp8E5M2, I8, I16, I32, I64, U8, U16, U32, U64, Bool, Decimal<S>
// Note: Raw IEEE NaN-bearing F32/F64 is rejected in Deterministic mode; TotalF32/TotalF64 is canonical.
```

#### Recognizing Offloadable Pipelines Without Magic Syntax
A pure function or `|>` pipeline qualifies for `L1-TensorIR` extraction when it is passed to `Gpu.compile(...)` / `Gpu.dispatch(...)` (or composed via `std.tensor` pure combinators) and its `L1-CIR` body satisfies the **Structured Kernel Subset (`SKS`)**:
1. **Total Bounded Iteration Only:** All loops are `for` loops over `0..N` (where `N` is a `const UInt` or loop-invariant affine parameter) lowered to `BoundedFold` (`Doc 75`). No unbounded `while`, no recursion, no dynamic heap allocation (`Vec`/`Map` growth).
2. **Pure Scalar & Affine Memory Ops:** All array/matrix/tensor accesses use **affine index expressions** $a_0 + \sum_j a_j i_j$ over enclosing loop induction variables $i_j$ and `const` shape parameters (keeping all index arithmetic strictly within `QF_LIA` — honoring `Doc 85` / `ADR-107` against `QF_NIA` undecidability).
3. **Zero Side Effects:** Body has empty effect row `uses []` (no `Io`, `Net`, `Db`, `Clock`, `Rand`, or panic/abort). Any fallible operation (such as `DivByZero` or `TotalF32` NaN creation) is explicitly modeled as a pure lane-level `Result` / masked sentinel lowered to deterministic status flags.

### 1.2 Three-Stage `L1-TensorIR` Hierarchy (MLIR / Polyhedral Design)

`L1-TensorIR` is structured as three progressively lower dialects (analogous to MLIR's `linalg` $\to$ `affine`/`scf` $\to$ `gpu`/`spirv`), all serialized in deterministic canonical SSA form:

```text
==========================================================================================
STAGE 1: TensorGraph IR  (High-Level Pure Value Semantics — Device-Agnostic)
==========================================================================================
  GExpr ::= Input(buf_id, TensorType<T, Shape>)
          | Const(val, TensorType<T, Shape>)
          | Map(op: PureScalarDag, args: [GExpr], shape: Shape)
          | Contraction(lhs: GExpr, rhs: GExpr, idx_maps: (AffineMap, AffineMap, AffineMap),
                        comb_mul: ScalarOp, comb_red: RedOp, mode: NumericMode)
          | Reduce(src: GExpr, axes: [Axis], op: RedOp, init: ScalarVal, mode: NumericMode)
          | Scan(src: GExpr, axis: Axis, op: AssocOp, inclusive: Bool, mode: NumericMode)
          | View(src: GExpr, perm_slice: AffineViewMap)          // Zero-copy transpose/slice/broadcast
          | BoundedFoldLift(iter_bounds: [AffineExpr], init: GExpr, body: GExpr)

==========================================================================================
STAGE 2: TileSchedule IR (Polyhedral Affine Loop Nest & Memory Promotion)
==========================================================================================
  SStmt ::= AffineFor(iv: Var, lb: AffineExpr, ub: AffineExpr, step: ConstUInt,
                      kind: Seq | ParGrid(Axis) | ParBlock(Axis) | ParWarp | Unroll,
                      body: [SStmt])
          | AllocTile(tile_id, Space::Shared | Space::Register, ElemType, TileShape,
                      bank_pad: ConstUInt, align: ConstUInt)
          | LoadTile(dst: tile_id, src: buf_id, affine_idx: [AffineExpr], mask: PredExpr)
          | StoreTile(dst: buf_id, src: tile_id, affine_idx: [AffineExpr], mask: PredExpr)
          | ComputeTile(op: MmaOp | SimdOp | ScalarDag, operands: [tile_id], acc: tile_id)
          | TreeReduce(tile: tile_id, tree_order: CanonicalBinary | SuperAccum, op: RedOp)
          | SyncScope(Workgroup | Subgroup)

==========================================================================================
STAGE 3: KernelIR (Explicit SIMT / Systolic Hardware IR — Pre-Backend Codegen)
==========================================================================================
  KMod  ::= Kernel(
              name: SymId,
              grid_dim: (AffineExpr, AffineExpr, AffineExpr),
              block_dim: (ConstUInt, ConstUInt, ConstUInt),
              shared_bytes: ConstUInt,
              numeric_mode: NumericMode,
              params: [KParam(buf_id, ElemType, ConstLen, AccessMode::ReadOnly | WriteOnly | ReadWrite)],
              body: KCfg   // Structured Control Flow Graph (no irreducible loops; UCF-annotated)
            )
```

### 1.3 Lowering Pure Zone A `BoundedFold` & `Matrix<R, C>` to `L1-TensorIR`

Gift v1.0's Zone A `for` loops lower to total `BoundedFold` (`Doc 75 §3.5`). Pass `P4.T1` (Tensor Lifting) recognizes canonical nested `BoundedFold` patterns and lifts them directly into Stage 1 `TensorGraph` nodes before polyhedral scheduling:

| Gift Surface / `L1-CIR` Pattern | Lifted `TensorGraph` Node | Polyhedral / Tile Schedule (`Stage 2`) |
| :--- | :--- | :--- |
| `for i in 0..R { for j in 0..C { out[i,j] = f(a[i,j], b[i,j]) } }` | `Map(f, [a, b], [R, C])` | Coalesced 1D/2D `ParGrid` + `ParBlock` + vector width `V in {4, 8}` |
| `for i in 0..M { for j in 0..N { acc = fold(0..K, 0, |s,k| s + a[i,k]*b[k,j]) } }` | `Contraction(a, b, (ik,kj->ij), Mul, Add, mode)` | 3-level tiling `(T_M, T_N, T_K)` + `Shared` double-buffering + TensorCore/MXU `MmaOp` |
| `Matrix.mul(a, b)` / `Tensor.matmul(a, b)` | `Contraction(...)` (direct) | Identical tiled schedule (zero difference between hand-written `BoundedFold` and stdlib combinator) |
| `a \|> map(f) \|> map(g) \|> reduce(axis, Add)` | Fused `Reduce(Map(g o f, a))` | Single-kernel producer–consumer fusion; zero intermediate global memory traffic |
| `a \|> transpose() \|> matmul(b)` | `Contraction(View(a, perm=[1,0]), b, ...)` | Folded into coalesced `LoadTile` indexing with shared-memory bank-conflict padding (`+1` or XOR swizzle) |

### 1.4 Polyhedral Fusion Legality & Theorem H1 (Semantic Preservation)

Let a Stage 1 `TensorGraph` $\mathcal{G}$ consist of iteration domains $\mathcal{D}_S \subset \mathbb{Z}^{d_S}$ defined by linear inequalities (Presburger sets over `const` parameters $\vec{p}$), read/write affine access relations $\mathcal{R}_S, \mathcal{W}_S$, and an original lexicographical schedule $\Theta_0$.

- **Dependence Polyhedron:** A data dependence $(S \to T)$ exists between statement instances $\vec{i} \in \mathcal{D}_S$ and $\vec{j} \in \mathcal{D}_T$ iff $\exists \vec{a}$ accessed by both (at least one write) and $\Theta_0(S, \vec{i}) \prec_{\text{lex}} \Theta_0(T, \vec{j})$.
- **Schedule Validity Condition:** A tiled/fused/interchanged affine schedule $\Theta'$ is legal iff for every dependence $(\vec{i}, \vec{j}) \in \Delta_{\text{dep}}(S \to T)$, $\Theta'(S, \vec{i}) \prec_{\text{lex}} \Theta'(T, \vec{j})$ holds over all parameter valuations $\vec{p} \ge 0$.
- **Strict Numerical Mode Constraint:**
  - Under `NumericMode.FastMath`: Reduction axes may be freely tiled, split, and reassociated across `ParGrid`/`ParBlock`.
  - Under `NumericMode.Deterministic`: Reduction axes **must** preserve the exact canonical reduction tree topology specified in §4.2; loop interchange across a reduction axis is permitted **only** if it preserves the exact operand pairing order of `TreeReduce` (or if Tier D2 `SuperAccum` exact associative fixed-point accumulation is selected).

**Theorem H1 (Polyhedral Lowering Semantic Preservation):** *For every well-typed `SKS` function $f$ in `L1-CIR`, if Stage 1 $\to$ Stage 2 $\to$ Stage 3 lowering succeeds and passes the Tier 1 SMT gate (§2.3), then for all valid input buffers $\vec{x}$:*
1. *Under `Deterministic` or `ExactFixed` mode, the output buffer bit-pattern $\llbracket \mathsf{KernelIR}(f) \rrbracket(\vec{x})$ is **bit-for-bit identical** to the sequential Zone A `BoundedFold` reference semantics $\llbracket f \rrbracket_{\text{ref}}(\vec{x})$.*
2. *Under `FastMath` mode, $\llbracket \mathsf{KernelIR}(f) \rrbracket(\vec{x})$ computes the exact same mathematical tensor contraction/map up to bounded IEEE-754 reassociation error, with zero out-of-bounds memory faults and zero race conditions.*

---

## 2. Pillar 2: Multi-Target Accelerator Codegen & Tier 1 SMT Verification

### 2.1 Swappable Class B Target Backends

Stage 3 `KernelIR` (and Stage 1 `TensorGraph` for whole-graph systolic accelerators) lowers through a clean, versioned **Class B Backend Trait Boundary** (`AccelBackend`). Upgrading, replacing, or adding a backend (e.g., CubeCL, MLIR/LLVM, Naga, or a future NPU SDK) requires zero changes to Gift v1.0 surface syntax, `L1-CIR`, or Wall 2.

| Target Backend | Artifact Format | Lowering Entry Point | Native Hardware Acceleration | Key Target-Specific Lowering Rules |
| :--- | :--- | :--- | :--- | :--- |
| **Vulkan** | SPIR-V 1.6 (`OpCapability Shader`, `VulkanMemoryModel`) | `KernelIR` | `SPV_KHR_cooperative_matrix`, subgroups (`OpGroupNonUniform*`) | Explicit `StorageBuffer` descriptor bindings; `OpControlBarrier` with `Workgroup` scope; `NoContraction` decoration enforced in `Deterministic` mode |
| **NVIDIA CUDA** | PTX 8.x / CUBIN (SM_80+, SM_90+) | `KernelIR` | `mma.sync` / `wgmma` Tensor Cores, `cp.async`, `__shfl_sync` | Shared-memory 32-bank XOR swizzle; `.rn` explicit rounding without FMA fusion in `Deterministic` mode; `bar.sync` uniform barrier |
| **Apple Metal** | MSL 3.x / AIR bitcode | `KernelIR` | `simdgroup_matrix`, Apple Silicon Unified Memory (`MTLResourceStorageModeShared`) | Zero-copy `UnifiedBuf` fast path avoiding host$\leftrightarrow$device PCIe staging copies; `threadgroup_barrier(mem_flags::mem_threadgroup)` |
| **WebGPU** | WGSL (W3C 1.0 + `subgroups`) | `KernelIR` | Browser & Wasm portable compute | Strict 16-byte uniform/storage alignment; WGSL static **Uniform Control Flow (UCF)** analysis guaranteed by Theorem H2(d); `f64` emulated via Dekker double-float (`f32x2`) or rejected at compile time if `RequireNativeF64` is set |
| **TPU / NPU** | StableHLO / TOSA / XLA-PJRT / CoreML / Qualcomm HTP | `TensorGraph` (Stage 1) + `TileSchedule` | Systolic MXU (`128x128` / `256x256`), INT8/BF16/FP8 NPU engines | Whole-graph static-shape lowering; rejects dynamic-shape loops (`DynTensor` must be bucketed/padded to static `const` shapes before NPU dispatch); explicit quant/dequant scale nodes |
| **`SimGpu` (DST)** | Pure Gift / Rust-0 CPU Reference | `KernelIR` & `TensorGraph` | Portable deterministic CPU + SIMD (`std.simd`) | Executes exact `KernelIR` grid/block/tree topology sequentially or via deterministic thread pool; validates all bounds & barriers dynamically as a redundant oracle during `@dst` |

### 2.2 Hardware Capability Profiles (`TargetCaps`)

Every backend exposes an immutable compile-time `TargetCaps` record (used as constants in the Tier 1 SMT verification conditions):

| `TargetCaps` Parameter | Vulkan Baseline | CUDA SM_80+ | Metal (Apple M-Series) | WebGPU Baseline | TPU v5 / NPU |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `max_workgroup_invocations` | `256` (min) / `1024` | `1024` | `1024` | `256` | Systolic MXU (`128x128`) |
| `max_workgroup_size_xyz` | `(256, 256, 64)` | `(1024, 1024, 64)` | `(1024, 1024, 1024)` | `(256, 256, 64)` | Static tile graph |
| `max_shared_mem_bytes` | `16,384` (min) / `49,152` | `49,152` – `167,936` | `32,768` | `16,384` | On-chip VMEM / SRAM |
| `subgroup_width` | `32` or `64` | `32` (warp) | `32` (simdgroup) | `4..128` (optional) | Vector lane width |
| `native_f64` | Optional feature | Yes | Emulated / `No` | `No` (emulated) | `No` (BF16/FP32/INT8) |

*Portable Profile Rule:* When compiling for `TargetProfile.Portable` (multi-backend dispatch), the compiler computes the **meet (minimum)** of all enabled `TargetCaps` so a single verified `KernelIR` is statically guaranteed to fit within every target's hardware limits.

### 2.3 Static Compile-Time Verification via Tier 1 SMT (`QF_LIA` + `QF_BV`)

Before any backend emits a single byte of SPIR-V, PTX, MSL, WGSL, or StableHLO, Pass `P4.T2` (`gift-tensor-verify`) translates every `KernelIR` module into four families of **decidable `QF_LIA` / `QF_BV` Verification Conditions (VCs)** discharged by Gift's existing Wall 1 Tier 1 SMT solver (reusing the exact `QF_LIA` solver already present for `const N: UInt` array bounds and `Decimal<S>`):

#### VC Family 1: Workgroup & Grid Dimension Legality (`VC-WG`)
For declared `block_dim = (B_x, B_y, B_z)` and `grid_dim = (G_x, G_y, G_z)` (parameterized by `const` shape variables $\vec{p} \in \mathbb{N}^m$):
$$\begin{aligned}
& 1 \le B_x \le C.\text{max\_x} \;\land\; 1 \le B_y \le C.\text{max\_y} \;\land\; 1 \le B_z \le C.\text{max\_z} \\
\land\; & B_x \cdot B_y \cdot B_z \le C.\text{max\_workgroup\_invocations} \\
\land\; & (\text{uses\_subgroup\_ops} \implies (B_x \cdot B_y \cdot B_z) \bmod C.\text{subgroup\_width} = 0) \\
\land\; & \forall \vec{p} \in \mathcal{P}_{\text{valid}}.\; 1 \le G_x(\vec{p}) \le C.\text{max\_grid\_x} \;\land\; \dots
\end{aligned}$$
Because $B_x, B_y, B_z$ are `const UInt`, the product $B_x \cdot B_y \cdot B_z$ is constant-folded before SMT submission, keeping the query strictly linear (`QF_LIA`).

#### VC Family 2: Static Shared-Memory Budget & Alignment (`VC-SHMEM`)
For all `AllocTile(id, Space::Shared, T_k, Shape_k, pad_k, align_k)` live simultaneously at any program point $p$ (computed via static liveness over the acyclic `KernelIR` tile-allocation graph):
$$\sum_{k \in \text{Live}(p)} \mathrm{align\_up}\Big(\big(\prod_{d} \mathrm{dim}_d(\text{Shape}_k) + \text{pad}_k\big) \cdot \mathrm{sizeof}(T_k),\; \text{align}_k\Big) \le C.\text{max\_shared\_mem\_bytes}$$
- **Zero Dynamic Shared Memory UB:** Variable-length `extern __shared__` allocations are forbidden in `KernelIR`; every shared tile has a compile-time `const` footprint.
- **Alignment Guarantee:** Every buffer/tile offset satisfies target-required alignment (e.g., `16`-byte alignment for WebGPU/WGSL storage structs and CUDA vectorized `float4` loads).

#### VC Family 3: Out-of-Bounds-Free Global & Shared Indexing (`VC-OOB`)
For every `LoadTile` / `StoreTile` accessing buffer `B` of static length `N` (where `N` is a `const UInt` or linear expression in $\vec{p}$) at affine index $e(\vec{g}, \vec{t}, \vec{i}, \vec{p})$ under path condition $\Phi_{\text{guard}}(\vec{g}, \vec{t}, \vec{i}, \vec{p})$ (including enclosing `if` predicates and `LoadTile` masks):
$$\forall \vec{g}, \vec{t}, \vec{i}, \vec{p}.\quad \Big(\Omega_{\text{grid}}(\vec{g}) \land \Omega_{\text{block}}(\vec{t}) \land \Omega_{\text{loop}}(\vec{i}) \land \Phi_{\text{guard}}\Big) \implies \Big(0 \le e(\vec{g}, \vec{t}, \vec{i}, \vec{p}) < N\Big)$$
- **Automatic Tail-Tile Predication:** When a problem dimension `N` is not an exact multiple of tile size `T`, Stage 2 automatically injects the affine mask $\Phi_{\text{guard}} \equiv (e < N)$ and fills out-of-range lanes with the identity element (`0` for `Add`, `1` for `Mul`, $-\infty$ for `Max`) so `VC-OOB` discharges automatically without user boilerplate.
- **Nonlinear Index Guardrail (Honoring `ADR-107`):** If a user-written index expression multiplies two runtime/symbolic variables (e.g., `i * j` where neither is a `const` stride, leaving `QF_LIA` for `QF_NIA`), Tier 1 SMT does **not** hang or guess: it either uses `std.tensor`'s linearized `Matrix<R, C>` stride (`i * C + j` with `const C: UInt`, which IS linear in `QF_LIA`!) or rejects the raw nonlinear expression with diagnostic `E-ACCEL-NONLINEAR-INDEX`, offering a one-line fix to use `Matrix<R, C>` indexing or explicit bounded runtime `try_get`.

#### VC Family 4: Barrier & Uniform Control Flow (UCF) Deadlock Freedom (`VC-UCF`)
A GPU warp/workgroup deadlocks if some threads execute `SyncScope(Workgroup)` while sibling threads in the same workgroup bypass it. `gift-tensor-verify` runs a static **Uniformity Lattice Analysis** (`Uniform` $\sqsubset$ `SubgroupUniform` $\sqsubset$ `ThreadVarying`) over `KernelIR`:
- `grid_id`, `const` parameters, and `Uniform` buffer loads have lattice value `Uniform`.
- `thread_id` (`local_invocation_id`) and loads indexed by `ThreadVarying` indices have lattice value `ThreadVarying`.
- **Soundness Rule:** Every `SyncScope(Workgroup)` must have control-dependence predicate $\Phi_{\text{ctrl}}$ classified as `Uniform`; every `SyncScope(Subgroup)` must have $\Phi_{\text{ctrl}} \sqsubseteq \text{SubgroupUniform}$.
- Violating this rule emits `E-ACCEL-DIVERGENT-BARRIER` at compile time—simultaneously guaranteeing deadlock-free CUDA/Vulkan/Metal execution AND 100% static acceptance by WebGPU's WGSL uniform-control-flow validator.

#### Optional Wall 2 `GFC1 v2` Certificate Export (`+0 LOC` Wall 2 TCB)
For regulated safety-critical or financial kernels requiring independently auditable proofs, Wall 1 can optionally emit `VC-WG`, `VC-SHMEM`, and `VC-OOB` proof witnesses into `GFC1 v2` using **existing** Wall 2 primitives (`0x05 LinearIneq` for Farkas/Presburger affine bounds and `0x0B IntervalCert` from `Doc 101` for bounded index envelopes) — adding **zero lines of code** to `gift-verifier`.

---

## 3. Pillar 3: Host–Device Memory Safety & Zero Data Races (MVS-2A Across `effect Gpu`)

### 3.1 The Root Cause of CUDA / OpenCL / Vulkan Memory Bugs

In C++/CUDA, OpenCL, and raw Vulkan, a host pointer `d_ptr` (or `VkBuffer`) is an **untracked raw handle**: host code can launch `kernel<<<G, B>>>(d_ptr)` asynchronously and immediately call `cudaMemcpy(h_out, d_ptr, ...)` or `cudaFree(d_ptr)` on another thread or stream before the kernel finishes, creating silent data races and DMA use-after-free (UAF).

Gift eliminates this entire vulnerability class at compile time by reusing **MVS-2A** (`Doc 94`: Invariants `I1` Aliasing XOR Mutability, `I2` Ancestor/Descendant Freeze, `I3` 1-Shot Linear Lease & `!CPS` Pin Discipline, `I4` Reverse-LIFO Drop) across the `effect Gpu` capability boundary.

### 3.2 Memory Spaces & Linear Buffer Types (`std.gpu`)

```text
// Zero new keywords: parameterized pure types + MVS-2A ownership modes

type MemSpace =
  | HostPinned       // Page-locked DMA-capable host RAM
  | DeviceLocal      // Discrete GPU VRAM / TPU HBM / NPU SRAM
  | UnifiedCoherent  // Apple Silicon / Grace-Hopper / UMA coherent memory

// Linearly owned typed accelerator buffer with static linear length N
type Buffer<T: ScalarElem, const N: UInt, const S: MemSpace>    // Linear (non-Copy), MVS-2A tracked

// Non-owning disjoint sub-view (borrow-checked by MVS-2A + QF_LIA slice disjointness)
type BufferSlice<T: ScalarElem, const OFF: UInt, const LEN: UInt, const S: MemSpace>

// 1-Shot Linear Lease representing an in-flight asynchronous device operation (!CPS, must_use)
type InFlight<Out>   // Holds moved output buffers + frozen read-loans until Gpu.sync / scope exit
```

### 3.3 Ownership Transfer Protocol Across `effect Gpu`

Every host $\leftrightarrow$ device transfer and kernel launch is an operation on `effect Gpu` obeying strict MVS-2A state transitions on the permission context $\Delta_\ell = (\Gamma, \Omega_\ell, \Lambda_\ell, \mathcal{A}_\ell, \mathcal{D}_\ell)$ (`Doc 94 §1`):

```text
effect Gpu {
  // 1. Allocation (returns linearly owned Buffer in DeviceLocal or UnifiedCoherent space)
  fn alloc<T: ScalarElem, const N: UInt>(val init: T)
    -> Result<Buffer<T, N, DeviceLocal>, GpuErr>

  // 2. Host -> Device Upload: borrows host slice (read) or moves host buffer (take)
  fn upload<T: ScalarElem, const N: UInt>(read src: [T; N])
    -> Result<Buffer<T, N, DeviceLocal>, GpuErr>

  // 3. Asynchronous Kernel Dispatch (Zero-Race MVS-2A Lease Protocol):
  //    - Input buffers passed `read`: frozen in host context for the lifetime of InFlight<Out>
  //    - Output/in-place buffers passed `take`: MOVED out of host context into device ownership!
  //    - Host CANNOT read, mutate, alias, or drop `out_buf` until `sync(ticket)` returns it.
  fn dispatch<In, Out>(
    read kernel: CompiledKernel<In, Out>,
    read inputs: In,
    take outputs: Out,
    read mode: NumericMode
  ) -> Result<InFlight<Out>, GpuErr>

  // 4. Synchronous Fence / Ownership Return: waits on hardware fence, releases read-freezes,
  //    and moves ownership of `Out` back to host context.
  fn sync<Out>(take ticket: InFlight<Out>) -> Result<Out, GpuErr>

  // 5. Device -> Host Download: requires host ownership (impossible while InFlight!)
  fn download<T: ScalarElem, const N: UInt>(read src: Buffer<T, N, DeviceLocal>)
    -> Result<[T; N], GpuErr>
}
```

#### Visual Lifecycle of a Zero-Race Kernel Launch

```text
Host Scope (L1-MemIR)                      Device Command Queue (effect Gpu)
---------------------                      ---------------------------------
let a: Buffer<TotalF32, 4096, Dev>         
let b: Buffer<TotalF32, 4096, Dev>         
let c: Buffer<TotalF32, 4096, Dev>         
   |                                       
   |  Gpu.dispatch(matmul, read (a, b), take c)
   |---- [a, b: Frozen (I2)] ------------->|  Kernel K1 enqueued on stream
   |---- [c: MOVED -> Tombstone (I1)] ---->|  Exclusive device write access to c
   |                                       |
   |  (Host tries `c[0]` or `Gpu.download(c)` -> COMPILE ERROR: E-ACCEL-USE-WHILE-INFLIGHT!)
   |  (Host tries `Gpu.dispatch(..., take a)` -> COMPILE ERROR: E-ACCEL-MUT-FROZEN-BUFFER!)
   |  (Host MAY read `a`, `b` concurrently on another read-only kernel K2!)
   |                                       |
   |<--- [Hardware Fence Complete] --------|  K1 finishes
   |  let c = Gpu.sync(ticket)?            
   |  [a, b: Unfrozen; c: Owned by Host]   
   v                                       
Gpu.download(read c)?   // Statically guaranteed race-free & UAF-free!
```

### 3.4 Multi-Kernel Pipelining, Disjoint Slices & Automatic Barrier Synthesis

To avoid forcing a full host stall (`Gpu.sync`) between consecutive GPU kernels, `std.gpu` supports **chained device pipelining** via `Gpu.then(take ticket1, |out1| ...)` and **disjoint buffer partitioning**:

1. **Chained Kernel Pipelines (Zero Host Stall):** Passing `take ticket1` into `Gpu.then` transfers ownership of `Out1` directly from Kernel 1 to Kernel 2 on the device command queue. The runtime inserts a lightweight GPU-side execution/memory barrier (`VkMemoryBarrier2` / CUDA stream ordering / Metal `MTLFence`) without waking the host CPU.
2. **Disjoint Sub-Buffer Partitioning (`split_at`):** Splitting `take buf: Buffer<T, N, S>` at compile-time offset `const K: UInt` (with `QF_LIA` proof `0 <= K <= N`) yields two independent linear tokens `(BufferSlice<T, 0, K, S>, BufferSlice<T, K, N - K, S>)`. Two concurrent streams/kernels can mutate disjoint halves simultaneously with zero locks and zero data races, then rejoin them via `Buffer.join(take left, take right)`.
3. **Structured Scope (`Gpu.scope`) & Cancellation Safety (`Doc 88` + `Doc 96`):**
   - `InFlight<Out>` is statically marked **`!CPS`** (cannot be held live across a Zone B `PersistedCps` durable checkpoint — `Doc 96` — emitting `E-ACCEL-INFLIGHT-ACROSS-CPS`).
   - If a host task holding `InFlight<Out>` is cancelled or returns early via `?`, Gift's deterministic reverse-LIFO drop (`I4`) executes the **Bounded Device Drain** protocol: signals command-buffer cancellation (if supported by backend) and awaits the hardware fence **before** releasing any host-pinned backing memory (`HostPinned` / `UnifiedCoherent`) or device allocation. Thus, a cancelled host task can **never** free a buffer while a GPU DMA engine is still writing to it.

**Theorem H3 (Host–Device Race & UAF Freedom):** *Under MVS-2A Invariants `I1`–`I4` extended with linear `Buffer<T, N, S>` and `!CPS` `InFlight<Out>` leases:*
1. **Zero Host–Device Data Races:** At every execution instant $t$, for every physical memory byte $m$ backing any buffer $B$, either (a) no kernel is accessing $m$, (b) all active host and device accesses to $m$ are `read`-only, or (c) at most one entity (either host OR a single device kernel invocation) holds exclusive `mut`/`take` ownership of $m$.
2. **Zero DMA Use-After-Free:** No `Buffer` destructor (`Drop`) can execute while any `InFlight` lease referencing that buffer (either by `read` freeze or `take` move) remains active on any device queue.
3. **Zero Silent Leak Across Crashes/Checkpoints:** No `InFlight` handle can survive into a serialized `PersistedCps` frame (`!CPS` static rejection).

---

## 4. Pillar 4: Deterministic Numerical Reproducibility Mode

### 4.1 Why Standard GPU Execution Violates Determinism

Standard GPU frameworks (CUDA/cuBLAS, PyTorch default, Vulkan compute) exhibit **four independent sources of bit-level non-determinism**:
1. **Non-Associative Parallel Reductions:** Floating-point addition fails associativity ($(a + b) + c \ne a + (b + c)$). Using `atomicAdd` across workgroups lets physical SM/CU scheduling dictate summation order, varying results across runs on the *same* GPU.
2. **FMA Contraction Drift:** Compilers opportunistically fuse `a * b + c` into single-rounding `fma(a, b, c)` on some targets/instructions and leave two-rounding `add(mul(a, b), c)` on others.
3. **Denormal (Subnormal) & NaN Divergence:** Fast-math flags enable Flush-To-Zero (FTZ) / Denormals-Are-Zero (DAZ), and hardware differs on quiet-NaN payload propagation and `-0.0` vs `+0.0` signs.
4. **Vendor Transcendental Approximations:** `__sinf`, `exp2`, and `rsqrt` vary by 1–4 ULPs across NVIDIA, AMD, Apple, and Intel GPUs.

### 4.2 Three-Tier `NumericMode` Specification

Gift models numerical reproducibility as a first-class **value-level policy** (`NumericMode`) checked statically by `L1-TensorIR` (zero new keywords):

| `NumericMode` Variant | Target Use Case | Reduction Semantics | FMA & Elementary Ops | Bit-Exact Cross-Vendor Parity? |
| :--- | :--- | :--- | :--- | :--- |
| **`FastMath`** | ML training, graphics, approximate search | Hardware-optimal warp/atomic reduction; Tensor Core TF32/FP16/BF16 accumulation allowed | FMA contraction & fast hardware transcendentals allowed | **No** (max throughput; forbidden inside `@dst` exact-hash checks unless explicitly wrapped in `Approx<T>`) |
| **`Deterministic` (Tier D1: `BitExactTree`)** | `@dst` simulation, ML evaluation, scientific reproducibility, cross-GPU regression | **Canonical Logical-Index Binary Tree** (§4.3); `atomicAdd` on floats **statically forbidden** (`E-ACCEL-NONDET-ATOMIC`) | FMA contraction **disabled** (explicit `fma(a,b,c)` required if wanted); strict IEEE-754 RNE; FTZ/DAZ **disabled**; `TotalF32`/`TotalF64` NaN-quarantine & `-0.0 -> +0.0` (`Doc 101`); canonical polynomial/table elementary ops | **YES — Bit-for-Bit Identical** across CUDA, Vulkan, Metal, WebGPU, and `SimGpu` CPU |
| **`ExactFixed` (Tier D2: `SuperAccum`)** | Financial risk modeling (VaR, CVaR, Monte Carlo Greeks, portfolio PnL), `@conservation` ledgers | **Associative Exact Fixed-Point / Kulisch-Style Superaccumulator** (`I128` / `Decimal<S>` / binned exact accumulator) | Exact integer / `I256`-widened `Decimal<S>` arithmetic (`Doc 101` Theorem A1) | **YES — Bit-Exact AND Schedule/Tile-Size Independent** (mathematically associative!) |

### 4.3 Canonical Deterministic Reduction-Tree Ordering (`DetReduce`)

To guarantee bit-exact reproducibility independent of GPU SM count, warp size (`32` vs `64`), or hardware threadblock scheduling, `L1-TensorIR` enforces the **Canonical Logical-Index Reduction Tree** (`DetReduce`) in `Deterministic` mode:

```text
Input Vector X[0..N] (logical indices i = 0, 1, ..., N - 1)
Fixed Canonical Fan-In Block Size: B_det = 256  (independent of hardware warp/SM count)

Phase 1 (Intra-Block Canonical Binary Tree — K = ceil(N / 256) blocks):
  Each logical block b in 0..K owns slice X[256*b .. min(256*(b+1), N)].
  Out-of-bounds tail lanes [N .. 256*K) are padded with exact identity element e_id.
  Tree reduction proceeds in strictly fixed stride order s = 1, 2, 4, 8, 16, 32, 64, 128:
    Level 0:  v_0[j] = X[256*b + j]
    Level 1:  v_1[j] = op(v_0[2j], v_0[2j + 1])        for j in 0..128
    Level 2:  v_2[j] = op(v_1[2j], v_1[2j + 1])        for j in 0..64
    ...
    Level 8:  Partials[b] = op(v_7[0], v_7[1])         (single deterministic scalar per block)
  Output written to deterministic slot `Partials[b]` (ZERO atomic operations!).

Phase 2 (Recursive Deterministic Tree over Partials[0..K]):
  While K > 1:
    Dispatch Phase 1 over Partials[0..K] -> Partials_next[0..ceil(K / 256)]
    K <- ceil(K / 256)
  Final Result = canonicalize_total(Partials[0])       (-0.0 -> +0.0; NaN -> Err(FloatErr.NaN))
```

#### Why `DetReduce` Guarantees Bit-Identity Across All Hardware (Theorem H4)
1. **Hardware-Topology Independence:** The parenthesization tree $\mathcal{T}(N, B_{\text{det}}=256)$ is a pure mathematical function of $N$ alone—it never depends on how many SMs/CUs the GPU has, whether warp width is 32 (NVIDIA/Apple) or 64 (AMD), or the order in which blocks finish.
2. **Backend Codegen Enforcement:**
   - **Vulkan/SPIR-V:** Emits `OpDecorate %op NoContraction` on every arithmetic instruction; forbids `OpAtomicFAddEXT`.
   - **CUDA/PTX:** Emits explicit `.rn` instructions (`add.rn.f32`, `mul.rn.f32`) with `--fmad=false` and `--ftz=false` on the kernel module; forbids `atomicAdd` on float accumulators.
   - **Metal/MSL:** Compiles pipeline with `fastMathEnabled = false` (`MTLCompileOptions`) and explicit IEEE-754 rounding.
   - **WebGPU/WGSL:** Uses strict IEEE-754 operations without relaxed-math extensions; `TotalF64` lowers to exact Dekker double-float (`f32x2`) canonicalized to `TotalF64` on download (or requires `TargetCaps.native_f64` when configured).
3. **Tier D2 (`ExactFixed` / `SuperAccum`) for Financial Risk Modeling:**
   - When computing portfolio Value-at-Risk (VaR), expected shortfall, or Monte Carlo payoff sums over `Decimal<S>` or scaled `I64`/`I128` fixed-point lanes, addition in $\mathbb{Z} / 2^{128}$ (with overflow-checked carry flags) is **strictly associative and commutative**.
   - Alternatively, for `TotalF64` inputs in `ExactFixed` mode, `L1-TensorIR` lowers reductions to a **ReproBLAS-style binned superaccumulator** (fixed-exponent 64-bit integer accumulator bins covering the IEEE-754 binary64 exponent range, finalized with a single exact rounding to `TotalF64` or `Decimal<S>`). Because integer bin accumulation is associative, even arbitrary tile sizes yield the **exact same bit-identical result** with zero catastrophic cancellation.

### 4.4 Integration with `@dst` & `GFTREC01` Flight Recorder

Because GPU execution is mediated solely through `effect Gpu`:
- **Zero-GPU CI & Tier 2 DST:** Swapping `handle Gpu` to `SimGpu` runs the exact `L1-TensorIR` `KernelIR` (including `DetReduce` tree order, `VC-OOB` runtime assertions, and `TotalF64` normalization) on CPU. Every `@dst` seed produces the **exact same `BLAKE3` state hash** on a developer laptop, a headless Linux CI runner, an Apple M-series Mac, and an NVIDIA H100 production node.
- **Fault Injection in DST:** `SimGpu` deterministically injects `GpuErr.DeviceLost`, `GpuErr.OutOfMemory`, and `GpuErr.Timeout` at seeded dispatch boundaries to test Zone B fallback/retry/compensation handlers (`Doc 96`) without needing hardware faults.
- **`GFTREC01` Replay:** Flight-recorder traces record `(kernel_hash, numeric_mode, input_digest, output_digest)` at `effect Gpu` boundaries so production incidents replay offline with zero drift.

---

## 5. Unified Diagnostic Registry Extensions (Track B4 — Non-Colliding)

All Track B4 diagnostics use the reserved `E-ACCEL-*` / `W-ACCEL-*` prefix (zero collision with the 466 canonical v1.0 codes in `Doc 98`):

| Code | Pass | Severity | Trigger Condition | Actionable Fix / Hint |
| :--- | :--- | :--- | :--- | :--- |
| **`E-ACCEL-NON-SKS-BODY`** | `P4.T1` | Error | Kernel body uses unbounded `while`, recursion, heap allocation, or non-empty `uses [...]` effect row | Rewrite loop as bounded `for i in 0..N` (`BoundedFold`) and move side effects outside `Gpu.dispatch` |
| **`E-ACCEL-NONLINEAR-INDEX`** | `P4.T2` | Error | Buffer index expression exits `QF_LIA` (e.g., product of two non-`const` variables `i * j`) | Use `Matrix<T, R, C>` with `const C: UInt` stride or explicit runtime bounds check |
| **`E-ACCEL-WORKGROUP-LIMIT`** | `P4.T2` | Error | `VC-WG` fails: `block_dim` exceeds `TargetCaps.max_workgroup_invocations` or subgroup alignment | Reduce tile/block size or target a hardware profile with higher workgroup capacity |
| **`E-ACCEL-SHMEM-OVERFLOW`** | `P4.T2` | Error | `VC-SHMEM` fails: live shared-memory tiles + bank padding exceed `TargetCaps.max_shared_mem_bytes` | Reduce tile dimensions `(T_M, T_N, T_K)` or disable double-buffering for this stage |
| **`E-ACCEL-OOB-INDEX`** | `P4.T2` | Error | `VC-OOB` counterexample found: affine index can exit `[0, N)` for valid grid/block coordinates | Add guard predicate `if idx < N` or let `std.tensor` auto-predicate the tail tile |
| **`E-ACCEL-DIVERGENT-BARRIER`** | `P4.T2` | Error | `VC-UCF` fails: `SyncScope(Workgroup)` reachable under `ThreadVarying` branch predicate | Hoist barrier outside thread-dependent branch to guarantee deadlock freedom & WGSL UCF |
| **`E-ACCEL-USE-WHILE-INFLIGHT`** | `P4.1` | Error | Host reads, mutates, or drops a `Buffer` moved (`take`) into an active `InFlight<Out>` lease | Call `Gpu.sync(ticket)?` to reclaim ownership, or chain work via `Gpu.then(ticket, ...)` |
| **`E-ACCEL-MUT-FROZEN-BUFFER`** | `P4.1` | Error | Host or second kernel attempts `take`/`mut` on a `Buffer` currently frozen (`read`) by an active `InFlight` lease | Wait for `Gpu.sync` or partition into disjoint `BufferSlice`s via `split_at` |
| **`E-ACCEL-INFLIGHT-ACROSS-CPS`** | `P4.5` | Error | `!CPS` linear `InFlight<Out>` value is live across a Zone B `PersistedCps` durable checkpoint | Synchronize via `Gpu.sync(ticket)?` and persist the materialized host value before checkpointing |
| **`E-ACCEL-NONDET-ATOMIC`** | `P4.T1` | Error | Unordered floating-point atomic accumulation requested under `NumericMode.Deterministic` | Use `std.tensor.reduce` (`DetReduce` canonical tree), `ExactFixed` (`SuperAccum`), or opt into `FastMath` |
| **`E-ACCEL-FLOAT-TO-ZONE-A`** | `P2.5` | Error | Zone C GPU `Tensor<TotalF32/TotalF64>` value crosses directly into Zone A `core_m0` without discretization | Apply deterministic `discretize_bps` / `threshold_bool` at the Zone C $\to$ Zone A boundary |
| **`W-ACCEL-BANK-CONFLICT`** | `P4.T1` | Warning | Shared-memory tile stride causes $\ge 4$-way bank conflict on target architecture | Allow compiler XOR swizzle or `+1` pad column in `TileSchedule` |

---

## 6. Track B4 Architecture Decision Records (Draft for M43 ADR Ledger)

- **`ADR-M43-B4.1` (Zero-Keyword `L1-TensorIR` as Class B Branch):** Heterogeneous compute is introduced purely through `std.tensor` / `std.gpu` + `L1-TensorIR` (reusing `Matrix<R, C>`, `const N: UInt`, `BoundedFold`, and `effect Gpu`) with `+0` global keywords, `+0` `@` attributes, and `+0` LOC Wall 2 TCB.
- **`ADR-M43-B4.2` (Tier 1 `QF_LIA` Gate Over Hardware Codegen):** Every accelerator kernel must pass static `VC-WG`, `VC-SHMEM`, `VC-OOB`, and `VC-UCF` verification in Wall 1 `QF_LIA`/`QF_BV` prior to SPIR-V/PTX/MSL/WGSL/StableHLO emission; nonlinear indices are rejected rather than invoking undecidable `QF_NIA`.
- **`ADR-M43-B4.3` (MVS-2A Linear `InFlight<Out>` Host–Device Protocol):** Asynchronous GPU/TPU/NPU launches consume output buffers by `take` move and freeze input buffers by `read` loan until `Gpu.sync` or `Gpu.then`, statically eliminating host–device data races and DMA UAF, with `!CPS` pinning and bounded cancellation drain.
- **`ADR-M43-B4.4` (Canonical `DetReduce` & `SuperAccum` Reproducibility):** `NumericMode.Deterministic` enforces fixed-topology logical-index binary reduction trees (`B_det = 256`, no float atomics, no FMA contraction, `TotalF64` canonicalization) for bit-exact parity across all GPUs and `SimGpu` DST, while `NumericMode.ExactFixed` adds associative fixed-point / superaccumulator reductions for financial risk modeling.

---

## 7. Honest Boundary, Residual Risks & 25-Point Constitutional Audit

### 7.1 Honest Boundary & Residual Risks
1. **Vendor Driver, Firmware & Silicon TCB:** Gift's static verification proves `KernelIR` bounds, shared-memory, barrier uniformity, and host–device ownership, but cannot verify proprietary GPU driver JITs (NVIDIA PTXAS, Apple Metal compiler, Qualcomm HTP) or hardware ECC/cosmic-ray bit flips. Mitigation: `SimGpu` differential fuzzing against hardware outputs in CI and optional `GFC1 v2` certificate export for the IR-level proof.
2. **Proprietary NPU Graph Compilers:** Many edge NPUs only accept fixed-shape quantized graphs and apply opaque vendor graph rewrites that may alter `FastMath` ULPs. Mitigation: NPU backends reject `NumericMode.Deterministic` unless the target supports bit-exact integer (`ExactFixed`) execution or verified IEEE-754 mode.
3. **Nonlinear / Sparse Irregular Indexing:** Sparse graph / unstructured mesh kernels (`csr_vals[col_idx[k]]`) have data-dependent indices outside `QF_LIA`. Mitigation: `std.tensor.sparse` explicitly inserts predicated runtime bounds checks (`idx < N ? buf[idx] : id`) verified to satisfy `VC-OOB` without sacrificing memory safety.

### 7.2 25-Point Supreme Audit Constitution Compliance Summary

| Constitutional Axis | Status | Verification Evidence |
| :--- | :---: | :--- |
| **1. Zero-Fear-of-Backend-Complexity** | **PASS** | Developers write pure Gift `Matrix<R, C>` / `BoundedFold` / `std.tensor` pipelines; compiler handles tiling, bank padding, SPIR-V/PTX/MSL/WGSL codegen, and barrier insertion. |
| **2–4. Minimal Core & +0 Keyword / +0 `@` Budget** | **PASS** | Strictly **+0 global keywords** and **+0 `@` attributes**; reuses `Matrix<R, C>`, `const N: UInt`, `BoundedFold`, MVS-2A, and `effect`. |
| **6–7. MVS-2A Ownership & Zero-Race Memory Safety** | **PASS** | Theorem H3 proves zero host–device races and zero DMA UAF via `Buffer<T, N, S>` move/freeze + `!CPS` `InFlight<Out>` leases. |
| **12–13. Dual-Wall & `{syn, sha2}` Wall 2 Hygiene** | **PASS** | **`+0 LOC` Wall 2 TCB**; `L1-TensorIR` & `VC-WG/SHMEM/OOB/UCF` run in Wall 1, optionally exporting to existing `GFC1 v2` `0x05`/`0x0B`. |
| **14. 3-Zone / Mode 0 Zero-Float Isolation** | **PASS** | Floats & GPU runtimes stay strictly in Zone C; Zone A entry requires deterministic discretization (`E-ACCEL-FLOAT-TO-ZONE-A`). |
| **18–19. Deterministic DST & Reproducibility** | **PASS** | Theorem H4 guarantees bit-identical cross-vendor & `SimGpu` CPU execution under `Deterministic` (`DetReduce`) and `ExactFixed` (`SuperAccum`). |
| **23–25. Class B Swappability & Zero v1.0 Drift** | **PASS** | Fully swappable post-v1.0 backend/library track; zero changes to Gift v1.0 EBNF, `L1-CIR`, `M0-ANF`, or `Doc 98` v1.0 diagnostic codes. |
