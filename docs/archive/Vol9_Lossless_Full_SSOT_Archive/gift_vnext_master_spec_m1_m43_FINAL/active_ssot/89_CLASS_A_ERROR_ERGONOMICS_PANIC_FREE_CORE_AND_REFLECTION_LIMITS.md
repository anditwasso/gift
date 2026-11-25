# 89. v1.0 Irreversible Lock A26: Panic-Free Core Constitution, Structured Error Context (`! E`) Ergonomics & Permanent Reflection/Metaprogramming Limits

**Document ID:** `89_CLASS_A_ERROR_ERGONOMICS_PANIC_FREE_CORE_AND_REFLECTION_LIMITS.md`  
**Milestone:** Milestone 41 — Pure Design Only (Zero Rust Implementation)  
**Problem Solved:** **v1.0 Irreversible Class A26** — Zero-Panic Core Constitution, Structured Error Context & Causality Chain (`! E`) Ergonomics, Anonymous ACI Error Union Disambiguation, and Permanent Metaprogramming / Runtime Reflection Boundary  
**ADR Lock:** `ADR-110` (Static Zero-Panic Zone A & `std.core`, 4-Cause Physical-Impossibility `Halt` Boundary, Dual-Zone `ErrorTrace` / Hardened Numeric `CoreErr(u16, SpanId)` Stripping, Nominal ACI Error Union Disambiguation, and Permanent Ban on Procedural Macros & Runtime Reflection Replaced by 8 Structural `derive(...)` + `GFI1 v2` Schema Manifests)  
**Authoritative Cross-References:**
- `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution)
- `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`CoreErr` 24B `#[repr(C)] Copy` ABI, `GFI1 v2`, `GFTSPAN2`, SHA-256 vs BLAKE3 Split)
- `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (`NC-03` 24B `CoreErr` zero-padding lock, Class 1 vs Class 2 `[limits.*]`)
- `14_GOD_TIER_ZERO_DOWNTIME_SCHEMA_TYPESTATE_CPS_MIGRATION.md` (Axiom A2 `SchemaLens`, `#N` Wire Tags & `_ #N` Tombstones)
- `15_GOD_TIER_TRAIT_FREE_COHERENT_POLYMORPHISM.md` (`coherent handle` Open-World Coherence & Orphan Rule)
- `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (Zero-RCE `gift-pkg`, `GFTSPAN2` Zero-Leakage Symbolication)
- `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` & `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (`gift.diag.v1` Orthogonal Diagnostic Codes)
- `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (`std.core`, `std.err`, `SpanId`, `ErrorCode`)
- `29_PARETO_ZERO_BOILERPLATE_REFINEMENT_AND_ARITHMETIC.md` (Checked `+` SMT discharge vs Fallible `+?`/`-?`/`*?`/`/?`/`%?` `! ArithErr`)
- `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` & `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md` (169-Production Closed EBNF: `DeriveClause`, `ErrorUnion`, `CatchExpr`)
- `39_AUDIT_ERROR_UNIONS_AND_ACI_ROW_SOLVER.md` (Canonical Sorted ACI `! E1 | E2` Semilattice)
- `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` & `70_V1_LOCK_PERSISTED_CPS_PARALLEL_RACE_COMPENSATE_SOUNDNESS.md` (4-Way Outcome Lattice `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, Laws R1–R8)
- `48_INCREMENTAL_COMPILATION_SALSA_AND_GFI1_V2.md` & `79_V1_LOCK_PUBLIC_API_SEMVER_AND_BINARY_COMPAT_CONTRACT.md` (`GFI1 v2` 6-TLV Layout & `0x0005 SCHEMA_WIRE_MANIFEST`)
- `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md` (24B `CoreErr`, Static Zone A Stack-Frame Bound `<= target.thread_stack_bytes / 4`)
- `73_V1_LOCK_EVALUATION_ORDER_AND_SIDE_EFFECT_SEQUENCING.md` (Unified Reverse-LIFO `ScopeStack` & `Halt` Freeze Semantics)
- `74_V1_LOCK_EQUALITY_ORDERING_HASHING_AND_NUMERIC_COERCION.md` (Total `Eq`/`Ord`/`Hash` & Float `NaN` Quarantine)
- `75_V1_LOCK_NEVER_TYPE_CONTROL_FLOW_AND_LABELED_LOOPS.md` (First-Class Bottom Type `Never` ($\bot$))
- `77_V1_LOCK_CONST_INIT_ORDER_AND_ZERO_GLOBAL_MUT_STATE.md` (Acyclic Fuel-Metered `P3.75 const let` in `gift-vm` Role 4)
- `78_V1_LOCK_PATTERN_COMPLETENESS_GUARDS_AND_BINDING_RULES.md` (Maranget Exhaustiveness & Flow-Sensitive `is` Narrowing)
- `80_V1_LOCK_EXTERN_FFI_SURFACE_AND_PANIC_FIREWALL.md` (Zone C 4-Stage Panic Firewall & `FfiSafe`)

**Constitutional Compliance Locks:**
- **+0 Global Keywords (Law 6):** Strictly within the 30 frozen global reserved words (`catch`, `fail`, `match`, `with` remain global; `derive`, `err` remain LL(2) contextual).
- **+0 `@` Attributes (Law 4):** `TokenKind::At` remains permanently banned (`E-LEX-NO-AT`). Structural deriving uses frozen `derive(Eq, Ord, ...)` syntax — never `@derive(...)` or `#[derive(...)]`.
- **+0 Top-Level Constructs (Law 5):** Strictly within the 7 constructs (`use, type, effect, fn, handle, spec, design`).
- **+0 Wall 2 TCB (Law 12):** `gift-verifier` remains strictly `{syn, sha2}` with **`+0` LOC** and **`+0` crates** — Zone A (`core_m0`) zero-panic enforcement uses the existing `syn` AST gate + link-time `core::panicking` symbol absence check.
- **Naming Constitution (Law 7):** `UpperIdent` (`PascalCase`, no `_`) for 100% of types, effects, error variants, and derivables (`CoreErr`, `ErrorTrace`, `HaltReason`, `SpanId`, `ArithErr`, `Eq`, `Codec`); `LowerIdent` (`snake_case`) for 100% of values, fields, functions, and modules (`fatal`, `context`, `std.core`, `std.err`).
- **Zero Arbitrary Magic Numbers (Law 9):** `ErrorTrace` frame depth and KV field limits live in `gift.toml [limits.error]`, never hardcoded compiler magic numbers; only the 24B `CoreErr` wire/ABI layout is a Class 1 physical/protocol constant.
- **Cryptographic & Wire Separation (`HC-03` / `HC-09` / `NC-04`):** SHA-256 exclusively inside Wall 2 TCB (`GFC1 v2`, `GFI1 v2`); BLAKE3 exclusively outside Wall 2 (`GFTSPAN2`, `GFCBOR1`, `GSP2`, `GFAUDIT1`, `SchemaFingerprint`).

---

## 0. Executive Summary: Why Panic-Freedom, Structured `! E`, and Zero-Macro Reflection Are Irreversible v1.0 Laws

Every production systems and backend language eventually suffers from three compounding failure modes if they are not locked at v1.0:

1. **Silent Panic Rot:** Once a standard library ships `.unwrap()`, panicking `arr[i]`, and debug-only overflow traps, every downstream crate inherits un-typed crash paths that bypass the type system, corrupt durable state machines, and create dev-vs-release divergence.
2. **Error Ergonomics Collapse:** Languages that ban exceptions without structured causality chains and clean anonymous error unions push developers either toward stringly-typed `Box<dyn Error>` / `anyhow` (destroying exhaustiveness and Zone A `no_alloc` purity) or toward giant boilerplate `From` pyramids that leak `Secret<T>` values and source paths into production error strings.
3. **Metaprogramming & Reflection Capture:** Once a language permits Turing-complete procedural macros (Rust `proc_macro`, C++ templates, Lisp macros) or unrestricted runtime reflection (`Any`/`TypeId`, Java `java.lang.reflect`, Go `reflect`), the entire ecosystem builds critical frameworks on compile-time arbitrary code execution (permanent supply-chain RCE) and runtime encapsulation bypasses (breaking TINI secrecy, taint invariants, and Wall 2 verification).

