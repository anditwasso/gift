# Gift v1.0 Master Architecture Decision Record (ADR) Encyclopedia
## Part 11: M40 Exhaustive Class A (v1.0 Irreversible) Completion — Strict Evaluation & LIFO Destruction, Total `Eq`/`Ord`/`Hash`, Zero-Implicit-Widening Numerics, First-Class `Never`, Dual-Discipline Closures, Zero Global `var`, Pattern Completeness, Mechanical `GFI1 v2` SemVer, `FfiSafe` Zone C Firewall & Class A Freeze Sign-Off (ADR-093 – ADR-102)

**Document Status:** Architecture-Frozen, Adversarially Hardened Single Source of Truth (SSOT)  
**Spec Coverage:** Milestone 40 Exhaustive Class A (v1.0 Irreversible) Completion (Pure Design Only, Zero Rust Implementation — sealing the final 10 foundational operational-semantics, numeric/equality, control-flow, closure-capture, global-state, pattern-completeness, SemVer-contract, FFI-firewall, and formal Class A vs. Class B freeze-boundary locks, surpassing **100 Architecture Decision Records** at **ADR-102**)  
**Scope:** Pure Design Documentation (Zero Rust Implementation) — Strict Left-to-Right Source Evaluation Order (Including Named Args & `|>` Pipelines) & Reverse-LIFO Destruction, Total `Eq`/`Ord`/`Hash` Constitution (Quarantining IEEE-754 `NaN` via `TotalF64` / `.approx_eq` and Eliminating Rust's `PartialEq` Split), Zero-Implicit-Widening Numeric Conversion Constitution (Explicit `.into()` / `.try_from()` / `.rescale()`), First-Class Bottom Type `Never` ($\bot$) & Control-Flow Totality Without `'label:` Sigil Soup, Dual-Discipline Closure Capture (Non-Escaping `var` Borrow vs. Escaping MVS-2A Value Capture, Zero `Fn`/`FnMut`/`move` Keywords), Permanent Ban on Global Mutable State (`E-SYN-NO-GLOBAL-VAR`) & Acyclic Compile-Time `P3.75 const let`, Pattern Completeness Laws (Identical `PatOr` Bindings, Refined Interval Exhaustiveness, Flow-Sensitive `&&`/`||`/`!` `is` Narrowing), Mechanical `GFI1 v2` SemVer Compatibility Contract (`gift check --semver`, Named-Param & `spec` Liskov Rules — Milestone 100th ADR), `extern "c"` / `host_rust` `FfiSafe` Type Boundary & Zone C Panic/Errno-to-Outcome Firewall, and Exhaustive Class A (v1.0 Irreversible) Freeze Sign-Off & Separation from Class B (v1.5/v2.0 Swappable Internals)  
**Companion Specifications:** `00_SUPREME_AUDIT_CONSTITUTION.md`, `03_FORMAL_THEORY_3ZONE_MVS2A.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `05_GIFT_VM_GFVM1_SPEC.md`, `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md`, `14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md`, `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `23_GOD_TIER_CROSS_BOUNDARY_POLYGLOT_INTEROP.md`, `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md`, `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md`, `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md`, `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`, `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md`, `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md`, `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md`, `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md`, `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md`, `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md`, `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md`, `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md`, `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md`, `61_ENGINEERING_DETAIL_GIFT_CORE_AXIOMS_DECIMAL_I256_AND_UNICODE_DFA.md`, `64_V1_LOCK_IMPLICIT_EFFECT_POLYMORPHISM_AND_CLOSURE_ERGONOMICS.md`–`72_V1_LOCK_DAY1_USABILITY_BENCHMARK_AND_FREEZE_CHECKLIST.md`, `ADR_PART1..PART10`

---

## Executive Index of Part 11 Decisions

| ADR ID | Decision Title | Core Locked Invariant | Primary Milestone Locks |
| :--- | :--- | :--- | :--- |
| **ADR-093** | Strict Left-to-Right Source Evaluation Order (Including Named Args & Pipelines) & Reverse-LIFO Destruction | Every expression, named argument list (hoisted into source-order `L0-HIR` temporaries before declaration-order binding), `|>` pipeline, literal, and short-circuit operator evaluates strictly left-to-right in source text order; locals, fields, temporaries, and leases destroy in strict reverse-LIFO order across all backends and `SimRuntime` | M36 (`ADR-055`), M37 (`ADR-063`, `ADR-071`, `ADR-072`), M39 (`ADR-085`), M40 |
| **ADR-094** | Total `Eq`/`Ord`/`Hash` Constitution (Quarantining IEEE-754 `NaN` via `TotalF64` / `.approx_eq`, Eliminating Rust's `PartialEq` Split) | Eliminates `PartialEq`/`PartialOrd` permanently; `Eq`, `Ord`, and `Hash` are strictly total coherent value effects (`a == b => hash(a) == hash(b)`); raw `F64`/`F32` do not implement `Eq`/`Ord`/`Hash` (using explicit `.ieee_eq()`/`.approx_eq(eps:)`), while `TotalF64`/`TotalF32` provide canonical IEEE-754-2008 `totalOrder` keys | M21 (`ADR-025`), M33 (`ADR-043`), M38 (`ADR-079`), M39 (`ADR-087`), M40 |
| **ADR-095** | Zero-Implicit-Widening Numeric Conversion Constitution (Explicit `.into()` / `.try_from()` / `.rescale()`) | Permanently bans implicit numeric widening and lossy `as` numeric casts (`E-SYN-NO-NUMERIC-AS-CAST`); all conversions partition cleanly into lossless `.into()`, fallible `.try_from()` (`T ! NumConvErr`), explicit-rounding `.rescale<S2>(rounding:)`, and `std.bits` bit-reinterpretation, while preserving zero-ceremony check-mode literal typing | M21 (`ADR-025`), M35 (`ADR-047`, `ADR-049`), M38 (`ADR-074`, `ADR-079`), M40 |
| **ADR-096** | First-Class Bottom Type `Never` ($\bot$) & Control-Flow Totality Without `'label:` Sigil Soup | `Never` (`UpperIdent`, zero collision with `! E`) is Gift's first-class uninhabited bottom type (`Never <: T`, `T ! Never == T` niche collapse, zero-arm `match`); `'label:` loop sigils are permanently banned (`E-SYN-LABEL-BANNED`), ensuring clean structured exits via local `fn`, `match`, and `catch` | M30 (`ADR-004`, `ADR-006`), M37 (`ADR-070`), M39 (`ADR-083`, `ADR-086`), M40 |
| **ADR-097** | Dual-Discipline Closure Capture (Non-Escaping `var` Borrow vs. Escaping MVS-2A Value Capture, Zero `Fn`/`FnMut`/`move` Keywords) | Zero `Fn`/`FnMut`/`FnOnce`/`move` keywords: non-escaping closures transparently borrow outer `let` and mutate outer `var` in place (zero-alloc stack borrow); escaping closures (returned, stored, or spawned) automatically capture by MVS-2A value ($O(1)$ `CowArc`) and statically forbid outer `var` mutation (`E-MEM-ESCAPING-VAR-CAPTURE`) | M21 (`ADR-022`), M30 (`ADR-007`), M38 (`ADR-078`), M39 (`ADR-083`), M40 |
| **ADR-098** | Permanent Ban on Global Mutable State (`E-SYN-NO-GLOBAL-VAR`) & Acyclic Compile-Time `P3.75 const let` | Global/module-level `var` is permanently banned across all Zones (`E-SYN-NO-GLOBAL-VAR`); mutable state lives strictly in `design`, local `var`, or explicit `effect` handles; module-level `const let` bindings evaluate acyclically at compile time in air-gapped `gift-vm` Role 4 (`P3.75`) with zero runtime static constructors | M20 (`ADR-020`), M37 (`ADR-071`, `ADR-072`), M39 (`ADR-087`), M40 |
| **ADR-099** | Pattern Completeness Laws (Identical `PatOr` Bindings, Refined Interval Exhaustiveness, Flow-Sensitive `&&`/`||`/`!` `is` Narrowing) | Locks 3 soundness laws: identical name/type binding symmetry across `PatOr` branches (`E-PAT-OR-BINDING-MISMATCH`), Maranget + `P4` refined-interval exhaustiveness without bogus `_` wildcards, and De Morgan flow-sensitive `is` narrowing across `&&`/`||`/`!` and early-exit guards (killed on `var` mutation) | M35 (`33_...md`), M36 (`ADR-058`), M38 (`ADR-074`), M39 (`ADR-090`), M40 |
| **ADR-100** | Mechanical `GFI1 v2` SemVer Compatibility Contract (`gift check --semver`, Named-Param & `spec` Liskov Rules) — **Milestone 100th ADR** | Turns SemVer from human guesswork into a machine-verified `GFI1 v2` contract enforced by `gift check --semver` and `gift publish` across 7 dimensions: named params, ACI error widening, effect-row additions, SMT-checked `spec` Liskov rules, `#N` wire tags, open/closed variants, and evidence-lattice monotonicity | M28 (`ADR-028`), M33 (`14_...md`), M36 (`ADR-055`, `ADR-057`), M37 (`ADR-067`), M39 (`ADR-091`, `ADR-092`), M40 |
| **ADR-101** | `extern "c"` / `host_rust` `FfiSafe` Type Boundary & Zone C Panic/Errno-to-Outcome Firewall | Confines all `extern "c"` and `host_rust` FFI strictly to Zone C (`E-ZON-FFI-OUTSIDE-ZONEC`), enforces a closed `FfiSafe` C-ABI type predicate (`E-FFI-UNSAFE-TYPE`, banning `CowArc`/`Text`/`Secret<T>`), catches all foreign panics into structured `Outcome::Halt`/`FfiErr`, snapshots `errno` atomically, and taints foreign bytes as `Untrusted<Bytes>` | M21 (`ADR-021`, `ADR-023`), M24 (`ADR-041`), M34 (`23_...md`), M38 (`ADR-082`), M40 |
| **ADR-102** | Exhaustive Class A (v1.0 Irreversible) Freeze Sign-Off & Separation from Class B (v1.5/v2.0 Swappable Internals) | Formally signs off and freezes all 12 irreversible Class A domains (102 ADRs, `edition = "2026"`, 30 keywords, core semantics, wire formats, `{syn, sha2}` Wall 2 TCB), charters Class B internals as freely swappable in `v1.x`, and locks the 3-Gate Class A Amendment Protocol authorizing transition to implementation | M1–M39 (`ADR-001`..`ADR-092`), M39 (`ADR-091`), M40 (`ADR-093`..`ADR-102`) |

---

## ADR-093: Strict Left-to-Right Source Evaluation Order (Including Named Args & Pipelines) & Reverse-LIFO Destruction

* **Status:** Locked (Milestone 40 Class A Operational Semantics & Deterministic Evaluation SSOT; extends `ADR-008`, `ADR-055`, `ADR-063`, `ADR-071`, `ADR-072`, and `ADR-085`)
* **Milestone Lineage:** M30 (`ADR-008` call-site `var`) $\rightarrow$ M36 (`ADR-055` `NamedArg` `:`) $\rightarrow$ M37 (`ADR-063` 5-Tier IR + `ADR-071` `SimRuntime` determinism + `ADR-072` `GFVM1`) $\rightarrow$ M39 (`ADR-085` `[k: v]` map literals) $\rightarrow$ M40 (Total left-to-right source evaluation & reverse-LIFO destruction lock)
* **Primary Diagnostics:** `E-MEM-VAR-ALIAS-CONFLICT`, `E-TYP-NAMED-ARG-DUPLICATE`, `E-TYP-NAMED-ARG-UNKNOWN`, `E-MEM-USE-AFTER-MOVE`
* **Wall-2 TCB Impact:** `+0 LOC` (explicitly sequenced into `let`-bound temporaries during `L0-HIR` $\to$ `L1-CIR` $\to$ `M0-ANF` lowering before Wall 2)

### 1. Context
Unspecified or declaration-reordered evaluation order is one of the most insidious sources of cross-compiler divergence and non-deterministic bugs in systems languages:
* In C/C++, `f(a(), b())` has unspecified argument evaluation order, allowing GCC and Clang to execute side effects in opposite orders.
* In OCaml, right-to-left argument evaluation surprises engineers whenever arguments trigger effects or errors.
* In languages with **named arguments** (`ADR-055`), a subtle trap emerges: if `fn transfer(from: AccountId, to: AccountId, amount: Money<USD>)` is called as `transfer(amount: parse_amt()?, to: lookup_to()?, from: lookup_from()?)`, evaluating arguments in *callee declaration order* (`from`, `to`, `amount`) rather than *caller source-text order* (`amount`, `to`, `from`) causes `?` short-circuiting and capability effects (`Db`, `Log`) to fire out of visual reading order.
* Because Gift guarantees **bit-exact deterministic replay** across `tokio`, `SimRuntime` (`ADR-071`), `GFVM1` (`ADR-072`), and 3-way DDC backends (`Rust-0`, `Cranelift`, `C23`, `Wasm32`, `ADR-065`, `ADR-082`), evaluation order and destruction order cannot be left implementation-defined.

### 2. Considered Options
1. **Option A — Backend-Defined / Unspecified Argument & Temporary Evaluation Order (C/C++ Model):** Allow `rustc`, LLVM, or `GFVM1` to evaluate subexpressions in whichever order minimizes register pressure.
2. **Option B — Left-to-Right Positional, Declaration-Order Named Arguments:** Evaluate positional arguments left-to-right, but reorder named arguments to match the callee's parameter declaration order before evaluating them.
3. **Option C — Strict Left-to-Right Source-Text Evaluation Order Everywhere + Strict Reverse-LIFO Destruction (Selected):** Mandate exact left-to-right source-text evaluation across *all* expressions (including named arguments via `L0-HIR` temporary hoisting, `|>` pipelines, record/list/map literals, binary operators, and short-circuiting), paired with strict reverse-LIFO destruction for locals, temporaries, struct fields, and leases.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Unspecified Order) Was Rejected:**
  * *Destroys `SimRuntime` & 3-Way DDC Parity:* Two backends executing `f(Db.next_id(), Db.next_id())` in different orders would produce divergent `GFTREC01` flight-recorder logs and fail `ADR-082` 3-way Diverse Double-Compiling checks.
