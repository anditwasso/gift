# Gift v1.0 Master Architecture Decision Record (ADR) Encyclopedia
## Part 10: M39 v1.0 Irreversible Usability & Soundness Locks — Row-Polymorphic HOFs, Auto-Indirection & Arenas, Map/Byte Literals, Default Fields & Unified `?`, Frozen Prelude & `main()`, `var` Invariance & Skolem Opening, Durable Branch Ledgers, `spec` Completeness & Core Desugaring, Two-Tier Governance & `export use` Facades (ADR-083 – ADR-092)

**Document Status:** Architecture-Frozen, Adversarially Hardened Single Source of Truth (SSOT)  
**Spec Coverage:** Milestone 39 v1.0 Irreversible Usability & Soundness Locks (Pure Design Only, Zero Rust Implementation — sealing the final 10 pre-freeze surface ergonomics, type-system soundness, durable concurrency ledger, formal expressiveness/desugaring, two-tier evolution governance, and module-facade contracts before Gift v1.0 `edition = "2026"` lock)  
**Scope:** Pure Design Documentation (Zero Rust Implementation) — Implicit Row-Polymorphic Higher-Order Functions (`! ..E with ..Eff`), Zone B Auto-Indirection for Recursive ADTs vs. Zone A `BoundedArena<T, N>`, Swift-Style `[k: v]` / `[:]` Map Literals & `b"..."` Byte Literals, Record Default Fields with Explicit `..` Completion & Unified Postfix `?` Across `T ! E` and `T?` (Keeping `?.` Banned), Minimal Frozen `std.prelude` & `fn main()` Lifecycle Contract, Strict `var` Invariance Under ACI `! E1 | E2` Subtyping & Skolem-Safe `Design<*>` Existential Opening, Durable `PersistedCps` × `parallel` × `race` × `compensate` Branch Ledger & Crash-Idempotent Winner/Compensation Semantics, `spec` 8-Class Expressiveness Completeness Boundary & Total Structural Desugaring Equivalence Proof into Core $\lambda_{\text{Gift}}$ v2, Two-Tier Governance Separation (v1.0 Irreversible Surface/Wire Contracts vs. Post-v1.0 Swappable Solvers/Backends), and `export use` Re-Export Facades & Diamond-Collision Static Rejection Rules  
**Companion Specifications:** `00_SUPREME_AUDIT_CONSTITUTION.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md`, `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md`, `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md`, `30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md`, `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md`, `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`, `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md`, `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md`, `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md`, `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md`, `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md`, `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md`, `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md`, `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md`, `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md`, `58_ENGINEERING_DETAIL_PERSISTED_CPS_GSP2_POSTGRES_WIRE_AND_MIGRATION.md`, `ADR_PART1..PART9`

---

## Executive Index of Part 10 Decisions

| ADR ID | Decision Title | Core Locked Invariant | Primary Milestone Locks |
| :--- | :--- | :--- | :--- |
| **ADR-083** | Implicit Row-Polymorphic Higher-Order Functions (`map`/`filter`/`fold` Lifting `! ..E with ..Eff` with Zero Call-Site Ceremony) | Stdlib & user HOFs abstract over open error/effect rows (`! ..E with ..Eff`) with automatic bidirectional call-site instantiation and zero-cost `L1-CIR` monomorphization (`E = Never` / `Eff = Pure` erasure), eliminating `try_map`/`map_with` combinator duplication completely | M35 (`ADR-048`), M36 (`ADR-054`, `ADR-057`), M37 (`ADR-068`), M38 (`ADR-074`), M39 |
| **ADR-084** | Zone B Auto-Indirection for Recursive ADTs vs. Zone A `BoundedArena<T, N>` (Eliminating `Box<T>` Syntax Noise) | Zone B detects recursive ADT SCCs in `P1.5`/`L1-MemIR` and inserts deterministic, canonical `CowArc<T>` back-edge indirection (zero `Box<T>` syntax, Perceus-reusable); Zone A forbids heap recursion (`E-ZON-RECURSIVE-ADT`) and mandates statically bounded `BoundedArena<T, N>` + `ArenaIdx<T, N>` | M21 (`ADR-021`, `ADR-022`), M37 (`ADR-070`), M38 (`ADR-078`), M39 |
| **ADR-085** | Swift-Style `[k: v]` / `[:]` Map Literals & `b"..."` Byte Literals (Zero Collision with `{}` Blocks & Records) | `[k: v]` / `[:]` map literals disambiguate cleanly in LL(2) after `[` with zero collision against `{}` blocks or `Record { field: val }` literals; `b"..."` / `br"..."` ASCII+`\xHH` byte literals lower directly to `Bytes` / `FixedBytes<N>` with zero runtime UTF-8 overhead | M30 (`ADR-007`), M36 (`ADR-053`, `ADR-055`), M38 (`ADR-073`), M39 |
| **ADR-086** | Record Default Fields with Explicit `..` Completion & Unified Postfix `?` Across `T ! E` and `T?` (Keeping `?.` Banned) | Record fields accept `P3.75` pure `const` defaults, requiring explicit `..` at construction sites (`Config { port: 9090, .. }`) to preserve field-addition auditability; postfix `?` unifies fallible `T ! E` and optional `T?` short-circuiting while keeping `?.` permanently banned (`E-SYN-OPTIONAL-CHAINING-BANNED`) | M30 (`ADR-006`), M36 (`ADR-055`, `ADR-056`, `ADR-057`), M38 (`ADR-074`), M39 |
| **ADR-087** | Minimal Frozen `std.prelude` (Pure Types/Combinators Auto-Imported; I/O Effects Always Explicit) & `fn main()` Lifecycle Contract | `std.prelude` auto-imports strictly pure core types, constructors, and coherent value effects (`Eq`/`Ord`/`Hash`/`Codec`/`Display`/`Debug`/`Default`) with zero ambient I/O capabilities; `fn main()` locks exact entrypoint signatures, root structured-concurrency nursery, exit-code mapping, and bounded `SIGTERM` drain | M20, M30 (`ADR-002`, `ADR-004`), M37 (`52_...md`), M38 (`ADR-081`), M39 |
| **ADR-088** | Strict `var` Invariance Under ACI `! E1 | E2` Subtyping & Skolem-Safe `Design<*>` Existential Opening | Mutable `var` bindings and `var` parameters are strictly invariant across types, ACI error unions, effect rows, and refinements (`E-TYP-VAR-INVARIANCE`), blocking covariant error-injection unsoundness; `Design<*>` existential opening allocates a rigid level-scoped skolem `S_k` forbidden from escaping (`E-TYP-ESCAPE-SCOPE`) | M36 (`ADR-056`, `ADR-057`, `ADR-060`), M38 (`ADR-074`), M39 |
| **ADR-089** | Durable `PersistedCps` × `parallel` × `race` × `compensate` Branch Ledger & Deterministic Crash-Idempotent Winner/Compensation Semantics | `GSP2` durable branch ledger assigns deterministic `(saga_id, step_pc, branch_idx, epoch)` identities, memoizes completed `parallel` branches across crashes, locks `race` winners via single-row CAS (`RaceWinner`), and executes `compensate` in deterministic reverse branch-index order with monotonic `CompPending -> CompDone` durability | M33 (`ADR-044`, `ADR-045`), M37 (`ADR-069`, `ADR-071`), M38 (`ADR-076`), M39 |
| **ADR-090** | `spec` 8-Class Expressiveness Completeness Boundary & Total Structural Desugaring Equivalence Proof into Core $\lambda_{\text{Gift}}$ v2 | Partitions all v1.0 verifiable specifications into 8 exhaustive orthogonal classes (`Proven` vs. `Dst`, rejecting out-of-fragment claims via `E-SPEC-OUT-OF-FRAGMENT`) and proves total, type/effect-preserving, observationally equivalent structural elaboration $\llbracket \cdot \rrbracket : \text{Surface v1.0} \to \lambda_{\text{Gift}}\text{ v2}$ with `+0 LOC` Wall 2 TCB | M30 (`ADR-016`, `ADR-017`), M34 (`20_...md`), M36 (`ADR-061`, `ADR-062`), M39 |
| **ADR-091** | Two-Tier Governance Separation — v1.0 Irreversible Surface/Wire Contracts vs. Post-v1.0 Swappable Solvers/Backends | Locks Tier 1 irreversible v1.0 contracts (30-keyword syntax, core semantics, `GFC1 v2`/`GFI1 v2`/`GSP2`/`GFCBOR1` wire formats, `{syn, sha2}` Wall 2 TCB) as frozen under `edition = "2026"`, while certifying Tier 2 internals (Wall 1 solvers, backends downstream of `L1-MemIR`, optimizers, LSP UX) as freely swappable in `v1.x` | M35 (`ADR-052`), M37 (`ADR-064`, `ADR-065`), M38 (`ADR-075`, `ADR-081`), M39 |
| **ADR-092** | `export use` Re-Export Facades & Diamond-Collision Static Rejection Rules | `export use` enables explicit, non-glob API facades (`E-MOD-GLOB-REEXPORT-BANNED`) with canonical `DefId` identity preservation; same-`DefId` diamonds deduplicate cleanly while distinct-`DefId` collisions (`E-MOD-DIAMOND-COLLISION`), cycles (`E-MOD-REEXPORT-CYCLE`), visibility widening (`E-MOD-VISIBILITY-ESCALATION`), and effect-budget laundering are statically rejected | M28, M33 (`16_...md`), M37 (`ADR-067`), M38 (`ADR-081`), M39 |

---

## ADR-083: Implicit Row-Polymorphic Higher-Order Functions (`map`/`filter`/`fold` Lifting `! ..E with ..Eff` with Zero Call-Site Ceremony)

* **Status:** Locked (Milestone 39 v1.0 Higher-Order Ergonomics & Effect/Error Polymorphism SSOT; extends `ADR-048`, `ADR-054`, `ADR-057`, `ADR-068`, and `ADR-074`)
* **Milestone Lineage:** M35 (`ADR-048` public-explicit / private-inferred rows + ACI `! E1 | E2`) $\rightarrow$ M36 (`ADR-054` return-first `-> T ! E with Eff` + `ADR-057` ACI ABI hashing) $\rightarrow$ M37 (`ADR-068` selective monomorphization) $\rightarrow$ M38 (`ADR-074` level-based bidirectional HM) $\rightarrow$ M39 (Implicit row-polymorphic HOFs eliminating `try_map`/`map_with` combinator explosion)
* **Primary Diagnostics:** `E-EFF-ROW-MISMATCH`, `E-TYP-MISMATCH`, `E-TYP-ROW-ESCAPE`, `E-ZON-EFFECT-IN-ZONEA`
* **Wall-2 TCB Impact:** `+0 LOC` (all row variables `..E` and `..Eff` instantiate and monomorphize away completely in `P1.5` $\to$ `L1-CIR` before `M0-ANF` / Wall 2)

### 1. Context
Every typed language with checked errors or algebraic effects hits the **Higher-Order Combinator Wall** on day one of production adoption:
* In Rust, `Iterator::map` cannot propagate `?`, forcing developers into `try_fold`, `map(...).collect::<Result<Vec<_>, _>>()?`, or third-party `try_map` crates—and async closures force a *third* parallel combinator family (`futures::stream::then` / `try_buffer_unordered`).
* In early effect languages (Eff, Frank, Koka without sugar), writing a simple collection transform requires verbose explicit row parameters at every signature and call site (`map<A, B, e>(xs, f)`).

Gift v1.0 already has zero-coloring structured concurrency (`ADR-071`), ACI error unions (`ADR-057`), and level-based bidirectional row unification (`ADR-074`). Without first-class **implicit row-polymorphic higher-order functions**, `std.list`, `std.map`, `std.option`, `std.result`, and `std.stream` would immediately duplicate into 4× combinator variants (`map`, `try_map`, `effect_map`, `try_effect_map`), violating both minimalism and zero-ceremony dataflow (`ADR-010`, `ADR-051`).

### 2. Considered Options
1. **Option A — Pure-Only HOFs + Duplicated `try_map` / `effect_map` Combinator Families:** Keep `map` strictly pure (`(A) -> B`) and ship separate fallible (`try_map`), effectful (`map_with`), and fallible-effectful (`try_map_with`) APIs across all 30 stdlib modules.
2. **Option B — Mandatory Explicit Row Quantifiers Everywhere:** Require users and stdlib signatures to write `fn map<A, B, err E, eff Eff>(xs: List<A>, f: (A) -> B ! E with Eff) -> List<B> ! E with Eff` and explicitly pass turbofish/row arguments whenever inference stalls.
3. **Option C — Implicit Row-Polymorphic Higher-Order Functions (`! ..E with ..Eff`) with Bidirectional Instantiation & Zero-Cost Monomorphization (Selected):** Allow open error-row (`..E`) and effect-row (`..Eff`) variables directly in function signatures (and automatically elide them in local/private HOFs), instantiate them silently at call sites from the closure's synthesized error/effect sets, and erase `E = Never` / `Eff = Pure` at `L1-CIR` monomorphization.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Combinator Explosion) Was Rejected:**
  * *4× API Surface Bloat & Pipeline Friction:* Breaks uniform `|>` pipelines (`items |> map(parse(_)?) |> filter(is_active(_)?)`) by forcing developers to switch function names every time a closure introduces a `?` or a `Db` call.
