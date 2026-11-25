# 39. Static Semantics, Typing/Subtyping/Inference Rules & M35 Cross-Feature Collision Audit

**Document ID:** `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md`  
**Milestone:** Milestone 36 — Pure Design & Formal Semantics Audit (Zero Rust Implementation)  
**Audit Sources Inspected:**
- `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Core $\lambda_{\text{Gift}}$ v2)
- `30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md` (M35 Bidirectional Inference & ACI Error Unions)
- `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md` (Coherent Contracts, Variance & Polymorphic Recursion Ban)
- `14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md` (`SchemaLens`, `GSP2`, `schema.lock`)
- `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (`GFI1 v2` 4-Hash Early Cutoff & Cryptographic Separation)
- `APPENDIX_A_FROZEN_EBNF.ebnf` & `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` (M35 SSOT Grammar)

**Constitutional Invariants Locked:**
- **0 New Global Keywords** (frozen 30 global reserved words)
- **0 `@` Attributes** (`TokenKind::At` permanently banned)
- **+0 LOC Wall 2 TCB** (`gift-verifier` remains strictly `{syn, sha2}` with zero new `GFC1 v2` primitives)
- **100% Cryptographic Separation (`HC-03`/`HC-09`)**: SHA-256 exclusively inside Wall 2 / `GFI1 v2`; BLAKE3 exclusively outside Wall 2 (`P7` `__GiftErrU_`, `GSP2`, `GFTSPAN2`, `gift.lock v2`)
- **100% `GFI1 v2` 4-Hash Salsa Early Cutoff Preserved**

---

## 0. Executive Audit Verdict: Concrete Semantics Gaps & SSOT Drifts Closed

Responding directly to the mandate (*"只做了关键词审吗？语法呢？规则呢？"*), this audit goes beyond keyword counts to perform an adversarial static-semantics and cross-feature collision stress test across M34 Core $\lambda_{\text{Gift}}$ v2 and M35 Pareto extensions. We uncover and formally close **8 concrete static-semantics / grammar collisions**:

| # | Collision / Defect Uncovered | Root Cause Across M33–M35 Specs | Locked M36 Resolution | Diagnostic / Guard |
| :-: | :--- | :--- | :--- | :--- |
| **1** | **Unqualified Name & Generic Instantiation Collisions in ACI Unions** | Doc 30 §3.2 sorted atoms by `TypeId` but did not define `catch` disambiguation for `db.Timeout \| http.Timeout` or `Err<Usd> \| Err<Eur>` (where phantom `Usd`/`Eur` must stay distinct before `P3.5` erasure). | Lock full `CanonTag` identity `(PkgId_canon, ModPath, Item, CanonTypeArgs, ConstVals)` + 4-case `catch` disambiguation allowing `Err<Usd>.Variant` and `e: Err<Usd>`. | `E-TYP-AMBIGUOUS-VARIANT` |
| **2** | **Ambiguous `?` Lifting Between ACI Widening, `..SubErr`, and `Into<Src, Dst>`** | Doc 15 §1.2 desugars `?` via `Into.into(err)`, while Doc 30 §3.2–3.4 uses ACI `<:_{err}` + `..SubErr`. When `E_dst` contains two wrappers (e.g., `BillingErr \| GatewayErr`) that both implement `Into<DbErr, _>` or embed `..DbErr`, `?` is ambiguous. | Lock deterministic **3-Tier Per-Atom `?` Resolution** (Tier 1: ACI identity $\to$ Tier 2: unique `..SubErr` $\to$ Tier 3: unique non-reflexive `Into<a, b>`). Reject $\ge 2$ matches and ban transitive `Into` chaining and `Into<A \| B, C>`. | `E-TYP-AMBIGUOUS-ERR-LIFT`, `E-COH-ERR-UNION-TARGET` |
| **3** | **Hidden `PersistedCps` (`GSP2`) Frame Corruption via Live Anonymous Error Unions** | Doc 30 §3.4 banned `A \| B` from `design` fields (`E-TYP-ERR-UNION-NON-WIRE`), but a local `let r: Result<T, A \| B>` live across a `PersistedCps` `yield` enters `frame_locals(p)` and would serialize unstable `u8` discriminants into `GSP2`, breaking Axiom A2 on rolling deploys! | Lock **`CPS-ERR-UNION-1`**: any local with `contains_err_union(T)` is `!Persist` and statically forbidden in `frame_locals(p)` across any `yield`. | `E-CPS-ERR-UNION-LIVE-ACROSS-YIELD` |
| **4** | **Cyclic `..SubErr` Embedding in Nominal Sum Types** | `type A = \| ..B; type B = \| ..A` creates an infinite error-atom expansion loop in $\text{atoms}_{\Phi}(\cdot)$. | Enforce acyclic embedding DAG $G_{\text{embed}}$ via Tarjan SCC in `P1.0`. | `E-TYP-ERR-EMBED-CYCLE` |
| **5** | **Exponential Row/Type Blowup in Mutual-Recursion Private SCCs** | Naive let-polymorphism or recursive row duplication in mutually recursive `private fn` SCCs can blow up inference time exponentially. | Lock **Monomorphic-Within-SCC + Hash-Consed DAG + Bitset Lattice** solver; prove strict polynomial upper bound $O(N\alpha(N) + \sum L_i^2 + |E_{\text{call}}||\mathcal{A}_M|/64)$. | `E-TYP-INFINITE-TYPE`, `E-EFF-RECURSIVE-ROW` |
| **6** | **Rank-2 `'t` Tenant Brand & Private Type Escape Through Inferred Helpers** | An inferred `private fn` can synthesize a return/error type mentioning a module-private `type` or a lexically captured rigid skolem `'t_0` from `auth_scope`. | Lock **Visibility Containment** ($\text{vis}(\tau) \sqsupseteq \text{vis}(f)$) and **Level-Based Skolem Rigidity** (`SKOLEM-PRIV-1..3`, covering both return values and error unions $\text{fv}(\mathcal{E})$). | `E-VIS-PRIVATE-TYPE-IN-EXPORT`, `E-EFF-TENANT-BRAND-MISMATCH` |
| **7** | **Grammar Drift: `with` Clause Position (Doc 30 vs. M35 `APPENDIX_A`)** | Doc 30 still used pre-arrow `with R -> T ! E`, whereas M35 `APPENDIX_A` L46/49/72 & Doc 36 locked **Return-First Ladder** `-> T ! E with R`. | Unify all static-semantics rules, inlay hints, and quick-fixes strictly on M35 Return-First `-> T ! E with R`. | SSOT Drift Closed |
| **8** | **Grammar Drift: `Param` Optional Type & Generic Pattern Disambiguation** | `APPENDIX_A` L57 writes `Param ::= "var"? LowerIdent ":" TypeRef ...` (forbidding unannotated `private fn` params) and `Pat` lacks explicit `Path TypeArgs?` for `Err<Usd>.Variant`. | Patch `Param ::= "var"? LowerIdent (":" TypeRef)? ("=" Expr)?` (enforcing `:` on `export*` in `P1.0`) and allow `Path TypeArgs?` in constructor patterns (`failed_lt` $O(N)$). | `E-TYP-EXPORT-SIG-REQUIRED` |

---

## 1. Unified Static Semantics: Typing, Subtyping & Row Unification Rules

### 1.1 Unified Judgment Form & Environments

We unify M34 Core $\lambda_{\text{Gift}}$ v2 ($\Delta; \Gamma; \Sigma; 't \vdash_Z e : T ! E \text{ with } \varepsilon \dashv \Gamma'$) with M35 bidirectional inference, ACI error unions, and `coherent handle` resolution into a single canonical judgment:

$$\Gamma; \Sigma; \Phi \vdash_Z e : \tau \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'$$

where each environment has an exact, non-overlapping mathematical domain:

