# 67. Gift v1.0 Irreversible Lock A4: Large-Record Defaults, Deep Nested Updates & Ergonomic `T?` Chaining Without `?.`

> **Milestone:** 39 — Pure Design Only (Zero Rust Implementation)  
> **Problem Solved:** v1.0 Irreversible Problem **A4** (Large-Record Defaults, Deep Nested Updates & Ergonomic `T?` Chaining Without `?.`)  
> **Constitutional Budget:** **`+0` global keywords** (frozen at 30), **`+0` `@` tokens** (`E-LEX-NO-AT`), **`+0` top-level constructs** (frozen at 7), **`+0 LOC` / `+0 crates` Wall 2 TCB** (`{syn, sha2}` untouched).  
> **Constitutional Lineage:** `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws 1, 3, 4–8, 12, 14–16, 21, 23, 25), `Doc 33` (Pattern Matching, `_` Placeholders & Deep Record Updates), `Doc 37` (20-Tier Pratt Table, `PREC-02`, `E-LEX-BANNED-OPERATOR`), `Doc 38` (LL(2) Conflict-Free EBNF), `Doc 39` (3-Tier Per-Atom `?` Resolution), `Doc 44` (`gift.diag.v1` Diagnostic Constitution), `Doc 60` (MVS-2A `CowArc` Uniqueness, Perceus Reuse & Zero-`unsafe` `Rust-0` Codegen).

---

## 0. Executive Charter: The Day-1 Usability Trap & Constitutional Compliance

### 0.1 Why Problem A4 Is v1.0-Irreversible

Backend services, payment gateways, RPC clients, and workflow engines live on **15–30 field configuration and request records** (`HttpClientConfig`, `RetryPolicy`, `GrpcServerConfig`, `LedgerQueryOpts`) and **deeply nested optional domain graphs** (`user.profile -> address -> city`). Every mainstream language hits one of two failure modes on Day 1:

1. **The Builder-Pattern Tax vs. Silent Missing-Field Bugs:**
   - **Rust / Java** force hand-written or macro-generated builders (`HttpConfigBuilder::new().host("...").timeout(30s).build()`), exploding boilerplate by 3–5×, breaking IDE jump-to-definition, and turning compile-time missing required fields into runtime `BuildError::MissingField` panics.
   - **Go / Protobuf** silently zero-initialize omitted fields (`port: 0`, `tls: false`, `timeout: 0s`), causing catastrophic production outages when a required security or financial field is forgotten.
2. **The Deep Immutable Update Tax:**
   - Updating two fields inside a nested sub-record (`cfg.retry.max_attempts` and `cfg.retry.base_delay`) in standard ML/Rust/TypeScript forces either nested spread pyramids (`{ ...cfg, retry: { ...cfg.retry, max_attempts: 5, base_delay: 100 } }`) or heavyweight lens/optics libraries — and in GC/RC languages, naively clones the entire spine even when the record is uniquely owned.
3. **The `T?` Traversal Dilemma Without `?.`:**
   - Gift v1.0 permanently bans `?.` (`E-LEX-BANNED-OPERATOR`, Law 8) to keep the operator surface minimal and eliminate the JS/TS/Swift footgun where optional chaining collides visually and semantically with early-return `?`. Without an explicitly locked idiomatic toolkit and unified `Option` `?` propagation, engineers fall into 4-level `match` pyramids (`match user { .Some(u) => match u.profile { ... } }`).

Once v1.0 ships, record literal syntax (`..` default completion vs. exhaustive enforcement), update-path evaluation semantics, and postfix `?` overloading on `Option<T>` become **irreversible ABI/syntax commitments**. This specification locks all three pillars with full EBNF, static/operational semantics, MVS-2A zero-copy lowering, diagnostics, and ADRs.

### 0.2 Permanent 25-Point Supreme Audit Constitution Compliance

| Law | Constitutional Requirement | Enforcement in Lock A4 |
| :--- | :--- | :--- |
| **Law 1** | Zero-Fear-of-Backend-Complexity | Path Update Trie coalescing, MVS-2A `CowArc` uniqueness reuse, default-expression refinement SMT proofs, and bidirectional `?` dispatch live 100% in `P0.5`–`P7`; user surface stays minimal and zero-boilerplate. |
| **Law 2** | Pure Design First | Pure specification lock; zero Rust implementation code written. |
| **Law 3** | Full Knowledge & Rationale Preservation | All rejected designs (implicit silent defaults, auto-vivifying `?.` updates, JS-style `?.` optional chaining, implicit `Option <-> Result` `?` coercion) locked in `ADR-M39-A4-01`..`ADR-M39-A4-04`. |
| **Law 4** | Zero-`@` Surface | `0` `@` tokens; defaults use native `field: Type = expr`, completion uses `..`. |
| **Law 5** | 7 Irreducible Top-Level Constructs | `0` new top-level constructs; pure expression/record/typing lock. |
| **Law 6** | Exact 30 Frozen Global Keywords | **`+0` global keywords**; reuses `..`, `let`, `else`, `??`, `|>`, `_`, `?`. |
| **Law 7** | Lexer-Enforced Naming Constitution | `UpperIdent` (`HttpConfig`, `Some`, `None`) vs. `LowerIdent` (`host`, `retry`) guarantees LL(2) disjointness of typed record completion `HttpConfig { host: "x", .. }` from blocks and patterns. |
| **Law 8** | Clean Operators (No `?.`, No `nil`) | `?.` remains permanently banned (`E-LEX-BANNED-OPERATOR`); unified `?` + 3-way `T?` toolkit eliminates all need for `?.` without creating the `user?.profile ?? fallback` early-return trap. |
| **Law 12** | Dual-Wall & `{syn, sha2}` Wall 2 Hygiene | Field defaults and deep updates desugar in `P1.0`–`P3.0` to standard `M0-ANF` record constructions + existing `GFC1 v2` refinement checks (**`+0 LOC` Wall 2 TCB**). |
| **Law 14** | 3-Zone & Mode-3 Isolation | Defaults are pure Zone A expressions (`with {}`, zero-alloc compatible); `Secret<T>` and `StaleView<D<S>>` invariants preserved across updates and `T?` pipelines. |
| **Law 15** | MVS-2A Zero-Lifetime Ergonomics | Trie-grouped deep updates lower to **0-copy in-place mutation** in Zone A and uniquely-owned Zone B/C (`σ == Unique`), and $O(d)$ spine path-copying when `Shared`, compiling to 100% zero-`unsafe` `Rust-0`. |
| **Law 16** | First-Class Typestate | Direct `{ ..entity, ... }` updates on `design` entities are forbidden (`E-STATE-DIRECT-UPDATE-FORBIDDEN`); state mutations remain gated by `on` transitions. |
| **Law 21** | Zero-Downtime Rolling Evolution | Declared record field defaults (`= expr #N`) make `EXPAND` field additions wire-compatible in `GFCBOR1`/JSON/Protobuf `Codec` and `schema.lock`. |
| **Law 23** | Human-AI Co-Authoring & Diagnostics | Every new static error carries a deterministic `gift.diag.v1` code and `MachineApplicable` patch (e.g., auto-inserting `, ..` or rewriting `?.` to `|> map(...)`). |
| **Law 25** | 100% Zero-Drift SSOT Archive | Explicit SSOT patch table (§7.2) synchronizes `APPENDIX_A`, Docs `33`, `37`, `38`, `39`, `44`, `60`, and Ref Card `13`. |

---

## 1. Pillar A4-1: Record Field Defaults & Explicit `..` Default Completion

### 1.1 Design Principle: Explicit Opt-In Default Fill (`..`) vs. Exhaustive High-Assurance Construction

Gift v1.0 rejects **both** extremes:
- **Never force builders** for 20-field configs where 17 fields have sensible defaults.
- **Never silently omit fields** when a caller did not opt in to defaults — because in financial, security, and protocol records (`WireTransferRequest`, `LedgerEntry`, `AuditEvent`), forgetting to initialize a newly added field must be a **hard compile error**.

Therefore, Gift v1.0 locks **Dual-Mode Record Construction** controlled by a single explicit trailing `..` token:

