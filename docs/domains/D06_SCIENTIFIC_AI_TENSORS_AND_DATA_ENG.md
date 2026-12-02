> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md)

# Domain D06: Scientific Computing, AI/ML Tensor Systems, and Streaming Data Engineering

| Metadata | Specification Value |
| :--- | :--- |
| **Document ID** | `GIFT-DOMAIN-D06` |
| **Language Baseline** | Gift Core v1.0 (Frozen 21-Keyword Strict LL(1) Surface) |
| **Trust Boundary Policy** | Zero New Global Keywords · Zero Wall 2 TCB Bloat |
| **Normative Language** | `MUST`, `MUST NOT`, `SHOULD`, and `MAY` are interpreted per RFC 2119 |
| **Related Specifications** | `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`, `spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`, `spec/06_VERIFICATION_AND_WALL2_TCB.md`, `TRUST_BOUNDARY.md`, `OPEN_GAPS.md` |

## 1. Architectural Charter and Selective Control Principles

Scientific simulation, tensor-centric machine learning, autonomous AI agent orchestration, GPU/SIMD kernel compilation, and high-throughput streaming data engineering share a common structural hazard: they couple high-stakes mathematical or operational invariants with massive external compute ecosystems that are inherently non-deterministic, floating-point sensitive, or untrusted. Conventional languages force developers into an untenable binary choice between slow pure interpreters with weak guarantees or unsafe systems languages that demand manual lifetime, concurrency, and FFI plumbing.

Gift resolves this tension through **Selective Control** across its Three-Zone architecture (`Zone A <: Zone B <: Zone C`) without adding a single keyword beyond the frozen 21-word vocabulary (`type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within`; contextual `in`, `by`; loop-only `break`, `continue`) and without expanding the zero-dependency Wall 2 Trusted Computing Base (TCB). Developers declare domain intent—dimensional laws, tensor shape and broadcast invariants, error-bound enclosures, AI policy/budget gates, and incremental view conservation—while the compiler handles MVS-2A value-reuse memory management, `JPI_5` refinement inference, affine SLP/SPIR-V lowering, and Zone C foreign-library containment.

## 2. Domain Scope and MECE Sub-Domain Decomposition

Domain D06 partitions into five mutually exclusive, collectively exhaustive (MECE) sub-domains. Each sub-domain owns a distinct mathematical abstraction and runtime execution boundary while composing cleanly over shared Gift Core v1.0 primitives.

| Sub-Domain | Core Abstraction | Primary Zone Split | Canonical Repo Anchors |
| :--- | :--- | :--- | :--- |
| **D06.1 Numerical & Physical Simulation** | `TotalF64`, SI `SiDim` ($\mathbb{Z}^7$), `Decimal<S>`, interval/affine error certificates | Zone A kernels; Zone B time-stepping | `std/core/unit.gift`, `std/core/math.gift`, `std/core/decimal.gift` |
| **D06.2 Compile-Time Shape-Typed Tensors** | Const-generic `Array<T, N>`, `Shape<R>`, `TensorView<T, R>`, `JPI_5` Octagon refinements | Zone A shape/stride contracts; Zone B/C buffers | `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` (`G_const`, $\mathcal{I}_{\text{Oct}}$) |
| **D06.3 AI/ML Inference & Agent Orchestration** | `Untrusted<AgentProposal>`, `AiPort`, `AiBudget`, 4-layer Zone A gate, `SimLlm` | Zone A policy gates; Zone B CPS/replay; Zone C inference | `std/dist/ai.gift`, `GFTREC01` replay, `PersistedCps` |
| **D06.4 GPU & SIMD Compute** | `UpqModule` -> SPIR-V 1.6 (`spirv_emit`) + `gift-mk-gpu-spirv`; affine SLP -> AVX2/NEON | Zone A pure kernels; Wall 2 `MkId(8)` audit; Zone C drivers | `crates/gift-codegen/src/spirv_emit.rs`, `tcb/gift-mk-gpu-spirv/src/lib.rs`, `crates/gift-ir/src/polyhedral_vec.rs`, `crates/gift-codegen/src/simd_native.rs` |
| **D06.5 Streaming & Batch Data Engineering** | DBSP Z-Sets $(Z(A), +, 0, -)$, CALM monotonicity, Arrow/Parquet zero-copy `BufLease<S, N>` | Zone A delta algebra; Zone B DAG/watermarks; Zone C engines | `std/sys/async_io.gift`, `std/dist/events.gift`, `std/dist/reconcile.gift`, `GFABI1` |

### 2.1 D06.1: Numerical and Physical Simulation

Physical and financial-engineering simulations require bit-reproducible trajectories, immunity to dimensional unit confusion, and auditable numerical error bounds.

