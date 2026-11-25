# 76. v1.0 Irreversible Lock A12: Closure Capture Semantics, Escaping vs. Non-Escaping Closures & MVS-2A `var` Capture Rules

**Document ID:** `76_V1_LOCK_CLOSURE_CAPTURE_AND_ESCAPING_SEMANTICS.md`  
**Milestone:** Milestone 40 — Pure Design Only (Zero Rust Implementation)  
**Problem Solved:** **v1.0 Irreversible Class A12** — Closure Capture Semantics, Escaping vs. Non-Escaping Closures & MVS-2A `var` Capture Rules  
**ADR Lock:** `ADR-096` (Two-Discipline Closure Capture, Zero-Keyword Escape Classification, MVS-2A `var` Capture Exclusivity, `CowArc` Auto-Snapshot, Rank-2 `'t` & `StaleView` Non-Escape, and Zero-`unsafe` `Rust-0` Lowering)  
**Authoritative Cross-References:**
- `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution)
- `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Core $\lambda_{\text{Gift}}$ v2: `[T-VAR-NO-ESCAPE]`, `[T-PAR-DISJOINT]`, `TS-CPS-1..3`, `[TEN-AUTH-1]`, `[TEN-IMPERSONATE]`)
- `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` & `APPENDIX_A_FROZEN_EBNF.ebnf` (Pratt `x => expr` & 1-Level `_` Grammar)
- `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (Return-First `-> T ! E with Eff`, ACI `! E1 | E2`, Leijen Rows)
- `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (Orthogonal Diagnostic Constitution v2)
- `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (Salsa 2022 & Frozen 208-Byte `GFI1 v2` Wire Format)
- `49_LOWERING_MONOMORPHIZATION_EVIDENCE_AND_CPS_TRANSFORM.md` (`P3.5` `MonoKey`, Zero-Vtable Defunctionalization, CPS Transform)
- `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md` (Remy/Leijen Row Solver & ACI Unification)
- `58_ENGINEERING_DETAIL_PERSISTED_CPS_GSP2_POSTGRES_WIRE_AND_MIGRATION.md` (`GSP2` Frame Serialization & `CpsTenantHeader` MAC)
- `59_ENGINEERING_DETAIL_RELPLAN_QUERY_OPTIMIZER_AND_4BACKEND_COMPILATION.md` (`RelPlan` Pure Quotation & Zone A `BoundedFold`)
- `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` (MVS-2A Place Disjointness `P4.1`, `CowArc` Perceus-Lite `P4.3`, `T_b.3` Materialize-at-Use `CirClosureEnv`, Zero-`unsafe` `Rust-0` `P7`)
- `64_V1_LOCK_IMPLICIT_EFFECT_POLYMORPHISM_AND_CLOSURE_ERGONOMICS.md` (`ADR-083`: Implicit Row-Polymorphic HOFs & Explicit-Pure Callback Default)
- `69_V1_LOCK_VARIANCE_SUBTYPING_AND_EXISTENTIAL_SOUNDNESS.md` (`ADR-088`: `var` Invariance & Skolem-Safe Existentials)
- `70_V1_LOCK_PERSISTED_CPS_PARALLEL_RACE_COMPENSATE_SOUNDNESS.md` (`ADR-089`: `PersistedCps` × `parallel` × `race` × `compensate` Soundness)

**Constitutional Compliance Locks:**
- **+0 Global Keywords (Law 6):** Strictly within the 30 frozen global reserved words — zero `move`, zero `Fn`/`FnMut`/`FnOnce`, zero `ref`, zero `escaping`, zero `Send`/`Sync` surface keywords.
- **+0 `@` Attributes (Law 4):** `TokenKind::At` remains permanently banned (`E-LEX-NO-AT`) — zero `@escaping` or `@Sendable` annotations.
- **+0 Wall 2 TCB (Law 12):** `gift-verifier` remains strictly `{syn, sha2}` with **`+0` LOC** and **`+0` crates** — all Zone A closures are non-escaping and fully defunctionalized/inlined in `P3.5` before `P6`/`P7`.
- **Naming Constitution (Law 7):** `UpperIdent` (`PascalCase`, no `_`) for 100% of types, error rows (`..E`), effect rows (`..Eff`), and constructors; `LowerIdent` (`snake_case`) for 100% of values, fields, functions, and modules.
- **Cryptographic & Wire Separation (`HC-03` / `HC-09` / `NC-04`):** SHA-256 exclusively inside Wall 2 TCB, `GFI1 v2`, and `GFC1 v2`; BLAKE3 exclusively outside Wall 2 (`MonoKey`, `__gift_env_<blake3_8>`, `GFTSPAN2`, `GSP2`).

---

## 0. Executive Summary: Two Closure Disciplines, Zero Keyword Soup

Closure capture semantics are one of the most irreversible design locks in any systems or backend language. Once v1.0 ships, changing whether closures capture by reference, by value, or by shared heap cell breaks every existing codebase. Existing languages force an unhappy trilemma:

| Language | Immediate HOF Mutation (`total = total + x`) | Returning / Spawning a Closure | Safety & Concurrency Guarantee | Fatal Defect |
| :--- | :--- | :--- | :--- | :--- |
| **Rust** | `xs.iter().for_each(\|x\| total += x)` *(requires `impl FnMut`)* | `move \|\| ...` + `Arc::clone(&x)` boilerplate + `Box<dyn Fn(...) + Send + Sync + 'static>` | Memory- & data-race-safe | **4-way trait/keyword soup (`Fn`/`FnMut`/`FnOnce`/`move`)** + viral lifetime `'a` annotations + manual `let x = x.clone(); move \|\|` ceremony. |
| **Swift** | `xs.forEach { total += $0 }` *(non-escaping default)* | Requires explicit `@escaping` attribute + `@Sendable` + `[weak self]` capture lists | ARC heap allocation for escaping | **`@` attribute proliferation** (banned by Law 4) + hidden heap-boxed mutable capture cells causing subtle concurrency races. |
| **Go / JavaScript** | `forEach(func(x) { total += x })` | Implicitly heap-allocates captured variables as shared mutable cells | None for concurrent mutation | **Silent heap escape + data races** when goroutines capture mutable outer locals; incompatible with MVS-2A value semantics & Zone A zero-`alloc`. |
| **Java** | **Illegal** (`total` must be "effectively final"; forces `AtomicInteger` hack) | Captures final values only | Prevents local mutation | **Breaks idiomatic immediate accumulation** in `each`/`fold`/`with` blocks. |
| **Gift v1.0 Lock A12 (This Spec)** | **`var total = 0; xs \|> each(x => { total = total + x })`** *(0 keywords, 0 heap alloc, Zone A legal)* | **Auto-captures `let` by MVS-2A `Copy`/`CowArc` share (0 `move`!)**; statically bans `var` (`E-MVS-VAR-ESCAPE`), `StaleView`, and `'t` brand escape | **100% data-race-free, zero lifetimes, zero `unsafe`, tenant-isolated** | **Pareto-Optimal:** +0 keywords, +0 `@`, +0 Wall 2 TCB, 0 `rustc` borrow-checker leakage. |

### The Four Pillars of Lock A12

1. **Two Compiler-Classified Closure Disciplines (Zero Surface Ceremony):** Every closure (`x => expr` or 1-level `_`) is statically classified by `P1.2` + `P4.1` into either **Non-Escaping Immediate** (`NonEsc`) or **Escaping** (`Esc`) — with **zero** `@escaping`, **zero** `move`, and **zero** `Fn`/`FnMut`/`FnOnce` keywords.
2. **MVS-2A Exclusive-Place `var` Capture for Non-Escaping Closures:** Immediate closures passed to `map`, `filter`, `fold`, `each`, `with`, `Db.tx`, `retry_with`, or user non-escaping HOFs may transparently read outer `let` bindings **and** mutate outer `var` bindings (`var total = 0; xs |> each(x => { total = total + x })`) with **zero heap allocation**, **zero lifetimes**, and full MVS-2A alias/exclusivity checking (`E-MVS-SELF-ALIAS`, `E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`).
3. **Automatic `CowArc`/Value Capture + Triple Static Ban for Escaping Closures:** Closures returned from `fn`, stored in `Vec`/records, or spawned across `parallel` / `race` / `PersistedCps` automatically capture immutable `let` bindings by MVS-2A `CopyVal` or $O(1)$ `CowArc::clone` (or `LastUseMove` via `P4.3` Perceus-Lite) with **zero `move` keyword**, while statically banning:
   - Capturing any mutable `var` binding (**`E-MVS-VAR-ESCAPE`** with `MachineApplicable` snapshot patch `let snap_x = x`),
   - Capturing `StaleView<D<S>>` across escaping boundaries (**`E-STATE-STALE-ESCAPE`**), and
   - Capturing Rank-2 `'t`-branded values or `Tenant<'t>` across tenant boundaries (**`E-EFF-TENANT-BRAND-MISMATCH`**).
