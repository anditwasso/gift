# 75. Gift v1.0 Irreversible Lock A11: First-Class Bottom Type `Never`, Control-Flow Totality & Nested-Loop Exit Ergonomics

> **Milestone:** 40 (v1.0 Irreversible Architectural Locks — Pure Design Only, Zero Rust Implementation)  
> **Problem Solved:** **v1.0 Irreversible Class A11** — First-Class Bottom Type `Never` ($\bot$), Diverging Control-Flow Expressions, Exact CFG Reachability & Exhaustive-Return Analysis (`W-SYN-UNREACHABLE` / `E-TYP-MISSING-RETURN`), and Sigil-Free Nested-Loop Exit Ergonomics  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Supersedes / Tightens:**  
> - `APPENDIX_A_FROZEN_EBNF.ebnf` & `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (promotes `return`/`break`/`continue` to diverging expressions in `UnaryExpr`; adds LL(2)-disjoint `LoopLabel ::= LowerIdent ":"` on `ForExpr`/`WhileExpr`/`BreakExpr`/`ContinueExpr`)  
> - `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (§1.2 `[S-BOT]`, diverging control-flow rules, `while true` totality)  
> - `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (`W-SYN-UNREACHABLE`, `E-TYP-MISSING-RETURN`, and loop-label / control-barrier diagnostics)  
> - `46_FULL_STACK_IR_ARCHITECTURE_HIR_CIR_MEMIR_M0ANF.md` (`HirExpr::Loop`/`Break`/`Continue` → `CirBody` → Zone A `M0-ANF` `BoundedFold` lowering)  
> - `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md` (`Never` `0 B` uninhabited ABI, infinite niche, `core::convert::Infallible` lowering)  
> - `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md` (bidirectional `Never` checking/synthesis and zero-fallback HM inference lock)  
> - `68_V1_LOCK_STD_PRELUDE_MAIN_ENTRYPOINT_AND_REEXPORTS.md` (adds `Never` as Category A binding #21 in `std.prelude`: 31 → 32 runtime symbols)  
> - `69_V1_LOCK_VARIANCE_SUBTYPING_AND_EXISTENTIAL_SOUNDNESS.md` (`Never <: T` bottom element interaction with `var` invariance and ACI error unions)  
> **Surface & TCB Cost:** **+0 Global Keywords** (frozen at 30) · **+0 Contextual Keywords** · **+0 `@` Attributes** · **+0 Sigils** (zero `'label:`) · **+0 LOC Wall 2 (`gift-verifier`) TCB**

---

## 0. Executive Verdict: Why Class A11 Is a v1.0 Irreversible Lock

The bottom type `Never`, control-flow divergence typing, and nested-loop exit syntax cannot be bolted onto a statically typed, expression-oriented language after v1.0 without inflicting multi-year ecosystem breakage:

1. **The Rust `never_type_fallback` Historical Lesson:** Rust shipped v1.0 without stabilizing `!` as a first-class type, causing unconstrained diverging type variables (`let x = return;`) to silently default to `()` instead of `!`. Stabilizing `!` later required 8+ years of crater runs and edition-gated breakage. Locking `Never` as a first-class uninhabited type with deterministic HM resolution (`Never`, never `Unit`) on Day 1 of Gift v1.0 eliminates this hazard permanently.
2. **Three Exact M36–M39 SSOT Gaps Caught & Closed by A11:**
   - **Gap 1 (M36 EBNF `APPENDIX_A` L193–205):** `ReturnStmt`, `BreakStmt`, and `ContinueStmt` were placed strictly inside `Stmt`, not `Expr`. Under M36 EBNF, `let x = match res { .Ok(v) => v, .Err(e) => return e }` and `let u = find_user(id) ?? return .NotFound` were **illegal syntax** because `MatchArm` and `CoalesceExpr` require `Expr`! A11 promotes `return`, `break`, and `continue` to first-class diverging expressions alongside `fail`.
   - **Gap 2 (M39 Prelude `68_` §1.2):** `std.prelude` listed 20 Category A types (`Bool`..`Overflow`) and omitted `Never`, blocking zero-import `fn serve() -> Never with Net`. A11 adds `Never` (`std.core::TypeNS::Never`) as Category A binding #21 (`31 -> 32` runtime prelude symbols).
   - **Gap 3 (M37 IR `46_` L179–181 vs. M36 EBNF):** `HIR` (`Loop(Option<Label>, HirExpr)`, `Break(Option<Label>, Option<HirExpr>)`, `Continue(Option<Label>)`) and `CirBody` (`Break(LabelId, CirExpr)`, `Continue(LabelId)`) **already** modeled labeled loops, yet surface syntax had no sigil-free label grammar. A11 locks the unique LL(2)-disjoint, zero-sigil, zero-keyword contextual label syntax (`for outer: i in ...`, `break outer: val`, `continue outer:`) that lowers 1-to-1 into the existing IR.

---

## 1. First-Class Bottom Type `Never` ($\bot$)

### 1.1 Algebraic Definition, Uninhabitedness & Subtyping Lattice

