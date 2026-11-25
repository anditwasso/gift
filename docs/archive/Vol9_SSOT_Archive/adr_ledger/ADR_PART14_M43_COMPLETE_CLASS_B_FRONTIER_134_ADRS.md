# Gift v1.0–v2.0 Master Architecture Decision Record (ADR) Encyclopedia — Part 14 (ADR-123 through ADR-134)

**Status:** Milestone 43 (Track B12 — Complete Class B Frontier & Grand Pure-Design Closure) — **134 Total ADRs**

## ADR-123: Swappable Codegen Backends Underneath `L1-MemIR` (Cranelift, LLVM 20+, WasmGC/WASI 0.3)
- **Status:** Accepted (Class B — Post-v1.0 Swappable)
- **Context:** While `Rust-0 -> rustc` + `gift-vm` is strictly Pareto-optimal for v1.0 (avoiding 40k–70k LOC `unsafe` C-ABI glue and preserving `{syn, sha2}` Wall 2), long-term ecosystem dominance requires sub-100ms native dev JIT, direct PGO/BOLT optimization, and browser/edge WebAssembly deployment.
- **Decision:** Keep `L1-MemIR` / `M0-ANF` as the permanent target-independent hub and plug in Cranelift (`CLIF`), LLVM 20+ (with MVS-2A `noalias` and `Secret<T>` constant-time barriers), and WasmGC/WASI 0.3 (auto-generating WIT from `GFI1 v2`) strictly below `L1-MemIR`, validated by Path C Diverse Double-Compiling (DDC) trace equivalence (`Doc 103`).
- **Rejected Alternatives:** Exposing LLVM intrinsics or Wasm JS-glue types in Gift v1.0 surface syntax (rejected: breaks target independence and leaks Class B internals into Class A).
- **Trade-offs:** Slightly higher compiler maintenance matrix in v1.5+, fully mitigated by shared `L1-MemIR` and automated DDC oracle testing.

## ADR-124: Tiered Distributed Consensus Architecture (VSR, Multi-Raft, CALM+Escrow Geo-Active-Active)
- **Status:** Accepted (Class B — Post-v1.0 Swappable)
- **Context:** Different workloads sit on different points of the CAP/latency Pareto frontier: financial ledgers demand storage-fault-tolerant strict serializability, general SaaS needs horizontal shard elasticity, and global apps need local-latency reads/writes where monotonic.
- **Decision:** Plug three swappable consensus engines beneath `std.db` / `PersistedCps` / `E2.Outbox`: (1) TigerBeetle-style VSR for Zone A ledgers, (2) Multi-Raft with `CLOCK_BOOTTIME` leases and canonical lock ordering for Zone B, and (3) CALM + Escrow + Local-Home sharding for geo-active-active, all verified under Jepsen-grade `SimNet`/`SimDisk` DST (`Doc 104`).
- **Rejected Alternatives:** One-size-fits-all synchronous global Paxos for every write (rejected: prohibitive cross-ocean RTT for monotonic operations) or unverified eventual consistency everywhere (rejected: violates financial conservation).
- **Trade-offs:** Operators choose consistency tier per `design` deployment topology while Gift application code stays 100% invariant.

## ADR-125: Portable `Simd<T, W>`, Thread-Per-Core NUMA `io_uring` & `<1us` HFT Undo-Journal
- **Status:** Accepted (Class B — Post-v1.0 Swappable)
- **Context:** Ultra-low-latency trading, telemetry, and packet processing require AVX-512/NEON vectorization, zero cross-core cache bouncing, and sub-microsecond rollback without heap allocation.
- **Decision:** Lower `Simd<T, const W: UInt>` via `L1-MemIR` to native SIMD instructions, provide a thread-per-core NUMA `io_uring` share-nothing runtime with SPSC rings, and compile Zone A transactional updates to in-place undo-journal mutations whenever MVS-2A proves uniqueness (`Doc 105`).
- **Rejected Alternatives:** Exposing raw architecture-specific intrinsics or lock-free atomics in Zone A (rejected: destroys portability and memory-safety proofs).
- **Trade-offs:** Requires cache-line-aware `repr(gift)` packing, which is already guaranteed legal by Class A Doc `86`.