4. **Exact `T-LAMBDA` Effect/Error Flow & Zero-`unsafe` `Rust-0` Lowering:** Captured errors flow into the ACI `! E` channel, captured effects flow into the Leijen `with Eff` channel (building seamlessly on `ADR-083` Doc 64), and every closure lowers cleanly in `P3.5`–`P7` to `#![forbid(unsafe_code)]` `Rust-0` structs/loops/closures with **+0 LOC Wall 2 TCB** and **zero `rustc` NLL/borrow-checker errors**.

---

## 1. Exact Static Classification: Non-Escaping vs. Escaping Closures

Gift v1.0 eliminates `@escaping`, `move`, and `Fn`/`FnMut`/`FnOnce` by making **escape discipline** a deterministic property of a closure's dataflow sink, computed across `P1.2` (type & effect checking) and `P4.1` (MVS-2A escape & place analysis) and recorded in `GFI1 v2` for cross-module functions.

### 1.1 Formal Escape Discipline Lattice

Every closure node $c$ in `CIR` / `L1-MemIR` is assigned a 2-point escape discipline $\kappa(c) \in \{\text{NonEsc}, \text{Esc}\}$ with $\text{NonEsc} \sqsubset \text{Esc}$, and an invocation multiplicity $\mu(c) \in \{\text{Once}, \text{Multi}\}$ with $\text{Once} \sqsubset \text{Multi}$.

#### Definition 1.1 — Non-Escaping Immediate Closure ($\kappa(c) = \text{NonEsc}$)
A closure expression $c \equiv (\vec{x} \Rightarrow e)$ is classified as **`NonEsc`** if and only if **every** dataflow sink of $c$ satisfies one of the following four closed forms:

1. **Immediate Invocation:** `(x => e)(arg)` — invoked inline in the same expression.
2. **Non-Escaping HOF Parameter Position:** Passed directly as an argument to a parameter $p_i : \text{fn}(\vec{A}) \to B \mathbin{!} E \;\text{with}\; \text{Eff}$ whose resolved parameter flag has `PARAM_FLAG_ESCAPING == 0` — covering:
   - All `std.coll` combinators (`map`, `filter`, `fold`, `each`, `find`, `any`, `all`, `flat_map`, `zip_with`, `bvec_*`),
   - All lexical region & recovery combinators (`with`, `Db.tx`, `Observe.span`, `retry_with`, `catch_all`, `Option.map`, `Result.map`),
   - All `RelPlan` combinators (`std.db`, `std.analytics`, `std.search`, Zone A `BoundedFold`),
   - Any user-defined `fn` whose body never escapes $p_i$ (verified by `P4.1` intra-procedural escape analysis).
3. **Strictly Local `let` Alias:** Bound to a local `let f = (x => e)` where `f` is **only** called directly (`f(a)`) or forwarded to `NonEsc` parameter positions within the defining lexical block, and **never** flows into any `Esc` sink below.
4. **Scoped `with` Handler Body:** Inline handler expressions in `with HandleExpr { body }` (which execute strictly within the dynamic extent of the `with` block).

#### Definition 1.2 — Escaping Closure ($\kappa(c) = \text{Esc}$)
A closure expression $c$ is classified as **`Esc`** if **any** dataflow path from $c$ reaches any of the following five sinks:

1. **Return Sink:** Returned from an enclosing `fn`, `on` transition, or outer closure (`return c` or tail expression of a function body).
2. **Container / Aggregate Storage Sink:** Placed inside any data structure — `Vec<fn(...)>`, `BoundedVec<fn(...), N>`, `Map<K, fn(...)>`, `Option<fn(...)>`, `Result<fn(...), E>`, tuple, record literal `{ cb: c }`, enum constructor `.Handler(c)`, or `design` field.
3. **Outer `var` Assignment Sink:** Assigned to a `var` binding declared in an enclosing scope (`cb = c`) whose lifetime extends past the block defining $c$'s captured locals.
4. **Escaping Function Parameter Sink:** Passed to a callee parameter marked `PARAM_FLAG_ESCAPING == 1` in `GFI1 v2` (e.g., `Scheduler.after(5s, () => ...)`, `EventBus.subscribe(evt => ...)`, or any user `fn` that stores/returns/spawns its callback parameter).
5. **Concurrent / Durable Spawn Sink:** Spawned across a `parallel { ... }`, `parallel(limit: N, queue: Q) for ...`, `race { ... }`, or `PersistedCps` boundary (`Workflow.spawn(...)`, `Workflow.defer(...)`).
   - *Crucial Refinement for Structured `parallel`/`race` (`TEN-PAR-1`):* Structured `parallel` and `race` blocks are **Escaping with respect to `var` capture** (`E-MVS-VAR-ESCAPE` / `E-MVS-PARALLEL-VAR-RACE` — no shared mutable `var` across sibling tasks!) and **`StaleView` capture**, while remaining **Scope-Bounded with respect to ambient Rank-2 `'t` tenant brands** (because all sibling branches join before the enclosing `with Auth.authenticate` scope exits; §3.4).

### 1.2 Zero-Keyword Cross-Module Parameter Classification (`GFI1 v2`)

How does Gift determine whether a `fn(...)` parameter of an imported `export fn` or `effect` method is `NonEsc` vs. `Esc` **without** adding an `@escaping` attribute or `escaping` keyword?

| Declaration Kind | Parameter Escape Classification Rule (`P4.1` + `GFI1 v2`) | Separate Compilation & SemVer Behavior |
| :--- | :--- | :--- |
| **Top-level `fn` / `export fn` with direct `f: fn(...)` param** | **Body-inferred in `P4.1`:** `PARAM_FLAG_ESCAPING = 0` (`NonEsc`) if `f` is only invoked or forwarded to `NonEsc` callees; `PARAM_FLAG_ESCAPING = 1` (`Esc`) if `f` is returned, stored in a container/record, or spawned. | Recorded in `GFI1 v2` Section `0x0001` and hashed into `abi_hash` (Doc 48). Tightening a public `export fn` param from `NonEsc` (`0`) to `Esc` (`1`) is a tracked `GFI1 v2` breaking API delta (`gift check --semver`). |
| **Function param wrapped in a container (`cbs: Vec<fn(...)>`, `opt: fn(...)?`, `cfg: Hooks`)** | **Structurally `Esc` by type position** (`PARAM_FLAG_ESCAPING = 1`). | No body inspection needed; storing a closure in any container already makes it `Esc` at construction time. |
| **`effect` method (`effect Hook { fn on_event(cb: fn(Event) -> Unit) }`)** | Because `effect` declarations have no body, direct `fn(...)` parameters default to **`NonEsc` (`0`)** if the method returns a value that does not contain `fn(...)` and is not annotated by a structural container; if the `effect` intends to *store* callbacks beyond the call, it accepts a named record/wrapper type (`type EventHook = { run: fn(Event) -> Unit }`), which is **structurally `Esc` by construction** (`{ run: evt => ... }` is a record storage sink!). | **100% body-independent separate compilation with +0 keywords and +0 `@`!** Any `handle` implementing an `effect` method with a bare `fn(...)` parameter is checked by `P4.1` not to escape that parameter (`E-MVS-PARAM-ESCAPE-IN-HANDLER`). |

> **Why the Wrapper-Record Idiom for Escaping `effect` Callbacks Is Superior to `@escaping`:**  
> In 99% of `effect` methods (like `Db.tx(body: fn() -> T ! ..E with ..Eff)` or `Observe.span(name, body: fn() -> T ! ..E with ..Eff)`), the callback is non-escaping and users expect `var` capture to work seamlessly. In the rare 1% case where an `effect` registers a long-lived callback (e.g., an event bus or timer service), wrapping the callback in a nominal domain type (`type TimerJob = { run: fn() -> Unit with Log }`) both documents the lifecycle in the domain model and makes escape classification 100% structural and visible at the call site (`TimerJob { run: () => ... }`) with **zero keywords and zero `@` attributes**.

### 1.3 Invocation Multiplicity Classification ($\mu \in \{\text{Once}, \text{Multi}\}$)

Orthogonal to escape discipline, `P4.1` tracks whether a `NonEsc` parameter is invoked **at most once** (`PARAM_FLAG_MULTISHOT = 0`) or **zero-or-more times** (`PARAM_FLAG_MULTISHOT = 1`):

