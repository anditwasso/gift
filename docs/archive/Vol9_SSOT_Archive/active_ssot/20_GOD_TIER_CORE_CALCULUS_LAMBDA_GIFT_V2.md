# Core Calculus $\lambda_{\text{Gift}}$ v2 — Complete Unified Formal Specification (M1–M33)

**Document ID:** `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`  
**Target Version:** Gift v1.0 (Pure Design Specification — Zero Rust Implementation)  
**Scope:** Unifies all Milestone 1–33 formal innovations—zone stratification, MVS-2A borrow-safe ownership, Leijen-style scoped effect rows with 0-shot `Fail<E>`, affine-with-cancel-finalizer continuations, 4-way Outcome & 5-level Idempotency lattices, typestate-indexed persistent designs with `PersistedCps<S>` `StaleView` decay, Rank-2 existential tenant brands, Mode-3 IFC security types, coherent effect-as-typeclass resolution, and Hoare Evidence Lattice / Wall 2 `GFC1 v2` soundness—into a single cohesive core calculus.

---

## 1. Syntax of Core $\lambda_{\text{Gift}}$ v2

$\lambda_{\text{Gift}}$ v2 is a call-by-value, zone-stratified, row-polymorphic algebraic-effect calculus with Mutable Value Semantics (MVS-2A), typestate-indexed persistent entities, Rank-2 existential tenant brands, and Mode-3 security labels. Surface Gift v1.0 (7 top-level constructs, 30 global keywords, zero `@` attributes) elaborates deterministically into Core $\lambda_{\text{Gift}}$ v2 prior to `gift-memir` and `gift-verify`.

### 1.1 Zones, Kinds, and Security Labels

```ebnf
Zone       Z ::= Z_A | Z_B | Z_C
Kind       κ ::= ★                        (* proper value types *)
               | Nat                      (* compile-time natural N, S *)
               | Zone                     (* zone level *)
               | Curr                     (* Currency phantom tag *)
               | Brand                    (* Rank-2 tenant brand 't *)
               | StateSet                 (* non-empty subset of design states *)
               | Row                      (* effect row *)

ConfLabel  c ::= Public | Secret          (* Confidentiality: Public ⊑_C Secret *)
IntegLabel ι ::= Verified | Untrusted | StaleView
                                          (* Integrity: Verified ⊑_I StaleView ⊑_I Untrusted *)
```

**Zone Stratification Order:**
$$Z_A <: Z_B <: Z_C$$
- **$Z_A$ (`core_m0`)**: Pure, total (`BoundedFold`), zero-heap-allocation, SMT-decidable kernel (`M0-ANF`).
- **$Z_B$ (`dist_m2`)**: Durable `PersistedCps<S>` orchestration, algebraic effects, sagas, typed channels, and `RelPlan` queries.
- **$Z_C$ (`host_rt`)**: Unbounded host runtime, FFI, raw I/O, and untrusted ingress boundaries.

### 1.2 Types, Effect Rows, and Security Modes

```ebnf
Type       T ::= Unit | Never | Bool | Char
               | I8 | I16 | I32 | I64 | I128 | Int
               | U8 | U16 | U32 | U64 | U128 | UInt
               | F32 | F64 | Decimal<S> | Money<C>
               | Str<N> | Text | Bytes | [T; N]
               | { ℓ_1 : T_1, ..., ℓ_n : T_n }               (* record *)
               | Σ_i K_i(T_i)                                (* sum / ADT *)
               | (x_1 : T_1, ..., x_n : T_n) ->_Z T ! E with ε
                                                             (* zone-indexed fn *)
               | ∀(α : κ). T                                 (* universal *)
               | ∃'t. T                                      (* Rank-2 tenant brand *)
               | D<S>                                        (* typestate-indexed design *)
               | Cont<T, R, E, ε>                            (* affine continuation *)
               | Tenant<'t> | Session<R> | Query<'t, Row, B> (* capability / rel types *)
               | Untrusted<T> | Verified<T> | StaleView<T> | Secret<T>
                                                             (* Mode-3 security wrappers *)
               | α                                           (* type variable *)

EffectRow  ε ::= ⟨⟩                                          (* empty row *)
               | ⟨ L | ε ⟩                                   (* row extension; ordered *)
               | ρ                                           (* row variable *)

EffLabel   L ::= Fail<E>                                     (* 0-shot typed error *)
               | Yield<T>                                    (* PersistedCps suspension *)
               | Tenant<'t>                                  (* active tenant capability *)
               | Session<R>                                  (* active role capability *)
               | DbTx<ι_idemp>                               (* transactional boundary *)
               | Compensate                                  (* saga compensation scope *)
               | ScopeLease                                  (* affine resource lease *)
               | E<T_1, ..., T_n>                            (* user / coherent effect *)
```

**Mode-3 Product Lattice ($\mathcal{L}_{\text{sec}} = \mathcal{C} \times \mathcal{I}$):**
$$(\text{Public}, \text{Verified}) \text{ (clean)} \qquad (\text{Secret}, \text{Verified}) \text{ (confidential)} \qquad (\text{Public}, \text{Untrusted}) \text{ (tainted)}$$
Information flow is permitted iff:
$$(c_1, \iota_1) \le_{\text{flow}} (c_2, \iota_2) \iff (c_1 \sqsubseteq_C c_2) \;\land\; (\iota_2 \sqsubseteq_I \iota_1)$$
Wait-free type constructors: `Untrusted<T>` sets $\iota = \text{Untrusted}$; `StaleView<T>` sets $\iota = \text{StaleView}$ (read-only snapshot, mutation forbidden); `Verified<T>` restores $\iota = \text{Verified}$ solely via `TaintGate`; `Secret<T>` sets $c = \text{Secret}$ (`!Display`, `!Codec`, `!Persist`, `size_of` redacted outside `std.crypto`).

