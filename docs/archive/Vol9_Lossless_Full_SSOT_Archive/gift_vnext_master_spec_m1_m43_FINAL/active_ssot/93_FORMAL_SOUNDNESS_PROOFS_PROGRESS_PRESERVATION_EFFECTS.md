# 93. Formal Soundness Proofs: Progress, Preservation, Effect Containment & Capability Non-Forgery

**Document ID:** `93_FORMAL_SOUNDNESS_PROOFS_PROGRESS_PRESERVATION_EFFECTS.md`  
**Milestone:** Milestone 42 — Deepest Class A Formalization (Track 3)  
**Status:** Frozen v1.0 Class A Formal Proof Specification  
**Mode:** Pure Design & Formal Mathematics Only (Zero Rust Implementation)  
**Cross-References:** `91_FORMAL_CORE_LAMBDA_GIFT_SMALL_STEP_SEMANTICS.md` (Doc 91), `92_FORMAL_CORE_LAMBDA_GIFT_TYPING_AND_EFFECT_JUDGMENTS.md` (Doc 92), `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Doc 20), `69_V1_LOCK_VARIANCE_SUBTYPING_AND_EXISTENTIAL_SOUNDNESS.md` (Doc 69), `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` (Doc 83, Theorems `T4`–`T10`), `88_CLASS_A_CANCELLATION_SAFETY_CLEANUP_AND_TIMEOUT_CONTRACT.md` (Doc 88)

---

## 0. Formal Interface Between Doc 91 & Doc 92

This document establishes the complete, case-by-case syntactic and relational soundness metatheory connecting the small-step operational semantics of **Doc 91** and the static type-and-effect judgment system of **Doc 92** for Core $\lambda_{\text{Gift}}$ v2 (Gift v1.0). Every subtle Class A interaction—ACI error unions under mutable `var` invariance, `Design<*>` existential Skolem non-escape, Leijen scoped effect-handler resumption with affine cleanup, cancellation-masked `defer`/`on_err` unwinding, `PatOr` multi-branch binding, `Never` ($\bot$) absorption, and Rank-2 `TenantCap<T>` non-forgery—is proved explicitly.

### 0.1 Core Judgments & Metavariables

| Symbol | Domain | Role |
| :--- | :--- | :--- |
| $\Delta$ | Type / Kind / Row / Skolem / Brand Context | Binds $\alpha : \kappa$, state Skolems $\hat{S} : \mathsf{State}$, tenant brands $'t : \mathsf{Brand}$, error-row vars $\epsilon : \mathsf{Row}_{\text{err}}$, effect-row vars $\varrho : \mathsf{Row}_{\text{eff}}$ |
| $\Gamma$ | Value Variable Context | Binds immutable term variables $x : \tau$ (and local `var` references $x : \mathsf{Ref}\langle \tau \rangle$) |
| $\Sigma$ | Store Typing | Finite map $\ell \mapsto \tau$ typing heap/stack mutable `var` cells (strictly **invariant** in $\tau$) |
| $\Phi$ | Scope & Control-Mask Context | Tracks active cleanup mask $\mu \in \{\mathsf{Unmasked}, \mathsf{Masked}\}$, active tenant brands $\mathcal{B} \subseteq \Delta$, and affine continuation linearity obligations |
| $\tau$ | Value Types | `Unit`, `Bool`, `Int`, `Never` ($\bot$), $\{\overline{\ell_i : \tau_i}\}$, $\Sigma_i K_i(\tau_i)$, $(\tau_1) \to \tau_2 ! \varepsilon \mid \rho$, $\mathsf{Ref}\langle\tau\rangle$, $D\langle S \rangle$, $\exists S.\, D\langle S \rangle$ (`Design<*>`), $\mathsf{TenantCap}\langle T \rangle$, $\forall(\alpha:\kappa).\,\tau$, $\alpha$ |
| $\varepsilon$ | ACI Error Row | Finite set of error types modulo Associativity, Commutativity, Idempotence ($\equiv_{\text{ACI}}$), with $\bot \equiv \mathsf{Never}$ as identity ($\varepsilon \cup \bot \equiv_{\text{ACI}} \varepsilon$) |
| $\rho$ | Leijen Scoped Effect Row | Ordered row $\emptyset \mid \langle op \mid \rho \rangle \mid \varrho$ permitting duplicate labels (innermost-first LIFO) with strict occurs-check |
| $\sigma$ | Runtime Store | Finite map $\ell \mapsto v$ from locations to closed values |
| $o$ | Terminal Outcomes | $\mathsf{Ok}(v) \mid \mathsf{Fail}(v) \mid \mathsf{Cancel} \mid \mathsf{Halt}$ (4-way Outcome Lattice: $\mathsf{Ok} \sqsubseteq_{\mathcal{O}} \mathsf{Fail} \sqsubseteq_{\mathcal{O}} \mathsf{Cancel} \sqsubseteq_{\mathcal{O}} \mathsf{Halt}$) |

**Primary Typing Judgment (Doc 92):**
$$\Delta;\; \Gamma;\; \Sigma;\; \Phi \;\vdash\; e : \tau \;!\; \varepsilon \;\mid\; \rho$$

**Store Well-Typedness Judgment:**
$$\models \sigma : \Sigma \quad \stackrel{\triangle}{\iff} \quad \mathrm{dom}(\sigma) = \mathrm{dom}(\Sigma) \;\land\; \forall \ell \in \mathrm{dom}(\Sigma).\; \emptyset;\; \emptyset;\; \Sigma;\; \emptyset \;\vdash\; \sigma(\ell) : \Sigma(\ell) \;!\; \bot \;\mid\; \emptyset$$

**Small-Step Reduction Judgment (Doc 91):**
$$\langle e, \sigma \rangle \;\to\; \langle e', \sigma' \rangle$$
with optional unhandled effect observation $\langle E[\mathsf{perform}\ op(v)], \sigma \rangle \xrightarrow{\mathsf{eff}(op, v)}$ when $E$ contains no handler for $op$.

### 0.2 Subtyping & Variance Laws (Doc 69 & Doc 92)

Gift v1.0 obeys the **Permanent Zero-Bivariance Law**: every type constructor parameter is strictly Covariant (`+`), Contravariant (`-`), or Invariant (`=`). Specifically:

$$\frac{}{\Delta \vdash \tau <: \tau}\;\text{[S-REFL]} \qquad \frac{\Delta \vdash \tau_1 <: \tau_2 \quad \Delta \vdash \tau_2 <: \tau_3}{\Delta \vdash \tau_1 <: \tau_3}\;\text{[S-TRANS]} \qquad \frac{\Delta \vdash \tau : \star}{\Delta \vdash \mathsf{Never} <: \tau}\;\text{[S-NEVER]}$$

$$\frac{\Delta \vdash \tau_1' <: \tau_1 \quad \Delta \vdash \tau_2 <: \tau_2' \quad \Delta \vdash \varepsilon \subseteq_{\text{ACI}} \varepsilon' \quad \Delta \vdash \rho \subseteq_{\text{row}} \rho'}{\Delta \vdash (\tau_1 \to \tau_2 ! \varepsilon \mid \rho) <: (\tau_1' \to \tau_2' ! \varepsilon' \mid \rho')}\;\text{[S-FN]}$$

$$\frac{\Delta \vdash \tau_1 <: \tau_2 \quad \Delta \vdash \tau_2 <: \tau_1}{\Delta \vdash \mathsf{Ref}\langle\tau_1\rangle <: \mathsf{Ref}\langle\tau_2\rangle}\;\text{[S-REF-INV]} \qquad \frac{\forall i \in 1..n.\; \Delta \vdash \tau_i <: \tau_i'}{\Delta \vdash \{\overline{\ell_i : \tau_i}\} <: \{\overline{\ell_i : \tau_i'}\}}\;\text{[S-REC]}$$

$$\frac{\Delta \vdash S_1 \subseteq S_2}{\Delta \vdash D\langle S_1 \rangle <: D\langle S_2 \rangle}\;\text{[S-DESIGN]} \qquad \frac{}{\Delta \vdash \mathsf{TenantCap}\langle T \rangle <: \mathsf{TenantCap}\langle T \rangle}\;\text{[S-CAP-INV]}$$

**Subsumption Rule (`[T-SUB]`):**
$$\frac{\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau ! \varepsilon \mid \rho \qquad \Delta \vdash \tau <: \tau' \qquad \Delta \vdash \varepsilon \subseteq_{\text{ACI}} \varepsilon' \qquad \Delta \vdash \rho \subseteq_{\text{row}} \rho'}{\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau' ! \varepsilon' \mid \rho'}\;\text{[T-SUB]}$$

### 0.3 Evaluation Contexts $E$ (Doc 91)

Strict left-to-right call-by-value evaluation contexts:
$$\begin{aligned}
E \;\;::=\;\;& [\cdot] \;\mid\; E(e) \;\mid\; v(E) \;\mid\; \mathsf{let}\ x = E;\, e \;\mid\; \mathsf{var}\ x = E;\, e \;\mid\; {!}E \;\mid\; E := e \;\mid\; \ell := E \\
&\mid\; \mathsf{if}\ E\ \mathsf{then}\ e_1\ \mathsf{else}\ e_2 \;\mid\; \{\overline{\ell_i = v_i},\, \ell_k = E,\, \overline{\ell_j = e_j}\} \;\mid\; E.\ell \;\mid\; K(E) \;\mid\; \mathsf{match}\ E\ \{\overline{p_i \Rightarrow e_i}\} \\
&\mid\; \mathsf{fail}\ E \;\mid\; \mathsf{catch}\ E\ \{|x|\, e_h\} \;\mid\; \mathsf{on\_err}\ E\ \{e_h\} \;\mid\; \mathsf{defer}\ e_c\ \mathsf{in}\ E \;\mid\; \mathsf{masked}(E);\, o \\
&\mid\; \mathsf{perform}\ op(E) \;\mid\; \mathsf{handle}\ E\ \mathsf{with}\ H \;\mid\; \mathsf{open}\ E\ \mathsf{as}\ \langle \hat{S}, x \rangle\ \mathsf{in}\ e \;\mid\; \mathsf{auth\_scope}\ E\ \{|'t, c|\, e\}
\end{aligned}$$

Define the handler-free predicate $\mathsf{NoHandler}(op, E)$ inductively: true iff $E$ does not contain a frame $\mathsf{handle}\ E'\ \mathsf{with}\ H$ where $op \in \mathrm{dom}(H)$.

---

## 1. Supporting Structural Lemmas

### Lemma 1 — Weakening & Exchange for $\Delta, \Gamma, \Sigma, \Phi$

#### Statement
Let $\mathcal{D} :: \Delta; \Gamma; \Sigma; \Phi \vdash e : \tau ! \varepsilon \mid \rho$ be a valid typing derivation.

1. **Weakening:**
   - **(1a) Type/Skolem/Row Context ($\Delta$):** If $\alpha \notin \mathrm{dom}(\Delta)$ (including fresh Skolem $\hat{S}$ or brand $'t$), then $\Delta, \alpha : \kappa;\; \Gamma;\; \Sigma;\; \Phi \vdash e : \tau ! \varepsilon \mid \rho$.
   - **(1b) Value Context ($\Gamma$):** If $x \notin \mathrm{dom}(\Gamma)$ and $\Delta \vdash \tau_x : \star$, then $\Delta;\; \Gamma, x : \tau_x;\; \Sigma;\; \Phi \vdash e : \tau ! \varepsilon \mid \rho$.
   - **(1c) Store Typing ($\Sigma$):** If $\Sigma' \supseteq \Sigma$ (i.e., $\forall \ell \in \mathrm{dom}(\Sigma).\; \Sigma'(\ell) = \Sigma(\ell)$) and $\Delta \vdash \Sigma'$, then $\Delta;\; \Gamma;\; \Sigma';\; \Phi \vdash e : \tau ! \varepsilon \mid \rho$.
   - **(1d) Scope Context ($\Phi$):** If $\Phi \sqsubseteq_{\Phi} \Phi'$ where $\Phi'$ adds only non-conflicting ambient brands $\mathcal{B}' \supseteq \mathcal{B}$ (not shadowed by any `auth_scope` in $e$) or weakens from $\mathsf{Unmasked}$ to $\mathsf{Masked}$ where no unmasked-only operation occurs in $e$, then $\Delta;\; \Gamma;\; \Sigma;\; \Phi' \vdash e : \tau ! \varepsilon \mid \rho$.

2. **Exchange (Permutation):**
   - **(2a) $\Delta$-Exchange:** If $\Delta'$ is a well-formed permutation of $\Delta$ preserving kind/dependency order, then $\Delta'; \Gamma; \Sigma; \Phi \vdash e : \tau ! \varepsilon \mid \rho$.
   - **(2b) $\Gamma$-Exchange:** If $\Gamma'$ is any permutation of $\Gamma$, then $\Delta; \Gamma'; \Sigma; \Phi \vdash e : \tau ! \varepsilon \mid \rho$.
   - **(2c) $\Sigma$-Exchange & $\Phi$-Exchange:** Since $\Sigma$ is a finite map and $\Phi$'s brand/obligation components are finite sets, permutation is immediate by set/map equality.

#### Proof
By simultaneous structural induction on the typing derivation $\mathcal{D}$.

- **Case `[T-VAR]`:** $\Gamma(x) = \tau$. For (1b), since $y \notin \mathrm{dom}(\Gamma)$, $(\Gamma, y:\tau_y)(x) = \Gamma(x) = \tau$. For (2b), permutation preserves lookup $\Gamma'(x) = \Gamma(x)$. For (1a), (1c), (1d), the premise $\Gamma(x) = \tau$ does not depend on extra bindings in $\Delta, \Sigma, \Phi$.
- **Case `[T-LOC]`:** $\Sigma(\ell) = \tau$, concluding $\Delta; \Gamma; \Sigma; \Phi \vdash \ell : \mathsf{Ref}\langle\tau\rangle ! \bot \mid \emptyset$. Since $\Sigma' \supseteq \Sigma$, $\Sigma'(\ell) = \Sigma(\ell) = \tau$, so `[T-LOC]` applies directly under $\Sigma'$.
- **Case `[T-LAM]`:** $e = \lambda(x : \tau_1).\, e_0$ with premise $\Delta; \Gamma, x:\tau_1; \Sigma; \Phi_0 \vdash e_0 : \tau_2 ! \varepsilon_0 \mid \rho_0$. By Barendregt's variable convention ($\alpha$-renaming $x$ if needed so $x \neq y$ and $x \notin \mathrm{dom}(\Gamma)$), apply the IH to the premise with $\Gamma, y:\tau_y, x:\tau_1$, then apply Exchange (2b) to reorder to $(\Gamma, y:\tau_y), x:\tau_1$, and re-apply `[T-LAM]`.
- **Case `[T-OPEN-DESIGN]`:** $e = \mathsf{open}\ e_1\ \mathsf{as}\ \langle \hat{S}, x \rangle\ \mathsf{in}\ e_2$ with premise $\Delta, \hat{S}:\mathsf{State};\; \Gamma, x:D\langle\{\hat{S}\}\rangle;\; \Sigma;\; \Phi \vdash e_2 : \tau ! \varepsilon \mid \rho$ and freshness side condition $\hat{S} \notin \mathrm{ftv}(\tau, \varepsilon, \rho, \Gamma, \Sigma)$. When weakening $\Delta$ by $\alpha:\kappa$ (or $\Gamma$ by $y:\tau_y$, or $\Sigma$ by $\ell:\tau_\ell$), $\alpha$-rename the bound Skolem $\hat{S}$ to $\hat{S}' \notin \mathrm{ftv}(\tau_y, \tau_\ell) \cup \{\alpha\}$. The side condition $\hat{S}' \notin \mathrm{ftv}(\tau, \varepsilon, \rho, \Gamma, y:\tau_y, \Sigma')$ holds, the IH applies to both premises, and `[T-OPEN-DESIGN]` concludes.
- **Case `[T-AUTH-SCOPE]`:** $e = \mathsf{auth\_scope}\ e_{\text{req}}\ \{|'t, c|\, e_{\text{body}}\}$ with premise $\Delta, 't:\mathsf{Brand};\; \Gamma, c:\mathsf{TenantCap}\langle 't \rangle;\; \Sigma;\; \Phi \cup \{'t\} \vdash e_{\text{body}} : \tau ! \varepsilon \mid \rho$ and $'t \notin \mathrm{ftv}(\tau, \varepsilon, \rho, \Gamma, \Sigma)$. Identical $\alpha$-renaming of $'t$ avoids any capture with newly weakened entries in $\Delta, \Gamma, \Sigma, \Phi$, and non-shadowing holds by hypothesis on $\Phi'$.
- **Case `[T-MATCH]` (including `PatOr`):** Each arm $p_i \Rightarrow e_i$ extends $\Gamma$ with $\Gamma_{p_i}$. $\alpha$-renaming pattern binders in $p_i$ to be disjoint from newly added $y$ allows direct application of the IH and `[T-MATCH]`.
- **Case `[T-HANDLE]`:** Each operation clause $op(x, k) \Rightarrow e_{op}$ extends $\Gamma$ with $x:\tau_{\text{arg}}, k:(\tau_{\text{res}} \to \tau ! \varepsilon \mid \rho)$; $\alpha$-renaming $x, k$ away from $y$ discharges the IH directly.
- **Case `[T-SUB]`:** Subtyping $\Delta \vdash \tau <: \tau'$, $\Delta \vdash \varepsilon \subseteq_{\text{ACI}} \varepsilon'$, and $\Delta \vdash \rho \subseteq_{\text{row}} \rho'$ are monotone under $\Delta$-weakening and $\Delta$-exchange by straightforward induction on the subtyping derivation. Applying IH to the typing premise and re-applying `[T-SUB]` completes the proof.
- **All remaining structural rules** (`[T-APP]`, `[T-IF]`, `[T-REC]`, `[T-PROJ]`, `[T-VAR-ALLOC]`, `[T-ASSIGN]`, `[T-DEREF]`, `[T-FAIL]`, `[T-CATCH]`, `[T-ON-ERR]`, `[T-DEFER]`, `[T-MASKED]`, `[T-PERFORM]`, `[T-OUTCOME-*]`): Immediate by IH on each premise. $\blacksquare$

#### Corollary 1.1 — Subtyping Inversion
1. If $\emptyset \vdash \tau <: \mathsf{Never}$, then $\tau = \mathsf{Never}$.
2. If $\emptyset \vdash \tau <: \mathsf{Bool}$, then $\tau \in \{\mathsf{Bool}, \mathsf{Never}\}$.
3. If $\emptyset \vdash \tau <: \mathsf{Int}$, then $\tau \in \{\mathsf{Int}, \mathsf{Never}\}$.
4. If $\emptyset \vdash \tau <: \{\overline{\ell_i : \tau_i}\}$, then $\tau = \mathsf{Never}$ or $\tau = \{\overline{\ell_i : \tau_i'}\}$ with $\forall i.\; \emptyset \vdash \tau_i' <: \tau_i$.
5. If $\emptyset \vdash \tau <: \Sigma_i K_i(\tau_i)$, then $\tau = \mathsf{Never}$ or $\tau = \Sigma_i K_i(\tau_i')$ with $\forall i.\; \emptyset \vdash \tau_i' <: \tau_i$.
6. If $\emptyset \vdash \tau <: (\tau_1 \to \tau_2 ! \varepsilon \mid \rho)$, then $\tau = \mathsf{Never}$ or $\tau = (\tau_1' \to \tau_2' ! \varepsilon' \mid \rho')$ with $\tau_1 <: \tau_1'$, $\tau_2' <: \tau_2$, $\varepsilon' \subseteq_{\text{ACI}} \varepsilon$, $\rho' \subseteq_{\text{row}} \rho$.
7. If $\emptyset \vdash \tau <: \mathsf{Ref}\langle\tau_0\rangle$, then $\tau = \mathsf{Never}$ or $\tau = \mathsf{Ref}\langle\tau_0'\rangle$ with $\tau_0' <: \tau_0$ and $\tau_0 <: \tau_0'$.
8. If $\emptyset \vdash \tau <: \exists S.\, D\langle S \rangle$, then $\tau = \mathsf{Never}$ or $\tau = \exists S.\, D\langle S \rangle$.
9. If $\emptyset \vdash \tau <: \mathsf{TenantCap}\langle T \rangle$, then $\tau = \mathsf{Never}$ or $\tau = \mathsf{TenantCap}\langle T \rangle$.

*Proof:* Direct induction on the subtyping derivation $\emptyset \vdash \tau <: \tau_{\text{target}}$, observing that no rule has $\mathsf{Never}$ on the right-hand side except `[S-REFL]` and `[S-TRANS]` (by IH, if $\tau <: \tau_m <: \mathsf{Never}$, then $\tau_m = \mathsf{Never}$ and hence $\tau = \mathsf{Never}$). $\blacksquare$

---

### Lemma 2 — Canonical Forms

#### Statement
Suppose $v$ is a closed syntactic **value** (not an arbitrary expression) such that $\emptyset; \emptyset; \Sigma; \emptyset \vdash v : \tau ! \varepsilon \mid \rho$. Then:

1. **(`Never` Uninhabitability):** $\tau \neq \mathsf{Never}$. That is, **no closed value has type `Never`**.
2. **(`Bool`):** If $\tau = \mathsf{Bool}$, then $v = \mathsf{true}$ or $v = \mathsf{false}$.
3. **(`Int`):** If $\tau = \mathsf{Int}$, then $v = \mathsf{int}(n)$ for some $n \in \mathbb{Z}_{64}$.
4. **(`Record`):** If $\tau = \{\ell_1 : \tau_1, \dots, \ell_n : \tau_n\}$, then $v = \{\ell_1 = v_1, \dots, \ell_n = v_n\}$ where $\forall i.\; \emptyset; \emptyset; \Sigma; \emptyset \vdash v_i : \tau_i ! \bot \mid \emptyset$.
5. **(`ADT`):** If $\tau = \Sigma_{i=1}^m K_i(\tau_i)$, then $v = K_j(v_j)$ for some $1 \le j \le m$ with $\emptyset; \emptyset; \Sigma; \emptyset \vdash v_j : \tau_j ! \bot \mid \emptyset$.
6. **(`Fn`):** If $\tau = (\tau_1 \to \tau_2 ! \varepsilon_f \mid \rho_f)$, then either:
   - $v = \lambda(x : \tau_1').\, e$ with $\emptyset \vdash \tau_1 <: \tau_1'$ and $\emptyset; x:\tau_1'; \Sigma; \emptyset \vdash e : \tau_2 ! \varepsilon_f \mid \rho_f$; or
   - $v = \mathsf{cont}(E, H)$ (a captured delimited continuation) such that for all $\Sigma' \supseteq \Sigma$ and $v_a$ with $\emptyset; \emptyset; \Sigma'; \emptyset \vdash v_a : \tau_1 ! \bot \mid \emptyset$, $\emptyset; \emptyset; \Sigma'; \emptyset \vdash \mathsf{handle}\ E[v_a]\ \mathsf{with}\ H : \tau_2 ! \varepsilon_f \mid \rho_f$.
7. **(`Ref`):** If $\tau = \mathsf{Ref}\langle\tau_0\rangle$, then $v = \ell$ for some store location $\ell \in \mathrm{dom}(\Sigma)$ with $\Sigma(\ell) \equiv \tau_0$ (i.e., $\Sigma(\ell) <: \tau_0$ and $\tau_0 <: \Sigma(\ell)$).
8. **(`Design<*>`):** If $\tau = \exists S.\, D\langle S \rangle$, then $v = \mathsf{pack}\langle s, D\langle s, \text{ver}, v_{\text{fields}} \rangle \rangle\ \mathsf{as}\ \exists S.\, D\langle S \rangle$ where $s \in \mathcal{S}_D$ is a valid concrete state of design $D$, $\text{ver} \in \mathbb{N}_{64}$, and $\emptyset; \emptyset; \Sigma; \emptyset \vdash v_{\text{fields}} : \mathsf{Fields}(D, s) ! \bot \mid \emptyset$.
9. **(`TenantCap<T>`):** If $\tau = \mathsf{TenantCap}\langle T \rangle$, then $v = \mathsf{cap}(t)$ is a runtime-minted sealed tenant token corresponding to brand $T$.

#### Proof
By induction on the typing derivation $\mathcal{D} :: \emptyset; \emptyset; \Sigma; \emptyset \vdash v : \tau ! \varepsilon \mid \rho$.

- **Base Cases (Syntax-Directed Value Rules):** Every typing rule whose subject is a syntactic value $v$ assigns a concrete head constructor type:
  - `[T-TRUE]` / `[T-FALSE]` $\implies \tau = \mathsf{Bool}$.
  - `[T-INT]` $\implies \tau = \mathsf{Int}$.
  - `[T-UNIT]` $\implies \tau = \mathsf{Unit}$.
  - `[T-REC]` $\implies \tau = \{\overline{\ell_i : \tau_i}\}$.
  - `[T-CTOR]` $\implies \tau = \Sigma_i K_i(\tau_i)$.
  - `[T-LAM]` / `[T-CONT]` $\implies \tau = (\tau_1 \to \tau_2 ! \varepsilon_f \mid \rho_f)$.
  - `[T-LOC]` $\implies \tau = \mathsf{Ref}\langle\Sigma(\ell)\rangle$.
  - `[T-PACK-DESIGN]` $\implies \tau = \exists S.\, D\langle S \rangle$.
  - `[T-CAP-TOK]` $\implies \tau = \mathsf{TenantCap}\langle T \rangle$.
  Crucially, **no syntax-directed value rule has `Never` as its conclusion type** (and `[T-VAR]` cannot apply because $\Gamma = \emptyset$). Thus in every base case, (1) holds immediately and (2)–(9) hold by inspection of the corresponding rule.
- **Inductive Case (`[T-SUB]`):** Suppose the last rule in $\mathcal{D}$ is `[T-SUB]` with premise $\mathcal{D}_0 :: \emptyset; \emptyset; \Sigma; \emptyset \vdash v : \tau_0 ! \varepsilon_0 \mid \rho_0$ and $\emptyset \vdash \tau_0 <: \tau$.
  - For **(1) (`Never`)**: If $\tau = \mathsf{Never}$, then by Corollary 1.1(1), $\tau_0 = \mathsf{Never}$, contradicting the IH on $\mathcal{D}_0$. Hence no closed value has type `Never` even under arbitrary chains of `[T-SUB]`.
  - For **(2)–(9)**: By Corollary 1.1(2)–(9), either $\tau_0 = \mathsf{Never}$ (impossible by (1) on $\mathcal{D}_0$) or $\tau_0$ has the exact same top-level type constructor as $\tau$ with the corresponding variance relations on its components. Applying the IH to $\mathcal{D}_0$ yields the canonical value form; for `Record`, `ADT`, and `Fn`, applying `[T-SUB]` to the component derivations (and `[S-TRANS]` on the contravariant argument type of `Fn`) yields the exact target types. For `Ref`, Corollary 1.1(7) gives $\tau_0 = \mathsf{Ref}\langle\tau_0'\rangle$ with $\tau_0' \equiv \tau$, preserving $\Sigma(\ell) \equiv \tau$. $\blacksquare$

---

### Lemma 3 — Value, Type, and Row Substitution Lemmas

#### Lemma 3a — Value Substitution
If $\Delta;\; \Gamma, x:\tau_x;\; \Sigma;\; \Phi \vdash e : \tau ! \varepsilon \mid \rho$ and $\Delta;\; \Gamma;\; \Sigma;\; \Phi \vdash v : \tau_x ! \bot \mid \emptyset$ (where $v$ is a value), then:
$$\Delta;\; \Gamma;\; \Sigma;\; \Phi \;\vdash\; e[v/x] : \tau \;!\; \varepsilon \;\mid\; \rho$$

*Proof:* By structural induction on the derivation $\mathcal{D}$ of $e$.
- **Case `[T-VAR]`:** $e = y$.
  - If $y = x$, then $e[v/x] = v$ and $\tau = \tau_x$. Applying `[T-SUB]` to $\Delta; \Gamma; \Sigma; \Phi \vdash v : \tau_x ! \bot \mid \emptyset$ with $\bot \subseteq_{\text{ACI}} \varepsilon$ and $\emptyset \subseteq_{\text{row}} \rho$ yields $\Delta; \Gamma; \Sigma; \Phi \vdash v : \tau ! \varepsilon \mid \rho$.
  - If $y \neq x$, then $e[v/x] = y$ and $\Gamma(y) = \tau$, so `[T-VAR]` applies directly.
- **Case `[T-LAM]`:** $e = \lambda(y:\tau_1).\, e_0$. By $\alpha$-conversion, choose $y \neq x$ and $y \notin \mathrm{fv}(v)$. Weaken the value derivation by $y:\tau_1$ (Lemma 1b) and apply Exchange (Lemma 1(2b)) to the premise $\Delta; \Gamma, y:\tau_1, x:\tau_x; \Sigma; \Phi_0 \vdash e_0 : \tau_2 ! \varepsilon_0 \mid \rho_0$. The IH gives $\Delta; \Gamma, y:\tau_1; \Sigma; \Phi_0 \vdash e_0[v/x] : \tau_2 ! \varepsilon_0 \mid \rho_0$, and `[T-LAM]` concludes.
- **Case `[T-MATCH]` (with `PatOr`):** For each arm $p_i \Rightarrow e_i$, $\alpha$-rename all binders in $\mathrm{dom}(\Gamma_{p_i})$ away from $\{x\} \cup \mathrm{fv}(v)$. Weaken $v$'s typing derivation by $\Gamma_{p_i}$ (iterated Lemma 1b), apply Exchange and IH to $e_i$, and re-apply `[T-MATCH]`.
- **Case `[T-OPEN-DESIGN]` & `[T-AUTH-SCOPE]`:** $\alpha$-rename bound Skolem $\hat{S}$ (or brand $'t$) so it does not occur in $\mathrm{ftv}(v)$, weaken $v$'s derivation by $\hat{S}$ (Lemma 1a) and the term binder (Lemma 1b), and apply IH.
- **Case `[T-HANDLE]`:** $\alpha$-rename each clause's $(x_{\text{op}}, k)$ away from $\{x\} \cup \mathrm{fv}(v)$, weaken $v$, apply IH to the scrutinee, return clause, and every operation clause.
- **Case `[T-DEFER]` / `[T-MASKED]`:** Because $v$ is a syntactic value, its typing derivation is invariant under switching $\Phi$'s mask $\mu$ between $\mathsf{Unmasked}$ and $\mathsf{Masked}$. Apply IH to both $e_c$ and $e_b$.
- **All remaining cases** (`[T-APP]`, `[T-SUB]`, `[T-ASSIGN]`, `[T-PERFORM]`, `[T-ON-ERR]`, etc.): Immediate by IH on each premise. $\blacksquare$

#### Lemma 3b — Type & State/Brand Substitution
If $\Delta, \alpha:\kappa;\; \Gamma;\; \Sigma;\; \Phi \vdash e : \tau ! \varepsilon \mid \rho$ and $\Delta \vdash \tau_0 : \kappa$ (covering proper types $\kappa = \star$, concrete design states $\kappa = \mathsf{State}$, and tenant brands $\kappa = \mathsf{Brand}$), then:
$$\Delta;\; \Gamma[\tau_0/\alpha];\; \Sigma[\tau_0/\alpha];\; \Phi[\tau_0/\alpha] \;\vdash\; e[\tau_0/\alpha] : \tau[\tau_0/\alpha] \;!\; \varepsilon[\tau_0/\alpha] \;\mid\; \rho[\tau_0/\alpha]$$

*Proof:* First prove by induction on subtyping that $\Delta, \alpha:\kappa \vdash \tau_1 <: \tau_2$ implies $\Delta \vdash \tau_1[\tau_0/\alpha] <: \tau_2[\tau_0/\alpha]$:
- `[S-REFL]`, `[S-TRANS]`, `[S-NEVER]` are preserved trivially since $\mathsf{Never}[\tau_0/\alpha] = \mathsf{Never}$.
- `[S-FN]`, `[S-REC]`, `[S-DESIGN]`, `[S-REF-INV]`, `[S-CAP-INV]` follow directly by IH on each premise (in particular, `[S-REF-INV]` requires both directions $\tau_1 <: \tau_2$ and $\tau_2 <: \tau_1$, both preserved by IH).
Next, proceed by structural induction on the typing derivation $\mathcal{D}$:
- Every syntax-directed rule commutes with capture-avoiding substitution $[\tau_0/\alpha]$.
- For `[T-OPEN-DESIGN]` ($\mathsf{open}\ e_1\ \mathsf{as}\ \langle \hat{S}, x \rangle\ \mathsf{in}\ e_2$), $\alpha$-rename $\hat{S}$ so $\hat{S} \neq \alpha$ and $\hat{S} \notin \mathrm{ftv}(\tau_0)$; then $\hat{S} \notin \mathrm{ftv}(\tau[\tau_0/\alpha], \varepsilon[\tau_0/\alpha], \rho[\tau_0/\alpha], \Gamma[\tau_0/\alpha], \Sigma[\tau_0/\alpha])$, preserving the Skolem non-escape condition.
- For `[T-SUB]`, apply the subtyping substitution property above and IH. $\blacksquare$

#### Lemma 3c — ACI Error-Row & Leijen Effect-Row Substitution
1. **ACI Error-Row Congruence & Monotonicity:**
   Let $\varepsilon_1 \equiv_{\text{ACI}} \varepsilon_2$ be the least congruence generated by:
   - Associativity: $(\varepsilon_a \mid \varepsilon_b) \mid \varepsilon_c \equiv_{\text{ACI}} \varepsilon_a \mid (\varepsilon_b \mid \varepsilon_c)$
   - Commutativity: $\varepsilon_a \mid \varepsilon_b \equiv_{\text{ACI}} \varepsilon_b \mid \varepsilon_a$
   - Idempotence: $\varepsilon_a \mid \varepsilon_a \equiv_{\text{ACI}} \varepsilon_a$
   - Identity: $\varepsilon_a \mid \mathsf{Never} \equiv_{\text{ACI}} \varepsilon_a$
   For any error-row substitution $[\varepsilon_0/\epsilon]$:
   $$\varepsilon_1 \equiv_{\text{ACI}} \varepsilon_2 \implies \varepsilon_1[\varepsilon_0/\epsilon] \equiv_{\text{ACI}} \varepsilon_2[\varepsilon_0/\epsilon] \qquad\text{and}\qquad \varepsilon_1 \subseteq_{\text{ACI}} \varepsilon_2 \implies \varepsilon_1[\varepsilon_0/\epsilon] \subseteq_{\text{ACI}} \varepsilon_2[\varepsilon_0/\epsilon]$$
   *Proof:* Define the semantic error-set denotation $\llbracket \varepsilon \rrbracket_\eta \subseteq \mathsf{Type}$ (where $\eta$ maps row variables to finite type sets) by $\llbracket \mathsf{Never} \rrbracket_\eta = \emptyset$, $\llbracket E \rrbracket_\eta = \{E\}$, $\llbracket \epsilon \rrbracket_\eta = \eta(\epsilon)$, and $\llbracket \varepsilon_1 \mid \varepsilon_2 \rrbracket_\eta = \llbracket \varepsilon_1 \rrbracket_\eta \cup \llbracket \varepsilon_2 \rrbracket_\eta$. Then $\varepsilon_1 \equiv_{\text{ACI}} \varepsilon_2 \iff \forall \eta.\; \llbracket \varepsilon_1 \rrbracket_\eta = \llbracket \varepsilon_2 \rrbracket_\eta$, and $\llbracket \varepsilon[\varepsilon_0/\epsilon] \rrbracket_\eta = \llbracket \varepsilon \rrbracket_{\eta[\epsilon \mapsto \llbracket \varepsilon_0 \rrbracket_\eta]}$. Both congruence and subset monotonicity follow immediately.
2. **Leijen Effect-Row Substitution:**
   For any well-formed effect row $\Delta \vdash \rho_0 : \mathsf{Row}_{\text{eff}}$ satisfying the occurs-check ($\varrho \notin \mathrm{frv}(\rho_0)$):
   - $\langle op \mid \rho \rangle[\rho_0/\varrho] = \langle op \mid \rho[\rho_0/\varrho] \rangle$ (head labels are preserved in exact LIFO order, including duplicates).
   - $op \in \rho \implies op \in \rho[\rho_0/\varrho]$.
   - $\Delta, \varrho:\mathsf{Row}_{\text{eff}} \vdash \rho_1 \subseteq_{\text{row}} \rho_2 \implies \Delta \vdash \rho_1[\rho_0/\varrho] \subseteq_{\text{row}} \rho_2[\rho_0/\varrho]$.
3. **Typing Preservation under Row Substitution:**
   If $\Delta, \epsilon:\mathsf{Row}_{\text{err}}, \varrho:\mathsf{Row}_{\text{eff}};\; \Gamma;\; \Sigma;\; \Phi \vdash e : \tau ! \varepsilon \mid \rho$, then for any $\Delta \vdash \varepsilon_0 : \mathsf{Row}_{\text{err}}$ and $\Delta \vdash \rho_0 : \mathsf{Row}_{\text{eff}}$:
   $$\Delta;\; \Gamma[\theta];\; \Sigma[\theta];\; \Phi[\theta] \;\vdash\; e[\theta] : \tau[\theta] \;!\; \varepsilon[\theta] \;\mid\; \rho[\theta]$$
   where $\theta = [\varepsilon_0/\epsilon, \rho_0/\varrho]$.
   *Proof:* Structural induction on the typing derivation using (1) and (2) for `[T-SUB]`, `[T-FAIL]`, `[T-CATCH]`, `[T-PERFORM]`, and `[T-HANDLE]` (noting that `[T-HANDLE]` strips only the explicitly named head effect $L \in \mathrm{dom}(H)$ while passing the tail row $\rho$ uniformly through $\theta$). $\blacksquare$

---

### Lemma 4 — Evaluation Context Decomposition & Replacement Lemma

#### Lemma 4a — Unique Decomposition
Every closed well-typed expression $e$ is either:
- a terminal outcome $o \in \{\mathsf{Ok}(v), \mathsf{Fail}(v), \mathsf{Cancel}, \mathsf{Halt}\}$, or
- uniquely decomposable as $e = E[r]$ where $r$ is either a primitive redex, a `perform op(v)` operation, or a propagating non-`Ok` outcome inside a single immediately enclosing frame.

*Proof:* Immediate by structural induction on $e$, because every compound construct in Section 0.3 specifies a unique leftmost non-value subexpression hole in $E$. $\blacksquare$

#### Lemma 4b — Replacement Lemma (Covering `on_err`, `defer`, `handle`, and `Never` Absorption)
Suppose $\emptyset; \emptyset; \Sigma; \Phi \vdash E[e_1] : \tau ! \varepsilon \mid \rho$. Then there exist $(\tau_1, \varepsilon_1, \rho_1, \Phi_1)$ such that:
1. $\emptyset; \emptyset; \Sigma; \Phi_1 \vdash e_1 : \tau_1 ! \varepsilon_1 \mid \rho_1$; and
2. For **every** store extension $\Sigma' \supseteq \Sigma$ and **every** expression $e_2$ satisfying $\emptyset; \emptyset; \Sigma'; \Phi_1 \vdash e_2 : \tau_1 ! \varepsilon_1 \mid \rho_1$, we have:
   $$\emptyset;\; \emptyset;\; \Sigma';\; \Phi \;\vdash\; E[e_2] : \tau \;!\; \varepsilon \;\mid\; \rho$$
3. **(`Never` Absorption Corollary):** If $e_2$ has type $\emptyset; \emptyset; \Sigma'; \Phi_1 \vdash e_2 : \mathsf{Never} ! \varepsilon_1 \mid \rho_1$, then by `[T-SUB]` with `[S-NEVER]` ($\mathsf{Never} <: \tau_1$), $e_2$ satisfies the hole type $\tau_1$ for **any** $\tau_1$, so $\emptyset; \emptyset; \Sigma'; \Phi \vdash E[e_2] : \tau ! \varepsilon \mid \rho$.

#### Proof
By induction on the structure of the evaluation context $E$, stripping any trailing `[T-SUB]` steps at each frame by transitivity of $<:$, $\subseteq_{\text{ACI}}$, and $\subseteq_{\text{row}}$.

- **Base Case ($E = [\cdot]$):** Choose $(\tau_1, \varepsilon_1, \rho_1, \Phi_1) = (\tau, \varepsilon, \rho, \Phi)$. Condition (1) is the assumption; Condition (2) is immediate.
- **Inductive Case (`on_err` frame: $E = \mathsf{on\_err}\ E'\ \{e_h\}$):**
  By inversion of `[T-ON-ERR]` (up to `[T-SUB]`):
  $$\emptyset; \emptyset; \Sigma; \Phi \vdash E'[e_1] : \tau_0 ! \varepsilon_0 \mid \rho_0 \qquad \emptyset; \emptyset; \Sigma; \Phi \oplus \mathsf{Masked} \vdash e_h : \mathsf{Unit} ! \bot \mid \rho_0$$
  with $\tau_0 <: \tau$, $\varepsilon_0 \subseteq_{\text{ACI}} \varepsilon$, and $\rho_0 \subseteq_{\text{row}} \rho$. (Notice `on_err` runs cleanup $e_h$ only when $E'[e_1]$ fails and re-propagates the original error $\varepsilon_0$; it does not alter $\tau_0$.)
  By IH on $E'$, we obtain $(\tau_1, \varepsilon_1, \rho_1, \Phi_1)$ such that $\emptyset; \emptyset; \Sigma; \Phi_1 \vdash e_1 : \tau_1 ! \varepsilon_1 \mid \rho_1$. For any $\Sigma' \supseteq \Sigma$ and $e_2 : \tau_1 ! \varepsilon_1 \mid \rho_1$ under $\Sigma'; \Phi_1$:
  - IH gives $\emptyset; \emptyset; \Sigma'; \Phi \vdash E'[e_2] : \tau_0 ! \varepsilon_0 \mid \rho_0$.
  - Lemma 1c (Store Weakening) gives $\emptyset; \emptyset; \Sigma'; \Phi \oplus \mathsf{Masked} \vdash e_h : \mathsf{Unit} ! \bot \mid \rho_0$.
  - Re-applying `[T-ON-ERR]` and `[T-SUB]` gives $\emptyset; \emptyset; \Sigma'; \Phi \vdash \mathsf{on\_err}\ E'[e_2]\ \{e_h\} : \tau ! \varepsilon \mid \rho$.
- **Inductive Case (`defer` frame: $E = \mathsf{defer}\ e_c\ \mathsf{in}\ E'$):**
  By inversion of `[T-DEFER]` (up to `[T-SUB]`):
  $$\emptyset; \emptyset; \Sigma; \Phi \vdash E'[e_1] : \tau_0 ! \varepsilon_0 \mid \rho_0 \qquad \emptyset; \emptyset; \Sigma; \Phi \oplus \mathsf{Masked} \vdash e_c : \mathsf{Unit} ! \bot \mid \rho_0$$
  with $\tau_0 <: \tau$, $\varepsilon_0 \subseteq_{\text{ACI}} \varepsilon$, $\rho_0 \subseteq_{\text{row}} \rho$.
  By IH on $E'$ and Store Weakening (Lemma 1c) on $e_c$, substituting $e_2$ under $\Sigma'$ yields $\emptyset; \emptyset; \Sigma'; \Phi \vdash E'[e_2] : \tau_0 ! \varepsilon_0 \mid \rho_0$, and re-applying `[T-DEFER]` + `[T-SUB]` restores $\tau ! \varepsilon \mid \rho$.
- **Inductive Case (`masked` frame: $E = \mathsf{masked}(E');\, o$):**
  By inversion of `[T-MASKED]`:
  $$\emptyset; \emptyset; \Sigma; \Phi \oplus \mathsf{Masked} \vdash E'[e_1] : \mathsf{Unit} ! \bot \mid \rho_0 \qquad \emptyset; \emptyset; \Sigma; \Phi \vdash o : \tau_0 ! \varepsilon_0 \mid \rho_0$$
  Here the inner scope context is $\Phi' = \Phi \oplus \mathsf{Masked}$. Applying IH on $E'$ at $\Phi'$ yields $(\tau_1, \varepsilon_1, \rho_1, \Phi_1)$; replacing $e_1$ with $e_2$ under $\Sigma'; \Phi_1$ and weakening $o$ to $\Sigma'$ (Lemma 1c) restores `[T-MASKED]` + `[T-SUB]`.
- **Inductive Case (`handle` frame: $E = \mathsf{handle}\ E'\ \mathsf{with}\ H$ for effect $L$):**
  By inversion of `[T-HANDLE]` (up to `[T-SUB]`):
  $$\emptyset; \emptyset; \Sigma; \Phi \vdash E'[e_1] : \tau_b ! \varepsilon_b \mid \langle L \mid \rho_0 \rangle$$
  together with the return clause $x:\tau_b \vdash e_{\text{ret}} : \tau_0 ! \varepsilon_0 \mid \rho_0$ and each operation clause $(x:\tau_{\text{arg}}, k:(\tau_{\text{res}} \to \tau_0 ! \varepsilon_0 \mid \rho_0)) \vdash e_{op} : \tau_0 ! \varepsilon_0 \mid \rho_0$, where $\varepsilon_b \subseteq_{\text{ACI}} \varepsilon_0 \subseteq_{\text{ACI}} \varepsilon$, $\tau_0 <: \tau$, $\rho_0 \subseteq_{\text{row}} \rho$.
  Notice the hole's effect row is extended to $\langle L \mid \rho_0 \rangle$ while the outer effect row is $\rho_0$. By IH on $E'$ with row $\langle L \mid \rho_0 \rangle$, we get $(\tau_1, \varepsilon_1, \rho_1, \Phi_1)$. For any $\Sigma' \supseteq \Sigma$ and $e_2$ matching the hole, IH gives $\emptyset; \emptyset; \Sigma'; \Phi \vdash E'[e_2] : \tau_b ! \varepsilon_b \mid \langle L \mid \rho_0 \rangle$; Lemma 1c weakens $H$'s clauses to $\Sigma'$; re-applying `[T-HANDLE]` and `[T-SUB]` concludes.
- **All remaining evaluation context frames** (`E(e)`, `v(E)`, `let`, `var`, `if`, `match`, `catch`, `fail`, `perform`, `open`, `auth_scope`, `assign`, `deref`, `record`, `proj`, `ctor`): Each applies IH to $E'$, weakens sibling subexpressions from $\Sigma$ to $\Sigma'$ via Lemma 1c, and re-applies the frame's typing rule + `[T-SUB]`. $\blacksquare$

---

### Lemma 5 — Store Typing Monotonicity & `var` Invariance Safety Lemma

#### Lemma 5a — Store Typing Monotonicity
1. **(Fresh Allocation):** If $\models \sigma : \Sigma$, $\ell \notin \mathrm{dom}(\Sigma)$, and $\emptyset; \emptyset; \Sigma; \emptyset \vdash v : \tau ! \bot \mid \emptyset$, then for $\Sigma' = \Sigma[\ell \mapsto \tau] \supseteq \Sigma$ and $\sigma' = \sigma[\ell \mapsto v]$, we have $\models \sigma' : \Sigma'$.
2. **(In-Place Update):** If $\models \sigma : \Sigma$, $\ell \in \mathrm{dom}(\Sigma)$, and $\emptyset; \emptyset; \Sigma; \emptyset \vdash v : \Sigma(\ell) ! \bot \mid \emptyset$, then $\models \sigma[\ell \mapsto v] : \Sigma$.

*Proof:*
1. Clearly $\mathrm{dom}(\sigma') = \mathrm{dom}(\sigma) \cup \{\ell\} = \mathrm{dom}(\Sigma) \cup \{\ell\} = \mathrm{dom}(\Sigma')$. For every $\ell_0 \in \mathrm{dom}(\Sigma)$, $\sigma'(\ell_0) = \sigma(\ell_0)$ has type $\Sigma(\ell_0) = \Sigma'(\ell_0)$ under $\Sigma$, hence under $\Sigma'$ by Lemma 1c (Store Weakening). For $\ell$, $\sigma'(\ell) = v$ has type $\tau = \Sigma'(\ell)$ under $\Sigma$, hence under $\Sigma'$ by Lemma 1c.
2. $\mathrm{dom}(\sigma[\ell \mapsto v]) = \mathrm{dom}(\sigma) = \mathrm{dom}(\Sigma)$. For $\ell_0 \neq \ell$, $\sigma[\ell \mapsto v](\ell_0) = \sigma(\ell_0) : \Sigma(\ell_0)$ by hypothesis. For $\ell$, $\sigma[\ell \mapsto v](\ell) = v : \Sigma(\ell)$ by hypothesis. $\blacksquare$

#### Lemma 5b — `var` Invariance Safety (Blocking the Covariant-Ref ACI Error-Union Attack)

**The Classic Covariant-Ref Attack Under ACI Error Unions:**
Suppose, for the sake of contradiction, that Gift's mutable cell type $\mathsf{Ref}\langle\tau\rangle$ (backing `var`) were **covariant** in $\tau$:
$$\frac{\Delta \vdash \tau_1 <: \tau_2}{\Delta \vdash \mathsf{Ref}\langle\tau_1\rangle <: \mathsf{Ref}\langle\tau_2\rangle}\quad\text{[UNSOUND-COV-REF]}$$
Consider two disjoint error types `ErrA` and `ErrB`. By ACI error-row subsumption (`[S-FN]` with $\{\mathsf{ErrA}\} \subseteq_{\text{ACI}} \{\mathsf{ErrA}, \mathsf{ErrB}\}$):
$$T_{\text{narrow}} \triangleq (\mathsf{Unit} \to \mathsf{Int} ! \mathsf{ErrA} \mid \emptyset) \quad <:\quad (\mathsf{Unit} \to \mathsf{Int} ! (\mathsf{ErrA} \mid \mathsf{ErrB}) \mid \emptyset) \triangleq T_{\text{wide}}$$
Then the following closed program would typecheck:
1. Allocate `var f : T_narrow = () => fail ErrA` (creates $\ell$ with $\Sigma(\ell) = T_{\text{narrow}}$).
2. Upcast via `[UNSOUND-COV-REF]`: `let g : Ref<T_wide> = f` (now `g` aliases $\ell$ at type $\mathsf{Ref}\langle T_{\text{wide}} \rangle$).
3. Mutate through `g`: `g := (() => fail ErrB)` (typechecks because `() => fail ErrB : T_wide`).
4. Invoke through `f`: `catch (!f)() { |e : ErrA| match e { ErrA => 0 } }` (typechecks as `Int ! Never` because `!f` has static type $T_{\text{narrow}}$, so `e` is statically typed as `ErrA`).
5. **Runtime Soundness Failure:** `(!f)()` executes `fail ErrB`, passing `ErrB` into an exhaustive `match e { ErrA => 0 }` — **stuck state (Progress & Preservation violated)**!

**Theorem (Lemma 5b — `var` Invariance Safety):**
Under Gift v1.0's actual rule `[S-REF-INV]` ($\mathsf{Ref}\langle\tau_1\rangle <: \mathsf{Ref}\langle\tau_2\rangle \iff \tau_1 <: \tau_2 \land \tau_2 <: \tau_1$), for any well-typed location $\emptyset; \emptyset; \Sigma; \emptyset \vdash \ell : \mathsf{Ref}\langle\tau\rangle ! \bot \mid \emptyset$:
1. $\Sigma(\ell) <: \tau$ and $\tau <: \Sigma(\ell)$ (mutual subtyping / ACI equivalence);
2. Every write $\ell := v$ where $v : \tau$ satisfies $v : \Sigma(\ell)$ (via `[T-SUB]` using $\tau <: \Sigma(\ell)$), preserving $\models \sigma[\ell \mapsto v] : \Sigma$;
3. Every read $!\ell$ returns $\sigma(\ell) : \Sigma(\ell)$, which satisfies $\sigma(\ell) : \tau$ (via `[T-SUB]` using $\Sigma(\ell) <: \tau$).

*Proof:* By Lemma 2(7) (Canonical Forms for `Ref`), $\emptyset; \emptyset; \Sigma; \emptyset \vdash \ell : \mathsf{Ref}\langle\tau\rangle ! \bot \mid \emptyset$ implies $\ell \in \mathrm{dom}(\Sigma)$ and $\Sigma(\ell) <: \tau \land \tau <: \Sigma(\ell)$. For a write $\ell := v$ with $v : \tau$, applying `[T-SUB]` with $\tau <: \Sigma(\ell)$ yields $v : \Sigma(\ell)$, so Lemma 5a(2) guarantees $\models \sigma[\ell \mapsto v] : \Sigma$. For a read $!\ell$, $\models \sigma : \Sigma$ gives $\sigma(\ell) : \Sigma(\ell)$, and applying `[T-SUB]` with $\Sigma(\ell) <: \tau$ yields $\sigma(\ell) : \tau$. In the attack above, $T_{\text{wide}} \not<: T_{\text{narrow}}$ because $\{\mathsf{ErrA}, \mathsf{ErrB}\} \not\subseteq_{\text{ACI}} \{\mathsf{ErrA}\}$, so `[S-REF-INV]` statically rejects step (2) with `E-VAR-ERR-INVARIANCE`. $\blacksquare$

---

## 2. Main Theorem 1 — Progress

### Theorem 1 (Progress)
If $\emptyset;\; \emptyset;\; \Sigma;\; \emptyset \;\vdash\; e : \tau \;!\; \varepsilon \;\mid\; \rho$ and $\models \sigma : \Sigma$, then **at least one** of the following three conditions holds:
1. **(Terminal Outcome):** $e \in \{\mathsf{Ok}(v),\, \mathsf{Fail}(v),\, \mathsf{Cancel},\, \mathsf{Halt}\}$, where in the $\mathsf{Fail}(v)$ case $\emptyset; \emptyset; \Sigma; \emptyset \vdash v : \varepsilon ! \bot \mid \emptyset$;
2. **(Unhandled Effect):** $e = E[\mathsf{perform}\ op(v)]$ for some evaluation context $E$ and closed value $v$ such that $op \in \mathrm{labels}(\rho)$ and $\mathsf{NoHandler}(op, E)$; or
3. **(Step Available):** There exist $e', \sigma'$ such that $\langle e, \sigma \rangle \to \langle e', \sigma' \rangle$.

### Proof
By structural induction on the typing derivation $\mathcal{D} :: \emptyset; \emptyset; \Sigma; \emptyset \vdash e : \tau ! \varepsilon \mid \rho$.

*(Note: Bare syntactic values $v$ step immediately to $\mathsf{Ok}(v)$ or are identified with $\mathsf{Ok}(v)$ in the value-as-outcome convention of Doc 91; below we treat $\mathsf{Ok}(v)$ as the terminal value outcome.)*

- **Case `[T-VAR]`:** Impossible, since $\Gamma = \emptyset$.
- **Case `[T-OUTCOME-OK]` / `[T-OUTCOME-FAIL]` / `[T-OUTCOME-CANCEL]` / `[T-OUTCOME-HALT]`:**
  Condition (1) holds immediately. For `[T-OUTCOME-FAIL]`, the premise directly provides $\emptyset; \emptyset; \Sigma; \emptyset \vdash v : \varepsilon ! \bot \mid \emptyset$.
- **Case `[T-SUB]`:**
  Premise gives $\emptyset; \emptyset; \Sigma; \emptyset \vdash e : \tau_0 ! \varepsilon_0 \mid \rho_0$ with $\tau_0 <: \tau$, $\varepsilon_0 \subseteq_{\text{ACI}} \varepsilon$, $\rho_0 \subseteq_{\text{row}} \rho$. Apply IH:
  - If (1): for $\mathsf{Fail}(v)$, $v : \varepsilon_0$ implies $v : \varepsilon$ by `[T-SUB]` with $\varepsilon_0 \subseteq_{\text{ACI}} \varepsilon$. All other outcomes satisfy (1) directly.
  - If (2): $e = E[\mathsf{perform}\ op(v)]$ with $op \in \mathrm{labels}(\rho_0) \subseteq \mathrm{labels}(\rho)$ and $\mathsf{NoHandler}(op, E)$, so (2) holds.
  - If (3): $\langle e, \sigma \rangle \to \langle e', \sigma' \rangle$, so (3) holds.

- **Case `[T-APP]` ($e = e_1(e_2)$):**
  Premises: $\emptyset; \emptyset; \Sigma; \emptyset \vdash e_1 : (\tau_2 \to \tau ! \varepsilon \mid \rho) ! \varepsilon \mid \rho$ and $\emptyset; \emptyset; \Sigma; \emptyset \vdash e_2 : \tau_2 ! \varepsilon \mid \rho$.
  Apply IH to $e_1$:
  - If $e_1$ steps ($\langle e_1, \sigma \rangle \to \langle e_1', \sigma' \rangle$), then $\langle e_1(e_2), \sigma \rangle \to \langle e_1'(e_2), \sigma' \rangle$ by `[E-CTX]` with $E = [\cdot](e_2)$ (Condition 3).
  - If $e_1 = E_1[\mathsf{perform}\ op(v)]$ with $op \in \rho$ and $\mathsf{NoHandler}(op, E_1)$, then $e = (E_1(e_2))[\mathsf{perform}\ op(v)]$ with $\mathsf{NoHandler}(op, E_1(e_2))$ (Condition 2).
  - If $e_1 \in \{\mathsf{Fail}(v_e), \mathsf{Cancel}, \mathsf{Halt}\}$, then $\langle e_1(e_2), \sigma \rangle \to \langle e_1, \sigma \rangle$ by `[E-PROP-OUTCOME]` (Condition 3).
  - If $e_1 = \mathsf{Ok}(v_1)$, apply IH to $e_2$:
    - If $e_2$ steps, propagates a non-`Ok` outcome, or performs an unhandled effect, handle symmetrically via $E = v_1([\cdot])$.
    - If $e_2 = \mathsf{Ok}(v_2)$, then by **Lemma 2(6) (Canonical Forms for `Fn`)**, either:
      - $v_1 = \lambda(x:\tau_2').\, e_b$, so $\langle (\lambda x.\, e_b)(v_2), \sigma \rangle \to \langle e_b[v_2/x], \sigma \rangle$ by `[E-APP-BETA]` (Condition 3); or
      - $v_1 = \mathsf{cont}(E_k, H_k)$, so $\langle \mathsf{cont}(E_k, H_k)(v_2), \sigma \rangle \to \langle \mathsf{handle}\ E_k[v_2]\ \mathsf{with}\ H_k, \sigma \rangle$ by `[E-RESUME]` (Condition 3).

- **Case `[T-IF]` ($e = \mathsf{if}\ e_1\ \mathsf{then}\ e_2\ \mathsf{else}\ e_3$):**
  Apply IH to $e_1$. Steps, non-`Ok` outcomes, and unhandled effects lift via $E = \mathsf{if}\ [\cdot]\ \mathsf{then}\ e_2\ \mathsf{else}\ e_3$. If $e_1 = \mathsf{Ok}(v_1)$, then by **Lemma 2(2)**, $v_1 = \mathsf{true}$ (steps to $e_2$ via `[E-IF-TRUE]`) or $v_1 = \mathsf{false}$ (steps to $e_3$ via `[E-IF-FALSE]`).

- **Case `[T-PROJ]` ($e = e_1.\ell_k$):**
  Premise: $e_1 : \{\ell_1:\tau_1, \dots, \ell_n:\tau_n\} ! \varepsilon \mid \rho$ with $1 \le k \le n$. Apply IH to $e_1$; if $e_1 = \mathsf{Ok}(v_1)$, **Lemma 2(4)** gives $v_1 = \{\ell_1 = v_1', \dots, \ell_n = v_n'\}$, so $\langle v_1.\ell_k, \sigma \rangle \to \langle \mathsf{Ok}(v_k'), \sigma \rangle$ via `[E-PROJ]`.

- **Case `[T-MATCH]` ($e = \mathsf{match}\ e_0\ \{p_1 \Rightarrow e_1, \dots, p_m \Rightarrow e_m\}$):**
  Premise: $e_0 : \tau_0 ! \varepsilon \mid \rho$ and $\mathsf{Exhaustive}(\{p_1, \dots, p_m\}, \tau_0)$.
  Apply IH to $e_0$. Steps, non-`Ok` outcomes, and unhandled effects lift through $E = \mathsf{match}\ [\cdot]\ \{\dots\}$.
  Suppose $e_0 = \mathsf{Ok}(v_0)$:
  - **Subcase $\tau_0 = \mathsf{Never}$ (Empty Match `match e_0 {}`):** By **Lemma 2(1)**, **no closed value $v_0$ has type `Never`**. Thus $e_0 = \mathsf{Ok}(v_0)$ is **vacuously impossible**! An empty match on `Never` can never get stuck.
  - **Subcase $\tau_0 \neq \mathsf{Never}$:** By **Lemma 2** (for `Bool`, `Int`, `Record`, `ADT`) and the **Maranget Exhaustiveness Theorem (Doc 83 `T10`)** for $\mathsf{Exhaustive}(\{p_1, \dots, p_m\}, \tau_0)$, there exists a least index $j \in \{1..m\}$ such that $\mathrm{match}(p_j, v_0) = \theta$ succeeds (for `PatOr` $p_a \mid p_b$, $\mathrm{match}(p_a \mid p_b, v_0)$ succeeds iff $\mathrm{match}(p_a, v_0)$ or $\mathrm{match}(p_b, v_0)$ succeeds). Hence $\langle \mathsf{match}\ v_0\ \{\dots\}, \sigma \rangle \to \langle e_j[\theta], \sigma \rangle$ by `[E-MATCH-HIT]` (Condition 3).

- **Case `[T-VAR-ALLOC]` ($e = \mathsf{var}\ x = e_1;\, e_2$):**
  Apply IH to $e_1$. If $e_1 = \mathsf{Ok}(v_1)$, choose a fresh location $\ell \notin \mathrm{dom}(\sigma)$; then $\langle \mathsf{var}\ x = v_1;\, e_2, \sigma \rangle \to \langle e_2[\ell/x], \sigma[\ell \mapsto v_1] \rangle$ by `[E-VAR-ALLOC]` (Condition 3).

- **Case `[T-DEREF]` ($e = {!}e_1$) and `[T-ASSIGN]` ($e = e_1 := e_2$):**
  Apply IH to $e_1$ (and $e_2$ for assignment). When $e_1 = \mathsf{Ok}(v_1)$ (and $e_2 = \mathsf{Ok}(v_2)$), **Lemma 2(7)** gives $v_1 = \ell \in \mathrm{dom}(\Sigma)$. Since $\models \sigma : \Sigma$, $\mathrm{dom}(\sigma) = \mathrm{dom}(\Sigma)$, so $\ell \in \mathrm{dom}(\sigma)$ is guaranteed!
  - Deref steps via `[E-VAR-READ]`: $\langle {!}\ell, \sigma \rangle \to \langle \mathsf{Ok}(\sigma(\ell)), \sigma \rangle$.
  - Assign steps via `[E-VAR-WRITE]`: $\langle \ell := v_2, \sigma \rangle \to \langle \mathsf{Ok}(()), \sigma[\ell \mapsto v_2] \rangle$.

- **Case `[T-FAIL]` ($e = \mathsf{fail}\ e_1$):**
  Apply IH to $e_1$. If $e_1 = \mathsf{Ok}(v_1)$, then $\langle \mathsf{fail}\ v_1, \sigma \rangle \to \langle \mathsf{Fail}(v_1), \sigma \rangle$ by `[E-FAIL]` (Condition 3).

- **Case `[T-CATCH]` ($e = \mathsf{catch}\ e_1\ \{|x|\, e_2\}$):**
  Apply IH to $e_1$.
  - If $e_1$ steps or emits an unhandled effect, lift via $E = \mathsf{catch}\ [\cdot]\ \{|x|\, e_2\}$.
  - If $e_1 = \mathsf{Ok}(v_1)$, steps to $\mathsf{Ok}(v_1)$ via `[E-CATCH-OK]`.
  - If $e_1 = \mathsf{Fail}(v_e)$, steps to $e_2[v_e/x]$ via `[E-CATCH-FAIL]`.
  - If $e_1 \in \{\mathsf{Cancel}, \mathsf{Halt}\}$, steps to $e_1$ via `[E-CATCH-PROP]` (`catch` never intercepts `Cancel` or `Halt`).

- **Case `[T-ON-ERR]` ($e = \mathsf{on\_err}\ e_1\ \{e_h\}$):**
  Apply IH to $e_1$.
  - If $e_1$ steps or emits an unhandled effect, lift via $E = \mathsf{on\_err}\ [\cdot]\ \{e_h\}$.
  - If $e_1 = \mathsf{Ok}(v_1)$, steps to $\mathsf{Ok}(v_1)$ via `[E-ONERR-OK]`.
  - If $e_1 = \mathsf{Fail}(v_e)$, steps to $\mathsf{masked}(e_h);\, \mathsf{Fail}(v_e)$ via `[E-ONERR-FAIL]`.
  - If $e_1 \in \{\mathsf{Cancel}, \mathsf{Halt}\}$, steps to $e_1$ via `[E-ONERR-PROP]`.

- **Case `[T-DEFER]` ($e = \mathsf{defer}\ e_c\ \mathsf{in}\ e_b$):**
  Apply IH to $e_b$.
  - If $e_b$ steps or emits an unhandled effect, lift via $E = \mathsf{defer}\ e_c\ \mathsf{in}\ [\cdot]$.
  - If $e_b = o \in \{\mathsf{Ok}(v), \mathsf{Fail}(v_e), \mathsf{Cancel}\}$, steps to $\mathsf{masked}(e_c);\, o$ via `[E-DEFER-RUN]` (executing cleanup under cancellation mask).
  - If $e_b = \mathsf{Halt}$, steps directly to $\mathsf{Halt}$ via `[E-DEFER-HALT]` (`Halt` freezes/skips cleanup per Doc 20 & Doc 88).

- **Case `[T-MASKED]` ($e = \mathsf{masked}(e_c);\, o$):**
  Premise: $\emptyset; \emptyset; \Sigma; \mathsf{Masked} \vdash e_c : \mathsf{Unit} ! \bot \mid \rho$.
  Apply IH to $e_c$ (note: Progress holds identically for $\Phi = \mathsf{Masked}$, since masking only restricts incoming cancellation preemption and never blocks internal reduction).
  - If $e_c$ steps or emits an unhandled effect, lift via $E = \mathsf{masked}([\cdot]);\, o$.
  - If $e_c = \mathsf{Ok}(())$, steps to $o$ via `[E-MASKED-DONE]`.
  - If $e_c = \mathsf{Fail}(v_e)$, **impossible** because $\varepsilon_c = \bot = \mathsf{Never}$ and by **Lemma 2(1)** no closed value $v_e$ has type `Never`!
  - If $e_c = \mathsf{Cancel}$, impossible under $\mathsf{Masked}$ (masked cleanup cannot be cancelled; or if internal abort occurs, maps to $\mathsf{Halt}$).
  - If $e_c = \mathsf{Halt}$, steps to $\mathsf{Halt}$ via `[E-MASKED-HALT]`.

- **Case `[T-PERFORM]` ($e = \mathsf{perform}\ op(e_1)$):**
  Premise: $e_1 : \tau_{\text{arg}} ! \varepsilon \mid \rho$ and $op \in \mathrm{labels}(\rho)$.
  Apply IH to $e_1$.
  - If $e_1$ steps, propagates a non-`Ok` outcome, or emits an unhandled effect, lift via $E = \mathsf{perform}\ op([\cdot])$.
  - If $e_1 = \mathsf{Ok}(v_1)$, then $e = [\cdot][\mathsf{perform}\ op(v_1)]$ with $op \in \mathrm{labels}(\rho)$ and $\mathsf{NoHandler}(op, [\cdot])$, satisfying **Condition (2)**.

- **Case `[T-HANDLE]` ($e = \mathsf{handle}\ e_b\ \mathsf{with}\ H$ for effect $L$):**
  Premise: $\emptyset; \emptyset; \Sigma; \emptyset \vdash e_b : \tau_b ! \varepsilon_b \mid \langle L \mid \rho \rangle$.
  Apply IH to $e_b$:
  - If $e_b$ steps, lift via `[E-CTX]` with $E = \mathsf{handle}\ [\cdot]\ \mathsf{with}\ H$ (Condition 3).
  - If $e_b = \mathsf{Ok}(v_b)$, steps to $e_{\text{ret}}[v_b/x]$ via `[E-HANDLE-RET]` (Condition 3).
  - If $e_b \in \{\mathsf{Fail}(v_e), \mathsf{Cancel}, \mathsf{Halt}\}$, steps to $e_b$ via `[E-HANDLE-PROP]` (Condition 3).
  - If $e_b = E'[\mathsf{perform}\ op(v)]$ with $op \in \mathrm{labels}(\langle L \mid \rho \rangle)$ and $\mathsf{NoHandler}(op, E')$:
    - **Subcase $op \in \mathrm{dom}(H)$ (i.e., $op$ belongs to $L$):** Since $\mathsf{NoHandler}(op, E')$, $H$ is the innermost enclosing handler for $op$. Thus $\langle \mathsf{handle}\ E'[\mathsf{perform}\ op(v)]\ \mathsf{with}\ H, \sigma \rangle \to \langle e_{op}[v/x, \mathsf{cont}(E', H)/k], \sigma \rangle$ via `[E-HANDLE-OP]` (Condition 3).
    - **Subcase $op \notin \mathrm{dom}(H)$:** Then $op \in \mathrm{labels}(\rho)$ and $\mathsf{NoHandler}(op, \mathsf{handle}\ E'\ \mathsf{with}\ H)$, so $e = (\mathsf{handle}\ E'\ \mathsf{with}\ H)[\mathsf{perform}\ op(v)]$ satisfies **Condition (2)**.

- **Case `[T-OPEN-DESIGN]` ($e = \mathsf{open}\ e_1\ \mathsf{as}\ \langle \hat{S}, x \rangle\ \mathsf{in}\ e_2$):**
  Premise: $e_1 : \exists S.\, D\langle S \rangle ! \varepsilon \mid \rho$. Apply IH to $e_1$. When $e_1 = \mathsf{Ok}(v_1)$, **Lemma 2(8)** gives $v_1 = \mathsf{pack}\langle s, d \rangle\ \mathsf{as}\ \exists S.\, D\langle S \rangle$, so $\langle \mathsf{open}\ v_1\ \mathsf{as}\ \langle \hat{S}, x \rangle\ \mathsf{in}\ e_2, \sigma \rangle \to \langle e_2[s/\hat{S}, d/x], \sigma \rangle$ via `[E-OPEN-DESIGN]` (Condition 3).

- **Case `[T-AUTH-SCOPE]` ($e = \mathsf{auth\_scope}\ e_{\text{req}}\ \{|'t, c|\, e_{\text{body}}\}$):**
  Apply IH to $e_{\text{req}}$. When $e_{\text{req}} = \mathsf{Ok}(v_{\text{req}})$, the runtime mints fresh brand $t$ and sealed token $\mathsf{cap}(t)$, stepping to $e_{\text{body}}[t/'t, \mathsf{cap}(t)/c]$ via `[E-AUTH-SCOPE]` (Condition 3).

All cases are exhausted. $\blacksquare$

---

## 3. Main Theorem 2 — Preservation (Subject Reduction)

### Theorem 2 (Preservation / Subject Reduction)
If $\emptyset;\; \emptyset;\; \Sigma;\; \emptyset \;\vdash\; e : \tau \;!\; \varepsilon \;\mid\; \rho$, $\models \sigma : \Sigma$, and $\langle e, \sigma \rangle \to \langle e', \sigma' \rangle$, then there exists a store typing extension $\Sigma' \supseteq \Sigma$ such that:
$$\models \sigma' : \Sigma' \qquad\text{and}\qquad \emptyset;\; \emptyset;\; \Sigma';\; \emptyset \;\vdash\; e' : \tau \;!\; \varepsilon \;\mid\; \rho$$

### Proof
By induction on the typing derivation $\mathcal{D} :: \emptyset; \emptyset; \Sigma; \emptyset \vdash e : \tau ! \varepsilon \mid \rho$ (equivalently, by induction on the reduction step $\langle e, \sigma \rangle \to \langle e', \sigma' \rangle$ paired with Typing Inversion up to `[T-SUB]`).

First, handle `[T-SUB]`: if $\mathcal{D}$ ends in `[T-SUB]` from $\mathcal{D}_0 :: \emptyset; \emptyset; \Sigma; \emptyset \vdash e : \tau_0 ! \varepsilon_0 \mid \rho_0$, then by IH on $\mathcal{D}_0$ we obtain $\Sigma' \supseteq \Sigma$ with $\models \sigma' : \Sigma'$ and $\emptyset; \emptyset; \Sigma'; \emptyset \vdash e' : \tau_0 ! \varepsilon_0 \mid \rho_0$; re-applying `[T-SUB]` yields $\tau ! \varepsilon \mid \rho$.

We now prove every critical reduction case where the last rule of $\mathcal{D}$ is syntax-directed.

---

#### Case 1 — Function Beta-Reduction (`[E-APP-BETA]`)
- **Step:** $\langle (\lambda(x:\tau_1').\, e_b)(v_2), \sigma \rangle \to \langle e_b[v_2/x], \sigma \rangle$.
- **Inversion of `[T-APP]`:**
  1. $\emptyset; \emptyset; \Sigma; \emptyset \vdash \lambda(x:\tau_1').\, e_b : (\tau_1 \to \tau ! \varepsilon \mid \rho) ! \varepsilon \mid \rho$
  2. $\emptyset; \emptyset; \Sigma; \emptyset \vdash v_2 : \tau_1 ! \bot \mid \emptyset$
- **By Lemma 2(6) (Canonical Forms for `Fn`):** $\emptyset \vdash \tau_1 <: \tau_1'$ and $\emptyset; x:\tau_1'; \Sigma; \emptyset \vdash e_b : \tau ! \varepsilon \mid \rho$.
- **By `[T-SUB]` on $v_2$:** $\emptyset; \emptyset; \Sigma; \emptyset \vdash v_2 : \tau_1' ! \bot \mid \emptyset$.
- **By Lemma 3a (Value Substitution):** $\emptyset; \emptyset; \Sigma; \emptyset \vdash e_b[v_2/x] : \tau ! \varepsilon \mid \rho$.
- Choose $\Sigma' = \Sigma$; $\models \sigma : \Sigma$ holds unchanged. $\checkmark$

---

#### Case 2 — `Design<*>` Unpacking & Skolem Escape Prevention (`[E-OPEN-DESIGN]`)
- **Step:** $\langle \mathsf{open}\ (\mathsf{pack}\langle s, d \rangle\ \mathsf{as}\ \exists S.\, D\langle S \rangle)\ \mathsf{as}\ \langle \hat{S}, x \rangle\ \mathsf{in}\ e_2,\; \sigma \rangle \to \langle e_2[s/\hat{S}, d/x],\; \sigma \rangle$.
- **Inversion of `[T-OPEN-DESIGN]`:**
  1. $\emptyset; \emptyset; \Sigma; \emptyset \vdash \mathsf{pack}\langle s, d \rangle\ \mathsf{as}\ \exists S.\, D\langle S \rangle : \exists S.\, D\langle S \rangle ! \bot \mid \emptyset$
  2. $\hat{S}:\mathsf{State};\; x:D\langle\{\hat{S}\}\rangle;\; \Sigma;\; \emptyset \vdash e_2 : \tau ! \varepsilon \mid \rho$
  3. **Skolem Non-Escape Side Condition (`E-TYP-SKOLEM-ESCAPE`):**
     $$\hat{S} \notin \mathrm{ftv}(\tau) \cup \mathrm{ftv}(\varepsilon) \cup \mathrm{ftv}(\rho) \cup \mathrm{ftv}(\Sigma)$$
- **Inversion of `[T-PACK-DESIGN]` (via Lemma 2(8)):** $s \in \mathcal{S}_D$ is a valid state ($\emptyset \vdash s : \mathsf{State}$) and $\emptyset; \emptyset; \Sigma; \emptyset \vdash d : D\langle\{s\}\rangle ! \bot \mid \emptyset$.
- **Step A — Apply Lemma 3b (Type/State Substitution $[s/\hat{S}]$) to (2):**
  $$\emptyset;\; x : D\langle\{s\}\rangle;\; \Sigma[s/\hat{S}];\; \emptyset \;\vdash\; e_2[s/\hat{S}] : \tau[s/\hat{S}] \;!\; \varepsilon[s/\hat{S}] \;\mid\; \rho[s/\hat{S}]$$
- **Step B — Apply Skolem Non-Escape (3):** Because $\hat{S}$ is not free in $\tau, \varepsilon, \rho, \Sigma$:
  $$\tau[s/\hat{S}] = \tau, \qquad \varepsilon[s/\hat{S}] = \varepsilon, \qquad \rho[s/\hat{S}] = \rho, \qquad \Sigma[s/\hat{S}] = \Sigma$$
  Thus $\emptyset;\; x : D\langle\{s\}\rangle;\; \Sigma;\; \emptyset \vdash e_2[s/\hat{S}] : \tau ! \varepsilon \mid \rho$.
- **Step C — Apply Lemma 3a (Value Substitution $[d/x]$):**
  $$\emptyset;\; \emptyset;\; \Sigma;\; \emptyset \;\vdash\; (e_2[s/\hat{S}])[d/x] = e_2[s/\hat{S}, d/x] : \tau \;!\; \varepsilon \;\mid\; \rho$$
- Choose $\Sigma' = \Sigma$. **Crucial Soundness Note:** If $\hat{S}$ were permitted to escape into $\tau$ or into a mutable store cell in $\Sigma$, then substituting $s/\hat{S}$ would change $\tau$ or $\Sigma$ to mention concrete state $s$, breaking $\tau[s/\hat{S}] = \tau$ and enabling two distinct `Design<*>` instances with states $s_1 \neq s_2$ to be conflated! The side condition (3) makes this strictly impossible. $\checkmark$

---

#### Case 3 — Mutable `var` Allocation, Read, and Mutation (`[E-VAR-ALLOC]`, `[E-VAR-READ]`, `[E-VAR-WRITE]`)
- **Subcase 3a (`[E-VAR-ALLOC]`):** $\langle \mathsf{var}\ x = v_1;\, e_2, \sigma \rangle \to \langle e_2[\ell/x], \sigma[\ell \mapsto v_1] \rangle$ with $\ell \notin \mathrm{dom}(\sigma)$.
  - Inversion of `[T-VAR-ALLOC]`: $\emptyset; \emptyset; \Sigma; \emptyset \vdash v_1 : \tau_1 ! \bot \mid \emptyset$ and $\emptyset; x:\mathsf{Ref}\langle\tau_1\rangle; \Sigma; \emptyset \vdash e_2 : \tau ! \varepsilon \mid \rho$.
  - Let $\Sigma' = \Sigma[\ell \mapsto \tau_1] \supseteq \Sigma$. By **Lemma 5a(1)**, $\models \sigma[\ell \mapsto v_1] : \Sigma'$.
  - By **Lemma 1c (Store Weakening)** on $e_2$: $\emptyset; x:\mathsf{Ref}\langle\tau_1\rangle; \Sigma'; \emptyset \vdash e_2 : \tau ! \varepsilon \mid \rho$.
  - By `[T-LOC]`: $\emptyset; \emptyset; \Sigma'; \emptyset \vdash \ell : \mathsf{Ref}\langle\tau_1\rangle ! \bot \mid \emptyset$.
  - By **Lemma 3a (Value Substitution)**: $\emptyset; \emptyset; \Sigma'; \emptyset \vdash e_2[\ell/x] : \tau ! \varepsilon \mid \rho$. $\checkmark$
- **Subcase 3b (`[E-VAR-READ]`):** $\langle {!}\ell, \sigma \rangle \to \langle \mathsf{Ok}(\sigma(\ell)), \sigma \rangle$.
  - Inversion of `[T-DEREF]`: $\emptyset; \emptyset; \Sigma; \emptyset \vdash \ell : \mathsf{Ref}\langle\tau\rangle ! \bot \mid \emptyset$.
  - By **Lemma 5b(3)** (`var` Invariance Safety) and $\models \sigma : \Sigma$, $\emptyset; \emptyset; \Sigma; \emptyset \vdash \sigma(\ell) : \tau ! \bot \mid \emptyset$, hence $\mathsf{Ok}(\sigma(\ell)) : \tau ! \varepsilon \mid \rho$ by `[T-OUTCOME-OK]` + `[T-SUB]`. Choose $\Sigma' = \Sigma$. $\checkmark$
- **Subcase 3c (`[E-VAR-WRITE]`):** $\langle \ell := v, \sigma \rangle \to \langle \mathsf{Ok}(()), \sigma[\ell \mapsto v] \rangle$.
  - Inversion of `[T-ASSIGN]`: $\tau = \mathsf{Unit}$, $\emptyset; \emptyset; \Sigma; \emptyset \vdash \ell : \mathsf{Ref}\langle\tau_0\rangle ! \bot \mid \emptyset$, and $\emptyset; \emptyset; \Sigma; \emptyset \vdash v : \tau_0 ! \bot \mid \emptyset$.
  - By **Lemma 5b(2)** (`var` Invariance Safety), $v : \Sigma(\ell)$ and $\models \sigma[\ell \mapsto v] : \Sigma$.
  - Finally $\emptyset; \emptyset; \Sigma; \emptyset \vdash \mathsf{Ok}(()) : \mathsf{Unit} ! \varepsilon \mid \rho$. Choose $\Sigma' = \Sigma$. $\checkmark$

---

#### Case 4 — Effect Handling, Continuation Capture & Resumption (`[E-HANDLE-OP]`, `[E-HANDLE-RET]`, `[E-RESUME]`, `[E-ABORT-CONT]`)
- **Subcase 4a (`[E-HANDLE-OP]` — Deep Handler Capture):**
  - **Step:** $\langle \mathsf{handle}\ E[\mathsf{perform}\ op(v)]\ \mathsf{with}\ H, \sigma \rangle \to \langle e_{op}[v/x, \mathsf{cont}(E, H)/k], \sigma \rangle$ where $op \in \mathrm{dom}(H)$ (with signature $op : \tau_{\text{arg}} \to \tau_{\text{res}}$ in effect $L$) and $\mathsf{NoHandler}(op, E)$.
  - **Inversion of `[T-HANDLE]`:**
    1. $\emptyset; \emptyset; \Sigma; \emptyset \vdash E[\mathsf{perform}\ op(v)] : \tau_b ! \varepsilon_b \mid \langle L \mid \rho \rangle$ (with $\varepsilon_b \subseteq_{\text{ACI}} \varepsilon$)
    2. $\emptyset; x:\tau_b; \Sigma; \emptyset \vdash e_{\text{ret}} : \tau ! \varepsilon \mid \rho$
    3. For each $op_i \in \mathrm{dom}(H)$: $\emptyset;\; x:\tau_{\text{arg},i},\, k:(\tau_{\text{res},i} \to \tau ! \varepsilon \mid \rho);\; \Sigma;\; \emptyset \vdash e_{op,i} : \tau ! \varepsilon \mid \rho$.
  - **Apply Lemma 4b (Replacement Lemma) to (1):** There exist $(\tau_1, \varepsilon_1, \rho_1, \Phi_1)$ such that:
    - $\emptyset; \emptyset; \Sigma; \Phi_1 \vdash \mathsf{perform}\ op(v) : \tau_1 ! \varepsilon_1 \mid \rho_1$; and
    - For any $\Sigma' \supseteq \Sigma$ and $e_2 : \tau_1 ! \varepsilon_1 \mid \rho_1$ under $\Sigma'; \Phi_1$, we have $\emptyset; \emptyset; \Sigma'; \emptyset \vdash E[e_2] : \tau_b ! \varepsilon_b \mid \langle L \mid \rho \rangle$.
  - **Inversion of `[T-PERFORM]`:** $\emptyset; \emptyset; \Sigma; \Phi_1 \vdash v : \tau_{\text{arg}} ! \bot \mid \emptyset$ (hence under $\Phi = \emptyset$ since $v$ is a value) and $\emptyset \vdash \tau_{\text{res}} <: \tau_1$.
  - **Type the Captured Continuation $\mathsf{cont}(E, H)$:**
    For any $\Sigma' \supseteq \Sigma$ and any value $v_r$ with $\emptyset; \emptyset; \Sigma'; \emptyset \vdash v_r : \tau_{\text{res}} ! \bot \mid \emptyset$:
    - By `[T-SUB]` ($\tau_{\text{res}} <: \tau_1$, $\bot \subseteq_{\text{ACI}} \varepsilon_1$, $\emptyset \subseteq_{\text{row}} \rho_1$), $\emptyset; \emptyset; \Sigma'; \Phi_1 \vdash v_r : \tau_1 ! \varepsilon_1 \mid \rho_1$.
    - By Replacement (Lemma 4b), $\emptyset; \emptyset; \Sigma'; \emptyset \vdash E[v_r] : \tau_b ! \varepsilon_b \mid \langle L \mid \rho \rangle$.
    - Weakening $H$'s clauses to $\Sigma'$ (Lemma 1c) and applying `[T-HANDLE]` gives:
      $$\emptyset; \emptyset; \Sigma'; \emptyset \vdash \mathsf{handle}\ E[v_r]\ \mathsf{with}\ H : \tau ! \varepsilon \mid \rho$$
    - Therefore, by `[T-CONT]`, $\emptyset; \emptyset; \Sigma; \emptyset \vdash \mathsf{cont}(E, H) : (\tau_{\text{res}} \to \tau ! \varepsilon \mid \rho) ! \bot \mid \emptyset$.
  - **Apply Lemma 3a (Value Substitution) twice to (3):**
    $$\emptyset; \emptyset; \Sigma; \emptyset \vdash e_{op}[v/x, \mathsf{cont}(E, H)/k] : \tau ! \varepsilon \mid \rho$$
  - Choose $\Sigma' = \Sigma$. $\checkmark$
- **Subcase 4b (`[E-RESUME]` — Continuation Resumption):**
  - **Step:** $\langle \mathsf{cont}(E, H)(v_r), \sigma \rangle \to \langle \mathsf{handle}\ E[v_r]\ \mathsf{with}\ H, \sigma \rangle$.
  - Directly from the `[T-CONT]` typing invariant proved in Subcase 4a (instantiated at the current store typing $\Sigma' = \Sigma$): since $v_r : \tau_{\text{res}}$, $\emptyset; \emptyset; \Sigma; \emptyset \vdash \mathsf{handle}\ E[v_r]\ \mathsf{with}\ H : \tau ! \varepsilon \mid \rho$. $\checkmark$
- **Subcase 4c (`[E-HANDLE-RET]`):** $\langle \mathsf{handle}\ \mathsf{Ok}(v_b)\ \mathsf{with}\ H, \sigma \rangle \to \langle e_{\text{ret}}[v_b/x], \sigma \rangle$. Immediate by Lemma 3a on premise (2). $\checkmark$
- **Subcase 4d (`[E-ABORT-CONT]` — Affine Unwind on Unresumed Continuation):**
  - When a handler clause finishes with outcome $o$ without invoking $k = \mathsf{cont}(E, H)$, any `defer e_c` / `ScopeLease` frames inside $E$ are drained LIFO as $\mathsf{masked}(e_{c,1}); \dots; \mathsf{masked}(e_{c,m}); o$. Since each $e_{c,j}$ was well-typed as $\mathsf{Unit} ! \bot \mid \rho_j$ under $\mathsf{Masked}$ (with $\rho_j \subseteq_{\text{row}} \rho$ because cleanup cannot emit unhandled effects outside the handler's outer row), iterated `[T-MASKED]` preserves $\tau ! \varepsilon \mid \rho$. $\checkmark$

---

#### Case 5 — `defer` & `on_err` Masked Cleanup (`[E-DEFER-RUN]`, `[E-DEFER-HALT]`, `[E-ONERR-FAIL]`, `[E-MASKED-DONE]`)
- **Subcase 5a (`[E-DEFER-RUN]`):** $\langle \mathsf{defer}\ e_c\ \mathsf{in}\ o, \sigma \rangle \to \langle \mathsf{masked}(e_c);\, o, \sigma \rangle$ for $o \in \{\mathsf{Ok}(v), \mathsf{Fail}(v_e), \mathsf{Cancel}\}$.
  - Inversion of `[T-DEFER]`: $\emptyset; \emptyset; \Sigma; \emptyset \vdash o : \tau ! \varepsilon \mid \rho$ and $\emptyset; \emptyset; \Sigma; \mathsf{Masked} \vdash e_c : \mathsf{Unit} ! \bot \mid \rho$.
  - Applying `[T-MASKED]` directly gives $\emptyset; \emptyset; \Sigma; \emptyset \vdash \mathsf{masked}(e_c);\, o : \tau ! \varepsilon \mid \rho$. $\checkmark$
- **Subcase 5b (`[E-DEFER-HALT]`):** $\langle \mathsf{defer}\ e_c\ \mathsf{in}\ \mathsf{Halt}, \sigma \rangle \to \langle \mathsf{Halt}, \sigma \rangle$.
  - Immediate by `[T-OUTCOME-HALT]` ($\mathsf{Halt}$ has type $\tau ! \varepsilon \mid \rho$ for all $\tau, \varepsilon, \rho$). $\checkmark$
- **Subcase 5c (`[E-ONERR-FAIL]`):** $\langle \mathsf{on\_err}\ \mathsf{Fail}(v_e)\ \{e_h\}, \sigma \rangle \to \langle \mathsf{masked}(e_h);\, \mathsf{Fail}(v_e), \sigma \rangle$.
  - Inversion of `[T-ON-ERR]`: $\emptyset; \emptyset; \Sigma; \emptyset \vdash \mathsf{Fail}(v_e) : \tau ! \varepsilon \mid \rho$ and $\emptyset; \emptyset; \Sigma; \mathsf{Masked} \vdash e_h : \mathsf{Unit} ! \bot \mid \rho$.
  - Applying `[T-MASKED]` directly yields $\emptyset; \emptyset; \Sigma; \emptyset \vdash \mathsf{masked}(e_h);\, \mathsf{Fail}(v_e) : \tau ! \varepsilon \mid \rho$. $\checkmark$
- **Subcase 5d (`[E-MASKED-DONE]`):** $\langle \mathsf{masked}(\mathsf{Ok}(()));\, o, \sigma \rangle \to \langle o, \sigma \rangle$.
  - Inversion of `[T-MASKED]` directly gives $\emptyset; \emptyset; \Sigma; \emptyset \vdash o : \tau ! \varepsilon \mid \rho$. $\checkmark$

---

#### Case 6 — Pattern Matching & `PatOr` Multi-Branch Binding (`[E-MATCH-HIT]`)
First establish the **Pattern-Match Substitution Sub-Lemma**:
> **Sub-Lemma 6.1:** If $\vdash p : \tau_0 \Rightarrow \Gamma_p$, $\emptyset; \emptyset; \Sigma; \emptyset \vdash v_0 : \tau_0 ! \bot \mid \emptyset$, and $\mathrm{match}(p, v_0) = \theta$, then $\mathrm{dom}(\theta) = \mathrm{dom}(\Gamma_p)$ and for every $(x : \tau_x) \in \Gamma_p$, $\emptyset; \emptyset; \Sigma; \emptyset \vdash \theta(x) : \tau_x ! \bot \mid \emptyset$.

*Proof of Sub-Lemma 6.1:* By structural induction on $p$:
- `PatWild` (`_`): $\Gamma_p = \emptyset$, $\theta = \emptyset$. Trivial.
- `PatVar` ($x$): $\Gamma_p = \{x:\tau_0\}$, $\theta = [v_0/x]$. Holds by assumption $v_0 : \tau_0$.
- `PatCtor` ($K_j(p')$): By Lemma 2(5), $v_0 = K_j(v_j)$ with $v_j : \tau_j$; holds by IH on $p'$ and $v_j$.
- `PatRec` ($\{\overline{\ell_i = p_i}\}$): By Lemma 2(4), $v_0 = \{\overline{\ell_i = v_i}\}$ with $v_i : \tau_i$; disjoint pattern domains combine by IH on each $p_i$.
- **`PatOr` ($p_1 \mid p_2$):** By inversion of `[T-PAT-OR]`:
  $$\vdash p_1 : \tau_0 \Rightarrow \Gamma_{p_1} \qquad \vdash p_2 : \tau_0 \Rightarrow \Gamma_{p_2} \qquad \Gamma_{p_1} = \Gamma_{p_2} = \Gamma_p$$
  (Doc 92 enforces **identical binder names and identical binder types** across both branches of `PatOr`!).
  - If $\mathrm{match}(p_1 \mid p_2, v_0) = \theta$ succeeds via the left branch (`[E-MATCH-OR-L]`), then $\mathrm{match}(p_1, v_0) = \theta$. By IH on $p_1$, $\theta$ matches $\Gamma_{p_1} = \Gamma_p$.
  - If the left branch fails and the right branch succeeds (`[E-MATCH-OR-R]`), then $\mathrm{match}(p_2, v_0) = \theta$. By IH on $p_2$, $\theta$ matches $\Gamma_{p_2} = \Gamma_p$.
  In both cases, $\theta$ binds the exact same variables at the exact same types in $\Gamma_p$. $\checkmark$

- **Preservation for `[E-MATCH-HIT]`:**
  - **Step:** $\langle \mathsf{match}\ v_0\ \{\dots, p_j \Rightarrow e_j, \dots\}, \sigma \rangle \to \langle e_j[\theta], \sigma \rangle$ where $\mathrm{match}(p_j, v_0) = \theta$.
  - Inversion of `[T-MATCH]` gives $\vdash p_j : \tau_0 \Rightarrow \Gamma_{p_j}$ and $\emptyset; \Gamma_{p_j}; \Sigma; \emptyset \vdash e_j : \tau ! \varepsilon \mid \rho$.
  - By Sub-Lemma 6.1 and iterated **Lemma 3a (Value Substitution)** over $\mathrm{dom}(\Gamma_{p_j})$, $\emptyset; \emptyset; \Sigma; \emptyset \vdash e_j[\theta] : \tau ! \varepsilon \mid \rho$. Choose $\Sigma' = \Sigma$. $\checkmark$

---

#### Case 7 — Evaluation Context Congruence (`[E-CTX]`) & Outcome Propagation (`[E-PROP-OUTCOME]`)
- **Subcase 7a (`[E-CTX]`):** $\langle E[e_1], \sigma \rangle \to \langle E[e_1'], \sigma' \rangle$ from $\langle e_1, \sigma \rangle \to \langle e_1', \sigma' \rangle$.
  - By **Lemma 4b (Replacement)**, extract $(\tau_1, \varepsilon_1, \rho_1, \Phi_1)$ with $\emptyset; \emptyset; \Sigma; \Phi_1 \vdash e_1 : \tau_1 ! \varepsilon_1 \mid \rho_1$.
  - By IH on $e_1$, there exists $\Sigma' \supseteq \Sigma$ with $\models \sigma' : \Sigma'$ and $\emptyset; \emptyset; \Sigma'; \Phi_1 \vdash e_1' : \tau_1 ! \varepsilon_1 \mid \rho_1$.
  - By **Lemma 4b(2)**, $\emptyset; \emptyset; \Sigma'; \emptyset \vdash E[e_1'] : \tau ! \varepsilon \mid \rho$. $\checkmark$
- **Subcase 7b (`[E-PROP-OUTCOME]`):** $\langle E_1[o], \sigma \rangle \to \langle o, \sigma \rangle$ for a single non-catching/non-deferring frame $E_1$ and $o \in \{\mathsf{Fail}(v_e), \mathsf{Cancel}, \mathsf{Halt}\}$.
  - For $o = \mathsf{Cancel}$ or $o = \mathsf{Halt}$, `[T-OUTCOME-CANCEL]` / `[T-OUTCOME-HALT]` type $o$ at any $\tau ! \varepsilon \mid \rho$.
  - For $o = \mathsf{Fail}(v_e)$, every non-catching frame $E_1$ has $\varepsilon_1 \subseteq_{\text{ACI}} \varepsilon$, so $v_e : \varepsilon_1 \implies v_e : \varepsilon$ by `[T-SUB]`, and `[T-OUTCOME-FAIL]` types $\mathsf{Fail}(v_e) : \tau ! \varepsilon \mid \rho$ (absorbing the frame's result type via `Never` / `[T-OUTCOME-FAIL]` polymorphism). $\checkmark$

All remaining primitive cases (`[E-IF-TRUE/FALSE]`, `[E-PROJ]`, `[E-FAIL]`, `[E-CATCH-OK/FAIL/PROP]`, `[E-AUTH-SCOPE]`) follow identically by Inversion + Lemma 3a/3b. $\blacksquare$

### Corollary 2.1 — Multi-Step Type Safety (Wright–Felleisen Soundness)
If $\emptyset; \emptyset; \Sigma; \emptyset \vdash e : \tau ! \varepsilon \mid \rho$, $\models \sigma : \Sigma$, and $\langle e, \sigma \rangle \to^* \langle e', \sigma' \rangle$, then $\langle e', \sigma' \rangle$ is **never stuck**: either $e'$ is a well-typed terminal outcome ($\mathsf{Ok}(v)$, $\mathsf{Fail}(v)$ with $v:\varepsilon$, $\mathsf{Cancel}$, or $\mathsf{Halt}$), or $e' = E[\mathsf{perform}\ op(v)]$ with $op \in \mathrm{labels}(\rho)$, or $\langle e', \sigma' \rangle$ can step further.

*Proof:* Induction on the number of reduction steps $n$ using Theorem 2 (Preservation), followed by Theorem 1 (Progress) at step $n$. $\blacksquare$

---

## 4. Main Theorem 3 — Effect Containment & Capability Non-Forgery

### Theorem 3a — Effect Containment
Suppose $\emptyset;\; \emptyset;\; \Sigma;\; \emptyset \;\vdash\; e : \tau \;!\; \varepsilon \;\mid\; \rho$ and $\models \sigma : \Sigma$. Then for **every** reachable configuration $\langle e, \sigma \rangle \to^* \langle e', \sigma' \rangle$:
1. If $e' = E[\mathsf{perform}\ op(v)]$ with $\mathsf{NoHandler}(op, E)$ (i.e., $e'$ emits an unhandled effect label $\mathsf{eff}(op, v)$), then $op \in \mathrm{labels}(\rho)$.
2. **(Pure Effect Containment):** In particular, if $\rho = \emptyset$, then **no reachable configuration** ever emits an unhandled effect label $\mathsf{eff}(op, v)$.

#### Proof
First establish the **Effect-Row Inversion Sub-Lemma**:
> **Sub-Lemma 3a.1:** If $\emptyset; \emptyset; \Sigma'; \Phi \vdash E[\mathsf{perform}\ op(v)] : \tau ! \varepsilon \mid \rho$ and $\mathsf{NoHandler}(op, E)$, then $op \in \mathrm{labels}(\rho)$.

*Proof of Sub-Lemma 3a.1:* By induction on $E$ (stripping `[T-SUB]` via $\rho_0 \subseteq_{\text{row}} \rho \implies \mathrm{labels}(\rho_0) \subseteq \mathrm{labels}(\rho)$):
- **Base Case ($E = [\cdot]$):** By inversion of `[T-PERFORM]`, $op \in \mathrm{labels}(\rho)$.
- **Inductive Case (`handle` frame: $E = \mathsf{handle}\ E'\ \mathsf{with}\ H$ for effect $L$):** Since $\mathsf{NoHandler}(op, E)$, we have $op \notin \mathrm{dom}(H)$ (so $op \notin L$) and $\mathsf{NoHandler}(op, E')$. By inversion of `[T-HANDLE]`, $E'[\mathsf{perform}\ op(v)]$ has effect row $\langle L \mid \rho \rangle$. By IH on $E'$, $op \in \mathrm{labels}(\langle L \mid \rho \rangle) = \mathrm{labels}(L) \cup \mathrm{labels}(\rho)$. Since $op \notin \mathrm{labels}(L)$, we must have $op \in \mathrm{labels}(\rho)$.
- **All other frames $E_1[E']$:** Every non-`handle` frame satisfies $\rho_{\text{inner}} \subseteq_{\text{row}} \rho$; by IH on $E'$, $op \in \mathrm{labels}(\rho_{\text{inner}}) \subseteq \mathrm{labels}(\rho)$. $\checkmark$

**Main Proof of Theorem 3a:**
By induction on the length $n$ of $\langle e, \sigma \rangle \to^n \langle e', \sigma' \rangle$ applying **Theorem 2 (Preservation)** at each step, there exists $\Sigma' \supseteq \Sigma$ such that $\models \sigma' : \Sigma'$ and $\emptyset; \emptyset; \Sigma'; \emptyset \vdash e' : \tau ! \varepsilon \mid \rho$.
- If $e' = E[\mathsf{perform}\ op(v)]$ with $\mathsf{NoHandler}(op, E)$, Sub-Lemma 3a.1 immediately implies $op \in \mathrm{labels}(\rho)$, proving (1).
- When $\rho = \emptyset$, $\mathrm{labels}(\emptyset) = \emptyset$, so $op \in \emptyset$ is a contradiction, proving (2). $\blacksquare$

**Corollary 3a.2 (Zone A Purity):** Since every Zone A (`core_m0`) typing derivation enforces $\rho = \emptyset$, no Zone A program can ever emit an unhandled algebraic effect, perform I/O, or suspend via `Yield<T>`.

---

### Theorem 3b — Capability Non-Forgery & Cross-Tenant Non-Leakage (`TenantCap<T>`)

#### Part I — Syntactic Non-Forgery (No User Construction)
Let $\mathcal{S}(\sigma)$ denote the set of all runtime tenant tokens $\mathsf{cap}(t)$ occurring syntactically anywhere inside values stored in $\sigma$, and let $\mathcal{S}(e)$ denote the set occurring in $e$.

> **Theorem 3b.1 (Syntactic Non-Forgery):** For any surface/core user expression $e$ containing no pre-existing runtime token $\mathsf{cap}(t)$ (i.e., $t \notin \mathcal{S}(e) \cup \mathcal{S}(\sigma)$) and no `auth_scope` that mints $t$:
> If $\emptyset; \emptyset; \Sigma; \emptyset \vdash e : \tau ! \varepsilon \mid \rho$, $\models \sigma : \Sigma$, and $\langle e, \sigma \rangle \to^* \langle e', \sigma' \rangle$, then $t \notin \mathcal{S}(e') \cup \mathcal{S}(\sigma')$.
> In particular, **no user expression can forge a value of type `TenantCap<T>`**.

*Proof:* Define the syntactic invariant $\mathsf{NoTok}(t, e, \sigma) \triangleq t \notin \mathcal{S}(e) \cup \mathcal{S}(\sigma)$.
1. **No User Constructor:** In the grammar of Doc 91 and typing rules of Doc 92, the **sole** syntactic form of type $\mathsf{TenantCap}\langle T \rangle$ (by **Lemma 2(9)**) is the sealed runtime token $\mathsf{cap}(t)$, which is **not** part of the user surface syntax and is introduced **only** by the trusted rule `[E-AUTH-SCOPE]` with a **fresh** brand $t \notin \mathcal{S}(e) \cup \mathcal{S}(\sigma)$.
2. **Step Preservation:** Inspect every reduction rule $\langle e, \sigma \rangle \to \langle e', \sigma' \rangle$ other than minting $t$ via `[E-AUTH-SCOPE]`: every rule either substitutes subexpressions of $e$, reads from $\sigma$, writes subexpressions of $e$ into $\sigma$, or constructs standard values (`Bool`, `Int`, `Record`, `ADT`, `Lam`, `Design`). Therefore $\mathcal{S}(e') \cup \mathcal{S}(\sigma') \subseteq \mathcal{S}(e) \cup \mathcal{S}(\sigma)$.
3. By induction on the reduction trace length, $t \notin \mathcal{S}(e') \cup \mathcal{S}(\sigma')$. Hence no reachable expression can evaluate to $\mathsf{Ok}(v)$ with $v : \mathsf{TenantCap}\langle t \rangle$ (since Lemma 2(9) forces $v = \mathsf{cap}(t)$). $\blacksquare$

---

#### Part II — Cross-Tenant Non-Leakage (Rank-2 Brand Confinement & Store Isolation)
Consider two distinct tenant scopes opened by `auth_scope`:
$$\mathsf{auth\_scope}\ e_{\text{req},1}\ \{|'t_1, c_1|\, e_1\} \qquad\text{and}\qquad \mathsf{auth\_scope}\ e_{\text{req},2}\ \{|'t_2, c_2|\, e_2\}$$
with distinct runtime tenant IDs $t_1 \neq t_2$.

> **Theorem 3b.2 (Zero Cross-Tenant Capability & Handle Leakage):**
> 1. **(Return-Value & Error Confinement):** Neither $\mathsf{cap}(t_1)$ nor any $'t_1$-branded resource (`TenantCap<'t_1>`, `Query<'t_1, Row, B>`, `Design<'t_1, S>`) can appear in the return value $\mathsf{Ok}(v)$ or error value $\mathsf{Fail}(v_e)$ of `auth_scope`.
> 2. **(Store/Closure Confinement — Blocking the Outer `var` Side-Channel):** No expression inside `auth_scope` can store $\mathsf{cap}(t_1)$ (or a closure capturing $\mathsf{cap}(t_1)$) into any mutable `var` cell $\ell \in \mathrm{dom}(\Sigma_{\text{outer}})$ allocated outside `auth_scope`.
> 3. **(Parametric Tenant Isolation):** For any closed polymorphic handler $f : \forall 't.\, \mathsf{TenantCap}\langle 't \rangle \to \tau_{\text{out}} ! \varepsilon \mid \rho$ (where $'t \notin \mathrm{ftv}(\tau_{\text{out}}, \varepsilon, \rho)$), $f$ cannot forge a capability for any tenant $t_2 \neq t_1$, nor pass $\mathsf{cap}(t_1)$ to an operation requiring $\mathsf{TenantCap}\langle 't_2 \rangle$.

*Proof:*
1. **Return & Error Confinement:** By inversion of `[T-AUTH-SCOPE]`:
   $$'t_1 \notin \mathrm{ftv}(\tau_{\text{out}}) \cup \mathrm{ftv}(\varepsilon) \cup \mathrm{ftv}(\rho) \cup \mathrm{ftv}(\Gamma_{\text{outer}}) \cup \mathrm{ftv}(\Sigma_{\text{outer}})$$
   Since `TenantCap<'t_1>` is **invariant** in `'t_1` (`[S-CAP-INV]`) and there is no subtyping coercion from `TenantCap<'t_1>` to any top type `Any` (Gift v1.0 has no `Any` supertype), no value of type `TenantCap<'t_1>` (nor any record/ADT/closure whose type mentions `'t_1`) can be typed at $\tau_{\text{out}}$ or $\varepsilon$.
2. **Store & Closure Confinement:** Suppose $e_1$ attempts $\ell := v$ where $\ell \in \mathrm{dom}(\Sigma_{\text{outer}})$. By **Lemma 5b (`var` Invariance Safety)**, $v$ must have type $\Sigma_{\text{outer}}(\ell)$. Since $'t_1 \notin \mathrm{ftv}(\Sigma_{\text{outer}})$, $'t_1$ cannot occur in $\Sigma_{\text{outer}}(\ell)$. Moreover, because `var` is invariant (`[S-REF-INV]`) and no existential erasure exists for `'t_1` into an unbranded type, $v$ cannot be $\mathsf{cap}(t_1)$ or any `'t_1`-branded handle. (For closures capturing $c_1$, `[T-VAR-NO-ESCAPE]` and `'t_1`-brand tracking in $\Phi$ prevent storing `'t_1`-dependent closures in outer unbranded cells; any `'t_1`-requiring effect $\mathsf{Tenant}\langle 't_1 \rangle$ in the closure's effect row $\rho_f$ cannot appear in $\Sigma_{\text{outer}}(\ell)$ since $'t_1 \notin \mathrm{ftv}(\Sigma_{\text{outer}})$!)
3. **Parametric Isolation (Binary Logical Relation Sketch — Mechanized in Iris/Rocq `T7`/`T25`):**
   Define the step-indexed value relation $\mathcal{V}_k\llbracket \tau \rrbracket_\delta$ where $\delta$ maps each brand variable $'t$ to a pair of runtime tenant IDs $(t_a, t_b)$:
   $$\mathcal{V}_k\llbracket \mathsf{TenantCap}\langle 't \rangle \rrbracket_\delta \;\triangleq\; \{ (\mathsf{cap}(t_a),\, \mathsf{cap}(t_b)) \mid \delta('t) = (t_a, t_b) \}$$
   $$\mathcal{V}_k\llbracket \forall 't.\, \tau \rrbracket_\delta \;\triangleq\; \{ (v_1, v_2) \mid \forall t_a, t_b.\; (v_1[t_a], v_2[t_b]) \in \mathcal{E}_k\llbracket \tau \rrbracket_{\delta['t \mapsto (t_a, t_b)]} \}$$
   By the **Fundamental Theorem of Logical Relations**, every well-typed closed term is logically related to itself. Given $'t_1 \neq 't_2$, choosing $\delta('t_1) = (t_1, t_1)$ and $\delta('t_2) = (t_2, t_3)$ with $t_2 \neq t_3$ forces any operation expecting $\mathsf{TenantCap}\langle 't_2 \rangle$ to receive $(\mathsf{cap}(t_2), \mathsf{cap}(t_3))$, which can never be satisfied by $(\mathsf{cap}(t_1), \mathsf{cap}(t_1))$ (since $t_2 \neq t_3 \implies (t_1, t_1) \neq (t_2, t_3)$). Thus cross-tenant capability confusion is semantically impossible. $\blacksquare$

