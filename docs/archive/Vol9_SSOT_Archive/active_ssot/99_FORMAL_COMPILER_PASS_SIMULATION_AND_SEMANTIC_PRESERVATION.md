# 99. Formal Compiler Pass Simulation Diagrams & Semantic Preservation Proofs (Gift v1.0 — CompCert / CakeML-Grade End-to-End Metatheory)

> **Document ID:** `99_FORMAL_COMPILER_PASS_SIMULATION_AND_SEMANTIC_PRESERVATION.md`  
> **Milestone:** Milestone 42 — Deepest Class A Formalization, Track 10 (Pure Design & Formal Mathematics Only — Zero Rust Implementation)  
> **Status:** `ACTIVE-SSOT` — Frozen v1.0 Class A Irreversible Formal Specification (`edition = "2026"`)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Normative Upstream Anchors:**  
> - `91_FORMAL_CORE_LAMBDA_GIFT_SMALL_STEP_SEMANTICS.md` (Core $\lambda_{\text{Gift}}$ small-step operational semantics, unique decomposition, 4-Way Outcome lattice)  
> - `92_FORMAL_CORE_LAMBDA_GIFT_TYPING_AND_EFFECT_JUDGMENTS.md` (Unified typing, ACI error-row, effect-row, MVS-2A ownership & decidability boundary)  
> - `93_FORMAL_SOUNDNESS_PROOFS_PROGRESS_PRESERVATION_EFFECTS.md` (Wright-Felleisen Progress & Preservation, Zone A totality, zero-UB ground truth)  
> - `94_FORMAL_MVS2A_OWNERSHIP_STACK_BOUND_AND_PERCEUS_PROOF.md` (Theorems `M1`–`M5`: MVS-2A invariants `I1`–`I4`, Perceus `CowArc` equivalence, Polonius-free `Mini-Rust-NLL`)  
> - `95_FORMAL_WALL2_TCB_SOUNDNESS_AND_GFC1_PROOF_KERNEL.md` (Wall 2 `M0-ANF` pure-DAG semantics & `GFC1 v2` soundness)  
> - `96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md` (Theorems `D1`–`D4`: `PersistedCps` weak bisimulation, `GSP2` ledger, Recovery Algebra `R1`–`R8`, `E2` Outbox)  
> - `97_FORMAL_GRAMMAR_LL2_FIRST2_FOLLOW2_AND_LEXER_ASI_PROOF.md` (169-production LL(2) grammar, unambiguous surface AST)  
> - `ADR_PART13_M42_DEEPEST_CLASS_A_FORMAL_PROOFS_122_ADRS.md` (`ADR-113`–`ADR-122`, Theorems `T01`–`T32`)  
> **Surface & TCB Cost:** `+0` global keywords (`30`), `+0` `@` tokens (`0`), `+0` EBNF productions (`169`), `+0` LOC Wall 2 `{syn, sha2}` TCB.

---

## 0. Purpose, Pipeline Architecture & Master Theorem Index

A language specification whose source calculus is sound (`Docs 91–93`) yet whose lowering passes silently permute evaluation order, drop cleanup frames across suspension points, introduce aliasing UB during borrow insertion, diverge between bytecode and native backends, or trap mid-step on fuel exhaustion is **not formally sound end-to-end**. Following the methodology of **CompCert** (Leroy, *JACM* 2009) and **CakeML** (Kumar et al., *POPL* 2014 / Tan et al., *JFP* 2019), this specification establishes **mechanization-ready Simulation Diagrams and Semantic Preservation Proofs** across Gift v1.0's complete 5-tier compilation pipeline:

```text
                       Surface Gift v1.0 (169-prod LL(2) AST)
                                        │
                            Pass A1 (P1 Desugaring)
                                        ▼
                                    L0-HIR
                                        │
                         Pass A2 (P1.5–P2 Elaboration)
                                        ▼
                                    L1-CIR
                    ┌───────────────────┼───────────────────┐
                    │                   │                   │
       Pass B (MVS-2A + Perceus)   Pass C (Zone B)     Pass D (Bytecode)
                    │                   │                   │
                    ▼                   ▼                   ▼
                L1-MemIR          PersistedCps         GFVM1 Bytecode
                    │             (GSP2 Machine)      (16B Typed ISA)
                    │                   │                   │
       Pass E (Hardened Rust-0)         │                   │
                    │                   │                   │
                    ▼                   ▼                   ▼
            Rust-0 (Path A)     Durable Execution     gift-vm (Path C)
           (CoreErr + abort)    (Crash-Transparent)   (DDC Oracle)
                    │                                       │
                    └─────────────── Theorem S7 ────────────┘
                        Bit-Identical Observable Traces
                     (Path C DDC Miscompilation Detector)
```

### 0.1 Master Theorem & Simulation Relation Catalog

| Theorem | Pipeline Span | Simulation Class | Well-Founded Measure | Key Preserved Property | Mechanization Target |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **S0** | Any $\mathcal{L}_1 \to \mathcal{L}_2$ | Forward $\implies$ Backward | $(M, \prec)$ arbitrary | Receptiveness + Determinacy $\implies$ Trace Inclusion & Equality | Lean 4 (`Sim/CompCertBase.lean`) |
| **S1** | `Surface -> L0-HIR -> L1-CIR` (Pass A) | Bounded-Stuttering Forward ($\preceq_{\text{star}}$) | $\mu_A \in \mathbb{N}$ (AST size) | Total desugaring of `?`, `|>`, `..`, `is`, `for -> BoundedFold`, HOF rows | Lean 4 (`Sim/PassA_Desugar.lean`) |
| **S2** | `L1-CIR -> L1-MemIR` (Pass B) | Lock-Step / Stuttering Forward ($\preceq_{\text{star}}$) | $\mu_B \in \mathbb{N}$ (borrow/RC steps) | MVS-2A borrow insertion ($\mathcal{T}_a$–$\mathcal{T}_e$) & Perceus `CowArc` reuse (`RCInv`) | Iris/Rocq (`Sim/PassB_MemIR.v`) |
| **S3** | `L1-CIR -> PersistedCps` (Pass C) | Weak Bisimulation ($\approx_C$) | $\mu_C \in \mathbb{N}^2$ (frame depth, PC) | Continuation-splitting equivalence, `GSP2` crash transparency, LIFO `defer`/`compensate` | Iris/Rocq (`Sim/PassC_CPS.v`) |
| **S4** | `L1-CIR -> GFVM1` (Pass D) | Lock-Step / Stuttering Forward ($\preceq_{\text{plus}}$) | $\mu_D \in \mathbb{N}$ (CFG/ANF steps) | Exact 16B `GFVM1` ISA simulation, `gift-core-axioms` kernel parity, `WCF_upper` monotonicity | Lean 4 (`Sim/PassD_GFVM1.lean`) |
| **S5** | `L1-MemIR -> Rust-0` (Pass E) | Stripped-Trace Forward ($\preceq_{\pi_{\text{strip}}}$) | $\mu_E \in \mathbb{N}$ (lowering steps) | Trace preservation under hardened release stripping (`CoreErr(u16, SpanId)` + `panic = "abort"`) | Lean 4 (`Sim/PassE_Rust0.lean`) |
| **S6** | `Surface -> Rust-0` (Path A) | Backward Simulation ($\preceq_{\text{bwd}}$) | $(\mu_A, \mu_B, \mu_E)_{\text{lex}}$ | End-to-end native semantic preservation (no UB, exact trace preservation up to $\pi_{\text{strip}}$) | Lean 4 (`Sim/EndToEnd_PathA.lean`) |
| **S7** | `GFVM1` $\equiv$ `Rust-0` (Path C DDC) | Trace Equality ($\mathcal{T}_C = \mathcal{T}_A$) | Composition of S1–S5 | Bit-exact `GFCBOR1` & `BLAKE3` trace equivalence for all deterministic programs (DDC Oracle) | Lean 4 (`Sim/DDC_Oracle.lean`) |

---

## 1. Observable Event-Trace Model & Deterministic Backward-Simulation Framework

### 1.1 Canonical Observable Event Alphabet $\Sigma_{\text{obs}}$

Every IR tier in Gift v1.0 is formalized as a **Labeled Transition System (LTS)** over a single shared observable event alphabet $\Sigma_{\text{obs}}$ plus a distinguished silent transition label $\tau \notin \Sigma_{\text{obs}}$.

#### Definition 1.1 (Observable Event Alphabet $\Sigma_{\text{obs}}$)
Let $\mathsf{Val}_{\text{cbor}}$ be the set of canonical RFC 8949 / `GFCBOR1` deterministic byte encodings of Gift values (`Doc 86`), $\mathsf{OpId}$ the canonical fully qualified effect operation identifier, $\mathsf{SymId}$ a Zone C FFI symbol identifier, $\mathsf{Hash}_{256} = \{0,1\}^{256}$ domain-separated `BLAKE3` digests, $\mathsf{IdemKey}$ idempotency keys, $\mathsf{SpanId} \in \mathbb{U}_{32}$, and $\mathsf{ErrCode} \in \mathbb{U}_{16}$. The observable event alphabet is the disjoint union:

$$\begin{aligned}
\Sigma_{\text{obs}} \;::=\;&\;\; \mathsf{ExtEff}(\mathsf{OpId},\; \vec{v}_{\text{cbor}},\; r_{\text{cbor}}) && \text{(external algebraic effect call \& host return)} \\
\mid\;&\;\; \mathsf{FfiCall}(\mathsf{SymId},\; \vec{v}_{\text{abi}},\; r_{\text{abi}}) && \text{(Zone C foreign call across FFI firewall)} \\
\mid\;&\;\; \mathsf{Zeroize}(\mathsf{Tag}_{\text{sec}},\; n_{\text{bytes}}) && \text{(}\mathsf{Secret}\langle T\rangle\text{ volatile barrier observation)} \\
\mid\;&\;\; \mathsf{Gsp2Commit}(\mathsf{WfId},\; \ell_{\text{bb}},\; f_{\text{fence}},\; h_{\text{snap}}) && \text{(MAC-authenticated } \texttt{GSP2} \text{ durable snapshot commit)} \\
\mid\;&\;\; \mathsf{OutboxWrite}(\kappa_{\text{id}},\; \mathsf{tier},\; p_{\text{cbor}},\; \mathsf{st}_{\text{out}}) && \text{(transactional } \texttt{E2} \text{ Outbox enqueue / state transition)} \\
\mid\;&\;\; \mathsf{Exit}(\Omega_{\text{term}}) && \text{(terminal exit code / final 4-way outcome)} \\
\mid\;&\;\; \mathsf{Halt}(h_{\text{code}},\; \mathsf{span}) && \text{(unrecoverable halt / abort event)}
\end{aligned}$$

where:
- $\Omega_{\text{term}} \in \{ \mathsf{Ok}(v_{\text{cbor}}),\; \mathsf{Fail}(\mathsf{code}, \mathsf{span}, v_{\text{cbor}}),\; \mathsf{Cancel}(\mathsf{tid}, r) \}$ encodes the non-halting terminal outcomes of the 4-way outcome lattice (`Doc 91 §1.1`).
- $\mathsf{Halt}(h_{\text{code}}, \mathsf{span})$ corresponds to the top absorbing element $\top_{\mathcal{O}} = \mathsf{Halt}(h)$ with canonical 16-bit code $h_{\text{code}} \in \mathbb{U}_{16}$ (`CoreErr(u16, SpanId)`) and source span identifier $\mathsf{span} \in \mathsf{SpanId}$.
- **Zone A Zero-Halt Law (`Doc 93`):** For every well-typed Zone A (`core_m0`) computation, $\mathsf{Halt}(\cdot, \cdot)$, $\mathsf{FfiCall}(\cdot)$, $\mathsf{Gsp2Commit}(\cdot)$, and $\mathsf{OutboxWrite}(\cdot)$ never occur on any reachable trace.

