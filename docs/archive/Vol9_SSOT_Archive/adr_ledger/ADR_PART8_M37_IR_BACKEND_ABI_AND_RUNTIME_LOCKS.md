# Gift v1.0 Master Architecture Decision Record (ADR) Encyclopedia
## Part 8: M37 IR, Backend, ABI, Binary Hardening & Runtime Execution Locks (ADR-063 – ADR-072)

**Document Status:** Architecture-Frozen, Adversarially Hardened Single Source of Truth (SSOT)  
**Spec Coverage:** Milestone 37 IR, Backend, ABI & Runtime Execution Architecture Locks (closing the entire lowering pipeline from surface syntax through `L0-HIR` / `L1-CIR` / `L1-MemIR` / `M0-ANF`, `Rust-0` + pluggable future backends, release binary hardening + offline `GFTSPAN2`, Salsa 2022 `GFI1 v2` incrementalism, zero-vtable `coherent handle` erasure, `PersistedCps<S>` + `GSP2`, exact Zone A memory/stack-bound ABI, dual-mode `tokio`/`SimRuntime` + `GFTREC01`, and `gift-vm` `GFVM1`)  
**Scope:** Pure Design Documentation (Zero Rust Implementation) — 5-Tier Target-Independent IR Ladder, `Rust-0 -> rustc -> LLVM` v1.0 Production Backend, Pluggable Multi-Backend Contract (`Cranelift`, `C23` Path C DDC, `Wasm32`, Polyglot SDKs), Binary IP Reality & Hardened Release Stripping + Offline `GFTSPAN2` Symbol Server, Salsa 2022 4-Hash Early-Cutoff (`GFI1 v2`) & From-Scratch Equivalence, Selective Monomorphization & Zero-Vtable `coherent handle` Erasure, `PersistedCps<S>` State-Machine Splitting & `GSP2` Wire Frame Layout, Exact Memory Layout / Niche Optimization / 24B `CoreErr` / Zone A Stack-Bound Calculus, Dual-Mode `tokio`/`SimRuntime` Structured Concurrency & `GFTREC01` Flight Recorder, and `gift-vm` (`GFVM1` 16B Register ISA) 4-Role Unification  
**Companion Specifications:** `00_SUPREME_AUDIT_CONSTITUTION.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `05_GIFT_VM_GFVM1_SPEC.md`, `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md`, `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md`, `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md`, `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `21_GOD_TIER_FIRST_CLASS_TEST_AND_DST_DSL.md`, `23_GOD_TIER_POLYGLOT_FFI_WASM_AND_EMBEDDED.md`, `ADR_PART1..PART7`

---

## Executive Index of Part 8 Decisions

| ADR ID | Decision Title | Core Locked Invariant | Primary Milestone Locks |
| :--- | :--- | :--- | :--- |
| **ADR-063** | 5-Tier Target-Independent IR (`CST/AST` $\to$ `L0-HIR` $\to$ `L1-CIR` $\to$ `L1-MemIR` $\to$ `M0-ANF`) | Strict 5-tier target-independent IR pipeline with deterministic `BTreeMap` / `GlobalDefId` ordering, lossless `SpanId(u32)` provenance, and zero Rust/LLVM leakage; decouples semantic checking, MVS-2A borrow lowering, Wall 2 verification, `gift-vm`, and codegen | M20–M21, M27, M37 |
| **ADR-064** | `Rust-0 -> rustc -> LLVM` as v1.0 Production Backend vs. Direct LLVM IR Emission | Emits boring, explicit, zero-proc-macro `Rust-0` (`#![no_std] -F unsafe_code` `core_m0`) so Wall 2 `{syn, sha2}` audits source directly, `rustc` borrowck provides independent defense-in-depth, and Anti-NIH crates (`tokio`/`axum`/`sqlx-core`/`aws-lc-rs`) run natively with zero C-ABI glue | M21, M27 (`ADR-027`), M37 |
| **ADR-065** | Pluggable Future Backends from `L1-MemIR`/`M0-ANF` (`Cranelift`, `C23` Path C DDC, `Wasm32`, SDKs) | `CodegenBackend` consumes strictly target-independent `L1-MemIR` + `M0-ANF` + `GFI1 v2`; unlocks `Cranelift` fast dev/Path B DDC, freestanding `C23` (`<stdckdint.h>`) Path C DDC & MCUs, `Wasm32`/WASI P2 (64 KB stack), and zero-drift TS/Python/Go/Swift/Kotlin SDKs | M26 (`ADR-039`), M34 (`23_...md`), M37 |
| **ADR-066** | Binary IP Protection, Decompilation Reality (Ghidra/IDA) & Hardened Release Stripping + Offline `GFTSPAN2` | Honest rejection of snake-oil native obfuscation (true IP lives server-side or inside Nitro/TDX/SEV-SNP TEEs); `--release` strips all DWARF/symbols/paths/panic strings (`-C strip=symbols -C debuginfo=0 -C panic=abort`), emitting 24B numeric `CoreErr` only and detaching Cosign-signed `GFTSPAN2` to an offline symbol server | M20, M26, M27 (`NC-04`), M37 |
| **ADR-067** | Salsa 2022 4-Hash Early-Cutoff (`GFI1 v2`) Incremental Compilation & From-Scratch Equivalence | Per-path `ModuleSlot` + `Durability::{HIGH,MEDIUM,LOW}` + 4-hash `GFI1 v2` firewall (`export_sig`, `type_layout`, `spec_contract`, `impl_body`) cuts off downstream `P1..P6` on body edits in `<5ms`; `--verify-repro` guarantees bit-exact `BLAKE3` equivalence with from-scratch builds | M21 (`ADR-028`), M23, M37 |
| **ADR-068** | Selective Monomorphization & Zero-Vtable `coherent handle` Erasure vs. Dynamic Dispatch | Ordered Covered-Type Orphan Rule + P1.5 Polymorphic Recursion Check erase 100% of `coherent handle` dictionaries in Zone A (`0` vtables); 3-layer deduplication (`N`-erased `kernels`, runtime-scale `ScaledI64`, phantom erasure + `>40`-op wrapper split) defeats code bloat | M23, M33 (`ADR-043`), M37 |
| **ADR-069** | `PersistedCps<S>` State-Machine Splitting & `GSP2` Deterministic Wire Frame Layout | ~600-LOC ANF lowering into flat `loop { match __bb }` trampolines over live `Option<T>` slots with stable RPO `v_state` and SCC-only `Box`; serializes strictly to `GSP2` (64B LE header + `CpsTenantHeader` MAC + RFC 8949 CDE `GFCBOR1` + 32B `BLAKE3`, never confused with `GFTSPAN2`) | M21, M23, M27 (`NC-04`), M33 (`ADR-044`), M37 |
| **ADR-070** | Exact Memory Layout, Niche Optimization, 24B `CoreErr` & Static Worst-Case Stack-Bound Calculus (Zone A) | Deterministic alignment-descending + niche-packed layout, `#[repr(C)]` 24B zero-padding `CoreErr`, 32B `StepCtx`, `<=64B` `StepDecision`, zero-`unsafe` SoA `BoundedMap` (`NonZeroU16` niche), double-buffered heap `step()` ABI, and `-O0`-safe DAG DP proving `max_stack_bytes(step) <= 16 KB` in Wall 2 | M21, M23, M27 (`ADR-024`, `NC-03`), M37 |
| **ADR-071** | Dual-Mode `tokio` / `SimRuntime` Bit-Exact Structured Concurrency Scheduler & `GFTREC01` Flight Recorder | Zero-orphan `std.conc` combinators with mandatory loser drain (`R-Cancel-Drop` $\to$ `OneShotLease`/`Chan::drop`/E2 fence $\to$ LIFO Saga); `ProdRuntime` (`tokio` + 5-phase shutdown) shares exact semantics with single-threaded `SimRuntime` (`EventPQ` + `ChaCha8Rng` + `ddmin_dst`) and wait-free `rtrb` `GFTREC01` replay | M20, M23, M26, M34 (`21_...md`), M37 |
| **ADR-072** | `gift-vm` (`GFVM1` 16B Register ISA) as Unified `<50ms` Dev Loop, Air-Gapped `P3.75 const` Sandbox & Path C DDC Oracle | `#![forbid(unsafe_code)]` 16B `#[repr(C)]` register VM over flat `u32` windows sharing `gift-core-axioms::kernels` with AOT; weighted block+intrinsic fuel with static `WCF_upper` DP, `SafeBumpSlab` (~3ns reset), `GFPLG1` hot-reload, air-gapped `P3.75 const`, and Path C zero-`rustc` DDC oracle | M26 (`ADR-020`), M27 (`ADR-026`), M37 |

---

## ADR-063: 5-Tier Target-Independent IR (`CST/AST` $\to$ `L0-HIR` $\to$ `L1-CIR` $\to$ `L1-MemIR` $\to$ `M0-ANF`) vs. Direct AST-to-Rust or Direct-to-LLVM-IR

* **Status:** Locked (Milestone 37 Compiler IR Pipeline SSOT; formalizes the internal compiler architecture underlying `ADR-021`, `ADR-026`, `ADR-027`, and `ADR-028`)
* **Milestone Lineage:** M20–M21 (10-crate / 15-crate compiler pipeline `P0..P8`, `CirBody`, `gift-memir`, `M0-ANF`) $\rightarrow$ M27 (`gift-vm` `GFVM1` compiling directly from `L1-CIR`) $\rightarrow$ M35–M36 (Flow-SMT $\Phi$, ACI error unions, `Design.reenter<S>`, 6-engine Wall 1) $\rightarrow$ M37 (Frozen 5-Tier Target-Independent IR contract & invariants)
* **Primary Diagnostics:** `E-ICE-IR-VERIFY`, `E-MEM-MOVE-AFTER-USE`, `E-TYP-POLY-RECURSION`, `E-ZON-UNBOUNDED-CAP`, `E-VER-WALL2-REJECT`
* **Wall-2 TCB Impact:** `+0 LOC` (Wall 2 inspects only the final `M0-ANF` Rust-0 emission via `syn` + `GFC1 v2`, never internal compiler IR data structures)

### 1. Context
Gift v1.0 must simultaneously satisfy five demanding compiler missions from a single source program:
1. **Sub-30ms Incremental IDE/LSP Feedback:** Fast type, effect, and flow-SMT checking without regenerating downstream code.
2. **Sub-50ms Local Execution & Air-Gapped `P3.75 const`:** Executing pure and effectful Gift code directly inside `gift-vm` without touching `rustc` or LLVM.
3. **6-Engine Formal Verification & Dual-Wall Proof Checking:** Extracting exact Verification Conditions (VCs), flow-sensitive path facts ($\Phi$), and `M0-ANF` DAGs for Wall 1 (`gift-verify`) and independent Wall 2 (`gift-verifier`).
4. **Zero-Borrow-Checker-Failure `Rust-0` Emission:** Lowering Gift's MVS-2A value semantics, `CowArc` copy-on-write, `split_at_mut`, `PersistedCps<S>`, and `coherent handle` erasure into boring `Rust-0` that *never* leaks `rustc E0382`/`E0499`/`E0502` borrow errors to Gift users.
5. **Multi-Backend Longevity:** Supporting future `Cranelift`, `C23` (Path C DDC), `Wasm32`, and polyglot SDK backends without rewriting typechecking, verification, or MVS-2A ownership analysis.

