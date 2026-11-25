# 100. Formal Security Proofs: Mode 3 IFC, TINI, Multi-Tenant Isolation, Constant-Time Execution & Taint Safety

**Document ID:** `100_FORMAL_SECURITY_IFC_TINI_AND_CONSTANT_TIME_PROOF.md`  
**Milestone:** Milestone 42 — Deepest Class A Formalization (Track 11)  
**Status:** Frozen v1.0 Class A Formal Proof Specification  
**Mode:** Pure Design & Formal Mathematics Only (Zero Rust Implementation)  
**Cross-References:** `91_FORMAL_CORE_LAMBDA_GIFT_SMALL_STEP_SEMANTICS.md` (Doc 91), `92_FORMAL_CORE_LAMBDA_GIFT_TYPING_AND_EFFECT_JUDGMENTS.md` (Doc 92), `93_FORMAL_SOUNDNESS_PROOFS_PROGRESS_PRESERVATION_EFFECTS.md` (Doc 93), `94_FORMAL_MVS2A_OWNERSHIP_STACK_BOUND_AND_PERCEUS_PROOF.md` (Doc 94), `95_FORMAL_WALL2_TCB_SOUNDNESS_AND_GFC1_PROOF_KERNEL.md` (Doc 95), `96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md` (Doc 96), `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (Doc 98), `63_ENGINEERING_DETAIL_SUPPLY_CHAIN_CRYPTO_SECRETS_AND_ZERO_TRUST_CI.md` (Doc 63), `69_V1_LOCK_VARIANCE_SUBTYPING_AND_EXISTENTIAL_SOUNDNESS.md` (Doc 69), `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` (Doc 83), `ADR-023`, `ADR-032`, `ADR-040`

---

## 0. Threat Model, Attacker Hierarchy & Formal Scope

This document establishes the complete, self-contained formal security metatheory for **Gift v1.0 Mode 3 Information-Flow Control (IFC)**, **Multi-Tenant Isolation**, **Constant-Time Secret Execution**, and **Ingress Taint Integrity**. All theorems are formulated directly over Core $\lambda_{\text{Gift}}$ v2 (Docs 91–93), MVS-2A affine ownership (Doc 94), Wall 2 `TaintGate` verification (Doc 95), and `PersistedCps<S>` durable continuations (Doc 96).

### 0.1 Formal Adversary Hierarchy

We prove security against four distinct, formally parameterized adversaries:

| Adversary | Clearance / Position | Observation Channel | Target Theorem |
| :--- | :--- | :--- | :--- |
| $\mathcal{A}_{\mathsf{Pub}}$ | Public external observer ($L = \mathsf{Public}$) | Public outputs $\mathcal{O} = (\mathcal{O}_{\text{log}}, \mathcal{O}_{\text{http}}, \mathcal{O}_{\text{err}}, \mathcal{O}_{\text{fmt}})$: structured logs, HTTP responses, `ErrorTrace`/`CoreErr`, `Debug`/`Display` | **Theorem S1 (TINI)** |
| $\mathcal{A}_{T_1}$ | Authenticated malicious tenant holding only `TenantCap<T1>` ($L = \mathsf{Tenant}(T_1)$) | All public outputs plus $T_1$-partitioned DB rows, cache entries, `PersistedCps` frames, and return values | **Theorem S2 (Multi-Tenant Isolation)** |
| $\mathcal{A}_{\mathsf{CT}}$ | Co-resident microarchitectural timing & cache adversary | Full leakage trace $\mathcal{T}_{\text{leak}} \in \mathcal{E}_{\text{leak}}^*$ recording every branch direction, memory read/write address, variable-time op, allocation size, and post-drop dead memory | **Theorem S3 (Constant-Time Leakage Freedom)** |
| $\mathcal{A}_{\mathsf{Inj}}$ | Untrusted external ingress adversary | Arbitrary byte/Unicode/homoglyph/Bidi payloads injected via HTTP, RPC, CLI, file I/O, or Zone C FFI | **Theorem S4 (Taint Integrity)** |

### 0.2 Honest Boundary Manifesto Alignment (Fundamental Law #4)

In accordance with Gift v1.0's **Honest Boundary Manifesto** (`ADR-040`), we draw an exact mathematical boundary between what is **proved inside Core $\lambda_{\text{Gift}}$ v2 / CT-IR** and what belongs to the **compiler/hardware Trusted Computing Base (TCB)**:

1. **Proven Mathematically in This Document**:
   - Termination-insensitive non-interference (TINI) across all public sinks, error traces, formatting, reflection, and `PersistedCps` yields (**Theorem S1**).
   - Strict read, write, and inference isolation across tenants $T_1 \neq T_2$ in DB, cache, search, and durable continuations (**Theorem S2**).
   - Program-counter and memory-address leakage-trace equality for equal-length `Secret<T>` inputs plus zero post-drop memory residue (**Theorem S3**).
   - Mandatory move-consuming `TaintGate` / `verify` mediation (Unicode 16.0.0 NFC/NFKC/UTS #39/Bidi/Stream-Safe) on every path from `Untrusted<T>` to SQL, HTML, shell, or Zone A `core_m0` sinks (**Theorem S4**).
   - Non-interfering end-to-end composition of S1–S4 (**Theorem S5**).
2. **Explicitly Outside Pure Language Semantics (Mitigated by Defense-in-Depth TCB)**:
   - Speculative execution (Spectre/Meltdown), physical power/EM side channels, and optimizing backend passes (e.g., LLVM `Select` $\to$ branch lowering). Gift mitigates these outside the calculus via `subtle` optimization barriers, `zeroize` volatile scrubs, and mandatory CI binary verification (`cargo-checkct`, `BINSEC/Rel` relational symbolic execution on compiled machine code, and `dudect-bencher` statistical timing regression gates; Doc 63).
   - Termination and wall-clock progress channels in non-`Secret<T>` code (TINI assumes both runs terminate; timing-sensitive non-interference for `Secret<T>` is proved separately as a strong lockstep bisimulation in Theorem S3).

---

## 1. Security Lattice, Integrity Lattice, `pc_stale` & Labeled Operational Semantics

### 1.1 Confidentiality Lattice $\mathcal{L}_C$

Let $\mathcal{T}$ be a countably infinite set of opaque runtime tenant identifiers (disjoint from $\mathsf{Public}$ and $\mathsf{Secret}$).

**Definition 1.1 (Confidentiality Lattice).**
The confidentiality lattice is the bounded complete lattice
$$\mathcal{L}_C \;=\; \big(\{\mathsf{Public}, \mathsf{Secret}\} \cup \{\mathsf{Tenant}(t) \mid t \in \mathcal{T}\},\; \sqsubseteq_C,\; \sqcup_C,\; \sqcap_C,\; \bot_C,\; \top_C\big)$$
with bottom $\bot_C = \mathsf{Public}$, top $\top_C = \mathsf{Secret}$, and partial order $\sqsubseteq_C$ defined as the reflexive closure of:
$$\forall t \in \mathcal{T}.\quad \mathsf{Public} \;\sqsubseteq_C\; \mathsf{Tenant}(t) \;\sqsubseteq_C\; \mathsf{Secret}$$
with distinct tenants strictly incomparable:
$$\forall t_1, t_2 \in \mathcal{T}.\quad t_1 \neq t_2 \implies \mathsf{Tenant}(t_1) \not\sqsubseteq_C \mathsf{Tenant}(t_2) \;\land\; \mathsf{Tenant}(t_2) \not\sqsubseteq_C \mathsf{Tenant}(t_1).$$

**Join ($\sqcup_C$) and Meet ($\sqcap_C$) Operations:**

$$c_1 \sqcup_C c_2 \;=\; \begin{cases} c_2 & \text{if } c_1 = \mathsf{Public} \\ c_1 & \text{if } c_2 = \mathsf{Public} \\ \mathsf{Tenant}(t) & \text{if } c_1 = c_2 = \mathsf{Tenant}(t) \\ \mathsf{Secret} & \text{otherwise (including } c_1 = \mathsf{Tenant}(t_1), c_2 = \mathsf{Tenant}(t_2), t_1 \neq t_2 \text{)} \end{cases}$$

$$c_1 \sqcap_C c_2 \;=\; \begin{cases} c_2 & \text{if } c_1 = \mathsf{Secret} \\ c_1 & \text{if } c_2 = \mathsf{Secret} \\ \mathsf{Tenant}(t) & \text{if } c_1 = c_2 = \mathsf{Tenant}(t) \\ \mathsf{Public} & \text{otherwise (including } c_1 = \mathsf{Tenant}(t_1), c_2 = \mathsf{Tenant}(t_2), t_1 \neq t_2 \text{)} \end{cases}$$

**Proposition 1.1 (Lattice Completeness & Height 2).**
$(\mathcal{L}_C, \sqsubseteq_C, \sqcup_C, \sqcap_C, \mathsf{Public}, \mathsf{Secret})$ is a complete, bounded, non-distributive (for $|\mathcal{T}| \ge 3$, $M_3$-diamond) lattice of exact height $2$.

*Proof.* Reflexivity holds by definition. Antisymmetry: if $c_1 \sqsubseteq_C c_2$ and $c_2 \sqsubseteq_C c_1$, either $c_1 = c_2$ or one is $\mathsf{Public}$ and the other $\mathsf{Secret}$, impossible since $\mathsf{Secret} \not\sqsubseteq_C \mathsf{Public}$. Transitivity: any non-trivial chain has length at most $2$ ($\mathsf{Public} \sqsubset_C \mathsf{Tenant}(t) \sqsubset_C \mathsf{Secret}$). For any arbitrary subset $S \subseteq \mathcal{L}_C$:
- $\bigsqcup_C S = \mathsf{Public}$ if $S \subseteq \{\mathsf{Public}\}$; $\mathsf{Tenant}(t)$ if $S \setminus \{\mathsf{Public}\} = \{\mathsf{Tenant}(t)\}$; and $\mathsf{Secret}$ otherwise.
- $\bigsqcap_C S = \mathsf{Secret}$ if $S \subseteq \{\mathsf{Secret}\}$; $\mathsf{Tenant}(t)$ if $S \setminus \{\mathsf{Secret}\} = \{\mathsf{Tenant}(t)\}$; and $\mathsf{Public}$ otherwise.
Thus all arbitrary joins and meets exist, establishing completeness. $\blacksquare$

*Crucial Security Consequence:* Joining data from two distinct tenants $t_1 \neq t_2$ immediately elevates confidentiality to $\mathsf{Tenant}(t_1) \sqcup_C \mathsf{Tenant}(t_2) = \mathsf{Secret}$, preventing any cross-tenant aggregate from ever flowing back to either $t_1$ or $t_2$ without audited declassification.

---

### 1.2 Integrity Lattice $\mathcal{L}_I$ and Refined Sink Capabilities

**Definition 1.2 (Base Integrity Lattice).**
The base integrity lattice is the 2-point total order
$$\mathcal{L}_I \;=\; (\{\mathsf{Untrusted}, \mathsf{Verified}\},\; \preceq_I,\; \vee_I,\; \wedge_I)$$
ordered by trustworthiness:
$$\mathsf{Untrusted} \;\prec_I\; \mathsf{Verified}$$
with join $\vee_I$ (higher trust) and meet $\wedge_I$ (lower trust, i.e., taint propagation):
$$\iota_1 \wedge_I \iota_2 = \mathsf{Untrusted} \iff (\iota_1 = \mathsf{Untrusted} \lor \iota_2 = \mathsf{Untrusted}).$$

**Definition 1.3 (Sink-Specific Verified Refinement).**
To prevent cross-context injection (e.g., passing HTML-escaped text into a SQL identifier position), $\mathsf{Verified}$ is refined by a finite set of **sink capability tags** $\mathcal{K}_{\text{sink}}$:
$$\mathcal{K}_{\text{sink}} \;=\; \{\mathsf{Prose},\; \mathsf{Ident},\; \mathsf{SqlIdent},\; \mathsf{SqlParam},\; \mathsf{HtmlText},\; \mathsf{HtmlAttr},\; \mathsf{ShellArg},\; \mathsf{FilePath},\; \mathsf{HttpUrl},\; \mathsf{ZoneA}\}$$
A verified value carries a subset of certified sink tags $K \subseteq \mathcal{K}_{\text{sink}}$, written $\mathsf{Verified}(K)$, ordered by subset inclusion:
$$\mathsf{Untrusted} \;\prec_I\; \mathsf{Verified}(\emptyset) \;\preceq_I\; \mathsf{Verified}(K_1) \;\preceq_I\; \mathsf{Verified}(K_2) \quad\iff\quad K_1 \subseteq K_2.$$
The taint-propagating meet on refined integrity is:
$$\iota_1 \wedge_I \iota_2 \;=\; \begin{cases} \mathsf{Untrusted} & \text{if } \iota_1 = \mathsf{Untrusted} \lor \iota_2 = \mathsf{Untrusted} \\ \mathsf{Verified}(K_1 \cap K_2) & \text{if } \iota_1 = \mathsf{Verified}(K_1) \land \iota_2 = \mathsf{Verified}(K_2). \end{cases}$$

---

### 1.3 Product Security Lattice $\mathcal{L}$ & 1-Bit `pc_stale` Taint

**Definition 1.4 (Mode 3 Product Security Lattice).**
Information flow in Gift v1.0 Mode 3 is governed by the product lattice
$$\mathcal{L} \;=\; \mathcal{L}_C \times \mathcal{L}_I^{\mathrm{op}}$$
where an element $\ell = (c, \iota) \in \mathcal{L}$ pairs confidentiality $c \in \mathcal{L}_C$ with integrity $\iota \in \mathcal{L}_I$. The **safe information-flow order** $\le_{\text{flow}}$ is covariant in confidentiality and contravariant in integrity (Biba dual):
$$(c_1, \iota_1) \;\le_{\text{flow}}\; (c_2, \iota_2) \quad\stackrel{\triangle}{\iff}\quad c_1 \sqsubseteq_C c_2 \;\land\; \iota_2 \preceq_I \iota_1.$$
The flow join $\sqcup_{\text{flow}}$ is:
$$(c_1, \iota_1) \sqcup_{\text{flow}} (c_2, \iota_2) \;=\; (c_1 \sqcup_C c_2,\; \iota_1 \wedge_I \iota_2).$$

- **Least restrictive (most flowable) element**: $\bot_{\text{flow}} = (\mathsf{Public}, \mathsf{Verified}(\mathcal{K}_{\text{sink}}))$ — public, fully verified constants.
- **Most restrictive element**: $\top_{\text{flow}} = (\mathsf{Secret}, \mathsf{Untrusted})$ — secret, unvalidated data (cannot flow to public sinks, cannot flow to verified sinks).

**Definition 1.5 (1-Bit `pc_stale` Control-Flow Staleness Bit).**
Orthogonal to $(\mathcal{L}_C, \mathcal{L}_I)$, Gift v1.0 tracks a 1-bit **staleness program counter**
$$\mathit{pc}_{\text{stale}} \;\in\; \{0, 1\} \qquad (0 <_{\text{stale}} 1, \quad s_1 \sqcup_{\text{stale}} s_2 = \max(s_1, s_2)).$$
- $\mathit{pc}_{\text{stale}} = 0$: control flow depends only on fresh, transactionally valid state.
- $\mathit{pc}_{\text{stale}} = 1$: control flow has branched on a `StaleView<D<S>>` (a persistent design value whose epoch decayed across a `PersistedCps` yield boundary; Doc 96 / `TS-CPS-1`).
- **Soundness Discipline**: While $\mathit{pc}_{\text{stale}} = 1$, no `on` state transition, `Db.tx` commit, or Zone A state mutation may execute (`E-MEM-STATE-STALE-ACROSS-YIELD` / `E-MEM-STATE-STALE-MUTATION`), eliminating implicit-flow TOCTOU races across durable suspension points.

---

### 1.4 Type-Level Security Projection & Structural Predicates

In Gift v1.0, security labels are **first-class type constructors** rather than ad-hoc annotations:
- `Secret<T>` (and `SealedPii<T, S, P>`) elevates confidentiality to $\mathsf{Secret}$.
- `TenantData<'t, T>` (and any row/frame fetched under `TenantCap<'t>`) carries confidentiality $\mathsf{Tenant}('t)$.
- `Untrusted<T>` lowers integrity to $\mathsf{Untrusted}$.
- `Safe<K, T>` (including `PolicyVerified<Text>`, `NfcBoundedStr<N>`, `AsciiBoundedStr<N>`) carries integrity $\mathsf{Verified}(\{K\})$.
- `StaleView<T>` sets the staleness bit to $1$.

**Definition 1.6 (Recursive `contains_secret` and Security Level Projection).**
For any well-formed type $\tau$ under $\Delta$ (with tenant brand mapping $\theta : \mathsf{Brand} \to \mathcal{T}$):

$$\mathsf{contains\_secret}(\tau) \;=\; \begin{cases}
\mathsf{true} & \text{if } \tau = \mathsf{Secret}\langle \tau' \rangle \text{ or } \tau = \mathsf{SealedPii}\langle \tau', S, P \rangle \\
\bigvee_{i=1}^n \mathsf{contains\_secret}(\tau_i) & \text{if } \tau = \{\overline{f_i : \tau_i}\} \text{ or } \tau = \Sigma_{i=1}^n K_i(\tau_i) \\
\mathsf{contains\_secret}(\tau') & \text{if } \tau \in \{\mathsf{Ref}\langle\tau'\rangle, \mathsf{Untrusted}\langle\tau'\rangle, \mathsf{StaleView}\langle\tau'\rangle, \mathsf{TenantData}\langle 't, \tau' \rangle, [\tau'; n]\} \\
\mathsf{false} & \text{if } \tau \in \{\mathsf{Unit}, \mathsf{Bool}, \mathsf{Int}, \mathsf{Never}, \mathsf{TenantCap}\langle 't \rangle, \mathsf{Safe}\langle K, \tau' \rangle\} \\
\mathsf{contains\_secret}(\tau_2) & \text{if } \tau = (\tau_1 \xrightarrow{pc} \tau_2 ! \varepsilon \mid \rho)
\end{cases}$$

Similarly, define the **confidentiality projection** $\mathsf{conf}_\theta(\tau) \in \mathcal{L}_C$ and **integrity projection** $\mathsf{integ}(\tau) \in \mathcal{L}_I$:
- $\mathsf{conf}_\theta(\mathsf{Secret}\langle\tau'\rangle) = \mathsf{Secret}$; $\mathsf{conf}_\theta(\mathsf{TenantData}\langle 't, \tau' \rangle) = \mathsf{Tenant}(\theta('t)) \sqcup_C \mathsf{conf}_\theta(\tau')$; $\mathsf{conf}_\theta(\{\overline{f_i:\tau_i}\}) = \bigsqcup_{i} \mathsf{conf}_\theta(\tau_i)$; $\mathsf{conf}_\theta(\mathsf{Int}) = \mathsf{Public}$.
- $\mathsf{integ}(\mathsf{Untrusted}\langle\tau'\rangle) = \mathsf{Untrusted}$; $\mathsf{integ}(\mathsf{Safe}\langle K, \tau' \rangle) = \mathsf{Verified}(\{K\})$; $\mathsf{integ}(\{\overline{f_i:\tau_i}\}) = \bigwedge_i \mathsf{integ}(\tau_i)$; $\mathsf{integ}(\mathsf{Int}) = \mathsf{Verified}(\mathcal{K}_{\text{sink}})$.

**Definition 1.7 (Structural Capability Predicates).**
1. **Observation-Safe (`ObsSafe`)**: $\mathsf{ObsSafe}(\tau) \iff \neg \mathsf{contains\_secret}(\tau)$. Required by `Display`, `Codec` (`GFCBOR1`/JSON), `ErrorTrace.with_field`, `std.reflect` structural introspection, and HTTP/log sinks (`E-OPS-IFC-SECRET-LEAK`, `E-OPS-IFC-SECRET-IN-ERR`, `E-OPS-IFC-SECRET-CODEC`).
2. **Persistence-Safe (`PersistSafe`)**: $\mathsf{PersistSafe}(\tau) \iff \neg \mathsf{contains\_secret}(\tau)$. Required by `PersistedCps<S>` frame captures across yields and `RelPlan` query keys/filters (`E-OPS-IFC-SECRET-PERSIST`, `E-OPS-IFC-SECRET-QUERY`).
3. **Layout-Opaque (`SizeOpaque`)**: $\mathsf{contains\_secret}(\tau) \implies \mathsf{size\_of}(\tau)$ and $\mathsf{layout\_of}(\tau)$ are statically banned outside `std.crypto` (`E-OPS-IFC-SECRET-SIZE-LEAK`).

**Variance Laws (Doc 69 Alignment):**
- `Secret<T>` is **covariant** in `T`, with **no** subtyping rule $\mathsf{Secret}\langle\tau\rangle <: \tau$ and **no** unwrap outside `SecretSink` / `Audit`-gated `declassify`.
- `TenantCap<'t>` is **strictly invariant** in `'t` (`[S-CAP-INV]`).
- `Untrusted<T>` is **strictly invariant** and **affine** (move-only; no `Copy`/`Clone` of raw unvalidated handles past a `TaintGate`).
- `Ref<T>` (mutable `var` cells) is **strictly invariant** in both type and security label (`[S-REF-INV]`).

---

### 1.5 Instrumented Labeled Operational Semantics

We extend the small-step semantics of Doc 91 with labeled values, partitioned multi-tenant stores, and explicit observable output streams.

#### Runtime Values & Labeled Store
Every runtime value $v$ carries a runtime security tag $(c, \iota, s) \in \mathcal{L}_C \times \mathcal{L}_I \times \{0,1\}$ written $v^{(c, \iota, s)}$ (the tags are ghost instrumentation for the proof; at runtime in Gift v1.0 they are **erased** except for the `TenantCap<'t>` runtime brand token and `CpsTenantHeader` MAC).

