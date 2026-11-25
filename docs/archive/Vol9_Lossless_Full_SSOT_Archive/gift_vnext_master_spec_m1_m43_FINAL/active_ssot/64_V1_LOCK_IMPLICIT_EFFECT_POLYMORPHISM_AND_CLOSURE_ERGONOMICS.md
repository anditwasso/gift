# 64. v1.0 Irreversible Lock A1: Implicit Effect & Error Polymorphism and Zero-Ceremony Closure Ergonomics

**Document ID:** `64_V1_LOCK_IMPLICIT_EFFECT_POLYMORPHISM_AND_CLOSURE_ERGONOMICS.md`  
**Milestone:** Milestone 39 — Pure Design Only (Zero Rust Implementation)  
**Problem Solved:** **v1.0 Irreversible Problem A1** — Higher-Order Effect & Error Polymorphism Ergonomics  
**ADR Lock:** `ADR-083` (Implicit Row-Polymorphic HOF Signatures, Explicit-Pure Callback Default, Alpha-Canonical `GFI1 v2` Row Binders, and Zero-Cost `P3.5` Defunctionalization)  
**Authoritative Cross-References:**
- `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution)
- `APPENDIX_A_FROZEN_EBNF.ebnf` & `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (LL(2) / $O(N)$ Grammar)
- `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (Return-First `-> T ! E with Eff`, ACI `! E1 | E2`, Leijen Rows)
- `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (Orthogonal Diagnostic Constitution v2)
- `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (Salsa 2022 & Frozen 208-Byte `GFI1 v2` Wire Format)
- `49_LOWERING_MONOMORPHIZATION_EVIDENCE_AND_CPS_TRANSFORM.md` (`P3.5` `MonoKey`, Zero-Vtable Erasure, CPS Transform)
- `52_STDLIB_30_M36_UNIFICATION.md` (Frozen 30 Modules, `std.col` → `std.coll` Consolidation)
- `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md` (Remy/Leijen Row Solver & ACI Error-Union Unification)
- `59_ENGINEERING_DETAIL_RELPLAN_QUERY_OPTIMIZER_AND_4BACKEND_COMPILATION.md` (`RelPlan` Quotation & Zone A `BoundedFold`)
- `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` (MVS-2A Borrow Lowering, `E-MVS-PARALLEL-VAR-RACE`, `Rust-0`)

**Constitutional Compliance Locks:**
- **+0 Global Keywords (Law 6):** Strictly within the 30 frozen global reserved words.
- **+0 `@` Attributes (Law 4):** `TokenKind::At` remains permanently banned (`E-LEX-NO-AT`).
- **+0 Wall 2 TCB (Law 12):** `gift-verifier` remains strictly `{syn, sha2}` with **`+0` LOC** and **`+0` crates** — all row variables and higher-order closures are fully monomorphized and erased in `P3.5` before `P6`/`P7`.
- **Naming Constitution (Law 7):** `UpperIdent` (`PascalCase`, no `_`) for 100% of type parameters, error row variables (`..E`), and effect row variables (`..Eff`); `LowerIdent` (`snake_case`) for 100% of values, fields, functions, and modules.
- **Cryptographic & Wire Separation (`HC-03` / `HC-09` / `NC-04`):** SHA-256 exclusively inside Wall 2 TCB, `GFI1 v2`, and `GFC1 v2`; BLAKE3 exclusively outside Wall 2 (`MonoKey`, `GFTSPAN2`, `GSP2`).

---

## 0. Executive Summary: Solving the Day-1 Usability Trap

Higher-order collection pipelines (`map`, `filter`, `fold`, `find`, `any`, `all`, `flat_map`) are the single most frequent construct developers and AI agents write on Day 1. In every existing typed algebraic-effect or typed-error language, higher-order functions hit an irreversible ergonomic wall:

| Language / Paradigm | Pure Call (`xs \|> map(x => x + 1)`) | Effectful / Fallible Call (`xs \|> map(id => Db.get(id)?)`) | Library Author Signature | Fatal Defect |
| :--- | :--- | :--- | :--- | :--- |
| **Rust** | `xs.iter().map(\|x\| x + 1).collect()` | `xs.iter().map(\|id\| db.get(id)).collect::<Result<Vec<_>, _>>()?` (or `try_fold` / `async` `try_join_all`) | Separate `map` vs `try_map` vs `async` `StreamExt::then` | **API explosion (4× combinators)** + function coloring (`sync`/`try`/`async`/`try_async`). |
| **OCaml 5** | `List.map (fun x -> x + 1) xs` | `List.map (fun id -> Db.get id) xs` | `('a -> 'b) -> 'a list -> 'b list` | **Untyped effects & untyped exceptions**: compiler cannot enforce Zone A purity, `RelPlan` quotation, or exhaustive error handling. |
| **Koka / Effekt** | `xs.map(fn(x) x + 1)` | `xs.map(fn(id) db-get(id))` | `fun map<a, b, e>(xs: list<a>, f: (a) -> e b): e list<b>` | **Angle-bracket row-variable ceremony** on every generic HOF (`<a, b, e, err>`) + conflated error/effect channels obscure explicit `?` failure points. |
| **Naive Rigid-Purity Gift** | `xs \|> map(x => x + 1)` | **Compile error** unless caller writes `map_with_err` or manual `for` loop | `fn map<A, B>(xs: Vec<A>, f: fn(A) -> B) -> Vec<B>` | **Day-1 usability cliff**: breaks natural `\|>` pipelines whenever a lambda touches `Db`, `Http`, `Clock`, or `?`. |
| **Gift v1.0 Lock A1 (This Spec)** | **`xs \|> map(_.id)`** / **`xs \|> map(x => x + 1)`** *(inferred pure `with <>`, infallible `! ∅`)* | **`xs \|> map(id => Db.get(id)?)?`** *(auto-lifts `! DbErr` & `with Db`)* | **`fn map<A, B>(xs: Vec<A>, f: fn(A) -> B ! ..E with ..Eff) -> Vec<B> ! ..E with ..Eff`** | **Pareto-Optimal**: 0 caller annotations, 0 `<..E, ..Eff>` bracket clutter, 100% explicit `?`, 100% pure `fn(A) -> B` default for `RelPlan`/Zone A, 0 runtime cost, +0 Wall 2 TCB. |

### The Four Pillars of Lock A1

1. **Zero-Ceremony Callers:** Callers **never** write effect-row or error-row annotations. `xs |> map(_.id)` automatically instantiates `..E := ∅` and `..Eff := <>` (producing a pure, infallible `Vec<Id>` valid in Zone A). `xs |> map(id => Db.get(id)?)?` automatically instantiates `..E := {DbErr}` and `..Eff := <Db>`, lifting both into the enclosing function while keeping `?` failure propagation 100% visible.
2. **Implicit Row Quantification for Library Authors (`[IMPLICIT-ROW-QUANT]`):** Inside `fn` and `effect` method signatures, free open error row variables (`! ..E`) and effect row variables (`with ..Eff`) are **implicitly universally quantified** at the function's outermost `forall` binder in left-to-right first-occurrence order — eliminating `<A, B, ..E, ..Eff>` angle-bracket ceremony completely while preserving **explicit purity by default** (`fn(A) -> B` always means strictly pure `with <>` and strictly infallible `! ∅`).
3. **100% LL(2) Grammar & Alpha-Canonical `GFI1 v2` Wire Encoding:** Unifies `EffectAtom ::= ".." UpperIdent | Path TypeArgs?` under Law 7 (`UpperIdent`), locks `[DESUGAR-PIPE-TRY]` (`x |> f(args)?` $\leadsto$ `f(x, args)?`), and encodes row binders via canonical De Bruijn indices (`TAG_ERR_ROW_VAR = 0x42`, `TAG_EFF_ROW_VAR = 0x43`) in `GFI1 v2` Section `0x0001` so renaming `..E` $\leftrightarrow$ `..Err` causes **0 downstream Salsa recompilations**.
4. **Zero-Cost `P3.5` Monomorphization & Two-Layer Zone A `BoundedFold` Purity Enforcement:** `P3.5` monomorphizes and defunctionalizes every HOF call into a flat loop with zero `dyn Fn` vtables, zero heap closures, zero `Result` overhead when `..E = ∅`, and zero evidence arguments when `..Eff = <>`. Zone A `BoundedFold` purity is enforced both syntactically/type-wise (`fn(Row) -> Bool` in `RelPlan`) and via instantiated Zone A isolation (`P2.0` `E-EFF-ZONE-A-VIOLATION`), keeping Wall 2 at **`+0 LOC`**.

---

## 1. Formal Specification: Implicit Row-Polymorphic Higher-Order Signatures

### 1.1 Dual-Row Signature Algebra

Gift v1.0 separates **typed recoverable errors** from **algebraic capability/context effects** (Doc 39 §1, Doc 56 §2):
- **Error Channel (`! ErrorUnion`):** An **Associative, Commutative, Idempotent (ACI) semilattice** over nominal error atoms with optional open error row tail(s) `..E`.
  - Empty error set $\emptyset$ is omitted in surface syntax (`-> B` means `-> B ! ∅`).
  - Under the hood in $\lambda_{\text{Gift}}$ v2 (Doc 20), `! E` is the 0-shot abortive effect `Fail<E>`, kept separate from Leijen rows so ACI set-union (`! E1 | E2`), `catch` set-difference narrowing (`[T-CATCH-NARROW]`), and explicit postfix `?` remain exact and zero-overhead.
- **Effect Channel (`with EffectRow`):** A **Remy/Leijen scoped effect row** supporting ordered LIFO duplicate handlers (`<Log | <Log | ρ>>`) and commuting distinct labels (`<Db | <Http | ρ>> ≡ <Http | <Db | ρ>>`), closed (`<>`) or open with at most one tail variable (`..Eff`).
  - Empty effect row `<>` is omitted in surface syntax (`-> B` means `-> B with <>`).

### 1.2 The Explicit-Pure Default Law (`[EXPLICIT-PURE-DEFAULT]`)

> **Normative Law A1-PURE:** Any function type `fn(T1, ..., Tn) -> R` written **without** `! ..E` and **without** `with ..Eff` denotes a **strictly pure (`with <>`), strictly infallible (`! ∅`)** function.

This applies uniformly in **all** syntactic positions:
- Function parameters (`fn filter<Row, B>(q: Query<Row, B>, pred: fn(Row) -> Bool)`)
- Struct/enum fields (`type Comparator<T> = { cmp: fn(T, T) -> Ordering }`)
- `let` bindings, type aliases, `spec` ghost functions, `const fn`, and `RelPlan` combinators.

**Why Explicit-Pure Default Beats Implicit Callback Polymorphism (Superseding Earlier M20 Drafts):**
An earlier exploratory draft considered making bare `fn(A) -> B` inside `fn` parameters implicitly open (`with .._e`) whenever the enclosing `fn` omitted `with`. Lock A1 **permanently rejects** implicit opening of bare `fn(A) -> B` for three decisive reasons:
1. **Local Readability & Zero Action-at-a-Distance:** Seeing `pred: fn(Row) -> Bool` in a signature guarantees at a glance that `pred` is pure and infallible — whether or not the enclosing function happens to have a `with Db` clause.
2. **Safe `RelPlan`, `parallel`, `spec`, and Zone A Contracts:** `RelPlan` quotation (`std.db`, `std.analytics`, `std.search`, Zone A `BoundedFold`) and `const fn` require strictly pure callbacks; if bare `fn(A) -> B` silently opened into an effect-polymorphic row, pure-by-construction APIs would require an ugly negative keyword like `pure fn(A) -> B` (violating Law 6!).
3. **Minimal Author Cost vs. Zero Caller Cost:** Only library authors writing polymorphic HOFs write `! ..E with ..Eff` once in the library header; 100% of application callers write zero annotations.

### 1.3 Implicit Universal Quantification Rule (`[IMPLICIT-ROW-QUANT]`)

Inside any `FnDecl` or `EffectMethodDecl`, free row variables appearing in parameter `fn(...)` types, the return `ReturnClause`, or the trailing `WithClause` are **automatically quantified** at the declaration's outermost type scheme without being listed in `<...>`:

$$\frac{
  \begin{aligned}
  &\vec{\alpha} = \text{ExplicitTypeParams}(\text{FnDecl}) \\
  &\vec{\varepsilon} = \text{OrderedFreeErrRowVars}(\vec{P}, R_{\text{err}}) \quad (\text{left-to-right first occurrence}) \\
  &\vec{\rho} = \text{OrderedFreeEffRowVars}(\vec{P}, R_{\text{eff}}) \quad (\text{left-to-right first occurrence}) \\
  &\text{WF\_Rows}(\vec{\alpha}, \vec{\varepsilon}, \vec{\rho}, \vec{P}, R_{\text{err}}, R_{\text{eff}}, \Gamma_{\text{TypeNS}})
  \end{aligned}
}{
  \Gamma \vdash \text{fn } f\langle\vec{\alpha}\rangle(\vec{P}) \to R \mathbin{!} R_{\text{err}} \;\text{with}\; R_{\text{eff}}
  \;\leadsto\;
  \forall \vec{\alpha}.\; \forall_{\text{err}} \vec{\varepsilon}.\; \forall_{\text{eff}} \vec{\rho}.\; (\vec{P}) \to R \mathbin{!} R_{\text{err}} \;\text{with}\; R_{\text{eff}}
} \quad \textsc{[Implicit-Row-Quant]}$$

#### Canonical Examples of Library-Author Signatures

```gift
// 1. Standard effect- & error-polymorphic HOF (zero <..E, ..Eff> clutter)
export fn map<A, B>(
  xs: Vec<A>,
  f: fn(A) -> B ! ..E with ..Eff,
) -> Vec<B> ! ..E with ..Eff