### Comparative Landscape vs. Gift v1.0 Lock A26

| Dimension | Rust | Go | Java / Kotlin | Zig | **Gift v1.0 Lock A26 (This Spec)** |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Core Panic Surface** | `unwrap()`, `arr[i]`, release-wrapping / debug-panicking `+`, `todo!()` ubiquitous in `core` | `nil` deref, slice panic, map concurrent-write fatal, `recover()` catches panics | Unchecked `RuntimeException`, `NullPointerException`, `ClassCastException` | ReleaseFast UB on overflow/bounds unless checked; `unreachable` | **Statically Panic-Free Zone A & `std.core`**: Zero `unwrap()`, SMT-discharged or `! E` indexing/overflow/div0; Wall 2 AST + link-time zero-`panicking` proof |
| **`Halt` / Abort Boundary** | `panic!` (unwind or abort) conflates programmer bugs, OOM, and domain assertions | `panic()` catchable via `recover()`; OOM kills process | `Error` (`OutOfMemoryError`, `StackOverflowError`) catchable in `catch (Throwable)` | `@panic` handler customizable | **Closed 4-Cause `HaltReason`**: ONLY Zone B/C `Oom`, OS `StackOverflow`, `main`/test-only `fatal(...)`, or Zone C `ForeignAbort`; **statically uncatchable** (`E-REC-CATCH-HALT`) |
| **Error Context & Traces** | `anyhow`/`eyre` heap `Backtrace` (erases static types) or manual `thiserror` boilerplate | `fmt.Errorf("%w")` heap wrapping; no stack trace without 3rd-party libs | Full JVM stack trace allocated on every exception throw (heavy + leaks internals) | Error Return Trace (debug/ReleaseSafe only; no structured KV) | **Dual-Zone Split**: Zone A stays 24B zero-alloc `CoreErr`; Zone B attaches bounded TINI-safe `ErrorTrace` under `Observe`/debug, **stripped to numeric `CoreErr(u16, SpanId)`** in hardened release + offline `GFTSPAN2` symbolication |
| **Error Union Collisions** | Manual `enum` wrapping (`From` impls); no anonymous ACI unions | Untyped `error` interface; `errors.Is` runtime linear scan | Checked exception lists (no union algebra, no row polymorphism) | Flat global error set (name collisions silently merge unrelated errors!) | **Nominal Type-Indexed ACI Semilattice (`! E1 \| E2`)**: Same `FqTypeId` collapses idempotently; distinct types with same short name stay separate & require qualification (`E-ERR-AMBIGUOUS-PAT`) |
| **Metaprogramming & Reflection** | Turing-complete `proc_macro` (compile-time RCE) + `std::any::Any` | Runtime `reflect` (bypasses invariants, heap allocs) | Runtime reflection (`setAccessible(true)` breaks encapsulation) + annotation processors | `comptime` type reflection (unbounded compile-time computation) | **Zero Proc-Macros, Zero Runtime `Any`/`TypeId`**: 8 closed-world compiler-synthesized structural `derive(...)` + SHA-256-verified **`GFI1 v2` compile-time schema manifests** + metered `P3.75 const let` |

### The Three Locked Pillars of Class A26

1. **Pillar 1 — Zero-Panic Core Constitution (`§1`):** Zone A (`core_m0`) and `std.core` are statically, mechanically panic-free. Every partial operation is either SMT-discharged at compile time (`P2.0`/`P6` + `GFC1 v2`) or typed `! E`. `Halt` is sealed to an exhaustive 4-cause physical-impossibility boundary (`Oom`, `StackOverflow`, `main`/test `fatal(...)`, Zone C `ForeignAbort`).
2. **Pillar 2 — Structured Error Context & Nominal ACI `! E` Ergonomics (`§2`):** Zone A carries zero-alloc value-only `E` (`<= 24B` `CoreErr`), while Zone B attaches structured, TINI-safe `ErrorTrace` causality chains behind `Observe` / debug builds — automatically stripped to compact numeric `CoreErr(u16, SpanId)` in hardened release builds with zero source-path or secret leakage. Anonymous ACI error unions (`! E1 | E2`) follow strict nominal `FqTypeId` disambiguation and Maranget-exhaustive `catch` / residual-subtraction rules.
3. **Pillar 3 — Permanent Metaprogramming & Reflection Boundary (`§3`):** Turing-complete procedural macros and runtime reflection (`Any`/`TypeId` downcast) are permanently banned in Gift v1.0. 99% of legitimate boilerplate is eliminated by 8 closed-world compiler-synthesized structural `derive(...)` targets (`Eq`, `Ord`, `Hash`, `Codec`, `Debug`, `Display`, `Default`, `Arbitrary`), while schema-driven codegen, SDKs, and wire tooling consume read-only `GFI1 v2` (`0x0005 SCHEMA_WIRE_MANIFEST`) artifacts with zero compile-time RCE.

---

## 1. Pillar 1 — The Zero-Panic Core Constitution (`[A26-ZERO-PANIC]`)

### 1.1 Static Panic-Freedom Law for Zone A (`core_m0`) and `std.core`

In Gift v1.0, **panic-freedom in Zone A and `std.core` is not a coding convention — it is a machine-checked theorem enforced by both Wall 1 (`gift-check` + SMT) and Wall 2 (`gift-verifier` + link-time symbol audit).**

> **Theorem A26.1 (Zone A & `std.core` Static Panic-Freedom):**  
> For every well-typed Gift v1.0 module $M$ compiled into Zone A (`core_m0`) or residing in `std.core` under `--release` / `--strict`:
> 1. Every expression $e \in M$ evaluates either to a normal value `Ok(v)` or to a statically declared typed error `Fail(e_err)` where `e_err` fits in the 24-byte `CoreErr` ABI (no `Halt`, no `panic!`, no UB).
> 2. The compiled `core_m0` object artifact contains **zero** references to `core::panicking::panic`, `core::panicking::panic_fmt`, `core::panicking::panic_bounds_check`, or `core::slice::index::slice_end_index_len_fail`.
> 3. Every Zone A `step()` transition terminates within static stack bound `<= target.thread_stack_bytes / 4` (`Doc 50`) and zero heap allocations (`#![no_std]`, no `alloc` crate).

#### Complete Elimination Table of Traditional Panic Vectors

