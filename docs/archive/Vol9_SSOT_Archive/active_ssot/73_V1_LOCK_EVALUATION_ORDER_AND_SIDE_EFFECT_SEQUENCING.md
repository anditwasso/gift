# 73. Gift v1.0 Irreversible Lock A9: Strict Evaluation Order, Short-Circuiting & Side-Effect Sequencing Constitution

**Document ID:** `73_V1_LOCK_EVALUATION_ORDER_AND_SIDE_EFFECT_SEQUENCING.md`  
**Milestone:** Milestone 40 — Pure Design Only (Zero Rust Implementation)  
**Problem Solved:** **v1.0 Irreversible Class A9** — Strict Left-to-Right Evaluation Order, Short-Circuiting, MVS-2A Conflict-Free Assignment Sequencing & Deterministic LIFO Drop / `compensate` Constitution  
**ADR Lock:** `ADR-093` (Universal Strict Left-to-Right Source Evaluation Order, Two-Phase MVS-2A ANF Sequencing, and 3-Backend Bit-Exact Reverse-LIFO Unwind Parity)  
**Authoritative Cross-References:**
- `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution)
- `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Core $\lambda_{\text{Gift}}$ v2 Operational Semantics, 4-Way Outcome Lattice, Affine `Cont`)
- `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` (19-Tier Precedence Table & Banned Operators)
- `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (`Arg ::= (LowerIdent ":")? ("var" PlaceExpr | Expr)`, `PlaceExpr`, LL(2) Grammar)
- `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` (MVS-2A Place Exclusivity & 8 Recovery Laws R1–R8)
- `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (Orthogonal `gift.diag.v1` Diagnostic Catalog)
- `46_SPEC_L1_MEMIR_AND_OWNERSHIP_VERIFIER.md` (`L1-MemIR` ANF Normal Form & Invariants `MEM-I1..I8`)
- `49_LOWERING_MONOMORPHIZATION_EVIDENCE_AND_CPS_TRANSFORM.md` (`P3.5` Monomorphization & CPS Lowering)
- `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md` (`P4.1` Aliasing Lattice, `E-MVS-SELF-ALIAS`, `Transform T_b`, `split_at_mut`, `Rust-0`)
- `64_V1_LOCK_IMPLICIT_EFFECT_POLYMORPHISM_AND_CLOSURE_ERGONOMICS.md` (`[DESUGAR-PIPE-TRY]`, HOF Pipeline Evaluation)
- `66_V1_LOCK_LITERALS_COLLECTIONS_MAPS_BYTES_AND_FORMATTING.md` (`[k: v]` Map Literals, `{expr:spec}` String Interpolation)
- `67_V1_LOCK_DEFAULTS_OPTIONAL_CHAINS_AND_PARTIAL_UPDATES.md` (`Foo { .. }`, `{ ..base, path: e }`, `UpdateTrie`, Law A4-TRY-4)
- `70_V1_LOCK_PERSISTED_CPS_PARALLEL_RACE_COMPENSATE_SOUNDNESS.md` (`PersistedCps` × `parallel` × `race` × `compensate` Branch Ledger & LIFO Unwind)

**Constitutional Compliance Locks:**
- **+0 Global Keywords (Law 6):** Strictly within the 30 frozen global reserved words (`28` syntax + `true`/`false`).
- **+0 `@` Attributes (Law 4):** `TokenKind::At` remains permanently banned (`E-LEX-NO-AT`).
- **+0 Wall 2 TCB (Law 12):** `gift-verifier` remains strictly `{syn, sha2}` with **`+0` LOC** and **`+0` crates** — all evaluation-order sequencing is normalized into explicit ANF statements in `P3.5`/`P4.0` (`L1-MemIR`) before `P6`/`P8`.
- **Naming Constitution (Law 7):** `UpperIdent` (`PascalCase`, no `_`) for 100% of Types, Effects, Designs, and Constructors; `LowerIdent` (`snake_case`) for 100% of values, fields, functions, `on` transitions, and modules.
- **Zero Magic Numbers (Law 9):** No arbitrary limits on expression depth or compensation frames; operational ceilings live in `gift.toml [limits.*]`.
- **Cryptographic Separation (`HC-03` / `HC-09`):** SHA-256 exclusively inside Wall 2 TCB, `GFI1 v2`, and `GFC1 v2`; BLAKE3 exclusively outside Wall 2 (`GFTREC01`, `GFTSPAN2`, `GSP2`).

---

## 0. Executive Summary: Eliminating 50 Years of Unspecified Evaluation Order

Evaluation order and destruction order are **Day-1 irreversible language contracts**. Once a single production codebase relies on whether `f(b: step1(), a: step2())` executes `step1()` before `step2()`, whether `xs[idx()] = val()` evaluates `idx()` before `val()`, or whether `compensate` unwinds strictly before releasing an outer `with` scope, changing the rule breaks silent runtime behavior across every program.

For fifty years, mainstream systems and functional languages have suffered from fragmented, unspecified, or counterintuitive evaluation-order rules that destroy determinism, break cross-backend parity, and create subtle borrow-checker and side-effect bugs:

| Language | Function Arguments | Named Args / Records | Assignment `place = rhs` | Destruction / Unwind Order | Fatal Defect |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **C / C++** | **Unspecified** (C++17 fixed `a.b(c)` and `a[b]`, but `f(g(), h())` remains unspecified!) | Unspecified (pre-C++20); C++20 designated initializers require declaration order | Unsequenced pre-C++17; RHS-before-LHS in C++17 | LIFO locals; UB on unsequenced side effects | **50-year portability & UB disaster**: `-O2` or compiler switches silently flip observable side effects. |
| **OCaml** | **Unspecified** (native `ocamlopt` evaluates right-to-left; bytecode varies) | Unspecified record field evaluation order | Unspecified | GC finalizers (nondeterministic) | **Cross-backend divergence**: identical program prints different logs under bytecode vs native! |
| **Rust** | Left-to-right | N/A (struct literals L-to-R; no named args) | **RHS evaluated BEFORE LHS place** (`xs[f()] = g()` runs `g()` before `f()`!) | LIFO locals; declaration-order struct fields | **Surprising RHS-before-LHS inversion** in assignment + fragile two-phase borrow autoref rules (`E0502`). |
| **Go** | Left-to-right | Struct literals L-to-R | Complex multi-phase spec (index/calls L-to-R, then assignments) | LIFO `defer`, but no typed error/effect/saga lattice | No algebraic effect scoping, no MVS-2A borrow soundness, no durable saga parity. |
| **Gift v1.0 Lock A9 (This Spec)** | **100% Strict L-to-R Source Order** (including `f(b: e1, a: e2)`!) | **100% Strict L-to-R Source Order** (`Foo { b: e1, a: e2 }`, `{ ..base, f1: e1 }`, `[k1: v1, k2: v2]`) | **100% Strict L-to-R Two-Phase MVS-2A** (`place` indices L-to-R $\to$ `rhs` $\to$ atomic `&mut` commit) | **Unified Reverse-LIFO `ScopeStack`** across `Ok`, `?`/`Fail`, `return`, `break`, `Cancel`, `Halt` | **Pareto-Optimal**: Zero unspecified order anywhere, zero `E0502` borrow conflicts, 100% bit-exact parity across `Rust-0`, `gift-vm`, and `SimRuntime` DST, **+0 Wall 2 TCB**. |

### The Four Pillars of Lock A9

