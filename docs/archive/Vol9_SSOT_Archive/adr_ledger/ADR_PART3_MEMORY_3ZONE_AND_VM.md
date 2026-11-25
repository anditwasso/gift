# Gift v1.0 Master Specification — Architecture Decision Record Encyclopedia
## Part 3: Memory Model, 3-Zone Isolation, `core_m0` ABI, `gift-vm`, and Compilation Pipeline (ADR-021 to ADR-028)

**Document ID:** `GIFT-SPEC-M33-ADR-PART3`
**Status:** Architecture-Frozen (Milestones 1–32 Reconciled SSOT)
**Scope:** Architectural judgments, rejected alternatives, exact failure modes, formal invariants, and practical consequences governing Gift v1.0's 3-Zone stratification, 6-Layer ownership model, MVS-2A memory calculus, Mode 3 information-flow security and constant-time boundaries, uniform 5-argument `core_m0` ABI family, exact fixed-point arithmetic and currency safety, `gift-vm` (`GFVM1`) 4-role bytecode engine, Rust-0 compilation and packaging pipeline, and Salsa 2022 incremental compilation engine.
**Audience:** Language designers, compiler/runtime engineers, formal verification auditors, and systems architects.

---

## Executive Navigation Matrix

| ADR ID | Title | Primary Milestones | Core Architectural Lock |
| :--- | :--- | :--- | :--- |
| **ADR-021** | 3-Zone Stratification & 6-Layer Ownership | M15–M16, M22, M23, M27, M29 | Strict $Z_A <: Z_B <: Z_C$ subtyping + 6-Layer Single-Home Ownership (L0–L5) + 3-crate physical quarantine |
| **ADR-022** | MVS-2A Ownership, `CowArc`, Call-Site `var`, & Disjoint Indexing | M17–M18, M21–M22, M32 | Mutable Value Semantics + `CowArc` + mandatory call-site `var` + `split_at_mut` + `W-MEM-COW-QUADRATIC` (zero surface lifetimes, zero GC) |
| **ADR-023** | Mode 3 Security Seams & Constant-Time IR Boundary | M17, M22–M23, M25–M27 | Product lattice $\mathcal{C} \times \mathcal{I}$ (`Untrusted<T>`, `Verified<T>`, `StaleView<T>`, `Secret<T>` TINI) + IR CT rules + assembly crypto delegation |
| **ADR-024** | Uniform 5-Arg `core_m0` Double-Buffered ABI, SoA `BoundedMap`, & `in_place` Undo-Journal | M20–M21, M23–M27, M29 | 5-arg `step` / `step_slice` / `step_in_place` (`StepCtx` 32B, `CoreErr` 24B, `StepDecision <= 64B`), zero-`unsafe` SoA `BoundedMap`, `<1µs` HFT Undo-Journal |
| **ADR-025** | Exact `Decimal<S>` (`i128`/`I256`) & Currency-Safe `Money<C: Currency>` | M20, M22, M24, M32 | `i128` scaled $0 \le S \le 18$, `I256` single-rounding, Hamilton residual conservation, zero-cost phantom `Money<C: Currency>` (IEEE 754 banned in Zone A) |
| **ADR-026** | `gift-vm` (`GFVM1`) Unified 4-Role Bytecode Engine | M24–M27, M32 | 16B register ISA, zero-drift `gift-core-axioms::kernels`, weighted fuel + static `WCF_upper`, `SafeBumpSlab` across 4 roles (`<=50ms` dev, `std.plugin`, `P3.75` `const`, Path C DDC) |
| **ADR-027** | Compile-to-Rust-0, Effect-Pruned Host, 2-Step Direct `rustc`, & Lazy Packs | M21, M24, M26–M27 | 18–25 MB base binary + 3 SHA-256 lazy packs, zero-proc-macro effect-pruned host, 2-step direct `rustc` bypass, boring Rust-0 emission (`rust-toolchain = "1.90.0"`) |
| **ADR-028** | Salsa 2022 Incremental Engine, 4-Hash `GFI1 v2` Early Cutoff, & `ModuleSlot` | M21–M23, M27–M28 | Tracked Salsa 2022 query DAG, 4-hash span-erased `GFI1 v2` interface firewall, monotonic per-path `ModuleSlot`, out-of-Salsa `CausalGraph` & `SmtWorkerPool` |

---

## ADR-021: 3-Zone Stratification (Zone A `core_m0` / Zone B `dist_m2` / Zone C `host_rt`) & 6-Layer Ownership vs. Flat General-Purpose Semantics

**Status:** Locked (M15–M16; hardened M22–M23, M27, M29)

### 1. Context
High-stakes stateful backends (payment ledgers, billing engines, escrow workflows, matching engines, and write-capable AI agents) simultaneously require three mutually antagonistic properties:
1. **Mathematical verifiability, determinism, and zero-allocation predictability** in the core domain state transitions (invariants, financial conservation, zero panic, replayable under Deterministic Simulation Testing).
2. **Crash-safe durable distributed orchestration** across databases, retries, outbox delivery, timers, and compensating sagas without forcing domain engineers to hand-write coroutine state machines.
3. **Pragmatic integration with real-world impure I/O ecosystems** (`sqlx`, `axum`, `reqwest`, `aws-lc-rs`, `rdkafka`, `tantivy`, C/Rust FFI) without letting foreign crate panics, `unsafe` blocks, ambient clocks, or non-deterministic hash maps silently poison the verified domain core.

A single flat language semantics forces an impossible compromise: either restrict the entire language until it cannot talk to Postgres or HTTP, or allow unrestricted I/O, heap allocation, panics, and `unsafe` everywhere—destroying formal proof decidability and deterministic simulation.

### 2. Considered Options
- **Option A (Locked): 3-Zone Stratification ($Z_A <: Z_B <: Z_C$) + Strict 6-Layer Single-Home Ownership (L0–L5)** with physical Cargo crate isolation (`core_m0`, `dist_m2`, `app_host`) and independent Wall 2 (`gift-verifier`) enforcement.
- **Option B (Rejected): Flat General-Purpose Semantics** (Rust / Go / Java / TypeScript model where any function may allocate, panic, read system clocks, call FFI, or perform I/O).
- **Option C (Rejected): Two-Language Split (DSL + Host Language)** (e.g., TLA+/Dafny/SQL-procedures for core logic + separate Go/Rust/Java service glue).
- **Option D (Rejected): Purely Effect-Annotated Flat Crate** (algebraic effects without physical zone ceilings or crate-graph quarantine).

### 3. Rejected Alternatives & Exact Failure Modes
- **Why Option B (Flat General-Purpose Semantics) Fails:**
  1. *Undecidable Verification Contamination:* Allowing unbounded loops, arbitrary heap allocation, `HashMap` randomized iteration, `SystemTime::now()`, or `unsafe` pointers inside domain transitions collapses SMT verification into undecidable heap/pointer logic (`QF_ALIA`/separation logic with arbitrary aliasing) and breaks total termination.
  2. *Transitive Supply-Chain & Panic Poisoning:* A single transitive `-sys` crate, `build.rs` script, proc-macro, or third-party `unwrap()` panic anywhere in the dependency graph can corrupt an in-flight `Db.Tx` or leak `Secret<T>` into panic backtraces.
  3. *DST Non-Determinism:* Ambient wall-clock reads, OS thread scheduling, and `RandomState` hashing make bit-for-bit deterministic replay (`gift replay`) impossible to guarantee statically.
