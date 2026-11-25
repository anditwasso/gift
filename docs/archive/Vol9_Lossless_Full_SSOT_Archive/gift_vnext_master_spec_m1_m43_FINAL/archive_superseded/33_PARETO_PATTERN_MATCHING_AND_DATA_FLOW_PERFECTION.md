# 33. Pareto-Optimal Pattern Matching, Smart Narrowing, Pipeline & Record Update Perfection

**Document ID:** `33_PARETO_PATTERN_MATCHING_AND_DATA_FLOW_PERFECTION.md`  
**Milestone:** Milestone 35 — Top-Level Syntax & Expressiveness Pareto Perfection (Pure Design Only — Zero Rust Implementation)  
**Status:** Normative Specification (Extends `APPENDIX_A_FROZEN_EBNF.ebnf`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, and `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`)  
**Constitutional Guarantees:** `+0` Global Keywords (30 Frozen) · `0` `@` Attributes · `100%` LL(2) Conflict-Free · `100%` SMT-Parametric Maranget Exhaustiveness · `+0` Wall 2 `GFC1 v2` Opcodes · `100%` MVS-2A Zero-Copy In-Place Lowering

---

## 0. Executive Charter & 25-Point Constitutional Compliance

Data flow and case analysis account for over 70% of everyday application and domain-kernel code. Existing languages force a false trade-off along this frontier:
- **Rust** achieves zero-copy performance and strong exhaustiveness, but pays heavy syntactic tax (`if let ... && let ...`, `@` binding collisions, borrow-checker fights when mutating a matched scrutinee, verbose `{ field: new_val, ..old }` for nested records, and guard-blind exhaustiveness requiring `_ => unreachable!()`).
- **Scala 3** achieves terse `_` placeholders, but suffers from notorious scope ambiguity (`f(g(_))`, `_.a && _.b`, nested `_` lifting).
- **TypeScript / Kotlin** achieve ergonomic `if` flow narrowing, but have unsound narrowing across aliasing/mutations and lack typestate transitions or SMT-verified guards.
- **Haskell / OCaml** achieve clean algebraic matching, but require third-party lens libraries (`Lens`, `Optics`) for deep immutable updates and cannot guarantee zero-copy in-place lowering.

Under **Law 1 (Zero-Fear-of-Backend-Complexity)** of the 25-Point Supreme Audit Constitution, Gift v1.0 pushes 100% of the analytical complexity—SSA path-condition tracking, deterministic 1-level placeholder scoping, SMT-parametric Maranget usefulness matrices, and MVS-2A `CowArc` uniqueness analysis—into passes `P0.5`–`P6`, delivering a strictly **Pareto-optimal** surface syntax with zero compromise in formal soundness or runtime performance.

### Constitutional Compliance Audit

| Constitutional Law | Enforcement in This Specification |
| :--- | :--- |
| **Law 4 (Zero-`@` Surface)** | `Pat as name` replaces `@`-patterns; `0` occurrences of `TokenKind::At`. |
| **Law 5 (7 Irreducible Constructs)** | Pure expression/pattern/statement refinement; `0` new top-level constructs. |
| **Law 6 (30 Frozen Global Keywords)** | Uses only existing global keywords (`match`, `is`, `if`, `else`, `when`, `as`, `fail`, `let`, `var`); **`+0` new global keywords**. |
| **Law 7 (Lexer Naming Constitution)** | `UpperIdent` strictly for Variants/Types/States; `LowerIdent` strictly for bindings/fields. Guarantees `Pat as lower_ident` vs `Expr as UpperType` disjointness. |
| **Law 8 (Zero-Turbofish & Clean Ops)** | Preserves `<T>`, `-> T ! E`, `T?`/`??`, Pratt `x => expr`, and call-site `var`. |
| **Law 11 (5 Fundamental Impossibilities)** | SMT guard completeness uses configurable `[limits.smt.guard_timeout_ms]` with sound conservative fallback (`W-VER-GUARD-SMT-INCOMPLETE`) on nonlinear/undecidable guards. |
| **Law 12 (Dual-Wall & Wall 2 Hygiene)** | All narrowed branches, slice lengths, and SMT guard partitions lower to standard `M0-ANF` + `GFC1 v2` certificates (**`+0` new Wall 2 opcodes**). |
| **Law 14 (3-Zone & Mode-3 Isolation)** | Zero-alloc slice patterns & in-place updates in $Z_A$; `Secret<T>` branching forbidden (`E-SEC-SECRET-BRANCH`); `StaleView<D<S>>` preserved across narrowing. |
| **Law 15 (MVS-2A Zero-Lifetime)** | Deep updates lower to zero-copy in-place writes when uniquely owned (`rc == 1`) and $O(d)$ spine path-copying when shared (`rc > 1`). |
| **Law 16 (First-Class Typestate)** | `match`, `if ... is`, and `when ... is ... else` narrow $D\langle S \rangle \to D\langle \{s\} \rangle$ directly on the scrutinee place, enabling direct `on` transitions. |

---

## 1. Unified Surface EBNF Delta & Formal LL(2) Determinism Proof

### 1.1 Normative EBNF Productions (Delta to `APPENDIX_A_FROZEN_EBNF.ebnf`)

```ebnf
(* ========================================================================= *)
(* Gift v1.0 — Pattern Matching, Smart Narrowing, Lambdas & Deep Updates     *)
(* Strictly LL(2) Conflict-Free · 0 New Global Keywords · 0 `@` Attributes   *)
(* ========================================================================= *)

(* --- 1. Patterns --- *)
Pat             ::= PatOr ( "as" LowerIdent )?
PatOr           ::= PatAtom ( "|" PatAtom )*
PatAtom         ::= "_"                                      (* wildcard *)
                  | LowerIdent                               (* binding *)
                  | Literal ( ( ".." | "..=" ) Literal )?    (* scalar or range pat *)
                  | "." UpperIdent VariantPatPayload?        (* dot-shorthand variant *)
                  | Path VariantPatPayload?                  (* qualified variant / const *)
                  | "(" TuplePatItems? ")"                   (* tuple / grouping *)
                  | "{" RecordPatItems? "}"                  (* record destructuring *)
                  | "[" SlicePatItems? "]"                   (* zero-alloc slice / array *)

VariantPatPayload ::= "(" PatList? ")" | "{" RecordPatItems? "}"
TuplePatItems   ::= Pat ( "," Pat )* ","?
RecordPatItems  ::= ".."
                  | RecordPatField ( "," RecordPatField )* ( "," ".." )? ","?
RecordPatField  ::= LowerIdent ( ":" Pat )?                  (* punning: { id, total } *)
SlicePatItems   ::= SlicePatElem ( "," SlicePatElem )* ","?
SlicePatElem    ::= ".." LowerIdent?                         (* at most 1 per SlicePat *)
                  | Pat

(* --- 2. Match, Smart Narrowing `is`, and `when ... else` Statements --- *)
MatchExpr       ::= "match" ExprNoRec "{" MatchArm* "}"
MatchArm        ::= Pat ( "when" PureExpr )? "=>" Expr ","?

(* `is` is a Pratt infix/postfix operator at precedence level P_IS (see §1.2) *)
IsSuffix        ::= "is" Pat

(* Statement-level dual-narrowing guard (reuses existing `when` & `else` keywords) *)
WhenElseStmt    ::= "when" ExprNoRec "else" Expr Semi        (* Expr must diverge: Never *)

(* --- 3. Pipelines, Pratt Lambdas & 1-Level `_` Placeholders --- *)
PipeExpr        ::= CoalesceExpr ( "|>" PipeStage )*
PipeStage       ::= PrimaryExpr                              (* e.g. filter(_.total > 100.00) *)
LambdaExpr      ::= LambdaParams "=>" Expr
LambdaParams    ::= LowerIdent
                  | "(" ( LambdaParam ( "," LambdaParam )* ","? )? ")"
LambdaParam     ::= LowerIdent ( ":" TypeRef )?
PlaceholderAtom ::= "_"                                      (* valid in Expr; scoped by ArgScope *)

(* --- 4. Deep Record & Tuple Updates --- *)
RecordOrUpdate  ::= "{" ".." ExprNoRec ( "," UpdateField )* ","? "}"
                  | "{" RecordFieldInit ( "," RecordFieldInit )* ","? "}"
                  | Block                                    (* LL(2) disambiguated below *)
UpdateField     ::= UpdatePath ":" Expr
UpdatePath      ::= UpdateRoot UpdateSeg*
UpdateRoot      ::= LowerIdent                               (* record field root *)
                  | "." IntLit                               (* tuple index root: { ..pair, .1: v } *)
UpdateSeg       ::= "." LowerIdent                           (* nested record field *)
                  | "." IntLit                               (* nested tuple index *)
                  | "[" Expr "]"                             (* array / slice / map index *)
```

