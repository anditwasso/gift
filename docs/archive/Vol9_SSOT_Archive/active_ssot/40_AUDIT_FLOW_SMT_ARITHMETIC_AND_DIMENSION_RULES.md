# 40. Exhaustive Audit: Flow-Sensitive SMT Arithmetic, Refinement & Dimensional Calculus Rules (`Gift v1.0`)

> **Document ID:** `40_AUDIT_FLOW_SMT_ARITHMETIC_AND_DIMENSION_RULES.md`  
> **Milestone:** Milestone 36 — Ruthless Syntax, Typing & Semantic Rules Audit (Pure Design Only, Zero Rust Implementation)  
> **Triggering Challenge:** *"1. 接着全面优化极致。不实现 2. 只做了关键词审吗？语法呢？规则呢？"*  
> **Audited Primary Specs:** `29_PARETO_ZERO_BOILERPLATE_REFINEMENT_AND_ARITHMETIC.md`, `31_PARETO_DEPENDENT_DIMENSION_AND_UNITS_CALCULUS.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, `32_PARETO_IMPLICIT_CONSERVATION_AND_SPEC_SYNTHESIS.md`, `35_PARETO_FORMAL_POWER_FRONTIER_NONLINEAR_LIVENESS_CONCURRENCY.md`, `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md`, `APPENDIX_A_FROZEN_EBNF.ebnf`  
> **Constitutional Invariants Preserved:** `+0` Global Keywords (30 Frozen) · `0` `@` Attributes · `O(N)` Zero-Turbofish Parser · `+0` Runtime Bytes · **`+0` LOC Wall 2 TCB & `+0` New `GFC1 v2` Opcodes** (`{syn, sha2}` Closed Quarantine)

---

## 0. Executive Audit Verdict & 5 Closed M35 Cross-Doc Collisions

Milestone 35 achieved major surface ergonomics breakthroughs in Doc `29_` (flow-sensitive SMT-discharged plain `+`/`-`/`*`/`/`/`%`) and Doc `31_` (zero-keyword dimensional algebra + Presburger length-indexed types). However, a ruthless **rule-level and grammar-level adversarial audit** exposes **five concrete cross-document collisions and soundness hazards** that keyword-only auditing missed:

| # | Collision / Drift | Source Docs | Severity | M36 Locked Resolution |
| :-: | :--- | :--- | :---: | :--- |
| **1** | **Stale Path-Fact Leakage Across `PersistedCps` Yields & Loops (Collision B)** | `29_` §3.2, `36_` §2.6 | **Critical Soundness** | Formalized exact SSA **Gen/Kill/Join/Epoch-Bump Transfer Functions** (§1.2–§1.3): immutable `let` facts survive `PersistedCps` yields; `var` captures are rejected by MVS-2A (`E-MEM-VAR-ESCAPE`); `design` fields (`self.a`) bump state epoch $\mathrm{self}_e \to \mathrm{self}_{e+1}$ and **unconditionally kill** pre-yield field facts; loop `ModSet(L)` kills pre-loop facts unless inductively preserved. |
| **2** | **`Qty<D, S>` Arithmetic Surface Contradiction & Silent Precision Loss (Collision C)** | `29_` §2 vs `31_` §3.5 | **High Spec Drift** | Reconciled Doc `31_` with Doc `29_`: plain `Qty` `+`/`-` is Tier 1 SMT-discharged (`Qty<D, S>`, zero `! NumErr`), `+?`/`-?` is Tier 2 (`! Overflow`); `Decimal<S1> * Decimal<S2>` uses single-rounding `I256` (`0x08 EuclidScale`) and **bans silent precision loss** (`E-DIM-SILENT-PRECISION-LOSS`) & unrounded decimal `/` (`E-DIM-EXACT-DIV-IMPOSSIBLE`). |
| **3** | **Untagged `rounding_dust_eur: Decimal<8>` & Raw `Dimension<C>` Coherence (Collision C)** | `29_` §4.2, `31_` §3.2–3.3 | **Medium Soundness** | Locked nominal base-dimension wrapper `DimCurrency<C>` so `Money<C> ≡ Qty<DimCurrency<C>, C.SCALE>` injects cleanly into $\mathcal{B}$ with zero coherent-handle overlap, and typed `FxLeg.rounding_residual: Qty<DimCurrency<Dst>, 8>` to make cross-currency dust mixing unrepresentable. |
| **4** | **SSOT Drift in Diagnostic Codes & `GFC1 v2` Opcode Citations** | `17_`, `29_`, `32_`, `36_` vs `04_` | **High SSOT Drift** | Unified **`E-TYP-ARITH-UNPROVEN-OVERFLOW`** as canonical M36 code (retiring/aliasing `E-TYP-UNCHECKED-OVERFLOW`), and purged opcode typos (`0x05` in `36_` L137 $\to$ `0x06 Farkas`/`0x0B IntervalCert`; `0x07 NonNegMul` in `32_` L215 $\to$ `0x09 NonNegMul`). |
| **5** | **Frozen EBNF Grammar & Path Syntax Gaps** | `APPENDIX_A`, `29_`, `31_` | **Medium Grammar** | Patched `APPENDIX_A` `FnDecl` to include `WhenClause?` (`fn f<...>(...) -> T ! E with Eff when P { ... }`) without adding any keyword or breaking $O(N)$ LL(1) parsing; locked canonical dot syntax `C.SCALE` (banning Rust `C::SCALE`). |

---

## 1. Adversarial Collision B: Flow-Sensitive Path Facts $\Phi$ × `var` Mutation × Loops × `PersistedCps` Yields

### 1.1 Exact SSA Value Taxonomy & State-Epoch Model

In Gift v1.0, `P1.0` lowers every function and `on` handler into SSA-versioned `M0-ANF` before `P1.5` (Tier 1) and `P6` (Tier 2) extract path-condition contexts $\Phi$. Every runtime location referenced in $\Phi$ belongs to **exactly one of four disjoint syntactic storage classes**:

| Class | Symbol Form | Mutability | Survives `PersistedCps` Yield? | Survives Loop Header? |
| :--- | :--- | :--- | :--- | :--- |
| **1. Immutable `let` Local** | $x_0$ (single version) | Immutable | **Yes** (frozen by value in `GSP2` frame) | **Yes** (loop-invariant) |
| **2. Mutable `var` Local** | $x_k$ ($k \in \mathbb{N}$ SSA version) | Mutable within lexical frame | **Forbidden** (`E-MEM-VAR-ESCAPE` if live across yield) | **Only if** $x \notin \mathrm{ModSet}(L)$ or inductively preserved |
| **3. `design` Field / `Db` State** | $\mathrm{self}_e.f$ (epoch $e \in \mathbb{N}$, field $f$) | Mutable in `on`/`var self`; externally mutable across `PersistedCps` yield | **NO** (epoch bumps $e \to e+1$ at yield/`reenter`; **all** $\mathrm{self}_e.f$ facts killed) | **Only if** $f \notin \mathrm{ModSet}(L)$ or inductively preserved |
| **4. Collection / `Map` Projection** | $\mathrm{sel}(m_k, \kappa)$ | Mutable via `m[k] = v` / `insert` / `remove` | Same as enclosing `let`/`var`/`self_e` owner | **Only if** $m \notin \mathrm{ModSet}(L)$ or preserved via `0x13 MapRoW` |

**Definition (Path-Condition Context $\Phi$):**  
At any program point $p$, $\Phi(p)$ is a finite conjunction of SSA-indexed quantifier-free formulas over the decidable union theory $\mathcal{T}_{\text{Gift}} = \mathsf{QF\_LIA} \cup \mathsf{EUF} \cup \mathsf{MapAx} \cup \mathsf{EuclidScale}$, accompanied by an **active version map** $\rho : \text{Var} \cup \{\mathrm{self}\} \to \text{SSAId}$ mapping each source identifier to its current live SSA version (or state epoch).

---

### 1.2 Exact SSA Path-Fact Gen / Kill / Join Transfer Functions

For every statement or control-flow transition $s$, the dataflow transfer function $\mathcal{T}\llbracket s \rrbracket(\Phi, \rho) = (\Phi', \rho')$ is defined strictly by **Gen** (new facts on fresh SSA symbols) and **Kill** (dropping stale bindings from $\rho$ or invalidating projections). Because SSA symbols are immutable once minted, *historical* facts on dead versions $x_k$ remain logically true in $\Phi$ (useful for `old(x)` in `spec` postconditions), while **Kill** removes the source-name association $\rho(x) \mapsto x_k$ and binds $\rho'(x) \mapsto x_{k+1}$ so no downstream expression referencing source variable `x` can ever inherit an unproven bound from $x_k$.

#### 1. Immutable Binding (`let x: T = e`)
$$\rho' = \rho[x \mapsto x_0], \qquad \Phi' = \Phi \land (x_0 = \llbracket e \rrbracket_\rho) \land \mathrm{TypeInv}_T(x_0)$$
where $\mathrm{TypeInv}_T(x_0)$ injects $[\mathrm{MIN}_T, \mathrm{MAX}_T]$ plus any `type T = Base when P(self)` predicate $P(x_0)$.

#### 2. Mutable `var` Assignment (`x = e`)
$$\mathrm{Kill}(x = e) = \{ \rho(x) \}, \qquad \rho' = \rho[x \mapsto x_{k+1}]$$
$$\mathrm{Gen}(x = e) = \{ x_{k+1} = \llbracket e \rrbracket_\rho \land \mathrm{TypeInv}_T(x_{k+1}) \}$$
$$\Phi' = \Phi \land \mathrm{Gen}(x = e)$$
*Soundness:* Any pre-assignment fact such as $x_k \ge b_0$ remains attached solely to $x_k$; reading `x` after the assignment resolves to $\rho'(x) = x_{k+1}$, which has **zero** inheritance from $x_k$ unless implied by $x_{k+1} = \llbracket e \rrbracket_\rho$.

#### 3. Conditional Branch & Diverging-Branch Negation (`if c { B1 } else { B2 }`)
- Entry to `B1`: $(\Phi \land \llbracket c \rrbracket_\rho,\; \rho)$
- Entry to `B2`: $(\Phi \land \neg\llbracket c \rrbracket_\rho,\; \rho)$
- **Diverging-Branch Rule**: If `B1` terminates unconditionally in `fail`, `return`, `break`, or `continue` ($\mathrm{Exit}(B_1) = \bot$), then the post-`if` continuation receives:
  $$\Phi_{\text{after}} = \Phi \land \neg\llbracket c \rrbracket_\rho, \qquad \rho_{\text{after}} = \rho$$
  *(Example: `if src < amt { fail .InsufficientFunds }` immediately injects $\neg(\mathrm{src}_0 < \mathrm{amt}_0) \equiv \mathrm{src}_0 \ge \mathrm{amt}_0$ into every subsequent statement.)*

#### 4. CFG Join Point (`join(B1, B2)`)
When both branches converge with $(\Phi_1, \rho_1)$ and $(\Phi_2, \rho_2)$:
- For every variable $v$ with $\rho_1(v) = \rho_2(v)$, keep $\rho_{\text{join}}(v) = \rho_1(v)$ (facts survive unchanged).
- For every mutated variable $v$ with $\rho_1(v) = v_i \neq v_j = \rho_2(v)$, mint fresh $\phi$-symbol $v_m$ with $\rho_{\text{join}}(v) = v_m$:
  - **Tier 1 (`P1.5` Interval/IDL Join):** Computes exact sound **interval hull** $v_m \in [\min(l_1, l_2),\, \max(u_1, u_2)]$ and retains only predicates entailed by **both** branches ($\{ P \mid \Phi_1 \models P[v_i/v_m] \land \Phi_2 \models P[v_j/v_m] \}$).
  - **Tier 2 (`P6` Exact SMT Join):** Emits exact path-selector encoding $(p_{\text{br}} \implies (\Phi_1 \land v_m = v_i)) \land (\neg p_{\text{br}} \implies (\Phi_2 \land v_m = v_j))$, preserving relational facts across branches (e.g., `if flag { a = 10; b = 5 } else { a = 20; b = 15 }; let d = a - b`).

#### 5. `Map` / Collection Update (`m[k2] = v`) — Alias-Aware Conditional Kill
$$\rho' = \rho[m \mapsto m_{k+1}], \qquad \mathrm{Gen} = \{ m_{k+1} = \mathrm{store}(m_k, \llbracket k_2 \rrbracket_\rho, \llbracket v \rrbracket_\rho) \}$$
For any prior fact $P(\mathrm{sel}(m_k, \kappa_1))$ in $\Phi$:
- If $\Phi \models \kappa_1 \neq \llbracket k_2 \rrbracket_\rho$, then by `0x13 MapRoW`, $\mathrm{sel}(m_{k+1}, \kappa_1) = \mathrm{sel}(m_k, \kappa_1)$ and **$P$ SURVIVES** for $m_{k+1}[\kappa_1]$.
- If $\Phi \not\models \kappa_1 \neq \llbracket k_2 \rrbracket_\rho$, then $P$ is **KILLED** for $m_{k+1}[\kappa_1]$ (preventing map-aliasing unsoundness when `from == to`).

#### 6. Loops (`while c { B }` and `for i in lo..hi { B }`) — `ModSet(L)` Kill & Induction Filter
Let $\mathrm{ModSet}(L)$ be the exact set of all local `var` bindings and `design` fields assigned anywhere inside loop body $B$ (including transitively via `var self` helper calls).
- **At Loop Header $H$**:
  1. **Loop-Invariant Survival**: For every $v \notin \mathrm{ModSet}(L)$, $\rho_{\text{hdr}}(v) = \rho_{\text{pre}}(v)$. All pre-loop facts mentioning only $\notin \mathrm{ModSet}(L)$ **SURVIVE**.
  2. **Modified-Variable Kill**: For every $v \in \mathrm{ModSet}(L)$, mint fresh header SSA version $v_{\text{hdr}} = \phi(v_{\text{pre}}, v_{\text{back}})$ and set $\rho_{\text{hdr}}(v) = v_{\text{hdr}}$. **All pre-loop path facts mentioning $v_{\text{pre}}$ are KILLED for $v_{\text{hdr}}$** UNLESS they pass the **Inductive Preservation Filter**:
     - *(a) Canonical `for` Induction Axiom*: For `for i in lo..hi`, automatically inject $lo_0 \le i_{\text{hdr}} < hi_0$ inside $B$ (and $i_{\text{hdr}} \in [0, \mathrm{len}(v) - 1]$ for Zone A `for x in vec` auto-`BoundedFold`).
     - *(b) Tier 1 Monotonicity / Preservation Check (`<1 ms`)*: A pre-loop fact $P(v_{\text{pre}})$ is promoted to a loop invariant $P(v_{\text{hdr}})$ iff $\Phi_{\text{hdr}} \land \llbracket c \rrbracket \land P(v_{\text{hdr}}) \models_{\text{Tier1}} P(v_{\text{back}})$.
     - *(c) Tier 2 `Spacer` CHC Synthesis (`P6`)*: If Tier 1 cannot discharge a loop-body arithmetic VC, `P6` invokes Engine 3 (`z3`/`Spacer` CHC, Doc `35_`) to synthesize an inductive invariant $I(v_{\text{hdr}})$, which MUST be independently verified by Wall 2 (`0x06 Farkas` + `0x02 RUP`) for both base case and step case.
  3. **Loop Body Entry**: $\Phi_{\text{body}} = \Phi_{\text{hdr}} \land \llbracket c \rrbracket_{\rho_{\text{hdr}}}$.
  4. **Loop Exit**: $\Phi_{\text{exit}} = \Phi_{\text{hdr}} \land \neg\llbracket c \rrbracket_{\rho_{\text{hdr}}}$ (with $\rho_{\text{exit}} = \rho_{\text{hdr}}$; for `for i in lo..hi`, `i` goes out of scope).

#### 7. `PersistedCps` Yield & `reenter` Boundary — **State-Epoch Bump Rule (CRITICAL)**
Let $y$ be any resumable CPS suspension point (`Http.post(...)?`, `Events.await_*`, `sleep(...)`, `Retry`, `race`, or any effect call without `!CPS`) followed by resumption (and optional `D.reenter<S>(stale)`):
- **Kill Rule (Epoch Bump)**:
  1. **Design / `Db` State Epoch Bump**: Mint a **fresh, unconstrained state epoch** $\mathrm{self}_{e+1}$ and set $\rho'( \mathrm{self} ) = \mathrm{self}_{e+1}$ (and fresh epoch for every `Db`-loaded entity `ent`). **Every pre-yield path fact referencing $\mathrm{self}_e.f$ or $\mathrm{Db}_e$ is KILLED for $\mathrm{self}_{e+1}$!**
  2. **Mutable `var` Ban**: Any local `var x` live across $y$ is rejected outright by MVS-2A Pass `P2` with **`E-MEM-VAR-ESCAPE`** (Doc `17_` L1305) — a mutable local cannot cross a `PersistedCps` frame boundary.
- **Gen Rule (Post-Yield Re-Injection)**:
  1. **Immutable `let` Locals**: Every immutable `let x` live across $y$ is serialized verbatim into the `GSP2` (`BLAKE3`-authenticated) checkpoint frame; $\rho'(x) = \rho(x) = x_0$, so **all facts in $\Phi$ that mention ONLY immutable `let` symbols $\{x_0, y_0, \dots\}$ SURVIVE intact**.
  2. **Design `spec` Re-Injection on `reenter`**: Upon `let fresh = D.reenter<S>(stale)?`, `P1.0` injects ONLY:
     - Typestate tag equality ($\mathrm{state}(\mathrm{fresh}_{e+1}) = S$),
     - Field type refinements ($\mathrm{TypeInv}_{T_f}(\mathrm{fresh}_{e+1}.f)$), and
     - `Proven` `design` `spec` invariants ($\mathrm{SpecInv}_D(\mathrm{fresh}_{e+1})$).
     No pre-yield branch guard (`if self.a >= self.b`) is EVER re-injected onto $\mathrm{fresh}_{e+1}$!

---

### 1.3 Adversarial Attack Matrix: `if a >= b { Http.post(...)?; let x = a - b }`

Applying the exact transfer functions of §1.2 to the canonical hostile attack pattern:

```gift
if a >= b {
  Http.post(url, payload)?   // <-- PersistedCps suspension point (GSP2 yield)
  let x = a - b              // <-- Is `a >= b` STILL sound here?!
}
```

| Attack Scenario | Storage Class of `a`, `b` | Transfer Function Action | Path Fact `a >= b` Status | Compiler Outcome & Soundness Proof |
| :--- | :--- | :--- | :---: | :--- |
| **Attack B.1: Pure `let` Locals** | `let a: U64`, `let b: U64` | `GSP2` snapshots `(a_0, b_0)` by value; $\rho'(a)=a_0, \rho'(b)=b_0$. | **SURVIVES** | **ACCEPTED (`Proven`)** — `a_0, b_0` are immutable values sealed in the `BLAKE3`-authenticated `GSP2` frame; `a_0 - b_0 >= 0` holds by 1-step `0x06 Farkas`. |
| **Attack B.2: Mutable `var` Local Across Yield** | `var a: U64` live across `Http.post(...)?` | MVS-2A `P2` checks live-across-yield set against `var` locals. | **REJECTED** | **COMPILE ERROR (`E-MEM-VAR-ESCAPE`)** — mutable `var` cannot be held live across a `PersistedCps` yield. Fix: bind `let a_snap = a` before yield (reduces to B.1). |
| **Attack B.3: `design` Field (`self.a`, `self.b`) Across Yield + `reenter`** | `self.a: U64`, `self.b: U64` on `design D in Db` | Yield decays `self` to `StaleView<D<S>>`; `reenter` mints $\mathrm{self}_{e+1}$. | **KILLED** | **COMPILE ERROR (`E-TYP-ARITH-UNPROVEN-OVERFLOW`)** — another actor could have debited `self.a` while parked! Counterexample: `self_{e+1}.a = 0, self_{e+1}.b = 1`. Quick-Fix: re-guard `if fresh.a < fresh.b { fail ... }` or use `-?`. |
| **Attack B.4: Pre-Loop Guard + `var` Mutation Inside `while`** | `if a >= b { while cond { a = a - 1; let x = a - b } }` | $a \in \mathrm{ModSet}(L) \implies a_{\text{hdr}} = \phi(a_0, a_{\text{back}})$; $a_{\text{hdr}} \ge b_0$ NOT inductively preserved. | **KILLED** | **COMPILE ERROR (`E-TYP-ARITH-UNPROVEN-OVERFLOW`)** — `a >= b` killed at header; counterexample on iteration 2 (`a = b - 1`). Quick-Fix: guard inside loop `while cond && a > b` or use `-?`. |
| **Attack B.5: Loop-Invariant `a` + Canonical `for b in 0..a`** | `let a: U64` ($\notin \mathrm{ModSet}(L)$), `for b in 0..a` | $a_0$ survives; canonical `for` axiom injects $0 \le b_{\text{hdr}} < a_0$. | **SURVIVES** | **ACCEPTED (`Proven`)** — `a_0 - b_{\text{hdr}} >= 1` discharged in `<0.1 ms` by Tier 1 `0x06 Farkas`. |
| **Attack B.6: Map Aliasing (`m[k1] >= amt` then `m[k2] = ...` then `m[k1] - amt`)** | `var m: Map<Id, U64>` without `k1 != k2` | `m[k2] = v` mints $m_1 = \mathrm{store}(m_0, k_2, v)$; $\Phi \not\models k_1 \neq k_2$. | **KILLED** | **COMPILE ERROR (`E-TYP-ARITH-UNPROVEN-OVERFLOW`)** — counterexample sets `k1 == k2` and `v = 0`. Adding `when k1 != k2` restores survival via `0x13 MapRoW`. |

> **Theorem B.1 (Non-Leakage Soundness Across Yields and Loops):**  
> Under transfer functions §1.2, for every reachable dynamic trace $\sigma_0 \to^* \sigma_p$ arriving at program point $p$ (including arbitrary interleavings of concurrent actors during `PersistedCps` parked states and arbitrary loop iterations), the concrete store $\sigma_p$ satisfies $\Phi(p)$ under the active version map $\rho(p)$:
> $$\forall \sigma_p \in \mathrm{Reach}(p).\quad \sigma_p \models_{\rho(p)} \Phi(p)$$
> *Proof Sketch:* By induction on trace length. Pure `let` frames are content-addressed in `GSP2` (`BLAKE3`) and cannot be mutated while parked; `var` locals cannot cross yields (`E-MEM-VAR-ESCAPE`); `self` / `Db` state reads after a yield bind to a fresh epoch $\mathrm{self}_{e+1}$ whose only assumed facts are the design's inductively `Proven` `spec` invariants (preserved by every committed transition of every actor); loop headers kill all facts on $\mathrm{ModSet}(L)$ except those proven inductive (base + step). $\square$

---

### 1.4 Exact `0x0B IntervalCert` Certificate Emission & Wall 2 Checking (`+0 LOC` Wall 2 TCB)

Doc `04_WALL2_WIRE_CRYPTO_REGISTRY.md` already locks the closed `GFC1 v2` opcode set (`0x01..0x0B`, `0x10..0x19`). Arithmetic discharge never invents a new opcode or adds a single line of Wall 2 TCB; instead, Wall 1 routes each arithmetic VC to the cheapest exact existing opcode:

| Arithmetic Obligation Shape | Wall 1 Engine & Proof Source | Emitted `GFC1 v2` Opcode(s) | Wall 2 Verification Cost |
| :--- | :--- | :--- | :--- |
| Linear bounds (`a + b`, `a - b`, `i + 1`, `K <= N`, `src - amt`) | Engine 1 (`P1.5` SPFA) or Engine 2 (`cvc5` Alethe `QF_LIA` `la_generic`) | **`0x06 Farkas`** (exact `I256` LCM integer weights) + `0x01 Input` + `0x02 Rup` | $O(\text{terms})$ checked `I256` (`<10 µs`) |
| Bitwidth / narrow-integer widening (`U8 + U8` in `U16`, bitmask `x & 0xFF`, shift bounds) | Engine 1 (`P1.5` Interval) or Engine 2 (`cvc5` Alethe `QF_BV` $\to$ linear/box bounds) | **`0x06 Farkas`** (when affine) or **`0x0B IntervalCert`** (rational box enclosure) | $O(1)$–$O(|e|)$ checked `I256`/`BigRat` |
| Bounded products & quotients (`qty * price`, `a / b` with $b \in [l, u], 0 \notin [l, u]$) | Engine 1 (Interval) or Engine 4 (`PolyCone` / `IntervalCert`) | **`0x09 NonNegMul`** (bilinear) or **`0x0B IntervalCert`** (general bounded box / division) | $O(\text{leaves} \cdot |e|)$ exact `BigRat` |
| Fixed-point `Decimal<S>` / `Money<C>` / `FxQuote` / `Qty` scaling | Engine 1 / Engine 2 (`cvc5` Alethe) | **`0x08 EuclidScale`** + **`0x06 Farkas`** | $O(1)$ checked `I256` |
| Collection / `Map` sum-bounded addition (`dst + amt <= sum`) | Engine 2 (`cvc5`) + Ground Axioms | **`0x15 MapDelta`** + **`0x13 MapRoW`** + **`0x06 Farkas`** | $O(1)$ ground axiom + `I256` |

#### Exact `0x0B IntervalCert` Emission & Deterministic Wall 2 Verification Protocol

When an arithmetic expression $e(x_1, \dots, x_n)$ on bounded numeric type $\tau$ (with domain $[\mathrm{MIN}_\tau, \mathrm{MAX}_\tau]$) involves bounded multiplication, division, mixed-width bitmask intervals, or rational scaling where linear `0x06 Farkas` alone is insufficient, Wall 1 emits an existing **`0x0B IntervalCert`** proof step:

1. **Wall 1 Emission (Untrusted):**
   - Extracts sound closed rational intervals $B_0 = \prod_{i=1}^{n} [l_i, u_i] \subseteq \mathbb{Q}^n$ from active path facts $\Phi(p)$ (each endpoint $x_i \ge l_i$ and $x_i \le u_i$ is justified by an `0x01 Input` or `0x06 Farkas` antecedent step ID in the `GFC1 v2` DAG).
   - Evaluates exact rational interval arithmetic (or recursively bisects $B_0$ into a finite binary covering tree of sub-boxes $\{B_1, \dots, B_m\}$ up to `[limits.arith_discharge].max_interval_splits` — Class 2 configurable, zero magic limits) until every leaf $B_j$ satisfies:
     $$\mathcal{I}_{\mathbb{Q}}\llbracket e \rrbracket(B_j) = [L_j, U_j] \subseteq [\mathrm{MIN}_\tau, \mathrm{MAX}_\tau]$$
     (and for division $e_1 / e_2$, additionally $0 \notin \mathcal{I}_{\mathbb{Q}}\llbracket e_2 \rrbracket(B_j)$, plus for signed `/`/`%`, $\neg(\mathrm{MIN}_\tau \in \mathcal{I}_{\mathbb{Q}}\llbracket e_1 \rrbracket(B_j) \land -1 \in \mathcal{I}_{\mathbb{Q}}\llbracket e_2 \rrbracket(B_j))$).
   - Serializes the exact `(antecedent_box_ids, subdivision_tree, expr_ast_ref)` payload under existing opcode `0x0B`.

2. **Wall 2 Checking (`gift-verifier`, `+0 LOC` TCB, `{syn, sha2}` only):**
   - **Gate 1 (Antecedent Verification):** Confirms every $l_i \le x_i \le u_i$ of root box $B_0$ matches an already-verified step in the `GFC1 v2` DAG.
   - **Gate 2 (Exact Covering Check):** Verifies each internal split node $(d, c)$ partitions parent box $[l_d, u_d]$ into $[l_d, c]$ and $[c, u_d]$ with $l_d < c < u_d$ in exact in-crate safe `BigRat` (no floating-point rounding, zero `unsafe`).
   - **Gate 3 (Soundness Inclusion Check):** Evaluates exact rational interval arithmetic $\mathcal{I}_{\mathbb{Q}}\llbracket e \rrbracket(B_j) = [L_j, U_j]$ bottom-up on every leaf $B_j$ and asserts $\mathrm{MIN}_\tau \le L_j \land U_j \le \mathrm{MAX}_\tau$ (and non-zero divisor / non-`MIN/-1`).
   - **Gate 4 (AST Binding):** Binds the verified $\mathsf{SafeOp}_\tau$ conclusion to `vc_sha256` and `ast_fn_sha256` extracted from the lowered `proven_add`/`proven_sub`/`proven_mul`/`proven_div`/`proven_rem` call in Rust-0 `syn::ItemFn`.

**Result:** **+0 LOC Wall 2 TCB**, **+0 new opcodes**, **+0 new crates**, **100% deterministic polynomial verification**.

#### Deterministic Fail-Closed Diagnostic: `E-TYP-ARITH-UNPROVEN-OVERFLOW`

> **SSOT Unification Lock (Closing M35 Drift between Doc `17_`/`29_` and Doc `36_`):**  
> The canonical diagnostic code for any plain arithmetic operator (`+`, `-`, `*`, `/`, `%`) whose $\mathsf{SafeOp}_\tau$ obligation cannot be discharged within `[limits.arith_discharge]` (whether `SAT` counterexample, `QF_NIA` boundary, killed post-yield/post-loop fact, or solver budget timeout) is **`E-TYP-ARITH-UNPROVEN-OVERFLOW`**. The earlier M34 code `E-TYP-UNCHECKED-OVERFLOW` is permanently retired as a deprecated alias pointing to `E-TYP-ARITH-UNPROVEN-OVERFLOW`.

- **Fail-Closed Guarantee:** Timeout, `Unknown`, killed path fact, or missing `GFC1` certificate NEVER falls back to unchecked codegen; compilation deterministically fails with `E-TYP-ARITH-UNPROVEN-OVERFLOW`.
- **Mandatory Dual `MachineApplicable` Quick-Fixes:**
  1. **Fix (a) — Self-Safe Guard Synthesis (`add_when_guard` / `add_if_guard`):** Abductively projects a guard $G$ satisfying the **Self-Safe Guard Invariant** ($\Phi_{\text{entry}} \models \mathsf{SafeOp}_\tau(G)$, e.g. `a <= T.MAX - b`, NEVER `a + b <= T.MAX`). If the failure occurs after a `PersistedCps` yield or inside a loop body, Fix (a) emits an inline `if !(G) { fail ... }` guard at the post-yield / in-loop site rather than an unsound function-entry `when` clause!
  2. **Fix (b) — Checked-Propagate Rewrite (`use_checked_propagate`):** Rewrites `+`/`-`/`*`/`/`/`%` to `+?`/`-?`/`*?`/`/?`/`%?` and adds `! Overflow` (or `! DivByZero` / `! NumErr`) to the enclosing return signature if absent.

---

## 2. Adversarial Collision C: `Qty<D, S>` & `Str<M + N>` × `Money<C>` × `FxQuote`/`FxLeg` `0x08 EuclidScale` × `conserves`

### 2.1 Free Abelian Group of Dimensions ($\mathcal{D} = \mathbb{Z}^{(\mathcal{B})}$) & Nominal `DimCurrency<C>`

Let $\mathcal{B}$ be the set of declared base dimensions (each having a unique `DefId`). The dimension algebra is the **free abelian group** $\mathcal{D} = \mathbb{Z}^{(\mathcal{B})}$ of finitely supported integer exponent maps:
$$D = \prod_{b \in \mathcal{B}} b^{e_b}, \qquad e_b \in \mathbb{Z}, \qquad \mathrm{supp}(D) = \{ b \in \mathcal{B} \mid e_b \neq 0 \} \text{ finite}$$
with canonical normal form $\mathrm{nf}_{\text{Dim}}(D)$ stored as a `DefId`-sorted vector `[(DefId, i32)]` with all zero exponents pruned:
- **Identity:** $\mathrm{nf}_{\text{Dim}}(\mathrm{One}) = []$
- **Product:** $\mathrm{nf}_{\text{Dim}}(D_1 * D_2) = \mathrm{merge}_+(\mathrm{nf}_{\text{Dim}}(D_1), \mathrm{nf}_{\text{Dim}}(D_2))$
- **Quotient:** $\mathrm{nf}_{\text{Dim}}(D_1 / D_2) = \mathrm{merge}_-(\mathrm{nf}_{\text{Dim}}(D_1), \mathrm{nf}_{\text{Dim}}(D_2))$
- **Integer Power ($k \in \mathbb{Z}$):** $\mathrm{nf}_{\text{Dim}}(D^k) = [\, (b, k \cdot e_b) \mid (b, e_b) \in \mathrm{nf}_{\text{Dim}}(D),\; k \cdot e_b \neq 0 \,]$
- **Exponent Overflow Guardrail:** Dimension exponents are bounded in `I32` with checked arithmetic (`E-DIM-EXPONENT-OVERFLOW` if an adversarial type writes `Sec^2147483647 * Sec`).
- **Definitional Equality:** $D_1 \equiv_{\text{Dim}} D_2 \iff \mathrm{nf}_{\text{Dim}}(D_1) = \mathrm{nf}_{\text{Dim}}(D_2)$, decided in $O(|\mathrm{supp}(D)| \log |\mathrm{supp}(D)|)$ with **zero SMT calls**.

#### Closing Collision C3: Nominal `DimCurrency<C>` Wrapper & Canonical `C.SCALE` Syntax
Doc `31_` §3.2 wrote `export coherent handle<C: Currency> for Dimension<C>`. Under Gift's Covered-Type Coherence Rule (Doc `15_`), a blanket `handle<C: Currency> for Dimension<C>` over a bare type parameter `C` risks overlapping with any type that implements both `Currency` and another `Dimension` handle.

**M36 Lock:** Introduce the zero-size nominal wrapper `export type DimCurrency<C: Currency> = {}` in `std.money`:
```gift
export type DimCurrency<C: Currency> = {}