1. **NaN-Canonicalized Deterministic Floating-Point (`TotalF64` / `F32` / `F64`)**:
   - Base floating-point arithmetic obeys IEEE 754-2019 round-to-nearest-even (RNE) semantics with a single canonical quiet NaN bit pattern (`0x7FF8_0000_0000_0000` for `F64`, `0x7FC0_0000` for `F32`), eliminating signaling NaN traps and architecture-divergent NaN payload propagation across x86-64, AArch64, RISC-V 64, and WebAssembly.
   - `TotalF64` wraps `F64` with IEEE 754 `totalOrder` semantics (`by Eq, Ord, Hash, Codec`), enabling deterministic sorting, `std.map` keying, and canonical `GFCBOR1` serialization without hash entropy.
   - Transcendental operations (`sin`, `cos`, `exp`, `log`, `pow`) link against a single correctly rounded `gift-libm` baseline derived from CORE-MATH ($\le 0.5\text{ ULP}$), guaranteeing identical bit patterns across operating systems and host C libraries.
   - Saturating float-to-integer conversions (`.to_i64_sat()`) lock `NaN -> 0`, positive overflow to `MAX`, negative overflow to `MIN` (or `0` for unsigned), and finite values to truncation toward zero.

2. **SI Dimensional Algebra (`std.unit` / `unit`)**:
   - Gift's `unit` declaration and `std/core/unit.gift` model physical dimensions as the free abelian group $\mathbb{Z}^7$ over the seven SI base exponents `(m, kg, s, amp, kelvin, mol, cd)` via `SiDim` and `Quantity`.
   - Addition and subtraction (`quantity_add`) enforce component-wise exponent equality via `always` preconditions, while multiplication (`dim_mul`), division (`dim_div`), and integer exponentiation (`dim_pow`) operate by vector addition, subtraction, and scalar multiplication. Dimension checks fold statically in `G_const` or discharge via `QF_LIA` linear arithmetic with zero runtime overhead when erased in Zone A kernels.

3. **Interval and Affine Error-Bound Certificates**:
   - To certify numerical stability without requiring undecidable nonlinear real arithmetic (`QF_NRA`) inside Wall 2, simulations represent bounded uncertain quantities as explicit interval records `Interval64 { #1 lo: I64, #2 hi: I64 }` (scaled fixed-point / `Decimal<S>`) or outward-rounded `TotalF64` enclosures paired with affine noise terms $\hat{x} = x_0 + \sum_{k=1}^{m} x_k \epsilon_k$ ($\epsilon_k \in [-1, 1]$) that track first-order error correlations and curb interval wrapping.
   - Inclusion invariants (`always valid_interval: x.lo <= x.hi`, `keep enclosed: next.lo >= safe_min && next.hi <= safe_max`) lower directly to decidable linear arithmetic (`QF_LIA` / Octagon $\mathcal{I}_{\text{Oct}}$) and produce standard `GFC3-v1` certificates without adding floating-point solvers to Wall 2.

### 2.2 D06.2: Compile-Time Shape-Typed Tensors

Deep learning and scientific array codes routinely fail at runtime due to silent broadcasting bugs, transposed axes, or out-of-bounds strides. Gift provides compile-time shape and broadcast safety without introducing dependent types, type-level Turing completeness, or unbounded monomorphization.

1. **Const-Generic Fixed Shapes (`G_const` DAG)**:
   - Static small tensors and tile micro-kernels use fixed-size `Array<T, N>` and integer type arguments (`TypeArg ::= TypeExpr | IntLit`), evaluated strictly on the acyclic `G_const` dependency graph (`E-CONST-CYCLE` prevents non-terminating type-level computation).
   - Rank-1 principal inference (`JPI_5`) propagates known lengths and strides through the packed Octagon abstract domain ($\mathcal{I}_{\text{Oct}}$, $W_{\max}=16$) and `QF_IDL` difference logic, statically discharging index bounds ($0 \le i < D_k$) and eliminating runtime `ArithFault::BoundsFault` (`0x0015`) traps on hot inner loops.

2. **Refinement-Checked Dynamic-Extent Tensors (`TensorView<T, R>`)**:
   - Large or batch-variable tensors parameterize only on element type `T` and static rank `R` (e.g., `R = 2` for matrices, `R = 4` for NCHW/NHWC feature maps), carrying runtime extents and strides in `Array<U64, R>` alongside inline `always` / `keep` shape and broadcast contracts (e.g., `always matmul_inner: a.dims[1] == b.dims[0]`, `always broadcast_ok: a.dims[k] == b.dims[k] || a.dims[k] == 1 || b.dims[k] == 1`).
   - Because `TensorView<T, R>` is a read-only pure-value view over contiguous memory (`View<T>` / `FrozenView<T>`), it is covariant (`+`) in `T` when `T` contains no interior mutability, and zero-copy slicing preserves MVS-2A value semantics without lifetime annotations.

### 2.3 D06.3: AI/ML Inference and Agent Orchestration

Autonomous LLM agents and ML inference pipelines introduce adversarial untrusted inputs (prompt injection, poisoned retrieval chunks, malicious tool schemas) and stochastic outputs. Gift enforces a strict **Zone C -> Zone A -> Zone B Airlock**.

1. **Mandatory Sticky Taint Boundary (`Untrusted<T>`)**:
   - Every output crossing from Zone C inference or retrieval ports—structured completions (`Untrusted<AgentProposal>`), RAG context chunks, embedding scores, and Model Context Protocol (MCP) tool catalogs/results—enters wrapped in `Untrusted<T>`.
   - Taint is sticky: combining untrusted context with a system prompt still yields `Untrusted<AgentProposal>`. Inference ports (`port AiPort` in `std/dist/ai.gift`) MUST NOT hold side-effecting Zone B/C capabilities (database write, payment, email, shell).

