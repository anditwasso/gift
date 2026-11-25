# 110. Class B Full Mechanized Verification Roadmap: Lean 4, Iris/Rocq & CakeML-Style Verified Bootstrap

> **Document ID:** `110_CLASS_B_FULL_MECHANIZED_VERIFICATION_ROADMAP_LEAN4_IRIS_CAKEML.md`  
> **Milestone:** Milestone 43 — Class B Swappable Internals (Track B8)  
> **Target Release Window:** Gift v1.5 / v2.0 (Post-v1.0 Swappable Verification & Bootstrap Frontier)  
> **Status:** Locked Architectural Design Specification (Pure Design Only — Zero Implementation Code)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Normative Upstream Anchors:**  
> - `82_CLASS_A_PL_LINEAGE_ABSORPTION_SML_COMPCERT_CAKEML_LEAN4.md` (Doc 82 — CompCert/CakeML/Lean 4 Lineage)  
> - `83_CLASS_A_COMPLETE_THEOREM_CATALOG_AND_MECHANIZATION_BLUEPRINT.md` (Doc 83 — Master Theorem Catalog `T1`–`T32`)  
> - `91_FORMAL_CORE_LAMBDA_GIFT_SMALL_STEP_SEMANTICS.md` (Doc 91 — Core $\lambda_{\text{Gift}}$ Small-Step Semantics)  
> - `92_FORMAL_CORE_LAMBDA_GIFT_TYPING_AND_EFFECT_JUDGMENTS.md` (Doc 92 — Static Typing, ACI Error & Effect Rows)  
> - `93_FORMAL_SOUNDNESS_PROOFS_PROGRESS_PRESERVATION_EFFECTS.md` (Doc 93 — Progress, Preservation & Capability Non-Forgery)  
> - `94_FORMAL_MVS2A_OWNERSHIP_STACK_BOUND_AND_PERCEUS_PROOF.md` (Doc 94 — MVS-2A, Stack Bounds, Perceus `CowArc` & NLL)  
> - `95_FORMAL_WALL2_TCB_SOUNDNESS_AND_GFC1_PROOF_KERNEL.md` (Doc 95 — Wall 2 `GFC1 v2` Kernel Soundness `W1`–`W3`)  
> - `96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md` (Doc 96 — `PersistedCps` Weak Bisimulation & Distributed Proofs)  
> - `97_FORMAL_GRAMMAR_LL2_FIRST2_FOLLOW2_AND_LEXER_ASI_PROOF.md` (Doc 97 — 169-Production LL(2) & Lossless Formatter)  
> - `99_FORMAL_COMPILER_PASS_SIMULATION_AND_SEMANTIC_PRESERVATION.md` (Doc 99 — CompCert-Style 5-Tier IR Simulation)  
> - `100_FORMAL_SECURITY_IFC_TINI_AND_CONSTANT_TIME_PROOF.md` (Doc 100 — Mode 3 IFC TINI & Constant-Time Proofs)  
> - `101_FORMAL_ARITHMETIC_DECIMAL_DIMENSIONS_AND_TOTALF64_PROOF.md` (Doc 101 — `I256` `Decimal`/`Money`, Dimensions & `TotalF64`)  
> - `102_FORMAL_QUERY_ALGEBRA_RELPLAN_AND_RLS_ISOLATION_PROOF.md` (Doc 102 — `RelPlan` Equivalence & `TenantCap` RLS)  
> - `ADR_PART13_M42_DEEPEST_CLASS_A_FORMAL_PROOFS_122_ADRS.md` (`ADR-113`–`ADR-122`)  
> **Surface & TCB Cost:** **+0 Global Keywords** (`30` frozen) · **+0 `@` Tokens** (`0` frozen) · **+0 EBNF Productions** (`169` frozen) · **+0 Wire Format Breaks** (`GFC1 v2`, `GFI1`, `GSP2`, `GFVM1` invariant) · **+0 Wall 2 Production TCB Expansion** (`{syn, sha2}` closed)

---

## 0. Executive Architecture & Class B Swappability Contract

Milestone 42 (`Docs 91–102`) locked Gift v1.0's complete **pen-and-paper mathematical bedrock**: every operational semantics rule, typing judgment, MVS-2A ownership invariant, Wall 2 `GFC1 v2` soundness induction, `PersistedCps` crash-recovery bisimulation, and 5-tier compiler simulation diagram is specified with zero ambiguity. However, human-reviewed paper proofs remain vulnerable to subtle omission bugs—such as unstated weakening side-conditions, missed corner cases in ACI error-row inversion under `var` invariance, or subtle atomic memory-ordering races in Perceus `CowArc` reuse.

This document specifies the **Class B Full Mechanized Verification Architecture** for Gift v1.5 and v2.0. It elevates `Docs 91–102` from paper proofs into **machine-checked proofs** across three complementary proof-engineering pillars—**Lean 4**, **Iris/Rocq**, and **CakeML-style Verified Compilation & Diverse Double-Compiling (DDC) Bootstrap**—governed by a zero-`sorry`, zero-`admit` continuous integration constitution.

### 0.1 Why Mechanization Is a Class B Swappable Internal

Mechanized verification alters **how Gift's soundness and compiler equivalence are certified**, never **what Gift programs mean or look like**:

1. **Zero Surface Perturbation:** All 30 global keywords, 169 LL(2) EBNF productions (`Doc 97`), and all binary wire contracts (`GFC1 v2`, `GFI1`, `GSP2`, `GFCBOR1`, `GFVM1`) remain strictly frozen from v1.0.
2. **Swappable Proof & Verification Backends:** The production Rust Wall 2 kernel (`gift-verifier`, `<= 2,200 LOC`, `{syn, sha2}`) and the Lean 4-extracted reference kernel (`gift-verifier-ref`) implement the exact same `GFC1 v2` mathematical specification (`Doc 95`). Organizations can run `gift-verifier` for low-latency CI, run `gift-verifier-ref` as a differential oracle, or switch to `gift-verifier-ref` as a high-assurance Wall 2 backend in v2.0 without modifying a single line of user Gift code.
3. **Incremental Proof-Check Deployment:** Phase M1 locks Core $\lambda_{\text{Gift}}$ and Wall 2 in v1.5; Phase M2 locks Iris/Rocq concurrency, Zone C FFI semantic typing, and `PersistedCps` crash recovery in v1.5/v2.0; Phase M3 locks CompCert/CakeML-style `L1-CIR -> GFVM1` simulation and Path C DDC verified bootstrap in v2.0.

### 0.2 Three-Phase Operational Roadmap & Paper-to-Mechanized Traceability Matrix

Doc 83 cataloged all **32 master theorems (`T1`–`T32`)** (~104.4k total proof LOC). Milestone 43 consolidates their execution into **three operational mechanization phases (M1–M3)** plus **Continuous CI Governance**:

| Phase | Target Release | Primary Proof Assistant / Method | Upstream Paper Specs | Master Theorems Covered (`Doc 83`) | Primary Concrete Artifacts |
| :--- | :---: | :--- | :--- | :--- | :--- |
| **Phase M1** | **v1.5** | **Lean 4** (kernel + `lean4checker`) | Docs 91, 92, 93, 95, 97, 101 | `T1`–`T6`, `T8`, `T10`, `T13`, `T15`, `T16`–`T18` *(plus `T19`, `T24`, `T27`, `T28`)* | `GiftCore.*`, `GiftWall2.*`, verified reference Wall 2 checker (`gift-verifier-ref`) |
| **Phase M2** | **v1.5–v2.0** | **Iris / Rocq** (Perennial Crash-Iris) | Docs 93, 94, 96, 100, 102 | `T7`, `T9`, `T11`, `T12`, `T14`, `T20`, `T21`, `T23`, `T25`, `T26` | RustBelt-style Zone C FFI semantic typing, concurrent Perceus `CowArc` reuse, `PersistedCps` crash bisimulation |
| **Phase M3** | **v2.0** | **Lean 4 + CakeML-Style Bootstrap + DDC** | Docs 82, 99, Law #4 | `T29`, `T30`, `T31`, `T32` *(plus `T22`)* | `L1-CIR -> GFVM1` simulation, Path C `gift-vm` oracle, 3-way DDC Trusting-Trust elimination |
| **Governance** | **v1.5+** | **CI Proof Gate & TCB Ledger** | Doc 83, Law #4, Honest Boundary | All `T1`–`T32` | Zero-`sorry`/`admit` gate, axiom allowlist, TCB size budget, 3-tier assumption boundary |

```text
                ┌──────────────────────────────────────────────────────────┐
                │   Docs 91–102 (Frozen v1.0 Paper Metatheory: T1–T32)     │
                └──────────────┬───────────────────────────┬───────────────┘
                               │                           │
        ┌──────────────────────▼───────────┐   ┌───────────▼──────────────────────────┐
        │     PHASE M1: LEAN 4 KERNEL      │   │    PHASE M2: IRIS / ROCQ ENGINE      │
        │  • GiftCore.{Syntax,SmallStep,   │   │  • RustBelt Semantic Typing (Zone C) │
        │    Typing,Soundness} (T1–T18*)   │◄─►│  • MVS-2A + Concurrent CowArc (T11–14)│
        │  • GiftWall2.{Gfc1Checker,       │   │  • Perennial PersistedCps Crash      │
        │    Soundness} -> gift-verifier-  │   │    Weak Bisimulation (T20,T21,T23)   │
        │    ref (T16–T18 / W1–W3)         │   │  • Capabilities & Mode 3 TINI (T7,25)│
        └──────────────────────┬───────────┘   └───────────┬──────────────────────────┘
                               │                           │
                               └──────────────┬────────────┘
                                              ▼
                ┌──────────────────────────────────────────────────────────┐
                │  PHASE M3: COMPCERT / CAKEML VERIFIED COMPILATION & DDC  │
                │  • L1-CIR -> GFVM1 Forward/Backward Simulation (T29)     │
                │  • L1-MemIR -> Rust-0 Trace Preservation + TV (T30)      │
                │  • Path C Zero-rustc Oracle + 3-Way DDC Bootstrap        │
                └─────────────────────────────┬────────────────────────────┘
                                              ▼
                ┌──────────────────────────────────────────────────────────┐
                │      CI PROOF-MAINTENANCE GOVERNANCE & TCB LEDGER        │
                │  Zero sorry/Admitted · Axiom Allowlist · TCB Budget Gate │
                └──────────────────────────────────────────────────────────┘
```

---

## 1. Phase M1: Lean 4 — Core $\lambda_{\text{Gift}}$ & Wall 2 Kernel

Phase M1 establishes the foundational machine-checked metatheory in **Lean 4** (pinned toolchain + `Mathlib4` algebraic/lattice subsets only, verified by an independent external Lean 4 typechecker such as `lean4checker` or `Nanoda`). Phase M1 prioritizes two highest-leverage assets: (a) syntactic soundness of Core $\lambda_{\text{Gift}}$ v2 (`Docs 91–93`), and (b) full mechanization and extraction of the Wall 2 `GFC1 v2` proof-checking kernel (`Doc 95`).

### 1.1 Exact Lean 4 Workspace & Module Layout (`gift-formal/lean4/`)

The Lean 4 formalization is organized into a strict, acyclic Lake package hierarchy with **six primary specification-and-proof modules** plus bounded auxiliary modules for grammar (`T1`–`T3`), Zone A stack/NLL (`T13`, `T15`), and arithmetic (`T27`, `T28`):

```text
gift-formal/lean4/
├── lakefile.toml                        # Pinned Lean 4 + Mathlib4 + Batteries commit hashes
├── GiftCore/
│   ├── Syntax.lean                      # Core λ_Gift AST, types, ACI error rows, Leijen effect rows, outcomes
│   ├── SmallStep.lean                   # Evaluation contexts E, unique decomposition, single-step & multi-step LTS
│   ├── Typing.lean                      # Δ; Γ; Σ; Φ ⊢ e : τ ! ε | ρ, subtyping, variance, Skolem & brand scoping
│   └── Soundness.lean                   # Structural lemmas, Progress (T4), Preservation (T5), Effect/ACI/Exhaustiveness
├── GiftWall2/
│   ├── Gfc1Checker.lean                 # Total, non-recursive O(|V|+|E|) GFC1 v2 DAG verifier (opcodes 0x01..0x19, 0xFF)
│   └── Soundness.lean                   # Theorems W1 (T16), W2 (T17), W3 (T18) & differential extraction interface
├── GiftSyntax/                          # Auxiliary M1: T1–T3 (LL(2) FIRST2/FOLLOW2 disjointness, TriviaMap bijection)
├── GiftZoneA/                           # Auxiliary M1: T13 (Zero-heap & StackBound) & T15 (Mini-Rust-NLL simulation)
└── GiftBridge/
    └── IrisBoundary.lean                # Explicitly audited interface signatures for T7, T9, T11, T12, T14 (discharged in M2)
```

### 1.2 Detailed Specification of the Six Core Lean 4 Modules

#### 1. `GiftCore.Syntax` (Formal Representation of Doc 91 & Doc 92 Syntax)
- **Binder Representation:** Uses **Locally Nameless** representation (free variables as named atoms `FVar`, bound variables as de Bruijn indices `BVar`) for term variables $x$, type variables $\alpha$, existential state Skolems $\hat{S}$, and Rank-2 tenant brands $'t$. Locally nameless eliminates $\alpha$-conversion boilerplate while keeping substitution lemmas (`open`/`close`) clean for mutual induction over expressions, patterns, and evaluation contexts.
- **Type & Row Algebraic Encoding:**
  - **Value Types ($\tau$):** Inductive encoding of `Unit`, `Bool`, `Int`, `Never` ($\bot$), finite records $\{\overline{\ell_i : \tau_i}\}$, tagged sums $\Sigma_i K_i(\tau_i)$, effectful arrows $(\tau_1) \to \tau_2 ! \varepsilon \mid \rho$, invariant mutable cells $\mathsf{Ref}\langle\tau\rangle$, indexed state machines $D\langle S\rangle$, existential `Design<*>` ($\exists S.\, D\langle S\rangle$), Rank-2 capabilities $\mathsf{TenantCap}\langle T\rangle$, and universal types $\forall(\alpha:\kappa).\,\tau$.
  - **ACI Error Rows ($\varepsilon$):** Represented as a canonical finite set (`Finset ErrTy` with decidable equality and canonical normalization) quotiented by Associativity, Commutativity, Idempotence ($\equiv_{\text{ACI}}$), with `Never` ($\bot$) proved to be the identity element ($\varepsilon \cup \{\bot\} = \varepsilon$).
  - **Leijen Scoped Effect Rows ($\rho$):** Represented as an ordered list-with-tail (`Empty | Cons EffLabel Row | RowVar α`) preserving innermost-first LIFO duplicate-label semantics and enforcing a structural occurs-check predicate.
  - **4-Way Outcome Lattice ($\mathcal{O}$):** Total order $\mathsf{Ok}(v) \sqsubseteq_{\mathcal{O}} \mathsf{Fail}(v) \sqsubseteq_{\mathcal{O}} \mathsf{Cancel} \sqsubseteq_{\mathcal{O}} \mathsf{Halt}$ with algebraic join laws proved via `decide`.

