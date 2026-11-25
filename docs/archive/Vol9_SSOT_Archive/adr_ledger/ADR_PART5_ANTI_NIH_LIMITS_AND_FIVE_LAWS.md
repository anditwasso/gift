# Gift v1.0 Master Architecture Decision Record (ADR) Encyclopedia
## Part 5: Anti-NIH Constitution, Zero Magic Limits, Five Fundamental Impossibilities, Phased Cutline, Market Positioning & Zero-RCE Supply-Chain Security (ADR-037 – ADR-042)

**Document Status:** Architecture-Frozen, Adversarially Hardened Single Source of Truth (SSOT)  
**Spec Coverage:** Milestones 1–32 Reconciliation (`gift_vnext_master_spec_m1_m32`)  
**Scope:** Pure Design Documentation — Governance, Build-vs-Buy Boundaries, Operational Limits, Fundamental Mathematical/Physical Impossibility Mitigations, Scope Cutline, Adoption Strategy, and Supply-Chain Security  
**Companion Specifications:** `00_INDEX.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md`, `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md`, `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md`, `APPENDIX_B_GIFT_TOML_LIMITS.toml`, `APPENDIX_C_MILESTONE_1_TO_32_LEDGER.md`

---

## Executive Index of Part 5 Decisions

| ADR ID | Decision Title | Core Locked Invariant | Primary Milestone Locks |
| :--- | :--- | :--- | :--- |
| **ADR-037** | Wheel-First Anti-NIH Constitution | **5 In-House Moats** vs. **15 Pure-Reuse SOTA Crates** vs. **4 Thin Wrappers**; **8+ Caught NIH Reinventions** purged; **4-Tier Dependency Quarantine** | M21, M24, M26 (Audit #2), M27 |
| **ADR-038** | Zero Arbitrary / Magic-Number Limits Constitution | Strict binary split: **Class 1 (Immutable Physical/Math/Protocol Laws)** vs. **Class 2 (`gift.toml [limits.*]` 5-Level Override Chain)**; permanent purge of all LOC caps & `MZ-01..MZ-13` | M25, M26 (Audit #1), M27, M28 |
| **ADR-039** | Honest Engineering Mitigations for All 5 Fundamental Impossibilities | Best-possible wheel-first mitigations for **Laws #1–#5** (Halting/`QF_NIA`, Spec-to-Intent, External Oracle Drift, *Trusting Trust*, CAP/FLP/Two Generals) + **Explicit Residual Risk Ledger** | M25, M26 (Tracks 6–10), M32 |
| **ADR-040** | Ruthless Phased Cutline (`v0.1` / `v0.5` / `v1.0`) | 71–122+ EM uncut vision cut to **3 phased gates**; **Hard-Cut** Pass-5 GPU/DOM UI & Custom LLM Training; **Defer** MPST/CALM full mesh to `v2.0` | M24 (Track 9), M27 (HC-12), M31 |
| **ADR-041** | Market Positioning, Boring-12, `host_rust` & 4-Stage Strangler Fig | Killer wedge = **High-Value Stateful Backends**; explicit non-goals; **Boring-12** + **`host_rust`** escape hatch + **Rust-0**; **4-Stage Zero-Risk Strangler Fig** | M23 (Track 9), M24 (Track 10), M27 |
| **ADR-042** | Zero-RCE Supply-Chain Security | Zero `build.rs` / proc-macros / non-`.gift` payloads; **Effect-Budget Monotonic Attenuation** in `gift.toml`; **`gift.lock` v2 Triple `BLAKE3`** + HC-09 `SHA-256` Wall-2 split | M23 (Track 8), M27 (HC-09), M32 |

---

## ADR-037: Wheel-First Anti-NIH Constitution

### 1. Context
During Milestones 1–24, Gift's specification expanded organically across 24 distinct compiler, verification, runtime, networking, storage, cryptographic, and developer-tooling subsystems. Left unchecked, new-language efforts routinely succumb to **Not-Invented-Here (NIH) Syndrome**: re-implementing CBOR serializers, SQL query builders, lock-free ring buffers, regex engines, SMT proof elaborators, and cryptographic primitives from scratch.

In Milestone 26 (Audit #2: Whole-Stack Wheel-First Anti-NIH Master Audit), a forensic audit of all 24 subsystems revealed that naive in-house builds would add **~18,000–25,000 LOC** of commodity infrastructure, consume **6–9 Engineer-Months (EM)** of schedule, and introduce subtle security, RFC-conformance, and memory-ordering bugs in domains where battle-tested Rust/OSS crates already dominate. At the same time, blindly importing crates into Gift's trusted computing base (Wall 2 `gift-verifier`) or zero-allocation deterministic core (`core_m0`) would destroy formal soundness, auditability, and `#![no_std]` purity.

Gift therefore required a binding constitutional boundary separating **where Gift must innovate** (its irreplaceable moat) from **where Gift must reuse** (SOTA wheels), enforced mechanically by a **4-Tier Dependency Quarantine**.

### 2. Considered Options
1. **Option A — Full Vertical In-House Stack (Zero External Dependencies):** Write custom parser, proof elaborator, CBOR codec, SQL AST, HTTP/TLS stack, crypto primitives, ring buffers, regex DFA, incremental LSP database, and fuzzing engine.
2. **Option B — Unconstrained Crate Reuse Everywhere (Including Wall 2 & `core_m0`):** Pull `carcara`, `z3-sys`, `tokio`, `serde`, `ring`, `blake3`, and `num-bigint` freely across all crates including `gift-verifier` and generated `core_m0`.
3. **Option C — Wheel-First Anti-NIH Constitution with 5 In-House Moats & 4-Tier Dependency Quarantine (Selected):** Restrict in-house engineering strictly to the 5 irreplaceable architectural moats; reuse 15 SOTA OSS crates directly and 4 behind thin safety facades; enforce a strict 4-tier Cargo dependency quarantine verified by CI (`tcb_audit.rs` on `Cargo.lock`).

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Full In-House) Was Rejected:**
  * *Schedule & Maintenance Collapse:* Adds 18k–25k LOC and 6–9 EM to v0.1–v0.5 delivery without improving Gift's core value proposition (formally verified, deterministic stateful backends).
  * *Security & Conformance Regressions:* Hand-rolled CBOR (`GFCBOR1`) risks RFC 8949 §4.2 Canonical Deterministic Encoding (CDE) edge-case bugs; hand-rolled lock-free ring buffers risk weak-memory-model (ARM64/RISC-V) ABA/ordering UB; hand-rolled Alethe proof elaborators fail on 60–85% of real `cvc5` proofs; hand-rolled crypto violates constant-time side-channel defenses (Law #4).
* **Why Option B (Unconstrained Reuse) Was Rejected:**
  * *Wall 2 TCB Explosion:* Pulling `carcara` (~25k+ LOC), `z3` (C++ FFI, >500k LOC), `blake3` (SIMD/assembly), or `num-bigint` (~15k LOC) into `gift-verifier` destroys independent small-TCB auditability and introduces C++ memory-unsafety into the proof checker.
  * *`core_m0` Determinism & `#![no_std]` Contamination:* Allowing `tokio`, `reqwest`, or `std::collections::HashMap` (randomized `RandomState`) into `core_m0` breaks `#![no_std]`, zero-`alloc`, `-F unsafe_code`, and bit-exact Tier 2 DST replay.
* **Subtle Rejected Crate Alternatives:**
  * **`chumsky` (Rejected for `gift-syntax`):** Combinator-heavy parsers incur severe `rustc` compile-time bloat and fight stateful lexer/parser invariants required by Gift's Zero-`@` LL(1)+Pratt grammar (`leading_newline` virtual `;`, `interp_stack`, `FOLLOW_TYPE_ARGS` $O(N)$ `failed_lt` memoization, and sidecar `TriviaMap` lossless formatting). Hand-written LL(1)+Pratt (`gift-syntax`) is smaller, faster, and gives surgical error recovery; `logos` remains strictly optional for tokenization.
  * **`ring` (Rejected in favor of `aws-lc-rs`):** `aws-lc-rs` provides active AWS-backed maintenance, drop-in `ring`-compatible API, FIPS 140-3 validated module option for regulated financial backends, and assembly-audited constant-time primitives.
  * **`z3-sys` / `cvc5-sys` C++ FFI Bindings (Rejected in favor of Subprocess IPC):** In-process C++ FFI leaks memory, crashes the entire compiler/LSP process on solver segfaults, and prevents hard `SIGKILL` timeout enforcement. Warm persistent SMT-LIB2 subprocess pools (`z3 -in -smt2`, `cvc5 --incremental --lang smt2 --produce-proofs --proof-format-mode=alethe`) recycled every 100 queries provide full process isolation and zero C++ link overhead.

### 4. Locked Decision

#### 4.1 The 24-Subsystem Reuse vs. Build-In-House Master Matrix
Every subsystem in Pure Unified Gift v1.0 falls into exactly one of three categories: **5 Irreplaceable In-House Moats**, **15 Pure-Reuse SOTA OSS Crates**, or **4 Thin Wrappers (Hybrid Safety Facades)**.

##### A. The 5 Irreplaceable In-House Moat Components (Build & Own)
1. **`gift-syntax` + `gift-check` + `gift-memir`:** Zero-`@` 7-construct LL(1)+Pratt parser with lossless `TriviaMap`, Leijen/Remy ordered row-polymorphic effect inference, 3-Zone (`A/B/C`) isolation, Mode 3 dual-lattice IFC/taint (`Untrusted<T>` / `Secret<T>`), Typestate `design` reachability (`P2.5`), and MVS-2A zero-borrow-error ownership planner.
2. **`gift-verifier` (Wall 2 Independent TCB):** Closed-world, `#![forbid(unsafe_code)]`, zero-I/O, zero-solver proof and AST structural checker depending **strictly on `{syn, sha2}` only** (`verify_bundle(&[u8], ...)`). Re-extracts verification conditions directly from emitted Rust `core_m0` AST and checks `GFC1 v2` certificates independently of the compiler.
3. **`gift-vm` (`GFVM1` Bytecode VM):** 16-byte register-based typed bytecode VM sharing `gift-core-axioms::kernels` for zero-drift semantics. Serves four roles simultaneously: (1) `<=50ms` dev/test execution loop (`gift run --dev` / `gift test`), (2) hot-reloadable multi-tenant `std.plugin` (`GFPLG1`) sandbox with weighted fuel & `SafeBumpSlab`, (3) Path C zero-`rustc` Diverse Double-Compiling oracle (Law #4), and (4) `P3.75` air-gapped compile-time `const` evaluator (`with []`).
4. **`gift-runtime` Tier 2 DST (`SimRuntime`):** Deterministic Simulation Testing engine with lexical `EventPQ` (`(virtual_time, priority, node_id, seq_no)`), `ChaCha8Rng`-seeded 8-operator fault algebra, `ddmin_dst` 1-minimal counterexample shrinking, and 1-command `GFTREC01` production flight-recorder replay (`gift replay`).
5. **`gift-codegen-rust` ("Rust-0" Emitter):** Boring, explicit, zero-proc-macro Rust emitter targeting `core_m0` (`#![no_std]`, zero-`alloc`, 5-arg ABI), `data_m1`, `dist_m2`, flat block-based `PersistedCps<S>` state machines, and `GFTSPAN2` symbol/debug tables.

##### B. The 15 Pure-Reuse SOTA OSS Crates (Direct Adoption)
| # | Subsystem | Adopted SOTA Wheel(s) | Architectural Role |
| :--- | :--- | :--- | :--- |
| 1 | Alethe Proof Elaboration | **`carcara`** | Untrusted P6 elaborator translating `cvc5` Alethe proofs into Wall 2's tiny `GFC1 v2` kernel |
| 2 | Tier 2/3 SMT & CHC Solvers | **`z3`** & **`cvc5`** | Warm SMT-LIB2 subprocess pools (`QF_LIA`, `QF_NIA`, `MARCO` MUS, Spacer CHC) |
| 3 | Native Codegen & Linking | **`rustc`** (LTS `1.90.0`) + **`rust-lld`** / **`mold`** | Native compilation backend, cross-OS musl static linking, and Cranelift DDC |
| 4 | Incremental Compiler / LSP DB | **`salsa`** (2022) | Demand-driven incremental query engine with 4-hash `InterfaceSummary` early cutoff |
| 5 | Editor Text Buffer | **`ropey`** | O(log N) UTF-8/UTF-16 surrogate-safe rope for `gift-lsp` |
| 6 | CLI Diagnostics Renderer | **`ariadne`** / **`miette`** | Rich multi-span source snippets, error codes, and quick-fix rendering |
| 7 | Property Testing & Fuzzing | **`proptest`** + **`bolero`** | Value shrinking + coverage-guided fuzzing feeding `TypedGen` & Tier 3.5 falsification |
| 8 | Wait-Free & MPMC Queues | **`rtrb`** + **`crossbeam`** | Wait-free `#![no_std]` SPSC (`Observe`, `GFTREC01`, HFT Disruptor) & MPMC queues |
| 9 | Linear-Time Regex Engine | **`regex-automata`** | Guaranteed $O(m \cdot n)$ dense DFA/NFA eliminating ReDoS (`E-TCB-BACKTRACKING-REGEX`) |
| 10 | Incremental Materialized Views | **`feldera/dbsp`** | Differential dataflow / Z-set incremental CQRS projections (`@materialized_view`) |
| 11 | HTTP / gRPC Transport | **`axum`** / **`hyper`** / **`reqwest`** / **`tonic`** | Zone C L4 HTTP/1.1, HTTP/2, gRPC servers and clients behind type-erased facades |
| 12 | Wasm Extension Sandbox | **`wasmtime`** | `wasm32-wasip2` / WIT component execution for untrusted host extensions |
| 13 | Contract & Schema Validation | **`openapiv3`** / **`oas3`** + **`jsonschema`** + **`pact_consumer`** | Law #3 ingress contract-drift canaries and Pact V3/V4 contract testing |
| 14 | Streaming Financial Parsers | **`csv`** + **`quick-xml`** + **`mt940`** | 50 GB+ $O(1)$-RAM streaming bank settlement ingestion (`std.reconcile`) |
| 15 | Search & Analytical Engines | **`tantivy`** + **`duckdb`** / **`arrow`** | Zone C `std.search` (BM25+Vector RRF) and `std.analytics` Parquet/OLAP backends |

##### C. The 4 Thin Wrappers (SOTA Wheels Behind Gift Safety Facades)
| # | Subsystem | Underlying SOTA Wheel(s) | Thin Gift Safety Wrapper (~LOC & Invariant Enforced) |
| :--- | :--- | :--- | :--- |
| 1 | Canonical CBOR Wire Codec (`GFCBOR1`) | **`minicbor`** (`#![no_std]`) + **`ciborium`** (host) | ~120-LOC wrapper enforcing RFC 8949 §4.2 CDE canonical key order, `DecodeCursor` depth/prealloc DoS caps, and `CRC32C` frame integrity |
| 2 | SQL AST & Async Execution (`std.db`) | **`sea-query`** (`#![forbid(unsafe_code)]`) + **`sqlx`** | `RelPlan` query compiler enforcing `TenantCap<T>` RLS injection, keyset-only pagination (`E-DB-UNBOUNDED-QUERY`), and `MemDb` DST parity |
| 3 | Cryptography & Constant-Time (`std.crypto`) | **`aws-lc-rs`** + **`blake3`** + **`sha2`** + **`subtle`** + **`zeroize`** | `Secret<T>` non-interference wrapper (`!Persist`, `!Observe`, `ct_eq`, zeroize-on-drop) and sealed `SecretSink` (HSM/KMS/Nitro/TDX) |
| 4 | Observability & Tracing (`std.observe`) | **`opentelemetry-rust`** | Static `ObsSafe` leak firewall (`E-OBS-SECRET-LEAK`) and compile-time `BoundedCardinality` (`E-OBS-UNBOUNDED-CARDINALITY`) gate |

#### 4.2 The 8+ Caught NIH Reinventions (Audit #2 Kill List)
Audit #2 specifically identified and killed the following NIH reinventions before a single line of production code was wasted:

| # | Caught NIH Reinvention (Orig. Milestone) | Replaced By SOTA Wheel | Exact Failure Mode Avoided |
| :--- | :--- | :--- | :--- |
| 1 | Custom 35-rule Alethe elaborator + local `lia_generic` expander (M24) | **`carcara`** (untrusted P6 elaborator) | Fragile proof parsing & 60–85% elaboration gaps on real `cvc5` Alethe output; saves ~4,500 LOC |
| 2 | Hand-rolled `GFCBOR1` CBOR encoder/decoder (M23) | **`minicbor`** (`no_std`) + **`ciborium`** | RFC 8949 §4.2 canonical-ordering bugs, non-minimal int encoding CVEs, and fuzzing crashes |
| 3 | Custom SQL AST builders for `Db.Tx` & keyset pagination (M24) | **`sea-query`** + **`sqlx`** | Dialect quoting/escaping edge cases and SQL injection regressions; `sea-query` is 100% `-F unsafe_code` |
| 4 | Custom lock-free SPSC ring buffers for `Observe` & `GFTREC01` (M24) | **`rtrb`** (wait-free `#![no_std]`) + **`crossbeam`** | Weak-memory-ordering (`Acquire`/`Release`) bugs on ARM64/Apple Silicon and cache-line false sharing |
| 5 | Custom `ring`/crypto wrappers or ad-hoc primitives (M20–M24) | **`aws-lc-rs`** + **`subtle`** + **`zeroize`** | Unmaintained crypto dependencies, lack of FIPS 140-3 path, and LLVM-introduced timing side channels |
| 6 | Custom Zone A `StaticDfa` regex compiler (M24) | **`regex-automata`** (dense DFA) | Subtle Unicode property/anchored-DFA compilation bugs while preserving guaranteed $O(m \cdot n)$ zero-ReDoS |
| 7 | Custom global mutable `CausalGraph` / ad-hoc incremental LSP cache (M20) | **`salsa`** (2022) + **`ropey`** | Stale incremental invalidation bugs, file-rename cascade storms, and UTF-16 surrogate panics |
| 8 | Custom property-test shrinking & fuzzing harnesses (M23) | **`proptest`** + **`bolero`** | Sub-optimal shrinkers and inability to plug seamlessly into `libFuzzer`/`AFL++`/Kani harnesses |
| *9* | *Custom CLI multi-span diagnostic renderer (M20/M23)* | **`ariadne`** / **`miette`** | *Unicode column-width / overlapping-span rendering bugs; saves ~2,000 LOC* |
| *10* | *Custom incremental CQRS / streaming projection engine (M24)* | **`feldera/dbsp`** | *Incorrect incremental retraction semantics on multi-way joins; saves ~6,000+ LOC* |

#### 4.3 The 4-Tier Dependency Quarantine (Mechanically Enforced in CI)
To guarantee that wheel reuse never contaminates Gift's soundness or determinism boundaries, `tcb_audit.rs` enforces four strictly isolated dependency tiers against `Cargo.lock`:
1. **Tier 1 — Wall 2 (`gift-verifier`):** Strictly **`{syn, sha2}` ONLY**. Zero `carcara`, zero `z3`, zero `blake3`, zero `num-bigint`, zero `tokio`, zero `serde`, zero filesystem/network I/O.
2. **Tier 2 — Zone A Pure Core (`core_m0`):** Strictly **`{gift-core-axioms, minicbor}`** (`#![no_std]`, zero `alloc`, `#![forbid(unsafe_code)]`).
3. **Tier 3 — Compiler / CLI / LSP (`gift-*` host tools):** `salsa`, `ropey`, `ariadne`/`miette`, `carcara`, `blake3`, `bolero`/`proptest`, `z3`/`cvc5` subprocess IPC, `rustc`/`rust-lld`/`mold`. **Never** links `gift-host-rt` runtime networking/DB crates.
4. **Tier 4 — Zone C Runtime (`gift-host-rt` / `app_host`):** `axum`/`hyper`/`reqwest`/`tonic`, `sqlx`/`sea-query`, `aws-lc-rs`/`subtle`/`zeroize`, `rtrb`/`crossbeam`, `opentelemetry-rust`, `regex-automata`, `ciborium`, `feldera/dbsp`, `wasmtime`, `openapiv3`/`jsonschema`/`pact_consumer`. Strictly feature-pruned (`default = []`) behind `gift_host_firewall` and Seam S1–S3 `Untrusted<T>`.

### 5. Formal & Practical Consequences
* **Positive:** Saves **~18,000–25,000 LOC** and **6–9 EM** of engineering effort; concentrates 100% of core team innovation on the 5 moats that make Gift unique; inherits FIPS crypto (`aws-lc-rs`), verified RFC 8949 CBOR (`minicbor`), wait-free concurrency (`rtrb`), and industrial-strength SMT elaboration (`carcara`).
* **Trade-offs & Mitigations:** External crates introduce supply-chain surface area in Tier 3 and Tier 4. Mitigated via `cargo-deny`, `cargo-vet` (`safe-to-deploy` audits required for `core_m0`/Wall 2/`gift-runtime`), offline content-addressed sysroot pinning (ADR-042), and `gift_host_firewall` panic/taint isolation.

### 6. Cross-References
* `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md` (§2)
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (§3–§4)
* **ADR-038** (Zero LOC Caps on Wall 2), **ADR-039** (Law #1 & Law #4 Wheel Stacks), **ADR-041** (Boring-12), **ADR-042** (Zero-RCE Supply-Chain Quarantine)

---

## ADR-038: Zero Arbitrary / Magic-Number Limits Constitution

### 1. Context
Across Milestones 1–24, numerous ad-hoc numeric ceilings crept into the specification as defensive defaults: `<= 64 KB` state size, `<= 1,800 / 2,200 / 3,500 LOC` caps on Wall 2 `gift-verifier`, `16_384` byte hardcoded stack ceiling, `10_000` CPS checkpoints, `16_384` Observe ring size, `5_000` pending outbox rows, `64` partition queue messages, `25_000ms` shutdown grace, `4 KiB` claim-check threshold, `k = 60` RRF constant, `1,000,000` shadow-mode gate, `16 MiB` CBOR cap, `512` DFA states, and `dirty_mask: u32` (32-key `step_slice` ceiling).

Milestones 25, 26 (Audit #1), and 28 (`MZ-01 .. MZ-13` Forensic Errata) revealed two catastrophic pathologies of hardcoded magic numbers:
1. **Artificial Brick Walls:** Valid production workloads (e.g., an HFT engine with a 256 KB state slab, a 128-key `step_slice` batch, a 100,000-element `BoundedVec`, or a 2,600-LOC Wall 2 verifier supporting `0x0A PolyCone` + `0x0B IntervalCert`) were blocked by arbitrary numbers rather than actual physical or mathematical constraints.
2. **Conflation of Laws with Policies:** Treating a configurable ops timeout (`25_000ms`) identically to an immutable soundness law (`prealloc <= remaining_wire_bytes / min_elem_bytes`) created dangerous confusion: operators either couldn't tune policies for embedded/HFT targets, or risked overriding genuine soundness invariants.

### 2. Considered Options
1. **Option A — Retain Fixed Hardcoded Ceilings Everywhere:** Keep all 13 legacy constants and Wall 2 LOC caps compiled into `giftc`.
2. **Option B — Unlimited Unbounded Defaults Everywhere:** Remove all limits and default to unbounded dynamic allocation and infinite recursion/loops.
3. **Option C — Binary Class 1 vs. Class 2 Constitution with 5-Level Override Chain (Selected):** Classify every single limit in the entire stack as either an immutable **Class 1 (Physical/Mathematical/Protocol/Soundness Law)** or a configurable **Class 2 (`gift.toml [limits.*]` Policy / Derived Budget)** governed by a deterministic 5-level override chain; permanently abolish all arbitrary LOC caps.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Hardcoded Magic Numbers) Was Rejected:**
  * *LOC Cap Pathology:* Arbitrary LOC caps on Wall 2 incentivized unreadable code-golfing, discouraged clear defensive comments/assertions, and caused pointless churn (`1,800 -> 2,200 -> 3,500 LOC`) whenever a legitimate soundness axiom (`BoundedMap`, `PolyCone`, `IntervalCert`) was added.
  * *Target Mismatch:* A `16 KB` hardcoded stack cap is dangerously large on a 32 KB Cortex-M embedded stack yet unnecessarily restrictive on a 2 MB Linux x86_64 server thread.
  * *Self-Bricking Coupling:* Hardcoding `max_cps_recursion_depth = 16` independently of `codec.max_decode_depth = 64` fails silently if a user raises recursion depth to 24 without raising decode depth.
* **Why Option B (Unbounded Defaults) Was Rejected:**
  * *Immediate DoS Vulnerability:* Unbounded CBOR preallocation (`Vec::with_capacity(wire_len)` on a 10-byte malicious packet), unbounded CPS recursion, unbounded cardinality metrics, or unbounded `OFFSET` queries enable trivial single-packet OOM/CPU DoS attacks in multi-tenant production backends.

### 4. Locked Decision

#### 4.1 Class 1: Immutable Physical, Mathematical, Cryptographic & Protocol Laws
Class 1 limits **cannot be raised above the law** by any configuration, flag, or profile. They are enforced unconditionally by the compiler, Wall 2, or runtime:

| Law Category | Exact Immutable Class 1 Invariant | Rationale |
| :--- | :--- | :--- |
| **Information-Theoretic Wire Prealloc** | `prealloc <= remaining_wire_bytes / min_elem_bytes` | Prevents OOM amplification from malicious length prefixes in `GFC1`, `GFI1`, and `GFCBOR1` |
| **Target-Derived Stack Safety** | `stack_upper(entry) <= target.thread_stack_bytes / 4` | Prevents silent stack overflow across Cortex-M (8–32 KB), Wasm (64 KB), and musl (128 KB) |
| **Relational Codec/CPS Coupling** | `codec.max_decode_depth > 3 * durable.max_cps_recursion_depth` | Guarantees any legal persisted CPS frame can always be deserialized without self-bricking |
| **Hardware Ring-Buffer Law** | `observe.ring_cap.is_power_of_two() && observe.ring_cap >= 64` | Required for branchless bitmask indexing in wait-free SPSC `rtrb` rings |
| **K8s Graceful Drain Envelope** | `k8s_grace >= pre_stop_secs + ceil(shutdown_grace_ms / 1000) + shutdown_safety_buffer_secs` | Prevents `SIGKILL` during active `PersistedCps` / `Db.Tx` drain (`gift ops check-capacity`) |
| **Inbox Deduplication Window** | `inbox_retention_secs >= 2 * broker_topic_retention_secs` | Prevents duplicate redelivery after deduplication tombstone eviction |
| **RRF Mathematical Positivity** | `search.rrf_k >= 1` | Prevents division-by-zero in Reciprocal Rank Fusion $1 / (k + \text{rank})$ |
| **Type & Protocol Representations** | `Decimal<S>` ($0 \le S \le 18$ over `i128` + `I256` intermediates); `EpochNanos(i64)` (1677–2262) vs `EpochMillis(i64)` (±292M yrs); RFC 8949 §4.2 CDE; Unicode 16.0.0 UTF-8 | Hardware integer widths and external RFC/Unicode standards |
| **Wall 2 Structural Governance** | `#![forbid(unsafe_code)]`, `{syn, sha2}` only, zero I/O/solver/search, single-pass polynomial complexity, 100% red-team rejection | Replaces arbitrary LOC caps with mathematically meaningful TCB invariants |

#### 4.2 Structural Unlocks Eliminating Legacy Hidden Brick Walls
* **Permanent Purge of All LOC Caps:** Zero LOC caps on `gift-verifier` (Wall 2), `gift-verify` Tier 1, `wire.rs`, `PersistedCps`, or `gift-core-axioms`.
* **`Bounded*` Index Auto-Widening:** `BoundedMap`/`BoundedSet`/`BoundedVec` automatically select `NonZeroU16` for $N \le 65{,}534$ and widen transparently to `NonZeroU32` for $65{,}534 < N \le \text{u32::MAX} - 1$. Thus `65_534` is purely a `NonZeroU16` representation law, never a language ceiling.
* **`SliceScratch` Generic Bitset:** Replaced hardcoded `dirty_mask: u32` with `[u64; (W + 63) / 64]` (`DIRTY_WORDS = W.div_ceil(64)`), removing the legacy 16- or 32-key ceiling on `step_slice` working sets.

#### 4.3 Class 2: Configurable Policy & Derived Budgets (`gift.toml [limits.*]`)
All 13 purged magic-number zombies (`MZ-01 .. MZ-13`: `max_state_bytes`, `max_step_stack_bytes`, `max_cps_checkpoints`, `ring_cap`, `max_pending_per_tenant_endpoint`, `partition_queue_msgs`, `shutdown_grace_ms`, `stream_checkpoint_stride_bytes` / claim-check, `rrf_k`, shadow gate request count, `max_cbor_bytes`, DFA state budget, and Wall 2/Tier 1 LOC caps) are moved to Class 2 defaults in `gift.toml [limits.*]` (see `APPENDIX_B_GIFT_TOML_LIMITS.toml`).

Every Class 2 limit is resolved deterministically through the **5-Level Override Precedence Chain** (highest priority first):
1. **Level 1 — Per-Item Construct / Configuration Binding:** Explicit item-level parameter (e.g., `BoundedMap<K, V, N>`, `[design.OrderBook] step_mode = "in_place", max_diffs = 64`, `step_slice` working set `W`).
2. **Level 2 — CLI Flags & `GIFT_LIMIT_*` Environment Variables:** Ephemeral per-run or CI/deployment overrides (e.g., `GIFT_LIMIT_CORE_M0_MAX_STATE_BYTES=262144`).
3. **Level 3 — `gift.toml [limits.<subsystem>]` Explicit Key:** Project-scoped overrides (e.g., `[limits.durable] max_cps_checkpoints = 50_000`).
4. **Level 4 — `gift.toml [limits] profile = "..."` Named Profile:** Pre-tuned profile presets: `"dev"`, `"server"`, `"embedded"`, `"hft"`, `"batch"`, `"strict-dos"`.
5. **Level 5 — Target / Hardware-Derived Sensible Default:** Computed from target architecture (e.g., `target.thread_stack_bytes`, available RAM, PgBouncer pool capacity).

Any Level 1–4 value that violates a Class 1 law (e.g., setting `max_step_stack_bytes` above `target.thread_stack_bytes / 4` or setting `max_cps_recursion_depth` such that `3 * depth >= codec.max_decode_depth`) is rejected statically at compile time with an explicit diagnostic explaining the violated Class 1 formula.

### 5. Formal & Practical Consequences
* **Positive:** Eliminates every arbitrary brick wall across embedded (`Cortex-M`), server, HFT, and 50 GB+ streaming workloads while keeping default multi-tenant DoS defenses airtight. Makes Wall 2 governance scientifically rigorous rather than an arbitrary line-count game.
* **Trade-offs & Mitigations:** Operators have more knobs in `gift.toml [limits.*]`. Mitigated by sensible target-derived Level 5 defaults and 6 named Level 4 profiles so 95% of projects write zero custom `[limits.*]` lines unless tuning a specific workload.

### 6. Cross-References
* `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (§3 `MZ-01 .. MZ-13`)
* `APPENDIX_B_GIFT_TOML_LIMITS.toml` (Canonical `gift.toml` schema)
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (§4 Wall 2 Governance)

---

## ADR-039: Honest Engineering Mitigations for All 5 Fundamental Impossibilities & Explicit Residual Risk Ledger

### 1. Context
Formal-methods languages frequently lose credibility with production systems engineers by either **over-promising** ("proves all bugs impossible!") or **under-delivering** (hiding behind undecidability excuses the moment a real-world system involves nonlinear math, external APIs, or network partitions).

In Milestone 25 (Track 10: Honest Boundary Manifesto) and Milestone 26 (Tracks 6–10), Gift locked a radical intellectual-honesty principle: **five fundamental mathematical and physical impossibilities cannot be eliminated by any programming language in the universe.** Instead of pretending they do not exist, Gift maps each impossibility to the **engineering-optimal, wheel-first production mitigation stack** and publishes an **Explicit Residual Risk Ledger** documenting exactly what remains outside software proof.

### 2. Considered Options
1. **Option A — Soundness Purism (Ban Everything Unprovable):** Forbid nonlinear arithmetic, forbid external network calls without formal models, forbid non-idempotent side effects, and reject any program whose SMT VC returns `unknown`.
2. **Option B — Silent Best-Effort Fallback:** Silently downgrade any `unknown` SMT VC to unchecked runtime execution, ignore external schema drift, and trust `rustc`/LLVM/hardware implicitly.
3. **Option C — Best-Possible Wheel-First Mitigations + Fail-Closed Strict Mode + Explicit Residual Risk Ledger (Selected):** Engineer deep, multi-layered mitigations for all 5 laws using SOTA wheels outside Wall 2, enforce fail-closed verification in `--strict` with auditable time-bombed `by trust(...)`, and document residual trust boundaries explicitly.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Purism) Was Rejected:** Renders the language unusable for real backends (e.g., AMM pricing `x * y >= k`, Stripe/SWIFT payment gateways, bank wire reversals, and WAN-partitioned microservices cannot be wished away).
* **Why Option B (Silent Fallback) Was Rejected:** Silently dropping failed proofs or ignoring external oracle drift destroys the entire value proposition of formal verification, turning Gift into a false sense of security.

### 4. Locked Decision — The Five Laws & Optimal Mitigations

#### Law #1: The Halting Problem, Rice's Theorem & Hilbert's 10th (`QF_NIA`)
* **Mathematical Impossibility:** No algorithm can decide termination, semantic equivalence, or satisfiability of arbitrary Turing-complete code or unrestricted nonlinear integer arithmetic (`QF_NIA`).
* **Gift's Optimal Engineering Mitigation Stack:**
  1. **Zone A Decidable Core:** Restrict `core_m0` to total acyclic `M0-ANF` (lexicographic `(rank(F), |B|)` termination, `E-DESIGN-CYCLE` acyclicity, bounded quantifiers, `for` lowering to total `BoundedFold`), while Zone B/C permit general iteration/recursion with explicit `PersistedCps<S>` yields and bounded `after(d)` timeouts.
  2. **Wheel-First Multi-Engine Portfolio (`gift-verify/src/portfolio/`):**
     * **Tier 1 (`<5ms`, In-Process Pure Rust):** `simplify` + capped CDCL(T) + EUF/2-rule ADT + `i128` incremental SPFA `QF_IDL` emitting native `GFC1 v2` directly (~65–80% of VCs, zero IPC).
     * **Tier 2 (`50ms` LSP / `2s` CLI, Persistent SMT-LIB2 Subprocess Pool):** Races `z3 -in -smt2` (`QF_LIA`, `QF_NIA` `nlsat`, `MARCO` MUS) and `cvc5` (`--produce-proofs --proof-format-mode=alethe`), elaborated by **`carcara`** (outside Wall 2) into `GFC1 v2` (`0x01..0x19`, including **`0x0A PolyCone`** sparse Positivstellensatz/SOS over in-crate `BigInt` and **`0x0B IntervalCert`** exact `BigRat` affine/Taylor enclosure). Any Alethe `hole` is rejected in `--strict`.
     * **Tier 3 (`5s–30s` Async CLI/CI):** Z3 Spacer (`HORN`) as an untrusted CHC loop-invariant oracle; synthesized invariants are re-verified via 4 ground Floyd-Hoare VCs through Tier 1/2 + `carcara` + Wall 2.
     * **Tier 3.5 (`200ms` LSP / `2s` CLI Falsifier on `unknown`):** Runs **`proptest`** (numeric/boundary shrinking) and **`bolero`** (coverage-guided fuzzing) over value-first `Arbitrary` generators before invoking AI synthesis, catching false theorems fast.
  3. **Zero-Trust AI CEGIS Lemma Synthesis Loop:** On `unknown` with no falsifier counterexample, an untrusted LLM (bounded `MAX_ITERS = 5`, cached in `.gift_cache/cegis_hints.bin` by `BLAKE3(vc_ast_hash)`) receives only the minimal `M0-ANF` VC slice and `MARCO` hypotheses. Output grammar is strictly ghost annotations (algebraic cuts/invariants/decreases); executable code edits are syntactically rejected. Accepted hints must pass Tier 1/2 + `carcara` -> `GFC1 v2` -> Wall 2 and are written back to source (`gift fix --apply-hints`) so CI stays 100% offline and zero-trust.
  4. **Graceful Dev vs. Fail-Closed `--strict` + Evidence Lattice (M32):**
     * *Dev Mode:* Emits `W-VERIFY-UNKNOWN`, lowers to explicit runtime guard (`Tier4RuntimeGuarded` returning `CoreErr`), registers persistent `bolero`/`@dst` fuzz target.
     * *Strict Mode (`gift build --strict`):* Hard fail-closed (`E-SOLVER-001`) banning runtime guards, `0xFF DevHole`, Alethe `hole`s, and unbounded assumptions. Controlled escape requires auditable time-bombed `by trust(reason, ticket, expires)` lowering to checked `CoreErr`, governed by M32's **Evidence Lattice (`Proven > Dst > Trust`)** (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, Wall 2 `VerifiedModulo`), 14-day `W-SPEC-TRUST-EXPIRING-SOON` warning, and audited `gift build --emergency-hotfix --incident INC-...` (`TrustExpiredOverride` logged to `GFAUDIT1`).

#### Law #2: The Spec-to-Intent Gap (`Code ⊨ Spec` ≠ `Spec ⊨ HumanIntent`)
* **Fundamental Impossibility:** Formal verification proves that code satisfies its specification, never that the specification matches human business intent (a vacuous, inverted, or subtly wrong `spec` verifies cleanly).
* **Gift's Optimal Engineering Mitigation Stack:**
  1. **Wall 2 In-Kernel `AntiTautologyWitness`:** Independently verifies `SAT(spec) && SAT(!spec)` against the `PredAst` SHA-256 hash with checked-overflow parity, eliminating vacuous tautologies and contradictions at the TCB boundary.
  2. **3-Stage Symbolic Mutation Testing (`gift verify --mutate-spec`):** Mutates boundary operators (`<` vs `<=`, `+` vs `-`, dropped predicates) and eliminates equivalent mutants automatically to expose under-specified `spec` clauses.
  3. **SMT-Synthesized Executable Business Examples (`gift spec examples` & `gift doc`):** Generates 3 positive and 3 boundary-negative concrete `Decimal<S>` / `Money<C>` scenarios directly from the `spec` for product-manager sign-off, locking them into executable `spec` examples with live `gift doc` verification badges.
  4. **`MARCO` MUS Concrete Counterexamples:** Produces minimal unsatisfiable cores and runnable reproducers when rules conflict or over-constrain transitions.
  5. **Production Shadow-Traffic Verification (`gift shadow`):** Mirrors live traffic via Envoy/`tower` into `ShadowRuntime` (forced `Db.Tx ROLLBACK`, blocked prod outbound URLs) to surface business-intent discrepancies against legacy behavior before cutover.
  6. **Anti-Reward-Hacking & `decide` Lifecycle:** Dual-model spec review + `spec_immutable: true` CI guard preventing AI agents from weakening specs to pass proofs; contextual `decide` holes (4-stage lifecycle, hard-banned in `--strict`) force explicit human sign-off on ambiguous business rules.

#### Law #3: External Real-World Oracle & Side-Effect Drift
* **Fundamental Impossibility:** Software proofs inside a binary cannot control or prove properties of external systems (silent Stripe/payment API semantic drift, bank wire reversals 3 days post-settlement, physical warehouse theft, or third-party operator error).
* **Gift's Optimal Engineering Mitigation Stack (0 LOC in `core_m0` or Wall 2; all wheels in Zone C behind Seam S1–S3):**
  1. **Pillar 1 — Ingress Contract-Drift Canaries (`gift-runtime-net` + `Observe`):** Adapters bind pinned OpenAPI/JSON schemas (`openapiv3`/`oas3` compiled at build time into `OnceLock` **`jsonschema`** validators per `(adapter_id, op_id, status_code)`). Every external response enters Seam S1–S3 as `Untrusted<HttpResp>` and runs `Validator::iter_errors` before `PolicyVerified` (`FailClosed` default for Zone A/financial -> `HostFailure::ContractDrift` + circuit breaker; `QuarantineAndShadow` opt-in for Zone B additive drift). `Observe` tracks statistical drift under `BoundedCardinality` & `!ObsSafe`: immediate P2 alert on unknown enum variants, EWMA (`alpha=0.01`) + Page-Hinkley shift detector on null/missing rates, and log-bucketed magnitude PSI (`>0.25` catches cents-vs-dollars scale flips).
  2. **Pillar 2 — Automated 3-Way Ledger Reconciliation Sagas (`std.reconcile`):** Long-lived `Durable` Saga (`PersistedCps<ReconcileState>`, keyed idempotently by `blake3(window_start, window_end, bank_file_sha256, ledger_lsn)`) reconciling 3 canonical `i128` minor-unit streams: (1) Internal Gift Ledger (`Db.ReadSnapshot` `REPEATABLE READ` keyset-paginated), (2) Payment Gateway API (`ReconcilableE2` checkpointed cursor), and (3) 50 GB+ Bank Settlement Files (`std.stream` $O(1)$-RAM via `csv`, `quick-xml` StAX for ISO 20022 `camt.053`/`camt.054`, and streaming `mt940`). Fixed-RAM (e.g., 128 MB) external sort-merge join over Zstd-compressed NVMe runs feeds a pure Zone A `core_m0` 4-class break classifier: `TimingInTransit`, `DuplicateCharge` (auto-refund Saga if `<= auto_refund_cap` & `IdempotentE2`), `SilentReversal` (compensating `LedgerReversal` preserving conservation + fulfillment freeze), and `UnexplainedDrift` (fail-closed suspense quarantine + `GFTREC01` slice + P1 ticket).
  3. **Pillar 3 — Shadow-Replay & Chaos Contract Testing (`gift replay --shadow-live` + `pact_consumer`):** Replays scrubbed `GFTREC01` traces against provider sandboxes (`E-SHD-PROD-URL-BLOCKED` enforces `sandbox_base_url` allowlist & strips prod auth) running a 3-layer diff (`jsonschema` contract diff, `core_m0::step()` semantic state diff, and `HostFailure` parity). `gift test --contracts` integrates `pact_consumer`/`pact_verifier`, while `SimRuntime` `ChaCha8Rng` chaos contract injection tests unknown enums, currency scale flips, truncation, and T+3 `SilentReversal`s with `ddmin_dst` shrinking.

#### Law #4: Hardware, OS Kernel, Compiler & Supply-Chain Root of Trust (*Trusting Trust*)
* **Fundamental Impossibility:** Software proofs cannot prevent cosmic-ray DRAM bit flips, Rowhammer, Spectre/Meltdown microarchitectural side channels, or a subverted CPU, Linux kernel, or bootstrap `rustc`/LLVM binary (Ken Thompson's *Reflections on Trusting Trust*).
* **Gift's Optimal Engineering Mitigation Stack:**
  1. **Layer 1 — 3-Way Multi-Backend Differential Compilation (Practical DDC):** `gift test --diff-backends` executes `core_m0` and the `@dst` corpus across 3 independent paths: **Path A** (`rustc` + LLVM `-C opt-level=3 -C codegen-units=1 -C panic=abort`), **Path B** (`rustc` + `rustc_codegen_cranelift`; optional Linux x86_64 GCC backend), and **Path C** (**`gift-vm`** `CirBody` interpreter built with a separately pinned bootstrap toolchain, executing directly before Rust emission to break shared `rustc` front-end/MIR TCB). Asserts byte-exact `BLAKE3(GFCBOR1(StepDecision, State'))` (`E-DIFF-MISMATCH`). Wall 2 `gift-verifier` itself undergoes LLVM vs. Cranelift DDC across all `GFC1` proofs and the 42-vector `redteam.rs` suite.
  2. **Layer 2 — SLSA Build L3/L4 Wheel-First Supply Chain:** 4-artifact pinning (`gift.lock` v2, `Cargo.lock --locked`, `GFI1` `SHA-256`, offline `sysroot` tarball), **`cargo-deny`** + **`cargo-vet`** (`safe-to-deploy` for `core_m0`/Wall 2/`gift-runtime`), ephemeral CI emitting `in-toto` Statement v1 + SLSA provenance signed keyless via **Sigstore/Cosign** (OIDC -> Fulcio -> Rekor), and cross-OS hermetic reproducibility (**`gift build --verify-repro`** across Debian + Alpine/Nix targeting `x86_64-unknown-linux-musl` with `SOURCE_DATE_EPOCH=0`, `--remap-path-prefix`, `BTreeMap`-only emission asserting bit-exact `BLAKE3` on `{app_binary, gift_spans.bin, *.gfc1, *.gfi1}`).
  3. **Layer 3 — Hardware, Storage/Wire & Constant-Time Runtime Integrity:** Hardware-accelerated `CRC32C` (4B hot wire/WAL/`StepScratch` trailers -> `E-INT-CRC-MISMATCH`) + 32B domain-separated `BLAKE3` digests (`GSP2`, `GFTREC01`, `OutboxRecord`, `CausalHash` Merkle chain) verified prior to decoding; Hardware Root-of-Trust behind sealed `SecretSink` L4 adapters (PKCS#11 HSM, KMS, AWS Nitro Enclaves `PCR0` KMS key-release, Intel TDX `TDREPORT`, AMD SEV-SNP); and CI constant-time binary auditing via `subtle` + **`BINSEC/Rel` (`cargo-checkct`)** on release ELFs (both LLVM & Cranelift) + nightly bare-metal **`dudect-bencher`** Welch's t-test (`|t| > 4.5` fails).

#### Law #5: Distributed Impossibilities (CAP, FLP & Two Generals' Problem)
* **Fundamental Impossibility:** No distributed system can simultaneously guarantee Consistency and Availability under a network partition (CAP), deterministic asynchronous consensus tolerating even 1 crash fault (FLP), or exactly-once delivery over an unreliable network without receiver idempotency (Two Generals).
* **Gift's Optimal Engineering Mitigation Stack:**
  1. **Beating CAP Latency Without Breaking Safety (3-Tier Coordination Funnel):**
     * *Tier 0 (`std.calm`, 0 WAN RTT):* Monotone join-semilattices (`Max`, `Min`, `SetUnion`, `MapUnion`, `GCounter`, `Lww<T, Hlc>`) with `GFC1` self-composition ACI proofs; non-monotone reads require explicit `stream.seal(Quorum)` (Zone A CP) vs. `Watermark` (Zone B/C AP).
     * *Tier 1 (`EscrowQuota<R, C>`, 0 WAN RTT on ~99.5% fast path):* O'Neil Escrow / Demarcation Protocol partitioning global conserved supply $S = E_0 + \sum_r E_r$ ($E_r \ge 0$). Local spends execute in `Db.Tx<LocalHome<R>>` while preserving global `@conservation` unconditionally even under WAN partition; async watermark top-ups run via fenced cross-region Sagas.
     * *Tier 2 (`Db.Tx<LocalHome<R>>`, 0 WAN RTT for home-resident entities):* Phantom-typed regional home-sharding over battle-tested wheels (Postgres+Citus, CockroachDB `REGIONAL BY ROW`, Spanner, TigerBeetle) with explicit `CrossRegionCall` or atomic fenced handover (`ACTIVE(R1, e) -> MIGRATING(e+1) -> ACTIVE(R2, e+1)`).
  2. **Beating FLP in Practice (Partial Synchrony + Watchdog Leases):** Reuse battle-tested consensus/fencing wheels (Postgres/Patroni, etcd `ModRevision`/`Lease`, CockroachDB, FoundationDB); enforce mandatory monotonic `FencingToken(u64)` on every state write, `DISPATCHING` outbox claim, and sink write (`WHERE fence_token = $expected`); track local leases strictly via `CLOCK_BOOTTIME` (counting VM freeze/suspend time, self-fence deadline $T_{\text{acq}} + L/(1 + \rho_{\max}) - \delta_{\text{guard}}$); break livelock with `ChaCha8Rng` full-jitter backoff.
  3. **Minimizing Two Generals `AMBIGUOUS_HALT` to `<0.1%`:** 3-Tier E2 Outbox classification:
     * `IdempotentE2` (~85–95%): Deterministic key `gft1:<tenant>:<wf>:<epoch>:<step>:<group>` + pre-send `DISPATCHING(fence)` fsync + `payload_hash` guard -> effectively-once.
     * `ReconcilableE2` (~4.9–14.9%): Timeout transitions strictly to `RECONCILING(fence)` (never blind retry); `gift-reconciler` polls `adapter.reconcile(client_ref)` over `reconcile_ttl` -> effectively-once.
     * `OpaqueNonIdempotentE2` (`<0.1%` tail): Zone A fail-closed At-Most-Once -> `AMBIGUOUS_HALT` with forensic bundle (`GFTREC01` span, `request_digest`, `fence_token`, vendor deep-link), resolved via 1-click fenced `gift ops resolve-halt <id> --expect-fence <tok> --verdict <mark-succeeded|retry-once|compensate>` logged to hash-chained `e2_halt_audit_log`.
  4. **Jepsen-Grade Tier 2 DST Chaos Matrix:** Deterministic `ChaCha8Rng` schedules exercising WAN partitions, escrow exhaustion, 60s `SIGSTOP`/VM freeze + `CLOCK_REALTIME` ±1h jumps, dual-leader fencing, TCP RST post-commit, HTTP 504 silent commit, and 30s read-replica lag, shrunk via `ddmin_dst`.

#### 4.2 Explicit Residual Risk Ledger (What Remains Unprovable)

| Law | Irreducible Residual Risk | Explicit Trust Boundary / Required Operational Control |
| :--- | :--- | :--- |
| **Law #1** | Unbounded Zone B/C loops; genuinely nonlinear `QF_NIA` specs beyond `PolyCone`/`IntervalCert` without ghost lemmas; `by trust(...)` waivers | Runtime `after(d)` watchdogs; human review of ghost lemmas & time-bombed `by trust(...)` expiration governance (`W-SPEC-TRUST-EXPIRING-SOON`) |
| **Law #2** | Domain modeling errors where the spec, mutation tests, PM examples, and shadow baseline all share the exact same wrong business assumption | Product/domain expert review of `gift spec examples` & `gift doc` executable specifications |
| **Law #3** | Unobserved physical-world divergence until the next reconciliation window; external API returning syntactically valid yet semantically fraudulent payloads | Reconciliation SLA cadence (`std.reconcile`), financial exposure caps (`auto_refund_cap`), and P1 operator escalation |
| **Law #4** | Compromised CPU silicon/microcode or TEE vendor attestation roots; shared `rustc` front-end for Zone B/C beyond `core_m0`; physical side channels on non-HSM hosts | Hardware ECC RAM, HSM/KMS/Nitro/TDX enclaves for high-value keys, and organizational SLSA L3/L4 key management |
| **Law #5** | Availability loss during WAN partitions for CP Zone A operations (`EscrowQuota` exhaustion); manual/reconciler intervention when an `OpaqueNonIdempotentE2` call times out in flight | Regional capacity planning (`EscrowQuota` watermarks) and fenced `gift ops resolve-halt` on-call runbooks |

### 5. Formal & Practical Consequences
* **Positive:** Establishes unmatched engineering credibility with senior systems/payments architects; delivers concrete, production-deployable defenses for every real-world failure mode without bloating Wall 2's `{syn, sha2}` TCB by a single line.
* **Trade-offs & Mitigations:** Multi-engine verification, 3-way DDC, and `BINSEC/Rel` add CI compute time. Mitigated by tiering: `<5ms` Tier 1 + `<=50ms` `gift-vm` run locally on every save, while Tier 3 Spacer, 3-way DDC, `BINSEC/Rel`, and 1,000-seed chaos matrices run asynchronously in CI/nightly gates.

### 6. Cross-References
* `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md`
* `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 7 Recovery Algebra, Track 10 Hoare Evidence Lattice & Stripe Hotfix)
* **ADR-037** (Wheel-First Crate Reuse), **ADR-042** (Supply-Chain Provenance)

---

## ADR-040: Ruthless Phased Cutline (`v0.1` / `v0.5` / `v1.0`)

### 1. Context
During Milestone 24 (Track 9: Phased CTO Roadmap vs. Scope Creep), a bottom-up engineering estimate revealed that attempting to ship the entire uncut multi-domain vision simultaneously (verified backend language + Salsa LSP + `PersistedCps` + Alethe proof elaboration + Pass-5 GPU/DOM UI (`std.ui` Taffy/Vello) + GPU compute kernels (`CubeCL`/`wgpu`) + full distributed MPST/CALM choreography + bespoke 50M–80M Route B LLM pretraining) would require **71–122+ Engineer-Months (EM)**.

Attempting a 100+ EM big-bang launch before shipping a single production-usable wedge is the #1 cause of death for new programming languages. Gift required a ruthless, milestone-gated phased cutline with explicit **Hard Cuts** and **v2.0 Deferrals**.

### 2. Considered Options
1. **Option A — Big-Bang Universal v1.0 Launch (71–122+ EM):** Build backend, Pass-5 GPU/DOM UI, GPU compute, full MPST/CALM mesh, and custom 50M–80M LLM simultaneously before public adoption.
2. **Option B — Minimal Research Toy (Zone A SMT Only):** Ship only a pure functional prover without E2 Outbox, DST, Postgres, or `PersistedCps`.
3. **Option C — 3-Phase Backend-First Cutline (`v0.1` -> `v0.5` -> `v1.0`) with Hard Cuts & v2.0 Deferrals (Selected):** Deliver a drop-in verified Rust business core in 4 months (`v0.1`), production durable backend in 10 months (`v0.5`), and full backend platform in 18 months (`v1.0`); hard-cut UI/GPU and custom LLM training; defer full MPST/CALM mesh to `v2.0`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Big-Bang Universal Launch) Was Rejected:**
  * *Capital & Feedback Starvation:* 3–5 years of stealth engineering with zero real production feedback; by the time it ships, ecosystem expectations and frontier LLMs will have shifted completely.
  * *Moat Dilution:* Fighting React/DOM/CSS/accessibility and CUDA/WGSL simultaneously spreads a focused compiler/verification team thin across unrelated domains where Gift has no 10x advantage.
* **Why Option B (Research Toy) Was Rejected:**
  * *Zero Production Pull:* Without `E2` Outbox, `PersistedCps<S>`, Postgres `Db.Tx`, and Tier 2 DST, engineering teams treat Gift as an academic proof assistant (like Dafny/Coq) rather than a deployable backend language.

### 4. Locked Decision

#### 4.1 The 3-Phase Delivery Cutline
| Phase | Timeline & Budget | Concrete Deliverables | Value Unlocked |
| :--- | :--- | :--- | :--- |
| **`v0.1` MVP** | **Months 1–4** (`9.5–13 EM`) | Core compiler (`gift-syntax`, `gift-check`, `gift-memir` core), Tier 1 `<5ms` solver + CLI Z3, Wall 2 `gift-verifier` (`{syn, sha2}`), `gift-codegen-rust`, `gift-core-axioms`, 5-arg double-buffered `step()`, E2 Outbox, Tier 2 DST (`SimRuntime`). *(Validated in M31 as 10-crate zero-unsafe Rust workspace, 93/93 tests passing.)* | **Drop-in verified business core** embeddable directly inside existing Rust/Go/JVM/Python/TS services (Strangler Fig Stage 1) |
| **`v0.5` Production Backend** | **Months 5–10** (`+11–15 EM`) | `gift-lsp` (Salsa 2022 + `ropey`), `PersistedCps<S>` + Postgres WAL + Saga, warm Z3/`cvc5` pool + `carcara` Alethe->`GFC1 v2`, fast-build (2-step direct `rustc` + `gift-vm` `<=50ms` dev loop + 3 lazy SHA-256 packs), Git lockfiles (`gift.lock` v2). | **Standalone production microservices** with crash-safe durable workflows and sub-50ms local iteration |
| **`v1.0` Full Backend Platform** | **Months 11–18** (`+12–16 EM`) | Full `gift-memir`, `MARCO` MUS runnable counterexamples, Z3 Spacer CHC, Axiom A2 cross-epoch schema evolution, frozen 30-module stdlib, hosted `gift-pkg`, `gift ops` Day-2 SRE, `gift bindgen` polyglot SDKs, `--export-causal-ir` + `GFI1 v2` stubs for off-the-shelf frontier LLMs. | **Complete verified stateful backend platform** with 99.995% SLA operations and zero-drift polyglot SDKs |

#### 4.2 Hard Cuts (`POST-V1.0 / OUT-OF-SCOPE`, Erratum HC-12)
1. **Pass-5 GPU/DOM UI (`std.ui` Taffy/Vello) & GPU Compute Kernels (`std.gpu`, `wgpu`, `CubeCL`) — HARD-CUT:**
   * *Rationale:* Even though Milestone 23 (Track 7) proved Pass-5 signed Causal DAG UI mathematically sound, shipping a production UI framework requires solving CSS layout, IME/accessibility/screen-readers, browser DevTools, mobile gestures, and component ecosystems—a 30–50+ EM black hole orthogonal to Gift's stateful backend moat. Similarly, GPU driver/shader portability (`wgpu`/`CubeCL`) is a specialized ML/graphics domain.
   * *Replacement Strategy:* Serve web/mobile frontends via **`gift bindgen`** (generating zero-drift TypeScript/Zod, Swift, and OpenAPI 3.1 clients from `GFI1 v2`) and optional **`wasm32-wasip2` / `jco`** execution of pure Zone A business rules in the browser.
2. **Custom 50M–80M Route B LLM Training — HARD-CUT (Deferred Post-v1.0):**
   * *Rationale:* Pretraining, fine-tuning, quantizing, and hosting bespoke compiler-copilot weights consumes massive GPU budgets and ML-ops headcount while competing against frontier foundation models that improve every quarter. Because Gift's Zero-`@` 7-construct grammar (30 exact keywords) and `GFI1 v2` interface stubs already achieve `>95% pass@1` on off-the-shelf frontier LLMs, training custom weights in v1.0 is pure negative ROI.
   * *Replacement Strategy:* v1.0 ships deterministic **`--export-causal-ir`**, `gift check --json`, and compact `GFI1 v2` context packs so any off-the-shelf local or cloud LLM plugs directly into Gift's zero-trust CEGIS loop (ADR-039 Law #1).

#### 4.3 Hard Deferral to `v2.0`
* **Full Distributed MPST / CALM Multi-Service Choreography Mesh — DEFERRED TO `v2.0`:**
  * *Rationale:* End-to-end Multiparty Session Types (MPST) across heterogeneous microservices require fleet-wide language adoption—a fatal chicken-and-egg barrier for a v1.0 entrant.
  * *v1.0 Coverage:* v1.0 captures ~95% of real-world distributed safety inside single-service and Postgres-backed boundaries via `PersistedCps<S>`, 3-tier E2 Outbox/Inbox, local `std.calm` join-semilattices, `EscrowQuota`, `LocalHome<R>` sharding, and `gift bindgen` schema fingerprints (`X-Gift-Schema-FP`). Full cross-service MPST choreography unlocks cleanly in `v2.0` once Gift has fleet penetration.

### 5. Formal & Practical Consequences
* **Positive:** Compresses time-to-first-production-value from 3–5 years (`71–122+ EM`) to **4 months (`v0.1`)** and **18 months (`v1.0`)**; freezes the v1.0 Standard Library cleanly at **30 modules** (explicitly removing `std.ui` and `std.gpu`); protects engineering focus.
* **Trade-offs & Mitigations:** Gift v1.0 cannot be marketed as a "one-language full-stack frontend+GPU+backend monolith." This is a deliberate strategic strength (see ADR-041).

### 6. Cross-References
* `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md` (§1 Post-v1.0 Hard Cut)
* `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (HC-12)
* `APPENDIX_C_MILESTONE_1_TO_32_LEDGER.md` (M24, M31)
* **ADR-041** (Market Positioning & Strangler Fig)

---

## ADR-041: Market Positioning, Boring-12, `host_rust` Escape Hatch & 4-Stage Strangler Fig Adoption Playbook

### 1. Context
New programming languages rarely fail on syntax or type theory; they fail on **positioning**, **ecosystem friction**, and **migration risk**. Early drafts of Gift flirted with two fatal traps: (1) pitching Gift as a universal "replace everything" language, and (2) claiming "100% zero-glue `crates.io` interop" (which is technically impossible without exposing Rust lifetimes, `Pin`, `Future`, and `unsafe` traits directly into Gift's surface language).

Milestone 23 (Track 9), Milestone 24 (Track 10), and Milestone 27 (Track 10) locked a razor-sharp go-to-market positioning, a realistic 3-tier interop architecture, explicit "Rust-0" codegen stability, and a zero-risk 4-stage Strangler Fig adoption playbook.

### 2. Considered Options
1. **Option A — Universal "Replace Rust/Go/TS/Python" Positioning + Direct Raw `crates.io` FFI:** Expose arbitrary Rust generics, lifetimes (`'a`), `tokio::spawn`, and proc-macros directly to Gift code; ask teams to rewrite entire services from scratch.
2. **Option B — Closed Walled Garden (Zero External Library Interop):** Forbid calling any Rust library outside Gift's 30-module stdlib.
3. **Option C — "High-Value Stateful Backends" Wedge + 3-Tier Interop (Boring-12 / `host_rust` / `gift bindgen`) + 4-Stage Strangler Fig (Selected):** Target the exact domain where formal verification + DST + durable workflows deliver 10x ROI; ship curated Boring-12 + safe `host_rust` escape hatch; enable Day-1 in-process adoption with `<5s` rollback.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Universal Pitch + Raw `crates.io` FFI) Was Rejected:**
  * *Lifetime & Effect Pollution:* Importing raw `crates.io` APIs leaks `'a` lifetimes, `Send + Sync + 'static` bounds, `async`/`Pin` coloring, and unwinding panics into Gift, destroying MVS-2A, Wall 2 verification, and Tier 2 DST determinism.
  * *Big-Bang Rewrite Refusal:* No VP of Engineering at a payments or fintech company will approve a greenfield rewrite of a working ledger into a v1.0 language without an incremental, reversible adoption path.
* **Why Option B (Closed Walled Garden) Was Rejected:**
  * *Long-Tail Blocker:* Every real enterprise has 2–3 proprietary or niche SDKs (a custom HSM driver, a legacy gRPC vendor SDK, an internal auth signer). Without a safe escape hatch, a single missing library blocks adoption entirely.

### 4. Locked Decision

#### 4.1 Killer Wedge vs. Explicit Non-Goals
* **Killer Wedge ("High-Value Stateful Backends"):**
  * Payments, double-entry ledgers, clearing/settlement, billing & invoicing, financial risk/order-matching engines, durable multi-step sagas/workflows, bi-temporal compliance/GDPR-auditable systems, and **AI agents with write access** (`std.ai` airlock).
  * *Why 10x Better Here:* In these domains, a single race condition, integer overflow, double-charge, or partial crash costs millions; Gift's combination of Zone A SMT proofs (`core_m0`), `PersistedCps<S>`, 3-tier E2 Outbox, `Money<C>`/`Decimal<S>`, and 1-command `GFTREC01` DST replay eliminates entire classes of P0 incidents.
* **Explicit Non-Goals (Refused by Design):**
  * **OS Kernels & Bare-Metal Device Drivers** *(except bounded `#![no_std]` Zone A control-plane logic via `step_in_place` on `Embassy`/`embedded-hal`)*
  * **AAA 3D Games & Real-Time Physics Engines**
  * **ML Model Training & Custom CUDA/GPU Kernels**
  * **Browser Frontends & DOM SPAs**
  * **One-Off Throwaway Shell/Glue Scripts**

#### 4.2 Pragmatic 3-Tier Interop Architecture & "Rust-0" Stability
1. **Tier 1 — First-Party "Boring-12" in Offline Sysroot:** Curated, pre-wrapped, type-erased, DST-mockable Zone C adapters covering ~90% of stateful backend infrastructure with zero user glue:
   1. HTTP/REST (`axum`/`hyper`/`reqwest`)
   2. gRPC (`tonic`)
   3. Relational SQL & Migrations (`sqlx`/`sea-query` Postgres)
   4. Caching & Rate Limiting (`std.cache`/`std.ratelimit`)
   5. Event Streaming & Queues (`std.events` Kafka/NATS/Transactional Inbox-Outbox)
   6. Canonical Codecs (`GFCBOR1` `minicbor`/`ciborium`, JSON, Protobuf)
   7. Cryptography & TLS (`aws-lc-rs`, `rustls`, `blake3`, `sha2`, `subtle`, `zeroize`)
   8. Observability (`opentelemetry-rust` + `rtrb` ring + `GFTREC01`)
   9. AuthN/AuthZ (`std.auth` JWT/OIDC/ReBAC)
   10. Object / Blob Storage (`GFCAS2` S3-compatible 50 GB+ streaming)
   11. Time, Cron & Timezones (`std.time`, `std.cron`, pinned `TzDb`)
   12. Text, Regex, Search & Analytics (`regex-automata`, Unicode 16.0.0, `tantivy`, `duckdb`/Arrow)
2. **Tier 2 — `host_rust` Low-Glue Escape Hatch (~15–30 LOC/op):**
   * Enforces a value-only, lifetime-free, zero-`tokio` boundary ($\mathcal{T}_{\text{Boundary}}$).
   * `T-HOST-INGRESS` forces all return leaves into `Untrusted<T>` (`E-TYP-UNTRUSTED-BYPASS`) requiring explicit `verify()` before entering Zone A.
   * Wrapped in **`gift_host_firewall`** (`std::panic::catch_unwind` + `QuarantineGuard` + redacted closed `PanicKind` enum) so panics in external Rust code can never unwind through `Db.Tx` or `PersistedCps<S>` or leak `Secret<T>` payloads.
   * Declared explicitly in `gift.toml` (`[host.extern."acme_hsm::sign_ed25519"] tier = "Sandboxed"`) and root-only `trusted_native.lock` (ADR-042).
   * Three-layer physical isolation guarantees zero `unsafe` in `core_m0` and 100% deterministic DST mocking in `dist_m2`.
3. **Tier 3 — Schema-Only Polyglot Bindgen (`gift bindgen`):**
   * Generates zero-drift TypeScript (Zod), Python (Pydantic v2), Go, Swift, OpenAPI 3.1, and Protobuf clients directly from `GFI1 v2` `0x0005 SCHEMA_WIRE_MANIFEST`, enforcing `X-Gift-Schema-FP` runtime contract headers.
4. **Explicit "Rust-0" Codegen & 6-Month LTS `rustc` Cadence:**
   * `gift-codegen-rust` emits simple, explicit, macro-free "Rust-0" with `#[allow(warnings)]`, zero proc-macros, and a single pinned LTS compiler (`rust-toolchain = "1.90.0"`, Erratum HC-08) upgraded on a predictable 6-month LTS cadence.

#### 4.3 The 4-Stage Zero-Risk Strangler Fig Adoption Playbook
| Stage | Horizon | Mechanism | Safety Gate & Rollback |
| :--- | :--- | :--- | :--- |
| **Stage 1 — Embedded Core** | **Day 1** | Embed 50–150 LOC verified Zone A rule in-process inside existing service (Rust crate, Go `wazero`, Python wheel, JVM `Chicory`, or TS `jco`). Zero new infrastructure. | Feature-flag toggle; **`<5s` rollback** |
| **Stage 2 — Shadow Mode** | **Week 2** | Envoy/`tower` 100% async traffic mirror into `ShadowRuntime` (forced `Db.Tx ROLLBACK`, `E-SHD-PROD-URL-BLOCKED`, in-memory Outbox capture). | **Gate: `0` divergences** over configurable shadow window (default `1,000,000` real requests) with `GFTREC01` diff capture |
| **Stage 3 — Canary Cutover + Shared Postgres** | **Month 1** | Consistent-hash `tenant_id` traffic shift (`1% -> 10% -> 50% -> 100%`), isolated `gift_sys` schema + `row_version` optimistic fencing + `gift bindgen` SDKs. | Instant router weight revert; **`<30s` rollback** |
| **Stage 4 — Verified Domain Core** | **Quarter 1** | Retire legacy code & compatibility shims; lock CI to `gift build --strict --verify-repro`; enable `GFTREC01` regression corpus & `std.reconcile` 3-way reconciliation. | Permanent CI proof + reconciliation gates |

### 5. Formal & Practical Consequences
* **Positive:** Gives risk-averse engineering organizations a concrete Day-1 entry point (`<5s` rollback) without requiring a rewrite; solves 90% of ecosystem needs via Boring-12 and the remaining 10% safely via `host_rust` without compromising MVS-2A or Wall 2.
* **Trade-offs & Mitigations:** Code inside `host_rust` is outside Wall 2's proof boundary. Mitigated by mandatory `Untrusted<T>` return wrapping, `gift_host_firewall` panic quarantine, and root-only `trusted_native.lock` approval.

### 6. Cross-References
* `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md` (§2–§3)
* `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md` (§1)
* **ADR-037** (4-Tier Quarantine), **ADR-040** (Phased Cutline), **ADR-042** (Root-Only FFI & Supply-Chain Security)

---

## ADR-042: Zero-RCE Supply-Chain Security

### 1. Context
Modern package ecosystems (npm `postinstall`, Python `setup.py`, Cargo `build.rs` and `proc-macro` crates) execute arbitrary, unsandboxed Turing-complete code on developer laptops and CI runners **merely by compiling or installing a dependency**. Worse, a seemingly pure string-formatting or date-parsing transitive dependency can silently open network sockets, read `~/.aws/credentials`, or exfiltrate `Secret<T>` environment variables at runtime.

Milestone 23 (Track 8) and Milestone 27 (Erratum HC-09) locked Gift's **Zero-RCE Package & Effect-Budget Security Model**, ensuring that compiling untrusted third-party `.gift` packages can never execute arbitrary host code and that runtime capabilities are statically bounded by monotonic attenuation.

### 2. Considered Options
1. **Option A — Cargo/npm-Style Build Scripts & Procedural Macros:** Allow third-party packages to ship `build.rs`, proc-macros, and arbitrary `.rs`/`.c` code, relying on post-hoc registry moderation.
2. **Option B — OS-Container Sandboxing Around Arbitrary Build Scripts:** Permit `build.rs`/proc-macros but attempt to wrap each build step in Linux namespaces/seccomp/Docker.
3. **Option C — Zero-RCE Build Model + Static Effect-Budget Monotonic Attenuation + `gift.lock` v2 Triple `BLAKE3` (Selected):** Ban all executable build hooks, proc-macros, and non-`.gift` payloads from packages; replace metaprogramming with air-gapped `P3.75` `const` in `gift-vm` (`with []`); enforce transitive capability attenuation statically in `gift.toml` + P2/P3 + Wall 2; pin packages with triple domain-separated `BLAKE3` digests in `gift.lock` v2.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Build Scripts & Proc-Macros) Was Rejected:**
  * *Compile-Time RCE:* Any typosquatted or compromised transitive dependency gains instant shell execution during `gift build` or `gift-lsp` background indexing.
  * *Non-Determinism:* Arbitrary build scripts probe host clocks, network endpoints, and OS state, breaking cross-OS bit-exact reproducibility (`gift build --verify-repro`).
* **Why Option B (Containerized Build Scripts) Was Rejected:**
  * *Cross-Platform Fragility & Latency:* Containerizing every package build fails on macOS/Windows developer workstations without heavy VM overhead, breaks sub-50ms dev ergonomics, and still fails to bound **runtime** capability escalation by transitive dependencies.

### 4. Locked Decision

#### 4.1 Zero-RCE Build Model (`gift-pkg/src/archive_guard.rs`)
* **Strict Package Payload Quarantine:**
  * **Zero `build.rs`**, **zero `proc-macro`**, and **zero install/prebuild hooks** (`E-SEC-PKG-EXEC-HOOK`).
  * **Zero non-`.gift` executable payloads:** `.rs`, `.c`, `.cpp`, `.sh`, `.so`, `.dylib`, `.dll`, and `.wasm` files inside registry packages are hard-rejected (`E-SEC-PKG-NON-GIFT-FILE`); symlinks and path-traversal entries are banned (`E-PKG-SYMLINK`).
* **Safe Built-In Metaprogramming Replacement:**
  * Value-first default trait synthesis (formerly `@derive`) runs as closed deterministic passes inside P0/P1 of the trusted `gift` binary.
  * Compile-time metaprogramming (`const fn`, `const if`, `const for`, read-only `std.reflect`, M32 Track 5) executes at **`P3.75`** inside the air-gapped **`gift-vm` Role 4** (`with []` pure effect set, zero filesystem/network/env I/O, fuel-bounded, `SafeBumpSlab`, cached via `BLAKE3("GIFT:CONST:V1\0")`).
* **Offline Sysroot Compilation & Root-Only FFI:**
  * Regular `.gift` packages compile directly through `P0–P7` + Wall 2 against the offline content-addressed sysroot (`$GIFT_HOME/sysroot/<SYSROOT_SHA256>/vendor`, `CARGO_NET_OFFLINE=true`, zero proc-macros in `gift-host-rt`).
  * Native L4/FFI bindings (`host_rust`) are strictly **root-workspace-only** via `trusted_native.lock` (`[workspace.policy] allow_ffi = true`). Transitive dependencies can **never** pull native FFI code (`E-SEC-TRANSITIVE-FFI`).

#### 4.2 Static Capability / Effect-Budget Monotonic Attenuation (`gift.toml`)
Every dependency edge in `gift.toml` declares an explicit capability budget:
```toml
[dependencies.acme_formatter]
version = "1.4.2"
zone = "B"            # "A" | "B" | "C" (default: "B")
allow_effects = []    # default: [] (pure — zero network, DB, FS, or clock)
allow_zone_a = false  # default: false
allow_ffi = false     # default: false (root-only)
```
* **Monotonic Transitive Attenuation Law:** For every dependency edge $U \to V$, the effective capability budget granted to $V$ can only shrink, never expand:
  $$B_{\text{eff}}(U \to V) \subseteq B_{\text{parent}}(U) \cap B_{\text{declared}}(U \to V)$$
  This eliminates transitive privilege smuggling: a pure dependency cannot transitively import an HTTP client.
* **Two-Level Static Enforcement (P2/P3 + Wall 2):**
  1. *Per-Edge Reachable Closure:* $E_{\text{reach}}(U \to V) \subseteq B_{\text{eff}}(U \to V)$.
  2. *Whole-Package Ceiling:* $E_{\text{actual}}(V) \cup E_{\text{trans}}(V) \subseteq B_{\text{root\_ceiling}}(V)$, preventing dead-code or hidden-path exfiltration. Violations fail closed with **`E-SEC-DEP-EFFECT-ESCALATION`** (or **`E-SEC-ZONE-A-EFFECT-VIOLATION`** for banned host effects in Zone A).
* **Callback & Handler Sealing:** Polymorphic callbacks (`fn() with [..e]`) are caller-delegated and safe; host effect constructors/capabilities are sealed in `std` (`PkgId(0)`) and root `app_host` (L4) so dependencies cannot forge effect handlers.
* **Independent Verification:** Wall 2 (`gift-verifier`, `{syn, sha2}` only) verifies `core_m0::pkg_<name>::*` against `CoreM0CapTable` (`#![no_std]`, `-F unsafe_code`, banned `std::net`/`fs`/`env`/`process`/`ffi`/`extern`), complemented by `cap_audit.rs` on `data_m1`/`dist_m2` modules (`E-TCB-CAP-BREACH`).

#### 4.3 `gift.lock` v2 Triple `BLAKE3` Pinning, MVS Resolution & HC-09 Crypto Split
* **Dependency Resolution & Diamond Isolation:**
  * Strict **SemVer 2.0 + Minimal Version Selection (MVS)** with PubGrub-style incompatibility explanations (`E-PKG-CONFLICT`).
  * Default: strictly 1 version per package name. Optional root-explicit `[workspace.policy] allow_major_split = ["pkg"]` assigns distinct `PkgId(name, major)` and mangled namespaces (`pkg_<name>_v<major>`). Because the Ordered Covered-Type Orphan Rule is keyed by full `PkgId = (PkgName, Major)`, `foo@1::T` and `foo@2::T` are nominally disjoint with zero coherence collisions (`E-COH-OVERLAP`).
* **Triple Domain-Separated `BLAKE3` Pinning per Package (`gift.lock` v2):**
  Every locked package records three independent `BLAKE3` digests framed with normalized prefix-free domain tags (`GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`, Erratum HC-03):
  1. **`source_tree_blake3`** (`GIFT:PKG:TREE:V1\0`): Canonical sorted POSIX Merkle tree of all `.gift` source files.
  2. **`gfi1_iface_blake3`** (`GIFT:PKG:GFI1:V1\0`): Canonical `GFI1 v2` binary interface digest.
  3. **`effect_budget_blake3`** (`GIFT:PKG:BUDGET:V1\0`): Canonical serialization of declared `zone` and `allow_effects`.
* **HC-09 Cryptographic Split Reconciliation:** To keep Wall 2 (`gift-verifier`) strictly on `{syn, sha2}` with zero `blake3` dependency, `gift.lock` v2 uses **`BLAKE3`** for package archive/tree/budget/tzdb/unicode digests and **`SHA-256`** strictly for Wall 2-verified `iface_sha256` and `sysroot_sha256` (aligning with `04_WALL2_WIRE_CRYPTO_REGISTRY.md`).
* **Fail-Closed Drift & Audited Capability Upgrades:** Any mismatch against `gift.lock` v2 fails closed (`E-LOCK-DRIFT` / `E-LOCK-BUDGET-DRIFT`). Upgrading a dependency's effect budget (e.g., from `[]` to `[Net]`) is blocked during routine builds and requires an explicit human-audited command: **`gift lock --audit-caps`**.

### 5. Formal & Practical Consequences
* **Positive:** Eliminates compile-time RCE across the entire `.gift` package ecosystem; makes silent capability escalation by transitive dependencies statically impossible; guarantees offline hermetic builds and bit-exact cross-OS reproducibility.
* **Trade-offs & Mitigations:** Third-party pure `.gift` packages cannot ship arbitrary native C/Rust extensions directly. Teams needing native libraries integrate them explicitly at the workspace root via `host_rust` + `trusted_native.lock` (ADR-041), making native trust boundaries 100% explicit and auditable.

### 6. Cross-References
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (§3 SHA-256 vs BLAKE3 Registry & Domain Tag Grammar)
* `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (HC-03, HC-09)
* `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 5 `P3.75` Air-Gapped `const`)
* **ADR-037** (4-Tier Quarantine), **ADR-039** (Law #4 SLSA L3/L4), **ADR-041** (`host_rust` Root-Only FFI)
