# 83. Class A — A20: Complete Catalog of All Provable Properties (`T1`–`T32`) & Mechanization Blueprint (Lean 4 + Iris/Rocq + Kani/SMT)

**Status:** Frozen v1.0 Class A Irreversible Formal Specification (A20)  
**Mode:** Pure Design Specification Only (Zero Rust Implementation)  
**Scope:** End-to-End 7-Layer Master Theorem Catalog (`T1`–`T32`), Formal Judgments, Proof Techniques, Mechanization Blueprint (Lean 4 + Iris/Rocq + Kani/SMT), TCB Partitioning, and Tripartite Verification Boundary  
**Cross-References:** `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws 1–25), `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `55`–`63` (Engineering Detail Specs), `69`–`71` (M39 Soundness Locks), `73`–`81` (M40 Class A Completion), `ADR-001`..`ADR-102`

---

## 0. Executive Mandate & Architectural Role of A20

Every industrial programming language makes implicit safety claims; almost none enumerate the **complete, closed set of formal theorems** required to make those claims mathematically true from lexer to distributed persistence, nor specify *which* properties are mechanized forever in an interactive theorem prover, *which* are translation-validated per compilation, and *which* remain empirically bounded by hardware, OS, and external networks.

This specification (**Class A — A20**) locks Gift v1.0's **Master Theorem Catalog (`T1`–`T32`)** across all **7 vertical architectural layers** and establishes the concrete **Mechanization Blueprint** across **Lean 4**, **Iris/Rocq**, and **Kani/SMT**.

### Three Non-Negotiable Constitutional Laws Governing A20
1. **Zero Proof Laundering (Constitution Law 13):** No theorem in `T1`–`T32` may silently assume an unverified external oracle (`Proven > Dst > Trust`). Where mathematical or physical impossibilities exist (Halting/Rice/`QF_NIA`, Spec-to-Intent, External Oracle Drift, *Trusting Trust*, CAP/FLP/Two Generals — Constitution Law 11), the exact residual trust boundary is explicitly carved out in Section 4.
2. **Minimal Wall 2 TCB (Constitution Law 12):** Surface ergonomics, Wall 1 solvers (Tier 1/2/3), Alethe translators, and proof caches (`GFTPC001`) are **never** part of the soundness TCB. Soundness of verified user programs reduces strictly to the Wall 2 kernel (`T16`–`T19`), whose proof-checker semantics are mechanized forever.
3. **Pure Design Lock (Constitution Law 2):** All formal judgments, operational semantics, and mechanization module topologies herein are normative mathematical specifications—zero Rust implementation code is authored or assumed.

---

## 1. The 7-Layer Formal Verification Stack & Theorem Dependency DAG

The 32 theorems form a stratified, acyclic dependency DAG. Each layer's soundness theorems discharge the preconditions required by higher layers:

```text
┌─────────────────────────────────────────────────────────────────────────────┐
│ LAYER 7: COMPILER PASSES, INCREMENTAL SOUNDNESS & DETERMINISM (T29–T32)     │
│   T29 CirBody -> gift-vm  |  T30 L1-MemIR -> Rust-0                         │
│   T31 DST Bit-Exactness   |  T32 Salsa 2022 Incremental Equivalence         │
└───────────────────────────────▲─────────────────────────────────────────────┘
                                │ preserves semantics & traces of
┌───────────────────────────────┴─────────────────────────────────────────────┐
│ LAYER 6: SECURITY, INFORMATION FLOW & EXACT ARITHMETIC (T25–T28)            │
│   T25 Mode 3 TINI (Secret/Tenant)  |  T26 Taint Integrity & FFI Firewall    │
│   T27 Decimal/Money Single-Round   |  T28 TotalF64 Total Order & Eq/Ord/Hash│
└───────────────────────────────▲─────────────────────────────────────────────┘
                                │ relies on effect, capability & CPS invariants
┌───────────────────────────────┴─────────────────────────────────────────────┐
│ LAYER 5: CONCURRENCY, DURABILITY & DISTRIBUTED PERSISTENCE (T20–T24)        │
│   T20 Structured Conc & MPST  |  T21 PersistedCps + GSP2 Branch Ledger      │
│   T22 Axiom A2 Migration      |  T23 E2 Outbox Exact-Once | T24 CALM        │
└───────────────────────────────▲─────────────────────────────────────────────┘
                                │ relies on verified M0-ANF & memory safety
┌───────────────────────────────┴─────────────────────────────────────────────┐
│ LAYER 4: VERIFICATION KERNEL — WALL 2 (GFC1 v2) (T16–T19)                   │
│   T16 GFC1 v2 Soundness       |  T17 O(|V|+|E|) Non-Recursive Termination   │
│   T18 Zero-Trust Wall 1 Indep |  T19 Modular AG & Anti-Tautology Soundness  │
└───────────────────────────────▲─────────────────────────────────────────────┘
                                │ verifies M0-ANF VCs; relies on MVS-2A safety
┌───────────────────────────────┴─────────────────────────────────────────────┐
│ LAYER 3: MEMORY, OWNERSHIP & ZERO-OVERHEAD LOWERING (MVS-2A) (T11–T15)      │
│   T11 Aliasing XOR Mutability |  T12 Use-After-Move Impossibility           │
│   T13 Zone A Zero-Heap/Stack  |  T14 Perceus CowArc Reuse Equivalence       │
│   T15 Guaranteed rustc NLL Acceptance (T_a .. T_e)                          │
└───────────────────────────────▲─────────────────────────────────────────────┘
                                │ lowers well-typed lambda_Gift v2 terms
┌───────────────────────────────┴─────────────────────────────────────────────┐
│ LAYER 2: CORE TYPE & ALGEBRAIC EFFECT SOUNDNESS (lambda_Gift v2) (T4–T10)   │
│   T4 Progress | T5 Preservation | T6 Effect Containment & Zone Isolation    │
│   T7 Capability Non-Forgery | T8 ACI Error-Row Subsumption                  │
│   T9 Variance & Skolem Soundness | T10 Exhaustiveness, Never & Principal HM │
└───────────────────────────────▲─────────────────────────────────────────────┘
                                │ types unambiguous ASTs parsed from source
┌───────────────────────────────┴─────────────────────────────────────────────┐
│ LAYER 1: SYNTAX, PARSING & LOSSLESS FORMATTING (T1–T3)                      │
│   T1 LL(2) Determinism O(N) | T2 Zero Ambiguity | T3 Lossless Trivia/Fmt    │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Master Theorem Catalog (`T1`–`T32`)

### 2.1 Master Summary Matrix

| ID | Layer | Theorem Name | Proof Technique | Mechanization Engine | Est. LOC | Verification Tier | Primary Spec Anchor |
| :--- | :---: | :--- | :--- | :--- | :---: | :---: | :--- |
| **T1** | L1 | LL(2) Determinism & $O(N)$ Termination | Constructive FIRST$_2$/FOLLOW$_2$ Disjointness | Lean 4 | 1,800 | **Mechanized Forever** | Doc 55, Doc 81, App A |
| **T2** | L1 | Zero-Ambiguity Grammar Uniqueness | Structural Induction on LL(2) Parse Table | Lean 4 | 900 | **Mechanized Forever** | Doc 55, App A (169 prods) |
| **T3** | L1 | Lossless `TriviaMap` & Formatter Round-Trip | Algebraic Bijection + Wadler-Lindig Induction | Lean 4 + PropTest | 2,200 | **Mechanized Forever** | Doc 55 (`F1`–`F12`) |
| **T4** | L2 | Core $\lambda_{\text{Gift}}$ v2 Progress | Syntactic Wright-Felleisen (Canonical Forms) | Lean 4 | 2,800 | **Mechanized Forever** | Doc 20, Doc 69 |
| **T5** | L2 | Core $\lambda_{\text{Gift}}$ v2 Preservation | Syntactic Substitution + Store-Typing Induction | Lean 4 | 3,600 | **Mechanized Forever** | Doc 20, Doc 69 |
| **T6** | L2 | Effect Containment & Zone Isolation | Syntactic Preservation + Effect-Row Inversion | Lean 4 | 1,600 | **Mechanized Forever** | Doc 20, Doc 56 |
| **T7** | L2 | Capability Non-Forgery & Rank-2 Authority | Step-Indexed Logical Relations (Parametricity) | Iris/Rocq | 4,200 | **Mechanized Forever** | Doc 20, Doc 69 |
| **T8** | L2 | ACI Error-Row Subsumption Soundness | Quotient Algebra + Invariant `var` Subtyping | Lean 4 | 1,900 | **Mechanized Forever** | Doc 56, Doc 69 (Hole 1) |
| **T9** | L2 | Variance, Subtyping & Skolem Soundness | Logical Relations + Existential Skolem Scoping | Iris/Rocq + Lean 4 | 3,400 | **Mechanized Forever** | Doc 69 (Holes 2–4) |
| **T10** | L2 | Exhaustiveness, `Never` ($\bot$) & Principal HM | Maranget Matrix Induction + Unifier MGU | Lean 4 | 3,100 | **Mechanized Forever** | Doc 56, Doc 75, Doc 78 |
| **T11** | L3 | MVS-2A Aliasing XOR Mutability & DRF | Separation Logic / Ghost-State Invariants | Iris/Rocq | 5,500 | **Mechanized Forever** | Doc 60 (I1–I2) |
| **T12** | L3 | Use-After-Move & Dangling-Lease Impossibility | Linear Resource Algebra + LIFO Drop Semantics | Iris/Rocq | 3,800 | **Mechanized Forever** | Doc 60 (I3–I4), Doc 73 |
| **T13** | L3 | Zone A Zero-Heap & Bounded-Stack ($\le \text{StackBound}$) | Acyclic Call-Graph Induction + Static Frame Sum | Lean 4 + Per-Compile Check | 1,700 | **Mechanized + TV** | Doc 23, Doc 60 |
| **T14** | L3 | Perceus Static `CowArc` Reuse Equivalence | Contextual Refinement via Logical Relations | Iris/Rocq | 4,100 | **Mechanized Forever** | Doc 60 (`P4.3`–`P4.4`) |
| **T15** | L3 | Guaranteed `rustc` NLL Acceptance ($\mathcal{T}_a$–$\mathcal{T}_e$) | Simulation onto Mini-Rust-NLL Region Calculus | Lean 4 + Kani | 4,600 | **Mechanized + TV** | Doc 60 (`P4.5`–`P7`) |
| **T16** | L4 | Wall 2 `GFC1 v2` Proof-Checker Soundness | Semantic Validity over $\mathcal{L}_{\text{M0}}$ + $\mathbb{Z}$-Farkas | Lean 4 | 5,200 | **Mechanized Forever** | Doc 57, `GFC1 v2` |
| **T17** | L4 | Wall 2 Non-Recursive $O(|V|+|E|)$ Termination | Explicit Variant Measure on Acyclic DAG + Stream | Lean 4 + Kani | 1,400 | **Mechanized Forever** | Doc 57 (§3) |
| **T18** | L4 | Zero-Trust Wall 1 Independence & No Laundering | Information-Theoretic Cut + Evidence Lattice | Lean 4 | 1,100 | **Mechanized Forever** | Doc 57, Law 12–13 |
| **T19** | L4 | Modular AG Non-Circularity & Anti-Tautology | Well-Founded Induction on $\mathrm{rank}(D)$ | Lean 4 | 1,800 | **Mechanized + TV** | Doc 57, Doc 71 |
| **T20** | L5 | Structured Concurrency & Timed Affine MPST | Session-Type Preservation + Timed Progress | Iris/Rocq | 5,800 | **Mechanized Forever** | Doc 20, Doc 70 |
| **T21** | L5 | `PersistedCps` + `GSP2` Branch Ledger Bisimulation | Weak Bisimulation ($\approx$) under Crash-Restart | Iris/Rocq + TLA+/DST | 6,400 | **Mechanized + DST** | Doc 58, Doc 70 |
| **T22** | L5 | Axiom A2 Cross-Epoch Migration Safety | Stratified Hash Lattice + Drain Termination | Lean 4 + TLA+ | 3,900 | **Mechanized + TV** | Doc 58, Doc 79 |
| **T23** | L5 | E2 Outbox Linearizability & 3-Tier Delivery | Linearizability Proof (History Refinement) | Iris/Rocq + DST | 4,200 | **Mechanized + DST** | Doc 58, Doc 70, Law 19 |
| **T24** | L5 | CALM Monotonicity & Coordination-Free Confluence | Lattice Theory (Join-Semilattice ACI Confluence) | Lean 4 | 1,600 | **Mechanized Forever** | Doc 20, Law 11 |
| **T25** | L6 | Mode 3 TINI (`Secret<T>` & `TenantCap<'t>`) | Binary Step-Indexed Logical Relations ($\mathcal{C}\times\mathcal{I}$) | Iris/Rocq | 5,400 | **Mechanized Forever** | Doc 20, Doc 63, Law 18 |
| **T26** | L6 | Taint Integrity & Zone C FFI Panic Firewall | Dual-Lattice Flow Invariant + Boundary Wrapping | Lean 4 | 2,100 | **Mechanized + TV** | Doc 63, Doc 80 |
| **T27** | L6 | `Decimal<S>` / `Money<C>` Single-Round & Conservation | Exact Integer Arithmetic (`I256`) + Residual Bounds | Lean 4 + Kani/SMT | 3,200 | **Mechanized Forever** | Doc 61, Law 20 |
| **T28** | L6 | `TotalF64` Total Order & `Eq`/`Ord`/`Hash` Laws | IEEE 754-2019 Bit-Vector Algebraic Proof | Lean 4 + SMT (Bitwuzla) | 1,500 | **Mechanized Forever** | Doc 74 (Lock A10) |
| **T29** | L7 | `CirBody -> gift-vm` (`GFVM1`) Equivalence & Fuel | Forward Lockstep Simulation + Fuel Monotonicity | Lean 4 | 4,400 | **Mechanized + TV** | Doc 47, Doc 60, Law 22 |
| **T30** | L7 | `L1-MemIR -> Rust-0` Trace & Eval-Order Preservation | Trace-Preserving Forward Simulation (CompCert-style) | Lean 4 + Diff-Oracle | 5,600 | **Mechanized + TV** | Doc 60, Doc 73 |
| **T31** | L7 | DST Bit-Exact Determinism & BMC Bridge Fidelity | Deterministic Transition Function + $\Psi_{\text{BMC}}$ Soundness | Lean 4 + Cross-Arch CI | 2,900 | **Mechanized + DST** | Doc 21, Doc 70 |
| **T32** | L7 | Salsa 2022 Incremental From-Scratch Equivalence | Memoized DAG Confluence + Firewall Invariance | Lean 4 | 2,700 | **Mechanized Forever** | Doc 62, Track 9 |
| **TOTAL** | **L1–L7** | **32 End-to-End Formal Theorems** | **Hybrid Syntactic + Iris + SMT/Kani** | **Lean 4 + Iris + Kani** | **~104,400** | **3-Tier Partition** | **Complete v1.0 SSOT** |