| Traditional Panic Vector | Status in Zone A & `std.core` | Static / Typed Mechanism in Gift v1.0 | Compile-Time Diagnostic on Violation |
| :--- | :--- | :--- | :--- |
| **`Option.unwrap()` / `Result.unwrap()` / `expect()`** | **Permanently Non-Existent** | Absent from `std.core` entirely. Unwrapping requires exhaustive `match`, null-coalescing `??`, `?` propagation, or SMT-discharged flow narrowing (`if x is Some(v) { ... }` / `when x is Some`). | **`E-PANIC-NO-UNWRAP`** (helpful diagnostic if a Rust developer types `.unwrap()` or `.expect()`, offering `??`, `?`, or `match` quick-fix) |
| **Unchecked Indexing (`arr[i]`, `xs[a..b]`)** | **SMT-Discharged or Fallible** | Direct `arr[i]` requires a `P2.0`/`P6` SMT proof of `0 <= i < arr.len()` (recorded in `GFC1 v2`); otherwise callers MUST use `arr.get(i) -> T?` or `arr.at(i) -> T ! IndexOutOfBounds`. Lowered in `core_m0` via total slice helpers with zero panicking index ops. | **`E-VER-INDEX-UNPROVEN`** |
| **Integer Overflow (`+`, `-`, `*`, unary `-` on `MIN`)** | **SMT-Discharged or Fallible/Explicit** | In Zone A, `+ - *` keep type `T` ONLY when SMT proves no overflow (`Doc 29`); otherwise callers MUST use fallible `+?`/`-?`/`*?` (`-> T ! ArithErr`), `.saturating_*()`, or `.wrapping_*()`. Lowered in `core_m0` exclusively to checked/saturating/wrapping intrinsics (zero dev/release divergence). | **`E-VER-OVERFLOW-UNPROVEN`** |
| **Division / Remainder by Zero (`a / b`, `a % b`, `MIN / -1`)** | **SMT-Discharged or Fallible** | Direct `/` and `%` require SMT proof of `b != 0` (and `!(a == MIN && b == -1)` for signed ints); otherwise callers MUST use `/?` / `%?` (`-> T ! DivByZero \| ArithErr`). | **`E-VER-DIVZERO-UNPROVEN`** |
| **Non-Exhaustive `match` / `unreachable!()`** | **Statically Impossible** | Maranget pattern matrix + refined interval exhaustiveness (`Doc 78`) + `Never` ($\bot$) absurdity elimination (`Doc 75`). No `unreachable!()`, `todo!()`, or `unimplemented!()` exists in Zone A. | **`E-PAT-NON-EXHAUSTIVE`** / **`E-DECIDE-UNRESOLVED`** |
| **UTF-8 String Slicing (`s[i..j]`)** | **Permanently Banned on `Str` / `BoundedStr<N>`** | Byte-offset slicing is forbidden on UTF-8 strings; callers use `.as_bytes().get(i)` or fallible `.slice_utf8(start, end) -> Str ! Utf8BoundaryErr`. | **`E-TYP-NO-BYTE-SLICE-STR`** |
| **Bounded Collection Overflow (`BoundedVec.push`, `BoundedMap.insert`)** | **Typed `! CapExceeded` or SMT-Discharged** | Every capacity-mutating op on `BoundedVec<T, N>`, `BoundedMap<K, V, N>`, `BoundedStr<N>` returns `! CapExceeded` (unless SMT proves `len < N` for a total `.push_proven()`). Never panics. | **`E-VER-CAP-UNPROVEN`** |
| **Unresolved `decide` Holes / Expired `by trust`** | **Checked `CoreErr` in `--dev`; Hard Error in `--release`/`--strict`** | `--dev` lowers unresolved `decide` and `by trust` to explicit checked runtime guards returning `CoreErr` (never `panic!`). `--release` / `--strict` rejects unresolved `decide` (`E-DECIDE-UNRESOLVED`) and expired `by trust` (`E-SPEC-TRUST-EXPIRED`). | **`E-DECIDE-UNRESOLVED`** / **`E-SPEC-TRUST-EXPIRED`** |
| **Zone B / C Arithmetic (`+`, `-`, `*`)** | **Checked Everywhere (Zero Dev/Release Drift)** | Zone B compiles with `-C overflow-checks=on` in **both** `--dev` and `--release` (trapping to `Fail(ArithErr)` or explicit `.wrapping_*`/`.saturating_*`); Zone C defaults to checked with opt-in `.wrapping_*`/`std.simd` identical in dev and release (`Doc 29`). | N/A (runtime checked; zero silent release wrap) |

### 1.2 Wall 2 (`gift-verifier`) Mechanical Zero-Panic Gate (`Gate G1-NOPANIC`)

Because Wall 1 (`gift-check`, SMT solvers, codegen) is **untrusted** under Law 12, Wall 2 (`gift-verifier`, strictly `{syn, sha2}`) independently verifies Zone A panic-freedom via a two-layer mechanical gate with **`+0` new crates**:

1. **Layer 1 — `syn` AST Token & Call-Site Banlist (`core_m0`):**
   - Rejects any macro invocation of `panic!`, `unreachable!`, `todo!`, `unimplemented!`, `assert!`, `assert_eq!`, `assert_ne!`, `debug_assert!`.
   - Rejects any method call named `.unwrap`, `.expect`, `.unwrap_err`, `.expect_err`, `.unwrap_unchecked`.
   - Rejects raw `Expr::Index` (`arr[i]`) and raw unchecked `BinOp::{Add, Sub, Mul, Div, Rem}` in `core_m0` — `P7` codegen MUST emit `gift_core_axioms::checked_*` / `wrapping_*` / `saturating_*` / `proven_get` wrappers whose `Err` branch maps to `CoreErr` (or is proven dead by `GFC1 v2` certificate check).
   - Enforces `#![no_std]` and `#![forbid(unsafe_code)]` at crate root.
2. **Layer 2 — Link-Time Zero-`panicking` Symbol Proof (`gift build --release --strict`):**
   - After compiling `core_m0` to its object file (`core_m0.o`), the release verification step inspects the undefined symbol table (`nm`/`object` check in `gift-cli`, outside Wall 2) and asserts **zero undefined references to `core::panicking::*`**. If LLVM fails to eliminate any panic stub inside `core_m0`, the build fails closed with **`E-VER-CORE-PANIC-SYMBOL-LEAK`**.

### 1.3 Exact Exhaustive Boundary of `Halt` (The 4-Cause Physical Impossibility Constitution)

Under Gift v1.0's Unified 4-Way Outcome Lattice (`Doc 41`, `Doc 70`, `Doc 73`):

$$\text{Ok}(v) \;\sqsubseteq\; \text{Fail}(e) \;\sqsubseteq\; \text{Cancel}(\text{tid}, r) \;\sqsubseteq\; \text{Halt}(h)$$

`Fail(e)` represents **every typed, recoverable domain, I/O, arithmetic, or validation failure** (`! E`).  
`Cancel(tid, r)` represents **structured cooperative cancellation** (timeout, `race` loser, nursery sibling failure, `SIGTERM`).  
`Halt(h)` is the **strictly absorbing top element** reserved **exclusively** for unrecoverable physical impossibility, explicit top-level aborts, or foreign-code corruption.

#### Closed 4-Cause `HaltReason` Enumeration (Frozen for v1.0)

```gift
// Frozen in std.err — non-extensible by user libraries
export type HaltReason =
  | Oom                                     // Cause 1: Heap exhaustion in Zone B/C
  | StackOverflow                           // Cause 2: OS guard-page stack exhaustion in Zone B/C
  | FatalAssert(span: SpanId)               // Cause 3: Explicit fatal(...) in main or test only
  | ForeignAbort(info: HostPanicInfo)       // Cause 4: Zone C FFI panic/abort firewall (Doc 80)
```

| Cause | Reachable Zones | Exact Trigger | Can Zone A Trigger It? | Runtime Semantics & Recovery Behavior |
| :--- | :--- | :--- | :--- | :--- |
| **1. `HaltReason.Oom`** | Zone B (`dist_m2`), Zone C (`app_host`) | OS allocator returns null / container cgroup memory ceiling hit during heap allocation (`Vec`, `Map`, `CowArc`, `ErrorTrace`). | **NO** (Zone A is `#![no_std]`, zero-`alloc`) | Allocator hook aborts current Zone B task or process cleanly without allocating; active `Db.tx` rolls back on connection drop; durable `compensate` stack **frozen** as `Halted` (Law 19 R8). |
| **2. `HaltReason.StackOverflow`** | Zone B (`dist_m2`), Zone C (`app_host`) | OS stack guard page fault (deep Zone B recursion or foreign C stack blowup). | **NO** (Zone A statically proven `<= stack / 4` by Wall 2, `Doc 50`) | Hardware guard page traps immediately; process/worker terminates cleanly; `IsolatedPool` supervisor converts child exit to `ForeignAbort` (`Doc 80`). |
| **3. `HaltReason.FatalAssert(SpanId)`** | Zone B/C **`main` entrypoint** & **`test`/`spec example`** blocks ONLY | Explicit call to `std.err.fatal(msg: Str) -> Never` (e.g., invalid CLI bootstrap config in `main`, or violated test invariant). | **NO** (`E-ZON-FATAL-IN-ZONE-A`); also **banned in exported library fns** (`E-ZON-FATAL-IN-LIB`) | Returns `Never` ($\bot$); unwinds `HandlerFrame`s (rolling back any open `Db.tx`), **freezes** durable `compensate` stack, emits `GFTSPAN2`-symbolicatable `FatalAssert(SpanId)` to `Observe`/`stderr`, exits non-zero. |
| **4. `HaltReason.ForeignAbort(HostPanicInfo)`** | Zone C (`app_host`) FFI boundary | Rust `panic!` caught by `catch_unwind` in `host_rust`, `IsolatedPool` worker `SIGABRT`/`SIGSEGV`, or C-ABI invariant breach (`InvalidBool`) (`Doc 80`, `ADR-101`). | **NO** (Zone A/B cannot invoke FFI: `E-ZON-FFI-OUTSIDE-ZONEC`) | 4-stage Zone C trampoline catches panic (zero unwind across FFI UB), runs `QuarantineGuard` + `ZeroizeOnDrop`, strips dynamic panic string (`Secret<T>` safe), raises `Halt(ForeignAbort)` into Zone B nursery. |

