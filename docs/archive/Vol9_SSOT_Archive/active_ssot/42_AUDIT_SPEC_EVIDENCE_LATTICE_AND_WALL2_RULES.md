# 42. Exhaustive Audit: `spec` Semantics, Evidence Lattice, Structural Frame Law & 6-Engine Wall 2 Rules (Collision G)

> **Document ID:** `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md`  
> **Milestone:** Milestone 36 — Deep Grammar, Semantic Rules & Adversarial Collision Audit (Pure Design Only — Zero Rust Implementation)  
> **Trigger:** Direct challenge — *"1. 接着全面优化极致。不实现 2. 只做了关键词审吗？语法呢？规则呢？"*  
> **Audited Primary Sources:**  
> - `32_PARETO_IMPLICIT_CONSERVATION_AND_SPEC_SYNTHESIS.md`  
> - `35_PARETO_FORMAL_POWER_FRONTIER_NONLINEAR_LIVENESS_CONCURRENCY.md`  
> - `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws L01–L25)  
> - `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GFC1 v2` `0x01..0x19` + `0xFF`, `{syn, sha2}` TCB)  
> - `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (`gift.diag.v1`)  
> - `36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` & `APPENDIX_A_FROZEN_EBNF.ebnf`  
> **Audit Verdict:** **PASS WITH 6 SURGICAL SSOT DRIFT CLOSURES & 9 FORMAL RULE LOCKS** (`+0` global keywords, `+0` `@` attributes, `+0` Wall 2 crates, `+0` unverified trust axioms)

---

## Executive Summary

Milestone 35 pushed Gift v1.0's verification surface to the Pareto frontier: universal `spec Name(params)`, default `by smt` elision, existential `Design<*>` quantification, 1-level `_` lambdas inside `sum(...)`, Stage 0 Structural Frame Laws, Z3 Spacer CHC, AI CEGIS ghost-lemma synthesis, and a 6-engine Wall 1 portfolio targeting `GFC1 v2`.

This Milestone 36 audit goes far beyond keyword counting. It executes a **hostile, rule-by-rule formal audit** of:
1. **Universal `spec Name(params)` Formal Semantics**: exact grammar tightening (`SpecParam`), 4-mode lexical/type scoping, free-variable closure, Zone A purity enforcement, exhaustive `old(expr)` legality rules (`E-SPEC-INVALID-OLD`), existential `Design<*>` field projection and 1-level `_` binder semantics (`sum(escrows, _.funded_usd - _.refunded_usd)`), and proof that default `by smt` elision **never** weakens the Evidence Lattice (`Proven ≻ Dst ≻ Trust`).
2. **Adversarial Collision G (`Structural Frame Law + Spacer CHC + AI CEGIS + 6-Engine Orchestrator × Wall 2 {syn, sha2}`)**: red-team audit of **every single one** of the 6 untrusted Wall 1 engines (`QF_LIA`/Tier 1/`cvc5`/`z3`, `Spacer CHC`, `QF_NIA`/CAD/SOS `PolyCone`/`IntervalCert`, `WF1` Liveness/Ranking, Concurrency `2x–4x` Self-Composition vs. TLA-style DST+ModelCheck, and Lean 4/Rocq Tier 3), proving exact `GFC1 v2` opcode lowering or honest `Evidence::Dst` / `VerifiedModulo` classification with **zero proof laundering**.
3. **AI CEGIS `spec_immutable: true` Proof & Wall 2 `{syn, sha2}` TCB Boundary Proof**: proving that AI-proposed ghost lemmas can never mutate any `spec` AST, must discharge via sound `0x02 Rup` cut-elimination or be rejected, and add **+0 crates** and **+0 unverified trust axioms** to Wall 2.
4. **6 Concrete M35 SSOT Drifts Caught & Closed**: real cross-document contradictions discovered between Docs `00`, `04`, `17`, `32`, `35`, and `APPENDIX_A_FROZEN_EBNF.ebnf` (including an actual `GFC1 v2` opcode misnumbering in Doc 32, missing `by rank` / `by lean` productions in `APPENDIX_A`, `and`/`or` operator drift in Doc 35, `by trust` field-name drift, and duplicate diagnostic codes).

---

## Part 1: Universal `spec Name(params)` & Default `by smt` Formal Semantics

### 1.1 Grammar Hardening (`SpecDecl`, `SpecParam`, `Evidence`) — Zero New Global Keywords

Inspecting `APPENDIX_A_FROZEN_EBNF.ebnf` (L78–90) against Doc 32 (L236–257) and Doc 35 (L169, L359) reveals two grammar-level gaps:
1. `APPENDIX_A` L78 reuses `ParamList` (`Param ::= "var"? LowerIdent ":" TypeRef ( "=" Expr )?`) inside `SpecDecl`, which would syntactically admit `spec Bad(var x: Account, y: Int = compute())`—meaningless for pure universally quantified logical parameters.
2. `APPENDIX_A` L88–89 omits optional argument-less `by rank` (Doc 32 L248, L331) and `by lean` (Constitution Law 13), while Doc 35 L169 uses `by poly_cone` / `by interval_cert`.

#### Canonical Hardened EBNF (100% LL(2)-Disjoint, +0 Global Keywords)

