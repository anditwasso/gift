# 00. Gift v1.0 Supreme Audit Constitution & Quantitative Scorecard

> **Status**: Permanent Normative Governance Charter (Milestones 1–34 Synthesized · Mandatory Gate for M35+)  
> **Scope**: Pure Design Governance Only (Zero Rust Implementation) — Complete synthesis of every user directive, CTO architectural principle, formal invariant, aesthetic law, and operational constraint accumulated across Milestones 1–34.  
> **Authority**: Supersedes informal design intuition. No RFC, syntax proposal, stdlib addition, formal-engine upgrade, runtime revision, or milestone release (M35+) may be frozen without passing all **25 Constitutional Laws**, achieving Pareto non-dominance on the **5-Dimension Pareto Rubric**, and signing off the **Continuous Audit Protocol**.

---

## Executive Overview

The Gift v1.0 Master Specification (`00_INDEX.md` through `28_GOD_TIER_COMPLETE_LANGUAGE_WHITEPAPER.md`, `ADR-001..ADR-042`, `APPENDIX_A`–`APPENDIX_C`) is the product of 34 milestones of iterative design, formalization, and three rounds of hostile red-team auditing. This Constitution codifies the exact, non-negotiable invariants that emerged from that process into three enforceable instruments:

1. **The 25 Constitutional Laws** — grouped into **5 Pillars** (*Surface & Aesthetics*, *Formal Power & Verification*, *Runtime & Distributed Safety*, *Ecosystem & Anti-NIH Discipline*, and *Knowledge & SSOT Integrity*), each bound to its canonical origin milestone(s), a binary Pass/Fail verification check, and exact compiler/CI/governance violation gates.
2. **The Mandatory 5-Dimension Pareto Rubric** — quantitative 0–10 scoring criteria, hard veto floors, and Pareto-dominance rules across *Human Readability*, *Expressiveness / LOC Density*, *Formal Soundness & Proof Automation*, *LLM `pass@1` & Diff Locality*, and *Zero-Cost / Zero-TCB-Bloat Lowering*.
3. **The Continuous Audit Protocol** — the exact 4-stage execution checklist that every future milestone (M35+) must run and record before freezing any specification change.

---

## Part 1: The 25 Constitutional Laws

### Master Quick-Reference Index (Laws 1–25)

| Law | Canonical Name | Pillar | Origin Milestone(s) | Primary Gate / Error Code |
| :-: | :--- | :--- | :--- | :--- |
| **L01** | Zero-Fear-of-Backend-Complexity Law | I. Surface & Aesthetics | M28–M30, M32 | `GATE-GOV-PARETO-SURFACE` |
| **L02** | Pure Design First (When Directed) | V. Knowledge & SSOT Integrity | M28–M30, M32–M34 | `GATE-GOV-PURE-DESIGN` |
| **L03** | Full Knowledge & Rationale Preservation | V. Knowledge & SSOT Integrity | M33, M34 | `GATE-GOV-ADR-REQUIRED` |
| **L04** | Zero-`@` Surface Law | I. Surface & Aesthetics | M29, M30, M32 | `E-LEX-NO-AT` |
| **L05** | 7 Irreducible Top-Level Constructs | I. Surface & Aesthetics | M29, M30, M32, M33 | `E-SYN-DELETED-KEYWORD` / `GATE-GRAMMAR-7` |
| **L06** | Exact 30 Global Reserved Words Freeze | I. Surface & Aesthetics | M32, M34 | `GATE-LEX-30-KEYWORDS` |
| **L07** | Lexer-Enforced Naming Constitution | I. Surface & Aesthetics | M32, M33 | `E-LEX-CASE-VIOLATION`, `E-SYN-DESIGN-NO-STATE-BLOCK` |
| **L08** | Zero-Turbofish `<T>` & Clean Operators | I. Surface & Aesthetics | M30, M32, M33 | `E-SYN-NO-TURBOFISH`, `E-LEX-NO-NIL`, `E-LEX-BANNED-OPERATOR`, `E-SYN-NO-PIPE-CLOSURE`, `E-SYN-CALLSITE-VAR-REQUIRED` |
| **L09** | Zero Arbitrary / Magic-Number Limits | IV. Ecosystem & Anti-NIH | M25, M26, M28, M34 | `GATE-LIMITS-ZERO-MAGIC` |
| **L10** | Wheel-First Anti-NIH | IV. Ecosystem & Anti-NIH | M26, M27, M34 | `GATE-ARCH-ANTI-NIH` |
| **L11** | Honest 5 Fundamental Impossibilities Engineering | II. Formal Power & Verification | M25, M26, M34 | `GATE-FORMAL-5LAWS-HONESTY` |
| **L12** | Dual-Wall Verification & `{syn, sha2}` Wall 2 Hygiene | II. Formal Power & Verification | M15–M16, M22, M25, M32, M34 | `E-VER-WALL2-REJECT`, `GATE-TCB-WALL2-DEPS` |
| **L13** | Strict Evidence Lattice (`Proven > Dst > Trust`) | II. Formal Power & Verification | M22, M28, M32, M33, M34 | `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, `E-VER-TRUST-EXPIRED` |
| **L14** | 3-Zone / 6-Layer Isolation & Mode 3 IFC/TINI | II. Formal Power & Verification | M15–M16, M21, M22, M33, M34 | `E-EFF-ZONE-A-VIOLATION`, `E-MEM-ZONE-A-HEAP`, `E-SEC-UNTRUSTED-SINK`, `E-IFC-SECRET-LEAK` |
| **L15** | MVS-2A Zero-Lifetime Ergonomics | III. Runtime & Distributed Safety | M15–M16, M21, M22, M30, M33 | `E-MVS-ALIAS-INDEX`, `E-MVS-VAR-ESCAPE`, `E-MVS-PARALLEL-VAR-RACE`, `W-MEM-COW-QUADRATIC` |
| **L16** | First-Class Typestate & CPS Soundness | III. Runtime & Distributed Safety | M22, M32, M33, M34 | `E-STATE-INVALID-CALL`, `E-STATE-STALE-ACROSS-YIELD`, `E-STATE-UNREACHABLE`, `E-STATE-DEAD-END` |
| **L17** | Unified `|>` Zero-String Querying | III. Runtime & Distributed Safety | M32, M33, M34 | `GATE-QUERY-RELPLAN-ONLY`, `E-SEC-UNTRUSTED-SINK` |
| **L18** | Zero-Ceremony Multi-Tenant Capability Flow | III. Runtime & Distributed Safety | M24, M32, M33, M34 | `E-EFF-SHADOWED-TENANT`, `E-EFF-TENANT-BRAND-MISMATCH`, `E-EFF-ROLE-ESCALATION` |
| **L19** | Unified 4-Way Recovery & Idempotency Algebra | III. Runtime & Distributed Safety | M23, M32, M33, M34 | `E-REC-CATCH-HALT`, `E-REC-RETRY-NON-IDEMPOTENT`, `E-REC-COMPENSATE-IN-TX`, `W-IDEMP-MISSING` |
| **L20** | Financial & Dimensional Exactness | II. Formal Power & Verification | M22, M24, M32, M33, M34 | `E-TYP-CURRENCY-MISMATCH`, `E-LEX-BAD-UNIT`, `E-TYP-UNCHECKED-OVERFLOW` |
| **L21** | Zero-Downtime Rolling Evolution | IV. Ecosystem & Anti-NIH | M30, M33, M34 | `E-WIRE-SCHEMA-DRIFT`, `E-WIRE-TOMBSTONE-REUSE`, `E-WIRE-STATE-EVOLUTION-BREAK` |
| **L22** | Zero-RCE Supply Chain & Air-Gapped Comptime | IV. Ecosystem & Anti-NIH | M23, M32, M33, M34 | `E-SEC-DEP-EFFECT-ESCALATION`, `E-REFLECT-RUNTIME-ESCAPE`, `E-REFLECT-CONST-FUEL-EXCEEDED` |
| **L23** | Human-AI Co-Authoring & Diagnostic Excellence | V. Knowledge & SSOT Integrity | M23, M32, M33, M34 | `GATE-DIAG-V1-CONTRACT`, `GATE-FMT-O1-DIFF` |
| **L24** | Single Shared Cargo Cache | IV. Ecosystem & Anti-NIH | M31, M34 | `GATE-OPS-SINGLE-CARGO-CACHE` |
| **L25** | 100% Zero-Drift SSOT Archive | V. Knowledge & SSOT Integrity | M27, M33, M34 | `GATE-SSOT-ZERO-DRIFT` |

---

### Pillar I: Surface & Aesthetics (Laws 1, 4, 5, 6, 7, 8)

#### Law 1 — Zero-Fear-of-Backend-Complexity Law
- **Exact Law Statement**: Never compromise top-level syntax beauty, expressiveness, ergonomic clarity, or formal power to make the compiler, typechecker, SMT translator, or runtime easier to implement. All incidental complexity MUST be absorbed by the compiler and formal engine so that the user-facing surface remains strictly Pareto-optimal.
- **Origin Milestone(s)**: M28, M29, M30, M32 (ADR-001, ADR-006, `02_PARETO_DECISION_LEDGER_15.md`).
- **Hard Pass/Fail Verification Check**: Inspect every design rejection or surface compromise in the proposal. **PASS** iff zero user-facing boilerplate, sigils, lifetime annotations, or redundant qualifiers are introduced merely to simplify parser, MIR, codegen, or SMT lowering. **FAIL** if any rationale cites "easier to parse/lower/implement" as a reason to degrade surface ergonomics.
- **Violation Error / Gate**: `GATE-GOV-PARETO-SURFACE` (Design Review Veto — automatic rejection of proposal; must redesign compiler lowering instead).

#### Law 4 — Zero-`@` Surface Law
- **Exact Law Statement**: `TokenKind::At` (`@`) is permanently deleted from the Gift lexer. Zero `@`-prefixed attributes, decorators, annotations, or pragmas may exist anywhere in the language grammar, standard library, or test/DST DSL. Metadata is expressed strictly through the 7 constructs, structural defaults (Value-First induction), trailing `#N` wire tags, `spec` clauses, `///` doc comments, or `gift.toml`.
- **Origin Milestone(s)**: M29, M30, M32 (`01_SUPREME_INTENT_GRAMMAR_M29_M30.md`, ADR-002).
- **Hard Pass/Fail Verification Check**: Scan `APPENDIX_A_FROZEN_EBNF.ebnf`, all spec examples, and all proposed grammar productions for ASCII `@` (`0x40`) outside string literals and comments. **PASS** iff count == 0 and `TokenKind::At` remains absent from the lexer specification. **FAIL** if any `@` syntax appears.
- **Violation Error / Gate**: `E-LEX-NO-AT` (`P0.0`, `MachineApplicable`, `spec_immutable: false`).