1. **$\Gamma$ (Lexical Typing, MVS-2A Place & Path-Refinement Context):**
   - Term/place bindings: $p \mapsto (\tau, \mu, \omega, \ell_{\text{sec}})$ with mutability $\mu \in \{\text{Let}, \text{Var}\}$, MVS-2A ownership state $\omega \in \{\text{Owned}, \text{Moved}, \text{Borrowed}\}$, and Mode-3 security label $\ell_{\text{sec}} = (c, \iota) \in \{\text{Public}, \text{Secret}\} \times \{\text{Verified}, \text{StaleView}, \text{Untrusted}\}$.
   - Type/row/brand binders with lexical levels: $\alpha : \kappa @ \ell$, $\rho : \text{Row} @ \ell$, `'t : \text{Brand}_{\text{skolem}} @ \ell$ (rigid skolem constants carry their binding depth $\ell \in \mathbb{N}$).
   - Path-sensitive SMT refinement facts $\psi$ (collected from `if`, `when`, `match`, and `design` `must` invariants for M35 flow-SMT arithmetic).
2. **$\Sigma$ (Capability Stack, Ambient Tenant & Global `CoherenceIndex`):**
   - Active lexical scope stack $\sigma_{\text{cap}}$: `DbTx(idemp_k)` (`!CPS` barrier), `CompensateFrame`, `ScopeLease`, `AuditCap`.
   - Ambient tenant brand $\Sigma.\text{brand} \in \{\top_{\text{unbranded}}\} \cup \{\text{Skolem}('t)\}$.
   - Global immutable `CoherenceIndex` $\Sigma.\Theta$: finite map $(\text{EffectId}, \overline{\tau_{\text{norm}}}) \mapsto \text{CoherentImpl}$, verified orphan-clean (`E-COH-ORPHAN`) and overlap-free (`E-COH-OVERLAP`) across all transitive `GFI1 v2` dependencies.
3. **$\Phi$ (Nominal Type, Error-Embedding & Variance Signature Table):**
   - All nominal `type` and `design` definitions with `PkgId` ownership, visibility tier $\text{vis} \in \{\text{private} \sqsubset \text{export(pkg)} \sqsubset \text{export(workspace)} \sqsubset \text{export}\}$, and declaration-site variance map $\Phi.\text{var}(F, i) \in \{\text{Cov}, \text{Contra}, \text{Inv}\}$.
   - Direct nominal error-embedding relation $A \preceq_{\text{embed}} B$ iff nominal sum type $B$ declares arm `| ..A`. The directed graph $G_{\text{embed}} = (\mathcal{T}_{\text{nom}}, \preceq_{\text{embed}})$ is statically verified **acyclic** in `P1.0` (`E-TYP-ERR-EMBED-CYCLE`).
4. **Judgment Outputs $(\tau, \mathcal{E}, \varepsilon, Z)$:**
   - $\tau$: Value type.
   - $\mathcal{E}$: Canonical ACI error union in normal form $\text{nf}(\mathcal{E}) \in \mathcal{P}_{\text{fin}}(\mathcal{T}_{\text{nom}})$ ($\emptyset \equiv \text{Never}$).
   - $\varepsilon$: Ordered Leijen/Remy effect row ($\langle\rangle \mid \langle L \mid \varepsilon \rangle \mid \rho$), where $L \neq \text{Fail}\langle\_\rangle$.
   - $Z$: Execution zone in the chain $Z_A <: Z_B <: Z_C$.

**Core $\lambda_{\text{Gift}}$ v2 Desugaring Isomorphism (Single-Fail-Slot Invariant):**
$$\Gamma; \Sigma; \Phi \vdash_Z e : \tau \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma' \quad \Longleftrightarrow \quad \Gamma; \Sigma; \Phi \vdash_Z e : \tau \mid \langle \text{Fail}\langle \text{nf}(\mathcal{E}) \rangle \mid \varepsilon \rangle \dashv \Gamma'$$
Whereas ordinary effect labels $L \neq \text{Fail}\langle\_\rangle$ preserve ordered LIFO duplicates ($\langle L \mid \langle L \mid \varepsilon \rangle \rangle$), the distinguished 0-shot `Fail` slot is **always merged** via ACI union ($\text{Fail}\langle \mathcal{E}_1 \rangle \oplus \text{Fail}\langle \mathcal{E}_2 \rangle = \text{Fail}\langle \text{nf}(\mathcal{E}_1 \mid \mathcal{E}_2) \rangle$). This prevents duplicate `Fail` labels from breaking commutativity of `! E1 | E2`.

---

### 1.2 Subtyping Rules ($\Phi; \Sigma \vdash \tau_1 <: \tau_2$, $\mathcal{E}_1 <:_{\text{err}} \mathcal{E}_2$, $\varepsilon_1 <:_{\text{row}} \varepsilon_2$)

#### Value, Function, Variance, Typestate & IFC Subtyping

$$\frac{}{\Phi; \Sigma \vdash \tau <: \tau} \;\text{[S-REFL]} \qquad \frac{\Phi; \Sigma \vdash \tau_1 <: \tau_2 \quad \Phi; \Sigma \vdash \tau_2 <: \tau_3}{\Phi; \Sigma \vdash \tau_1 <: \tau_3} \;\text{[S-TRANS]} \qquad \frac{}{\Phi; \Sigma \vdash \text{Never} <: \tau} \;\text{[S-BOT]}$$

$$\frac{
\forall i.\; \Phi; \Sigma \vdash \tau'_i <: \tau_i \qquad \Phi; \Sigma \vdash \tau_{\text{ret}} <: \tau'_{\text{ret}} \qquad \Phi \vdash \mathcal{E} <:_{\text{err}} \mathcal{E}' \qquad \Phi \vdash \varepsilon <:_{\text{row}} \varepsilon' \qquad Z <: Z'
}{
\Phi; \Sigma \vdash (\overline{\tau_i}) \xrightarrow{Z} \tau_{\text{ret}} \;!\; \mathcal{E} \mid \varepsilon \;<\!:\; (\overline{\tau'_i}) \xrightarrow{Z'} \tau'_{\text{ret}} \;!\; \mathcal{E}' \mid \varepsilon'
} \;\text{[S-FN]}$$

$$\frac{
\forall i.\; \begin{cases}
\Phi; \Sigma \vdash \tau_i <: \tau'_i & \text{if } \Phi.\text{var}(F, i) = \text{Cov} \\
\Phi; \Sigma \vdash \tau'_i <: \tau_i & \text{if } \Phi.\text{var}(F, i) = \text{Contra} \\
\tau_i \equiv \tau'_i & \text{if } \Phi.\text{var}(F, i) = \text{Inv}
\end{cases}
}{
\Phi; \Sigma \vdash F\langle \overline{\tau_i} \rangle <: F\langle \overline{\tau'_i} \rangle
} \;\text{[S-CON-VAR]}$$

$$\frac{S_1 \subseteq S_2 \subseteq \mathcal{S}_D \quad S_1 \neq \emptyset}{\Phi; \Sigma \vdash D\langle S_1 \rangle <: D\langle S_2 \rangle} \;\text{[S-TYPESTATE]} \qquad \frac{c_1 \sqsubseteq_C c_2 \quad \iota_2 \sqsubseteq_I \iota_1 \quad \Phi; \Sigma \vdash \tau_1 <: \tau_2}{\Phi; \Sigma \vdash \tau_1^{(c_1, \iota_1)} <: \tau_2^{(c_2, \iota_2)}} \;\text{[S-IFC]}$$

*(Note: Under `[S-CON-VAR]`, `Session<out Role>` satisfies `Session<OrgAdmin> <: Session<Member>` because `RoleSpec` forms a finite hierarchy `SystemAdmin <: OrgAdmin <: Member <: Viewer`; `Session<Member> <: Session<OrgAdmin>` fails with `E-EFF-ROLE-ESCALATION`.)*

#### ACI Error-Union & Nominal Embedding Subtyping ($<:_{\text{err}}$)

Define the recursive atom-extraction function $\text{atoms}_{\Phi}(\mathcal{E})$ (guaranteed terminating because $G_{\text{embed}}$ is acyclic):
$$\text{atoms}_{\Phi}(\text{Never}) = \emptyset, \quad \text{atoms}_{\Phi}(\mathcal{E}_1 \mid \mathcal{E}_2) = \text{atoms}_{\Phi}(\mathcal{E}_1) \cup \text{atoms}_{\Phi}(\mathcal{E}_2)$$
$$\text{atoms}_{\Phi}(\texttt{..}E) = \text{atoms}_{\Phi}(E), \quad \text{atoms}_{\Phi}(N\langle\overline{\tau}\rangle) = \{\text{CanonTag}(N\langle\overline{\tau}\rangle)\} \text{ for nominal } N$$

$$\frac{\text{atoms}_{\Phi}(\mathcal{E}_1) \subseteq \text{atoms}_{\Phi}(\mathcal{E}_2)}{\Phi \vdash \mathcal{E}_1 <:_{\text{err}} \mathcal{E}_2} \;\text{[S-ERR-SUBSET]} \qquad \frac{A \preceq_{\text{embed}} B \quad (\text{unique path in } G_{\text{embed}})}{\Phi \vdash A <:_{\text{err}} B} \;\text{[S-ERR-EMBED]}$$

$$\frac{\forall a \in \text{atoms}_{\Phi}(\mathcal{E}_1).\; \exists! b \in \text{atoms}_{\Phi}(\mathcal{E}_2).\; \Phi \vdash a <:_{\text{err}} b}{\Phi \vdash \mathcal{E}_1 <:_{\text{err}} \mathcal{E}_2} \;\text{[S-ERR-POINTWISE]}$$

> **Critical Design Distinction (`<:_{err}` vs. `Into<Src, Dst>`):**  
> `$<:_{err}$` is strictly structural/embedding subtyping (requiring uniqueness $\exists!$ to prevent diamond ambiguity). User-defined `coherent handle for Into<Src, Dst>` is **NOT** a subtyping rule (it is non-transitive and does not apply under contravariant/covariant type constructors like `Vec<A> <: Vec<B>`). Instead, `Into<Src, Dst>` is applied **solely** as Tier 3 coercion at explicit `?` propagation sites (`[T-TRY]`, Section 2.3).

#### Effect-Row Subtyping & Remy Row Unification

$$\frac{}{\Phi \vdash \varepsilon <:_{\text{row}} \varepsilon} \;\text{[S-ROW-REFL]} \qquad \frac{\Phi \vdash \varepsilon_1 <:_{\text{row}} \varepsilon_2}{\Phi \vdash \varepsilon_1 <:_{\text{row}} \langle L \mid \varepsilon_2 \rangle} \;\text{[S-ROW-WEAKEN]} \qquad \frac{L_1 <:_{\text{cap}} L_2 \quad \Phi \vdash \varepsilon_1 <:_{\text{row}} \varepsilon_2}{\Phi \vdash \langle L_1 \mid \varepsilon_1 \rangle <:_{\text{row}} \langle L_2 \mid \varepsilon_2 \rangle} \;\text{[S-ROW-CONG]}$$
where $L_1 <:_{\text{cap}} L_2$ holds for covariant capabilities (`Session<OrgAdmin> <:_{cap} Session<Member>`).

**Remy Scoped Effect-Row Unification (`~_row`):**
$$\frac{}{\langle\rangle \sim_{\text{row}} \langle\rangle \;\leadsto\; \emptyset} \;\text{[U-ROW-EMPTY]} \qquad \frac{\rho \notin \text{ftv}(\varepsilon)}{\rho \sim_{\text{row}} \varepsilon \;\leadsto\; [\rho \mapsto \varepsilon]} \;\text{[U-ROW-VAR]}$$

$$\frac{L_1 \sim L_2 \;\leadsto\; \theta_1 \qquad \theta_1(\varepsilon_1) \sim_{\text{row}} \theta_1(\varepsilon_2) \;\leadsto\; \theta_2}{\langle L_1 \mid \varepsilon_1 \rangle \sim_{\text{row}} \langle L_2 \mid \varepsilon_2 \rangle \;\leadsto\; \theta_2 \circ \theta_1} \;\text{[U-ROW-HEAD]}$$

$$\frac{
\begin{array}{c}
\text{head}(L_1) \neq \text{head}(L_2) \qquad \rho_{\text{fresh}} \text{ fresh} \\
\varepsilon_1 \sim_{\text{row}} \langle L_2 \mid \rho_{\text{fresh}} \rangle \;\leadsto\; \theta_1 \qquad \theta_1(\varepsilon_2) \sim_{\text{row}} \langle \theta_1(L_1) \mid \theta_1(\rho_{\text{fresh}}) \rangle \;\leadsto\; \theta_2
\end{array}
}{\langle L_1 \mid \varepsilon_1 \rangle \sim_{\text{row}} \langle L_2 \mid \varepsilon_2 \rangle \;\leadsto\; \theta_2 \circ \theta_1} \;\text{[U-ROW-SWAP]}$$

If $\rho \in \text{ftv}(\varepsilon)$ during `[U-ROW-VAR]`, unification aborts with **`E-EFF-RECURSIVE-ROW`**. Because `[U-ROW-HEAD]` fires strictly before `[U-ROW-SWAP]` whenever $\text{head}(L_1) = \text{head}(L_2)$, duplicate labels $\langle L \mid \langle L \mid \varepsilon \rangle \rangle$ unify innermost-first (preserving LIFO handler order) while distinct labels commute freely.

---

### 1.3 Core Declarative & Bidirectional Typing Rules

#### Core Expression Rules

$$\frac{
\Gamma; \Sigma; \Phi \vdash_{Z'} e : \tau' \;!\; \mathcal{E}' \mid \varepsilon' \dashv \Gamma' \qquad \Phi; \Sigma \vdash \tau' <: \tau \quad \Phi \vdash \mathcal{E}' <:_{\text{err}} \mathcal{E} \quad \Phi \vdash \varepsilon' <:_{\text{row}} \varepsilon \quad Z' <: Z
}{
\Gamma; \Sigma; \Phi \vdash_Z e : \tau \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'
} \;\text{[T-SUB]}$$

$$\frac{
\Gamma; \Sigma; \Phi \vdash_Z e : \tau_{\text{err}} \;!\; \mathcal{E}_1 \mid \varepsilon \dashv \Gamma' \qquad \Phi \vdash \tau_{\text{err}} \text{ nominal or error union}
}{
\Gamma; \Sigma; \Phi \vdash_Z \text{fail } e : \text{Never} \;!\; \text{nf}(\mathcal{E}_1 \mid \tau_{\text{err}}) \mid \varepsilon \dashv \Gamma'
} \;\text{[T-FAIL]}$$

$$\frac{
\begin{array}{c}
\Gamma; \Sigma; \Phi \vdash_Z e : \tau \;!\; \mathcal{E}_{\text{src}} \mid \varepsilon \dashv \Gamma' \\
\forall a \in \text{atoms}_{\Phi}(\mathcal{E}_{\text{src}}).\; \Phi; \Sigma.\Theta \vdash_{\text{lift}} a \leadsto_{\text{unique}} \mathcal{E}_{\text{ret}}
\end{array}
}{
\Gamma; \Sigma; \Phi \vdash_Z e\texttt{?} : \tau \;!\; \mathcal{E}_{\text{ret}} \mid \varepsilon \dashv \Gamma'
} \;\text{[T-TRY]}$$
*(where $\vdash_{\text{lift}}$ is the deterministic 3-tier per-atom resolution defined in Section 2.3).*

$$\frac{
\begin{array}{c}
\Gamma; \Sigma; \Phi \vdash_Z e_1 : \tau \;!\; \mathcal{E}_1 \mid \varepsilon_1 \dashv \Gamma_1 \\
\forall i \in \{1..k\}.\; \Phi \vdash p_i \text{ disambiguated against } \mathcal{E}_1 \quad (\text{else } \texttt{E-TYP-AMBIGUOUS-VARIANT} \text{ / } \texttt{W-TYP-UNREACHABLE-CATCH-ARM}) \\
\forall i \in \{1..k\}.\; \Gamma_1, \text{binds}(p_i); \Sigma; \Phi \vdash_Z h_i : \tau \;!\; \mathcal{E}_{h,i} \mid \varepsilon_{h,i} \dashv \Gamma'_i \\
\mathcal{E}_{\text{cov}} = \text{MarangetExhaustive}(\overline{p_i}, \mathcal{E}_1) \qquad \mathcal{E}_{\text{res}} = \text{nf}\!\left((\text{atoms}_{\Phi}(\mathcal{E}_1) \setminus \mathcal{E}_{\text{cov}}) \cup \bigcup_i \text{atoms}_{\Phi}(\mathcal{E}_{h,i})\right)
\end{array}
}{
\Gamma; \Sigma; \Phi \vdash_Z e_1 \text{ catch } \{ \overline{p_i \Rightarrow h_i} \} : \tau \;!\; \mathcal{E}_{\text{res}} \mid (\varepsilon_1 \sqcup \bigsqcup_i \varepsilon_{h,i}) \dashv \Gamma_1
} \;\text{[T-CATCH-NARROW]}$$

#### Coherent Handle Resolution (`[T-COH-RESOLVE]`) & Purity Check (`[T-COH-DECL]`)

$$\frac{
\begin{array}{c}
(E\langle \overline{\tau_i} \rangle \mapsto \text{impl}) \in \Sigma.\Theta \qquad \text{OrphanOk}(\Phi, P_{\text{impl}}, E, \overline{\tau_i}) \qquad \text{NoOverlap}(\Sigma.\Theta, E, \overline{\tau_i}) \\
\forall i.\; \neg\text{contains\_err\_union}(\tau_i) \quad (\text{else } \texttt{E-COH-ERR-UNION-TARGET}) \\
\Gamma; \Sigma; \Phi \vdash_Z \overline{\text{arg}_j} : \text{sig}(\text{impl}.\text{op}) \dashv \Gamma'
\end{array}
}{
\Gamma; \Sigma; \Phi \vdash_Z \text{resolve } E\langle \overline{\tau_i} \rangle.\text{op}(\overline{\text{arg}_j}) : \tau_{\text{ret}} \;!\; \mathcal{E}_{\text{op}} \mid \varepsilon \dashv \Gamma'
} \;\text{[T-COH-RESOLVE]}$$

$$\frac{
\text{NonCps}(E) \qquad \forall m \in \text{methods}(H).\; \Gamma_m; \Sigma[\sigma_{\text{cap}} := \emptyset]; \Phi \vdash_{Z_A} \text{body}(m) \Leftarrow (\tau_m, \mathcal{E}_m, \langle\rangle, Z_A)
}{
\Sigma; \Phi \vdash \text{coherent handle } \langle\overline{\alpha}\rangle \text{ for } E\langle\overline{\tau}\rangle \{ H \} \text{ ok}
} \;\text{[T-COH-DECL]}$$
*(Exception: `Codec<T>` permits `E_m = CodecErr`; all other coherent contracts enforce `E_m = Never`, `with <>`, and `!CPS` via `E-COH-IMPURE-HANDLER`.)*

#### Bidirectional Algorithmic Rules (`⇒` Synthesis & `⇐` Checking)

| Rule | Judgment | Constraints Emitted / Action |
| :--- | :--- | :--- |
| **`[BI-SUB]`** | $\Gamma; \Sigma; \Phi \vdash e \Leftarrow (\tau_2, \mathcal{E}_2, \varepsilon_2, Z_2)$ | Synthesize $e \Rightarrow (\tau_1, \mathcal{E}_1, \varepsilon_1, Z_1)$; emit $\{\tau_1 <: \tau_2,\; \mathcal{E}_1 <:_{\text{err}} \mathcal{E}_2,\; \varepsilon_1 \sim_{\text{row}} \langle\dots \mid \varepsilon_2\rangle,\; Z_1 <: Z_2\}$. |
| **`[BI-LAM-CHK]`** | $\Gamma; \Sigma; \Phi \vdash (x \Rightarrow e) \Leftarrow ((\tau_x)\xrightarrow{Z}\tau_r ! \mathcal{E} \mid \varepsilon, \text{Never}, \langle\rangle, Z_A)$ | Bind $x : (\tau_x, \text{Let}, \text{Owned})$ at current level $\ell$; check $e \Leftarrow (\tau_r, \mathcal{E}, \varepsilon, Z)$. |
| **`[BI-LAM-SYN]`** | $\Gamma; \Sigma; \Phi \vdash (x \Rightarrow e) \Rightarrow ((\alpha)\xrightarrow{\zeta}\tau_r ! \epsilon \mid \rho, \text{Never}, \langle\rangle, Z_A)$ | Allocate fresh metavariables $\alpha, \epsilon, \rho, \zeta$ at level $\ell$; synthesize $e$. |
| **`[BI-DOT-VAR]`** | $\Gamma; \Sigma; \Phi \vdash \texttt{.}K(\overline{e_i}) \Leftarrow (\tau_{\text{exp}}, \mathcal{E}, \varepsilon, Z)$ | Emit $\text{HasVariant}(\tau_{\text{exp}}, K, \overline{\tau_i})$. If $\tau_{\text{exp}}$ is an error union, require **exact unique match** across $\text{atoms}_{\Phi}(\tau_{\text{exp}})$ (`E-TYP-AMBIGUOUS-VARIANT`). |
| **`[BI-PIPE]`** | $\Gamma; \Sigma; \Phi \vdash (e_0 \texttt{ |> } f_1 \texttt{ |> } \dots \texttt{ |> } f_n) \Leftarrow (\tau_{\text{exp}}, \mathcal{E}_{\text{exp}}, \varepsilon_{\text{exp}}, Z_{\text{exp}})$ | Forward-synthesize $e_0 \Rightarrow \tau_0 \to \dots \to \tau_{n-1}$; backward-check terminal $f_n(\tau_{n-1}) \Leftarrow (\tau_{\text{exp}}, \mathcal{E}_{\text{exp}}, \varepsilon_{\text{exp}}, Z_{\text{exp}})$. |
| **`[BI-YIELD]`** | $\Gamma; \Sigma; \Phi \vdash_{Z_B} \text{yield}(e) \Rightarrow (\tau_{\text{res}}, \mathcal{E}, \langle \text{Yield}\langle\tau_y\rangle \mid \varepsilon \rangle, Z_B)$ | Require $\text{DbTx} \notin \Sigma$ (`E-EFF-CPS-IN-NONCPS`), require $\forall x \in \text{frame\_locals}(p).\; \neg\text{contains\_err\_union}(\Gamma(x))$ (`E-CPS-ERR-UNION-LIVE-ACROSS-YIELD`), and apply $\text{decay}(\Gamma)$ (`StaleView`). |

---

## 2. Adversarial Collision A: ACI Error Unions $\times$ `GFI1 v2` $\times$ `SchemaLens` $\times$ `Into` $\times$ `PersistedCps`

### 2.1 Canonical Structural Sorting & Dual-Domain Cryptographic ABI Hashing

To guarantee that reordering `export fn f() -> T ! E1 | E2` to `export fn f() -> T ! E2 | E1` is **100% ABI-identical** and triggers **zero** Salsa recompilation, we define a single deterministic canonical representation used by both Wall 2 (`GFI1 v2`, SHA-256) and Wall 1 (`P7` codegen, BLAKE3):

#### Step 1: Canonical Nominal Tag (`CanonTag`)
Before sorting or hashing, `P1.0` expands all `type` aliases and evaluates all associated constants (`C::SCALE` $\to$ `2u8`, `Str<M + N>` $\to$ `Str<64>`). Every atomic nominal error type $A$ maps to its immutable **Canonical Nominal Tag**:
$$\text{CanonTag}(A) \triangleq \big(\text{PkgId}_{\text{canon}}(A),\; \text{ModPath}(A),\; \text{ItemName}(A),\; [\text{CanonTag}(\tau_1), \dots, \text{CanonTag}(\tau_k)],\; [\text{ConstEnc}(c_1), \dots]\big)$$
- **Alias-Invariance:** Local `use db.Timeout as DbTo` resolves to the exact defining `(PkgId_canon, ModPath, ItemName)`.
- **Phantom-Preservation:** Phantom type arguments (`Usd` vs. `Eur` in `Err<Usd>` vs. `Err<Eur>`) are **preserved** in `CanonTypeArgs` so distinct generic instantiations never collide.
- **Deterministic Byte Encoding $\text{enc}_{\text{TLV}}(\text{CanonTag}(A))$:**
  ```text
  CanonTagBytes ::=
    0x10                                  // TAG_NOMINAL_ATOM
    | u32_le(len(pkg_canon)) | utf8(pkg_canon)    // e.g. "std@1" or "acme.pay@2"
    | u32_le(len(mod_path))  | utf8(mod_path)     // e.g. "std.db"
    | u32_le(len(item_name)) | utf8(item_name)    // e.g. "Timeout"
    | u16_le(num_type_args)  | CanonTagBytes*     // recursive canonical type args
    | u16_le(num_const_args) | ConstAtomBytes*    // exact typed const values (u8/i64/str)
  ```

#### Step 2: Canonical Normal Form $\text{nf}(\mathcal{E})$ & `GFI1 v2` Wire Encoding
1. Compute the finite set $S = \text{atoms}_{\Phi}(\mathcal{E})$ (deduplicated by `CanonTagBytes` equality).
2. Sort $S$ strictly ascending by unsigned byte-lexicographic order on `CanonTagBytes`: $b_1 <_{\text{lex}} b_2 <_{\text{lex}} \dots <_{\text{lex}} b_m$.
3. Encode in `GFI1 v2` Section `0x0001 TYPE_EFFECT_TABLE`:
   - If $m = 0$: emit `TAG_NEVER = 0x00`.
   - If $m = 1$: emit $b_1$ directly (no union wrapper).
   - If $m \ge 2$: emit `TAG_ERR_UNION = 0x09 | u16_le(m) | b_1 | b_2 | ... | b_m`.

#### Step 3: Dual-Domain Cryptographic Hashing (`HC-03` / `HC-09` Compliance)
| Consumer | Hash Algorithm | Domain Separator (Prefix-Free) | Input Bytes | Purpose |
| :--- | :---: | :--- | :--- | :--- |
| **`GFI1 v2` Section `0x0001`** (Wall 2 / Salsa) | **SHA-256** | `"GIFT:IFACE:TYPE_EFFECT:V2\0"` | Full canonical Section `0x0001` bytes (containing `TAG_ERR_UNION`) | 4-Hash Salsa early cutoff (`type_effect_hash`); Wall 2 `{syn, sha2}` clean. |
| **`P7` Rust Enum Symbol** (`gift-codegen-rust`) | **BLAKE3** | `"GIFT:ERR_UNION:V1\0"` | `0x09 \| u16_le(m) \| b_1 \| ... \| b_m` | Deterministic Rust enum name `__GiftErrU_<16hex>` (`#[repr(u8)]`, `V0..V_{m-1}` in exact sorted order). |