* **Why Option B (Declaration-Order Named Args) Was Rejected:**
  * *Silent Refactoring Hazard & Visual Lies:* Reordering parameters in a callee or reading a call site top-to-bottom would silently change which `?` error triggers first or which `Audit.log(...)` fires first—violating WYSIWYG readability and making `GFI1 v2` SemVer reasoning (`ADR-100`) fragile.

### 4. Locked Decision

#### 4.1 Strict Left-to-Right Source-Text Evaluation Laws
Every compound expression in Gift v1.0 has a **single, normative small-step evaluation order** defined in Core $\lambda_{\text{Gift}}$ v2 (`20_...md`) and preserved verbatim by `L0-HIR` $\to$ `L1-CIR` $\to$ `M0-ANF`:

| Syntactic Form | Normative Evaluation Order | `L0-HIR` Normalization Rule |
| :--- | :--- | :--- |
| **Positional Call** `callee(e1, e2, ..., en)` | `callee` first, then `e1`, `e2`, ..., `en` strictly left-to-right, then invoke | `let _f = callee; let _t1 = e1; ...; let _tn = en; _f(_t1, ..., _tn)` |
| **Named-Arg Call** `f(b: e1, a: e2)` (`ADR-055`) | `f` first, then `e1`, then `e2` (exact caller source order!), then pass in declaration order `(a: _t2, b: _t1)` | `let _f = f; let _t1 = e1; let _t2 = e2; _f(a: _t2, b: _t1)` |
| **Pipeline** `e0 \|> f(e1, _) \|> g(e2)` | `e0` first, then left-to-right within each stage (`e1`, apply `f`, then `e2`, apply `g`) | `let _p0 = e0; let _p1 = { let _a1 = e1; f(_a1, _p0) }; let _p2 = { let _a2 = e2; g(_p1, _a2) }; _p2` |
| **Binary Operators** `lhs op rhs` | `lhs` completely before `rhs` (including `+=` / assignment: target place/index computed left-to-right, then RHS) | Short-circuiting `&&`, `\|\|`, `??` evaluate `rhs` **iff** `lhs` does not short-circuit |
| **Record / Tuple / List / Map Literals** | Exact source-text field/element order (`[k1: v1, k2: v2]` evaluates `k1`, `v1`, `k2`, `v2`; record default expressions from `..` (`ADR-086`) evaluate in canonical field-declaration order *after* all explicit fields) | Explicit fields hoisted in source order; `..` defaults are `P3.75 const` (pure, zero side effects) |
| **Call-Site `var` Arguments** (`ADR-008`) | Non-`var` value expressions evaluate left-to-right; `var` place projections resolve left-to-right with disjointness verified statically (`E-MEM-VAR-ALIAS-CONFLICT`) | Prevents aliasing mutation during argument evaluation |

```gift
// Guaranteed evaluation order: (1) parse_amount()?, (2) lookup_payee()?, (3) lookup_payer()?
// Even though `transfer` declares `(from:, to:, amount:)`, source-text order ALWAYS wins.
let receipt = transfer(
  amount: parse_amount(raw_amt)?,
  to:     lookup_payee(payee_id)?,
  from:   lookup_payer(payer_id)?,
)
```

#### 4.2 Strict Reverse-LIFO Destruction & Unwind Order
Every resource release, `CowArc` refcount decrement (`ADR-022`), `SyncPinLease` / `OneShotLease` drop, and `compensate` action (`ADR-089`) follows **Strict Reverse-LIFO Order**:
1. **Local Bindings:** Within any `{ ... }` block, bindings `let a = ...; let b = ...; let c = ...` are destroyed in exact reverse declaration order: `c`, then `b`, then `a`, on normal block exit, `return`, `break`, `continue`, `?` error propagation, or `Cancel` unwind.
2. **Temporaries:** Unnamed intermediate temporaries created within a statement live until the terminating `Semi` of that statement (or the end of an `if`/`while`/`match` condition before the body executes) and are destroyed in exact reverse creation order.
3. **Aggregate Fields:** When a record or tuple is dropped, its fields are destroyed in exact **reverse field-declaration order** (deterministic across all backends and independent of memory-layout field reordering in `ADR-070`).
4. **Effect Handlers & Scoped Nurseries:** Nested `handle` blocks, `with` scopes, and structured-concurrency nurseries unwind strictly innermost-first (reverse nesting order), guaranteeing deterministic `GFTREC01` traces.

### 5. Formal & Practical Consequences
* **Formal:** Establishes a unique, total small-step operational semantics for Core $\lambda_{\text{Gift}}$ v2, making `GFVM1`, `Rust-0`, `Cranelift`, `C23`, and `Wasm32` observably indistinguishable on every well-typed program.
* **Practical:** Developers read Gift code strictly left-to-right and top-to-bottom with zero hidden evaluation surprises, and refactoring parameter order never silently alters runtime side-effect ordering.

### 6. Cross-References
* `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Small-step operational semantics)
* `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md` (`SimRuntime` & `GFTREC01` determinism)
* **ADR-008** (Call-Site `var`), **ADR-055** (`NamedArg` `:`), **ADR-063** (5-Tier IR), **ADR-071** (`SimRuntime`), **ADR-082** (3-Way DDC)

---

## ADR-094: Total `Eq`/`Ord`/`Hash` Constitution (Quarantining IEEE-754 `NaN` via `TotalF64` / `.approx_eq`, Eliminating Rust's `PartialEq` Split)

* **Status:** Locked (Milestone 40 Class A Equality, Ordering & Hashing Constitution SSOT; extends `ADR-025`, `ADR-043`, `ADR-079`, and `ADR-087`)
* **Milestone Lineage:** M21 (`ADR-025` `Decimal<S>` & `Money<C>` over floats) $\rightarrow$ M33 (`ADR-043` `coherent handle` value effects) $\rightarrow$ M38 (`ADR-079` `I256` axioms) $\rightarrow$ M39 (`ADR-087` frozen `std.prelude` coherent value effects) $\rightarrow$ M40 (Total `Eq`/`Ord`/`Hash` constitution quarantining IEEE-754 `NaN`)
* **Primary Diagnostics:** `E-TYP-FLOAT-NOT-EQ`, `E-TYP-FLOAT-NOT-ORD`, `E-TYP-FLOAT-NOT-HASH`, `E-TYP-FLOAT-IN-ZONEA`, `E-SPEC-EQ-AXIOM-VIOLATED`
* **Wall-2 TCB Impact:** `+0 LOC` (Zone A / Wall 2 already excludes IEEE-754 floats; `TotalF64` total ordering reduces to a total bijection onto `U64`)

### 1. Context
Rust's type system carries a permanent 4-trait scar—`PartialEq`, `Eq`, `PartialOrd`, `Ord`—for a **single reason**: IEEE-754 floating-point `NaN` violates reflexivity (`NaN != NaN`) and trichotomy (`!(NaN < x) && !(NaN == x) && !(NaN > x)`). That one special case leaks across every generic API in the ecosystem:
* `Vec::sort` requires `Ord`, so `vec_of_f64.sort()` fails to compile and forces `.sort_by(|a, b| a.total_cmp(b))` or panicking `.partial_cmp(...).unwrap()`.
* `BTreeMap<K, V>` and `HashMap<K, V>` cannot key on structs containing an `f64` field without hand-writing `OrderedFloat` newtype wrappers.
* In formal verification (`spec`, `ADR-016`), a non-reflexive `==` destroys congruence closure (`EUF`) and forces every generic equality law to carry `where T: Eq` boilerplate separate from `PartialEq`.

Gift v1.0 already uses exact `Decimal<S>` and `Money<C>` (`ADR-025`) for all financial and business arithmetic, and forbids floats in Zone A (`E-TYP-FLOAT-IN-ZONEA`). There is zero justification for letting IEEE-754 `NaN` poison Gift's entire equality and ordering hierarchy.

### 2. Considered Options
1. **Option A — Replicate Rust's 4-Effect Split (`PartialEq`/`Eq`/`PartialOrd`/`Ord`):** Split equality and ordering into partial and total effects across all 30 stdlib modules.
2. **Option B — Silently Make Raw `F64 == F64` Reflexive (`NaN == NaN` Is `true`):** Give raw `F64` total `Eq`/`Ord` semantics that contradict IEEE-754 hardware `ucomisd` instructions.
3. **Option C — Total `Eq`/`Ord`/`Hash` Constitution + Explicit `TotalF64`/`TotalF32` Wrapper & `.ieee_eq()`/`.approx_eq(eps:)` Methods (Selected):** Define strictly **3 total coherent value effects** (`Eq`, `Ord`, `Hash`—zero `PartialEq`/`PartialOrd` in Gift!), withhold `Eq`/`Ord`/`Hash` from raw `F64`/`F32` (providing explicit IEEE-754 comparison methods), and provide zero-cost `TotalF64`/`TotalF32` implementing canonical IEEE-754-2008 `totalOrder` for collections, sorting, and deterministic `GFCBOR1` keys.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (`PartialEq`/`PartialOrd` Split) Was Rejected:**
  * *Permanent Ecosystem Tax for One Niche Type:* Doubles the comparison effect vocabulary, breaks `spec` congruence closure on generic `==`, and inflicts `Eq` vs `PartialEq` confusion on every newcomer forever.
* **Why Option B (Redefining Raw `F64 == F64`) Was Rejected:**
  * *Violates Scientific & Hardware Expectations:* Engineers writing numerical/ML kernels in Zone B/C expect IEEE-754 semantics for raw `F64` (`NaN` propagation, signed zero `-0.0 == +0.0`), and silently emitting bit-twiddling total-order branches on every raw float compare degrades tight numerical loops.

### 4. Locked Decision

#### 4.1 The 3 Total Value Effects (`std.prelude`, `ADR-087`)
Gift v1.0 permanently locks **exactly 3** total comparison/hashing value effects (`+0` keywords; `PartialEq` and `PartialOrd` **do not exist**):
1. **`Eq` (Equivalence Relation):** For all `a, b, c: T`:
   * Reflexive: `a == a`
   * Symmetric: `(a == b) == (b == a)`
   * Transitive: `(a == b && b == c) => (a == c)`
2. **`Ord` (Total Linear Order, refining `Eq`):** `cmp(a, b) -> Ordering` (`.Less | .Equal | .Greater`):
   * Antisymmetric: `cmp(a, b) == .Equal <=> a == b`
   * Total & Transitive: exactly one of `<`, `==`, `>` holds; `<` is strictly transitive.
3. **`Hash` (Deterministic Hash Consistency with `Eq`):**
   * `a == b => hash(a) == hash(b)` (using canonical deterministic BLAKE3/SipHash-fixed-seed hashing, never randomized per-process hash seeds that break `SimRuntime`!).

#### 4.2 Quarantining Raw `F64` / `F32` & Zero-Cost `TotalF64` / `TotalF32`
* **Raw `F64` and `F32` (Zone B/C Only):**
  * Raw `F64` and `F32` **do not** have coherent handles for `Eq`, `Ord`, or `Hash`.
  * Using `==`, `!=`, `<`, `<=`, `>`, `>=` on raw `F64`/`F32` is statically rejected with **`E-TYP-FLOAT-NOT-EQ`** / **`E-TYP-FLOAT-NOT-ORD`** (with a `MachineApplicable` suggestion for `.approx_eq(eps:)`, `.ieee_lt(...)`, or `TotalF64.from(x)`).
  * Placing raw `F64` as a `Map<K, V>` key or deriving `Eq`/`Ord`/`Hash` on a record containing raw `F64` emits **`E-TYP-FLOAT-NOT-HASH`** / **`E-TYP-FLOAT-NOT-ORD`**.
  * Explicit IEEE-754 methods on `F64`/`F32`: `.ieee_eq(other)`, `.ieee_lt(other)`, `.ieee_le(other)`, `.approx_eq(other, eps:)`, `.is_nan()`, `.is_finite()`, `.total_cmp(other)`.
* **Canonical `TotalF64` / `TotalF32` (Zero-Cost Newtype in `std.num`):**
  * `TotalF64` wraps an IEEE-754 `f64` with **canonical quiet-NaN normalization** (all positive NaN payloads collapse to canonical `+qNaN = 0x7FF8_0000_0000_0000`, all negative NaNs collapse to canonical `-qNaN = 0xFFF8_0000_0000_0000`, while `-0.0` and `+0.0` are ordered strictly `-0.0 < +0.0` per IEEE-754-2008 `totalOrder`!).
  * Exact total order: `-qNaN < -Inf < -finite < -0.0 < +0.0 < +finite < +Inf < +qNaN`.
  * Implements total `Eq`, `Ord`, and `Hash` via a single branchless `U64` bit-flip bijection (`bits ^ (((bits as i64) >> 63) as u64 >> 1) ^ (1 << 63)`), enabling `Map<TotalF64, V>`, `Set<TotalF64>`, and `xs |> sort()` with zero panics and 100% deterministic `GFCBOR1` serialization.

```gift
// Raw F64: explicit numerical tolerance, zero accidental NaN bugs
let close = measured.approx_eq(expected, eps: 1.0e-9)

