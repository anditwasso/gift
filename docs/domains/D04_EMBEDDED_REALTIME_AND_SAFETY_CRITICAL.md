> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md)

# Domain Architecture Specification: Embedded, Real-Time, Automotive, Aerospace, and Robotics (Safety-Critical)

> **Status**: Normative Domain Architecture Blueprint (`Gift Core v1.0` / Design baseline `v0.2.0`)
> **Surface Budget**: `+0` global keywords (strictly within the frozen 21-word LL(1) grammar in [`llms-spec.txt`](../../llms-spec.txt))
> **Wall 2 TCB Budget**: `+0` new Wall 2 crates and `+0` SLOC bloat (reuses existing `#![no_std]` `#![forbid(unsafe_code)]` micro-kernels in `tcb/`)
> **Assurance Honesty**: Distinguishes explicitly between Level 1 Lean 4 abstract models, Level 2 Wall 2 artifact checks (`GFC3-v1`), and unplanned Level 3 certified machine-code refinement ([`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md))

## 1. Domain Scope and MECE Sub-Domain Partition

Safety-critical cyber-physical systems—automotive ECUs, avionics flight computers, industrial PLCs, and autonomous robotic actuators—require deterministic execution time, bounded static memory, uncorrupted hardware register access, deadlock-free preemptive scheduling, and auditable certification artifacts. This specification partitions the domain into six mutually exclusive, collectively exhaustive (MECE) sub-domains and binds each sub-domain to Gift's existing language primitives and Wall 2 Trusted Computing Base (TCB).

| Sub-Domain | Operational Responsibility | Hard Real-Time / Safety Invariant | Primary Gift Mechanism |
| :--- | :--- | :--- | :--- |
| **1.1 Bare-Metal MCU & RTOS Execution** | `#![no_std]` execution on ARM Cortex-M/R and RISC-V with zero dynamic heap allocation | Zero heap calls, bounded static stack, panic-free Zone A core, deterministic fault reset in Zone C | Zone A `StaticDoubleBuf<State>` / in-place step, `gift-mk-src-za`, `gift-mk-memir` |
| **1.2 MMIO Register Safety** | Memory-mapped peripheral configuration and status polling (timers, ADC, PWM, CAN, GPIO) | Disjoint register addresses, natural alignment, exact bus width (`1/2/4/8` B), RO/WO/RW policy enforcement | `gift.lock`-anchored SVD digest + `gift-mk-mmio-svd` (`MK_ID` Bit 9) |
| **1.3 Priority-Ceiling / SRP Schedulability** | Preemptive interrupt-driven and periodic task scheduling on single-stack MCUs | Exact SRP priority ceilings, acyclic nested lock graph, worst-case response time $R_i \le D_i \le T_i$ | `gift-mk-rtic-srp` (`MK_ID` Bit 10) + Response-Time Analysis (RTA) |
| **1.4 Hard Real-Time Control Loops** | Closed-loop PID, Model Predictive Control (MPC), and Kalman sensor fusion at 100 Hz–20 kHz | Bounded WCET and jitter, dimensional unit soundness, saturating/checked arithmetic, zero `CowFallback` | `within` cost budgets (AARA/Calf), `std.unit`, `never: CowClone`, `Outcome4` |
| **1.5 Safety-Critical Bus Framing** | Wire encoding/decoding for CAN-FD, ARINC-429, MAVLink v2, and ROS 2 DDS (CDR) | Zero-copy bounded parsing, `Untrusted<T>` ingress tainting, explicit wire tags `#N`, CRC/sequence verification | `std.bounded`, `std.ring`, `std.cbor`, `Untrusted<T>` taint gate, `port` adapters |
| **1.6 Certification Evidence Packaging** | Qualification and audit trails for ISO 26262 ASIL-D, DO-178C DAL-A, and IEC 61508 SIL-4 | Bidirectional requirement-to-binary traceability, tamper-evident proof receipts, honest residual-risk scoping | `GFTSPAN1`, `gift.causal_quadruple.v1`, `GFC3-v1`, `gift-verdict-mux`, `gift-verifier` |

### 1.1 Bare-Metal MCU and RTOS Execution (`#![no_std]`, Zero Heap)

Target instruction set architectures include `thumbv6m-none-eabi` (Cortex-M0/M0+), `thumbv7em-none-eabihf` (Cortex-M4F/M7), `thumbv8m.main-none-eabihf` (Cortex-M33), ARM Cortex-R5/R52, and `riscv32imac-unknown-none-elf` / `riscv64-elf64`.

1. **Zone Partitioning on Bare Metal**:
   - **Zone A (Core Control & Decision)**: Compiles to pure, total, allocation-free, panic-free code (`#![no_std]`, `#![forbid(unsafe_code)]`). State transitions execute either via `.bss`-resident `StaticDoubleBuf<State>` (preserving atomic rollback on `Outcome4.FAIL`) or via in-place state update on ultra-low-SRAM MCUs (16–32 KiB SRAM) where all guards and `always`/`keep` obligations are discharged prior to the first state mutation.
   - **Zone B (Deterministic Scheduling & Protocol State)**: Coordinates bounded frame queues, watchdog epochs, and mode transitions using `std.bounded` and `std.ring`, invoking hardware only through typed `port` capabilities.
   - **Zone C (Hardware Abstraction & BSP Drivers)**: Encapsulates `embedded-hal` 1.0 traits, Embassy/RTIC executors, DMA controllers, and MMIO volatile writes behind `port` boundaries. All raw sensor reads enter Zone B/A wrapped in `Untrusted<T>` and MUST pass deterministic validation before influencing control outputs.
2. **Fault and Panic Policy**: Zone A MUST NOT emit panicking paths; arithmetic uses checked or saturating operations (`Outcome4.HALT` codes `0x0010`–`0x0015` are statically discharged or explicitly handled via `T?`). Zone C board support packages bind fatal hardware faults to `panic-reset` / `panic-halt` paired with an external or window hardware watchdog timer (WDT) and electrically latched fail-safe GPIO states.

### 1.2 MMIO Register Safety (`gift-mk-mmio-svd`)

Direct pointer casting to peripheral addresses is forbidden in Gift (`E-SYN-NO-UNSAFE`). Instead, hardware registers are declared from vendor CMSIS-SVD descriptors whose canonical SHA-256 digest (`GIFT-MK-MMIO-SVD-MAP-V1`) is pinned in `gift.lock`.

The Wall 2 micro-kernel `tcb/gift-mk-mmio-svd` (`MK_ID` Bit 9, `#![no_std]`, `#![forbid(unsafe_code)]`, hard ceiling `<= 450` SLOC) audits every `SvdRegister { base, offset, width, access }` map and every recorded `MmioAccess { addr, width, kind }` via `verify_mmio_locked`:

- **Lock-Anchored Integrity**: Rejects any register map whose digest diverges from `gift.lock` (`MmioError::SvdDigestMismatch`).
- **Disjointness and Address Bounds**: Rejects empty maps (`EmptyRegisterMap`), `u64` base+offset+width wraparound (`AddressOverflow`), and any overlapping byte intervals `[s1, e1) ∩ [s2, e2) != ∅` (`OverlappingRegisters`).
- **Bus Width and Alignment**: Restricts register and access widths strictly to `{1, 2, 4, 8}` bytes (`InvalidRegisterWidth`, `InvalidAccessWidth`) and requires natural alignment `addr % width == 0` (`UnalignedRegister`, `UnalignedAccess`).
- **Exact Match and Access Policy**: Rejects unmapped addresses (`OutOfRangeAccess`), partial or mis-sized register transactions (`WidthMismatch`), and writes to `ReadOnly` or reads from `WriteOnly` registers (`PermissionDenied`).
- **Cryptographic Attestation**: Seals accepted maps and access logs into a `CoreReceipt` under `GIFT-MK-MMIO-VERDICT-V1` at `EvidenceLevel::Proven`.

### 1.3 Priority-Ceiling and Stack Resource Policy Schedulability (`gift-mk-rtic-srp`)

Hard real-time systems running on single-stack MCUs (RTIC or SRP-configured RTOS kernels) rely on Baker's Stack Resource Policy to eliminate priority inversion and deadlock while sharing a single system stack.

The Wall 2 micro-kernel `tcb/gift-mk-rtic-srp` (`MK_ID` Bit 10, `#![no_std]`, `#![forbid(unsafe_code)]`, hard ceiling `<= 450` SLOC) verifies an `SrpSystem { tasks, resources, lock_edges }` via `verify_srp`:

- **Static Capacity & Parameter Well-Formedness**: Supports up to `MAX_RESOURCES = 64` shared resources in zero-allocation fixed arrays; enforces unique task/resource IDs, non-zero priority/WCET/period/deadline, constrained deadlines `deadline <= period` (`InvalidTaskParams`), and `hold_time <= task.wcet` (`HoldTimeExceedsWcet`).
- **Exact Priority-Ceiling Verification**: Verifies that every `SharedResource.declared_ceiling` equals the exact maximum priority of all tasks accessing it, rejecting both under-estimation (`UnderEstimatedCeiling`, which breaks mutual exclusion) and over-estimation (`OverEstimatedCeiling`, which inflates lower-priority blocking).
- **Lock-Graph Acyclicity**: Runs Kahn's topological sort over `LockEdge { task_id, held_resource, acquired_resource }` using 64-bit bitsets, failing closed on self-loops, undeclared accesses (`UndeclaredEdgeAccess`), or cycles (`CircularLockDependency`).
- **Fixed-Point Response-Time Analysis (RTA)**: Computes single-blocking-factor SRP interference $R_i^{(k+1)} = C_i + B_i + \sum_{j \neq i, P_j \ge P_i} \lceil R_i^{(k)} / T_j \rceil C_j$ with checked integer arithmetic up to `MAX_RTA_ITERATIONS = 1024`, failing closed on `ArithmeticOverflow`, `DeadlineMiss` ($R_i > D_i$), or `RtaDidNotConverge`.

### 1.4 Hard Real-Time Control Loops (PID, MPC, Kalman Sensor Fusion)

Control algorithms operate under strict sampling frequency ($f_s$ in Hz), maximum release-to-actuation jitter, and worst-case execution time (WCET) bounds:

- **Cost-Aware Verification (AARA / Calf)**: Every Zone A control step is enclosed in `within CycleBudget(N) { ... }` (or `within GasBudget(N)` / `within CowClone(0)`). Wall 1 lowers loop bounds and call-graph instruction costs using Amortized Automatic Resource Analysis (AARA) / Calf-style cost monads over total, acyclic Zone A control flow (`for` over statically bounded ranges, no unbounded `while` or recursion).
- **Deterministic Numerics**: Fixed-point control laws use `I64` scaled integers or `Decimal<S>` (`std.decimal`) with explicit rounding (`HalfEven`/`Floor`/`Trunc`). Floating-point Kalman/MPC filters use IEEE 754-2019 RNE `F32`/`F64` with canonical qNaN, CORE-MATH `<= 0.5` ULP elementary functions, and saturating integer conversion (`.to_i64_sat()`, mapping `NaN -> 0`).
- **Dimensional Safety**: Physical signals carry SI dimensions via `unit` declarations and `std.unit` (`SiDim` $\mathbb{Z}^7$ vector `(m, kg, s, A, K, mol, cd)`), eliminating unit-confusion failures (such as mixing `m/s` with `ft/s` or `N·m` with `lbf·ft`) before actuation.

### 1.5 Safety-Critical Bus Framing (CAN-FD, ARINC-429, MAVLink v2, ROS 2 DDS)

All fieldbus and avionics frames enter the system through Zone C `port` drivers as `Untrusted<T>` raw byte slices and are decoded into fixed-capacity Zone A/B structures without heap allocation:

| Protocol | Frame Ceiling | Endianness & Integrity | Gift Zero-Copy Mapping |
| :--- | :--- | :--- | :--- |
| **CAN-FD (ISO 11898-1)** | 64 bytes payload, 11/29-bit ID | Hardware CRC-17/21 + DLC validation | `Array<U8, 64>` + `BoundedSlice<U8>` + `#N` wire-tagged decoded struct |
| **ARINC-429** | 32-bit word (8-bit label, 2-bit SDI, 19-bit data, 2-bit SSM, 1-bit odd parity) | Odd parity + Sign/Status Matrix (SSM) check | `U32` bitfield extraction via checked shifts (`<<`/`>>` with `U32` RHS) into `SiDim`-typed `Quantity` |
| **MAVLink v2** | 280 bytes max (10 B header + `<= 255` B payload + 2 B CRC + 13 B optional sig) | X.25 CRC-16 + `CRC_EXTRA` seed + monotonic seq | `BoundedVec<U8>` (`cap = 280`), strict sequence-gap detector, `Untrusted<T>` taint gate |
| **ROS 2 DDS (RTPS / CDR)** | Bounded topic sample (e.g., `<= 1024` B) | CDR alignment + `GFCBOR1` / `schema_fp` match | Static topic struct with `#N` tags + `#k: _` evolution tombstones; zero unbounded sequences |

### 1.6 Certification Evidence Packaging (ISO 26262, DO-178C, IEC 61508)

Safety standards demand reproducible, independently verifiable evidence rather than developer assertions. Gift structures certification outputs around the four-gate Wall 2 pipeline (`gift-verifier` + `gift-verdict-mux`), binding source spans (`GFTSPAN1`), causal quadruples (`gift.causal_quadruple.v1`), and proof certificates (`GFC3-v1`) to the SHA-256 digest of the compiled artifact.

## 2. Exact Mapping to Gift Core Primitives

Every safety-critical requirement maps directly to Gift's existing 21-word surface, 5-axis capability lattice, MVS-2A memory model, and Wall 2 micro-kernels—requiring zero new global keywords and zero additions to Wall 2 TCB SLOC.

| Safety-Critical Requirement | Gift Core Primitive | Exact Static / Wall 2 Enforcement |
| :--- | :--- | :--- |
| **Zero Dynamic Heap Allocation** | Zone A purity (`never: CowClone`, `std.bounded`, `std.ring`) | `gift-mk-src-za` (`MK_ID` Bit 1) independently lexes raw UTF-8 source bytes and rejects `alloc`, `Box`, `Vec`, `String`, `Rc`, `Arc`, `BTreeMap`, `HashMap`, `unsafe`, `panic`, `unwrap`, and unguarded `/` or `%` (`ZoneARejectReason::ForbiddenHeapAlloc`, `ForbiddenPanickingOrUnguardedDiv`). |
| **16 KiB Hard Stack Ceiling** | Zone A acyclic call graph + MemIR frame certificates | `gift-mk-memir` (`MK_ID` Bit 2) enforces `MAX_STACK_FRAME_BYTES = 16_384` across up to `MAX_CALL_GRAPH_FRAMES = 64` functions, independently recomputing frame bytes from `local_slot_bytes`, `spill_slots * 8`, `borrow_count * 8`, and `FRAME_PROLOGUE_BYTES = 16`, rejecting both overflow (`StackFrameExceedsBound`) and tampered compiler claims (`TamperedStackFrameBound`) or cycles (`RecursiveCallCycle`). Target-specific tighter budgets (e.g., 2 KiB or 4 KiB on 32-bit `PTR = 4` MCUs) are configured in `gift.toml` and cross-checked in CI via `-Z emit-stack-sizes` / `cargo-call-stack` and hardware `flip-link`. |
| **Zero Implicit Copies / Clones** | MVS-2A Perceus reuse (`DropReuse`/`ReuseConstruct`) + `within CowClone(0)` | `gift-mk-memir` verifies every `ReuseTokenCheck` for exact `source_size_bytes == target_size_bytes` and `source_align_bytes == target_align_bytes` (`ReuseTokenMismatch`) and fails closed if `cow_fallback_count > 0` (`ForbiddenCowFallback`). |
| **Fixed-Capacity Containers** | `std.bounded.BoundedVec<T>`, `BoundedSlice<T>`, `std.ring.RingBuffer<T>` | Zone A types carrying `always`/`keep`/`never` invariants (`0 <= len <= cap`, `0 <= write_seq - read_seq <= cap`) with zero allocator dependency and high-water mark telemetry. |
| **SI Dimensional Safety** | `unit` keyword + `std.unit.{SiDim, Quantity}` | Physical quantities (`m/s` = `m^1 s^-1`, `rad/s²` = `s^-2`, `N·m` = `m^2 kg^1 s^-2`, `K`/`°C` = `kelvin^1` with explicit offset conversion) are checked at compile time via `SiDim` exponent equality (`quantity_add` enforces identical $\mathbb{Z}^7$ exponents) with zero runtime tag overhead when erased in Zone A. |
| **Hardware MMIO & SRP Audits** | `gift-mk-mmio-svd` (Bit 9) + `gift-mk-rtic-srp` (Bit 10) | Invoked as Gate 4 domain micro-kernels; receipts are combined with Gate 1 (`GFC3-v1`), Gate 2 (`src-za` + `memir`), and Gate 3 (`mach-*`) by `gift-verdict-mux` (`verdict_mux_accept` + infimum `aggregate_evidence`), forbidding evidence laundering (`Trust < Dst < Proven`). |

## 3. Adversarial Stress-Test and Zero-Keyword Gap Closure

Real-world embedded failures cluster at hardware-software boundaries: interrupt concurrency, DMA cache coherency, watchdog liveness, and certification traceability. Below are the four highest-severity stress-test vectors and their zero-keyword, zero-Wall-2-bloat closures.

### 3.1 ISR-to-Task Lock-Free SPSC Ring Boundaries

**Hazard**: An interrupt service routine (ISR) writing ADC or CAN-FD samples while a control task reads them can cause torn reads, lost updates, or priority inversion if protected by a spinlock or global interrupt disable (`PRIMASK` masking) exceeding jitter budgets.

**Zero-Keyword Closure**:
1. **Structural Separation**: The physical ring storage and atomic index words live in Zone C behind a `port SpscRxPort<T>` capability (`gift.toml` pins `cap` as a power of two). Zone A/B operates solely on the pure `std.ring.RingBuffer<T>` sequence state (`read_seq`, `write_seq`, `mask`, `cap`).
2. **Wait-Free Memory Ordering**: The Zone C ISR producer writes the payload into `slots[write_seq & mask]` and publishes `write_seq + 1` with `Ordering::Release` (Gift's `port Atomic` explicitly bans `Ordering::Relaxed`). The Zone B/A consumer loads `write_seq` with `Ordering::Acquire`, reads up to `ring_len(r)` items via `BoundedSlice<T>`, and publishes `read_seq + count` with `Ordering::Release`.
3. **Deterministic Overrun Policy**: Because an ISR cannot block, if `ring_free(r) == 0`, the Zone C adapter drops the incoming sample (or overwrites the oldest slot only when explicitly configured as a latest-sample telemetry mailbox) and increments a saturating `overrun_count: U32` exposed in `StepCtx`. Zone A treats `overrun_count > 0` as a deterministic fault input to the mode supervisor.
4. **SRP Integration**: Because the SPSC ring is wait-free and single-producer/single-consumer, it adds zero critical-section blocking time ($B_i = 0$) to `gift-mk-rtic-srp`'s Response-Time Analysis.

### 3.2 DMA `BufLease` Cache-Coherency and Alignment (ARM Cortex-M/R and RISC-V)

**Hazard**: On cached MCUs (ARM Cortex-M7, Cortex-R5/R52, RISC-V cores with L1 D-cache), handing a buffer to a DMA controller while the CPU holds dirty cache lines—or reading a DMA RX buffer while stale cache lines remain valid—silently corrupts sensor data or actuator frames. Concurrent CPU and DMA access also violates memory aliasing safety.

**Zero-Keyword Closure**:
1. **Linear Ownership via `BufLease<S, N>` (`q = 1`)**: A DMA buffer lease is a linear resource (`Box1` in MemIR). Passing a `BufLease<TxReady, 64>` into `port DmaPort.submit_tx(lease)` consumes the lease linearly. Attempting to read, mutate, or drop the buffer before DMA completion triggers `E-MEM-LINEAR-EARLY-EXIT` or `E-MEM-LINEAR-SPLIT-STATE` in Wall 1 and `LinearResourceLeak` / `LinearResourceDoubleUse` / `MutableAliasing` in `gift-mk-memir`.
2. **Cache-Line Alignment**: Static DMA buffers are allocated in a dedicated linker section (`.dma_bss`, configured as non-cacheable / shareable via ARM MPU or RISC-V PMP where available) and padded to the target cache-line granule (`32` bytes on Cortex-M7/R5; `64` bytes on Cortex-R52 and RISC-V `Zicbom`). Buffer size `N` is constrained by `always aligned_dma: N % CACHE_LINE_BYTES == 0` (expressed via checked bitmask `(N & (CACHE_LINE_BYTES - 1)) == 0` in Zone A to avoid raw `%`).
3. **Encapsulated Cache Maintenance**: When hardware requires cached SRAM for DMA, the Zone C `port DmaPort` implementation performs the architecture-mandated maintenance sequence atomically during the linear state transition:
   - **TX (`CpuOwned -> DmaInFlight`)**: Data Memory Barrier (`DSB` on ARM / `fence rw, o` on RISC-V) followed by cache clean-by-address (`DCCMVAC` / `cbo.clean`) before writing the DMA descriptor address (audited by `gift-mk-mmio-svd`).
   - **RX (`DmaComplete -> CpuOwned`)**: After DMA completion IRQ, invalidate-by-address (`DCIMVAC` / `cbo.inval`) followed by `DSB` / `fence i, r` before returning `Untrusted<BufLease<RxReady, N>>` to Zone B/A.
4. **Zero Wall 2 Bloat**: `gift-mk-memir` already enforces exact `q = 1` consumption and zero mutable aliasing across all CFG paths; `gift-mk-mmio-svd` already enforces DMA controller register address, width, and permission safety. No new micro-kernel is needed.

### 3.3 Deterministic Watchdog and Fail-Safe Degraded Mode Transitions

**Hazard**: Naive firmware resets the hardware watchdog timer inside a periodic timer ISR, masking deadlocked or livelocked control tasks. Conversely, uncoordinated fault handling can leave actuators energized in an unsafe state during a sensor dropout or bus-off event.

**Zero-Keyword Closure**:
1. **Explicit Mode Lattice**: System operating modes form a strictly ordered sum type (`Nominal -> Degraded -> SafeHalt`) with wire tags `#1..#3`. Transitions into `SafeHalt` are monotonic latches (`never: prev == Mode.SafeHalt && next != Mode.SafeHalt`) clearable only by a controlled power-on/reset sequence.
2. **End-to-End Liveness Proof for Watchdog Refresh**: The hardware Window Watchdog (WWDG) refresh register is exposed only through a Zone C `port WatchdogPort.pet(token: CycleToken)` capability. A `CycleToken` is a linear value minted solely at the exit of a verified Zone A control step that returned `Outcome4.OK` within its `within CycleBudget(N)` window and observed fresh monotonic sensor timestamps (`now_us - sample_us <= max_age_us`). Timer ISRs hold no `WatchdogPort` capability and therefore cannot pet the watchdog.
3. **Hardware-Latched Fail-Safe Actuation**: On `Outcome4.FAIL`, repeated sensor staleness, or `overrun_count` threshold breach, Zone A transitions to `Degraded` (clamping torque/velocity envelopes) or `SafeHalt` (commanding neutral actuator state: zero torque, brake engaged, PWM outputs disabled). If Zone B/C stalls or traps (`Outcome4.HALT`), the unpetted hardware WWDG expires and asserts the external safety relay / MCU reset line into the electrically defined safe state.

### 3.4 Traceability from `GFTSPAN1` + `GFC3` to DO-178C and ISO 26262 Artifacts

**Hazard**: Certification auditors (DERs / TÜV assessors) reject tools whose verification outputs cannot be traced deterministically from high-level safety requirements down to exact source lines, compiler IR obligations, and linked machine-code artifacts.

**Zero-Keyword Closure**:
Gift produces an immutable, hash-chained evidence bundle using existing wire formats and CLI subcommands:

1. **Source-to-Requirement Anchoring (`GFTSPAN1`)**: Every `always`, `keep`, `never`, and `check` contract carries a deterministic `GFTSPAN1` byte span (`file_id`, `b<start>..<end>`, UTF-16 line/col) and outer doc comment (`/// REQ-SYS-042: ...`).
2. **Causal Obligation Export (`gift.causal_quadruple.v1`)**: `giftc inspect <file.gift> --export-causal-quadruple bundle.jsonl --with-proofs --strict-span-audit` emits SHA-256-identified quadruples linking `(source_span, contract_ast, solver_witness_or_unsat_core, target_symbol)`.
3. **Independent Proof & Domain Attestation (`GFC3-v1` + `MuxAttestation`)**: `gift-verifier --verify-gfc3 <cert> --artifact <bin>` validates Gate 1 (`GFC3-v1`, banning `GfcRule::TrustHole` and enforcing `AntiTautologyWitness` so vacuous contracts cannot pass), Gate 2 (`gift-mk-src-za` + `gift-mk-memir`), Gate 3 (target machine check), and Gate 4 (`gift-mk-mmio-svd` + `gift-mk-rtic-srp`). `VerdictMux::strict_all_gates_for_artifact` binds all gate reports to a single non-zero `artifact_sha256` and emits a `MuxAttestation` SHA-256 digest.
4. **Standard Artifact Mapping**:
   - **DO-178C (DAL-A) / DO-333 (Formal Methods Supplement)**: High-Level Requirements (HLR) trace to `always`/`keep`/`never` contracts via `REQ-*` IDs; Low-Level Requirements (LLR) trace to Zone A function signatures and `within` budgets; Source-to-Object traceability uses `GFTSPAN1` + `--verify-repro` deterministic builds + `UpqVm` `--verify-diff` oracle logs; Formal Methods verification credit (DO-333 Table FM.A-7) is supported by `GFC3-v1` + `MuxAttestation` receipts.
   - **ISO 26262-6 (ASIL-D)**: Software Architectural Design (Clause 7) maps to 3-Zone isolation + `SrpSystem` + `SvdRegister` lockfile; Software Unit Design & Implementation (Clause 8) maps to `gift-mk-src-za` MISRA-superset purity (no `unsafe`, no dynamic memory, no unguarded div, no recursion); Software Unit Verification (Clause 9) maps to `GFC3-v1` proofs + `giftc test` (`by Sim`/`Prop`); Freedom from Interference (FFI, Part 6 Annex D) maps to `gift-mk-mmio-svd` spatial isolation and `gift-mk-rtic-srp` temporal isolation.
   - **IEC 61508-3 (SIL-4)**: Table A.3 (Language subset) and Table A.4 (Formal methods, defensive programming, bounded execution) map directly to Zone A + Wall 2 fail-closed gates.

## 4. Canonical Idiomatic Gift v1.0 Code Blueprint

The following blueprint implements a 1 kHz (1,000 us period) Zone A safety-critical actuator torque and thermal controller with CAN-FD frame decoding, SI dimensional units, bounded ring telemetry, linear DMA lease handover, watchdog liveness gating, and deterministic `Nominal -> Degraded -> SafeHalt` mode transitions. It strictly obeys the frozen 21-word LL(1) grammar (zero `@`, `;`, `if`, `let`, `mut`, `unsafe`, `usize`, or unguarded `/` and `%`).

```gift
//! Safety-critical 1 kHz actuator torque and thermal controller (Zone A).
//! REQ-ACT-001: Torque output must remain within physical envelope and thermal derating.
//! REQ-ACT-002: Stale sensors or ring overruns must transition deterministically to Degraded/SafeHalt.

bind std.unit.{SiDim, Quantity, dim_mul, quantity_add}
bind std.ring.{RingBuffer, ring_len, ring_free, ring_publish}
bind std.outcome4.{Outcome4}

/// SI derived units: velocity (m/s), angular accel (rad/s^2), torque (N*m), temperature (mK).
unit MilliMetersPerSec = I64 by Eq, Ord, Codec
unit MilliRadPerSecSq = I64 by Eq, Ord, Codec
unit MilliNewtonMeter = I64 by Eq, Ord, Codec
unit MilliKelvin = I64 by Eq, Ord, Codec

/// Operating mode lattice: SafeHalt is a monotonic latch until hardware reset.
type SafetyMode = {
  | #1 Nominal
  | #2 Degraded
  | #3 SafeHalt
  | #4: _
} by Eq, Debug, Codec

/// Decoded CAN-FD sensor frame (validated from Untrusted<Array<U8, 64>> at Zone C/B boundary).
type SensorFrame {
  #1 seq: U32
  #2 timestamp_us: U64
  #3 velocity_mm_s: MilliMetersPerSec
  #4 accel_mrad_s2: MilliRadPerSecSq
  #5 temp_mk: MilliKelvin
  #6 isr_overruns: U32
} by Eq, Codec

/// Persistent static controller state hosted in .bss StaticDoubleBuf<ControllerState>.
type ControllerState {
  #1 mode: SafetyMode
  #2 integral_err: I64
  #3 last_seq: U32
  #4 last_sample_us: U64
  #5 fault_streak: U32
  #6 telemetry_ring: RingBuffer<MilliNewtonMeter>
} by Eq, Codec

/// Actuator command emitted to Zone C PWM/CAN-FD DMA driver.
type ActuatorCmd {
  #1 mode: SafetyMode
  #2 torque_mnm: MilliNewtonMeter
  #3 brake_engaged: Bool
} by Eq, Codec

/// Linear DMA transmit lease (q = 1, audited by gift-mk-memir).
type DmaTxLease {
  #1 buf_id: U32
  #2 len_bytes: U32
}

/// Linear liveness token minted only upon verified control cycle completion.
type CycleToken {
  #1 cycle_us: U64
}

/// Hardware ports implemented in Zone C BSP (invoked from Zone B scheduler).
port ActuatorDmaPort {
  fn submit_tx(lease: DmaTxLease, cmd: ActuatorCmd) -> Outcome4
}

port WatchdogPort {
  fn pet(token: CycleToken) -> Outcome4
}

/// SI dimension vector for torque (N*m = m^2 * kg^1 * s^-2).
fn dim_newton_meter() -> SiDim {
  SiDim { m: 2, kg: 1, s: -2, amp: 0, kelvin: 0, mol: 0, cd: 0 }
}

/// Clamps signed 64-bit value into [lo, hi] without branching faults.
fn clamp_i64(val: I64, lo: I64, hi: I64) -> I64 {
  always valid_bounds: lo <= hi
  bind out = when val < lo {
    lo
  } else when val > hi {
    hi
  } else {
    val
  }
  keep in_range: out >= lo && out <= hi
  out
}

/// Computes next safety mode; SafeHalt is strictly monotonic.
fn next_safety_mode(prev: SafetyMode, stale: Bool, over_temp: Bool, overruns: U32, streak: U32) -> SafetyMode {
  bind next = match prev {
    SafetyMode.SafeHalt -> SafetyMode.SafeHalt
    _ -> when over_temp || streak >= 3 {
      SafetyMode.SafeHalt
    } else when stale || overruns > 0 {
      SafetyMode.Degraded
    } else {
      SafetyMode.Nominal
    }
  }
  never leave_safe_halt: prev == SafetyMode.SafeHalt && next != SafetyMode.SafeHalt
  next
}

/// Deterministic 1 kHz Zone A control step: zero heap, zero CowClone, bounded WCET.
fn control_step(
  state: ControllerState,
  frame: SensorFrame,
  target_vel_mm_s: MilliMetersPerSec,
  now_us: U64,
) -> (ControllerState, ActuatorCmd, Outcome4) {
  always monotonic_clock: now_us >= state.last_sample_us
  always valid_ring_seq: state.telemetry_ring.write_seq >= state.telemetry_ring.read_seq
  never cow_in_control_loop: CowClone

  within CycleBudget(2500) {
    // 1. Freshness and thermal envelope checks (max sensor age: 2,000 us; max temp: 378,150 mK = 105 C).
    bind age_us = now_us - frame.timestamp_us
    bind is_stale = age_us > 2000 || frame.seq <= state.last_seq
    bind is_over_temp = frame.temp_mk > 378150
    bind next_streak = when is_stale || frame.isr_overruns > 0 {
      state.fault_streak + 1
    } else {
      0
    }
    bind mode = next_safety_mode(state.mode, is_stale, is_over_temp, frame.isr_overruns, next_streak)

    // 2. Fixed-point PI torque law with anti-windup and checked scaling (avoid raw '/').
    bind vel_err = target_vel_mm_s - frame.velocity_mm_s
    bind next_int = clamp_i64(state.integral_err + vel_err, -50000, 50000)
    bind p_term = vel_err * 12
    bind i_term = next_int >> 4
    bind raw_torque = p_term + i_term

    // 3. Dimensional torque verification and mode-based envelope clamping.
    bind torque_q = Quantity { value: raw_torque, dim: dim_newton_meter() }
    bind zero_q = Quantity { value: 0, dim: dim_newton_meter() }
    bind verified_q = quantity_add(torque_q, zero_q)

    bind cmd_torque = match mode {
      SafetyMode.Nominal -> clamp_i64(verified_q.value, -40000, 40000)
      SafetyMode.Degraded -> clamp_i64(verified_q.value, -10000, 10000)
      SafetyMode.SafeHalt -> 0
    }
    bind engage_brake = mode == SafetyMode.SafeHalt

    // 4. Wait-free telemetry ring accounting (saturate without trap if full).
    bind next_ring = when ring_free(state.telemetry_ring) > 0 {
      ring_publish(state.telemetry_ring, 1)
    } else {
      state.telemetry_ring
    }

    bind next_state = ControllerState {
      mode: mode,
      integral_err: when engage_brake { 0 } else { next_int },
      last_seq: frame.seq,
      last_sample_us: now_us,
      fault_streak: next_streak,
      telemetry_ring: next_ring
    }
    bind cmd = ActuatorCmd {
      mode: mode,
      torque_mnm: cmd_torque,
      brake_engaged: engage_brake
    }
    bind status = when mode == SafetyMode.SafeHalt {
      Outcome4.FAIL
    } else {
      Outcome4.OK
    }

    keep safe_halt_zero_torque: cmd.mode != SafetyMode.SafeHalt || (cmd.torque_mnm == 0 && cmd.brake_engaged)
    keep bounded_torque: cmd.torque_mnm >= -40000 && cmd.torque_mnm <= 40000
    (next_state, cmd, status)
  }
}

/// Zone B cycle harness: executes Zone A step, transfers linear DMA lease, and pets WWDG only on OK.
fn run_control_cycle(
  state: ControllerState,
  frame: SensorFrame,
  target_vel: MilliMetersPerSec,
  now_us: U64,
  tx_lease: DmaTxLease,
  dma: ActuatorDmaPort,
  wdt: WatchdogPort,
) -> (ControllerState, Outcome4) by ActuatorDmaPort, WatchdogPort {
  bind (next_state, cmd, step_status) = control_step(state, frame, target_vel, now_us)
  bind dma_status = dma.submit_tx(tx_lease, cmd)
  bind final_status = when step_status == Outcome4.OK && dma_status == Outcome4.OK {
    wdt.pet(CycleToken { cycle_us: now_us })
  } else {
    Outcome4.FAIL
  }
  (next_state, final_status)
}
```

## 5. Wall 2 Certification Matrix

Every safety-critical hazard is gated by an air-gapped, zero-dependency, `#![no_std]` `#![forbid(unsafe_code)]` Wall 2 micro-kernel and aggregated fail-closed by `gift-verdict-mux`.

| Hazard Class | Gift Primitive / Pass | Wall 2 Micro-Kernel (`MkId` / Ceiling) | Fail-Closed Rejection Conditions | Evidence Level in `v0.2.0` | Target Standard Mapping |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Heap Alloc, Panic, `unsafe`, Unguarded Div, Unbounded Loop** | Zone A purity + well-founded termination | `gift-mk-src-za` (Bit 1, `<= 450` SLOC) | `ForbiddenHeapAlloc`, `ForbiddenUnsafe`, `ForbiddenPanickingOrUnguardedDiv`, `ForbiddenIoOrNetEffect`, `UnboundedLoopWithoutMeasure`, `NonDecreasingMeasure` | **L2** (independent raw-source scan + SHA-256 commit) | ISO 26262-6 Table 1/6; DO-178C 6.3.4; IEC 61508-3 Table A.3 |
| **Stack Overflow, DMA Aliasing, Linear Lease Leak, Hidden `CowClone`** | MVS-2A `BufLease` (`q = 1`), `never: CowClone`, 16 KiB frame cap | `gift-mk-memir` (Bit 2, `<= 450` SLOC) | `StackFrameExceedsBound`, `TamperedStackFrameBound`, `RecursiveCallCycle`, `LinearResourceLeak`, `LinearResourceDoubleUse`, `MutableAliasing`, `ReuseTokenMismatch`, `ForbiddenCowFallback` | **L2** (independent call-graph stack recomputation + linear path check) | ISO 26262-6 Clause 8/9 (Memory & FFI); DO-178C 6.3.4f (Resource usage) |
| **Illegal MMIO Address, Width, Alignment, or RO/WO Violation** | `gift.lock`-anchored SVD map + `port` BSP drivers | `gift-mk-mmio-svd` (Bit 9, `<= 450` SLOC) | `SvdDigestMismatch`, `OverlappingRegisters`, `UnalignedRegister`, `UnalignedAccess`, `OutOfRangeAccess`, `WidthMismatch`, `PermissionDenied` | **L2** (lock-anchored SHA-256 map + full access-log audit) | ISO 26262-6 Annex D (Spatial FFI); IEC 61508-3 Table A.4 |
| **Priority Inversion, Lock Deadlock, Hard Deadline Miss** | RTIC / SRP single-stack scheduling + RTA | `gift-mk-rtic-srp` (Bit 10, `<= 450` SLOC) | `UnderEstimatedCeiling`, `OverEstimatedCeiling`, `CircularLockDependency`, `HoldTimeExceedsWcet`, `DeadlineMiss`, `RtaDidNotConverge` | **L2** (Kahn DAG check + exact RTA fixed point) | ISO 26262-6 Annex D (Temporal FFI); DO-178C 6.3.4 (Timing/Schedulability) |
| **Vacuous Contract, Proof Laundering, Missing Gate, Artifact Mismatch** | `GFC3-v1` + `AntiTautologyWitness` + 4-Gate Mux | `gift-tcb-core` (`<= 2,000` SLOC) + `gift-verdict-mux` (`<= 220` SLOC) | `GfcRule::TrustHole`, zero/conflicting `artifact_sha256`, missing `required_gates` or `required_mk_mask` bit, evidence downgrade to `Trust` | **L2** (Gate 1 wired end-to-end; Gates 2–4 kernel-tested, full `giftc` wiring tracked in `OPEN_GAPS.md`) | DO-333 FM.A-7; ISO 26262-8 Clause 11 (Tool confidence) |
| **Core Language & Memory Model Soundness** | Lean 4 formal specification (`proofs/lean4/`) | Offline Lean 4 kernel (`0 sorry`, `0` custom axioms) | Lean kernel type-check failure or `AxiomCheck` violation | **L1** (abstract model proof; does not prove Rust compiler implementation) | DO-333 Formal Model Consistency |

## 6. Honest Residual Risk Boundary

Formal verification and Wall 2 micro-kernels eliminate entire classes of software defects, but they cannot transcend physics, silicon reliability, or unverified toolchains. Safety cases built on Gift MUST explicitly bound and mitigate the following residual risks outside the software proof envelope:

1. **Hardware Single-Event Upsets (SEU), Cosmic Rays, and Silicon Faults**:
   - *Boundary*: Software proofs assume faithful ISA execution and bit-stable memory. Alpha particles, neutrons, EMI, voltage brownouts, and Rowhammer can flip SRAM, Flash, or CPU pipeline registers regardless of Zone A proofs.
   - *Required System Mitigation*: Deploy ECC-protected SRAM/Flash, dual-core lockstep MCUs (e.g., ARM Cortex-R52, Infineon AURIX TriCore) or Triple Modular Redundancy (TMR) for DAL-A/ASIL-D, independent external voltage/clock supervisors, and hardware-latched fail-safe relays triggered by an independent WWDG.
2. **Compiler, Linker, and Assembler Qualification (DO-330 / ISO 26262-8 Clause 11)**:
   - *Boundary*: Wall 1 (`giftc`, Cranelift, or `rustc`/LLVM when using `--target rust0` / `giftc eject`) is untrusted for TQL-1 code-generation credit. Level 3 mechanical translation validation from `.gift` source semantics to target machine instructions is **open under `GAP-V3-01`** ([`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)).
   - *Required System Mitigation*: Wall 2 (`gift-verifier` + micro-kernels) is structured as a small, auditable verification tool (DO-330 TQL-5 / ISO 26262 TCL2–TCL3 mitigation) to independently check source, MemIR, SVD, and SRP properties. For DAL-A/ASIL-D object code, combine Wall 2 checks with reproducible builds (`--verify-repro`), `UpqVm` differential testing (`--verify-diff`), target-in-the-loop (HIL/PIL) structural coverage (MC/DC), or a qualified downstream C/Rust compiler toolchain.
3. **Microarchitectural WCET and Pipeline Timing Anomalies**:
   - *Boundary*: AARA/Calf `within CycleBudget(N)` bounds abstract IR operations and loop iterations; it does not model branch predictors, out-of-order pipelines, cache eviction conflicts, or bus contention on multi-master SoCs.
   - *Required System Mitigation*: Execute Zone A control loops from tightly coupled memory (ITCM/DTCM) with deterministic access latency, or pair `gift-mk-rtic-srp` WCET parameters with target-calibrated static timing analysis (e.g., aiT, OTAWA) and hardware cycle-counter (DWT `CYCCNT` / `mcycle`) high-water-mark measurement under worst-case bus load.
4. **Spec-to-Intent Gap and Physical Plant Fidelity**:
   - *Boundary*: `GFC3-v1` and `AntiTautologyWitness` prove that code satisfies non-vacuous contracts, not that the control law stabilizes the real physical plant under unmodeled dynamics, sensor bias, or mechanical wear.
   - *Required System Mitigation*: Validate control laws via Hardware-in-the-Loop (HIL) fault injection, deterministic simulation (`by Sim` / `GFTREC01` flight-recorder replay), and independent physical limiters (mechanical stops, fuses, hardware current clamps).

## 7. Normative Cross-References

- **Domain Atlas Index**: [`docs/domains/README.md`](README.md)
- **Ten-Domain Industrial Closure**: [`RFC-004: Ten-Domain Industrial Closure`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **Dual-Axis MECE Constitution**: [`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Visual Architecture Map**: [`G29: Ten-Industry Domain Closure`](../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **Core Normative Specs & Trust Boundary**: [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md) · [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)