---

### 2.2 Layer 1 — Syntax, Parsing & Lossless Formatting (`T1`–`T3`)

#### **T1 — Deterministic LL(2) Parseability & $O(N)$ Linear-Time Termination**
- **Formal Judgment:** Let $G_{\text{Gift}} = (N, \Sigma, P, \text{SourceFile})$ be the frozen 169-production grammar (`APPENDIX_A_FROZEN_EBNF.ebnf`) with 30 global reserved keywords and `TokenKind::At` banned. For every non-terminal $A \in N$ with distinct productions $A \to \alpha_1 \mid \alpha_2$ ($\alpha_1 \neq \alpha_2$), the 2-token lookahead sets are strictly disjoint:
  $$\mathrm{FIRST}_2(\alpha_1 \cdot \mathrm{FOLLOW}_2(A)) \;\cap\; \mathrm{FIRST}_2(\alpha_2 \cdot \mathrm{FOLLOW}_2(A)) = \emptyset$$
  Furthermore, the `FOLLOW_TYPE_ARGS` split predicate for zero-turbofish generic instantiation `f<T>(x)` and the `P0.0`–`P0.5` panic-mode error-recovery automaton consume at least one token per recovery step, guaranteeing total termination in $O(|\vec{\tau}|)$ steps for any token stream $\vec{\tau} \in \Sigma^*$ (valid or malformed).
- **Proof Technique:** Constructive decidable computation of $\mathrm{FIRST}_2 / \mathrm{FOLLOW}_2$ tables over all 169 productions in Lean 4 (`decide` / verified fixpoint checker), plus a strict well-founded variant on remaining token length $|\vec{\tau}|$ for error recovery.
- **Mechanization:** Lean 4 (~1,800 LOC). **TCB:** Zero runtime TCB; verified at grammar freeze.

#### **T2 — Zero-Ambiguity Grammar Uniqueness**
- **Formal Judgment:** For every token stream $\vec{\tau} \in \mathcal{L}(G_{\text{Gift}})$, there exists a **unique** leftmost derivation tree $T$:
  $$\forall \vec{\tau} \in \Sigma^*,\; \forall T_1, T_2.\;\; (\text{SourceFile} \Rightarrow^*_{lm} T_1 \land \mathrm{yield}(T_1) = \vec{\tau}) \;\land\; (\text{SourceFile} \Rightarrow^*_{lm} T_2 \land \mathrm{yield}(T_2) = \vec{\tau}) \implies T_1 = T_2$$
- **Proof Technique:** Direct corollary of **T1** by structural induction on the deterministic LL(2) predictive parse table (including Pratt precedence climbing table determinism for binary operators and `x => expr` arrows).
- **Mechanization:** Lean 4 (~900 LOC). **TCB:** Zero runtime TCB.

#### **T3 — Lossless Red-Green CST, `TriviaMap` Preservation & Formatter Round-Trip Idempotence**
- **Formal Judgment:** Let $\mathrm{parse}_{\text{cst}} : \text{UTF8} \to \text{CST}$, $\mathrm{erase} : \text{CST} \to \text{AST}$, $\mathrm{comments} : \text{CST} \to \text{List}(\text{Comment})$, and $\mathrm{fmt} : \text{CST} \to \text{UTF8}$ (Wadler-Lindig rules `F1`–`F12` with sidecar `TriviaMap`). For every valid source string $s$ with $\mathrm{parse}_{\text{cst}}(s) = c$:
  1. *CST Losslessness:* $\mathrm{text}(c) = s$ (byte-for-byte identity).
  2. *AST Round-Trip:* $\mathrm{erase}(\mathrm{parse}_{\text{cst}}(\mathrm{fmt}(c))) = \mathrm{erase}(c)$.
  3. *100% Comment Preservation:* $\mathrm{comments}(\mathrm{parse}_{\text{cst}}(\mathrm{fmt}(c))) = \mathrm{comments}(c)$ (preserving `//`, `///`, `////`, and `Eof` trailing trivia).
  4. *Formatter Idempotence:* $\mathrm{fmt}(\mathrm{parse}_{\text{cst}}(\mathrm{fmt}(c))) = \mathrm{fmt}(c)$.
- **Proof Technique:** Structural induction over CST node kinds and Wadler-Lindig `Doc` combinators, proving every pretty-printing rule emits tokens that re-parse to the exact same AST node and re-attach trivia identically.
- **Mechanization:** Lean 4 (~2,200 LOC) + differential property fuzzing on corpus. **TCB:** Formatter outside security TCB; guarantees zero semantic drift during `gift fmt`.

---

### 2.3 Layer 2 — Core Type & Algebraic Effect Soundness ($\lambda_{\text{Gift}}$ v2) (`T4`–`T10`)

Let the Core $\lambda_{\text{Gift}}$ v2 typing judgment be:
$$\Gamma;\; \Delta;\; \Sigma;\; z \;\vdash\; e : \tau \;!\; \rho \;[\varepsilon]$$
where $\Gamma$ is the value/type environment, $\Delta$ is the linear/affine lease & typestate context, $\Sigma$ is the store/heap typing, $z \in \{Z_A, Z_B, Z_C\}$ is the execution zone ($Z_A <: Z_B <: Z_C$), $\tau$ is the value type, $\rho$ is the ACI error union row (`! E1 | E2`), and $\varepsilon$ is the Leijen scoped algebraic effect row (`with [Eff, ..e]`).