### 2. Considered Options
1. **Option A — Direct AST-to-Rust Transpiler (Single-Pass Transpilation):** Parse Gift AST, run a lightweight typechecker, and pretty-print Rust directly from the AST.
2. **Option B — Direct AST-to-LLVM-IR Monolith (Clang/Swift-Pre-SIL Style):** Lower typed Gift AST straight into LLVM IR SSA bitcode.
3. **Option C — 5-Tier Target-Independent IR Ladder (`Tier 0 CST/AST` $\to$ `Tier 1 L0-HIR` $\to$ `Tier 2 L1-CIR` $\to$ `Tier 3 L1-MemIR` $\to$ `Tier 4 M0-ANF`) (Selected):** Progressive, invariant-enforcing lowering where each tier eliminates a strict class of syntactic/semantic complexity and carries a standalone structural verifier.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Direct AST-to-Rust Transpiler) Was Rejected:**
  * *Borrow-Checker Leakage & MVS-2A Failure:* Without a dedicated `L1-MemIR` pass performing value-first ANF hoisting, two-phase `DecisionTree` lowering, and `CowArc` mutation scoping, generated Rust routinely triggers unexplainable `rustc` borrow-checker rejections (`E0499`/`E0502`) on legal Gift code (e.g., `list.push(list.len())`).
  * *Impossible `gift-vm` & Path C DDC:* A Rust-only transpiler cannot execute `P3.75 const` or `<50ms` `gift run --dev` without invoking `rustc`, nor can it run a zero-`rustc` Path C differential oracle (Law #4).
  * *Unsound Verification:* Extracting SMT VCs from raw surface AST with desugared `|>`, `_` placeholders, `catch`, and `when` guards creates massive semantic drift between what Wall 1 proves and what codegen emits.
* **Why Option B (Direct AST-to-LLVM-IR) Was Rejected:**
  * *Semantic Erasure Too Early:* LLVM IR erases typestates, `OneShotLease`, `Secret<T>` TINI boundaries, `BoundedMap` ground axioms, and `PersistedCps<S>` yield points, making Wall 1 VC extraction, static stack-bound DP, and `GSP2` frame splitting virtually impossible.
  * *Catastrophic Wall 2 TCB:* Auditing LLVM IR in Wall 2 would require trusting an LLVM parser + target-specific lowering (~500k+ LOC), destroying Gift's `{syn, sha2}` TCB constitution (Law 12).

### 4. Locked Decision

#### 4.1 The 5-Tier Target-Independent IR Architecture
Every compiler pass operates on deterministic `BTreeMap`-ordered arena tables indexed by dense `u32` IDs (`GlobalDefId`, `LocalId`, `BlockId`, `SpanId`), with `clippy::disallowed_types` banning `HashMap`/`HashSet` across all compiler crates to guarantee bit-exact reproducible IRs.

```text
  .gift source
       │  P0.0 / P0.5 (gift-syntax: LL(2) + Two-Sided Semi + TriviaMap)
       ▼
  [Tier 0] CST / Surface AST  ──► gift fmt, gift doc, syntax diagnostics
       │  P1.0 (Name resolution, desugar |>, 1-level _, named args, catch, std.prelude)
       ▼
  [Tier 1] L0-HIR (High-Level Desugared IR) ──► P1.5..P3 Type/Effect/Flow-SMT/Coherence
       │  P3.5 / P3.75 (Monomorphization plan, P3.75 const eval, coherent handle resolution)
       ▼
  [Tier 2] L1-CIR (Typed Core IR / CirBody) ──┬──► gift-vm (GFVM1: <50ms dev, const, plugins, Path C)
       │                                      ├──► P4/P5 Causal UI DAG & Wall 1 VC extraction
       │  P4.5 (gift-memir: MVS-2A, CowArc, DecisionTree, PersistedCps split, stack DP)
       ▼
  [Tier 3] L1-MemIR (Explicit Memory & Ownership CFG) ──┬──► Zone B/C Rust-0 / Cranelift / Wasm32
       │  P6.5 (Zone A ANF flattening, 5-shape 3-address DAG, zero loops/closures)
       ▼
  [Tier 4] M0-ANF (Verified Zone A Flat ANF) ──┬──► Zone A core_m0 Rust-0 -> Wall 2 ({syn, sha2})
                                               └──► Future C23 Path C DDC / Bare-Metal Emitter
```

#### 4.2 Exact Tier Contracts & Eliminated Complexity
| IR Tier | Crate Owner | Eliminated Surface Constructs | Preserved Invariants & Metadata | Primary Consumers |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 0: `CST/AST`** | `gift-syntax` | Whitespace/comments factored into sidecar `TriviaMap`; virtual `Semi` normalized | 100% lossless round-trip fidelity; exact byte spans | `gift fmt`, `gift doc`, `P1.0` |
| **Tier 1: `L0-HIR`** | `gift-ir` | `\|>`, 1-level `_`, named args (`:`), `??`, `..SubErr`, `spec Name` desugaring | Resolved `GlobalDefId`s, explicit `ReturnClause`/`WithClause`, `SpanId(u32)` | `gift-check` (`P1.5..P3`), `GFI1 v2` |
| **Tier 2: `L1-CIR` (`CirBody`)** | `gift-ir` | Polymorphic `coherent handle` dicts resolved; `P3.75 const` folded; `TypeId`-sorted ACI error unions (`nf(E)`) | Fully monomorphized/erased types, SSA flow-facts $\Phi$, `ZoneMask`, `HostFeatureSet` | `gift-vm`, `gift-verify`, `gift-causal` |
| **Tier 3: `L1-MemIR`** | `gift-memir` | Implicit MVS-2A copies; high-level `match`; `PersistedCps` yields | Explicit `Move`/`Borrow`/`MutBorrow`/`CowMakeMut`/`Drop`, Maranget two-phase `DecisionTree`, flat `__bb` CPS frames, `LARGE_VAL_THRESHOLD = 128B` ref lowering | `gift-codegen-rust` (Zone B/C), future `Cranelift`/`Wasm32` |
| **Tier 4: `M0-ANF`** | `gift-memir` | Loops (replaced by `BoundedFold`), closures, `?`, nested expressions, `alloc` | Strict 5-shape 3-address acyclic DAG (`LetVal`, `LetCall`, `LetField`, `Branch`, `Ret`), `OneShotLease<StepCap>` linearity, `-O0` stack bound $\le 16\text{ KB}$ | `core_m0` `Rust-0` $\to$ Wall 2 `gift-verifier`, future `C23` |

#### 4.3 Mandatory Inter-Tier Verifier Gate (`ir_verify`)
In debug and CI builds (`GIFT_VERIFY_IR=1`), an $O(N)$ structural verifier runs at every tier boundary (`E-ICE-IR-VERIFY`):
1. Every `LocalId` in `L1-CIR` / `L1-MemIR` / `M0-ANF` has a resolved concrete `TypeId` (zero unresolved inference variables `?T`).
2. Every `SpanId(u32)` maps to a valid `.gift` source span in the `GFTSPAN2` builder (zero synthetic `0` spans on fallible ops).
3. `M0-ANF` strictly satisfies acyclicity (zero backward CFG edges), zero heap-allocating types, and exact 5-statement-shape conformance before reaching `P7`.

### 5. Formal & Practical Consequences
* **Formal:** Establishes a clean simulation relation $\llbracket \text{L0-HIR} \rrbracket \equiv \llbracket \text{L1-CIR} \rrbracket \equiv \llbracket \text{L1-MemIR} \rrbracket \equiv \llbracket \text{M0-ANF} \rrbracket$ verifiable via 3-way differential testing (`gift-vm` at `L1-CIR` vs. `Rust-0`/LLVM at `L1-MemIR`/`M0-ANF` vs. `Cranelift`), with zero backend-specific leakage into the typechecker or prover.
* **Practical:** Each compiler crate stays small, testable, and decoupled; `gift-lsp` stops at `L0-HIR`/`L1-CIR` (`<30ms`), `gift dev` stops at `L1-CIR` $\to$ `gift-vm` (`<50ms`), and only `gift build --release` pays for full `L1-MemIR` $\to$ `Rust-0` $\to$ LLVM optimization.

### 6. Cross-References
* `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Core calculus & lowering soundness)
* `05_GIFT_VM_GFVM1_SPEC.md` (`L1-CIR` $\to$ `GFVM1` bytecode compilation)
* **ADR-021** (3-Zone Stratification), **ADR-026** (`gift-vm`), **ADR-027** (Compile-to-Rust-0), **ADR-064** (`Rust-0` Backend), **ADR-065** (Pluggable Backends)

---

## ADR-064: `Rust-0 -> rustc -> LLVM` as v1.0 Production Backend vs. Direct LLVM IR Emission (Wall 2 `syn` + Borrow-Checker Defense-in-Depth + Anti-NIH Crate Ecosystem)

* **Status:** Locked (Milestone 37 Production Backend Lock; deepens and hardens `ADR-027` and `ADR-037` with exact `Rust-0` emission invariants and borrow-checker immunity rules)
* **Milestone Lineage:** M20–M21 (10-crate `gift-codegen-rust` + 5 `rustc` borrow-checker trap fixes + Fast-Build 3-pillar pipeline) $\rightarrow$ M27 (`ADR-027` Compile-to-Rust-0 + Lazy Toolchain Packs) $\rightarrow$ M37 (Final `Rust-0` specification & Wall 2 / Anti-NIH defense-in-depth proof)
* **Primary Diagnostics:** `E-BUILD-001`, `E-ICE-RUST0-BORROWCK`, `W-BUILD-001`, `W-CODEGEN-LARGE-FRAME`
* **Wall-2 TCB Impact:** **Enables the entire `{syn, sha2}` Wall 2 TCB** (eliminating ~500,000+ LOC of LLVM IR parsing from Wall 2)

### 1. Context
Every new compiled systems/backend language faces a watershed v1.0 backend choice: emit LLVM IR directly (via `inkwell`/`llvm-sys` or C++ bindings) or compile to a minimal, explicit, machine-generated subset of Rust (`Rust-0`) compiled by a pinned `rustc` toolchain. While direct LLVM IR emission is romanticized as "more real," Gift's unique constraints—independent Wall 2 proof checking (`{syn, sha2}`), zero-`unsafe` Zone A memory safety, and a production Boring-12 ecosystem (`tokio`, `axum`, `sqlx-core`, `aws-lc-rs`, `rustls`, `opentelemetry-rust`, `rtrb`, `minicbor`)—make the backend choice a first-order architectural determinant of both soundness and time-to-production.

### 2. Considered Options
1. **Option A — Direct LLVM IR Emission (`L1-MemIR -> LLVM IR -> lld`):** Link `libLLVM` into `gift`, emit LLVM bitcode directly, and write C-ABI shims to call networking, TLS, and SQL libraries.
2. **Option B — Direct Machine-Code Backend (`L1-MemIR -> Cranelift` Only):** Use Cranelift as the sole production backend, forfeiting LLVM's peak optimization and Rust crate interop.
3. **Option C — `Rust-0 -> rustc -> LLVM` as v1.0 Production Backend (Selected):** Emit a strictly constrained, zero-proc-macro, deterministic subset of Rust (`Rust-0`), paired with `gift-vm` for `<50ms` dev loops and `L1-MemIR` cleanly decoupling future backends (`ADR-065`).

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Direct LLVM IR Emission) Was Rejected:**
  * *Destroys Wall 2 `{syn, sha2}` TCB:* Auditing `core_m0` directly at LLVM IR level would force Wall 2 to parse and verify LLVM SSA + `getelementptr` + `undef`/`poison` semantics—expanding Wall 2 by 100x+ and introducing massive soundness risk.
  * *50+ Person-Years of Anti-NIH Plumbing:* Rebuilding or C-ABI-wrapping async HTTP/2, TLS 1.3 (`rustls`/`aws-lc-rs`), PostgreSQL binary wire protocol (`sqlx-core`), OTel tracing, and `rtrb` wait-free queues violates **ADR-037 (Wheel-First Anti-NIH Constitution)**.
  * *Loss of Borrow-Checker Defense-in-Depth:* A bug in `gift-memir` emitting an aliasing mutable reference or use-after-move to LLVM IR silently compiles into Undefined Behavior (`noalias` miscompilation).
  * *Binary Bloat & Maintenance Burden:* Linking `libLLVM` swells the `gift` binary by 80–150 MB and ties compiler releases to volatile LLVM C++ API churn.
* **Why Option B (Cranelift-Only Production Backend) Was Rejected:**
  * *Peak Throughput Gap:* Cranelift intentionally trades 15–30% peak throughput (missing LLVM's aggressive auto-vectorization, PGO/LTO, and interprocedural SROA) for fast compile speed—unacceptable for HFT (`<1µs` `in_place`) and high-QPS payment gateways.

### 4. Locked Decision

#### 4.1 Exact Definition of the `Rust-0` Target Subset
`gift-codegen-rust` emits **boring, explicit, macro-free `Rust-0`**—never idiomatic hand-written Rust:
1. **Zero Proc-Macros Across All Tiers:** Generated `Cargo.toml` pulls **zero** proc-macro crates (`no serde_derive`, `no tokio-macros`, `no sqlx-macros`, `no syn`/`quote` in user builds), eliminating 15–25s of serial proc-macro compilation.
2. **Zone A `core_m0` Strict Isolation:** Emitted as a standalone `#![no_std]` crate with `#![forbid(unsafe_code)]`, `#![deny(warnings)]`, zero `extern crate alloc`, zero `use` wildcard imports, flat `M0-ANF` 5-shape statements, and only `gift-core-axioms` as a dependency.
3. **5 Locked Borrow-Checker Immunity Lowerings (`gift-memir` $\to$ `Rust-0`):**
   * *Value-First ANF Hoisting:* Every call argument that reads a mutated receiver (e.g., `list.push(list.len())`) is hoisted into a unique `_sN` SSA temporary *before* taking `&mut list`, eliminating two-phase borrow failures.
   * *Two-Phase Maranget `DecisionTree`:* Non-leaf `match` tests inspect strictly via shared `&T` references; ownership moves/destructures occur atomically at `Leaf` nodes.
   * *Scoped `CowArc::make_mut` & Polonius-Guard Lowering:* Mutations on `CowArc` live inside tight lexical `{ ... }` scopes so NLL borrow lifetimes terminate immediately without triggering pre-Polonius conditional-return borrow rejection.
   * *Explicit `drop(_sN)` & `&mut *_sN` Reborrowing:* Every non-`Copy` SSA binding has deterministic drop points and explicit reborrows (`&mut *_sN`) at call sites; HOFs take `&mut E` for `FnMut` and ban `FnOnce` in loops (`E_FN_ONCE_IN_LOOP`).
   * *Zero-Leakage Diagnostic Firewall:* If an internal compiler bug ever causes `rustc` to reject generated `Rust-0`, `gift` intercepts `rustc`'s JSON error and wraps it as **`E-ICE-RUST0-BORROWCK`** with the original `.gift` `GFTSPAN2` span—never dumping raw `.rs` paths or `_sN` internals to users.

#### 4.2 Three-Pillar Defense-in-Depth & Fast-Build Reconciliation
| Pillar | Mechanism | Concrete Guarantee |
| :--- | :--- | :--- |
| **1. Wall 2 `syn` Auditability** | `gift-verifier` (`{syn, sha2}`) re-parses emitted `core_m0/src/lib.rs` directly | Independent VC re-extraction + `ast_fn_sha256` binding + `GFC1 v2` check with `+0` LLVM TCB |
| **2. `rustc` Borrowck Second Opinion** | `rustc` typechecks and borrow-checks every emitted `Rust-0` crate (`-F unsafe_code`) | Any `gift-memir` aliasing/use-after-move bug is caught as a compile-time ICE, **never silent UB** |
| **3. Anti-NIH Native Crate Ecosystem** | `gift-host-rt` links `tokio`, `axum`, `sqlx-core`, `aws-lc-rs`, `rustls`, `rtrb`, `minicbor` directly | Zero C-FFI marshaling overhead; 100% LLVM LTO/monomorphization across Gift + Rust host runtime |
| **4. Dev-Speed Neutralization** | `<50ms` `gift-vm` dev loop + effect-pruned `HostFeatureSet` + empty-crate elision + Tier-0 direct `rustc` bypass + `$GIFT_HOME/target-cache/<ABI_KEY>` + `mold`/`lld` | Tier-0 warm `<=250ms`, Tier-2 DST `<=800ms`, Tier-3 prod service warm `<=1.2s` (`<=450ms` w/ dev `dylib`+`mold`) |

#### 4.3 Pinned Reproducible Toolchain Isolation
* Release/CI builds (`--release`, `--verify-repro`) pin exact `rust-toolchain.toml` (`channel = "1.90.0"`, `profile = "minimal"`), enforce Cargo `--locked` (`E-BUILD-001` on drift), isolate `target/rust-release/` from `$GIFT_HOME/target-cache/`, and set `CARGO_INCREMENTAL=0`, `SOURCE_DATE_EPOCH=0`, `codegen-units = 1`, `panic = "abort"`, and `--remap-path-prefix`.

### 5. Formal & Practical Consequences
* **Formal:** Turns `rustc` from a mere transpiler target into a **zero-cost independent memory-safety theorem prover** backing `gift-memir`, while preserving Wall 2's tiny `{syn, sha2}` TCB.
* **Practical:** Gift v1.0 ships on Day 1 with world-class LLVM x86_64/ARM64/musl codegen, production TLS/HTTP/PostgreSQL/OTel adapters, and `<50ms` inner-loop DX via `gift-vm`.

### 6. Cross-References
* `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md` (5-crate core & Anti-NIH crate table)
* `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md` (Distroless musl & reproducible builds)
* **ADR-027** (Compile-to-Rust-0 & Lazy Toolchain Packs), **ADR-037** (Anti-NIH), **ADR-063** (5-Tier IR), **ADR-065** (Pluggable Future Backends)

---

## ADR-065: Pluggable Future Backends from `L1-MemIR`/`M0-ANF` (`Cranelift` Fast Dev, `C23` Path C DDC, `Wasm32`, Multi-Language SDK Generators)

* **Status:** Locked (Milestone 37 Multi-Target & Longevity Contract; operationalizes `ADR-039` Law #4 DDC and `23_GOD_TIER_POLYGLOT_FFI_WASM_AND_EMBEDDED.md`)
* **Milestone Lineage:** M26 (Fundamental Law #4 3-way Diverse Double-Compiling — ADR-039) $\rightarrow$ M34 (`23_...md` Polyglot FFI, Wasm Component Model & Embedded) $\rightarrow$ M37 (Frozen `CodegenBackend` IR contract & 4 pluggable backend targets)
* **Primary Diagnostics:** `E-DIFF-MISMATCH`, `E-TARGET-UNSUPPORTED-EFFECT`, `E-MEM-STACK-OVERFLOW`, `E-WIRE-SCHEMA-DRIFT`
* **Wall-2 TCB Impact:** `+0 LOC` (all backends preserve the exact `GFCBOR1`/`GSP2` behavioral semantics verified on `core_m0`)

### 1. Context
Choosing `Rust-0 -> rustc -> LLVM` for v1.0 (`ADR-064`) must **never** lock Gift into being "a Rust preprocessor" forever. Four strategic engineering forces require clean, pluggable backends consuming `L1-MemIR`, `M0-ANF`, and `GFI1 v2` directly:
1. **Ultra-Fast Native Dev & Path B DDC (`Cranelift`):** Sub-second native debug builds without LLVM's heavy optimization pipeline, plus an independent codegen backend for Diverse Double-Compiling (Law #4).
2. **Zero-`rustc` Path C DDC & Ultra-Constrained Embedded (`C23`):** Breaking the shared `rustc` front-end/MIR TCB for high-assurance `core_m0` verification, and targeting bare-metal automotive/avionics MCUs where only qualified C23 compilers (GCC/Clang/CompCert) exist.
3. **Browser UI & Edge Compute (`Wasm32` / WASI Preview 2):** Running Pass-5 Causal UI (`std.ui`) and edge-sandboxed Zone A/B logic directly in browsers and Cloudflare/Fastly WASI runtimes with 64 KB stack budgets.
4. **Zero-Drift Polyglot Client SDKs (`TS`, `Python`, `Go`, `Swift`, `Kotlin`):** Eliminating hand-maintained API clients and schema drift across mobile/web/data-science teams consuming Gift backend services.

### 2. Considered Options
1. **Option A — Hard-Code `Rust-0` Assumptions Throughout the Compiler:** Let `gift-check` and `gift-memir` embed Rust crate paths, `syn::Ident`s, and `rustc`-specific attributes directly into IR nodes.
2. **Option B — Ship All 5 Native Backends Simultaneously in v1.0:** Build custom Cranelift, C23, Wasm32, and LLVM emitters before v1.0 launch.
3. **Option C — Freeze Target-Independent `CodegenBackend` Contract over `L1-MemIR` + `M0-ANF` + `GFI1 v2` in v1.0, Shipping `Rust-0` + `gift-vm` + `rustc_codegen_cranelift` + `Wasm32` (via `rustc`) + SDK Gen Now, and Direct `C23`/CLIF Backends Plug-In Ready Post-v1.0 (Selected):** Enforce strict target-independence at `L1-MemIR`/`M0-ANF` today so every future backend drops in with zero front-end or verifier changes.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Rust-Coupled IR) Was Rejected:**
  * *Permanent Lock-In & Broken Law #4 DDC:* Coupling IR to `rustc` prevents ever emitting `C23` or direct CLIF, leaving the shared `rustc` front-end as an unbreakable single point of failure.
* **Why Option B (All 5 Custom Backends in v1.0) Was Rejected:**
  * *Violates ADR-040 (Ruthless Phased Cutline):* Writing and maintaining 5 native codegens simultaneously multiplies compiler bugs by 5x and delays v1.0 by 18+ months for zero Day-1 user benefit.

### 4. Locked Decision

#### 4.1 The Target-Independent `CodegenBackend` Trait Contract
Every backend consumes **strictly** the frozen tuple `(MemIrCrate, Option<M0AnfCrate>, Gfi1Summary, TargetSpec)` and emits `(ArtifactBundle, GftSpan2Table)`:
* **Zero Rust Leakage in IR:** `L1-MemIR` and `M0-ANF` contain zero `syn` types, zero `Cargo.toml` metadata, and zero `std::*` Rust paths; all primitive ops are canonical Gift opcodes (`CheckedAdd`, `DivEuclid`, `BoundedMapGet`, `GfcborEncode`, `CpsYield`).
* **Effect-Capability Target Gate:** Each `TargetSpec` declares its supported `HostFeatureSet`; using an unsupported host capability (e.g., `std.fs` on `wasm32-browser`) fails cleanly at `P3` with **`E-TARGET-UNSUPPORTED-EFFECT`**.

#### 4.2 Pluggable Backend Matrix (v1.0 & Post-v1.0)
| Backend Target | IR Input | v1.0 Status | Role & Key Engineering Invariant |
| :--- | :--- | :--- | :--- |
| **`Rust-0 -> rustc -> LLVM`** | `L1-MemIR` + `M0-ANF` | **Default Prod (Path A)** | Peak `-O3`/LTO performance, Wall 2 `{syn, sha2}` audit, native Boring-12 crate ecosystem |
| **`Cranelift`** | `Rust-0` (`rustc_codegen_cranelift`) in v1.0; direct `L1-MemIR -> CLIF` post-v1.0 | **Opt-In Dev (`--fast-codegen`) & Path B DDC** | Fast native codegen; independent LLVM-free codegen oracle in `gift test --diff-backends` |
| **`C23` (`-std=c23`)** | `M0-ANF` (Zone A `core_m0`) | **Post-v1.0 Plug-In (Path C Native DDC & MCUs)** | Freestanding zero-UB C23 using `<stdckdint.h>` (`ckd_add`/`ckd_mul`), `static_assert(sizeof(CoreErr)==24)`, compilable by GCC/Clang/CompCert—breaks shared `rustc` front-end TCB |
| **`Wasm32` / WASI P2** | `L1-MemIR` + `M0-ANF` | **v1.0 via `wasm32-unknown-unknown` / `wasm32-wasip2`** | WIT Component Model bindings generated from `GFI1 v2`; Zone A `<=16 KB` stack bound (`ADR-070`) fits comfortably inside 64 KB Wasm stacks; zero-copy linear memory `GFCBOR1` seam |
| **Polyglot SDK Generators** | `GFI1 v2` + `std.http` routes + `GFCBOR1` `TypeTable` | **v1.0 (`gift codegen sdk --lang ts\|py\|go\|swift\|kt`)** | Emits typed client DTOs, tagged error unions (`nf(E)`), `Decimal<S>` exact string/integer codecs, and idempotency-key headers with zero hand-written OpenAPI drift |

#### 4.3 Cross-Backend Semantic Equivalence Gate (`gift test --diff-backends`)
Any backend claiming Gift conformance MUST pass the bit-exact equivalence oracle on the `@dst` corpus:
$$\forall \text{seed}, \text{event}:\quad \text{BLAKE3}(\text{GFCBOR1}(\text{StepDecision}_A, \text{State}'_A)) \equiv \text{BLAKE3}(\text{GFCBOR1}(\text{StepDecision}_B, \text{State}'_B))$$
Any divergence fails CI immediately with **`E-DIFF-MISMATCH`** and invokes `ddmin_dst` to shrink the minimal failing event trace.

### 5. Formal & Practical Consequences
* **Formal:** Satisfies Fundamental Law #4's Diverse Double-Compiling requirement (LLVM vs. Cranelift vs. `gift-vm` in v1.0, plus freestanding `C23`/CompCert post-v1.0) without ever altering the language semantics or Wall 2 TCB.
* **Practical:** Engineering teams get zero-drift TypeScript/Python/Go/mobile SDKs and Wasm edge/browser builds out of the box, while Gift's compiler stays immune to long-term LLVM or `rustc` architectural lock-in.

### 6. Cross-References
* `23_GOD_TIER_POLYGLOT_FFI_WASM_AND_EMBEDDED.md` (WIT Component Model, C23 ABI, polyglot interop)
* `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #4 DDC)
* **ADR-039** (Law #4 Mitigations), **ADR-063** (5-Tier IR), **ADR-064** (`Rust-0` Backend), **ADR-072** (`gift-vm` Path C Oracle)

---

## ADR-066: Binary IP Protection, Decompilation Reality (Ghidra/IDA) & Hardened Release Stripping + Offline `GFTSPAN2` Symbol Server

* **Status:** Locked (Milestone 37 Release Binary Hardening & Symbolication SSOT; resolves `NC-04` `GFTSPAN2` vs. `GSP2` separation and `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md` packaging)
* **Milestone Lineage:** M20 (Reproducible builds & `SpanTable`) $\rightarrow$ M23/M27 (`NC-04` renaming debug symbol table strictly to `GFTSPAN2`, separating from `GSP2` CPS snapshots) $\rightarrow$ M26 (Law #4 TEE/HSM root-of-trust & `BINSEC/Rel`) $\rightarrow$ M37 (Honest decompilation posture, hardened `--release` stripping, and offline `GFTSPAN2` symbol server contract)
* **Primary Diagnostics:** `E-SEC-RELEASE-LEAK`, `E-SYM-DIGEST-MISMATCH`, `W-BUILD-UNSTRIPPED-RELEASE`
* **Wall-2 TCB Impact:** `+0 LOC` (post-verification release stripping & detached `GFTSPAN2` sidecar generation occur outside Wall 2)

### 1. Context
Enterprise customers shipping on-premises or edge binaries frequently ask two conflicting questions:
1. *"Can Gift protect our proprietary trading/pricing algorithms against reverse-engineering in Ghidra or IDA Pro?"*
2. *"When our stripped production binary rejects a transaction or crashes at 3 AM, how do we get exact `.gift` file/line/expression diagnostics without shipping source code or `.gift` symbol names inside the binary?"*

Naive toolchains fail both requirements: either they ship bloated binaries full of mangled function names, `.rs`/`.gift` file paths, and panic format strings (handing reverse engineers a clean blueprint on a silver platter), or they claim "obfuscated native binaries cannot be decompiled" (a security-through-obscurity myth defeated in hours by Ghidra/IDA/Binary Ninja).

### 2. Considered Options
1. **Option A — Ship Unstripped Binaries with Embedded DWARF & Panic Strings:** Keep full symbol names and `.gift` paths inside release binaries for easy stack traces.
2. **Option B — Built-In Control-Flow Flattening / Binary Obfuscation Pass (O-LLVM Style):** Inject opaque predicates, bogus CFGs, and VM-packing into `--release` binaries to try to defeat Ghidra/IDA.
3. **Option C — Honest Decompilation Posture + Hardened Deterministic Release Stripping + Detached Cosign-Signed Offline `GFTSPAN2` Symbol Server (Selected):** State clearly that client-side machine code is *always* inspectable by a determined attacker with Ghidra/IDA (placing true IP secrets server-side or inside attested TEEs), while stripping 100% of source metadata, identifiers, and panic strings from `--release` binaries and routing all post-mortem symbolication through an access-controlled offline `GFTSPAN2` symbol server.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Embedded Symbols/Paths) Was Rejected:**
  * *Unnecessary Metadata & Attack-Surface Leakage:* Leaks internal domain names, `.gift` module trees, build machine paths, and business-rule names in `strings ./app`, while inflating distroless container images by 20–60 MB.
* **Why Option B (O-LLVM Control-Flow Obfuscation) Was Rejected:**
  * *Destroys Constant-Time Audits, Stack Bounds & Reproducibility:* Bogus CFGs break `BINSEC/Rel` constant-time verification, invalidate Zone A `<=16 KB` static stack bounds (`ADR-070`), degrade HFT latency by 3–10x, and create false security confidence against modern symbolic deobfuscators (Triton/angr/Ghidra scripts).

### 4. Locked Decision

#### 4.1 Honest IP Protection Architecture (No Snake Oil)
Gift v1.0 documents and enforces a **3-tier reality-based IP boundary**:
1. **Tier 1 (Default — Hardened Stripped Binary):** Eliminates all low-effort metadata leakage (`strings`, DWARF, symbol tables, `.gift`/`.rs` paths, panic messages) from shipped binaries without harming performance, determinism, or `BINSEC/Rel` constant-time guarantees.
2. **Tier 2 (Proprietary Algorithm Protection — Server-Side / SaaS API):** Algorithms whose logic is itself a trade secret MUST remain server-side behind authenticated Gift APIs; no client-distributed native binary can mathematically prevent disassembly in Ghidra/IDA.
3. **Tier 3 (Untrusted-Host / On-Prem Confidential IP — Hardware TEEs):** For regulated on-prem or multi-party deployments where the host operator is untrusted, Gift's sealed `SecretSink` + `ProdConfigHandler` adapters support **AWS Nitro Enclaves (`PCR0` KMS attestation)**, **Intel TDX (`TDREPORT`)**, and **AMD SEV-SNP**, decrypting proprietary weights/keys strictly inside encrypted enclave memory.

#### 4.2 Hardened `--release` Binary Stripping Profile (Mandatory Defaults)
Every `gift build --release` enforces:
* **Compiler Flags:** `-C strip=symbols`, `-C debuginfo=0`, `-C panic=abort`, `-C lto=thin` (or `fat` for `--verify-repro`), `-C codegen-units=1`, `-C symbol-mangling-version=v0`, and `--remap-path-prefix=<ws>=/g --remap-path-prefix=<cargo>=/c --remap-path-prefix=<sysroot>=/r`.
* **Zero Runtime Error Strings in `core_m0`:** Zone A `core_m0` emits strictly the 24B numeric `CoreErr { code: ErrorCode(u32), span: SpanId(u32), ctx: [i64; 2] }`—zero embedded human-readable error strings, zero `.gift` filenames, and zero `format!` machinery.
* **Release Leak CI Gate (`E-SEC-RELEASE-LEAK`):** `gift doctor --audit-binary <bin>` scans the final ELF/Mach-O/PE binary and fails CI if any workspace path, `.gift` filename, `.debug_*` section, or unredacted `Secret<T>` symbol appears in `.rodata`/`.symtab`.

#### 4.3 Detached `GFTSPAN2` Wire Contract & Offline Symbol Server
* **Wire Format (`GFTSPAN2` — strictly distinct from `GSP2`):** Fixed little-endian header (`magic = b"GFTSPAN2"`, `binary_blake3: [u8; 32]`, `version: u16`) + sorted section directory (`FILES`, `SPANS`, `DEF_SYMS`, `CPS_STATES`, `ERR_TEMPLATES`) + trailing 32B `BLAKE3("GIFT:GFTSPAN2:FILE:V1\0")`.
* **Distribution:** `gift build --release` writes `<app>.gftspan2` outside the container image and attaches it (alongside the CycloneDX SBOM) as a **Cosign-signed OCI 1.1 referrer** or uploads it to an access-controlled internal symbol server.
* **Zero-Leakage Offline Symbolication:** Production logs/alerts emit `(binary_blake3, code: u32, span: SpanId(u32), ctx: [i64; 2])`. Engineers run `gift symbolicate --spans <app>.gftspan2` (or `gift debug --replay incident.gftr --spans <app>.gftspan2`) locally; the tool verifies `binary_blake3` (`E-SYM-DIGEST-MISMATCH` on mismatch) and resolves exact `.gift` file/line/column, `DefSym`, and `CpsStateTable` frames with zero `_sN`/`__bb`/`.rs` leakage.

### 5. Formal & Practical Consequences
* **Formal:** Preserves 100% reproducible builds (`SOURCE_DATE_EPOCH=0`), `BINSEC/Rel` constant-time auditability, and cryptographic binding (`binary_blake3`) between a stripped production binary and its offline `GFTSPAN2` table.
* **Practical:** Distroless static `musl` images shrink to ~10–25 MB with zero leaked source metadata, while SREs retain full `.gift`-level time-travel debugging and instant error symbolication offline.

### 6. Cross-References
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GFTSPAN2` vs. `GSP2` BLAKE3 registry)
* `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md` (Distroless musl + OCI 1.1 Cosign referrers)
* `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (`NC-03`, `NC-04`)
* **ADR-039** (Law #4 TEEs & `BINSEC/Rel`), **ADR-069** (`GSP2`), **ADR-070** (24B `CoreErr`)

---

## ADR-067: Salsa 2022 4-Hash Early-Cutoff (`GFI1 v2`) Incremental Compilation & From-Scratch Equivalence Guarantee

* **Status:** Locked (Milestone 37 Incremental Compilation & Reproducibility Lock; formalizes `ADR-028` with the exact 4-hash `GFI1 v2` firewall and From-Scratch Equivalence Theorem)
* **Milestone Lineage:** M21 (Salsa 2022 `gift-lsp` architecture & 4-hash `module_interface_summary` — ADR-028) $\rightarrow$ M23 (`GFI1` 176B header SHA-256 wire spec & `gift.lock v2`) $\rightarrow$ M35–M36 (`TAG_ERR_UNION = 0x09` sorted ACI hash in `GFI1 v2` — ADR-057) $\rightarrow$ M37 (Complete 4-hash cutoff matrix & From-Scratch Equivalence Guarantee)
* **Primary Diagnostics:** `E-BUILD-REPRO-DRIFT`, `E-GFI-VERSION-MISMATCH`, `W-LSP-SOFT-REBUILD`
* **Wall-2 TCB Impact:** `+0 LOC` (Wall 2 always verifies from-scratch against the emitted `core_m0` AST and `GFC1 v2` proofs, never trusting incremental Salsa state)

### 1. Context
In a 1,000,000-LOC enterprise monorepo (`16_GOD_TIER_1M_LOC_MONOREPO_AND_AI_LSP.md`), naive file-level or crate-level incremental compilation suffers two classic failures:
1. **Cascade Rebuilds on Body-Only Edits:** Editing one line inside a private function body invalidates the module's timestamp/AST, triggering a full downstream re-check, re-SMT-verification, and re-codegen of hundreds of dependent modules—destroying the `<=30ms` p95 LSP SLA.
2. **Stale-Cache Heisenbugs:** Conversely, ad-hoc incremental caches frequently diverge from clean builds when type layouts, `spec` contracts, or `coherent handle` coherence sets change subtly across modules, causing "works locally, fails in CI" disasters.

### 2. Considered Options
1. **Option A — Coarse Crate-Level Rebuilds (`cargo check` Model):** Re-check an entire package whenever any `.gift` file in that package changes.
2. **Option B — Unbounded AST-Node Memoization Inside Salsa Without an Interface Firewall:** Cache every AST/HIR query directly inside Salsa, letting downstream modules depend on raw upstream ASTs.
3. **Option C — Salsa 2022 Tracked Queries + Per-Path `ModuleSlot` + 4-Hash `GFI1 v2` Early-Cutoff Firewall + Mandatory From-Scratch Equivalence Guarantee (Selected):** Isolate every cross-module dependency behind a 4-hash `GFI1 v2` interface summary so body-only edits cut off 100% of downstream work, while keeping mutable graphs and SMT subprocesses strictly outside Salsa and enforcing bit-exact equivalence against clean builds.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Crate-Level Rebuilds) Was Rejected:**
  * *Fails 1M-LOC Interactive Latency:* Re-checking a 50,000-LOC domain package on every keystroke takes 1.5–4.0s, breaking `<=30ms` p95 LSP responsiveness and live AI-agent edit loops.
* **Why Option B (Raw Upstream AST Dependencies) Was Rejected:**
  * *Zero Early Cutoff & `FileIndex` Cascades:* If module $B$ reads module $A$'s raw AST (including spans/comments/bodies), *any* keystroke in $A$ invalidates $B$; likewise, storing a global `Vec<File>` causes adding one new file to re-hash every `FileIndex` across the workspace.

### 4. Locked Decision

#### 4.1 The 4-Hash `GFI1 v2` Early-Cutoff Firewall
No downstream query for module $B$ may ever read module $A$'s raw `CST/AST`, `TriviaMap`, or private function bodies. Module $B$ reads **strictly** `module_interface_summary(A)` (serialized on disk as `GFI1 v2`, 176B fixed LE header + trailing SHA-256), which exposes **four orthogonal, span-free, `BTreeMap`-canonicalized SHA-256 digests**:

| Hash Field in `GFI1 v2` | Exact Hashed Inputs (Span-Free, `BTreeMap`-Sorted) | Downstream Passes Invalidated When Changed | Downstream Passes **Cut Off** (Skipped) |
| :--- | :--- | :--- | :--- |
| **`1. export_sig_hash`** | Exported `fn`/`effect`/`design`/`on` signatures, `TypeId`-sorted ACI error unions (`TAG_ERR_UNION = 0x09`), `coherent handle` heads, `unicode_ver` | `P1.5..P3` (Type/Effect/Coherence), `P4..P7` | None (signature changed) |
| **`2. type_layout_hash`** | Exported `type`/`design` field types, `@cap(N)` / `Str<N>` bounds, enum tags, `opaque` underlying reprs | `P4.5` (`L1-MemIR` layout & stack DP), `P7` (Codegen), `GSP2` schema | `P1.5..P3` typechecking if `export_sig_hash` unchanged |
| **`3. spec_contract_hash`** | Exported `spec` clauses (`must`/`conserves`/`eventually`), `Evidence` tier (`Proven`/`Dst`/`Trust`), `GFC1 v2` summary digest | `P6` (`gift-verify` Wall 1) & Wall 2 `VerifiedModulo` checks | `P1.5..P3` typing, `P4.5` layout, `P7` codegen (if only spec tightened) |
| **`4. impl_body_hash`** | Private `fn` bodies, `on` transition bodies, non-exported helpers, `const` bodies | **Local module $A$ only** (`P4.5..P7` of $A$); **0 downstream modules** | **100% of downstream modules $B, C, \dots$ (`P1..P7`)!** |

*(Comment/formatting-only edits alter none of the 4 hashes—cutting off even local `P1.5..P7` in `<1ms`!)*

#### 4.2 Salsa 2022 Runtime Hygiene & Anti-Cascade Laws
1. **Per-Path `ModuleSlot` Input:** Each `.gift` file is an independent Salsa input keyed by canonical workspace-relative POSIX path (`ModuleSlot`), eliminating global `FileIndex` invalidation cascades when files are added or renamed.
2. **3-Tier `Durability` Assignment:**
   * `Durability::HIGH`: `std.gift_iface` (`PkgId(0)`) and pinned `gift.lock v2` external packages (`<1ms` zero-reparse load).
   * `Durability::MEDIUM`: Workspace `gift.toml` and non-open local modules.
   * `Durability::LOW`: Actively edited editor buffers (`ropey::Rope` + UTF-16 surrogate-safe `LineIndex`).
3. **Out-of-Salsa Side-Effect Isolation:** Mutable `CausalGraph` (Pass-5 UI), `GFTPC001` disk proof cache, and the 250ms-debounced `SmtWorkerPool` (`kill_on_drop` + OS process-group orphan cleanup) live **strictly outside Salsa** so Salsa queries remain 100% pure, deterministic, and cancellation-safe.
4. **Memory Ceiling & `mtime`-Diff Emission:** Salsa enforces `lru = 128` on heavy `L1-MemIR` queries plus a `1.5 GiB` soft-rebuild trigger (`W-LSP-SOFT-REBUILD`); `P7` uses byte-diff `mtime`-preserving writes for `Cargo.toml`, `Cargo.lock`, and `core_m0` so Zone B edits never trigger `rustc` or Wall 2 rebuilds of `core_m0`.

#### 4.3 The From-Scratch Equivalence Guarantee
**Theorem (Incremental Soundness):** For any workspace state $W$ reached by an arbitrary sequence of edits $e_1, \dots, e_k$ under Salsa 2022 incremental compilation, the emitted `GFI1 v2`, `Rust-0`, `GFVM1`, `GFTSPAN2`, and `GFC1 v2` artifacts MUST be **bit-for-bit identical** to a cold from-scratch build of $W$:
$$\text{BLAKE3}(\text{Build}_{\text{incr}}(W)) \equiv \text{BLAKE3}(\text{Build}_{\text{clean}}(W))$$
* **Enforcement:** (a) `--release` and `--verify-repro` always execute cold with `CARGO_INCREMENTAL=0`; (b) CI runs randomized edit-sequence differential tests asserting bit-exact parity (`E-BUILD-REPRO-DRIFT` on any single-bit discrepancy).

### 5. Formal & Practical Consequences
* **Formal:** Guarantees zero stale-cache soundness bugs and 100% bit-exact reproducibility across incremental and clean builds.
* **Practical:** Body-only edits in a 1M-LOC monorepo cut off all downstream modules at `GFI1 v2`, keeping `gift-lsp` diagnostics under `30ms` p95 and `gift dev` hot-reload under `50ms` p50.

### 6. Cross-References
* `16_GOD_TIER_1M_LOC_MONOREPO_AND_AI_LSP.md` (1M-LOC Salsa 2022 & LSP architecture)
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GFI1 v2` 176B header & SHA-256 layout)
* **ADR-028** (Salsa 2022 Incremental Engine), **ADR-057** (`TAG_ERR_UNION = 0x09` in `GFI1 v2`), **ADR-063** (5-Tier IR)

