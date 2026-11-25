# 92. Formal Core $\lambda_{\text{Gift}}$ — Static Type, Effect-Row, Error-Union & Ownership Typing Judgments

**Document ID:** `92_FORMAL_CORE_LAMBDA_GIFT_TYPING_AND_EFFECT_JUDGMENTS.md`  
**Milestone:** Milestone 42 — Deepest Class A Formalization (Track 2)  
**Target Version:** Gift v1.0 (PURE DESIGN & FORMAL MATH ONLY — Zero Rust Implementation)  
**Status:** Frozen v1.0 Mechanization-Ready Normative Specification  
**Cross-References:**  
- `91_FORMAL_CORE_LAMBDA_GIFT_SYNTAX_AND_OPERATIONAL_SEMANTICS.md` (Track 1: Core $\lambda_{\text{Gift}}$ Syntax, Stores, Evaluation Contexts & Small-Step Operational Semantics)  
- `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Unified Core Calculus Overview)  
- `64_V1_LOCK_IMPLICIT_EFFECT_POLYMORPHISM_AND_CLOSURE_ERGONOMICS.md` (Implicit HOF Row Polymorphism)  
- `65_V1_LOCK_RECURSIVE_TYPES_ARENAS_AND_GRAPH_ERGONOMICS.md` (Zone B Boxed ADTs vs. Zone A `BoundedArena`)  
- `69_V1_LOCK_VARIANCE_SUBTYPING_AND_EXISTENTIAL_SOUNDNESS.md` (Variance Constitution, Zero-Bivariance Law & Holes 1–4)  
- `75_V1_LOCK_NEVER_TYPE_CONTROL_FLOW_AND_LABELED_LOOPS.md` (`Never` ($\bot$) & Diverging Control Flow)  
- `76_V1_LOCK_CLOSURE_CAPTURE_AND_ESCAPING_SEMANTICS.md` (`noesc` vs. `esc` Closure Capture & Region Soundness)  
- `78_V1_LOCK_PATTERN_COMPLETENESS_GUARDS_AND_BINDING_RULES.md` (Maranget Exhaustiveness, Guards & `is` Flow Narrowing)  
- `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` (Layer 2 Theorems `T4`–`T10`)  
- `85_CLASS_A_GENERICS_MONOMORPHIZATION_AND_TYPE_LEVEL_LIMITS.md` (`E-TYP-POLY-REC`, `QF_LIA` & Abelian $\mathbb{Z}^k$ SNF)  
- `88_CLASS_A_CANCELLATION_SAFETY_CLEANUP_AND_TIMEOUT_CONTRACT.md` (`parallel`, `race`, `defer`, `compensate` & `CancelSafe`)

---

## 0. Purpose, Notation & Mechanization Contract

This specification provides the complete, self-contained, mechanization-ready **static semantics** of Core $\lambda_{\text{Gift}}$ in exact inference-rule notation $\frac{\text{premises}}{\text{conclusion}}$. Every syntactic construct of Core $\lambda_{\text{Gift}}$ defined in Doc 91 is assigned a precise typing judgment, subtyping/subsumption relation, ownership/region discipline, and decidable refinement side-condition.

### 0.1 Core Judgment Forms

| Judgment Form | Reading |
| :--- | :--- |
| $\vdash \Delta$ | Type/kind/zone/region/brand environment $\Delta$ is well-formed |
| $\Delta \vdash \tau : \kappa$ | Type/index/row expression $\tau$ has kind $\kappa$ under $\Delta$ |
| $\Delta \vdash \tau_1 <: \tau_2$ | $\tau_1$ is a subtype of $\tau_2$ under $\Delta$ |
| $\Delta \vdash \varepsilon_1 \subseteq_{\text{ACI}} \varepsilon_2$ | ACI error row $\varepsilon_1$ is subsumed by $\varepsilon_2$ |
| $\Delta \vdash \rho_1 \subseteq_{\text{ACI}} \rho_2$ | ACI/scoped effect row $\rho_1$ is subsumed by $\rho_2$ |
| $\Delta \vdash \Gamma$ | Value/place ownership environment $\Gamma$ is well-formed |
| $\Delta \vdash \Sigma$ | Active capability, region, lease, and store-typing context $\Sigma$ is well-formed |
| $\Delta; \Phi \models \phi$ | Presburger (`QF_LIA`) / Abelian ($\mathbb{Z}^k$) refinement formula $\phi$ is semantically entailed by path constraint $\Phi$ |
| $\Delta; \Gamma; \Sigma; \Phi \vdash_Z e : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma'; \Phi'$ | Expression $e$ in zone $Z$ evaluates to a value of type $\tau$, may raise typed errors in $\varepsilon$, may perform algebraic effects in $\rho$, and transitions the flow-sensitive ownership/refinement state from $(\Gamma, \Phi)$ to $(\Gamma', \Phi')$ |

**Abbreviation Convention:** Whenever $e$ does not alter linear ownership bindings or refine path constraints (or when the post-state is threaded linearly without branching), we write the compact form:
$$\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau \;!\; \varepsilon \mid \rho$$
with the current execution zone $Z \in \{Z_A, Z_B, Z_C\}$ carried inside $\Sigma$ (written $\mathrm{zone}(\Sigma) = Z$) and restored explicitly as $\vdash_Z$ whenever a rule transitions or constrains the zone.

---

## 1. Type, Row, Kind & Refinement Grammar

### 1.1 Kinds, Zones, Escape Modes & Mode-3 Security Lattice

```ebnf
Kind     κ ::= ★                          (* proper value type *)
             | Nat                        (* compile-time non-negative integer N, S : QF_LIA *)
             | Dim                        (* physical dimension exponent vector D ∈ Z^k *)
             | Zone                       (* execution zone Z ∈ {Z_A, Z_B, Z_C} *)
             | Esc                        (* closure escape discipline m_esc ∈ {esc, noesc} *)
             | Curr                       (* ISO currency phantom tag C *)
             | Brand                      (* Rank-2 existential tenant brand 't *)
             | Region                     (* lexical stack/borrow region r *)
             | State(D)                   (* singleton state s ∈ S_D of design D *)
             | StateSet(D)                (* non-empty subset S ⊆ S_D of design D *)
             | ErrRow                     (* ACI error-union row ε *)
             | EffRow                     (* ACI/scoped algebraic effect row ρ *)

Zone     Z ::= Z_A | Z_B | Z_C            (* Z_A <: Z_B <: Z_C *)
EscMode  μ ::= esc | noesc                (* esc <: noesc *)
MutMode  m ::= let | var                  (* immutable binding vs. exclusive mutable place *)
OwnState ω ::= Owned | Moved | Partial(ℓ̄) | Borrowed(r, m)
Conf     c ::= Public | Secret            (* Public ⊑_C Secret *)
Integ    ι ::= Verified | StaleView | Untrusted
                                          (* Verified ⊑_I StaleView ⊑_I Untrusted *)
```

**Mode-3 Security Product Lattice ($\mathcal{L}_{\text{sec}} = \mathcal{C} \times \mathcal{I}$):**
$$(c_1, \iota_1) \le_{\text{flow}} (c_2, \iota_2) \;\iff\; (c_1 \sqsubseteq_C c_2) \;\land\; (\iota_2 \sqsubseteq_I \iota_1)$$
*(Information may flow from `Public` to `Secret` and from `Verified` to `StaleView`/`Untrusted`, never in reverse without an explicit `declassify` or `TaintGate`.)*

### 1.2 Type Grammar ($\tau$)

```ebnf
BaseType  b ::= Unit | Never              (* Never ≡ ⊥ *)
              | Bool | Char
              | I8 | I16 | I32 | I64 | I128 | Int
              | U8 | U16 | U32 | U64 | U128 | UInt
              | TotalF64                  (* IEEE 754-2019 total-ordered float; Eq+Ord+Hash *)
              | Text | Bytes

Type      τ ::= b
              | α                         (* type variable, κ = ★ *)
              | Decimal<S>                (* fixed-scale exact decimal, S : Nat *)
              | Money<C>                  (* currency-tagged exact monetary decimal, C : Curr *)
              | Qty<D, S>                 (* dimensioned exact quantity, D : Dim, S : Nat *)
              | Str<N>                    (* bounded UTF-8 stack string, len ≤ N : Nat *)
              | BoundedVec<τ, N>          (* Zone A stack vector, cap = N : Nat *)
              | Vec<τ>                    (* Zone B CowArc dynamic vector *)
              | [τ; N]                    (* fixed-length array, len = N : Nat *)
              | { ℓ_1 : τ_1, ..., ℓ_n : τ_n }
                                          (* immutable structural/nominal record *)
              | μ X. Σ_{i=1}^k K_i(τ_i)   (* recursive ADT: Zone B boxed indirection *)
              | BoundedArena<τ, N, r>     (* Zone A stack-bounded arena in region r *)
              | ArenaIdx<r, τ>            (* generational/typed handle into BoundedArena *)
              | τ?                        (* sugar for Option<out τ> *)
              | Design<D, S>              (* typestate-indexed persistent design, S : StateSet(D) *)
              | Design<D, *>              (* existential design: ∃(s : State(D)). Design<D, {s}> *)
              | ∀(ᾱ : κ̄), (ε̄ : ErrRow), (ρ̄ : EffRow).
                  (m_1 x_1 : τ_1, ..., m_n x_n : τ_n) --[μ, Z]--> τ' ! ε with ρ
                                          (* polymorphic function / closure type *)
              | Cont<τ_in, τ_out, ε, ρ>   (* affine 1-shot delimited continuation *)
              | Untrusted<τ> | StaleView<τ> | Verified<τ> | Secret<τ>
                                          (* Mode-3 IFC security wrappers *)
              | Session<R>                (* role-attenuated capability, covariant in R *)
              | TenantCap<'t>             (* unforgeable Rank-2 tenant capability *)
              | Query<'t, Row, B>         (* tenant-branded relational query *)
              | ScopeLease<r> | OneShotLease<r> | DbTxCap<r, ι_idemp>
                                          (* linear/scoped non-escaping capabilities *)
              | { x : τ | φ }             (* refined type (surface `type T = τ when φ`) *)
              | τ_open                    (* open sum type: Σ_i K_i(τ_i) | ★_open *)
```

**Recursive ADT Zone Stratification Law:**
- In **Zone B/C** ($Z \in \{Z_B, Z_C\}$), recursive ADT self-references $\mu X.\, \Sigma_i K_i(\tau_i)$ are compiled via guarded heap indirection (`Box<X>` / `CowArc<X>`), requiring guarded positivity (`X` occurs strictly under a constructor $K_i$ and never in a contravariant position, nor non-regularly; see §4).
- In **Zone A** ($Z = Z_A$), heap indirection is forbidden (`E-MEM-ZONE-A-RECURSIVE-HEAP`); recursive graphs and trees are represented via `BoundedArena<τ, N, r>` and typed non-dangling handles `ArenaIdx<r, τ>` bound to lexical region $r$, guaranteeing zero heap allocation and static stack bounds (`T13`).

### 1.3 ACI Error Rows ($\varepsilon$) & Effect Rows ($\rho$)

```ebnf
ErrAtom   E ::= nominal error type / variant (e.g., NotFound, InsufficientFunds, IoError)
ErrRow    ε ::= ⊥                         (* empty error row = Never; identity of | *)
              | E                         (* singleton error atom *)
              | ε_1 | ε_2                 (* ACI error union *)
              | ..ε_v                     (* row-polymorphic error tail variable *)

EffAtom   L ::= E_eff<τ̄>                  (* user / stdlib algebraic effect label *)
              | Yield<τ_y, τ_r>           (* PersistedCps suspension effect *)
              | Tenant<'t>                (* ambient tenant capability effect *)
              | SessionEff<R>             (* ambient session role effect *)
              | DbTx<ι_idemp>             (* transactional database effect *)
              | Compensate                (* saga compensation effect *)
              | Cancel                    (* cooperative cancellation point effect *)
EffRow    ρ ::= ⟨⟩                        (* pure / empty effect row; identity of ∪ *)
              | ⟨ L | ρ ⟩                 (* Leijen-scoped extension / ACI union *)
              | ρ_1 ∪ ρ_2                 (* ACI effect row join *)
              | ..ρ_v                     (* row-polymorphic effect tail variable *)
```

#### Algebraic Axioms of ACI Error Rows ($\equiv_{\text{ACI}}$)

Error rows form a **bounded join-semilattice with tail variables**, quotiented by the ACI congruence $\equiv_{\text{ACI}}$:
$$\begin{aligned}
(\varepsilon_1 \mid \varepsilon_2) \mid \varepsilon_3 &\equiv_{\text{ACI}} \varepsilon_1 \mid (\varepsilon_2 \mid \varepsilon_3) && \text{(Associativity)} \\
\varepsilon_1 \mid \varepsilon_2 &\equiv_{\text{ACI}} \varepsilon_2 \mid \varepsilon_1 && \text{(Commutativity)} \\
\varepsilon \mid \varepsilon &\equiv_{\text{ACI}} \varepsilon && \text{(Idempotence)} \\
\varepsilon \mid \bot &\equiv_{\text{ACI}} \varepsilon && \text{(Identity / Never)}
\end{aligned}$$

**Canonical Normal Form:** Every closed error row $\varepsilon$ normalizes uniquely to a lexicographically sorted duplicate-free list of error atoms $[E_1, \dots, E_k]$ (with $k=0$ representing $\bot$). An open row normalizes uniquely to $[E_1, \dots, E_k \mid ..\varepsilon_1, \dots, ..\varepsilon_m]$ with sorted unique atoms and sorted unique tail variables.

#### Algebraic Axioms of Effect Rows ($\equiv_{\text{EFF}}$)

Effect rows obey **ACI equivalence for distinct labels** and **idempotence for stateless/ambient capability labels**, while preserving **scoped innermost-first handler dispatch** (Leijen scoped rows) when identical user effect labels are nested:
$$\begin{aligned}
\langle L_1 \mid \langle L_2 \mid \rho \rangle \rangle &\equiv_{\text{EFF}} \langle L_2 \mid \langle L_1 \mid \rho \rangle \rangle \qquad (L_1 \neq L_2) && \text{(Distinct-Label Commutativity)} \\
\langle L \mid \langle L \mid \rho \rangle \rangle &\equiv_{\text{EFF}} \langle L \mid \rho \rangle && \text{(ACI Idempotence in Static Row Sets)} \\
\rho \cup \langle\rangle &\equiv_{\text{EFF}} \rho && \text{(Identity)} \\
(\rho_1 \cup \rho_2) \cup \rho_3 &\equiv_{\text{EFF}} \rho_1 \cup (\rho_2 \cup \rho_3) && \text{(Associativity)}
\end{aligned}$$
- **Strict Occurs-Check Law (`E-RECURSIVE-EFFECT-ROW`):** Any unification constraint $..\rho_v = \langle L \mid \dots ..\rho_v \dots \rangle$ or $..\varepsilon_v = E \mid ..\varepsilon_v$ is statically rejected; infinite/cyclic rows do not exist in $\lambda_{\text{Gift}}$.
- **Relation to Unified 0-Shot `Fail<E>` Semantics (Doc 20 / Doc 91):** In operational lowering, the error channel $!\; \varepsilon$ elaborates faithfully to a 0-shot `!Resume` effect `Fail<ε>` inside the runtime handler stack. Keeping $!\; \varepsilon$ explicit in the Core $\lambda_{\text{Gift}}$ typing judgment $\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau \;!\; \varepsilon \mid \rho$ cleanly separates catchable domain errors (`fail`/`catch`/`?`, ACI error-row subsumption) from resumable algebraic effects (`perform`/`handle`).

### 1.4 Type-Level Arithmetic & Refinement Grammar (Presburger `QF_LIA` & Abelian $\mathbb{Z}^k$)

```ebnf
NatExpr   N, S ::= k                      (* non-negative integer literal k ∈ N *)
                 | ν                      (* const-generic Nat variable, κ = Nat *)
                 | N_1 + N_2 | N_1 - N_2  (* linear addition / truncated-checked subtraction *)
                 | k * N                  (* multiplication by concrete integer constant k ONLY *)

DimExpr   D    ::= 1                      (* dimensionless identity vector 0 ∈ Z^k *)
                 | B_i                    (* base SI/custom dimension unit (e.g., Meter, Sec, Kg) *)
                 | δ                      (* dimension variable, κ = Dim *)
                 | D_1 * D_2              (* Abelian group addition: v(D_1) + v(D_2) *)
                 | D_1 / D_2              (* Abelian group subtraction: v(D_1) - v(D_2) *)
                 | D^z                    (* integer scalar power z ∈ Z: z · v(D) *)

LinTerm   t    ::= k | x | len(x) | t_1 + t_2 | t_1 - t_2 | k * t
Formula   φ    ::= true | false
                 | t_1 = t_2 | t_1 ≠ t_2 | t_1 < t_2 | t_1 ≤ t_2
                 | D_1 =_{\text{Dim}} D_2
                 | x is K_i               (* ADT / Design variant tag predicate *)
                 | φ_1 ∧ φ_2 | φ_1 ∨ φ_2 | ¬φ
```

**Non-Linear Index Ban (`E-TYP-NONLINEAR-INDEX`):** Products of two type-level variables $\nu_1 \cdot \nu_2$, integer division by variables $\nu_1 / \nu_2$, and variable exponents $D^\nu$ are syntactically excluded from `NatExpr` and `DimExpr`. This guarantees that every index constraint lies strictly in **Presburger Arithmetic (`QF_LIA`)** and every dimension constraint lies strictly in the **free Abelian group $(\mathbb{Z}^k, +)$**.

### 1.5 Typing Environments ($\Delta, \Gamma, \Sigma, \Phi$)

$$\begin{aligned}
\Delta &::= \emptyset \mid \Delta,\, \alpha : \kappa \mid \Delta,\, \nu : \mathsf{Nat} \mid \Delta,\, \delta : \mathsf{Dim} \mid \Delta,\, 't : \mathsf{Brand} \mid \Delta,\, r : \mathsf{Region} \mid \Delta,\, \hat{s} : \mathsf{State}(D) \mid \Delta,\, \mathcal{H}_{\text{coh}} \\
\Gamma &::= \emptyset \mid \Gamma,\, x : (\tau,\, m,\, \omega,\, (c, \iota),\, r_x) \\
\Sigma &::= \langle Z,\, R_{\text{stack}},\, \mathcal{L}_{\text{store}},\, \mathcal{C}_{\text{scope}},\, \mathcal{T}_{\text{brand}} \rangle \\
\Phi &::= \emptyset \mid \Phi \land \phi
\end{aligned}$$
where:
- $\Delta$ binds type/row/nat/dim/brand/region/Skolem variables and the global `CoherenceIndex` $\mathcal{H}_{\text{coh}}$.
- $\Gamma$ maps each local variable $x$ to its type $\tau$, mutability mode $m \in \{\mathsf{let}, \mathsf{var}\}$, MVS-2A ownership state $\omega$, Mode-3 security label $(c, \iota)$, and defining lexical region $r_x$.
- $\Sigma$ tracks the active execution zone $Z$, lexical region stack $R_{\text{stack}} = [r_0, \dots, r_k]$ (ordered outer-to-inner), heap/arena store typing $\mathcal{L}_{\text{store}}$, active scoped frames $\mathcal{C}_{\text{scope}}$ (`DbTx`, `Compensate`, `Defer`, `Masked`), and active ambient tenant brand set $\mathcal{T}_{\text{brand}}$.
- $\Phi$ is the path-sensitive logical constraint context (conjunction of `QF_LIA`, `Dim`, and variant-narrowing predicates).

---

## 2. Subtyping, Variance & Row Subsumption Rules

### 2.1 Structural Subtyping & Bottom Rules

$$\frac{\Delta \vdash \tau : \star}{\Delta \vdash \tau <: \tau} \quad \text{[S-REFL]} \qquad \frac{\Delta \vdash \tau_1 <: \tau_2 \qquad \Delta \vdash \tau_2 <: \tau_3}{\Delta \vdash \tau_1 <: \tau_3} \quad \text{[S-TRANS]}$$

$$\frac{\Delta \vdash \tau : \star}{\Delta \vdash \bot <: \tau} \quad \text{[S-BOT]} \qquad \frac{Z_A <: Z_B \qquad Z_B <: Z_C}{\Delta \vdash Z_1 <: Z_2} \quad \text{[S-ZONE]} \qquad \frac{}{\Delta \vdash \mathsf{esc} <: \mathsf{noesc}} \quad \text{[S-ESC]}$$

*(Note on `[S-ESC]`: An escaping closure $\mathsf{esc}$ captures no mutable stack borrows or linear leases, so it is always safe to pass where a non-escaping closure $\mathsf{noesc}$ is expected. The converse $\mathsf{noesc} \not<: \mathsf{esc}$ is strictly forbidden.)*

### 2.2 ACI Error-Row & Effect-Row Subsumption

$$\frac{\varepsilon_1 \equiv_{\text{ACI}} \varepsilon_2}{\Delta \vdash \varepsilon_1 \subseteq_{\text{ACI}} \varepsilon_2} \quad \text{[S-ERR-ACI]} \qquad \frac{\Delta \vdash \varepsilon_1 \subseteq_{\text{ACI}} \varepsilon_2 \qquad \Delta \vdash \varepsilon_2 \subseteq_{\text{ACI}} \varepsilon_3}{\Delta \vdash \varepsilon_1 \subseteq_{\text{ACI}} \varepsilon_3} \quad \text{[S-ERR-TRANS]}$$

$$\frac{\Delta \vdash \varepsilon : \mathsf{ErrRow}}{\Delta \vdash \bot \subseteq_{\text{ACI}} \varepsilon} \quad \text{[S-ERR-BOT]} \qquad \frac{\Delta \vdash \varepsilon_1 \subseteq_{\text{ACI}} \varepsilon_2 \qquad \Delta \vdash \varepsilon_3 : \mathsf{ErrRow}}{\Delta \vdash \varepsilon_1 \subseteq_{\text{ACI}} (\varepsilon_2 \mid \varepsilon_3)} \quad \text{[S-ERR-WEAK]}$$

$$\frac{\rho_1 \equiv_{\text{EFF}} \rho_2}{\Delta \vdash \rho_1 \subseteq_{\text{ACI}} \rho_2} \quad \text{[S-EFF-EQ]} \qquad \frac{\Delta \vdash \rho : \mathsf{EffRow}}{\Delta \vdash \langle\rangle \subseteq_{\text{ACI}} \rho} \quad \text{[S-EFF-EMPTY]} \qquad \frac{\Delta \vdash \rho_1 \subseteq_{\text{ACI}} \rho_2 \qquad \Delta \vdash L : \mathsf{EffAtom}}{\Delta \vdash \rho_1 \subseteq_{\text{ACI}} \langle L \mid \rho_2 \rangle} \quad \text{[S-EFF-WEAK]}$$

### 2.3 Exact Variance Table & Permanent Zero-Bivariance Law

Every type constructor parameter in Gift v1.0 has a unique variance $v \in \{\mathsf{Cov}, \mathsf{Contra}, \mathsf{Inv}\}$. **Bivariance is permanently outlawed** (even for phantom parameters such as `Money<C>`, `Id<E>`, `TenantCap<'t>`, and `Qty<D, S>`, which are strictly $\mathsf{Inv}$).

| Type Constructor | Parameter(s) | Exact Variance | Soundness Rationale |
| :--- | :--- | :--- | :--- |
| `var x : τ` / mutable slot | $\tau$ | **Strictly Invariant (`Inv`)** | Prevents write-pollution (`E-VAR-ERR-INVARIANCE`, Lock A6a Hole 1) |
| `BoundedArena<τ, N, r>` / `ArenaIdx<r, τ>` | $\tau, N, r$ | **Strictly Invariant (`Inv`)** | Mutable arena slot storage & fixed Zone A stack capacity |
| `BoundedVec<τ, N>` / `[τ; N]` | $\tau, N$ | **Strictly Invariant (`Inv`)** | Contiguous stack layout; prevents hidden $O(N)$ coercion copies |
| `Vec<τ>`, `Map<K, V>`, `Set<τ>` | $\tau, K, V$ | **Strictly Invariant (`Inv`)** | Mutable `CowArc` element/key slots & coherent `Eq`/`Hash` preservation |
| `Decimal<S>`, `Money<C>`, `Qty<D, S>`, `Str<N>` | $S, C, D, N$ | **Strictly Invariant (`Inv`)** | Exact fixed-point scale, currency, dimension, and buffer capacity |
| `TenantCap<'t>`, `Query<'t, R, B>`, `Id<E>` | $'t, R, B, E$ | **Strictly Invariant (`Inv`)** | Rank-2 tenant isolation & phantom type non-bivariance |
| `Verified<τ>` | $\tau$ | **Strictly Invariant (`Inv`)** | Preserves exact `TaintGate` invariant |
| `τ?` (`Option<out τ>`) | $\tau$ | **Covariant (`Cov`)** | Immutable tagged value; zero-cost representation preservation |
| `Untrusted<out τ>`, `StaleView<out τ>`, `Secret<out τ>` | $\tau$ | **Covariant (`Cov`)** | Immutable Mode-3 wrappers (`Secret` subject to CT layout parity) |
| `Session<out R>` | $R$ | **Covariant (`Cov`)** | Role attenuation ($\text{Admin} <: \text{Editor} <: \text{Viewer}$, Lock A6a Hole 3) |
| `Design<D, S>` | $S$ | **Covariant in $S \subseteq \mathcal{S}_D$ (`Cov`)** | State-set widening; `Design<D, {s}> <: Design<D, S> <: Design<D, *>` |
| Immutable Record $\{ \overline{\ell_i : \tau_i} \}$ | $\tau_i$ | **Covariant (`Cov`)** | Depth & width subtyping on immutable value fields |
| Immutable ADT $\Sigma_i K_i(\tau_i)$ | $\tau_i$ | **Covariant (`Cov`)** | Covariant payload subtyping when all occurrences of $\alpha$ are positive |
| Function `(let x : τ_1) -> τ_2 ! ε with ρ` | $\tau_1$ (`let`) / $\tau_2, \varepsilon, \rho$ | **Contra** in `let` $\tau_1$; **Cov** in $\tau_2, \varepsilon, \rho$ | Standard arrow variance |
| Function `(var x : τ_1) -> τ_2 ! ε with ρ` | $\tau_1$ (`var`) | **Strictly Invariant (`Inv`)** | Mutable call-site borrow reads AND writes $\tau_1$ |

### 2.4 Type Constructor Subtyping Inference Rules

#### Immutable Records, ADTs & Optional `T?` (Covariant)

$$\frac{\forall i \in \{1..n\}.\; \Delta \vdash \tau_i <: \tau'_i \qquad m \ge n}{\Delta \vdash \{ \ell_1 : \tau_1, \dots, \ell_m : \tau_m \} <: \{ \ell_1 : \tau'_1, \dots, \ell_n : \tau'_n \}} \quad \text{[S-REC-COV]}$$

$$\frac{\Delta \vdash \tau_1 <: \tau_2}{\Delta \vdash \tau_1? <: \tau_2?} \quad \text{[S-OPT-COV]} \qquad \frac{\forall i \in \{1..k\}.\; \Delta \vdash \tau_i <: \tau'_i}{\Delta \vdash \Sigma_{i=1}^k K_i(\tau_i) <: \Sigma_{i=1}^k K_i(\tau'_i)} \quad \text{[S-ADT-COV]}$$

#### Function / Closure Types (Contravariant `let` Params, Strictly Invariant `var` Params, Covariant Return/Errors/Effects)

$$\frac{
\begin{array}{c}
\Delta \vdash \mu_1 <: \mu_2 \qquad \Delta \vdash Z_1 <: Z_2 \\
\forall i \in \{1..n\}.\; \big((m_i = \mathsf{let} \land \Delta \vdash \tau'_i <: \tau_i) \;\lor\; (m_i = \mathsf{var} \land \Delta \vdash \tau'_i <: \tau_i \land \Delta \vdash \tau_i <: \tau'_i)\big) \\
\Delta \vdash \tau_{\text{ret}} <: \tau'_{\text{ret}} \qquad \Delta \vdash \varepsilon_1 \subseteq_{\text{ACI}} \varepsilon_2 \qquad \Delta \vdash \rho_1 \subseteq_{\text{ACI}} \rho_2
\end{array}
}{\Delta \vdash (\overline{m_i\, x_i : \tau_i}) \xrightarrow{\mu_1}_{Z_1} \tau_{\text{ret}} \;!\; \varepsilon_1 \;\text{with}\; \rho_1 \;<\;:\; (\overline{m_i\, x_i : \tau'_i}) \xrightarrow{\mu_2}_{Z_2} \tau'_{\text{ret}} \;!\; \varepsilon_2 \;\text{with}\; \rho_2} \quad \text{[S-FUN]}$$

#### Strict Invariance for Mutable / Arena / Bounded / Exact / Phantom Containers

$$\frac{\Delta \vdash \tau_1 <: \tau_2 \qquad \Delta \vdash \tau_2 <: \tau_1 \qquad \Delta; \Phi \models N_1 = N_2}{\Delta \vdash \mathsf{BoundedVec}\langle \tau_1, N_1 \rangle <: \mathsf{BoundedVec}\langle \tau_2, N_2 \rangle} \quad \text{[S-BVEC-INV]}$$

$$\frac{\Delta \vdash \tau_1 <: \tau_2 \qquad \Delta \vdash \tau_2 <: \tau_1 \qquad \Delta; \Phi \models N_1 = N_2 \qquad r_1 = r_2}{\Delta \vdash \mathsf{BoundedArena}\langle \tau_1, N_1, r_1 \rangle <: \mathsf{BoundedArena}\langle \tau_2, N_2, r_2 \rangle} \quad \text{[S-ARENA-INV]}$$

$$\frac{\Delta \vdash \tau_1 <: \tau_2 \qquad \Delta \vdash \tau_2 <: \tau_1 \qquad r_1 = r_2}{\Delta \vdash \mathsf{ArenaIdx}\langle r_1, \tau_1 \rangle <: \mathsf{ArenaIdx}\langle r_2, \tau_2 \rangle} \quad \text{[S-AIDX-INV]}$$

$$\frac{\Delta; \Phi \models D_1 =_{\text{Dim}} D_2 \qquad \Delta; \Phi \models S_1 = S_2}{\Delta \vdash \mathsf{Qty}\langle D_1, S_1 \rangle <: \mathsf{Qty}\langle D_2, S_2 \rangle} \quad \text{[S-QTY-INV]} \qquad \frac{\Delta; \Phi \models S_1 = S_2}{\Delta \vdash \mathsf{Decimal}\langle S_1 \rangle <: \mathsf{Decimal}\langle S_2 \rangle} \quad \text{[S-DEC-INV]}$$

#### Design State-Set Covariance, Existential Wildcard & Capability/Refinement Subtyping

$$\frac{S_1 \subseteq S_2 \subseteq \mathcal{S}_D \qquad S_1 \neq \emptyset}{\Delta \vdash \mathsf{Design}\langle D, S_1 \rangle <: \mathsf{Design}\langle D, S_2 \rangle} \quad \text{[S-DES-SET]} \qquad \frac{\emptyset \neq S \subseteq \mathcal{S}_D}{\Delta \vdash \mathsf{Design}\langle D, S \rangle <: \mathsf{Design}\langle D, * \rangle} \quad \text{[S-DES-EXIST]}$$

$$\frac{\Delta \vdash R_1 <:_{\text{Role}} R_2}{\Delta \vdash \mathsf{Session}\langle R_1 \rangle <: \mathsf{Session}\langle R_2 \rangle} \quad \text{[S-SESS-COV]} \qquad \frac{\Delta \vdash \tau_1 <: \tau_2 \qquad \Delta; \Phi \land \phi_1(x) \models \phi_2(x)}{\Delta \vdash \{ x : \tau_1 \mid \phi_1(x) \} <: \{ x : \tau_2 \mid \phi_2(x) \}} \quad \text{[S-REFINE]}$$

**Coherent Handle Invariance Law (Lock A6a Hole 4):** Whenever `coherent handle E<T>` is resolved for a concrete type $\tau$, the resolved dictionary is invariant under subtyping coercions; subtyping never alters which coherent handler instance is selected (`E-COH-SUBTYPE-AMBIGUITY` is prevented by resolving coherent handles strictly at the uncoerced nominal type).

---

## 3. Complete Expression Typing Judgments ($\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau \;!\; \varepsilon \mid \rho$)

### 3.1 Structural Subsumption, Zone Promotion & `Never` ($\bot$) Elimination

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash_Z e : \tau_1 \;!\; \varepsilon_1 \mid \rho_1 \dashv \Gamma'; \Phi' \\
\Delta \vdash \tau_1 <: \tau_2 \qquad \Delta \vdash \varepsilon_1 \subseteq_{\text{ACI}} \varepsilon_2 \qquad \Delta \vdash \rho_1 \subseteq_{\text{ACI}} \rho_2 \qquad \Delta \vdash Z <: Z'
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash_{Z'} e : \tau_2 \;!\; \varepsilon_2 \mid \rho_2 \dashv \Gamma'; \Phi'} \quad \text{[T-SUB]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : \bot \;!\; \varepsilon \mid \rho \dashv \Gamma'; \Phi' \qquad \Delta \vdash \tau : \star}{\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma'; \Phi'} \quad \text{[T-BOT-ELIM]}$$

**Zone A Purity Side-Condition (`[T-ZONE-A]`):** Whenever $\mathrm{zone}(\Sigma) = Z_A$, every well-typed derivation MUST satisfy:
1. $\rho = \langle\rangle$ (no Zone B/C algebraic effects, no `Yield`, no heap I/O; else `E-EFF-ZONE-A-VIOLATION`),
2. No heap-boxed types (`Vec<T>`, `Text`, `Bytes`, boxed recursive ADTs, `esc` closures allocating heap environments; else `E-MEM-ZONE-A-HEAP`),
3. All loops elaborate to `BoundedFold` (`for`) with statically bounded iteration domain.

### 3.2 Literals, `TotalF64`, `Decimal<S>`, `Qty<D, S>`, `Str<N>` & `BoundedVec<T, N>`

$$\frac{}{\Delta; \Gamma; \Sigma; \Phi \vdash () : \mathsf{Unit} \;!\; \bot \mid \langle\rangle} \quad \text{[T-UNIT]} \qquad \frac{b \in \{\mathsf{true}, \mathsf{false}\}}{\Delta; \Gamma; \Sigma; \Phi \vdash b : \mathsf{Bool} \;!\; \bot \mid \langle\rangle} \quad \text{[T-BOOL]}$$

$$\frac{f \in \mathbb{F}_{64}^{\text{total}}}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{total\_f64}(f) : \mathsf{TotalF64} \;!\; \bot \mid \langle\rangle} \quad \text{[T-TOTALF64]} \qquad \frac{k \in \mathbb{Z} \qquad S \in \mathbb{N} \qquad S \le 28}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{dec}(k, S) : \mathsf{Decimal}\langle S \rangle \;!\; \bot \mid \langle\rangle} \quad \text{[T-DEC]}$$

$$\frac{w \in \text{UTF8}^* \qquad \Delta; \Phi \models \mathrm{byte\_len}(w) \le N}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{str}(w) : \mathsf{Str}\langle N \rangle \;!\; \bot \mid \langle\rangle} \quad \text{[T-STR]}$$

#### Presburger & Abelian Dimension Arithmetic on `Qty<D, S>` and `Str<N>`

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e_1 : \mathsf{Qty}\langle D_1, S \rangle \;!\; \varepsilon \mid \rho \qquad \Delta; \Gamma; \Sigma; \Phi \vdash e_2 : \mathsf{Qty}\langle D_2, S \rangle \;!\; \varepsilon \mid \rho \qquad \Delta; \Phi \models D_1 =_{\text{Dim}} D_2}{\Delta; \Gamma; \Sigma; \Phi \vdash e_1 \oplus e_2 : \mathsf{Qty}\langle D_1, S \rangle \;!\; \varepsilon \mid \rho \qquad (\oplus \in \{+, -\})} \quad \text{[T-QTY-ADD]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e_1 : \mathsf{Qty}\langle D_1, S \rangle \;!\; \varepsilon \mid \rho \qquad \Delta; \Gamma; \Sigma; \Phi \vdash e_2 : \mathsf{Qty}\langle D_2, S \rangle \;!\; \varepsilon \mid \rho}{\Delta; \Gamma; \Sigma; \Phi \vdash e_1 * e_2 : \mathsf{Qty}\langle D_1 * D_2, S \rangle \;!\; \varepsilon \mid \rho} \quad \text{[T-QTY-MUL]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e_1 : \mathsf{Qty}\langle D_1, S \rangle \;!\; \varepsilon \mid \rho \qquad \Delta; \Gamma; \Sigma; \Phi \vdash e_2 : \mathsf{Qty}\langle D_2, S \rangle \;!\; \varepsilon \mid \rho \qquad \Delta; \Phi \models e_2 \neq 0}{\Delta; \Gamma; \Sigma; \Phi \vdash e_1 / e_2 : \mathsf{Qty}\langle D_1 / D_2, S \rangle \;!\; \varepsilon \mid \rho} \quad \text{[T-QTY-DIV]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : \mathsf{Qty}\langle D_{\text{in}}, S \rangle \;!\; \varepsilon \mid \rho \qquad \exists D_{\text{out}} : \mathsf{Dim}.\; \Delta; \Phi \models D_{\text{out}}^2 =_{\text{Dim}} D_{\text{in}} \qquad \Delta; \Phi \models e \ge 0}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{sqrt}(e) : \mathsf{Qty}\langle D_{\text{out}}, S \rangle \;!\; \varepsilon \mid \rho} \quad \text{[T-QTY-SQRT]}$$
*(If no integer vector $D_{\text{out}} \in \mathbb{Z}^k$ satisfies $2 \cdot v(D_{\text{out}}) = v(D_{\text{in}})$ via Smith Normal Form, emit **`E-TYP-DIM-NON-INTEGER-ROOT`**.)*

#### `BoundedVec<T, N>` Construction & Presburger Bounds-Checked Indexing

$$\frac{\forall i \in \{1..k\}.\; \Delta; \Gamma_{i-1}; \Sigma; \Phi \vdash e_i : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma_i \qquad \Delta; \Phi \models k \le N}{\Delta; \Gamma_0; \Sigma; \Phi \vdash \mathsf{bvec}\langle N \rangle[e_1, \dots, e_k] : \{ v : \mathsf{BoundedVec}\langle \tau, N \rangle \mid \mathrm{len}(v) = k \} \;!\; \varepsilon \mid \rho \dashv \Gamma_k} \quad \text{[T-BVEC-LIT]}$$

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e_v : \mathsf{BoundedVec}\langle \tau, N \rangle \;!\; \varepsilon \mid \rho \dashv \Gamma_1 \\
\Delta; \Gamma_1; \Sigma; \Phi \vdash e_i : \mathsf{UInt} \;!\; \varepsilon \mid \rho \dashv \Gamma_2 \qquad \Delta; \Phi \models 0 \le e_i < \mathrm{len}(e_v) \le N
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash e_v[e_i] : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma_2} \quad \text{[T-BVEC-IDX]}$$

