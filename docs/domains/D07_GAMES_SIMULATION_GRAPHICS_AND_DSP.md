> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md)

# Domain D07: Game Engines, Real-Time Simulation, Spatial/CAD 3D & Audio/Video DSP

| Metadata | Normative Value |
| :--- | :--- |
| **Domain ID** | `D07` |
| **Specification Target** | `Gift Core v1.0` (21-Keyword Frozen Grammar, Zero New Global Keywords, Zero Wall 2 TCB Bloat) |
| **Status** | `Normative Domain Architecture Specification` |
| **Normative Language** | `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, and `MAY` are interpreted per [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |
| **Authoritative Core Anchors** | [`spec/01`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md), [`spec/02`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md), [`spec/03`](../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md), [`spec/05`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md), [`spec/06`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md), [`spec/07`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md), [`spec/08`](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) |

## 1. Domain Scope & MECE Sub-Domain Decomposition

Real-time interactive software—game engines, deterministic multiplayer simulations, spatial/CAD 3D kernels, and low-latency audio/video DSP—imposes four simultaneous engineering constraints that conventional languages fail to unify: bit-exact cross-architecture determinism, hard sub-millisecond to 16.6 ms deadline budgets with zero garbage-collection pauses, cache-coherent data-oriented mutation across thousands of entities without borrow-checker friction, and safe interoperation with native GPU and audio hardware drivers.

This specification partitions Domain `D07` into four Mutually Exclusive, Collectively Exhaustive (MECE) sub-domains and maps every requirement onto existing `Gift Core v1.0` primitives, existing Wall 2 micro-kernels, and frozen wire protocols (`GFABI1`, `GFCBOR1`, `GSP2`, `GFTREC01`, `GFPORT1`, `BudgetEntryV1`) with **zero new global keywords** and **zero Wall 2 SLOC expansion**.

### 1.1 Sub-Domain 7.1: Deterministic Lockstep Multiplayer & Rollback Netcode

Scope: Fixed-timestep simulation ticks, deterministic rigid-body and kinematic physics, peer-to-peer lockstep and GGPO-style rollback netcode, desync detection, deterministic replay, and automated regression minimization.

Core mechanisms:
1. **Bit-Exact Arithmetic Substrates**: Authoritative simulation state `MUST` use either fixed-point arithmetic (`Decimal<S>` or scaled fixed-width `I64`/`I128` Q-format with SI `unit` dimensional checking) or Gift's deterministic floating-point profile (`F32`/`F64` under IEEE 754-2019 `roundTiesToEven`, Canonical Quiet NaN at observable bit boundaries, disabled implicit FMA and FTZ/DAZ, and `CORE-MATH`-backed `gift-libm` transcendentals per `spec/05` §3.2 `R-02`). Parallel floating-point reductions in Zone A `MUST` use fixed input-indexed binary trees (`spec/03` §4.1) so 1-core, 4-core, and $P$-core executions yield identical bit patterns.
2. **Deterministic Entropy**: All gameplay randomness (procgen, matchmaking tie-breaks, AI jitter, particle seeds) `MUST` draw exclusively from `port DetRng` locked to 12-round `ChaCha12` (`spec/05` §3.4 `R-04`), never from OS randomness or hardware `RDRAND`.
3. **Rollback Snapshots & Replay Logs**: Periodic and per-tick rollback checkpoints serialize via `GSP2` (64-byte little-endian header + `GFCBOR1` canonical payload + 32-byte `BLAKE3_keyed` MAC, `spec/07` §3.5) with `CausalFrame` hashes (`causal_hash_blake3`) serving as $O(1)$ desync checksums. Input streams and network arrival events record directly into `GFTREC01` (32-byte file header + 48-byte chained frame headers + `GFCBOR1` payload + 32-byte `tail_chain_blake3`), enabling single-command deterministic replay and `ddmin_dst` minimal desync reduction (`spec/08` §2.2).

### 1.2 Sub-Domain 7.2: Entity-Component-System (ECS) & Generational Arena Data-Oriented Design

Scope: High-throughput entity storage, Structure-of-Arrays (SoA) archetype tables, cache-line-aligned component iteration, generational handle lifecycles, and multi-core system parallelism without garbage collection or reference-counting stalls.

Core mechanisms:
1. **SoA Archetype Layout & Cache-Line Packing**: Component columns are stored in fixed-capacity or slab-backed SoA arrays packed against `CACHE_LINE_SIZE` (64 B on x86-64 and standard ARM64; 128 B on wide-line targets) via the mid-end cache-line packer (`crates/gift-ir/src/liveness_layout.rs`), with compile-time `W-MEM-FALSE-SHARING` diagnostics whenever parallel branches write to the same cache line (`spec/03` §4.1).
2. **Zero-GC Frame Budgets & Perceus In-Place Reuse**: Entity and component updates use MVS-2A logical value semantics lowered by Perceus into $O(1)$ in-place overwrite whenever `rc_word == 1 && scoped_freeze_cnt == 0` (`spec/03` §1.2–1.3). All hot simulation kernels enforce `never: CowClone` (equivalent to `within CowClone(0) { ... }`, verified fail-closed by `tcb/gift-mk-memir` with `cow_fallback_count == 0`), guaranteeing zero silent allocations or deep copies inside frame ticks.
3. **Generational Handles**: Entity references are plain value pairs `EntityId { #1 slot: U32, #2 gen: U32 }` (no `usize`, no raw pointers). Stale handle dereferences are rejected deterministically in $O(1)$ via generation comparison without dangling pointers or use-after-free.

### 1.3 Sub-Domain 7.3: Real-Time Audio & Video DSP

Scope: Hard-real-time audio render callbacks (synthesizers, mixers, biquad/FIR/IIR filters, spatializers, DAW plugin kernels) and deterministic video/frame-buffer DSP kernels operating under strict sub-3 ms audio deadlines and zero-dropout constraints.

Core mechanisms:
1. **Zone A Audio Callback Isolation**: The audio callback executes strictly in Zone A (`core_m0`), which statically forbids heap allocation (`Box`, `Vec`, `String`, `Rc`, `Arc`, maps), locks/atomics (`E-MEM-ATOMIC-ZONE`), ambient clocks/syscalls/IO (`E-ZONE-BOUNDARY`), panicking constructs, unguarded `/` or `%`, and silent `CowClone` fallbacks.
2. **Static Stack & Frame-Time Bounds**: Gate 2 (`tcb/gift-mk-memir`) independently recomputes worst-case call-graph stack usage and enforces `MAX_STACK_FRAME_BYTES = 16_384` (16 KiB) with zero recursion cycles. Tier 1 AARA ($d \le 2$ linear programming) paired with Wall 2 `0b111 RES_CONS` (`gift-tcb-core`) proves static operation-count bounds over fixed sample-block lengths (e.g., 32, 64, 128, or 256 frames), while Gate 0 (`tcb/gift-mk-src-za`) verifies strictly decreasing termination measures on every loop.
3. **Lock-Free Control-to-Audio Handoff**: UI/automation parameter updates from Zone B cross into the Zone A audio callback exclusively through a pre-allocated single-producer single-consumer (SPSC) ring buffer mediated by Zone B `port Atomic` (`Acquire`/`Release` only; `Relaxed` and `Consume` are permanently forbidden per `spec/03` §4.2 `E-MEM-ORDERING-ILLEGAL`) and driven by a Zone C audio host `port` (`cpal` / CoreAudio / ASIO / PipeWire).

### 1.4 Sub-Domain 7.4: Graphics, Shaders, WebGPU & Spatial/CAD 3D Pipelines

Scope: Compute and rendering shader generation, host-to-GPU buffer ABI parity, browser-deployed WebAssembly/WebGPU engines, and high-precision spatial/CAD geometry kernels (CSG, B-rep predicates, mesh tessellation, BVH traversal).

Core mechanisms:
1. **Verified SPIR-V 1.6 Compute Emission**: `crates/gift-codegen/src/spirv_emit.rs` compiles `UpqModule` kernels directly into deterministic little-endian SPIR-V 1.6 (`SPIRV_MAGIC = 0x07230203`, `SPIRV_VERSION_1_6 = 0x00010600`) with zero external dependencies. Wall 2 micro-kernel `tcb/gift-mk-gpu-spirv` (`MK_ID = 8`, `GIFT-MK-GPU-SPIRV-V1\0`) independently audits the emitted word stream for valid ID bounds, call-graph acyclicity (`RecursiveCallDetected`), workgroup shared-memory ceiling (`SpirvLimits::DEFAULT = 32 KiB`), structured control flow (`UnstructuredDivergentBranch`), and barrier uniformity (`NonUniformBarrier`).
2. **WebGPU/WGSL & Wasm-Det Browser Engines**: Under Tier 2 `profile-compute`, verified SPIR-V / compute IR projects to WGSL for WebGPU runtimes (via `naga` in Wall 1). Browser engine logic compiles via `crates/gift-codegen/src/wasm_emit.rs` to Wasm-Det and is audited by Wall 2 `tcb/gift-mk-mach-wasm` (`MK_ID = 6`), enforcing bounded linear memory (`DEFAULT_MAX_PAGES = 256` = 16 MiB), zero shared-memory/atomic `0xFE` opcodes (`AtomicOpcodeForbidden`), deterministic `trunc_sat`, and Canonical Quiet NaN.
3. **Spatial/CAD Exact Geometry & SI Units**: Topological orientation and intersection predicates in CAD kernels use exact integer/fixed-point arithmetic (`I64`/`I128`, `Decimal<S>`) and compile-time SI `unit` dimensional algebra (meters, radians, kilograms, seconds) to eliminate scale/unit mismatch defects, while downstream rendering tessellation uses deterministic `F32`/`F64` (`CORE-MATH`) with explicit `GFABI1` vertex/index buffer layouts.

## 2. Exact Mapping to Gift Core Primitives (Three-Zone Architecture)

Dependencies `MUST` remain strictly unidirectional (`Zone C -> Zone B -> Zone A`, `spec/02` §5.2 Gate 6). Every subsystem in `D07` maps cleanly to one of the three zones with zero keyword additions and zero Wall 2 TCB additions:

| Subsystem / Workload | Zone | Gift Core Primitives Used | Wall 2 Verification Gate | Forbidden Operations |
| :--- | :---: | :--- | :--- | :--- |
| **Physics, Fixed-Tick Sim, ECS Kernels, Audio DSP, CAD Predicates** | **Zone A** (`core_m0`) | Pure total `fn`, `I64`/`I128`/`Decimal<S>`/`F32`/`F64` (`CORE-MATH`), SI `unit`, `always`/`keep`/`never`, `never: CowClone` (`forbid_cow_clone`), generational `EntityId`, `FrozenTopologyArena<T>`, `FrozenView<T>` | Gate 0 (`gift-mk-src-za`), Gate 1 (`gift-tcb-core`), Gate 2 (`gift-mk-memir`: `<= 16 KiB` stack, `cow_fallback_count == 0`) | Heap allocation, `port`, `port Atomic`, `PtrInt`, unguarded `/` or `%`, unbounded loops, `CowClone`, ambient clocks/IO |
| **GPU Compute Kernels** | **Zone A** (`profile-compute`) | Pure total `fn` over fixed-width scalars/vectors/arrays, `GFABI1`-aligned buffer structs, explicit workgroup bounds | Gate 0 (`gift-mk-src-za`), `gift-mk-gpu-spirv` (`MK_ID = 8`: structured CFG, barrier uniformity, `<= 32 KiB` workgroup RAM, no recursion) | Recursion, non-uniform barriers, dynamic allocation, `Secret<T>` (`R-01`), unstructured divergent branches |
| **Wasm-Det Browser Sim & Replay Engine** | **Zone A / B** (`wasm`) | Deterministic `UpqModule` lowered via `wasm_emit.rs`, `GFTREC01` / `GSP2` snapshot codecs, `port DetRng` (`ChaCha12`) | `gift-mk-mach-wasm` (`MK_ID = 6`: `<= 256` pages / 16 MiB default, zero `0xFE` atomics, bounded memory limits) | Shared linear memory, Wasm threads/atomics, relaxed SIMD, `Secret<T>` (`R-01`) |
| **Asset Streaming, Rollback Ring, Netcode Orchestration, Audio Control Plane** | **Zone B** (`dist_m2`) | Linear `BufLease<S, N>` + `OrphanDmaTable` (`io_uring`/IOCP), `CausalFrame`, `Outcome4`, `within (BudgetEntryV1)`, `port Atomic` (`Acquire`/`Release`/`AcqRel`/`SeqCst`), `port DetRng`, `GSP2`/`GFTREC01` | Gate 1 (`gift-tcb-core`), Gate 2 (`gift-mk-memir` for linear `BufLease` & `Tier L-Adj` unwinding) | Ambient wall-clock deadlines (`E-TIME-WALL-IN-DEADLINE`), `Relaxed`/`Consume` atomics (`E-MEM-ORDERING-ILLEGAL`), `PtrInt`, auto-retry on `Cancel`/`Halt` |
| **Vulkan, Metal, WebGPU, SDL3, Winit, cpal, XR/CAD Native Drivers** | **Zone C** (`app_host`) | `port` interfaces, `GFABI1` + `S1 GFPORT1` (96 B), `Untrusted<T>` ingress wrappers, `PtrInt`, Panic Firewall (`Outcome4::HALT`), `MXCSR`/`FPCR` save-restore (`R-02`), Level 0 SFI (`RLBox`/`Wasm-Det`) or `trusted_native.lock` escape hatch | `gift-verdict-mux` (downgrades `trusted_native.lock` boundary to `Trust`; never launders to `Proven`) | Exporting `Secret<T>` (`E-ABI-SECRET-EXPORT`) or bare `ZstLinear` (`E-ABI-LINEAR-ZST-FORBIDDEN`) across `GFABI1`, uncaught unwinds |

### 2.1 Zone A (`core_m0`): Zero-Alloc Tick, DSP & Physics Kernels

Zone A kernels are compiled as standalone `#![no_std]`-compatible pure transitions operating over caller-owned state and fixed scratch buffers:
- **Zero Silent Cloning (`forbid_cow_clone`)**: `never: CowClone` (compiled as `within CowClone(0)`) is implicitly enforced throughout Zone A (`spec/03` §1.4). Any attempt to mutate a path whose effective uniqueness $\mathcal{U}_{\text{eff}}(p) = \mathbf{Shared}_\omega$ is rejected at compile time with `E-MEM-PROMOTE-FORBIDDEN`, and Gate 2 (`tcb/gift-mk-memir`) independently rejects any MemIR certificate with `cow_fallback_count > 0` (`ForbiddenCowFallback`).
- **16 KiB Static Stack Ceiling**: `gift-mk-memir` recomputes minimum frame size across every function in the call graph (`FRAME_PROLOGUE_BYTES = 16`, `BOX1_SLOT_BYTES = 8`, `BORROW_SLOT_BYTES = 8`, `SPILL_SLOT_BYTES = 8`, plus local slots), rejects cyclic call graphs (`RecursiveCallCycle`), rejects tampered compiler claims (`TamperedStackFrameBound`), and enforces `<= 16_384` bytes (`StackFrameExceedsBound`). Large ECS component tables and DSP delay lines therefore live in caller-owned pre-allocated arena buffers passed by value/view, never on the call stack.
- **Generational Handles**: All cross-entity references (parent/child transforms, joint targets, spatial BVH leaves, voice handles) use `EntityId { #1 slot: U32, #2 gen: U32 }`. Because handles are plain `Copy` values with no interior mutability or lifetime parameters, they satisfy `Copy ∧ Send ∧ Codec ∧ Persisted ∧ PureFrozen` (`spec/02` §5.1).

### 2.2 Zone B (`dist_m2`): Asset Streaming, Rollback Netcode & Lobby Orchestration

Zone B coordinates I/O, networking, asset streaming, and frame scheduling using explicit effect rows (`by NetPort, StoragePort, DetRng`) and deterministic `Outcome4` transitions:
- **Zero-`Pin` Asset Streaming**: Texture mipmaps, geometry chunks, and audio stems stream from NVMe/disk via strictly linear `BufLease<S, N>` (`S ∈ {Idle, Submitted, Completed}`, `spec/03` §3). If a player teleports or cancels a scene load while DMA reads are in flight, the runtime registers `op_token` in `OrphanDmaTable` in $O(1)$ and issues `IORING_OP_ASYNC_CANCEL` / `CancelIoEx`, preventing DMA use-after-free without blocking the frame loop.
- **Rollback & Lobby Orchestration**: Network packet ingress arrives as `Untrusted<Bytes>` from Zone C, is validated via `GFCBOR1` (`MAX_DEPTH = 64`, `MAX_ALLOC_BYTES = 16 MiB`, zero trailing bytes), and feeds the deterministic rollback ring buffer. Lobby/matchmaking workflows may suspend across network round trips using `Persisted` CPS frames (`GSP2` + `GFCPS1`), statically enforced by Gate 1 (`E-CAP-NOT-PERSISTED`).

### 2.3 Zone C (`app_host`): Graphics, Windowing & Audio Host Bindings

Zone C isolates all platform-specific, wheel-first native bindings behind typed `port` declarations:
- **Graphics & Windowing Wheels**: Vulkan (`ash`), Metal (`objc2-metal`), WebGPU (`wgpu`), and windowing/input (`SDL3`, `winit`) bind strictly in Zone C via `GFABI1` and `S1 GFPORT1` (96-byte fixed struct). Every callback and FFI return traverses the non-bypassable Panic Firewall (converting any host panic/unwind into `Outcome4::HALT`) and saves/restores `MXCSR`/`FPCR` (`spec/05` §3.2 `R-02`) so driver-side FTZ/DAZ or rounding-mode changes never corrupt Zone A physics determinism.
- **Audio Hardware Wheels**: `cpal` (wrapping CoreAudio, WASAPI, ALSA, PipeWire, AAudio) binds in Zone C, allocating the audio ring buffer during device initialization (Zone B/C) and invoking the compiled Zone A DSP kernel directly on the real-time audio thread with zero heap or lock interaction.
- **FFI Isolation Tiering**: Pure CPU codecs and third-party asset parsers (PNG, glTF, Ogg/Opus, Draco) `MUST` run under Level 0 SFI (`RLBox` / `Wasm-Det` sandbox, `spec/08` §5) with all outputs wrapped in `Untrusted<T>`. Hardware graphics and audio drivers that require direct kernel ioctl/MMIO access use the audited `trusted_native.lock` escape hatch (per-symbol hash pinning, monotonically downgrading the host boundary verdict to `Trust` in `gift-verdict-mux`).

## 3. Stress-Test Analysis & Zero-Keyword Gap Closure

Four recurring engineering failure modes break real-time engines in mainstream languages. Below is how `Gift Core v1.0` closes each gap without adding a single keyword or a single line of Wall 2 TCB code.

### 3.1 Gap 1: ECS Archetype Borrowing Without Borrow-Checker Fighting

**The Failure Mode**: In Rust, iterating over an ECS world where System A mutates `Velocity` while reading `Position` and `Mass`, or where two entities interact (e.g., collision response between entity `i` and entity `j`), triggers whole-struct borrow conflicts (`cannot borrow world as mutable because it is also borrowed as immutable`) or forces runtime `RefCell`/`RwLock` overhead and `unsafe` pointer casting.

**Gift Zero-Keyword Closure**:
1. **Place Trie Disjoint Field Splits (`spec/03` §1.3 & §2.2)**: Gift's Place Trie tracks initialization and borrow state per field projection (`world.positions`, `world.velocities`, `world.masses`). Taking a `FrozenView<T>` on `world.positions` while mutating `world.velocities` in-place is statically proven disjoint by the Place Trie, bypassing whole-object `scoped_freeze_cnt` blocking with zero lifetime annotations.
2. **MVS-2A + Perceus In-Place Reuse (`spec/03` §1.1–1.2)**: Systems take the archetype column (or world) by value and return the updated value. Because `world.velocities` has `rc_word == 1 && scoped_freeze_cnt == 0`, Perceus compiles the functional update into a direct in-place mutation of the backing SoA buffer with zero allocation. `never: CowClone` turns any accidental aliasing into a compile-time error (`E-MEM-PROMOTE-FORBIDDEN`) rather than a silent frame spike.
3. **Generational Indices + `FrozenTopologyArena<T>` (`spec/03` §4.1)**: For pairwise entity collisions (`i != j`) or multi-core system chunking, entering a parallel or pairwise region wraps the component slab in a lexical `FrozenTopologyArena<T>` (freezing allocation/growth for the scope). Contiguous parallel chunks use `split_slots_mut` (disjointness proven statically by the Octagon domain, `E-MEM-DISJOINT-FAIL` on overlap); discrete entity pairs use `with_disjoint_mut(id_a, id_b)` which checks `id_a.slot != id_b.slot` once in $O(1)$ and grants simultaneous exclusive mutable access to both slots.

### 3.2 Gap 2: Hard 16.6 ms Frame & 2.6 ms Audio Deadline Enforcement

**The Failure Mode**: Soft best-effort profiling catches frame drops only after shipping. Unbounded loops, unexpected allocations, deep call stacks, or priority-inverting locks inside a 60 Hz frame (16.67 ms) or 128-sample @ 48 kHz audio callback (2.67 ms) cause visible stutter or audible xruns.

**Gift Zero-Keyword Closure**:
1. **Static Zone A Proof Layer (Compile-Time + Wall 2)**:
   - Every loop in Zone A `MUST` carry a statically verified strictly decreasing termination measure (`gift-mk-src-za`, `NonDecreasingMeasure`), preventing infinite physics solver iterations or runaway DSP loops.
   - Tier 1 AARA ($d \le 2$ LP) + Wall 2 `0b111 RES_CONS` certifies an upper bound on abstract operation cost as a linear/quadratic function of `entity_count` or `sample_frames` (e.g., `frames <= 256`).
   - Gate 2 (`gift-mk-memir`) guarantees `stack_frame_bytes <= 16_384` and `cow_fallback_count == 0`.
2. **Deterministic `within` Budget Layer (Zone B Runtime, `S2 BudgetEntryV1`)**:
   - Frame orchestration wraps non-critical subsystems (AI pathfinding, particle spawning, background asset decompression) in `within (frame_budget) { ... }` using the frozen 24-byte `BudgetEntryV1` seam (`resource_kind`: `1 = CPU_FUEL`, `2 = HEAP_BYTES`, `3 = IO_OPS`, `5 = LOGICAL_TIME_NS`; `spec/07` §5 `S2`).
   - Upon return, Core enforces monotonic consumption (`consumed_before <= consumed_after <= limit`) and rejects any tampering with `limit` or `flags`. When a soft subsystem exhausts its fuel slice, it yields deterministically (`Outcome4::CANCEL`) rather than blowing the 16.6 ms render deadline, deferring remaining work to the next tick.
3. **Hard Audio-Thread Isolation**: Zone A audio callbacks do not even enter `BudgetEntryV1` dynamic checks; their boundedness is statically discharged at compile time, and the host Zone C driver runs the callback on an OS real-time thread with zero locks and zero syscalls.

### 3.3 Gap 3: Rollback State Serialization Determinism

**The Failure Mode**: Rollback netcode fails catastrophically if two peers (e.g., Windows x86-64 vs. macOS ARM64 vs. Browser Wasm-Det) diverge by a single bit after 10,000 ticks—caused by uninitialized struct padding, non-canonical NaN payloads, divergent `libm` transcendentals, platform-dependent `usize` widths, hash-map iteration order, or host FPU control-word drift.

**Gift Zero-Keyword Closure**:
1. **Zero Platform-Width Leakage**: `usize`/`isize` are lexically forbidden (`E-SYN-NO-UNSAFE`); `PtrInt` is permanently `!Codec`, `!DetHash`, `!Persisted`, `!ZoneA` (`spec/02` §4.1).
2. **Zero Padding Entropy**: `ZERO-PAD-INVARIANT` (`spec/05` §3.4 `R-04`, `spec/07` §3.3) mandates explicit `0x00` clearing of all alignment padding and inactive union bytes across every backend.
3. **Canonical Encoding & Ordered Containers**: Rollback snapshots serialize via `GFCBOR1` (RFC 8949 CDE: shortest integers, canonical map key ordering, permanent `#N` field tags, 1-byte `0xF6` ZST sentinel) inside `GSP2` frames. Compiler and runtime containers use deterministic `BTreeMap`/`BTreeSet` (zero randomized hash iteration).
4. **Bit-Exact Math & Entropy**: All 6 backends link `CORE-MATH` `gift-libm` (`<= 0.5 ULP`), enforce IEEE 754-2019 RNE with Canonical Quiet NaN at observable boundaries, save/restore `MXCSR`/`FPCR` across Zone C FFI, use fixed binary-tree parallel float reduction, and lock `port DetRng` to `ChaCha12`.
5. **Continuous Differential Verification**: `giftc build --verify-diff` (`crates/gift-runtime/src/diff_oracle.rs`) and `GFTREC01` replay verify bit-identical `causal_hash_blake3` digests across `UpqVm`, native ELF64/Mach-O/PE32+, and `Wasm-Det` targets.

### 3.4 Gap 4: Shader / Host ABI Struct Layout Parity (`GFABI1` <-> SPIR-V / WGSL)

**The Failure Mode**: Silent visual corruption or GPU device-lost faults occur when CPU host structs and GPU uniform/storage buffer structs disagree on field offsets, vector alignment (e.g., `vec3` 16-byte alignment vs. 12-byte host size), or compiler-reordered fields.

**Gift Zero-Keyword Closure**:
1. **No Field Reordering, No Niche Compression**: `GFABI1` (`spec/07` §3.3) freezes declaration-order field layout with standard natural alignment, prohibits compiler field reordering and niche optimizations, and guarantees `ZERO-PAD-INVARIANT`.
2. **Compile-Time `TypeDesc` & `GFI2-GUA` Layout Fingerprinting**: `type_desc.<T>()` (`spec/02` §3.4) folds exact field offsets, widths, and `#N` tags at compile time along `G_const`, while `GFI2-GUA` commits the layout digest into `abi_layout_root_sha256` (`spec/07` §3.2). Any layout drift between host code and shader compilation immediately invalidates the build cache and fails `gift compat-check`.
3. **Explicit GPU-Safe Subset**: Buffer structs shared across host `GFABI1` and SPIR-V `std430`/`std140` or WGSL storage/uniform buffers obey four static rules checked by the `profile-compute` emitter without new keywords:
   - Only fixed-width GPU-native primitives (`I32`, `U32`, `F32`, fixed `Array<T, N>`, and nested GPU-safe records; `I64`/`U64` only when `CAPABILITY_INT64` is enabled on Vulkan/SPIR-V and forbidden on pure WebGPU WGSL).
   - Explicit 16-byte alignment padding fields (`#k pad0: U32`) for `std140` uniform blocks and `vec3`-equivalent tuples so host `GFABI1` size and stride equal SPIR-V `ArrayStride` and `MemberOffset` byte-for-byte.
   - Zero `ZstLinear` fields (`E-ABI-LINEAR-ZST-FORBIDDEN`) and zero `Secret<T>` fields (`E-ABI-SECRET-EXPORT`, `R-01`).
   - Exact size/alignment assertions expressed directly via `always` invariants on `TypeDesc` constants (zero macros, zero `#[repr(C)]` annotations).

## 4. Canonical Idiomatic Gift v1.0 Code Blueprint

The following blueprint adheres strictly to the frozen 21-keyword LL(1) grammar (`crates/gift-syntax/src/token.rs`), newline ASI rules (`crates/gift-syntax/src/asi.rs`), `#N` permanent wire tags, `always`/`never`/`keep` inline contracts, flat `check ... else` guards, `Array<T, N>` fixed-capacity slabs, SI `unit` declarations, and three-zone separation. Zero `@` attributes, zero semicolons, zero `::` tokens, zero `mut`/`unsafe`/`usize` keywords appear anywhere.

```gift
// ============================================================================
// Domain D07 Canonical Blueprint: ECS Physics, Rollback Tick, Audio DSP & GPU
// ============================================================================

unit Meter
unit Second
unit Hertz

// Shared GFABI1 / GFCBOR1 Value Types (Zone A Pure: Copy, Send, Codec, PureFrozen)

type EntityId {
  #1 slot: U32
  #2 gen: U32
}

// Fixed-point Q16.16 (1.0 == 65536) for bit-exact cross-architecture lockstep physics
type Vec2Q16 {
  #1 x: I64
  #2 y: I64
}

type InputCmd {
  #1 frame: U64
  #2 player_slot: U32
  #3 move_x_q16: I64
  #4 move_y_q16: I64
  #5 buttons: U32
}

// GFABI1 <-> SPIR-V std430 / WGSL 32-byte aligned GPU particle buffer record
type GpuParticle32 {
  #1 pos_x: F32
  #2 pos_y: F32
  #3 vel_x: F32
  #4 vel_y: F32
  #5 color_rgba: U32
  #6 life_ticks: U32
  #7 flags: U32
  #8 pad0: U32
}

type SimErr = | InvalidSlot | StaleGeneration | StepOutOfBounds | BudgetExhausted

// SoA ECS Archetype Table (fixed 64-entity slab, zero heap allocation in Zone A)
type PhysicsWorld {
  #1 tick: U64
  #2 active_count: U32
  #3 generations: Array<U32, 64>
  #4 positions: Array<Vec2Q16, 64>
  #5 velocities: Array<Vec2Q16, 64>
}

// Zone A (core_m0): Deterministic ECS Physics Tick (Zero Alloc, Zero CowClone)

fn integrate_step_zone_a(world: PhysicsWorld, dt_q16: I64) -> PhysicsWorld {
  always valid_count: world.active_count <= 64
  always bounded_dt: dt_q16 >= 0 && dt_q16 <= 65536
  never cow_clone: CowClone

  bind next_pos = world.positions
  bind count = world.active_count

  // Place Trie proves world.velocities (read) and next_pos (write) are disjoint.
  // Perceus reuses next_pos in-place (rc_word == 1 && scoped_freeze_cnt == 0).
  for idx in 0..count {
    bind p = next_pos[idx]
    bind v = world.velocities[idx]
    bind dx = (v.x * dt_q16) >> 16
    bind dy = (v.y * dt_q16) >> 16
    next_pos[idx] = Vec2Q16 { x: p.x + dx, y: p.y + dy }
  }

  bind updated = PhysicsWorld {
    tick: world.tick + 1,
    active_count: world.active_count,
    generations: world.generations,
    positions: next_pos,
    velocities: world.velocities
  }
  keep tick_monotone: updated.tick == world.tick + 1
  keep count_preserved: updated.active_count == world.active_count
  updated
}

fn apply_player_impulse(world: PhysicsWorld, target: EntityId, cmd: InputCmd) -> PhysicsWorld? {
  always valid_count: world.active_count <= 64
  never cow_clone: CowClone

  check target.slot < world.active_count else SimErr.InvalidSlot
  check world.generations[target.slot] == target.gen else SimErr.StaleGeneration

  bind next_vel = world.velocities
  bind cur = next_vel[target.slot]
  next_vel[target.slot] = Vec2Q16 {
    x: cur.x + cmd.move_x_q16,
    y: cur.y + cmd.move_y_q16
  }

  PhysicsWorld {
    tick: world.tick,
    active_count: world.active_count,
    generations: world.generations,
    positions: world.positions,
    velocities: next_vel
  }
}

// Zone A (core_m0): Hard Real-Time Audio DSP Kernel (128-sample @ 48 kHz = 2.67 ms)

type OnePoleState {
  #1 z1_q24: I64
  #2 coeff_q24: I64
  #3 gain_q24: I64
}

type AudioBlock128 {
  #1 samples_q24: Array<I64, 128>
}

fn clamp_q24(sample: I64) -> I64 {
  bind max_val = 8388607
  bind min_val = 0 - 8388608
  when sample > max_val {
    max_val
  } else when sample < min_val {
    min_val
  } else {
    sample
  }
}

fn dsp_process_block_128(state: OnePoleState, block: AudioBlock128) -> (OnePoleState, AudioBlock128) {
  always stable_coeff: state.coeff_q24 >= 0 && state.coeff_q24 <= 16777216
  always bounded_gain: state.gain_q24 >= 0 && state.gain_q24 <= 33554432
  never cow_clone: CowClone

  bind out_samples = block.samples_q24
  bind z1 = state.z1_q24
  bind one_minus_a = 16777216 - state.coeff_q24

  // Fixed 128-iteration loop: statically discharged by Gate 0 (termination),
  // Gate 2 (<= 16 KiB stack, 0 CowClone), and Tier 1 AARA + RES_CONS.
  for i in 0..128 {
    bind x = out_samples[i]
    bind filtered = ((x * one_minus_a) + (z1 * state.coeff_q24)) >> 24
    z1 = clamp_q24(filtered)
    bind scaled = (z1 * state.gain_q24) >> 24
    out_samples[i] = clamp_q24(scaled)
  }

  bind next_state = OnePoleState {
    z1_q24: z1,
    coeff_q24: state.coeff_q24,
    gain_q24: state.gain_q24
  }
  keep filter_bounded: next_state.z1_q24 >= (0 - 8388608) && next_state.z1_q24 <= 8388607
  (next_state, AudioBlock128 { samples_q24: out_samples })
}

// Zone C (app_host) Port Declarations (Isolated Host / GPU / Audio Drivers)

port NetPort {
  fn poll_remote_input(frame: U64) -> Untrusted<InputCmd>?
}

port GpuDispatchPort {
  fn submit_particles(particles: FrozenView<Array<GpuParticle32, 64>>) -> U32
}

port SnapshotPort {
  fn save_gsp2(tick: U64, world: FrozenView<PhysicsWorld>) -> U32
  fn record_gftrec01(cmd: InputCmd) -> U32
}

// Zone B (dist_m2): Frame-Budgeted Rollback Orchestration

fn run_frame_zone_b(
  world: PhysicsWorld,
  target: EntityId,
  local_cmd: InputCmd,
  frame_budget_ns: U64
) -> PhysicsWorld? by NetPort, GpuDispatchPort, SnapshotPort {
  always positive_budget: frame_budget_ns > 0

  within (frame_budget_ns) {
    bind _rec = SnapshotPort.record_gftrec01(local_cmd)
    bind stepped = apply_player_impulse(world, target, local_cmd)?
    bind next_world = integrate_step_zone_a(stepped, 1092)
    bind _snap = SnapshotPort.save_gsp2(next_world.tick, next_world)
    next_world
  }
}
```

## 5. Performance & Frame-Budget Matrix

All targets below map concrete real-time deadlines to Gift's zone placement, stack/memory ceilings, and verification gates. Execution latencies are architectural budget ceilings to be measured against target hardware runners; static bounds (stack size, workgroup RAM, Wasm pages, zero `CowClone`) are enforced mechanically at compile and Wall 2 verification time.

| Workload Profile | Hard Deadline | Zone | Target Backend(s) | Stack & Memory Ceiling | Verification & Budget Enforcement |
| :--- | :---: | :---: | :--- | :--- | :--- |
| **60 Hz Authoritative Sim Tick** | `16.67 ms` | Zone A | Direct LLVM IR / Cranelift / ELF64 / Mach-O64 / PE32+ | `<= 16 KiB` stack (`gift-mk-memir`); `0` heap allocs; `0` `CowClone` | Gate 0 (`gift-mk-src-za`) + Gate 2 (`gift-mk-memir`) + AARA `RES_CONS` + `GSP2`/`GFTREC01` diff replay |
| **120 Hz / 240 Hz Competitive / VR Tick** | `8.33 ms` / `4.17 ms` | Zone A | Direct LLVM IR + native AVX2/NEON (`simd_native.rs`) | `<= 16 KiB` stack; 64 B/128 B cache-line-aligned SoA slabs | Gate 0 + Gate 2 + Octagon `split_slots_mut` disjoint proof + `W-MEM-FALSE-SHARING` clean |
| **Rollback Resimulation Window (8 ticks)** | `<= 8.0 ms` inside `16.67 ms` frame | Zone A + Zone B | Direct Native + `Wasm-Det` | Pre-allocated ring of 8 `GSP2` snapshots (`<= 16 MiB` `GFCBOR1` cap) | `within (BudgetEntryV1)` fuel cap + `ChaCha12` `DetRng` + `GFTREC01` replay + `ddmin_dst` |
| **Audio DSP Callback (128 smp @ 48 kHz)** | `2.67 ms` | Zone A | Direct Native (x86-64 / AArch64) | `<= 16 KiB` stack; `0` heap; `0` locks; `0` syscalls | Gate 0 (strict termination) + Gate 2 (`cow_fallback_count == 0`) + AARA $d \le 2$ static sample-block bound |
| **Ultra-Low-Latency DSP (32 smp @ 48 kHz)** | `0.67 ms` | Zone A | Direct Native + SLP/NEON/AVX2 | `<= 8 KiB` target (`<= 16 KiB` hard Wall 2 cap); `0` heap | Gate 0 + Gate 2 + Zone B `port Atomic` (`Acquire`/`Release`) SPSC ring |
| **GPU Compute Dispatch (Particles / Culling / Skinning)** | `<= 4.0 ms` GPU frame slice | Zone A (`profile-compute`) + Zone C (`wgpu`/`ash`) | `spirv_emit.rs` (SPIR-V 1.6) / WGSL | `<= 32 KiB` workgroup shared RAM (`SpirvLimits::DEFAULT`); `GFABI1` zero-copy buffers | `gift-mk-gpu-spirv` (`MK_ID = 8`: structured CFG, barrier uniformity, no recursion, workgroup cap) |
| **Browser Engine & Replay Client** | `16.67 ms` (`rAF`) | Zone A/B (`wasm`) + Zone C (WebGPU/JS host) | `wasm_emit.rs` (`Wasm-Det`) + `giftc bindgen --lang ts` | `<= 16 MiB` default linear RAM (`DEFAULT_MAX_PAGES = 256` in `gift-mk-mach-wasm`) | `gift-mk-mach-wasm` (`MK_ID = 6`: no `0xFE` atomics, bounded pages) + `trunc_sat` + Canonical Quiet NaN |
| **Spatial / CAD Exact Predicates & Tessellation** | `<= 10.0 ms` interactive edit | Zone A | Direct Native / `Wasm-Det` | `<= 16 KiB` stack; caller-owned `FrozenTopologyArena<T>` mesh slab | Gate 0 + Gate 2 + SI `unit` dimensional checking + `CORE-MATH` `gift-libm` (`<= 0.5 ULP`) |

## 6. Honest Residual Risk Boundary

In accordance with Gift's proof-tier honesty and trust-boundary principles ([`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md), [`OPEN_GAPS.md`](../../OPEN_GAPS.md), `spec/06`), this specification explicitly separates verified mechanisms from active implementation gaps and irreducible mathematical or hardware limits.

### 6.1 Active Engineering Gaps (Implementation vs. Target Architecture)

1. **SPIR-V Compute & Graphics Pipeline Scope**: `crates/gift-codegen/src/spirv_emit.rs` currently emits deterministic SPIR-V 1.6 `GLCompute` shaders (`CAPABILITY_INT64`, `LocalSize 1 1 1`) for scalar `UpqModule` compute kernels, and `tcb/gift-mk-gpu-spirv` verifies structured control flow, recursion freedom, workgroup memory limits, and barrier uniformity. Full vertex/fragment graphics stages, sampled textures/descriptors, dynamic workgroup sizes, and `naga`-backed WGSL emission remain Tier 2 `profile-compute` roadmap items.
2. **Full VC Lowering & Level 3 / T3 Extraction**: Wall 2 verification currently operates at Level 1 / T1 (abstract Lean 4 models with 0 `sorry` and 0 custom axioms) plus Level 2 / T0 wire-constant and IR refinement parity (`OPEN_GAPS.md` `GAP-V3-01`, `GAP-V3-03`). Arbitrary user-written physics/DSP `always`/`keep`/`never` contracts require full SMT/AARA VC lowering and eventual mechanical Rust-to-Lean extraction (Level 3 / T3) to close model-to-implementation drift.
3. **Native Multi-OS & Hardware-in-the-Loop Execution**: macOS ARM64 (`aarch64-macho64`) and Windows x86-64 (`pe64`) outputs are currently verified structurally on Linux hosts (`OPEN_GAPS.md` `GAP-V1-01`). Native audio/GPU/rollback soak testing on macOS Apple Silicon, Windows x86-64, and real browser WebGPU engines is required before claiming cross-platform production certification.

### 6.2 Irreducible Mathematical & Physical Hard Boundaries

1. **GPU Driver & Hardware TCB**: Vulkan, Metal, Direct3D 12, and WebGPU drivers execute privileged kernel-mode code and proprietary shader compilers (SPIR-V/DXIL/AIR -> GPU ISA) outside Wall 2. Linking native graphics or audio drivers via `trusted_native.lock` explicitly downgrades the Zone C boundary evidence level to `Trust` in `gift-verdict-mux`; Gift cannot verify proprietary GPU driver binaries against hangs, device-lost faults, or memory corruption.
2. **Cross-Vendor GPU Floating-Point Non-Determinism**: GPU hardware across NVIDIA, AMD, Apple, Intel, and Qualcomm differs in transcendentals, FMA contraction, subnormal flushing, and thread scheduling order. Consequently, **authoritative lockstep multiplayer physics and rollback state `MUST` execute on CPU Zone A**, never on GPU compute shaders; GPU pipelines in `D07` are strictly restricted to visual presentation, non-authoritative VFX, and host-reconciled spatial acceleration.
3. **OS Scheduler Jitter & Real-Time Preemption**: Compile-time AARA ($d \le 2$) and `gift-mk-memir` prove static operation-count and stack-frame ceilings, not wall-clock OS scheduling latency. Preventing audio xruns under heavy system load still requires Zone C host configuration of OS real-time scheduling (`SCHED_FIFO` / PipeWire RTKit on Linux, Audio Workgroups on macOS, MMCSS Pro Audio on Windows) and cannot be guaranteed by language semantics alone.
4. **Non-Linear Physics & CAD Algebra Undecidability (`QF_NIA`)**: General rigid-body collision manifolds, quaternion/trigonometric kinematics, and curved-surface CAD intersections involve non-linear arithmetic (`QF_NIA`), which is undecidable in general (Rice / Gödel). Under deterministic `Op-Count` and `rlimit` budgets, Wall 1 solvers fail closed (`Unknown`) rather than assuming validity; authors `MUST` either linearize invariants into decidable `QF_IDL`/Octagon/fixed-point bounds or record an explicit `decide("domain rationale")` hole that monotonically downgrades the function's evidence to `Trust`.
5. **Streaming Pool Exhaustion in Zone B**: While Zone A guarantees zero allocation, Zone B asset streaming relies on finite pre-allocated `BufLease<S, N>` pools and `TryAlloc`. If a scene exceeds its budgeted streaming pool, Gift guarantees deterministic degradation (`Outcome4::FAIL` / `Outcome4::CANCEL` and LOD fallback) rather than crashes or DMA UAF, but cannot eliminate visual pop-in caused by undersized memory budgets.

## Cross-References and Governance Anchors

- **Domain Atlas**: [`docs/domains/README.md`](README.md) — Ten-industry MECE partition, primitive reuse matrix, and shared library roadmap
- **Ten-Industry Zero-Keyword Closure**: [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) — Dual Taint Lattice (`CryptoSecret` vs. `PrivacyPhi`) and zero-keyword library extensions
- **MECE Concept Boundary Constitution**: [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) — Dual-axis Containing and Intrinsic boundary rules
- **Architecture Diagram**: [`G29_world_ten_industry_domains.mmd`](../diagrams/mmd/G29_world_ten_industry_domains.mmd) — Visual mapping of `D01`–`D10` onto Three-Zone Selective Control and Wall 2 TCB