2. **Four-Layer Zone A Policy Gate**:
   - Before any agent proposal triggers an external effect, it MUST pass a pure Zone A gate function (exemplified by `is_proposal_trusted`, `has_budget`, `consume_budget`, `requires_human_gate`, and `evaluate_proposal` in `std/dist/ai.gift`):
     1. **Schema & Structural Sanitization**: Strict `Codec` / RFC 8259 JSON decoding into closed algebraic types (`type ... = { | #1 ... }`) with explicit bounds and `Safe<Sink>` validation.
     2. **Conservation-Verified Budget & Rate Caps**: Monotonic token and micro-dollar budget accounting (`used_tokens + req_tokens <= max_tokens`, `used_cost_micros + req_cost_micros <= max_cost_micros`) verified via `always`/`keep`/`never` contracts in fixed-width `I64` / `Decimal<S>`.
     3. **Principal-Bound Authorization**: Caller-supplied tenant and actor scopes (`std.auth`) checked independently of model-generated arguments to prevent confused-deputy privilege escalation.
     4. **Risk-Tiered Human-in-the-Loop (HITL)**: Proposals below `auto_approve_bps` or touching high-risk actions return a structured decision that suspends Zone B `PersistedCps` workflows with zero pinned RAM until a signed approval matching the proposal digest arrives. Approved calls dispatch through `std.outbox` idempotency keys (`BLAKE3(session_id || step_seq || proposal_digest)`).

3. **Zone C Inference Seams (ONNX Runtime, GGUF, vLLM)**:
   - Model execution lives strictly in Zone C behind typed `port` declarations. Local runtimes (ONNX Runtime, `llama.cpp` GGUF, Candle/Burn) and remote HTTP/gRPC servers (vLLM, TensorRT-LLM, frontier APIs) execute behind `InProcessUnwindFirewall` (`panic = "unwind"` with `catch_unwind` in host release builds) or `OutOfProcessSandbox` (`--profile release-sandbox` with `panic = "abort"`), with `Secret<ApiKey>` injected only at the wire header boundary via `.expose_scoped` (`!CPS`, `!Codec`, `!Debug`).

4. **Deterministic `SimLlm` Replay and Adversarial DST**:
   - Under `by Sim` / `by Fuzz` (`TestOnly`, statically barred from Zone A via `E-TEST-DOMAIN-LEAK`), `port AiPort` binds to `SimLlm` in three modes:
     - **Cassette Replay (`GFTREC01`)**: Records and replays canonical request/response pairs keyed by `request_digest = BLAKE3(provider || model || canonical_prompt_gfcbor1 || schema_fingerprint)` with `@pii`-free scrubbing and zero secret material.
     - **Adversarial `FuzzLlm`**: Injects deterministic prompt-injection payloads, schema violations, tool-argument smuggling, and budget-exhaustion loops interleaved with timeout, crash, and duplicate-approval faults.
     - **Scripted Stubs**: Pure deterministic unit verification of Zone A policy gates at zero inference cost.

### 2.4 D06.4: GPU and SIMD Compute

High-throughput numerical and tensor kernels require both CPU vectorization and GPU compute offloading while preserving deterministic semantics and fail-closed safety.

1. **SPIR-V 1.6 Compute Emission (`spirv_emit`) and Wall 2 Verification (`gift-mk-gpu-spirv`)**:
   - `crates/gift-codegen/src/spirv_emit.rs` compiles `UpqModule` directly into deterministic, little-endian SPIR-V 1.6 (`.spv`) compute shaders (`ExecutionModel::GLCompute`, `MemoryModel::GLSL450`, `Capability::Shader`, `Capability::Int64`) with zero external crates.
   - Independently, the Wall 2 micro-kernel `tcb/gift-mk-gpu-spirv/src/lib.rs` (`MkId(8)`, `#![no_std]`, `#![forbid(unsafe_code)]`, 0 external dependencies, hard ceiling `<= 450` SLOC) audits the emitted `.spv` word stream before sealing a `CoreReceipt` (`GIFT-MK-GPU-SPIRV-V1\0`). It verifies:
     - Valid magic (`0x0723_0203`), version, non-zero ID bound, zero schema, and bounded instruction word counts.
     - Complete structured control flow: every `OpBranchConditional` (250) and `OpSwitch` (251) MUST be immediately preceded by `OpLoopMerge` (246) or `OpSelectionMerge` (247), otherwise rejecting with `SpirvError::UnstructuredDivergentBranch`.
     - **Uniform barrier safety**: every `OpControlBarrier` (224) MUST execute at merge-stack depth `mlen == 0`, otherwise rejecting with `SpirvError::NonUniformBarrier`.
     - **Acyclic call graph**: DFS over all `OpFunctionCall` (57) edges rejects recursion (`SpirvError::RecursiveCallDetected`) and unknown callees (`SpirvError::UnknownCallee`).
     - **Bounded workgroup shared memory**: sums all `STORAGE_CLASS_WORKGROUP` (4) variables via checked `u64` arithmetic and rejects if exceeding `SpirvLimits::max_workgroup_bytes` (default 32 KiB) with `SpirvError::WorkgroupMemoryExceeded`.