### 1.2 Exact Pratt Precedence & Associativity Table

To guarantee that `if order is .Paid && order.amount > 0.00`, `orders |> filter(_.total > 100.00) |> map(_.id)`, and `x => x.a ?? 0` parse with zero parentheses and zero ambiguity, Gift v1.0 locks the following strict Pratt binding power hierarchy (higher number = tighter binding):

| Level | Operators | Associativity | Example & Canonical Parse |
| :---: | :--- | :---: | :--- |
| **14** | Postfix `.field`, `.0`, `[idx]`, `(args)`, `<T>(args)`, `?` | Left | `order.items[0].qty`, `Db.load(id)?.balance` |
| **13** | Prefix unary `!`, `-` | Right | `!order.is_locked`, `-delta` |
| **12** | Type cast `expr as TypeRef` | Left | `count as U64` |
| **11** | Multiplicative `*`, `/`, `%`, `*?`, `/?`, `%?` | Left | `price *? qty` |
| **10** | Additive `+`, `-`, `+?`, `-?` | Left | `subtotal +? tax` |
| **9** | Range `..`, `..=` | Non-assoc | `0..len` |
| **8** | Relational `==`, `!=`, `<`, `<=`, `>`, `>=` | Non-assoc | `order.amount > 0.00` |
| **7** | **Pattern test `expr is Pat`** | **Non-assoc** | `order is .Paid(p)` (tighter than `&&`/`\|\|`, looser than `.`/`[]`/`==`) |
| **6** | Logical AND `&&` | Left | `(order is .Paid) && (order.amount > 0.00)` |
| **5** | Logical OR `\|\|` | Left | `(order is .Paid) \|\| (order is .Settled)` |
| **4** | Optional coalesce `??` | Right | `opt ?? fail .NotFound` |
| **3** | Pipeline `\|>` | Left | `orders \|> filter(_.total > 100.00) \|> map(_.id)` |
| **2** | Error handler `catch` | Left | `load(id) catch .NotFound => default` |
| **1** | Lambda `params => body`, `fail expr` | Right | `o => o.total > 100.00 && o.currency == .Usd` |

> **Subtle Precedence Verification (`is` at Level 7 vs `==` at Level 8):**
> - `order is .Paid && order.amount > 0.00` parses as `(order is .Paid) && (order.amount > 0.00)`.
> - `!order is .Paid` is rejected or parsed as `(!order) is .Paid` (type error on `Bool` unless parenthesized `!(order is .Paid)`), preventing the classic precedence bug where users misread `!a is B`; the parser emits a `MachineApplicable` fix to `!(order is .Paid)` when `!` precedes an `is` expression on a non-`Bool` scrutinee.
> - `order.status is .Paid | .Settled` parses `|` inside `PatOr` (pattern mode), never colliding with `||` (expression mode).

### 1.3 Formal LL(2) Disjointness Proof Across All 6 Potential Collision Zones

**Theorem 1.1 (LL(2) Determinism of Surface Grammar).** *Every production in §1.1 is deterministically decided with at most 2 tokens of lookahead (`LA(1)`, `LA(2)`), independent of type information.*

*Proof (Exhaustive Case Analysis of Collision Zones):*

1. **Brace Disambiguation (`{ ..base, ... }` vs `{ f: v }` vs `{ stmt; }`):**
   At `LA(1) == '{'`, inspect `LA(2)` (and `LA(3)` only in the single punning case `{ x }` vs `{ x, y }`):
   - `LA(2) == ".."` $\implies$ **Unambiguously `RecordOrUpdate` (deep update)** (`..` is never a valid statement prefix).
   - `LA(2) == LowerIdent` and `LA(3) == ":"` $\implies$ **Unambiguously Record Literal** (`:` never follows a bare identifier in a statement; type ascriptions require `let`/`var`).
   - `LA(2) == "}"` $\implies$ Empty block `Unit` (empty record types have no fields; `Unit` is `()`).
   - Otherwise $\implies$ `Block`. (Record field punning `{ id, total }` is permitted whenever the expected context is a record constructor `Order { id, total }` or pattern `{ id, total }`, where `LA(1)` is `UpperIdent` or parser mode is `Pat`.)
2. **`as` Disambiguation (`Pat as lower_ident` vs `Expr as TypeRef`):**
   - Strictly separated by parser mode (`Pat` vs `Expr`) AND reinforced by Law 7: in `Pat`, `"as"` is strictly followed by `LowerIdent`; in `Expr`, `"as"` is strictly followed by `TypeRef` (`UpperIdent`, `[`, or `(`). Disjointness is 100% lexical.
3. **`..` Disambiguation (Slice Rest vs Range Pattern vs Record Spread):**
   - Inside `[ ... ]` (pattern mode): `..` at element start (`LA(1) == ".."`) is `SlicePatElem::Rest`; `Literal ".."` (`LA(2) == ".."`) is `RangePat`. Strictly disjoint on `LA(1)`.
   - Inside `{ ... }` (expression mode): `LA(1) == "{"`, `LA(2) == ".."` is `RecordOrUpdate`.
   - Inside `{ ... }` (pattern mode): `..` is record wildcard omission (`{ id, .. }`).
4. **`when` Disambiguation (Match Guard vs Statement Guard vs `spec`/`design`):**
   - Inside `MatchArm` after `Pat`: `LA(1) == "when"` introduces a match arm guard, terminated by `"=>"`.
   - At `Stmt` position inside `Block`: `LA(1) == "when"` introduces `WhenElseStmt`, terminated by `"else" Expr Semi`.
   - Inside `SpecDecl`: `LA(1) == "when"` introduces a `spec` precondition clause.
   - Inside `TypeDecl` after `TypeBody`: `LA(1) == "when"` introduces a type refinement invariant.
   - All four grammatical contexts are mutually disjoint.
5. **Pratt `x => expr` vs Parenthesized Expression `(a, b)`:**
   - Single param: `LA(1) == LowerIdent && LA(2) == "=>"` $\implies$ **Unambiguously `LambdaExpr`** (LL(2)).
   - Multi-param `(x, y) => expr`: handled by the existing bounded $O(N)$ Pratt prefix-cover parse (from M30 `01_SUPREME_INTENT_GRAMMAR_M29_M30.md`): parse tuple/paren list, and iff followed by `"=>"`, reinterpret elements as `LambdaParam`s; zero backtracking.
6. **`_` Disambiguation (Placeholder Expr vs Wildcard Pat vs Wire Tombstone):**
   - In `RecordMember`/`SumArm` (top-level `type` decl): `_ #N` or `_ as "old"` is a wire tombstone.
   - In `Pat` position: `_` is wildcard pattern.
   - In `Expr` position: `_` is `PlaceholderAtom` (desugared deterministically in `P0.5` per §3). $\blacksquare$

---

## 2. Track 1: Typestate-Aware `match` & `is` Flow Narrowing

### 2.1 Extended Core $\lambda_{\text{Gift}}$ v2 Judgment with SMT Path Condition $\Phi$

