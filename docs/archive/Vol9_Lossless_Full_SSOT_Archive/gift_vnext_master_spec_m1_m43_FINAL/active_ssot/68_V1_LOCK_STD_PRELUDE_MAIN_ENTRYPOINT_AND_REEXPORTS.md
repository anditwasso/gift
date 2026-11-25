# 68. v1.0 Irreversible Lock A5: Frozen `std.prelude`, Canonical `fn main()` Entrypoint & `export use` Module Facades

> **Document ID:** `68_V1_LOCK_STD_PRELUDE_MAIN_ENTRYPOINT_AND_REEXPORTS.md`  
> **Milestone:** Milestone 39 — v1.0 Irreversible Pre-Implementation Locks (Pure Design Only — Zero Rust Implementation)  
> **Problem Solved:** **v1.0 Irreversible Problem A5** — Frozen `std.prelude`, `fn main()` + Graceful Shutdown Contract, and `export use` Facade / Diamond Re-Export Semantics  
> **Authoritative Cross-References:**  
> - `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution, Laws L01–L25)  
> - `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md` (`control_plane_rt :9090`, `/livez`, `/readyz` 4-gate check)  
> - `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (Filesystem-as-Module, 4-Tier Visibility Lattice, `facade_only`)  
> - `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (`gift.diag.v1` NDJSON Schema & Orthogonal Code Registry)  
> - `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (`P1.0` Fixed-Point Name Resolution, `GlobalDefId`, `GFI1 v2`, Contextual `spec` Prelude)  
> - `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md` (`NurseryScope`, 4-Way Outcome Lattice, `ProdRuntime`/`SimRuntime` Parity, 5-Phase `ShutdownCoordinator`)  
> - `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md` (Frozen 30 `std.*` Modules, ACI Error Unions, `ObsSafe`, Dimensional Spine)  
> - `APPENDIX_A_FROZEN_EBNF.ebnf` (Closed 163-Production LL(2) Grammar)  
> - `APPENDIX_B_GIFT_TOML_LIMITS.toml` (Class 1 vs. Class 2 Limits)  
> **Constitutional Compliance Locks:** **`+0` global keywords** (frozen at 30, Law L06) · **`+0` `@` attributes** (`TokenKind::At` deleted, Law L04) · **`+0` top-level constructs** (frozen at 7, Law L05) · **`+0` new stdlib modules** (strictly frozen at 30 `std.*` modules, Doc 52) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (Law L12) · **Pure Design Only** (zero `.rs` files, Law L02).

---

## 0. Executive Summary: Why Problem A5 Is an Irreversible v1.0 Lock

Three foundational surface contracts cannot be altered after Gift v1.0 ships without breaking every package, CLI, microservice, and AI-generated codebase in the ecosystem:

1. **The Implicit `std.prelude` Surface:** Too small, and every `.gift` file opens with 12 lines of repetitive `use std.core.*` / `use std.ops.*` boilerplate that wastes LLM context and causes hallucinated imports (`use std.prim.*`). Too large—or leaking ambient I/O capabilities (`Db`, `Http`, `Clock`, `Auth`, `Money`)—and code loses instant capability auditability while LLMs accidentally reach for unsafe primitives (`F64` for money).
2. **The Executable `fn main()` & Graceful Shutdown Contract:** If CLI scripts require 40 lines of manual runtime/handler wiring, Gift fails ergonomics; if production microservices lack a deterministic, signal-aware `AppHost` lifecycle and standardized exit-code mapping across the 4-Way Outcome Lattice (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`), Kubernetes/CI orchestrators cannot distinguish domain errors (`1`) from unrecoverable halts (`2`) or graceful `SIGINT`/`SIGTERM` drains (`130`/`143`).
3. **The `export use` Facade & Diamond Re-Export Algebra:** In 100-engineer monorepos, packages refactor internal file hierarchies constantly while maintaining stable `src/lib.gift` public APIs. Without airtight visibility attenuation/promotion laws, canonical `GlobalDefId` identity across diamond re-exports, and hard bans on ambiguous re-export collisions, refactoring breaks callers or creates coherence soundness holes.

This specification locks all three contracts permanently for **Gift v1.0 (`edition = "2026"`)** with **zero new keywords, zero `@` attributes, zero new stdlib modules, and zero Wall 2 TCB expansion**.

---

## Part 1: Exact Frozen `std.prelude` (`edition = "2026"` / v1.0)

### 1.1 Architectural Identity: Compiler-Synthetic Facade (+0 New Stdlib Modules)

Per Doc 52 §1.2, Gift v1.0 strictly freezes the standard library at **30 modules** (`std.core` .. `std.plugin`). **`std.prelude` is NOT a 31st module.** It is an **edition-versioned, compiler-synthetic implicit import table** ($\Gamma_{\text{std\_prelude}}$) injected at the bottom of every `.gift` file's lexical scope during `P1.0` name resolution.

- Every symbol in $\Gamma_{\text{std\_prelude}}$ resolves to its **exact canonical `GlobalDefId`** in its owning frozen module (`PkgId(0) = ("std", 1)`).
- Writing `use std.core.{Option}` explicitly when `Option` is already in $\Gamma_{\text{std\_prelude}}$ is a harmless redundant import (`W-SYN-UNUSED-IMPORT` / `W-SYN-REDUNDANT-PRELUDE-IMPORT` with `MachineApplicable` removal fix) and resolves to the **identical** `GlobalDefId`.
- Opting out of the implicit prelude (for bare-metal custom-core packages) uses **zero `@` attributes** (Law L04); it is configured declaratively in `gift.toml`:
  ```toml
  [package]
  edition = "2026"
  prelude = "v1"   # "v1" (default) | "none" (disables implicit Γ_std_prelude; Γ_spec_prelude remains active in spec)
  ```

---

### 1.2 Exact Closed Symbol Inventory of $\Gamma_{\text{std\_prelude}}$ (31 Runtime Symbols + Contextual `spec` Prelude)

Every `.gift` file automatically has **exactly** the following symbols in scope—nothing more, nothing less:

#### Category A — Primitives & Core Types (`TypeNS`: 18 Types + 2 Option Constructors = 20 Bindings)

| # | Symbol | Canonical `GlobalDefId` (Frozen 30) | Kind / Signature | Zone | Inclusion Rationale |
| :-: | :--- | :--- | :--- | :---: | :--- |
| 1 | `Bool` | `std.core::TypeNS::Bool` | Primitive boolean (`true` / `false`) | A | Ubiquitous predicates, guards, `when`/`must` laws. |
| 2 | `Int` | `std.num::TypeNS::Int` | Canonical signed integer (`I64` runtime; exact $\mathbb{Z}$ in `spec`) | A | Default integer type for domain counts, indices, and business logic. |
| 3 | `UInt` | `std.num::TypeNS::UInt` | Canonical unsigned size/index (`U64` / `usize` in `const` length params) | A | Ubiquitous in `Str<N>`, `BoundedVec<T, N>`, lengths, and `QF_LIA` bounds. |
| 4 | `I64` | `std.num::TypeNS::I64` | Exact 64-bit signed two's-complement integer | A | Wire schemas, database `BIGINT`, explicit-width arithmetic. |
| 5 | `U64` | `std.num::TypeNS::U64` | Exact 64-bit unsigned integer | A | Counters, monotonic ticks, nanosecond durations, wire tags. |
| 6 | `U8` | `std.num::TypeNS::U8` | Exact 8-bit unsigned integer | A | Byte operations, `Decimal<const S: U8>` scale parameters. |
| 7 | `Decimal` | `std.num::TypeNS::Decimal` | `Decimal<const S: U8> = Qty<One, S>` (`I128`, $S \le 38$, `I256` single-rounding) | A | Default exact decimal; steers humans and LLMs away from IEEE-754 floats. |
| 8 | `Str` | `std.text::TypeNS::Str` | `Str<const N: UInt>` (bounded UTF-8 NFC string, `#![no_std]`) | A | Default length-bounded string for wire types, fields, and `Str<M + N>`. |
| 9 | `Bytes` | `std.bytes::TypeNS::Bytes` | Heap-backed byte buffer (MVS-2A `CowArc`) | B | Ubiquitous binary payload / wire buffer in Zone B/C services. |
| 10 | `Vec` | `std.coll::TypeNS::Vec` | `Vec<T>` growable ordered sequence (MVS-2A `CowArc`) | B | Ubiquitous dynamic collection in Zone B/C services and CLIs. |
| 11 | `Map` | `std.coll::TypeNS::Map` | `Map<K: Ord, V>` deterministic `BTreeMap` (zero hash-order nondeterminism) | B | Ubiquitous deterministic associative map in Zone B/C. |
| 12 | `Set` | `std.coll::TypeNS::Set` | `Set<T: Ord>` deterministic `BTreeSet` | B | Ubiquitous deterministic set in Zone B/C. |
| 13 | `BoundedVec` | `std.coll::TypeNS::BoundedVec` | `BoundedVec<T, const N: UInt>` zero-alloc fixed-capacity sequence | A | Primary Zone A `core_m0` sequence for `design` state machines. |
| 14 | `BoundedMap` | `std.coll::TypeNS::BoundedMap` | `BoundedMap<K: Hash + Eq, V, const N: UInt>` zero-alloc deterministic SoA map | A | Primary Zone A `core_m0` map for `design` state machines. |
| 15 | `Option` | `std.core::TypeNS::Option` | `Option<T> = \| Some(T) \| None` (backing `T?` and `??`) | A | First-class optionality (zero `nil`/`null`). |
| 16 | `Some` | `std.core::TypeNS::Some` | Variant constructor `Option.Some` | A | Enables both `Some(x)` and `.Some(x)` seamlessly in expressions & patterns. |
| 17 | `None` | `std.core::TypeNS::None` | Variant constructor `Option.None` | A | Enables both `None` and `.None` seamlessly in expressions & patterns. |
| 18 | `Unit` | `std.core::TypeNS::Unit` | Canonical unit type (synonymous with `()`) | A | Default return type for side-effectful functions and `fn main()`. |
| 19 | `Duration` | `std.time::TypeNS::Duration` | `Duration = QtyU64<NanoSec>` (`U64`, backing `DurationLit` `250ms`/`5s`) | A | Required to type every `DurationLit` literal (`timeout(250ms)`, `within 5s`). |
| 20 | `Overflow` | `std.num::TypeNS::Overflow` | `type Overflow = {}` (atomic error emitted by `+?`, `-?`, `*?`) | A | Enables `fn add(a: I64, b: I64) -> I64 ! Overflow { a +? b }` with zero imports. |

> **Zone A Legality Separation Rule (`P1.0` vs. `P4`):** `Bytes`, `Vec`, `Map`, and `Set` are in $\Gamma_{\text{std\_prelude}}$ for **name resolution** in every file, including Zone A modules. If a Zone A `core_m0` function or `design` references `Vec`, `P1.0` resolves it cleanly and `P4` emits the actionable diagnostic **`E-MEM-ZONE-A-HEAP`** (*"Zone A `core_m0` forbids heap-allocated `Vec<T>`; replace with `BoundedVec<T, N>`"*), rather than a confusing `E-RES-UNRESOLVED-NAME`.

> **Deliberate Non-Prelude Numeric & Reified Types (LLM-Safety Guardrails):**
> - **`F32`, `F64` (`std.num`):** Deliberately **excluded** from $\Gamma_{\text{std\_prelude}}$. Financial/domain code must never accidentally use IEEE-754 binary floating point; scientific/ML/vector code explicitly writes `use std.num.{F32, F64}`.
> - **`I8`, `I16`, `I32`, `I128`, `U16`, `U32`, `U128`, `Char` (`std.num`, `std.text`):** Explicitly imported when needed for packed wire formats or low-level bit manipulation, keeping the prelude minimal.
> - **`Result<T, E>` / `Ok` / `Err` (`std.core`):** Deliberately **excluded** from $\Gamma_{\text{std\_prelude}}$. Gift uses native `-> T ! E`, `fail`, and `catch` (Law L08); excluding `Result` prevents LLMs from hallucinating Rust-style `Result<T, E>` signatures instead of idiomatic `-> T ! E`.

#### Category B — Core Pure Effects / Coherent Interfaces (`TypeNS`: 8 `!CPS` Effects)

| # | Effect | Canonical `GlobalDefId` | Bound / Kind | Zone | Inclusion Rationale |
| :-: | :--- | :--- | :--- | :---: | :--- |
| 21 | `Eq` | `std.ops::TypeNS::Eq` | `effect Eq<T>: !CPS` | A | Ubiquitous `derive(Eq)` and `==`/`!=` generic bounds. |
| 22 | `Ord` | `std.ops::TypeNS::Ord` | `effect Ord<T>: Eq<T> + !CPS` | A | Ubiquitous `derive(Ord)`, `<`/`<=`, and `Map`/`Set` key bounds. |
| 23 | `Hash` | `std.ops::TypeNS::Hash` | `effect Hash<T>: Eq<T> + !CPS` | A | Ubiquitous `derive(Hash)` and `BoundedMap` key bounds. |
| 24 | `Display` | `std.text::TypeNS::Display` | `effect Display<T>: !CPS` | A | String interpolation, CLI formatting, and `main` error output. |
| 25 | `Codec` | `std.bytes::TypeNS::Codec` | `effect Codec<T>: !CPS` | A | Deterministic `GFCBOR1` wire serialization (`derive(Codec)`). |
| 26 | `Default` | `std.core::TypeNS::Default` | `effect Default<T>: !CPS` | A | Canonical zero/empty initialization (`derive(Default)`). |
| 27 | `Into` | `std.ops::TypeNS::Into` | `effect Into<Src, Dst>: !CPS` | A | Lossless type conversion and error-union lifting. |
| 28 | `ObsSafe` | `std.observe::TypeNS::ObsSafe` | `effect ObsSafe<T>: !CPS` | A | Compile-time PII/`Secret<T>` firewall (`derive(ObsSafe)` on domain types). |

*(All 8 effects are strictly Zone A `#![no_std]`, `!CPS`, zero-vtable monomorphized coherent interfaces. Zero I/O or ambient authority is granted by any prelude effect.)*

#### Category C — Core Pure Runtime Combinators (`ValueNS`: 3 Combinators)

| # | Combinator | Canonical `GlobalDefId` | Signature / Polymorphic Projection | Zone | Inclusion Rationale |
| :-: | :--- | :--- | :--- | :---: | :--- |
| 29 | `map` | `std.coll::ValueNS::map` | `map(xs, f)` — pure elementwise transform over `BoundedVec<T, N>`, `Vec<T>`, `[T; N]`, and `Option<T>` (and `\|>` pipeline) | A/B | Core declarative data transformation without imperative loop ceremony. |
| 30 | `filter` | `std.coll::ValueNS::filter` | `filter(xs, pred)` — pure predicate filtering over `BoundedVec<T, N>`, `Vec<T>`, and `\|>` pipeline | A/B | Core declarative selection. |
| 31 | `fold` | `std.coll::ValueNS::fold` | `fold(xs, init, f)` — total bounded left fold (`BoundedFold` in Zone A) | A/B | Core total aggregation (guarantees termination in Zone A). |

#### Category D — Contextual `spec` Prelude (`ValueNS`: Strictly Inside `spec { ... }` & `design` Invariants)

Aligned 100% with Doc 48 §1.3 (`Γ_spec_prelude`), these logical/hyperproperty combinators are automatically in scope **exclusively inside `spec` blocks and `design` invariant clauses** (+0 global keywords; outside `spec`, users may freely name local variables or functions `old`, `sum`, or `idempotent`):

| Symbol | Kind | Scope Restriction | Formal Semantics & Diagnostic |
| :--- | :--- | :--- | :--- |
| `sum(xs, f)` | Mathematical aggregator | Pure `spec` / `conserves` / `must` | Exact $\mathbb{Z}$ / `Decimal` sum over finite collection `xs` (never overflows in logical `spec` assertions). |
| `old(e)` | Pre-state projection | **Strictly** inside `on` transition postconditions (`must`, `conserves`, `forbid`) | Evaluates pure state expression `e` in pre-transition state $s_{\text{pre}}$. Nested `old(old(e))` or use outside `on` postconditions fails with `E-SPEC-INVALID-OLD`. |
| `idempotent(f)` | 2-way hyperproperty | `spec` clauses (`by smt` / `by dst`) | 2-way self-composition $\forall x.\; f(f(x)) = f(x)$ (Doc 42 §5A). |
| `count(xs, p)` | Mathematical aggregator | Pure `spec` clauses | Exact cardinality $|\{x \in xs \mid p(x)\}|$ (Doc 48 §1.3). |
| `commutative(f)` / `associative(f)` / `monotone(f)` / `non_interfering(f)` | Hyperproperties | Pure `spec` clauses | CALM CRDT and Mode-3 TINI self-composition laws (Doc 48 §1.3). |

---

### 1.3 Capability-Visibility Firewall: Explicitly EXCLUDED Effects & Domain Types

To uphold **Zero Ambient Authority**, **Instant Security Auditability**, and **Zero Hidden Effects**, **100% of I/O, state, concurrency, time-reading, authentication, and domain-specific effects MUST be explicitly imported**:

| Excluded Effect / Type | Canonical Owning Module | Why Explicitly Imported (Never in `std.prelude`) |
| :--- | :--- | :--- |
| `Db`, `DbErr`, `StaleState`, `RelPlan` | `std.db` | Database access and RLS persistence must be visibly declared at file top. |
| `Http`, `Net`, `HttpRequest`, `NetErr` | `std.auth` / Zone C `extern effect` | Network egress/ingress is a security boundary audited by `gift.lock` v2 effect budgets. |
| `Clock`, `WallTime`, `MonoTime` | `std.time` | Reading clocks introduces nondeterminism (forbidden in Zone A `core_m0`); only the pure value type `Duration` is in prelude. |
| `Auth`, `Session`, `Tenant`, `RoleSpec` | `std.auth` | Multi-tenant Rank-2 `'t` authorization boundaries must always be explicit. |
| `Money`, `Currency`, `Usd`, `Eur`, `FxQuote` | `std.money` | Financial currency types belong to domain modules, never generic utilities. |
| `Env`, `Config`, `Secret`, `SealedPii` | `std.core` / `std.crypto` / Host | Secrets, environment reads, and configuration boundaries must be explicitly audited. |
| `Observe`, `TraceCtx`, `SpanId` | `std.observe` | Runtime telemetry side effects are explicit; only the pure Zone A marker `ObsSafe` is in prelude. |
| `Conc`, `Durable`, `Events`, `Crypto`, `Rng`, `Cache`, `RateLimit`, `Flags`, `Cron`, `Search`, `Analytics`, `Cdc`, `Stream`, `Reconcile`, `Bitemporal`, `Audit`, `Ai`, `Plugin` | Respective Group 2 & Group 3 modules | All Zone B/C runtime effects require explicit import provenance. |

---

### 1.4 Lexical Precedence, Two-Tier Prelude Shadowing Law & Edition Evolution

1. **Exact Lexical Rib Stack (`P1.0`):**
   - **Normal code:** $\text{Local (`let`/`var`/param)} \;\to\; \text{Module Own} \;\to\; \text{Explicit `use`} \;\to\; \Gamma_{\text{std\_prelude}}$
   - **Inside `spec` blocks:** $\text{SpecLocal} \;\to\; \Gamma_{\text{spec\_prelude}} \;\to\; \Gamma_{\text{mod, pure}} \;\to\; \Gamma_{\text{std\_prelude}}$
2. **Two-Tier Prelude Shadowing Law:**
   - **Tier P0 — Sealed Core Primitives (Hard-Banned from Shadowing — `E-RES-SHADOW-CORE-PRELUDE`):** No module may define or import a symbol named `Bool`, `Int`, `UInt`, `I64`, `U64`, `U8`, `Unit`, `Option`, `Some`, `None`, or `Overflow` into its top-level scope. This prevents malicious or confused code from hijacking core language semantics (e.g., redefining `None` or `Bool`).
   - **Tier P1 — Standard Prelude Symbols (Overrideable with Warning — `W-RES-SHADOW-PRELUDE`):** A module *may* explicitly define or `use` a local item shadowing `Decimal`, `Str`, `Bytes`, `Vec`, `Map`, `Set`, `BoundedVec`, `BoundedMap`, `Duration`, `Eq`, `Ord`, `Hash`, `Display`, `Codec`, `Default`, `Into`, `ObsSafe`, `map`, `filter`, or `fold`. Doing so emits `W-RES-SHADOW-PRELUDE` (waivable via `gift.toml [[lints.allow]]` with reason, or disambiguated via `as`).
   - **Contextual `spec` Prelude (`E-RES-SHADOW-SPEC-PRELUDE`):** Inside `spec` blocks, shadowing `old`, `sum`, `idempotent`, `count`, `commutative`, `associative`, `monotone`, or `non_interfering` is permanently hard-banned (Doc 48 §1.3).
3. **Edition-Locked Evolution Guarantee:**
   - For `edition = "2026"` (`v1.0`), $\Gamma_{\text{std\_prelude}}$ is **byte-for-byte frozen forever**. No minor release (`v1.1`, `v1.5`) may ever add or remove a symbol from `edition = "2026"`'s prelude.
   - A future major edition (`edition = "2029"`) may propose prelude additions only with an automated `gift fix --edition 2029` migrator that disambiguates any colliding local names.

---

## Part 2: Canonical `fn main()` Entrypoint, `AppHost` Wiring & Graceful Shutdown Contract

### 2.1 Entrypoint Placement & Visibility Contract

1. **Canonical Filesystem Location:**
   - Default binary target: `src/main.gift` (canonical module `<pkg>::__bin`, strictly non-importable via `E-MOD-001`, Doc 48 §1.1).
   - Additional multi-binary targets (optional): declared in `gift.toml [[bin]]` (`path = "src/bin/<name>.gift"`, canonical module `<pkg>::__bin_<name>`, equally non-importable via `E-MOD-001`).
2. **Mandatory `export` Visibility (`E-MAIN-NOT-EXPORTED`):**
   - The binary entrypoint MUST be declared as **`export fn main(...)`**.
   - `export` explicitly marks `main` as the ABI entry symbol invoked by the compiler-generated Zone C `AppHost` harness. Writing unmarked `fn main(...)` in a binary target fails at `P1.0` with `E-MAIN-NOT-EXPORTED` (with a `MachineApplicable` quick-fix inserting `export`).
   - `export(pkg) fn main` and `export(workspace) fn main` are rejected with `E-MAIN-INVALID-VIS`.
   - Missing `export fn main` in a binary target fails with `E-MAIN-MISSING`.
   - Declaring `export fn main` inside `src/lib.gift` or a non-binary library module is **not** treated as an OS entrypoint and emits `W-MAIN-IN-LIB`.

---

### 2.2 The Canonical `fn main()` Signature Lattice

Gift v1.0 supports a smooth, zero-ceremony continuum from 3-line scripts to full production services—all governed by a single exact typing rule (`P1.5`):

```gift
// Form 1: Minimal Script / Pure Compute CLI (zero runtime daemon overhead)
export fn main() {
  // ...
}

// Form 2: CLI Tool with Arguments, Errors & Custom ExitCode
use std.core.{CliArgs, ExitCode}

export fn main(args: CliArgs) -> ExitCode ! CliErr with Env + Observe {
  // ...
}

// Form 3: Full Production Microservice (Automatic AppHost + ShutdownCoordinator)
use std.core.{CliArgs}
use std.time.{Clock}
use std.db.{Db}
use std.observe.{Observe}
use host.env.{Env}
use host.net.{Net}

export fn main(args: CliArgs) -> Unit ! AppErr with Env + Clock + Net + Db + Observe {
  // ...
}
```

#### Exact `P1.5` Typing Rules for `export fn main`

| Component | Permitted Forms | Rejected Forms & Diagnostic |
| :--- | :--- | :--- |
| **Modifiers** | `export fn main` | `const fn main`, generic `fn main<T>`, or unmarked `fn main` $\to$ `E-MAIN-INVALID-SIG` / `E-MAIN-NOT-EXPORTED`. |
| **Parameters** | `()` **or** `(args: CliArgs)` (immutable by value) | `> 1` params, `var args`, non-`CliArgs` param, default param values $\to$ `E-MAIN-INVALID-SIG`. |
| **Return Type** | Omitted (desugars to `-> Unit`), `-> Unit`, or `-> ExitCode` | Raw integers (`-> I64`, `-> U8`), arbitrary records/sums $\to$ `E-MAIN-INVALID-SIG` (prevents POSIX signal-code collisions). |
| **Error Union (`! E`)** | Optional flat ACI union `! E1 \| E2 \| ...` where **every** atom $E_i$ satisfies **`Display`** (and contains zero unmasked `Secret<T>` via `ObsSafe` / `E-IFC-SECRET-LEAK`) | Error atom lacking `Display` $\to$ `E-MAIN-ERR-NOT-DISPLAY`. |
| **Effect Row (`with ...`)** | Optional subset of the **Host-Providable Root Effect Set** $\mathcal{E}_{\text{host}}$ (empty `with []` allowed for pure CLIs) | Request-scoped/ambient-banned effects: `Tenant`, `Session<R>`, `Db.Tx`, or unresolvable custom effects lacking an `AppHost` handler $\to$ `E-MAIN-FORBIDDEN-EFFECT`. |

#### Canonical Supporting Types in `std.core` (+0 New Stdlib Modules)

```gift
// Housed in std.core (explicitly imported when used; keeps std.prelude minimal)
export type CliArgs = {
  program: Str<256>,
  positional: Vec<Str<1024>>,
  flags: Map<Str<64>, Str<1024>>,
  raw: Vec<Str<1024>>,
} derive(Eq, Display, ObsSafe)

export type ExitCode = opaque U8 when code <= 125

export const fn exit_code(code: U8) -> ExitCode when code <= 125
export const let exit_ok: ExitCode = exit_code(0)
export const let exit_err: ExitCode = exit_code(1)
```

- **Why `ExitCode <= 125`:** Exit codes `126` (permission/not executable), `127` (command not found), and `128 + sig` (`129..=255`, signal termination including `130` for `SIGINT` and `143` for `SIGTERM`) are reserved by POSIX and Gift's `ShutdownCoordinator`. Refining `ExitCode` at `<= 125` statically eliminates exit-code collisions!
- **Why `Tenant` and `Session<out Role>` Are Banned on `main` (`E-MAIN-FORBIDDEN-EFFECT`):** Per Constitution Law L18, multi-tenant isolation requires a Rank-2 `'t` `Session<out Role> + Tenant` brand minted dynamically per authenticated request at the `Http`/`Events`/`Cron` ingress boundary—never as a process-global ambient capability.

---

### 2.3 Automatic `AppHost` Handler Wiring (Pay-Only-For-What-You-Declare)

For every binary target (`src/main.gift`), the Rust-0 codegen backend (`P5`, strictly outside Wall 2 TCB — `+0` Wall 2 LOC) synthesizes a deterministic Zone C host harness `__gift_app_host_entry()`. The harness inspects `main`'s exact `with` effect row at compile time so **CLIs never pay microservice boot costs**:

| Declared `with` Row on `main` | Synthesized `AppHost` Runtime Profile | Startup Footprint |
| :--- | :--- | :--- |
| **Empty (`with []`) or `with Env` / `with Clock`** | **Direct Synchronous CLI Host:** No `tokio` thread pool, no Postgres pool, no `:9090` control plane, no OTel daemon. Runs directly on main OS thread with `CliArgs` + frozen `Arc<EnvSnapshot>` + signal handler. | `< 1 ms` startup, minimal RSS |
| **Adds `Observe` / `Conc` / `Net` / `Http` / `Db` / `Durable` / `Events` / etc.** | **Full Production `AppHost` (`ProdRuntime`):** Boots `tokio` multi-threaded work-stealing runtime, isolated `control_plane_rt :9090` (`/livez`, `/readyz`, `/metrics`), `ShutdownCoordinator`, and only the exact effect handlers requested in `main`'s `with` row. | Full Day-2 SRE parity (Doc 10 & Doc 51) |

#### Deterministic Boot & Reverse-Order Teardown Sequence (`ProdRuntime`)

```text
BOOT ORDER (Fail-Closed: any boot failure -> Halt(HostBootFailed) -> Exit 2)
  1. Process Firewall   : Install panic-to-Halt(HostPanic) boundary; freeze CliArgs & Arc<EnvSnapshot>
                          (zero mutable std::env::set_var; Secret<T> loaded from /run/secrets or KMS).
  2. Clock & Rng        : Bind CLOCK_MONOTONIC / CLOCK_REALTIME and OsRng / ChaCha20Rng seeds.
  3. Observe            : Start non-blocking rtrb SPSC ring buffer, OTel exporter, & GFTREC01 flight recorder.
  4. Control Plane      : Start isolated control_plane_rt (:9090) with /livez = 200, /readyz = 503 (BOOTING).
  5. Persistence (Db)   : Open sqlx Postgres pool (mandatory RLS hook), verify schema.lock epoch &
                          gift_cluster_state.recovery_gate == 'OPEN' (Doc 10 §1).
  6. Durable / Events   : Initialize GSP2 checkpoint store, DurableLease heartbeats, & E2 outbox dispatcher.
  7. Net / Http         : Bind listener sockets behind gift_host_firewall; flip /readyz = 200 (READY).
  8. Root NurseryScope  : Spawn Root Task Tree (NurseryScope(id = 0)) executing export fn main(args).

TEARDOWN ORDER (Exact Reverse LIFO after Root NurseryScope Quiesces)
  8 -> 7 (Close Net/Http) -> 6 (Flush E2 Outbox) -> 5 (Close Db pools)
    -> 4 (Stop :9090) -> 3 (Flush rtrb/OTel/GFTREC01) -> 2 -> 1 -> POSIX exit(code)
```

- **Single-Binary `SimRuntime` Parity:** Every `AppHost`-wired binary also exposes an internal `SimHarness` entrypoint (`gift verify` / `spec simulate` / `--sim-seed=<u64>`) that binds the **exact same compiled `main`** to `SimRuntime` (`EventPQ`, `SimClock`, `SimNetMesh`, `SimMemDb`, `SimObserve`, and `SimHarness.inject_sigterm`), guaranteeing 100% dual-mode parity (Doc 51 §2).

---

### 2.4 Structured `SIGTERM` / `SIGINT` Cancellation Injection & 5-Phase `ShutdownCoordinator`

Signal handling in Gift is **never** an ad-hoc user callback or raw unsafe signal handler. `AppHost` wires OS `SIGINT` (2) and `SIGTERM` (15) directly into Gift's **5-Phase `ShutdownCoordinator`** and the **Root `NurseryScope(0)`**:

1. **First Signal Reception (`SIGINT` or `SIGTERM`):**
   - `ShutdownCoordinator` atomically records `first_signal ∈ {SigInt(2), SigTerm(15)}` (if already draining, see Rule 3 below) and starts the total grace timer `G = env("GIFT_SHUTDOWN_GRACE_MS") ?? gift.toml [limits.runtime].shutdown_grace_ms` (Class 2 default `25_000 ms`, Doc 51 §5).
   - Executes the **5 Deterministic Drain Phases** (identical in `ProdRuntime` and `SimRuntime.inject_sigterm`):
     - **Phase 1 — Ingress Fence (`0%..10%` of `G`):** Atomically set `is_draining = true`. `/readyz` immediately returns `503 Service Unavailable` (so Kubernetes/load balancers stop routing traffic) while `/livez` remains `200 OK`. Stop accepting new HTTP/TCP connections and `Cron` triggers.
     - **Phase 2 — Root Task Tree Cancellation Injection (`10%..55%` of `G`):** Inject **`Cancel(CancelReason.ShutdownDrain)`** into the **Root `NurseryScope(0)`**. Structured cooperative cancellation propagates instantaneously to every child `parallel`, `race`, and spawned task at their next effect poll point or Zone B loop back-edge (Doc 51 §1.3). Active `Db.tx` frames roll back cleanly or finish atomic commits; `ScopeLease`s and `compensate { ... }` blocks execute in unmaskable LIFO `Abort(Cont)` order.
     - **Phase 3 — `PersistedCps` Checkpoint & Lease Release (`55%..75%` of `G`):** All active durable workflows flush their latest `GSP2` checkpoint and proactively release `DurableLease` fencing tokens so healthy peer replicas take over immediately without waiting for TTL expiry.
     - **Phase 4 — `E2` Outbox Settlement (`75%..90%` of `G`):** Flush committed-but-undispatched transactional outbox messages (bounded by remaining phase budget).
     - **Phase 5 — `Observe` & `GFTREC01` Flush (`90%..100%` of `G`):** Flush non-blocking `rtrb` telemetry rings, export final OTel spans/metrics, write shutdown `GFTREC01` trailer, and close `Db` pools in reverse boot order.
2. **Grace-Budget Exhaustion Escalation (`Halt(UnwindTimeout)`):**
   - If the Root `NurseryScope(0)` or a stuck Zone C FFI adapter fails to reach `Quiesced` before `shutdown_grace_ms` expires, `ShutdownCoordinator` escalates the root outcome to **`Halt(UnwindTimeout(root_task_id))`**, records a `GFTREC01` `FaultMarker`, writes a structured diagnostic to `stderr`, and terminates the process with exit code **`2`**.
3. **Double-Signal Immediate Abort (Interactive CLI Ergonomics):**
   - If a **second** `SIGINT` or `SIGTERM` arrives while `is_draining == true`, `ShutdownCoordinator` bypasses remaining Phases 2–4 wait budgets, performs a best-effort bounded `Observe` flush (`<= 250 ms`), and exits immediately with **`130`** (`SIGINT`) or **`143`** (`SIGTERM`).

---

### 2.5 Exact Exit-Code Mapping Contract (4-Way Outcome Lattice $\mathcal{O} \to \text{POSIX}$)

Every execution of `export fn main` produces a single root outcome in Gift's 4-Way Outcome Lattice ($\text{Ok} \sqsubset_{\mathcal{O}} \text{Fail} \sqsubset_{\mathcal{O}} \text{Cancel} \sqsubset_{\mathcal{O}} \text{Halt}$), mapped **bijectively and deterministically** to a POSIX process exit code:

| Root `NurseryScope(0)` Outcome | Trigger / Condition | POSIX Exit Code | `stderr` / Telemetry Behavior |
| :--- | :--- | :---: | :--- |
| **`Ok(Unit)`** | Normal completion of `main` | **`0`** | Clean exit; zero error output. |
| **`Ok(ExitCode(n))`** | Explicit validated `ExitCode` ($0 \le n \le 125$) | **`n`** | Clean exit with tool-defined status (e.g., `diff` status `1`). |
| **`Fail(err)`** | Uncaught domain/app error in `! E` escaping `main` | **`1`** | Formats `err` via `Display` to `stderr` + emits structured `Observe` error event (`Secret<T>` statically redacted). |
| **`Cancel(ShutdownDrain)`** | Graceful drain triggered by **`SIGINT` (signal 2)** | **`130`** | Logs graceful `SIGINT` drain completion via `Observe` (`128 + 2`). |
| **`Cancel(ShutdownDrain)`** | Graceful drain triggered by **`SIGTERM` (signal 15)** | **`143`** | Logs graceful `SIGTERM` drain completion via `Observe` (`128 + 15`). |
| **`Cancel(other)`** | Unhandled `TimeoutExpired` / `ScopeAborted` escaping root | **`143`** | Logs structured `CancelReason` to `stderr` and `Observe`. |
| **`Halt(fault)`** | Unrecoverable fault (`UnwindTimeout`, `HostPanic`, `HostBootFailed`, `TenantIsolationViolation`, `AmbiguousHalt`, `FuelExhausted`) | **`2`** | Emits `GFTREC01` `FaultMarker` + structured crash summary to `stderr` (never leaks `Secret<T>`). |

> **Why `Fail -> 1` vs. `Halt -> 2` vs. `Cancel -> 130/143` Matters in Production:**
> - Exit **`0`**: Healthy completion.
> - Exit **`1`**: Expected, typed domain failure (e.g., invalid CLI flag, rejected migration check) — actionable by user/caller, not a runtime crash.
> - Exit **`2`**: Unrecoverable invariant/runtime halt (e.g., shutdown grace timeout exceeded, Zone C FFI panic, DB schema epoch mismatch at boot) — triggers PagerDuty/SRE crash-loop alerting immediately.
> - Exit **`130` / `143`**: Expected graceful signal cancellation (`Ctrl-C` / Kubernetes pod eviction) — treated as clean termination by orchestrators.

---

## Part 3: `export use` Facade & Diamond Re-Export Formal Semantics

### 3.1 Exact Surface Syntax & Banned Forms (+0 Grammar Changes)

The M36 closed EBNF (`APPENDIX_A_FROZEN_EBNF.ebnf` L25–44) **already** supports visibility-qualified `use` declarations natively with zero new keywords or productions:

```ebnf
TopItem ::= Vis? ( UseDecl | TypeDecl | ... )
Vis     ::= "export" ( "(" ( "pkg" | "workspace" ) ")" )?
UseDecl ::= "use" Ident UseCont Semi
UseCont ::= "." ( Ident UseCont | "{" UseItem ( "," UseItem )* ","? "}" )
          | "as" Ident
          | (* empty *)
UseItem ::= Ident ( "as" Ident )?
```

#### Permitted Re-Export Forms
```gift
// 1. Grouped facade re-export with selective renaming (Tier 3 public)
export use internal.sub.{Foo, Bar as Baz}

// 2. Workspace-internal facade re-export (Tier 2 monorepo-only)
export(workspace) use internal.events.{OrderPaidEvent, OrderFailedEvent}

// 3. Package-internal facade re-export (Tier 1 package-only)
export(pkg) use internal.pricing.{Quote, calc_fee as compute_fee}

// 4. Single-item path re-export (with optional alias)
export use internal.sub.Foo
export use internal.sub.Bar as Baz
```

#### Permanently Banned Re-Export Forms (Enforced in `P0.5` / `P1.0`)

| Banned Pattern | Diagnostic Code | Rationale |
| :--- | :--- | :--- |
| `export use internal.sub.*` | `E-MOD-006` | Wildcard glob imports/re-exports are permanently banned; breaks $O(1)$ provenance and Salsa early cutoff. |
| `export use internal.sub as sub_api` | **`E-MOD-REEXPORT-MODULE-ALIAS`** | Re-exporting an entire module alias acts as an implicit wildcard over all current and future exports of `sub`, defeating `facade_only` API governance. (Local non-exported `use internal.sub as sub` remains legal.) |
| `export use internal.sub.{Foo as foo}` (or `bar as Bar`) | **`E-RES-ALIAS-CASE-MISMATCH`** | Violates Law L07 (`TypeNS` = `UpperIdent`, `ValueNS` = `LowerIdent`). `as` aliases MUST preserve token namespace class. |
| `export use ...` inside a `design D { ... }` block | **`E-VIS-REEXPORT-IN-DESIGN`** | `design` blocks are encapsulated state machines, never module facades. (Unmarked local `use` inside `design` remains legal.) |
| `export use main.{...}` | `E-MOD-001` | `src/main.gift` (`<pkg>::__bin`) is strictly non-importable. |

---

### 3.2 Complete 4-Tier Visibility Attenuation & Same-Package Facade Promotion Matrix

Recall the 4-tier totally ordered visibility lattice from Doc 48 §1.2:

$$\text{private (Tier 0)} \;\sqsubset\; \text{export(pkg) (Tier 1)} \;\sqsubset\; \text{export(workspace) (Tier 2)} \;\sqsubset\; \text{export (Tier 3)}$$

When module $M$ in package $P$ executes `<vis_reexp> use <target>.{Item}` where `Item` has canonical definition visibility `vis_orig` in defining package $Q$:

| `vis_orig` of `Item` | Same Package ($Q = P$) | Cross-Package, Same Workspace ($Q \neq P,\; Q \in W_P$) | External Dependency ($Q \notin W_P$) |
| :--- | :--- | :--- | :--- |
| **Tier 0: `private`** | **BANNED** (`E-VIS-001`, invisible outside defining file) | **BANNED** (absent from `GFI1 v2`) | **BANNED** (absent from `GFI1 v2`) |
| **Tier 1: `export(pkg)`** | **ALLOWED at ANY tier:** `export(pkg)`, `export(workspace)`, or `export` (**Same-Package Facade Promotion**) | **BANNED** (absent from `GFI1 v2`) | **BANNED** (absent from `GFI1 v2`) |
| **Tier 2: `export(workspace)`** | **ALLOWED at ANY tier:** `export(pkg)`, `export(workspace)`, or `export` | **ALLOWED at `<= export(workspace)`:** `export(pkg)`, `export(workspace)` (**`export` BANNED: `E-VIS-001`**) | **BANNED** (`E-VIS-WORKSPACE-ESCAPE`) |
| **Tier 3: `export`** | **ALLOWED at ANY tier:** `export(pkg)`, `export(workspace)`, or `export` | **ALLOWED at ANY tier:** `export(pkg)`, `export(workspace)`, `export` | **ALLOWED at ANY tier:** `export(pkg)`, `export(workspace)`, `export` |

#### Four Normative Facade Promotion Invariants (Checked in `P1.0`)

1. **Transitive Signature Visibility Closure (`E-VIS-PRIVATE-TYPE-IN-EXPORT`):**
   - If `src/lib.gift` promotes an intra-package `export(pkg) fn create_order(req: NewOrderReq) -> Order ! OrderErr` to `export`, then **every** nominal type, effect, and error atom in its signature (`NewOrderReq`, `Order`, `OrderErr`) MUST have **effective exported visibility** $\sqsupseteq \text{export}$ in package $P$ (either declared `export` directly, or also promoted to `export` via `src/lib.gift` / a `public_submodule`).
   - Otherwise `P1.0` rejects the promotion with `E-VIS-PRIVATE-TYPE-IN-EXPORT` and emits a `MachineApplicable` fix to add the missing type(s) to the facade `export use` list.
2. **Strict `opaque type` Encapsulation Preservation:**
   - Promoting `export(pkg) type OrderId = opaque Str<36>` via `export use internal.ids.{OrderId}` exposes **only** the nominal type `OrderId` at `export` visibility. Its inner representation (`Str<36>`) and raw constructor remain strictly `private` to `src/internal/ids.gift` (and blocked by `E-REFLECT-OPAQUE-TYPE` at `P3.75`).
3. **Sum-Type Variant & `design` Method Scope:**
   - Re-exporting a sum type `OrderStatus` automatically exposes all of its variants via `OrderStatus.Paid` and dot-shorthand `.Paid` (variants live in `OrderStatus`'s associated scope, never polluting top-level `TypeNS`).
   - Re-exporting a `design Order` exposes its nominal type, `states` tags, and its `export` `on`-transitions/methods; unmarked fields remain strictly `design`-private (`E-VIS-DESIGN-PRIVATE`), and `export(pkg)` methods remain package-internal.
4. **Monorepo `facade_only = true` Enforcement (`E-VIS-FACADE-BYPASS`):**
   - When `[package.policy] facade_only = true` (default in `[workspace.policy]`), external packages may import **only** symbols exported by `src/lib.gift` (or modules listed in `public_submodules = [...]`). Direct imports of `orders.internal.sub.{Foo}` fail at `P1.0` with `E-VIS-FACADE-BYPASS` and suggest the canonical facade path `orders.{Foo}`.

---

### 3.3 Diamond Re-Export & Ambiguous Collision Algebra (`P1.0` Lattice)

Because every definition in Gift v1.0 carries a canonical, path-independent **`GlobalDefId = (PkgId_canon, ModPath, Namespace, Ident)`** (Doc 48 §1.1), `P1.0` resolves diamond re-exports with **100% mathematical determinism** across all 5 cases:

```text
Case 1: Benign Identity Diamond           Case 2: Ambiguous Collision (BANNED)
         core.Foo (g1)                      sub_a.Foo (g1)    sub_b.Foo (g2)
          /        \                               \            /
     m_a.{Foo}   m_b.{Foo}                     export use   export use
          \        /                                \          /
         facade.gift                                facade.gift
   g1 ⊔ g1 = g1 (IDENTICAL TYPE!)             g1 ⊔ g2 = ⊤_conflict
   + W-SYN-REDUNDANT-REEXPORT                 -> E-MOD-REEXPORT-COLLISION
```

#### Exact 5-Rule Diamond Resolution Table

| Case | Scenario | `P1.0` Lattice Join Result | Outcome & Diagnostic |
| :---: | :--- | :--- | :--- |
| **D1** | **Benign Identity Diamond (Same `GlobalDefId`):** `facade.gift` re-exports `Foo` from both `m_a` and `m_b`, where both trace back to the exact same `GlobalDefId` $g_1$ | $\text{Ok}(g_1, v_1) \sqcup \text{Ok}(g_1, v_2) = \text{Ok}(g_1, \max(v_1, v_2))$ | **Compiles cleanly** (zero nominal type split; `m_a.Foo == m_b.Foo == core.Foo`). Emits **`W-SYN-REDUNDANT-REEXPORT`** with `MachineApplicable` deduplication fix if both lines appear in the same file. |
| **D2** | **Ambiguous Re-Export Collision (Distinct `GlobalDefId`):** `facade.gift` writes `export use m_a.{Foo}` ($g_1$) and `export use m_b.{Foo}` ($g_2$) with $g_1 \neq g_2$ | $\text{Ok}(g_1, v_1) \sqcup \text{Ok}(g_2, v_2) = \top_{\text{conflict}}$ | **Hard Error: `E-MOD-REEXPORT-COLLISION`**. Displays both canonical `GlobalDefId` origins and a `MachineApplicable` fix to rename one (`export use m_b.{Foo as SubBFoo}`). |
| **D3** | **Re-Export vs. Local Definition Collision:** `facade.gift` defines local `export type Foo = ...` ($g_1$) and writes `export use m_a.{Foo}` ($g_2$, $g_1 \neq g_2$) | $\text{Ok}(g_1) \sqcup \text{Ok}(g_2) = \top_{\text{conflict}}$ | **Hard Error: `E-RES-SHADOW-IMPORT`** (Doc 48 §1.4). |
| **D4** | **Major-Version Diamond (`allow_major_split`):** `acme_money` v1 (`("acme_money", 1)`) and v2 (`("acme_money", 2)`) both export `Money` | Distinct `PkgId_canon` $\implies g_1 \neq g_2 \implies \top_{\text{conflict}}$ | **Hard Error: `E-MOD-REEXPORT-COLLISION`** unless explicitly disambiguated (`export use acme_money_v1.{Money as MoneyV1}`). Zero silent major-version type conflation. |
| **D5** | **Circular Re-Export Chain ($G_{\text{reexport}}$):** `a.gift` has `export use b.{Foo}` and `b.gift` has `export use a.{Foo}` | Remains $\bot_{\text{unres}}$ after fixed-point convergence $\text{lfp}(F_P)$ | **Hard Error: `E-MOD-REEXPORT-CYCLE`** via Tarjan SCC (Doc 48 §1.5), reporting the minimal lexicographically sorted cycle. |

#### Coherence & `GFI1 v2` Wire Guarantees for Re-Exports

1. **Zero Orphan-Rule Loophole (`E-TYP-ORPHAN`):**
   - When `P1.5` checks the Ordered Covered-Type Coherence / Orphan Rule for `coherent handle for Eff<T>`, it inspects **exclusively the canonical defining `PkgId_canon`** inside `T`'s `GlobalDefId`—**never** the re-exporting facade package.
   - Re-exporting an external dependency's type via `export use dep.{Widget}` does **not** make `Widget` local to the facade package, permanently blocking orphan-handle coherence attacks.
2. **`GFI1 v2` Serialization (`ReExportEntry`):**
   - Each `export use` or `export(workspace) use` item in a package's public surface is serialized in `GFI1 v2` as a compact canonical alias record:
     ```text
     ReExportEntry := {
       facade_mod_path   : CanonicalModPath,  // e.g. [] for src/lib.gift
       exported_ident    : Ident,             // local or `as`-renamed name
       namespace         : TypeNS | ValueNS,
       vis_tag           : VIS_PUBLIC | VIS_WORKSPACE,
       target_global_def : GlobalDefId,       // canonical defining (PkgId_canon, ModPath, NS, Ident)
       deprecated_trivia : Option<DeprecatedMeta>,
     }
     ```
   - Downstream packages resolve `facade.Baz` directly to `target_global_def` in $O(1)$ without re-traversing intermediate re-export chains, and internal file moves inside `facade`'s package never break caller source code or wire `schema.lock` hashes (Doc 16 §1.4).

---

## Part 4: Unified Diagnostic Registry Delta, Architectural Decisions & 25-Law Audit

### 4.1 New / Specialized `gift.diag.v1` Diagnostic Codes (Zero Collisions with M36/M37)

All codes follow `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (`gift.diag.v1` NDJSON, zero reuse of tombstoned IDs):

| Code ID | Pass | Patch | `spec_immutable` | Trigger Condition |
| :--- | :---: | :---: | :---: | :--- |
| `E-RES-SHADOW-CORE-PRELUDE` | `P1.0` | `Man` | `true` | Module defines or imports a symbol shadowing a Tier P0 sealed prelude primitive (`Bool`, `Int`, `UInt`, `I64`, `U64`, `U8`, `Unit`, `Option`, `Some`, `None`, `Overflow`). |
| `W-RES-SHADOW-PRELUDE` | `P1.0` | `MI` | `false` | Module explicitly defines or imports a symbol shadowing a Tier P1 standard prelude item (`Vec`, `Map`, `Str`, `map`, `fold`, etc.). |
| `W-SYN-REDUNDANT-PRELUDE-IMPORT` | `P1.0` | `MA` | `false` | Explicit `use` imports a symbol already present in $\Gamma_{\text{std\_prelude}}$ without aliasing. |
| `E-MAIN-MISSING` | `P1.0` | `Man` | `false` | Binary target (`src/main.gift` or `[[bin]]`) lacks an `export fn main` declaration. |
| `E-MAIN-NOT-EXPORTED` | `P1.0` | `MA` | `false` | Binary entrypoint declared as unmarked `fn main` instead of `export fn main`. |
| `E-MAIN-INVALID-VIS` | `P1.0` | `MA` | `false` | Binary entrypoint uses `export(pkg)` or `export(workspace)` instead of `export`. |
| `E-MAIN-INVALID-SIG` | `P1.5` | `Man` | `false` | `main` has invalid params (not `()` or `(args: CliArgs)`), invalid return (not `Unit` or `ExitCode`), generics, or `const`. |
| `E-MAIN-ERR-NOT-DISPLAY` | `P1.5` | `Man` | `false` | An error atom in `main`'s `! E` union does not implement `Display`. |
| `E-MAIN-FORBIDDEN-EFFECT` | `P2.0` | `Man` | `true` | `main`'s `with` row requests a request-scoped capability (`Tenant`, `Session`, `Db.Tx`) or an effect with no `AppHost` handler. |
| `W-MAIN-IN-LIB` | `P1.0` | `Man` | `false` | `export fn main` declared in `src/lib.gift` or a library submodule (ignored as OS entrypoint). |
| `E-MOD-REEXPORT-MODULE-ALIAS` | `P1.0` | `Man` | `false` | `export use path as alias` attempts to re-export an entire module subtree implicitly. |
| `E-RES-ALIAS-CASE-MISMATCH` | `P0.5` | `MA` | `false` | `use ... {Ident as Alias}` crosses `UpperIdent` (`TypeNS`) / `LowerIdent` (`ValueNS`) boundary. |
| `E-VIS-REEXPORT-IN-DESIGN` | `P1.0` | `MA` | `false` | `export use` placed inside a `design` block. |
| `E-MOD-REEXPORT-COLLISION` | `P1.0` | `MA` | `false` | Two `export use` paths in the same module bind the same local name to distinct `GlobalDefId`s ($g_1 \neq g_2$). |
| `W-SYN-REDUNDANT-REEXPORT` | `P1.0` | `MA` | `false` | Same `GlobalDefId` re-exported twice under the same name in a single module (benign identity diamond). |

---

### 4.2 Permanent Architectural Decision Record Summary (M39 Problem A5 — For `ADR_PART10`)

- **`A5-DEC-01` (Minimal Pure `std.prelude` Excluding `F32`/`F64`, `Result`, and All I/O Effects):**
  - *Rejected Alternatives:* (a) Empty prelude (forces 10+ boilerplate `use std.*` lines per file, degrading LLM pass@1); (b) Kitchen-sink prelude including `F64`, `Result`, `Db`, `Clock`, `Money` (destroys capability visibility and induces float-for-money and Rust-`Result` hallucinations).
  - *Verdict:* 20 core types/constructors + 8 pure `!CPS` effects + 3 pure combinators + contextual `spec` prelude (`old`, `sum`, `idempotent`), edition-locked with zero ambient I/O.
- **`A5-DEC-02` (Pay-Only-For-What-You-Declare `AppHost` & `Ok 0 / Fail 1 / Halt 2 / Cancel 130|143` Exit Contract):**
  - *Rejected Alternatives:* (a) Always booting `tokio` + `:9090` for tiny CLIs (slow startup, port conflicts); (b) Returning raw `I64` from `main` (collides with POSIX signal codes `128+N`); (c) Mapping both `Fail` and `Halt` to exit code `1` (blinds SRE alerting to invariant crashes vs. domain errors).
  - *Verdict:* Effect-row-driven `AppHost` synthesis + `ExitCode <= 125` + 5-phase `ShutdownCoordinator` wired into Root `NurseryScope(0)`.
- **`A5-DEC-03` (Explicit-Item Facades Only; Canonical `GlobalDefId` Benign Diamonds & Hard Collision Ban):**
  - *Rejected Alternatives:* (a) Allowing `export use sub as api` module-tree re-exports (implicit glob leak); (b) Allowing last-import-wins shadowing on colliding re-exports (order-dependent silent hijacking).
  - *Verdict:* Strict item-level `export use`, idempotent `GlobalDefId` diamond unification, hard `E-MOD-REEXPORT-COLLISION` on distinct `GlobalDefId`s, and canonical-`PkgId` orphan-rule enforcement.

---

### 4.3 Permanent 25-Point Supreme Audit Constitution Scorecard

| Constitutional Law | Verdict | Evidence in This Lock |
| :--- | :---: | :--- |
| **Law 2 (Pure Design Only)** | **PASS** | Zero `.rs` implementation files; normative tables, lattice math, and declarative contracts only. |
| **Laws 4, 5, 6, 7 (0 `@`, 7 Constructs, 30 Keywords, `UpperIdent`/`LowerIdent`)** | **PASS** | `+0` global keywords, `+0` `@` (`prelude = "none"` in `gift.toml`), `+0` constructs, strict `E-RES-ALIAS-CASE-MISMATCH` preserving `TypeNS`/`ValueNS`. |
| **Law 9 (Zero Magic Numbers)** | **PASS** | `shutdown_grace_ms` is a Class 2 `gift.toml [limits.runtime]` parameter; `ExitCode <= 125` and POSIX `128 + sig` are Class 1 OS protocol laws. |
| **Law 12 (Wall 2 `{syn, sha2}` Hygiene)** | **PASS** | `+0` LOC / `+0` crates to Wall 2 TCB (`AppHost` is Zone C; `std.prelude` & `export use` resolve completely in `P1.0` before Wall 2). |
| **Law 14 (3-Zone Isolation)** | **PASS** | Prelude separates name resolution from Zone A legality (`E-MEM-ZONE-A-HEAP`); all I/O effects explicitly imported; `Tenant`/`Session` banned on `main`. |
| **Law 19 (4-Way Outcome Lattice & Recovery)** | **PASS** | Bijective `Ok -> 0`, `Fail -> 1`, `Cancel -> 130/143`, `Halt -> 2` mapping; 5-phase `ShutdownCoordinator` injects `Cancel(ShutdownDrain)` into Root `NurseryScope(0)`. |
| **Law 20 (Financial Exactness)** | **PASS** | `Decimal` in prelude while `F32`/`F64` are excluded; `Money<C>` explicitly imported from `std.money`. |
| **Law 23 (Human-AI Synergy & Diagnostics)** | **PASS** | Minimal LLM-optimal prelude (zero `std.prim.*` / `Result` hallucination); 15 orthogonal `gift.diag.v1` codes with `MachineApplicable` patches. |
| **Law 25 (Zero-Drift SSOT)** | **PASS** | 100% synced with `APPENDIX_A` EBNF, Doc 10 (`:9090`), Doc 16 (`facade_only`), Doc 44 (`gift.diag.v1`), Doc 48 (`P1.0`/`GFI1 v2`), Doc 51 (`ShutdownCoordinator`), and Doc 52 (Frozen 30 `std.*`). |