---

## ADR-068: Selective Monomorphization & Zero-Vtable `coherent handle` Erasure vs. Dynamic Dispatch

* **Status:** Locked (Milestone 37 Polymorphism Lowering & Code-Size Deduplication Lock; lowers `ADR-043` trait-free polymorphism to `L1-MemIR` and `Rust-0`)
* **Milestone Lineage:** M23 (Ordered Covered-Type Orphan Rule `E-COH-ORPHAN`, P1.5 Polymorphic Recursion Check `E-TYP-POLY-RECURSION`, 3-layer code-size deduplication) $\rightarrow$ M33 (`ADR-043` Trait-Free Polymorphism via `effect` + `coherent handle`) $\rightarrow$ M37 (Exact zero-vtable erasure & selective monomorphization lowering lock)
* **Primary Diagnostics:** `E-COH-ORPHAN`, `E-COH-OVERLAP`, `E-TYP-POLY-RECURSION`, `E-ZON-DYN-DISPATCH-FORBIDDEN`
* **Wall-2 TCB Impact:** `+0 LOC` (Zone A `core_m0` receives 100% concrete, monomorphic, zero-vtable `M0-ANF` functions—Wall 2 never sees generics or dynamic dispatch)

### 1. Context
Milestone 33 (`ADR-043`) unified Gift's polymorphism model around `effect` + `coherent handle` (algebraic effects as typeclasses, with zero `trait`/`impl` keywords). At the IR and codegen layer, lowering generic functions and `coherent handle` capabilities faces a classic compiler dilemma:
* **Pure Dynamic Dispatch (Java/Go Interfaces / `dyn Trait`):** Eliminates code bloat but injects vtable pointer chasing, prevents inlining, breaks `core_m0` static stack-bound analysis (`ADR-070`), and makes Wall 2 VC re-extraction of indirect calls impossible.
* **Naive Full Monomorphization (Unconstrained C++ Templates / Rust Generics):** Achieves zero-cost abstraction, but instantiating every generic function across every `Str<N>`, `BoundedMap<K, V, N>`, `Decimal<S>`, `Money<C>`, and `Design<S>` typestate explodes binary size and compile times—and risks non-terminating instantiation under polymorphic recursion.