### 3.3 `let` vs. `var`, MVS-2A Place Ownership, Mutation & Call-Site Disjointness

#### Variable / Place Reads (`Copy` vs. Affine Move)

$$\frac{\Gamma(x) = (\tau, m, \mathsf{Owned}, \sigma_{\text{sec}}, r_x) \qquad \mathsf{Copy}(\tau)}{\Delta; \Gamma; \Sigma; \Phi \vdash x : \tau \;!\; \bot \mid \langle\rangle \dashv \Gamma; \Phi} \quad \text{[T-VAR-COPY]}$$

$$\frac{\Gamma(x) = (\tau, m, \mathsf{Owned}, \sigma_{\text{sec}}, r_x) \qquad \neg \mathsf{Copy}(\tau)}{\Delta; \Gamma; \Sigma; \Phi \vdash x : \tau \;!\; \bot \mid \langle\rangle \dashv \Gamma[x \mapsto \mathsf{Moved}]; \Phi} \quad \text{[T-VAR-MOVE]}$$
*(Reading a place with $\omega = \mathsf{Moved}$ or $\omega = \mathsf{Borrowed}(r, \mathsf{var})$ is statically rejected with **`E-MEM-USE-AFTER-MOVE`** / **`E-MVS-ALIASED-READ`**.)*