**Theorem A.1 (Order-Invariant ABI & Zero-Recompilation):**  
For any two error-union expressions $\mathcal{E}, \mathcal{E}'$ with $\text{atoms}_{\Phi}(\mathcal{E}) = \text{atoms}_{\Phi}(\mathcal{E}')$ (e.g., `E1 | E2`, `E2 | E1`, `E1 | E2 | E1`, `(E2 | Never) | E1`):
1. $\text{enc}_{\text{0x0001}}(\mathcal{E}) = \text{enc}_{\text{0x0001}}(\mathcal{E}')$ bit-for-bit.
2. `type_effect_hash` (SHA-256) is **identical** $\implies$ Salsa triggers **zero** downstream package or module recompilation.
3. `__GiftErrU_<16hex>` (BLAKE3) and its `#[repr(u8)]` discriminant assignment (`V0` $\leftrightarrow b_1$, $\dots$, `V_{m-1}` $\leftrightarrow b_m$) are **identical** $\implies$ 100% binary ABI identity across crates. $\blacksquare$

---

### 2.2 Nominal Tag Identity & `catch` Disambiguation for Colliding Names & Generic Instantiations

#### Adversarial Case 1: Unqualified Name Collision (`db.Timeout | http.Timeout`)
- **Tag Identity:** `CanonTag(db.Timeout) = ("acme.db@1", "db", "Timeout", [], [])` $\neq$ `CanonTag(http.Timeout) = ("acme.http@1", "http", "Timeout", [], [])`. Both remain distinct variants (`V0`, `V1`) in `__GiftErrU_<hash>`.
- **Disambiguation:**
  ```gift
  // REJECTED -> E-TYP-AMBIGUOUS-VARIANT (matches both db.Timeout and http.Timeout):
  op() catch { Timeout(ms) => ... }
  op() catch { .Timeout(ms) => ... }

  // ACCEPTED (qualified path or typed binding):
  op() catch {
      db.Timeout(ms) => retry_db(ms)
      http.Timeout(ms) => retry_http(ms)
  }
  ```

#### Adversarial Case 2: Same-Generic Instantiations (`Err<Usd> | Err<Eur>`)
- **Tag Identity:** `CanonTag(Err<Usd>)` contains `CanonTag(Usd)` in `CanonTypeArgs`, which differs byte-for-byte from `CanonTag(Err<Eur>)`. Even though `Currency` is a zero-sized phantom type erased in `P3.5`, `P1.0`–`P2.0` retains `CanonTypeArgs` in `CanonTag`, assigning `Err<Usd>` and `Err<Eur>` distinct discriminants (`V0`, `V1`)!
- **Disambiguation:**
  ```gift
  // REJECTED -> E-TYP-AMBIGUOUS-VARIANT (matches both Err<Usd> and Err<Eur>):
  settle() catch { Err.Overdraft(x) => ... }
  settle() catch { .Overdraft(x) => ... }

  // ACCEPTED Form 1 (Explicit type-argument constructor pattern — O(N) via failed_lt):
  settle() catch {
      Err<Usd>.Overdraft(amt) => cover_usd(amt)
      Err<Eur>.Overdraft(amt) => cover_eur(amt)
  }

  // ACCEPTED Form 2 (Typed catch-arm binding):
  settle() catch {
      e: Err<Usd> => handle_usd_err(e)
      e: Err<Eur> => handle_eur_err(e)
  }
  ```

#### Complete 4-Case `catch` Pattern Resolution Matrix
| Pattern Form in `catch` | Resolution Domain in $\text{atoms}_{\Phi}(\mathcal{E}_1)$ | Uniqueness Requirement | On Violation |
| :--- | :--- | :--- | :--- |
| **`x: TypeRef`** | Exact `CanonTag(TypeRef)` | Must exist in $\text{atoms}_{\Phi}(\mathcal{E}_1)$ | `W-TYP-UNREACHABLE-CATCH-ARM` |
| **`Path<Args>.Variant(...)`** | Exact `CanonTag(Path<Args>)` | Must exist in $\text{atoms}_{\Phi}(\mathcal{E}_1)$ and define `Variant` | `W-TYP-UNREACHABLE-CATCH-ARM` / `E-TYP-UNKNOWN-VARIANT` |
| **`Path.Variant(...)`** (unparameterized) | All $a \in \text{atoms}_{\Phi}(\mathcal{E}_1)$ matching `Path` | Must match **exact 1** instantiation $a$ | `E-TYP-AMBIGUOUS-VARIANT` (if $\ge 2$) |
| **`.Variant(...)`** (dot-shorthand) | All $a \in \text{atoms}_{\Phi}(\mathcal{E}_1)$ defining `Variant` | Must match **exact 1** atom $a$ | `E-TYP-AMBIGUOUS-VARIANT` (if $\ge 2$) |

---

### 2.3 `?` Widening $\times$ `..SubErr` Embedding $\times$ Unique-Wrapper `Into<Src, Dst>` Lifting

When typechecking `e?` where $e : \tau \;!\; \mathcal{E}_{\text{src}}$ inside a context expecting error ceiling $\mathcal{E}_{\text{dst}}$, `P1.0` resolves **each atom $a \in \text{atoms}_{\Phi}(\mathcal{E}_{\text{src}})$ independently** via a strict 3-tier priority cascade:

```text
resolve_try_atom(a, E_dst, Φ, Θ):
  // Tier 1: Direct ACI Structural Identity (Zero-Cost Discriminant Map)
  if a ∈ atoms_Φ(E_dst):
      return Coerce::DirectTagMap(a -> a)

  // Tier 2: Unique Nominal `..SubErr` Embedding Path in G_embed
  embed_hits = { (b, paths(a ->+ b)) | b ∈ atoms_Φ(E_dst), a ⪯_embed+ b }
  if |embed_hits| == 1 and |only_hit.paths| == 1:
      return Coerce::EmbedLift(only_hit.path)
  if |embed_hits| >= 2 or (|embed_hits| == 1 and |only_hit.paths| >= 2):
      emit E-TYP-AMBIGUOUS-ERR-LIFT(a, embed_hits)

  // Tier 3: Unique Non-Reflexive `coherent handle for Into<a, b>`
  into_hits = { b ∈ atoms_Φ(E_dst) | (Into<a, b> ↦ impl) ∈ Θ and a != b }
  if |into_hits| == 1:
      return Coerce::IntoCall(impl)
  if |into_hits| >= 2:
      emit E-TYP-AMBIGUOUS-ERR-LIFT(a, into_hits)

  // No match in any tier
  emit E-TYP-MISMATCH(unhandled_atom = a, expected = E_dst)
```

**Three Hard Coherence Locks on `?` Lifting:**
1. **Tier 1 Shields Against `Into` Shadowing:** If `DbErr` is already in `E_dst = DbErr | BillingErr`, `DbErr?` ALWAYS maps directly to `DbErr` (Tier 1), even if `coherent handle for Into<DbErr, BillingErr>` is in scope!
2. **No Transitive `Into` Chaining:** `Into<A, B>` + `Into<B, C>` never synthesizes `A -> C` automatically. Authors must explicitly add `Into<A, C>` or map via `catch`.
3. **Ban on Anonymous Unions as `coherent handle` Targets (`E-COH-ERR-UNION-TARGET`):** `coherent handle for Into<A | B, C>` or `coherent handle for Display<A | B>` is statically forbidden. Coherent handles operate exclusively on nominal types, keeping `CoherenceIndex` Robinson unification strictly first-order and preserving open-world coherence.

---

### 2.4 `PersistedCps<S>` (`GSP2`) & `SchemaLens` Interaction

**The Hidden `PersistedCps` Leak:**  
Doc 30 §3.4 rightly forbids anonymous error unions in `design` fields and `Codec` wire types (`E-TYP-ERR-UNION-NON-WIRE`). However, a `Z_B` durable workflow can store an error union in a local variable (`let r: Result<Receipt, PayErr | DbErr> = ...`) and then execute a `PersistedCps` `yield` (e.g., `Events.await_approval(id)`). Because `r` is in `frame_locals(p) = live_in*(b_res) \ {r}`, `PersistedCps` would have to serialize `__GiftErrU_<hash>` into the `GSP2` checkpoint blob. On a subsequent rolling deploy `N -> N+1`, adding a new error `AuthErr` to an internal helper would shift the sorted `u8` discriminants (`V0 -> V1`), silently corrupting in-flight `GSP2` frames and breaking **Axiom A2**!

**Locked Rules (`CPS-ERR-UNION-1` & `LENS-ERR-1`):**
1. **`!Persist` Liveness Barrier (`E-CPS-ERR-UNION-LIVE-ACROSS-YIELD`):** Define recursively:
   $$\text{contains\_err\_union}(\tau) \iff \tau = (A \mid B) \lor \exists \tau' \in \text{subtypes}(\tau).\; \text{contains\_err\_union}(\tau')$$
   At every `PersistedCps` yield point $p$, `P2.0` verifies $\forall x \in \text{frame\_locals}(p).\; \neg\text{contains\_err\_union}(\Gamma(x))$. If violated, compilation fails with **`E-CPS-ERR-UNION-LIVE-ACROSS-YIELD`**, offering a quick-fix to either handle/narrow `x` before `yield` or convert `x` into a nominal `export type` with stable `#N` wire tags.