2. **Affine Loop Dependence Analysis and AVX2 / NEON SLP Vectorization**:
   - `crates/gift-ir/src/polyhedral_vec.rs` performs exact `i128` Euclidean GCD and Banerjee inequality dependence tests over affine subscript expressions (`AffineExpr`) and closed integer `LoopBound` intervals, using strictly deterministic `BTreeMap`/`BTreeSet` structures to emit `SlpPack` vectorization plans.
   - `crates/gift-codegen/src/simd_native.rs` lowers `SlpPack` plans directly to VEX-encoded x86-64 AVX2/SSE2 (`YmmReg`/`XmmReg`) and AArch64 128-bit NEON machine code for lane-exact integer/bitwise operations (`IAdd`, `ISub`, `IMul`, `BitAnd`, `BitOr`, `BitXor`) without invoking unverified floating-point reassociation.

### 2.5 D06.5: Streaming and Batch Data Engineering

Modern data pipelines blend real-time incremental view maintenance with columnar analytical batch processing. Gift grounds both in algebraic closure and linear zero-copy buffer ownership.

1. **DBSP Z-Sets and Incremental View Maintenance (IVM)**:
   - A stream element is a **Z-Set**—a finite map $f : A \to \mathbb{Z}$ from canonical `Codec + Ord` records to signed integer weights (`I64`), where positive weights represent insertions and negative weights represent retractions. Z-Sets form an abelian group $(Z(A), +, 0, -)$ under pointwise weight addition with zero-weight pruning.
   - Linear operators (selection $\sigma$, projection $\pi$, union, group-by sums) are self-incremental ($\Delta(\mathcal{L}(s)) = \mathcal{L}(\Delta s)$), while bilinear equijoins incrementalize exactly via $\Delta(a \bowtie b) = (\Delta a \bowtie b) + (a \bowtie \Delta b) + (\Delta a \bowtie \Delta b)$.
   - **CALM Alignment**: Monotone Z-Set accumulations (insert-only semilattice merges) run coordination-free in Zone B partitions. Non-monotone operators (retractions, top-$k$, exact windowed aggregates, global joins) require explicit epoch closure via `Watermark` (AP availability in Zone B) or `seal(Quorum)` (CP consistency before entering Zone A ledger state).

2. **Zero-Copy Arrow and Parquet Pipelines (`GFABI1` + `BufLease<S, N>`)**:
   - Columnar Arrow IPC batches and Parquet row groups cross the Zone C -> Zone B boundary through `port` adapters backed by linear `BufLease<S, N>` handles (double-invariant `S: =`, `N: =`, multiplicity $q = 1$, late-erased `ZstLinear` state witnesses).
   - Because `BufLease<S, N>` is `!Persisted` and strictly linear, a pipeline cannot leak, double-free, or accidentally serialize raw DMA/mmap Arrow buffers across a `PersistedCps` yield (`E-CAP-NOT-PERSISTED`, `E-MEM-LINEAR-EARLY-EXIT`). Validated batch metadata and Z-Set digests remain `PureFrozen` and `Codec`-safe for checkpointing and deterministic replay.

## 3. Exact Mapping to Gift Core Primitives (Zones A, B, and C)

Every D06 workload MUST obey the call-direction law (`Zone C/B -> Zone A`; `Zone B -> Zone C` exclusively via `port`; `Zone A` MUST NOT call or capture Zone B/C, `PtrInt`, `port Atomic`, or `TestOnly`).

| Architectural Layer | Allowed Primitives & Contracts | D06 Responsibilities | Evidence & Memory Regime |
| :--- | :--- | :--- | :--- |
| **Zone A** (Core Decision & Pure Math) | `type`, `unit`, `fn`, `always`, `keep`, `never`, `check`, `within`, `TotalF64`, `Decimal<S>`, `SiDim`, `Array<T, N>`, `TensorView<T, R>`, `Outcome4` | Pure physics step kernels; interval/affine error enclosure checks; tensor shape/broadcast validators; 4-layer AI proposal & `AiBudget` policy gates; DBSP Z-Set delta algebra and conservation laws | `Proven` default (`--strict` fail-closed); total well-founded termination; `never: CowClone` default; zero `PtrInt`; `#![no_std]` ejectable via `rust0` |
| **Zone B** (Orchestration & Dataflow) | `port` dispatch, `PersistedCps`, `for` bounded loops, `std.sync` disjoint Fork-Join, `std.outbox`, `std.reconcile`, `BufLease<S, N>`, `SimLlm` (`TestOnly`) | Multi-step PDE/ODE time integrators with checkpointing; agentic tool loops with HITL suspension; DBSP streaming DAG scheduling & watermark/quorum sealing; Arrow batch lifecycle & `GFTREC01` replay | `Proven` or gated `Dst`; MVS-2A + Perceus reuse (`CowFallback` observable); `Persisted(T) => Codec(T) && Send(T)` at CPS yields |
| **Zone C** (External Wheels & Accelerators) | `port` implementations, `PtrInt`, `Untrusted<T>` output wrappers, `Secret<T>.expose_scoped`, `InProcessUnwindFirewall` / `OutOfProcessSandbox` | OpenBLAS / BLIS / LAPACK; CUDA / Vulkan / WebGPU shader dispatch; ONNX Runtime / `llama.cpp` GGUF / vLLM HTTP/gRPC clients; DuckDB / Apache Arrow / Parquet / DataFusion / Qdrant / pgvector | Always `Trust`; panic-firewalled; every returned payload tainted as `Untrusted<T>` until validated by Zone A |