#### Law 5 — 7 Irreducible Top-Level Constructs
- **Exact Law Statement**: Gift v1.0 rests on exactly **7 irreducible top-level constructs**: `use`, `type`, `effect`, `fn`, `handle`, `spec`, and `design` (with optional `export` visibility modifiers and `const` value declarations inside module scope). The filesystem IS the module hierarchy; `module`/`mod`, `trait`, `impl`, `class`, `interface`, `struct`, `enum`, and `macro` are permanently banned as top-level constructs.
- **Origin Milestone(s)**: M29, M30, M32, M33 (`01_SUPREME_INTENT_GRAMMAR_M29_M30.md`, `15_GOD_TIER_GENERIC_TRAIT_AND_POLYMORPHISM_SYSTEM.md`, ADR-001).
- **Hard Pass/Fail Verification Check**: Inspect `TopItem` in `APPENDIX_A_FROZEN_EBNF.ebnf`. **PASS** iff `TopItem` enumerates strictly the 7 constructs (`use, type, effect, fn, handle, spec, design`) plus `const` bindings, with zero OOP/trait/module-header keywords. **FAIL** if an 8th top-level construct or redundant declaration keyword is added.
- **Violation Error / Gate**: `E-SYN-DELETED-KEYWORD` (`P0.5`, `MachineApplicable`) and `GATE-GRAMMAR-7` (Grammar Freeze Gate).

#### Law 6 — Exact 30 Global Reserved Words Freeze
- **Exact Law Statement**: The global reserved-word table is permanently frozen at **exactly 30 words** (`28` syntax keywords + `true` and `false`). Every future language extension (including `v1.5` and `v2.0` editions) MUST be either a context-sensitive (`LL(2)` disjoint) contextual keyword or a standard library `std.*` entity—never a 31st global reserved word.
- **Origin Milestone(s)**: M32, M34 (`12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md`, `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md`, `APPENDIX_A_FROZEN_EBNF.ebnf`).
- **Hard Pass/Fail Verification Check**: Count every global reserved word in `APPENDIX_A_FROZEN_EBNF.ebnf` and `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md`, and verify LL(2)/$O(N)$ conflict-freedom for any new contextual keyword. **PASS** iff global reserved word count == 30 and all contextual keywords are LL(2)-disjoint. **FAIL** if count > 30 or a contextual keyword introduces parsing ambiguity.
- **Violation Error / Gate**: `GATE-LEX-30-KEYWORDS` (Grammar & Lexer Freeze Gate) and `E-SYN-DELETED-KEYWORD` (`P0.5`).