#### Three Non-Negotiable `Halt` Laws

1. **Statically Uncatchable (`[A26-HALT-UNCATCHABLE]`):** `catch` operates strictly on `Fail(e)` (the `! E` channel). Neither `catch { _ => ... }` nor any user `handle` can intercept `Halt(h)` (`E-REC-CATCH-HALT` if a `catch` arm attempts to match `Halt` or `HaltReason`). Only the top-level Zone C runtime supervisor (`app_host`) and `test` harness (`expect Halt` in `spec example`, `Doc 81`) observe `Halt`.
2. **Saga Freeze Law (Law 19 R8 / `Doc 73 §3`):** On `Halt(h)`, active local `Db.tx` handlers **always roll back** (never commit partial work), `Secret<T>` buffers **always zeroize**, and persisted Saga `CompensateFrame`s are **FROZEN (never executed)** and recorded as `Halted` in `GSP2`/`GFAUDIT1`. Executing arbitrary compensation logic after OOM or foreign memory corruption risks compounding corruption; operator/reconciler recovery resumes from the immutable `Halted` checkpoint.
3. **Zero Library `fatal(...)` Pollution (`[A26-NO-LIB-FATAL]`):** Calling `std.err.fatal(...)` inside Zone A triggers **`E-ZON-FATAL-IN-ZONE-A`**. Calling `std.err.fatal(...)` inside any non-`main`, non-test library function triggers **`E-ZON-FATAL-IN-LIB`** — forcing every reusable library to model failure honestly via `! E` or SMT preconditions rather than hiding aborts inside dependencies.

---

## 2. Pillar 2 — Error Context & Causality Chain (`! E`) Ergonomics (`[A26-ERR-CONTEXT]`)

Gift v1.0 resolves the classic tension between **zero-allocation core performance** (needed in Zone A `core_m0` and hardened production services) and **rich, debuggable causality chains** (needed in Zone B distributed orchestration and development) via a **stratified dual-zone representation with compile-time trace erasure**.

### 2.1 Dual-Zone Error Representation: Zone A Value-Only `E` vs. Zone B `ErrorTrace`

#### Layer A — Zone A (`core_m0`): Zero-Alloc Value-Only `E`

In Zone A, every error type `E` appearing in `-> T ! E` MUST satisfy the static structural predicate `CoreErrSafe(E)`:
- `size_of(E) <= 24` bytes, `Copy`, zero heap pointers (`Str`, `Vec`, `Map`, `CowArc` forbidden — `E-ZON-NON-CORE-ERR`).
- Zero `Secret<T>` or `SealedPii<...>` fields inside `E` (`E-IFC-SECRET-IN-ERR`, enforcing TINI).
- Lowers to the frozen **24-byte `#[repr(C)] Copy` `CoreErr` ABI** (`Doc 04`, `Doc 11 NC-03`, `Doc 50`):

```
CoreErr (24 bytes, #[repr(C)], Copy, zero uninit padding):
+--------------------+--------------------+----------------------------------+
| code: ErrorCode    | span: SpanId       | ctx: [i64; 2]                    |
| (u32 = dom:u16 |   | (u32, GFTSPAN2     | (16 bytes inline numeric/enum    |
|        kind:u16)   |  source index)     |  payload — zero heap pointers)   |
| Bytes 0..4         | Bytes 4..8         | Bytes 8..24                      |
+--------------------+--------------------+----------------------------------+
```

- **Zero format strings, zero `core::fmt::Display` vtables, zero heap allocations.**
- `ErrorCode(u32)` packs `(domain_id: u16, err_code: u16)` deterministically from the canonical `GFI1 v2` error registry, giving every core error a stable `u16` numeric code within its module domain and a `SpanId(u32)` index into `GFTSPAN2`.

#### Layer B — Zone B (`dist_m2`): Structured Causality Chain (`ErrorTrace`)

In Zone B, functions returning `-> T ! E` preserve the exact static error union `E` **and** automatically carry an orthogonal, compiler-managed **causality attachment** whose physical representation depends strictly on the build profile and `Observe` capability:

| Build Mode / Capability | Runtime Representation of `Fail(e)` in Zone B | Heap Allocation? | Source Paths / Notes Included? | Symbolication |
| :--- | :--- | :--- | :--- | :--- |
| **Dev / Test / DST (`--dev`, `gift test`, `gift test --dst`)** | `(E, ErrorTrace)` — full structured causality chain attached automatically on `fail` and every `?` propagation hop | Bounded `CowArc<TraceNode>` (capped by `[limits.error].max_trace_frames`, default `64`) | Yes: `SpanId`, `.gift` fn symbol, `.context(...)` notes, structured `Public` KV pairs | Live `GFTSPAN2` symbolication (zero Rust frame leakage) |
| **Release with `Observe` (`--release` + `with Observe`, `[observe] error_traces = "structured"`)** | `(E, ErrorTrace)` — structured frames recorded strictly at `?` / `.context(...)` edges (zero DWARF stack walking!) | Bounded `CowArc<TraceNode>` (capped by `[limits.error].max_trace_frames`) | Structured `SpanId` + explicit `.context(...)` notes + `Public` KV pairs (redacting `Secret<T>`) | `Observe` OTel/structured log sink + `GFTSPAN2` |
| **Hardened Release (`--release --strip-traces` / `[profile.hardened]`)** | **Zero-Cost Stripped Numeric `CoreErr(u16, SpanId)`** (plus inline `E` discriminant/value) — `ErrorTrace` type erased to 0-byte `()` at `P5`! | **ZERO** allocation for trace metadata | **ZERO** strings, **ZERO** file paths, **ZERO** function names, **ZERO** `.context(...)` literals retained in binary! | Offline `gift trace symbolicate --spans target/gift_spans.bin` using `(code: u16, span: SpanId)` |

#### Ergonomic Zone B Context Attachment (Zero New Keywords)

Zone B callers enrich causality chains with zero boilerplate using `std.err` extension methods that compile to **no-ops in `--strip-traces` hardened builds**:

```gift
use std.err.{context, with_field}

fn settle_invoice(inv_id: InvoiceId, amt: Money<Usd>) -> Receipt ! LedgerErr | DbErr with Db, Observe {
  // Zone A call: returns zero-alloc CoreErr; `?` lifts (code, SpanId) into Zone B ErrorTrace root
  let entry = ledger_core.post_entry(inv_id, amt)
    .context("posting settlement entry")
    .with_field("invoice_id", inv_id.raw())?

  // Zone B call: appends propagation frame (SpanId + KV) to existing ErrorTrace
  db.commit_entry(entry)
    .context("persisting ledger entry")?
}
```

#### Strict Confidentiality & Determinism Invariants on `ErrorTrace`

1. **Zero Secret Leakage (`[A26-TRACE-TINI]`):** `.with_field(k, v)` requires `v: TraceVal`, a closed sum of `Public` primitives (`Int`, `UInt`, `Bool`, `Str`, `Decimal`). Passing `Secret<T>`, `SealedPii<T, Subject, Purpose>`, or any record containing `contains_secret(T) == true` is a hard compile error **`E-IFC-SECRET-IN-ERR-TRACE`**.
2. **Zero Zone A Contamination (`[A26-NO-TRACE-ZONE-A]`):** Calling `.context(...)` or `.with_field(...)` in Zone A is rejected with **`E-ZON-TRACE-IN-ZONE-A`** (Zone A emits pure numeric `CoreErr` with inline `[i64; 2]` context).
3. **Zero Nondeterministic Memory Addresses (`[A26-TRACE-DST]`):** `ErrorTrace` contains **only** deterministic `SpanId`, static symbol IDs, and explicit `Public` values — never raw pointer addresses, OS thread IDs, or ASLR instruction pointers — guaranteeing 100% bit-exact trace parity under `gift test --dst`.
4. **Configurable Bounds (Law 9):** Frame depth and KV count per frame are governed by `gift.toml [limits.error]` (`max_trace_frames = 64`, `max_kv_per_frame = 8`). Exceeding `max_trace_frames` sets `truncated: Bool = true` and drops oldest intermediate frames while **always preserving the root-cause frame (`frame[0]`) and the boundary frame (`frame[last]`)**.

