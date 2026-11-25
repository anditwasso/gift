# 91. Formal Small-Step Operational Semantics of Core $\lambda_{\text{Gift}}$ (Gift v1.0 — Mechanization-Ready Specification)

> **Document ID:** `91_FORMAL_CORE_LAMBDA_GIFT_SMALL_STEP_SEMANTICS.md`  
> **Milestone:** M42 — Deepest Class A Formalization, Track 1 (Pure Design & Formal Math Only — Zero Rust Implementation)  
> **Status:** Normative Mechanization-Ready Operational Semantics (`edition = "2026"`, Frozen Class A1–A28 Closure)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Normative Upstream Anchors:**  
> - `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Core $\lambda_{\text{Gift}}$ v2 syntax, 3-Zone stratification, Mode-3 IFC, 4-Way Outcome & 5-Level Idempotency lattices)  
> - `73_V1_LOCK_EVALUATION_ORDER_AND_SIDE_EFFECT_SEQUENCING.md` (`ADR-093` Strict L-to-R evaluation, Two-Phase MVS-2A, Reverse-LIFO unwind)  
> - `74_V1_LOCK_EQUALITY_ORDERING_HASHING_AND_NUMERIC_COERCION.md` (`ADR-094`/`ADR-095` Total `Eq`/`Ord`/`Hash`, `TotalF64`, checked arithmetic)  
> - `75_V1_LOCK_NEVER_TYPE_CONTROL_FLOW_AND_LABELED_LOOPS.md` (`ADR-096` First-class bottom type `Never` ($\bot$))  
> - `76_V1_LOCK_CLOSURE_CAPTURE_AND_ESCAPING_SEMANTICS.md` (`ADR-097` Dual-discipline closure capture)  
> - `78_V1_LOCK_PATTERN_COMPLETENESS_GUARDS_AND_BINDING_RULES.md` (`ADR-099` Maranget, `PatOr`, `when` guards, `is` narrowing)  
> - `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md` (A1–A18 Closure & 169-production LL(2) EBNF)  
> - `82_CLASS_A_PL_LINEAGE_ABSORPTION_SML_COMPCERT_CAKEML_LEAN4.md`–`90_CLASS_A_FOURTH_HOSTILE_CROSS_FEATURE_COHERENCE_AUDIT.md` (A19–A28 Closure, `ADR-103`–`ADR-112`, `T1`–`T32`, `LOCK-A27-C1`..`C10`)  
> **Surface & TCB Cost:** `+0` global keywords (`30`), `+0` `@` tokens (`0`), `+0` EBNF productions (`169`), `+0` LOC Wall 2 `{syn, sha2}` TCB.

---

## 0. Purpose, Mechanization Scope & Class A1–A28 Coverage Matrix

This document defines the **complete, closed, mechanization-ready Small-Step Operational Semantics** of Core $\lambda_{\text{Gift}}$—the canonical mathematical target into which 100% of surface Gift v1.0 (`edition = "2026"`) elaborates. Every reduction rule is stated with explicit premises, side conditions, store/capability transitions, and observable event labels so that it translates 1-to-1 into inductive relations in **Lean 4** (Theorems `T4`–`T10`, `T28`–`T32`) and **Iris/Rocq** (Theorems `T7`, `T11`–`T15`, `T20`–`T25`) with zero prose hand-waving and zero undefined behavior (UB).

### 0.1 Exhaustive Class A1–A28 Operational Realization Matrix

| Class A Lock | Irreversible Gift v1.0 Domain | Exact Operational Realization in This Specification |
| :---: | :--- | :--- |
| **A1–A3** | Lexical UTF-8/Bidi, 169-prod LL(2) EBNF, Law 7 Hygiene | Pre-elaboration invariant: Core $\lambda_{\text{Gift}}$ operates over canonical $\alpha$-renamed, Unicode-validated AST terms with zero global mutable bindings (§1). |
| **A4** | Value-First ADTs, 3-Zone Ownership & MVS-2A | Store $\sigma_{\text{mem}}$ + place-disjointness predicate $\ell_1 \bowtie \ell_2$ + Two-Phase `var` borrow rules `[E-App-Var-2Phase]`, `[E-Assign]` (§1.4, §3.2). |
| **A5, A22** | Rank-1 Generics, Const Generics, Units, Coherence | Monomorphized / evidence-passed Core terms; `resolve E<T>.op` dispatches deterministically via static `CoherenceIndex` (§1.2, §3.2). |
| **A6, A27-C7** | Subtyping, `var` Invariance, `Design<*>` Existentials | Explicit `pack<S, v>` / `unpack e as <\hat{S}, x> in e_2` with rigid Skolem $\hat{S}$ and optimistic CAS transitions (§3.7). |
| **A7** | Algebraic Effects & Implicit HOF Row Polymorphism | Deep, one-shot delimited continuations `perform` / `handle` / `resume` with linear capability $\kappa_k$ and mandatory `Abort(Cont)` (§3.5). |
| **A8, A9** | ACI Error Unions (`! E`), `T?`, Unified `?` & `??` | `Fail(v)` outcome tag, `fail`/`catch`, unified `?` on `Ok`/`Err` and `Some`/`None`, short-circuit `??` (§3.4, §3.5). |
| **A10, A27-C9** | Record Defaults (`..`) & Coalesced Nested Updates | Source-order explicit fields $\to$ declaration-order defaults `[E-Rec-Default]`; single-pass `UpdateTrie` `[E-Rec-Update]` (§3.3). |
| **A11, A24** | Literals, Maps, Bytes, UTF-8 `Str`, No `Str[i]` | L-to-R collection/map/interpolation contexts; runtime `Str` values carry UTF-8 byte sequences with no raw index redex (§2.1, §3.3). |
| **A12, A27-C2** | `ADR-093` Strict L-to-R Eval & Dual Closures | Unique-decomposition context grammar $E$ (§2); non-escaping `var` borrow vs. escaping MVS-2A value closure rules (§3.2). |
| **A13, A27-C3** | Total `Eq`/`Ord`/`Hash`, `TotalF64`, Exact Numerics | Canonicalized 64-bit `TotalF64` (`0x7FF8_0000_0000_0000` NaN, `-0.0 < +0.0`), `FiniteF64`, checked `+?..%?`, `I256` `Decimal<S>` (§3.8). |
| **A14, A27-C1** | Control Flow, `Never` ($\bot$) & Zone A Totality | `Never` absorption `[E-Never-Absorb]`, bounded `BoundedFold`, non-local control fence on `defer`/`on_err` (§3.1, §3.6). |
| **A15, A27-C4/C8** | `P3.75 const let` & Maranget Pattern Matching | Deterministic pure fragment for `const let`; total $\mathsf{match}(P, v, \sigma)$ for `PatOr`, `when` guards, `is` narrowing (§3.4). |
| **A16, A21** | Acyclic 1-File Modules, Visibility, `GFI1 v2` SemVer | Elaborated closed program table $\mathcal{P}$ with globally resolved canonical symbols and zero cyclic static initializers (§1.1). |
| **A17, A23, A27-C6** | `repr(gift)`/`repr(c)`, ZST Erasure, Zone C FFI | `extern_call` Zone C boundary rule trapping foreign panics/errnos into `Fail`/`Halt` (`[E-Ffi-Call]`); ZSTs reduce to unit `()` (§3.8). |
| **A18, A25** | Typestate, `PersistedCps`, Structured Conc & Cleanup | Cooperative cancellation points `CP-1..CP-4`, masked LIFO `defer`/`on_err`/`compensate`, `parallel`/`race`/`timeout`, `GSP2` crash rule (§3.6). |
| **A19, A20, A26, A28** | PL Lineage, `T1`–`T32`, Panic-Free Zone A, Freeze | CompCert-style labeled transitions $\xrightarrow{\alpha}$, `ZeroizeBarrier` on `Secret<T>`, Zone A zero-`Halt` invariant, Determinism Theorem (§4–§5). |

---

## 1. Exact Abstract Syntax of Core $\lambda_{\text{Gift}}$

Let $\mathcal{X}$ be a countably infinite set of term variables ($x, y, f$), $\mathcal{L}_{\text{loc}}$ a countably infinite set of store locations ($\ell$), $\mathcal{L}_{\text{cap}}$ a countably infinite set of linear/affine capability tokens ($\kappa$), $\mathcal{F}$ the set of field names ($l, l_i$), $\mathcal{K}_{\text{ctor}}$ the set of ADT constructor tags ($C, K_i$), $\mathcal{E}_{\text{eff}}$ the set of algebraic effect names ($L$), $\mathcal{O}_{\text{op}}$ the set of effect operation names ($op$), $\mathcal{S}_{\text{st}}$ the set of finite design state tags ($s$), and $\mathcal{T}_{\text{id}}$ the set of task identifiers ($\text{tid}$).

### 1.1 Zones, Security Labels, Outcomes & Observable Event Labels

$$\begin{aligned}
\text{Zone} \quad Z &::= Z_A \mid Z_B \mid Z_C \qquad (Z_A <: Z_B <: Z_C) \\
\text{ConfLabel} \quad c &::= \mathsf{Public} \mid \mathsf{Secret} \qquad (\mathsf{Public} \sqsubseteq_C \mathsf{Secret}) \\
\text{IntegLabel} \quad \iota &::= \mathsf{Verified} \mid \mathsf{StaleView} \mid \mathsf{Untrusted} \qquad (\mathsf{Verified} \sqsubseteq_I \mathsf{StaleView} \sqsubseteq_I \mathsf{Untrusted}) \\
\text{CancelReason} \quad r &::= \mathsf{SiblingFailed}(i) \mid \mathsf{RaceLost}(i) \mid \mathsf{DeadlineExceeded}(d) \\
&\;\; \mid \mathsf{ParentCancelled} \mid \mathsf{LeaseRevoked} \mid \mathsf{ShutdownGrace} \\
\text{HaltReason} \quad h &::= \mathsf{TenantIsolationViolation} \mid \mathsf{CleanupBudgetExhausted} \mid \mathsf{CompensationExhausted} \\
&\;\; \mid \mathsf{DoubleResume} \mid \mathsf{FfiPanicContainment} \mid \mathsf{AmbiguousHalt} \\
\text{Outcome} \quad \Omega &::= \mathsf{Ok}(v) \mid \mathsf{Fail}(v) \mid \mathsf{Cancel}(\text{tid}, r) \mid \mathsf{Halt}(h) \\
\text{ObsLabel} \quad \alpha &::= \tau \mid \mathsf{eff}(op, v) \mid \mathsf{cancel} \mid \mathsf{crash}
\end{aligned}$$

**4-Way Outcome Total-Order Lattice $(\mathcal{O}, \sqsubseteq_{\mathcal{O}})$:**
$$\mathsf{Ok}(v) \;\sqsubseteq_{\mathcal{O}}\; \mathsf{Fail}(v') \;\sqsubseteq_{\mathcal{O}}\; \mathsf{Cancel}(\text{tid}, r) \;\sqsubseteq_{\mathcal{O}}\; \mathsf{Halt}(h)$$
with binary join $\sqcup_{\mathcal{O}}$ defined for `parallel` by:
$$\mathsf{Ok}(v_1) \sqcup_{\mathcal{O}} \mathsf{Ok}(v_2) = \mathsf{Ok}((v_1, v_2)), \qquad \Omega_1 \sqcup_{\mathcal{O}} \Omega_2 = \max_{\sqsubseteq_{\mathcal{O}}}(\Omega_1, \Omega_2) \quad \text{(left-biased on equal rank)}.$$

**Refinement to CompCert / Lock A19 6-Variant `ObsEvent` Trace Algebra:**
The 4-label core transition alphabet $\alpha \in \{\tau, \mathsf{eff}(op, v), \mathsf{cancel}, \mathsf{crash}\}$ refines directly to the A19 6-variant observable event alphabet (`ADR-105`) by tagging $\mathsf{eff}(\mathsf{ZeroizeBarrier}, \ell)$ on `Secret<T>` teardown, $\mathsf{eff}(\mathsf{Ffi}, (sym, \vec{v}))$ on Zone C foreign calls, and $\mathsf{eff}(\mathsf{Outbox}, \dots)$ on `E2` commits, while $\tau$-loops witness `Diverge` (forbidding C++-style forward-progress UB).

### 1.2 Values $v$, Places $p$, Capabilities $\kappa$ & Effect Handlers $H$

$$\begin{aligned}
\text{PrimLit} \quad \pi &::= () \mid \mathsf{true} \mid \mathsf{false} \mid \mathsf{int}_w(n) \mid \mathsf{uint}_w(n) \mid \mathsf{char}(u) \mid \mathsf{str}(w_{\text{utf8}}) \mid \mathsf{bytes}(b^*) \\
&\;\; \mid \mathsf{f64}(b_{64}) \mid \mathsf{totalf64}(b^{\text{canon}}_{64}) \mid \mathsf{finitef64}(b^{\text{fin}}_{64}) \mid \mathsf{dec}(n_{\text{I256}}, S) \mid \mathsf{money}(n_{\text{I256}}, C) \\
\text{Value} \quad v &::= \pi \mid \ell \mid \kappa \mid (v_1, \dots, v_n) \mid [v_1, \dots, v_n] \mid \mathsf{map}(\overline{k_i \mapsto v_i}) \\
&\;\; \mid T\{ \overline{l_i = v_i} \} \mid K(v) \\
&\;\; \mid \mathsf{clo}^Z(\overline{\text{mode}_i\, x_i}, e, \rho_{\text{cap}}) \mid \Lambda(\alpha : k).\, v \\
&\;\; \mid \mathsf{pack}\langle S, v \rangle \text{ as } D\langle * \rangle \mid D\langle s, \text{ver}, \{ \overline{l_i = v_i} \} \rangle \\
&\;\; \mid \mathsf{Untrusted}(v) \mid \mathsf{Verified}(v) \mid \mathsf{StaleView}(v) \mid \mathsf{Secret}(v) \\
&\;\; \mid \mathsf{cont}(\kappa_k, E_{\neg L}, K_{\text{inner}}, H)
\end{aligned}$$

where:
- $\text{mode}_i \in \{\mathsf{val}, \mathsf{var}\}$ records whether formal parameter $x_i$ is passed by value or exclusive mutable place (`MVS-2A`).
- $\rho_{\text{cap}}$ is a finite capture map $y \mapsto v \mid \mathsf{mut}(\ell)$ (for escaping closures, $\mathsf{mut}(\ell) \notin \mathrm{ran}(\rho_{\text{cap}})$ per Lock A12; for non-escaping closures, $\mathsf{mut}(\ell)$ is permitted iff $\neg\mathsf{MaySuspend}(\varepsilon)$ per `LOCK-A27-C2`).
- $\mathsf{cont}(\kappa_k, E_{\neg L}, K_{\text{inner}}, H)$ is a **deep, one-shot affine delimited continuation** guarded by linear capability $\kappa_k$, capturing the handler-free evaluation context $E_{\neg L}$, the inner unwind stack $K_{\text{inner}}$, and the re-installed handler $H$.

**Places, Paths & Coalesced Update Tries:**
$$\begin{aligned}
\text{Place} \quad p &::= x \mid \ell \mid p.l \mid p[e] \\
\text{ValPlace} \quad \hat{p} &::= \ell \mid \hat{p}.l \mid \hat{p}[v] \qquad \text{(fully evaluated place address)} \\
\text{Arg} \quad a &::= e \mid \mathsf{var}\; p \mid (l : e) \mid (l : \mathsf{var}\; p) \\
\text{ValArg} \quad \hat{a} &::= v \mid \mathsf{var}\; \hat{p} \mid (l : v) \mid (l : \mathsf{var}\; \hat{p}) \\
\text{FieldPath} \quad \pi_f &::= l \mid \pi_f.l \mid \pi_f[v]
\end{aligned}$$

**Patterns $P$ (Lock A14 — `PatOr`, Ranges, Slices, `as`, `var`):**
$$\begin{aligned}
\text{Pat} \quad P &::= \_ \mid x \mid \mathsf{var}\; x \mid \pi \mid \pi_1 \mathbin{..} \pi_2 \mid \pi_1 \mathbin{..=} \pi_2 \mid K(P) \\
&\;\; \mid (P_1, \dots, P_n) \mid T\{ \overline{l_i : P_i} [, \mathbin{..}] \} \mid [P_1, \dots, P_k [, \mathbin{..} x] [, P'_1, \dots, P'_m]] \\
&\;\; \mid P_1 \mid P_2 \mid P \;\mathsf{as}\; x
\end{aligned}$$

**Effect Handlers $H$:**
$$H ::= \{ \mathsf{ret}(x) \Rightarrow e_{\text{ret}};\; \overline{op_i(x_i, k_i) \Rightarrow e_i} \}$$
We write $\mathsf{handles}(H, L.op)$ iff $op \in \{op_1, \dots, op_m\}$ for effect $L$.

### 1.3 Core Expressions $e$

$$\begin{aligned}
\text{Expr} \quad e &::= v \mid \Omega \mid x \mid \mathsf{deref}(\ell) \\
&\;\; \mid \mathsf{let}\; P = e_1;\; e_2 \mid \mathsf{let}\; P = e_1 \;\mathsf{else}\; \{ e_{\text{div}} \};\; e_2 \mid \mathsf{var}\; x = e_1;\; e_2 \\
&\;\; \mid p \leftarrow e \qquad \text{(MVS-2A place assignment)} \\
&\;\; \mid e_0(a_1, \dots, a_n) \mid e_0 \mathbin{\triangleright} f(a_1, \dots, a_n) \qquad \text{(calls \& pipelines)} \\
&\;\; \mid \mathsf{resolve}\; E\langle \overline{\tau} \rangle.op(a_1, \dots, a_n) \qquad \text{(coherent contract dispatch)} \\
&\;\; \mid (e_1, \dots, e_n) \mid [e_1, \dots, e_n] \mid [e_1; N] \mid [\overline{e^k_i : e^v_i}] \mid \mathsf{interp}(\overline{s_i, e_i}) \\
&\;\; \mid T\{ \overline{l_i : e_i} [, \mathbin{..}] \} \mid \{ \mathbin{..} e_0,\; \overline{\pi_{f,i} : e_i} \} \mid e.l \mid e_1[e_2] \mid K(e) \\
&\;\; \mid \ominus e \mid e_1 \oplus_{\text{strict}} e_2 \mid e_1 \oplus_{\text{chk}?} e_2 \mid e_1 \mathbin{\&\&} e_2 \mid e_1 \mathbin{||} e_2 \mid e_1 \mathbin{??} e_2 \\
&\;\; \mid \mathsf{if}\; e_1\; \{ e_2 \}\; \mathsf{else}\; \{ e_3 \} \mid \mathsf{match}\; e\; \{ \overline{P_i \;[\mathsf{when}\; g_i] \Rightarrow e_i} \} \mid e \;\mathsf{is}\; P \\
&\;\; \mid \mathsf{while}\; e_1\; \{ e_2 \} \mid \mathsf{break}\; e \mid \mathsf{continue} \mid \mathsf{return}\; e \\
&\;\; \mid \mathsf{bounded\_fold}(e_{\text{xs}}, e_{\text{init}}, e_f) \qquad \text{(Zone A total } \mathsf{for}\text{)} \\
&\;\; \mid e? \mid \mathsf{fail}\; e \mid \mathsf{catch}\; e_1\; \{ P \Rightarrow e_2 \} \\
&\;\; \mid \mathsf{perform}\; L.op(e) \mid \mathsf{handle}\; e \;\mathsf{with}\; H \mid \mathsf{resume}(e_k, e_v) \mid \mathsf{abort\_cont}(e_k, \Omega) \\
&\;\; \mid \mathsf{defer}\; \{ e_d \};\; e_{\text{body}} \mid \mathsf{on\_err}\; (x \Rightarrow e_h);\; e_{\text{body}} \mid \mathsf{compensate}(k)\; \{ e_{\text{fwd}} \}\; \mathsf{on\_abort}\; \{ e_{\text{comp}} \} \\
&\;\; \mid \mathsf{with\_db\_tx}(\text{cap}, e_k)\; \{ e_{\text{body}} \} \mid \mathsf{yield}(e) \mid \mathsf{checkpoint}() \\
&\;\; \mid \mathsf{parallel}\{ e_1, \dots, e_n \} \mid \mathsf{race}\{ e_1, \dots, e_n \} \mid \mathsf{timeout}(e_d)\; \{ e_{\text{body}} \} \\
&\;\; \mid \mathsf{pack}\langle S, e \rangle \text{ as } D\langle * \rangle \mid \mathsf{unpack}\; e_1 \;\mathsf{as}\; \langle \hat{S}, x \rangle \;\mathsf{in}\; e_2 \\
&\;\; \mid D.\mathsf{on\_m}(\mathsf{var}\; p, a_1, \dots, a_n) \mid D.\mathsf{reload}\langle S \rangle(e_{\text{id}}) \mid D.\mathsf{verify\_version}(p) \\
&\;\; \mid \mathsf{totalf64\_from}(e) \mid \mathsf{finitef64\_from}(e) \mid \mathsf{rescale}\langle S, \text{rm} \rangle(e) \mid \mathsf{extern\_call}(sym, \vec{e})
\end{aligned}$$

*Runtime-only administrative forms* (not in surface syntax, generated during reduction):
$$\begin{aligned}
e_{\text{admin}} &::= \mathsf{scope}(K_{\text{blk}}, e) \mid \mathsf{masked}(b, e, \Omega_{\text{orig}}) \mid \mathsf{match\_arms}(v, \overline{P_i \;[\mathsf{when}\; g_i] \Rightarrow e_i}) \\
&\;\; \mid \mathsf{guard\_eval}(v, e_g, \rho, e_{\text{body}}, \overline{\text{arms}}) \mid \mathsf{par\_run}(\overline{b_i}) \mid \mathsf{race\_run}(\overline{b_i}) \mid \mathsf{race\_drain}(w, \Omega_w, \overline{b_j}) \\
&\;\; \mid \mathsf{timeout\_run}(t_{\text{dl}}, b)
\end{aligned}$$

### 1.4 Stores $\sigma$, Linear/Affine Capabilities $\kappa$, Continuation Frames $K$ & Machine Configurations

A **Store** $\sigma$ is a deterministic 5-tuple:
$$\sigma = (\sigma_{\text{mem}},\; \kappa,\; \sigma_{\text{db}},\; \text{idemp},\; \text{clk})$$
where:
1. $\sigma_{\text{mem}} : \mathcal{L}_{\text{loc}} \rightharpoonup (\text{Value} \cup \{\bot_{\text{moved}}\}) \times \text{SecLabel}$ is the finite MVS-2A value store, accompanied by a deterministic monotonic allocator counter $\sigma.\mathsf{next\_loc} \in \mathbb{N}$ (ensuring fresh location allocation $\mathsf{alloc}(\sigma, v)$ is a pure function).
2. $\kappa : \mathcal{L}_{\text{cap}} \rightharpoonup \text{CapState}$ tracks linear/affine capabilities:
   $$\text{CapState} ::= \mathsf{ContLive} \mid \mathsf{ContUsed} \mid \mathsf{ContAborted} \mid \mathsf{LeaseLive}(e_{\text{rel}}) \mid \mathsf{LeaseReleased} \mid \mathsf{TenantBrand}(t, \text{lease\_id})$$
   accompanied by a deterministic counter $\sigma.\mathsf{next\_cap} \in \mathbb{N}$.
3. $\sigma_{\text{db}} : (\text{TenantId} \times \text{DesignName} \times \text{EntityId}) \rightharpoonup (s \in \mathcal{S}_{\text{st}},\; \text{ver} \in \mathbb{N},\; v_{\text{fields}})$ is the persistent typestate store.
4. $\text{idemp} : (\text{TenantId} \times \text{IdempKey}) \rightharpoonup \mathsf{CommittedOk}(h, v) \mid \mathsf{CommittedFail}(h, v) \mid \mathsf{Compensated}(h, k_{\text{comp}}) \mid \mathsf{Halted}(h, r_h)$ is the durable idempotency ledger (`IDEMP-1..3`).
5. $\text{clk} = (t_{\text{now}}, \text{fuel}) \in \mathbb{N} \times \mathbb{N}$ is the monotonic virtual clock and deterministic fuel counter.

**Delimited Continuation & Cleanup Frame Stack $K$:**
$$\begin{aligned}
\text{Frame} \quad F &::= E_{\text{elem}} \qquad \text{(single-level evaluation context frame, §2.1)} \\
&\;\; \mid \mathsf{HandlerFrame}(L, H) \\
&\;\; \mid \mathsf{DeferFrame}(e_d) \\
&\;\; \mid \mathsf{OnErrFrame}(x.\, e_h) \\
&\;\; \mid \mathsf{CompensateFrame}(k_{\text{idemp}}, e_{\text{comp}}, b_{\text{saga}}) \\
&\;\; \mid \mathsf{DbTxFrame}(\text{tx\_id}, k_{\text{idemp}}, \sigma^{\text{snap}}_{\text{db}}) \\
&\;\; \mid \mathsf{AffineDropFrame}(\ell, \text{kind}) \qquad (\text{kind} \in \{\mathsf{Lease}(\kappa), \mathsf{SecretZeroize}, \mathsf{ChanReset}, \mathsf{Plain}\}) \\
\text{FrameStack} \quad K &::= \epsilon \mid F :: K
\end{aligned}$$

**Full Machine Configuration:**
$$\mathcal{C} = \langle e,\; \sigma,\; K,\; \mu,\; \theta \rangle$$
where:
- $\mu \in \{\mathsf{Unmasked},\; \mathsf{Masked}(b)\}$ is the active cancellation mask with deterministic cleanup budget $b = (t_{\text{dl}}, \text{fuel}_{\text{cln}})$,
- $\theta \in \{\mathsf{None},\; \mathsf{PendingCancel}(\text{tid}, r)\}$ is the monotonic per-task cancellation latch (`CCP-3`).

*Compact Single-Thread Shorthand:* When $K = \epsilon$, $\mu = \mathsf{Unmasked}$, and $\theta = \mathsf{None}$ (pure / sequential steps), we write $\langle e, \sigma \rangle \xrightarrow{\alpha} \langle e', \sigma' \rangle$ as an abbreviation for $\langle e, \sigma, \epsilon, \mathsf{Unmasked}, \mathsf{None} \rangle \xrightarrow{\alpha} \langle e', \sigma', \epsilon, \mathsf{Unmasked}, \mathsf{None} \rangle$.

---

## 2. Complete Deterministic Left-to-Right Evaluation Contexts $E$ (ADR-093)

Every expression construct in Core $\lambda_{\text{Gift}}$ is assigned a **strictly left-to-right, call-by-value** evaluation context. No sub-expression to the right of the active hole $\square$ is ever entered until every sub-expression to the left of $\square$ is a canonical value $v$ (or fully evaluated place $\hat{p}$).

### 2.1 Complete Grammar of Evaluation Contexts $E$ and Place-Index Contexts $\mathcal{P}$

First define the **Place-Index Evaluation Context** $\mathcal{P}[\cdot]$ (evaluating index expressions inside `var` places and assignment targets strictly left-to-right without acquiring mutable borrows prematurely):
$$\mathcal{P} ::= \hat{p}[E] \mid \mathcal{P}.l \mid \mathcal{P}[e]$$
and the **Argument-List Evaluation Context** $\mathcal{A}[\cdot]$ (evaluating positional, named, and `var`-place arguments in exact lexical source order):
$$\mathcal{A} ::= E \mid \mathsf{var}\; \mathcal{P}[E] \mid (l : E) \mid (l : \mathsf{var}\; \mathcal{P}[E])$$

Now define the complete **Evaluation Context Grammar $E$**:
$$\begin{aligned}
E &::= \square \\
&\;\; \mid \mathsf{let}\; P = E;\; e_2 \mid \mathsf{let}\; P = E \;\mathsf{else}\; \{ e_{\text{div}} \};\; e_2 \mid \mathsf{var}\; x = E;\; e_2 \\
&\;\; \mid \mathcal{P}[E] \leftarrow e \mid \hat{p} \leftarrow E \qquad \text{(ADR-093: place indices L-to-R, then RHS)} \\
&\;\; \mid E(a_1, \dots, a_n) \mid v(\hat{a}_1, \dots, \hat{a}_{k-1}, \mathcal{A}[E], a_{k+1}, \dots, a_n) \qquad \text{(callee, then args source L-to-R)} \\
&\;\; \mid E \mathbin{\triangleright} f(a_1, \dots, a_n) \mid v \mathbin{\triangleright} f(\hat{a}_1, \dots, \hat{a}_{k-1}, \mathcal{A}[E], a_{k+1}, \dots, a_n) \qquad \text{(pipeline LHS, then args L-to-R)} \\
&\;\; \mid \mathsf{resolve}\; E_{\text{eff}}\langle \overline{\tau} \rangle.op(\hat{a}_1, \dots, \hat{a}_{k-1}, \mathcal{A}[E], a_{k+1}, \dots, a_n) \\
&\;\; \mid (v_1, \dots, v_{k-1}, E, e_{k+1}, \dots, e_n) \mid [v_1, \dots, v_{k-1}, E, e_{k+1}, \dots, e_n] \mid [E; N] \\
&\;\; \mid [\overline{v^k_i : v^v_i},\; E : e^v_j,\; \overline{e^k_m : e^v_m}] \mid [\overline{v^k_i : v^v_i},\; v^k_j : E,\; \overline{e^k_m : e^v_m}] \qquad \text{(map: } k_1, v_1, k_2, v_2, \dots \text{)} \\
&\;\; \mid \mathsf{interp}(\overline{s_i, v_i},\; s_j, E,\; \overline{s_m, e_m}) \\
&\;\; \mid T\{ \overline{l_i : v_i},\; l_j : E,\; \overline{l_m : e_m} [, \mathbin{..}] \} \qquad \text{(record literal: source-written field order L-to-R)} \\
&\;\; \mid \{ \mathbin{..} E,\; \overline{\pi_{f,i} : e_i} \} \mid \{ \mathbin{..} v_0,\; \overline{\pi_{f,i} : v_i},\; \pi_{f,j} : E,\; \overline{\pi_{f,m} : e_m} \} \qquad \text{(record update: base, then fields L-to-R)} \\
&\;\; \mid E.l \mid E[e_2] \mid v_1[E] \mid K(E) \\
&\;\; \mid \ominus E \mid E \oplus_{\text{strict}} e_2 \mid v_1 \oplus_{\text{strict}} E \mid E \oplus_{\text{chk}?} e_2 \mid v_1 \oplus_{\text{chk}?} E \\
&\;\; \mid E \mathbin{\&\&} e_2 \mid E \mathbin{||} e_2 \mid E \mathbin{??} e_2 \qquad \text{(short-circuit: ONLY LHS in context!)} \\
&\;\; \mid \mathsf{if}\; E\; \{ e_2 \}\; \mathsf{else}\; \{ e_3 \} \mid \mathsf{match}\; E\; \{ \overline{\text{arm}_i} \} \mid E \;\mathsf{is}\; P \\
&\;\; \mid \mathsf{guard\_eval}(v, E, \rho, e_{\text{body}}, \overline{\text{arms}}) \\
&\;\; \mid \mathsf{break}\; E \mid \mathsf{return}\; E \mid \mathsf{bounded\_fold}(E, e_{\text{init}}, e_f) \mid \mathsf{bounded\_fold}(v_{\text{xs}}, E, e_f) \mid \mathsf{bounded\_fold}(v_{\text{xs}}, v_{\text{init}}, E) \\
&\;\; \mid E? \mid \mathsf{fail}\; E \mid \mathsf{catch}\; E\; \{ P \Rightarrow e_2 \} \\
&\;\; \mid \mathsf{perform}\; L.op(E) \mid \mathsf{handle}\; E \;\mathsf{with}\; H \mid \mathsf{resume}(E, e_v) \mid \mathsf{resume}(v_k, E) \mid \mathsf{abort\_cont}(E, \Omega) \\
&\;\; \mid \mathsf{with\_db\_tx}(\text{cap}, E)\; \{ e_{\text{body}} \} \mid \mathsf{yield}(E) \mid \mathsf{timeout}(E)\; \{ e_{\text{body}} \} \\
&\;\; \mid \mathsf{pack}\langle S, E \rangle \text{ as } D\langle * \rangle \mid \mathsf{unpack}\; E \;\mathsf{as}\; \langle \hat{S}, x \rangle \;\mathsf{in}\; e_2 \\
&\;\; \mid D.\mathsf{on\_m}(\mathsf{var}\; \mathcal{P}[E], \vec{a}) \mid D.\mathsf{on\_m}(\mathsf{var}\; \hat{p}, \overline{\hat{a}}, \mathcal{A}[E], \vec{a}) \mid D.\mathsf{reload}\langle S \rangle(E) \\
&\;\; \mid \mathsf{totalf64\_from}(E) \mid \mathsf{finitef64\_from}(E) \mid \mathsf{rescale}\langle S, \text{rm} \rangle(E) \mid \mathsf{extern\_call}(sym, \vec{v}, E, \vec{e}) \\
&\;\; \mid \mathsf{scope}(K_{\text{blk}}, E) \mid \mathsf{masked}(b, E, \Omega_{\text{orig}})
\end{aligned}$$

**Handler-Free Delimited Context $E_{\neg L}$:**
$E_{\neg L}$ is the sub-grammar of $E$ identical to $E$ **except** that $\mathsf{handle}\; E_{\neg L} \;\mathsf{with}\; H$ is permitted only when $\neg\mathsf{handles}(H, L.\_)$ (and $\mathsf{with\_db\_tx}$ / $\mathsf{masked}$ are excluded from $E_{\neg L}$ for suspendable effects by `!CPS` Lock `R3` / `CCP-2`).

**Context-Frame Stack Bijection ($\mathsf{plug}$):**
Every evaluation context $E$ is isomorphic to a finite stack $K_E$ of single-level elementary frames $E_{\text{elem}}$ via:
$$\mathsf{plug}(\epsilon, e) = e, \qquad \mathsf{plug}(E_{\text{elem}} :: K, e) = \mathsf{plug}(K, E_{\text{elem}}[e])$$
This bijection allows Lean 4 / Iris mechanizations to switch freely between Wright-Felleisen context plugging $E[r]$ (for concise equational proofs) and CEK-style frame stacks $K$ (for LIFO unwind and `PersistedCps` frame serialization).

### 2.2 Redex Classification & Unique Decomposition Lemma

Define the set of **Redexes** $\mathcal{R} \subseteq \text{Expr}$ as all expressions $r$ whose immediate active sub-expressions are already values (or evaluated places $\hat{p}$) and which match the left-hand side of a base reduction rule in §3:
- Administrative/value-consuming redexes: $\mathsf{deref}(\ell)$, $\mathsf{let}\; P = v;\; e_2$, $\mathsf{var}\; x = v;\; e_2$, $\hat{p} \leftarrow v$, $v_0(\hat{a}_1, \dots, \hat{a}_n)$, $v_0 \mathbin{\triangleright} f(\hat{a}_1, \dots, \hat{a}_n)$, $T\{\overline{l_i : v_i}[, ..]\}$, $\{..v_0, \overline{\pi_{f,i} : v_i}\}$, $v.l$, $v_1[v_2]$, $\ominus v$, $v_1 \oplus v_2$, $v_1 \mathbin{\&\&} e_2$, $v_1 \mathbin{||} e_2$, $v_1 \mathbin{??} e_2$, $\mathsf{if}\; v\; \{e_2\}\; \mathsf{else}\; \{e_3\}$, $\mathsf{match}\; v\; \{\overline{\text{arm}}\}$, $\mathsf{match\_arms}(v, \dots)$, $\mathsf{guard\_eval}(v, v_g, \dots)$, $v \;\mathsf{is}\; P$, $\mathsf{while}\; e_1\; \{e_2\}$, $\mathsf{bounded\_fold}(v_{\text{xs}}, v_{\text{init}}, v_f)$, $v?$, $\mathsf{fail}\; v$, $\mathsf{catch}\; \Omega\; \{P \Rightarrow e_2\}$, $\mathsf{perform}\; L.op(v)$, $\mathsf{handle}\; \Omega \;\mathsf{with}\; H$, $\mathsf{resume}(v_k, v)$, $\mathsf{abort\_cont}(v_k, \Omega)$, $\mathsf{defer}\{e_d\}; e_b$, $\mathsf{on\_err}(x \Rightarrow e_h); e_b$, $\mathsf{compensate}(k)\{e_f\}\mathsf{on\_abort}\{e_c\}$, $\mathsf{with\_db\_tx}(\text{cap}, v_k)\{e_b\}$, $\mathsf{yield}(v)$, $\mathsf{checkpoint}()$, $\mathsf{parallel}\{\vec{e}\}$, $\mathsf{race}\{\vec{e}\}$, $\mathsf{timeout}(v_d)\{e_b\}$, $\mathsf{pack}\langle S, v \rangle$ (a value!), $\mathsf{unpack}\; v \;\mathsf{as}\; \langle \hat{S}, x \rangle \;\mathsf{in}\; e_2$, $D.\mathsf{on\_m}(\mathsf{var}\; \hat{p}, \overline{\hat{a}})$, $\mathsf{totalf64\_from}(v)$, $\mathsf{finitef64\_from}(v)$, $\mathsf{rescale}\langle S, \text{rm}\rangle(v)$, $\mathsf{extern\_call}(sym, \vec{v})$, $\mathsf{scope}(K_{\text{blk}}, \Omega)$, $\mathsf{masked}(b, \Omega, \Omega_{\text{orig}})$, plus **abort-propagating redexes** $E_{\text{elem}}[\Omega]$ for $\Omega \in \{\mathsf{Fail}, \mathsf{Cancel}, \mathsf{Halt}\}$ when $E_{\text{elem}}$ is not a boundary (`catch`, `handle`, `scope`, `masked`).

> **Lemma 2.1 (Value-Redex Disjointness):** $\text{Val} \cap \mathcal{R} = \emptyset$ and $\text{Outcome} \cap \mathcal{R} = \emptyset$.  
> *Proof:* Immediate by inspection of the outermost syntactic constructors of $\text{Val}$, $\text{Outcome}$, and $\mathcal{R}$. (Note: $\mathsf{pack}\langle S, v \rangle$ is in $\text{Val}$ once its payload is a value $v$; $\mathsf{pack}\langle S, e \rangle$ for $e \notin \text{Val}$ decomposes via $\mathsf{pack}\langle S, E \rangle$.) $\blacksquare$

> **Lemma 2.2 (Unique Decomposition — Enforcing ADR-093):**  
> For every closed, single-thread Core $\lambda_{\text{Gift}}$ expression $e$ (containing no unreduced $\mathsf{par\_run}$ / $\mathsf{race\_run}$ multi-branch administrative forms), **exactly one** of the following holds:
> 1. $e \in \text{Val} \cup \text{Outcome}$; or
> 2. There exists a **unique** pair $(E, r) \in \text{EvalCtx} \times \mathcal{R}$ such that $e = E[r]$.

*Proof (Structural Induction on $e$):*
- **Base cases:** If $e \in \text{Val} \cup \text{Outcome}$, Case (1) holds and Case (2) is impossible because $\text{Val} \cap \mathcal{R} = \emptyset$, $\text{Outcome} \cap \mathcal{R} = \emptyset$, and no non-trivial $E_{\text{elem}}$ produces a value or outcome. If $e$ is a nullary redex ($\mathsf{deref}(\ell)$, $\mathsf{checkpoint}()$, $\mathsf{continue}$), then $E = \square$ and $r = e$ is the unique decomposition.
- **Inductive step (Partition Principle):** Every compound expression constructor $C(e_1, \dots, e_n)$ has a **totally ordered sequence of active child positions** $(i_1, \dots, i_m)$ in the grammar of $E$ (matching strict lexical left-to-right source order, with short-circuit operators having $m = 1$, and assignment having place indices first then RHS):
  - **Subcase A (All active children are values/evaluated places):** If $\forall j \in \{1..m\}.\; e_{i_j} \in \text{Val}$ (or $\hat{p}$ for `var` places), then no non-trivial $E_{\text{elem}}$ matches $C(e_1, \dots, e_n)$ (since every $E_{\text{elem}}$ requires a non-value in its hole, or an $\Omega$ which is handled in Subcase B). Either $C(e_1, \dots, e_n) \in \text{Val}$ (e.g. tuple/record/constructor of values) or $C(e_1, \dots, e_n) \in \mathcal{R}$, giving the unique decomposition $(\square, C(e_1, \dots, e_n))$.
  - **Subcase B (Leftmost non-value active child is an abnormal outcome $\Omega$):** Let $k$ be the smallest index in $(i_1, \dots, i_m)$ with $e_{i_k} \notin \text{Val}$, and suppose $e_{i_k} = \Omega \in \{\mathsf{Fail}, \mathsf{Cancel}, \mathsf{Halt}\}$. Then $C(v_{i_1}, \dots, \Omega, \dots)$ is itself a unique boundary or abort-propagation redex, giving $(\square, e)$.
  - **Subcase C (Leftmost non-value active child is neither value nor outcome):** Let $k$ be the smallest index in $(i_1, \dots, i_m)$ with $e_{i_k} \notin \text{Val} \cup \text{Outcome}$. Because every preceding active child $j < k$ is a value (which cannot contain a redex by Lemma 2.1) and no clause of $E$ enters any child $j > k$ while child $k$ is non-value, the outermost elementary frame $E_{\text{elem}}$ with hole at position $i_k$ is **uniquely determined**. By the induction hypothesis on $e_{i_k}$, there is a unique $(E', r)$ such that $e_{i_k} = E'[r]$. Setting $E = E_{\text{elem}}[E']$ gives $e = E[r]$, and uniqueness follows from the uniqueness of both $E_{\text{elem}}$ and $(E', r)$.
- **Named arguments & pipelines:** In $v_0(\hat{a}_1, \dots, \hat{a}_{k-1}, \mathcal{A}[E], a_{k+1}, \dots, a_n)$, the grammar scans arguments strictly by their lexical position $1, \dots, n$ regardless of label $l$, and $\mathcal{P}[E]$ scans index expressions inside a `var` place strictly left-to-right. In $e_0 \mathbin{\triangleright} f(\vec{a})$, $e_0$ is strictly before $a_1, \dots, a_n$. Hence no two clauses of $E$ ever overlap. $\blacksquare$

---

## 3. Complete Small-Step Reduction Relation $\langle e, \sigma, K, \mu, \theta \rangle \xrightarrow{\alpha} \langle e', \sigma', K', \mu', \theta' \rangle$

Every step carries an observable event label $\alpha \in \{\tau, \mathsf{eff}(op, v), \mathsf{cancel}, \mathsf{crash}\}$. When $K, \mu, \theta$ are unchanged and $\mu = \mathsf{Unmasked}$, we omit them in pure rules via the lifting rule `[E-Pure-No-Cancel]`.

### 3.1 Context Lifting, Abnormal Outcome Propagation & `Never` ($\bot$) Absorption

$$\frac{
  \langle r, \sigma \rangle \xrightarrow{\alpha}_{\text{pure}} \langle e', \sigma' \rangle
}{
  \langle E[r], \sigma, K, \mu, \theta \rangle \xrightarrow{\alpha} \langle E[e'], \sigma', K, \mu, \theta \rangle
} \quad \textsc{[E-Pure-Ctx]}$$
*(Enforces `CCP-1`: pure redexes execute identically whether $\theta = \mathsf{None}$ or $\theta = \mathsf{PendingCancel}(\text{tid}, r)$—pure computation is NEVER preemptively cancelled.)*

**Immediate Reverse-LIFO Partial-Context Abort (`ADR-093` `[E-Abort-Ctx]`):**
Let $E_{\text{elem}}$ be any single-level non-boundary evaluation frame (i.e., $E_{\text{elem}} \notin \{\mathsf{catch}\; \square\;\{\dots\}, \mathsf{handle}\; \square \;\mathsf{with}\; H, \mathsf{scope}(K_{\text{blk}}, \square), \mathsf{masked}(b, \square, \Omega_0)\}$), and let $\mathsf{LeftTemps}(E_{\text{elem}}) = [v_1, \dots, v_m]$ be the list of already-materialized values strictly to the left of $\square$ in $E_{\text{elem}}$.
$$\frac{
  \Omega \in \{\mathsf{Fail}(v_{\text{err}}),\; \mathsf{Cancel}(\text{tid}, r),\; \mathsf{Halt}(h)\} \qquad
  \sigma' = \mathsf{DropTempsLIFO}([v_m, \dots, v_1], \sigma)
}{
  \langle E_{\text{elem}}[\Omega], \sigma, K, \mu, \theta \rangle \xrightarrow{\alpha_{\text{zeroize}}} \langle \Omega, \sigma', K, \mu, \theta \rangle
} \quad \textsc{[E-Abort-Ctx]}$$
where $\mathsf{DropTempsLIFO}$ drops $v_m, \dots, v_1$ in strict reverse order (releasing affine leases and emitting $\alpha_{\text{zeroize}} = \mathsf{eff}(\mathsf{ZeroizeBarrier}, \ell)$ if any $v_i$ contains `Secret<T>`, otherwise $\tau$).

**`Never` ($\bot$) Absorption (`ADR-096`, `LOCK-A27-C1`):**
Because $\llbracket \mathsf{Never} \rrbracket = \emptyset$, any expression $e_{\bot}$ of static type $\mathsf{Never}$ can never reduce to a value $v \in \text{Val}$; it either diverges or produces a control-flow exit ($\mathsf{Fail}$, $\mathsf{Cancel}$, $\mathsf{Halt}$, `return`, `break`, `continue`). Consequently, `[E-Abort-Ctx]` immediately absorbs any enclosing pipeline $E_{\bot} \mathbin{\triangleright} f(\vec{a})$, call $v(\vec{v}, E_{\bot}, \vec{e})$, or record literal without evaluating any downstream stage:
$$\frac{
  \Omega \in \{\mathsf{Fail}(v_e), \mathsf{Cancel}(\text{tid}, r), \mathsf{Halt}(h)\}
}{
  \langle \Omega \mathbin{\triangleright} f(a_1, \dots, a_n), \sigma \rangle \xrightarrow{\tau} \langle \Omega, \sigma \rangle
} \quad \textsc{[E-Never-Pipe-Absorb]}$$

---

### 3.2 Functions, Named Args, Pipelines, Closures & `let`/`var` Local Mutation

**1. Value-Mode Function Application ($\beta_v$):**
$$\frac{
  v_0 = \mathsf{clo}^Z((x_1, \dots, x_n), e_{\text{body}}, \rho_{\text{cap}}) \qquad
  (\sigma', \rho_{\text{args}}) = \mathsf{BindArgs}(\sigma, [x_1 \mapsto v_1, \dots, x_n \mapsto v_n])
}{
  \langle v_0(v_1, \dots, v_n), \sigma \rangle \xrightarrow{\tau} \langle \mathsf{subst}(e_{\text{body}}, \rho_{\text{cap}} \cup \rho_{\text{args}}), \sigma' \rangle
} \quad \textsc{[E-App-BetaV]}$$

**2. Named Arguments & Omitted Defaults (`ADR-093` `[EVAL-ARGS-NAMED]`):**
Let $v_0 = \mathsf{clo}^Z((\overline{x_i = d_i})_{i=1}^n, e_{\text{body}}, \rho_{\text{cap}})$ have formal parameters $(x_1, \dots, x_n)$ with optional pure default expressions $d_i$. Once all explicit arguments $\hat{a}_1, \dots, \hat{a}_m$ have been evaluated in **source order** (enforced by $E$ in §2.1), omitted parameters $x_{j_1}, \dots, x_{j_r}$ ($j_1 < \dots < j_r$, declaration order) are bound via nested `let`s before invoking $v_0$:
$$\frac{
  \pi = \mathsf{PermuteNamed}(\hat{a}_1, \dots, \hat{a}_m;\; x_1, \dots, x_n) \qquad
  \{j_1 < \dots < j_r\} = \{1..n\} \setminus \mathrm{dom}(\pi)
}{
  \langle v_0(\hat{a}_1, \dots, \hat{a}_m), \sigma \rangle \xrightarrow{\tau}
  \langle \mathsf{let}\; x_{j_1} = d_{j_1};\; \dots;\; \mathsf{let}\; x_{j_r} = d_{j_r};\; v_0(\hat{v}_1, \dots, \hat{v}_n), \sigma \rangle
} \quad \textsc{[E-App-Named]}$$
where $\hat{v}_i = \pi(i)$ for explicit args and $\hat{v}_i = x_i$ for defaulted args.

**3. Pipeline Reduction (`ADR-093` `[EVAL-PIPELINE]`):**
$$\frac{}{
  \langle v_0 \mathbin{\triangleright} f(\hat{a}_1, \dots, \hat{a}_m), \sigma \rangle \xrightarrow{\tau} \langle f(v_0, \hat{a}_1, \dots, \hat{a}_m), \sigma \rangle
} \quad \textsc{[E-Pipe]}$$

**4. Two-Phase MVS-2A `var`-Place Call (`ADR-093` `[EVAL-ARGS-VAR-2PHASE]`):**
Let $\mathsf{addr}(\hat{p}, \sigma)$ resolve a fully evaluated place $\hat{p} = \ell.l_1[v_1]\dots$ to its store path $\hat{\ell}$ (failing with $\mathsf{Fail}(\mathsf{BoundsErr})$ if any index $v_j$ is out of bounds in Zone B/C; statically proven in-bounds in Zone A). Define **place disjointness** $\hat{\ell}_1 \bowtie \hat{\ell}_2$ iff neither path is a prefix of the other (including distinct array indices $\ell[i] \bowtie \ell[j] \iff i \neq j$, modeling `split_at_mut`).
$$\frac{
  \begin{array}{c}
  v_0 = \mathsf{clo}^Z((\overline{\text{mode}_i\, x_i}), e_{\text{body}}, \rho_{\text{cap}}) \qquad
  \forall i \in \text{VarIdx}.\; \mathsf{addr}(\hat{p}_i, \sigma) = \mathsf{Ok}(\hat{\ell}_i) \\
  \forall i \neq j \in \text{VarIdx}.\; \hat{\ell}_i \bowtie \hat{\ell}_j
  \end{array}
}{
  \langle v_0(\hat{a}_1, \dots, \hat{a}_n), \sigma \rangle \xrightarrow{\tau}
  \langle e_{\text{body}}[\overline{\hat{\ell}_i / x_i}, \overline{v_m / x_m}, \rho_{\text{cap}}], \sigma \rangle
} \quad \textsc{[E-App-Var-2Phase]}$$

**5. Coherent Contract Dispatch (`ADR-043`, Lock A5):**
$$\frac{
  \Delta.\mathsf{CoherenceIndex}(E_{\text{eff}}\langle \overline{\tau} \rangle, op) = v_{\text{impl}}
}{
  \langle \mathsf{resolve}\; E_{\text{eff}}\langle \overline{\tau} \rangle.op(\hat{a}_1, \dots, \hat{a}_n), \sigma \rangle \xrightarrow{\tau}
  \langle v_{\text{impl}}(\hat{a}_1, \dots, \hat{a}_n), \sigma \rangle
} \quad \textsc{[E-Coherent-Resolve]}$$

**6. `let`, `let ... else`, `var` Allocation, Dereference & Local Mutation:**
$$\frac{
  \mathsf{match}(P, v, \sigma) \Downarrow \mathsf{Match}(\rho) \qquad
  (\sigma', K_{\text{drops}}) = \mathsf{AllocBindings}(\sigma, \rho)
}{
  \langle \mathsf{let}\; P = v;\; e_2, \sigma \rangle \xrightarrow{\tau} \langle \mathsf{scope}(K_{\text{drops}}, \mathsf{subst}(e_2, \rho)), \sigma' \rangle
} \quad \textsc{[E-Let-Match]}$$

$$\frac{
  \mathsf{match}(P, v, \sigma) \Downarrow \mathsf{NoMatch}
}{
  \langle \mathsf{let}\; P = v \;\mathsf{else}\; \{ e_{\text{div}} \};\; e_2, \sigma \rangle \xrightarrow{\tau} \langle e_{\text{div}}, \sigma \rangle
} \quad \textsc{[E-Let-Else-Fail]}$$

$$\frac{
  \ell = \sigma.\mathsf{next\_loc} \qquad
  \sigma' = \sigma[\sigma_{\text{mem}}[\ell \mapsto (v, \mathsf{sec}(v))],\; \mathsf{next\_loc} := \ell + 1]
}{
  \langle \mathsf{var}\; x = v;\; e_2, \sigma \rangle \xrightarrow{\tau}
  \langle \mathsf{scope}([\mathsf{AffineDropFrame}(\ell, \mathsf{kind}(v))], e_2[\ell / x]), \sigma' \rangle
} \quad \textsc{[E-Var-Alloc]}$$

$$\frac{
  \sigma_{\text{mem}}(\ell) = (v, \text{sec}) \qquad v \neq \bot_{\text{moved}}
}{
  \langle \mathsf{deref}(\ell), \sigma \rangle \xrightarrow{\tau} \langle v, \sigma \rangle
} \quad \textsc{[E-Deref]}$$

$$\frac{
  \mathsf{addr}(\hat{p}, \sigma) = \mathsf{Ok}(\hat{\ell}) \qquad
  \mathsf{read\_path}(\sigma_{\text{mem}}, \hat{\ell}) = v_{\text{old}} \qquad
  \sigma_1 = \mathsf{DropVal}(v_{\text{old}}, \sigma) \qquad
  \sigma' = \mathsf{write\_path}(\sigma_1, \hat{\ell}, v)
}{
  \langle \hat{p} \leftarrow v, \sigma \rangle \xrightarrow{\alpha_{\text{zeroize}}} \langle (), \sigma' \rangle
} \quad \textsc{[E-Assign]}$$
*(Note: By `E` in §2.1, all index expressions in $\hat{p}$ evaluated strictly L-to-R before $v$ was evaluated, and `write_path` performs an atomic MVS-2A commit after dropping $v_{\text{old}}$.)*

---

### 3.3 Record Construction, Defaults (`..`), Projection & Coalesced Functional Updates

**1. Record Construction with Explicit Source-Order Fields & Declaration-Order Defaults (Lock A10, `LOCK-A27-C9`):**
$$\frac{
  \{l'_1, \dots, l'_r\} = \mathsf{DeclFields}(T) \setminus \{l_1, \dots, l_m\} \quad \text{(in declaration order)}
}{
  \langle T\{ l_1 : v_1, \dots, l_m : v_m, \mathbin{..} \}, \sigma \rangle \xrightarrow{\tau}
  \langle T\{ l_1 : v_1, \dots, l_m : v_m, l'_1 : d_{l'_1}, \dots, l'_r : d_{l'_r} \}, \sigma \rangle
} \quad \textsc{[E-Rec-Default]}$$
Once all declared fields are values (no trailing `..`), $T\{ \overline{l_i : v_i} \}$ canonicalizes to the value $T\{ \overline{l_{\pi(i)} = v_{\pi(i)}} \}$ in declaration order (pure syntactic canonicalization, zero side-effect reorder).

**2. Record Field Projection:**
$$\frac{
  v = T\{ \dots, l = v_l, \dots \}
}{
  \langle v.l, \sigma \rangle \xrightarrow{\tau} \langle v_l, \sigma \rangle
} \quad \textsc{[E-Rec-Proj]}$$

**3. Coalesced Nested Record Update (`UpdateTrie`, Lock A10 & Perceus Reuse `ADR-107`):**
Let $\mathsf{ApplyTrie}(v_0, [\pi_{f,1} \mapsto v_1, \dots, \pi_{f,m} \mapsto v_m])$ construct the coalesced path trie over $v_0$ and apply updates in index order (so duplicate paths deterministically keep the rightmost written value $v_j$, dropping overwritten intermediates in reverse order):
$$\frac{
  v' = \mathsf{ApplyTrie}(v_0, [\pi_{f,1} \mapsto v_1, \dots, \pi_{f,m} \mapsto v_m])
}{
  \langle \{ \mathbin{..} v_0,\; \pi_{f,1} : v_1, \dots, \pi_{f,m} : v_m \}, \sigma \rangle \xrightarrow{\tau} \langle v', \sigma \rangle
} \quad \textsc{[E-Rec-Update]}$$
*(By Theorem `T14` Perceus/FBIP Equivalence, when $v_0$ is uniquely owned at its last use, in-place mutation in `L1-MemIR` is observationally bisimilar to `[E-Rec-Update]`.)*

**4. Map Literals & Repeat Literals (Lock A11, `ADR-093`):**
- `[v; N]` evaluates `v` **strictly once** (requires `T: Copy`), then produces the length-$N$ array value $[v, \dots, v]$.
- `[k_1: v_1, \dots, k_n: v_n]` inserts pairs in order $1 \to n$; on key collision $\mathsf{Eq.eq}(k_i, k_j) = \mathsf{true}$ ($i < j$), $v_j$ overwrites $v_i$ and $v_i$ is dropped at insertion $j$.

---

### 3.4 Sum/ADT Construction, Complete Maranget Pattern Matching (`PatOr`, `when`, `is`) & Short-Circuit Ops

#### 3.4.1 Total Deterministic Pattern-Matching Judgment $\mathsf{match}(P, v, \sigma) \Downarrow \text{Res}$

Define $\text{Res} ::= \mathsf{Match}(\rho) \mid \mathsf{NoMatch}$ where $\rho : \mathcal{X} \rightharpoonup (\text{Value} \times \{\mathsf{Let}, \mathsf{Var}\})$ is a finite binding map:

$$\begin{aligned}
&\frac{}{\mathsf{match}(\_, v, \sigma) \Downarrow \mathsf{Match}(\emptyset)} \quad \textsc{[M-Wild]}
\qquad
\frac{}{\mathsf{match}(x, v, \sigma) \Downarrow \mathsf{Match}(\{x \mapsto (v, \mathsf{Let})\})} \quad \textsc{[M-VarLet]} \\[6pt]
&\frac{}{\mathsf{match}(\mathsf{var}\; x, v, \sigma) \Downarrow \mathsf{Match}(\{x \mapsto (v, \mathsf{Var})\})} \quad \textsc{[M-VarMut]}
\qquad
\frac{\mathsf{Eq.eq}(\pi, v) = \mathsf{true}}{\mathsf{match}(\pi, v, \sigma) \Downarrow \mathsf{Match}(\emptyset)} \quad \textsc{[M-Lit-Ok]} \\[6pt]
&\frac{\mathsf{Eq.eq}(\pi, v) = \mathsf{false}}{\mathsf{match}(\pi, v, \sigma) \Downarrow \mathsf{NoMatch}} \quad \textsc{[M-Lit-No]}
\qquad
\frac{\mathsf{Ord.le}(\pi_1, v) \land \mathsf{Ord.lt}(v, \pi_2)}{\mathsf{match}(\pi_1 \mathbin{..} \pi_2, v, \sigma) \Downarrow \mathsf{Match}(\emptyset)} \quad \textsc{[M-RangeExcl-Ok]} \\[6pt]
&\frac{\mathsf{Ord.le}(\pi_1, v) \land \mathsf{Ord.le}(v, \pi_2)}{\mathsf{match}(\pi_1 \mathbin{..=} \pi_2, v, \sigma) \Downarrow \mathsf{Match}(\emptyset)} \quad \textsc{[M-RangeIncl-Ok]}
\qquad
\frac{\mathsf{match}(P, v, \sigma) \Downarrow \mathsf{Match}(\rho)}{\mathsf{match}(K(P), K(v), \sigma) \Downarrow \mathsf{Match}(\rho)} \quad \textsc{[M-Ctor-Ok]} \\[6pt]
&\frac{K_1 \neq K_2}{\mathsf{match}(K_1(P), K_2(v), \sigma) \Downarrow \mathsf{NoMatch}} \quad \textsc{[M-Ctor-No]}
\qquad
\frac{\mathsf{match}(P, v, \sigma) \Downarrow \mathsf{Match}(\rho)}{\mathsf{match}(P \;\mathsf{as}\; x, v, \sigma) \Downarrow \mathsf{Match}(\rho \uplus \{x \mapsto (v, \mathsf{Let})\})} \quad \textsc{[M-As]} \\[6pt]
&\frac{\forall i \in \{1..n\}.\; \mathsf{match}(P_i, v_i, \sigma) \Downarrow \mathsf{Match}(\rho_i)}{\mathsf{match}((P_1, \dots, P_n), (v_1, \dots, v_n), \sigma) \Downarrow \mathsf{Match}(\biguplus_{i=1}^n \rho_i)} \quad \textsc{[M-Tuple-Ok]} \\[6pt]
&\frac{\exists k.\; (\forall i < k.\; \mathsf{match}(P_i, v_i, \sigma) \Downarrow \mathsf{Match}(\_)) \land \mathsf{match}(P_k, v_k, \sigma) \Downarrow \mathsf{NoMatch}}{\mathsf{match}((P_1, \dots, P_n), (v_1, \dots, v_n), \sigma) \Downarrow \mathsf{NoMatch}} \quad \textsc{[M-Tuple-No]} \\[6pt]
&\frac{\mathsf{match}(P_1, v, \sigma) \Downarrow \mathsf{Match}(\rho)}{\mathsf{match}(P_1 \mid P_2, v, \sigma) \Downarrow \mathsf{Match}(\rho)} \quad \textsc{[M-Or-Left]}
\qquad
\frac{\mathsf{match}(P_1, v, \sigma) \Downarrow \mathsf{NoMatch} \qquad \mathsf{match}(P_2, v, \sigma) \Downarrow \text{Res}}{\mathsf{match}(P_1 \mid P_2, v, \sigma) \Downarrow \text{Res}} \quad \textsc{[M-Or-Right]}
\end{aligned}$$
*(Records and slices follow `[M-Tuple-Ok]`/`[M-Tuple-No]` field-by-field / element-by-element left-to-right, binding `..rest` to the middle sub-slice. By Lock A14 `Law OR-1`, `P_1 | P_2` statically guarantees $\mathrm{dom}(\rho_1) = \mathrm{dom}(\rho_2)$ with identical types, mutability modes, and Mode-3 security labels, so permuted bindings like `.A(x, y) | .B(y, x)` evaluate cleanly and initialize each `var` binding strictly once.)*

#### 3.4.2 `match` with `when` Guards, `is` Narrowing & Short-Circuit Operators

$$\frac{}{
  \langle \mathsf{match}\; v\; \{ \overline{\text{arm}_i} \}, \sigma \rangle \xrightarrow{\tau} \langle \mathsf{match\_arms}(v, \overline{\text{arm}_i}), \sigma \rangle
} \quad \textsc{[E-Match-Init]}$$

$$\frac{
  \mathsf{match}(P_1, v, \sigma) \Downarrow \mathsf{Match}(\rho) \qquad
  (\sigma', K_{\text{drops}}) = \mathsf{AllocBindings}(\sigma, \rho)
}{
  \langle \mathsf{match\_arms}(v, (P_1 \Rightarrow e_1) :: \overline{\text{arms}}), \sigma \rangle \xrightarrow{\tau}
  \langle \mathsf{scope}(K_{\text{drops}}, \mathsf{subst}(e_1, \rho)), \sigma' \rangle
} \quad \textsc{[E-Match-Arm-Ok]}$$

$$\frac{
  \mathsf{match}(P_1, v, \sigma) \Downarrow \mathsf{Match}(\rho) \qquad
  (\sigma', K_{\text{drops}}) = \mathsf{AllocBindings}(\sigma, \rho)
}{
  \langle \mathsf{match\_arms}(v, (P_1 \;\mathsf{when}\; g_1 \Rightarrow e_1) :: \overline{\text{arms}}), \sigma \rangle \xrightarrow{\tau}
  \langle \mathsf{guard\_eval}(v, \mathsf{subst}(g_1, \rho), (\rho, K_{\text{drops}}), e_1, \overline{\text{arms}}), \sigma' \rangle
} \quad \textsc{[E-Match-Guard-Enter]}$$

$$\frac{}{
  \langle \mathsf{guard\_eval}(v, \mathsf{true}, (\rho, K_{\text{drops}}), e_1, \overline{\text{arms}}), \sigma \rangle \xrightarrow{\tau}
  \langle \mathsf{scope}(K_{\text{drops}}, \mathsf{subst}(e_1, \rho)), \sigma \rangle
} \quad \textsc{[E-Match-Guard-True]}$$

$$\frac{
  \sigma' = \mathsf{DropFramesLIFO}(K_{\text{drops}}, \sigma)
}{
  \langle \mathsf{guard\_eval}(v, \mathsf{false}, (\rho, K_{\text{drops}}), e_1, \overline{\text{arms}}), \sigma \rangle \xrightarrow{\alpha_{\text{zeroize}}}
  \langle \mathsf{match\_arms}(v, \overline{\text{arms}}), \sigma' \rangle
} \quad \textsc{[E-Match-Guard-False]}$$

$$\frac{
  \mathsf{match}(P_1, v, \sigma) \Downarrow \mathsf{NoMatch}
}{
  \langle \mathsf{match\_arms}(v, (P_1 \;[\mathsf{when}\; g_1] \Rightarrow e_1) :: \overline{\text{arms}}), \sigma \rangle \xrightarrow{\tau}
  \langle \mathsf{match\_arms}(v, \overline{\text{arms}}), \sigma \rangle
} \quad \textsc{[E-Match-Arm-Miss]}$$
*(By Theorem `T10` Maranget + `QF_LIA` interval-union exhaustiveness + `Uninhabited(τ)` pruning `LOCK-A27-C1`, $\mathsf{match\_arms}(v, \epsilon)$ is **provably unreachable** in every well-typed program.)*

**`is` Pattern Test (Lock A14 — flow-sensitive occurrence typing):**
$$\frac{\mathsf{match}(P, v, \sigma) \Downarrow \mathsf{Match}(\_)}{\langle v \;\mathsf{is}\; P, \sigma \rangle \xrightarrow{\tau} \langle \mathsf{true}, \sigma \rangle} \quad \textsc{[E-Is-True]}
\qquad
\frac{\mathsf{match}(P, v, \sigma) \Downarrow \mathsf{NoMatch}}{\langle v \;\mathsf{is}\; P, \sigma \rangle \xrightarrow{\tau} \langle \mathsf{false}, \sigma \rangle} \quad \textsc{[E-Is-False]}$$

**Short-Circuit Binary Operators (`&&`, `||`, `??`):**
$$\begin{aligned}
\langle \mathsf{false} \mathbin{\&\&} e_2, \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{false}, \sigma \rangle \quad \textsc{[E-And-F]} &
\langle \mathsf{true} \mathbin{\&\&} e_2, \sigma \rangle &\xrightarrow{\tau} \langle e_2, \sigma \rangle \quad \textsc{[E-And-T]} \\
\langle \mathsf{true} \mathbin{||} e_2, \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{true}, \sigma \rangle \quad \textsc{[E-Or-T]} &
\langle \mathsf{false} \mathbin{||} e_2, \sigma \rangle &\xrightarrow{\tau} \langle e_2, \sigma \rangle \quad \textsc{[E-Or-F]} \\
\langle \mathsf{Some}(v) \mathbin{??} e_2, \sigma \rangle &\xrightarrow{\tau} \langle v, \sigma \rangle \quad \textsc{[E-Null-Some]} &
\langle \mathsf{None} \mathbin{??} e_2, \sigma \rangle &\xrightarrow{\tau} \langle e_2, \sigma \rangle \quad \textsc{[E-Null-None]}
\end{aligned}$$

---

### 3.5 Error Propagation (`?`, `fail`, `catch`) & Algebraic Effects (`perform` / `handle` — Deep & One-Shot)

#### 3.5.1 Unified `?`, `fail`, and `catch` (Locks A8, A9, A25)

$$\begin{aligned}
\langle \mathsf{Ok}(v)?, \sigma \rangle &\xrightarrow{\tau} \langle v, \sigma \rangle \quad \textsc{[E-Try-Ok]} &
\langle \mathsf{Err}(v_e)?, \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{Fail}(v_e), \sigma \rangle \quad \textsc{[E-Try-Err]} \\
\langle \mathsf{Some}(v)?, \sigma \rangle &\xrightarrow{\tau} \langle v, \sigma \rangle \quad \textsc{[E-Try-Some]} &
\langle \mathsf{None}?, \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{return}\; \mathsf{None}, \sigma \rangle \quad \textsc{[E-Try-None]}
\end{aligned}$$
*(Note `[E-Try-None]`: Per `ADR-093` §3, `Option::None?` in a `-> U?` function exits as a normal `Ok(None)` return — running `defer`, NOT `on_err` or `compensate`!)*

$$\begin{aligned}
\langle \mathsf{fail}\; v, \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{Fail}(v), \sigma \rangle \quad \textsc{[E-Fail]} \\
\langle \mathsf{catch}\; v\; \{ P \Rightarrow e_2 \}, \sigma \rangle &\xrightarrow{\tau} \langle v, \sigma \rangle \quad \textsc{[E-Catch-Ok]} \\
\frac{\mathsf{match}(P, v_e, \sigma) \Downarrow \mathsf{Match}(\rho)}{\langle \mathsf{catch}\; \mathsf{Fail}(v_e)\; \{ P \Rightarrow e_2 \}, \sigma \rangle \xrightarrow{\tau} \langle \mathsf{subst}(e_2, \rho), \sigma \rangle} &\quad \textsc{[E-Catch-Fail-Hit]} \\
\frac{\mathsf{match}(P, v_e, \sigma) \Downarrow \mathsf{NoMatch}}{\langle \mathsf{catch}\; \mathsf{Fail}(v_e)\; \{ P \Rightarrow e_2 \}, \sigma \rangle \xrightarrow{\tau} \langle \mathsf{Fail}(v_e), \sigma \rangle} &\quad \textsc{[E-Catch-Fail-Miss]} \\
\frac{\Omega \in \{\mathsf{Cancel}(\text{tid}, r),\; \mathsf{Halt}(h)\}}{\langle \mathsf{catch}\; \Omega\; \{ P \Rightarrow e_2 \}, \sigma \rangle \xrightarrow{\tau} \langle \Omega, \sigma \rangle} &\quad \textsc{[E-Catch-Bypass]}
\end{aligned}$$
*(Enforces `E-REC-CATCH-HALT`: `catch` NEVER intercepts `Cancel` or `Halt`.)*

#### 3.5.2 Algebraic Effects `perform` / `handle` (Deep & One-Shot Delimited Continuations, Lock A7)

Let $H = \{ \mathsf{ret}(x) \Rightarrow e_{\text{ret}};\; \overline{op_i(x_i, k_i) \Rightarrow e_i} \}$.

**1. Normal Return & Abnormal Outcome Through `handle`:**
$$\frac{}{
  \langle \mathsf{handle}\; v \;\mathsf{with}\; H, \sigma \rangle \xrightarrow{\tau} \langle e_{\text{ret}}[v / x], \sigma \rangle
} \quad \textsc{[E-Handle-Ret]}$$

$$\frac{
  \Omega \in \{\mathsf{Fail}(v_e), \mathsf{Cancel}(\text{tid}, r), \mathsf{Halt}(h)\}
}{
  \langle \mathsf{handle}\; \Omega \;\mathsf{with}\; H, \sigma \rangle \xrightarrow{\tau} \langle \Omega, \sigma \rangle
} \quad \textsc{[E-Handle-Abort]}$$

**2. Deep, One-Shot Delimited Continuation Capture (`[E-Perform-Handle]`):**
When $\mathsf{perform}\; L.op(v)$ reaches the innermost enclosing handler $H$ with $\mathsf{handles}(H, L.op)$ via a handler-free delimited context $E_{\neg L}$ (with inner cleanup stack $K_{\text{inner}}$ extracted from any $\mathsf{scope}$ frames inside $E_{\neg L}$):
$$\frac{
  \begin{array}{c}
  (op(x, k) \Rightarrow e_{\text{op}}) \in H \qquad
  \kappa_k = \sigma.\mathsf{next\_cap} \\
  \sigma' = \sigma[\kappa[\kappa_k \mapsto \mathsf{ContLive}],\; \mathsf{next\_cap} := \kappa_k + 1] \\
  v_k = \mathsf{cont}(\kappa_k, E_{\neg L}, K_{\text{inner}}, H)
  \end{array}
}{
  \langle \mathsf{handle}\; E_{\neg L}[\mathsf{perform}\; L.op(v)] \;\mathsf{with}\; H, \sigma, K, \mu, \theta \rangle
  \xrightarrow{\tau}
  \langle \mathsf{scope}([\mathsf{ContGuard}(\kappa_k, v_k)],\; e_{\text{op}}[v / x,\; v_k / k]), \sigma', K, \mu, \theta \rangle
} \quad \textsc{[E-Perform-Handle]}$$

**3. One-Shot Deep Resume (`[E-Resume-Once]`):**
Resuming consumes linear capability $\kappa_k : \mathsf{ContLive} \to \mathsf{ContUsed}$ and **re-installs** the deep handler $H$ around $E_{\neg L}[v]$:
$$\frac{
  v_k = \mathsf{cont}(\kappa_k, E_{\neg L}, K_{\text{inner}}, H) \qquad
  \sigma.\kappa(\kappa_k) = \mathsf{ContLive} \qquad
  \sigma' = \sigma[\kappa[\kappa_k \mapsto \mathsf{ContUsed}]]
}{
  \langle \mathsf{resume}(v_k, v), \sigma, K, \mu, \theta \rangle
  \xrightarrow{\tau}
  \langle \mathsf{handle}\; E_{\neg L}[v] \;\mathsf{with}\; H, \sigma', K, \mu, \theta \rangle
} \quad \textsc{[E-Resume-Once]}$$
*(If $\sigma.\kappa(\kappa_k) \neq \mathsf{ContLive}$, `[E-Resume-Double]` transitions deterministically to $\mathsf{Halt}(\mathsf{DoubleResume})$ with $\xrightarrow{\mathsf{crash}}$—provably unreachable under affine `Cont` typing `T4`/`T5`.)*

**4. Mandatory Affine Cancel Finalizer (`Abort(Cont)` on Unconsumed Continuation):**
When the handler arm $e_{\text{op}}$ exits its $\mathsf{scope}([\mathsf{ContGuard}(\kappa_k, v_k)], \Omega)$ without having consumed $\kappa_k$ (i.e., $\sigma.\kappa(\kappa_k) = \mathsf{ContLive}$), the guard transitions $\kappa_k \mapsto \mathsf{ContAborted}$ and triggers `Abort(Cont)` to unwind $K_{\text{inner}}$ in strict LIFO order before returning $\Omega$:
$$\frac{
  \sigma.\kappa(\kappa_k) = \mathsf{ContLive} \qquad
  \sigma' = \sigma[\kappa[\kappa_k \mapsto \mathsf{ContAborted}]] \qquad
  \Omega_{\text{unwind}} = \mathsf{if}\; \Omega = \mathsf{Ok}(\_) \;\mathsf{then}\; \mathsf{Cancel}(\text{tid}, \mathsf{ParentCancelled}) \;\mathsf{else}\; \Omega
}{
  \langle \mathsf{scope}([\mathsf{ContGuard}(\kappa_k, \mathsf{cont}(\kappa_k, E_{\neg L}, K_{\text{inner}}, H))], \Omega), \sigma, K, \mu, \theta \rangle
  \xrightarrow{\tau}
  \langle \mathsf{unwind}(K_{\text{inner}}, \Omega_{\text{unwind}}, \Omega), \sigma', K, \mu, \theta \rangle
} \quad \textsc{[E-Cont-AutoAbort]}$$
If $\sigma.\kappa(\kappa_k) = \mathsf{ContUsed}$, the guard pops silently with $\langle \Omega, \sigma, K, \mu, \theta \rangle$.

**5. Top-Level Unhandled Effect Observation (`[E-Perform-Obs]`):**
When $\mathsf{perform}\; L.op(v)$ reaches top level ($E_{\neg L}$ with no enclosing handler for $L$, e.g., host I/O `Net`/`Fs`/`Clock`/`Outbox`):
$$\frac{
  \text{no handler for } L \text{ in } E_{\neg L} \qquad
  \mu = \mathsf{Unmasked} \implies \theta = \mathsf{None} \qquad
  \mathsf{HostOracle}(L.op, v, \sigma) = (\Omega_{\text{res}}, \sigma')
}{
  \langle E_{\neg L}[\mathsf{perform}\; L.op(v)], \sigma, K, \mu, \theta \rangle
  \xrightarrow{\mathsf{eff}(L.op, v)}
  \langle E_{\neg L}[\Omega_{\text{res}}], \sigma', K, \mu, \theta \rangle
} \quad \textsc{[E-Perform-Obs]}$$

---

### 3.6 Structured Concurrency (`parallel`, `race`, `timeout`), Cooperative Cancellation & Masked Cleanup (`defer`, `on_err`, `compensate`)

#### 3.6.1 Cooperative Cancellation Point Law (`CCP-1..5`, Lock A25)

Let $\text{CP} ::= \mathsf{perform}\; L_{\text{susp}}.op(v) \mid \mathsf{yield}(v) \mid \mathsf{parallel}\{\vec{e}\} \mid \mathsf{race}\{\vec{e}\} \mid \mathsf{timeout}(v_d)\{e_b\} \mid \mathsf{checkpoint}()$ be the **closed set of the 4 legal Cancellation Point classes** (`CP-1..CP-4`). No other expression in Core $\lambda_{\text{Gift}}$ ever inspects $\theta$.

**1. Unmasked Cancellation Observation (`[E-Cancel-At-CP]`):**
$$\frac{
  r \in \text{CP} \qquad \mu = \mathsf{Unmasked} \qquad \theta = \mathsf{PendingCancel}(\text{tid}, r_c)
}{
  \langle E[r], \sigma, K, \mathsf{Unmasked}, \mathsf{PendingCancel}(\text{tid}, r_c) \rangle
  \xrightarrow{\mathsf{cancel}}
  \langle E[\mathsf{Cancel}(\text{tid}, r_c)], \sigma, K, \mathsf{Unmasked}, \mathsf{PendingCancel}(\text{tid}, r_c) \rangle
} \quad \textsc{[E-Cancel-At-CP]}$$

**2. Masked Cleanup Deferral (`[E-Cancel-Masked-Defer]`):**
$$\frac{
  r \in \text{AllowedCleanupCP} \qquad \mu = \mathsf{Masked}(b) \qquad b.\text{fuel} > 0 \land \sigma.\text{clk}.t_{\text{now}} < b.t_{\text{dl}} \qquad
  \langle r, \sigma \rangle \xrightarrow{\alpha} \langle e', \sigma' \rangle
}{
  \langle E[r], \sigma, K, \mathsf{Masked}(b), \theta \rangle
  \xrightarrow{\alpha}
  \langle E[e'], \sigma', K, \mathsf{Masked}(b[\text{fuel} := b.\text{fuel} - 1]), \theta \rangle
} \quad \textsc{[E-Cancel-Masked-Defer]}$$

**3. Masked Cleanup Budget Exhaustion $\implies$ `Halt` (`[E-Cancel-Mask-Exhausted]`):**
$$\frac{
  \mu = \mathsf{Masked}(b) \qquad (b.\text{fuel} = 0 \;\lor\; \sigma.\text{clk}.t_{\text{now}} \ge b.t_{\text{dl}})
}{
  \langle e, \sigma, K, \mathsf{Masked}(b), \theta \rangle
  \xrightarrow{\mathsf{crash}}
  \langle \mathsf{Halt}(\mathsf{CleanupBudgetExhausted}), \sigma, K, \mathsf{Unmasked}, \theta \rangle
} \quad \textsc{[E-Cancel-Mask-Exhausted]}$$

#### 3.6.2 Masked LIFO Cleanup Frame Unwinding (`defer`, `on_err`, `compensate`, `R-Affine-Drop`)

Registration pushes a frame onto the enclosing lexical $\mathsf{scope}(K_{\text{blk}}, \cdot)$ (strict LIFO order):
$$\begin{aligned}
\langle \mathsf{defer}\{ e_d \};\; e_b, \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{scope}([\mathsf{DeferFrame}(e_d)], e_b), \sigma \rangle \\
\langle \mathsf{on\_err}(x \Rightarrow e_h);\; e_b, \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{scope}([\mathsf{OnErrFrame}(x.\, e_h)], e_b), \sigma \rangle \\
\langle \mathsf{compensate}(k)\{ e_f \}\mathsf{on\_abort}\{ e_c \}, \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{scope}([\mathsf{CompensateFrame}(k, e_c, b_{\text{saga}})], e_f), \sigma \rangle
\end{aligned}$$

When $\mathsf{scope}(F :: K_{\text{rest}}, \Omega)$ completes with terminal outcome $\Omega \in \{\mathsf{Ok}(v), \mathsf{Fail}(v_e), \mathsf{Cancel}(\text{tid}, r), \mathsf{Halt}(h)\}$, frame $F$ unwinds strictly according to the **4-Way Outcome Cleanup Matrix (`CLN-1`, Lock A25, `LOCK-A27-C1`)**:

1. **`DeferFrame(e_d)` — Runs Masked on `Ok | Fail | Cancel`, Skipped on `Halt`:**
   $$\frac{\Omega \in \{\mathsf{Ok}(v), \mathsf{Fail}(v_e), \mathsf{Cancel}(\text{tid}, r)\}}{\langle \mathsf{scope}(\mathsf{DeferFrame}(e_d) :: K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle \xrightarrow{\tau} \langle \mathsf{scope}(K_{\text{rest}}, \mathsf{masked}(b_{\text{cln}}, e_d, \Omega)), \sigma, K, \mathsf{Masked}(b_{\text{cln}}), \theta \rangle} \quad \textsc{[E-Unwind-Defer-Run]}$$
   $$\frac{\Omega = \mathsf{Halt}(h)}{\langle \mathsf{scope}(\mathsf{DeferFrame}(e_d) :: K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle \xrightarrow{\tau} \langle \mathsf{scope}(K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle} \quad \textsc{[E-Unwind-Defer-SkipHalt]}$$

2. **`OnErrFrame(x. e_h)` — Runs Masked on `Fail(v_e)` Only, Skipped on `Ok | Cancel | Halt`:**
   $$\frac{\Omega = \mathsf{Fail}(v_e)}{\langle \mathsf{scope}(\mathsf{OnErrFrame}(x.\, e_h) :: K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle \xrightarrow{\tau} \langle \mathsf{scope}(K_{\text{rest}}, \mathsf{masked}(b_{\text{cln}}, e_h[v_e/x], \Omega)), \sigma, K, \mathsf{Masked}(b_{\text{cln}}), \theta \rangle} \quad \textsc{[E-Unwind-OnErr-Run]}$$
   $$\frac{\Omega \in \{\mathsf{Ok}(v), \mathsf{Cancel}(\text{tid}, r), \mathsf{Halt}(h)\}}{\langle \mathsf{scope}(\mathsf{OnErrFrame}(x.\, e_h) :: K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle \xrightarrow{\tau} \langle \mathsf{scope}(K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle} \quad \textsc{[E-Unwind-OnErr-Skip]}$$

3. **`CompensateFrame(k, e_c, b_{\text{saga}})` — Promoted on `Ok`, Runs Masked with `IDEMP-2` Tombstone on `Fail | Cancel`, Frozen on `Halt` (Laws `R5`–`R7`):**
   $$\frac{\Omega = \mathsf{Ok}(v)}{\langle \mathsf{scope}(\mathsf{CompensateFrame}(k, e_c, b_{\text{saga}}) :: K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle \xrightarrow{\tau} \langle \mathsf{scope}(K_{\text{rest}}, \Omega), \sigma, \mathsf{PromoteSaga}(K, k, e_c, b_{\text{saga}}), \mu, \theta \rangle} \quad \textsc{[E-Unwind-Comp-Ok]}$$
   $$\frac{\Omega \in \{\mathsf{Fail}(v_e), \mathsf{Cancel}(\text{tid}, r)\} \qquad k_{\text{comp}} = \mathsf{BLAKE3}(\text{"GIFT:IDEMP:COMP:V1\textbackslash 0"} \parallel k)}{\langle \mathsf{scope}(\mathsf{CompensateFrame}(k, e_c, b_{\text{saga}}) :: K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle \xrightarrow{\tau} \langle \mathsf{scope}(K_{\text{rest}}, \mathsf{masked}(b_{\text{saga}}, \mathsf{CompTx}(k, k_{\text{comp}}, e_c), \Omega)), \sigma, K, \mathsf{Masked}(b_{\text{saga}}), \theta \rangle} \quad \textsc{[E-Unwind-Comp-Run]}$$
   $$\frac{\Omega = \mathsf{Halt}(h) \qquad \sigma' = \sigma[\text{idemp}[(t, k)] \mapsto \mathsf{Halted}(h)]}{\langle \mathsf{scope}(\mathsf{CompensateFrame}(k, e_c, b_{\text{saga}}) :: K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle \xrightarrow{\tau} \langle \mathsf{scope}(K_{\text{rest}}, \Omega), \sigma', K, \mu, \theta \rangle} \quad \textsc{[E-Unwind-Comp-FreezeHalt]}$$

4. **`AffineDropFrame(\ell, \text{kind})` — Runs O(1) Uninterruptibly on ALL 4 Outcomes (incl. `Halt`):**
   $$\frac{\sigma' = \mathsf{ReleaseAffine}(\sigma, \ell, \text{kind})}{\langle \mathsf{scope}(\mathsf{AffineDropFrame}(\ell, \text{kind}) :: K_{\text{rest}}, \Omega), \sigma, K, \mu, \theta \rangle \xrightarrow{\alpha_{\text{zeroize}}} \langle \mathsf{scope}(K_{\text{rest}}, \Omega), \sigma', K, \mu, \theta \rangle} \quad \textsc{[E-Unwind-AffineDrop]}$$
   where $\alpha_{\text{zeroize}} = \mathsf{eff}(\mathsf{ZeroizeBarrier}, \ell)$ when $\text{kind} = \mathsf{SecretZeroize}$ (`ADR-105`), else $\tau$.

5. **Masked Cleanup Exit (Preserving Triggering Outcome $\Omega_{\text{orig}}$, `LOCK-A27-C1`):**
   $$\frac{}{\langle \mathsf{masked}(b, (), \Omega_{\text{orig}}), \sigma, K, \mathsf{Masked}(b'), \theta \rangle \xrightarrow{\tau} \langle \Omega_{\text{orig}}, \sigma, K, \mathsf{Unmasked}, \theta \rangle} \quad \textsc{[E-Masked-Done]}$$
   $$\frac{}{\langle \mathsf{masked}(b, \mathsf{Halt}(h), \Omega_{\text{orig}}), \sigma, K, \mathsf{Masked}(b'), \theta \rangle \xrightarrow{\mathsf{crash}} \langle \mathsf{Halt}(h), \sigma, K, \mathsf{Unmasked}, \theta \rangle} \quad \textsc{[E-Masked-Halt]}$$

#### 3.6.3 Structured Concurrency (`parallel`, `race`, `timeout`) & `PersistedCps` Crash-Restart

Represent each active child branch $i \in \{1..n\}$ as a local task state $b_i = \langle e_i, K_i, \mu_i, \theta_i \rangle$ sharing the disjoint store $\sigma$ (MVS-2A `[T-PAR-DISJOINT]` guarantees pairwise disjoint write locations across live branches).

**1. `parallel { e_1, ..., e_n }` (Structured Tree Join `TREE-JOIN-1..4`):**
$$\frac{\theta = \mathsf{None}}{\langle \mathsf{parallel}\{ e_1, \dots, e_n \}, \sigma, K, \mu, \theta \rangle \xrightarrow{\tau} \langle \mathsf{par\_run}(\overline{\langle e_i, \epsilon, \mathsf{Unmasked}, \mathsf{None} \rangle}), \sigma, K, \mu, \theta \rangle} \quad \textsc{[E-Par-Fork]}$$

$$\frac{
  \langle e_k, \sigma, K_k, \mu_k, \theta_k \rangle \xrightarrow{\alpha} \langle e'_k, \sigma', K'_k, \mu'_k, \theta'_k \rangle
}{
  \langle \mathsf{par\_run}(\dots, b_k, \dots), \sigma, K, \mu, \theta \rangle \xrightarrow{\alpha} \langle \mathsf{par\_run}(\dots, b'_k, \dots), \sigma', K, \mu, \theta \rangle
} \quad \textsc{[E-Par-Step]}$$

$$\frac{
  b_k = \langle \Omega_k, \epsilon, \_, \_ \rangle \qquad \Omega_k \in \{\mathsf{Fail}(\_), \mathsf{Cancel}(\_, \_), \mathsf{Halt}(\_)\} \qquad
  \exists j \neq k.\; \theta_j = \mathsf{None}
}{
  \langle \mathsf{par\_run}(\overline{b_i}), \sigma, K, \mu, \theta \rangle \xrightarrow{\mathsf{cancel}}
  \langle \mathsf{par\_run}(\overline{\mathsf{latch}(b_i, \mathsf{SiblingFailed}(k))}), \sigma, K, \mu, \theta \rangle
} \quad \textsc{[E-Par-Propagate]}$$

$$\frac{
  \forall i \in \{1..n\}.\; b_i = \langle \Omega_i, \epsilon, \mathsf{Unmasked}, \_ \rangle \qquad
  \Omega_{\text{all}} = \Omega_1 \sqcup_{\mathcal{O}} \dots \sqcup_{\mathcal{O}} \Omega_n
}{
  \langle \mathsf{par\_run}(\overline{b_i}), \sigma, K, \mu, \theta \rangle \xrightarrow{\tau} \langle \Omega_{\text{all}}, \sigma, K, \mu, \theta \rangle
} \quad \textsc{[E-Par-Join]}$$
*(Parent NEVER exits until 100% of branches have drained their masked cleanup frames to $K_i = \epsilon$.)*

**2. `race { e_1, ..., e_n }` (First Winner + Mandatory `DrainingLosers`):**
- Forks identically to `[E-Par-Fork]` into $\mathsf{race\_run}(\overline{b_i})$ and steps via `[E-Race-Step]`.
- When branch $w$ first reaches terminal $\Omega_w \in \{\mathsf{Ok}(v), \mathsf{Fail}(v_e), \mathsf{Halt}(h)\}$, `[E-Race-Win]` latches $\mathsf{PendingCancel}(\text{tid}_j, \mathsf{RaceLost}(w))$ onto every loser $j \neq w$ and transitions to $\mathsf{race\_drain}(w, \Omega_w, \overline{b_j}_{j \neq w})$.
- Once all losers finish masked cleanup ($b_j = \langle \Omega_j, \epsilon, \mathsf{Unmasked}, \_ \rangle$), `[E-Race-Join]` returns $\mathsf{Halt}(h)$ if any branch (winner or loser) produced $\mathsf{Halt}(h)$, otherwise $\Omega_w$.

**3. `timeout(v_d) { e_body }`:**
- Initializes $\mathsf{timeout\_run}(\sigma.\text{clk}.t_{\text{now}} + v_d,\; \langle e_{\text{body}}, \epsilon, \mathsf{Unmasked}, \mathsf{None} \rangle)$.
- When $\sigma.\text{clk}.t_{\text{now}} \ge t_{\text{dl}}$ and $\theta_b = \mathsf{None}$, latches $\theta_b := \mathsf{PendingCancel}(\text{tid}, \mathsf{DeadlineExceeded}(t_{\text{dl}}))$ (`[E-Timeout-Latch]`), which is observed at the child's next `CP` and drained cleanly before returning $\mathsf{Cancel}(\text{tid}, \mathsf{DeadlineExceeded}(t_{\text{dl}}))$ (or $\mathsf{Ok}(v)$ if the child completed before reaching a `CP`, honoring `TF-1`).

**4. `PersistedCps` Crash & Durable Restart (`[E-Crash-Restart]`, Axiom A2 / Lock A18):**
$$\frac{
  \text{live } \mathsf{GSP2} \text{ checkpoint } (e_{\text{cps}}, \rho_{\text{live}}, t_{\text{tenant}}, \text{lease\_id}) \in \sigma_{\text{db}} \qquad
  \mathsf{DurableLease.reverify}(\text{lease\_id}, t_{\text{tenant}}) = \mathsf{Ok}
}{
  \langle e, \sigma, K, \mu, \theta \rangle \xrightarrow{\mathsf{crash}}
  \langle \mathsf{decay\_stale}(e_{\text{cps}}, \rho_{\text{live}}), (\emptyset, \emptyset, \sigma_{\text{db}}, \text{idemp}, \text{clk}'), \epsilon, \mathsf{Unmasked}, \mathsf{None} \rangle
} \quad \textsc{[E-Crash-Restart]}$$
where volatile RAM $\sigma_{\text{mem}}$ is discarded, durable $\sigma_{\text{db}}$ and $\text{idemp}$ survive intact, and $\mathsf{decay\_stale}$ wraps every persistent design value $D\langle s, \text{ver}, f \rangle$ in $\mathsf{StaleView}(\cdot)$ (`TS-CPS-2`). If `reverify` fails with tenant mismatch $\implies \mathsf{Halt}(\mathsf{TenantIsolationViolation})$; if revoked $\implies \mathsf{Cancel}(\text{tid}, \mathsf{LeaseRevoked})$.

---

### 3.7 `Design<*>` Existential Pack/Unpack & Optimistic Typestate CAS (Locks A6, A18, `LOCK-A27-C7`)

$$\frac{
  v = D\langle s, \text{ver}, v_f \rangle \qquad s \in S
}{
  \langle \mathsf{pack}\langle S, v \rangle \text{ as } D\langle * \rangle, \sigma \rangle \in \text{Val}
} \quad \textsc{[V-Design-Pack]}$$

$$\frac{
  v_1 = \mathsf{pack}\langle S, D\langle s, \text{ver}, v_f \rangle \rangle \text{ as } D\langle * \rangle
}{
  \langle \mathsf{unpack}\; v_1 \;\mathsf{as}\; \langle \hat{S}, x \rangle \;\mathsf{in}\; e_2, \sigma \rangle
  \xrightarrow{\tau}
  \langle e_2[S / \hat{S},\; D\langle s, \text{ver}, v_f \rangle / x], \sigma \rangle
} \quad \textsc{[E-Design-Unpack]}$$
*(Static Skolem Non-Escape `T9`: $\hat{S} \notin \mathrm{fv}(T_{\text{out}}) \cup \mathrm{fv}(\varepsilon)$ guarantees no value or escaping closure typed with $\hat{S}$ leaks past `unpack`.)*

$$\frac{
  \mathsf{addr}(\hat{p}, \sigma) = \mathsf{Ok}(\hat{\ell}) \qquad
  \mathsf{read\_path}(\sigma_{\text{mem}}, \hat{\ell}) = D\langle s, \text{ver}, v_f \rangle \qquad
  \sigma_{\text{db}}(t, D, v_f.\text{id}) = (s, \text{ver}, \_) \qquad
  s \in S_{\text{from}} \qquad
  \mathsf{exec\_on\_m}(v_f, \overline{\hat{a}}) = (v_{\text{ret}}, v'_f)
}{
  \langle D.\mathsf{on\_m}(\mathsf{var}\; \hat{p}, \overline{\hat{a}}), \sigma \rangle
  \xrightarrow{\mathsf{eff}(\mathsf{DbWrite}, (D, v_f.\text{id}, s_{\text{to}}, \text{ver}+1))}
  \langle v_{\text{ret}}, \sigma[\hat{\ell} \mapsto D\langle s_{\text{to}}, \text{ver}+1, v'_f \rangle,\; \sigma_{\text{db}}[(t, D, v_f.\text{id}) \mapsto (s_{\text{to}}, \text{ver}+1, v'_f)]] \rangle
} \quad \textsc{[E-Design-On-CAS-Ok]}$$
If $\sigma_{\text{db}}(t, D, v_f.\text{id}) \neq (s, \text{ver}, \_)$ or $s \notin S_{\text{from}}$, `[E-Design-On-CAS-Conflict]` transitions deterministically to $\mathsf{Fail}(\mathsf{DbErr.StateConflict})$.

---

### 3.8 `TotalF64` / `FiniteF64`, Checked Arithmetic Primitives & Zone C FFI Firewall (Locks A10, A13, A17, `LOCK-A27-C3/C6`)

#### 3.8.1 `TotalF64` & `FiniteF64` Bit-Exact IEEE-754 Quarantine (`ADR-094`, `LOCK-A27-C3`)

Let $b \in \{0, 1\}^{64}$ be an IEEE-754 binary64 bit vector, $\mathsf{is\_nan64}(b) \iff (b[62:52] = \texttt{0x7FF}) \land (b[51:0] \neq 0)$, and $\mathsf{is\_inf64}(b) \iff (b[62:52] = \texttt{0x7FF}) \land (b[51:0] = 0)$. Define:
$$\mathsf{canon64}(b) \triangleq \begin{cases} \texttt{0x7FF8\_0000\_0000\_0000} & \text{if } \mathsf{is\_nan64}(b) \\ b & \text{otherwise} \end{cases}$$
$$\mathsf{ord\_key64}(b) \triangleq b \oplus \begin{cases} \texttt{0x7FFF\_FFFF\_FFFF\_FFFF} & \text{if } b[63] = 1 \\ \texttt{0x0000\_0000\_0000\_0000} & \text{if } b[63] = 0 \end{cases}$$

$$\begin{aligned}
\langle \mathsf{totalf64\_from}(\mathsf{f64}(b)), \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{totalf64}(\mathsf{canon64}(b)), \sigma \rangle \quad \textsc{[E-TotalF64-From]} \\
\langle \mathsf{Eq.eq}(\mathsf{totalf64}(b_1), \mathsf{totalf64}(b_2)), \sigma \rangle &\xrightarrow{\tau} \langle (b_1 =_{\text{bv64}} b_2), \sigma \rangle \quad \textsc{[E-TotalF64-Eq]} \\
\langle \mathsf{Ord.cmp}(\mathsf{totalf64}(b_1), \mathsf{totalf64}(b_2)), \sigma \rangle &\xrightarrow{\tau} \langle \mathsf{cmp}_{\text{signed64}}(\mathsf{ord\_key64}(b_1), \mathsf{ord\_key64}(b_2)), \sigma \rangle \quad \textsc{[E-TotalF64-Cmp]}
\end{aligned}$$
*(Guarantees $-\infty < -\text{fin} < -0.0 < +0.0 < +\text{fin} < +\infty < +\text{qNaN}_{\text{canon}}$ with `-0.0 != +0.0`, matching `QF_BV` SMT lowering bit-for-bit per `LOCK-A27-C3`.)*

For `FiniteF64`:
$$\frac{\neg\mathsf{is\_nan64}(b) \land \neg\mathsf{is\_inf64}(b) \qquad b' = \mathsf{if}\; b = \texttt{0x8000\_0000\_0000\_0000}\;\mathsf{then}\;\texttt{0x0000\_0000\_0000\_0000}\;\mathsf{else}\; b}{\langle \mathsf{finitef64\_from}(\mathsf{f64}(b)), \sigma \rangle \xrightarrow{\tau} \langle \mathsf{Ok}(\mathsf{finitef64}(b')), \sigma \rangle} \quad \textsc{[E-FiniteF64-Ok]}$$
$$\frac{\mathsf{is\_nan64}(b) \lor \mathsf{is\_inf64}(b)}{\langle \mathsf{finitef64\_from}(\mathsf{f64}(b)), \sigma \rangle \xrightarrow{\tau} \langle \mathsf{Fail}(\mathsf{FloatErr.NonFinite}), \sigma \rangle} \quad \textsc{[E-FiniteF64-Fail]}$$

#### 3.8.2 Checked & Propagating Integer / `Decimal<S>` Arithmetic Primitives

For fixed-width integer type $w \in \{\mathsf{I8..I128}, \mathsf{U8..U128}\}$ with mathematical range $[\mathsf{min}_w, \mathsf{max}_w]$ and operation $\oplus \in \{+, -, *, /, \%\}$:
1. **Explicitly Propagating Checked Ops (`+?`, `-?`, `*?`, `/?`, `%?`):**
   $$\frac{
     (\oplus \in \{/, \%\} \implies n_2 \neq 0) \qquad r = n_1 \oplus_{\mathbb{Z}} n_2 \qquad \mathsf{min}_w \le r \le \mathsf{max}_w
   }{
     \langle \mathsf{int}_w(n_1) \oplus_{\text{chk}?} \mathsf{int}_w(n_2), \sigma \rangle \xrightarrow{\tau} \langle \mathsf{int}_w(r), \sigma \rangle
   } \quad \textsc{[E-ArithChk-Ok]}$$
   $$\frac{
     (\oplus \in \{/, \%\} \land n_2 = 0)
   }{
     \langle \mathsf{int}_w(n_1) \oplus_{\text{chk}?} \mathsf{int}_w(n_2), \sigma \rangle \xrightarrow{\tau} \langle \mathsf{Fail}(\mathsf{ArithErr.DivByZero}), \sigma \rangle
   } \quad \textsc{[E-ArithChk-Div0]}$$
   $$\frac{
     (\oplus \in \{/, \%\} \implies n_2 \neq 0) \qquad (n_1 \oplus_{\mathbb{Z}} n_2 < \mathsf{min}_w \;\lor\; n_1 \oplus_{\mathbb{Z}} n_2 > \mathsf{max}_w)
   }{
     \langle \mathsf{int}_w(n_1) \oplus_{\text{chk}?} \mathsf{int}_w(n_2), \sigma \rangle \xrightarrow{\tau} \langle \mathsf{Fail}(\mathsf{ArithErr.Overflow}), \sigma \rangle
   } \quad \textsc{[E-ArithChk-Ovfl]}$$
   *(Division `/` and `%` on signed integers use truncating toward zero; `MIN / -1` triggers `[E-ArithChk-Ovfl]`.)*
2. **Standard Ops (`+`, `-`, `*`, `/`, `%`):**
   - In **Zone A (`core_m0`)**, Wall 2 (`GFC1 v2`) statically proves $\mathsf{min}_w \le n_1 \oplus_{\mathbb{Z}} n_2 \le \mathsf{max}_w$ and $n_2 \neq 0$, so `[E-Arith-Ok]` is **total** (zero runtime trap, zero `Halt` per Lock A26).
   - In **Zone B/C**, out-of-range standard arithmetic deterministically traps (never UB, never silent two's-complement wrap); explicit `Wrap<U>` reduces modulo $2^w$ (`[E-Wrap-Arith]`), and `Sat<U>` clamps to $[\mathsf{min}_w, \mathsf{max}_w]$ (`[E-Sat-Arith]`).
3. **Exact `Decimal<S>` / `Money<C>` Single-Rounding `EuclidScale` (`ADR-095`, `T27`):**
   $$\frac{
     q = \mathsf{round}_{\text{rm}}(n \cdot 10^{S_{\text{to}} - S_{\text{from}}}) \qquad q \in [\mathsf{min}_{\text{I128}}, \mathsf{max}_{\text{I128}}]
   }{
     \langle \mathsf{rescale}\langle S_{\text{to}}, \text{rm} \rangle(\mathsf{dec}(n, S_{\text{from}})), \sigma \rangle \xrightarrow{\tau} \langle \mathsf{dec}(q, S_{\text{to}}), \sigma \rangle
   } \quad \textsc{[E-Dec-Rescale]}$$
   (computed in exact `I256` with single rounding mode $\text{rm} \in \{\mathsf{HalfEven}, \mathsf{Floor}, \mathsf{Ceil}, \mathsf{Trunc}\}$).

#### 3.8.3 Zone C `extern_call` FFI Panic Firewall (Locks A17, A23, `LOCK-A27-C6`)

$$\frac{
  \mathsf{ForeignExec}(sym, \vec{v}, \sigma) = (\mathsf{Ok}(v_{\text{raw}}), \sigma') \qquad
  v_{\text{res}} = \mathsf{Untrusted}(\mathsf{zero\_pad\_strip}(v_{\text{raw}}))
}{
  \langle \mathsf{extern\_call}(sym, \vec{v}), \sigma \rangle \xrightarrow{\mathsf{eff}(\mathsf{Ffi}, (sym, \vec{v}))} \langle v_{\text{res}}, \sigma' \rangle
} \quad \textsc{[E-Ffi-Ok]}$$
$$\frac{
  \mathsf{ForeignExec}(sym, \vec{v}, \sigma) = (\mathsf{UnwindPanic}, \sigma')
}{
  \langle \mathsf{extern\_call}(sym, \vec{v}), \sigma \rangle \xrightarrow{\mathsf{crash}} \langle \mathsf{Halt}(\mathsf{FfiPanicContainment}), \sigma', \dots \rangle
} \quad \textsc{[E-Ffi-PanicWall]}$$

---

## 4. Determinism Theorem (Single-Thread)

We now prove that for every pure or single-thread Core $\lambda_{\text{Gift}}$ configuration (with deterministic host oracle $\mathsf{HostOracle}$ and deterministic monotonic counters $\sigma.\mathsf{next\_loc}$, $\sigma.\mathsf{next\_cap}$), the small-step reduction relation is a **partial function**—guaranteeing **zero undefined behavior (UB)** and **zero unspecified evaluation order**.

### 4.1 Supporting Determinism Lemmas

> **Lemma 4.1 (Deterministic Pattern Matching):**  
> For every pattern $P$, value $v$, and store $\sigma$, there is **at most one** result $\text{Res} \in \{\mathsf{Match}(\rho), \mathsf{NoMatch}\}$ such that $\mathsf{match}(P, v, \sigma) \Downarrow \text{Res}$.  
> *Proof:* By structural induction on $P$. Every constructor of $P$ has pairwise disjoint premises: `[M-Lit-Ok]`/`[M-Lit-No]` partition on total `Eq.eq` (`ADR-094`); `[M-Or-Left]`/`[M-Or-Right]` partition strictly on whether $\mathsf{match}(P_1, v, \sigma)$ yields $\mathsf{Match}(\_)$ or $\mathsf{NoMatch}$; `[M-Tuple-Ok]`/`[M-Tuple-No]` partition on whether all sub-patterns match or a least index $k$ fails. $\blacksquare$

> **Lemma 4.2 (Base Redex Disjointness):**  
> For every single-thread redex $r \in \mathcal{R}$ (excluding concurrent $\mathsf{par\_run}$ / $\mathsf{race\_run}$), store $\sigma$, frame stack $K$, mask $\mu$, and latch $\theta$, there is **at most one** base reduction rule applicable to $\langle r, \sigma, K, \mu, \theta \rangle$, and its output $\langle e', \sigma', K', \mu', \theta' \rangle$ and label $\alpha$ are uniquely determined.  
> *Proof:* By exhaustive case analysis over all rules in §3.1–§3.8:
> 1. **Cancellation vs. Execution Partition:** If $\mu = \mathsf{Masked}(b)$ and ($b.\text{fuel} = 0 \lor t_{\text{now}} \ge b.t_{\text{dl}}$), ONLY `[E-Cancel-Mask-Exhausted]` applies. Otherwise, if $r \in \text{CP}$, $\mu = \mathsf{Unmasked}$, and $\theta = \mathsf{PendingCancel}(\text{tid}, r_c)$, ONLY `[E-Cancel-At-CP]` applies (`[E-Perform-Obs]` explicitly requires $\mu = \mathsf{Unmasked} \implies \theta = \mathsf{None}$). If $r \notin \text{CP}$, `[E-Cancel-At-CP]` cannot apply and ONLY the pure redex rule applies.
> 2. **Boundary & Cleanup Frames:** For $\mathsf{scope}(F :: K_{\text{rest}}, \Omega)$, the 4 frame tags (`DeferFrame`, `OnErrFrame`, `CompensateFrame`, `AffineDropFrame`) are syntactically disjoint, and within each tag the rules partition the 4-way Outcome lattice $\{\mathsf{Ok}, \mathsf{Fail}, \mathsf{Cancel}, \mathsf{Halt}\}$ exhaustively and disjointly.
> 3. **Effects & Continuations:** `[E-Perform-Handle]` applies iff an enclosing handler in $E$ handles $L.op$ (taking the unique innermost handler via $E_{\neg L}$); `[E-Perform-Obs]` applies iff no enclosing handler handles $L.op$. `[E-Resume-Once]` and `[E-Resume-Double]` partition on $\sigma.\kappa(\kappa_k) = \mathsf{ContLive}$ vs. $\neq \mathsf{ContLive}$.
> 4. **Control Flow, Arithmetic & Allocation:** `if`, `&&`, `||`, `??`, `?`, `catch`, `match_arms`, `guard_eval`, `is`, `TotalF64`, `FiniteF64`, checked arithmetic (`[E-ArithChk-Ok/Div0/Ovfl]`), and `Design` CAS (`[E-Design-On-CAS-Ok/Conflict]`) all partition on mutually exclusive value tags or total decidable predicates. Store/capability allocation uses deterministic counters $\sigma.\mathsf{next\_loc}$ and $\sigma.\mathsf{next\_cap}$. $\blacksquare$

### 4.2 Main Determinism Theorem

> **Theorem 4.3 (Single-Thread Operational Determinism):**  
> Let $\mathcal{C} = \langle e, \sigma, K, \mu, \theta \rangle$ be any closed, well-typed, single-thread Core $\lambda_{\text{Gift}}$ configuration (with deterministic `HostOracle` and no active multi-branch $\mathsf{par\_run}$/$\mathsf{race\_run}$ node). If:
> $$\mathcal{C} \xrightarrow{\alpha_1} \mathcal{C}_1 \qquad \text{and} \qquad \mathcal{C} \xrightarrow{\alpha_2} \mathcal{C}_2$$
> then $\alpha_1 = \alpha_2$ and $\mathcal{C}_1 = \mathcal{C}_2$ (strict syntactic identity, with no nondeterministic location choice).

*Proof:*
1. **Mask-Exhaustion Preemption Check:** If $\mu = \mathsf{Masked}(b)$ and ($b.\text{fuel} = 0 \lor \sigma.\text{clk}.t_{\text{now}} \ge b.t_{\text{dl}}$), then by Lemma 4.2(1), both transitions must derive from `[E-Cancel-Mask-Exhausted]`, yielding $\alpha_1 = \alpha_2 = \mathsf{crash}$ and $\mathcal{C}_1 = \mathcal{C}_2 = \langle \mathsf{Halt}(\mathsf{CleanupBudgetExhausted}), \sigma, K, \mathsf{Unmasked}, \theta \rangle$.
2. **Non-Exhausted Configuration:** Assume the mask budget is not exhausted. Since $\mathcal{C}$ steps, $e \notin \text{Val} \cup \text{Outcome}$ (values and outcomes have no outgoing transitions). By **Lemma 2.2 (Unique Decomposition)**, there exists a **unique** evaluation context $E$ and a **unique** redex $r \in \mathcal{R}$ such that $e = E[r]$.
3. **Unique Rule Application:** Both derivations $\mathcal{C} \xrightarrow{\alpha_1} \mathcal{C}_1$ and $\mathcal{C} \xrightarrow{\alpha_2} \mathcal{C}_2$ must decompose $e$ into the exact same $(E, r)$ and apply a base rule to $r$ (either lifted through $E$ via `[E-Pure-Ctx]`/`[E-Cancel-At-CP]`/`[E-Cancel-Masked-Defer]`, or capturing the unique innermost handler-free $E_{\neg L}$ in `[E-Perform-Handle]`/`[E-Perform-Obs]`).
4. **Conclusion:** By **Lemma 4.1 (Deterministic Pattern Matching)** and **Lemma 4.2 (Base Redex Disjointness)**, the exact same rule applies with the exact same deterministic store/capability transition, yielding $\alpha_1 = \alpha_2$ and $\mathcal{C}_1 = \mathcal{C}_2$. $\blacksquare$

> **Corollary 4.4 (Zero Undefined Behavior & 3-Backend Bit-Exact Parity):**  
> Combining **Theorem 4.3** with Progress (`T4`) and Preservation (`T5`), every closed well-typed single-thread Gift v1.0 program defines a **unique** finite or infinite labeled transition sequence $\mathcal{C}_0 \xrightarrow{\alpha_1} \mathcal{C}_1 \xrightarrow{\alpha_2} \cdots$ (zero UB, zero unspecified evaluation order). Under `SimRuntime` DST (`T31`), extending the configuration with the deterministic `EventPQ` priority order (`P_CANCEL(0) < P_COMPLETION(1) < P_TIMER(2) < P_SPAWN(3) < P_POOL_WAKE(4)`) lifts Theorem 4.3 to **full concurrent `parallel`/`race`/`timeout` programs**, guaranteeing bit-exact `CausalHash` parity across `Rust-0`, `gift-vm`, and `SimRuntime`.

---

## 5. Mechanization Hook & 25-Law Constitutional Compliance

### 5.1 Lean 4 / Iris-Rocq Extraction Map (Theorems `T4`–`T15`, `T20`–`T32`)

| Semantic Component (This Doc) | Lean 4 Mechanization Target | Iris/Rocq Mechanization Target | Discharged Theorems |
| :--- | :--- | :--- | :--- |
| Syntax (`Expr`, `Val`, `Outcome`, `Pat`, `EvalCtx`, `Frame`) | Mutual `inductive` types + `plug : EvalCtx -> Expr -> Expr` | Coq `Inductive` + `ectx_language` instance (`iris.program_logic`) | `T4`, `T5`, `T6`, `T10` |
| Unique Decomposition (`Lemma 2.2`) | Total recursive `decompose : Expr -> Val ⊕ Outcome ⊕ (EvalCtx × Redex)` + soundness/uniqueness proofs | `head_step` / `prim_step` determinacy lemma | `T4`, `T30`, `T31` |
| Small-Step Relation $\xrightarrow{\alpha}$ (§3.1–§3.8) | `inductive Step : Config -> ObsLabel -> Config -> Prop` | `iris_prim_step` with ghost-state store $\sigma_{\text{mem}} * \kappa * \sigma_{\text{db}}$ | `T5`, `T11`, `T12`, `T20`, `T21`, `T25` |
| `TotalF64` / `Decimal<S>` / Checked Ops (§3.8) | `BitVec 64` + `Int` exact functions (`decide` / Bitwuzla) | Shared pure arithmetic module | `T27`, `T28` |
| Determinism (`Theorem 4.3`) | `theorem step_deterministic : Step c α₁ c₁ → Step c α₂ c₂ → α₁ = α₂ ∧ c₁ = c₂` | Single-thread adequacy corollary | `T29`, `T30`, `T31` |

### 5.2 Supreme Audit Constitution (25-Law) Verification

- **Laws 1–3 (Zero Fear, Pure Design Only, Full Rationale):** 100% pure formal mathematical specification; zero Rust implementation code authored; all ADR-093..ADR-112 invariants preserved verbatim.
- **Laws 4–7 (Zero `@`, 7 Constructs, 30 Keywords, Law 7 Naming):** `+0` global keywords, `+0` `@` tokens, `+0` EBNF productions (`169` frozen).
- **Laws 11–15 (5 Impossibilities, Minimal Wall 2 `{syn, sha2}`, Evidence Lattice, 3-Zone Isolation, MVS-2A):** `+0` LOC Wall 2 TCB; Zone A totality and zero-`Halt` invariant formally isolated; MVS-2A Two-Phase disjointness $\hat{\ell}_1 \bowtie \hat{\ell}_2$ baked directly into `[E-App-Var-2Phase]` and `[E-Assign]`.
- **Laws 18–25 (Mode-3 IFC, Outbox/Saga, Exact Financial Math, Zero-Drift SSOT):** `ZeroizeBarrier` on `Secret<T>` drop, `CommittedOk -> Compensated` tombstone in `[E-Unwind-Comp-Run]`, `I256` `EuclidScale` in `[E-Dec-Rescale]`, and 100% alignment with Class A1–A28 (`ADR-001`–`ADR-112`, `LOCK-A27-C1`–`C10`).
