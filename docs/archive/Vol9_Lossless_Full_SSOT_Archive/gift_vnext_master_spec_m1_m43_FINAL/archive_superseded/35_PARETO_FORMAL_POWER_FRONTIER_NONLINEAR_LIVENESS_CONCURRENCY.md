# 35. Pareto Formal Power Frontier: Nonlinear Arithmetic, Liveness, Concurrency & the 6-Engine Untrusted Verification Orchestrator

> **Status:** Pure Design Specification — Gift v1.0 (Milestone 35 · Zero Rust Implementation)  
> **Governing Constitution:** Gift v1.0 Permanent 25-Point Supreme Audit Constitution (Laws #1, #4, #9, #10, #11, #12, #13, #14, #20, #25)  
> **Depends On:** `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `21_GOD_TIER_FIRST_CLASS_TEST_AND_DST_DSL.md`, `ADR_PART2_FORMAL_VERIFICATION_AND_WALL2.md` (`ADR-012`..`ADR-019`)  
> **Design Mandate:** *"Top-level syntax beauty and formal expressiveness at the Pareto frontier — push all solver complexity behind Wall 1 while keeping Wall 2 deterministic, minimal (`{syn, sha2}`), and mathematically unbreakable."*

---

## 1. Executive Architecture: Pushing Automatic Proof Coverage to 95%+ Without Expanding the TCB

Most verification-oriented languages fail on one of two extremes:
1. **Under-powered automation (15–40% coverage):** Restricting proofs to decidable linear fragments leaves real-world DeFi AMMs ($x \cdot y \ge k$), bonding curves, concurrent CRDT/CALM merges, secret non-interference, and typestate liveness unprovable without manual interactive theorem proving.
2. **Bloated Trusted Computing Base (TCB):** Embedding an SMT solver, SDP optimizer, CHC engine, or interactive proof assistant inside the trusted checker destroys auditability, reproducibility, and security.

Gift v1.0 resolves this tension via a strict **Asymmetric Dual-Wall Architecture**:
- **Wall 1 (`gift-verify` — Untrusted 6-Engine Parallel Portfolio Orchestrator):** Embraces arbitrary algorithmic sophistication—in-process CDCL(T)+SPFA, `cvc5`+`carcara`, `z3`+`Spacer` CHC, SDP/McCormick `PolyCone` & `BigRat` `IntervalCert`, $k$-way self-composition, and `WF1` ranking synthesis. Wall 1 is **100% untrusted**: a bug, heuristic, or hallucinated AI hint inside Wall 1 can *never* forge a valid proof.
- **Wall 2 (`gift-verifier` — Closed Deterministic Kernel):** Depends **exclusively** on `{syn, sha2}` (`#![forbid(unsafe_code)]`, zero solver, zero search, zero I/O, zero network, zero floating-point). Wall 2 independently re-extracts the verification condition (VC) from the generated `core_m0` Rust AST, validates the single canonical **`GFC1 v2`** binary certificate in deterministic polynomial time, and enforces the strict Evidence Lattice (`Proven ≻ Dst ≻ Trust`).

```text
                       Gift v1.0 Zero-@ Surface (spec / must / conserves / eventually / by ...)
                                                        │
                                                        ▼
                                          M0-ANF Canonical VC Extractor
                                    (VC Normalization + Fragment Classification)
                                                        │
                         ┌──────────────────────────────┴──────────────────────────────┐
                         │       WALL 1: UNTRUSTED 6-ENGINE PORTFOLIO ORCHESTRATOR      │
                         │  ┌────────────────────────────────────────────────────────┐ │
                         │  │  GFTPC001 BLAKE3 Proof Cache (outside Wall 2 TCB)      │ │
                         │  └───────────────────────────┬────────────────────────────┘ │
                         │         ┌─────────┬──────────┼──────────┬─────────┐         │
                         │         ▼         ▼          ▼          ▼         ▼         │
                         │    [Engine 1] [Engine 2] [Engine 3] [Engine 4] [Engine 5/6] │
                         │    Tier 1     cvc5 +     z3 +       PolyCone   2x-4x Self-  │
                         │    In-Proc    carcara    Spacer     SOS/McC +  Comp & WF1   │
                         │    (<5ms)     Alethe     CHC Oracle Interval   Ranking      │
                         │         │         │          │          │         │         │
                         │         └─────────┴──────────┼──────────┴─────────┘         │
                         │                              ▼                              │
                         │         First Valid GFC1 v2 Wins -> Cancel Siblings         │
                         │         (On Failure/Timeout -> MARCO MUS + Bolero/DST)      │
                         └──────────────────────────────┼──────────────────────────────┘
                                                        │  Single Canonical Wire Format:
                                                        │  GFC1 v2 (SHA-256, Opcodes 0x01..0x1F)
════════════════════════════════════════════════════════╪════════════════════════════════════════
                                                        ▼
                         ┌─────────────────────────────────────────────────────────────┐
                         │        WALL 2: CLOSED DETERMINISTIC TCB (gift-verifier)      │
                         │  Deps: {syn, sha2} ONLY | #![forbid(unsafe_code)] | 0 I/O   │
                         │  • Re-extract VC from core_m0 AST (ast_fn_sha256, vc_sha256) │
                         │  • Check GFC1 v2 steps (0x01..0x19) in deterministic Poly-T  │
                         │  • Check AntiTautologyWitness (SAT(spec) && SAT(!spec))      │
                         │  • Enforce Evidence Lattice (Proven > Dst > Trust)           │
                         └─────────────────────────────────────────────────────────────┘
```

### Coverage Breakdown Across Real-World Backend, Fintech, and DeFi/AMM Workloads

| Workload Class | Typical Verification Conditions | Primary Discharging Engine(s) | Estimated Real-World Share |
| :--- | :--- | :--- | :---: |
| **Bounds, Typestate, Ledger Conservation** | Slice/index bounds, `BoundedMap` delta sums, `Money<C>` conservation, `OneShotLease`, enum transitions | **Engine 1** (Tier 1 `<5ms`) | ~78–82% |
| **Multi-Var Linear Arithmetic, ADTs, Strings, Bitvectors** | Multi-currency `FxLeg` rounding, complex fee schedules, `Str<N>` framing, bit-packed headers | **Engine 2** (`cvc5` + `carcara`) | ~6–8% |
| **Loop & Multi-Step Transition Invariants** | `BoundedFold` accumulators, multi-step `design` state-machine invariants, escrow lifecycle invariants | **Engine 3** (`z3` + `Spacer` CHC -> Ground VCs) | ~3–4% |
| **Nonlinear AMM, Bonding Curves, Risk & Float Bounds** | Constant-product $x \cdot y \ge k$, slippage/LTV ratios, compound growth, `std.simd` $\le 1\text{ ULP}$ bounds | **Engine 4** (`PolyCone` + `IntervalCert`) | ~3–4% |
| **Concurrency, Idempotency, CALM & Secret IFC** | CALM ACI commutativity/associativity, `Db.tx` idempotency, Mode 3 TINI `Secret<T>` non-interference | **Engine 5** (`2x–4x` Self-Composition) | ~2–3% |
| **Liveness, Progress & Timed Deadlock Freedom** | `eventually Settled within 30s by rank(...)`, MPST `after(d)` progress, `PersistedCps` drain termination | **Engine 6** (`WF1` Ranking Engine) | ~1–2% |
| **Total Automatic `Evidence::Proven` Coverage** | **All 6 Engines -> Unified `GFC1 v2` -> Wall 2** | **Portfolio Orchestrator** | **~95%+** |
| **Residual Undecidable Frontier (~5%)** | Arbitrary Diophantine (`QF_NIA`), deep transcendental identities, alternating quantifiers, crypto hardness | `by dst` + `by trust(expires:)` + `MARCO` MUS | **~5%** |

---

## 2. Portfolio Orchestrator Scheduling, Normalization & Caching Protocol

All operational timeouts, concurrency degrees, and worker limits are **Class 2 configurable defaults** in `gift.toml [limits.verify]` (strictly adhering to Constitution Law #9 — zero hardcoded operational ceilings).

### 2.1 Four-Stage Dispatch Pipeline
1. **Canonical Normalization & Fragment Tagging:**
   - Every VC derived from `M0-ANF` is normalized into a deterministic DAG (constant-folded in `i128`, SSA-substituted for single-use linear equalities, canonical variable ordering) and tagged with a `FragmentMask`: `{Prop, EufAdt, DiffLogic, CollAx, Lia, BvStr, LoopChc, PolyNonlinear, IntervalFloat, HyperK(2..4), LivenessWf1}`.
2. **Cache Lookup (`GFTPC001` — BLAKE3, Outside Wall 2):**
   - Keyed by `BLAKE3("GIFT:VERIFY:VC:V2\0" || vc_canonical_bytes || ast_fn_sha256 || engine_config_hash)`.
   - On cache hit, the cached `GFC1 v2` blob is **still re-verified by Wall 2** during `--strict` / `--release` builds (cache is purely an untrusted Wall 1 speedup).
3. **Staged Parallel Racing (Zero-Waste Latency Optimization):**
   - **Phase A (Synchronous Fast Path, `<5ms`):** Engine 1 runs alone in-process with zero IPC overhead. For ~80% of VCs, Engine 1 emits a complete `GFC1 v2` certificate in `<0.5ms` and returns immediately without waking external subprocesses.
   - **Phase B (Parallel Portfolio Fan-Out, `LSP` vs `CLI/CI` budgets):** If Engine 1 returns `Escalate(reason)`, or if `FragmentMask` contains `LoopChc`, `PolyNonlinear`, `IntervalFloat`, `HyperK`, or `LivenessWf1`, the orchestrator launches all applicable engines concurrently:
     - *Structural Reducers* (Engines 3, 5, 6) lower their obligations into ground 1-safety VCs and dispatch those sub-VCs recursively back into Engines 1, 2, and 4.
     - *First-Valid-Certificate-Wins:* The moment any engine produces a `GFC1 v2` certificate that passes a fast Wall 2 pre-check, the orchestrator sends cooperative cancellation (or `SIGKILL` for wedged SMT subprocesses) to sibling workers on that VC.
4. **Co-Generated `AntiTautologyWitness` & Failure Escalation:**
   - For every `verify()` predicate or `spec` rule, Engine 1 or Engine 2 (`z3` model generator) simultaneously produces an `AntiTautologyWitness` (concrete assignments witnessing `SAT(spec)` and `SAT(!spec)`) packed into `GFC1 v2` section `0x0005 WITNESS`, eliminating vacuous proofs.
   - If any engine finds a **verified counterexample** (`eval_vc(!vc, model) == Ok(true)` under exact `core_m0` checked-overflow semantics), the portfolio immediately halts and reports a concrete failing trace.
   - If all engines exhaust their budget (`unknown`), the orchestrator invokes **`MARCO` MUS/MCS** and optional **`bolero`/`proptest` falsification** before surfacing the Honest Boundary path (§5).

---

## 3. Deep Design of the 6 Untrusted Verification Engines

### Engine 1: Tier 1 In-Process Fast-Path (`<5ms`, Pure Rust, Zero IPC)
- **Role:** Instantaneous LSP-grade verification for ~80% of Gift VCs with zero subprocess spawn or serialization cost.
- **Internal 5-Module Pipeline (`gift-verify/src/tier1/`):**
  1. **SSA & `i128` Simplifier (`simplify`):** Constant-folds checked `i128` expressions, normalizes `if`/ITE branches, and applies single-use linear equality substitution (collapsing loop-free `conserves` checks such as `a' + b' == a + b` to `0 == 0` in `<0.05ms`).
  2. **Capped CDCL(T) Core (`sat`):** 2-watched-literal SAT solver with 1-UIP conflict analysis, trail push/pop, and native **`0x02 Rup`** logging. Bounded by configurable `gift.toml [limits.verify.tier1]` defaults (e.g., `max_conflicts = 256`, `max_decisions = 512`, `deadline_ms = 5`).
  3. **Proof-Forest EUF + 2-Rule Acyclic ADT (`euf_adt`):** Trail-backtrackable congruence closure producing explicit linear **`0x03 EqChain`** proof paths (zero union-find inside Wall 2!), plus **`0x04 AdtInj`** and **`0x05 AdtDisj`** for `type` enum variants and typestate tags. Propagates equalities one-way (`x = y` $\implies x - y \le 0 \land y - x \le 0$) into the difference-logic engine.
  4. **Incremental `QF_IDL` SPFA (`idl`):** Solves difference constraints $x - y \le c$ and interval bounds $x - \text{ZERO} \le c$ in `i128`, plus single-variable Euclidean tightening. Every negative cycle $\sum w_i < 0$ directly emits a **unit-weight ($\lambda_i = 1$) `0x06 Farkas`** step whose maximum partial sum is strictly bounded below $2^{157} \ll 2^{255}-1$, mathematically guaranteeing zero `I256` overflow in Wall 2.
  5. **Ground Collection & Arithmetic Axiom Instantiator (`axioms`):** Matches ground terms in the VC DAG against the 3 core arithmetic axioms (`0x07 SliceLen`, `0x08 EuclidScale`, `0x09 NonNegMul`) and the 10 $O(1)$ ground collection & undo schemas (`0x10..0x19` — `OptExhaust`, `CollBounds`, `MapEmpty`, `MapRoW`, `MapDel`, `MapDelta`, `SetAx`, `VecPushPop`, `VecSet`, `SlabUndoInv`; canonically relocated in M27 Universe Closure #1 from M23's initial `0x07..0x0F` draft).
- **Sound Incomplete-on-Hard Contract:** Never guesses. If any atom falls outside its fragment or the budget expires, it returns `Escalate(Reason)` in `<0.1ms`.

---

### Engine 2: `cvc5` + `carcara` Alethe -> `GFC1 v2` Engine
- **Role:** Full-strength decidable SMT for multi-variable linear integer arithmetic (`QF_LIA`), algebraic datatypes (`QF_DT`), fixed-width bitvectors (`QF_BV`), and bounded strings (`QF_S`).
- **Transport (Wheel-First Anti-NIH, Zero C++ FFI):**
  - Communicates over async pipes with a warm persistent subprocess pool (`cvc5 --incremental --lang smt2 --produce-proofs --proof-format-mode=alethe`), amortizing query startup via `(push 1)/(pop 1)` to ~3–8ms. Workers recycle after `max_queries_per_worker` (default `100`) or `SIGKILL` on timeout.
- **Elaboration & Lowering Pipeline (Strictly Outside Wall 2):**
  1. **Pre-Normalization:** Expands Gift high-level constructs (`Decimal<S>`, `Money<C>`, `BoundedMap`, `Str<N>`) into explicit ground axioms before SMT-LIB2 emission so `cvc5` never introduces uncheckable quantifiers.
  2. **`carcara` Elaboration:** Parses and checks `cvc5`'s Alethe proof using the Rust `carcara` crate, expanding coarse rules (`la_generic`, `lia_generic`, `bv_bitblast`, `cong`, `resolution`).
  3. **Exact `GFC1 v2` Translation:**
     - Propositional/resolution & bit-blasted `QF_BV` steps $\longrightarrow$ **`0x02 Rup`**.
     - Equality/congruence & `QF_DT` steps $\longrightarrow$ **`0x03 EqChain`**, **`0x04 AdtInj`**, **`0x05 AdtDisj`**.
     - Rational `la_generic` Farkas multipliers $\longrightarrow$ cleared by exact LCM into positive `I256` integer multipliers for **`0x06 Farkas`** (plus **`0x08 EuclidScale`** for `Decimal<S>` rounding).
     - Bounded `Str<N>` length/slice/indexing steps $\longrightarrow$ **`0x07 SliceLen`** + **`0x11 CollBounds`** + **`0x17..0x18`** (`VecPushPop`/`VecSet`).
  4. **Fail-Closed Hole Policy:** Any Alethe `hole` or `trust` step is **unconditionally rejected** under `--strict`/`--release`; if a `hole` arises from a nonlinear arithmetic rewrite, the subgoal is routed to **Engine 4** (`PolyCone`/`IntervalCert`) instead.

---

### Engine 3: `z3` + `Spacer` CHC Inductive Invariant Engine
- **Role:** Automatic discovery of inductive loop invariants (`BoundedFold`, Zone B bounded loops) and multi-step `design` state-machine invariants without forcing engineers to hand-write every intermediate invariant.
- **Encoding:** Translates the `design` transition relation $T(\vec{s}, e, \vec{s}')$, initial state $\text{Init}(\vec{s})$, and target safety property $P(\vec{s})$ into a system of Constrained Horn Clauses (`(set-logic HORN)` with `:fp.engine spacer`):
  $$\begin{aligned}
  \text{Init}(\vec{s}) &\implies \text{Inv}(\vec{s}) \\
  \text{Inv}(\vec{s}) \land T(\vec{s}, e, \vec{s}') &\implies \text{Inv}(\vec{s}') \\
  \text{Inv}(\vec{s}) \land \neg P(\vec{s}) &\implies \bot
  \end{aligned}$$
- **Zero-Trust Decoupling (Why Wall 2 Needs +0 CHC Opcodes):**
  - `Spacer` is treated strictly as an **untrusted invariant oracle**.
  - When `Spacer` returns `sat` with a closed-form model $\hat{I}(\vec{s})$ (a quantifier-free formula over linear arithmetic, ADTs, and collection lengths/sums), the orchestrator **discards `Spacer`'s internal PDR trace** and instantiates the **3 ground Floyd-Hoare VCs**:
    1. **Base (Initiation):** $\text{Init}(\vec{s}) \implies \hat{I}(\vec{s})$
    2. **Step (Consecution):** $\hat{I}(\vec{s}) \land T(\vec{s}, e, \vec{s}') \implies \hat{I}(\vec{s}')$
    3. **Safety (Property):** $\hat{I}(\vec{s}) \implies P(\vec{s})$
  - Each ground VC is discharged independently by **Engine 1, 2, or 4** into standard `GFC1 v2` certificates (`0x01..0x0B`, `0x10..0x19`) and bound into the design's `GFC1 v2` bundle.
  - When `Spacer` returns `unsat`, it yields a concrete multi-step counterexample trace directly convertible into a Gift `spec` / `by dst` regression test!
  - Additionally, the persistent `z3` worker pool serves as the portfolio's fast `MARCO` MUS/MCS extractor (§5.3) and `AntiTautologyWitness` model finder.

---

### Engine 4: `PolyCone` SOS/McCormick + `IntervalCert` (`BigRat` `<= 1 ULP`) Nonlinear Engine
- **Role:** Unlocks automatic `Evidence::Proven` verification for DeFi AMMs, constant-product/StableSwap invariants, bonding curves, liquidation health factors, compound interest, and deterministic floating-point bounds—the exact domain where pure `QF_LIA` SMT solvers stall.
- **Gift v1.0 Zero-`@` Surface Example (Uniswap-Style Constant-Product AMM):**
  ```gift
  design Pool {
      reserve_x: Decimal<6>
      reserve_y: Decimal<6>
      fee_bps:   Int

      spec PoolSafety {
          must reserve_x > 0.000000 and reserve_y > 0.000000
          must fee_bps >= 0 and fee_bps < 10_000
      }

      on swap_x_for_y(dx: Decimal<6>) -> Decimal<6> {
          let net_dx = dx.mul_quantize(10_000 - fee_bps, 10_000, Floor)
          let new_x  = reserve_x + net_dx
          let dy     = (reserve_y * net_dx).div_quantize(new_x, 1, Floor)
          reserve_x  = reserve_x + dx
          reserve_y  = reserve_y - dy
          dy
      }
      spec SwapInvariant {
          // Non-linear constant-product monotonicity discharged via Engine 4 (0x0A PolyCone)
          must old(reserve_x) * old(reserve_y) <= reserve_x * reserve_y by poly_cone
      }
  }
  ```

#### Sub-Engine 4A: `PolyCone` (Positivstellensatz / SOS / McCormick -> Opcode `0x0A`)
- **Wall 1 Search (Untrusted):** Given polynomial hypotheses $g_j(\vec{x}) \ge 0$, equalities $h_k(\vec{x}) = 0$, and negated goal $p(\vec{x}) < 0$ (all scaled to exact integer polynomials in $\mathbb{Z}[\vec{x}]$):
  1. **McCormick Bilinear Envelope:** For bounded products $w = x \cdot y$ with $x \in [x_L, x_U], y \in [y_L, y_U]$, generates the 4 exact convex/concave inequalities:
     $$(x - x_L)(y - y_L) \ge 0,\quad (x_U - x)(y_U - y) \ge 0,\quad (x - x_L)(y_U - y) \ge 0,\quad (x_U - x)(y - y_L) \ge 0$$
  2. **SOS / Positivstellensatz Cone Search:** Uses bounded-degree LP/SDP relaxation (e.g., degree $\le 4$ Gram matrix decomposition) + rational rounding + `z3 nlsat` / `cvc5` CAD witness guidance to find exact non-negative integer weights $c_i \in \mathbb{Z}_{\ge 0}$, cone multipliers $\lambda_j(\vec{x})$ (sums of squares or products of $g_m$), equality multipliers $\mu_k(\vec{x}) \in \mathbb{Z}[\vec{x}]$, and strict contradiction constant $c_0 \in \mathbb{Z}_{> 0}$ satisfying the **exact polynomial identity**:
     $$-p(\vec{x}) \;\equiv\; \sum_i c_i \, q_i(\vec{x})^2 \;+\; \sum_j \lambda_j(\vec{x}) \, g_j(\vec{x}) \;+\; \sum_k \mu_k(\vec{x}) \, h_k(\vec{x}) \;+\; c_0$$
- **Wall 2 Check (`0x0A PolyCone` — Deterministic Polynomial Time):**
  - Wall 2 **never** runs an SDP solver or searches for multipliers. It expands both sides into sparse canonical multivariate polynomials over in-crate `#![forbid(unsafe_code)]` **`BigInt`**, verifies $c_i \ge 0$, $c_0 > 0$, verifies every $\lambda_j$ is syntactically in the positive cone, and checks coefficient-by-coefficient equality in $O(M \log M)$ time (where $M$ is the number of monomials in the certificate).

#### Sub-Engine 4B: `IntervalCert` (Affine / Taylor-Model Enclosure `<= 1 ULP` -> Opcode `0x0B`)
- **Wall 1 Search (Untrusted):** Handles rational divisions, piecewise bonding curves, fractional powers, and deterministic Zone B/C `F64` / `std.simd` error bounds (with `fp-contract=off`, fixed pairwise reduction trees, IEEE-754-2019 `min`/`max`). Recursively subdivides the input box $B = \prod [a_i, b_i]$ using interval branch-and-bound + Taylor-model remainder enclosures until every leaf sub-box certifies $f(B_\ell) \subseteq [L_\ell, U_\ell]$ within the required tolerance ($\le 1\text{ ULP}$ or exact `Decimal<S>` rounding bound).
- **Wall 2 Check (`0x0B IntervalCert` — Deterministic Polynomial Time):**
  - Wall 2 receives the finite binary subdivision tree of boxes $\{B_\ell\}$ with exact **`BigRat`** endpoints (in-crate safe rational arithmetic, zero IEEE-754 hardware floats in Wall 2!).
  - Wall 2 verifies: (1) the union of leaves completely covers the root domain $B$ (exact boundary equality at every split plane), and (2) exact `BigRat` interval/Taylor evaluation on each leaf satisfies the target inequality. Complexity is strictly linear in the number of leaves and expression nodes.

---

### Engine 5: `2x–4x` Self-Composition Hyperproperty Engine
- **Role:** Proves relational **$k$-safety hyperproperties** ($k \in \{2, 3, 4\}$) that cannot be expressed over a single execution trace—covering distributed concurrency (CALM), retry safety (Idempotency), and security (Mode 3 TINI `Secret<T>` non-interference)—with **+0 new Wall 2 opcodes**.
- **Core Mechanism (Syntactic $k$-Product Lowering):**
  - Given a pure `M0-ANF` transition $f(\vec{x}) \to \vec{y}$, Engine 5 constructs the $k$-way self-composed product program $\text{SelfComp}_k(f)$ over $k$ alpha-renamed disjoint state copies $(\vec{x}^{(1)}, \dots, \vec{x}^{(k)})$, applying lockstep branch alignment when control-flow guards are observationally equivalent (avoiding $2^k$ path explosion).
  - Crucially, Wall 2's `ExtractVC` deterministically mirrors the canonical $k$-copy renaming rule from the `spec` hyperproperty tag (`idempotent`, `commutative`, `associative`, `monotone`, `non_interfering`), binding `vc_sha256` directly to the original `core_m0` AST so Wall 1 cannot cheat on the product construction.

| Arity | Hyperproperty Class | Mathematical Obligation (Discharged as Single-Trace 1-Safety VC) | Gift v1.0 Domain Use Case |
| :---: | :--- | :--- | :--- |
| **`2x`** | **Idempotency** | $f(f(s, e), e) = f(s, e)$ | `Db.tx(idempotency:)` 5-level lattice, E2 Outbox retries |
| **`2x`** | **CALM Monotonicity** | $s_1 \sqsubseteq s_2 \implies f(s_1) \sqsubseteq f(s_2)$ | Coordination-free `std.calm` streaming & CRDTs |
| **`2x`** | **CALM Commutativity** | $f(f(s, a), b) = f(f(s, b), a)$ | Geo-replicated escrow & conflict-free event merges |
| **`2x`** | **Mode 3 TINI Non-Interference** | $s_1 \approx_{\text{Low}} s_2 \implies \text{Obs}(f(s_1)) = \text{Obs}(f(s_2))$ | Proving `Secret<T>` never leaks to public outputs or branch-visible state |
| **`3x`** | **CALM Associativity** | $\text{merge}(\text{merge}(a, b), c) = \text{merge}(a, \text{merge}(b, c))$ | Order-independent parallel reduction & `BoundedFold` |
| **`4x`** | **Diamond Confluence & Cross-Shard Merge** | $\text{merge}(f(s, a), f(s, b)) = f(f(s, a), b)$ across 4 trajectories | Partition-tolerant concurrent state-machine convergence |

- **Proof Output:** Once reduced to a 1-safety VC over $(\vec{x}^{(1)}, \dots, \vec{x}^{(k)})$, the obligation is discharged by **Engines 1, 2, or 4** into standard `GFC1 v2` opcodes (`0x01..0x0B`, `0x10..0x19`).

---

### Engine 6: `WF1` Well-Founded Ranking & Liveness Engine
- **Role:** Automatically proves liveness (`eventually P within D by rank(r)`), Saga drain termination, and Timed Affine MPST deadlock freedom with **+0 new Wall 2 opcodes**.
- **Gift v1.0 Zero-`@` Surface Example (Bounded Settlement Liveness):**
  ```gift
  spec EscrowLiveness for Escrow {
      eventually state == Settled or state == Refunded
          within 30s
          by rank((pending_legs, retry_budget))
  }
  ```
- **Lamport `WF1` (Weak Fairness) Reduction to Ground Single-Step VCs:**
  - Given an inductive invariant $I(s)$ (already proven or synthesized by Engine 3), target liveness predicate $P(s)$, lexicographic ranking tuple $r(s) = (r_1(s), \dots, r_m(s))$ over $\mathbb{Z}^m$, and helpful transition subset $T_{\text{help}} \subseteq T$:
    1. **VC-L1 (Well-Founded Lower Bound):**
       $$I(s) \land \neg P(s) \implies \bigwedge_{i=1}^{m} r_i(s) \ge 0$$
    2. **VC-L2 (No-Stutter-Increase Under Any Action):**
       $$I(s) \land \neg P(s) \land T_{\text{any}}(s, e, s') \implies P(s') \lor \big(r(s') \preceq_{\text{lex}} r(s)\big)$$
    3. **VC-L3 (Strict Descent Under Helpful Action):**
       $$I(s) \land \neg P(s) \land T_{\text{help}}(s, e, s') \implies P(s') \lor \big(r(s') \prec_{\text{lex}} r(s)\big)$$
    4. **VC-L4 (Deadlock Freedom / Enabledness):**
       $$I(s) \land \neg P(s) \implies \text{Enabled}(T_{\text{help}}, s)$$
       *(For Timed Affine MPST channels, mandatory `after(d)` timeout branches guarantee that if a peer stalls, the timeout transition is always enabled, circumventing FLP under partial synchrony.)*
    5. **VC-L5 (Quantitative `within D` Deadline Bound):**
       $$\text{WorstCaseSteps}(r(s_0)) \times \max_{t \in T_{\text{help}}} \text{Timeout}(t) \;\le\; D$$
- **Proof Output:** Every sub-VC (`VC-L1`..`VC-L5`) is a pure single-step ground formula discharged by **Engines 1, 2, or 4** into `0x02 Rup`, `0x03..0x05` EUF/ADT, `0x06 Farkas`, `0x0A PolyCone`, and `0x10..0x19`.

---

## 4. Exact `GFC1 v2` Certificate Coverage & Wall 2 Soundness

### 4.1 Complete `GFC1 v2` Opcode Map (`0x00..0xFF`) & 6-Engine Producer Matrix

*(SSOT Reconciliation Note: In Milestone 23, the 9 ground collection axioms were initially drafted at `0x07..0x0F`. In Milestone 27 Universe Closure #1, M22's 3 core arithmetic axioms remained locked at `0x07..0x09`, M25's nonlinear opcodes were placed at `0x0A..0x0B`, and the 9 collection axioms + `SlabUndoInv` were canonically relocated to `0x10..0x19`, with `0x0C..0x0F` and `0x1A..0x1F` permanently reserved fail-closed.)*

| Opcode | Name | Mathematical Rule Verified by Wall 2 | Producer Engines | Wall 2 Deterministic Complexity |
| :--- | :--- | :--- | :---: | :--- |
| **`0x01`** | `Input` | Asserts negated VC clause extracted by `ExtractVC(syn::ItemFn)` | E1, E2, E3*, E4, E5*, E6* | $O(1)$ |
| **`0x02`** | `Rup` | Reverse Unit Propagation (SAT resolution / bit-blasted `QF_BV`) | E1, E2, E3*, E5*, E6* | $O(\text{trail})$ linear scan |
| **`0x03`** | `EqChain` | Explicit equality transitivity & congruence chain (zero union-find) | E1, E2, E3*, E5*, E6* | $O(\text{chain\_len})$ |
| **`0x04`** | `AdtInj` | Acyclic ADT constructor injectivity ($C(\vec{a}) = C(\vec{b}) \implies a_i = b_i$) | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x05`** | `AdtDisj` | Acyclic ADT constructor distinctness ($C_1(\vec{a}) \ne C_2(\vec{b})$) | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x06`** | `Farkas` | Non-negative `I256` (`[u64; 4]`) linear combination yielding $0 \le c < 0$ | E1, E2, E3*, E5*, E6* | $O(\text{terms})$ checked `I256` |
| **`0x07`** | `SliceLen` | Non-negative slice/`Str<N>` length (`len(s) >= 0`) | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x08`** | `EuclidScale` | Exact `Decimal<S>` / `Money<C>` `I256` Euclidean scaling & rounding residual | E1, E2, E3*, E4, E5* | $O(1)$ checked `I256` |
| **`0x09`** | `NonNegMul` | Non-negative product monotonicity ($a \ge 0 \land b \ge 0 \implies a \cdot b \ge 0$) | E1, E2, E4, E5*, E6* | $O(1)$ |
| **`0x0A`** | `PolyCone` | Exact sparse multivariate Positivstellensatz / SOS / McCormick over safe `BigInt` | E4 (and E3*/E5*/E6* via E4) | $O(M \log M)$ monomial norm |
| **`0x0B`** | `IntervalCert` | Exact rational box subdivision + affine/Taylor enclosure ($\le 1\text{ ULP}$) over safe `BigRat` | E4 (and E3*/E5*/E6* via E4) | $O(\text{leaves} \cdot |e|)$ exact `BigRat` |
| **`0x0C`–`0x0F`** | `RESERVED_FAIL_CLOSED` | Reserved gap (post-M27 relocation of M23 `0x07..0x0F` -> `0x10..0x18`) | *None* | Fail-closed (`E-TCB-UNKNOWN-OPCODE`) |
| **`0x10`** | `OptExhaust` | `Option<T>` exhaustiveness (`Some`/`None` partition) | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x11`** | `CollBounds` | `0 <= len(c) <= cap(c)` for `BoundedVec`/`BoundedMap`/`BoundedSet`/`Str<N>` | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x12`** | `MapEmpty` | `BoundedMap::new()` lookup returns `None`, `len == 0`, `sum == 0` | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x13`** | `MapRoW` | Ground read-over-write (`get(insert(m, k, v), k')`) | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x14`** | `MapDel` | Ground delete-over-map (`get(remove(m, k), k')` & length decrement) | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x15`** | `MapDelta` | Exact $O(1)$ `conserves` sum delta on `BoundedMap` insert/update/remove | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x16`** | `SetAx` | `BoundedSet` membership & cardinality axioms | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x17`** | `VecPushPop` | `BoundedVec` push/pop length & element ground axioms | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x18`** | `VecSet` | `BoundedVec` in-bounds index read-over-write axiom | E1, E2, E3*, E5*, E6* | $O(1)$ |
| **`0x19`** | `SlabUndoInv` | HFT `step_in_place` structural inverse `UndoJournal` rollback axiom | E1, E2, E3*, E5* | $O(1)$ |
| **`0x1A`–`0x1F`** | `RESERVED_FAIL_CLOSED` | Reserved for future zero-bloat polynomial-time extensions | *None* | Fail-closed (`E-TCB-UNKNOWN-OPCODE`) |
| **`0xFF`** | `DevHole` | Dev-only placeholder (`decide` / unverified `--dev` guard) | Dev mode only | **Hard error** in `--strict`/`--release` |
| **`0x00`, `0x20`–`0xFE`** | *Unassigned* | Invalid opcode | *None* | Fail-closed (`E-TCB-UNKNOWN-OPCODE`) |

*Note: Engines marked with `*` (E3 `Spacer`, E5 `SelfComp`, E6 `WF1`) are structural reducers: they decompose CHC, $k$-safety, and liveness obligations into ground 1-safety VCs that are then certified by E1, E2, or E4 using the exact same closed opcode set `0x01..0x19`.*

### 4.2 Byte-Exact `GFC1 v2` Wire & Integrity Contract
- **80-Byte Little-Endian Header:** `magic("GFC1")`, `ver(2)`, `flags`, `total_len`, `section_count`, `ast_fn_sha256([u8; 32])`, `vc_sha256([u8; 32])`.
- **Contiguous Sorted Section Directory:**
  - `0x0001 META`: Producer provenance tag, `VerifiedModulo(assumptions)` ledger (if any), and Evidence Lattice level.
  - `0x0002 TERMS`: Topologically sorted acyclic `Term` DAG (`child_idx < node_idx` enforced in one pass).
  - `0x0003 CLAUSES`: Canonical ULEB128/SLEB128 clauses with strictly ascending literal IDs.
  - `0x0004 STEPS`: Linearly ordered proof steps using opcodes `0x01..0x19` (each referencing only earlier step indices).
  - `0x0005 WITNESS`: `AntiTautologyWitness` (`SAT(spec)` and `SAT(!spec)` models bound to `pred_ast_sha256`, evaluated with checked `core_m0` overflow parity).
- **Trailing 32-Byte SHA-256 Digest:** Computed exclusively with `sha2` under prefix-free injective domain framing `GIFT:GFC1:FILE:V1\0`.

### 4.3 Theorem: Wall 2 Soundness & Closed-TCB Invariance
**Theorem (Portfolio-Agnostic Wall 2 Soundness):**
For any `core_m0` function or `design` $F$, any specification $\varphi$ (safety, `conserves`, nonlinear `poly_cone`/`interval_cert`, $k$-safety hyperproperty, or `WF1` liveness), and any `GFC1 v2` byte slice $\pi$ produced by **any** combination of untrusted Wall 1 engines (including adversarial or buggy solvers and AI-synthesized hints):
$$\text{Wall2::verify\_bundle}(F, \varphi, \pi) = \text{Ok}(\text{Proven}) \implies \llbracket F \rrbracket_{\text{core\_m0}} \models \varphi$$

**Proof Sketch:**
1. **Dependency & Determinism Closure:** `gift-verifier` depends solely on `{syn, sha2}`, enforces `#![forbid(unsafe_code)]`, performs zero I/O or search, and enforces `prealloc <= remaining / min_elem` (preventing allocation DoS).
2. **VC Binding:** Wall 2 re-parses $F$ with `syn`, enforces `core_m0` purity (no `unsafe`, no panics, acyclic `M0-ANF`, static stack bound $\le \text{thread\_stack} / 4$), re-derives the canonical VC (including canonical $k$-copy renaming for Engine 5 and `WF1` sub-VCs for Engine 6), and rejects any mismatch against `ast_fn_sha256` or `vc_sha256`.
3. **Local Step Soundness:** Each opcode in `0x01..0x19` is a locally sound inference rule over exact $\mathbb{Z}$ / $\mathbb{Q}$ / acyclic ADT / finite-map semantics (`I256` checked $\mathbb{Z}$-homomorphism for `0x06`, exact sparse `BigInt` polynomial identity for `0x0A`, exact `BigRat` domain covering + interval enclosure for `0x0B`). Every step is verified in deterministic polynomial time.
4. **Non-Vacuity & Anti-Laundering:** Section `0x0005 WITNESS` proves $\varphi$ is neither vacuously true nor contradictory; the Evidence Lattice rule (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`) rejects any `Proven` claim depending on a `Dst` or `Trust` lemma unless explicitly downgraded to `VerifiedModulo`. $\blacksquare$

---

## 5. The Honest Boundary Line: Handling the Remaining ~5% Cleanly

By **Fundamental Law #1** (Turing's Halting Problem, Rice's Theorem, and Matiyasevich's negative solution to Hilbert's 10th Problem / undecidability of `QF_NIA`), **no sound automatic verifier can reach 100% completeness**. Gift v1.0 refuses to hide this behind silent timeouts, unsound heuristics, or unverified assumptions.

### 5.1 Explicit Taxonomy of the ~5% Residual Frontier
1. **Arbitrary High-Degree Diophantine Conjectures (`QF_NIA`):** Nonlinear integer equations requiring unbounded algebraic number theory or degree-unbounded Positivstellensatz witnesses beyond `PolyCone`'s configured degree ceiling.
2. **Global Transcendental Identities:** Symbolic properties of $\exp, \ln, \sin, \cos$ over unbounded domains that cannot be enclosed by a finite `BigRat` Taylor subdivision tree in `IntervalCert`.
3. **Unbounded Alternating Quantifiers & Higher-Order Properties:** Properties of the form $\forall x\,\exists y\,\forall z\dots$ over unbounded collections or higher-order closures.
4. **Cryptographic Hardness Assumptions:** Computational indistinguishability (e.g., SHA-256 preimage resistance, AEAD IND-CCA2) that are axiomatized at the `std.crypto` FFI boundary rather than derived from first principles.
5. **Deep Emergent Distributed Consensus Liveness:** Multi-node asynchronous consensus protocols (Raft/Paxos/BFT) under arbitrary network partitions, which cross into **Fundamental Law #5** (CAP/FLP).

### 5.2 Three-Layer Honest Mitigation & Escalation Protocol

When all 6 engines exhaust their budget on a VC (and no counterexample is found), Gift executes a deterministic, auditable 3-stage escalation:

#### Stage 1: `MARCO` MUS / MCS Diagnostic Engine (Exact Conflict Pinpointing)
- Before asking the engineer to guess why a proof failed, the `z3` worker pool runs **MARCO** (Minimal Unsatisfiable Subset / Minimal Correction Subset enumeration, bounded by `gift.toml [limits.verify.marco]`, default `max_mus = 3`).
- Translates SMT core indices back into **plain Gift source spans** and concrete `Decimal<S>` / `Money<C>` values, showing the exact 2–3 clauses that conflict or the exact nonlinear sub-expression where `PolyCone`/`IntervalCert` stalled—plus an optional bounded **Untrusted CEGIS Ghost-Hint Loop** (at most `max_cegis_iters = 5` candidate ghost lemmas, strictly verified through Wall 2; never trusted).

#### Stage 2: `by dst` — Deterministic Simulation & Coverage Fuzzing (`Evidence::Dst`)
- For complex state-space or consensus properties (such as multi-node Raft/Paxos or deep multi-step AMM arbitrage), engineers explicitly downgrade the proof obligation to **`by dst`** (zero-`@` syntax):
  ```gift
  spec StableSwapArbitrageBound for CurvePool {
      must invariant_drift_bps <= 1 by dst(seeds: 100_000, faults: FullNetMesh)
  }
  ```
- Executed on Gift's bit-exact single-threaded DST VM (`ChaCha8Rng`, `BTreeMap`, deterministic total-order scheduler) paired with `bolero` coverage-guided fuzzing, `ddmin_dst` 1-minimal causal-cone shrinking, and the DST-to-SMT BMC bridge.
- Tagged **`Evidence::Dst`** in `GFI1 v2` and `GFC1 v2`. Downstream `Proven` specs **cannot** silently rely on a `Dst` spec (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`).

#### Stage 3: `by trust(reason:, ticket:, expires:)` — Auditable Time-Bombed Escape Hatch (`Evidence::Trust`)
- When a business deadline requires shipping a Zone B/C (or explicitly audited) boundary whose ~5% mathematical obligation cannot yet be discharged:
  ```gift
  spec ExoticBondingCurve {
      must price_monotonic(supply)
          by trust(
              reason: "Transcendental sigmoid curve pending Taylor-box split",
              ticket: "FIN-4821",
              expires: "2027-03-01"
          )
  }
  ```
- **Hard Architectural Guardrails:**
  1. **Checked Runtime Guard:** Lowers to an explicit checked runtime assertion returning `CoreErr` (never UB, never silent panic).
  2. **Mandatory Expiration & Ticket:** Missing `reason`, `ticket`, or `expires` is a hard compile error; past `expires`, `--strict` / `--release` fails closed (`E-VER-TRUST-EXPIRED`).
  3. **Zero Proof Laundering:** `Proven ≻ Dst ≻ Trust` is enforced by Wall 2. Any caller that depends on a `Trust` obligation is tainted as `VerifiedModulo` unless it independently discharges the obligation.
  4. **Emergency Hotfix Isolation (`EV-3`):** `gift build --emergency-hotfix --incident INC-...` can temporarily waive an expired `by trust` date (recording an immutable `TrustExpiredOverride` entry in `GFAUDIT1`), but can **never** weaken, bypass, or forge any `Proven` `GFC1 v2` certificate.

### 5.3 `--dev` vs `--strict` / `--release` Enforcement Matrix

| Condition | `--dev` / LSP Mode | `--strict` / `--release` Mode |
| :--- | :--- | :--- |
| **Engines 1–6 produce valid `GFC1 v2` (`0x01..0x19`)** | `Evidence::Proven` (cached in `GFTPC001`) | `Evidence::Proven` (independently re-checked by Wall 2 `{syn, sha2}`) |
| **Engine 2 Alethe `hole` / `trust` step** | Routed to Engine 4 or `W-VERIFY-UNKNOWN` | **Hard Error** (`E-VER-WALL2-REJECT`) unless discharged via `0x0A`/`0x0B` |
| **All 6 engines timeout (`unknown`)** | `W-VERIFY-UNKNOWN` + `0xFF DevHole` runtime guard + `MARCO` MUS + `bolero` target | **Hard Error** (`E-SOLVER-001`) with `MARCO` MUS + 1-line lemma/`by dst`/`by trust` fix |
| **`by dst(...)`** | Runs fast DST seed budget (`Evidence::Dst`) | Runs full CI DST seed budget (`Evidence::Dst`; cannot feed `Proven`) |
| **`by trust(reason:, ticket:, expires:)`** | Allowed with `CoreErr` guard (`Evidence::Trust`) | Allowed only if unexpired (`Evidence::Trust`); expired requires `--emergency-hotfix` |
| **`0xFF DevHole` / unresolved `decide`** | Allowed (`W-VERIFY-UNKNOWN`) | **Hard Error** (`E-UNRESOLVED-DECIDE` / `E-VER-WALL2-REJECT`) |

---

## 6. 25-Point Supreme Audit Constitution Compliance Checklist

- **Law #1 (Zero-Fear-of-Backend-Complexity):** All 6 engines (CDCL(T)+SPFA, `cvc5`+`carcara`, `z3`+`Spacer`, `PolyCone`+`IntervalCert`, `2x–4x` Self-Composition, `WF1` Ranking) are absorbed entirely behind Wall 1; the user writes clean, declarative `must` / `conserves` / `eventually ... within ... by rank(...)` specs.
- **Law #4 & #6 (Zero-`@` Surface & 30 Frozen Keywords):** Zero `@` tokens; all proof tactics (`by smt`, `by poly_cone`, `by interval_cert`, `by rank(...)`, `by dst`, `by trust(...)`) use contextual `by` clauses with `+0` new global reserved words.
- **Law #9 (Zero Arbitrary Magic-Number Limits):** Zero Wall 2 LOC caps; all solver timeouts, conflict caps, worker recycle counts, `PolyCone` degrees, and `MARCO` MUS counts live in `gift.toml [limits.verify.*]`.
- **Law #10 (Wheel-First Anti-NIH):** Reuses `cvc5`, `carcara`, `z3` (`Spacer`), and `bolero`/`proptest` outside Wall 2 via clean subprocess/crate boundaries (zero C++ FFI).
- **Law #11 & #13 (Honest Law #1 Boundary & Strict Evidence Lattice):** Explicitly demarcates the ~5% undecidable frontier and enforces `Proven ≻ Dst ≻ Trust` with zero proof laundering and `MARCO` MUS diagnostics.
- **Law #12 (Wall 2 `{syn, sha2}` Hygiene):** All 6 engines compile down to the exact closed `GFC1 v2` opcode set (`0x01..0x19`, fail-closed on `0x00`, `0x0C..0x0F`, `0x1A..0xFE`), checked in deterministic polynomial time with `{syn, sha2}` only and `#![forbid(unsafe_code)]`.