// TotalF64: total Eq/Ord/Hash for sorting and BTreeMap keys
let ranked: List<TotalF64> = scores |> map(TotalF64.from(_)) |> sort()
```

### 5. Formal & Practical Consequences
* **Formal:** Every `==` and `<` expression in Gift v1.0 obeys total equivalence and total-order axioms unconditionally, simplifying `P1.5`, `P4` EUF/SMT encoding, and generic `spec` proofs.
* **Practical:** Eliminates Rust's infamous `PartialEq`/`Eq` + `PartialOrd`/`Ord` split forever, catches accidental floating-point `==` bugs at compile time, and makes `List.sort()` and `Map<K, V>` unconditionally panic-free.

### 6. Cross-References
* `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md` & `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md` (`std.num`, `TotalF64`)
* **ADR-025** (`Decimal<S>` & `Money<C>`), **ADR-043** (`coherent handle`), **ADR-079** (`I256` axioms), **ADR-087** (Frozen `std.prelude`)

---

## ADR-095: Zero-Implicit-Widening Numeric Conversion Constitution (Explicit `.into()` / `.try_from()` / `.rescale()`)

* **Status:** Locked (Milestone 40 Class A Numeric Conversion & Type-Safety Constitution SSOT; extends `ADR-025`, `ADR-047`, `ADR-049`, `ADR-074`, and `ADR-079`)
* **Milestone Lineage:** M21 (`ADR-025` `Decimal<S>` & `Money<C>`) $\rightarrow$ M35 (`ADR-047` flow-SMT arithmetic + `ADR-049` dimensional types) $\rightarrow$ M38 (`ADR-074` bidirectional literal check-mode + `ADR-079` `I256` single-rounding) $\rightarrow$ M40 (Zero-implicit-widening numeric conversion constitution)
* **Primary Diagnostics:** `E-TYP-NO-IMPLICIT-WIDENING`, `E-SYN-NO-NUMERIC-AS-CAST`, `E-TYP-LITERAL-OVERFLOW`, `E-TYP-DECIMAL-SCALE-MISMATCH`
* **Wall-2 TCB Impact:** `+0 LOC` (`.into()` / `.try_from()` / `.rescale()` lower to exact `I256` / range-checked integer ops already supported in `GFC1 v2`)

### 1. Context
Numeric conversion bugs cause billion-dollar outages and security vulnerabilities:
* **C/C++/Java Implicit Conversions:** Silently promote `u32` to `i64`, `i64` to `f64` (silently dropping 11 bits of precision above $2^{53}$), or mix signed and unsigned operands in comparisons (`-1 < 1u == false`).
* **Rust's `as` Operator:** `x as u8` or `x as i64` silently truncates high bits and reinterprets sign bits with zero runtime check and zero compiler warning—frequently bypassing financial or buffer-length invariants.
* **Implicit Decimal Rescaling:** Silently rescaling `Decimal<4>` into `Decimal<2>` hides rounding policy (half-even vs. floor vs. ceil), breaking financial auditability (`ADR-025`).

At the same time, writing `let x: U16 = 42_u16` or `count + 1_i64` everywhere is pure syntactic noise when a literal's target type is already known from bidirectional context.

### 2. Considered Options
1. **Option A — Implicit Widening (`I32 -> I64`, `I32 -> F64`) + `as` Casts:** Allow silent widening and C/Rust-style `expr as Type` casts.
2. **Option B — Explicit Suffixes on Every Literal + Explicit Casts Everywhere:** Require `0_i64` on every integer literal and forbid bidirectional literal inference.
3. **Option C — Zero-Implicit-Widening Numeric Conversion Constitution + Bidirectional Literal Check-Mode (Selected):** Ban all implicit numeric coercions between distinct concrete numeric types AND permanently ban `as` for numeric casts (`E-SYN-NO-NUMERIC-AS-CAST`); partition all conversions into 4 explicit, intention-revealing families (`.into()`, `.try_from()`, `.rescale<S2>(rounding:)`, and `std.bits`), while keeping untyped numeric literals (`42`, `0.05`) zero-ceremony via `P1.5` bidirectional check-mode (`ADR-074`) with compile-time range proof.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Implicit Widening + `as` Casts) Was Rejected:**
  * *Silent Precision Loss & Ambiguous Type Inference:* Implicit `I64 -> F64` loses precision silently; implicit widening breaks principal HM type inference (`ADR-074`) on generic expressions like `a + b` and makes `spec` arithmetic obligations ambiguous. Rust's `as` conflates lossless widening, lossy truncation, and sign reinterpretation into one dangerous token.
* **Why Option B (Mandatory Literal Suffixes) Was Rejected:**
  * *Gratuitous Ceremony:* Forcing `0_u32` or `100_i64` in `let n: U32 = 0` adds visual noise without preventing any bug because `P1.5` already verifies `0 in 0..=4294967295` at compile time.

### 4. Locked Decision

#### 4.1 The 4 Explicit Conversion Families (Zero `as` Numeric Casts)
The keyword `as` is **strictly reserved** for import/re-export aliasing (`use std.map.Map as OrdMap`, `ADR-092`). Writing `x as U32` emits **`E-SYN-NO-NUMERIC-AS-CAST`** with a `MachineApplicable` quick-fix pointing to the exact conversion family below:

| Conversion Kind | Exact Gift API | Return Type / Semantics | Allowed Examples |
| :--- | :--- | :--- | :--- |
| **1. Strictly Lossless Widening** | `x.into()` (or `I64.from(x)`) | `Dst` (infallible, total, value-preserving; Zone A legal) | `I8 -> I16 -> I32 -> I64 -> I128`; `U8 -> U16 -> U32 -> U64 -> U128`; `U8 -> I16`, `U32 -> I64`, `F32 -> F64`; `I32 -> F64` (exact 32-bit mantissa in 53-bit IEEE-754) — **never** `I64 -> F64`! |
| **2. Narrowing / Sign-Changing** | `Dst.try_from(x)` (or `x.try_into()`) | `Dst ! NumConvErr` (exact range check; **infallible** when `P4` flow-SMT proves `x in Dst.MIN..=Dst.MAX` via `Dst.from_proven(x)`) | `I64 -> U32`, `I64 -> I32`, `U64 -> I64`, `I128 -> I64` |
| **3. Exact Decimal Scale & Float Rounding** | `d.rescale<S2>(rounding:)` / `x.to_f64_lossy()` | `Decimal<S2> ! ArithErr` (single-rounding `I256` per `ADR-025`/`ADR-079`) or explicit lossy float conversion | `Decimal<4> -> Decimal<2>` with `.HalfEven`, `.Floor`, `.Ceil`, `.Trunc`; `I64 -> F64` via `.to_f64_lossy()` |
| **4. Bit-Level Wire Reinterpretation** | `std.bits.trunc_u8(x)`, `std.bits.reinterpret_u64(i)` | Pure bit manipulation for wire/crypto codecs; explicitly named so truncation is never accidental | `I64 <-> U64` two's-complement bits; `F64 <-> U64` IEEE-754 bits |

#### 4.2 Zero-Ceremony Bidirectional Literal Inference (`P1.5`)
* Untyped integer literals (`42`, `0xFF`, `1_000`) and decimal literals (`19.99`) synthesize an unconstrained `{int}` / `{dec}` literal variable in `P1.5` (`ADR-074`), checking directly against the expected target type (`U8`, `U16`, `I64`, `Decimal<2>`, etc.).
* If the literal exceeds the target type's exact bounds (e.g., `let x: U8 = 256` or `let d: Decimal<2> = 1.999`), `P1.5` rejects it unconditionally at compile time with **`E-TYP-LITERAL-OVERFLOW`** / **`E-TYP-DECIMAL-SCALE-MISMATCH`**.
* Unconstrained integer literals default strictly to `I64`; unconstrained decimal literals require an explicit scale type annotation (no silent float default!).

### 5. Formal & Practical Consequences
* **Formal:** Preserves exact principal HM type inference (`ADR-074`) with zero implicit coercion graphs and ensures every precision-losing or range-narrowing boundary is explicitly visible in the AST and `M0-ANF` proof obligations.
* **Practical:** Eliminates C's integer promotion bugs, Rust's silent `as` truncation footguns, and accidental financial rounding while keeping numeric literals completely clean.

### 6. Cross-References
* `61_ENGINEERING_DETAIL_GIFT_CORE_AXIOMS_DECIMAL_I256_AND_UNICODE_DFA.md` (`I256` single-rounding kernels)
* **ADR-025** (`Decimal<S>` & `Money<C>`), **ADR-047** (Flow-SMT Arithmetic), **ADR-074** (Bidirectional HM), **ADR-079** (`I256` Axioms)

---

## ADR-096: First-Class Bottom Type `Never` ($\bot$) & Control-Flow Totality Without `'label:` Sigil Soup

* **Status:** Locked (Milestone 40 Class A Bottom Type & Structured Control-Flow Constitution SSOT; extends `ADR-004`, `ADR-006`, `ADR-070`, `ADR-083`, and `ADR-086`)
* **Milestone Lineage:** M30 (`ADR-004` `UpperIdent` types + `ADR-006` `-> T ! E`) $\rightarrow$ M37 (`ADR-070` 0-byte niche elimination) $\rightarrow$ M39 (`ADR-083` `E = Never` HOF erasure + `ADR-086` unified `?`) $\rightarrow$ M40 (First-class `Never` bottom type & zero-`'label:` structured control-flow totality)
* **Primary Diagnostics:** `E-SYN-LABEL-BANNED`, `E-TYP-BREAK-OUTSIDE-LOOP`, `E-TYP-CONTINUE-OUTSIDE-LOOP`, `E-TYP-NON-EXHAUSTIVE-BRANCH`, `W-CTRL-UNREACHABLE`
* **Wall-2 TCB Impact:** `+0 LOC` (`Never` is the canonical 0-variant sum type $\bot$ in `L0-HIR` / `M0-ANF`; zero new Wall 2 proof rules)

### 1. Context
Two classic control-flow design mistakes haunt modern statically typed languages:
1. **Half-Baked Bottom Types:** Rust used the punctuation token `!` for its never-type—creating parser ambiguity with macro invocations (`foo!`), colliding visually with Gift's checked-error operator (`-> T ! E`, `ADR-006`), and taking over a decade to stabilize fallback/coercion rules around unconstrained type variables.
2. **`'label:` Sigil Soup:** Rust's `'outer: for x in xs { 'inner: loop { break 'outer val } }` repurposes the lifetime tick `'` for unstructured multi-level loop jumps. That sigil visually reintroduces lifetime syntax (which Gift permanently eliminated under MVS-2A, `ADR-022`), complicates LL(2) parsing (`38_...md`), and encourages spaghetti nested loops instead of clean, verifiable lexical scopes.

