# 52. Frozen 30-Module Standard Library — M36 Signature, ACI Error & Dimension Unification Specification

> **Pure Unified Gift v1.0 — Milestone 37 Normative Stdlib Unification Specification (Pure Design Only · Zero Rust Implementation)**  
> **Supersedes / Upgrades:** `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (M33/M34 Lock)  
> **Audited Against:** All M35/M36 Locked Rules (`37_`–`45_...md`, `31_...md`, `00_SUPREME_AUDIT_CONSTITUTION.md`, `APPENDIX_A_FROZEN_EBNF.ebnf`)  
> **Constitutional Budget Impact:** **`+0` global keywords** (frozen at 30, L06) · **`+0` `@` attributes** (L04) · **`+0` top-level constructs** (frozen at 7, L05) · **`+0` new stdlib modules** (strictly frozen at 30 `std.*` modules) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** (L12) · **Zero `.rs` implementation** (L02)

---

## 0. Executive Audit Verdict

A line-by-line forensic audit of `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (1,767 lines, M33/M34 freeze) against all M35/M36 locked specifications (`37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` through `45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md`) uncovered **10 concrete drift classes (`STD-DRIFT-01` .. `STD-DRIFT-10`)** across `19_...md` and its M35/M36 sibling docs (`31_`, `34_`, `36_`, `45_`):

1. **Zero-Module-Inflation Unification:** Doc `31_` introduced a 31st module `std.units`, and Doc `45_` referenced non-frozen paths `std.schema`, `std.query`, `std.mem`, and `std.payments`. This specification folds **100% of M35/M36 dimensional calculus, Presburger length-indexing, `SchemaLens`, 4-backend `RelPlan` pipelines, and composable resilience handlers (`Retry`, `CircuitBreaker`, `Bulkhead`, `Hedge`) cleanly into the exact 30 frozen `std.*` modules** (+0 new modules).
2. **100% M36 Grammar, Lexer & Typing Compliance:** Eliminates all **9** parenthesized error unions `! (E | Err)`, all **14** legacy `T => U` function-type parameter annotations (migrated to M36 EBNF `fn(T) -> U ! E with Eff`), all **36** redundant `by smt` annotations (`W-FMT-REDUNDANT-BY-SMT`), all **3** illegal `SCREAMING_SNAKE_CASE` associated constants with `_` (`ISO_CODE`, `ROLE_LEVEL`, `MAX_CARDINALITY` -> `IsoCode`, `RoleLevel`, `MaxCardinality`), all **2** missing effect type parameters (`effect Currency<C>`, `effect RoleSpec<R>`), all **5** inline `;` handle separators, the **1** illegal fallible parameter type (`res: T ! E`), and the **1** illegal default type parameter (`StaleView<T, M = ()>`).
3. **Complete Typestate, Dimensional & Flow-SMT Unification:** Retires legacy `reload_state<D, S>`, `verify_version<D, S>`, and `state_payload()` in favor of compiler-synthesized `D.load<S>`, `D.load_any -> D<*>`, linear `D.reenter<S>(stale, mode: ReenterMode = .StrictVersion) -> D<S> ! DbErr | StaleState with Db + Tenant`, and total narrowed field projection. Unifies `Decimal<S>`, `Money<C> = Qty<DimCurrency<C>, C.SCALE>`, `Duration = QtyU64<NanoSec>`, `ByteSize = QtyU64<Byte>`, `WallTime`/`MonoTime` affine torsors, 3-tier Flow-SMT arithmetic (`+`/`+?`), and Presburger `QF_LIA` `Str<M + N>`, `BoundedVec<T, M + N>`, `BoundedBytes<M + N>`, `[T; N]` `slice`/`split_at`, and `Matrix<R, C>` `matmul`.

---

## Part 1: Forensic Drift Audit of `19_...md` & Cross-Spec Reconciliation

### 1.1 Master 10-Class Forensic Drift Register (`STD-DRIFT-01` .. `STD-DRIFT-10`)

| Drift ID | Category | Exact Forensic Evidence (`19_...md` & Sibling M35/M36 Docs) | Violated M36 Rule / Diagnostic | Normative M37 Unification Fix |
| :--- | :--- | :--- | :--- | :--- |
| **`STD-DRIFT-01`** | **Signature Ladder & Fallible Param Types** | `19_...md` has `0` pre-arrow `with Eff -> T ! E` in `fn` headers (already Return-First), **but** sibling Doc `34_` (L145, L263–267) drifted to pre-arrow `with`, and `19_...md` L573 writes `context_attach<T, E>(res: T ! E, ...) -> T ! E` (using a `ReturnClause` inside `TypeRef`!). `19_...md` also lacks `when` clauses on length-indexed `fn` signatures. | `38_` L317–325 (`FnDecl`, `ReturnClause`), `40_` L285 (`WhenClause`), `44_` §3.1 (`E-SYN-PRE-ARROW-WITH`) | Enforce 100% Return-First `fn name<...>(...) -> T ! E1 \| E2 with Eff when Pred`; change `context_attach` parameter to reified `res: Result<T, E>`. |
| **`STD-DRIFT-02`** | **Parenthesized `! (E \| Err)` & Monolithic Wrapper Enums** | **9 occurrences** of parenthesized `! (E \| Err)` in `19_...md`: L687 (`with_timeout`), L741 (`retry_with`), L796 (`Db.tx`), L797 (`Db.read_snapshot`), L958 (`authenticate`), L965 (`impersonate`), L1051 (`singleflight`), L1403 (`stream_fold`), L1625 (`validate_proposal`). Monolithic `NumErr` / `MoneyErr` / `DbErr` conflate atomic `Overflow`, `DivByZero`, and `StaleState` with structural/storage errors. | `38_` L324 (`ErrorUnion ::= ErrorAtom ( "\|" ErrorAtom )*`), `39_` §2 (ACI semilattice), `41_` §2.1 Defect F-1 | Remove all 9 redundant `(...)` around error unions; export first-class atomic `Overflow` & `DivByZero` (`std.num`) and `StaleState` (`std.db`) so functions return clean flat ACI unions (e.g., `! Overflow \| DivByZero`, `! DbErr \| StaleState`, `! E \| DbErr`). |
| **`STD-DRIFT-03`** | **Named Args (`:` vs `=`) & Function-Type Syntax (`T => U` vs `fn(...)`)** | `APPENDIX_A` L124 & Doc `18_` L284 used `=` for named args; **14 signatures** in `19_...md` (L76, L80, L515, L516, L664, L687, L741, L742, L796, L797, L820–824, L957, L964, L1050, L1402, L1624, L1656) write callback parameter types as `T => U` instead of M36 EBNF `fn(T) -> U`. | `38_` L59 (`G-M36-01`: `Arg ::= (LowerIdent ":")? ...`), `38_` L397 (`PrimaryType ::= "fn" "(" TypeRefList? ")" ReturnClause? WithClause?`) | Lock `name: expr` (`:`) for all call-site named args (`=` strictly for default parameter values in `Param` and assignment); migrate all 14+ callback types across all 30 modules to `fn(...) -> ... ! ... with ...`. |
| **`STD-DRIFT-04`** | **Legacy `reload_state` / `verify_version` / `state_payload()` vs `Design.load_any` & `Design.reenter<S>`** | `19_...md` L827–828 defines legacy free functions `reload_state<D, S>(id)` and `verify_version<D, S>(snap)` returning `! DbErr`; lacks `D.load_any -> D<*>`, linear `D.reenter<S>`, `ReenterMode`, `StaleState`, and `DbTxFrame ∈ Σ`. Legacy M32/M34 `state_payload()` accessor is obsolete. | `41_` §2.1–2.4 (`[T-REENTER-LINEAR]`, `[T-STATE-PROJ]`, `E-STATE-STALE-CONSUMED`, `E-TYP-STATE-FIELD-UNAVAILABLE`) | Delete `reload_state`, `verify_version`, and `state_payload()`; lock compiler-synthesized `D.load<S>`, `D.load_any`, and linear `D.reenter<S>(stale, mode: ReenterMode = .StrictVersion) -> D<S> ! DbErr \| StaleState with Db + Tenant` + direct narrowed state-payload field projection (`o.paid_at`). |
| **`STD-DRIFT-05`** | **Un-Unified `Qty<D, S>`, `DimCurrency<C>`, Torsors, Flow-SMT Arith & `Str<M + N>`** | `19_...md` L165 (`Decimal<S>`), L243 (`Money<C>`), L254–265 (`FxQuote` untyped `I128`, `FxLeg.rounding_residual: Decimal<8>` untagged with `Dst`), L330–332 (`WallTime`/`MonoTime`/`Duration`), L391–426 (`Str<N>`), L445–518 (`BoundedBytes`/`BoundedVec`) predate M35/M36 dimensional & length-indexed calculus. `dec_add`/`add`/`sub` unconditionally return `! NumErr`/`! MoneyErr` instead of 3-tier Flow-SMT `+`/`+?`. | `31_` §2–3, `40_` §2.1–2.4 (Collision C3 `DimCurrency<C>`, Laws S1–S4, `R-ARITH-01..06`, `R-DIM-01..04`, `R-IDX-01..03`) | Unify `Qty<D, S>`, `DimCurrency<C>`, `AffinePoint<Origin, Delta>`, `Duration = QtyU64<NanoSec>`, `ByteSize = QtyU64<Byte>`, tagged `FxQuote`/`FxLeg`, 3-tier Flow-SMT arithmetic, and `QF_LIA` `Str<M + N>`, `BoundedVec<T, M + N>`, `BoundedBytes<M + N>`, `[T; N]` `slice`/`split_at`, `Matrix<R, C>`. |
| **`STD-DRIFT-06`** | **Lexer `UpperIdent` (`_`), Missing Effect `<T>`, & Inline `;` in Handles** | `19_...md` uses `SCREAMING_SNAKE_CASE` with `_` in associated constants: L228/237–241 `ISO_CODE`, L913/921–924 `ROLE_LEVEL`, L1648 `MAX_CARDINALITY`. L226 (`effect Currency: !CPS`) & L912 (`effect RoleSpec: !CPS`) omit their type parameter while L237/921 instantiate `Currency<Usd>`/`RoleSpec<Guest>`. L237–241 use inline `;` inside single-line `handle` blocks. | `37_` §1.1 (Law 7 `UpperIdent ::= [A-Z][A-Za-z0-9]*`, `E-LEX-CASE-VIOLATION`), `38_` L307 (`EffectDecl`), `44_` §4 (`gift fmt` F1–F12) | Rename `ISO_CODE` -> `IsoCode`, `ROLE_LEVEL` -> `RoleLevel`, `MAX_CARDINALITY` -> `MaxCardinality` (keeping zero-`_` `SCALE` and `SYMBOL`); declare `effect Currency<C>: !CPS` and `effect RoleSpec<R>: !CPS`; format `coherent handle` blocks multiline with zero `;`. |
| **`STD-DRIFT-07`** | **36 Redundant `by smt` Clauses & Pre-M36 `spec` Syntax** | `19_...md` has **36 occurrences** of `by smt` (L88, L89, L149–153, L209, L211, L214, L310, L314, L318, L377, L431, L478, L523, L525, L580, L582, L636–637, L693, L834, L1070, L1116, L1261–1262, L1309, L1358, L1410, L1470–1471, L1525, L1578, L1726), plus `must<T>`, `property<T> name: forall ...`, and un-dotted `is Ok(...)`/`is Err(...)` (L477, L636–637). | `38_` L359–384 (`SpecDecl`, `SpecClause`), `42_` §1.5, `44_` §3.12 (`W-FMT-REDUNDANT-BY-SMT`), `45_` Part 3 #7 | Delete all 36 redundant `by smt` clauses; retain explicit `by dst` / `by trust(reason: "...")`; align every `spec` block to M36 `SpecDecl`/`SpecClause` grammar and leading-dot `.Ok(...)`/`.Err(...)` + 1-level `_`. |
| **`STD-DRIFT-08`** | **Illegal Default Type Parameter on `StaleView<T, M = ()>`** | `19_...md` L24 & L54 declare `export type StaleView<T, M = ()> = opaque { ... }`, then instantiate it with 1 arg (`StaleView<D>`, L828) and 2 args (`StaleView<T, CacheMeta>`, L1041). M36 `TypeParam` EBNF (`38_` L388–389) does **not** permit default type parameters `= TypeRef`. | `38_` L387–392 (`TypeParams`, `TypeParam`) | Split cleanly into 1-arg `StaleView<T>` (canonical for CPS/DB/Search) and 2-arg `StaleMetaView<T, M>` (for `StaleCache<T>` and `OlapView<T>`), keeping `TypeParams` 100% LL(2)-closed. |
| **`STD-DRIFT-09`** | **Missing M35/M36 Resilience, `RelPlan`, `SchemaLens` & `AiAirlock` APIs** | `19_...md` predates Doc `34_`/`41_`/`43_`/`45_` APIs: `Retry`, `CircuitBreaker`, `Bulkhead`, `Hedge`, `ResilienceErr` (`std.durable`); `Clock.timeout` (`std.time`); `SchemaLens<Old, New>` (`std.bytes`); `Db.tx(idempotency:, cache_err:)` (`IDEMP-1.b`); 4-backend `RelPlan` `\|>` ops + `Postgres`/`DuckDb`/`Tantivy`/`RelationalBackend`; `ApprovalToken` (`std.events`); `HttpRequest` (`std.auth`); `AiAirlock`/`Confidence` (`std.ai`). | `41_` §3 (`R1`–`R8`, `IDEMP-1.b`), `43_` §3–4 (4-Backend `RelPlan` & Choreography), `45_` MP1–MP5 | House every M35/M36 API inside its exact owning module among the Frozen 30 so MP1–MP5 compile with 100% zero-drift imports. |
| **`STD-DRIFT-10`** | **Rogue Module Paths & Legacy Alias Drift** | Doc `31_` §3.2 used `std.units` (31st module); Doc `45_` used `std.schema`, `std.query`, `std.mem`, `std.payments`; earlier M27/M32 drafts used `std.prim`, `std.math`, `std.str`, `std.col`, `std.http`, `std.sim`, `std.collections`, `std.codec`, `std.regex`, `std.session`, `std.test`. | `00_SUPREME_AUDIT_CONSTITUTION.md` (Frozen 30 Modules, L10, L25) | Enforce strict **30-module ceiling (+0 new modules)** via the authoritative Consolidation Matrix (§1.2 below). |