```gift
type RetryPolicy = {
    max_attempts: U8 when max_attempts >= 1 && max_attempts <= 10 = 3,
    base_delay: Duration when base_delay >= 10ms = 100ms,
    jitter: Bool = true,
}

type HttpConfig = {
    host: Str<255>,                         // REQUIRED (no default)
    port: U16 = 8080,                       // DEFAULTED
    timeout: Duration = 30s,                // DEFAULTED
    tls: Bool = true,                       // DEFAULTED
    retry: RetryPolicy = RetryPolicy { .. },// NESTED DEFAULT
}

// 1. Explicit `..` fills ALL omitted defaulted fields; required fields remain mandatory:
let cfg = HttpConfig { host: "api.example.com", .. }

// 2. All-defaulted record construction:
let default_retry = RetryPolicy { .. }

// 3. Omitting `..` enforces 100% EXHAUSTIVE field initialization (even for defaulted fields!):
let strict_retry = RetryPolicy {
    max_attempts: 5,
    base_delay: 200ms,
    jitter: false,
}

// 4. COMPILE ERROR (`E-TYP-MISSING-RECORD-FIELD`): omitted `port`, `timeout`, `tls`, `retry` without `..`:
// let bad = HttpConfig { host: "api.example.com" }
//   help: add missing fields OR append `, ..` to fill declared defaults

// 5. COMPILE ERROR (`E-TYP-MISSING-RECORD-FIELD`): `host` has no default, even with `..`:
// let bad2 = HttpConfig { .. }
//   help: required field `host: Str<255>` has no default value and must be provided
```

**Why this is strictly Pareto-optimal:**
1. **Zero accidental omissions:** Adding a new field `max_redirects: U8 = 5` to `HttpConfig` keeps every `HttpConfig { host: ..., .. }` call site compiling cleanly, while **every** exhaustive high-assurance call site (without `..`) is alerted at compile time to review the new field!
2. **Zero hidden magic:** A reader scanning `HttpConfig { host: "api.example.com", .. }` sees immediately — in 2 characters — that defaults are active.
3. **Zero builder boilerplate:** 0 generated builder structs, 0 `.build()?` runtime errors, 100% static required-field checking, and full IDE autocomplete on every field name.

---

### 1.2 Exact EBNF Delta (`APPENDIX_A_FROZEN_EBNF.ebnf`) & Formal LL(2) Conflict-Freedom Proof

`RecordMember` in `APPENDIX_A` L45 already permits `( "=" Expr )?`. Lock A4 updates **only** `RecordLitBody` and `VariantInit` (and keeps `BraceExpr` strictly free of default-fill `..` because anonymous structural records have no nominal defaults):

```ebnf
(* --- Updated Record Literal & Variant Record Payload Productions (M39-A4) --- *)
VariantInit     ::= "(" ArgList? ")"
                  | "{" RecordLitBody? "}"                   (* supports .Http { host: "x", .. } *)

RecordLitTail   ::= "{" RecordLitBody? "}"

RecordLitBody   ::= ".." ( ExprNoRec ( "," UpdateField )* ","? )?
                  | RecordFieldInit ( "," RecordFieldInit )* ( "," ".." )? ","?

(* Unchanged: anonymous structural records NEVER take default-fill `..` *)
BraceExpr       ::= "{" ".." ExprNoRec ( "," UpdateField )* ","? "}"
                  | "{" RecordFieldList "}"                  (* LL(2): LowerIdent ":" or LowerIdent "," *)
                  | Block

RecordFieldList ::= RecordFieldInit ( "," RecordFieldInit )* ","?
RecordFieldInit ::= LowerIdent ( ":" Expr )?
```

#### Formal LL(2) Conflict-Freedom Proof (Zero Backtracking)

1. **Inside `RecordLitBody` after `"{"`:**
   - **`LA(1) == "}"`:** Empty record literal `Empty {}` (valid iff record has 0 fields).
   - **`LA(1) == ".."` and `LA(2) == "}"`:** All-defaulted record construction `RetryPolicy { .. }`. **Disjoint from update** because `ExprNoRec` cannot begin with `"}"` (`FIRST(ExprNoRec) ∩ {"}"} = ∅`).
   - **`LA(1) == ".."` and `LA(2) != "}"`:** Typed record update `HttpConfig { ..cfg, port: 443 }`.
   - **`LA(1) == LowerIdent`:** Field list `RecordFieldInit ( "," RecordFieldInit )*`. After each `","`:
     - If `LA(1) == "}"` -> trailing comma, end of exhaustive literal.
     - If `LA(1) == ".."` -> default-completion marker; MUST be followed immediately by `","? "}"` (anything else after trailing `..`, such as `HttpConfig { host: "x", .., port: 80 }`, is rejected with **`E-SYN-DEFAULT-DOTDOT-NOT-LAST`**).
     - If `LA(1) == LowerIdent` -> next `RecordFieldInit`.
2. **Inside `BraceExpr` (untyped `{ ... }`):**
   - `LA(1) == ".."` followed by `LA(2) == "}"` (i.e. `{ .. }`) is **NOT** valid in `BraceExpr`; parser emits **`E-TYP-ANON-RECORD-NO-DEFAULTS`** (with quick-fix: prefix with nominal type `TypeName { .. }`).
   - `LA(1) == LowerIdent` followed by trailing `, .. }` inside `BraceExpr` is parsed for recovery and rejected with **`E-TYP-ANON-RECORD-NO-DEFAULTS`**.
   - Disjointness from `Block` (`{ stmt }` vs. `{ field: val }`) is 100% preserved from `Doc 38 §3.1`.
3. **Zero Collision with `RecordPat` (`{ host, .. }`):**
   - `RecordPat` occurs strictly in `Pat` grammar mode (`let`, `match`, `is`, `for`); `RecordLitBody` occurs strictly in `Expr` mode.
4. **Zero Collision with `ExprNoRec`:**
   - `if HttpConfig { host: "x", .. } == cfg { ... }` remains forbidden without parens because `ExprNoRec` omits `RecordLitTail`, preserving `Doc 38 §3.1` Trap 1 immunity.

---

### 1.3 Static & Operational Semantics of Field Default Expressions

Let a nominal record declaration be:
$$\texttt{type } R\langle \vec{\alpha} \rangle = \{ f_1 : \tau_1 \;[\texttt{when } P_1] \;[= e_1], \dots, f_n : \tau_n \;[\texttt{when } P_n] \;[= e_n] \} \;[\texttt{when } P_R]$$

#### Law A4-DEF-1 (Purity, Totality & Zero-Effect Requirement)
Every field default expression $e_i$ MUST satisfy:
1. **Pure Effect Row:** $\Gamma_R \vdash e_i : \tau_i \;\texttt{with }\{\}$ (empty effect row — no `Db`, `Net`, `Clock`, `Random`, `Fs`, `Log`, `Env`). Impure defaults (e.g., `created_at: Instant = Clock.now()`, `id: Uuid = Random.uuid()`) are **statically rejected** with **`E-TYP-IMPURE-DEFAULT`** (guidance: pass explicitly or construct via an effectful `fn new(...) -> R with Clock`).
2. **Total (Infallible):** $e_i$ MUST have empty error union ($\mathcal{E} = \bot$; no `! E`, no `?`, no `fail`). Fallible expressions in defaults are rejected with **`E-TYP-IMPURE-DEFAULT`**.
3. **Zone A Termination & Stack Safety:** $e_i$ MUST be Zone-A-admissible whenever $R$ is usable in Zone A (`core_m0`), and MUST be terminating (no unbounded recursion). Note: Zone B/C records MAY use pure Zone B constructors in defaults (e.g., `headers: Map<Str, Str> = Map.empty()`, `tags: List<Str> = []`), which remain pure (`with {}`), total, and deterministic.

#### Law A4-DEF-2 (Lexical Scope & Zero Sibling-Field Dependency)
$e_i$ is type-checked in the **enclosing module scope plus $R$'s type/const parameters $\vec{\alpha}$** — it **CANNOT** reference `self` or sibling fields $f_j$ ($j \neq i$).
- **Rationale:** Forbidding sibling references guarantees (a) zero cyclic default graphs, (b) 100% order-independent field reordering without silent behavior change, (c) trivial per-field wire decode fallback (`#N`), and (d) $O(1)$ independent SMT verification of each field default. Derived/coupled defaults (e.g., `max_delay = base_delay * 4`) belong in a named constructor `fn HttpConfig.with_backoff(...)`.