- **`Once` (`AtMostOnce`):** `with`, `Db.tx`, `Observe.span`, `catch_all`, `Option.map`, `Option.and_then`, `Result.map`, `Result.and_then`, or any user `fn` whose CFG invokes `f` on at most one execution path outside any loop (`for` / `while`).
- **`Multi` (`MultiShot`):** `map`, `filter`, `fold`, `each`, `find`, `any`, `all`, `flat_map`, `retry_with`, `bvec_*`, or any user `fn` that calls `f` inside a loop or more than once along any CFG path.
- **Safety Payoff:** Eliminates Rust's `FnOnce` vs. `FnMut` distinction completely! If a user writes `opt |> map(x => consume_lease(lease, x))`, `Option.map` is `Once` so it compiles cleanly; if they write `xs |> map(x => consume_lease(lease, x))`, `Vec.map` is `Multi` so `P4.1` emits **`E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`** pointing directly at `consume_lease(lease, x)`.

---

## 2. Non-Escaping Immediate Closures & MVS-2A `var` Capture Rules

Non-escaping closures provide full imperative ergonomics over local `var` bindings without sacrificing MVS-2A value semantics, memory safety, or Zone A zero-`alloc` guarantees.

### 2.1 Canonical Surface Ergonomics

```gift
// 1. Mutating an outer `var` inside `each` (0 keywords, 0 heap alloc, Zone A legal!)
export fn sum_positive(xs: Vec<Int>) -> Int {
  var total = 0
  xs |> each(x => {
    if x > 0 {
      total = total + x
    }
  })
  total
}

// 2. Mutating multiple outer `var` bindings + fallible effect inside `each`
export fn sync_ledger(
  entries: Vec<Entry>,
) -> (UInt, Decimal<2>) ! DbErr with Db + Observe {
  var applied: UInt = 0
  var volume = Decimal.zero()
  with Observe.span("sync_ledger") {
    entries |> each(e => {
      Db.insert_entry(e)?
      applied = applied + 1
      volume = volume + e.amount
    })?
  }
  (applied, volume)
}

// 3. Mutating an outer `var` inside `with Db.tx(...)` (1-shot NonEsc region)
export fn apply_batch(
  cmd: BatchCmd,
) -> UInt ! DbErr | DomainErr with Db + Tenant {
  var processed: UInt = 0
  with Db.tx(idempotency: cmd.key) {
    for item in cmd.items {
      process_item(item)?
      processed = processed + 1
    }
  }
  processed
}

// 4. Mutating a nested field of an outer `var` struct inside `fold` / `each`
export fn tally_metrics(events: Vec<Event>, var stats: Stats) {
  events |> each(ev => {
    stats.count = stats.count + 1
    if ev.is_error {
      stats.errors = stats.errors + 1
    }
  })
}
```

### 2.2 The Four MVS-2A Exclusive-Place Laws for Non-Escaping Closures (`[MVS-CAP-1..4]`)

Every non-escaping closure $c$ passed to a HOF call `h(a_1, ..., c, ..., a_k)` is validated in `P4.1` (`gift-memir`) against four laws using the exact place-projection disjointness lattice (`alias_rel(p, q, Φ)`) from Doc 60 §1.1:

| Law ID | Formal Requirement (`P4.1`) | Diagnostic on Violation | Example |
| :--- | :--- | :--- | :--- |
| **`[MVS-CAP-1]`** | **Disjoint Capture vs. Call Arguments:** For every outer `var` place $p \in \text{Writes}(c)$ captured mutably by $c$, and every sibling argument place $q \in \text{Places}(a_j)$ ($j \neq c$) read or written by the HOF call `h(...)`: `alias_rel(p, q, Φ) == Disjoint`. | **`E-MVS-SELF-ALIAS`** | **Banned:** `xs \|> each(x => { push(var xs, x) })` (cannot mutate `xs` while `each` iterates `xs`!).<br>**Banned:** `run_with(var total, () => { total = total + 1 })`. |
| **`[MVS-CAP-2]`** | **Disjoint Multi-Closure Captures:** If a single call `h(..., c_1, ..., c_m)` takes multiple non-escaping closures, for all $r \neq s$: $\text{Writes}(c_r)$ must be `Disjoint` from $\text{Reads}(c_s) \cup \text{Writes}(c_s)$. Distinct struct fields (`stats.ok` vs `stats.err`) are `Disjoint` and **legal**! | **`E-MVS-SELF-ALIAS`** | **Legal:** `bimap(p, x => { s.a = s.a + x }, y => { s.b = s.b + y })`.<br>**Banned:** `bimap(p, x => { total = total + x }, y => { total = total + y })`. |
| **`[MVS-CAP-3]`** | **Place-Granularity Minimal Capture:** `P4.1` captures at the **deepest static place projection** (`stats.count`, not all of `stats`!), matching Rust 2021+ disjoint-field capture semantics without exposing lifetimes. Thus `stats.errors` can still be read as an immutable sibling argument while `stats.count` is captured mutably by the closure! | *(Enables maximum ergonomics)* | **Legal:** `apply(stats.errors, () => { stats.count = stats.count + 1 })`. |
| **`[MVS-CAP-4]`** | **Multiplicity-Safe Linearity:** If $\mu(c) = \text{Multi}$, then $c$ MUST NOT move/consume any linear/affine outer place (`OneShotLease`, `ScopeLease`, `StaleView.reenter`, affine `Cont`). If $\mu(c) = \text{Once}$, $c$ may consume a linear outer place at most once along every CFG path inside $c$. | **`E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`** | **Legal:** `opt \|> map(x => consume(lease, x))`.<br>**Banned:** `xs \|> each(x => consume(lease, x))`. |

### 2.3 Immutable `let` Capture Inside Non-Escaping Closures

Inside a `NonEsc` closure, outer immutable `let` bindings are captured by **shared read-only borrow** (`&'a T` in `Rust-0`, or `Copy` for scalars $\le 16\text{B}$):
- **Zero `CowArc::clone` atomic increments** — reading an outer `let config: AppConfig` inside `xs |> map(x => apply(config, x))` incurs **0 atomic operations** and **0 heap allocations**.
- **No `W-MEM-COW-QUADRATIC` hazard** — because borrowing `&T` leaves `CowArc`'s abstract uniqueness state $\sigma[\text{config}]$ unchanged (Doc 60 §2.1).
- **Zone A `core_m0` Legal:** Non-escaping closures with both `let` and `var` captures allocate **0 bytes** on the heap and are 100% legal inside Zone A `core_m0` (`bvec_each`, `bvec_map`, `bvec_fold`).

---

## 3. Escaping Closures: Automatic `CowArc`/Value Capture & Triple Static Ban

When a closure escapes its defining lexical scope ($\kappa(c) = \text{Esc}$), MVS-2A enforces strict value-semantic ownership so that escaping closures are always **self-contained, `'static`-free of dangling stack borrows, data-race-free, and tenant-isolated** — with **zero `move` keyword**.

### 3.1 Automatic Value-Copy / `CowArc` Share Capture for `let` Bindings (Zero `move`!)

For every immutable outer `let` binding $y \in \text{fv}(e)$ captured by an escaping closure $c$:

| Type Category of Outer `let y: T` | Capture Lowering (`P4.3` + `P7`) | Outer `y` Still Usable After Closure Creation? | Runtime Cost |
| :--- | :--- | :---: | :--- |
| **`Copy` Scalar / Small Aggregate** (`Int`, `Decimal<S>`, `Bool`, `WallTime`, `UserId`, `Copy` structs $\le 64\text{B}$) | Bitwise `CopyVal` into `__gift_env` struct | **Yes** | $O(1)$ register/stack copy |
| **Zone B `CowArc`-Backed Value** (`Text`, `Vec<T>`, `Map<K, V>`, `Bytes`, large records/enums) — **`y` live after closure** | Automatic $O(1)$ `CowArc::clone(&y)` into `__gift_env` | **Yes** *(zero `let y2 = y.clone(); move \|\|` boilerplate!)* | $O(1)$ atomic refcount inc (~3 ns) |
| **Zone B `CowArc`-Backed Value** — **`y` dead after closure (`y ∉ live_after`)** | **`P4.3` Perceus-Lite `LastUseMove`** (`y` moved directly into `__gift_env`) | N/A (last use) | **0 ns / 0 atomic ops** |
| **Zone A `no_alloc` Fixed Value** (`BoundedVec<T, N>`, `Str<N>`) | Value copy into owned `__gift_env` (only if escaping closure is returned by value without heap boxing; `Box`/`Arc` banned in Zone A via `MEM-I4`) | **Yes** | Stack copy (checked against 16 KiB Wall 2 stack bound) |

```gift
// Zero `move`, zero `.clone()`, outer `prefix` remains usable!
export fn make_tagger(prefix: Text) -> fn(Text) -> Text {
  let normalized = prefix.trim()
  let tagger = msg => "{normalized}: {msg}"
  // `normalized` is STILL usable here if needed — `CowArc::clone` is automatic!
  tagger
}

// Structured `parallel` automatically shares immutable `let` config across tasks
export fn fetch_all(
  ids: Vec<UserId>,
  base_url: Text,
) -> Vec<Profile> ! HttpErr | CancelReason with Http {
  parallel(limit: 8) for id in ids {
    Http.get("{base_url}/users/{id}")?   // `base_url` auto-captured via O(1) CowArc share!
  }
}
```