// 2. Effect-augmenting & error-augmenting HOF (e.g., std.durable.retry_with)
export fn retry_with<T>(
  policy: RetryPolicy,
  body: fn() -> T ! ..E with ..Eff,
) -> T ! ..E | ResilienceErr with Clock + ..Eff

// 3. Error-absorbing HOF (handles ..E into Result<T, E> or catches specific error)
export fn catch_all<T, Err>(
  body: fn() -> T ! Err with ..Eff,
) -> Result<T, Err> with ..Eff

// 4. Strictly pure HOF (e.g., RelPlan quotation — zero !, zero with)
export fn filter<Row, B: RelationalBackend>(
  q: Query<Row, B>,
  pred: fn(Row) -> Bool,
) -> Query<Row, B>

// 5. Multi-callback HOF (shared ..E and ..Eff automatically compute the exact join!)
export fn bimap_pair<A, B, C, D>(
  p: (A, B),
  f: fn(A) -> C ! ..E with ..Eff,
  g: fn(B) -> D ! ..E with ..Eff,
) -> (C, D) ! ..E with ..Eff
```

> **Formal Insight on Multi-Callback Joins (Example 5):**  
> Why does sharing a single `..Eff` across `f` and `g` compute the exact union of their effects? Because in Remy/Leijen row unification (Doc 56 §2.1), if `f` uses `with Db` and `g` uses `with Cache`, unifying `f`'s row `<Db | ρ_f>` with `..Eff` and `g`'s row `<Cache | ρ_g>` with `..Eff` solves `..Eff := <Db | <Cache | ρ_outer>>` automatically! Similarly, in the ACI error semilattice, if `f` fails with `! DbErr` and `g` fails with `! CacheErr`, `..E` unifies to the flat ACI union `! CacheErr | DbErr`! Consequently, a single `EffectRow` NEVER needs two open tail variables `..Eff1 + ..Eff2` (which would violate Remy/Leijen principal unification).

### 1.4 Six Normative Well-Formedness Laws (`WF_Rows`, Checked in `P1.0`–`P1.2`)

Every `FnDecl` and `EffectMethodDecl` using `..E` or `..Eff` MUST satisfy all six laws:

| Law ID | Formal Requirement | Violation Diagnostic | Rationale |
| :--- | :--- | :--- | :--- |
| **`[WF-ROW-1]`** | **Contravariant Appearance Law:** Every implicitly quantified `..E` (or `..Eff`) MUST appear at least once in a contravariant position (inside a `fn(...)` parameter type of the declaration). | `E-EFF-UNBOUND-OUTPUT-ROW` | Prevents nonsensical output-only signatures like `fn foo() -> Int ! ..E with ..Eff` that would fabricate arbitrary unhandled effects or errors out of thin air. |
| **`[WF-ROW-2]`** | **Single Tail Variable per Effect Row:** Any single `EffectRow` (`with ...`) contains **at most one** `..UpperIdent` tail variable. (`ErrorUnion` permits multiple `..E1 \| ..E2` because error unions are an ACI set semilattice, though a single shared `..E` is idiomatic.) | `E-EFF-MULTI-TAIL-ROW` | Preserves principal unification and $O(n)$ determinism in the Remy/Leijen row solver (Doc 56 §2.1); eliminates ambiguous row-splitting search. |
| **`[WF-ROW-3]`** | **No Shadowing of In-Scope Effects (`with ..Eff`):** In `EffectRow`, `..UpperIdent` is **exclusively** an effect row variable (effects compose with `+`, never `..ConcreteEffect`). If `UpperIdent` resolves to an in-scope `effect` declaration in `TypeNS`, reject it. | `E-EFF-ROWVAR-SHADOWS-DECL` | Prevents accidental confusion like `with ..Db` when the author meant `with Db + ..Eff`. |
| **`[WF-ROW-4]`** | **Unambiguous Error-Row vs. Concrete-Spread Resolution (`! ..E`):** In `ErrorUnion`, `..UpperIdent` is resolved in `P1.0`/`P1.2` as follows:<br>1. If `UpperIdent` is **not** bound in `TypeNS` (and not a regular type parameter `<T>`): it is an **implicitly quantified error row variable**.<br>2. If `UpperIdent` resolves to a concrete sum `type` in `TypeNS` (e.g., `type SubErr = ...`): it is a **concrete error-union spread** (existing M30 `\| ..SubErr` lifting). If the exact same concrete `..SubErr` appears in both a callback parameter and the return clause with no polymorphic row var, emit lint `W-EFF-CONCRETE-SPREAD-IN-HOF`. | `W-EFF-CONCRETE-SPREAD-IN-HOF` (lint) | Preserves 100% backward compatibility with M30 `\| ..SubErr` nominal error lifting while giving unbound `..E` / `..Err` clean implicit polymorphism. |
| **`[WF-ROW-5]`** | **Strict Kind Disjointness:** The same `UpperIdent` CANNOT simultaneously serve as a value type parameter `<X>`, an error row variable `! ..X`, or an effect row variable `with ..X` within the same `FnDecl`. | `E-EFF-ROWVAR-KIND-MISMATCH` | Eliminates kind confusion across Value Types ($\star$), Error Sets ($\star_{\text{err}}$), and Effect Rows ($\star_{\text{eff}}$). |
| **`[WF-ROW-6]`** | **Rank-1 Implicit Scope (Explicit Rank-2 Boundary):** Implicit row quantification always binds at the **outermost** `FnDecl` (Rank-1 polymorphism). Higher-order functions that *receive* a polymorphic callback (Rank-2, e.g., requiring a callback that itself works for *all* effects) are not implicitly inferred; Rank-2 parameters remain restricted to compiler-known Rank-2 `'t` tenant/session scopes (`ADR-018`) or explicit `effect` interfaces, preserving decidable HM inference (`P1.2`). | `E-EFF-RANK2-ROW-UNSUPPORTED` | Keeps type inference 100% decidable, principal, and polynomial-time without System F annotations. |