We extend the Core $\lambda_{\text{Gift}}$ v2 static typing judgment (`20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, §3) by threading an **SMT Path Condition $\Phi$** alongside the flow-sensitive MVS-2A place environment $\Gamma$:

$$\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e : T \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma'; \Phi'$$

where:
- **$\Gamma$** maps each live place $p$ to $(T, \text{mut}, \text{own}, \text{sec}, \text{ver})$, where $\text{ver} \in \mathbb{N}$ is the **SSA version** of place $p$ (incremented on every mutation `p <- e` or `var p` call-site transition).
- **$\Phi$** is a finite conjunction of quantifier-free first-order predicates over SSA-versioned places $p^{(v)}$ in the SMT-decidable fragment (`QF_LIA` $\cup$ `QF_LRA` $\cup$ `QF_DT` $\cup$ `QF_BV` $\cup$ `Decimal<S>` scaled integers).
- **$\text{state}(p) \in \mathcal{S}_D$** is an uninterpreted/ADT discriminant predicate automatically maintained in $\Phi$ whenever $p : D\langle S \rangle$.

> **Soundness of SSA Versioning (Why Gift Avoids TypeScript/Kotlin Mutable-Narrowing Unsoundness):**
> Whenever a mutable `var` binding $x$ is reassigned or passed as `var x` to a state transition `x.ship(...)`, its SSA version advances $x^{(v)} \to x^{(v+1)}$. All predicates in $\Phi$ continue referencing $x^{(v)}$ (the pre-mutation value), so no stale fact about $x^{(v)}$ can ever be falsely applied to $x^{(v+1)}$. If a transition `on ship(...) from Paid -> Shipped` declares a `spec` postcondition, the postcondition is immediately asserted in $\Phi$ for $x^{(v+1)}$.

### 2.2 Typestate-Aware `match` Narrowing

Consider a persistent or pure `design Order` with `states { Draft -> Paid -> Shipped -> Delivered | Cancelled }`, where `Paid` carries `{ payment_id: PaymentId, amount: Money<Usd> }`.

```gift
fn process_order(var order: Order<_>, tracking: TrackingCode) -> Order<Shipped> ! OrderErr with Db {
  match order {
    .Paid(p) when p.amount > 0.00 => {
      // Here:
      //   1. `p` has type `Order.PaidPayload` (with `p.amount: Money<Usd>`, `p.payment_id: PaymentId`)
      //   2. `order` itself is narrowed in Γ from `Order<_>` to `Order<Paid>`!
      //   3. Φ contains `state(order_0) == Paid ∧ order_0.amount > 0.00`
      //   4. Direct typestate transition works with ZERO re-wrapping:
      order.ship(tracking)
    }
    .Paid(_) => fail .ZeroAmount,
    .Draft   => fail .NotPaid,
    .Shipped | .Delivered => fail .AlreadyShipped,
    .Cancelled => fail .OrderCancelled,
  }
}
```

#### Formal Typing Rule `[T-MATCH-TYPESTATE-NARROW]`

Let $e_{\text{scrut}}$ be a place expression $p$ with $\Gamma(p) = (D\langle S \rangle, \text{mut}, \text{Owned}, \text{sec}, v)$ and $c(\text{sec}) \neq \text{Secret}$ (enforcing `E-SEC-SECRET-BRANCH` if $\text{sec}$ is `Secret`). For each arm $i \in \{1, \dots, n\}$ with pattern $P_i$, optional guard $g_i$, and body $e_i$:

1. **Positive State Extraction**: Let $S_i^+ = \text{states\_matched}(P_i) \cap S$ (e.g., for `.Paid(p)`, $S_i^+ = \{\text{Paid}\}$; for `.Shipped | .Delivered`, $S_i^+ = \{\text{Shipped}, \text{Delivered}\}$).
2. **Residual Negative State Accumulation**: Before arm $i$, let $S_i^{\text{rem}}$ be the remaining reachable states after arms $1 \dots i-1$ whose guards were unconditionally true (or structurally disjoint).
3. **Arm Environment Construction**:
   - $\Gamma_i = \Gamma[p \mapsto (D\langle S_i^+ \rangle, \text{mut}, \text{Owned}, \text{sec}, v)] \cup \text{bind}(P_i, D\langle S_i^+ \rangle)$
   - $\Phi_i^{\text{pre}} = \Phi \land \bigwedge_{j < i} \neg \text{arm\_cond}(P_j, g_j, p^{(v)}) \land \text{pat\_cond}(P_i, p^{(v)})$
   - Type-check pure guard $g_i$ under $(\Gamma_i, \Phi_i^{\text{pre}})$ yielding `Bool` with $\varepsilon = \langle\rangle$.
   - Type-check arm body $e_i$ under $(\Gamma_i, \Phi_i^{\text{pre}} \land \llbracket g_i \rrbracket)$ yielding $T_{\text{arm}}$.

$$\frac{
\begin{array}{c}
\Gamma(p) = (D\langle S \rangle, \text{mut}, \text{Owned}, (c, \iota), v) \qquad c = \text{Public} \\
\forall i \in 1..n:\; S_i^+ = \text{states\_matched}(P_i) \cap S \neq \emptyset \qquad \Gamma_i = \Gamma[p \mapsto D\langle S_i^+ \rangle] \cup \text{bind}(P_i) \\
\Delta; \Gamma_i; \Phi_i^{\text{pre}}; \Sigma; 't \vdash_{Z_A} g_i : \text{Bool} \;!\; \text{Never} \;\text{with}\; \langle\rangle \\
\Delta; \Gamma_i; \Phi_i^{\text{pre}} \land \llbracket g_i \rrbracket; \Sigma; 't \vdash_Z e_i : T \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma_i'; \Phi_i' \\
\text{Exhaustive}_{\text{SMT}}(\Phi, S, \{(P_i, g_i)\}_{i=1}^n)
\end{array}
}{\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z \text{match } p\; \{\, P_i \text{ when } g_i \Rightarrow e_i \,\} : T \;!\; E \;\text{with}\; \varepsilon \dashv \bigsqcup_i^{\text{live}} \Gamma_i'; \bigvee_i^{\text{live}} \Phi_i'} \quad \text{[T-MATCH-TYPESTATE-NARROW]}$$

#### Key Invariants of `[T-MATCH-TYPESTATE-NARROW]`
1. **Zero Borrow-Checker Conflict Between `p` and `order.ship(...)`**:
   In Rust, `if let Order::Paid(p) = &mut order { order.ship(...) }` fails the borrow checker because `p` holds a borrow of `order`. In Gift v1.0's MVS-2A model, `p` is an immutable **value projection** (copied if `Copy`, or `CowArc` reference-counted if heap-backed). Calling `order.ship(tracking)` mutates/transitions `order` via `var` (creating a new state value or mutating in-place when `p` is no longer live), with **zero lifetime annotations and zero aliasing conflict**.
2. **Mode-3 `StaleView<D<S>>` Preservation (`TS-CPS-2` Interop)**:
   If `order : StaleView<Order<_>>` (after a `PersistedCps` `yield`), `match order { .Paid(p) => ... }` narrows `order` to `StaleView<Order<Paid>>` (preserving $\iota = \text{StaleView}$!). Reading `order.payment_id` or `p.amount` succeeds, while calling a mutating transition `order.ship(...)` is still statically rejected (`E-STATE-STALE-MUTATION`) until `Order.reload` or `Order.verify_version`.
3. **Post-`match` Join ($\bigsqcup^{\text{live}}$)**:
   Diverging arms (`fail`, `return`, `break`, `continue`) are excluded from the post-`match` join. If every non-diverging arm transitions `var order` to `Order<Shipped>`, then after the `match` expression, `order` automatically has type `Order<Shipped>`! If arms end in different states `{Shipped}` and `{Cancelled}`, `order` joins to `Order<Shipped | Cancelled>`.

### 2.3 Flow-Sensitive `is` & Boolean Algebra Narrowing

The `is` operator (`e is Pat`) returns `Bool`, and simultaneously emits **two** output refinements—a **true-branch refinement** $(\Gamma^+, \Phi^+)$ and a **false-branch refinement** $(\Gamma^-, \Phi^-)$—using occurrence typing:

$$\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e : \text{Bool} \;\leadsto\; (\Gamma^+, \Phi^+) \mid (\Gamma^-, \Phi^-)$$

#### Core Boolean Flow Rules

1. **`[T-IS-PLACE]`** (Pattern test on place $p : D\langle S \rangle$ or ADT $p : \Sigma_k K_k(T_k)$):
   - $(\Gamma^+, \Phi^+) = \big(\Gamma[p \mapsto \text{narrow}^+(T_p, P)] \cup \text{bind}(P),\; \Phi \land \text{pat\_cond}(P, p^{(v)})\big)$
   - $(\Gamma^-, \Phi^-) = \big(\Gamma[p \mapsto \text{narrow}^-(T_p, P)],\; \Phi \land \neg \text{pat\_cond}(P, p^{(v)})\big)$
   - Note: For a refutable pattern with sub-patterns like `.Paid({ amount: 0.00 })`, $\text{narrow}^-(D\langle S \rangle, P)$ does **not** remove `Paid` from $S$ (because `order` could still be `.Paid` with `amount != 0.00`!). State removal in $\text{narrow}^-$ occurs **only** when the sub-pattern is irrefutable for that state (e.g., `.Paid`, `.Paid(_)`, `.Paid(p)`). However, $\Phi^-$ **always** records the exact negation $\neg(\text{state}(p^{(v)}) = \text{Paid} \land p^{(v)}.\text{amount} = 0.00)$!

2. **`[T-AND-FLOW]`** (Left-to-right short-circuit propagation for `e1 && e2`):
   - Check `e1` under $(\Gamma, \Phi) \leadsto (\Gamma_1^+, \Phi_1^+) \mid (\Gamma_1^-, \Phi_1^-)$.
   - Check `e2` under **$ (\Gamma_1^+, \Phi_1^+) $** $\leadsto (\Gamma_2^+, \Phi_2^+) \mid (\Gamma_2^-, \Phi_2^-)$.
   - Result:
     - **True branch**: $(\Gamma_2^+, \Phi_2^+)$ — both `e1` AND `e2` hold!
     - **False branch**: $(\Gamma_1^- \sqcup \Gamma_2^-,\; \Phi \land (\neg \Phi_1^+ \lor \neg \Phi_2^+))$ — exact De Morgan dual!

3. **`[T-OR-FLOW]`** (Left-to-right short-circuit propagation for `e1 || e2`):
   - Check `e1` under $(\Gamma, \Phi) \leadsto (\Gamma_1^+, \Phi_1^+) \mid (\Gamma_1^-, \Phi_1^-)$.
   - Check `e2` under **$ (\Gamma_1^-, \Phi_1^-) $** $\leadsto (\Gamma_2^+, \Phi_2^+) \mid (\Gamma_2^-, \Phi_2^-)$.
   - Result:
     - **True branch**: $(\Gamma_1^+ \sqcup \Gamma_2^+,\; \Phi \land (\Phi_1^+ \lor \Phi_2^+))$.
     - **False branch**: $(\Gamma_2^-, \Phi_2^-)$ — both `e1` AND `e2` are false!
   - **Binding Disjunction Safety (`E-SYN-IS-BINDING-DISJUNCT`)**: If `e1` introduces pattern bindings $\text{bv}(e_1) \neq \emptyset$ and `e2` does not bind the exact same names with identical types, bindings from `e1`/`e2` cannot escape `||` into the `then`-branch (rejected statically with `E-SYN-IS-BINDING-DISJUNCT`).

4. **`[T-NOT-FLOW]`** (Negation `!e`):
   - Swaps true and false refinements: $(\Gamma^-, \Phi^-) \mid (\Gamma^+, \Phi^+)$, dropping any pattern bindings introduced inside `e` (`E-SYN-IS-BINDING-DISJUNCT` if referenced).

5. **`[T-PRED-SMT]`** (Pure SMT-decidable comparison `e1 > e2`, `e1 == e2`, etc.):
   - Emits $(\Gamma, \Phi \land \llbracket e \rrbracket) \mid (\Gamma, \Phi \land \neg \llbracket e \rrbracket)$.

#### Example: Simultaneous Typestate + SMT Narrowing in `if`

```gift
if order is .Paid && order.amount > 0.00 {
  // 1. `order is .Paid` narrows Γ(order) to `Order<Paid>` BEFORE `order.amount` is type-checked!
  // 2. `order.amount > 0.00` adds `order_0.amount > 0.00` to Φ.
  // 3. Inside this block:
  //      - `order.ship(tracking)` type-checks (requires Order<Paid>)
  //      - `allocate_fee(order.amount)` satisfies `when amount > 0.00` by SMT with ZERO runtime check!
  let fee = compute_positive_fee(order.amount)
  order.ship(tracking)
} else {
  // Here Φ contains `¬(state(order_0) == Paid ∧ order_0.amount > 0.00)`
  log_unready(order.id)
}
```

### 2.4 `when <cond> else <diverging_expr>` — Zero-Pyramid Dual Narrowing

To eliminate rightward drift ("pyramid of doom") while maintaining 100% formal precision, Gift v1.0 generalizes `when ... else` statements across all function bodies and `design` `on` handlers:

```gift
fn capture_and_ship(var order: Order<_>, tracking: TrackingCode) -> Order<Shipped> ! OrderErr with Db {
  when order is .Paid && order.amount > 0.00 else fail .NotPaidOrZero
  // From this line to the end of the block:
  //   - Γ(order) = Order<Paid>
  //   - Φ ⊢ state(order_0) == Paid ∧ order_0.amount > 0.00
  let receipt = issue_positive_receipt(order.amount)   // SMT-discharged: amount > 0.00!
  order.ship(tracking)                                 // Typestate-discharged: Order<Paid>!
}
```

#### Formal Typing Rule `[T-WHEN-ELSE-STMT]`

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z e_{\text{cond}} : \text{Bool} \;\leadsto\; (\Gamma^+, \Phi^+) \mid (\Gamma^-, \Phi^-) \\
\Delta; \Gamma^-; \Phi^-; \Sigma; 't \vdash_Z e_{\text{else}} : \text{Never} \;!\; E \;\text{with}\; \varepsilon \\
\Delta; \Gamma^+; \Phi^+; \Sigma; 't \vdash_Z s_{\text{rest}} : T \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma'; \Phi'
\end{array}
}{\Delta; \Gamma; \Phi; \Sigma; 't \vdash_Z \text{when } e_{\text{cond}} \text{ else } e_{\text{else}};\; s_{\text{rest}} : T \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma'; \Phi'} \quad \text{[T-WHEN-ELSE-STMT]}$$

- **Mandatory Divergence**: If $e_{\text{else}}$ does not have type `Never` (i.e., it is not `fail ...`, `return ...`, `break`, `continue`, or a call returning `Never`), `P1.0` emits `E-TYP-WHEN-ELSE-NON-DIVERGING`.
- **Negative Environment Available in `else`**: Notice that $e_{\text{else}}$ is checked under $(\Gamma^-, \Phi^-)$! Thus `when order is .Paid else fail .UnexpectedState(order.state_tag())` knows inside the `else` branch that `order` is NOT `.Paid`!
- **Pattern Bindings in `when`**: `when order is .Paid(p) && p.amount > 0.00 else fail .NotPaid` binds `p` for the entire remainder of the enclosing block `s_rest`, strictly in lexical scope.

---

## 3. Track 2: Unambiguous Coexistence of 1-Level `_` Placeholder Lambdas & Pratt `x => expr`

### 3.1 Root Cause of Scala's `_` Ambiguity

In Scala, `_` desugaring lifts to the "minimal enclosing expression" using ad-hoc syntactic heuristics that interact unpredictably with method chaining, nested calls, and operator precedence:
- Does `f(g(_))` mean `x => f(g(x))` or `f(x => g(x))`?
- Does `xs.map(_.items.filter(_ > 0))` bind both `_`s to the same lambda or two nested lambdas?
- Does `xs.filter(_.a > 0 && _.b > 0)` mean one parameter used twice, or a 2-argument lambda?

Gift v1.0 eliminates **100%** of these ambiguities by enforcing a single, type-independent, 1-level syntactic law in pass `P0.5` (AST elaboration, prior to type inference).

### 3.2 The `ArgScope` 1-Level Placeholder Law

**Definition 3.1 (Placeholder Scope Root $\mathcal{S}_{\text{root}}$).**
An expression node $e$ is a **Placeholder Scope Root** iff $e$ is:
1. A direct argument expression `Arg` of a function call, method call, or pipeline stage: `f(..., e, ...)` or `x |> f(..., e, ...)` (including named arguments `f(pred = e)`); OR
2. The immediate RHS of a `let`/`var` binding with an explicit function type annotation: `let pred: fn(Order) -> Bool = e`; OR
3. A direct element of an array/tuple/record literal whose immediately enclosing syntactic context is a field/element expecting a function (only at depth 0 of that element).

**Definition 3.2 (Transparent vs. Barrier AST Nodes inside an `ArgScope`).**
Starting from a Placeholder Scope Root $e$, traverse downward to collect free `_` leaves:
- **Transparent nodes** (do NOT introduce a new `ArgScope`; `_` propagates upward through them):
  - Field/tuple projection (`e.f`, `e.0`)
  - Indexing (`e[i]`, where `i` is a transparent sub-expression; note `i` itself cannot contain a nested call with `_`)
  - Unary/binary operators (`!e`, `-e`, `+`, `-`, `*`, `/`, `%`, `+?`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`, `??`, `..`, `..=`, `is`, `as`)
  - Postfix `?` (`_.parse()?`)
  - Grouping parentheses `(e)`
  - Method call **receiver** position (`_.tags.contains("vip")` — `_` is in the receiver of `.contains`, while `"vip"` is a separate `ArgScope`!)