### 2. Considered Options
1. **Option A — Universal Dynamic Dispatch (Vtables / Dictionary Passing Everywhere):** Lower every `effect` and `coherent handle` to a runtime vtable pointer (`&dyn Effect`).
2. **Option B — Unconstrained Full Monomorphization Everywhere:** Stamp out a separate machine-code copy for every unique tuple of type, const-capacity (`N`), scale (`S`), currency (`C`), and typestate (`State`) parameters.
3. **Option C — Selective Monomorphization + 100% Zero-Vtable `coherent handle` Erasure + 3-Layer Safe Code-Size Deduplication (Selected):** Statically resolve and erase 100% of `coherent handle` dictionaries in Zone A/B with guaranteed termination (`E-TYP-POLY-RECURSION`), aggressively deduplicate layout-invariant/const-parameterized code via 3 safe layers, and restrict dynamic dispatch strictly to the Zone C host-adapter / `GFPLG1` plugin boundary.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Universal Dynamic Dispatch) Was Rejected:**
  * *Breaks Zone A Verification & Static Stack Bounds:* An indirect vtable call inside `core_m0` destroys the acyclic call-graph DAG required by Wall 2 `ExtractVC` and `-O0` stack-bound DP (`ADR-070`).
  * *Severe HFT & Arithmetic Overhead:* Boxing or vtable-dispatching `Ord`/`Eq`/`Hash` inside `BoundedMap` binary search or `Decimal<S>` arithmetic adds 5–15x overhead.