#### Law A4-DEF-3 (Fresh Per-Site Evaluation — Zero Mutable-Default Bug)
In `P1.5` HIR desugaring, `R { f_k: v_k, .. }` desugars to a canonical exhaustive record literal where every omitted defaulted field $f_j$ is instantiated with a **fresh evaluation** of $e_j$ at that call site:
- Explicit fields are evaluated left-to-right in **source-written order**.
- Omitted defaulted fields are evaluated in **declaration order** after explicit fields.
- Combined with MVS-2A value semantics, mutating a constructed record's `tags: List<Str> = []` can **never** mutate a shared global default (killing Python's `def f(xs=[])` footgun permanently).
- For `const`-eligible defaults (scalars, `Duration`, `ByteSize`, `Str<N>`, `Decimal<S>`, const records), `P3.75` constant-folds $e_j$ to a zero-cost compile-time constant.

#### Law A4-DEF-4 (Declaration-Site & Construction-Site Refinement Proofs)
1. **Per-Field Refinement Check (at `type R` definition site, `P6`):** For every field $f_i$ with both `when P_i` and `= e_i`, `gift-verify` emits a Wall-1 -> Wall-2 `GFC1 v2` obligation:
   $$\vdash P_i[f_i \mapsto e_i]$$
   If unproven, the `type` declaration itself fails with **`E-VER-DEFAULT-VIOLATES-REFINEMENT`** — bad defaults are caught at declaration time, never deferred to callers!
2. **Whole-Record Refinement Check (at construction site, `P6`):** For a record with a type-level invariant `when P_R`, constructing `R { f_k: v_k, .. }` verifies $P_R$ against the **complete post-fill field vector** $(v_1, \dots, v_n)$. For `R { .. }` (all defaults), `P6` checks $P_R[f_1 \mapsto e_1, \dots, f_n \mapsto e_n]$ once at the `type` declaration site if all fields have defaults.

#### Law A4-DEF-5 (Visibility & Encapsulation Firewall)
If record $R$ is defined in module `M` and has **any private field** (even one with a `= default` value), external modules `N != M` **CANNOT** construct $R$ using `R { ..., .. }` (`E-VIS-PRIVATE-RECORD-FIELD`).
- **Rationale:** Private fields protect module invariants (e.g., cached checksums, validated tokens). Allowing external `..` to fill private fields would let callers bypass constructor validation.

#### Law A4-DEF-6 (No-Op `..` Warning & Redundant Default Lint)
- If a caller writes `R { a: 1, b: 2, .. }` when **every** field of `R` is already explicitly provided, `gift-check` emits **`W-TYP-REDUNDANT-DEFAULT-DOTDOT`** (`MachineApplicable`: remove `, ..`).
- If a caller writes `R { host: "x", .. }` where an omitted field has **no** default, `gift-check` emits **`E-TYP-MISSING-RECORD-FIELD`** listing every missing required field with its type.

---

### 1.4 Synergy with `derive(Default)`, Wire Evolution (`#N`), Sum Variants & `fn` Parameter Defaults

| Feature | Exact Interaction with Lock A4-1 |
| :--- | :--- |
| **`derive(Default)`** | `type R = { ... } derive(Default)` synthesizes `fn R.default() -> R` iff every field either has an explicit `= expr` OR its field type implements `Default`. Explicit `= expr` **strictly overrides** `FieldType.default()`. If a field has neither, `E-TYP-DERIVE-UNSATISFIED` pinpoints the exact field. |
| **Wire Evolution (`#N` & `Codec`)** | Under Law 21 (`Doc 14`), adding a new field `max_redirects: U8 = 5 #14` to a wire-tagged record is classified as **`EXPAND` (100% backward-compatible)** in `schema.lock`. During `Codec.decode` of an older payload lacking tag `#14`, the generated decoder deterministically evaluates the field's declared default `= 5` (rather than failing decode or zero-filling). Removing a default from an existing `#N` field is classified as **`BREAKING`** in `schema.lock`. |
| **Sum-Type Variant Payloads** | Record-style enum variants support defaults and `..` identically: `type Transport = \| Http { host: Str<255>, port: U16 = 8080, tls: Bool = true }` allows `.Http { host: "api.example.com", .. }`. |
| **Function Parameter Defaults** | `fn connect(host: Str<255>, port: U16 = 8080, timeout: Duration = 30s)` (already in `APPENDIX_A` L57) obeys the exact same **Law A4-DEF-1** (pure, total, `with {}`), **Law A4-DEF-2** (no sibling-parameter dependency), and **Law A4-DEF-3** (fresh per-call-site evaluation) rules — one unified default model across the entire language. |

---

## 2. Pillar A4-2: Deep Nested Record & Tuple Updates with MVS-2A Zero-Copy Lowering

### 2.1 Surface Syntax & Supported Path Forms

Gift v1.0 supports both **type-inferred** and **explicitly typed** deep functional updates with zero new keywords:

```gift
// 1. Type-inferred deep nested record update:
let cfg2 = {
    ..cfg,
    retry.max_attempts: 5,
    retry.base_delay: 100ms,
}

// 2. Explicitly typed deep update (useful for documentation or disambiguating target type):
let cfg3 = HttpConfig {
    ..cfg,
    timeout: 60s,
    retry.jitter: false,
}

// 3. Mixed record, tuple-index (`.0`), and collection-index (`[i]`) update paths:
let next_state = {
    ..state,
    metrics.0: state.metrics.0 + 1,
    shards[shard_idx].active: true,
    shards[shard_idx].weight: 100,
}
```

#### EBNF Alignment (`APPENDIX_A` L296–305)
The existing grammar productions already support arbitrary update paths:
```ebnf
UpdateField ::= UpdatePath ":" Expr
UpdatePath  ::= UpdateRoot UpdateSeg*
UpdateRoot  ::= LowerIdent | "." IntLit
UpdateSeg   ::= "." LowerIdent | "." IntLit | "[" Expr "]"
```
Lock A4 adds **one** explicit syntax guard:
- **Zero mixing of `..base` update and trailing `..` default-fill** in the same literal (e.g., `HttpConfig { ..cfg, host: "x", .. }` is unparseable under `RecordLitBody`, since `..cfg` already supplies all omitted fields).

---

### 2.2 Static & Operational Semantics of Deep Updates

#### Law A4-UPD-1 (Atomic Snapshot Evaluation & Overlapping-Path Rejection)
Consider `{ ..base, p_1: e_1, p_2: e_2, ..., p_k: e_k }`:
1. **Evaluation Order:**
   - First, `base` is evaluated once to produce $v_{\text{base}}$.
   - Second, all dynamic index expressions inside $p_1, \dots, p_k$ and all RHS value expressions $e_1, \dots, e_k$ are evaluated **left-to-right against the pre-update scope** (so `base` in `e_2` still refers to the original `base`, never a half-mutated intermediate).
   - Third, all leaf writes are applied atomically to form the updated value $v_{\text{new}}$.
2. **Static Overlapping-Path Rejection (`E-TYP-OVERLAPPING-UPDATE-PATH`):**
   - For every pair of distinct update paths $(p_i, p_j)$ ($i < j$):
     - If $p_i$ and $p_j$ are identical (`retry.max_attempts` twice), OR
     - If one is a strict prefix of the other (`retry: new_retry` AND `retry.max_attempts: 5`),
     `gift-check` (`P1.0`) statically rejects the literal with **`E-TYP-OVERLAPPING-UPDATE-PATH`**.
   - **Dynamic Index Paths (`shards[i].a` vs. `shards[j].a`):** If two paths share a prefix up to an index segment `[e_a]` and `[e_b]`:
     - If $e_a$ and $e_b$ are syntactically identical pure expressions (`shards[i].active` and `shards[i].weight` with distinct field tails `.active` != `.weight`), they are **provably disjoint** and **coalesced into a single index lookup**!
     - If they target the **same** tail (`shards[i].active` and `shards[j].active`), `P4.1` checks `alias_rel` (Doc 60 §1.2): if $i \neq j$ is unproven, `gift-check` warns or applies deterministic left-to-right write order (for distinct dynamic indices where $i$ might equal $j$, overwriting the same leaf is permitted only when explicitly distinct variables, with `W-TYP-POTENTIAL-OVERLAPPING-INDEX-UPDATE` warning if SMT cannot prove $i \neq j$).