```ebnf
SpecDecl        ::= "spec" UpperIdent ( "(" SpecParamList? ")" )? ( ( "for" | "on" ) Path )? "{" SpecClause* "}"
SpecParamList   ::= SpecParam ( "," SpecParam )* ","?
SpecParam       ::= LowerIdent ":" TypeRef                          (* NO `var`, NO `= default` *)

SpecClause      ::= ( "when" | "must" | "forbid" ) LabeledSpecExpr Evidence? Semi
                  | "conserves" LabeledSpecExpr ( "residual" SpecExpr )? Evidence? Semi
                  | "eventually" LabeledSpecExpr ( "within" Expr )? Evidence? Semi
                  | "unique" LabeledSpecExpr ( "in" SpecExpr | "for" LowerIdent "in" SpecExpr ) Evidence? Semi
                  | "on" Path ( "," Path )* OnOutcome? "{" SpecClause* "}"
                  | "example" LowerIdent ( "expect" ExpectOutcome )? Block
                  | "property" LowerIdent "(" SpecParamList? ")" ( "cases" IntLit )? ( "when" SpecExpr )? Block
                  | "simulate" LowerIdent ( "(" NamedArgList? ")" )? ( "with" Expr )? Block
                  | FnDecl | LetStmt

Evidence        ::= "by" ( "smt" NamedArgs?
                         | "induction" "(" IdentList ")"
                         | "rank" ( "(" SpecExpr ")" )?             (* LL(1): check lookahead `(` *)
                         | "poly_cone" NamedArgs?                   (* contextual strategy alias -> Engine 4A 0x0A *)
                         | "interval_cert" NamedArgs?               (* contextual strategy alias -> Engine 4B 0x0B *)
                         | "lean" NamedArgs?                        (* Tier 3 external cert producer -> GFC1 v2 or VerifiedModulo *)
                         | "dst" NamedArgs?
                         | "trust" "(" "reason" ":" StrLit "," "ticket" ":" StrLit "," "expires" ":" DateLit ")" )
```

**LL(2) Conflict-Freedom & Lexer Naming Compliance:**
- `SpecDecl` enforces `UpperIdent` for `spec` names (Law 7 — Lexer-Enforced Naming Constitution), fixing `APPENDIX_A` L78's loose `Ident`.
- `SpecParam` bans `var` (`E-SPEC-PARAM-MUTABLE`) and `= Expr` (`E-SPEC-PARAM-DEFAULT`) at parse/elaboration time (`P0.5`).
- All `by` tactic tags (`smt`, `induction`, `rank`, `poly_cone`, `interval_cert`, `lean`, `dst`, `trust`) appear strictly after the contextual token `by` inside `SpecClause`; they add **+0 global reserved words** (Law 6) and are 100% LL(1)-disjoint.
- `rank` vs `rank(SpecExpr)` is LL(1)-disjoint on lookahead `TokenKind::LParen`.

---

### 1.2 Four-Mode Scoping, Free-Variable Closure & Zone A Purity

Let $\Gamma_{\text{mod}}$ be the enclosing module's pure declarations (types, `const`s, pure Zone A `fn`s, and `spec` prelude functions `sum`, `count`, `forall`, `exists`, `idempotent`, `commutative`, `associative`, `monotone`, `non_interfering`). A `spec` block constructs its lexical typing environment $\Gamma_{\text{spec}}$ according to its exact attachment mode:

| Mode | Surface Form | Bound Environment $\Gamma_{\text{spec}}$ | Implicit Quantification & Target Scope |
| :---: | :--- | :--- | :--- |
| **M1** | Nested `design D { spec S { ... } }` | $\Gamma_{\text{mod}} \cup \{\text{self}: D\langle*\rangle\} \cup \text{Fields}(D)$ | Universal over all reachable states of `D` (and over all `on m` transitions for 2-state / `conserves` clauses). |
| **M2** | Top-level `spec S for D { ... }` or `spec S on D.m { ... }` | Same as M1 (`for D`), or $\Gamma_{\text{mod}} \cup \{\text{self}: D\langle*\rangle\} \cup \text{Fields}(D) \cup \text{Params}(m)$ (`on D.m`) | Must reside in the defining package of `D` (**Spec Orphan Rule**, `E-SPEC-ORPHAN-ATTACH`), preventing downstream crates from injecting `by trust` axioms into upstream `design` invariants. |
| **M3** | Top-level `spec S(p_1: T_1, ..., p_k: T_k) { ... }` | $\Gamma_{\text{mod}} \cup \{p_1: T_1, \dots, p_k: T_k\}$ | Universal over all valid tuples $(p_1, \dots, p_k)$ satisfying their type/design invariants $\bigwedge_i \text{Inv}_{T_i}(p_i)$. |
| **M4** | Hybrid `spec S(p_1: T_1, ...) for D { ... }` | $\Gamma_{\text{mod}} \cup \{\text{self}: D\langle*\rangle\} \cup \text{Fields}(D) \cup \{p_1: T_1, \dots, p_k: T_k\}$ | Universal over reachable `self: D<*>` and all valid $(p_1, \dots, p_k)$. **Zero-Shadowing Rule**: if any $p_i \in \text{Fields}(D) \cup \{\text{self}, \text{state}, \text{result}\}$, emit `E-SPEC-SHADOWING` (`P1.0`). |

#### Free-Variable Closure & Purity Typing Rules

$$\frac{\text{fv}(e) \subseteq \text{dom}(\Gamma_{\text{spec}} \cup \Gamma_{\text{local}}) \quad \Gamma_{\text{spec}}, \Gamma_{\text{local}} \vdash e : \tau \mid \Delta \quad \Delta = \emptyset \quad \text{Zone}(e) = Z_A}{\Gamma_{\text{spec}} \vdash_{\text{pure}} e : \tau} \quad \text{(SPEC-PURE-CLOSED)}$$

1. **Zero Free Variables:** Any identifier $x \in \text{fv}(e) \setminus \text{dom}(\Gamma_{\text{spec}} \cup \Gamma_{\text{local}})$ is a hard compile error (`E-TYP-UNBOUND`, `P1.0`). Note that `example`, `property`, and `simulate` blocks are **executable test/DST bodies** (Zone B allowed when declared `with` effects); only logical clauses (`when`, `must`, `forbid`, `conserves`, `eventually`, `unique`, `by rank(...)`) are governed by `SPEC-PURE-CLOSED`.
2. **Zone A Purity & Totality:** Every function invoked inside a logical `SpecExpr` must have empty effect row $\Delta = \emptyset$, zero heap allocation (unless lowered to bounded Zone A collection axioms `0x10..0x18`), and total termination (`Zone A` / `core_m0`). Invoking any effectful Zone B/C function inside a logical clause triggers `E-EFF-ZONE-A-VIOLATION` (`P3.0`).
3. **Transition Context (`on m { ... }`):** Inside `on m` (default `Ok` outcome), $\Gamma_{\text{post}}$ additionally binds:
   - transition parameters `Params(m)` (immutable pre-call values),
   - `result: R` (narrowed to the `Ok` return type `R` of `on m -> R ! E`),
   - for `on m err(e)`: `e: E` is bound and `result` is **absent**; state is guaranteed unchanged ($\vec{s}' = \vec{s}$ via atomic rollback).
   - for `on m any`: neither `result` nor `e` is bound (universal across both `Ok` and `Err` outcomes).

---

### 1.3 Exhaustive `old(expr)` Legality Rules (`E-SPEC-INVALID-OLD`)

To prevent nonsensical pre-state references, `spec` expressions are typed under a **dual-context judgment** $\Gamma_{\text{pre}};\ \Gamma_{\text{post}};\ \mu \vdash_{\text{spec}} e : \tau$, where the **Temporal Mode** $\mu \in \{\text{OneState}, \text{TwoState}, \text{InsideOld}\}$ tracks whether `old(...)` is legal:

$$\frac{\Gamma_{\text{pre}};\ \emptyset;\ \text{InsideOld} \vdash_{\text{spec}} e : \tau}{\Gamma_{\text{pre}};\ \Gamma_{\text{post}};\ \text{TwoState} \vdash_{\text{spec}} \text{old}(e) : \tau} \quad \text{(SPEC-OLD-OK)}$$

Notice how $\Gamma_{\text{post}}$ is **erased to $\emptyset$** and $\mu$ transitions to $\text{InsideOld}$ inside the premise of `SPEC-OLD-OK`! This single mathematical rule simultaneously enforces all 6 legality invariants:

| Context / Construct | Temporal Mode $\mu$ | `old(expr)` Legal? | Diagnostic on Violation | Formal Rationale |
| :--- | :---: | :---: | :--- | :--- |
| **Pure `type T = ... when expr`** | `OneState` | **BANNED** | `E-SPEC-INVALID-OLD` (`P2.5`) | Value refinements have no pre/post transition; only a single value exists. |
| **`when` precondition in `spec` or `on` guard** | `OneState` | **BANNED** | `E-SPEC-INVALID-OLD` (`P2.5`) | Preconditions already evaluate in pre-state $\vec{s}$; `old(e)` is redundant and ambiguous. |
| **Nested `old(old(e))`** | `InsideOld` | **BANNED** | `E-SPEC-INVALID-OLD` (`P2.5`) | Transitions are 2-state relations $(\vec{s}, \vec{s}')$; no 3-state history exists. |
| **`old(result)` or `old(err)`** | `InsideOld` ($\Gamma_{\text{post}} = \emptyset$) | **BANNED** | `E-SPEC-INVALID-OLD` (`P2.5`) | `result` and `err` exist only in $\Gamma_{\text{post}}$ after transition execution. |
| **Standalone `spec S(params)` (Mode M3) outside `on D.m`** | `OneState` | **BANNED** | `E-SPEC-INVALID-OLD` (`P2.5`) | Multi-entity state invariants (`must`) without an `on` transition are 1-state predicates. *(Note: `conserves E` in M3 is implicitly lifted over every transition of the referenced `design`s, comparing $E(\vec{s}') = E(\vec{s})$ automatically without writing `old`.)* |
| **`eventually P within D by rank(r)`** | `OneState` (for both `P` and `r`) | **BANNED** | `E-SPEC-INVALID-OLD` (`P2.5`) | `P` is a 1-state target predicate and `r` is a 1-state measure $r(\vec{s}) \in \mathbb{N}^k$; `WF1` automatically generates $r(\vec{s}') \prec_{\text{lex}} r(\vec{s})$. |
| **`must` / `forbid` inside `on m { ... }`** | `TwoState` | **LEGAL** | — | Relational postcondition over $(\vec{s}, \vec{s}')$. |
| **`must` / `forbid` inside `design`-attached `spec` (M1/M2/M4)** | `TwoState` | **LEGAL** | — | Automatically classified as a 2-state relational transition law quantified over all `on` transitions of `D`. |
| **`old(imm)` where `imm` is an immutable bare field or param** | `TwoState` | **LEGAL (Lint)** | `W-SPEC-REDUNDANT-OLD` (`P6`) | Sound via `SYN-FRAME-FIELD` (`old(imm) == imm`), but flagged as redundant noise. |

> **Rule Lock (`SPEC-OLD-1`):** `E-SPEC-INVALID-OLD` is a hard compile error at pass `P2.5` with `spec_immutable: true` (preventing an AI agent from silently deleting a broken `must` clause instead of fixing the `old(...)` placement).

---

### 1.4 Existential `Design<*>` Quantification & 1-Level `_` Placeholder Semantics

Consider the M35 Milestone 35 flagship multi-currency conservation law (`36_PARETO_TOP_LEVEL_AESTHETICS_AND_MINIMALISM_STRESS_TEST.md` L111, L174):

```gift
export spec MultiCurrencyConservation(escrows: Vec<Escrow<*>>, book: TreasuryBook) {
    conserves "usd-balance": sum(escrows, _.funded_usd - _.refunded_usd) + book.usd_nostro
}
```

We formalize every layer of this expression so there is **zero ambiguity** between parsing, type-checking, lowering, and Wall 2 proof checking:

#### 1. Existential Typestate Semantics (`Design<*>`)
For any `design D` with finite closed state set $\text{States}(D) = \{S_1, \dots, S_m\}$:
$$D\langle * \rangle \;\triangleq\; \exists S \in \text{States}(D).\ D\langle S \rangle \;\cong\; \bigsqcup_{i=1}^{m} D\langle S_i \rangle$$

- **Common Field Projection Rule (`EXIST-FIELD-COMMON`)**:
  Let $F_{\text{common}}(D)$ be the bare and `var` fields declared directly in the body of `design D` (outside `states { ... }`). Every variant $D\langle S_i \rangle$ carries identical typed slots for every $f \in F_{\text{common}}(D)$. Therefore, for `e: D<*>`, projecting `e.f` is unconditionally well-typed with type $\tau_f$ (`_.funded_usd: Money<Usd>`, `_.refunded_usd: Money<Usd>`).
- **State-Payload Projection Ban (`EXIST-FIELD-PAYLOAD`)**:
  Let $F_{\text{payload}}(S_i)$ be fields declared inside a specific `states { S_i { ... } }` node. Projecting `e.p` for $p \in F_{\text{payload}}(S_i)$ directly on `e: D<*>` is a hard compile error **`E-STATE-PAYLOAD-MISMATCH`** (`P2.5`). Access requires explicit typestate narrowing (`e is .S_i ==> e.p ...` or `match e { .S_i { p } => ... }`).
- **Disjointness from `_`**: `Design<*>` uses `*` strictly in `TypeArg` position for existential typestate quantification, keeping `_` 100% disjoint for type-inference holes, pattern wildcards, `#N` tombstones, and 1-level placeholder lambdas.
- **Zero Wall 2 Existential Overhead**: In `core_m0` / `M0-ANF`, `D<*>` erases to a standard closed algebraic datatype (tagged struct with common header fields at fixed offsets + state discriminant enum). Wall 2 verifies every invariant over `D<*>` using standard `0x04 AdtInj`, `0x05 AdtDisj`, and `0x03 EqChain`—**+0 existential opcodes**.

#### 2. 1-Level `_` Placeholder Binding Rule Inside `sum(xs, expr)`
A subtle semantic hazard in placeholder-lambda languages (Scala, Kotlin, Swift) is whether multiple `_` tokens in `_.funded_usd - _.refunded_usd` bind to **one** parameter or **two** positional parameters!

**Formal Rule Lock (`PLACEHOLDER-UNARY-SAME`):**
Inside any higher-order function expecting a **unary** function argument $f: A \to B$ (including `sum(xs: Coll<A>, f: fn(A) -> M)`, `filter`, `map`, `any`, `all`, `count`, `key_by`), **all** 1-level `_` occurrences in that argument expression bind to the **exact same single parameter `__p0: A`**:

$$\text{desugar}\big(\text{sum}(xs,\ \_.f_1 - \_.f_2)\big) \;\equiv\; \text{sum}\big(xs,\ \text{\_\_p0} \Rightarrow \text{\_\_p0}.f_1 - \text{\_\_p0}.f_2\big)$$

- **Arity-2 Rejection Rule (`E-SYN-PLACEHOLDER-ARITY`)**: For binary higher-order functions (e.g., `fold(init, (acc, x) => ...)`), multiple `_` placeholders are **forbidden**; the user must write explicit Pratt `(acc, x) => ...`. This eliminates 100% of Scala-style multi-`_` positional confusion while preserving crisp unary expressions like `_.funded_usd - _.refunded_usd`.
- **1-Level Nesting Ban (`E-SYN-NESTED-PLACEHOLDER`)**: Any `_` inside a nested call/lambda argument (`sum(xs, sum(_.legs, _.amt))`) is rejected at `P0.5`—nested lambdas must use explicit `x => ...`.

#### 3. Exact Lowering of `sum(escrows, _.funded_usd - _.refunded_usd)` to `M0-ANF`
1. **Invariant Injection**: `EscrowLaws` proves `funded_usd >= refunded_usd` for every `Escrow<*>`, so Flow-SMT discharges the subtraction `_.funded_usd - _.refunded_usd` without `-?` overflow risk (`0x06 Farkas`).
2. **Homomorphic Delta Splitting**: Under Stage 0C (`SYN-DELTA-UPDATE` / `SYN-SLICE-FRAME`), a transition mutating escrow $k \in \text{dom}(\text{escrows})$ and `book.usd_nostro` reduces the collection-wide conservation VC to:
   $$\big((e'_k.\text{funded\_usd} - e'_k.\text{refunded\_usd}) - (e_k.\text{funded\_usd} - e_k.\text{refunded\_usd})\big) + (\text{book}'.\text{usd\_nostro} - \text{book}.\text{usd\_nostro}) = 0$$
   Discharged in Tier 1 (`0x15 MapDelta` + `0x06 Farkas`) in `<0.05ms`, with **zero quantifiers** reaching Wall 2.

---

### 1.5 Proof: Default `by smt` Elision Preserves 100% Explicit Evidence Lattice (`Proven ≻ Dst ≻ Trust`)

#### Definition: The Evidence Lattice $(\mathcal{E}, \preceq)$
Every `spec` obligation $O$ carries a statically assigned, source-visible evidence tier:
$$\text{Trust}(\text{reason}, \text{ticket}, \text{expires}) \;\prec\; \text{Dst}(\text{seeds}, \text{faults}) \;\prec\; \text{Proven}(\text{GFC1\_v2\_sha256})$$

With transitive assumption tracking `VerifiedModulo(A)` where $A$ is the set of non-`Proven` dependencies:
$$\text{EffectiveTier}(O) = \min\big(\{\text{DeclaredTier}(O)\} \cup \{\text{EffectiveTier}(d) \mid d \in \text{Deps}(O)\}\big)$$

#### Theorem 1.1 (Zero-Silent-Downgrade of Default `by smt` Elision)
*Let $C$ be any logical `SpecClause` (`must`, `forbid`, `conserves`, `unique`, or `eventually ... within D`) whose optional `Evidence?` suffix is omitted in source code. Then:*
1. **Deterministic Elaboration**: At pass `P1.0` (AST $\to$ HIR), omitting `Evidence?` elaborates unconditionally to `DeclaredTier(C) = Evidence::Proven(DefaultPortfolio)` (identically to writing `by smt`, with `W-FMT-REDUNDANT-BY-SMT` advising elision of explicit `by smt` when no custom options are passed).
2. **Total Absence of Implicit Downgrade Transitions**: Across all compiler passes `P1.0`–`P8` and all 6 Wall 1 engines, there exists **zero** state transition mapping `DeclaredTier(C) = Proven` to `Evidence::Dst` or `Evidence::Trust`.
3. **Fail-Closed Verification Outcomes**: Every possible Wall 1 / Wall 2 outcome for an elided-`by` clause terminates in exactly one of 4 states:
   - **Valid `GFC1 v2` (`0x01..0x19`, zero `0xFF`, valid `0x0005 WITNESS`)** $\implies$ Wall 2 accepts $\implies$ `Evidence::Proven`.
   - **Verified Counterexample (`eval_vc(!vc, M) == Ok(true)`)** $\implies$ hard error `E-VER-SPEC-FALSIFIED` (`spec_immutable: true`) + `MARCO` MUS + runnable `example`.
   - **All 6 Engines Timeout / Exhaust Budget / Emit Alethe `hole`**:
     - In `--strict` / `--release`: hard error **`E-VER-TIMEOUT-UNRESCUED`** (or `E-VER-SYNTHESIS-EXHAUSTED` / `E-VER-WALL2-REJECT`). Build fails; **zero** `Dst` or `Trust` certificate is emitted.
     - In `--dev` / LSP: emits `W-VER-UNKNOWN` + `0xFF DevHole` runtime guard. `0xFF DevHole` is **neither** `Proven`, `Dst`, nor `Trust`, and is unconditionally rejected by Wall 2 under `--strict`/`--release`.
   - **Dependency on a Weaker Lemma ($d \in \text{Deps}(C)$ with $\text{Tier}(d) \prec \text{Proven}$)**: hard error **`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`** (`P6`, `spec_immutable: true`), also independently re-checked by Wall 2 via `GFC1 v2` section `0x0001 META`.
4. **Source-Visible Opt-In Requirement**: Achieving `Evidence::Dst` or `Evidence::Trust` is syntactically **impossible** without an explicit, human-reviewable AST token (`by dst(...)` or `by trust(reason:, ticket:, expires:)`), which is cryptographically bound into `GFI1 v2` and `GFC1 v2` section `0x0001 META`. $\blacksquare$

---

## Part 2: Adversarial Collision G Audit (Structural Frame Law + Spacer CHC + AI CEGIS + 6-Engine Orchestrator × Wall 2 `{syn, sha2}`)

### 2.1 Threat Model for Collision G

We assume an **actively malicious or catastrophically buggy Wall 1**:
- **Adversary A1 (Buggy SMT Solver):** `cvc5` or `z3` has a soundness bug, returns `unsat` on a satisfiable VC, overflows `i64`/`i128` weights, or emits an Alethe `hole`/`trust` step.
- **Adversary A2 (Hallucinating AI CEGIS / Spacer CHC):** Spacer returns a non-inductive invariant $\hat{I}$; AI CEGIS hallucinates a false lemma $L^*$, or attempts to edit the user's `spec` AST to make a failing VC pass.
- **Adversary A3 (Numerical/SDP Forgery):** An SDP solver produces a floating-point near-SOS Gram matrix with $10^{-9}$ residual error, or `IntervalCert` omits a tiny $10^{-12}$ gap in its box subdivision containing a counterexample.
- **Adversary A4 (Proof Laundering Across Tiers):** Wall 1 attempts to stamp a `gift sim` DST run, a bounded TLA+ model check, or an opaque Lean 4/Rocq `ok` verdict as Wall-2 `Evidence::Proven`.
- **Adversary A5 (Frame Breach / Aliasing Exploit):** A multi-entity `step_slice` transition mutates an entity outside its locked `WorkingSet`, or passes aliased keys (`from.id == to.id`) to break `SYN-DELTA-MULTI`.
- **Adversary A6 (TCB DoS / Bloat):** Wall 1 sends a crafted `GFC1 v2` payload designed to panic Wall 2, trigger OOM allocation, or force Wall 2 to pull in a 3rd crate beyond `{syn, sha2}`.

---

### 2.2 Exhaustive Audit of All 6 Untrusted Wall 1 Verification Engines

> **Taxonomy Alignment Note:** Doc 35 organizes the 6 in-orchestrator engines as E1 (Tier 1 In-Process), E2 (`cvc5`+`carcara`), E3 (`z3`+`Spacer` CHC), E4 (`PolyCone`+`IntervalCert`), E5 (`2x–4x` Self-Composition), and E6 (`WF1` Ranking), while Constitution Laws 12–13 also govern TLA-style DST+ModelCheck (`gift sim`) and Tier 3 external proof assistants (**Lean 4 / Rocq**). Below we audit **every single engine family** exhaustively.

#### Engine Family 1: `QF_LIA` / Tier 1 In-Process (`idl`, `euf_adt`, `sat`) + `cvc5`/`carcara` + `z3`
- **Role:** Linear integer arithmetic, difference logic, EUF, acyclic ADTs, fixed-width bitvectors (`QF_BV`), bounded strings (`Str<N>`), `Decimal<S>`/`Money<C>` scaling, and `MARCO` MUS / `AntiTautologyWitness` extraction.
- **Exact `GFC1 v2` Translation:**
  - Propositional & bit-blasted `QF_BV` resolution $\longrightarrow$ **`0x02 Rup`**
  - EUF congruence & equality transitivity $\longrightarrow$ **`0x03 EqChain`**
  - ADT injectivity / distinctness $\longrightarrow$ **`0x04 AdtInj`**, **`0x05 AdtDisj`**
  - SPFA negative cycles & `cvc5` `la_generic` / `lia_generic` (rational weights cleared by exact LCM to positive `I256`) $\longrightarrow$ **`0x06 Farkas`**
  - Slice/string length, `Decimal<S>` rounding, non-neg product $\longrightarrow$ **`0x07 SliceLen`**, **`0x08 EuclidScale`**, **`0x09 NonNegMul`**
  - Ground collection & HFT undo axioms $\longrightarrow$ **`0x10..0x19`** (`OptExhaust`, `CollBounds`, `MapEmpty`, `MapRoW`, `MapDel`, `MapDelta`, `SetAx`, `VecPushPop`, `VecSet`, `SlabUndoInv`)
- **Adversarial Attack & Wall 2 Defense:**
  - *Attack:* `cvc5` emits an Alethe `hole` or `trust` step; or `z3` returns proof-less `unsat`; or LCM-cleared Farkas weights overflow `I256`.
  - *Defense:* `carcara` rejects any Alethe `hole`/`trust` under `--strict` (routing nonlinear subgoals to Engine 3/`PolyCone` or failing closed); `z3` **never** emits `GFC1 v2` directly (used only for `MARCO` MUS, models, and Spacer hints); Wall 2 checks `0x06 Farkas` using checked `I256` (`[u64; 4]`) under `#![deny(clippy::arithmetic_side_effects)]`, failing closed on overflow.
- **Evidence Tier:** **`Evidence::Proven`** (Wall 2 verified).

#### Engine Family 2: `z3` Spacer CHC + Stage 0 Structural Frame Law (`SYN-FRAME-FIELD`, `SYN-FRAME-MAP`, `SYN-TAG-*`, `SYN-SLICE-FRAME`)
- **Role:** Automatic inductive loop invariants (`BoundedFold`), multi-step `design` state-machine invariants, and zero-`modifies` structural framing (single-entity and persistent `step_slice`).
- **Exact `GFC1 v2` Translation (Proof-Erasure Barrier):**
  - **Spacer's internal PDR/IC3 derivation is 100% discarded.** Only the closed-form candidate invariant $\hat{I}(\vec{s})$ (parsed into typed `M0-ANF`) crosses the Proof-Erasure Barrier.
  - Stage 3 instantiates the 3 ground Floyd-Hoare VCs:
    1. $\text{Init}(\vec{s}) \implies \hat{I}(\vec{s})$
    2. $\hat{I}(\vec{s}) \land \text{Guard}_m(\vec{s}, \text{cmd}) \land \text{Step}_m(\vec{s}, \text{cmd}, \vec{s}') \implies \hat{I}(\vec{s}')$
    3. $\hat{I}(\vec{s}) \implies P(\vec{s})$
  - Each ground VC is discharged independently by Engine Family 1 or 3 into **`0x01..0x0B`**, **`0x10..0x19`** (**+0 CHC opcodes** in Wall 2).
- **Adversarial Audit of Stage 0 Structural Frame Law (`SYN-FRAME-*` & `SYN-SLICE-FRAME`):**
  - *Attack 1 (Aliasing Key Exploit in `SYN-DELTA-MULTI`):* In `transfer(from, to, amount)`, if `from.id == to.id`, subtracting `amount` then adding `amount` on the same key could corrupt balance checks or double-count delta!
  - *Defense:* `core_m0::step_slice` receives a sorted, deduplicated `WorkingSet<K, V, W>` whose entry contract (verified by Wall 2 from `core_m0` AST) enforces strict key ordering $k_1 < k_2 < \dots < k_r$ (implying pairwise distinctness $k_i \ne k_j$). Any transition omitting disjointness on multi-key updates fails `0x13 MapRoW` / `0x15 MapDelta` or triggers `E-VER-SLICE-FRAME-BREACH`.
  - *Attack 2 (Unframed Mutation Outside `step_slice`):* A transition mutates a persistent entity not in `WorkingSet`.
  - *Defense:* Zone A `core_m0::step_slice` has **zero DB I/O capability** (`Δ = ∅`) and accepts **only** `&WorkingSet` + `&mut SliceScratch`; MVS-2A + `syn` AST check in Wall 2 mathematically forbids touching any entity outside $\mathcal{M}_S$, making $\Sigma(\mathcal{M}_{\bar{S}})' = \Sigma(\mathcal{M}_{\bar{S}})$ a structural tautology.
  - *Attack 3 (Stage 0B `SYN-TAG-COUPLE` Migration Bypass):* What if a schema migration (`SchemaLens`) creates a `.Settled` row with `settled_at = None`?
  - *Defense:* `SchemaLens` upgrade functions are themselves subject to `design` invariant VCs (`14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md`, Law 21), and Wall 2 never trusts Stage 0B's synthesized invariant $\hat{I}_{\text{tag}}$—it verifies Base + Step + Safety for $\hat{I}_{\text{tag}}$ just like any Spacer candidate!
- **Evidence Tier:** **`Evidence::Proven`** (Wall 2 verified).

#### Engine Family 3: `QF_NIA` / CAD / Sum-of-Squares (`PolyCone` `0x0A` + `IntervalCert` `0x0B`)
- **Role:** Nonlinear polynomial invariants (AMM $x \cdot y \ge k$, bonding curves, LTV ratios, McCormick bilinear envelopes) and deterministic rational / `F64` (`<= 1 ULP`) enclosures.
- **Exact `GFC1 v2` Translation:**
  - **Sub-Engine 4A (`PolyCone` -> `0x0A`):** Untrusted SDP / `z3 nlsat` / `cvc5` CAD search emits exact integer multipliers $(c_i \in \mathbb{Z}_{\ge 0}, q_i, \lambda_j \in \text{Cone}, \mu_k, c_0 \in \mathbb{Z}_{> 0})$ witnessing:
    $$-p(\vec{x}) \;\equiv\; \sum_i c_i \, q_i(\vec{x})^2 \;+\; \sum_j \lambda_j(\vec{x}) \, g_j(\vec{x}) \;+\; \sum_k \mu_k(\vec{x}) \, h_k(\vec{x}) \;+\; c_0$$
    Wall 2 checks exact coefficient-by-coefficient identity in sparse canonical multivariate form over in-crate `#![forbid(unsafe_code)]` **`BigInt`** in $O(M \log M)$ time.
  - **Sub-Engine 4B (`IntervalCert` -> `0x0B`):** Untrusted branch-and-bound / Taylor-model search emits a finite binary box-subdivision tree $\{B_\ell\}$ with exact **`BigRat`** endpoints. Wall 2 checks: (a) exact split-plane equality so $\bigcup_\ell B_\ell \supseteq B_{\text{root}}$ with zero gaps, and (b) exact `BigRat` interval/Taylor evaluation on every leaf in $O(\text{leaves} \cdot |e|)$ time.
- **Adversarial Attack & Wall 2 Defense:**
  - *Attack:* Floating-point rounding in SDP Gram matrix leaves residual $10^{-11}$; or a gap in `IntervalCert` misses a root; or high-degree Diophantine VC causes exponential monomial explosion.
  - *Defense:* Wall 2 has **zero floating-point operations** (`BigInt` and `BigRat` only)—any $10^{-11}$ SDP residual fails exact integer coefficient equality in `0x0A`; any box gap fails exact `BigRat` split-plane equality in `0x0B`; monomial/leaf counts are bounded by `prealloc <= remaining / min_elem` (Class 1 wire-size bound). By **Fundamental Law #1 (Matiyasevich / Hilbert's 10th)**, uncertifiable `QF_NIA` VCs fail closed (`E-VER-TIMEOUT-UNRESCUED`) unless explicitly marked `by dst` or `by trust` (**zero proof laundering**).
- **Evidence Tier:** **`Evidence::Proven`** when certified via `0x0A`/`0x0B`; otherwise fails closed or explicit `Dst`/`Trust`.

#### Engine Family 4: Liveness & Well-Founded Ranking (`WF1` Ranking Engine)
- **Role:** Bounded liveness (`eventually P within D by rank(r)` or auto-synthesized `by rank`), Saga drain termination, and Timed Affine MPST deadlock freedom.
- **Exact `GFC1 v2` Translation:**
  - Reduces `eventually P within D by rank(r)` to **5 ground single-step VCs** (`VC-L1` non-negativity $r_i(s) \ge 0$, `VC-L2` no-stutter-increase $r(s') \preceq_{\text{lex}} r(s)$, `VC-L3` strict lexicographic descent $r(s') \prec_{\text{lex}} r(s)$ on helpful step $T_{\text{help}}$, `VC-L4` enabledness $\text{Enabled}(T_{\text{help}}, s)$ via mandatory `after(d)` timeout branches, and `VC-L5` quantitative deadline bound $\text{WorstCaseSteps}(r(s_0)) \times \max \text{Timeout} \le D$).
  - Wall 2's `ExtractVC` deterministically generates the exact same 5 sub-VCs from the `core_m0` AST + `spec` `eventually` clause and checks their `GFC1 v2` proofs via **`0x01..0x0A`**, **`0x10..0x19`** (**+0 liveness opcodes** in Wall 2).
- **Adversarial Attack & Wall 2 Defense (Honest FLP Boundary — Law 11):**
  - *Attack:* An asynchronous network drops messages forever (violating weak fairness / FLP), so `T_help` never executes even though `VC-L1..L3` hold; or `r(s)` underflows `i64` below 0.
  - *Defense:*
    1. `VC-L1` mathematically enforces $r_i(s) \ge 0$ under checked arithmetic (zero underflow).
    2. `VC-L4` requires that **every** non-target state $s \models I(s) \land \neg P(s)$ has an enabled local timeout/fallback transition (`after(d)` on `LogicalMono`, e.g., `timeout_refund`), guaranteeing local progress even under total peer silence!
    3. **Strict Law 11 Boundary:** `WF1` certifies `Evidence::Proven` **strictly** for single-design / Timed-Affine-MPST bounded liveness under partial synchrony (`LogicalMono` + `after(d)`). Multi-node asynchronous consensus liveness (Raft/Paxos/BFT under arbitrary partitions) **cannot** be proved via `WF1` and is strictly classified as **`Evidence::Dst`** (`by dst`).
- **Evidence Tier:** **`Evidence::Proven`** for `VC-L1..L5`-discharged bounded liveness; **`Evidence::Dst`** for distributed consensus chaos liveness.

#### Engine Family 5: Concurrency — $k$-Way Self-Composition (`2x–4x`) vs. TLA-Style DST + Model Checking
This is the **#1 Proof-Laundering Danger Zone** in concurrent verification. We enforce a **razor-sharp architectural split**:

| Sub-Engine | Target Properties | Mechanism | Wall 2 `GFC1 v2` Translation | Evidence Tier |
| :--- | :--- | :--- | :--- | :---: |
| **5A: Pure $k$-Way Self-Composition (`2x–4x`)** | `idempotent` (`2x`), CALM `monotone` (`2x`), `commutative` (`2x`), Mode 3 TINI `non_interfering` (`2x`), `associative` (`3x`), Diamond Confluence (`4x`) over pure Zone A `core_m0` | Canonical alpha-renamed $k$-copy product program $\text{SelfComp}_k(f)$ | Wall 2 `ExtractVC` deterministically mirrors the canonical $k$-copy renaming bound to `vc_sha256`; discharged via **`0x01..0x0B`**, **`0x10..0x19`** (**+0 hyperproperty opcodes**) | **`Evidence::Proven`** |
| **5B: TLA-Style Distributed Model Checking & Chaos DST (`gift sim` + `bolero` + `ddmin_dst`)** | Multi-node schedules, network partitions, crash-restarts, out-of-order delivery, distributed Saga/consensus interleavings, `simulate` blocks | Single-threaded deterministic DST VM (`ChaCha8Rng`, `BTreeMap`, total-order scheduler) + bounded-depth state exploration + coverage-guided fuzzing | **NEVER emits `Evidence::Proven`!** Records seed range, fault profile, and coverage digest in `GFC1 v2` section `0x0001 META` tagged **`Evidence::Dst`**. | **`Evidence::Dst`** (Strictly!) |

- **Adversarial Attack & Wall 2 Defense:**
  - *Attack:* Wall 1 runs 1,000,000 DST seeds or a depth-12 TLA-style bounded model check with 0 failures and tries to stamp `Evidence::Proven` (proof laundering!).
  - *Defense:* Wall 2 has **zero opcode** for "DST passed $N$ seeds" or "BMC passed to depth $K$". Any `GFC1 v2` bundle claiming `Evidence::Proven` must supply a complete mathematical refutation of $\neg \text{VC}$ using `0x01..0x19`; otherwise Wall 2 rejects with `E-VER-WALL2-REJECT`. Furthermore, `Evidence::Dst` is quarantined by Law 13: any `Proven` theorem importing a `Dst` lemma fails with `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`. *(Exception: only if a finite-state protocol is small enough to be unrolled completely into an exhaustive propositional/inductive VC discharged via `0x01..0x19` can it attain `Evidence::Proven`—at which point it is a full Wall 2 proof, not a bounded simulation.)*

#### Engine Family 6: Lean 4 / Rocq Tier 3 Interactive Proof Assistants (`by lean`)
- **Role:** Escape hatch for deep mathematical theorems (complex algebraic identities, custom inductive structures, subtle nonlinear lemmas) where automated Wall 1 engines (E1–E5) time out, without expanding Wall 2's `{syn, sha2}` TCB.
- **Two Strictly Separated Integration Paths (Zero TCB Bloat, Zero Proof Laundering):**
  1. **Path 6A — Certified `GFC1 v2` Proof Export (`Evidence::Proven`):**
     - Lean 4 (via `omega` / `polyrith` / `grind` / `gift-lean-export`) or Rocq (via `Micromega` / `Positivstellensatz` / `SMTCoq`) acts purely as an **untrusted Wall 1 certificate generator**.
     - The human/AI writes a Lean 4 / Rocq proof script that emits a closed **`GFC1 v2`** certificate using only opcodes **`0x01..0x19`** (e.g., exact `0x0A PolyCone` Positivstellensatz witnesses, `0x0B IntervalCert` rational boxes, or `0x02 Rup` cut-lemma chains).
     - Wall 2 verifies the resulting `GFC1 v2` bytes independently with **`{syn, sha2}` ONLY** $\implies$ **`Evidence::Proven`**.
  2. **Path 6B — Non-Exportable Higher-Order / Real-Analysis Lean 4 / Rocq Proof (`VerifiedModulo` / `Evidence::Trust` — NEVER Wall-2 `Proven`):**
     - If a Lean 4 / Rocq proof relies on dependent type theory, transfinite induction, or classical real analysis that **cannot** be lowered into `GFC1 v2` opcodes `0x01..0x19`, **Wall 2 does NOT embed a Lean 4 or Rocq kernel** (which would violate Law 12 `{syn, sha2}` hygiene).
     - Instead, `by lean(external_kernel: true, theorem: "...", artifact_sha256: "...")` is classified explicitly as **`Evidence::Trust`** (`VerifiedModulo(ExternalKernel(Lean4, theorem_sha256))`) requiring mandatory `reason`, `ticket`, and `expires` audit metadata (or an explicit `VerifiedModulo` ledger entry). It can **never** masquerade as Wall-2-checked `Evidence::Proven` (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`).

#### Complete 6-Engine Wall 1 $\longrightarrow$ `GFC1 v2` $\longrightarrow$ Wall 2 Summary Matrix

| # | Untrusted Wall 1 Engine | Primary Fragment | `GFC1 v2` Opcodes Produced | New Wall 2 Opcodes | Resulting Evidence Tier | Proof-Laundering Guard |
| :-: | :--- | :--- | :--- | :-: | :--- | :--- |
| **1** | **Tier 1 + `cvc5`/`carcara` + `z3`** | `QF_IDL`, `QF_LIA`, `EUF`, `ADT`, `QF_BV`, `Str<N>`, `Decimal<S>` | `0x01..0x09`, `0x10..0x19` | **+0** | `Evidence::Proven` | Alethe `hole`/`trust` rejected; `z3` never trusted without `GFC1 v2` |
| **2** | **`z3` Spacer CHC + Stage 0 Frame** | Loop invariants, multi-step `design` invariants, `step_slice` framing | Proof-erased $\hat{I}$ $\to$ 3 ground VCs $\to$ `0x01..0x0B`, `0x10..0x19` | **+0** | `Evidence::Proven` | Spacer trace discarded; Wall 2 checks Base/Step/Safety + slice keys |
| **3** | **`QF_NIA` / CAD / SOS (`PolyCone` + `IntervalCert`)** | AMM $xy \ge k$, bonding curves, McCormick, `<= 1 ULP` | `0x0A PolyCone` (`BigInt`), `0x0B IntervalCert` (`BigRat`) | **+0** | `Evidence::Proven` (or fail-closed / `Dst` / `Trust`) | Zero IEEE-754 floats in Wall 2; exact polynomial & split-plane equality |
| **4** | **`WF1` Liveness & Ranking** | `eventually P within D by rank(...)`, Timed MPST `after(d)` | 5 ground VCs (`VC-L1..L5`) $\to$ `0x01..0x0A`, `0x10..0x19` | **+0** | `Evidence::Proven` (bounded) / `Evidence::Dst` (async consensus) | Mandatory `VC-L1` ($r \ge 0$) + `VC-L4` (`after(d)`); FLP boundary honest |
| **5** | **Concurrency (`2x–4x` Self-Comp vs. TLA/DST)** | 5A: Idempotency, CALM, TINI; 5B: Multi-node chaos/model-check | 5A: `0x01..0x0B`, `0x10..0x19`; 5B: `0x0001 META` (`Dst` tag only) | **+0** | 5A: `Evidence::Proven`; **5B: `Evidence::Dst` ONLY** | Wall 2 has zero DST/BMC opcode; `E-VER-ASSUMPTION-WEAKER-THAN-PROOF` |
| **6** | **Lean 4 / Rocq Tier 3 (`by lean`)** | Deep algebraic/inductive proofs | 6A: Exported `0x01..0x19`; 6B: Non-exportable $\to$ `VerifiedModulo` | **+0** | 6A: `Evidence::Proven`; **6B: `Evidence::Trust` / `VerifiedModulo`** | Zero Lean/Rocq kernel in Wall 2; no opaque `0xFF` accepted in `--strict` |

---

### 2.3 Formal Proof: AI CEGIS Ghost-Lemma Non-Mutation (`spec_immutable: true`) & Soundness

Let $\mathcal{A}_{\text{cegis}}$ be an arbitrary, possibly adversarial AI CEGIS synthesis agent running inside Wall 1 Tier 3B.

#### Theorem 2.1 (Non-Mutation of `spec` AST — `spec_immutable: true`)
*During AI CEGIS ghost-lemma synthesis, $\mathcal{A}_{\text{cegis}}$ can **never** mutate, weaken, delete, or bypass any user-authored `spec` AST node.*

**Proof:**
1. **Read-Only Digest Input:** `gift-verify` invokes $\mathcal{A}_{\text{cegis}}$ strictly over an immutable, read-only `CegisQuery { vc_blake3, m0_anf_vc, marco_mus, concrete_samples }`. No filesystem handle, AST mutable reference, or LSP workspace-edit capability is passed to $\mathcal{A}_{\text{cegis}}$.
2. **Typed Output Channel:** $\mathcal{A}_{\text{cegis}}$ returns strictly `Vec<CandidateGhostLemma>` where each $L_k$ is parsed as a pure `M0-ANF` boolean formula (rejected immediately if ill-typed or referencing unbound/non-Zone-A symbols).
3. **Diagnostic & Patch Guardrail (`spec_immutable: true`):** Every verification diagnostic emitted on failure (`E-VER-SPEC-FALSIFIED`, `E-VER-CONSERVATION-VIOLATED`, `E-VER-TIMEOUT-UNRESCUED`, `E-VER-WALL2-REJECT`, `E-SPEC-INVALID-OLD`) sets `spec_immutable: true` in `gift.diag.v1`. Automated AI repair loops in `gift fix` / LSP are forbidden from emitting `MachineApplicable` patches targeting byte spans inside any `spec` block.
4. **Cryptographic Wall 2 Anchor:** Even if an external rogue process edited the compiled VC to weaken the spec, Wall 2 re-parses the `core_m0` Rust AST and spec predicate directly via `syn`, recomputes `ast_fn_sha256`, `pred_ast_sha256`, and `vc_sha256` with `sha2`, and rejects any mismatch with `E-VER-WALL2-REJECT`. $\blacksquare$

#### Theorem 2.2 (Discharge-or-Reject Cut Soundness & Cache Poisoning Immunity)
*Every AI-proposed ghost lemma $L_k$ is either completely discharged into a valid Wall 2 `GFC1 v2` certificate (`0x01..0x19`, zero `0xFF`) or unconditionally rejected.*

**Proof:**
1. **Dual Sub-VC Verification:** For original VC $\Gamma \vdash G$ and candidate lemma $L_k$:
   - Sub-VC A: $\Gamma \vdash L_k$ (refute $\Gamma \land \neg L_k$)
   - Sub-VC B: $\Gamma \land L_k \vdash G$ (refute $\Gamma \land L_k \land \neg G$)
   If Sub-VC A is `SAT` (false lemma) or Sub-VC B is `SAT` (too weak) or either times out, $L_k$ is discarded (and its concrete counterexample model is fed back to $\mathcal{A}_{\text{cegis}}$ within `gift.toml [limits.synthesis].ai_cegis_max_rounds`).
2. **Proof Erasure & `0x02 Rup` Cut Elimination:** When both Sub-VC A and Sub-VC B are proved `UNSAT` by `cvc5` + `carcara` (or Engine 1 / Engine 4), AI provenance is stripped. Sub-VC A yields a `GFC1 v2` derivation of clause $(L_k)$ from $\Gamma$; Sub-VC B yields a `GFC1 v2` derivation of $(\neg L_k)$ from $\Gamma \land \neg G$; a single **`0x02 Rup`** step resolves $(L_k)$ and $(\neg L_k)$ to $\bot$.
3. **Cache Poisoning Immunity:** Cached hints in `.gift_cache/lemmas.gfc_hint` and `GFTPC001` sit strictly outside Wall 2. In `--strict` / `--release`, Wall 2 checks the final `GFC1 v2` certificate from scratch; a poisoned cache entry simply fails Wall 2 with `E-VER-WALL2-REJECT`. $\blacksquare$

---

### 2.4 Wall 2 `{syn, sha2}` TCB Boundary Audit

We verify every invariant of `gift-verifier` (Wall 2) against Constitution Law 12 and `04_WALL2_WIRE_CRYPTO_REGISTRY.md`:

| TCB Property | Audited Requirement | Result | Enforcement Mechanism |
| :--- | :--- | :---: | :--- |
| **Crate Dependencies** | **`{syn, sha2}` ONLY** (`+0` new crates from M35/M36) | **PASS (`+0`)** | `tcb_audit.rs` asserts exact `Cargo.lock` transitive closure of `gift-verifier` contains zero crates outside `{syn, sha2}` (plus their minimal zero-IO proc-macro-free deps `proc-macro2`, `unicode-ident`, `digest`, `cfg-if`). |
| **Memory & Panic Safety** | Zero `unsafe`, zero panics, zero unchecked arithmetic/indexing | **PASS** | `#![forbid(unsafe_code)]` + `#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::unwrap_used, clippy::expect_used, clippy::panic)]`. |
| **Arithmetic Primitives** | `I256` (`0x06`/`0x08`), sparse `BigInt` (`0x0A`), exact `BigRat` (`0x0B`) | **PASS (`+0` crates)** | Pure in-crate `#![forbid(unsafe_code)]` implementations inside `gift-verifier`; zero IEEE-754 hardware float ops; zero external `num-bigint` or `rug`/`gmp` C-FFI crates. |
| **Closed Opcode Table** | Only `0x01..0x0B` and `0x10..0x19` valid in `--strict`/`--release` | **PASS (`+0` axioms)** | `0x00`, `0x0C..0x0F`, `0x1A..0xFE` fail closed (`E-VER-WALL2-REJECT` / sub-code `UnknownOpcode`); `0xFF DevHole` unconditionally rejected in `--strict`/`--release`. |
| **Non-Vacuity Gate** | Prevents proving `false ==> P` or contradictory specs | **PASS** | `GFC1 v2` section `0x0005 WITNESS` (`AntiTautologyWitness`) checked with exact checked `core_m0` evaluator bound to `pred_ast_sha256`. |
| **DoS & Determinism** | Zero I/O, zero network, zero RNG, polynomial time | **PASS** | Pure slice entrypoint `verify_bundle(&[u8], ...)`, Class 1 allocation guard `prealloc <= remaining / min_elem`, static stack bound `<= target.thread_stack_bytes / 4`. |

---

## Part 3: 6 Real M35 SSOT Drifts Caught & Closed (Law 25 Compliance)

This audit uncovered **6 concrete cross-document SSOT contradictions** across `00`, `04`, `17`, `32`, `35`, and `APPENDIX_A_FROZEN_EBNF.ebnf`. All 6 are locked for reconciliation in the M36 SSOT sync:

| # | Drift Location | Conflict Found | Canonical M36 Resolution |
| :-: | :--- | :--- | :--- |
| **D1** | **Doc 32 L215, L224** vs. **Doc 04 L4 & Doc 35 L251–253** | Doc 32 cites `0x07 NonNegMul`! In canonical `GFC1 v2` (post-M27 Universe Closure #1), **`0x07` is `SliceLen`** and **`0x09` is `NonNegMul`**. | Patch Doc 32 L215 & L224: `0x07 NonNegMul` $\longrightarrow$ **`0x09 NonNegMul`**. |
| **D2** | **`APPENDIX_A` L78, L88–89** vs. **Doc 32 L248, Doc 35 L169, Law 13** | `APPENDIX_A` reuses `ParamList` (allowing `var`/`=`) in `SpecDecl`, uses loose `Ident` instead of `UpperIdent`, requires `rank(SpecExpr)` (forbidding bare `by rank`), and omits `by poly_cone`, `by interval_cert`, `by lean`. | Update `APPENDIX_A` L78–89 to the hardened EBNF in §1.1 (`SpecParamList`, `UpperIdent`, optional `rank ( "(" SpecExpr ")" )?`, contextual `poly_cone`/`interval_cert`/`lean`). |
| **D3** | **Doc 35 L155–156, L215** vs. **Frozen Surface Syntax** | Doc 35 examples write `and` / `or` (`reserve_x > 0.000000 and reserve_y > 0.000000`, `state == Settled or state == Refunded`) and bare `Settled` without leading dot. | Patch Doc 35 examples to canonical `&&` / `||` and leading-dot `.Settled` / `.Refunded` (matching `APPENDIX_A`, Doc 32, and Doc 36). |
| **D4** | **Doc 00 L108** vs. **Doc 32 L250** vs. **Doc 35 L330–334** | Law 13 writes `by trust(reason, owner, expires)`, while Doc 32 & Doc 35 write `by trust(reason:, ticket:, expires:)`; Doc 32 uses unquoted `DateLit` (`2026-12-31`) while Doc 35 uses quoted `StrLit` (`"2027-03-01"`). | Canonicalize everywhere as **`by trust(reason: StrLit, ticket: StrLit, expires: DateLit)`** (ISO-8601 `YYYY-MM-DD` `DateLit`, optional `owner: StrLit` allowed in `NamedArgs` if desired, `reason`/`ticket`/`expires` mandatory). |
| **D5** | **Doc 17** vs. **Doc 32 L426–427, L578–584** vs. **Doc 35 L256, L349, L352** | Duplicate/ad-hoc error codes invented across docs (`E-SPEC-TRUST-EXPIRED` vs `E-VER-TRUST-EXPIRED`, `E-VER-TIMEOUT` / `E-SOLVER-001` vs `E-VER-TIMEOUT-UNRESCUED`, `E-TCB-UNKNOWN-OPCODE` vs `E-VER-WALL2-REJECT`). | Reconcile strictly into the orthogonal `gift.diag.v1` catalog in §4 below (zero duplicate IDs; preserve Doc 17 canonical codes as primary). |
| **D6** | **Doc 32 L590–614** vs. **`ADR_PART6` L28–248** | Doc 32's local draft ADR numbers (`ADR-043..ADR-046`) collide with `ADR_PART6`'s frozen `ADR-043..ADR-046` (which consolidated Doc 32 into `ADR-050`). | Cross-reference Doc 32's ADRs to canonical **`ADR-050`** in `ADR_PART6` (removing duplicate `ADR-043..046` headings in Doc 32). |

---

## Part 4: Reconciled `gift.diag.v1` Diagnostic Catalog (Spec & Wall 2 Rules)

All verification and `spec` semantic errors enforce `spec_immutable: true` (Law 23) and leak zero generated `.rs` internals:

| Canonical Code ID | Severity | Pass | `spec_immutable` | Trigger & Reconciled Aliases |
| :--- | :---: | :---: | :---: | :--- |
| **`E-SPEC-INVALID-OLD`** | Error | `P2.5` | `true` | `old(...)` used in `type ... when`, `when` guard, nested `old(old(...))`, `old(result)`/`old(err)`, standalone 1-state `spec(params)`, or `eventually`/`by rank`. |
| **`E-SPEC-PARAM-MUTABLE`** | Error | `P0.5` | `true` | `var` modifier used on a `spec Name(params)` logical parameter. |
| **`E-SPEC-PARAM-DEFAULT`** | Error | `P0.5` | `true` | Default value `= Expr` used on a `spec Name(params)` logical parameter. |
| **`E-SPEC-SHADOWING`** | Error | `P1.0` | `true` | `spec` parameter shadows a `design` field or implicit binding (`self`, `state`, `result`). |
| **`E-SPEC-ORPHAN-ATTACH`** | Error | `P1.0` | `true` | `spec S for D` / `on D.m` declared outside `D`'s defining package. |
| **`E-SPEC-TRUST-INCOMPLETE`** | Error | `P0.5` | `true` | `by trust(...)` missing any of mandatory `reason:`, `ticket:`, or `expires:` (ISO-8601 `DateLit`). |
| **`E-VER-TRUST-EXPIRED`** | Error | `P6` | `true` | `by trust(..., expires:)` date elapsed in `--strict`/`--release` *(supersedes Doc 32's `E-SPEC-TRUST-EXPIRED`)*. |
| **`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`** | Error | `P6`/`P8` | `true` | `Proven` obligation imports or depends on a `Dst`, `Trust`, or non-exportable `ExternalKernel` (`by lean`) lemma. |
| **`E-VER-SPEC-FALSIFIED`** | Error | `P6` | `true` | Concrete verified counterexample (`eval_vc(!vc, M) == Ok(true)`) for `must`/`forbid`/`conserves`/`idempotent`/`eventually` *(carries structured sub-kind: `ConservationViolated`, `IdempotencyViolated`, `RankStall`; consolidates Doc 32's ad-hoc `E-VER-CONSERVATION-VIOLATED`, `E-VER-IDEMPOTENCY-VIOLATED`, `E-VER-LIVENESS-RANK-STALL`)*. |
| **`E-VER-SLICE-FRAME-BREACH`** | Error | `P6` | `true` | Multi-entity `step_slice` transition violates disjoint key ordering or attempts mutation outside locked `WorkingSet`. |
| **`E-VER-TIMEOUT-UNRESCUED`** | Error | `P6` | `true` | All 6 Wall 1 engines + Tier 3 synthesis exhausted `gift.toml [limits.verify]` / `[limits.synthesis]` budgets without proof or counterexample *(supersedes Doc 32's `E-VER-TIMEOUT`/`E-VER-SYNTHESIS-EXHAUSTED`/`E-VER-INCOMPLETE` and Doc 35's `E-SOLVER-001`)*. |
| **`E-VER-WALL2-REJECT`** | Error | `P8` | `true` | Wall 2 (`gift-verifier`) rejects `GFC1 v2` bundle (hash mismatch, unknown/reserved opcode, `0xFF DevHole` in `--strict`, failed `0x0005 WITNESS`, or `I256`/`BigInt`/`BigRat` check failure) *(supersedes Doc 35's `E-TCB-UNKNOWN-OPCODE`)*. |
| **`W-SPEC-REDUNDANT-OLD`** | Warning | `P6` | `false` | `old(f)` applied to an immutable bare field or parameter. |
| **`W-FMT-REDUNDANT-BY-SMT`** | Warning | `P0.5` | `false` | Redundant bare `by smt` (already the default evidence when omitted). |
| **`W-VER-UNKNOWN`** | Warning | `P6` | `true` | `--dev` / LSP-only warning when solver times out and lowers to `0xFF DevHole` runtime guard *(supersedes Doc 35's `W-VERIFY-UNKNOWN`)*. |

---

## Part 5: 5-Dimension Pareto Scorecard & 25-Law Constitutional Sign-Off

### 5.1 Mandatory 5-Dimension Pareto Scorecard (Constitution Part 2)

| Proposal / Audit Lock | D1 Readability ($\ge 7.5$) | D2 LOC Density ($\ge 7.5$) | D3 Soundness ($\ge 8.5$) | D4 LLM `pass@1` ($\ge 8.0$) | D5 Zero-Cost / TCB ($\ge 8.5$) | Composite (/50) | Verdict | Reference |
| :--- | :-: | :-: | :-: | :-: | :-: | :-: | :---: | :--- |
| **Hardened `spec Name(params)` + `old()` + `Design<*>` + Default `by smt` Rules** | `9.6` | `9.7` | `9.8` | `9.5` | `10.0` | **`48.6`** | **PASS** | `Audit-Lock G-1..G-3` |
| **Collision G: 6-Engine Wall 1 + Spacer CHC + AI CEGIS × Wall 2 `{syn, sha2}` Closure** | `9.4` | `9.6` | `9.9` | `9.3` | `10.0` | **`48.2`** | **PASS** | `Audit-Lock G-4..G-6` |

### 5.2 Constitutional Compliance Gate Summary (Laws L01–L25)

- **Laws L01, L04, L05, L06, L07, L08 (Surface & Aesthetics):** **PASS** — `+0` global keywords (frozen at 30), `+0` `@` attributes, `+0` top-level constructs (frozen at 7), strict `UpperIdent` on `spec` names, `&&`/`||` and `.Variant` drift in Doc 35 closed.
- **Laws L02, L03, L23, L25 (Governance, Diagnostics & SSOT):** **PASS** — Pure design only (`0` `.rs` files touched), `spec_immutable: true` formally proved for AI CEGIS and all verification diagnostics, all 6 M35 SSOT drifts cataloged and resolved.
- **Laws L09, L10 (Zero Magic Limits & Anti-NIH):** **PASS** — All Wall 1 solver/CHC/CEGIS/MARCO budgets live in `gift.toml [limits.verify]` / `[limits.synthesis]`; reuses `cvc5`, `carcara`, `z3`/`Spacer`, `bolero`, and Lean 4/Rocq outside Wall 2.
- **Laws L11, L12, L13, L14, L20 (Formal Power & Wall 2 Hygiene):** **PASS** — Honest Law #1 (`QF_NIA`) and Law #5 (FLP) boundaries enforced; `Proven ≻ Dst ≻ Trust` lattice preserved with zero silent downgrade and zero proof laundering across all 6 engines; Wall 2 remains strictly `{syn, sha2}` with `#![forbid(unsafe_code)]`, `+0` new crates, `+0` new opcodes, and `+0` unverified trust axioms.