**Typestate-Indexed Designs $D\langle S \rangle$:**
For a persistent design $D$ with finite state graph $(\mathcal{S}_D, \to_D)$ and initial state $s_0 \in \mathcal{S}_D$, a type $D\langle S \rangle$ is indexed by a non-empty state set $S \subseteq \mathcal{S}_D$ (with existential wildcard $D\langle \_ \rangle \triangleq D\langle \mathcal{S}_D \rangle$). Fields common to all $s \in S$ project directly; variant-specific fields require pattern narrowing (`match` / `is`).

### 1.3 Places, Values, and Expressions

```ebnf
Place      p ::= x                                           (* local binding *)
               | p.ℓ                                         (* field projection *)
               | p[e]                                        (* indexed slice/array place *)

Arg      arg ::= var p                                       (* call-site mutable borrow *)
               | e                                           (* by-value / shared borrow *)

Value      v ::= () | true | false | n | dec(n, S) | str(w)
               | { ℓ_1 = v_1, ..., ℓ_n = v_n }
               | K_i(v)
               | λ^Z(x_1, ..., x_n). e
               | Λ(α : κ). v | pack<'t, v> as ∃'t. T
               | D<s, ver, v_fields>                         (* design snapshot *)
               | Untrusted(v) | Verified(v) | StaleView(v) | Secret(v)
               | cont(k, σ_unwind)                           (* affine continuation token *)

Expr       e ::= v | p
               | let x = e_1; e_2
               | var x = e_1; e_2
               | p <- e                                      (* MVS place mutation *)
               | e_0(arg_1, ..., arg_n)                      (* call-site var args *)
               | e_0<τ_1, ..., τ_m>(arg_1, ..., arg_n)       (* explicit type app *)
               | if e_1 { e_2 } else { e_3 }
               | match e { K_i(x_i) => e_i }
               | while true { e } | break e                  (* bounded in Z_A via for *)
               | fail e                                      (* 0-shot Fail<E> raise *)
               | catch e_1 { |x| e_2 }                       (* Fail<E> handler *)
               | perform L(e)                                (* algebraic effect op *)
               | handle e with H                             (* scoped effect handler *)
               | resolve E<T_1, ..., T_n>.op(arg_1, ..., arg_k)
                                                             (* coherent contract dispatch *)
               | yield(e)                                    (* PersistedCps suspension *)
               | with Db.tx(cap, idempotency: e_k) { e_body }
               | compensate { e_fwd } on_abort { e_comp }
               | scope_lease(e_acq, e_rel) { |h| e_body }
               | parallel { e_1, ..., e_n }
               | race { e_1, ..., e_n }
               | D.on_m(var p, arg_1, ..., arg_k)            (* typestate transition *)
               | D.reload<S>(e_id) | D.verify_version(p)
               | auth_scope(e_req) { |'t, sess| e_body }     (* introduces ∃'t *)
               | impersonate(e_target, e_reason) { |'t'| e_body }
               | verify_taint(e) | declassify(e)
```

### 1.4 Surface Gift v1.0 to Core $\lambda_{\text{Gift}}$ v2 Elaboration

| Surface Gift v1.0 Construct | Core $\lambda_{\text{Gift}}$ v2 Elaboration |
| :--- | :--- |
| `fn f(x: A) -> B ! E with R` | `f : (x: A) ->_Z B with ⟨Fail<E> \| R⟩` |
| `e?` | `match e { Ok(v) => v, Err(err) => fail err }` (or `Option` `None => fail .NotFound`) |
| `e1 ?? e2` | `match e1 { Some(v) => v, None => e2 }` |
| `x => expr` | `λ^Z(x). expr` (inferred zone & row) |
| `for x in xs { body }` (in $Z_A$) | `BoundedFold(xs, init, λ^{Z_A}(acc, x). body)` |
| `design D(id: Id) in Db { states { ... } }` | State-indexed record $D\langle S \rangle$ + `version: U64` + `on_m` transitions |
| `use mod; coherent handle E<T> { ... }` | Global `CoherenceIndex` entry `E<T> ↦ impl` resolved via `resolve` |

---

## 2. Unified Effect & Outcome Algebra

### 2.1 Desugaring `! E` as a 0-Shot `Fail<E>` Row Effect

To eliminate the dual-channel polymorphism tax on higher-order functions (`fn map<A, B>(xs, f: fn(A) -> B)`), Core $\lambda_{\text{Gift}}$ v2 unifies typed errors and algebraic effects into a single Leijen-style scoped effect row:
$$A \xrightarrow{Z} B \;!\; E \;\text{with}\; R \quad \equiv \quad A \xrightarrow{Z} B \;\text{with}\; \langle \text{Fail}\langle E \rangle \mid R \rangle$$
- **`!Resume` 0-Shot Discipline:** `Fail<E>` is declared with a distinguished 0-shot signature `op raise(e: E) -> Never`. Its canonical handler `catch e_1 { |err| e_2 }` receives no continuation `k` (equivalently, `k` is immediately aborted via `Abort(k)` before `e_2` executes).
- **Default HOF Polymorphism:** Surface HOF signatures without explicit `! E` or `with R` elaborate to $\forall E, \rho.\, (A \to B \;!\; E \text{ with } \rho)$ when instantiated at call sites, defaulting $E = \text{Never}$ and $\rho = \langle\rangle$ when unconstrained (`E-TYP-POLY-DEFAULT`).
- **Ordered Duplicate Labels:** Rows permit duplicate labels (`⟨L | ⟨L | ε⟩⟩`) handled innermost-first (LIFO), with strict occurs-check forbidding recursive rows (`E-RECURSIVE-EFFECT-ROW`).

### 2.2 Affine Continuations with Mandatory Cancel Finalizer (`Cont`)

A continuation `cont(k, σ_unwind) : Cont<T, R, E, ε>` is **affine** (`!Copy`, `!Persist`, cannot escape its `handle` scope). It must be consumed along exactly one of two paths:
1. **`Resume(k, v)`**: Re-enters the delimited continuation `k` with value `v : T`, preserving the active unwind stack `σ_unwind`.
2. **`Abort(k)` (Mandatory Cancel Finalizer)**: Invoked automatically whenever a handler executes `fail e`, returns without calling `resume`, or receives a `Cancel(tid, r)` signal.