* **Why Option B (Verbose Explicit Row Syntax) Was Rejected:**
  * *New Global Keywords & Cognitive Tax:* Introducing `err`/`eff` quantifier keywords violates the permanent 30-keyword freeze (`ADR-052`) and makes everyday collection signatures look like research-paper type theory.

### 4. Locked Decision

#### 4.1 Row-Polymorphic HOF Signature Syntax (`+0` Global Keywords)
Reusing Gift's existing `..` row-spread token (`ADR-006`, `ADR-048`) and return-first signature ladder (`ADR-054`), stdlib and user-defined higher-order functions declare row polymorphism with zero new keywords:

```gift
export fn map<A, B, ..E, ..Eff>(
  xs: List<A>,
  f: (A) -> B ! ..E with ..Eff,
) -> List<B> ! ..E with ..Eff

export fn filter<A, ..E, ..Eff>(
  xs: List<A>,
  pred: (A) -> Bool ! ..E with ..Eff,
) -> List<A> ! ..E with ..Eff

export fn fold<A, Acc, ..E, ..Eff>(
  xs: List<A>,
  init: Acc,
  step: (Acc, A) -> Acc ! ..E with ..Eff,
) -> Acc ! ..E with ..Eff
```

* **Call-Site Zero Ceremony:** Callers *never* supply `..E` or `..Eff` type arguments. All four call shapes use the exact same `map`:
  ```gift
  // 1. Pure: E := Never, Eff := Pure  -> List<I64> (infallible, Zone A legal!)
  let doubled = nums |> map(_ * 2)

  // 2. Fallible: E := ParseErr, Eff := Pure -> List<Money<USD>> ! ParseErr
  let amounts = raw |> map(parse_usd(_)?)

  // 3. Effectful: E := Never, Eff := Db -> List<Account> with Db
  let accts = ids |> map(Db.load_account(_))

  // 4. Fallible + Effectful: E := DbErr | NotFound, Eff := Db, Audit
  let enriched = ids |> map(id => {
    let a = Db.load_account(id)?
    Audit.record(a.id)
    a
  })?
  ```
* **Private HOF Elision (`ADR-048`):** For non-exported (`fn`, not `export fn`) helper HOFs, omitting `! ..E with ..Eff` still infers principal row-polymorphic types automatically via `P1.5` level-based generalization (`ADR-074`).

#### 4.2 Formal Typing, Subsumption & Short-Circuit Evaluation Rules
Let $\rho_E$ denote an open ACI error-union variable and $\rho_{\text{Eff}}$ denote an open effect-row variable.
1. **Left-to-Right Deterministic Short-Circuiting:** For ordered combinators (`map`, `filter`, `fold`, `flat_map`, `any`, `all`), encountering `Err(e)` on element $i$ immediately halts iteration at $i$ and returns `Err(e)`—preserving deterministic effect ordering in both `tokio` and `SimRuntime` (`ADR-071`).
2. **Bidirectional Instantiation (`P1.5`):** At call site `map(xs, f)`:
   * First synthesize `xs : List<A>`, then check `f` against expected parameter type `(A) -> ?B ! ?E with ?Eff` (pushing `A` into `_` / lambda parameters per `ADR-059`).
   * Unify `?E` with the ACI union of all unhandled error variants inside `f` (defaulting to `Never` if infallible) and `?Eff` with the set of capabilities invoked inside `f` (defaulting to `Pure` if pure).
   * Check `?E <: E_enclosing` (when followed by `?`) and `?Eff ⊆ Eff_enclosing` (`E-EFF-ROW-MISMATCH` with dual-span `ConstraintOrigin` blame if a closure invokes an effect not held by the caller).
3. **Zone A Purity Gate:** Calling a row-polymorphic HOF inside Zone A (`core_m0`) instantiates `..Eff := Pure`; passing any effectful closure fails immediately at `P1.5` with `E-ZON-EFFECT-IN-ZONEA`.
4. **Closure Escape Prohibition:** Because effect handlers are lexically scoped (`ADR-043`, `ADR-068`), a closure capturing an active capability `Eff` cannot escape the lexical scope of its `handle` block (`E-TYP-ROW-ESCAPE`, enforced by `ADR-074` scope levels).

#### 4.3 Zero-Cost Lowering in `L1-CIR` (`ADR-068`)
During selective monomorphization (`P5`):
* When `..E == Never`, the `Result<B, Never>` discriminant collapses to 0 bytes via niche elimination (`ADR-070`), lowering `map` to a tight, branchless loop identical to hand-written pure code.
* When `..Eff == Pure`, zero capability-context arguments are threaded through the loop body; when `..Eff = {Db, Audit}`, `coherent handle` evidence parameters lower to static zero-vtable direct calls (`ADR-068`).

### 5. Formal & Practical Consequences
* **Formal:** Preserves principal row inference in `P1.5` (Rémy/Leijen row polymorphism over ACI sets) with zero runtime overhead and strict Zone A purity isolation.
* **Practical:** Permanently eliminates `try_map`, `try_filter`, `try_fold`, `map_with`, and `async_map` from Gift's entire 30-module standard library, cutting combinator surface area by ~70% while making `|>` pipelines seamlessly uniform.

### 6. Cross-References
* `30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md` (Row/error inference)
* `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md` (`std.list`/`std.iter`/`std.option`/`std.result` HOFs)
* **ADR-048** (Row Inference & ACI Unions), **ADR-054** (`-> T ! E with Eff`), **ADR-068** (Selective Monomorphization), **ADR-074** (Level-Based Bidirectional HM)

---

## ADR-084: Zone B Auto-Indirection for Recursive ADTs vs. Zone A `BoundedArena<T, N>` (Eliminating `Box<T>` Syntax Noise)

* **Status:** Locked (Milestone 39 v1.0 Recursive Data-Structure Ergonomics & Zone A/B Memory Stratification SSOT; extends `ADR-021`, `ADR-022`, `ADR-070`, and `ADR-078`)
* **Milestone Lineage:** M21 (`ADR-021` 3-Zone Stratification + `ADR-022` MVS-2A `CowArc`) $\rightarrow$ M37 (`ADR-070` Memory Layout & Zone A Stack-Bound Calculus) $\rightarrow$ M38 (`ADR-078` Perceus Static `CowArc` Reuse + `T_a..T_e` `rustc` NLL proof) $\rightarrow$ M39 (Zone B transparent recursive ADT auto-indirection vs. Zone A `BoundedArena<T, N>`)
* **Primary Diagnostics:** `E-ZON-RECURSIVE-ADT`, `E-TYP-INFINITE-NON-INDUCTIVE`, `E-MEM-ARENA-FULL`, `W-MEM-AUTO-INDIRECT`
* **Wall-2 TCB Impact:** `+0 LOC` (Zone B auto-indirection is outside Zone A/Wall 2; Zone A `BoundedArena<T, N>` lowers to a fixed-size `[Option<T>; N]` array + `U32` length checked by existing `BoundedMap`/array ground axioms)

### 1. Context
Recursive algebraic data types—ASTs, JSON/CBOR trees, rule engines, org hierarchies, and workflow DAGs—are ubiquitous in real-world software. In Rust, writing the natural definition:
```rust
enum Expr { Lit(i64), Add(Expr, Expr), Neg(Expr) }
```
fails immediately with `error[E0072]: recursive type has infinite size`, forcing `Box<Expr>` wrappers at every declaration, every constructor (`Expr::Add(Box::new(a), Box::new(b))`), and every pattern match (`Add(box a, box b)` or `*a`).

Conversely, in Gift's **Zone A (`core_m0`)**, unbounded heap allocation is **strictly forbidden** (`ADR-021`, `ADR-070`) to guarantee deterministic `<1µs` HFT step latency, zero OOM panics, and static `<=16 KB` worst-case stack bounds. Gift needs a clean, principled split that delivers **zero `Box<T>` syntax noise in Zone B** while preserving **hard static memory bounds in Zone A**.

### 2. Considered Options
1. **Option A — Require Explicit `Box<T>` Everywhere (Rust Model):** Expose a heap-pointer wrapper type `Box<T>` in Gift surface syntax and require manual wrapping/unwrapping in all recursive types.
2. **Option B — Implicit Heap Allocation in Both Zone A and Zone B (GC/Swift-Indirect Model):** Silently heap-allocate recursive ADTs everywhere, including inside `core_m0`.
3. **Option C — Zone B Deterministic Auto-Indirection (`CowArc<T>`) vs. Zone A Explicit `BoundedArena<T, N>` + `ArenaIdx<T, N>` (Selected):** Automatically break recursive ADT cycles in Zone B via canonical `CowArc<T>` back-edges (transparent in syntax and pattern matching, Perceus-reusable), while rejecting unbounded recursion in Zone A (`E-ZON-RECURSIVE-ADT`) in favor of statically bounded `BoundedArena<T, N>`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Explicit `Box<T>` Surface Syntax) Was Rejected:**
  * *Leaky Memory-Pointer Noise:* `Box<T>` breaks Gift's Mutable Value Semantics abstraction (`ADR-022`), clutters every recursive constructor and pattern match, and forces business-logic engineers to manage heap indirection manually.
* **Why Option B (Heap Allocation in Zone A) Was Rejected:**
  * *Destroys Zone A Determinism & Stack/Memory Proofs:* Hidden heap allocation inside `core_m0` violates `#![no_std]` / zero-alloc `step()` ABI (`ADR-024`) and reintroduces unbounded OOM failure modes inside verified state-machine cores.

### 4. Locked Decision

#### 4.1 Zone B Deterministic Auto-Indirection for Recursive ADTs
In **Zone B**, developers write recursive sum types (and mutually recursive sum/record types) with **zero pointer syntax**:
```gift
type Expr =
  | Lit(I64)
  | Neg(Expr)
  | Add(Expr, Expr)

fn eval(e: Expr) -> I64 {
  match e {
    .Lit(n) => n,
    .Neg(x) => -eval(x),
    .Add(l, r) => eval(l) + eval(r),
  }
}
```
1. **Cycle Detection & Canonical Back-Edge Selection (`P1.5` $\to$ `L1-MemIR`):**
   * Construct the directed type-containment graph $G_{\text{type}} = (V, E)$ where an edge $T_1 \to T_2$ exists if type $T_1$ contains $T_2$ by value (outside `List`/`Map`/`CowArc`).
   * **Uninhabited Infinite Product Rejection:** If a strongly connected component (SCC) contains a cycle with **no base-case sum variant** (e.g., `type Bad = { next: Bad }`), reject unconditionally in **both** Zone A and Zone B with **`E-TYP-INFINITE-NON-INDUCTIVE`** (zero-habitat type).
   * **Canonical Back-Edge Insertion (Zone B):** For every valid inductive SCC, traverse types and fields in canonical lexicographical `(DefId, variant_idx, field_idx)` order and mark every cycle-closing back-edge with `LayoutFlag::AutoIndirect`. Because traversal order is canonical and deterministic, `GFI1 v2` layout hashes (`ADR-067`) are 100% reproducible across all compilers and platforms.
2. **Transparent `CowArc<T>` Lowering & Perceus Reuse (`ADR-078`):**
   * Every `AutoIndirect` edge lowers in `L1-MemIR` to `CowArc<T>` (preserving MVS-2A value semantics, deep structural `Eq`/`Ord`/`Hash`/`Codec`, and `SyncPinLease` safety).
   * Pattern matching (`match e { .Add(l, r) => ... }`) automatically dereferences/borrows through the `CowArc<T>` with zero user syntax.
   * When an `Expr` tree is transformed at its last use (`eval` / `rewrite`), `ADR-078` Perceus static reuse mutates the `CowArc<Expr>` node in place in $O(1)$ without reallocating.
   * Performance-sensitive Zone B modules may enable the opt-in lint `W-MEM-AUTO-INDIRECT` to inspect every compiler-inserted indirection edge.

