# 69. Gift v1.0 Irreversible Lock A6a: Complete Variance, Subtyping & Existential Soundness Proof

> **Milestone:** 39 (v1.0 Irreversible Architectural Locks — Pure Design Only, Zero Rust Implementation)  
> **Problem Solved:** **v1.0 Irreversible Problem A6a** — Complete Variance Table, Subtyping Algebra, Existential Typestate (`Design<*>`) Opening/Skolem Non-Escape, Covariant Capability Attenuation (`Session<out Role>`), and Coherent-Handle Nominal Invariance  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Supersedes / Tightens:**  
> - `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md` (§3.3 Variance, §2 Coherence)  
> - `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Subtyping & Preservation)  
> - `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (§1.2 `[S-FN]`, `[S-CON-VAR]`, §1.3 Core Rules)  
> - `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` (§2 `Design.load_any` & `match`)  
> - `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (§2.3 `E-TYP-*` Registry)  
> - `52_STDLIB_30_M36_SIGNATURE_AND_DIMENSION_UNIFICATION.md` (`Option`, `StaleView`, `Untrusted`, `Secret`, `Vec`, `BoundedVec`, `Map`)  
> - `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md` (§1.2 `TyNode`, §1.4 Case 7 `TyNode::Fn`)  
> **Surface & TCB Cost:** **+0 Global Keywords** (frozen at 30) · **+0 `@` Attributes** · **+0 LOC Wall 2 (`gift-verifier`) TCB**

---

## 0. Executive Verdict: Why A6a Is a v1.0 Irreversible Lock

Variance, subtyping, and existential unpacking cannot be retrofitted after v1.0 without breaking every downstream library's binary compatibility, source compatibility, and soundness proofs:

1. **Weakening invariance to covariance later** is a *semver-minor* relaxation, whereas **tightening unsound covariance to invariance later** is a *catastrophic breaking change* (Java's covariant arrays `ArrayStoreException`, TypeScript's bivariant method parameters, early Scala existential unsoundness).
2. **M38 Audit Catch (`56_` L476–485):** During M39 hostile review of `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md`, we caught a latent soundness hole in `unify` Case 7 (`TyNode::Fn`): while it verified `p1.mutability == p2.mutability`, it dispatched all parameters—including `var` parameters—through contravariant `unify(p2.ty, p1.ty)` instead of strict bidirectional invariance (`τ₁ ≡ τ₂`). Under Gift's ACI error-union subtyping (`DbErr <: DbErr | NetErr`) and typestate subtyping (`Escrow<Funded> <: Escrow<*>`), this would have allowed a classic mutable-aliasing type confusion.
3. **Zero-`unsafe` Rust-0 & Zone A Zero-Alloc Alignment:** In a systems language with MVS-2A value semantics (`CowArc<[T]>` buffers, Zone A stack-bounded `BoundedVec<T, N>`), variance MUST satisfy **both** type-theoretic preservation **and** zero-hidden-$O(N)$-allocation / zero-`unsafe` lowering.

This specification locks the **complete, closed, mathematically proven** variance algebra, subtyping lattice, and existential calculus for Gift v1.0, closing all **4 classic soundness holes** with zero new keywords and zero Wall 2 TCB expansion.

---

## 1. Variance Algebra & The Permanent Zero-Bivariance Law

### 1.1 The 3-Element Variance Lattice $\mathcal{V}$

Gift v1.0 defines a **strictly 3-element variance algebra** (bivariance is **permanently non-existent**):

$$\mathcal{V} = \{\text{Cov}, \text{Contra}, \text{Inv}\}$$

with partial order (precision / subtyping-permissiveness):
$$\text{Inv} \sqsubset \text{Cov}, \qquad \text{Inv} \sqsubset \text{Contra}, \qquad \text{Cov} \sqcap \text{Contra} = \text{Inv}$$

and variance composition operator $\otimes : \mathcal{V} \times \mathcal{V} \to \mathcal{V}$ (for nested type constructor $F\langle G\langle T \rangle \rangle$ where $F$ has variance $v_1$ and $G$ has variance $v_2$):

| $v_1 \otimes v_2$ | $\text{Cov}$ (`out`) | $\text{Contra}$ (`in`) | $\text{Inv}$ *(default)* |
| :--- | :---: | :---: | :---: |
| **$\text{Cov}$ (`out`)** | $\text{Cov}$ | $\text{Contra}$ | $\text{Inv}$ |
| **$\text{Contra}$ (`in`)** | $\text{Contra}$ | $\text{Cov}$ | $\text{Inv}$ |
| **$\text{Inv}$ *(default)*** | $\text{Inv}$ | $\text{Inv}$ | $\text{Inv}$ |

**Algebraic Properties:** $(\mathcal{V}, \otimes, \text{Cov})$ is a commutative monoid with identity $\text{Cov}$ and absorbing element $\text{Inv}$.

### 1.2 Why `bivariant` Is Permanently Banned (`E-TYP-BIVARIANT-BANNED`)

In languages that infer variance from structural usage alone, an unused (phantom) type parameter `T` has zero positive and zero negative occurrences, yielding a 4th lattice top element $\text{Biv}$ ($\forall A, B.\; F\langle A \rangle <: F\langle B \rangle$).

**Counterexample (Catastrophic Financial & Multi-Tenant Soundness Collapse):**
In Gift v1.0, critical safety invariants rely on **phantom type parameters** that do not appear in runtime fields:
```gift
export type Money<C: Currency> = { amount: Decimal<C::SCALE> }
export type Id<Entity> = opaque U64
export type Query<'t, Row, B> = opaque { ... }
```
If unused parameters were inferred as bivariant:
- `Money<Usd> <: Money<Eur>` would hold whenever `Usd::SCALE == Eur::SCALE` (both `2`), allowing silent addition of US Dollars and Euros — destroying **Law 20 (Financial Exactness)**!
- `Id<Order> <: Id<User>` would hold universally, collapsing nominal ID safety!
- `Query<'t1, Row, B> <: Query<'t2, Row, B>` would allow cross-tenant SQL query leakage — destroying **Law 18 (Multi-Tenant Isolation)**!

**Gift v1.0 Zero-Bivariance Constitution:**
1. **Default Is Always `Inv`:** Every unannotated type parameter `<T>` (whether used or phantom) has exact variance $\Phi.\text{var}(F, i) = \text{Inv}$. Gift **never** infers `Cov`, `Contra`, or `Biv` for nominal declarations.
2. **Explicit Opt-In Only (`out` / `in`):** A nominal `type` or `effect` parameter is covariant iff explicitly declared `out T`, and contravariant iff explicitly declared `in T`. There is no `bivariant` keyword or modifier; attempting to rely on or declare bivariance is rejected (`E-TYP-BIVARIANT-BANNED` / `E-TYP-VARIANCE-VIOLATION`).
3. **Declaration-Site Polarity Check (`P1.0`):** For every nominal declaration `F<v₁ α₁, ..., vₙ αₙ>`, `gift-check` computes the occurrence polarity $\text{occ}(\alpha_i, \text{body}(F)) \subseteq \{\text{Pos}, \text{Neg}, \text{Inv}\}$ across all fields and effect operation signatures:
   - `out αᵢ` is valid iff $\text{occ}(\alpha_i) \subseteq \{\text{Pos}\}$ (empty set allowed **only** for explicit capability/witness types such as `Session<out Role: RoleSpec>`, never yielding bivariance because `out` admits only $A <: B \implies F\langle A \rangle <: F\langle B \rangle$, never $B <: A$).
   - `in αᵢ` is valid iff $\text{occ}(\alpha_i) \subseteq \{\text{Neg}\}$.
   - Unannotated `αᵢ` (`Inv`) is valid for any occurrence set.
   - Any violation emits **`E-TYP-VARIANCE-VIOLATION`** (`P1.0`).

---

## 2. Master Variance Table for Every Gift v1.0 Type Constructor

### 2.1 Representation-Cost & Zero-`unsafe` Coercion Discipline

Before proving each entry, we state the **Systems Variance Law** governing Gift v1.0 (unifying Law 14 Zone A Zero-Alloc, Law 15 MVS-2A Zero-`unsafe` Rust-0, and Law 19 Performance Predictability):

> **Systems Variance Law (`SVL-1`):** A type constructor $F\langle \dots \rangle$ may declare `out T` (covariant) or `in T` (contravariant) **only if**:
> 1. **Type-Theoretic Soundness:** Every operation on immutable values of $F\langle T \rangle$ preserves Progress & Preservation under subtyping; **AND**
> 2. **$O(1)$ Zero-Heap-Allocation Coercion:** Whenever $A <: B$, coercing $F\langle A \rangle \to F\langle B \rangle$ in `P3.5`/`P7` Rust-0 codegen takes strictly **$O(1)$ time, zero heap allocations, and zero `unsafe` code** (never silently cloning an $O(N)$ heap buffer or transmuting across distinct element layouts).

### 2.2 Complete Locked Variance Table

| # | Type Constructor / Binding Form | Parameter(s) | Exact Locked Variance | Coercion Cost ($A <: B$) | Formal Soundness Proof & Rationale |
| :-: | :--- | :--- | :--- | :--- | :--- |
| **1** | **`fn(A) -> B ! E with Eff`** | `A` (`let` param)<br>`var A` (`var` param)<br>`B` (return)<br>`! E` (ACI error union)<br>`with Eff` (effect row)<br>Zone $Z$ | `A`: **Contravariant** (`in`)<br>`var A`: **STRICTLY INVARIANT** (`Inv`)<br>`B`: **Covariant** (`out`)<br>`! E`: **Covariant** (`out`, `$<:_{\text{err}}$`)<br>`with Eff`: **Covariant** (`out`, `$<:_{\text{row}}$`)<br>$Z$: **Covariant** ($Z_A <: Z_B <: Z_C$) | $O(1)$ wrapper / zero-alloc | Standard arrow polarity `[S-FN-V2]`: a function accepting wider `let` inputs, returning narrower outputs, failing with fewer errors, requiring fewer effects, and running in a stricter zone is safely substitutable. A `var A` parameter desugars to `(in A, out A)` $\implies \text{Contra} \sqcap \text{Cov} = \text{Inv}$ (Hole 1). |
| **2** | **`Option<out T>`** (`T?`) | `T` | **Covariant** (`out T`) | $O(1)$ stack/register | Immutable 2-variant algebraic sum `Some(T) \| None`; `T` occurs strictly positively ($\text{occ}(T) = \{\text{Pos}\}$). Contains $\le 1$ element, so widening `Some(a)` to `Some(coerce(a))` is $O(1)$ zero-alloc in Rust-0. Mutation requires a `var` binding, which enforces strict invariance on the `var` place. |
| **3** | **`Vec<T>`** | `T` | **STRICTLY INVARIANT** (`Inv`) | N/A (exact match) | Contiguous `CowArc<[T]>` heap buffer. Although MVS-2A immutable values have no shared `&mut` aliasing, subtyping in Gift includes layout-changing tag coercions (`DbErr <: DbErr \| NetErr`, `Escrow<Funded> <: Escrow<*>`). Making `Vec<T>` covariant would either require UB `transmute` across unequal `size_of` (violating `-F unsafe_code`) or hidden $O(N)$ heap allocation on every upcast (violating `SVL-1`). Use `Vec<Escrow<*>>` directly or explicit `xs \|> map(x => x)` when $O(N)$ widening is intended. |
| **4** | **`BoundedVec<T, const N: UInt>`** | `T`<br>`const N` | `T`: **STRICTLY INVARIANT** (`Inv`)<br>`N`: **STRICTLY INVARIANT** (`Inv`) | N/A (exact match) | Zone A fixed-capacity stack buffer `[Option<T>; N]` / `[MaybeUninit<T>; N]`. Covariance in `T` would cause hidden $O(N)$ stack copies and break contiguous layout; `N` is a compile-time array capacity (`Inv`). Dynamic length bounds (`len <= N`) are handled by flow-SMT linear-length refinement (`40_`), not capacity subtyping. |
| **5** | **`Map<K: Hash + Eq, V>`** | `K`<br>`V` | `K`: **STRICTLY INVARIANT** (`Inv`)<br>`V`: **STRICTLY INVARIANT** (`Inv`) | N/A (exact match) | **`K` is doubly forced `Inv`:** (a) `get(k: K)` uses `K` contravariantly while `keys()` yields `K` covariantly ($\text{Contra} \sqcap \text{Cov} = \text{Inv}$); (b) `K: Hash + Eq` depends on a `coherent handle`, which is strictly nominal/invariant (Hole 4) — changing `K` would break hash bucket / B-tree invariants. **`V` is `Inv`** by `SVL-1` to ban hidden $O(N)$ `CowArc` tree/table reallocation and preserve zero-`unsafe` Rust-0 codegen. |
| **6** | **`Session<out Role: RoleSpec>`** | `Role` | **Covariant** (`out Role`) | $O(1)$ zero-cost (identical ABI) | Read-only capability witness (`actor_id() -> ActorId`, `role() -> Role`); `Role` never appears in negative or `var` position. Enables monotonic privilege attenuation `Session<Admin> <: Session<Analyst>` (Hole 3). |
| **7** | **`StaleView<out T>`** | `T` | **Covariant** (`out T`) | $O(1)$ stack/register | Read-only snapshot wrapper `opaque { value: T, captured_at: WallTime }`; `T` occurs strictly positively. Widening `StaleView<Escrow<Funded>> <: StaleView<Escrow<*>>` preserves staleness (never upgrades integrity to `Verified`) and costs $O(1)$ zero-alloc. |
| **8** | **`Untrusted<out T>`** | `T` | **Covariant** (`out T`) | $O(1)$ zero-cost (`#[repr(transparent)]`) | Mode 3 integrity taint wrapper `opaque T`; `T` occurs strictly positively. Because `Untrusted` is the top taint level ($\text{Verified} \sqsubset \text{StaleView} \sqsubset \text{Untrusted}$), widening `Untrusted<A> <: Untrusted<B>` can never strip taint or bypass `verify_with`. |
| **9** | **`Secret<out T>`** | `T` | **Covariant** (`out T`) *(CT-guarded)* | $O(1)$ zero-cost (`#[repr(transparent)]`, CT-safe) | Mode 3 confidentiality wrapper `opaque T` (`ZeroizeOnDrop`); `T` occurs strictly positively. Widening `Secret<A> <: Secret<B>` can never declassify (`Public <: Secret` only). **CT-Preservation Side Condition (`[S-SECRET-CT]`):** widening `Secret<A> <: Secret<B>` is permitted iff the coercion is branch-free constant-time (e.g., `Public -> Secret`, `Role` attenuation, or branchless tag-prepend with identical secret-independent timing; secret-dependent branching is rejected by `E-IFC-SECRET-BRANCH`). |
| **10** | **`Design<S>`** (`D<S>`, $S \subseteq \mathcal{S}_D$) | State set `S` | **Covariant in state set `S`** ($S_1 \subseteq S_2 \subseteq \mathcal{S}_D$) | $O(1)$ tag wrap | Immutable value of `D<S₁>` is a subtype of `D<S₂>` whenever $S_1 \subseteq S_2$ (`D<Funded> <: D<Funded \| Disputed> <: D<*>`). Reading common fields is sound across all $s \in S_2$; calling state-specific `on` transitions requires `var` (strictly invariant) and narrow state $S \subseteq \text{from}(on)$ (Hole 2). |
| **11** | **`var` bindings & parameters** (`var x: T`, `fn(var x: T)`) | Place type `T` | **STRICTLY INVARIANT** (`Inv`) | N/A (exact match) | A `var` place is simultaneously readable (`out T`) and writable (`in T`) across its lifetime or call boundary. By $\text{Cov} \sqcap \text{Contra} = \text{Inv}$, passing or aliasing `var x: A` as `var y: B` requires $A \equiv B$ (`E-TYP-VAR-INVARIANCE`, Hole 1). |