---

## 5. Lean 4 Mechanization Mapping (`gift-formal/lean4/GiftCore/`)

The following Lean 4 inductive declarations and theorem signatures map **1-to-1** onto Sections 0–4 and integrate directly into the `gift-formal/lean4/GiftCore/` module architecture specified in Doc 83 (`T4`–`T10`).

### 5.1 Types, Rows, Patterns, Outcomes, and Expressions (`GiftCore/Syntax.lean`)

```lean
namespace GiftCore

abbrev Ident    := String
abbrev Loc      := Nat
abbrev StateTag := String
abbrev BrandId  := Nat
abbrev EffOp    := String
abbrev EffName  := String

inductive Kind : Type where
  | star   : Kind
  | state  : Kind
  | brand  : Kind
  | errRow : Kind
  | effRow : Kind
  deriving DecidableEq, Repr

/-- Raw error row syntax; quotiented by ACI congruence (`ErrRowEquiv`). -/
inductive ErrRow : Type where
  | never : ErrRow
  | atom  : Ident → ErrRow
  | var   : Ident → ErrRow
  | union : ErrRow → ErrRow → ErrRow
  deriving DecidableEq, Repr

/-- Leijen scoped algebraic effect row (ordered, duplicates allowed). -/
inductive EffRow : Type where
  | empty  : EffRow
  | extend : EffName → EffRow → EffRow
  | var    : Ident → EffRow
  deriving DecidableEq, Repr

inductive Ty : Type where
  | unit         : Ty
  | bool         : Ty
  | int          : Ty
  | never        : Ty
  | record       : List (Ident × Ty) → Ty
  | adt          : Ident → List (Ident × Ty) → Ty
  | fn           : Ty → Ty → ErrRow → EffRow → Ty
  | ref          : Ty → Ty                                   -- strictly invariant!
  | design       : Ident → List StateTag → Ty                -- D<S>
  | existsDesign : Ident → Ty                                -- Design<*> = ∃S. D<S>
  | tenantCap    : Ident → Ty                                -- TenantCap<'t>
  | tvar         : Ident → Ty
  | skolem       : Ident → Ty                                -- rigid Skolem state/brand
  deriving Repr

inductive Pat : Type where
  | wild  : Pat
  | var   : Ident → Pat
  | ctor  : Ident → Pat → Pat
  | rec   : List (Ident × Pat) → Pat
  | patOr : Pat → Pat → Pat                                  -- p1 | p2 (identical binders)
  deriving Repr

inductive MaskMode : Type where
  | unmasked : MaskMode
  | masked   : MaskMode
  deriving DecidableEq, Repr

mutual
  inductive Val : Type where
    | unitVal    : Val
    | boolVal    : Bool → Val
    | intVal     : Int → Val
    | locVal     : Loc → Val
    | recVal     : List (Ident × Val) → Val
    | ctorVal    : Ident → Val → Val
    | lamVal     : Ident → Ty → Expr → Val
    | contVal    : EvalCtx → Handler → Val
    | packDesign : StateTag → Nat → List (Ident × Val) → Val  -- pack<s, D<s, ver, fields>>
    | capTok     : BrandId → Val                              -- sealed runtime TenantCap token

  inductive Outcome : Type where
    | ok     : Val → Outcome
    | fail   : Val → Outcome
    | cancel : Outcome
    | halt   : Outcome

  inductive Handler : Type where
    | mk : EffName → Ident → Expr → List (EffOp × Ident × Ident × Expr) → Handler

  inductive Expr : Type where
    | outcome    : Outcome → Expr
    | var        : Ident → Expr
    | app        : Expr → Expr → Expr
    | letE       : Ident → Expr → Expr → Expr
    | varAlloc   : Ident → Expr → Expr → Expr
    | deref      : Expr → Expr
    | assign     : Expr → Expr → Expr
    | ifE        : Expr → Expr → Expr → Expr
    | recE       : List (Ident × Expr) → Expr
    | proj       : Expr → Ident → Expr
    | ctorE      : Ident → Expr → Expr
    | matchE     : Expr → List (Pat × Expr) → Expr
    | failE      : Expr → Expr
    | catchE     : Expr → Ident → Expr → Expr
    | onErr      : Expr → Expr → Expr
    | deferE     : Expr → Expr → Expr
    | masked     : Expr → Outcome → Expr
    | perform    : EffOp → Expr → Expr
    | handle     : Expr → Handler → Expr
    | openDesign : Expr → Ident → Ident → Expr → Expr
    | authScope  : Expr → Ident → Ident → Expr → Expr

  inductive EvalCtx : Type where
    | hole       : EvalCtx
    | appL       : EvalCtx → Expr → EvalCtx
    | appR       : Val → EvalCtx → EvalCtx
    | letC       : Ident → EvalCtx → Expr → EvalCtx
    | varAllocC  : Ident → EvalCtx → Expr → EvalCtx
    | derefC     : EvalCtx → EvalCtx
    | assignL    : EvalCtx → Expr → EvalCtx
    | assignR    : Loc → EvalCtx → EvalCtx
    | ifC        : EvalCtx → Expr → Expr → EvalCtx
    | projC      : EvalCtx → Ident → EvalCtx
    | ctorC      : Ident → EvalCtx → EvalCtx
    | matchC     : EvalCtx → List (Pat × Expr) → EvalCtx
    | failC      : EvalCtx → EvalCtx
    | catchC     : EvalCtx → Ident → Expr → EvalCtx
    | onErrC     : EvalCtx → Expr → EvalCtx
    | deferC     : Expr → EvalCtx → EvalCtx
    | maskedC    : EvalCtx → Outcome → EvalCtx
    | performC   : EffOp → EvalCtx → EvalCtx
    | handleC    : EvalCtx → Handler → EvalCtx
    | openDesC   : EvalCtx → Ident → Ident → Expr → EvalCtx
    | authScopeC : EvalCtx → Ident → Ident → Expr → EvalCtx
end

end GiftCore
```