#### 4.2 Zone A `BoundedArena<T, N>` & Typed `ArenaIdx<T, N>`
In **Zone A (`core_m0`)**, any recursive type SCC triggers **`E-ZON-RECURSIVE-ADT`** with a structured hint recommending `BoundedArena<T, N>`:
```gift
type ExprNode =
  | Lit(I64)
  | Neg(ArenaIdx<ExprNode, 1024>)
  | Add(ArenaIdx<ExprNode, 1024>, ArenaIdx<ExprNode, 1024>)

type ExprPool = {
  nodes: BoundedArena<ExprNode, 1024>,
  root: ArenaIdx<ExprNode, 1024>,
}
```
* **Fixed Static Memory Footprint:** `BoundedArena<T, N>` stores a flat inline array `[MaybeUninit<T>; N]` (or `[Option<T>; N]` with niche compression, zero `unsafe` in `core_m0`!) + `len: U32`. Total size is statically known at compile time (`<= [limits.zone_a].max_state_bytes`).
* **Typed Capacity-Indexed Handles:** `ArenaIdx<T, N>` is a 4-byte `U32` refined with `0 <= idx < N` (and `idx < arena.len` tracked in `P4` flow-SMT or checked on lookup, returning `T ! ArenaErr` on allocation overflow `E-MEM-ARENA-FULL`).
* **Zero `Box<T>` in the Language:** Neither Zone A nor Zone B exposes a `Box<T>` surface type—Zone B automates indirection invisibly via `CowArc`, and Zone A models recursive structures via explicit statically bounded arenas.

### 5. Formal & Practical Consequences
* **Formal:** Preserves strict Zone A finite-state / zero-heap / bounded-stack soundness (`ADR-070`) while guaranteeing every Zone B recursive ADT is well-founded (inhabited) and has a unique canonical `GFI1 v2` ABI layout.
* **Practical:** Eliminates one of Rust's top ergonomic pain points (`Box::new` / recursive enum boilerplate) across all AST, tree, and business-rule code in Zone B without compromising deterministic HFT/embedded safety in Zone A.

### 6. Cross-References
* `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md` (Layout & stack bounds)
* `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` (Perceus `CowArc` reuse)
* **ADR-021** (3-Zone Stratification), **ADR-022** (MVS-2A), **ADR-070** (Memory Layout & Niche Opt), **ADR-078** (Perceus Reuse)

---

## ADR-085: Swift-Style `[k: v]` / `[:]` Map Literals & `b"..."` Byte Literals (Zero Collision with `{}` Blocks & Records)

* **Status:** Locked (Milestone 39 v1.0 Collection & Binary Literal Syntax SSOT; extends `ADR-007`, `ADR-053`, `ADR-055`, `ADR-073`, and `37_`/`38_AUDIT_*.md`)
* **Milestone Lineage:** M30 (`ADR-007` `{}` blocks) $\rightarrow$ M36 (`ADR-053` virtual `Semi` + `ADR-055` `NamedArg` `:` + `38_...md` LL(2) conflict-free proof) $\rightarrow$ M38 (`ADR-073` 6-bitset LL(2) recovery) $\rightarrow$ M39 (Swift-style `[k: v]`/`[:]` map literals & `b"..."` byte literals with formal LL(2) proof)
* **Primary Diagnostics:** `E-SYN-UNEXPECTED-TOKEN`, `E-SYN-MIXED-LIST-MAP-LIT`, `E-LEX-NON-ASCII-BYTE-LIT`, `E-LEX-INVALID-BYTE-ESCAPE`, `E-TYP-MAP-KEY-NOT-ORD`
* **Wall-2 TCB Impact:** `+0 LOC` (pure `P0.0`/`P0.5` lexical/syntactic sugar lowering directly to canonical `Map.from_entries(...)` and `Bytes` constants before `L1-CIR`)

### 1. Context
Production services, protocol encoders, test fixtures, and configuration builders construct **maps** and **byte buffers** constantly. Yet two classic syntax traps plague modern languages:
1. **The `{}` Overload Trap:** Using `{ "a": 1, "b": 2 }` for map literals collides directly with `{ stmt; expr }` block expressions (`ADR-007`) and `Record { field: val }` literals (`ADR-055`), forcing arbitrary LL($k$) backtracking or ugly `{}`-means-block-not-map ambiguities (as in JavaScript and Kotlin).
2. **Verbose Map/Byte Constructors:** Without literal syntax, engineers fall back to `Map.from_entries([("a", 1), ("b", 2)])` or `Bytes.from_slice([0x47, 0x46, 0x43, 0x31])`, degrading readability and encouraging accidental UTF-8 string-to-byte conversions at runtime.

### 2. Considered Options
1. **Option A — JSON-Style `{ k: v }` Map Literals + `Bytes.from_utf8("...")`:** Overload `{}` for blocks, records, and maps, and omit byte-string literals.
2. **Option B — Keyword-Prefixed `map { k: v }` / `bytes "..."` Literals:** Introduce contextual/global prefix keywords before `{}` or `"..."`.
3. **Option C — Swift-Style `[k: v]` / `[:]` Map Literals & `b"..."` / `br"..."` Byte Literals (Selected):** Reuse `[...]` with `:` entry separators (and `[:]` for empty map) for 100% LL(2) zero-collision disambiguation, and add `b"..."` / `br"..."` lexical byte literals (`+0` global keywords).

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (`{ k: v }`) Was Rejected:**
  * *Breaks LL(2) & Block/Map Ambiguity:* `{}` is already an empty block returning `Unit`; `{ a: b }` requires unbounded lookahead to distinguish a map entry from a block expression or record literal, breaking Gift's proven conflict-free LL(2) grammar (`38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`).
* **Why Option B (`map { ... }` / `bytes "..."`) Was Rejected:**
  * *Collides with `std.list.map` Identifier:* `map` is one of the most frequent variable and function names in the language (`ADR-083`); overloading it as a literal prefix creates parser hazards and verbose noise.

### 4. Locked Decision

#### 4.1 Swift-Style `[k: v]` and `[:]` Map Literals (Formal LL(2) Proof)
The `[` expression prefix production cleanly partitions into **3 mutually exclusive LL(2) branches**:

```ebnf
BracketExpr ::= "[" "]"                                      (* Empty List: [] *)
              | "[" ":" "]"                                  (* Empty Map:  [:] *)
              | "[" Expr ( ":" Expr ( "," Expr ":" Expr )* ","?   (* Map Literal: [k: v, ...] *)
                         | ( "," Expr )* ","? ) "]"               (* List Literal: [e1, e2, ...] *)
```

* **LL(2) Disjointness Proof:**
  * `peek(0) == RBracket` $\implies$ Empty `List<T>` (`[]`).
  * `peek(0) == Colon && peek(1) == RBracket` $\implies$ Empty `Map<K, V>` (`[:]`).
  * Otherwise, parse `first: Expr`. Then inspect `peek(0)`:
    * `peek(0) == Colon` $\implies$ Commit to `MapLit`; every subsequent element MUST be `k: v` (mixing a bare expression without `:` emits **`E-SYN-MIXED-LIST-MAP-LIT`**).
    * `peek(0) == Comma || peek(0) == RBracket` $\implies$ Commit to `ListLit`; any subsequent `:` emits **`E-SYN-MIXED-LIST-MAP-LIT`**.
  * **Zero Collision with `{}`:** `{ ... }` remains strictly reserved for code blocks and `UpperIdent { field: val }` record/struct literals.
* **Deterministic Semantics & `Ord` Key Bound:**
  * `[k1: v1, k2: v2]` evaluates keys and values strictly left-to-right; duplicate keys overwrite earlier entries deterministically (last-write-wins, with lint `W-SYN-DUPLICATE-MAP-KEY` on statically identical literal keys).
  * Targets `Map<K, V>` (deterministic `BTreeMap` backing; `K` must satisfy coherent `Ord`, else `E-TYP-MAP-KEY-NOT-ORD`) or `BoundedMap<K, V, N>` via bidirectional check-mode inference (`ADR-074`) in Zone A!

#### 4.2 `b"..."` and Raw `br"..."` / `b#"..."#` Byte Literals (`P0.0`)
The lexer (`37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md`) adds `TokenKind::ByteStringLit`:
* **Syntax:** `b"GFC1\x02\x00"` (standard escaped byte literal) and `br"raw\bytes"` / `b#"contains "quotes""#` (raw byte literal, zero escape processing).
* **Strict ASCII + Hex-Escape Discipline:** Every raw character inside `b"..."` MUST be printable ASCII (`0x20..=0x7E`, plus `\n`, `\r`, `\t`, `\\`, `\"`, `\0`, `\xHH`). Direct non-ASCII UTF-8 characters inside `b"..."` are rejected at lex time with **`E-LEX-NON-ASCII-BYTE-LIT`** (preventing silent multi-byte UTF-8 confusion in binary wire protocols); `\u{...}` Unicode escapes are likewise forbidden (`E-LEX-INVALID-BYTE-ESCAPE`).
* **Bidirectional Type Inference (`Bytes` vs. `FixedBytes<N>`):**
  * In Synth mode, `b"GFC1"` synthesizes `FixedBytes<4>` (Zone A stack-allocated `[U8; 4]`, zero heap allocation) and widens transparently to `Bytes` in Check mode when `Bytes` is expected (`let magic: Bytes = b"GFC1"`).
  * Enables zero-cost, compile-time-length-checked binary magic headers (`const MAGIC: FixedBytes<4> = b"GSP2"`) in both Zone A and Zone B.

### 5. Formal & Practical Consequences
* **Formal:** Preserves Gift's 100% conflict-free LL(2) grammar (`+0` global keywords, `+0` backtracking) and extends Zone A compile-time length indexing (`ADR-049`) directly to binary literals (`FixedBytes<N>`).
* **Practical:** Makes maps (`["USD": 100, "EUR": 85]`, `[:]`) and binary wire frames (`b"GFC1\x02\x00"`) concise, unmistakable, and 100% immune to `{}` block/record parsing ambiguities.