### 2. Considered Options
1. **Option A — Punctuation `!` Bottom Type + `'label:` Multi-Level Loop Jumps (Rust Model):** Reuse `!` for bottom and `'label:` for `break`/`continue`.
2. **Option B — No Bottom Type (Java/Go Model):** Type diverging expressions (`return`, `fail`, `break`, `loop {}`) as special statements rather than expressions of a first-class type.
3. **Option C — First-Class Nominal Bottom Type `Never` ($\bot$) + Strictly Local Single-Level `break`/`continue` (Banning `'label:` Permanently) (Selected):** Make `Never` a first-class `UpperIdent` built-in type in `std.prelude` with exact subtyping/unification/niche laws, and permanently ban `'label:` sigils (`E-SYN-LABEL-BANNED`), using clean local helper `fn`s, `match`, and `catch` for multi-level exits.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (`!` + `'label:`) Was Rejected:**
  * *Direct Collision with `-> T ! E` & Lifetime Noise:* `!` already means "may fail with error row `E`" (`ADR-006`); writing `fn halt() -> ! ! Never` would be grotesque. Meanwhile `'label:` reintroduces `'` tick tokens into a zero-lifetime, zero-`@` grammar (`ADR-001`, `ADR-022`).
* **Why Option B (Statement-Only Divergence) Was Rejected:**
  * *Breaks Expression-Oriented `match` & `??` Ergonomics:* Without a first-class bottom type, `let x: I64 = opt ?? return Err(.Missing)` and `match x { .Ok(v) => v, .Err(e) => fail e }` cannot type-check cleanly, and row-polymorphic HOFs (`ADR-083`) cannot instantiate `! ..E` to `! Never` for infallible pure calls!

### 4. Locked Decision