#### `let` vs. `var` Bindings & Lexical Region Introduction

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e_1 : \tau_1 \;!\; \varepsilon \mid \rho \dashv \Gamma_1; \Phi_1 \qquad r_{\text{cur}} = \mathrm{top}(R_{\text{stack}}(\Sigma)) \\
\Delta; \Gamma_1, x : (\tau_1, \mathsf{let}, \mathsf{Owned}, \mathrm{sec}(e_1), r_{\text{cur}}); \Sigma; \Phi_1 \vdash e_2 : \tau_2 \;!\; \varepsilon \mid \rho \dashv \Gamma_2, x : \_; \Phi_2
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{let}\; x = e_1;\; e_2 : \tau_2 \;!\; \varepsilon \mid \rho \dashv \Gamma_2; \Phi_2} \quad \text{[T-LET]}$$

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e_1 : \tau_1 \;!\; \varepsilon \mid \rho \dashv \Gamma_1; \Phi_1 \qquad r_{\text{cur}} = \mathrm{top}(R_{\text{stack}}(\Sigma)) \\
\Delta; \Gamma_1, x : (\tau_1, \mathsf{var}, \mathsf{Owned}, \mathrm{sec}(e_1), r_{\text{cur}}); \Sigma; \Phi_1 \vdash e_2 : \tau_2 \;!\; \varepsilon \mid \rho \dashv \Gamma_2, x : \_; \Phi_2
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{var}\; x = e_1;\; e_2 : \tau_2 \;!\; \varepsilon \mid \rho \dashv \Gamma_2; \Phi_2} \quad \text{[T-VAR]}$$