### 6. Cross-References
* `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` (Lexer token classes)
* `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (LL(2) grammar & proof)
* **ADR-007** (`{}` Blocks), **ADR-049** (Length-Indexed Types), **ADR-055** (`NamedArg` `:`), **ADR-073** (6-Bitset LL(2) Recovery)

---

## ADR-086: Record Default Fields with Explicit `..` Completion & Unified Postfix `?` Across `T ! E` and `T?` (Keeping `?.` Banned)

* **Status:** Locked (Milestone 39 v1.0 Record Construction & Error/Option Propagation Ergonomics SSOT; extends `ADR-006`, `ADR-055`, `ADR-056`, `ADR-057`, and `ADR-074`)
* **Milestone Lineage:** M30 (`ADR-006` `-> T ! E` + `T?`/`??`, banning `?.`) $\rightarrow$ M36 (`ADR-055` `NamedArg` `:` + `ADR-056` `RecordMember` pure `type` + `ADR-057` ACI `! E1 | E2`) $\rightarrow$ M38 (`ADR-074` Bidirectional HM) $\rightarrow$ M39 (Record default fields with explicit `..` completion & unified postfix `?` across `T ! E` and `T?`)
* **Primary Diagnostics:** `E-TYP-MISSING-RECORD-FIELD`, `E-TYP-DEFAULT-NOT-CONST`, `E-TYP-QUESTION-CONTEXT-MISMATCH`, `E-SYN-OPTIONAL-CHAINING-BANNED`
* **Wall-2 TCB Impact:** `+0 LOC` (default fields desugar syntactically in `P1.0` to evaluated `P3.75` constants; postfix `?` desugars to explicit `match` in `L0-HIR` before `M0-ANF`)

### 1. Context
Two everyday ergonomics pressures surface immediately in large production codebases (configuration structs, API request payloads, and data-lookup pipelines):
1. **Record Field Defaults vs. Exhaustiveness Safety:** A `HttpClientConfig` record with 12 fields (10 sensible defaults, 2 required) is painful to instantiate if every call site must spell out all 12 fields. Yet silently filling omitted fields (as in TypeScript/Python) destroys **refactoring safety**: adding a new security-critical field `require_tls: Bool = false` silently compiles across 200 call sites that never opted into defaulting!
2. **Unified `?` Propagation Across `T ! E` and `T?`:** Gift has both checked errors (`T ! E`) and null-safe optionals (`T?` = `Option<T>`). Allowing postfix `?` only on `T ! E` forces awkward `match` pyramids inside `-> T?` helper functions, whereas adding JavaScript-style `?.` optional chaining encourages silent null-swallowing chains (`order?.customer?.billing?.zip`) that hide domain bugs (`ADR-006`).

### 2. Considered Options
1. **Option A — Silent Omission of Defaulted Fields + `?.` Optional Chaining:** Allow omitting any defaulted field silently and add `a?.b?.c` chaining.
2. **Option B — No Default Fields (Mandatory Builder Pattern) + `Result`-Only `?`:** Require callers to specify every record field and forbid `?` inside `-> T?` functions.
3. **Option C — Record Default Fields with Mandatory Explicit `..` Completion + Unified Postfix `?` Across `T ! E` and `T?` (Keeping `?.` Permanently Banned) (Selected):** Allow `P3.75` pure `const` defaults on record fields, require explicit `..` at any call site that invokes defaults, and support uniform postfix `?` in both `-> R ! E` and `-> R?` functions while keeping `?.` banned.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Silent Omission + `?.`) Was Rejected:**
  * *Silent Schema-Evolution Bugs:* Silently filling omitted fields hides newly added fields during security/domain audits.
  * *Null-Swallowing Anti-Pattern:* `a?.b?.c` blurs *which* intermediate invariant failed and violates Gift's explicit control-flow constitution (`ADR-006`).
* **Why Option B (No Defaults + `Result`-Only `?`) Was Rejected:**
  * *Java-Style Builder Boilerplate:* Forces teams to write 40-line builder structs for every configuration record and verbose `match` boilerplate inside `-> T?` lookup helpers.

### 4. Locked Decision

#### 4.1 Record Default Fields with Explicit `..` Completion
Pure `type` records (`ADR-056`) may declare default values on any subset of fields using `= const_expr`:
```gift
export type PoolConfig = {
  dsn: Text,                              // Required (no default)
  max_conns: U16 = 32,                    // Pure P3.75 const default
  connect_timeout: Duration = 5.s,        // Pure P3.75 const default
  tls_required: Bool = true,              // Pure P3.75 const default
}
```
1. **Strict `P3.75` Purity Law:** Every default expression MUST be a pure `P3.75` compile-time `const` expression (`ADR-020`, `ADR-072`)—zero I/O, zero `Clock.now()`, zero `Random`, zero non-determinism (**`E-TYP-DEFAULT-NOT-CONST`**).
2. **Mandatory Explicit `..` Opt-In at Construction Sites:**
   * **Valid (All Fields Explicit):** `PoolConfig { dsn: url, max_conns: 16, connect_timeout: 3.s, tls_required: true }`
   * **Valid (Explicit `..` Defaults):** `PoolConfig { dsn: url, max_conns: 64, .. }` (fills `connect_timeout` and `tls_required` from their declared defaults; still **requires** every non-defaulted field like `dsn`!).
   * **Valid (Record Update Spread):** `PoolConfig { max_conns: 64, ..existing_cfg }` (takes all omitted fields from `existing_cfg`).
   * **Rejected (Silent Omission):** `PoolConfig { dsn: url }` $\implies$ **`E-TYP-MISSING-RECORD-FIELD`** listing the omitted fields and offering a 1-click `MachineApplicable` fix-it: `"add '..' to use default values for max_conns, connect_timeout, tls_required"`.
3. **Zero Wire-Evolution Ambiguity:** Because defaults are `P3.75` constants, `GFI1 v2` records every field's default constant digest, enabling `gift compat-check` to verify backward-compatible record evolution deterministically.

#### 4.2 Unified Postfix `?` Across `T ! E` and `T?` (Keeping `?.` Banned)
Postfix `?` is a single uniform early-return operator whose typing rule dispatches strictly on the **operand type** and **enclosing function return type**:

| Operand Expression `e` | Enclosing Return Type | Desugared Semantics (`L0-HIR`) | Result Type of `e?` | Diagnostic on Mismatch |
| :--- | :--- | :--- | :--- | :--- |
| `T ! E1` | `R ! E2` (with `E1 <: E2` under ACI union) | `match e { Ok(v) => v, Err(err) => return Err(upcast(err)) }` | `T` | `E-TYP-MISMATCH` (if `E1 ⊄ E2`) |
| `T?` (`Option<T>`) | `R?` (`Option<R>`) | `match e { Some(v) => v, None => return None }` | `T` | `E-TYP-QUESTION-CONTEXT-MISMATCH` |
| `T?` (`Option<T>`) | `R ! E2` | **Rejected** (never invents an error from `None`!) | — | `E-TYP-QUESTION-CONTEXT-MISMATCH` (fix-it: `e ?? fail MyErr` or `e.ok_or(MyErr)?`) |
| `T ! E1` | `R?` (`Option<R>`) | **Rejected** (never silently discards an error!) | — | `E-TYP-QUESTION-CONTEXT-MISMATCH` (fix-it: `e.ok()?` to explicitly discard `E1`) |

* **Permanent Ban on `?.` (`ADR-006`):** Token sequence `?.` remains a hard parse error (**`E-SYN-OPTIONAL-CHAINING-BANNED`**) with a `MachineApplicable` fix-it suggesting explicit `x?.field` $\to$ `x?.field` replacement via `x?.` $\to$ `(x?).field` (inside `-> R?`) or `match x { Some(v) => ..., None => ... }` / `??`.
* **Zero Cross-Domain Silent Coercion:** `?` *never* silently turns `Err(e)` into `None` (losing error diagnostics) or `None` into an arbitrary `Err`; cross-bridging is always 1 explicit token (`?? fail Err` or `.ok()?`).

### 5. Formal & Practical Consequences
* **Formal:** Preserves structural exhaustiveness on record construction without sacrificing default ergonomics, and keeps `?` strictly type-preserving and information-lossless across both `Result` (`T ! E`) and `Option` (`T?`).
* **Practical:** Eliminates builder-pattern boilerplate for config/DTO records while making `-> T?` lookup chains as clean as `-> T ! E` pipelines—without ever introducing JavaScript's `?.` null-swallowing hazards.

### 6. Cross-References
* `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (Record & `?` typing rules)
* **ADR-006** (`-> T ! E`, `T?`/`??`, `?.` Ban), **ADR-020** (`P3.75 const`), **ADR-055** (`NamedArg` `:`), **ADR-056** (`RecordMember`), **ADR-057** (ACI Error Unions)

---

## ADR-087: Minimal Frozen `std.prelude` (Pure Types/Combinators Auto-Imported; I/O Effects Always Explicit) & `fn main()` Lifecycle Contract

* **Status:** Locked (Milestone 39 v1.0 Auto-Imported Prelude & Process Entrypoint Lifecycle SSOT; operationalizes `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md`, `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md`, and `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md`)
* **Milestone Lineage:** M20 (Minimal `std.prelude` + `SIGTERM` graceful shutdown) $\rightarrow$ M30 (`ADR-002` 7 top-level constructs + `ADR-004` `UpperIdent` law) $\rightarrow$ M37 (`52_...md` Stdlib-30 unification) $\rightarrow$ M38 (`ADR-081` Zero-RCE supply-chain effect firewall) $\rightarrow$ M39 (Exact frozen `std.prelude` export table & `fn main()` lifecycle contract)
* **Primary Diagnostics:** `E-EFF-UNIMPORTED-CAPABILITY`, `E-TYP-INVALID-MAIN-SIG`, `E-SEC-SECRET-LEAK`, `E-MOD-PRELUDE-SHADOW`
* **Wall-2 TCB Impact:** `+0 LOC` (pure `P1.0` name-resolution root scope and Zone C host entrypoint wrapper; Wall 2 never inspects `fn main()`)

### 1. Context
Every language must answer two seemingly mundane questions that become **irreversible on v1.0 launch day**:
1. **What is in scope in an empty `.gift` file before any `use` statement?** Put too little in `std.prelude` and every 10-line file begins with 8 boilerplate imports (`Option`, `Result`, `List`, `Text`, `Eq`, `Ord`). Put too much in `std.prelude`—especially I/O helpers like `println!`, `std.fs`, or `Clock.now()`—and you violate Gift's **Zero Ambient Authority** law and invite silent name collisions for the next decade.
2. **What is the exact runtime contract of `fn main()`?** Production cloud services need unambiguous, zero-surprise rules for valid `main` signatures, capability wiring, structured-concurrency root nursery lifetime, exit-code mapping, `Secret<T>` redaction on error exit, and `SIGTERM`/`SIGINT` graceful shutdown draining.

### 2. Considered Options
1. **Option A — Empty Prelude (Import Everything Manually) + Unspecified Host `main()`:** Force manual `use std.core.{Option, Result, List, Text, ...}` in every file and leave exit codes and `SIGTERM` handling to user-written boilerplate.
2. **Option B — Kitchen-Sink Prelude Including `print`/`println`/`env`/`fs`:** Auto-import I/O and OS functions globally (Python/Rust-style `println!`) to save 1 line in "Hello, World".
3. **Option C — Minimal Frozen Pure-Only `std.prelude` + Deterministic `fn main()` Capability & Graceful-Shutdown Contract (Selected):** Auto-import strictly pure foundational types, constructors, and value effects (`Eq`/`Ord`/`Hash`/`Codec`/`Display`/`Debug`/`Default`), require explicit `use` + `with` for every I/O capability, and lock `fn main()`'s exact 4-phase OS lifecycle.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Empty Prelude) Was Rejected:**
  * *Ceremony Tax on Every File:* Repeating `use std.core.{Some, None, Ok, Err, List, Map, Text}` in every single module adds pure visual noise without increasing safety.
* **Why Option B (Kitchen-Sink I/O Prelude) Was Rejected:**
  * *Destroys Zero Ambient Authority:* Making `Console`/`Env`/`Clock` ambient breaks Gift's capability-security model (`ADR-081`), hides side effects in code reviews, and pollutes Zone A (`core_m0`) with illegal host symbols.

### 4. Locked Decision

#### 4.1 Exact Frozen `std.prelude` Inventory (100% Pure, Zero I/O)
Every `.gift` module implicitly begins with `use std.prelude.*` (the **sole** wildcard import permitted by the language, hard-frozen in `edition = "2026"`). Modules may opt out with `use std.prelude.{}` (`no_prelude` equivalent, zero `@` attributes).

| Category | Exact Frozen Symbols in `std.prelude` | Ambient I/O / Authority? |
| :--- | :--- | :--- |
| **Primitive & Core Value Types** | `Bool`, `I8`, `I16`, `I32`, `I64`, `I128`, `U8`, `U16`, `U32`, `U64`, `U128`, `F64` (Zone B/explicit), `Char`, `Text`, `Bytes`, `FixedBytes`, `Unit`, `Never` | **None** (100% pure) |
| **Core Containers & Algebraic Types** | `Option`, `Result`, `List`, `Map`, `Set`, `BoundedList`, `BoundedMap`, `BoundedSet`, `BoundedArena`, `ArenaIdx` | **None** (100% pure) |
| **Domain Primitives & Mode 3 Wrappers** | `Decimal`, `Money`, `Duration`, `Untrusted`, `Verified`, `Secret`, `StaleView`, `ExitCode` | **None** (100% pure) |
| **Constructors & Pure Functions** | `Some`, `None`, `Ok`, `Err`, `min`, `max`, `clamp`, `abs` | **None** (100% pure) |
| **Pure Coherent Value Effects (`ADR-043`)** | `Eq`, `Ord`, `Hash`, `Codec`, `Display`, `Debug`, `Default`, `Zero` | **None** (100% pure) |

* **Explicitly Excluded from `std.prelude` (MUST Be Imported & Declared via `with`):** `Console` (`std.io.Console`), `Fs` (`std.fs.Fs`), `Net` (`std.net.Net`), `Db` (`std.db.Db`), `Clock` (`std.time.Clock`), `Random` (`std.rand.Random`), `Env` (`std.env.Env`), `Http` (`std.http.Http`), `Crypto` (`std.crypto`). Referencing any capability without importing and declaring it fails with **`E-EFF-UNIMPORTED-CAPABILITY`**.

#### 4.2 Exact `fn main()` Signatures & 4-Phase Process Lifecycle Contract
A binary package's entrypoint module (`src/main.gift`) defines exactly one `fn main` matching one of the **4 canonical signatures** (any other signature fails with **`E-TYP-INVALID-MAIN-SIG`**):
```gift
fn main()                                           // Pure / infallible -> ExitCode(0)
fn main() -> Unit ! E                               // Fallible -> 0 on Ok, 1 on Err
fn main() -> Unit ! E with Cap1, Cap2, ...          // Standard production service
fn main(args: Args) -> ExitCode ! E with Cap1, ...  // Explicit CLI args & exit code
```
*(In `fn main`, `Cap1, Cap2, ...` MUST be drawn from the host-bindable root capabilities provisioned by the Zone C `host_rt` harness—`Console`, `Env`, `Clock`, `Random`, `Fs`, `Net`, `Db`, `Http`, `Signal`, `SecretSink`.)*