1. **Universal Strict Left-to-Right Source Evaluation (`[EVAL-L2R-UNIVERSAL]`):** Every sub-expression in every Gift v1.0 construct — positional args, named args (`f(b: e1, a: e2)`), method receivers (`recv.m(a1, a2)`), pipelines (`a |> f(b, c)`), record literals (`Foo { b: e1, a: e2 }`), record updates (`{ ..base, f1: e1, f2: e2 }`), tuples, lists, `[k1: v1, k2: v2]` map literals, string interpolations, binary operators, and `place = rhs` assignments — evaluates strictly in **lexical left-to-right source order**, with zero exceptions.
2. **MVS-2A Two-Phase Conflict-Free Sequencing (`[EVAL-MVS-2PHASE]`):** For calls with `var` places and assignments `place = rhs`, Gift separates **Phase 1 (Strict L-to-R Expression & Index Evaluation into ANF temporaries)** from **Phase 2 (Atomic Disjoint `&mut` Borrow Acquisition & Commit)**. This guarantees `xs[f()] = xs.len()` and `xs[f()].push(xs.len())` both run `f()` strictly before `.len()` AND compile to zero-`unsafe` `Rust-0` with **zero** `rustc` `E0502` borrow conflicts, while `P4.1` statically rejects target-mutating RHS aliases (`xs[f()] = pop(var xs)`) via `E-MVS-SELF-ALIAS`.
3. **Unified Reverse-LIFO Unwind Constitution (`[UNWIND-LIFO-UNIFIED]`):** A single formal `ScopeStack` governs `TempFrame`, `BindingFrame`, `HandlerFrame` (`with`), and `CompensateFrame` (`compensate`) across all six exit modes (`Ok`, `return`, `break`/`continue`, `?`/`Fail`, `Cancel`, `Halt`), with crystal-clear semantics for partial-evaluation cleanup, `Option::None` `?` (normal `Ok`, no saga unwind), and `Halt` (freeze durable `compensate` stack per Law 19 R8).
4. **Single-Point `L1-MemIR` ANF Normalization $\implies$ 100% 3-Backend Bit-Exact Parity:** Because all evaluation-order and LIFO-unwind sequencing is lowered into explicit sequential `L1-MemIR` ANF statements in `P3.5`/`P4.0` *before* backend divergence, `Rust-0` (`P7a`), `gift-vm` (`P7b` + `P3.75 const`), and `SimRuntime` DST (`P7c`) are **structurally guaranteed** to execute the exact same sequence of effects, traps, drops, and compensations — bit-for-bit.

---

## 1. Formal Operational Semantics: Strict Left-to-Right Core $\lambda_{\text{Gift}}$ v2

### 1.1 Deterministic Evaluation Contexts ($\mathcal{E}[\cdot]$)

Extending Core $\lambda_{\text{Gift}}$ v2 (`Doc 20` §3), we define a **strict call-by-value, left-to-right Wright-Felleisen evaluation context grammar** $\mathcal{E}[\cdot]$. Every syntactic hole $\square$ sits strictly to the right of already-evaluated values $v$ and strictly to the left of unevaluated expressions $e$:

$$\begin{aligned}
\mathcal{E} ::= &\;\; \square \\
  \mid&\; \mathcal{E}\;(\vec{e}) \;\mid\; v\;(\vec{v},\; \mathcal{E},\; \vec{e}) \quad \text{(calls: callee, then args L-to-R in source order)} \\
  \mid&\; \mathcal{E}\;.\;m(\vec{e}) \;\mid\; v\;.\;m(\vec{v},\; \mathcal{E},\; \vec{e}) \quad \text{(methods: receiver, then args L-to-R)} \\
  \mid&\; \mathcal{E} \mathbin{\triangleright} f(\vec{e}) \;\mid\; v \mathbin{\triangleright} f(\vec{v},\; \mathcal{E},\; \vec{e}) \quad \text{(pipelines: LHS, then explicit args L-to-R)} \\
  \mid&\; \text{Foo}\;\{\; \overrightarrow{f_i: v_i},\; f_k: \mathcal{E},\; \overrightarrow{f_j: e_j} \;\} \quad \text{(records: source-written field order L-to-R)} \\
  \mid&\; \{\; ..\mathcal{E},\; \overrightarrow{p_j: e_j} \;\} \;\mid\; \{\; ..v,\; \overrightarrow{p_i: v_i},\; p_k: \mathcal{E},\; \overrightarrow{p_j: e_j} \;\} \quad \text{(record updates: base, then fields L-to-R)} \\
  \mid&\; (\vec{v},\; \mathcal{E},\; \vec{e}) \;\mid\; [\vec{v},\; \mathcal{E},\; \vec{e}] \quad \text{(tuples \& list/array/set literals L-to-R)} \\
  \mid&\; [\overrightarrow{k_i: v_i},\; \mathcal{E}: e_k,\; \overrightarrow{k_j: e_j}] \;\mid\; [\overrightarrow{k_i: v_i},\; v_k: \mathcal{E},\; \overrightarrow{k_j: e_j}] \quad \text{(map literals: } k_1, v_1, k_2, v_2, \dots\text{)} \\
  \mid&\; \mathcal{E} \oplus_{\text{strict}} e \;\mid\; v \oplus_{\text{strict}} \mathcal{E} \quad \text{(strict binary ops: LHS then RHS)} \\
  \mid&\; \mathcal{E} \mathbin{\&\&} e \;\mid\; \mathcal{E} \mathbin{||} e \;\mid\; \mathcal{E} \mathbin{??} e \quad \text{(short-circuit ops: ONLY LHS in context!)} \\
  \mid&\; \ominus \mathcal{E} \;\mid\; \mathcal{E}? \;\mid\; \mathcal{E}\;\text{as}\;T \;\mid\; \mathcal{E}\;\text{is}\;\text{Pat} \;\mid\; \mathcal{E}.f \;\mid\; \mathcal{E}[e] \;\mid\; v[\mathcal{E}] \\
  \mid&\; \mathcal{P}[\mathcal{E}] = e \;\mid\; \mathcal{P}[\vec{v}] = \mathcal{E} \quad \text{(assignment: place indices L-to-R, then RHS)} \\
  \mid&\; \text{let } x = \mathcal{E};\; e_2 \;\mid\; \text{var } x = \mathcal{E};\; e_2 \;\mid\; \mathcal{E};\; e_2 \\
  \mid&\; \text{if } \mathcal{E}\;\{ e_1 \}\;\text{else}\;\{ e_2 \} \;\mid\; \text{match } \mathcal{E}\;\{ \vec{a} \} \;\mid\; \text{return } \mathcal{E} \;\mid\; \text{break } \mathcal{E} \;\mid\; \text{fail } \mathcal{E}
\end{aligned}$$

where $\mathcal{P}[\mathcal{E}]$ denotes a `PlaceExpr` (`root .f [i_1] ... [i_m]`) whose index expressions $i_1, \dots, i_{k-1}$ have already evaluated to values $v_1, \dots, v_{k-1}$ and whose $k$-th index expression is in the active hole $\mathcal{E}$.

### 1.2 Theorem A9.1 (Unique Redex & Sequential Determinism)

> **Theorem A9.1 (Unique Decomposition):** For every well-typed, closed sequential Gift v1.0 expression $e$ that is not a value ($e \notin \text{Val}$) and not an abnormal outcome ($e \notin \{\text{Fail}, \text{Cancel}, \text{Halt}\}$), there exists a **unique** evaluation context $\mathcal{E}$ and a **unique** redex $r$ such that $e = \mathcal{E}[r]$.

*Proof Sketch (Structural Induction on $e$):*
- Every production in $\mathcal{E}$ partitions its immediate sub-expressions into three mutually exclusive zones: a prefix of values $\vec{v}$ (cannot be decomposed further since $\text{Val} \cap \text{Redex} = \emptyset$), a single active sub-expression in the hole $\mathcal{E}$ (the leftmost non-value child), and a suffix of arbitrary expressions $\vec{e}$ (never entered while the active child is non-value).
- For short-circuit operators (`&&`, `||`, `??`), only the LHS appears in $\mathcal{E}$; once LHS reduces to a value $v$, the entire operator $v \mathbin{\&\&} e_2$ is itself a redex (reducing to `false` or $e_2$ without evaluating $e_2$ prematurely).
- For assignment `place = rhs`, $\mathcal{P}[\mathcal{E}] = e$ applies iff at least one index expression in `place` is non-value; once all indices are values $\mathcal{P}[\vec{v}]$, $\mathcal{P}[\vec{v}] = \mathcal{E}$ applies iff `rhs` is non-value; once `rhs` is a value $v_{\text{rhs}}$, $\mathcal{P}[\vec{v}] = v_{\text{rhs}}$ is a single atomic write redex.
- By structural induction, no two clauses of $\mathcal{E}$ overlap on any AST node. Hence every sequential step is uniquely determined. $\blacksquare$

