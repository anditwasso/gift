# Compilation Stack Information Loss & Zone C Native Boundary Architecture


> **Path**: `docs/engineering/COMPILATION_STACK_DROPS_AND_ZONEC_BOUNDARY.md`
> **Core Thesis**: Compilation is not a lossless identity transform; it is a directed dissipation of high-level mathematical invariants in exchange for hardware control. Sound architecture classifies every dropped mechanism into **[P] Accidental Performance Loss**, **[D] Intentional Determinism/Verifiability Trade-off**, or **[H] Physical/Security Isolation Wall**.


## 1. The 8-Layer Compilation Stack: Layer-by-Layer Drop Audit


| Transition | Hidden / Dropped Mechanisms | Class | Perf Impact | Architectural Compensation |
| :--- | :--- | :---: | :--- | :--- |
| **L0 Human Intent → L1 Gift Surface/CIR** | Unbounded recursion, implicit wall clock & ambient I/O, cyclic mutable graphs, backtracking regex | `[D]/[H]` | Negative overhead (net gain) | `M0-ANF`, `StepClock`, `Arena<T>`, `.rodata` `StaticDfa` |
| **L1 Gift CIR → L2 Rust-0** | SMT refinement/conservation proofs (`GFC1`), effect rows, full Rust `'a`/GAT/HRTB/proc-macros/`unsafe` | `[D]` + local `[P]` | 0%–15% if `CowArc` triggers | `L1-MemIR` Perceus reuse, `@in_place`, Wall 2 sidecar `GFC1` |
| **L2 Rust-0 → L3 Full Rust / MIR** | Cross-function refinement bounds, unwind CFG edges, non-`#[repr(C)]` layout guarantees | `[P]/[D]` | 5%–20% | `-C panic=abort` (`core_m0`), `#[repr(C)]`, boundary pre-assertions |
| **L3 Rust MIR → L4 LLVM IR** | Tree/Stacked Borrows fine-grained aliasing, strong ADT invariants, constant-time security semantics | `[P]/[H]` | 5%–30% (alias blocks SIMD) | `-C lto=fat -C codegen-units=1`, `BINSEC/Rel` + `cargo-checkct` binary audit |
| **L4 LLVM IR → L5 x86-64 / ARM64 ISA** | Infinite virtual SSA registers, target SIMD (`AVX2`/`AVX-512`/`NEON`), fine-grained hardware dependency ordering | `[P]` | 20%–800% (missing SIMD) | `-C target-cpu` / CPUID multiversioning, `core::arch` |
| **L5 ISA → L6 CPU Microarchitecture** | OoO ROB/PRF/port contention, TAGE branch predictor, L1/L2/LLC MESI & false sharing, store-to-load forwarding, dTLB | `[P]/[H]` | 2×–50× (cache/false sharing) | SoA layout, `#[repr(align(64))]`, PGO/BOLT, branchless hot paths |
| **L6 Microarch → L7 Silicon & Physics** | RC interconnect & NUMA distance, DVFS thermal throttling, SEU cosmic-ray bit flips, DPA/EMA physical side channels | `[P]/[H]` | Unbounded tail / silent corruption | NUMA pinning, `CRC32C`+`BLAKE3` (`GFCBOR1`), HSM/TEE `SecretSink` |


### Minimum-Loss Pipeline Selection by Workload
1. **High-Assurance State Machines (`core_m0`, Zone A)**: `Gift L1-CIR → M0-ANF + GFC1 → Rust-0 → rustc/LLVM (-O3, lto=fat, codegen-units=1, panic=abort)` + 3-Way DDC (`LLVM` / `Cranelift` / `gift-vm`).
2. **Sub-50ms Dev Loop & Sandboxed Plugins**: `Gift CirBody → GFVM1 (gift-vm 16B register ISA)` sharing `gift-core-axioms::kernels` (zero semantic drift, exact `FuelBudget`).
3. **Distributed Workflows & I/O Host (`dist_m2` + `app_host`, Zone B/C)**: `dist_m2` compiles to pure-data `PersistedCps<S>`; Zone C uses precompiled non-generic `gift-host-rt` facade (`tokio`/`sqlx`/`hyper`).
4. **Extreme Compute / Hardware Kernels (Zone C Native)**: Native Rust + `core::arch` / Zig / C / Inline ASM / CUDA crossed via zero-copy `SyncPinLease` / `AsyncDmaLease<T>`.


## 2. Six Hardware Controls Hidden Even by Native Rust