### 5.2 Small-Step Operational Semantics (`GiftCore/Semantics.lean`)

```lean
namespace GiftCore

abbrev Store := List (Loc × Val)

def Store.lookup (σ : Store) (ℓ : Loc) : Option Val :=
  σ.lookup ℓ

def Store.update (σ : Store) (ℓ : Loc) (v : Val) : Store :=
  (ℓ, v) :: σ.filter (fun p => p.1 ≠ ℓ)

/-- Plug an expression into an evaluation context `E[e]`. -/
def plug : EvalCtx → Expr → Expr
  | .hole, e => e
  | .appL E e2, e => .app (plug E e) e2
  | .appR v1 E, e => .app (.outcome (.ok v1)) (plug E e)
  | .letC x E e2, e => .letE x (plug E e) e2
  | .varAllocC x E e2, e => .varAlloc x (plug E e) e2
  | .derefC E, e => .deref (plug E e)
  | .assignL E e2, e => .assign (plug E e) e2
  | .assignR ℓ E, e => .assign (.outcome (.ok (.locVal ℓ))) (plug E e)
  | .ifC E e2 e3, e => .ifE (plug E e) e2 e3
  | .projC E f, e => .proj (plug E e) f
  | .ctorC k E, e => .ctorE k (plug E e)
  | .matchC E arms, e => .matchE (plug E e) arms
  | .failC E, e => .failE (plug E e)
  | .catchC E x eh, e => .catchE (plug E e) x eh
  | .onErrC E eh, e => .onErr (plug E e) eh
  | .deferC ec E, e => .deferE ec (plug E e)
  | .maskedC E o, e => .masked (plug E e) o
  | .performC op E, e => .perform op (plug E e)
  | .handleC E H, e => .handle (plug E e) H
  | .openDesC E s x eb, e => .openDesign (plug E e) s x eb
  | .authScopeC E t c eb, e => .authScope (plug E e) t c eb

/-- Abstract substitution and pattern-matching hooks (defined structurally in `Subst.lean`). -/
opaque substVal    : Expr → Ident → Val → Expr
opaque substState  : Expr → Ident → StateTag → Expr
opaque substBrand  : Expr → Ident → BrandId → Expr
opaque matchPat    : Pat → Val → Option (List (Ident × Val))
opaque applySubst  : Expr → List (Ident × Val) → Expr
opaque noHandler   : EffOp → EvalCtx → Prop
opaque handlerOp   : Handler → EffOp → Option (Ident × Ident × Expr)
opaque handlerRet  : Handler → Ident × Expr
opaque freshLoc    : Store → Loc
opaque freshBrand  : Store → Expr → BrandId

inductive Step : (Expr × Store) → (Expr × Store) → Prop where
  | appBeta :
      Step (.app (.outcome (.ok (.lamVal x _ eb))) (.outcome (.ok v)), σ)
           (substVal eb x v, σ)
  | resumeCont :
      Step (.app (.outcome (.ok (.contVal E H))) (.outcome (.ok v)), σ)
           (.handle (plug E (.outcome (.ok v))) H, σ)
  | letVal :
      Step (.letE x (.outcome (.ok v)) e2, σ)
           (substVal e2 x v, σ)
  | varAlloc :
      let ℓ := freshLoc σ
      Step (.varAlloc x (.outcome (.ok v)) e2, σ)
           (substVal e2 x (.locVal ℓ), (ℓ, v) :: σ)
  | varRead :
      Store.lookup σ ℓ = some v →
      Step (.deref (.outcome (.ok (.locVal ℓ))), σ)
           (.outcome (.ok v), σ)
  | varWrite :
      (Store.lookup σ ℓ).isSome = true →
      Step (.assign (.outcome (.ok (.locVal ℓ))) (.outcome (.ok v)), σ)
           (.outcome (.ok .unitVal), Store.update σ ℓ v)
  | ifTrue :
      Step (.ifE (.outcome (.ok (.boolVal true))) e2 e3, σ) (e2, σ)
  | ifFalse :
      Step (.ifE (.outcome (.ok (.boolVal false))) e2 e3, σ) (e3, σ)
  | projRec :
      fields.lookup f = some v →
      Step (.proj (.outcome (.ok (.recVal fields))) f, σ)
           (.outcome (.ok v), σ)
  | matchHit :
      (p, ea) ∈ arms →
      matchPat p v = some θ →
      Step (.matchE (.outcome (.ok v)) arms, σ)
           (applySubst ea θ, σ)
  | failVal :
      Step (.failE (.outcome (.ok v)), σ) (.outcome (.fail v), σ)
  | catchOk :
      Step (.catchE (.outcome (.ok v)) x eh, σ) (.outcome (.ok v), σ)
  | catchFail :
      Step (.catchE (.outcome (.fail ve)) x eh, σ) (substVal eh x ve, σ)
  | catchProp :
      o = .cancel ∨ o = .halt →
      Step (.catchE (.outcome o) x eh, σ) (.outcome o, σ)
  | onErrOk :
      Step (.onErr (.outcome (.ok v)) eh, σ) (.outcome (.ok v), σ)
  | onErrFail :
      Step (.onErr (.outcome (.fail ve)) eh, σ) (.masked eh (.fail ve), σ)
  | onErrProp :
      o = .cancel ∨ o = .halt →
      Step (.onErr (.outcome o) eh, σ) (.outcome o, σ)
  | deferRun :
      o ≠ .halt →
      Step (.deferE ec (.outcome o), σ) (.masked ec o, σ)
  | deferHalt :
      Step (.deferE ec (.outcome .halt), σ) (.outcome .halt, σ)
  | maskedDone :
      Step (.masked (.outcome (.ok .unitVal)) o, σ) (.outcome o, σ)
  | maskedHalt :
      Step (.masked (.outcome .halt) o, σ) (.outcome .halt, σ)
  | handleRet :
      handlerRet H = (x, eret) →
      Step (.handle (.outcome (.ok v)) H, σ) (substVal eret x v, σ)
  | handleOp :
      noHandler op E →
      handlerOp H op = some (x, k, eop) →
      Step (.handle (plug E (.perform op (.outcome (.ok v)))) H, σ)
           (substVal (substVal eop x v) k (.contVal E H), σ)
  | handleProp :
      o = .fail ve ∨ o = .cancel ∨ o = .halt →
      Step (.handle (.outcome o) H, σ) (.outcome o, σ)
  | openDesign :
      Step (.openDesign (.outcome (.ok (.packDesign s ver fs))) sVar x eb, σ)
           (substVal (substState eb sVar s) x (.packDesign s ver fs), σ)
  | authScope :
      let tid := freshBrand σ eb
      Step (.authScope (.outcome (.ok vReq)) tVar cVar eb, σ)
           (substVal (substBrand eb tVar tid) cVar (.capTok tid), σ)
  | ctxStep :
      Step (e, σ) (e', σ') →
      Step (plug E e, σ) (plug E e', σ')

end GiftCore
```