#### 2. `GiftCore.SmallStep` (Operational Semantics & Unique Decomposition — Doc 91)
- **Explicit Evaluation Contexts ($E$):** Modeled as a first-order list of one-hole frames (`Frame`), with total `plug : List Frame → Expr → Expr` and `decompose : Expr → DecompResult`.
- **Unique Decomposition Theorem:** Proves that every closed expression $e$ is either a terminal outcome (`Val`, `Fail`, `Cancel`, `Halt`) or decomposes *uniquely* into $E[r]$ where $r$ is a redex (including `try`/`catch`, `defer`/`on_err` cleanup masking transitions $\mu \in \{\mathsf{Unmasked}, \mathsf{Masked}\}$, `handle`/`resume` affine continuations, and `PatOr` left-to-right pattern matching).
- **Deterministic Step Relation:** $\langle e, \sigma, \mu \rangle \longrightarrow \langle e', \sigma', \mu' \rangle$ parameterized by store $\sigma : \mathsf{Loc} \rightharpoonup \mathsf{Val}$ and cleanup mask $\mu$. Determinacy of the single-step relation (modulo fresh location allocation up to bijection) is proved as a foundational lemma reused by Phase M3 backward simulation.

#### 3. `GiftCore.Typing` (Static Judgments, Subtyping & Decidability — Doc 92)
- **Primary Judgment:** Inductive relation `HasType Δ Γ Σ Φ e τ ε ρ` faithfully mirroring $\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau ! \varepsilon \mid \rho$.
- **Strict `var` Invariance & Variance Rules:** Subtyping judgment `Subtype Δ τ₁ τ₂` enforces covariance on immutable records/sums/return types, contravariance on function arguments, and **strict invariance** on `Ref<τ>` (closing Doc 69 Hole 1 — preventing mutable error-row widening unsoundness).
- **Existential Skolem Non-Escape (`Design<*>`):** The unpacking rule introduces a fresh Skolem $\hat{S} \notin \mathrm{ftv}(\Delta, \tau_{\text{out}}, \varepsilon, \rho)$ and enforces a well-formedness side-condition `WFType Δ τ_out` preventing $\hat{S}$ from escaping the `match` arm.
- **Exhaustiveness & Principal HM:** Formalizes Maranget's pattern-matrix specialization (`Useful P q`) with `Never` ($\bot$) uninhabited-column elimination and an explicit unification soundness/completeness theorem for algorithmic inference.