### 3.2 Ban #1: Mutable `var` Capture in Escaping Closures (`E-MVS-VAR-ESCAPE`)

> **Normative Law `[CAP-NO-VAR-ESCAPE]`:** An escaping closure ($\kappa(c) = \text{Esc}$) MUST NOT reference any outer `var` binding — **neither to write it nor to read it**.
> $$\kappa(c) = \text{Esc} \implies \text{fv}(c) \cap \text{VarPlaces}(\Gamma) = \emptyset$$

**Why Banning *Both* Writes AND Reads of Outer `var` Is Essential:**
1. **Write Ban (No Hidden Shared Mutable Cells):** Mutating an outer `var` from a returned or spawned closure would violate MVS-2A (turning a value-semantic local into a hidden reference-counted mutable cell) and introduce data races across `parallel`/`race`.
2. **Read Ban (Eliminating the Go/JS Stale-vs-Live Capture Trap):** If `var i = 0; push(var cbs, () => i); i = 1;` were allowed, readers would be forced to guess whether the closure captured `0` (snapshot at creation) or `1` (live reference). Requiring an explicit `let snap = i` makes the snapshot point 100% explicit, readable, and deterministic.

#### `MachineApplicable` Diagnostic Patches for `E-MVS-VAR-ESCAPE`

| Violation Pattern | Emitted Diagnostic | `MachineApplicable` Fix / Guidance |
| :--- | :--- | :--- |
| **Pattern A: Escaping closure only *reads* outer `var x`** | `E-MVS-VAR-ESCAPE` (`sub_kind = VarReadInEscapingClosure`) | **`MachineApplicable` patch:** Insert `let snap_x = x` immediately before the closure (or inside the loop body) and replace `x` with `snap_x` inside the closure. |
| **Pattern B: Escaping closure *mutates* outer `var x` inside `parallel` / `race`** | `E-MVS-VAR-ESCAPE` + secondary `E-MVS-PARALLEL-VAR-RACE` | Suggests returning per-task values from `parallel` and aggregating with `fold` / `sum`, or coordinating through `std.conc.Channel<T>` / `Db.tx`. |
| **Pattern C: Returned or stored closure *mutates* outer `var x`** | `E-MVS-VAR-ESCAPE` (`sub_kind = VarWriteInEscapingClosure`) | Suggests lifting mutable state into an explicit `var` parameter `(var state, arg) => ...` or encapsulating it in a `design` entity. |

```gift
// REJECTED with E-MVS-VAR-ESCAPE:
var threshold = 100
let pred = x => x > threshold          // error[E-MVS-VAR-ESCAPE]: escaping closure captures `var threshold`
push(var filters, pred)

// MachineApplicable auto-fix applied:
var threshold = 100
let snap_threshold = threshold         // explicit immutable snapshot!
let pred = x => x > snap_threshold     // OK: captures `let snap_threshold` by value
push(var filters, pred)
```

### 3.3 Ban #2: `StaleView<D<S>>` Capture Across Escaping Boundaries (`E-STATE-STALE-ESCAPE`)

By `TS-CPS-2` (Doc 20 §3.3, Doc 60 §3.4), any persistent `design` handle $D\langle S \rangle$ surviving a `PersistedCps` yield automatically decays to `StaleView<D<S>>` (integrity $\iota = \text{StaleView}$, linear reentry via `D.reenter<S>` or `D.verify_version` inside `Db.tx`).

> **Normative Law `[CAP-NO-STALEVIEW-ESCAPE]`:** An escaping closure ($\kappa(c) = \text{Esc}$) MUST NOT capture any binding $y$ whose type contains `StaleView<T>` (recursively via `contains_stale_view(T)`):
> $$\kappa(c) = \text{Esc} \implies \forall y \in \text{fv}(c).\; \neg\text{contains\_stale\_view}(\Gamma(y))$$

- **Why:** Allowing a `StaleView<D<S>>` to escape into a returned closure, stored callback, `parallel` worker, or nested `PersistedCps` frame would detach the stale snapshot from its linear re-verification obligation and risk silent TOCTOU decisions based on unverified database state.
- **What IS Legal:**
  - Reading immutable scalar fields (`let id = stale.id; let ver = stale.version`) into plain `let` bindings and capturing those plain `let` values in an escaping closure.
  - Reading `stale` inside a **Non-Escaping** immediate closure (`xs |> each(x => log(stale.id, x))`).
  - Re-verifying `stale` inside a **1-shot Non-Escaping** `Db.tx` block (`with Db.tx(idempotency: k) { let fresh = Order.verify_version(stale)?; ... }`).
- **Diagnostic:** **`E-STATE-STALE-ESCAPE`** (`P4.1`) with a `MachineApplicable` suggestion to either re-verify inside `Db.tx` (`let fresh = D.verify_version(stale)?`) or project the needed immutable scalar field (`let order_id = stale.id`) before the closure.

### 3.4 Ban #3: Rank-2 `'t`-Branded Values Across Tenant Boundaries (`E-EFF-TENANT-BRAND-MISMATCH`)

Under `ADR-018` and Doc 20 §3.4 (`[TEN-AUTH-1]`, `[TEN-IMPERSONATE]`), `with Auth.authenticate(req)? { ... }` and `with Tenant.impersonate(target, reason: "...") { ... }` introduce a fresh Rank-2 existential skolem brand `'t` that tags `Tenant<'t>`, `Session<'t, Role>`, `Query<'t, Row, B>`, and any tenant-scoped handle.

> **Normative Law `[CAP-NO-BRAND-ESCAPE]`:** For any closure $c$ with captured environment $C$ and effect row $\text{Eff}_{\text{clo}}$, let its free brand set be:
> $$\text{fbv}(c) = \bigcup_{y \in C} \text{fbv}(\Gamma(y)) \;\cup\; \text{fbv}(\text{Eff}_{\text{clo}})$$
> Every skolem brand $'t \in \text{fbv}(c)$ MUST remain strictly within the lexical scope $\Delta_{\text{target}}$ of the target sink receiving $c$:
> $$\text{fbv}(c) \subseteq \Delta_{\text{target}}$$

| Scenario | $\text{fbv}(c) \subseteq \Delta_{\text{target}}$? | Verdict | Rule / Diagnostic |
| :--- | :---: | :---: | :--- |
| Returning `() => Db.load_order(id)?` (which captures `with Tenant<'t>`) from `with Auth.authenticate(req)? { ... }` | **No** (`'t ∉ Δ_outer`) | **Rejected** | **`E-EFF-TENANT-BRAND-MISMATCH`** (`[TEN-AUTH-1]`) |
| Storing a `Query<'t, Order, Pg>`-capturing closure into a module/outer `Vec` or `Cache` | **No** (`'t ∉ Δ_outer`) | **Rejected** | **`E-EFF-TENANT-BRAND-MISMATCH`** |
| Returning a closure created inside `with Tenant.impersonate(t2, reason: "...") { ... }` to the enclosing admin scope `'t_admin` | **No** (`'t_imp ∉ {'t_admin}`) | **Rejected** | **`E-EFF-TENANT-BRAND-MISMATCH`** (`[TEN-IMPERSONATE]`) |
| Spawning `parallel { Db.load_a(id)?, Db.load_b(id)? }` **inside** `with Auth.authenticate(req)? { ... }` | **Yes** (`'t ∈ Δ_par_join`) | **Legal** | **`TEN-PAR-1`** (structured join guarantees all child tasks finish before `'t` exits!) |
| Returning an effectful closure `fn(OrderId) -> Order ! DbErr with Db + Tenant` that does **not** capture a specific `'t`-branded local (its `Tenant` requirement is abstract/caller-supplied!) | **Yes** ($\text{fbv}(c) = \emptyset$) | **Legal** | Caller supplies its own active `Tenant<'t_caller>` when invoking the closure! |
| Crossing a `PersistedCps` durable yield inside a `Tenant<'t>` scope | Handled by `CpsTenantHeader` MAC + `DurableLease.reverify()` | **Legal** *(for inlined CPS frames)*; **Banned** for raw `'t`-capturing escaping closures | **`TEN-CPS-3`** (Doc 58 / Doc 70) & **`E-EFF-TENANT-BRAND-MISMATCH`** |

### 3.5 Additional Mode 3 & Linear Guards on Escaping Closures

1. **Scoped Linear Handles (`OneShotLease`, `ScopeLease`, `Db.tx` transaction guard):** Permanently marked `!Escape`. Capturing them in an escaping closure emits **`E-MEM-LINEAR-ESCAPE`** (`P4.1`).
2. **Confidentiality (`Secret<T>`):** An escaping closure *may* capture `Secret<T>` in RAM (preserving `Secret<T>` confidentiality taint on the closure type so it remains `!Display`, `!Debug`, `!Codec`, `!Persist`), but attempting to serialize such a closure into a `PersistedCps` `GSP2` frame or log it is rejected with **`E-IFC-SECRET-LEAK`**.