### 1.3 Abnormal Outcome Propagation & Immediate Partial-Context Unwind (`[E-ABORT-CTX]`)

When a redex $r$ inside $\mathcal{E}[r]$ transitions to an abnormal outcome $\Omega \in \{\text{Fail}(e_{\text{err}}), \text{Cancel}(\text{tid}, r_{\text{c}}), \text{Halt}(h)\}$ (for example, via `?`, `fail`, division-by-zero trap, or cancellation check):

$$\frac{
  \langle r, \sigma, \Sigma \rangle \longrightarrow \langle \Omega, \sigma', \Sigma' \rangle \qquad \Omega \in \{\text{Fail}, \text{Cancel}, \text{Halt}\}
}{
  \langle \mathcal{E}[r], \sigma, \Sigma \rangle \longrightarrow \langle \Omega, \text{DropTempsLIFO}(\mathcal{E}, \sigma'), \text{UnwindToBoundary}(\mathcal{E}, \Omega, \Sigma') \rangle
} \quad \textsc{[E-Abort-Ctx]}$$

**Crucial Guarantee:**
1. **Zero Right-Hand Side Execution:** No expression to the right of the failing redex $r$ inside $\mathcal{E}$ is **ever** evaluated.
2. **Exact Reverse-Order Temporary Cleanup:** Every value $v_1, \dots, v_{k-1}$ already materialized to the left of $r$ inside $\mathcal{E}$ is dropped in strict reverse order $v_{k-1}, \dots, v_1$ before $\Omega$ propagates out of the enclosing statement.

---

## 2. Construct-by-Construct Strict Left-to-Right Evaluation Constitution

Every construct below is **normative** for `P3.5`/`P4.0` (`L1-MemIR` ANF lowering). No compiler optimization pass (`P4`–`P7`) may reorder observable effects, fallible expressions (`! E`), `var` mutations, traps, or `ScopeLease` drops. Pure, total, non-trapping Zone A sub-expressions (`with <>`, `! ∅`, no overflow trap) may be constant-folded or CSE'd only when observationally indistinguishable.

### 2.1 Master Evaluation-Order Reference Matrix

| # | Gift v1.0 Construct | Surface Example | Exact Evaluation Sequence | Default / Omitted Items |
| :--- | :--- | :--- | :--- | :--- |
| **1** | **Positional Function Call** | `f(e1, e2, e3)` | `e1` $\to$ `e2` $\to$ `e3` $\to$ invoke `f` | Omitted defaults evaluated **after** all explicit args, in **formal param declaration order** |
| **2** | **Named Function Call** | `f(b: e1, a: e2)` | **`e1` $\to$ `e2`** (source order!), then bind `a := _t2, b := _t1` $\to$ invoke `f` | Omitted defaults evaluated **after** `e2`, in formal param declaration order |
| **3** | **Call with `var` Places** | `f(var xs[i()], e2, var ys[j()])` | `i()` $\to$ `e2` $\to$ `j()` (all L-to-R!) $\to$ atomic `&mut xs[_i], &mut ys[_j]` $\to$ invoke `f` | Refines Doc 60 `T_b.1`: `var` indices hoist at exact source position! |
| **4** | **Method Call** | `recv.m(a1, a2)` | `recv` (or `recv` indices L-to-R for `var self`) $\to$ `a1` $\to$ `a2` $\to$ acquire `&mut recv` $\to$ invoke `m` | Omitted defaults evaluated after `a2`, in declaration order |
| **5** | **Pipeline** | `a \|> f(b, c)` | `a` $\to$ `b` $\to$ `c` $\to$ invoke `f(_a, _b, _c)` | Multi-stage `a \|> f(b)? \|> g(c)`: `?` fires after `f` before `c` or `g` |
| **6** | **Record Literal** | `Foo { b: e1, a: e2 }` | **`e1` $\to$ `e2`** (source order!) $\to$ construct `Foo { a: _t2, b: _t1 }` | With `..` (`Doc 67`): omitted defaults evaluated **after** explicit fields, in **struct declaration order** |
| **7** | **Record Update** | `{ ..base, f1: e1, f2: e2 }` | **`base` FIRST** $\to$ `e1` $\to$ `e2` $\to$ apply coalesced `UpdateTrie` (`Doc 67` §2.3) | Nested `{ ..base, a.x: e1, b.y: e2 }`: `base` $\to$ `e1` $\to$ `e2` $\to$ single-pass trie write |
| **8** | **Tuple / Named Tuple** | `(e1, e2, e3)` / `(b: e1, a: e2)` | `e1` $\to$ `e2` $\to$ `e3` (source order!) | Reordered into canonical field layout only after all elements are values |
| **9** | **List / Array / Set Literal** | `[e1, e2, e3]` / `[e; N]` | `e1` $\to$ `e2` $\to$ `e3` (L-to-R); `[e; N]` evaluates `e` **strictly once** (`T: Copy` required) | Duplicate set elements: later equal element overwrites/dedups deterministically |
| **10** | **Map Literal (`Doc 66`)** | `[k1: v1, k2: v2]` | `k1` $\to$ `v1` $\to$ `k2` $\to$ `v2` $\to$ insert `(k1, v1)`, then `(k2, v2)` | Runtime key collision (`k1 == k2`): **`v2` wins**; old `v1` dropped at insertion of `v2` |
| **11** | **String Interpolation (`Doc 66`)** | `"a={e1}, b={e2:04x}"` | `e1` $\to$ format `e1` $\to$ `e2` $\to$ format `e2` | All formatting happens strictly L-to-R |
| **12** | **Short-Circuit Binary Ops** | `e1 && e2`, `e1 \|\| e2`, `e1 ?? e2` | `e1` ONLY; if decisive (`false`, `true`, `Some(v)`), **`e2` is NEVER evaluated** | Effects, errors, and traps in `e2` are skipped on short-circuit |
| **13** | **Strict Binary Ops** | `e1 + e2`, `e1 == e2`, `e1 \| e2`, `e1..e2` | `e1` $\to$ `e2` $\to$ apply operator | Includes arithmetic, bitwise, comparison, and range constructors |
| **14** | **Postfix & Indexing Chains** | `a[i][j].f(k)?` | `a` $\to$ `i` $\to$ index $\to$ `j` $\to$ index $\to$ `k` $\to$ call `f` $\to$ check `?` | Postfix `?` aborts immediately before any outer postfix op |
| **15** | **Assignment & Compound Assign** | `p[i1][i2] = rhs`, `p[i1] += rhs` | **`i1` $\to$ `i2` (L-to-R)** $\to$ **`rhs`** $\to$ atomic `&mut p` write-commit & drop old value | `E-MVS-SELF-ALIAS` rejects `rhs` mutating `p`'s root (`§2.6`) |
| **16** | **Control Flow (`if`, `match`, `for`, `while`)** | `match s { P when g => b }` | `s` once $\to$ arms top-to-bottom $\to$ `g` (if `false`, drop guard locals, try next arm) | `for x in iter` evaluates `iter` **once** before first iteration |

---

### 2.2 Detailed Normative Rules: Function Arguments, Named Arguments & Defaults