**LIFO Unwind Stack $\sigma_{\text{unwind}}$:**
$$\sigma_{\text{unwind}} ::= \epsilon \mid \text{ScopeLease}(\text{rel}) :: \sigma \mid \text{DbTxFrame}(\text{tx\_id}, k_{\text{idemp}}) :: \sigma \mid \text{CompensateFrame}(e_{\text{comp}}, \text{budget}) :: \sigma$$
When `Abort(k)` fires (including across `Db.tx` boundaries per `IDEMP-3`), `σ_unwind` unwinds strictly LIFO:
1. Inner non-DB `ScopeLease` finalizers execute (`rel()`).
2. Active `DbTxFrame` executes SQL `ROLLBACK`.
3. Enclosing outer `CompensateFrame` sagas execute under `[limits.saga]` (unmasking expired forward timeouts).

### 2.3 4-Way Outcome Lattice $(\mathcal{O}, \sqsubseteq_{\mathcal{O}})$

Every computation in $\lambda_{\text{Gift}}$ v2 terminates (or yields) with an outcome in the 4-way total order lattice:
$$\text{Ok}(v) \;\sqsubseteq_{\mathcal{O}}\; \text{Fail}(e) \;\sqsubseteq_{\mathcal{O}}\; \text{Cancel}(\text{tid}, r) \;\sqsubseteq_{\mathcal{O}}\; \text{Halt}(h)$$

| Outcome | Semantics | Recoverability |
| :--- | :--- | :--- |
| $\text{Ok}(v)$ | Normal value completion | Continues normal control flow |
| $\text{Fail}(e)$ | Typed domain error (`Fail<E>`) | Catchable via `catch`; triggers `Abort(Cont)` on unhandled `Cont` |
| $\text{Cancel}(\text{tid}, r)$ | Structured cancellation (e.g., `race` loser, timeout, `LeaseRevoked`) | Unwinds `ScopeLease` & `CompensateFrame` LIFO; non-catchable by `catch` |
| $\text{Halt}(h)$ | Unrecoverable invariant/isolation breach (e.g., `TenantIsolationViolation`, `AMBIGUOUS_HALT`) | Dominates `parallel`/`race` joins; freezes remaining `compensate` stack |

**Join Operator ($\sqcup_{\mathcal{O}}$) for `parallel`:**
$$\text{Ok}(v_1) \sqcup \text{Ok}(v_2) = \text{Ok}(v_1, v_2), \qquad x \sqcup y = \max_{\sqsubseteq_{\mathcal{O}}}(x, y) \text{ otherwise}$$
In `race { e_1, e_2 }`, if branch $i$ yields $\text{Ok}(v)$ or $\text{Fail}(e)$ first, branch $j \neq i$ receives $\text{Cancel}(\text{tid}_j, \text{RaceLost})$; however, if any branch yields $\text{Halt}(h)$ before join completion, $\text{Halt}(h)$ dominates the entire `race` outcome.

### 2.4 5-Level Idempotency Lattice $(\mathcal{I}, \sqsubseteq_{\mathcal{I}})$ & Recovery Laws

Every effect label $L$ and expression $e$ carries an idempotency grade in the 5-level lattice:
$$\text{Pure} \;\sqsubseteq_{\mathcal{I}}\; \text{ReadOnly} \;\sqsubseteq_{\mathcal{I}}\; \text{Idempotent} \;\sqsubseteq_{\mathcal{I}}\; \text{Reconcilable} \;\sqsubseteq_{\mathcal{I}}\; \text{OpaqueNonIdem}$$

Composition of sequential or parallel effects joins their grades: $\iota(e_1; e_2) = \iota(e_1) \sqcup_{\mathcal{I}} \iota(e_2)$.

**Algebraic Recovery Laws (R1–R8) & Nesting Matrix:**
- **R1 (`Retry` Soundness):** `retry(policy) { e }` is well-typed iff $\iota(e) \sqsubseteq_{\mathcal{I}} \text{Reconcilable}$. `retry` over `OpaqueNonIdem` (e.g., `OpaqueNonIdempotentE2`) is statically rejected (`E-REC-RETRY-NON-IDEMPOTENT`).
- **R2 (`Compensate` Soundness):** `compensate { e_fwd } on_abort { e_comp }` requires $\iota(e_{\text{comp}}) \sqsubseteq_{\mathcal{I}} \text{Reconcilable}$; `OpaqueNonIdem` compensation is rejected (`E-REC-COMPENSATE-NON-IDEMPOTENT`).
- **R3 (`Db.tx` $\times$ `CPS` Barrier):** `Db.tx` is non-CPS (`!CPS`). Nesting `retry`, `timeout`, or `yield` inside `Db.tx` is statically rejected (`E-EFF-CPS-IN-NONCPS`). `retry` wrapping `Db.tx` is canonical.
- **R4 (`IDEMP-1` No Compensate Inside Tx):** `compensate` inside `Db.tx` is statically rejected (`E-REC-COMPENSATE-IN-TX`); intra-tx failures use SQL `ROLLBACK`.
- **R5 (`IDEMP-2` Tombstone Closure):** Outer `compensate` after a committed `Db.tx(idempotency: k)` atomically transitions `gift_idempotency[k]` from `CommittedOk` $\to$ `Compensated` under derived key $k_{\text{comp}} = \text{BLAKE3}(\text{"GIFT:IDEMP:COMP:V1\textbackslash 0"} \parallel k)$.
- **R6 (Timeout Unmasking):** Executing `e_comp` during `Cancel`/`Fail` unwinds under `[limits.saga]` budget, unmasking expired forward timeouts.
- **R7 (`Halt` Freeze):** $\text{Halt}(h)$ freezes the remaining `compensate` stack and transitions `gift_idempotency[k]` to `Halted`.
- **R8 (`E2` Outbox Coupling):** External `E2` side-effects inside `Db.tx` must stage into `E2.Outbox` atomically with state transition commits (`CommittedOk`).

---

## 3. Static Typing Judgments