The runtime store $\sigma$ is a 4-tuple:
$$\sigma \;=\; (\sigma_{\text{mem}},\; \sigma_{\text{db}},\; \sigma_{\text{cache}},\; \sigma_{\text{cps}})$$
where:
- $\sigma_{\text{mem}} : \mathsf{Loc} \rightharpoonup \mathsf{Val} \times \mathcal{L}_C \times \mathcal{L}_I$ maps heap/stack locations $\ell$ to tagged values; the store typing $\Sigma(\ell) = (\tau, c_\ell, \iota_\ell)$ fixes each location's static type and security label.
- $\sigma_{\text{db}} : \mathcal{T} \times \mathsf{Table} \times \mathsf{RowId} \rightharpoonup \mathsf{Row}$ maps tenant-partitioned database rows.
- $\sigma_{\text{cache}} : \mathcal{T} \times \mathsf{CacheKey} \rightharpoonup \mathsf{Val}$ maps tenant-partitioned cache entries.
- $\sigma_{\text{cps}} : \mathcal{T} \times \mathsf{FrameId} \rightharpoonup (\mathsf{CpsFrame} \times \mathsf{MacTag})$ maps durable `PersistedCps` frames tagged with `CpsTenantHeader` MACs.

#### Observable Output Streams
An execution produces a finite sequence of typed observable events $\mathcal{O} \in \mathcal{E}_{\text{obs}}^*$, where each event $ev \in \mathcal{E}_{\text{obs}}$ is one of:
- $\mathsf{log}(L, m)$ — structured log message $m$ at clearance $L \in \mathcal{L}_C$
- $\mathsf{http}(L, r)$ — HTTP response payload $r$ at clearance $L \in \mathcal{L}_C$
- $\mathsf{err}(L, \text{code}, \text{fields})$ — `ErrorTrace` / `CoreErr` emission at clearance $L \in \mathcal{L}_C$
- $\mathsf{fmt}(L, s)$ — `Display` / `Debug` output string $s$ at clearance $L \in \mathcal{L}_C$
- $\mathsf{audit}(\text{actor}, \text{reason}, L_{\text{from}} \to L_{\text{to}})$ — explicit `Audit` effect event from `declassify`.

We write $\mathcal{O}|_L$ for the subsequence of events in $\mathcal{O}$ with clearance $L' \sqsubseteq_C L$. In particular, for a public attacker ($L = \mathsf{Public}$), $\mathcal{O}|_{\mathsf{Public}}$ retains all public logs, HTTP responses, error traces, and formatted outputs.

#### Instrumented Small-Step Transition
$$\langle e, \sigma, \mathcal{O} \rangle \;\xrightarrow{\alpha}\; \langle e', \sigma', \mathcal{O}' \rangle$$
where $\alpha \in \{\tau_{\text{step}}, \mathsf{eff}(op, v), \mathsf{decl}(L_1 \to L_2), \mathsf{sink}_K(v), \mathsf{db}(t, \cdot), \mathsf{cache}(t, \cdot), \mathsf{cps}(t, \cdot)\}$ is an optional proof-ghost action label.

**Key Operational Rules (Extending Doc 91):**

$$\frac{}{\langle \mathsf{debug}(\mathsf{Secret}(v)), \sigma, \mathcal{O} \rangle \;\to\; \langle \text{"[REDACTED]"}, \sigma, \mathcal{O} \cdot \mathsf{fmt}(\mathsf{Public}, \text{"[REDACTED]"}) \rangle}\;\text{[E-DEBUG-SECRET]}$$

$$\frac{v_b = \mathsf{true} \quad \text{or} \quad v_b = \mathsf{false}}{\langle \mathsf{if}\ v_b^{(c, \iota, s)}\ e_1\ e_2, \sigma, \mathcal{O} \rangle \;\to\; \langle \mathsf{bracket}_{c, s}(e_{\text{chosen}}), \sigma, \mathcal{O} \rangle}\;\text{[E-IF-IFC]}$$
where $\mathsf{bracket}_{c, s}(e)$ is a ghost runtime bracket that tracks the elevated confidentiality $c$ and staleness $s$ until $e$ reduces to a terminal outcome $o$, stamping the resulting value with $(c, s)$ upon exit (`[E-BRACKET-VAL]`).

$$\frac{\sigma_{\text{mem}}(\ell) = (v, c_\ell, \iota_\ell)}{\langle \mathsf{deref}(\ell), \sigma, \mathcal{O} \rangle \;\to\; \langle v^{(c_\ell, \iota_\ell, 0)}, \sigma, \mathcal{O} \rangle}\;\text{[E-DEREF-IFC]}$$

$$\frac{\Sigma(\ell) = (\tau, c_\ell, \iota_\ell) \quad \sigma'_{\text{mem}} = \sigma_{\text{mem}}[\ell \mapsto (v, c_\ell, \iota_\ell)]}{\langle \ell := v^{(c, \iota, s)}, \sigma, \mathcal{O} \rangle \;\to\; \langle (), \sigma', \mathcal{O} \rangle}\;\text{[E-ASSIGN-IFC]}$$

$$\frac{\mathcal{P}_K(v) = \mathsf{Ok}(v')}{\langle \mathsf{verify}_K(\mathsf{Untrusted}(v)), \sigma, \mathcal{O} \rangle \;\xrightarrow{\mathsf{verify}_K}\; \langle \mathsf{Ok}(\mathsf{Safe}_K(v')), \sigma, \mathcal{O} \rangle}\;\text{[E-VERIFY-OK]}$$

$$\frac{\mathcal{P}_K(v) = \mathsf{Err}(\text{code})}{\langle \mathsf{verify}_K(\mathsf{Untrusted}(v)), \sigma, \mathcal{O} \rangle \;\xrightarrow{\mathsf{verify}_K}\; \langle \mathsf{Fail}(\text{code}), \sigma, \mathcal{O} \rangle}\;\text{[E-VERIFY-ERR]}$$

$$\frac{c = \mathsf{TenantCap}(t) \quad r = \sigma_{\text{db}}(t, \text{tbl}, k)}{\langle \mathsf{db\_read}(c, \text{tbl}, k), \sigma, \mathcal{O} \rangle \;\xrightarrow{\mathsf{db}(t, \text{rd})}\; \langle r^{(\mathsf{Tenant}(t), \mathsf{Verified}, 0)}, \sigma, \mathcal{O} \rangle}\;\text{[E-DB-READ]}$$

$$\frac{c = \mathsf{TenantCap}(t) \quad \sigma'_{\text{db}} = \sigma_{\text{db}}[(t, \text{tbl}, k) \mapsto v]}{\langle \mathsf{db\_write}(c, \text{tbl}, k, v), \sigma, \mathcal{O} \rangle \;\xrightarrow{\mathsf{db}(t, \text{wr})}\; \langle (), \sigma', \mathcal{O} \rangle}\;\text{[E-DB-WRITE]}$$

---

### 1.6 Complete Mode 3 IFC Typing Judgments

The Mode 3 IFC typing judgment extends Doc 92's judgment with the confidentiality program counter $\mathit{pc} \in \mathcal{L}_C$ and staleness program counter $\mathit{pc}_{\text{stale}} \in \{0, 1\}$:
$$\Delta;\; \Gamma;\; \Sigma;\; \Phi;\; \mathit{pc};\; \mathit{pc}_{\text{stale}} \;\vdash\; e : \tau \;!\; \varepsilon \;\mid\; \rho.$$

Below are the normative security typing rules and their canonical Doc 98 diagnostic codes:

**1. Subsumption & PC Weakening (`[IFC-SUB]`):**
$$\frac{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}'; \mathit{pc}'_{\text{stale}} \vdash e : \tau ! \varepsilon \mid \rho \qquad \mathit{pc} \sqsubseteq_C \mathit{pc}' \qquad \mathit{pc}_{\text{stale}} \le \mathit{pc}'_{\text{stale}} \qquad \Delta \vdash \tau <: \tau'}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e : \tau' ! \varepsilon \mid \rho}$$