* **Why Option B (Naive Full Monomorphization) Was Rejected:**
  * *Binary & Compile-Time Explosion:* Instantiating `BoundedMap::insert` separately for `N = 16, 32, 64, 128, 256` and `Decimal::mul` separately for `S = 2, 4, 6, 8` multiplies LLVM IR size by 5–20x for identical machine logic.

### 4. Locked Decision

#### 4.1 Static Resolution, Coherence & Termination Gates (`P1.5`–`P3.5`)
1. **Ordered Covered-Type Orphan Rule (`E-COH-ORPHAN`, per-`PkgId`, 1:1 RFC 2451):** A `coherent handle E<T_1, ..., T_n>` is legal in package $P$ iff $\text{owner}(E) = P$ or $\exists k.\, \text{is\_local}(P, T_k) \land \forall j < k.\, \text{uncovered\_vars}(T_j) = \emptyset$. Unlocks `coherent handle Into<DepErr, MyErr>` while guaranteeing global coherence (`E-COH-OVERLAP` on any overlapping head).
2. **Polymorphic Recursion Termination Check (`E-TYP-POLY-RECURSION`):** `P1.5` builds the Parameter Flow Graph $G_{\text{param}}(C)$ over Tarjan SCCs (`+1` constructor/const growth, `0` permutation, `-1` coherent structural subterm reduction). Any positive-weight cycle is rejected statically, guaranteeing monomorphization always terminates in finite steps.
3. **100% Zero-Vtable `coherent handle` Erasure:** Because every `coherent handle` resolves to a single globally unique implementation at `P3.5`, `L1-CIR` replaces every `coherent handle` method call with a direct static `GlobalDefId` call (`0` vtables, `0` fat pointers, `0` indirect branches in Zone A `core_m0`; any attempt to smuggle dynamic dispatch into Zone A fails with `E-ZON-DYN-DISPATCH-FORBIDDEN`).

#### 4.2 3-Layer Safe Code-Size Deduplication (`P3.5` $\to$ `L1-MemIR`)
Before emitting concrete functions, `P3.5` applies three semantics-preserving deduplication passes:

| Layer | Deduplication Target | Mechanism (`#![forbid(unsafe_code)]`) | Code-Size Savings |
| :--- | :--- | :--- | :--- |
| **Layer 1: `N`-Erased Slice Kernels** | `BoundedVec<T, N>`, `BoundedStr<N>`, SoA `BoundedMap<K, V, N>` | Const-generic wrapper forwards `&mut [Option<K>]` / `&mut [Option<V>]` to a single non-`N`-generic kernel in `gift-core-axioms::kernels` (also shared 1:1 with `gift-vm`!) | Eliminates $O(|\{N\}|)$ duplication across all capacity bounds |
| **Layer 2: Runtime-Scale Arithmetic Kernels** | `Decimal<S>` / `Money<C>` (`ScaledI64<S>`) | Single 0-generic `kernels::scaled::{add, sub, mul_div_round}` taking `scale: u8` as a register arg (inlined only on hot `<10`-op paths) | Eliminates $O(|\{S\}| \times |\{C\}|)$ duplication |
| **Layer 3: Phantom Erasure & `>40`-Op Wrapper Split** | Phantom type params (`Money<USD>` vs. `Money<EUR>`, `Design<Draft>` vs. `Design<Paid>`, `Verified<T>`) & large generic bodies | `P3.5` erases all zero-sized phantom parameters into a single canonical erased `DefId` before codegen; generic bodies with `>40` SSA ops split into a tiny typed wrapper calling a shared layout-erased inner function | 60–80% reduction in emitted LLVM IR & `rustc` codegen time |

#### 4.3 Scoped Dynamic Dispatch Boundary (Zone B/C Host & Plugins Only)
Non-coherent scoped `effect` handlers (e.g., `Db`, `Http`, `Clock`, `Observe`) are statically monomorphized inside `ProdRuntime` vs. `SimRuntime` builds whenever a single handler dominates the call site; runtime indirect dispatch (`&dyn HostEffect` or `GFPLG1` `YieldHostCall`) is permitted **exclusively** at the Zone C `gift-host-rt` adapter seam and multi-tenant `std.plugin` boundary.

### 5. Formal & Practical Consequences
* **Formal:** Guarantees terminating monomorphization, 100% direct-call acyclic graphs in `core_m0` (enabling Wall 2 VC extraction and static stack bounds), and zero vtable overhead on value-level polymorphism.
* **Practical:** Gives developers zero-cost `Money<C>`, `Str<N>`, `BoundedMap<K, V, N>`, and `coherent handle` abstractions without C++-style binary bloat or slow LLVM compile times.

### 6. Cross-References
* `15_GOD_TIER_TRAIT_FREE_COHERENT_POLYMORPHISM.md` (Coherence & orphan rules)
* `05_GIFT_VM_GFVM1_SPEC.md` (`gift-core-axioms::kernels` sharing)
* **ADR-043** (Trait-Free Polymorphism), **ADR-063** (5-Tier IR), **ADR-070** (Stack Bounds)

---

## ADR-069: `PersistedCps<S>` State-Machine Splitting & `GSP2` Deterministic Wire Frame Layout

* **Status:** Locked (Milestone 37 Durable Continuation Lowering & Wire Snapshot SSOT; unifies M21 ~600-LOC CPS lowering, M23/M27 `NC-04` `GSP2` wire spec, and M33 `ADR-044` `StaleView<D<S>>`)
* **Milestone Lineage:** M21 (`~600-LOC` `gift-codegen-rust/src/cps/` 4-file lowering) $\rightarrow$ M23 (`GSP2` 64B LE header + RFC 8949 CDE `GFCBOR1` + BLAKE3) $\rightarrow$ M27 (`NC-04`: `GSP2` strictly for `PersistedCps<S>`, never debug symbols) $\rightarrow$ M33 (`ADR-044` `StaleView<D<S>>` decay + `CpsTenantHeader` MAC; `14_...md` zero-downtime migration) $\rightarrow$ M37 (Complete state-machine splitting & `GSP2` wire frame lock)
* **Primary Diagnostics:** `E-CPS-NON-PERSIST-LIVE`, `E-SEC-001`, `E-EFF-TX-CONC`, `E-CPS-SCHEMA-MISMATCH`, `E-CPS-TENANT-MAC-FAIL`
* **Wall-2 TCB Impact:** `+0 LOC` (`PersistedCps<S>` lives strictly in Zone B `dist_m2`; Zone A `core_m0` is 100% synchronous and yield-free)

### 1. Context
Long-running business workflows (30-day payment escrows, T+3 bank settlement sagas, human-in-the-loop approvals) must survive process restarts, Kubernetes pod evictions, and rolling deployments without losing execution state. In Rust, compiler-generated `async fn` `Future` state machines have **opaque, unstable, non-serializable memory layouts** that cannot be persisted to PostgreSQL or resumed after a binary upgrade. Conversely, forcing developers to hand-code Temporal/Step-Functions replay tables or manual state enums destroys readability and invites nondeterministic replay bugs.

Gift compiles ordinary-looking `!CPS` / `Durable` functions directly into explicit, deterministic, serializable `PersistedCps<S>` state machines serialized in the `GSP2` wire format.

### 2. Considered Options
1. **Option A — Temporal-Style Event-History Replay Over Standard `async fn`:** Re-execute the entire function from the start on every wake-up, replaying recorded side-effect outputs from an event log.
2. **Option B — Unstable `serde` Serialization of Compiler-Internal `Future` Structs:** Attempt to serialize compiler-generated `async` state frames directly.
3. **Option C — Explicit ANF State-Machine Splitting (`PersistedCps<S>`) + Canonical `GSP2` Wire Frame Layout + Span-Free `schema_hash` (Selected):** Split `L1-MemIR` at every durable yield point into a flat, explicit, `#[forbid(unsafe_code)]` `loop { match __bb }` state machine with live-variable `Option<T>` slots, serialized deterministically to `GSP2` (`GFCBOR1` CDE + `CpsTenantHeader` MAC + `BLAKE3`).

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (History Replay) Was Rejected:**
  * *Nondeterminism Mines & $O(T)$ Replay Cost:* Any tiny refactor (reordering two pure checks, changing a library version) breaks history replay for in-flight 30-day workflows; replaying thousands of loop iterations on every wake-up wastes CPU and memory.