---

## 4. Formal Typing Rule `T-LAMBDA` (Effect, Error, Capture & Escape Soundness)

We extend Core $\lambda_{\text{Gift}}$ v2 (Doc 20 §3) and Doc 64 §2.3 (`[T-CLOSURE-CHECK]`) with the complete unified typing rule **`[T-LAMBDA]`** governing closure capture, escape discipline, error flow, effect flow, linearity, and Rank-2 tenant brand confinement.

### 4.1 Typing Judgments & Contexts

- $\Gamma$: local value environment mapping each binding $y$ to $(T_y, m_y, \ell_y)$ where:
  - $m_y \in \{\text{Let}, \text{Var}\}$ is mutability,
  - $\ell_y \in \{\text{Un}, \text{Lin}\}$ is linearity (`Lin` for `OneShotLease`, `ScopeLease`, `StaleView`, affine `Cont`).
- $\Delta$: active Rank-2 existential tenant skolem brand set (`{'t_1, ...}`).
- $\mathcal{E}_{\text{ctx}}$: enclosing ACI error union (`! E`).
- $\mathcal{R}_{\text{ctx}}$: enclosing Leijen effect row (`with Eff`).
- $\kappa \in \{\text{NonEsc}, \text{Esc}\}$: escape discipline determined by the sink (§1.1).
- $\mu \in \{\text{Once}, \text{Multi}\}$: invocation multiplicity determined by the sink (§1.3).
- $\Delta_{\text{target}} \subseteq \Delta$: brand scope of the sink ($\Delta_{\text{target}} = \Delta$ for `NonEsc` and structured `parallel`/`race`; $\Delta_{\text{target}} = \Delta_{\text{outer}}$ for closures escaping an existential scope).

### 4.2 Helper Predicates

1. **Free Captured Bindings:**
   $$C = \text{fv}(e) \setminus \{x_1, \dots, x_n\}, \qquad C_{\text{let}} = \{y \in C \mid m_y = \text{Let}\}, \qquad C_{\text{var}} = \{y \in C \mid m_y = \text{Var}\}$$
2. **Escape-Safe Environment Projection (`cap_env`):**
   $$\text{cap\_env}(\Gamma, C, \kappa) = \{ y : (T_y, m_y, \ell_y) \in \Gamma \mid y \in C \}$$
   subject to:
   - **If $\kappa = \text{Esc}$:**
     - $C_{\text{var}} = \emptyset$ *(else `E-MVS-VAR-ESCAPE`)*
     - $\forall y \in C_{\text{let}}.\; \neg\text{contains\_stale\_view}(T_y)$ *(else `E-STATE-STALE-ESCAPE`)*
     - $\forall y \in C_{\text{let}}.\; \ell_y = \text{Un}$ *(else `E-MEM-LINEAR-ESCAPE`)*
     - $\text{fbv}(\{T_y \mid y \in C_{\text{let}}\}) \subseteq \Delta_{\text{target}}$ *(else `E-EFF-TENANT-BRAND-MISMATCH`)*
   - **If $\kappa = \text{NonEsc}$:**
     - Both $C_{\text{let}}$ and $C_{\text{var}}$ are permitted (validated for place disjointness against sibling call arguments by `[MVS-CAP-1..3]` in `P4.1`).
     - If $\mu = \text{Multi}$: $\text{LinConsumed}(e) \cap C = \emptyset$ *(else `E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`)*.
3. **Effect-Row Flow Split (`eff_flow`):**
   - **For $\kappa = \text{NonEsc}$:** Any effect label $L \in \text{Eff}_{\text{clo}}$ invoked inside $e$ flows directly into the closure's `with Eff_clo` row **and** unifies into the enclosing HOF's `..Eff` row (Doc 64 §2.3 `[T-CLOSURE-CHECK]`), so ambient handlers in $\mathcal{R}_{\text{ctx}}$ (including `Db.tx` and `Tenant<'t>`) are passed as zero-cost stack evidence pointers.
   - **For $\kappa = \text{Esc}$:** Any effect label $L \in \text{Eff}_{\text{clo}}$ invoked inside $e$ becomes a **required effect in the closure's own type** `fn(A) -> B ! E_clo with Eff_clo` (supplied by the *caller* when the closure is later invoked!), **NOT** a captured stack pointer to a local `with` handler! Furthermore:
     - Scoped non-escapable transaction tokens (`Db.TxCap`) cannot be captured (`E-MEM-LINEAR-ESCAPE`).
     - Any concrete Rank-2 brand $'t$ mentioned in $\text{Eff}_{\text{clo}}$ must satisfy $'t \in \Delta_{\text{target}}$ (`E-EFF-TENANT-BRAND-MISMATCH`).
     - If the expected type of an escaping closure is pure `fn(A) -> B` (`! ∅ with <>`, e.g., `Comparator<T>`), any effect or `?`/`fail` inside $e$ is immediately rejected with `E-EFF-PURE-CALLBACK-REQUIRED`.

### 4.3 The Normative `[T-LAMBDA]` Inference Rule

$$\frac{
  \begin{aligned}
  &C = \text{fv}(e) \setminus \{\vec{x}\}, \qquad \Gamma_{\text{cap}} = \text{cap\_env}(\Gamma, C, \kappa) \\
  &\text{CheckEscapeConstraints}(\Gamma, C, \kappa, \mu, \Delta_{\text{target}}) \\
  &\Gamma_{\text{cap}},\, x_1 : (A_1, \text{Let}, \text{lin}(A_1)), \dots, x_n : (A_n, \text{Let}, \text{lin}(A_n)) \;;\; \Delta_{\text{target}} \;;\; E_{\text{clo}} \;;\; \text{Eff}_{\text{clo}} \;\vdash\; e : B \\
  &\text{fbv}(A_1, \dots, A_n, B, E_{\text{clo}}, \text{Eff}_{\text{clo}}) \subseteq \Delta_{\text{target}} \\
  &\text{ZoneCheck}(Z_{\text{enclosing}}, \kappa, C_{\text{let}}, E_{\text{clo}}, \text{Eff}_{\text{clo}})
  \end{aligned}
}{
  \Gamma \;;\; \Delta \;;\; \mathcal{E}_{\text{ctx}} \;;\; \mathcal{R}_{\text{ctx}} \;\vdash_{\kappa, \mu, \Delta_{\text{target}}}\; (\vec{x} \Rightarrow e) \;:\; \text{fn}(A_1, \dots, A_n) \to B \mathbin{!} E_{\text{clo}} \;\text{with}\; \text{Eff}_{\text{clo}}
} \quad \textsc{[T-Lambda]}$$

#### Key Properties Proven by `[T-LAMBDA]`
1. **Error Isolation & Lifting (`! E_clo`):** Inside $e$, every `fail err` and `expr?` checks against $E_{\text{clo}}$ (NOT directly against $\mathcal{E}_{\text{ctx}}$!).
   - If the closure is passed to a polymorphic HOF (`map`, `each`, `fold`), $E_{\text{clo}} = {?E}$ unifies with the HOF's `! ..E` and lifts cleanly to the HOF's return type `Vec<B> ! E_clo`, where the caller explicitly handles it via `?` or `catch` (Doc 64 §2.3).
   - If the closure is **returned** as `fn(A) -> B ! DbErr`, errors inside $e$ are deferred until the caller invokes the closure and writes `f(a)?` — never prematurely leaking into the factory function's own `! E` signature!
2. **Effect Isolation & Lifting (`with Eff_clo`):** Inside $e$, every `Eff.op(...)` checks against $\text{Eff}_{\text{clo}}$ (NOT directly against $\mathcal{R}_{\text{ctx}}$!).
   - For a `NonEsc` polymorphic HOF call, $\text{Eff}_{\text{clo}} = {?\rho}$ unifies with the HOF's `with ..Eff` and flows into $\mathcal{R}_{\text{ctx}}$.
   - For a returned `Esc` closure `fn(A) -> B ! DbErr with Db`, the factory function `make_loader()` itself remains **pure (`with <>`, `! ∅`)** because `Db.load(...)` only executes when the returned closure is later invoked inside a `with Db` context!
3. **Zone A Safety (`ZoneCheck`):** In Zone A (`core_m0`), `ZoneCheck` requires:
   - $\text{Eff}_{\text{clo}} = \langle\rangle$ (or Zone A pure ZST coherent handles only; else `E-EFF-ZONE-A-VIOLATION`),
   - $E_{\text{clo}}$ contains only zero-`alloc` `Copy`/bounded error types,
   - No heap-boxed escaping closure (`MEM-I4`).