#### MVS-2A Place Mutation (`p <- e`) — Strictly Invariant Type & SSA Narrowing Reset

$$\frac{
\begin{array}{c}
\Gamma \vdash_{\text{place}} p : (\tau_p, \mathsf{var}, \mathsf{Owned}, \sigma_p) \qquad \sigma_p.\iota \neq \mathsf{StaleView} \\
\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau_e \;!\; \varepsilon \mid \rho \dashv \Gamma_1; \Phi_1 \\
\Delta \vdash \tau_e <: \tau_p \qquad \Delta \vdash \tau_p <: \tau_e \qquad \text{(strict invariance for `var`)}
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash p \leftarrow e : \mathsf{Unit} \;!\; \varepsilon \mid \rho \dashv \Gamma_1; \mathrm{kill}(\Phi_1, \mathrm{root}(p))} \quad \text{[T-ASSIGN]}$$
*(Note: $\mathrm{kill}(\Phi_1, x)$ drops any prior flow-sensitive predicates referencing $x$'s pre-mutation SSA version $x^{(k)}$ and advances to $x^{(k+1)}$; mutating a `let` binding emits **`E-MVS-MUTATE-LET`**; mutating a `StaleView` emits **`E-STATE-MUTATE-STALE`**; violating `var` type invariance emits **`E-VAR-ERR-INVARIANCE`**.)*

#### Function Application with Call-Site `var p` Disjointness ($p_1 \bowtie p_2$)

Two places $p_1, p_2$ are **statically disjoint** ($\Delta; \Phi \vdash p_1 \bowtie p_2$) iff:
1. Distinct roots: $\mathrm{root}(p_1) \neq \mathrm{root}(p_2)$; or
2. Distinct record fields: $p_1 = p.\ell_1$, $p_2 = p.\ell_2$ with $\ell_1 \neq \ell_2$; or
3. **Presburger Disjoint Indices (`split_at_mut`):** $p_1 = p[i]$, $p_2 = p[j]$ and $\Delta; \Phi \models i \neq j$ (else rejected with **`E-MVS-ALIAS-INDEX`**).

$$\frac{
\begin{array}{c}
\Delta; \Gamma_0; \Sigma; \Phi \vdash e_0 : (\overline{m_i\, x_i : \tau_i}) \xrightarrow{\mu}_{Z_f} \tau_{\text{ret}} \;!\; \varepsilon \;\text{with}\; \rho \dashv \Gamma_1; \Phi_1 \qquad \Delta \vdash Z_f <: \mathrm{zone}(\Sigma) \\
\forall i \text{ with } m_i = \mathsf{let}.\; \Delta; \Gamma_i; \Sigma; \Phi_i \vdash e_i : \tau_i \;!\; \varepsilon \mid \rho \dashv \Gamma_{i+1}; \Phi_{i+1} \\
\forall j \text{ with } m_j = \mathsf{var}.\; \arg_j = \mathsf{var}\; p_j \;\land\; \Gamma_{\text{args}} \vdash_{\text{place}} p_j : (\tau_j, \mathsf{var}, \mathsf{Owned}, \_) \\
\forall j \neq k \in \mathrm{VarIdx}.\; \Delta; \Phi_{\text{args}} \vdash p_j \bowtie p_k \qquad \forall j \in \mathrm{VarIdx}, \forall i \in \mathrm{LetIdx}.\; p_j \bowtie \mathrm{Reads}(e_i)
\end{array}
}{\Delta; \Gamma_0; \Sigma; \Phi \vdash e_0(\arg_1, \dots, \arg_n) : \tau_{\text{ret}} \;!\; \varepsilon \mid \rho \dashv \Gamma_{\text{out}}; \mathrm{kill}(\Phi_{\text{args}}, \{\mathrm{root}(p_j)\})} \quad \text{[T-APP]}$$

### 3.4 Records, Recursive ADTs (Zone B Boxed vs. Zone A `BoundedArena`) & `T?`

$$\frac{\forall i \in \{1..n\}.\; \Delta; \Gamma_{i-1}; \Sigma; \Phi \vdash e_i : \tau_i \;!\; \varepsilon \mid \rho \dashv \Gamma_i \qquad \ell_1, \dots, \ell_n \text{ distinct}}{\Delta; \Gamma_0; \Sigma; \Phi \vdash \{ \ell_1 = e_1, \dots, \ell_n = e_n \} : \{ \ell_1 : \tau_1, \dots, \ell_n : \tau_n \} \;!\; \varepsilon \mid \rho \dashv \Gamma_n} \quad \text{[T-REC-INTRO]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : \{ \ell_1 : \tau_1, \dots, \ell_n : \tau_n \} \;!\; \varepsilon \mid \rho \dashv \Gamma' \qquad k \in \{1..n\}}{\Delta; \Gamma; \Sigma; \Phi \vdash e.\ell_k : \tau_k \;!\; \varepsilon \mid \rho \dashv \Gamma'} \quad \text{[T-REC-PROJ]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau_k[\mu X.\, \Sigma_i K_i(\tau_i) / X] \;!\; \varepsilon \mid \rho \dashv \Gamma' \qquad \mathrm{zone}(\Sigma) \in \{Z_B, Z_C\} \text{ if } X \in \mathrm{FTV}(\tau_k)}{\Delta; \Gamma; \Sigma; \Phi \vdash K_k(e) : \mu X.\, \Sigma_i K_i(\tau_i) \;!\; \varepsilon \mid \rho \dashv \Gamma'} \quad \text{[T-ADT-INTRO]}$$

#### Zone A `BoundedArena<T, N, r>` Region-Scoped Allocation & Dereference

$$\frac{
\begin{array}{c}
r \text{ fresh} \qquad \Delta, r : \mathsf{Region}; \Gamma, a : (\mathsf{BoundedArena}\langle \tau, N, r \rangle, \mathsf{var}, \mathsf{Owned}, \sigma_0, r); \Sigma \oplus r; \Phi \vdash e : \tau_{\text{res}} \;!\; \varepsilon \mid \rho \\
r \notin \mathrm{FRV}(\tau_{\text{res}}) \cup \mathrm{FRV}(\varepsilon) \cup \mathrm{FRV}(\rho)
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{with\_arena}\langle \tau, N \rangle\; (\lambda a.\, e) : \tau_{\text{res}} \;!\; \varepsilon \mid \rho} \quad \text{[T-ARENA-SCOPE]}$$

$$\frac{\Gamma \vdash_{\text{place}} a : (\mathsf{BoundedArena}\langle \tau, N, r \rangle, \mathsf{var}, \mathsf{Owned}, \_) \qquad \Delta; \Gamma; \Sigma; \Phi \vdash e : \tau \;!\; \varepsilon \mid \rho}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{arena\_alloc}(\mathsf{var}\; a, e) : \mathsf{ArenaIdx}\langle r, \tau \rangle \;!\; (\varepsilon \mid \mathsf{ArenaFull}) \mid \rho} \quad \text{[T-ARENA-ALLOC]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash a : \mathsf{BoundedArena}\langle \tau, N, r \rangle \;!\; \varepsilon \mid \rho \qquad \Delta; \Gamma; \Sigma; \Phi \vdash h : \mathsf{ArenaIdx}\langle r, \tau \rangle \;!\; \varepsilon \mid \rho}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{arena\_get}(a, h) : \tau \;!\; \varepsilon \mid \rho} \quad \text{[T-ARENA-GET]}$$
*(Because $r$ is a fresh rigid region variable that cannot appear in $\tau_{\text{res}}$, no `ArenaIdx<r, τ>` can escape `with_arena`, proving dangling-index impossibility in Zone A with zero heap allocation!)*