**2. Conditional Branching (`[IFC-IF]` — Enforces `E-OPS-IFC-SECRET-BRANCH`):**
$$\frac{\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e_0 : \tau_0 ! \varepsilon_0 \mid \rho_0 \qquad \mathsf{conf}(\tau_0) \neq \mathsf{Secret} \;\; (\text{else } \texttt{E-OPS-IFC-SECRET-BRANCH}) \\
\mathit{pc}' = \mathit{pc} \sqcup_C \mathsf{conf}(\tau_0) \qquad \mathit{pc}'_{\text{stale}} = \mathit{pc}_{\text{stale}} \sqcup_{\text{stale}} \mathsf{is\_stale}(\tau_0) \\
\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}'; \mathit{pc}'_{\text{stale}} \vdash e_1 : \tau ! \varepsilon_1 \mid \rho \qquad \Delta; \Gamma; \Sigma; \Phi; \mathit{pc}'; \mathit{pc}'_{\text{stale}} \vdash e_2 : \tau ! \varepsilon_2 \mid \rho \\
\mathit{pc}' \sqsubseteq_C \mathsf{conf}(\tau) \qquad \forall E \in \varepsilon_1 \cup \varepsilon_2.\; \mathit{pc}' \sqsubseteq_C \mathsf{conf}(E)
\end{array}}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{if}\ e_0\ e_1\ e_2 : \tau ! \varepsilon_0 \cup \varepsilon_1 \cup \varepsilon_2 \mid \rho_0 \cup \rho}$$

*(Note: Branching on `TenantData<'t, Bool>` is permitted and elevates $\mathit{pc}' = \mathit{pc} \sqcup_C \mathsf{Tenant}('t)$; branching on `Secret<Bool>` is statically banned by `E-OPS-IFC-SECRET-BRANCH` to enforce both TINI and Constant-Time Execution simultaneously. Even if a tenant-level branch is taken, the result type $\tau$ and error row $\varepsilon_1 \cup \varepsilon_2$ must be at least $\mathit{pc}'$-confidential.)*

**3. Mutable `var` Assignment (`[IFC-ASSIGN]` — No-Write-Down / Confinement):**
$$\frac{\begin{array}{c}
\Sigma(\ell) = (\tau, c_\ell, \iota_\ell) \qquad \Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e : \tau ! \varepsilon \mid \rho \\
\mathit{pc} \sqcup_C \mathsf{conf}(\tau) \sqsubseteq_C c_\ell \qquad \iota_\ell \preceq_I \mathsf{integ}(\tau)
\end{array}}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \ell := e : \mathsf{Unit} ! \varepsilon \mid \rho}$$

**4. Public Observable Sinks (`[IFC-SINK-OBS]` — Enforces `E-OPS-IFC-SECRET-LEAK`):**
$$\frac{\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e : \tau ! \varepsilon \mid \rho \\
\mathit{pc} \sqsubseteq_C L \qquad \mathsf{conf}(\tau) \sqsubseteq_C L \qquad \mathsf{ObsSafe}(\tau) \;\; (\text{else } \texttt{E-OPS-IFC-SECRET-LEAK})
\end{array}}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{emit}_{L}(e) : \mathsf{Unit} ! \varepsilon \mid \rho}$$

**5. `ErrorTrace` / `CoreErr` Construction (`[IFC-ERR-TRACE]` — Enforces `E-OPS-IFC-SECRET-IN-ERR`):**
$$\frac{\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e : \tau ! \varepsilon \mid \rho \\
\mathsf{ObsSafe}(\tau) \;\; (\text{else } \texttt{E-OPS-IFC-SECRET-IN-ERR}) \qquad \mathit{pc} \sqsubseteq_C \mathsf{conf}(\tau)
\end{array}}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{fail\_trace}(e) : \mathsf{Never} ! \{\mathsf{Err}(\tau)\} \cup \varepsilon \mid \rho}$$

**6. `Debug` Formatting on `Secret<T>` (`[IFC-DEBUG-SECRET]`):**
$$\frac{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e : \mathsf{Secret}\langle\tau\rangle ! \varepsilon \mid \rho \qquad \mathit{pc} \sqsubseteq_C \mathsf{Public}}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{debug}(e) : \mathsf{StaticStr} ! \varepsilon \mid \rho}$$
(Always evaluates to the constant literal `"[REDACTED]"`, independent of the secret payload.)

**7. Audited Declassification (`[IFC-DECLASSIFY]`):**
$$\frac{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e : \mathsf{Secret}\langle\tau\rangle ! \varepsilon \mid \rho \qquad \mathsf{Audit} \in \rho}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{declassify}(e, \text{reason}) : \tau ! \varepsilon \mid \rho}$$
(Unavailable in any program whose effect row $\rho$ omits `Audit`, and strictly forbidden in Zone A `core_m0` by `E-EFF-ZONE-A-VIOLATION`.)

**8. Durable State Mutation & `pc_stale` Guard (`[IFC-STATE-MUT]` — Enforces `E-MEM-STATE-STALE-MUTATION`):**
$$\frac{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e_{\text{cmd}} : \tau_{\text{cmd}} ! \varepsilon \mid \rho \qquad \mathit{pc}_{\text{stale}} = 0 \;\; (\text{else } \texttt{E-MEM-STATE-STALE-MUTATION})}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{transition}(D\langle S \rangle, e_{\text{cmd}}) : D\langle S' \rangle ! \varepsilon \mid \rho}$$

**9. Move-Consuming `TaintGate` Verification (`[IFC-TAINT-GATE]`):**
$$\frac{\Delta; \Gamma_1; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e : \mathsf{Untrusted}\langle\tau\rangle ! \varepsilon \mid \rho \qquad \text{(affine consume } e \text{ from } \Gamma_1\text{)}}{\Delta; \Gamma_1; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{verify}_K(e) : \mathsf{Safe}\langle K, \tau' \rangle ! \{\mathsf{TaintErr}\} \cup \varepsilon \mid \rho}$$

**10. Integrity Sink Guard (`[IFC-SINK-INTEG]` — Enforces `E-TYP-UNTRUSTED-BYPASS`):**
$$\frac{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e : \tau ! \varepsilon \mid \rho \qquad \mathsf{Verified}(\{K\}) \preceq_I \mathsf{integ}(\tau) \;\; (\text{else } \texttt{E-TYP-UNTRUSTED-BYPASS})}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{sink}_K(e) : \tau_{\text{out}} ! \varepsilon \mid \rho}$$

---

### 1.7 Low-Equivalence Relation $\approx_L$

Fix an attacker clearance $L \in \mathcal{L}_C$ (e.g., $L = \mathsf{Public}$ for Theorem S1, or $L = \mathsf{Tenant}(T_1)$ for Theorem S2).

**Definition 1.8 (Value Low-Equivalence $v_1 \approx_L v_2$).**
Defined inductively on the structure of closed typed values:
1. **High-Confidentiality Indistinguishability**: If $c_1 \not\sqsubseteq_C L$ and $c_2 \not\sqsubseteq_C L$ (in particular, any `Secret<T>` value when $L \neq \mathsf{Secret}$, or any `TenantData<T2, _>` value when $L = \mathsf{Public}$ or $L = \mathsf{Tenant}(T_1)$ with $T_2 \neq T_1$), then:
   $$v_1^{(c_1, \iota_1, s_1)} \;\approx_L\; v_2^{(c_2, \iota_2, s_2)} \quad\text{unconditionally.}$$