2. **`SchemaLens<Old, New>` Isolation (`LENS-ERR-1`):** `SchemaLens` handles operate exclusively on persisted nominal wire types (`#N` tags + `schema.lock` Section `0x0005`) inside `Z_A` (`!CPS`, `Pure`). Because anonymous unions are excluded from `design` fields, `Codec`, and `GSP2` `frame_locals(p)`, internal error-union refactors are **100% invisible** to `schema_compat_hash` and `frame_schema_hash`.

---

## 3. Adversarial Collision D: Private-Helper Inference $\times$ Mutual Recursion SCCs $\times$ Polymorphic Recursion Ban $\times$ `coherent handle`

### 3.1 Exact SCC Inference Algorithm (`P1.0`–`P1.5`)

Given a module $M$, `gift-check` executes 4 deterministic phases strictly contained within $M$:

```text
Algorithm: InferModulePrivateSCCs(M, Δ_imported, Φ, Θ)
--------------------------------------------------------
Phase A (Immutable Boundary Registration):
  1. Register all `export`, `export(workspace)`, `export(pkg)` fn/design/on/effect signatures
     from M and imported GFI1 v2 / ModuleSkeletons into Γ_0.
  2. Reject any `export*` fn with omitted param type, non-Unit return, non-Never error,
     or non-pure effect row with `E-TYP-EXPORT-SIG-REQUIRED` (MachineApplicable fix).
  3. Validate G_embed acyclicity (`E-TYP-ERR-EMBED-CYCLE`) and register coherent impls in Θ.

Phase B (Intra-Module Private Call Graph & Tarjan SCC):
  4. Build G_priv(M) = (V_priv, E_priv) where V_priv = all private `fn`s in M,
     and (u -> v) ∈ E_priv iff u's body syntactically references v.
  5. Compute Tarjan SCCs [C_1, C_2, ..., C_k] in reverse topological order (leaves first).

Phase C (Per-SCC Constraint Generation & Fixed-Point Solving):
  For each SCC C_i in [C_1, ..., C_k]:
    6. Set lexical level ℓ_scc = 1.
       For each f ∈ C_i:
         - If f has explicit generic params <T_1..T_m>, bind T_j as rigid within f's body
           and enqueue C_i for P1.5 G_param polymorphic-recursion check (`E-TYP-POLY-RECURSION`).
         - For each unannotated slot of f, allocate fresh hash-consed metavariable at level ℓ_scc:
           α_{f,j} (param), β_f (return), ε_f (bitset = ∅), ρ_f (open row tail), ζ_f (= Z_A).
    7. Run bidirectional constraint generation (`⇒` / `⇐`) over all f ∈ C_i simultaneously:
         - Recursive calls f -> g (g ∈ C_i):
           * If g is unannotated: unify MONOMORPHICALLY against g's metavariables (α_g, β_g, ε_g, ρ_g, ζ_g).
           * If g has explicit <T>: instantiate g's explicit type params, unify ε_g/ρ_g/ζ_g monomorphically,
             and record parameter-flow edges in G_param(C_i).
         - Calls to upstream SCCs C_j (j < i) or `export*` fns: instantiate their ∀-scheme at level ℓ_scc.
         - Coherent contract ops (e.g., `==`, `<`, `?` Tier 3): emit deferred `Coherent(E<τ_args>)`.
    8. Solve constraints C(C_i) to fixed point:
         (a) HM Type Unification (union-find on hash-consed DAG, level-aware occurs-check
             -> `E-TYP-INFINITE-TYPE` / `E-EFF-TENANT-BRAND-MISMATCH`).
         (b) Remy Effect-Row Unification (`[U-ROW-*]`, strict occurs-check -> `E-EFF-RECURSIVE-ROW`).
         (c) Error-Union Worklist Fixed Point: iterate bitset OR `ε_v |= ε_u | E_local(v)`
             (applying `[T-CATCH-NARROW]` set-difference masks) until convergence.
         (d) Zone Chain Fixed Point: `ζ_v = max(ζ_v, ζ_u, Z_local(v))` over Z_A <: Z_B <: Z_C.
         (e) Non-CPS Barrier Check: for every `NonCps(ρ)` constraint (from `Db.tx`),
             verify `Yield<_> ∉ solved(ρ)` (`E-EFF-CPS-IN-NONCPS`).

Phase D (Generalization, Row Closure & Coherent Evidence Discharge):
    9. For each deferred `Coherent(E<τ_args>)` in C_i:
         - If τ_args are ground: resolve in Θ (`E-COH-MISSING-IMPL` if absent).
         - If τ_args contain free metavariables α at level ≥ ℓ_scc: retain as qualified
           bound `α : E` on the generalized scheme.
   10. Generalize all free metavariables at level ≥ ℓ_scc NOT mentioning any rigid skolem `'t`:
         - Generalize free α, HOF row tails ρ_hof, HOF error vars ε_hof, and ambient brand `'t_poly`.
         - Close unused non-HOF open row tail ρ_f := ⟨⟩; canonicalize ε_f := nf(ε_f).
         - Emit `E-TYP-AMBIGUOUS-INFER` for unconstrained non-generalizable metavars
           (e.g., unused `Vec.new()`, unscaled `{dec}`, or unresolved field projection `x.f`).
   11. If C_i contains explicit generics and |E_priv(C_i)| > 0, run P1.5 G_param positive-cycle
       check (`E-TYP-POLY-RECURSION`).