## 4. Stress-Test Analysis and Zero-Keyword Gap Closure

Each critical D06 failure mode is closed using only the frozen 21-keyword grammar and existing Wall 1 / Wall 2 infrastructure.

### 4.1 Floating-Point Non-Associativity vs. Bit-Exact Reproducibility

- **Hazard**: IEEE 754 floating-point addition and multiplication are non-associative: $(a + b) + c \ne a + (b + c)$. Compiler FMA contraction, vector lane reordering, or dynamic work-stealing parallel reductions produce bit-divergent trajectories across CPUs, thread counts, and optimization levels, breaking deterministic simulation and `GFTREC01` replay.
- **Zero-Keyword Closure**:
  1. **Strict Zone A Reassociation Ban**: `gift-ir` and `gift-codegen` (`simd_native`, `spirv_emit`, native backends) MUST NOT emit `-ffast-math` reassociations or unrequested FMA contractions. SLP vectorization (`polyhedral_vec.rs`) packs strictly independent lanes proven by exact `i128` GCD + Banerjee tests without reordering horizontal reductions.
  2. **Canonical Reduction Topologies**: Zone A reductions use fixed sequential order, deterministic binary pairwise trees over fixed-size `Array<TotalF64, N>`, compensated Kahan/Neumaier summation, or exact `Decimal<S>` / `I128` fixed-point accumulators.
  3. **Explicit Zone C Fast-Math Boundary**: When an application delegates a billion-parameter GEMM to Zone C BLAS or GPU Tensor Cores where hardware accumulation order varies, the call crosses a `port` boundary whose return value is typed `Untrusted<T>` (evidence level `Trust`). Zone A MAY re-establish `Proven` bounds only by verifying a cheap mathematical residual or interval enclosure (e.g., $\|Ax - b\|_\infty \le \epsilon$ checked in deterministic Zone A arithmetic), preventing proof laundering (`E-VER-LAUNDER`).

### 4.2 Tensor Shape Polymorphism vs. Monomorphization Budget

- **Hazard**: Naive const-generic tensor types (`Tensor<F64, B, C, H, W>`) trigger combinatorial monomorphization explosion, blowing up compile times, binary size, and instruction-cache footprint. Conversely, full dependent types destroy Rank-1 `JPI_5` principal inference and impose proof tax on users.
- **Zero-Keyword Closure**:
  1. **Two-Tier Representation**: Hot fixed-tile kernels (e.g., $4 \times 4$ transform matrices, $8 \times 8$ SIMD tiles) use const-generic `Array<T, N>` checked on `G_const`. General tensors use rank-indexed `TensorView<T, R>` (monomorphized only over small static rank `R` in `{1..8}` and element type `T`), carrying runtime `dims: Array<U64, R>` and `strides: Array<U64, R>`.
  2. **Symbolic Shape Contracts via `always`/`keep`**: Shape equality and NumPy-style broadcasting rules are written as ordinary `always`/`keep` preconditions over `dims[k]` and discharged by `JPI_5`'s Octagon/IDL solver without generating distinct machine code per batch size.
  3. **Deterministic Unification Ceiling**: Pathological generic nesting is bounded by the compiler's deterministic `type_ops` budget (`E-TYP-BUDGET-EXCEEDED`), guaranteeing predictable compile latency and zero Wall 2 changes.

### 4.3 GPU Uniform-Barrier Safety

- **Hazard**: Executing a workgroup barrier (`OpControlBarrier`) inside thread-divergent control flow causes permanent GPU warp deadlock or silent memory corruption. Many shader toolchains leave this as undefined behavior or rely on ad-hoc driver heuristics.
- **Zero-Keyword Closure**:
  1. **Structured Control-Flow Lowering**: Gift's surface syntax has no `goto` or unstructured jumps—only structured `when`/`else`, `match`, and `for` (`break`/`continue`). `spirv_emit` lowers these directly to SPIR-V structured control flow annotated with `OpSelectionMerge` and `OpLoopMerge`.
  2. **Independent Wall 2 Audit (`gift-mk-gpu-spirv`)**: Wall 2 micro-kernel `MkId(8)` tracks active merge blocks on a fixed-capacity stack (`ms[32]`) and rejects any `OpControlBarrier` (opcode 224) encountered while `mlen > 0` (`SpirvError::NonUniformBarrier`), any conditional/switch branch lacking a preceding merge (`UnstructuredDivergentBranch`), any recursive call cycle (`RecursiveCallDetected`), and any workgroup memory allocation exceeding `SpirvLimits::max_workgroup_bytes` (`WorkgroupMemoryExceeded`). Zero new keywords and zero additional Wall 2 SLOC are required.

### 4.4 LLM Non-Determinism and Prompt-Injection Containment