### 1.5 Interaction with `export fn` & Private-Helper SCC Inference (`P1.0`–`P1.5`)

- **Exported Functions (`export fn`, `export(pkg) fn`, `export(workspace) fn`):** Per `E-TYP-EXPORT-SIG-REQUIRED` (Doc 56 §4.5), exported functions MUST declare their explicit parameter and return types. Implicit row quantification (`! ..E with ..Eff`) counts as **fully explicit** for `export fn` — authors NEVER need to repeat `..E` or `..Eff` inside `<...>`.
- **Private Helpers (Tarjan SCC Inference, Doc 56 §4):** Private helper functions that omit return/effect annotations automatically infer `..E` and `..Eff` via the 4-phase Tarjan SCC solver. Mutually recursive polymorphic-row SCCs follow Doc 56 §2.1 & `E-EFF-RECURSIVE-ROW` (requiring explicit `with ..Eff` on SCC members if recursive calls instantiate different rows, preventing infinite row expansion).

---

## 2. Zero-Ceremony Closure Ergonomics & Bidirectional Inference (`P1.2`–`P1.5`)

### 2.1 Surface Ergonomics: Callers Never Write Row Annotations

Every day-1 pipeline pattern compiles with **zero** effect annotations, **zero** error annotations, **zero** turbofish, and **zero** helper variants (`try_map` / `map_async` do not exist):

```gift
// Pattern 1: 1-level `_` placeholder — automatically pure (`with <>`, `! ∅`), Zone A legal
let ids = users |> map(_.id)
let active = users |> filter(_.active)

// Pattern 2: Pratt lambda — automatically pure (`with <>`, `! ∅`), Zone A legal
let doubled = xs |> map(x => x + 1)
let total = amounts |> fold(0, (acc, x) => acc + x)

// Pattern 3: Fallible + effectful lambda — automatically lifts `! DbErr` and `with Db`
let profiles = ids |> map(id => Db.get(id)?)?

// Pattern 4: 1-level `_` with fallible effect call — desugars to `__p0 => Db.get(__p0)?`
let profiles2 = ids |> map(Db.get(_)?)?

// Pattern 5: Multi-stage mixed pure + fallible + effectful pipeline
export fn active_emails(ids: Vec<UserId>) -> Vec<Text> ! DbErr with Db {
  ids
    |> filter(_ != UserId.zero())        // pure: Vec<UserId>
    |> map(id => Db.get(id)?)?           // lifts ! DbErr & with Db -> Vec<User>
    |> filter(_.active)                  // pure: Vec<User>
    |> map(_.email)                      // pure: Vec<Text>
}

// Pattern 6: Multi-error + multi-effect automatic join in a single pipeline
export fn enrich_orders(ids: Vec<OrderId>) -> Vec<Enriched> ! DbErr | HttpErr with Db + Http {
  ids
    |> map(id => {
      let order = Db.load_order(id)?
      let quote = Http.fetch_quote(order.sku)?
      Enriched { order, quote }
    })?
}

// Pattern 7: Tail-position return (enclosing fn returns `Vec<User> ! DbErr with Db`)
export fn load_users(ids: Vec<UserId>) -> Vec<User> ! DbErr with Db {
  ids |> map(id => Db.get(id)?)?
}

// Pattern 8: Local `catch` inside a closure absorbs errors -> outer `map` becomes infallible!
let safe_names = ids |> map(id => Db.get(id).name catch { _ => "unknown" })
// Inferred type of `safe_names`: `Vec<Text>` (with Db, `! ∅` — no trailing `?` needed!)
```

### 2.2 Pipeline Postfix-Try Desugaring Law (`[DESUGAR-PIPE-TRY]`)

In `APPENDIX_A_FROZEN_EBNF.ebnf`, `PostfixOp` (`?`) binds tighter (Tier 1) than `PipeExpr` (`|>`, Tier 7). Therefore, in `ids |> map(id => Db.get(id)?)?`, the parser builds:
```text
Pipe(lhs: Ident("ids"), rhs: Try(Call(Ident("map"), [Lambda(...)])))
```
Phase `P1.2` applies the deterministic **Pipeline Desugaring Law (`[DESUGAR-PIPE-TRY]`)**:
1. `lhs |> f(a1, ..., an)` $\leadsto$ `f(lhs, a1, ..., an)`
2. `lhs |> f(a1, ..., an)?` $\leadsto$ `(f(lhs, a1, ..., an))?`
3. `lhs |> f` $\leadsto$ `f(lhs)`
4. `lhs |> f?` $\leadsto$ `(f(lhs))?`
5. Any other `rhs` (e.g., `lhs |> (x + 1)`): rejected with `E-SYN-INVALID-PIPE-TARGET`.

**Why This Rule Is Essential:**
- In `ids |> map(id => Db.get(id)?)? |> filter(_.active)`, the trailing `?` on stage 2 applies to the result of `map(ids, ...)`, unwrapping `Vec<User> ! DbErr` into `Vec<User>` before piping it into `filter(_.active)`.
- Zero extra parentheses (`(ids |> map(...))?`) are ever required, and `|>` stays 100% left-associative in LL(2).

### 2.3 Formal Bidirectional Typing & Unification Rules (`P1.2`)

Let $\Gamma$ be the value environment, $\mathcal{E}_{\text{ctx}}$ the enclosing function's active error union, and $\mathcal{R}_{\text{ctx}}$ the enclosing function's active effect row.

#### Rule 1 — HOF Instantiation (`[T-HOF-INST]`)
When resolving a call to a polymorphic HOF $h : \forall \vec{\alpha}.\; \forall_{\text{err}} \vec{\varepsilon}.\; \forall_{\text{eff}} \vec{\rho}.\; (\vec{P}) \to R \mathbin{!} R_{\text{err}} \;\text{with}\; R_{\text{eff}}$ at level $\ell$:
- Allocate fresh type unification variables $\vec{?T}$ at level $\ell$ for $\vec{\alpha}$.
- Allocate fresh **ACI error-row unification variables** $\vec{?E}$ at level $\ell$ for $\vec{\varepsilon}$ (initialized to unconstrained open error sets).
- Allocate fresh **Leijen effect-row unification variables** $\vec{?\rho}$ at level $\ell$ for $\vec{\rho}$ (initialized to unconstrained `RowVarSlot::Unbound { level: ℓ }`).

#### Rule 2 — Bidirectional Closure Checking (`[T-CLOSURE-CHECK]`)
When checking a closure `x => body` (or 1-level `_` placeholder desugared to `__p0 => body[__p0/_]`) against expected callback type `fn(A) -> B ! E_exp with Eff_exp`:
$$\frac{
  \Gamma, x : A \;;\; E_{\text{exp}} \;;\; \text{Eff}_{\text{exp}} \;\vdash\; \text{body} \Leftarrow B
}{
  \Gamma \;;\; \mathcal{E}_{\text{ctx}} \;;\; \mathcal{R}_{\text{ctx}} \;\vdash\; (x \Rightarrow \text{body}) \Leftarrow \text{fn}(A) \to B \mathbin{!} E_{\text{exp}} \;\text{with}\; \text{Eff}_{\text{exp}}
} \quad \textsc{[T-Closure-Check]}$$