---

### 2.2 Anonymous ACI Error Unions (`! E1 | E2`) — Formal Collision & Disambiguation Rules

In Gift v1.0 (`Doc 39`, `Doc 81`), error unions `! E1 | E2 | ... | En` form a **free Associative, Commutative, Idempotent (ACI) join-semilattice** over **canonical nominal type identities**:

$$\text{FqTypeId}(T) \;=\; (\text{PkgBlake3},\; \text{CanonicalModulePath},\; \text{TypeName},\; [\text{CanonicalTypeArgs}])$$

$$\begin{aligned}
E_1 \mid E_2 &\;\equiv\; E_2 \mid E_1 && \text{(Commutativity)} \\
(E_1 \mid E_2) \mid E_3 &\;\equiv\; E_1 \mid (E_2 \mid E_3) && \text{(Associativity)} \\
E_1 \mid E_1 &\;\equiv\; E_1 && \text{(Idempotence on identical } \text{FqTypeId}\text{)} \\
E_1 \mid \text{Never} &\;\equiv\; E_1 && \text{(Bottom identity)}
\end{aligned}$$

Because the semilattice elements are **nominal `FqTypeId`s** (not flat untagged variant names like Zig error sets), Gift v1.0 eliminates accidental cross-module error merging while keeping anonymous unions ergonomic.

#### Exhaustive 5-Case Collision & Disambiguation Matrix

| Collision Scenario | Example Union | ACI Normalization Result | `fail` Construction Rule | `catch` / `match` Pattern Rule | Diagnostic if Unqualified |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Case 1: Exact Same Type Identity** | `net.Timeout \| net.Timeout` (e.g., via two `?` hops or `..SubErr`) | **Collapses to `{ net.Timeout }`** (1 member, idempotent) | `fail Timeout` (if in scope) or `fail net.Timeout` — unambiguous | `Timeout => ...` or `net.Timeout => ...` — single arm covers it | None (valid) |
| **Case 2: Different Modules, Same Type Name** | `net.Timeout \| db.Timeout` | **Retains BOTH** (`{ db.Timeout, net.Timeout }`, 2 distinct tags sorted by `FqTypeId`) | Bare `fail Timeout` **rejected**; MUST qualify `fail net.Timeout` or `fail db.Timeout` | Bare `Timeout => ...` **rejected**; MUST qualify `net.Timeout => ...` and `db.Timeout => ...` | **`E-ERR-AMBIGUOUS-VARIANT`** (at `fail`), **`E-ERR-AMBIGUOUS-PAT`** (at `catch`) |
| **Case 3: Two Sum Types Sharing a Variant Name** | `type AuthErr = NotFound \| Expired`<br>`type DbErr = NotFound \| Deadlock`<br>Union: `! AuthErr \| DbErr` | **Retains BOTH nominal sums** (`{ AuthErr, DbErr }`, 2 outer tags) | MUST construct via sum qualifier: `fail AuthErr.NotFound` or `fail DbErr.NotFound` | Bare `NotFound => ...` **rejected**; MUST write `AuthErr.NotFound => ...` / `DbErr.NotFound => ...` OR type-level `e: AuthErr => ...` / `e: DbErr => ...` | **`E-ERR-AMBIGUOUS-PAT`** (with `MachineApplicable` quick-fix inserting qualifiers) |
| **Case 4: Distinct Nominal Types with Identical Payload** | `type ParseErr = { msg: Str }`<br>`type ConfigErr = { msg: Str }`<br>Union: `! ParseErr \| ConfigErr` | **Retains BOTH** (`{ ConfigErr, ParseErr }`, distinct runtime discriminants) | `fail ParseErr { msg: "..." }` vs `fail ConfigErr { msg: "..." }` — unambiguous | `ParseErr { msg } => ...` vs `ConfigErr { msg } => ...` — unambiguous; zero payload erasure | None (distinct nominal constructors) |
| **Case 5: Sum-Type Inclusion (`..SubErr`) Diamond** | `type Top = \| ..Left \| ..Right` where both `Left` and `Right` spread `..IoErr` | **If same `FqTypeId(IoErr)`:** collapses idempotently to 1 canonical `IoErr` tag.<br>**If different `IoErr` types:** hard compile error! | Unambiguous when single `FqTypeId`; rejected on diamond conflict | Single `IoErr` arm covers the collapsed canonical member | **`E-TYP-AMBIGUOUS-ERR-INCLUDE`** (on conflicting diamond) |

> **Key Design Theorem (`[A26-NO-SILENT-COLLAPSE]`):** Two error types in an anonymous ACI union `! E1 | E2` **never** merge merely because they share an unqualified identifier or identical structural payload. Merging occurs **if and only if** `FqTypeId(E1) == FqTypeId(E2)`.

### 2.3 Canonical Pattern Matching & Error-Set Subtraction (`catch`)

Gift v1.0 provides three clean, orthogonal ways to handle `! E1 | E2` via `catch` (`CatchExpr ::= CoalesceExpr ("catch" ("{" MatchArm* "}" | Pat "=>" Expr))*`, `Doc 81`), all checked by the exact same Maranget exhaustiveness matrix (`Doc 78`):

1. **Exhaustive Full-Union `catch` (Eliminates `! E` $\to$ `T`):**
   ```gift
   let resp: HttpResp = fetch_order(id) catch {
     net.Timeout        => fallback_cached(id)
     db.Timeout         => fallback_cached(id)
     DbErr.Deadlock     => retry_once(id)
     e: AuthErr         => unauthorized_resp(e)
   }
   // Type of `resp` is `HttpResp` (error set reduced to Never)
   ```
   - Every member of the canonical ACI union must be covered; missing any member or variant triggers **`E-PAT-NON-EXHAUSTIVE`** listing the exact missing qualified error types.
   - `PatOr` arms (`net.Timeout | db.Timeout => ...`) follow `Doc 78`'s identical-binding rule.

2. **Typed Partial Handling & Residual Propagation (Error-Set Subtraction $U \setminus S$):**
   ```gift
   // Inner call returns `! NetErr | DbErr | AuthErr`
   // Outer fn returns `! DbErr | AuthErr` (NetErr handled locally, rest re-propagated)
   fn load_account(id: AccountId) -> Account ! DbErr | AuthErr with Net, Db {
     let raw = fetch_remote(id) catch {
       e: NetErr => recover_from_cache(id, e)?   // Handles NetErr
       other     => fail other                   // Type of `other` is narrowed strictly to `DbErr | AuthErr`!
     }
     parse_account(raw)
   }
   ```
   - **Residual Type Narrowing Rule (`[A26-CATCH-SUBTRACT]`):** Inside `catch { P_1 => ..., ..., rest => ... }`, if prior arms exhaustively cover a subset of union members $S \subseteq U$, the wildcard/identifier binding `rest` has exact static type **`U \ S`** (never the full un-narrowed `U`!). Consequently, `fail rest` automatically type-checks against `-> T ! (U \ S)` with **zero boilerplate re-wrapping and zero loss of exhaustiveness** if a new error `RateLimitErr` is later added to `fetch_remote`.

3. **Zero Dynamic `Box<dyn Error>` Downcasting:**
   - Because `P4` lowers every canonical sorted ACI union into a closed, monomorphic tagged enum (24B `CoreErr` in Zone A; tagged stack enum + optional `ErrorTrace` in Zone B), matching on `! E1 | E2` compiles to a single integer discriminant jump (`O(1)`), with **zero heap boxing, zero vtables, and zero `downcast_ref`**.

---

## 3. Pillar 3 — Permanent Metaprogramming & Reflection Boundary (`[A26-ZERO-MACRO-REFLECT]`)

### 3.1 Why Gift v1.0 Permanently Bans Procedural Macros & Runtime Reflection (`Any`/`TypeId`)

Gift v1.0 makes an **irreversible v1.0 constitutional commitment**: **no Turing-complete procedural macros (`proc_macro` / token-stream rewriting / compiler plugins)** and **no runtime reflection (`std::any::Any`, `TypeId` downcasting, runtime field enumeration, or dynamic mirror APIs)** will ever exist in the language.