#### **T4 — Core $\lambda_{\text{Gift}}$ v2 Progress**
- **Formal Judgment:** For any closed well-typed configuration $\emptyset; \Delta; \Sigma; z \vdash e : \tau \;!\; \rho \;[\varepsilon]$ and store $\sigma$ satisfying $\Sigma \models \sigma$, one of the following holds:
  1. $e$ is a terminal outcome value $\mathrm{Ok}(v)$, $\mathrm{Fail}(w)$ (with $w : \rho$), $\mathrm{Cancel}(r)$, or $\mathrm{Halt}(h)$;
  2. $e = E[\mathrm{perform}\;\mathrm{op}(v)]$ where $\mathrm{op} \in \varepsilon$ is an unhandled effect operation and $E$ is an evaluation context containing no handler for $\mathrm{op}$; or
  3. There exist $\sigma', e'$ such that $\langle \sigma, e \rangle \longrightarrow_z \langle \sigma', e' \rangle$.
- **Proof Technique:** Syntactic Wright-Felleisen induction on the typing derivation with Canonical Forms lemmas for every Gift v1.0 type constructor (records, enums, `Option`, `Decimal<S>`, `Money<C>`, closures, `Cont`, `Design<S>`, `Never`).
- **Mechanization:** Lean 4 (~2,800 LOC). **TCB:** Core metatheory; mechanized forever.

#### **T5 — Core $\lambda_{\text{Gift}}$ v2 Preservation (Subject Reduction)**
- **Formal Judgment:** If $\emptyset; \Delta; \Sigma; z \vdash e : \tau \;!\; \rho \;[\varepsilon]$, $\Sigma \models \sigma$, and $\langle \sigma, e \rangle \longrightarrow_z \langle \sigma', e' \rangle$, then there exist $\Delta', \Sigma' \supseteq \Sigma$ such that $\Sigma' \models \sigma'$ and:
  $$\emptyset;\; \Delta';\; \Sigma';\; z \;\vdash\; e' : \tau' \;!\; \rho' \;[\varepsilon'] \quad \text{with } \tau' <: \tau,\; \rho' \subseteq_{\text{ACI}} \rho,\; \varepsilon' \subseteq_{\text{row}} \varepsilon$$
  Moreover, every affine 1-shot `Cont` lease consumed or aborted invokes its mandatory LIFO `Abort(Cont)` cleanup before disappearing from $\Delta'$.
- **Proof Technique:** Syntactic substitution lemmas (value substitution, type/row substitution, effect-handler deep-substitution, store-extension monotonicity) by induction on $\langle \sigma, e \rangle \longrightarrow_z \langle \sigma', e' \rangle$.
- **Mechanization:** Lean 4 (~3,600 LOC). **TCB:** Core metatheory; mechanized forever.

#### **T6 — Effect Containment & 3-Zone Isolation**
- **Formal Judgment:**
  1. *Effect Containment:* If $\emptyset; \Delta; \Sigma; z \vdash e : \tau \;!\; \rho \;[\varepsilon]$ and $E \notin \mathrm{labels}(\varepsilon)$, then no reachable configuration $\langle \sigma, e \rangle \longrightarrow_z^* \langle \sigma', E'[\mathrm{perform}\;E.\mathrm{op}(v)] \rangle$ ever emits an unhandled operation of $E$.
  2. *Zone A Isolation:* If $z = Z_A$, then $\varepsilon = \emptyset$ (pure total `core_m0`), no heap-allocating primitive or Zone B/C effect is reachable in any reduction trace, and every value imported from Zone C across Seam S1–S3 enters typed as `Untrusted<T>`.
- **Proof Technique:** Direct induction over multi-step reduction traces combining **T4**, **T5**, and Effect-Row Inversion (Leijen scoped rows with strict occurs-check `E-RECURSIVE-EFFECT-ROW`).
- **Mechanization:** Lean 4 (~1,600 LOC). **TCB:** Core metatheory; mechanized forever.

#### **T7 — Capability Non-Forgery & Rank-2 Authority Confinement**
- **Formal Judgment:** Let $\mathcal{K} \in \{\text{Session}\langle \text{out } R \rangle,\; \text{TenantCap}\langle 't \rangle,\; \text{OneShotLease},\; \text{Verified}\langle T \rangle\}$ be an unforgeable capability family with sealed constructor(s) private to its defining `std.*` module. For any user term $e$ typed in context $\Gamma$ containing no capability of family $\mathcal{K}$ (or only capabilities bound to a different Rank-2 brand $'t' \neq 't$):
  $$\Gamma \vdash e : \tau \implies \nexists v \in \mathrm{reachable\_values}(e).\; v : \mathcal{K}\langle 't \rangle$$
  In particular, no value referencing a Rank-2 tenant brand `'t` can escape its `with_tenant<'t>(...)` scope.
- **Proof Technique:** Step-indexed unary/binary logical relations (Reynolds parametricity + sealed abstract type interpretation in Iris/Rocq) proving representation independence and Rank-2 skolem confinement.
- **Mechanization:** Iris/Rocq (~4,200 LOC). **TCB:** Core metatheory; mechanized forever.

#### **T8 — ACI Error-Row Subsumption Soundness**
- **Formal Judgment:** Under the ACI congruence $\equiv_{\text{ACI}}$ (Associativity, Commutativity, Idempotence, with `Never` as identity $\bot$):
  1. $\rho_1 \equiv_{\text{ACI}} \rho_2 \implies (\Gamma \vdash e : \tau \;!\; \rho_1 \;[\varepsilon] \iff \Gamma \vdash e : \tau \;!\; \rho_2 \;[\varepsilon])$.
  2. Subsumption $\rho_1 \subseteq_{\text{ACI}} \rho_2$ is sound in covariant return positions and **invariant** inside mutable `var` references and mutable slots (`E-VAR-ERR-INVARIANCE`, Lock A6a Hole 1), preventing error-type pollution via aliasing.
- **Proof Technique:** Quotient-set algebra over finite sorted canonical error lists + syntactic preservation check for `var` update rules.
- **Mechanization:** Lean 4 (~1,900 LOC). **TCB:** Core metatheory.

#### **T9 — Variance, Subtyping & Existential Skolem Soundness**
- **Formal Judgment:** Under the **Permanent Zero-Bivariance Law** (every type parameter variance $v \in \{\text{Cov}, \text{Contra}, \text{Inv}\}$, never bivariant):
  1. *Subtyping Soundness:* $\tau_1 <: \tau_2 \implies \llbracket \tau_1 \rrbracket \subseteq \llbracket \tau_2 \rrbracket$ in the semantic type model.
  2. *Skolem Non-Escape (Hole 2):* Opening an existential `Design<*>` introduces a fresh rigid Skolem state type $\hat{S}$ that cannot appear free in the return type $\tau$, effect row $\varepsilon$, or escaping closure environment (`E-TYP-SKOLEM-ESCAPE`).
  3. *Role Attenuation (Hole 3):* `Session<out Role>` is strictly covariant in `Role` ($\text{Admin} <: \text{Editor} <: \text{Viewer}$), never contravariant.
  4. *Coherent Handle Preservation (Hole 4):* `coherent handle` dispatch resolution is invariant under subtyping coercions (no diamond ambiguity or subtype-dependent handler override).
- **Proof Technique:** Step-indexed semantic subtyping in Iris/Rocq combined with syntactic Skolem scoping proofs in Lean 4 (Lock A6a, Doc 69).
- **Mechanization:** Iris/Rocq + Lean 4 (~3,400 LOC). **TCB:** Core metatheory.

#### **T10 — Pattern Exhaustiveness, `Never` ($\bot$) Totality & Decidable Principal Typeability**
- **Formal Judgment:**
  1. *Exhaustiveness (Lock A14):* If Maranget's `is_exhaustive(P, \tau)` (extended with `QF_LIA` refined-interval splitting and identical `PatOr` binding enforcement) returns `true`, then every runtime value $v : \tau$ matches at least one arm in $P$.
  2. *`Never` ($\bot$) Totality (Lock A11):* $\llbracket \text{Never} \rrbracket = \emptyset$; any expression of type `Never` diverges, returns, breaks, or exits via `Fail`/`Cancel`/`Halt` and never produces a normal value.
  3. *Decidable Principal HM:* Level-based bidirectional unification with strict occurs-check and polymorphic recursion rejection (`E-TYP-POLY-RECURSION`) terminates on all ASTs and computes a principal type scheme whenever one exists (no turbofish, no exponential backtracking).
- **Proof Technique:** Structural induction on Maranget pattern matrices; well-founded induction on unification variable count + type-term size (Martelli-Montanari MGU theorem).
- **Mechanization:** Lean 4 (~3,100 LOC). **TCB:** Typechecker metatheory.

---

### 2.4 Layer 3 — Memory, Ownership & Zero-Overhead Lowering (MVS-2A) (`T11`–`T15`)

Let the MVS-2A abstract ownership state at program point $\ell$ be $\Delta_\ell = (\Gamma, \Omega_\ell, \Lambda_\ell, \mathcal{A}_\ell, \mathcal{D}_\ell)$ where $\Omega_\ell$ tracks ownership (`Owned | Moved | Partial`), $\Lambda_\ell$ tracks active borrows/leases, $\mathcal{A}_\ell$ tracks place-projection disjointness (`split_at_mut`), and $\mathcal{D}_\ell$ tracks the deterministic reverse-LIFO drop stack.

#### **T11 — Aliasing XOR Mutability & Data-Race Freedom (DRF)**
- **Formal Judgment:** For every well-checked `L1-MemIR` program satisfying MVS-2A Invariants **I1** (Aliasing XOR Mutability) and **I2** (Ancestor/Descendant Freeze), at every reachable machine state $\langle H, S, \ell \rangle$:
  $$\forall p_1, p_2 \in \mathrm{ActivePlaces}(\ell).\;\; \mathrm{Overlap}(p_1, p_2) \land \mathrm{Mut}(p_1) \implies p_1 = p_2$$
  Consequently, across all concurrent tasks in `parallel`/`race`, no two tasks simultaneously access the same memory location with at least one write (strict Data-Race Freedom).