#### Law A4-UPD-2 (Zero Silent Auto-Vivification Through `T?` or Sum Types)
- Every intermediate segment of an `UpdatePath` MUST resolve to a **nominal/anonymous product type** (Record, Tuple) or an **indexable collection** (`Array<T, N>`, `List<T>`, `Map<K, V>` with proven-valid index/key):
  - **Through `T?` (`Option<T>`):** If `user.profile : Profile?`, writing `{ ..user, profile.address.city: "SG" }` is **statically rejected** with **`E-TYP-UPDATE-THROUGH-OPTION`** (`MachineApplicable` suggestion: `{ ..user, profile: user.profile |> map(p => { ..p, address: ... }) }` or `let Some(p) = user.profile else { ... }`). Gift NEVER silently auto-vivifies `None` or silently drops an update!
  - **Through Sum Types:** Updating through an un-narrowed sum type is rejected with **`E-TYP-UPDATE-THROUGH-SUM`** (unless flow-narrowed via `match` / `is .Variant` per Doc 33).
  - **Through `Array<T, N>` / `List<T>`:** Index `xs[i]` inside an update path obeys the exact `QF_LIA` bounds proof rule from `Doc 31` (`E-TYP-IDX-BOUNDS-UNPROVEN` if `0 <= i < xs.len()` is not proven by flow-SMT).

#### Law A4-UPD-3 (Atomic Whole-Record Refinement & Invariant Checking)
When a record or nested sub-record carries `when` refinements (e.g., `type Backoff = { min_delay: Duration, max_delay: Duration } when min_delay <= max_delay`):
- Updating `{ ..b, min_delay: 200ms, max_delay: 500ms }` from `Backoff { min_delay: 10ms, max_delay: 100ms }` would **falsely fail** if checked after updating `min_delay` alone (`200ms <= 100ms` is false!).
- **Lock:** `P6` (`gift-verify`) verifies all field refinements and record-level `when` invariants **once, bottom-up on the completed trie nodes** after all leaf updates at that node are applied. Coupled updates pass seamlessly!

#### Law A4-UPD-4 (Encapsulation, `design` Entities & `Secret<T>` Firewalls)
1. **Visibility:** Every field along `UpdatePath` MUST be visible to the caller (`E-VIS-PRIVATE-RECORD-FIELD`).
2. **`opaque` Types:** Outside their defining module, `opaque` types cannot be updated via `{ ..x, ... }` (`E-VIS-OPAQUE-UPDATE`).
3. **`design` Entities:** Persistent typestate entities (`design Order in Db`) CANNOT be updated via `{ ..order, ... }` (`E-STATE-DIRECT-UPDATE-FORBIDDEN`); all mutations MUST pass through `on` transitions so `from A -> B` and `spec` laws are never bypassed.
4. **`Secret<T>`:** Cannot project through `Secret<T>` in an update path (`E-SEC-SECRET-ACCESS`).

---

### 2.3 MVS-2A Zero-Copy Lowering Algorithm (`P4.3`–`P4.4` & Zero-`unsafe` `Rust-0` `P7`)

Naive functional record updates lower `{ ..cfg, retry.max_attempts: 5, retry.base_delay: 100ms }` into **two** sequential path-copies of `cfg` and `cfg.retry`. Gift v1.0 eliminates all redundant copies via **Path Update Trie Coalescing** integrated directly into `gift-memir` (`P4.2`–`P4.4`, `Doc 60`):

#### Step 1: Build the Path Update Trie (`P3.0` CIR -> `P4.1` `L1-MemIR`)
All `UpdateField`s of a single `{ ..base, ... }` expression are folded into a deterministic prefix tree `UpdateTrie`:

```text
Example: { ..cfg, timeout: 60s, retry.max_attempts: 5, retry.base_delay: 100ms }

UpdateTrie(root = cfg):
  ├── .timeout       := Leaf(tmp_0 = 60s)
  └── .retry         := Node(
        ├── .max_attempts := Leaf(tmp_1 = 5)
        └── .base_delay   := Leaf(tmp_2 = 100ms)
      )
```
Because `E-TYP-OVERLAPPING-UPDATE-PATH` already guarantees no leaf is an ancestor of another leaf, the trie is **100% conflict-free** and every shared intermediate node (`.retry`) is visited **at most once**.

#### Step 2: 3-Tier Zero-Copy Lowering Matrix (`P4.2`–`P4.4`)

Let `live_after(base)` be the backward liveness of `base` after the update expression (`P4.2`), and let $\sigma[\text{node}] \in \{\text{Bot}, \text{Unique}, \text{Shared}, \text{Top}\}$ be the `CowArc` uniqueness state (`P4.3`, `Doc 60 §2.1`):

| Tier | Zone & Representation | Ownership / Uniqueness State | `L1-MemIR` Lowering | Zero-`unsafe` `Rust-0` Emission | Heap Allocs | Copies |
| :-: | :--- | :--- | :--- | :--- | :-: | :-: |
| **T1** | **Zone A (`core_m0`)** (Unboxed stack struct) | `!live_after(base)` (`LastUseMove`) | **In-place stack mutation** on moved `base` | `let mut __u = cfg; __u.timeout = ...; __u.retry.max_attempts = 5; __u.retry.base_delay = ...; __u` | **0** | **0** |
| **T1b** | **Zone A (`core_m0`)** (Unboxed stack struct) | `live_after(base)` (still used later) | Single stack `CopyVal` + in-place leaf writes | `let mut __u = cfg.clone(); /* 1 memcpy */ __u.retry.max_attempts = 5; ...; __u` | **0** | **1** struct copy |
| **T2** | **Zone B/C (`CowArc<T>`)** (Large heap-boxed record) | `!live_after(base)` AND $\sigma[\text{base}] = \text{Unique}$ | **Perceus-Lite In-Place Reuse** (unboxed local promotion OR single `CowMakeMut` per trie node) | If `base` never escapes as `Shared`, `P4.3` unboxes `base` to `T` (**0 `Arc` ops!**). Otherwise, single `Arc::make_mut(&mut __u)` at root & `.retry` (fast path `rc == 1`, 0 allocs, 0 `unsafe`!). | **0** | **0** |
| **T3** | **Zone B/C (`CowArc<T>`)** (Large heap-boxed record) | `live_after(base)` OR $\sigma[\text{base}] \in \{\text{Shared}, \text{Top}\}$ | **$O(d)$ Spine Path-Copying** along `UpdateTrie` | `let mut __u = CowArc::clone(&cfg);` then `Arc::make_mut(&mut __u)` ONCE at root and ONCE at `.retry`; all untouched sibling subtrees (`tls`, `pool`, `headers`) stay shared in $O(1)$! | $O(d)$ trie internal nodes | Only $d$ ancestor nodes |

#### Concrete Side-by-Side Lowering Trace (Tier T2/T3)

**Gift v1.0 Source:**
```gift
fn tune_retries(cfg: HttpConfig) -> HttpConfig {
    {
        ..cfg,
        retry.max_attempts: 5,
        retry.base_delay: 100ms,
    }
}
```

**`L1-MemIR` (`P4.4`, `cfg` is dead after update, `CowArc`-backed):**
```text
%t0 = Const(5u8)
%t1 = Const(Duration::from_millis(100))
%u0 = LastUseMove(cfg)                    // Zero refcount bump!
%m0 = CowMakeMut(%u0)                     // Single rc==1 fast-path check at root
%m1 = CowMakeMut(FieldMut(%m0, .retry))   // Single rc==1 fast-path check at .retry (coalesced!)
Store(FieldMut(%m1, .max_attempts), %t0)
Store(FieldMut(%m1, .base_delay), %t1)
Return(%u0)
```

**Generated Zero-`unsafe` `Rust-0` (`P7`):**
```rust
fn tune_retries(mut cfg: CowArc<HttpConfig>) -> CowArc<HttpConfig> {
    let __t0: u8 = 5;
    let __t1: Duration = Duration::from_millis(100);
    {
        let __m0: &mut HttpConfig = CowArc::make_mut(&mut cfg);
        let __m1: &mut RetryPolicy = CowArc::make_mut(&mut __m0.retry);
        __m1.max_attempts = __t0;
        __m1.base_delay = __t1;
    }
    cfg
}
```