- **Hard Scope Barriers** (strictly stop upward propagation of `_`):
  - Any inner call argument `g(..., inner_arg, ...)` — `inner_arg` is its **own** `ArgScope`!
  - Any explicit Pratt lambda `x => body` — `body` is inside an explicit binder, NOT a placeholder scope.
  - Any block `{ ... }`, `if`, `match`, `for`, `while`, `parallel`, `race`, `with` — `_` is forbidden as a placeholder across multi-statement control blocks (`E-SYN-PLACEHOLDER-CONTROL-BARRIER`).

**Definition 3.3 (The Anti-Nesting Invariant — `E-SYN-NESTED-PLACEHOLDER`).**
Let $\text{has\_ph}(e)$ be true iff `ArgScope` root $e$ directly binds at least one `_` placeholder (via transparent paths).
Then for **every** `ArgScope` root $e$:
$$\text{has\_ph}(e) \implies \forall e' \subsetneq e \text{ such that } e' \text{ is an inner } \text{ArgScope} \text{ root}:\; \neg \text{has\_ph}(e')$$

In plain English: **A `_`-placeholder lambda may NEVER contain another `_`-placeholder lambda anywhere inside its lexical subtree.**

### 3.3 Exact Deterministic Desugaring Function $\mathcal{D}_{\_}(e)$

For any `ArgScope` root $e$ containing $k \ge 1$ transparent `_` occurrences, numbered in strict left-to-right AST pre-order as $\_^{(1)}, \dots, \_^{(k)}$:

1. **Check Anti-Nesting**: If any proper descendant `ArgScope` root $e' \subsetneq e$ also has $\text{has\_ph}(e')$, **immediately emit `E-SYN-NESTED-PLACEHOLDER`** (pointing to both the outer `_` and inner `_`, with a `MachineApplicable` quick-fix rewriting the outer lambda to explicit Pratt `x => ...`).
2. **Synthesize Fresh Pratt Lambda**:
   $$\mathcal{D}_{\_}(e) \;=\; \big(\text{\_\_p}_0, \dots, \text{\_\_p}_{k-1}\big) \;\Rightarrow\; e\big[\_^{(1)} \mapsto \text{\_\_p}_0,\; \dots,\; \_^{(k)} \mapsto \text{\_\_p}_{k-1}\big]$$