**4-Phase Deterministic Process Lifecycle (Zone C `host_rt`):**
1. **Phase 1 — Deterministic Bootstrap:** Parse `Args`, initialize `SecretSink` / `zeroize` guards, install structured-concurrency root nursery (`tokio` runtime in prod, `SimRuntime` in DST), and wire only the exact capabilities listed in `main`'s `with` clause (effect-pruned host, `ADR-027`).
2. **Phase 2 — Execution & Root Nursery Invariant:** Execute `main` inside the root nursery. `main` cannot return until every child task spawned via `parallel`/`race` inside it has terminated cleanly (`ADR-071`).
3. **Phase 3 — Bounded Graceful Shutdown (`SIGTERM` / `SIGINT`):** Receiving `SIGTERM` triggers cooperative cancellation on the root nursery, stops accepting new inbound requests, flushes in-flight `PersistedCps` checkpoints & `compensate` handlers up to `[runtime].shutdown_grace_period` (default `25s`, leaving 5s margin before Kubernetes's 30s `SIGKILL`), and exits with `143` (`128 + 15`) if shutdown completed via signal.
4. **Phase 4 — Exit-Code & `Secret<T>`-Safe Error Reporting:**
   * `Ok(Unit)` $\implies$ exit `0`.
   * `Ok(ExitCode(n))` $\implies$ exit `n`.
   * `Err(e)` $\implies$ emit structured diagnostic to `stderr` via `Display`/`Debug` (guaranteed free of `Secret<T>` by `ADR-023`/`ADR-082` Mode 3 IFC) and exit `1`.

### 5. Formal & Practical Consequences
* **Formal:** Establishes a minimal, frozen, capability-free root namespace (`std.prelude`) that upholds Zero Ambient Authority in every file, paired with a deterministic, leak-free OS process lifecycle.
* **Practical:** "Hello, World" is 2 lines (`use std.io.Console` + `fn main() with Console { Console.println("Hello, Gift!") }`), while 100k-LOC services inherit production-grade `SIGTERM` draining and effect-pruned startup automatically.

### 6. Cross-References
* `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md` & `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md` (`std.core`/`std.prelude`)
* `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md` (`SIGTERM` drain & exit codes)
* **ADR-002** (7 Top-Level Constructs), **ADR-027** (Effect-Pruned Host), **ADR-071** (Structured Concurrency), **ADR-081** (Effect-Budget Firewall)

---

## ADR-088: Strict `var` Invariance Under ACI `! E1 | E2` Subtyping & Skolem-Safe `Design<*>` Existential Opening

* **Status:** Locked (Milestone 39 v1.0 Type-System Soundness Closure SSOT; closes two subtle pre-freeze soundness holes in `ADR-056`, `ADR-057`, `ADR-060`, and `ADR-074`)
* **Milestone Lineage:** M36 (`ADR-056` `var` splitting + `ADR-057` ACI `! E1 | E2` subtyping + `ADR-060` `Design<*>` existential wildcard) $\rightarrow$ M38 (`ADR-074` Remy/Kiselyov level-based HM & Rank-2 skolem escape check) $\rightarrow$ M39 (Formal `var` invariance & Skolem-safe `Design<*>` existential opening soundness lock)
* **Primary Diagnostics:** `E-TYP-VAR-INVARIANCE`, `E-TYP-ESCAPE-SCOPE`, `E-STATE-EXISTENTIAL-UNREFINED`, `E-TYP-MISMATCH`
* **Wall-2 TCB Impact:** `+0 LOC` (enforced strictly inside `P1.5` `gift-check` before `L1-CIR` / `M0-ANF`; Wall 2 only sees monomorphic concrete state types)

### 1. Context
Adding expressive subtyping and existential types to an otherwise sound type system historically creates **two notorious soundness holes** if not locked mathematically before v1.0:
1. **The Mutable `var` Covariance Trap (Java `String[] <: Object[]` Redux):** Gift's anonymous ACI error unions (`ADR-057`) admit width subtyping:
   $$T \ ! \ E_1 \ <: \ T \ ! \ (E_1 \mid E_2) \qquad \text{and} \qquad T \ ! \ \text{Never} \ <: \ T \ ! \ E$$
   If a mutable `var` binding or call-site `var` parameter (`ADR-008`, `ADR-022`) were treated covariantly in `E`, a callee accepting `var slot: Order ! (DbErr | Timeout)` could be passed `var my_slot: Order ! DbErr` and write `Err(Timeout)` into `slot`—silently injecting an undeclared `Timeout` variant into `my_slot` and crashing exhaustive `match` / `catch` handlers!
2. **The `Design<*>` Existential Opening / Cross-Entity Confusion Trap:** Gift allows heterogeneous collections of state machines via `Design<*>` (`List<Order<*>>`, `ADR-060`), which represents the existential type $\exists S \in \text{States}(\text{Order}).\ \text{Order}\langle S \rangle$. If two `Order<*>` values `o1` and `o2` were opened into the same wildcard token `*`, a naive typechecker might allow unifying `o1`'s unknown state with `o2`'s unknown state—or allow a narrowed state witness to escape its `match` arm into an outer `var`!

### 2. Considered Options
1. **Option A — Covariant `var` with Runtime Tag Checks + Untyped `Design<*>` Dynamic Casts:** Allow covariant `var` passing and insert runtime `panic!` assertions when an unexpected error or typestate is written back.
2. **Option B — Ban Error Unions Inside `var` & Ban `Design<*>` Collections:** Prohibit storing `T ! E` in `var` variables and forbid heterogeneous `List<Order<*>>`.
3. **Option C — Strict `var` Invariance Across All Type/Error/Effect/Refinement Positions + Level-Scoped Rigid Skolem Opening for `Design<*>` (Selected):** Enforce exact type equality (`=`, invariant) for all mutable `var` references while keeping immutable `let` covariant, and reuse `ADR-074`'s Remy/Kiselyov scope-level mechanism to open every `Design<*>` into a unique, non-escaping rigid skolem `S_k`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Runtime Checks) Was Rejected:**
  * *Violates Zero-Panic Soundness:* Reintroduces Java's `ArrayStoreException` at runtime, breaking Gift's promise that well-typed programs never hit an unhandled error variant or illegal typestate transition.
* **Why Option B (Ban `T ! E` in `var` / Ban `Design<*>`) Was Rejected:**
  * *Breaks Real-World Ergonomics:* Retry loops naturally mutate `var last: T ! E`, and persistence queries (`Db.list_orders() -> List<Order<*>>`) require heterogeneous collections of designs in different lifecycle states.

### 4. Locked Decision

#### 4.1 Strict `var` Invariance Rule (`P1.5`)
Define the variance polarity of every Gift type position:
* **Immutable `let` bindings, return positions, and by-value arguments:** **Covariant** in `T`, ACI error union `E`, and effect row `Eff`; **contravariant** in function parameter types.
* **Mutable `var` bindings (`var x: τ`), call-site `var` parameters (`fn f(var x: τ)`), and mutable `design` fields:** **Strictly Invariant** in `τ` (covering base type, ACI error union `E`, effect row `Eff`, dimension `D`, and refinement predicate `φ`):

$$\frac{\Gamma \vdash x : \text{var}\ \tau_1 \qquad \tau_1 \equiv_{\text{ACI}} \tau_2 \quad (\text{NOT merely } \tau_1 <: \tau_2)}{\Gamma \vdash f(\text{var}\ x) : \dots} \quad \text{(T-Var-Inv)}$$

* **Exact Rejection Behavior:** Passing `var x: Order ! DbErr` to `fn retry(var slot: Order ! (DbErr | Timeout))` fails statically with **`E-TYP-VAR-INVARIANCE`**, explaining: *"mutable `var` parameter is invariant in error union: callee could write `Timeout` into `x` which only permits `DbErr`."*
* **Permitted Safe Alternative:** Upcasting by value into a fresh immutable or widened binding (`var widened: Order ! (DbErr | Timeout) = x`) is sound and allowed because `widened` owns a distinct value under MVS-2A (`ADR-022`).

#### 4.2 Skolem-Safe `Design<*>` Existential Opening (`P1.5`)
`D<*>` is formally the existential type $\exists S \in \text{States}(D).\ D\langle S \rangle$. Opening a `D<*>` value obeys **3 strict rules** reusing `ADR-074`'s integer scope levels:

1. **Fresh Rigid Skolem Per Opened Value:** Inspecting or binding `d: D<*>` allocates a **globally fresh rigid skolem state constant** `S_k` tagged with `skolem_level = current_level + 1`:
   $$\frac{\Gamma \vdash e : D\langle * \rangle \qquad S_k \text{ fresh at level } \ell + 1 \qquad \Gamma, x : D\langle S_k \rangle \vdash body : \tau \qquad S_k \notin \operatorname{FTV}(\tau)}{\Gamma \vdash \text{open}(e)\ \text{as}\ x \text{ in } body : \tau} \quad \text{(T-Exist-Open)}$$
   Two distinct `Order<*>` values `o1` and `o2` receive distinct skolems `S_1 != S_2` and **never unify** unless both are explicitly refined to the same concrete state via `match`.
2. **State-Tag Refinement Before Transition:** Calling a state-restricted transition `on ship from Paid -> Shipped` on `d: Order<S_k>` is rejected with **`E-STATE-EXISTENTIAL-UNREFINED`** until `match d.state { .Paid => ... }` narrows `S_k = Paid` in that arm's path context $\Phi$ (`ADR-058`).
3. **Skolem Escape Prohibition (`E-TYP-ESCAPE-SCOPE`):** Because `S_k.skolem_level = current_level + 1`, `ADR-074`'s level-based occurs-check automatically rejects returning `d: Order<S_k>` directly from the opening scope or assigning it to an outer `var` without re-packing it into `Order<*>` (or returning a concrete state `Order<Shipped>` after refinement).

### 5. Formal & Practical Consequences
* **Formal:** Restores complete **Progress + Preservation** (Wright–Felleisen syntactic type soundness) for Gift v1.0 across the full interaction of MVS-2A `var` mutation, ACI error-union subtyping, and existential typestates—in ~25 lines of `P1.5` level-checking logic.
* **Practical:** Developers can freely store `List<Order<*>>` and mutate `var` error/result slots with full static safety and crisp dual-span diagnostics whenever a sound re-pack or explicit widening is needed.

### 6. Cross-References
* `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (Variance & typestate judgments)
* `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md` (Level-based HM & skolem checks)
* **ADR-056** (`var` Splitting), **ADR-057** (ACI Error Unions), **ADR-060** (`Design<*>` & `reenter`), **ADR-074** (Level-Based HM)

---

## ADR-089: Durable `PersistedCps` × `parallel` × `race` × `compensate` Branch Ledger & Deterministic Crash-Idempotent Winner/Compensation Semantics

* **Status:** Locked (Milestone 39 v1.0 Durable Structured Concurrency & Saga Crash-Recovery SSOT; closes the cross-feature intersection of `ADR-044`, `ADR-045`, `ADR-069`, `ADR-071`, and `ADR-076`)
* **Milestone Lineage:** M33 (`ADR-044` `StaleView` decay + `ADR-045` `gift_idempotency` `CommittedOk -> Compensated`) $\rightarrow$ M37 (`ADR-069` `PersistedCps` & `GSP2` + `ADR-071` `tokio`/`SimRuntime` structured concurrency) $\rightarrow$ M38 (`ADR-076` canonical lock ordering & `GSP2` MAC) $\rightarrow$ M39 (Durable Branch Ledger for `PersistedCps` × `parallel` × `race` × `compensate`)
* **Primary Diagnostics:** `E-EFF-NON-IDEMPOTENT-IN-RACE`, `E-CPS-UNCOMPENSATED-PARALLEL`, `E-WIRE-GSP2-LEDGER-CORRUPT`, `W-IDEMP-MISSING-COMPENSATE`
* **Wall-2 TCB Impact:** `+0 LOC` (Zone B durable runtime & `GSP2` Postgres/SQLite persistence protocol; Wall 2 verifies pure Zone A transitions only)

### 1. Context
Individually, Gift's durable continuations (`PersistedCps<S>` + `GSP2`, `ADR-069`), structured concurrency (`parallel`/`race`, `ADR-071`), and saga compensation (`compensate` + `gift_idempotency`, `ADR-045`) are each well-specified. Their **4-way intersection**—a durable saga that crashes mid-`parallel`, mid-`race`, or mid-`compensate` and replays on another worker—is where real-world workflow engines (Temporal, Durable Functions, custom sagas) suffer catastrophic double-charges and split-brain bugs:
1. **Crash Mid-`parallel`:** Branch 0 (`charge_card`) committed externally and returned `Ok(tx_id)`; Branch 1 (`reserve_inventory`) was in flight when the pod died. On replay, naive re-execution re-runs Branch 0 or loses `tx_id` needed for compensation.
2. **Crash Mid-`race` (Winner Switching):** Branch 0 (`stripe_pay`) won the race and returned `Ok`, then the pod crashed *before* persisting the next saga step. On replay, Branch 1 (`adyen_pay`) responds 2ms faster and wins—now **both** processors charged the customer!
3. **Crash Mid-`compensate`:** Compensation refunded Branch 2, then crashed before refunding Branch 1. Naive replay refunds Branch 2 a second time or runs compensations in nondeterministic completion order (breaking `SimRuntime` DST bit-exactness, `ADR-071`).

### 2. Considered Options
1. **Option A — Forbid `parallel` and `race` Inside `PersistedCps` Workflows:** Restrict durable sagas to strictly sequential steps.
2. **Option B — Best-Effort In-Memory `parallel`/`race` Re-Run on Replay:** Re-execute the entire `parallel`/`race` block from scratch after any crash and rely solely on downstream APIs being idempotent.
3. **Option C — Durable `GSP2` Branch Ledger (`gift_cps_branches`) with Deterministic Branch Keys, Single-Row CAS `RaceWinner` Lock & Monotonic Reverse-Index Compensation Journal (Selected):** Persist per-branch state transitions in a transactional relational ledger keyed by `(tenant_id, saga_id, step_pc, branch_idx, epoch)` under the same `GSP2` BLAKE3-keyed MAC (`ADR-076`), guaranteeing crash-idempotent replay and bit-exact `tokio`/`SimRuntime` parity.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Ban `parallel`/`race` in Sagas) Was Rejected:**
  * *Unacceptable Production Latency:* Real payment/checkout sagas fan out fraud checks, inventory holds, and shipping quotes concurrently (`parallel`) and race primary/fallback providers or timeouts (`race`).
* **Why Option B (Re-Run Entire Block on Replay) Was Rejected:**
  * *Winner-Switching Double-Charge Bug:* Re-running `race` after a crash allows a different provider to win, and re-running `parallel` breaks deterministic `SimRuntime` replay when side-effect order changes.

### 4. Locked Decision

#### 4.1 The Durable Branch Ledger (`gift_cps_branches` + `GSP2` Binding)
Whenever `L1-CIR` lowers a `parallel { b_0, ..., b_{k-1} }` or `race { b_0, ..., b_{k-1} }` inside a `PersistedCps` workflow at continuation point `step_pc: U32`, each branch $i \in [0, k)$ is assigned a **deterministic, replay-invariant identity**:
$$\text{BranchKey} = (\text{tenant\_id}, \ \text{saga\_id}, \ \text{step\_pc}, \ \text{branch\_idx}: \text{U16}, \ \text{epoch}: \text{U32})$$
$$\text{IdempKey}_i = \text{BLAKE3}(\text{"GIFT:CPS:BRANCH:V1\textbackslash 0"} \parallel \text{BranchKey})$$

Each branch's lifecycle is persisted as a monotonic state machine in `gift_cps_branches` (authenticated by the tenant's `GSP2` BLAKE3-keyed MAC, `ADR-076`):

| Ledger Status | Allowed Next States | Persisted Payload | Replay Behavior After Crash |
| :--- | :--- | :--- | :--- |
| **`Pending`** | `InFlight` | None | Dispatch branch with deterministic `IdempKey_i` |
| **`InFlight`** | `Completed`, `Failed`, `Cancelled` | Outbound `IdempKey_i` | Re-dispatch with **identical** `IdempKey_i` (downstream deduplicates via `gift_idempotency`) |
| **`Completed`** | `CompPending` | `GFCBOR1(val)` + `comp_args` | **Never re-executed**; rehydrate `val` directly from ledger |
| **`Failed`** | Terminal (or retry epoch $+1$) | `GFCBOR1(err)` | Rehydrate `err`; trigger cancellation + compensation of sibling `Completed` branches |
| **`Cancelled`** | `CompPending` (if side effect committed) or Terminal | None | Verify downstream `gift_idempotency`; if `CommittedOk`, transition to `CompPending` |
| **`CompPending`** | `CompDone` | `GFCBOR1(comp_args)` | Execute `compensate` handler with `BLAKE3("GIFT:CPS:COMP:V1\0" || BranchKey)` |
| **`CompDone`** | Terminal | Compensation receipt hash + `ADR-045` `Compensated` tombstone | **Never re-executed**; skip to next uncompensated branch |

#### 4.2 Exact `parallel`, `race`, and `compensate` Crash-Idempotent Rules
1. **Durable `parallel` Barrier:**
   * All $k$ branches run concurrently; each branch commits its `Completed(GFCBOR1(val))` row independently.
   * On crash and replay, `Completed` branches are rehydrated in $O(1)$ without external calls; only `Pending`/`InFlight` branches resume.
   * If **any** branch enters `Failed(err)`, the runtime (a) cancels all `InFlight` siblings, (b) awaits their cancellation settlement (catching any late `CommittedOk` via `gift_idempotency`), and (c) runs `compensate` for every `Completed` (or late-committed) branch in **strict reverse branch-index order** (`k-1` down to `0`)—guaranteeing 100% deterministic ordering independent of network jitter!
2. **Crash-Idempotent `race` Winner Lock (Single-Row CAS):**
   * The first branch $w$ to finish executes an atomic single-row compare-and-swap into `gift_cps_race_winner`:
     ```sql
     INSERT INTO gift_cps_race_winner (tenant_id, saga_id, step_pc, epoch, winner_idx, result_cbor, mac)
     VALUES ($1, $2, $3, $4, $5, $6, $7)
     ON CONFLICT (tenant_id, saga_id, step_pc, epoch) DO NOTHING;
     ```
   * **Permanent Winner Lock:** Once committed, `winner_idx = w` is immutable. On any subsequent crash/replay, the workflow reads `winner_idx` directly and **never switches winners**.
   * **Loser Cleanup & Tombstoning:** Every losing branch $j \neq w$ is cancelled; if branch $j$ raced past cancellation and committed an external side effect, its `compensate` handler is enqueued as `CompPending` and its `gift_idempotency` entry is atomically tombstoned `CommittedOk -> Compensated` (`ADR-045`).
   * **Static Safety Gate (`P2`):** Any effectful branch inside a durable `race` that mutates external state without a `compensate` handler or idempotent capability emits **`E-EFF-NON-IDEMPOTENT-IN-RACE`**.
3. **Bit-Exact `tokio` $\equiv$ `SimRuntime` Parity:** Because compensation order is reverse `branch_idx` (not wall-clock completion order) and `RaceWinner` is deterministically recorded in `GFTREC01`, `SimRuntime` DST injects crashes at every single ledger state transition (`Pending`, `InFlight`, `RaceWinner`, `CompPending`) and proves zero double-charges and zero orphaned holds.

### 5. Formal & Practical Consequences
* **Formal:** Proves **Crash-Idempotent Observational Equivalence** for durable `parallel`/`race`/`compensate` sagas: injecting any finite sequence of process crashes and restarts yields the exact same final external state and `GFCBOR1` saga output as a crash-free run with the same winner.
* **Practical:** Engineers write ordinary `parallel { ... }`, `race { ... }`, and `compensate { ... }` inside durable workflows and automatically get bank-grade crash recovery, winner locking, and deterministic DST fault injection.

### 6. Cross-References
* `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md` (`tokio`/`SimRuntime` & `GFTREC01`)
* `58_ENGINEERING_DETAIL_PERSISTED_CPS_GSP2_POSTGRES_WIRE_AND_MIGRATION.md` (`GSP2` wire & Postgres locks)
* **ADR-044** (`StaleView` Decay), **ADR-045** (`CommittedOk -> Compensated`), **ADR-069** (`PersistedCps`/`GSP2`), **ADR-071** (Structured Concurrency), **ADR-076** (Canonical Lock Order & `GSP2` MAC)

---

## ADR-090: `spec` 8-Class Expressiveness Completeness Boundary & Total Structural Desugaring Equivalence Proof into Core $\lambda_{\text{Gift}}$ v2

* **Status:** Locked (Milestone 39 v1.0 Formal Expressiveness & Core-Calculus Soundness SSOT; closes the formal loop across `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md`, `ADR-016`, `ADR-017`, `ADR-061`, and `ADR-062`)
* **Milestone Lineage:** M29/M30 (`ADR-016` unified `spec` + `ADR-017` Evidence Lattice) $\rightarrow$ M34 (`20_...md` Core $\lambda_{\text{Gift}}$ v2) $\rightarrow$ M36 (`ADR-061` universal `spec` bindings + `ADR-062` 6-engine Wall 1 boundary) $\rightarrow$ M39 (8-Class `spec` Expressiveness Completeness Boundary & Total Structural Desugaring Proof into $\lambda_{\text{Gift}}$ v2)
* **Primary Diagnostics:** `E-SPEC-OUT-OF-FRAGMENT`, `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, `E-VER-WALL2-REJECT`, `E-VER-MISSING-DECREASES`
* **Wall-2 TCB Impact:** `+0 LOC` (proves mathematically that every M30–M39 surface feature desugars totally into the existing frozen $\lambda_{\text{Gift}}$ v2 kernel with zero new core primitives or `GFC1 v2` opcodes)

### 1. Context
Across Milestones 30–39, Gift's surface language gained high-leverage usability features (`|>` pipelines, 1-level `_`, implicit row-polymorphic HOFs, Zone B auto-indirection, `[k: v]`/`b"..."`, default record fields/`..`, unified `?`, `design` typestates, `parallel`/`race`/`compensate`, and 9-clause `spec` blocks). Two foundational formal questions must be answered **before v1.0 freeze**:
1. **Honest Expressiveness Boundary:** Exactly *which* classes of real-world software properties can Gift v1.0 `spec` formally prove (`Proven` via Wall 2 `GFC1 v2`) vs. empirically stress-test (`Dst` via `SimRuntime`), and what lies strictly outside v1.0's decidable/verifiable fragment?
2. **Zero Surface-to-Core Drift:** Does every single M30–M39 surface construct still desugar *totally* and *meaning-preservingly* into the small, frozen **Core $\lambda_{\text{Gift}}$ v2** calculus (`20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`) without silently adding unverified core primitives?

### 2. Considered Options
1. **Option A — Informal "Best-Effort" Verification & Ad-Hoc Surface Lowering:** Treat `spec` as an open-ended hint to SMT solvers and lower surface sugar directly to Rust code without a core-calculus equivalence proof.
2. **Option B — Embed Full Higher-Order Dependent Type Theory (Coq/Lean) Inside Core $\lambda_{\text{Gift}}$:** Expand the core calculus and Wall 2 into a general-purpose interactive theorem prover.
3. **Option C — Formal 8-Class `spec` Expressiveness Completeness Boundary + Total Structural Desugaring Functor $\llbracket \cdot \rrbracket : \text{Surface v1.0} \to \lambda_{\text{Gift}}\text{ v2}$ (Selected):** Partition all v1.0 specs into 8 exhaustive, engine-mapped classes (strictly separating `Proven` from `Dst`, rejecting out-of-fragment formulas with `E-SPEC-OUT-OF-FRAGMENT`) and prove total, type/effect-preserving elaboration into unchanged Core $\lambda_{\text{Gift}}$ v2.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Informal Lowering) Was Rejected:**
  * *Silent Soundness Drift:* Ad-hoc surface-to-Rust lowering risks mismatches between what Wall 2 verified and what `Rust-0` executes, while vague `spec` boundaries cause mysterious SMT timeouts instead of crisp fragment diagnostics.