#### 4.1 First-Class Bottom Type `Never` ($\bot$) Formal Laws
`Never` is the canonical **0-variant sum type** (`UpperIdent`, auto-imported in `std.prelude`, `+0` global keywords):
1. **Diverging Expressions Have Type `Never`:** `return expr`, `fail expr`, `break`, `continue`, infinite `loop { ... }` (containing no reachable `break`), and `halt(...)` (Zone B/C fatal unrecoverable abort) all synthesize exact type `Never`.
2. **Ex-Falso Subtyping & Bidirectional Coercion (`P1.5`):**
   * `Never <: T` for every type `T` in covariant position (never under `var` invariance, `ADR-088`).
   * Unifying `Never` with a concrete type `T` yields `T`.
   * **Deterministic Unconstrained Fallback (Zero Rust-Decade Trap):** If a type variable `?a` is constrained *solely* by `Never <: ?a` with no other upper bound (e.g., `let _ = return`), `?a` deterministically resolves to `Never` (never `Unit`, eliminating Rust's `never_type_fallback` compatibility bug from day one!).
3. **Zero-Byte Niche Collapse (`ADR-070`):**
   * `size_of<Never>() == 0`, `align_of<Never>() == 1`.
   * `T ! Never` collapses layout-identically to `T` (zero discriminant overhead—powering `ADR-083` zero-cost pure HOFs).
   * In `match x` where `x: Never` (or a variant carrying `Never`, such as `.Err(Never)`), the branch is statically uninhabited and requires **0 arms** (exhaustiveness satisfied automatically by Maranget + `Never` elimination).
4. **Reachability & Dead-Code Lint:** Any statement syntactically following an expression of type `Never` in the same block emits **`W-CTRL-UNREACHABLE`** (cleanly upgradeable to error in CI).

#### 4.2 Control-Flow Totality Without `'label:` Sigil Soup
* **Permanent `'label:` Ban:** Any `'ident:` loop label syntax is lexically/syntactically rejected with **`E-SYN-LABEL-BANNED`** and a clear hint showing local `fn` extraction or `catch`.
* **Single-Level Lexical Loops:** `break` and `continue` always bind strictly to the **immediately enclosing** `loop`, `while`, or `for` construct (`E-TYP-BREAK-OUTSIDE-LOOP` / `E-TYP-CONTINUE-OUTSIDE-LOOP` if none exists). `loop` is a value-producing expression (`break expr` unifies all `break` arms to the `loop`'s result type `T`; `while` and `for` always evaluate to `Unit`—no `break expr` on `while`/`for`).
* **Clean Multi-Level Exits:** Multi-level search/bailout uses zero-allocation local `fn`s (which `L1-CIR` inlines cleanly) or typed `catch` blocks—making every exit point's return type and postcondition explicit for `P4` SMT verification:

```gift
fn find_pair(grid: List<List<I64>>, target: I64) -> (U64, U64)? {
  for (r, row) in grid.enumerate() {
    for (c, val) in row.enumerate() {
      if val == target { return .Some((r, c)) }
    }
  }
  .None
}
```

### 5. Formal & Practical Consequences
* **Formal:** Completes the type lattice with a true bottom element $\bot = \text{Never}$, unifying infallible `T ! Never`, uninhabited `match` elimination, and diverging expressions under one orthogonal rule with deterministic fallback.
* **Practical:** Eliminates `'outer:` sigil noise, simplifies `P4` loop-invariant synthesis (every loop has a single structured exit frontier), and makes `opt ?? return ...` / `match` divergence effortless.

### 6. Cross-References
* `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (Zero-label loop grammar)
* `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md` (`T ! Never` 0-byte niche collapse)
* **ADR-004** (`UpperIdent`), **ADR-006** (`-> T ! E`), **ADR-070** (Niche Optimization), **ADR-083** (`E = Never` HOF Erasure), **ADR-088** (`var` Invariance)

---

## ADR-097: Dual-Discipline Closure Capture (Non-Escaping `var` Borrow vs. Escaping MVS-2A Value Capture, Zero `Fn`/`FnMut`/`move` Keywords)

* **Status:** Locked (Milestone 40 Class A Closure Semantics & MVS-2A Capture SSOT; extends `ADR-007`, `ADR-022`, `ADR-078`, and `ADR-083`)
* **Milestone Lineage:** M21 (`ADR-022` MVS-2A zero-lifetime ergonomics) $\rightarrow$ M30 (`ADR-007` Pratt `x => expr` lambdas) $\rightarrow$ M38 (`ADR-078` Perceus reuse + `T_a..T_e` `rustc` NLL proof) $\rightarrow$ M39 (`ADR-083` row-polymorphic HOFs) $\rightarrow$ M40 (Dual-discipline closure capture with zero `Fn`/`FnMut`/`move` keywords)
* **Primary Diagnostics:** `E-MEM-ESCAPING-VAR-CAPTURE`, `E-MEM-CLOSURE-VAR-ALIAS`, `E-TYP-ROW-ESCAPE`, `E-MEM-NON-SEND-CAPTURE`
* **Wall-2 TCB Impact:** `+0 LOC` (all closures defunctionalize into concrete capture structs + functions in `L1-CIR` $\to$ `L1-MemIR` before `M0-ANF`)

### 1. Context
Closures sit at the exact fault line between ergonomics and memory safety:
* **Rust's 3-Trait + `move` Tax:** Rust exposes `Fn`, `FnMut`, `FnOnce`, `move ||`, and lifetime bounds (`impl Fn(i32) -> i32 + 'a + Send + Sync`), forcing developers to leak closure capture mechanics into every higher-order function signature.
* **GC / Shared-Box Closures (JS/Python/Go):** Allowing an escaping closure (returned from a function or spawned on another task) to capture an outer mutable `var` by reference reintroduces shared mutable aliasing and classic loop-variable data races—completely violating Gift's **Mutable Value Semantics (MVS-2A, `ADR-022`)**.
* Conversely, banning outer `var` mutation inside *local, synchronous* HOF callbacks (`items |> for_each(x => { total += x })`) would cripple everyday imperative ergonomics.

### 2. Considered Options
1. **Option A — Expose `Fn` / `FnMut` / `FnOnce` + `move` Keyword (Rust Model):** Add 3 closure traits and a `move` capture modifier.
2. **Option B — Uniform By-Value Capture Only (No Outer `var` Mutation in Any Closure):** Forbid all closures from mutating outer `var` bindings, forcing `fold` everywhere.
3. **Option C — Dual-Discipline Closure Capture (Non-Escaping `var` Borrow vs. Escaping MVS-2A Value Capture, Zero `Fn`/`FnMut`/`move` Keywords) (Selected):** Infer closure escape statically from the callee signature (function parameters are **non-escaping by default**; stored/returned/spawned closures are **escaping**), permitting zero-alloc in-place `var` borrow in non-escaping closures while automatically applying MVS-2A value capture ($O(1)$ `CowArc`) in escaping closures and statically rejecting outer `var` mutation across escape boundaries.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (`Fn`/`FnMut`/`move`) Was Rejected:**
  * *Violates 30-Keyword Freeze & Zero-Lifetime Law:* Leaks low-level borrow-checker taxonomy into every user HOF signature and breaks Gift's clean `(A) -> B ! ..E with ..Eff` function type (`ADR-083`).
* **Why Option B (Value-Only Capture) Was Rejected:**
  * *Painful Local Accumulators:* Prevents natural `var count = 0; items |> for_each(x => { if ok(x) { count += 1 } })` patterns even when the closure never leaves the stack frame.

### 4. Locked Decision

#### 4.1 The Two Closure Capture Disciplines (`+0` Global Keywords)
Every closure expression (`x => expr`, `(a, b) => { ... }`, or 1-level `_` placeholder `ADR-059`) is classified statically by `P1.5` / `L1-MemIR` into one of two disjoint disciplines based on whether its function value can outlive the enclosing call:

| Discipline | Trigger Context | Outer `let` Capture | Outer `var` Capture | Memory / Lowering (`L1-MemIR`) |
| :--- | :--- | :--- | :--- | :--- |
| **1. Non-Escaping (Default for HOF Params)** | Passed directly to a synchronous/scoped HOF parameter (`map`, `filter`, `fold`, `for_each`, `with_lock`) that does not return, store, or spawn the closure | Zero-copy stack borrow (`&T`) | **In-place mutable stack borrow (`&mut T`)**; disjointness across sibling closures enforced statically (`E-MEM-CLOSURE-VAR-ALIAS`) | Zero heap allocation; lowers directly to stack capture struct + `T_a..T_e` NLL-proven `Rust-0` (`ADR-078`) |
| **2. Escaping** | Returned from a function, stored in a record/list/map, assigned to an outer `var`, or passed to `spawn` / `parallel` / `race` / `PersistedCps` | **Automatic MVS-2A Value Capture** ($O(1)$ `CowArc` clone for aggregates, bitwise copy for scalars — zero `move` keyword!) | **Snapshot value capture for reads; mutation statically rejected (`E-MEM-ESCAPING-VAR-CAPTURE`)** | Self-contained owned capture struct (Send-safe by construction; zero dangling pointers or shared mutable aliasing) |

```gift
// 1. Non-escaping closure: mutates outer `var sum` in place with zero heap allocation!
fn sum_positive(xs: List<I64>) -> I64 {
  var sum = 0
  xs |> for_each(x => {
    if x > 0 { sum += x }
  })
  sum
}

// 2. Escaping closure: captures `rate` by MVS-2A value automatically (zero `move` keyword!)
fn make_scaler(rate: Decimal<4>) -> (Decimal<2>) -> Decimal<2> ! ArithErr {
  amount => (amount * rate).rescale<2>(rounding: .HalfEven)
}

// 3. Statically rejected: escaping closure attempting to mutate outer `var`
fn bad_counter() -> () -> I64 {
  var n = 0
  () => { n += 1; n } // ERROR E-MEM-ESCAPING-VAR-CAPTURE: use a `design` for stateful objects!
}
```

#### 4.2 Escape-Tracking & Effect-Scope Soundness Rules
1. **Default Non-Escaping Parameter Purity:** A function parameter of function type `f: (A) -> B ! ..E with ..Eff` is **non-escaping by default** (cannot be returned, stored in a data structure, or spawned). A callee that *does* store, return, or spawn `f` annotates the parameter with contextual `escaping` (`f: escaping (A) -> B`, LL(2) contextual in `Type` position, `+0` global keywords), which immediately switches all call-site closures passed to `f` into Discipline 2 (MVS-2A value capture) and forbids capturing active lexical `handle` capabilities (`E-TYP-ROW-ESCAPE`, `ADR-083`).
2. **Disjoint `var` Borrow Check:** Passing two non-escaping closures to the same call that both mutate the same outer `var x` is statically rejected at `L1-MemIR` with **`E-MEM-CLOSURE-VAR-ALIAS`**—preventing simultaneous `&mut x` aliasing in `Rust-0` (`ADR-078`).
3. **Zero `Fn`/`FnMut`/`FnOnce`/`move` Surface:** Users write one uniform function type `(A) -> B ! ..E with ..Eff` everywhere; the compiler selects stack `&T`/`&mut T` vs. owned MVS-2A capture automatically.

### 5. Formal & Practical Consequences
* **Formal:** Preserves MVS-2A's fundamental **Zero Shared Mutable Aliasing** theorem across all higher-order and concurrent programs while keeping non-escaping local callbacks zero-allocation and stack-safe.
* **Practical:** Eliminates Rust's #1 closure ergonomics cliff (`Fn`/`FnMut`/`FnOnce` + `move` + `'a`) and Go/JS's loop-capture mutation bugs in a single unified rule.

### 6. Cross-References
* `03_FORMAL_THEORY_3ZONE_MVS2A.md` (MVS-2A aliasing theorem)
* `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` (`T_a..T_e` NLL lowering)
* **ADR-007** (Pratt Lambdas), **ADR-022** (MVS-2A), **ADR-078** (Perceus Reuse), **ADR-083** (Row-Polymorphic HOFs)

---

## ADR-098: Permanent Ban on Global Mutable State (`E-SYN-NO-GLOBAL-VAR`) & Acyclic Compile-Time `P3.75 const let`

* **Status:** Locked (Milestone 40 Class A Global-State Elimination & Compile-Time Constant Constitution SSOT; extends `ADR-020`, `ADR-071`, `ADR-072`, and `ADR-087`)
* **Milestone Lineage:** M20 (`ADR-020` `P3.75 const` in `gift-vm` Role 4) $\rightarrow$ M37 (`ADR-071` `SimRuntime` determinism + `ADR-072` `GFVM1`) $\rightarrow$ M39 (`ADR-087` `fn main()` capability lifecycle) $\rightarrow$ M40 (Permanent ban on global mutable state & acyclic `P3.75 const let`)
* **Primary Diagnostics:** `E-SYN-NO-GLOBAL-VAR`, `E-CONST-CYCLE`, `E-CONST-EFFECT-FORBIDDEN`, `E-CONST-NON-DETERMINISTIC`, `E-CONST-FUEL-EXCEEDED`
* **Wall-2 TCB Impact:** `+0 LOC` (`P3.75` reduces every `const let` to a verified immutable literal constant before `M0-ANF` / Wall 2, `ADR-020`)

### 1. Context
Global mutable state (`static mut`, module-level `var`, `OnceLock` singletons, global registries, and C++ static constructors) is the root cause of five chronic software engineering failures:
1. **Non-Deterministic `SimRuntime` Replay:** Hidden module-level globals leak state between simulated DST runs (`ADR-071`), causing tests to pass in isolation and fail in parallel.
2. **Multi-Tenant Data Leakage:** A forgotten global cache or thread-local variable bypasses Gift's Rank-2 `'t` `Session<out Role> + Tenant` capability firewall (`ADR-023`, `ADR-077`).
3. **Static Initialization Order Fiasco:** Arbitrary runtime code executing before `fn main()` (`__attribute__((constructor))`, Go `init()`, Python import side effects) makes startup order fragile and breaks deterministic cold-start profiling.
4. **Effect Laundering:** A pure function (`with Pure`) mutating a global `var` secretly performs observable side effects, invalidating `P4` SMT frame laws (`ADR-017`).

### 2. Considered Options
1. **Option A — Allow Global `var` with Implicit Mutex / `OnceLock` Wrappers:** Permit top-level `var` guarded by locks.
2. **Option B — Allow Global `var` in Zone B Only:** Ban globals in Zone A (`core_m0`) while allowing them in Zone B services.
3. **Option C — Permanent Ban on Global Mutable State (`E-SYN-NO-GLOBAL-VAR`) Across All Zones + Strictly Acyclic Compile-Time `P3.75 const let` (Selected):** Permanently forbid top-level `var` everywhere in Gift; route all legitimate shared state through explicit `design` instances or capability `effect` handles wired in `fn main()` (`ADR-087`); restrict module-level bindings strictly to acyclic, pure, air-gapped `P3.75 const let` values folded completely at compile time.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A & Option B (Global `var` Anywhere) Were Rejected:**
  * *Breaks Purity, Tenant Isolation & DST Determinism:* Even mutex-guarded globals in Zone B allow ambient hidden state mutation inside `with Pure` functions, leak state across concurrent DST seeds, and violate Law 14 & Law 18 of the Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`).

### 4. Locked Decision

#### 4.1 Permanent Ban on Top-Level `var` (`E-SYN-NO-GLOBAL-VAR`)
* At module top level (outside `fn`, `design`, or `spec`), `var` is **unconditionally rejected** at `P0.5` with **`E-SYN-NO-GLOBAL-VAR`** (across Zone A, Zone B, and Zone C Gift files).
* **Zero Runtime `init()` Hooks:** Gift has **no** Go-style `init()`, no C++ static constructors, and no import-time side effects. Importing a module executes **0 instructions** at runtime; all runtime initialization flows explicitly from `fn main()` (`ADR-087`).
* **Canonical State Patterns:**
  * *Domain State Machines:* Live inside `design` instances with explicit `states {}` and `on` transitions (`ADR-009`).
  * *Shared Service State (Caches, Pools, Metrics):* Passed explicitly as capability `effect` handles (`with Cache, Metrics`) installed once at `fn main()` or per-tenant boundary.

#### 4.2 Acyclic Compile-Time `P3.75 const let` Contract
Module-level immutable values are declared via `const let` (reusing existing `const` contextual + `let` tokens, `+0` global keywords):

```gift
export const let MAX_BATCH_SIZE: U32 = 4_096
export const let BASE_FEE_BPS: Decimal<4> = 0.0025
const let LOOKUP_TABLE: FixedArray<U32, 4> = [1, 2, 4, 8]
```

1. **Strict Acyclic Dependency DAG (`P1.0`):** `P1.0` builds the module-and-cross-module `const let` dependency graph and runs Tarjan SCC; any cycle of length $\ge 1$ fails statically with **`E-CONST-CYCLE`**.
2. **Air-Gapped `gift-vm` Role 4 Evaluation (`ADR-020`, `ADR-072`):** Every `const let` initializer is evaluated in topological order inside `gift-vm` Role 4 under strict deterministic fuel (`[limits.comptime].max_fuel`, `E-CONST-FUEL-EXCEEDED`), with **zero** I/O effects (`E-CONST-EFFECT-FORBIDDEN`), **zero** wall-clock/RNG access (`E-CONST-NON-DETERMINISTIC`), and **zero** `Secret<T>` leakage (`ADR-020`).
3. **Zero-Cost Read-Only Data Section:** Folded `const let` values emit directly into `.rodata` (or inline immediate constants in `M0-ANF`/`Rust-0`), guaranteeing `O(1)` instant process startup and 100% deterministic `SimRuntime` execution.

### 5. Formal & Practical Consequences
* **Formal:** Guarantees that every Gift function's observable behavior is a pure function of its explicit arguments and declared `with Eff` capability row—closing the #1 soundness hole in effect systems (ambient global state).
* **Practical:** Makes every service trivial to test in parallel under `SimRuntime`, eliminates cold-start init-order bugs, and makes multi-tenant isolation auditable by reading `fn main()` alone.

### 6. Cross-References
* `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md` (`P3.75 const` sandbox)
* **ADR-020** (`P3.75 const` in `gift-vm` Role 4), **ADR-071** (`SimRuntime`), **ADR-072** (`GFVM1`), **ADR-087** (`fn main()` Lifecycle)

---

## ADR-099: Pattern Completeness Laws (Identical `PatOr` Bindings, Refined Interval Exhaustiveness, Flow-Sensitive `&&`/`||`/`!` `is` Narrowing)

* **Status:** Locked (Milestone 40 Class A Pattern Matching & Flow-Narrowing Soundness SSOT; extends `ADR-058`, `ADR-074`, `ADR-090`, and `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md`)
* **Milestone Lineage:** M35 (`33_...md` Maranget pattern matching + `is` operator) $\rightarrow$ M36 (`ADR-058` path-fact $\Phi$ gen/kill across `var` & yields) $\rightarrow$ M38 (`ADR-074` bidirectional HM) $\rightarrow$ M39 (`ADR-090` Core $\lambda_{\text{Gift}}$ v2 desugaring) $\rightarrow$ M40 (Complete 3-law pattern soundness & flow-sensitive `is` narrowing)
* **Primary Diagnostics:** `E-PAT-OR-BINDING-MISMATCH`, `E-PAT-OR-TYPE-MISMATCH`, `E-PAT-NON-EXHAUSTIVE`, `W-PAT-UNREACHABLE`, `E-PAT-INVALID-RANGE`
* **Wall-2 TCB Impact:** `+0 LOC` (Maranget decision trees and `is` lowering compile to standard `match` + `if` in `L0-HIR`; refined-interval coverage emits standard `I256` / `IntervalCert` proofs in `GFC1 v2`)

### 1. Context
Pattern matching and flow-sensitive type narrowing are the backbone of Gift's bug-free control flow. Leaving even small ambiguities in pattern completeness creates permanent v1.0 compatibility traps:
1. **Or-Pattern (`PatOr`) Binding Mismatches:** If `A(x) | B(y)` or `A(x: I64) | B(x: Text)` is loosely specified, the arm body can read uninitialized or type-confused bindings.
2. **Numeric / Refined-Interval Exhaustiveness:** If a variable has refined type `score: I64 where 0 <= score && score <= 100` (or `P4` path-fact $\Phi \vdash 0 \le x < 3$), naive constructor-only exhaustiveness forces a dead `_ => unreachable` wildcard arm, which then hides future logic bugs if the refinement widens.
3. **Boolean `is` Narrowing Drift:** Modern developers naturally write `if x is .Some(v) && v > 0 { ... }`, `if !(x is .Ok(v)) { return }`, and `if a is .Empty || b is .Empty { ... }`. Without exact De Morgan and short-circuit scoping laws, either valid idioms fail to compile or mutated `var` bindings stay unsoundly narrowed.

### 2. Considered Options
1. **Option A — Basic Constructor-Only Maranget Exhaustiveness + Standalone-Only `is`:** Require `_ =>` on every numeric `match` and allow `is` only as a bare `if x is Pat` condition (no `&&`, `||`, `!`).
2. **Option B — Arbitrary Guard Exhaustiveness via Unbounded SMT:** Treat every arbitrary `if arbitrary_fn(x)` guard in `match` arms as exhaustive if an SMT solver happens to prove coverage.
3. **Option C — The 3-Law Pattern Completeness Constitution (Selected):** Lock (1) Strict `PatOr` binding symmetry, (2) Maranget exhaustiveness augmented with decidable `QF_IDL` refined-interval coverage (treating opaque guards as non-exhaustive unless proven tautological), and (3) Complete De Morgan flow-sensitive `is` narrowing across `&&`, `||`, `!`, and early-exit guards, coupled with `ADR-058` `var`-kill rules.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Minimalist Matching) Was Rejected:**
  * *Bogus Wildcards & Broken Guard Clauses:* Forces dead `_ =>` arms on refined ranges and rejects everyday `if !(res is .Ok(v)) { return }` guard-clause style, driving nested pyramid-of-doom code.
* **Why Option B (Unbounded Guard Exhaustiveness) Was Rejected:**
  * *Unstable Compilation Across Solver Versions:* Making `match` exhaustiveness depend on heuristic SMT timeouts breaks `ADR-091`'s Class A/B firewall (upgrading a Wall 1 solver could suddenly break a previously compiling `match`!).

### 4. Locked Decision

#### 4.1 Law 1 — Strict `PatOr` Binding Symmetry
In any or-pattern `p1 | p2 | ... | pk`:
* Every branch `pi` MUST bind the **exact same set of variable identifiers** `Vars(p1) == Vars(p2) == ... == Vars(pk)`. Any missing or extra binding fails at `P1.5` with **`E-PAT-OR-BINDING-MISMATCH`**.
* For every bound variable `v`, its inferred type across all branches MUST unify identically (`Type(v, p1) == ... == Type(v, pk)`), else **`E-PAT-OR-TYPE-MISMATCH`**.
* Or-patterns evaluate left-to-right; the first matching branch binds the variables.

#### 4.2 Law 2 — Maranget + Decidable Refined-Interval Exhaustiveness
1. **Structural Exhaustiveness (`P1.5`):** Runs Maranget's matrix specialization algorithm over all sum types, tuples, records, booleans, and `Never` (uninhabited types require 0 arms, `ADR-096`). Missing cases emit **`E-PAT-NON-EXHAUSTIVE`** with a **concrete minimal witness pattern** (e.g., `.Err(.Timeout(_))`); redundant arms emit **`W-PAT-UNREACHABLE`**.
2. **Decidable Integer/Refined-Interval Partition Coverage:** For integer/char/bounded-enum scrutinees `x`, `P1.5` extracts the known closed domain interval $[L, U]$ from `x`'s type bounds (`U8` $\Rightarrow [0, 255]$) intersected with decidable `QF_IDL` path-facts $\Phi$ (`ADR-058`, e.g., `0 <= x && x < 100` $\Rightarrow [0, 99]$). Range patterns (`a..b` half-open, `a..=b` inclusive; empty/reversed ranges emit **`E-PAT-INVALID-RANGE`**) are subtracted via exact $O(N \log N)$ interval-set difference. If the remaining uncovered interval set is $\emptyset$, the `match` is **proven exhaustive with zero `_` wildcard**!
3. **Match Guards (`if cond`):** Because arbitrary boolean guards are undecidable, any guarded arm `Pat if cond => body` is conservatively treated as **potentially non-matching** for exhaustiveness (unless `cond` is statically constant `true`), guaranteeing 100% solver-independent compilation stability (`ADR-091`).

#### 4.3 Law 3 — Flow-Sensitive Boolean `is` Narrowing (`&&`, `||`, `!`, Early-Exit)
Every boolean expression $e$ synthesizes a pair of path-fact/binding environments $(\Phi^+(e), \Phi^-(e))$ representing facts known when $e$ evaluates to `true` vs. `false`:

| Boolean Form | True-Branch Facts $\Phi^+$ (and Bindings) | False-Branch Facts $\Phi^-$ (and Bindings) |
| :--- | :--- | :--- |
| **`x is Pat`** | `x` narrowed to `Pat`; pattern bindings `Vars(Pat)` in scope | `x` narrowed to `Type(x) \ Pat` (complement narrowing!) |
| **`!e`** | $\Phi^-(e)$ | $\Phi^+(e)$ |
| **`e1 && e2`** | `e2` checked under $\Phi^+(e1)$; result $\Phi^+(e1) \cup \Phi^+(e2)$ | $\Phi^-(e1) \cap \Phi^-(e2)$ (De Morgan dual) |
| **`e1 \|\| e2`** | $\Phi^+(e1) \cap \Phi^+(e2)$ (requires identical bindings if used) | `e2` checked under $\Phi^-(e1)$; result $\Phi^-(e1) \cup \Phi^-(e2)$ |
| **Early-Exit Guard** `if !(x is .Some(v)) { return }` | `then`-branch diverges (`Never`, `ADR-096`) | Subsequent statements in enclosing block inherit $\Phi^-(\text{cond}) = \Phi^+(x \text{ is } .\text{Some}(v))$, bringing `v` into scope! |

* **`ADR-058` Mutation Kill Law:** Any assignment to `var x` or any `PersistedCps` yield point immediately kills all narrowed facts on `x` (while preserving already-extracted immutable value bindings `v`!).

```gift
fn process(opt: Order?, limit: I64 where 0 <= limit && limit <= 100) -> I64 {
  // Early-exit negated `is` narrowing brings `order` into scope below:
  if !(opt is .Some(order) && order.amount > 0) { return 0 }

  // Refined-interval exhaustiveness: [0, 100] fully covered, zero `_` needed!
  match limit {
    0..50    => order.amount,
    50..=100 => order.amount + 1,
  }
}
```

### 5. Formal & Practical Consequences
* **Formal:** Guarantees 100% decidable, solver-independent exhaustiveness checking and sound De Morgan flow-narrowing without risking uninitialized `PatOr` variables or stale post-mutation narrowing.
* **Practical:** Makes guard-clause early returns (`if !(x is .Some(v)) { return }`) and refined numeric `match` blocks clean, flat, and immune to silent wildcard-masking bugs.

### 6. Cross-References
* `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md` (Pattern matching & `is`)
* **ADR-058** (Path-Fact $\Phi$ Gen/Kill), **ADR-090** (Core $\lambda_{\text{Gift}}$ v2 Desugaring), **ADR-091** (Two-Tier Governance), **ADR-096** (`Never`)

---

## ADR-100: Mechanical `GFI1 v2` SemVer Compatibility Contract (`gift check --semver`, Named-Param & `spec` Liskov Rules) — Milestone 100th ADR

* **Status:** Locked (Milestone 40 — **Milestone 100th ADR!** Class A Ecosystem SemVer & Interface Evolution SSOT; extends `ADR-017`, `ADR-028`, `ADR-055`, `ADR-057`, `ADR-067`, `ADR-091`, and `ADR-092`)
* **Milestone Lineage:** M28 (`ADR-028` 4-hash `GFI1 v2`) $\rightarrow$ M33 (`14_...md` `schema.lock` & `#N` wire tags) $\rightarrow$ M36 (`ADR-055` named params + `ADR-057` ACI error hashes) $\rightarrow$ M37 (`ADR-067` `GFI1 v2` export table) $\rightarrow$ M39 (`ADR-091` governance + `ADR-092` `export use` canonical `DefId`) $\rightarrow$ M40 (First-party mechanical `GFI1 v2` SemVer verification contract)
* **Primary Diagnostics:** `E-SEMVER-PARAM-RENAMED`, `E-SEMVER-ERROR-WIDENED`, `E-SEMVER-EFFECT-ADDED`, `E-SEMVER-SPEC-LISKOV-VIOLATION`, `E-SEMVER-WIRE-BREAK`, `E-SEMVER-EXHAUSTIVE-VARIANT-ADDED`, `E-SEMVER-EVIDENCE-DOWNGRADE`
* **Wall-2 TCB Impact:** `+0 LOC` (operates purely on `GFI1 v2` interface digests + Wall 1 SMT implication queries in `gift-check` CLI)

### 1. Context
Across every major package ecosystem (Cargo, npm, PyPI, Go Modules, Maven), **Semantic Versioning (SemVer)** is an honor-system convention that routinely breaks downstream builds in "minor" or "patch" releases:
* Renaming a named parameter silently breaks callers (`transfer(from:, to:)`).
* Adding a new error variant to a return type or a new `Net` effect to a library function breaks downstream exhaustive `catch` arms and `gift.lock` v2 effect budgets (`ADR-081`).
* Weakening a documented postcondition or strengthening a precondition breaks downstream callers' `spec` proofs (`ADR-016`).
* Reusing a wire field tag `#N` corrupts rolling zero-downtime `GFCBOR1` / `GSP2` upgrades (`14_...md`).

Because Gift v1.0 already compiles every package's complete public API—including canonical `DefId`s (`ADR-092`), named parameters (`ADR-055`), sorted ACI error unions (`ADR-057`), effect rows (`ADR-048`), `GFCBOR1` `#N` field tags, `spec` contracts (`ADR-016`), and evidence levels (`ADR-017`)—into a deterministic binary **`GFI1 v2`** artifact (`ADR-067`), Gift can make SemVer **100% mechanically verifiable** in the first-party toolchain.

### 2. Considered Options
1. **Option A — Honor-System SemVer + External Best-Effort Linters (Cargo/npm Model):** Leave compatibility checking to human code review or third-party tools that lag behind language features.
2. **Option B — Exact `GFI1 v2` Hash Equality for Minor Releases:** Forbid any change to `GFI1 v2` in `1.x -> 1.y` (making even additive exports require a MAJOR bump).
3. **Option C — Mechanical `GFI1 v2` SemVer Compatibility Contract (`gift check --semver <baseline>`) Enforced on `gift publish` (Selected):** Define exact, machine-checkable Liskov subtyping and wire-evolution rules over `(GFI1_old, GFI1_new)`, automatically classifying every public API delta into `PATCH` (body-only), `MINOR` (backwards-compatible additive/subtyping refinement), or `MAJOR` (breaking), and blocking mis-versioned publishes unconditionally.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Honor-System SemVer) Was Rejected:**
  * *Ecosystem Breakage & Proof Rot:* In a language with checked ACI errors, explicit effect rows, named arguments, and formal `spec` proofs, an accidental breaking change in a `1.2.3 -> 1.2.4` patch would cascade proof failures across hundreds of downstream packages.
* **Why Option B (Exact Hash Equality) Was Rejected:**
  * *Version Inflation:* Adding a new helper function or narrowing a return error set is strictly backwards-compatible and must remain a `MINOR` release.

### 4. Locked Decision

#### 4.1 The 7-Dimension Mechanical `GFI1 v2` SemVer Matrix
Given a published baseline `GFI1_old` and candidate `GFI1_new`, `gift check --semver <baseline>` evaluates **all 7 dimensions** over every `export`ed `DefId`:

| Dimension | `MINOR` (Allowed in `1.x -> 1.(x+1)`) | `MAJOR` (Requires `2.0.0` Bump) | Diagnostic Code |
| :--- | :--- | :--- | :--- |
| **1. Named Params & Record Defaults (`ADR-055`, `ADR-086`)** | Adding a new record field *with* a `const` default (`..`-compatible); preserving all existing param names & positions | Renaming or reordering any exported function's parameter; adding a required param; removing a field's `const` default | **`E-SEMVER-PARAM-RENAMED`** |
| **2. ACI Error Unions (`ADR-057`)** | **Narrowing** return error set ($E_{\text{new}} \subseteq E_{\text{old}}$, e.g. `! A \| B` $\to$ `! A` or `! Never`) | **Widening** return error set ($E_{\text{new}} \not\subseteq E_{\text{old}}$, adding any new error variant) | **`E-SEMVER-ERROR-WIDENED`** |
| **3. Effect Rows (`ADR-048`, `ADR-081`)** | **Shrinking** required effect set ($\text{Eff}_{\text{new}} \subseteq \text{Eff}_{\text{old}}$); generalizing a param HOF to accept `..Eff` | **Adding** any required effect ($\text{Eff}_{\text{new}} \not\subseteq \text{Eff}_{\text{old}}$), which would also violate downstream `gift.lock` v2 budgets | **`E-SEMVER-EFFECT-ADDED`** |
| **4. `spec` Liskov Substitutability (`ADR-016`, `ADR-090`)** | **Weakening** `requires` ($\text{req}_{\text{old}} \implies \text{req}_{\text{new}}$) or **Strengthening** `ensures` ($\text{ens}_{\text{new}} \implies \text{ens}_{\text{old}}$), mechanically discharged by Wall 1 SMT! | Strengthening `requires`, weakening `ensures`, or failing SMT implication discharge | **`E-SEMVER-SPEC-LISKOV-VIOLATION`** |
| **5. Wire & Schema Tags (`14_...md`, `ADR-069`)** | Adding a new `#N` field with default (unused tag ID); tombstoning a deprecated optional field (`#N: _`) | Reusing a tombstoned `#N: _`, changing `#N`'s type or `wire_name`, or removing a required wire field | **`E-SEMVER-WIRE-BREAK`** |
| **6. Public Types, Variants & `export use` (`ADR-092`)** | Adding a variant to an **`opaque`** sum type; moving an item internally while keeping its `export use` facade with same `DefId` | Adding or removing a variant on a **non-`opaque`** public sum type (breaks exhaustive caller `match`!); removing/narrowing an `export` | **`E-SEMVER-EXHAUSTIVE-VARIANT-ADDED`** |
| **7. Evidence Lattice (`ADR-017`)** | Upgrading evidence (`Trust -> Dst -> Proven`) | Downgrading evidence (`Proven -> Dst` or `Proven -> Trust`) | **`E-SEMVER-EVIDENCE-DOWNGRADE`** |

#### 4.2 CLI & Registry Enforcement
* `gift check --semver <version-or-gfi1-path>` computes the exact minimum required SemVer bump (`PATCH`, `MINOR`, or `MAJOR`) and emits machine-readable `gift.diag.v1` diagnostics naming every offending `DefId` and exact diff.
* `gift publish` runs `gift check --semver` automatically against the latest published version in the same major line; publishing a `MAJOR` delta under a `MINOR`/`PATCH` version is **hard-blocked** (zero honor-system bypasses).

### 5. Formal & Practical Consequences
* **Formal:** Turns Liskov Behavioral Subtyping (including formal `requires`/`ensures` SMT implication, effect contravariance/covariance, ACI error covariance, and wire-tag monotonicity) into an automated, whole-ecosystem static invariant.
* **Practical:** Makes `gift update` within any `1.x` line genuinely safe—if a minor update compiles under `gift check --semver`, downstream callers' builds, exhaustive `match`es, `gift.lock` effect budgets, and `spec` proofs are guaranteed not to break.

### 6. Cross-References
* `14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md` (`#N` wire tags & `schema.lock`)
* `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (`GFI1 v2` interface schema)
* **ADR-017** (Evidence Lattice), **ADR-055** (`NamedArg`), **ADR-057** (ACI Error Hashes), **ADR-067** (`GFI1 v2`), **ADR-081** (Effect-Budget Firewall), **ADR-092** (`export use`)

---

## ADR-101: `extern "c"` / `host_rust` `FfiSafe` Type Boundary & Zone C Panic/Errno-to-Outcome Firewall

* **Status:** Locked (Milestone 40 Class A Foreign Function Interface & Zone C Containment SSOT; extends `ADR-021`, `ADR-023`, `ADR-041`, `ADR-070`, and `ADR-082`)
* **Milestone Lineage:** M21 (`ADR-021` 3-Zone Stratification + `ADR-023` Mode 3 `Untrusted<T>`/`Secret<T>` seams) $\rightarrow$ M24 (`ADR-041` `host_rust` escape hatch & Strangler Fig) $\rightarrow$ M34 (`23_...md` polyglot FFI/bindgen) $\rightarrow$ M38 (`ADR-082` `Secret<T>` hygiene) $\rightarrow$ M40 (Closed `FfiSafe` type boundary & Zone C panic/errno firewall)
* **Primary Diagnostics:** `E-ZON-FFI-OUTSIDE-ZONEC`, `E-FFI-UNSAFE-TYPE`, `E-FFI-SECRET-LEAK`, `E-FFI-MISSING-ERRNO-MAP`, `E-FFI-NON-REPRC-LAYOUT`
* **Wall-2 TCB Impact:** `+0 LOC` (all FFI lives strictly in Zone C; Wall 2 never verifies C/Rust foreign bodies—it enforces the Zone A/B/C isolation wall and `Untrusted<T>` taint boundary)

### 1. Context
Production adoption requires seamless interoperability with existing C libraries (BoringSSL, SQLite, zstd, hardware SDKs) and Rust crates (`host_rust`, `ADR-041`). However, an undisciplined FFI boundary can destroy every safety guarantee Gift provides:
1. **ABI Layout Corruption:** Passing Gift-managed types (`CowArc<T>`, `Text`, `List<T>`, `Map<K, V>`, niche-packed ADTs) directly across `extern "c"` causes instant memory corruption because their layout is compiler-optimized (`ADR-070`), not C-ABI stable.
2. **Unwinding Across FFI (Instant UB):** A Rust panic inside a `host_rust` crate unwinding through an `extern "C"` frame or into Gift's Zone B structured-concurrency runtime violates `ADR-071`'s 4-way recovery algebra (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`) and causes undefined behavior.
3. **Clobbered `errno` & Untainted Foreign Data:** Calling an allocator or logging routine between a C syscall and reading `errno` silently overwrites the error code; returning raw foreign bytes directly as validated `Bytes` bypasses Mode 3 `Untrusted<T>` taint tracking (`ADR-023`).