**NLL Soundness & Performance Guarantees:**
1. **Zero `rustc` NLL Borrow Traps (`T_a`–`T_e`, `Doc 60 §3`):** Because every RHS expression (`__t0`, `__t1`) and every dynamic index expression is hoisted into temporaries **before** opening the `{ let __m0 = ... }` mutation block, `cfg` is NEVER simultaneously borrowed immutably (for reading `cfg.retry.base_delay * 2`) and mutably (for writing `__m1.base_delay`).
2. **`W-MEM-COW-QUADRATIC` Integration:** If a Tier T3 (`Shared`) deep update occurs inside a `while`/`for` loop over a re-aliased handle, `P4.3` automatically fires `W-MEM-COW-QUADRATIC` (Doc 60 §2.3) so engineers never hit hidden $O(N^2)$ cloning cliffs.
3. **Zero `unsafe`:** Achieves 0 heap allocations and 0 copies on the `rc == 1` fast path using 100% safe `std::sync::Arc::make_mut` (or full unboxing when $\sigma \equiv \text{Unique}$).

---

## 3. Pillar A4-3: Ergonomic `T?` Traversal Without `?.` & Unified Postfix `?`

### 3.1 Why `?.` Stays Permanently Banned (`E-LEX-BANNED-OPERATOR`)

Gift v1.0 permanently bans `?.` (`Doc 37 §1.6`, Law 8) for **two** decisive engineering reasons:

1. **Operator Minimalism & Zero Visual Overload:** Gift already has `?` as postfix propagation (`Tier 20`), `T?` as type sugar (`Option<T>`), and `??` as right-associative coalescing (`Tier 5`). Adding `?.` introduces a fourth `?`-family operator with completely different control-flow semantics from `?`.
2. **The Lethal `user?.profile ?? fallback` Early-Return Footgun:**
   Once postfix `?` is unified across `T ! E` and `T?` (§3.3 below), if `user?.profile` were parsed as `(user?).profile`, then a JS/TS/Swift/Kotlin engineer writing:
   ```gift
   fn greeting(user: User?) -> Str? {
       let city = user?.profile?.address?.city ?? "Unknown" // LETHAL BUG IF `?.` == `(user?).`!
       .Some("Hello from {city}")
   }
   ```
   would **silently early-return `None` from `greeting`**, completely bypassing `?? "Unknown"` and `Hello from Unknown`!

#### Exact Lexical & Syntactic Boundary: `ident?.field` (Banned) vs. `f()?.field` (Valid)

To preserve **100% compatibility** with `f()?.field` (Doc 37 §1.6: *"(never collides with `f()?.field`)"*) while keeping `user?.profile` cleanly banned:

1. **Lexer (`P0.0`) remains 100% context-free:** The lexer emits atomic `TokenKind::Question` (`?`) followed by `TokenKind::Dot` (`.`) with `dot.glued_to_prev == true` (exact same `glued_to_prev` mechanism locked in `LEX-05` for `>` + `>` and `>` + `=`!).
2. **Parser (`P0.5`) `PostfixOp` Guard:** When `PostfixOp` parses `?` (`Postfix::Try`) immediately followed by `.` (`dot.glued_to_prev == true`):
   - If the receiver expression immediately before `?` is a **call, index, or parenthesized group** (`f()?.field`, `xs[0]?.name`, `(user?).profile`) -> **ALLOWED** as `FieldAccess(Try(recv), field)`!
   - If the receiver expression immediately before `?` is a **bare identifier, path, or field projection** (`user?.profile`, `a.b?.c`) -> **REJECTED** with **`E-LEX-BANNED-OPERATOR`** (`?.` is banned in Gift v1.0) with context-aware `MachineApplicable` suggestions:
     - Inside `-> U?`: suggest `let u = user?; u.profile` OR `user |> map(_.profile)`.
     - Outside `-> U?`: suggest `user |> map(_.profile)` OR `let Some(u) = user else { ... }`.
3. **Coalesce Footgun Guard (`W-TYP-TRY-BEFORE-COALESCE`):** Even on valid `f()?.field ?? "Unknown"`, if `?` occurs directly inside the LHS of `??` when the LHS's `?` targets `Option<T>` in an enclosing `-> U?` function, `gift-check` emits **`W-TYP-TRY-BEFORE-COALESCE`** warning that `?` will early-return `None` before `??` can ever run!

---

### 3.2 The Locked 3-Way Idiomatic Pattern for `T?` Traversal

Every `T?` traversal in Gift v1.0 maps cleanly to one of **three** zero-ceremony idiomatic patterns (plus unified postfix `?` in §3.3 when inside `-> U?`):

#### Pattern 1: Flat Early-Exit Guard (`let Some(x) = opt else { ... }` & `when ... else`)
Best when missing values should exit, fail with a domain error, or skip a loop iteration — completely eliminating nested `if`/`match` indentation:

```gift
fn shipping_city(user: User?) -> Str ! OrderErr {
    let .Some(u) = user else { fail .UserNotFound }
    let .Some(profile) = u.profile else { fail .MissingProfile }
    let .Some(addr) = profile.address else { fail .MissingAddress }
    let .Some(city) = addr.city else { fail .MissingCity }
    city
}
```
- **Static Typing Rule (`[T-LET-ELSE]`):** In `let Pat = e else Block`:
  - `Pat` MUST be **refutable** (irrefutable pattern emits `W-TYP-IRREFUTABLE-LET-ELSE`).
  - `Block` MUST have type `Never` (diverges via `return`, `fail`, `break`, or `continue`; non-diverging `else` block emits **`E-TYP-LET-ELSE-MUST-DIVERGE`**).
  - Bindings in `Pat` enter the enclosing block scope immediately after the statement.
- Also available via `when` guard shorthand (`Doc 33`): `when user is .Some(u) else return "Unknown"`.

#### Pattern 2: Right-Associative Short-Circuiting Coalescing (`opt ?? fallback`)
Best when providing a default value, chaining fallback `Option`s, or diverging inline:

```gift
// 1. Default value fallback (lazy RHS — never evaluated if `opt` is `.Some`):
let city: Str = user_city ?? default_city()

// 2. Chained fallbacks (Tier 5 right-associative: `a ?? (b ?? "Unknown")`):
let region: Str = req.region ?? account.default_region ?? "us-east-1"

// 3. Inline divergence (Tier 2 `fail`/`return` as RHS of `??`):
let port: U16 = cfg.override_port ?? fail .MissingPort
```

**Exact Typing Rule (`[T-COALESCE]`):**
For `e_1 ?? e_2` (Tier 5, `(lbp, rbp) = (51, 50)`, right-associative):
1. `e_1` MUST have type `Option<T>` (`T?`).
2. `e_2` is evaluated **lazily** (only when `e_1 == .None`), with **two** clean, non-overlapping result cases:
   - **Unwrap case:** If `e_2 : T` (including `e_2 : Never` via subtyping `Never <: T`), then `(e_1 ?? e_2) : T`.
   - **Chain case:** If `e_2 : Option<T>` (and expected type is `Option<T>` or unconstrained), wait — **check right-associativity!**
     In `a ?? b ?? c` where `a : Str?`, `b : Str?`, `c : Str`:
     - Right-associativity parses this as `a ?? (b ?? c)`.
     - Inner `b ?? c` has `b : Str?`, `c : Str` -> **`Str`**!
     - Outer `a ?? (b ?? c)` has `a : Str?`, `(b ?? c) : Str` -> **`Str`**!
     - What about `a ?? b` where BOTH `a : Str?` and `b : Str?` (expecting `Str?`)?
       If `e_1 : Option<T>` and `e_2 : Option<T>` (where `T` is NOT itself `Option<U>`), we have a subtle ambiguity if `e_1 : Option<Option<U>>`!
       **Lock:** To keep `[T-COALESCE]` 100% unambiguous even for nested `Option<Option<U>>`:
       - `??` ALWAYS has the single crisp signature **`Option<T> ?? T -> T`** (with `Never <: T` allowing `opt ?? fail ...` and `opt ?? return ...`).
       - Because `??` is **right-associative**, `a ?? b ?? c` (`Str? ?? Str? ?? Str`) ALWAYS type-checks as `a ?? (b ?? c) : Str` with ZERO overloading!
       - To coalesce two `Option<T>`s while **keeping** `Option<T>` (e.g., `let opt: Str? = primary |> or_else(() => backup)`), use `std.option.or_else` or `std.option.or` — zero `Option<Option<T>>` ambiguity!