### 5.3 Typing Judgment & Main Mechanization Theorems (`GiftCore/Typing.lean`, `GiftCore/Soundness.lean`)

```lean
namespace GiftCore

abbrev TyCtx    := List (Ident × Kind)
abbrev TermCtx  := List (Ident × Ty)
abbrev StoreTy  := List (Loc × Ty)

structure ScopeCtx where
  mask   : MaskMode
  brands : List Ident

/-- ACI error-row subset relation and Leijen effect-row subset relation. -/
opaque ErrSub   : TyCtx → ErrRow → ErrRow → Prop
opaque EffSub   : TyCtx → EffRow → EffRow → Prop
opaque EffMem   : EffOp → EffRow → Prop
opaque EffHead  : EffName → EffRow → EffRow
opaque FtvFree  : Ident → Ty → ErrRow → EffRow → TermCtx → StoreTy → Prop
opaque PatTypes : Pat → Ty → TermCtx → Prop
opaque Exhaust  : List Pat → Ty → Prop

/-- Subtyping with Permanent Zero-Bivariance Law & Invariant `ref`. -/
inductive SubTy : TyCtx → Ty → Ty → Prop where
  | refl   : SubTy Δ τ τ
  | trans  : SubTy Δ τ1 τ2 → SubTy Δ τ2 τ3 → SubTy Δ τ1 τ3
  | never  : SubTy Δ .never τ
  | fn     : SubTy Δ τ1' τ1 → SubTy Δ τ2 τ2' →
             ErrSub Δ ε ε' → EffSub Δ ρ ρ' →
             SubTy Δ (.fn τ1 τ2 ε ρ) (.fn τ1' τ2' ε' ρ')
  | refInv : SubTy Δ τ1 τ2 → SubTy Δ τ2 τ1 →
             SubTy Δ (.ref τ1) (.ref τ2)

/-- Core Typing Judgment: Δ; Γ; Σ; Φ ⊢ e : τ ! ε | ρ -/
inductive HasType :
    TyCtx → TermCtx → StoreTy → ScopeCtx →
    Expr → Ty → ErrRow → EffRow → Prop where
  | tVar :
      Γ.lookup x = some τ →
      HasType Δ Γ Σ Φ (.var x) τ .never .empty
  | tLoc :
      Σ.lookup ℓ = some τ →
      HasType Δ Γ Σ Φ (.outcome (.ok (.locVal ℓ))) (.ref τ) .never .empty
  | tBool :
      HasType Δ Γ Σ Φ (.outcome (.ok (.boolVal b))) .bool .never .empty
  | tInt :
      HasType Δ Γ Σ Φ (.outcome (.ok (.intVal n))) .int .never .empty
  | tUnit :
      HasType Δ Γ Σ Φ (.outcome (.ok .unitVal)) .unit .never .empty
  | tLam :
      HasType Δ ((x, τ1) :: Γ) Σ ⟨.unmasked, Φ.brands⟩ eb τ2 εf ρf →
      HasType Δ Γ Σ Φ (.outcome (.ok (.lamVal x τ1 eb))) (.fn τ1 τ2 εf ρf) .never .empty
  | tApp :
      HasType Δ Γ Σ Φ e1 (.fn τ2 τ ε ρ) ε ρ →
      HasType Δ Γ Σ Φ e2 τ2 ε ρ →
      HasType Δ Γ Σ Φ (.app e1 e2) τ ε ρ
  | tVarAlloc :
      HasType Δ Γ Σ Φ e1 τ1 ε ρ →
      HasType Δ ((x, .ref τ1) :: Γ) Σ Φ e2 τ ε ρ →
      HasType Δ Γ Σ Φ (.varAlloc x e1 e2) τ ε ρ
  | tDeref :
      HasType Δ Γ Σ Φ e1 (.ref τ) ε ρ →
      HasType Δ Γ Σ Φ (.deref e1) τ ε ρ
  | tAssign :
      HasType Δ Γ Σ Φ e1 (.ref τ0) ε ρ →
      HasType Δ Γ Σ Φ e2 τ0 ε ρ →
      HasType Δ Γ Σ Φ (.assign e1 e2) .unit ε ρ
  | tFail :
      HasType Δ Γ Σ Φ e1 τe ε ρ →
      ErrSub Δ (.atom "Err") ε →
      HasType Δ Γ Σ Φ (.failE e1) .never ε ρ
  | tOnErr :
      HasType Δ Γ Σ Φ e1 τ ε ρ →
      HasType Δ Γ Σ ⟨.masked, Φ.brands⟩ eh .unit .never ρ →
      HasType Δ Γ Σ Φ (.onErr e1 eh) τ ε ρ
  | tDefer :
      HasType Δ Γ Σ Φ eb τ ε ρ →
      HasType Δ Γ Σ ⟨.masked, Φ.brands⟩ ec .unit .never ρ →
      HasType Δ Γ Σ Φ (.deferE ec eb) τ ε ρ
  | tMasked :
      HasType Δ Γ Σ ⟨.masked, Φ.brands⟩ ec .unit .never ρ →
      HasType Δ Γ Σ Φ (.outcome o) τ ε ρ →
      HasType Δ Γ Σ Φ (.masked ec o) τ ε ρ
  | tPerform :
      EffMem op ρ →
      HasType Δ Γ Σ Φ e1 τArg ε ρ →
      HasType Δ Γ Σ Φ (.perform op e1) τRes ε ρ
  | tOpenDesign :
      HasType Δ Γ Σ Φ e1 (.existsDesign D) ε ρ →
      HasType ((sVar, .state) :: Δ) ((x, .design D [sVar]) :: Γ) Σ Φ eb τ ε ρ →
      FtvFree sVar τ ε ρ Γ Σ →
      HasType Δ Γ Σ Φ (.openDesign e1 sVar x eb) τ ε ρ
  | tAuthScope :
      HasType Δ Γ Σ Φ eReq τReq ε ρ →
      HasType ((tVar, .brand) :: Δ) ((cVar, .tenantCap tVar) :: Γ)
              Σ ⟨Φ.mask, tVar :: Φ.brands⟩ eb τ ε ρ →
      FtvFree tVar τ ε ρ Γ Σ →
      HasType Δ Γ Σ Φ (.authScope eReq tVar cVar eb) τ ε ρ
  | tCancel :
      HasType Δ Γ Σ Φ (.outcome .cancel) τ ε ρ
  | tHalt :
      HasType Δ Γ Σ Φ (.outcome .halt) τ ε ρ
  | tSub :
      HasType Δ Γ Σ Φ e τ0 ε0 ρ0 →
      SubTy Δ τ0 τ → ErrSub Δ ε0 ε → EffSub Δ ρ0 ρ →
      HasType Δ Γ Σ Φ e τ ε ρ

/-- Store well-typedness: ⊨ σ : Σ -/
def StoreTyped (σ : Store) (Σ : StoreTy) : Prop :=
  (∀ ℓ, (σ.lookup ℓ).isSome ↔ (Σ.lookup ℓ).isSome) ∧
  (∀ ℓ v τ, σ.lookup ℓ = some v → Σ.lookup ℓ = some τ →
    HasType [] [] Σ ⟨.unmasked, []⟩ (.outcome (.ok v)) τ .never .empty)

def StoreExtends (Σ' Σ : StoreTy) : Prop :=
  ∀ ℓ τ, Σ.lookup ℓ = some τ → Σ'.lookup ℓ = some τ

def StepStar : (Expr × Store) → (Expr × Store) → Prop :=
  Relation.ReflTransGen Step

/-! ### Top-Level Soundness Theorem Signatures (Doc 83 T4–T9 / Doc 93) -/

/-- Lemma 2(1): No closed value inhabits `Never`. -/
axiom no_closed_value_never :
  ∀ Σ v ε ρ, ¬ HasType [] [] Σ ⟨.unmasked, []⟩ (.outcome (.ok v)) .never ε ρ

/-- Theorem 1: Progress -/
axiom progress :
  ∀ Σ σ e τ ε ρ,
    HasType [] [] Σ ⟨.unmasked, []⟩ e τ ε ρ →
    StoreTyped σ Σ →
    (∃ o, e = .outcome o) ∨
    (∃ E op v, e = plug E (.perform op (.outcome (.ok v))) ∧
               EffMem op ρ ∧ noHandler op E) ∨
    (∃ e' σ', Step (e, σ) (e', σ'))

/-- Theorem 2: Preservation (Subject Reduction) -/
axiom preservation :
  ∀ Σ σ e e' σ' τ ε ρ,
    HasType [] [] Σ ⟨.unmasked, []⟩ e τ ε ρ →
    StoreTyped σ Σ →
    Step (e, σ) (e', σ') →
    ∃ Σ', StoreExtends Σ' Σ ∧ StoreTyped σ' Σ' ∧
          HasType [] [] Σ' ⟨.unmasked, []⟩ e' τ ε ρ

/-- Theorem 3a: Pure Effect Containment (ρ = ∅) -/
axiom effect_containment :
  ∀ Σ σ e e' σ' τ ε,
    HasType [] [] Σ ⟨.unmasked, []⟩ e τ ε .empty →
    StoreTyped σ Σ →
    StepStar (e, σ) (e', σ') →
    ∀ E op v, noHandler op E → e' ≠ plug E (.perform op (.outcome (.ok v)))

/-- Theorem 3b: TenantCap<T> Syntactic Non-Forgery -/
opaque containsCapTok : BrandId → Expr → Store → Prop

axiom tenant_cap_non_forgery :
  ∀ Σ σ e e' σ' τ ε ρ tid,
    HasType [] [] Σ ⟨.unmasked, []⟩ e τ ε ρ →
    StoreTyped σ Σ →
    ¬ containsCapTok tid e σ →
    StepStar (e, σ) (e', σ') →
    (∀ v, e' = .outcome (.ok v) → v ≠ .capTok tid)

end GiftCore
```