#### Optional `T?` & Null-Coalescing `??`

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau \;!\; \varepsilon \mid \rho}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{Some}(e) : \tau? \;!\; \varepsilon \mid \rho} \quad \text{[T-SOME]} \qquad \frac{\Delta \vdash \tau : \star}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{None} : \tau? \;!\; \bot \mid \langle\rangle} \quad \text{[T-NONE]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e_1 : \tau? \;!\; \varepsilon \mid \rho \dashv \Gamma_1; \Phi_1 \qquad \Delta; \Gamma_1; \Sigma; \Phi_1 \vdash e_2 : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma_2; \Phi_2}{\Delta; \Gamma; \Sigma; \Phi \vdash e_1 \;\mathsf{??}\; e_2 : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma_2; \Phi_2} \quad \text{[T-COALESCE]}$$

### 3.5 Closures: Non-Escaping (`noesc`) vs. Escaping (`esc`) & Formal Region-Safety Proof

Let $\mathrm{Cap}(e) = \mathrm{FV}(e) \setminus \{x_1, \dots, x_n\}$ be the set of free variables captured by closure $\lambda^{\mu}(\overline{m_i\, x_i : \tau_i}).\, e$.

#### Rule `[T-CLO-NOESC]` — Non-Escaping Stack Closure (Allows Outer `var` Borrows)

$$\frac{
\begin{array}{c}
r_{\text{def}} = \mathrm{top}(R_{\text{stack}}(\Sigma)) \qquad \forall y \in \mathrm{Cap}(e).\; \Gamma(y) = (\tau_y, m_y, \mathsf{Owned}, \sigma_y, r_y) \land r_y \preceq_{\text{outer}} r_{\text{def}} \\
\Delta; \Gamma|_{\mathrm{Cap}(e)}, \overline{x_i : (\tau_i, m_i, \mathsf{Owned}, \sigma_i, r_{\text{clo}})}; \Sigma \oplus r_{\text{clo}}; \Phi \vdash_{Z_c} e : \tau_{\text{ret}} \;!\; \varepsilon \mid \rho
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \lambda^{\mathsf{noesc}}(\overline{m_i\, x_i : \tau_i}).\, e : \mathsf{NoEsc}\langle r_{\text{def}},\, (\overline{m_i\, x_i : \tau_i}) \xrightarrow{\mathsf{noesc}}_{Z_c} \tau_{\text{ret}} \;!\; \varepsilon \;\text{with}\; \rho \rangle \;!\; \bot \mid \langle\rangle} \quad \text{[T-CLO-NOESC]}$$

#### Rule `[T-CLO-ESC]` — Escaping Closure (Strictly Forbids Outer `var`, Linear Handles, `StaleView`, & Out-of-Scope `'t`)

$$\frac{
\begin{array}{c}
\mathrm{zone}(\Sigma) \in \{Z_B, Z_C\} \;\lor\; \mathrm{Cap}(e) = \emptyset \qquad \text{(Zone A forbids heap-allocating `esc` closures)} \\
\forall y \in \mathrm{Cap}(e).\; \Gamma(y) = (\tau_y, m_y, \mathsf{Owned}, (c_y, \iota_y), r_y) \implies
\begin{cases}
m_y = \mathsf{let} & \text{(else \texttt{E-MVS-VAR-ESCAPE})} \\
\neg \mathsf{Linear}(\tau_y) & \text{(else \texttt{E-MEM-LINEAR-ESCAPE})} \\
\iota_y \neq \mathsf{StaleView} & \text{(else \texttt{E-STATE-STALE-ESCAPE})} \\
\mathrm{FBV}(\tau_y) \subseteq \Delta_{\text{target}} & \text{(else \texttt{E-EFF-TENANT-BRAND-MISMATCH})}
\end{cases} \\
\mathrm{FBV}(\rho) \subseteq \Delta_{\text{target}} \qquad \mathsf{DbTx} \notin \rho \qquad \Delta; \Gamma_{\text{cap}}^{\text{let}}, \overline{x_i : (\tau_i, m_i, \mathsf{Owned}, \sigma_i, r_{\text{clo}})}; \Sigma_{\text{esc}}; \emptyset \vdash_{Z_c} e : \tau_{\text{ret}} \;!\; \varepsilon \mid \rho
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \lambda^{\mathsf{esc}}(\overline{m_i\, x_i : \tau_i}).\, e : (\overline{m_i\, x_i : \tau_i}) \xrightarrow{\mathsf{esc}}_{Z_c} \tau_{\text{ret}} \;!\; \varepsilon \;\text{with}\; \rho \;!\; \bot \mid \langle\rangle} \quad \text{[T-CLO-ESC]}$$

#### Non-Escape Confinement Rule (`[T-REGION-EXIT]`)

When exiting any lexical block/function/region $r$, the return type $\tau_{\text{out}}$ MUST satisfy:
$$r \notin \mathrm{FRV}(\tau_{\text{out}}) \qquad \text{(else \texttt{E-MVS-NOESC-ESCAPE})}$$
And no `NoEsc<r, _>` value may be written into a `var` place whose defining region $r_p \prec_{\text{outer}} r$, stored into any heap structure (`Vec`, `Map`, ADT field, record returned from $r$), or passed to a parameter expecting $\mu = \mathsf{esc}$ (since $\mathsf{noesc} \not<: \mathsf{esc}$ by `[S-ESC]`).

**Theorem 3.1 (Closure Capture & Non-Escape Soundness):**
1. *No Escaping `var` Borrow:* For every well-typed escaping closure $v = \lambda^{\mathsf{esc}}(\dots).\, e$, $\mathrm{Cap}(e) \cap \mathrm{VarPlaces}(\Gamma) = \emptyset$. Therefore, $v$ contains only owned `let` values (via `Copy` / `CowArc::clone` / last-use move) and never holds a reference to any mutable stack slot.
2. *No Escaping `noesc` Closure:* For every well-typed non-escaping closure $v : \mathsf{NoEsc}\langle r_{\text{def}}, \tau_f \rangle$, every reachable evaluation configuration holding $v$ executes strictly within the dynamic extent of region $r_{\text{def}}$; $v$ cannot survive the pop of $r_{\text{def}}$'s stack frame.
*Proof Sketch:* (1) follows immediately by inversion of `[T-CLO-ESC]` (premise $m_y = \mathsf{let}$ for all $y \in \mathrm{Cap}(e)$) and the fact that `[S-ESC]` is unidirectional ($\mathsf{esc} <: \mathsf{noesc}$, never $\mathsf{noesc} <: \mathsf{esc}$). (2) follows by induction on typing derivations using `[T-REGION-EXIT]` ($r_{\text{def}} \notin \mathrm{FRV}(\tau_{\text{out}})$), `[T-ASSIGN]` (strict type invariance forbids widening $\mathsf{NoEsc}\langle r_{\text{def}}, \tau_f \rangle$ into an outer-region slot), and `[T-CLO-ESC]` (which forbids capturing any `noesc` closure carrying an inner region $r_{\text{def}}$). $\blacksquare$

### 3.6 Polymorphism & Implicit HOF Effect/Error Row Instantiation

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e : \forall (\overline{\alpha_i : \kappa_i}), (\overline{\varepsilon_j : \mathsf{ErrRow}}), (\overline{\rho_k : \mathsf{EffRow}}).\, \tau \;!\; \varepsilon_0 \mid \rho_0 \\
\forall i.\; \Delta \vdash \tau_i : \kappa_i \qquad \forall j.\; \Delta \vdash \varepsilon'_j : \mathsf{ErrRow} \qquad \forall k.\; \Delta \vdash \rho'_k : \mathsf{EffRow}
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash e\langle \overline{\tau_i}, \overline{\varepsilon'_j}, \overline{\rho'_k} \rangle : \tau[\overline{\tau_i/\alpha_i}, \overline{\varepsilon'_j/\varepsilon_j}, \overline{\rho'_k/\rho_k}] \;!\; \varepsilon_0 \mid \rho_0} \quad \text{[T-INST]}$$

**Implicit HOF Row Polymorphism Elaboration (`[T-HOF-ELAB]` / Doc 64):**
Every surface higher-order function parameter `f: fn(A) -> B` without explicit `! E` or `with R` elaborates in Core $\lambda_{\text{Gift}}$ to a universally quantified row-polymorphic signature with fresh tail variables $..\varepsilon_f, ..\rho_f$:
$$\forall \varepsilon_f, \rho_f.\; (\dots,\; f : (A) \xrightarrow{\mathsf{noesc}}_Z B \;!\; ..\varepsilon_f \;\text{with}\; ..\rho_f,\; \dots) \xrightarrow{\mathsf{esc}}_Z \tau_{\text{out}} \;!\; (\varepsilon_{\text{own}} \mid ..\varepsilon_f) \;\text{with}\; (\rho_{\text{own}} \cup ..\rho_f)$$
At any call site where `f`'s error/effect variables remain unconstrained after unification, `[T-HOF-DEFAULT]` instantiates $..\varepsilon_f \mapsto \bot$ and $..\rho_f \mapsto \langle\rangle$, ensuring zero boilerplate for pure callers and zero coloring tax for effectful callers.