### 2. Considered Options
1. **Option A — Unrestricted FFI Across Zone B/C (Raw Pointer Escape Hatch):** Allow `extern "c"` blocks inside any Zone B module and permit passing arbitrary Gift structs across C ABI.
2. **Option B — Zero Native FFI (IPC / Wasm-Only Interop):** Ban `extern "c"` and `host_rust` entirely, forcing all interop over gRPC or Wasm linear memory.
3. **Option C — Strictly Zone-C-Confined `FfiSafe` Type Boundary & Mandatory Panic/Errno-to-Outcome Firewall (Selected):** Confine all `extern "c"` and `host_rust` declarations strictly to Zone C (`host_rt`), enforce a closed `FfiSafe` C-ABI type predicate (`E-FFI-UNSAFE-TYPE`), automatically wrap every foreign entry point in a panic-catching + atomic-`errno`-capturing firewall that maps faults into typed `T ! FfiErr` or `Outcome::Halt`, and taint all inbound foreign buffers as `Untrusted<Bytes>`.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Unrestricted Zone B FFI) Was Rejected:**
  * *Collapses 3-Zone Isolation & MVS-2A:* A single C call in Zone B could mutate a `CowArc<T>` refcount or dereference a dangling pointer inside business logic, invalidating Zone B's zero-`unsafe` guarantee (`ADR-021`).