#### Formal 6-Axis Proof of Necessity

| Axis | Constitutional Law | Failure Mode Caused by Proc-Macros / Runtime Reflection | Gift v1.0 Structural Guarantee |
| :--- | :--- | :--- | :--- |
| **1. Zero-RCE Supply Chain** | **Law 22** | Rust `proc_macro` and `build.rs` execute arbitrary native code during `cargo check` / IDE indexing — a single compromised transitive dependency gains full developer machine RCE. | **0 LOC of user code executes at compile time** outside fuel-metered, air-gapped `gift-vm` Role 4 (`P3.75 const let`, `Doc 77`). |
| **2. Dual-Wall TCB & Spec Traceability** | **Law 12** | Arbitrary AST-rewriting macros break the 1-to-1 correspondence between `.gift` source specifications and `core_m0` / `GFC1 v2` proofs, exploding Wall 2 TCB and leaking macro-generated symbols into diagnostics. | Wall 2 (`{syn, sha2}`) verifies direct, deterministic `L1-CIR` $\to$ `core_m0` lowerings; `GFTSPAN2` guarantees zero internal leakage. |
| **3. Information-Flow Secrecy (`Secret<T>`) & Taint (`Untrusted<T>`)** | **Laws 14, 18** | Runtime reflection (`Any`/`TypeId`, Java `Field.setAccessible(true)`, Go `reflect`) lets generic or third-party code inspect `Secret<T>` fields, bypass `TaintGate`, or forge `Verified<T>`/`Safe<Sink>` tokens at runtime. | Encapsulation, `Secret<T>` opacity, and `Untrusted<T>` taint boundaries are **unbreakable at runtime** because no runtime type-mirror exists. |
| **4. Parametricity & MVS-2A Zero-Cost Abstraction** | **Law 15** | `TypeId` allows a polymorphic function `fn f<T>(x: T)` to branch on concrete runtime type identity, breaking free theorems, preventing dead-code erasure, and forcing RTTI tables into `core_m0`. | Strict parametricity holds across all generic functions; zero RTTI metadata is emitted into Zone A/B binaries. |
| **5. `<100ms` Salsa 2022 Incremental Builds & AI LSP** | **Law 23** | Unstructured proc-macros destroy fine-grained Salsa query caching and force opaque macro-expansion stalls in IDE/AI co-authoring loops. | `derive(...)` synthesis is a pure, deterministic `P1` query over the type's AST with instant `<5ms` Salsa invalidation. |
| **6. Zero Dev/DST/Release Divergence** | **Laws 11, 19** | `TypeId` hashes vary across compiler versions/builds; proc-macros commonly inject hidden global registries (`inventory`/`linkme`) violating Law 13 (zero global mutable state). | Bit-exact determinism across `Rust-0`, `gift-vm`, and `SimRuntime` DST; zero hidden link-time registries (`Doc 77`). |

- **Compile-Time Diagnostics:** Any attempt to declare a macro syntax extension emits **`E-SYN-NO-PROC-MACRO`**. Any reference to runtime reflection / `Any` / `TypeId` downcasting emits **`E-TYP-NO-RUNTIME-REFLECT`**.

### 3.2 The 99% Replacement — Closed-World Compiler-Synthesized Structural `derive(...)`

Analysis of production Rust, Go, and Java backend codebases shows that **~99% of procedural macro and reflection usage** falls into eight mechanical structural operations: equality, ordering, hashing, serialization, diagnostic/display formatting, default construction, and property-test generation.

Gift v1.0 absorbs all eight directly into the compiler via the frozen EBNF clause `DeriveClause ::= "derive" "(" PathList ")"` (`Doc 81`, `+0` global keywords, `+0` `@` tokens), synthesized in `P1` (`gift-check`) directly as `coherent handle` `L1-CIR` items:

#### Frozen v1.0 Structural `derive(...)` Matrix

| # | Derivable | Synthesized `coherent handle` | Zone A (`core_m0`) Allowed? | Exact Structural Rules & Security Rejections |
| :--- | :--- | :--- | :--- | :--- |
| **1** | **`Eq`** | `coherent handle for Eq<T>` | **YES** | Total structural field-by-field equality (`Doc 74`). **Rejects** raw `F64`/`F32` (`E-TYP-FLOAT-NOT-EQ` — use `TotalF64` or `Decimal<S>`), **rejects** `Secret<T>` (`E-DERIVE-SECRET-EQ` — prevents non-constant-time branching side-channel; use explicit `std.crypto.ct.ct_eq`), **rejects** linear `Cap`/handles. |
| **2** | **`Ord`** | `coherent handle for Ord<T>` | **YES** | Total structural lexicographic ordering in declaration order (`Doc 74`). Requires `Eq` super-effect. **Rejects** raw `F64`/`F32` (`E-TYP-FLOAT-NOT-ORD`), `Secret<T>`, linear `Cap`/handles. |
| **3** | **`Hash`** | `coherent handle for Hash<T>` | **YES** | Deterministic, portable SipHash/BLAKE3-domain structural hashing (zero `RandomState` nondeterminism $\implies$ 100% DST-deterministic `Map`/`Set` iteration). Requires `Eq`. **Rejects** `F64`/`F32` (`E-TYP-FLOAT-NOT-HASH`), `Secret<T>`. |
| **4** | **`Codec`** | `coherent handle for Codec<T>` | **YES** (`GFCBOR1` bounded) / **Zone B** (JSON/streaming) | Synthesizes monomorphic `Encoder`/`Decoder` (`GFCBOR1` RFC 8949 Canonical CBOR + JSON) respecting `#N` wire tags, `_ #N` tombstones, `as "wire_name"` aliases, and `SchemaFingerprint` (`Doc 14`, `Doc 79`). Inbound decode **always** preserves `Untrusted<T>` taint; **rejects** `Secret<T>` unless wrapped in an explicit audited encrypted envelope (`E-IFC-SECRET-CODEC`). |
| **5** | **`Debug`** | `coherent handle for Debug<T>` | **Zone B / Test** (zero-format `CoreErr` in Zone A) | Structured developer diagnostic rendering. **Automatically redacts `Secret<T>` as `"[REDACTED]"` and `SealedPii<...>` as `"[PII:REDACTED]"`** at compile time — impossible to accidentally log secrets via `Debug`! |
| **6** | **`Display`** | `coherent handle for Display<T>` | **Zone B** (or bounded `BoundedStr<N>` format in Zone A) | Human-readable formatting for unit enums, newtypes, and structured records; **automatically redacts `Secret<T>` and `SealedPii<...>`** identical to `Debug`. |
| **7** | **`Default`** | `coherent handle for Default<T>` | **YES** | Synthesizes canonical default value iff every field implements `Default` or carries an explicit record field default (`Doc 67`). **Rejects** `Secret<T>`, `Verified<T>`, `Safe<Sink>`, linear `Cap`s, and any `when`-refined type whose default violates its refinement predicate (`E-DERIVE-DEFAULT-REFINEMENT`). |
| **8** | **`Arbitrary`** | `coherent handle for Arbitrary<T>` | **Test / DST Only** (`#[cfg(test)]`) | Deterministic generator for `spec property` and `gift test --dst` (`bolero` / `SimRuntime` bridge). Emitted **strictly** in test builds (`0 bytes` in production binaries). Automatically respects `when` refinement intervals (e.g., `Int when 1 <= self <= 100`) to avoid vacuous fuzz rejection! |
| *(Zone C ABI)* | **`FfiSafe`** *(Doc 80)* | Zone C `#[repr(C)]` ABI marker | **Zone C Only** | Locked in `Doc 80` (`ADR-101`): lowers strictly to `#[repr(C)]` in Zone C Rust, rejecting `CowArc`, `Str`, `Secret<T>`, and `Design<S>`. |

#### Perfect Structural Generic Bounds & Zero-Macro Lowering (`[A26-DERIVE-PERFECT-BOUNDS]`)

Unlike Rust's `#[derive(Eq)]` (which notoriously over-constrains phantom type parameters like `struct Id<T>(u64)` with an unnecessary `where T: Eq`), Gift's `P1` synthesis inspects the **actual field types** of `type`:

