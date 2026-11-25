# 71. Gift v1.0 Irreversible Lock: `spec` Expressiveness Completeness & Total Desugaring Equivalence into Core $\lambda_{\text{Gift}}$ v2 (Problems A6c & A6d)

> **Document ID:** `71_V1_LOCK_SPEC_EXPRESSIVENESS_COMPLETENESS_AND_DESUGAR_EQUIV.md`  
> **Milestone:** Milestone 39 — v1.0 Irreversible Architectural Locks (**Pure Design Only — Zero Rust Implementation**)  
> **Problems Solved:** **A6c** (`spec` Expressiveness Completeness Audit Across All 8 Enterprise Invariant Classes + Law 11 Honest Boundary) & **A6d** (Total Compositional Desugaring Equivalence Proof `Desugar : Surface -> Core λ_Gift v2` Across All 12 Surface Sugars)  
> **Authoritative SSOT Anchors:**
> - `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws L01–L25)
> - `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Core $\lambda_{\text{Gift}}$ v2 Syntax, Typing, Small-Step Semantics, Theorems 1–5)
> - `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md` (`PREC-02` `a |> f()?`, Operator Precedence, Zero-`@`)
> - `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md` (Frozen 30-Keyword LL(2)+Pratt EBNF)
> - `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (ACI `! E1 | E2`, 3-Tier `?` Lifting, Remy Rows, Skolemization)
> - `40_AUDIT_FLOW_SMT_ARITHMETIC_AND_DIMENSION_RULES.md` (Flow-SMT Gen/Kill/Epoch-Bump & `EuclidScale`)
> - `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` (`load_any`, Typestate `match`, Linear `reenter<S>`)
> - `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md` (`spec Name(params)`, Default `by smt`, 6-Engine Portfolio, Evidence Lattice)
> - `57_ENGINEERING_DETAIL_WALL1_TO_WALL2_GFC1_V2_BINARY_PROTOCOL.md` (`GFC1 v2` Binary Wire Format, `0x01..0x19` + `0xFF`, `{syn, sha2}` TCB)
>
> **Constitutional Lock Verdict:** **100% SEALED** — **8/8 Enterprise Invariant Classes** expressible in 1–3 lines (`0` SMT-LIB escapes, `0` `@`, `+0` global keywords), **12/12 Surface Sugars** proven total, terminating, type/effect-preserving, and **`+0 LOC` / `+0 crates` / `+0 opcodes`** in Wall 2 `gift-verifier` (`{syn, sha2}`).

---

## Executive Summary

Before freezing Gift v1.0, two irreversible language-design questions must be mathematically closed:

1. **Problem A6c — `spec` Expressiveness Completeness:** Can Gift's zero-`@`, 9-clause `spec` language express *every* major enterprise invariant class—from simple value refinements and multi-currency conservation to SLA liveness, hyperproperties (idempotency, CALM commutativity, Mode 3 TINI), and chaos DST—in **1 to 3 idiomatic lines** with **zero SMT-LIB escape hatches**, **zero `@` attributes**, and **zero new keywords**, while lowering cleanly into the frozen `GFC1 v2` (`0x01..0x19`) / `Evidence::Dst` proof obligations? And where exactly is the honest mathematical boundary (Constitution Law 11) deferred to v2.0?
2. **Problem A6d — Total Desugaring Equivalence (`Desugar : Surface -> Core λ_Gift v2`):** Does *every* ergonomic surface sugar added through Milestones 30–38—all 12 of them—admit a **total, terminating, compositional, type- and effect-preserving translation** $\llbracket \cdot \rrbracket$ into Core $\lambda_{\text{Gift}}$ v2 with **zero Wall 2 TCB expansion (`+0 LOC`)**?

This specification locks both proofs permanently for Gift v1.0.

---

# PART 1: Problem A6c — `spec` Expressiveness Completeness Audit (All 8 Enterprise Invariant Classes)

## 1.1 Hard Constraints Audited Across Every Class

Every formulation in §1.2 strictly satisfies all six v1.0 surface and formal invariants:

| Constraint | Requirement |
| :--- | :--- |
| **Zero SMT-LIB Escapes** | No `(assert ...)`, `(forall ...)`, `smt_raw`, or solver-specific pragmas anywhere in surface code. |
| **Zero `@` Attributes** | `TokenKind::At` remains deleted from the lexer (`E-LEX-NO-AT`, Law 4). |
| **Zero New Keywords** | Strictly within the 30 frozen global reserved words (Law 6); all `spec` clauses and `by` tactics are contextual LL(2)-disjoint. |
| **1–3 Line Idiomatic Surface** | Every enterprise invariant body is 1–3 lines of readable, domain-native Gift using `&&`/`||`, `==>`/`<==>`, `.Variant`, `Design<*>`, 1-level `_`, and default `by smt` elision. |
| **Exact `GFC1 v2` / `Dst` Grounding** | Every class specifies its exact `0x0001 META` `vc_kind`, `evidence_tier`, Wall 1 engine(s), and Wall 2 `GFC1 v2` opcodes (`0x01..0x19`) or honest `Evidence::Dst` record. |
| **Zero Proof Laundering (Law 13)** | `Evidence::Proven` $\succ$ `Evidence::Dst` $\succ$ `Evidence::Trust` is strictly enforced; simulation/fuzzing never emits `Evidence::Proven`. |

---

## 1.2 Exhaustive 8-Class Enterprise Invariant Audit

### Class 1: Value & Refinement Bounds

- **Enterprise Role:** Preventing invalid monetary amounts, out-of-range basis points, negative quantities, and malformed bounded strings at ingress and across pure domain transformations.
- **Idiomatic Gift `spec` Formulation (1–3 lines):**
  ```gift
  export type BasisPoints = U16 when self <= 10_000
  export spec FeeBounds(principal: Money<Usd>, bps: BasisPoints) {
      when principal > 0.00_usd
      must calc_fee(principal, bps) >= 0.00_usd && calc_fee(principal, bps) <= principal
  }
  ```
- **Lowering & Exact `GFC1 v2` Proof Obligation:**
  - **Wall 1 Engine:** Engine 1 (Tier 1 in-process `QF_IDL` / Intervals / EUF $\to$ fallback `cvc5`+`carcara` Alethe).
  - **`META.vc_kind`:** `0x04 VerifyIngress` (for `type ... when` constructor & `verify_taint` gates) and `0x01 PostCond` (for `FeeBounds`).
  - **`GFC1 v2` Opcodes:** `0x01 Input`, `0x02 Rup`, `0x06 Farkas` (exact `I256` linear bounds), `0x08 EuclidScale` (single-rounding `I256` `bps / 10_000` fee quantization), `0x09 NonNegMul` (sign-monotone product `principal * bps >= 0`).
  - **Non-Vacuity Gate:** Mandatory Section `0x0005 WITNESS` (`AntiTautologyWitness` with concrete `sat_model` and `unsat_model` evaluated by Wall 2's checked `core_m0` interpreter) proving the `when` predicate is neither vacuous (`false`) nor tautological (`true`).
  - **Evidence Tier:** **`Evidence::Proven`** (`evidence_tier = 0x01`).

---

### Class 2: Single-Entity State Invariants (`must`)

- **Enterprise Role:** Perpetually maintained aggregate invariants coupling mutable fields and typestate variants across all `init` and `on` transitions of a persistent `design`.
- **Idiomatic Gift `spec` Formulation (1–3 lines):**
  ```gift
  spec EscrowLaws for Escrow {
      must funded_usd >= refunded_usd && funded_usd > 0.00_usd
      must self is .Settled ==> settled_at is .Some
  }
  ```
- **Lowering & Exact `GFC1 v2` Proof Obligation:**
  - **Wall 1 Engine:** Stage 0B (`SYN-TAG-COUPLE` state-tag coupling) + Engine 2 (`z3` Spacer CHC) with **Proof Erasure** into 3 ground Floyd–Hoare VCs (`VC-1` Base `Init(s_0) ==> I(s_0)`, `VC-2` Consecution `I(s) && Guard && Step_m ==> I(s')`, `VC-3` Safety `I(s) ==> P(s)`), discharged by Engine 1 (`cvc5`+`carcara`).
  - **`META.vc_kind`:** `0x02 Invariant` (plus `0x07 SchemaLens` for any `SchemaLens<Old, New>` rolling migration targeting `Escrow`).
  - **`GFC1 v2` Opcodes:** `0x01 Input`, `0x02 Rup`, `0x03 EqChain`, `0x04 AdtInj`, `0x05 AdtDisj` (state discriminant separation), `0x06 Farkas` (`funded_usd >= refunded_usd`), `0x10 OptExhaust` (`settled_at == None || settled_at == Some(_)`).
  - **Evidence Tier:** **`Evidence::Proven`** (`evidence_tier = 0x01`).

---

### Class 3: Cross-Entity & Multi-Currency Conservation (`conserves ... residual`)

- **Enterprise Role:** Double-entry accounting, multi-account transfers, FX escrow settlement with deterministic rounding dust, and sharded ledger balance conservation without quantifier blowup.
- **Idiomatic Gift `spec` Formulation (1–3 lines):**
  ```gift
  export spec MultiCurrencyConservation(escrows: Vec<Escrow<*>>, book: TreasuryBook) {
      conserves "usd-balance": sum(escrows, _.funded_usd - _.refunded_usd) + book.usd_nostro
      conserves "eur-fx-book": book.eur_nostro + book.rounding_dust_eur residual fx_dust_eur
  }
  ```
- **Lowering & Exact `GFC1 v2` Proof Obligation:**
  - **Wall 1 Engine:** Stage 0C Structural Frame Law (`SYN-DELTA-UPDATE`, `SYN-SLICE-FRAME` over sorted distinct `WorkingSet<K, V, W>`) + Engine 1 (`cvc5`+`carcara`). Existential `Escrow<*>` projects common fields (`funded_usd`, `refunded_usd`) unconditionally via `EXIST-FIELD-COMMON`; unary 1-level `_` binds both occurrences to `__p0` via `PLACEHOLDER-UNARY-SAME`.
  - **`META.vc_kind`:** `0x03 Conservation` + `0x08 SliceFrame` (`VC-4` Skolem frame check proving $\forall k_0 \notin W.\, \text{get}(s', k_0) = \text{get}(s, k_0)$).
  - **`GFC1 v2` Opcodes:** `0x01 Input`, `0x02 Rup`, `0x06 Farkas` ($\Delta_{\text{escrow}} + \Delta_{\text{book}} = 0$), `0x08 EuclidScale` (exact `I256` FX rounding residual bound), `0x13 MapRoW` (aliasing/distinct-key preservation), `0x15 MapDelta` (`sum(put(m, k, v')) == sum(m) - v + v'`, zero quantifiers in Wall 2).
  - **Evidence Tier:** **`Evidence::Proven`** (`evidence_tier = 0x01`).

---

### Class 4: Global Uniqueness (`unique`)

- **Enterprise Role:** Preventing duplicate idempotency keys, duplicate external invoice references, or duplicate active seats across bounded in-memory aggregates and persistent multi-tenant tables.
- **Idiomatic Gift `spec` Formulation (1–3 lines):**
  ```gift
  export spec UniqueInvoiceRefs(invoices: BoundedMap<InvoiceId, Invoice<*>, 4096>) {
      unique _.external_ref in invoices
  }
  ```
- **Lowering & Exact `GFC1 v2` Proof Obligation:**
  - **Wall 1 Engine:** Engine 1 + Engine 2 (`z3` Spacer CHC). In Zone A `core_m0`, `unique f in coll` lowers to the ground pair-injectivity invariant:
    $$\forall k_1, k_2.\; (k_1 \neq k_2 \land \text{get}(m, k_1) = \text{Some}(v_1) \land \text{get}(m, k_2) = \text{Some}(v_2)) \implies f(v_1) \neq f(v_2)$$
    instantiated inductively via fresh Skolem keys $(k_1, k_2)$ on every mutating `put`/`insert` transition (coupled with a companion Zone A `BoundedSet<Key, 4096>` or `BoundedMap` reverse index checked by `0x16 SetAx`). In Zone B `design ... in Db`, `gift-codegen-sql` additionally projects a tenant-scoped Postgres `UNIQUE (tenant_id, external_ref)` index into the zero-lock DDL migration plan (`EXPAND -> BACKFILL -> CONTRACT`).
  - **`META.vc_kind`:** `0x02 Invariant` (inductive step on `insert`/`put`/`del`).
  - **`GFC1 v2` Opcodes:** `0x01 Input`, `0x02 Rup`, `0x03 EqChain` (injectivity contrapositive), `0x04 AdtInj`, `0x12 MapEmpty`, `0x13 MapRoW`, `0x14 MapDel`, `0x16 SetAx` (membership disjointness guard before insert).
  - **Evidence Tier:** **`Evidence::Proven`** (`evidence_tier = 0x01`) for Zone A bounded aggregates and single-design transitions; DB-level enforcement guaranteed jointly by `UNIQUE` constraint + `DbErr.UniqueViolation` handling.

---

### Class 5: Temporal Liveness & SLA Deadlines (`eventually ... within ... by rank`)

- **Enterprise Role:** Proving that escrows, payment authorizations, and timed workflows cannot deadlock or stall forever and must reach a terminal state within a contractual SLA window.
- **Idiomatic Gift `spec` Formulation (1–3 lines):**
  ```gift
  spec EscrowSlaLiveness for Escrow {
      eventually self is .Settled || self is .Refunded within 72h by rank(escrow_rank(self))
  }
  ```
  *(Or with automatic linear ranking synthesis: `eventually self is .Settled || self is .Refunded within 72h by rank`.)*
- **Lowering & Exact `GFC1 v2` Proof Obligation:**
  - **Wall 1 Engine:** Engine 4 (`WF1` Liveness & Ranking Engine) lowering via **Proof Erasure** into **5 ground VCs (`VC-L1..VC-L5`)** independently re-extracted by Wall 2:
    1. `VC-L1` (Well-Foundedness): $\hat{I}(s) \land \neg P(s) \implies r(s) \ge 0$
    2. `VC-L2` (Helpful Progress): $\hat{I}(s) \land \neg P(s) \land \text{HelpfulStep}(s, e, s') \implies r(s') \le r(s) - 1$
    3. `VC-L3` (Stuttering Non-Increase): $\hat{I}(s) \land \neg P(s) \land \text{OtherStep}(s, e, s') \implies r(s') \le r(s)$
    4. `VC-L4` (Quantitative SLA Bound): $\hat{I}(s) \land \neg P(s) \implies r(s) \cdot \Delta_{\text{step}} \le D_{\text{rem}}(s)$
    5. `VC-L5` (Enabledness / Timeout Fallback): $\hat{I}(s) \land \neg P(s) \implies \text{HelpfulEnabled}(s)$ (discharged by mandatory local `after(d)` timeout transition on `LogicalMono`, guaranteeing progress even under total peer silence).
  - **`META.vc_kind`:** `0x05 WF1Rank`.
  - **`GFC1 v2` Opcodes:** `0x01 Input`, `0x02 Rup`, `0x04 AdtInj`/`0x05 AdtDisj`, `0x06 Farkas` (and `0x0A PolyCone` if nonlinear rank), `0x10..0x18` as needed. **+0 liveness opcodes in Wall 2.**
  - **Evidence Tier:** **`Evidence::Proven`** (`evidence_tier = 0x01`) for single-design / Timed-Affine-MPST bounded liveness under partial synchrony. *(Honest FLP Law 11 boundary: multi-node asynchronous consensus liveness under arbitrary partitions is strictly **`Evidence::Dst`**.)*

---

### Class 6: Hyperproperties (Idempotency, CALM Commutativity, Mode 3 TINI Non-Interference)

- **Enterprise Role:** Relational 2-trace and 3-trace guarantees critical to distributed retries, CRDT/CALM coordination-free merging, and zero-leakage cryptographic/PII handling (`Secret<T>`).
- **Idiomatic Gift `spec` Formulations (1–3 lines each):**
  ```gift
  export spec DistributedAndSecurityHyperproperties(s: LedgerSlice, a: Delta, b: Delta, u1: UserCtx, u2: UserCtx) {
      must idempotent(apply_refund)
      must commutative(merge_delta)
      when u1.pub == u2.pub must quote_fee(u1) == quote_fee(u2)
  }
  ```
  *(Equivalently written explicitly as `apply_refund(apply_refund(s, a), a) == apply_refund(s, a)`, `merge_delta(merge_delta(s, a), b) == merge_delta(merge_delta(s, b), a)`, or prelude shorthand `must non_interfering(quote_fee)` for `Secret<T>` inputs.)*
- **Lowering & Exact `GFC1 v2` Proof Obligation:**
  - **Wall 1 Engine:** Engine 5A ($k$-Way Self-Composition, $k \in \{2, 3, 4\}$). Constructs the canonical $\alpha$-renamed product program $\text{SelfComp}_k(M_0)$ by suffixing every SSA symbol $v$ in copy $j \in \{0, \dots, k-1\}$ with deterministic tag `v#copy_j`. Wall 2's `ExtractVC` mirrors this exact $\alpha$-renaming when `META.vc_kind == 0x06 SelfComp`, so `vc_sha256` binds the product VC identically across both walls.
  - **Mode 3 TINI Synergy:** For `Secret<T>` parameters, Core $\lambda_{\text{Gift}}$ v2's static IFC type system (Theorem 3, Doc 20) already enforces TINI structurally (blocking `Display`, `Codec`, `Persist`, `size_of`, and branching on `Secret<T>` outside `std.crypto.ct`); `must non_interfering(f)` adds a semantic Wall 2 proof over `M0-ANF` even for functions that perform controlled constant-time arithmetic over secret-labeled inputs.
  - **`META.vc_kind`:** `0x06 SelfComp`.
  - **`GFC1 v2` Opcodes:** `0x01 Input`, `0x02 Rup`, `0x03 EqChain`, `0x06 Farkas`, `0x08 EuclidScale`, `0x13 MapRoW`, `0x15 MapDelta` (and `0x0A PolyCone` if nonlinear). **+0 hyperproperty opcodes in Wall 2.**
  - **Evidence Tier:** **`Evidence::Proven`** (`evidence_tier = 0x01`).

---

### Class 7: State-Transition Postconditions (`on ... { must ... old(...) }`)

- **Enterprise Role:** Exact relational contracts tying pre-state `old(...)` fields, transition inputs, narrowed `Ok` `result`, and post-state fields/typestate tags (including atomic rollback on `err(e)`).
- **Idiomatic Gift `spec` Formulation (1–3 lines):**
  ```gift
  spec RefundPostconditions for Order {
      on finalize_refund { must self is .Refunded && refunded_usd == old(refunded_usd) + amt && total_usd == old(total_usd) }
      on finalize_refund err(_) { must self == old(self) }
  }
  ```
- **Lowering & Exact `GFC1 v2` Proof Obligation:**
  - **Wall 1 Engine:** Engine 1 (Tier 1 + `cvc5`/`carcara`) + Stage 0A (`SYN-FRAME-FIELD` auto-framing unmodified fields so `total_usd == old(total_usd)` discharges immediately).
  - **Static Legality Gate:** Dual-context temporal judgment $\Gamma_{\text{pre}};\ \Gamma_{\text{post}};\ \text{TwoState} \vdash_{\text{spec}} \text{old}(e) : \tau$ (`SPEC-OLD-OK`) statically enforces `E-SPEC-INVALID-OLD` (`P2.5`, `spec_immutable: true`) against `old(old(...))`, `old(result)`, `old(err)`, or `old(...)` in 1-state clauses.
  - **`META.vc_kind`:** `0x01 PostCond`.
  - **`GFC1 v2` Opcodes:** `0x01 Input`, `0x02 Rup`, `0x03 EqChain`, `0x04 AdtInj`/`0x05 AdtDisj`, `0x06 Farkas`, `0x13 MapRoW`, `0x19 SlabUndoInv` (for HFT `step_in_place` rollback on `err(_)`).
  - **Evidence Tier:** **`Evidence::Proven`** (`evidence_tier = 0x01`).

---

### Class 8: Executable Scenarios, Property Testing & Chaos DST (`example` / `property` / `simulate`)

- **Enterprise Role:** Concrete regression examples, QuickCheck/Bolero property fuzzing, and deterministic simulation testing (DST) of multi-node network partitions, clock skew, crash-restarts, and Saga compensation under `ChaCha8Rng` + `GFTREC01` replay.
- **Idiomatic Gift `spec` Formulation (1–3 lines per clause):**
  ```gift
  export spec RefundChaosSuite {
      example happy_refund expect .Ok(_) { run_refund(sample_order(), 25.00_usd) }
      property fee_monotone(a: PositiveUsd, b: PositiveUsd) cases 5000 when a <= b { assert(calc_fee(a, 250) <= calc_fee(b, 250)) }
      simulate partition_recovery(seeds: 10_000) with Chaos.partition(rate: 0.2, reorder: true) { drive_refund_saga() }
  }
  ```
- **Lowering & Exact `Dst` Proof Obligation:**
  - **Wall 1 / Runtime Engine:** Engine 5B (`gift sim` single-threaded deterministic DST VM using `ChaCha8Rng`, `BTreeMap`, total-order scheduler, `bolero` coverage fuzzing, `ddmin_dst` failure shrinking, and `GFTREC01` deterministic trace recording for `gift replay`).
  - **`META.vc_kind` & `evidence_tier`:** **NEVER emits `Evidence::Proven`!** Records `evidence_tier = 0x02 (Dst)` in `GFC1 v2` section `0x0001 META` (seed range, fault profile digest, and coverage hash), with `0` claim of mathematical refutation.
  - **Proof-Laundering Guard (Law 13):** Wall 2 has **zero opcode** for "DST passed $N$ seeds". Any `Evidence::Proven` clause attempting to depend on a `by dst` / `simulate` lemma is unconditionally rejected by Wall 2 with `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`.
  - **Evidence Tier:** **`Evidence::Dst`** (`evidence_tier = 0x02`, strictly!).

---

## 1.3 Complete 8-Class Expressiveness Completeness Matrix

| # | Enterprise Invariant Class | Surface `spec` Clauses | Lines | SMT-LIB / `@` / New KW | Wall 1 Engine(s) | `META.vc_kind` | Wall 2 `GFC1 v2` Opcodes | Resulting Evidence Tier |
| :-: | :--- | :--- | :-: | :-: | :--- | :--- | :--- | :--- |
| **1** | **Value & Refinement Bounds** | `type ... when`, `when` + `must` | 1–3 | `0 / 0 / 0` | E1 (Tier 1 + `cvc5`/`carcara`) | `0x04 VerifyIngress`, `0x01 PostCond` | `0x01`, `0x02`, `0x06`, `0x08`, `0x09` + `0x0005 WITNESS` | **`Evidence::Proven`** |
| **2** | **Single-Entity State Invariants** | `spec S for D { must ... }` | 1–3 | `0 / 0 / 0` | Stage 0B + E2 (`Spacer` CHC) $\to$ E1 | `0x02 Invariant` | `0x01..0x06`, `0x10` | **`Evidence::Proven`** |
| **3** | **Cross-Entity / FX Conservation** | `conserves ... residual` + `Design<*>` + `_` | 1–3 | `0 / 0 / 0` | Stage 0C (`SYN-SLICE-FRAME`) + E1 | `0x03 Conservation`, `0x08 SliceFrame` | `0x01`, `0x02`, `0x06`, `0x08`, `0x13`, `0x15` | **`Evidence::Proven`** |
| **4** | **Global Uniqueness** | `unique _.k in coll` | 1–2 | `0 / 0 / 0` | E1 + E2 (`Spacer` CHC) + SQL DDL | `0x02 Invariant` | `0x01..0x04`, `0x12..0x14`, `0x16` | **`Evidence::Proven`** (Zone A) + `UNIQUE` DDL |
| **5** | **Temporal Liveness & SLA** | `eventually P within D by rank(...)` | 1–2 | `0 / 0 / 0` | E4 (`WF1` 5-VC Proof Erasure) $\to$ E1/E3 | `0x05 WF1Rank` | `0x01..0x06`, `0x0A`, `0x10..0x18` | **`Evidence::Proven`** (bounded) / **`Dst`** (FLP async) |
| **6** | **Hyperproperties (Idem/CALM/TINI)** | `idempotent`, `commutative`, `non_interfering` | 1–3 | `0 / 0 / 0` | E5A ($2\times$–$4\times$ `SelfComp`) $\to$ E1/E3 | `0x06 SelfComp` | `0x01..0x0A`, `0x13`, `0x15` | **`Evidence::Proven`** (+ Mode 3 IFC) |
| **7** | **Transition Postconditions** | `on m { must ... old(...) }` | 1–3 | `0 / 0 / 0` | Stage 0A (`SYN-FRAME`) + E1 | `0x01 PostCond` | `0x01..0x09`, `0x13`, `0x19` | **`Evidence::Proven`** |
| **8** | **Scenario / Property / Chaos DST** | `example`, `property`, `simulate ... with` | 1–3 | `0 / 0 / 0` | E5B (`gift sim` + `bolero` + `ddmin_dst`) | `0x0001 META` (`Dst` tag) | *(None — zero `Proven` claim)* | **`Evidence::Dst`** (Strictly!) |

---

## 1.4 Honest Expressiveness Boundary: What Lies *Outside* `spec` v1.0 (Law 11)

Per Constitution **Law 11 (Honest 5 Fundamental Impossibilities Engineering)** and **Law 13 (Strict Evidence Lattice)**, Gift v1.0 explicitly refuses to pretend that an automated, Wall-2-checkable specification language can decide undecidable or infinite-trace higher-order logics. The following 4 mathematical classes lie **strictly outside `spec` v1.0** and are cleanly deferred to the **v2.0 Lean 4 / Rocq bridge** (or bounded `Evidence::Dst` / `VerifiedModulo` in v1.0):

1. **Arbitrary Higher-Order Temporal Logic / Full $\text{CTL}^*$ / Modal $\mu$-Calculus Over Infinite Traces:**
   - Properties requiring arbitrary nested path quantifiers over unbounded infinite executions (e.g., $\forall \Box \exists \Diamond\, \phi$, $\Diamond \Box\, \phi$ under strong fairness across unboundedly spawning dynamic actor graphs, or general LTL-over-infinite-streams without a finite ranking measure $r : S \to \mathbb{N}^k$ and deadline $D$) are **not** expressible as `Evidence::Proven` in `spec` v1.0.
   - *v1.0 Mitigation:* Bounded SLA liveness via `eventually P within D by rank(...)` (`WF1`) + `simulate ... with Chaos` (`Evidence::Dst`).
   - *v2.0 Roadmap:* Export `core_m0` transition systems to the **v2.0 Lean 4 bridge** (Path 6A where finite witnesses lower to `GFC1 v2`, or Path 6B `VerifiedModulo(ExternalKernel(Lean4, theorem_sha256))`).
2. **Unbounded Alternating Quantifiers ($\forall \exists \forall$) Over Infinite Domains:**
   - `spec` v1.0 restricts logical clauses to Zone A quantifier-free formulas (plus finite bounded collection folds `sum`, `count`, `forall`, `exists`, `unique` over bounded/Map domains) so Wall 2 requires zero quantifier-instantiation axioms. Arbitrary higher-order predicates over infinite functions or unbounded graphs are rejected at `P2.5` (`E-EFF-ZONE-A-VIOLATION` / `E-VER-TIMEOUT-UNRESCUED`).
3. **Undecidable Nonlinear Arithmetic (`QF_NIA` / Hilbert's 10th) & Transcendental Real Analysis:**
   - While `0x0A PolyCone` (SOS) and `0x0B IntervalCert` (`BigRat` box subdivision) certify practical polynomial and `<= 1 ULP` bounds, general Diophantine equations and analytic/measure-theoretic theorems (e.g., stochastic convergence, cryptographic reduction proofs) lie outside automated `spec` v1.0 and require Path 6B Lean 4 / Rocq (`VerifiedModulo`) or explicit `by trust(reason:, ticket:, expires:)`.
4. **Multi-Node Asynchronous Consensus Liveness (FLP / CAP / Two Generals):**
   - No `WF1` ranking function can prove wait-free consensus termination under arbitrary unbounded asynchronous partitions. Distributed Raft/Paxos/BFT liveness is strictly **`Evidence::Dst`** in v1.0; safety invariants remain `Evidence::Proven` where expressible over local state machines and `step_slice`.

---

# PART 2: Problem A6d — Total Desugaring Equivalence Proof (`Desugar : Surface -> Core λ_Gift v2`)

## 2.1 Architectural Placement & Formal Judgment

Let $\mathcal{S}$ be the set of well-formed Surface Gift v1.0 ASTs accepted by the LL(2)+Pratt parser (`P0`), and let $\mathcal{C}$ be the set of Core $\lambda_{\text{Gift}}$ v2 expressions and declarations defined in `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` §1.2–§1.3.

**Desugaring Pipeline Location:**
$$\text{Surface AST } (\mathcal{S}) \;\xrightarrow[\text{P0.5–P1.5}]{\;\text{Desugar } \llbracket \cdot \rrbracket\;}\; \text{Core } \lambda_{\text{Gift}}\text{ v2 } (\mathcal{C}) \;\xrightarrow{\text{P2–P5}}\; \text{M0-ANF / MemIR} \;\xrightarrow{\text{P7}}\; \text{Rust-0 } \texttt{core\_m0}$$

We define the compositional, type-directed desugaring function:
$$\llbracket e \rrbracket_{\Gamma; \Sigma; \Phi}^{\tau_{\text{exp}}} \;\in\; \mathcal{C}$$
(abbreviated $\llbracket e \rrbracket$ when context parameters are unchanged and passed down structurally). Fresh synthetic binders (`__p0`, `__pipe`, `__v`, `__e`, `__base`, `__m`) are drawn from a compiler-reserved namespace disjoint from all valid surface `LowerIdent` tokens (preventing variable capture by construction).

---

## 2.2 Exact Compositional Translation Equations `⟦e⟧` for All 12 Surface Sugars

### Sugar 1: 1-Level `_` Placeholder Lambdas

- **Surface Form:** Direct argument `E[_]` inside a call `f(..., E[_], ...)`, method call `r.m(..., E[_], ...)`, or pipeline stage `x |> f(..., E[_], ...)` whose expected parameter type is a unary function $\tau_{\text{exp}} = (A) \xrightarrow{Z} B \;!\; \mathcal{E} \mid \varepsilon$, where `E[_]` contains $k \ge 1$ occurrences of `_` at depth 0 (outside any nested call/lambda `ArgScope`) and contains zero `var` mutations.
- **Exact Translation Equation:**
  $$\llbracket f(\dots,\; E[\underbrace{\_, \dots, \_}_{k \ge 1}],\; \dots) \rrbracket \;\triangleq\; \llbracket f \rrbracket\!\Big(\dots,\; \lambda^Z(\texttt{\_\_p0} : A).\, \llbracket E[\texttt{\_\_p0}/\_] \rrbracket_{\Gamma, \texttt{\_\_p0}:(A,\text{Let},\text{Owned})},\; \dots\Big)$$
- **Static Guards (Total Rejection of Illegal Forms):**
  - Expected function arity $\neq 1$ $\implies$ `E-SYN-PLACEHOLDER-ARITY`.
  - `_` inside a nested call/lambda/pipeline RHS $\implies$ `E-SYN-NESTED-PLACEHOLDER`.
  - `var` place mutation referencing `_` $\implies$ `E-MVS-VAR-IN-PLACEHOLDER`.
- **Example:** `sum(escrows, _.funded_usd - _.refunded_usd)` $\;\leadsto\;$ `sum(escrows, λ^{Z_A}(__p0: Escrow<*>). (__p0.funded_usd - __p0.refunded_usd))`.

---

### Sugar 2: `|>` Pipeline Operator

- **Surface Form:** Left-associative pipeline `e_0 |> stage` (Precedence Tier 10), where `stage` is one of three canonical targets:
  1. Function call `f(a_1, ..., a_k)` (including named args),
  2. Zero-arg callable path `f`, or
  3. Method shorthand / UFCS call `T.m(a_1, ..., a_k)`.
- **Exact Translation Equations:**
  $$\llbracket e_0 \texttt{ |> } f(a_1, \dots, a_k) \rrbracket \;\triangleq\; \text{let } \texttt{\_\_pipe} = \llbracket e_0 \rrbracket;\; \llbracket f \rrbracket(\texttt{\_\_pipe},\; \llbracket a_1 \rrbracket, \dots, \llbracket a_k \rrbracket)$$
  $$\llbracket e_0 \texttt{ |> } f \rrbracket \;\triangleq\; \text{let } \texttt{\_\_pipe} = \llbracket e_0 \rrbracket;\; \llbracket f \rrbracket(\texttt{\_\_pipe})$$
- **Strict CBV Preservation:** Binding `let __pipe = ⟦e_0⟧` guarantees `e_0` is evaluated **strictly once** and **strictly before** `a_1, ..., a_k`, preserving left-to-right effect order and MVS-2A borrow lifetimes. Any non-callable RHS emits `E-SYN-INVALID-PIPE-TARGET`.

---

### Sugar 3: `a |> f()?` Pipeline-Step `?` Propagation (`PREC-02`)

- **Surface Form:** Because postfix `?` (Tier 20) binds tighter than `|>` (Tier 10), `a |> f(a_1, ..., a_k)?` parses as `Pipe(a, Try(Call(f, [a_1, ..., a_k])))`.
- **Exact Translation Equation (Two-Step Structural Rewrite):**
  $$\llbracket \text{Pipe}(a,\; \text{Try}(\text{stage})) \rrbracket \;\triangleq\; \llbracket \text{Try}(\text{Pipe}(a,\; \text{stage})) \rrbracket$$
  Expanding `Try(e)` (with 3-tier per-atom lifting $\text{lift}_{\Phi, \Theta}^{\mathcal{E}_{\text{ret}}}$ from Doc 39 §2.3):
  $$\llbracket a \texttt{ |> } f(a_1, \dots, a_k)\texttt{?} \rrbracket \;\triangleq\; \text{catch } \Big(\text{let } \texttt{\_\_pipe} = \llbracket a \rrbracket;\; \llbracket f \rrbracket(\texttt{\_\_pipe}, \llbracket a_1 \rrbracket, \dots, \llbracket a_k \rrbracket)\Big)\; \Big\{\; \mid \texttt{\_\_err} \mid \text{fail } \text{lift}_{\Phi, \Theta}^{\mathcal{E}_{\text{ret}}}(\texttt{\_\_err}) \;\Big\}$$
  *(And for `Option<T>`-returning `f`: `match (let __pipe = ⟦a⟧; ⟦f⟧(__pipe, ⟦a_1⟧, ...)) { Some(__v) => __v, None => fail .NotFound }`.)*
- **Termination Guarantee:** Moving `Try` outside `Pipe` strictly reduces the nesting depth of `Try` inside `Pipe` (formalized in §2.3 via weighted measure $\mu(\text{Pipe}(a, \text{Try}(s))) > \mu(\text{Try}(\text{Pipe}(a, s)))$).

---

### Sugar 4: `.Variant` Leading-Dot Shorthand

- **Surface Form:** `.K`, `.K(e_1, ..., e_k)`, or `.K { f_1: e_1, ..., f_k: e_k }` appearing in a bidirectional checking position with expected type $\tau_{\text{exp}}$ (expression, `match`/`catch` pattern, or `is .K` test).
- **Exact Translation Equation:**
  Let $\text{Candidates}(\tau_{\text{exp}}, K) = \{ N \in \text{ResolveSet}(\tau_{\text{exp}}) \mid K \in \text{Variants}(N) \}$, where $\text{ResolveSet}(\tau_{\text{exp}})$ is $\{N\}$ for a nominal sum/design state $N$, or $\text{atoms}_{\Phi}(\tau_{\text{exp}})$ for an ACI error union.
  - If $|\text{Candidates}(\tau_{\text{exp}}, K)| = 1$ with unique owner $N$:
    $$\llbracket \texttt{.}K(e_1, \dots, e_k) \rrbracket^{\tau_{\text{exp}}} \;\triangleq\; N\texttt{.}K\big(\llbracket e_1 \rrbracket, \dots, \llbracket e_k \rrbracket\big)$$
    $$\llbracket \texttt{.}K \{ f_1: e_1, \dots, f_k: e_k \} \rrbracket^{\tau_{\text{exp}}} \;\triangleq\; N\texttt{.}K\big(\{ f_1 = \llbracket e_1 \rrbracket, \dots, f_k = \llbracket e_k \rrbracket \}\big)$$
    $$\llbracket \texttt{.}K \rrbracket^{\tau_{\text{exp}}} \;\triangleq\; N\texttt{.}K()$$
  - If $|\text{Candidates}(\tau_{\text{exp}}, K)| = 0$: emit `E-TYP-UNKNOWN-VARIANT` (or `E-TYP-AMBIGUOUS-INFER` if $\tau_{\text{exp}}$ is an unsolved metavar).
  - If $|\text{Candidates}(\tau_{\text{exp}}, K)| \ge 2$: emit `E-TYP-AMBIGUOUS-VARIANT`.

---

### Sugar 5: `load_any` + Typestate `match` Narrowing & State-Field Projection

- **Surface Form:**
  ```gift
  match D.load_any(e_id)? {
      var o is .S_1 => b_1,   // may project `o.p` for payload field `p` of `S_1`
      ...
      var o is .S_m => b_m
  }
  ```
- **Exact Translation Equation:**
  Let $\mathcal{S}_D = \{S_1, \dots, S_m\}$ be the closed finite state set of persistent design `D`.
  1. **`load_any` Elaboration:**
     $$\llbracket D\texttt{.load\_any}(e_{\text{id}}) \rrbracket \;\triangleq\; D\texttt{.reload}\langle \mathcal{S}_D \rangle(\llbracket e_{\text{id}} \rrbracket) \quad : D\langle \mathcal{S}_D \rangle \;!\; \text{DbErr} \text{ with } \langle \text{Db}, \text{Tenant}\langle 't \rangle \rangle$$
  2. **Typestate `match` Narrowing:**
     $$\llbracket \text{match } e_{\text{scrut}} \{ \overline{[\text{var}]\; x_i \text{ is } \texttt{.}S_i \Rightarrow b_i} \} \rrbracket \;\triangleq\; \text{match } \llbracket e_{\text{scrut}} \rrbracket \Big\{ \overline{D\text{\_Tag\_}S_i(\text{\_\_raw}_i) \Rightarrow [\text{var}|\text{let}]\; x_i : D\langle S_i \rangle = \text{cast\_state}\langle S_i \rangle(\text{\_\_raw}_i);\; \llbracket b_i \rrbracket_{\Gamma[x_i \mapsto D\langle S_i \rangle]}} \Big\}$$
     *(Multi-state arms `x is .S_a | .S_b` narrow $x$ to $D\langle \{S_a, S_b\} \rangle$.)*
  3. **Direct State-Field Projection (`o.p`):**
     For $p \in \bigcap_{s \in S} \text{Fields}(D, s)$:
     $$\llbracket o\texttt{.}p \rrbracket_{\Gamma(o) = D\langle S \rangle} \;\triangleq\; \begin{cases} \llbracket o \rrbracket\texttt{.}p & \text{if } p \in F_{\text{common}}(D) \\ \text{proj\_state\_payload}\langle D, S, p \rangle(\llbracket o \rrbracket) & \text{if } p \in \bigcap_{s \in S} F_{\text{payload}}(s) \end{cases}$$
     *(If $p \notin \bigcap_{s \in S} \text{Fields}(D, s)$, rejected at `P2.5` with `E-TYP-STATE-FIELD-UNAVAILABLE`.)*

---

### Sugar 6: `reenter<S>` Linear Post-CPS Recovery

- **Surface Form:** `D.reenter<S>(stale)` or `D.reenter<S>(stale, mode: m)` inside `with Db.tx(...)` after a `PersistedCps` yield decayed `stale` to `StaleView<D<S_prev>>`.
- **Exact Translation Equation:**
  $$\llbracket D\texttt{.reenter}\langle S \rangle(p_{\text{stale}},\; \text{mode}: e_{\text{mode}}) \rrbracket \;\triangleq\; \begin{array}{l}
  \text{let } (\texttt{\_\_id}, \texttt{\_\_ver}) = \text{consume\_stale}(p_{\text{stale}}); \\
  \text{let } \texttt{\_\_fresh} = D\texttt{.reload}\langle S \rangle(\texttt{\_\_id})\texttt{?}; \\
  D\texttt{.verify\_version}(\texttt{\_\_fresh},\; \texttt{\_\_ver},\; \llbracket e_{\text{mode}} \rrbracket)\texttt{?}; \\
  \texttt{\_\_fresh}
  \end{array}$$
  *(Default `mode = ReenterMode.StrictVersion` when omitted.)*
- **Preserved Invariants:**
  - `consume_stale(p_stale)` transitions $\Gamma(p_{\text{stale}})$ from `Owned` to `Moved` (`E-STATE-STALE-CONSUMED` on double-reenter; mutually exclusive with `compensate` capture per `[T-COMP-STALE-SCOPE]`).
  - `D.reload<S>` requires `DbTxFrame ∈ Σ` (`E-EFF-UNHANDLED`) and ambient `Tenant<'t> ∈ ε` (checking `CpsTenantHeader` MAC + `tenant_id == $t`).
  - Returns verified `D<S> ! DbErr | StaleState with ⟨Db, Tenant<'t>⟩`, restoring integrity from `StaleView` to `Verified`.

---

### Sugar 7: `! E1 | E2` Anonymous ACI Structural Error Unions

- **Surface Form:** Function/closure signature `-> T ! E_1 | E_2 | ..SubErr with R`, `fail e`, `e?`, and `catch { ... }`.
- **Exact Translation Equations:**
  1. **Type & Signature Elaboration (Single-Fail-Slot Isomorphism):**
     $$\llbracket (\overline{x_i : T_i}) \xrightarrow{Z} T_{\text{ret}} \;!\; \mathcal{E} \text{ with } R \rrbracket \;\triangleq\; (\overline{x_i : \llbracket T_i \rrbracket}) \xrightarrow{Z} \llbracket T_{\text{ret}} \rrbracket \text{ with } \big\langle \text{Fail}\langle \text{nf}(\mathcal{E}) \rangle \mid \llbracket R \rrbracket \big\rangle$$
     where $\text{nf}(\mathcal{E})$ sorts the deduplicated finite atom set $\text{atoms}_{\Phi}(\mathcal{E}) = \{b_1 <_{\text{lex}} \dots <_{\text{lex}} b_m\}$ by `CanonTagBytes` into the canonical Core sum type:
     $$\text{nf}(\emptyset) = \text{Never}, \qquad \text{nf}(\{b_1\}) = b_1, \qquad \text{nf}(\{b_1, \dots, b_m\}) = \Sigma_{j=0}^{m-1} V_j(b_j)$$
  2. **Error Propagation (`e?`) & Narrowing (`catch`):**
     $$\llbracket e\texttt{?} \rrbracket^{\mathcal{E}_{\text{ret}}} \;\triangleq\; \text{catch } \llbracket e \rrbracket \Big\{ \mid \texttt{\_\_e} \mid \text{fail } \text{match } \texttt{\_\_e} \{ \overline{V_i(x) \Rightarrow \text{lift}_i(x)} \} \Big\}$$
     where each $\text{lift}_i$ is uniquely determined by the 3-tier per-atom cascade (Tier 1: ACI identity tag-map $\to$ Tier 2: unique `..SubErr` constructor chain $\to$ Tier 3: unique `resolve Into<b_i, c>.into(x)`).

---

### Sugar 8: Flow-SMT Safe Arithmetic (`+` / `-` / `*`)

- **Surface Form:** Plain `e_1 ⊕ e_2` ($\oplus \in \{+, -, *\}$) on checked integer (`I8..I128`, `U8..U128`, `Int`, `UInt`), `Decimal<S>`, `Money<C>`, or `Qty<D, S>` inside flow-sensitive path context $\Phi$.
- **Exact Translation Equation:**
  Let $\text{InBounds}_{T,\oplus}(x, y)$ be the exact mathematical no-overflow predicate for type $T$ (e.g., $\text{MIN}_T \le x + y \le \text{MAX}_T$ for integers, or exact `I256` `EuclidScale` range for `Decimal<S>`/`Money<C>`).
  $$\llbracket e_1 \oplus e_2 \rrbracket_{\Phi} \;\triangleq\; \begin{array}{l}
  \text{let } \texttt{\_\_lhs} = \llbracket e_1 \rrbracket_{\Phi}; \\
  \text{let } \texttt{\_\_rhs} = \llbracket e_2 \rrbracket_{\Phi}; \\
  \text{proof\_oblig}\big(\Phi \implies \text{InBounds}_{T,\oplus}(\texttt{\_\_lhs}, \texttt{\_\_rhs})\big); \\
  \text{prim\_exact\_}\oplus_T(\texttt{\_\_lhs}, \texttt{\_\_rhs})
  \end{array}$$
- **Soundness Contrast with Tier 2 (`+?` / `-?` / `*?`):**
  - Plain `⊕` emits a **static `proof_oblig`** discharged by Tier 1 / Wall 2 (`0x06 Farkas`, `0x08 EuclidScale`, `0x09 NonNegMul`, `0x0A PolyCone`), carrying **zero `! Overflow` effect** and **zero runtime branch**. If unproven, compilation fails closed with `E-TYP-ARITH-UNPROVEN-OVERFLOW`.
  - Explicit `e_1 +? e_2` desugars to `match prim_checked_add(⟦e_1⟧, ⟦e_2⟧) { Some(__v) => __v, None => fail Overflow }`, carrying `Fail<Overflow>` in the effect row and zero proof obligation.

---

### Sugar 9: `spec Name(params)` Universal Parameterized Specifications

- **Surface Form:**
  ```gift
  spec Name(p_1: T_1, ..., p_k: T_k) [for D] {
      when W_1; ...; when W_r;
      must M_1 [by E_1]; ...;
      conserves C_1 [residual R_1] [by E_c]; ...
  }
  ```
- **Exact Translation Equation:**
  `spec` declarations elaborate to **pure ghost verification obligations** in Core $\lambda_{\text{Gift}}$ v2's specification table $\mathcal{V}$ (zero runtime code emitted to `P7` executable binaries):
  $$\llbracket \text{spec } \text{Name}(\overline{p_i : T_i}) \text{ [for } D\text{]} \{ \overline{W_a}; \overline{C_b} \} \rrbracket \;\triangleq\; \Big\{ \text{VC}\Big(\text{Name}_b,\; \forall \overline{p_i : \llbracket T_i \rrbracket}\text{ [, }\text{self}: D\langle\mathcal{S}_D\rangle\text{]}.\; \Big(\bigwedge_i \text{Inv}_{T_i}(p_i) \land \bigwedge_a \llbracket W_a \rrbracket\Big) \implies \text{LiftClause}(\llbracket C_b \rrbracket),\; \llbracket \text{Ev}_b \rrbracket\Big) \Big\}_{b}$$
  where `LiftClause` translates:
  - 1-state `must P` $\mapsto P(\vec{s})$,
  - 2-state `on m { must Q }` $\mapsto \forall \vec{s}, \vec{s}'.\, \text{Step}_m(\vec{s}, \vec{s}') \implies Q(\vec{s}, \vec{s}')$ (substituting `old(e)` $\mapsto \llbracket e \rrbracket_{\vec{s}}$),
  - `conserves E [residual R]` $\mapsto \forall m.\, \text{Step}_m(\vec{s}, \vec{s}') \implies E(\vec{s}') - E(\vec{s}) = R$,
  - `unique f in coll` $\mapsto$ Skolem pair-injectivity VC,
  - `eventually P within D by rank(r)` $\mapsto$ 5-tuple `VC-L1..VC-L5`.

---

### Sugar 10: Default `by smt` Evidence Elision

- **Surface Form:** Any logical `SpecClause` (`must`, `forbid`, `conserves`, `unique`, `eventually ... within D`) without an explicit trailing `by ...` clause.
- **Exact Translation Equation:**
  $$\llbracket \text{SpecClause}_{\text{logical}}\;\epsilon \rrbracket \;\triangleq\; \llbracket \text{SpecClause}_{\text{logical}} \text{ by smt} \rrbracket \;\triangleq\; \text{Oblig}\big(\llbracket \text{SpecClause}_{\text{logical}} \rrbracket,\; \text{Evidence::Proven}(\text{DefaultPortfolio})\big)$$
- **Zero-Silent-Downgrade Equivalence:** By Theorem 1.1 of Doc 42, elided `by` and explicit `by smt` produce **bit-for-bit identical** Core $\lambda_{\text{Gift}}$ v2 obligations, `spec_sha256`, and Wall 2 `GFC1 v2` verification requirements (`evidence_tier = 0x01`).

---

### Sugar 11: `[k: v]` Map Literals

- **Surface Form:** Non-empty `[k_1: v_1, ..., k_n: v_n]` or empty `[:]` in a context with expected map type $\tau_{\text{exp}} = M\langle K, V [, N]\rangle$ (`BoundedMap<K, V, N>` in Zone A; `BTreeMap<K, V>` in Zone B/C; note `[:]` is LL(2)-disjoint from empty list `[]` on lookahead `TokenKind::Colon`).
- **Exact Translation Equation:**
  $$\llbracket [k_1: v_1, \dots, k_n: v_n] \rrbracket^{\tau_{\text{exp}}} \;\triangleq\; \begin{array}{l}
  \text{var } \texttt{\_\_m} : \llbracket \tau_{\text{exp}} \rrbracket = \text{resolve } \text{MapBuild}\langle \llbracket \tau_{\text{exp}} \rrbracket \rangle\texttt{.empty\_with\_cap}(n); \\
  \text{resolve } \text{MapBuild}\langle \llbracket \tau_{\text{exp}} \rrbracket \rangle\texttt{.insert}(\text{var } \texttt{\_\_m},\; \llbracket k_1 \rrbracket,\; \llbracket v_1 \rrbracket); \\
  \vdots \\
  \text{resolve } \text{MapBuild}\langle \llbracket \tau_{\text{exp}} \rrbracket \rangle\texttt{.insert}(\text{var } \texttt{\_\_m},\; \llbracket k_n \rrbracket,\; \llbracket v_n \rrbracket); \\
  \texttt{\_\_m}
  \end{array}$$
  *(For `BoundedMap<K, V, N>` in Zone A, `P1.5` statically verifies $n \le N$ at compile time via Presburger const-check, emitting `E-TYP-BOUNDED-CAP-EXCEEDED` if $n > N$, so `insert` is total with zero `! CapExceeded` error and lowers cleanly to `0x12 MapEmpty` + $n$ applications of `0x13 MapRoW`.)*

---

### Sugar 12: `Record { field: v, .. }` Field Defaults & Functional Record Update

- **Surface Form:**
  - **Form 12A (Declared Field Defaults):** `R { f_1: e_1, ..., f_k: e_k, .. }` where `type R = { f_1: T_1, ..., f_k: T_k, g_1: U_1 = d_1, ..., g_m: U_m = d_m }` has compile-time pure Zone A default expressions $d_j$ for every omitted field $g_j$.
  - **Form 12B (Functional Record Update):** `R { ..e_base, f_1: e_1, ..., f_k: e_k }` (or anonymous `{ ..e_base, f_1: e_1 }`).
- **Exact Translation Equations:**
  - **Form 12A (Defaults):**
    $$\llbracket R \{ f_1: e_1, \dots, f_k: e_k, \texttt{..} \} \rrbracket \;\triangleq\; \begin{array}{l}
    \text{let } \texttt{\_\_f}_1 = \llbracket e_1 \rrbracket;\; \dots;\; \text{let } \texttt{\_\_f}_k = \llbracket e_k \rrbracket; \\
    \{ f_1 = \texttt{\_\_f}_1, \dots, f_k = \texttt{\_\_f}_k,\; g_1 = \llbracket d_1 \rrbracket, \dots, g_m = \llbracket d_m \rrbracket \}
    \end{array}$$
    *(Missing any non-defaulted field $h$ is rejected at `P1.0` with `E-TYP-MISSING-FIELD`. Defaults $d_j$ are checked pure $Z_A$ at `type R` declaration time, so evaluating them cannot reorder effects or fail.)*
  - **Form 12B (Functional Update):**
    $$\llbracket R \{ \texttt{..}e_{\text{base}}, f_1: e_1, \dots, f_k: e_k \} \rrbracket \;\triangleq\; \begin{array}{l}
    \text{let } \texttt{\_\_base} = \llbracket e_{\text{base}} \rrbracket; \\
    \text{let } \texttt{\_\_f}_1 = \llbracket e_1 \rrbracket;\; \dots;\; \text{let } \texttt{\_\_f}_k = \llbracket e_k \rrbracket; \\
    \{ f_1 = \texttt{\_\_f}_1, \dots, f_k = \texttt{\_\_f}_k,\; g_1 = \texttt{\_\_base.}g_1, \dots, g_m = \texttt{\_\_base.}g_m \}
    \end{array}$$
    *(Evaluating `e_base` strictly once before `e_1, ..., e_k` preserves exact CBV semantics and MVS-2A move/copy discipline.)*

---

## 2.3 Formal Meta-Theorems & Proofs

### Theorem 1: Totality, Termination & Linear Complexity of `Desugar`

> **Statement:** For every well-formed Surface Gift v1.0 AST $e \in \mathcal{S}$, $\text{Desugar}(e) = \llbracket e \rrbracket$ terminates in finite steps, is **total** (every valid surface construct maps to a unique Core $\lambda_{\text{Gift}}$ v2 term or a deterministic static diagnostic), and runs in $O(|e|)$ time.

**Proof (Strictly Well-Founded Structural Induction on Weighted AST Measure $\mu$):**

Define the non-negative integer measure $\mu : \mathcal{S} \to \mathbb{N}$ recursively on Surface AST nodes:
$$\mu(\text{Leaf}) = 1, \qquad \mu(\text{Pipe}(a, \text{Try}(s))) = \mu(a) + \mu(s) + 4, \qquad \mu(\text{Try}(e)) = \mu(e) + 1$$
$$\mu(\text{Pipe}(a, s)) = \mu(a) + \mu(s) + 2, \qquad \mu(\text{Node}(c_1, \dots, c_k)) = 1 + \sum_{i=1}^{k} \mu(c_i) \quad (\text{all other nodes})$$

We verify that **every** recursive invocation of $\llbracket \cdot \rrbracket$ across all 12 rules strictly decreases $\mu$:
1. **Sugar 3 (`Pipe(a, Try(s))`):** Rewrites to $\text{Try}(\text{Pipe}(a, s))$. Compare weights:
   $$\mu(\text{Try}(\text{Pipe}(a, s))) = (\mu(a) + \mu(s) + 2) + 1 = \mu(a) + \mu(s) + 3 \;<\; \mu(a) + \mu(s) + 4 = \mu(\text{Pipe}(a, \text{Try}(s)))$$
   Strictly decreasing!
2. **Sugar 1 (1-level `_`):** Replaces `_` leaves inside `E` with Core variable `__p0` (a leaf not re-entered as `_`) and recurses strictly on the proper subterm $E$ with $\mu(E) < \mu(f(\dots, E, \dots))$. Because nested `_` is banned (`E-SYN-NESTED-PLACEHOLDER`), each `_` is eliminated in a single pass.
3. **Sugars 2, 4, 5, 6, 7, 8, 9, 11, 12:** Every equation emits Core $\lambda_{\text{Gift}}$ v2 constructors directly and invokes $\llbracket \cdot \rrbracket$ **exclusively** on proper syntactic children $c_i$ of the input node (with $\mu(c_i) < \mu(\text{Node})$) or on pre-desugared declaration defaults $d_j$ (acyclic by `P1.0` type-declaration dependency DAG).
4. **Sugar 10 (Default `by smt`):** Non-recursive 1-step tag insertion (`None -> Some(Proven(DefaultPortfolio))`).
5. **Totality & Coverage:** Every surface production in `APPENDIX_A_FROZEN_EBNF.ebnf` is either already a Core $\lambda_{\text{Gift}}$ v2 form (identity homomorphism) or belongs to exactly one of the 12 disjoint cases above; ill-formed cases terminate immediately with a specified `gift.diag.v1` error. Since $(\mathbb{N}, <)$ is well-founded and every node is visited at most twice (once for `Pipe-Try` rotation, once for emission), `Desugar` is total, terminating, and $O(|e|)$. $\blacksquare$

---

### Theorem 2: Type, Effect, Zone & Security Preservation

> **Statement:** For every surface expression $e \in \mathcal{S}$, if $e$ is well-typed under Surface Gift v1.0 static semantics (Doc 39–42):
> $$\Gamma; \Sigma; \Phi \vdash_{\text{Surf}, Z} e : \tau \;!\; \mathcal{E} \mid \varepsilon \dashv \Gamma'$$
> then its desugaring $\llbracket e \rrbracket \in \mathcal{C}$ is well-typed in Core $\lambda_{\text{Gift}}$ v2 (Doc 20) with the exact translated type, canonicalized error slot, effect row, zone, security label, and post-environment:
> $$\llbracket \Gamma \rrbracket; \llbracket \Sigma \rrbracket; \llbracket \Phi \rrbracket \vdash_{\text{Core}, Z} \llbracket e \rrbracket : \llbracket \tau \rrbracket \mid \big\langle \text{Fail}\langle \text{nf}(\mathcal{E}) \rangle \mid \llbracket \varepsilon \rrbracket \big\rangle \dashv \llbracket \Gamma' \rrbracket$$

**Proof (By Structural Induction on the Surface Typing Derivation across All 12 Sugars):**

- **Case 1 (1-level `_`):** The surface rule checks $E[\_]$ under $\Gamma, \texttt{\_\_p0} : (A, \text{Let}, \text{Owned})$ with zero `var` mutations. By IH, $\llbracket E[\texttt{\_\_p0}/\_] \rrbracket$ has type $B \;!\; \mathcal{E}_f \mid \varepsilon_f$ in zone $Z_f$; Core `[T-ABS]` gives $\lambda^Z(\texttt{\_\_p0}: A). \llbracket E[\texttt{\_\_p0}/\_] \rrbracket$ the exact function type $(A) \xrightarrow{Z_f} B \mid \langle \text{Fail}\langle \text{nf}(\mathcal{E}_f) \rangle \mid \varepsilon_f \rangle$ with zero captured `var` places (`[T-VAR-NO-ESCAPE]` satisfied).
- **Case 2 & 3 (`|>` and `a |> f()?`):** By IH on $e_0$ and $a_1, \dots, a_k$, binding `let __pipe = ⟦e_0⟧` preserves $\Gamma$ ownership linearity and evaluates effects in exact left-to-right order ($\varepsilon_{e_0} \sqcup \varepsilon_f$). For `a |> f()?`, wrapping `catch (...) { |__err| fail lift(__err) }` merges $\text{Fail}\langle \text{nf}(\mathcal{E}_{\text{src}}) \rangle$ into $\text{Fail}\langle \text{nf}(\mathcal{E}_{\text{ret}}) \rangle$ via Core `[T-CATCH]` + `[T-FAIL]` and the 3-tier uniqueness invariant, preserving $\tau$ and $\varepsilon$.
- **Case 4 (`.Variant`):** Uniqueness $|\text{Candidates}(\tau_{\text{exp}}, K)| = 1$ guarantees $N.K(\overline{\llbracket e_i \rrbracket})$ has exact nominal type $N$ (which sub-types $\tau_{\text{exp}}$ via `[S-REFL]` or `[S-ERR-SUBSET]` when $\tau_{\text{exp}}$ is an ACI union).
- **Case 5 (`load_any` + typestate `match`):** `D.reload<S_D>(e_id)` produces $D\langle \mathcal{S}_D \rangle \;!\; \text{DbErr} \mid \langle \text{Db}, \text{Tenant}\langle 't \rangle \rangle$. Exhaustive `match` over all $S_i \in \mathcal{S}_D$ refines each branch binding $x_i$ to $D\langle S_i \rangle$ by Core `[T-MATCH]`; every field $p \in \bigcap_{s \in S_i} \text{Fields}(D, s)$ exists on every tag in $S_i$, so `proj_state_payload` is total and type-preserving.
- **Case 6 (`reenter<S>`):** `consume_stale(p_stale)` transitions $\Gamma(p_{\text{stale}})$ from `Owned` to `Moved` (matching `[T-REENTER-LINEAR]`). Inside `DbTxFrame ∈ Σ` with `Tenant<'t> ∈ ε`, `D.reload<S>` + `D.verify_version` produces $D\langle S \rangle$ with integrity `Verified`, error `DbErr | StaleState`, and brand `'t` preserved (`[TEN-AUTH-1]`, `[TS-CPS-1]`).
- **Case 7 (`! E1 | E2`):** Follows immediately from the Single-Fail-Slot Isomorphism (Doc 39 §1.1) and ACI canonicalization (`Theorem A.1`: $\text{atoms}_\Phi(\mathcal{E}_1) = \text{atoms}_\Phi(\mathcal{E}_2) \implies \text{nf}(\mathcal{E}_1) \equiv \text{nf}(\mathcal{E}_2)$).
- **Case 8 (Flow-SMT `+`/`-`/`*`):** `prim_exact_⊕_T` has Core type $(T, T) \xrightarrow{Z_A} T \mid \langle\rangle$ guarded by static `proof_oblig` (verified before codegen); thus it adds zero `Fail<Overflow>` and stays in $Z_A$.
- **Case 9 & 10 (`spec Name(params)` & default `by smt`):** `SPEC-PURE-CLOSED` enforces $\Delta = \emptyset$, $Z = Z_A$, and closed free variables; elaborating to `VC(..., Evidence::Proven(DefaultPortfolio))` preserves purity and Evidence Lattice tier `Proven`.
- **Case 11 (`[k: v]`):** Each `resolve MapBuild<M>.insert(var __m, ⟦k_i⟧, ⟦v_i⟧)` checks via Core `[T-COH-RESOLVE]` and `[T-APP-VAR]` (with `__m` uniquely owned local `var`); in $Z_A$, static $n \le N$ guarantees $\mathcal{E} = \emptyset, \varepsilon = \langle\rangle$.
- **Case 12 (`Record { field: v, .. }`):** All declared fields of $R$ are populated with well-typed values (`e_i : T_i`, `d_j : U_j` in $Z_A$, or `__base.g_j : U_j`), yielding a complete Core record of exact type $R$.

Every case preserves type, canonical error union, effect row, zone stratification ($Z_A <: Z_B <: Z_C$), MVS-2A disjointness, Rank-2 `'t` brand, and Mode-3 IFC labels. $\blacksquare$

---

### Theorem 3: Zero Wall 2 TCB Expansion (`+0 LOC`, `+0 Crates`, `+0 Opcodes`)

> **Statement:** All 12 Surface Sugars (and all 8 `spec` Invariant Classes) add **strictly `+0 LOC`**, **`+0` external crates**, and **`+0` `GFC1 v2` opcodes** to Wall 2 (`gift-verifier`).

**Proof (Architectural & Boundary Separation):**
1. **Strict Pre-Wall-2 Erasure:** The entire `Desugar` pass $\llbracket \cdot \rrbracket : \mathcal{S} \to \mathcal{C}$ executes inside Wall 1 (`gift-check`, passes `P0.5`–`P1.5`). Downstream passes `P2`–`P7` operate exclusively on Core $\lambda_{\text{Gift}}$ v2, `M0-ANF` (5-shape acyclic IR), and Rust-0 `core_m0` emission. By the time `gift-codegen-rust` emits Rust-0 `core_m0` and `gift-verify` emits `GFC1 v2`, **not a single AST node** of any of the 12 sugars (`_`, `|>`, `|> f()?`, `.Variant`, `load_any`, `reenter<S>`, `! E1 | E2`, Flow-SMT `+`/`-`/`*`, `spec Name(params)`, default `by smt`, `[k: v]`, `Record { .. }`) exists on the wire.
2. **Independent Wall 2 Re-Extraction Over Rust-0 `core_m0` Only:** Wall 2 (`gift-verifier`) never parses Surface Gift syntax and never links `gift-parse`, `gift-check`, or `gift-verify`. It parses *solely* the emitted Rust-0 `core_m0` AST using `syn`, checks cryptographic bindings (`ast_fn_sha256`, `m0_anf_sha256`, `spec_sha256`, `vc_sha256`) using `sha2`, and verifies the topological proof DAG strictly over the frozen opcode table **`0x01..0x0B`** and **`0x10..0x19`**.
3. **Closed Dependency & Opcode Invariance:**
   - Wall 2 crate closure remains strictly **`{syn, sha2}`** (`+0` crates).
   - Wall 2 `GFC1 v2` opcode table remains strictly **`0x01..0x0B, 0x10..0x19`** (`+0` opcodes; `0x0C..0x0F`, `0x1A..0xFE` fail closed; `0xFF DevHole` banned in `--strict`/`--release`).
   - Because Wall 2 independently verifies the *desugared* `core_m0` semantics against the `spec` VC, even a hypothetical bug in `Desugar` **cannot** cause Wall 2 to accept an unsound `core_m0` proof! $\blacksquare$

---

## 2.4 Summary Equivalence Table (All 12 Surface Sugars)

| # | Surface Sugar | Target Core $\lambda_{\text{Gift}}$ v2 Form | Termination Measure $\mu$ | Type / Effect / Zone Preserved | Wall 2 TCB Delta |
| :-: | :--- | :--- | :--- | :--- | :-: |
| **1** | 1-level `_` (`_.a - _.b`) | `λ^Z(__p0: A). ⟦E[__p0/_]⟧` | Proper subterm $\mu(E) < \mu(\text{Call})$ | Exact unary fn type; zero `var` capture | **`+0 LOC`** |
| **2** | `\|>` pipeline | `let __pipe = ⟦e_0⟧; ⟦f⟧(__pipe, ⟦args⟧)` | Proper children $\mu(e_0), \mu(a_i)$ | Exact CBV order, MVS borrows, $\varepsilon$ | **`+0 LOC`** |
| **3** | `a \|> f()?` (`PREC-02`) | `catch (let __pipe = ⟦a⟧; ⟦f⟧(__pipe, ...)) { \|__e\| fail lift(__e) }` | $\mu(\text{Try}(\text{Pipe})) = \mu(\text{Pipe}(\text{Try})) - 1$ | Exact 3-tier `?` lift into $\text{Fail}\langle\text{nf}(\mathcal{E}_{\text{ret}})\rangle$ | **`+0 LOC`** |
| **4** | `.Variant` shorthand | `N.Variant(⟦args⟧)` (unique owner $N$) | Proper children $\mu(e_i)$ | Unique bidirectional resolution; `E-TYP-AMBIGUOUS-VARIANT` | **`+0 LOC`** |
| **5** | `load_any` + typestate `match` | `D.reload<S_D>(e_id)` + exhaustive tag `match` + `proj_state_payload` | Proper scrutinee & arm bodies | Exact $D\langle S_i \rangle$ narrowing & $\bigcap \text{Fields}$ | **`+0 LOC`** |
| **6** | `reenter<S>(stale)` | `consume_stale` + `D.reload<S>` + `D.verify_version` | Proper arg & mode | Linear `StaleView` consumption, `DbTx`, Rank-2 `'t` | **`+0 LOC`** |
| **7** | `! E1 \| E2` error union | `with ⟨Fail<nf(E1 \| E2)> \| R⟩` + 3-tier `?` lift | Finite acyclic `atoms_Φ` | ACI commutativity/idempotence, `GFI1 v2` ABI invariant | **`+0 LOC`** |
| **8** | Flow-SMT `+` / `-` / `*` | `proof_oblig(Φ ==> InBounds)` + `prim_exact_⊕_T` | Proper operands $\mu(e_1), \mu(e_2)$ | Zero `! Overflow`, $Z_A$ pure, `0x06`/`0x08`/`0x09`/`0x0A` | **`+0 LOC`** |
| **9** | `spec Name(params)` | Pure $Z_A$ ghost VC tuple in $\mathcal{V}$ | Proper `when`/clause subterms | Closed `SPEC-PURE-CLOSED`, zero runtime codegen | **`+0 LOC`** |
| **10** | Default `by smt` elision | `Oblig(C, Evidence::Proven(DefaultPortfolio))` | 1-step non-recursive tag | Identical `Proven` tier; zero silent downgrade | **`+0 LOC`** |
| **11** | `[k: v]` map literals | `var __m = MapBuild.empty_with_cap(n); insert...; __m` | Proper key/value children | Exact `BoundedMap` ($n \le N$ in $Z_A$) / `BTreeMap` | **`+0 LOC`** |
| **12** | `Record { field: v, .. }` | Complete Core record with pure $Z_A$ defaults / `__base.g_j` | Proper field & base children | Exact CBV single-eval of `base`, complete fields | **`+0 LOC`** |

---

# PART 3: Architectural Decision Locks & 25-Law Constitution Verification

## 3.1 Milestone 39 ADR Locks (Problems A6c & A6d)

- **`ADR-M39-A6c` (`spec` 8-Class Completeness & Law 11 v2.0 Lean 4 Boundary):** Permanently freezes Gift v1.0's 9-clause, zero-`@`, zero-SMT-LIB `spec` surface as expressively complete across all 8 enterprise invariant classes (1–3 lines each), while explicitly deferring arbitrary infinite-trace $\text{CTL}^*$, alternating infinite-domain $\forall\exists\forall$, undecidable `QF_NIA`/real analysis, and FLP asynchronous consensus liveness to the v2.0 Lean 4 / Rocq bridge (`VerifiedModulo` / certified `GFC1 v2` export) or honest `Evidence::Dst`.
- **`ADR-M39-A6d` (Total Compositional `Desugar : Surface -> Core λ_Gift v2` Lock):** Permanently freezes the exact 12 compositional desugaring equations, weighted termination measure $\mu$, type/effect/zone/IFC preservation, and strict pre-Wall-2 erasure (`+0 LOC`, `+0 crates`, `+0 opcodes` in `gift-verifier`).

## 3.2 25-Law Supreme Audit Constitution Compliance Check

| Constitution Laws | Audited Invariant | Verdict |
| :--- | :--- | :---: |
| **L01–L03** (Pareto Surface, Pure Design Only, ADR Preservation) | Zero Rust implementation; all 12 sugars & 8 invariant classes locked with full formal proofs & ADRs | **PASS** |
| **L04–L08** (Zero `@`, 7 Constructs, 30 Frozen Keywords, Naming, Zero-Turbofish) | `0` `@`, `0` new global keywords, `0` SMT-LIB escapes, `UpperIdent`/`LowerIdent` & `f<T>(x)` preserved | **PASS** |
| **L09–L13** (No Magic Limits, Honest Law 11, `{syn, sha2}` Wall 2, Evidence Lattice) | Honest $\text{CTL}^*$/FLP/`QF_NIA` boundary stated; `Proven ≻ Dst ≻ Trust` airtight; `+0 LOC` Wall 2 TCB | **PASS** |
| **L14–L21** (3-Zone, MVS-2A, Typestate/CPS, `\|>`, Rank-2 `'t`, 4-Way Recovery, Money, Evolution) | All 12 desugaring rules preserve $Z_A <: Z_B <: Z_C$, MVS-2A disjointness, `StaleView`/`reenter<S>`, `'t`, `EuclidScale`, and `GFI1 v2` ABI | **PASS** |
| **L22–L25** (Zero-RCE, Human-AI Diagnostics, Cache, 100% Zero-Drift SSOT) | 100% aligned with M34–M38 `GFC1 v2` opcodes (`0x01..0x19`), `vc_kind`, `gift.diag.v1` codes, and EBNF | **PASS** |