* **Why Option B (IPC-Only Interop) Was Rejected:**
  * *Kills Strangler Fig Adoption & Low-Latency Drivers:* Prevents wrapping existing in-process Rust/C libraries (crypto, compression, SQLite, DPDK/NIC drivers) without unacceptable serialization overhead.

### 4. Locked Decision

#### 4.1 Zone C Containment & Capability Facade Law
* `extern "c"` and `host_rust` bindings are **legal exclusively in Zone C (`host_rt`)**; appearing in Zone A or Zone B fails unconditionally with **`E-ZON-FFI-OUTSIDE-ZONEC`**.
* Zone B business logic never calls `extern "c"` or `host_rust` directly—it consumes a typed `effect` capability (`effect Crypto`, `effect Compress`) whose Zone C `handle` encapsulates the FFI shim and is tracked transparently in `gift.lock` v2 (`ADR-081`).

#### 4.2 Closed `FfiSafe` Type Predicate (`extern "c"`)
Every parameter and return type crossing `extern "c"` MUST satisfy the compiler-checked `FfiSafe` predicate (zero user-overridable opt-in):

| Category | `FfiSafe` Status | Rule / Diagnostic |
| :--- | :---: | :--- |
| **Fixed-Width Primitives** (`I8..I64`, `U8..U64`, `F32`, `F64`, `CSize`, `CSsize`, `Bool` as `u8`) | **Allowed** | Exact C23 ABI width & alignment (`stdint.h` / `stddef.h`) |
| **Opaque / Raw Handles** (`RawPtr<T>`, `OpaqueHandle<Tag>`, `FfiSlice<T>` = `{ ptr: RawPtr<T>, len: CSize }`) | **Allowed** | Strictly Zone C only; cannot cross into Zone B without copying/validating into `Untrusted<Bytes>` |
| **Flat C-Layout Structs / Tag Enums** (`repr_c` record/enum whose fields are all `FfiSafe`) | **Allowed** | Non-`repr_c` records/enums rejected with **`E-FFI-NON-REPRC-LAYOUT`** |
| **Gift Managed / Verified Types** (`Text`, `List<T>`, `Map<K, V>`, `CowArc<T>`, `Decimal<S>`, `Design<S>`, closures, `T ! E`) | **Forbidden** | Rejected with **`E-FFI-UNSAFE-TYPE`** |
| **Security-Sensitive `Secret<T>` (`ADR-023`, `ADR-082`)** | **Forbidden** | Rejected with **`E-FFI-SECRET-LEAK`** (must pass through audited `std.crypto` constant-time adapters only) |

#### 4.3 Mandatory Panic, `errno`, and Taint Firewall (Zone C Shim Contract)
Every compiler-generated Zone C FFI shim enforces **4 non-bypassable runtime invariants**:
1. **Zero Unwind Escape:** Every `host_rust` call executes inside a panic-catch barrier (`catch_unwind` boundary); any foreign panic is converted deterministically into a structured `Outcome::Halt(HostPanic { module, message })` (or typed `FfiErr.HostPanic` when the capability signature declares `! FfiErr`), allowing Zone B's structured-concurrency nursery (`ADR-071`) to cancel siblings and run `compensate` (`ADR-089`) cleanly without UB.
2. **Atomic `errno` / `GetLastError()` Capture:** For `extern "c"` functions annotated as `errno`-reporting, the generated shim reads thread-local `errno` (POSIX) or `GetLastError()` (Windows) on the **exact next machine instruction** after the C call returns—before any allocation, lock, or logging—and maps non-zero values into `T ! FfiErr` (`E-FFI-MISSING-ERRNO-MAP` if an `errno`-annotated foreign call returns an infallible type).
3. **Mode 3 Inbound Tainting (`ADR-023`):** All byte buffers and strings marshaled from `extern "c"` into Zone B enter wrapped as `Untrusted<Bytes>` / `Untrusted<Text>`, forcing explicit schema/UTF-8 validation before reaching Zone A `core_m0`.
4. **DST Mockability (`ADR-071`):** Because Zone B only sees the `effect` interface, `SimRuntime` swaps the Zone C FFI `handle` for a deterministic in-memory mock handle with zero changes to Zone B code.