```gift
export type EntityId<Tag> = { raw: U64 } derive(Eq, Ord, Hash, Codec, Debug)
// Synthesized bound in P1: NO `Tag: Eq` bound required!
// `EntityId<UnorderableTag>` still implements `Eq`, `Ord`, `Hash`, `Codec`, `Debug`.
```

- **Orphan Rule & Coherence:** Synthesized `coherent handle` items obey `Doc 15`'s RFC-2451 ordered covered-type coherence rules identically to hand-written handles.
- **Zero Proc-Macro Codegen (`P7`):** `P7` emits plain, macro-free Rust `impl GiftEq for ...` blocks — **zero `serde_derive`, zero `syn`/`quote` build dependencies, zero proc-macro `.so`/`.dylib` artifacts anywhere in `core_m0` or `dist_m2`.**

### 3.3 The Remaining ~1% — `GFI1 v2` Compile-Time Schema Manifests & Out-of-Band Codegen

What about the legitimate ~1% of use cases where teams reach for reflection or procedural macros — generating OpenAPI 3.1 specs, JSON Schema, Protobuf `.proto` files, TypeScript/Python/Swift client SDKs, SQL migration diffs, GraphQL schemas, or CLI help/parsers?

Gift v1.0 solves these **cleanly outside the compiler's trusted execution path** via **`GFI1 v2` TLV `0x0005 SCHEMA_WIRE_MANIFEST`** (`Doc 48`, `Doc 79`):

1. **Compiler-Emitted, SHA-256-Verified Schema Manifest (`GFI1 v2`):**
   - Every compiled Gift package automatically emits a deterministic, span-erased `GFI1 v2` binary artifact containing TLV `0x0005 SCHEMA_WIRE_MANIFEST`:
     - All exported `type` declarations (records, sums, opaque newtypes, `when` refinement bounds, default values).
     - All `#N` wire tags, `_ #N` tombstones, `as "wire_name"` aliases, and BLAKE3 `SchemaFingerprint`s.
     - All `design` `states {}` typestate transition graphs and `effect` operation signatures.
     - Exact `contains_secret` / `SealedPii` classification flags (so external schema generators never accidentally expose secret fields in OpenAPI/SDK schemas!).
2. **Zero-RCE Read-Only Consumption (`gift schema export` / `gift bindgen` / `gift check --semver`):**
   - External tools read `GFI1 v2` as **pure passive data** — zero user code runs, zero compiler plugins load, zero network/filesystem RCE is possible.
   - `gift schema export --format json-schema|openapi-3.1|proto3` generates exact wire schemas directly from `0x0005`.
   - `gift bindgen --lang ts|python|swift|go` generates type-safe polyglot clients with identical wire tags and validation rules.
   - `gift check --semver` diffs two `GFI1 v2` manifests in `<100ms` (`Doc 79`).
3. **Pure Compile-Time Computation (`P3.75 const let`, `Doc 77`):**
   - Static lookup tables, compile-time regex compilation (`StaticDfa`), and numeric constants execute inside the fuel-metered, air-gapped `gift-vm` Role 4 (`[limits.comptime].max_const_fuel`), eliminating the need for compile-time codegen macros for static tables.
4. **Honest Residual Boundary (Permanently Out of Scope for v1.0):**
   - Arbitrary custom syntax DSLs (e.g., embedding arbitrary HTML/SQL-string token macros), runtime object-graph monkey-patching, and `Any`-based heterogeneous service locators are **permanently rejected** in Gift v1.0. SQL/analytics querying is already first-class via unified `|>` `RelPlan` (`Law 17`), and dependency injection is already first-class via Leijen algebraic `effect` + `handle` (`Law 5`).

---

## 4. Diagnostic Catalog Additions (`gift.diag.v1`)

All new diagnostics follow `Doc 44` (`gift.diag.v1`) with orthogonal prefixes, `GFTSPAN2` zero-leakage source spans, and `MachineApplicable` patches where safe:

| Code | Severity | Phase | Trigger Condition | Concrete Recovery / Quick-Fix Hint |
| :--- | :--- | :--- | :--- | :--- |
| **`E-PANIC-NO-UNWRAP`** | Error | `P1` (`gift-check`) | Attempt to call `.unwrap()` or `.expect()` on `Option`/`Result` | Replace with `?? <default>`, `?` propagation, or exhaustive `match`. |
| **`E-VER-INDEX-UNPROVEN`** | Error | `P2.0`/`P6` (SMT) | Direct `arr[i]` in Zone A without SMT proof of `0 <= i < arr.len()` | Add `when 0 <= i && i < arr.len()` precondition, or use `arr.get(i)` / `arr.at(i)?`. |
| **`E-VER-OVERFLOW-UNPROVEN`** | Error | `P2.0`/`P6` (SMT) | Direct `+`/`-`/`*` in Zone A without SMT non-overflow proof | Add range `when` bounds, or use fallible `+?`/`-?`/`*?` (`! ArithErr`), `.saturating_*()`, or `.wrapping_*()`. |
| **`E-VER-DIVZERO-UNPROVEN`** | Error | `P2.0`/`P6` (SMT) | Direct `/`/`%` in Zone A without SMT proof of `divisor != 0` (and non-`MIN/-1`) | Add `when d != 0`, or use fallible `/?` / `%?` (`! DivByZero`). |
| **`E-VER-CORE-PANIC-SYMBOL-LEAK`** | Error | `P7` / Link Audit | `core_m0.o` contains an undefined `core::panicking::*` symbol in `--release --strict` | Compiler/codegen bug report or unverified panicking intrinsic; build fails closed. |
| **`E-ZON-FATAL-IN-ZONE-A`** | Error | `P1` (`gift-check`) | Call to `std.err.fatal(...)` inside Zone A or `std.core` | Return a typed `CoreErr` via `fail ...` instead of `fatal(...)`. |
| **`E-ZON-FATAL-IN-LIB`** | Error | `P1` (`gift-check`) | Call to `std.err.fatal(...)` in library code outside `main` or `test`/`spec example` | Propagate failure via `! E` or enforce via `when` precondition. |
| **`E-REC-CATCH-HALT`** | Error | `P1` (`gift-check`) | `catch` arm attempts to match `Halt` or `HaltReason` | `Halt` is uncatchable by design (Law 19 R8); handle recoverable errors via `! E`. |
| **`E-ZON-TRACE-IN-ZONE-A`** | Error | `P1` (`gift-check`) | Call to `.context(...)` or `.with_field(...)` inside Zone A (`core_m0`) | Attach `ErrorTrace` context at the Zone B caller seam after `core_m0` returns `CoreErr`. |
| **`E-IFC-SECRET-IN-ERR-TRACE`** | Error | `P2` (IFC/Taint) | Passing `Secret<T>` or `SealedPii<...>` into `.with_field(...)` or Zone A error payload | Remove secret field or pass a non-sensitive correlation ID (`Public`). |
| **`E-ERR-AMBIGUOUS-VARIANT`** | Error | `P1` (`gift-check`) | Unqualified `fail Timeout` when `! net.Timeout \| db.Timeout` are both in the union | Qualify with module or sum type: `fail net.Timeout` or `fail db.Timeout` (`MachineApplicable`). |
| **`E-ERR-AMBIGUOUS-PAT`** | Error | `P1` (`gift-check`) | Unqualified `NotFound =>` in `catch` when multiple union members share name `NotFound` | Qualify pattern: `AuthErr.NotFound =>` / `DbErr.NotFound =>` (`MachineApplicable`). |
| **`E-TYP-AMBIGUOUS-ERR-INCLUDE`** | Error | `P1` (`gift-check`) | Diamond `..Left \| ..Right` includes two distinct types with the same unqualified name | Wrap conflicting error types in distinct nominal variants or qualify explicitly. |
| **`E-SYN-NO-PROC-MACRO`** | Error | `P0` / `P1` | Macro definition or invocation syntax attempted (`macro_rules!`, `#[proc_macro]`) | Use built-in `derive(...)`, `GFI1 v2` `gift bindgen`, or `P3.75 const let`. |
| **`E-TYP-NO-RUNTIME-REFLECT`** | Error | `P1` (`gift-check`) | Attempt to use runtime reflection / `Any` / `TypeId` dynamic downcast | Use algebraic sum types, `coherent handle`, `derive(...)`, or `GFI1 v2` schema manifests. |
| **`E-DERIVE-SECRET-EQ`** | Error | `P1` (`gift-check`) | `derive(Eq)` / `derive(Ord)` / `derive(Hash)` on a type containing `Secret<T>` | Use explicit constant-time `std.crypto.ct.ct_eq` to prevent timing side-channels. |
| **`E-DERIVE-DEFAULT-REFINEMENT`** | Error | `P1` (`gift-check`) | `derive(Default)` on a type whose structural default violates a `when` refinement | Provide an explicit valid field default or implement a smart constructor. |