#### Pattern 3: Functional Pipeline Traversal (`opt |> map(_.address) |> flat_map(_.city) ?? "Unknown"`)
Best for expression-local traversal of `T?` chains inside **any** function (regardless of return type):

```gift
// Zero parentheses needed: `|>` (Tier 10) binds tighter than `??` (Tier 5)!
let city: Str = user.profile
    |> flat_map(_.address)
    |> flat_map(_.city)
    ?? "Unknown"

// Mixing total field projections (`map`) and optional projections (`flat_map`):
let zip_prefix: Str = user.profile
    |> map(_.display_name)               // Profile -> Str        (total)
    |> map(_.trim())                     // Str -> Str            (total)
    |> filter(_.len() > 0)               // Str -> Bool           (predicate)
    ?? "Anonymous"
```

**Canonical `std.option` Combinators (Zone A `core_m0`, Zero-`alloc`, Zero-`unsafe`, Inlined in `Rust-0`):**

| Function | Signature | Semantics |
| :--- | :--- | :--- |
| `map` | `fn map<T, U>(opt: T?, f: fn(T) -> U) -> U?` | Applies `f` to `.Some(v)`; preserves `.None`. |
| `flat_map` | `fn flat_map<T, U>(opt: T?, f: fn(T) -> U?) -> U?` | Monadic bind (`and_then`); flattens nested `Option`. |
| `filter` | `fn filter<T>(opt: T?, pred: fn(T) -> Bool) -> T?` | Returns `.None` if `pred(v)` is `false`. |
| `or` | `fn or<T>(opt: T?, alt: T?) -> T?` | Eager fallback `Option`. |
| `or_else` | `fn or_else<T>(opt: T?, f: fn() -> T?) -> T?` | Lazy fallback `Option`. |
| `ok_or` | `fn ok_or<T, E>(opt: T?, err: E) -> T ! E` | Bridges `T?` into `T ! E` with explicit error value. |
| `ok_or_else` | `fn ok_or_else<T, E>(opt: T?, f: fn() -> E) -> T ! E` | Lazy bridge `T?` -> `T ! E`. |
| `zip` | `fn zip<T, U>(a: T?, b: U?) -> (T, U)?` | Combines two `Option`s into a tuple `Option`. |

*(All 8 functions are re-exported in `std.prelude` when called via `|>` on `Option<T>`, and lower to zero-overhead branch instructions in `Rust-0` with niche optimization from `Doc 50`.)*

---

### 3.3 Unified Postfix `?` Across BOTH `T ! E` AND `T?`

**Decision (Locked):** **YES** — postfix `?` (`Tier 20`) is **unified** across both `T ! E` (`Result<T, E>`) AND `T?` (`Option<T>`) when the enclosing callable returns `U?`!

```gift
// Clean linear early-return on `T?` inside a `-> Str?` function — zero `?.`, zero match pyramid:
fn user_city(user: User?) -> Str? {
    let u = user?
    let profile = u.profile?
    let addr = profile.address?
    addr.city
}

// Works seamlessly with Pipeline-Step `?` (`PREC-02`, Doc 37):
fn lookup_city(id: UserId) -> Str? with Db {
    let user = id |> find_user()?
    let profile = user.id |> find_profile()?
    profile.address |> flat_map(_.city)
}
```

#### Formal Bidirectional Typing Rules for Unified Postfix `?` (`P1.0` / `Doc 39` Extension)

Let $\tau_{\text{ret}}$ be the declared or inferred return type of the **innermost enclosing callable** (`fn`, `on`, `init`, or closure/lambda `params => body`):

| Enclosing Return Type $\tau_{\text{ret}}$ | Operand Type $e$ | Rule | Result Type of `e?` | Short-Circuit Action |
| :--- | :--- | :--- | :--- | :--- |
| `U ! E_out` *(incl. `U? ! E_out`)* | `T ! E_in` | **`[T-TRY-RESULT]`** (Doc 39 3-Tier Per-Atom Lift) | `T` | `return Err(lift(err))` |
| `U?` *(pure `Option<U>`, no `! E`)* | `T?` | **`[T-TRY-OPTION]`** (New in M39-A4) | `T` | `return Option.None` |
| `U ! E_out` *(incl. `U? ! E_out`)* | `T?` | **REJECTED** | **`E-TYP-TRY-OPTION-IN-RESULT`** | `MachineApplicable`: insert `.ok_or(decide "missing value")?` or `let .Some(x) = e else { fail ... }` |
| `U?` | `T ! E_in` | **REJECTED** | **`E-TYP-TRY-RESULT-IN-OPTION`** | `MachineApplicable`: insert `.ok()?` (explicitly discarding error `E_in`) |
| `U` *(neither `Option` nor `Result`)* | `T?` or `T ! E` | **REJECTED** | **`E-TYP-TRY-IN-PLAIN-FN`** | Suggest `?? fallback`, `let .Some(x) = ... else`, or changing return type to `-> U?` / `-> U ! E` |

#### Four Crucial Coherence Laws for Unified `?`

1. **Law A4-TRY-1 (Strict No-Implicit-Cross-Propagation):**
   - Gift **NEVER** silently converts `Option.None` into an error or silently swallows `Err(e)` into `Option.None`.
   - Inside a function returning `U? ! E_out` (i.e. `Result<Option<U>, E_out>`), `?` applies **exclusively** to the outer `! E_out` error channel (`Result`). To early-return `.Ok(.None)` from an inner `Option`, write `let .Some(x) = opt else { return .None }` — 100% explicit, zero ambiguity!
2. **Law A4-TRY-2 (Innermost Closure Locality — Zero Non-Local Returns):**
   - Inside a closure/lambda `x => ...`, postfix `?` ALWAYS targets the **closure's own return type**, NEVER the enclosing outer function.
   - Example: inside `fn f() -> Str?`, `xs |> map(x => x.name?)` has a closure returning `Str?`, producing `List<Str?>` (NOT early-returning from `f`). To propagate out of `f`, use a `for` loop (`for x in xs { let n = x.name?; ... }`).
3. **Law A4-TRY-3 (Pipeline-Step `?` Parity — `PREC-02`):**
   - `a |> f(args)?` canonically lowers in `P0.5` to `(a |> f(args))?` = `f(a, args)?`, working identically whether `f` returns `T ! E` (in `-> U ! E_out`) or `T?` (in `-> U?`).
4. **Law A4-TRY-4 (Recovery Algebra & `compensate` Interaction):**
   - Returning `.None` via `?` inside a `-> U?` function is a **normal `Ok` completion** (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, Law 19): local `with` resource scopes clean up normally, while `let x = ... compensate { ... }` saga compensations do **NOT** trigger (compensations fire strictly on `Fail`, `Cancel`, or `Halt`).
   - In `gift-check` (`P1.0`), `private fn` return-type inference (`Doc 30`) infers `-> U?` if the body uses `e?` on an `Option<T>` and returns `Option<U>` (while rejecting mixed `Option` + `Result` `?` in the same unannotated private fn with `E-TYP-TRY-OPTION-IN-RESULT`).

---

## 4. End-to-End Production Masterpiece: Before vs. After Proof

### 4.1 18-Field Production Config + High-Assurance Request + Deep Zero-Copy Update