- **Proof Technique:** Separation logic (`∗` separating conjunction + fractional permissions $q \in (0, 1]$) in Iris/Rocq establishing a semantic invariant linking $\Delta_\ell$ to heap ownership.
- **Mechanization:** Iris/Rocq (~5,500 LOC). **TCB:** Memory-safety metatheory; mechanized forever.

#### **T12 — Use-After-Move & Dangling-Lease Impossibility**
- **Formal Judgment:** Under MVS-2A Invariants **I3** (1-shot linear lease + `!CPS` pin discipline across yield points) and **I4** (deterministic reverse-LIFO drop + explicit `EndBorrow`):
  1. No instruction reads or writes a place $p$ with $\Omega_\ell(p) = \text{Moved}$.
  2. Every active borrow/lease in $\Lambda_\ell$ points to a live, initialized allocation in $H$.
  3. Every owned value is dropped **at most once** (and **exactly once** on normal/error/cancel unwind in strict reverse-LIFO order).
- **Proof Technique:** Linear resource algebra in Iris/Rocq with explicit drop-flag ghost state and step-indexed lifetime adequacy.
- **Mechanization:** Iris/Rocq (~3,800 LOC). **TCB:** Memory-safety metatheory.

#### **T13 — Zone A Zero-Heap & Static Bounded-Stack Soundness ($\le \text{StackBound}$)**
- **Formal Judgment:** For every Zone A `core_m0` entry point $f$ (compiled with `#![no_std]` and zero `alloc` linkage) whose call graph $G_f$ is acyclic (`E-DESIGN-CYCLE` + no unbounded recursion in `M0-ANF`):
  1. *Zero Heap:* $\forall \text{trace } \pi \text{ of } f,\; \mathrm{HeapAllocCount}(\pi) = 0$.
  2. *Bounded Stack:* Defining $\mathrm{MaxStack}(g) = \mathrm{FrameSize}(g) + \max_{h \in \mathrm{callees}(g)} \mathrm{MaxStack}(h)$, every execution of $f$ obeys:
     $$\mathrm{PeakStackBytes}(\pi) \le \mathrm{MaxStack}(f) \le \text{StackBound}$$
     (e.g., `16 KiB` for embedded Cortex-M/RISC-V profiles, or configured `gift.toml [limits.zone_a]`).
- **Proof Technique:** Well-founded induction on acyclic call graph $G_f$ in Lean 4 (soundness of the static stack-bound recurrence) + per-compile translation validation of concrete target frame sizes from `L1-MemIR` / target ABI metadata.
- **Mechanization:** Lean 4 (~1,700 LOC) + per-compile ABI frame check. **TCB:** Recurrence mechanized forever; target frame byte offsets validated per target ABI.

#### **T14 — Perceus Static `CowArc` Reuse Equivalence**
- **Formal Judgment:** Let $\mathcal{P}_{\text{val}}(e)$ denote pure Mutable Value Semantics (always logically cloning on mutation) and $\mathcal{P}_{\text{cow}}(e)$ denote `P4.3`–`P4.4` Perceus-style `CowArc` lowering (mutating in-place when `strong_count == 1`, cloning only when `strong_count > 1`, with reuse-token pairing). For every well-typed `L1-MemIR` program $e$:
  $$\mathcal{P}_{\text{cow}}(e) \;\simeq_{\text{ctx}}\; \mathcal{P}_{\text{val}}(e)$$
  (contextual observational equivalence: in-place reuse is completely unobservable to well-typed Gift programs, including across `W-MEM-COW-QUADRATIC` diagnostic boundaries).
- **Proof Technique:** Binary step-indexed logical relations in Iris/Rocq with an ownership-transfer ghost invariant for `strong_count == 1` unique pointers.
- **Mechanization:** Iris/Rocq (~4,100 LOC). **TCB:** Memory-lowering metatheory; mechanized forever.

#### **T15 — Guaranteed `rustc` NLL Borrow-Checker Acceptance ($\mathcal{T}_a$–$\mathcal{T}_e$)**
- **Formal Judgment:** Let $\mathcal{R} : \text{L1-MemIR} \to \text{Rust-0}$ be the deterministic lowering applying transforms $\mathcal{T}_a$ (Value-First ANF Hoisting), $\mathcal{T}_b$ (Two-Phase `DecisionTree`), $\mathcal{T}_c$ (Scoped `make_mut` + Polonius-Guard `Entry`), $\mathcal{T}_d$ (`FnMut` `&mut E` + `E-FN-ONCE-IN-LOOP`), and $\mathcal{T}_e$ (SSA non-shadowing + explicit `drop` / `&mut *`). For every `L1-MemIR` program $P$ accepted by `gift-memir`:
  $$\vdash_{\text{MVS-2A}} P \implies \vdash_{\text{Mini-Rust-NLL}} \mathcal{R}(P) \quad \text{and} \quad \mathrm{UnsafeBlocks}(\mathcal{R}(P)) = \emptyset$$
  (i.e., `rustc` standard NLL accepts $\mathcal{R}(P)$ without Polonius and with `#![forbid(unsafe_code)]`, and `rustc` never emits an unexpected borrow-checker ICE or rejection on valid Gift code).
- **Proof Technique:** Formal simulation mapping MVS-2A abstract states $\Delta_\ell$ to the standard NLL liveness/region-constraint system (a mechanized Mini-Rust-NLL calculus in Lean 4) + bounded Kani/differential corpus validation against pinned `rustc`.
- **Mechanization:** Lean 4 (~4,600 LOC) + pinned `rustc` CI oracle. **TCB:** `rustc` itself serves as an *independent second safety wall* at compile time (translation validation).

---

### 2.5 Layer 4 — Verification Kernel: Wall 2 (`gift-verifier` & `GFC1 v2`) (`T16`–`T19`)

#### **T16 — Wall 2 `GFC1 v2` Proof-Checker Soundness**
- **Formal Judgment:** Let $\mathrm{verify}_{\text{W2}} : \text{VC}_{\text{M0}} \times \text{Cert}_{\text{GFC1v2}} \to \{\text{Accept}, \text{Reject}\}$ be the Wall 2 kernel checker over the unified acyclic `Term` DAG and `GFC1 v2` opcodes (`0x01`..`0x1F`, `0xFF`). For every verification condition $\varphi \in \text{VC}_{\text{M0}}$ and arbitrary untrusted byte sequence $\pi \in \{0,1\}^*$:
  $$\mathrm{verify}_{\text{W2}}(\varphi, \pi) = \text{Accept} \implies \models_{\mathcal{L}_{\text{M0}}} \varphi$$
  Specifically, every kernel deduction step is proven sound with respect to standard mathematical integer/ADT/map semantics:
  - **P1 (RUP `0x02`):** Reverse Unit Propagation preserves satisfiability of CNF clauses.
  - **P2 (`EqChain` + 2-Rule Acyclic ADT):** Reflexivity, symmetry, transitivity, congruence, `ADT-Inj`, and `ADT-Disj` are sound without union-find aliasing.
  - **P3 (Checked `I256` Farkas):** By the $\mathbb{Z}$-Homomorphism Lemma (non-negative integer multipliers $\lambda_i \in \mathbb{N}$ checked against `I256` overflow), $\sum \lambda_i (a_i \cdot x \le b_i) \vdash 0 \le -1$ certifies unsatisfiability over $\mathbb{Z}$ (and hence over checked `i64`/`i128` intervals).
  - **Ground Axioms:** `SliceLen`, `NonNegMul`, `EuclidScale` (`0x08`), `PolyCone`/`IntervalCert`, and `BoundedMap` ground schemas are sound.
- **Proof Technique:** Direct denotational soundness proof in Lean 4: define $\llbracket \cdot \rrbracket_\rho$ for `Term` DAGs and `M0-ANF` VCs, and prove by induction on the `GFC1 v2` instruction stream that every derived clause/fact is logically entailed by the negated VC.
- **Mechanization:** Lean 4 (~5,200 LOC). **TCB:** **Crown jewel of Gift's TCB** — mechanized forever; zero dependence on Z3/cvc5.

#### **T17 — Wall 2 Non-Recursive $O(|V|+|E|)$ Kernel Termination**
- **Formal Judgment:** For any `Term` DAG $G = (V, E)$ and `GFC1 v2` certificate $\pi$ of byte length $|\pi|$, $\mathrm{verify}_{\text{W2}}$ executes with:
  1. **Zero recursion** (flat iterative state machine with explicit bounded worklist);
  2. **Strict linear-time upper bound** $T(\mathrm{verify}_{\text{W2}}) = O(|V| + |E| + |\pi|)$ (each DAG node hashed/validated once in topological order, each RUP/EqChain/Farkas step bounded by its literal/edge count in $\pi$);
  3. **Zero panics / zero integer overflows** on arbitrary adversarial byte streams (fail-closed `Reject`).
- **Proof Technique:** Explicit well-founded termination measure in Lean 4 + Kani bounded verification of parser/bounds-check panic freedom on the Wall 2 decoder specification.
- **Mechanization:** Lean 4 (~1,400 LOC) + Kani harnesses. **TCB:** Mechanized forever.

