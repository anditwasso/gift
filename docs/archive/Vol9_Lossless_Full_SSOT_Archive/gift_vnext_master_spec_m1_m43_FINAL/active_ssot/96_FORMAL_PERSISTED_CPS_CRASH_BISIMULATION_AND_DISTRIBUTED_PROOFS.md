# 96. Formal Proofs: `PersistedCps` Crash-Recovery Weak Bisimulation & Distributed Execution Model

> **Document ID:** `96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md`  
> **Milestone:** Milestone 42 — Deepest Class A Formalization (Track 6: Distributed, Crash-Recoverable & Concurrent Execution Model)  
> **Status:** Locked (Gift v1.0 — Pure Design & Formal Mathematics Only; Zero Implementation Code)  
> **Cross-References:**  
> - `58_ENGINEERING_DETAIL_PERSISTED_CPS_GSP2_POSTGRES_WIRE_AND_MIGRATION.md` (`GSP2` 160-byte `CpsTenantHeader` MAC, canonical `(tenant_id, type_hash, entity_id)` lock ordering, `CommittedOk -> Compensated` tombstone)  
> - `70_V1_LOCK_PERSISTED_CPS_PARALLEL_RACE_COMPENSATE_SOUNDNESS.md` (`GSP2` Branch Ledger, monotone branch lattice, single-winner `race` CAS, `DrainingLosers`)  
> - `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` (Theorems `T20`–`T24` mechanization contract)  
> - `88_CLASS_A_CANCELLATION_SAFETY_CLEANUP_AND_TIMEOUT_CONTRACT.md` (Cooperative cancellation points, masked cleanup budgets, structured tree join)  
> - `ADR_PART4_DISTRIBUTED_DATA_AND_OPS.md` (`ADR-029`–`ADR-036`: 4-Way Outcome Lattice, 5-Level Idempotency Lattice, Recovery Algebra Laws `R1`–`R8`, 3-Tier `E2` Outbox, CALM `stream.seal`)

---

## 1. Formal Foundations, Domains & Recovery Algebra Preconditions

This document establishes the complete mathematical metatheory of Gift v1.0's distributed, crash-recoverable, and concurrent execution model. All proofs are stated purely over operational semantics, algebraic lattices, graph theory, and distributed systems impossibility reductions, with zero reliance on host-language implementation details and zero expansion of the Wall 2 Trusted Computing Base (`gift-verifier`).

### 1.1 Cryptographic & Storage Primitive Assumptions

We parameterize the distributed semantics by the following standard cryptographic and ACID storage abstractions:

1. **Collision-Resistant Hash ($\mathcal{H}$):** $\mathcal{H} : \{0,1\}^* \to \{0,1\}^{256}$ models domain-separated `BLAKE3` with prefix-free tags $\mathsf{dom} \in \{\texttt{"GIFT:CPS:SNAP:V2\textbackslash 0"}, \texttt{"GIFT:ENTITY:TYPE:V1\textbackslash 0"}, \dots\}$. We assume $\Pr[\mathcal{H}(x) = \mathcal{H}(y) \land x \neq y]$ is negligible (idealized as injectivity on finite reachable executions).
2. **EUF-CMA Keyed MAC ($\mathsf{MAC}_K$):** Keyed `BLAKE3-KDF` authentication over the fixed 160-byte `CpsTenantHeader` and canonical `GFCBOR1` payload bytes. Any forged or bit-flipped `GSP2` frame is rejected by the 5-step decode gate with overwhelming probability; in the idealized symbolic model, $\mathsf{Verify}_K(h, p, t) = \mathsf{true} \implies (h, p)$ was produced by an honest worker holding tenant key $K$.
3. **ACID Transactional Store ($\mathcal{S}_{\text{PG}}$):** Models PostgreSQL with atomic commit/abort (`BEGIN ... COMMIT / ROLLBACK`), strict row-level mutual exclusion (`SELECT ... FOR UPDATE`), shared read locks (`SELECT ... FOR SHARE`), atomic Compare-And-Swap (`UPDATE ... WHERE ... RETURNING`), and monotonic fencing sequences (`BIGSERIAL` / Raft term-index). Volatile crashes abort all uncommitted transactions atomically and release all locks held by the crashed session.

### 1.2 Algebraic Lattices & Recovery Algebra Laws (`R1`–`R8`)

#### Definition 1.1 (4-Way Outcome Lattice)
The terminal outcome domain $\mathcal{O}$ forms a finite total-order join-semilattice $(\mathcal{O}, \sqsubseteq_{\text{out}}, \sqcup_{\text{out}})$:
$$\mathsf{Ok}(v) \;\sqsubseteq_{\text{out}}\; \mathsf{Fail}(e) \;\sqsubseteq_{\text{out}}\; \mathsf{Cancel}(r) \;\sqsubseteq_{\text{out}}\; \mathsf{Halt}(h)$$
where $\mathsf{Halt}(h)$ is the top absorbing element ($\top_{\text{out}}$) representing an unrecoverable safety, isolation, or ambiguous-dispatch breach (`AMBIGUOUS_HALT`, `TenantIsolationViolation`, `CompensationExhausted`).

#### Definition 1.2 (5-Level Static Idempotency Lattice)
Every effectful expression $e$ carries a static idempotency rank $\iota(e) \in \mathcal{I}$ ordered linearly as:
$$\mathsf{Pure} \;\sqsubseteq_{\text{id}}\; \mathsf{ReadOnly} \;\sqsubseteq_{\text{id}}\; \mathsf{Idempotent} \;\sqsubseteq_{\text{id}}\; \mathsf{Reconcilable} \;\sqsubseteq_{\text{id}}\; \mathsf{OpaqueNonIdem}$$
Sequential composition ($e_1; e_2$) and concurrent composition ($\mathsf{parallel}\{e_1, e_2\}$, $\mathsf{race}\{e_1, e_2\}$) inherit the lattice join $\iota(e_1) \sqcup_{\text{id}} \iota(e_2)$.

#### Definition 1.3 (Static & Operational Recovery Algebra Laws `R1`–`R8`)
Every well-typed Zone B durable workflow $W$ admitted by `gift-check` (`P1.5`–`P2.5`) satisfies:

| Law | Formal Mathematical Statement | Enforcement Boundary |
| :--- | :--- | :--- |
| **R1 (Join Dominance)** | $\mathsf{join}_{\text{par}}(o_1, \dots, o_n) = \bigsqcup_{i=1}^n o_i$; in `race`, $\exists i.\, o_i = \mathsf{Halt}(h) \implies \mathsf{join}_{\text{race}} = \mathsf{Halt}(h)$ regardless of any $\mathsf{Ok}(v_j)$. | Static + Branch Ledger |
| **R2 (Strict `catch` Scoping)** | $\mathsf{catch}(o, h) = h(e)$ iff $o = \mathsf{Fail}(e)$; for $o \in \{\mathsf{Cancel}(r), \mathsf{Halt}(h)\}$, $\mathsf{catch}(o, h) = o$. | Small-step semantics |
| **R3 (Retry Idempotency Gate)** | $\Gamma \vdash \mathsf{Retry}(e) \implies \iota(e) \sqsubseteq_{\text{id}} \mathsf{Reconcilable}$ (if $\iota(e) = \mathsf{Reconcilable}$, pre-retry $\mathsf{reconcile}$ is mandatory). | Static (`E-REC-RETRY-NON-IDEMPOTENT`) |
| **R4 (Compensate Idempotency Gate)** | $\Gamma \vdash \mathsf{compensate}(e_{\text{fwd}}, e_{\text{undo}}) \implies \iota(e_{\text{undo}}) \sqsubseteq_{\text{id}} \mathsf{Reconcilable}$. | Static (`E-REC-COMPENSATE-NON-IDEMPOTENT`) |
| **R5 (TX / `!CPS` Barrier)** | $\iota(\mathsf{Db.tx}(e)) = \mathsf{Idempotent}$, and no CPS-yielding construct (`Retry`, `timeout`, `compensate`, `parallel`, `race`, `E2`) may appear inside $\mathsf{Db.tx}(\cdot)$. | Static (`E-EFF-CPS-IN-NONCPS`) |
| **R6 (Compensation Deadline Unmasking)** | Entering $e_{\text{undo}}$ replaces any expired forward deadline $d_{\text{fwd}}$ with an independent masked rollback budget $b_{\text{comp}} > 0$. | Operational runtime |
| **R7 (LIFO Unwind vs. `Halt` Freeze)** | On $\mathsf{Fail}$ or $\mathsf{Cancel}$, committed `CompensateFrame`s unwind in strict LIFO order; on $\mathsf{Halt}$, the stack is durably frozen (zero automated rollback). | Operational + `GSP2` |
| **R8 (Deterministic Recovery)** | All retry delays, jitter, and timeout expirations are pure functions of `StepCtx` (`logical_mono`, `ChaCha8Rng` seed, `step_seq`). | `SimRuntime` / DST parity |

### 1.3 Master Theorem & Catalog Cross-Reference

| Theorem | Title | M41 Catalog (`Doc 83`) | Primary Proof Technique |
| :--- | :--- | :--- | :--- |
| **D1** | `PersistedCps` Crash-Recovery Weak Bisimulation (incl. `parallel`, `race`, `compensate` Branch Ledger) | `T20`, `T21` | Coinductive Weak Bisimulation ($\approx$) + Monotone DAG Induction |
| **D2** | Deadlock Freedom under Canonical `(tenant_id, type_hash, entity_id)` Lock Ordering | `Doc 58 §2.2`, `Doc 70 §2.4` | Strict Total Order + Wait-For Graph Cycle Contradiction |
| **D3** | Axiom A2 Cross-Epoch Migration Safety (Epoch $k \to k+1$) | `T22` | Stratified Hash Lattice + Well-Founded Drain Induction |
| **D4** | `E2` Outbox Exactly-Once & CALM Coordination Minimization | `T23`, `T24` | Linearizability / Fencing CAS + Join-Semilattice Confluence & Partition Indistinguishability |

---

## 2. Crash-Recovery Labeled Transition System (LTS)

We define the operational semantics of durable Gift workflows as a Labeled Transition System $\mathcal{M}_{\text{crash}} = (\mathcal{S}, \Sigma, \to, \mathcal{S}_0)$.

### 2.1 Global Configuration Space

#### Definition 2.1 (Durable + Volatile Machine Configuration)
A global machine configuration is a 4-tuple:
$$\mathcal{C} \;=\; \langle\, e,\; \sigma,\; L_{\text{GSP2}},\; \mathcal{O}_{\text{outbox}} \,\rangle$$
whose components are defined as follows:

1. **Active Control State ($e \in \mathsf{Ctrl}$):**
   $$e \;\in\; \mathsf{Trampoline}(\ell_{\text{bb}}, \rho, \mathsf{tid}, \mathsf{ep}, f_{\text{held}}) \;\cup\; \{\mathsf{Done}(o) \mid o \in \mathcal{O}\} \;\cup\; \{\bot_{\text{crashed}}\}$$
   where $\ell_{\text{bb}} \in \mathsf{BB}$ is the current basic-block program counter of the lowered flat `PersistedCps<S>` state machine, $\rho : \mathsf{Var} \rightharpoonup \mathsf{Val}$ is the live local environment, $\mathsf{tid}$ is the tenant identifier, $\mathsf{ep} \in \mathbb{N}$ is the worker's code epoch, and $f_{\text{held}} \in \mathbb{N}$ is the worker's claimed lease fencing token.

2. **Volatile Worker Memory ($\sigma \in \mathsf{Vol}$):**
   $$\sigma \;=\; (\sigma_{\text{ram}},\; \sigma_{\text{tx}},\; \sigma_{\text{locks}},\; t_{\text{boot}})$$
   consisting of ephemeral RAM scratch state $\sigma_{\text{ram}}$, an optional uncommitted transaction buffer $\sigma_{\text{tx}} \in \{\bot, \mathsf{Uncommitted}(\Delta D, \Delta F, \Delta B, \Delta \mathcal{Q})\}$, the set of currently held volatile PostgreSQL row locks $\sigma_{\text{locks}} \subseteq \mathcal{K} \times \{\mathsf{S}, \mathsf{X}\}$, and the local monotonic `CLOCK_BOOTTIME` clock $t_{\text{boot}}$. Everything in $\sigma$ is instantaneously lost upon $\xrightarrow{\text{crash}}$.