```

### 3.2 Proof of Polynomial Termination & Zero Exponential Row Blowup

**Theorem D.1 (Polynomial Complexity & Zero Row Blowup):**  
Let $N$ be the AST size of module $M$, $|\mathcal{A}_M| \le N$ the number of distinct nominal error atoms referenced in $M$, and $L_i$ the total number of effect-label occurrences in SCC $C_i$. Then `InferModulePrivateSCCs` terminates in strictly polynomial time:
$$T(M) = O\!\left(N \cdot \alpha(N) + \sum_{i=1}^k L_i^2 + |E_{\text{priv}}| \cdot \frac{|\mathcal{A}_M|}{64} + |V_{\text{Gparam}}| \cdot |E_{\text{Gparam}}|\right)$$
and never suffers exponential row blowup.

*Proof:*
1. **Tarjan SCC:** Runs in $O(|V_{\text{priv}}| + |E_{\text{priv}}|)$ time.
2. **Zero Type-Tree Blowup:** All types are stored as hash-consed DAG nodes in an arena (never expanded to trees during unification). Union-find with union-by-rank and path compression processes $O(N)$ type equations in $O(N \cdot \alpha(N))$ time. (Pathological nested let-polymorphism across $d$ sequential SCCs is additionally bounded by `[limits.typecheck].max_inferred_type_nodes`, preventing adversarial $O(2^d)$ Hindley–Milner type-size pathology.)
3. **Zero Exponential Row Blowup:** Within SCC $C_i$, each $f \in C_i$ creates at most **one** row tail variable $\rho_f$. Because recursive calls within $C_i$ unify monomorphically against $\rho_g$ (zero fresh row instantiation inside cycles) and `[U-ROW-VAR]` enforces $\rho \notin \text{ftv}(\varepsilon)$ (`E-EFF-RECURSIVE-ROW`), no cycle can generate unbounded duplicate labels (e.g., `fn r() { perform L(); r() }` unifies $\langle L \mid \rho_r \rangle \sim_{\text{row}} \rho_r$, which is normalized to a single `L` in the idempotent capability set or rejected if cyclic). Every Remy swap `[U-ROW-SWAP]` strictly reduces the multiset of unmatched head labels, bounding total swaps in $C_i$ by $O(L_i^2)$.
4. **Error-Union & Zone Fixed Points:** The error-union lattice $(\mathcal{P}(\mathcal{A}_M), \subseteq, \cup, \emptyset)$ has height $|\mathcal{A}_M|$. Each node's bitset grows monotonically at most $|\mathcal{A}_M|$ times; with 64-bit word-parallel OR, worklist propagation takes $O(|E_{\text{priv}}| \cdot |\mathcal{A}_M| / 64)$. The zone chain $Z_A <: Z_B <: Z_C$ has height 2, converging in $\le 2$ passes.
5. **Polymorphic Recursion Check (`P1.5`):** Bellman-Ford / nested Tarjan on $G_{\text{param}}(C_i)$ runs in $O(|V_{\text{Gparam}}| \cdot |E_{\text{Gparam}}|)$.

Summing all phases yields a strict polynomial bound. $\blacksquare$

### 3.3 Interaction with `coherent handle` Evidence Resolution

- **No Inferred Coherent Handles:** Every `coherent handle` implements a declared `effect` signature (checked via `[T-COH-DECL]` under `with <>`, `!CPS`, `Pure`), so coherent handle bodies never participate in private SCC inference.
- **Bound Lifting on Polymorphic Private Helpers:** If a private helper `fn same(a, b) { a == b }` invokes `Eq.eq(a, b)` on unannotated parameters, `Coherent(Eq<?α>)` is deferred until Phase D. Because `?α` remains unconstrained at level $\ge \ell_{\text{scc}}$, Phase D generalizes `same` to:
  $$\text{same} : \forall \alpha : \text{Eq}.\; (\alpha, \alpha) \xrightarrow{Z_A} \text{Bool}$$
  At every call site `same(x, y)` with concrete `T`, `P1.5` resolves `Eq<T>` in $\Sigma.\Theta$ and `P3.5` monomorphizes and erases the evidence to **0% vtable overhead**.

### 3.4 Escape & Skolemization Rules for Unexported Types & Rank-2 `'t`-Branded Types