Crucial consequences of checking `body` under ambient $(E_{\text{exp}}, \text{Eff}_{\text{exp}})$:
1. **Parameter Type Flow:** `x` receives type `A` immediately from the first argument `xs: Vec<A>`, so `x.id`, `.Variant` shorthand, and `x + 1` resolve without any parameter annotation.
2. **Error Propagation Inside Closure (`[T-TRY-IN-CLOSURE]`):** Every `e?` inside `body` with error type $E_i$ emits the ACI subset constraint $E_i \subseteq_{\text{ACI}} E_{\text{exp}}$ (via `resolve_try_atom` / `Into<Src, Dst>`, Doc 56 §2.4).
   - If `E_exp` is a fresh open error variable `?E` (from `map`'s `! ..E`), each `?` site adds its error atom $E_i$ to `?E`'s accumulated ACI lower-bound set $L(?E)$.
   - If `E_exp` is closed `∅` (from a pure-only HOF like `RelPlan.filter`), any `e?` or `fail` inside `body` immediately fails with **`E-EFF-PURE-CALLBACK-REQUIRED`** (or `E-REL-IMPURE-LAMBDA` inside `RelPlan`), blaming the exact `?` or `fail` span!
3. **Effect Propagation Inside Closure:** Every effect call `Eff.op(...)` inside `body` emits `unify_row(<Eff | ?ρ_fresh>, Eff_exp)` (Doc 56 §2.1).
   - If `Eff_exp` is a fresh open row variable `?ρ` (from `map`'s `with ..Eff`), `?ρ` accumulates every distinct effect label invoked inside `body`.
   - If `Eff_exp` is closed `<>` (from a pure-only HOF), any effect call inside `body` immediately fails with **`E-EFF-PURE-CALLBACK-REQUIRED`** (or `E-REL-IMPURE-LAMBDA`), blaming the exact effect operation span!
4. **Closure Generalization / Closing Default (`[T-HOF-CLOSE]`):** After checking all arguments of the HOF call:
   - Any open error variable `?E` with accumulated lower bounds $\{E_1, \dots, E_k\}$ is **closed** to the canonical sorted ACI union $\text{nf}(E_1 \mid \dots \mid E_k)$ (which is $\emptyset$ when $k = 0$!).
   - Any open effect variable `?ρ` whose tail remains an unconstrained fresh variable `?ρ_tail` is **unified with the enclosing function's effect row** $\mathcal{R}_{\text{ctx}}$ (or closed to `<>` when no effect labels were accumulated and the enclosing function is pure!).
   - **Zero-Ceremony Pure Collapse:** When $k = 0$ (no `?`/`fail` in `body`) and zero effect labels were invoked in `body`, `?E` collapses to $\emptyset$ and `?ρ` collapses to `<>`! Therefore `xs |> map(x => x + 1)` has **inferred type `Vec<Int>`** with **no `!` and no `with`**, so no `?` is required or permitted at the call site.
   - **Zero-Ceremony Effect/Error Lifting:** When $k \ge 1$, the HOF returns `Vec<B> ! nf(E_1 | ... | E_k)` and unifies its effect row into $\mathcal{R}_{\text{ctx}}$ (requiring the enclosing function to declare `with Db`, or inferring `with Db` on private helpers via Doc 56 §4). The caller handles the returned `! E` with explicit `?` or `catch` — preserving 100% of Gift's explicit failure-visibility guarantee!

### 2.4 Four Worked End-to-End Unification Traces

#### Trace A — Pure 1-Level Placeholder (`xs |> map(_.id)`)
1. **Input:** `users: Vec<User>` where `User = { id: UserId, active: Bool }`; enclosing `fn` is Zone A pure (`with <>`, `! ∅`).
2. **Desugaring:** `users |> map(_.id)` $\leadsto$ `map(users, __p0 => __p0.id)`.
3. **HOF Instantiation:** `map` instantiated with `?A, ?B, ?E, ?ρ`.
4. **Arg 1 (`users`):** Unifies `Vec<User> ~ Vec<?A>` $\implies$ `?A := User`.
5. **Arg 2 (`__p0 => __p0.id`):** Checked against `fn(User) -> ?B ! ?E with ?ρ`.
   - `__p0.id : UserId` $\implies$ `?B := UserId`.
   - Zero `?`/`fail` sites $\implies L(?E) = \emptyset$.
   - Zero effect calls $\implies$ `?ρ` has 0 labels.
6. **Close & Result:** `?E := ∅`, `?ρ := <>`. Result type = **`Vec<UserId>`** (pure, infallible, Zone A legal).

#### Trace B — Effectful & Fallible Lambda (`ids |> map(id => Db.get(id)?)?`)
1. **Input:** `ids: Vec<UserId>`, `Db.get(id: UserId) -> User ! DbErr with Db`; enclosing `fn` has `-> Vec<User> ! DbErr with Db`.
2. **Desugaring (`[DESUGAR-PIPE-TRY]`):** `(map(ids, id => Db.get(id)?))?`.
3. **HOF Instantiation:** `map` instantiated with `?A, ?B, ?E, ?ρ`.
4. **Arg 1 (`ids`):** `?A := UserId`.
5. **Arg 2 (`id => Db.get(id)?`):** Checked against `fn(UserId) -> ?B ! ?E with ?ρ`.
   - `Db.get(id)` requires `with Db` $\implies$ `unify_row(<Db | ?ρ1>, ?ρ)` $\implies$ `?ρ := <Db | ?ρ1>`.
   - Postfix `?` adds `DbErr` to $L(?E)$ and yields `User` $\implies$ `?B := User`.
6. **Close & Outer `?`:**
   - `?E := {DbErr}`, `?ρ := <Db>` (checked against enclosing `with Db` — **OK**).
   - `map(...)` returns `Vec<User> ! DbErr with Db`.
   - Outer `?` checks `DbErr ⊆_ACI {DbErr}` against enclosing `! DbErr` — **OK**, yielding **`Vec<User>`**.

#### Trace C — Mixed Multi-Effect + Multi-Error Join (`flat_map`)
1. **Input:** `orders |> flat_map(o => fetch_lines(o.id)?)?` where `fetch_lines : fn(OrderId) -> Vec<Line> ! DbErr | CacheErr with Db + Cache`.
2. **Unification:** `?A := Order`, `?B := Line`, `?E := {CacheErr, DbErr}` (ACI sorted), `?ρ := <Cache | <Db | <> >>`.
3. **Result:** Outer `?` lifts `CacheErr | DbErr` into enclosing `!`, and `Cache + Db` into enclosing `with`. Zero annotations written by caller.

#### Trace D — Purity Rejection in `RelPlan` (`query |> filter(u => Db.is_vip(u.id)?)`)
1. **Input:** `std.db.filter<Row, B>(q: Query<Row, B>, pred: fn(Row) -> Bool) -> Query<Row, B>`.
2. **Checking Arg 2:** Expected callback type is `fn(UserRow) -> Bool ! ∅ with <>` (strictly pure by `[EXPLICIT-PURE-DEFAULT]`).
3. **Rejection (`P1.2`):** `Db.is_vip(u.id)?` attempts to unify `<Db | ?ρ1> ~ <>` and `DbErr ⊆_ACI ∅`.
4. **Diagnostic:** Emits **`E-REL-IMPURE-LAMBDA`** (with secondary code `E-EFF-PURE-CALLBACK-REQUIRED`) pinpointing `Db.is_vip(u.id)?`, explaining that `RelPlan` predicates compile to SQL/DuckDB/Tantivy/BoundedFold and must be pure, with a `MachineApplicable` suggestion to either hoist the lookup before the query or materialize first.

### 2.5 Closure Capture Linearity, Multiplicity & `parallel` Concurrency Safety

Gift v1.0 adds **+0 keywords** for closure traits (no `Fn`/`FnMut`/`FnOnce` trait boilerplate!). Instead, `P4.1` (`gift-memir`) infers closure **capture multiplicity** directly from captured places and validates it against the HOF's multiplicity contract:

| Capture Class | Inferred When Closure Body... | Allowed in Sequential `map`/`fold` (0..N calls)? | Allowed in `parallel_map` / `parallel for`? | Diagnostic on Violation |
| :--- | :--- | :---: | :---: | :--- |
| **Pure / Read-Only Capture** | Reads outer immutable `let` bindings (or copies `Copy` values) | **Yes** (0-cost borrow) | **Yes** (shared immutable ref) | — |
| **Outer `var` Mutation Capture** | Mutates an outer `var` binding (e.g., `var count = 0; xs \|> map(x => { count = count + 1; x })`) | **Yes** (MVS-2A sequential unique borrow for duration of HOF call; `f` cannot escape!) | **No** (data race across sibling tasks) | `E-MVS-PARALLEL-VAR-RACE` (Doc 60 §1.4) |
| **Linear Resource Consumption** | Consumes a linear/1-shot value (`OneShotLease`, `StaleView` via `D.reenter`, affine `Cont`) | **No** (`map`/`fold` invokes `f` $0..N$ times!) | **No** | **`E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`** |
| **Non-Escaping Effect Capture** | Invokes ambient effects (`with Db`, `with Tenant`, `with Observe`) | **Yes** (passed via zero-cost evidence in `P3.5`) | **Yes** iff every effect in `..Eff` is `Sync`/`Send`-safe & `!Linear` (e.g., `Db`, `Http`, `Tenant`, `Observe`) | `E-EFF-NON-CONCURRENT-IN-PARALLEL` |

> **Escaping Closure Restriction:** Because `std.coll` combinators (`map`, `filter`, `fold`, `find`, `any`, `all`, `flat_map`) are **non-escaping** (their `f` parameter is consumed within the call and never stored in a heap struct or returned), closures capturing outer `var` or ambient effects require **zero heap allocation (`Box`)** and **zero lifetime annotations**. Storing a closure inside a `type` field or returning a closure from a `fn` requires a pure, move-only capture environment (`fn(A) -> B` with no borrowed outer `var` and no escaping scoped effect handle).

---

## 3. Authoritative Frozen `std.coll` Higher-Order Signatures

> **SSOT Module Name Note (`STD-DRIFT-10`, Doc 52 §1.2):** In Gift v1.0's Frozen 30 Modules, the historical M27 shorthand `std.col` is canonically consolidated into **`std.coll`** (`+0` new modules). All 7 core higher-order combinators (`map`, `filter`, `fold`, `find`, `any`, `all`, `flat_map`) are re-exported in the `std.core` prelude so callers write `xs |> map(...)` directly without extra imports.

### 3.1 Zone B (`Vec<T>`, MVS-2A `CowArc`) — Exact Polymorphic Signatures

```gift
// Module: std.coll (Zone B — MVS-2A CowArc Vec<T>)
// All 7 combinators are implicitly polymorphic in error row `..E` and effect row `..Eff`.
// Pure calls (`..E = ∅`, `..Eff = <>`) collapse to pure, infallible return types with 0 overhead.

export fn map<A, B>(
  xs: Vec<A>,
  f: fn(A) -> B ! ..E with ..Eff,
) -> Vec<B> ! ..E with ..Eff

export fn filter<A>(
  xs: Vec<A>,
  pred: fn(A) -> Bool ! ..E with ..Eff,
) -> Vec<A> ! ..E with ..Eff

export fn fold<A, Acc>(
  xs: Vec<A>,
  init: Acc,
  f: fn(Acc, A) -> Acc ! ..E with ..Eff,
) -> Acc ! ..E with ..Eff

export fn find<A>(
  xs: Vec<A>,
  pred: fn(A) -> Bool ! ..E with ..Eff,
) -> A? ! ..E with ..Eff

export fn any<A>(
  xs: Vec<A>,
  pred: fn(A) -> Bool ! ..E with ..Eff,
) -> Bool ! ..E with ..Eff

export fn all<A>(
  xs: Vec<A>,
  pred: fn(A) -> Bool ! ..E with ..Eff,
) -> Bool ! ..E with ..Eff

export fn flat_map<A, B>(
  xs: Vec<A>,
  f: fn(A) -> Vec<B> ! ..E with ..Eff,
) -> Vec<B> ! ..E with ..Eff
```

#### Operational & Short-Circuit Semantics (Deterministic Evaluation Order)
- **Strict Left-to-Right Order:** Every combinator iterates indices $i = 0, 1, \dots, \text{len}(xs) - 1$ deterministically (critical for DST bit-exactness and `PersistedCps` replay).
- **Immediate Error Short-Circuit (`Fail` / `Cancel` / `Halt`):** On the first index $i$ where `f` returns `Fail(e)` (or `Cancel`/`Halt`), iteration stops immediately, drops any partially constructed output `Vec` via LIFO MVS-2A drop, and propagates `Fail(e)` (`Cancel`/`Halt`) upward.
- **Boolean Short-Circuit (`find`, `any`, `all`):** `find` stops on the first `true` returning `Some(xs[i])`; `any` stops on the first `true` returning `true`; `all` stops on the first `false` returning `false`.

### 3.2 Zone A (`BoundedVec<T, const N: UInt>`, `#![no_std]`, Zero-`alloc`) — Exact Signatures

In Zone A (`core_m0`), all 7 combinators are also provided on stack-bounded `BoundedVec<T, const N: UInt>` with **exact `QF_LIA` capacity tracking** and **implicit `! ..E with ..Eff` polymorphism** (allowing Zone-A-legal errors like `! Overflow` or `! CollErr` while `P2.0` statically rejects any Zone B/C effect!):

```gift
// Module: std.coll (Zone A — core_m0, #![no_std], zero-alloc, zero-unsafe, stack-bounded)

export fn bvec_map<A, B, const N: UInt>(
  xs: BoundedVec<A, N>,
  f: fn(A) -> B ! ..E with ..Eff,
) -> BoundedVec<B, N> ! ..E with ..Eff

export fn bvec_filter<A, const N: UInt>(
  xs: BoundedVec<A, N>,
  pred: fn(A) -> Bool ! ..E with ..Eff,
) -> BoundedVec<A, N> ! ..E with ..Eff

export fn bvec_fold<A, Acc, const N: UInt>(
  xs: BoundedVec<A, N>,
  init: Acc,
  f: fn(Acc, A) -> Acc ! ..E with ..Eff,
) -> Acc ! ..E with ..Eff

export fn bvec_find<A, const N: UInt>(
  xs: BoundedVec<A, N>,
  pred: fn(A) -> Bool ! ..E with ..Eff,
) -> A? ! ..E with ..Eff

export fn bvec_any<A, const N: UInt>(
  xs: BoundedVec<A, N>,
  pred: fn(A) -> Bool ! ..E with ..Eff,
) -> Bool ! ..E with ..Eff

export fn bvec_all<A, const N: UInt>(
  xs: BoundedVec<A, N>,
  pred: fn(A) -> Bool ! ..E with ..Eff,
) -> Bool ! ..E with ..Eff

// Bounded flat_map: output capacity M is statically bounded; exceeding M raises CollErr.CapacityFull(M)
export fn bvec_flat_map<A, B, const N: UInt, const M: UInt, const K: UInt>(
  xs: BoundedVec<A, N>,
  f: fn(A) -> BoundedVec<B, K> ! ..E with ..Eff,
) -> BoundedVec<B, M> ! ..E | CollErr with ..Eff
```

> **Note on `spec` Laws for `std.coll`:**
> ```gift
> export spec CollHofLaws {
>   property<A, B, const N: UInt> bvec_map_preserves_len:
>     forall xs: BoundedVec<A, N>, f: fn(A) -> B.
>       bvec_len(bvec_map(xs, f)) == bvec_len(xs)
>   property<A, const N: UInt> bvec_filter_le_len:
>     forall xs: BoundedVec<A, N>, p: fn(A) -> Bool.
>       bvec_len(bvec_filter(xs, p)) <= bvec_len(xs)
> }
> ```
> Notice how `spec` properties quantify over strictly pure `f: fn(A) -> B` (via `[EXPLICIT-PURE-DEFAULT]`), ensuring every SMT proof obligation stays in pure, total first-order logic!

### 3.3 Contrast: Pure-Required Signatures (`RelPlan`, `parallel`, `const fn`)

| Context | Signature Pattern | Why Purity / Constraints Are Enforced |
| :--- | :--- | :--- |
| **`RelPlan` Querying (`std.db` / `std.analytics` / `std.search` / Zone A `BoundedFold`)** | `fn filter<Row, B: RelationalBackend>(q: Query<Row, B>, pred: fn(Row) -> Bool) -> Query<Row, B>`<br>`fn project<Row, Out, B: RelationalBackend>(q: Query<Row, B>, f: fn(Row) -> Out) -> Query<Out, B>` | `P3.5` quotes `pred` and `f` into closed `RelExpr` AST (SQL `WHERE`/`SELECT`, DuckDB projection, Tantivy filter, Zone A `BoundedFold`). Arbitrary effects/errors cannot execute inside Postgres or DuckDB. |
| **Bounded Parallel Map (`std.conc`)** | `fn parallel_map<A, B>(xs: Vec<A>, limit: UInt, f: fn(A) -> B ! ..E with ..Eff) -> Vec<B> ! ..E \| CancelReason with ..Eff` | Allows concurrent `Db`/`Http` effects and `! ..E` error propagation with structured cancellation, while `P4.1` enforces `E-MVS-PARALLEL-VAR-RACE` and `E-EFF-NON-CONCURRENT-IN-PARALLEL`. |
| **Pure `const fn` (`P3.75` `gift-vm` Role 4)** | `const fn comptime_map<A, B, const N: UInt>(xs: [A; N], f: fn(A) -> B) -> [B; N]` | Air-gapped compile-time evaluation (`Law 22`): zero I/O, zero effects, total termination. |

---

## 4. 100% LL(2) Grammar Compliance Proof (`APPENDIX_A` EBNF Lock)

### 4.1 Surgical EBNF Reconciliation (Law 7 `UpperIdent` Alignment)

In M36 `APPENDIX_A_FROZEN_EBNF.ebnf` (lines 75–81), `ErrorAtom` already accepted `UpperIdent` (`".." TypeRef`), whereas `EffectAtom` had a residual `LowerIdent` (`".." LowerIdent`) that conflicted with Law 7 (`UpperIdent` for 100% of types, effects, type params, and row variables). Lock A1 canonically unifies both productions:

```ebnf
(* --- 1.4 fn & Function Types (M39 Lock A1 — 100% Law 7 UpperIdent) --- *)
FnDecl          ::= "const"? "fn" LowerIdent TypeParams? "(" ParamList? ")"
                    ReturnClause? WithClause? Block

ReturnClause    ::= "->" TypeRef ( "!" ErrorUnion )?
                  | "!" ErrorUnion
ErrorUnion      ::= ErrorAtom ( "|" ErrorAtom )*
ErrorAtom       ::= ".." UpperIdent                          (* Error row var OR concrete sum spread *)
                  | TypeRef

WithClause      ::= "with" EffectRow
EffectRow       ::= EffectAtom ( "+" EffectAtom )*
EffectAtom      ::= ".." UpperIdent                          (* Effect row variable — Law 7 UpperIdent *)
                  | Path TypeArgs?

PrimaryType     ::= Path TypeArgs?
                  | "fn" "(" TypeRefList? ")" ReturnClause? WithClause?
                  | "(" TupleTypeItems? ")"
                  | "[" TypeRef ";" ConstExpr "]"
```

**Global Keyword Delta:** **`+0`** (all tokens `"fn"`, `"with"`, `"->"`, `"!"`, `"|"`, `"+"`, `".."`, `UpperIdent` already exist in the frozen 30-keyword lexer).  
**`@` Attribute Delta:** **`+0`** (`TokenKind::At` remains banned).

### 4.2 Formal `FIRST_2` / `FOLLOW_2` LL(2) Conflict-Freedom Proof

We verify every decision point touched by implicit row-polymorphic HOF signatures, closures, and fallible pipelines:

| Grammar Production | Competing Alternatives | `FIRST_2` / `LA(1), LA(2)` Sets | Disjoint? | Proof |
| :--- | :--- | :--- | :---: | :--- |
| **`EffectAtom`** | `".." UpperIdent` vs `Path TypeArgs?` | `LA(1) == DotDot` vs `LA(1) ∈ {UpperIdent, LowerIdent}` | **Yes (LL(1))** | `DotDot` (`..`) never starts a `Path`. |
| **`ErrorAtom`** | `".." UpperIdent` vs `TypeRef` | `LA(1) == DotDot` vs `LA(1) ∈ {UpperIdent, LowerIdent, Fn, LParen, LBracket}` | **Yes (LL(1))** | `DotDot` (`..`) never starts a `TypeRef`. |
| **`ReturnClause`** | `"->" TypeRef ...` vs `"!" ErrorUnion` | `LA(1) == Arrow` vs `LA(1) == Bang` | **Yes (LL(1))** | Strictly disjoint leading tokens. |
| **`PrimaryType`** (`fn(...)` inside `Param`) | `fn(...)` type vs next `fn name(...)` decl (error recovery) | `LA(1) == Fn, LA(2) == LParen` vs `LA(1) == Fn, LA(2) == LowerIdent` | **Yes (LL(2))** | Preserves Doc 55 §2 Trace 2 error recovery intact (`fn(` = `FnType`, `fn ident` = top-level `FnDecl`). |
| **`PrimaryType` trailing `WithClause` vs enclosing `FnDecl` `WithClause`** | `f: fn(A) -> B with ..Eff, ...` vs `fn map(...) -> Vec<B> with ..Eff { ... }` | Inside `(...)`: `FOLLOW(Param) = {Comma, RParen}`; outside `)`: `FOLLOW(FnDecl Header) = {LBrace}` | **Yes (LL(1))** | Every `FnType` parameter is strictly delimited by `,` or `)` inside `ParamList`; `WithClause` binds greedily to the innermost `FnType` and stops immediately at `,` or `)`. |
| **`PrimaryType` inside `ReturnClause` of outer `FnDecl`** | `fn make() -> fn(A) -> B with ..Eff { ... }` | `WithClause` binds greedily to inner `FnType`; if outer `fn` also has `with`, author parenthesizes `(fn(A) -> B) with Outer` | **Yes (LL(1))** | Standard greedy attachment (`WithClause` is right-most of `FnType`); zero shift/reduce ambiguity. |
| **`LambdaExpr` vs `AssignExpr`** | `x => expr` / `(a, b) => expr` vs `x` / `(a, b)` | Pratt lookahead: `LowerIdent` followed by `FatArrow` (`=>`), or balanced `(` ... `)` followed by `FatArrow` (memoized $O(N)$ `failed_lambda` bit, Doc 38 §3) | **Yes ($O(N)$)** | Unchanged from M36 frozen parser; guaranteed linear time with zero exponential backtracking. |
| **`PipeExpr` + `PostfixOp` (`?`)** | `xs \|> map(id => Db.get(id)?)?` | Inner `?` is inside `(...)` (`ArgList`); outer `?` follows `)` as `PostfixOp` on RHS `Call` | **Yes (LL(1))** | `PostfixOp` attaches `?` to `Call(map, [...])`; `[DESUGAR-PIPE-TRY]` lifts `?` to `(map(xs, [...]))?` in `P1.2`. |

**Theorem 4.1 (Zero-Regression LL(2) / $O(N)$ Parsing):** Under Lock A1, Gift v1.0 remains 100% LL(2) (with $O(N)$ memoized `failed_lt` / `failed_lambda` lookahead), adds 0 new keywords, 0 new tokens, and 0 precedence shifts.

---

## 5. Canonical `GFI1 v2` Binary Wire Encoding (`0x0001 TYPE_EFFECT_TABLE`)

Cross-package HOF calls (such as calling `std.coll.map` or a workspace library's `retry_with` across a `GFI1 v2` boundary) must serialize implicit row-polymorphic signatures **canonically, deterministically, and alpha-invariantly** without altering the frozen 208-byte `GFI1 v2` header (Doc 48 §2.3).

### 5.1 Wire Representation in Section `0x0001 TYPE_EFFECT_TABLE`

Each exported `FnSig` record inside TLV Section `0x0001 TYPE_EFFECT_TABLE` encodes its quantifier header and type/row terms using **De Bruijn binder indices** rather than source variable names:

```text
record GfiFnSig {
  def_id:           CanonGlobalDefId,        // (PkgName, Major, ModPath, ValueNS, LowerIdent)
  vis_tag:          u8,                      // VIS_PUBLIC (0x01) | VIS_WORKSPACE (0x02)
  fn_flags:         u8,                      // bit 0: is_const, bit 1: is_zone_a, bit 2: non_escaping_callbacks
  type_param_count: u16,                     // |α| explicit value/const type parameters
  err_row_count:    u16,                     // |ε| implicitly quantified error row vars (left-to-right order)
  eff_row_count:    u16,                     // |ρ| implicitly quantified effect row vars (left-to-right order)
  type_params:      [GfiTypeParam; type_param_count],
  params:           [GfiParam],              // each param carries GfiTypeRef (may contain FnType)
  ret_type:         GfiTypeRef,
  ret_err_union:    GfiErrUnion,             // sorted canonical ACI atoms + sorted De Bruijn err row indices
  ret_eff_row:      GfiEffRow,               // sorted concrete labels + optional single De Bruijn eff row index
}
```

#### New Type/Row Wire Tags (Inside Existing Section `0x0001`, Zero Header Change)

| Tag Byte | Name | Payload Layout | Semantic Meaning |
| :---: | :--- | :--- | :--- |
| `0x41` | `TAG_ACI_ERR_UNION` *(existing, Doc 48)* | `u16(atom_count) \|\| [CanonTag(a_i)] \|\| u16(var_count) \|\| [u16(err_idx_j)]` | Canonical sorted concrete error atoms + strictly ascending unique De Bruijn error-row binder indices `0 .. err_row_count - 1`. Empty (`0, 0`) = infallible `! ∅`. |
| `0x42` | `TAG_ERR_ROW_VAR` | `u16(err_binder_idx)` | Reference to the $j$-th implicitly quantified error row variable (`..E`). |
| `0x43` | `TAG_EFF_ROW_CLOSED` | `u16(label_count) \|\| [CanonEffectLabel]` | Closed Leijen effect row (`<>` when `label_count == 0`). Distinct labels sorted by `CanonTag`; duplicate LIFO labels preserve multiplicity order. |
| `0x44` | `TAG_EFF_ROW_OPEN` | `u16(label_count) \|\| [CanonEffectLabel] \|\| u16(eff_binder_idx)` | Open Leijen effect row `<L_1, ..., L_k \| ..ρ_j>` referencing the $j$-th implicitly quantified effect row variable (`..Eff`). |
| `0x45` | `TAG_FN_TYPE` | `u8(arity) \|\| [GfiTypeRef] \|\| GfiTypeRef(ret) \|\| GfiErrUnion \|\| GfiEffRow` | First-class function type `fn(T1, ..., Tn) -> R ! E with Eff`. Pure `fn(A) -> B` encodes `GfiErrUnion(0, 0)` + `TAG_EFF_ROW_CLOSED(0)`. |

### 5.2 Alpha-Equivalence & Salsa 2022 Early-Cutoff Theorem

**Theorem 5.1 (Alpha-Invariant `type_effect_hash`):**  
Consider two versions of `std.coll.map`:
- **v1:** `export fn map<A, B>(xs: Vec<A>, f: fn(A) -> B ! ..E with ..Eff) -> Vec<B> ! ..E with ..Eff`
- **v2:** `export fn map<T, U>(xs: Vec<T>, f: fn(T) -> U ! ..Err with ..Fx) -> Vec<U> ! ..Err with ..Fx`

Because `GfiFnSig` erases all source type-parameter and row-variable names into canonical left-to-right De Bruijn indices (`type_param 0, 1`, `err_row 0`, `eff_row 0`), **both** versions serialize to the **exact same byte sequence** in Section `0x0001 TYPE_EFFECT_TABLE`:
- `type_param_count = 2`, `err_row_count = 1`, `eff_row_count = 1`
- `params[1] = TAG_FN_TYPE(1, [TyVar(0)], TyVar(1), ACI(atoms=[], vars=[0]), EFF_OPEN(labels=[], tail=0))`
- `ret_type = Vec<TyVar(1)>`, `ret_err_union = ACI(atoms=[], vars=[0])`, `ret_eff_row = EFF_OPEN(labels=[], tail=0)`.

Therefore:
1. **`type_effect_hash` (SHA-256 `GIFT:IFACE:TYPE_EFFECT:V2\0`) is bit-for-bit identical** across alpha-renamings of `..E`/`..Eff`.
2. **Salsa 2022 Early Cutoff triggers with 0 downstream package recompilations** and 0 Wall 2 re-verifications.
3. **Section `0x0006 LLM_CONTEXT_STUB`** emits the canonical human/AI-readable signature (`export fn map<A, B>(xs: Vec<A>, f: fn(A) -> B ! ..E with ..Eff) -> Vec<B> ! ..E with ..Eff`) using deterministic normalized names (`E`, `Eff`, or `E1`/`E2` when multiple) so LLM KV-caches remain 100% stable across body edits.

---

## 6. Zero-Cost Monomorphization (`P3.5`), Defunctionalization & `Rust-0` Lowering (`P4`/`P7`)

Gift v1.0 obeys the **Zero-Cost Abstraction Law**: writing `xs |> map(x => x + 1)` or `xs |> map(id => Db.get(id)?)?` MUST compile to the **exact same machine code** as a hand-written `for` loop — with **zero** `Box<dyn Fn>`, **zero** vtable dispatch, **zero** `Result` wrapping when `..E = ∅`, and **zero** evidence arguments when `..Eff = <>`.

### 6.1 Extended Canonical `MonoKey` in `P3.5` (Doc 49 §1.1)

When `P3.5` monomorphizes a polymorphic HOF call `h<T_args>(..., closure_k)` at a call site with solved instantiations `err_inst: CanonErrSet` and `eff_inst: CanonEffRow`, it constructs the deterministic, span-free `MonoKey`:

```text
struct MonoKey {
  def:             CanonicalPath,          // e.g., "std::coll::map"
  type_args:       Vec<ErasedMonoType>,    // post Qty/Str/Phantom/ZST erasure
  const_args:      Vec<ErasedConstVal>,    // e.g., N for BoundedVec<T, N>
  err_inst:        CanonErrUnionHash,      // 0x00..00 if err_inst == ∅ (infallible!)
  eff_inst:        EvidenceShapeHash,      // 0x00..00 if eff_inst == <> (pure!)
  closure_shapes:  Vec<ClosureDefuncId>,   // canonical BLAKE3 hash of defunctionalized closure body + capture layout
  zone:            EffectiveZone,          // ZoneA | ZoneBC
  cps_mode:        CpsMode,                // Sync | PersistedCps(WorkflowId)
  mem_contract:    MemContractTag,         // Default | InPlace | NoAlloc
}
```
- **Mangled Symbol Digest (`HC-03`):** `BLAKE3("GIFT:MONO:V1\0" || canonical_encode(MonoKey))` → `__gift_m_<blake3_8>` (strictly outside Wall 2).

### 6.2 Three-Tier Zero-Cost Specialization Matrix

| Instantiation Profile | Solved `..E` & `..Eff` | `P3.5` Specialization & Closure Defunctionalization | Emitted `Rust-0` (`P7`, `#![forbid(unsafe_code)]`) | Runtime Overhead vs. Hand-Written Loop |
| :--- | :--- | :--- | :--- | :---: |
| **Tier 1: Pure Infallible** (`xs \|> map(x => x + 1)`) | `..E = ∅`<br>`..Eff = <>` | **Complete error & evidence erasure:** `Result` wrapper is omitted; evidence parameter is omitted; closure body `x + 1` is inlined directly into the monomorphized loop. | `let mut out = Vec::with_capacity(xs.len()); for x in xs.iter() { out.push(x + 1); } out` | **0 ns / 0 B** (100% identical to hand-written loop) |
| **Tier 2: Fallible + Sync Effects** (`ids \|> map(id => Db.get(id)?)?`) | `..E = {DbErr}`<br>`..Eff = <Db>` | **Direct static evidence passing + `?` short-circuit:** `Db` handler passed as `&mut DbEv` (zero vtable); closure inlined; `?` lowers to labeled-block early `return Err(e)`. | `let mut out = Vec::with_capacity(ids.len()); for id in ids.iter() { let __v = db_get(__ev_db, *id)?; out.push(__v); } Ok(out)` | **0 B closure alloc / 0 indirect calls** |
| **Tier 3: `PersistedCps` Workflow Effects** (`ids \|> map(id => Workflow.step(id)?)?`) | `..E = {StepErr}`<br>`..Eff = <Workflow>` (`CpsMode::PersistedCps`) | **`P3.5` inlines `map` into the caller's CFG BEFORE `P4` CPS splitting:** `P4` splits the inlined loop into a flat resumable `GSP2` state machine storing `(idx: usize, out: Vec<B>)` in the `GSP2` frame and enforcing `TS-CPS-2` (`StaleView` decay). | Flat `loop { match __state { ... } }` state machine with `CpsTenantHeader` MAC verification on resume (Doc 58). | **Zero closure capture across yield; 100% `GSP2` resumable** |

### 6.3 Anti-Bloat Deduplication & Bounded Instantiation (Law 9)

To prevent combinatorial monomorphization bloat on 1M-LOC monorepos:
1. **Capture-Free Closure Canonicalization:** Two closures with alpha-equivalent IR (e.g., `x => x.id` and `u => u.id` on the same `User` struct) hash to the **exact same `ClosureDefuncId`**, sharing one monomorphized instance.
2. **Inline-First for Small `std.coll` Combinators:** All 7 `std.coll` combinators (`map`, `filter`, `fold`, `find`, `any`, `all`, `flat_map` and `bvec_*`) are marked compiler-inlineable in `P3.5` when the loop body is $\le$ `[limits.mono].inline_hof_ir_ops` (Class 2 `gift.toml`, default `64` CIR ops), eliminating even the wrapper function symbol!
3. **Depth & Bloat Guards (Class 2 `gift.toml`):** Controlled exclusively via `gift.toml [limits.mono]` (`max_mono_depth = 32`, `warn_mono_instances_per_fn = 64` emitting `W-CODEGEN-MONO-BLOAT`), never hardcoded magic numbers.

---

## 7. Zone A `BoundedFold` Purity Enforcement & Wall 2 (`+0 LOC` TCB) Proof

A critical risk of adding effect/error polymorphism to higher-order combinators is accidentally allowing Zone B/C effects (`Db`, `Http`, `Alloc`, `PersistedCps`) to leak into Zone A (`core_m0`) or into `RelPlan` Backend 4 (`BoundedFold`). Lock A1 prevents this via **two airtight, complementary static walls**:

### 7.1 Layer 1: Type-Level Strict Purity for `RelPlan` / `BoundedFold` / `spec` / `const fn` (`P1.2` + `P3.5`)

- `RelPlan` combinators (`std.db`, `std.analytics`, `std.search`, and Zone A `BoundedFold` backend in Doc 59) declare strictly pure callbacks `fn(Row) -> Bool`, `fn(Row) -> Out`, `fn(Acc, Row) -> Acc` (no `! ..E`, no `with ..Eff`).
- By **`[EXPLICIT-PURE-DEFAULT]`**, `P1.2` unifies the callback against `! ∅ with <>` **before `P3.5` quotation even runs**.
- Any effectful or fallible lambda passed into a `RelPlan` or `BoundedFold` query pipeline is rejected immediately at `P1.2` with `E-REL-IMPURE-LAMBDA` / `E-EFF-PURE-CALLBACK-REQUIRED`.
- `P3.5`'s `quote_lambda(hir_fn, row_schema, env)` therefore receives a **100% pure, infallible, total HIR lambda** guaranteed to lower cleanly into closed `RelExpr` and then into Backend 4's zero-alloc, stack-bounded `M0-ANF` `BoundedFold` loop.

### 7.2 Layer 2: Instantiated Zone-A Isolation for `std.coll.bvec_*` (`P2.0`)

Inside a Zone A function (`core_m0`) or `design` `on` transition, developers can freely use `bvec_map`, `bvec_filter`, `bvec_fold`, `bvec_find`, `bvec_any`, `bvec_all`, and `bvec_flat_map` with both pure lambdas (`bvec_map(xs, x => x * 2)`) and Zone-A-safe fallible lambdas (`bvec_map(xs, x => x +? 1)?` raising `! Overflow`):

$$\frac{
  \begin{aligned}
  &\text{Zone}(\text{caller}) = Z_A \\
  &h \text{ instantiated with } (\text{err\_inst}, \text{eff\_inst}) \\
  &\forall L \in \text{Labels}(\text{eff\_inst}).\; \text{Zone}(L) = Z_A \;\land\; \text{IsNonCps}(L) \\
  &\forall E \in \text{Atoms}(\text{err\_inst}).\; \text{IsCoreM0ValueType}(E)
  \end{aligned}
}{
  \text{ZoneA\_HOF\_OK}(\text{caller}, h, \text{err\_inst}, \text{eff\_inst})
} \quad \textsc{[ZoneA-Inst-Check]}$$

- If `eff_inst` contains **any** Zone B or Zone C effect (`Db`, `Http`, `Clock`, `Alloc`, `PersistedCps`, `Random`, `extern effect`), `P2.0` rejects the call with **`E-EFF-ZONE-A-VIOLATION`** pointing directly at the offending effect call inside the lambda.
- If `err_inst` contains a heap-allocated Zone B/C error type (e.g., `Text`-bearing `HttpErr`), `P2.0` rejects it with `E-EFF-ZONE-A-VIOLATION` (`core_m0` requires zero-`alloc` `Copy`/bounded error payloads).

### 7.3 Formal Wall 2 TCB Soundness Theorem (`+0 LOC`, `{syn, sha2}`)

**Theorem 7.1 (Zero Wall-2 TCB Impact):**  
Let $P$ be any Zone A Gift v1.0 program using implicitly row-polymorphic `std.coll.bvec_*` combinators, 1-level `_` placeholders, or Pratt `x => expr` closures.
1. `P1.2` resolves all implicit `..E` and `..Eff` variables to concrete Zone A error sets and Zone A `!CPS` effect rows (`[ZoneA-Inst-Check]`).
2. `P3.5` monomorphizes every `bvec_*` call, erases `..E` (to concrete `core_m0` `Result`/24B `CoreErr` or direct value when `∅`), erases `..Eff` (to ZST coherent handles or empty), and **defunctionalizes/inlines** every closure into a flat, statically bounded `for i in 0..xs.len` (`BoundedFold`) loop in `M0-ANF`.
3. By the time `P6` (`gift-verify`) generates `GFC1 v2` certificates and Wall 2 (`gift-verifier`, `{syn, sha2}`) audits `core_m0`, **zero row variables, zero higher-order function pointers, and zero closures exist in `M0-ANF` or emitted `Rust-0`**.
4. Therefore, Wall 2's existing bounded-loop, stack-bound ($\le 16\text{ KiB}$), zero-`alloc`, zero-`unsafe` verification kernels audit the resulting `M0-ANF` directly with **`+0 LOC` and `+0 crates`** added to Wall 2! $\blacksquare$

---

## 8. Diagnostic Catalog Delta, `gift.toml` Limits & `ADR-083`

### 8.1 Orthogonal Diagnostic Additions (Extending Doc 44 Constitution v2)

| Code | Pass | Trigger Condition | `MachineApplicable` Fix / Blame Span |
| :--- | :---: | :--- | :--- |
| **`E-EFF-UNBOUND-OUTPUT-ROW`** | `P1.2` | Implicit `..E` or `..Eff` appears only in return/`with` clause, never in a callback parameter (`[WF-ROW-1]`). | Blames the output `..E`/`..Eff`; suggests removing it or adding a polymorphic callback parameter. |
| **`E-EFF-MULTI-TAIL-ROW`** | `P1.2` | Single `EffectRow` contains two or more `..UpperIdent` tail variables (`[WF-ROW-2]`). | Blames second `..Eff2`; suggests unifying both callbacks on a single shared `..Eff`. |
| **`E-EFF-ROWVAR-SHADOWS-DECL`** | `P1.0` | `with ..Eff` uses an `UpperIdent` that matches an in-scope `effect` declaration (`[WF-ROW-3]`). | Suggests `with Db + ..Eff` if the concrete effect was intended, or renaming the row variable. |
| **`E-EFF-ROWVAR-KIND-MISMATCH`** | `P1.2` | Same `UpperIdent` used across two distinct kinds (`<X>`, `! ..X`, `with ..X`) (`[WF-ROW-5]`). | Blames second occurrence; suggests distinct names (`T`, `E`, `Eff`). |
| **`E-EFF-PURE-CALLBACK-REQUIRED`** | `P1.2` | Effectful or `?`/`fail`-bearing closure passed where a strictly pure `fn(A) -> B` is required (`[EXPLICIT-PURE-DEFAULT]`). | Blames the exact effect call or `?` inside the closure; notes pure callback requirement. |
| **`E-EFF-RANK2-ROW-UNSUPPORTED`** | `P1.2` | Attempt to require an implicitly polymorphic Rank-2 callback parameter (`[WF-ROW-6]`). | Suggests defining an explicit `effect` interface or hoisting the HOF call. |
| **`E-MVS-LINEAR-IN-MULTISHOT-CLOSURE`** | `P4.1` | Closure passed to a multi-shot HOF (`map`, `filter`, `fold`, etc.) consumes a linear resource (`OneShotLease`, `StaleView.reenter`). | Blames the consuming expression inside the closure; explains multi-shot ($0..N$) invocation. |
| **`W-EFF-CONCRETE-SPREAD-IN-HOF`** | `P1.2` | Identical concrete sum-type spread `..SubErr` appears in both callback and return with no polymorphic row var (`[WF-ROW-4]`). | Informational lint clarifying that `SubErr` resolved to a concrete type, not a row variable. |

### 8.2 Configurable Bounds (`gift.toml` — Zero Magic Numbers, Law 9)

```toml
[limits.mono]
# Class 2 configurable bounds (never hardcoded in compiler source)
max_mono_depth             = 32   # Guard against polymorphic recursion (P3.5)
inline_hof_ir_ops          = 64   # Max CIR ops to inline monomorphized HOF loop directly at call site
warn_mono_instances_per_fn = 64   # Threshold for W-CODEGEN-MONO-BLOAT
```

### 8.3 Architectural Decision Record: `ADR-083`

- **ID:** `ADR-083` (Milestone 39)
- **Title:** Implicit Row-Polymorphic Higher-Order Signatures, Explicit-Pure Callback Default, and Zero-Cost Closure Defunctionalization
- **Status:** **Locked (v1.0 Irreversible)**
- **Decision:** Adopt implicit outermost universal quantification (`[IMPLICIT-ROW-QUANT]`) for unbound `..E` (ACI error row) and `..Eff` (Leijen effect row) variables in `fn`/`effect` signatures, paired with an **explicit-pure default** (`fn(A) -> B` = `! ∅ with <>`), unified Law 7 `UpperIdent` syntax (`EffectAtom ::= ".." UpperIdent`), `[DESUGAR-PIPE-TRY]`, De Bruijn alpha-canonical `GFI1 v2` encoding, and `P3.5` zero-cost defunctionalization/inlining.
- **Rejected Alternatives & Permanent Rationale:**
  1. **Explicit `<A, B, ..E, ..Eff>` in angle brackets (Koka/Effekt style):** Rejected — pollutes every stdlib and user HOF signature with 2 extra boilerplate type parameters and degrades hover/LSP/LLM readability without adding any expressiveness over `[IMPLICIT-ROW-QUANT]`.
  2. **Implicitly opening bare `fn(A) -> B` into `fn(A) -> B ! .._e with .._eff`:** Rejected — destroys local readability (action-at-a-distance depending on enclosing `with`), breaks pure-by-construction `RelPlan` / `const fn` / `spec` signatures, and would force adding a `pure` keyword (violating Law 6).
  3. **Duplicating combinators (`map` vs `try_map` vs `effect_map`, Rust style):** Rejected — causes 4× API surface explosion across `std.coll` and reintroduces function coloring.
  4. **Untyped effects/exceptions (OCaml 5 style):** Rejected — destroys Zone A purity enforcement, `RelPlan` quotation safety, explicit `?` failure auditing, and Wall 2 soundness.
  5. **`@poly_eff` / `@pure` attributes:** Rejected — permanently banned by Law 4 (`TokenKind::At` deleted).

---

## 9. Permanent 25-Point Supreme Audit Constitution Compliance

| Law | Compliance Verification for Lock A1 (`Doc 64`) | Status |
| :---: | :--- | :---: |
| **1** | **Zero-Fear-of-Backend-Complexity:** Pushes row unification, De Bruijn `GFI1 v2` canonicalization, and `P3.5` defunctionalization into the compiler so callers write zero annotations. | **PASS** |
| **2** | **Pure Design First:** Pure design specification only; zero Rust implementation written. | **PASS** |
| **3** | **Full Knowledge Preservation:** `ADR-083` records all 5 rejected alternatives and formal rationales. | **PASS** |
| **4** | **Zero-`@` Surface Law:** `+0` `@` attributes (`E-LEX-NO-AT`). | **PASS** |
| **5** | **7 Irreducible Constructs:** Zero new top-level constructs; works natively inside `fn`, `effect`, `spec`, `design`. | **PASS** |
| **6** | **30 Global Reserved Words Freeze:** `+0` global keywords (reuses `fn`, `with`, `!`, `..`). | **PASS** |
| **7** | **Lexer-Enforced Naming Constitution:** Fixes `EffectAtom` to `UpperIdent` (`..E`, `..Eff`), 100% aligned with `LowerIdent` values/fns. | **PASS** |
| **8** | **Zero-Turbofish & Clean Operators:** Full synergy with `|>`, `x => expr`, `_`, `?`, `-> T ! E`. | **PASS** |
| **9** | **Zero Arbitrary Magic Numbers:** All mono/inline thresholds live in Class 2 `gift.toml [limits.mono]`. | **PASS** |
| **10–11** | **Anti-NIH & Honest Impossibilities:** Preserves decidable Rank-1 HM inference (`[WF-ROW-6]`) and reuses Remy/Leijen + ACI solvers. | **PASS** |
| **12** | **Dual-Wall & Wall 2 `{syn, sha2}` Hygiene:** **`+0 LOC` / `+0 crates`** in Wall 2 (Theorem 7.1). | **PASS** |
| **13** | **Strict Evidence Lattice:** `spec` properties quantify over strictly pure `fn(A) -> B`; zero proof laundering. | **PASS** |
| **14** | **3-Zone Isolation:** `[ZoneA-Inst-Check]` (`P2.0`) blocks any Zone B/C effect inside `bvec_*` (`E-EFF-ZONE-A-VIOLATION`). | **PASS** |
| **15** | **MVS-2A Zero-Lifetime Ergonomics:** Non-escaping closures borrow outer `var` sequentially with 0 lifetimes and 0 heap allocation; `E-MVS-PARALLEL-VAR-RACE` & `E-MVS-LINEAR-IN-MULTISHOT-CLOSURE` guard concurrency/linearity. | **PASS** |
| **16** | **Typestate & CPS Soundness:** `P3.5` inlines `PersistedCps` HOF loops before `P4` splitting, preserving `TS-CPS-1..3` (`StaleView` decay). | **PASS** |
| **17** | **Unified `\|>` Zero-String Querying:** `[EXPLICIT-PURE-DEFAULT]` keeps `RelPlan` lambdas 100% pure across all 4 backends (Postgres, DuckDB, Tantivy, Zone A `BoundedFold`). | **PASS** |
| **18–21** | **Multi-Tenant, 4-Way Recovery, Financial Exactness, Rolling Evolution:** `Tenant` flows implicitly into closures via `..Eff`; `Ok ⊑ Fail ⊑ Cancel ⊑ Halt` short-circuits cleanly; `Decimal` `+?` works seamlessly in `bvec_map`. | **PASS** |
| **22** | **Zero-RCE & Air-Gapped Comptime:** `const fn` enforces pure `fn(A) -> B` in `P3.75`. | **PASS** |
| **23** | **Human-AI Co-Authoring & Diagnostics:** 8 orthogonal `gift.diag.v1` codes + alpha-stable `0x0006 LLM_CONTEXT_STUB`. | **PASS** |
| **24–25** | **Shared Cache & Zero-Drift SSOT:** Reconciles `std.col` → `std.coll`, `EffectAtom` `UpperIdent`, `GFI1 v2` tags `0x41`–`0x45`, and `APPENDIX_A` EBNF with zero drift. | **PASS** |