* **Why Option B (Opaque `Future` Serialization) Was Rejected:**
  * *Impossible in Safe Rust & Zero Upgrade Safety:* Rust `Future` layouts are unspecified across compiler versions and hold self-referential stack pointers (`Pin`), making safe cross-deploy persistence impossible.

### 4. Locked Decision

#### 4.1 The 4-Module `PersistedCps<S>` Lowering Pipeline (`~600 LOC` in `gift-codegen-rust/src/cps/`)
1. **`liveness.rs` (Yield-Boundary Liveness & `!Persist` Gate):** Computes exact live-across-yield variable sets over `L1-MemIR`. Rejects any non-`Persist` type live across a yield: `Secret<T>` (`E-SEC-001`), `Db.Tx` handles (`E-EFF-TX-CONC`), raw `SyncPinLease`, anonymous ACI error unions (`E-TYP-ERR-UNION-NON-WIRE`), and live `Design<S>` handles (which automatically decay to `StaleView<Design<S>>` per `ADR-044` / `ADR-060`).
2. **`frame.rs` (Flat `Option<T>` Frame & Tarjan SCC `Box`):** Packs only variables live across at least one yield into a deterministic struct `CpsFrame_<Fn>` with `Option<T>` slots (explicitly `.take()`n on last use to minimize serialized bytes). Computes Tarjan SCCs on the durable call graph and inserts `Box<ChildFrame>` **strictly** on recursive cycles (zero heap indirection for non-recursive sagas).
3. **`schema_hash.rs` (Span-Free `BLAKE3` Schema Digest):** Computes `schema_hash = BLAKE3("GIFT:GSP2:SCHEMA:V1\0" || canonical_v_states || live_slot_type_ids)` using **stable Reverse Post-Order (RPO) `v_state` numbering** and zero source spans/comments. Body edits that preserve yield topology and live slot types produce the **exact same `schema_hash`**—enabling zero-downtime rolling upgrades; breaking changes require an explicit `migrate` adapter (`14_...md`) or fail closed (`E-CPS-SCHEMA-MISMATCH`).
4. **`emit.rs` (Flat Trampoline Codegen):** Emits a safe, non-recursive `loop { match self.__bb { 0 => ..., 1 => ..., _ => return CpsStep::Corrupt } }` trampoline. Each yield persists the updated `GSP2` frame atomically inside the same `Db.tx` as the business state transition (zero split-brain between workflow PC and ledger state).

#### 4.2 Exact `GSP2` Deterministic Wire Frame Layout (`NC-04` Locked)
`GSP2` is reserved **exclusively** for `PersistedCps<S>` snapshots (never debug symbols, which use `GFTSPAN2`):

```text
+-----------------------------------------------------------------------+
| 64-Byte Fixed Little-Endian Header                                    |
|  [0..4]   magic:          b"GSP2"                                     |
|  [4..6]   format_ver:     u16 = 2                                     |
|  [6..8]   flags:          u16 (bit 0: Zstd compressed, bit 1: AEAD)   |
|  [8..12]  v_state:        u32 (stable RPO yield block ID)             |
|  [12..16] payload_len:    u32 (strictly <= [limits.cps].max_frame)    |
|  [16..48] schema_hash:    [u8; 32] (span-free BLAKE3 schema digest)   |
|  [48..64] workflow_id:    [u8; 16] (UUIDv7 / deterministic DST ID)    |
+-----------------------------------------------------------------------+
| CpsTenantHeader (48B): tenant_id(16B) + BLAKE3-Keyed MAC(32B)         |
|  (Bound to workflow_id || tenant_id || schema_hash || v_state)        |
+-----------------------------------------------------------------------+
| Payload: GFCBOR1 (Strict RFC 8949 §4.2 CDE) of live Option<T> slots   |
|  (Decoded via DoS-bounded DecodeCursor: max_depth=64, prealloc<=64)   |
+-----------------------------------------------------------------------+
| 32-Byte Trailer: BLAKE3("GIFT:GSP2:SNAP:V1\0" || header..payload)     |
+-----------------------------------------------------------------------+
```
* **Fail-Closed Verification Order:** On resume, `dist_m2` verifies (1) trailing 32B `BLAKE3` digest, (2) `CpsTenantHeader` MAC (`E-CPS-TENANT-MAC-FAIL`, preventing cross-tenant snapshot injection), (3) `schema_hash` match (or invokes registered `migrate` path), and (4) `GFCBOR1` CDE decode limits—*before* touching a single live slot.

### 5. Formal & Practical Consequences
* **Formal:** Guarantees $O(1)$ resume time (zero event-history replay), cryptographic tenant isolation, bit-exact `GSP2` snapshots across LLVM/Cranelift/`SimRuntime`, and compile-time `Secret<T>` / `StaleView<D<S>>` safety across every suspension boundary.
* **Practical:** Developers write straight-line `Durable` sagas and `PersistedCps` workflows that survive crashes, deploys, and 30-day sleeps with ~600 LOC of auditable compiler lowering and zero external workflow-engine cluster overhead.

### 6. Cross-References
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GSP2` & `GFCBOR1` wire registry)
* `14_GOD_TIER_ZERO_DOWNTIME_MIGRATION_AND_EVOLUTION.md` (`schema_hash` & `migrate` blocks)
* **ADR-044** (`StaleView<D<S>>` Decay), **ADR-060** (`Design.reenter<S>`), **ADR-066** (`GFTSPAN2` Separation)

---

## ADR-070: Exact Memory Layout, Niche Optimization, 24B `CoreErr` & Static Worst-Case Stack-Bound Calculus (Zone A)

* **Status:** Locked (Milestone 37 Zone A Memory Layout, ABI & Stack-Safety SSOT; consolidates `ADR-024`, `NC-03`, SoA `BoundedMap`, and Wall 2 `stack_bound.rs`)
* **Milestone Lineage:** M21 (Double-buffered `step()` ABI & `Bounded*` collections) $\rightarrow$ M23 (Upgraded SoA `BoundedMap` with `NonZeroU16` niche + `-O0`-safe 16 KB stack-bound calculus in Wall 2) $\rightarrow$ M27 (`ADR-024` 5-arg `step`/`step_slice`/`step_in_place` + `NC-03` 24B `CoreErr`) $\rightarrow$ M37 (Complete Zone A layout, niche, and stack-bound formalization)
* **Primary Diagnostics:** `E-MEM-STACK-OVERFLOW`, `W-MEM-STACK-HIGH`, `E-MEM-STATE-TOO-LARGE`, `W-MEM-002`, `W-MEM-CAP-LARGE`, `E-RECURSIVE-TYPE-REQUIRES-ALLOC`, `E-ZON-UNBOUNDED-CAP`
* **Wall-2 TCB Impact:** `~85 LOC` already budgeted inside `gift-verifier/src/stack_bound.rs` (`{syn, sha2}`, `#![forbid(unsafe_code)]`, zero new crates)

### 1. Context
Zone A (`core_m0`) runs in `#![no_std]` zero-`alloc` environments—including 128 KB `musl` worker threads, 64 KB `Wasm32` stacks, and sub-microsecond HFT trading loops—where a single stack overflow, hidden heap allocation, uninitialized padding byte, or $O(N)$ `memcpy` on rejected transactions is catastrophic. Without a formal, statically verified memory layout and stack-bound calculus, `rustc` debug builds (`-O0`) can silently blow a 128 KB stack on a 40 KB `State` struct or leak nondeterministic padding bytes into cryptographic hashes.

### 2. Considered Options
1. **Option A — Rely on `rustc` Default Layout & Pass `State` by Value (`fn step(State, Event) -> Result<State, Err>`):** Let LLVM optimize copies and stack slots in `--release` and hope debug/musl/Wasm stacks don't overflow.
2. **Option B — Heap-Allocate Every Zone A Struct (`Box<T>` / `alloc`):** Eliminate stack pressure by enabling `extern crate alloc` inside `core_m0`.
3. **Option C — Deterministic Layout & Niche Rules + 24B `CoreErr` + SoA `BoundedMap` + Double-Buffered Host-Heap 5-Arg `step()` ABI + `-O0`-Safe Wall 2 Stack-Bound Calculus (Selected):** Guarantee zero `alloc`, zero stack overflow even at `-O0`, zero `memcpy` on `Reject`, and zero uninitialized padding bytes by construction.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Pass-by-Value & Rely on LLVM) Was Rejected:**
  * *Debug/musl/Wasm Stack Overflow:* At `-O0`, passing/returning a 32 KB `State` by value allocates multiple 32 KB stack temporaries (`Box::new(State::default())` alone blows a 64 KB Wasm stack before moving to the heap).
  * *Reject-Path `memcpy` DoS:* Copying `State` before authorization/validation guards lets an unauthenticated attacker burn GB/s of memory bandwidth via invalid events.
* **Why Option B (`alloc` in `core_m0`) Was Rejected:**
  * *Destroys Zone A Determinism & OOM Freedom:* Introduces allocator fragmentation, nondeterministic OOM aborts, and dynamic heap pointers into the verified kernel.

### 4. Locked Decision

#### 4.1 Exact ABI & Zero-Padding Wire-Safe Core Structs
| Type | Exact Layout / Representation | Size | Invariant |
| :--- | :--- | :---: | :--- |
| **`CoreErr`** (`NC-03`) | `#[repr(C)] #[derive(Copy, Clone)] struct CoreErr { code: ErrorCode(u32), span: SpanId(u32), ctx: [i64; 2] }` | **Exactly 24 B** | **0 uninit padding bytes** (`4 + 4 + 16 = 24`, align 8); safe for `GFCBOR1` & constant-time TINI |
| **`StepCtx`** (`ADR-024`) | `#[repr(C)] #[derive(Copy, Clone)] struct StepCtx { wall_time_ns: i64, logical_mono: u64, epoch_ms: i64, tenant_hash: u64 }` | **Exactly 32 B** | Read-only deterministic context; zero ambient OS clock reads |
| **`StepDecision`** | `Commit { revoked: RevokedLease<StepCap>, outbox_len: u32 } \| Park { revoked, wait_key: u64, outbox_len: u32 } \| Reject { revoked, err: CoreErr }` | **`<= 64 B`** | Returned in registers/tiny stack slot; `RevokedLease` is a ZST (`0 B`) |
| **SoA `BoundedMap<K, V, N>`** | `keys: [Option<K>; N]`, `vals: [Option<V>; N]`, `len_plus_one: NonZeroU16` | $N(\text{sz}(O\langle K\rangle) + \text{sz}(O\langle V\rangle)) + 2$ | **100% safe (`-F unsafe_code`)**; `NonZeroU16` gives free `Option<BoundedMap>` niche; ~2x fewer cache lines on binary search; `[const { None }; N]` init; sparse `clone_from` copies `0..len` only |

* **Internal Record Layout Rule:** Pure internal structs sort fields by `(align_desc, field_name_asc)` for deterministic minimal padding, leveraging Rust's niche optimization (`NonZeroU*`, `bool`, enum tags). FFI/wire structs (`CoreErr`, `StepCtx`, `GFVM1` `Instr`, `GSP2`/`GFC1`/`GFI1`/`GFTSPAN2` headers) use explicit `#[repr(C)]` with `const _: () = assert!(size_of::<T>() == EXACT_BYTES)` and zero implicit padding.
* **Size & Containment Guardrails:**
  * `gift-check/src/type_layout.rs` treats Zone A `BoundedVec`/`BoundedMap`/`BoundedSet` as **inline containment edges** (`E-RECURSIVE-TYPE-REQUIRES-ALLOC` instead of leaking `rustc E0072`).
  * `sizeof(State) > 64 KB` emits **`W-MEM-002`**; `> 256 KB` fails with **`E-MEM-STATE-TOO-LARGE`** (unless explicitly opted in via `gift.toml [design.<Name>] allow_large_state = true`). `BoundedMap` `N > 256` warns **`W-MEM-CAP-LARGE`** (guiding `N > 1024` to Zone B `BTreeMap`/`Db`).

#### 4.2 Uniform 5-Arg Double-Buffered Host-Heap `step()` ABI (`ADR-024`)
```rust
// Zone A core_m0 canonical ABI (#![no_std], -F unsafe_code):
pub fn step(
    state: &State,
    event: &Event,
    ctx: &StepCtx,
    lease: OneShotLease<StepCap>,
    out: &mut StepScratch<State, MAX_OUTBOX>,
) -> StepDecision
```
* **Zero-Copy `Reject`:** Stages 1–5 (auth, schema, policy, typestate guards) read strictly `&State`. A rejected event copies **0 bytes** and returns `StepDecision::Reject` (`<= 64 B`).
* **Sparse In-Place `Commit`:** Stage 6 runs field-by-field sparse `out.next_state.clone_from(state)` (skipping fully overwritten fields) and mutates `out.next_state` directly. `app_host` allocates `curr: Box<State>` and `next: Box<State>` in-place via `Box::<MaybeUninit<State>>::new_uninit()` (keeping `core_m0` 100% `-F unsafe_code`) and swaps pointers in $O(1)$ after atomic `Db.Tx` CAS.
* **HFT `<1µs` Opt-In (`step_in_place`):** Configured in `gift.toml [design.<Name>] step_mode = "in_place"`, using a bounded fixed-size Undo-Journal (`<= 4 KB`) to mutate `&mut State` directly and roll back in $O(\Delta)$ on `Reject`.
* **Internal Helper Ref Lowering:** Any `core_m0` helper argument/return with `sizeof(T) > LARGE_VAL_THRESHOLD` (`128 B`) is automatically lowered by `gift-memir` to `&T` / `&mut T` out-parameter passing.