1. **Physical Register Pinning & Guaranteed TCO (`musttail`)**: Cannot pin VM `pc`/`sp`/`fuel` to `r12`–`r15` or guarantee tail-call `jmp` on stable Rust; drop to `asm!` or Clang `__attribute__((musttail))` for >100M ops/sec dispatchers.
2. **Explicit SIMD Port Interleaving & Software Pipelining**: Auto-vectorization silently fails on bounds/overflow checks; use `core::arch` + runtime CPUID dispatch (`is_x86_feature_detected!`) or hand-tuned ASM for crypto/parsing.
3. **Cache Prefetch, Non-Temporal Stores & NUMA**: Use `_mm_prefetch`/`PRFM`, `MOVNTDQ` for streaming WAL writes, HugePages, and OS `mbind`/`sched_setaffinity` on >=64-core servers.
4. **Branch Layout & Branchless Enforcement**: Use PGO+BOLT for `iTLB`/`branch-misses`, and `black_box`/`asm!` + `BINSEC/Rel` to stop LLVM turning constant-time bitmasks back into branches.
5. **Weak Memory Ordering Hardware Details**: ARM64 requires `-C target-feature=+lse` to avoid LL/SC livelock; `PREFETCHW` avoids Shared→Exclusive RFO double round-trips before CAS.
6. **Privileged ISA, Naked ISRs & MMIO/DMA**: `read_volatile` is neither atomic nor a memory fence; pair with `fence(Ordering::Release)` and arch barriers; never unwind across `extern "C"`.


## 3. Zone C Boundary Decision Matrix (Not Just Performance!)


### Six Legitimate Triggers for Writing Zone C Native Code
| Trigger | Category | Exact Justification |
| :---: | :--- | :--- |
| **M1** | **Ecosystem Gravity & Zero FFI Tax** | Reuse mature industrial protocol stacks (`sqlx`, `hyper`, `reqwest`, `rustls`, Kafka, AWS KMS/Nitro) without double-runtime FFI serialization tax |
| **M2** | **Async I/O & OS Host** | `epoll`/`kqueue`/`io_uring` loops, TCP pools, `CLOCK_BOOTTIME`, full `TzDb`, `SIGTERM` 5-phase drain |
| **M3** | **Extreme Compute Kernels** | Profiled `>= 70%` CPU hot loops requiring explicit SIMD, prefetch, or GPU offload (`BLAKE3`, `zstd`, vector search) |
| **M4** | **Hard Real-Time, ISRs & Hardware Security** | Microsecond interrupts, DMA rings (`AsyncDmaLease<T>`), HSM `Pkcs11Sink`, Nitro Enclave `vsock` |
| **M5** | **Legacy C/C++ & Regulatory Libraries** | FIPS-validated OpenSSL/BoringSSL, SQLite/RocksDB, proprietary vendor SDKs |
| **M6** | **Accelerator / Heterogeneous Targets** | CUDA/PTX/ROCm/Triton GPU kernels or FPGA/ASIC offload |


### Language Selection Inside Zone C
- **Default = Native Rust**: Best for M1/M2/M3 — zero FFI boundary tax with `app_host`, memory safety outside audited `unsafe` islands, direct `catch_unwind` integration.
- **Zig / C**: Best for M4/M5 — bare-metal cross-compilation, C ABI headers, `musttail`, or wrapping existing C/C++ vendor libraries.
- **Inline ASM (`core::arch::asm!`)**: Narrow surgical kernels (constant-time crypto, naked ISRs, register-pinned VM loops).
- **CUDA / PTX / Triton**: Dedicated GPU tensor/parallel kernels invoked asynchronously behind `AsyncDmaLease<T>` and bounded `within` deadlines.


### Zero-Contamination Firewall Guarantee (`core_m0` / `dist_m2`)
Every Zone C crossing enforces four non-bypassable guards:
1. **`catch_unwind` Panic Containment**: Traps panics into closed static enum `HostFailure::Panic(HostPanicErr)` with dynamic strings stripped + `QuarantineGuard<R>` poisoning/closing damaged resources.
2. **Mandatory Ingress Taint (`Untrusted<T>`)**: All non-unit return values from Zone C enter wrapped in `Untrusted<T>` and must pass a `TaintGate` (`validate()`) before reaching `core_m0`/`dist_m2`.
3. **Bounded Deadlines (`within`)**: Every external call carries an explicit wall/logical deadline enforced by cancellation tokens.
4. **Deterministic `FuelBudget`**: Plugin/VM/host execution is strictly metered so Zone C cannot starve or diverge `core_m0`/`dist_m2` state machines.