- **Hazard**: Even at `temperature = 0`, remote LLM APIs exhibit batching non-determinism, silent model updates, and susceptibility to indirect prompt injection from retrieved documents or external MCP tool descriptions.
- **Zero-Keyword Closure**:
  1. **Type-Level Taint Isolation**: All inference and retrieval results return `Untrusted<T>` from Zone C `port` declarations. Because Zone A policy gates accept `Untrusted<AgentProposal>` and only emit `PolicyVerified` authorizations after checking schema, `AiBudget` conservation, principal RBAC, and HITL thresholds, a hijacked LLM cannot bypass spending caps or cross-tenant boundaries.
  2. **Deterministic Replay Without New Syntax**: Testing uses Gift's zero-`@` test effects (`by Sim`, `by Fuzz`) to swap Zone C HTTP adapters for `SimLlm` backed by `GFTREC01` cassettes (`BLAKE3`-indexed canonical CBOR requests) and `FuzzLlm` injection corpora, achieving 100% reproducible CI and counterexample shrinking.

## 5. Canonical Idiomatic Gift v1.0 Code Blueprint

The following blueprint adheres strictly to Gift Core v1.0 lexical and LL(1) grammar rules (frozen 21 keywords, zero `@`, zero `;`, zero `/* */`, zero `unsafe`, explicit fixed-width integers, wire-tagged `type` declarations, `->` match arms, and `port` capability boundaries).

```gift
//! Domain D06 integrated blueprint: SI physics enclosure, shape-safe tensor
//! contraction guard, AI agent policy airlock, and DBSP Z-Set delta step.

bind std.unit.{SiDim, Quantity, dim_mul, dim_div, dim_meter, dim_second}
bind std.ai.{AiBudget, AgentProposal, AiDecision, evaluate_proposal, consume_budget}
bind std.outcome4.{Outcome4}

// ---------------------------------------------------------------------------
// 1. Zone A: SI-Dimensional Interval Physics Kernel (Total, Zero-Alloc)
// ---------------------------------------------------------------------------

/// Fixed-point scaled interval [lo, hi] in micro-units (scale 10^-6).
type ScaledInterval {
  #1 lo: I64
  #2 hi: I64
  #3 dim: SiDim
} by Eq, Debug, Codec

/// Advances position interval x' = x + v * dt while preserving SI dimensions
/// and proving interval well-formedness (lo <= hi) in linear arithmetic.
fn step_kinematics(
  pos: ScaledInterval,
  vel: ScaledInterval,
  dt_micros: I64
) -> ScaledInterval {
  always pos_ordered: pos.lo <= pos.hi
  always vel_ordered: vel.lo <= vel.hi
  always non_neg_dt: dt_micros >= 0
  always pos_is_length: pos.dim.m == 1 && pos.dim.s == 0
  always vel_is_speed: vel.dim.m == 1 && vel.dim.s == -1
  never inverted_step: dt_micros < 0

  bind dx_lo = (vel.lo * dt_micros) / 1000000
  bind dx_hi = (vel.hi * dt_micros) / 1000000
  bind next = ScaledInterval {
    lo: pos.lo + dx_lo,
    hi: pos.hi + dx_hi,
    dim: pos.dim
  }
  keep next_ordered: next.lo <= next.hi
  keep dim_preserved: next.dim.m == 1 && next.dim.s == 0
  next
}

// ---------------------------------------------------------------------------
// 2. Zone A: Rank-2 Tensor Shape and Broadcast Guard (Zero Monomorph Bloat)
// ---------------------------------------------------------------------------

type MatrixShape {
  #1 rows: U64
  #2 cols: U64
} by Eq, Debug, Codec

/// Validates matrix multiplication compatibility (M x K) * (K x N) -> (M x N)
/// and returns the certified output shape with static overflow protection.
fn certify_matmul_shape(lhs: MatrixShape, rhs: MatrixShape) -> MatrixShape? {
  always non_zero_lhs: lhs.rows > 0 && lhs.cols > 0
  always non_zero_rhs: rhs.rows > 0 && rhs.cols > 0
  when lhs.cols != rhs.rows {
    Option.None
  } else {
    bind _elems = lhs.rows.checked_mul(rhs.cols)?
    bind out = MatrixShape { rows: lhs.rows, cols: rhs.cols }
    keep rows_match: out.rows == lhs.rows
    keep cols_match: out.cols == rhs.cols
    Option.Some(out)
  }
}

// ---------------------------------------------------------------------------
// 3. Zone A/B/C: Untrusted AI Agent Airlock and Deterministic Replay Seam
// ---------------------------------------------------------------------------

type ToolAction = {
  | #1 RunSimulation(I64)
  | #2 DispatchBatch(U64)
  | #3 RejectProposal(I64)
} by Eq, Debug, Codec

type UntrustedProposal {
  #1 raw: AgentProposal
  #2 requested_steps: I64
  #3 estimated_cost_micros: I64
} by Eq, Debug, Codec

/// Zone C inference seam (bound to vLLM/ONNX in production, SimLlm in DST).
port InferencePort {
  fn propose_action(session_id: I64, prompt_digest: I64) -> UntrustedProposal
}

/// Zone C compute/storage seam (bound to Vulkan/Arrow/DuckDB in production).
port ComputePort {
  fn launch_kernel(steps: I64) -> Outcome4
}

/// Zone A pure policy gate: validates untrusted proposal against confidence
/// floor, token/cost budget conservation, and step bounds before Zone B dispatch.
fn gate_agent_action(
  u: UntrustedProposal,
  budget: AiBudget,
  min_conf_bps: I64,
  max_steps: I64
) -> (ToolAction, AiBudget) {
  always valid_conf: min_conf_bps >= 0 && min_conf_bps <= 10000
  always valid_steps: max_steps > 0
  always valid_budget: budget.used_tokens >= 0 && budget.used_tokens <= budget.max_tokens

  bind decision: AiDecision = evaluate_proposal(
    u.raw,
    budget,
    min_conf_bps,
    u.estimated_cost_micros
  )
  when !decision.allowed {
    (ToolAction.RejectProposal(decision.reason_code), budget)
  } else when u.requested_steps <= 0 || u.requested_steps > max_steps {
    (ToolAction.RejectProposal(3), budget)
  } else {
    bind next_budget = consume_budget(budget, u.raw.token_cost, u.estimated_cost_micros)
    keep budget_safe: next_budget.used_tokens <= next_budget.max_tokens
    (ToolAction.RunSimulation(u.requested_steps), next_budget)
  }
}

/// Zone B orchestrator: pulls from InferencePort, filters through Zone A gate,
/// and dispatches bounded compute with explicit gas/time budget.
fn run_guarded_agent_step(
  session_id: I64,
  prompt_digest: I64,
  budget: AiBudget,
  ai: InferencePort,
  gpu: ComputePort
) -> Outcome4 by InferencePort, ComputePort {
  within GasBudget(10000) {
    bind proposal = ai.propose_action(session_id, prompt_digest)
    bind (action, _next_budget) = gate_agent_action(proposal, budget, 8500, 1024)
    match action {
      ToolAction.RunSimulation(steps) -> gpu.launch_kernel(steps)
      ToolAction.DispatchBatch(_) -> Outcome4.OK
      ToolAction.RejectProposal(_) -> Outcome4.FAIL
    }
  }
}

// ---------------------------------------------------------------------------
// 4. Zone A: DBSP Z-Set Incremental Delta Conservation Kernel
// ---------------------------------------------------------------------------

type ZSetDelta {
  #1 key_hash: U64
  #2 weight: I64
  #3 metric_value: I64
} by Eq, Debug, Codec

/// Applies a signed Z-Set delta (+weight insertion, -weight retraction) to an
/// aggregate accumulator with exact checked arithmetic and conservation witness.
fn apply_zset_delta(current_sum: I64, d: ZSetDelta) -> I64? {
  bind contrib = d.weight.checked_mul(d.metric_value)?
  bind updated = current_sum.checked_add(contrib)?
  keep linear_delta: updated - current_sum == contrib
  Option.Some(updated)
}
```