* **Why Option B (Full Interactive Prover in Core) Was Rejected:**
  * *Destroys Zero-Ceremony Automation & `{syn, sha2}` Wall 2:* Violates Gift's Law 12 (`ADR-013`, `ADR-050`) and reintroduces manual tactic scripts rejected in `ADR-014`.

### 4. Locked Decision

#### 4.1 The 8-Class `spec` Expressiveness Completeness Boundary
Every `spec` clause in Gift v1.0 belongs to exactly one of **8 orthogonal specification classes**:

| Class | Property Domain | Surface `spec` Clause(s) | Wall 1 Untrusted Engine(s) | Evidence Tier (`ADR-017`) | Wall 2 `GFC1 v2` Checking |
| :---: | :--- | :--- | :--- | :---: | :--- |
| **C1** | Linear Arithmetic, Refinement & Overflow Safety | `must`, `when`, `+`/`-`/`*` flow-SMT | Tier 1 (`CDCL(T)`/`QF_IDL`) + `cvc5`/`carcara` | **`Proven`** | RUP + `EqChain` + `I256` Farkas (`0x01..0x0B`) |
| **C2** | Nonlinear Polynomial / Financial / FX Bounds | `must` (product/division/rounding) | `PolyCone` + `IntervalCert` | **`Proven`** | `PolyCone`/`IntervalCert` opcodes (`0x10..0x15`) |
| **C3** | Double-Entry Conservation & Sum Invariants | `conserves` | Tier 1 / `cvc5` + `I256` Farkas | **`Proven`** | Linear combination / `I256` Farkas |
| **C4** | Uniqueness, Key & Relational Schema Integrity | `unique`, `RelPlan` invariants | `cvc5` + `BoundedMap` ground axioms | **`Proven`** | `BoundedMap` ground axioms (`ADR-014`) |
| **C5** | Inductive, Recursive & Bounded Loop Invariants | `must ... by induction`, `decreases` | `z3`+`Spacer` CHC + AI CEGIS ghost lemmas | **`Proven`** | Inductive step + base case in `GFC1 v2` |
| **C6** | Hyperproperties, TINI Non-Interference & Idempotency | `forbid` (relational), `Secret<T>` | `2x–4x` Self-Composition + `cvc5` | **`Proven`** | Self-composed VC checked by Wall 2 |
| **C7** | Temporal Liveness & Bounded Progress | `eventually ... by rank` | `WF1` ranking function + weak fairness | **`Proven`** *(modulo declared fairness)* | Well-founded rank decrease in `GFC1 v2` |
| **C8** | Distributed Fault-Tolerance, Consensus & Fuzzing | `example`, `property`, `simulate ... by dst` | `SimRuntime` DST + `bolero` fuzzing | **`Dst`** *(never promoted to `Proven`)* | Replay-certified via `GFTREC01` (outside Wall 2) |