**Additional Built-In Constructors (Completeness Audit):**
- **Tuples `(T₁, ..., Tₙ)` & Named Tuples `(k₁: T₁, ..., kₙ: Tₙ)`:** **Covariant** in each component (`out Tᵢ`, $O(1)$ stack coercion).
- **Fixed Arrays `[T; N]`:** **Invariant** in both `T` and `N` (Zone A contiguous stack layout, `SVL-1`).
- **Refinement / Financial / Branded Types:** `Money<C: Currency>`, `Decimal<const S>`, `Qty<D, S>`, `Tenant<'t>`, `Id<E>`, `BoundedMap<K, V, N>`, `BoundedSet<T, N>`, `Set<T>` are all **STRICTLY INVARIANT** in every parameter (preventing phantom bivariance, coherent-handle collisions, and $O(N)$ copies).

---

## 3. Closing Soundness Hole 1: `var` × ACI `! E1 | E2` Subtyping

### 3.1 The Classic Mutable-Aliasing Exploit

Under Gift's ACI error-union subtyping (`39_` `[S-ERR-SUBSET]`):
$$\Phi \vdash \text{DbErr} <:_{\text{err}} \text{DbErr} \mid \text{NetErr}$$

Consider the following hostile Gift program attempting to exploit covariant widening on a `var` parameter:

```gift
type DbErr = | Deadlock | ConnLost
type NetErr = | Timeout | DnsFail

fn poison(var e: DbErr | NetErr) {
    e = NetErr.Timeout              // Legal: NetErr <: DbErr | NetErr
}

fn exploit() -> DbErr {
    var local_err: DbErr = DbErr.Deadlock
    poison(var local_err)           // <-- ATTACK: passes `var DbErr` as `var (DbErr | NetErr)`!
    local_err                       // Unsoundly returns NetErr.Timeout at static type DbErr!
}
```

**Why This Destroys Type Safety:**
If `poison(var local_err)` were accepted via `[T-SUB]`, `poison` would legally assign `NetErr.Timeout` into the caller's `local_err` slot (whose runtime representation and caller-side static type are `DbErr`). Upon returning to `exploit()`, matching on `local_err` expects only `DbErr.Deadlock | DbErr.ConnLost`, causing **undefined discriminant confusion** and violating Progress & Preservation.

The exact same attack applies to **contravariant narrowing** (`var wide: DbErr | NetErr` passed to `fn read_db(var e: DbErr)` — reading `e` inside `read_db` observes a `NetErr` at static type `DbErr`) and to **typestate** (`var esc: Escrow<Funded>` passed to `fn mutate_any(var e: Escrow<*>)` — writing `Escrow<Cancelled>` into `esc` breaks `esc`'s `Escrow<Funded>` typestate invariant!).

### 3.2 Formal Proof of `var` Strict Invariance

**Lemma 1 (MVS-2A State-Passing Equivalence of `var` Parameters):**
In Core $\lambda_{\text{Gift}}$ v2 (`20_`, `60_`), every function with a `var` parameter:
$$f : (\dots, \texttt{var } \tau_i, \dots) \xrightarrow{Z} \tau_{\text{ret}} \;!\; \mathcal{E} \mid \varepsilon$$
desugars in `L1-MemIR` to a pure MVS-2A state-passing function returning the updated place value:
$$\llbracket f \rrbracket : (\dots, \tau_i^{\text{in}}, \dots) \xrightarrow{Z} (\tau_{\text{ret}}, \tau_i^{\text{out}}) \;!\; \mathcal{E} \mid \varepsilon \qquad (\text{with } \tau_i^{\text{in}} = \tau_i^{\text{out}} = \tau_i)$$

For $\llbracket f \rrbracket$ to be a subtype of $\llbracket g \rrbracket$ (parameter $\tau'_i$) under standard arrow subtyping `[S-FN]`:
1. **Input position (contravariant):** $\Phi; \Sigma \vdash \tau'_i <: \tau_i$
2. **Output write-back position (covariant):** $\Phi; \Sigma \vdash \tau_i <: \tau'_i$

By antisymmetry of nominal/structural subtyping on value types (ACI error unions are canonicalized via $\text{nf}(\mathcal{E})$ so $\mathcal{E}_1 <:_{\text{err}} \mathcal{E}_2 \land \mathcal{E}_2 <:_{\text{err}} \mathcal{E}_1 \iff \text{nf}(\mathcal{E}_1) = \text{nf}(\mathcal{E}_2)$):
$$\Phi; \Sigma \vdash \tau'_i <: \tau_i \;\land\; \Phi; \Sigma \vdash \tau_i <: \tau'_i \;\Longleftrightarrow\; \Phi; \Sigma \vdash \tau_i \equiv \tau'_i \qquad \blacksquare$$

### 3.3 Locked Typing, Subtyping & Unification Rules (Patching Docs `39_` & `56_`)

#### Rule `[S-FN-V2]` (Replaces `39_` `[S-FN]`):
$$\frac{
\begin{array}{c}
\forall i.\; \mu_i = \mu'_i \qquad
\forall i.\; \begin{cases}
\Phi; \Sigma \vdash \tau'_i <: \tau_i & \text{if } \mu_i = \text{Let} \;\text{(Contravariant)} \\
\Phi; \Sigma \vdash \tau_i \equiv \tau'_i & \text{if } \mu_i = \text{Var} \;\text{(Strictly Invariant)}
\end{cases} \\
\Phi; \Sigma \vdash \tau_{\text{ret}} <: \tau'_{\text{ret}} \qquad \Phi \vdash \mathcal{E} <:_{\text{err}} \mathcal{E}' \qquad \Phi \vdash \varepsilon <:_{\text{row}} \varepsilon' \qquad Z <: Z'
\end{array}
}{
\Phi; \Sigma \vdash (\overline{\mu_i\, \tau_i}) \xrightarrow{Z} \tau_{\text{ret}} \;!\; \mathcal{E} \mid \varepsilon \;<\!:\; (\overline{\mu'_i\, \tau'_i}) \xrightarrow{Z'} \tau'_{\text{ret}} \;!\; \mathcal{E}' \mid \varepsilon'
} \;\text{[S-FN-V2]}$$

#### Rule `[T-CALL-VAR]` (Call-Site `var` Argument Checking):
$$\frac{
\begin{array}{c}
\Gamma(p) = (\tau_p, \text{Var}, \text{Owned}, \ell_{\text{sec}}) \qquad \text{disjoint\_places}(\overline{p_{\text{var}}}) \\
\Phi; \Sigma \vdash \tau_p \equiv \tau_{\text{param}} \qquad \text{(NO } \text{[T-SUB]} \text{ coercion permitted!)}
\end{array}
}{
\Gamma; \Sigma; \Phi \vdash_{\text{arg}} \texttt{var } p : \texttt{var } \tau_{\text{param}} \dashv \Gamma'
} \;\text{[T-CALL-VAR]}$$

#### Rule `[T-ASSIGN-VAR]` (Direct Assignment Into a `var` Place — Covariant RHS Remains Sound!):
$$\frac{
\Gamma(p) = (\tau_p, \text{Var}, \omega, \ell_p) \quad \omega \neq \text{Borrowed} \qquad \Gamma; \Sigma; \Phi \vdash_Z e : \tau_e \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma_1 \qquad \Phi; \Sigma \vdash \tau_e <: \tau_p
}{
\Gamma; \Sigma; \Phi \vdash_Z (p = e) : () \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma_1[p \mapsto (\tau_p, \text{Var}, \text{Owned}, \ell_p)]
} \;\text{[T-ASSIGN-VAR]}$$
*(Note the exact asymmetry: writing a subtype `DbErr` directly into `var wide: DbErr | NetErr` via `wide = DbErr.Deadlock` IS sound because `wide`'s static type remains `DbErr | NetErr`. Passing `var local_err: DbErr` to a `var e: DbErr | NetErr` parameter is strictly forbidden because the callee can write `NetErr` back into `local_err`.)*

#### Patch to `56_` `gift-check` (`check_subtype` Case 7 — `TyNode::Fn`):
```text
    | (TyNode::Fn(f_exp), TyNode::Fn(f_act)) if f_exp.params.len() == f_act.params.len():
        for (p_exp, p_act) in zip(f_exp.params, f_act.params):
          if p_exp.mutability != p_act.mutability:
            return Err(emit_mutability_mismatch(ctx, p_exp, p_act, site_span))
          match p_exp.mutability:
            | Mut::Let =>
                -- Contravariant: actual param must accept expected param (p_exp <: p_act)
                check_subtype(ctx, p_exp.ty, p_act.ty, exp_prov, act_prov, site_span)?
            | Mut::Var =>
                -- STRICTLY INVARIANT: exact equivalence required (E-TYP-VAR-INVARIANCE)
                unify_invariant(ctx, p_exp.ty, p_act.ty, exp_prov, act_prov, site_span)
                  .map_err(|_| emit_var_invariance(ctx, p_exp.ty, p_act.ty, site_span))?
```

**Diagnostic Contract (`E-TYP-VAR-INVARIANCE`, `P1.0`):**
- **Trigger:** Any call-site `var` argument or higher-order function `var` parameter where `actual <: expected` (or `expected <: actual`) holds via subtyping, yet `actual ≢ expected`.
- **Diagnostic Output:** Emits 3-span blame showing (1) the `var` argument site, (2) the local `var` binding declaration (`DbErr`), and (3) the callee `var` parameter signature (`DbErr | NetErr`), with an explicit explanation that `var` parameters are strictly invariant to prevent invalid writes back into the caller's variable.

---

## 4. Closing Soundness Hole 2: `Design<*>` Existential Opening & Skolem Escape

### 4.1 Existential Semantics of `Design<*>`

For any `design D` declaring a closed, finite set of states $\mathcal{S}_D = \{S_1, \dots, S_k\}$ (`states { S1, ..., Sk }`):
- A **concrete typestate** $D\langle S_i \rangle$ has exact state $S_i \in \mathcal{S}_D$.
- A **subset typestate** $D\langle S_1 \mid S_2 \rangle$ represents a value whose runtime state lies in $\{S_1, S_2\} \subseteq \mathcal{S}_D$.
- The **existential typestate** $D\langle * \rangle$ (returned by `D.load_any(id)` or stored in `Vec<D<*>>`) is formally a **bounded existential package** over $\mathcal{S}_D$:

$$D\langle * \rangle \;\triangleq\; \exists S \in \mathcal{S}_D.\; D\langle S \rangle$$

### 4.2 Formal Pack, Common-Field Projection & Unpack/Open Rules

#### 1. Existential Packing (`[T-PACK-EXIST]`):
Any concrete or subset typestate $D\langle S \rangle$ ($S \subseteq \mathcal{S}_D$, $S \neq \emptyset$) packs cleanly into $D\langle * \rangle$ in $O(1)$ time:
$$\frac{\Gamma; \Sigma; \Phi \vdash_Z e : D\langle S \rangle \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma' \qquad \emptyset \neq S \subseteq \mathcal{S}_D}{\Gamma; \Sigma; \Phi \vdash_Z \text{pack}(S, e) : D\langle * \rangle \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'} \;\text{[T-PACK-EXIST]}$$
*(Subsumed automatically by `[S-TYPESTATE]` since $S \subseteq \mathcal{S}_D = *$.)*

#### 2. Read-Only Common-Field Projection (`[T-PROJ-EXIST]`):
Let $\text{common\_fields}(D) = \text{bare\_fields}(D) \cup \bigcap_{s \in \mathcal{S}_D} \text{state\_fields}(D, s)$ (where two state fields match only if both field name and exact type agree across every $s \in \mathcal{S}_D$). Common fields are readable directly on `D<*>` without opening:
$$\frac{\Gamma; \Sigma; \Phi \vdash_Z e : D\langle S \rangle \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma' \qquad (f : \tau_f) \in \bigcap_{s \in S} \text{fields}(D, s)}{\Gamma; \Sigma; \Phi \vdash_Z e.f : \tau_f \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'} \;\text{[T-PROJ-EXIST]}$$
If $f \notin \bigcap_{s \in S} \text{fields}(D, s)$, `P2.5` emits **`E-TYP-STATE-FIELD-UNAVAILABLE`**.

#### 3. Existential Opening Inside `match` (`[T-MATCH-DESIGN-OPEN]`):
Matching a scrutinee $e_0 : D\langle * \rangle$ supports two forms of arms, verified exhaustive over $\mathcal{S}_D$ by Maranget's algorithm (`E-TYP-EXHAUSTIVENESS`):
- **Concrete State Arm (`D<Sᵢ> as x => eᵢ`):** Narrows `x` to concrete $D\langle S_i \rangle$ (full access to `Sᵢ`'s state fields and `from Sᵢ -> ...` transitions).
- **Existential Open Arm (`D<S> as x => e_body` or wildcard `_` / multi-state subset):** Unpacks the existential at incremented lexical level $\ell_{\text{arm}} = \ell_{\text{cur}} + 1$ by introducing a **fresh rigid state Skolem** $S_{\text{skolem}}$:

$$\frac{
\begin{array}{c}
\Gamma; \Sigma; \Phi \vdash_Z e_0 : D\langle * \rangle \;!\; \mathcal{E}_0 \mid \varepsilon_0 \dashv \Gamma_1 \qquad S_{\text{skolem}} \text{ fresh at level } \ell_{\text{arm}} = \ell(\Gamma_1) + 1 \\
\Gamma_1, (S_{\text{skolem}} : \text{State}_D @ \ell_{\text{arm}}), (x : D\langle S_{\text{skolem}} \rangle, \mu, \text{Owned}, \ell_{\text{sec}}) ; \Sigma; \Phi \vdash_Z e_{\text{body}} : \tau_{\text{res}} \;!\; \mathcal{E}_1 \mid \varepsilon_1 \dashv \Gamma_2 \\
\mathbf{S_{\text{skolem}} \notin \text{ftv}(\tau_{\text{res}}) \;\land\; S_{\text{skolem}} \notin \text{ftv}(\mathcal{E}_1) \;\land\; S_{\text{skolem}} \notin \text{ftv}(\varepsilon_1) \;\land\; S_{\text{skolem}} \notin \text{ftv}(\Gamma_2|_{\text{outer}})}
\end{array}
}{
\Gamma; \Sigma; \Phi \vdash_Z (\texttt{match } e_0 \{ \dots \mid D\langle S \rangle \texttt{ as } x \Rightarrow e_{\text{body}} \}) : \tau_{\text{res}} \;!\; \text{nf}(\mathcal{E}_0 \mid \mathcal{E}_1) \mid (\varepsilon_0 \cup \varepsilon_1) \dashv \Gamma_2|_{\text{outer}}
} \;\text{[T-MATCH-DESIGN-OPEN]}$$

#### 4. Existential Opening Inside `spec` (`[T-SPEC-DESIGN-OPEN]`):
Inside `spec` clauses (`must`, `forbid`, `conserves`, `property`), a parameter or quantifier over `d: D<*>` opens $S_{\text{skolem}}$ as a universally quantified finite-state variable in Wall 1 SMT / Wall 2 `GFC1 v2`:
$$\frac{
\Gamma, (S_{\text{skolem}} : \text{State}_D @ \ell_{\text{spec}}), (d : D\langle S_{\text{skolem}} \rangle) \vdash_{\text{spec}} P(d) : \text{Bool}
}{
\Gamma \vdash_{\text{spec}} (\forall d : D\langle * \rangle.\; P(d)) : \text{Bool}
} \;\text{[T-SPEC-DESIGN-OPEN]}$$
Because `P(d) : Bool` is a ground Boolean formula (`S_skolem ∉ ftv(Bool) = ∅`), Skolem escape is **structurally impossible** in `spec`! In `P6` lowering to SMT-LIB / `GFC1 v2`, $\forall S_{\text{skolem}} \in \mathcal{S}_D$ expands cleanly over the finite closed state enum $\mathcal{S}_D$ (zero higher-order quantifiers in Wall 2!).

### 4.3 Proof of Skolem Non-Escape (`E-TYP-EXISTENTIAL-ESCAPE`)

**Theorem 2 (Existential Skolem Non-Escape & $O(1)$ Level-Based Detection):**
In `gift-check` (`56_` §1.2), extend `TyNode` with:
```text
| StateSkolem(DesignDefId, SkolemId, Level, ProvId)  -- Rigid unpacked state S_skolem at arm level
```
Every unification variable `?α` created outside the `match` arm has lexical level $\ell_\alpha \le \ell_{\text{outer}} < \ell_{\text{arm}}$. During `occurs_and_adjust_level(ctx, vid, target_level, ty, prov)` (already fused in a single pass in `56_` §1.2):
```text
| TyNode::StateSkolem(design_id, sk_id, sk_level, sk_prov):
    if sk_level > target_level:
      return Err(emit_existential_escape(ctx, design_id, sk_id, sk_prov, prov))  -- E-TYP-EXISTENTIAL-ESCAPE
```

**Exhaustive Case Analysis of All 4 Escape Vectors:**
1. **Direct Arm Return Escape:**
   ```gift
   fn leak(e: Escrow<*>) {
       let escaped = match e {
           Escrow<S> as x => x      // Expected outer ?α has level ℓ_outer < ℓ_arm -> E-TYP-EXISTENTIAL-ESCAPE!
       }
   }
   ```
   *(Fix: annotate `let packed: Escrow<*> = ...` or return `x as Escrow<*>`, which triggers `[T-PACK-EXIST]` and erases $S_{\text{skolem}}$ before leaving the arm!)*
2. **Outer `var` Mutation Escape:**
   ```gift
   var stash = Option.None          // ?α has level ℓ_outer
   match e {
       Escrow<S> as x => { stash = Option.Some(x) }  // Unifying ?α with Escrow<S_skolem> -> E-TYP-EXISTENTIAL-ESCAPE!
   }
   ```
3. **Closure Capture Escape:**
   ```gift
   let f = match e {
       Escrow<S> as x => () => x    // Closure return type mentions S_skolem -> E-TYP-EXISTENTIAL-ESCAPE!
   }
   ```
4. **Cross-Opening Confusion (Two Distinct Existentials):**
   ```gift
   fn pair_same<S>(a: Escrow<S>, b: Escrow<S>) -> Bool { a.id == b.id }

   match (e1, e2) {
       (Escrow<S1> as a, Escrow<S2> as b) =>
           pair_same(a, b)          // S1 ≠ S2 rigid Skolems -> E-TYP-MISMATCH (distinct existential states!)
   }
   ```
**Proof:** Because every exit channel from a `match` arm (return type $\tau_{\text{res}}$, error set $\mathcal{E}_1$, effect row $\varepsilon_1$, and outer `var` places in $\Gamma_2|_{\text{outer}}$) has lexical level $\le \ell_{\text{outer}} < \ell_{\text{arm}}$, any attempt to unify a type containing `StateSkolem(_, _, l_arm, _)` with an outer type or metavariable triggers `sk_level > target_level` and aborts in `P1.0` with **`E-TYP-EXISTENTIAL-ESCAPE`**. Hence no value of type `D<S_skolem>` can ever outlive its opening arm. $\blacksquare$

### 4.4 Proof for `Vec<Escrow<*>>`: Common Fields + Exhaustive `match` Dispatch with Zero Unsafe Downcasts

Consider a real-world heterogeneous portfolio of escrows loaded in arbitrary states:

```gift
design Escrow(id: EscrowId) in Db {
    buyer:  AccountId
    seller: AccountId
    amount: Money<Usd>

    states {
        Funded   { funded_at: WallTime }
        Disputed { reason: Text, opened_at: WallTime }
        Released { tx_hash: Bytes32 }
        Cancelled
    }
}

// 1. Read-only common fields directly on Vec<Escrow<*>> (Zero match, zero downcast!)
export fn total_exposure(escrows: Vec<Escrow<*>>) -> Money<Usd> ! ArithErr {
    var total = Money<Usd>.zero()
    for e in escrows {
        total = total +? e.amount          // Valid by [T-PROJ-EXIST]: `amount` is a common bare field!
    }
    total
}

// 2. Exhaustive state-specific dispatch on Vec<Escrow<*>> (Zero unsafe downcasts!)
export fn summarize_portfolio(escrows: Vec<Escrow<*>>) -> PortfolioReport {
    var funded_count: U64 = 0
    var disputed_reasons = Vec.new()
    for e in escrows {
        match e {
            Escrow<Funded> as f    => { funded_count = funded_count + 1 }
            Escrow<Disputed> as d  => { disputed_reasons.push(d.reason) }  // `d.reason` statically proven!
            Escrow<Released> as _  => {}
            Escrow<Cancelled> as _ => {}
        }
    }
    PortfolioReport { funded_count, disputed_reasons }
}
```

**Zero-`unsafe` Rust-0 Lowering Proof (`P7`):**
1. Because $\mathcal{S}_{\text{Escrow}}$ is closed and finite, `Escrow<*>` lowers in `P7` to a standard tagged Rust `enum`:
   ```rust
   // Generated Rust-0 (#![forbid(unsafe_code)])
   pub enum EscrowAny {
       Funded(EscrowFunded),
       Disputed(EscrowDisputed),
       Released(EscrowReleased),
       Cancelled(EscrowCancelled),
   }
   impl EscrowAny {
       #[inline(always)]
       pub fn amount(&self) -> MoneyUsd {
           match self {
               Self::Funded(s)    => s.amount,
               Self::Disputed(s)  => s.amount,
               Self::Released(s)  => s.amount,
               Self::Cancelled(s) => s.amount,
           }
       }
   }
   ```
2. `Vec<Escrow<*>>` lowers directly to `CowArc<[EscrowAny]>`.
3. `e.amount` lowers to `e.amount()`, and `match e` lowers to an exhaustive Rust `match` on `EscrowAny`.
4. **Zero `dyn Any`, zero `TypeId`, zero `downcast_ref`, zero `transmute`, zero `unsafe`**, and **100% `-F unsafe_code` verified**! $\blacksquare$

---

## 5. Closing Soundness Hole 3: `Session<out Role>` Covariant Role Attenuation

### 5.1 Role Hierarchy & Capability Definition

In `std.auth` (`52_`), `RoleSpec` forms a finite, compile-time-verified nominal subtyping poset (e.g., `SystemAdmin <: OrgAdmin <: Admin <: Analyst <: Member <: Viewer`):

```gift
export effect RoleSpec: !CPS {
    const LEVEL: U8
}

export effect Session<out Role: RoleSpec>: !CPS {
    fn actor_id() -> ActorId
    fn role() -> Role
}
```

### 5.2 Formal Proof: Why `Session<Admin> <: Session<Analyst>` Is Sound ONLY Because `Session` Is a Read-Only Witness

**Theorem 3 (Covariant Capability Attenuation Soundness):**
Let $R_1 <: R_2$ be two roles (`Admin <: Analyst`). Under `[S-CON-VAR]` and `[S-ROW-CONG]`:
$$\Phi \vdash \text{Session}\langle R_1 \rangle <:_{\text{cap}} \text{Session}\langle R_2 \rangle$$
is **type-sound** (preserves Progress & Preservation for all well-typed handlers and callees) **if and only if** `Role` occurs strictly positively ($\text{occ}(\text{Role}) \subseteq \{\text{Pos}\}$) in every operation signature of `Session`.

**Proof (Operational Substitution):**
1. **Handler Installation (Provider Side):** A handler `h` installed at the boundary provides `Session<Admin>`. Every operation in `h` is typed at `Role = Admin`:
   - `h.actor_id() : () -> ActorId`
   - `h.role() : () -> Admin`
2. **Callee Invocation (Consumer Side):** A callee `fn view_metrics() with Session<Analyst>` invokes operations expecting `Role = Analyst`:
   - Calling `Session.actor_id()` receives `ActorId` (exact match).
   - Calling `Session.role()` executes `h.role()`, returning a value $v : \text{Admin}$. Because $\text{Admin} <: \text{Analyst}$, by `[T-SUB]` $v$ is a valid value of type `Analyst`.
3. **Necessity (Counterexample If a Contravariant Operation Were Added):**
   Suppose an author attempted to add a negative-position operation to `Session<out Role>`:
   ```gift
   export effect BadSession<out Role: RoleSpec>: !CPS {
       fn role() -> Role
       fn audit_peer(peer_role: Role) -> Bool      // <-- ILLEGAL: Role in contravariant position!
   }
   ```
   If `P1.0` accepted `BadSession<out Role>`, then:
   - A handler `h` for `BadSession<Admin>` implements `audit_peer(peer_role: Admin)` and accesses an `Admin`-only field `peer_role.admin_cert`.
   - Upcasting `BadSession<Admin> <: BadSession<Analyst>` lets a callee call `BadSession.audit_peer(Analyst.default())`.
   - At runtime, `h.audit_peer` receives an `Analyst` where it expects an `Admin`, causing a **runtime type confusion crash**!
   - `P1.0` declaration-site variance checking computes $\text{occ}(\text{Role}, \text{audit\_peer}) = \{\text{Neg}\} \not\subseteq \{\text{Pos}\}$ and immediately rejects `BadSession` with **`E-TYP-VARIANCE-VIOLATION`**.
4. **Privilege Escalation Prevention (`E-EFF-ROLE-ESCALATION`):**
   Attempting to call `fn purge_ledger() with Session<Admin>` from a caller holding only `with Session<Analyst>` checks $\text{Analyst} <: \text{Admin}$, which fails in the `RoleSpec` poset and emits **`E-EFF-ROLE-ESCALATION`** (`P2.0`).
5. **Orthogonality With Rank-2 `'t` Tenant Brand:**
   In `with Tenant<'t> + Session<Admin>`, the tenant brand `'t` is **strictly invariant** (`Inv`, Level-checked Skolem), while `Role` in `Session<out Role>` is **strictly covariant** (`Cov`). Thus an `Admin` of Tenant A can seamlessly call `Analyst` functions for Tenant A, while NEVER crossing to Tenant B (`E-EFF-TENANT-ESCAPE`) and NEVER escalating to `SystemAdmin` (`E-EFF-ROLE-ESCALATION`). $\blacksquare$

---

## 6. Closing Soundness Hole 4: `coherent handle` × Subtyping

### 6.1 The Classic Coherence-vs-Subtyping Soundness Collision

Global coherence (`15_` §2) guarantees that for any coherent contract `E<T₁, ..., Tₙ>` (e.g., `Eq<T>`, `Ord<T>`, `Hash<T>`, `Codec<T>`, `Currency<C>`, `Into<Src, Dst>`), every ground instantiation resolves to **at most one** canonical implementation across the entire program and all transitive `GFI1 v2` packages.

**Two Fatal Exploits If Subtyping Interacted With `coherent handle` Resolution:**

1. **Exploit A (Contravariant / Covariant Dictionary Mis-Selection):**
   - Suppose `coherent handle for Default<Analyst> { fn default() -> Analyst { ... } }` exists. If subtyping allowed `Default<Analyst>` to satisfy `Default<Admin>` (contravariant) or vice versa, calling `Default.default<Admin>()` would return an `Analyst` at static type `Admin` — **unsound**!
   - Suppose `coherent handle for Eq<Admin>` exists. If subtyping allowed `Eq<Admin>` to satisfy `Eq<Analyst>` (covariant), calling `Eq.eq<Analyst>(a1, a2)` would pass `Analyst` values to `Admin`'s equality function — **unsound**!

2. **Exploit B (Silent Behavioral Divergence / Broken `Map<K, V>` Hash-Eq Law):**
   - Suppose both `coherent handle for Hash<Escrow<Funded>>` and `coherent handle for Hash<Escrow<*>>` exist with different hash formulas.
   - If `coherent handle` lookup allowed subtyping fallback, then inserting an `Escrow<Funded>` into a container might hash under `Hash<Escrow<Funded>>` while looking it up via an upcasted context might hash under `Hash<Escrow<*>>` — silently breaking hash lookup, Wall 2 SMT axiomatization determinism, and Salsa 2022 open-world stability!

### 6.2 Formal Lock: Strict Nominal Ground-Type Invariance for `coherent handle`

#### Rule `[COH-DECL-INV]` (Ban on Coherent Handles for Variance-Annotated Effects):
$$\frac{
\text{effect } E\langle v_1 \alpha_1, \dots, v_n \alpha_n \rangle \qquad \exists i.\; v_i \neq \text{Inv}
}{
\texttt{coherent handle } \dots \texttt{ for } E\langle \dots \rangle \;\Longrightarrow\; \textbf{ERROR: }\texttt{E-TYP-COH-NON-INVARIANT}
} \;\text{[COH-DECL-INV]}$$
*(Rationale: Variance-annotated effects such as `Session<out Role>` are **scoped capability effects** resolved via lexical `with` rows, NEVER global `coherent handle` typeclasses.)*

#### Rule `[COH-LOOKUP-INV]` (Strictly Nominal Invariant Lookup in `CoherenceIndex` $\Sigma.\Theta$):
$$\frac{
\begin{array}{c}
(\text{coherent handle}\langle \overline{\beta} \rangle \text{ for } E\langle \overline{\pi_i} \rangle \mapsto \text{impl}) \in \Sigma.\Theta \\
\exists! \theta.\; \forall i.\; \theta(\pi_i) \equiv \tau_i \qquad \text{(Exact syntactic/nominal identity } \equiv\text{, ZERO subtyping } <:\text{!)} \\
\forall C \in \text{bounds}(\text{impl}).\; \Sigma.\Theta \vdash_{\text{coh}} \theta(C)
\end{array}
}{
\Sigma.\Theta \vdash_{\text{coh}} E\langle \overline{\tau_i} \rangle \leadsto (\text{impl}, \theta)
} \;\text{[COH-LOOKUP-INV]}$$

#### Rule `[COH-ERR-UNION-SYNTH]` (ACI Error Unions in Coherent Contexts):
Because an ACI error union `DbErr | NetErr` is a structural set rather than a single nominal head, users cannot declare `coherent handle for Display<DbErr | NetErr>` (`E-TYP-ORPHAN` / `E-TYP-COH-NON-INVARIANT`). Instead, for the closed set of derivable structural contracts (`Display`, `ObsSafe`, `Eq`, `Hash`), `P1.5` synthesizes evidence for $\mathcal{E} = E_1 \mid \dots \mid E_m$ **pointwise from the invariant nominal impls** of each canonical atom $E_j \in \text{atoms}_{\Phi}(\mathcal{E})$, ensuring 100% commutativity, associativity, and idempotence:
$$\frac{\forall a \in \text{atoms}_{\Phi}(\mathcal{E}).\; \Sigma.\Theta \vdash_{\text{coh}} E\langle a \rangle \leadsto \text{impl}_a}{\Sigma.\Theta \vdash_{\text{coh}} E\langle \text{nf}(\mathcal{E}) \rangle \leadsto \text{DispatchSum}(\{\text{CanonTag}(a) \mapsto \text{impl}_a\})} \;\text{[COH-ERR-UNION-SYNTH]}$$

**Theorem 4 (Global Coherence & Monomorphization Uniqueness Under Subtyping):**
For every ground obligation `Coherent(E<τ₁, ..., τₙ>)`:
1. Because `[COH-LOOKUP-INV]` uses exact nominal equivalence $\equiv$ (never $<:$) and `CoherenceIndex` $\Sigma.\Theta$ is verified overlap-free under open-world Robinson unification (`E-TYP-OVERLAP`, `15_` §2), **at most one** `CoherentImpl` matches `E<τ₁, ..., τₙ>`.
2. Inserting or removing any subtyping coercion `[T-SUB]` anywhere in a program can **never** alter which `CoherentImpl` is selected for a given ground type.
3. Wall 2 (`gift-verifier`) receives one unique, canonical SMT axiomatization per ground `(E, τ₁..τₙ)` across all modules and packages. $\blacksquare$

---

## 7. Master Meta-Theorem: Progress & Preservation for Core $\lambda_{\text{Gift}}$ v2 + A6a

**Theorem 5 (Complete Type Soundness Under Variance, Subtyping & Existentials):**
Extend Core $\lambda_{\text{Gift}}$ v2 (`20_`, `39_`) with the locked Variance Table (§2.2), `[S-FN-V2]`, `[T-CALL-VAR]`, `[T-ASSIGN-VAR]`, `[T-PACK-EXIST]`, `[T-PROJ-EXIST]`, `[T-MATCH-DESIGN-OPEN]`, `[T-SPEC-DESIGN-OPEN]`, `[S-SECRET-CT]`, `[COH-DECL-INV]`, and `[COH-LOOKUP-INV]`. Then:

1. **Preservation (Subject Reduction):** If $\emptyset; \Sigma; \Phi \vdash_Z e : \tau \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'$ and $\langle e, \mathcal{M} \rangle \longrightarrow \langle e', \mathcal{M}' \rangle$ with well-typed store $\Sigma; \Phi \vdash \mathcal{M}$, then $\Sigma; \Phi \vdash \mathcal{M}'$ and $\emptyset; \Sigma; \Phi \vdash_Z e' : \tau' \;!\; \mathcal{E}' \mid \varepsilon' \dashv \Gamma''$ with $\tau' <: \tau$, $\mathcal{E}' <:_{\text{err}} \mathcal{E}$, $\varepsilon' <:_{\text{row}} \varepsilon$.
   - *Proof Sketch (New Cases):*
     - **Call with `var` arg (`[T-CALL-VAR]`):** By Lemma 1, the callee receives a place of exact type $\tau_p \equiv \tau_{\text{param}}$; any assignment `[T-ASSIGN-VAR]` writes a value of type $\tau_e <: \tau_{\text{param}} \equiv \tau_p$, preserving store typing $\mathcal{M}'(p) : \tau_p$.
     - **Existential Open (`[T-MATCH-DESIGN-OPEN]`):** At runtime, $e_0$ reduces to $\text{pack}(S_k, v)$ with $S_k \in \mathcal{S}_D$ and $v : D\langle S_k \rangle$. Substituting $[S_{\text{skolem}} \mapsto S_k, x \mapsto v]$ into $e_{\text{body}}$ yields a well-typed term of type $\tau_{\text{res}}[S_{\text{skolem}} \mapsto S_k]$. Because $S_{\text{skolem}} \notin \text{ftv}(\tau_{\text{res}}) \cup \text{ftv}(\mathcal{E}_1) \cup \text{ftv}(\varepsilon_1) \cup \text{ftv}(\Gamma_2|_{\text{outer}})$, the substitution is the identity on all outer types, preserving exact $\tau_{\text{res}}$.
     - **Covariant `Session<out Role>` (`[S-CON-VAR]`):** Every `Session` operation returns `Role` positively; substituting a handler at $R_1 <: R_2$ produces $v : R_1$, which satisfies $v : R_2$ by `[T-SUB]`.
     - **Coherent Evidence (`[COH-LOOKUP-INV]`):** Strictly invariant lookup guarantees exact ground parameter match at monomorphization (`P3.5`), preserving operational equivalence.
2. **Progress:** Every well-typed closed expression $e$ either is a value, is a handled `fail`/`yield` control effect, or takes a deterministic reduction step (never getting stuck on an invalid enum tag, missing state field, role confusion, or missing coherent dictionary).
3. **Zero Wall 2 TCB Expansion:** All variance, Skolem non-escape, and coherence checks discharge in `P1.0`/`P1.5`/`P2.0`/`P2.5` (`gift-check`), emitting zero new opcodes or rules to `GFC1 v2` or Wall 2 `gift-verifier` (`+0 LOC`). $\blacksquare$

---

## 8. Diagnostic Registry Additions & SSOT Patch Ledger

### 8.1 New / Unified `gift.diag.v1` Diagnostic Codes (`P1.0` / `P1.5`)

| Code | Severity | Pass | Auto-Fix | Exact Trigger Condition |
| :--- | :---: | :---: | :---: | :--- |
| **`E-TYP-VAR-INVARIANCE`** | `Error` | `P1.0` | `HP` | Passing or aliasing a `var` binding/parameter at a supertype or subtype (`var e: DbErr` passed as `var e: DbErr \| NetErr`, or vice versa) |
| **`E-TYP-EXISTENTIAL-ESCAPE`** | `Error` | `P1.0` | `HP` | Rigid unpacked state Skolem `S_skolem` from `Design<*>` `match` arm escapes via return type, outer `var`, error/effect row, or returned closure |
| **`E-TYP-VARIANCE-VIOLATION`** | `Error` | `P1.0` | `Man` | Type parameter declared `out T` appears in negative/invariant position, or `in T` appears in positive/invariant position (canonicalizes `15_` `E-VAR-POSITION-VIOLATION`) |
| **`E-TYP-BIVARIANT-BANNED`** | `Error` | `P1.0` | `Man` | Attempting to declare or rely on bivariant subtyping on any type constructor or phantom parameter |
| **`E-TYP-COH-NON-INVARIANT`** | `Error` | `P1.5` | `Man` | Declaring a `coherent handle` for a variance-annotated capability effect (e.g., `Session<out Role>`) or structural ACI error union |

*(Existing codes reused without duplication: `E-EFF-ROLE-ESCALATION` (`P2.0`), `E-TYP-STATE-FIELD-UNAVAILABLE` (`P2.5`), `E-TYP-OVERLAP` / `E-TYP-ORPHAN` (`P1.5`), `E-IFC-SECRET-BRANCH` (`P2.0`).)*

### 8.2 Exact SSOT Synchronization Patches

| Target Doc | Section / Line | Exact Patch Locked by M39 A6a |
| :--- | :--- | :--- |
| **`15_`** | §3.3 L203 | Rename `E-VAR-POSITION-VIOLATION` $\to$ canonical `E-TYP-VARIANCE-VIOLATION`; add `[COH-DECL-INV]` banning `coherent handle` on `out`/`in` effects. |
| **`39_`** | §1.2 L78–82 | Replace `[S-FN]` with `[S-FN-V2]` enforcing strict invariance $\tau_i \equiv \tau'_i$ on `var` parameters; add `[T-CALL-VAR]`, `[T-PROJ-EXIST]`, `[T-MATCH-DESIGN-OPEN]`, `[COH-LOOKUP-INV]`. |
| **`44_`** | §2.3 `E-TYP-*` | Register the 5 new orthogonal codes in §8.1 (`E-TYP-VAR-INVARIANCE`, `E-TYP-EXISTENTIAL-ESCAPE`, `E-TYP-VARIANCE-VIOLATION`, `E-TYP-BIVARIANT-BANNED`, `E-TYP-COH-NON-INVARIANT`). |
| **`52_`** | L117, L121, L123, L1096 | Explicitly annotate `Option<out T>`, `Untrusted<out T>`, `StaleView<out T>`, `Secret<out T>`; confirm `Vec<T>`, `BoundedVec<T, const N: UInt>`, `Map<K: Hash + Eq, V>` remain strictly invariant. |
| **`56_`** | §1.2 L129 & §1.4 L476–485 | Add `TyNode::StateSkolem(DesignDefId, SkolemId, Level, ProvId)` with level-escape check `E-TYP-EXISTENTIAL-ESCAPE`; patch Case 7 `TyNode::Fn` to enforce `unify_invariant` for `Mut::Var` parameters (`E-TYP-VAR-INVARIANCE`). |

---

## 9. Permanent 25-Point Supreme Audit Constitution Verification

| Law | Compliance Verdict | Concrete Verification Evidence in Doc 69 |
| :-: | :---: | :--- |
| **1. Zero-Fear-of-Backend-Complexity** | **PASS** | Fused single-pass Remy/Kiselyov level check handles `StateSkolem` escape in $O(1)$ amortized time while keeping `Design<*>` & `Vec<Escrow<*>>` surface syntax effortless. |
| **2. Pure Design First** | **PASS** | Pure formal specification & soundness proofs; zero Rust implementation code written. |
| **3. Full Knowledge Preservation** | **PASS** | Records exact counterexamples for all 4 holes, `SVL-1` rationale for `Vec`/`Map` invariance, and phantom-type rationale for banning `bivariant`. |
| **4. Zero-`@` Surface Law** | **PASS** | Zero `@` tokens anywhere in variance, existential, or coherence syntax. |
| **5. 7 Irreducible Constructs** | **PASS** | Uses only `type`, `effect`, `fn`, `handle`, `spec`, `design`, `use`. |
| **6. 30 Global Keywords Freeze** | **PASS** | **+0** global keywords (`out` remains contextual; `in`/`var`/`match` already frozen). |
| **7. Lexer-Enforced Naming** | **PASS** | 100% `UpperIdent` types/effects/states (`Escrow`, `Funded`, `DbErr`, `RoleSpec`); `LowerIdent` fns/fields. |
| **8. Zero-Turbofish & Clean Ops** | **PASS** | `<T>`, `-> T ! E`, `x => expr`, call-site `var` in `Arg` only; zero `::` paths. |
| **9. Zero Arbitrary Limits** | **PASS** | No hardcoded limits; state sets $\mathcal{S}_D$ are finite by syntax, not arbitrary caps. |
| **10–11. Anti-NIH & 5 Impossibilities** | **PASS** | Standard Hindley-Milner/Remy level checking + Maranget exhaustiveness; decidable `P1.0` checking (zero undecidable subtyping). |
| **12–13. Dual-Wall & Evidence Lattice** | **PASS** | **+0 LOC** Wall 2 (`gift-verifier`) TCB; `spec` existential opening lowers to finite ground enum quantification in `GFC1 v2`. |
| **14. 3-Zone / Mode 3 Isolation** | **PASS** | `SVL-1` protects Zone A `BoundedVec<T, N>` zero-alloc; `Untrusted<out T>`, `StaleView<out T>`, and CT-guarded `Secret<out T>` preserve Mode 3 IFC/TINI. |
| **15. MVS-2A Zero-Lifetime Ergonomics** | **PASS** | `var` strict invariance (`[T-CALL-VAR]`) + `Vec`/`Map` invariance + tagged `EscrowAny` enum guarantee 100% `-F unsafe_code` Rust-0 lowering. |
| **16. Typestate & CPS Soundness** | **PASS** | `Design<*>` existential unpacking + `StaleView<out T>` covariance compose cleanly with `PersistedCps` yields. |
| **17–18. Unified `\|>` & Multi-Tenant** | **PASS** | `Session<out Role>` covariant attenuation + invariant Rank-2 `'t` `Tenant<'t>` formally verified orthogonal. |
| **19–22. Recovery, Finance, Evolution, Supply Chain** | **PASS** | Zero-bivariance guarantees `Money<Usd> ≢ Money<Eur>`; `coherent handle` nominal invariance guarantees open-world `GFI1 v2` stability. |
| **23–25. Diagnostics, Cache, SSOT** | **PASS** | 5 orthogonal `gift.diag.v1` codes registered; exact SSOT patch ledger across Docs `15_`, `39_`, `44_`, `52_`, `56_`. |