```gift
type TlsConfig = {
    enabled: Bool = true,
    min_version: U8 when min_version >= 12 = 13,
    verify_peer: Bool = true,
    alpn_h2: Bool = true,
}

type RetryPolicy = {
    max_attempts: U8 when max_attempts >= 1 && max_attempts <= 10 = 3,
    base_delay: Duration when base_delay >= 10ms = 100ms,
    max_delay: Duration = 5s,
    jitter: Bool = true,
} when base_delay <= max_delay

type PoolConfig = {
    max_idle_per_host: U16 = 16,
    idle_timeout: Duration = 90s,
    tcp_keepalive: Duration = 60s,
}

type HttpClientConfig = {
    host: Str<255>,                                 // REQUIRED
    service_name: Str<64>,                          // REQUIRED
    port: U16 = 443,
    connect_timeout: Duration = 5s,
    request_timeout: Duration = 30s,
    max_redirects: U8 = 5,
    user_agent: Str<128> = "gift-http/1.0",
    tls: TlsConfig = TlsConfig { .. },
    retry: RetryPolicy = RetryPolicy { .. },
    pool: PoolConfig = PoolConfig { .. },
}

// 1. Day-1 ergonomic construction (2 required fields + explicit `..` fills 16 defaults!):
export fn default_stripe_client() -> HttpClientConfig {
    HttpClientConfig {
        host: "api.stripe.com",
        service_name: "payments-api",
        ..
    }
}

// 2. Deep nested atomic update — Trie-coalesced to 0-copy in-place mutation when uniquely owned:
export fn tune_for_batch_settlement(cfg: HttpClientConfig) -> HttpClientConfig {
    {
        ..cfg,
        request_timeout: 120s,
        retry.max_attempts: 5,
        retry.base_delay: 250ms,
        retry.max_delay: 10s,                       // Checked atomically with `base_delay <= max_delay`!
        pool.max_idle_per_host: 64,
    }
}

// 3. Ergonomic `T?` traversal across User -> Profile? -> Address? -> Str?:
//    (a) Expression-local anywhere via pipeline + `??`:
export fn display_city(user: User) -> Str {
    user.profile
        |> flat_map(_.address)
        |> flat_map(_.city)
        ?? "Unknown"
}

//    (b) Multi-step early-return inside `-> Str?` via unified postfix `?`:
export fn billing_postal_code(user: User?) -> Str? {
    let u = user?
    let profile = u.profile?
    let addr = profile.address?
    addr.postal_code
}

//    (c) Domain-error boundary via `let .Some(...) = ... else { fail ... }`:
export fn require_city(user: User?) -> Str ! AddressErr {
    let .Some(u) = user else { fail .UserMissing }
    let .Some(p) = u.profile else { fail .ProfileMissing }
    let .Some(a) = p.address else { fail .AddressMissing }
    a.city ?? fail .CityMissing
}
```

### 4.2 Quantitative Ergonomics & Safety Comparison

| Metric | Rust (`Default` + Builder + Lenses) | TypeScript (`?.` + `{ ...a }`) | Go (Struct Literals) | **Gift v1.0 (Lock A4)** |
| :--- | :---: | :---: | :---: | :---: |
| **18-field config (2 required, 16 defaulted)** | ~65 LOC builder or runtime `Option` fields | Unsafe `Partial<T>` or manual merge | Silent zero-value bugs (`tls: false`) | **4 LOC**, 100% static required-field check (`..`) |
| **High-assurance exhaustive mode** | Yes (without `..Default::default()`) | Yes | **No** (always silent zero-fill) | **Yes** (simply omit `..`) |
| **2-level nested update (3 leaf fields)** | 9 LOC nested `{ .. }` + manual `.clone()` | 7 LOC nested `{ ... }` + GC allocs | Mutates in place (aliasing bugs) | **6 LOC flat paths**, 0-copy MVS-2A lowering |
| **Atomic coupled invariant check on update** | Runtime `validate()` | Runtime | Runtime | **Compile-time SMT** on post-update node |
| **`T?` 3-hop chain with fallback** | `.and_then(...)` verbose closures | `u?.p?.a?.c ?? "X"` (needs `?.`) | 4 `if x != nil` blocks | `u.p \|> flat_map(_.a) \|> flat_map(_.c) ?? "X"` |
| **`T?` early-return in `-> U?`** | `user?.profile?.address?.city` (works, but `?.` footgun) | Manual `if (!x) return undefined` | Manual `if x == nil { return nil }` | `let u = user?; let p = u.profile?; ...` (zero `?.` footgun) |
| **Global keywords added** | — | — | — | **`+0`** |
| **Wall 2 TCB added** | — | — | — | **`+0 LOC`** |

---

## 5. Diagnostic Catalog Delta (`gift.diag.v1`, Sync to `Doc 44`)

| Code | Sev | Pass | Trigger | `MachineApplicable` Quick-Fix / Guidance |
| :--- | :-: | :-: | :--- | :--- |
| **`E-SYN-DEFAULT-DOTDOT-NOT-LAST`** | Error | `P0.5` | Field initializer appears after `..` in `RecordLitBody` (`R { a: 1, .., b: 2 }`). | Move `..` to the trailing position before `}`. |
| **`E-TYP-MISSING-RECORD-FIELD`** | Error | `P1.0` | Required field omitted (even with `..`), or defaulted field omitted without `..`. | If all missing fields have defaults: offer `add , ..`; otherwise insert missing required field stubs. |
| **`E-TYP-ANON-RECORD-NO-DEFAULTS`** | Error | `P1.0` | Trailing `..` or `{ .. }` used on an anonymous structural record. | Prefix with a nominal record type name `TypeName { ..., .. }`. |
| **`E-TYP-IMPURE-DEFAULT`** | Error | `P2.0` | Field or parameter default expression has non-empty effect row (`with E`) or fallible `! E`. | Move effectful initialization into a named constructor `fn Type.new(...)`. |
| **`E-VER-DEFAULT-VIOLATES-REFINEMENT`** | Error | `P6` | Declared field default `= e` fails its own `when P` refinement predicate (or all-default `{ .. }` fails type-level `when P_R`). | Prints SMT counterexample values; suggest fixing default value or refinement bound. |
| **`E-TYP-OVERLAPPING-UPDATE-PATH`** | Error | `P1.0` | Duplicate or ancestor/descendant paths in one `{ ..base, ... }` update (e.g., `retry` and `retry.max_attempts`). | Remove redundant ancestor or merge leaf updates. |
| **`E-TYP-UPDATE-THROUGH-OPTION`** | Error | `P1.0` | Intermediate segment in `UpdatePath` has type `T?` (`Option<T>`). | Rewrite to `profile: base.profile \|> map(p => { ..p, ... })` or `let .Some(p) = ... else`. |
| **`E-TYP-UPDATE-THROUGH-SUM`** | Error | `P1.0` | Intermediate segment in `UpdatePath` is an un-narrowed sum type. | Narrow via `match` or `if ... is .Variant` before updating. |
| **`E-STATE-DIRECT-UPDATE-FORBIDDEN`** | Error | `P2.5` | `{ ..entity, ... }` attempted on a `design` typestate entity. | Perform state mutations inside an `on` transition. |
| **`E-VIS-OPAQUE-UPDATE`** | Error | `P1.0` | `{ ..val, ... }` attempted on an `opaque` type outside its defining module. | Call an exported module function to update the opaque value. |
| **`E-TYP-LET-ELSE-MUST-DIVERGE`** | Error | `P1.0` | `else` block of `let Pat = e else { ... }` does not have type `Never`. | Add `return`, `fail`, `break`, or `continue` at the end of the `else` block. |
| **`E-TYP-TRY-OPTION-IN-RESULT`** | Error | `P1.0` | Postfix `?` applied to `T?` inside a function returning `U ! E` (including `U? ! E`). | `MachineApplicable`: insert `.ok_or(decide "missing value")` before `?`. |
| **`E-TYP-TRY-RESULT-IN-OPTION`** | Error | `P1.0` | Postfix `?` applied to `T ! E` inside a function returning `U?`. | `MachineApplicable`: insert `.ok()` before `?` (explicitly discarding `E`). |
| **`E-TYP-TRY-IN-PLAIN-FN`** | Error | `P1.0` | Postfix `?` used in a function returning neither `U?` nor `U ! E`. | Suggest `?? fallback`, `let .Some(x) = ... else`, or changing return type. |
| **`E-LEX-BANNED-OPERATOR`** *(updated)* | Error | `P0.5` | `ident?.field` or `a.b?.c` (`?` glued to `.` on non-call/non-index receiver). | `MachineApplicable`: rewrite to `ident \|> map(_.field)` (or `let x = ident?; x.field` inside `-> U?`). |
| **`W-TYP-REDUNDANT-DEFAULT-DOTDOT`** | Warn | `P1.0` | Trailing `..` present when 100% of fields are already explicitly initialized. | `MachineApplicable`: remove redundant `, ..`. |
| **`W-TYP-TRY-BEFORE-COALESCE`** | Warn | `P1.0` | Postfix `?` on `Option` appears directly inside the LHS of `??` (e.g., `f()?.field ?? "x"`), causing early-return before `??`. | Suggest `f() \|> map(_.field) ?? "x"`. |
| **`W-TYP-POTENTIAL-OVERLAPPING-INDEX-UPDATE`** | Warn | `P4.1` | Two dynamic index paths (`xs[i].a`, `xs[j].a`) in one update have unproven $i \neq j$. | Note left-to-right last-write-wins or add `when i != j` / separate updates. |