#### Law 7 — Lexer-Enforced Naming Constitution
- **Exact Law Statement**: Identifier namespaces are partitioned at the lexer level (`P0.0`): `UpperIdent ::= [A-Z][A-Za-z0-9]*` (strict PascalCase, zero underscores `_`) for 100% of Types, Effects, Designs, States, and Enum Constructors; `LowerIdent ::= [a-z_][a-z0-9_]*` (strict `snake_case`) for 100% of values, fields, functions, `on` transitions, and modules. Inside `design` blocks, persistent state fields MUST be declared bare at the top of `design` (legacy `state { ... }` blocks are banned).
- **Origin Milestone(s)**: M32, M33 (`12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`).
- **Hard Pass/Fail Verification Check**: Audit all grammar rules, stdlib signatures (`19_*`), and example `.gift` files. **PASS** iff 100% of type/effect/design/constructor identifiers conform to `UpperIdent` (zero `_`), 100% of value/field/fn/`on`/module identifiers conform to `LowerIdent`, and zero `state { ... }` blocks appear in any `design`. **FAIL** on any single counterexample.
- **Violation Error / Gate**: `E-LEX-CASE-VIOLATION` (`P0.0`, `MachineApplicable`) and `E-SYN-DESIGN-NO-STATE-BLOCK` (`P0.5`, `MachineApplicable`).

#### Law 8 — Zero-Turbofish `<T>` & Clean Operators
- **Exact Law Statement**: Generic call arguments use direct zero-turbofish `f<T>(x)` resolved in guaranteed $O(N)$ via split `FOLLOW_TYPE_ARGS` + `failed_lt` memoization (no `::<T>` or `.<T>`). Fallible signatures use `-> T ! E` with `fail`, explicit `?`, and `catch` (never silent exceptions). Optionality uses `T?`, `Some`/`None`, and `??` (no `?.`, no `nil`/`null`). Lambdas use Pratt `x => expr` (no `|x|`). Mutable arguments require explicit call-site `var` in `Arg` position only on valid place expressions. Checked arithmetic uses `+?`, `-?`, `*?`, `/?`, `%?` (no `+%`, `+|`, `+?=`, `++`, `--`, `::`, `~`, `$`, `?:`). Blocks use `{}` with virtual semicolons (no `do`).
- **Origin Milestone(s)**: M30, M32, M33 (`01_SUPREME_INTENT_GRAMMAR_M29_M30.md`, `02_PARETO_DECISION_LEDGER_15.md`, `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`).
- **Hard Pass/Fail Verification Check**: Verify all grammar productions and code samples against the banned-operator list and `Arg ::= 'var'? Expr`. **PASS** iff zero occurrences of `::<T>`, `.<T>`, `?.`, `nil`, `null`, `|x|`, `do`, `::`, `++`, `--`, `+%`, `+|`, `+?=`, and every mutable argument site uses `var <place>`. **FAIL** on any violation.
- **Violation Error / Gate**: `E-SYN-NO-TURBOFISH`, `E-SYN-NO-PIPE-CLOSURE`, `E-SYN-CALLSITE-VAR-REQUIRED`, `E-SYN-VAR-ARG-NOT-PLACE` (`P0.5`); `E-LEX-NO-NIL`, `E-LEX-BANNED-OPERATOR` (`P0.0`).

---

### Pillar II: Formal Power & Verification (Laws 11, 12, 13, 14, 20)

#### Law 11 — Honest 5 Fundamental Impossibilities Engineering
- **Exact Law Statement**: Gift MUST never claim to "solve" any of the 5 fundamental mathematical or physical impossibilities: **(1)** Halting / Rice's Theorem / undecidable `QF_NIA`, **(2)** Spec-to-Intent Gap, **(3)** External Oracle / Schema Drift, **(4)** Hardware / OS / Compiler *Trusting Trust* TCB, and **(5)** CAP / FLP / Two Generals. Instead, the specification MUST maintain concrete, wheel-first engineering mitigations alongside an explicit Residual Risk Ledger for every impossibility.
- **Origin Milestone(s)**: M25, M26, M34 (`08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md`, `28_GOD_TIER_COMPLETE_LANGUAGE_WHITEPAPER.md`, ADR-041, ADR-042).
- **Hard Pass/Fail Verification Check**: Audit any new verification, distributed-consensus, security, or AI-synthesis claim against the 5 Laws. **PASS** iff every capability claim explicitly states its decidable boundary, engineering mitigation (e.g., MARCO MUS, `decide` holes, ingress canaries + 3-way `std.reconcile`, Path C DDC Oracle + Wall 2, CALM + E2 Outbox/Inbox), and residual risk. **FAIL** if any claim promises impossible guarantees (e.g., "100% bug-free", "automatic full-program halting proof", or "exact-once distributed delivery without idempotency").
- **Violation Error / Gate**: `GATE-FORMAL-5LAWS-HONESTY` (Hostile Panel Audit Veto).