#### Rule `[EVAL-ARGS-NAMED]`
In any call `f(arg_1, arg_2, ..., arg_m)` mixing positional and named arguments (e.g., `transfer(to: lookup_dst()?, from: lookup_src()?, amount: calc_amt())`):
1. Every explicit argument expression `arg_1, ..., arg_m` is evaluated **strictly left-to-right in call-site source order** into fresh ANF temporaries `_a_1, ..., _a_m`.
2. If any `arg_k` fails (via `?` or `fail`), `arg_{k+1} ... arg_m` are **never** evaluated, and `_a_{k-1}, ..., _a_1` are dropped in strict reverse order.
3. Any omitted parameters with default expressions (`fn f(a: A = d_a(), b: B = d_b())`) are evaluated **after** `_a_m` completes, in **callee parameter declaration order** (left-to-right in `fn f`'s signature).
4. Finally, `_a_1, ..., _a_m` and any evaluated defaults are permuted (zero-cost register/slot rebinding) into `f`'s formal parameter slots and `f` is invoked.

*Canonical `L1-MemIR` ANF Lowering:*
```gift
// Source:
f(b: step1()?, a: step2()?)   // where fn f(a: A, b: B, c: C = default_c())

// Exact L1-MemIR ANF (identical for Rust-0, gift-vm, SimRuntime):
let _t0 = step1()?;           // 1st in source order! If Err -> return Err immediately
let _t1 = step2()?;           // 2nd in source order! If Err -> drop(_t0), return Err
let _t2 = default_c();        // 3rd: omitted default in declaration order
let _res = f(_t1, _t0, _t2);  // Bind formal params (a: _t1, b: _t0, c: _t2)
```

**Why Default Arguments Evaluate at Call-Site After Explicit Args (Not Callee-Side or Interleaved):**
- Evaluating defaults after explicit args preserves a simple mental model: *"every expression you wrote on the call line runs left-to-right first; then omitted defaults fill in left-to-right."*
- In `Doc 67` §1, default expressions in `type` fields are strictly pure (`with <>`, `! ∅`), so their relative order with respect to effects is already observably pure; locking declaration order guarantees deterministic behavior even if a default expression constructs a `Decimal` or performs checked arithmetic.

#### Rule `[EVAL-ARGS-VAR-2PHASE]` (Refining `Doc 60` `Transform T_b.1`)
When a call mixes `var` places and value expressions — e.g. `swap(var xs[idx_a()], var xs[idx_b()])` or `apply(var table[row()], compute(table.len()), var log[slot()])`:
- **Phase 1 (Strict L-to-R Expression & Index Hoisting):** Walk `arg_1, ..., arg_m` strictly left-to-right:
  - If `arg_k` is a `ValueExpr(e)`, emit `let _v_k = eval(e);`.
  - If `arg_k` is a `VarPlace(root .f1 [i1] ... [ir])`, do **NOT** take `&mut root` yet; instead, evaluate every index expression `i1, ..., ir` strictly left-to-right into ANF temporaries `let _idx_k_1 = eval(i1); ...; let _idx_k_r = eval(ir);`.
- **Phase 2 (Atomic Disjoint `&mut` Acquisition):** Once Phase 1 completes for all `m` arguments, acquire all `&mut` borrows (using `split_at_mut` via `Transform T_c` when `P4.1` proved `i != j`, or `CowArc::make_mut` for CoW places).
- **Phase 3 (Invocation):** Call `callee(...)` with the acquired `&mut` references and `_v_k` values.

> **Coherence Note with `Doc 60` §3.2 (`T_b.1`):** `Doc 60` `T_b.1` stated *"evaluate all value arguments before acquiring `&mut` borrows."* Lock A9 makes this strictly more precise: **index expressions inside `var` places are evaluated at their exact left-to-right source position alongside value arguments**, while `&mut` acquisition remains deferred until Phase 2! Thus `f(var xs[step1()], step2())` executes `step1()` **before** `step2()` AND still allows `step2()` to read `xs.len()` without any Rust `E0502` borrow conflict!

---

### 2.3 Detailed Normative Rules: Method Receivers & Pipelines

#### Rule `[EVAL-METHOD-RECV]`
For `recv.m(a1, a2)`:
1. If `m` takes `self` by value or shared borrow: evaluate `recv` completely into `_recv`, then `a1`, then `a2` (in source order), then invoke `T::m(_recv, _a1, _a2)`.
2. If `m` takes `var self` (mutating method, e.g., `xs[idx()].push(xs.len())`):
   - **Phase 1:** Evaluate all index expressions inside `recv` (`idx()`) strictly L-to-R into `_i0`, then evaluate `a1` (`xs.len()`) into `_a1`, then `a2` into `_a2`.
   - **Phase 2:** Acquire `&mut xs[_i0]`.
   - **Phase 3:** Invoke `Vec::push(&mut xs[_i0], _a1)`.
3. **Aliasing Guard:** Per `Doc 60` §1.3 (`E-MVS-SELF-ALIAS`), if `a1` or `a2` mutates an aliasing place of `recv` (e.g., `xs[idx()].push(pop(var xs))`), `P4.1` rejects it statically with `E-MVS-SELF-ALIAS` (`MachineApplicable` fix: hoist `let _v = pop(var xs);` before the call).

#### Rule `[EVAL-PIPELINE]`
For `lhs |> f(a1, a2)` (and named `lhs |> f(y: a1, z: a2)`):
- Desugars **before** evaluation into:
```gift
let _p0 = eval(lhs);       // 1st: pipeline subject ALWAYS evaluates first
let _p1 = eval(a1);        // 2nd: explicit arguments strictly L-to-R
let _p2 = eval(a2);        // 3rd
let _r  = f(_p0, _p1, _p2) // 4th: invoke f with _p0 bound to 1st positional param
```
- Combined with `[DESUGAR-PIPE-TRY]` (`Doc 64` §2.2), `e0 |> f1(a1)? |> f2(a2)?` lowers to:
```gift
let _s0 = eval(e0);
let _a1 = eval(a1);
let _s1 = f1(_s0, _a1)?;   // If Err -> drop nothing remaining, abort BEFORE a2 or f2!
let _a2 = eval(a2);
let _s2 = f2(_s1, _a2)?;
```

---

### 2.4 Detailed Normative Rules: Record Literals, Record Updates, Tuples, Lists & Maps

#### Rule `[EVAL-RECORD-LIT]`
`Foo { b: e1, a: e2 }` evaluates `e1` $\to$ `_t0`, then `e2` $\to$ `_t1`, then constructs `Foo` in canonical field order (`Foo { a: _t1, b: _t0 }`).
- With explicit default-fill `Foo { b: e1, .. }` (`Doc 67` §1.1): evaluates `e1` $\to$ `_t0`, then evaluates each omitted default field expression in **struct field-declaration order**, then constructs `Foo`.

#### Rule `[EVAL-RECORD-UPDATE]`
For `{ ..base, p1: e1, p2: e2 }` (including typed `Cfg { ..base, retry.max: e1, timeout: e2 }` from `Doc 67` §2):
1. Evaluate `base` **strictly first** into `_base`.
2. Evaluate `e1` into `_t1`, then `e2` into `_t2` in strict left-to-right source order.
3. Apply the coalesced `UpdateTrie` (`Doc 67` §2.3) using the already-materialized ANF values `_t1, _t2`.
- **Observational Equivalence Proof:** Because `e1, e2, ...` are fully evaluated to values *before* `UpdateTrie` mutates/clones `_base`, reordering trie writes into a single prefix-tree traversal has **zero** observable effect on side effects, errors, or traps!

#### Rule `[EVAL-MAP-LIT]` (`Doc 66` §2.2)
For `[k1: v1, k2: v2, ..., km: vm]`:
1. Evaluate `k1`, then `v1`, then `k2`, then `v2`, ..., then `km`, then `vm` into ANF temporaries `_k1, _v1, ..., _km, _vm`.
2. Wait — should insertion happen *interleaved* (`insert(_k1, _v1)` before `k2`) or *after all pairs evaluate*?
   - **Locked Rule (`[EVAL-MAP-BATCH-INSERT]`):** Evaluate all pairs L-to-R into `_k1, _v1, ..., _km, _vm` first, then allocate the `Map`/`BoundedMap` with exact capacity $m$ (`Map::with_capacity(m)`) and insert `(_k1, _v1), ..., (_km, _vm)` in strict L-to-R order!
   - **Why This Is Strictly Superior:**
     1. Zero reallocations on `[k1: v1, ..., k8: v8]` (single `with_capacity(m)` allocation in Zone B; zero-alloc stack array init in Zone A `BoundedMap<K, V, N>`).
     2. If `v2` fails via `?`, `_k2, _v1, _k1` drop cleanly in exact reverse-evaluation LIFO order without ever allocating a half-built `Map` on the heap!
     3. On dynamic key collision (`_k1 == _k2`), `_v2` deterministically overwrites `_v1` during the L-to-R insertion loop (dropping `_v1`), guaranteeing 100% DST bit-exactness.

#### Rule `[EVAL-ARRAY-REPEAT]`
For fixed-size array repeat `[e; N]`:
- `e` is evaluated **strictly once** into `_v`, then copied `N` times into `[T; N]`.
- Requires `T: Copy` (static error `E-TYP-ARRAY-REPEAT-NOT-COPY` otherwise, with `MachineApplicable` suggestion `std.coll.fill(N, () => e)`). Even when `N == 0`, `e` is still evaluated once (preventing dead-code side-effect surprises).

---

### 2.5 Detailed Normative Rules: Short-Circuiting & Strict Operators

| Operator Category | Operators | Exact Rule |
| :--- | :--- | :--- |
| **Logical Short-Circuit** | `&&`, `\|\|` | Evaluate LHS. For `&&`: if `false`, yield `false` without evaluating RHS; if `true`, evaluate RHS. For `\|\|`: if `true`, yield `true` without evaluating RHS; if `false`, evaluate RHS. |
| **Optional Coalescing** | `??` | Evaluate LHS (`Option<T>`). If `Some(v)`, yield `v` without evaluating RHS; if `None`, evaluate RHS (which may have type `T` or `Never`, e.g. `opt ?? fail .NotFound`). |
| **Strict Arithmetic / Bitwise / Cmp / Range** | `+`, `-`, `*`, `/`, `%`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&`, `\|`, `^`, `<<`, `>>`, `..`, `..=` | Evaluate LHS to `_l`, then RHS to `_r`, then apply operator. If `_l` traps or fails via `?`, `_r` never runs. |
| **Unary** | `-e`, `!e` | Evaluate `e`, then apply unary op. |
| **Postfix Try** | `e?` | Evaluate `e`. On `Ok(v)` / `Some(v)`, yield `v`. On `Err(e_err)`, immediately trigger `Fail(e_err)` (`[E-ABORT-CTX]`). On `None` (inside `-> U?`), immediately trigger normal `Ok(None)` early return (`Doc 67` Law A4-TRY-4). |
| **Type Cast / Pattern Test** | `e as T`, `e is Pat` | Evaluate `e` once, then perform conversion or pattern test. |

**`RelPlan` SQL Short-Circuit Safety Guarantee:**
When a pure predicate `a != 0 && b / a > 2` is quoted into `RelPlan` (`Doc 59`) and compiled to PostgreSQL SQL, SQL `AND` does **not** guarantee left-to-right short-circuiting in the Postgres query planner. Therefore, `P7-SQL` **must** lower any `&&` / `||` whose RHS contains a potentially trapping operation (`/`, `%`, array index, cast) into `CASE WHEN (a <> 0) THEN ((b / a) > 2) ELSE FALSE END`, preserving Gift v1.0's strict short-circuit semantics across all 4 query backends!

---

### 2.6 Detailed Normative Rules: Assignment `place = rhs` & Compound Assignment (The MVS-2A Conflict-Free Lock)

This is one of the most important irreversible design choices in any systems language. Consider:
```gift
xs[next_idx()] = xs.len()          // Case 1: RHS reads root `xs`
xs[i] = xs[i] + 1                  // Case 2: RHS reads same slot
xs[next_idx()] = pop(var xs)       // Case 3: RHS MUTATES root `xs`
```

Rust chose **RHS-before-LHS** (`rhs` evaluates *before* `next_idx()`), which breaks strict left-to-right mental models (`xs[f()] = g()` runs `g()` before `f()`!). Conversely, naive **LHS-borrow-before-RHS** (holding `&mut xs[...]` while evaluating `rhs`) breaks Case 1 and Case 2 with borrow-checker errors (`E0502`)!

Gift v1.0 locks the **Pareto-Optimal Third Way — Law A9-ASSIGN (Two-Phase L-to-R Index-First, RHS-Second, Atomic Commit)**:

#### Formal Rule `[EVAL-ASSIGN-MVS2A]`
Given `root .f1 [i_1] .f2 [i_2] ... [i_k] = rhs`:
1. **Static Alias-Mutation Check (`P4.1`):** Compute the write-set `W(rhs)` of `rhs` (all places mutated via `var` args or nested assignments inside `rhs`).
   - If $\exists q \in W(\text{rhs})$ such that $\text{alias\_rel}(q, \text{place}, \Phi) \neq \text{Disjoint}$ (Case 3: `xs[next_idx()] = pop(var xs)` or `s.a = reset(var s)`):
   - Emit **`E-MVS-SELF-ALIAS`** (`sub_kind = AssignTargetMutatedInRhs`) with `MachineApplicable` fix:
     ```gift
     // Suggested fix:
     let _val = pop(var xs)
     xs[next_idx()] = _val
     ```
   - **Why:** If `rhs` mutates `xs` (e.g., shrinking its length), any index `_i_1` computed in Phase 1 (and any `P2.5` static bounds proof `_i_1 < xs.len()`) would be invalidated before Phase 3!
   - Pure reads of `xs` inside `rhs` (Case 1 `xs[next_idx()] = xs.len()`, Case 2 `xs[i] = xs[i] + 1`) have $W(\text{rhs}) = \emptyset$ and are **100% allowed**!
2. **Phase 1 (Strict L-to-R Index Evaluation):** Evaluate `i_1`, `i_2`, ..., `i_k` strictly left-to-right into ANF temporaries `_i_1, ..., _i_k`. **No `&mut root` borrow is held.**
3. **Phase 2 (RHS Evaluation):** Evaluate `rhs` completely into ANF temporary `_rhs`. **No `&mut root` borrow is held.**
4. **Phase 3 (Atomic `&mut` Commit & Old-Value Drop):**
   - Acquire `&mut root` (calling `CowArc::make_mut` if `root` is CoW-shared).
   - Resolve `.f1[_i_1].f2[_i_2]...[_i_k]` (bounds-checked in Zone B/C, statically proven in Zone A).
   - Atomically install `_rhs` via `let _old = core::mem::replace(&mut slot, _rhs);` and immediately `drop(_old);`!

*Example Lowering (`xs[next_idx()] = xs.len()`):*
```rust
// Emitted Rust-0 (100% strict L-to-R AND 0% E0502!):
let _i0: usize = next_idx();              // Phase 1: LHS index runs FIRST
let _rhs: usize = _xs.len();              // Phase 2: RHS runs SECOND (reads _xs freely!)
let _old = core::mem::replace(&mut _xs[_i0], _rhs); // Phase 3: atomic &mut commit
drop(_old);                               // Old slot value dropped AFTER _rhs is installed
```

#### Compound Assignment (`place += rhs`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`)
Uses the exact same 3-phase protocol:
1. `P4.1` checks `E-MVS-SELF-ALIAS` (`AssignTargetMutatedInRhs`).
2. **Phase 1:** Evaluate all index expressions of `place` strictly L-to-R (`_i_1, ..., _i_k`).
3. **Phase 2:** Evaluate `rhs` into `_rhs`.
4. **Phase 3:** Acquire `&mut place`, read current value, compute checked/wrapping/saturating op, and write back (if overflow traps in Zone B/C, `place` remains unmodified!).