### 4.4 Three Worked `[T-LAMBDA]` Derivations

#### Derivation 1 — Non-Escaping `var` Mutation + Fallible `Db` Effect (`each`)
```gift
var total = 0
ids |> each(id => {
  let row = Db.get(id)?
  total = total + row.amount
})?
```
1. `each` has signature `fn each<A>(xs: Vec<A>, f: fn(A) -> Unit ! ..E with ..Eff) -> Unit ! ..E with ..Eff` with `PARAM_FLAG_ESCAPING = 0`, `PARAM_FLAG_MULTISHOT = 1`.
2. Sink classification: $\kappa = \text{NonEsc}$, $\mu = \text{Multi}$, $\Delta_{\text{target}} = \Delta$.
3. Free variables: $C_{\text{let}} = \emptyset$, $C_{\text{var}} = \{\text{total}\}$. Allowed because $\kappa = \text{NonEsc}$; `P4.1` checks `alias_rel(total, ids) == Disjoint` (PASS).
4. Body checked under $E_{\text{clo}} = {?E}$, $\text{Eff}_{\text{clo}} = {?\rho}$: `Db.get(id)?` constrains `DbErr ⊆ ?E` and `<Db | ?ρ'> ~ ?ρ`.
5. Closure type: `fn(Id) -> Unit ! DbErr with Db`. HOF closes `?E := {DbErr}`, `?ρ := <Db>`, lifting `Db` into $\mathcal{R}_{\text{ctx}}$ and returning `Unit ! DbErr` unwrapped by trailing `?`.

#### Derivation 2 — Pure Factory Returning an Effectful Escaping Closure
```gift
export fn make_fetcher(base: Text) -> fn(UserId) -> User ! HttpErr with Http {
  id => Http.get("{base}/users/{id}")?
}
```
1. Sink classification: return expression $\implies \kappa = \text{Esc}$, $\Delta_{\text{target}} = \Delta = \emptyset$.
2. Free variables: $C_{\text{let}} = \{\text{base}\}$, $C_{\text{var}} = \emptyset$. `base: Text` is `Let`, `Un`, `!StaleView`, `fbv = ∅` $\implies$ PASS (`base` captured via `P4.3` `LastUseMove` with 0 atomic ops!).
3. Body checked under $E_{\text{clo}} = \{\text{HttpErr}\}$, $\text{Eff}_{\text{clo}} = \langle\text{Http}\rangle$.
4. Notice: `make_fetcher` itself has **zero `!` and zero `with`** — it is a pure factory returning a first-class effectful closure `fn(UserId) -> User ! HttpErr with Http`!

#### Derivation 3 — Rejected Tenant Brand Escape (`E-EFF-TENANT-BRAND-MISMATCH`)
```gift
export fn bad_leak(req: HttpReq) -> fn() -> Vec<Order> ! DbErr with Db {
  with Auth.authenticate(req)? {           // opens fresh skolem brand `'t`
    let q = Db.orders() |> filter(_.open)  // q : Query<'t, Order, Pg>
    return () => Db.run(q)?                // REJECTED!
  }
}
```
1. Sink classification: `return` exits `with Auth.authenticate` $\implies \kappa = \text{Esc}$, $\Delta_{\text{target}} = \emptyset$ (whereas ambient $\Delta = \{'t\}$).
2. Free variables: $C_{\text{let}} = \{q\}$ where $\text{fbv}(\Gamma(q)) = \{'t\}$.
3. Check $\text{fbv}(q) \subseteq \Delta_{\text{target}}$ fails: $\{'t\} \not\subseteq \emptyset$ $\implies$ **`E-EFF-TENANT-BRAND-MISMATCH`** pinpointing `q` inside the escaping closure!

---

## 5. Zero-`unsafe` `Rust-0` Lowering (`P3.5` → `P4.1`–`P4.5` → `P7`)

Every closure passing `[T-LAMBDA]` and `P4.1` lowers deterministically to `#![forbid(unsafe_code)]` `Rust-0` with **zero `rustc` borrow-checker errors** (`E0373`, `E0382`, `E0499`, `E0502`, `E0597` mathematically impossible) and **bit-exact reproducible mangling** (`GIFT:MANGLE:ENV:V1\0`, Doc 60 §4).

### 5.1 Three Lowering Paths

| Path | When Selected (`P3.5` / `P4.5`) | Emitted `Rust-0` Representation | Heap Alloc? | `unsafe`? |
| :--- | :--- | :--- | :---: | :---: |
| **Path 1A: Inlined Non-Escaping HOF** | `NonEsc` closure passed to monomorphized HOF with IR size $\le$ `[limits.closure].inline_hof_ir_ops` (default `64`) | **Zero closure struct at all:** HOF loop and closure body are fused directly into the caller's CFG; outer `var` mutated directly in place (`_s_total += _s_x`). | **0 B** | **0** |
| **Path 1B: Materialized Stack `CirClosureEnv`** | `NonEsc` closure passed to larger or recursive HOF | Stack-only struct `__gift_env_<blake3_8><'a>` materialized immediately at the call site (`T_b.3`, Doc 60 §3.2) with `&'a T` for `let` captures and `&'a mut T` for `var` captures; dropped immediately after call. | **0 B** | **0** |
| **Path 2A: Monomorphic / Closed-World Escaping Closure** | `Esc` closure with known monomorphic type or closed set of call-site inhabitants (e.g., local `Vec<fn(A) -> B>`) | Owned `'static` struct `__gift_env_<blake3_8>` containing `Copy` values and `CowArc<T>` clones (zero lifetimes `'a`!), or closed-world `enum __gift_fn_dispatch_<blake3_8>` with direct `match` dispatch (zero vtable!). | **0 B** *(or $O(1)$ `CowArc` clone)* | **0** |
| **Path 2B: Open-Boundary Dynamic Escaping Closure** | `Esc` closure crossing an open `export fn` / FFI boundary where inhabitants are not closed-world | `std::sync::Arc<dyn Fn(&mut Ev..., A) -> Result<B, E> + Send + Sync + 'static>` wrapping the owned `__gift_env_<blake3_8>` struct (Zone B/C only; banned in Zone A by `MEM-I4`). | 1 `Arc` alloc | **0** |
| **Path 3: `parallel` / `race` & `PersistedCps`** | Concurrent task closure or durable CPS HOF | `parallel`/`race`: owned `__gift_env_<blake3_8>` (`Send + Sync`, `CowArc` clones) + structured-scope shared evidence refs.<br>`PersistedCps`: HOF inlined in `P3.5` *before* `P4` CPS splitting into a flat `GSP2` state machine (Doc 64 §6). | Task frame / `GSP2` frame | **0** |

### 5.2 Concrete Side-by-Side Gift → `Rust-0` Lowering Examples

#### Example A — Non-Escaping `var` Mutation (`Path 1A` Inlined & `Path 1B` Stack Env)
**Gift Source:**
```gift
var total = 0
xs |> each(x => { total = total + x })
```
**Emitted `Rust-0` (`Path 1A` — default for `each`, 0 B alloc, 0 `unsafe`):**
```rust
let mut _s_total: i64 = 0i64;
for _s_x in _s_xs.iter() {
    _s_total = _s_total.checked_add(*_s_x).unwrap_or_else(|| __gift_halt_overflow());
}
```
**Emitted `Rust-0` (`Path 1B` — when calling a non-inlined `NonEsc` HOF `custom_walk`):**
```rust
// T_b.3 Materialize-at-Use CirClosureEnv (dropped immediately after call!)
struct __gift_env_a4c91b02<'a> {
    total: &'a mut i64,
}
impl<'a> __gift_env_a4c91b02<'a> {
    #[inline(always)]
    fn call(&mut self, _s_x: i64) {
        *self.total = (*self.total).checked_add(_s_x).unwrap_or_else(|| __gift_halt_overflow());
    }
}
{
    let mut _s_env = __gift_env_a4c91b02 { total: &mut _s_total };
    __gift_m_custom_walk_7f12(&_s_xs, &mut _s_env);
} // `_s_env` borrow ends deterministically here — `_s_total` immediately usable!
```