## 6. Verification and Reproducibility Matrix

This table records the `v0.2.0` baseline, including the formal proof tiers used at that revision (L1/T1 abstract Lean 4 models, L2/T0 wire/artifact checkers and constant parity, L3/T3 planned mechanical Rust-to-Lean extraction). For current evidence and delivery status, see the [trust boundary](../../TRUST_BOUNDARY.md) and [open engineering gaps](../../OPEN_GAPS.md).

| Sub-Domain Capability | Verification Mechanism | Evidence Level | Recorded `v0.2.0` Repository Status | Reproducibility Guarantee |
| :--- | :--- | :---: | :--- | :--- |
| **SI Dimensional Algebra (`std.unit`)** | `always`/`keep` linear exponent checks (`SiDim`, `Quantity`) | `Proven` (Zone A) | Implemented in `std/core/unit.gift`; full VC lowering tracked under `GAP-V3-01` | Bit-exact across all targets (integer $\mathbb{Z}^7$ exponents) |
| **Deterministic Float (`TotalF64` / `CORE-MATH`)** | IEEE 754-2019 RNE + Canonical qNaN + `gift-libm` ($\le 0.5\text{ ULP}$) | `Proven` (spec) / `Dst` (cross-target) | Specified in `spec/02`; scalar/non-`I64` backend parity tracked in `OPEN_GAPS.md` | Bit-exact across x86-64, AArch64, RV64, Wasm32 in Zone A |
| **Tensor Shape & Stride Safety** | `G_const` DAG + `JPI_5` Octagon ($\mathcal{I}_{\text{Oct}}$) + `always`/`keep` | `Proven` (Zone A) | `G_const` & type-checker foundations in `gift-typeck`; full VC discharge in `GAP-V3-01` | Deterministic compile-time bounds under `type_ops` budget |
| **AI Policy & Budget Gates (`std.ai`)** | Zone A conservation (`AiBudget`), sticky `Untrusted<T>`, `GFTREC01` replay | `Proven` (gate) / `Dst` (`SimLlm`) / `Trust` (LLM) | `std/dist/ai.gift` implemented; `GFTREC01` replay in `gift-ops`; live OTLP/store in `GAP-V3-04` | 100% reproducible under `SimLlm` cassette & `FuzzLlm` seed |
| **SPIR-V Compute & Uniform Barriers** | `spirv_emit` + Wall 2 `gift-mk-gpu-spirv` (`MkId(8)`, `<= 450` SLOC, 0 deps) | `Proven` (L2/T0 structural & barrier audit) | Both `spirv_emit.rs` and `tcb/gift-mk-gpu-spirv` live & tested; end-to-end `giftc` Gate 2-4 wiring in `GAP-V3-01` | Bit-exact `.spv` emission; hardware execution varies by GPU driver |
| **CPU SIMD SLP Vectorization** | Exact `i128` GCD + Banerjee tests (`polyhedral_vec.rs`) -> `simd_native.rs` | `Proven` (dependence) / `Dst` (diff oracle) | Live in `gift-ir` & `gift-codegen` (AVX2/SSE2 + NEON); L3/T3 emitter extraction in `GAP-V3-03` | Bit-exact lane semantics for integer/bitwise SLP packs |
| **DBSP Z-Sets & Arrow/Parquet Pipelines** | Zone A delta conservation + linear `BufLease<S, N>` + `std.reconcile` | `Proven` (delta) / `Trust` (Zone C engine) | `BufLease` (`std.async_io`) & `std.reconcile` in `std/`; Zone C Arrow/DuckDB wheels behind `port` | Bit-exact Z-Set replay under canonical `GFCBOR1` event logs |