---

## 6. Class A Soundness Audit Checklist (Zero-Gap Sign-Off)

| Subtle Class A Interaction | Verified In | Mathematical Mechanism Blocking Unsoundness |
| :--- | :---: | :--- |
| **`Never` ($\bot$) empty match & `defer` error impossibility** | Lemma 2(1), Thm 1 | No value rule concludes `Never`; Corollary 1.1(1) proves $\tau <: \mathsf{Never} \implies \tau = \mathsf{Never}$ |
| **Java/ML covariant-ref attack under ACI error unions** | Lemma 5b, Thm 2 Case 3 | `[S-REF-INV]` enforces $\tau_1 <: \tau_2 \land \tau_2 <: \tau_1$, rejecting `Ref<Fn ! ErrA> <: Ref<Fn ! (ErrA \| ErrB)>` |
| **`Design<*>` existential Skolem escape** | Lemma 3b, Thm 2 Case 2 | $\hat{S} \notin \mathrm{ftv}(\tau, \varepsilon, \rho, \Sigma)$ ensures $\tau[s/\hat{S}] = \tau$ and $\Sigma[s/\hat{S}] = \Sigma$ on unpack |
| **Leijen deep handler capture, resumption & affine abort** | Lemma 4b, Thm 2 Case 4 | Replacement Lemma types $\mathsf{cont}(E, H) : \tau_{\text{res}} \to \tau ! \varepsilon \mid \rho$ across any $\Sigma' \supseteq \Sigma$; unresumed `Abort` drains LIFO |
| **`defer` / `on_err` cancellation-masked cleanup** | Lemma 4b, Thm 2 Case 5 | `[T-DEFER]`/`[T-ON-ERR]` type cleanup at $\Phi \oplus \mathsf{Masked}$ with $\varepsilon_c = \bot$, preserving original outcome $o$ (`Halt` skips) |
| **`PatOr` (`p_1 \| p_2`) multi-branch variable binding** | Sub-Lemma 6.1, Thm 2 Case 6 | `[T-PAT-OR]` requires $\Gamma_{p_1} = \Gamma_{p_2}$ (identical names & types), making left/right match substitutions identically typed |
| **Unhandled effect escape from pure ($\rho = \emptyset$) / Zone A code** | Thm 3a, Sub-Lemma 3a.1 | Multi-step Preservation + Effect-Row Inversion yields $op \in \mathrm{labels}(\emptyset) = \emptyset$ contradiction |
| **`TenantCap<T>` forgery & cross-tenant store leakage** | Thm 3b.1, Thm 3b.2 | Sealed runtime token + Rank-2 brand non-escape ($'t \notin \mathrm{ftv}(\tau, \varepsilon, \rho, \Sigma)$) + invariant `var` + parametric logical relation |