### 3.7 `Design<*>` Existential Skolem Open / Close & Typestate Transitions

#### Packing a Concrete Design into Existential `Design<D, *>`

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : \mathsf{Design}\langle D, S \rangle \;!\; \varepsilon \mid \rho \qquad \emptyset \neq S \subseteq \mathcal{S}_D}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{pack}\langle S, e \rangle : \mathsf{Design}\langle D, * \rangle \;!\; \varepsilon \mid \rho} \quad \text{[T-DESIGN-PACK]}$$

#### Opening Existential `Design<D, *>` with Rigid Skolem Non-Escape (`E-TYP-SKOLEM-ESCAPE`)

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e_1 : \mathsf{Design}\langle D, * \rangle \;!\; \varepsilon \mid \rho \dashv \Gamma_1; \Phi_1 \qquad \hat{s} \text{ fresh rigid Skolem } (\hat{s} \notin \mathrm{dom}(\Delta)) \\
\Delta, \hat{s} : \mathsf{State}(D);\; \Gamma_1, x : (\mathsf{Design}\langle D, \{\hat{s}\} \rangle, \mathsf{let}, \mathsf{Owned}, \sigma, r_{\text{cur}});\; \Sigma;\; \Phi_1 \vdash e_2 : \tau_{\text{result}} \;!\; \varepsilon \mid \rho \dashv \Gamma_2, x : \_; \Phi_2 \\
\hat{s} \notin \mathrm{FTV}(\tau_{\text{result}}) \cup \mathrm{FTV}(\varepsilon) \cup \mathrm{FTV}(\rho) \cup \mathrm{FTV}(\Gamma_2) \qquad \text{(else \texttt{E-TYP-SKOLEM-ESCAPE})}
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{open}\; e_1\; \mathsf{as}\; \langle \hat{s}, x \rangle\; \mathsf{in}\; e_2 : \tau_{\text{result}} \;!\; \varepsilon \mid \rho \dashv \Gamma_2; \Phi_2} \quad \text{[T-DESIGN-OPEN]}$$

#### Typestate Transition (`D.on_m`) & `PersistedCps` `StaleView` Yield Decay

$$\frac{
\begin{array}{c}
\Gamma \vdash_{\text{place}} p : (\mathsf{Design}\langle D, S_{\text{cur}} \rangle, \mathsf{var}, \mathsf{Owned}, (c, \mathsf{Verified})) \qquad S_{\text{cur}} \subseteq \mathrm{Pre}(D, m) \\
\Delta; \Gamma; \Sigma; \Phi \vdash \overline{e_i} : \overline{\tau_i} \;!\; \varepsilon \mid \rho \qquad \mathrm{Post}(D, m, S_{\text{cur}}) = S_{\text{next}} \qquad \mathsf{DbTx} \in \mathcal{C}_{\text{scope}}(\Sigma) \text{ (if persistent)}
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash D.\mathsf{on}_m(\mathsf{var}\; p, \overline{e_i}) : \mathsf{Unit} \;!\; (\varepsilon \mid \mathrm{Err}(D, m)) \mid \rho \dashv \Gamma[p \mapsto \mathsf{Design}\langle D, S_{\text{next}} \rangle]} \quad \text{[T-DESIGN-TRANS]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash_{Z_B} e : \tau_y \;!\; \varepsilon \mid \rho \dashv \Gamma_1; \Phi_1 \qquad \mathsf{DbTx} \notin \mathcal{C}_{\text{scope}}(\Sigma) \qquad \mathsf{Yield}\langle \tau_y, \tau_r \rangle \in \rho}{\Delta; \Gamma; \Sigma; \Phi \vdash_{Z_B} \mathsf{yield}(e) : \tau_r \;!\; \varepsilon \mid \rho \dashv \mathrm{decay}(\Gamma_1); \Phi_1} \quad \text{[T-YIELD-DECAY]}$$
where $\mathrm{decay}(\Gamma)$ maps every persistent `Design<D, S>` binding in $\Gamma$ to `StaleView<Design<D, S>>` (forcing explicit `D.reload` or `D.verify_version` before any post-yield mutation).

### 3.8 Typed Error Control Flow: `fail`, `catch`, and `?`

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : E \;!\; \varepsilon \mid \rho \qquad \Delta \vdash \tau : \star}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{fail}\; e : \tau \;!\; (E \mid \varepsilon) \mid \rho} \quad \text{[T-FAIL]}$$

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e_1 : \tau \;!\; (E_{\text{caught}} \mid \varepsilon_{\text{rem}}) \mid \rho \dashv \Gamma_1; \Phi_1 \\
E_{\text{caught}} \text{ and } \varepsilon_{\text{rem}} \text{ disjoint under } \equiv_{\text{ACI}} \\
\Delta; \Gamma, x : (E_{\text{caught}}, \mathsf{let}, \mathsf{Owned}, \sigma_x, r_{\text{cur}}); \Sigma; \Phi \vdash e_2 : \tau \;!\; \varepsilon_{\text{handler}} \mid \rho \dashv \Gamma_2, x : \_; \Phi_2
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{catch}\; e_1\; \{ \mid x : E_{\text{caught}} \mid e_2 \} : \tau \;!\; (\varepsilon_{\text{rem}} \mid \varepsilon_{\text{handler}}) \mid \rho \dashv \Gamma_1 \sqcap \Gamma_2; \Phi_1 \lor \Phi_2} \quad \text{[T-CATCH]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau \;!\; \varepsilon_1 \mid \rho \dashv \Gamma'; \Phi' \qquad \Delta \vdash \varepsilon_1 \subseteq_{\text{ACI}} \varepsilon_{\text{fn}}}{\Delta; \Gamma; \Sigma; \Phi \vdash e? : \tau \;!\; \varepsilon_{\text{fn}} \mid \rho \dashv \Gamma'; \Phi'} \quad \text{[T-TRY-ERR]}$$

$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau? \;!\; \varepsilon \mid \rho \dashv \Gamma'; \Phi' \qquad \Delta \vdash \mathsf{NotFound} \subseteq_{\text{ACI}} \varepsilon_{\text{fn}}}{\Delta; \Gamma; \Sigma; \Phi \vdash e? : \tau \;!\; (\varepsilon \mid \varepsilon_{\text{fn}}) \mid \rho \dashv \Gamma'; \Phi'} \quad \text{[T-TRY-OPT]}$$

### 3.9 Algebraic Effects: `perform` & `handle` (Affine 1-Shot `Cont`)

$$\frac{\Sigma_{\text{eff}}(E.\mathsf{op}) = (\tau_{\text{arg}} \to \tau_{\text{res}}) \qquad \Delta; \Gamma; \Sigma; \Phi \vdash e : \tau_{\text{arg}} \;!\; \varepsilon \mid \rho \qquad \Delta \vdash \langle E \mid \langle\rangle \rangle \subseteq_{\text{ACI}} \rho}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{perform}\; E.\mathsf{op}(e) : \tau_{\text{res}} \;!\; \varepsilon \mid \rho} \quad \text{[T-PERFORM]}$$

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau \;!\; \varepsilon \mid \langle E \mid \rho \rangle \\
\Delta; \Gamma, x : (\tau, \mathsf{let}, \mathsf{Owned}, \sigma_x, r_h); \Sigma; \Phi \vdash e_{\text{ret}} : \tau_{\text{out}} \;!\; \varepsilon' \mid \rho \\
\forall (\mathsf{op}_i : \tau_{a,i} \to \tau_{r,i}) \in E.\;
\Delta; \Gamma, y_i : (\tau_{a,i}, \mathsf{let}, \mathsf{Owned}, \sigma_y, r_h), k_i : (\mathsf{Cont}\langle \tau_{r,i}, \tau_{\text{out}}, \varepsilon', \rho \rangle, \mathsf{let}, \mathsf{Owned}, \sigma_k, r_h); \Sigma; \Phi \vdash_{\text{affine}(k_i)} e_i : \tau_{\text{out}} \;!\; \varepsilon' \mid \rho
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{handle}\; e\; \mathsf{with}\; \{ \mathsf{return}(x) \Rightarrow e_{\text{ret}};\; \overline{\mathsf{op}_i(y_i, k_i) \Rightarrow e_i} \} : \tau_{\text{out}} \;!\; (\varepsilon \mid \varepsilon') \mid \rho} \quad \text{[T-HANDLE]}$$

- **Affine 1-Shot Discipline ($\vdash_{\text{affine}(k_i)}$):** Inside handler arm $e_i$, the continuation $k_i$ is strictly affine (`!Copy`, `!Escape`, `!Persist`): it may be invoked via `resume(k_i, v)` **at most once** along any control-flow path (`E-EFF-MULTISHOT-CONT`). On any path where $k_i$ is not resumed (early return or `fail`), the runtime automatically fires `Abort(k_i)` to unwind the delimited LIFO cleanup stack $\sigma_{\text{unwind}}$.
- **Resuming a Continuation:**
  $$\frac{\Gamma(k) = (\mathsf{Cont}\langle \tau_{\text{in}}, \tau_{\text{out}}, \varepsilon, \rho \rangle, \mathsf{let}, \mathsf{Owned}, \_, \_) \qquad \Delta; \Gamma; \Sigma; \Phi \vdash e : \tau_{\text{in}} \;!\; \varepsilon \mid \rho \dashv \Gamma'}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{resume}(k, e) : \tau_{\text{out}} \;!\; \varepsilon \mid \rho \dashv \Gamma'[k \mapsto \mathsf{Moved}]} \quad \text{[T-RESUME]}$$

### 3.10 Structured Concurrency & Masked Cleanup: `parallel`, `race`, `defer`

#### `parallel { e_1, ..., e_n }` — Disjoint Write-Sets & Row Joins

$$\frac{
\begin{array}{c}
\mathrm{zone}(\Sigma) \in \{Z_B, Z_C\} \qquad \forall i \in \{1..n\}.\; \Delta; \Gamma; \Sigma; \Phi \vdash e_i : \tau_i \;!\; \varepsilon_i \mid \rho_i \\
\forall i \neq j.\; \Delta; \Phi \vdash \mathrm{Writes}(e_i) \bowtie (\mathrm{Reads}(e_j) \cup \mathrm{Writes}(e_j)) \qquad \text{(else \texttt{E-MVS-PARALLEL-VAR-RACE})} \\
\forall i.\; \mathsf{DbTx} \notin \rho_i \qquad \text{(transactional guards cannot be split across parallel tasks)}
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{parallel}\; \{ e_1, \dots, e_n \} : (\tau_1, \dots, \tau_n) \;!\; (\varepsilon_1 \mid \dots \mid \varepsilon_n) \mid (\rho_1 \cup \dots \cup \rho_n \cup \langle \mathsf{Cancel} \rangle)} \quad \text{[T-PARALLEL]}$$

#### `race { e_1, ..., e_n }` — Uniform Return Type & Static `CancelSafe` Verification

$$\frac{
\begin{array}{c}
\mathrm{zone}(\Sigma) \in \{Z_B, Z_C\} \qquad \forall i \in \{1..n\}.\; \Delta; \Gamma; \Sigma; \Phi \vdash e_i : \tau \;!\; \varepsilon_i \mid \rho_i \\
\forall i \neq j.\; \Delta; \Phi \vdash \mathrm{Writes}(e_i) \bowtie (\mathrm{Reads}(e_j) \cup \mathrm{Writes}(e_j)) \\
\forall i.\; \Delta; \Gamma \vdash \mathsf{CancelSafe}(e_i) \qquad \text{(else \texttt{E-CONC-NON-CANCEL-SAFE})}
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{race}\; \{ e_1, \dots, e_n \} : \tau \;!\; (\varepsilon_1 \mid \dots \mid \varepsilon_n) \mid (\rho_1 \cup \dots \cup \rho_n \cup \langle \mathsf{Cancel} \rangle)} \quad \text{[T-RACE]}$$
*(A branch $e_i$ satisfies $\mathsf{CancelSafe}(e_i)$ iff every non-`CancelSafe` linear protocol handle live across a cooperative `CancelPoint` inside $e_i$ is either closed before the `CancelPoint` or guarded by an explicit `defer`/`compensate` frame.)*

#### `defer(() => e_c); e_body` — Strictly Infallible, Non-Escaping, Masked Cleanup

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma \oplus \mathsf{Masked}; \Phi \vdash e_c : \mathsf{Unit} \;!\; \bot \mid \rho_c \qquad \text{(non-\(\bot\) error emits \texttt{E-CONC-DEFER-FALLIBLE})} \\
\mathrm{NoNonLocalJump}(e_c) \qquad \text{(forbids `return`/`break`/`continue`/`fail`; else \texttt{E-CONC-CLEANUP-ESCAPE})} \\
\Delta; \Gamma; \Sigma \oplus \mathsf{Defer}(e_c); \Phi \vdash e_{\text{body}} : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma'; \Phi'
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{defer}(() \Rightarrow e_c);\; e_{\text{body}} : \tau \;!\; \varepsilon \mid (\rho \cup \rho_c) \dashv \Gamma'; \Phi'} \quad \text{[T-DEFER]}$$

### 3.11 Pattern Matching, Exhaustiveness & Flow-Sensitive `is` Narrowing

#### Pattern Typing & Or-Pattern Identical Binding Law (`E-TYP-OR-PAT-BINDING-MISMATCH`)

Pattern typing $\Delta; \Phi \vdash p : \tau \Rightarrow (\Gamma_p, \Phi_p^+)$ binds variables in $\Gamma_p$ and produces positive path predicate $\Phi_p^+$:
- **Linearity (`E-TYP-DUPLICATE-PAT-BINDING`):** No identifier may be bound twice in a conjunctive pattern.
- **Or-Pattern Law (`[P-OR]`):**
  $$\frac{\Delta; \Phi \vdash p_1 : \tau \Rightarrow (\Gamma_1, \Phi_1^+) \qquad \Delta; \Phi \vdash p_2 : \tau \Rightarrow (\Gamma_2, \Phi_2^+) \qquad \Gamma_1 = \Gamma_2 \text{ (exact names, types, } m, \sigma_{\text{sec}})}{\Delta; \Phi \vdash (p_1 \mid p_2) : \tau \Rightarrow (\Gamma_1, \Phi_1^+ \lor \Phi_2^+)} \quad \text{[P-OR]}$$

#### `match` Typing with Maranget + Presburger Exhaustiveness & Pure Guards

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e_0 : \tau_0 \;!\; \varepsilon \mid \rho \dashv \Gamma_0; \Phi_0 \qquad \mathrm{sec}(e_0).c \neq \mathsf{Secret} \text{ (else \texttt{E-SEC-SECRET-BRANCH})} \\
\forall i \in \{1..k\}.\; \Delta; \Phi_0 \vdash p_i : \tau_0 \Rightarrow (\Gamma_{p_i}, \Phi_{p_i}^+) \\
\forall i \in \{1..k\}.\; \Delta; \Gamma_0, \Gamma_{p_i}; \Sigma; \Phi_0 \land \Phi_{p_i}^+ \vdash g_i : \mathsf{Bool} \;!\; \bot \mid \langle\rangle \qquad \text{(pure guard; else \texttt{E-TYP-IMPURE-MATCH-GUARD})} \\
\forall i \in \{1..k\}.\; \Delta; \Gamma_0, \Gamma_{p_i}; \Sigma; \Phi_0 \land \Phi_{p_i}^+ \land \mathrm{pred}(g_i) \land \bigwedge_{j < i} \neg\Phi_{p_j}^{\text{unguarded}} \vdash e_i : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma_i; \Phi_i \\
\mathrm{Exhaustive}_{\text{Maranget+QF\_LIA}}\big(\{ p_i \mid g_i \equiv \mathsf{true} \},\; \tau_0,\; \Phi_0\big) \qquad \text{(else \texttt{E-TYP-NON-EXHAUSTIVE-MATCH} / \texttt{-OPEN-SUM})}
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{match}\; e_0\; \{ \overline{p_i\; [\mathsf{when}\; g_i] \Rightarrow e_i} \} : \tau \;!\; \varepsilon \mid \rho \dashv \bigsqcap_{i=1}^k \Gamma_i;\; \bigvee_{i=1}^k \Phi_i} \quad \text{[T-MATCH]}$$
*(Note: Guarded arms where $g_i \not\equiv \mathsf{true}$ do **not** contribute to exhaustiveness coverage unless Tier-1 `QF_LIA` proves the disjunction of guards is a tautology over the matched partition. For open sum types $\tau_{\text{open}}$, the synthetic wildcard constructor $\star_{\text{open}}$ must be covered by an unguarded `_` or `other` arm.)*