## ADR-126: Zero-Keyword Heterogeneous Accelerator Lowering (`L1-TensorIR` -> Vulkan/CUDA/Metal/WebGPU)
- **Status:** Accepted (Class B — Post-v1.0 Swappable)
- **Context:** GPU/TPU/NPU programming historically suffers from a "two-language problem" (C++/CUDA vs host language) and silent host-device data races or out-of-bounds kernel memory corruption.
- **Decision:** Lower pure Zone A `Matrix<R, C>` / `Tensor<Shape>` / `BoundedFold` kernels through `L1-TensorIR` to Vulkan/SPIR-V, CUDA/PTX, Metal, and WebGPU, using MVS-2A `Buffer<T, N>` ownership transfer across `Gpu` effect boundaries to statically eliminate host-device races (`Doc 106`).
- **Rejected Alternatives:** Adding CUDA-like `__global__`/`__shared__` keywords to Gift v1.0 (rejected: violates Law 1 keyword minimality).
- **Trade-offs:** Restricts GPU kernels to the decidable Zone A structured-loop fragment, which covers 99% of dense/stencil tensor workloads cleanly.

## ADR-127: Untrusted Wall 1 Verification Intelligence Frontier (AI CEGIS v2, Incremental CHC, `PolyCone`, Lean 4 Export)
- **Status:** Accepted (Class B — Post-v1.0 Swappable)
- **Context:** Complex non-linear invariants and large-scale loop-invariant discovery push beyond basic Tier 1 SMT, yet expanding Wall 2's TCB would destroy Gift's minimal-kernel trust guarantee.
- **Decision:** Keep all next-gen solver intelligence (neural AI CEGIS v2 invariant synthesis, cross-commit incremental CHC caching, `PolyCone`/dReal non-linear arithmetic, and `GFC1 v2 -> Lean 4` export) strictly inside **untrusted Wall 1**; every discharged obligation MUST compile down to frozen Wall 2 `GFC1 v2` opcodes (`Doc 107`).
- **Rejected Alternatives:** Trusting LLM-generated proofs or adding a non-linear CAS directly into Wall 2 (rejected: catastrophic soundness & TCB explosion).
- **Trade-offs:** Some exotic non-linear proofs require finer interval subdivision to emit `0x0B IntervalCert`, trading Wall 1 CPU time for zero Wall 2 TCB growth.

## ADR-128: Direct-I/O `io_uring` `GSP2` Storage Engine, Zero-Copy Arrow/Parquet 50GB+ Streaming & DBSP
- **Status:** Accepted (Class B — Post-v1.0 Swappable)
- **Context:** High-throughput OLTP/OLAP workloads hit kernel page-cache jitter, OOM on multi-gigabyte streams, and stale materialized-view recomputation costs.
- **Decision:** Add a swappable Direct-I/O `io_uring` checksummed `GSP2` WAL/B-Tree/LSM storage engine alongside Postgres, zero-copy Apache Arrow/Parquet `std.stream` bounded-RAM pipelines, and DBSP $O(\Delta)$ incremental view maintenance compiling from `RelPlan` (`Doc 108`).
- **Rejected Alternatives:** Replacing Postgres as v1.0 default (rejected: Postgres remains the boring, battle-tested v1.0 default; embedded `GSP2` engine is opt-in Class B).
- **Trade-offs:** Dual storage-adapter test matrix, mitigated by shared `SimDisk` DST and `RelPlan` equivalence tests (`Doc 102`).

## ADR-129: Sandboxed `GFPLG1` Hot-Reload Plugins, Axiom A2 Live Process Handoff & `GFTREC01` Flight Recorder
- **Status:** Accepted (Class B — Post-v1.0 Swappable)
- **Context:** Multi-tenant SaaS platforms need safe customer plugins, zero-downtime live upgrades without dropping workflows, and deterministic production debugging.
- **Decision:** Use `gift-vm` (`GFPLG1`) capability+fuel sandboxes for hot-reloaded plugins, Axiom A2 live epoch handoff for zero-drop process upgrades, and ring-buffered `GFTREC01` production flight recording for deterministic laptop reverse-stepping (`Doc 109`).
- **Rejected Alternatives:** Dynamic `dlopen` native `.so` plugins (rejected: violates memory safety, capability isolation, and crash containment).
- **Trade-offs:** Slight interpreter/JIT overhead on untrusted plugins in exchange for hard mathematical tenant isolation.

## ADR-130: 3-Phase Full Mechanized Verification Strategy (Lean 4 Core + Wall 2, Iris/Rocq Concurrency/FFI, CakeML Bootstrap)
- **Status:** Accepted (Class B — Post-v1.0 Verification Engineering)
- **Context:** Paper formal proofs (`Docs 91–102`) eliminate conceptual flaws, but only machine-checked proofs eliminate subtle human-induction oversights.
- **Decision:** Execute a 3-phase mechanization roadmap: (M1) Lean 4 mechanization of Core $\lambda_{\text{Gift}}$ + Wall 2 `GFC1 v2` checker; (M2) Iris/Rocq RustBelt-style semantic typing for MVS-2A concurrency, Perceus, and Zone C FFI; (M3) CakeML-style verified `L1-CIR -> GFVM1` & DDC bootstrap (`Doc 110`).
- **Rejected Alternatives:** Waiting to freeze v1.0 syntax until full CakeML-grade machine-code verification finishes (rejected: multi-year delay; freezing Class A first makes M1–M3 target a stable spec).
- **Trade-offs:** Dual proof-assistant expertise (Lean 4 + Iris/Rocq), cleanly partitioned by domain strength.