---

## 3. Deterministic LIFO Drop & `compensate` Unwind Constitution

### 3.1 The Unified `ScopeStack` Model

Every Gift v1.0 execution frame (in `Rust-0`, `gift-vm`, and `SimRuntime` DST) maintains a single conceptual **LIFO Scope Stack** $\Sigma$ containing four frame kinds pushed in exact runtime execution order:

| Frame Kind | Pushed When | Action on Normal Exit (`Ok`, `return`, `break`) | Action on `Fail(e)` / `Cancel` | Action on `Halt(h)` |
| :--- | :--- | :--- | :--- | :--- |
| **`TempFrame(_t)`** | An ANF sub-expression temporary is materialized | Dropped in reverse evaluation order at end of full expression / statement | Dropped immediately in reverse evaluation order (`[E-ABORT-CTX]`) | Dropped in reverse order (or process exit) |
| **`BindingFrame(x)`** | A `let x = ...` or `var x = ...` binding completes | Dropped in strict reverse-declaration order at block/scope exit | Dropped in strict reverse-declaration order during unwind | Dropped in reverse order (or process exit) |
| **`HandlerFrame(h)`** | A `with H { ... }` effect/resource handler is entered | Normal `exit_ok(h)` finalizer runs (e.g., `Observe.span` closes, `Db.tx` **commits**) | Abort `exit_abort(h, Ω)` finalizer runs (e.g., `Db.tx` **rolls back**, `Observe.span` tags error) | `Db.tx` rolls back (never commits); `Observe.span` tags `Halt` |
| **`CompensateFrame(c)`** | A `compensate { act }` statement is reached (after its preceding durable step commits) | **NOT executed**; if enclosing scope is a sub-branch of a parent saga, promoted in lexical order onto parent's `CompensateStack` (`Doc 70` §3) | **Executed in strict reverse LIFO order** (with forward timeouts unmasked per `[limits.saga]`, Law 19 R5) | **FROZEN (NOT executed!)** per Law 19 R8 & `Doc 70`; logged as `Halted` in `GSP2`/`GFAUDIT1` |