In `std.core` (and re-exported automatically in $\Gamma_{\text{std\_prelude}}$ Category A #21), `Never` is defined as the **canonical empty sum type** (0 variants):

```gift
export type Never = |
```

*(Note: `APPENDIX_A_FROZEN_EBNF.ebnf` L52 already defines `TypeBody ::= "|" ( SumArm ( "|" SumArm )* )?`, so `type Never = |` parses with **zero** grammar extensions.)*

#### Formal Semantic & Algebraic Laws

1. **Uninhabitedness ($\llbracket \text{Never} \rrbracket = \emptyset$):** There is no value constructor and no terminating closed expression $v$ such that $\emptyset \vdash v : \text{Never}$. Any expression of static type `Never` is **guaranteed never to complete normally** — it must transfer control via `return`, `break`, `continue`, `fail`, infinite non-breaking `while true`, or `Halt`/`Cancel`.
2. **Ex Falso Quodlibet (`[S-BOT]`):** `Never` is the unique bottom element $\bot$ of Gift's subtyping preorder (`39_` §1.2, `69_` §2):
   $$\frac{}{\Phi; \Sigma \vdash \text{Never} <: \tau} \quad \text{[S-BOT]}$$
   for **every** well-formed type $\tau$ (including primitives, records, sums, `Design<S>`, `Money<C>`, `Secret<T>`, `Untrusted<T>`, `StaleView<T>`, and function types).
3. **Algebraic Identities:**
   - **Sum / ACI Error-Union Identity:** $\tau \mid \text{Never} \cong \tau$. In Gift's ACI error-union semilattice (`39_` §1.2, `56_` §2.2), $\text{atoms}_\Phi(\text{Never}) = \emptyset$, so `! E | Never ≡ ! E`, and omitting `! E` on a signature is exact syntactic sugar for `! Never` (infallible).
   - **Product Annihilation:** Any tuple `(T, Never)` or record `{ a: T, b: Never }` is uninhabited ($\llbracket \tau \rrbracket = \emptyset$). Maranget exhaustiveness (`P1.0`) recognizes uninhabited product fields, so matching on a sum variant whose payload contains `Never` does not require an arm for that variant.
   - **Option Collapse:** `Option<Never>` (`Never?`) has cardinality $0 + 1 = 1$ (only `None` is inhabited). Its ABI size is `0 B` via infinite niche elimination (`50_` §1).
4. **Interaction with `var` Strict Invariance (Doc 69 Alignment):**
   - **Initialization (`var x: T = return e`):** Legal via `[S-BOT]` value coercion (`Never <: T`) at initialization; any statement following it triggers `W-SYN-UNREACHABLE`.
   - **Mutable Place Passing (`fn f(var x: Int)`):** Passing a hypothetical `var n: Never` to `f(var n)` is **rejected** by `E-TYP-VAR-INVARIANCE` (Doc 69 Hole 1) because `var` places require exact equivalence $\tau_1 \equiv \tau_2$, not $\tau_1 <: \tau_2$.
   - **Uninhabited `var` Reassignment:** Inside unreachable code where `n: Never` is in scope, `n` can be coerced to any value `T` by `[S-BOT]`, preserving type soundness vacuously because no runtime trace can reach that program point.
5. **Coherent Handles on `Never` (`std.core`):**
   - `Never` has built-in `coherent handle` implementations for `Eq<Never>`, `Ord<Never>`, `Hash<Never>`, `Display<Never>`, `ObsSafe<Never>`, and `Codec<Never>` (where `encode(x: Never)` is vacuous `match x {}` and `decode` always returns `fail CodecErr.Uninhabited`).
   - `Default<Never>` is **permanently omitted** (implementing `default() -> Never` without diverging would violate uninhabitedness).

---

### 1.2 Formal Typing Rules for All 6 Diverging Forms

Extend the bidirectional typing judgment (`39_` §1.3) with the active lexical loop-label environment $\mathcal{L} : \text{Map}\langle \text{Option}\langle\text{Label}\rangle, (\text{LoopKind}, \tau_{\text{break}}, \text{BreaksSet})\rangle$ and enclosing function return type $\tau_{\text{ret}}$:

$$\Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z e : \tau \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'$$

#### Rule 1 — `return [e]` (`[T-RET]`)
$$\frac{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z e \Leftarrow (\tau_{\text{ret}}, \mathcal{E}, \varepsilon, Z) \dashv \Gamma'
}{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z \texttt{return } e : \text{Never} \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'
} \quad \text{[T-RET]}$$
*(Bare `return` desugars identically to `return ()`, requiring $\text{Unit} <: \tau_{\text{ret}}$. Inside a lambda `x => ...`, $\tau_{\text{ret}}$ is bound to the **lambda's** return type, never an outer `fn`.)*

#### Rule 2 — `break [lbl:] [e]` (`[T-BREAK]`)
$$\frac{
  \ell = \text{resolve\_loop}(\mathcal{L}, \text{lbl}) \quad
  (\text{kind}_\ell, \tau_\ell) = \mathcal{L}(\ell) \quad
  \text{valid\_break\_val}(\text{kind}_\ell, e) \quad
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z e \Leftarrow (\tau_\ell, \mathcal{E}, \varepsilon, Z) \dashv \Gamma'
}{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z \texttt{break } [\text{lbl}\texttt{:}]\; e : \text{Never} \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'
} \quad \text{[T-BREAK]}$$
- Bare `break` / `break lbl:` desugars to `break [lbl:] ()`.
- **`valid_break_val(kind, e)` Constraint (Consistent with Doc 44 #31):**
  - If `kind == WhileTrue`: any payload expression $e$ of type $\tau_\ell$ is valid.
  - If `kind ∈ {WhileCond, For}`: only bare `break [lbl:]` (implicit `Unit`) is valid. Supplying an explicit non-`Unit` payload expression $e$ emits **`E-TYP-BREAK-VAL-IN-COND-WHILE`** (`P1.0`, `MachineApplicable`), because conditional `while cond` and bounded `for` loops may complete normally without executing `break` and therefore always have type `Unit`.
- If `lbl` is omitted and $\mathcal{L} = \emptyset$, emit **`E-TYP-BREAK-OUTSIDE-LOOP`**.
- If `lbl` is present and $\text{lbl} \notin \text{dom}(\mathcal{L})$, emit **`E-TYP-UNKNOWN-LABEL`**.

#### Rule 3 — `continue [lbl:]` (`[T-CONT]`)
$$\frac{
  \ell = \text{resolve\_loop}(\mathcal{L}, \text{lbl})
}{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z \texttt{continue } [\text{lbl}\texttt{:}] : \text{Never} \;!\; \text{Never} \mid \langle\rangle \dashv \Gamma
} \quad \text{[T-CONT]}$$

#### Rule 4 — `fail e` (`[T-FAIL]`)
$$\frac{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z e : \tau_{\text{err}} \;!\; \mathcal{E}_1 \mid \varepsilon \dashv \Gamma'
}{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z \texttt{fail } e : \text{Never} \;!\; \text{nf}(\mathcal{E}_1 \mid \tau_{\text{err}}) \mid \varepsilon \dashv \Gamma'
} \quad \text{[T-FAIL]}$$
*(Unchanged from `39_` §1.3; `fail e` already synthesizes `Never` and merges $\tau_{\text{err}}$ into the ACI error channel.)*

#### Rule 5 — `while [lbl:] true { body }` (`[T-WHILE-TRUE-DIV]` & `[T-WHILE-TRUE-VAL]`)
Let $B_{\text{reach}}(\ell)$ be the set of **CFG-reachable** `break` expressions targeting loop $\ell$ (including unlabeled `break` directly inside $\ell$ and labeled `break lbl:` inside any nested loop within $\ell$).

$$\frac{
  \mathcal{L}' = \mathcal{L}[\ell \mapsto (\text{WhileTrue}, \alpha_\ell)] \quad
  \Gamma; \Sigma; \Phi; \mathcal{L}'; \tau_{\text{ret}} \vdash_Z \text{body} \Leftarrow (\text{Unit}, \mathcal{E}, \varepsilon, Z) \quad
  B_{\text{reach}}(\ell) = \emptyset
}{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z \texttt{while } [\text{lbl}\texttt{:}]\; \texttt{true } \{ \text{body} \} : \text{Never} \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma
} \quad \text{[T-WHILE-TRUE-DIV]}$$

$$\frac{
  \mathcal{L}' = \mathcal{L}[\ell \mapsto (\text{WhileTrue}, \tau_\ell)] \quad
  \Gamma; \Sigma; \Phi; \mathcal{L}'; \tau_{\text{ret}} \vdash_Z \text{body} \Leftarrow (\text{Unit}, \mathcal{E}, \varepsilon, Z) \quad
  B_{\text{reach}}(\ell) \neq \emptyset
}{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z \texttt{while } [\text{lbl}\texttt{:}]\; \texttt{true } \{ \text{body} \} : \tau_\ell \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma
} \quad \text{[T-WHILE-TRUE-VAL]}$$

- **Phase-Independence Lock (Syntactic `true` Only):** `[T-WHILE-TRUE-DIV]` / `[T-WHILE-TRUE-VAL]` triggers **strictly** when the loop condition is the syntactic boolean literal `true` (not a `const let` or arbitrary boolean expression like `1 == 1`). This keeps `P1.0` typing and CFG reachability 100% independent of `P3.75` const evaluation (zero phase-ordering cycle).
- **Zone A Totality Preservation (Law 14):** In Zone A `core_m0`, unbounded `while true` remains rejected by `P3.0`/`P4` (`E-EFF-ZONE-A-VIOLATION` / Zone A termination check), because every `core_m0` step function must terminate in finite fuel $\mathrm{WCF}_{\text{upper}}$. In Zone B/C, `while true` is first-class and idiomatic for event loops, servers, and retry loops, with cooperative cancellation checked at every loop back-edge (`51_` §1.3).

#### Rule 6 — Exhaustive `match` Over `Never` (`[T-MATCH-NEVER]`)
$$\frac{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z e_0 : \text{Never} \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'
}{
  \Gamma; \Sigma; \Phi; \mathcal{L}; \tau_{\text{ret}} \vdash_Z \texttt{match } e_0\; \{ \} : \text{Never} \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'
} \quad \text{[T-MATCH-NEVER]}$$
- Because `Never` has $0$ constructors, an empty arm list `{}` forms a **100% exhaustive** Maranget matrix (zero missing witnesses).
- If the user writes any arm `match e_0 { x => ... }` on a scrutinee of type `Never`, `P1.0` still typechecks the arm (for refactoring safety) and emits `W-TYP-UNREACHABLE-ARM` on every arm.

---

### 1.3 Deterministic HM Inference Lock: Zero `never_type_fallback` Hazard

To prevent Rust's 8-year `!` fallback ambiguity from ever existing in Gift:

1. **Checking Mode (`Chk(τ)`):** When checking any expression $e$ of synthesized type `Never` against expected type $\tau$, `[S-BOT]` succeeds immediately with **zero** constraint added to $\tau$.
2. **Join Mode (`if` / `match` / `??`):** Binary type join $\tau_1 \sqcup \tau_2$ obeys the exact bottom identity:
   $$\text{Never} \sqcup \tau = \tau, \qquad \tau \sqcup \text{Never} = \tau, \qquad \text{Never} \sqcup \text{Never} = \text{Never}$$
3. **Unconstrained Metavariable Resolution (`[INF-NEVER-NO-UNIT-FALLBACK]`):** If a fresh unification metavariable $\alpha$ receives lower bound `Never` and **zero** non-`Never` bounds before generalization or block exit (e.g., `let x = return 1`, `let f = () => fail .Boom`), `gift-check` resolves $\alpha := \text{Never}$ deterministically — **never** silently falling back to `Unit`.
   - **Consequence:** `let f = () => fail .Boom` has exact inferred type `fn() -> Never ! Boom`. Passing `f` to any higher-order function expecting `fn() -> T ! Boom` succeeds automatically via covariant return subtyping (`Never <: T`, Doc 69 Table §2.2 #1)!

---

### 1.4 Proof of Seamless Ergonomics (3 Canonical Benchmarks)

#### Benchmark 1: Coalescing Early Failure (`?? fail` / `?? return`)
```gift
fn load_active_user(id: UserId) -> User ! UserErr with Db {
  let user = find_user(id) ?? fail .NotFound
  when user.is_active else fail .Suspended
  user
}
```
- **Typing Derivation:**
  1. `find_user(id)` synthesizes `Option<User>` (`User?`) with effect `Db` and error `Never` (or `DbErr` if fallible).
  2. `CoalesceExpr` (`lhs ?? rhs`) unwraps `Option<T>` (`T = User`) and checks `rhs` against expected type `User` in checking mode (`Chk(User)`).
  3. `fail .NotFound` is parsed as `UnaryExpr` (`"fail" Expr`) on the RHS of `??`. Contextual error type `UserErr` resolves `.NotFound` via dot-shorthand. By `[T-FAIL]`, `fail .NotFound` synthesizes `Never ! UserErr`.
  4. By `[S-BOT]`, `Never <: User` succeeds immediately. The whole `??` expression has exact type `User ! UserErr with Db`, binding `user: User`!
  5. Identically, `let user = find_user(id) ?? return default_user()` and `let user = find_user(id) ?? continue` typecheck with zero ceremony because `return` and `continue` are Tier-2 prefix expressions of type `Never`!

#### Benchmark 2: Diverging `match` Arm (`=> return e` / `=> break`)
```gift
fn unwrap_or_abort(res: ParseOutcome<Order>) -> Order ! ParseErr {
  let x = match res {
    .Ok(v) => v,
    .Err(e) => return fallback_order(e),
  }
  x
}
```
- **Typing Derivation:**
  1. Arm 1 (`.Ok(v) => v`) synthesizes `Order`.
  2. Arm 2 (`.Err(e) => return fallback_order(e)`) parses cleanly as `MatchArm ::= Pat "=>" Expr` because `ReturnExpr` is now a first-class `Expr` in `UnaryExpr`!
  3. `return fallback_order(e)` checks `fallback_order(e) <= Order` (`[T-RET]`) and synthesizes `Never`.
  4. The `match` expression joins the arm types: $\text{Order} \sqcup \text{Never} = \text{Order}$. Thus `x: Order` with zero wrapper types or intermediate `var`s!

#### Benchmark 3: Non-Returning Server Loop (`fn serve() -> Never with Net`)
```gift
use std.net.{Net, TcpListener, NetErr}

export fn serve(listener: TcpListener) -> Never ! NetErr with Net {
  while true {
    let conn = listener.accept()?
    handle_connection(conn)
  }
}
```
- **Typing Derivation:**
  1. `Never` resolves directly from $\Gamma_{\text{std\_prelude}}$ Category A #21 (zero `use std.core.Never` import needed).
  2. `while true { ... }` contains **zero** reachable `break` targeting it ($B_{\text{reach}} = \emptyset$). By `[T-WHILE-TRUE-DIV]`, the `while true` expression has exact type `Never ! NetErr with Net`.
  3. Because the function body's exit status is `Div` and its type is `Never`, exhaustive-return analysis (§2.2) requires **no** trailing expression and **no** bogus `unreachable!()` stub!
  4. **Clean Shutdown Compatibility (Doc 68 §2):** Returning `Never` means `serve` never returns a *normal* value; on `SIGTERM`/`SIGINT`, Root `NurseryScope(0)` injects cooperative `Cancel(CancelReason.ShutdownDrain)` at the `listener.accept()` poll point or `while true` back-edge (`51_` §1.3), unwinding all active `with` scopes and `ScopeLease`s cleanly without contradicting `-> Never`.

---

### 1.5 ABI, Niche Optimization & Zero-`unsafe` Rust-0 Lowering

| Layer | Representation of `Never` | Size / Align / Niche | Wall 2 TCB Cost |
| :--- | :--- | :--- | :---: |
| **Source / `HIR` / `CirBody`** | `PrimTy::Never` (`type Never = \|`) | Uninhabited ($\emptyset$) | — |
| **Zone A `M0-ANF` / `GFC1 v2`** | Empty sort (`false`); dead continuations pruned prior to VC emission | `0 B` / `1 B` / $\infty$ | **`+0 LOC`** |
| **Rust-0 Codegen (`P7`)** | `core::convert::Infallible` (100% stable Rust, zero `#![feature(never_type)]`, `-F unsafe_code`) | `0 B` / `1 B` / $\infty$ (`Option<Infallible>` = `0 B`) | **`+0 LOC`** |
| **`GFVM1` Bytecode VM** | `RegTy::Void`; `match x {}` lowers to `Op::TrapUnreachable` (never reached in well-typed programs) | `0 B` | **`+0 LOC`** |

---

## 2. Dead-Code & Exhaustive-Return Analysis

### 2.1 Exact Structured Control-Flow Reachability Rules (`P1.0`)

Because Gift v1.0 has strictly structured control flow (zero `goto`, zero arbitrary label jumps into the middle of blocks), reachability is exact and computed in a **single linear $O(N)$ pass** fused with `P1.0` bidirectional typechecking.

Define the **completion status** of any expression or statement $e$:
$$\text{exit}(e) \in \{\text{Norm}, \text{Div}\}$$
where $\text{exit}(e) = \text{Div} \iff$ **every** runtime execution path through $e$ diverges (equivalently, its synthesized static type is `Never`), and $\text{exit}(e) = \text{Norm} \iff$ at least one path may complete normally and yield a value.

#### Complete Inductive Transfer Function $\text{exit}(\cdot)$

| Construct | Exact $\text{exit}(\cdot)$ Rule | Dead-Code (`W-SYN-UNREACHABLE`) Emission Trigger |
| :--- | :--- | :--- |
| **Literals, Variables, `self`, `_`** | $\text{Norm}$ | Never |
| **`return [e]`** | $\text{Div}$ | If $\text{exit}(e) = \text{Div}$, emit `W-SYN-UNREACHABLE` on the enclosing `return` keyword itself (e.g., `return (return 1)`). |
| **`break [lbl:] [e]`** | $\text{Div}$ | If $\text{exit}(e) = \text{Div}$, emit `W-SYN-UNREACHABLE` on the enclosing `break` keyword. |
| **`continue [lbl:]`** | $\text{Div}$ | Never |
| **`fail e`** | $\text{Div}$ | If $\text{exit}(e) = \text{Div}$, emit `W-SYN-UNREACHABLE` on the enclosing `fail` keyword. |
| **Strict Sequence: `f(e₁, ..., eₖ)`, `e₁ + e₂`, `(e₁, e₂)`, `[e₁, e₂]`, `{ k: e₁ }`** | $\text{Div}$ iff $\exists i.\; \text{exit}(e_i) = \text{Div}$ | Left-to-right evaluation: if $i^*$ is the **first** operand with $\text{exit}(e_{i^*}) = \text{Div}$, emit a **single coalesced** `W-SYN-UNREACHABLE` covering remaining operands $e_{i^*+1} \dots e_k$ and the enclosing call/op. |
| **Short-Circuit: `e₁ && e₂`, `e₁ \|\| e₂`, `e₁ ?? e₂`** | $\text{exit}(e_1)$ *(Notice: $\text{exit}(e_2) = \text{Div}$ does **NOT** make the whole expression `Div` because $e_2$ only runs conditionally!)* | If $\text{exit}(e_1) = \text{Div}$, emit `W-SYN-UNREACHABLE` on `op e₂`. *(Crucially, `opt ?? fail .NotFound` has $\text{exit}(opt) = \text{Norm}$, so the whole `??` is `Norm` and code after it is 100% reachable!)* |
| **Block `{ s₁; ...; sₖ; tail? }`** | $\text{Div}$ iff $(\exists i.\; \text{exit}(s_i) = \text{Div}) \lor (\text{tail present} \land \text{exit}(\text{tail}) = \text{Div})$ | Let $i^*$ be the **first** statement with $\text{exit}(s_{i^*}) = \text{Div}$. Emit **exactly ONE coalesced** `W-SYN-UNREACHABLE` spanning `[span(s_{i^*+1}).start .. span(last).end]`. **Still typecheck** all statements in the dead suffix so type errors are never hidden during edits! |
| **`if cond { t } else { e }`** | $\text{Div}$ iff $\text{exit}(cond) = \text{Div} \lor (\text{exit}(t) = \text{Div} \land \text{exit}(e) = \text{Div})$ | If $\text{exit}(cond) = \text{Div}$, emit `W-SYN-UNREACHABLE` on `{ t } else { e }`. |
| **`if cond { t }` (no `else`)** | $\text{exit}(cond)$ *(Always `Norm` when `cond` is `Norm`, because the false branch falls through as `Unit`.)* | If $\text{exit}(cond) = \text{Div}$, emit `W-SYN-UNREACHABLE` on `{ t }`. |
| **`match scrut { p₁ => e₁, ..., pₖ => eₖ }`** | $\text{Div}$ iff $\text{exit}(scrut) = \text{Div} \lor (\text{exhaustive} \land \forall i.\; \text{exit}(e_i) = \text{Div})$ | If $\text{exit}(scrut) = \text{Div}$, emit `W-SYN-UNREACHABLE` on arms (unless $k = 0$, which is `[T-MATCH-NEVER]`). Shadowed arms emit `W-TYP-UNREACHABLE-ARM` only (never double-warned with `W-SYN-UNREACHABLE`). |
| **`while [lbl:] true { body }`** | $\text{Div}$ iff $B_{\text{reach}}(\ell) = \emptyset$; else $\text{Norm}$ | Inside `body`, normal block reachability applies. If `body` diverges before a loop-latch statement, `W-SYN-UNREACHABLE` fires on that dead suffix. |
| **`while [lbl:] cond { body }`** | $\text{exit}(cond)$ *(Conditional `while` may execute 0 times $\implies \text{Norm}$ even if `body` always returns.)* | If $\text{exit}(cond) = \text{Div}$, emit `W-SYN-UNREACHABLE` on `{ body }`. |
| **`for [lbl:] pat in iter { body }`** | $\text{exit}(iter)$ *(Collection may be empty $\implies \text{Norm}$ even if `body` always returns.)* | If $\text{exit}(iter) = \text{Div}$, emit `W-SYN-UNREACHABLE` on `{ body }`. |
| **`when [let pat =] cond else fb` / `let pat = e else { fb }`** | $\text{exit}(cond/e)$ *(Requires $\text{exit}(fb) = \text{Div}$; otherwise **`E-TYP-WHEN-ELSE-NON-DIVERGING`**!)* | If $\text{exit}(cond/e) = \text{Div}$, emit `W-SYN-UNREACHABLE` on `else fb`. |
| **`with s₁, ..., sₖ { body }`** | $\text{Div}$ iff $(\exists i.\; \text{exit}(s_i) = \text{Div}) \lor \text{exit}(body) = \text{Div}$ | Standard left-to-right coalesced `W-SYN-UNREACHABLE`. |
| **`parallel { e₁, ..., eₖ }`** | $\text{Div}$ iff $\exists i.\; \text{exit}(e_i) = \text{Div}$ | If an arm diverges via `fail`, structured concurrency cancels siblings; no dead-code warning on sibling arms (they run concurrently). |
| **`race { r₁, ..., rₖ }`** | $\text{Div}$ iff $\forall i.\; \text{exit}(r_i) = \text{Div}$ | None across concurrent arms. |
| **`decide "..." { ... }`** | $\text{Norm}$ *(Typed development hole)* | **Never** emits `W-SYN-UNREACHABLE` on following statements, preventing noisy warnings during incremental human-AI co-authoring (Law 23). |

> **Anti-Spam Coalescing Law:** If 15 statements follow a `return` inside a block, `gift-check` emits **exactly 1** `W-SYN-UNREACHABLE` warning spanning all 15 dead statements (with a secondary label pointing to the exact diverging expression `return`/`fail`/`while true` that terminated control flow), **never** 15 separate warnings.

---

### 2.2 Exhaustive-Return Analysis (`E-TYP-MISSING-RETURN`)

For every `fn`, `on`, `init`, and typed lambda body `{ s₁; ...; sₖ; tail? }` with expected return type $\tau_{\text{ret}}$:

1. **Case A — Diverging Body ($\text{exit}(\text{body}) = \text{Div}$):**
   - **Always VALID** for any $\tau_{\text{ret}}$ (including `Unit`, `User`, and `Never`). No tail expression is required.
   - Example: `fn classify(n: Int) -> Str<8> { if n >= 0 { return "pos" } else { return "neg" } }` — valid because both branches diverge ($\text{exit}(\text{if}) = \text{Div}$).
2. **Case B — Normal Exit ($\text{exit}(\text{body}) = \text{Norm}$) WITH Tail Expression `tail`:**
   - Check `tail` against $\tau_{\text{ret}}$ (`Chk(τ_ret)`). If $\tau(\text{tail}) \not<: \tau_{\text{ret}}$, emit `E-TYP-MISMATCH` (not `E-TYP-MISSING-RETURN`).
3. **Case C — Normal Exit ($\text{exit}(\text{body}) = \text{Norm}$) WITHOUT Tail Expression (Implicit `Unit`):**
   - If $\tau_{\text{ret}} \equiv \text{Unit}$: **VALID** (implicit `()` return).
   - If $\tau_{\text{ret}} \not\equiv \text{Unit}$: emit **`E-TYP-MISSING-RETURN`** (`Error`, `P1.0`):
     - **Subcase C1 (Accidental Trailing Semicolon):** If the final statement $s_k$ is an expression statement `e;` with $\tau(e) <: \tau_{\text{ret}}$, attach a **`MachineApplicable`** patch removing the trailing `;`!
     - **Subcase C2 (Non-Exhaustive Control-Flow Fallthrough):** Otherwise (e.g., an `if` without `else`, a `for` loop that may finish without returning, or a `while true` that has a reachable `break` without a following return), report:
       - Primary span: closing `}` of the body,
       - Secondary span 1: declared `-> RetTy` return type,
       - Secondary span 2: exact fallthrough construct (e.g., the `if` without `else` or the `for` loop), with an explanation of why control can reach the end of the function returning `Unit`.

#### Diagnostic Illustration (`E-TYP-MISSING-RETURN`)
```text
error[E-TYP-MISSING-RETURN]: not all control-flow paths return a value of type `User`
  --> src/users.gift:14:1
   |
 8 | fn find_admin(users: Vec<User>) -> User {
   |                                    ---- expected return type `User`
 9 |   for u in users {
   |   --- this `for` loop may finish without executing `return`
10 |     if u.is_admin { return u }
11 |   }
14 | }
   | ^ implicitly returns `Unit` here
   = help: return a fallback `User`, change the return type to `User?`, or diverge with `fail .NotFound`
```

---

### 2.3 Control-Flow Barrier & Structured Unwind Soundness

1. **Strict Lexical Scope Boundaries (`E-SYN-CONTROL-CROSSES-BOUNDARY`):**
   - `break [lbl:]` and `continue [lbl:]` **cannot** cross a lambda (`x => ...`), `parallel { ... }`, `parallel(...) for ...`, `race { ... }`, or `handle { ... }` boundary. Crossing any such boundary emits **`E-SYN-CONTROL-CROSSES-BOUNDARY`** (`P1.0`).
   - `return [e]` **cannot** cross a `parallel { ... }`, `parallel(...) for ...`, or `race { ... }` task boundary (`E-SYN-CONTROL-CROSSES-BOUNDARY`). Inside a lambda `x => { ... return v }`, `return` exits the **lambda**, never an enclosing `fn`.
2. **Structured LIFO Cleanup Across `with` Scopes (Doc 41 Laws R1–R8 Alignment):**
   - `return`, `break`, and `continue` **ARE** permitted to exit through enclosing `with` scopes (`with Observe.span("x") { ... }`, `with Db.tx(cap) { ... }`).
   - On any early exit (`return`, `break`, `continue`), `CirBody` emits deterministic LIFO `DropLease` / scope-exit edges for every crossed `with` frame:
     - `Observe.span` / `Bulkhead` / `SyncPinLease` release cleanly.
     - `Db.tx` commits normally on `return`/`break`/`continue` (normal value/control exit) and rolls back on `fail`/`Cancel`/`Halt` (matching Doc 41 Recovery Algebra `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`).
     - `let x = ... compensate { ... }` frames remain armed on `return` of a value inside a saga step, or unwind in LIFO order on `fail`/`Cancel` per Doc 70!

---

## 3. Nested-Loop Exit Without `'label:` Sigil Soup

### 3.1 The 5-Candidate Pareto Trade-Off Matrix

Breaking out of or continuing an outer loop in nested scans (`for i in 0..rows { for j in 0..cols { ... } }`) is ubiquitous in 2D grids, Zone A orderbook matching, graph traversals, and retry-over-endpoints loops. We systematically evaluate all 5 candidates under the 25-Point Constitution:

| Candidate | Example Syntax | Global Keywords | Contextual Keywords | Sigils | LL(2) Disjoint in Gift? | Supports Outer `break` | Supports Outer Valued `break` | Supports Outer `continue` | Local `var` Ergonomics | Verdict |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **1. Rust `'outer:` Sigils** | `'outer: for i in ... { break 'outer }` | `+0` | `+0` | **`+1` (`'`)** | Yes | Yes | Yes | Yes | Good | **REJECTED** — Reintroduces lifetime-like `'tick` sigil soup into a zero-lifetime MVS-2A language; confuses humans & LLMs with Rank-2 `Tenant<'t>`. |
| **2. Pure Helper `fn` Extraction Only** | `fn scan(var grid: ...) -> Pos? { ... return ... }` | `+0` | `+0` | `+0` | Yes | Via `return` | Via `return` | **NO** *(needs `var flag`)* | **Poor** *(no block-local `fn`; must thread every `var` param)* | **REJECTED as sole mechanism** *(retained as idiomatic guidance for pure search helpers)*. |
| **3. Valued `break expr` Only** | `let hit = while true { ... break v }` | `+0` | `+0` | `+0` | Yes | **NO** *(2× boilerplate/level)* | Single loop only | **NO** | Medium | **REJECTED as sole mechanism** *(retained for single `while true` loops)*. |
| **4. Go/Swift Prefix Label (`outer: for` + `break outer`)** | `outer: for i in ... { break outer }` | `+0` | `+0` | `+0` | **NO — 2 FATAL COLLISIONS!** | Ambiguous | Ambiguous | Yes | Good | **REJECTED** — (a) `{ outer: for ... }` collides with `BraceExpr` anonymous record `{ field: expr }`; (b) `break outer` collides with valued `break <var_expr>`! |
| **5. In-Header Colon Label (`for outer:` / `break outer:` / `continue outer:`)** | `for outer: i in ... { break outer: }` | **`+0`** | **`+0`** | **`+0`** | **YES (100% Proven)** | **Yes** | **Yes** (`break outer: val`) | **Yes** (`continue outer:`) | **Excellent** | **LOCKED PARETO WINNER (v1.0)** |

#### Proof of Candidate 4's Two Fatal Grammar Collisions in Gift
1. **Collision 1 (`BraceExpr` Anonymous Record Ambiguity):** In `APPENDIX_A_FROZEN_EBNF.ebnf` L299–303, `BraceExpr` disambiguates `{ LowerIdent ":" Expr }` as an anonymous record literal via LL(2). Because `for` and `while` are expressions, `{ outer: for i in xs { ... } }` is **already** a valid anonymous record with field `outer`. Allowing prefix `outer: for` inside `Block` creates an irreconcilable LL(2) ambiguity between `Block` and `RecordFieldList`.
2. **Collision 2 (`break` Variable vs. Label Ambiguity):** In `while true { let outer = 42; break outer }`, `break` takes an optional expression. Without a syntactic marker separating labels from value expressions, `break outer` cannot distinguish breaking the inner loop with variable `outer` from breaking outer loop `outer` with `Unit` (and `break outer (i, j)` would parse as breaking with function call `outer(i, j)`!).

---

### 3.2 Locked v1.0 Design: Sigil-Free In-Header Colon Labels (`LoopLabel ::= LowerIdent ":"`)

Gift v1.0 locks **Candidate 5**: a loop label is a single, uniform, sigil-free 2-token pair `LowerIdent ":"` placed **inside** the loop header (immediately after `for` or `while`) and referenced identically after `break` or `continue`:

```gift
// 1. Labeled `for` with outer `continue` and outer `break`
for outer: i in 0..rows {
  for j in 0..cols {
    if grid[i][j] < 0 { continue outer: }
    if grid[i][j] == target {
      found = Some((i, j))
      break outer:
    }
  }
}

// 2. Labeled `while true` returning a value from an inner `for` loop
let conn = while connect: true {
  for ep in endpoints {
    match try_dial(ep) {
      .Some(c) => break connect: c,
      .None => continue,
    }
  }
  Clock.sleep(250ms)
}
```

#### Why Candidate 5 Is Strictly Pareto-Optimal
1. **Zero Lexical/Visual Bloat:** **+0 global keywords** (frozen at 30), **+0 contextual keywords**, **+0 sigils** (zero `'`, `@`, `#`, `$`). Reuses the exact `name: value` colon idiom already ubiquitous across Gift's named arguments (`timeout: 5s`), record fields (`id: u`), and labeled spec clauses (`"no_neg": x >= 0`).
2. **100% Visual Uniformity:** Every occurrence of a loop label — declaration (`for outer:`, `while outer:`), bare exit (`break outer:`), valued exit (`break outer: val`), and outer next-iteration (`continue outer:`) — has the exact same visual signature `LowerIdent ":"`.
   - If a user accidentally writes `continue outer` (missing trailing `:`), `P0.5` emits **`E-SYN-LABEL-COLON-REQUIRED`** with a `MachineApplicable` patch appending `:`.
3. **Zero Ambiguity With Valued `break` or Function Calls:**
   - `break outer` → **always** breaks the innermost `while true` returning variable `outer`.
   - `break outer:` → **always** breaks loop `outer` with `Unit`.
   - `break outer: (i, j)` → **always** breaks loop `outer` returning tuple `(i, j)` (never confused with calling `outer(i, j)`!).

---

### 3.3 Exact EBNF Delta & Formal LL(2) Disjointness Proof

#### Exact Patch to `APPENDIX_A_FROZEN_EBNF.ebnf`

1. **Remove `ReturnStmt`, `BreakStmt`, `ContinueStmt` from `Stmt` (L193–205):**
   ```ebnf
   Stmt          ::= LetStmt
                   | VarStmt
                   | WhenElseStmt
                   | Expr Semi
   ```
   *(Since `ReturnExpr`, `BreakExpr`, and `ContinueExpr` are now `Expr`, `Expr Semi` covers them as statements and `Block ::= "{" Stmt* Expr? "}"` covers them as tail expressions.)*

2. **Promote `ReturnExpr`, `BreakExpr`, `ContinueExpr` into `UnaryExpr` (L257–259) and add `LoopLabel`:**
   ```ebnf
   LoopLabel     ::= LowerIdent ":"                          (* no VIRTUAL_SEMI between LowerIdent and ":" *)

   UnaryExpr     ::= ( "-" | "!" ) UnaryExpr
                   | "fail" Expr
                   | ReturnExpr
                   | BreakExpr
                   | ContinueExpr
                   | PostfixExpr

   ReturnExpr    ::= "return" ( [no-VIRTUAL_SEMI] Expr )?
   BreakExpr     ::= "break"  ( [no-VIRTUAL_SEMI] LoopLabel )?
                              ( [no-VIRTUAL_SEMI] Expr )?
   ContinueExpr  ::= "continue" ( [no-VIRTUAL_SEMI] LoopLabel )?

   WhileExpr     ::= "while" LoopLabel? ( "let" Pat "=" ExprNoRec | ExprNoRec ) Block
   ForExpr       ::= "const"? "for" LoopLabel? Pat "in" ExprNoRec Block
   ```

#### Theorem 1 (100% LL(2) Conflict-Free Disjointness & ASI Safety)

**Claim:** All 5 modified productions (`ForExpr`, `WhileExpr`, `ReturnExpr`, `BreakExpr`, `ContinueExpr`) are strictly LL(2)-disjoint and preserve Gift's $O(N)$ linear-time Pratt parser and Virtual Semicolon (ASI) rules (`38_` §3).

**Proof (Case-by-Case):**
1. **`ForExpr` after `"for"`:**
   - Lookahead checks `LA(1) == LowerIdent && LA(2) == ":"`.
   - In `Pat ::= PatOr ("as" LowerIdent)?`, `LowerIdent` can only be followed by `"in"`, `"as"`, `"|"`, `"."`, `"("`, or `"{"`. Token `":"` is **never** in $\text{FOLLOW}_{\text{Pat}}(\text{LowerIdent})$ at top-level of `for`.
   - Therefore `LoopLabel` vs. `Pat` is **100% LL(2)-disjoint**.
2. **`WhileExpr` after `"while"`:**
   - Lookahead checks `LA(1) == LowerIdent && LA(2) == ":"`.
   - `"let"` is a reserved keyword (never `LowerIdent`).
   - In `ExprNoRec`, a leading `LowerIdent` can only be followed by an infix operator, postfix operator (`.`, `<`, `(`, `[`, `?`), or `{` (`Block`). Token `":"` is **never** legal after a leading `LowerIdent` in `ExprNoRec` (named args `k: v` occur only inside `(...)`; record fields `k: v` occur only inside `{...}`).
   - Therefore `LoopLabel` vs. `"let"` / `ExprNoRec` is **100% LL(2)-disjoint**.
3. **`BreakExpr` after `"break"`:**
   - **ASI Guard (`[no-VIRTUAL_SEMI]`):** Because `"break"` is in the lexer's statement-ender set (`38_` §3.2), a newline immediately after `break` inserts `VIRTUAL_SEMI`, terminating `BreakExpr` cleanly as bare `break` (no operand). Thus `break\nx = 1` parses as `break; x = 1` (with `W-SYN-UNREACHABLE` on `x = 1`), never `break (x = 1)`.
   - **Label vs. Operand:** When no `VIRTUAL_SEMI` intervenes and `LA(1) ∈ FIRST(Expr)`, `LA(1) == LowerIdent && LA(2) == ":"` is **100% LL(2)-disjoint** from every valid `Expr` (no `Expr` can start with `LowerIdent ":"`).
   - **After `LoopLabel`:** `":"` is followed by `VIRTUAL_SEMI` / `";"` / `"}"` / `","` / `")"` / `"]"` $\implies$ bare labeled break (`Unit`); otherwise if `LA(1) ∈ FIRST(Expr)` on the same line $\implies$ valued labeled break `break lbl: expr`.
4. **`ReturnExpr` after `"return"`:**
   - Identical ASI guard: `"return"` followed by `VIRTUAL_SEMI`, `";"`, `"}"`, `","`, `")"`, `"]"`, or `"else"` parses as bare `return ()`; otherwise parses `Expr` with lowest prefix binding power so `return a + b` = `return (a + b)`, `a ?? return b` = `a ?? (return b)`, and `return a ?? b` = `return (a ?? b)`.
5. **`ContinueExpr` after `"continue"`:**
   - Identical ASI guard: followed by `LowerIdent ":"` on the same line $\implies$ labeled `continue lbl:`; followed by bare `LowerIdent` on the same line $\implies$ `E-SYN-LABEL-COLON-REQUIRED` (`MachineApplicable` fix to add `:`); otherwise bare `continue`. $\blacksquare$

---

### 3.4 Namespace, Scoping, Shadowing & `gift fmt` Rules

1. **Dedicated Lexical `LabelNS`:** Loop labels live in an isolated lexical namespace `LabelNS`, completely disjoint from `ValueNS` and `TypeNS`. Writing `for row: row in matrix { ... }` is 100% legal and does not shadow variable `row`.
2. **Zero Label Shadowing (`E-SYN-DUPLICATE-LOOP-LABEL`):** Declaring a nested loop with the same label as an active enclosing loop (`for outer: ... { for outer: ... }`) is a compile-time error (`E-SYN-DUPLICATE-LOOP-LABEL`, `P1.0`), eliminating accidental break-target confusion.
3. **Unused Label Hygiene (`W-SYN-UNUSED-LABEL`):** A loop label that is never targeted by any `break lbl:` or `continue lbl:` emits `W-SYN-UNUSED-LABEL` (`MachineApplicable` auto-fix removes `lbl:`).
4. **Canonical `gift fmt` Spacing (`F14`):**
   - Declaration: `for outer: i in 0..n {` and `while retry: true {` (zero space before `:`, single space after `:`).
   - Bare labeled jump: `break outer:` and `continue outer:` (zero space before `:`).
   - Valued labeled jump: `break outer: val` (zero space before `:`, single space after `:`).
   - Multi-line valued `break`/`return`: never insert a bare newline directly after `return`, `break`, or `break outer:` (which would trigger `VIRTUAL_SEMI`); wrap multi-line payloads in `{ ... }` or `( ... )` opening on the same line.

---

### 3.5 Lossless Lowering: `HIR` → `CirBody` → Zone A `M0-ANF` `BoundedFold` → Rust-0

Because `46_FULL_STACK_IR_ARCHITECTURE_HIR_CIR_MEMIR_M0ANF.md` L179–181 & L290 **already** defines:
```text
HirExpr ::= ... | Loop(Option<Label>, HirExpr) | Break(Option<Label>, Option<HirExpr>) | Continue(Option<Label>)
CirTerm ::= ... | Break(LabelId, CirExpr)      | Continue(LabelId)                     | Return(CirExpr)
```
lowering requires **zero IR schema changes** and **`+0 LOC` Wall 2 TCB**:

1. **Zone B/C → Rust-0 (`P7`):**
   - Every labeled Gift loop `for outer: i in 0..n` or `while connect: true` lowers to an internal Rust-0 loop label `'__gift_lbl_<id>:` (with `while true` lowering to `'__gift_lbl_<id>: loop { ... }`).
   - `break outer: val` lowers to `break '__gift_lbl_<id> val;`, `continue outer:` lowers to `continue '__gift_lbl_<id>;`.
   - The user **never** writes or sees `'tick` sigils in Gift source, diagnostics, or `gift fmt` output (**Law 1: Zero-Fear-of-Backend-Complexity**).
2. **Zone A `core_m0` → `M0-ANF` `BoundedFold` (`P5`):**
   - In Zone A, nested `for` loops over bounded collections (`0..n` with $n \le N$, `BoundedVec<T, N>`, `[T; N]`) lower to nested total `BoundedFold` steps with a tiny zero-alloc stack control enum:
     - `InnerCtrl::Next | InnerCtrl::BreakInner | InnerCtrl::ContinueOuter | InnerCtrl::BreakOuter` (generalized to `BreakDepth(u8)` / `ContinueDepth(u8)` for arbitrary depth $d$).
   - **Totality & Resource Proof:** Whenever `BreakOuter` or `ContinueOuter` fires, the inner `BoundedFold` terminates early (strictly fewer iterations executed) and the outer `BoundedFold` either terminates early (`BreakOuter`) or advances strictly to index $i + 1$ (`ContinueOuter`).
   - Therefore, worst-case fuel $\mathrm{WCF}_{\text{upper}} \le N_1 \times N_2 \times \dots \times N_d$ and worst-case stack $\mathrm{stack}_{\text{upper}}$ are **strictly preserved**, and Wall 2 `gift-verifier` sees only pure total `M0-ANF` `BoundedFold` terms (**`+0 LOC` Wall 2 TCB**).

---

### 3.6 Idiomatic Usage Guidance: When to Use `for outer:` vs. Helper `fn`

| Pattern | Recommended Gift v1.0 Idiom | Why |
| :--- | :--- | :--- |
| **Pure 2D/3D search returning `T?` without mutating outer `var`s** | Extract a small named helper `fn find_cell(...) -> Pos?` using `return Some((i, j))` | Self-documenting function name, natural `Option<T>` return, zero nesting depth. |
| **Nested loop mutating local `var` state or `design` fields, or requiring outer `continue`** | In-header `for outer: i in ...` + `break outer:` / `continue outer:` | Avoids threading multiple `var` parameters into a separate top-level `fn` and avoids ugly `var should_continue = false` boolean flags. |
| **Retry / polling loop returning a value from an inner loop** | `let conn = while retry: true { for ep in eps { ... break retry: c } }` | Combines `Never`-typed `while true` value production with clean outer exit in 1 expression. |

---

## 4. Diagnostic Registry Additions & SSOT Patch Ledger

### 4.1 New / Formalized `gift.diag.v1` Diagnostic Codes

| Code | Sev | Pass | Auto-Fix | `SI` | Exact Trigger Condition |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **`W-SYN-UNREACHABLE`** | `W` | `P1.0` | `MA` | `false` | Statement, tail expression, or operand after a diverging (`Never`) expression (coalesced to 1 warning per dead suffix; suppressed after `decide` and when `W-TYP-UNREACHABLE-ARM` applies). |
| **`E-TYP-MISSING-RETURN`** | `E` | `P1.0` | `MA` / `HP` | `false` | Function/`on`/`init` with non-`Unit` return type has a reachable normal-exit path returning implicit `Unit` (`MA` patch removes accidental trailing `;`). |
| **`E-TYP-BREAK-OUTSIDE-LOOP`** | `E` | `P1.0` | `Man` | `false` | `break` or `continue` used outside any enclosing `for` or `while` loop. |
| **`E-TYP-UNKNOWN-LABEL`** | `E` | `P1.0` | `HP` | `false` | `break lbl:` or `continue lbl:` references a loop label `lbl` not active in lexical `LabelNS` (suggests nearest enclosing label by edit distance). |
| **`E-SYN-DUPLICATE-LOOP-LABEL`** | `E` | `P1.0` | `Man` | `false` | Nested `for`/`while` redeclares a loop label already active in an enclosing loop. |
| **`E-SYN-CONTROL-CROSSES-BOUNDARY`** | `E` | `P1.0` | `Man` | `false` | `break`/`continue` crosses a lambda/`parallel`/`race`/`handle` boundary, or `return` crosses a `parallel`/`race` task boundary. |
| **`E-SYN-LABEL-COLON-REQUIRED`** | `E` | `P0.5` | `MA` | `false` | Bare identifier after `continue` without trailing `:` (`continue outer` $\to$ `continue outer:`). |
| **`W-SYN-UNUSED-LABEL`** | `W` | `P1.0` | `MA` | `false` | Loop label declared on `for`/`while` is never targeted by any `break`/`continue` (`MA` removes `lbl:`). |

*(Existing codes preserved unchanged: `E-TYP-BREAK-VAL-IN-COND-WHILE` (`44_` #31), `E-TYP-WHEN-ELSE-NON-DIVERGING` (`44_` #42), `W-TYP-UNREACHABLE-ARM` (`44_` #103).)*

### 4.2 Exact SSOT Synchronization Patch Ledger

| Target Spec Doc | Section / Line | Exact Patch Locked by M40 Class A11 |
| :--- | :--- | :--- |
| **`APPENDIX_A_FROZEN_EBNF.ebnf`** | L193–205, L257–259, L314–315 | Remove `ReturnStmt`/`BreakStmt`/`ContinueStmt` from `Stmt`; add `LoopLabel`, `ReturnExpr`, `BreakExpr`, `ContinueExpr` to `UnaryExpr`; add `LoopLabel?` to `WhileExpr` & `ForExpr`. |
| **`38_`** | §3.2 & §5 EBNF | Sync updated productions and record Theorem 1 LL(2) disjointness + ASI guard proof. |
| **`39_`** | §1.2–§1.3 | Add `[T-RET]`, `[T-BREAK]`, `[T-CONT]`, `[T-WHILE-TRUE-DIV]`, `[T-WHILE-TRUE-VAL]`, `[T-MATCH-NEVER]`, and `[INF-NEVER-NO-UNIT-FALLBACK]`. |
| **`44_`** | §2.2, §2.3, §2.9, §3 (`F14`) | Register the 8 codes in §4.1 and add formatter rule `F14` for `LoopLabel` spacing. |
| **`46_`** | §2.2 & §5.1 | Document 1-to-1 lowering of `LoopLabel` into existing `HirExpr::Loop/Break/Continue`, `CirBody`, and Zone A `M0-ANF` `BoundedFold` `BreakDepth`/`ContinueDepth`. |
| **`50_`** | §1 Primitive Table | Confirm `Never` (`type Never = \|`) $\to$ `core::convert::Infallible` (`0 B`, `1 B`, $\infty$ niche, zero `#![feature(never_type)]`). |
| **`56_`** | §1.4 Unification | Lock `[INF-NEVER-NO-UNIT-FALLBACK]` (unconstrained `Never`-bounded metavariables resolve to `Never`, never `Unit`). |
| **`68_`** | §1.2 Category A | Add binding #21 `Never` (`std.core::TypeNS::Never`, Zone A) to $\Gamma_{\text{std\_prelude}}$ (`31 -> 32` runtime symbols). |
| **`69_`** | §2.2 & §3 | Cross-reference `[S-BOT]` bottom interaction with `var` strict invariance (`var x: T = return e` valid; `var n: Never` not passable as `var x: Int`). |

---

## 5. Permanent 25-Point Supreme Audit Constitution Verification

| Law | Verdict | Concrete Verification Evidence in Doc 75 |
| :-: | :---: | :--- |
| **1. Zero-Fear-of-Backend-Complexity** | **PASS** | Compiler lowers sigil-free `for outer:` to Rust-0 `'__gift_lbl_N:` and Zone A `BoundedFold` depth-control enums so users never see `'label:` sigil soup. |
| **2. Pure Design First** | **PASS** | Pure formal specification, EBNF delta, typing/CFG proofs, and trade-off ledger; zero Rust implementation code written. |
| **3. Full Knowledge Preservation** | **PASS** | Records all 5 nested-loop candidates, both fatal LL(2) collision counterexamples for Go/Swift prefix labels, and Rust's `never_type_fallback` rationale. |
| **4. Zero-`@` Surface Law** | **PASS** | Zero `@` attributes (`@allow(unreachable)` not introduced; `decide` & `gift.toml` handle suppression). |
| **5. 7 Irreducible Constructs** | **PASS** | `type Never = \|` uses the existing `type` construct; zero new top-level constructs. |
| **6. 30 Global Keywords Freeze** | **PASS** | **+0 global keywords** (frozen at 30) and **+0 contextual keywords** (`LoopLabel ::= LowerIdent ":"`). |
| **7. Lexer-Enforced Naming** | **PASS** | `Never` is `UpperIdent` (`TypeNS`); loop labels are `LowerIdent` (`LabelNS`), 100% compliant. |
| **8. Zero-Turbofish & Clean Ops** | **PASS** | `?? fail .NotFound`, `=> return e`, `for outer:` preserve clean operators with zero `'tick` or `::` sigils. |
| **9. Zero Arbitrary Limits** | **PASS** | Arbitrary finite loop nesting depth supported via `BreakDepth`/`ContinueDepth` (bounded only by `MAX_PARSE_DEPTH` in `gift.toml`). |
| **10–11. Anti-NIH & 5 Impossibilities** | **PASS** | Decidable $O(N)$ structured CFG reachability; syntactic `while true` avoids undecidable termination/halting dependence in `P1.0`. |
| **12–13. Dual-Wall & Evidence Lattice** | **PASS** | **`+0 LOC` Wall 2 (`gift-verifier`) TCB**; dead branches eliminated before `GFC1 v2`, `BoundedFold` totality preserved. |
| **14. 3-Zone / Mode 3 Isolation** | **PASS** | Zone A forbids unbounded `while true` and lowers nested `for outer:` to total zero-alloc `BoundedFold`; Zone B/C supports `fn serve() -> Never with Net`. |
| **15. MVS-2A Zero-Lifetime Ergonomics** | **PASS** | Zero `'outer:` lifetime-like sigils; `Never` lowers to stable `core::convert::Infallible` with `-F unsafe_code`. |
| **16. Typestate & CPS Soundness** | **PASS** | Early `return`/`break`/`continue` preserve `with`/`ScopeLease` LIFO unwind and `PersistedCps` cancellation semantics. |
| **17–22. Queries, Tenant, Recovery, Finance, Evolution, Supply Chain** | **PASS** | `Never` is ACI error identity (`! E \| Never ≡ ! E`), `Codec<Never>` is wire-safe (`CodecErr.Uninhabited`), `fn serve() -> Never` integrates with Root `NurseryScope(0)` shutdown. |
| **23–25. Diagnostics, Cache, SSOT** | **PASS** | 8 orthogonal `gift.diag.v1` codes (with coalesced `W-SYN-UNREACHABLE` and `MA` semicolon fix on `E-TYP-MISSING-RETURN`); complete 9-document SSOT sync ledger. |