#### Example B — Escaping Effectful + Fallible Closure (`Path 2A/2B`)
**Gift Source:**
```gift
export fn make_fetcher(base: Text) -> fn(UserId) -> User ! HttpErr with Http {
  id => Http.get("{base}/users/{id}")?
}
```
**Emitted `Rust-0` (zero `move` in source, zero lifetimes in env, caller-supplied `&mut HttpEv`):**
```rust
#[derive(Clone)]
pub struct __gift_env_91de04c7 {
    base: CowArc<str>, // P4.3 LastUseMove: zero atomic inc!
}
impl __gift_env_91de04c7 {
    pub fn call(
        &self,
        __ev_http: &mut __gift_ev_Http,
        _s_id: UserId,
    ) -> Result<User, HttpErr> {
        let _s_url = __gift_fmt_text(&[self.base.as_ref(), "/users/", &_s_id.to_text()]);
        let _s_res = __gift_http_get(__ev_http, _s_url)?;
        Ok(_s_res)
    }
}
```
Notice why `Rust-0` **never** hits `rustc` `E0373` (closure may outlive current function) or `E0597` (borrowed value does not live long enough):
1. Every escaping environment struct `__gift_env_<hash>` contains **zero reference fields** (`&T` / `&mut T` are forbidden in escaping envs by `[CAP-NO-VAR-ESCAPE]` and `MEM-I2`).
2. Every effect handler (`&mut __gift_ev_Http`) is passed as a **call-time parameter** to `call(...)`, never captured inside `__gift_env_<hash>`.
3. Every non-escaping environment struct `__gift_env_<hash><'a>` is materialized inside a tight lexical block `{ let mut _s_env = ...; callee(&mut _s_env); }` (`T_b.3`), guaranteeing that its `&mut` borrows end before the next statement!

### 5.3 Theorem 5.1 — Wall 2 `+0 LOC` TCB Preservation

> **Theorem 5.1 (Wall 2 Zero-TCB Closure Erasure):** For any Zone A (`core_m0`) Gift v1.0 program $P$:
> 1. `[T-LAMBDA]` `ZoneCheck` and `MEM-I4` forbid heap-boxed escaping closures (`Path 2B`) and Zone B/C effects in Zone A.
> 2. `P3.5` monomorphizes and defunctionalizes/inlines 100% of Zone A `NonEsc` closures (`Path 1A` / `Path 1B`) into flat `M0-ANF` loops and direct static function calls **before** `P6` (`gift-verify`) generates `GFC1 v2` certificates.
> 3. Consequently, Wall 2 (`gift-verifier`, strictly `{syn, sha2}`) never encounters a closure, capture environment, or `dyn Fn` trait object — adding **`+0` LOC** and **`+0` crates** to the Wall 2 TCB. $\blacksquare$

---

## 6. `GFI1 v2` Wire Flags, Diagnostic Catalog Delta, `gift.toml` & `ADR-096`

### 6.1 `GFI1 v2` Parameter Flags (`0x0001 TYPE_EFFECT_TABLE`)

Inside `GFI1 v2` Section `0x0001` (Doc 48, Doc 64 §5), each `FnParam` record already reserves a `u8 param_flags` byte (previously `0x00` for normal parameters, `0x04` for `var` pass-by-mut). Lock A12 assigns two bits for `fn(...)`-typed parameters (keeping the frozen 208-byte `GFI1 v2` header 100% unchanged):

| Bit Mask | Flag Constant | Meaning |
| :---: | :--- | :--- |
| `0x01` | `PARAM_FLAG_ESCAPING` | `0` = `NonEsc` (default; accepts `var`-capturing closures); `1` = `Esc` (enforces `[CAP-NO-VAR-ESCAPE]`, `[CAP-NO-STALEVIEW-ESCAPE]`, `[CAP-NO-BRAND-ESCAPE]`). |
| `0x02` | `PARAM_FLAG_MULTISHOT` | `0` = `Once` (`AtMostOnce`; allows linear capture consumption); `1` = `Multi` (`MultiShot`; enforces `E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`). |
| `0x04` | `PARAM_FLAG_VAR_PLACE` | Existing M30 call-site `var` parameter flag (unchanged). |

### 6.2 Orthogonal Diagnostic Catalog Delta (Extending Doc 44 & Doc 64)

| Code | Pass | Trigger Condition | `MachineApplicable` Fix / Blame Span |
| :--- | :---: | :--- | :--- |
| **`E-MVS-VAR-ESCAPE`** | `P4.1` | Escaping closure (`return`, container, outer `var`, escaping param, `parallel`/`race`/`PersistedCps`) reads or writes an outer `var` binding (`[CAP-NO-VAR-ESCAPE]`). | **Read-only capture:** `MachineApplicable` patch inserting `let snap_<x> = <x>` before the closure.<br>**Write capture:** Suggests returning values + `fold`, `Channel<T>`, or explicit `(var state, ...)` parameter. |
| **`E-STATE-STALE-ESCAPE`** | `P4.1` | Escaping closure captures a `StaleView<D<S>>` (or aggregate containing one) (`[CAP-NO-STALEVIEW-ESCAPE]`). | Blames captured binding; `MachineApplicable` suggestion to project scalar field (`let id = stale.id`) or re-verify inside `Db.tx` (`D.verify_version(stale)?`). |
| **`E-EFF-TENANT-BRAND-MISMATCH`** | `P1.2` / `P2.0` | Escaping closure captures a Rank-2 `'t`-branded value (`TenantCap<'t>`, `Query<'t, ...>`) or `Tenant<'t>` effect whose brand `'t ∉ Δ_target` (`[CAP-NO-BRAND-ESCAPE]`). | Blames escaping closure & captured `'t` binding; notes the `with Auth.authenticate` / `with Tenant.impersonate` boundary that owns `'t`. |
| **`E-MEM-LINEAR-ESCAPE`** | `P4.1` | Escaping closure captures a scoped linear handle (`OneShotLease`, `ScopeLease`, `Db.tx` guard). | Blames captured linear handle; explains it cannot outlive its defining lexical scope. |
| **`E-MVS-PARAM-ESCAPE-IN-HANDLER`** | `P4.1` | A `handle` implementing an `effect` method with a bare `NonEsc` `fn(...)` parameter attempts to escape/store that parameter. | Blames the escaping sink in the `handle` body; suggests wrapping the callback in a nominal record type in the `effect` signature. |
| **`E-MVS-SELF-ALIAS`** | `P4.1` | Non-escaping closure mutates an outer `var` place that overlaps a sibling call argument or another closure's capture in the same call (`[MVS-CAP-1]`, `[MVS-CAP-2]`). | Blames both overlapping spans; suggests separating mutation or using distinct fields. |
| **`E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`** | `P4.1` | Multi-shot non-escaping closure (`map`, `each`, `fold`, `retry_with`) consumes a linear outer resource (`[MVS-CAP-4]`). | Blames consuming expression; notes HOF may invoke closure $0..N$ times. |

### 6.3 Configurable Bounds (`gift.toml` — Zero Magic Numbers, Law 9)

```toml
[limits.closure]
# Class 2 configurable bounds (never hardcoded in compiler source)
inline_hof_ir_ops          = 64   # Max CIR ops to fuse Path 1A loop directly at call site
max_closed_dispatch_arms   = 32   # Max inhabitants for Path 2A closed-world enum dispatch before Path 2B Arc<dyn Fn>
copy_capture_max_bytes     = 64   # Max CopyVal capture size before CowArc indirection in Zone B
```

### 6.4 Architectural Decision Record: `ADR-096`

- **ID:** `ADR-096` (Milestone 40 — Class A12)
- **Title:** Two-Discipline Closure Capture (Non-Escaping MVS-2A `var` Capture vs. Escaping `CowArc` Auto-Capture), Triple Static Escape Ban, and `T-LAMBDA` Zero-`unsafe` `Rust-0` Lowering
- **Status:** **Locked (v1.0 Irreversible)**
- **Decision:** Partition all closures statically into `NonEsc` (stack-only, zero-alloc, allows exclusive outer `var` mutation under `[MVS-CAP-1..4]`) and `Esc` (auto-captures `let` by `CopyVal`/`CowArc::clone`/`LastUseMove` with zero `move` keyword; statically bans outer `var` via `E-MVS-VAR-ESCAPE`, `StaleView` via `E-STATE-STALE-ESCAPE`, and Rank-2 `'t` brand escape via `E-EFF-TENANT-BRAND-MISMATCH`), with `GFI1 v2` 2-bit parameter flags (`PARAM_FLAG_ESCAPING`, `PARAM_FLAG_MULTISHOT`) and 100% zero-`unsafe` `Rust-0` lowering.
- **Rejected Alternatives & Permanent Rationale:**
  1. **Rust-style `Fn`/`FnMut`/`FnOnce` + `move` keywords:** Rejected — violates Law 6 (30-keyword freeze), injects lifetime `'a` ergonomics cliffs into everyday code, and forces manual `let x = x.clone(); move ||` boilerplate.
  2. **Swift-style `@escaping` / `@Sendable` attributes:** Rejected — violates Law 4 (`TokenKind::At` permanently banned) and encourages hidden ARC-boxed mutable capture cells.
  3. **Go/JS-style heap-boxed mutable `var` cells:** Rejected — destroys MVS-2A value semantics, causes silent heap allocations (breaking Zone A `core_m0`), and introduces concurrent data races.
  4. **Allowing read-only capture of outer `var` in escaping closures (implicit snapshot):** Rejected — creates silent semantic ambiguity between snapshot-at-creation vs. live-read; requiring `let snap = x` (with `MachineApplicable` auto-fix) makes the snapshot point 100% explicit.
  5. **Capturing ambient effect handlers by stack pointer inside escaping closures:** Rejected — unsound across stack-frame exit and `PersistedCps` yields; keeping `with Eff` as a call-time requirement on `fn(A) -> B ! E with Eff` is both sound and lets pure factories return effectful closures cleanly.