### 3.2 Exact Interleaving of `BindingFrame`, `HandlerFrame`, and `CompensateFrame`

Because all four frame kinds share **one unified LIFO stack**, their relative unwind order is 100% determined by **reverse registration order**:

```gift
fn checkout(req: OrderReq) -> Receipt ! PayErr with Db + Payment + Inventory + Observe {
    with Observe.span("checkout") {                   // Push H1
        let order_id = make_order_id(req)             // Push B1 (order_id)
        let hold = Inventory.reserve(order_id)?       // Push B2 (hold)
        compensate { Inventory.release(hold.id) }     // Push C1 (captures hold.id)
        let charge = Payment.charge(req.card)?        // Push B3 (charge) -- SUPPOSE THIS FAILS!
        compensate { Payment.refund(charge.id) }      // (never reached)
        Receipt { order_id, charge_id: charge.id }
    }
}
```

When `Payment.charge(req.card)?` returns `Err(CardDeclined)`:
1. Any in-flight `TempFrame`s inside `Payment.charge(req.card)` drop in reverse order.
2. `B3 (charge)` was never pushed; `C2` was never pushed.
3. Unwind pops $\Sigma$ in **exact reverse push order**:
   - **Step 1 — Pop `C1`:** Execute `Inventory.release(hold.id)`! *(Notice `B2 (hold)` and `B1 (order_id)` are still live on $\Sigma$ and `H1 (Observe.span)` is still active so the compensation span is traced inside `"checkout"`!)*
   - **Step 2 — Pop `B2`:** Drop `hold`.
   - **Step 3 — Pop `B1`:** Drop `order_id`.
   - **Step 4 — Pop `H1`:** Exit `Observe.span("checkout")` with `Fail(CardDeclined)`.
4. Propagate `Fail(CardDeclined)` to caller.

**Why Unified Reverse-Push LIFO Is Strictly Sound:**
- A `compensate { ... }` block registered after `let hold = ...` is **always** executed *before* `hold` is dropped and *inside* any outer `with Observe.span(...)` / `with Auth.session(...)` handler that was active when it was registered!
- It is **impossible** for a `compensate` block to observe a dropped local binding or a closed outer effect handler.

### 3.3 Aggregate Field Drop Order vs. Lexical Binding Drop Order (Zero-Glue `Rust-0` Parity Lock)

A subtle trap in language design is the difference between **lexical scope drops** (local variables) and **structural field drops** (fields inside a record, tuple, enum variant, or elements of a `Vec`/array):

> **Normative Law A9-DROP-STRUCT:**
> 1. **Lexical Scope Bindings, Temporaries, `with` Handlers, and `compensate` Frames:** Strictly **Reverse-Declaration / Reverse-Registration (LIFO)** order.
> 2. **Aggregate Data Fields & Collection Elements (`type Foo = { a: A, b: B }`, `(A, B)`, `[T; N]`, `Vec<T>`):** Strictly **Declaration / Index Order** (`a` then `b`; `0, 1, ..., len-1`).
> 3. **No User-Defined `Drop` Trait (Law 5):** Gift v1.0 has **no** user-defined `impl Drop` on data types. Plain data values have pure, side-effect-free memory reclamation; all observable resource cleanup occurs through `with` handlers, `ScopeLease`, and `compensate { ... }`.

**Why This Lock Is Pareto-Optimal:**
- Rust's built-in `core::ptr::drop_in_place` natively drops local variables in **reverse-declaration LIFO** and struct/tuple/array fields in **declaration/index order**.
- By matching this exact invariant in `gift-vm` and `SimRuntime`, `Rust-0` requires **zero** synthetic `Drop` wrappers on user structs, achieves **zero runtime overhead**, and maintains **100% bit-exact destruction parity** across all 3 backends!

### 3.4 Complete 6-Way Exit-Mode Truth Table

| Exit Mode | Trigger | Outcome Lattice Rank | Tail / Return Expr Evaluated Before Unwind? | `TempFrame` & `BindingFrame` Drop | `HandlerFrame` (`with`) | `CompensateFrame` (`compensate`) |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **1. Normal Block/Fn Exit** | Fallthrough to `}` | `Ok(v)` | **Yes** (`v` evaluated before locals drop!) | Reverse LIFO (excluding moved `v`) | `exit_ok` (e.g. `Db.tx` commits) | Not run; promoted to parent saga if nested |
| **2. Early `return expr`** | `return e` | `Ok(v)` | **Yes** (`e` evaluated before locals drop!) | Reverse LIFO up to fn boundary | `exit_ok` up to fn boundary | **Not run** (`return` is `Ok`, not `Fail`) |
| **3. Loop `break`/`continue`** | `break e` / `continue` | `Ok(v)` | **Yes** (`e` evaluated before loop-body locals drop!) | Reverse LIFO up to target loop body | `exit_ok` up to target loop body | **Not run** (normal control flow) |
| **4. `?` on `Option::None`** | `opt?` in `-> U?` (`Doc 67` Law A4-TRY-4) | `Ok(None)` | N/A | Reverse LIFO up to fn boundary | `exit_ok` up to fn boundary | **Not run** (`None` is normal `Ok`, not failure!) |
| **5. Error (`?` on `Err` / `fail e`)** | `res?` / `fail e` | `Fail(e)` | **Yes** (`e` evaluated first) | Reverse LIFO up to nearest matching `catch` or fn boundary | `exit_abort(Fail)` (e.g. `Db.tx` rolls back) | **Executed strictly reverse LIFO** up to matching `catch` or fn boundary |
| **6. Cancellation (`Cancel`)** | `race` loser, `timeout`, `parallel` sibling fail (`Doc 70`) | `Cancel(tid, r)` | N/A (aborts at cancellation point) | Reverse LIFO up to `parallel`/`race` scope boundary | `exit_abort(Cancel)` (`Db.tx` rolls back) | **Executed strictly reverse LIFO** (unmasking forward timeouts per `[limits.saga]`) |
| **7. Fatal Fault (`Halt`)** | Unrecoverable invariant/OOM/host trap | `Halt(h)` | N/A | Reverse LIFO (or process abort) | `Db.tx` rolls back; never commits | **FROZEN (NOT executed)** per Law 19 R8; persisted as `Halted` in `GSP2`/`GFAUDIT1` |

### 3.5 Tail-Expression Borrowing Before Local Drop (Zero-Footgun Rule)

Consider:
```gift
fn last_len(a: Text, b: Text) -> UInt {
    let combined = "{a}-{b}"
    combined.len()           // Borrows `combined`!
}
```
Under Lock A9:
1. The block's tail expression `combined.len()` is evaluated **first** into `_ret` (`UInt`), while `combined` is still live.
2. Only **after** `_ret` is materialized does the block pop `BindingFrame(combined)` (dropping `combined`).
3. Finally, `_ret` is returned.