#### Definition 1.2 (Finite and Infinite Observable Traces)
- A **finite trace** $t \in \Sigma_{\text{obs}}^*$ is a finite sequence $\alpha_1 \cdot \alpha_2 \cdots \alpha_n$ (with $\epsilon$ the empty trace).
- An **infinite trace** $T \in \Sigma_{\text{obs}}^\omega$ is a coinductive infinite stream $\alpha_1 \cdot \alpha_2 \cdot \alpha_3 \cdots$.
- We denote concatenation by $t_1 \cdot t_2$ (and $t \cdot T$ for finite prefix followed by infinite suffix).
- **Trace Digest Homomorphism (`Path C DDC`):** For any finite trace $t = \alpha_1 \cdots \alpha_n$, its canonical cryptographic trace digest is defined inductively by:
  $$\mathsf{Digest}(\epsilon) = \mathsf{BLAKE3}(\texttt{"GIFT:VM:TRACE:V1\textbackslash 0"}), \qquad \mathsf{Digest}(t \cdot \alpha) = \mathsf{BLAKE3}(\texttt{"GIFT:VM:TRACE:V1\textbackslash 0"} \,\|\, \mathsf{Digest}(t) \,\|\, \mathsf{enc}_{\text{cbor}}(\alpha)).$$

---

### 1.2 Abstract Semantics as Labeled Transition Systems & Program Behaviors

#### Definition 1.3 (Small-Step LTS)
Each IR tier $k \in \{\mathsf{Surf}, \mathsf{HIR}, \mathsf{CIR}, \mathsf{MemIR}, \mathsf{CPS}, \mathsf{GFVM1}, \mathsf{Rust0}\}$ induces for every closed program $P$ a Labeled Transition System:
$$\mathcal{L}_k(P) \;=\; \big(\, S_k,\;\; \Sigma_{\text{obs}} \uplus \{\tau\},\;\; \xrightarrow{\lambda}_k,\;\; I_k(P),\;\; F_k \,\big)$$
where $S_k$ is the configuration space, $I_k(P) \subseteq S_k$ is the set of initial states, $F_k : S_k \rightharpoonup \Omega_{\text{term}} \uplus \mathsf{Halt}$ is the partial final-state predicate (disjoint from active stepping states: $F_k(s)$ defined $\implies \neg\exists \lambda, s'.\; s \xrightarrow{\lambda}_k s'$), and $\xrightarrow{\lambda}_k \subseteq S_k \times (\Sigma_{\text{obs}} \uplus \{\tau\}) \times S_k$ is the single-step relation.

Define the **trace-accumulating multi-step relations**:
- **Zero-or-more steps** $s \xrightarrow{t}_k^* s'$: inductively $s \xrightarrow{\epsilon}_k^* s$; if $s \xrightarrow{\tau}_k s_1 \xrightarrow{t}_k^* s'$ then $s \xrightarrow{t}_k^* s'$; if $s \xrightarrow{\alpha}_k s_1 \xrightarrow{t}_k^* s'$ ($\alpha \in \Sigma_{\text{obs}}$) then $s \xrightarrow{\alpha \cdot t}_k^* s'$.
- **One-or-more steps** $s \xrightarrow{t}_k^+ s'$: at least one single step $\xrightarrow{\lambda}_k$.
- **Silent divergence** $s \xrightarrow{\tau}_k^\infty$: coinductively, $\exists s'.\; s \xrightarrow{\tau}_k s' \land s' \xrightarrow{\tau}_k^\infty$.
- **Reactive infinite trace** $s \xrightarrow{T}_k^\infty$: coinductively, $\exists t \neq \epsilon, s', T'.\; T = t \cdot T' \land s \xrightarrow{t}_k^+ s' \land s' \xrightarrow{T'}_k^\infty$.