## 7. Honest Residual Risk Boundary

Formal methods and deterministic compilers cannot repeal mathematical undecidability or physical hardware realities. Every deployment of Domain D06 systems MUST account for the following explicit residual risks:

1. **Undecidability of Non-Linear Arithmetic (`QF_NIA` / `QF_NRA`) and Transcendental Tightness**:
   - Arbitrary non-linear integer arithmetic (`QF_NIA`, Hilbert's 10th problem) and mixed transcendental real invariants are undecidable in general. Under deterministic `rlimit` budgets, Wall 1 solvers return `Unknown` and fail closed rather than assuming truth. Complex non-linear physics invariants (e.g., turbulent Navier-Stokes convergence or high-degree Lyapunov stability) require user-supplied linear/interval enclosures, ghost lemmas, or Zone B/C numerical validation (`Dst` / `Trust`).
   - Naive interval arithmetic suffers from the dependency problem (over-approximating width across long time horizons); affine arithmetic mitigates first-order correlation but still degrades on strongly non-linear dynamics without periodic subdivision.

2. **GPU Vendor Driver and Silicon Determinism**:
   - `gift-mk-gpu-spirv` guarantees SPIR-V structural validity, acyclic call graphs, bounded workgroup memory, and uniform barrier placement, and `spirv_emit` produces bit-exact `.spv` binaries. However, downstream Vulkan, CUDA, ROCm, and Metal vendor drivers perform proprietary JIT compilation, register scheduling, warp execution interleaving, and FP16/BF16 Tensor Core accumulation that Gift cannot control or verify.
   - Bit-exact reproducibility across distinct GPU vendors or driver versions is **not claimed**. Applications requiring cross-machine bit-exactness MUST execute in Zone A CPU/Wasm lanes or validate GPU results against deterministic Zone A residual checks.

3. **External AI Model and Data-Lake Oracle Drift**:
   - Hosted LLM endpoints can silently change model weights, quantization, or tokenizer behavior behind an unchanged model identifier; upstream Parquet/Arrow data lakes can suffer silent schema or semantic drift.
   - Gift's `Untrusted<T>` airlock and Zone A gates guarantee *safety invariants* (schema compliance, budget ceilings, tenant isolation, HITL gating), not *semantic optimality*. A prompt-injected or drifted model that emits a syntactically valid, in-budget, authorized tool call with subtly poor business judgment remains a residual risk mitigated only by HITL review, `std.reconcile` post-hoc auditing, and `SimLlm` regression suites.

4. **Spec-to-Intent Gap and Hardware/Compiler Root of Trust**:
   - Formal verification proves that code satisfies its written `always`/`keep`/`never` contracts, never that those contracts match physical reality or human intent (e.g., an omitted drag force term in a physics model verifies cleanly).
   - Software proofs do not prevent DRAM bit flips, cosmic-ray upsets in long-running HPC clusters, or compromised host OS kernels/compilers. High-assurance scientific and AI deployments remain reliant on ECC memory, hardware attestation, reproducible builds (`--locked`, `SOURCE_DATE_EPOCH=0`), and future Level 3 / T3 certified compiler extraction (`GAP-V3-01`, `GAP-V3-03`).

## Cross-References and Governance Anchors

- **Domain Atlas**: [`docs/domains/README.md`](README.md) — Ten-industry MECE partition, primitive reuse matrix, and shared library roadmap
- **Ten-Industry Zero-Keyword Closure**: [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) — Dual Taint Lattice (`CryptoSecret` vs. `PrivacyPhi`) and zero-keyword library extensions
- **MECE Concept Boundary Constitution**: [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) — Dual-axis Containing and Intrinsic boundary rules
- **Architecture Diagram**: [`G29_world_ten_industry_domains.mmd`](../diagrams/mmd/G29_world_ten_industry_domains.mmd) — Visual mapping of `D01`–`D10` onto Three-Zone Selective Control and Wall 2 TCB