Similarly, in `let x = { let tmp = compute(); tmp.len() }`, `tmp.len()` evaluates before `tmp` drops. In `Rust-0`, `L1-MemIR` emits `let _ret = combined.len(); drop(combined); _ret`, eliminating Rust's infamous `E0597` ("`combined` does not live long enough" in tail expressions involving temporaries or `match` scrutinees)!

### 3.6 `parallel` & `race` Multi-Branch LIFO Ordering (`Doc 70` Alignment)

When a `parallel { b_0; b_1; ...; b_{k-1} }` or `race { b_0; b_1; ...; b_{k-1} }` block executes:
1. **Pre-Fork Capture Evaluation:** Any captured environment expressions or `parallel(limit: N, queue: Q)` parameters evaluate strictly L-to-R **before** any branch starts.
2. **Intra-Branch Execution:** Each branch $b_i$ obeys 100% strict L-to-R evaluation and local reverse-LIFO unwind independently.
3. **Post-Join `parallel` Promotion (`Doc 70` `[E-BRANCH-COMMIT]`):** When all $k$ branches succeed, their `CompensateFrame` stacks $\mathcal{K}_0, \dots, \mathcal{K}_{k-1}$ are promoted onto the parent's `ScopeStack` in **strict lexical branch order** ($\mathcal{K}_0 \mathbin{++} \mathcal{K}_1 \mathbin{++} \dots \mathbin{++} \mathcal{K}_{k-1}$). Consequently, if a *later* step after the `parallel` block fails, compensations unwind in **exact reverse lexical branch order**: branch $k-1$ LIFO, then branch $k-2$ LIFO, $\dots$, down to branch $0$ LIFO!
4. **Failure / `race` Loser Unwind:** Every losing or sibling-cancelled branch unwinds its own $\mathcal{K}_j$ in strict reverse LIFO order (`comp_step` $n-1, \dots, 0$) before the `parallel`/`race` scope exits (`Doc 70` Theorem 4.1).

---

## 4. Bit-Exact 3-Backend Parity Proof (`Rust-0` $\equiv$ `gift-vm` $\equiv$ `SimRuntime` DST)

### 4.1 Single-Point ANF Normalization Architecture (`P3.5` / `P4.0`)

```
                         Gift v1.0 Surface AST
                                  │
                     P1..P3 Type/Effect/Row Check
                                  │
            ┌─────────────────────▼─────────────────────┐
            │   P3.5 / P4.0  L1-MemIR ANF Normalizer    │  <-- SINGLE SOURCE OF TRUTH
            │   • Strict L-to-R expression flattening   │      for ALL evaluation order
            │   • Named arg / record / map L-to-R hoist │      & LIFO drop/compensate
            │   • Two-Phase MVS-2A place/RHS lowering   │      scheduling!
            │   • Explicit Drop / Unwind / Comp frames  │
            └─────────────────────┬─────────────────────┘
                                  │
           ┌──────────────────────┼──────────────────────┐
           ▼                      ▼                      ▼
   ┌───────────────┐      ┌───────────────┐      ┌───────────────┐
   │ P7a: Rust-0   │      │ P7b: gift-vm  │      │ P7c: SimRT    │
   │ (LLVM/Crane)  │      │ (Roles 1–4 +  │      │ (DST + Chaos  │
   │ #![forbid(    │      │  P3.75 const) │      │  + GFTREC01)  │
   │  unsafe_code)]│      └───────────────┘      └───────────────┘
   └───────────────┘
```

### 4.2 Theorem A9.2 (3-Backend Observable Trace Equivalence)

> **Theorem A9.2 (Bit-Exact Cross-Backend Parity):** Let $P$ be any well-typed Gift v1.0 program compiled through `P4.0` into `L1-MemIR` program $M$, and let $\vec{\iota}$ be any fixed sequence of deterministic inputs and `SimRuntime` effect responses (including injected `Fail`, `Cancel`, and `Halt` faults). Let $\text{Trace}_B(M, \vec{\iota})$ be the ordered sequence of:
> 1. Effect invocations `(EffectOp, CanonicalCborArgs)`,
> 2. `HandlerFrame` enter/exit events (`exit_ok` / `exit_abort`),
> 3. `CompensateFrame` push/execute/freeze events,
> 4. Final 4-way Outcome (`Ok(v)`, `Fail(e)`, `Cancel(tid, r)`, `Halt(h)`).
>
> Then:
> $$\text{Trace}_{\texttt{Rust-0}}(M, \vec{\iota}) \;=\; \text{Trace}_{\texttt{gift-vm}}(M, \vec{\iota}) \;=\; \text{Trace}_{\texttt{SimRuntime}}(M, \vec{\iota})$$
> bit-for-bit, with zero divergence.

*Proof Sketch:*
1. **No Compound Expressions Survive `P4.0`:** In `L1-MemIR` (`Doc 46`), every `Call`, `BinOp`, `Assign`, `Construct`, and `Branch` takes **atomic operands** (SSA temporaries or normalized `PlacePath`s with already-evaluated index temporaries) — never nested expressions.
2. **Rust-0 Fidelity (`P7a`):** Because `Rust-0` emits one Rust `let _t_k = ...;` statement per `L1-MemIR` instruction in exact CFG basic-block order, `rustc` **cannot** apply its native RHS-before-LHS assignment rule (assignments in `Rust-0` are already `core::mem::replace(&mut root[_i0], _rhs)` over atomic locals!) and **cannot** reorder side-effecting function arguments. Every `Drop` and `Unwind` edge is emitted explicitly in exact `L1-MemIR` reverse-LIFO order.
3. **`gift-vm` Fidelity (`P7b` & `P3.75 const`):** `gift-vm` executes `L1-MemIR` basic blocks directly via a deterministic stack/register interpreter with an explicit `ScopeStack` matching §3.1.
4. **`SimRuntime` DST Fidelity (`P7c`):** `SimRuntime` runs the exact same `L1-MemIR` semantics (either via `gift-vm` or compiled `Rust-0` linked against `SimRuntime` effect handlers) with seeded deterministic scheduling (`GFTREC01`), ensuring that any `parallel`/`race` interleaving recorded in `GFTREC01` replays identically across all 3 backends. $\blacksquare$

### 4.3 Differential Verification Gate (`gift verify --diff-eval-order`)

In compiler CI (zero cost to users), a property-based differential test suite generates random nested expressions combining named args, pipelines, record updates, map literals with colliding keys, short-circuit ops, `place = rhs`, `?`, `catch`, `with`, and `compensate`, executes each program on `Rust-0`, `gift-vm`, and `SimRuntime`, and asserts **BLAKE3 hash equality** of the emitted `GFTREC01` event trace.

---

## 5. Interaction with `P3.75 const`, Wall 2 TCB, and Existing Diagnostics

### 5.1 `P3.75 const` Comptime Parity
Because `P3.75 const` evaluates `const fn` / `const let` inside air-gapped `gift-vm` Role 4 (`Doc 32` Track 5) using the exact same `P4.0` `L1-MemIR` ANF lowering, compile-time evaluation obeys the exact same strict L-to-R evaluation order, short-circuiting, and LIFO drop rules as runtime execution.

### 5.2 Wall 2 TCB Impact (`+0 LOC`, `+0` Crates)
- `gift-verifier` (`Wall 2`) verifies `GFC1 v2` proof certificates over Zone A `M0-ANF` (`core_m0`), which is already a flat sequential ANF representation.
- Evaluation-order desugaring, two-phase `var` hoisting, and `ScopeStack` unwind lowering occur entirely in untrusted `P3.5`/`P4.0` (`Wall 1`).
- **Net Wall 2 TCB delta: `+0` LOC, `+0` crates.**

### 5.3 Diagnostic Integration (`gift.diag.v1`, `Doc 44`)

Lock A9 requires **zero** new diagnostic prefixes and integrates cleanly into existing `gift.diag.v1` codes:

| Diagnostic Code | Severity | Phase | Trigger Condition | `MachineApplicable` Fix |
| :--- | :--- | :--- | :--- | :--- |
| **`E-MVS-SELF-ALIAS`** (`sub_kind = AssignTargetMutatedInRhs`) | Error | `P4.1` | Assignment `p = rhs` (or `p += rhs`) where `rhs` mutates a place aliasing `p`'s root (e.g., `xs[f()] = pop(var xs)`). | Hoist `let _val = <rhs>; <p> = _val;` before assignment. |
| **`E-TYP-ARRAY-REPEAT-NOT-COPY`** | Error | `P1.0` | Array repeat literal `[e; N]` where `type_of(e)` is not `Copy`. | Replace with `std.coll.fill(N, () => e)`. |
| **`W-TYP-DUP-MAP-KEY`** *(from Doc 66)* | Warning | `P1.0` | Duplicate constant key in `[k1: v1, k2: v2]` literal (last value wins per `[EVAL-MAP-BATCH-INSERT]`). | Remove shadowed earlier key-value entry. |
| **`W-EVAL-SHORT-CIRCUIT-PURE-TRAP`** | Warning | `P2.5` | Constant-known LHS of `&&`/`\|\|`/`??` makes RHS statically unreachable (e.g., `false && expr`). | Simplify to constant LHS or remove dead RHS. |

---

## 6. Formal Architecture Decision Record (`ADR-093`)

### `ADR-093`: Universal Strict Left-to-Right Evaluation Order, Two-Phase MVS-2A Assignment Sequencing & Unified Reverse-LIFO Unwind

- **Status:** **LOCKED** (Milestone 40 — v1.0 Irreversible Class A9)
- **Context:** Unspecified evaluation order (C/C++, OCaml) destroys portability and DST determinism, while Rust's RHS-before-LHS assignment rule (`xs[f()] = g()` running `g()` first) violates developer intuition and creates a rift between `place = rhs` and `f(a, b)`. Meanwhile, naive LHS-borrow-before-RHS breaks ergonomic MVS-2A patterns like `xs[i] = xs[i] + 1` and `xs[f()] = xs.len()`. Finally, mixing `let`/`var` bindings, `with` handlers, `?` early returns (both `Result::Err` and `Option::None`), `Cancel`, `Halt`, and durable `compensate` frames requires a single, unambiguous unwind order that holds bit-for-bit across `Rust-0`, `gift-vm`, and `SimRuntime` DST.
- **Decision:**
  1. Lock **Universal Strict Left-to-Right Source Evaluation Order** (`§1`–`§2`) for 100% of Gift v1.0 constructs, including named arguments (`f(b: e1, a: e2)`), method receivers, pipelines, record literals, record updates (`..base` first, then fields L-to-R), tuples, lists, `[k: v]` map literals, interpolations, and binary operators.
  2. Lock **Two-Phase MVS-2A Sequencing (`[EVAL-ARGS-VAR-2PHASE]` & `[EVAL-ASSIGN-MVS2A]`)**: evaluate all index expressions and value/RHS expressions strictly L-to-R into ANF temporaries *before* acquiring `&mut` borrows, and statically reject target-mutating RHS aliases (`xs[f()] = pop(var xs)`) via `E-MVS-SELF-ALIAS`.
  3. Lock the **Unified Reverse-LIFO `ScopeStack`** (`§3`) across `TempFrame`, `BindingFrame`, `HandlerFrame`, and `CompensateFrame`, with declaration/index-order field drops for plain data aggregates (`[A9-DROP-STRUCT]`), `Option::None` `?` treated as normal `Ok` (no `compensate`), and `Halt` freezing durable `compensate` stacks (Law 19 R8).
  4. Perform 100% of evaluation-order and unwind lowering in `P3.5`/`P4.0` (`L1-MemIR` ANF) before backend divergence, guaranteeing bit-exact 3-backend parity (`Rust-0` $\equiv$ `gift-vm` $\equiv$ `SimRuntime`).
- **Rejected Alternatives & Rationale:**
  1. *Unspecified Argument Order (C/C++/OCaml):* Permanently rejected — destroys `SimRuntime` DST bit-exactness, breaks human/AI reasoning, and causes cross-backend divergence.
  2. *Rust-Style RHS-Before-LHS Assignment (`place = rhs` evaluates `rhs` first):* Rejected — violates universal L-to-R source order (`xs[f()] = g()` surprising developers) when Two-Phase MVS-2A ANF hoisting already solves `E0502` cleanly while keeping L-to-R order!
  3. *Allowing `xs[f()] = pop(var xs)` via Runtime Bounds Check:* Rejected — invalidates `P2.5` static Zone A bounds proofs (`_i < xs.len()`) and invites subtle off-by-one bugs; requiring explicit hoisting via `E-MVS-SELF-ALIAS` is 100% sound and zero-ambiguity.
  4. *Evaluating Named Arguments in Formal Parameter Declaration Order Instead of Source Order:* Rejected — forces readers to jump to the callee's definition just to know whether `f(b: step1(), a: step2())` runs `step1()` or `step2()` first.
  5. *Custom User-Defined `Drop` Trait on Plain Data Types:* Rejected — violates Law 5 (7 irreducible constructs, no `trait`/`impl`), complicates `Rust-0` codegen, and creates hidden side effects on pure value drops; `with` handlers and `compensate` cover 100% of resource and saga cleanup explicitly.
- **Consequences:**
  - Zero evaluation-order ambiguity anywhere in Gift v1.0.
  - Zero `rustc` `E0502`/`E0597` borrow-checker leaks on assignments, mutating methods, or tail expressions.
  - 100% bit-exact trace parity across `Rust-0`, `gift-vm`, `P3.75 const`, and `SimRuntime` DST.
  - `+0` global keywords, `+0` `@`, `+0` Wall 2 TCB LOC.

---

## 7. 25-Point Supreme Audit Constitution Compliance Verification

| Law(s) | Constitutional Requirement | Lock A9 Verification | Status |
| :--- | :--- | :--- | :---: |
| **Laws 1–3** | Zero-fear-of-backend-complexity; pure design only; full ADR rationale | Complexity absorbed in `P3.5`/`P4.0` `L1-MemIR` ANF normalizer; zero Rust code written; full `ADR-093` with 5 rejected alternatives | **PASS** |
| **Laws 4–6** | Zero `@`; 7 constructs; frozen 30 global keywords | `+0` `@`, `+0` constructs, `+0` global keywords | **PASS** |
| **Laws 7–8** | `UpperIdent`/`LowerIdent` partition; zero-turbofish; clean ops | 100% compliant across all syntax examples and EBNF rules | **PASS** |
| **Law 9** | Zero magic-number operational limits | All stack/compensation budgets live in `gift.toml [limits.*]` | **PASS** |
| **Laws 12–14** | Dual-Wall `{syn, sha2}` Wall 2 hygiene; 3-Zone isolation | `+0` LOC / `+0` crates to Wall 2 TCB; Zone A bounds proofs preserved by `AssignTargetMutatedInRhs` | **PASS** |
| **Law 15** | MVS-2A zero-lifetime ergonomics & zero-`unsafe` `Rust-0` | Two-Phase ANF hoisting eliminates `E0502` on `xs[f()] = xs.len()` and `xs[f()].push(xs.len())` with `#![forbid(unsafe_code)]` | **PASS** |
| **Laws 16–19** | Typestate/CPS, `RelPlan` SQL short-circuit safety, 4-Way Outcome Lattice & R1–R8 | SQL `CASE WHEN` preserves `&&`/`\|\|` short-circuiting; `Ok`/`Fail`/`Cancel`/`Halt` unwind table matches R1–R8 & Doc 70 100% | **PASS** |
| **Laws 22–25** | Air-gapped `P3.75 const`, `gift.diag.v1` `MA` patches, zero-drift SSOT | `P3.75 const` shares `L1-MemIR` ANF; `E-MVS-SELF-ALIAS` provides `MachineApplicable` fix; reconciled with Docs 60, 64, 66, 67, 70 | **PASS** |
