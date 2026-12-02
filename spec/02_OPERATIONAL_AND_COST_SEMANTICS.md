> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/02_OPERATIONAL_AND_COST_SEMANTICS.md)

# Gift Core v1.0 — Operational, Cost, and Reuse Bisimulation Semantics

| Field | Value |
| :--- | :--- |
| **Document ID** | `GIFT-SPEC-02-OPERATIONAL-COST` |
| **Version** | `Gift Core v1.0` |
| **Status** | `Normative` |
| **Normative Language** | Key words `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, and `MAY` are interpreted per [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) and [RFC 8174](https://datatracker.ietf.org/doc/html/rfc8174). |

## 1. Scope and Semantic Separation Principle

This specification defines the dynamic semantics of **Gift Core v1.0** across four mutually exclusive, collectively exhaustive layers:
1. **Small-step and big-step operational semantics** over CBPV computations, Perceus-managed heaps, deterministic arithmetic traps, scoped effect handlers, and orthogonal `Outcome4` / `UnwindTier` exit unwinding with Head-Pinned `SuppressedCleanupRing<4>`.
2. **Cost-stepping semantics** integrating **Calf** (Cost-Aware Logical Framework; Niu et al., POPL 2022) and **AARA / RAML** (Automatic Amortized Resource Analysis; Hoffmann, Aehlig & Hofmann, TOPLAS 2012), strictly separating cooperative `Cancel` budgets from hard `Halt` budget violations.
3. **Perceus Functional-But-In-Place (FBIP) reuse cost-bisimulation** (Reinking et al., PLDI 2021), explicitly separating **value (observational) equivalence** from **cost equivalence** so that silent $O(N)$ copy-on-write regressions (`CowFallback`) are formally unprovable as cost-preserving transformations.
4. **Dynamic execution boundaries** for recovery combinators (`R1..R8`), structured concurrency nursery aggregation, CALM 3-tier execution, and `PersistedCPS` (`GSP2`) epoch transitions.

## 2. Runtime Configurations and Cost Monoid

### 2.1 Cost Monoid $(\mathbb{C}, \mathbf{0}, \oplus, \le_{\mathbb{C}})$

Every execution step accumulates a multi-dimensional deterministic cost vector $\kappa \in \mathbb{C} = \mathbb{N}^5$:

$$\kappa = (\kappa_{\text{steps}},\; \kappa_{\text{alloc}},\; \kappa_{\text{cow}},\; \kappa_{\text{stack}},\; \kappa_{\text{io}})$$

- $\kappa_{\text{steps}}$: abstract evaluation steps (deterministic `Op-Count`).
- $\kappa_{\text{alloc}}$: total newly allocated heap bytes.
- $\kappa_{\text{cow}}$: bytes copied via `CowFallback` (MUST remain $0$ under `never: CowClone` / $Z_A$).
- $\kappa_{\text{stack}}$: peak stack frame high-water mark in bytes (updated via $\max$, whereas all other components sum via $+$).
- $\kappa_{\text{io}}$: count of external `port` effect invocations.

Component-wise ordering $\kappa_1 \le_{\mathbb{C}} \kappa_2$ holds iff every component of $\kappa_1$ is $\le$ the corresponding component of $\kappa_2$.

### 2.2 Runtime Heap and Configuration

A runtime heap $\sigma : \mathrm{Loc} \rightharpoonup \mathrm{Obj}$ maps heap locations $\ell$ to header-tagged objects:

$$\mathrm{Obj} ::= \langle r \in \mathbb{Z},\; f \in [0, 2^{16}-1],\; \mathrm{tag},\; \vec{v} \rangle$$

where $r$ is the three-state monotonic Perceus `rc_word` and $f$ is `scoped_freeze_cnt` (formalized as an LTS in `03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md`). A **configuration** is a triple $\langle M, \sigma, \kappa \rangle$ where $M$ is a computation, $\sigma$ is the heap, and $\kappa \in \mathbb{C}$ is the accumulated cost.

An **evaluation context** $E$ enforces strict left-to-right deterministic call-by-value evaluation of sub-computations:

```bnf
E ::= [] | let x = E in M | E V | handle E with H | within B_res { E }
```

## 3. Small-Step Operational Semantics ($\langle M, \sigma, \kappa \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa' \rangle$)

Each small-step transition emits an observable trace label $\alpha \in \{\tau,\; \mathrm{eff}(\ell, V, V'),\; \mathrm{fault}(c),\; \mathrm{ct}(pc, \mathrm{op})\}$.

### 3.1 Core CBPV Reductions

$$\frac{}{\langle \mathrm{let}\;x = \mathrm{return}\;V\;\mathrm{in}\;M,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle M[V/x],\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{let}} \rangle} \;\textsc{(S-LetVal)}$$

$$\frac{}{\langle \mathrm{force}(\mathrm{thunk}(M)),\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle M,\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{force}} \rangle} \;\textsc{(S-Force)}$$

$$\frac{}{\langle (\lambda(x :_q A).\,M)\;V,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle M[V/x],\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{app}} \rangle} \;\textsc{(S-Beta)}$$

$$\frac{}{\langle \mathrm{let}\;\mathrm{box}_q(x) = \mathrm{box}_q(V)\;\mathrm{in}\;M,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle M[V/x],\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{unbox}} \rangle} \;\textsc{(S-Unbox)}$$

$$\frac{\langle M, \sigma, \kappa \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa' \rangle}{\langle E[M], \sigma, \kappa \rangle \xrightarrow{\alpha} \langle E[M'], \sigma', \kappa' \rangle} \;\textsc{(S-Ctx)}$$

### 3.2 Deterministic Arithmetic, `Outcome4` vs. `UnwindTier`, and `SuppressedCleanupRing<4>`

Let $\mathrm{op} \in \{+, -, \times, /, \%, \ll, \gg\}$ over fixed-width integer type $I_w$ or $U_w$. All overflow, zero-divisor, signed-minimum, shift-range, and bounds violations MUST step deterministically to $\mathrm{HALT}(c)$ with frozen `ArithFault` code $c \in \{\mathtt{0x0010}..\mathtt{0x0015}\}$:

$$\frac{\mathrm{eval}_w(\mathrm{op}, v_1, v_2) = \mathrm{Ok}(v)}{\langle v_1 \;\mathrm{op}_w\; v_2,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \mathrm{return}\;v,\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{alu}} \rangle} \;\textsc{(S-ArithOk)}$$

$$\frac{\mathrm{eval}_w(\mathrm{op}, v_1, v_2) = \mathrm{Err}(c) \qquad c \in \{\mathtt{0x0010}..\mathtt{0x0015}\}}{\langle v_1 \;\mathrm{op}_w\; v_2,\; \sigma,\; \kappa \rangle \xrightarrow{\mathrm{fault}(c)} \langle \mathrm{HALT}(c),\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{alu}} \rangle} \;\textsc{(S-ArithFault)}$$

Dynamic exits and static unwind mechanisms occupy strictly orthogonal axes:
- **Dynamic Exit Semilattice (`Outcome4`)**: 0-indexed $\mathrm{Ok}(0) \sqsubset \mathrm{Fail}(1) \sqsubset \mathrm{Cancel}(2) \sqsubset \mathrm{Halt}(3)$. `Halt` reasons include `ArithFault` (`0x0010..0x0015`), `HardBudgetViolation`, and `AmbiguousHalt` (for timed-out opaque non-idempotent external calls).
- **Static Unwind Tier (`UnwindTier`, 2-bit frame metadata)**:
  - `Strict (00, NoUnwind)`: No dynamic unwinding permitted; linear obligations MUST be consumed normally (`E-MEM-LINEAR-EARLY-EXIT`).
  - `Iso (01, TypedErr)`: LIFO cleanup on `Fail` paths only.
  - `Adj (10, BoundedAbort)`: LIFO cleanup on `Fail` and `Cancel` paths, including `BufLease` handover to `OrphanDmaTable` (`E-MEM-DMA-TIER-VIOLATION` if submitted outside `Adj`).
  - `HostPanic (11, Panic Firewall)`: Zone C FFI/host panic containment folding foreign panics into `Outcome4::Halt`.

During non-`Ok` LIFO unwinding (`S-OutcomeAbort`), secondary non-`Ok` cleanup failures are recorded in a fixed-size **Head-Pinned `SuppressedCleanupRing<4>`**:
1. The first 4 suppressed cleanup entries (`slots[0..4]`) are permanently pinned in oldest-first order; entry $i \ge 4$ MUST NOT overwrite `slots[0..4]` and instead saturating-increments `overflow_count: u32`.
2. Every suppressed entry updates `highest_suppressed = max_tag(highest_suppressed, entry.tag)`.
3. The effective unwind outcome escalates monotonically across all severity tiers ($\omega_{\text{eff}} = \max_{\sqsubseteq}(\omega, \omega_{\text{clean}})$), so a `Cancel` or `Halt` raised during `Fail` cleanup escalates the exit outcome, while `unwind_on_exit` MUST reject `Ok` as an input trigger.

$$\frac{\omega \in \{\mathrm{FAIL}(c), \mathrm{CANCEL}(c), \mathrm{HALT}(c)\} \qquad E \neq [] \qquad \text{LIFO cleanup } (\sigma, \rho) \Downarrow_{\text{clean}} (\sigma', \rho', \omega_{\text{clean}})}{\langle E[\omega],\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \max_{\sqsubseteq}(\omega, \omega_{\text{clean}}),\; \sigma',\; \kappa \oplus \mathbf{c}_{\text{unwind}} \rangle} \;\textsc{(S-OutcomeAbort)}$$

### 3.3 Algebraic Effect Handling, Nursery Join, and `CausalFrame` Deterministic Step

$$\frac{}{\langle \mathrm{handle}\;(\mathrm{return}\;V)\;\mathrm{with}\;H,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle H_{\text{ret}}(V),\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{ret}} \rangle} \;\textsc{(S-HandleRet)}$$

$$\frac{\ell \notin \mathrm{handled}(E) \qquad H(\ell) = \lambda(x, k).\,M_h}{\langle \mathrm{handle}\;E[\mathrm{perform}\;\ell(V)]\;\mathrm{with}\;H,\; \sigma,\; \kappa \rangle \xrightarrow{\mathrm{eff}(\ell, V, \cdot)} \langle M_h[V/x,\; (\lambda y.\,\mathrm{handle}\;E[\mathrm{return}\;y]\;\mathrm{with}\;H)/k],\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{hdl}} \rangle} \;\textsc{(S-HandleOp)}$$

Handler resumption multiplicity (`AbortOnly`, `TailResumptive`, `OneShot`, `MultiShot`) and non-reentrancy (`E-EFF-NON-REENTRANT`) are enforced statically before lowering: `TailResumptive` executes without allocating a CPS continuation frame, `MultiShot` is forbidden across live linear values (`E-EFF-LINEAR-MULTISHOT`), and handler discharge is strictly scoped to its lexical `handle` region.

At the structured concurrency runtime boundary, each Zone B/C task executes as a pure deterministic transition over a serializable `CausalFrame`:

$$\mathrm{step} : (\mathrm{CausalFrame},\; \mathrm{Event}) \longrightarrow (\mathrm{CausalFrame}',\; [\mathrm{EffectCmd}],\; \mathrm{Outcome4})$$

Given identical initial `GSP2` snapshot state and identical `GFTREC01` event sequence, any conforming implementation across all supported architectures MUST produce a bit-identical `CausalFrame'` and 32-byte `causal_hash_blake3`.