3. **Arity Enforcement at Type-Check (`P1.0`)**:
   - Each `_` is a **distinct** positional parameter (never implicitly unified to the same parameter).
   - If the expected function type has arity $m \neq k$, `P1.0` emits `E-TYP-PLACEHOLDER-ARITY`. In particular, if $m = 1$ and $k \ge 2$ (e.g., `orders |> filter(_.total > 100.00 && _.currency == .Usd)`), the diagnostic specifically explains that two `_` placeholders create a 2-argument lambda and provides a `MachineApplicable` fix to `o => o.total > 100.00 && o.currency == .Usd`!
   - If `_` appears in `f(g(_))`, `ArgScope` binds `_` to `g`'s argument slot (`f(g((__p0) => __p0))`). If `g` does not accept a `fn(A) -> B`, `P1.0` emits `E-TYP-PLACEHOLDER-SCOPE-MISMATCH` with a `MachineApplicable` fix to `f(x => g(x))`!

### 3.4 Complete Truth Table of `_` vs `x => expr` Coexistence

| Gift v1.0 Expression | Valid? | Exact Desugaring / Diagnostic |
| :--- | :---: | :--- |
| `orders \|> filter(_.total > 100.00) \|> map(_.id)` | **Yes** | `map(filter(orders, __p0 => __p0.total > 100.00), __p0 => __p0.id)` |
| `orders \|> filter(_.tags.contains("vip"))` | **Yes** | `filter(orders, __p0 => __p0.tags.contains("vip"))` (receiver is transparent) |
| `nums \|> fold(0, _ + _)` | **Yes** | `fold(nums, 0, (__p0, __p1) => __p0 + __p1)` (2-arg lambda matches `fold`) |
| `orders \|> filter(o => o.total > 100.00 && o.currency == .Usd)` | **Yes** | Explicit Pratt lambda; reuses `o` twice cleanly |
| `orders \|> map(o => o.items \|> filter(_.qty > 5))` | **Yes** | Outer uses explicit `o =>`, inner uses 1-level `_`; **zero nested `_`!** |
| `orders \|> filter(_.items \|> any(_.qty > 5))` | **No** | **`E-SYN-NESTED-PLACEHOLDER`** — quick-fix: `o => o.items \|> any(_.qty > 5)` |
| `orders \|> filter(_.total > 100.00 && _.currency == .Usd)` | **No** | **`E-TYP-PLACEHOLDER-ARITY`** (2 `_`s vs 1-arg `filter`) — quick-fix: `o => ...` |
| `orders \|> map(format_id(_))` (where `format_id: fn(Order) -> Text`) | **No** | **`E-TYP-PLACEHOLDER-SCOPE-MISMATCH`** (`_` binds to `format_id`, not `map`) — quick-fix: `o => format_id(o)` (or just `orders \|> map(format_id)` eta-reduced!) |
| `orders \|> filter({ let x = _.total; x > 100.00 })` | **No** | **`E-SYN-PLACEHOLDER-CONTROL-BARRIER`** — use explicit `o => { ... }` |

**Theorem 3.1 (Uniqueness & Linear-Time Decidability of Placeholder Elaboration).**
*For every syntactically valid Gift v1.0 program $P$ of AST size $N$, $\mathcal{D}_{\_}(P)$ either produces a unique Core Pratt-lambda AST or rejects with `E-SYN-NESTED-PLACEHOLDER` / `E-SYN-PLACEHOLDER-CONTROL-BARRIER` in strictly $O(N)$ time, with zero type-inference feedback and zero ambiguity.*

*Proof:* Every `_` leaf has a unique path to the AST root. The first `ArgScope` root encountered along this upward path is uniquely determined by syntax alone (Definition 3.1). Because Definition 3.2 defines a strict partition of AST node kinds into transparent vs. barrier nodes, the upward walk stops deterministically at either the unique nearest `ArgScope` root or a barrier node. A single bottom-up pass computes $\text{has\_ph}(n) \in \{\text{false}, \text{true}\}$ and $\text{contains\_inner\_ph}(n) \in \{\text{false}, \text{true}\}$ per node in $O(1)$ per node; if any `ArgScope` root has $\text{has\_ph}(n) \land \text{contains\_inner\_ph}(n)$, `E-SYN-NESTED-PLACEHOLDER` is raised. Total work is $O(N)$. $\blacksquare$

### 3.5 Pipeline `|>` Fusion Across All 4 Backends

Both `_` placeholders and explicit `x => expr` lambdas desugar to identical Core $\lambda_{\text{Gift}}$ v2 $\lambda^Z$ nodes before `P3.5` (`RelPlan` / `BoundedFold` fusion):
- **Zone A (`core_m0`)**: `orders |> filter(_.total > 100.00) |> map(_.id)` fuses into a single zero-allocation `BoundedFold` state machine with zero intermediate slices and zero heap closures.
- **Zone B (`RelPlan` — Postgres / DuckDB / Tantivy)**: `db.orders |> filter(_.total > 100.00) |> map(_.id)` compiles directly to `SELECT id FROM orders WHERE total > 100.00 AND tenant_id = $1` (with mandatory `FORCE ROW LEVEL SECURITY` / pre-RRF tenant filtering).

---

## 4. Track 3: Deep Record/Tuple Updates, Slice/Or-Patterns & SMT-Integrated Maranget Exhaustiveness

### 4.1 Deep Record & Tuple Updates (`{ ..order, shipping.zip: new_zip, items[0].qty: 2 }`)

#### 4.1.1 Unified Lens-Path Syntax & Static Laws

Gift v1.0 supports arbitrarily deep functional updates on records, nested tuples, arrays, slices, and maps using a single uniform `{ ..base, path_1: val_1, ..., path_k: val_k }` expression:

```gift
let updated = {
  ..order,
  shipping.zip: new_zip,
  items[0].qty: 2,
  bounds.0: min_price,
}
```

And for top-level tuples:
```gift
let next_pair = { ..pair, .1: pair.1 +? 1 }
```

**Static Well-Formedness Laws:**
1. **Path Prefix Disjointness (`E-SYN-OVERLAPPING-UPDATE-PATH`)**:
   For any two update paths $\pi_i, \pi_j$ ($i \neq j$) in the same update literal, neither $\pi_i$ nor $\pi_j$ may be a prefix of (or equal to) the other:
   $$\neg(\pi_i \preceq \pi_j) \land \neg(\pi_j \preceq \pi_i)$$
   - Example rejected: `{ ..order, shipping: new_ship, shipping.zip: "94107" }` $\to$ `E-SYN-OVERLAPPING-UPDATE-PATH`.
   - For dynamic index segments `items[i].qty: 2, items[j].qty: 3`: in Zone A/B, if `i` and `j` are not provably distinct ($\Phi \not\vdash_{\text{SMT}} i \neq j$), they are evaluated sequentially left-to-right on the updated copy; identical literal indices `items[0].qty: 2, items[0].qty: 3` are statically rejected (`E-SYN-OVERLAPPING-UPDATE-PATH`).
2. **Bounds Safety on `[idx]` Segments**:
   Every indexed segment `arr[idx]` in a deep update requires either:
   - Static SMT proof $\Phi \vdash_{\text{SMT}} 0 \le \text{idx} < \text{len}(\text{arr})$ (zero runtime bounds check!), OR
   - An explicit fallible context where `arr[idx]` is checked prior via `when idx < arr.len() else fail .IndexOutOfBounds`. Unchecked out-of-bounds indexing in Zone A is rejected (`E-VER-INDEX-BOUNDS`).