#### 4.3 `-O0`-Safe Static Worst-Case Stack-Bound Calculus (Re-Verified in Wall 2)
Because Zone A `M0-ANF` call graphs are **strictly acyclic DAGs** (zero unbounded recursion, zero indirect vtable calls), both `gift-memir` and Wall 2 (`gift-verifier/src/stack_bound.rs`) compute a sound, `-O0`-conservative upper bound via $O(|V| + |E|)$ topological DP:
$$\text{Frame}(f) = 64_{\text{ABI}} + \sum_{v \in \text{Locals}(f)} \text{align\_up}(\text{sizeof}(v), 8) + \max_{\text{call } g \in f} \text{ArgSpill}(g)$$
$$\text{MaxStack}(f) = \text{Frame}(f) + \max_{(f \to g) \in E_{\text{call}}} \text{MaxStack}(g)$$
* **Hard Constitutional Ceilings:** `MaxStack(step) > 12 KB` emits **`W-MEM-STACK-HIGH`**; `MaxStack(step) > 16 KB` is a **hard compile & Wall 2 error (`E-MEM-STACK-OVERFLOW`)**—mathematically guaranteeing zero stack overflow on 128 KB `musl` threads and 64 KB `Wasm32` stacks even in unoptimized `-O0` debug builds.

### 5. Formal & Practical Consequences
* **Formal:** Establishes a machine-checked, `-O0`-sound proof of bounded stack usage (`<= 16 KB`), zero heap allocation, zero padding nondeterminism, and $O(1)$ atomic rollback for every Zone A state machine.
* **Practical:** Eliminates an entire class of production crashes (musl/Wasm stack overflows, OOM kills, Reject-path `memcpy` DoS) while cutting `BoundedMap` lookup cache misses in half via safe SoA layout.

### 6. Cross-References
* `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`CoreErr` 24B & `StepDecision` ABI)
* `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (`NC-03`)
* **ADR-024** (5-Arg `core_m0` ABI & SoA `BoundedMap`), **ADR-068** (Zero-Vtable Erasure), **ADR-072** (`gift-vm` `SafeBumpSlab`)

---

## ADR-071: Dual-Mode `tokio` / `SimRuntime` Bit-Exact Structured Concurrency Scheduler & `GFTREC01` Flight Recorder

* **Status:** Locked (Milestone 37 Concurrency Runtime, DST Parity & Flight Recorder SSOT; unifies M20 `ShutdownCoordinator`, M23 structured concurrency + `EventPQ`, and M34 `21_...md` `GFTREC01` `gift replay`)
* **Milestone Lineage:** M20 (5-phase `SIGTERM` `ShutdownCoordinator` & `SimConfigHandler`) $\rightarrow$ M23 (Track 4 structured concurrency, mandatory loser drain, `EventPQ` priority enum) $\rightarrow$ M26 (`rtrb` wait-free ring for `GFTREC01` — ADR-037) $\rightarrow$ M34 (`21_...md` `simulate(...)` & `gift replay`) $\rightarrow$ M37 (Frozen dual-mode scheduler & `GFTREC01` wire/replay lock)
* **Primary Diagnostics:** `E-MEM-LINEAR-SPLIT`, `E-EFF-TX-CONC`, `E-MEM-PIN-CONC`, `E-REC-DIGEST-MISMATCH`, `E-SHD-PROD-URL-BLOCKED`
* **Wall-2 TCB Impact:** `+0 LOC` (concurrency lives strictly in Zone B/C `dist_m2`/`app_host`; Zone A `core_m0` is strictly single-threaded and sequential)

### 1. Context
Production distributed bugs—race conditions, orphan background tasks leaking after request cancellation, partial `Db.Tx` aborts, and non-reproducible heisenbugs that vanish in staging—are the #1 cause of P0 fintech/cloud outages. Traditional async runtimes (`tokio::spawn`, Go goroutines) encourage unstructured fire-and-forget tasks and rely on OS thread scheduling, wall clocks, and live sockets, making 100% deterministic bug reproduction impossible.

Gift solves this with **one** structured concurrency API (`std.conc` / `std.durable`) backed by **two** semantically aligned schedulers—`ProdRuntime` (`tokio` work-stealing) and `SimRuntime` (100% single-threaded deterministic DST VM)—bridged by a low-overhead `GFTREC01` production flight recorder.

### 2. Considered Options
1. **Option A — Unstructured `spawn` Over `tokio` Only (Standard Rust Async):** Expose `tokio::spawn` directly and rely on integration tests with Docker/Testcontainers.
2. **Option B — Single-Threaded Custom Cooperative Runtime in Production:** Run the single-threaded simulator scheduler in production to preserve determinism, sacrificing multi-core scaling.
3. **Option C — Structured-Only `std.conc` Combinators + Dual-Mode `ProdRuntime` (`tokio`) / `SimRuntime` (Zero-`tokio` Deterministic `EventPQ`) + Wait-Free `rtrb` `GFTREC01` Flight Recorder (Selected):** Enforce zero-orphan cancellation and linear safety statically, run multi-core `tokio` in prod, run bit-exact seeded `SimRuntime` in `gift test`/`simulate`, and record production boundary ingress/egress into `GFTREC01` (`*.gftr`) for 1-command local deterministic replay.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Unstructured `tokio::spawn`) Was Rejected:**
  * *Orphan Leaks & Unreproducible Heisenbugs:* Detached tasks outlive their parent's `Db.Tx` or `ShutdownCoordinator` grace window, silently corrupting state; Docker integration tests cannot deterministically reproduce 1-in-10,000 packet-reorder + crash-at-yield races.
* **Why Option B (Single-Threaded Prod Runtime) Was Rejected:**
  * *Fails Multi-Core Production Throughput:* Cannot saturate 32–128 core cloud nodes for I/O-heavy HTTP/gRPC/SQL workloads.

### 4. Locked Decision

#### 4.1 Structured Concurrency & Linear Safety Laws (Zero New Keywords)
* **Closed Combinator Set (`std.conc` / `std.durable`):** `join`, `race`, `timeout`, `pool`, and `fanout_bounded(max_concurrency: N)`. Unstructured detached spawning does not exist in Gift.
* **Compile-Time Concurrency Firewalls (`P3` / `P4.5`):**
  1. Disjoint linear ownership split across branches (`E-MEM-LINEAR-SPLIT`): no two concurrent branches may hold mutable access to the same `var` place or `OneShotLease`.
  2. `Db.Tx` handles and `SyncPinLease` are **statically banned** from crossing any concurrency combinator (`E-EFF-TX-CONC`, `E-MEM-PIN-CONC`), preventing SQL connection deadlocks and split-brain transactions.
* **Mandatory Loser Drain Before Return:** When `race` or `timeout` settles (or `SIGTERM` arrives), the parent **never** returns until every losing child completes synchronous cleanup:
  `R-Cancel-Drop` $\to$ `OneShotLease` cancel-discharge + `Chan::drop` (`R-Affine-Drop` sending synchronous `CancelSignal` / `RESET_STREAM`) + 3-way E2 fence check $\to$ LIFO Saga compensation unwind.

#### 4.2 Dual-Mode Scheduler Parity (`ProdRuntime` vs. `SimRuntime`)
| Execution Dimension | `ProdRuntime` (`app_host` Tier 3) | `SimRuntime` (`gift-host-rt-sim` Tier 2, Zero `tokio`) |
| :--- | :--- | :--- |
| **Thread Model** | Multi-threaded `tokio` work-stealing | **100% single-threaded deterministic loop** (zero OS threads, zero `tokio` dep) |
| **Task & Event Ordering** | Real OS epoll/kqueue + `tokio` | Locked **`EventPQ`** min-heap keyed by `(virtual_time, priority, node_id, seq_no)` with `P_CANCEL(0) < P_COMPLETION(1) < P_TIMER(2) < P_SPAWN(3) < P_POOL_WAKE(4)` and deterministic lexical poll order `(0, 1, ...)` |
| **Clock / RNG / Config** | System monotonic/wall clock, OS CSPRNG, boot-frozen `ProdConfigHandler` | Virtual `SimClock`, seeded `ChaCha8Rng` (8-op network/disk/crash fault algebra), `SimConfigHandler(BTreeMap)` |
| **Graceful Shutdown** | 5-phase `ShutdownCoordinator` (`GIFT_SHUTDOWN_GRACE_MS = 25_000`: Ingress Fence $\to$ HTTP/`Db.Tx` $\to$ `PersistedCps` lease release $\to$ E2 settle $\to$ `Observe` flush) | `DstHarness::inject_sigterm(at_tick, grace_ms)` exercising the **exact same 5-phase state machine** |
| **Counterexample Shrinking** | N/A (captures `GFTREC01` slice) | `ddmin_dst` automatic 1-minimal causal event/fault shrinking |

#### 4.3 `GFTREC01` Production Flight Recorder (`*.gftr`) & 1-Command `gift replay`
* **Zero-Contention Capture:** `ProdRuntime` logs only *nondeterministic boundary events* (ingress HTTP/event payload, `StepCtx` timestamps, external `Db`/`Http` responses, RNG draws, and `SIGTERM` signals) into a lock-free, wait-free `#![no_std]` **`rtrb` SPSC ring buffer** (never blocking the hot path).
* **Security & Wire Integrity:** `Secret<T>` payloads are statically redacted before hitting `rtrb` (Mode 3 TINI). Flushed `*.gftr` segments carry a fixed LE header (`magic = b"GFTREC01"`, `binary_blake3`, `unicode_ver`), `GFCBOR1` CDE event records, and a trailing 32B `BLAKE3("GIFT:GFTREC01:SEG:V1\0")` digest (`E-REC-DIGEST-MISMATCH` on tampering).
* **1-Command Deterministic Replay:** `gift replay incident.gftr` (and `gift debug --replay incident.gftr --spans app.gftspan2`) feeds the recorded boundary events into `SimRuntime`, deterministically reproducing the exact production `core_m0` state transitions, `GSP2` yields, and `CoreErr` on a developer laptop (or against provider sandboxes via `--shadow-live` with `E-SHD-PROD-URL-BLOCKED` blocking prod URLs).

### 5. Formal & Practical Consequences
* **Formal:** Guarantees zero orphan tasks, zero concurrent `Db.Tx` aliasing, and bit-exact deterministic replay of any recorded production or simulated execution.
* **Practical:** Engineers debug 3 AM distributed race conditions in seconds via `gift debug --replay incident.gftr` with full `.gift` time-travel stepping instead of grepping fragmented production logs.

### 6. Cross-References
* `21_GOD_TIER_FIRST_CLASS_TEST_AND_DST_DSL.md` (`simulate(...)`, `ddmin_dst`, `GFTREC01`)
* `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md` (`ShutdownCoordinator` & `ShadowRuntime`)
* **ADR-037** (`rtrb` Anti-NIH), **ADR-066** (`GFTSPAN2`), **ADR-069** (`PersistedCps<S>`)

---

## ADR-072: `gift-vm` (`GFVM1` 16B Register ISA) as Unified `<50ms` Dev Loop, Air-Gapped `P3.75 const` Sandbox & Path C DDC Oracle