**Nursery Aggregation and Cancellation Preservation**:
1. **Endogenous vs. Exogenous Cancellation Rank**: Under `FailFast` / `CollectAll` / `RaceFirstOk`, nursery outcome joining uses the total rank `Halt (4) > ExogenousCancel (3) > Fail (2) > DerivedSiblingCancel (1) > Ok (0)`. A sibling cancellation derived solely from a peer's `Fail` (`SiblingFailed`) MUST be recorded in `SuppressedCleanupRing<4>` and MUST NOT overwrite the primary `Fail`.
2. **`Halt` Dominance Over Step Limits**: If a task completes with `Outcome4::Halt` on the same step that fuel or a deadline expires, `Halt` MUST be preserved rather than downgraded to `Cancel`.
3. **Cooperative `NoCancelRegion`**: Pending cancellation is deferred while `no_cancel_depth > 0`; once `no_cancel_depth == 0`, the task receives one cooperative cleanup poll with `cancel_requested = true` before forced termination.

### 3.4 Heap Allocation, Perceus `DropReuse`, and `CowFallback`

$$\frac{\ell \notin \mathrm{dom}(\sigma) \qquad s = \mathrm{sizeof}(c(\vec{v})) \qquad \sigma' = \sigma[\ell \mapsto \langle 1, 0, c, \vec{v} \rangle]}{\langle \mathrm{alloc}\;c(\vec{v}),\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \mathrm{return}\;\ell,\; \sigma',\; \kappa \oplus (1, s, 0, 0, 0) \rangle} \;\textsc{(S-Alloc)}$$