- **Why Option C (Two-Language Split) Fails:**
  1. *Spec-to-Code Drift (Law #2):* Maintaining a formal model in TLA+/Alloy/Dafny and hand-translating it into Rust/Go guarantees semantic divergence within weeks of production iteration.
  2. *Duplicate Data Models & Serialization Tax:* Every schema evolution requires synchronized edits across two type systems, breaking compiler-checked exhaustiveness and cross-boundary taint tracking.
- **Why Option D (Purely Effect-Annotated Flat Crate) Fails:**
  1. *Zero Physical TCB Containment:* Without physical crate separation (`#![no_std]` + `#![forbid(unsafe_code)]` on `core_m0` and `dist_m2`), an FFI shim or `tokio`/`sqlx` dependency shares the same compilation unit as the verified core. Wall 2 cannot audit the core without auditing 300+ async/networking crates.
  2. *Compile-Time Explosion:* Editing a single Zone A invariant would force recompilation/re-linking of heavy Zone C async dependencies unless physically separated (see ADR-027).

### 4. Locked Decision

#### A. The 3-Zone Hierarchy ($Z_A <: Z_B <: Z_C$)
Every definition in Gift carries a statically checked zone floor with strict upward-only subtyping ($Z_A <: Z_B <: Z_C$): lower zones may be called by higher zones, while calling a higher zone from a lower zone is a hard compile error (`E-ZON-FFI-IN-ZONE-A`, `E-ZON-FFI-IN-ZONE-B`, `E-ZON-UNBOUNDED-CAP`).

| Property | Zone A (`core_m0`) | Zone B (`dist_m2`) | Zone C (`app_host`) |
| :--- | :--- | :--- | :--- |
| **Role** | Pure, total, deterministic domain core (`design` state transitions, invariants, `@conservation`) | Durable distributed orchestration (`PersistedCps<S>`, `Db.Tx`, `E2.Outbox`, `EventInbox`, Sagas, CALM/MPST) | Impure I/O adapters, FFI, Rust crate interop, HTTP/SQL/Kafka/HSM drivers |
| **Rust Crate Attributes** | `#![no_std]`, `#![forbid(unsafe_code)]` | `#![forbid(unsafe_code)]` (`std` data only; zero async runtime) | `panic = "unwind"` (`E-TCB-PANIC-ABORT-HOST`), `gift_host_firewall` |
| **Allowed Crate Deps** | `{gift-core-axioms}` ONLY | `{core_m0, gift-core-axioms, gift-runtime-traits}` ONLY (zero `tokio`/`sqlx`/`hyper`/`reqwest`/`libc`) | Effect-pruned wheel-first adapters (`sqlx`, `axum`, `reqwest`, `aws-lc-rs`, `jiff`, `tantivy`, `rdkafka`, `open-feature`) |
| **Heap Allocation** | Strictly forbidden (`BoundedMap`/`BoundedSet`/`BoundedVec`/`Str<N>`) | Allowed (`Vec`, `BTreeMap`, `String`, `CowArc`, `PersistedCps<S>`) | Unrestricted (bounded by runtime quotas & `CasRef` spillover) |
| **Termination & Verification** | Total terminating DAG (`M0-ANF`, `BoundedFold`), SMT-verified (`GFC1 v2`) + Wall 2 audited | Bounded checkpoints (`max_cps_checkpoints`), Tier 2 DST deterministic replay | Panic-contained (`catch_unwind` + `QuarantineGuard`), mandatory `Untrusted<T>` ingress taint |
| **Time & Randomness** | Pure `&StepCtx` coeffect (`LogicalMono`, `WallTime`) ONLY; zero `Clock` effect | Deterministic `SimClock` / `CLOCK_BOOTTIME` `DurableDeadline` via `HostCall` yield | Real OS clocks (`CLOCK_BOOTTIME`, pinned `TzDb`), hardware RNG |

#### B. Strict 6-Layer Single-Home Ownership Map (L0–L5)
Every technical concern in Gift owns **exactly one canonical home** across six layers, eliminating leaky abstractions and duplicate responsibility:

| Layer | Name & Crates | Owned Responsibilities | User Authorship |
| :--- | :--- | :--- | :--- |
| **L0** | **Pure Gift Surface** (`gift-syntax`, `.gift`) | 7 irreducible top-level constructs (`use, type, effect, fn, handle, spec, design`), exact 30 global keywords, Zero-`@` intent syntax, MVS-2A `let`/`var`, `-> T ! E`, `with`/`parallel`/`race`, unified `spec`. | **YES** (primary authoring surface) |
| **L1** | **Compiler Automatic Inference** (`gift-ir`, `gift-check`, `gift-memir`, `gift-verify`) | Bidirectional type/effect inference (Remy/Leijen scoped rows), MVS-2A borrow/ownership lowering, taint & IFC checking, `P2.5` typestate graph check, `P3.5` `RelPlan` quotation, `P3.75` `const` eval, Tier 1/2/3 SMT & `MARCO` MUS discharge. | **NEVER** (fully automatic; optional `spec` / `gift.toml` bounds) |
| **L2** | **Frozen Standard Library & Effect Profiles** (`std.*`, 30 modules) | Pure library APIs (`std.core`, `std.money`, `std.time`, `std.db`, `std.http`, `std.events`, `std.auth`, `std.stream`, `std.reconcile`, `std.ai`, `std.plugin`, etc.). Not compiler magic or keywords. | **OPT-IN** (imports & calls) |
| **L3** | **Generated Rust-0 Code** (`gift-codegen-rust` -> `core_m0`/`dist_m2`/`app_host`) | `#![no_std]` `M0-ANF` `core_m0`, private-sealed `OneShotLease`, checked arithmetic, MVS-2A `&T`/`&mut T`/`split_at_mut`, flat `loop { match __bb }` `PersistedCps<S>` trampolines, `gift_host_firewall` shims, sidecar `GFTSPAN2`. | **NEVER** (read-only auditable output) |
| **L4** | **Swappable Host Drivers** (`gift-runtime` + pluggable adapters) | Impure execution shells: `SqlxAdapter`, `HyperServerAdapter`, `ReqwestAdapter`, Tokio / Embassy / WASI / LMAX Disruptor SPSC drivers, durable WAL outbox + `FencingToken` minter, Tier 2 DST `SimRuntime`. | **OPT-IN** (wiring/config; `host_rust` escape hatch) |
| **L5** | **Independent Wall 2 Verifier** (`gift-verifier`) | Zero-trust post-codegen audit of emitted Rust crates & `GFC1 v2` proofs. `#![forbid(unsafe_code)]`, closed `{syn, sha2}` dependency quarantine, zero solver/I/O/nondeterminism, deterministic polynomial checking, 100% red-team rejection. | **NEVER** (autonomous TCB gate) |

#### C. Zero-Contamination & Panic-Containment Boundary
- **Boundary Type Grammar ($\mathcal{T}_{\text{Boundary}}$):** Only owned, lifetime-free, `'static` Gift values, `Untrusted<T>`, `Verified<T>`/`PolicyVerified<T>`, `Safe<Sink>`, outbound-only `Secret<T>`, `CasRef`, and opaque affine handle tokens (`TxToken`, `ConnId`, `StreamId`) may cross Zone C $\leftrightarrow$ Zone B. Raw Rust lifetimes, `*const`/`*mut`, `tokio::*`, `impl Future`, and `dyn Error` are statically rejected (`E-TYP-HOST-LEAK`).
- **Data-Only Yield Seam:** Yielding effects (`Db`, `Http`, `Net`, `Durable`) suspend `PersistedCps<S>` and emit serializable `HostCall` descriptors to Zone C, returning `HostOutcome<T, EErr> = Result<Untrusted<T>, HostFailure<EErr>>`.
- **Panic Firewall (`gift_host_firewall`):** Every Zone C $\to$ Zone B adapter entrypoint wraps sync calls in `std::panic::catch_unwind(AssertUnwindSafe(...))` and async calls in `FutureExt::catch_unwind` / `tokio::spawn` `JoinError` capture, translating panics into `Err(HostFailure::Panic(HostPanicErr { adapter_id, op_id, span_id, panic_kind }))`. `QuarantineGuard<R>` atomically rolls back poisoned `Db.Tx` handles and closes tainted connections; a custom panic hook strips dynamic strings so `Secret<T>` never leaks on unwind.

### 5. Formal & Practical Consequences
- **Formal:**
  - *Zone Isolation Theorem (M22 Track 1):* Zone A (`core_m0`) is provably total, deterministic, zero-`alloc`, and `0 LOC unsafe`.
  - *Zero Contamination & DST Determinism Theorem (M23 Track 9):* Swapping Zone C `app_host` for Tier 2 DST `SimRuntime` makes 100% of Zone A + Zone B bit-for-bit replay-deterministic—including deterministic `HostPanicErr` fault injection via the 8-operator fault algebra.
  - *Closed Wall 2 TCB:* Wall 2 audits `core_m0` and `dist_m2` plus the `Cargo.lock` transitive closure (forbidding `-sys`, proc-macros, and `build.rs` in Zones A/B) without ever needing to trust Zone C frameworks.
- **Practical:**
  - Domain engineers write idiomatic business logic in L0 without touching Rust lifetimes, `tokio`, or `unsafe`.
  - Third-party Gift packages default to `allow_zone_a = false, allow_ffi = false` in `gift.toml`, enforcing supply-chain effect-budget monotonicity (`E-SEC-DEP-EFFECT-ESCALATION`).
  - Trade-off: Gift explicitly refuses OS kernels, AAA games, ML training loops, and browser DOM frameworks (hard-cut in M24 Track 9/10) to keep the 3-Zone contract airtight for high-stakes stateful backends.

### 6. Cross-References
- **ADR-022** (MVS-2A ownership within Zones A/B/C), **ADR-023** (Mode 3 security seams across Zone C $\to$ A/B), **ADR-024** (Zone A `core_m0` 5-arg ABI), **ADR-027** (Effect-pruned Zone C host & empty-crate elision).
- Master Spec: `03_FORMAL_THEORY_3ZONE_MVS2A.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md`.

---

## ADR-022: MVS-2A (Mutable Value Semantics + `CowArc` + Call-Site `var` + `split_at_mut` Disjoint Indexing + `W-MEM-COW-QUADRATIC`) vs. Rust Lifetimes vs. Tracing GC

**Status:** Locked (M17–M18; formally proven M21–M22; hardened by Matsakis/Lattner panel M32)

### 1. Context
Gift targets Rust as its native compilation backend (ADR-027) and requires deterministic memory reclamation, zero stop-the-world GC pauses, `#![no_std]` zero-`alloc` execution in Zone A, and zero `rustc` borrow-checker error leakage to Gift programmers. At the same time, Gift must achieve high human readability and >95% LLM `pass@1` authoring accuracy without exposing lifetime parameters (`'a`), variance annotations, or fighting Rust's NLL/Polonius borrow checker.

### 2. Considered Options
- **Option A (Locked): MVS-2A (Mutable Value Semantics, 2nd Generation with Affine Leases)** — value-first semantics (`let`/`var`), mandatory call-site `var`, compiler-inferred `Pass 4.1–4.5` (`L1-MemIR`) lowering to `&T`/`&mut T`/last-use moves/`CowArc`/safe `split_at_mut`, plus `W-MEM-COW-QUADRATIC` loop-cliff diagnostics.
- **Option B (Rejected): Surface Rust Lifetimes & Borrow Checker (`&'a T`, `&'a mut T`, `Pin`, `RefCell`)**.
- **Option C (Rejected): Tracing Garbage Collector (Go / JVM / OCaml mark-and-sweep or generational GC)**.
- **Option D (Rejected): Purely Immutable Functional Value Semantics (Clojure / Erlang / Haskell persistent HAMTs everywhere)** or **Implicit SCC `SlotMap` (`Pass 4.5`)**.

### 3. Rejected Alternatives & Exact Failure Modes
- **Why Option B (Surface Rust Lifetimes) Fails:**
  1. *Cognitive & LLM Authoring Cliff:* Lifetime parameters (`'a: 'b`), HRTBs (`for<'a>`), variance, and self-referential `Pin<&mut Self>` structs severely degrade both business-logic readability and LLM `pass@1` rates while adding zero domain-modeling expressiveness for stateful backends.
  2. *Leaky Lowering & Polonius Dependency:* Exposing arbitrary borrows across control-flow branches and `match` arms triggers Rust's notorious NLL/Polonius limitations (e.g., conditional return of a mutable borrow from a map lookup), forcing users to restructure valid code around compiler internals.
  3. *CPS Yield Incompatibility:* Rust references cannot be serialized into `PersistedCps<S>` (`GSP2`) database checkpoints across crashes and process restarts.
- **Why Option C (Tracing GC) Fails:**
  1. *Violates Zone A `#![no_std]` & Sub-Microsecond Latency:* A tracing GC requires a heap, write barriers, and stop-the-world/concurrent-marking pauses, making `#![no_std]` embedded targets, `<1µs` HFT `step_in_place` (ADR-024), and deterministic `gift-vm` `SafeBumpSlab` resets impossible.
  2. *Non-Deterministic Finalization:* GC nondeterminism breaks deterministic LIFO release of `OneShotLease`, `SyncPinLease`, `Db.Tx` guards, and `Secret<T>` zeroization-on-drop.
  3. *Runtime & TCB Bloat:* Embedding a GC runtime inside `core_m0` or `gift-vm` breaks the zero-`unsafe` `#![forbid(unsafe_code)]` guarantee.
- **Why Option D (Purely Persistent HAMTs / Implicit SCC `SlotMap`) Fails:**
  1. *Persistent HAMT Allocation Tax:* Structural sharing via heap-allocated trees cannot run in Zone A (`#![no_std]`, zero `alloc`) and adds pointer-chasing cache misses in tight loops.
  2. *Implicit SCC `SlotMap` (`Pass 4.5`, explicitly killed in M18):* Silently lowering recursive data types to hidden `SlotMap` indices broke structural `match` ergonomics and imposed indirection overhead on ordinary acyclic trees. Acyclic recursive `type` definitions therefore lower directly to `Box<T>` (in Zone B/C; banned in Zone A via `E-RECURSIVE-TYPE-REQUIRES-ALLOC`), while cyclic graphs use explicit `std.mem.Arena<T>` + `Key<T>`.

### 4. Locked Decision

#### A. Surface Semantics & Call-Site Visibility
- **Value-First Bindings (`D04`):** `let` declares an immutable value binding; `var` declares a locally rebindable / mutable value. There are **zero lifetime annotations (`'a`)**, zero `&`/`&mut` sigils, and zero `Pin` types in L0 Gift syntax.
- **Mandatory Call-Site `var` (M32 Lattner Lock):** Passing a mutable argument to a `var` parameter requires `var` at the call site (`push(var buf, item)`). Omitting it fails with `E-MVS-MISSING-CALLSITE-VAR` (with a `MachineApplicable` quick-fix), ensuring local mutation is always syntactically visible during code review.
- **Escape & Concurrency Seals (M32 Matsakis Lock):**
  - Stored/escaping closures capturing `var` bindings are statically rejected (`E-MVS-VAR-ESCAPE`).
  - `parallel` blocks enforce disjoint mutable environments $\Gamma_1 \bowtie \Gamma_2$ (`E-MVS-PARALLEL-VAR-RACE`).
  - Borrowed state may never cross a `PersistedCps<S>` yield boundary; re-entrant `handle` clauses capturing `MutBorrow` are rejected at L1 unless tail-resumptive.

#### B. `gift-memir` (`L1-MemIR`, Pass 4.1–4.5) Formal Model & Lowering Transforms
`gift-memir` tracks abstract ownership state $\Delta_\ell = (\Gamma, \Omega_\ell, \Lambda_\ell, \mathcal{A}_\ell, \mathcal{D}_\ell)$ across the ownership lattice `CopyVal < Borrow < MutBorrow < Own` and enforces four invariants:
- **I1 (Aliasing XOR Mutability):** No live path may be simultaneously borrowed mutably and accessed via any aliasing path.
- **I2 (Ancestor/Descendant Freeze):** While a projection `p.f` is borrowed, neither ancestor `p` nor descendants `p.f.g` may be moved or mutably overwritten.
- **I3 (1-Shot Linear Leases & `!CPS` Pinning):** Linear capabilities (`OneShotLease<StepCap>`, `SyncPinLease`) are consumed exactly once; `SyncPinLease` freezes moves, Perceus reuse, and `CowArc::make_mut` and forbids any CPS yield, `timeout`, or `race` while live (async DMA/I/O uses owned `AsyncDmaLease<T>` transferred into L4 so `Drop` posts non-blocking cancellation and frees only on kernel/hardware CQE).
- **I4 (Deterministic LIFO Drop & Explicit `EndBorrow`):** Every value has a unique deterministic drop point; `EndBorrow` markers precede conflicting re-uses.

To guarantee **zero `rustc` borrow-checker leakage** (`E0382`/`E0499`/`E0502`/`E0597`) without requiring Polonius, `gift-memir` applies five proven lowering transforms ($\mathcal{T}_a$–$\mathcal{T}_e$, M21–M22):
1. **$\mathcal{T}_a$ (Value-First ANF Hoisting):** Hoists nested argument expressions before mutable receiver calls (e.g., `list.push(list.len())` becomes `let _t0 = list.len(); list.push(_t0);`), eliminating two-phase borrow failures.
2. **$\mathcal{T}_b$ (Two-Phase `DecisionTree` & Disjoint Projection Splitting):** Match decision trees test tags via read-only borrows in all non-leaf nodes and destructure atomically at `Leaf` nodes (preventing partial-move errors). Disjoint struct fields lower directly to `(&mut s.a, &mut s.b)`.
3. **$\mathcal{T}_c$ (`CowArc` Scoped `make_mut` & Polonius-Guard `Entry`):** Genuine non-lexical sharing in Zone B/C lowers to `CowArc<T>` (unshared values pay **zero** refcount overhead via Pass 4.3 Last-Use Move). `CowArc::make_mut` is block-scoped (`{ ... }`), and conditional map-lookup-and-return patterns lower via `Entry` APIs instead of NLL-hostile mutable re-borrows.
4. **$\mathcal{T}_d$ (Closure Capture Discipline):** Higher-order functions accept `&mut E` for `FnMut`; `FnOnce` inside loops is rejected at L1 (`E_FN_ONCE_IN_LOOP`).
5. **$\mathcal{T}_e$ (Unique SSA Non-Shadowing & Explicit Re-Borrow):** Codegen emits unique `_sN` SSA bindings with explicit `drop(_sN)` and `&mut *_sN` re-borrows.

#### C. Safe Disjoint Indexing (`split_at_mut`) & `W-MEM-COW-QUADRATIC` Protection
- **Disjoint Dynamic Indexing (M18 & M32 Matsakis Lock):**
  - Passing `var xs[i]` and `var xs[j]` on the same slice/vector checks disjointness (`i != j`) via `R6`-bounded `QF_LIA` SMT (or explicit runtime guard).
  - When proven disjoint, `gift-codegen-rust` lowers to safe `core::slice::split_at_mut` (`disjoint_pair_mut`, **zero `unsafe`** in `core_m0`), or copy-in/copy-out for small `<= 64B` `Copy` elements.
  - Unguarded aliasing fails at L1 with `E-MVS-ALIAS-INDEX` (never leaking a `rustc E0499` error).
- **Loop-Carried `CowArc` Protection (`W-MEM-COW-QUADRATIC`, upgraded from `W-MEM-001` in M32):**
  - *Pre-loop aliasing:* `L1-MemIR` hoists `CowArc::make_mut` outside the loop so the loop body executes on a proven-unique `&mut` with zero refcount checks per iteration.
  - *In-loop re-aliasing ($O(N^2)$ cliff, e.g., `history.push(acc); acc.push(x)`):* `L1-MemIR` detects when a loop both shares and mutates the same `CowArc` and emits `W-MEM-COW-QUADRATIC` (a **hard compile error** in `--strict`, Zone A, and `in_place` modes), naming the exact aliasing site and recommending an immutable view, `in_place`, or explicit `.clone()`.
- **Colorless Monomorphized `@no_alloc` (M18):** Allocation is modeled as a hidden `HeapAlloc` IR op checked over the transitive closure of the monomorphized call graph—no function coloring on generic/stdlib signatures (only `dyn Trait` / function pointers require an explicit bound).
- **Paged `Arena<T>` / `Key<T>` for Cycles:** Uses 64-slot paged chunks (`CowArc<Chunk<T, 64>>`) with `(gen: u32, ver: u32)` slot stamps; `arena.get(k) -> Option<view[T]>` is mandatory in Zone A (total, zero panic).

### 5. Formal & Practical Consequences
- **Formal:**
  - *MVS-2A Borrow-Check Preservation Theorem (M22 Track 2):* Every program accepted by `gift-memir` and transformed by $\mathcal{T}_a$–$\mathcal{T}_e$ is guaranteed to pass standard `rustc` NLL borrow checking without Polonius, with zero aliasing UB, `0 LOC unsafe` in `core_m0`, and lockstep operational equivalence.
- **Practical:**
  - Zero GC pauses and deterministic LIFO resource cleanup (`Db.Tx`, `OneShotLease`, `Secret<T>` zeroization).
  - Developers never debug `rustc` lifetime diagnostics on generated `_sN` or `CowArc` code; every ownership conflict produces a Gift-native diagnostic pointing to the exact L0 binding.
  - `LARGE_VAL_THRESHOLD = 128` bytes in `gift-memir` automatically passes large internal `core_m0` values by `&T` / `&mut T`, preventing accidental stack copies.

### 6. Cross-References
- **ADR-021** (3-Zone allocation ceilings), **ADR-024** (`core_m0` zero-`alloc` `Bounded*` and `in_place` mode), **ADR-026** (`gift-vm` `Move` / `ValueSlot::Moved` MVS enforcement), **ADR-027** (Rust-0 lowering).
- Master Spec: `02_PARETO_DECISION_LEDGER_15.md` (D04), `03_FORMAL_THEORY_3ZONE_MVS2A.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #3, #5).

---

## ADR-023: Mode 3 Security Seams (`Untrusted<T>`, `Verified<T>`, `StaleView<T>`, `Secret<T>` TINI) & Constant-Time IR Boundary vs. Assembly Crypto Delegation

**Status:** Locked (M17, M22–M23, M25–M27, M32)

### 1. Context
Production financial and multi-tenant services fail catastrophically along four security axes:
1. **Injection & Unvalidated Ingress:** Raw HTTP payloads, SQL rows, AI agent proposals, or plugin outputs reaching sensitive sinks (`Db`, `Http`, `Core` state transitions) without validation.
2. **Stale-Read Decision Corruption:** Cached or asynchronously replicated OLAP/materialized-view reads (`std.cache`, DuckDB/Parquet, async DBSP views) silently driving authoritative state mutations or money transfers.
3. **Secret Leakage:** API keys, signing keys, PII, or passwords leaking into logs, metrics, `Debug` strings, panic payloads, serialized `PersistedCps<S>` snapshots, or `std.reflect` comptime metadata.
4. **Timing & Cache Side Channels:** Secret-dependent branches, table lookups, or variable-time arithmetic leaking cryptographic key material—compounded by the fact that LLVM optimization passes can reintroduce secret-dependent branches even when source code looks branchless.

### 2. Considered Options
- **Option A (Locked): Mode 3 Product Security Lattice ($\mathcal{C} \times \mathcal{I}$) + Sealed Type Wrappers (`Untrusted<T>`, `Verified<T>`, `StaleView<T>`, `Secret<T>`) + Constant-Time IR Boundary + Assembly-Audited Native Crypto Delegation**.
- **Option B (Rejected): Runtime-Only Validation & Linter Heuristics** (conventional middleware sanitization + regex log scrubbers).
- **Option C (Rejected): Pure-Gift Cryptographic Primitives Compiled Through LLVM** (claiming end-to-end machine-code constant-time guarantees from Gift source alone).
- **Option D (Rejected): Separate Ad-Hoc Wrapper Types per Subsystem** (e.g., `StaleCache<T>` vs `StaleOlap<T>` vs `TaintedHttp<T>`).

### 3. Rejected Alternatives & Exact Failure Modes
- **Why Option B (Runtime-Only Validation & Log Scrubbers) Fails:**
  1. *Bypassable by Refactoring:* Moving a helper call above a middleware check or adding a new code path silently drops validation without any compiler error.
  2. *Incomplete Log/Panic Scrubbing:* Regex scrubbers miss structured fields, panic backtraces, metric labels, and serialized workflow checkpoints (`GSP2`).
- **Why Option C (Pure-Gift Crypto via LLVM) Fails:**
  1. *LLVM Secret-Branch Reintroduction (Fundamental Compiler Boundary, M25 Track 8):* Even when source code and IR use branchless masks, LLVM's `SelectToBranch`, `SimplifyCFG`, and target-specific instruction selection routinely convert constant-time `select` operations back into conditional jumps (`cmov` $\to$ `jne`) on x86/ARM.
  2. *Microarchitectural Side Channels:* Speculative execution (Spectre/Meltdown), cache-bank conflicts, and variable-latency hardware multipliers cannot be eliminated purely by high-level language semantics.
  3. *False Security Claims:* Claiming native constant-time crypto without assembly verification violates Gift's core honesty principle (Law #4).
- **Why Option D (Ad-Hoc Per-Subsystem Wrappers) Fails:**
  1. *Naming & Composability Drift (resolved in M27 Erratum NC-02):* Early drafts split `StaleCache<T>` and `StaleView<T>`, forcing redundant unwrapping and inconsistent staleness propagation across `std.cache`, `std.analytics`, and DBSP views.

### 4. Locked Decision

#### A. Mode 3 Dual Security Lattice ($\mathcal{C} \times \mathcal{I}$)
Gift models Confidentiality ($\mathcal{C}$: `Public ⊑ Secret`) and Integrity ($\mathcal{I}$: `Trusted ⊑ Untrusted`, plus staleness bit `pc_stale`) as a single product lattice:
$$\ell_1 \le_{\text{flow}} \ell_2 \iff (c_1 \sqsubseteq_C c_2) \land (\iota_2 \sqsubseteq_I \iota_1)$$

#### B. The Four Canonical Security Seams
1. **`Untrusted<T>` $\to$ `Verified<T>` (and `PolicyVerified<T>` / `Safe<Sink>`):**
   - *Theorem 1 (Mandatory Ingress Taint, M23 Track 9):* Every non-unit, non-handle data leaf returned from any Zone C adapter (HTTP, SQL, Kafka, `std.plugin`, `std.ai` `Untrusted<AgentProposal>`, FFI) outside the closed Wall-2-audited exemption set $\mathcal{P}_{\text{axiom}}$ (`gift-core-axioms` + pure `std.core`) MUST be wrapped in `Untrusted<T>` (`E-TYP-UNTRUSTED-BYPASS`).
   - *Sealed Minting:* `Verified<T>`, `PolicyVerified<T>`, and `Safe<Sink>` constructors are `pub(crate)` sealed inside `gift-core-axioms`, forcing every untrusted value through a `TaintGate` witness check (including `when` predicates, sink-specific Unicode 16.0.0 NFKC/UTS #39/UTS #46 normalization with a 30-combining-mark bomb limit, and full-match anchored linear-time `StaticDfa` regexes).
   - *Transparent Read-Projection:* Projecting fields from `Verified<T>` preserves interior `Untrusted` tags on unvalidated nested fields (sticky integrity meet $\sqcap_I$).
2. **`StaleView<T, M = ()>` (Unified in NC-02):**
   - Unifies all non-authoritative reads (`pub type StaleCache<T> = StaleView<T, CacheMeta>`, DuckDB/Parquet `StaleView<Untrusted<T>>`, async DBSP `@materialized_view`).
   - *Outward Projection & 1-Bit `pc_stale` Redline Ban:* Any expression derived from a `StaleView<T, M>` propagates `StaleView` outward and sets the 1-bit `pc_stale` taint flag, statically forbidding `StaleView` values from controlling Zone A state mutations or `Db.Tx` writes without an explicit authoritative re-read or audited conversion.
3. **`Secret<T>` & Termination-Insensitive Non-Interference (TINI):**
   - *Structural Bans:* `Secret<T>` statically forbids `Display`, `Codec`, `ObsSafe` (`E-OBS-SECRET-LEAK`), `Persist` (cannot enter `GSP2` snapshots), `std.reflect` (`E-IFC-SECRET-LEAK`), and auto-derived `Debug`/`Eq`/`Ord` (custom `Debug` prints `"[REDACTED]"`).
   - *Zeroization & Panic Safety:* `Secret<T>` implements `ZeroizeOnDrop`; the Zone C panic hook strips dynamic panic strings so unwinding never exposes secret bytes.
   - *Explicit Audited Declassification:* Outbound wire exposure (e.g., `ReqwestAdapter` auth headers) requires an explicit, audit-bounded declassification seam (`@declassify` / `SecretSink`) that zeroizes the wire buffer immediately after transmission.
   - *Bi-Temporal & GDPR Crypto-Shredding (`std.audit` / `GFENV1`):* PII uses `SealedPii` 3-layer envelope encryption keyed per `(subject_id, retention_class)` so destroying `SubjectDEK` achieves $O(1)$ GDPR erasure (`GFSHRED1`) while preserving `BLAKE3` audit hash chains and `GFCAS2` Merkle roots.

#### C. Constant-Time IR Boundary vs. Assembly Crypto Delegation
- **What Gift Enforces at Source & IR Level (M25 Track 8):**
  - `E-SEC-SECRET-BRANCH`: Forbids branching (`if`, `match`, `while`, `&&`, `||`) on conditions tainted by `Secret<T>`.
  - `E-SEC-SECRET-INDEX`: Forbids indexing arrays, slices, or `BoundedMap` with `Secret<T>`-tainted indices (preventing cache-timing lookups).
  - `E-SEC-VAR-TIME-OP`: Forbids variable-time hardware operations (e.g., integer division/remainder) on `Secret<T>`.
  - `std.crypto.ct::CtChoice`: Provides constant-time conditional selection and byte comparison (`ct_eq`) over `Secret<T>` in application logic.
- **Hard Architectural Boundary — Assembly Crypto Delegation:**
  - Because LLVM cannot guarantee machine-code constant-time preservation, **all raw cryptographic primitives are strictly delegated to assembly-audited native libraries** (`aws-lc-rs`, `ring`, `blake3`, or formally verified Jasmin/Fiat-Crypto artifacts) in Zone C / verified runtime facades.
  - Machine-code CT compliance is verified externally in CI via **`BINSEC/Rel`** (`cargo-checkct`) and statistical timing verification (**`dudect-bencher`**) (M26 Track 9).
  - Dolev-Yao cryptographic protocol proofs (e.g., TLS/Noise handshake secrecy) remain explicitly outside Gift's scope (domain of ProVerif/Tamarin).

### 5. Formal & Practical Consequences
- **Formal:**
  - *Taint Integrity Theorem (M22 Track 7):* Every data flow from a Zone C ingress source to a privileged sink carries a Wall-2-verified `TaintGate` witness.
  - *TINI Theorem (M22 Track 7):* Two runs differing only in `Secret<T>` inputs produce bit-identical public outputs, logs, metrics, `CoreErr` payloads, and `PersistedCps<S>` snapshots (modulo explicit audited declassification).
- **Practical:**
  - Eliminates entire classes of SQLi, SSRF (`Safe<HttpUrl>`), prompt-injection-to-money-transfer (`Untrusted<AgentProposal>`), stale-cache double-spends, and secret-in-log incidents at compile time.
  - Keeps Gift honest about hardware/LLVM limits: developers get strong compile-time secret hygiene in business logic without being misled into rolling custom AES/Ed25519 in Gift.

### 6. Cross-References
- **ADR-021** (Zone C `gift_host_firewall` & panic hook), **ADR-026** (`std.plugin` outputs sealed in `Untrusted<T>` & `SafeBumpSlab` zeroize-on-tenant-switch), **ADR-027** (Pinned `aws-lc-rs` + `rustls` distroless builds).
- Master Spec: `03_FORMAL_THEORY_3ZONE_MVS2A.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #4), `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (NC-02).

---

## ADR-024: Uniform 5-Arg `core_m0` Double-Buffered `step()` ABI + SoA `BoundedMap` + `in_place` Undo-Journal (`<1µs` HFT)

**Status:** Locked (M20–M21; SoA upgrade M23; 5-arg `StepCtx` & `step_slice` M24; `step_in_place` M25; unified M27; Zero-`@` config M29)

### 1. Context
In early milestones (M19–M20), `core_m0` faced four severe implementation-landing contradictions discovered during the Milestone 21 and Milestone 24–25 stress tests:
1. **Zero-`alloc` vs. Collections:** `core_m0` is `#![no_std]` with zero heap allocation, yet real domain `State` requires `Map`, `Set`, `List`, and `Text`.
2. **Large-`State` Stack Overflow & `Reject` `memcpy`:** Returning `Result<(State, Outbox), Err>` by value on a 16–64 KB `State` blows 128 KB musl thread stacks in debug mode (`-O0`) and copies kilobytes even when a guard rejects an event.
3. **Zone A Time Paradox (M24 Track 2):** Zone A forbids ambient `Clock` effects, yet domain rules legitimately need timestamps and monotonic sequence numbers (`expires_at`, `paid_at`).
4. **Two Scale Extremes:** (a) Million-account ledgers cannot fit inside a single 64 KB `State` (`@sharded` / `step_slice`), and (b) HFT order-matching engines (`<1µs` p99, 2M–5M ops/s/core) cannot afford even a sparse 16 KB `clone_from` (~0.8–2.5 µs, 512x write amplification for a 32B order update).

### 2. Considered Options
- **Option A (Locked): Uniform 5-Argument `core_m0` Canonical ABI Family (`step`, `step_slice`, `step_in_place`)** with 32B `StepCtx`, 24B `CoreErr`, `<=64B` `StepDecision`, zero-`unsafe` SoA `BoundedMap` with sparse `clone_from`, and opt-in `step_in_place` structural Undo-Journal.
- **Option B (Rejected): Value-Return Functional ABI (`fn step(State, Event) -> Result<(State, Outbox), Err>`)**.
- **Option C (Rejected): Heap-Allocated `alloc::collections::BTreeMap` Inside `core_m0`**.
- **Option D (Rejected): `unsafe` Pointer-Cast In-Place Mutation or Per-Mode Ad-Hoc Arity (4-arg vs 5-arg vs 6-arg)**.

### 3. Rejected Alternatives & Exact Failure Modes
- **Why Option B (Value-Return ABI) Fails:**
  1. *Debug-Mode Stack Overflow:* Without NRVO in `-O0` (or on 128 KB musl / Cortex-M embedded stacks), constructing and returning a 32–64 KB `State` allocates 2–3 stack copies simultaneously, crashing immediately with `SIGSEGV`.
  2. *Wasted `memcpy` on `Reject`:* Cloning `State` up front before guards run burns cache bandwidth on every rejected request.
- **Why Option C (`alloc` Inside `core_m0`) Fails:**
  1. *OOM Panic & Non-Determinism:* Global allocator calls can fail with abort/OOM, introduce allocator fragmentation jitter, and prevent static worst-case memory proofs for embedded `#![no_std]` and Wall 2 verification.
- **Why Option D (`unsafe` Mutation / Non-Uniform Arity) Fails:**
  1. *Breaks `#![forbid(unsafe_code)]` in `core_m0`:* Any `unsafe` inside `core_m0` expands the trusted computing base and breaks Wall 2's zero-`unsafe` soundness invariant.
  2. *ABI Drift (caught in M27 Erratum HC-01/HC-05):* Having 4-arg `step`, 5-arg `step_slice`, and 4-arg `step_in_place` fractured Wall 2 signature verification, `gift-vm` dispatch, and `GFTREC01` replay harnesses.

### 4. Locked Decision

#### A. Uniform 5-Argument `core_m0` Canonical ABI Family
All three `core_m0` execution modes share an identical 5-argument positional contract and identical tiny value types:
- **`StepCtx` (strictly 32B `#[repr(C)] Copy`):** `{ logical_mono: LogicalMono, wall_utc: WallTime, step_seq: u64, epoch: u64 }`. Solves the Zone A Time Paradox as a pure read-only coeffect (`StepClock`). `pinned_flags` stays in Zone B `CpsFrameHeader` (HC-01).
- **`CoreErr` (strictly 24B `#[repr(C)] Copy`, zero uninit padding, NC-03):** `{ code: ErrorCode(u32), span: SpanId(u32), ctx: [i64; 2] }`. Eliminates heap `Text` formatting and `core::fmt::Display` vtables in `core_m0`.
- **`StepDecision` (strictly `<= 64B` stack return):**
  `Commit { revoked: RevokedLease<StepCap>, outbox_len: u32 } | Park { revoked, wait_key: u64, outbox_len: u32 } | Reject { revoked, err: CoreErr }`.

The 3 canonical entrypoints:
1. **Default Double-Buffered (`step`):**
   `step(&State, &Event, &StepCtx, OneShotLease<StepCap>, &mut StepScratch<State, MAX_OUTBOX>) -> StepDecision`
   - *Stages 1–5 (Auth, Validation, Policy, Guards):* Strictly read-only over `&State` (**0 bytes copied on `Reject`**; atomic rollback is free because `state: &State` is immutable).
   - *Stage 6 (Mutation):* Runs sparse field-by-field `out.next_state.clone_from(state)` (skipping fully overwritten fields) and mutates `out.next_state` directly.
   - *Stage 7 (Post-Invariants & Revocation):* Verifies postconditions on `&out.next_state` and consumes `OneShotLease<StepCap>` into `RevokedLease<StepCap>`.
   - *Host Heap Ownership:* `app_host` owns `curr: Box<State>` and `next: Box<StepScratch>` initialized in-place via `Box::<MaybeUninit<State>>::new_uninit()` (keeping `core_m0` 100% `#![forbid(unsafe_code)]`) and swaps pointers (`mem::swap`) in $O(1)$ after atomic `Db.Tx` CAS.
2. **Sharded Working-Set (`step_slice`, M24 Track 3):**
   `step_slice(&WorkingSet<K, V, W>, &Event, &StepCtx, OneShotLease<StepCap>, &mut SliceScratch<K, V, W, DIRTY_WORDS, MAX_OUTBOX>) -> StepDecision`
   - `DIRTY_WORDS = W.div_ceil(64)` (Class 1 bitset law, replacing the old hardcoded `u32` cap in M26).
   - Paired with deterministic `ORDER BY entity_id ASC FOR UPDATE` (deadlock-free) and the Separation Logic Frame Rule, proving global conservation across 1M+ sharded rows in Tier 1 `<0.5ms` (and 50k-row parent-child `@inductive_agg` in $O(1)$).
3. **Sub-Microsecond HFT (`step_in_place`, M25 Track 6; configured via `gift.toml [design.<Name>] step_mode = "in_place", max_diffs = K` in M29):**
   `step_in_place(&mut State, &Event, &StepCtx, OneShotLease<StepCap>, &mut InPlaceScratch<UndoEntry, MAX_DIFFS, MAX_OUTBOX>) -> StepDecision`
   - Zero-journal embedded mode uses `InPlaceScratch<Infallible, 0, MAX_OUTBOX>` (HC-05), preserving the exact 5-arg ABI everywhere.
   - *Structural Inverse Undo-Journal (`<= 256B` per entry):* Compiler synthesizes a closed `State::UndoEntry` enum. Collection mutations log structural inverses (`MapInsertAt { idx }` / `MapRemoveAt { idx, k, v }`) in 1 entry instead of $O(N)$ shifted elements; `FixedSlab<T, N>` / tick-indexed arrays give $O(1)$ zero-shift orderbook levels.
   - *Latency:* `Commit` sets `journal.len = 0` (**~0.3 ns, 0 bytes copied**); `Reject` replays the journal in reverse in $O(k)$ (~10–50 ns). Total `step_in_place` latency is **~15–45 ns** (16 KB state) / **~25–80 ns** (64 KB state)—**50x–200x faster** than double-buffered `clone_from`.
   - *Verification & Wall 2:* Referenced `old(...)` scalars are hoisted into SSA locals before the first `&mut state` write (`@old_capture`); Wall 2 verifies `record-before-mutate` pairing, `rollback-on-reject` dominance, and `0x19 SlabUndoInv` bijective inverse axioms.
   - *LMAX Disruptor L4 Driver:* Paired with 3 pinned isolated cores and `#[repr(align(128))]` wait-free SPSC rings (`rtrb` wheel-first), achieving **~250–600 ns p99** and **2M–5M ops/s/core** (with type-explicit `DurableGroupCommit` vs `AsyncWal`/`ReplicatedRam`).

#### B. Zero-`unsafe` SoA `BoundedMap<K, V, N>` & Static Stack-Bound Proof
- **Structure-of-Arrays (SoA) Layout (M23 Track 5 & M26 Track 1):** Upgraded from AoS `[Option<(K, V)>; N]` to zero-`unsafe` SoA (`keys: [Option<K>; N]`, `vals: [Option<V>; N]`, `[const { None }; N]` init, `NonZeroU16` length/index niche auto-widening to `NonZeroU32` when `N > 65_534`). Dense `keys` array makes binary search **~2x faster** due to L1d cache-line packing.
- **Sparse In-Place `clone_from`:** Copies strictly `0..src.len` live slots directly into `self` and clears `src.len..old_len` to `None`, avoiding stack temporaries and $O(N)$ dead-slot copies.
- **Fallible Capacity:** `try_insert`/`try_push` returns `Result<_, CapacityError>` (zero `panic!`/`unwrap()`), lowering to `StepDecision::Reject` unless discharged by SMT.
- **Ground Axiom Schemas in `GFC1 v2`:** `0x10 OptExhaust` .. `0x19 SlabUndoInv` enable `<0.5ms` Tier 1 Farkas proofs over `BoundedMap`/`BoundedSet`/`BoundedVec` without introducing undecidable `QF_ALIA`.
- **Target-Derived Static Stack Bound:** Wall 2 runs conservative `-O0` DAG DP proving `stack_upper(entry) <= target.thread_stack_bytes / 4` (Class 1 law; e.g., `<= 16 KiB` for 128 KiB musl threads, `PTR=4` for Cortex-M embedded), while `max_state_bytes` (`65_536` default) is a Class 2 policy in `gift.toml [limits.core_m0]`.

### 5. Formal & Practical Consequences
- **Formal:**
  - `core_m0` remains 100% `#![no_std]` and `#![forbid(unsafe_code)]` across all three ABI modes (`step`, `step_slice`, `step_in_place`).
  - Wall 2 binds `old(state)` to `&State` (in `step`) or hoisted `@old_capture` SSA locals (in `step_in_place`) and `new(state)` to `out.next_state` / post-step `&State`, preserving identical `GFC1 v2` proof obligations.
- **Practical:**
  - One unified domain language scales seamlessly from embedded Cortex-M microcontrollers (`StaticDoubleBuf`, `PTR=4`), to 1M-account sharded Postgres ledgers (`step_slice`), to `<1µs` HFT matching engines (`step_in_place` + SPSC Disruptor).

### 6. Cross-References
- **ADR-021** (Zone A isolation), **ADR-022** (`LARGE_VAL_THRESHOLD = 128B`), **ADR-026** (Zero-drift `gift-core-axioms::kernels` SoA `BoundedMap` sharing).
- Master Spec: `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (NC-03, HC-01, HC-05), `APPENDIX_B_GIFT_TOML_LIMITS.toml`.

---

## ADR-025: `Decimal<S>` (`i128` + `I256` Single-Rounding + Hamilton Residual) & Currency-Safe `Money<C: Currency>` vs. IEEE 754 Floats

**Status:** Locked (M20, M22, M24; `Money<C: Currency>` locked by Stripe Principal panel M32)

### 1. Context
Financial ledgers, billing systems, tax engines, FX conversions, and multi-party fee splits are Gift's primary killer wedge (M24 Track 10). These domains require:
1. Exact base-10 representation (e.g., `0.10 + 0.20 == 0.30` bit-for-bit across x86_64, ARM64, Wasm, and `gift-vm`).
2. Exact conservation proofs (`sum(outputs) == input`) across proportional allocations and divisions without silent rounding drift or penny leakage.
3. Compile-time prevention of currency-mixing bugs (adding `USD` to `EUR`, or mis-scaling `JPY` scale 0 vs `USD` scale 2 vs `KWD` scale 3).

### 2. Considered Options
- **Option A (Locked): Fixed-Scale `Decimal<S>` (`i128`, $0 \le S \le 18$) with Exact `I256` Single-Rounding + Hamilton Largest-Remainder Residual Conservation + Zero-Cost Phantom `Money<C: Currency>` (`std.money`)**; IEEE 754 `F32`/`F64` banned in Zone A and permitted only in Zone B/C with deterministic `fp-contract=off` rules.
- **Option B (Rejected): IEEE 754 Binary Floating-Point (`f32`/`f64`) Everywhere**.
- **Option C (Rejected): Dynamic Arbitrary-Precision `BigDecimal` (Heap-Allocated `Vec<u32>` Mantissa + Dynamic Scale)**.
- **Option D (Rejected): Raw `Decimal<2>` Everywhere Without Currency Phantom Types**.

### 3. Rejected Alternatives & Exact Failure Modes
- **Why Option B (IEEE 754 Floats in Zone A) Fails:**
  1. *Base-2 Representation Error:* `0.1 + 0.2 != 0.3` breaks exact ledger equality and `spec` conservation invariants immediately.
  2. *Cross-Architecture & FMA Non-Determinism:* Hardware FMA (`fp-contract=fast`), x87 extended precision, FTZ/DAZ subnormal flags, and non-canonical NaN payloads break bit-for-bit cross-architecture DST replay and `GFCBOR1` canonical hashing.
  3. *SMT Intractability:* Bit-exact `QF_FP` floating-point SMT solving is orders of magnitude slower and less decidable than `QF_LIA`/`QF_NIA` integer arithmetic over scaled `i128`, bloating Wall 2 beyond polynomial checking.
- **Why Option C (Dynamic Heap `BigDecimal`) Fails:**
  1. *Violates Zone A Zero-`alloc`:* Heap-allocated limbs cannot exist in `#![no_std]` `core_m0`.
  2. *Dynamic Scale Mismatch & DoS:* Runtime scale normalization introduces runtime branches, hidden precision blowups (e.g., `1 / 3` or repeated multiplication), and OOM vectors in untrusted calculations.
- **Why Option D (Raw `Decimal<2>` Without Currency Types) Fails (M32 Stripe Principal Critique):**
  1. *Silent Currency Mixing:* `usd_balance + eur_amount` type-checks cleanly when both are `Decimal<2>`, causing real-world multi-million-dollar accounting bugs.
  2. *Scale Mismatch Across ISO 4217 Currencies:* Hardcoding scale `2` corrupts zero-decimal currencies (`JPY`, `KRW`, `S = 0`) and three-decimal currencies (`KWD`, `BHD`, `S = 3`).

### 4. Locked Decision

#### A. `Decimal<S>` Representation & Exact `I256` Single-Rounding Semantics
- **Storage:** Fixed-scale signed 128-bit integer (`i128`) scaled by $10^S$, where compile-time const scale satisfies $0 \le S \le 18$. (Compact `ScaledI64<S>` is available in `gift-core-axioms::kernels` for dense HFT/SIMD arrays.)
- **Surface Ergonomics:** Contextual decimal literals (`10.50`, no `d` suffix, M32 Track 1), checked-propagate infix operators (`+?`, `-?`, `*?`, `/?`, `%?`, D13), and auto-widening `ScaledI128` intermediates inside compound expressions with explicit boundary rounding (`.round_half_even()`, `.round_floor()`, `.round_trunc()`, `.round_ceil()`, M24 Track 8).
- **Exact `I256` Single-Rounding (`mul_quantize` / `div_quantize`, M22 Track 7):**
  - Intermediate products `a * b` (and scaled dividends `a * 10^S`) are computed in exact 256-bit signed integer arithmetic (`I256`, `[u64; 4]`) and quantized back to `i128` in a **single rounding step** (`Trunc`, `Floor`, `Ceil`, or `HalfEven`), completely eliminating double-rounding bias and intermediate overflow on valid final results.
  - Final overflow outside `i128::MIN..=i128::MAX` fails deterministically to `CoreErr` (checked uniformly across Zones A/B/C with exact SMT correspondence; `0x08 EuclidScale` in `GFC1 v2`).
- **Exact `@conservation` Residual Bounds & Hamilton Allocation (M22 Track 7):**
  - When splitting an amount $A$ across $n$ recipients with rounding mode $R$, the rounding residual $\rho = A - \sum_{i=1}^n q_i$ is formally bounded:
    - `Floor` / `Trunc`: $0 \le \rho \le n - 1$ (in minor units $10^{-S}$).
    - `HalfEven`: $|\rho| \le \lfloor n / 2 \rfloor$.
  - Conservation (`sum(allocations) == A`) is discharged with **zero penny drift** via either:
    1. Explicit residual routing to a designated `@residual_account` (rounding-dust sink), or
    2. Deterministic **Hamilton Largest-Remainder Allocation** (assigning the exact $|\rho|$ residual minor units to the top-$|\rho|$ remainders, with deterministic tie-breaking by sorted `Ord` key).

#### B. Currency-Safe `Money<C: Currency>` (`std.money`, M32 Track 10 #6)
- **Zero-Cost Phantom Wrapper:** `Money<C: Currency>` wraps `Decimal<C::SCALE>` with a zero-sized `PhantomData<C>` currency tag (`USD` with `SCALE = 2`, `JPY` with `SCALE = 0`, `KWD` with `SCALE = 3`, `BTC` with `SCALE = 8`, etc.).
- **Compile-Time Currency Isolation:** `Money<USD> +? Money<EUR>` is a static type error. Cross-currency conversion requires an explicit `FxQuote<C1, C2>` carrying a verified rate, rounding mode, and explicit residual accounting (preserving exact conservation across legs).
- **Dynamic Runtime Currencies (`TaggedMoney`):** When the currency code is only known at runtime (e.g., multi-currency webhook ingress), `std.money::TaggedMoney` enforces runtime currency equality guards returning `! CurrencyMismatch` before arithmetic.

#### C. IEEE 754 Floats (`F32` / `F64` / `std.simd`) Strictly Quarantined to Zones B/C
- `F32` and `F64` are **banned in Zone A (`core_m0`)**.
- In Zone B/C analytics, ML scoring, and `std.simd` (`SimdF64x4`, `SimdF32x8`), floats enforce deterministic bit-exact rules (M25 Track 6): `fp-contract=off` (no implicit FMA), fixed pairwise reduction trees `(v[0]+v[1])+(v[2]+v[3])`, IEEE-754-2019 `min`/`max` + canonical quiet NaN, standard subnormals (no FTZ/DAZ), and optional `0x0B IntervalCert` exact `BigRat` enclosure (`<= 1 ULP`) in `GFC1 v2`.

### 5. Formal & Practical Consequences
- **Formal:**
  - `Decimal<S>` maps 1-to-1 onto exact integer arithmetic (`QF_LIA` / `QF_NIA` + `0x06 Farkas` / `0x08 EuclidScale` / `0x0A PolyCone`), enabling `<5ms` Tier 1 conservation proofs and exact Wall 2 `I256` verification.
  - `Money<C: Currency>` has **0 bytes** of runtime overhead over `i128` while eliminating currency-mixing and ISO-scale bugs statically.
- **Practical:**
  - Identical bit-for-bit financial calculations across x86_64 servers, ARM64 laptops/Graviton, Wasm edge workers, and `gift-vm` (`ValueSlot::I128` / `ScaledI64`), guaranteeing `0` divergences in Stage 2 Shadow Mode (`1,000,000` requests) and `gift replay`.

### 6. Cross-References
- **ADR-024** (`core_m0` zero-`alloc` `State` & `CoreErr`), **ADR-026** (`gift-vm` `gift-core-axioms::kernels::scaled` zero-drift sharing).
- Master Spec: `02_PARETO_DECISION_LEDGER_15.md` (D13), `03_FORMAL_THEORY_3ZONE_MVS2A.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 1, Track 10 #6).

---

## ADR-026: `gift-vm` (`GFVM1` 16B Register ISA, Zero-Drift `gift-core-axioms::kernels`, Weighted Fuel, `SafeBumpSlab`) Serving 4 Roles

**Status:** Locked (M24–M25; ISA locked M27; Role 4 `P3.75` `const` added M32)

### 1. Context
Four seemingly separate requirements emerged across Milestones 24, 25, 27, and 32:
1. **Sub-50ms Local Dev & Test Loop (M24 Track 6):** Even with `mold`/`lld` and precompiled `.rlib`s, invoking `rustc` on every edit costs 150–650ms—too slow for interactive TDD and tight AI `gift check` + `gift test` loops.
2. **Hot-Reloadable Multi-Tenant Sandboxed Plugins (`std.plugin`, M25 Track 7):** SaaS/fintech platforms need to execute 100,000+ tenant-authored pricing/routing/risk rules per GB of RAM with `5–50µs` invocation latency, atomic hot-reload, strict fuel/memory isolation, and zero native-code RCE.
3. **Zero-`rustc` Path C Differential Oracle (Law #4 *Trusting Trust*, M26 Track 9):** Mitigating compiler miscompilation requires an independent execution backend that shares zero codegen/LLVM/Cranelift machinery with `rustc`.
4. **Macro-Free Air-Gapped Compile-Time Metaprogramming (`P3.75` `const` & `std.reflect`, M32 Track 5):** Supporting `const fn`, `const let`, `const if`, `const for`, and read-only `std.reflect` without Rust proc-macros (which allow arbitrary filesystem/network RCE during `cargo build`).

Building four separate interpreters or embedding Wasmtime/Lua/V8 would cause semantic drift, FFI marshaling overhead, and massive binary/TCB bloat.

### 2. Considered Options
- **Option A (Locked): Single Unified `#![forbid(unsafe_code)]` Register Bytecode VM (`gift-vm`, `GFVM1` 16B ISA)** sharing `gift-core-axioms::kernels` directly with AOT `rustc`, executing all 4 roles.
- **Option B (Rejected): Embed Wasmtime / Wasmer (`wasm32`) for Plugins & Dev Loop**.
- **Option C (Rejected): Tree-Walking AST Interpreter**.
- **Option D (Rejected): Separate Ad-Hoc Interpreters for Dev, Plugins, and `const` Eval**.

### 3. Rejected Alternatives & Exact Failure Modes
- **Why Option B (Embedded Wasmtime / Wasmer) Fails:**
  1. *Slow Compile-to-Wasm Dev Loop:* Generating Wasm via `rustc --target wasm32-wasip2` + Cranelift JIT takes seconds, failing the `<=50ms` `gift dev`/`gift test` target.
  2. *FFI Marshaling & Semantic Drift:* Crossing the Wasm linear-memory boundary requires serializing `BoundedMap`/`Decimal<S>`/`StaticDfa` on every call and re-implementing or duplicating `gift-core-axioms`, risking subtle rounding/UTF-8/error-code drift.
  3. *Memory Footprint & `unsafe` TCB:* Wasmtime relies heavily on `unsafe` JIT code generation and reserves multi-megabyte virtual memory guards per instance, failing the 100,000-rules/GB multi-tenant density target and adding ~15–25 MB of JIT machinery.
- **Why Option C (Tree-Walking AST Interpreter) Fails:**
  1. *Performance & Fuel Accounting:* Pointer-chasing AST traversal is 10x–30x slower than a flat register VM, making 100k-iteration DST tests and `5–50µs` plugins infeasible, and makes static worst-case fuel (`WCF_upper`) impossible to verify cleanly at load time.
- **Why Option D (Separate Interpreters) Fails:**
  1. *3x–4x Maintenance & Semantic Divergence:* Maintaining distinct evaluators for `const`, dev-mode, plugins, and DDC guarantees edge-case divergence on overflow, `BoundedFold`, or `Decimal<S>` rounding.

### 4. Locked Decision

#### A. Unified 4-Role Architecture
One `#![forbid(unsafe_code)]` engine (`gift-vm`, embedded inside the 18–25 MB `gift` binary) serves all four roles from the exact same `CirBody` IR:
1. **Role 1 (`<=50ms` Dev & Test Loop):** `gift run --dev` and `gift test`/`@dst` compile `P0..P4 CirBody -> gift-vm-compile -> VmEngine` in `<=50ms` (Linux/macOS; `<=80ms` Windows), bypassing `rustc` entirely.
2. **Role 2 (`std.plugin` Multi-Tenant Hot-Reload):** Compiles tenant `.gift` rules into signed `GFPLG1` wire bundles (64B LE header + sorted sections `META`, `TYPES`, `CONSTS`, `DFAS`, `IMPORTS`, `FUNCS`, `CODE`, `SWITCHES`, `FUEL_WCF`, optional `GFC1` + trailing 32B `BLAKE3("GIFT:GFPLG1:FILE:V1\0")`). Rules pass `gift-check` + Tier 1/2 `gift-verify` + Wall 2 (`allow_effects = []`) **before activation**, hot-reload atomically at step boundaries via `arc_swap::ArcSwap<CompiledModule>`, suspend non-blockingly on `YieldHostCall`, seal outputs in `Untrusted<T>`, and deliver `~5–50µs/call` at `100,000+ rules/GB`.
3. **Role 3 (Path C Zero-`rustc` DDC Differential Oracle):** Executes identical `(State_GFCBOR1, Event_GFCBOR1, HostReplies)` against Path A (`rustc`/LLVM) and Path B (`rustc_codegen_cranelift`), asserting bit-identical `next_state_cbor`, `StepDecision`, and `BLAKE3("GIFT:VM:TRACE:V1\0")` host-call traces.
4. **Role 4 (`P3.75` Air-Gapped `const` & `std.reflect` Evaluator, M32 Track 5):** Evaluates `const fn`/`const let`/`const if`/`const for` and read-only comptime `std.reflect` (`type_info<T>()`, `fields_of<T>()`, `variants_of<T>()`) under `with []` (zero I/O, zero RCE, fuel-bounded, `SafeBumpSlab`), enforcing `opaque type` (`E-REFLECT-OPAQUE-TYPE`), `Secret<T>` (`E-IFC-SECRET-LEAK`), and zero-RTTI (`E-REFLECT-RUNTIME-ESCAPE`), cached via `BLAKE3("GIFT:CONST:V1\0")` and completely erased before P6 SMT / P8 Wall 2 (**+0 LOC to Wall 2 TCB**).

#### B. `GFVM1` 16-Byte Fixed-Width Register ISA
- **Instruction Format:** `#[repr(C)] struct Instr { op: Opcode(u8), flags: u8, aux: u16, dst: u32, a: u32, b: u32 }` (16 bytes aligned, $O(1)$ PC indexing).
- **Flat `u32` Register Windows:** `LocalId(k) -> regs[reg_base + k]` over a contiguous `Vec<ValueSlot>` (zero 256- or 65,535-register ceiling; Class 2 cap in `gift.toml [limits.vm]`).
- **Instruction Set:** `LoadConst`, `Move` (writes `ValueSlot::Moved` to enforce MVS-2A/linear leases dynamically), `Copy` ($O(1)$ scalar / fuel-metered arena deep copy), `CheckedAdd`/`CheckedSub`/`CheckedMul`, `DivEuclid`/`RemEuclid`, `Cmp`, `BitOp`, `Branch`, `Jump`, `SwitchTag` (dense/sparse `SwitchTable`), `MakeStruct`/`GetField`/`SetField`, `MakeEnum`/`UnwrapEnum`, `Call` (contiguous `[arg_base..arg_base+arg_len]`), `IntrinsicCall`, `BoundedFold` (canonical `Ord`/index terminating fold with static `cap_bound`), `YieldHostCall` (`VmStep::Done | YieldHost | Trap`), `ChargeFuel`, `Trap`, `Return`.
- **Load-Time Linear Bytecode Verifier:** Validates register window bounds, type tags, CFG/jump targets, `ChargeFuel` at every basic-block entry, and acyclic `M0-ANF` invariants for Zone A before execution.

#### C. Zero-Drift Value Representation (`gift-core-axioms::kernels`)
- **`ValueSlot` (Safe `Copy` Enum):** `Uninit`, `Moved`, `Unit`, `Bool`, `I64`, `U64`, `I128`, `U128`, `ScaledI64 { mantissa, scale }`, `WallTime(i64)` (renamed from `Timestamp` in HC-10), `LogicalMono(u64)`, `EpochMillis(i64)`, `StaticStr(u32)`, `StaticDfa(u32)`, `Lease(LeaseId)`, `CoreErr(24B)`, `ArenaRef(ArenaHandle)`.
- **Zero Re-Implementation:** `gift-core-axioms::kernels` factors const-generic-free `#![no_std]` slice/math kernels (`scaled`, `str`, `vec`, SoA `map` binary search + `rotate_right`/`rotate_left`, `StaticDfaView::is_match`) called **identically** by both AOT `rustc` wrappers (`BoundedMap<K, V, N>`, `Decimal<S>`) and `gift-vm` `IntrinsicCall`. `GFCBOR1` is shared via `gift-codec` over `TypeTable`.

#### D. Weighted Fuel Metering, Static `WCF_upper`, & `SafeBumpSlab`
- **Weighted Fuel:** Single `ChargeFuel` per basic-block entry ($C_{\text{block}}(B) = \sum_{i \in B} w(i)$) plus pre-execution proportional intrinsic charges (`BoundedMap` $O(\log n + n)$, `StaticDfa` $O(\text{len\_bytes})$, `BoundedStr` $O(\text{bytes})$, `GFCBOR1` $O(\text{wire\_bytes})$).
- **Static `WCF_upper`:** Computed in $O(|V|+|E|)$ topological DP over acyclic Zone A `M0-ANF` call/CFG DAGs and re-verified on `GFPLG1` load—proving that `fuel >= WCF_upper(entry)` **never traps with `OutOfFuel`**.
- **`SafeBumpSlab`:** `#![forbid(unsafe_code)]` arena (`bytes: Vec<u8>`, `slots: Vec<ValueSlot>`, `headers: Vec<ObjHeader>`) with $O(1)$ `.clear()` reset (~3 ns), $O(1)$ `ArenaMark` rewind on `Return`/`Reject`, pre-allocation quota check (`Trap::OutOfMemory`), and `crossbeam_queue::ArrayQueue` instance pooling with `reset_o1(zeroize_on_tenant_switch)` for multi-tenant secret hygiene.

### 5. Formal & Practical Consequences
- **Formal:**
  - *Forward Simulation Bisimulation (M27):* Path A (`rustc`/LLVM) and Path C (`gift-vm`) are bit-for-bit observationally equivalent on all Zone A/B executions, eliminating semantic drift between dev tests, plugins, `const` evaluation, and production binaries.
  - *Sound Fuel Bound:* Acyclic Zone A plugins have a statically proven worst-case fuel upper bound (`WCF_upper`), eliminating mid-transaction DoS surprises.
- **Practical:**
  - Delivers instant `<=50ms` edit-test feedback without compromising Gift's native AOT Rust production performance.
  - Eliminates Rust proc-macro supply-chain RCE completely by replacing proc-macros with air-gapped `P3.75` `gift-vm` `const` evaluation.

### 6. Cross-References
- **ADR-023** (`std.plugin` `Untrusted<T>` & `Secret<T>` reflection ban), **ADR-024** (`gift-core-axioms` SoA `BoundedMap` & 24B `CoreErr`), **ADR-027** (`gift-vm` embedded in 18–25 MB base binary).
- Master Spec: `05_GIFT_VM_GFVM1_SPEC.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #4), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 5).

---

## ADR-027: Compile-to-Rust-0 + Effect-Pruned Host + 2-Step Direct `rustc` + Lazy Toolchain Packs (18–25 MB Base Binary) vs. Direct LLVM Backend or 1 GB Offline Monolith

**Status:** Locked (M21; CTO reality recalibration M24; LTS pin `1.90.0` locked M27)

### 1. Context
Gift needs production native performance (matching hand-written Rust/C++), reproducible distroless static `musl` container builds (~10–25 MB), zero-glue access to battle-tested infrastructure crates (`sqlx`, `axum`, `reqwest`, `aws-lc-rs`, `rdkafka`, `tantivy`), and fast local builds—all without requiring a 20-person compiler backend team or shipping a bloated 1 GB installer.

A naive "emit a 4-crate Cargo workspace pulling `tokio`/`axum`/`sqlx`/`serde_derive`" architecture audited in Milestone 21 suffered catastrophic latency: **60–120s cold builds** (280–360 transitive crates + 15–25s serial proc-macro compilation) and **3–8s warm rebuilds** (Cargo fingerprinting + 4 serial `rustc` invocations + single-threaded GNU `ld` linking full DWARF debuginfo). Meanwhile, early M20 dreams of shipping a "single 1 GB fully offline binary bundling `rustc` + LLVM + `z3` + `cvc5` + all async crates" collapsed under Milestone 24's CTO reality check.

### 2. Considered Options
- **Option A (Locked): Compile-to-Rust-0 + Effect-Pruned Zero-Proc-Macro Host + 2-Step Direct `rustc` Bypass + 18–25 MB Base Binary with 3 Lazy SHA-256 Toolchain Packs**.
- **Option B (Rejected): Direct Custom LLVM / Cranelift Backend (Bypassing Rust Entirely)**.
- **Option C (Rejected): 1 GB Single Offline Monolith Binary** (bundling `rustc`, LLVM, `z3`, `cvc5`, and all Tier-3 async `.rlib`s).
- **Option D (Rejected): Unconditional 4-Crate Cargo Workspace with `serde_derive`/`sqlx-macros`/`tokio-macros`**.

### 3. Rejected Alternatives & Exact Failure Modes
- **Why Option B (Direct LLVM Backend) Fails:**
  1. *Engineering Cost & Time-to-Market:* Building and maintaining a custom LLVM codegen backend, debuginfo emitter, ABI lowering (x86_64/ARM64/Wasm/Cortex-M), and native crate interop layer consumes 25–40+ engineer-years and breaks Gift's Wheel-First Anti-NIH principle.
  2. *Loss of Wall 2 `syn` Auditability:* Emitting boring, explicit Rust-0 lets Wall 2 (`gift-verifier`, closed `{syn, sha2}` TCB) independently parse and verify the exact code handed to `rustc` (including `#![forbid(unsafe_code)]` and `M0-ANF`), whereas auditing raw LLVM IR or machine code explodes TCB complexity.
  3. *Loss of Rust Ecosystem Interop:* Direct LLVM cannot consume `sqlx`, `axum`, `aws-lc-rs`, `embassy`, or `host_rust` adapters without a brittle C ABI bridge.
- **Why Option C (1 GB Offline Monolith) Fails:**
  1. *Unacceptable Distribution & CI Pull Friction:* Downloading a 1 GB binary per CI runner or developer laptop destroys Day-1 adoption, wastes bandwidth on unused packs (e.g., a CLI or `gift-vm` user paying for `cvc5` + `tokio` + `sqlx`), and complicates cross-OS licensing/updates.
- **Why Option D (Unconditional Cargo + Proc-Macros) Fails:**
  1. *60–120s Cold / 3–8s Warm Latency:* Proc-macros (`syn`/`quote`/`serde_derive`/`sqlx-macros`/`tokio-macros`) compile serially on the host before target compilation even begins; per-project `target/` directories duplicate 0.8–1.5 GB of identical `.rlib`s.

### 4. Locked Decision

#### A. Boring, Explicit "Rust-0" Codegen (`rust-toolchain = "1.90.0"`)
- `gift-codegen-rust` emits a strictly constrained, explicit, macro-free subset of Rust ("Rust-0") with `#[allow(warnings)]`, zero proc-macros, zero implicit type inference ambiguity, and a single pinned 6-month LTS toolchain **`rust-toolchain = "1.90.0"`** (HC-08, deprecating `1.85.0`; leveraging Rust 1.90's default `rust-lld` linker).
- **3-Tier Ecosystem Interop (M24 Track 10):** First-party **"Boring 12"** adapters in sysroot + first-class **`host_rust`** low-glue escape hatch (~15–30 LOC/op) + schema-only `gift bindgen` (OpenAPI 3.1 / Protobuf / TS Zod / Python Pydantic / Go / Swift).

#### B. 18–25 MB Base Binary + 3 Lazy SHA-256 Toolchain Packs (M24 Track 6)
- **Base `gift` Binary (18–25 MB):** Contains the full compiler (`P0..P8`), Tier 1 in-process SMT solver, Wall 2 `gift-verifier`, `gift-lsp`, and **`gift-vm`** (`<=50ms` `gift run --dev` & `gift test` with zero external downloads).
- **3 On-Demand Cached SHA-256 Packs** (verified against `gift.lock v2` `sysroot_sha256`, cached in `$GIFT_HOME/sysroot/<TOOLCHAIN_SHA256>/precompiled/<ABI_KEY>/`):
  1. `native-core`: Pinned `rustc 1.90.0` + `rust-lld` + precompiled Tier 0 (`gift-core-axioms`, `gift-host-rt-cli`, `gift-codec`) and Tier 2 (`gift-host-rt-sim`) `.rlib`s (~2 MB sysroot libs).
  2. `async-pack`: Precompiled Tier 3 type-erased `gift-host-rt` facades (`axum`/`sqlx-core`/`tokio`/`reqwest`/`aws-lc-rs`, zero proc-macros, warmed via `gift toolchain warmup`).
  3. `smt-pack`: Pinned `z3` + `cvc5` binaries for Tier 2/3 SMT discharge and Alethe $\to$ `GFC1 v2` proof production.

#### C. Effect-Pruned `app_host`, Empty-Crate Elision, & 2-Step Direct `rustc` Bypass
- **`HostFeatureSet` + `ZoneMask` (computed at P2/P3 from reachable non-handled effects):**
  - **Tier 0 (`rt-cli`, 0 external crates):** `Pure`, `Console`, `Fs`, `Clock`, `Config`, `Args`, `Exit` $\to$ depends ONLY on `gift-core-axioms` + `gift-host-rt-cli`.
  - **Tier 1 (`rt-codec`, 0 proc-macros):** Macro-free P1/P7 `@derive(Codec)` against `gift-codec` (zero `serde_derive`).
  - **Tier 2 (`rt-sim`, `gift test --dst`):** 100% synchronous `SimRuntime` (zero `tokio`/`axum`/`sqlx`/`rustls`).
  - **Tier 3 (per-effect async opt-in, 0 proc-macros):** `rt-http-server`, `rt-http-client`, `rt-db-pg` (`sqlx-core`+`sqlx-postgres`, NO `sqlx-macros`), `rt-durable`, `rt-observe` — type-erased behind non-generic facades so user code never re-monomorphizes `axum`/`sqlx` internals.
- **Empty-Crate Elision:** Emit `core_m0` iff `ZoneMask` contains Zone A (preserving Wall 2 isolation), `dist_m2` iff `@cps`/`Durable`/`MPST`; always emit `app_host`.
- **Direct `rustc` Bypass (Tier 0 & Tier 1):**
  - Tier 0 bypasses `cargo` entirely, invoking pinned `rustc` directly with `--extern gift_core_axioms=...rlib --extern gift_host_rt_cli=...rlib` (0ms Cargo overhead).
  - Tier 1 (Zone A Verified CLI) bypasses `cargo` via **2-step direct `rustc`** (`rustc core_m0.rs --crate-type rlib` $\to$ Wall 2 audit $\to$ `rustc app_host.rs --extern core_m0=...rlib`).

#### D. Shared Global Target Cache, Fast Dev Linker, & Repro Isolation
- **`SysrootAbiKey`:** `blake3(rustc_version_verbose || target_triple || profile || normalized_rustflags || sysroot_cargo_lock_sha256)`. Any mismatch falls back cleanly to vendor compile (zero `E0460`/`E0514`).
- **Single Shared Cargo Cache (`$GIFT_HOME/target-cache/<ABI_KEY>/`, CTO Principle #5):** Dev/test builds share one `CARGO_TARGET_DIR` (4 GB LRU cap, zero duplicate `target/` bloat) and hard-link binaries + `GFTSPAN2` into `<project>/target/gift/debug/`. Byte-diff `mtime`-preserving manifest writes ensure Zone B edits never invalidate `core_m0` or Wall 2.
- **Fast Dev Linker & Profile:** Auto-probed `mold` $\to$ `rust-lld`/`lld` $\to$ `ld` (Linux), `ld_prime` + `split-debuginfo = "unpacked"` (macOS), `lld-link`/`gnullvm` (Windows). `[profile.dev]` uses `debug = "line-tables-only"` (relying on `GFTSPAN2`), while `[profile.dev.package."*"]` sets `opt-level = 1, debug = 0, strip = "debuginfo"` (cutting dep `.rlib` size ~70% and link time ~3x).
- **Strict `--release` / `--verify-repro` Isolation:** Release builds NEVER touch the global dev cache, dev `dylib`, or Cranelift; they compile in isolated `<project>/target/rust-release/` with `SOURCE_DATE_EPOCH=0`, static `musl`, `CARGO_INCREMENTAL=0`, `codegen-units=1`, packaged into `gcr.io/distroless/static-debian12:nonroot` (~10–25 MB) with Cosign-signed OCI 1.1 referrers (`GFTSPAN2` + CycloneDX SBOM).

### 5. Formal & Practical Consequences
- **Locked Latency Targets (8-Core Dev Machine):**

| Build Tier | Cold Latency | Warm Latency | Mechanism |
| :--- | :--- | :--- | :--- |
| **`gift run --dev` / `gift test`** | `<= 50ms` (`<= 80ms` Win) | `<= 50ms` | Embedded `gift-vm` (zero `rustc`) |
| **Tier 0 (Pure CLI)** | `<= 600ms` (p50 ~350ms) | `<= 250ms` (p50 ~150ms) | Direct 1-step `rustc` + precompiled `.rlib` |
| **Tier 1 (Zone A Verified CLI)** | `<= 1.8s` (p50 ~1.1s) | `<= 650ms` (`<= 250ms` if Zone A unchanged) | Direct 2-step `rustc` + `mtime`-diff |
| **Tier 2 (`gift test --dst`)** | `<= 2.5s` (p50 ~1.5s) | `<= 800ms` (p50 ~500ms) | Sync `SimRuntime` precompiled `.rlib` |
| **Tier 3 (Prod Async Service)** | `<= 4.0s` (warm cache) | `<= 1.2s` (`<= 450ms` w/ `dylib`+`mold`) | Type-erased `gift-host-rt` + shared cache |
| **Release / Repro (`--release`)** | `<= 60s` (Tier 3) / `<= 8s` (Tier 0) | `<= 15s` (Tier 3) / `<= 3s` (Tier 0) | Isolated `rust-release/`, `SOURCE_DATE_EPOCH=0` |

- **Practical:** Eliminates both the "Rust takes 2 minutes to compile" complaint and the "1 GB toolchain installer" barrier, while keeping Path A (`rustc`/LLVM) vs Path B (`rustc_codegen_cranelift`) vs Path C (`gift-vm`) 3-way DDC verification operational.

### 6. Cross-References
- **ADR-021** (3-crate physical quarantine & Wall 2 `Cargo.lock` audit), **ADR-026** (`gift-vm` `<=50ms` Role 1 & Path C DDC), **ADR-028** (`GFI1 v2` early cutoff preventing downstream Rust-0 re-emission).
- Master Spec: `00_INDEX.md` (Principles #3, #5), `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md`, `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (HC-08, HC-09).

---

## ADR-028: Salsa 2022 Incremental Engine + 4-Hash `GFI1 v2` Early Cutoff + `ModuleSlot` vs. Coarse File-Level Rebuilds

**Status:** Locked (M21; formally proven M22; `GFI1 v2` 5th section & wire-name lock M27–M32)

### 1. Context
In a 100k+ LOC monorepo with interactive IDE diagnostics (`gift-lsp`), live SMT verification, and AI authoring loops (`gift check --json`), re-parsing, re-typechecking, and re-verifying all dependent modules on every keystroke produces multi-second lag and invalidates LLM prompt-cache prefixes. Furthermore, naive Salsa implementations suffer from three well-known traps identified in Milestone 21 Track 9:
1. **Mutable Global Graph Contention:** Putting a mutable `CausalGraph` inside Salsa breaks Salsa's pure-function memoization invariants and causes deadlocks/corruption on cancellation.
2. **File-Index Cascade Invalidation:** Storing all files in a single `Vec<FileId>` input (`FileIndex`) causes adding, deleting, or renaming a single file to invalidate every downstream query in the entire workspace.
3. **Span Churn & Wire-Schema Drift:** Including source line/column spans in module interface hashes causes adding a blank line or comment to trigger full downstream typechecking and SMT re-verification; conversely, hashing file paths into wire field tags breaks persisted DB rows whenever a file is moved (M32 Hickey critique).

### 2. Considered Options
- **Option A (Locked): Salsa 2022 Tracked Query Engine + 4-Hash Span-Erased `GFI1 v2` Interface Early-Cutoff Firewall + Monotonic Per-Path `ModuleSlot` + Out-of-Salsa `CausalGraph` & Generation-Gated `SmtWorkerPool`**.
- **Option B (Rejected): Coarse File-Level / Crate-Level Rebuilds (`mtime`-based batch compiler)**.
- **Option C (Rejected): Single Global `FileIndex` Input + In-Salsa SMT Subprocess Execution**.

### 3. Rejected Alternatives & Exact Failure Modes
- **Why Option B (Coarse File-Level Rebuilds) Fails:**
  1. *Keystroke Latency Collapse:* Editing one function body in a foundational `types.gift` or `ledger.gift` module triggers full re-typechecking, MemIR lowering, and SMT re-verification of every transitive importer—turning a `<20ms` IDE edit into a 5–15s stall.
  2. *LLM Prompt-Cache Thrashing:* Without stable span-erased interface summaries (`GFI1 v2`), comment or body edits churn exported stubs fed to AI coding agents.
- **Why Option C (Global `FileIndex` + In-Salsa SMT) Fails:**
  1. *Spurious Workspace-Wide Invalidation:* Creating `new_test.gift` mutates the global `FileIndex` input, forcing Salsa to re-execute every query that reads the module map.
  2. *Cancellation Leaks & Zombie `z3`/`cvc5` Processes:* Running blocking SMT subprocesses directly inside Salsa queries violates cooperative cancellation, stalls LSP hover/completion requests, and leaks orphan `z3`/`cvc5` processes on rapid typing.
  3. *UTF-16 / Emoji / CJK Offset Panics:* Naive byte-offset indexing in LSP crashes or highlights wrong spans on multi-byte UTF-8 / UTF-16 surrogate pairs.

### 4. Locked Decision

#### A. Salsa 2022 Tracked Query Architecture & 3-Tier `Durability`
- **Wheel-First `salsa` (2022) Database:** All deterministic compiler passes (`parse`, `lower_ast`, `module_interface_summary`, `typecheck_body`, `memir_lower`, `vc_extract`) are pure tracked Salsa queries.
- **3-Tier `Durability` Fast Paths:**
  - `Durability::HIGH`: Pre-built `std.gift_iface` (`<1ms` load from `#![no_prelude]` `stdlib/std/core.gift`) and pinned dependency interfaces.
  - `Durability::MEDIUM`: `gift.toml` workspace configuration and `schema.lock`.
  - `Durability::LOW`: Open user `.gift` source buffers.
  - Salsa's durability optimization skips dependency tree traversal for `HIGH`/`MEDIUM` inputs during ordinary typing in `LOW` buffers.
- **Bounded Memory:** LRU query eviction (`lru = 128`) + `1.5 GiB` soft database rebuild ceiling prevent long-lived `gift-lsp` memory leaks.

#### B. 4-Hash Span-Erased `GFI1 v2` Early-Cutoff Firewall
Every module exposes a compact, **100% span-erased** `InterfaceSummary` serialized in the **`GFI1 v2`** binary format (208B header, SHA-256 hashed for Wall 2/sysroot parity, including the 5th section `0x0005 SCHEMA_WIRE_MANIFEST` with `SchemaCompatHash([u8; 32])`). Downstream callers depend **only** on `module_interface_summary(slot)`, never on the callee's raw CST or function bodies.

The firewall splits interface identity into **4 independent hashes**, enabling surgical early cutoff:
1. **`ExportSigHash`:** Exported type, effect, design, and function signatures (visibility-filtered via `export` / `export(pkg)` / `export(workspace)`, D11). Body edits leave this hash unchanged $\implies$ **zero downstream typecheck invalidation**.
2. **`SpecContractHash`:** Exported `spec` preconditions, postconditions, invariants, and `Evidence` lattice tier (`Proven > Dst > Trust`, M32 Hoare lock). Implementation edits that preserve the contract leave this hash unchanged $\implies$ **zero downstream Assume-Guarantee SMT invalidation**.
3. **`LayoutAbiHash`:** Zone A `core_m0` field sizes, `@cap(N)` bounds, `StepCtx`/`CoreErr` ABI, and `in_place` `UndoEntry` layout. Zone B/C edits leave this unchanged $\implies$ **zero `core_m0` re-codegen**.
4. **`SchemaCompatHash` (`[u8; 32]` SHA-256):** Wire-level compatibility manifest (`0x0005 SCHEMA_WIRE_MANIFEST`) using **local `wire_name` only** (`BLAKE3("GIFT:FIELD:V2\0" || wire_name)`) + `schema.lock` pinning (M32 Hickey lock), so moving files/modules never silently bricks persisted DB rows or `gift bindgen` SDKs (`E-WIRE-SCHEMA-DRIFT` gates intentional renames).

#### C. Per-Path Monotonic `ModuleSlot`
- Instead of a global `FileIndex` vector, every logical module path maps to an independent monotonic Salsa input **`ModuleSlot`** (`Option<SourceText>`).
- Adding, deleting, or renaming a file mutates **only** the affected `ModuleSlot`(s) and the specific parent directory lookup entry—proving **Zero Spurious Invalidation** across unrelated modules in the workspace.

#### D. Out-of-Salsa Subsystems (`CausalGraph`, `SmtWorkerPool`, & `ropey` UTF-16)
- **Out-of-Salsa `CausalGraph`:** Maintained outside Salsa via a 2-phase cancellation-safe commit protocol (read pure Salsa snapshot $\to$ atomically swap derived graph snapshot), preserving Salsa's pure query discipline.
- **Out-of-Salsa `SmtWorkerPool`:** Runs warm persistent `z3`/`cvc5` subprocesses on a 250ms-debounced background pool keyed by `(vc_sha256, generation_id)` with `kill_on_drop` and OS orphan-process cleanup (prctl/job objects). Generation gating guarantees stale SMT responses from earlier keystrokes can never overwrite newer LSP diagnostics.
- **`ropey::Rope` + Surrogate-Safe `LineIndex`:** Provides $O(\log N)$ incremental edits and a proven bijection between UTF-8 byte offsets and LSP UTF-16 code units across Emoji and CJK characters.

### 5. Formal & Practical Consequences
- **Formal:**
  - *From-Scratch Equivalence Theorem (M22 Track 9):* For any sequence of edits, Salsa 2022 incremental query results are bit-for-bit identical to a cold from-scratch build.
  - *Sound Early-Cutoff Theorem (M22 Track 9):* Edits restricted to function bodies, comments, formatting, or non-exported helpers produce identical `InterfaceSummary` 4-hashes, strictly bounding incremental work to $O(1)$ modules regardless of workspace size.
  - *Zero Spurious Invalidation Theorem (M22 Track 9):* File creation, deletion, or renaming outside a module's direct import cone triggers zero re-computation of that module's typecheck or verification queries.
- **Practical:**
  - Sub-20ms interactive `gift-lsp` feedback on keystrokes in large monorepos.
  - Stable `GFI1 v2` exported stubs preserve LLM prompt-cache prefixes during agentic coding (`gift check --json`).
  - `GFI1 v2` `SCHEMA_WIRE_MANIFEST` doubles as the single source of truth for `gift check --compat` (N-1/N+1 rolling cluster checks) and `gift bindgen` (zero-drift TS/Python/Go/Swift/OpenAPI/Protobuf SDKs).

### 6. Cross-References
- **ADR-021** (Zone A/B/C isolation & Wall 2 `GFC1 v2` vs `GFI1 v2` SHA-256 domain separation), **ADR-027** (`mtime`-diff manifest writes & `core_m0` build avoidance).
- Master Spec: `03_FORMAL_THEORY_3ZONE_MVS2A.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #4).

---

## Appendix: Master Error/Warning Code & Wire-Format Cross-Reference (ADR-021 – ADR-028)

| Code / Wire Magic | ADR | Meaning & Enforcement Point |
| :--- | :--- | :--- |
| `E-ZON-FFI-IN-ZONE-A` / `B` | ADR-021 | `UnsafeCap` or host adapter referenced below Zone C (`gift-check`) |
| `E-TYP-HOST-LEAK` | ADR-021 | Foreign lifetime, `*const`/`*mut`, `tokio::*`, or `impl Future` crossing $\mathcal{T}_{\text{Boundary}}$ |
| `E-TCB-PANIC-ABORT-HOST` | ADR-021 | `app_host` compiled with `panic = "abort"` instead of `panic = "unwind"` (Wall 2) |
| `E-SEC-DEP-EFFECT-ESCALATION` | ADR-021 | Dependency exceeds `gift.toml` static effect/zone capability budget |
| `E-MVS-MISSING-CALLSITE-VAR` | ADR-022 | Mutable argument passed without call-site `var` (`MachineApplicable` fix) |
| `E-MVS-ALIAS-INDEX` | ADR-022 | Unguarded simultaneous mutable indexing `var xs[i], var xs[j]` |
| `E-MVS-VAR-ESCAPE` / `E-MVS-PARALLEL-VAR-RACE` | ADR-022 | Escaping closure capturing `var` or aliasing `var` across `parallel` branches |
| `W-MEM-COW-QUADRATIC` | ADR-022 | Loop both sharing and mutating same `CowArc` ($O(N^2)$ cliff; hard error in `--strict`/Zone A) |
| `E-RECURSIVE-TYPE-REQUIRES-ALLOC` | ADR-022, ADR-024 | Recursive value containment cycle in zero-`alloc` Zone A (`type_layout.rs`) |
| `E-TYP-UNTRUSTED-BYPASS` | ADR-023 | Zone C ingress leaf missing `Untrusted<T>` wrapper |
| `E-OBS-SECRET-LEAK` / `E-IFC-SECRET-LEAK` | ADR-023, ADR-026 | `Secret<T>` flowing to logs/metrics/telemetry or `P3.75` `std.reflect` |
| `E-SEC-SECRET-BRANCH` / `INDEX` / `VAR-TIME-OP` | ADR-023 | Secret-dependent branch, array/map index, or variable-time op in IR |
| `E-ZON-UNBOUNDED-CAP` | ADR-024 | Zone A collection field missing explicit capacity bound |
| `E-REFLECT-OPAQUE-TYPE` / `RUNTIME-ESCAPE` | ADR-026 | `std.reflect` probing an `opaque type` or escaping `P3.75` comptime |
| `E-WIRE-SCHEMA-DRIFT` | ADR-028 | Unpinned top-level `wire_schema_id` rename/move violating `schema.lock` |
| `GFC1 v2` (SHA-256, 80B hdr) | ADR-021, 024, 025 | Wall 2 proof certificate (`0x01..0x0B`, `0x10..0x19`, `0xFF DevHole`) |
| `GFI1 v2` (SHA-256, 208B hdr) | ADR-027, 028 | 4-hash module interface + `0x0005 SCHEMA_WIRE_MANIFEST` (`SchemaCompatHash`) |
| `GFVM1` / `GFPLG1` (BLAKE3, 64B hdr) | ADR-026 | 16B register bytecode ISA & signed hot-reloadable plugin container |
| `GFTSPAN2` vs `GSP2` (BLAKE3) | ADR-021, 027, 028 | `GFTSPAN2` = debug/span symbols ONLY; `GSP2` = `PersistedCps<S>` snapshot ONLY |
| `GFCBOR1` / `GFENV1` / `GFTREC01` (BLAKE3) | ADR-023, 024, 026 | Canonical RFC 8949 CDE wire codec / `SealedPii` AEAD / flight-recorder trace |