## ADR-131: 3-Stage Deterministic Self-Hosting Bootstrap & Content-Addressed Remote Build/Proof Cache
- **Status:** Accepted (Class B — Post-v1.0 Compiler Infrastructure)
- **Context:** Long-term compiler sovereignty and 10M-LOC monorepo productivity require self-hosting dogfooding, immunity to Thompson's Trusting Trust attack, and zero redundant org-wide compilation/verification.
- **Decision:** Define a 3-stage deterministic bootstrap (`Stage 0 Rust -> Stage 1 Gift -> Stage 2 Gift == Stage 3 Gift` verified via `gift-vm` DDC) and a content-addressed remote Salsa + `GFC1 v2` proof cache keyed by `BLAKE3(AST + GFI1 v2 + gift.lock v2)` (`Doc 111`).
- **Rejected Alternatives:** Rewriting the compiler in Gift before v1.0 ships (rejected: classic premature self-hosting trap).
- **Trade-offs:** Stage 0 Rust remains the fast, safe v1.0 bootstrap implementation; self-hosting lands cleanly in v2.0.

## ADR-132: Pass-5 Signed Causal DAG UI (`std.ui`) & Local-First Offline CRDT Sync
- **Status:** Accepted (Class B — Post-v1.0 Full-Stack Extension)
- **Context:** Modern apps duplicate domain logic, validation, and schemas across backend and frontend, creating drift and double-submit race bugs.
- **Decision:** Compile frozen v1.0 `design`, `spec`, and `GFI1 v2` schemas to Pass-5 Signed Causal DAG UI (`std.ui`) over WasmGC/native clients with $O(\text{viewport})$ reactivity and 3-tier offline CRDT reconciliation (`Doc 112`).
- **Rejected Alternatives:** Bundling UI framework primitives into v1.0 core language keywords (rejected: violates v1.0 cutline and Law 1).
- **Trade-offs:** Cleanly deferred to v1.5/v2.0 while reusing 100% of v1.0 `design` semantics.

## ADR-133: Zero-Drift Class A × Class B Plug-In Boundary Verification
- **Status:** Accepted (Milestone 43 Final Audit Gate)
- **Context:** Post-v1.0 ambitions often silently creep back into v1.0 syntax or bloat the trusted computing base.
- **Decision:** Audit all 10 Class B tracks (`B1–B10`) against Class A (`A1–A28` + `Docs 91–102`) in `Doc 113`, mechanically confirming **+0 global keywords, +0 `@` attributes, +0 LOC Wall 2 TCB, and 0 breaking changes** to Class A.
- **Rejected Alternatives:** Allowing "minor v1.5 syntax tweaks" for GPU/SIMD/Consensus/UI (rejected: breaks v1.0 stability promise).
- **Trade-offs:** Strict discipline on keeping all Class B power strictly behind `L1-MemIR`, `std.*` effects, and untrusted Wall 1.

## ADR-134: Grand Pure-Design Completion Sign-Off — Gift v1.0–v2.0 Complete Architecture Encyclopedia
- **Status:** Accepted (Final Grand Sign-Off)
- **Context:** Across 43 milestones, Gift's entire pure-design space — from 30-keyword zero-`@` LL(2) syntax, 28 irreversible Class A contracts, 7-layer mechanization-ready formal proofs, zero-redundancy SSOT governance (466 unified diagnostic codes), to all 10 post-v1.0 Class B frontiers — has been exhaustively designed and cross-audited.
- **Decision:** Formally sign off the **Gift v1.0–v2.0 Complete Pure-Design Master Specification** (**136 files**: 86 `active_ssot/`, 14 `adr_ledger/` covering `ADR-001..ADR-134`, 36 quarantined `archive_superseded/`; **25 / 25 Constitutional Laws PASS**; **0 / 60 Hard Veto Violations**).
- **Rejected Alternatives:** Endless redundant re-summarization of already-closed Class A/B specs (rejected: zero marginal value once both Class A and Class B are mathematically and architecturally closed).
- **Trade-offs:** Pure design is now 100% complete and permanently preserved as a zero-drift, mechanization-ready blueprint.