The core typing judgment has the form:
$$\Delta; \Gamma; \Sigma; 't \vdash_Z e : T \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma'$$
where:
- $\Delta$: Type, kind, zone, constraint, and global `CoherenceIndex` environment.
- $\Gamma$: Flow-sensitive MVS-2A place environment $p \mapsto (T, \text{mut} \in \{\text{Let}, \text{Var}\}, \text{state} \in \{\text{Owned}, \text{Moved}, \text{Borrowed}\}, \text{sec} \in \mathcal{L}_{\text{sec}})$.
- $\Sigma$: Active capability & scope stack (active `DbTx`, `CompensateFrame`, `ScopeLease`, and persistent design lock set).
- $'t$: Ambient Rank-2 existential tenant brand (or $\top_{\text{unbranded}}$ outside `auth_scope`).
- $Z$: Current execution zone ($Z_A <: Z_B <: Z_C$).

### 3.1 Zone Stratification & Effect Row Subsumption

$$\frac{\Delta; \Gamma; \Sigma; 't \vdash_{Z'} e : T \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma' \qquad Z' <: Z}{\Delta; \Gamma; \Sigma; 't \vdash_Z e : T \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma'} \quad \text{[T-SUB-ZONE]}$$

$$\frac{\Delta; \Gamma; \Sigma; 't \vdash_Z e : T \;!\; E \;\text{with}\; \varepsilon_1 \dashv \Gamma' \qquad \Delta \vdash \varepsilon_1 <: \varepsilon_2}{\Delta; \Gamma; \Sigma; 't \vdash_Z e : T \;!\; E \;\text{with}\; \varepsilon_2 \dashv \Gamma'} \quad \text{[T-SUB-EFF]}$$

In $Z_A$, `while true` is forbidden unless proven bounded via `BoundedFold` (`for`), and $\text{Yield}\langle T \rangle \notin \varepsilon$.

### 3.2 MVS-2A Call-Site `var` Disjointness & `split_at_mut`

Call-site `var` is syntactically restricted to `Arg ::= var p | e` (`G-VAR-2`). Places $p_1, p_2$ are **disjoint** ($p_1 \bowtie p_2$) iff:
1. Distinct roots: $\text{root}(p_1) \neq \text{root}(p_2)$; or
2. Disjoint fields: $p_1 = p.\ell_1, p_2 = p.\ell_2$ with $\ell_1 \neq \ell_2$; or
3. **Proven Disjoint Indices (`split_at_mut`):** $p_1 = p[i], p_2 = p[j]$ and $\Delta \vdash_{\text{SMT}} i \neq j$ (lowering to safe `core::slice::split_at_mut` with zero `unsafe`; otherwise rejected with `E-MVS-ALIAS-INDEX`).

$$\frac{
\begin{array}{c}
\Delta; \Gamma \vdash f : (\text{var } x_1 : T_1, \dots, x_k : T_k) \xrightarrow{Z} T \;!\; E \;\text{with}\; \varepsilon \\
\forall i \in \text{VarArgs}.\; \Gamma(p_i) = (T_i, \text{Var}, \text{Owned}, \_) \qquad \forall i \neq j \in \text{VarArgs}.\; \Delta \vdash p_i \bowtie p_j \\
\forall m \in \text{ValArgs}.\; \Delta; \Gamma_m; \Sigma; 't \vdash_Z e_m : T_m \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma_{m+1}
\end{array}
}{\Delta; \Gamma; \Sigma; 't \vdash_Z f(\overline{\text{var } p_i}, \overline{e_m}) : T \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma'} \quad \text{[T-APP-VAR]}$$

**Non-Escape & Parallel Disjointness:**
- **`[T-VAR-NO-ESCAPE]`**: Any closure $\lambda^Z(\overline{y}).\, e$ that escapes its defining block or is passed to `handle`/`spawn` must have $\text{fv}(e) \cap \text{VarPlaces}(\Gamma) = \emptyset$ (`E-MVS-VAR-ESCAPE`).
- **`[T-PAR-DISJOINT]`**: In `parallel { e_1, e_2 }`, the mutable place write-sets must satisfy $\text{Writes}(e_1) \bowtie (\text{Reads}(e_2) \cup \text{Writes}(e_2))$ (`E-MVS-PARALLEL-VAR-RACE`).

### 3.3 Typestate `StaleView` Decay Across `PersistedCps` Yields (`TS-CPS-1..3`)