3. **Typestate & Refinement Invariant Preservation**:
   - Updating `order : Order<Paid>` produces `Order<Paid>` iff every updated root field belongs to `Order`'s common fields or `Paid`'s state payload (updating a field of another state is a type error `E-TYP-FIELD-NOT-IN-STATE`).
   - If the updated type `T` (or any intermediate nested record type along $\pi_i$) carries a `type ... when <inv>` refinement, `P6` automatically emits an SMT proof obligation verifying `<inv>` holds for the updated value!

#### 4.1.2 MVS-2A Zero-Copy In-Place Lowering (`rc == 1` Theorem)

Rather than allocating $O(d \cdot k)$ temporary copies for nested updates, `gift-memir` (`P4`) compiles `{ ..base, π_1: v_1, ..., π_k: v_k }` into a **Trie of Lens Updates** and applies MVS-2A uniqueness lowering:

```text
// Conceptual L1-MemIR Lowering (Pure Design IR, Zero Rust Implementation)
// Source: let updated = { ..order, shipping.zip: new_zip, items[0].qty: 2 }

// Step 1: Evaluate all RHS expressions (and index expressions) left-to-right BEFORE mutating `order`
//         so expressions like `{ ..order, items[0].qty: order.items[0].qty +? 1 }` read pre-update values!
t_zip  = eval(new_zip)
t_idx0 = eval(0)
t_qty  = eval(2)

// Step 2: Ownership-Aware Root Acquisition (MVS-2A)
//   Case A (Static Unique / Last-Use Move — ALWAYS true for Zone A stack values & dead-after-update locals):
//     `base_mut = move_unique(order)`          // 0 clones, 0 refcount checks, 0 heap allocs!
//   Case B (Dynamic Shared `CowArc` — when `order` is live after update or passed by shared value):
//     `base_mut = cow_make_mut(order)`         // O(1) in-place if rc == 1; shallow 1-level clone if rc > 1
//
// Step 3: Recursive Trie-Guided Spine Descent
base_mut.shipping -> cow_make_mut -> .zip = t_zip
base_mut.items    -> cow_make_mut -> [t_idx0] -> cow_make_mut -> .qty = t_qty

updated = freeze(base_mut)
```

**Theorem 4.1 (MVS-2A Zero-Copy In-Place Lowering & Referential Transparency).**
1. **Zero-Copy Uniqueness**: If `order` and every intermediate `CowArc` node along the update trie have reference count `rc == 1` (or are statically unique stack values in Zone A `core_m0`), `{ ..order, π_1: v_1, ..., π_k: v_k }` performs **0 heap allocations and 0 structural copies**, executing identically to hand-written in-place field writes.
2. **Minimal $O(d)$ Path Copying When Shared**: If `order` remains live (`rc > 1`), only the nodes strictly on the trie paths from root to updated leaves are shallow-copied; all untouched sibling fields and array elements remain structurally shared.
3. **Loop CoW Guard**: If `P4` detects a `CowArc` update of a shared (`rc > 1` or loop-invariant-aliased) root inside a `for`/`while` loop, it emits `W-MEM-COW-QUADRATIC` with a `MachineApplicable` fix to bind `var` and mutate in-place.
4. **Value-Semantic Equivalence**: Because all RHS values are evaluated prior to Step 2 and mutations occur strictly on `rc == 1` nodes, the observable behavior is 100% indistinguishable from pure immutable functional copying (preserving M0-ANF purity and SMT reasoning). $\blacksquare$

### 4.2 `Pat as name`, Or-Patterns, and Zero-Alloc Slice Patterns

#### 4.2.1 `Pat as name` (Zero-`@` Whole-Value Binding)
- Syntax: `PatOr "as" LowerIdent` (allowed at top-level and inside nested sub-patterns).
- Semantics: Matches `PatOr` against value $v$ and binds `name` to $v$ with its **narrowed** type!
  ```gift
  match order {
    .Paid({ total, .. }) as paid_order when total > 1000.00 => {
      // `paid_order : Order<Paid>` (narrowed!), `total : Money<Usd>`
      flag_high_value(paid_order.id, total)
      paid_order.ship(priority_code)
    }
    ...
  }
  ```
- Under MVS-2A, `paid_order` shares `order` with zero heap copy (`CowArc` refcount bump or stack copy for `Copy` types).

#### 4.2.2 Arbitrary-Depth Or-Patterns (`P1 | P2`)
- **Binding Equivalence Law (`E-TYP-OR-PAT-BINDING-MISMATCH`)**:
  For every `P1 | P2`, the set of bound variables must be identical ($\text{bv}(P_1) = \text{bv}(P_2)$) and every shared variable $x$ must unify to the exact same type $\tau_1(x) = \tau_2(x)$ and security label $\text{sec}_1(x) = \text{sec}_2(x)$.
- **Typestate Union Narrowing**:
  Matching `.Pending | .Reviewing` on `order : Order<_>` narrows `order` to `Order<Pending | Reviewing>`, exposing all fields common to `Pending` and `Reviewing` and permitting any `on` transition whose `from` set is a superset of `{Pending, Reviewing}` (e.g., `on cancel() from Pending | Reviewing -> Cancelled`).

#### 4.2.3 Zero-Alloc Slice & Fixed-Array Patterns (`[first, ..middle, last]`)
- **Single-Rest Law (`E-SYN-MULTIPLE-SLICE-REST`)**: At most one `..` or `..ident` rest element may appear inside a single `[ ... ]` slice pattern.
- **Zero-Alloc `Slice<T>` Sub-View**:
  For a slice/vector/array `xs` matched against `[p_0, ..., p_{a-1}, ..mid, q_0, ..., q_{b-1}]`:
  - **Runtime lowering**: Zero heap allocation! `mid` lowers to a borrowed zero-copy sub-slice `&xs[a .. xs.len() - b]` (Zone A `core_m0` compliant, 0 bytes allocated).
  - **Exact SMT Length Injection**: Automatically injects into $\Phi$:
    $$\text{len}(\text{xs}) \ge a + b \;\land\; \text{len}(\text{mid}) = \text{len}(\text{xs}) - (a + b) \;\land\; \forall k < a.\, \text{xs}[k] = p_k \;\land\; \forall j < b.\, \text{xs}[\text{len}(\text{xs}) - b + j] = q_j$$
  - **Fixed-Size Array `[T; N]` Exactness**: When matching on `[T; N]` (const length $N$), a pattern with $a + b > N$ is statically flagged as unreachable (`W-TYP-UNREACHABLE-ARM`), and a pattern `[a, b]` on `[I64; 2]` is proven 100% exhaustive with no `_` fallback!

### 4.3 SMT-Parametric Maranget Exhaustiveness & Redundancy Algorithm

Standard Maranget (2007) usefulness $\mathcal{U}(P, \vec{q})$ is purely structural and treats any guarded arm `P when g => e` as potentially failing—forcing developers to write dead `_ => unreachable!()` arms for mathematically complete guarded partitions. Gift v1.0 elevates Maranget's algorithm to **SMT-Parametric Usefulness $\mathcal{U}_{\text{SMT}}(P, \vec{q}; \Phi)$**.

#### 4.3.1 Guard Purity & Stratification Law (`E-TYP-IMPURE-MATCH-GUARD`)
Every match arm guard `when g` MUST have:
- Type `Bool`,
- Empty effect row $\varepsilon = \langle\rangle$ and non-failing error type `! Never` (cannot perform I/O, mutate `var` places, or use `?`/`fail`),
- Public confidentiality ($c = \text{Public}$; branching on `Secret<T>` is rejected via `E-SEC-SECRET-BRANCH`).

This guarantees that guards are mathematically referentially transparent predicates safe to evaluate in any decision-tree order and safe to translate directly into SMT formulas $\llbracket g \rrbracket$.

#### 4.3.2 Formal Algorithm: $\mathcal{U}_{\text{SMT}}(P, \vec{q}; \Phi)$

A pattern matrix $P$ consists of $m$ guarded rows $(\vec{p}_1, g_1), \dots, (\vec{p}_m, g_m)$ of width $n$ (unguarded arms have $g_i \equiv \text{true}$). Given an ambient SMT path condition $\Phi$ (inherited from enclosing `if`/`when`/`spec` clauses and type refinements):