### 5. Formal & Practical Consequences
* **Formal:** Preserves strict 3-Zone isolation ($Z_A <: Z_B <: Z_C$), Mode 3 TINI/taint soundness, and 4-way recovery totality (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`) even when integrating with legacy C and Rust ecosystems.
* **Practical:** Enables zero-overhead Strangler Fig migration (`ADR-041`) to existing C/Rust libraries while eliminating C-ABI corruption, silent `errno` clobbering, and cross-FFI unwind UB.

### 6. Cross-References
* `23_GOD_TIER_CROSS_BOUNDARY_POLYGLOT_INTEROP.md` (Polyglot FFI & bindgen)
* **ADR-021** (3-Zone Stratification), **ADR-023** (Mode 3 Security Seams), **ADR-041** (`host_rust` & Strangler Fig), **ADR-071** (4-Way Recovery & `SimRuntime`), **ADR-082** (`Secret<T>` Pipeline)

---

## ADR-102: Exhaustive Class A (v1.0 Irreversible) Freeze Sign-Off & Separation from Class B (v1.5/v2.0 Swappable Internals)

* **Status:** Locked (Milestone 40 — **Final Class A Freeze Sign-Off & Governance Seal**; consolidates and closes **ADR-001 through ADR-102**)
* **Milestone Lineage:** M1–M30 (`ADR-001`..`ADR-042` Core Language, Dual-Wall Verification & Toolchain) $\rightarrow$ M32–M36 (`ADR-043`..`ADR-062` God-Tier Ergonomics, Formal Calculus & Semantic Audit) $\rightarrow$ M37–M38 (`ADR-063`..`ADR-082` 12-Layer Stack & Deep Engineering Details) $\rightarrow$ M39 (`ADR-083`..`ADR-092` v1.0 Irreversible Usability & Two-Tier Governance) $\rightarrow$ M40 (`ADR-093`..`ADR-102` Exhaustive Class A Completion & Official Freeze Sign-Off)
* **Primary Diagnostics:** `E-ED-EDITION-MISMATCH`, `E-COMPAT-CLASS-A-VIOLATION`, `E-COMPAT-WIRE-MAGIC-MISMATCH`
* **Wall-2 TCB Impact:** `+0 LOC` (permanently seals the `{syn, sha2}` Wall 2 TCB dependency boundary for Gift v1.0)

### 1. Context
Across **40 milestones** and **102 Architecture Decision Records**, Gift v1.0 has undergone four hostile cross-feature audits, a 12-layer full-stack Pareto optimization, a complete deep-engineering specification, a 10-scenario Day-1 usability torture test, and an exhaustive closure of every remaining operational-semantics, numeric, closure, pattern, SemVer, and FFI edge case.

At this juncture, two opposite architectural risks must be neutralized permanently:
1. **Infinite Design Churn:** Continuing to reopen settled Class A surface/semantic choices delays compiler implementation indefinitely without improving real-world user outcomes.
2. **Premature Internal Ossification:** Accidentally freezing Class B compiler internals (solver heuristics, IR pass scheduling, codegen backends, or IDE UX) alongside Class A contracts would trap Gift v1.x in suboptimal implementations when faster solvers or direct native backends arrive in v1.5/v2.0.

Extending `ADR-091`'s Two-Tier Governance model, **ADR-102** issues the formal **Exhaustive Class A Freeze Sign-Off**, enumerating every locked v1.0 irreversible contract, cleanly separating every swappable Class B internal, and locking the strict 3-Gate Amendment Protocol.

### 2. Considered Options
1. **Option A — Freeze Both Class A Surface and Class B Internals Together:** Lock Wall 1 solver algorithms and `Rust-0` codegen as permanent v1.0 invariants.
2. **Option B — Leave Class A Open During Implementation ("Fix It in Beta"):** Begin compiler implementation while treating syntax, evaluation order, and wire formats as tentative.
3. **Option C — Formal Exhaustive Class A Freeze Sign-Off (`edition = "2026"`) + Open Class B Swappable Internals Charter (Selected):** Permanently freeze all 12 Class A irreversible domains across `ADR-001`–`ADR-102`, certify all Class B internals downstream of Gift's architectural firewalls as freely swappable in `v1.x`, and seal the 3-Gate Class A Amendment Protocol.

### 3. Rejected Alternatives & Exact Failure Modes
* **Why Option A (Freeze Everything) Was Rejected:**
  * *Blocks Post-v1.0 Performance Breakthroughs:* Prevents shipping `Cranelift` fast-dev codegen, direct LLVM IR release builds, or upgraded SMT/CHC solvers in `v1.5` without a breaking major release.
* **Why Option B (Fluid Class A During Implementation) Was Rejected:**
  * *Reintroduces Specification Drift:* Violates Law 25 (100% Zero-Drift SSOT Archive) and risks letting implementation convenience silently degrade top-level ergonomics (violating Law 1: Zero-Fear-of-Backend-Complexity).

### 4. Locked Decision

#### 4.1 Exhaustive Class A (v1.0 Irreversible) Freeze Inventory — All 12 Domains Locked
Every item below is **officially architecture-frozen** for Gift v1.0 (`edition = "2026"`):

| # | Class A Irreversible Domain | Locked ADRs | Non-Negotiable Frozen Invariant |
| :---: | :--- | :--- | :--- |
| **1** | **Lexical & Grammar Surface** | `ADR-001..008`, `ADR-046`, `ADR-051..055`, `ADR-085..086` | Zero `@` (`E-LEX-NO-AT`), 7 top-level constructs, exact 30 global keywords, `UpperIdent`/`LowerIdent`, conflict-free LL(2) grammar, virtual `Semi`, `[k: v]`/`[:]` & `b"..."`, `..` defaults, unified `?` (`?.` banned), zero `'label:` (`ADR-096`) |
| **2** | **Core Type, Effect & Row System** | `ADR-043`, `ADR-048..049`, `ADR-056..057`, `ADR-060`, `ADR-083`, `ADR-088`, `ADR-096` | Return-first `-> T ! E with Eff`, ACI error unions, `coherent handle` polymorphism, implicit row-polymorphic HOFs, strict `var` invariance, Skolem-safe `Design<*>`, first-class `Never` ($\bot$) |
| **3** | **Operational Semantics & Evaluation** | `ADR-058`, `ADR-090`, `ADR-093`, `ADR-098` | Strict left-to-right source evaluation (including named args & `|>`), reverse-LIFO destruction, zero global `var` (`E-SYN-NO-GLOBAL-VAR`), acyclic `P3.75 const let`, total desugaring into Core $\lambda_{\text{Gift}}$ v2 |
| **4** | **Memory Model & Closures** | `ADR-021..022`, `ADR-024`, `ADR-070`, `ADR-084`, `ADR-097` | 3-Zone stratification ($Z_A <: Z_B <: Z_C$), MVS-2A `CowArc`, Zone B recursive ADT auto-indirection vs. Zone A `BoundedArena<T, N>`, dual-discipline closure capture (non-escaping `var` borrow vs. escaping MVS-2A value, zero `Fn`/`FnMut`/`move`) |
| **5** | **Numerics, Equality & Dimensions** | `ADR-025`, `ADR-047`, `ADR-049`, `ADR-079`, `ADR-094`, `ADR-095` | Total `Eq`/`Ord`/`Hash` (no `PartialEq`/`PartialOrd`; `TotalF64` quarantine), zero-implicit-widening (`.into()`/`.try_from()`/`.rescale()`, no numeric `as`), `Decimal<S>` (`I256` single-rounding), `Money<C: Currency>` |
| **6** | **Pattern Matching & Dataflow** | `ADR-009..010`, `ADR-059`, `ADR-077`, `ADR-099` | Identical `PatOr` bindings, Maranget + decidable refined-interval exhaustiveness, De Morgan flow-sensitive `is` narrowing (`&&`/`||`/`!`/early-exit), `RelPlan<Row, B>` unified `|>` queries |
| **7** | **Durable Concurrency & Recovery** | `ADR-044..045`, `ADR-069`, `ADR-071`, `ADR-076`, `ADR-089` | 4-way recovery (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`), `StaleView<D<S>>` decay, `CommittedOk -> Compensated` tombstone, `GSP2` durable branch ledger (`parallel`/`race`/`compensate`), canonical lock ordering |
| **8** | **Verification & Evidence Lattice** | `ADR-012..020`, `ADR-050`, `ADR-061..062`, `ADR-090` | Dual-Wall architecture, `{syn, sha2}` Wall 2 TCB, strict `Proven > Dst > Trust` lattice, 8-class `spec` completeness boundary, `GFC1 v2` binary proof protocol |
| **9** | **Standard Library & Entrypoint** | `ADR-004`, `ADR-037`, `ADR-087` | Minimal frozen pure-only `std.prelude` (zero ambient I/O), 30-module `std.*` API surface, 4-phase `fn main()` capability/nursery/SIGTERM contract |
| **10** | **Modules, Supply Chain & SemVer** | `ADR-028`, `ADR-067`, `ADR-081`, `ADR-092`, `ADR-100` | Explicit non-glob `export use` facades, canonical `DefId` diamond rules, `gift.lock` v2 transitive effect-budget firewall, mechanical `GFI1 v2` `gift check --semver` contract |
| **11** | **Security Seams & Zone C FFI** | `ADR-023`, `ADR-041..042`, `ADR-082`, `ADR-101` | Mode 3 (`Untrusted`, `Verified`, `StaleView`, `Secret`), zero-RCE supply chain (no `build.rs`/proc-macros), Zone C `FfiSafe` boundary + panic/`errno`/taint firewall |
| **12** | **Canonical Wire Formats & Diagnostics** | `ADR-011`, `ADR-014`, `ADR-066..067`, `ADR-069`, `ADR-075`, `ADR-080` | `GFC1 v2`, `GFI1 v2`, `GSP2`, `GFCBOR1`, `GFTSPAN2`, `GFTREC01`, `GFVM1`, `gift.diag.v1`, Zero Column Alignment `gift fmt` (`F1`–`F10`) |

#### 4.2 Class B (v1.5/v2.0 Swappable Internals) Charter
All subsystems below are **explicitly un-frozen** and may be rewritten, replaced, or upgraded in any `v1.x` minor release without breaking `edition = "2026"` source code, `GFI1 v2` SemVer, or `GSP2`/`GFC1 v2` wire compatibility:
1. **Wall 1 Proof Orchestrator & Solvers (`ADR-015`, `ADR-062`):** Tier 1 in-process CDCL(T)/EUF/SPFA heuristics, Tier 2/3 external SMT/CHC backends (Z3, cvc5, Spacer, Vampire, AI CEGIS), and `MARCO` MUS minimization speedups—all firewalled behind `GFC1 v2` + Wall 2 (`ADR-012`).
2. **Codegen Backends Downstream of `L1-MemIR`/`M0-ANF` (`ADR-063..065`):** Swapping or adding `Cranelift` fast-dev, direct LLVM IR, `C23` Path C DDC, `Wasm32`, or polyglot SDK generators—all verified bit-exact by 3-way DDC (`ADR-082`).
3. **Middle-End Optimization Passes (`ADR-068`, `ADR-078`):** Perceus `CowArc` reuse heuristics, selective monomorphization thresholds, escape-analysis precision improvements, and `RelPlan` SQL/DuckDB cost-model tuning.
4. **Incremental & Tooling UX (`ADR-067`, `ADR-073`, `ADR-080`):** Salsa 2022 internal query granularity, LL(2) error-recovery diagnostic prose improvements, `gift-lsp` completion ranking, DAP UI, and AI MCP prompt ergonomics.
5. **Runtime Scheduling Internals (`ADR-071`):** `tokio` work-stealing tuning and `SimRuntime` fuzz-seed scheduling heuristics (while preserving bit-exact `GFTREC01` replay for any given seed).

#### 4.3 The 3-Gate Class A Amendment Protocol & Pure-Design Sign-Off
No Class A invariant in §4.1 may ever be modified silently during implementation:
* **Gate 1 (Formal RFC & Counterexample):** Requires a numbered ADR (`ADR-103+`) proving an actual soundness bug, specification contradiction, or verified implementation impossibility—never mere backend convenience (Law 1).
* **Gate 2 (Zero-Regression Proof):** Must prove `+0` global keywords (frozen at 30), LL(2) conflict-freedom, `+0` Wall 2 TCB bloat (`{syn, sha2}`), and 100% `GFI1 v2` / `GSP2` compatibility.
* **Gate 3 (Edition Boundary Enforcement):** Any source-breaking refinement post-v1.0 is strictly deferred to a future `edition = "2029"` (`ADR-052`) accompanied by an automated `gift fix --edition` migrator, with full cross-edition linking via `GFI1 v2`.

**Official Sign-Off:** With **ADR-102**, Milestone 40 completes the exhaustive **Class A (v1.0 Irreversible) Pure Design Specification** for Gift v1.0 (`edition = "2026"`). The specification bundle is formally certified **Implementation-Ready** for Phase 1 compiler construction (`gift-syntax`, `gift-ir`, `gift-check`, `gift-verifier`) upon user authorization.

### 5. Formal & Practical Consequences
* **Formal:** Establishes a complete, closed, machine-auditable boundary between Gift v1.0's permanent mathematical/surface/wire constitution (Class A) and its evolvable compiler engineering internals (Class B).
* **Practical:** Ends the pure-design phase cleanly at **102 locked ADRs** with zero unresolved Class A ambiguities, giving both language adopters (10-year stability) and compiler engineers (backend/solver freedom) an airtight contract.

### 6. Cross-References
* `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Constitutional Rubric)
* `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md` (10-year evolution roadmap)
* `72_V1_LOCK_DAY1_USABILITY_BENCHMARK_AND_FREEZE_CHECKLIST.md` (v1.0 freeze checklist)
* **ADR-001..ADR-092** (Parts 1–10), **ADR-091** (Two-Tier Governance), **ADR-093..ADR-101** (Part 11 Class A Closure)

---

## Appendix: Part 11 Constitutional Compliance & Zero-Drift Verification Matrix

| ADR ID | Global Keywords Added | `@` Attributes Added | Wall-2 (`gift-verifier`) LOC Added | Zone A/B `unsafe` Added | Subsystem / Pipeline Scope | Primary M40 Exhaustive Class A Completion Lock |
| :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **ADR-093** | `+0` (frozen at 30) | `+0` (0) | `+0` (`{syn, sha2}` only) | `0` | Semantics (`L0-HIR`/`M0-ANF`) | Strict left-to-right source-text evaluation (including named args & `\|>` pipelines) & strict reverse-LIFO destruction across all backends and `SimRuntime` |
| **ADR-094** | `+0` | `+0` | `+0` | `0` | Type System / Stdlib (`P1.5`) | Total `Eq`/`Ord`/`Hash` constitution (zero `PartialEq`/`PartialOrd`); raw `F64`/`F32` quarantined to `.ieee_eq()`/`.approx_eq(eps:)`, canonical `TotalF64`/`TotalF32` keys |
| **ADR-095** | `+0` | `+0` | `+0` | `0` | Type System / Numerics (`P1.5`) | Zero-implicit-widening numeric constitution & permanent numeric `as` ban (`E-SYN-NO-NUMERIC-AS-CAST`); explicit `.into()`, `.try_from()`, `.rescale<S2>(rounding:)`, `std.bits` |
| **ADR-096** | `+0` | `+0` | `+0` | `0` | Type System / Control Flow (`P1.5`) | First-class bottom type `Never` ($\bot$, deterministic fallback, `T ! Never == T` niche collapse) & permanent `'label:` sigil ban (`E-SYN-LABEL-BANNED`) |
| **ADR-097** | `+0` | `+0` | `+0` | `0` | Ownership / Closures (`L1-MemIR`) | Dual-discipline closure capture: non-escaping stack `var` borrow vs. escaping automatic MVS-2A value capture (`E-MEM-ESCAPING-VAR-CAPTURE`), zero `Fn`/`FnMut`/`move` |
| **ADR-098** | `+0` | `+0` | `+0` | `0` | Semantics / Comptime (`P0.5`/`P3.75`) | Permanent ban on global mutable state (`E-SYN-NO-GLOBAL-VAR`), zero runtime `init()`, and strictly acyclic compile-time `P3.75 const let` in `gift-vm` Role 4 |
| **ADR-099** | `+0` | `+0` | `+0` | `0` | Pattern / Flow Typing (`P1.5`/`P4`) | 3-law pattern completeness: identical `PatOr` bindings, Maranget + decidable refined-interval exhaustiveness, and De Morgan flow-sensitive `&&`/`\|\|`/`!` `is` narrowing |
| **ADR-100** | `+0` | `+0` | `+0` | `0` | Package / Interface (`GFI1 v2`) | **Milestone 100th ADR:** Mechanical `GFI1 v2` SemVer contract (`gift check --semver`) enforcing 7-dimension Liskov, named-param, error/effect, `spec`, wire & evidence rules |
| **ADR-101** | `+0` | `+0` | `+0` | `0` (Zone C only) | Interop / Security (`Zone C`) | Strictly Zone-C `extern "c"`/`host_rust` closed `FfiSafe` type boundary (`E-FFI-UNSAFE-TYPE`) + mandatory panic-catch, atomic `errno`, and `Untrusted<Bytes>` firewall |
| **ADR-102** | `+0` | `+0` | `+0` (seals TCB) | `0` | Governance / Freeze Sign-Off | Exhaustive 12-domain Class A (`edition = "2026"`) freeze sign-off, Class B swappable internals charter & 3-Gate Class A Amendment Protocol certifying implementation readiness |

*End of Part 11 (`ADR-093` – `ADR-102`). Combined with Parts 1–10 (`ADR-001` – `ADR-092`), the Gift v1.0 Master Architecture Decision Record Encyclopedia now permanently preserves all **102 locked architectural judgments** across Milestones 1–40 — formally sealing Gift v1.0 (`edition = "2026"`) Class A pure design.*