#### Rule 1: Unexported Type Containment (`E-VIS-PRIVATE-TYPE-IN-EXPORT`)
A `private fn` may freely infer types mentioning module-private `type`s. However, for every `export*` declaration $f$ (and whenever a user applies the `E-TYP-EXPORT-SIG-REQUIRED` promotion quick-fix), `P1.0` enforces:
$$\forall \tau_{\text{nom}} \in \text{NominalTypes}(\text{Sig}(f)).\quad \text{vis}(\tau_{\text{nom}}) \sqsupseteq \text{vis}(f)$$
Violations are rejected with **`E-VIS-PRIVATE-TYPE-IN-EXPORT`** (listing the private type and offering `export type` or `opaque` wrapper promotion).

#### Rule 2: Level-Based Rank-2 `'t` Skolemization & Non-Escape (`SKOLEM-PRIV-1..3`)
Every `auth_scope` or `impersonate` block increments the lexical level $\ell \mapsto \ell + 1$ and introduces a fresh rigid skolem constant `'t_0 : \text{Brand}_{\text{skolem}} @ (\ell + 1)`.

1. **`SKOLEM-PRIV-1` (Top-Level Private Helper Brand Polymorphism):**  
   A top-level `private fn` outside `auth_scope` (at $\ell = 1$) that calls `Tenant`-effectful operations or constructs `Query<'t, Row, B>` does not capture any rigid skolem. Phase D generalizes its brand variable to a Rank-1 universal $\forall 't : \text{Brand}.\; (\dots) \to \dots \text{ with } \langle \text{Tenant}\langle 't \rangle \mid \dots \rangle$. When called inside `auth_scope` at $\ell = 2$, `'t` instantiates to rigid `'t_0`.