* **Explicitly Out-of-Fragment in v1.0 (`E-SPEC-OUT-OF-FRAGMENT`):** Higher-order impredicative quantification ($\forall P : (\tau \to \text{Bool}).\ \dots$), unstratified general recursion without a `decreases` measure (`E-VER-MISSING-DECREASES`), and unbounded asynchronous consensus liveness without explicit fairness assumptions are statically rejected—never silently downgraded or mislabeled as `Proven` (Fundamental Law #11).

#### 4.2 Total Structural Desugaring Equivalence Proof into Core $\lambda_{\text{Gift}}$ v2
Define the syntax-directed elaboration functor $\llbracket \cdot \rrbracket : \text{Surface Gift v1.0} \to \lambda_{\text{Gift}}\text{ v2}$ (operating across `P1.0` $\to$ `L0-HIR` $\to$ `L1-CIR`):

| Surface Gift v1.0 Construct (M30–M39) | Core $\lambda_{\text{Gift}}$ v2 Target Form | Preserved Invariant |
| :--- | :--- | :--- |
| `x \|> f(a, _)` / 1-level `_` (`ADR-059`) | `let __t = x in f(a, __t)` / `λ__p. body[__p/_]` | Single-eval strict CBV order |
| Implicit row-poly HOF (`ADR-083`) | $\Lambda \alpha, \beta, \rho_E, \rho_{\text{Eff}}.\ \lambda xs, f.\ \dots$ | Principal row instantiation |
| Zone B recursive ADT (`ADR-084`) | $\mu \alpha.\ \Sigma_i C_i(\overline{\tau_{i,j}})$ with canonical `CowArc` fold/unfold | Structural value equality & Perceus reuse |
| `[k: v]` / `[:]` / `b"..."` (`ADR-085`) | `Map.from_entries(...)` / `FixedBytes<N>` const | Left-to-right eval + static length |
| Record defaults + `..` (`ADR-086`) | Full record literal substituting `P3.75` consts | Exact field-order evaluation |
| Unified postfix `?` (`ADR-086`) | `case e of { Ok(v) => v \| Err(r) => return Err(inj(r)) }` (and `Some`/`None`) | Zero error-loss / strict ACI upcast |
| `Design<*>` opening (`ADR-088`) | `unpack <S_k, x> = e in body` ($\exists$-elim with level $\ell+1$) | Non-escaping rigid skolem soundness |
| `parallel` / `race` / `compensate` (`ADR-089`) | Delimited effect operations in `PersistedCps` ledger monad | Crash-idempotent branch-ledger bisimulation |

**4 Verified Meta-Theorems:**
1. **Totality & Termination:** $\llbracket \cdot \rrbracket$ is structurally recursive on the finite Surface AST (`max_nesting_depth = 128`) and terminates in $O(|AST|)$ time.
2. **Type, Error & Effect Preservation:** $\Gamma \vdash_{\text{surf}} e : \tau \ ! \ \varepsilon \ \text{with}\ \eta \implies \llbracket \Gamma \rrbracket \vdash_{\lambda_{\text{Gift}}} \llbracket e \rrbracket : \llbracket \tau \rrbracket \ ! \ \llbracket \varepsilon \rrbracket \ \text{with}\ \llbracket \eta \rrbracket$.
3. **Observational Operational Equivalence:** For every closed program $P$, the observable effect trace and final `GFCBOR1` value of $P$ under surface operational semantics are **bisimilar** to $\llbracket P \rrbracket$ in Core $\lambda_{\text{Gift}}$ v2.
4. **Zero-Core-Expansion (`+0 LOC` Wall 2):** Core $\lambda_{\text{Gift}}$ v2 and `GFC1 v2` (`0x01..0x19`) require **zero new primitives or proof opcodes** to absorb all M30–M39 usability locks.

### 5. Formal & Practical Consequences
* **Formal:** Establishes a complete, honest map of what Gift v1.0 can prove (`C1..C7`) vs. simulate (`C8`), backed by a total semantics-preserving elaboration into Core $\lambda_{\text{Gift}}$ v2.
* **Practical:** Gives safety-critical auditors and language implementers a single authoritative contract showing that every ergonomic surface feature compiles down to the exact same tiny verified core.

### 6. Cross-References
* `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Core $\lambda_{\text{Gift}}$ v2 operational & typing semantics)
* `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md` (Evidence lattice & Wall 2 rules)
* **ADR-014** (`GFC1 v2` Calculus), **ADR-016** (Unified `spec`), **ADR-017** (Evidence Lattice), **ADR-061** (Universal `spec`), **ADR-062** (6-Engine Wall 1 Boundary)

---

## ADR-091: Two-Tier Governance Separation — v1.0 Irreversible Surface/Wire Contracts vs. Post-v1.0 Swappable Solvers/Backends

* **Status:** Locked (Milestone 39 v1.0 Freeze & 10-Year Evolution Governance SSOT; operationalizes `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md`, `ADR-040`, `ADR-052`, `ADR-064`, `ADR-065`, and `ADR-075`)
* **Milestone Lineage:** M26 (`ADR-040` phased cutline) $\rightarrow$ M34 (`26_...md` 10-year evolution roadmap) $\rightarrow$ M35 (`ADR-052` 30-keyword freeze & `edition` constitution) $\rightarrow$ M37 (`ADR-064`/`ADR-065` pluggable backends) $\rightarrow$ M38 (`ADR-075`/`ADR-081` wire formats) $\rightarrow$ M39 (Two-Tier Governance Separation freezing Tier 1 vs. certifying Tier 2 swappability)
* **Primary Diagnostics:** `E-GOV-TIER1-BREAK`, `E-WIRE-VERSION-MISMATCH`, `E-EDITION-DEPRECATED`
* **Wall-2 TCB Impact:** `+0 LOC` (explicitly locks Wall 2's `{syn, sha2}` boundary inside Tier 1 as an immutable governance invariant)

### 1. Context
Language ecosystems fail in one of two opposite ways after v1.0 launch:
1. **Premature Ossification:** Treating internal implementation choices (e.g., a specific SMT solver version, LLVM pass pipeline, or Salsa internal query layout) as public contracts, trapping the toolchain on aging backends for a decade.
2. **Reckless Churn:** Breaking surface syntax, type-inference rules, or binary wire formats (`GSP2` persisted sagas, `GFC1 v2` proof certificates, `GFI1 v2` incremental interfaces) in minor releases, destroying enterprise trust and stranding persisted production workflows.

Before shipping Gift v1.0 (`edition = "2026"`), Gift must draw a **razor-sharp, legally enforceable architectural boundary** between what is **irreversibly frozen in v1.0 (Tier 1)** and what is **deliberately engineered to be swapped freely in `v1.x` (Tier 2)**.

### 2. Considered Options
1. **Option A — Monolithic "Everything Is Frozen" Lock:** Freeze solver versions, codegen backend (`Rust-0`), and internal IR alongside surface syntax and wire formats.
2. **Option B — Agile "Everything Can Change in Minor Releases" Policy:** Allow syntax tweaks, prelude additions, and wire-format changes in `v1.1` / `v1.2` without edition boundaries.
3. **Option C — Explicit Two-Tier Governance Separation (Tier 1 Irreversible Surface/Wire Contracts vs. Tier 2 Freely Swappable Solvers/Backends/Optimizers) (Selected):** Freeze every user-visible syntactic, semantic, stdlib, wire, and Wall-2 TCB contract in Tier 1 under `edition = "2026"`, while guaranteeing via clean IR/wire firewalls (`L1-MemIR`, `GFC1 v2`, `GFI1 v2`) that every Tier 2 engine can be upgraded or replaced in `v1.x` with zero source or wire breakage.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Freeze Everything) Was Rejected:**
  * *Blocks 10-Year Performance & Proof Gains:* Prevents swapping `Rust-0` for direct Cranelift/LLVM/C23 backends (`ADR-065`), upgrading `cvc5`/`z3`/`Spacer`, or adopting faster Perceus/query optimizers without a disruptive v2.0 rewrite.
* **Why Option B (Unbounded Minor Churn) Was Rejected:**
  * *Enterprise Adoption Killer:* Breaking persisted `GSP2` saga checkpoints or `std.prelude` names in `v1.x` makes Gift unusable for 10-year regulated financial systems.

### 4. Locked Decision

#### 4.1 Tier 1 vs. Tier 2 Governance Boundary Matrix

| Governance Tier | Scope & Artifacts | Change Policy | Verification Gate |
| :--- | :--- | :--- | :--- |
| **Tier 1: Irreversible v1.0 Contracts (Frozen in `edition = "2026"`)** | • 30 global keywords, 0 `@` attributes, LL(2) grammar, virtual `Semi` (`ADR-001..008`, `ADR-052..055`, `ADR-085..086`)<br>• Core static/runtime semantics: MVS-2A, ACI `! E1 \| E2`, `var` invariance, `Design<*>` skolem opening, row-poly HOFs, Zone A/B split (`ADR-021..023`, `ADR-083..088`)<br>• Frozen `std.prelude` & `fn main()` lifecycle (`ADR-087`) + Stdlib-30 public signatures (`52_...md`)<br>• Binary wire & persistence formats: `GFC1 v2`, `GFI1 v2`, `GSP2`, `GFCBOR1`, `GFTSPAN2`, `GFTREC01`, `gift.lock` v2, 22-domain crypto registry (`ADR-067`, `ADR-069`, `ADR-075`, `ADR-076`, `ADR-081`)<br>• Wall 2 TCB constitution: `{syn, sha2}`, `#![forbid(unsafe_code)]`, zero solver in TCB (`ADR-013`, `ADR-075`) | **Strictly Immutable** in `v1.x`. Any change requires: (1) signed RFC, (2) new `edition` with 100% automated `gift fix --edition` migration (syntax) OR dual-read major wire version bump (`GSP3`/`GFC2`) with N-1/N+1 zero-downtime compat, AND (3) updated LL(2) + $\lambda_{\text{Gift}}$ v2 proof (`ADR-090`). | Automated CI gate `gift compat-check` rejects any unapproved Tier 1 drift with **`E-GOV-TIER1-BREAK`** |
| **Tier 2: Post-v1.0 Swappable Internals (Freely Upgradeable in `v1.x`)** | • Wall 1 untrusted proof engines: Tier 1 solver heuristics, `cvc5`/`carcara`/`z3`/`Spacer` versions, `PolyCone`, AI CEGIS models (`ADR-062`)<br>• Backends downstream of `L1-MemIR`/`M0-ANF`: `Rust-0` $\to$ Cranelift, Direct LLVM IR, C23 Path C, Wasm32, SDK emitters (`ADR-064`, `ADR-065`)<br>• Internal compiler optimizations: Perceus reuse heuristics (`ADR-078`), Salsa query partitioning (`ADR-067`), `RelPlan` join-order cost model (`ADR-077`), `gift-vm` dispatch loop (`ADR-072`)<br>• Non-semantic IDE/LSP/MCP UX: completion ranking, hover prose formatting, AI prompt templates (`ADR-080`) | **Freely Upgradeable** in any `v1.x` minor/patch release, provided outputs pass 3-way DDC (`ADR-082`) and Wall 2 `GFC1 v2` verification with zero Tier 1 semantic or wire change. | 3-Way DDC CI (`E-DIFF-MISMATCH`) + Wall 2 `GFC1 v2` acceptance + `--verify-repro` |

#### 4.2 Architectural Isolation Guarantees Enabling Tier 2 Swappability
1. **Wall 1 $\leftrightarrow$ Wall 2 Firewall (`GFC1 v2`):** Swapping or upgrading any Wall 1 SMT/CHC/AI engine can *never* compromise soundness because Wall 2 (`Tier 1`) checks every emitted `GFC1 v2` certificate independently.
2. **Front-End $\leftrightarrow$ Back-End Firewall (`L1-MemIR` / `M0-ANF`):** Swapping `Rust-0` for Direct LLVM IR, Cranelift, or C23 changes zero surface semantics because `L1-MemIR`/`M0-ANF` (`ADR-063`) already resolved all types, effects, borrows, and layouts, and 3-way DDC (`ADR-082`) verifies bit-exact `GFCBOR1` parity across backends.
3. **Edition Interoperability:** Packages compiled under `edition = "2026"` and a future `edition = "2029"` link seamlessly in the same workspace because both elaborate into the identical Core $\lambda_{\text{Gift}}$ v2 and `GFI1 v2` ABI (`ADR-052`, `ADR-090`).

### 5. Formal & Practical Consequences
* **Formal:** Turns Gift's architectural firewalls (`GFC1 v2`, `GFI1 v2`, `L1-MemIR`, `GSP2`) into an explicit, machine-checked compatibility contract (`gift compat-check`).
* **Practical:** Gives adopters 10-year confidence that their `.gift` source code and persisted `GSP2` databases will never break in `v1.x`, while giving compiler engineers complete freedom to ship 5× faster solvers and native backends post-v1.0.

### 6. Cross-References
* `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md` (10-year evolution roadmap)
* **ADR-040** (Phased Cutline), **ADR-052** (10-Year `edition` & 30-Keyword Freeze), **ADR-063..065** (5-Tier IR & Pluggable Backends), **ADR-075** (`GFC1 v2`), **ADR-082** (3-Way DDC CI)

---

## ADR-092: `export use` Re-Export Facades & Diamond-Collision Static Rejection Rules

* **Status:** Locked (Milestone 39 v1.0 Module Facade, Canonical Identity & Diamond-Import Soundness SSOT; extends `ADR-002`, `ADR-043`, `ADR-067`, and `ADR-081`)
* **Milestone Lineage:** M28 (4-tier visibility lattice & monorepo workspaces) $\rightarrow$ M33 (`16_...md` 1M-LOC monorepo & `gift.lock` v2) $\rightarrow$ M37 (`ADR-067` Salsa 2022 + `GFI1 v2` early cutoff) $\rightarrow$ M38 (`ADR-081` transitive effect-budget firewall) $\rightarrow$ M39 (`export use` facades & diamond-collision static rejection rules)
* **Primary Diagnostics:** `E-MOD-GLOB-REEXPORT-BANNED`, `E-MOD-DIAMOND-COLLISION`, `E-MOD-REEXPORT-CYCLE`, `E-MOD-VISIBILITY-ESCALATION`, `E-SEC-DEP-EFFECT-ESCALATION`
* **Wall-2 TCB Impact:** `+0 LOC` (resolved completely in `P1.0` name resolution to canonical `DefId`s before `L0-HIR` / `M0-ANF`)

### 1. Context
In any 100k–1M LOC monorepo or public library ecosystem, package authors organize implementation across internal files (`internal/ledger.gift`, `internal/posting.gift`, `internal/audit.gift`) while presenting a clean, stable **public facade** at the package root (`lib.gift`). Without re-exports, callers are coupled to internal file paths; with naive re-exports (such as Rust's `pub use foo::*` globs or Python's `__init__.py` shadowing), three severe problems emerge:
1. **Incremental Compilation Destruction:** Wildcard glob re-exports (`export use internal.*`) force Salsa (`ADR-067`) to re-resolve every downstream importer whenever *any* unrelated symbol is added to `internal`.
2. **Silent Diamond Shadowing:** When module `M` imports `A` and `B`, and both export a symbol named `Config`, silent last-import-wins shadowing causes catastrophic bugs when an upstream dependency adds a new export in a minor release.
3. **Visibility & Effect-Budget Laundering:** Naive re-exports can accidentally expose `package`-private internals or launder an effectful (`Net`/`Fs`) dependency behind an apparently pure facade package, bypassing `ADR-081`'s supply-chain firewall.

### 2. Considered Options
1. **Option A — No Re-Exports (Direct Path Imports Only):** Force every consumer to import directly from defining submodule paths (`pkg/internal/ledger.Account`).
2. **Option B — Unrestricted `export use foo.*` Glob Re-Exports with Last-Import-Wins Shadowing:** Mirror Rust/TypeScript wildcard barrel files.
3. **Option C — Explicit Non-Glob `export use` Re-Export Facades with Canonical `DefId` Preservation & Strict Diamond-Collision Static Rejection (Selected):** Allow explicit enumerated `export use` facades (`+0` global keywords), ban wildcard glob re-exports (`E-MOD-GLOB-REEXPORT-BANNED`), preserve canonical `DefId` identity across re-exports, deduplicate same-`DefId` diamonds, and statically reject distinct-`DefId` collisions, cycles, visibility widening, and effect laundering.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (No Re-Exports) Was Rejected:**
  * *Zero Encapsulation:* Refactoring an internal file layout breaks every downstream caller across a 500-engineer monorepo.
* **Why Option B (Glob Re-Exports + Shadowing) Was Rejected:**
  * *Breaks Salsa Early Cutoff & Determinism:* Adding one private-to-public symbol in an upstream barrel file invalidates the entire transitive build graph and can silently hijack an existing local name in downstream code.

### 4. Locked Decision

#### 4.1 Explicit `export use` Facade Grammar (`+0` Global Keywords)
Reusing Gift's existing `export` and `use` tokens (`ADR-002`, `ADR-003`), modules declare public re-export facades exclusively via explicit item lists (with optional `as` aliasing):
```gift
// src/lib.gift (clean public facade for package `acme_ledger`)
export use ./internal/account.{Account, AccountId}
export use ./internal/posting.{post_entry, PostingErr}
export use ./internal/money.{Money as LedgerMoney}
```
* **Wildcard Glob Re-Exports Permanently Banned:** `export use ./internal/account.*` is statically rejected at `P0.5`/`P1.0` with **`E-MOD-GLOB-REEXPORT-BANNED`** (with `MachineApplicable` LSP quick-fix expanding the exact exported symbol list). Every `GFI1 v2` export table is thus 100% lexically enumerable without chasing transitive globs, preserving `<0.5ms` Salsa early-cutoff (`ADR-067`).

#### 4.2 Canonical `DefId` Identity & The 4 Diamond-Collision Static Rules (`P1.0`)
Every item in a Gift workspace has a unique, immutable canonical identity:
$$\text{DefId} = (\text{PackageBLAKE3}, \ \text{CanonicalModulePath}, \ \text{ItemName})$$
An `export use` creates a **transparent alias** pointing to the target's canonical `DefId`—never a new nominal type.

| Scenario | Static Rule (`P1.0` Name Resolution) | Outcome / Diagnostic |
| :--- | :--- | :--- |
| **1. Same-`DefId` Diamond** (`A` and `B` both `export use Core.Money`, and `M` imports `A.Money` and `B.Money`) | `DefId(A.Money) == DefId(B.Money) == DefId(Core.Money)` $\implies$ **Deduplicate** silently to `Core.Money` | **Allowed** (types unify as identical; `coherent handle` coherence checks operate on canonical `DefId`, `ADR-043`) |
| **2. Distinct-`DefId` Collision** (`A.Config` and `B.Config` resolve to different `DefId`s in the same scope or `export use` table) | `DefId(A.Config) != DefId(B.Config)` under identical name `Config` $\implies$ **Unconditional Static Rejection** (zero silent shadowing!) | **`E-MOD-DIAMOND-COLLISION`** naming both canonical `DefId`s and suggesting `as AConfig` / `as BConfig` |
| **3. Re-Export Cycle** (`A` has `export use B.X` and `B` has `export use A.X`) | Tarjan SCC over module `export use` edges detects cycle of length $\ge 1$ | **`E-MOD-REEXPORT-CYCLE`** with full cycle trace |
| **4. Visibility & Effect-Budget Preservation** | (a) Re-exporting a `private` or `package`-private item as `export use` fails; (b) `GFI1 v2` records the **defining** `DefId`'s transitive effect mask | (a) **`E-MOD-VISIBILITY-ESCALATION`**; (b) **`E-SEC-DEP-EFFECT-ESCALATION`** (`ADR-081` prevents effect laundering through pure facades) |

### 5. Formal & Practical Consequences
* **Formal:** Guarantees deterministic, order-independent `P1.0` name resolution (free of import-order shadowing), preserves nominal type and `coherent handle` uniqueness across diamond dependency graphs, and maintains Salsa 2022 `GFI1 v2` early-cutoff isolation.
* **Practical:** Library authors expose crisp, refactor-proof public facades (`src/lib.gift`) while consumers enjoy zero-surprise diamond imports and ironclad supply-chain effect auditing.

### 6. Cross-References
* `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (4-tier visibility & monorepo resolution)
* `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (`GFI1 v2` export hashes & Salsa early cutoff)
* **ADR-002** (7 Top-Level Constructs), **ADR-043** (`coherent handle`), **ADR-067** (Salsa 2022), **ADR-081** (Transitive Effect-Budget Firewall)

---

## Appendix: Part 10 Constitutional Compliance & Zero-Drift Verification Matrix

| ADR ID | Global Keywords Added | `@` Attributes Added | Wall-2 (`gift-verifier`) LOC Added | Zone A/B `unsafe` Added | Subsystem / Pipeline Scope | Primary M39 v1.0 Irreversible Usability & Soundness Lock |
| :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **ADR-083** | `+0` (frozen at 30) | `+0` (0) | `+0` (`{syn, sha2}` only) | `0` | Typechecker / Stdlib (`P1.5`/`L1-CIR`) | Implicit row-polymorphic HOFs (`! ..E with ..Eff`) with bidirectional instantiation & zero-cost monomorphization; deletes `try_map`/`map_with` |
| **ADR-084** | `+0` | `+0` | `+0` | `0` | Memory / Layout (`P1.5`/`L1-MemIR`) | Zone B canonical `CowArc<T>` auto-indirection for recursive ADTs (zero `Box<T>` syntax) vs. Zone A `BoundedArena<T, N>` + `ArenaIdx<T, N>` |
| **ADR-085** | `+0` | `+0` | `+0` | `0` | Lexer / Parser (`P0.0`/`P0.5`) | LL(2) conflict-free Swift-style `[k: v]`/`[:]` map literals (zero `{}` collision) & `b"..."`/`br"..."` ASCII+`\xHH` byte literals (`FixedBytes<N>`) |
| **ADR-086** | `+0` | `+0` | `+0` | `0` | Surface / Typechecker (`P1.0`/`P1.5`) | `P3.75` const record default fields with mandatory explicit `..` completion & unified lossless postfix `?` across `T ! E` and `T?` (`?.` banned) |
| **ADR-087** | `+0` | `+0` | `+0` | `0` | Stdlib / Host Runtime (`P1.0`/`Zone C`) | Minimal frozen pure-only `std.prelude` (zero ambient I/O) & 4-phase `fn main()` capability, root-nursery, exit-code & `SIGTERM` drain contract |
| **ADR-088** | `+0` | `+0` | `+0` | `0` | Type Soundness (`P1.5`) | Strict `var` invariance under ACI `! E1 \| E2` subtyping (`E-TYP-VAR-INVARIANCE`) & level-scoped rigid skolem `Design<*>` opening (`E-TYP-ESCAPE-SCOPE`) |
| **ADR-089** | `+0` | `+0` | `+0` | `0` | Durable Concurrency (`Zone B`/`GSP2`) | Durable `gift_cps_branches` ledger for `PersistedCps` × `parallel`/`race`/`compensate`, CAS `RaceWinner` lock & reverse-index `CompPending -> CompDone` |
| **ADR-090** | `+0` | `+0` | `+0` | `0` | Formal Semantics (`Core λ_Gift v2`) | 8-class `spec` expressiveness completeness boundary (`Proven` vs. `Dst`, `E-SPEC-OUT-OF-FRAGMENT`) & total structural desugaring equivalence proof |
| **ADR-091** | `+0` | `+0` | `+0` (locks TCB) | `0` | Governance / Evolution | Two-Tier Governance Separation: Tier 1 irreversible v1.0 surface/wire/TCB contracts (`edition = "2026"`) vs. Tier 2 freely swappable `v1.x` solvers/backends |
| **ADR-092** | `+0` | `+0` | `+0` | `0` | Module System (`P1.0`/`GFI1 v2`) | Explicit non-glob `export use` facades (`E-MOD-GLOB-REEXPORT-BANNED`), canonical `DefId` deduplication & distinct-`DefId` `E-MOD-DIAMOND-COLLISION` rejection |

*End of Part 10 (`ADR-083` – `ADR-092`). Combined with Parts 1–9 (`ADR-001` – `ADR-082`), the Gift v1.0 Master Architecture Decision Record Encyclopedia now preserves all **92 locked architectural judgments** across Milestones 1–39 as permanent institutional knowledge.*