3. **Committed Durable State ($L_{\text{GSP2}} \in \mathsf{Dur}$):**
   $$L_{\text{GSP2}} \;=\; (\, D_{\text{ent}},\; F_{\text{cps}},\; B_{\text{ledger}},\; S_{\text{comp}},\; I_{\text{idem}},\; \tau_{\text{fence}} \,)$$
   persisted atomically in PostgreSQL:
   - $D_{\text{ent}} : \mathcal{K} \rightharpoonup (\mathsf{StateTag} \times \mathbb{N}_{\text{ver}} \times \mathbb{N}_{\text{ep}} \times \mathsf{Val})$: committed `design` entity rows keyed by canonical lock key $k = (\mathsf{tid}, \mathsf{th}, \mathsf{eid}) \in \mathcal{K}$.
   - $F_{\text{cps}} : \mathsf{WfId} \rightharpoonup \mathsf{Gsp2Frame}$: committed MAC-authenticated `GSP2` snapshots, where each frame is:
     $$\kappa = \big(\, \mathsf{hdr}_{160}(\mathsf{tid}, \mathsf{wf}, \mathsf{ep}, H(W_{\mathsf{ep}}), \mathsf{lease\_meta}),\; \ell_{\text{bb}},\; \rho_{\text{live}},\; \mathsf{mac} \,\big)$$
     with $\mathsf{mac} = \mathsf{MAC}_{K_{\mathsf{tid}}}(\mathsf{hdr}_{160} \,\|\, \mathsf{cbor}(\ell_{\text{bb}}, \rho_{\text{live}}))$.
   - $B_{\text{ledger}} = (B_{\text{scope}}, B_{\text{branch}})$: the durable **Branch Ledger** (`gift_cps_scopes` and `gift_cps_branches`, Doc 70 §2.3):
     - $B_{\text{scope}} : \mathsf{ScopeId} \rightharpoonup (\mathsf{Kind} \in \{\mathsf{Par}, \mathsf{Race}\},\; \mathsf{ScopeState},\; \mathsf{winner} \in \mathsf{BranchId}_\bot,\; d_{\text{abs}} \in \mathbb{N}_\bot)$, where $\mathsf{ScopeState} \in \{\mathsf{Active}, \mathsf{DrainingLosers}, \mathsf{Closed}(o), \mathsf{Halted}(h)\}$.
     - $B_{\text{branch}} : (\mathsf{ScopeId} \times \mathsf{BranchId}) \rightharpoonup (\mathsf{BranchState},\; \mathsf{Gsp2Frame}_\bot,\; o_\bot)$, where $\mathsf{BranchState}$ moves strictly monotonically in the height-4 finite acyclic DAG:
       $$\mathsf{Running} \;\prec_B\; \begin{cases} \mathsf{Committed} \;\prec_B\; \mathsf{Compensating} \;\prec_B\; \mathsf{Compensated} \\ \mathsf{Failed} \;\prec_B\; \mathsf{Compensating} \;\prec_B\; \mathsf{Compensated} \\ \mathsf{Cancelling} \;\prec_B\; \mathsf{Cancelled} \\ \mathsf{Cancelling} \;\prec_B\; \mathsf{Compensating} \;\prec_B\; \mathsf{Compensated} \end{cases} \;\prec_B\; \mathsf{Halted}$$
       with **zero backward edges** (no state ever returns to $\mathsf{Running}$).
   - $S_{\text{comp}} : \mathsf{ScopeId} \rightharpoonup \mathsf{List}\langle \mathsf{CompFrame} \rangle$: durable LIFO stack of committed compensation frames, each of the form:
     $$\mathsf{CompFrame} = (\mathsf{comp\_id},\; \mathsf{ep},\; \mathsf{action\_id},\; \mathsf{args\_cbor},\; \mathsf{status} \in \{\mathsf{CommittedOk}, \mathsf{Compensating}, \mathsf{Compensated}, \mathsf{Halted}\})$$
     where $\mathsf{CommittedOk} \to \mathsf{Compensated}$ is an irreversible atomic tombstone (Doc 58 §2.4).
   - $I_{\text{idem}} : (\mathsf{TenantId} \times \mathsf{IdemKey}) \rightharpoonup (\mathsf{ReqHash},\; \mathsf{IdemStatus},\; \mathsf{Resp}_\bot)$: idempotency ledger (`gift_idempotency`).
   - $\tau_{\text{fence}} : \mathsf{WfId} \to \mathbb{N}$: strictly monotonic per-workflow fencing token counter.

4. **Transactional Outbox & External World ($\mathcal{O}_{\text{outbox}} \in \mathsf{OutWorld}$):**
   $$\mathcal{O}_{\text{outbox}} \;=\; (\mathcal{Q}_{\text{out}},\; \mathcal{E}_{\text{ext}},\; \Delta_{\text{ext}})$$
   where:
   - $\mathcal{Q}_{\text{out}} : \mathsf{OutboxId} \rightharpoonup (\kappa_{\text{id}},\; \mathsf{tier} \in \{\mathsf{Idem}, \mathsf{Recon}, \mathsf{Opaque}\},\; \mathsf{payload},\; \mathsf{st}_{\text{out}})$, with outbox row state:
     $$\mathsf{st}_{\text{out}} \in \{\mathsf{PENDING},\; \mathsf{DISPATCHING}(f, t_{\text{exp}}),\; \mathsf{ACKED}(r),\; \mathsf{CANCELLED},\; \mathsf{AMBIGUOUS\_HALT}\}$$
   - $\mathcal{E}_{\text{ext}} \in \mathsf{List}\langle (\kappa_{\text{id}}, \mathsf{effect\_op}, \mathsf{result}) \rangle$: the append-only log of committed external side effects observed by external counterparties.
   - $\Delta_{\text{ext}} : \mathsf{IdemKey} \rightharpoonup \mathsf{result}$: external counterparty idempotency/reconciliation store (for `IdempotentE2` and `ReconcilableE2` endpoints).

### 2.2 Label Alphabet & Observable Actions

