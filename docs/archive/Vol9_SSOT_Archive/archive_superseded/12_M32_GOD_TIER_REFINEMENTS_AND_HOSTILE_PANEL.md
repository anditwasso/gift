# 12. Milestone 32: God-Tier Top-Level Design Refinements & Hostile Master Panel Locks

Milestone 32 stress-tested every surface micro-detail of Gift v1.0 across 10 independent tracks, culminating in a hostile review by 6 legendary language/systems authorities. Every lock below adds **zero new global keywords** and **+0 LOC to the Wall 2 TCB**.

## Track 1: Primitive, Built-in & Naming Uniformity Constitution
- **Lexer-Enforced Namespace Partition**:
  - `UpperIdent` (`[A-Z][A-Za-z0-9]*`, strict PascalCase, no `_`): 100% of Types, Effects, Designs, and Enum Constructors.
  - `LowerIdent` (`[a-z_][a-z0-9_]*`, snake_case): 100% of values, fields, functions, `on` transitions, and modules.
- **Canonical Built-ins**: `Unit` (`()`), `Never`, `Bool`, `Char`, `I8..I128`, `Int`, `U8..U128`, `UInt` (replaces `usize`/`uint`), `F32`, `F64`, `Decimal<S>`, `Wrap<U>`, `Sat<U>`, `Text`, `Str<N>` (replaces `BoundedStr<N>`), `Bytes`, `BoundedBytes<N>`, `[U8; N]`, `WallTime` (replaces `Instant`), `MonoTime`, `Duration`, `Option<T>` (`T?`, `Some`/`None`; `nil`/`null` banned via `E-LEX-NO-NIL`), `Result<T, E>`, `Vec<T>`, `BoundedVec<T, N>`, `Map<K, V>`, `BoundedMap<K, V, N>`, `Set<T>`, `BoundedSet<T, N>`, `Stream<T>`.
- **Literals & Units**: Contextual decimal literals (`10.50`, no `d` suffix); SI time suffixes `ns/us/ms/s/m/h` only (civil `d/w/mo/y` banned on `Duration`); IEC byte suffixes `B/KiB/MiB/GiB/TiB` only (`KB/MB/GB` banned).
- **Canonical `design` Layout**: Bare fields ONLY inside `design` (`state { ... }` permanently banned via `E-SYN-DESIGN-NO-STATE-BLOCK`, freeing `state` as an ordinary field name). Canonical order: bare fields & `#N: _` tombstones -> `states` -> `init` -> `fn` -> `on` -> inline `spec`.

## Track 2: Keyword & Operator Minimality Audit (Exact 30 Global Reserved Words)
- **2 Cuts from M30**:
  1. `loop` **DELETED**: unified into CFG false-edge-pruned `while true { ... }` (supports `break val` with exact `Never` divergence).
  2. `decide` **DEMOTED to strictly contextual**: only recognized in `Ident("decide") StrLit` or top-level `decide`, freeing `fn decide` / `let decide` in production code.
- **Frozen Global Reserved Budget = EXACTLY 30 (`28` syntax keywords + `2` bool literals)**:
  `use, type, effect, fn, handle, spec, design, export, as, let, var, if, else, match, in, for, while, break, continue, return, with, when, fail, catch, is, parallel, race, self, true, false`.
- **Banned Forever**: `@`, `?.`, `::`, `~`, `$`, `?:`, `++`, `--`, `+%`/`+|`, `+?=`, `|pat| expr` closures (Pratt `x => expr` only). Zero-clash 19-tier precedence table.