#### **T18 — Zero-Trust Wall 1 Independence & Evidence Lattice Non-Laundering**
- **Formal Judgment:**
  1. *Wall 1 Independence:* For any adversarial or buggy Wall 1 oracle $\mathcal{O}_{\text{W1}}$ (Tier 1 solver, Z3/cvc5, `Alethe -> GFC1` translator, or tampered `GFTPC001` cache), composing $\mathrm{verify}_{\text{W2}}(\varphi, \mathcal{O}_{\text{W1}}(\varphi))$ preserves **T16** with zero loss of soundness.
  2. *Evidence Lattice Monotonicity:* Under the strict lattice $\text{Proven} > \text{Dst} > \text{Trust}$, any composite claim $C$ derived from premises $\{P_i\}$ has evidence level $\mathrm{ev}(C) \le \min_i \mathrm{ev}(P_i)$; attempting to assert $\text{Proven}$ from a $\text{Dst}$ or $\text{Trust}$ premise is statically rejected (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`).
- **Proof Technique:** Trivial information-theoretic cut corollary of **T16** (universal quantification over $\pi \in \{0,1\}^*$) + algebraic lattice preservation proof in Lean 4.
- **Mechanization:** Lean 4 (~1,100 LOC). **TCB:** Mechanized forever.

#### **T19 — Modular Assume-Guarantee Non-Circularity & Anti-Tautology Witness Soundness**
- **Formal Judgment:**
  1. *Modular AG Soundness:* Given a multi-design dependency graph $G_{\text{design}}$ verified acyclic (`E-DESIGN-CYCLE`), if each design $D$ satisfies its `spec` guarantees assuming the `spec` guarantees of its strict dependencies $D' \prec D$ (each independently Wall-2-checked), then the composed system satisfies all guarantees simultaneously with zero circularity.
  2. *Anti-Tautology Witness Soundness:* If Wall 2 accepts `AntiTautologyWitness(spec, w_sat, w_unsat)` (evaluated with checked `core_m0` arithmetic parity against the canonical `PredAst` hash), then $\exists \sigma_1.\; \sigma_1 \models \mathrm{spec}$ and $\exists \sigma_2.\; \sigma_2 \models \neg\mathrm{spec}$ (proving `spec` is neither vacuously `false` nor trivially `true`).
- **Proof Technique:** Well-founded induction on topological rank $\mathrm{rank}(D)$ in Lean 4 + direct witness evaluator soundness proof.
- **Mechanization:** Lean 4 (~1,800 LOC). **TCB:** Mechanized forever (witnesses checked per-compile by Wall 2).

---

### 2.6 Layer 5 — Concurrency, Durability & Distributed Persistence (`T20`–`T24`)

#### **T20 — Structured Concurrency Zero-Orphan-Task & Timed Affine MPST Deadlock-Freedom**
- **Formal Judgment:**
  1. *Zero-Orphan-Task:* For every structured concurrency scope (`parallel`, `race`, `scope`) entered at state $\sigma_0$ and exited at state $\sigma_1$ (via `Ok`, `Fail`, `Cancel`, or `Halt`), the set of live child tasks spawned inside the scope is strictly empty at $\sigma_1$.
  2. *Timed Affine MPST:* For every session-typed protocol $G$ with mandatory finite timeout `after(d)` on every receive/interaction and synchronous `Chan::drop` emitting `CancelSignal`, well-typed participants satisfy:
     - **Session Fidelity:** Every emitted message conforms to the projected local type $G \upharpoonright p$.
     - **Communication Safety:** No mismatched message tag or payload type is ever received.
     - **Timed Deadlock-Freedom:** Every active session either makes progress or deterministically transitions to its `after(d)` / `CancelSignal` LIFO Saga unwind handler within finite virtual time.
- **Proof Technique:** Iris/Rocq concurrent separation logic with affine session-type ghost channels + timed progress measure over virtual clocks.
- **Mechanization:** Iris/Rocq (~5,800 LOC). **TCB:** Concurrency metatheory; mechanized forever.

#### **T21 — `PersistedCps` Crash-Recovery Weak Bisimulation (Including `parallel`/`race`/`compensate` `GSP2` Branch Ledger)**
- **Formal Judgment:** Let $\mathcal{S}_{\text{dir}}$ be the direct-style Zone B operational semantics and $\mathcal{S}_{\text{cps}}$ be the lowered flat `loop { match __bb }` trampoline backed by the `GSP2` durable state log and **Branch Ledger** (tracking branch states `Pending | Running | CommittedOk | Failed | Cancelled | Compensated` for `parallel`, `race`, and `compensate` — Lock A6b, Doc 70). For every well-typed durable workflow $W$ and every finite crash-restart adversary $\mathcal{A}_{\text{crash}}$ injecting crashes at arbitrary yield/commit boundaries:
  1. *Frame Minimality & Soundness:* $\mathrm{frame\_locals}(p) = \mathrm{live\_in}^*[b_{\text{res}}] \setminus \{r\}$ is both sound (no live local lost across suspension) and CFG-minimal.
  2. *Weak Bisimulation:* $\mathcal{S}_{\text{cps}}(W, \mathcal{A}_{\text{crash}}) \;\approx\; \mathcal{S}_{\text{dir}}(W)$ up to silent recovery/replay steps ($\tau$-transitions).
  3. *Typestate & Saga Safety:* All `Design<S>` references live across a yield decay to `StaleView<D<S>>` (`TS-CPS-1..3`), and any `Fail`/`Cancel` branch atomically drives `CommittedOk -> Compensated` tombstones in strict reverse-LIFO order without double-compensation.
- **Proof Technique:** Weak bisimulation ($\approx$) in Iris/Rocq over crash-recovery LTS + TLA+ / `SimRuntime` exhaustive yield-point crash-injection DST parity.
- **Mechanization:** Iris/Rocq (~6,400 LOC) + DST yield-point crash fuzzer. **TCB:** Core bisimulation mechanized forever; Postgres SQL wire execution empirically/DST-bounded.

#### **T22 — Axiom A2 Cross-Epoch Migration Safety**
- **Formal Judgment:** Let $W_{v_1}$ and $W_{v_2}$ be two consecutive workflow epochs with span-free SCC-stratified `BLAKE3` hashes $H(W_{v_1}), H(W_{v_2})$ and compatibility classification $c \in \{\text{Identical} < \text{TierI\_AutoUpcast} < \text{TierII\_Lens} < \text{TierIII\_DrainCutover}\}$. For every in-flight `GSP2` checkpoint $\kappa$ persisted under epoch $v_1$:
  1. *No Silent Corruption:* Resuming $\kappa$ under $v_2$ without a matching tier witness is fail-closed rejected (`E-CPS-SCHEMA-DRIFT`); `#N` / `#N: _` field tombstones (`GIFT:FIELD:V2`) prevent field-ID reuse collisions.
  2. *Tier I/II Preservation:* Under `TierI_AutoUpcast` or a Wall-2-verified `TierII_Lens` ($\mathcal{L} : S_{v_1} \to S_{v_2}$), $\kappa \models I_{v_1} \implies \mathcal{L}(\kappa) \models I_{v_2}$ and every pending Saga compensation remains executable.
  3. *Tier III Bounded Drain:* Under `TierIII_DrainCutover`, all $v_1$ instances terminate or drain within finite bounded time while new instances start on $v_2$ without split-brain double execution.
- **Proof Technique:** Stratified hash-equality induction + invariant transport proof in Lean 4; rolling-upgrade protocol safety in TLA+.
- **Mechanization:** Lean 4 (~3,900 LOC) + per-compile `schema.lock` & `TierII_Lens` Wall 2 verification.

#### **T23 — E2 Outbox Linearizable Exactly-Once Effective State Transition & 3-Tier External Delivery**
- **Formal Judgment:** Under the atomic `Db.Tx` CAS protocol coupling `core_m0::step()` with `outbox_insert` and `DISPATCHING(epoch, fence_token)` fencing:
  1. *Local Linearizability:* Every accepted command produces **at most one** (and under eventual liveness, **exactly one**) effective state transition in the durable store, linearizable at the `Db.Tx` commit point.
  2. *3-Tier External Delivery:*
     - `IdempotentE2` & `ReconcilableE2` (query-before-retry): **Effectively-once** external side-effect realization.
     - `OpaqueNonIdempotentE2`: **At-most-once** automatic dispatch; any ambiguous in-flight timeout deterministically halts into `AMBIGUOUS_HALT` for reconciliation rather than silently retrying (honoring the Two Generals impossibility).
- **Proof Technique:** Linearizability refinement proof in Iris/Rocq (with `epoch`/`fence_token` monotonic ghost counters) + `SimRuntime` network-partition/crash DST.
- **Mechanization:** Iris/Rocq (~4,200 LOC) + DST. **TCB:** Protocol mechanized forever; external third-party API idempotency is an empirical external-oracle boundary (Section 4.3).

#### **T24 — CALM Monotonicity & Coordination-Free Confluence**
- **Formal Judgment:**
  1. *Monotone Confluence:* Every `std.stream` / CRDT operator $f$ whose state space $(S, \sqcup, \bot)$ forms a verified join-semilattice (Associative, Commutative, Idempotent) and satisfies $x \sqsubseteq y \implies f(x) \sqsubseteq f(y)$ converges to the identical final state under arbitrary network reordering, duplication, and delay with **zero coordination**.
  2. *Non-Monotone Barrier Enforcement:* Any non-monotone query or aggregation entering Zone A (`core_m0`) is statically rejected unless preceded by an explicit `stream.seal(Quorum)` CP barrier (honoring CAP).
- **Proof Technique:** Algebraic lattice confluence theorem in Lean 4 (formalizing Hellerstein's CALM theorem for Gift's `std.stream` combinators).
- **Mechanization:** Lean 4 (~1,600 LOC). **TCB:** Mechanized forever.

---

### 2.7 Layer 6 — Security, Information Flow & Exact Arithmetic (`T25`–`T28`)

#### **T25 — Mode 3 TINI (Termination-Insensitive Non-Interference) for `Secret<T>` & `TenantCap<'t>`**
- **Formal Judgment:** Over the dual security product lattice $\mathcal{C} \times \mathcal{I}$ ($\ell_1 \le_{\text{flow}} \ell_2 \iff c_1 \sqsubseteq_C c_2 \land \iota_2 \sqsubseteq_I \iota_1$), let $\sigma_1 \approx_{\text{Low}, t} \sigma_2$ denote two execution states that agree on all public values and all data belonging to tenant $t$, while differing arbitrarily in `Secret<T>` payloads or data belonging to any other tenant $t' \neq t$. For any well-typed program $e$ containing no `@declassify` / audited policy release:
  $$\sigma_1 \approx_{\text{Low}, t} \sigma_2 \;\land\; \langle \sigma_1, e \rangle \Downarrow \langle \sigma_1', v_1 \rangle \;\land\; \langle \sigma_2, e \rangle \Downarrow \langle \sigma_2', v_2 \rangle \implies \sigma_1' \approx_{\text{Low}, t} \sigma_2' \;\land\; v_1 \approx_{\text{Low}, t} v_2$$
  This enforces: `Secret<T>` (`!Display`, `!Codec`, `!Persist`, `!Observe`, redacted `Debug`, zeroize-on-drop, `std.reflect` layout firewall), `CpsTenantHeader` MAC verification on resume, mandatory Postgres RLS predicate injection, and pre-RRF Tantivy tenant filtering.
- **Proof Technique:** Binary step-indexed logical relations in Iris/Rocq modeling low-equivalence across heap, effects, `PersistedCps` checkpoints, and `RelPlan` queries.
- **Mechanization:** Iris/Rocq (~5,400 LOC). **TCB:** Security metatheory; mechanized forever (note: microarchitectural/timing side channels outside `std.crypto.ct` remain in the hardware empirical boundary).

#### **T26 — Taint Integrity & Zone C FFI Panic Firewall Soundness**
- **Formal Judgment:**
  1. *Taint Integrity:* Every value originating from external IO, `extern "c"`, or `host_rust` carries integrity label $\iota = \text{Untrusted}$ (`Untrusted<T>`). No execution trace delivers an `Untrusted` value to a Zone A/B trusted sink without traversing a `TaintGate` (`SyntaxValidated -> PolicyVerified`) witness.
  2. *FFI Panic Firewall (Lock A16):* Every `extern "c"` / `host_rust` call boundary enforces `FfiSafe` layout legality and catches all foreign panics/errnos at the Zone C shim, mapping them deterministically into Gift's 4-way Outcome Lattice (`Ok | Fail | Cancel | Halt`) so foreign unwinds never corrupt MVS-2A drop invariants.
- **Proof Technique:** Dual-lattice integrity preservation in Lean 4 + boundary wrapper soundness proof.
- **Mechanization:** Lean 4 (~2,100 LOC). **TCB:** Mechanized forever for Gift-side wrapper; foreign C/Rust internals remain untrusted Zone C empirical boundary.

#### **T27 — `Decimal<S>` & `Money<C>` Single-Rounding Exactness, Checked Overflow & Conservation**
- **Formal Judgment:** Let `Decimal<S>` represent exact rational values $m \cdot 10^{-S}$ with $m \in [-2^{127}, 2^{127}-1]$ and $0 \le S \le 18$.
  1. *Single-Rounding Exactness:* `mul_quantize` and `div_quantize` compute the exact unrounded rational product/quotient via `I256` intermediates and perform **at most one rounding** (`Trunc`, `Floor`, `Ceil`, or `HalfEven`) to target scale $S'$ (zero double-rounding error).
  2. *Checked Overflow Parity:* Every integer (`I8..I128`, `U8..U128`) and `Decimal<S>` arithmetic op in Zones A/B/C checks bounds identically to the `M0-ANF` SMT arithmetic model (zero silent wraparound).
  3. *`Money<C>` Dimensional & Conservation Soundness:* Cross-currency arithmetic without a verified `FxQuote`/`FxLeg` (`0x08 EuclidScale`) is ill-typed; splitting $A$ across $n$ accounts yields exact residual $\rho$ bounded by $0 \le \rho \le n-1$ (`Floor`/`Trunc`) or $|\rho| \le \lfloor n/2 \rfloor$ (`HalfEven`), discharged with zero penny loss via `@residual_account` or deterministic Hamilton largest-remainder.
- **Proof Technique:** Exact algebraic proofs over $\mathbb{Z}$ and $\mathbb{Q}$ in Lean 4 + Kani/Bitwuzla bit-exact equivalence checks on `I256` limb arithmetic (`[u64; 4]`).
- **Mechanization:** Lean 4 (~3,200 LOC) + Kani/SMT. **TCB:** Mechanized forever.

#### **T28 — `TotalF64` / `TotalF32` Total Order Axioms & `Eq`/`Ord`/`Hash` Constitution**
- **Formal Judgment:** Raw IEEE-754 `F32`/`F64` are quarantined from `Eq`/`Ord`/`Hash` (Lock A10, Doc 74). For `TotalF64` (and `TotalF32`) defined via IEEE 754-2019 `totalOrder` with quiet-NaN canonicalization (`0x7ff8_0000_0000_0000`):
  1. *Reflexivity:* $\forall x.\; x \le x$.
  2. *Antisymmetry:* $\forall x, y.\; x \le y \land y \le x \implies x = y$.
  3. *Transitivity:* $\forall x, y, z.\; x \le y \land y \le z \implies x \le z$.
  4. *Totality:* $\forall x, y.\; x \le y \lor y \le x$.
  5. *Hash-Eq Consistency:* $\forall x, y.\; x = y \implies \mathrm{hash}(x) = \mathrm{hash}(y)$ (including `-0.0` vs `+0.0` distinctness under `totalOrder` or canonicalized equality matching `cmp == Equal`).
- **Proof Technique:** Exhaustive bit-vector algebraic proof over 64-bit IEEE-754 sign/exponent/mantissa fields in Lean 4 (`bv_decide` / Bitwuzla SMT discharge).
- **Mechanization:** Lean 4 + Bitwuzla (~1,500 LOC). **TCB:** Mechanized forever.

---

### 2.8 Layer 7 — Compiler Passes, Incremental Soundness & Determinism (`T29`–`T32`)

#### **T29 — `CirBody -> gift-vm` (`GFVM1`) Semantic Equivalence & Air-Gapped Fuel Soundness**
- **Formal Judgment:** Let $\mathcal{C}_{\text{vm}} : \text{CirBody} \to \text{GFVM1}$ be the bytecode compiler for `gift-vm` (serving Role 1 dev/test, Role 2 `std.plugin`, Role 3 Path-C DDC oracle, Role 4 air-gapped `P3.75 const`). For every well-typed `CirBody` function $f$ and input $v$:
  1. *Semantic Equivalence:* If $\mathcal{C}_{\text{vm}}(f)$ terminates within fuel budget $F$ producing $v'$, then $\llbracket f(v) \rrbracket_{\text{CirBody}} = v'$ with **bit-exact** `GFCBOR1` encoding parity.
  2. *Air-Gapped Fuel Termination:* Every `GFVM1` instruction decrements fuel strictly by $\ge 1$; Role 4 `P3.75 const` and `std.plugin` (`GFPLG1`) cannot access IO/FS/network and terminate in $\le F$ steps (bounded statically by `WCF_upper` where applicable).
- **Proof Technique:** Lockstep forward simulation (CompCert-style) between `CirBody` small-step semantics and the `GFVM1` register machine in Lean 4 + per-compile differential oracle (`gift test --diff-backends`).
- **Mechanization:** Lean 4 (~4,400 LOC) + per-compile differential testing. **TCB:** Core compiler pass mechanized forever.

#### **T30 — `L1-MemIR -> Rust-0` Trace Preservation & Evaluation-Order Fidelity**
- **Formal Judgment:** Let $\mathcal{C}_{\text{rs}} : \text{L1-MemIR} \to \text{Rust-0}$ be the `gift-codegen-rust` emitter (`P7`). For every well-typed `L1-MemIR` program $P$:
  1. *Observable Trace Preservation:* Every execution trace $\pi$ of $\mathcal{C}_{\text{rs}}(P)$ in the Mini-Rust operational semantics is a valid trace of $P$ in `L1-MemIR`, preserving:
     - **Strict left-to-right source evaluation order** (including named arguments and `|>` pipelines, Lock A9, Doc 73);
     - **Reverse-LIFO destruction** (`on_err`/`defer`);
     - **Bit-exact `BLAKE3(GFCBOR1(StepDecision, State'))` parity** with `gift-vm` (`T29`).
  2. *Reproducible Emission:* $\mathcal{C}_{\text{rs}}$ is a pure deterministic function of `L1-MemIR` (zero timestamps, zero `HashMap` iteration order nondeterminism).
- **Proof Technique:** CompCert-style forward simulation in Lean 4 over a formal Mini-Rust-0 subset + automated Path-A (`rustc`/LLVM) vs Path-B (`rustc`/Cranelift) vs Path-C (`gift-vm`) DDC differential translation validation.
- **Mechanization:** Lean 4 (~5,600 LOC) + DDC differential oracle. **TCB:** Codegen pass mechanized; downstream `rustc`/LLVM mitigated via DDC (Section 4.3).

#### **T31 — DST (`SimRuntime`) Cross-Architecture Bit-Exact Determinism & BMC Bridge Fidelity**
- **Formal Judgment:**
  1. *Cross-Architecture Bit-Exact Determinism:* Given fixed `(program, seed, fault_plan)`, the single-threaded `SimRuntime` scheduler (`ChaCha8Rng` + `BTreeMap` + total-order key `(virtual_time, priority, node_id, seq_no)` + RFC 8949 `GFCBOR1` + `BLAKE3` `CausalHash`) is a **pure mathematical function**:
     $$\forall \text{arch}_1, \text{arch}_2 \in \{\text{x86\_64}, \text{aarch64}\}.\;\; \mathrm{CausalHash}(\mathrm{run}_{\text{arch}_1}(P, s, F)) = \mathrm{CausalHash}(\mathrm{run}_{\text{arch}_2}(P, s, F))$$
  2. *`ddmin_dst` 1-Minimality:* The shrunk counterexample fault plan $F^*$ reproduces the exact failing predicate and has no strict 1-element subset that also fails, while preserving causal-cone validity.
  3. *DST-to-SMT BMC Bridge Soundness:* For any counterexample trace $\pi$, the extracted bounded model-checking formula $\Psi_{\text{BMC}}(\pi)$ is satisfied by $\pi$; if Wall 2 certifies $\neg \Psi_{\text{BMC}}$ as `unsat` after a fix, then no trace sharing that control-flow skeleton can violate the property.
- **Proof Technique:** Determinism proof of the abstract transition system + `ddmin` fixpoint theorem + BMC translation soundness in Lean 4, backed by cross-architecture CI replay.
- **Mechanization:** Lean 4 (~2,900 LOC) + cross-arch CI. **TCB:** Scheduler model mechanized forever; host OS/CPU verified empirically via cross-arch `CausalHash` equality.

#### **T32 — Salsa 2022 Incremental Compilation From-Scratch Equivalence & Sound Early-Cutoff**
- **Formal Judgment:** Let $\mathcal{Q}_{\text{inc}}(S, \Delta S)$ be the incremental Salsa 2022 query database (`gift-lsp` / `gift check`) after edit sequence $\Delta S$ and $\mathcal{Q}_{\text{fresh}}(S')$ be a clean from-scratch compilation of the resulting workspace state $S'$.
  1. *From-Scratch Equivalence:* For every query $q$ (diagnostics, inferred types, `GFI1 v2` interface, `L1-MemIR`, Wall 2 verdict):
     $$\mathcal{Q}_{\text{inc}}(S, \Delta S)(q) = \mathcal{Q}_{\text{fresh}}(S')(q)$$
  2. *Sound Early-Cutoff:* If an edit modifies only a function body without changing the 4-hash span-erased `module_interface_summary` firewall, then no downstream module query is invalidated or re-executed, yet From-Scratch Equivalence still holds.
  3. *Stale-Worker Immunity:* Generation-gated `SmtWorkerPool` responses with `gen < current_gen` are discarded and cannot corrupt cache state.
- **Proof Technique:** Induction on memoized dependency DAG revisions with hash-firewall congruence in Lean 4 (assuming collision resistance of `BLAKE3`).
- **Mechanization:** Lean 4 (~2,700 LOC). **TCB:** Incremental engine metatheory; mechanized forever (modulo `BLAKE3` collision resistance).

---

## 3. Concrete Mechanization Blueprint (Lean 4 + Iris/Rocq + Kani/SMT)

### 3.1 Why a 3-Engine Mechanization Stack (Zero One-Size-Fits-All Dogma)

No single prover is optimal across all 7 layers. Gift v1.0 partitions mechanization across **three complementary formal engines**, matching each theorem to the tool with the highest proof-engineering leverage:

| Engine | Assigned Theorems | Why This Engine Is Strictly Optimal | Proof Style |
| :--- | :--- | :--- | :--- |
| **Lean 4** *(Mathlib4 + `bv_decide`)* | `T1`–`T6`, `T8`, `T10`, `T13`, `T15`–`T19`, `T22`, `T24`, `T26`–`T32` (22 theorems, ~57.2k LOC) | Fast kernel, computable `decide` for LL(2) tables, first-class algebraic/lattice/arithmetic libraries (`I256`, `TotalF64` via `bv_decide`), clean CompCert-style forward simulations, and direct extraction of executable reference specifications (`gift-verifier` Wall 2 reference semantics). | Syntactic Wright-Felleisen, denotational soundness, forward simulations, decidable bit-vector/algebraic proofs |
| **Iris / Rocq (Coq)** *(Higher-Order Concurrent Separation Logic)* | `T7`, `T9`, `T11`, `T12`, `T14`, `T20`, `T21`, `T23`, `T25` (9 theorems + `T9` shared, ~43.8k LOC) | Unrivaled for **step-indexed binary logical relations** (Mode 3 TINI `T25`, capability parametricity `T7`, Perceus `CowArc` contextual refinement `T14`), **fractional-permission separation logic** (MVS-2A `T11`–`T12`), **session-type ghost state** (`T20`), and **crash-recovery weak bisimulation / linearizability** (`T21`, `T23`). | Step-indexed logical relations, ghost-state invariants, weak bisimulation, history linearizability |
| **Kani / SMT (Bitwuzla / cvc5)** *(Bounded & Bit-Exact Bridge)* | `T13`, `T15`, `T17`, `T27`, `T28` (support harnesses, ~3.4k LOC) | Bridges the gap between abstract mathematical models in Lean 4 / Iris and concrete low-level bit-width / slice-bounds / `I256` limb-arithmetic / Wall 2 decoder panic-freedom obligations without manual bit-level proof tedium. | Bounded model checking (CBMC/Kani), SMT bit-vector & `QF_LIA` discharge |

### 3.2 Mechanization Repository Architecture (Pure Design Topology)

```text
gift-formal/                          # Standalone Mechanization Monorepo (Zero Production Runtime Coupling)
├── lean4/                            # Lean 4 (lakefile + pinned Mathlib4)
│   ├── GiftSyntax/                   # T1 (LL2Table), T2 (Unambiguity), T3 (TriviaMap + Fmt)
│   ├── GiftCore/                     # T4 (Progress), T5 (Preservation), T6 (Effects/Zones),
│   │                                 # T8 (ACI Errors), T10 (Maranget + Never + HM)
│   ├── GiftWall2/                    # T16 (GFC1 v2 Soundness), T17 (O(|V|+|E|) Term),
│   │                                 # T18 (Wall 1 Cut + Evidence), T19 (Modular AG + AntiTaut)
│   ├── GiftArith/                    # T27 (Decimal/I256/Conservation), T28 (TotalF64/Ord/Hash)
│   ├── GiftDistributed/              # T22 (Axiom A2 Hash Lattice), T24 (CALM Confluence),
│   │                                 # T26 (Taint Integrity)
│   ├── GiftCompiler/                 # T13 (StackBound), T15 (Mini-Rust-NLL), T29 (CirBody->GFVM1),
│   │                                 # T30 (L1-MemIR->Rust0), T31 (DST/BMC), T32 (Salsa2022)
│   └── Audit/ZeroSorryCheck.lean     # CI gate: #print axioms on every T1..T32 (zero sorry, zero custom axioms)
├── iris-rocq/                        # Rocq (Coq) + Iris + Perennial-style Crash Logic
│   ├── CoreRel/                      # T7 (Capability Parametricity), T9 (Semantic Variance & Skolem)
│   ├── Mvs2a/                        # T11 (Aliasing XOR Mutability), T12 (Linearity/LIFO),
│   │                                 # T14 (Perceus CowArc Contextual Refinement)
│   ├── ConcDurable/                  # T20 (Structured Conc + Timed MPST),
│   │                                 # T21 (PersistedCps + GSP2 Crash Bisimulation),
│   │                                 # T23 (E2 Outbox Linearizability)
│   └── Security/                     # T25 (Mode 3 Dual-Lattice TINI)
└── kani-smt/                         # Bit-Exact & Panic-Freedom Bridge Harnesses
    ├── wall2_decoder_bounds/         # T17 panic/overflow freedom on arbitrary GFC1 v2 byte slices
    ├── i256_decimal_limbs/           # T27 [u64; 4] limb ops == mathematical I256 spec
    └── total_f64_bv/                 # T28 Bitwuzla discharge for IEEE 754-2019 totalOrder
```

### 3.3 Phased Mechanization Execution Roadmap & Effort Budget

| Phase | Target Theorems | Focus & Milestone Gate | Est. LOC | Est. Effort |
| :--- | :--- | :--- | :---: | :---: |
| **Phase M0 (TCB Kernel First)** | `T16`, `T17`, `T18`, `T19`, `T27`, `T28` | Mechanize Wall 2 `GFC1 v2` soundness & `Decimal`/`I256`/`TotalF64` arithmetic first — immediately locking the smallest, highest-leverage TCB in the entire system. | ~14,200 | 4–6 PM |
| **Phase M1 (Core Language Soundness)** | `T1`–`T6`, `T8`, `T10`, `T26` | Complete Lean 4 syntactic metatheory for Grammar (`T1`–`T3`) and Core $\lambda_{\text{Gift}}$ v2 (`T4`–`T6`, `T8`, `T10`, `T26`). | ~20,800 | 6–9 PM |
| **Phase M2 (Iris Ownership, Capabilities & IFC)** | `T7`, `T9`, `T11`, `T12`, `T14`, `T25` | Step-indexed Iris/Rocq models for MVS-2A memory safety, Perceus `CowArc` reuse, Rank-2 capabilities, variance/Skolem, and Mode 3 TINI. | ~26,400 | 9–12 PM |
| **Phase M3 (Distributed & Durable Bisimulation)** | `T20`, `T21`, `T22`, `T23`, `T24` | Structured concurrency, Timed Affine MPST, `PersistedCps` + `GSP2` Branch Ledger crash bisimulation, Axiom A2 migration, E2 Outbox, and CALM. | ~21,900 | 8–11 PM |
| **Phase M4 (End-to-End Compiler & Tooling)** | `T13`, `T15`, `T29`, `T30`, `T31`, `T32` | `CirBody -> GFVM1`, `L1-MemIR -> Rust-0` + NLL acceptance, Zone A `StackBound`, DST/BMC fidelity, and Salsa 2022 incremental equivalence. | ~21,100 | 7–10 PM |
| **TOTAL** | **`T1`–`T32` (All 32)** | **Zero `sorry`, zero `Admitted`, zero unverified axioms in CI** | **~104,400** | **34–48 PM** |

### 3.4 Proof Hygiene & Anti-Drift CI Governance
1. **Zero-`sorry` / Zero-`Admitted` Gate:** Every PR touching `gift-formal/` runs `Audit/ZeroSorryCheck.lean` (`#print axioms`) and `rocqchk` (independent Rocq kernel checker) ensuring only standard foundations (`propext`, `Classical.choice`, `Quot.sound` in Lean 4; standard Iris axioms in Rocq).
2. **Specification-to-Mechanization Fingerprint Lock:** Every frozen wire/IR grammar (`APPENDIX_A_FROZEN_EBNF.ebnf`, `GFC1 v2` opcode table, `M0-ANF` 5-shape schema) embeds a `BLAKE3` schema digest checked against the Lean 4 / Rocq inductive definitions so the mechanized model can never silently drift from the v1.0 specification.

---

## 4. The Tripartite Trust & Verification Boundary

To uphold **Constitution Law 11 (Honest 5 Fundamental Impossibilities)** and **Law 12 (Minimal Wall 2 TCB)**, Gift v1.0 explicitly partitions every property into one of three non-overlapping assurance tiers:

### 4.1 Tier M — Mechanized Forever (Proved Once for ALL Programs)
These properties hold universally for every well-typed / Wall-2-accepted Gift v1.0 program and are **never re-proved per user compile**:
- **Syntax & Formatting:** `T1` (LL(2) determinism), `T2` (unambiguity), `T3` (lossless `TriviaMap` + `fmt` round-trip).
- **Core Semantics & Types:** `T4` (Progress), `T5` (Preservation), `T6` (Effect containment & Zone A isolation), `T7` (Capability non-forgery), `T8` (ACI error subsumption), `T9` (Variance & Skolem soundness), `T10` (Exhaustiveness, `Never`, principal HM).
- **Memory & Ownership:** `T11` (Aliasing XOR Mutability / DRF), `T12` (No use-after-move / LIFO drops), `T14` (Perceus `CowArc` equivalence).
- **Wall 2 Kernel:** `T16` (`GFC1 v2` proof-checker soundness), `T17` ($O(|V|+|E|)$ non-recursive termination), `T18` (Wall 1 independence & Evidence Lattice non-laundering).
- **Concurrency, Security & Arithmetic Metatheory:** `T20` (Structured concurrency & Timed MPST), `T24` (CALM confluence), `T25` (Mode 3 TINI), `T27` (`Decimal`/`Money` single-rounding & conservation), `T28` (`TotalF64` total order), `T32` (Salsa 2022 incremental equivalence).

### 4.2 Tier TV — Translation-Validated Per-Compile (Checked Automatically on Every Build)
These properties depend on the specific user program, untrusted Wall 1 solvers, or target compiler; Gift **never trusts the producer** and instead validates every concrete output per build:
- **Wall 1 → Wall 2 Proof Certificates (`T16`, `T18`, `T19`):** Tier 1 (`~1,450 LOC` solver), Tier 2/3 (Z3/cvc5 + `Alethe -> GFC1 v2`), `AntiTautologyWitness`, and `TierII_Lens` proofs are **completely untrusted**. Wall 2 (`gift-verifier`, depending only on `{syn, sha2}`) re-checks every `GFC1 v2` certificate from scratch (and verifies `GFTPC001` cache digests).
- **MVS-2A → `rustc` NLL Borrow Checking (`T15`):** Even though `T15` guarantees `L1-MemIR` lowers to NLL-valid `Rust-0`, `rustc` itself acts as an independent per-compile translation validator enforcing `#![forbid(unsafe_code)]` and borrow safety.
- **Zone A Concrete Stack Bounds (`T13`):** Static call-graph frame sums are validated per target architecture/ABI on every Zone A build.
- **Cross-Backend Differential Parity (`T29`, `T30`):** `gift test --diff-backends` executes Path A (`Rust-0`/LLVM), Path B (`Rust-0`/Cranelift), and Path C (`gift-vm` `GFVM1`) on identical inputs and asserts bit-exact `BLAKE3(GFCBOR1(StepDecision, State'))` equality — catching compiler miscompilations in `rustc`/LLVM (DDC mitigation for *Trusting Trust*).
- **Schema & SemVer Contracts (`T22`, Lock A15):** `gift check --semver` and `schema.lock` validate `GFI1 v2` Liskov compatibility and `GIFT:FIELD:V2` `#N` tombstones on every build.

### 4.3 Tier E — Empirical / DST-Bounded (Outside Pure Software Proof — Explicitly Mitigated)
In accordance with the **Honest Boundary Manifesto (Law 11)**, these physical, environmental, and third-party layers **cannot** be proved purely in Lean 4 or Iris; Gift bounds their blast radius with explicit engineering controls:

| Empirical Boundary | Fundamental Impossibility | Gift v1.0 Engineering Mitigation | Residual Risk Ledger |
| :--- | :--- | :--- | :--- |
| **Hardware & Silicon** (CPU errata, DRAM bit-flips, Rowhammer, Spectre/Meltdown) | Software proofs cannot verify physical gates or microarchitectural speculation | `GFCBOR1` canonical checksums, `BLAKE3` `CausalHash`, `std.crypto.ct` constant-time primitives, HSM/enclave delegation via sealed `SecretSink` | Requires ECC RAM, patched microcode, and hardware attestation |
| **OS Kernel & Storage** (Linux/macOS syscall bugs, `fsync` lies, filesystem corruption) | OS kernels (~30M LOC C) are outside Gift's TCB | Cross-architecture `SimRuntime` DST (`T31`) + `GFTREC01` flight-recorder replay (`gift replay`) + crash-fault injection on `GSP2` | Silent kernel or disk-controller corruption without end-to-end checksums |
| **Bootstrap Toolchain (`rustc` / LLVM)** | Ken Thompson's *Trusting Trust* | Diverse Double-Compiling (DDC): Path A (`rustc`/LLVM) vs Path B (`rustc`/Cranelift) vs Path C (`gift-vm` `GFVM1`) + reproducible builds (`gift build --verify-repro`) | Simultaneous colluding backdoor across all 3 independent backends |
| **Database Engine (Postgres MVCC / RLS / Locks)** | Postgres (~1.5M LOC C) is an external runtime | Mandatory RLS predicate generation in `RelPlan`, `GSP2` atomic CAS + `DISPATCHING(epoch, fence_token)` fencing (`T21`, `T23`), DST simulation + integration suites | Postgres engine bugs in MVCC isolation or RLS planner |
| **External Third-Party Oracles & Networks** (Stripe/bank APIs, CAP/FLP/Two Generals) | Cannot prove semantics of remote servers or achieve consensus under unbounded async partitions | 3-tier E2 Outbox (`IdempotentE2`, `ReconcilableE2`, `OpaqueNonIdempotentE2 -> AMBIGUOUS_HALT`), Seam S1–S3 `Untrusted<T>`, periodic `@conservation` reconciliation Sagas | Physical-world divergence until reconciliation window; availability loss under CP partition |
| **Human Specification Intent** | Formal proof checks `code |= spec`, never `spec |= human_intent` | Wall 2 `AntiTautologyWitness` (`T19`), `MARCO` MUS minimal cores, `spec example`/`property`/`simulate` (`T31`), `gift verify --mutate-spec` | Shared domain modeling error in both spec and human tests |

---

## 5. Adversarial Attack Matrix & Theorem Traceability

| Adversarial Failure Mode / Attack Vector | Blocked By | Mechanism |
| :--- | :---: | :--- |
| Ambiguous `<T>` vs `<` comparison or comment-stripping fmt bug | `T1`, `T2`, `T3` | Disjoint LL(2) `FOLLOW_TYPE_ARGS` + lossless `TriviaMap` bijection |
| Forging a `TenantCap<'t>` or leaking tenant A data into tenant B cache/search | `T7`, `T25` | Rank-2 `'t` parametricity + Mode 3 TINI + RLS/pre-RRF tenant filter |
| Unsound error widening through mutable `var` reference | `T8`, `T9` | Invariant `var` typing + Zero-Bivariance Law |
| Escaping existential `Design<*>` state into outer scope | `T9` | Rigid Skolem non-escape (`E-TYP-SKOLEM-ESCAPE`) |
| Use-after-move, data race, or `CowArc` aliasing corruption | `T11`, `T12`, `T14` | MVS-2A separation invariants + Perceus contextual equivalence |
| Stack overflow or accidental heap allocation in Zone A `core_m0` | `T6`, `T13` | Zone A purity + static acyclic call-graph `StackBound` |
| Buggy Z3/cvc5 or tampered `GFTPC001` cache sneaking invalid proof | `T16`, `T17`, `T18` | Wall 2 zero-trust re-check in $O(|V|+|E|)$ + fail-closed `Reject` |
| Vacuous `spec` (`false => anything`) or circular multi-design proofs | `T19` | `AntiTautologyWitness` + acyclic $G_{\text{design}}$ rank induction |
| Crash mid-`parallel`/`race` causing orphan tasks or double Saga compensation | `T20`, `T21` | Zero-orphan structured scope + `GSP2` Branch Ledger weak bisimulation |
| Rolling deploy resuming old checkpoint with mismatched frame schema | `T22` | Axiom A2 `BLAKE3` `schema_hash` + `#N` tombstones + 4-tier lattice |
| Network timeout causing duplicate external payment charge | `T23` | E2 Outbox `DISPATCHING` fence + `OpaqueNonIdempotentE2 -> AMBIGUOUS_HALT` |
| Penny drift, silent `i64` overflow, or `NaN` corrupting `BTreeMap` order | `T27`, `T28` | `I256` single-rounding `Decimal<S>` + checked ops + `TotalF64` |
| Non-deterministic DST replay or silent LLVM miscompilation | `T29`, `T30`, `T31` | `SimRuntime` total-order key + Path A/B/C DDC `GFCBOR1` parity |
| Stale incremental `gift-lsp` cache hiding a type/verification error | `T32` | Salsa 2022 from-scratch equivalence + 4-hash interface firewall |

---

## 6. Permanent 25-Point Supreme Audit Constitution Sign-Off

| Constitution Law | Compliance Status | Verification Anchor in Doc 83 |
| :--- | :---: | :--- |
| **Law 2 (Pure Design Only)** | **PASS** | Zero Rust implementation code; purely formal judgments, dependency DAG, and mechanization architecture. |
| **Law 4–8 (Zero-`@`, 7 Constructs, 30 Keywords, Zero-Turbofish)** | **PASS** | `T1`–`T3` lock the exact 169-production LL(2) grammar and `FOLLOW_TYPE_ARGS`. |
| **Law 11 (Honest 5 Impossibilities)** | **PASS** | Section 4.3 maps all 5 impossibilities to explicit mitigations and residual risks. |
| **Law 12–13 (Minimal Wall 2 TCB & Strict Evidence Lattice)** | **PASS** | `T16`–`T19` isolate Wall 2 from Wall 1 and enforce `Proven > Dst > Trust`. |
| **Law 14–16 (3-Zone Isolation, MVS-2A, Typestate × CPS)** | **PASS** | `T6`, `T11`–`T15`, `T21` cover Zone A, MVS-2A NLL lowering, and `StaleView<D<S>>`. |
| **Law 18–21 (Multi-Tenant IFC, Recovery/Idempotency, Money, Rolling Migration)** | **PASS** | `T22`, `T23`, `T25`, `T27` formalize every invariant end-to-end. |
| **Law 22 & 25 (Air-Gapped Comptime & Zero-Drift SSOT)** | **PASS** | `T29` locks `gift-vm` Role 4 fuel/air-gap; Section 3.4 locks `BLAKE3` spec-to-prover CI checks. |

**ADR Anchor:** Locked as **Class A — A20** (Master Theorem Catalog `T1`–`T32` & Tripartite Mechanization Blueprint) for Gift v1.0.