2. **Low-Confidentiality Structural Equality**: If $c_1 \sqsubseteq_C L$ and $c_2 \sqsubseteq_C L$, then $v_1^{(c_1, \iota_1, s_1)} \approx_L v_2^{(c_2, \iota_2, s_2)}$ iff $c_1 = c_2$, $\iota_1 = \iota_2$, $s_1 = s_2$, and:
   - Primitives (`Unit`, `Bool`, `Int`, `StaticStr`, `TenantCap<t>`): $v_1 = v_2$.
   - Records $\{\overline{f_i = v_i}\}$ and $\{\overline{f_i = v'_i}\}$: $\forall i.\; v_i \approx_L v'_i$.
   - Sums $K_1(v_1)$ and $K_2(v_2)$: $K_1 = K_2 \land v_1 \approx_L v_2$.
   - Locations $\ell_1, \ell_2$: $\ell_1 = \ell_2$.
   - Closures $\langle \lambda x.\, e_1, \eta_1 \rangle$ and $\langle \lambda x.\, e_2, \eta_2 \rangle$: $e_1 = e_2$ and $\forall y \in \mathrm{fv}(e_1).\; \eta_1(y) \approx_L \eta_2(y)$.

**Definition 1.9 (Store Low-Equivalence $\sigma_1 \approx_L \sigma_2$).**
Two well-typed stores $\sigma_1, \sigma_2$ under store typing $\Sigma$ are $L$-equivalent, written $\sigma_1 \approx_L \sigma_2$, iff all four store partitions agree at clearance $L$:
1. **Memory ($\sigma_{\text{mem}}$)**: For every $\ell \in \mathrm{dom}(\Sigma)$ with $\Sigma(\ell) = (\tau, c_\ell, \iota_\ell)$, if $c_\ell \sqsubseteq_C L$ then $\sigma_{1,\text{mem}}(\ell) \approx_L \sigma_{2,\text{mem}}(\ell)$.
2. **Database ($\sigma_{\text{db}}$)**: For every $(t, \text{tbl}, k)$ such that $\mathsf{Tenant}(t) \sqsubseteq_C L$ (i.e., $L = \mathsf{Tenant}(t)$ or $L = \mathsf{Secret}$), $\sigma_{1,\text{db}}(t, \text{tbl}, k) \approx_L \sigma_{2,\text{db}}(t, \text{tbl}, k)$. (When $L = \mathsf{Public}$, no tenant DB row is visible, so $\sigma_{\text{db}}$ is vacuously equivalent.)
3. **Cache ($\sigma_{\text{cache}}$)**: For every $(t, k)$ with $\mathsf{Tenant}(t) \sqsubseteq_C L$, $\sigma_{1,\text{cache}}(t, k) \approx_L \sigma_{2,\text{cache}}(t, k)$.
4. **Durable Continuations ($\sigma_{\text{cps}}$)**: For every $(t, \text{fid})$ with $\mathsf{Tenant}(t) \sqsubseteq_C L$, $\sigma_{1,\text{cps}}(t, \text{fid}) \approx_L \sigma_{2,\text{cps}}(t, \text{fid})$.

**Definition 1.10 (Outcome & Observation Low-Equivalence).**
- Outcomes: $\mathsf{Ok}(v_1) \approx_L \mathsf{Ok}(v_2) \iff v_1 \approx_L v_2$; $\mathsf{Fail}(v_1) \approx_L \mathsf{Fail}(v_2) \iff v_1 \approx_L v_2$; $\mathsf{Cancel} \approx_L \mathsf{Cancel}$; $\mathsf{Halt} \approx_L \mathsf{Halt}$.
- Observations: $\mathcal{O}_1 \approx_L \mathcal{O}_2 \iff \mathcal{O}_1|_L = \mathcal{O}_2|_L$ (exact sequence equality on all events with clearance $\sqsubseteq_C L$).

**Lemma 1.1 (Equivalence Relation Properties).**
For every clearance $L \in \mathcal{L}_C$, $\approx_L$ is reflexive, symmetric, and transitive on values, stores, outcomes, and observation traces.

*Proof.* Immediate by structural induction on values (Definition 1.8) and pointwise lifting across the four store partitions (Definition 1.9), noting that the high-indistinguishability predicate $c \not\sqsubseteq_C L$ is independent of the partner value. $\blacksquare$

**Lemma 1.2 (Clearance Monotonicity).**
If $L_1 \sqsubseteq_C L_2$, then $\sigma_1 \approx_{L_2} \sigma_2 \implies \sigma_1 \approx_{L_1} \sigma_2$ and $\mathcal{O}_1 \approx_{L_2} \mathcal{O}_2 \implies \mathcal{O}_1 \approx_{L_1} \mathcal{O}_2$.

*Proof.* Every location/key/event visible at $L_1$ satisfies $c \sqsubseteq_C L_1 \sqsubseteq_C L_2$, hence is also visible and equal under $\approx_{L_2}$. $\blacksquare$

---

## 2. Theorem S1: Termination-Insensitive Non-Interference (TINI)

### 2.1 Supporting Lemmas

**Lemma S1.1 (Confinement Lemma).**
Suppose $\Delta; \emptyset; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e : \tau ! \varepsilon \mid \rho$ with $\mathsf{Audit} \notin \rho$ and $\mathit{pc} \not\sqsubseteq_C L$. If $\langle e, \sigma, \mathcal{O} \rangle \to \langle e', \sigma', \mathcal{O}' \rangle$, then:
1. **Store Confinement**: $\sigma \approx_L \sigma'$.
2. **Observation Confinement**: $\mathcal{O}|_L = \mathcal{O}'|_L$ (zero $L$-visible outputs are emitted).
3. **Preservation of High PC**: $\Delta; \emptyset; \Sigma'; \Phi'; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e' : \tau ! \varepsilon \mid \rho$ with $\Sigma' \supseteq \Sigma$.

*Proof.* By structural induction on the typing derivation and case analysis on the redex reduced in $\langle e, \sigma, \mathcal{O} \rangle \to \langle e', \sigma', \mathcal{O}' \rangle$:
- **Case `[E-ASSIGN-IFC]`** ($\ell := v$): By `[IFC-ASSIGN]`, $\mathit{pc} \sqcup_C \mathsf{conf}(\tau) \sqsubseteq_C c_\ell$. Since $\mathit{pc} \not\sqsubseteq_C L$, transitivity of $\sqsubseteq_C$ implies $c_\ell \not\sqsubseteq_C L$. Therefore $\ell$ is invisible at clearance $L$, so modifying $\sigma_{\text{mem}}(\ell)$ leaves all $L$-visible locations untouched: $\sigma \approx_L \sigma'$. No event is appended to $\mathcal{O}$.
- **Case `[E-DB-WRITE]` / Cache Write / CPS Store**: By `[IFC-DB-WRITE]` (Section 3.2), writing to tenant $t$'s partition requires $\mathit{pc} \sqsubseteq_C \mathsf{Tenant}(t)$. Since $\mathit{pc} \not\sqsubseteq_C L$, we have $\mathsf{Tenant}(t) \not\sqsubseteq_C L$, so the modified partition is invisible at clearance $L$: $\sigma \approx_L \sigma'$.
- **Case `[E-SINK-OBS]`** ($\mathsf{emit}_{L'}(v)$): By `[IFC-SINK-OBS]`, $\mathit{pc} \sqsubseteq_C L'$. Since $\mathit{pc} \not\sqsubseteq_C L$, we have $L' \not\sqsubseteq_C L$, so the appended event $\mathsf{ev}(L', \cdot)$ is filtered out by $(\cdot)|_L$, yielding $\mathcal{O}'|_L = \mathcal{O}|_L$.
- **Case `[E-DEBUG-SECRET]`**: By `[IFC-DEBUG-SECRET]`, $\mathit{pc} \sqsubseteq_C \mathsf{Public} \sqsubseteq_C L$, contradicting $\mathit{pc} \not\sqsubseteq_C L$. Hence unreachable under high $\mathit{pc}$.
- **Case `[E-DECLASSIFY]`**: Requires $\mathsf{Audit} \in \rho$, contradicting the hypothesis $\mathsf{Audit} \notin \rho$.
- **Case `[E-VAR-ALLOC]`**: Allocates a fresh location $\ell_{\text{new}} \notin \mathrm{dom}(\Sigma)$ stamped with label $c_{\ell_{\text{new}}} \sqsupseteq_C \mathit{pc} \not\sqsubseteq_C L$, hence invisible at $L$: $\sigma \approx_L \sigma'$.
- **Case `[E-FAIL]` / `[E-ERR-TRACE]`**: By `[IFC-ERR-TRACE]`, the raised error carries $\mathsf{conf}(E) \sqsupseteq_C \mathit{pc} \not\sqsubseteq_C L$, so it cannot be emitted to an $L$-visible `ErrorTrace` sink; $\sigma' = \sigma$ and $\mathcal{O}'|_L = \mathcal{O}|_L$.
- **All pure reduction steps** (`[E-APP]`, `[E-IF-IFC]`, `[E-MATCH]`, `[E-PROJ]`, `[E-DEREF-IFC]`, `[E-BRACKET-VAL]`): Do not modify $\sigma$ or $\mathcal{O}$, so $\sigma' = \sigma$ and $\mathcal{O}' = \mathcal{O}$.
- **Type Preservation (3)**: Follows from Doc 93 Theorem T5 (Preservation) lifted to IFC labels, noting that every sub-derivation under a bracket retains $\mathit{pc}$. $\blacksquare$

**Corollary S1.1a (Multi-Step Confinement).**
If $\mathit{pc} \not\sqsubseteq_C L$, $\mathsf{Audit} \notin \rho$, and $\langle e, \sigma, \mathcal{O} \rangle \to^* \langle o, \sigma', \mathcal{O}' \rangle$, then $\sigma \approx_L \sigma'$ and $\mathcal{O}|_L = \mathcal{O}'|_L$.

*Proof.* Immediate induction on the number of steps using Lemma S1.1 and transitivity of $\approx_L$ (Lemma 1.1). $\blacksquare$

---

**Lemma S1.2 (Zero Secret Leakage via ErrorTrace, Debug/Display, Reflection & Size Queries).**
For any closed well-typed program $e$ with $\mathsf{Audit} \notin \rho$:
1. No `ErrorTrace` or `CoreErr` event in $\mathcal{O}|_{\mathsf{Public}}$ can contain any value derived from `Secret<T>` or `SealedPii<T, S, P>`.
2. `Debug` on any value $v$ containing `Secret<T>` produces a constant string independent of the inner secret bytes (`"[REDACTED]"`).
3. `Display`, `Codec` (`GFCBOR1`/JSON), `std.reflect` field introspection, and `size_of`/`layout_of` cannot be invoked on any type $\tau$ with $\mathsf{contains\_secret}(\tau) = \mathsf{true}$.

*Proof.*
- (1) `[IFC-ERR-TRACE]` requires $\mathsf{ObsSafe}(\tau) \iff \neg\mathsf{contains\_secret}(\tau)$ (`E-OPS-IFC-SECRET-IN-ERR`), and `CoreErr` in Zone A is a fixed 24-byte `Copy` POD `{ code: ErrorCode, span: SpanId, ctx: [i64; 2] }` whose fields are statically `Public` (Doc 95 / Doc 98).
- (2) By `[E-DEBUG-SECRET]`, every `Secret<T>` node in a derived `Debug` traversal reduces directly to `"[REDACTED]"` without reading the secret cell.
- (3) Statically enforced by `E-OPS-IFC-SECRET-LEAK`, `E-OPS-IFC-SECRET-CODEC`, and `E-OPS-IFC-SECRET-SIZE-LEAK` (Doc 98 §3.12). $\blacksquare$

---

**Lemma S1.3 (Single-Step Lockstep / Bracketed Simulation).**
Let $L \in \mathcal{L}_C$. Suppose $\emptyset; \emptyset; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e_i : \tau ! \varepsilon \mid \rho$ for $i \in \{1, 2\}$ with $\mathsf{Audit} \notin \rho$, $e_1 \approx_L e_2$, $\sigma_1 \approx_L \sigma_2$, and $\mathcal{O}_1 \approx_L \mathcal{O}_2$.
If $\langle e_1, \sigma_1, \mathcal{O}_1 \rangle \to \langle e_1', \sigma_1', \mathcal{O}_1' \rangle$ and $\langle e_2, \sigma_2, \mathcal{O}_2 \rangle$ terminates in $\langle o_2, \sigma_2^*, \mathcal{O}_2^* \rangle$, then either:
- **(Case A — Low Step):** $\langle e_2, \sigma_2, \mathcal{O}_2 \rangle \to \langle e_2', \sigma_2', \mathcal{O}_2' \rangle$ in 1 step with $e_1' \approx_L e_2'$, $\sigma_1' \approx_L \sigma_2'$, and $\mathcal{O}_1' \approx_L \mathcal{O}_2'$; or
- **(Case B — High Bracketed Reduction):** $e_1 = E[\mathsf{bracket}_{c, s}(e_{10})]$ (or enters a high bracket on a high condition $c \not\sqsubseteq_C L$), in which case by Corollary S1.1a, reducing the bracketed subexpression to its terminal outcome preserves $\sigma_1 \approx_L \sigma_1''$, $\mathcal{O}_1 \approx_L \mathcal{O}_1''$, and produces outcomes $o_{10} \approx_L o_{20}$ (both tagged with confidentiality $c \not\sqsubseteq_C L$).

*Proof.* By structural induction on the evaluation context $E$ (Doc 91) and case analysis on the redex $r_1$ of $e_1 = E[r_1]$:
1. **Redex inside a high bracket** ($E = E_0[\mathsf{bracket}_{c, s}(E_1)]$ with $c \not\sqsubseteq_C L$): By Lemma S1.1, the step preserves $\sigma_1 \approx_L \sigma_1'$ and $\mathcal{O}_1 \approx_L \mathcal{O}_1'$, and $e_1' = E_0[\mathsf{bracket}_{c, s}(E_1[r_1'])] \approx_L e_2$ (since bracketed expressions with $c \not\sqsubseteq_C L$ are $L$-equivalent to any bracketed expression of the same type and high label $c$). Thus Case B holds with 0 steps on $e_2$.
2. **Redex at low PC ($\mathit{pc} \sqsubseteq_C L$)**: Since $e_1 \approx_L e_2$, both decompose into the same top-level evaluation context $E$ and $L$-equivalent redexes $r_1 \approx_L r_2$:
   - **`[E-DEREF-IFC]`** ($\mathsf{deref}(\ell)$): Both read the same location $\ell$. If $c_\ell \sqsubseteq_C L$, then $\sigma_1 \approx_L \sigma_2 \implies \sigma_{1,\text{mem}}(\ell) \approx_L \sigma_{2,\text{mem}}(\ell)$, so $v_1 \approx_L v_2$. If $c_\ell \not\sqsubseteq_C L$, both return values tagged with $c_\ell \not\sqsubseteq_C L$, which are unconditionally $\approx_L$ by Definition 1.8(1).
   - **`[E-ASSIGN-IFC]`** ($\ell := v_i$): Both write to the same $\ell$. If $c_\ell \sqsubseteq_C L$, then $v_1 \approx_L v_2$ guarantees $\sigma'_1 \approx_L \sigma'_2$. If $c_\ell \not\sqsubseteq_C L$, location $\ell$ is invisible at $L$, so $\sigma'_1 \approx_L \sigma'_2$ holds unconditionally.
   - **`[E-IF-IFC]`** ($\mathsf{if}\ v_{b,i}^{(c_b, \iota, s)}\ e_{a,i}\ e_{b,i}$):
     - *Subcase $c_b \sqsubseteq_C L$*: By Definition 1.8(2), $v_{b,1} = v_{b,2}$, so both take the **exact same branch** ($e_{a,1} \approx_L e_{a,2}$ or $e_{b,1} \approx_L e_{b,2}$), yielding Case A.
     - *Subcase $c_b \not\sqsubseteq_C L$*: Both enter $\mathsf{bracket}_{c_b, s}(\cdot)$ with $c_b \not\sqsubseteq_C L$. By `[IFC-IF]`, the result type $\tau$ and error row $\varepsilon$ satisfy $c_b \sqsubseteq_C \mathsf{conf}(\tau)$ and $c_b \sqsubseteq_C \mathsf{conf}(E)$. Even if $v_{b,1} \neq v_{b,2}$ (taking different branches), both bracketed subexpressions are well-typed at high $\mathit{pc}' = \mathit{pc} \sqcup_C c_b \not\sqsubseteq_C L$, so they are $L$-equivalent under Definition 1.8(1) and confined by Lemma S1.1 (Case B).
   - **`[E-MATCH]` (including `PatOr`)**: Identical split on $\mathsf{conf}(\tau_{\text{scrut}}) \sqsubseteq_C L$ vs. $\not\sqsubseteq_C L$; low scrutinees match the exact same arm with $L$-equivalent pattern bindings; high scrutinees enter a high bracket.
   - **`[E-APP]`** ($(\lambda x.\, e_b)\ v_i$): Since $\lambda x.\, e_{b,1} \approx_L \lambda x.\, e_{b,2}$ and $v_1 \approx_L v_2$, substitution preserves $L$-equivalence: $e_{b,1}[v_1/x] \approx_L e_{b,2}[v_2/x]$ (by straightforward structural induction on $e_b$).
   - **`[E-SINK-OBS]`** ($\mathsf{emit}_{L'}(v_i)$): If $L' \sqsubseteq_C L$, then `[IFC-SINK-OBS]` gives $\mathsf{conf}(v_i) \sqsubseteq_C L' \sqsubseteq_C L$, so $v_1 \approx_L v_2$ implies $v_1 = v_2$ (for base/serializable `ObsSafe` payloads), appending the identical event to $\mathcal{O}_1|_L$ and $\mathcal{O}_2|_L$. If $L' \not\sqsubseteq_C L$, the event is filtered out of $(\cdot)|_L$, so $\mathcal{O}'_1|_L = \mathcal{O}_1|_L = \mathcal{O}_2|_L = \mathcal{O}'_2|_L$.
   - **`[E-DEBUG-SECRET]`**: Both emit identical `"[REDACTED]"` regardless of secret value.
   - **`[E-FAIL]` / `[E-CATCH]` / `[E-ON-ERR]` / `[E-DEFER]` / `[E-HANDLE]`**: At low $\mathit{pc} \sqsubseteq_C L$, any raised error or performed effect with low label has $L$-equivalent payload and unwinds the identical stack frames in both runs; any high-label error/effect occurs inside a high bracket and is confined by Lemma S1.1. $\blacksquare$

---

### 2.2 Proof of Theorem S1 (Termination-Insensitive Non-Interference)

**Theorem S1 (Termination-Insensitive Non-Interference — TINI).**
Let $e$ be a closed Gift v1.0 program well-typed under
$$\emptyset;\; \emptyset;\; \Sigma;\; \emptyset;\; \mathsf{Public};\; 0 \;\vdash\; e : \tau \;!\; \varepsilon \;\mid\; \rho$$
with $\mathsf{Audit} \notin \rho$ (no explicit audited declassification).
For any two well-typed initial stores $\sigma_1, \sigma_2$ satisfying $\sigma_1 \approx_{\mathsf{Public}} \sigma_2$, if both executions terminate:
$$\langle e, \sigma_1, \epsilon \rangle \;\to^{n_1}\; \langle o_1, \sigma_1', \mathcal{O}_1 \rangle \qquad\text{and}\qquad \langle e, \sigma_2, \epsilon \rangle \;\to^{n_2}\; \langle o_2, \sigma_2', \mathcal{O}_2 \rangle,$$
then:
1. **Outcome Equivalence**: $o_1 \approx_{\mathsf{Public}} o_2$.
2. **Final Store Equivalence**: $\sigma_1' \approx_{\mathsf{Public}} \sigma_2'$.
3. **Exact Public Observation Equality**: $\mathcal{O}_1|_{\mathsf{Public}} = \mathcal{O}_2|_{\mathsf{Public}}$ (identical logs, HTTP responses, `ErrorTrace`, and `Debug`/`Display` outputs).

*Proof.*
Set $L = \mathsf{Public}$. We prove the generalized statement for any pair of well-typed $L$-equivalent configurations $\langle e_1, \sigma_1, \mathcal{O}_1 \rangle$ and $\langle e_2, \sigma_2, \mathcal{O}_2 \rangle$ (with $e_1 \approx_L e_2$, $\sigma_1 \approx_L \sigma_2$, $\mathcal{O}_1 \approx_L \mathcal{O}_2$) that terminate in $n_1$ and $n_2$ steps respectively, by **strong induction on $N = n_1 + n_2$**:

- **Base Case ($N = 0$):** Both $n_1 = 0$ and $n_2 = 0$, so $e_1 = o_1$ and $e_2 = o_2$ are already terminal outcomes. By hypothesis, $o_1 \approx_L o_2$, $\sigma_1 \approx_L \sigma_2$, and $\mathcal{O}_1|_L = \mathcal{O}_2|_L$.
- **Inductive Step ($N > 0$):**
  - *Subcase 1 ($e_1$ is a high-bracketed expression $E[\mathsf{bracket}_{c,s}(e_{10})]$ with $c \not\sqsubseteq_C L$):* Since $e_1$ is not terminal, $n_1 \ge 1$. Take one step $\langle e_1, \sigma_1, \mathcal{O}_1 \rangle \to \langle e_1', \sigma_1', \mathcal{O}_1' \rangle$. By Lemma S1.1, $\sigma_1 \approx_L \sigma_1'$, $\mathcal{O}_1|_L = \mathcal{O}_1'|_L$, and $e_1' \approx_L e_2$. By transitivity of $\approx_L$ (Lemma 1.1), $\sigma_1' \approx_L \sigma_2$ and $\mathcal{O}_1' \approx_L \mathcal{O}_2$. The remaining step sum is $(n_1 - 1) + n_2 = N - 1 < N$. Apply the induction hypothesis to conclude $o_1 \approx_L o_2$, $\sigma_1^* \approx_L \sigma_2^*$, and $\mathcal{O}_1^*|_L = \mathcal{O}_2^*|_L$.
  - *Subcase 2 ($e_2$ is a high-bracketed expression):* Symmetric to Subcase 1, reducing $n_1 + (n_2 - 1) = N - 1 < N$.
  - *Subcase 3 (Neither $e_1$ nor $e_2$ is inside a high bracket):* Because $e_1 \approx_L e_2$ and neither is high-bracketed, either both are terminal (contradicting $N > 0$) or both can take a synchronized low step (by Doc 93 Progress Theorem T4 and Lemma S1.3 Case A):
    $$\langle e_1, \sigma_1, \mathcal{O}_1 \rangle \to \langle e_1', \sigma_1', \mathcal{O}_1' \rangle \quad\text{and}\quad \langle e_2, \sigma_2, \mathcal{O}_2 \rangle \to \langle e_2', \sigma_2', \mathcal{O}_2' \rangle$$
    with $e_1' \approx_L e_2'$, $\sigma_1' \approx_L \sigma_2'$, and $\mathcal{O}_1' \approx_L \mathcal{O}_2'$. The remaining step sum is $(n_1 - 1) + (n_2 - 1) = N - 2 < N$. Apply the induction hypothesis to conclude $o_1 \approx_L o_2$, $\sigma_1^* \approx_L \sigma_2^*$, and $\mathcal{O}_1^*|_L = \mathcal{O}_2^*|_L$.

Instantiating with $e_1 = e_2 = e$ (reflexivity of $\approx_{\mathsf{Public}}$, Lemma 1.1) and $\mathcal{O}_1 = \mathcal{O}_2 = \epsilon$ completes the proof. $\blacksquare$

---

### 2.3 Corollaries: Audited Declassification & `pc_stale` Anti-TOCTOU

**Corollary S1.4 (Audited Declassification / Delimited Non-Interference).**
If $\mathsf{Audit} \in \rho$, then every violation of $\mathcal{O}_1|_{\mathsf{Public}} = \mathcal{O}_2|_{\mathsf{Public}}$ between two $\approx_{\mathsf{Public}}$-equivalent initial stores implies the execution of at least one `[IFC-DECLASSIFY]` step emitting a non-empty $\mathsf{audit}(\text{actor}, \text{reason}, \mathsf{Secret} \to \mathsf{Public})$ event in $\mathcal{O}_{\text{audit}}$.

*Proof.* Contrapositive of Theorem S1: if no `[IFC-DECLASSIFY]` step executes along either trace, the exact proof of Theorem S1 applies unchanged to the executed traces, forcing $\mathcal{O}_1|_{\mathsf{Public}} = \mathcal{O}_2|_{\mathsf{Public}}$. $\blacksquare$

**Corollary S1.5 (`pc_stale` Anti-TOCTOU Soundness).**
In any well-typed program, no `on` state transition or Zone A commit can depend (explicitly or implicitly via control flow) on a `StaleView<D<S>>` value decayed across a `PersistedCps` yield without first re-verifying inside `Db.tx`.

*Proof.* By `[IFC-IF]` / `[IFC-MATCH]`, branching on any `StaleView<T>` sets $\mathit{pc}'_{\text{stale}} = 1$. Because $\mathit{pc}_{\text{stale}}$ is monotone upward under `[IFC-SUB]` and `[IFC-STATE-MUT]` requires $\mathit{pc}_{\text{stale}} = 0$ (`E-MEM-STATE-STALE-MUTATION`), no state transition can be typed inside any branch controlled by a stale value. Explicit passing of `StaleView<T>` to a transition is rejected by `E-MEM-STATE-STALE-ACROSS-YIELD`. $\blacksquare$

---

## 3. Theorem S2: Multi-Tenant Isolation & `TenantCap<T>` Non-Interference

### 3.1 Rank-2 Tenant Brand Discipline & Partitioned Storage Rules

Gift v1.0 enforces multi-tenant isolation using **Rank-2 existential tenant brands** (`'t : Brand`, Doc 92/93) paired with **mandatory 4-backend RLS pushdown** (`TEN-REL-2`) and **MAC-authenticated `PersistedCps` headers** (`TEN-CPS-3`).

**Typing Rules for Tenant Scoping & Storage Access:**

**1. Authentication Scope (`[IFC-AUTH-SCOPE]` — Enforces `E-EFF-TENANT-BRAND-ESCAPE`, `E-EFF-SHADOWED-TENANT`):**
$$\frac{\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e_{\text{req}} : \mathsf{AuthReq} ! \varepsilon_0 \mid \rho_0 \qquad \Phi.\text{brands} = \emptyset \;\; (\text{else } \texttt{E-EFF-SHADOWED-TENANT}) \\
\Delta, 't:\mathsf{Brand};\; \Gamma, c:\mathsf{TenantCap}\langle 't \rangle;\; \Sigma;\; \Phi \cup \{'t\};\; \mathit{pc};\; \mathit{pc}_{\text{stale}} \vdash e_{\text{body}} : \tau ! \varepsilon \mid \rho \\
't \notin \mathrm{ftv}(\tau, \varepsilon, \rho, \Gamma, \Sigma) \;\; (\text{else } \texttt{E-EFF-TENANT-BRAND-ESCAPE})
\end{array}}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{auth\_scope}\ e_{\text{req}}\ \{|'t, c|\, e_{\text{body}}\} : \tau ! \varepsilon_0 \cup \varepsilon \mid \rho_0 \cup \rho}$$

**2. Database Query / Write (`[IFC-DB-READ]`, `[IFC-DB-WRITE]` — Mandatory RLS Pushdown `TEN-REL-2`):**
$$\frac{\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e_{\text{cap}} : \mathsf{TenantCap}\langle 't \rangle ! \bot \mid \emptyset \qquad \Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash q : \mathsf{RelPlan}\langle \text{tbl}, \tau_{\text{row}} \rangle ! \varepsilon \mid \rho
\end{array}}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{db\_query}(e_{\text{cap}}, q) : \mathsf{TenantData}\langle 't, \mathsf{List}\langle\tau_{\text{row}}\rangle \rangle ! \varepsilon \mid \langle \mathsf{Db} \mid \rho \rangle}$$

$$\frac{\begin{array}{c}
\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash e_{\text{cap}} : \mathsf{TenantCap}\langle 't \rangle ! \bot \mid \emptyset \\
\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash v : \tau_{\text{row}} ! \varepsilon \mid \rho \qquad \mathit{pc} \sqcup_C \mathsf{conf}(\tau_{\text{row}}) \sqsubseteq_C \mathsf{Tenant}('t)
\end{array}}{\Delta; \Gamma; \Sigma; \Phi; \mathit{pc}; \mathit{pc}_{\text{stale}} \vdash \mathsf{db\_write}(e_{\text{cap}}, \text{tbl}, k, v) : \mathsf{Unit} ! \varepsilon \mid \langle \mathsf{Db} \mid \rho \rangle}$$

*(Identical rules `[IFC-CACHE-READ]`, `[IFC-CACHE-WRITE]`, `[IFC-CPS-LOAD]`, and `[IFC-CPS-SAVE]` govern $\sigma_{\text{cache}}$ and $\sigma_{\text{cps}}$: every cache key is prefixed by `t` via `TenantCap<'t>`, and every `PersistedCps` frame carries `CpsTenantHeader(t, fid, epoch, MAC)` verified upon resume by `DurableLease.reverify()`.)*

**3. Structured Concurrency Brand Sharing (`[IFC-PAR-TENANT]` — `TEN-PAR-1`):**
Inside `parallel { e_1; e_2 }` or `race { e_1; e_2 }`, both child tasks inherit the **same** immutable `'t : Brand` and read-only reference to `c : TenantCap<'t>`, with neither branch permitted to install a nested `auth_scope` (`E-EFF-SHADOWED-TENANT`) or escape `'t` (`E-EFF-TENANT-BRAND-ESCAPE`).

---

### 3.2 Supporting Lemmas for Multi-Tenant Isolation

**Lemma S2.1 (Capability Unforgeability & Singleton Tenant Brand Invariant).**
Suppose a closed computation $e_{\text{body}}$ executes inside $\mathsf{auth\_scope}$ instantiated with runtime tenant $T_1 \in \mathcal{T}$ (binding $'t \mapsto T_1$ and $c \mapsto \mathsf{TenantCap}(T_1)$), with no `Audit`-gated `impersonate` effect in $\rho$. Then at every reachable configuration $\langle e', \sigma', \mathcal{O}' \rangle$:
1. Every value of type $\mathsf{TenantCap}\langle 't' \rangle$ reachable from $e'$ or $\sigma'$ has runtime brand $T_1$.
2. No value $\mathsf{TenantCap}(T_2)$ with $T_2 \neq T_1$ can be constructed, deserialized, cast, or retrieved from $\sigma_{\text{mem}}, \sigma_{\text{db}}, \sigma_{\text{cache}}, \sigma_{\text{cps}}$.

*Proof.*
By Doc 93 Theorem T10 (Rank-2 `TenantCap<T>` Non-Forgery) combined with three structural invariants:
1. **Sealed Constructor**: $\mathsf{TenantCap}\langle 't \rangle$ has no public constructor, is `!Codec` (cannot be deserialized from DB/cache/network), and is `!Persist` (cannot be serialized directly into a `PersistedCps` payload; instead, the runtime stamps `CpsTenantHeader` and re-mints `TenantCap<'t>` only after `DurableLease.reverify()` validates the MAC against $T_1$).
2. **Invariance (`[S-CAP-INV]`)**: $\mathsf{TenantCap}\langle T_1 \rangle <: \mathsf{TenantCap}\langle T_2 \rangle \iff T_1 = T_2$, preventing coercion via subtyping.
3. **Non-Shadowing (`E-EFF-SHADOWED-TENANT`) & Non-Escape (`E-EFF-TENANT-BRAND-ESCAPE`)**: Because $\Phi.\text{brands} = \emptyset$ is required to open a new `auth_scope`, no inner `auth_scope` for $T_2$ can be opened inside $T_1$'s scope; and because `'t` cannot escape an earlier `auth_scope` in any return value, closure, or mutable cell in $\Sigma$, no stale `TenantCap(T_2)` from a prior scope can reside in $\sigma_{\text{mem}}$.
By induction on the reduction sequence, every $\mathsf{TenantCap}$ value reachable during $e_{\text{body}}$ is a copy/reference of the single minted $\mathsf{TenantCap}(T_1)$. $\blacksquare$

---

**Lemma S2.2 (Mandatory Partition Key & 4-Backend RLS Soundness).**
Every operational transition that reads or writes $\sigma_{\text{db}}(t, \cdot, \cdot)$, $\sigma_{\text{cache}}(t, \cdot)$, or $\sigma_{\text{cps}}(t, \cdot)$ extracts $t$ directly from a runtime value $v_{\text{cap}} = \mathsf{TenantCap}(t)$ passed to the storage primitive (`[E-DB-READ]`, `[E-DB-WRITE]`, `[E-CACHE-*]`, `[E-CPS-*]`). Specifically:
- **SQL / Postgres / SQLite / DuckDB**: `RelPlan` compiles to a parameterized query with an unconditional root predicate `WHERE tenant_id = $1` bound to $t$ before any projection, join, aggregation, or `LIMIT`.
- **Full-Text / Vector Search (Tantivy / Qdrant)**: Tenant filter `tenant_id == t` is pushed down **pre-RRF** (before Reciprocal Rank Fusion and top-$k$ scoring), preventing $T_2$'s document frequencies or rank positions from perturbing $T_1$'s top-$k$ results.
- **`PersistedCps` Resume**: Loading frame $\text{fid}$ checks $\mathsf{MAC}(K_{\text{cps}}, (t, \text{fid}, \text{epoch}, \text{payload}))$ against the active $t$, rejecting any cross-tenant frame ID guess with `Fail(TenantMismatch)` before deserializing the frame payload.

*Proof.* Direct inspection of the operational semantics rules `[E-DB-*]`, `[E-CACHE-*]`, `[E-CPS-*]` and the sealed `std.db` / `std.cache` / `std.cps` APIs (which accept no raw string tenant IDs and require `TenantCap<'t>` as a mandatory parameter). $\blacksquare$

---

### 3.3 Proof of Theorem S2 (Multi-Tenant Isolation & `TenantCap<T>` Non-Interference)

**Theorem S2 (Multi-Tenant Isolation & `TenantCap<T>` Non-Interference).**
Let $e_{\text{body}}$ be a closed computation well-typed inside an authenticated scope for tenant $T_1 \in \mathcal{T}$:
$$'t:\mathsf{Brand};\; c:\mathsf{TenantCap}\langle 't \rangle;\; \Sigma;\; \{'t\};\; \mathsf{Public};\; 0 \;\vdash\; e_{\text{body}} : \tau \;!\; \varepsilon \;\mid\; \rho$$
with $\mathsf{Audit} \notin \rho$ (no audited `impersonate` or `declassify`). Instantiate $'t \mapsto T_1, c \mapsto \mathsf{TenantCap}(T_1)$, and let $T_2 \in \mathcal{T}$ be any distinct tenant ($T_2 \neq T_1$). Then:

1. **(Write Isolation — Integrity of $T_2$):** For any terminating execution $\langle e_{\text{body}}, \sigma, \epsilon \rangle \to^* \langle o, \sigma', \mathcal{O} \rangle$:
   $$\sigma'_{\text{db}}|_{T_2} = \sigma_{\text{db}}|_{T_2}, \qquad \sigma'_{\text{cache}}|_{T_2} = \sigma_{\text{cache}}|_{T_2}, \qquad \sigma'_{\text{cps}}|_{T_2} = \sigma_{\text{cps}}|_{T_2}.$$
2. **(Read & Inference Isolation — Confidentiality of $T_2$):** For any two well-typed stores $\sigma_1, \sigma_2$ satisfying $\sigma_1 \approx_{\mathsf{Tenant}(T_1)} \sigma_2$ (agreeing on $\mathsf{Public}$ and $T_1$, while differing **arbitrarily** on all DB rows, cache keys, and `PersistedCps` frames belonging to every $T_2 \neq T_1$), if both runs terminate:
   $$\langle e_{\text{body}}, \sigma_1, \epsilon \rangle \to^{n_1} \langle o_1, \sigma_1', \mathcal{O}_1 \rangle \quad\text{and}\quad \langle e_{\text{body}}, \sigma_2, \epsilon \rangle \to^{n_2} \langle o_2, \sigma_2', \mathcal{O}_2 \rangle,$$
   then:
   $$o_1 \approx_{\mathsf{Tenant}(T_1)} o_2, \qquad \sigma_1' \approx_{\mathsf{Tenant}(T_1)} \sigma_2', \qquad \text{and}\qquad \mathcal{O}_1|_{\mathsf{Tenant}(T_1)} = \mathcal{O}_2|_{\mathsf{Tenant}(T_1)}.$$

*Proof.*
**Part 1 (Write Isolation):**
Proceed by induction on the reduction length $n$ of $\langle e_{\text{body}}, \sigma, \epsilon \rangle \to^n \langle o, \sigma', \mathcal{O} \rangle$. The only transitions that modify $\sigma_{\text{db}}$, $\sigma_{\text{cache}}$, or $\sigma_{\text{cps}}$ are `[E-DB-WRITE]`, `[E-CACHE-WRITE]`, and `[E-CPS-SAVE]`. By Lemma S2.2, each such transition takes a runtime value $v_{\text{cap}} = \mathsf{TenantCap}(t)$ and writes exclusively to partition $t$. By Lemma S2.1, every reachable $\mathsf{TenantCap}$ value in $e_{\text{body}}$ has $t = T_1$. Since $T_2 \neq T_1$, no step ever modifies $\sigma_{\text{db}}|_{T_2}$, $\sigma_{\text{cache}}|_{T_2}$, or $\sigma_{\text{cps}}|_{T_2}$.

**Part 2 (Read & Inference Isolation):**
Set attacker clearance $L = \mathsf{Tenant}(T_1) \in \mathcal{L}_C$.
1. By Definition 1.1, for every $T_2 \neq T_1$, $\mathsf{Tenant}(T_2) \not\sqsubseteq_C \mathsf{Tenant}(T_1) = L$, and $\mathsf{Secret} \not\sqsubseteq_C L$.
2. By Lemma S2.1 and Lemma S2.2, every storage read (`[E-DB-READ]`, `[E-CACHE-READ]`, `[E-CPS-LOAD]`) executed by $e_{\text{body}}$ accesses only partition $T_1$. Because $\sigma_1 \approx_{\mathsf{Tenant}(T_1)} \sigma_2$, Definition 1.9 guarantees that $\sigma_{1,\text{db}}|_{T_1} \approx_L \sigma_{2,\text{db}}|_{T_1}$, $\sigma_{1,\text{cache}}|_{T_1} \approx_L \sigma_{2,\text{cache}}|_{T_1}$, and $\sigma_{1,\text{cps}}|_{T_1} \approx_L \sigma_{2,\text{cps}}|_{T_1}$. Thus every storage read returns $L$-equivalent values in both runs.
3. For any pre-RRF search query or `PersistedCps` frame-ID lookup: if $e_{\text{body}}$ supplies an arbitrary frame ID $\text{fid}$ that happens to belong to $T_2$ in $\sigma_1$ and not exist in $\sigma_2$, `[E-CPS-LOAD]` looks up exclusively $(T_1, \text{fid})$, which is absent in both $\sigma_1|_{T_1}$ and $\sigma_2|_{T_1}$ (and any MAC check against $T_1$ fails identically in both runs with `Fail(NotFound)`), preventing even an existence-oracle inference on $T_2$'s frame IDs or cache keys.
4. For `parallel` / `race` sub-computations (`TEN-PAR-1`): both child threads inherit the identical brand $T_1$ and cannot forge $T_2$, so every interleaved step preserves $\approx_{\mathsf{Tenant}(T_1)}$.
5. Applying the exact strong-induction proof of Theorem S1 instantiated at clearance $L = \mathsf{Tenant}(T_1)$ (using Lemma S1.1 Confinement and Lemma S1.3 Lockstep Simulation) yields $o_1 \approx_{\mathsf{Tenant}(T_1)} o_2$, $\sigma_1' \approx_{\mathsf{Tenant}(T_1)} \sigma_2'$, and $\mathcal{O}_1|_{\mathsf{Tenant}(T_1)} = \mathcal{O}_2|_{\mathsf{Tenant}(T_1)}$. $\blacksquare$

---

## 4. Theorem S3: Constant-Time `Secret<T>` Leakage Freedom

While Theorem S1 guarantees functional non-interference on explicit outputs, a co-resident microarchitectural adversary $\mathcal{A}_{\mathsf{CT}}$ can observe instruction-cache / branch-predictor trajectories (secret-dependent branches), data-cache lines (secret-dependent memory indexing), variable-time ALU latencies (integer division/modulo), allocation sizes, and unscrubbed dead stack/heap memory. Theorem S3 proves **strong lockstep leakage-trace equivalence** for all `Secret<T>` computations.

### 4.1 Formal Leakage-Trace Operational Semantics

**Definition 4.1 (Leakage Event Alphabet $\mathcal{E}_{\text{leak}}$).**
Every small-step transition emits an explicit microarchitectural leakage event $\tau_{\text{leak}} \in \mathcal{E}_{\text{leak}}$:
$$\begin{aligned}
\mathcal{E}_{\text{leak}} \;\;::=\;\;& \epsilon && \text{(silent register-only constant-time step)} \\
\mid\;& \mathsf{br}(b, \text{pc}_{\text{loc}}) && \text{(branch taken } b \in \{\mathsf{true}, \mathsf{false}\} \text{ at code address } \text{pc}_{\text{loc}}\text{)} \\
\mid\;& \mathsf{rd}(\ell, \text{idx}) && \text{(memory read at base location } \ell \text{, offset } \text{idx}\text{)} \\
\mid\;& \mathsf{wr}(\ell, \text{idx}) && \text{(memory write at base location } \ell \text{, offset } \text{idx}\text{)} \\
\mid\;& \mathsf{vt}(\text{op}, v_1, v_2) && \text{(variable-time op } \text{op} \in \{\mathsf{div}, \mathsf{rem}, \mathsf{var\_shift}\} \text{ exposing operands)} \\
\mid\;& \mathsf{sz}(n) && \text{(dynamic allocation or } \mathsf{size\_of} \text{ observation of } n \text{ bytes)} \\
\mid\;& \mathsf{ct}(\text{op}, n) && \text{(constant-time } \texttt{subtle} \text{ op exposing only byte-length } n\text{)} \\
\mid\;& \mathsf{zero}(\ell, n) && \text{(volatile } \texttt{zeroize} \text{ scrub of } n \text{ bytes at } \ell \text{ on LIFO drop)}
\end{aligned}$$

The **leakage-instrumented small-step relation** is written:
$$\langle e, \sigma \rangle \;\xrightarrow{\tau_{\text{leak}}}\; \langle e', \sigma' \rangle$$
and its multi-step closure $\langle e, \sigma \rangle \xrightarrow{\mathcal{T}_{\text{leak}}}^* \langle o, \sigma' \rangle$ concatenates all emitted events into the trace $\mathcal{T}_{\text{leak}} \in \mathcal{E}_{\text{leak}}^*$.

**Key Leakage-Trace Reduction Rules:**
- **Branching (`[L-IF]`):** $\langle \mathsf{if}_{\text{pc}_{\text{loc}}}\ b\ e_1\ e_2, \sigma \rangle \xrightarrow{\mathsf{br}(b, \text{pc}_{\text{loc}})} \langle e_{\text{chosen}}, \sigma \rangle$.
- **Indexed Load/Store (`[L-IDX-RD]`, `[L-IDX-WR]`):** $\langle a[i], \sigma \rangle \xrightarrow{\mathsf{rd}(\ell_a, i)} \langle v, \sigma \rangle$; $\langle a[i] := v, \sigma \rangle \xrightarrow{\mathsf{wr}(\ell_a, i)} \langle (), \sigma' \rangle$.
- **Variable-Time Arithmetic (`[L-VT]`):** $\langle v_1 \mathbin{\mathsf{div}} v_2, \sigma \rangle \xrightarrow{\mathsf{vt}(\mathsf{div}, v_1, v_2)} \langle v_1 / v_2, \sigma \rangle$.
- **Constant-Time `subtle` Operations (`[L-CT-EQ]`, `[L-CT-SEL]`, `[L-CT-ARITH]`):**
  $$\frac{|v_1| = |v_2| = n}{\langle \mathsf{ct\_eq}(\mathsf{Secret}(v_1), \mathsf{Secret}(v_2)), \sigma \rangle \;\xrightarrow{\mathsf{ct}(\mathsf{eq}, n)}\; \langle \mathsf{Secret}(\mathsf{Choice}(v_1 = v_2)), \sigma \rangle}\;\text{[L-CT-EQ]}$$
  $$\frac{|v_1| = |v_2| = n}{\langle \mathsf{ct\_select}(\mathsf{Secret}(c), \mathsf{Secret}(v_1), \mathsf{Secret}(v_2)), \sigma \rangle \;\xrightarrow{\mathsf{ct}(\mathsf{sel}, n)}\; \langle \mathsf{Secret}(\text{if } c \text{ then } v_1 \text{ else } v_2), \sigma \rangle}\;\text{[L-CT-SEL]}$$
  *(Notice: `ct_eq` returns `Secret<Choice>`, NOT public `Bool`, so branching on the result is still statically forbidden unless explicitly declassified under `Audit`!)*
- **Deterministic LIFO `zeroize` Drop (`[L-DROP-SECRET]`):**
  $$\frac{\Sigma(\ell) = (\mathsf{Secret}\langle\tau\rangle, \mathsf{Secret}, \iota) \quad |\sigma_{\text{mem}}(\ell)| = n \quad \sigma'_{\text{mem}} = \sigma_{\text{mem}}[\ell \mapsto \mathbf{0}^n]}{\langle \mathsf{drop}(\ell), \sigma \rangle \;\xrightarrow{\mathsf{zero}(\ell, n)}\; \langle (), \sigma' \rangle}\;\text{[L-DROP-SECRET]}$$

---

### 4.2 Equal-Length Secret Indistinguishability ($\approx_{\mathsf{CT}}$) & Static CT-Discipline

**Definition 4.2 (Equal-Length CT Store Equivalence $\sigma_1 \approx_{\mathsf{CT}} \sigma_2$).**
Two well-typed stores $\sigma_1, \sigma_2$ under $\Sigma$ are **CT-indistinguishable**, written $\sigma_1 \approx_{\mathsf{CT}} \sigma_2$, iff:
1. **Identical Public & Tenant State**: $\forall \ell \in \mathrm{dom}(\Sigma)$ with $c_\ell \neq \mathsf{Secret}$, $\sigma_{1,\text{mem}}(\ell) = \sigma_{2,\text{mem}}(\ell)$ (and identical $\sigma_{\text{db}}, \sigma_{\text{cache}}, \sigma_{\text{cps}}$).
2. **Equal-Length Secret Cells**: $\forall \ell \in \mathrm{dom}(\Sigma)$ with $c_\ell = \mathsf{Secret}$, $\sigma_{1,\text{mem}}(\ell) = \mathsf{Secret}(v_1)$ and $\sigma_{2,\text{mem}}(\ell) = \mathsf{Secret}(v_2)$ satisfy $|v_1| = |v_2|$ (identical byte length / fixed static size).
3. **Identical Dead-Memory State**: $\sigma_{1,\text{dead}} = \sigma_{2,\text{dead}}$.

**Static CT-Discipline Rules (Doc 63 & Doc 98 §3.12):**
A program $e$ is **CT-well-typed** iff its typing derivation obeys all six static CT restrictions:
1. **No Secret-Dependent Control Flow (`E-OPS-IFC-SECRET-BRANCH`)**: Every `if`, `match`, `while`, `&&`/`||` short-circuit, and `?` early-return condition has $\mathsf{conf}(\tau_{\text{cond}}) \neq \mathsf{Secret}$.
2. **No Secret-Dependent Memory Indexing (`E-OPS-SEC-SECRET-INDEX`)**: Every array/slice index $i$, `BoundedMap` lookup key, and heap allocation length has $\mathsf{conf}(\tau_{\text{idx}}) \neq \mathsf{Secret}$.
3. **No Variable-Time Secret Operations (`E-OPS-SEC-VAR-TIME-OP`)**: Division (`/`), remainder (`%`), variable-time shifts, and non-constant-time `Eq`/`Ord` (`E-TYP-DRV-SECRET-EQ`) are banned on `Secret<T>`; only `std.crypto.subtle` primitives (`ct_eq`, `ct_select`, `ct_lt`, bitwise ops, fixed-width wrapping arithmetic) are permitted.
4. **No Secret Structural Projection or Layout Queries (`E-OPS-SEC-SECRET-ACCESS`, `E-OPS-IFC-SECRET-SIZE-LEAK`)**: Field projection through `Secret<T>` and `size_of`/`layout_of` on `Secret<T>` are banned outside `std.crypto`.
5. **No Secret Persistence Across Yields (`E-OPS-IFC-SECRET-PERSIST`)**: `Secret<T>` is `!Persist`, preventing secret values from being serialized into `PersistedCps` frames.
6. **Mandatory `ZeroizeOnDrop` (Doc 94 LIFO Drop Discipline)**: Every `Secret<T>` allocation is statically bound to a deterministic MVS-2A LIFO drop site invoking `[L-DROP-SECRET]`, even along `Fail`/`Cancel` unwinding paths (`defer`/`on_err`, Doc 88).

---

### 4.3 Supporting Lemmas & Proof of Theorem S3

**Lemma S3.1 (Zero Secret-Dependent Control Flow).**
If $e_1 \approx_{\mathsf{CT}} e_2$, $\sigma_1 \approx_{\mathsf{CT}} \sigma_2$, and $e_1, e_2$ are CT-well-typed, then whenever $e_1$ reduces a branch redex (`if`, `match`, `while`, `?`), $e_2$ reduces the exact same branch redex at the same $\text{pc}_{\text{loc}}$ with the exact same branch decision $b_1 = b_2$, emitting identical $\mathsf{br}(b_1, \text{pc}_{\text{loc}})$.

*Proof.* By `E-OPS-IFC-SECRET-BRANCH`, the branch condition has $\mathsf{conf}(\tau_{\text{cond}}) \neq \mathsf{Secret}$. By Definition 4.2(1) and $e_1 \approx_{\mathsf{CT}} e_2$, all non-`Secret` values are **strictly equal** ($v_{b,1} = v_{b,2}$). Hence both runs evaluate the identical branch direction $b_1 = b_2$ at $\text{pc}_{\text{loc}}$. $\blacksquare$

**Lemma S3.2 (Zero Secret-Dependent Memory Addressing & Variable-Time Ops).**
Under the hypotheses of Lemma S3.1:
1. Every memory read/write redex accesses the exact same $(\ell, \text{idx})$, emitting identical $\mathsf{rd}(\ell, \text{idx})$ / $\mathsf{wr}(\ell, \text{idx})$.
2. Every variable-time op (`div`, `rem`) operates exclusively on non-`Secret` equal operands ($v_{1,a} = v_{2,a}, v_{1,b} = v_{2,b}$), emitting identical $\mathsf{vt}(\text{op}, v_a, v_b)$.
3. Every dynamic allocation size is non-`Secret`, emitting identical $\mathsf{sz}(n)$.

*Proof.* Immediate from `E-OPS-SEC-SECRET-INDEX`, `E-OPS-SEC-VAR-TIME-OP`, `E-OPS-IFC-SECRET-SIZE-LEAK`, and Definition 4.2(1) (exact equality of all non-`Secret` values). $\blacksquare$

**Lemma S3.3 (`subtle` Primitive & `zeroize` Drop Trace Invariance).**
Under the hypotheses of Lemma S3.1:
1. Every `subtle` primitive on equal-length `Secret<T>` operands emits $\mathsf{ct}(\text{op}, n)$ depending solely on $n = |v_1| = |v_2|$, and preserves equal output length $|v'_1| = |v'_2|$.
2. Every `[L-DROP-SECRET]` step at scope exit scrubs the identical address $\ell$ and byte length $n$, emitting identical $\mathsf{zero}(\ell, n)$ and writing $\mathbf{0}^n$ to $\sigma'_{\text{dead}}(\ell)$ in both runs.

*Proof.* Direct inspection of `[L-CT-EQ]`, `[L-CT-SEL]`, and `[L-DROP-SECRET]`, noting that all `subtle` primitives are fixed-width / length-preserving total functions and MVS-2A LIFO drop order (Doc 94) depends solely on static lexical scope structure (never on secret values). $\blacksquare$

---

**Theorem S3 (Constant-Time `Secret<T>` Leakage Freedom — Strong Lockstep Bisimulation).**
Let $e$ be a closed CT-well-typed Gift v1.0 program with $\mathsf{Audit} \notin \rho$. For any two initial stores $\sigma_1 \approx_{\mathsf{CT}} \sigma_2$:
1. **Strong Lockstep Termination & Step-Count Equality**: $\langle e, \sigma_1 \rangle$ terminates in $n$ steps iff $\langle e, \sigma_2 \rangle$ terminates in the **exact same** $n$ steps ($n_1 = n_2 = n$).
2. **Identical Microarchitectural Leakage Trace**: If $\langle e, \sigma_1 \rangle \xrightarrow{\mathcal{T}_{\text{leak},1}}^n \langle o_1, \sigma_1' \rangle$ and $\langle e, \sigma_2 \rangle \xrightarrow{\mathcal{T}_{\text{leak},2}}^n \langle o_2, \sigma_2' \rangle$, then
   $$\mathcal{T}_{\text{leak},1} \;=\; \mathcal{T}_{\text{leak},2}$$
   (identical sequence of every branch decision, memory read/write address, variable-time op, allocation size, `subtle` op, and `zeroize` scrub).
3. **Zero Post-Drop Secret Residue**: For every `Secret<T>` location $\ell$ allocated and dropped during execution, $\sigma'_{1,\text{dead}}(\ell) = \sigma'_{2,\text{dead}}(\ell) = \mathbf{0}^{|\ell|}$.

*Proof.*
We prove by induction on $k \ge 0$ that $\approx_{\mathsf{CT}}$ is a **strong bisimulation** on CT-well-typed configurations:
- **Single-Step Strong Bisimulation**: Suppose $e_1 \approx_{\mathsf{CT}} e_2$ and $\sigma_1 \approx_{\mathsf{CT}} \sigma_2$. Because `E-OPS-IFC-SECRET-BRANCH` eliminates all secret-dependent branching, there are **zero** high-bracketed secret branches! Consequently, $e_1$ and $e_2$ always share the exact same evaluation context $E$ and the exact same redex constructor:
  - Branch redexes: by Lemma S3.1, both take the identical branch and emit identical $\mathsf{br}(b, \text{pc}_{\text{loc}})$, preserving $e'_1 \approx_{\mathsf{CT}} e'_2$.
  - Memory / ALU / allocation redexes: by Lemma S3.2, both emit identical $\mathsf{rd}/\mathsf{wr}/\mathsf{vt}/\mathsf{sz}$ events and preserve $\sigma'_1 \approx_{\mathsf{CT}} \sigma'_2$ (if writing a `Secret<T>` cell $\ell$, both write equal-length values $|v'_1| = |v'_2|$).
  - `subtle` and `zeroize` redexes: by Lemma S3.3, both emit identical $\mathsf{ct}(\text{op}, n)$ / $\mathsf{zero}(\ell, n)$ events, preserve $\sigma'_1 \approx_{\mathsf{CT}} \sigma'_2$, and zeroize dropped secret locations to $\mathbf{0}^n$.
  - Error unwinding (`Fail` / `Cancel` / `defer` / `on_err`): since `?` and `if` cannot branch on `Secret<T>`, both runs unwind at the exact same step and execute the exact same LIFO `zeroize` drop sequence (Doc 94).
- **Induction on $n$**: By induction on $k = 0, 1, \dots, n$, every step $k$ emits $\tau_{\text{leak},1}^{(k)} = \tau_{\text{leak},2}^{(k)}$ and reaches $e_1^{(k)} \approx_{\mathsf{CT}} e_2^{(k)}$ and $\sigma_1^{(k)} \approx_{\mathsf{CT}} \sigma_2^{(k)}$. Therefore $e_1^{(k)}$ is terminal iff $e_2^{(k)}$ is terminal (hence $n_1 = n_2 = n$), $\mathcal{T}_{\text{leak},1} = \mathcal{T}_{\text{leak},2}$, and all dropped secret locations are $\mathbf{0}^n$ in both stores. $\blacksquare$

*Remark (Why Theorem S3 is Stronger than Theorem S1):* Theorem S1 is *termination-insensitive* (allowing different step counts inside high tenant branches), whereas Theorem S3 is a **termination-sensitive, step-for-step strong bisimulation** for `Secret<T>` because secret-dependent branching is banned entirely.

---

### 4.4 Backend Lowering & Binary Verification Contract (Law #4 Defense-in-Depth)

Because LLVM or target CPUs can theoretically transform branchless IR into branches (e.g., `Select` lowering) or elide dead zeroize stores, Gift v1.0 pairs Theorem S3 with a 3-layer backend contract (Doc 63):
1. **CT-IR Barrier Preservation**: `subtle` operations emit `core::hint::black_box` / inline-asm value barriers on choice masks; `zeroize` emits volatile stores + compiler memory fence (`atomic::compiler_fence(SeqCst)`).
2. **Static Binary Relational Check**: CI runs `cargo-checkct` and `BINSEC/Rel` on compiled release binaries for every `std.crypto` / `Secret<T>` entry point, verifying that x86-64/ARM64 machine code preserves $\mathcal{T}_{\text{leak},1} = \mathcal{T}_{\text{leak},2}$.
3. **Empirical Timing Gate**: `dudect-bencher` Welch's $t$-test ($|t| < 4.5$) runs on hardware CI runners to detect microarchitectural timing regressions.

---

## 5. Theorem S4: Taint Integrity — Zero Unvalidated Injection

### 5.1 Ingress Taint Model & Unicode 16.0.0 `TaintGate` Specification

Every external ingress boundary in Gift v1.0 — HTTP request bodies/headers/query parameters, RPC payloads, CLI arguments, environment variables, file reads, database raw imports, and Zone C FFI return values (`Seam S1–S3`, Doc 98) — has return type strictly wrapped in `Untrusted<T>` (integrity $\iota = \mathsf{Untrusted}$).

**Definition 5.1 (Per-Sink `TaintGate` Verification Predicates $\mathcal{P}_K$ — Unicode 16.0.0 Pinned).**
Every `TaintGate` transition $\mathsf{verify}_K : \mathsf{Untrusted}\langle T \rangle \xrightarrow{\text{move}} \mathsf{Safe}\langle K, T' \rangle ! \mathsf{TaintErr}$ executes a deterministic, total, $O(n)$-time validation and canonicalization pipeline over **pinned Unicode 16.0.0** static tables (`gift-unicode-data`, recorded in `gift.lock` and `GFC1` header `unicode_ver`):

| Sink Tag $K$ | Output Wrapper Type | Formal Predicate $\mathcal{P}_K$ (All Mandatory) |
| :--- | :--- | :--- |
| $\mathsf{Prose}$ | `PolicyVerified<Text>` | UAX #15 Stream-Safe ($\le 30$ consecutive non-starter combining marks, `E-GATE-COMBINING-FLOOD`) $\land$ NFC normalization $\land$ post-normalization `len_bytes <= max_output_bytes` $\land$ zero C0/C1 controls (except `\t\n\r`), NUL, non-characters, and Bidi overrides/isolates (`U+202A..=202E`, `U+2066..=2069`, `U+200E..=200F`, `U+061C`) |
| $\mathsf{Ident}$ | `Safe<Identifier>` / `Safe<Username>` | Stream-Safe ($\le 30$) $\land$ NFKC normalization $\land$ post-NFKC `max_output_bytes` $\land$ zero `Default_Ignorable` (`ZWSP`/`ZWJ`/`ZWNJ`/`U+00AD`) $\land$ UTS #39 Single-Script Restriction $\land$ `ConfusableSkeleton` key derivation |
| $\mathsf{SqlIdent}$ | `Safe<SqlIdent>` | Strict ASCII allowlist `[A-Za-z_][A-Za-z0-9_]{0,62}` (verified by anchored $O(n)$ `StaticDfa`), zero NUL/quotes/whitespace |
| $\mathsf{SqlParam}$ | `Safe<SqlParam>` | Wire-bound typed parameter (never concatenated into SQL text), zero NUL bytes, NFC-canonicalized if text |
| $\mathsf{HtmlText}$ / $\mathsf{HtmlAttr}$ | `Safe<HtmlText>` / `Safe<HtmlAttr>` | Stream-Safe ($\le 30$) $\land$ NFC $\land$ Bidi/control reject $\land$ total entity escaping (`&`, `<`, `>`, `"`, `'`, `/`) |
| $\mathsf{ShellArg}$ | `Safe<ShellArg>` | Strict argv vector element (zero shell-string invocation exists in `std.process`), zero NUL bytes, no leading `-` when flag-injection guard enabled |
| $\mathsf{FilePath}$ | `Safe<FilePath>` | Strict ASCII allowlist `[A-Za-z0-9._-]+`, rejecting `..`, `/`, `\`, NUL, and OS-reserved names |
| $\mathsf{HttpUrl}$ | `Safe<HttpUrl>` | Scheme allowlist (`https`/`http`) $\land$ UTS #46 IDNA2008 Punycode host $\land$ percent-encoding $\land$ SSRF private/loopback IP block |
| $\mathsf{ZoneA}$ | `NfcBoundedStr<N>` / `AsciiBoundedStr<N>` | Stream-Safe + NFC (or table-free $O(n)$ ASCII check in `gift-core-axioms`) $\land$ post-normalization `len_bytes <= N` $\land$ zero-padded canonical tail (`buf[len..] == 0`) $\land$ optional anchored $O(n)$ `regex_a!` `StaticDfa` (`\A...\z`) |

**Termination & DoS-Freedom of $\mathcal{P}_K$:**
- Because UAX #15 Stream-Safe rejects any input with $>30$ consecutive non-starter combining marks (`E-GATE-COMBINING-FLOOD`), canonical reordering runs in $O(1)$ scratch space and strict $O(n)$ time.
- Checking `max_output_bytes` **after** NFC/NFKC defeats 11×–18× Unicode normalization expansion bombs (e.g., `U+FDFA`).
- All regex predicates inside `verify()` use strictly regular Thompson NFA / Lazy-DFA / `StaticDfa` with full-match anchoring (`\A...\z`, `E-REGEX-UNANCHORED-VERIFY`, `E-REGEX-NONREGULAR-FEATURE`), guaranteeing strict $O(n)$ time and zero ReDoS.

---

### 5.2 Supporting Lemmas for Taint Integrity

**Lemma S4.1 (Taint Monotonicity / Absorbing `Untrusted`).**
For any expression $e$ not containing a `TaintGate::verify`$_K$ call, if any free variable $x \in \mathrm{fv}(e)$ has $\mathsf{integ}(\Gamma(x)) = \mathsf{Untrusted}$, then every derived value produced from $x$ by pure operations (concatenation, formatting, record/sum construction, container insertion, projection) has $\mathsf{integ}(\tau) = \mathsf{Untrusted}$.

*Proof.* By Definition 1.3, $\mathsf{Untrusted} \wedge_I \iota = \mathsf{Untrusted}$ for all $\iota \in \mathcal{L}_I$. In the typing rules for pure combinators, the output integrity is the meet $\bigwedge_i \mathsf{integ}(\tau_i)$ of all inputs; and `Untrusted<T>` is an opaque wrapper with no public field-extraction or `.unwrap()` method outside `TaintGate`. Hence no pure expression can synthesize $\mathsf{Verified}(\{K\})$ from $\mathsf{Untrusted}$. $\blacksquare$

**Lemma S4.2 (Affine Move-Consumption & Sealed `Safe<K, T>` Unforgeability).**
1. Because `Untrusted<T>` is affine (move-only in MVS-2A, Doc 94), invoking $\mathsf{verify}_K(u)$ consumes the linear ownership of $u$ from $\Gamma$, making it statically impossible to reuse, alias, or mutate $u$ concurrently during or after verification (eliminating TOCTOU between validation and sink consumption).
2. The constructor `Safe<K, T>` (including `PolicyVerified<Text>`, `NfcBoundedStr<N>`, `AsciiBoundedStr<N>`) is module-private to `std.taint` / Wall 2 `TaintGate` and `!Codec` (cannot be forged via deserialization). Thus every closed runtime value of type `Safe<K, T'>` in any reachable configuration was minted by a successful `[E-VERIFY-OK]` step satisfying $\mathcal{P}_K$.

*Proof.* By induction on the reduction sequence $\langle e, \sigma \rangle \to^* \langle e', \sigma' \rangle$: the initial store contains no forged `Safe<K, T'>` values for external ingress; MVS-2A linearity (Doc 94 Invariant I1–I2) prevents aliasing of `Untrusted<T>` across `verify_K`; and `[E-VERIFY-OK]` is the sole operational rule introducing `Safe_K(v')`, guarded by premise $\mathcal{P}_K(v) = \mathsf{Ok}(v')$. $\blacksquare$

**Lemma S4.3 (Sink Type-Boundary Isolation).**
Every sensitive sink primitive in Gift v1.0 has a static type signature requiring $\mathsf{Verified}(\{K\}) \preceq_I \mathsf{integ}(\tau)$ (`[IFC-SINK-INTEG]`, enforced by `E-TYP-UNTRUSTED-BYPASS`):
- **SQL Sinks** (`RelPlan` / `std.db`): Identifiers require `Safe<SqlIdent>`; query values require `Safe<SqlParam>` (or statically typed primitives). Raw string interpolation into SQL is non-existent in `std.db`.
- **HTML Sinks** (`std.html`): Text nodes require `Safe<HtmlText>`; attributes require `Safe<HtmlAttr>`.
- **Shell / Process Sinks** (`std.process.Command`): Executable paths are static literals or `Safe<FilePath>`; arguments require `Safe<ShellArg>` passed directly to OS `execve` argv (zero `/bin/sh -c` string execution).
- **Zone A `core_m0` Sinks** (`step` / `step_slice` / `step_in_place` entrypoints): All string/bytes inputs crossing the Zone B/C $\to$ Zone A seam must be `NfcBoundedStr<N>`, `AsciiBoundedStr<N>`, or `Safe<ZoneA, T>` (Doc 95 Wall 2 `TaintGate` verification).

*Proof.* Direct inspection of the `[IFC-SINK-INTEG]` typing rule and the sealed `std.*` / Zone A ABI signatures (Doc 95 / Doc 98). $\blacksquare$

---

### 5.3 Proof of Theorem S4 (Taint Integrity — Zero Unvalidated Injection)

**Theorem S4 (Taint Integrity — Zero Unvalidated Injection).**
Let $e$ be a closed well-typed Gift v1.0 program executing from an initial store $\sigma_0$ where all external ingress channels produce `Untrusted<T>`. Suppose the execution trace
$$\langle e, \sigma_0, \epsilon \rangle \;\xrightarrow{\alpha_1}\; \langle e_1, \sigma_1, \mathcal{O}_1 \rangle \;\xrightarrow{\alpha_2}\; \dots \;\xrightarrow{\alpha_m}\; \langle e_m, \sigma_m, \mathcal{O}_m \rangle$$
reaches a sink invocation $\alpha_t = \mathsf{sink}_K(v)$ at step $t \in \{1, \dots, m\}$ for any $K \in \{\mathsf{SqlIdent}, \mathsf{SqlParam}, \mathsf{HtmlText}, \mathsf{HtmlAttr}, \mathsf{ShellArg}, \mathsf{FilePath}, \mathsf{HttpUrl}, \mathsf{ZoneA}\}$.
Then:
1. **Zero Raw Untrusted Reachability**: $v$ is never an unvalidated `Untrusted<T>` value ($\mathsf{integ}(v) \neq \mathsf{Untrusted}$).
2. **Mandatory Prior `TaintGate` Mediation**: If $v$ causally depends on any external ingress value $u$, then there exists a strictly earlier step $t' < t$ in the trace where $\alpha_{t'} = \mathsf{verify}_K$ executed `[E-VERIFY-OK]` on a move-consumed `Untrusted` ancestor of $v$, establishing $\mathcal{P}_K(v) = \mathsf{true}$ (including Unicode 16.0.0 NFC/NFKC/UTS #39/Bidi/Stream-Safe/ASCII allowlist invariants).
3. **Zero Cross-Sink Confusion**: A value verified only for sink $K_1 \neq K_2$ (e.g., `Safe<HtmlText>`) cannot reach $\mathsf{sink}_{K_2}$ (e.g., `Safe<SqlIdent>`).

*Proof.*
1. By Doc 93 Theorem T5 (Preservation) lifted to IFC integrity labels, the configuration $\langle e_{t-1}, \sigma_{t-1}, \mathcal{O}_{t-1} \rangle$ immediately preceding step $t$ is well-typed.
2. By Lemma S4.3 (`[IFC-SINK-INTEG]`), the redex $\mathsf{sink}_K(v)$ at step $t$ requires $\mathsf{Verified}(\{K\}) \preceq_I \mathsf{integ}(v)$. Since $\mathsf{Untrusted} \prec_I \mathsf{Verified}(\{K\})$ and $\mathsf{Verified}(\{K_1\}) \not\succeq_I \mathsf{Verified}(\{K_2\})$ for $K_1 \neq K_2$, both (1) and (3) hold immediately.
3. For (2), suppose $v$ causally depends on an external ingress value $u$ (minted at step $t_0 < t$ with $\mathsf{integ}(u) = \mathsf{Untrusted}$). Trace the provenance DAG of $v$ backward from $t$ to $t_0$. At $t_0$, the integrity label is $\mathsf{Untrusted}$; at $t$, the integrity label satisfies $\mathsf{Verified}(\{K\}) \preceq_I \mathsf{integ}(v)$. By Lemma S4.1, no pure operation can increase integrity from $\mathsf{Untrusted}$ to $\mathsf{Verified}(\{K\})$. By Lemma S4.2, the sole operational transition capable of minting $\mathsf{Safe}_K(\cdot)$ with tag $K$ is `[E-VERIFY-OK]` ($\alpha_{t'} = \mathsf{verify}_K$), which consumes its `Untrusted` input linearly and enforces $\mathcal{P}_K(v)$. Hence there must exist $t_0 < t' < t$ with $\alpha_{t'} = \mathsf{verify}_K$ and $\mathcal{P}_K(v) = \mathsf{true}$. $\blacksquare$

---

## 6. Theorem S5: Unified Mode 3 End-to-End Security Composition (S1 × S2 × S3 × S4)

Individual security properties can fail when composed (e.g., a validation error in Theorem S4 leaking a `Secret<T>` in Theorem S1, or a `PersistedCps` yield in Theorem S2 leaking `Secret<T>` in Theorem S3). We prove that all four theorems compose cleanly in Gift v1.0 without cross-property interference.

### 6.1 Pairwise Interaction Analysis

| Pair | Potential Hazard | Gift v1.0 Formal Closure |
| :--- | :--- | :--- |
| **S1 × S4** (`Untrusted<Secret<T>>`) | `verify_K` returning a `TaintErr` containing the offending substring of an untrusted secret (e.g., password validation error) | `TaintErr` is a fixed `ErrorCode` enum (zero payload echo); `[IFC-ERR-TRACE]` (`E-OPS-IFC-SECRET-IN-ERR`) bans secret values in error fields; `verify_K` on `Untrusted<Secret<T>>` returns `Secret<Result<Safe<K, T>, TaintErr>>` whose branch is governed by `E-OPS-IFC-SECRET-BRANCH`. |
| **S2 × S3** (`TenantCap<'t>` + `Secret<T>`) | Tenant $T_1$ storing a `Secret<T>` (e.g., API key) in `PersistedCps` or querying DB by secret | `Secret<T>` is `!Persist` (`E-OPS-IFC-SECRET-PERSIST`) and `!RelPlan` (`E-OPS-IFC-SECRET-QUERY`). Secrets must be sealed via `SealedPii` / KMS envelope (`GFENV1`) before DB/CPS persistence, and comparisons use constant-time `subtle::ct_eq`. |
| **S2 × S4** (Cross-Tenant Taint) | Tenant $T_1$'s `Untrusted<Text>` injecting into RLS SQL predicate to read $T_2$'s rows | Double defense: (a) `TaintGate` enforces `Safe<SqlParam>` (Theorem S4), AND (b) `RelPlan` injects `WHERE tenant_id = $brand` from `TenantCap<'t>` at the query root outside user SQL control (Theorem S2). |
| **S1 × S2** (Cross-Tenant Join) | Joining `TenantData<T1, A>` and `TenantData<T2, B>` | Lattice join $\mathsf{Tenant}(T_1) \sqcup_C \mathsf{Tenant}(T_2) = \mathsf{Secret}$ (Proposition 1.1) prevents the result from flowing to either $T_1$, $T_2$, or $\mathsf{Public}$; additionally, `E-EFF-SHADOWED-TENANT` forbids holding both caps simultaneously without `Audit`-gated `impersonate`. |
| **S3 × `pc_stale`** | Branching on `StaleView<Secret<T>>` | `contains_secret(StaleView<Secret<T>>) = true`, so `E-OPS-IFC-SECRET-BRANCH` bans branching unconditionally (stronger than `pc_stale = 1`). |
| **S4 × Zone A (`core_m0`)** | `Untrusted` input crashing or overflowing Zone A `BoundedStr<N>` | `TaintGate` checks post-NFC `len_bytes <= N` before crossing into Zone A (Theorem S4), preserving Wall 2's 16 KB stack bound and checked arithmetic soundness (Doc 94 / Doc 95). |

**Theorem S5 (Unified Mode 3 End-to-End Security Composition).**
For any closed Gift v1.0 program $e$ well-typed under the unified Mode 3 typing system (Section 1.6) with $\mathsf{Audit} \notin \rho$, **Theorems S1, S2, S3, and S4 hold simultaneously** on every execution trace of $e$.

*Proof.* Every typing rule in Section 1.6 is a conjunction of the premises of S1 (`[IFC-IF]`, `[IFC-ASSIGN]`, `[IFC-SINK-OBS]`, `[IFC-ERR-TRACE]`), S2 (`[IFC-AUTH-SCOPE]`, `[IFC-DB-*]`, `[IFC-PAR-TENANT]`), S3 (the six CT-discipline rules in Section 4.2), and S4 (`[IFC-TAINT-GATE]`, `[IFC-SINK-INTEG]`). Because the operational semantics is identical across all four theorems (with S3's leakage trace $\mathcal{T}_{\text{leak}}$ and S1/S2's observation trace $\mathcal{O}$ being conservative projections of the same single small-step derivation), a single well-typed derivation simultaneously satisfies all hypotheses of Theorems S1, S2, S3, and S4. By Section 6.1, no interaction rule weakens any premise of another theorem. $\blacksquare$

---

## 7. Counterexample Gallery (Necessity of Every Static Restriction)

To confirm that no restriction in Section 1.6 or Section 4.2 is redundant, we exhibit minimal counterexamples showing that relaxing any single rule breaks the corresponding theorem:

| Relaxed Rule | Canonical Code | Minimal Violating Program | Broken Theorem |
| :--- | :--- | :--- | :--- |
| Allow branching on `Secret<Bool>` | `E-OPS-IFC-SECRET-BRANCH` | `if secret_bit { log("A") } else { log("B") }` (or `if secret_bit { loop_100() }`) | Breaks **S1** (public log differs) & **S3** ($\mathsf{br}(\mathsf{true}) \neq \mathsf{br}(\mathsf{false})$) |
| Allow indexing array by `Secret<U8>` | `E-OPS-SEC-SECRET-INDEX` | `let x = sbox[secret_byte]` (AES T-table cache attack) | Breaks **S3** ($\mathsf{rd}(\ell_{\text{sbox}}, b_1) \neq \mathsf{rd}(\ell_{\text{sbox}}, b_2)$) |
| Allow `Secret<T>` in `ErrorTrace` | `E-OPS-IFC-SECRET-IN-ERR` | `Err(AuthFailed).with_field("token", secret_tok)` | Breaks **S1** ($\mathcal{O}_{\text{err},1} \neq \mathcal{O}_{\text{err},2}$) |
| Allow `size_of` on `Secret<Text>` | `E-OPS-IFC-SECRET-SIZE-LEAK` | `log(size_of(secret_pw))` | Breaks **S1** (leaks secret length to public log) |
| Allow `'t` to escape `auth_scope` | `E-EFF-TENANT-BRAND-ESCAPE` | `let leaked = auth_scope(req1) { \|'t, c\| c }; db_read(leaked, ...)` inside `req2` | Breaks **S2** ($T_2$'s scope holds `TenantCap<T1>`) |
| Allow `StaleView` in `if` before `on` | `E-MEM-STATE-STALE-MUTATION` | `let s = order; yield(); if s.balance > 0 { order.debit(100) }` | Breaks **Corollary S1.5** (TOCTOU double-spend across CPS yield) |
| Allow `Copy` on `Untrusted<T>` | `E-TYP-UNTRUSTED-BYPASS` | `let raw = req.body; verify(raw)?; raw_sql(raw)` | Breaks **S4** (unvalidated alias bypasses `TaintGate`) |
| Omit UAX #15 30-mark bound | `E-GATE-COMBINING-FLOOD` | $10^5$ combining marks `U+0301` triggering $O(n^2)$ NFC sort | Breaks **S4** $O(n)$ DoS-freedom of $\mathcal{P}_K$ |

---

## 8. Diagnostic-to-Proof Traceability Matrix & Mechanization Blueprint

### 8.1 Canonical Doc 98 Diagnostic Code Traceability

| Canonical Diagnostic Code (Doc 98) | Enforced Formal Rule / Premise | Theorem Guarded |
| :--- | :--- | :--- |
| `E-OPS-IFC-SECRET-BRANCH` | `[IFC-IF]` / `[IFC-MATCH]`: $\mathsf{conf}(\tau_{\text{cond}}) \neq \mathsf{Secret}$ | **S1, S3** |
| `E-OPS-IFC-SECRET-LEAK` | `[IFC-SINK-OBS]`: $\mathsf{ObsSafe}(\tau) \land \mathsf{conf}(\tau) \sqsubseteq_C L$ | **S1** |
| `E-OPS-IFC-SECRET-IN-ERR` | `[IFC-ERR-TRACE]`: $\mathsf{ObsSafe}(\tau)$ on error fields | **S1** |
| `E-OPS-IFC-SECRET-CODEC` | `Codec` derivation requires $\neg\mathsf{contains\_secret}(\tau)$ | **S1, S2** |
| `E-OPS-IFC-SECRET-PERSIST` | `PersistedCps` capture requires $\mathsf{PersistSafe}(\tau)$ | **S1, S2, S3** |
| `E-OPS-IFC-SECRET-QUERY` | `RelPlan` keys/filters require $\neg\mathsf{contains\_secret}(\tau)$ | **S1, S2, S3** |
| `E-OPS-IFC-SECRET-SIZE-LEAK` | `size_of`/`layout_of` banned when $\mathsf{contains\_secret}(\tau)$ | **S1, S3** |
| `E-OPS-DBG-SECRET-READ-DENIED` | Debugger `evaluate` cannot project `Secret<T>` / `SealedPii` | **S1, S3** |
| `E-OPS-SEC-SECRET-ACCESS` | Update-path projection through `Secret<T>` banned | **S1, S3** |
| `E-OPS-SEC-SECRET-INDEX` | Array/slice/map index requires $\mathsf{conf}(\tau_{\text{idx}}) \neq \mathsf{Secret}$ | **S3** |
| `E-OPS-SEC-VAR-TIME-OP` | `div`/`rem`/var-shift banned on `Secret<T>` | **S3** |
| `E-TYP-DRV-SECRET-EQ` | Structural `Eq`/`Ord` derivation banned on `Secret<T>` | **S3** |
| `E-EFF-TENANT-BRAND-ESCAPE` | `[IFC-AUTH-SCOPE]`: $'t \notin \mathrm{ftv}(\tau, \varepsilon, \rho, \Gamma, \Sigma)$ | **S2** |
| `E-EFF-SHADOWED-TENANT` | `[IFC-AUTH-SCOPE]`: $\Phi.\text{brands} = \emptyset$ | **S2** |
| `E-EFF-TENANT-BRAND-MISMATCH` | `[S-CAP-INV]`: invariant `TenantCap<'t>` brand match | **S2** |
| `E-TYP-UNTRUSTED-BYPASS` | `[IFC-SINK-INTEG]`: $\mathsf{Verified}(\{K\}) \preceq_I \mathsf{integ}(\tau)$ | **S4** |
| `E-MEM-STATE-STALE-ACROSS-YIELD` | Persistent $D\langle S \rangle$ decays to `StaleView` across yield | **S1.5, S2** |
| `E-MEM-STATE-STALE-MUTATION` | `[IFC-STATE-MUT]`: $\mathit{pc}_{\text{stale}} = 0$ | **S1.5** |
| `E-EFF-ZONE-A-VIOLATION` | Bans `Audit`/`declassify`/Zone B-C effects in `core_m0` | **S1, S4** |

### 8.2 Rocq (Coq) / Lean 4 Mechanization Blueprint (Doc 83 Alignment)

To mechanize Theorems S1–S5 in Rocq/Lean 4 as an extension of Doc 83's mechanization blueprint:

1. **`SecLattice.v` (~180 LOC)**: Inductive `Conf := Public | Tenant (t : nat) | Secret`, `Integ := Untrusted | Verified (K : SinkSet)`, `pc_stale : bool`; proved `CompleteLattice Conf` (Proposition 1.1) and `FlowOrder` (`le_flow`).
2. **`LabeledSem.v` (~420 LOC)**: Instrumented small-step relation `step_ifc` (with ghost brackets `bracket c s e`) and `step_leak` (emitting `list LeakEvent`), plus `low_equiv L` and `ct_equiv` as inductive relations; mechanized Lemma 1.1 and Lemma 1.2.
3. **`TINI.v` (~550 LOC)**: Mechanization of `confinement` (Lemma S1.1), `lockstep_sim` (Lemma S1.3), and `theorem_S1_tini` by strong induction on `n1 + n2` (`lia`), plus `corollary_S1_audit` and `corollary_S1_stale`.
4. **`TenantIsolation.v` (~380 LOC)**: Imports Doc 93's `cap_unforgeable` (Lemma S2.1), proves `rls_partition_write` (Part 1) and instantiates `theorem_S1_tini` at `L := Tenant t1` (Part 2) for `theorem_S2_tenant_isolation`.
5. **`ConstantTime.v` (~410 LOC)**: Proves `ct_strong_bisim` (Lemmas S3.1–S3.3), `theorem_S3_ct_leakage_freedom` (trace equality + `n1 = n2`), and `zeroize_dead_mem_eq`.
6. **`TaintIntegrity.v` (~320 LOC)**: Models affine `Untrusted` consumption via MVS-2A linear context splitting (`Gamma1 * Gamma2`), proves `taint_absorbing` (Lemma S4.1), `safe_origin` (Lemma S4.2), and `theorem_S4_taint_integrity` by trace induction, followed by `theorem_S5_composition`.

---

*End of Document 100 — `100_FORMAL_SECURITY_IFC_TINI_AND_CONSTANT_TIME_PROOF.md` (Milestone 42, Track 11).*