---

### 1.2 Authoritative Legacy Alias & Rogue-Path Consolidation Matrix (+0 New Modules)

Every historical M27–M36 module name or prototype path maps deterministically into the **exact 30 Frozen Modules** (or into built-in language syntax / Zone C user-defined effects):

| Legacy / Prototype / Rogue Path | Origin Doc(s) | Canonical M37 Frozen Destination | Rationale (Zero Module Inflation) |
| :--- | :--- | :--- | :--- |
| `std.prim`, `std.prelude` | `07_`, M27 | **`std.core`** + **`std.ops`** | Auto-imported prelude facade over Group 1 foundation modules. |
| `std.math`, `std.simd` | M27, `07_` | **`std.num`** | `Decimal<S>`, `Qty<D, S>`, `Matrix<R, C>`, `Wrap<U>`, `Sat<U>` all live in `std.num`. |
| `std.units` *(rogue 31st)* | `31_` §3.2 | **`std.num`** (`Dimension`, `Qty`, `AffinePoint`, `Rate`, `Bps`) + **`std.money`** (`DimCurrency`) + **`std.time`** (`Sec`, `NanoSec`) + **`std.bytes`** (`Byte`, `ByteSize`) | Preserves strict 30-module freeze while giving every domain its native units. |
| `std.str`, `std.regex` | `07_`, M27 | **`std.text`** | `Str<N>`, `Str<M + N>`, `Text`, Unicode 16 UTS#39, and `StaticDfa` unified in `std.text`. |
| `std.col`, `std.collections` | `07_`, M27 | **`std.coll`** | `BoundedVec<T, N>`, `BoundedMap`, `BoundedSet`, `Vec`, `Map`, `Set`, `[T; N]` ops. |
| `std.codec`, `std.schema` *(rogue)* | `07_`, `45_` | **`std.bytes`** (`Codec`, `GFCBOR1`, `SchemaLens<Old, New>`) + **`std.core`** (`Untrusted`, `Verified`, `StaleView`) | Wire evolution (`SchemaLens`) belongs with canonical wire encoding (`std.bytes`). |
| `std.mem` *(rogue)* | `45_` MP5 | **`std.ops`** (`swap`, `swap_val`) | Pure Zone A value-swap primitive belongs in `std.ops`. |
| `std.query` *(rogue)* | `45_` MP3 | **`std.db`** (`Query<Row, B>`, `RelPlan<Row, B>`, `RelationalBackend`, `\|>` combinators) | Core relational algebra lives in `std.db`; `std.analytics`/`std.search`/`std.coll` extend it. |
| `std.session` | `07_` | **`std.auth`** | `Session<out Role>`, `Tenant`, `AuthRequest`, `HttpRequest`, `ZedToken` unified. |
| `std.http` | `07_` | **Zone C `extern effect` / `std.auth` (`HttpRequest`) + `std.plugin`** | HTTP transport is a Zone C `app_host` boundary (`axum`/`reqwest` behind `gift_host_firewall`), never a pure Zone A/B stdlib module; ingress types (`HttpRequest`, `Untrusted<T>`) live in `std.auth` / `std.core`. |
| `std.sim`, `std.test` | `07_`, `21_` | **Built-in `spec { example / property / simulate }` + `SimRuntime` DST** | Testing, PBT, and DST chaos are first-class `spec` clauses (Construct #6), not a separate stdlib module. |
| `std.payments` *(rogue)* | `45_` MP2 | **User / Workspace `effect Payments`** | External payment gateways (Stripe/Adyen) are application-domain effects, never part of `std.*`. |

---

## Part 2: Unified M36 Dimensional, Length-Indexed & ACI Type Spine

All 30 frozen modules share **four unified cross-cutting algebraic spines** with **+0 new global keywords** and **+0 LOC Wall 2 TCB**:

### 2.1 Free Abelian Dimensional Spine (`std.num` + `std.money` + `std.time` + `std.bytes`)
- **Group Structure:** Dimensions form the free abelian group $\mathcal{D} = \mathbb{Z}^{(\mathcal{B})}$ of `DefId`-sorted sparse exponent maps `[(DefId, i32)]` (`One` = `[]`, `D1 * D2`, `D1 / D2`, `D^k`, checked `I32` exponents -> `E-DIM-EXPONENT-OVERFLOW`). Definitional equality $D_1 \equiv_{\text{Dim}} D_2$ is decided in $O(|\text{supp}(D)| \log |\text{supp}(D)|)$ with zero SMT calls.
- **Covered-Type Coherence (`DimCurrency<C>`):** `std.money` wraps `Currency` in nominal zero-size `export type DimCurrency<C: Currency> = {}` and provides `export coherent handle<C: Currency> for Dimension<DimCurrency<C>>`, ensuring zero overlap with any other `Dimension` handle (Doc `40_` Collision C3).
- **100% Backwards-Compatible Type Aliases:**
  - `Decimal<S>` $\equiv$ `Qty<One, S>` (`I128`, scale $S \in [0, 38]$)
  - `Money<C: Currency>` $\equiv$ `Qty<DimCurrency<C>, C.SCALE>` (`I128`)
  - `Rate<N, D, S>` $\equiv$ `Qty<N / D, S>` (`I128`)
  - `Bps` $\equiv$ `Qty<BpsDim, 0>` (`I128`, $1\text{ bp} = 10^{-4}$)
  - `Duration` $\equiv$ `QtyU64<NanoSec>` (`U64`, SI suffixes `ns`/`us`/`ms`/`s`/`m`/`h` only)
  - `SignedDuration` $\equiv$ `QtyI64<NanoSec>` (`I64`)
  - `ByteSize` $\equiv$ `QtyU64<Byte>` (`U64`, IEC suffixes `B`/`KiB`/`MiB`/`GiB`/`TiB` only)
  - `WallTime` $\equiv$ `AffinePoint<UtcEpoch, SignedDuration>` (`I64`, forbids `t1 + t2` via `E-DIM-AFFINE-ADD`)
  - `MonoTime` $\equiv$ `AffinePoint<BootEpoch, SignedDuration>` (`U64`, forbids `t1 + t2` via `E-DIM-AFFINE-ADD`)
- **3-Tier Flow-SMT Arithmetic & Scale Laws (`R-ARITH-01..06`, `R-DIM-01..04`):**
  - Tier 1 (`+`, `-`, `*`): Total when `gift-check` (`P1.5`) proves bounds via `0x06 Farkas` / `0x09 NonNegMul` / `0x0B IntervalCert` (else `E-TYP-ARITH-UNPROVEN-OVERFLOW` with dual `MachineApplicable` fix).
  - Tier 2 (`+?`, `-?`, `*?`, `/?`, `%?`): Checked-propagate returning atomic `! Overflow` or `! DivByZero` (composing seamlessly into flat ACI `! E1 | E2`).
  - Tier 3 (`Wrap<U>`, `Sat<U>`): Total modular / saturating arithmetic.
  - Scale Law S1: `Qty<D, S1> ± Qty<D, S2>` requires $S_1 = S_2$ (else `E-DIM-SCALE-MISMATCH`; lossless `.widen_scale<Smax>()`).
  - Scale Law S2–S3: `Qty<D1, S1> * Qty<D2, S2>` promotes exactly to `S1 + S2` (if $\le 38$ and proven in `I128`), or requires `qty_mul(..., mode)` (`0x08 EuclidScale` in `I256`); plain `/` on `Decimal`/`Qty` is banned (`E-DIM-EXACT-DIV-IMPOSSIBLE`), requiring `qty_div(..., mode)` or `qty_div_exact`.

### 2.2 Presburger `QF_LIA` Length-Indexed Spine (`std.text` + `std.bytes` + `std.coll` + `std.num`)
- `IdxExpr` permits linear sums `M + N`, differences `N - K` (with `when K <= N`), and constant multiples `c * N`. Symbolic products `M * K` are statically rejected (`E-IDX-NONLINEAR`) so `gift-check` never leaves decidable `QF_LIA`.
- `Str<M + N>`, `BoundedBytes<M + N>`, `BoundedVec<T, M + N>`, `[T; N]` `slice`/`split_at` (`when start + K <= N` / `when K <= N`), and `Matrix<M, K>` $\times$ `Matrix<K, N>` $\to$ `Matrix<M, N>` discharge in `<10 µs` via Stage 0 affine normal form or Stage 1 `QF_IDL` SPFA (`0x06 Farkas`).

### 2.3 Flat ACI Error Union Spine (`std.err` + All 30 Modules)
- Errors form a flat ACI semilattice `! E1 | E2 | ..SubErr` (`E1 | E2 == E2 | E1`, `E | E == E`, `E | Never == E`).
- All 9 legacy parenthesized `! (E | Err)` signatures are flattened to `! E | Err`.
- `Db.tx(idempotency:, cache_err: true)` enforces `IDEMP-1.b` (`E-TYP-ERR-UNION-NON-WIRE` on anonymous structural unions).

### 2.4 Linear Persistent-Design Typestate Spine (`std.core` + `std.db`)
- Every persistent `design D(id: Id) in Db` receives three compiler-synthesized methods: `D.load<S>(id)`, `D.load_any(id) -> D<*>`, and linear `D.reenter<S>(stale: StaleView<D<S_prev>>, mode: ReenterMode = .StrictVersion) -> D<S> ! DbErr | StaleState with Db + Tenant` (requiring `DbTxFrame ∈ Σ` and transitioning `stale` from `Owned` to `Consumed` -> `E-STATE-STALE-CONSUMED`).
- State-payload fields are projected directly (`o.paid_at`) after exhaustive `match` narrowing (`[T-STATE-PROJ]`, `E-TYP-STATE-FIELD-UNAVAILABLE`); `state_payload()` is permanently deleted.

---

## Part 3: Unified M36 Exact Signatures Across All 30 Frozen Modules

### 3.1 Master 30-Module Architecture Table

| Group | Zone / Crate Tier | Frozen Modules (10 per Group, 30 Total — +0 New Modules) |
| :--- | :--- | :--- |
| **Group 1: Foundation & Pure Core** | Zone A (`core_m0`, `#![no_std]`) | `std.core`, `std.ops`, `std.num`, `std.money`, `std.time`, `std.text`, `std.bytes`, `std.coll`, `std.err`, `std.reflect` (`P3.75`) |
| **Group 2: Effects, Concurrency & Persistence** | Zone B (`dist_m2`, `#![no_std]` core + DST) | `std.conc`, `std.durable`, `std.db`, `std.events`, `std.auth`, `std.crypto`, `std.cache`, `std.ratelimit`, `std.flags`, `std.cron` |
| **Group 3: Data, Pipelines, Audit & Boundary** | Zone B/C (`host_rt`, `gift_host_firewall`) | `std.search`, `std.analytics`, `std.cdc`, `std.stream`, `std.reconcile`, `std.bitemporal`, `std.audit`, `std.ai`, `std.observe`, `std.plugin` |

---

## Group 1 — Foundation & Zone A (`core_m0`, Modules 1–10)

### 1. `std.core`
- **Zone:** `A` (`core_m0`, `#![no_std]`, zero `alloc`, zero `unsafe`) · **Wheel:** `gift-core-axioms`
- **M36 Unification Delta:** Split `StaleView<T, M = ()>` (illegal default type param) into 1-arg `StaleView<T>` + 2-arg `StaleMetaView<T, M>`; migrated `T => U` to `fn(T) -> U`; stripped redundant `by smt`.
```gift
export type Option<T> = | Some(T) | None
export type Result<T, E> = | Ok(T) | Err(E)
export type Ordering = | Less | Equal | Greater

export type Untrusted<T> = opaque T
export type Verified<T> = opaque T
export type StaleView<T> = opaque { value: T, captured_at: WallTime }
export type StaleMetaView<T, M> = opaque { value: T, meta: M, captured_at: WallTime }

export effect Default<T>: !CPS {
  fn default() -> T
}
export effect DropSafe<T>: !CPS {
  fn validate_drop(val: T) -> Unit
}

export type CoreErr =
  | UnexpectedNone
  | VerificationFailed(Str<64>)
  | StaleSnapshot(WallTime)

export fn identity<T>(x: T) -> T
export fn is_some<T>(opt: T?) -> Bool
export fn is_none<T>(opt: T?) -> Bool
export fn unwrap_or<T>(opt: T?, fallback: T) -> T
export fn map_opt<T, U>(opt: T?, f: fn(T) -> U) -> U?
export fn ok_or<T, E>(opt: T?, err: E) -> T ! E

export fn untrusted_new<T>(raw: T) -> Untrusted<T>
export fn verify_with<T, E>(raw: Untrusted<T>, pred: fn(T) -> Bool ! E) -> Verified<T> ! E | CoreErr
export fn verified_inner<T>(v: Verified<T>) -> T
export fn stale_read<T>(view: StaleView<T>) -> T
export fn stale_meta_read<T, M>(view: StaleMetaView<T, M>) -> T
export fn stale_meta<T, M>(view: StaleMetaView<T, M>) -> M

export spec CoreLaws {
  property "opt_roundtrip" forall(x: Int) {
    expect unwrap_or(.Some(x), x) == x
  }
  forbid "trivial_verify_bypass": verify_with(raw, _ => true)
}
```

### 2. `std.ops`
- **Zone:** `A` (`core_m0`, `#![no_std]`, 0% vtable overhead via `P3.5` monomorphization) · **Wheel:** `gift-core-axioms`
- **M36 Unification Delta:** Absorbs `swap_val` (eliminating rogue `std.mem` from Doc `45_` MP5); aligns `clamp` with `when lo <= hi` total signature + atomic `InvalidBounds`; strips redundant `by smt`.
```gift
export effect Eq<T>: !CPS {
  fn eq(a: T, b: T) -> Bool
  fn ne(a: T, b: T) -> Bool { !Eq.eq(a, b) }
}
export effect Ord<T>: Eq<T> + !CPS {
  fn cmp(a: T, b: T) -> Ordering
  fn lt(a: T, b: T) -> Bool { Ord.cmp(a, b) == .Less }
  fn le(a: T, b: T) -> Bool { Ord.cmp(a, b) != .Greater }
  fn gt(a: T, b: T) -> Bool { Ord.cmp(a, b) == .Greater }
  fn ge(a: T, b: T) -> Bool { Ord.cmp(a, b) != .Less }
}
export effect Hash<T>: Eq<T> + !CPS {
  fn hash(val: T, var h: Hasher) -> Unit
}
export effect Into<Src, Dst>: !CPS {
  fn into(src: Src) -> Dst
}
export effect TryInto<Src, Dst, E>: !CPS {
  fn try_into(src: Src) -> Dst ! E
}
export effect Add<T>: !CPS { fn add(a: T, b: T) -> T }
export effect Sub<T>: !CPS { fn sub(a: T, b: T) -> T }
export effect Mul<T>: !CPS { fn mul(a: T, b: T) -> T }

export coherent handle<T> for Into<T, T> {
  fn into(src: T) -> T { src }
}

export type InvalidBounds = {}

export fn min<T: Ord>(a: T, b: T) -> T
export fn max<T: Ord>(a: T, b: T) -> T
export fn clamp<T: Ord>(val: T, lo: T, hi: T) -> T when lo <= hi
export fn try_clamp<T: Ord>(val: T, lo: T, hi: T) -> T ! InvalidBounds
export fn swap<T>(var a: T, var b: T) -> Unit
export fn swap_val<T>(var dst: T, next: T) -> T

export spec OpsLaws(a: Int, b: Int, lo: Int, hi: Int) {
  must Eq.eq(a, a)
  must Eq.eq(a, b) == Eq.eq(b, a)
  when lo <= hi
  must lo <= clamp(a, lo, hi) && clamp(a, lo, hi) <= hi
}
```

### 3. `std.num`
- **Zone:** `A` (`core_m0`, `#![no_std]`) · **Wheel:** `gift-core-axioms::kernels` (`0x08 EuclidScale`, `I256`)
- **M36 Unification Delta:** Absorbs `Dimension`, `One`, `BpsDim`, `Count`, `Qty<D, S>`, `QtyU64<D>`, `QtyI64<D>`, `AffinePoint<Origin, Delta>`, `Rate<N, D, S>`, `Bps`, and `Matrix<R, C>` + `matmul` (eliminating rogue 31st module `std.units` from Doc `31_`). Exports atomic `Overflow`, `DivByZero`, `InvalidDecimalFormat` for flat ACI unions and enforces Scale Laws S1–S4 (`E-DIM-SCALE-MISMATCH`, `E-DIM-SILENT-PRECISION-LOSS`, `E-DIM-EXACT-DIV-IMPOSSIBLE`).
```gift
export effect Dimension<D>: !CPS {
  const SYMBOL: Str<16>
}

export type One = {}
export type BpsDim = {}
export type Count = {}

export coherent handle for Dimension<One> {
  const SYMBOL: Str<16> = "1"
}
export coherent handle for Dimension<BpsDim> {
  const SYMBOL: Str<16> = "bps"
}
export coherent handle for Dimension<Count> {
  const SYMBOL: Str<16> = "cnt"
}

export type Qty<D: Dimension, const S: U8> = opaque I128 when S <= 38
export type QtyU64<D: Dimension> = opaque U64
export type QtyI64<D: Dimension> = opaque I64
export type AffinePoint<Origin, Delta> = opaque I64

export type Decimal<const S: U8> = Qty<One, S>
export type Rate<N: Dimension, D: Dimension, const S: U8> = Qty<N / D, S>
export type Bps = Qty<BpsDim, 0>

export type Wrap<U> = opaque U
export type Sat<U> = opaque U
export type RoundingMode = | HalfEven | HalfUp | Floor | Ceiling | Truncate
export type ScaledI64 = { mantissa: I64, scale: U8 }
export type Matrix<const R: UInt, const C: UInt> = opaque [[F64; C]; R]

// Atomic errors for flat M35/M36 ACI unions (zero wrapper enums needed)
export type Overflow = {}
export type Underflow = {}
export type DivByZero = {}
export type InvalidDecimalFormat = {}

export type NumErr =
  | ..Overflow
  | ..Underflow
  | ..DivByZero
  | ..InvalidDecimalFormat

// Exact constructors & lossless scale widening (Law S1)
export const fn qty_zero<D: Dimension, const S: U8>() -> Qty<D, S> when S <= 38
export const fn qty_from_minor<D: Dimension, const S: U8>(minor: I128) -> Qty<D, S> when S <= 38
export const fn qty_minor<D: Dimension, const S: U8>(q: Qty<D, S>) -> I128
export const fn dec_zero<const S: U8>() -> Decimal<S> when S <= 38
export const fn dec_from_minor<const S: U8>(minor: I128) -> Decimal<S> when S <= 38
export const fn dec_minor<const S: U8>(d: Decimal<S>) -> I128

export fn widen_scale<D: Dimension, const Sin: U8, const Sout: U8>(
  q: Qty<D, Sin>,
) -> Qty<D, Sout> ! Overflow when Sin <= Sout && Sout <= 38

// Single-rounding I256 EuclidScale (Laws S2 & S3: bans silent precision loss & inexact /)
export fn qty_mul<D1: Dimension, D2: Dimension, const S1: U8, const S2: U8, const Sout: U8>(
  a: Qty<D1, S1>,
  b: Qty<D2, S2>,
  mode: RoundingMode,
) -> Qty<D1 * D2, Sout> ! Overflow when Sout <= 38

export fn qty_div<D1: Dimension, D2: Dimension, const S1: U8, const S2: U8, const Sout: U8>(
  a: Qty<D1, S1>,
  b: Qty<D2, S2>,
  mode: RoundingMode,
) -> Qty<D1 / D2, Sout> ! Overflow | DivByZero when Sout <= 38

export fn qty_div_exact<D1: Dimension, D2: Dimension, const S1: U8, const S2: U8, const Sout: U8>(
  a: Qty<D1, S1>,
  b: Qty<D2, S2>,
) -> Qty<D1 / D2, Sout> ! Overflow when qty_minor(b) != 0 && Sout <= 38

export fn qty_rescale<D: Dimension, const Sin: U8, const Sout: U8>(
  q: Qty<D, Sin>,
  mode: RoundingMode,
) -> Qty<D, Sout> ! Overflow when Sout <= 38

export fn qty_abs<D: Dimension, const S: U8>(q: Qty<D, S>) -> Qty<D, S> ! Overflow
export fn wrap_add<U>(a: Wrap<U>, b: Wrap<U>) -> Wrap<U>
export fn sat_add<U>(a: Sat<U>, b: Sat<U>) -> Sat<U>

// Compile-time QF_LIA shape-checked matrix multiply (zero M * K nonlinear product)
export fn matmul<const M: UInt, const K: UInt, const N: UInt>(
  a: Matrix<M, K>,
  b: Matrix<K, N>,
) -> Matrix<M, N>

export spec NumLaws(d: Decimal<2>) {
  must dec_minor(qty_rescale<One, 2, 4>(d, .HalfEven)) == dec_minor(d) * 100
}
```

### 4. `std.money`
- **Zone:** `A` (`core_m0`, `#![no_std]`) · **Wheel:** `gift-core-axioms::kernels` (`0x08 EuclidScale`)
- **M36 Unification Delta:** Fixes `effect Currency<C>: !CPS`; renames `ISO_CODE` -> `IsoCode` (Law 7); introduces nominal `DimCurrency<C>` wrapper (Collision C3 Covered-Type Coherence); unifies `Money<C> = Qty<DimCurrency<C>, C.SCALE>`; upgrades `FxQuote` (`rate: Qty<DimCurrency<Dst> / DimCurrency<Src>, 8> when self > 0.00000000`) and `FxLeg` (`rounding_residual: Qty<DimCurrency<Dst>, 8>`); adds `QuoteId`, `money_per_sec`, `apply_bps`; removes inline `;` and redundant `by smt`.
```gift
export effect Currency<C>: !CPS {
  const SCALE: U8
  const IsoCode: Str<3>
}

export type Usd = {}
export type Eur = {}
export type Gbp = {}
export type Jpy = {}
export type Sgd = {}

export coherent handle for Currency<Usd> {
  const SCALE: U8 = 2
  const IsoCode: Str<3> = "USD"
}
export coherent handle for Currency<Eur> {
  const SCALE: U8 = 2
  const IsoCode: Str<3> = "EUR"
}
export coherent handle for Currency<Gbp> {
  const SCALE: U8 = 2
  const IsoCode: Str<3> = "GBP"
}
export coherent handle for Currency<Jpy> {
  const SCALE: U8 = 0
  const IsoCode: Str<3> = "JPY"
}
export coherent handle for Currency<Sgd> {
  const SCALE: U8 = 2
  const IsoCode: Str<3> = "SGD"
}

// Nominal injection preserving Covered-Type Coherence (Doc 40 Collision C3)
export type DimCurrency<C: Currency> = {}
export coherent handle<C: Currency> for Dimension<DimCurrency<C>> {
  const SYMBOL: Str<16> = C.IsoCode
}

export type Money<C: Currency> = Qty<DimCurrency<C>, C.SCALE>
export type QuoteId = opaque Str<64>

export type RawFxQuote = {
  quote_id: QuoteId,
  src_iso: Str<3>,
  dst_iso: Str<3>,
  rate_scaled: I128,
  rate_scale: U8,
  valid_until: WallTime,
  provider_sig: BoundedBytes<64>,
}

export type FxQuote<Src: Currency, Dst: Currency> = opaque {
  quote_id: QuoteId,
  rate: Qty<DimCurrency<Dst> / DimCurrency<Src>, 8> when self > 0.00000000,
  valid_until: WallTime,
}

export type FxLeg<Src: Currency, Dst: Currency> = {
  sold: Money<Src>,
  bought: Money<Dst>,
  rounding_residual: Qty<DimCurrency<Dst>, 8>,
  quote_valid_until: WallTime,
}

export type MoneyErr =
  | ..Overflow
  | NegativeAmount
  | AllocationWeightsEmpty

export type FxErr =
  | InvalidQuoteRate
  | ExpiredQuote(WallTime)
  | CurrencyCodeMismatch
  | InvalidQuoteSignature
  | ..Overflow

export const fn zero<C: Currency>() -> Money<C>
export const fn from_minor<C: Currency>(minor: I128) -> Money<C>
export const fn minor_units<C: Currency>(m: Money<C>) -> I128
export const fn scale<C: Currency>() -> U8

// Penny-exact weighted allocation with zero lost cents
export fn allocate<C: Currency, const N: UInt>(
  total: Money<C>,
  weights: BoundedVec<U32, N>,
) -> BoundedVec<Money<C>, N> ! MoneyErr

export fn money_per_sec<C: Currency>(
  amt: Money<C>,
  elapsed: Duration,
  mode: RoundingMode,
) -> Rate<DimCurrency<C>, Sec, C.SCALE> ! Overflow | DivByZero

export fn apply_bps<C: Currency>(
  amt: Money<C>,
  fee: Bps,
  mode: RoundingMode,
) -> Money<C> ! Overflow

export fn verify_fx_quote<Src: Currency, Dst: Currency>(
  raw: Untrusted<RawFxQuote>,
  now: WallTime,
) -> FxQuote<Src, Dst> ! FxErr

export fn convert<Src: Currency, Dst: Currency>(
  amt: Money<Src>,
  quote: FxQuote<Src, Dst>,
  now: WallTime,
) -> FxLeg<Src, Dst> ! FxErr

export spec MoneyLaws(total: Money<Usd>, weights: BoundedVec<U32, 16>) {
  on allocate(total, weights) {
    must sum(result, minor_units(_)) == minor_units(total)
  }
}
```

### 5. `std.time`
- **Zone:** `A` (pure torsor math) / `B` (`Clock` effect) · **Wheel:** `jiff` + `SimClock` DST
- **M36 Unification Delta:** Unifies `Sec`, `NanoSec`, `UtcEpoch`, `BootEpoch`, `Duration = QtyU64<NanoSec>`, `SignedDuration = QtyI64<NanoSec>`, `WallTime = AffinePoint<UtcEpoch, SignedDuration>`, `MonoTime = AffinePoint<BootEpoch, SignedDuration>`; adds `Clock.timeout` for composable `with Clock.timeout(15s) + ...` handlers (Doc `34_`/`41_`); aligns `wall_add`/`wall_sub` with atomic `! Overflow`.
```gift
export type Sec = {}
export type NanoSec = {}
export type UtcEpoch = {}
export type BootEpoch = {}

export coherent handle for Dimension<Sec> {
  const SYMBOL: Str<16> = "s"
}
export coherent handle for Dimension<NanoSec> {
  const SYMBOL: Str<16> = "ns"
}

export type Duration = QtyU64<NanoSec>
export type SignedDuration = QtyI64<NanoSec>
export type WallTime = AffinePoint<UtcEpoch, SignedDuration>
export type MonoTime = AffinePoint<BootEpoch, SignedDuration>
export type TzId = opaque Str<64>
export type Disambiguation = | Compatible | Earlier | Later | RejectAmbiguous

export type CivilDateTime = {
  year: I32,
  month: U8,
  day: U8,
  hour: U8,
  minute: U8,
  second: U8,
  nano: U32,
}

export effect Clock {
  fn now() -> WallTime
  fn now_mono() -> MonoTime
  fn timeout<T, E>(dur: Duration, body: fn() -> T ! E) -> T ! E
}

export type TimeErr =
  | ..Overflow
  | InvalidTzId(Str<64>)
  | AmbiguousLocalTime(CivilDateTime)
  | SkippedLocalTime(CivilDateTime)
  | InvalidCivilDate

export const fn dur_from_ms(ms: U64) -> Duration
export const fn dur_as_ms(d: Duration) -> U64
export fn wall_add(t: WallTime, d: Duration) -> WallTime ! Overflow
export fn wall_sub(t: WallTime, d: Duration) -> WallTime ! Overflow
export fn wall_diff(later: WallTime, earlier: WallTime) -> SignedDuration ! Overflow
export fn mono_elapsed(earlier: MonoTime, later: MonoTime) -> Duration when later >= earlier
export fn to_civil(t: WallTime, tz: TzId) -> CivilDateTime ! TimeErr
export fn resolve_civil(
  dt: CivilDateTime,
  tz: TzId,
  policy: Disambiguation,
) -> WallTime ! TimeErr

export spec TimeLaws(a: MonoTime, b: MonoTime) {
  when b >= a
  must dur_as_ms(mono_elapsed(a, b)) >= 0
}
```

### 6. `std.text`
- **Zone:** `A` (`Str<N>`, `StaticDfa`) / `B` (`Text` `CowArc`) · **Wheel:** `regex-automata` + Unicode 16.0.0
- **M36 Unification Delta:** Adds Presburger `QF_LIA` `str_concat<M, N> -> Str<M + N>` and `str_widen<M, N> when M <= N` (zero runtime bounds checks); strips redundant `by smt`; uses named `by trust(reason: "...")`.
```gift
export type Str<const N: UInt> = opaque { len: U32, buf: [U8; N] }
export type Text = opaque { inner: Bytes }
export type TextBuf<const N: UInt> = opaque { len: U32, buf: [U8; N] }
export type StaticDfa = opaque { table_id: U32 }
export type NormForm = | Nfc | Nfkc
export type ConfusablePolicy = | RejectMixedScript | RejectBidiOverride | StrictAscii

export effect Display<T>: !CPS {
  fn fmt<const N: UInt>(val: T, var out: TextBuf<N>) -> Unit ! TextErr
}

export type TextErr =
  | CapacityExceeded(UInt)
  | InvalidUtf8
  | RegexCompileError(Str<64>)
  | ConfusableDetected
  | BidiOverrideDetected

export const fn str_empty<const N: UInt>() -> Str<N>
export fn str_from_utf8<const N: UInt>(raw: Untrusted<BoundedBytes<N>>) -> Verified<Str<N>> ! TextErr
export fn str_len<const N: UInt>(s: Str<N>) -> UInt
export fn str_eq<const N: UInt, const M: UInt>(a: Str<N>, b: Str<M>) -> Bool

// M35/M36 Presburger QF_LIA length-indexed string ops (zero manual proofs)
export fn str_concat<const M: UInt, const N: UInt>(a: Str<M>, b: Str<N>) -> Str<M + N>
export fn str_widen<const M: UInt, const N: UInt>(s: Str<M>) -> Str<N> when M <= N

export fn sanitize_unicode<const N: UInt>(
  raw: Untrusted<Str<N>>,
  form: NormForm,
  policy: ConfusablePolicy,
) -> Verified<Str<N>> ! TextErr

export const fn compile_dfa(pattern: Str<128>) -> StaticDfa ! TextErr
export fn dfa_is_match<const N: UInt>(dfa: StaticDfa, input: Str<N>) -> Bool
export fn text_concat(a: Text, b: Text) -> Text

export spec TextLaws {
  must "linear_dfa_no_redos": dfa_is_match(dfa, input) == dfa_is_match(dfa, input)
    by trust(reason: "regex-automata dense linear-time DFA")
}
```

### 7. `std.bytes`
- **Zone:** `A` (`BoundedBytes<N>`, `GFCBOR1`, `ByteSize`, `SchemaLens`) / `B` (`Bytes`) · **Wheel:** `minicbor` + `ciborium`
- **M36 Unification Delta:** Absorbs `Byte`, `ByteSize = QtyU64<Byte>`, `bbytes_concat<M, N> -> BoundedBytes<M + N>`, `bbytes_widen when M <= N`, and `SchemaLens<Old, New>` (eliminating rogue `std.schema` from Doc `45_` MP4).
```gift
export type Byte = {}
export coherent handle for Dimension<Byte> {
  const SYMBOL: Str<16> = "B"
}
export type ByteSize = QtyU64<Byte>

export type BoundedBytes<const N: UInt> = opaque { len: U32, data: [U8; N] }
export type Bytes = opaque { len: UInt }
export type Encoder = opaque { pos: UInt }
export type Decoder = opaque { pos: UInt, depth: U8 }

export effect Codec<T>: !CPS {
  fn encode(val: T, var enc: Encoder) -> Unit ! CodecErr
  fn decode(var dec: Decoder) -> Untrusted<T> ! CodecErr
}

// Zero-downtime bidirectional rolling-evolution contract (Doc 14 / Doc 45 MP4)
export effect SchemaLens<Old: Codec, New: Codec>: !CPS {
  fn up(old: Old) -> New ! CodecErr
  fn down(new: New) -> Old ! CodecErr
}

export type CodecErr =
  | BufferOverflow
  | UnexpectedEof
  | NonCanonicalCbor
  | NestingDepthExceeded(U8)
  | PreallocCapExceeded(ByteSize)
  | Crc32cMismatch
  | LensMigrationRejected(Str<64>)

export fn bounded_bytes_new<const N: UInt>(slice: [U8; N], len: UInt) -> BoundedBytes<N> when len <= N
export fn bbytes_concat<const M: UInt, const N: UInt>(
  a: BoundedBytes<M>,
  b: BoundedBytes<N>,
) -> BoundedBytes<M + N>
export fn bbytes_widen<const M: UInt, const N: UInt>(b: BoundedBytes<M>) -> BoundedBytes<N> when M <= N

export fn cbor_encode<T: Codec, const N: UInt>(val: T) -> BoundedBytes<N> ! CodecErr
export fn cbor_decode<T: Codec, const N: UInt>(raw: Untrusted<BoundedBytes<N>>) -> Untrusted<T> ! CodecErr
export fn ct_bytes_eq<const N: UInt>(a: BoundedBytes<N>, b: BoundedBytes<N>) -> Bool
export fn crc32c<const N: UInt>(data: BoundedBytes<N>) -> U32

export spec BytesLaws {
  property "cbor_roundtrip" forall(v: U64) {
    expect cbor_encode<U64, 16>(v) is .Ok(_)
  }
}
```

### 8. `std.coll`
- **Zone:** `A` (`Bounded*`, `[T; N]`, `BoundedFold`) / `B` (`Vec`, `Map`, `Set`) · **Wheel:** `gift-core-axioms::coll`
- **M36 Unification Delta:** Adds Presburger `QF_LIA` `slice`, `split_at`, `bvec_concat<T, M, N>`, `bvec_widen when M <= N`; migrates all `=>` callback types to `fn(...)`; adds Zone A `|>` `RelPlan` fused combinators (`map`, `filter`, `order_by`, `limit`) matching Doc `43_` §3.1.
```gift
export type BoundedVec<T, const N: UInt> = opaque { len: U32 }
export type BoundedMap<K: Hash + Eq, V, const N: UInt> = opaque { len: U32 }
export type BoundedSet<T: Hash + Eq, const N: UInt> = opaque { len: U32 }
export type Vec<T> = opaque { len: UInt }
export type Map<K: Hash + Eq, V> = opaque { len: UInt }
export type Set<T: Hash + Eq> = opaque { len: UInt }
export type SortDir = | Asc | Desc

export type CollErr =
  | CapacityFull(UInt)
  | IndexOutOfBounds(UInt, UInt)
  | KeyNotFound

// Zero-bounds-check Presburger QF_LIA array & BoundedVec ops (Doc 31 / Doc 40)
export fn slice<T, const N: UInt, const K: UInt>(
  v: [T; N],
  start: UInt,
) -> [T; K] when start + K <= N

export fn split_at<T, const N: UInt, const K: UInt>(
  v: [T; N],
) -> ([T; K], [T; N - K]) when K <= N

export fn bvec_new<T, const N: UInt>() -> BoundedVec<T, N>
export fn bvec_push<T, const N: UInt>(var v: BoundedVec<T, N>, item: T) -> Unit ! CollErr
export fn bvec_get<T, const N: UInt>(v: BoundedVec<T, N>, idx: UInt) -> T?
export fn bvec_len<T, const N: UInt>(v: BoundedVec<T, N>) -> UInt
export fn bvec_concat<T, const M: UInt, const N: UInt>(
  a: BoundedVec<T, M>,
  b: BoundedVec<T, N>,
) -> BoundedVec<T, M + N>
export fn bvec_widen<T, const M: UInt, const N: UInt>(
  v: BoundedVec<T, M>,
) -> BoundedVec<T, N> when M <= N

export fn bmap_new<K: Hash + Eq, V, const N: UInt>() -> BoundedMap<K, V, N>
export fn bmap_insert<K: Hash + Eq, V, const N: UInt>(
  var m: BoundedMap<K, V, N>,
  k: K,
  val: V,
) -> V? ! CollErr
export fn bmap_get<K: Hash + Eq, V, const N: UInt>(m: BoundedMap<K, V, N>, k: K) -> V?

// Zone A fused |> pipeline combinators (Doc 43 §3.1 — zero heap alloc, BoundedFold)
export fn fold<T, Acc, const N: UInt>(xs: BoundedVec<T, N>, init: Acc, f: fn(Acc, T) -> Acc) -> Acc
export fn map<T, U, const N: UInt>(xs: BoundedVec<T, N>, f: fn(T) -> U) -> BoundedVec<U, N>
export fn filter<T, const N: UInt>(xs: BoundedVec<T, N>, pred: fn(T) -> Bool) -> BoundedVec<T, N>
export fn order_by<T, K: Ord, const N: UInt>(
  xs: BoundedVec<T, N>,
  key_fn: fn(T) -> K,
  dir: SortDir = .Asc,
) -> BoundedVec<T, N>
export fn limit<T, const N: UInt>(xs: BoundedVec<T, N>, n: U32) -> BoundedVec<T, N>
export fn split_at_mut<T>(var xs: Vec<T>, i: UInt, j: UInt) -> Unit ! CollErr when i != j
```

### 9. `std.err`
- **Zone:** `A` (`core_m0`, `#![no_std]`) · **Wheel:** `gift-core-axioms::err`
- **M36 Unification Delta:** Fixes illegal parameter type `res: T ! E` (`19_` L573) -> reified `res: Result<T, E>`; adds `CompensationExhausted` to `HaltReason` (Doc `41_` Law R2); lifts `lattice_join` over M35/M36 ACI error unions (`Ok ⊑ Fail<E1 | E2> ⊑ Cancel ⊑ Halt`).
```gift
export type ErrorCode = opaque Str<32>
export type SpanId = opaque U64
export type CancelReason = | UserRequested | DeadlineExceeded | LeaseRevoked | ParentFailed | RaceLost
export type HaltReason =
  | AssertViolation
  | TenantIsolationViolation
  | OpaqueAmbiguousHalt
  | CompensationExhausted
  | FatalInvariant

export type Outcome<T, E> =
  | Ok(T)
  | Fail(E)
  | Cancel(U64, CancelReason)
  | Halt(HaltReason)

export type IdempotencyState =
  | CommittedOk
  | CommittedFail
  | Compensated
  | Halted

export type ErrContext = {
  code: ErrorCode,
  span_id: SpanId,
  retryable: Bool,
}

export const fn error_code(raw: Str<32>) -> ErrorCode
export fn is_ok<T, E>(o: Outcome<T, E>) -> Bool
export fn is_halt<T, E>(o: Outcome<T, E>) -> Bool
export fn lattice_join<T, E1, E2>(a: Outcome<T, E1>, b: Outcome<T, E2>) -> Outcome<T, E1 | E2>
export fn context_attach<T, E>(res: Result<T, E>, ctx: ErrContext) -> T ! E

export spec ErrLaws(a: Outcome<Int, CoreErr>, h: HaltReason) {
  must is_halt(lattice_join(a, .Halt(h)))
}
```

### 10. `std.reflect` (`P3.75` Comptime-Only)
- **Zone:** `A` (`P3.75` air-gapped `gift-vm` Role 4, zero RTTI, +0 Wall 2 LOC) · **Wheel:** `gift-vm` (`GFVM1`)
- **M36 Unification Delta:** Uses `ByteSize` for `size_bytes`/`align_bytes`; replaces `is Err(.Foo)` with `.Err(.Foo)`; strips redundant `by smt`.
```gift
export type TypeKind = | Struct | Sum | Design | Primitive | Opaque
export type TypeInfo = {
  name: Str<128>,
  kind: TypeKind,
  size_bytes: ByteSize?,
  align_bytes: ByteSize?,
  is_opaque: Bool,
  contains_secret: Bool,
}
export type FieldInfo = {
  name: Str<64>,
  ty_name: Str<128>,
  wire_tag: U32?,
  is_var: Bool,
  is_secret: Bool,
  size_bytes: ByteSize?,
}
export type VariantInfo = {
  name: Str<64>,
  tag: U16,
  arity: UInt,
}

export type ReflectErr =
  | OpaqueTypeBlocked
  | SecretSizeOracleBlocked
  | RuntimeEscapeBlocked

export const fn type_info<T>() -> TypeInfo ! ReflectErr
export const fn fields_of<T>() -> Vec<FieldInfo> ! ReflectErr
export const fn variants_of<T>() -> Vec<VariantInfo> ! ReflectErr
export const fn size_of<T>() -> ByteSize ! ReflectErr
export const fn contains_secret<T>() -> Bool

export spec ReflectLaws {
  forbid "runtime_escape": runtime_reflection_escape
}
```

---

## Group 2 — Effects, Concurrency & Persistence (`dist_m2`, Modules 11–20)

### 11. `std.conc`
- **Zone:** `B` (`dist_m2`, `#![no_std]` SPSC core) · **Wheel:** `rtrb` + `crossbeam` + `SimRuntime`
- **M36 Unification Delta:** Flattens `! (E | ConcErr)` -> `! E | ConcErr`; migrates `Unit => ...` to `fn() -> ...`; strips redundant `by smt`.
```gift
export type TaskId = opaque U64
export type ScopeLease = opaque U64
export type SpscTx<T, const N: UInt> = opaque { cap: UInt }
export type SpscRx<T, const N: UInt> = opaque { cap: UInt }
export type MpmcTx<T> = opaque { channel_id: U64 }
export type MpmcRx<T> = opaque { channel_id: U64 }

export effect Conc {
  fn current_task() -> TaskId
  fn yield_now() -> Unit
  fn sleep(dur: Duration) -> Unit ! ConcErr
  fn register_lease(cleanup: fn() -> Unit) -> ScopeLease
}

export type ConcErr =
  | Cancelled(CancelReason)
  | TimedOut(Duration)
  | ChannelClosed
  | ChannelFull
  | ChannelEmpty
  | DeadlockDetected

export fn spsc_channel<T, const N: UInt>() -> (SpscTx<T, N>, SpscRx<T, N>)
export fn spsc_try_send<T, const N: UInt>(var tx: SpscTx<T, N>, item: T) -> Unit ! ConcErr
export fn spsc_try_recv<T, const N: UInt>(var rx: SpscRx<T, N>) -> T ! ConcErr

export fn mpmc_bounded<T>(cap: UInt) -> (MpmcTx<T>, MpmcRx<T>) with Conc
export fn mpmc_send<T>(tx: MpmcTx<T>, item: T) -> Unit ! ConcErr with Conc
export fn mpmc_recv<T>(rx: MpmcRx<T>) -> T ! ConcErr with Conc

export fn with_timeout<T, E>(dur: Duration, body: fn() -> T ! E) -> T ! E | ConcErr with Conc
```

### 12. `std.durable`
- **Zone:** `B` (`dist_m2`, `PersistedCps<S>` over `GSP2`) · **Wheel:** `gift-codegen-rust` + `gift-runtime` (`SimRuntime`)
- **M36 Unification Delta:** Integrates M35/M36 composable resilience handlers (`Retry`, `CircuitBreaker`, `Bulkhead`, `Hedge`, `ResilienceErr`) for left-to-right `with A + B + C { ... }` choreography (Doc `34_`/`41_`/`43_`); flattens `! (E | DurableErr)` -> `! E | DurableErr`; migrates `Unit => ...` to `fn() -> ...`.
```gift
export type WorkflowId = opaque Str<64>
export type FenceToken = opaque U64
export type E2Tier = | IdempotentE2 | ReconcilableE2 | OpaqueNonIdempotentE2

export type RetryPolicy = {
  max_attempts: U32,
  initial_backoff: Duration,
  max_backoff: Duration,
  jitter_seed: U64,
}

export type CircuitBreaker = opaque { name: Str<64> }
export type Bulkhead = opaque { name: Str<64>, max_concurrent: U32 }

export type CpsTenantHeader = {
  tenant_id: Str<64>,
  principal_id: Str<64>,
  role_tag: U32,
  mac_tag: BoundedBytes<32>,
}

export type DurableLease<out Role, Tenant> = opaque {
  workflow_id: WorkflowId,
  fence_token: FenceToken,
  header: CpsTenantHeader,
}

export type EscrowQuota<C: Currency> = opaque {
  quota_id: Str<64>,
  reserved: Money<C>,
}

export type ResilienceErr =
  | CircuitOpen(Str<64>)
  | BulkheadSaturated(Str<64>)
  | HedgeAllFailed(U32)
  | RetriesExhausted(U32)

export type DurableErr =
  | FenceTokenStale(FenceToken)
  | SignalTimedOut(Str<64>)
  | LeaseRevoked
  | RetryNonIdempotentForbidden
  | CompensateInTxForbidden
  | AmbiguousOpaqueHalt
  | CpsMigrationMismatch
  | ..ResilienceErr

export effect Durable {
  fn workflow_id() -> WorkflowId
  fn checkpoint<S: Codec>(label: Str<64>, state: S) -> Unit ! DurableErr
  fn await_signal<T: Codec>(signal_name: Str<64>, within: Duration) -> Untrusted<T> ! DurableErr
  fn retry_with<T, E>(policy: RetryPolicy, tier: E2Tier, op: fn() -> T ! E) -> T ! E | DurableErr
  fn compensate(undo: fn() -> Unit ! DurableErr) -> Unit ! DurableErr
}

// Composable Resilience Handler Constructors (`with A + B + C { ... }`, Doc 34 / Doc 41 / Doc 43)
export fn retry_exponential<T, E>(
  max: U32,
  base: Duration,
  max_backoff: Duration = 30s,
  body: fn() -> T ! E,
) -> T ! E | ResilienceErr with Durable + Clock

export fn retry_jittered<T, E>(
  max: U32,
  base: Duration,
  body: fn() -> T ! E,
) -> T ! E | ResilienceErr with Durable + Clock

export fn circuit_breaker_guard<T, E>(
  cb: CircuitBreaker,
  body: fn() -> T ! E,
) -> T ! E | ResilienceErr with Durable

export fn bulkhead_limit<T, E>(
  pool: Bulkhead,
  max_wait: Duration,
  body: fn() -> T ! E,
) -> T ! E | ResilienceErr with Durable + Clock

export fn hedge_after<T, E>(
  delay: Duration,
  max_hedges: U32,
  body: fn() -> T ! E,
) -> T ! E | ResilienceErr with Durable + Clock

export fn reverify_lease<Role>(header: CpsTenantHeader) -> DurableLease<Role, Tenant> ! DurableErr with Durable
export fn escrow_reserve<C: Currency>(key: Str<64>, amount: Money<C>) -> EscrowQuota<C> ! DurableErr with Durable
export fn escrow_commit<C: Currency>(lease: EscrowQuota<C>, actual: Money<C>) -> Unit ! DurableErr with Durable
export fn escrow_release<C: Currency>(lease: EscrowQuota<C>) -> Unit ! DurableErr with Durable
```

### 13. `std.db`
- **Zone:** `B` (`RelPlan` + `Db.tx`) / `C` (`sqlx` Postgres + `MemDb` DST) · **Wheel:** `sea-query` + `sqlx` + `MemDb`
- **M36 Unification Delta:** **Deletes** legacy `reload_state<D, S>`, `verify_version<D, S>`, and `state_payload()`. Locks compiler-synthesized `D.load<S>`, `D.load_any -> D<*>`, and linear `D.reenter<S>(stale, mode: ReenterMode = .StrictVersion) -> D<S> ! DbErr | StaleState with Db + Tenant` (`DbTxFrame ∈ Σ`). Separates `StaleState` from `DbErr`; adds `cache_err: Bool = false` (`IDEMP-1.b`); absorbs `Postgres`, `RelationalBackend`, and unified `|>` `RelPlan` combinators (`filter`, `map`, `join`, `group_by`, `agg`, `order_by`, `limit`, `all`) eliminating rogue `std.query`.
```gift
export type TxId = opaque Str<64>
export type Postgres = {}
export type Query<Row, B> = opaque { ast_hash: U64 }
export type RelPlan<Row, B> = opaque { ast_hash: U64 }
export type GroupedQuery<Key, Row, B> = opaque { ast_hash: U64 }
export type KeysetCursor<K: Ord + Codec> = opaque { after_key: K?, limit: U32 }
export type ReenterMode = | StrictVersion | LatestInState

export effect RelationalBackend<B>: !CPS {}
export coherent handle for RelationalBackend<Postgres> {}

export type KeysetPage<Row> = {
  items: Vec<Row>,
  next_cursor: Str<128>?,
  has_more: Bool,
}

// Separated from DbErr for clean M35/M36 ACI narrowing (Doc 41 Defect F-1)
export type StaleState = {
  entity_id: Str<64>,
  expected_version: U64,
  observed_version: U64,
}

export type DbErr =
  | NotFound(Str<64>)
  | IdempotencyCompensated(Str<64>)
  | IdempotencyPayloadMismatch(Str<64>)
  | IdempotencyInProgress(Str<64>)
  | UniqueViolation(Str<64>)
  | UnboundedQueryForbidden
  | RowLevelSecurityViolation
  | SerializationFailure
  | ConnectionUnavailable

export effect Db {
  fn tx<T, E>(
    idempotency: Str<64>,
    cache_err: Bool = false,
    body: fn() -> T ! E,
  ) -> T ! E | DbErr with Tenant
  fn read_snapshot<T, E>(body: fn() -> T ! E) -> T ! E | DbErr with Tenant
  fn exec_plan<Row: Codec, B: RelationalBackend>(plan: RelPlan<Row, B>) -> Vec<Row> ! DbErr with Tenant
  fn exec_keyset<Row: Codec, K: Ord + Codec, B: RelationalBackend>(
    plan: RelPlan<Row, B>,
    cursor: KeysetCursor<K>,
  ) -> KeysetPage<Row> ! DbErr with Tenant
}

// Unified |> RelPlan Quotation Combinators (Doc 43 §3.1 — Postgres + DuckDb + Tantivy)
export fn query<Row, B>() -> Query<Row, B>
export fn filter<Row, B>(q: Query<Row, B>, pred: fn(Row) -> Bool) -> Query<Row, B>
export fn map<Row, B, Out>(q: Query<Row, B>, proj: fn(Row) -> Out) -> Query<Out, B>
export fn join<L, R, K: Eq, B: RelationalBackend>(
  lhs: Query<L, B>,
  rhs: Query<R, B>,
  on_lhs: fn(L) -> K,
  on_rhs: fn(R) -> K,
) -> Query<(L, R), B>
export fn group_by<Row, B: RelationalBackend, Key: Eq + Ord>(
  q: Query<Row, B>,
  key_fn: fn(Row) -> Key,
) -> GroupedQuery<Key, Row, B>
export fn agg<Key, Row, B: RelationalBackend, Out>(
  gq: GroupedQuery<Key, Row, B>,
  reducer: fn(Key, Vec<Row>) -> Out,
) -> Query<Out, B>
export fn order_by<Row, B, K: Ord>(
  q: Query<Row, B>,
  key_fn: fn(Row) -> K,
  dir: SortDir = .Asc,
) -> Query<Row, B>
export fn limit<Row, B>(q: Query<Row, B>, n: U32) -> RelPlan<Row, B> ! DbErr
export fn all<Row: Codec>(plan: RelPlan<Row, Postgres>) -> Vec<Row> ! DbErr with Db + Tenant

// Compiler-Synthesized Persistent Design Lifecycle (for every `design D(id: Id) in Db`):
//   D.load<S>(id: Id) -> D<S> ! DbErr | StaleState with Db + Tenant
//   D.load_any(id: Id) -> D<*> ! DbErr with Db + Tenant
//   D.reenter<S>(stale: StaleView<D<S_prev>>, mode: ReenterMode = .StrictVersion)
//     -> D<S> ! DbErr | StaleState with Db + Tenant
//     [Static P2.0 precondition: active !CPS DbTxFrame in Sigma; linearly consumes `stale`]
```

### 14. `std.events`
- **Zone:** `B` (outbox/inbox) / `C` (`rdkafka`, `async-nats`, `aws-sdk-sqs`) · **Wheel:** `rdkafka` + `async-nats` + `SimEventBus`
- **M36 Unification Delta:** Adds `ApprovalToken` and `Events.await_approval` (used in Doc `45_` MP2); enforces Return-First & flat ACI error unions.
```gift
export type EventId = opaque Str<64>
export type TopicName = opaque Str<128>
export type OrderMode = | PerKey | Global | Unordered
export type ApprovalToken = opaque { approver_id: Str<64>, approved_at: WallTime }

export type CloudEvent<T: Codec> = {
  id: EventId,
  source: Str<128>,
  event_type: Str<128>,
  partition_key: Str<64>,
  schema_fp: U64,
  occurred_at: WallTime,
  payload: T,
}

export type WatermarkTracker = opaque { contiguous_seq: U64 }

export type EventErr =
  | SchemaGateRejected(U64)
  | DuplicateEvent(EventId)
  | ApprovalTimedOut(Str<64>)
  | ApprovalDenied(Str<64>)
  | BrokerUnavailable
  | PayloadTooLargeClaimCheckRequired
  | WatermarkGap(U64)

export effect Events {
  fn publish_outbox<T: Codec>(topic: TopicName, ev: CloudEvent<T>) -> Unit ! EventErr with Db + Tenant
  fn ack_inbox(id: EventId) -> Bool ! EventErr with Db + Tenant
  fn await_approval(key: Str<64>, within: Duration) -> ApprovalToken ! EventErr with Durable + Tenant
  fn send_dlt(topic: TopicName, raw: Untrusted<Bytes>, reason: Str<128>) -> Unit ! EventErr with Tenant
}

export fn make_event<T: Codec>(
  id: EventId,
  topic: TopicName,
  key: Str<64>,
  payload: T,
  now: WallTime,
) -> CloudEvent<T>
export fn schema_gate_decode<T: Codec>(
  raw: Untrusted<Bytes>,
  expected_fp: U64,
) -> Verified<CloudEvent<T>> ! EventErr
export fn watermark_advance(var w: WatermarkTracker, seq: U64) -> U64
```

### 15. `std.auth`
- **Zone:** `B` (Rank-2 `'t` capability flow) / `C` (OIDC, WebAuthn, SpiceDB/OpenFGA) · **Wheel:** `jsonwebtoken` + `openidconnect` + `spicedb-grpc-tonic`
- **M36 Unification Delta:** Fixes `effect RoleSpec<R>: !CPS`; renames `ROLE_LEVEL` -> `RoleLevel` (Law 7); exports `HttpRequest` ingress type (used by MP1/MP2/MP3 without needing a 31st `std.http` module); flattens `! (E | AuthErr)` -> `! E | AuthErr`; migrates `Unit => ...` to `fn() -> ...`.
```gift
export effect RoleSpec<R>: !CPS {
  const RoleLevel: U8
}

export type Guest = {}
export type Member = {}
export type TenantAdmin = {}
export type SystemAdmin = {}

export coherent handle for RoleSpec<Guest> {
  const RoleLevel: U8 = 1
}
export coherent handle for RoleSpec<Member> {
  const RoleLevel: U8 = 2
}
export coherent handle for RoleSpec<TenantAdmin> {
  const RoleLevel: U8 = 3
}
export coherent handle for RoleSpec<SystemAdmin> {
  const RoleLevel: U8 = 4
}

export type Principal<C> = opaque { subject_id: Str<64>, claims: C }
export type ZedToken = opaque Str<128>
export type AuthzProof<P, R> = opaque { zed_token: ZedToken }
export type AuthRequest = { bearer_token: Secret<Str<2048>>, source_ip: Str<45> }
export type HttpRequest = opaque {
  method: Str<16>,
  path: Str<256>,
  auth: AuthRequest,
  body: Untrusted<Bytes>,
}

export effect Session<out Role: RoleSpec> {
  fn principal_id() -> Str<64>
  fn role_level() -> U8
}

export effect Tenant {
  fn tenant_id() -> Str<64>
  fn zed_token() -> ZedToken
}

export type AuthErr =
  | Unauthenticated
  | TokenExpired(WallTime)
  | InsufficientRole(U8, U8)
  | PermissionDenied(Str<64>)
  | TenantBrandMismatch
  | ShadowedTenantForbidden
  | RoleEscalationForbidden

export fn authenticate<Role: RoleSpec, Out, E>(
  req: Untrusted<AuthRequest>,
  body: fn() -> Out ! E with Session<Role> + Tenant,
) -> Out ! E | AuthErr

export fn impersonate<Out, E>(
  target_tenant: Str<64>,
  reason: Str<128>,
  body: fn() -> Out ! E with Session<SystemAdmin> + Tenant,
) -> Out ! E | AuthErr with Session<SystemAdmin>

export fn check_rebac<P, R>(
  principal: Principal<P>,
  resource: R,
  relation: Str<32>,
  token: ZedToken,
) -> AuthzProof<P, R> ! AuthErr with Tenant
```

### 16. `std.crypto`
- **Zone:** `A` (`Secret<T>`, `blake3`, `sha2`, `subtle`, `zeroize`) / `C` (KMS/HSM `SecretSink`) · **Wheel:** `aws-lc-rs` + `blake3` + `sha2` + `subtle` + `zeroize`
- **M36 Unification Delta:** Aligns `spec` evidence (`by trust(reason: "...")`); preserves full Mode 3 TINI (`!Persist`, `!Observe`, `!ReflectLayout`).
```gift
export type Secret<T> = opaque T
export type Digest32 = opaque [U8; 32]
export type Nonce24 = opaque [U8; 24]
export type AeadCiphertext = opaque { nonce: Nonce24, ciphertext: Bytes }

export type CryptoErr =
  | AuthenticationTagFailed
  | InvalidKeyLength
  | KmsUnavailable
  | SecretLeakBlocked

export effect SecretSink {
  fn seal_with_kms(key_id: Str<64>, plaintext: Secret<Bytes>) -> Bytes ! CryptoErr
  fn unseal_with_kms(key_id: Str<64>, ciphertext: Untrusted<Bytes>) -> Secret<Bytes> ! CryptoErr
}

export fn secret_wrap<T>(val: T) -> Secret<T>
export fn secret_ct_eq<const N: UInt>(a: Secret<BoundedBytes<N>>, b: Secret<BoundedBytes<N>>) -> Bool
export fn blake3_hash<const N: UInt>(domain: Str<32>, data: BoundedBytes<N>) -> Digest32
export fn sha256<const N: UInt>(data: BoundedBytes<N>) -> Digest32
export fn aead_seal(
  key: Secret<Digest32>,
  nonce: Nonce24,
  aad: Bytes,
  plaintext: Secret<Bytes>,
) -> AeadCiphertext ! CryptoErr
export fn aead_open(
  key: Secret<Digest32>,
  aad: Bytes,
  box: Untrusted<AeadCiphertext>,
) -> Secret<Bytes> ! CryptoErr
```

### 17. `std.cache`
- **Zone:** `B` (`StaleMetaView<T, CacheMeta>`) / `C` (`moka`, `fred`, `singleflight-async`)
- **M36 Unification Delta:** Migrates `StaleCache<T>` to `StaleMetaView<T, CacheMeta>` (zero default type params); flattens `! (E | CacheErr)` -> `! E | CacheErr`; migrates `Unit => ...` to `fn() -> ...`.
```gift
export type CacheTag = opaque Str<64>
export type CacheMeta = {
  tag_gen: U64,
  ttl_remaining: Duration,
  source_node: Str<32>,
}
export type StaleCache<T> = StaleMetaView<T, CacheMeta>

export type CacheErr =
  | BackendUnavailable
  | SerializationFailed
  | StampedeAborted

export effect Cache {
  fn get<T: Codec>(key: Str<128>) -> StaleCache<T>? ! CacheErr with Tenant
  fn set<T: Codec>(key: Str<128>, val: T, ttl: Duration, tag: CacheTag) -> Unit ! CacheErr with Tenant
  fn invalidate_tag(tag: CacheTag) -> U64 ! CacheErr with Tenant
  fn singleflight<T: Codec, E>(
    key: Str<128>,
    ttl: Duration,
    loader: fn() -> T ! E,
  ) -> StaleCache<T> ! E | CacheErr with Tenant
}

export fn cache_is_fresh<T>(entry: StaleCache<T>, max_age: Duration, now: WallTime) -> Bool
export fn cache_value<T>(entry: StaleCache<T>) -> T
```

### 18. `std.ratelimit`
- **Zone:** `A` (pure GCRA math) / `B` (`RateLimit` effect) / `C` (`governor` + Valkey Lua)
- **M36 Unification Delta:** Unifies `gcra_step` with typed `MonoTime` / `Duration` (`QtyU64<NanoSec>`) eliminating raw nanosecond `U64` confusion; strips redundant `by smt`.
```gift
export type DegradeMode = | FailClosed | DegradeToLocal
export type RateQuota = {
  burst: U32,
  period: Duration,
  degrade: DegradeMode,
}
export type RateDecision =
  | Allowed(U32, MonoTime)
  | Limited(Duration)

export type RateErr =
  | StoreUnavailableFailClosed
  | InvalidQuota

export effect RateLimit {
  fn check(bucket_key: Str<128>, quota: RateQuota, cost: U32) -> RateDecision ! RateErr with Tenant
}

export fn gcra_step(
  tat: MonoTime,
  now: MonoTime,
  emission_interval: Duration,
  burst_offset: Duration,
) -> (Bool, MonoTime) ! Overflow

export spec RateLimitLaws(tat: MonoTime, now: MonoTime, e: Duration, b: Duration) {
  on gcra_step(tat, now, e, b) {
    must result.1 >= tat
  }
}
```

### 19. `std.flags`
- **Zone:** `B` (`eval_pinned` into `CpsFrameHeader.pinned_flags`) / `C` (`open-feature`)
- **M36 Unification Delta:** Aligns `spec` evidence to explicit `by dst`; zero syntax drift.
```gift
export type FlagKey<T> = opaque Str<64>
export type KillSwitch = opaque Str<64>
export type PinnedFlagSet = opaque { epoch: U64 }

export type FlagErr =
  | ProviderUnavailable
  | FlagTypeMismatch(Str<64>)

export effect Flags {
  fn eval_bool(key: FlagKey<Bool>, default: Bool) -> Bool with Tenant
  fn eval_pinned<T: Codec>(key: FlagKey<T>, default: T) -> T with Durable + Tenant
  fn is_killed(sw: KillSwitch) -> Bool
}

export const fn bool_flag(key: Str<64>) -> FlagKey<Bool>
export const fn kill_switch(key: Str<64>) -> KillSwitch
```

### 20. `std.cron`
- **Zone:** `A` (pure `CivilRecurrence`) / `B` (`Cron` CAS) / `C` (`jiff` + `croner`)
- **M36 Unification Delta:** Preserves UTC-anchor static ban (`E-CRON-UTC-RECURRENCE`) and 13-month virtual calendar DST verification.
```gift
export type OverlapPolicy = | SkipIfRunning | QueueOne | AllowConcurrent
export type MisfirePolicy = | FireOnce | CatchUpBounded(U32) | SkipMisfired

export type CivilRecurrence = opaque {
  minute: Str<32>,
  hour: Str<32>,
  day_of_month: Str<32>,
  month: Str<32>,
  day_of_week: Str<32>,
}

export type CronSchedule = {
  name: Str<64>,
  recurrence: CivilRecurrence,
  tz: TzId,
  disambiguation: Disambiguation,
  overlap: OverlapPolicy,
  misfire: MisfirePolicy,
}

export type CronErr =
  | UtcAnchorForbidden
  | InvalidCronExpression(Str<64>)
  | OccurrenceCasConflict(Digest32)

export effect Cron {
  fn schedule(spec_cfg: CronSchedule) -> Str<64> ! CronErr with Tenant
  fn next_fire_time(sched: CronSchedule, after: WallTime) -> WallTime ! CronErr
}

export const fn civil_cron(
  min: Str<32>,
  hr: Str<32>,
  dom: Str<32>,
  mon: Str<32>,
  dow: Str<32>,
) -> CivilRecurrence ! CronErr

export fn occurrence_id(
  sched_name: Str<64>,
  nominal_civil: CivilDateTime,
  tz: TzId,
) -> Digest32
```

---

## Group 3 — Data, Pipelines, Audit & Boundary (`host_rt`, Modules 21–30)

### 21. `std.search`
- **Zone:** `C` (`tantivy` / `meilisearch-sdk` / `opensearch`) / `B` (`RelPlan` query AST)
- **M36 Unification Delta:** Adds `Tantivy` backend tag, `HybridHit<Id>`, and M36 `|>` `RelPlan` search operators (`bm25`, `vector_knn`, `rrf_fuse`, `all`) matching Doc `43_` §3.1 and Doc `45_` MP3; uses 1-arg `StaleView<Untrusted<...>>`; strips redundant `by smt`.
```gift
export type Tantivy = {}
export type IndexName = opaque Str<64>

export type HybridHit<Id> = {
  id: Id,
  score: ScaledI64,
}
export type SearchHit<Doc> = {
  doc_id: Str<64>,
  score: ScaledI64,
  doc: Doc,
}
export type HybridQuery = {
  bm25_text: Str<512>,
  dense_vec: BoundedVec<F32, 1536>?,
  top_k: U32,
  rrf_k: U32,
}

export type SearchErr =
  | IndexNotFound(IndexName)
  | QueryTooComplex
  | BackendTimeout
  | TenantFilterMissing

export effect Search {
  fn hybrid<Doc: Codec>(
    index: IndexName,
    q: HybridQuery,
  ) -> StaleView<Untrusted<Vec<SearchHit<Doc>>>> ! SearchErr with Tenant
  fn index_doc<Doc: Codec>(index: IndexName, doc_id: Str<64>, doc: Doc) -> Unit ! SearchErr with Tenant
}

// Unified |> Tantivy RelPlan combinators (Doc 43 §3.1, Pre-RRF TEN-REL-2 pushdown)
export fn bm25<Row, const F: UInt>(
  q: Query<Row, Tantivy>,
  text: Untrusted<Str<512>>,
  fields: [Str<64>; F],
) -> Query<Row, Tantivy>

export fn vector_knn<Row>(
  q: Query<Row, Tantivy>,
  embedding: BoundedVec<F32, 1536>,
  k: U32,
) -> Query<Row, Tantivy>

export fn rrf_fuse<Row>(
  q: Query<Row, Tantivy>,
  k: U32 = 60,
) -> RelPlan<Row, Tantivy>

export fn search_all<Row: Codec, Id: Codec>(
  plan: RelPlan<Row, Tantivy>,
) -> StaleView<Untrusted<Vec<HybridHit<Id>>>> ! SearchErr with Search + Tenant

export fn rrf_fuse_scores(bm25_rank: U32, vec_rank: U32, k: U32) -> ScaledI64
```

### 22. `std.analytics`
- **Zone:** `C` (`duckdb` + `arrow` + `clickhouse` + `feldera/dbsp`) / `B` (`RelPlan`)
- **M36 Unification Delta:** Adds `DuckDb` backend tag implementing `RelationalBackend<DuckDb>` (so polymorphic `recent_open_tickets<B: RelationalBackend>` in Doc `45_` MP3 works seamlessly on both `Postgres` and `DuckDb`!); uses `ByteSize` for `scanned_bytes` / `MemoryBudgetExceeded`; uses `StaleMetaView<Untrusted<Vec<Row>>, OlapMeta>`.
```gift
export type DuckDb = {}
export coherent handle for RelationalBackend<DuckDb> {}

export type ParquetDataset = opaque Str<128>
export type MaterializedViewId = opaque Str<64>
export type OlapMeta = {
  snapshot_lsn: U64,
  scanned_bytes: ByteSize,
}
export type OlapView<T> = StaleMetaView<Untrusted<T>, OlapMeta>

export type AnalyticsErr =
  | DatasetNotFound(ParquetDataset)
  | MemoryBudgetExceeded(ByteSize)
  | ParquetCorrupt
  | OlapTimeout

export effect Analytics {
  fn query_olap<Row: Codec>(
    dataset: ParquetDataset,
    plan: RelPlan<Row, DuckDb>,
  ) -> OlapView<Vec<Row>> ! AnalyticsErr with Tenant

  fn dbsp_step<Row: Codec, Out: Codec>(
    view: MaterializedViewId,
    delta: Vec<Row>,
  ) -> StaleMetaView<Vec<Out>, OlapMeta> ! AnalyticsErr with Tenant
}

export fn olap_plan_bounded<Row>(
  q: Query<Row, DuckDb>,
  max_rows: U32,
) -> RelPlan<Row, DuckDb> ! AnalyticsErr
```

### 23. `std.cdc`
- **Zone:** `B` (dual-lane outbox + anti-resurrection LSN fence) / `C` (`pgoutput` / Debezium)
- **M36 Unification Delta:** Strips redundant `by smt`; preserves `TEN-REL-2` and GDPR anti-resurrection fence.
```gift
export type CdcLsn = opaque U64
export type CdcOp = | Insert | Update | Delete | GdprTombstone

export type CdcRecord<T: Codec> = {
  lsn: CdcLsn,
  tenant_id: Str<64>,
  table_name: Str<64>,
  op: CdcOp,
  payload: Untrusted<T>?,
  occurred_at: WallTime,
}

export type CdcErr =
  | ReplicationSlotMissing(Str<64>)
  | LsnResurrectionBlocked(CdcLsn)
  | DecodeFailed
  | StreamDisconnected

export effect Cdc {
  fn poll_batch<T: Codec>(
    slot: Str<64>,
    after_lsn: CdcLsn,
    max_items: U32,
  ) -> Vec<CdcRecord<T>> ! CdcErr with Tenant
  fn commit_lsn(slot: Str<64>, lsn: CdcLsn) -> Unit ! CdcErr with Tenant
  fn record_gdpr_fence(entity_id: Str<64>, fence_lsn: CdcLsn) -> Unit ! CdcErr with Db + Tenant
}

export fn is_lsn_fenced(record_lsn: CdcLsn, erasure_fence: CdcLsn) -> Bool

export spec CdcLaws(lsn: CdcLsn, fence: CdcLsn) {
  when lsn <= fence
  must is_lsn_fenced(lsn, fence)
}
```

### 24. `std.stream`
- **Zone:** `A` (bounded pull-stream & `Yield<T>`) / `C` (`GFCAS2` Merkle `CasStreamRef` 50GB+ $O(1)$-RAM)
- **M36 Unification Delta:** Unifies `total_bytes`, `expected_max_bytes`, `MaxBytesExceeded` to `ByteSize = QtyU64<Byte>`; flattens `! (E | StreamErr)` -> `! E | StreamErr`; migrates `(Acc, T) => Acc ! E` to `fn(Acc, T) -> Acc ! E`.
```gift
export type Stream<T> = opaque { handle_id: U64 }
export type CasStreamRef = opaque {
  root_hash: Digest32,
  total_bytes: ByteSize,
  chunk_count: U32,
}

export type StreamErr =
  | MerkleVerificationFailed(Digest32)
  | StreamAborted
  | MaxBytesExceeded(ByteSize)
  | UnexpectedEndOfStream

export effect Yield<T> {
  fn emit(item: T) -> Unit
}

export effect CasStream {
  fn open_read(cas_ref: CasStreamRef) -> Stream<Untrusted<Bytes>> ! StreamErr with Tenant
  fn open_write(expected_max_bytes: ByteSize) -> CasStreamRef ! StreamErr with Tenant
  fn write_chunk(cas_ref: CasStreamRef, chunk: Bytes) -> Unit ! StreamErr with Tenant
  fn seal_merkle(cas_ref: CasStreamRef) -> CasStreamRef ! StreamErr with Tenant
}

export fn stream_fold<T, Acc, E>(
  var s: Stream<T>,
  init: Acc,
  max_items: U64,
  f: fn(Acc, T) -> Acc ! E,
) -> Acc ! E | StreamErr
```

### 25. `std.reconcile`
- **Zone:** `A` (pure 4-class break classifier) / `B` (`Durable` 3-way Saga) / `C` (`csv`, `quick-xml`, `mt940`)
- **M36 Unification Delta:** Types `AutoRefundCapExceeded` with `Decimal<2>` / `I128` minor units; strips redundant `by smt`.
```gift
export type ReconcileWindow = {
  window_start: WallTime,
  window_end: WallTime,
  bank_file_sha256: Digest32,
  ledger_lsn: U64,
}

export type SettlementEntry<C: Currency> = {
  ext_ref: Str<64>,
  amount: Money<C>,
  settled_at: WallTime,
}

export type ReconcileBreak<C: Currency> =
  | TimingInTransit(Str<64>, Money<C>)
  | DuplicateCharge(Str<64>, Money<C>)
  | SilentReversal(Str<64>, Money<C>)
  | UnexplainedDrift(Str<64>, Money<C>)

export type ReconcileErr =
  | MalformedBankStatement(U64)
  | AutoRefundCapExceeded(I128)
  | SortMergeDiskExhausted
  | CurrencyMismatchInStatement

export effect Reconcile {
  fn parse_camt053<C: Currency>(
    cas_ref: CasStreamRef,
  ) -> Stream<Untrusted<SettlementEntry<C>>> ! ReconcileErr with Tenant
  fn parse_mt940<C: Currency>(
    cas_ref: CasStreamRef,
  ) -> Stream<Untrusted<SettlementEntry<C>>> ! ReconcileErr with Tenant
  fn parse_csv<C: Currency>(
    cas_ref: CasStreamRef,
  ) -> Stream<Untrusted<SettlementEntry<C>>> ! ReconcileErr with Tenant
}

export fn reconcile_idempotency_key(w: ReconcileWindow) -> Digest32
export fn classify_break<C: Currency>(
  ledger_amt: Money<C>?,
  gateway_amt: Money<C>?,
  bank_amt: Money<C>?,
  ext_ref: Str<64>,
) -> ReconcileBreak<C>?

export spec ReconcileLaws(amt: Money<Usd>, ext_ref: Str<64>) {
  must classify_break(.Some(amt), .Some(amt), .Some(amt), ext_ref) == .None
}
```

### 26. `std.bitemporal`
- **Zone:** `A` (pure interval math & `Pii`) / `B` (PG `tstzrange` / `WITHOUT OVERLAPS`, `GFSHRED1`)
- **M36 Unification Delta:** Adds `when self.valid_from < self.valid_until` refinement on `ValidRange`; strips redundant `by smt`.
```gift
export type ValidRange = {
  valid_from: WallTime,
  valid_until: WallTime,
} when self.valid_from < self.valid_until

export type BiTemporalRecord<T> = {
  valid_from: WallTime,
  valid_until: WallTime,
  tx_from: WallTime,
  tx_until: WallTime?,
  value: T,
}
export type BiTemporalLog<T> = opaque { entity_id: Str<64> }

export type Pii<T, Subject, Purpose> = opaque T
export type SealedPii<T, Subject, Purpose> = opaque { key_id: Str<64>, envelope: AeadCiphertext }
export type ErasureCert = opaque {
  subject_hash: Digest32,
  shredded_at: WallTime,
  fence_lsn: U64,
  cert_sig: BoundedBytes<64>,
}

export type BiTempErr =
  | InvalidTimeRange(WallTime, WallTime)
  | OverlappingValidInterval
  | SubjectAlreadyShredded
  | ErasureCertFailed

export effect BiTemporal {
  fn as_of<T: Codec>(
    entity_id: Str<64>,
    valid_at: WallTime,
    tx_at: WallTime,
  ) -> BiTemporalRecord<T>? ! BiTempErr with Db + Tenant
  fn append_version<T: Codec>(
    entity_id: Str<64>,
    range: ValidRange,
    val: T,
  ) -> Unit ! BiTempErr with Db + Tenant
  fn crypto_shred(subject_id: Str<64>) -> ErasureCert ! BiTempErr with Db + Tenant + SecretSink
}

export fn intervals_overlap(a: ValidRange, b: ValidRange) -> Bool
export fn seal_pii<T: Codec, S, P>(
  pii: Pii<T, S, P>,
  key: Secret<Digest32>,
  nonce: Nonce24,
) -> SealedPii<T, S, P> ! BiTempErr

export spec BiTemporalLaws(a: ValidRange, b: ValidRange) {
  must intervals_overlap(a, b) == intervals_overlap(b, a)
}
```

### 27. `std.audit`
- **Zone:** `A` (pure `GFAUDIT1` hash-chain step) / `B` (append-only `AuditChain<E>`)
- **M36 Unification Delta:** Strips redundant `by smt`; preserves `ObsSafe` compile-time secret firewall.
```gift
export type AuditSeq = opaque U64
export type AuditEntry<E: Codec> = {
  seq: AuditSeq,
  prev_hash: Digest32,
  entry_hash: Digest32,
  tenant_id: Str<64>,
  actor_id: Str<64>,
  occurred_at: WallTime,
  event: E,
}
export type AuditChain<E: Codec> = opaque { head_seq: AuditSeq, head_hash: Digest32 }

export type AuditErr =
  | HashChainBroken(AuditSeq)
  | AppendSinkUnavailable
  | NonObsSafeAuditEvent

export effect Audit {
  fn append<E: Codec + ObsSafe>(event: E) -> AuditEntry<E> ! AuditErr with Tenant
  fn verify_range<E: Codec>(from_seq: AuditSeq, to_seq: AuditSeq) -> Bool ! AuditErr with Tenant
}

export fn compute_entry_hash<E: Codec>(
  seq: AuditSeq,
  prev_hash: Digest32,
  tenant_id: Str<64>,
  occurred_at: WallTime,
  event: E,
) -> Digest32 ! AuditErr
export fn verify_chain_link<E: Codec>(prev: AuditEntry<E>, next: AuditEntry<E>) -> Bool
```

### 28. `std.ai`
- **Zone:** `C` (`reqwest`, `rmcp`, `pgvector`, `qdrant-client`, `SimLlm`) / `A` (deterministic airlock)
- **M36 Unification Delta:** Adds `Confidence` (`Decimal<4>` refined `[0.0000, 1.0000]`) and `AiAirlock` (used in Doc `45_` MP2); flattens `! (E | AiErr)` -> `! E | AiErr`; migrates `=>` callback to `fn(...)`.
```gift
export type ModelId = opaque Str<64>
export type PromptText = opaque Str<4096>
export type Confidence = Decimal<4> when self >= 0.0000 && self <= 1.0000

export type ToolCallSpec = {
  tool_name: Str<64>,
  args_cbor: Bytes,
  requires_hitl: Bool,
}
export type AgentProposal<T> = {
  proposal_id: Str<64>,
  model: ModelId,
  confidence: Confidence,
  structured: T,
  tool_calls: Vec<ToolCallSpec>,
}
export type HitlApproval = opaque { approver_id: Str<64>, approved_at: WallTime }

export type AiErr =
  | ModelTimeout
  | StructuredDecodeFailed
  | PolicyAirlockRejected(Str<64>)
  | HitlDenied
  | PromptInjectionDetected

export effect Ai {
  fn propose<T: Codec>(model: ModelId, prompt: PromptText) -> Untrusted<AgentProposal<T>> ! AiErr with Tenant
  fn request_hitl<T>(
    proposal: Untrusted<AgentProposal<T>>,
    reason: Str<128>,
  ) -> HitlApproval ! AiErr with Session<TenantAdmin> + Tenant
}

export effect AiAirlock: !CPS {
  fn verify_proposal<T, E>(
    raw: Untrusted<AgentProposal<T>>,
    min_confidence: Confidence,
    policy: fn(AgentProposal<T>) -> Bool ! E,
  ) -> Verified<AgentProposal<T>> ! E | AiErr
}

export fn validate_proposal<T, E>(
  raw: Untrusted<AgentProposal<T>>,
  policy: fn(AgentProposal<T>) -> Bool ! E,
) -> Verified<AgentProposal<T>> ! E | AiErr
```

### 29. `std.observe`
- **Zone:** `A` (`ObsSafe<T>`, `BoundedCardinality<T>`, `rtrb`) / `C` (`opentelemetry-rust`, `GFTREC01`)
- **M36 Unification Delta:** Renames `MAX_CARDINALITY` -> `MaxCardinality` (Law 7 `UpperIdent` compliance); migrates `Unit => T ! E` to `fn() -> T ! E`; adds `gauge`.
```gift
export effect ObsSafe<T>: !CPS {
  fn fmt_obs<const N: UInt>(val: T, var out: TextBuf<N>) -> Unit ! TextErr
}
export effect BoundedCardinality<T>: !CPS {
  const MaxCardinality: U32
}

export type MetricName = opaque Str<64>
export type LogLevel = | Trace | Debug | Info | Warn | Error

export type ObserveErr =
  | RingBufferDropped(U64)
  | SecretLeakBlocked
  | UnboundedCardinalityBlocked

export effect Observe {
  fn log<T: ObsSafe>(level: LogLevel, msg: Str<128>, fields: T) -> Unit
  fn span<T, E>(name: Str<64>, body: fn() -> T ! E) -> T ! E
  fn counter_inc<L: BoundedCardinality + ObsSafe>(name: MetricName, labels: L, delta: U64) -> Unit
  fn gauge(name: MetricName, value: I64) -> Unit
  fn record_flight_slice(tag: Str<32>) -> SpanId
}

export const fn metric_name(raw: Str<64>) -> MetricName
```

### 30. `std.plugin`
- **Zone:** `C` (`host_rt` sandboxed host extensions via `GFPLG1` / `wasmtime`)
- **M36 Unification Delta:** Unifies `max_slab_bytes` and `SlabOom` to `ByteSize = QtyU64<Byte>`; strips redundant `by smt`.
```gift
export type PluginId = opaque Str<64>
export type PluginVersion = { major: U16, minor: U16, patch: U16 }
export type FuelBudget = opaque U64

export type PluginManifest = {
  plugin_id: PluginId,
  version: PluginVersion,
  bytecode_sha256: Digest32,
  fuel_budget: FuelBudget,
  max_slab_bytes: ByteSize,
}

export type PluginErr =
  | FuelExhausted(FuelBudget)
  | SlabOom(ByteSize)
  | DigestMismatch(Digest32)
  | SandboxTrap(Str<64>)
  | PluginNotLoaded(PluginId)

export effect Plugin {
  fn invoke<In: Codec, Out: Codec>(
    manifest: PluginManifest,
    fn_name: Str<64>,
    input: In,
  ) -> Untrusted<Out> ! PluginErr with Tenant
  fn hot_reload(
    manifest: PluginManifest,
    artifact: Untrusted<Bytes>,
  ) -> Unit ! PluginErr with Session<TenantAdmin> + Tenant
}

export const fn fuel_budget(units: U64) -> FuelBudget
```

---

## Part 4: Mechanical Zero-Drift Verification & 25-Point Constitutional Sign-Off

### 4.1 Mechanical Self-Verification Across All 30 Unified Modules

| Verification Check (M36 Locked Rules `37_`–`45_`) | `19_...md` (Before) | `52_...md` (After) | Verdict |
| :--- | :---: | :---: | :---: |
| **1. Frozen stdlib module count (strictly 30, +0 new)** | 30 *(+5 rogue paths in `31_`/`45_`)* | **30 (0 rogue paths)** | **PASS** |
| **2. Global reserved words (strictly 30, +0 new)** | 30 | **30 (+0)** | **PASS** |
| **3. Pre-arrow `with Eff -> T ! E` (`E-SYN-PRE-ARROW-WITH`)** | 0 *(2 in sibling `34_`)* | **0** | **PASS** |
| **4. Parenthesized error unions `! (E \| Err)`** | 9 | **0** | **PASS** |
| **5. Legacy `T => U` function types in signatures** | 14+ | **0 (`fn(...) -> ...`)** | **PASS** |
| **6. Illegal `SCREAMING_SNAKE_CASE` with `_` (`E-LEX-CASE-VIOLATION`)** | 3 (`ISO_CODE`, `ROLE_LEVEL`, `MAX_CARDINALITY`) | **0** | **PASS** |
| **7. Missing type param on `effect` (`Currency`, `RoleSpec`)** | 2 | **0** | **PASS** |
| **8. Inline `;` inside `handle` blocks (`gift fmt` F1–F12)** | 5 | **0** | **PASS** |
| **9. Illegal fallible value param `res: T ! E`** | 1 (`context_attach`) | **0 (`Result<T, E>`)** | **PASS** |
| **10. Illegal default type parameter `StaleView<T, M = ()>`** | 1 | **0 (`StaleView<T>` + `StaleMetaView<T, M>`)** | **PASS** |
| **11. Legacy `reload_state` / `verify_version` / `state_payload()`** | 2 | **0 (`D.load<S>` / `D.load_any` / `D.reenter<S>`)** | **PASS** |
| **12. Redundant `by smt` (`W-FMT-REDUNDANT-BY-SMT`)** | 36 | **0** | **PASS** |
| **13. Unified `Qty<D, S>`, `DimCurrency<C>`, Torsors, `Str<M + N>`** | Partial / Un-unified | **100% Unified** | **PASS** |
| **14. Named arguments strictly `:` (`=` for default params only)** | Mixed across specs | **100% `:`** | **PASS** |

### 4.2 5-Dimension Pareto Rubric Scorecard (`00_SUPREME_AUDIT_CONSTITUTION.md` §2.3)

| Dimension | Score (0–10) | Hard Floor | Concrete Evidence |
| :--- | :---: | :---: | :--- |
| **1. Surface Beauty & Minimalism** | **9.8 / 10** | ≥ 8.0 | Flat ACI `! E \| Err`, zero `by smt` noise, zero `state_payload()`, direct `o.paid_at`, zero rogue modules. |
| **2. Expressive & Compositional Power** | **9.7 / 10** | ≥ 8.0 | Full `Qty<D, S>` dimensional algebra, Presburger `Str<M + N>` / `Matrix<R, C>`, 4-backend `\|>` `RelPlan`, composable `with A + B` resilience handlers. |
| **3. Formal Verification & Safety** | **9.9 / 10** | ≥ 8.5 | Covered-Type Coherence via `DimCurrency<C>`, linear `D.reenter<S>`, `IDEMP-1.b` wire safety, `0x08 EuclidScale` single-rounding, **+0 LOC Wall 2 TCB**. |
| **4. Runtime & Distributed Predictability** | **9.7 / 10** | ≥ 8.5 | Zero-cost phantom erasure for all dimensions/lengths, `TEN-REL-2` across Postgres/DuckDB/Tantivy, 1:1 `SimRuntime` DST parity. |
| **5. Ecosystem, Anti-NIH & Evolution** | **9.8 / 10** | ≥ 8.0 | Strictly 30 frozen modules (+0 new), 100% wheel-first Rust backing, `SchemaLens<Old, New>` integrated into `std.bytes`. |

### 4.3 Full 25-Law Supreme Audit Constitution Sign-Off (Milestone 37 — Doc `52_`)

| Laws | Pillar | Status | Verification Summary |
| :--- | :--- | :---: | :--- |
| **L01, L04, L05, L06, L07, L08** | I. Surface & Aesthetics | **PASS** | +0 global keywords (30), 0 `@`, 7 constructs, 100% `UpperIdent`/`LowerIdent` compliance (`IsoCode`, `RoleLevel`, `MaxCardinality`), `f<T>(x)` zero-turbofish. |
| **L11, L12, L13, L14, L20** | II. Formal Power & Verification | **PASS** | `QF_LIA` decidability boundary enforced (`E-IDX-NONLINEAR`), **+0 LOC Wall 2 `{syn, sha2}` TCB**, `Proven ≻ Dst ≻ Trust` lattice preserved, Mode 3 `Untrusted`/`Secret` intact, `Qty<D, S>` + `Money<C>` + `0x08 EuclidScale` exactness locked. |
| **L15, L16, L17, L18, L19** | III. Runtime & Distributed Safety | **PASS** | MVS-2A `var` exclusivity, linear `D.reenter<S>` + `D.load_any` + direct state-payload projection, 4-backend `\|>` `RelPlan`, Rank-2 `'t` `Session<out Role> + Tenant`, 4-Way Outcome Lattice + R1–R8 & `IDEMP-1.b` locked. |
| **L09, L10, L21, L22, L24** | IV. Ecosystem & Anti-NIH | **PASS** | Zero magic limits, strictly 30 frozen modules (+0 new), wheel-first Rust backing, `SchemaLens<Old, New>` rolling evolution, air-gapped `P3.75` `std.reflect`. |
| **L02, L03, L23, L25** | V. Knowledge & SSOT Integrity | **PASS** | Pure design only (0 `.rs` code), full rationale & drift ledger preserved, 100% aligned with `44_` 105-code `gift.diag.v1` catalog and `45_` MP1–MP5. |

### 4.4 SSOT Cross-Document Sync Targets (Law 25)
1. **`19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md`:** Superseded in-place by Part 3 of this specification (`52_...md`).
2. **`31_PARETO_DEPENDENT_DIMENSION_AND_UNITS_CALCULUS.md` (§3.2 L189):** Replace `std.units` with `std.num` + `std.money` + `std.time` + `std.bytes` and `Dimension<DimCurrency<C>>`.
3. **`45_M36_SYNCED_5_PRODUCTION_MASTERPIECES_AND_REF_CARD.md` (Imports):** Align prototype imports `std.schema` -> `std.core`/`std.bytes`, `std.query` -> `std.db`, `std.mem` -> `std.ops`, and `std.payments` -> workspace `payments` effect.