## Track 3: First-Class Typestate & Lifecycle Graphs Inside `design`
- Contextual `states { Draft -> Paid | Cancelled; Paid { paid_at: WallTime, tx_id: TxId } -> Shipped | Refunded; ... }` + `on ship(carrier: Carrier) -> TrackingId ! OrderErr from Paid -> Shipped { state = .Shipped { ... } }`.
- State-indexed types: `Order<Draft>`, `Order<Paid | Shipped>`, existential `Order` (`Order<_>`).
- Invalid state calls fail statically (`E-STATE-INVALID-CALL`); `Order.load<Paid>(id)?` narrows at Postgres decode; multi-source `from Paid | Shipped -> Refunded` projects field intersection (`tx_id`) as non-optional.
- Lowers to flat Zone A `core_m0` tagged union + Postgres `state_tag SMALLINT NOT NULL` with indexed `(tenant_id, state_tag, updated_at)` + `P2.5` $O(V+E)$ static reachability (`E-STATE-UNREACHABLE`) & deadlock-freedom (`E-STATE-DEAD-END`).

## Track 4: Zero-String Relational, Analytical & Search Queries
- Pure `|>` pipeline combinators (+0 keywords, +0 grammar productions, 100% LL(1)); composable `Query<Row, B> -> Query<Row, B>` fragments; `GroupedQuery<Key, Row, B>` makes SQL `GROUP BY` errors unrepresentable.
- `P3.5` pure-predicate quotation (`RelPlan<Row, B>`) compiles ONE unified query syntax to:
  1. Postgres SQL (`sqlx`/`sea-query` + mandatory `TenantCap` RLS),
  2. DuckDB Arrow/Parquet over `GFCAS2` returning `StaleView<Untrusted<T>>`,
  3. Tantivy / Hybrid BM25+Vector RRF (`std.search`),
  4. Zone A zero-alloc `BoundedFold` over `BoundedVec`/`BoundedMap`.

## Track 5: Macro-Free Safe Compile-Time Metaprogramming (`P3.75`)
- Contextual `const` modifier (`const fn`, `const let`, `const if`, `const for`, `const N`) evaluated at **`P3.75`** in air-gapped **`gift-vm` Role 4** (`with []` only, zero I/O/RCE, fuel-bounded, `SafeBumpSlab`, cached via `BLAKE3("GIFT:CONST:V1\0")`).
- Read-only comptime-only `std.reflect` (`type_info<T>()`, `fields_of<T>()`, `variants_of<T>()`) enforcing `opaque type` firewall (`E-REFLECT-OPAQUE-TYPE`), Mode 3 `Secret<T>` non-leakage (`E-IFC-SECRET-LEAK`), and zero RTTI (`E-REFLECT-RUNTIME-ESCAPE`).
- Total erasure before P6 SMT / P8 Wall 2 (**+0 LOC to Wall 2 TCB**).

## Track 6: Zero-Ceremony Algebraic-Effect Capability & Multi-Tenant Flow
- `effect Session<out Role: RoleSpec>` + `effect Tenant` + composite `Handler<Session<Role> + Tenant>` installed ONCE at the boundary via `with Auth.authenticate(req)? { ... }`.
- Rank-2 existential tenant brand `'t` (`ST`-style): non-shadowing `Tenant ∉ Δ` (`E-EFF-SHADOWED-TENANT`), brand non-escape (`E-EFF-TENANT-BRAND-MISMATCH`), covariant role attenuation (`E-EFF-ROLE-ESCALATION`), audited `with Tenant.impersonate(target, reason: "...")` for `Session<SystemAdmin>`, and `DurableLease<Role, Tenant>` re-validation on `PersistedCps` resume.
- Eliminates 100% of `ctx`/`actor`/`cap`/`shard` parameter threading with zero ambient global state and 100% DST mockability.

## Track 7: Unified Failure, Recovery, Retry, Timeout & Saga Algebra
- **4-Way Outcome Lattice**: `Ok(v) ⊑ Fail(e) ⊑ Cancel(tid, r) ⊑ Halt(h)`.
- **5-Level Idempotency Lattice**: `Pure ⊑ ReadOnly ⊑ Idempotent ⊑ Reconcilable ⊑ OpaqueNonIdem`.
- **8 Algebraic Laws (R1–R8)** & full 6×6 nesting matrix:
  - `Retry` wrapping `Db.tx` is canonical (`Db.tx` is outer `Idempotent`);
  - `Db.tx` wrapping `Retry`/`timeout` is static `E-EFF-CPS-IN-NONCPS`;
  - `Retry` or `compensate` wrapping `OpaqueNonIdempotentE2` is static `E-REC-RETRY-NON-IDEMPOTENT` / `E-REC-COMPENSATE-NON-IDEMPOTENT`;
  - `compensate` unmasks expired forward timeouts and runs under `[limits.saga]` budget;
  - `Halt` dominates `race` joins and freezes remaining `compensate` stack.