#### Definition 1.4 (Complete Program Behavior Domain $\mathcal{B}$)
Following CompCert (`Smallstep.program_behavior`), the observable behavior of an LTS $\mathcal{L}$ from $s_0 \in I$ is one of four disjoint constructors:
$$\begin{aligned}
\mathsf{Beh}(\mathcal{L}) \;=\;&\; \{\, \mathsf{Terminates}(t, \omega) \mid \exists s_0 \in I, s_f.\; s_0 \xrightarrow{t}^* s_f \land F(s_f) = \omega \,\} \\
\cup&\; \{\, \mathsf{Diverges}(t) \mid \exists s_0 \in I, s'.\; s_0 \xrightarrow{t}^* s' \land s' \xrightarrow{\tau}^\infty \,\} \\
\cup&\; \{\, \mathsf{Reacts}(T) \mid \exists s_0 \in I.\; s_0 \xrightarrow{T}^\infty \,\} \\
\cup&\; \{\, \mathsf{GoesWrong}(t) \mid \exists s_0 \in I, s'.\; s_0 \xrightarrow{t}^* s' \land s' \notin \mathrm{dom}(F) \land \neg\exists \lambda, s''.\; s' \xrightarrow{\lambda} s'' \,\}.
\end{aligned}$$

**Lemma 1.1 (Source Safety — Zero `GoesWrong` for Well-Typed Gift Programs).**  
For every closed program $P$ accepted by `gift-check` (`Doc 92`), by Wright-Felleisen Progress & Preservation (`Doc 93`, Theorems `T01`–`T02`), $\forall t \in \Sigma_{\text{obs}}^*.\; \mathsf{GoesWrong}(t) \notin \mathsf{Beh}(\mathcal{L}_{\text{Surf}}(P))$.

---

### 1.3 Forward Simulation, Receptiveness, Determinacy & Backward Simulation

#### Definition 1.5 (CompCert Stuttering Forward Simulation $\mathcal{L}_1 \preceq_{\text{fwd}} \mathcal{L}_2$)
A **forward simulation** from source LTS $\mathcal{L}_1$ to target LTS $\mathcal{L}_2$ consists of:
1. A well-founded strict partial order $(M, \prec)$ (no infinite descending chains $m_0 \succ m_1 \succ m_2 \succ \cdots$), and
2. A simulation relation $\sim \;\subseteq\; M \times S_1 \times S_2$ (written $s_1 \sim_m s_2$),

satisfying three axioms:
- **(F-Init)** $\forall s_1 \in I_1.\; \exists m \in M, s_2 \in I_2.\; s_1 \sim_m s_2$.
- **(F-Final)** $\forall m, s_1, s_2, \omega.\; s_1 \sim_m s_2 \land F_1(s_1) = \omega \implies \exists s_2'.\; s_2 \xrightarrow{\epsilon}_2^* s_2' \land F_2(s_2') = \omega$.
- **(F-Step — Lock-Step / Plus-Step / Well-Founded Stuttering):**  
  For all $m, s_1, s_2, \lambda, s_1'$, if $s_1 \sim_m s_2$ and $s_1 \xrightarrow{\lambda}_1 s_1'$, then $\exists m' \in M, s_2' \in S_2$ such that $s_1' \sim_{m'} s_2'$ and either:
  1. **(Progress)** $s_2 \xrightarrow{[\lambda]}_2^+ s_2'$ (where $[\tau] = \epsilon$ and $[\alpha] = \alpha$ for $\alpha \in \Sigma_{\text{obs}}$), **OR**
  2. **(Well-Founded Stutter)** $\lambda = \tau \;\land\; s_2' = s_2 \;\land\; m' \prec m$.

```text
          s1 ─────── λ ───────▶ s1'
          │                     │
         ~_m                   ~_m'        Either: s2 ══[λ]══▶+ s2'  (≥ 1 target steps)
          │                     │          Or:     λ = τ, s2' = s2, and m' ≺ m
          ▼                     ▼
          s2 ═══ [λ] (+ or =) ═▶ s2'
```

*(Note: A **lock-step** simulation is the special case where every step takes exactly 1 target step; a **plus-step** simulation omits clause (2). Both are strictly stronger instances of Definition 1.5.)*

#### Definition 1.6 (Backward Simulation $\mathcal{L}_2 \preceq_{\text{bwd}} \mathcal{L}_1$)
A **backward simulation** from $\mathcal{L}_1$ to $\mathcal{L}_2$ consists of a well-founded order $(M, \prec)$ and relation $\approx \subseteq M \times S_1 \times S_2$ such that:
- **(B-Init)** $\forall s_2 \in I_2.\; \exists m, s_1 \in I_1.\; s_1 \approx_m s_2$ (when $I_1 \neq \emptyset$).
- **(B-Progress)** If $s_1 \approx_m s_2$ and $s_1$ is safe (cannot go wrong), then either $F_1(s_1)$ is defined and $s_2 \xrightarrow{\epsilon}_2^* s_2'$ with $F_2(s_2') = F_1(s_1)$, or $\exists \lambda, s_2'.\; s_2 \xrightarrow{\lambda}_2 s_2'$.
- **(B-Final)** If $s_1 \approx_m s_2$ and $F_2(s_2) = \omega$, then $\exists s_1'.\; s_1 \xrightarrow{\epsilon}_1^* s_1' \land F_1(s_1') = \omega$.
- **(B-Step)** If $s_1 \approx_m s_2$, $s_1$ is safe, and $s_2 \xrightarrow{\lambda}_2 s_2'$, then $\exists m', s_1'$ such that $s_1' \approx_{m'} s_2'$ and either $s_1 \xrightarrow{[\lambda]}_1^+ s_1'$ or ($\lambda = \tau \land s_1' = s_1 \land m' \prec m$).

#### Definition 1.7 (Source Receptiveness & Target Determinacy)
Let $\alpha_1 \simeq_{\text{call}} \alpha_2$ denote that two observable events issue the identical outgoing request (same $\mathsf{OpId}/\mathsf{SymId}$ and outgoing arguments $\vec{v}$), differing at most in the host's return value $r$.
1. **Receptiveness ($\mathsf{Receptive}(\mathcal{L}_1)$):** Whenever $s_1 \xrightarrow{\alpha_1}_1 s_1'$ and $\alpha_1 \simeq_{\text{call}} \alpha_2$, there exists $s_1''$ such that $s_1 \xrightarrow{\alpha_2}_1 s_1''$. *(Every Gift IR is receptive: `ExtEff` and `FfiCall` bind any well-typed host return value $r$ matching the operation's return signature.)*
2. **Determinacy ($\mathsf{Determinate}(\mathcal{L}_2)$):**
   - **(D-Init)** $|I_2| \le 1$ (unique initial state).
   - **(D-Step)** If $s_2 \xrightarrow{\lambda_1}_2 s_2'$ and $s_2 \xrightarrow{\lambda_2}_2 s_2''$, then: (i) $\lambda_1 = \tau \iff \lambda_2 = \tau$; (ii) if $\lambda_1, \lambda_2 \in \Sigma_{\text{obs}}$, then $\lambda_1 \simeq_{\text{call}} \lambda_2$; and (iii) if $\lambda_1 = \lambda_2$, then $s_2' = s_2''$.
   - **(D-Final)** $F_2$ is a partial function disjoint from stepping states.

#### Theorem S0 (CompCert Forward-to-Backward Simulation & Behavior Preservation)
Let $\mathcal{L}_1, \mathcal{L}_2$ be LTSs such that $\mathcal{L}_1$ is safe ($\mathsf{GoesWrong} \notin \mathsf{Beh}(\mathcal{L}_1)$), $\mathsf{Receptive}(\mathcal{L}_1)$, $\mathsf{Determinate}(\mathcal{L}_2)$, and $\mathcal{L}_1 \preceq_{\text{fwd}} \mathcal{L}_2$. Then:
1. **(Backward Simulation)** $\mathcal{L}_2 \preceq_{\text{bwd}} \mathcal{L}_1$.
2. **(Behavior Refinement)** $\mathsf{Beh}(\mathcal{L}_2) \subseteq \mathsf{Beh}(\mathcal{L}_1)$.
3. **(Exact Trace Equality for Deterministic Programs)** If additionally $\mathsf{Determinate}(\mathcal{L}_1)$ and the host environment oracle $\mathcal{O}_{\text{env}}$ is functional (deterministic return $r = \mathcal{O}_{\text{env}}(\mathsf{op}, \vec{v})$), then $\mathsf{Beh}(\mathcal{L}_1) = \mathsf{Beh}(\mathcal{L}_2) = \{B^*\}$ (a unique identical trace $B^*$).

**Proof.**
1. *Forward-to-Backward Construction:* Define the backward simulation relation $\approx \subseteq \mathbb{N} \times S_1 \times S_2$ by:
   $$s_1 \approx_n s_2 \;\iff\; \exists m \in M, s_1^*, s_2^*.\; s_1 \xrightarrow{\epsilon}_1^* s_1^* \;\land\; s_1^* \sim_m s_2^* \;\land\; s_2 \xrightarrow{\epsilon}_2^n s_2^*$$
   with well-founded order $(\mathbb{N}, <)$.
   - *(B-Init):* Since $I_1 \neq \emptyset$, pick $s_1 \in I_1$. By `(F-Init)`, $\exists m, s_2^* \in I_2$ with $s_1 \sim_m s_2^*$. By `(D-Init)`, the unique $s_2 \in I_2$ equals $s_2^*$, so $s_1 \approx_0 s_2$.
   - *(B-Step):* Suppose $s_1 \approx_n s_2$ (via $s_1 \xrightarrow{\epsilon}_1^* s_1^* \sim_m s_2^*$ and $s_2 \xrightarrow{\epsilon}_2^n s_2^*$) and $s_2 \xrightarrow{\lambda}_2 s_2'$.
     - *Case $n > 0$:* Then $s_2 \xrightarrow{\tau}_2 s_2'' \xrightarrow{\epsilon}_2^{n-1} s_2^*$. By `(D-Step)`, $\lambda = \tau$ and $s_2' = s_2''$. Thus $s_1 \approx_{n-1} s_2'$ with $n-1 < n$ (well-founded stutter).
     - *Case $n = 0$:* Then $s_2 = s_2^*$ and $s_1^* \sim_m s_2$. Because $s_1$ is safe and $s_2$ can step (so $F_2(s_2)$ is undefined, and hence $F_1(s_1^*)$ is undefined by `(F-Final)` and `(D-Final)`), $s_1^*$ must take a step $s_1^* \xrightarrow{\lambda_1}_1 s_1^{**}$. By well-founded induction on $m \in M$:
       - If `(F-Step)` yields stutter ($\lambda_1 = \tau$, $s_1^{**} \sim_{m'} s_2$, $m' \prec m$), apply the IH to $(s_1^{**}, m')$ prepending $s_1^* \xrightarrow{\tau}_1 s_1^{**}$ to the silent prefix.
       - If `(F-Step)` yields progress $s_2 \xrightarrow{[\lambda_1]}_2^+ s_2^{**}$ with $s_1^{**} \sim_{m'} s_2^{**}$:
         - If $\lambda_1 = \tau$, the first step of $s_2 \xrightarrow{\epsilon}_2^+ s_2^{**}$ is $s_2 \xrightarrow{\tau}_2 s_2^{\dagger} \xrightarrow{\epsilon}_2^k s_2^{**}$. By `(D-Step)`, $\lambda = \tau$ and $s_2' = s_2^{\dagger}$, giving $s_1 \xrightarrow{\epsilon}_1^+ s_1^{**}$ and $s_1^{**} \approx_k s_2'$.
         - If $\lambda_1 \in \Sigma_{\text{obs}}$, decompose $s_2 \xrightarrow{\lambda_1}_2^+ s_2^{**}$ as $s_2 \xrightarrow{\epsilon}_2^j s_2^{\dagger} \xrightarrow{\lambda_1}_2 s_2^{\ddagger} \xrightarrow{\epsilon}_2^k s_2^{**}$ with $j, k \in \mathbb{N}$. If $j > 0$, then $s_2 \xrightarrow{\tau}_2 s_2^{(1)} \xrightarrow{\epsilon}_2^{j-1} s_2^{\dagger}$; by `(D-Step)`, $\lambda = \tau$ and $s_2' = s_2^{(1)}$, and indexing the backward relation by the finite silent-step distance $j$ to $s_2^{\dagger}$ (following CompCert's `bsim_match_states` construction over silent-prefix pairs) yields a well-founded stutter with strictly smaller index $j - 1 < j$. If $j = 0$, then `(D-Step)` yields $\lambda \simeq_{\text{call}} \lambda_1$. By `Receptive(L1)`, $\exists s_1^{\#}$ such that $s_1^* \xrightarrow{\lambda}_1 s_1^{\#}$. Applying `(F-Step)` to $s_1^* \xrightarrow{\lambda}_1 s_1^{\#}$ yields $s_2 \xrightarrow{\lambda}_2 s_2^{\bullet} \xrightarrow{\epsilon}_2^{k'} s_2^{\#}$ with $s_1^{\#} \sim_{m''} s_2^{\#}$, and `(D-Step)` forces $s_2' = s_2^{\bullet}$, establishing $s_1 \xrightarrow{\lambda}_1^+ s_1^{\#}$ and $s_1^{\#} \approx_{k'} s_2'$.
   - *(B-Final) & (B-Progress):* Follow symmetrically by well-founded induction on $m$ using `(F-Final)` and `(D-Final)`.
2. *Behavior Refinement:* Immediate by coinduction on $\mathsf{Terminates}$, $\mathsf{Diverges}$, and $\mathsf{Reacts}$ using `(B-Init)`, `(B-Step)`, `(B-Final)`, and well-foundedness of $(\mathbb{N}, <)$ (which rules out infinite stuttering in $\mathcal{L}_2$ matching zero steps in $\mathcal{L}_1$).
3. *Exact Trace Equality:* Under functional $\mathcal{O}_{\text{env}}$, both $\mathcal{L}_1$ and $\mathcal{L}_2$ are strictly deterministic (every state has at most one successor), hence $|\mathsf{Beh}(\mathcal{L}_1)| = |\mathsf{Beh}(\mathcal{L}_2)| = 1$. Since $\emptyset \neq \mathsf{Beh}(\mathcal{L}_2) \subseteq \mathsf{Beh}(\mathcal{L}_1)$, we conclude $\mathsf{Beh}(\mathcal{L}_1) = \mathsf{Beh}(\mathcal{L}_2)$. $\blacksquare$

---

## 2. Pass-by-Pass Simulation Invariants & Formal Proofs

### 2.1 Pass A: Total Desugaring Preservation (`Surface -> L0-HIR -> L1-CIR`)

Pass A compiles the unambiguous 169-production LL(2) Surface AST (`Doc 97`) through `L0-HIR` (`P1` structural desugaring) into `L1-CIR` (`P1.5–P2` typed, row-elaborated, Maranget-compiled core IR). Denote the composite translation by $\llbracket \cdot \rrbracket_A : \mathsf{Surface} \to \mathsf{L1\text{-}CIR}$.

#### 2.1.1 Formal Desugaring Translation Rules $\llbracket \cdot \rrbracket_A$

All six surface constructs lower totally (zero partial/failing rewrites on well-typed terms) while preserving **strict left-to-right CBV evaluation order (`ADR-093`)** and **reverse-LIFO cleanup**:

1. **Unified Propagation `?` (`Ok`/`Err` and `Some`/`None`):**
   $$\llbracket e\mathsf{?} \rrbracket_A \;=\; \mathsf{match}\; \llbracket e \rrbracket_A \;\{ \mathsf{Ok}(x) \Rightarrow x \;\mid\; \mathsf{Err}(err) \Rightarrow \mathsf{return}\; \mathsf{Fail}(\mathsf{inj}_{\varepsilon}(err)) \}$$
   $$\llbracket e\mathsf{?} \rrbracket_A \;=\; \mathsf{match}\; \llbracket e \rrbracket_A \;\{ \mathsf{Some}(x) \Rightarrow x \;\mid\; \mathsf{None} \Rightarrow \mathsf{return}\; \mathsf{None} \}$$
   where $\mathsf{inj}_{\varepsilon}$ is the canonical ACI error-row injection determined by `P1.5`, and $\mathsf{return}$ triggers all enclosing `scope(\bullet, \vec{d}_{\text{LIFO}})` frames up to the enclosing function boundary.

2. **Pipeline Operator `|>`:**
   $$\llbracket e_0 \mathbin{|\!>} f(a_1, \dots, a_n) \rrbracket_A \;=\; \mathsf{let}\; t_0 = \llbracket e_0 \rrbracket_A;\; \llbracket f \rrbracket_A(t_0, \llbracket a_1 \rrbracket_A, \dots, \llbracket a_n \rrbracket_A) \qquad (t_0 \text{ fresh})$$
   Evaluating $e_0$ into a fresh SSA binder $t_0$ **before** $a_1, \dots, a_n$ enforces strict L-to-R ordering and prevents double-evaluation of $e_0$.

3. **Record Defaults `..` & Coalesced Nested Record Update (`LOCK-A27-C9`):**
   - *Constructor with defaults:* Given struct definition $T\{ l_1 : \tau_1 = d_1, \dots, l_m : \tau_m = d_m \}$ and explicit source-ordered fields $(l_{\pi(1)}: e_1, \dots, l_{\pi(k)}: e_k)$ with omitted indices $j_1 < \dots < j_{m-k}$ in declaration order:
     $$\llbracket T\{ l_{\pi(1)}: e_1, \dots, l_{\pi(k)}: e_k, \mathbin{..} \} \rrbracket_A \;=\; \mathsf{let}\; t_1 = \llbracket e_1 \rrbracket_A;\; \dots;\; \mathsf{let}\; t_k = \llbracket e_k \rrbracket_A;\; \mathsf{let}\; u_1 = \llbracket d_{j_1} \rrbracket_A;\; \dots;\; \mathsf{let}\; u_{m-k} = \llbracket d_{j_{m-k}} \rrbracket_A;\; T\{ \overline{l_i = \mathsf{bind}(i)} \}$$
   - *Coalesced nested update* $\{ \mathbin{..} e_0, \pi_{f,1}: e_1, \dots, \pi_{f,k}: e_k \}$: Hoists $t_0 = \llbracket e_0 \rrbracket_A$, then $t_1 = \llbracket e_1 \rrbracket_A, \dots, t_k = \llbracket e_k \rrbracket_A$ in strict source order, then applies the static single-pass `UpdateTrie` reconstruction over $t_0$ with zero intermediate duplicate allocations.

4. **Flow-Sensitive `is` Narrowing (`&&` / `||` / `!`, `ADR-099`):**
   Define the short-circuit boolean continuation lowering $\llbracket b \rrbracket_A^{\text{br}}(L_T, L_F)$:
   $$\begin{aligned}
   \llbracket e \;\mathsf{is}\; P \rrbracket_A^{\text{br}}(L_T, L_F) &= \mathsf{match}\; \llbracket e \rrbracket_A \;\{ P \Rightarrow \mathsf{jump}\; L_T(\mathrm{bv}(P)) \;\mid\; \_ \Rightarrow \mathsf{jump}\; L_F() \} \\
   \llbracket b_1 \mathbin{\&\&} b_2 \rrbracket_A^{\text{br}}(L_T, L_F) &= \llbracket b_1 \rrbracket_A^{\text{br}}(L_{\text{mid}}, L_F) \quad \text{where } L_{\text{mid}}(\vec{x}) = \llbracket b_2 \rrbracket_A^{\text{br}}(L_T, L_F) \\
   \llbracket b_1 \mathbin{||} b_2 \rrbracket_A^{\text{br}}(L_T, L_F) &= \llbracket b_1 \rrbracket_A^{\text{br}}(L_T, L_{\text{mid}}) \quad \text{where } L_{\text{mid}}() = \llbracket b_2 \rrbracket_A^{\text{br}}(L_T, L_F) \\
   \llbracket \mathbin{!} b \rrbracket_A^{\text{br}}(L_T, L_F) &= \llbracket b \rrbracket_A^{\text{br}}(L_F, L_T).
   \end{aligned}$$
   Each scrutinee $e$ is evaluated **at most once** in strict L-to-R short-circuit order, and pattern bindings $\mathrm{bv}(P)$ flow strictly to the dominated continuation $L_T$.

5. **`for` Loop Lowering to `BoundedFold` (`Zone A` & Statically Bounded Iterables):**
   Given $\mathsf{for}\; P \;\mathsf{in}\; e_{\text{iter}}\; \{ e_{\text{body}} \}$ with static capacity bound $n_{\max} = \mathsf{Cap}(e_{\text{iter}})$ and loop-carried mutable variables $\vec{v}$:
   $$\begin{aligned}
   \llbracket \mathsf{for}\; P \;\mathsf{in}\; e_{\text{iter}}\; \{ e_{\text{body}} \} \rrbracket_A \;=\;& \mathsf{let}\; it = \llbracket e_{\text{iter}} \rrbracket_A; \\
   & \mathsf{BoundedFold}\big(\, n_{\max},\; \mathsf{Running}(\vec{v}_0),\; \lambda(\mathsf{acc}, \mathsf{idx}).\; \\
   &\quad \mathsf{match}\; \mathsf{acc}\; \{ \\
   &\qquad \mathsf{Broken}(r) \Rightarrow \mathsf{Broken}(r) \\
   &\qquad \mathsf{Running}(\vec{v}) \Rightarrow \mathsf{if}\; \mathsf{idx} \ge \mathsf{len}(it)\; \{\; \mathsf{Broken}((\vec{v}, ())) \;\} \\
   &\qquad\quad \mathsf{else}\; \{\; \mathsf{let}\; P = \mathsf{get\_ord}(it, \mathsf{idx});\; \llbracket e_{\text{body}} \rrbracket_A^{\text{loop}}(\vec{v}) \;\} \\
   &\quad \} \,\big)
   \end{aligned}$$
   where `continue` lowers to $\mathsf{Running}(\vec{v}')$ and `break e` lowers to $\mathsf{Broken}((\vec{v}', \llbracket e \rrbracket_A))$, and $\mathsf{get\_ord}$ iterates in canonical index or `Ord` key order (matching `BoundedMap` SoA order).

6. **Implicit HOF Effect & Error Row Polymorphism (`ADR-083`):**
   For any higher-order function $g\langle \vec{\alpha}; \varepsilon_{\text{row}}; \rho_{\text{row}} \rangle(f : \tau_1 \to \tau_2 \;!\; \varepsilon_{\text{row}} \;\text{with}\; \rho_{\text{row}})$ called with callback $c$ having concrete rows $(\varepsilon_c, \rho_c)$:
   $$\llbracket g(c) \rrbracket_A \;=\; g_{\text{mono}}[\varepsilon_{\text{row}} \mapsto \varepsilon_c,\; \rho_{\text{row}} \mapsto \rho_c]\big(\, \llbracket c \rrbracket_A,\; \mathsf{ev}(\varepsilon_c \sqsubseteq \varepsilon_{\text{ctx}}),\; \mathsf{ev}(\rho_c \sqsubseteq \rho_{\text{ctx}}) \,\big)$$
   where $\mathsf{ev}(\cdot)$ is a **zero-cost statically resolved evidence/injection coercion** (monomorphized in Zone A/B via `P3.5` without dynamic vtables or closure-row runtime dispatch).

#### 2.1.2 Simulation Relation $\sim_A$ & Theorem S1

Define the simulation relation $\langle e_s, \sigma_s, H_s \rangle \sim_{A, m} \langle e_c, \sigma_c, H_c \rangle$ by:
1. $e_c = \llbracket e_s \rrbracket_A[\vec{x} \mapsto \vec{v}_c]$ (or an intermediate administrative `let`/`match` frame produced by stepping $\llbracket e_s \rrbracket_A$ with remaining administrative redex count $m \in \mathbb{N}$),
2. $\sigma_c = \llbracket \sigma_s \rrbracket_A$ (pointwise value correspondence on all live locations), and
3. $H_c = \llbracket H_s \rrbracket_A$ (identical handler, `defer`, `on_err`, and `compensate` stack).

#### Theorem S1 (Pass A Total Desugaring Simulation)
For every well-typed closed Surface Gift program $P$, $\mathcal{L}_{\text{Surf}}(P) \preceq_{\text{fwd}} \mathcal{L}_{\text{CIR}}(\llbracket P \rrbracket_A)$ via $(\sim_A, (\mathbb{N}, <))$.

**Proof Sketch (Structural Case Analysis on Redexes):**
- **`?` Propagation:** On $\mathsf{Ok}(v)$ / $\mathsf{Some}(v)$, Surface takes 1 step; `L1-CIR` takes 1 `match` step to $v$ (lock-step, $m'=0$). On $\mathsf{Err}(e)$ / $\mathsf{None}$, Surface unwinds `scope` frames LIFO; `L1-CIR` steps `match` to $\mathsf{return}\; \mathsf{Fail}(\mathsf{inj}_{\varepsilon}(e))$ which unwinds the identical `scope` stack in identical LIFO order, emitting identical `Zeroize` / `defer` events (plus-step, 2 target steps).
- **Pipeline `|>`:** Surface reduces $e_0$ first in $E[\bullet \mathbin{|\!>} f(\vec{a})]$; `L1-CIR` reduces $\llbracket e_0 \rrbracket_A$ in $\mathsf{let}\; t_0 = E[\bullet];\; \dots$, then takes 1 silent `let`-binding step ($t_0 \mapsto v_0$) before evaluating $\llbracket a_1 \rrbracket_A, \dots, \llbracket a_n \rrbracket_A$ (plus-step).
- **Record Defaults `..` & `UpdateTrie`:** Both Surface (`[E-Rec-Default]` / `[E-Rec-Update]`, `Doc 91 §3.3`) and `L1-CIR` evaluate explicit fields in source order, then omitted defaults in declaration order; the administrative `let` bindings add a fixed finite number $m$ of silent target steps per field, with identical observable traces.
- **`is` Narrowing:** By structural induction on boolean expressions $b$, $\llbracket b \rrbracket_A^{\text{br}}(L_T, L_F)$ evaluates the exact same sub-expressions in the exact same short-circuit L-to-R order as Surface `is`/`&&`/`||`/`!`, jumping to $L_T$ with identical bindings $\mathrm{bv}(P)$ iff Surface evaluates to $\mathsf{true}$.
- **`for -> BoundedFold`:** By induction on iteration index $0 \le k \le \mathsf{len}(it) \le n_{\max}$: while $\mathsf{acc} = \mathsf{Running}(\vec{v})$, step $k$ fetches $\mathsf{get\_ord}(it, k)$ and executes $\llbracket e_{\text{body}} \rrbracket_A^{\text{loop}}$; upon `break r`, $\mathsf{acc}$ transitions to $\mathsf{Broken}(r)$ and remaining iterations $k' \in (k, n_{\max})$ either early-exit or execute pure silent identity steps on $\mathsf{Broken}(r)$ (bounded by $n_{\max} - k$ silent target steps, preserving exact observable trace).
- **Implicit HOF Effect Polymorphism:** Because $\mathsf{ev}(\varepsilon_c \sqsubseteq \varepsilon_{\text{ctx}})$ is an identity on values and canonical injection on error tags, every `perform L.op(v)` inside $c$ searches the identical enclosing handler stack $H_c = \llbracket H_s \rrbracket_A$, matching lock-step on $\mathsf{ExtEff}(L.op, v, r)$ and $\tau$.
- **Unique Decomposition & Context Congruence:** Since $\llbracket E[r] \rrbracket_A = \llbracket E \rrbracket_A[\llbracket r \rrbracket_A]$ up to hoisted `let`-bindings, redex congruence holds for all contexts $E$. $\blacksquare$

---

### 2.2 Pass B: MVS-2A Borrow Insertion & Perceus `CowArc` Reuse (`L1-CIR -> L1-MemIR`)

Pass B (`gift-memir`, `P4.1`–`P4.5`) transforms value-oriented `L1-CIR` into explicit-ownership `L1-MemIR` via the five lowering transforms $\mathcal{T}_a$–$\mathcal{T}_e$ (`Doc 94 §5`) and Perceus reference-counting / reuse insertion (`CowMakeMut`, `Dup`, `Drop`, `DropReuse`, `ReuseAlloc`).

#### 2.2.1 State-Coupling Simulation Relation $\mathcal{R}_B$

An `L1-CIR` configuration is $S_{\text{CIR}} = \langle e, \sigma_{\text{val}}, H_{\text{val}}, K \rangle$ (pure mathematical value-copy semantics: every assignment or argument pass copies its value logically with zero sharing). An `L1-MemIR` configuration is $S_{\text{Mem}} = \langle \hat{e}, \sigma_{\text{stk}}, H_{\text{rc}}, \mathcal{R}_{\text{tok}}, \Delta_\ell, \hat{K} \rangle$, where:
- $H_{\text{rc}} : \mathsf{Addr} \rightharpoonup (\mathsf{Val}_{\text{rc}} \times \mathbb{N}_{\ge 1})$ maps heap addresses to payloads and positive strong reference counts $\mathrm{rc}(\alpha) \ge 1$;
- $\mathcal{R}_{\text{tok}} : \mathsf{ReuseId} \rightharpoonup (\mathsf{Addr} \times \mathsf{Layout})$ tracks live unallocated Perceus reuse tokens;
- $\Delta_\ell = (\Gamma, \Omega_\ell, \Lambda_\ell, \mathcal{A}_\ell, \mathcal{D}_\ell)$ is the MVS-2A permission/loan/drop state satisfying Invariants **I1–I4** (`Doc 94 §2`).

Define the **Heap Abstraction Function** $\mathsf{read}_{H_{\text{rc}}} : \mathsf{Val}_{\text{rc}} \to \mathsf{Val}$ recursively by dereferencing every `CowArc(\alpha)` pointer to its underlying mathematical value tree in $H_{\text{rc}}$ (well-defined because `CowArc` heaps are strictly acyclic DAGs by Gift's value-semantics prohibition on cyclic interior mutability).

#### Definition 2.1 (Pass B Simulation Relation $S_{\text{CIR}} \sim_{B, m} S_{\text{Mem}}$)
$S_{\text{CIR}} \sim_{B, m} S_{\text{Mem}}$ holds iff:
1. **(Code Alignment)** $\hat{e}$ is the Pass B lowering of $e$ (up to $m \in \mathbb{N}$ administrative `Borrow`/`EndBorrow`/`Dup`/`Drop`/`DropReuse` instructions inserted by $\mathcal{T}_a$–$\mathcal{T}_e$);
2. **(Value Abstraction)** For every live variable/place $p \in \mathrm{dom}(\sigma_{\text{val}})$ with $\Omega_\ell(p) \neq \mathsf{Moved}$, $\mathsf{read}_{H_{\text{rc}}}(\sigma_{\text{stk}}(p)) = \sigma_{\text{val}}(p)$;
3. **(Exact Reference-Count Invariant `RCInv`)** For every $\alpha \in \mathrm{dom}(H_{\text{rc}})$,
   $$H_{\text{rc}}(\alpha).\mathrm{rc} \;=\; \mathsf{live\_refs}(\alpha;\; \sigma_{\text{stk}}, H_{\text{rc}}, \hat{K})$$
   and $\mathrm{dom}(H_{\text{rc}}) \cap \mathrm{addrs}(\mathcal{R}_{\text{tok}}) = \emptyset$ (reuse tokens point strictly to dead/reclaimed slots);
4. **(MVS-2A Invariants I1–I4)** Aliasing XOR Mutability (I1), Ancestor/Descendant Freeze (I2), 1-Shot Linear Lease & `!CPS` Pin Discipline (I3), and Deterministic Reverse-LIFO Drop Order (I4) hold on $\Delta_\ell$.

```text
   L1-CIR (Pure Value Copy):     <e, σ_val, H_val> ────── λ ──────▶ <e', σ'_val, H'_val>
                                         │                                   │
                                  ~_{B, m} (RCInv, I1-I4)             ~_{B, m'} (RCInv, I1-I4)
                                         │                                   │
                                         ▼                                   ▼
   L1-MemIR (MVS-2A + CowArc):  <ê, σ_stk, H_rc, R> ═══ [λ]* ════▶ <ê', σ'_stk, H'_rc, R'>
```

#### Theorem S2 (Pass B MVS-2A & Perceus Reuse Forward Simulation)
For every well-typed `L1-CIR` program $P$ accepted by `gift-memir`, $\mathcal{L}_{\text{CIR}}(P) \preceq_{\text{fwd}} \mathcal{L}_{\text{MemIR}}(\llbracket P \rrbracket_B)$ via $(\sim_B, (\mathbb{N}, <))$.

**Proof.** By case analysis on `L1-MemIR` instructions (extending `Doc 94` Theorems `M1` & `M4` to full labeled traces):
1. **Administrative Borrow & Drop Steps (`Borrow`, `Reborrow`, `EndBorrow`, `Dup`):**
   - `Borrow`/`Reborrow`/`EndBorrow` modify only $\Lambda_\ell$ and $\sigma_{\text{stk}}$ aliases without mutating $H_{\text{rc}}$ or emitting observable events ($\tau$-steps in `L1-MemIR`, preserving `RCInv` and `I1`–`I2`).
   - `Dup(x, p)` increments $H_{\text{rc}}(\alpha).\mathrm{rc}$ by 1 simultaneously with binding a new live reference $x \mapsto \alpha$, preserving `RCInv` and $\mathsf{read}_{H_{\text{rc}}}(x) = \mathsf{read}_{H_{\text{rc}}}(p)$.
2. **Perceus `CowMakeMut(x, p)` (Unique In-Place vs. Shared CoW Clone):**
   Suppose $p$ resolves to $\mathsf{CowArc}(\alpha)$ with $H_{\text{rc}}(\alpha) = (v, c)$.
   - *Subcase $c = 1$ (Unique Owner):* By `RCInv`, $\alpha$ has **zero** other live references anywhere in $(\sigma_{\text{stk}}, H_{\text{rc}}, \hat{K})$. Mutating $H_{\text{rc}}(\alpha)$ in place updates $\mathsf{read}_{H_{\text{rc}}}(p)$ identically to `L1-CIR`'s value-update $\sigma_{\text{val}}[p \mapsto v']$, and alters $\mathsf{read}_{H_{\text{rc}}}(q)$ for **no** other live place $q \neq p$.
   - *Subcase $c > 1$ (Shared):* `CowMakeMut` allocates fresh $\alpha' \notin \mathrm{dom}(H_{\text{rc}})$ with $(v, 1)$, decrements $H_{\text{rc}}(\alpha).\mathrm{rc}$ to $c - 1 \ge 1$, and rebinds $p \mapsto \alpha'$. All other live references to $\alpha$ continue reading $v$; $p$ mutates $\alpha'$ exclusively; `RCInv` holds for both $\alpha$ and $\alpha'$.
3. **Perceus `DropReuse(r, p)` & `ReuseAlloc(x, r, C(\bar{y}))`:**
   - When $c = 1$, `DropReuse` removes $\alpha$ from $\mathrm{dom}(H_{\text{rc}})$ (recursively dropping children) and places $(\alpha, \mathsf{layout}(\alpha))$ into $\mathcal{R}_{\text{tok}}(r)$. Because `RCInv` guarantees zero remaining live pointers to $\alpha$, removing $\alpha$ cannot affect $\mathsf{read}_{H_{\text{rc}}}(q)$ for any live $q$.
   - `ReuseAlloc` consumes $r \in \mathcal{R}_{\text{tok}}$, writes $C(\bar{y})$ into $\alpha$ with $\mathrm{rc} = 1$, and re-inserts $\alpha$ into $\mathrm{dom}(H_{\text{rc}})$, yielding $\mathsf{read}_{H_{\text{rc}}}(x) = C(\mathsf{read}_{H_{\text{rc}}}(\bar{y}))$ identically to fresh allocation. When $c > 1$, `DropReuse` decrements $\mathrm{rc}$ and sets $r = \bot$, and `ReuseAlloc` falls back to fresh allocation.
4. **Value-First ANF Hoisting ($\mathcal{T}_a$) & Two-Phase `DecisionTree` ($\mathcal{T}_b$):**
   - $\mathcal{T}_a$ hoists sub-expressions in strict L-to-R source order (`ADR-093`), preserving exact observable event order.
   - $\mathcal{T}_b$ separates immutable tag inspection (shared borrow) from payload mutation (exclusive borrow), altering zero observable events.
5. **Reverse-LIFO `Drop` & `Secret<T>` `ZeroizeBarrier` (`I4`):**
   - Because `gift-memir` emits explicit `Drop(p)` instructions in exact reverse lexical declaration order (matching `Doc 91` `scope(\bullet, \vec{d}_{\text{LIFO}})`), every `Zeroize(tag, n)` observable event is emitted in the **exact same order** as in `L1-CIR`. $\blacksquare$

---

### 2.3 Pass C: Continuation-Splitting Bisimulation (`L1-CIR -> PersistedCps`)

Pass C compiles Zone B durable `L1-CIR` workflows containing suspension points (`yield` / `await` / `Retry` / `timeout` / `parallel` / `race` / `E2`) into flat, restartable `PersistedCps<S>` trampoline state machines persisted as MAC-authenticated `GSP2` frames (`Doc 96 §2`).

#### 2.3.1 Minimal Live-Frame Splitting Transformation $\mathcal{C}_{\text{cps}}$

For every basic block $b$ containing a suspension point $p_{\text{yield}}$ with resumption block $b_{\text{res}}$ and return binder $r$:
1. **Minimal Frame Liveness:**
   $$\mathsf{frame\_locals}(p_{\text{yield}}) \;=\; \mathsf{live\_in}^*(b_{\text{res}}) \setminus \{r\}$$
   (proven sound and CFG-minimal: no dead variable is serialized into `GSP2`, and every variable read after $p_{\text{yield}}$ is captured).
2. **Acyclic vs. Cyclic Child Frames:** Non-recursive callee workflows are inlined into the parent enum variant (zero heap indirection); Tarjan-SCC recursive call cycles wrap the callee frame in `Box<CalleeFrame>`.
3. **Explicit Cleanup-Stack Reification (`defer` / `on_err` / `compensate`):**
   Every `defer { d }` and `on_err |e| { h }` active across a suspension point is lowered to a lexical block-entry push and normal/error-exit reverse-LIFO trampoline dispatch over the durable `S_comp` / volatile `K_defer` stack:
   - Volatile `defer` / `on_err` blocks execute in strict reverse-LIFO order on normal exit, `Fail`, or `Cancel`, and are re-entered deterministically upon `GSP2` resume because their live captures reside in $\mathsf{frame\_locals}(p_{\text{yield}})$.
   - Durable `compensate(e_fwd, e_undo)` pushes a `CompFrame(comp_id, ep, action_id, args_cbor, CommittedOk)` onto `S_comp` atomically in `GSP2` when `e_fwd` commits; on `Fail` or `Cancel`, the trampoline enters the dedicated `BB_UNWIND` loop popping `S_comp` in strict LIFO order and atomically tombstoning `CommittedOk -> Compensated` (`Doc 96 §2.1`, Law `R7`). On `Halt`, `BB_UNWIND` is bypassed and `S_comp` is frozen.

#### 2.3.2 Weak Bisimulation Relation $\mathcal{R}_C$ & Theorem S3

Let $\mathcal{L}_{\text{CIR}}^{\text{dur}}$ be the direct-style Zone B LTS (no crashes; direct `defer`/`on_err`/`compensate` stack $K_{\text{direct}}$) and $\mathcal{L}_{\text{CPS}}^{\text{crash}}$ be the `PersistedCps` trampoline LTS with volatile crashes $\xrightarrow{\mathsf{crash}}$, recovery $\xrightarrow{\mathsf{recover}}$, and durable `GSP2` checkpoints (`Doc 96 §2.2`).

Define $\mathcal{R}_C$ relating direct-style configuration $\langle E[e], \sigma, K_{\text{direct}}, L_{\text{ent}}, \mathcal{O} \rangle$ and trampoline configuration $\langle \mathsf{Tramp}(\ell_{\text{bb}}, \rho, \mathsf{tid}, \mathsf{ep}, f), \sigma_{\text{vol}}, L_{\text{GSP2}}, \mathcal{O}' \rangle$ (or crashed state $\bot_{\text{crashed}}$) iff:
1. **(PC-Context Correspondence)** $\ell_{\text{bb}}$ is the exact basic block compiled from the redex position of $E[e]$;
2. **(Live-Env Agreement)** $\forall x \in \mathsf{live\_in}^*(\ell_{\text{bb}}).\; \rho(x) = \sigma(x)$;
3. **(Exact LIFO Stack Isomorphism)** The active `defer` / `on_err` unwind chain plus uncommitted/committed `S_comp` frames in $L_{\text{GSP2}}$ is **order-isomorphic** (frame-for-frame, top-to-bottom LIFO) to $K_{\text{direct}}$;
4. **(GSP2 Snapshot Consistency)** Whenever the trampoline is at a checkpoint boundary or in $\bot_{\text{crashed}}$, the latest committed `GSP2` frame $\kappa \in F_{\text{cps}}$ decodes to $(\ell_{\text{bb}}^{\text{ckpt}}, \rho_{\text{live}}^{\text{ckpt}})$ matching the last committed direct-style boundary, with identical entity state $D_{\text{ent}} = L_{\text{ent}}$ and identical external effect log $\mathcal{E}_{\text{ext}} = \mathcal{E}_{\text{ext}}'$.

```text
   Direct-Style L1-CIR:      C_dir ──────── α ────────▶ C'_dir
                               │                           │
                              R_C                         R_C    (α ∈ Σ_ext)
                               │                           │
                               ▼                           ▼
   PersistedCps (GSP2):      C_cps ══(crash/recover)*══▶ C'_cps
                                       ... α ...
```

#### Theorem S3 (Pass C Continuation-Splitting Weak Bisimulation & LIFO Cleanup Preservation)
Under Recovery Algebra Laws `R1`–`R8` (`Doc 96 Def. 1.3`), $\mathcal{R}_C$ is a **weak bisimulation** ($\mathcal{L}_{\text{CIR}}^{\text{dur}}(P) \approx_C \mathcal{L}_{\text{CPS}}^{\text{crash}}(\mathcal{C}_{\text{cps}}(P))$) on external observable events $\Sigma_{\text{ext}} = \{\mathsf{ExtEff}, \mathsf{OutboxWrite}, \mathsf{Exit}, \mathsf{Halt}\}$ (and refines strictly when $\mathsf{Gsp2Commit}$ is exposed as a checkpoint observation). Moreover, for every execution terminating in $\mathsf{Ok}$, $\mathsf{Fail}$, or $\mathsf{Cancel}$, the sequence of executed `defer`, `on_err`, and `compensate` handlers in $\mathcal{L}_{\text{CPS}}^{\text{crash}}$ is **identical in strict LIFO order** to $\mathcal{L}_{\text{CIR}}^{\text{dur}}$, with each committed compensation executed **at most once** (and **exactly once** upon non-halted unwind).

**Proof.**
1. *Normal & Silent Trampoline Steps:* Between suspension points, $\mathcal{C}_{\text{cps}}$ executes the identical ANF basic block instructions over $\rho$, matching `L1-CIR` lock-step (modulo 1 silent `loop { match __bb }` dispatch step per block transition).
2. *Suspension & `GSP2` Commit:* At $p_{\text{yield}}$, `PersistedCps` persists $(\ell_{\text{bb}}^{\text{res}}, \rho|_{\mathsf{frame\_locals}})$ atomically with `D_ent`, `S_comp`, and `Q_out` in one PostgreSQL transaction (`Doc 96 §2.3`), advancing $\tau_{\text{fence}}$ monotonically.
3. *Crash & Recovery Transparency:* A $\xrightarrow{\mathsf{crash}}$ discards only volatile $\sigma_{\text{vol}}$ (including any uncommitted transaction buffer $\sigma_{\text{tx}}$). Subsequent $\xrightarrow{\mathsf{recover}}$ loads the last committed MAC-verified `GSP2` frame $\kappa$, increments $\tau_{\text{fence}}$ (fencing out any zombie worker), and resumes at $\ell_{\text{bb}}^{\text{ckpt}}$. By Laws `R3`–`R4` ($\iota \sqsubseteq_{\text{id}} \mathsf{Reconcilable}$ on retried/compensated actions) and `Doc 96` Theorem `D1`, any re-executed pure or idempotent prefix between the checkpoint and the crash produces zero duplicate external side effects in $\mathcal{E}_{\text{ext}}$.
4. *LIFO `defer` / `on_err` / `compensate` Preservation:*
   - *Induction on Unwind Stack Height $|K_{\text{direct}}|$:* When an outcome $\Omega \in \{\mathsf{Fail}(e), \mathsf{Cancel}(r)\}$ propagates across $k$ nested scopes (possibly spanning multiple `GSP2` checkpoints), the trampoline transitions to `BB_UNWIND` with masked cleanup budget $b_{\text{comp}} > 0$ (Law `R6`).
   - At each unwind step, `BB_UNWIND` inspects the topmost frame: if volatile `defer`/`on_err`, it runs the handler and pops to the enclosing cleanup target; if durable `CompFrame` in `S_comp` with status `CommittedOk`, it executes $e_{\text{undo}}$ and atomically updates status to `Compensated` (`CommittedOk -> Compensated` tombstone).
   - If a crash occurs *after* `e_undo` commits its external effect but *before* the next frame, either the tombstone is already committed (so recovery skips it and moves to frame $k-1$) or `e_undo` is `Idempotent`/`Reconcilable` (Law `R4`), so re-running it is observationally idempotent.
   - If $\Omega = \mathsf{Halt}(h)$, both direct-style and `PersistedCps` bypass all unwind frames immediately (Law `R7`) and emit $\mathsf{Halt}(h_{\text{code}}, \mathsf{span})$.
   - Thus by induction on $|K_{\text{direct}}|$, the exact LIFO sequence is preserved across arbitrary crashes. $\blacksquare$

---

### 2.4 Pass D: Register Bytecode Simulation & Fuel-Metering Monotonicity (`L1-CIR -> GFVM1`)

Pass D (`gift-vm-compile`) compiles `CirBody` (`L1-CIR` / Zone A `M0-ANF`) into the fixed 16-byte register-based typed bytecode ISA `GFVM1` (`gift-vm`), which executes with `#![forbid(unsafe_code)]`, flat `u32` register windows, a safe pooled bump arena `SafeBumpSlab`, and direct sharing of `gift-core-axioms::kernels`.

#### 2.4.1 Formal `GFVM1` Abstract Machine State & Transition Semantics

A `GFVM1` module $M_{\text{vm}}$ consists of verified constant tables (`CONSTS`, `TYPES`, `DFAS`, `SWITCHES`), function descriptors `FUNCS` (each carrying `code_off`, `reg_count: u32`, `wcf_upper: u64`), and flat instruction array `CODE : Array<Instr>`, where every instruction is a 16-byte record:
$$\mathsf{Instr} \;=\; \langle\, \mathsf{op}: \mathbb{U}_8,\;\; \mathsf{flags}: \mathbb{U}_8,\;\; \mathsf{aux}: \mathbb{U}_{16},\;\; \mathsf{dst}: \mathbb{U}_{32},\;\; a: \mathbb{U}_{32},\;\; b: \mathbb{U}_{32} \,\rangle.$$

A `GFVM1` runtime configuration is a 6-tuple:
$$\mathcal{V} \;=\; \langle\, \mathsf{pc},\;\; \mathsf{base},\;\; R,\;\; \mathcal{A},\;\; \mathcal{F},\;\; \phi \,\rangle$$
where:
- $\mathsf{pc} \in \mathbb{U}_{32}$ is the instruction index into `CODE`;
- $\mathsf{base} \in \mathbb{U}_{32}$ is the current frame's base offset into the flat register file $R : \mathsf{Vec}\langle \mathsf{ValueSlot} \rangle$ (accessing local register $r$ at $R[\mathsf{base} + r]$);
- $\mathcal{A} = (\mathsf{bytes}, \mathsf{slots}, \mathsf{headers})$ is the `SafeBumpSlab` arena with O(1) watermark `ArenaMark`;
- $\mathcal{F} \in \mathsf{List}\langle (\mathsf{ret\_pc}, \mathsf{ret\_base}, \mathsf{dst\_reg}, \mathsf{mark}_{\mathcal{A}}) \rangle$ is the call frame stack;
- $\phi \in \mathbb{N}$ is the remaining fuel budget.

**Load-Time Linear Bytecode Verifier Invariants (`GFPLG1` Load Gate):**  
Before any `GFVM1` module executes, the linear verifier establishes:
- **(V1 — Window Bounds):** $\forall \text{instr} \in f.\; \mathsf{dst}, a, b < f.\mathsf{reg\_count}$.
- **(V2 — Type-Tag Safety):** Every register slot holds a `ValueSlot` matching its static `CirBody` type tag (`Uninit`/`Moved` reads are statically rejected or trapped).
- **(V3 — CFG & Block-Entry Fuel):** Every basic block entry $B$ begins with `ChargeFuel(aux = C_block(B))` where $C_{\text{block}}(B) = \sum_{i \in B} w(i) \ge 1$ ($w(i) \ge 1$ for every instruction).
- **(V4 — Acyclic Zone A `WCF_upper`):** For Zone A (`M0-ANF`) functions, the call graph $G_{\text{call}}$ and intra-procedural CFG are strictly acyclic DAGs (with `BoundedFold` having static $n_{\max}$), and $f.\mathsf{wcf\_upper}$ satisfies the topological DP recurrence below.

#### 2.4.2 Fuel-Metering Monotonicity & Static `WCF_upper` Recurrence

For every instruction $i$, let $w(i) \in \mathbb{N}_{\ge 1}$ be its fixed ISA weight, and for every intrinsic operation $op$ on operands $\vec{v}$ of bounded sizes, let $c_{\text{int}}(op, \vec{v}) \le \widehat{C}_{\text{int}}(op, \vec{\tau})$ be its pre-execution proportional fuel charge (`BoundedMap`: $O(\log n + n)$, `StaticDfa`: $O(\text{len\_bytes})$, `BoundedStr`: $O(\text{bytes})$, `GFCBOR1`: $O(\text{wire\_bytes})$).

Define $\mathsf{WCF}_{\text{upper}}$ bottom-up over the acyclic Zone A CFG and call DAG:
$$\begin{aligned}
\mathsf{WCF}_{\text{block}}(B) &\;=\; C_{\text{block}}(B) \;+\; \sum_{i \in B} \mathsf{WCF}_{\text{instr}}(i) \;+\; \max_{B' \in \mathrm{succ}(B)} \mathsf{WCF}_{\text{block}}(B') \\
\mathsf{WCF}_{\text{instr}}(i) &\;=\; \begin{cases}
\mathsf{WCF}_{\text{upper}}(g) & \text{if } i = \mathsf{Call}(g, \dots) \\
\widehat{C}_{\text{int}}(op, \vec{\tau}) & \text{if } i = \mathsf{IntrinsicCall}(op, \dots) \\
n_{\max} \cdot \mathsf{WCF}_{\text{upper}}(f_{\text{step}}) & \text{if } i = \mathsf{BoundedFold}(n_{\max}, f_{\text{step}}) \\
0 & \text{otherwise}
\end{cases} \\
\mathsf{WCF}_{\text{upper}}(f) &\;=\; \mathsf{WCF}_{\text{block}}(B_{\text{entry}}(f)).
\end{aligned}$$

#### Lemma D.1 (Fuel Monotonicity & Exact Upper-Bound Adequacy)
1. **(Step Monotonicity)** On every `GFVM1` transition $\mathcal{V} \xrightarrow{\lambda}_{\text{vm}} \mathcal{V}'$, $\phi' \le \phi$; on every `ChargeFuel(c)` instruction (at every basic block entry) with $c \ge 1$, $\phi' = \phi - c < \phi$.
2. **(Zero Mid-Step `OutOfFuel`)** For every Zone A (`M0-ANF`) entry function $f$ verified by `(V1)`–`(V4)`, if execution starts at $B_{\text{entry}}(f)$ with $\phi_0 \ge \mathsf{WCF}_{\text{upper}}(f)$, then at every reachable state $\mathcal{V}$ at entry to any block $B$ within $f$ (or any callee $g$),
   $$\phi \;\ge\; \mathsf{WCF}_{\text{block}}(B) \;+\; \sum_{\text{frame} \in \mathcal{F}} \mathsf{WCF}_{\text{cont}}(\text{frame}) \;\ge\; C_{\text{block}}(B),$$
   and consequently `Trap::OutOfFuel` is **statically unreachable**.

**Proof.** By well-founded lexicographic induction on $(\mathrm{topo\_rank}(f), \mathrm{rpo\_dist}(B))$:
- At entry to $B$, `ChargeFuel` deducts $C_{\text{block}}(B)$; the remaining fuel is $\phi - C_{\text{block}}(B) \ge \sum_{i \in B} \mathsf{WCF}_{\text{instr}}(i) + \max_{B' \in \mathrm{succ}(B)} \mathsf{WCF}_{\text{block}}(B') + \sum_{\mathcal{F}} \mathsf{WCF}_{\text{cont}}$.
- Each `IntrinsicCall` deducts $c_{\text{int}}(op, \vec{v}) \le \widehat{C}_{\text{int}}(op, \vec{\tau})$, preserving the invariant.
- Each `Call(g)` pushes the continuation remainder onto $\mathcal{F}$ and enters $g$ with $\phi \ge \mathsf{WCF}_{\text{upper}}(g) + \sum_{\mathcal{F}'} \mathsf{WCF}_{\text{cont}}$; upon `Return`, by the IH on $g$ (strictly lower $\mathrm{topo\_rank}(g) < \mathrm{topo\_rank}(f)$), `g` consumes at most $\mathsf{WCF}_{\text{upper}}(g)$ fuel.
- Each `BoundedFold` executes at most $n_{\max}$ iterations of $f_{\text{step}}$, consuming at most $n_{\max} \cdot \mathsf{WCF}_{\text{upper}}(f_{\text{step}})$ fuel.
- Jumping to any successor $B' \in \mathrm{succ}(B)$ satisfies $\max_{B'' \in \mathrm{succ}(B)} \mathsf{WCF}_{\text{block}}(B'') \ge \mathsf{WCF}_{\text{block}}(B')$.
Hence $\phi$ never underflows before `Return`. $\blacksquare$

#### 2.4.3 Lock-Step Simulation Relation $\mathcal{R}_D$ & Theorem S4

Define $\langle b, \text{idx}, \rho_{\text{cir}}, \mathcal{F}_{\text{cir}} \rangle \sim_{D, m} \langle \mathsf{pc}, \mathsf{base}, R, \mathcal{A}, \mathcal{F}_{\text{vm}}, \phi \rangle$ iff:
1. **(PC-Instruction Mapping)** $\mathsf{pc} = \mathsf{compile\_pc}(b, \text{idx})$ (immediately after the block-entry `ChargeFuel` instruction when $\text{idx} = 0$, with $m = 1$ at block entry and $m = 0$ intra-block);
2. **(Register-Window Value Injection)** For every live `CirBody` SSA/local variable $x$ mapped to slot $r = \mathsf{reg}(x)$, $\mathsf{decode}_{\mathcal{A}}(R[\mathsf{base} + r]) = \rho_{\text{cir}}(x)$, and every moved linear/MVS-2A variable holds `ValueSlot::Moved`;
3. **(Call-Stack Isomorphism)** $|\mathcal{F}_{\text{cir}}| = |\mathcal{F}_{\text{vm}}|$ with matching return PCs, destination registers, and valid `ArenaMark` watermarks;
4. **(Kernel-Sharing Axiom)** Every `IntrinsicCall` invokes the exact shared pure mathematical kernel function in `gift-core-axioms::kernels` (`scaled`, `str`, `vec`, `map`, `StaticDfaView`, `GFCBOR1`), guaranteeing zero algorithmic drift between `CirBody` and `GFVM1`;
5. **(Fuel Adequacy)** $\phi \ge \mathsf{WCF}_{\text{rem}}(\text{state})$ (for Zone A / budgeted execution).

```text
   L1-CIR (CirBody):        <b, idx, ρ, F> ──────── λ ────────▶ <b', idx', ρ', F'>
                                  │                                     │
                                ~_{D,m}                               ~_{D,m'}
                                  │                                     │
                                  ▼                                     ▼
   GFVM1 (16B ISA):    <pc, base, R, A, F, φ> ═[ChargeFuel?]═λ═▶ <pc', base', R', A', F', φ'>
                                                 (φ' ≤ φ)
```

#### Theorem S4 (Pass D `CirBody -> GFVM1` Lock-Step Simulation & Fuel Soundness)
For every verified `CirBody` program $P$ and initial fuel budget $\phi_0 \ge \mathsf{WCF}_{\text{upper}}(P)$ (for Zone A, or sufficient budget $\phi_0$ for bounded Zone B traces), $\mathcal{L}_{\text{CIR}}(P) \preceq_{\text{fwd}} \mathcal{L}_{\text{GFVM1}}(\llbracket P \rrbracket_D, \phi_0)$ via $(\sim_D, (\{0, 1\}, <))$ with **at most 1 silent `ChargeFuel` prefix per basic block** and **exact 1-to-1 lock-step execution** on all other instructions.

**Proof.** Case analysis over every `GFVM1` opcode family:
- **`LoadConst` / `Move` / `Copy`:** `Move` transfers `ValueSlot` and writes `ValueSlot::Moved` into the source slot (enforcing MVS-2A linearity dynamically in lock-step with `CirBody`); `Copy` duplicates scalars in $O(1)$ or deep-copies arena handles into $\mathcal{A}$ preserving $\mathsf{decode}_{\mathcal{A}}$.
- **`CheckedAdd` / `CheckedSub` / `CheckedMul` / `DivEuclid` / `RemEuclid` / `Cmp` / `BitOp`:** Execute exact checked `i64`/`u64`/`i128`/`u128`/`ScaledI64` arithmetic via `gift-core-axioms::kernels`, returning `ValueSlot::CoreErr` on overflow/div-by-zero identically to `Doc 91 §3.8`.
- **`Branch` / `Jump` / `SwitchTag`:** Target the compiled basic-block entry PC; execute 1 silent `ChargeFuel` step (Lemma D.1 guarantees $\phi \ge C_{\text{block}}(B)$, so no `OutOfFuel` trap) and restore $m = 0$.
- **`MakeStruct` / `GetField` / `SetField` / `MakeEnum` / `UnwrapEnum`:** Allocate or index into `SafeBumpSlab` $\mathcal{A}$ respecting field/tag layout; `decode_A` is preserved verbatim.
- **`Call` / `Return`:** `Call` copies contiguous `[arg_base..arg_base+arg_len]` into the callee window, saves `ArenaMark`, and pushes onto $\mathcal{F}_{\text{vm}}$. `Return` copies the return value into `dst_reg` (promoting arena values out of the callee's reclaimed region if needed) and rewinds $\mathcal{A}$ to `ArenaMark` in $O(1)$, preserving all caller-reachable handles.
- **`IntrinsicCall` & `BoundedFold`:** `IntrinsicCall` invokes the identical `gift-core-axioms::kernels` routine (Kernel-Sharing Axiom); `BoundedFold` iterates $0 \le k < n_{\max}$ in canonical order, matching `CirBody` lock-step.
- **`YieldHostCall`:** Suspends to `VmStep::YieldHost(op, args_cbor)`, emitting $\mathsf{ExtEff}(op, \vec{v}_{\text{cbor}}, r_{\text{cbor}})$ and resuming with `r_cbor` decoded into `dst`, matching `CirBody` lock-step.
- **`Trap`:** Emits $\mathsf{Halt}(h_{\text{code}}, \mathsf{span})$ identically to `CirBody`. $\blacksquare$

---

### 2.5 Pass E: Trace Preservation Under Hardened Release Stripping (`L1-MemIR -> Rust-0`)

Pass E (`gift-codegen-rust`, `P7`) emits `#![forbid(unsafe_code)]` `Rust-0` source code from `L1-MemIR`. By `Doc 94` Theorem `M5`, every valid `L1-MemIR` program lowers via $\mathcal{T}_a$–$\mathcal{T}_e$ to a `Rust-0` program accepted by Polonius-free `Mini-Rust-NLL` with zero `unsafe` blocks.

In **Hardened Release Mode** (`--release --hardened`), Gift strips all human-readable diagnostic strings, file paths, and DWARF/unwind tables from the binary:
1. Every error value in `Fail` or `Halt` carries the compact 6-byte wire pair `CoreErr(code: u16, span: SpanId)` (zero heap-allocated `String` formatting).
2. Compilation sets `panic = "abort"`, eliminating stack-unwinding tables entirely.

#### 2.5.1 Stripped-Trace Homomorphism $\pi_{\text{strip}}$

Define the deterministic projection $\pi_{\text{strip}} : \Sigma_{\text{obs}} \to \Sigma_{\text{obs}}^{\text{rel}}$:
$$\begin{aligned}
\pi_{\text{strip}}(\mathsf{ExtEff}(op, \vec{v}, r)) &= \mathsf{ExtEff}(op, \vec{v}, r) \\
\pi_{\text{strip}}(\mathsf{FfiCall}(sym, \vec{v}, r)) &= \mathsf{FfiCall}(sym, \vec{v}, r) \\
\pi_{\text{strip}}(\mathsf{Zeroize}(tag, n)) &= \mathsf{Zeroize}(tag, n) \\
\pi_{\text{strip}}(\mathsf{Gsp2Commit}(wf, \ell, f, h)) &= \mathsf{Gsp2Commit}(wf, \ell, f, h) \\
\pi_{\text{strip}}(\mathsf{OutboxWrite}(\kappa, \mathsf{tier}, p, \mathsf{st})) &= \mathsf{OutboxWrite}(\kappa, \mathsf{tier}, p, \mathsf{st}) \\
\pi_{\text{strip}}(\mathsf{Exit}(\mathsf{Ok}(v))) &= \mathsf{Exit}(\mathsf{Ok}(v)) \\
\pi_{\text{strip}}(\mathsf{Exit}(\mathsf{Cancel}(\mathsf{tid}, r))) &= \mathsf{Exit}(\mathsf{Cancel}(\mathsf{tid}, r)) \\
\pi_{\text{strip}}(\mathsf{Exit}(\mathsf{Fail}(\mathsf{code}, \mathsf{span}, v_{\text{diag}}))) &= \mathsf{Exit}(\mathsf{Fail}(\mathsf{code}, \mathsf{span}, \bot_{\text{stripped}})) \\
\pi_{\text{strip}}(\mathsf{Halt}(h_{\text{code}}, \mathsf{span})) &= \mathsf{Halt}(h_{\text{code}}, \mathsf{span}).
\end{aligned}$$
Lift $\pi_{\text{strip}}$ pointwise to finite traces $t$, infinite traces $T$, and behaviors $B \in \mathcal{B}$. Note that $\pi_{\text{strip}}$ is the **exact identity** on every non-diagnostic observable event (all external effects, FFI calls, `Zeroize` barriers, `GSP2` commits, Outbox writes, `Ok` values, `Cancel` reasons, and `(code, span)` error identifiers).

#### 2.5.2 Zero-Unintended-Panic & Abort-Only-On-`Halt` Lemma

#### Lemma E.1 (Panic-Freedom of Lowered `Rust-0` Outside `Outcome::Halt`)
In the `Rust-0` subset emitted by Pass E:
1. **No Arithmetic Panics:** All integer and `Decimal<S>` operations lower to `gift-core-axioms::kernels` checked primitives (`checked_add`, `checked_sub`, `checked_mul`, `div_euclid`, `rem_euclid`), returning `Outcome::Fail(CoreErr(E_OVF, span))` rather than invoking Rust's overflow panic.
2. **No Indexing / Slice Panics:** All `BoundedVec` / `BoundedMap` / `BoundedStr` accesses lower to bounds-checked kernel functions returning `Option` / `Outcome::Fail(CoreErr(E_OOB, span))` (zero raw `slice[i]` indexing in emitted `Rust-0`).
3. **No `unwrap()` / `expect()` / `unreachable!()` on Live Paths:** Exhaustive Maranget `DecisionTree` compilation (`Doc 91 §3.4`, `ADR-099`) guarantees every `match` arm is statically total; `Never` ($\bot$) arms are uninhabited by `Doc 93` Preservation.
4. **Exact `panic = "abort"` Reachability:** The Rust `abort` intrinsic is emitted **exclusively** for `Outcome::Halt(h)` (which first writes `(h_code, span)` to the structured abort record / exit status, then aborts without unwinding). Since `Outcome::Halt` is statically forbidden in Zone A (`E-ZON-HALT-IN-ZONEA`), Zone A `Rust-0` binaries contain **zero reachable abort paths**.

#### Theorem S5 (Pass E `L1-MemIR -> Rust-0` Trace Preservation Under Hardened Release Stripping)
For every valid `L1-MemIR` program $P$ lowered to hardened `Rust-0` $\llbracket P \rrbracket_E$, let $\mathcal{L}_{\text{MemIR}}^{\pi}(P)$ be $\mathcal{L}_{\text{MemIR}}(P)$ with labels projected through $\pi_{\text{strip}}$. Then:
$$\mathcal{L}_{\text{MemIR}}^{\pi}(P) \;\preceq_{\text{fwd}}\; \mathcal{L}_{\text{Rust0}}(\llbracket P \rrbracket_E).$$

**Proof.**
Define $\sim_E$ pairing each `L1-MemIR` configuration with the `Mini-Rust-NLL` operational configuration of $\llbracket P \rrbracket_E$ (`Doc 94 §5`):
1. **Memory & Ownership Fidelity:** By `Doc 94` Theorem `M5`, every `L1-MemIR` place, `Borrow`, `Reborrow`, `EndBorrow`, `CowMakeMut`, `DropReuse`, and `Drop` lowers to `#![forbid(unsafe_code)]` safe Rust with identical stack/heap values and zero aliasing UB (Stacked Borrows / Tree Borrows compliant because `I1`–`I4` hold).
2. **Evaluation Order & Drop Order Fidelity:** Because `L1-MemIR` is in strict ANF (each instruction evaluates one atomic redex into a fresh SSA `let` binding), Rust's sequential statement execution matches `L1-MemIR`'s strict L-to-R order 1-to-1; explicit `core::mem::drop(...)` calls emitted from `L1-MemIR` `Drop(p)` enforce identical reverse-LIFO destruction and `Zeroize` (`volatile_set_memory` barrier) ordering.
3. **Error & Abort Fidelity under Stripping:**
   - On `Outcome::Fail(code, span, msg)`: `L1-MemIR` emits $\pi_{\text{strip}}(\mathsf{Exit}(\mathsf{Fail}(\mathsf{code}, \mathsf{span}, msg))) = \mathsf{Exit}(\mathsf{Fail}(\mathsf{code}, \mathsf{span}, \bot_{\text{stripped}}))$; hardened `Rust-0` returns `CoreErr(code, span)` with identical `(code, span)`.
   - On `Outcome::Halt(h_code, span)`: by Lemma E.1, hardened `Rust-0` records `(h_code, span)` and executes `panic = "abort"` (matching Law `R7` zero-unwind freeze), emitting $\mathsf{Halt}(h_{\text{code}}, \mathsf{span})$.
   - By Lemma E.1, no other Rust panic can occur, so `Rust-0` never introduces spurious abort transitions absent from `L1-MemIR`.
4. **Shared Kernel Parity:** All numeric, string, regex (`StaticDfa`), map, and `GFCBOR1` operations call the exact same `gift-core-axioms::kernels` routines, guaranteeing lock-step equality on all values and `ExtEff` / `FfiCall` / `Gsp2Commit` / `OutboxWrite` payloads. $\blacksquare$

---

## 3. End-to-End Composition Theorems & Path C DDC Oracle Foundation

### 3.1 Vertical Composition Lemma (Transitivity of Stuttering Forward Simulation)

#### Lemma C.1 (Transitivity of Forward Simulation)
If $\mathcal{L}_1 \preceq_{\text{fwd}} \mathcal{L}_2$ via $(\sim_1, (M_1, \prec_1))$ and $\mathcal{L}_2 \preceq_{\text{fwd}} \mathcal{L}_3$ via $(\sim_2, (M_2, \prec_2))$, then $\mathcal{L}_1 \preceq_{\text{fwd}} \mathcal{L}_3$ via the relational composition $\sim_{12}$ and the **reverse-lexicographic well-founded order** $(M_2 \times M_1, \prec_{\text{lex}})$:
$$s_1 \sim_{12, (m_2, m_1)} s_3 \;\iff\; \exists s_2 \in S_2.\; s_1 \sim_{1, m_1} s_2 \;\land\; s_2 \sim_{2, m_2} s_3$$
where $(m_2', m_1') \prec_{\text{lex}} (m_2, m_1) \iff m_2' \prec_2 m_2 \lor (m_2' = m_2 \land m_1' \prec_1 m_1)$.

**Proof.**
- *Well-Foundedness:* The lexicographic product of two well-founded strict partial orders $(M_1, \prec_1)$ and $(M_2, \prec_2)$ is well-founded.
- *(F-Init) & (F-Final):* Immediate by chaining `(F-Init)` and `(F-Final)` across $\mathcal{L}_1 \to \mathcal{L}_2 \to \mathcal{L}_3$ (using silent-step induction on $s_2 \xrightarrow{\epsilon}_2^* s_2'$).
- *(F-Step):* Given $s_1 \sim_{1, m_1} s_2 \sim_{2, m_2} s_3$ and $s_1 \xrightarrow{\lambda}_1 s_1'$:
  - *Case 1 ($\mathcal{L}_1 \to \mathcal{L}_2$ stutters):* $\lambda = \tau$, $s_2' = s_2$, and $s_1' \sim_{1, m_1'} s_2$ with $m_1' \prec_1 m_1$. Keep $s_3' = s_3$ and $m_2' = m_2$; then $m_2' = m_2$ and $m_1' \prec_1 m_1$, so $(m_2', m_1') \prec_{\text{lex}} (m_2, m_1)$ (well-founded stutter in $\mathcal{L}_3$).
  - *Case 2 ($\mathcal{L}_1 \to \mathcal{L}_2$ progresses):* $s_2 \xrightarrow{[\lambda]}_2^k s_2'$ ($k \ge 1$) with $s_1' \sim_{1, m_1'} s_2'$. By induction on $k \ge 1$:
    - If at least one step of $\mathcal{L}_2$ produces a positive step in $\mathcal{L}_3$, then $s_3 \xrightarrow{[\lambda]}_3^+ s_3'$ (progress in $\mathcal{L}_3$).
    - If *every* step of $s_2 \xrightarrow{[\lambda]}_2^k s_2'$ stutters in $\mathcal{L}_3$, then necessarily $\lambda = \tau$, $s_3' = s_3$, and $m_2' \prec_2^k m_2$ (hence $m_2' \prec_2 m_2$ by transitivity of $\prec_2$). Therefore $(m_2', m_1') \prec_{\text{lex}} (m_2, m_1)$ regardless of $m_1'$ (well-founded stutter in $\mathcal{L}_3$).
  Thus $(M_2 \times M_1, \prec_{\text{lex}})$ closes both cases unconditionally. $\blacksquare$

---

### 3.2 End-to-End Native Compilation Theorem (Path A)

Let $\mathsf{compile}_A(P) = \llbracket \llbracket \llbracket P \rrbracket_A \rrbracket_B \rrbracket_E$ denote the complete Path A native compilation pipeline (`Surface -> L0-HIR -> L1-CIR -> L1-MemIR -> Rust-0`).

#### Theorem S6 (End-to-End Semantic Preservation for Path A Native `Rust-0`)
For every well-typed closed Gift v1.0 program $P$:
1. **(Composite Forward Simulation)** $\mathcal{L}_{\text{Surf}}^{\pi}(P) \preceq_{\text{fwd}} \mathcal{L}_{\text{Rust0}}(\mathsf{compile}_A(P))$ with well-founded measure $(M_E \times (M_B \times M_A), \prec_{\text{lex}})$.
2. **(End-to-End Backward Simulation)** Because $\mathcal{L}_{\text{Surf}}^{\pi}(P)$ is safe (Lemma 1.1) and receptive, and $\mathcal{L}_{\text{Rust0}}(\mathsf{compile}_A(P))$ is determinate (modulo external host return values), by Theorem S0:
   $$\mathcal{L}_{\text{Rust0}}(\mathsf{compile}_A(P)) \;\preceq_{\text{bwd}}\; \mathcal{L}_{\text{Surf}}^{\pi}(P)$$
   and therefore:
   $$\forall B \in \mathsf{Beh}\big(\mathcal{L}_{\text{Rust0}}(\mathsf{compile}_A(P))\big).\;\; B \in \mathsf{Beh}\big(\mathcal{L}_{\text{Surf}}^{\pi}(P)\big).$$
3. **(Durable Zone B Extension)** When Pass C (`PersistedCps`) is enabled for Zone B durable workflows, composing Theorem S1, Theorem S3, Theorem S2, and Theorem S5 yields crash-transparent weak backward simulation on $\Sigma_{\text{ext}}$: every crash-and-resume observable trace of the compiled `Rust-0` durable binary is a valid uninterrupted trace of Surface Gift v1.0.

**Proof.** Immediate from Theorem S1 (Pass A), Theorem S2 (Pass B), Theorem S5 (Pass E), Lemma C.1 (applied twice), Lemma 1.1 (Source Safety), and Theorem S0 (Forward-to-Backward). $\blacksquare$

---

### 3.3 End-to-End Path C DDC Oracle Equivalence Theorem (`gift-vm` $\equiv$ `Rust-0`)

Let $\mathsf{compile}_C(P) = \llbracket \llbracket P \rrbracket_A \rrbracket_D$ denote the complete Path C zero-`rustc` bytecode compilation pipeline (`Surface -> L0-HIR -> L1-CIR -> GFVM1`).

```text
                                 L_Surf(P)
                             (Deterministic Ground Truth)
                                 /              \
                  Path A (S1+S2+S5)            Path C (S1+S4)
                    + Theorem S0                 + Theorem S0
                               /                  \
                              ▼                    ▼
                  L_Rust0(compile_A(P))    L_GFVM1(compile_C(P), φ_0)
                    Beh = { B_A }               Beh = { B_C }
                              \                    /
                               ▼                  ▼
                            Theorem S7:  B_A  =  B_C
                    (Bit-Exact GFCBOR1 & BLAKE3 Trace Equality)
```

#### Theorem S7 (Path C DDC Oracle Foundation — Exact Trace Equivalence of `gift-vm` and `Rust-0`)
Let $P$ be any well-typed closed **deterministic** Gift v1.0 program (which includes 100% of Zone A `core_m0` modules and 100% of Zone B/C programs executed under the deterministic `SimRuntime` oracle $\mathcal{O}_{\text{sim}}$ with fixed `ChaCha8Rng` seed and `logical_mono` clock), and let $\phi_0 \ge \mathsf{WCF}_{\text{upper}}(\llbracket P \rrbracket_A)$ (or sufficient fuel for bounded `SimRuntime` execution). Then:
1. **(Singleton Unique Source Behavior)** $\mathsf{Beh}(\mathcal{L}_{\text{Surf}}^{\pi}(P)) = \{ B^* \}$.
2. **(Path A Exact Match)** By Theorem S6 and Theorem S0(3), $\mathsf{Beh}(\mathcal{L}_{\text{Rust0}}(\mathsf{compile}_A(P))) = \{ B^* \}$.
3. **(Path C Exact Match)** By Theorem S1, Theorem S4, Lemma C.1, Lemma D.1 (zero mid-step `OutOfFuel`), and Theorem S0(3), $\mathsf{Beh}(\mathcal{L}_{\text{GFVM1}}(\mathsf{compile}_C(P), \phi_0)) = \{ B^* \}$.
4. **(Path C DDC Oracle Equivalence)** Consequently:
   $$\mathcal{T}_{\text{GFVM1}}(\mathsf{compile}_C(P), \phi_0) \;=\; \mathcal{T}_{\text{Rust0}}(\mathsf{compile}_A(P))$$
   and whenever $P$ terminates with $\mathsf{Ok}(v)$, their `GFCBOR1` wire encodings and `BLAKE3("GIFT:VM:TRACE:V1\0")` trace digests are **bit-for-bit identical**:
   $$\mathsf{enc}_{\text{cbor}}(v_{\text{vm}}) \;=\; \mathsf{enc}_{\text{cbor}}(v_{\text{rust0}}) \;\land\; \mathsf{Digest}(\mathcal{T}_{\text{GFVM1}}) \;=\; \mathsf{Digest}(\mathcal{T}_{\text{Rust0}}).$$

**Corollary S7.1 (Soundness of Path C Diverse Double-Compiling Miscompilation Detection).**  
Because `gift-vm` executes `GFVM1` bytecode without invoking `rustc` or LLVM, any observed divergence $\mathsf{Digest}(\mathcal{T}_{\text{GFVM1}}) \neq \mathsf{Digest}(\mathcal{T}_{\text{Rust0}})$ on a verified deterministic program $P$ is a **sound, zero-false-positive witness** of a bug or miscompilation in `gift-codegen-rust`, `rustc`, or LLVM (triggering `E-VER-TRACE-DIVERGENCE`, `ADR-113`), rather than an ambiguity in Gift v1.0's semantics. $\blacksquare$

---

## 4. Mechanization Blueprint & 25-Point Constitutional Compliance

### 4.1 Lean 4 & Iris/Rocq Mechanization Mapping (Aligned with Docs 83 & 91–98)

| Theorem | Primary Proof Assistant | Module File | Upstream Dependencies |
| :---: | :---: | :--- | :--- |
| **S0, C.1** | Lean 4 | `GiftSim/CompCertBase.lean` | `GiftCore/SmallStep.lean` (`Doc 91`), `GiftCore/Soundness.lean` (`Doc 93`) |
| **S1 (Pass A)** | Lean 4 | `GiftSim/PassA_Desugar.lean` | `GiftSyntax/LL2.lean` (`Doc 97`), `GiftCore/Typing.lean` (`Doc 92`) |
| **S2 (Pass B)** | Iris / Rocq | `GiftSim/PassB_MemIR.v` | `Ownership/MVS2A.v`, `Ownership/Perceus.v` (`Doc 94`) |
| **S3 (Pass C)** | Iris / Rocq | `GiftSim/PassC_CPS.v` | `Distributed/PersistedCps.v` (`Doc 96`) |
| **S4 (Pass D)** | Lean 4 | `GiftSim/PassD_GFVM1.lean` | `GiftCore/AxiomsKernels.lean`, `GiftSim/FuelWCF.lean` |
| **S5 (Pass E)** | Lean 4 | `GiftSim/PassE_Rust0.lean` | `GiftCompiler/MiniRustNLL.lean` (`Doc 94`), `GiftSim/StripProj.lean` |
| **S6, S7** | Lean 4 | `GiftSim/EndToEnd_DDC.lean` | `CompCertBase.lean` + `PassA..PassE` (bridge axiom on `PassB`/`PassC` Iris exports) |

### 4.2 25-Point Supreme Audit Constitution Compliance

- **Laws 1, 2, 3 (Zero-Fear, Pure Design, Full Rationale):** 100% pure formal mathematics & simulation design; zero Rust implementation code; zero surface compromises.
- **Laws 11, 12, 13 (5 Impossibilities, Dual-Wall, Evidence Lattice):** Zero expansion of Wall 2 `{syn, sha2}` TCB (`+0 LOC`); Path C DDC oracle provides an independent zero-`rustc` cross-check against backend miscompilation.
- **Laws 14, 15, 16, 19 (3-Zone, MVS-2A, Typestate/CPS, 4-Way Recovery):** Explicitly proves Zone A zero-`Halt` and `WCF_upper` termination, MVS-2A + Perceus `CowArc` reuse equivalence, `PersistedCps` LIFO cleanup preservation across crashes, and `CoreErr(u16, SpanId)` + `panic = "abort"` fidelity.
- **Law 25 (Zero-Drift SSOT):** Exact notation, judgment, error-code, and theorem alignment with `Docs 91–98` and `ADR-113`–`ADR-122`.