export coherent handle<C: Currency> for Dimension<DimCurrency<C>> {
  const SYMBOL: Str<16> = C.ISO_CODE
}

export type Money<C: Currency> = Qty<DimCurrency<C>, C.SCALE>
```
- **Zero Overlap:** `DimCurrency<C>` is a nominal head constructor owned by `std.money`, making the embedding $\text{Currency} \hookrightarrow \mathcal{B}$ strictly injective and 100% compliant with Covered-Type Coherence.
- **Canonical Dot Syntax (`C.SCALE`, NEVER `C::SCALE`):** Per `APPENDIX_A_FROZEN_EBNF.ebnf` L19 (`Path ::= Ident ( "." Ident )*`), Gift v1.0 uses `.` uniformly for module paths, type members, and associated constants (`C.SCALE`, `Usd.SCALE`, `Decimal<2>.MAX`). `::` is not a Gift token.

---

### 2.2 Exact Scale Promotion, Single-Rounding `I256` Kernel & Banning Silent Precision Loss

Doc `31_` §3.5 left `qty_add`/`qty_sub`/`qty_mul`/`qty_div` returning `! NumErr` unconditionally, contradicting Doc `29_`'s 3-tier Pareto arithmetic surface, and did not specify what happens when multiplying `Decimal<S1> * Decimal<S2>` with differing target scales. M36 locks **four exact scale laws** for `Decimal<S>` (which is `Qty<One, S>`) and `Qty<D, S>` (where $S \in [0, 38]$, the maximum base-10 scale fitting in `I128`):

1. **Law S1 — Same-Scale Addition & Subtraction (No Silent Alignment):**
   - `a + b` / `a - b` on `Qty<D1, S1>` and `Qty<D2, S2>` requires **$D_1 \equiv_{\text{Dim}} D_2$** (else `E-DIM-MISMATCH`) AND **$S_1 = S_2$** (else **`E-DIM-SCALE-MISMATCH`** with a `MachineApplicable` fix to call lossless `.widen_scale<max(S1, S2)>()`).
   - Once $D_1 \equiv_{\text{Dim}} D_2$ and $S_1 = S_2$, `+`/`-` obeys **Doc `29_`'s 3-Tier Arithmetic Surface**: plain `+`/`-` is Tier 1 SMT-discharged (`Qty<D, S>`, **zero `! Overflow`**); `+?`/`-?` is Tier 2 (`Qty<D, S> ! Overflow`).

2. **Law S2 — Exact `I256` Multiplication & Banning Silent Precision Loss:**
   - Every `Qty<D, S>` has underlying integer mantissa $m \in [-2^{127}, 2^{127}-1]$ representing $m \cdot 10^{-S}$.
   - The exact unrounded product of $m_1 \cdot 10^{-S_1}$ and $m_2 \cdot 10^{-S_2}$ is:
     $$(m_1 \cdot m_2) \cdot 10^{-(S_1 + S_2)}$$
     **Intermediate Overflow Impossibility Lemma:** Since $|m_1|, |m_2| \le 2^{127}$, $|m_1 \cdot m_2| \le 2^{254} < 2^{255} - 1 = \mathrm{MAX}_{I256}$. Thus the exact product $m_1 \cdot m_2$ **ALWAYS fits losslessly in `I256` with zero intermediate overflow and zero double-rounding**.
   - **Exact Promotion Case ($S_{\text{out}} = S_1 + S_2 \le 38$):** Plain `a * b` is permitted and yields `Qty<D1 * D2, S1 + S2>` iff Tier 1/2 SMT proves $\mathrm{MIN}_{I128} \le m_1 \cdot m_2 \le \mathrm{MAX}_{I128}$ (via `0x09 NonNegMul` or `0x0B IntervalCert`); checked `a *? b` yields `Qty<D1 * D2, S1 + S2> ! Overflow`.
   - **Truncating / Rounding Case ($S_{\text{out}} < S_1 + S_2$ or $S_1 + S_2 > 38$):** Plain `a * b` is **STILL BANNED** with **`E-DIM-SILENT-PRECISION-LOSS`**! The developer MUST call `qty_mul<D1, D2, S1, S2, S_out>(a, b, mode)` with an explicit `RoundingMode` (`.HalfEven`, `.Floor`, `.Ceil`, `.Trunc`), which executes a **single rounding step** in `I256` via `0x08 EuclidScale`:
     $$m_1 \cdot m_2 = q \cdot 10^{(S_1 + S_2) - S_{\text{out}}} + \rho$$
     where $|\rho| \le \frac{1}{2} \cdot 10^{\Delta S}$ (for `.HalfEven`) or $0 \le \rho < 10^{\Delta S}$ (for `.Floor`).

3. **Law S3 — Banning Silent Inexact Division on `Decimal<S>` / `Qty<D, S>`:**
   - Because $\mathbb{Z}[1/10]$ is not closed under division (e.g., $1.00 / 3.00 = 0.333\dots$), plain `/` and `/?` are **BANNED** on `Decimal<S>` and `Qty<D, S>` with **`E-DIM-EXACT-DIV-IMPOSSIBLE`**!
   - Developers must call `qty_div<D1, D2, S1, S2, S_out>(a, b, mode)` (single-rounding `I256` `0x08 EuclidScale` with explicit `RoundingMode` and `b != 0` guard/error) or `qty_div_exact` (requiring SMT proof of zero remainder).

4. **Law S4 — Affine Torsor Separation (`WallTime`, `MonoTime`):**
   - `AffinePoint<Origin, Delta> + AffinePoint<Origin, Delta>` is unconditionally rejected with **`E-DIM-AFFINE-ADD`**. Only `Point - Point -> Delta` and `Point ± Delta -> Point` are well-typed (and follow Tier 1/2 overflow discharge).

---

### 2.3 Formal Proof: `Money<C>` Specialization × `FxQuote`/`FxLeg` `0x08 EuclidScale` × Per-Currency `conserves`

**Theorem C.1 (Exact `Money<C>` Specialization & Zero-Friction Conservation Composition):**  
Define:
```gift
export type Money<C: Currency> = Qty<DimCurrency<C>, C.SCALE>