* **Status:** Locked (Milestone 37 `gift-vm` Execution, ISA, Fuel & Sandbox SSOT; consolidates `ADR-020`, `ADR-026`, `05_GIFT_VM_GFVM1_SPEC.md`, and Law #4 Path C DDC)
* **Milestone Lineage:** M26 (`ADR-020` `P3.75 const` in `gift-vm` Role 4 + `ADR-039` Law #4 Path C zero-`rustc` oracle) $\rightarrow$ M27 (`ADR-026` Universe Closure #2: `GFVM1` 16B Register ISA, `gift-core-axioms::kernels` sharing, weighted fuel + `WCF_upper`, `SafeBumpSlab`, `GFPLG1`) $\rightarrow$ M37 (Final 4-role execution & bytecode verification lock)
* **Primary Diagnostics:** `E-VM-VERIFY-FAIL`, `E-VM-OUT-OF-FUEL`, `E-VM-OOM`, `E-CONST-IMPURE-EFFECT`, `E-DIFF-MISMATCH`
* **Wall-2 TCB Impact:** `+0 LOC` (`gift-vm` runs strictly in dev, `P3.75 const` before `M0-ANF` emission, multi-tenant plugins, and CI Path C DDC; Wall 2 never links `gift-vm`)

### 1. Context
Compiling to `Rust-0 -> rustc -> LLVM` delivers unmatched production safety and throughput (`ADR-064`), but introduces four distinct execution needs that `rustc` alone cannot satisfy:
1. **`<=50ms` Inner Dev Loop:** `gift new && gift run`, `gift dev` hot-reload (preserving `MemDb` state), `gift repl`, and fast `gift test` iterations must feel instantaneous—never waiting 1–4s for `rustc` + linking on every keystroke.
2. **Safe Macro-Free `P3.75 const` Metaprogramming (`ADR-020`):** Evaluating compile-time constants, lookup tables, and read-only `std.reflect` derivations without Rust proc-macros' arbitrary filesystem/network RCE attack surface.
3. **Multi-Tenant Hot-Reloadable Plugins (`std.plugin` / `GFPLG1`):** Executing untrusted tenant pricing/policy rules inside a running Gift service with atomic hot-reload, deterministic fuel caps, and ~3ns memory reset.
4. **Path C Zero-`rustc` DDC Differential Oracle (Law #4):** Breaking the shared `rustc` front-end/MIR TCB by executing `L1-CIR` (`CirBody`) directly via an independent, separately bootstrapped execution engine.

Building four separate interpreters/sandboxes would guarantee semantic drift. Gift unifies all four roles into a single `#![forbid(unsafe_code)]` register-based bytecode VM: **`gift-vm` (`GFVM1`)**.

### 2. Considered Options
1. **Option A — Tree-Walking AST Interpreter + Wasmtime for Plugins + No Path C Oracle:** Use a slow AST walker for `const`/REPL and pull in Wasmtime/Cranelift for plugins.
2. **Option B — Stack-Based Bytecode VM With Re-Implemented Arithmetic/Collection Primitives:** Build a JVM/CPython-style stack VM that re-implements `Decimal<S>` and `BoundedMap` in VM-specific Rust code.
3. **Option C — Single `#![forbid(unsafe_code)]` 16-Byte Register-Based Typed VM (`GFVM1`) Sharing `gift-core-axioms::kernels` 1:1 With AOT + Weighted Fuel `WCF_upper` + `SafeBumpSlab` (Selected):** Compile `L1-CIR` (`CirBody`) directly to verified 16B register bytecode executing the **exact same** `#![no_std]` arithmetic/collection/DFA kernels as AOT `Rust-0`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (AST Walker + Wasmtime) Was Rejected:**
  * *3x Semantic Drift & Dependency Bloat:* Maintaining separate semantics across AST walking, Wasmtime, and `Rust-0` creates subtle edge-case divergences in `Decimal<S>` rounding, `BoundedMap` ordering, and `GFCBOR1` encoding, while Wasmtime adds 30+ MB and `unsafe` JIT attack surface to the base `gift` binary.
* **Why Option B (Re-Implemented Primitives) Was Rejected:**
  * *Guaranteed Kernel Drift:* Any re-implementation of `I256` single-rounding `Decimal<S>`, Hamilton residual distribution, or SoA `BoundedMap` binary search will eventually diverge from AOT `core_m0`, invalidating Path C DDC.

### 4. Locked Decision

#### 4.1 Exact `GFVM1` 16-Byte Register ISA & Zero-Drift Kernel Sharing
* **Fixed 16-Byte Aligned Instruction (`#[repr(C)]`):**
  ```rust
  #[repr(C)]
  #[derive(Copy, Clone)]
  pub struct Instr {
      pub op: Opcode,   // u8 (LoadConst, Move, Copy, CheckedAdd/Sub/Mul, DivEuclid, RemEuclid,
                        //     Cmp, BitOp, Branch, Jump, SwitchTag, MakeStruct/GetField/SetField,
                        //     MakeEnum/UnwrapEnum, Call, IntrinsicCall, BoundedFold,
                        //     YieldHostCall, ChargeFuel, Trap, Return)
      pub flags: u8,    // saturation/checked/sign bits
      pub aux: u16,     // field index / intrinsic ID / switch table ID
      pub dst: u32,     // flat u32 register window offset (zero 256/65535 reg cap!)
      pub a: u32,       // src A / base reg
      pub b: u32,       // src B / immediate / arg len
  }
  const _: () = assert!(core::mem::size_of::<Instr>() == 16);
  ```
* **Flat `u32` Register Windows & Safe `ValueSlot`:** Call frames slice a contiguous `Vec<ValueSlot>` at `reg_base: u32` (zero arbitrary 256-register cap). `ValueSlot` is a `#![forbid(unsafe_code)]` `Copy` enum (`Uninit`, `Moved` for linear/MVS-2A enforcement, `Unit`, `Bool`, `I64`, `U64`, `I128`, `U128`, `ScaledI64 { mantissa, scale }`, `WallTime(i64)`, `LogicalMono(u64)`, `EpochMillis(i64)`, `StaticStr(u32)`, `StaticDfa(u32)`, `Lease(LeaseId)`, `CoreErr(CoreErr)`, `ArenaRef(ArenaHandle)`).
* **Zero-Drift `gift-core-axioms::kernels` Sharing:** All const-generic-free slice and math kernels (`scaled`, `str`, `vec`, SoA `map` binary search + `rotate_right/left`, `StaticDfaView::is_match`, `GFCBOR1` via `gift-codec`) are factored into `#![no_std] -F unsafe_code` `gift-core-axioms::kernels` and invoked **identically** by both AOT `core_m0` and `gift-vm` `IntrinsicCall`—eliminating kernel drift by construction.

#### 4.2 Weighted Fuel Metering, Static `WCF_upper`, `SafeBumpSlab` & `GFPLG1`
1. **Linear Load-Time Bytecode Verifier (`E-VM-VERIFY-FAIL`):** Before any bytecode runs, an $O(N)$ linear verifier checks register-window bounds, `ValueSlot` type tags, valid CFG/jump targets, `ChargeFuel` presence at every basic-block entry, and acyclic `M0-ANF` invariants for Zone A modules.
2. **Weighted Fuel + Static `WCF_upper(f)`:** Every basic block executes `ChargeFuel(C_block(B))` on entry, and variable-cost intrinsics charge proportional fuel *prior* to execution (`BoundedMap` $O(\log n + n)$, `StaticDfa` $O(\text{bytes})$, `GFCBOR1` $O(\text{wire\_bytes})$). For acyclic Zone A DAGs, `gift-vm-compile` computes static `WCF_upper(f)` via $O(|V|+|E|)$ topological DP (re-verified at `GFPLG1` load), mathematically guaranteeing **zero mid-step `E-VM-OUT-OF-FUEL`** whenever `budget >= WCF_upper(entry)`.
3. **`SafeBumpSlab` (~3ns Reset, `#![forbid(unsafe_code)]`):** Composite arena values live in 3 flat vectors (`bytes: Vec<u8>`, `slots: Vec<ValueSlot>`, `headers: Vec<ObjHeader>`) with pre-allocation quota checks (`E-VM-OOM`), $O(1)$ `ArenaMark` rewind on `Return`/`Reject`, $O(1)$ `.clear()` reset (~3ns), and `crossbeam_queue::ArrayQueue` instance pooling with optional zeroization on tenant switch.
4. **`GFPLG1` Wire Container:** 64B LE header + sorted section directory (`META`, `TYPES`, `CONSTS`, `DFAS`, `IMPORTS`, `FUNCS`, `CODE`, `SWITCHES`, `FUEL_WCF`, optional `GFC1`) + trailing 32B `BLAKE3("GIFT:GFPLG1:FILE:V1\0")`, hot-reloaded atomically at step boundaries via `arc-swap` with non-blocking `YieldHostCall` capability trampolines.

#### 4.3 Unified 4-Role Execution Matrix
| `gift-vm` Role | Allowed Capabilities | Fuel / Arena Policy (`[limits.vm]`) | Key Guarantee |
| :--- | :--- | :--- | :--- |
| **Role 1: `<50ms` Dev Loop (`gift dev`/`run --dev`/`repl`)** | Dev host adapters (`MemDb`, `SimClock`, `/_gift`, `Console`) | Generous dev budget; retains `MemDb` across Tier I hot-reloads | `<=50ms` p50 hot-reload; `<=150ms` cold `gift new && gift run` offline |
| **Role 2: Air-Gapped `P3.75 const` Sandbox (`ADR-020`)** | **Zero I/O, zero FFI, zero wall-clock** (`E-CONST-IMPURE-EFFECT`); read-only `std.reflect` (`opaque`/`Secret<T>` firewalled) | Deterministic `[limits.vm].const_fuel_budget` | Zero-RCE compile-time metaprogramming; `+0 LOC` Wall 2 TCB |
| **Role 3: `std.plugin` Multi-Tenant Engine (`GFPLG1`)** | Explicit tenant capability allowlist via `YieldHostCall` | Per-tenant `plugin_fuel_budget`, `max_arena_bytes`, `WCF_upper` admission check | Atomic `arc-swap` hot-reload; ~3ns `SafeBumpSlab` reset; zero `unsafe` |
| **Role 4: Path C Zero-`rustc` DDC Oracle (`ADR-039`)** | Pure `core_m0` + `SimRuntime` host-call recorder | Matches AOT `core_m0` step budget | Bit-exact `GFCBOR1(StepDecision, State')` + `BLAKE3("GIFT:VM:TRACE:V1\0")` parity vs. LLVM & Cranelift (`E-DIFF-MISMATCH`) |

### 5. Formal & Practical Consequences
* **Formal:** Closes Universe Closure #2 and Fundamental Law #4's Path C DDC requirement using 100% `#![forbid(unsafe_code)]` Rust with mathematically proven zero kernel drift (`gift-core-axioms::kernels`) and static `WCF_upper` fuel bounds.
* **Practical:** Delivers scripting-language dev speed (`<=50ms` hot-reload, `<=30ms` REPL), zero-RCE compile-time metaprogramming, and multi-tenant plugin sandboxing inside a single tiny ~18–25 MB `gift` binary.

### 6. Cross-References
* `05_GIFT_VM_GFVM1_SPEC.md` (Full `GFVM1` opcode table & `GFPLG1` wire layout)
* `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md` (`<=50ms` dev loop & `gift repl`)
* **ADR-020** (`P3.75 const` Sandbox), **ADR-026** (`gift-vm` 4 Roles), **ADR-039** (Law #4 DDC), **ADR-063** (5-Tier IR), **ADR-065** (Pluggable Backends)

---

## Appendix: Part 8 Constitutional Compliance & Zero-Drift Verification Matrix

| ADR ID | Global Keywords Added | `@` Attributes Added | Wall-2 (`gift-verifier`) LOC Added | Zone A/B `unsafe` Added | Target / Layer Scope | Primary IR / Backend / ABI / Runtime Lock |
| :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **ADR-063** | `+0` (frozen at 30) | `+0` (0) | `+0` (`{syn, sha2}` only) | `0` | Compiler IR (`P0..P7`) | 5-tier target-independent IR (`CST/AST` $\to$ `L0-HIR` $\to$ `L1-CIR` $\to$ `L1-MemIR` $\to$ `M0-ANF`) |
| **ADR-064** | `+0` | `+0` | `+0` (enables `{syn, sha2}`) | `0` | Prod Backend (`P7`) | `Rust-0 -> rustc -> LLVM`, zero proc-macros, 5 borrowck-immunity lowerings, Anti-NIH crates |
| **ADR-065** | `+0` | `+0` | `+0` | `0` | Multi-Backend (`P7`) | `CodegenBackend` over `L1-MemIR`/`M0-ANF`: `Cranelift`, `C23` Path C DDC, `Wasm32`/WASI P2, Polyglot SDKs |
| **ADR-066** | `+0` | `+0` | `+0` | `0` | Release Packaging | Honest Ghidra/IDA posture, `-C strip=symbols -C debuginfo=0`, `E-SEC-RELEASE-LEAK`, offline `GFTSPAN2` |
| **ADR-067** | `+0` | `+0` | `+0` | `0` | Incremental (`Salsa`) | Salsa 2022 `ModuleSlot` + 4-hash `GFI1 v2` early cutoff + From-Scratch Equivalence (`--verify-repro`) |
| **ADR-068** | `+0` | `+0` | `+0` | `0` | Lowering (`P3.5`) | 100% zero-vtable `coherent handle` erasure, `E-TYP-POLY-RECURSION`, 3-layer code-size deduplication |
| **ADR-069** | `+0` | `+0` | `+0` | `0` | Zone B (`dist_m2`) | ~600-LOC ANF `PersistedCps<S>` flat trampoline + `GSP2` (64B header + `CpsTenantHeader` MAC + `GFCBOR1` + BLAKE3) |
| **ADR-070** | `+0` | `+0` | `~85` (budgeted `stack_bound.rs`) | `0` | Zone A (`core_m0`) | 24B `CoreErr`, 32B `StepCtx`, `<=64B` `StepDecision`, SoA `BoundedMap`, 5-arg `step()`, `-O0` `<=16 KB` stack DP |
| **ADR-071** | `+0` | `+0` | `+0` | `0` | Runtime (`Zone B/C`) | Structured `std.conc` loser drain, `ProdRuntime` (`tokio`) / `SimRuntime` (`EventPQ`) parity, `rtrb` `GFTREC01` |
| **ADR-072** | `+0` | `+0` | `+0` | `0` | Embedded VM (`GFVM1`) | `#![forbid(unsafe_code)]` 16B register ISA, `gift-core-axioms::kernels` sharing, `WCF_upper`, `SafeBumpSlab`, 4 unified roles |

*End of Part 8 (`ADR-063` – `ADR-072`). Combined with Parts 1–7 (`ADR-001` – `ADR-062`), the Gift v1.0 Master Architecture Decision Record Encyclopedia now preserves all **72 locked architectural judgments** across Milestones 1–37 as permanent institutional knowledge.*
