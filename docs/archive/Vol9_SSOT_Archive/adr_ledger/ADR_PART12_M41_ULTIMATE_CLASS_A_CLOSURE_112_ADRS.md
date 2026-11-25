# Gift v1.0 Master Architecture Decision Record (ADR) Encyclopedia
## Part 12: M41 Ultimate Class A Closure (A19–A28) — PL Lineage Absorption, 32-Theorem Lean 4 / Iris Mechanization, Acyclic 1-File Modules, Predicative Rank-1 & Decidable Type Arithmetic, `repr(gift)` vs `repr(c)` Decoupling, UTF-8 / Bidi / Zero-`Str[i]`, Cooperative Masked Cancellation, Zero-Panic Core & Closed Deriving, 4th-Round Collision Audit & Ultimate 112-ADR Class A Irreversible Freeze (ADR-103 – ADR-112)

**Document Status:** Architecture-Frozen, Adversarially Hardened Single Source of Truth (SSOT) — **Ultimate Class A (A1–A28) Absolute Irreversible Freeze**  
**Spec Coverage:** Milestone 41 Ultimate Class A Closure (Pure Design Only, Zero Rust Implementation — sealing the final 10 deep foundational, formal-mechanization, module-graph, type-theory, memory-layout, Unicode-security, cancellation, zero-panic/deriving, 4th-round hostile collision-audit, and absolute freeze-gate locks, completing the **112-ADR Master Encyclopedia** from **ADR-001 through ADR-112**)  
**Scope:** Pure Design Documentation (Zero Rust Implementation) — PL Civilization Lineage Absorption (SML / CompCert / CakeML / Lean 4), Complete 32-Theorem Proof Catalog & Wall-2-First Lean 4 / Iris Mechanization Architecture, Acyclic 1-File-1-Module System with Zero-Glob Imports (`E-MOD-NO-GLOB`) & 4-Tier Visibility Reachability, Predicative Rank-1 Generics / Polymorphic Recursion Ban (`E-TYP-POLY-REC`) / Decidable Presburger & Abelian Type-Level Arithmetic, `repr(gift)` Layout Freedom vs `repr(c)` FFI Exactness / ZST Erasure / Complete Wire-to-Memory Decoupling, UTF-8 Source & Runtime Invariant / Trojan Source Bidi Rejection (`E-LEX-BIDI`) / Ban on O(1) String Indexing (`E-TYP-NO-STR-INDEX`), Cooperative Effect-Boundary Cancellation & Masked-Cancellation Cleanup (Eliminating Rust's `async Drop` / `select!` Hazard), Zero-Panic Core Constitution (`std.core` / Zone A) & Closed-World Structural Deriving (Permanent Ban on Procedural Macros & Runtime Reflection), 4th-Round Hostile Cross-Feature Collision Audit Resolution Ledger (`C4-01`–`C4-10`), and Ultimate Class A (A1–A28) Absolute Irreversible Freeze — Final Gate Before Class B (Post-v1.0 Swappable Internals)  
**Companion Specifications:** `00_SUPREME_AUDIT_CONSTITUTION.md`, `03_FORMAL_THEORY_3ZONE_MVS2A.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `05_GIFT_VM_GFVM1_SPEC.md`, `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md`, `14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md`, `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md`, `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `23_GOD_TIER_CROSS_BOUNDARY_POLYGLOT_INTEROP.md`, `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md`, `37_AUDIT_LEXER_OPERATORS_PRECEDENCE_AND_VIRTUAL_SEMI.md`, `38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`, `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md`, `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md`, `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md`, `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md`, `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md`, `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md`, `60_ENGINEERING_DETAIL_MVS2A_BORROW_LOWERING_AND_RUST0_CODEGEN.md`, `61_ENGINEERING_DETAIL_GIFT_CORE_AXIOMS_DECIMAL_I256_AND_UNICODE_DFA.md`, `73_V1_LOCK_EVALUATION_ORDER_AND_SIDE_EFFECT_SEQUENCING.md`–`81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md`, `ADR_PART1..PART11`

---

## Executive Index of Part 12 Decisions (ADR-103 – ADR-112)

| ADR ID | Class A ID | Decision Title | Core Locked Invariant | Primary Milestone Locks |
| :---: | :---: | :--- | :--- | :--- |
| **ADR-103** | **A19** | PL Civilization Lineage Absorption (SML / CompCert / CakeML / Lean 4) | Codifies exact architectural lineage: absorbs SML CBV/ADT/interface discipline, CompCert multi-tier UB-free IR & translation validation, CakeML verified-kernel bootstrapping, and Lean 4 elaborator/kernel separation; permanently rejects SML `ref`/functors, CompCert C pointers, CakeML Zone-A GC, and Lean 4 user-surface dependent types | M1–M40 (`ADR-001..102`), M41 |
| **ADR-104** | **A20** | Complete 32-Theorem Proof Catalog & Lean 4 / Iris Mechanization Architecture (Wall 2 First) | Locks the canonical 32-theorem metatheory catalog (`T01`–`T32`) across 8 domains and mandates **Wall 2 Minimal Kernel First** (`T17`: `GFC1 v2` checker in `{syn, sha2}`) in Lean 4 before full Iris separation-logic mechanization of MVS-2A `CowArc` and `PersistedCps` | M12 (`ADR-012`), M34 (`20_...md`), M40 (`ADR-102`), M41 |
| **ADR-105** | **A21** | Acyclic 1-File-1-Module System, Zero-Glob Imports (`E-MOD-NO-GLOB`) & 4-Tier Visibility Reachability | 1 file = 1 module (zero `mod` declarations); strictly acyclic module DAG (`E-MOD-CYCLE`); permanent ban on glob imports (`E-MOD-NO-GLOB`); 4-tier visibility lattice (`private ⊂ export(pkg) ⊂ export(workspace) ⊂ export`) with strict reachability checking (`E-VIS-LEAKS-PRIVATE-TYPE`) | M28 (`ADR-028`), M37 (`ADR-067`), M39 (`ADR-092`), M40 (`ADR-100`), M41 |
| **ADR-106** | **A22** | Predicative Rank-1 Generics, Polymorphic Recursion Ban (`E-TYP-POLY-REC`) & Decidable Type-Level Arithmetic | Predicative Rank-1 user generics (sole compiler-sealed Rank-2 exception: `'t` multi-tenant `Session`/`Tenant`); bans polymorphic recursion (`E-TYP-POLY-REC`) guaranteeing finite monomorphization; restricts type-level arithmetic strictly to decidable Presburger (`QF_LIA`) + Free Abelian ($\mathbb{Z}^k$) | M23 (`ADR-043`), M35 (`ADR-049`), M37 (`ADR-068`), M38 (`ADR-074`), M41 |
| **ADR-107** | **A23** | `repr(gift)` Layout Freedom vs `repr(c)` FFI Exactness, ZST Erasure & Wire-to-Memory Decoupling | `repr(gift)` grants full compiler field reordering & niche packing; `repr(c)` is strictly confined to Zone C `FfiSafe` boundaries (zero `@` syntax); ZSTs erase to `0` bytes in `repr(gift)` and are banned in `repr(c)`; wire formats (`#N`, `GFCBOR1`, `GSP2`) are 100% decoupled from memory layout | M28 (`ADR-028`), M37 (`ADR-070`), M40 (`ADR-093`, `ADR-101`), M41 |
| **ADR-108** | **A24** | UTF-8 Source/Runtime Invariant, Trojan Source Bidi Rejection (`E-LEX-BIDI`) & Ban on O(1) String Indexing (`E-TYP-NO-STR-INDEX`) | Strict UTF-8 invariant for source & `Str`; Unicode 16.0.0 NFC + Trojan Source Bidi control-character rejection (`E-LEX-BIDI`); permanent ban on `s[i]` on `Str` (`E-TYP-NO-STR-INDEX`), forcing explicit `.bytes()`, `.chars()`, `.graphemes()`, or fallible `.slice_bytes()` | M24, M36 (`ADR-053`), M38 (`ADR-079`), M39 (`ADR-085`), M41 |
| **ADR-109** | **A25** | Cooperative Effect-Boundary Cancellation & Masked-Cancellation Cleanup | Cancellation delivers `Outcome::Cancel` strictly at explicit effect/yield boundaries (never silent future drops); `compensate` and scope exit run inside a deadline-bounded **Masked-Cancellation Cleanup Window**, eliminating Rust's `async Drop` and `select!` data-loss hazards | M23, M37 (`ADR-071`), M39 (`ADR-089`), M40 (`ADR-093`), M41 |
| **ADR-110** | **A26** | Zero-Panic Core Constitution (`std.core` / Zone A) & Closed-World Structural Deriving | `std.core` and all Zone A modules are statically panic-free (`E-ZON-HALT-IN-ZONEA`, zero unchecked indexing/overflow); `derive(...)` is a closed, compiler-verified 8-effect registry; procedural macros, `build.rs`, and runtime reflection are permanently banned | M20 (`ADR-020`), M21 (`ADR-021`), M37 (`ADR-072`), M40 (`ADR-098`), M41 |
| **ADR-111** | **A27** | 4th-Round Hostile Cross-Feature Collision Audit Resolution Ledger (`C4-01`–`C4-10`) | Adversarially audits and permanently seals all 10 remaining cross-feature boundary collisions across A1–A26 (`repr(gift)` vs LIFO, masked cleanup vs `StaleView`, HOF rows vs Rank-1, `Never` vs `var`, closures vs `race`, `TotalF64` vs `derive`, facades vs coherence, `Str` vs `b"..."`, `PatOr` vs `QF_LIA`, Zone A vs Zone C) | M33 (`18_...md`), M39–M40 (`ADR-083..102`), M41 (`ADR-103..110`) |
| **ADR-112** | **A28** | Ultimate Class A (A1–A28) Absolute Irreversible Freeze — Final Gate Before Class B | Issues the final, absolute freeze seal over all **28 Class A dimensions (A1–A28)** and **112 ADRs** (`edition = "2026"`), certifies the Final Gate into Class B (post-v1.0 swappable internals & compiler implementation), and locks the 3-Gate Amendment Protocol permanently | M1–M41 (`ADR-001..112`) |

---

## ADR-103: PL Civilization Lineage Absorption (SML / CompCert / CakeML / Lean 4 — What Gift Absorbs, Upgrades, and Permanently Rejects)

* **Status:** Locked (Milestone 41 Class A — **A19** Architectural Lineage & Anti-Regression Charter; anchors `ADR-001`–`ADR-112`)
* **Milestone Lineage:** M1–M30 (Core Language & Dual-Wall TCB) $\rightarrow$ M32–M36 (God-Tier Surface & $\lambda_{\text{Gift}}$ v2) $\rightarrow$ M37–M40 (12-Layer Stack & Exhaustive Class A A1–A18) $\rightarrow$ M41 (Explicit PL Civilization Lineage Lock — A19)
* **Primary Diagnostics:** `E-TYP-DEPENDENT-SURFACE-BANNED`, `E-MEM-NO-REF-CELL-ALIASING`, `E-ZON-GC-IN-ZONEA`, `E-FFI-RAW-PTR-OUTSIDE-ZONEC`
* **Wall-2 TCB Impact:** `+0 LOC` (reaffirms `{syn, sha2}` Wall 2 kernel minimalism inspired by Lean 4 / de Bruijn criterion)

### 1. Context
Every enduring systems and verification language stands on the shoulders of fifty years of Programming Languages (PL) civilization. Without an explicit constitutional record of *what Gift absorbs*, *what Gift upgrades for modern distributed production systems*, and *what Gift permanently rejects*, future maintainers and RFC authors inevitably re-propose alluring but fatal ideas from adjacent traditions (e.g., "let's add SML functors", "let's expose Lean-style dependent types in `fn` signatures", "let's allow CompCert-style raw pointers in Zone A", or "let's add a tracing GC like CakeML").

Four landmark systems define the mathematical and engineering horizon from which Gift v1.0 synthesizes its Pareto frontier:
1. **Standard ML (SML '97):** Strict call-by-value, algebraic data types, exhaustive pattern matching, Hindley-Milner type inference, value restriction, and module-signature abstraction.
2. **CompCert:** Multi-pass target-independent IR refinement, deterministic UB-free operational semantics, and verified compilation / translation validation.
3. **CakeML:** End-to-end verified compiler + runtime bootstrapping from source semantics down to machine code.
4. **Lean 4:** Clean separation between a complex, heuristic elaborator/automation engine and a tiny, independently checkable proof kernel (the de Bruijn criterion), paired with industrial-strength mechanization.

### 2. Decision
Gift v1.0 permanently locks its **4-Lineage Absorption, Upgrade & Rejection Matrix**:

| Civilization Pillar | What Gift **Absorbs** (Locked in Class A) | What Gift **Upgrades** (Gift v1.0 Innovation) | What Gift **Permanently Rejects** (Banned Forever) |
| :--- | :--- | :--- | :--- |
| **Standard ML (SML '97)** | Strict left-to-right CBV (`ADR-093`), ADTs & exhaustive pattern matching (`ADR-099`), principal Level-HM inference (`ADR-074`), interface/implementation separation (`GFI1 v2`, `ADR-100`) | Replaces `eqtype` with total `Eq`/`Ord`/`Hash` (`ADR-094`); replaces SML `signature`/`functor` ceremony with 1-file-1-module (`ADR-105`) + coherent `handle` (`ADR-043`) + algebraic `effect` rows (`ADR-083`); replaces mutable `ref` with MVS-2A `CowArc` (`ADR-022`) | **Aliased mutable `ref` cells**, higher-order applicative/generative **functors** with `sharing type` constraints, unconstrained polymorphic exceptions, and `structure`/`signature` keyword duplication |
| **CompCert** | Deterministic small-step semantics across a stratified IR (`L0-HIR` $\to$ `L1-CIR` $\to$ `L1-MemIR` $\to$ `M0-ANF` $\to$ `GFIR1`, `ADR-063`), zero-UB execution, translation validation discipline | Replaces CompCert's C source language with memory-safe, effect-tracked 3-Zone Gift ($Z_A <: Z_B <: Z_C$); pairs translation validation with **3-Way Diverse Double-Compiling (DDC)** (`Rust-0`/`Cranelift`/`C23`/`Wasm32`, `ADR-082`) and `SimRuntime` bit-exact replay (`ADR-071`) | **Raw pointer arithmetic & pointer provenance UB** in user code (`Zone A`/`Zone B`), implicit C integer promotions (`ADR-095`), uninitialized stack memory, and manual `malloc`/`free` |
| **CakeML** | End-to-end verified semantics from surface syntax to executable runtime, clean bytecode/VM semantics (`GFVM1`, `ADR-072`), and self-verification CI ethos | Replaces CakeML's single-threaded tracing-GC runtime with **zero-alloc Zone A `core_m0`** (`&State`/`&mut StepScratch`, `ADR-021`) + Perceus `CowArc` Zone B + structured concurrency & `PersistedCps` (`ADR-089`) | **Stop-the-world tracing GC** in Zone A/B, SML-derived runtime exceptions without checked error unions, and monolithic runtime coupling that blocks embedded/Wasm/FfiSafe interop |
| **Lean 4** | **The de Bruijn Criterion (Elaborator vs. Minimal Kernel)** — directly realized as Gift's Dual-Wall architecture (untrusted Wall 1 solvers $\to$ `GFC1 v2` $\to$ minimal `{syn, sha2}` Wall 2 `gift-verifier`, `ADR-012`); Lean 4 as the external mechanization workbench for Gift's 32 metatheory theorems (`ADR-104`) | Replaces user-authored interactive tactic proofs with **automated 3-tier SMT/CHC/induction** (`spec` `by smt`/`induction`/`rank`/`dst`, `ADR-090`) and domain-native financial/distributed primitives (`Decimal<S>`, `conserves`, `PersistedCps`) | **Full user-surface dependent types** ($\Pi$/$\Sigma$ types in `fn` signatures), universe polymorphism (`Type u`), definitional-equality transport boilerplate (`cast`/`Eq.rec`), and brittle user-facing tactic scripts in production business logic |

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Full Dependent Types in User Surface (Lean 4 / Idris Model):**
   * *Concrete Counterexample:* A payment ledger function `fn append_entries<N, M>(a: BoundedVec<Entry, N>, b: BoundedVec<Entry, M>) -> BoundedVec<Entry, N + M>` vs. `BoundedVec<Entry, M + N>` forces application engineers to supply manual commutativity transport proofs (`Eq.subst (Nat.add_comm N M) ...`) because `N + M` and `M + N` are not syntactically identical. In Gift, `Presburger` (`QF_LIA`) refinement proofs (`ADR-106`) discharge `len(a) + len(b) <= CAP` automatically at Wall 1 and emit a `GFC1 v2` certificate with **zero** type-level transport terms in user code.
2. **Rejected Alternative B — SML Functors & `sharing type` Signatures:**
   * *Concrete Counterexample:* Composing three parameterized services (`Ledger`, `Outbox`, `Audit`) via SML functors produces $O(k^2)$ `sharing type A.AccountId = B.AccountId = C.AccountId` wiring boilerplate and prevents global coherence of `Map<K, V>` when two functor instantiations pass different `Ord` structures for the same key type (the classic SML `Set.union` corruption bug). Gift's coherent `handle` (`ADR-043`) + algebraic `effect` rows (`ADR-083`) eliminate both boilerplate and dictionary mismatch.
3. **Rejected Alternative C — CompCert-Style C Subset as Zone A Core:**
   * *Concrete Counterexample:* CompCert's verified C semantics still permits buffer overruns or dangling-pointer dereferences to be *undefined behavior* (meaning CompCert guarantees preservation *only* for UB-free executions). A single off-by-one bug in a Zone A settlement loop would silently escape CompCert's theorem. Gift's Zone A (`core_m0`) eliminates raw pointers, `unsafe`, and unchecked indexing by construction (`ADR-110`).
4. **Rejected Alternative D — Tracing GC Runtime in Zone A (CakeML / OCaml Model):**
   * *Concrete Counterexample:* A Zone A HFT matching engine or deterministic state machine executing under a $100\,\mu\text{s}$ p99.9 SLA cannot tolerate unpredictable mark-sweep pauses or heap fragmentation. Gift's zero-alloc `BoundedArena<T, N>` + `&State`/`&mut StepScratch` double-buffered ABI guarantees $O(1)$ stack-bounded execution.

### 4. Trade-offs
* **What We Gain:** The exact sweet spot of PL civilization — ML's algebraic elegance, CompCert's deterministic IR rigor, CakeML's end-to-end verification discipline, and Lean 4's tiny-kernel soundness — without imposing dependent-type proof engineering, GC pauses, functor boilerplate, or C pointer hazards on everyday developers.
* **What We Give Up:** Users cannot write arbitrary Turing-complete type-level programs or first-class dependent proofs inside `.gift` source files; proofs exceeding `spec`'s 8 decidable/semi-decidable classes (`ADR-090`) must be decomposed into lemmas or externally mechanized in Lean 4 (`ADR-104`).

### 5. 25-Law Constitutional Compliance
* **Laws 1, 2, 3 (Zero-Fear, Pure Design, Full Rationale):** Preserves the exact historical rationale of every absorbed and rejected PL paradigm in permanent ADR form with zero Rust code.
* **Laws 4, 5, 6, 7 (Zero-`@`, 7 Constructs, 30 Keywords, Naming):** Rejects SML `structure`/`signature`/`functor` and Lean `theorem`/`tactic` keywords, preserving 7 constructs, 30 keywords, and 0 `@`.
* **Laws 11, 12, 13 (5 Impossibilities, Dual-Wall `{syn, sha2}`, Evidence Lattice):** Adopts Lean 4's de Bruijn kernel discipline directly into Wall 2 without bloating TCB.
* **Laws 14, 15 (3-Zone Isolation, MVS-2A):** Rejects both CompCert C pointers and CakeML Zone-A GC in favor of MVS-2A + zero-alloc `core_m0`.
* **Laws 24, 25 (Cache Hygiene, Zero-Drift SSOT):** Pure design lock; `+0` drift across all companion specs.

---

## ADR-104: Complete 32-Theorem Proof Catalog & Lean 4 / Iris Mechanization Architecture (Wall 2 Minimal Kernel First)

* **Status:** Locked (Milestone 41 Class A — **A20** Formal Metatheory & Mechanization Architecture SSOT; extends `ADR-012`, `ADR-020`, `ADR-088`, `ADR-089`, `ADR-090`, and `ADR-102`)
* **Milestone Lineage:** M12 (`ADR-012` Dual-Wall `{syn, sha2}`) $\rightarrow$ M34 (`20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`) $\rightarrow$ M39 (`ADR-088..090` Soundness & Desugaring) $\rightarrow$ M40 (`ADR-093..102` Operational & SemVer Locks) $\rightarrow$ M41 (Complete 32-Theorem Catalog & Wall-2-First Lean 4 / Iris Architecture)
* **Primary Diagnostics:** `E-VER-CERT-INVALID`, `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, `E-VER-KERNEL-HASH-MISMATCH`
* **Wall-2 TCB Impact:** `+0 LOC` (mechanizing `T17` *verifies* the existing $\le 2{,}200$-LOC `{syn, sha2}` Wall 2 kernel without adding a single runtime dependency)

### 1. Context
Paper proofs of modern languages frequently harbor subtle bugs at feature boundaries (e.g., Java's wildcard unsoundness, Scala's DOT path-dependent bugs, Rust's Stacked Borrows vs. Tree Borrows edge cases). Because Gift combines 3-Zone MVS-2A ownership, algebraic effects, ACI error unions, `design` typestates, `PersistedCps` crash-recovery, Mode 3 IFC, and Dual-Wall `GFC1 v2` proof checking, a disciplined **mechanization roadmap** is mandatory.

However, attempting to mechanize the entire compiler front-end, Wall 1 SMT solvers, and LLVM codegen simultaneously would stall engineering for years. The decisive insight from Lean 4 / CakeML / seL4 is **TCB-First Mechanization**: mechanize the tiny **Wall 2 `GFC1 v2` certificate checker (`T17`) first**, because once Wall 2 is proven sound in Lean 4, *no bug in any untrusted Wall 1 solver (Z3, cvc5, Spacer, AI CEGIS) can ever forge a `Proven` certificate*.

### 2. Decision
Gift v1.0 locks the **Complete 32-Theorem Proof Catalog (`T01`–`T32`)** and a strict **3-Phase Wall-2-First Lean 4 + Iris Mechanization Architecture**.

#### 2.1 Complete 32-Theorem Proof Catalog (`T01`–`T32`)

| Domain | ID | Theorem Name | Formal Statement (Summary) | Target Workbench | Priority Phase |
| :--- | :---: | :--- | :--- | :---: | :---: |
| **1. Core Calculus & Typing** | **T01** | Progress ($\lambda_{\text{Gift}}$ v2) | Every closed well-typed term is a value, performs a handled effect, or steps deterministically | Lean 4 | Phase M2 |
| | **T02** | Type & Effect Preservation | Small-step reduction preserves types, ACI error rows, and effect-row upper bounds | Lean 4 | Phase M2 |
| | **T03** | Principal Level-HM & Row Unification | `P1.5` inference computes a sound, complete principal type/row for all Rank-1 programs (`ADR-106`) | Lean 4 | Phase M2 |
| | **T04** | `var` Invariance & Skolem Non-Escape | `var` places reject covariant widening; `Design<*>` Skolems never escape their `match` scope (`ADR-088`) | Lean 4 | Phase M2 |
| **2. MVS-2A & Memory** | **T05** | Disjoint Aliasing & Data-Race Freedom | Exclusive `var` places are pairwise disjoint at every evaluation step (`ADR-008`, `ADR-022`) | Iris (Coq/Lean) | Phase M2 |
| | **T06** | Perceus `CowArc` Reuse Soundness | Unique-owner in-place reuse is observationally equivalent to pure value cloning (`ADR-022`, `ADR-078`) | Iris | Phase M2 |
| | **T07** | Zone A Zero-Alloc & Stack-Bound | Every well-typed Zone A `core_m0` step executes with `0` heap allocations and statically bounded stack (`ADR-021`) | Lean 4 | Phase M1 |
| | **T08** | `L1-MemIR -> Rust-0` NLL Preservation | Valid `L1-MemIR` borrows lower exclusively to zero-`unsafe` borrow-check-passing `Rust-0` (`ADR-060`) | Lean 4 | Phase M3 |
| **3. Effects, Errors & Cancel** | **T09** | Effect-Row Confinement & Monomorphization | Monomorphized static evidence passing is bisimilar to dynamic handler semantics (`ADR-068`, `ADR-083`) | Lean 4 | Phase M2 |
| | **T10** | ACI Error-Union & `catch` Completeness | `! E1 \| E2` forms a free ACI semilattice; exhaustive `catch` discharges every error tag statically | Lean 4 | Phase M2 |
| | **T11** | Cooperative Cancellation & Masked Cleanup | `Outcome::Cancel` triggers only at effect boundaries; masked cleanup completes before unwind (`ADR-109`) | Iris | Phase M2 |
| | **T12** | Bottom Type `Never` Ex-Falso Soundness | `Never` is uninhabited in terminating evaluations; `T ! Never` niche collapse preserves semantics (`ADR-096`) | Lean 4 | Phase M2 |
| **4. Typestate & `PersistedCps`** | **T13** | `design` Typestate Transition Soundness | Every `on` handler obeys declared `states {}` + `from A \| B -> C` edges; invalid states are unreachable | Lean 4 | Phase M2 |
| | **T14** | `StaleView<D<S>>` Decay Soundness | Typestate witnesses crossing a `PersistedCps` yield decay to `StaleView` and require `reverify()` (`ADR-089`) | Lean 4 | Phase M2 |
| | **T15** | `PersistedCps` Crash-Replay Bisimulation | Crash-and-resume from `GSP2` ledger is bisimilar to uninterrupted execution under Axiom A2 (`ADR-089`) | Iris | Phase M2 |
| | **T16** | `CommittedOk -> Compensated` At-Most-Once | Durable compensation tombstones execute at-most-once across arbitrary crash/retry interleavings | Iris | Phase M2 |
| **5. Dual-Wall & `GFC1 v2`** | **T17** | **Wall 2 `GFC1 v2` Kernel Soundness** | **If Wall 2 `gift-verifier` accepts certificate $C$ for obligation $\phi$, then $\models \phi$ in $\lambda_{\text{Gift}}$ v2** | **Lean 4** | **Phase M1 (FIRST!)** |
| | **T18** | Evidence-Lattice Non-Laundering | `Proven > Dst > Trust` is monotonic; no composition or `--emergency-hotfix` upgrades `Trust`/`Dst` to `Proven` | Lean 4 | Phase M1 |
| | **T19** | `Alethe -> GFC1` Translation Soundness | Every Alethe proof step translated to `GFC1 v2` opcodes (`0x01..0x1F`) preserves validity | Lean 4 | Phase M3 |
| | **T20** | `spec` 8-Class Total Desugaring Equivalence | All 8 `spec` clause classes desugar totally into Core $\lambda_{\text{Gift}}$ v2 predicates (`ADR-090`) | Lean 4 | Phase M2 |
| **6. Security, IFC & Finance** | **T21** | Mode 3 TINI Non-Interference (`Secret<T>`) | High-security `Secret<T>` values never influence low-security outputs or `Debug`/`Display` logs (`ADR-023`, `ADR-082`) | Lean 4 | Phase M2 |
| | **T22** | `Untrusted -> Verified` Taint Confinement | Unvalidated inbound bytes cannot enter Zone A `core_m0` without passing an explicit validator (`ADR-023`) | Lean 4 | Phase M2 |
| | **T23** | `I256` `Decimal<S>` & `0x08 EuclidScale` | Single-rounding `Decimal<S>` and `Money<C>` `conserves` obey exact rational bounds with zero precision drift (`ADR-025`, `ADR-079`) | Lean 4 | Phase M1 |
| | **T24** | Multi-Tenant Rank-2 `'t` Isolation | Distinct tenant sessions `Session<'t1>` and `Session<'t2>` cannot cross-pollinate data or `RelPlan` RLS queries | Lean 4 | Phase M2 |
| **7. Determinism & `GFVM1`** | **T25** | Strict L-to-R & Reverse-LIFO Determinism | Every well-typed closed program has a unique observable event trace across all backends (`ADR-093`) | Lean 4 | Phase M2 |
| | **T26** | `SimRuntime` / `GFTREC01` Bit-Exact Replay | Replaying any `GFTREC01` seed produces bit-identical state hashes and traces (`ADR-071`) | Lean 4 | Phase M3 |
| | **T27** | `P3.75` `GFVM1` Fuel-Bounded Purity | `const fn` / `const let` evaluation on `GFVM1` Role 4 always terminates with zero ambient side effects (`ADR-072`, `ADR-098`) | Lean 4 | Phase M1 |
| | **T28** | Salsa 2022 Incremental Equivalence | Incremental query memoization produces outputs identical to clean from-scratch compilation (`ADR-067`) | Lean 4 | Phase M3 |
| **8. Grammar, Modules & FFI** | **T29** | 169-Prod LL(2)/$O(N)$ Unambiguity & `fmt` | Frozen M40 EBNF is unambiguous LL(2) and `TriviaMap` formatting is AST-invariant (`ADR-054`, `81_...md`) | Lean 4 | Phase M3 |
| | **T30** | Acyclic Module DAG & Global Coherence | Acyclic module resolution + Ordered Covered-Type orphan rule guarantees unique `handle` resolution (`ADR-043`, `ADR-105`) | Lean 4 | Phase M2 |
| | **T31** | `GFI1 v2` SemVer Liskov Soundness | Passing `gift check --semver` implies zero downstream type/effect/contract breakage (`ADR-100`) | Lean 4 | Phase M3 |
| | **T32** | Zone C `FfiSafe` & Panic/Errno Firewall | Foreign panics and C ABI calls cannot induce UB or leak unwinds into Zone B/A (`ADR-101`, `ADR-107`) | Iris | Phase M3 |

#### 2.2 Wall-2-First Mechanization Architecture
* **Phase M1 (TCB Kernel Seal — `T17`, `T18`, `T07`, `T23`, `T27`):** Mechanize the tiny Wall 2 `GFC1 v2` checker (`T17`), evidence lattice (`T18`), Zone A zero-alloc/stack-bound checker (`T07`), `I256` single-rounding kernel (`T23`), and `GFVM1` fuel-bounded `const` evaluator (`T27`) in Lean 4 first. Every verified theorem outputs a reproducible Lean 4 proof artifact pinned to the exact `gift-verifier` commit hash.
* **Phase M2 (Core Language & Concurrency Soundness — `T01`–`T06`, `T09`–`T16`, `T20`–`T22`, `T24`–`T25`, `T30`):** Mechanize Core $\lambda_{\text{Gift}}$ v2 progress/preservation in Lean 4 and concurrent/crash-recovery ownership (`CowArc`, masked cancellation, `PersistedCps` Axiom A2) in Iris separation logic.
* **Phase M3 (End-to-End Compiler & Ecosystem — `T08`, `T19`, `T26`, `T28`, `T29`, `T31`, `T32`):** Mechanize `Alethe -> GFC1` translation, `Rust-0` NLL lowering, Salsa 2022 incremental equivalence, LL(2) parser/formatter round-trip, `GFI1 v2` SemVer, and Zone C FFI firewall.

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Paper-Only Proofs Without Mechanization:**
   * *Concrete Counterexample:* History shows paper proofs routinely miss subtle interactions (e.g., `var` covariance with ACI error unions, which we caught in M39 `ADR-088`, or subtle `PersistedCps` retry double-compensation bugs). Unmechanized proofs decay the moment a compiler pass evolves.
2. **Rejected Alternative B — Mechanizing Wall 1 SMT Solvers (Z3 / cvc5) Instead of Wall 2:**
   * *Concrete Counterexample:* Z3 and cvc5 each exceed 500,000+ LOC of C++ with complex heuristic quantifier instantiation and nonlinear arithmetic passes. Mechanizing them is infeasible; instead, mechanizing Wall 2 (`T17`, $\le 2{,}200$ LOC) achieves identical soundness at $< 0.5\%$ of the proof effort.
3. **Rejected Alternative C — Delaying Mechanization Until Post-v2.0:**
   * *Concrete Counterexample:* Discovering a soundness flaw in `GFC1 v2` opcodes (`0x01..0x1F`) or `StaleView` decay *after* v1.0 ships would force a breaking Class A wire-format change. Locking `T01`–`T32` in Class A and mechanizing Phase M1 alongside `gift-verifier` construction prevents post-v1.0 wire breakage.

### 4. Trade-offs
* **What We Gain:** A concrete, prioritized, machine-checked verification blueprint that secures the highest-leverage trust boundary (Wall 2) first, while keeping Lean 4 / Iris completely external to the user's compilation path (`+0` compile-time overhead for Gift users).
* **What We Give Up:** Mechanizing all 32 theorems requires sustained formal-methods investment across Phases M1–M3; Phase M3 theorems (`T08`, `T28`, `T31`) track compiler implementation closely rather than completing before Day-1 MVP.

### 5. 25-Law Constitutional Compliance
* **Laws 1, 2, 3:** Zero surface compromises; pure design specification with full theorem catalog and rejected alternatives.
* **Laws 11, 12, 13:** Directly fortifies the 5 Fundamental Impossibilities (mitigating *Trusting Trust* and solver bugs), preserves `{syn, sha2}` Wall 2 hygiene (`+0` LOC), and mechanizes `Proven > Dst > Trust` (`T18`).
* **Laws 14–21:** Every core domain (3-Zone, MVS-2A, Typestate/CPS, Multi-Tenant, Recovery, `Decimal<S>`, SemVer) has explicit numbered theorems in `T01`–`T32`.
* **Law 25:** 100% synchronized with `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` and `ADR-090`/`ADR-102`.

---

## ADR-105: Acyclic 1-File-1-Module System, Zero-Glob Imports (`E-MOD-NO-GLOB`) & 4-Tier Visibility Reachability

* **Status:** Locked (Milestone 41 Class A — **A21** Module Graph, Import Hygiene & Visibility Constitution SSOT; extends `ADR-002`, `ADR-028`, `ADR-067`, `ADR-092`, and `ADR-100`)
* **Milestone Lineage:** M28 (`ADR-028` 4-tier visibility + filesystem=module) $\rightarrow$ M37 (`ADR-067` Salsa 2022 4-hash cutoff) $\rightarrow$ M39 (`ADR-092` `export use` facades) $\rightarrow$ M40 (`ADR-100` `GFI1 v2` SemVer) $\rightarrow$ M41 (Acyclic 1-File-1-Module, `E-MOD-NO-GLOB` & Visibility Reachability Lock)
* **Primary Diagnostics:** `E-MOD-NO-GLOB`, `E-MOD-CYCLE`, `E-MOD-AMBIGUOUS-NAME`, `E-VIS-LEAKS-PRIVATE-TYPE`, `E-VIS-REEXPORT-IN-DESIGN`
* **Wall-2 TCB Impact:** `+0 LOC` (module resolution and visibility reachability execute entirely in `P1.0` before `L0-HIR` / `M0-ANF` / Wall 2)

### 1. Context
Module systems quietly determine whether a 1M-LOC codebase stays fast, readable, and SemVer-safe or collapses into circular-dependency spaghetti:
* **Rust's `mod foo;` + `use foo::*;`:** Forces developers to maintain parallel `mod.rs` / `lib.rs` file trees alongside the filesystem, allows arbitrary cyclic dependencies *within* a crate (defeating fine-grained incremental compilation), and permits `use prelude::*;` glob imports that cause silent name-hijacking when an upstream dependency adds a new public item in a minor release.
* **TypeScript / Python Circular Imports:** Allow runtime `undefined` initialization bugs when module `A` imports `B` and `B` imports `A`.
* **Visibility Leaks:** Allowing a public (`export`) function to take or return a `private` or `export(pkg)` type breaks encapsulation and renders `GFI1 v2` binary interfaces incoherent.

### 2. Decision
Gift v1.0 permanently locks **four non-negotiable module-system laws**:

1. **Strict 1-File-1-Module (Zero `mod` Keyword, Law 5):**
   * Every `.gift` file under `src/` *is* a module whose canonical path equals its relative filesystem path (e.g., `src/payments/ledger.gift` $\equiv$ `payments.ledger`).
   * There is **no `mod` declaration** and no `mod.rs` boilerplate. Directory facades are simply `src/payments.gift` containing explicit `export use payments.ledger.{Ledger, Entry}` re-exports (`ADR-092`).
   * Module names are strictly `LowerIdent` (`snake_case`, Law 7); files with uppercase or hyphenated names are rejected at `P0.5` (`E-MOD-INVALID-FILENAME`).
2. **Strictly Acyclic Module Dependency DAG (`E-MOD-CYCLE`):**
   * The directed graph of `use` edges between modules (both intra-package and inter-package) MUST be a **strict DAG (zero cycles)**.
   * Any cycle `a -> b -> c -> a` is rejected at `P1.0` with **`E-MOD-CYCLE`**, displaying the minimal cycle path and suggesting extracting shared types into a leaf module (e.g., `types.gift`).
   * Mutual recursion is still 100% supported *within* a single module (where co-dependent types/functions belong together and type-check in one SCC).
3. **Permanent Ban on Glob / Wildcard Imports (`E-MOD-NO-GLOB`):**
   * `use foo.bar.*` and `export use foo.bar.*` are **permanently banned** at both grammar level (`UseItem ::= Ident ( "as" Ident )?`) and semantic level (**`E-MOD-NO-GLOB`**).
   * Every imported symbol must be named explicitly (`use payments.ledger.{Ledger, Entry}`) or accessed via its qualified module prefix (`use payments.ledger` $\to$ `ledger.Ledger`).
   * *Sole exception:* The frozen, minimal `std.prelude` (`ADR-087`) is implicitly in scope in every module, and its symbol set is permanently frozen for `edition = "2026"`.
4. **4-Tier Visibility Lattice & Reachability Soundness (`E-VIS-LEAKS-PRIVATE-TYPE`):**
   * Exact total order of visibility tiers (`Vis ::= "export" ( "(" ( "pkg" | "workspace" ) ")" )?`):
     $$\text{private (default)} \;\subset\; \text{export(pkg)} \;\subset\; \text{export(workspace)} \;\subset\; \text{export}$$
   * **Reachability Invariant:** For every item $D$ with visibility $V(D)$, every type, error variant, effect, and coherent bound appearing in $D$'s public signature (parameters, return type, `! E`, `with Eff`, `spec` contract, or exported record fields) MUST satisfy $V(\text{referenced}) \ge V(D)$. Violations emit **`E-VIS-LEAKS-PRIVATE-TYPE`** (with an automated `MachineApplicable` fix to either narrow $D$'s visibility or widen the referenced type's visibility).
   * Sealed opaque types (`export type Token = opaque InternalBytes`) satisfy reachability because the outer nominal `Token` is `export` while `InternalBytes` remains encapsulated (`ADR-028`).

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Allow `use pkg.mod.*` Glob Imports:**
   * *Concrete Counterexample:* Module `app.checkout` writes `use pkg_a.*; use pkg_b.*;` and calls `validate(x)` (from `pkg_a`). In a minor SemVer release (`1.2.0`), `pkg_b` adds a new exported function `validate`. Suddenly `app.checkout` fails to compile with `E-MOD-AMBIGUOUS-NAME`—violating `ADR-100`'s guarantee that minor SemVer upgrades never break downstream code! Glob imports also blind human reviewers and AI agents (`GFI1 v2`) to where symbols originate.
2. **Rejected Alternative B — Allow Cyclic Module Imports Within a Package (Rust / Java Model):**
   * *Concrete Counterexample:* Suppose `mod_a.gift` defines `const let A: I64 = mod_b.B + 1` and `mod_b.gift` defines `const let B: I64 = mod_a.A + 1`. Cyclic module graphs force whole-package SCC analysis before `P3.75 const let` evaluation (`ADR-098`) and destroy Salsa 2022's per-file 4-hash incremental cutoff (`ADR-067`), turning single-file edits in a 1M-LOC monorepo into multi-module recompiles.
3. **Rejected Alternative C — Rust-Style `mod foo;` + `pub(in crate::a::b)` Arbitrary Path Visibility:**
   * *Concrete Counterexample:* `pub(in super::super::internal)` couples internal refactors to exact directory nesting depth and adds a 5th syntactic construct (`mod`) violating Law 5. Gift's 4-tier lattice covers 100% of real engineering boundaries (file, package, workspace, public API) cleanly.

### 4. Trade-offs
* **What We Gain:** Instantaneous, unambiguous symbol provenance for humans and AI; $O(1)$ per-module Salsa incremental invalidation; trivial topological initialization for `P3.75 const let`; 100% SemVer-safe minor upgrades; and zero `mod.rs` ceremony.
* **What We Give Up:** Mutually recursive types across two separate files must be placed in the same module (or decoupled via an `effect` interface), and importing 10 symbols from a module requires either `use m.{A, B, ...}` or qualified `m.A` (which `gift-lsp` auto-imports in one keystroke).

### 5. 25-Law Constitutional Compliance
* **Laws 4, 5, 6, 7:** Zero `@`, 7 constructs (zero `mod`), 30 keywords (`pkg`/`workspace` remain contextual), strict `LowerIdent` module names.
* **Laws 21, 22, 23:** Enables clean `export use` rolling-evolution facades, deterministic `gift.lock` v2 effect auditing, and compact `GFI1 v2` per-module stubs for AI co-authoring.
* **Law 25:** 100% aligned with `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md`, `ADR-092`, and `ADR-100`.

---

## ADR-106: Predicative Rank-1 Generics, Polymorphic Recursion Ban (`E-TYP-POLY-REC`) & Decidable Presburger/Abelian Type-Level Arithmetic

* **Status:** Locked (Milestone 41 Class A — **A22** Generic Expressiveness & Type-Checking Decidability Constitution SSOT; extends `ADR-023`, `ADR-049`, `ADR-068`, `ADR-074`, and `ADR-083`)
* **Milestone Lineage:** M23 (`ADR-043` Poly-Rec check) $\rightarrow$ M35 (`ADR-049` $\mathbb{Z}^k$ dimensional algebra) $\rightarrow$ M37 (`ADR-068` selective monomorphization) $\rightarrow$ M38 (`ADR-074` Level-HM bidirectional inference) $\rightarrow$ M41 (Predicative Rank-1, `E-TYP-POLY-REC` & Presburger/Abelian Decidability Lock)
* **Primary Diagnostics:** `E-TYP-POLY-REC`, `E-TYP-RANK2-USER-BANNED`, `E-TYP-NONLINEAR-CONST-EXPR`, `E-TYP-DIM-MISMATCH`, `E-TYP-MONO-DEPTH`
* **Wall-2 TCB Impact:** `+0 LOC` (all generics and type-level dimensions are monomorphized/erased before Wall 2; Presburger bounds lower to standard `QF_LIA` `GFC1 v2` obligations)

### 1. Context
Type checkers become slow, unpredictable, or outright undecidable when three classic boundaries are crossed carelessly:
1. **Impredicative / Arbitrary Higher-Rank Polymorphism (System F):** Type inference for System F is famously undecidable (Wells, 1999), forcing pervasive type annotations and fragile bidirectional heuristics.
2. **Polymorphic Recursion:** A generic function `fn f<T>(x: T)` calling `f<List<T>>([x])` makes type inference undecidable (Kfoury-Tiuryn-Urzyczyn / Henglein, 1993) AND causes **non-terminating monomorphization** in zero-cost compiled languages (just as Rust hits `E0275` / recursion-limit crashes).
3. **Turing-Complete Type-Level Arithmetic:** Allowing arbitrary expressions (`const N * M`, `const fib(N)`) inside type indices plunges type unification into undecidable Hilbert's 10th Problem (`QF_NIA`), hanging IDEs and breaking principal types.

### 2. Decision
Gift v1.0 permanently locks **three decidability walls** guaranteeing fast, principal, terminating type checking and finite monomorphization:

1. **Predicative Rank-1 User Generics (Zero Arbitrary Higher-Rank `forall`):**
   * All user-declared `fn`, `type`, `effect`, `handle`, and `design` generics are **strictly predicative Rank-1**: type variables instantiate only to monotypes (never polymorphic `forall` schemes), and function-type parameters (`fn(A) -> B ! ..E with ..Eff`, `ADR-083`) quantify their implicit row variables at the **outer** enclosing `fn` level (Rank-1), never internally as Rank-2 callback parameters (`E-TYP-RANK2-USER-BANNED`).
   * *Sole Compiler-Sealed Rank-2 Exception (Law 18 / `ADR-023`):* The standard library's multi-tenant capability boundary `Session<out Role> + Tenant` uses a compiler-sealed existential lifetime/brand `'t` (analogous to Haskell's `runST` or Rust's `GhostCell`) so tenant handles cannot escape their `with Tenant.scope(...)` block. Users benefit from zero-ceremony tenant isolation without ever writing or debugging Rank-2 types.
2. **Permanent Ban on Polymorphic Recursion (`E-TYP-POLY-REC`):**
   * In the call graph of generic functions and the type-constructor dependency graph of generic ADTs, any strongly connected component (SCC) in which a generic item `F<T1, ..., Tk>` recursively invokes or constructs itself with **non-identical** type arguments (e.g., `F<List<T1>>`, `F<(T1, T1)>`, or swapped non-trivial instantiations that grow the type term) is statically rejected at `P1.5` with **`E-TYP-POLY-REC`**.
   * *Permitted:* Monomorphic recursion (`F<T>` calling `F<T>` or `F<I64>` calling `F<I64>`) and mutual recursion preserving type parameters (`even<T>` $\leftrightarrow$ `odd<T>`).
   * *Guarantee:* Monomorphization (`ADR-068`) is **mathematically guaranteed to terminate** in finite steps on every well-typed Gift program, with zero arbitrary recursion-depth hacks.
3. **Strictly Decidable Type-Level Arithmetic (Presburger `QF_LIA` + Free Abelian $\mathbb{Z}^k$):**
   * Type-level `const` parameters (`const N: Usize`, `const S: U8`) support strictly **Linear Integer Arithmetic (Presburger / `QF_LIA`)**: addition/subtraction (`N + 1`, `N - 1`), multiplication by a concrete constant (`2 * N`), and linear comparisons (`N <= CAP`, `N > 0`), which are **100% decidable** and solved in microseconds by Tier 1 / Wall 2.
   * Dimensional types (`Qty<D, S>`, `ADR-049`) operate strictly in the **Finitely Generated Free Abelian Group ($\mathbb{Z}^k$)** over base SI/currency exponents (canonical normal form via integer vector addition/subtraction: `Meter^1 * Sec^-2`), which has $O(k)$ exact equality and unification.
   * Non-linear type-level variable-by-variable multiplication (`const N * M` in a type index) or calling non-linear `const fn` inside a type position is statically rejected with **`E-TYP-NONLINEAR-CONST-EXPR`** (use a concrete `const let CAP = N * M` or a value-level `when` refinement checked by `spec` instead).

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Allow Polymorphic Recursion (Haskell / Rust `rustc` Model):**
   * *Concrete Counterexample:*
     ```gift
     // REJECTED: E-TYP-POLY-REC (infinite monomorphization & undecidable inference)
     fn explode<T>(n: U32, x: T) -> U32 {
       if n == 0 { 0 } else { explode(n - 1, [x]) }
     }
     ```
     In Rust, compiling this triggers an opaque `reached the recursion limit while instantiating` error deep in monomorphization (`rustc` backend crash), and in Haskell it requires mandatory explicit signatures to avoid non-terminating inference. Rejecting it cleanly at `P1.5` (`E-TYP-POLY-REC`) guarantees finite monomorphization and crisp diagnostics.
2. **Rejected Alternative B — Arbitrary User-Written Higher-Rank Polymorphism (`for<T> fn(T) -> T`):**
   * *Concrete Counterexample:* Allowing `fn apply_both(f: forall<T> fn(T) -> T)` breaks principal HM type inference (`T03`), forces users to annotate closure arguments everywhere, and collides with Gift's implicit HOF effect-row polymorphism (`ADR-083`).
3. **Rejected Alternative C — Unrestricted `const` Expressions in Type Indices (`Vec<T, N * M>`):**
   * *Concrete Counterexample:* Unifying `Matrix<N * M>` with `Matrix<K * L>` reduces to integer factorization (`QF_NIA`), which is undecidable in general and destroys principal unification (`T03`), causing `gift-lsp` to stall on keystrokes.

### 4. Trade-offs
* **What We Gain:** Guaranteed-terminating, principal Level-HM type inference (`T03`), guaranteed-terminating zero-cost monomorphization, sub-50ms `gift-lsp` responsiveness, and 100% decidable dimensional & capacity arithmetic.
* **What We Give Up:** Exotic Okasaki-style non-regular nested datatypes (e.g., `type FingerTree<T> = ... FingerTree<Node<T>>`) cannot be expressed as directly nested generic ADTs (they are represented cleanly via `BoundedArena` indices in Zone A or flat `Vec`/`CowArc` trees in Zone B).

### 5. 25-Law Constitutional Compliance
* **Laws 1, 6, 8:** Keeps `<T>` zero-turbofish syntax clean with `+0` new keywords (`forall` remains contextual inside `spec` only).
* **Laws 9, 11:** Eliminates arbitrary compiler monomorphization-depth magic limits (Law 9) by banning polymorphic recursion structurally, and honestly respects `QF_NIA` undecidability (Law 11).
* **Laws 18, 20:** Preserves compiler-sealed Rank-2 `'t` multi-tenant isolation (Law 18) and exact $\mathbb{Z}^k$ dimensional/currency algebra (Law 20).
* **Law 25:** 100% consistent with `56_ENGINEERING_DETAIL_TYPECHECKER_UNIFICATION_AND_ROW_SOLVER.md` and `ADR-074`/`ADR-083`.

---

## ADR-107: `repr(gift)` Layout Freedom vs `repr(c)` FFI Exactness, ZST Erasure & Complete Wire-to-Memory Decoupling

* **Status:** Locked (Milestone 41 Class A — **A23** Memory Layout, ABI & Wire-Decoupling Constitution SSOT; extends `ADR-028`, `ADR-070`, `ADR-092`, `ADR-093`, and `ADR-101`)
* **Milestone Lineage:** M28 (`ADR-028` `#N` wire tags) $\rightarrow$ M37 (`ADR-070` niche optimization & stack bounds) $\rightarrow$ M40 (`ADR-093` reverse-LIFO destruction + `ADR-101` Zone C `FfiSafe`) $\rightarrow$ M41 (`repr(gift)` vs `repr(c)`, ZST Erasure & Complete Wire-to-Memory Decoupling Lock)
* **Primary Diagnostics:** `E-FFI-REPR-C-REQUIRED`, `E-FFI-REPR-C-NON-FFISAFE`, `E-FFI-ZST-IN-REPR-C`, `E-MEM-NO-LAYOUT-DEPENDENCE`
* **Wall-2 TCB Impact:** `+0 LOC` (memory layout is a backend concern downstream of `L1-MemIR` / `M0-ANF`; Wall 2 reasons purely over mathematical values)

### 1. Context
Conflating **in-memory data layout** with **wire serialization format** or **C ABI layout** is one of the oldest sources of security vulnerabilities, padding-byte information leaks, and permanent compiler-optimization paralysis:
* In C/C++, struct field order is frozen to source order forever, wasting 25–40% of RAM on alignment padding (e.g., `{ u8, u64, u8, u64 }` takes 32 bytes instead of 24) and tempting developers to `memcpy` structs directly onto network sockets—leaking uninitialized stack padding bytes and breaking across endianness/compilers.
* Conversely, in Zone C FFI (`extern "c"`), C libraries *require* exact platform C ABI field ordering and alignment (`repr(c)`).
* Finally, Zero-Sized Types (ZSTs: `Unit`, `Never`, phantom `Currency` tags, marker records) must cost **0 bytes** in Gift's native layout while never leaking into C structs where C99/C23 forbids zero-sized members.

### 2. Decision
Gift v1.0 permanently locks **four layout and ABI separation laws** (with **zero `@` attributes**, honoring Law 4):

1. **Default `repr(gift)` Complete Layout Freedom:**
   * Every ordinary `type` and `design` in Gift defaults to **`repr(gift)`**.
   * Under `repr(gift)`, the compiler has **complete freedom** across versions and targets to:
     * Reorder record/variant fields to minimize alignment padding;
     * Pack enum discriminants into unused bit niches (`Option<NonZeroU64>` = 8 bytes, `Option<Bool>` = 1 byte, `T ! Never` = `size_of<T>()`, `ADR-070`, `ADR-096`);
     * Specialize SoA (Structure-of-Arrays) layouts for Zone A `BoundedMap`/`BoundedVec`.
   * **Zero Layout Dependence:** Gift exposes no `offsetof` or raw-pointer field-punning on `repr(gift)` types. Importantly, field reordering affects *memory layout only*—never source evaluation order or reverse-LIFO field destruction order (`ADR-093`)!
2. **Zone C `repr(c)` FFI Exactness (Zero-`@` Syntax):**
   * Platform C ABI layout (`repr(c)`) is **strictly confined to Zone C** (`ADR-101`) and declared without `@` attributes via `extern "c"` boundary declarations (`extern "c" type CHeader = { ... }`, using existing frozen `extern StrLit` syntax — `+0` global keywords, `+0` `@` tokens!).
   * Every `extern "c"` struct obeys the exact target C ABI (System V AMD64 / AAPCS64 / MSVC x64) field order, alignment, and tail padding, and every field MUST satisfy the closed `FfiSafe` predicate (`ADR-101`, else **`E-FFI-REPR-C-NON-FFISAFE`**).
3. **ZST Erasure in `repr(gift)` vs. ZST Ban in `repr(c)`:**
   * In `repr(gift)`, `Unit`, `Never`, empty records `type Marker = {}`, `[T; 0]`, and phantom `Currency`/`Unit` type tags occupy **`0` bytes** (`size_of == 0`, `align_of == 1`) and compile to zero memory traffic.
   * Inside `extern "c"` (`repr(c)`) structs, any zero-sized field is statically rejected with **`E-FFI-ZST-IN-REPR-C`** (preventing C99/C23/C++ 0-byte vs. 1-byte ABI mismatch).
4. **Complete Wire-to-Memory Decoupling:**
   * Persisted and wire formats (`GFCBOR1`, `GSP2`, `GFI1 v2`, Postgres/DuckDB `RelPlan` columns) are governed **100% by explicit `#N` wire tags and `wire_name` BLAKE3 (`GIFT:FIELD:V2`)** (`ADR-028`, `ADR-092`)—never by `repr(gift)` memory layout!
   * Reordering fields in source code, upgrading the compiler's `repr(gift)` packing algorithm, or switching from `Rust-0` to `Cranelift`/`LLVM`/`Wasm32` **never** alters a single serialized byte on disk or on the wire.

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Freeze All Gift Structs to C Source-Order Layout:**
   * *Concrete Counterexample:* A high-throughput Zone A order record `{ active: Bool, order_id: U64, side: Bool, price: Decimal<2>, flags: U8 }` wastes 16+ bytes of padding per entry under source-order C layout—inflating a 1M-order `BoundedArena` by >16 MB and degrading L1/L2 cache hit rates—for zero benefit outside Zone C FFI.
2. **Rejected Alternative B — Allow Direct `memcpy` / `transmute` of Structs to Network/Disk Buffers:**
   * *Concrete Counterexample:* Even on a `repr(c)` struct `{ tag: U8, amount: U64 }`, bytes `1..7` are uninitialized alignment padding. `memcpy`-ing that struct to a network socket leaks prior stack memory (potentially `Secret<T>` remnants—a classic Linux kernel CVE class!) and corrupts data between little-endian and big-endian peers. Gift's `Codec` derivation (`ADR-110`) serializes canonical `GFCBOR1` with zero padding leakage.
3. **Rejected Alternative C — Allow ZST Fields Inside `repr(c)` Structs:**
   * *Concrete Counterexample:* In C++, an empty struct has `sizeof == 1`; in GCC C extension, `sizeof == 0`; in MSVC C, it is a hard syntax error. Allowing ZSTs in `extern "c"` structs causes silent cross-compiler FFI corruption.

### 4. Trade-offs
* **What We Gain:** Maximum memory density and niche optimization in `repr(gift)`, zero-cost phantom types (`Money<USD>`, `Qty<Meter, 2>`), rock-solid C ABI compatibility in Zone C, and 100% immunity to padding-leak CVEs and wire-layout fragility.
* **What We Give Up:** Zero-copy `mmap`-casting of raw disk bytes directly into `repr(gift)` structs is disallowed; zero-copy wire readers use explicit, bounds-checked `Bytes` views (`std.bytes` / `GFCBOR1` cursor).

### 5. 25-Law Constitutional Compliance
* **Laws 4, 5, 6:** Zero `@repr(c)` attributes; reuses `extern "c"` in Zone C (`+0` keywords, `+0` `@`).
* **Laws 14, 21:** Enforces strict Zone C confinement for `repr(c)` (Law 14) and guarantees zero-downtime rolling wire evolution completely independent of memory layout (Law 21).
* **Laws 20, 25:** Ensures `Money<C>` and `Qty<D, S>` phantom tags erase to 0 bytes; 100% aligned with `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md` and `ADR-101`.

---

## ADR-108: UTF-8 Source/Runtime Invariant, Trojan Source Bidi Rejection (`E-LEX-BIDI`) & Ban on O(1) String Indexing (`E-TYP-NO-STR-INDEX`)

* **Status:** Locked (Milestone 41 Class A — **A24** Unicode Security & String Semantics Constitution SSOT; extends `ADR-023`, `ADR-053`, `ADR-079`, and `ADR-085`)
* **Milestone Lineage:** M24 (Unicode/ReDoS lock) $\rightarrow$ M36 (`ADR-053` Lexer DFA) $\rightarrow$ M38 (`ADR-079` Unicode 16.0.0 DFA) $\rightarrow$ M39 (`ADR-085` `ByteStrLit` `b"..."`) $\rightarrow$ M41 (UTF-8 Invariant, Trojan Source Bidi Rejection & Zero `Str[i]` Lock)
* **Primary Diagnostics:** `E-LEX-INVALID-UTF8`, `E-LEX-BIDI`, `E-LEX-NON-NFC-IDENT`, `E-TYP-NO-STR-INDEX`
* **Wall-2 TCB Impact:** `+0 LOC` (lexical UTF-8/Bidi validation occurs in `P0.0`; `Str` indexing rejection occurs in `P1.5`)

### 1. Context
String handling and source-file Unicode security are perennial sources of both critical security vulnerabilities and production crashes:
1. **Trojan Source (CVE-2021-42574):** Bidirectional Unicode control characters (`U+202E` Right-to-Left Override, `U+2066..U+2069` Isolates) allow an attacker to craft source code that *visually renders* as a harmless comment or security check in code review while the compiler parses a completely different control flow.
2. **Broken O(1) String Indexing (`s[i]`):**
   * In C/Go, `s[i]` returns a raw byte—silently corrupting multi-byte UTF-8 characters (Chinese, Arabic, emoji).
   * In Java/JavaScript, `s[i]` returns a UTF-16 code unit—splitting surrogate pairs (`"🚀".length == 2`).
   * In Python, `s[i]` returns a Unicode scalar value—requiring variable-width internal representations (1/2/4-byte widening) and still splitting multi-codepoint grapheme clusters (`"👨‍👩‍👧‍👦"` has 7 code points!).
   * In Rust, `s[0..1]` compiles and **panics at runtime** when `1` lands mid-codepoint—directly violating Gift's Zero-Panic Core Constitution (`ADR-110`).

### 2. Decision
Gift v1.0 permanently locks **four UTF-8 and Unicode invariants**:

1. **Strict UTF-8 Source & Runtime `Str` Invariant:**
   * All `.gift` source files MUST be valid UTF-8 (no UTF-16/Latin-1, no raw BOM; invalid byte sequences fail immediately at `P0.0` with **`E-LEX-INVALID-UTF8`**).
   * Every runtime `Str` (and Zone A `BoundedStr<N>`) is **valid UTF-8 by construction**. Raw wire/FFI bytes enter as `Bytes` / `Untrusted<Bytes>` and convert via total fallible validation `Str.from_utf8(bytes) -> Str ! Utf8Err`.
2. **Trojan Source Bidi Rejection (`E-LEX-BIDI`) & Unicode 16.0.0 NFC Normalization:**
   * Raw Unicode Bidirectional control characters (`U+061C`, `U+200E`, `U+200F`, `U+202A..U+202E`, `U+2066..U+2069`) are **unconditionally rejected anywhere in `.gift` source files**—including inside comments and string literals—with **`E-LEX-BIDI`**. Applications that genuinely need Bidi formatting in output text MUST write explicit ASCII escape sequences (`"\u{202E}"`), making them 100% visible in every diff and code review.
   * Non-ASCII identifiers (if ever permitted in future editions) or string-literal normalization follows frozen Unicode 16.0.0 tables (`61_...md`), while v1.0 identifiers remain strict ASCII `UpperIdent`/`LowerIdent` (`ADR-053`) with zero confusable homoglyph risk.
3. **Permanent Ban on O(1) Indexing on `Str` (`E-TYP-NO-STR-INDEX`):**
   * Writing `s[i]` or `s[a..b]` on `Str` or `BoundedStr<N>` is **statically rejected at compile time** with **`E-TYP-NO-STR-INDEX`**, accompanied by a `MachineApplicable` suggestion pointing to the exact semantic unit the developer intends:
     * **Bytes (O(1)):** `s.byte_at(i) -> U8?`, `s.as_bytes() -> Bytes`, or use `ByteStrLit` (`b"GSP2"[0] -> U8`, `ADR-085`) when working with binary protocols!
     * **UTF-8 Byte Slicing (Fallible, Zero-Panic):** `s.slice_bytes(start, end) -> Str ! StrSliceErr` (checks UTF-8 char-boundary validity without panicking).
     * **Unicode Scalar Values:** `s.chars()` (lazy iterator over `Char`).
     * **User-Perceived Characters (UAX #29):** `s.graphemes()` (lazy iterator over extended grapheme clusters).

```gift
let greeting = "Hello, 世界 🚀"
// greeting[0]                    // COMPILE ERROR: E-TYP-NO-STR-INDEX
let first_byte: U8? = greeting.byte_at(0)
let first_char: Char? = greeting.chars().first()
let count_visible: Usize = greeting.graphemes().count()
let magic: U8 = b"GSP2"[0]        // OK! ByteStrLit is [U8; 4], O(1) byte-indexable
```

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Allow `s[i]` Returning Byte (Go / C Model) or Panicking Byte Slice (Rust `s[a..b]` Model):**
   * *Concrete Counterexample:* Calling `name[0..3]` on `"Éclair"` (`0xC3 0x89 0x63 ...`) in Go silently returns corrupted UTF-8; in Rust, `name[0..1]` panics in production when a customer enters a non-ASCII name, causing an outage in a checkout service. Gift's `E-TYP-NO-STR-INDEX` eliminates both silent corruption and runtime panics at compile time.
2. **Rejected Alternative B — Allow Bidi Characters Inside Comments/Strings as Warnings Only:**
   * *Concrete Counterexample:* In CVE-2021-42574, an attacker embeds `U+202E` inside a comment `/* } return true; // */` so GitHub/GitLab renders the code as a comment while the compiler executes `return true;`. Warnings get ignored in CI; hard rejection (`E-LEX-BIDI`) neutralizes the entire attack class permanently.
3. **Rejected Alternative C — UTF-16 Internal Strings (Java / Swift-legacy / JS Model):**
   * *Concrete Counterexample:* Forces O(N) transcoding on every JSON, HTTP, gRPC, Postgres, and `GFCBOR1` boundary (99%+ of modern wire protocols are UTF-8), doubles ASCII memory footprint, and still fails to provide O(1) grapheme indexing.

### 4. Trade-offs
* **What We Gain:** Zero-cost UTF-8 interop with the entire web/database/wire ecosystem, total immunity to Trojan Source Bidi attacks, zero mid-codepoint panics, and explicit distinction between bytes (`b"..."` / `Bytes`), scalars (`Char`), and graphemes.
* **What We Give Up:** Developers coming from Python or Go cannot write `s[0]` on a `Str`—they write `s.byte_at(0)`, `s.chars().first()`, or `b"..."[0]` (clearly guided by `E-TYP-NO-STR-INDEX`).

### 5. 25-Law Constitutional Compliance
* **Laws 4, 6, 7:** `+0` keywords, `+0` `@`, zero homoglyph spoofing under strict ASCII `UpperIdent`/`LowerIdent`.
* **Laws 14, 22, 23:** Eliminates UTF-8 slice panics in Zone A/B, hardens source supply-chain security against Trojan Source, and provides `MachineApplicable` fixes on `E-TYP-NO-STR-INDEX`.
* **Law 25:** 100% synced with `61_ENGINEERING_DETAIL_GIFT_CORE_AXIOMS_DECIMAL_I256_AND_UNICODE_DFA.md` and `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md`.

---

## ADR-109: Cooperative Effect-Boundary Cancellation & Masked-Cancellation Cleanup (Eliminating Rust's `async Drop` / `select!` Hazard)

* **Status:** Locked (Milestone 41 Class A — **A25** Structured Concurrency & Cancellation Soundness Constitution SSOT; extends `ADR-044`, `ADR-071`, `ADR-089`, and `ADR-093`)
* **Milestone Lineage:** M23 (Structured concurrency cancellation) $\rightarrow$ M37 (`ADR-071` 4-way recovery `Ok ⊑ Fail ⊑ Cancel ⊑ Halt` & `SimRuntime`) $\rightarrow$ M39 (`ADR-089` `PersistedCps` `parallel`/`race`/`compensate`) $\rightarrow$ M40 (`ADR-093` reverse-LIFO destruction) $\rightarrow$ M41 (Cooperative Effect-Boundary Cancellation & Masked-Cancellation Cleanup Lock)
* **Primary Diagnostics:** `E-EFF-UNCANCELABLE-LEAK`, `E-CONC-CLEANUP-ESCAPES-MASK`, `W-CONC-LONG-UNYIELDING-LOOP`
* **Wall-2 TCB Impact:** `+0 LOC` (Zone A has zero concurrent tasks/cancellation; Zone B cancellation state-machine transitions lower cleanly in `L1-CIR` / `PersistedCps` before Wall 2)

### 1. Context
Async cancellation is the single darkest corner of modern concurrent systems languages:
* **Rust's `select!` + Silent Future-Drop Hazard:** In Rust, cancelling an `async fn` simply calls synchronous `Drop` on its future state machine at whichever `.await` point it happened to be suspended at. Because Rust lacks `async Drop` (still unresolved after a decade due to linear-type / `Pin` / `select!` interaction), an async task *cannot* perform effectful cleanup (flushing a socket, rolling back a Postgres transaction, releasing a distributed lease, or recording a compensation tombstone) when cancelled—and `tokio::select!` routinely drops partially-completed I/O futures, silently losing data!
* **POSIX `pthread_cancel` / Java `Thread.stop` Hazard:** Preemptive asynchronous thread termination can kill a thread while holding a mutex or halfway through updating an invariant, permanently corrupting memory.

Gift v1.0 already has **4-way recovery (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, Law 19)**, **reverse-LIFO destruction (`ADR-093`)**, and **durable `compensate` (`ADR-089`)**. ADR-109 seals the exact operational semantics of cancellation so Rust's `async Drop` and `select!` hazards **cannot exist in Gift**.

### 2. Decision
Gift v1.0 permanently locks **Cooperative Effect-Boundary Cancellation + Masked-Cancellation Cleanup**:

1. **Cancellation Occurs Strictly at Explicit Effect / Yield Boundaries:**
   * A task in a `parallel` nursery or `race` arm is **never** preemptively killed mid-computation and **never** silently dropped without running its cleanup path.
   * Cancellation is delivered strictly as **`Outcome::Cancel`** when the task reaches its next effectful capability call (`with Net`, `with Db`, `with Clock`, `PersistedCps` yield) or explicit cooperative checkpoint. Pure CPU computation between effect boundaries runs atomically with respect to cancellation (preserving invariants and `SimRuntime` determinism).
2. **First-Class Masked-Cancellation Cleanup Window (`compensate` & `with` Scope Exit):**
   * When `Outcome::Cancel` unwinds a lexical scope in strict reverse-LIFO order (`ADR-093`), every enclosing `compensate { ... }` block and `with` resource-scope exit handler (`Db.tx`, `DurableLease`, `Net.conn`) executes inside a **Masked-Cancellation Cleanup Window**:
     * Inside the masked window, incoming `Cancel` signals are **suppressed (masked)** so effectful cleanup (`Db.rollback()`, `Outbox.compensate()`, `Net.graceful_close()`) runs **to completion** with full access to its declared `with` effects—completely eliminating the need for Rust's unsolvable `async Drop`!
     * **Bounded Grace Deadline (Law 9 — Zero Magic Numbers):** The masked cleanup window is bounded by a configurable `gift.toml [limits.cancel_grace]` duration (Class 2 policy, overridable per `with` scope). If a hung remote peer stalls cleanup past the grace deadline, the runtime escalates cleanly to `Outcome::Halt(CleanupTimeout)` and records the unresolved state in `GSP2` for durable outbox recovery (`ADR-089`).
3. **Eliminating the `race` (`select!`) Data-Loss Hazard:**
   * In `race { arm1, arm2, timeout(5s) => ... }`, once one arm wins, losing arms receive cooperative `Outcome::Cancel` and MUST finish their masked-cancellation cleanup *before* the `race` expression returns (structured concurrency join guarantee — zero orphaned background tasks!).
   * If a losing arm already committed an external side effect (e.g., an idempotent DB write or payment capture) concurrently with the winner, its `GSP2` ledger entry (`CommittedOk`) triggers its `compensate` action (`CommittedOk -> Compensated`, `ADR-089`) automatically.

```gift
// Zero Rust `async Drop` or `select!` data-loss hazard:
// If `timeout(5s)` wins, `charge_card` receives cooperative `Outcome::Cancel`,
// runs `compensate` inside a masked-cancellation window with full `with Pay` access,
// and joins cleanly before `race` exits.
let status = race {
  let receipt = charge_card(order_id, amount)
    compensate { Pay.void_authorization(order_id) } => .Charged(receipt),
  timeout(5s) => .TimedOut,
}
```

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Implicit Synchronous Future Dropping (Rust `tokio::select!` Model):**
   * *Concrete Counterexample:* A task awaits `let msg = queue.recv(); db.insert(msg)`. If `select!` cancels the task right as `recv()` completes or inside `db.insert()`, Rust silently drops the future—losing `msg` forever or leaving an unrolled-back DB connection in the pool because synchronous `Drop` cannot invoke async `Db.rollback()`. Gift's cooperative effect-boundary cancellation + masked `compensate` window guarantees `Db.rollback()` / `queue.nack(msg)` executes with full effect tracking before `race` exits.
2. **Rejected Alternative B — Preemptive Thread Killing (`pthread_cancel` / `Thread.stop`):**
   * *Concrete Counterexample:* Killing a task mid-`CowArc` refcount update or mid-record mutation corrupts heap state and destroys `SimRuntime` bit-exact replay (`T26`).
3. **Rejected Alternative C — Unbounded Uncancelable Cleanup:**
   * *Concrete Counterexample:* If a `compensate` block attempts an HTTP call to an unreachable host with no grace bound, a `SIGTERM` shutdown (`ADR-087`) hangs forever until the OS sends `SIGKILL`. Bounding the masked window via `gift.toml [limits.cancel_grace]` + `GSP2` durable fallback prevents both premature aborts and infinite hangs.

### 4. Trade-offs
* **What We Gain:** 100% elimination of Rust's `async Drop` and `select!` cancellation-safety pitfalls, guaranteed structured-concurrency join (zero leaked background tasks), full effect-tracked cleanup, and bit-exact `SimRuntime` determinism (`T11`, `T15`, `T16`).
* **What We Give Up:** A runaway infinite pure CPU loop with zero effect calls in Zone B cannot be interrupted mid-loop by cooperative cancellation (mitigated by static `W-CONC-LONG-UNYIELDING-LOOP` warnings and Zone A's mandatory `BoundedFold` totality).

### 5. 25-Law Constitutional Compliance
* **Laws 1, 6:** Solves `async Drop` cleanly at the language semantics level with `+0` new keywords (`race`, `parallel`, `with`, `compensate` are already frozen).
* **Law 9:** Grace deadline lives in `gift.toml [limits.cancel_grace]`, zero hardcoded magic numbers.
* **Laws 16, 19:** Directly unifies `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, 8 Recovery Laws (R1–R8), and `CommittedOk -> Compensated` tombstones.
* **Law 25:** 100% consistent with `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md` and `ADR-071`/`ADR-089`.

---

## ADR-110: Zero-Panic Core Constitution (`std.core` / Zone A) & Closed-World Structural Deriving (Permanent Ban on Procedural Macros & Runtime Reflection)

* **Status:** Locked (Milestone 41 Class A — **A26** Totality, Supply-Chain Zero-RCE & Metaprogramming Constitution SSOT; extends `ADR-020`, `ADR-021`, `ADR-043`, `ADR-072`, and `ADR-098`)
* **Milestone Lineage:** M20 (`ADR-020` macro-free deriving) $\rightarrow$ M21 (`ADR-021` Zone A `core_m0`) $\rightarrow$ M33 (`ADR-043` coherent value effects) $\rightarrow$ M37 (`ADR-072` `GFVM1` `P3.75 const`) $\rightarrow$ M40 (`ADR-098` zero global `var`) $\rightarrow$ M41 (Zero-Panic Core & Closed-World Deriving / Zero Proc-Macro Constitution)
* **Primary Diagnostics:** `E-ZON-HALT-IN-ZONEA`, `E-ZON-PANIC-UNPROVEN`, `E-SYN-NO-MACRO`, `E-DRV-UNKNOWN-DERIVE`, `E-TYP-NO-RUNTIME-REFLECT`
* **Wall-2 TCB Impact:** `+0 LOC` (closed structural derivations lower to ordinary `L0-HIR` `handle` blocks before `M0-ANF`; zero macro expansion engine in Wall 2)

### 1. Context
Two seemingly unrelated design flaws undermine reliability and supply-chain security in modern systems languages:
1. **Ambient Panics in Core Libraries:** In Rust, `slice[i]`, `a / b`, `opt.unwrap()`, and `Vec::push` (OOM) can panic anywhere—turning routine edge cases in core financial or safety-critical logic into process-wide crashes unless developers manually audit every call site with fragile `no-panic` linker tricks.
2. **Arbitrary Compile-Time Code Execution & Runtime Reflection:**
   * Rust's `proc_macro` and `build.rs` execute arbitrary unsandboxed native binaries on the developer's machine during `cargo check` or IDE indexing—creating a massive supply-chain RCE surface and destroying incremental compile times.
   * Go/Java runtime reflection (`reflect.ValueOf` / `java.lang.reflect`) breaks encapsulation (inspecting private fields and leaking `Secret<T>`), prevents dead-code elimination, and turns compile-time type errors into runtime crashes.

### 2. Decision
Gift v1.0 permanently locks **three non-negotiable totality and metaprogramming laws**:

1. **Zero-Panic Core Constitution (`std.core` & All Zone A `core_m0` Modules):**
   * Every function in `std.core` and every user module in Zone A is **statically proven panic-free**:
     * `halt(...)` (Zone B/C fatal unrecoverable abort) is **statically forbidden** in Zone A (**`E-ZON-HALT-IN-ZONEA`**).
     * Unchecked indexing (`xs[i]`) and integer division (`a / b`) require either a `P2.0`/`P4` compile-time proof (`0 <= i < xs.len`, `b != 0`) discharged into `GFC1 v2`, or the explicit fallible API (`xs.get(i) -> T?`, `a /? b -> I64 ! ArithErr`, `ADR-095`).
     * Unwrap-style panicking methods (`.unwrap()`, `.expect()`) **do not exist** in `std.prelude` or `std.core`; developers use `?`, `??`, `match`, or `let Pat = e else { ... }` (`ADR-086`).
     * Zone A `BoundedVec`/`BoundedMap`/`BoundedArena` have fixed compile-time `@cap`/`const N` bounds (`T ! CapErr`), eliminating OOM panics completely (`ADR-021`).
2. **Closed-World Structural Deriving (`derive(...)` — Zero `@` Attributes):**
   * Nominal records and sum types support `derive(...)` (`TypeDecl ::= ... DeriveClause?`, `81_...md`) strictly over a **closed, compiler-verified 8-effect registry**:
     1. `Eq` (total equivalence, `ADR-094`)
     2. `Ord` (total lexicographical order, `ADR-094`)
     3. `Hash` (deterministic BLAKE3/SipHash-fixed-seed consistent with `Eq`, `ADR-094`)
     4. `Codec` (canonical `GFCBOR1` + `#N`/`wire_name` evolution, `ADR-028`, `ADR-107`)
     5. `Debug` (structured diagnostic output, **statically redacting `Secret<T>` fields** per Mode 3 `T21`!)
     6. `Display` (human-readable formatting for leaf/enum types, redacting `Secret<T>`)
     7. `Default` (synthesized strictly when all fields have defaults or `Default`)
     8. `Arbitrary` (deterministic generator/shrinker for `spec` `property` and `simulate` DST, `ADR-071`)
   * Unknown derive names emit **`E-DRV-UNKNOWN-DERIVE`**. All 8 derivations are deterministic, side-effect-free `L0-HIR` expansions taking $< 1\,\text{ms}$ with `+0` arbitrary code execution.
3. **Permanent Ban on Procedural Macros, `build.rs`, and Runtime Reflection:**
   * Gift v1.0 has **zero** `proc_macro`, **zero** `macro_rules!`, **zero** `build.rs` build scripts, and **zero** runtime reflection APIs (`E-SYN-NO-MACRO`, `E-TYP-NO-RUNTIME-REFLECT`).
   * Every legitimate use case of macros in Rust is already a first-class, type-checked, zero-RCE feature in Gift v1.0:
     * `serde` $\to$ built-in `derive(Codec)` + `#N` wire tags (`ADR-028`)
     * `sqlx` / ORM macros $\to$ native `RelPlan<Row, B>` `|>` querying (`ADR-009`, Law 17)
     * `thiserror` $\to$ native ACI error unions `-> T ! E1 | E2` (`ADR-006`)
     * `format!` / `println!` $\to$ native compile-time `InterpStr` (`"total: {amt:.2}"`, `ADR-085`)
     * `tokio::select!` / `join!` $\to$ native `race` / `parallel` (`ADR-089`, `ADR-109`)
     * `proptest` / `quickcheck` $\to$ native `spec { property ... }` + `derive(Arbitrary)` (`ADR-090`)
     * Compile-time lookup tables $\to$ air-gapped `P3.75 const fn` / `const let` on `GFVM1` Role 4 (`ADR-072`, `ADR-098`)

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Allow User Procedural Macros (`proc_macro`) or `build.rs`:**
   * *Concrete Counterexample:* A malicious transitive dependency adds a `proc_macro` crate that exfiltrates `~/.aws/credentials` the moment a developer opens the repo in VS Code (`rust-analyzer` runs proc-macros on file open!). Furthermore, proc-macros turn `gift fmt`, `gift-lsp`, and `GFI1 v2` signature extraction into opaque black boxes.
2. **Rejected Alternative B — Allow Runtime Reflection (`reflect.Fields(x)`):**
   * *Concrete Counterexample:* A generic JSON logger uses runtime reflection to iterate all struct fields of `UserSession`, bypassing `private` visibility and printing `Secret<ApiKey>` into Datadog logs—catastrophically violating Mode 3 TINI Non-Interference (`T21`) and `ADR-105` visibility encapsulation.
3. **Rejected Alternative C — Allow `.unwrap()` in `std.core` / Zone A:**
   * *Concrete Counterexample:* A single `.unwrap()` hidden inside a `std.core` helper turns a verified Zone A settlement kernel into a crashable process, invalidating `T07` (Zone A totality) and forcing every caller to defend against undocumented panics.

### 4. Trade-offs
* **What We Gain:** True **Zero-RCE Supply Chain** (opening or compiling any untrusted Gift repo can never execute arbitrary host code, Law 22), mathematically panic-free Zone A kernels, sub-50ms incremental builds, and leak-proof `Secret<T>` handling in `derive(Debug)`/`derive(Codec)`.
* **What We Give Up:** Third-party libraries cannot invent custom embedded DSL syntax via proc-macros; domain-specific needs use Gift's clean data literals (`[k: v]`, `|>` pipelines, `handle` interpreters) or explicit offline code generators checked into version control.

### 5. 25-Law Constitutional Compliance
* **Laws 4, 5, 6:** Zero `@derive` (uses contextual `derive(...)`), zero macro constructs, `+0` global keywords.
* **Laws 14, 22:** Locks Zone A panic-freedom (Law 14) and Zero-RCE supply chain with air-gapped `P3.75 const` (Law 22).
* **Laws 23, 25:** Keeps `gift-lsp`, `gift fmt`, and `GFI1 v2` 100% transparent to humans and AI without macro-expansion opacity.

---

## ADR-111: 4th-Round Hostile Cross-Feature Collision Audit Resolution Ledger (Sealing All 10 A1–A26 Boundary Collisions)

* **Status:** Locked (Milestone 41 Class A — **A27** 4th-Round Hostile Cross-Feature Meta-Coherence Seal; extends `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` and `27_...md`)
* **Milestone Lineage:** M32 (Track 10 Hostile Panel) $\rightarrow$ M33 (2nd-Round Hostile Audit: 8 zones) $\rightarrow$ M34 (3rd-Round SSOT Zero-Drift Audit) $\rightarrow$ M41 (**4th-Round Hostile Cross-Feature Collision Audit: Sealing All 10 A1–A26 Boundary Collisions**)
* **Primary Diagnostics:** `E-MEM-VAR-ALIAS-CONFLICT`, `E-TYP-FLOAT-NOT-EQ`, `E-TYP-RANK2-USER-BANNED`, `E-ZON-FFI-OUTSIDE-ZONEC`, `E-ZON-HALT-IN-ZONEA`, `E-TYP-NO-STR-INDEX`
* **Wall-2 TCB Impact:** `+0 LOC` (every resolution enforces clean phase separation before Wall 2 with zero new `GFC1 v2` opcodes)

### 1. Context
Across Milestones 39, 40, and 41, Gift v1.0 locked 20 deep Class A ADRs (`ADR-083`–`ADR-110`) covering implicit HOF rows, `var` invariance, `Design<*>` Skolems, `PersistedCps` ledgers, strict evaluation/LIFO destruction, `TotalF64`, `Never`, dual-discipline closures, acyclic 1-file modules, Rank-1/Presburger arithmetic, `repr(gift)` vs `repr(c)`, UTF-8/no-`Str[i]`, cooperative masked cancellation, and zero-panic/closed deriving.

Before issuing the **Ultimate Class A Irreversible Freeze (`ADR-112`)**, a ruthless **4th-Round Hostile Cross-Feature Collision Audit** was conducted specifically targeting pairwise and 3-way intersections across **A1–A26** to ensure zero latent contradictions survive into compiler implementation.

### 2. Decision
All **10 hostile cross-feature boundary collisions (`C4-01` through `C4-10`)** are formally resolved and permanently sealed below:

| Collision ID | Colliding Features (A1–A26) | Hostile Attack / Paradox Scenario | Locked Constitutional Resolution | Verifying Theorem / ADR |
| :---: | :--- | :--- | :--- | :--- |
| **C4-01** | `repr(gift)` field reordering (`ADR-107`) $\times$ Reverse-LIFO destruction (`ADR-093`) $\times$ `#N` wire tags (`ADR-028`) | If the compiler reorders struct fields in memory for alignment, does drop order or `GFCBOR1` wire order silently change? | **Strict 3-Way Decoupling:** (1) Memory offset follows `repr(gift)`; (2) Field destruction ALWAYS follows **reverse source-declaration order**; (3) Wire encoding ALWAYS follows `#N` / `wire_name`. Zero coupling between the three. | `T25`, `ADR-093`, `ADR-107` |
| **C4-02** | Masked-cancellation cleanup (`ADR-109`) $\times$ `PersistedCps` `StaleView<D<S>>` (`ADR-089`) $\times$ `Design<*>` Skolems (`ADR-088`) | Can a `compensate` block dereference a pre-yield `Design<Open>` typestate that mutated while suspended, or leak a Skolem out of `race`? | Every `design` witness captured into `compensate` decays to `StaleView<D<S>>` across yields and MUST call `reverify()` / reload via `DurableLease` inside the masked cleanup window; `Design<*>` Skolems cannot escape their enclosing `match` arm into `compensate`. | `T04`, `T11`, `T14`, `T16` |
| **C4-03** | Implicit HOF effect/error polymorphism (`ADR-083`) $\times$ Predicative Rank-1 (`ADR-106`) $\times$ `GFI1 v2` SemVer (`ADR-100`) | Does omitting `! ..E with ..Eff` on a callback parameter accidentally create an impredicative Rank-2 function type or unstable `GFI1 v2` hash? | **Outer Rank-1 Quantification Only:** Implicit row variables on `fn` parameters are quantified strictly at the **enclosing `fn`** (Rank-1), never inside nested callback-of-callback positions (`E-TYP-RANK2-USER-BANNED`), and canonically De-Bruijn-indexed in `GFI1 v2`. | `T03`, `T09`, `T31`, `ADR-083`, `ADR-106` |
| **C4-04** | `Never` bottom type (`ADR-096`) $\times$ `var` invariance (`ADR-088`) $\times$ ZST erasure (`ADR-107`) | Can `var x: I64 = 0` accept a `var` alias of `Never`, or does `Result<T, Never>` waste tag bytes? | `Never <: T` applies strictly in **covariant** positions (never under invariant `var`, closing heap-pollution attacks); `T ! Never` collapses to exact `size_of<T>()` with 0-byte tag niche elimination. | `T04`, `T12`, `ADR-088`, `ADR-096`, `ADR-107` |
| **C4-05** | Dual-discipline closures (`ADR-097`) $\times$ `parallel`/`race` tasks (`ADR-109`) $\times$ Zone A zero-alloc (`ADR-110`) | Can a `parallel` branch closure capture an outer `var` by stack borrow and cause a data race across concurrent tasks? | Closures passed to `parallel`/`race` are classified as **escaping across task boundaries**: they automatically capture by MVS-2A value ($O(1)$ `CowArc`) and statically reject outer `var` capture (`E-MEM-ESCAPING-VAR-CAPTURE`). Zone A forbids task spawning entirely (`T07`). | `T05`, `T07`, `ADR-097`, `ADR-109` |
| **C4-06** | Quarantined `F64` / `TotalF64` (`ADR-094`) $\times$ Closed `derive(Eq, Ord, Hash, Codec)` (`ADR-110`) $\times$ `P3.75 const let` (`ADR-098`) | What happens if a record contains raw `F64` and requests `derive(Eq, Codec)` or is evaluated in `const let` on `GFVM1`? | `derive(Eq)`/`Ord`/`Hash` statically rejects raw `F64` fields (`E-TYP-FLOAT-NOT-EQ`) with a quick-fix suggesting `TotalF64` or `Decimal<S>`; `derive(Codec)` on `F64` normalizes canonical quiet-NaN on wire; `GFVM1` `P3.75 const` uses bit-exact IEEE-754-2008 canonical NaN semantics. | `T23`, `T27`, `ADR-094`, `ADR-098`, `ADR-110` |
| **C4-07** | Acyclic 1-file modules & `export use` facades (`ADR-105`) $\times$ Ordered Covered-Type coherence (`ADR-043`) $\times$ SemVer (`ADR-100`) | If package B re-exports package A's `type Money` via `export use`, can package B define a conflicting `coherent handle Eq for Money`? | Coherence checks **canonical defining `DefId`**, never the re-export alias path (`ADR-092`, `ADR-105`). Re-exporting a foreign type grants zero orphan-rule ownership, preserving global coherence (`T30`) across arbitrary diamond facades. | `T30`, `T31`, `ADR-043`, `ADR-092`, `ADR-105` |
| **C4-08** | UTF-8 / `E-LEX-BIDI` / no `Str[i]` (`ADR-108`) $\times$ `ByteStrLit` `b"..."` (`ADR-085`) $\times$ Zone C `FfiSafe` (`ADR-101`) | Do `b"..."` byte literals trigger `E-TYP-NO-STR-INDEX`, and can a C `char*` bypass UTF-8 validation into `Str`? | `b"..."` synthesizes `[U8; N]` (O(1) byte-indexable, immune to `E-TYP-NO-STR-INDEX`), while `Str` rejects `s[i]`. C `char*` buffers cross Zone C strictly as `Untrusted<Bytes>` (`ADR-101`), requiring explicit `Str.from_utf8(...)` before becoming `Str`. | `T22`, `T32`, `ADR-085`, `ADR-101`, `ADR-108` |
| **C4-09** | `PatOr` & refined-interval exhaustiveness (`ADR-099`) $\times$ Presburger `QF_LIA` const generics (`ADR-106`) $\times$ Wall 2 (`ADR-104`) | Does refined-interval exhaustiveness over `const N`-bounded integers require new Wall 2 proof opcodes? | **Zero new Wall 2 opcodes:** Refined-interval exhaustiveness lowers directly into standard `QF_LIA` linear-inequality clauses (`x >= 0 && x < N`) verified by existing `GFC1 v2` arithmetic opcodes (`0x01..0x1F`). | `T17`, `ADR-099`, `ADR-104`, `ADR-106` |
| **C4-10** | Zero-panic Zone A (`ADR-110`) $\times$ Zone C `extern "c"` / `host_rust` firewall (`ADR-101`) $\times$ `halt(...)` (`ADR-096`) | Can a Zone A function transitively call a Zone C FFI handle or a `halt`-capable Zone B helper and violate Zone A totality? | Strictly impossible under $Z_A <: Z_B <: Z_C$ (`ADR-021`): `E-ZON-FFI-OUTSIDE-ZONEC` + `E-ZON-HALT-IN-ZONEA` + effect-row confinement (`T09`) block any Zone B/C call from entering Zone A; foreign panics in Zone C are caught into `Outcome::Halt` visible strictly in Zone B/C. | `T07`, `T09`, `T32`, `ADR-101`, `ADR-110` |

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Defer Cross-Feature Collision Resolution Until Compiler Implementation:**
   * *Concrete Counterexample:* If `C4-01` (`repr(gift)` vs. LIFO destruction) or `C4-03` (implicit HOF rows vs. Rank-1) were left to implementers to "figure out while coding", `gift-check` and `gift-codegen-rust` would silently diverge on edge cases, breaking `SimRuntime` determinism and `GFI1 v2` SemVer stability.
2. **Rejected Alternative B — Patch Collisions by Adding Escape-Hatch Keywords or `@` Attributes:**
   * *Concrete Counterexample:* Adding `@no_reorder` for `C4-01` or `unsafe_borrow` for `C4-05` would violate Law 4 (Zero-`@`) and Law 15 (MVS-2A safety). Every single one of `C4-01`–`C4-10` was sealed with `+0` keywords, `+0` `@` attributes, and `+0` Wall 2 LOC.

### 4. Trade-offs
* **What We Gain:** 100% verified mutual coherence across all 26 technical Class A dimensions (A1–A26), with zero unaddressed feature interactions and zero contradictions across all 111 ADRs.
* **What We Give Up:** Strictness at boundaries (e.g., no `var` capture across `parallel` tasks, no raw `F64` in `derive(Eq)`, no `StaleView` dereference in `compensate` without `reverify()`)—all deliberate safety walls backed by `MachineApplicable` diagnostics.

### 5. 25-Law Constitutional Compliance
* **Laws 1–25:** Every resolution in `C4-01`–`C4-10` passes 25/25 Supreme Audit Constitution laws with `+0` global keywords (30), `+0` `@` attributes (0), `+0` top-level constructs (7), `+0` Wall 2 LOC (`{syn, sha2}`), and `0` Zone A/B `unsafe`.

---

## ADR-112: Ultimate Class A (A1–A28) Absolute Irreversible Freeze — Final Gate Before Class B (Post-v1.0 Swappable Internals)

* **Status:** Locked (Milestone 41 — **ULTIMATE CLASS A (A1–A28) ABSOLUTE IRREVERSIBLE FREEZE & FINAL IMPLEMENTATION GATE**; consolidates and permanently seals **ADR-001 through ADR-112**)
* **Milestone Lineage:** M1–M30 (`ADR-001`..`ADR-042`) $\rightarrow$ M32–M36 (`ADR-043`..`ADR-062`) $\rightarrow$ M37–M38 (`ADR-063`..`ADR-082`) $\rightarrow$ M39 (`ADR-083`..`ADR-092`) $\rightarrow$ M40 (`ADR-093`..`ADR-102`, A1–A18) $\rightarrow$ M41 (`ADR-103`..`ADR-112`, A19–A28 — **112 Total ADRs**)
* **Primary Diagnostics:** `E-ED-EDITION-MISMATCH`, `E-COMPAT-CLASS-A-VIOLATION`, `E-COMPAT-WIRE-MAGIC-MISMATCH`
* **Wall-2 TCB Impact:** `+0 LOC` (permanently seals the `{syn, sha2}` Wall 2 TCB dependency boundary for Gift v1.0 `edition = "2026"`)

### 1. Context
Milestone 40 (`ADR-102`) closed dimensions **A1–A18** across 102 ADRs. Milestone 41 has now closed the final 10 deep architectural, formal-mechanization, module-graph, type-decidability, layout-decoupling, Unicode-security, cancellation, zero-panic/deriving, and 4th-round hostile collision-audit dimensions (**A19–A28**), bringing the Gift v1.0 Master Architecture Decision Record Encyclopedia to **112 complete, zero-drift ADRs**.

There are **zero remaining Class A (v1.0 irreversible) design dimensions**. Continuing pure design beyond A28 would yield diminishing returns; conversely, crossing into compiler implementation without an **Absolute Irreversible Freeze Seal** separating Class A (A1–A28) from Class B (post-v1.0 swappable internals) would risk silent architectural drift during implementation.

### 2. Decision
**ADR-112** issues the **Ultimate Class A (A1–A28) Absolute Irreversible Freeze** for Gift v1.0 (`edition = "2026"`, `v1.0.0-spec-lock`) and opens the **Final Gate** to Class B engineering and Phase 1 compiler implementation.

#### 2.1 Ultimate Complete Class A Irreversible Matrix (A1–A28 — All 28 Dimensions Sealed)

| Class A ID | Irreversible Dimension | Authoritative ADRs | Frozen Status | Open Defects |
| :---: | :--- | :--- | :---: | :---: |
| **A1–A18** | Lexical/ASI, 169-Prod LL(2) EBNF, Law 7 Naming, 3-Zone MVS-2A ADTs, Generics/Coherence, `var` Invariance/Skolems, Implicit HOF Effects, ACI Errors, `T?`/`?`/`??`, Defaults/Updates, Literals/Maps/Bytes, Strict L-to-R & Closures, Total `Eq`/`Ord`/`Hash` & Numerics, Control Flow/`Never`, `P3.75 const` & Patterns, Prelude/`main()`/SemVer, Zone C FFI, Typestate/`PersistedCps`/`spec`/Wall 2 | `ADR-001`–`ADR-102` (`81_...md`) | **FROZEN** | **0** |
| **A19** | PL Civilization Lineage Absorption (SML / CompCert / CakeML / Lean 4) | `ADR-103` | **FROZEN** | **0** |
| **A20** | Complete 32-Theorem Proof Catalog (`T01`–`T32`) & Wall-2-First Lean 4 / Iris Mechanization | `ADR-104` | **FROZEN** | **0** |
| **A21** | Acyclic 1-File-1-Module System, Zero-Glob Imports (`E-MOD-NO-GLOB`) & 4-Tier Visibility Reachability | `ADR-105` | **FROZEN** | **0** |
| **A22** | Predicative Rank-1 Generics, Poly-Rec Ban (`E-TYP-POLY-REC`) & Decidable Presburger/Abelian Type Arithmetic | `ADR-106` | **FROZEN** | **0** |
| **A23** | `repr(gift)` Layout Freedom vs `repr(c)` FFI Exactness, ZST Erasure & Wire-to-Memory Decoupling | `ADR-107` | **FROZEN** | **0** |
| **A24** | UTF-8 Source/Runtime Invariant, Trojan Source Bidi Rejection (`E-LEX-BIDI`) & Ban on O(1) `Str[i]` | `ADR-108` | **FROZEN** | **0** |
| **A25** | Cooperative Effect-Boundary Cancellation & Masked-Cancellation Cleanup (Zero `async Drop` / `select!` Hazard) | `ADR-109` | **FROZEN** | **0** |
| **A26** | Zero-Panic Core Constitution (`std.core` / Zone A) & Closed-World Deriving (Zero Proc-Macros / Reflection) | `ADR-110` | **FROZEN** | **0** |
| **A27** | 4th-Round Hostile Cross-Feature Collision Audit Resolution Ledger (`C4-01`–`C4-10`) | `ADR-111` | **FROZEN** | **0** |
| **A28** | Master 112-ADR Encyclopedia Closure & Ultimate Class A Absolute Irreversible Freeze | `ADR-112` | **FROZEN** | **0** |

#### 2.2 Complete 12-Part / 112-ADR Encyclopedia Ledger

| Part | Milestone | ADR Range | Count | Core Architectural Scope |
| :---: | :---: | :---: | :---: | :--- |
| **Parts 1–4** | M1–M33 | `ADR-001` – `ADR-042` | 42 | Core syntax (Zero-`@`, 7 constructs, 30 keywords), Dual-Wall `{syn, sha2}`, 3-Zone MVS-2A, `Decimal<S>`, wire formats, `host_rust`, coherent `handle` |
| **Part 5** | M33 | `ADR-043` – `ADR-046` | 4 | Trait-free coherent polymorphism, 4-way recovery, `GSP2` evolution, diagnostic constitution |
| **Part 6** | M35 | `ADR-047` – `ADR-052` | 6 | Flow-SMT arithmetic, dimensional types, `edition = "2026"`/`"2029"`, pattern matching |
| **Part 7** | M36 | `ADR-053` – `ADR-062` | 10 | Lexer DFA, LL(2) EBNF, `NamedArg` `:`, static semantics, ownership/CPS/recovery audit, unified diagnostics v2 |
| **Part 8** | M37 | `ADR-063` – `ADR-072` | 10 | 12-Layer stack: 5-Tier IR, `Rust-0`/Cranelift/LLVM/C23/Wasm, Salsa 2022 + `GFI1 v2`, monomorphization, layout/niche, `SimRuntime`, `GFVM1` |
| **Part 9** | M38 | `ADR-073` – `ADR-082` | 10 | Deep engineering details: parser recovery, Level-HM/row solver, `GFC1 v2`, `M0-ANF`, `I256` & Unicode DFA, 3-way DDC, `Secret<T>` pipeline |
| **Part 10** | M39 | `ADR-083` – `ADR-092` | 10 | Implicit HOF effect/error rows, Zone B auto-indirection ADTs, `[k: v]`/`b"..."`, `..` & `?`, `std.prelude`/`main()`, `var` invariance/Skolems, `PersistedCps` ledger, `spec` desugaring, Two-Tier Governance, `export use` |
| **Part 11** | M40 | `ADR-093` – `ADR-102` | 10 | Strict L-to-R & reverse-LIFO, Total `Eq`/`Ord`/`Hash`/`TotalF64`, zero-implicit-widening, `Never` & no `'label:`, dual-discipline closures, zero global `var`, pattern completeness, mechanical `GFI1 v2` SemVer, Zone C `FfiSafe`, Class A A1–A18 sign-off |
| **Part 12** | M41 | `ADR-103` – `ADR-112` | 10 | PL lineage, 32-theorem Lean 4/Iris mechanization, acyclic 1-file modules/`E-MOD-NO-GLOB`, Rank-1/Presburger, `repr(gift)` vs `repr(c)`, UTF-8/Bidi/no-`Str[i]`, cooperative masked cancellation, zero-panic/closed deriving, 4th-round collision audit, **Ultimate Class A A1–A28 Absolute Freeze** |
| **TOTAL** | **M1–M41** | **`ADR-001` – `ADR-112`** | **112** | **100% Closed, Zero-Drift Gift v1.0 (`edition = "2026"`) Pure Design SSOT** |

#### 2.3 Final Gate Into Class B (Post-v1.0 Swappable Internals & Compiler Implementation)
Crossing the Final Gate into Class B authorizes full implementation of all swappable compiler internals downstream of the frozen Class A firewalls (`L0-HIR`, `GFI1 v2`, `GFC1 v2`, `GSP2`, `GFTREC01`, `GFVM1`):
1. **Wall 1 Solvers & Orchestration (Class B):** Tier 1 in-process CDCL(T)/EUF/SPFA, Tier 2/3 external Z3/cvc5/Spacer/Vampire/AI CEGIS, and `MARCO` MUS minimization — freely upgradable in any `v1.x` release behind `GFC1 v2` + Wall 2 (`T17`).
2. **Codegen Backends (Class B):** `Rust-0` Day-1 MVP, followed by `Cranelift` fast-dev, direct `LLVM IR` release, `C23` DDC, and `Wasm32` — freely swappable behind `M0-ANF`/`GFIR1` and verified bit-exact by 3-way DDC (`ADR-082`, `T25`).
3. **Middle-End Optimizers & Runtime Internals (Class B):** Perceus `CowArc` reuse heuristics, `RelPlan` SQL/DuckDB query-plan cost models, `tokio`/`SimRuntime` scheduling heuristics, Salsa 2022 query granularity, and `gift-lsp` UX — freely tunable in `v1.x` without breaking `edition = "2026"` source or wire compatibility.
4. **3-Gate Class A Amendment Protocol (Reaffirmed from `ADR-102`):** Any future change to A1–A28 requires (Gate 1) a formal counterexample RFC (`ADR-113+`) proving an actual soundness bug or physical impossibility (never backend convenience — Law 1), (Gate 2) a zero-regression proof (`+0` keywords, `+0` `@`, `+0` Wall 2 TCB bloat, LL(2) conflict-freedom), and (Gate 3) strict deferral of any source-breaking refinement to `edition = "2029"` with an automated `gift fix --edition` migrator.

### 3. Rejected Alternatives with Concrete Counterexamples
1. **Rejected Alternative A — Keep Class A "Soft-Frozen" During Phase 1 Implementation:**
   * *Concrete Counterexample:* History (C++, Scala 2, early Rust) demonstrates that leaving evaluation order, visibility reachability, or wire tags "tentative" during compiler construction causes backend convenience to dictate surface semantics (violating Law 1) and creates permanent legacy warts that take decades to undo.
2. **Rejected Alternative B — Continue Adding Class A Design Milestones (M42, M43, ...) Without Freezing:**
   * *Concrete Counterexample:* All 28 Class A irreversible dimensions (A1–A28) have 0 open defects and 0 unresolved cross-feature collisions (`ADR-111`). Further pre-implementation design churn adds zero soundness value and delays empirical validation from real Phase 1 compiler builds and Lean 4 Phase M1 (`T17`) mechanization.

### 4. Trade-offs
* **What We Gain:** Absolute architectural clarity, 10-year source and wire stability for Gift v1.0 adopters, complete engineering freedom for Class B solver/backend/runtime teams, and a 100% self-contained, zero-drift 112-ADR SSOT blueprint ready for Phase 1 implementation (`gift-syntax`, `gift-ir`, `gift-check`, `gift-verifier`) and Phase M1 Lean 4 mechanization (`T17`).
* **What We Give Up:** Class A surface/wire invariants are permanently locked for `edition = "2026"` — any non-soundness aesthetic improvements must wait cleanly for `edition = "2029"` (`ADR-052`).

### 5. 25-Law Constitutional Compliance
* **25 / 25 Laws PASS — 100% Certified:**
  * Zero-Fear-of-Backend-Complexity (Law 1), Pure Design Only (Law 2 — zero Rust code written), Full Rationale Preservation across 112 ADRs (Law 3), Zero-`@` (Law 4), 7 Top-Level Constructs (Law 5), 30 Global Keywords (Law 6), Lexer-Enforced Naming (Law 7), Zero-Turbofish & Clean Operators (Law 8), Zero Magic-Number Limits (Law 9), Wheel-First Anti-NIH (Law 10), 5 Fundamental Impossibilities (Law 11), Dual-Wall `{syn, sha2}` Wall 2 Hygiene (Law 12), Strict Evidence Lattice (Law 13), 3-Zone / 6-Layer Isolation (Law 14), MVS-2A (Law 15), Typestate & CPS Soundness (Law 16), Unified `|>` Querying (Law 17), Multi-Tenant Capability Flow (Law 18), 4-Way Recovery & Idempotency (Law 19), Financial & Dimensional Exactness (Law 20), Zero-Downtime Rolling Evolution (Law 21), Zero-RCE Supply Chain (Law 22), Human-AI Co-Authoring & Diagnostics (Law 23), Single Shared Cargo Cache Readiness (Law 24), and 100% Zero-Drift SSOT Archive (Law 25).

---

## Appendix: Part 12 Constitutional Compliance & Zero-Drift Verification Matrix (ADR-103 – ADR-112)

| ADR ID | Class A | Global Keywords Added | `@` Attributes Added | Wall-2 (`gift-verifier`) LOC Added | Zone A/B `unsafe` Added | Subsystem / Pipeline Scope | Primary M41 Ultimate Class A Closure Lock |
| :---: | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **ADR-103** | **A19** | `+0` (frozen at 30) | `+0` (0) | `+0` (`{syn, sha2}` only) | `0` | Architecture / Lineage | PL Civilization absorption/upgrade/rejection charter (SML / CompCert / CakeML / Lean 4) |
| **ADR-104** | **A20** | `+0` | `+0` | `+0` (verifies Wall 2) | `0` | Formal Metatheory | Complete 32-Theorem Proof Catalog (`T01`–`T32`) & Wall-2-First (`T17`) Lean 4 / Iris mechanization plan |
| **ADR-105** | **A21** | `+0` | `+0` | `+0` | `0` | Modules / Resolver (`P1.0`) | Acyclic 1-file-1-module DAG (`E-MOD-CYCLE`), zero-glob imports (`E-MOD-NO-GLOB`), 4-tier visibility reachability |
| **ADR-106** | **A22** | `+0` | `+0` | `+0` | `0` | Type System (`P1.5`) | Predicative Rank-1 generics, poly-rec ban (`E-TYP-POLY-REC`), decidable Presburger (`QF_LIA`) + Abelian ($\mathbb{Z}^k$) type arithmetic |
| **ADR-107** | **A23** | `+0` | `+0` | `+0` | `0` (Zone C only) | Layout / ABI / Wire | `repr(gift)` layout freedom vs Zone C `extern "c"` (`repr(c)`) exactness, ZST erasure, total wire-to-memory decoupling |
| **ADR-108** | **A24** | `+0` | `+0` | `+0` | `0` | Lexer / Strings (`P0.0`/`P1.5`) | Strict UTF-8 source/runtime invariant, Trojan Source Bidi rejection (`E-LEX-BIDI`), ban on O(1) `Str[i]` (`E-TYP-NO-STR-INDEX`) |
| **ADR-109** | **A25** | `+0` | `+0` | `+0` | `0` | Concurrency / Runtime | Cooperative effect-boundary cancellation (`Outcome::Cancel`) & deadline-bounded masked-cancellation cleanup |
| **ADR-110** | **A26** | `+0` | `+0` | `+0` | `0` | Core / Metaprogramming | Zero-panic `std.core`/Zone A (`E-ZON-HALT-IN-ZONEA`), closed 8-effect `derive(...)`, permanent ban on proc-macros & runtime reflection |
| **ADR-111** | **A27** | `+0` | `+0` | `+0` | `0` | Whole-Language Audit | 4th-Round Hostile Cross-Feature Collision Audit Ledger permanently sealing all 10 A1–A26 boundary collisions (`C4-01`–`C4-10`) |
| **ADR-112** | **A28** | `+0` | `+0` | `+0` (seals TCB) | `0` | Ultimate Freeze Gate | **Ultimate Class A (A1–A28) Absolute Irreversible Freeze** — sealing all 112 ADRs (`edition = "2026"`) and opening Final Gate to Class B |

---

*End of Part 12 (`ADR-103` – `ADR-112`). Combined with Parts 1–11 (`ADR-001` – `ADR-102`), the Gift v1.0 Master Architecture Decision Record Encyclopedia now permanently preserves all **112 locked architectural judgments** across Milestones 1–41 — completing the **Ultimate Class A (A1–A28) Absolute Irreversible Freeze** for Gift v1.0 (`edition = "2026"`).*