2. **`SKOLEM-PRIV-2` (Level-Checked Skolem Non-Escape for Local Closures & Metavariables):**  
   During unification $\alpha @ \ell_\alpha \sim \tau$, `gift-check` enforces the **Level Invariant**:
   $$\forall \text{Skolem}('t @ \ell_t) \in \text{ftv}(\tau).\quad \ell_t \le \ell_\alpha$$
   If $\ell_t > \ell_\alpha$ (e.g., an outer `var out = Option.None` at $\ell = 1$ attempts to receive a `Query<'t_0, Row, B>` created inside `auth_scope` at $\ell = 2$), unification immediately fails with **`E-EFF-TENANT-BRAND-MISMATCH`**. Furthermore, rigid skolems `'t_0` are **never** generalized in Phase D and **never** unify with any distinct skolem `'t_1`.
3. **`SKOLEM-PRIV-3` (Branded Error-Union Escape Firewall):**  
   At the exit of `auth_scope` / `impersonate`, `[TEN-AUTH-1]` verifies:
   $$'t_0 \notin \text{ftv}(\tau_{\text{out}}) \cup \text{ftv}(\mathcal{E}_{\text{out}})$$
   Thus, if an inferred private helper raises a `'t`-branded error (`fail TenantScopedErr<'t>(...)`), it **cannot** escape `auth_scope` via `?` — the caller must handle and erase the brand inside `catch` before exiting `auth_scope` (`E-EFF-TENANT-BRAND-MISMATCH`).

---

## 4. Soundness Meta-Theorems

### Theorem 1: Progress
*Statement:* If $\emptyset; \Sigma; \Phi \vdash_Z e : \tau \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'$ and machine state $\mathcal{M} = \langle e, \mu, \sigma_{\text{db}}, \kappa, \text{idemp}, \text{log} \rangle$ is well-typed under $(\emptyset, \Sigma, \Phi)$, then either $e \in \{\text{Ok}(v), \text{Fail}(err), \text{Cancel}(\text{tid}, r), \text{Halt}(h)\}$ is a terminal outcome, or there exists $\mathcal{M}'$ such that $\mathcal{M} \longrightarrow \mathcal{M}'$.

*Proof Sketch:* By structural induction on the typing derivation, extending M34 Core $\lambda_{\text{Gift}}$ v2 Theorem 1 with the M35 constructs:
- **`[T-TRY]` (`e?`):** By IH, either $e$ steps, $e = \text{Ok}(v)$ (reducing immediately to $v$), $e \in \{\text{Cancel}, \text{Halt}\}$ (propagating via LIFO unwind), or $e = \text{Fail}(err)$ with $err : a \in \text{atoms}_{\Phi}(\mathcal{E}_{\text{src}})$. By the 3-tier `resolve_try_atom` witness, exactly one deterministic coercion exists (Tier 1 tag map, Tier 2 embedding constructor, or Tier 3 static `Into<a, b>.into(err)`), producing a well-typed $\text{Fail}(err')$ in $\mathcal{E}_{\text{ret}}$.
- **`[T-CATCH-NARROW]`:** If $e_1 = \text{Fail}(err)$, either some disambiguated arm $p_i$ matches $err$ (stepping to $h_i$) or no arm matches, in which case $err$'s atom $a \notin \mathcal{E}_{\text{cov}}$ so $a \in \text{atoms}_{\Phi}(\mathcal{E}_{\text{res}})$ and `catch` steps cleanly to residual $\text{Fail}(err)$.
- **`[T-COH-RESOLVE]`:** Global coherence (`\Theta`) guarantees a unique `Pure`, `!CPS` implementation `impl` for every ground $E\langle\overline{\tau_i}\rangle$, so `resolve` always reduces to `impl.op`'s body.
- **`[BI-YIELD]`:** `DbTx ∉ Σ` and `¬contains_err_union` on all `frame_locals(p)` guarantee every live local implements `Codec` + `Persist`, so `GSP2` serialization succeeds without stuck states. $\blacksquare$

### Theorem 2: Preservation (Subject Reduction)
*Statement:* If $\Gamma; \Sigma; \Phi \vdash_Z e : \tau \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma_1$, $\mathcal{M}$ is well-typed, and $\mathcal{M} \longrightarrow \mathcal{M}'$ with resulting expression $e'$, then there exist $\Gamma', \Sigma', \tau', \mathcal{E}', \varepsilon'$ such that $\Gamma'; \Sigma'; \Phi \vdash_Z e' : \tau' \;!\; \mathcal{E}' \mid \varepsilon' \dashv \Gamma_1$ with $\tau' <: \tau$, $\mathcal{E}' <:_{\text{err}} \mathcal{E}$, and $\varepsilon' <:_{\text{row}} \varepsilon$, preserving MVS-2A disjointness, affine `Cont` unwinding, `StaleView` decay, and Rank-2 skolem non-escape.

*Proof Sketch:* By induction on the reduction step:
- **ACI Error-Union Narrowing & Widening:** In `[T-TRY]`, Tier 1/2/3 coercions map every $a \in \text{atoms}_{\Phi}(\mathcal{E}_{\text{src}})$ into a valid member of $\text{nf}(\mathcal{E}_{\text{ret}})$. In `[T-CATCH-NARROW]`, Maranget's exhaustiveness matrix guarantees that any unhandled error value $err$ belongs to $\text{atoms}_{\Phi}(\mathcal{E}_1) \setminus \mathcal{E}_{\text{cov}} \subseteq \text{atoms}_{\Phi}(\mathcal{E}_{\text{res}})$, while every handled branch $h_i$ has type $\tau \;!\; \mathcal{E}_{h,i}$ with $\text{atoms}_{\Phi}(\mathcal{E}_{h,i}) \subseteq \text{atoms}_{\Phi}(\mathcal{E}_{\text{res}})$.
- **Coherent Dispatch:** By `[T-COH-DECL]`, `impl.op` is typed at $Z_A$ with `with <>` (`!CPS`, `Pure`), so substituting `impl.op`'s body preserves $\varepsilon$, $Z$, and `NonCps` barriers.
- **Skolem Preservation:** `SKOLEM-PRIV-2` guarantees no reduction step can store a `'t_0`-branded value into a store location $\mu[p]$ whose type was bound at level $\ell < \ell_{t_0}$, preserving `'t_0 ∉ fv(T_out) ∪ fv(E_out)` at `auth_scope` exit.
- **MVS-2A & `StaleView`:** Preserved identically to Core $\lambda_{\text{Gift}}$ v2 Theorem 1. $\blacksquare$

### Theorem 3: Principal Types for Private SCCs & Soundness/Completeness of Bidirectional Elaboration
*Statement:* For every module $M$ whose `export*` signatures are well-formed and whose private SCCs are well-typed under the declarative system (with monomorphic intra-SCC recursion on unannotated items):
1. **Soundness:** If `InferModulePrivateSCCs` succeeds with elaborated Core $\lambda_{\text{Gift}}$ v2 program $M^*$, then $M^*$ is well-typed under $\Gamma; \Sigma; \Phi \vdash_Z \cdot$.
2. **Principality:** For each `private fn` $f \in M$, the inferred scheme $\sigma_f = \forall \overline{\alpha : B}, \overline{\rho}, \overline{\epsilon}, \overline{'t}.\; \tau_f \;!\; \mathcal{E}_f \mid \varepsilon_f$ is unique up to $\alpha$-renaming and ACI equivalence ($\equiv_{\text{err}}$), independent of declaration order in $M$, and every valid declarative type $\tau'_f$ for $f$ is an instance/supertype of $\sigma_f$ ($\sigma_f \sqsubseteq \tau'_f$).

*Proof Sketch:* Follows from composing four unitary, confluent constraint solvers in reverse topological SCC order: (1) Robinson HM unification with level-based skolem occurs-check, (2) Leijen/Remy scoped row unification with ordered duplicate labels, (3) Knaster–Tarski least fixed point over the finite ACI join-semilattice $(\mathcal{P}(\mathcal{A}_M), \subseteq, \cup, \emptyset)$ with monotone Maranget set-difference, and (4) least fixed point over the 3-element zone chain $Z_A <: Z_B <: Z_C$. Because Tarjan's SCC condensation DAG is canonical, every SCC receives identical principal schemes from its dependencies regardless of source order. $\blacksquare$

### Theorem 4: +0 LOC Wall 2 TCB Erasure Proof
*Statement:* Let $\llbracket \cdot \rrbracket_{\text{Wall1} \to \text{M0}}$ be the Wall 1 elaboration pipeline (`P1.0` inference $\to$ `P1.5` coherence/poly-rec $\to$ `P3.5` monomorphization $\to$ `P4` `M0-ANF` $\to$ `P7` Rust-0 codegen). For every Zone A (`core_m0`) module $M$:
1. Every inferred `private fn` signature is 100% materialized to explicit ground types, closed effect rows `with <>`, and canonical error unions prior to `P4`.
2. Every `coherent handle` evidence parameter `Ev(E<T>)` is statically resolved and erased (`size_of(Ev) == 0`) in `P3.5`.
3. Every anonymous ACI error union $\text{nf}(\mathcal{E}) = A_1 \mid \dots \mid A_m$ ($m \ge 2$) erases in `P7` to a closed, stack-allocated `#[repr(u8)] pub enum __GiftErrU_<16hex> { V0(A_1), ..., V_{m-1}(A_m) }`, and every `?` coercion (Tiers 1–3) erases to an explicit `match` expression in `M0-ANF`.
4. Consequently, the emitted `core_m0` Rust-0 AST and `GFC1 v2` proof obligations use **exclusively** Wall 2's existing 3 primitives (`0x02 RUP`, `EqChain + ADT-Inj/ADT-Disj`, checked `I256` Farkas + 3 ground axioms). **Wall 2 TCB delta = +0 LOC (`{syn, sha2}` unchanged).** $\blacksquare$

---

## 5. Diagnostic Registry Additions & SSOT Patch Ledger

### 5.1 New Orthogonal Diagnostic Codes (Zero Collisions with Existing 77 Codes)

| Code | Sev | Pass | Applicability | Trigger & Automated Fix |
| :--- | :---: | :---: | :--- | :--- |
| **`E-TYP-AMBIGUOUS-ERR-LIFT`** | `E` | `P1.0` | `MachineApplicable` | `?` encounters $\ge 2$ matching `..SubErr` embedding paths or $\ge 2$ matching `Into<a, b>` wrappers in `E_dst`. Offers explicit `catch err: A => fail ...` disambiguation. |
| **`E-COH-ERR-UNION-TARGET`** | `E` | `P1.0` | `Manual` | `coherent handle` targets an anonymous error union `A \| B` instead of a nominal `type`. Guides author to implement per-atom or on a nominal wrapper. |
| **`E-CPS-ERR-UNION-LIVE-ACROSS-YIELD`** | `E` | `P2.0` | `Manual` | Local binding whose type contains an anonymous error union `A \| B` is in `frame_locals(p)` across a `PersistedCps` `yield` (`!Persist`). Guides author to match before `yield` or convert to a nominal `#N` wire type. |
| **`E-TYP-ERR-EMBED-CYCLE`** | `E` | `P1.0` | `Manual` | Cyclic `..SubErr` embedding detected in $G_{\text{embed}}$ (`type A = \| ..B; type B = \| ..A`). |
| **`E-VIS-PRIVATE-TYPE-IN-EXPORT`** | `E` | `P1.0` | `MachineApplicable` | An `export*` function exposes a lower-visibility `private` type (often surfaced when promoting an inferred private helper). Offers `export type` or `opaque` wrapper. |
| **`E-TYP-INFINITE-TYPE`** | `E` | `P1.0` | `Manual` | Occurs-check failure $\alpha \in \text{ftv}(\tau)$ (e.g., unannotated polymorphic-recursive private helper `fn f(x) { f((x, x)) }`). |

### 5.2 Concrete SSOT Grammar & Spec Patches Required
1. **Doc 30 (`30_PARETO_BIDIRECTIONAL_INFERENCE_AND_ERROR_EFFECT_ELISION.md`)**: Align all `fn` examples and `E-TYP-EXPORT-SIG-REQUIRED` quick-fix formatting from pre-arrow `with R -> T ! E` to M35 SSOT Return-First `-> T ! E with R`.
2. **`APPENDIX_A_FROZEN_EBNF.ebnf` L57**: Update `Param ::= "var"? LowerIdent ( ":" TypeRef )? ( "=" Expr )?` so unannotated `private fn` parameters parse cleanly (enforcing mandatory `:` on `export*` in `P1.0` via `E-TYP-EXPORT-SIG-REQUIRED`).
3. **`APPENDIX_A_FROZEN_EBNF.ebnf` Patterns**: Explicitly permit `Path TypeArgs? ("." UpperIdent)?` in constructor patterns (`Err<Usd>.Overdraft(x)`) using existing $O(N)$ `failed_lt` memoization.

---

## 6. 25-Point Supreme Audit Constitution Verification

| Law | Verification Verdict |
| :--- | :--- |
| **Law 1 (Zero-Fear-of-Backend-Complexity)** | Full Tarjan SCC + Remy row unification + 3-tier `?` lifting + level-based skolemization live in Wall 1 `gift-check`, keeping user syntax effortless. |
| **Law 2 (Pure Design First)** | 100% pure formal specification & meta-theoretic proofs; zero Rust code written. |
| **Laws 4–8 (0 `@`, 7 Constructs, 30 Keywords, Return-First)** | +0 `@`, +0 constructs, +0 global keywords; Doc 30 `with`-order drift and `Param`/`Pat` EBNF gaps formally closed. |
| **Law 12 (Dual-Wall `{syn, sha2}` & Cryptographic Separation)** | +0 LOC Wall 2 TCB (Theorem 4); strict SHA-256 (`GFI1 v2`) vs. BLAKE3 (`P7` `__GiftErrU_`, `GSP2`) separation preserved. |
| **Law 14 (3-Zone Isolation)** | Canonical `#[repr(u8)]` error unions and erased `coherent handle` evidence guarantee 0% vtable, 0 heap alloc in Zone A `core_m0`. |
| **Law 18 (Rank-2 Tenant Isolation)** | `SKOLEM-PRIV-1..3` closes skolem escape through both inferred return types and inferred error unions. |
| **Law 21 (Zero-Downtime Rolling Evolution & Axiom A2)** | `CPS-ERR-UNION-1` (`E-CPS-ERR-UNION-LIVE-ACROSS-YIELD`) prevents unstable error-union discriminants from ever entering `GSP2` checkpoints or `schema.lock`. |
| **Law 23 & 25 (Salsa `GFI1 v2` Cutoff & Zero-Drift SSOT)** | Theorem A.1 proves order-invariant `type_effect_hash` (0 recompilation on `E1 \| E2` $\leftrightarrow$ `E2 \| E1`); all 8 cross-feature collisions formally closed. |