$$\frac{\sigma(\ell) = \langle 1, 0, c_{\text{old}}, \vec{v}_{\text{old}} \rangle \qquad \mathrm{sizeof}(c_{\text{old}}) = \mathrm{sizeof}(c_{\text{new}}) \qquad \sigma' = \sigma[\ell \mapsto \langle 1, 0, c_{\text{new}}, \vec{v}_{\text{new}} \rangle]}{\langle \mathrm{reuse}(\ell, c_{\text{new}}(\vec{v}_{\text{new}})),\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \mathrm{return}\;\ell,\; \sigma',\; \kappa \oplus (1, \mathbf{0}, \mathbf{0}, 0, 0) \rangle} \;\textsc{(S-ReuseHit)}$$

$$\frac{\sigma(\ell) = \langle r, f, c_{\text{old}}, \vec{v}_{\text{old}} \rangle \qquad (r \neq 1 \lor f > 0) \qquad \ell' \notin \mathrm{dom}(\sigma) \qquad s = \mathrm{sizeof}(c_{\text{new}}) \qquad \sigma' = \mathrm{dec}(\sigma, \ell)[\ell' \mapsto \langle 1, 0, c_{\text{new}}, \vec{v}_{\text{new}} \rangle]}{\langle \mathrm{reuse}(\ell, c_{\text{new}}(\vec{v}_{\text{new}})),\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \mathrm{return}\;\ell',\; \sigma',\; \kappa \oplus (1, s, s, 0, 0) \rangle} \;\textsc{(S-CowFallback)}$$

Notice the exact cost divergence between `S-ReuseHit` ($\Delta\kappa_{\text{alloc}} = 0, \Delta\kappa_{\text{cow}} = 0$) and `S-CowFallback` ($\Delta\kappa_{\text{alloc}} = s, \Delta\kappa_{\text{cow}} = s$). Under `never: CowClone` (mandatory in $Z_A$), the compiler MUST statically prove $r = 1 \land f = 0$ at every reuse site so that `S-CowFallback` is statically unreachable.

## 4. Big-Step Cost-Stepping Semantics (Calf + AARA / RAML)

### 4.1 Big-Step Evaluation Judgment and MECE Budget Partition

The big-step cost-instrumented judgment $\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle$ relates a computation $M$ and initial heap $\sigma$ to a terminal result $R \in \{\mathrm{return}\;V,\; \mathrm{FAIL}(c),\; \mathrm{CANCEL}(c),\; \mathrm{HALT}(c)\}$, final heap $\sigma'$, trace $\vec{\alpha}$, and exact total cost $\kappa \in \mathbb{C}$:

$$\frac{}{\langle \mathrm{return}\;V, \sigma \rangle \Downarrow^{\mathbf{0}}_{\epsilon} \langle \mathrm{return}\;V, \sigma \rangle} \;\textsc{(B-Ret)}$$

$$\frac{\langle M_1, \sigma \rangle \Downarrow^{\kappa_1}_{\vec{\alpha}_1} \langle \mathrm{return}\;V, \sigma_1 \rangle \qquad \langle M_2[V/x], \sigma_1 \rangle \Downarrow^{\kappa_2}_{\vec{\alpha}_2} \langle R, \sigma_2 \rangle}{\langle \mathrm{let}\;x = M_1\;\mathrm{in}\;M_2, \sigma \rangle \Downarrow^{\kappa_1 \oplus \kappa_2 \oplus \mathbf{c}_{\text{let}}}_{\vec{\alpha}_1 \cdot \vec{\alpha}_2} \langle R, \sigma_2 \rangle} \;\textsc{(B-Let)}$$

$$\frac{\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle \qquad \kappa \le_{\mathbb{C}} B_{\text{res}}}{\langle \mathrm{within}\;B_{\text{res}}\;\{M\}, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle} \;\textsc{(B-WithinOk)}$$

Budget exhaustion is partitioned strictly by enforcement mode so cooperative timeouts and hard safety traps never collide:

$$\frac{\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle \qquad \kappa \not\le_{\mathbb{C}} B_{\text{res}} \qquad \mathrm{mode}(B_{\text{res}}) = \mathrm{Cooperative}}{\langle \mathrm{within}\;B_{\text{res}}\;\{M\}, \sigma \rangle \Downarrow^{B_{\text{res}}}_{\vec{\alpha}} \langle \mathrm{CANCEL}(\mathtt{BUDGET}), \sigma' \rangle} \;\textsc{(B-WithinCancel)}$$

$$\frac{\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle \qquad \kappa \not\le_{\mathbb{C}} B_{\text{res}} \qquad \mathrm{mode}(B_{\text{res}}) = \mathrm{Hard}}{\langle \mathrm{within}\;B_{\text{res}}\;\{M\}, \sigma \rangle \Downarrow^{B_{\text{res}}}_{\vec{\alpha} \cdot \mathrm{fault}(\mathtt{BUDGET})} \langle \mathrm{HALT}(\mathtt{HardBudgetViolation}), \sigma' \rangle} \;\textsc{(B-WithinHalt)}$$

- **Cooperative `within` (`B-WithinCancel`)**: Zone B soft deadlines, task fuel quotas, and `Timeout` combinators (monotonic clocks only; wall-clock use is `E-TIME-WALL-IN-DEADLINE`) terminate with `Outcome4::Cancel`, allowing `Adj` cleanup.
- **Hard `within` (`B-WithinHalt`)**: Zone A statically bounded kernels, stack ceilings (`E-MEM-STACK-BOUND` / `E-MEM-STACK-OVERFLOW`), and hard VM sandbox limits terminate with `Outcome4::Halt(HardBudgetViolation)`.

**Proposition 4.1 (Small-Step / Big-Step Equivalence)**. *For any terminating computation $M$, $\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle$ iff $\langle M, \sigma, \mathbf{0} \rangle \xrightarrow{\vec{\alpha}}^{\ast} \langle R, \sigma', \kappa \rangle$.*

### 4.2 Calf Cost Monad (`Step_c`) and Phase Separation

Following **Calf** (Niu, Sterling, Grodin & Harper, POPL 2022), every cost-bearing computation is represented in the graded writer monad $\mathsf{Step}_c(M)$ carrying an explicit cost tick $c \in \mathbb{C}$:

- **Extensional (Value) Phase** ($\bigcirc$): Erases all `Step_c` ticks to verify functional correctness (extensional equality of values).
- **Intensional (Cost) Phase** ($\bullet$): Retains all `Step_c` ticks verbatim to verify upper bounds and cost-preserving optimizations.

Implementations MUST NOT erase `CostTick` (`op = 0x5A` in `GPQ-SSA`) or `PotentialShift` (`op = 0x5B`) during any optimization pass prior to cost verification.

### 4.3 AARA / RAML Binomial-Basis Potential Typing

To derive static polynomial resource bounds of degree $d \le 2$ without requiring user-written proof terms, Gift Core v1.0 adopts **Multivariate AARA** (Hoffmann, Aehlig & Hofmann, TOPLAS 2012) over the binomial basis $\left\{1,\; \binom{n}{1},\; \binom{n}{2}\right\}$.

Let $\Phi(\Gamma \mid \sigma)$ denote the total potential stored in context $\Gamma$ over heap $\sigma$, defined for an indexed container `Array<A, n>` or recursive list of length $n$ with potential annotation $\vec{p} = (p_0, p_1, p_2) \in \mathbb{Q}_{\ge 0}^3$ as:

$$\Phi(\vec{p}; n) \;=\; p_0 \binom{n}{0} + p_1 \binom{n}{1} + p_2 \binom{n}{2}$$

The AARA cost-annotated typing judgment $\Gamma;\; q \vdash_{\text{AARA}} M : (A;\; q')$ asserts that executing $M$ with constant initial potential $q$ plus context potential $\Phi(\Gamma \mid \sigma)$ pays for all runtime costs $\kappa$ and leaves at least $q' + \Phi(A \mid v, \sigma')$ remaining:

$$\frac{\Gamma_1;\; q \vdash_{\text{AARA}} M_1 : (A;\; q_1) \qquad \Gamma_2, x : A;\; q_1 \vdash_{\text{AARA}} M_2 : (B;\; q') \qquad \Gamma \bigvee (\Gamma_1, \Gamma_2)}{\Gamma;\; q \vdash_{\text{AARA}} \mathrm{let}\;x = M_1\;\mathrm{in}\;M_2 : (B;\; q')} \;\textsc{(AARA-Let)}$$

$$\frac{\Gamma;\; q - c \vdash_{\text{AARA}} M : (A;\; q') \qquad q \ge c}{\Gamma;\; q \vdash_{\text{AARA}} \mathsf{Step}_c(M) : (A;\; q')} \;\textsc{(AARA-Tick)}$$

$$\frac{\Gamma, h : A, t : \mathrm{List}^{\triangleleft(\vec{p})}\langle A \rangle;\; q + p_1 \vdash_{\text{AARA}} M_{\text{cons}} : (B;\; q') \qquad \Gamma;\; q \vdash_{\text{AARA}} M_{\text{nil}} : (B;\; q')}{\Gamma, xs : \mathrm{List}^{\vec{p}}\langle A \rangle;\; q \vdash_{\text{AARA}} \mathrm{match}\;xs\;\{\mathrm{nil} \Rightarrow M_{\text{nil}} \mid h::t \Rightarrow M_{\text{cons}}\} : (B;\; q')} \;\textsc{(AARA-MatchList)}$$

where the additive shift operator $\triangleleft(p_0, p_1, p_2) = (p_0, p_1 + p_2, p_2)$ encodes Pascal's identity $\binom{n+1}{k} = \binom{n}{k} + \binom{n}{k-1}$ linearly in the unknown coefficients $\vec{p}$.

**Theorem 4.2 (AARA Soundness — Normative Specification Target)** `[Target Assurance: T1 Abstract Model; T2 via GFC3-v1 Farkas Certificates]`.
*If $\Gamma;\; q \vdash_{\text{AARA}} M : (A;\; q')$ and $\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle \mathrm{return}\;V, \sigma' \rangle$, then:*

$$\kappa \;\le\; \Phi(\Gamma \mid \sigma) + q - \big(\Phi(A \mid V, \sigma') + q'\big)$$

**LP Inference, Wall 2 Verification, and Cost-Model Boundary**:
- **Precondition**: Polynomial-time LP inference holds for fixed degree $d \le 2$ over a fixed number of size-tracked variables using exact rational Simplex (no floating-point rounding in constraint satisfaction).
- **Certificate Export**: Wall 1 MUST export the dual Farkas witness (via `FARKAS_I256` / `RES_CONS` in `GFC3-v1 Raw`, audited by `E-GFC3-FARKAS-SIGN` and `E-GFC3-RES-CONS`) so Wall 2 verifies the potential inequality in linear time without embedding an LP solver in the TCB.
- **Boundary Outside Core AARA**: Non-polynomial (e.g., logarithmic or exponential) recurrences fall outside Core `A09-Core` and fail closed in $Z_A$ (`E-COST-BOUND-UNPROVABLE`). Physical wall-clock latency, cache-miss penalties, and OS scheduling jitter lie strictly outside $\mathbb{C}$ and MUST be bounded via target-specific WCET analysis or hardware watchdogs.

## 5. Perceus FBIP In-Place Reuse: Value Equivalence vs. Cost Bisimulation

### 5.1 Explicit Distinction Between Value Equivalence and Cost Equivalence

Proving that a memory-reuse or compiler optimization pass preserves **value equivalence** is strictly insufficient for systems and real-time guarantees: a pass that replaces an in-place update with an $O(N)$ deep copy (`CowFallback`) is observationally identical on values yet violates worst-case allocation and latency bounds.

Accordingly, Gift Core v1.0 defines two strictly distinct relations between a source configuration $s_1 = \langle M_1, \sigma_1, \kappa_1 \rangle$ and a transformed (Perceus-FBIP) configuration $s_2 = \langle M_2, \sigma_2, \kappa_2 \rangle$:

1. **Value (Observational) Equivalence ($\approx_{\text{val}}$)**:
   A relation $\mathcal{R}_{\text{val}}$ is a *weak value bisimulation* iff whenever $(s_1, s_2) \in \mathcal{R}_{\text{val}}$:
   - Any non-cost observable step $s_1 \xrightarrow{\alpha} s_1'$ is matched by $s_2 \xrightarrow{\hat{\alpha}}^{\ast} s_2'$ with $(s_1', s_2') \in \mathcal{R}_{\text{val}}$ (ignoring $\kappa_1, \kappa_2$), and symmetrically for $s_2 \xrightarrow{\alpha} s_2'$.
   - Terminal results agree up to heap isomorphism: $R_1 \cong_{\sigma_1,\sigma_2} R_2$.

2. **Cost-Bounded Bisimulation ($\preceq_{\text{cost}}$) and Exact Cost Bisimulation ($\approx_{\text{cost}}$)**:
   A relation $\mathcal{R}_{\text{cost}}$ is a *cost-improving bisimulation* (written $M_2 \preceq_{\text{cost}} M_1$) iff $\mathcal{R}_{\text{cost}}$ is a weak value bisimulation **and** for every matched execution prefix from initial heaps $\sigma_1 \cong \sigma_2$:
   $$\kappa_2.\mathrm{alloc} \;\le\; \kappa_1.\mathrm{alloc} \;\land\; \kappa_2.\mathrm{cow} \;\le\; \kappa_1.\mathrm{cow} \;\land\; \kappa_2.\mathrm{stack} \;\le\; \kappa_1.\mathrm{stack}$$
   Exact cost bisimulation ($M_2 \approx_{\text{cost}} M_1$) requires equality on every component of $\kappa$.

**Normative Prohibition**: A compiler proof or audit MUST NOT claim FBIP reuse soundness based solely on $\approx_{\text{val}}$ or one-way `ForwardSimulation` without cost accounting.

### 5.2 Perceus FBIP Cost-Bisimulation Specification

Let $\llbracket M \rrbracket_{\text{FBIP}}$ denote the output of the Perceus reference-counting and reuse-insertion pass (Reinking et al., PLDI 2021) applied to a well-typed $\lambda_{\text{GUA}}$ computation $M$.

**Specification 5.1 (Perceus FBIP Value & Cost Refinement)**.
*For every well-typed computation $\Gamma;\; \Phi;\; z;\; t;\; pc \vdash_{\text{comp}} M : F_{\varepsilon, t} A$:*
1. **Value Bisimulation**: $\llbracket M \rrbracket_{\text{FBIP}} \approx_{\text{val}} M$ (assuming deterministic evaluation order; forward simulation under deterministic target semantics implies backward simulation per Leroy, CACM 2009, §2.1).
2. **Garbage-Free Exact Accounting**: Every heap cell allocated during $\llbracket M \rrbracket_{\text{FBIP}}$ whose final liveness is unreachable from the return value $V$ and heap roots has its reference count decremented to $0$ and reclaimed before return (no memory leaks on normal or `Outcome4` unwind paths).
3. **Zero-Allocation FBIP Closure ($\Delta\text{Alloc} = 0$)**: If every matched constructor deallocation and allocation pair in $M$ satisfies static uniqueness $\mathcal{U}_{\text{eff}}(p) = \mathbf{Unique}_1$, equal slot size $\mathrm{sizeof}(c_{\text{old}}) = \mathrm{sizeof}(c_{\text{new}})$, and `scoped_freeze_cnt == 0`, then:
   $$\langle \llbracket M \rrbracket_{\text{FBIP}}, \sigma \rangle \Downarrow^{\kappa_{\text{FBIP}}}_{\vec{\alpha}} \langle R, \sigma' \rangle \implies \kappa_{\text{FBIP}}.\mathrm{alloc} = 0 \;\land\; \kappa_{\text{FBIP}}.\mathrm{cow} = 0$$
4. **AARA Upper-Bound Preservation**: Across all zones ($Z_A, Z_B, Z_C$), $\llbracket M \rrbracket_{\text{FBIP}} \preceq_{\text{cost}} M$, and total allocation cost satisfies $\kappa_{\text{FBIP}}.\mathrm{alloc} \le \Phi_{\text{AARA}}(\Gamma \mid \sigma) + q$.

### 5.3 Observability Symmetry for Reuse

For every `DropReuse` / `ReuseConstruct` site in `GPQ-SSA`, the compiler MUST emit a deterministic, `GFTSPAN1`-mapped projection classifying the site as either:
- `ReuseHit` (statically proven $r = 1 \land f = 0$; $\Delta\kappa_{\text{alloc}} = 0$), or
- `CowFallback(estimated_bytes)` (dynamic uniqueness check required; forbidden under `never: CowClone` with diagnostic `E-MEM-PROMOTE-FORBIDDEN`).

## 6. Dynamic Recovery, CALM Monotonicity, and `PersistedCPS` Transition Boundaries

1. **Recovery Combinators (`R1..R8`) at Runtime**: The six closed recovery combinators (`Retry`, `Timeout`, `Compensate`, `Fallback`, `CircuitBreaker`, `Bulkhead`) operate strictly over `Outcome4::Fail` and MUST pass `Cancel` and `Halt` through unaltered (`R3`). Under the reconciled 6-level idempotency order (`NonIdempotent < Reconcilable < Compensatable < KeyedIdempotent < NaturallyIdempotent < Pure`), an in-flight timeout on a `NonIdempotent` external call MUST escalate to `Outcome4::Halt(AmbiguousHalt)`, a `Reconcilable`/`Compensatable` call transitions to reconciliation or LIFO compensation, and `KeyedIdempotent`+ calls execute bounded backoff retries using epoch-pure, length-prefixed idempotency keys (`E-UPG-IDEMPOTENCY-EPOCH`).
2. **CALM 3-Tier Dynamic Coordination (`Tier 1 / Tier 2 / Tier 3`)**: `Tier 1` (`ZeroRttMonotone`) operations execute coordination-free; `Tier 2` (`ZeroRttEscrow`) operations accumulate debits cumulatively per `quota_id` within $\min(\text{local\_budget})$ and escalate to `Tier 3` (`CoordinationBarrier`) upon local escrow exhaustion.
3. **`PersistedCPS` (`GSP2`) Epoch Loading**: Resuming a persisted continuation across versions MUST classify the schema delta into `Compat` (`DirectNative` / `AdditiveDefaultLoad`), `Lens` (`VerifiedEpochLens` or `WasmDetBlueGreenDrain`), or `Break` (`RejectBreaking` for any tombstone reuse, dropped tombstone, self-contradictory tombstone, state-machine rename, or epoch regression). `Break` transitions MUST fail closed and MUST NOT be downgraded to `Lens`.

## 7. Failure Modes, Threat Model, and Non-Goals

1. **Dynamic Fragmentation & Allocator Overhead**: The cost component $\kappa_{\text{alloc}}$ measures exact logical object bytes requested from the allocator. Internal allocator fragmentation, OS page-fault latency, and hardware cache-miss cycles are outside $\mathbb{C}$ (hard physical boundary).
2. **Heterogeneous Reuse & Slot Matching**: Exact $O(1)$ in-place reuse (`S-ReuseHit`) requires $\mathrm{sizeof}(c_{\text{old}}) = \mathrm{sizeof}(c_{\text{new}})$ (or placement within the same size class). Cross-size-class reuse in $Z_A$ requires static DSA ILP slot packing; when ILP solver `rlimit` is exceeded, the compiler MUST fail closed in `--strict` mode rather than silently emitting `CowFallback`.
3. **Simulation vs. Bisimulation Honesty**: Abstract LTS forward-simulation lemmas (`T1`) do not constitute concrete backend bisimulation (`T3`). Until concrete instruction-level refinement is mechanized for each target ISA (`x86_64`, `AArch64`, `RV64IMAC`, `Wasm-Det`), cross-backend equivalence is audited empirically via 3-way bit-exact differential testing (`diff_oracle`) and `GFC3-v1` VC checking (`T2`).

## 8. Normative References

- **Hoffmann, J., Aehlig, K., & Hofmann, M.** (2012). *Multivariate Amortized Resource Analysis*. ACM TOPLAS 34(3).
- **Leroy, X.** (2009). *Formal Verification of a Realistic Compiler* (CompCert). Communications of the ACM 52(7).
- **Niu, Y., Sterling, J., Grodin, H., & Harper, R.** (2022). *A Cost-Aware Logical Framework* (Calf). POPL 2022.
- **Reinking, A., Xie, N., de Moura, L., & Leijen, D.** (2021). *Perceus: Garbage Free Reference Counting with Reuse*. PLDI 2021.