#### Flow-Sensitive `e is P` Narrowing & `let P = e else { e_div }`

Define the flow-sensitive boolean judgment $\Delta; \Gamma; \Sigma; \Phi \vdash_{\text{bool}} b \Rightarrow (\Gamma^+, \Phi^+;\; \Gamma^-, \Phi^-)$:

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau \;!\; \varepsilon \mid \rho \qquad \Delta; \Phi \vdash P : \tau \Rightarrow (\Gamma_P, \Phi_P^+) \\
\forall (y : (\_, m_y, \_, \_, \_)) \in \Gamma_P.\; m_y = \mathsf{let} \qquad \text{(else \texttt{E-PAT-IS-BINDING-SCOPE})} \\
\Gamma^+ = \mathrm{narrow}^+(\Gamma, e, P) \cup \Gamma_P \qquad \Gamma^- = \mathrm{narrow}^-(\Gamma, e, P) \text{ (only if sub-pattern is irrefutable)}
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash_{\text{bool}} (e\; \mathsf{is}\; P) \Rightarrow (\Gamma^+, \Phi \land \Phi_P^+;\; \Gamma^-, \Phi \land \neg \Phi_P^{\text{irref}})} \quad \text{[T-IS-FLOW]}$$

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash_{\text{bool}} b \Rightarrow (\Gamma^+, \Phi^+;\; \Gamma^-, \Phi^-) \\
\Delta; \Gamma^+; \Sigma; \Phi^+ \vdash e_1 : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma_1; \Phi_1 \qquad \Delta; \Gamma^-; \Sigma; \Phi^- \vdash e_2 : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma_2; \Phi_2
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{if}\; b\; \{ e_1 \}\; \mathsf{else}\; \{ e_2 \} : \tau \;!\; \varepsilon \mid \rho \dashv \Gamma_1 \sqcap \Gamma_2; \Phi_1 \lor \Phi_2} \quad \text{[T-IF-FLOW]}$$

$$\frac{
\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi \vdash e_1 : \tau_1 \;!\; \varepsilon \mid \rho \dashv \Gamma_1; \Phi_1 \qquad \Delta; \Phi_1 \vdash P : \tau_1 \Rightarrow (\Gamma_P, \Phi_P^+) \\
\Delta; \Gamma_1; \Sigma; \Phi_1 \land \neg \Phi_P^{\text{irref}} \vdash e_{\text{div}} : \bot \;!\; \varepsilon \mid \rho \qquad \text{(else \texttt{E-TYP-LET-ELSE-NON-DIVERGING})} \\
\Delta; \Gamma_1, \Gamma_P; \Sigma; \Phi_1 \land \Phi_P^+ \vdash e_2 : \tau_2 \;!\; \varepsilon \mid \rho \dashv \Gamma_2; \Phi_2
\end{array}
}{\Delta; \Gamma; \Sigma; \Phi \vdash \mathsf{let}\; P = e_1\; \mathsf{else}\; \{ e_{\text{div}} \};\; e_2 : \tau_2 \;!\; \varepsilon \mid \rho \dashv \Gamma_2; \Phi_2} \quad \text{[T-LET-ELSE]}$$

- **Boolean Connective Propagation:** For $b_1 \land b_2$, $b_2$ is checked under $(\Gamma_1^+, \Phi_1^+)$ and the `then`-branch receives $(\Gamma_2^+, \Phi_2^+)$. For $\neg b$, positive and negative environments swap, and any pattern bindings introduced in $\Gamma_P$ are **stripped** (`E-PAT-IS-BINDING-SCOPE`). For $b_1 \lor b_2$, a pattern binding survives into the `then`-branch iff both $b_1$ and $b_2$ bind it with identical type, mode, and security label.

---

## 4. Decidability Theorem & Constructive Termination Proof

**Theorem 4.1 (Decidability & Finite-Time Termination of Core $\lambda_{\text{Gift}}$ Static Checking):**
Let $P$ be any finite Core $\lambda_{\text{Gift}}$ program (AST of size $|P| < \infty$ with finite type declarations, function definitions, and refinement predicates). The algorithmic static checker $\mathcal{A}_{\text{Gift}}(P)$ — comprising:
1. Static Polymorphic-Recursion & Non-Regular ADT Rejection (`E-TYP-POLY-REC`),
2. Bidirectional Type Checking & Subtyping with Skolem/Region/Variance Enforcement,
3. Level-Based HM + ACI Error/Effect Row Unification with Strict Occurs-Check (`E-RECURSIVE-EFFECT-ROW`),
4. Presburger (`QF_LIA`) & Abelian ($\mathbb{Z}^k$) Smith Normal Form Side-Condition Discharging, and
5. Maranget + Finite Interval-Union Pattern Exhaustiveness Checking —

**terminates in finite time** on every input $P$, returning either a valid typing derivation $\Delta; \Gamma; \Sigma; \Phi \vdash P : \tau \;!\; \varepsilon \mid \rho$ (with principal type/row scheme whenever one exists) or a deterministic diagnostic error.

### Proof (Component-Wise Well-Founded Measures & Acyclic Pipeline Composition)

We prove termination of each stage via an explicit well-founded measure $(M, \prec)$ and show that the coupling between stages is strictly acyclic (no unbounded back-edges).

#### Lemma 4.1 (Termination of Polymorphic-Recursion & Non-Regular ADT Rejection — `E-TYP-POLY-REC`)
Construct two finite directed weighted call/dependency graphs from $P$:
1. **Type-Definition Parameter Graph $G_{\text{tparam}} = (V_T, E_T, w_T)$:** Vertices are `(TypeDecl, param_idx)`; an edge $(T, i) \xrightarrow{w} (U, j)$ has weight $w = 0$ if $T$'s $i$-th parameter appears identically as $U$'s $j$-th argument, and $w = +1$ if it appears strictly inside a type constructor or non-identity `NatExpr` (e.g., `Option<T>`, `N + 1`).
2. **Function Call-Graph Parameter Graph $G_{\text{param}} = (V_F, E_F, w_F)$:** Vertices are `(FnDecl, param_idx)` within each strongly connected component $C$ of the call graph; edge weights $w \in \{0, +1\}$ (or $-1$ for strictly shrinking coherent-handle structural projections).

- **Termination:** $|V_T|, |V_F| \le |P|$ and $|E_T|, |E_F| \le |P|^2$. Running Tarjan's SCC algorithm ($O(|V| + |E|)$) on $G_{\text{tparam}}$ and Bellman-Ford longest-path cycle detection ($O(|V_C| \cdot |E_C|)$) on each SCC $C$ of $G_{\text{param}}$ terminates in strictly polynomial time $O(|P|^3)$.
- **Consequence (Finite Monomorphization & Bounded Type Expansion):** Every program passing `E-TYP-POLY-REC` contains zero strictly positive-weight cycles in $G_{\text{tparam}}$ and $G_{\text{param}}$. Consequently: (i) type alias expansion terminates in at most $|V_T|$ steps, (ii) all recursive ADTs are regular ($\mu X.\, F(X)$ with fixed parameters), and (iii) the set of reachable monomorphic instantiations is finite, eliminating the undecidability of general System F / polymorphic recursion (Kfoury–Tiuryn–Urzyczyn). $\square$