#### 4. `GiftCore.Soundness` (Mechanized Proofs of `T4`–`T6`, `T8`, `T10` & `T1`–`T18` Orchestration)
- **Supporting Structural Lemmas:** Weakening, Exchange, Canonical Forms (for all value forms, including `Never` emptiness), Value/Type/Row Substitution, Evaluation Context Replacement, and Store-Typing Monotonicity ($\Sigma \subseteq \Sigma'$ preserving invariance).
- **Main Soundness Theorems:**
  - **Progress (`T4`):** Well-typed closed expressions in a well-typed store $\Sigma \models \sigma$ either are terminal outcomes in $\mathcal{O}$, perform an unhandled effect operation declared in $\rho$, or take a valid small step.
  - **Preservation / Subject Reduction (`T5`):** Every small step preserves the value type $\tau$, narrows or preserves the ACI error row $\varepsilon' \subseteq_{\text{ACI}} \varepsilon$ and effect row $\rho' \subseteq \rho$, extends the store monotonically ($\Sigma' \supseteq \Sigma$), and preserves cleanup-mask obligations $\Phi$.
  - **Effect Containment & Zone Isolation (`T6`):** Any expression typed with $\rho = \emptyset$ (Zone A `core_m0`) never executes an effect operation, never allocates on the Zone B heap, and reduces within the pure sub-calculus.
  - **ACI Error-Row Subsumption Soundness (`T8`):** Proves soundness of error-row subsumption under `try`/`?` propagation and proves counterexample-free resistance to mutable `var` covariance leaks.
  - **Exhaustiveness & Principal HM (`T10`):** Proves that an exhaustive pattern match (`¬Useful P Wildcard`) never gets stuck on a well-typed scrutinee (zero runtime match-failure panics).

#### 5. `GiftWall2.Gfc1Checker` (Executable Specification of the Wall 2 Kernel — Doc 95)
- **Total, Non-Recursive Design:** Models the exact `GFC1 v2` binary envelope, hash-consed DAG $G = (V, E)$, and all **26 opcodes** (`0x01..0x19` core propositional, EUF, $\mathbb{Z}$-Farkas/LIA, ADT, `BoundedMap`, `IntervalCert` `0x0B`, and `0xFF` root-claim discharge) as a pure, total Lean 4 function `verifyGfc1 : VC → ByteArray → Verdict` returning `Accept | Reject ErrCode`.
- **Single-Pass Topological Index Monotonicity:** Every DAG node at index $i$ may reference only premise indices $j < i$. By enforcing `j < i` structurally over a flat `Array Node` indexed by `Fin n`, Lean 4's structural termination checker proves totality without requiring well-founded recursion or dynamic call stacks.
- **Explicit Resource Bounds:** Incorporates the exact information-theoretic pre-allocation formula from Doc 95 §4.1 and forbids all recursive helper functions, mirroring the production Rust kernel's $\le 16\text{ KB}$ static call-stack guarantee.

#### 6. `GiftWall2.Soundness` (Theorems `W1`/`T16`, `W2`/`T17`, `W3`/`T18`)
- **Theorem `W1` (`T16` — Proof-Checker Soundness):** Defines the standard mathematical semantics $\mathcal{M}_{\text{std}} \models \varphi$ over the many-sorted Wall 2 signature $\Sigma_{\text{W2}}$ (including exact integers $\mathbb{Z}$, fixed-width bit-vectors, ADTs, and `IntervalCert` IEEE-754 bounds). Proves by strong induction on DAG index $i \in \{0, \dots, |V|-1\}$ that:
  $$\mathsf{verifyGfc1}(\mathrm{vc}, \mathrm{cert}) = \mathsf{Accept} \;\implies\; \mathcal{M}_{\text{std}} \models \mathrm{vc}$$
  Each of the 26 opcodes has an isolated per-opcode local soundness lemma (`opcode_0x01_sound` .. `opcode_0xFF_sound`), ensuring modular maintenance.
- **Theorem `W2` (`T17` — Linear Termination & Bounded Stack):** Proves an explicit step-count upper bound $\le c_1 |V| + c_2 |E|$ for the core fragment, zero recursion depth (`maxCallDepth ≤ K_const`), and zero unbounded heap growth.
- **Theorem `W3` (`T18` — Zero-Trust Wall 1 Independence & No Laundering):** Formally proves an information-theoretic cut: `verifyGfc1` takes *only* `(vc, cert)` as input and never inspects Wall 1 solver identity, confidence scores, or untrusted metadata. Coupled with injective domain-separated hash framing (`SHA-256` / `BLAKE3` modeled as collision-resistant oracles), any forgery of a Wall 2 acceptance reduces strictly to hash collision.

### 1.3 Complete `T1`–`T18` Coverage & Cross-Assistant Boundary Contract

To guarantee zero blind spots across `T1`–`T18`, Phase M1 explicitly classifies each theorem by its primary mechanization engine and cross-boundary contract:

| Theorem ID | Statement Summary | Phase M1 (Lean 4) Role | Phase M2 (Iris/Rocq) Role | Boundary Verification |
| :--- | :--- | :--- | :--- | :--- |
| **`T1`–`T3`** | LL(2) Determinism, Uniqueness, Lossless `TriviaMap` | **100% Proved** in `GiftSyntax.*` (computable `FIRST2`/`FOLLOW2` disjointness via kernel reduction, zero `native_decide`) | — | Self-contained in Lean 4 |
| **`T4`–`T6`** | Core Progress, Preservation, Effect Containment | **100% Proved** in `GiftCore.Soundness` | Reused as syntactic operational semantics base | AST schema hash lock |
| **`T7`** | Capability Non-Forgery & Rank-2 Authority | Syntactic scoping lemma in `GiftCore.Typing`; semantic parametricity interface in `GiftBridge.IrisBoundary` | **100% Proved** via Step-Indexed Parametricity | Machine-checked AST correspondence |
| **`T8`** | ACI Error-Row Subsumption & `var` Invariance | **100% Proved** in `GiftCore.Soundness` | — | Self-contained in Lean 4 |
| **`T9`** | Variance, Subtyping & `Design<*>` Skolem | Syntactic subtyping & Skolem scoping in `GiftCore.Typing` | **100% Proved** semantic subtyping & logical relations | Machine-checked subtyping rule sync |
| **`T10`** | Exhaustiveness, `Never` ($\bot$), Principal HM | **100% Proved** in `GiftCore.Soundness` | — | Self-contained in Lean 4 |
| **`T11`–`T12`** | MVS-2A Aliasing XOR Mutability, DRF, LIFO Drop | Structural IR typing (`L1-MemIR`) in `GiftZoneA` | **100% Proved** in `gift_iris/ownership/` | Shared `L1-MemIR` AST schema |
| **`T13`** | Zone A Zero-Heap & Static `StackBound` | **100% Proved** in `GiftZoneA.StackBound` | — | Acyclic call-graph + Kani frame check |
| **`T14`** | Perceus `CowArc` Reuse Equivalence | — (interface in `GiftBridge.IrisBoundary`) | **100% Proved** in `gift_iris/ownership/Perceus.v` | Shared `L1-MemIR` + atomic RC model |
| **`T15`** | Guaranteed Polonius-Free `rustc` NLL Acceptance | **100% Proved** in `GiftZoneA.MiniRustNLL` | — | Supported by Kani/rustc conformance suite |
| **`T16`–`T18`** | Wall 2 `GFC1 v2` Soundness, $O(|V|+|E|)$, Zero-Trust | **100% Proved** in `GiftWall2.Soundness` | — | Extracted `gift-verifier-ref` oracle |

### 1.4 Verified Reference Wall 2 Checker Extraction & Differential Oracle

A centerpiece deliverable of Phase M1 is the **Verified Reference Wall 2 Checker (`gift-verifier-ref`)**:

1. **Extraction Pipeline:** `GiftWall2.Gfc1Checker` is compiled directly from Lean 4 to a standalone C binary (`gift-verifier-ref`) with zero external proof-search dependencies. Because Lean 4's C compiler is larger than the Rust Wall 2 kernel, `gift-verifier-ref` is *not* blindly trusted over the Rust kernel—instead, the two form a **dual-verification pair**:
   - **Production Path (v1.5):** `gift-verifier` (Rust, `<= 2,200 LOC`, `{syn, sha2}`, `#![forbid(unsafe_code)]`, compiled with both LLVM and Cranelift per Law #4).
   - **Verified Reference Oracle (v1.5/v2.0):** `gift-verifier-ref` (extracted directly from the Lean 4 theorem `W1`/`W2`).
2. **Differential Conformance Gate:** Every `GFC1 v2` certificate produced in CI, plus the complete 42-vector adversarial red-team rejection corpus (`Doc 95 §6.1`), MUST produce bit-identical `Accept / Reject(ErrCode)` verdicts across **all three builds**: `(gift-verifier[LLVM], gift-verifier[Cranelift], gift-verifier-ref[Lean4])`. Any divergence triggers a P0 build failure (`E-DIFF-WALL2-MISMATCH`).
3. **Zero `native_decide` Rule:** Lean 4's `native_decide` tactic evaluates code using the compiled Lean 4 runtime rather than the Lean 4 kernel, silently adding the entire Lean 4 compiler to the TCB. Gift's Phase M1 constitution **strictly bans `native_decide`** in all proof files; all decidable checks (such as LL(2) table disjointness in `T1` and lattice laws) MUST use kernel-reduced `decide` or explicit structural proofs checked by `lean4checker`.

---

## 2. Phase M2: Iris / Rocq — Concurrency, MVS-2A, Zone C FFI Semantic Typing & `PersistedCps`

While Lean 4 excels at syntactic metatheory, algebraic lattices, and executable checker extraction, **higher-order concurrent separation logic with step-indexed logical relations and crash-recovery protocols** is uniquely the domain of **Iris on Rocq (Coq)** (proven at scale by RustBelt, Stacked Borrows, and Perennial). Phase M2 mechanizes Gift's hardest semantic, concurrency, FFI, and durability invariants (`Docs 93, 94, 96, 100`).

### 2.1 Exact Iris / Rocq Module Architecture (`gift-formal/iris/`)

```text
gift-formal/iris/
├── dune-project                         # Pinned Rocq + Iris + Perennial + std++ versions
├── lang/
│   ├── gift_memir.v                     # L1-MemIR operational semantics + heap/atomic-RC + FFI call transitions
│   └── lifting.v                        # Iris irisGS instantiation, weakest precondition (WP) & atomic specs
├── ghost/
│   ├── mvs2a_ra.v                       # Fractional permission + lease-token + LIFO drop-stack Resource Algebras
│   ├── cowarc_ra.v                      # Atomic refcount ghost state (unique vs shared token transitions)
│   └── brand_ra.v                       # Rank-2 TenantCap<'t> non-duplicable authority & IFC label ghost state
├── logrel/
│   ├── sem_types.v                      # Step-indexed unary & binary semantic type interpretations [[τ]]
│   ├── fundamental.v                    # Fundamental Theorem of Semantic Typing (Zone A/B syntactic -> semantic)
│   ├── capabilities.v                   # Theorem T7 (Capability Non-Forgery) & T9 (Variance / Design<*> Skolem)
│   └── ifc_tini.v                       # Theorem T25 (Mode 3 IFC TINI for Secret<T> & TenantCap<'t>)
├── ownership/
│   ├── mvs2a_sound.v                    # Theorems T11 & T12 (Aliasing XOR Mutability, DRF, LIFO Drop)
│   └── perceus_reuse.v                  # Theorem T14 (Concurrent CowArc in-place reuse contextual refinement)
├── ffi/
│   ├── zone_c_contract.v                # RustBelt-style semantic typing obligations for extern "c" & host_rust
│   └── std_ffi_wrappers.v               # Verified semantic proofs for core std.* Zone C wrappers (crypto/net/fs)
└── cps/
    ├── crash_model.v                    # Perennial-style Crash-Iris (wpc) separating volatile H_vol vs durable H_PG
    ├── gsp2_ledger.v                    # Monotone Branch Ledger lattice, canonical lock order & race CAS
    └── persisted_bisim.v                # Theorems T20, T21, T23 (PersistedCps crash weak bisimulation & E2 Outbox)
```

### 2.2 RustBelt-Style Semantic Typing for Zone C `extern "c"` / `host_rust` Wrappers

Syntactic type soundness (`Doc 93`) breaks down the moment a program crosses into Zone C (`extern "c"` or `host_rust`), because foreign C or unsafe Rust code is not governed by Gift's syntactic typing rules. Phase M2 adopts the **RustBelt semantic typing methodology** (Jung et al., *POPL* 2018):

1. **Semantic Type Interpretation (`[[τ]]`):** Every Gift type $\tau$ is interpreted in Iris as a persistent, step-indexed predicate over closed values and ownership invariants:
   $$\llbracket \tau \rrbracket_\delta : \mathsf{Val} \to \mathsf{iProp}\,\Sigma$$
   A semantic typing judgment $\Delta; \Gamma \models e : \tau ! \varepsilon \mid \rho$ asserts that, given any closing substitution $\gamma$ satisfying the semantic interpretation of $\Gamma$ and active capability/borrow tokens in $\Phi$, executing $e$ satisfies the Iris weakest precondition guaranteeing:
   - Zero undefined behavior (no dangling dereferences, no data races, no ABI layout violations),
   - Every terminal outcome $o \in \mathcal{O}$ respects the 4-way lattice (`Ok(v)` satisfies $\llbracket \tau \rrbracket$, `Fail(e)` satisfies $\llbracket \varepsilon \rrbracket$, `Cancel`/`Halt` run masked cleanups), and
   - Effect operations remain contained within $\rho$.
2. **Fundamental Theorem (Zone A & Zone B Automatic Discharge):** Proves once-and-for-all that every syntactically well-typed Zone A or Zone B Gift expression ($\Delta; \Gamma; \Sigma; \Phi \vdash e : \tau ! \varepsilon \mid \rho$) is automatically semantically typed ($\Delta; \Gamma \models e : \tau ! \varepsilon \mid \rho$).
3. **Zone C `extern "c"` / `host_rust` Wrapper Verification Contract (`T26`):** For any Zone C wrapper $w$ crossing the FFI boundary, the wrapper is **exempt from syntactic typing** and instead carries an explicit **Iris Semantic Proof Obligation**:
   - **Panic & Unwind Firewall:** Any foreign panic, `longjmp`, or C++ exception MUST be caught at the boundary and translated into a typed `Fail(FfiError)` or `Halt` outcome—never unwinding across Gift frames or corrupting LIFO drop order.
   - **Provenance & Lease Confinement:** Foreign functions receiving borrowed Gift slices (`&[u8]` / `&mut [u8]`) MUST NOT retain pointers past the wrapper's return (enforced via Iris lifetime-token expiration `†κ`) and MUST respect the MVS-2A aliasing invariant (read-only on shared leases, exclusive on mutable leases).
   - **Taint & Secrecy Ingress/Egress:** Raw bytes arriving from Zone C are semantically typed as `Untrusted<T>` until validated; `Secret<T>` buffers passed to Zone C (e.g., HSM/KMS `SecretSink` adapters) require explicit zeroization of scratch copies before returning.
   - **ABI Layout Agreement:** Struct field offsets, enum niches, and alignment match the frozen `Doc 86` ABI contract.
4. **Compositional Adequacy:** By Iris adequacy, any whole Gift program composed of arbitrary well-typed Zone A/B modules linked with semantically verified Zone C wrappers enjoys global memory safety, DRF, capability non-forgery, and panic containment.

### 2.3 MVS-2A Ownership & Concurrent Perceus `CowArc` In-Place Reuse (`T11`, `T12`, `T14`)

Doc 94 proved MVS-2A (`M1`–`M2`) and Perceus `CowArc` observational equivalence (`M4`) on paper under an idealized heap model. Phase M2 mechanizes the full **concurrent** proof in Iris:

1. **MVS-2A Ghost State (`mvs2a_ra.v`):**
   - Each live storage location $\ell$ is governed by a fractional-permission points-to assertion $\ell \mapsto_{\{q\}} v$ ($q \in (0, 1]$) paired with a lexical scope-depth drop token $\mathsf{DropOblig}(\ell, d)$.
   - **Aliasing XOR Mutability (`T11`):** Mutable borrows require full ownership ($q = 1$); shared borrows split $q$ into $q/2 + q/2$ across concurrent `parallel`/`race` branches. Disjointness of `WriteSet` and `AccessSet` across structured concurrency tasks falls out directly from Iris's separating conjunction ($\ast$), yielding machine-checked **Strict Data-Race Freedom**.
   - **Use-After-Move & Reverse-LIFO Drop (`T12`):** Moving a value consumes its full permission ($q = 1$) and transfers its `DropOblig` token; exiting scope $d$ requires discharging all `DropOblig(_, d)` tokens in exact reverse declaration order.
2. **Concurrent Perceus `CowArc` Reuse Protocol (`perceus_reuse.v` — `T14`):**
   - Models the `CowArc` header as an atomic reference count $\mathsf{rc}$ with explicit `Release` decrement and `Acquire` uniqueness-check fence (`if rc.load(Acquire) == 1`).
   - **Iris Ghost Protocol:** An Iris invariant `cowarc_inv γ ℓ v` links the physical atomic counter `rc = n` to an authoritative fractional-counting RA `● (n, v)` such that each live handle holds a fragment `◯ (1, v)` plus a read-only view of the immutable payload.
   - **Uniqueness-to-Exclusivity Upgrade:** When a thread observes `rc == 1` with `Acquire` synchronization, the ghost protocol proves that **zero other fragments exist anywhere in the concurrent system**, allowing the thread to atomically reclaim full exclusive ownership $\ell \mapsto_{\{1\}} v$, mutate the allocation in place (or emit a Perceus reuse token `Reuse(ℓ)`), and re-establish the invariant without risking a concurrent reader seeing torn state.
   - **Binary Contextual Refinement ($\preceq_{\text{ctx}}$):** Using Iris's binary logical relations (spec-side pure value-copy semantics $H_{\text{val}}$ vs. implementation-side atomic `CowArc` semantics $H_{\text{rc}}$), Phase M2 proves that for every program context $C[\cdot]$, the `CowArc` runtime produces the exact same observable trace as pure value-copy semantics—including across `PersistedCps` serialization checkpoints (where serialization observes only the logical value tree, never physical sharing or pointer addresses).

### 2.4 `PersistedCps` Crash-Recovery Weak Bisimulation (`T20`, `T21`, `T23`)

Doc 96 established the paper proof of `PersistedCps` crash-recovery weak bisimulation (`D1`–`D4`). Phase M2 mechanizes this using **Perennial / Crash-Iris** (Chajed et al., *SOSP* 2019 / *POPL* 2021):

1. **Two-Layer Crash Machine (`crash_model.v`):**
   - Partitions runtime state into **Volatile State ($H_{\text{vol}}$)** (lost atomically on any crash transition $\xrightarrow{\text{crash}}$) and **Durable ACID Store ($H_{\text{PG}}$)** (surviving crashes with committed `GSP2` snapshots, `Branch Ledger` rows, `E2 Outbox` records, and monotonic fencing tokens).
   - Uses Crash Weakest Preconditions $\mathsf{wpc}\; e\; \{\Phi_{\text{norm}}\}\; \{\Phi_{\text{crash}}\}$ guaranteeing that at *every single atomic step*, if a crash strikes, the durable state satisfies the recovery invariant $\Phi_{\text{crash}}$.
2. **Mechanized `GSP2` Branch Ledger & Lock Ordering (`gsp2_ledger.v`):**
   - Encodes the monotone branch-state lattice (`Pending ⊑ Running ⊑ {CommittedOk, Failed, Cancelled} ⊑ Compensated`) as an Iris monotone-state RA (`mono_nat` / poset camera), proving that stale workers with older `epoch`/`fence_token` values can never overwrite committed branch outcomes.
   - Proves **Deadlock Freedom** for multi-entity transactions via strict total ordering on `(tenant_id, type_hash, entity_id)` locks.
   - Proves **Single-Winner `race` Atomicity** and `DrainingLosers` cleanup termination before parent frame resumption.
3. **Weak Bisimulation & E2 Outbox Linearizability (`persisted_bisim.v`):**
   - Proves the weak bisimulation relation $\mathcal{R}_{\text{crash}}$ (`T21`): for any sequence of arbitrary worker crashes, restarts, and `GSP2` replays, the externally visible side-effect trace (emitted via `E2 Outbox` with idempotency keys obeying Recovery Algebra Laws `R1`–`R8`) is **weakly bisimilar** ($\approx_{\text{crash}}$) to a single crash-free logical execution.
   - Proves **E2 Outbox Linearizability (`T23`)**: every external effect commit linearizes at the exact PostgreSQL `COMMIT` point of its atomic `(state_update + outbox_insert)` transaction.

---

## 3. Phase M3: CompCert / CakeML-Style Verified Compilation & Self-Hosting Oracle

Even if Core $\lambda_{\text{Gift}}$ (Phase M1) and MVS-2A / `PersistedCps` (Phase M2) are 100% sound, a bug in lowering `L1-CIR` to bytecode/native code—or a **Ken Thompson Trusting Trust** backdoor hidden inside the host compiler binary—could silently subvert every source-level guarantee. Phase M3 closes this gap using **CompCert-style machine-checked simulation** and **CakeML-style Verified Bootstrap + Path C Diverse Double-Compiling (DDC)**.

### 3.1 Machine-Checked Simulation for `L1-CIR -> GFVM1` (`T29`, Doc 99 Pass D)

Following Leroy's CompCert methodology (*JACM* 2009) and Doc 99 §2.4, Phase M3 mechanizes the end-to-end semantic preservation of Gift's zero-`rustc` bytecode pipeline in Lean 4 (`gift-formal/lean4/GiftComp/`):

```text
   L1-CIR Configuration:  s₁ ──────── t ────────► s₁'
                          │                       │
                      R(s₁, s₂)              R(s₁', s₂')
                          │                       │
                          ▼                       ▼
   GFVM1 Register VM:     s₂ ══════ t (≥1) ═════► s₂'     (Lockstep / Stuttering Forward Simulation)
```

1. **Shared Observable Event Alphabet ($\Sigma_{\text{obs}}$):** Both `L1-CIR` and `GFVM1` are instantiated as Labeled Transition Systems (LTS) over the exact canonical trace alphabet from Doc 99 §1.1 (I/O syscalls, `GSP2` checkpoint commits, `E2` outbox writes, external FFI calls, and terminal 4-way outcomes $\mathcal{O}$).
2. **Simulation Relation $\mathcal{R}_{\text{CIR}\to\text{VM}}$:** Relates each `L1-CIR` call frame, local environment, and store to `GFVM1`'s register file, frame-pointer stack, constant pool, and heap, asserting:
   - Exact correspondence of live registers and stack slots with `L1-CIR` bindings,
   - Well-founded stuttering measure $\mu(s_1) \in \mathbb{N}$ strictly decreasing on silent administrative steps (preventing compiler-introduced infinite loops), and
   - **Fuel-Metering Monotonicity:** Executing `GFVM1` with finite fuel budget $F$ either completes with the exact same trace $t$ as `L1-CIR` or halts cleanly with `FuelExhausted` after producing a **strict valid prefix** of the `L1-CIR` trace without corrupting any durable state.
3. **Forward-to-Backward Simulation Flip:** Because `GFVM1` is mechanized as a **deterministic** LTS (modulo receptiveness on external environment inputs), Phase M3 proves the CompCert backward-simulation theorem:
   $$\forall B \in \mathsf{Beh}(\mathrm{GFVM1}(P)),\quad B \in \mathsf{Beh}(\mathrm{L1\text{-}CIR}(P))$$
   Every observable behavior exhibited by the bytecode VM—including termination, divergence, error outcomes, and effect traces—is guaranteed to be a mathematically legal behavior of the verified `L1-CIR` source program.
4. **Vertical Pipeline Composition & Translation Validation (`T30`):**
   - **Pass A (`Surface -> L0-HIR -> L1-CIR`):** Mechanized forward simulation for total desugaring (`Doc 99 §2.1`).
   - **Pass E (`L1-MemIR -> Rust-0`, `T30`):** Combines a mechanized simulation for the core `Rust-0` subset with **per-compilation Translation Validation (TV)** certificates verifying evaluation-order preservation (`Doc 73`) and release-stripping trace equivalence (`Doc 99 §2.5`) whenever aggressive optimizations are enabled.

### 3.2 CakeML-Style Verified Bootstrap & Path C DDC Eliminating Trusting Trust

Ken Thompson's *Reflections on Trusting Trust* (1984) demonstrates that a compromised compiler binary can inject a backdoor into compiled user programs *and* re-inject itself into every newly compiled version of the compiler, even when the compiler's source code is 100% clean. Phase M3 eliminates this attack surface through a **two-stage defense**: **3-Way Diverse Double-Compiling (DDC)** (v1.5/v2.0) and a **CakeML-Style Verified Bootstrap Chain** (v2.0).

#### Stage 1: Path C Zero-`rustc` Oracle & 3-Way Diverse Double-Compiling (Wheeler DDC)

Building on Fundamental Law #4 (`Layer 1 Differential Compilation`), Gift breaks the monoculture of a single host compiler (`rustc` + LLVM) by maintaining **three independent compilation/execution lineages** for the self-hosted Gift compiler source $S_{\text{giftc}}$:

| Execution Path | Compiler / Execution Engine | Independent TCB Lineage | Role in Trusting-Trust Elimination |
| :--- | :--- | :--- | :--- |
| **Path A (Production Native)** | `rustc` + **LLVM** (`-C opt-level=3 -C codegen-units=1 -C panic=abort`) | Rust front-end + LLVM backend | High-performance production native binaries |
| **Path B (Diverse Native)** | `rustc` + **Cranelift** (`rustc_codegen_cranelift`; optional `rustc_codegen_gcc`) | Rust front-end + independent non-LLVM codegen | Detects LLVM backend miscompilations or LLVM-resident trojans |
| **Path C (Zero-`rustc` Oracle)** | **`gift-vm` (`GFVM1`)** running `S_giftc` compiled to `GFVM1` bytecode, hosted on an independently built/extracted VM (`gift-vm-c` / Lean 4-extracted `gift-vm-ref`) | **Zero `rustc`, zero LLVM, zero Cranelift** | **Completely severs the shared `rustc` front-end/MIR TCB** |

**Formal DDC Equivalence Protocol:**
Let $C_{\text{test}}$ be the candidate production compiler binary under audit (built via Path A), and let $C_{\text{div}}$ be a diverse trusted/independent compiler execution (Path B or Path C `gift-vm-ref`). Following David A. Wheeler's *Fully Countering Trusting Trust through Diverse Double-Compiling* (2009):
1. **Stage 1 Compile:** Compile the clean, audited compiler source $S_{\text{giftc}}$ using $C_{\text{test}}$ to obtain Stage-1 binary $B_1 = C_{\text{test}}(S_{\text{giftc}})$, and independently compile $S_{\text{giftc}}$ using $C_{\text{div}}$ (Path C `gift-vm`) to obtain $B'_1 = C_{\text{div}}(S_{\text{giftc}})$.
2. **Stage 2 Self-Compile:** Use $B_1$ to compile $S_{\text{giftc}}$ yielding $B_2 = B_1(S_{\text{giftc}})$, and use $B'_1$ to compile $S_{\text{giftc}}$ yielding $B'_2 = B'_1(S_{\text{giftc}})$.
3. **Bit-Exact Cryptographic Fixed-Point Assertion:**
   $$\mathsf{BLAKE3}(B_2) \;=\; \mathsf{BLAKE3}(B'_2) \;=\; \mathsf{BLAKE3}(C_{\text{test}})$$
   Under deterministic, hermetic builds (`SOURCE_DATE_EPOCH=0`, `--remap-path-prefix`, `BTreeMap`-only emission, SLSA Build L4 cross-OS Debian + Alpine/Nix verification), any Trusting-Trust trojan present in $C_{\text{test}}$ but absent from $C_{\text{div}}$ MUST either fail to reproduce in $B'_2$ (breaking the `BLAKE3` equality) or be explicitly present in the audited source $S_{\text{giftc}}$.

#### Stage 2: CakeML-Style Verified Bootstrap Chain (v2.0 Horizon)

To further shrink the trusted bootstrap seed of Path C (`gift-vm-ref`), Gift v2.0 adopts the **CakeML verified bootstrap architecture** (Kumar et al., *POPL* 2014):
1. **Minimal Auditable `GFVM1` Seed Interpreter:** A tiny, spec-derived `GFVM1` bytecode interpreter (targeting a minimal, auditable C99 / Lean 4-extracted reference core with zero JIT and zero external libraries) executes the verified `L1-CIR -> GFVM1` compiler image.
2. **Mechanized Self-Application:** Because `L1-CIR -> GFVM1` is proved semantics-preserving in Phase M3 (`T29`), compiling the Gift compiler's own `L1-CIR` representation to `GFVM1` bytecode produces a machine-checked bytecode image whose behavior is formally tied to the source semantics—allowing the entire compiler toolchain to be bootstrapped from source without trusting any pre-compiled binary blob.

---

## 4. CI Proof-Maintenance Governance & Honest Trust Boundary

Mechanized proofs are only valuable if they remain **100% synchronized** with the living compiler, runtime, and verifier. Unmaintained proofs rot within weeks into disconnected "paper-weight" repositories. Gift enforces a strict **CI Proof-Maintenance Constitution**.

### 4.1 Zero `sorry` / `Admitted` / `native_decide` Policy in CI

Every pull request targeting `main` MUST pass the automated **Proof Integrity Gate (`gift-proof-ci`)**:

| Governance Rule | Mechanical Enforcement Mechanism | Failure Action |
| :--- | :--- | :--- |
| **Zero Unfinished Proofs** | Lean 4 compiled with `-DwarningAsError=true` + grep/AST ban on `sorry`, `admit`, `axiom` outside `GiftBridge/`; Rocq compiled with `-w +all` + ban on `Admitted`, `Axiom`, `Parameter` outside approved boundary files. | **Hard Merge Block** |
| **Strict Axiom Allowlist** | Automated `#print axioms` audit on every top-level theorem in Lean 4 allowing **strictly** `{propext, Classical.choice, Quot.sound}` (zero `Lean.ofReduceBool` / zero `native_decide` / zero `sorryAx`). Automated `Print Assumptions` audit in Rocq allowing **strictly** standard Iris/std++ classical/extensionality axioms. | **Hard Merge Block** |
| **Independent Kernel Re-Check** | Every release tag and nightly build runs an independent external typechecker (`lean4checker` / `Nanoda` for Lean 4; `rocqchk` for Rocq) over compiled `.olean` / `.vo` artifacts, removing bugs in the interactive elaborator/editor from the TCB. | **Release Block** |
| **Spec-Code-Proof Lockstep** | Schema-hash coupling: the canonical AST/opcode tables (`GFC1 v2` opcodes, `L1-CIR` IR nodes, `GFVM1` instructions, 169 EBNF productions) are generated or cross-checked from a single declarative manifest. Modifying a compiler opcode or IR node without updating the corresponding Lean 4 / Iris proof fails schema-hash verification immediately. | **Hard Merge Block** |
| **Differential Oracle Parity** | `gift-verifier` (LLVM & Cranelift) vs. `gift-verifier-ref` (Lean 4 extracted) on 100% of `GFC1 v2` proofs + 42-vector red-team corpus; `Rust-0` (LLVM & Cranelift) vs. `gift-vm` (`GFVM1`) on 100% of `@dst` corpus. | **Hard Merge Block** |
| **Proof-Debt Ceiling = 0** | Zero "temporary `sorry` tickets" permitted on `main`. Exploratory compiler work lives on feature branches until its proof obligations are discharged. | **Policy Violation** |

### 4.2 TCB Size & Dependency Budget Tracking

To prevent gradual TCB bloat across v1.0 $\to$ v1.5 $\to$ v2.0, CI maintains a machine-checked **TCB Ledger (`tcb_budget.toml`)** evaluated on every PR:

| TCB Component | v1.0 Baseline | v1.5 Target (M1+M2) | v2.0 Target (M3) | CI Hard Gate |
| :--- | :--- | :--- | :--- | :--- |
| **Production Wall 2 (`gift-verifier`)** | `<= 2,200 LOC` Rust, `{syn, sha2}`, 0 `unsafe`, 0 recursion | `<= 2,200 LOC` + differential parity with `gift-verifier-ref` | Optional swap to `gift-verifier-ref` | Any new crate, `unsafe`, or >5% LOC jump requires formal ADR |
| **Wall 2 Proof Assistant Kernels** | N/A (Paper proofs) | Lean 4 kernel + `lean4checker` (~3–5k LOC external checker) | Lean 4 + `lean4checker` + `rocqchk` | Pinned commit hashes; zero `native_decide` |
| **Zone C FFI Verified Wrappers** | Audited manually | Semantically verified in Iris (`std_ffi_wrappers.v`) | 100% `std.*` FFI wrappers semantically proved | New `extern "c"` / `host_rust` requires Iris proof PR |
| **Bootstrap Compiler Lineage** | Single `rustc` + LLVM | 3-way diff (`LLVM`, `Cranelift`, `gift-vm`) | Path C DDC fixed-point + CakeML-style `GFVM1` seed | Bit-exact `BLAKE3` match across all 3 paths + SLSA L4 |
| **Cryptographic Primitives** | `SHA-256` (Wall 2) + `BLAKE3` (`GSP2`/`gift.lock`) | Unchanged (formalized as collision-resistant oracles) | Unchanged + `BINSEC/Rel` & `dudect` CT gates | Zero custom crypto; `cargo-vet` `safe-to-deploy` required |

### 4.3 Honest Separation: Mechanized Proofs vs. Empirical Hardware / OS / Physical Assumptions

In strict adherence to **Fundamental Law #4** and the **Honest Boundary Manifesto**, Gift never misrepresents machine-checked mathematics as omnipotent immunity against physical reality. Every verification report and audit certificate explicitly stratifies claims into three transparent tiers:

| Trust Tier | Verification Guarantee | Concrete Scope in Gift v1.5 / v2.0 | Residual Failure Mode & Mitigation |
| :--- | :--- | :--- | :--- |
| **Tier 1: Machine-Checked Mathematical Certainty** | Deductive proof checked by independent minimal proof kernels (`lean4checker`, `rocqchk`) with zero `sorry`/`Admitted` | Core $\lambda_{\text{Gift}}$ soundness (`T1`–`T10`), Wall 2 `GFC1 v2` soundness & $O(|V|+|E|)$ termination (`T16`–`T18`), MVS-2A/DRF/Perceus `CowArc` (`T11`–`T14`), `PersistedCps` crash bisimulation (`T20`–`T23`), Mode 3 IFC TINI (`T25`), `I256`/`TotalF64` (`T27`–`T28`), `L1-CIR -> GFVM1` simulation (`T29`). | Bug simultaneously present in both primary and independent proof kernels (mitigated by dual-kernel re-checking). |
| **Tier 2: Mechanically Audited & Statistically Bounded Bridges** | Formal bounded verification, differential equivalence, and cryptographic reproducibility | 3-way DDC (`LLVM`/`Cranelift`/`gift-vm`), Kani bounded model checking for concrete Rust slice/limb bounds (`T13`, `T15`, `T17`, `T27`), `BINSEC/Rel` + `dudect` constant-time ELF checks, SLSA L4 cross-OS reproducibility, `SimRuntime` DST fault injection (`T31`). | Unexplored states beyond Kani/DST bounds or shared subtle assumption across all 3 backends (mitigated by fuzzing + formal TV). |
| **Tier 3: Irreducible Empirical Hardware, OS, External Engine & Human-Intent Assumptions** | **Cannot be mechanized inside Gift's proof assistants** — explicitly isolated as external trust axioms | (1) **Silicon & Memory:** CPU ISA adherence, microcode, cosmic-ray/Rowhammer bit flips (mitigated via ECC + `crc32c`/`BLAKE3` `GFCBOR1` framing).<br>(2) **OS & Storage:** Linux/macOS kernel syscalls, `fsync` durability (mitigated via `GSP2` MACs + crash-fault DST).<br>(3) **External DB:** PostgreSQL MVCC/RLS engine correctness (mitigated via mandatory `RelPlan` RLS pushdown + fencing tokens).<br>(4) **Cryptography:** `SHA-256`/`BLAKE3` computational hardness & TEE vendor attestation roots (Nitro/TDX/SEV-SNP).<br>(5) **Human Spec Intent:** Proof verifies `code ⊨ spec`, never `spec ⊨ human_intent` (mitigated via Wall 2 `AntiTautologyWitness` `T19`, `MARCO` MUS, and `--mutate-spec`). | Honest disclosure in every verification manifest; defense-in-depth runtime integrity checks per Law #4. |

---

## 5. Phased Execution Schedule, Risk Register & Constitutional Sign-Off

### 5.1 Phased Delivery Milestones & Exit Gates

| Gate | Target | Scope | Proof LOC Budget | Mandatory Exit Criteria |
| :--- | :---: | :--- | :---: | :--- |
| **Gate M1-A** | v1.5-alpha | `GiftWall2.{Gfc1Checker, Soundness}` (`T16`–`T18`) + `gift-verifier-ref` | ~9,500 LOC Lean 4 | Zero `sorry`, `lean4checker` pass, 100% parity with Rust `gift-verifier` on full + 42-vector red-team suite |
| **Gate M1-B** | v1.5-GA | `GiftCore.{Syntax, SmallStep, Typing, Soundness}` (`T1`–`T6`, `T8`, `T10`) + `GiftSyntax` + `GiftZoneA` (`T13`, `T15`) | ~27,100 LOC Lean 4 | Zero `sorry`/`native_decide`, CI Spec-Code-Proof Lockstep active on `main` |
| **Gate M2-A** | v1.5-patch | Iris MVS-2A (`T11`, `T12`), Concurrent Perceus `CowArc` (`T14`), Zone C FFI Semantic Contract (`T26`), Capabilities & TINI (`T7`, `T9`, `T25`) | ~28,500 LOC Iris/Rocq | Zero `Admitted`, `rocqchk` pass, all `std.*` Zone C wrappers semantically proved |
| **Gate M2-B** | v2.0-alpha | Perennial Crash-Iris `PersistedCps` Weak Bisimulation (`T20`, `T21`, `T23`) + `T22`/`T24` | ~21,900 LOC Iris/Rocq + Lean 4 | Zero `Admitted`, crash-bisimulation checked against `GSP2` Branch Ledger & `E2` Outbox DST traces |
| **Gate M3-A** | v2.0-beta | `L1-CIR -> GFVM1` Forward/Backward Simulation (`T29`) + `L1-MemIR -> Rust-0` TV (`T30`) + `T31`–`T32` | ~17,400 LOC Lean 4 | CompCert-style backward simulation complete; fuel-monotonicity proved |
| **Gate M3-B** | v2.0-GA | Path C Zero-`rustc` DDC Fixed-Point & CakeML-Style `GFVM1` Verified Bootstrap | Bootstrap harness + CI | Bit-exact `BLAKE3` 3-way DDC convergence (`LLVM` = `Cranelift` = `gift-vm`) + SLSA Build L4 attestation |

### 5.2 Key Engineering Risks & Architectural Mitigations

1. **Cross-Assistant Impedance Mismatch (Lean 4 vs. Iris/Rocq):**
   - *Risk:* Drift between the AST/semantics of Core $\lambda_{\text{Gift}}$ in Lean 4 (`GiftCore.Syntax`) and `L1-MemIR` in Iris (`lang/gift_memir.v`).
   - *Mitigation:* A single declarative, language-neutral AST/IR schema manifest generates the structural inductive definitions (or mechanical bijection checks) for both Lean 4 and Rocq in CI, preventing silent semantic divergence.
2. **Proof-Maintenance Bottleneck During Compiler Iteration:**
   - *Risk:* Minor compiler refactors stall velocity if proofs are brittle.
   - *Mitigation:* Proofs target **stable Class A IR boundaries** (`Core λ_Gift`, `L1-CIR`, `L1-MemIR`, `GFC1 v2`, `GFVM1`), never volatile internal compiler data structures; optimization passes beyond core lowering use **Translation Validation** rather than requiring monolithic proof rewrites.
3. **Proof-Assistant Toolchain Churn (`Mathlib4` / `Iris`):**
   - *Risk:* Upstream library updates break CI.
   - *Mitigation:* Pin exact commit hashes in `lakefile.toml` and `dune-project`, keep `Mathlib4` imports minimal (core algebra/finset only), and upgrade proof toolchains on a dedicated quarterly cadence separate from compiler feature PRs.

### 5.3 25-Point Supreme Audit Constitution Compliance

- **Zero Surface Bloat (Laws 1–3):** `+0` global keywords, `+0` `@` tokens, `+0` EBNF productions; strictly Class B swappable internals.
- **Minimal TCB & Zero Circular Trust (Laws 4, 12–13):** Wall 2 production kernel stays `<= 2,200 LOC` `{syn, sha2}`, independently cross-checked by Lean 4-extracted `gift-verifier-ref` and `lean4checker`/`rocqchk`; Path C DDC severs shared `rustc`/LLVM TCB.
- **Honest Boundary Manifesto (Law 4 & Gap #10):** Explicitly separates Tier 1 machine-checked math from Tier 2 bounded/differential bridges and Tier 3 empirical silicon/OS/Postgres/crypto/human-intent assumptions.
- **Pure Design Discipline:** Zero implementation code; ready for Milestone 43 ADR sign-off and v1.5/v2.0 execution.