export type FxQuote<Src: Currency, Dst: Currency> = {
  rate: Qty<DimCurrency<Dst> / DimCurrency<Src>, 8> when self > 0.00000000,
  valid_until: WallTime,
}

export type FxLeg<Src: Currency, Dst: Currency> = {
  sold: Money<Src>,                                 // Qty<DimCurrency<Src>, Src.SCALE>
  bought: Money<Dst>,                               // Qty<DimCurrency<Dst>, Dst.SCALE>
  rounding_residual: Qty<DimCurrency<Dst>, 8>,      // Tagged with DimCurrency<Dst>!
}
```
Then:
1. **Dimensional Cancellation:** Converting `sold: Money<Src>` by `quote.rate: Qty<DimCurrency<Dst> / DimCurrency<Src>, 8>` computes the group product in $\mathbb{Z}^{(\mathcal{B})}$:
   $$\mathrm{DimCurrency}\langle\mathrm{Src}\rangle^1 \cdot \left(\mathrm{DimCurrency}\langle\mathrm{Dst}\rangle^1 \cdot \mathrm{DimCurrency}\langle\mathrm{Src}\rangle^{-1}\right) = \mathrm{DimCurrency}\langle\mathrm{Dst}\rangle^1$$
   which is definitionally equal ($\equiv_{\text{Dim}}$) to `Money<Dst>`'s dimension. Moreover, `rounding_residual` carries `DimCurrency<Dst>`, statically banning adding USD rounding dust to EUR rounding dust (`E-DIM-MISMATCH`).
2. **Exact Single-Rounding `0x08 EuclidScale` Identity:** Let $q_{\text{src}} \in \mathbb{Z}$ be `sold`'s mantissa (scale $S_{\text{src}} = \text{Src.SCALE}$), $r \in \mathbb{Z}_{>0}$ be `quote.rate`'s mantissa (scale $8$), and $q_{\text{dst}} \in \mathbb{Z}$ be `bought`'s mantissa (scale $S_{\text{dst}} = \text{Dst.SCALE}$). Let $\Delta = S_{\text{dst}} - S_{\text{src}}$. In exact `I256`, `fx_convert` emits a single **`0x08 EuclidScale`** witness:
   - If $\Delta \ge 0$: $q_{\text{src}} \cdot r \cdot 10^{\Delta} = q_{\text{dst}} \cdot 10^{8} + \rho$, with $|\rho| \le 5 \cdot 10^{7}$ (`.HalfEven`) and `rounding_residual` $= \rho \cdot 10^{-S_{\text{dst}} - 8}$ scaled to `Qty<DimCurrency<Dst>, 8>`.
   - If $\Delta < 0$: $q_{\text{src}} \cdot r = q_{\text{dst}} \cdot 10^{8 - \Delta} + \rho$, with $|\rho| \le 5 \cdot 10^{7 - \Delta}$ (`.HalfEven`).
   Notice `0x08 EuclidScale` checks this exact Euclidean division identity directly in `I256` (`|q_src * r| < 2^254`), with **+0 new Wall 2 rules**.
3. **Per-Currency `conserves` Preservation (Zero Laundering):**  
   For any `design` state $\sigma$, the compiler's `conserves` desugaring partitions all `Money<C>` / `Qty<DimCurrency<C>, S>` terms by canonical dimension key $b = \mathrm{DimCurrency}\langle C \rangle \in \mathcal{B}$ into independent per-currency sums $\Sigma_C(\sigma)$:
   - Within a single currency $C$, `conserves sum(accounts, a => a.balance)` requires $\Delta \Sigma_C = 0$ (discharged by `0x06 Farkas` + `0x15 MapDelta`). Mixing `Money<Usd>` and `Money<Eur>` in the same sum is already rejected by `E-DIM-MISMATCH` before SMT.
   - Across an `FxLeg<Src, Dst>` settlement (e.g., `TreasuryBook.apply_fx_leg`), the dual-leg conservation law checks **two independent `QF_LIA` equations** coupled only through the `0x08 EuclidScale` postcondition of `fx_convert`:
     $$\Delta \Sigma_{\mathrm{Src}} = -q_{\text{src}} + q_{\text{src}} = 0 \qquad \land \qquad \Delta \Sigma_{\mathrm{Dst}} = +q_{\text{dst}} - q_{\text{dst}} = 0$$
     (and on the dust book, $\Delta \mathrm{dust}_{\mathrm{Dst}} = +\rho_{\mathrm{Dst}}$ bounded by `0x08 EuclidScale`).
   - **Wall 2 TCB Delta:** **+0 LOC**, **+0 new opcodes** (`DimCurrency<C>` erases completely before `M0-ANF`; Wall 2 verifies pure `I128`/`I256` `0x06 Farkas` + `0x08 EuclidScale` + `0x15 MapDelta`). $\square$

---

### 2.4 Decidability Boundary Audit: `const N: UInt` Linear Arithmetic vs `QF_NIA`

Presburger arithmetic (`QF_LIA`) is **complete and decidable**; Diophantine polynomial arithmetic (`QF_NIA`) is **undecidable** (Matiyasevich's theorem / Constitution Law #11). To guarantee sub-5ms deterministic type-checking in `gift-check` (`P1.5`), M36 enforces a **razor-sharp syntactic & semantic stratification** on `IdxExpr`:

| Index Pattern | Example | Fragment | Verdict in `gift-check` (`P1.5`) | Discharge Mechanism |
| :--- | :--- | :---: | :---: | :--- |
| **Linear Sum / Commutativity** | `Str<M + N>` vs `Str<N + M>` | `QF_LIA` | **ALLOWED** | Stage 0 $O(1)$ affine normal form (`<10 µs`) |
| **Linear Subtraction** | `[T; N - K]` with `when K <= N` | `QF_LIA` | **ALLOWED** | Stage 0 + Stage 1 `QF_IDL` SPFA (`0x06 Farkas`) |
| **Constant-Coefficient Scaling** | `Str<2 * N + 4>`, `[U8; 4 * K]` | `QF_LIA` | **ALLOWED** | Stage 0 affine normal form ($c \in \mathbb{N}$ literal) |
| **Multi-Axis `Matrix` Shapes** | `matmul<M, K, N>(Matrix<M, K>, Matrix<K, N>) -> Matrix<M, N>` | **`QF_LIA`** | **ALLOWED** | **CRITICAL INSIGHT:** `Matrix<M, K>` is `opaque [[F64; K]; M]` — two *separate* linear indices! `matmul` checks only `K == K` (`O(1)`), NEVER `M * K`! |
| **Symbolic × Symbolic Product** | `flatten<M, K>(Matrix<M, K>) -> [F64; M * K]` or `when R1 * C1 == R2 * C2` | **`QF_NIA`** | **REJECTED (`E-IDX-NONLINEAR`)** | **Fail-Closed!** Symbolic products are syntactically excluded from `IdxExpr` so `gift-check` NEVER enters `QF_NIA`. |
| **Bounded Escape Hatch (Named Capacity)** | `flatten<M, K, CAP>(Matrix<M, K>) -> [F64; CAP]` + `spec` / `when` | `P6` Offline (`0x09`/`0x0A`) | **ALLOWED (Zone A)** | Type-checking stays 100% `QF_LIA` (`CAP` is atomic); the nonlinear relation `CAP == M * K` is discharged *outside* type unification in `P6` via `0x09 NonNegMul` / `0x0A PolyCone` (or at monomorphization when `M` or `K` is concrete). |

#### Grammar Audit Lock (`APPENDIX_A_FROZEN_EBNF.ebnf` Patch)
In `APPENDIX_A_FROZEN_EBNF.ebnf` L49, `FnDecl` omitted `WhenClause?`, even though Docs `29_` and `31_` both use `when` clauses on functions (`fn split_at<T, const N: UInt, const K: UInt>(v: [T; N]) -> ([T; K], [T; N - K]) when K <= N { ... }`). M36 locks the exact conflict-free patch to `APPENDIX_A`:

```ebnf
FnDecl          ::= "fn" LowerIdent TypeParams? "(" ParamList? ")" ReturnClause? WithClause? WhenClause? Block
WhenClause      ::= "when" PureExpr
```
- **Zero New Keywords:** `when` is already one of the 30 frozen global keywords.
- **LL(1) Conflict-Free Proof:** In `FnDecl`, `WithClause?` starts with `"with"`, `WhenClause?` starts with `"when"`, and `Block` starts with `"{"`. Their `FIRST` sets (`{"with"}`, `{"when"}`, `{"{"}`) are strictly pairwise disjoint. Inside `WhenClause`, `PureExpr` excludes struct-literal `{ ... }` at top level (reusing `ExprNoRec`, identical to `OnDecl`'s `WhenGuard` on L75), so `"{"` unambiguously begins `Block`.

---

## 3. Complete Normative Rule Table (19 Rules) & Diagnostic Unification

### 3.1 Master Normative Typing, Flow, Dimensional & Index Rules

| Rule ID | Name | Formal Precondition / Judgment | Wall 2 `GFC1 v2` Opcodes | Failure Diagnostic (`gift.diag.v1`) | Pass |
| :--- | :--- | :--- | :--- | :--- | :---: |
| **`R-ARITH-01`** | Proven Plain `+` / `-` | $\Gamma; \Phi \models \mathrm{MIN}_\tau \le x \pm_{\mathbb{Z}} y \le \mathrm{MAX}_\tau$ | `0x06 Farkas` | `E-TYP-ARITH-UNPROVEN-OVERFLOW` *(dual `MachineApplicable`)* | `P1.5` / `P6` |
| **`R-ARITH-02`** | Proven Plain `*` (Int) | $\Gamma; \Phi \models \mathrm{MIN}_\tau \le x \cdot_{\mathbb{Z}} y \le \mathrm{MAX}_\tau$ | `0x09 NonNegMul` / `0x0B IntervalCert` | `E-TYP-ARITH-UNPROVEN-OVERFLOW` *(dual `MachineApplicable`)* | `P1.5` / `P6` |
| **`R-ARITH-03`** | Proven Plain `/` / `%` (Int) | $\Gamma; \Phi \models y \neq 0 \land (\mathrm{signed}(\tau) \Rightarrow \neg(x = \mathrm{MIN}_\tau \land y = -1))$ | `0x06 Farkas` / `0x0B IntervalCert` | `E-TYP-ARITH-UNPROVEN-OVERFLOW` *(Fix a: `b != 0 && ...`; Fix b: `/?`)* | `P1.5` / `P6` |
| **`R-ARITH-04`** | Checked-Propagate `+?`/`-?`/`*?`/`/?`/`%?` | Produces `T ! Overflow` (or `! DivByZero` / `! NumErr`); no compound `+?=` | None (checked `core_m0` branch) | `E-SYN-COMPOUND-CHECKED-OP` (if `+?=` used) | `P1.0` |
| **`R-ARITH-05`** | Intentional `Wrap<U>` / `Sat<U>` | Plain `+`/`-`/`*` total on `Wrap<U>` ($\bmod 2^W$) / `Sat<U>` (clamped); `+%`/`+|` banned | None (total by definition) | `E-SYN-BANNED-WRAP-OP` (if `+%` or `+|` used) | `P1.0` |
| **`R-ARITH-06`** | `spec` Exact Math | Inside `spec`, `+`/`-`/`*` denote exact $\mathbb{Z}$ / scaled $\mathbb{Q}$; no overflow VC | `0x06 Farkas` / `0x08 EuclidScale` | `W-SPEC-REDUNDANT-CHECKED-OP` (if `+?`/`-?` inside `spec`) | `P1.0` |
| **`R-FLOW-01`** | `var` SSA Re-Versioning | `x = e` mints $x_{k+1}$, kills $\rho(x) \mapsto x_k$, gens $x_{k+1} = \llbracket e \rrbracket_\rho$ | `0x03 EqChain` / `0x06 Farkas` | `E-TYP-ARITH-UNPROVEN-OVERFLOW` (on stale-fact use) | `P1.0` |
| **`R-FLOW-02`** | Diverging-Branch Negation | `if c { diverge }` injects $\neg\llbracket c \rrbracket_\rho$ into post-`if` $\Phi$ | `0x01 Input` + `0x02 Rup` | N/A (soundness-preserving Gen rule) | `P1.0` |
| **`R-FLOW-03`** | Loop `ModSet(L)` Kill & Induction | At loop header, kill all pre-loop facts on $\mathrm{ModSet}(L)$ unless proven inductive or canonical `for` | `0x06 Farkas` + `0x02 Rup` (via `Spacer` if needed) | `E-TYP-ARITH-UNPROVEN-OVERFLOW` (with loop-iteration counterexample) | `P1.0` / `P6` |
| **`R-FLOW-04`** | `PersistedCps` Epoch Bump | Yield bumps $\mathrm{self}_e \to \mathrm{self}_{e+1}$, kills all $\mathrm{self}_e.f$ facts, preserves immutable `let` facts, bans live `var` | `0x01 Input` (`spec` invariants only) | `E-MEM-VAR-ESCAPE` (live `var`) / `E-TYP-ARITH-UNPROVEN-OVERFLOW` (stale field) | `P1.0` / `P2` |
| **`R-FLOW-05`** | `Map` Alias-Aware Kill | `m[k2] = v` kills facts on `m[k1]` iff $\Phi \not\models k_1 \neq k_2$ | `0x13 MapRoW` + `0x15 MapDelta` | `E-TYP-ARITH-UNPROVEN-OVERFLOW` (counterexample `k1 == k2`) | `P1.5` / `P6` |
| **`R-DIM-01`** | Dimension Group Equality | `Qty<D1, S>` unifies with `Qty<D2, S>` iff $\mathrm{nf}_{\text{Dim}}(D_1) = \mathrm{nf}_{\text{Dim}}(D_2)$ in $\mathbb{Z}^{(\mathcal{B})}$ | Erased before `M0-ANF` (`+0` opcodes) | `E-DIM-MISMATCH` *(shows exponent diff)* / `E-TYP-CURRENCY-MISMATCH` | `P1.0` |
| **`R-DIM-02`** | Same-Scale Addition / Sub | `Qty<D, S1> ± Qty<D, S2>` requires $S_1 = S_2$ (no silent alignment) | `0x06 Farkas` | `E-DIM-SCALE-MISMATCH` *(`MachineApplicable`: `.widen_scale<S_max>()`) * | `P1.0` |
| **`R-DIM-03`** | No Silent Precision Loss (`*`/`/`) | `Decimal<S1> * Decimal<S2>` promotes to `S1 + S2` (if $\le 38$ & proven in `I128`) or requires `qty_mul(..., mode)`; plain `/` on `Decimal`/`Qty` banned | `0x08 EuclidScale` / `0x09 NonNegMul` | `E-DIM-SILENT-PRECISION-LOSS` / `E-DIM-EXACT-DIV-IMPOSSIBLE` | `P1.0` / `P6` |
| **`R-DIM-04`** | Affine Torsor Discipline | `Point - Point -> Delta`, `Point ± Delta -> Point`; `Point + Point` forbidden | `0x06 Farkas` | `E-DIM-AFFINE-ADD` *(suggests `t2 - t1` or `t1 + dur`)* | `P1.0` |
| **`R-IDX-01`** | Presburger `QF_LIA` Stratification | `IdxExpr` allows $+, -, c \cdot X$ ($c \in \mathbb{N}$); symbolic $M \cdot K$ forbidden in type indices | `0x06 Farkas` | `E-IDX-NONLINEAR` *(suggests `Matrix<M, K>` or named `const CAP`)* | `P1.0` |
| **`R-IDX-02`** | Index Well-Formedness & `when` | `M - K` requires $\Phi \models_{\text{LIA}} K \le M$; `fn` call requires $\Phi \models_{\text{LIA}} P[\overline{\iota/X}]$ | `0x06 Farkas` | `E-IDX-UNDERFLOW` / `E-IDX-CONSTRAINT-UNPROVEN` *(with counterexample)* | `P1.5` / `P6` |
| **`R-IDX-03`** | Static Zero-Check Array Indexing | `v[i]` on `v: [T; N]` requires $\Phi \models_{\text{LIA}} 0 \le i < N$ | `0x07 SliceLen` + `0x11 CollBounds` + `0x06 Farkas` | `E-IDX-BOUNDS-UNPROVEN` *(suggests `when i < N` or `.get(i)`)* | `P1.5` / `P6` |
| **`R-WALL2-01`** | Wall 2 `proven_*` AST Audit | Wall 2 `ExtractVC(syn::ItemFn)` unconditionally emits $\mathsf{SafeOp}_\tau$ for every `proven_*` call and checks `GFC1 v2` (`0x06`/`0x08`/`0x09`/`0x0B`) | `0x01..0x0B`, `0x10..0x19` (`+0` LOC TCB) | `E-VER-WALL2-REJECT` (fail-closed TCB rejection) | `Wall 2` |

### 3.2 SSOT Errata & ADR Reconciliation Ledger (M35 $\to$ M36)

1. **Diagnostic Code Unification:** `E-TYP-ARITH-UNPROVEN-OVERFLOW` supersedes `E-TYP-UNCHECKED-OVERFLOW` across Docs `17_`, `29_`, and `36_`. Four precision/scale codes are added to the `gift.diag.v1` catalog: `E-DIM-SCALE-MISMATCH`, `E-DIM-SILENT-PRECISION-LOSS`, `E-DIM-EXACT-DIV-IMPOSSIBLE`, and `E-DIM-EXPONENT-OVERFLOW`.
2. **`GFC1 v2` Opcode Alignment:** Doc `36_` L137 (`0x05/0x06`) and Doc `32_` L215 (`0x07 NonNegMul`) are corrected to canonical `04_WALL2_WIRE_CRYPTO_REGISTRY.md`: `0x05 AdtDisj`, `0x06 Farkas`, `0x07 SliceLen`, `0x08 EuclidScale`, `0x09 NonNegMul`, `0x0A PolyCone`, `0x0B IntervalCert`.
3. **ADR Numbering Alignment:** Doc `31_` duplicated `ADR-043` (already owned by Doc `29_`). Canonical M35/M36 mapping: `ADR-043` (Doc `29_` Flow-SMT Arithmetic), `ADR-044`–`ADR-047` (Doc `31_` Presburger Index, Free Abelian Dimensions, Affine Torsors, `I256` `EuclidScale`), and **`ADR-053`** (M36 Lock: SSA Epoch-Bump Transfer Functions for `PersistedCps`, `DimCurrency<C>` Nominal Injection, and Silent-Precision-Loss Ban).

### 3.3 25-Point Supreme Audit Constitution Check

| Constitution Law | M36 Audit Compliance |
| :--- | :--- |
| **Law #1 & #2 (Zero-Fear Complexity & Pure Design)** | Full SSA Gen/Kill/Epoch-Bump & `BigRat` `IntervalCert` formalization completed in pure design (`0` Rust implementation). |
| **Law #4, #6, #7, #8 (Zero `@`, 30 Keywords, Naming, $O(N)$ `<T>`)** | `+0` global keywords, `0` `@` attributes; `APPENDIX_A` `FnDecl` `WhenClause?` proven LL(1) disjoint; canonical `C.SCALE` dot syntax enforced. |
| **Law #9 (Zero Magic Numbers)** | `max_interval_splits`, `tier1_budget_ms`, `tier2_budget_ms`, `abduction_budget_ms` all configurable in `gift.toml [limits.arith_discharge]`. |
| **Law #11 & #12 (Honest Impossibilities & `+0` Wall 2 TCB)** | `QF_NIA` strictly fail-closed (`E-IDX-NONLINEAR`); `0x06 Farkas`, `0x08 EuclidScale`, `0x09 NonNegMul`, `0x0B IntervalCert` reuse existing Wall 2 kernel (**+0 LOC TCB**, `{syn, sha2}` preserved). |
| **Law #20 (Financial & Dimensional Exactness)** | `Money<C> ≡ Qty<DimCurrency<C>, C.SCALE>`, tagged `FxLeg.rounding_residual`, single-rounding `I256` `0x08 EuclidScale`, silent precision loss & inexact decimal `/` banned. |
| **Law #23 & #25 (Diagnostics & 100% Zero-Drift SSOT)** | All 5 M35 cross-doc drifts closed; every failure mode has a deterministic `gift.diag.v1` code with `MachineApplicable` Quick-Fixes. |