---

## 5. Architecture Decision Record (`ADR-110`: Class A26 Lock)

### ADR-110: Zero-Panic Core Constitution, Dual-Zone `! E` Context Ergonomics & Permanent Zero-Macro / Zero-Reflection Boundary

- **Status:** **LOCKED (v1.0 Irreversible Class A26)** — Milestone 41
- **Context:**  
  Without a hard v1.0 lock on (1) static panic-freedom in `std.core`/Zone A and the exact boundary of `Halt`, (2) how Zone B attaches debuggable error context without bloating Zone A or leaking secrets/paths in hardened release builds, (3) how anonymous ACI error unions resolve same-name/same-payload collisions, and (4) why procedural macros and runtime reflection are permanently excluded, Gift v1.0 would drift toward Rust's `.unwrap()`/`proc_macro` supply-chain risks, Zig's flat error-name collisions, or Java's reflection encapsulation breaches.
- **Considered Options:**
  1. **Option A — Rust-Style `panic!` + `anyhow` + `proc_macro` + `Any`:** *Rejected.* Violates Law 12 (Wall 2 TCB), Law 14 (Zone A zero-alloc/total), Law 22 (Zero-RCE supply chain), and TINI secrecy.
  2. **Option B — Zig-Style Flat Global Error Sets + Unbounded `comptime` Type Reflection:** *Rejected.* Flat global error sets silently merge unrelated errors with the same name across packages (`net.Timeout == db.Timeout`), breaking modular reasoning; unbounded `comptime` reflection violates Halting mitigation (Law 11) and breaks Salsa 2022 `<100ms` incrementality.
  3. **Option C — Pure Value-Only Errors Everywhere (No Zone B `ErrorTrace`):** *Rejected.* Destroys production debuggability in Zone B distributed orchestration, pushing developers back to manual string-formatting boilerplate.
  4. **Option D — Stratified Zero-Panic Core + Dual-Zone Strippable `ErrorTrace` + Nominal ACI `! E` + 8 Structural `derive(...)` + `GFI1 v2` Manifests (Selected):** Locks static panic-freedom in Zone A & `std.core`, seals `Halt` to the 4 physical-impossibility causes, gives Zone B rich TINI-safe `ErrorTrace` that compiles down to zero-alloc numeric `CoreErr(u16, SpanId)` in hardened release builds, disambiguates ACI unions by canonical `FqTypeId`, and permanently bans proc-macros & runtime reflection in favor of 8 structural `derive(...)` + read-only `GFI1 v2` schema manifests.
- **Decision:** Adopt **Option D** permanently for Gift v1.0.
- **Consequences:**
  - *Positive:* Mathematical panic-freedom in `core_m0` & `std.core`; zero compile-time RCE; unbreakable `Secret<T>` / `Untrusted<T>` runtime encapsulation; zero secret/path leakage in hardened binaries; `<100ms` Salsa incrementality; ergonomic Zone B causality traces and residual `catch` subtraction.
  - *Negative / Mitigated:* Developers cannot write custom syntax DSL macros or runtime `Any` object inspectors. Mitigated by first-class `|>` `RelPlan` querying (Law 17), first-class `effect`/`handle` DI (Law 5), 8 compiler-synthesized structural `derive(...)` with perfect generic bounds, `P3.75 const let`, and `GFI1 v2` `gift bindgen` / `gift schema export`.

---

## 6. 25-Point Supreme Audit Constitution Compliance Verification Matrix

| Law(s) | Constitutional Requirement | Verification Against Lock A26 (`Doc 89`) | Status |
| :--- | :--- | :--- | :--- |
| **L1–L3** | Zero-Fear-of-Backend-Complexity, Pure Design First, Full Rationale Preservation | Complexity pushed into `P1` `derive(...)` synthesis, `P2.0`/`P6` SMT discharge, and `P5` trace stripping; pure design only (0 Rust LOC); full ADR-110 rationale & rejected alternatives recorded. | **PASS** |
| **L4–L8** | Zero-`@`, 7 Constructs, 30 Frozen Keywords, Lexer Naming Constitution, Clean Operators | `+0` `@` tokens (`derive(...)` only), `+0` constructs, `+0` global keywords, strict `UpperIdent`/`LowerIdent` compliance, clean `-> T ! E1 \| E2`, `catch`, `??`, `+?`/`/?`. | **PASS** |
| **L9** | Zero Arbitrary / Magic-Number Limits | `ErrorTrace` limits (`max_trace_frames`, `max_kv_per_frame`) live in `gift.toml [limits.error]`; only 24B `CoreErr` wire ABI is a Class 1 protocol constant. | **PASS** |
| **L10–L11** | Wheel-First Anti-NIH & Honest 5 Impossibilities | Reuses `GFTSPAN2`, `GFCBOR1`, `bolero`, OTel; honestly documents OOM/StackOverflow physical impossibility (`HaltReason`) and permanent out-of-scope DSL/reflection ledger. | **PASS** |
| **L12–L13** | Dual-Wall `{syn, sha2}` TCB Hygiene & Strict Evidence Lattice | `+0` LOC / `+0` crates in Wall 2; Wall 2 enforces `core_m0` zero-panic AST banlist + link-time zero-`panicking` symbol check; `by trust` lowers to checked `CoreErr`, never `panic!`. | **PASS** |
| **L14–L16** | 3-Zone Isolation, MVS-2A, Typestate/CPS Soundness | Zone A stays 24B zero-alloc `CoreErr`; Zone B uses MVS-2A `CowArc` `ErrorTrace` stripped in hardened release; Zone C FFI aborts map strictly to `Halt(ForeignAbort)`. | **PASS** |
| **L17–L18** | Unified `\|>` Querying & Multi-Tenant Secrecy/TINI | `Secret<T>`/`SealedPii` statically banned from `ErrorTrace` (`E-IFC-SECRET-IN-ERR-TRACE`), `derive(Eq/Ord/Hash/Codec)`, and auto-redacted in `derive(Debug/Display)`; no runtime reflection to bypass `Tenant`/`Session`. | **PASS** |
| **L19** | Unified 4-Way Outcome Lattice & Laws R1–R8 | Exact `Ok ⊑ Fail ⊑ Cancel ⊑ Halt` partition; `Halt` statically uncatchable (`E-REC-CATCH-HALT`), rolls back `Db.tx`, freezes durable `compensate` stack (Law R8). | **PASS** |
| **L20–L21** | Financial Exactness & Zero-Downtime Rolling Evolution | `derive(Eq/Ord/Hash)` rejects raw `F64` (`NaN` quarantine); `derive(Codec)` enforces `#N` tags, `_ #N` tombstones, `SchemaFingerprint`, and `GFI1 v2` `0x0005` manifest checks. | **PASS** |
| **L22** | Zero-RCE Supply Chain & Air-Gapped Comptime | Permanent ban on proc-macros (`E-SYN-NO-PROC-MACRO`) and `build.rs`; `GFI1 v2` schema manifests consumed strictly as passive data; `P3.75 const let` fuel-metered in `gift-vm`. | **PASS** |
| **L23–L25** | Human-AI Co-Authoring, Diagnostic Excellence & Zero-Drift SSOT | 17 orthogonal `gift.diag.v1` codes with `MachineApplicable` quick-fixes; `GFTSPAN2` zero-leakage symbolication; 100% consistent with Docs `04`, `11`, `19`, `29`, `39`, `41`, `48`, `50`, `73`–`81`. | **PASS** |