#### Lemma 4.2 (Termination of Bidirectional Type Checking & Structural Subtyping)
Because Lemma 4.1 eliminates all cyclic type aliases and non-regular type expansions, every type $\tau$ has a finite syntactic tree size $\mathrm{size}(\tau) \in \mathbb{N}$ (with regular recursive ADTs $\mu X.\, \Sigma_i K_i(\tau_i)$ compared nominally by nominal type ID + invariant/covariant parameter subtyping).
- **Subtyping Termination:** Every premise of rules `[S-REC-COV]`, `[S-OPT-COV]`, `[S-ADT-COV]`, `[S-FUN]`, `[S-BVEC-INV]`, `[S-ARENA-INV]`, `[S-AIDX-INV]`, `[S-REFINE]` strictly decreases the lexicographic measure $\mu_{\text{sub}}(\tau_1, \tau_2) = \mathrm{size}(\tau_1) + \mathrm{size}(\tau_2) \in \mathbb{N}$, with `[S-REFL]`, `[S-BOT]`, `[S-DES-SET]`, `[S-DES-EXIST]`, `[S-QTY-INV]`, `[S-DEC-INV]` as immediate base cases. Algorithmic subtyping eliminates `[S-TRANS]` via standard transitivity admissibility on normalized types/rows.
- **Expression Checking Termination:** Every inference rule in §3 (with `[T-SUB]` folded into check-mode boundaries `e ⇐ τ`) decomposes $e$ into strictly smaller proper sub-expressions, strictly decreasing $|e| \in \mathbb{N}$. Hence bidirectional constraint generation terminates in $O(|P|)$ recursive calls and emits a finite constraint set $\mathcal{C}$ with $|\mathcal{C}| = O(|P|)$. $\square$

#### Lemma 4.3 (Termination & Principal Unifier of HM + ACI Error/Effect Row Unification)
Let $\mathcal{C}$ be the finite set of type, error-row, and effect-row unification constraints generated by Lemma 4.2. Define the well-founded lexicographic measure on $\mathcal{C}$ over $(\mathbb{N}^3, <_{\text{lex}})$:
$$\mu_{\text{unif}}(\mathcal{C}) = \big(\, |\mathrm{FUV}(\mathcal{C})|,\; \mathrm{TermSize}(\mathcal{C}),\; \mathrm{RowSplit}(\mathcal{C}) \,\big)$$
where $|\mathrm{FUV}(\mathcal{C})|$ is the number of unsolved unification variables (type, error-tail, effect-tail), $\mathrm{TermSize}(\mathcal{C})$ is the sum of syntactic sizes of all constraints, and $\mathrm{RowSplit}(\mathcal{C})$ is the count of un-normalized row equations.
- **Standard HM Type Unification:** Eliminating a variable $\alpha = \tau$ checks $\alpha \notin \mathrm{FUV}(\tau)$ (strict occurs-check, else `E-TYP-INFINITE-TYPE`) and substitutes $\tau$ for $\alpha$ throughout $\mathcal{C}$, strictly decreasing $|\mathrm{FUV}(\mathcal{C})|$. Decomposing matching constructors $F(\bar{\tau}) = F(\bar{\tau}')$ preserves $|\mathrm{FUV}(\mathcal{C})|$ and strictly decreases $\mathrm{TermSize}(\mathcal{C})$.
- **ACI Error-Row & Effect-Row Unification (Leijen / Rémy Row Rewriting):**
  Given $\langle L_1 \mid \rho_1 \rangle = \langle L_2 \mid \rho_2 \rangle$:
  1. If $L_1 = L_2$: reduce to $\rho_1 = \rho_2$, strictly decreasing $\mathrm{TermSize}(\mathcal{C})$.
  2. If $L_1 \neq L_2$ and $\rho_2 = \langle L_1 \mid \rho'_2 \rangle$: commute $L_1$ to the head (finite swap over distinct labels) and cancel $L_1$, strictly decreasing $\mathrm{TermSize}(\mathcal{C})$.
  3. If $L_1 \neq L_2$ and $\rho_2$ ends in a fresh tail variable $..\rho_v$: introduce a single fresh tail $..\rho'_v$ with $..\rho_v \mapsto \langle L_1 \mid ..\rho'_v \rangle$ **only if** $..\rho_v \notin \mathrm{FUV}(\rho_1)$ (strict occurs-check `E-RECURSIVE-EFFECT-ROW`), and immediately cancel $L_1$. Although $..\rho'_v$ replaces $..\rho_v$ (keeping $|\mathrm{FUV}|$ unchanged), the atom $L_1$ is permanently removed from the left-hand side, strictly decreasing $\mathrm{TermSize}(\mathcal{C})$.
  4. Duplicate atoms on either side are collapsed by ACI idempotence, strictly decreasing $\mathrm{TermSize}(\mathcal{C})$.
  5. Any constraint involving a rigid Skolem $\hat{s}$ or rigid region $r$ fails immediately unless identical (`E-TYP-SKOLEM-ESCAPE` / `E-MVS-NOESC-ESCAPE`), strictly terminating.
Because $(\mathbb{N}^3, <_{\text{lex}})$ is well-founded and every rewriting step strictly decreases $\mu_{\text{unif}}(\mathcal{C})$, unification terminates in finite steps and produces a unique most general unifier (MGU) up to $\equiv_{\text{ACI}} / \equiv_{\text{EFF}}$. $\square$

#### Lemma 4.4 (Decidability & Termination of Presburger `QF_LIA` & Abelian $\mathbb{Z}^k$ Dimension Checking)
1. **Presburger `QF_LIA` (`NatExpr` & `Formula`):** Because `E-TYP-NONLINEAR-INDEX` forbids variable-variable multiplication and variable division, every emitted index/length/refinement side-condition $\Delta; \Phi \models \phi$ is a quantifier-free formula in linear integer arithmetic (`QF_LIA`). By Presburger's Theorem (1929) and Cooper's / Simplex + Branch-and-Bound decision procedures, validity of $\Phi \implies \phi$ is **decidable** and terminates in finite time (and executes in polynomial time on the difference-logic $x - y \le c$ fragment covering $>98\%$ of array/slice bounds).
2. **Abelian Dimension Unification (`DimExpr`):** Every dimensional constraint $D_1 =_{\text{Dim}} D_2$ translates to a linear Diophantine system $A \mathbf{x} = \mathbf{b}$ over $\mathbb{Z}$ across the finite basis of $k$ base units present in $P$. Computing the **Smith Normal Form** $U A V = S = \mathrm{diag}(d_1, \dots, d_r, 0, \dots, 0)$ via Euclidean row/column operations terminates in polynomial time $O(m n \min(m, n))$ (Kannan–Bachem) and decides integer solvability completely ($d_i \mid (U\mathbf{b})_i$ for all $1 \le i \le r$, and $(U\mathbf{b})_i = 0$ for $i > r$; else `E-TYP-DIM-NON-INTEGER-ROOT` / `E-TYP-DIM-MISMATCH`). $\square$

#### Lemma 4.5 (Termination of Maranget + Interval-Union Pattern Exhaustiveness)
For any `match` scrutinee of finite type $\tau_0$ and pattern matrix $\mathcal{M}$ of width $w$ and $k$ rows:
- Each Maranget specialization step $\mathcal{S}(c, \mathcal{M})$ strictly decreases the total constructor/tuple depth of the matrix columns.
- For integer/refined-range columns, collecting all finite endpoints from the $k$ arms partitions the domain into at most $2k + 1$ atomic intervals, each tested finitely against $\Phi_0$ via Lemma 4.4.
- Open sum types add exactly one finite synthetic constructor $\star_{\text{open}}$.
Thus $\mathrm{Exhaustive}_{\text{Maranget+QF\_LIA}}$ terminates in finite time for every `match` expression. $\square$

#### Proof of Theorem 4.1 (Global Composition)
The static checker executes in a strictly acyclic pipeline:
$$\text{Lemma 4.1 (Poly-Rec)} \longrightarrow \text{Lemma 4.2 (Bidir Gen)} \longrightarrow \text{Lemma 4.3 (HM+ACI Unif)} \longrightarrow \text{Lemma 4.4 (QF\_LIA + SNF)} \longrightarrow \text{Lemma 4.5 (Exhaustiveness)}$$
No downstream stage introduces new generic declarations, recursive cycles, or unification variables back into an upstream stage. By finite sequential composition of terminating procedures (Lemmas 4.1–4.5), $\mathcal{A}_{\text{Gift}}(P)$ terminates in finite time on every input program $P$. $\blacksquare$

---

## 5. Mechanization Mapping & Cross-Reference Matrix (Doc 83 & Doc 91)

| Doc 92 Section | Formal Artifact | Doc 83 Theorem Anchor | Primary Mechanization Target | Canonical Diagnostic Codes |
| :--- | :--- | :---: | :--- | :--- |
| §1.1–1.4 | Type, ACI Row, Kind, `QF_LIA`/`Dim` Grammar | `T4`, `T5`, `T8` | Lean 4 (`Gift/Core/Types.lean`) | `E-RECURSIVE-EFFECT-ROW`, `E-TYP-NONLINEAR-INDEX` |
| §2.1–2.4 | Subtyping, Zero-Bivariance & ACI Subsumption | `T8`, `T9` | Lean 4 + Iris/Rocq (`Gift/Core/Subtyping.lean`) | `E-VAR-ERR-INVARIANCE`, `E-COH-SUBTYPE-AMBIGUITY` |
| §3.1–3.4 | Zones, Primitives, MVS-2A `var` & `BoundedArena` | `T4`, `T6`, `T11`, `T13` | Lean 4 + Iris/Rocq (`Gift/Core/Typing.lean`) | `E-EFF-ZONE-A-VIOLATION`, `E-MVS-ALIAS-INDEX`, `E-MEM-USE-AFTER-MOVE` |
| §3.5 | `noesc` vs. `esc` Closures & Region Confinement | `T7`, `T9`, `T11` | Iris/Rocq (`Gift/Core/Closures.v`) | `E-MVS-VAR-ESCAPE`, `E-MVS-NOESC-ESCAPE`, `E-MEM-LINEAR-ESCAPE`, `E-EFF-TENANT-BRAND-MISMATCH` |
| §3.6–3.7 | HOF Row Instantiation & `Design<*>` Skolem Open | `T7`, `T9`, `T10` | Lean 4 + Iris/Rocq (`Gift/Core/DesignSkolem.lean`) | `E-TYP-SKOLEM-ESCAPE`, `E-STATE-MUTATE-STALE` |
| §3.8–3.10 | `fail`/`catch`/`?`, `handle`/`perform`, `parallel`/`race`/`defer` | `T4`, `T5`, `T6`, `T20` | Lean 4 + Iris/Rocq (`Gift/Core/Effects.lean`) | `E-EFF-MULTISHOT-CONT`, `E-MVS-PARALLEL-VAR-RACE`, `E-CONC-NON-CANCEL-SAFE`, `E-CONC-DEFER-FALLIBLE`, `E-CONC-CLEANUP-ESCAPE` |
| §3.11 | `match` Exhaustiveness & `is` Flow Narrowing | `T10` | Lean 4 (`Gift/Core/Patterns.lean`) | `E-TYP-NON-EXHAUSTIVE-MATCH`, `E-TYP-NON-EXHAUSTIVE-OPEN-SUM`, `E-TYP-OR-PAT-BINDING-MISMATCH`, `E-PAT-IS-BINDING-SCOPE` |
| §4 | Decidability Theorem & Termination Proof | `T10` | Lean 4 (`Gift/Core/Decidability.lean`) | `E-TYP-POLY-REC`, `E-TYP-DIM-NON-INTEGER-ROOT`, `E-TYP-INFINITE-TYPE` |