Define the yield-decay operator $\text{decay}(\Gamma)$ pointwise on bindings in $\Gamma$:
$$\text{decay}(T) = \begin{cases} \text{StaleView}\langle D\langle S \rangle \rangle & \text{if } T = D\langle S \rangle \text{ and } D \text{ is persistent in } \text{Db} \\ T & \text{otherwise} \end{cases}$$

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; 't \vdash_{Z_B} e : T_{\text{yield}} \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma_1 \\
\text{DbTx} \notin \Sigma \qquad \text{Yield}\langle T_{\text{yield}} \rangle \in \varepsilon
\end{array}
}{\Delta; \Gamma; \Sigma; 't \vdash_{Z_B} \text{yield}(e) : T_{\text{resume}} \;!\; E \;\text{with}\; \varepsilon \dashv \text{decay}(\Gamma_1)} \quad \text{[TS-CPS-2]}$$

$$\frac{
\begin{array}{c}
\text{DbTx}(\_) \in \Sigma \qquad \Gamma(p) = (D\langle S \rangle, \text{Var}, \text{Owned}, \text{Verified}) \\
\text{on\_m} : (S_{\text{from}} \to S_{\text{to}}, \overline{T_i}) \to T_{\text{ret}} \;!\; E \qquad S \subseteq S_{\text{from}}
\end{array}
}{\Delta; \Gamma; \Sigma; 't \vdash_{Z_B} D.\text{on\_m}(\text{var } p, \overline{e_i}) : T_{\text{ret}} \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma[p \mapsto D\langle S_{\text{to}} \rangle]} \quad \text{[TS-CPS-1]}$$

Attempting `D.on_m(var p, ...)` when $\Gamma(p) = \text{StaleView}\langle D\langle S \rangle \rangle$ fails statically with `E-STATE-STALE-ACROSS-YIELD`. Recovery requires `D.reload<S>(id)` or `D.verify_version(p)` inside `Db.tx`, restoring `Verified` integrity.

### 3.4 Rank-2 Existential Tenant Brands & Non-Escape (`TEN-PAR-1`, `TEN-REL-2`)

$$\frac{
\Delta; \Gamma; \Sigma; \top \vdash_{Z_B} e_{\text{req}} : \text{Verified}\langle \text{AuthReq} \rangle \;!\; E \;\text{with}\; \varepsilon \qquad
\Delta, 't : \text{Brand}; \Gamma, \text{sess} : \text{Session}\langle R \rangle; \Sigma; 't \vdash_{Z_B} e_{\text{body}} : T_{\text{out}} \;!\; E \;\text{with}\; \langle \text{Tenant}\langle 't \rangle \mid \varepsilon \rangle \qquad
't \notin \text{fv}(T_{\text{out}}) \cup \text{fv}(E)
}{\Delta; \Gamma; \Sigma; \top \vdash_{Z_B} \text{auth\_scope}(e_{\text{req}}) \{ \mid 't, \text{sess} \mid e_{\text{body}} \} : T_{\text{out}} \;!\; E \;\text{with}\; \varepsilon} \quad \text{[TEN-AUTH-1]}$$

- **Non-Shadowing (`E-EFF-SHADOWED-TENANT`):** `auth_scope` is forbidden if $\text{Tenant}\langle \_ \rangle \in \varepsilon$ (an ambient brand is already active).
- **Impersonation Skolem (`[TEN-IMPERSONATE]`):** `impersonate(target, reason)` requires $\text{Session}\langle \text{SystemAdmin} \rangle \in \Gamma$ and introduces a fresh skolem brand $'t_{\text{imp}}$ with $'t_{\text{imp}} \notin \text{fv}(T_{\text{out}})$ (`E-EFF-TENANT-BRAND-MISMATCH`).
- **Parallel Sharing (`[TEN-PAR-1]`):** Both branches of `parallel { e_1, e_2 }` and `race { e_1, e_2 }` inherit the exact ambient brand $'t$:
$$\frac{\Delta; \Gamma_1; \Sigma; 't \vdash_Z e_1 : T_1 \;!\; E \;\text{with}\; \varepsilon \qquad \Delta; \Gamma_2; \Sigma; 't \vdash_Z e_2 : T_2 \;!\; E \;\text{with}\; \varepsilon \qquad \Gamma_1 \bowtie \Gamma_2}{\Delta; \Gamma_1 \uplus \Gamma_2; \Sigma; 't \vdash_Z \text{parallel} \{ e_1, e_2 \} : (T_1, T_2) \;!\; E \;\text{with}\; \varepsilon} \quad \text{[TEN-PAR-1]}$$
- **Relational Branded Queries (`[TEN-REL-2]`):** Any `Query<Row, B>` capturing a `'t`-branded predicate becomes `Query<'t, Row, B>`; executing it requires $\text{Tenant}\langle 't \rangle \in \varepsilon$ and automatically injects `tenant_id = $t` across all 4 query backends.

### 3.5 Mode-3 Security Types & IFC

$$\frac{\Delta; \Gamma; \Sigma; 't \vdash_Z e : \text{Untrusted}\langle T \rangle \;!\; E \;\text{with}\; \varepsilon}{\Delta; \Gamma; \Sigma; 't \vdash_Z \text{verify\_taint}(e) : \text{Verified}\langle T \rangle \;!\; \text{TaintErr} \;\text{with}\; \varepsilon} \quad \text{[T-TAINT-GATE]}$$

$$\frac{\Delta; \Gamma; \Sigma; 't \vdash_Z e : \text{Secret}\langle T \rangle \;!\; E \;\text{with}\; \varepsilon \qquad \text{AuditCap} \in \Sigma}{\Delta; \Gamma; \Sigma; 't \vdash_Z \text{declassify}(e) : T \;!\; E \;\text{with}\; \langle \text{Audit} \mid \varepsilon \rangle} \quad \text{[T-DECLASSIFY]}$$

Types satisfying $\text{contains\_secret}(T)$ are statically barred from `Display`, `Codec`, `Persist`, and `size_of`/`layout_of` outside `std.crypto` (`E-IFC-SECRET-LEAK`, `E-IFC-SECRET-SIZE-LEAK`).

### 3.6 Coherent Contract Resolution (`effect` + `coherent handle`)

Gift v1.0 realizes trait-free polymorphism via `effect` declarations and globally unique `coherent handle` implementations indexed in $\Delta.\text{CoherenceIndex}$:

$$\frac{
\begin{array}{c}
(E\langle \overline{T_i} \rangle \mapsto \text{impl}) \in \Delta.\text{CoherenceIndex} \\
\text{OrphanOk}(P_{\text{impl}}, E, \overline{T_i}) \qquad \text{NoOverlap}(\Delta.\text{CoherenceIndex}, E, \overline{T_i}) \\
\Delta; \Gamma; \Sigma; 't \vdash_Z \overline{\text{arg}_j} : \text{sig}(\text{impl}.\text{op}) \dashv \Gamma'
\end{array}
}{\Delta; \Gamma; \Sigma; 't \vdash_Z \text{resolve } E\langle \overline{T_i} \rangle.\text{op}(\overline{\text{arg}_j}) : T_{\text{ret}} \;!\; E_{\text{op}} \;\text{with}\; \varepsilon \dashv \Gamma'} \quad \text{[T-COH-RESOLVE]}$$

- **Ordered Covered-Type Orphan Rule (`E-COH-ORPHAN`):** A `coherent handle E<T_1, ..., T_n>` in package $P$ is valid iff $\text{owner}(E) = P$ or $\exists k \in \{1..n\}$ such that $\text{is\_local}(P, T_k)$ and $\forall j < k,\, \text{uncovered\_tyvars}(T_j) = \emptyset$.
- **Open-World Overlap (`E-COH-OVERLAP`):** Pure first-order Robinson unification over normalized `(T_1, ..., T_n)` across all transitive `.gift_iface` modules must find zero unifiable pairs.

---

## 4. Small-Step Operational Semantics & Hoare Evidence Lattice

### 4.1 Machine Configuration

A runtime state is a 6-tuple:
$$\mathcal{M} = \langle e, \mu, \sigma_{\text{db}}, \kappa_{\text{unwind}}, \text{idemp}, \text{log} \rangle$$
- $e$: Active expression or outcome $\text{Ok}(v) \mid \text{Fail}(err) \mid \text{Cancel}(\text{tid}, r) \mid \text{Halt}(h)$.
- $\mu$: MVS-2A heap/stack store mapping places $p$ to values $v$.
- $\sigma_{\text{db}}$: Persistent relational store mapping `(tenant_id, D, id)` $\mapsto$ `(state_tag, version, fields_cbor)`.
- $\kappa_{\text{unwind}}$: LIFO unwind stack of `ScopeLease`, `DbTxFrame`, and `CompensateFrame` entries.
- $\text{idemp}$: Persistent `gift_idempotency` table mapping `(tenant_id, key)` $\mapsto$ `IdempEntry`, where:
  $$\text{IdempEntry} ::= \text{CommittedOk}(\text{req\_hash}, \text{resp}) \mid \text{CommittedFail}(\text{req\_hash}, \text{err}) \mid \text{Compensated}(\text{req\_hash}, k_{\text{comp}}) \mid \text{Halted}(\text{req\_hash}, h)$$
- $\text{log}$: Append-only `GFAUDIT1` / `GFTSPAN2` causal trace.

### 4.2 Core Reduction Rules

**1. Algebraic Effect Capture & `Abort(Cont)` Unwinding:**
$$\langle \mathcal{H}[\text{perform } L(v)], \mu, \sigma_{\text{db}}, \kappa, \text{idemp}, \text{log} \rangle \longrightarrow \langle e_{\text{op}}[v/x, \text{cont}(k, \kappa_{\text{inner}})/k], \mu, \sigma_{\text{db}}, \kappa_{\text{outer}}, \text{idemp}, \text{log} \rangle \quad \text{[E-PERFORM]}$$
where $\mathcal{H}$ is the innermost handler for $L$, $k = \lambda y.\, \mathcal{H}[y]$, and $\kappa = \kappa_{\text{inner}} \cdot \kappa_{\text{outer}}$.

If the handler returns or executes `fail err` without invoking `Resume(k, _)`, `Abort(Cont)` fires before `Fail(err)` propagates:
$$\frac{\kappa_{\text{inner}} = \text{ScopeLease}(\text{rel}) :: \kappa'}{\langle \text{Abort}(\text{cont}(k, \kappa_{\text{inner}}), o), \mu, \sigma_{\text{db}}, \kappa_{\text{outer}}, \dots \rangle \longrightarrow \langle \text{rel}();\, \text{Abort}(\text{cont}(k, \kappa'), o), \mu, \sigma_{\text{db}}, \kappa_{\text{outer}}, \dots \rangle} \quad \text{[E-ABORT-LEASE]}$$

$$\frac{\kappa_{\text{inner}} = \text{CompensateFrame}(e_{\text{comp}}, B) :: \kappa' \qquad o \in \{\text{Fail}(\_), \text{Cancel}(\_, \_)\}}{\langle \text{Abort}(\text{cont}(k, \kappa_{\text{inner}}), o), \mu, \sigma_{\text{db}}, \kappa_{\text{outer}}, \dots \rangle \longrightarrow \langle \text{unmask\_timeout}(e_{\text{comp}}, B);\, \text{Abort}(\text{cont}(k, \kappa'), o), \mu, \sigma_{\text{db}}, \kappa_{\text{outer}}, \dots \rangle} \quad \text{[E-ABORT-COMP]}$$

If $o = \text{Halt}(h)$, `[E-HALT-FREEZE]` skips `CompensateFrame` execution, records `Halted`, and propagates $\text{Halt}(h)$ directly.

**2. `Db.tx(idempotency: k)` & `CommittedOk -> Compensated` Tombstone (`IDEMP-2`):**
$$\frac{\text{idemp}[t, k] = \text{CommittedOk}(h_{\text{req}}, \text{resp}) \qquad \text{hash}(e_{\text{body}}) = h_{\text{req}}}{\langle \text{with Db.tx}(\text{cap}, k) \{ e_{\text{body}} \}, \mu, \sigma_{\text{db}}, \kappa, \text{idemp}, \text{log} \rangle \longrightarrow \langle \text{Ok}(\text{resp}), \mu, \sigma_{\text{db}}, \kappa, \text{idemp}, \text{log} \rangle} \quad \text{[E-IDEMP-HIT]}$$

$$\frac{\text{idemp}[t, k] = \text{Compensated}(h_{\text{req}}, k_{\text{comp}})}{\langle \text{with Db.tx}(\text{cap}, k) \{ e_{\text{body}} \}, \mu, \sigma_{\text{db}}, \kappa, \text{idemp}, \text{log} \rangle \longrightarrow \langle \text{Fail}(\text{IdempotencyCompensated}(k)), \mu, \sigma_{\text{db}}, \kappa, \text{idemp}, \text{log} \rangle} \quad \text{[E-IDEMP-COMP-REJECT]}$$

When an outer `compensate` unwinds a committed transaction keyed by $k$:
$$\frac{k_{\text{comp}} = \text{BLAKE3}(\text{"GIFT:IDEMP:COMP:V1\textbackslash 0"} \parallel k) \qquad \text{idemp}[t, k] = \text{CommittedOk}(h_{\text{req}}, \text{resp})}{\langle \text{CompensateTx}(k, e_{\text{comp}}), \mu, \sigma_{\text{db}}, \kappa, \text{idemp}, \text{log} \rangle \longrightarrow \langle e'_{\text{comp}}, \mu, \sigma'_{\text{db}}, \kappa, \text{idemp}[(t, k) \mapsto \text{Compensated}(h_{\text{req}}, k_{\text{comp}})], \text{log} \rangle} \quad \text{[E-COMPENSATE-TOMBSTONE]}$$
where the state update $\sigma_{\text{db}} \to \sigma'_{\text{db}}$ and the `CommittedOk -> Compensated` transition commit atomically in the same compensation transaction.

**3. Typestate Transition & Optimistic Version CAS (`TS-CPS-1`):**
$$\frac{\sigma_{\text{db}}[t, D, \text{id}] = (s, \text{ver}, f_{\text{old}}) \qquad s \in S_{\text{from}} \qquad p.\text{ver} = \text{ver}}{\langle D.\text{on\_m}(\text{var } p, \overline{v}), \mu, \sigma_{\text{db}}, \dots \rangle \longrightarrow \langle \text{Ok}(v_{\text{ret}}), \mu[p \mapsto D\langle s_{\text{to}}, \text{ver}+1, f_{\text{new}} \rangle], \sigma_{\text{db}}[(t, D, \text{id}) \mapsto (s_{\text{to}}, \text{ver}+1, f_{\text{new}})], \dots \rangle} \quad \text{[E-ON-CAS-OK]}$$
If $s \notin S_{\text{from}}$ or $p.\text{ver} \neq \text{ver}$, `[E-ON-CAS-CONFLICT]` transitions to $\text{Fail}(\text{DbErr.StateConflict})$.

**4. `PersistedCps` Yield & Resume (`TS-CPS-2`, `TEN-CPS-3`):**
On `yield(v)`: the runtime serializes the `GSP2` frame with a MAC-authenticated `CpsTenantHeader(t, lease_id)` and persists it to $\sigma_{\text{db}}$. On resume:
1. `DurableLease.reverify(lease_id, t)` executes before frame decoding.
2. On tenant mismatch $\implies \text{Halt}(\text{TenantIsolationViolation})$; on revocation $\implies \text{Cancel}(\text{tid}, \text{LeaseRevoked})$ unwinding `CompensateFrame` under `SystemCompensateCap`.
3. On success, a fresh existential brand $'t_{\text{resumed}}$ is opened and all live persistent design handles in the frame have type $\text{StaleView}\langle D\langle S \rangle \rangle$.

### 4.3 Hoare Evidence Lattice & Wall 2 Soundness

Every verified specification claim $\varphi$ carries an intrinsic evidence level in the 3-point total order:
$$\text{Trust} \;<\; \text{Dst} \;<\; \text{Proven}$$
- $\text{Proven}$: Discharged by `by smt`, `by induction(...)`, or `by rank(...)` and certified by a `GFC1 v2` proof object in Wall 2 (`gift-verifier`).
- $\text{Dst}$: Exercised under deterministic simulation (`by dst(...)`).
- $\text{Trust}$: Ticketed, time-bounded human attestation (`by trust(reason, ticket, expires)`).

**Transitive Closure Law (`EV-1`):**
$$\text{eff\_lvl}(\varphi) = \min\Big(\text{own}(\varphi),\; \bigsqcap_{\psi \in \text{Assump}(\varphi)} \text{eff\_lvl}(\psi)\Big)$$
- **Anti-Pollution Rule (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`):** If $\text{own}(\varphi) = \text{Proven}$ and $\exists \psi \in \text{Assump}(\varphi)$ with $\text{eff\_lvl}(\psi) < \text{Proven}$, compilation fails unless the caller explicitly downgrades the certificate tag to `VerifiedModulo(ψ)`.
- **Wall 2 `GFC1 v2` Kernel:** `gift-verifier` checks $\vdash_{\text{Wall2}} (\varphi, \pi) : \text{Proven}$ using exclusively 3 primitives over acyclic `M0-ANF` terms: (P1) `0x02 RUP` propositional refutation, (P2) `EqChain` + 2-rule acyclic ADT (`ADT-Inj`, `ADT-Disj`), and (P3) checked `I256` (`[u64; 4]`) Farkas linear arithmetic + 3 ground axioms (`SliceLen`, `NonNegMul`, `EuclidScale`).
- **Hotfix Isolation (`EV-3`):** `gift build --emergency-hotfix --incident INC-...` waives `by trust` expiration only (logging `TrustExpiredOverride` to `GFAUDIT1`) and never weakens or overrides any `Proven` `GFC1 v2` check.

---

## 5. Core Meta-Theorems (Proof Sketches)

### Theorem 1: Type Safety (Progress & Preservation)
*Statement:* If $\emptyset; \Gamma; \Sigma; 't \vdash_Z e : T \;!\; E \;\text{with}\; \varepsilon \dashv \Gamma'$ and $\mu, \sigma_{\text{db}}, \kappa$ are well-typed under $\Gamma, \Sigma$, then either $e$ is a terminal outcome $o \in \{\text{Ok}(v), \text{Fail}(err), \text{Cancel}(\text{tid}, r), \text{Halt}(h)\}$ or there exists $\mathcal{M}'$ such that $\mathcal{M} \longrightarrow \mathcal{M}'$ with $\Gamma', \Sigma'$ preserving store typing and affine `Cont` invariants.

*Proof Sketch:*
- **Preservation:** By structural induction on the typing derivation. `[T-APP-VAR]` guarantees disjointness $p_i \bowtie p_j$ (including `split_at_mut` when $\Delta \vdash_{\text{SMT}} i \neq j$), so store updates $\mu[p_i \mapsto v_i]$ commute and preserve ownership invariants I1–I4. `[E-PERFORM]` and `[E-ABORT-*]` preserve the affine invariant on `Cont` because every handler branch either consumes `k` once via `Resume` or triggers `Abort(k)`, which drains $\kappa_{\text{inner}}$ LIFO and restores $\Sigma_{\text{outer}}$. `[E-ON-CAS-OK]` / `[E-ON-CAS-CONFLICT]` preserve $D\langle S \rangle$ typestate invariants because `state_tag` updates only on $s \in S_{\text{from}}$ with matching `version`.
- **Progress:** By induction on $e$. Well-typed `perform L(v)` always finds an enclosing `handle` for $L$ (since $L \in \varepsilon$) or propagates cleanly if $L = \text{Fail}\langle E \rangle$ at top level. Disjoint `parallel` branches step independently and join via $\sqcup_{\mathcal{O}}$.

### Theorem 2: Zone Isolation ($Z_A <: Z_B <: Z_C$)
*Statement:* Any expression $e$ well-typed at $Z_A$ ($\Delta; \Gamma; \Sigma; 't \vdash_{Z_A} e : T \;!\; E \;\text{with}\; \varepsilon$) is: (1) terminating in bounded steps, (2) zero-heap-allocating (`core_m0` ABI), and (3) isolated from $Z_C$ impurity except through Seam S1–S3 returning `Untrusted<U>`.

*Proof Sketch:*
At $Z_A$, `[T-SUB-ZONE]` blocks `Z_B`/`Z_C` calls; `while true` is disallowed (only `BoundedFold` over bounded collections `Str<N>`, `BoundedVec<T, N>`, `BoundedMap<K, V, N>` is permitted), yielding a lexicographic termination measure $(\text{rank}(F), |B|)$. Any data crossing from $Z_C$ into $Z_A$ passes through Seams S1–S3, which assign integrity $\iota = \text{Untrusted}$; `[T-TAINT-GATE]` requires an explicit `verify_taint` witness before `Verified<U>` enters $Z_A$ state transitions.

### Theorem 3: TINI Secret Non-Interference & Tenant Isolation
*Statement:* (a) *TINI:* For any two stores $\mu_1 \sim_{\text{Public}} \mu_2$ differing only on `Secret<T>` values, if $\langle e, \mu_1 \rangle \Downarrow \text{Ok}(v_1)$ and $\langle e, \mu_2 \rangle \Downarrow \text{Ok}(v_2)$ without `declassify`, then $v_1 =_{\text{Public}} v_2$ and emitted `log`/`Display`/`Codec` bytes are identical. (b) *Tenant Isolation:* For any two tenants $t_1 \neq t_2$, no value or persistent row owned by $t_1$ can be read or mutated under $t_2$.

*Proof Sketch:*
- **(a) TINI:** By the Mode-3 product lattice order $(c_1, \iota_1) \le_{\text{flow}} (c_2, \iota_2) \implies c_1 \sqsubseteq_C c_2$, no `Secret` value flows into a `Public` sink without `[T-DECLASSIFY]` (which requires `AuditCap`). `REF-SECRET-2` blocks `size_of`/`layout_of` and `std.reflect` type-name inspection, closing structural and size side-channels.
- **(b) Tenant Isolation:** `[TEN-AUTH-1]` and `[TEN-IMPERSONATE]` enforce $'t \notin \text{fv}(T_{\text{out}}) \cup \text{fv}(E)$, preventing branded capabilities, handles, or `Query<'t, Row, B>` objects from escaping their existential scope. Across `PersistedCps` yields (`TEN-CPS-3`), the MAC-authenticated `CpsTenantHeader` and `DurableLease.reverify()` enforce $t_{\text{resume}} = t_{\text{suspend}}$ before frame decoding (`Halt(TenantIsolationViolation)` otherwise).

### Theorem 4: Axiom A2 Crash-Equivalence (Weak Bisimulation)
*Statement:* Let $\llbracket e \rrbracket_{\text{CPS}}$ be the `PersistedCps<S>` trampoline lowering of a $Z_B$ workflow $e$. Under arbitrary crash-and-restart events (modeled as $\tau$-transitions restoring $\sigma_{\text{db}}$ and `GSP2` frames), the direct-style LTS and the lowered CPS LTS are weakly bisimilar ($\llbracket e \rrbracket_{\text{CPS}} \approx e$), preserving idempotency and typestate safety.

*Proof Sketch:*
At each `yield(v)` point $p$, `frame_locals(p) = live_in*(b_res) \ {r}` is CFG-minimal and sound, so the serialized `GSP2` frame captures the exact live state needed to resume. By `[TS-CPS-2]`, any persistent design $D\langle S \rangle$ surviving a yield decays to $\text{StaleView}\langle D\langle S \rangle \rangle$, forcing `reload`/`verify_version` inside `Db.tx` (`[E-ON-CAS-OK]`), which prevents stale-state writes after crash recovery. By `[E-IDEMP-HIT]` and `[E-COMPENSATE-TOMBSTONE]`, re-execution of a committed `Db.tx(idempotency: k)` returns the recorded outcome or fails with `IdempotencyCompensated(k)` if already compensated, preserving exactly-once effective state transitions.

### Theorem 5: Wall 2 TCB Soundness
*Statement:* If `gift-verifier` accepts a `GFC1 v2` certificate $\pi$ for claim $\varphi$ on `M0-ANF` program $P$ with $\text{eff\_lvl}(\varphi) = \text{Proven}$, then $\varphi$ holds on every reachable state of the compiled `core_m0` transition system, with trusted computing base $\text{TCB} = \{\text{gift-verifier}, \text{rustc}, \text{syn}, \text{sha2}\}$.

*Proof Sketch:*
Every `M0-ANF` function lowers to a pure acyclic `Term` DAG with checked `I256` integer/decimal semantics matching `core_m0` overflow rules. P1 (`0x02 RUP`) is sound for propositional unsatisfiability; P2 (`EqChain` + `ADT-Inj`/`ADT-Disj`) is sound for EUF and acyclic algebraic datatypes; P3 (Farkas over `I256` with $\mathbb{Z}$-homomorphism + 3 ground axioms) is sound for quantifier-free linear integer arithmetic without overflow. By `[EV-1]`, $\text{eff\_lvl}(\varphi) = \text{Proven}$ guarantees no assumption $\psi \in \text{Assump}(\varphi)$ has level $<\text{Proven}$, and `G_design` acyclicity (`E-DESIGN-CYCLE`) ensures well-founded Assume-Guarantee composition by induction on $\text{rank}(D)$. $\blacksquare$