---

## 7. Adversarial Edge-Case Matrix & 25-Point Constitution Audit

### 7.1 16-Case Adversarial Verification Matrix

| # | Program / Pattern | Discipline ($\kappa, \mu$) | Pass | Verdict / Lowering |
| :---: | :--- | :---: | :---: | :--- |
| **1** | `var total = 0; xs \|> each(x => { total = total + x })` | `NonEsc, Multi` | `P3.5`/`P4.1` | **PASS** — `Path 1A` fused loop, 0 B alloc, Zone A legal |
| **2** | `xs \|> each(x => { push(var xs, x) })` | `NonEsc, Multi` | `P4.1` | **REJECT** — `E-MVS-SELF-ALIAS` (`[MVS-CAP-1]`) |
| **3** | `bimap(p, x => { s.a = s.a + x }, y => { s.b = s.b + y })` | `NonEsc, Once` | `P4.1` | **PASS** — Disjoint field places (`[MVS-CAP-2..3]`) |
| **4** | `bimap(p, x => { s.a = x }, y => { s.a = y })` | `NonEsc, Once` | `P4.1` | **REJECT** — `E-MVS-SELF-ALIAS` (`[MVS-CAP-2]`) |
| **5** | `opt \|> map(x => consume(lease, x))` | `NonEsc, Once` | `P4.1` | **PASS** — 1-shot `Option.map` permits linear move |
| **6** | `xs \|> map(x => consume(lease, x))` | `NonEsc, Multi` | `P4.1` | **REJECT** — `E-MVS-LINEAR-IN-MULTISHOT-CLOSURE` (`[MVS-CAP-4]`) |
| **7** | `let p = text; let f = x => "{p}:{x}"; return (f, p)` | `Esc, Multi` | `P4.3`/`P7` | **PASS** — Auto `CowArc::clone(&p)`, 0 `move` keyword |
| **8** | `let p = text; return x => "{p}:{x}"` (`p` dead after) | `Esc, Multi` | `P4.3`/`P7` | **PASS** — Perceus-Lite `LastUseMove`, 0 atomic ops |
| **9** | `var k = 1; return x => x + k` | `Esc, Multi` | `P4.1` | **REJECT** — `E-MVS-VAR-ESCAPE` (`MachineApplicable`: `let snap_k = k`) |
| **10** | `var k = 1; let f = () => { k = k + 1 }; push(var v, f)` | `Esc, Multi` | `P4.1` | **REJECT** — `E-MVS-VAR-ESCAPE` |
| **11** | `var acc = 0; parallel { acc = acc + 1, acc = acc + 2 }` | `Esc, Once` | `P4.1` | **REJECT** — `E-MVS-VAR-ESCAPE` + `E-MVS-PARALLEL-VAR-RACE` |
| **12** | `let stale: StaleView<Order<Paid>> = ...; return () => stale.id` | `Esc, Multi` | `P4.1` | **REJECT** — `E-STATE-STALE-ESCAPE` (`MachineApplicable`: `let id = stale.id`) |
| **13** | `with Auth.authenticate(req)? { let q = Db.orders(); return () => Db.run(q)? }` | `Esc, Multi` | `P1.2`/`P2.0` | **REJECT** — `E-EFF-TENANT-BRAND-MISMATCH` (`'t ∉ ∅`) |
| **14** | `with Auth.authenticate(req)? { parallel { Db.a()?, Db.b()? } }` | `Esc` (scoped `'t`) | `P2.0`/`P4.1` | **PASS** — `TEN-PAR-1` (`'t ∈ Δ_par_join`) |
| **15** | `export fn mk(b: Text) -> fn(Id) -> User ! HttpErr with Http { id => Http.get(b, id)? }` | `Esc, Multi` | `P1.2`/`P7` | **PASS** — Pure factory; caller supplies `&mut HttpEv` |
| **16** | `with Db.tx(idempotency: k) { var n = 0; xs \|> each(x => { n = n + 1 }) }` | `NonEsc, Multi` | `P3.5`/`P4.1` | **PASS** — Nested `NonEsc` closures, 0 B alloc |

### 7.2 Permanent 25-Point Supreme Audit Constitution Compliance

| Law | Compliance Verification for Lock A12 (`Doc 76`) | Status |
| :---: | :--- | :---: |
| **1** | **Zero-Fear-of-Backend-Complexity:** Pushes escape classification, `GFI1 v2` param flags, `CowArc` Perceus-Lite moves, and `T_b.3` borrow materialization into the compiler so users write zero closure annotations. | **PASS** |
| **2** | **Pure Design First:** Pure design specification only; zero Rust implementation written. | **PASS** |
| **3** | **Full Knowledge Preservation:** `ADR-096` records all 5 rejected alternatives and permanent rationales. | **PASS** |
| **4** | **Zero-`@` Surface Law:** `+0` `@` attributes (`@escaping` / `@Sendable` permanently excluded). | **PASS** |
| **5** | **7 Irreducible Constructs:** Zero new top-level constructs; integrates cleanly with `fn`, `effect`, `handle`, `design`, `spec`. | **PASS** |
| **6** | **30 Global Reserved Words Freeze:** `+0` global keywords (zero `move`, `Fn`/`FnMut`/`FnOnce`, `escaping`, `Send`/`Sync`). | **PASS** |
| **7** | **Lexer-Enforced Naming Constitution:** 100% `UpperIdent` types/rows/effects and `LowerIdent` values/fns. | **PASS** |
| **8** | **Zero-Turbofish & Clean Operators:** Full synergy with Pratt `x => expr`, 1-level `_`, `|>`, `?`, `-> T ! E`. | **PASS** |
| **9** | **Zero Arbitrary Magic Numbers:** All lowering/inlining thresholds live in Class 2 `gift.toml [limits.closure]`. | **PASS** |
| **10–11** | **Anti-NIH & Honest Impossibilities:** Conservative static escape & alias rejection (`MayAlias` $\to$ reject, never unsound). | **PASS** |
| **12** | **Dual-Wall & Wall 2 `{syn, sha2}` Hygiene:** **`+0 LOC` / `+0 crates`** in Wall 2 (Theorem 5.1). | **PASS** |
| **13** | **Strict Evidence Lattice:** Pure `fn(A) -> B` default preserved for `spec` properties; zero proof laundering. | **PASS** |
| **14** | **3-Zone Isolation:** Zone A allows zero-alloc `NonEsc` closures (`Path 1A/1B`) and blocks heap-boxed escaping closures (`MEM-I4`) & Zone B/C effects (`E-EFF-ZONE-A-VIOLATION`). | **PASS** |
| **15** | **MVS-2A Zero-Lifetime Ergonomics:** `NonEsc` `var` capture + `Esc` `CowArc` auto-capture + `E-MVS-VAR-ESCAPE` + zero `unsafe` `Rust-0`. | **PASS** |
| **16** | **Typestate & CPS Soundness:** `[CAP-NO-STALEVIEW-ESCAPE]` (`E-STATE-STALE-ESCAPE`) & `P3.5` pre-CPS HOF inlining preserve `TS-CPS-1..3`. | **PASS** |
| **17** | **Unified `\|>` Zero-String Querying:** Pure `NonEsc` `RelPlan` lambdas remain 100% quotable across all 4 backends. | **PASS** |
| **18** | **Multi-Tenant Capability Flow:** `[CAP-NO-BRAND-ESCAPE]` enforces `'t` confinement (`E-EFF-TENANT-BRAND-MISMATCH`) while allowing structured `parallel`/`race` (`TEN-PAR-1`). | **PASS** |
| **19–21** | **4-Way Recovery, Financial Exactness, Rolling Evolution:** `Db.tx` 1-shot `NonEsc` regions, `Decimal` accumulation in `each`/`fold`, and tracked `GFI1 v2` param flags. | **PASS** |
| **22** | **Zero-RCE & Air-Gapped Comptime:** `const fn` closures remain pure, non-escaping, and fuel-bounded in `P3.75`. | **PASS** |
| **23** | **Human-AI Co-Authoring & Diagnostics:** 7 orthogonal `gift.diag.v1` codes with `MachineApplicable` snapshot/reverify patches. | **PASS** |
| **24–25** | **Shared Cache & Zero-Drift SSOT:** 100% aligned with Docs 20, 44, 48, 56, 58, 60, 64, 69, and 70 with zero drift. | **PASS** |