#### Law 12 — Dual-Wall Verification & `{syn, sha2}` Wall 2 Hygiene
- **Exact Law Statement**: Verification MUST enforce a strict Dual-Wall architecture: untrusted Tier 1 (Z3/cvc5), Tier 2 (DST/Kani), and Tier 3 (Lean 4/Rocq) engines emit self-contained `GFC1 v2` proof certificates that are independently re-checked by the minimal Wall 2 `gift-verifier` TCB. Wall 2 MUST depend strictly on `{syn, sha2}` (zero SMT solvers, zero proc-macros, zero network/IO), and surface syntactic sugar, `std.reflect`, or `P3.75 const` evaluation MUST add **+0 bytes / +0 rules of TCB bloat** to Wall 2.
- **Origin Milestone(s)**: M15–M16, M22, M25, M32, M34 (`04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, ADR-012..ADR-018).
- **Hard Pass/Fail Verification Check**: Inspect the lowering of any new language feature or proof rule into `M0-ANF` / `GFC1 v2` and inspect Wall 2's dependency graph. **PASS** iff the feature lowers losslessly to existing `core_m0` / `GFC1 v2` primitives without expanding Wall 2's `{syn, sha2}` dependency set or introducing unverified trust assumptions. **FAIL** if Wall 2 requires a new external crate or trusts an unverified Tier 1/2/3 heuristic.
- **Violation Error / Gate**: `E-VER-WALL2-REJECT` (`P8`, `spec_immutable: true`) and `GATE-TCB-WALL2-DEPS` (TCB Hygiene Gate).

#### Law 13 — Strict Evidence Lattice (`Proven > Dst > Trust`)
- **Exact Law Statement**: Every `spec` obligation carries an explicit evidence tier ordered by the strict lattice `Proven` (`by smt` / `by induction` / `by lean`) `>` `Dst` (`by dst` / `by property`) `>` `Trust` (`by trust(reason, owner, expires)`). Proof laundering is strictly forbidden: a `Proven` proof MUST NEVER import or depend on a `Dst` or `Trust` lemma. Emergency bypasses (`--emergency-hotfix`) are strictly audited, time-bombed, and MUST NEVER forge or weaken a `Proven` `GFC1 v2` certificate.
- **Origin Milestone(s)**: M22, M28, M32, M33, M34 (`03_FORMAL_THEORY_3ZONE_MVS2A.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`).
- **Hard Pass/Fail Verification Check**: Check the evidence-dependency DAG and `by trust` expiry rules across all `spec` clauses and diagnostics. **PASS** iff `evidence(theorem) <= min(evidence(dep) for dep in deps)`, every `by trust` carries an ISO-8601 `expires` date rejected in CI once elapsed, and `spec_immutable: true` is set on all verification failures. **FAIL** if any downward evidence import or unexpiring `by trust` is permitted.
- **Violation Error / Gate**: `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, `E-VER-TRUST-EXPIRED`, `E-VER-SPEC-FALSIFIED`, `E-VER-TIMEOUT-UNRESCUED` (`P6`, `spec_immutable: true`); `W-SPEC-TRUST-EXPIRING-SOON` (`P6`).

#### Law 14 — 3-Zone / 6-Layer Isolation & Mode 3 IFC/TINI Seams
- **Exact Law Statement**: All code obeys the strict inclusion lattice $Z_A <: Z_B <: Z_C$ across Layers L0–L5. **Zone A (`core_m0`)** MUST remain 100% pure, total, deterministic, zero-`alloc`, zero-`unsafe`, and statically stack-bounded (`step` stack $\le \min(\text{max\_step\_stack\_bytes}, \text{thread\_stack}/4)$). Mode 3 Information Flow Control / Termination-Insensitive Non-Interference (IFC/TINI) seams (`Untrusted<T>`, `Verified<T>`, `StaleView<T>`, `Secret<T>`, `SealedPii<T>`) MUST be statically enforced at every zone, reflection, codec, and IO boundary—including zero secret-dependent branching and zero secret size/layout leakage outside `std.crypto`.
- **Origin Milestone(s)**: M15–M16, M21, M22, M33, M34 (`03_FORMAL_THEORY_3ZONE_MVS2A.md`, `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`).
- **Hard Pass/Fail Verification Check**: Verify Zone A purity, heap/stack bounds, and IFC taint-propagation rules for every new construct, effect, or stdlib API. **PASS** iff no Zone B/C effect or heap type enters Zone A, no `Untrusted<T>`/`StaleView<T>` crosses a sink without `TaintGate`, and no `Secret<T>`/`SealedPii<T>` leaks via `Display`, `Codec`, `ObsSafe`, branching, or `std.reflect`. **FAIL** on any boundary bypass.
- **Violation Error / Gate**: `E-EFF-ZONE-A-VIOLATION` (`P3.0`), `E-MEM-ZONE-A-HEAP` (`P4`), `E-MEM-STACK-BOUND` (`P4`), `E-SEC-UNTRUSTED-SINK` (`P3.0`), `E-SEC-SECRET-BRANCH` (`P3.0`), `E-IFC-SECRET-LEAK` (`P3.0`), `E-IFC-SECRET-SIZE-LEAK` (`P3.75`).

#### Law 20 — Financial & Dimensional Exactness
- **Exact Law Statement**: Financial and physical quantities MUST never silently lose precision, mix currencies, or confuse civil time with monotonic/physical duration. Monetary math uses `Decimal<S>` (backed by `I256` single-rounding kernels in `gift-core-axioms`) and phantom-typed `Money<C: Currency>`; cross-currency conversion requires a verified `FxQuote` / `FxLeg` (`0x08 EuclidScale`) with per-currency `conserves` invariants. Duration literals forbid ambiguous civil suffixes (`d/w/mo/y`) and non-IEC byte units (`KB/MB/GB`), and `std.cron` recurrences MUST anchor to `(CivilRecurrence, TzId)` rather than raw `WallTime`/UTC.
- **Origin Milestone(s)**: M22, M24, M32, M33, M34 (`03_FORMAL_THEORY_3ZONE_MVS2A.md`, `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md`, `24_GOD_TIER_END_TO_END_MASTERPIECES_M33.md`).
- **Hard Pass/Fail Verification Check**: Inspect all arithmetic, currency, time, and unit specifications. **PASS** iff zero binary floating-point types (`f32`/`f64`) appear in financial stdlib/examples, `Money<C1>` + `Money<C2>` is a hard type error, unchecked Zone A overflow is rejected without `+?`/`Wrap`/`Sat` or SMT proof, and civil/IEC unit bans are enforced at `P0.0`/`P3.0`. **FAIL** on any implicit rounding, currency mixing, or civil-duration ambiguity.
- **Violation Error / Gate**: `E-TYP-CURRENCY-MISMATCH` (`P1.0`), `E-TYP-UNCHECKED-OVERFLOW` (`P1.0`), `E-LEX-BAD-UNIT` (`P0.0`), `E-EFF-CRON-UTC-RECURRENCE` (`P3.0`).

---

### Pillar III: Runtime & Distributed Safety (Laws 15, 16, 17, 18, 19)

#### Law 15 — MVS-2A Zero-Lifetime Ergonomics
- **Exact Law Statement**: Memory management is governed by Mutable Value Semantics (MVS-2A): zero user-written lifetime parameters (`'a`), zero `&mut` aliasing references in surface syntax, copy-on-write sharing via `CowArc`, statically proven disjoint mutable indexing lowering to `split_at_mut`, linear `OneShotLease`/`DurableLease` tracking, and quadratic-clone diagnostics (`W-MEM-COW-QUADRATIC`)—all compiling to **100% zero-`unsafe` Rust-0** in generated application code.
- **Origin Milestone(s)**: M15–M16, M21, M22, M30, M33 (`03_FORMAL_THEORY_3ZONE_MVS2A.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, ADR-021..ADR-024).
- **Hard Pass/Fail Verification Check**: Verify that no feature introduces surface lifetimes, escaping `var` references, parallel `var` races, or `unsafe` blocks in generated Rust-0. **PASS** iff MVS-2A NLL preservation holds, linear leases are affine-exact across all branches, and generated Rust-0 compiles with `#![forbid(unsafe_code)]`. **FAIL** on any lifetime leakage or aliasing escape.
- **Violation Error / Gate**: `E-MVS-ALIAS-INDEX`, `E-MVS-VAR-ESCAPE`, `E-MVS-PARALLEL-VAR-RACE`, `E-MEM-LINEAR-SPLIT`, `W-MEM-COW-QUADRATIC` (`P4`).

#### Law 16 — First-Class Typestate & CPS Soundness
- **Exact Law Statement**: Stateful entities (`design`) express lifecycle protocols via first-class `states { ... }` and `on` transitions (`from A | B -> C`) verified by $O(V+E)$ reachability, dead-end, payload-intersection, and vacuous-transition checks. Across any `PersistedCps<S>` yield boundary, live handles to external/persisted typestate entities MUST automatically decay to `StaleView<D<S>>` (`TS-CPS-1..3`), forcing explicit re-verification or reload before invoking subsequent `on` transitions.
- **Origin Milestone(s)**: M22, M32, M33, M34 (`12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md`, `14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md`, `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`).
- **Hard Pass/Fail Verification Check**: Audit all `design` lifecycle specs and CPS suspension points (`TS-CPS-1..3`). **PASS** iff every `states` graph is reachability-checked and dead-end-checked at `P2.5`, every `PersistedCps` yield decays live `D<S>` handles to `StaleView<D<S>>`, and vacuous guards trigger `W-STATE-VACUOUS-TRANSITION` at `P6`. **FAIL** if a post-yield call can invoke `on` on an unrefreshed handle.
- **Violation Error / Gate**: `E-STATE-INVALID-CALL`, `E-STATE-UNREACHABLE`, `E-STATE-DEAD-END`, `E-STATE-PAYLOAD-MISMATCH`, `E-STATE-STALE-ACROSS-YIELD` (`P2.5`); `W-STATE-VACUOUS-TRANSITION` (`P6`).

#### Law 17 — Unified `|>` Zero-String Querying
- **Exact Law Statement**: All data querying across OLTP (Postgres with mandatory Row-Level Security), OLAP (DuckDB), full-text/hybrid search (Tantivy with mandatory pre-RRF tenant filtering), and in-memory Zone A (`BoundedFold`) MUST flow through one unified, type-checked `|>` pipeline lowering to `RelPlan<Row, B>` via pure-predicate quotation (`P3.5`). Raw string-interpolated SQL, dynamic query strings, or untyped filter expressions are permanently forbidden in application code.
- **Origin Milestone(s)**: M32, M33, M34 (`06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md`, `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md`).
- **Hard Pass/Fail Verification Check**: Inspect all query APIs in `std.db`, `std.analytics`, `std.search`, and all masterpiece examples. **PASS** iff 100% of queries compile through `RelPlan<Row, B>` with mandatory tenant predicate injection (RLS / pre-RRF filter) and zero raw SQL string interpolation. **FAIL** if any API accepts raw unparameterized query strings.
- **Violation Error / Gate**: `GATE-QUERY-RELPLAN-ONLY` (Stdlib Design Gate) and `E-SEC-UNTRUSTED-SINK` (`P3.0`).

#### Law 18 — Zero-Ceremony Multi-Tenant Capability Flow
- **Exact Law Statement**: Multi-tenant isolation and authorization flow via Rank-2 tenant-branded capabilities (`'t`), covariant `Session<out Role>`, and `Tenant` effects installed **once** at the request/workflow boundary—zero manual `tenant_id` parameter threading through business logic. Nested `Tenant` handler shadowing is forbidden when `Tenant ∈ Δ`. Across `PersistedCps` yields, tenant integrity is cryptographically bound via `CpsTenantHeader` MAC and `DurableLease.reverify()` on resume.
- **Origin Milestone(s)**: M24, M32, M33, M34 (`06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md`, `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`).
- **Hard Pass/Fail Verification Check**: Verify effect-row rules (`P2.0`) and CPS frame serialization (`GSP2`). **PASS** iff `Tenant` shadowing is rejected, `'t` cannot escape its Rank-2 scope or cross tenant boundaries, `Session<out Role>` cannot escalate privilege, and CPS resume verifies `CpsTenantHeader` MAC. **FAIL** on any ambient tenant override or unverified resume.
- **Violation Error / Gate**: `E-EFF-SHADOWED-TENANT`, `E-EFF-TENANT-BRAND-MISMATCH`, `E-EFF-ROLE-ESCALATION` (`P2.0`).

#### Law 19 — Unified 4-Way Recovery & Idempotency Algebra
- **Exact Law Statement**: Every execution outcome belongs to the 4-way ordered lattice `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, governed by the **5-level idempotency lattice** and **8 Recovery Laws (R1–R8)**. Fatal `Halt(h)` MUST NEVER be caught or suppressed. `Retry` and `compensate` blocks MUST NEVER wrap `OpaqueNonIdem` / `OpaqueNonIdempotentE2` effects. `compensate` registration is forbidden inside `with Db.tx(...)` (`!CPS` barrier), and durable transactions use `with Db.tx(idempotency: key)` with atomic `CommittedOk -> Compensated` tombstones.
- **Origin Milestone(s)**: M23, M32, M33, M34 (`06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md`, `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`).
- **Hard Pass/Fail Verification Check**: Audit all error-handling, retry, saga, and transaction rules against R1–R8 and `!CPS` barriers. **PASS** iff `catch` cannot intercept `Halt`, `Retry`/`compensate` reject non-idempotent effects, `compensate` inside `Db.tx` is statically rejected, and durable `Db.tx` without `idempotency:` emits `W-IDEMP-MISSING`. **FAIL** if any R1–R8 law is weakened.
- **Violation Error / Gate**: `E-REC-CATCH-HALT`, `E-REC-RETRY-NON-IDEMPOTENT`, `E-REC-COMPENSATE-NON-IDEMPOTENT`, `E-REC-COMPENSATE-EXCEEDS-BUDGET`, `E-REC-COMPENSATE-IN-TX`, `W-IDEMP-MISSING` (`P3.0`); `E-EFF-CPS-IN-NONCPS` (`P2.0`).

---

### Pillar IV: Ecosystem & Anti-NIH Discipline (Laws 9, 10, 21, 22, 24)

#### Law 9 — Zero Arbitrary / Magic-Number Limits
- **Exact Law Statement**: Arbitrary, hardcoded operational limits and Wall 2 LOC caps are permanently banned across the entire language, compiler, verifier, and runtime. Every numeric bound MUST be classified into either **Class 1** (immutable physical, mathematical, cryptographic, or binary wire-protocol laws, e.g., SHA-256 32B, `GFVM1` 16B instruction width, `I256` width) or **Class 2** (configurable operational defaults declared in `APPENDIX_B_GIFT_TOML_LIMITS.toml` under `gift.toml [limits.*]`, overridable per workspace/profile).
- **Origin Milestone(s)**: M25, M26, M28, M34 (`11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md`, `APPENDIX_B_GIFT_TOML_LIMITS.toml`, ADR-038).
- **Hard Pass/Fail Verification Check**: Grep all new/modified spec sections for hardcoded ceilings (LOC caps, max retries, max frame bytes, max depth, timeouts, batch sizes). **PASS** iff 0 Wall 2 LOC caps exist and 100% of Class 2 defaults are registered in `APPENDIX_B_GIFT_TOML_LIMITS.toml` with explicit rationale. **FAIL** if any magic operational ceiling is hardcoded without `gift.toml [limits.*]` configurability.
- **Violation Error / Gate**: `GATE-LIMITS-ZERO-MAGIC` (Audit #1 Permanent Gate) and `E-SYN-MAX-DEPTH` / `W-MEM-STEP-STACK-HIGH` / `W-EFF-CPS-FRAME-LARGE` (driven strictly from `[limits.*]`).

#### Law 10 — Wheel-First Anti-NIH
- **Exact Law Statement**: Gift MUST reuse battle-tested, SOTA Rust and OSS crates/engines everywhere outside its **5 irreplaceable in-house moat components**: **(1)** `gift-syntax` / `gift-check` / `gift-memir`, **(2)** `gift-verifier` (Wall 2 minimal TCB), **(3)** `gift-vm` (`GFVM1` deterministic register VM), **(4)** `gift-runtime` Tier 2 DST deterministic scheduler, and **(5)** `gift-codegen-rust`. Reinventing cryptography, databases, HTTP/gRPC stacks, SMT solvers, full-text search, or serialization engines in-house is strictly forbidden.
- **Origin Milestone(s)**: M26, M27, M34 (`07_FROZEN_STDLIB_30_AND_ANTI_NIH.md`, ADR-037).
- **Hard Pass/Fail Verification Check**: Evaluate every proposed subsystem or runtime component against the 24-subsystem Reuse-vs-Build matrix and 4-tier dependency quarantine. **PASS** iff any non-moat capability delegates to a vetted SOTA Rust/OSS crate (e.g., `salsa`, `z3`/`cvc5`, `sqlx`/`postgres`, `duckdb`, `tantivy`, `ring`/`blake3`, `rustls`, `tonic`). **FAIL** if a proposal builds a custom wheel outside the 5 moat components.
- **Violation Error / Gate**: `GATE-ARCH-ANTI-NIH` (Audit #2 Permanent Gate).

#### Law 21 — Zero-Downtime Rolling Evolution
- **Exact Law Statement**: Every persisted `type`, `design`, and `PersistedCps<S>` checkpoint MUST support zero-downtime rolling upgrades across `N-1`/`N` fleet versions via: local `wire_name` BLAKE3 hashing (`GIFT:FIELD:V2`), opt-in trailing `#N` wire tags with permanent `#N: _` tombstones, machine-checked `schema.lock` compatibility diffs, and formal `EXPAND -> BACKFILL -> CONTRACT` zero-lock DDL / typestate migration calculus (`GSP2` live-frame preservation).
- **Origin Milestone(s)**: M30, M33, M34 (`14_GOD_TIER_SCHEMA_MIGRATION_AND_ROLLING_EVOLUTION.md`, `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, ADR-031).
- **Hard Pass/Fail Verification Check**: Verify wire-format compatibility, tombstone immutability, and live `GSP2` state-node retention on any schema or runtime evolution change. **PASS** iff no `#N` tag or `wire_name` is reused, no active `states` node held by live `GSP2` frames is dropped without migration, and `schema.lock` drift is caught at `P3.0`. **FAIL** if a breaking wire or state change can pass compile-time checks.
- **Violation Error / Gate**: `E-WIRE-SCHEMA-DRIFT`, `E-WIRE-TAG-COLLISION`, `E-WIRE-TOMBSTONE-REUSE`, `E-WIRE-STATE-EVOLUTION-BREAK` (`P3.0`).

#### Law 22 — Zero-RCE Supply Chain & Air-Gapped Comptime
- **Exact Law Statement**: Building, checking, or formatting a Gift project MUST NEVER execute arbitrary third-party native code (`build.rs` scripts and Rust-style procedural macros are permanently banned). All compile-time metaprogramming (`P3.75 const` and read-only `std.reflect`) runs inside air-gapped `gift-vm` Role 4 with strict fuel/arena budgets and zero IO/network access. Every dependency is pinned via `gift.lock` v2 and constrained by monotonic capability attenuation (`[dependencies.<pkg>.effects]` in `gift.toml`).
- **Origin Milestone(s)**: M23, M32, M33, M34 (`16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md`, `05_GIFT_VM_GFVM1_SPEC.md`, ADR-035).
- **Hard Pass/Fail Verification Check**: Audit any build-time, macro, reflection, or package-manager proposal. **PASS** iff zero host-code execution hooks exist at compile time, `std.reflect` cannot inspect `opaque type` internals or escape to runtime, and dependencies cannot escalate effects beyond their `gift.toml` budget. **FAIL** if any compile-time RCE or ambient-authority vector is introduced.
- **Violation Error / Gate**: `E-SEC-DEP-EFFECT-ESCALATION` (`P3.0`); `E-REFLECT-OPAQUE-TYPE`, `E-REFLECT-RUNTIME-ESCAPE`, `E-REFLECT-CONST-FUEL-EXCEEDED` (`P3.75`).

#### Law 24 — Single Shared Cargo Cache
- **Exact Law Statement**: Whenever Rust toolchain implementation, testing, or verification resumes in future implementation milestones, 100% of Cargo builds and tests MUST share a single `CARGO_TARGET_DIR` and `CARGO_HOME` to prevent duplicate `target/` disk bloat, and zero `target/` directories or build artifacts may ever be bundled into specification or release ZIP archives.
- **Origin Milestone(s)**: M31, M34 (`00_INDEX.md`, `APPENDIX_C_MILESTONE_1_TO_34_LEDGER.md`).
- **Hard Pass/Fail Verification Check**: Inspect workspace scripts, CI configs, and archive packaging checklists. **PASS** iff a single shared `CARGO_TARGET_DIR` / `CARGO_HOME` is configured and packaged archives contain 0 bytes of `target/` build outputs. **FAIL** if per-crate/per-task duplicate `target/` directories are created or archived.
- **Violation Error / Gate**: `GATE-OPS-SINGLE-CARGO-CACHE` (Build & Packaging Hygiene Gate).

---

### Pillar V: Knowledge & SSOT Integrity (Laws 2, 3, 23, 25)

#### Law 2 — Pure Design First (When Directed)
- **Exact Law Statement**: While operating in pure top-level design, specification, or audit mode, DO NOT write, modify, or compile Rust implementation code. Concentrate 100% of effort on grammar, formal semantics, type/effect/verification rules, stdlib API contracts, diagnostics, and architectural coherence until the design is explicitly frozen for implementation.
- **Origin Milestone(s)**: M28–M30, M32–M34 (`APPENDIX_C_MILESTONE_1_TO_34_LEDGER.md`).
- **Hard Pass/Fail Verification Check**: Inspect all files created or modified during a design milestone. **PASS** iff zero `.rs` implementation files or `cargo build`/`cargo test` mutations are executed during pure-design mode. **FAIL** if implementation code is interleaved prematurely.
- **Violation Error / Gate**: `GATE-GOV-PURE-DESIGN` (Milestone Scope Gate).

#### Law 3 — Full Knowledge & Rationale Preservation
- **Exact Law Statement**: Every significant architectural judgment, rejected alternative, hostile-panel counterexample, and Pareto trade-off MUST be permanently recorded in structured Architecture Decision Records (`ADR-001..ADR-042+`) and the Pareto Decision Ledger. Past trade-offs are permanent institutional knowledge; never delete or overwrite rationale without recording a formal superseding ADR.
- **Origin Milestone(s)**: M33, M34 (`ADR_PART1`–`ADR_PART5`, `02_PARETO_DECISION_LEDGER_15.md`, `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md`).
- **Hard Pass/Fail Verification Check**: Verify that every non-trivial design choice or revision in M35+ is accompanied by an ADR entry citing context, alternatives rejected, Pareto scores, and consequences. **PASS** iff 100% of architectural decisions trace to a numbered ADR with zero undocumented rationale loss. **FAIL** if a decision changes the spec without an ADR.
- **Violation Error / Gate**: `GATE-GOV-ADR-REQUIRED` (Architecture Governance Gate).

#### Law 23 — Human-AI Co-Authoring & Diagnostic Excellence
- **Exact Law Statement**: Gift is co-designed for both human clarity and maximal LLM `pass@1` reliability: first-class `decide "..."` typed holes for structured Human-AI collaboration, compact `GFI1 v2` interface stubs for minimal context-window token load, 72+ orthogonal `gift.diag.v1` NDJSON diagnostic codes with `GFTSPAN2` zero-leakage source symbolication (never leaking generated Rust internals), `spec_immutable: true` anti-spec-weakening locks, `MachineApplicable` byte-span fix edits, MARCO MUS runnable counterexamples, and **Zero Column Alignment** in `gift fmt` for $O(1)$ diff locality.
- **Origin Milestone(s)**: M23, M32, M33, M34 (`09_DX_AI_AUTHORING_AND_SMT_RESCUE.md`, `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, `22_GOD_TIER_HUMAN_AI_SYNERGY_AND_HALLUCINATION_IMMUNITY.md`).
- **Hard Pass/Fail Verification Check**: Audit every new error/warning, formatter rule, and IDE/AI surface. **PASS** iff every new diagnostic conforms to `gift.diag.v1`, uses an orthogonal non-reused code ID, sets `spec_immutable: true` on all verification/safety errors, leaks zero `.rs` internals, and preserves $O(1)$ diff locality under `gift fmt`. **FAIL** on any uncoded error, Rust-leakage span, or column-alignment rule.
- **Violation Error / Gate**: `GATE-DIAG-V1-CONTRACT` (Diagnostic Constitution Gate) and `GATE-FMT-O1-DIFF` (Formatter Diff-Locality Gate).

#### Law 25 — 100% Zero-Drift SSOT Archive
- **Exact Law Statement**: Every milestone MUST leave the complete offline Master Specification archive 100% internally consistent across all chapters (`00`–`28+`), all ADRs (`ADR-001+`), `APPENDIX_A_FROZEN_EBNF.ebnf`, `APPENDIX_B_GIFT_TOML_LIMITS.toml`, `APPENDIX_C` Milestone Ledger, the diagnostic catalog (72+ codes), `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md`, and all Crown-Jewel / M33 masterpiece `.gift` examples. Zero stale keywords, zero legacy `@` syntax, zero mismatched error codes, and zero conflicting limits may survive a freeze.
- **Origin Milestone(s)**: M27, M33, M34 (`27_GOD_TIER_THIRD_HOSTILE_AUDIT_FINAL_VERIFICATION.md`, `00_INDEX.md`).
- **Hard Pass/Fail Verification Check**: Run a cross-document consistency sweep across EBNF, `gift.toml`, Diagnostic Catalog, Reference Card, Stdlib Catalog, and `.gift` examples. **PASS** iff 0 drift findings exist across keyword count (30), construct count (7), diagnostic count & IDs, limit keys, and example syntax. **FAIL** on any cross-file contradiction.
- **Violation Error / Gate**: `GATE-SSOT-ZERO-DRIFT` (Final Release Freeze Gate).

---

## Part 2: The Mandatory 5-Dimension Pareto Rubric

Every proposed language feature, syntax adjustment, stdlib addition, formal-engine rule, or runtime design in M35+ MUST be scored quantitatively on **all 5 Pareto dimensions** (`0` to `10` scale) and compared against the current Gift v1.0 baseline (or rejected alternatives).

### 2.1 Dimension Definitions, Quantitative Anchors & Hard Veto Floors

| # | Dimension | What It Measures | Score `10` (God-Tier Anchor) | Score `7` (Acceptable Floor) | Hard Veto Floor |
| :-: | :--- | :--- | :--- | :--- | :-: |
| **D1** | **Human Readability** | First-glance comprehension by a senior engineer unfamiliar with the codebase; visual cleanliness; absence of sigil/nesting noise. | Reads like crisp executable domain intent; max nesting $\le 4$; zero sigil clutter (`@`, `::<T>`, `'a`); Lexer-enforced naming makes types vs values unmistakable. | Clear intent with minor unfamiliar domain concepts; nesting $\le 6$; zero syntactic ambiguity. | **$\ge 7.5$** |
| **D2** | **Expressiveness / LOC Density** | Ratio of verified domain invariants + business behavior expressed per line of code, without hiding critical control-flow or failure paths. | Matches or beats Gift v1.0 Crown-Jewel density (`-69.2%` LOC vs M28 baseline) while preserving explicit `?`, `var`, and `spec` auditability. | Concise with zero boilerplate repetition (no manual derives, no manual `tenant_id` threading, no `Ok(...)` wrapping). | **$\ge 7.5$** |
| **D3** | **Formal Soundness & Proof Automation** | Mathematical rigor in $\lambda_{\text{Gift}}$ v2, SMT/Tier 1–3 discharge rate, MARCO MUS counterexample quality, and Evidence Lattice integrity. | Mechanizable preservation/progress in $\lambda_{\text{Gift}}$ v2; decidable fragment (QF_LIA/BV/Arrays) discharges automatically; zero proof laundering; explicit residual risk if touching the 5 Laws. | Sound typing/effect rules with clear VC generation and deterministic fallback to `by dst` or bounded `by trust`. | **$\ge 8.5$** |
| **D4** | **LLM `pass@1` & Diff Locality** | Probability a frontier LLM generates valid, compiling Gift code on the first attempt (`pass@1`), plus $O(1)$ minimal diff footprint under refactoring. | $>95\%$ LLM `pass@1`; 1-to-1 delimiter orthogonality (`<T>` vs `[i]`); zero whitespace sensitivity; `MachineApplicable` diagnostics; $O(1)$ single-line diffs (Zero Column Alignment). | $>90\%$ LLM `pass@1`; unambiguous LL(2) grammar; localized edits without cascading rewrites. | **$\ge 8.0$** |
| **D5** | **Zero-Cost / Zero-TCB-Bloat Lowering** | Runtime overhead (allocations, vtables, dynamic dispatch) and Trusted Computing Base growth in Wall 2 (`gift-verifier`). | Zero runtime overhead (monomorphized, zero-vtable, zero-`alloc` in Zone A, zero-`unsafe` Rust-0); **+0 LOC / +0 crates** added to Wall 2 `{syn, sha2}` TCB. | Bounded, statically budgeted overhead in Zone B/C only; strictly **+0 crates** added to Wall 2 TCB. | **$\ge 8.5$** |

### 2.2 Pareto Dominance & Trade-Off Rules

1. **Hard Veto Rule**: Any proposal scoring **below the Hard Veto Floor** on *any single dimension* (D1 $< 7.5$, D2 $< 7.5$, D3 $< 8.5$, D4 $< 8.0$, or D5 $< 8.5$) is **automatically rejected**, regardless of how high its composite average is.
2. **Strict Pareto Improvement Rule**: Relative to the current frozen Gift v1.0 baseline, an accepted proposal MUST either:
   - **Strictly dominate** (improve $\ge 1$ dimension with **0 regression** on all other dimensions), OR
   - If a controlled trade-off reduces one dimension by $\le 0.5$ points while remaining above its Hard Veto Floor, it MUST improve at least one other dimension by $\ge 1.5$ points AND record a signed **ADR** justifying why no Pareto-dominant alternative exists (enforcing Law 1 & Law 3).
3. **Anti-Complexity-Excuse Rule (Law 1 Coupling)**: A proposal MUST NEVER trade away D1 (Human Readability), D2 (Expressiveness), or D4 (LLM `pass@1`) to gain compiler implementation convenience. Only genuine D3 (Formal Soundness) or D5 (Zero-TCB-Bloat) invariants may constrain surface ergonomics.

### 2.3 Mandatory Proposal Scorecard Template

Every M35+ RFC or audit item MUST embed this completed table:

```markdown
| Proposal / Change | D1 Readability (≥7.5) | D2 LOC Density (≥7.5) | D3 Soundness (≥8.5) | D4 LLM pass@1 (≥8.0) | D5 Zero-Cost/TCB (≥8.5) | Composite (/50) | Verdict | ADR Ref |
| :--- | :-: | :-: | :-: | :-: | :-: | :-: | :--- | :--- |
| `<Proposal Name>` | `X.X` | `X.X` | `X.X` | `X.X` | `X.X` | `XX.X` | PASS / REJECT | `ADR-XXX` |
```

---

## Part 3: The Continuous Audit Protocol (Mandatory for M35+)

Every future milestone (M35 and beyond) MUST execute all four gates in strict sequence before any specification document, EBNF production, stdlib signature, diagnostic code, or archive ZIP is declared frozen.

### Gate 1: Pre-Design Scope & Constitutional Intake (Before Authoring)
- [ ] **Pure-Design Lock Check (Law 2)**: Confirm whether the milestone is pure design (zero `.rs` writes/builds) or authorized implementation (requiring Law 24 single shared `CARGO_TARGET_DIR` / `CARGO_HOME`).
- [ ] **Anti-NIH & Limits Pre-Check (Laws 9, 10)**: Confirm whether any proposed subsystem belongs inside the 5 irreplaceable moat components; if outside, name the SOTA Rust/OSS crate to reuse. Classify every numeric parameter as Class 1 (immutable law) or Class 2 (`gift.toml [limits.*]`).
- [ ] **Surface Budget Check (Laws 4, 5, 6, 7, 8)**: Confirm zero `@` tokens, zero new top-level constructs beyond the 7, zero new global reserved words beyond the 30, strict `UpperIdent`/`LowerIdent` compliance, and zero banned operators.

### Gate 2: Mid-Flight Adversarial & Cross-Feature Coherence Check (During Authoring)
- [ ] **Hostile Panel Collision Sweep**: Test the proposed change against all known cross-feature collision zones:
  - *Grammar / Parser*: LL(2) $O(N)$ conflict-freedom, `FOLLOW_TYPE_ARGS` `<T>` disambiguation, Pratt precedence, virtual `;`.
  - *Typestate × CPS × Recovery (Laws 16, 18, 19)*: `StaleView<D<S>>` decay across yields, `!CPS` barriers inside `Db.tx`, R1–R8 recovery laws, `CpsTenantHeader` MAC verification.
  - *IFC × Comptime × Reflection (Laws 14, 22)*: `Secret<T>`/`SealedPii<T>` non-interference, `opaque type` encapsulation under `std.reflect`, air-gapped `gift-vm` Role 4 fuel budgets.
  - *Verification × Wall 2 TCB (Laws 11, 12, 13)*: Lossless lowering to `M0-ANF`/`GFC1 v2`, +0 Wall 2 `{syn, sha2}` bloat, strict `Proven > Dst > Trust` lattice, honest residual-risk disclosure against the 5 Fundamental Impossibilities.
  - *Evolution × Financial Exactness (Laws 17, 20, 21)*: `RelPlan` RLS/pre-RRF tenant filtering, `Decimal<S>`/`Money<C>`/`FxQuote` exactness, `schema.lock` + `#N: _` tombstone + `GSP2` live-frame safety.
- [ ] **5-Dimension Pareto Scorecard**: Score the proposal on D1–D5; verify all 5 Hard Veto Floors pass and Pareto non-dominance holds.

### Gate 3: Pre-Freeze 25-Law Verification & Diagnostic Audit (Before Freezing)
- [ ] **Full 25-Law Pass/Fail Matrix**: Run every single Hard Pass/Fail Verification Check for Laws L01–L25 and record `PASS` (zero waivers allowed without explicit CTO constitutional amendment).
- [ ] **Diagnostic Constitution Sync (Law 23)**: For every new static error or warning, assign an orthogonal non-reused code ID (`E-*` / `W-*`) in `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md`, specify its `gift.diag.v1` JSON schema, `applicability`, `spec_immutable` flag, and confirm zero `.rs` leakage.
- [ ] **ADR Preservation (Law 3)**: Append a numbered ADR (`ADR-043+`) documenting every architectural decision, rejected alternative, counterexample, and Pareto justification.

### Gate 4: Zero-Drift SSOT Archive Closure (At Freeze)
- [ ] **Cross-File SSOT Reconciliation (Law 25)**: Synchronize all affected master artifacts so zero contradiction exists across:
  1. `00_INDEX.md` (file catalog & counts)
  2. `APPENDIX_A_FROZEN_EBNF.ebnf` (7 constructs, 30 global keywords, LL(2))
  3. `APPENDIX_B_GIFT_TOML_LIMITS.toml` (all Class 2 limits)
  4. `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (canonical cheat sheet)
  5. `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` (canonical diagnostic count & index)
  6. `19_GOD_TIER_FROZEN_STDLIB_30_EXACT_SIGNATURES.md` (stdlib API contracts)
  7. `examples/*.gift` and `24_GOD_TIER_END_TO_END_MASTERPIECES_M33.md` (100% valid surface syntax)
  8. `APPENDIX_C_MILESTONE_1_TO_34_LEDGER.md` (updated milestone ledger)
- [ ] **Archive Hygiene (Law 24)**: Confirm zero `target/` directories, zero temporary scratch files, and zero stale pre-freeze drafts exist in the deliverable bundle.
- [ ] **Final Audit Sign-Off Block**: Record milestone ID, date, 25/25 Law Pass status, Pareto Scorecard composite, ADR range added, and SSOT zero-drift confirmation.

---

### Milestone Audit Sign-Off Template (Append to Every M35+ Freeze Report)

```markdown
## Supreme Audit Constitution Sign-Off — Milestone M<XX>
- **Date**: YYYY-MM-DD
- **Mode**: Pure Design (Law 2) | Authorized Implementation (Law 24)
- **25-Law Audit Result**: 25 / 25 PASS (0 Violations)
- **Pareto Scorecard**: D1=X.X | D2=X.X | D3=X.X | D4=X.X | D5=X.X (All Veto Floors Cleared)
- **ADRs Recorded**: ADR-0XX .. ADR-0YY
- **Diagnostic Catalog Count**: 72 + N codes (Zero Code Reuse, `gift.diag.v1` Compliant)
- **SSOT Zero-Drift Sweep**: PASS (`00_INDEX`, `EBNF`, `gift.toml`, `RefCard`, `Stdlib`, `Examples` 100% Synced)
```