$$\Sigma \;=\; \underbrace{\{\tau,\; \mathsf{crash},\; \mathsf{recover},\; \mathsf{ckpt},\; \mathsf{lease}\}}_{\Sigma_{\text{silent}}} \;\uplus\; \underbrace{\{\mathsf{ext}(\kappa_{\text{id}}, \mathsf{op}, r),\; \mathsf{commit}(D'),\; \mathsf{term}(o)\}}_{\Sigma_{\text{ext}}}$$

For any transition relation $\to$, define the **weak transition relations**:
- $\mathcal{C} \Longrightarrow \mathcal{C}'$ iff $\mathcal{C} (\xrightarrow{\lambda})^* \mathcal{C}'$ with every $\lambda \in \Sigma_{\text{silent}}$.
- For $\alpha \in \Sigma_{\text{ext}}$, $\mathcal{C} \xRightarrow{\alpha} \mathcal{C}'$ iff $\mathcal{C} \Longrightarrow \xrightarrow{\alpha} \Longrightarrow \mathcal{C}'$.
- For any $\lambda \in \Sigma$, $\mathcal{C} \xRightarrow{\hat{\lambda}} \mathcal{C}'$ denotes $\mathcal{C} \Longrightarrow \mathcal{C}'$ if $\lambda \in \Sigma_{\text{silent}}$, and $\mathcal{C} \xRightarrow{\lambda} \mathcal{C}'$ if $\lambda \in \Sigma_{\text{ext}}$.

### 2.3 Core Operational Transition Rules

#### Rule Group A: Pure & Transactional Execution
$$\frac{\langle \ell_{\text{bb}}, \rho \rangle \to_{\text{pure}} \langle \ell'_{\text{bb}}, \rho' \rangle \qquad f_{\text{held}} = \tau_{\text{fence}}(\mathsf{wf})}{\langle \mathsf{Trampoline}(\ell_{\text{bb}}, \rho, \mathsf{tid}, \mathsf{ep}, f_{\text{held}}),\; \sigma,\; L_{\text{GSP2}},\; \mathcal{O}_{\text{outbox}} \rangle \;\xrightarrow{\tau}\; \langle \mathsf{Trampoline}(\ell'_{\text{bb}}, \rho', \mathsf{tid}, \mathsf{ep}, f_{\text{held}}),\; \sigma',\; L_{\text{GSP2}},\; \mathcal{O}_{\text{outbox}} \rangle} \;[\textsc{E-Pure}]$$

$$\frac{\begin{array}{c}
\sigma_{\text{locks}} \text{ acquired strictly in } \prec_{\text{lex}} \text{ order on } \mathcal{K}_{\text{touched}} \qquad f_{\text{held}} = \tau_{\text{fence}}(\mathsf{wf}) \\
\kappa' = \mathsf{SealGsp2}(\mathsf{tid}, \mathsf{wf}, \mathsf{ep}, \ell'_{\text{bb}}, \rho'|_{\text{live}(\ell'_{\text{bb}})}) \qquad q' = (\kappa_{\text{id}}, \mathsf{tier}, \mathsf{pay}, \mathsf{PENDING})
\end{array}}{\begin{array}{c}
\langle \mathsf{Trampoline}(\ell_{\text{bb}}, \rho, \mathsf{tid}, \mathsf{ep}, f_{\text{held}}),\; \sigma,\; L_{\text{GSP2}},\; (\mathcal{Q}_{\text{out}}, \mathcal{E}_{\text{ext}}, \Delta_{\text{ext}}) \rangle \\
\xrightarrow{\mathsf{commit}(D'_{\text{ent}})} \\
\langle \mathsf{Trampoline}(\ell'_{\text{bb}}, \rho', \mathsf{tid}, \mathsf{ep}, f_{\text{held}}),\; \sigma[\sigma_{\text{locks}} \mapsto \varnothing],\; L_{\text{GSP2}}[D_{\text{ent}} \mapsto D'_{\text{ent}},\, F_{\text{cps}}[\mathsf{wf} \mapsto \kappa']],\; (\mathcal{Q}_{\text{out}} \cup \{q'\}, \mathcal{E}_{\text{ext}}, \Delta_{\text{ext}}) \rangle
\end{array}} \;[\textsc{E-Tx-Commit}]$$

#### Rule Group B: Branch Ledger (`parallel`, `race`, `compensate`)
$$\frac{B_{\text{scope}}(s) = (\mathsf{Race}, \mathsf{Active}, \bot, d_{\text{abs}}) \qquad B_{\text{branch}}(s, w) = (\mathsf{Running}, \_, \_) \qquad \text{branch } w \text{ yields } \mathsf{Ok}(v_w)}{\begin{array}{c}
L_{\text{GSP2}} \;\xrightarrow{\mathsf{ckpt}}\; L_{\text{GSP2}}\!\Big[B_{\text{scope}}[s \mapsto (\mathsf{Race}, \mathsf{DrainingLosers}, w, d_{\text{abs}})],\; B_{\text{branch}}[(s,w) \mapsto (\mathsf{Committed}, \bot, \mathsf{Ok}(v_w))], \\
\forall j \neq w.\, B_{\text{branch}}[(s,j) \mapsto \mathsf{PromoteCancel}(B_{\text{branch}}(s,j))]\Big]
\end{array}} \;[\textsc{E-Race-Win-CAS}]$$

$$\frac{\begin{array}{c}
S_{\text{comp}}(s) = \mathsf{cf} :: S' \qquad \mathsf{cf} = (\mathsf{cid}, \mathsf{ep}_c, \mathsf{act}, \mathsf{args}, \mathsf{CommittedOk}) \\
\mathsf{ExecComp}(\mathsf{cf}) \text{ completes under masked budget } b_{\text{comp}} \text{ (Law R6) with } \mathsf{Ok}(\_)
\end{array}}{\begin{array}{c}
L_{\text{GSP2}} \;\xrightarrow{\mathsf{ext}(\kappa_{\text{comp}}, \mathsf{act}, \mathsf{Ok})}\; L_{\text{GSP2}}[S_{\text{comp}}[s \mapsto \mathsf{cf}[\mathsf{status} \mapsto \mathsf{Compensated}] :: S']]
\end{array}} \;[\textsc{E-Comp-Unwind}]$$

$$\frac{\exists \text{ branch } j \text{ or outbox row } q \text{ yielding } \mathsf{Halt}(h)}{L_{\text{GSP2}} \;\xrightarrow{\mathsf{term}(\mathsf{Halt}(h))}\; L_{\text{GSP2}}[B_{\text{scope}}[s \mapsto (\_, \mathsf{Halted}(h), \_, \_)],\; S_{\text{comp}} \text{ frozen (Law R7)}]} \;[\textsc{E-Halt-Freeze}]$$

#### Rule Group C: Crash & Recovery Transitions
$$\frac{\text{arbitrary fault injection at any step (power loss, OOM, SIGKILL, network partition)}}{\langle e,\; \sigma,\; L_{\text{GSP2}},\; \mathcal{O}_{\text{outbox}} \rangle \;\xrightarrow{\mathsf{crash}}\; \langle \bot_{\text{crashed}},\; \varnothing,\; L_{\text{GSP2}},\; \mathcal{O}_{\text{outbox}} \rangle} \;[\textsc{E-Crash}]$$
*Semantics of $\textsc{E-Crash}$:* Every byte of volatile memory $\sigma$ (including any uncommitted transaction buffer $\sigma_{\text{tx}}$ and all held PostgreSQL row locks $\sigma_{\text{locks}}$) is wiped to $\varnothing$. Every committed row in $L_{\text{GSP2}}$ and $\mathcal{O}_{\text{outbox}}$ is preserved verbatim.

$$\frac{\begin{array}{c}
F_{\text{cps}}(\mathsf{wf}) = \kappa = (\mathsf{hdr}_{160}, \ell_{\text{bb}}, \rho_{\text{live}}, \mathsf{mac}) \qquad \mathsf{Verify}_{K_{\mathsf{tid}}}(\mathsf{hdr}_{160}, (\ell_{\text{bb}}, \rho_{\text{live}}), \mathsf{mac}) = \mathsf{true} \\
\mathsf{TenantReverify}(\mathsf{hdr}_{160}.\mathsf{tid}, \mathsf{hdr}_{160}.\mathsf{lease\_meta}) = \mathsf{Ok} \qquad \mathsf{Compat}(\mathsf{hdr}_{160}.\mathsf{ep}, \mathsf{ep}_{\text{worker}}) \neq \bot \\
f_{\text{new}} = \tau_{\text{fence}}(\mathsf{wf}) + 1 \qquad (\ell'_{\text{bb}}, \rho'_{\text{live}}) = \mathsf{Migrate}_{\mathsf{ep} \to \mathsf{ep}_{\text{worker}}}(\ell_{\text{bb}}, \rho_{\text{live}}) \\
\mathcal{O}'_{\text{outbox}} = \mathsf{ReconcileDispatching}(\mathcal{O}_{\text{outbox}}, f_{\text{new}}) \qquad \sigma_{\text{init}} = (\varnothing, \bot, \varnothing, t_{\text{boot}}')
\end{array}}{\begin{array}{c}
\langle \bot_{\text{crashed}},\; \varnothing,\; L_{\text{GSP2}},\; \mathcal{O}_{\text{outbox}} \rangle \\
\xrightarrow{\mathsf{recover}} \\
\langle \mathsf{Trampoline}(\ell'_{\text{bb}}, \rho'_{\text{live}}, \mathsf{tid}, \mathsf{ep}_{\text{worker}}, f_{\text{new}}),\; \sigma_{\text{init}},\; L_{\text{GSP2}}[\tau_{\text{fence}}[\mathsf{wf} \mapsto f_{\text{new}}]],\; \mathcal{O}'_{\text{outbox}} \rangle
\end{array}} \;[\textsc{E-Recover}]$$

### 2.4 Lemma L1 (Durable Consistency Invariants)

**Lemma L1.** *Every configuration $\mathcal{C} = \langle e, \sigma, L_{\text{GSP2}}, \mathcal{O}_{\text{outbox}} \rangle$ reachable from an initial well-typed configuration $\mathcal{C}_0$ under $\mathcal{M}_{\text{crash}}$ preserves the following five invariants:*
1. **($\mathbf{I}_{\text{MAC}}$) Authenticated Frame Integrity:** Every $\kappa \in \mathrm{ran}(F_{\text{cps}})$ carries a valid keyed MAC under $K_{\mathsf{tid}}$ and a well-typed environment $\rho_{\text{live}}$ matching $\mathsf{live\_in}^*(\ell_{\text{bb}})$.
2. **($\mathbf{I}_{\text{Fence}}$) Strict Fence Monotonicity:** If $e = \mathsf{Trampoline}(\dots, f_{\text{held}})$ is active, then $f_{\text{held}} \le \tau_{\text{fence}}(\mathsf{wf})$; any worker with $f_{\text{held}} < \tau_{\text{fence}}(\mathsf{wf})$ is rejected by CAS on every durable write.
3. **($\mathbf{I}_{\text{DAG}}$) Monotone Branch & Tombstone Progress:** Every transition of $B_{\text{branch}}(s, b)$ and every $\mathsf{CompFrame}.\mathsf{status}$ in $S_{\text{comp}}(s)$ strictly advances along its finite acyclic DAG.
4. **($\mathbf{I}_{\text{Atom}}$) Single-TX Coupling:** A workflow state advance in $F_{\text{cps}}$ and its corresponding entity mutations in $D_{\text{ent}}$ and `PENDING` outbox row in $\mathcal{Q}_{\text{out}}$ are either all committed or all absent.
5. **($\mathbf{I}_{\text{NoOrphan}}$) Structured Scope Closure:** No parent continuation $\ell_{\text{after}(s)}$ is ever persisted in $F_{\text{cps}}$ while any child branch $(s, j) \in \mathrm{dom}(B_{\text{branch}})$ remains in $\{\mathsf{Running}, \mathsf{Cancelling}, \mathsf{Compensating}\}$.

**Proof.** By structural induction on the length of the derivation $\mathcal{C}_0 \to^* \mathcal{C}$. Base case $\mathcal{C}_0$ holds vacuously (empty ledgers, initial signed frame, $\tau_{\text{fence}} = 0$). For the inductive step:
- $\textsc{E-Pure}$ leaves $L_{\text{GSP2}}$ and $\mathcal{O}_{\text{outbox}}$ unchanged, preserving all five invariants trivially.
- $\textsc{E-Tx-Commit}$ executes inside a single ACID PostgreSQL transaction guarded by `WHERE fence_token = $f_held`, updating $D_{\text{ent}}$, $F_{\text{cps}}$ (with freshly MAC'd $\kappa'$), and $\mathcal{Q}_{\text{out}}$ atomically, preserving $\mathbf{I}_{\text{MAC}}, \mathbf{I}_{\text{Fence}}, \mathbf{I}_{\text{Atom}}$.
- $\textsc{E-Race-Win-CAS}$, $\textsc{E-Comp-Unwind}$, and $\textsc{E-Halt-Freeze}$ only execute forward edges in the branch/tombstone DAG and only transition $B_{\text{scope}}(s)$ to $\mathsf{Closed}(o)$ once $\forall j,\, B_{\text{branch}}(s,j) \in \{\mathsf{Committed}, \mathsf{Cancelled}, \mathsf{Compensated}\}$, preserving $\mathbf{I}_{\text{DAG}}$ and $\mathbf{I}_{\text{NoOrphan}}$.
- $\textsc{E-Crash}$ does not modify $L_{\text{GSP2}}$ or $\mathcal{O}_{\text{outbox}}$; all five invariants are predicates on durable state (plus $f_{\text{held}} \le \tau_{\text{fence}}$ which holds vacuously for $\bot_{\text{crashed}}$).
- $\textsc{E-Recover}$ verifies $\mathbf{I}_{\text{MAC}}$ via the 5-step decode gate before resuming and strictly increments $\tau_{\text{fence}}(\mathsf{wf})$ via atomic CAS, preserving $\mathbf{I}_{\text{Fence}}$ and invalidating any lingering partitioned worker. $\blacksquare$

---

## 3. Theorem D1: `PersistedCps` Crash-Recovery Weak Bisimulation

We now prove that arbitrary crash-restart faults are observationally indistinguishable from a crash-free execution for any well-typed Gift durable workflow satisfying Recovery Algebra Laws `R1`–`R8` and canonical lock ordering.

### 3.1 Ideal vs. Crash-Adversarial Semantics

Let $\mathcal{M}_{\text{ideal}}$ be the sub-LTS of $\mathcal{M}_{\text{crash}}$ obtained by disabling rule $\textsc{E-Crash}$ (and consequently $\textsc{E-Recover}$). A configuration in $\mathcal{M}_{\text{ideal}}$ executes the exact same lowered `PersistedCps<S>` state machine, Postgres commits, Branch Ledger, and E2 Outbox without ever losing volatile RAM $\sigma$.

#### Definition 3.1 (Weak Bisimulation $\approx$)
A binary relation $\mathcal{R} \subseteq \mathcal{S}_{\text{ideal}} \times \mathcal{S}_{\text{crash}}$ is a **weak bisimulation** iff whenever $(\mathcal{C}_1, \mathcal{C}_2) \in \mathcal{R}$:
1. **(Forward Simulation)** If $\mathcal{C}_1 \xrightarrow{\lambda} \mathcal{C}'_1$, then $\exists \mathcal{C}'_2$ such that $\mathcal{C}_2 \xRightarrow{\hat{\lambda}} \mathcal{C}'_2$ and $(\mathcal{C}'_1, \mathcal{C}'_2) \in \mathcal{R}$.
2. **(Backward Simulation)** If $\mathcal{C}_2 \xrightarrow{\lambda} \mathcal{C}'_2$, then $\exists \mathcal{C}'_1$ such that $\mathcal{C}_1 \xRightarrow{\hat{\lambda}} \mathcal{C}'_1$ and $(\mathcal{C}'_1, \mathcal{C}'_2) \in \mathcal{R}$.

Two configurations are **weakly bisimilar**, written $\mathcal{C}_1 \approx \mathcal{C}_2$, iff there exists a weak bisimulation $\mathcal{R}$ containing $(\mathcal{C}_1, \mathcal{C}_2)$.

### 3.2 Supporting Lemmas

#### Lemma D1.1 (Live-Set Soundness & CFG Minimality)
*At every durable yield point $p$ resuming at basic block $b_{\text{res}}$ with yield result register $r$, let $\mathsf{frame\_locals}(p) = \mathsf{live\_in}^*(b_{\text{res}}) \setminus \{r\}$ be the least fixed point of backward liveness analysis over the workflow CFG. Then:*
1. *(Soundness)* Every variable $x$ read along any execution path from $b_{\text{res}}$ prior to being redefined belongs to $\mathsf{frame\_locals}(p) \cup \{r\}$.
2. *(Minimality)* Removing any variable $x \in \mathsf{frame\_locals}(p)$ admits a reachable CFG path from $b_{\text{res}}$ reading an uninitialized slot.

**Proof.** Standard dataflow fixed-point completeness over the finite CFG $(V, E)$: $\mathsf{live\_in}^*(b) = \mathsf{use}(b) \cup (\mathsf{live\_out}^*(b) \setminus \mathsf{def}(b))$ and $\mathsf{live\_out}^*(b) = \bigcup_{b' \in \mathsf{succ}(b)} \mathsf{live\_in}^*(b')$. Since the power set lattice $2^{\mathsf{Var}}$ is finite and the transfer function is monotone, Kleene iteration terminates at the unique least fixed point. Because `GSP2` serializes $\rho|_{\mathsf{frame\_locals}(p)}$ inside $\textsc{E-Tx-Commit}$ and restores it verbatim in $\textsc{E-Recover}$, the resumed environment $\rho'_{\text{live}}$ agrees with the pre-crash environment $\rho$ on every variable semantically observable from $b_{\text{res}}$ onward. $\blacksquare$

#### Lemma D1.2 (`parallel` Branch Ledger Confluence & Replay Idempotence)
*Consider a `parallel { b_1, ..., b_m }` scope $s$ with branch outcomes satisfying Laws `R1`–`R8` ($\iota(e_i) \sqsubseteq_{\text{id}} \mathsf{Reconcilable}$ for retryable/compensatable steps). Under any finite sequence of crashes and recoveries:*
1. *Every branch $b_i$ commits its terminal forward result to $B_{\text{branch}}(s, b_i)$ at most once.*
2. *If any branch settles to $\mathsf{Fail}$ or $\mathsf{Cancel}$, all sibling branches in $\mathsf{Running}$ transition monotonically to $\mathsf{Cancelling}$, and all sibling branches in $\mathsf{Committed}$ unwind their durable $S_{\text{comp}}$ stack in LIFO order to $\mathsf{Compensated}$.*
3. *The joined scope outcome equals $\bigsqcup_{i=1}^m o_i$ (Law R1), identically to a crash-free execution.*

**Proof.** By Lemma L1 ($\mathbf{I}_{\text{DAG}}$), each branch row in $B_{\text{branch}}(s, b_i)$ transitions monotonically through the acyclic DAG. A crash occurring *before* a branch's $\textsc{E-Tx-Commit}$ leaves the branch in $\mathsf{Running}$ at its previous `GSP2` checkpoint $\ell_{\text{bb}}$; because all external effects within durable branches are either `Db.tx` (atomically rolled back on crash) or `E2` outbox entries keyed by deterministic $\kappa_{\text{id}} = (\mathsf{tid}, \mathsf{wf}, \mathsf{ep}, \mathsf{scope}, b_i, \mathsf{step})$ (deduplicated by Theorem D4a), re-executing from $\ell_{\text{bb}}$ produces the exact same committed state and external effect. A crash occurring *after* $\textsc{E-Tx-Commit}$ sees $B_{\text{branch}}(s, b_i) \in \{\mathsf{Committed}, \mathsf{Failed}, \mathsf{Cancelled}, \mathsf{Compensated}, \mathsf{Halted}\}$, so $\textsc{E-Recover}$ skips the branch's forward execution entirely. Because $\sqcup_{\text{out}}$ is associative, commutative, and idempotent (ACI) on the total order $\mathsf{Ok} \sqsubseteq \mathsf{Fail} \sqsubseteq \mathsf{Cancel} \sqsubseteq \mathsf{Halt}$, the joined outcome is invariant to branch completion order and crash-restart timing. $\blacksquare$

#### Lemma D1.3 (`race` Single-Winner CAS & Mandatory Loser Drain)
*Consider a `race { b_1, ..., b_m }` scope $s$. Under any finite sequence of crashes and recoveries:*
1. *(Unique Winner)* At most one branch $w \in \{1, \dots, m\}$ ever transitions $B_{\text{scope}}(s).\mathsf{winner}$ from $\bot$ to $w$.
2. *(Crash-Persistent Drain)* If a crash occurs while $B_{\text{scope}}(s) = (\mathsf{Race}, \mathsf{DrainingLosers}, w, d_{\text{abs}})$, recovery resumes directly in $\mathsf{DrainingLosers}$ without re-electing a winner and without entering the parent continuation $k_w$ until every loser $j \neq w$ reaches $\{\mathsf{Cancelled}, \mathsf{Compensated}\}$.
3. *(Deadline Preservation)* If a `timeout(d)` branch is present, its absolute deadline $d_{\text{abs}} = t_{\text{create}} + d$ is persisted once in $B_{\text{scope}}(s)$ at scope creation and never reset on crash.
4. *(Law R1 `Halt` Dominance)* If any loser $j \neq w$ encounters $\mathsf{Halt}(h)$ during drain, $B_{\text{scope}}(s)$ transitions to $\mathsf{Halted}(h)$, overriding winner $w$ and freezing $S_{\text{comp}}$ (Law R7).

**Proof.** Winner election executes the atomic PostgreSQL CAS `UPDATE gift_cps_scopes SET winner = $w, state = 'DrainingLosers' WHERE scope_id = $s AND winner IS NULL RETURNING winner` inside $\textsc{E-Race-Win-CAS}$. By PostgreSQL row-level mutual exclusion (`FOR UPDATE` semantics on `UPDATE`), at most one branch observes `1` returned row; all competing branches observe `0` rows and immediately transition to $\mathsf{Cancelling}$. If the winning worker crashes *before* CAS commit, $\sigma_{\text{tx}}$ rolls back, `winner` remains $\bot$, and recovery cleanly re-races. If it crashes *after* CAS commit, $B_{\text{scope}}(s).\mathsf{winner} = w$ is durable in $L_{\text{GSP2}}$, so $\textsc{E-Recover}$ enters the drain loop for all $j \neq w$ with $B_{\text{branch}}(s,j) \notin \{\mathsf{Cancelled}, \mathsf{Compensated}\}$. By Lemma L1 ($\mathbf{I}_{\text{NoOrphan}}$), continuation $k_w$ executes iff all losers are terminal and none returned $\mathsf{Halt}$. $\blacksquare$

#### Lemma D1.4 (`compensate` LIFO Stack & Crash-Idempotent Rollback)
*Under Laws `R4` ($\iota(e_{\text{undo}}) \sqsubseteq_{\text{id}} \mathsf{Reconcilable}$), `R6` (deadline unmasking), and `R7` (LIFO unwind vs. `Halt` freeze), unwinding a durable compensation stack $S_{\text{comp}}(s) = [\mathsf{cf}_k, \dots, \mathsf{cf}_1]$ under arbitrary crashes executes each compensation frame in strict reverse order $k, k-1, \dots, 1$ with effective external multiplicity $1$.*

**Proof.** By induction on the number of frames $k$ in $S_{\text{comp}}(s)$ with $\mathsf{status} \neq \mathsf{Compensated}$. Consider the top un-tombstoned frame $\mathsf{cf}_i$ ($\mathsf{status} \in \{\mathsf{CommittedOk}, \mathsf{Compensating}\}$):
- If a crash occurs *before* $\mathsf{cf}_i$'s external compensation call is dispatched, $\mathsf{cf}_i$ remains at the top of $S_{\text{comp}}(s)$ and is dispatched upon recovery.
- If a crash occurs *after* the external compensation call is sent but *before* the atomic tombstone `UPDATE ... SET status = 'Compensated'` commits, recovery observes $\mathsf{cf}_i.\mathsf{status} = \mathsf{Compensating}$. By Law R4, $\iota(e_{\text{undo}}) \sqsubseteq_{\text{id}} \mathsf{Reconcilable}$, so either: (a) $\mathsf{cf}_i$ is `IdempotentE2` and re-dispatch with deterministic key $\kappa_{\text{comp}}(\mathsf{cf}_i.\mathsf{cid})$ is deduplicated by $\Delta_{\text{ext}}$ (Theorem D4a), or (b) $\mathsf{cf}_i$ is `ReconcilableE2` and recovery invokes `reconcile(client_ref)` first, retrying iff `NotFound`. In both cases, external effect multiplicity is exactly $1$.
- Once the atomic `CommittedOk/Compensating -> Compensated` tombstone commits, $\mathbf{I}_{\text{DAG}}$ guarantees $\mathsf{cf}_i$ is never re-executed, and the inductive step proceeds to $\mathsf{cf}_{i-1}$.
- By Law R6, forward timeout expiry cannot interrupt $\mathsf{cf}_i$; by Law R7, if any $\mathsf{cf}_i$ exhausts its rollback budget and escalates to $\mathsf{Halt}(h)$, the remaining stack $[\mathsf{cf}_{i-1}, \dots, \mathsf{cf}_1]$ is frozen identically in both $\mathcal{M}_{\text{ideal}}$ and $\mathcal{M}_{\text{crash}}$. $\blacksquare$

### 3.3 Theorem D1 (Statement & Complete Coinductive Proof)

#### Theorem D1 (`PersistedCps` Crash-Recovery Weak Bisimulation)
*Let $W$ be any well-typed Zone B durable workflow satisfying Recovery Algebra Laws `R1`–`R8` (with every external effect having idempotency rank $\sqsubseteq_{\text{id}} \mathsf{Reconcilable}$, or fail-closed `OpaqueNonIdempotentE2` obeying `AMBIGUOUS_HALT`), and acquiring all multi-entity row locks in canonical `(tenant_id, type_hash, entity_id)` ascending order. Let $\mathcal{C}_0 \in \mathcal{S}_{\text{ideal}} \cap \mathcal{S}_{\text{crash}}$ be its initial configuration. Then under any finite crash-restart adversary $\mathcal{A}_{\text{crash}}$ injecting crashes at arbitrary instruction, transaction, or yield boundaries:*
$$\mathcal{C}_0^{\text{ideal}} \;\approx\; \mathcal{C}_0^{\text{crash}}$$

#### Proof of Theorem D1

**Step 1: Construction of the Witness Bisimulation Relation $\mathcal{R}$.**  
For any configuration $\mathcal{C} = \langle e, \sigma, L_{\text{GSP2}}, \mathcal{O}_{\text{outbox}} \rangle$, define its **durable projection** $\pi_{\text{dur}}(\mathcal{C}) = (D_{\text{ent}}, F_{\text{cps}}^{\text{sem}}, B_{\text{ledger}}, S_{\text{comp}}, I_{\text{idem}}, \mathcal{E}_{\text{ext}}^{\text{dedup}})$, where:
- $F_{\text{cps}}^{\text{sem}}$ erases the monotonic fencing token $\tau_{\text{fence}}$ and volatile lease timestamps (retaining $(\ell_{\text{bb}}, \rho_{\text{live}}, \mathsf{ep}, \mathsf{tid})$),
- $\mathcal{E}_{\text{ext}}^{\text{dedup}}$ is the canonical deduplicated sequence of committed external effects (identifying duplicate `IdempotentE2` transmissions carrying the same $\kappa_{\text{id}}$).

Define $\mathcal{R} \subseteq \mathcal{S}_{\text{ideal}} \times \mathcal{S}_{\text{crash}}$ as the set of pairs $(\mathcal{C}_1, \mathcal{C}_2)$ satisfying:
1. **Durable-State Agreement:** $\pi_{\text{dur}}(\mathcal{C}_1) = \pi_{\text{dur}}(\mathcal{C}_2)$ (modulo in-flight uncommitted pure steps between the last committed `GSP2` checkpoint $\kappa$ and the next commit point).
2. **Control-State Correspondence:** Either:
   - *(Synchronized Active)* $\mathcal{C}_1$ and $\mathcal{C}_2$ are both active at basic blocks $\ell_1, \ell_2$ reachable via deterministic pure steps from the same committed `GSP2` checkpoint $\kappa = F_{\text{cps}}(\mathsf{wf})$, with $\rho_1|_{\mathsf{live}(\ell_1)}$ and $\rho_2|_{\mathsf{live}(\ell_2)}$ derived deterministically from $\kappa$ (by Lemma D1.1 and Law R8); **or**
   - *(Crashed-Stuttering)* $\mathcal{C}_2 = \langle \bot_{\text{crashed}}, \varnothing, L_{\text{GSP2}}, \mathcal{O}_{\text{outbox}} \rangle$, while $\mathcal{C}_1$ is at or deterministically pure-reachable from the exact committed checkpoint $F_{\text{cps}}(\mathsf{wf})$ stored in $L_{\text{GSP2}}$; **or**
   - *(Terminal)* Both $\mathcal{C}_1$ and $\mathcal{C}_2$ are in $\mathsf{Done}(o)$ with the exact same terminal outcome $o \in \mathcal{O}$.

Clearly $(\mathcal{C}_0^{\text{ideal}}, \mathcal{C}_0^{\text{crash}}) \in \mathcal{R}$. We verify that $\mathcal{R}$ is closed under both forward and backward simulation.

**Step 2: Forward Simulation ($\mathcal{C}_1 \xrightarrow{\lambda} \mathcal{C}'_1$ in $\mathcal{M}_{\text{ideal}}$).**  
Suppose $(\mathcal{C}_1, \mathcal{C}_2) \in \mathcal{R}$ and $\mathcal{C}_1 \xrightarrow{\lambda} \mathcal{C}'_1$.
- **Subcase 2.1 ($\mathcal{C}_2$ is Crashed):** First fire $\mathcal{C}_2 \xrightarrow{\mathsf{recover}} \mathcal{C}_2^{\text{rec}}$ (a silent transition $\in \Sigma_{\text{silent}}$). By $\mathbf{I}_{\text{MAC}}$, $\textsc{E-Recover}$ restores $(\ell_{\text{bb}}, \rho_{\text{live}})$ from $F_{\text{cps}}(\mathsf{wf})$ and reconciles any `DISPATCHING` outbox rows (Theorem D4a). By determinism of pure steps (Law R8) and Lemma D1.1, $\mathcal{C}_2^{\text{rec}}$ executes a finite sequence of $\tau$ steps $\mathcal{C}_2^{\text{rec}} \Longrightarrow \mathcal{C}_2^{\text{sync}}$ to reach the exact control point $\ell_1$ of $\mathcal{C}_1$, reducing to the Synchronized Active case.
- **Subcase 2.2 ($\lambda = \tau$ via $\textsc{E-Pure}$):** $\mathcal{C}_2$ matches with $\mathcal{C}_2 \xrightarrow{\tau} \mathcal{C}'_2$ (or stutters with $\Longrightarrow$ if $\mathcal{C}_2$ is already ahead within the same pure segment). Durable projections are unchanged, so $(\mathcal{C}'_1, \mathcal{C}'_2) \in \mathcal{R}$.
- **Subcase 2.3 ($\lambda = \mathsf{commit}(D'_{\text{ent}})$ via $\textsc{E-Tx-Commit}$):** Because $\mathcal{C}_2$ acquires locks in the exact same canonical `(tenant_id, type_hash, entity_id)` order (Theorem D2 guarantees zero deadlock), executes the exact same deterministic `core_m0` transition on identical $D_{\text{ent}}$, and commits with $f_{\text{held}} = \tau_{\text{fence}}(\mathsf{wf})$, $\mathcal{C}_2 \xRightarrow{\mathsf{commit}(D'_{\text{ent}})} \mathcal{C}'_2$ produces identical $D'_{\text{ent}}$, identical $F_{\text{cps}}^{\text{sem}}$, and identical `PENDING` outbox row $q'$. Thus $(\mathcal{C}'_1, \mathcal{C}'_2) \in \mathcal{R}$.
- **Subcase 2.4 (`parallel` / `race` / `compensate` / `Halt`):** By Lemmas D1.2, D1.3, and D1.4, $\mathcal{C}_2$ executes the matching Branch Ledger / `CompensateFrame` transition (producing the identical external action $\alpha$ or silent $\mathsf{ckpt}$), preserving $(\mathcal{C}'_1, \mathcal{C}'_2) \in \mathcal{R}$.

**Step 3: Backward Simulation ($\mathcal{C}_2 \xrightarrow{\lambda} \mathcal{C}'_2$ in $\mathcal{M}_{\text{crash}}$).**  
Suppose $(\mathcal{C}_1, \mathcal{C}_2) \in \mathcal{R}$ and $\mathcal{C}_2 \xrightarrow{\lambda} \mathcal{C}'_2$.
- **Subcase 3.1 ($\lambda = \mathsf{crash}$ via $\textsc{E-Crash}$):** $\mathsf{crash} \in \Sigma_{\text{silent}}$, so $\hat{\lambda} = \varepsilon$. Let $\mathcal{C}'_1 = \mathcal{C}_1$ (zero steps: $\mathcal{C}_1 \Longrightarrow \mathcal{C}_1$). Because $\textsc{E-Crash}$ wipes only volatile $\sigma$ and leaves $L_{\text{GSP2}}$ and $\mathcal{O}_{\text{outbox}}$ untouched, $\pi_{\text{dur}}(\mathcal{C}'_2) = \pi_{\text{dur}}(\mathcal{C}_2) = \pi_{\text{dur}}(\mathcal{C}_1)$, and $(\mathcal{C}_1, \mathcal{C}'_2)$ satisfies the Crashed-Stuttering clause of $\mathcal{R}$.
- **Subcase 3.2 ($\lambda = \mathsf{recover}$ via $\textsc{E-Recover}$):** $\mathsf{recover} \in \Sigma_{\text{silent}}$, so $\hat{\lambda} = \varepsilon$. $\mathcal{C}_1$ stutters ($\mathcal{C}_1 \Longrightarrow \mathcal{C}_1$). If $\textsc{E-Recover}$ performs `ReconcileDispatching` on an in-flight `DISPATCHING` outbox row $q$:
  - If $q$ had already been committed externally before the crash (recorded in $\Delta_{\text{ext}}$), `IdempotentE2` re-transmission or `ReconcilableE2` `reconcile()` returns the cached result without adding a new entry to $\mathcal{E}_{\text{ext}}^{\text{dedup}}$; $\mathcal{C}_1$ matches via its corresponding outbox ACK step.
  - If $q$ was `OpaqueNonIdempotentE2` and timed out in `DISPATCHING`, both $\mathcal{M}_{\text{crash}}$ and the adversarial-timeout trace of $\mathcal{M}_{\text{ideal}}$ transition to $\mathsf{AMBIGUOUS\_HALT}$ (Law R7 freeze).
  In all cases, $\mathcal{C}'_2$ resumes at $F_{\text{cps}}(\mathsf{wf})$ with $\pi_{\text{dur}}$ preserved, so $(\mathcal{C}_1, \mathcal{C}'_2) \in \mathcal{R}$.
- **Subcase 3.3 ($\lambda \in \{\tau, \mathsf{ckpt}, \mathsf{commit}(D'_{\text{ent}}), \mathsf{ext}(\dots), \mathsf{term}(o)\}$):**
  - If $\mathcal{C}_2$ is replaying pure steps *between* its recovered checkpoint $\kappa$ and $\mathcal{C}_1$'s current point $\ell_1$, $\mathcal{C}_1$ stutters ($\mathcal{C}_1 \Longrightarrow \mathcal{C}_1$) because pure replay emits only $\tau \in \Sigma_{\text{silent}}$ and converges deterministically to $\ell_1$ (Law R8).
  - Once synchronized at $\ell_1$, every commit, Branch Ledger step, compensation unwind, or external outbox effect in $\mathcal{C}_2$ is matched 1-for-1 by $\mathcal{C}_1$ via Lemmas D1.2–D1.4 and Theorem D4a, preserving $(\mathcal{C}'_1, \mathcal{C}'_2) \in \mathcal{R}$.

By coinduction, $\mathcal{R}$ is a weak bisimulation, hence $\mathcal{C}_0^{\text{ideal}} \approx \mathcal{C}_0^{\text{crash}}$. $\blacksquare$

#### Corollary D1.6 (Identical Committed External Effects & Final State)
*For every terminating execution of $W$ in $\mathcal{M}_{\text{crash}}$ with arbitrary finite crashes producing deduplicated external effect trace $\mathcal{E}_{\text{ext}}^{\text{dedup}}$, final committed database $D_{\text{ent}}$, and terminal outcome $o$, there exists a crash-free execution in $\mathcal{M}_{\text{ideal}}$ producing the exact same $(\mathcal{E}_{\text{ext}}^{\text{dedup}}, D_{\text{ent}}, o)$.*

---

## 4. Theorem D2: Deadlock Freedom under Canonical Lock Ordering

### 4.1 Global Lock Key Domain & Strict Total Order

#### Definition 4.1 (Canonical Global Lock Key)
Every lockable durable resource in Gift v1.0 — both `design` entity rows (`gift_entity_<D>`) and `GSP2` Branch Ledger scope/branch rows (`gift_cps_scopes`, `gift_cps_branches`) — is uniquely addressed by a **Canonical Lock Key**:
$$\mathcal{K} \;=\; \mathsf{TenantId} \times \mathsf{TypeHash} \times \mathsf{EntityId} \;=\; \{0,1\}^{128} \times \{0,1\}^{64} \times \{0,1\}^*$$
where:
- $\mathsf{TenantId}$ is the 16-byte canonical UUID representation,
- $\mathsf{TypeHash}(D) = \mathsf{u64\_be}\!\big(\mathcal{H}(\texttt{"GIFT:ENTITY:TYPE:V1\textbackslash 0"} \,\|\, \mathsf{utf8}(\mathsf{canonical\_path}(D)))[0..8]\big)$ (with reserved sentinel prefixes for `gift_cps_scopes` and `gift_cps_branches` strictly ordered per Doc 70 §2.4),
- $\mathsf{EntityId}$ is the canonical unsigned byte representation of the primary key.

Define the binary relation $\prec_{\text{lex}}$ on $\mathcal{K}$ as strict unsigned lexicographical order:
$$(t_1, h_1, e_1) \;\prec_{\text{lex}}\; (t_2, h_2, e_2) \;\iff\; (t_1 <_{128} t_2) \;\lor\; (t_1 = t_2 \land h_1 <_{64} h_2) \;\lor\; (t_1 = t_2 \land h_1 = h_2 \land e_1 <_{\text{bytes}} e_2)$$

#### Lemma D2.1 (Strict Total Order)
*$(\mathcal{K}, \prec_{\text{lex}})$ is a strict total order: irreflexive, asymmetric, transitive, and connected (trichotomous).*

**Proof.** Each component ordering ($<_{128}$, $<_{64}$, $<_{\text{bytes}}$) is a strict total order on its respective domain. The lexicographical product of finitely many strict total orders is itself a strict total order. $\blacksquare$

#### Lemma D2.2 (Static Entity Type Hash Injectivity)
*For any workspace admitted by `gift-check` (`P1.5`), the mapping $D \mapsto \mathsf{TypeHash}(D)$ is strictly injective over all persistent `design` types and system ledger tables.*

**Proof.** `P1.5` computes $\mathsf{TypeHash}(D)$ for all persistent `design` declarations in the workspace and statically rejects any collision with compile-time error `E-WIRE-ENTITY-HASH-COLLISION`. Consequently, distinct entity tables never share a `type_hash`, and distinct rows never share a `LockKey`. $\blacksquare$

### 4.2 Concurrent Transaction Wait-For Graph

#### Definition 4.2 (Dynamic Wait-For Graph $G_{\text{wait}}$)
At any execution instant $t$, let $\mathcal{T}(t)$ be the finite set of active `Db.tx` transactions. For each $T \in \mathcal{T}(t)$:
- Let $\mathsf{Held}(T, t) \subseteq \mathcal{K}$ be the set of row locks currently granted to $T$ (whether `FOR UPDATE` or `FOR SHARE`).
- Let $\mathsf{Req}(T, t) \in \mathcal{K} \cup \{\bot\}$ be the single lock key $T$ is currently blocked waiting to acquire (if any).

The **Wait-For Graph** $G_{\text{wait}}(t) = (\mathcal{T}(t), E(t))$ has a directed edge $T_i \to T_j \in E(t)$ iff:
$$\mathsf{Req}(T_i, t) = k \neq \bot \;\land\; k \in \mathsf{Held}(T_j, t) \;\land\; \mathsf{Conflicts}(\mathsf{mode}(T_i, k), \mathsf{mode}(T_j, k))$$
A **lock deadlock** occurs at time $t$ iff $G_{\text{wait}}(t)$ contains a directed cycle $T_1 \to T_2 \to \dots \to T_m \to T_1$ ($m \ge 2$).

#### Definition 4.3 (Canonical Lock Acquisition Protocol — `CLAP`)
Every Gift `Db.tx` transaction $T$ executes under `CLAP`:
1. **Static Key Hoisting & Deduplication:** `P1.5` synthesizes the pure key set $K_T = \{k_1, \dots, k_n\} \subseteq \mathcal{K}$ touched by $T$, deduplicates it, and sorts it strictly ascending: $k_1 \prec_{\text{lex}} k_2 \prec_{\text{lex}} \dots \prec_{\text{lex}} k_n$.
2. **Strict Ascending Acquisition:** $T$ acquires locks in strictly increasing $\prec_{\text{lex}}$ order (grouped into contiguous per-`type_hash` `SELECT ... ORDER BY entity_id ASC FOR UPDATE` batches executed in ascending `type_hash` order).
3. **No Mid-TX Backward Acquisition & `!CPS` Isolation:** By Law `R5` (`E-EFF-CPS-IN-NONCPS`), $T$ cannot suspend, spawn `parallel`/`race`, or invoke arbitrary dynamic sub-transactions that lock a key $k' \preceq_{\text{lex}} \max_{\prec_{\text{lex}}}(\mathsf{Held}(T, t))$.
4. **Atomic Release:** All locks in $\mathsf{Held}(T, t)$ are held until `COMMIT` or `ROLLBACK` (Strict Two-Phase Locking, S2PL), at which point all locks are released simultaneously.

### 4.3 Theorem D2 (Statement & Complete Proof)

#### Theorem D2 (Deadlock Freedom under Canonical Lock Ordering)
*Let $\mathcal{T}$ be any arbitrary set of concurrent Gift `Db.tx` transactions (within a single table, across multiple heterogeneous `design` tables, or interleaved with `GSP2` Branch Ledger transactions) executing under `CLAP`. Then for every reachable execution instant $t$, the wait-for graph $G_{\text{wait}}(t)$ is strictly acyclic (a DAG). Cyclic row-lock deadlocks (`SQLSTATE 40P01`) are mathematically impossible.*

#### Proof of Theorem D2

First, we establish the **Monotonic Lock-Request Invariant**:
$$\forall t,\; \forall T \in \mathcal{T}(t),\; \forall k_{\text{held}} \in \mathsf{Held}(T, t):\quad \mathsf{Req}(T, t) = k_{\text{req}} \neq \bot \implies k_{\text{held}} \prec_{\text{lex}} k_{\text{req}} \qquad (*)$$

*Proof of $(*)$:* By induction on the sequence of lock operations performed by $T$. Initially $\mathsf{Held}(T, 0) = \varnothing$, so $(*)$ holds vacuously. Whenever $T$ requests its next key $k_r$ from its sorted, deduplicated sequence $k_1 \prec_{\text{lex}} \dots \prec_{\text{lex}} k_n$, every key currently in $\mathsf{Held}(T, t)$ is some $k_j$ with $j < r$. By strict transitivity of $\prec_{\text{lex}}$ (Lemma D2.1), $k_j \prec_{\text{lex}} k_r$. (For batched `SELECT ... ORDER BY entity_id ASC FOR UPDATE` within a single table, PostgreSQL's `IndexScan` / `Sort` node feeds rows to `LockRows` in strictly ascending `entity_id` order, so every already-locked row in the batch precedes the currently blocked row in $<_{\text{bytes}}$, hence in $\prec_{\text{lex}}$.) Since $T$ never requests a key $\preceq_{\text{lex}}$ any held key and releases locks only at transaction termination, $(*)$ holds at all instants $t$.

Now suppose for contradiction that at some instant $t$, $G_{\text{wait}}(t)$ contains a directed cycle of length $m \ge 2$:
$$T_0 \to T_1 \to T_2 \to \dots \to T_{m-1} \to T_0$$
For each $i \in \{0, \dots, m-1\}$ (indices modulo $m$):
- The directed edge $T_i \to T_{i+1}$ implies there exists a lock key $k_i \in \mathcal{K}$ such that:
  $$k_i = \mathsf{Req}(T_i, t) \quad\text{and}\quad k_i \in \mathsf{Held}(T_{i+1}, t)$$
- Simultaneously, $T_{i+1}$ has outgoing edge $T_{i+1} \to T_{i+2}$, so $\mathsf{Req}(T_{i+1}, t) = k_{i+1} \neq \bot$.
- Applying the Monotonic Lock-Request Invariant $(*)$ to transaction $T_{i+1}$ with held lock $k_i \in \mathsf{Held}(T_{i+1}, t)$ and requested lock $k_{i+1} = \mathsf{Req}(T_{i+1}, t)$ yields:
  $$k_i \;\prec_{\text{lex}}\; k_{i+1} \qquad \forall i \in \{0, \dots, m-1\}$$

Chaining these $m$ strict inequalities around the cycle gives:
$$k_0 \;\prec_{\text{lex}}\; k_1 \;\prec_{\text{lex}}\; \dots \;\prec_{\text{lex}}\; k_{m-1} \;\prec_{\text{lex}}\; k_0$$
By transitivity of $\prec_{\text{lex}}$ (Lemma D2.1), we obtain:
$$k_0 \;\prec_{\text{lex}}\; k_0$$
which contradicts the irreflexivity of $\prec_{\text{lex}}$ (Lemma D2.1). Therefore, no cycle can exist in $G_{\text{wait}}(t)$ at any instant $t$. $\blacksquare$

#### Corollary D2.3 (Multi-Tenant & Branch Ledger Isolation)
*Because `tenant_id` is the primary (most significant) component of $\mathcal{K}$, transactions belonging to distinct tenants $t_1 \neq t_2$ operate on strictly disjoint intervals of $(\mathcal{K}, \prec_{\text{lex}})$ and have zero wait-for edges between them. Furthermore, because `gift_cps_scopes` and `gift_cps_branches` occupy fixed global `TypeHash` positions in $\mathcal{K}$, mixed entity + Branch Ledger transactions remain strictly deadlock-free.*

#### Proposition D2.4 (Honest Boundary — Contention & Lock Timeouts)
*Deadlock freedom guarantees acyclicity of $G_{\text{wait}}(t)$ (safety), not bounded wait latency under adversarial hot-key contention. Gift bounds wait-chain latency operationally via `SET LOCAL lock_timeout` (`gift.toml [limits.db]`) and breaks retry livelock via `ChaCha8Rng` full-jitter exponential backoff (Law `R8`).*

---

## 5. Theorem D3: Axiom A2 Cross-Epoch Migration Safety

### 5.1 Epoch Model, Stratified Schema Hash & 4-Tier Compatibility Lattice

#### Definition 5.1 (Workflow Epoch Specification)
A workflow compiled at Schema/Code Epoch $k \in \mathbb{N}$ is a tuple:
$$W_k \;=\; \big(\, \mathsf{CFG}_k,\; \mathsf{Ty}_k,\; \mathsf{States}_k,\; \Phi_k,\; \mathsf{CompReg}_k \,\big)$$
where:
- $\mathsf{CFG}_k = (V_k, E_k, Y_k)$ is the control-flow graph with durable yield cut-points $Y_k \subseteq V_k$ labeled by stable semantic tags `v_state` (never positional discriminants),
- $\mathsf{Ty}_k$ maps each yield point $p \in Y_k$ to its live-local record schema $\mathsf{LiveSchema}_k(p)$ with explicit `#N` wire field tags and monotonic tombstone set $\mathsf{Tomb}_k(p) \subseteq \mathbb{N}$ ($\mathsf{Tomb}_k \subseteq \mathsf{Tomb}_{k+1}$),
- $\mathsf{States}_k$ is the typestate transition graph of all `design` entities held in live locals,
- $\Phi_k$ is the conjunction of Zone A `spec` / `must` invariants statically certified by Wall 2 (`GFC1`) for Epoch $k$,
- $\mathsf{CompReg}_k$ is the immutable registry of compensation action decoders for Epoch $k$.

#### Definition 5.2 (Span-Free SCC-Stratified Schema Hash $H(W_k)$)
For every workflow $W_k$, its structural identity hash $H(W_k) \in \{0,1\}^{256}$ is computed deterministically via Tarjan SCC stratification over the call graph:
$$H(W_k) \;=\; \mathcal{H}\!\Big(\texttt{"GIFT:CPS:SCHEMA:V2\textbackslash 0"} \,\|\, \mathsf{sort}\big(\{(p, \mathsf{LiveSchema}_k(p), \mathsf{Tomb}_k(p))\}_{p \in Y_k}\big) \,\|\, \mathsf{Hash}(\mathsf{States}_k) \,\|\, \mathsf{Hash}(\Phi_k) \,\|\, \mathsf{SCC\_Children}(W_k)\Big)$$
Crucially, $H(W_k)$ is **span-free** (invariant to source line numbers, comments, and formatting) and **structurally complete** (any change to yield cuts, live-local types, `#N` tags, typestate edges, or `spec` invariants alters $H(W_k)$).

#### Definition 5.3 (Axiom A2 4-Tier Compatibility Lattice)
Given consecutive epochs $W_k$ and $W_{k+1}$, the compile-time classifier $\mathsf{Classify}(W_k, W_{k+1})$ assigns a unique compatibility tier in the linear lattice:
$$\mathsf{Identical} \;\sqsubset\; \mathsf{TierI\_AutoUpcast} \;\sqsubset\; \mathsf{TierII\_Lens} \;\sqsubset\; \mathsf{TierIII\_DrainCutover}$$
defined by:
1. **$\mathsf{Identical}$:** $H(W_k) = H(W_{k+1})$. Migration map $\mu_{k \to k+1} = \mathsf{id}$.
2. **$\mathsf{TierI\_AutoUpcast}$:** $Y_k = Y_{k+1}$, $\Phi_{k+1} \equiv \Phi_k$ on old domains, $\mathsf{States}_k \subseteq \mathsf{States}_{k+1}$ (additive states/edges only), and for every $p \in Y_k$, $\mathsf{LiveSchema}_{k+1}(p)$ differs from $\mathsf{LiveSchema}_k(p)$ strictly by trailing defaulted fields (`#[default]`) or unreachable new enum variants, with zero reused tombstoned `#N` tags. Migration map $\mu_{k \to k+1}$ is the compiler-synthesized total injection $\mathsf{Upcast}_{k \to k+1}$.
3. **$\mathsf{TierII\_Lens}$:** $Y_k = Y_{k+1}$ (identical control-flow yield cuts), but field types/layouts or `spec` invariants changed. Requires a user-supplied **pure, total** migration lens $\lambda_{k \to k+1} : \mathsf{LiveSchema}_k(p) \to \mathsf{LiveSchema}_{k+1}(p)$ statically verified by `gift-verify` (Zone A, zero `E2` effects) to satisfy:
   $$\forall \kappa \in \mathsf{Valid}(W_k).\quad \Phi_k(\kappa) \;\implies\; \Phi_{k+1}\!\big(\lambda_{k \to k+1}(\kappa)\big)$$
4. **$\mathsf{TierIII\_DrainCutover}$:** Yield cut-points $Y_k \neq Y_{k+1}$ (reordered/inserted/removed `E2` step), modified `compensate` structure, removed typestate nodes, or un-auto-liftable strengthened `must` invariants. Governed by:
   - **Bounded Version-Pinned Drain:** Epoch $k$ workers remain active for a finite configured `drain_ttl` ($0 < \mathsf{drain\_ttl} < \infty$) claiming exclusively $\mathsf{ep} = k$ frames, while Epoch $k+1$ workers handle new workflows ($\mathsf{ep} = k+1$).
   - **Mandatory `@epoch_cutover` for Long-Lived Workflows:** `gift-check` statically rejects any Tier III deploy if $W_k$ is marked `@long_lived` or contains a `sleep`/`await` with duration $> \mathsf{drain\_ttl}$ unless $W_{k+1}$ provides a total cutover handler:
     $$\gamma_{k \to k+1} : \mathsf{Frame}_k \to \mathsf{Upcast}(\kappa') \;\mid\; \mathsf{CompensateAndRestart} \;\mid\; \mathsf{Quarantine}(r)$$
     where the $\mathsf{Upcast}(\kappa')$ branch is guarded by a runtime/static `verify()` obligation proving $\Phi_{k+1}(\kappa')$.

#### Definition 5.4 (Rolling Cluster Epoch-Monotonicity Rule)
During a rolling upgrade from Epoch $k$ to Epoch $k+1$:
- Every worker advertises its supported epoch set $\mathsf{Supp}(w)$ in its L4 lease claim (`Epoch k` workers advertise $\{k\}$; `Epoch k+1` workers advertise $\{k, k+1\}$ for Tiers I–II, or $\{k+1\}$ during Tier III drain).
- **Strict Downward-Claim Prohibition:** An Epoch $k$ worker **never** claims a `GSP2` frame with $\kappa.\mathsf{ep} > k$.
- **Immutable Compensation Registry:** $\mathsf{CompReg}_{k+1} \supseteq \mathsf{CompReg}_k$ retains decoders for all active epochs until `gift migrate verify-contract` confirms zero live frames at Epoch $k$.

### 5.2 Theorem D3 (Statement & Complete Proof)

#### Theorem D3 (Axiom A2 Cross-Epoch Migration Safety)
*Let $W_k \to W_{k+1}$ be any rolling deployment admitted by `gift-check` and `gift-verify` under Axiom A2, and let $\kappa \in F_{\text{cps}}$ be any live, MAC-authenticated `GSP2` frame persisted under Epoch $k$ satisfying $\Phi_k(\kappa)$. Then:*
1. **(Safety — `spec` Invariant Preservation):** *Whenever $\kappa$ is resumed or cut over into Epoch $k+1$ as frame $\kappa'$, $\kappa'$ is well-typed in $W_{k+1}$ and satisfies $\Phi_{k+1}(\kappa')$.*
2. **(Progress — Zero-Stranding Guarantee):** *Within finite time bounded by $\mathsf{drain\_ttl}$ (or immediately in Tiers I–II), $\kappa$ transitions to either (a) a valid resumable Epoch $k+1$ frame $\kappa'$, (b) a clean terminal completion under Epoch $k$, (c) a Saga-compensated clean restart under Epoch $k+1$, or (d) an explicit operator-auditable $\mathsf{Quarantine}$ state. No live continuation is ever stranded in an undecodable or unresumable frame.*
3. **(Saga Continuity):** *If a workflow migrated from Epoch $k$ to $k+1$ subsequently fails or cancels, every previously committed `CompensateFrame` from Epoch $k$ remains decodable and executable in strict LIFO order.*

#### Proof of Theorem D3

We prove all three claims by case analysis over the 4-tier compatibility lattice $\mathsf{Classify}(W_k, W_{k+1})$.

**Part 1 (Invariant Preservation — Safety):**
- **Case $\mathsf{Identical}$:** $H(W_k) = H(W_{k+1})$. By collision resistance of $\mathcal{H}$, $\mathsf{CFG}_k = \mathsf{CFG}_{k+1}$, $\mathsf{Ty}_k = \mathsf{Ty}_{k+1}$, $\mathsf{States}_k = \mathsf{States}_{k+1}$, and $\Phi_k = \Phi_{k+1}$. Thus $\kappa' = \kappa$ trivially satisfies $\Phi_{k+1}(\kappa')$ and resumes at $\ell_{\text{bb}} \in Y_{k+1}$.
- **Case $\mathsf{TierI\_AutoUpcast}$:** Since $Y_k = Y_{k+1}$, $\ell_{\text{bb}} \in Y_{k+1}$ is valid. Every existing `#N` field tag in $\kappa$ has identical type and wire encoding in $\mathsf{LiveSchema}_{k+1}(\ell_{\text{bb}})$ (guaranteed by monotonic tombstones $\mathsf{Tomb}_k \subseteq \mathsf{Tomb}_{k+1}$), and every newly added field $f_{\text{new}}$ receives its statically verified default value $v_{\text{def}}$. Because $\mathsf{TierI\_AutoUpcast}$ requires $\Phi_{k+1}(\mathsf{Upcast}(\kappa)) \iff \Phi_k(\kappa)$ (verified at compile time), $\Phi_k(\kappa) \implies \Phi_{k+1}(\kappa')$.
- **Case $\mathsf{TierII\_Lens}$:** By Definition 5.3(3), the user-supplied lens $\lambda_{k \to k+1}$ is pure, total, and statically proved by `gift-verify` to satisfy $\forall \kappa.\, \Phi_k(\kappa) \implies \Phi_{k+1}(\lambda_{k \to k+1}(\kappa))$. Because $\kappa$ was persisted by a verified Epoch $k$ worker, $\Phi_k(\kappa)$ holds (Lemma L1 + Wall 2 soundness); therefore $\Phi_{k+1}(\lambda_{k \to k+1}(\kappa))$ holds unconditionally upon resume.
- **Case $\mathsf{TierIII\_DrainCutover}$:** During the drain window $[t_0, t_0 + \mathsf{drain\_ttl}]$, $\kappa$ is claimed exclusively by Epoch $k$ workers (Definition 5.4), where it executes under $W_k$ preserving $\Phi_k$. If $\kappa$ has not terminated at $t_0 + \mathsf{drain\_ttl}$, Epoch $k+1$ invokes the mandatory cutover function $\gamma_{k \to k+1}(\kappa)$:
  - If $\gamma_{k \to k+1}(\kappa) = \mathsf{Upcast}(\kappa')$, the `verify()` gate explicitly checks $\Phi_{k+1}(\kappa')$ before committing the Epoch $k+1$ frame; if `verify()` returns `false`, execution falls closed to $\mathsf{Quarantine}$.
  - If $\gamma_{k \to k+1}(\kappa) = \mathsf{CompensateAndRestart}$, the workflow unwinds its committed Epoch $k$ Saga stack via $\mathsf{CompReg}_{k+1}$ (Part 3) and initializes a fresh Epoch $k+1$ instance from $W_{k+1}$'s verified initial state satisfying $\Phi_{k+1}$.
  - If $\gamma_{k \to k+1}(\kappa) = \mathsf{Quarantine}(r)$, the frame is parked without mutating Epoch $k+1$ state, trivially preserving $\Phi_{k+1}$.

**Part 2 (Zero-Stranding Progress):**  
A continuation $\kappa$ could be stranded only if:
1. *(No compatible worker exists)* — Ruled out in Tiers I–II because Epoch $k+1$ workers directly decode and upcast Epoch $k$ frames in $O(1)$ without waiting for Epoch $k$ workers. Ruled out in Tier III because Epoch $k$ workers are retained for $\mathsf{drain\_ttl}$, and after $\mathsf{drain\_ttl}$ expires, any remaining frame is guaranteed to have a total handler $\gamma_{k \to k+1}$ statically enforced by `gift-check` (and for non-`@long_lived` workflows whose max sleep/await $\le \mathsf{drain\_ttl}$, every live frame reaches a yield/completion before $\mathsf{drain\_ttl}$ or is handled by the default cutover policy).
2. *(Wire decode failure / schema tag mismatch)* — Ruled out because `CpsTenantHeader` embeds $(\mathsf{ep}, H(W_k))$, `v_state` uses named tags rather than positional integers, and `#N` tombstones prevent wire tag reuse across epochs.
3. *(Epoch $k$ worker corrupting an Epoch $k+1$ frame)* — Ruled out by the Strict Downward-Claim Prohibition (Definition 5.4): Epoch $k$ workers execute `WHERE epoch <= $k` in their claim query and never touch $\mathsf{ep} = k+1$ frames.

By well-founded induction on the finite timer $\max(0, t_0 + \mathsf{drain\_ttl} - t)$, every parked frame exits Epoch $k$ into one of the four safe outcomes in finite time.

**Part 3 (Saga Compensation Continuity):**  
Every committed `CompensateFrame` stored in $S_{\text{comp}}$ is self-contained: $(\mathsf{comp\_id}, \mathsf{ep}_c, \mathsf{action\_id}, \mathsf{args\_cbor}, \mathsf{status})$. Because $\mathsf{CompReg}_{k+1} \supseteq \mathsf{CompReg}_k$ retains the Epoch $k$ decoder for $(\mathsf{ep}_c, \mathsf{action\_id})$ until `CONTRACT` verifies zero live frames at Epoch $k$, any rollback triggered after migration into Epoch $k+1$ decodes $\mathsf{args\_cbor}$ against its original Epoch $k$ schema and executes the exact Epoch $k$ compensation action in LIFO order. $\blacksquare$

---

## 6. Theorem D4: `E2` Outbox Exactly-Once & CALM Coordination Minimization

Theorem D4 has two complementary parts: **D4a** establishes the exact delivery guarantees of Gift's 3-tier transactional `E2` Outbox under network failures and zombie workers, while **D4b–D4c** establish the exact boundary between coordination-free monotonic queries and barrier-requiring non-monotonic updates under the CALM Theorem.

### 6.1 Part I: `E2` Outbox Effective Exactly-Once Semantics

#### Definition 6.1 (3-Tier `E2` Outbox Protocol)
Every external side effect $q \in \mathcal{Q}_{\text{out}}$ transitions through the finite automaton:
$$\mathsf{PENDING} \;\xrightarrow{\mathsf{claim}(f, t_{\text{exp}})}\; \mathsf{DISPATCHING}(f, t_{\text{exp}}) \;\xrightarrow{\mathsf{cas}(f)}\; \begin{cases} \mathsf{ACKED}(r) \\ \mathsf{CANCELLED} \\ \mathsf{AMBIGUOUS\_HALT} \end{cases}$$
subject to four protocol invariants:
1. **Single-TX Enqueue:** $q$ is inserted in state $\mathsf{PENDING}$ in the exact same PostgreSQL ACID transaction as the entity mutation $D'_{\text{ent}}$ and `GSP2` checkpoint $\kappa'$ ($\textsc{E-Tx-Commit}$).
2. **Pre-Send `DISPATCHING` Fsync & Monotonic Fence:** Before writing a single byte to an external network socket, the dispatcher atomically executes:
   $$\mathsf{Claim}(q) :\quad f_{\text{new}} \leftarrow \mathsf{next\_fence}(),\quad \mathsf{st}_{\text{out}}(q) \leftarrow \mathsf{DISPATCHING}(f_{\text{new}}, t_{\text{now}} + L)$$
   and tracks its local self-fence deadline on `CLOCK_BOOTTIME`:
   $$t_{\text{self\_fence}} \;=\; t_{\text{acq}} + \frac{L}{1 + \rho_{\max}} - \delta_{\text{guard}}$$
   where $\rho_{\max}$ is the maximum bounded clock drift rate and $\delta_{\text{guard}}$ is the safety guard margin.
3. **Fenced CAS Settlement:** Acknowledging delivery executes `UPDATE gift_outbox SET status = 'ACKED', resp = $r WHERE id = $q AND fence_token = $f_held`.
4. **Tier-Stratified `DISPATCHING` Lease-Expiry Recovery** (timed-out `DISPATCHING` rows are **never** blindly reset to `PENDING`):
   - **Tier 1 (`IdempotentE2`):** Transmits deterministic key $\kappa_{\text{id}} = \texttt{gft1:}\langle \mathsf{tid}, \mathsf{wf}, \mathsf{ep}, \mathsf{step}, \mathsf{group} \rangle$ plus $\mathcal{H}(\mathsf{payload})$. On lease expiry, a new worker claims $f' > f$ and retries with the exact same $\kappa_{\text{id}}$. The external endpoint satisfies the **Idempotency Contract**:
     $$\mathsf{Apply}_{\text{ext}}(\Delta, \kappa_{\text{id}}, \mathsf{op}) = \begin{cases} (\Delta, \Delta(\kappa_{\text{id}})) & \text{if } \kappa_{\text{id}} \in \mathrm{dom}(\Delta) \\ (\Delta[\kappa_{\text{id}} \mapsto r], r) & \text{if } \kappa_{\text{id}} \notin \mathrm{dom}(\Delta),\; r = \mathsf{Exec}(\mathsf{op}) \end{cases}$$
   - **Tier 2 (`ReconcilableE2`):** On lease expiry, the recovering worker claims $f' > f$ and **must** invoke $\mathsf{reconcile}(\kappa_{\text{id}})$ first; it executes $\mathsf{Exec}(\mathsf{op})$ iff $\mathsf{reconcile}(\kappa_{\text{id}}) = \mathsf{NotFound}$, and transitions directly to $\mathsf{ACKED}(r)$ if $\mathsf{Found}(r)$.
   - **Tier 3 (`OpaqueNonIdempotentE2`):** Neither idempotency key nor reconciliation query exists. On `DISPATCHING` lease expiry, the worker atomically transitions $q \mapsto \mathsf{AMBIGUOUS\_HALT}$ (escalating to `Halt`, Law R7).

#### Lemma D4.1 (At-Least-Once Delivery under Eventual Synchrony)
*Assume PostgreSQL durability and eventual partial synchrony (every live worker eventually communicates with the external counterparty for a bounded interval). Then for every `IdempotentE2` or `ReconcilableE2` outbox row $q$ whose workflow transaction committed in $\textsc{E-Tx-Commit}$ and was not cancelled, $q$ is eventually delivered to the external counterparty at least once ($\#_{\text{tx}}(q) \ge 1$) and transitions to $\mathsf{ACKED}$.*

**Proof.** By Single-TX Enqueue, $q$ exists in $\mathcal{Q}_{\text{out}}$ in state $\mathsf{PENDING}$ iff the originating transaction committed. While $q$ is in $\mathsf{PENDING}$ or expired $\mathsf{DISPATCHING}(f, t_{\text{exp}})$, fair worker scheduling eventually claims $q$ with $f' > f$. Under eventual partial synchrony, a claim interval eventually occurs without crash or partition, during which the socket write succeeds and the fenced CAS commits $\mathsf{ACKED}(r)$. $\blacksquare$

#### Lemma D4.2 (Fenced CAS Stale-Writer Exclusion)
*Let $w_1$ be a partitioned/paused worker holding fence token $f_1$, and $w_2$ be a recovering worker that claimed $q$ with $f_2 > f_1$ after lease expiry. Then $w_1$ can never overwrite $q$'s status in $\mathcal{Q}_{\text{out}}$ after $w_2$'s claim.*

**Proof.** Every settlement `UPDATE` includes the predicate `WHERE id = $q AND fence_token = $f_held`. Once $w_2$'s atomic claim commits, the stored column satisfies `fence_token = f_2 > f_1`. Because `fence_token` is strictly monotonically increasing, `fence_token = f_1` is permanently false for all future states, so $w_1$'s late CAS matches `0` rows and is cleanly rejected. $\blacksquare$

#### Theorem D4a (`E2` Outbox Effective Exactly-Once Equivalence)
*For every committed workflow outbox row $q$ with deterministic key $\kappa_{\text{id}}$, let $\#_{\text{eff}}(q)$ be the number of distinct state-mutating executions committed by the external counterparty:*
1. *If $q$ is **`IdempotentE2`**, then under arbitrary worker crashes, retries, and message duplications: $\#_{\text{eff}}(q) = 1$ (**Effective Exactly-Once**).*
2. *If $q$ is **`ReconcilableE2`**, then provided the counterparty's `reconcile` query is linearizable with its mutation log: $\#_{\text{eff}}(q) = 1$ (**Effective Exactly-Once**).*
3. *If $q$ is **`OpaqueNonIdempotentE2`**, then under arbitrary crashes and partitions: $\#_{\text{eff}}(q) \le 1$ (**Strict At-Most-Once**), with any ambiguous timeout terminating cleanly in $\mathsf{AMBIGUOUS\_HALT}$ rather than risking $\#_{\text{eff}}(q) \ge 2$.*

**Proof.**
1. *(`IdempotentE2`):* By Lemma D4.1, the counterparty receives at least one transmission carrying $\kappa_{\text{id}}$ ($\#_{\text{tx}}(q) \ge 1$), so by the Idempotency Contract $\kappa_{\text{id}}$ enters $\mathrm{dom}(\Delta_{\text{ext}})$ with $\mathsf{Exec}(\mathsf{op})$ invoked on the first arrival ($\#_{\text{eff}}(q) \ge 1$). For every subsequent duplicate arrival $2, \dots, m$ (whether from a crash-recovery retry or a late zombie worker $w_1$), $\kappa_{\text{id}} \in \mathrm{dom}(\Delta_{\text{ext}})$ holds, so $\mathsf{Apply}_{\text{ext}}$ returns the cached result $\Delta_{\text{ext}}(\kappa_{\text{id}})$ without re-executing $\mathsf{Exec}(\mathsf{op})$. Hence $\#_{\text{eff}}(q) = 1$.
2. *(`ReconcilableE2`):* Every retry after a `DISPATCHING` expiry executes $\mathsf{reconcile}(\kappa_{\text{id}})$ before any mutation attempt. Because `reconcile` is linearizable with the external log, if any prior attempt committed, $\mathsf{reconcile}$ returns $\mathsf{Found}(r)$ and suppresses re-execution ($\#_{\text{eff}}(q) \le 1$). Conversely, if no prior attempt committed, $\mathsf{reconcile}$ returns $\mathsf{NotFound}$ and the worker retries until commit (Lemma D4.1, $\#_{\text{eff}}(q) \ge 1$). Note that `CLOCK_BOOTTIME` self-fencing ($t_{\text{self\_fence}} < t_{\text{exp}}$) ensures a paused worker $w_1$ aborts locally before $w_2$ can claim $f_2 > f_1$ and call `reconcile` (within bounded clock skew $\rho_{\max}$). Hence $\#_{\text{eff}}(q) = 1$.
3. *(`OpaqueNonIdempotentE2`):* A worker writes to the external socket **only** after transitioning $q$ from $\mathsf{PENDING} \to \mathsf{DISPATCHING}(f_1)$. Because timed-out `DISPATCHING` rows **never** transition back to `PENDING` and instead transition strictly to $\mathsf{AMBIGUOUS\_HALT}$, at most one worker ever enters the socket-write branch for $q$. Therefore $\#_{\text{tx}}(q) \le 1$, which implies $\#_{\text{eff}}(q) \le 1$. (By the Two Generals impossibility theorem, no deterministic protocol over an unreliable network can achieve $\#_{\text{eff}}(q) = 1$ without an idempotency or reconciliation oracle; Gift's fail-closed `AMBIGUOUS_HALT` is therefore information-theoretically optimal.) $\blacksquare$

---

### 6.2 Part II: CALM Coordination Minimization

We formalize Gift's `std.calm` distributed stream and lattice semantics and prove both halves of the CALM correspondence: zero-coordination confluence for monotone queries and the necessity of an explicit epoch/lock fence for non-monotone updates.

#### Definition 6.2 (Join-Semilattice State Space & Distributed Execution)
A `std.calm` replicated state space is a bounded join-semilattice $(L, \sqcup, \bot)$ satisfying the **ACI axioms** for all $x, y, z \in L$:
- **Associativity:** $(x \sqcup y) \sqcup z = x \sqcup (y \sqcup z)$
- **Commutativity:** $x \sqcup y = y \sqcup x$
- **Idempotency:** $x \sqcup x = x$
- **Bottom Identity:** $x \sqcup \bot = x$

The induced partial order is $x \sqsubseteq_L y \iff x \sqcup y = y$. (Gift's sealed combinators `Max`, `Min`, `SetUnion`, `MapUnion`, `Product`, and `Lww` with total logical clock order are statically verified to satisfy ACI.)

Consider a network of $n$ replicas $R_1, \dots, R_n$ operating over an asynchronous network that may **arbitrarily reorder, delay, or duplicate** messages (modeled as a finite multiset of delta updates $\mathcal{M} = \{m_1, \dots, m_k\} \subseteq L$), with zero global locks or consensus rounds. Each replica $R_i$ initializes $s_i = \bot$ and updates $s_i \leftarrow s_i \sqcup m$ upon receiving any message $m \in \mathcal{M}$.

#### Definition 6.3 (Monotone vs. Non-Monotone Operations)
Let $(L, \sqsubseteq_L)$ and $(M, \sqsubseteq_M)$ be posets.
- A query $q : L \to M$ is **monotone** iff:
  $$\forall x, y \in L.\quad x \sqsubseteq_L y \;\implies\; q(x) \sqsubseteq_M q(y)$$
  (e.g., set membership $a \in S$, monotone threshold $\mathsf{sum}(S) \ge \theta$ for non-negative deltas, `Max`/`Min` lower/upper bounds).
- A query or state update $f : L \to M$ is **non-monotone** iff $\exists x, y \in L$ such that:
  $$x \sqsubseteq_L y \;\land\; f(x) \not\sqsubseteq_M f(y)$$
  (e.g., negation $a \notin S$, exact cardinality $|S| = c$, threshold-below $\mathsf{sum}(S) < \theta$, or conditional debit `if balance >= amt then balance -= amt`).

#### Theorem D4b (Zero-Coordination Confluence for Monotone Queries)
*Let $(L, \sqcup, \bot)$ be any ACI join-semilattice and $q : L \to M$ be any monotone query (or monotone threshold trigger `on_monotone_threshold` paired with an `IdempotentE2` action). Let $\pi_1, \pi_2$ be any two delivery schedules over the same finite set of delta messages $\mathcal{M} \subseteq L$ containing arbitrary reorderings and finite duplications (every $m \in \mathcal{M}$ delivered $\ge 1$ time). Then:*
1. *(Strong Eventual Convergence)* *Both schedules converge to the exact same unique state $s^* = \bigsqcup_{m \in \mathcal{M}} m$ with **zero** coordination barriers, locks, or consensus rounds.*
2. *(Monotone Stability / Zero Retraction)* *Along any prefix of delivery $s^{(0)} \sqsubseteq_L s^{(1)} \sqsubseteq_L \dots \sqsubseteq_L s^*$, the query output grows monotonically: $q(s^{(0)}) \sqsubseteq_M q(s^{(1)}) \sqsubseteq_M \dots \sqsubseteq_M q(s^*)$. In particular, for any monotone boolean predicate $P : L \to \{\mathsf{false} < \mathsf{true}\}$, once $P(s^{(t)}) = \mathsf{true}$ holds locally on any replica, $P(s^*) = \mathsf{true}$ holds globally forever without ever requiring a coordination check.*

**Proof.**
1. Let $\pi = (d_1, d_2, \dots, d_N)$ be any delivery sequence whose underlying support set is $\mathrm{supp}(\pi) = \mathcal{M}$. By induction on $N$ using Associativity, Commutativity, and Idempotency of $\sqcup$:
   - Every duplicate occurrence of $m$ collapses via $x \sqcup m \sqcup m = x \sqcup m$ (Idempotency + Associativity).
   - Any transposition of adjacent elements $(d_i, d_{i+1})$ leaves the join invariant via $d_i \sqcup d_{i+1} = d_{i+1} \sqcup d_i$ (Commutativity + Associativity).
   Since transpositions generate the symmetric group $S_{|\mathcal{M}|}$, the folded state $\bigsqcup_{j=1}^N d_j$ equals the unique least upper bound $s^* = \bigsqcup_{m \in \mathcal{M}} m$, independent of $\pi_1$ vs. $\pi_2$. Zero inter-replica coordination messages are required.
2. At every local delivery step $s^{(t+1)} = s^{(t)} \sqcup d_{t+1}$, we have $s^{(t)} \sqcup s^{(t+1)} = s^{(t)} \sqcup s^{(t)} \sqcup d_{t+1} = s^{(t)} \sqcup d_{t+1} = s^{(t+1)}$, hence $s^{(t)} \sqsubseteq_L s^{(t+1)}$. By monotonicity of $q$, $q(s^{(t)}) \sqsubseteq_M q(s^{(t+1)})$. For a monotone boolean predicate $P$, $P(s^{(t)}) = \mathsf{true}$ and $s^{(t)} \sqsubseteq_L s^*$ immediately implies $\mathsf{true} \le P(s^*)$, so $P(s^*) = \mathsf{true}$. Paired with `IdempotentE2` (Theorem D4a), triggering on $P(s^{(t)}) = \mathsf{true}$ is coordination-free and globally sound. $\blacksquare$

#### Theorem D4c (Necessity of Explicit Epoch/Lock Fence for Non-Monotone Operations)
*Let $f : L \to M$ be any non-monotone query or update (so $\exists x \sqsubseteq_L y$ with $f(x) \not\sqsubseteq_M f(y)$). Then:*
1. *(Impossibility without Coordination)* *No coordination-free distributed protocol over an asynchronous network with partitions can guarantee globally consistent (linearizable / confluent) evaluation of $f$.*
2. *(Sufficiency & Necessity of Gift's Explicit Fence)* *To evaluate $f$ soundly in Zone A, an explicit coordination barrier — specifically either `stream.seal(SealMode::Quorum(Q, d))` (producing `Sealed<T, GlobalExact>`, failing closed with `SealTimeout::Partitioned` on network partition) or a canonical `FOR UPDATE` epoch/lock fence in `Db.tx` — is both mathematically necessary and sufficient.*

**Proof.**
1. *(Partition Indistinguishability Reduction)* Suppose for contradiction that a coordination-free protocol $\Pi$ computes $f$ consistently across two replicas $R_1, R_2$ without blocking on network communication. Let $x, y \in L$ witness non-monotonicity: $x \sqsubseteq_L y$ and $f(x) \neq f(y)$ (specifically $f(x) \not\sqsubseteq_M f(y)$). Let $\delta = y$ so $x \sqcup \delta = y$. Construct two executions:
   - **Execution $E_1$ (No $\delta$):** Replica $R_1$ receives input $x$; replica $R_2$ receives nothing ($\bot$). Because $\Pi$ is coordination-free, $R_1$ must output $f(x)$ after a finite local step without waiting for messages from $R_2$.
   - **Execution $E_2$ (Partitioned $\delta$):** Replica $R_1$ receives input $x$, while replica $R_2$ receives input $\delta$, and the network link between $R_1$ and $R_2$ is partitioned until after $R_1$ outputs.
   To $R_1$, Execution $E_2$ is bit-for-bit indistinguishable from Execution $E_1$ prior to its output step. Therefore, $R_1$ outputs $f(x)$ in $E_2$ as well. When the partition heals, the true global join state is $s^* = x \sqcup \delta = y$, whose consistent value is $f(y)$. Since $f(x) \not\sqsubseteq_M f(y)$, $R_1$'s emitted output $f(x)$ violates consistency (and cannot be monotonically refined into $f(y)$). Contradiction.
2. *(Sufficiency of Gift's Barriers)*
   - **`SealMode::Quorum(Q, d)` (CP Barrier):** Every delta update is acknowledged by a write quorum $Q_w$ and `seal` reads from a read quorum $Q_r$ with $Q_r \cap Q_w \neq \varnothing$ at epoch $e_{\text{seal}}$, freezing acceptance of further epoch-$e_{\text{seal}}$ deltas before returning `Sealed<T, GlobalExact>`. Thus $R_1$ is guaranteed to observe $\delta$ (or fail closed with `SealTimeout::Partitioned` under a minority partition), eliminating the indistinguishable split.
   - **Canonical `FOR UPDATE` Epoch/Lock Fence (`Db.tx`):** Serializes all conflicting non-monotone reads/updates on key $k \in \mathcal{K}$ through the primary's single-writer lock order (Theorem D2), establishing a strict total order over all updates to $k$.
   - *(Honest AP Boundary for Zone B/C):* `SealMode::Watermark(epoch, grace, late_policy)` relaxes strict consistency to bounded-staleness `Sealed<T, WindowedApprox>` and is therefore statically confined by `gift-check` to Zones B/C, never permitted to guard Zone A `must` invariants or `E2` financial sinks. $\blacksquare$

---

## 7. Unified Proof Dependency Architecture, Honest Boundaries & Mechanization Map

### 7.1 Cross-Theorem Composition Graph

```text
  [Wall 2 GFC1 Soundness]          [Laws R1–R8 & Idempotency Lattice]
             │                                     │
             ▼                                     ▼
  [Theorem D3: Axiom A2] ◄────┐    ┌────► [Theorem D4a: E2 Outbox Exactly-Once]
   (Epoch k -> k+1 Safety)    │    │       (Fenced CAS + 3-Tier Deduplication)
             │                │    │               │
             └──────► [Theorem D1: PersistedCps] ◄─┘
                      (Weak Bisimulation ≈ under
                       Crash/Restart + Branch Ledger)
                                   ▲
                                   │
             ┌─────────────────────┴─────────────────────┐
             │                                           │
  [Theorem D2: Deadlock Freedom]             [Theorem D4b/c: CALM Lattice]
   (Canonical LockKey ≺_lex)                  (Monotone Free vs. Sealed Fence)
```

Every theorem in this document composes cleanly without circularity:
- **D2** guarantees that `Db.tx` commits inside **D1** never deadlock under arbitrary concurrent interleavings.
- **D4a** guarantees that `E2` outbox retries after $\textsc{E-Crash}$ inside **D1** preserve effective external multiplicity $1$ (or fail closed to `AMBIGUOUS_HALT`).
- **D3** guarantees that $\textsc{E-Recover}$ across rolling deployments ($k \to k+1$) preserves $\Phi_{k+1}$ and never strands a continuation, extending **D1** across epoch boundaries.
- **D4b/c** characterizes the exact subset of distributed computations that bypass **D2**'s lock fences safely, and proves that all remaining non-monotone computations require the explicit fences formalized in **D2** and `stream.seal`.

### 7.2 Honest Residual Risk Ledger (Constitution Law 11)

Formal proofs operate over explicitly stated mathematical models. The following physical/theoretical boundaries remain outside any software proof and are explicitly acknowledged:

| Boundary | Mathematical / Physical Limit | Gift v1.0 Engineering Mitigation |
| :--- | :--- | :--- |
| **External Oracle Honesty** | Mislabeling a non-idempotent third-party API as `IdempotentE2` breaks Theorem D4a's counterparty hypothesis. | Contract chaos tests (`pact_consumer`) + `std.reconcile` ledger auditing. |
| **Two Generals / Opaque E2** | No protocol can achieve exactly-once over an unreliable network without an idempotency/reconcile oracle. | Fail-closed `AMBIGUOUS_HALT` (Theorem D4a(3)) guarantees strict at-most-once (`<0.1%` incidence). |
| **CAP / FLP under Partitions** | Non-monotone Zone A operations cannot remain both available and linearizable during a minority partition (Theorem D4c). | Explicit `SealTimeout::Partitioned` return value; monotone bounds remain available. |
| **Clock Drift vs. Lease Fencing** | Unbounded OS/VM pause exceeding `CLOCK_BOOTTIME` drift assumptions could let a zombie worker send a late socket write before seeing its self-fence. | Storage-side `FencingToken` CAS (Lemma D4.2) + `IdempotentE2` deduplication / `ReconcilableE2` check. |
| **Hardware / OS / Postgres TCB** | Silent disk corruption, `fsync` lies, or Postgres MVCC bugs lie outside Gift's TCB. | `CRC32C` + keyed `BLAKE3` `GSP2` MACs + `SimRuntime` exhaustive yield-point DST (`YP-01`..`YP-12`). |

### 7.3 Mechanization Blueprint (Aligned with `Doc 83` Phase M3)

| Theorem | Primary Proof Assistant | Secondary Verification | Target Module (`Doc 83`) |
| :--- | :--- | :--- | :--- |
| **D1** (`PersistedCps` Weak Bisimulation) | **Iris / Rocq** (step-indexed coinductive bisimulation) | **TLA+** + `SimRuntime` DST (`YP-01`..`YP-12`) | `GiftConcurrency/PersistedCpsBisim.v` |
| **D2** (Canonical Lock-Order Deadlock Freedom) | **Lean 4** (strict total order + graph acyclicity) | **TLA+** bounded model check | `GiftDistributed/CanonicalLockOrder.lean` |
| **D3** (Axiom A2 Cross-Epoch Migration) | **Lean 4** (hash lattice + well-founded drain induction) | **TLA+** rolling $\{k, k+1\}$ cluster spec | `GiftDistributed/AxiomA2Migration.lean` |
| **D4a** (`E2` Outbox Exactly-Once) | **Iris / Rocq** (linearizability + fencing CAS) | **TLA+** + `SimRuntime` fault injection | `GiftConcurrency/OutboxLinearizability.v` |
| **D4b/c** (CALM Confluence & Fence Necessity) | **Lean 4** (ACI join-semilattice + partition reduction) | Static `gift-check` ACI verification | `GiftDistributed/CalmConfluence.lean` |