## Track 8: 500-Line File & 10-Engineer Code Review Stress Test
- **Zero Column Alignment Law**: Never vertically align `=`, `:`, `=>`, or `#N` across sibling lines -> guaranteed $O(1)$ diff locality.
- **300-LOC Domain Slice Convention**: Split large aggregates into `types.gift`, `order.gift`, `order_sim.gift`, `handlers.gift`.
- **10 Canonical `gift fmt` Rules (`F1`–`F10`)**: 4-group sorted `use` exploding at `>=4` items, 3-stage `fn`/`on` signature ladder, `by trust(...)` always on its own `+2` line, `{ ... }` match arms omit trailing comma.

## Track 9: 1-Page God-Tier Reference Card
- Delivered in `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md`, 100% synchronized with Tracks 1–10.

## Track 10: Hostile Master Panel Critique — 6 Surgical Locks
1. **Philip Wadler (Effects & Core $\lambda_{\text{Gift}}$)**:
   - Formalized `! E` as 0-shot `Fail<E>` row-effect; `Cont` is **affine-with-mandatory-cancel-finalizer** (`Abort(Cont)` unwinds LIFO `ScopeLease`/`CompensateFrame` on `fail`); implicit HOF row/error polymorphism for `map`/`filter`/`fold`.
2. **Tony Hoare (Verification & Frame Law)**:
   - Strict **Evidence Lattice (`Proven > Dst > Trust`)** banning `by smt` from importing weaker `by dst`/`by trust` assumptions (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`; Wall 2 records `VerifiedModulo`).
   - Structural **Frame Law** inside `design`: immutable bare fields vs `var` mutable fields let SMT prove unchanged fields automatically without manual frame annotations.
3. **Chris Lattner (Grammar & Syntax)**:
   - Extended $O(N)$ `FOLLOW_TYPE_ARGS` with binary/postfix ops (`+`, `-`, `*`, `==`, `&&`, `?`, `as`, `is`, `==>`) fixing `size_of<Header> + 16`.
   - Mandatory call-site `var` (`push(var buf, item)`) so mutation is always visible at call sites.
   - Purged all residual `?.`, `[T]`, `1:` doc drifts.
4. **Rich Hickey (Data & Wire Evolution)**:
   - Tier 2 per-field wire hash uses **local `wire_name` only**: `BLAKE3("GIFT:FIELD:V2\0" || wire_name)` + `schema.lock` (`E-WIRE-SCHEMA-DRIFT`) so moving files/modules never bricks persisted DB rows.
   - `spec unique` & `[storage.<D>.indexes]` auto-materialize indexed SQL columns alongside `state_cbor`.
5. **Niko Matsakis (MVS & Performance)**:
   - Disjoint-index `f(var xs[i], var xs[j])` lowers safely via `split_at_mut` (`E-MVS-ALIAS-INDEX`, zero `unsafe`).
   - `W-MEM-COW-QUADRATIC` catches $O(N^2)$ `CowArc` copy-on-write loop cliffs; `E-MVS-VAR-ESCAPE` & `E-MVS-PARALLEL-VAR-RACE` seal escaping/racy mutable refs.
6. **Stripe Principal Engineer (Production Ops)**:
   - First-class `with Db.tx(idempotency: cmd.key)` backed by `gift_idempotency` table (`W-IDEMP-MISSING`).
   - Currency-safe `Money<C: Currency>` (`std.money`, zero-cost phantom over `Decimal<C::SCALE>`).
   - 14-day `W-SPEC-TRUST-EXPIRING-SOON` warning + audited `gift build --emergency-hotfix --incident INC-...` logging `TrustExpiredOverride` to `GFAUDIT1`.