1. **Base Case ($n = 0$, empty pattern vector $\vec{q} = ()$)**:
   - All structural constructors for this decision-tree leaf have been matched by the surviving rows $g_1, \dots, g_r$ under accumulated structural path condition $\Phi_{\text{leaf}} = \Phi \land \Phi_{\text{struct}}$.
   - **Usefulness / Missing-Case Check**:
     $$\mathcal{U}_{\text{SMT}}(P, (); \Phi_{\text{leaf}}) \;=\; \text{SAT}\!\left(\Phi_{\text{leaf}} \;\land\; \bigwedge_{i=1}^{r} \neg \llbracket g_i \rrbracket\right)$$
     - If **UNSAT**: The leaf is **100% covered**! No missing case exists.
     - If **SAT**: The SMT solver returns a concrete witness model $M \models \Phi_{\text{leaf}} \land \bigwedge_{i=1}^{r} \neg \llbracket g_i \rrbracket$, which is lifted back into a concrete Gift v1.0 missing-pattern counterexample!
2. **Structural Specialization ($n \ge 1$)**:
   - **Constructor Column**: Partition rows by head constructor $c_k \in \Sigma$ (ADT variants, `Bool`, finite ranges, `design` states $S$ restricted to the currently narrowed state set $S \subseteq \mathcal{S}_D$, or slice length classes $\{0, 1, \dots, L_{\max}-1, \ge L_{\max}\}$).
   - For each constructor $c_k$ of arity $a_k$, specialize matrix $\mathcal{S}(c_k, P)$ and strengthen $\Phi_{\text{struct}}$ with $\text{tag}(x_0) = c_k$ (and for slice length class $\ell$, $\text{len}(x_0) = \ell$ or $\text{len}(x_0) \ge L_{\max}$).
   - **Or-Pattern Expansion**: Expand $(P_1 \mid P_2, g)$ into two adjacent matrix rows $(P_1, g)$ and $(P_2, g)$ preserving identical guard $g$.
   - **Wildcard / Binding / `as`-Pattern**: Record equality $x_{\text{bind}} = x_0$ in $\Phi_{\text{struct}}$ so guard predicates referencing bound variables resolve cleanly in SMT!
3. **Exhaustiveness & Redundancy Queries**:
   - **Exhaustiveness**: A `match` is exhaustive iff $\neg \mathcal{U}_{\text{SMT}}(P, (\_, \dots, \_); \Phi_{\text{ambient}})$.
   - **Arm Redundancy (`W-TYP-UNREACHABLE-ARM`)**: Arm $k$ is unreachable iff $\neg \mathcal{U}_{\text{SMT}}(P_{1..k-1}, \vec{p}_k; \Phi_{\text{ambient}} \land \llbracket g_k \rrbracket)$.
4. **Honest Decidability Boundary (Law 11 — Zero Solver Hangs)**:
   - Each leaf SMT query runs under `[limits.smt.guard_timeout_ms]` (configurable in `gift.toml`, default `250ms` in IDE / `2000ms` in CI).
   - If the solver returns `UNKNOWN` or times out (e.g., nonlinear `QF_NIA` guard outside PolyCone), $\mathcal{U}_{\text{SMT}}$ **soundly degrades** to conservative Maranget (treating the undecidable guard as opaque), emits `W-VER-GUARD-SMT-INCOMPLETE`, and requests a fallback arm or `spec` lemma. **Zero false proofs are ever possible.**
5. **Wall 2 `GFC1 v2` Zero-Opcode Compatibility (Law 12)**:
   - Every UNSAT exhaustiveness proof is recorded as a standard `GFC1 v2` Alethe/UNSAT proof obligation proving the generated decision tree's default-unreachable leaf is dead ($\Phi_{\text{leaf}} \land \bigwedge \neg g_i \implies \bot$). Wall 2 `gift-verifier` checks it using its existing 3 primitives with **`+0` new Wall 2 opcodes**.

#### Example: SMT-Exhaustive Guard Partition & Slice Length Partition

```gift
// 1. Numeric guard partition — 100% exhaustive, ZERO `_` fallback needed!
fn classify_delta(delta: Decimal<2>) -> Direction {
  match delta {
    d when d < 0.00  => .Debit,
    0.00             => .Flat,
    d when d > 0.00  => .Credit,
  }
}

// 2. Slice pattern partition — 100% exhaustive by slice length classes {0, 1, >=2}!
fn summarize_legs(legs: Slice<Leg>) -> Summary {
  match legs {
    []                   => .Empty,
    [only]               => .Single(only),
    [first, ..mid, last] => .Multi(first, mid.len(), last),
  }
}
```

---

## 5. Cross-Feature Interaction Matrix (Zero-Collision Verification)

| Feature Pair | Interaction Rule & Invariant | Enforcing Pass / Code |
| :--- | :--- | :--- |
| **`match`/`is`/`when` $\times$ `PersistedCps` (`StaleView`)** | Matching/narrowing a `StaleView<D<S>>` yields `StaleView<D<S'>>`. State-specific field reads are allowed; mutating `on` transitions remain banned until `D.reload` / `D.verify_version`. | `P2.0` / `E-STATE-STALE-MUTATION` |
| **`match`/`is`/`when` $\times$ Mode-3 `Secret<T>`** | Branching, pattern-matching, or guarding on a `Secret<T>` value (including `is` and `when` guards) is statically forbidden outside `std.crypto.ct` to preserve constant-time TINI. | `P2.5` / `E-SEC-SECRET-BRANCH` |
| **`_` Placeholder $\times$ `RelPlan` (`\|>` Queries)** | `_` desugars in `P0.5` to standard Pratt lambdas before `RelPlan` lifting, so `db.orders \|> filter(_.total > 100.00) \|> map(_.id)` compiles identically across Postgres, DuckDB, Tantivy, and Zone A `BoundedFold`. | `P0.5` $\to$ `P3.5` |
| **Deep Updates $\times$ `design` & `conserves`** | `{ ..self, ... }` inside `design` `on` handlers preserves `self`'s typestate and feeds updated fields directly into `spec conserves` / `spec must` SMT obligations. | `P2.0` + `P6` |
| **Slice Patterns $\times$ Zone A `core_m0`** | `[first, ..middle, last]` binds `middle` to a zero-alloc borrowed `Slice<T>` view; 0 heap allocations, strictly within stack bound. | `P4` (`gift-memir`) |
| **`when` Guards $\times$ `fail` / `?` / Effects** | `match` arm guards `when g` must be pure (`! Never with <>`); using `?`, `fail`, or effects inside a `match` guard is rejected (`E-TYP-IMPURE-MATCH-GUARD`). Statement guards `when cond else fail e` allow effects in both `cond` and `else` (only pure sub-predicates of `cond` enter $\Phi$). | `P1.0` / `E-TYP-IMPURE-MATCH-GUARD` |
| **`is` Narrowing $\times$ `var` Reassignment** | Mutating `var x` increments SSA version $x^{(v)} \to x^{(v+1)}$, invalidating stale $\Phi$ predicates over $x^{(v)}$ and updating $\Gamma(x)$ to the new type/state. Zero unsound narrowing. | `P1.0` + `P6` |

---

## 6. Normative Diagnostic Specification (`gift.diag.v1` Delta)

All new and refined diagnostics conform strictly to the `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` orthogonal namespace partition and `gift.diag.v1` NDJSON schema:

| Code | Pass | Severity | `spec_immutable` | Trigger & `MachineApplicable` Fix |
| :--- | :---: | :---: | :---: | :--- |
| **`E-SYN-NESTED-PLACEHOLDER`** | `P0.5` | `error` | `false` | A `_` placeholder appears inside an inner `ArgScope` within the lexical subtree of another `_` placeholder lambda (e.g., `filter(_.items \|> any(_.qty > 5))`). Quick-fix rewrites outer `_` lambda to explicit `x => ...`. |
| **`E-SYN-PLACEHOLDER-CONTROL-BARRIER`** | `P0.5` | `error` | `false` | A `_` placeholder is used inside a block `{ ... }`, `if`, `match`, or loop inside an `ArgScope`. Quick-fix rewrites to explicit `x => ...`. |
| **`E-SYN-IS-BINDING-DISJUNCT`** | `P0.5` | `error` | `false` | A pattern binding introduced by `is` is used across `\|\|` (without identical binding on both sides) or inside `!`. |
| **`E-SYN-OVERLAPPING-UPDATE-PATH`** | `P0.5` | `error` | `false` | Two update paths in `{ ..base, ... }` overlap (`π_i ⪯ π_j`, e.g. `shipping` and `shipping.zip`). |
| **`E-SYN-MULTIPLE-SLICE-REST`** | `P0.5` | `error` | `false` | More than one `..` rest pattern inside a single `[ ... ]` slice pattern. |
| **`E-TYP-PLACEHOLDER-SCOPE-MISMATCH`** | `P1.0` | `error` | `false` | `_` bound to inner call `g(_)` where `g` does not accept a function (prevents Scala silent lifting). Quick-fix: `x => g(x)` or eta-reduced `g`. |
| **`E-TYP-PLACEHOLDER-ARITY`** | `P1.0` | `error` | `false` | Number of `_` placeholders ($k$) does not match expected lambda arity ($m$), e.g. `filter(_.a > 0 && _.b > 0)`. Quick-fix: `x => x.a > 0 && x.b > 0`. |
| **`E-TYP-WHEN-ELSE-NON-DIVERGING`** | `P1.0` | `error` | `false` | The `else` branch of `when cond else expr` does not have type `Never`. |
| **`E-TYP-OR-PAT-BINDING-MISMATCH`** | `P1.0` | `error` | `false` | Branches of `P1 \| P2` bind different variable sets or incompatible types/security labels. |
| **`E-TYP-IMPURE-MATCH-GUARD`** | `P1.0` | `error` | `false` | A `match` arm `when` guard performs effects, mutates `var`, or uses `fail`/`?`. |
| **`E-TYP-NON-EXHAUSTIVE-MATCH`** | `P6` | `error` | `true` | $\mathcal{U}_{\text{SMT}}$ found a satisfiable missing case; populates `counterexample` with MARCO MUS witness and emits a `MachineApplicable` missing-arm stub. |
| **`W-TYP-UNREACHABLE-ARM`** | `P6` | `warning` | `false` | Arm $k$ is provably subsumed by prior arms under $\Phi_{\text{ambient}}$ (UNSAT usefulness). |
| **`W-VER-GUARD-SMT-INCOMPLETE`** | `P6` | `warning` | `false` | Guard SMT query hit `[limits.smt.guard_timeout_ms]` or undecidable nonlinear fragment; conservatively fell back to structural Maranget. |

### Sample `gift.diag.v1` Payload (`E-SYN-NESTED-PLACEHOLDER`)

```json
{
  "schema": "gift.diag.v1",
  "code": "E-SYN-NESTED-PLACEHOLDER",
  "severity": "error",
  "pass": "P0.5",
  "title": "Nested `_` placeholder lambdas are forbidden",
  "message": "Placeholder `_` at line 4, col 38 is nested inside an outer `_` placeholder lambda starting at line 4, col 19; Gift restricts `_` placeholders to 1 level to eliminate scope ambiguity.",
  "primary_span": {
    "file": "src/orders.gift",
    "start_byte": 118,
    "end_byte": 119,
    "line": 4,
    "col": 38,
    "label": "inner `_` placeholder inside an enclosing `_` lambda"
  },
  "secondary_spans": [
    {
      "file": "src/orders.gift",
      "start_byte": 99,
      "end_byte": 100,
      "line": 4,
      "col": 19,
      "label": "outer `_` placeholder lambda begins here"
    }
  ],
  "spec_immutable": false,
  "applicability": "MachineApplicable",
  "fix_edits": [
    {
      "file": "src/orders.gift",
      "start_byte": 99,
      "end_byte": 100,
      "replacement": "x => x"
    }
  ],
  "counterexample": null,
  "help": "Use an explicit Pratt lambda `x => ...` for the outer lambda so the inner 1-level `_` remains unambiguous.",
  "docs_url": "https://gift-lang.org/errors/E-SYN-NESTED-PLACEHOLDER"
}
```

---

## 7. End-to-End Pareto Showcase (Pure Gift v1.0)

### 7.1 Typestate Order Fulfillment + Deep In-Place Update + Pipeline Coexistence

```gift
use std.money.{Money, Usd}
use std.db.Db

fn expedite_vip_orders(
  orders: List<Order<_>>,
  new_zip: ZipCode,
  tracking: TrackingCode,
) -> List<OrderId> ! OrderErr with Db {
  // 1-level `_` placeholders for simple single-use stages;
  // explicit Pratt `o => ...` when referencing `o` multiple times.
  let eligible = orders
    |> filter(o => o is .Paid && o.amount > 100.00 && o.currency == .Usd)
    |> filter(_.tags.contains("vip"))

  var shipped_ids: List<OrderId> = []
  for var order in eligible {
    // Dual narrowing: narrows Γ(order) to Order<Paid> AND Φ to order.amount > 100.00
    when order is .Paid(p) && p.amount > 100.00 else fail .InvariantBroken
    when order.items.len() > 0 else fail .EmptyOrder

    // Deep MVS-2A zero-copy in-place update (rc == 1 on loop-owned `order`):
    // updates shipping.zip and items[0].qty with 0 heap allocations, preserving Order<Paid>
    let adjusted = {
      ..order,
      shipping.zip: new_zip,
      items[0].qty: 2,
    }
    let shipped = adjusted.ship(tracking)
    shipped_ids.push(shipped.id)
  }
  shipped_ids
}
```

### 7.2 Zone A Zero-Alloc Order-Book Slice Pattern + SMT-Exhaustive Guards

```gift
fn match_top_of_book(
  levels: Slice<PriceLevel>,
  incoming_qty: U64,
) -> FillAction {
  match levels {
    [] => .RestOnBook(incoming_qty),
    [best, ..rest] as book when best.qty > incoming_qty => {
      // `rest` is zero-alloc Slice<PriceLevel>; `book` is full Slice;
      // Φ proves `best.qty - incoming_qty > 0` (no underflow!)
      let updated_best = { ..best, qty: best.qty - incoming_qty }
      .PartialTopFill(updated_best, rest.len(), book.len())
    }
    [best, ..rest] when best.qty == incoming_qty => .ExactTopFill(best.price, rest.len()),
    [best, ..rest] when best.qty < incoming_qty  => .SweepAndContinue(best.price, incoming_qty - best.qty, rest),
  }
  // 100% SMT-Parametric Maranget Exhaustive:
  //   len == 0 covered by `[]`;
  //   len >= 1 covered by `best.qty > incoming_qty ∨ best.qty == incoming_qty ∨ best.qty < incoming_qty` (UNSAT negation!).
  //   ZERO unreachable `_` fallback needed!
}
```

---

## 8. Architecture Decision Records (`ADR-043` .. `ADR-047`)

| ADR | Decision | Rejected Alternative & Why Rejected |
| :--- | :--- | :--- |
| **`ADR-043`** | **Direct Scrutinee Place Typestate Narrowing (`match` / `is` / `when`)** | *Rejected*: Rust-style payload-only binding (`if let Paid(p) = order`) requiring manual reconstruction to call `order.ship(...)`. MVS-2A value semantics eliminate borrow-checker aliasing conflicts between payload `p` and scrutinee `order`, making direct narrowing 100% sound and ergonomic. |
| **`ADR-044`** | **SSA-Versioned Dual Narrowing ($\Gamma + \Phi$) with Automatic Invalidation on `var` Write** | *Rejected*: TypeScript/Kotlin unsound flow narrowing that can be invalidated across aliases/closures. Gift's `[T-VAR-NO-ESCAPE]` + SSA versioning guarantees mathematical soundness across all mutations and SMT proofs. |
| **`ADR-045`** | **1-Level `ArgScope` `_` Placeholders + `E-SYN-NESTED-PLACEHOLDER`** | *Rejected*: Scala-style heuristic `_` lifting (ambiguous in `f(g(_))` and nested HOFs) and total ban on `_` (hurts `\|>` pipeline readability). Strict 1-level `ArgScope` + `E-SYN-NESTED-PLACEHOLDER` + `E-TYP-PLACEHOLDER-ARITY` achieves $O(N)$ type-independent determinism with zero ambiguity. |
| **`ADR-046`** | **Native Deep Lens Updates (`{ ..r, a.b: v, xs[i].c: w }`) with MVS-2A `rc == 1` In-Place Lowering** | *Rejected*: Haskell-style lens libraries (high syntactic/cognitive overhead) or Rust-style shallow `{ a: { b: v, ..r.a }, ..r }` (exponential boilerplate). Trie-guided `CowArc::make_mut` lowering gives pure functional semantics at in-place C/Rust speed. |
| **`ADR-047`** | **SMT-Parametric Maranget Exhaustiveness (`U_SMT`) with Bounded-Timeout Conservative Fallback** | *Rejected*: Classic guard-blind Maranget (forces dead `_ => unreachable!()` arms on complete numeric/slice partitions) and unbounded SMT calls (violates Law 11 / IDE responsiveness). Bounded `U_SMT` with `W-VER-GUARD-SMT-INCOMPLETE` fallback delivers exact exhaustiveness for linear/ADT/slice guards with zero false proofs and `+0` Wall 2 opcodes. |