---

## 6. Architecture Decision Records (`ADR-M39-A4-01`..`ADR-M39-A4-04`)

### ADR-M39-A4-01: Explicit `..` Default Completion vs. Silent Omission or Builder Macros
- **Status:** Locked (Milestone 39 — v1.0 Irreversible Lock A4)
- **Decision:** Record field defaults (`field: Type = expr`) are filled **only** when the caller writes explicit trailing `..` (`HttpConfig { host: "x", .. }`). Omitting `..` enforces 100% exhaustive field initialization.
- **Rejected Alternatives:**
  1. *Silent default fill (Kotlin/Python/Go-style):* Rejected because adding a critical field with a default to a high-assurance financial or security record would silently bypass existing construction sites without compiler review.
  2. *Generated Builder structs (`@derive(Builder)`):* Violates Law 4 (zero `@`), bloats compile times and generated API surfaces, and degrades missing-required-field errors into runtime `Result` failures.
  3. *`..Default.default()` (Rust-style):* Forces every defaulted record to implement `Default` even when it has **required** fields like `host: Str<255>` (which have no sensible default!). Gift's `..` works seamlessly on **partially defaulted** records!
- **Trade-Off Accepted:** Callers write 4 extra characters (`, ..`) to opt in to defaults, buying total compile-time safety for high-assurance exhaustive construction sites.

### ADR-M39-A4-02: Pure, Sibling-Independent Field Defaults with Declaration-Site SMT Verification
- **Status:** Locked (Milestone 39 — v1.0 Irreversible Lock A4)
- **Decision:** Field defaults MUST be pure (`with {}`), total (no `! E`), and independent of `self` and sibling fields; per-field `when` refinements are verified at the `type` declaration site.
- **Rejected Alternatives:**
  1. *Allowing sibling-field references (`max_delay = base_delay * 4`):* Creates dependency-order cycles, breaks wire-decode independent field materialization (`#N`), and makes field reordering a breaking semantic change.
  2. *Allowing effectful defaults (`created_at = Clock.now()`):* Hides hidden effects inside pure record literals, violating Gift's explicit capability/effect visibility (`with Clock`) and breaking Zone A purity.
- **Trade-Off Accepted:** Coupled or effectful defaults use explicit named constructor functions (`fn HttpConfig.new(...) with Clock`), keeping record literals 100% pure, deterministic, and wire-evolution-safe.

### ADR-M39-A4-03: Path Update Trie Coalescing & Strict Non-Overlapping Deep Updates
- **Status:** Locked (Milestone 39 — v1.0 Irreversible Lock A4)
- **Decision:** Deep updates `{ ..cfg, retry.max_attempts: 5, retry.base_delay: 100ms }` evaluate RHS expressions atomically against the pre-update scope, statically reject overlapping/prefix paths (`E-TYP-OVERLAPPING-UPDATE-PATH`) and updates through `T?` (`E-TYP-UPDATE-THROUGH-OPTION`), check `when` invariants once atomically, and lower via Path Update Trie coalescing to 0-copy MVS-2A mutation (`CowArc` `rc == 1` / Zone A stack) in zero-`unsafe` `Rust-0`.
- **Rejected Alternatives:**
  1. *Desugaring into nested single-field updates:* Causes redundant $O(k \cdot d)$ spine allocations/refcount checks and triggers false intermediate invariant failures on coupled `when` predicates.
  2. *Auto-vivifying `None` paths or silently no-oping on `T?`:* Violates explicitness and causes silent lost-update bugs in production state transitions.
- **Trade-Off Accepted:** Updating inside an optional sub-record requires explicit `map` or `let .Some(...) = ... else`, making the `None` case 100% visible at the call site.

### ADR-M39-A4-04: Unified Postfix `?` on `Option<T>` Inside `-> U?` While Keeping `?.` Permanently Banned
- **Status:** Locked (Milestone 39 — v1.0 Irreversible Lock A4)
- **Decision:** Postfix `?` is unified across `T ! E` (in `-> U ! E_out`) and `T?` (in `-> U?`), with strict no-implicit-cross-propagation (`E-TYP-TRY-OPTION-IN-RESULT`, `E-TYP-TRY-RESULT-IN-OPTION`). `?.` remains permanently banned on non-call/non-index receivers (`E-LEX-BANNED-OPERATOR`), while `f()?.field` remains valid with `W-TYP-TRY-BEFORE-COALESCE` protection.
- **Rejected Alternatives:**
  1. *Allowing `?.` optional chaining:* Violates Law 8, adds a fourth `?` operator, and creates a permanent mental-model clash with early-return `?`.
  2. *Allowing `user?.profile` to parse as `(user?).profile`:* Creates the lethal `user?.profile ?? "Unknown"` silent early-return bug for every engineer with JS/TS/Swift/Kotlin muscle memory.
  3. *Banning `?` on `Option<T>` entirely:* Forces unnecessary `let .Some(x) = ... else { return .None }` boilerplate in multi-step `-> U?` lookup functions.
  4. *Implicitly lifting `T?` into `T ! E` via `?`:* Destroys error specificity and hides missing-data causes behind generic sentinel errors.
- **Trade-Off Accepted:** `??` keeps a single unambiguous `Option<T> ?? T -> T` signature (leveraging right-associativity for `a ?? b ?? c`), and multi-step `T?` traversal cleanly splits into `|>` pipelines (expression-local) vs. `let x = opt?` (early-return in `-> U?`).

---

## 7. 25-Point Constitution Verification & SSOT Sync Checklist

### 7.1 Final Constitutional Audit
- **Global Keywords:** `30` (unchanged, **`+0`**) — **PASS**
- **`@` Tokens:** `0` (unchanged, **`+0`**) — **PASS**
- **Top-Level Constructs:** `7` (unchanged, **`+0`**) — **PASS**
- **Wall 2 `{syn, sha2}` TCB:** **`+0 LOC` / `+0 crates`** — **PASS**
- **LL(2) Conflict-Freedom:** Proved in §1.2 (`.. }` vs. `.. ExprNoRec`) — **PASS**
- **Zero-`unsafe` `Rust-0` Lowering:** Proved in §2.3 (Trie-coalesced `CowArc::make_mut` / stack-in-place) — **PASS**

### 7.2 SSOT Sync Targets (For M39 Master Bundle Merge)

| Target Spec File | Exact Sync Delta Required |
| :--- | :--- |
| `APPENDIX_A_FROZEN_EBNF.ebnf` | Update `VariantInit` and `RecordLitBody` to §1.2 productions supporting trailing `..` and `{ .. }`. |
| `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` | Add `HttpConfig { host: "x", .. }`, `{ ..cfg, retry.max_attempts: 5 }`, and unified `?` on `T?` in `-> U?`. |
| `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md` | Cross-reference Lock A4-2 Path Update Trie coalescing and Lock A4-3 3-way `T?` traversal + unified `?`. |
| `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` | Clarify `Question` + glued `Dot` rule (`ident?.field` -> `E-LEX-BANNED-OPERATOR` vs. `f()?.field` allowed + `W-TYP-TRY-BEFORE-COALESCE`). |
| `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` | Add §1.2 LL(2) proof for `RecordLitBody` (`.. }` vs. `.. ExprNoRec`). |
| `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` | Add `[T-TRY-OPTION]`, `[T-COALESCE]`, `[T-LET-ELSE]`, and `A4-DEF-1..6` rules. |
| `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` | Register all 15 new/updated `gift.diag.v1` codes from §5. |
| `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` | Add §2.3 Path Update Trie coalescing pass in `P4.3`–`P4.4`. |
| `ADR_PART10_M39_*.md` | Append `ADR-M39-A4-01`..`ADR-M39-A4-04` with sequential global ADR numbers during M39 bundle assembly. |
