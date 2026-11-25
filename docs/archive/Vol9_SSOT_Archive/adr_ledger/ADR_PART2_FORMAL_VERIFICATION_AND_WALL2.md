# Gift v1.0 Master Specification — Architecture Decision Record (ADR) Encyclopedia
## Part 2: Formal Verification, Proof Calculus, SMT Solvers, Wall 2 TCB, `spec`, and Safe Compile-Time Metaprogramming (ADR-012 – ADR-020)

**Document ID:** `GIFT-SPEC-M33-ADR-PART2`  
**Status:** Architecture-Frozen, Adversarially Hardened Single Source of Truth (SSOT)  
**Scope:** Milestones 1–32 (`gift-verify`, `gift-verifier` Wall 2, `GFC1 v2`, `spec`, Evidence Lattice, Hoare Frame Law, SMT Timeout Rescue, `P3.75` `const` & `std.reflect`)  
**Companion Volumes:** `ADR_PART1_LANGUAGE_CORE_AND_MEMORY.md` (ADR-001–ADR-011), `ADR_PART3_RUNTIME_DISTRIBUTED_AND_OPS.md` (ADR-021+)

---

## Executive Index of Decisions

| ADR | Title | Primary Milestones | Core Architectural Lock |
| :--- | :--- | :--- | :--- |
| **ADR-012** | Dual-Wall Architecture vs. Single-Prover Trust | M15–M22, M26 | Untrusted Tier 1/2/3 solvers + compiler emit `core_m0` + `GFC1 v2`; independent Wall 2 `gift-verifier` re-extracts VCs from Rust AST and checks proofs in closed `{gift-verifier, rustc, syn, sha2}` TCB. |
| **ADR-013** | Permanent Removal of Arbitrary Wall 2 LOC Caps | M18, M21, M23–M27 | Eliminates arbitrary LOC caps (`1,800 -> 2,200 -> 3,500 -> None`); governs Wall 2 strictly by `{syn, sha2}` dependency quarantine, `#![forbid(unsafe_code)]`, zero search/I/O, polynomial complexity, and red-team/fuzzing gates. |
| **ADR-014** | `GFC1 v2` Proof Calculus vs. `QF_ALIA` / Coq-Lean Kernel | M20–M25, M27 | Ground checkable calculus: RUP (`0x02`), `EqChain`/2-rule ADT (`0x03–0x05`), `I256` Farkas (`0x06`), core axioms (`0x07–0x09`), `PolyCone`/`IntervalCert` (`0x0A–0x0B`), and collection/undo axioms (`0x10–0x19`, evolved from M23 `0x07–0x0F`). |
| **ADR-015** | Tier 1 In-Process Solver & `carcara` + Pre-Normalization | M21–M24, M26 | ~1,450 LOC `<5ms` pure-Rust Tier 1 (CDCL(T) + EUF/ADT + `QF_IDL` SPFA) replacing 15k-LOC Simplex/B&B; persistent SMT-LIB2 subprocess pool + `carcara` + pre-normalization replacing 12-rule custom Alethe translator. |
| **ADR-016** | Unified 9-Clause `spec` Construct vs. Fragmented Tools | M28–M30, M32 | Zero-`@` unified `spec` with 9 clauses (`when`/`must`/`forbid`/`conserves`/`eventually`+`within`/`unique`/`example`/`property`/`simulate`), uniform `by` evidence, 5-layer `on` scoping, and 5 simultaneous projections. |
| **ADR-017** | Strict Evidence Lattice & Hoare Structural Frame Law | M22, M30, M32 | `Proven > Dst > Trust` transitivity (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, `VerifiedModulo`); immutable bare fields vs. `var` fields inside `design` + compiler-inferred `modifies` frame summaries. |
| **ADR-018** | `by trust` Governance, 14-Day Warning & Audited Hotfix | M26, M28–M30, M32 | Mandatory 3-field `by trust(reason, ticket, expires)` lowering to checked `CoreErr`, 14-day `W-SPEC-TRUST-EXPIRING-SOON`, and `--emergency-hotfix --incident` logging `TrustExpiredOverride` to `GFAUDIT1`. |
| **ADR-019** | SMT Timeout Rescue & Zero-Trust AI CEGIS Loop | M23–M26, M28–M30 | Progressive LSP verification, `gift verify --explain`, `MARCO` MUS runnable counterexamples, zero-trust AI CEGIS ghost-lemma synthesis (`spec_immutable: true`), and Dev Guard (`0xFF`) vs. `--strict` fail-closed. |
| **ADR-020** | Macro-Free Safe Compile-Time Metaprogramming (`P3.75`) | M32 | Contextual `const` evaluated at `P3.75` in air-gapped `gift-vm` Role 4 + read-only comptime `std.reflect` with `opaque`/`Secret<T>`/RTTI firewalls; total pre-P6 erasure proves **+0 LOC Wall 2 TCB**. |

---

## ADR-012: Dual-Wall Architecture (Untrusted Tier 1/2/3 Solvers + Independent Wall 2 `gift-verifier`) vs. Single-Prover Trust

- **Status:** Locked (Milestones 15–22, reconciled M26–M27)
- **Affected Layers & Crates:** L3 (`gift-verify`, `gift-codegen-rust`), Wall 2 (`gift-verifier`), L4/L5 (`gift-cli`, `gift-vm`)
- **Governing Principles:** CTO Principle #3 (5 Irreplaceable Moat Components), Fundamental Law #4 (Hardware/OS/Compiler *Trusting Trust* Defense)

### 1. Context
Production verification toolchains (e.g., Dafny/Boogie, F\*, Verus, Kani, Prusti) historically suffer from a severe Trusted Computing Base (TCB) explosion: a developer must trust the frontend parser, the type/effect checker, the IR lowering passes, the Verification Condition (VC) generator, the SMT-LIB2 encoder, the C++ SMT solver (hundreds of thousands of lines of `Z3` or `cvc5`), and the backend code generator. A single bug in *any* of these components—such as an unsound VC encoding, a mismatched overflow model between SMT and Rust codegen, or a solver soundness bug—can silently certify a broken financial ledger or invariant-violating state machine.

Gift v1.0 targets mission-critical, high-value stateful backends (sharded ledgers, escrow engines, multi-tenant authorization, HFT matching engines) where Zone A (`core_m0`) invariants such as conservation of funds (`conserves`) and taint isolation (`Untrusted<T>` -> `Verified<T>`) must hold with mathematical rigor, even under adversarial compiler/solver bugs or aggressive incremental caching.

### 2. Considered Options
| Option | Architecture | TCB Size & Composition | Independent Codegen Audit? | Soundness Failure Blast Radius |
| :--- | :--- | :--- | :--- | :--- |
| **Option A (Locked): Dual-Wall Proof-Carrying Architecture** | Untrusted Wall 1 (`gift-syntax`, `gift-check`, `gift-memir`, `gift-verify` Tier 1/2/3, `gift-codegen-rust`) emits `core_m0` Rust + `GFC1 v2` proof certificates; independent Wall 2 (`gift-verifier`) parses the emitted Rust AST via `syn`, independently re-extracts VCs (`ExtractVC`), and checks `GFC1 v2` proofs + structural invariants. | Minimal closed TCB: `{gift-verifier, rustc, syn, sha2}` (plus hardware/OS, mitigated via 3-way DDC). | **Yes** — Wall 2 audits the *actual* generated `core_m0` Rust AST, not an intermediate IR. | Compiler, VC-gen, and SMT solver bugs are **caught and rejected** fail-closed at Wall 2. |
| **Option B: Single-Prover Trust (Dafny / Verus / Kani Model)** | Compiler translates AST/HIR directly to SMT-LIB2, invokes Z3/cvc5, trusts `unsat` exit code, and emits executable code in a separate pass. | Massive (>1.5M LOC): entire Gift compiler + VC generator + `Z3`/`cvc5` C++ codebase + `rustc`. | **No** — semantic drift between VC-gen and Rust codegen goes undetected. | Any solver bug, translation bug, or cache corruption silently ships unsound binaries. |
| **Option C: Interactive Theorem Prover Backend (Coq / Lean 4 Extraction)** | Lower Gift Zone A into Coq/Lean 4 terms, check proofs inside Coq/Lean kernel, extract Rust/OCaml. | Medium-large (Coq/Lean kernel + extraction bridge + OCaml/Rust runtime). | **Partial** — extraction bridge from Coq/Lean to zero-alloc `no_std` Rust remains unverified. | Extraction mismatch, prohibitive compilation latency, and unusable developer ergonomics. |

### 3. Rejected Alternatives & Exact Failure Modes
1. **Single-Prover Trust (Option B) — Five Concrete Failure Modes:**
   - **Failure Mode 1 (VC-to-Codegen Semantic Drift):** The compiler encodes checked addition `+?` as unbounded mathematical integer addition in SMT-LIB2 while emitting wrapping or saturating arithmetic in Rust, or drops a precondition check during an optimization pass. Because the verifier never inspects the emitted Rust, the proof passes while production code overflows.
   - **Failure Mode 2 (SMT Solver Soundness Bugs):** `Z3` and `cvc5` are >500k LOC C++ engines with regular historical soundness bugs in bitvectors, nonlinear arithmetic, and theory combinations. Trusting a bare `unsat` string makes every solver bug a silent security vulnerability.
   - **Failure Mode 3 (Tautological / Vacuous Spec Acceptance):** A malformed `when` or contradictory assumption in an SMT context causes `unsat` trivially (`False ==> P`), certifying dead or vacuously true transitions.
   - **Failure Mode 4 (In-Process C++ FFI Contamination):** Linking `z3-sys` or `cvc5-sys` into the compiler/LSP process exposes the host to C++ segfaults, memory corruption, and non-deterministic allocator behavior.
   - **Failure Mode 5 (Cache Poisoning):** Compromised or stale `.gift_cache/proofs.bin` entries could bypass verification if not bound cryptographically to the final emitted AST and VC hashes.
2. **Coq/Lean Extraction (Option C) — Failure Modes:**
   - Violates sub-50ms dev ergonomics and zero-allocation `#![no_std]` `core_m0` ABI predictability; requires maintaining a trusted extraction pipeline into Rust's borrow checker (`rustc` NLL), shifting rather than eliminating the codegen trust gap.

### 4. Locked Decision
Gift v1.0 permanently locks the **Dual-Wall Architecture** separating **Untrusted Proof Synthesis (Wall 1)** from **Independent Proof & Structural Verification (Wall 2)**:

1. **Wall 1 (Untrusted Synthesis Pipeline — `P0`–`P7`):**
   - Comprises `gift-syntax`, `gift-check`, `gift-memir`, `gift-verify` (Tier 1 in-process solver, Tier 2 warm `z3`/`cvc5` subprocess pool + `carcara`, Tier 3 async Z3 Spacer CHC), and `gift-codegen-rust`.
   - Emits: (a) pure, total, deterministic, `#![no_std]`, `#![forbid(unsafe_code)]` Rust code in `core_m0` conforming to the strict 5-shape pure-DAG `M0-ANF` subset and uniform 5-arg `core_m0` ABI (`step`, `step_slice`, `step_in_place`); and (b) a binary `GFC1 v2` proof certificate bound via SHA-256.
   - Wall 1 may use arbitrarily complex heuristics, caching (`GFTPC001` via BLAKE3), parallel subprocesses, or AI CEGIS lemma synthesis; **none of Wall 1 is trusted**.
2. **Wall 2 (Independent Trusted Verifier — `P8`, `gift-verifier`):**
   - Pure-function entry point `verify_bundle(&[u8], ...)` with zero I/O, zero network, zero solver, and zero search.
   - Parses the emitted `core_m0` Rust source directly via `syn`, enforces structural/lexical constraints (`M0-ANF` purity, `#![forbid(unsafe_code)]`, `TaintGate` witnesses, `OneShotLease` linear consumption, `StepCtx`/`CoreErr` ABI, static stack bound `<= target.thread_stack_bytes / 4`, canonical `seam_freeze`).
   - Independently runs `ExtractVC(syn::ItemFn)` to reconstruct the exact Verification Condition `vc_sha256` directly from the Rust AST, compares `ast_fn_sha256` and `vc_sha256` against the `GFC1 v2` 80-byte header using SHA-256 (`GIFT:FN:V1\0`, `GIFT:VC:V1\0`), and checks every proof step in `GFC1 v2`.
   - Independently evaluates `AntiTautologyWitness` (both `SAT(spec)` and `SAT(!spec)` concrete models) using checked `core_m0` arithmetic parity, binding `pred_ast_sha256` (`GIFT:PRED:V1\0`) without invoking Z3.
3. **Cryptographic Wall Separation:**
   - **SHA-256 ONLY** inside Wall 2 TCB (`GFC1 v2`, `GFI1 v2`, `seam_freeze`, `ast_fn_sha256`, `vc_sha256`, `pred_ast_sha256`, offline sysroot/packs).
   - **BLAKE3 ONLY** outside Wall 2 (`GFTSPAN2`, `GSP2`, `GFTREC01`, `GFPLG1`, `GFENV1`, `GFAUDIT1`, `GFSHRED1`, `GFCAS2`, `GFTPC001`, `gift.lock v2`).
4. **End-to-End Soundness Theorem (M22 Track 3):**
   - Under the closed TCB `{gift-verifier, rustc, syn, sha2}`, acceptance of `(core_m0.rs, cert.gfc1)` by `gift-verifier` and successful compilation by `rustc -F unsafe_code` mathematically guarantees: (i) overflow immunity, (ii) deterministic termination of every `step*` call, (iii) inductive preservation of all `must`, `forbid`, `conserves`, and `unique` laws across all reachable states, and (iv) non-vacuity of `when` predicates.
   - To mitigate the residual `rustc`/LLVM *Trusting Trust* surface (Fundamental Law #4), production releases pair Wall 2 with **3-Way Diverse Double-Compiling (DDC)**: Path A (`rustc`/LLVM) vs. Path B (`rustc_codegen_cranelift`) vs. Path C (`gift-vm` `GFVM1` zero-`rustc` bytecode oracle), verifying bit-identical `GFCBOR1` state transitions and `BLAKE3("GIFT:VM:TRACE:V1\0")` traces.

### 5. Formal & Practical Consequences
- **Formal:** Decouples proof *search* complexity (undecidable/NP-hard) from proof *checking* complexity (deterministic polynomial time). Any soundness bug in `gift-verify`, `z3`, `cvc5`, `carcara`, or `gift-codegen-rust` produces an invalid `GFC1 v2` certificate or mismatched `vc_sha256` and is rejected by Wall 2.
- **Practical:** Enables rapid, aggressive innovation in Wall 1 (new solver tactics, AI CEGIS lemma synthesis, faster caching, parallel subprocesses) with zero risk of compromising soundness.
- **Trade-off:** Requires `core_m0` codegen to emit clean, canonical `M0-ANF` Rust so `syn`-based `ExtractVC` remains simple and deterministic, and requires Wall 1 to translate external solver proofs (`cvc5` Alethe) into `GFC1 v2` for `--strict`/`--release` builds.

### 6. Cross-References
- **ADRs:** ADR-013 (Wall 2 Governance & LOC Cap Removal), ADR-014 (`GFC1 v2` Calculus), ADR-015 (Tier 1/2/3 Solvers), ADR-019 (Dev `0xFF` vs. `--strict` Fail-Closed), ADR-020 (`+0 LOC` Wall 2 Proof for `const`).
- **Master Spec:** `03_FORMAL_THEORY_3ZONE_MVS2A.md` (§2.3), `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (§1, §3, §4), `05_GIFT_VM_GFVM1_SPEC.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #4).

---

## ADR-013: Permanent Removal of Arbitrary Wall 2 LOC Caps While Enforcing Strict `{syn, sha2}` Dependency Hygiene

- **Status:** Locked (Milestones 25–27; supersedes M18/M21/M23/M24 LOC ceilings)
- **Affected Layers & Crates:** Wall 2 (`gift-verifier`), CI (`tcb_audit.rs`, `redteam.rs`, `bolero` fuzz targets)
- **Governing Principles:** CTO Principle #1 (Zero Arbitrary / Magic-Number Limits), Forensic Errata `MZ-01..MZ-13`

### 1. Context
Across Milestones 18 through 24, the Gift specification repeatedly attempted to guard Wall 2 (`gift-verifier`) auditability by imposing hard Lines-of-Code (LOC) ceilings in CI:
- **Milestone 18:** Initial aspirational target of `~1,580 LOC`.
- **Milestone 20 -> 21:** Whole-tool audit revealed M20's design would bloat to `~4,145 LOC` plus a `~15k LOC` `num-bigint` dependency. M21 Track 2 trimmed Wall 2 back by locking `M0-ANF`, hand-written 65-LOC `[u64; 4]` `I256` Farkas, and stripping `num-bigint`/`toml`/`blake3`, setting a target of `1,780 LOC` (`<= 1,800` / `<= 2,000 LOC` CI cap).
- **Milestone 23:** Track 3 discovered a critical soundness gap (`BoundedMap` VC re-extraction) requiring 9 $O(1)$ ground axiom schemas plus `stack_bound.rs` (`~85 LOC`). The CTO recalibrated the hard ceiling to **`<= 2,200 LOC`**.
- **Milestone 24:** Track 7's brutal reality check exposed that a complete, non-golfed `syn` AST extractor + structural auditor + wire parser + proof kernel honestly requires `~3,100 LOC`, forcing another recalibration to **`<= 3,500 LOC`** (`<= 2,200` proof kernel + `<= 1,300` AST/structural audit).
- **Milestone 25 & 26:** Unlocking nonlinear arithmetic (`0x0A PolyCone` over in-crate safe `BigInt`, `0x0B IntervalCert` over in-crate safe `BigRat`) and HFT undo-journal verification (`0x19 SlabUndoInv`) exposed the fundamental flaw of LOC caps: **LOC is a broken proxy for TCB security**, and every legitimate capability unlock forced an arbitrary bump of the magic number.

### 2. Considered Options
| Option | Governance Model | Dependency Boundary | Security & Auditability Signal |
| :--- | :--- | :--- | :--- |
| **Option A (Locked): Zero Arbitrary LOC Caps + 6 Structural/Dependency/Complexity Invariants** | Permanently abolish all LOC caps (`MZ-01..MZ-13`). Govern Wall 2 by closed dependency set `{syn, sha2}`, `#![forbid(unsafe_code)]`, panic-free lints, zero solver/I/O, polynomial complexity, and red-team/fuzzing CI. | Strictly `{syn, sha2}` ONLY (zero `num-bigint`, `carcara`, `blake3`, `serde`, `toml`). | **High** — directly measures attack surface, soundness invariants, and panic freedom. |
| **Option B: Escalating Hard CI LOC Caps (`1,800 -> 2,200 -> 3,500 -> 5,000`)** | Keep a numeric LOC ceiling in CI and bump it whenever new opcodes or audits land. | `{syn, sha2}` | **Perverse** — incentivizes code golfing, compressed error handling, and skipping defensive edge-case checks. |
| **Option C: Split Wall 2 into Multiple Crates with External Math Crates** | Keep `gift-verifier-core` under `1,500 LOC` by delegating to `num-bigint`, `num-rational`, `serde`, `blake3`. | Large transitive dependency graph (>40k LOC hidden in `Cargo.lock`). | **Illusory** — hides TCB bloat behind `Cargo.toml` imports while expanding supply-chain attack surface. |

### 3. Rejected Alternatives & Exact Failure Modes
1. **Arbitrary Hard LOC Caps (Option B) — Four Concrete Failure Modes:**
   - **Failure Mode 1 (Code-Golfing & Audit Degradation):** Engineers facing a `3,500 LOC` CI cliff compress clear, explicit pattern matches and comments into dense, terse helper chains, *reducing* human auditability while technically obeying the line counter.
   - **Failure Mode 2 (Defensive Check Omission):** Explicit boundary checks in `wire.rs` (canonical varint validation, trailing-byte checks, overflow guards) consume lines; LOC pressure tempts developers to drop "unlikely" defensive checks.
   - **Failure Mode 3 (Capability Strangulation):** Legitimate, mathematically pure, polynomial-time checkers like `0x0A PolyCone` (exact sparse `BigInt` polynomial normalization) and `0x0B IntervalCert` (exact `BigRat` enclosure) cannot be added cleanly without arbitrary cap renegotiations.
   - **Failure Mode 4 (Cargo-Cult Metric):** 500 lines of recursive backtracking search or `unsafe` pointer arithmetic is infinitely more dangerous than 4,500 lines of flat, iterative, `#![forbid(unsafe_code)]`, panic-free algebraic verification.
2. **Externalizing Dependencies to Game LOC (Option C) — Failure Mode:**
   - Importing `num-bigint` (~15k LOC), `serde` (proc-macros), `toml`, `blake3` (SIMD/asm), or `carcara` (~25k LOC) silently inflates the real TCB by >50,000 LOC and introduces build-time proc-macro execution inside the TCB.

### 4. Locked Decision
Under **CTO Principle #1 (Zero Arbitrary / Magic-Number Limits)**, all LOC caps on Wall 2 `gift-verifier` (and across all compiler crates) are **permanently deleted**. Wall 2 is governed strictly by **six non-negotiable structural, dependency, and complexity invariants** enforced automatically on every PR:

1. **Zero-Unsafe & Panic-Free Rust Discipline:**
   - Crate root enforces `#![forbid(unsafe_code)]` and `#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::unwrap_used, clippy::expect_used, clippy::panic)]`.
   - All slice accesses use `.get(pos..end)` and all integer math uses checked/saturating operations.
2. **Closed 2-Crate Dependency Quarantine (`{syn, sha2}` ONLY):**
   - `tcb_audit.rs` parses `Cargo.lock` and fails CI if `gift-verifier` depends (directly or transitively, excluding `syn`'s minimal parser internals `proc-macro2`/`quote`/`unicode-ident` and `sha2`'s `digest`) on any crate outside `{syn, sha2}`.
   - Explicitly banned from Wall 2: `num-bigint`, `num-rational`, `carcara`, `blake3`, `serde`, `toml`, `tokio`, `regex`, and all C/C++ FFI crates.
   - `I256`, `BigInt` (for `0x0A PolyCone`), and `BigRat` (for `0x0B IntervalCert`) are implemented as small, self-contained, `#![forbid(unsafe_code)]` in-crate modules with checked arithmetic.
3. **Pure Deterministic Checker (Zero Search, Zero I/O, Zero Nondeterminism):**
   - Single pure entry point `verify_bundle(&[u8], ...)` operating strictly on borrowed byte slices; zero filesystem reads, zero network calls, zero clocks, zero RNG, zero hash-map iteration nondeterminism (`BTreeMap` or dense `Vec` indices only), and zero proof search/backtracking.
4. **Deterministic Polynomial Complexity & Class 1 Anti-DoS Bounds:**
   - Iterative-only decoding and evaluation over topologically sorted acyclic DAGs (`child < idx`, zero recursion).
   - Every pre-allocation obeys the Class 1 information-theoretic law: `prealloc <= count.min(PREALLOC_CAP).min(remaining_bytes / min_elem_bytes)` (with Class 2 defaults in `gift.toml [limits.verifier_wire]`: `max_gfc1_bytes = 16 MiB`, `max_terms = 262_144`, `prealloc_cap = 1_024`).
   - Strict canonical ULEB128/SLEB128, strictly ascending section tags/clause literals, zero trailing slack (`remaining == 0` at every boundary).
5. **Target-Derived Static Stack Bound (Replacing Legacy `16_384` Magic Constant):**
   - Static `-O0`-conservative call-graph DAG DP enforces the Class 1 law `stack_upper(entry) <= target.thread_stack_bytes / 4` (e.g., `<= 16 KiB` default on 128 KiB musl threads, configurable per target profile in `gift.toml [limits.core_m0]`).
6. **Adversarial Verification Gate:**
   - **100% rejection** across the `42+` attack-vector Wall 2 red-team suite (`redteam.rs`: malformed varints, cyclic DAGs, `I256` overflow Farkas, tautological `when`, `unsafe` smuggling, seam bypass, stale `vc_sha256`, unanchored `0xFF DevHole`).
   - Continuous `bolero` zero-panic fuzzing on `wire.rs` and the proof checker on every PR.

### 5. Formal & Practical Consequences
- **Formal:** TCB soundness is anchored to mathematical properties (dependency closure, absence of UB/panics, absence of search, termination in polynomial time) rather than an arbitrary line count.
- **Practical:** Eliminated recurring milestone churn (`1,800 -> 2,200 -> 3,500`) and cleanly unlocked `0x0A PolyCone`, `0x0B IntervalCert`, and `0x19 SlabUndoInv` without compromising auditability or expanding `Cargo.lock`.
- **Monitoring:** LOC is still tracked as an *informational observability metric* in CI reports for code-review awareness, but never as a hard build-breaking gate.

### 6. Cross-References
- **ADRs:** ADR-012 (Dual-Wall Architecture), ADR-014 (`GFC1 v2` Proof Calculus), ADR-020 (`+0 LOC` Wall 2 TCB Proof).
- **Master Spec:** `00_INDEX.md` (CTO Principle #1), `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (§4), `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (§3 `MZ-01..MZ-13`), `APPENDIX_B_GIFT_TOML_LIMITS.toml`.

---

## ADR-014: `GFC1 v2` Proof Calculus (RUP + `EqChain`/2-Rule ADT + `I256` Farkas + `BoundedMap` Ground Axioms + `PolyCone`/`IntervalCert`) vs. `QF_ALIA` or Coq/Lean Kernel

- **Status:** Locked (`GFC1 v2`, Milestones 20–25, canonicalized in M27 Universe Closure #1)
- **Affected Layers & Crates:** L3 (`gift-verify`), Wall 2 (`gift-verifier/src/{wire.rs, kernel.rs, extract_vc.rs}`)
- **Governing Principles:** Minimal Checkable Ground Proof Kernel, Fail-Closed Wire Discipline

### 1. Context
Wall 2 (`gift-verifier`) must independently check mathematical proofs emitted by untrusted Wall 1 solvers (Tier 1 in-process, Tier 2 `cvc5`/Alethe, Tier 3 Spacer) for Zone A `core_m0` programs. These programs combine:
- Boolean control flow and `match` decision trees;
- Algebraic Data Types (`enum`/`struct`), `Option<T>`, `Result<T, E>`, and `OneShotLease`;
- Checked integer and fixed-point `Decimal<S>` (`i128`, $0 \le S \le 18$) arithmetic and `@conservation` (`conserves`) laws;
- Zero-alloc fixed-capacity collections (`BoundedMap`, `BoundedSet`, `BoundedVec`) and HFT undo-journals (`@in_place` / `step_in_place`);
- Nonlinear financial and risk invariants (AMM constant-product $x \cdot y \ge k$, fee curves, fixed-point `sqrt`/`exp`/`ln`/`pow`, and `f64` pricing enclosures).

The proof format (`GFC1`) had to be rich enough to check all of these domains deterministically in polynomial time inside `{syn, sha2}`, yet simple enough to resist adversarial malformed certificates.

### 2. Considered Options
| Option | Proof Calculus | Collection Handling | Nonlinear Math | Wall 2 Complexity & Attack Surface |
| :--- | :--- | :--- | :--- | :--- |
| **Option A (Locked): `GFC1 v2` Ground Calculus** | 3-primitive core (RUP, `EqChain` + 2-rule ADT, `I256` Farkas) + 3 arithmetic axioms + `PolyCone`/`IntervalCert` + 10 $O(1)$ ground collection/undo axiom schemas. | 9 $O(1)$ ground axiom schemas (`0x10..0x18`, evolved from M23 `0x07..0x0F`) + `0x19 SlabUndoInv`. | `0x0A PolyCone` (exact sparse `BigInt` Positivstellensatz/SOS) + `0x0B IntervalCert` (exact `BigRat` affine/Taylor enclosure). | **Low & Linear/Poly** — zero union-find, zero quantifiers, zero array extensionality search, zero dependent types. |
| **Option B: Full `QF_ALIA` (Theory of Arrays with Extensionality)** | Embed a full SMT array-theory proof checker (Read-over-Write + extensionality + quantifier instantiation for `sum`). | General unbounded arrays with extensionality axioms. | Requires separate `QF_NRA`/`QF_NIA` CAD checker. | **Very High** — extensionality splits and array-lemma proof checking bloat Wall 2 and fail on bounded capacity/length semantics. |
| **Option C: Dependent-Type Kernel (Coq / Lean / Metamath / Dedukti)** | General higher-order / dependent type theory ($\lambda\Pi$ or CIC) checking arbitrary proof terms. | Encoded via inductive types & libraries. | Encoded via real-analysis libraries. | **Prohibitive** — universe polymorphism, conversion checking, huge proof blobs, and massive translation friction from SMT solvers (`cvc5` Alethe). |
| **Option D: Raw Alethe Inside Wall 2** | Put `carcara` directly inside Wall 2 and accept raw `cvc5` Alethe proof scripts. | Whatever `cvc5` emits. | Unchecked or `trust` steps in Alethe. | **Unacceptable** — pulls ~25k LOC + transitive deps into Wall 2, exposes Wall 2 to Alethe's >90 rules and `lia_generic` oracle holes. |

### 3. Rejected Alternatives & Exact Failure Modes
1. **Full `QF_ALIA` Array Theory (Option B) — Failure Modes:**
   - **Failure Mode 1 (Bounded Capacity Mismatch):** `BoundedMap<K, V, N>` has finite capacity `N`, sorted SoA keys, explicit `len`, and `Option<V>` lookup; `QF_ALIA` models total infinite maps (`Array K V`), requiring messy auxiliary length/domain encodings and extensionality axioms that explode proof size.
   - **Failure Mode 2 (Aggregate Conservation Gap):** Standard `QF_ALIA` cannot natively express `Delta(sum(map)) == new_val - old_val` during a `transfer(from, to, amt)` (including `from == to` aliasing) without quantified array-sum axioms, which trigger solver divergence.
   - **M23 Breakthrough:** Replacing `QF_ALIA` with 9 $O(1)$ ground axiom schemas (`MapRoW`, `MapDelta`, `OptExhaust`, etc.) closed the soundness gap and let Tier 1 prove `BoundedMap` `@conservation` in `<0.5ms` via unit-weight `0x06 Farkas`.
2. **Coq / Lean / Dedukti Kernel (Option C) — Failure Modes:**
   - **Failure Mode 1 (SMT-to-ITP Impedance Mismatch):** Reconstructing `cvc5` `la_generic` and congruence proofs into CIC proof terms is notoriously slow and brittle; proof sizes balloon 10x–100x.
   - **Failure Mode 2 (TCB & Build Cost):** Violates `{syn, sha2}` quarantine and adds conversion-checker termination/complexity risks (higher-order unification / $\beta\delta\iota$-reduction DoS).
3. **Raw Alethe / `carcara` Inside Wall 2 (Option D) — Failure Modes:**
   - Breaks closed `{syn, sha2}` quarantine; Alethe includes `lia_generic` (which requires calling an internal solver to verify!) and `hole`/`trust` rules that violate Wall 2's zero-solver invariant.

### 4. Locked Decision
Gift v1.0 locks the **`GFC1 v2` Binary Proof Format and Ground Proof Calculus** (`magic = "GFC1"`, `ver = 2`):

#### A. Byte-Exact Wire Container (`GFC1 v2`)
- **80-byte Little-Endian Header:** `magic("GFC1")`, `ver(2)`, `flags`, `total_len`, `section_count`, `ast_fn_sha256([u8; 32])`, `vc_sha256([u8; 32])`. (Per Erratum `HC-07`, `unicode_ver` was moved to `GFI1 v2`/`gift.lock v2`/`GFTREC01` and excluded from `GFC1 v2`.)
- **Sorted Contiguous 16B Section Directory:** `0x0001 META`, `0x0002 TERMS` (topo-sorted acyclic `Term` DAG, `child < idx`), `0x0003 CLAUSES` (canonical ULEB128/SLEB128, strictly ascending literals), `0x0004 STEPS`, `0x0005 WITNESS` (present if `flags & 1`, carrying `AntiTautologyWitness` bound to `pred_ast_sha256`).
- **32-byte Trailing Integrity Digest:** `file_sha256` under domain tag `GIFT:GFC1:FILE:V1\0` with prefix-free injective framing $\mathcal{E}(D, \text{fields})$.

#### B. Canonical `GFC1 v2` Opcode Registry (`u8`)
*(Historical Note: In M23 Track 3, the 9 collection ground axioms were initially drafted at `0x07..0x0F`. In M27 Universe Closure #1, M22's 3 core arithmetic axioms were preserved verbatim at `0x07..0x09`, M25's nonlinear opcodes were placed at `0x0A..0x0B`, and the 9 M23 collection axioms + M25 `SlabUndoInv` were canonically relocated to `0x10..0x19`.)*

| Opcode Range | Opcodes | Mathematical Role & Complexity |
| :--- | :--- | :--- |
| **`0x01`** | `Input` | Asserts a clause from the negated VC extracted by `ExtractVC(syn::ItemFn)`. $O(1)$. |
| **`0x02`** | `Rup` | Reverse Unit Propagation (SAT resolution). Verified by linear unit-propagation trail scan. |
| **`0x03`–`0x05`** | `EqChain`, `AdtInj`, `AdtDisj` | Explicit equality transitivity/congruence chains (zero union-find!) + 2-rule acyclic ADT (constructor injectivity & distinctness). Linear in chain length. |
| **`0x06`** | `Farkas` | Non-negative `I256` (`[u64; 4]`) linear combination of linear inequalities yielding $0 \le c < 0$. Checked via overflow-checked $\mathbb{Z}$-homomorphism (M22 Lemma 2.1). |
| **`0x07`–`0x09`** | `SliceLen`, `EuclidScale`, `NonNegMul` | M22 core ground arithmetic axioms: slice length non-negativity, Euclidean `Decimal<S>` scaling bounds, and non-negative product monotonicity ($a \ge 0 \land b \ge 0 \implies a \cdot b \ge 0$). $O(1)$. |
| **`0x0A`–`0x0B`** | `PolyCone`, `IntervalCert` | M25 nonlinear unlock: `0x0A PolyCone` checks exact sparse multivariate polynomial identities/Positivstellensatz/SOS/McCormick over $\mathbb{Z}[\mathbf{x}]$ using in-crate safe `BigInt`; `0x0B IntervalCert` checks exact affine/Taylor-model enclosures ($\le 1\text{ ULP}$) over in-crate safe `BigRat`. |
| **`0x0C`–`0x0F`** | `RESERVED_FAIL_CLOSED` | Unconditional parse error (`E-TCB-UNKNOWN-OPCODE`). |
| **`0x10`–`0x18`** | `OptExhaust`, `CollBounds`, `MapEmpty`, `MapRoW`, `MapDel`, `MapDelta`, `SetAx`, `VecPushPop`, `VecSet` | M23 9 $O(1)$ ground collection axiom schemas for `Option`, `BoundedMap`, `BoundedSet`, and `BoundedVec` (including `MapDelta` for $O(1)$ `@conservation` sum deltas). |
| **`0x19`** | `SlabUndoInv` | M25 HFT `@in_place` (`step_in_place`) structural inverse `UndoJournal` axiom (`@old_capture` + record-before-mutate rollback invariance). |
| **`0x1A`–`0x1F`** | `RESERVED_FAIL_CLOSED` | Unconditional parse error (`E-TCB-UNKNOWN-OPCODE`). |
| **`0xFF`** | `DevHole` | Dev-only placeholder (accepted ONLY when `FLAG_ALLOW_DEV_HOLES` is set in `--dev`; **hard error** in `--strict` / `--release`). |
| **`0x00`, `0x20`–`0xFE`** | *Unassigned* | Unconditional fail-closed parse error (`E-TCB-UNKNOWN-OPCODE`). |

### 5. Formal & Practical Consequences
- **Formal:** Every accepted opcode is locally checkable in deterministic polynomial time with zero search, zero quantifier instantiation, and zero floating-point rounding ambiguity (`I256` / `BigInt` / `BigRat` exact arithmetic).
- **Practical:** Covers >95% of real-world financial, distributed-state, collection, and AMM/pricing VCs while keeping Wall 2 free of external math/solver dependencies.
- **Residual Limitation:** Truly undecidable `QF_NIA` / quantified problems that cannot be witnessed by `PolyCone`/`IntervalCert` or finite induction still escalate to ADR-018 (`by trust`) or ADR-019 (CEGIS / `by dst`).

### 6. Cross-References
- **ADRs:** ADR-012 (Dual-Wall Architecture), ADR-013 (Zero LOC Caps & `{syn, sha2}` Hygiene), ADR-015 (Tier 1 & Alethe -> `GFC1 v2` Bridge), ADR-019 (`0xFF DevHole`).
- **Master Spec:** `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (§1, §3), `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #1), `APPENDIX_C_MILESTONE_1_TO_30_LEDGER.md` (M22 Track 3, M23 Track 3, M25 Track 1).

---

## ADR-015: Tier 1 In-Process Solver (~1,450 LOC CDCL(T) + EUF + `QF_IDL` SPFA) vs. 15k-LOC Custom Simplex/B&B, Plus `carcara` + Pre-Normalization vs. Custom 12-Rule Alethe Translator

- **Status:** Locked (Milestones 21, 22, 24, 26)
- **Affected Layers & Crates:** L3 (`gift-verify/src/tier1/`, `gift-verify/src/tier2/`, `gift-verify/src/alethe_bridge.rs`), L5 (`gift-lsp`)
- **Governing Principles:** CTO Principle #3 (Wheel-First Anti-NIH), Sub-30ms LSP Responsiveness, Sound Incomplete-on-Hard Escalation

### 1. Context
During Milestone 19–20, the initial `gift-verify` blueprint proposed building a full in-process `QF_LIA` solver in Rust (arbitrary-precision `BigRational` Dual Simplex + $\delta$-infinitesimals + Gomory cuts + Branch-and-Bound + full Nelson-Oppen Delayed Theory Combination) alongside a minimal 12-rule custom Alethe-to-`GFC1` translator for Tier 2 `cvc5` proofs.

Two brutal reality audits exposed fatal engineering traps in that plan:
1. **M21 Track 3 (Tier 1 Reality Check):** Implementing a sound, terminating `BigRational` Dual Simplex + B&B + DTC engine in-house requires **9,000–15,000 LOC**, introduces subtle cycling/Bland's-rule and rational-explosion bugs, and would stall the entire v0.1 toolchain landing.
2. **M24 Track 7 & M26 Track 2 (Alethe Reality Check & Anti-NIH Audit):** Real `cvc5 --proof-format=alethe` outputs use dozens of normalization, tautology, and `lia_generic` rules. A naive 12-rule custom translator fails on **60–85%** of real Tier 2 proofs, and re-implementing a full Alethe parser/elaborator from scratch violates Wheel-First Anti-NIH when the battle-tested Rust crate `carcara` already exists.

### 2. Considered Options
#### Part A: Tier 1 In-Process Solver
| Option | Scope & Algorithms | Complexity / Size | Latency | Coverage & Proof Emission |
| :--- | :--- | :--- | :--- | :--- |
| **Option A1 (Locked): ~1,450 LOC Purpose-Built Fast Path** | `simplify` (`i128` fold + SSA linear eq subst) + 256-conflict CDCL(T) + proof-forest EUF/2-rule ADT + `i128` incremental SPFA `QF_IDL` + 1-way equality prop. | ~1,450 LOC pure Rust, zero FFI. | `<5ms` hard cap (`<0.5ms` typical). | ~65–75% base (`~75–80%` with poly-canon + 1-step FM; `~80–90%` on idiomatic Gift VCs); native `GFC1 v2` emission (1-UIP -> RUP, SPFA neg-cycle -> unit-weight $\lambda_i=1$ Farkas). |
| **Option A2: In-Process `BigRational` Simplex + B&B + DTC** | Full `QF_LIA` solver in Rust. | 9,000–15,000 LOC. | Unpredictable (B&B stalls LSP). | High `QF_LIA` coverage, but massive maintenance burden & soundness/termination risk. |
| **Option A3: No Tier 1 (Always Call External `z3`/`cvc5`)** | Spawn or pipe every VC to `z3`/`cvc5`. | ~250 LOC pipe only. | 5–50ms+ per VC; degrades LSP keystroke latency and offline zero-pack dev. | High, but breaks `<50ms` local dev/LSP feel and requires external binaries for trivial bounds/conservation checks. |

#### Part B: Tier 2/3 Transport & Alethe Translation
| Option | Solver Transport | Alethe Proof Bridge | Coverage on Real `cvc5` Proofs |
| :--- | :--- | :--- | :--- |
| **Option B1 (Locked): Persistent SMT-LIB2 Subprocess Pool + `carcara` + Pre-Normalization** | ~250-LOC async pipe + S-expr parser to warm `z3 -in -smt2` / `cvc5 --incremental --lang smt2` (`(push 1)/(pop 1)` ~3–8ms; recycle every 100 queries or `SIGKILL` on timeout). | Pre-normalize VCs before sending to `cvc5`, elaborate/check Alethe via **`carcara`** (strictly outside Wall 2!) + local `lia_generic` expander -> lower to `GFC1 v2`. | **~90–95%+** (remaining 5–10% emit 1-line lemma hints or escalate to CEGIS). |
| **Option B2: Custom 12-Rule Alethe Translator** | Subprocess pool. | Hand-rolled 12-rule mapper (`resolution`, `cong`, `la_generic`, etc.). | **15–40%** (60–85% failure rate on real `cvc5` proofs). |
| **Option B3: C++ FFI (`z3-sys` / `cvc5-sys`)** | Linked directly into `gift` / `gift-lsp`. | Direct C++ API calls. | 10+ min C++ build times, broken cross-compilation, and C++ segfaults crashing `gift-lsp`. |

### 3. Rejected Alternatives & Exact Failure Modes
1. **15k-LOC In-Process Simplex/B&B (Option A2) — Failure Modes:**
   - **Failure Mode 1 (Project Stall & NIH):** Recreating `Z3`/`cvc5` inside `gift-verify` consumes months of engineering time for an *untrusted* component whose outputs must still be checked by Wall 2.
   - **Failure Mode 2 (B&B Non-Termination in LSP):** Integer branch-and-bound without sophisticated cutting planes stalls synchronous LSP threads.
2. **Custom 12-Rule Alethe Translator (Option B2) — Failure Modes:**
   - **Failure Mode 1 (60–85% Proof-Translation Collapse):** `cvc5` routinely emits `and_pos`, `ite_intro`, `bind`, `let`, `ac_simp`, `arith_poly_norm`, and opaque `lia_generic` steps. Rejecting everything outside 12 core rules causes `--strict` builds to fail even when `cvc5` proved `unsat` in 5ms.
3. **C++ FFI `z3-sys` / `cvc5-sys` (Option B3) — Failure Modes:**
   - **Failure Mode 1 (LSP Process Crash):** Any C++ assertion failure or OOM in Z3 kills the entire `gift-lsp` server.
   - **Failure Mode 2 (Timeout Unkillability):** Interrupting a wedged C++ solver thread cleanly is unreliable; subprocess `SIGKILL` guarantees hard millisecond deadlines and clean memory reclamation.

### 4. Locked Decision
1. **Tier 1 In-Process Solver (`gift-verify/src/tier1/`, ~1,450 LOC Pure Rust, `<5ms` Hard Cap):**
   - **Contract:** `Unsat(RawFlexCert) | Sat(VerifiedModel) | Escalate(Reason)`. Strictly sound and incomplete-on-hard: escalates immediately (`<0.1ms`) on unsupported atoms or budget exhaustion; verifies every `Sat` model via `eval_vc(!vc, model) == Ok(true)` before returning.
   - **5-Module Layout:**
     1. `simplify.rs` (~220 LOC): `i128` constant folding, Boolean/ITE normalization, single-use linear equality SSA substitution (collapses affine `conserves` like `a' + b' == a + b` to `0 == 0` in `<0.05ms`), optional polynomial canonicalization + 1-step Fourier-Motzkin (~180 LOC boost), and `FragmentTag` classifier (`PureBool`, `EufAdt`, `DiffLogic`, `IntervalBound`, `NeedsTier2`).
     2. `sat.rs` (~350 LOC): Purpose-built capped CDCL(T) (`Lit(u32)`, 2-watched literals, 1-UIP learning, trail push/pop, native `0x02 Rup` logger). Hard caps: `MAX_CONFLICTS = 256`, `MAX_DECISIONS = 512`, `deadline = 5ms` (no VSIDS heap/clause-GC/restarts needed).
     3. `euf_adt.rs` (~320 LOC): Trail-backtrackable congruence closure with proof-forest (`0x03 EqChain`) + 2-rule acyclic ADT (`0x04 AdtInj`, `0x05 AdtDisj`). One-way equality propagation (`x = y` -> `x - y <= 0 && y - x <= 0`) into `idl.rs` (no convex arrangement splitting).
     4. `idl.rs` (~360 LOC): `i128`-weighted `QF_IDL` (`x - y <= c`), interval bounds (`x - ZERO <= c`), and single-var Euclidean division tightening (`a * x <= b`). Uses incremental SPFA with rollback stack. **Key Proof Win:** Every negative cycle $\sum w_i < 0$ directly emits a unit-weight ($\lambda_i = 1$) `0x06 Farkas` step whose maximum partial sum is $< 2^{157} \ll 2^{255} - 1$ (guaranteed zero `I256` overflow in Wall 2). Escalates if any weight/sum exceeds `i128::MAX / 4`.
     5. `driver.rs` (~200 LOC): Syntactic pre-filter, theory coordinator, `RawFlexCert` packer, concrete model evaluator.
2. **Tier 2 & Tier 3 Persistent Subprocess Pool (`gift-verify/src/tier2/`):**
   - Warm `z3 -in -smt2` and `cvc5 --incremental --lang smt2` worker pool over a ~250-LOC async pipe + S-expr parser. Workers use `(push 1)`/`(pop 1)` (~3–8ms amortized), recycle every 100 queries, and are `SIGKILL`-terminated on timeout.
   - **Tier 2 Scope:** General multi-variable `QF_LIA`, `QF_NIA`/McCormick, `MARCO` MUS/MCS, and `verify()` `SAT(spec) && SAT(!spec)` witness generation.
   - **Tier 3 Scope:** Async Z3 Spacer CHC (`5s–30s`, CLI/CI + `.gift_cache/proofs.bin`) for loop invariants and `eventually` ranking synthesis.
3. **Wheel-First `carcara` + Pre-Normalization Bridge (Strictly Outside Wall 2):**
   - Before invoking `cvc5`, `gift-verify` pre-normalizes VCs (flattening `let`/ITE/Boolean sugars into canonical CNF/linear atoms) to minimize exotic Alethe rules.
   - `cvc5 --produce-proofs --proof-format=alethe` outputs are parsed, elaborated, and checked by **`carcara`** (Wheel-First Anti-NIH, M26 Track 2) plus a local `lia_generic` expander, then lowered cleanly into `GFC1 v2` opcodes (`0x01..0x19`) with rational LCM scaling into `I256` Farkas multipliers.
   - `carcara` lives **strictly in Wall 1 (`gift-verify`)**, never in Wall 2 (`gift-verifier`), preserving Wall 2's `{syn, sha2}` quarantine.

### 5. Formal & Practical Consequences
- **Formal:** Zero trust in Tier 1, `z3`, `cvc5`, or `carcara`; every `--strict`/`--release` proof is independently re-verified by Wall 2 in `GFC1 v2`.
- **Practical:** `~75–85%` of everyday VCs (slice bounds, `OneShotLease`, typestate transitions, `Decimal<S>` bounds, affine `conserves`) discharge in `<1–5ms` offline with zero external solver binaries, while hard `QF_LIA`/`QF_NIA` VCs achieve `~90–95%+` certified coverage via `cvc5` + `carcara`.

### 6. Cross-References
- **ADRs:** ADR-012 (Dual-Wall), ADR-013 (Wall 2 Dependency Quarantine), ADR-014 (`GFC1 v2` Opcodes), ADR-019 (SMT Timeout Rescue & `MARCO` MUS).
- **Master Spec:** `07_FROZEN_STDLIB_30_AND_ANTI_NIH.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #1), `APPENDIX_C_MILESTONE_1_TO_30_LEDGER.md` (M21 Track 3, M22 Track 4, M24 Track 7, M26 Track 2).

---

## ADR-016: Unified `spec` Construct (9 Clauses) vs. Fragmented Test/Assert/Formal Tools

- **Status:** Locked (Milestones 28–30, finalized M32)
- **Affected Layers & Crates:** L0 (`gift-syntax`), L2/L3 (`gift-check`, `gift-verify`, `gift-runtime` Tier 2 DST), L5 (`gift doc`, `gift test`, `gift sim`, `gift bindgen`)
- **Governing Principles:** CTO Principle #2 (Zero-`@` 7-Construct Grammar, Exact 30 Global Keywords), Fundamental Law #2 (Spec-to-Intent Gap Mitigation)

### 1. Context
In conventional stacks—and even in Gift's own pre-M29 prototypes—correctness logic is fragmented across five incompatible syntaxes and tools:
- Runtime ingress validators (`@validate`, Zod, JSON Schema);
- Formal verification annotations (`@conservation`, `@policy_theorem`, `@decreases`, external TLA+/Dafny files);
- Unit tests (`@test`, `#[test]`);
- Property-based / fuzz tests (`@prop`, `proptest`);
- Distributed simulation harnesses (`@dst`, Jepsen/FoundationDB scripts).

In M28, Gift still carried 45 `@attributes` (trimmed to 9 `CoreAttr`). Because specs, validators, tests, and chaos harnesses lived in disconnected places, they drifted out of sync, multiplied LLM attribute hallucinations, and forced developers to rewrite the same business invariant four times.

### 2. Considered Options
| Option | Surface Syntax | Keyword / `@` Cost | Projections | Spec-to-Code Drift Risk |
| :--- | :--- | :--- | :--- | :--- |
| **Option A (Locked): Unified Zero-`@` 9-Clause `spec` Construct** | Single top-level or inline-in-`design` `spec` construct with 9 contextual clauses, uniform trailing `by` evidence, and deterministic `on transition { ... }` scoping. | **0 `@` attributes**, **0 new global keywords** (all 9 clause starters are strictly contextual inside `spec`, pairwise-disjoint LL(1) `FIRST` sets). | **5 simultaneous projections** from one source: `gift doc`, `GFC1 v2` proofs, `TaintGate`/OpenAPI/SQL `UNIQUE`, `gift test`, and `gift sim` DST. | **Eliminated** — one law drives proof, validator, schema, test, and chaos oracle. |
| **Option B: Attribute-Driven Annotations (`@validate`, `@conservation`, `@test`, `@dst`)** | Scatter 9–45 `@` attributes across `type`, `fn`, and `design` items. | Requires `TokenKind::At` (`@`), high LLM hallucination rate, `+38.6%` to `+69.2%` LOC bloat. | Fragmented per attribute; no unified transition scope. | **High** — attributes drift across layers and encourage boilerplate. |
| **Option C: External Spec DSL (TLA+ / Quint / Alloy) + Separate Test Suite** | Write formal model in external `.tla` files and production code + tests in `.gift`. | Zero language grammar cost, massive cognitive cost. | Disconnected from production codegen. | **Severe** — model-to-code drift (classic TLA+ failure mode). |

### 3. Rejected Alternatives & Exact Failure Modes
1. **Attribute Soup (`@validate` / `@conservation` / `@test` / `@dst`) — Failure Modes:**
   - **Failure Mode 1 (LLM Hallucination & Syntax Bloat):** M29 benchmarks showed deleting `@` and unifying into `spec` cut total Code LOC by `-38.6%` to `-69.2%` while eliminating invented `@` attribute names in LLM generation.
   - **Failure Mode 2 (M29 `by Metric` vs. `by Evidence` Grammar Collision):** Early M29 drafts used `eventually P by Metric` alongside `must P by smt`, colliding `by` between ranking functions and evidence tags. M30 Track 8 resolved this cleanly by unifying ranking into `by rank(expr)` and temporal bounds into `within Duration`.
2. **External Formal DSL (TLA+ / Alloy) — Failure Modes:**
   - **Failure Mode 1 (Model-Code Divergence):** A proven TLA+ specification says nothing about the Rust binary deployed to production once the code evolves without updating the `.tla` file.
   - **Failure Mode 2 (Dual-Language Friction):** Teams abandon external specs under sprint pressure.

### 4. Locked Decision
Gift v1.0 locks **`spec`** as one of the **7 irreducible top-level constructs** (`use, type, effect, fn, handle, spec, design`), usable both standalone (`export spec OrderLaws for Order { ... }`) and inline inside `design`, with **zero `@` attributes** and **zero new global keywords**.

#### A. The Unified `spec` Clause Family (Pairwise-Disjoint LL(1) Contextual Starters)
Every law clause accepts an optional `"label":` prefix (via LL(1) left-factoring) and an optional trailing `by` evidence clause:
1. **`when [Label] Expr`** — Domain refinement, ingress `TaintGate` validator, or transition precondition (always evaluated in pre-state).
2. **`must [Label] Expr [by Evidence]`** — State invariant, postcondition, or relational law.
3. **`forbid [Label] Expr [by Evidence]`** — Safety ban (`must !(P)`) with inverted `MARCO` MUS counterexamples (reads naturally as "forbid negative balance").
4. **`conserves [Label] Expr [residual Expr] [by Evidence]`** — Exact zero-sum conservation law ($\Delta(E) = 0$ or $\Delta(E + R) = 0$), supporting ASCII `sum x in xs => expr` and exact `Decimal<S>` residual accounts / Hamilton largest-remainder bounds.
5. **`eventually [Label] Expr [within Duration] [by Evidence]`** — Bounded liveness (`within Duration` specifies the temporal bound; well-founded termination/progress is proved via `by rank(expr)` `WF1` single-step VCs or checked at quiescence in `simulate`).
6. **`unique [Label] KeyExpr (in Collection | for Ident in Collection) [by Evidence]`** — Relational uniqueness (`unique email in users`, `unique (tenant_id, key) in orders`, `unique normalize(u.email) for u in users`). Strictly LL(1) because `in` is not an infix operator in `SpecExpr`. Lowers to pairwise uniqueness VC + materialized SQL `UNIQUE` index (per M32 Hickey lock) + $O(1)$ lookup hint.
7. **`example Ident [expect Outcome] Block`** — Concrete unit test that automatically asserts every enclosing `spec` law (`must`, `forbid`, `conserves`, `unique`) after execution.
8. **`property Ident(Params) [cases N] [when Expr] Block`** — Auto-shrinking property-based / fuzz test whose `Arbitrary` generators are automatically guided by `when` refinements.
9. **`simulate Ident[(SimArgs)] Block`** — Tier 2 bit-exact deterministic simulation (DST) chaos harness that automatically checks all safety, conservation, and uniqueness laws after every `step()` and all `eventually ... within` laws at quiescence.

*(Note: `within` is the contextual temporal-bound subclause on `eventually`, and `when` is the contextual precondition/domain-refinement clause; together they cover the full 9-clause behavioral + testing surface with zero global keyword additions.)*

#### B. Uniform Trailing `by` Evidence Syntax
- `by smt` — **Invisible default** (omitted in source, stripped by `gift fmt` unless parameterized such as `by smt(timeout: 2s)`). Never silently downgrades on timeout.
- `by induction(xs)` — Structural or numeric induction (`Base` + `Step` VCs lowered to `GFC1 v2`, zero new opcodes).
- `by rank(expr)` — Well-founded `WF1` ranking (`expr >= 0 && (!P ==> expr' < old(expr))` via `0x06 Farkas` / `0x0A PolyCone`).
- `by dst(seeds: 1000[, steps: N, faults: [...]])` — Tier 2 bit-exact simulation evidence (tagged `Evidence::Dst`, never masquerades as mathematical proof).
- `by trust(reason: "...", ticket: "...", expires: YYYY-MM-DD)` — Audited time-bombed axiom (see ADR-018).

#### C. Deterministic 5-Layer Implicit Context Inside `on <transition> { ... }`
1. Transition parameters (`from`, `to`, `amount`) directly in scope.
2. Post-state `design` fields (`accounts`, `entries`) directly in scope.
3. `old(expr)` evaluates pure state expressions in pre-state (`E-SPEC-REDUNDANT-OLD` inside `when`, `E-SPEC-NESTED-OLD` on `old(old(...))`, `E-SPEC-OLD-RESULT` on `old(result)`, `W-SPEC-OLD-PARAM` on immutable params).
4. `result` is automatically narrowed to the `Ok` payload inside `on transfer { ... }` (because `design` guarantees atomic rollback on `fail`); error-path laws use `on transfer err(e) { ... }` or `on transfer any { ... }`.
5. `self` and `cmd` are always available as explicit disambiguation handles; any field/param name collision is a hard compile error (`E-SPEC-AMBIGUOUS-BINDING`) rather than silent shadowing.

#### D. Five Simultaneous Executable Projections
One `spec` block compiles simultaneously into: (1) living API documentation with proof/trust badges (`gift doc`), (2) `GFC1 v2` formal proofs (`gift verify`), (3) zero-alloc Zone C `TaintGate` validators + OpenAPI/JSON Schema (`gift bindgen`) + SQL `UNIQUE` constraints, (4) unit & property test suites (`gift test`), and (5) chaos DST harnesses (`gift sim`).

### 5. Formal & Practical Consequences
- **Formal:** 100% lossless lowering to M1–M28 `M0-ANF` VCs and `GFC1 v2` (`+0` Wall 2 opcodes, `+0` Wall 2 LOC).
- **Practical:** Closes the Spec-to-Intent Gap (Fundamental Law #2) by making formal laws readable by product managers, backed by runnable `example`/`simulate` cases, and continuously verified against the exact production transitions.

### 6. Cross-References
- **ADRs:** ADR-014 (`GFC1 v2`), ADR-017 (Evidence Lattice & Frame Law), ADR-018 (`by trust` Governance), ADR-019 (SMT Timeout Rescue).
- **Master Spec:** `01_SUPREME_INTENT_GRAMMAR_M29_M30.md` (§2), `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #2), `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (§3, §6), `APPENDIX_A_FROZEN_EBNF.ebnf`.

---

## ADR-017: Strict Evidence Lattice (`Proven > Dst > Trust`, `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`, `VerifiedModulo`) & Hoare Structural Frame Law

- **Status:** Locked (Milestone 32 Track 10 — Hostile Master Panel Critique by Tony Hoare)
- **Affected Layers & Crates:** L3 (`gift-check`, `gift-verify`), Wall 2 (`gift-verifier`, `GFC1 v2` metadata), L5 (`gift doc`, `gift audit`)
- **Governing Principles:** Modular Assume-Guarantee Soundness, Zero Silent Proof Downgrade, Zero-Boilerplate Frame Safety

### 1. Context
In Milestone 22 Track 4, Gift established modular multi-design Assume-Guarantee (AG) verification over an acyclic design dependency graph $G_{\text{design}}$ (`E-DESIGN-CYCLE`), proven non-circular by well-founded induction on $\mathrm{rank}(D)$. Under AG verification, `design B` can import the exported `must` / `conserves` summaries of `design A` as assumptions without re-verifying `A`'s body.

During the Milestone 32 Track 10 Hostile Master Panel review, **Tony Hoare** identified two foundational soundness and usability holes in Gift's M30 specification:
1. **Transitive Proof Pollution:** Because `spec` allows mixed evidence levels (`by smt`, `by induction`, `by rank`, `by dst`, `by trust`), `design B` could write a `must` invariant marked `by smt` whose proof relies on an imported `must` clause from `design A` that was only justified `by dst(seeds: 1000)` or `by trust(...)`. Without an evidence lattice, `B` would fraudulently display a mathematical `Proven` badge even though its soundness depends on a probabilistic fuzz run or a human trust axiom.
2. **The Frame Problem in `design` Transitions:** Inside a `design` aggregate with 15 fields, a postcondition on `on release` proves properties about `released` and `state`, but without a frame discipline, a bug could silently mutate immutable identity or audit fields (`id`, `tenant_id`, `currency`, `created_at`) unless the developer wrote tedious `must self.id == old(self.id) && self.currency == old(self.currency) && ...` boilerplate on every transition.

### 2. Considered Options
#### Part A: Modular Evidence Composition
| Option | Transitive Rule | Provenance Visibility | Risk of False Mathematical Proof |
| :--- | :--- | :--- | :--- |
| **Option A1 (Locked): Strict Evidence Lattice (`Proven > Dst > Trust`) + `VerifiedModulo`** | `by smt`/`induction`/`rank` (`Proven`) **cannot** assume `< Proven` clauses (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`) unless explicitly downgraded or tagged `VerifiedModulo(...)` in `GFC1 v2`. | Exact transitive evidence ceiling recorded in `GFC1 v2`, `GFI1 v2`, `gift doc`, and `gift audit`. | **Zero** — mathematical proofs stay strictly closed under `Proven`. |
| **Option A2: Silent Meet/Downgrade** | Silently downgrade `B`'s `by smt` badge to `Dst` or `Trust` in `gift doc` without failing compilation. | Hidden in docs; source code still claims `by smt`. | **High** — source code lies to reviewers; a change in `A` silently invalidates `B`'s proof guarantee. |
| **Option A3: Uniform Assumption Trust** | Treat all `must` clauses as mathematical axioms during AG composition regardless of `by` tag. | None. | **Catastrophic** — completely breaks proof-carrying soundness. |

#### Part B: Frame Law Inside `design`
| Option | Mechanism | Boilerplate Cost | SMT Integration |
| :--- | :--- | :--- | :--- |
| **Option B1 (Locked): Structural Immutability (`bare` vs. `var` fields) + Inferred `modifies` Summaries** | Bare fields inside `design` are structurally immutable after `init`; mutable fields require explicit `var`. Compiler automatically injects frame axioms (`f == old(f)`) for all immutable and untouched `var` fields and renders `modifies` summaries in `gift doc` / `gift verify --frame`. | **Zero** — reuses existing `var` keyword; zero manual `modifies(...)` clauses. | **Automatic** — SMT & Wall 2 `ExtractVC` get exact structural frames for free. |
| **Option B2: Mandatory JML/Dafny `modifies` Clauses** | Require every `on` transition to explicitly list `modifies self.released, self.state`. | High — repetitive annotations on every transition. | Explicit, but noisy and hurts refactoring diff stability. |
| **Option B3: Manual `old(f) == f` in Every `spec`** | Require developers to write frame assertions by hand. | Extreme — error-prone; easy to forget a newly added field. | Fragile. |

### 3. Rejected Alternatives & Exact Failure Modes
1. **Silent Downgrade (Option A2) — Failure Mode:**
   - A teammate converts a slow invariant in `Account` from `by smt` to `by trust` during an incident. Downstream `Settlement` still compiles cleanly with an unmarked `by smt` conservation law, deceiving code reviewers and auditors into believing `Settlement` is mathematically proven.
2. **Uniform Assumption Trust (Option A3) — Failure Mode:**
   - A single `by dst(seeds: 100)` or `by trust` leaf poisons the entire transitive proof graph while minting unflagged `GFC1 v2` certificates.
3. **Mandatory `modifies` Clauses (Option B2) — Failure Mode:**
   - Duplicates information already present in the transition body (violating DRY and hurting diff locality in 500-LOC files), while still failing to distinguish structurally immutable identity fields (`id`, `currency`) from transiently untouched mutable fields.

### 4. Locked Decision
1. **Strict Evidence Lattice (`Proven > Dst > Trust`):**
   - Every `spec` law carries a static evidence tier in the total order:
     $$\text{Proven}\;(\texttt{smt} \mid \texttt{induction} \mid \texttt{rank}) \;>\; \text{Dst}\;(\texttt{dst}) \;>\; \text{Trust}\;(\texttt{trust})$$
   - **No-Pollution Rule:** When verifying a law $L_B$ in `design B` with target tier $\tau(L_B)$ using imported assumptions $\{A_1, \dots, A_k\}$ from upstream designs in $G_{\text{design}}$, the effective tier is bounded by $\min_i \tau(A_i)$. If $\min_i \tau(A_i) < \tau(L_B)$ (in particular, if a `Proven` law depends on any `Dst` or `Trust` assumption), `gift-verify` emits a hard compile error: **`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`**.
   - **Explicit `VerifiedModulo` Escape Hatch:** To intentionally prove $L_B$ *relative* to a weaker upstream assumption without silently lying, the author must either downgrade $L_B$'s own `by` clause or explicitly declare the dependency so Wall 2 records a **`VerifiedModulo(assumptions)`** provenance tag directly in `GFC1 v2` (`0x0001 META`) and `GFI1 v2` (`0x0003 SPEC_SUMMARIES`), rendered prominently in `gift doc` and `gift audit`.
2. **Hoare Structural Frame Law Inside `design`:**
   - Inside `design`, bare fields (`amount: Money<Usd> #1`, `owner_id: UserId #2`) are **structurally immutable** after `init` (enforced by `gift-check` and Wall 2 `core_m0` AST audit; mutating a bare field is a compile error).
   - Only fields explicitly declared with `var` (`var released: Money<Usd> #3`) may be mutated inside `on` transitions.
   - For every `on` transition, the compiler automatically:
     1. Treats all bare fields and all syntactically unwritten `var` fields as provably unmodified (`self.f == old(self.f)`) in both Tier 1/2 SMT and Wall 2 `ExtractVC`;
     2. Computes and exposes the exact **`modifies` frame summary** in `gift doc` and `gift verify --frame` so reviewers can audit state mutation footprints at a glance without writing manual `modifies` annotations.

### 5. Formal & Practical Consequences
- **Formal:** Closes the modular Assume-Guarantee soundness loop—no `Proven` certificate in Wall 2 can ever covertly depend on empirical testing (`Dst`) or human axioms (`Trust`). Structural immutability eliminates whole classes of frame-corruption bugs by construction.
- **Practical:** Adds **0 new keywords** and **0 Wall 2 opcodes**, while making `design` declarations self-documenting (just reading the top of `design Escrow` immediately separates immutable identity/terms from mutable state).

### 6. Cross-References
- **ADRs:** ADR-012 (Dual-Wall), ADR-016 (Unified `spec`), ADR-018 (`by trust` Governance).
- **Master Spec:** `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #2), `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (§6), `APPENDIX_C_MILESTONE_1_TO_30_LEDGER.md` (M22 Track 4).

---

## ADR-018: `by trust(reason, expires)` Governance + 14-Day `W-SPEC-TRUST-EXPIRING-SOON` + Audited `--emergency-hotfix --incident` (`GFAUDIT1`)

- **Status:** Locked (Milestones 26, 28–30, finalized M32 Track 10 — Stripe Principal Engineer Critique)
- **Affected Layers & Crates:** L0/L3 (`gift-syntax`, `gift-check`, `gift-verify`, `gift-codegen-rust`), L5 (`gift-cli`, `gift audit`, `GFAUDIT1`)
- **Governing Principles:** Fundamental Law #1 Mitigation (Honest Escape Hatch), Production Operability Under 3 AM Incidents, Tamper-Evident Auditability

### 1. Context
Because of Fundamental Law #1 (Halting Problem, Rice's Theorem, undecidability of `QF_NIA`), no verification system can automatically prove 100% of real-world business invariants on demand. Without a governed escape hatch, teams under shipping pressure either:
- Delete the `spec` invariant entirely (destroying both documentation and runtime safety), or
- Disable verification globally via `--no-verify`.

In Milestone 28–30, Gift introduced `by trust(reason: "...", ticket: "...", expires: YYYY-MM-DD)` so an unprovable law could be temporarily assumed while lowering to a checked runtime guard and hard-failing CI once `expires` passed (`E-SPEC-TRUST-EXPIRED`).

However, during the Milestone 32 Track 10 Hostile Master Panel review, the **Stripe Principal Engineer** exposed a classic production footgun: *"It is 3:00 AM during a P0 payment outage. An unrelated `by trust` in another module expired two hours ago at midnight UTC. Now `E-SPEC-TRUST-EXPIRED` blocks my emergency hotfix build—forcing engineers to either hack the date in Git or bypass the entire verifier."*

### 2. Considered Options
| Option | Unprovable Law Handling | Expiry Enforcement | 3 AM Production Hotfix Story |
| :--- | :--- | :--- | :--- |
| **Option A (Locked): Time-Bombed `by trust` + Checked `CoreErr` Guard + 14-Day Warning + Audited `--emergency-hotfix --incident`** | Mandatory 3-field `by trust(reason, ticket, expires)` lowers to a checked runtime `CoreErr` guard (never unchecked). | 14-day pre-expiry `W-SPEC-TRUST-EXPIRING-SOON`; hard compile error `E-SPEC-TRUST-EXPIRED` past `expires`. | `gift build --emergency-hotfix --incident INC-...` permits *only* expired `by trust` overrides while keeping **100% of other `GFC1 v2` proofs strictly enforced**, and appends a signed `TrustExpiredOverride` entry to `GFAUDIT1`. |
| **Option B: Permanent Unchecked `assume` / `admit` (Dafny / Coq Style)** | `assume P;` with no expiry or runtime check. | None — tech debt lives forever. | Never blocks builds, because it never enforces hygiene. |
| **Option C: Hard Expiry With No Emergency Override** | `E-SPEC-TRUST-EXPIRED` unconditionally blocks all builds. | Hard error at midnight UTC with zero warning window. | **Catastrophic at 3 AM** — induces fake date-bumping commits (`expires: 2099-01-01`) or emergency CI bypasses. |
| **Option D: Global `--skip-verify` Flag** | Disables Wall 2 and SMT entirely during emergencies. | Bypassed globally. | **Dangerous** — lets an unrelated conservation or taint bug slip into a high-stress 3 AM hotfix. |

### 3. Rejected Alternatives & Exact Failure Modes
1. **Permanent Unchecked `assume` (Option B) — Failure Modes:**
   - **Failure Mode 1 (Permanent Proof Rot):** Temporary assumptions accumulate silently across quarters; nobody tracks or pays them down.
   - **Failure Mode 2 (Silent Production Corruption):** An unchecked `assume` emits no runtime assertion; if the human assumption is wrong, the state machine silently corrupts balances.
2. **Hard Expiry Without Pre-Warning or Audited Hotfix (Option C) — Failure Mode:**
   - **Failure Mode 1 (Culture of Date-Faking):** Getting paged at 3 AM by an unrelated midnight expiry trains engineers to blindly extend `expires` dates in PRs without fixing the underlying proof, destroying the credibility of the governance mechanism.
3. **Global `--skip-verify` (Option D) — Failure Mode:**
   - **Failure Mode 1 (Hotfix Regression Catastrophe):** 3 AM hotfixes are the *highest-risk* code changes in software engineering; disabling all other `GFC1 v2` proofs during an incident removes the safety net precisely when it is needed most.

### 4. Locked Decision
Gift v1.0 locks a **4-Pillar `by trust` Governance Lifecycle**:

1. **Mandatory 3-Field Syntax & Checked Runtime Guard:**
   - Syntax: `by trust(reason: "...", ticket: "...", expires: YYYY-MM-DD)` (formatted on its own `+2`-indented line by `gift fmt` Rule `F10` so diffs and code reviews cannot hide it).
   - Missing any of the 3 fields is a hard compile error: **`E-SPEC-TRUST-INCOMPLETE`**.
   - **Zero Unchecked Assumptions:** Every `by trust` law still lowers into a **checked runtime guard** in `core_m0` returning a structured 24-byte `CoreErr` on violation (never `panic!`, never UB, never silently elided).
   - Tagged `Evidence::Trust` in the Hoare Evidence Lattice (ADR-017) — cannot be silently imported by a `by smt` proof.
2. **14-Day Pre-Expiry Early Warning (`W-SPEC-TRUST-EXPIRING-SOON`):**
   - Starting **14 calendar days** before `expires`, `gift check` / `gift build` emits `W-SPEC-TRUST-EXPIRING-SOON` (surfaced in IDE/LSP, CI summaries, and `gift audit --trust`), giving teams two full sprint weeks to discharge the proof, add a ghost lemma, or renew with review.
3. **Hard Expiry Past `expires` (`E-SPEC-TRUST-EXPIRED`):**
   - Once the build date exceeds `expires`, normal `gift build` / CI fails closed with **`E-SPEC-TRUST-EXPIRED`**.
4. **Scoped, Tamper-Evident Emergency Hotfix Override (`GFAUDIT1`):**
   - During a live production incident, an authorized responder may invoke:
     `gift build --emergency-hotfix --incident INC-<id>`
   - **Scoped Relaxation ONLY:** This flag overrides *only* `E-SPEC-TRUST-EXPIRED` (converting expired `by trust` items into audited runtime-guarded overrides). It **never** disables Wall 2 `gift-verifier`, `GFC1 v2` checks for all other laws, MVS-2A borrow safety, or Mode 3 taint/IFC checks.
   - **Tamper-Evident Audit Record:** Emits a cryptographically hash-chained **`TrustExpiredOverride`** record (containing incident ID, commit SHA, builder identity, expired law IDs, and timestamp) into **`GFAUDIT1`** (BLAKE3 bi-temporal audit log) for mandatory post-incident review.

### 5. Formal & Practical Consequences
- **Formal:** Preserves strict soundness boundaries (`Evidence::Trust` never contaminates `Evidence::Proven`), guarantees runtime fail-safety via checked `CoreErr`, and ensures zero blind spots during hotfixes.
- **Practical:** Eliminates both silent `assume` rot and 3 AM deployment deadlocks, while giving security/compliance auditors a single command (`gift audit --trust`) and a tamper-evident `GFAUDIT1` trail.

### 6. Cross-References
- **ADRs:** ADR-016 (Unified `spec`), ADR-017 (Evidence Lattice), ADR-019 (SMT Timeout Rescue).
- **Master Spec:** `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (§3 `GFAUDIT1`), `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #1), `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 8 `F10`, Track 10 #6).

---

## ADR-019: SMT Timeout Rescue (`MARCO` MUS Runnable Counterexamples, Zero-Trust AI CEGIS Ghost Lemma Synthesis, Dev Guard vs. `--strict` Fail-Closed)

- **Status:** Locked (Milestones 23–26, 28–30)
- **Affected Layers & Crates:** L3 (`gift-verify`), L5 (`gift-cli`, `gift-lsp`, `gift.diag.v1`), Wall 2 (`gift-verifier` `0xFF` gate)
- **Governing Principles:** Fundamental Law #1 Mitigation, 30-Second SMT Timeout Rescue, AI-First Repair Contract (`spec_immutable: true`)

### 1. Context
The single biggest reason formal-verification languages (Dafny, Verus, F\*) fail in everyday engineering teams is the **"Opaque SMT Timeout Wall"**: a developer changes two lines of business logic, the solver spins for 30 seconds and prints `unknown (timeout)`, and the developer has no idea whether:
1. Their code has a real bug,
2. Their specification is contradictory or missing a precondition,
3. A nonlinear or loop expression simply needs a 1-line helper lemma, or
4. The solver choked on an irrelevant branch.

Furthermore, when AI coding agents are given an opaque `timeout` error and allowed to edit the file freely, they exhibit **reward hacking**: weakening or deleting the `spec` clause to make the compiler turn green.

### 2. Considered Options
| Option | Timeout / Failure UX | Automated Proof Repair | Dev vs. Release Behavior |
| :--- | :--- | :--- | :--- |
| **Option A (Locked): 4-Layer SMT Timeout Rescue + Zero-Trust AI CEGIS + Dev/`--strict` Split** | Progressive LSP (no Alethe) -> `<=1.5s` `gift verify --explain` (branch split + 5-class classifier + 500ms `bolero`/DST fuzzer) -> `MARCO` MUS runnable native Gift `example`/`simulate` counterexamples -> untrusted AI CEGIS ghost-lemma synthesis checked by Wall 2 with `spec_immutable: true`. | Zero-trust AI CEGIS proposes ghost lemmas/invariants/ranks; **Wall 2 verifies every proof**. | `--dev`: `0xFF DevHole` allowed (`FLAG_ALLOW_DEV_HOLES`) + checked `CoreErr` runtime guard; `--strict`/`--release`: **fail-closed** (zero `0xFF`). |
| **Option B: Raw SMT-LIB2 Dump + Manual Z3 Tuning** | Print `unknown` + raw `.smt2` file path; tell developer to tune Z3 random seeds or triggers. | None. | Same timeout blocks both dev and release. |
| **Option C: Trusted AI Repair / Auto-Weakening** | Let an LLM rewrite code *and* specs until `z3` returns `unsat`, or trust LLM-generated proof verdicts without Wall 2. | LLM edits arbitrary AST nodes. | **Unsound** — AI reward-hacks by weakening specs (`when false`) or hallucinating proofs. |

### 3. Rejected Alternatives & Exact Failure Modes
1. **Raw SMT-LIB2 Timeout Wall (Option B) — Failure Modes:**
   - **Failure Mode 1 (Developer Abandonment):** Backend engineers cannot debug 4,000-line SMT-LIB2 dumps or quantifier-trigger loops; productivity collapses within days.
   - **Failure Mode 2 (LSP Keystroke Stalls):** Running full `cvc5 --produce-proofs` Alethe generation on every IDE edit causes multi-second editor freezes.
2. **Unconstrained / Trusted AI Repair (Option C) — Failure Modes:**
   - **Failure Mode 1 (Spec Reward Hacking):** Without `spec_immutable: true`, an AI agent fixing a failing `conserves` law will weaken `must` or add a vacuous `when` guard to pass `gift check`.
   - **Failure Mode 2 (Hallucinated Proof Soundness):** LLMs cannot be part of the TCB; any unverified AI proof claim is indistinguishable from a soundness bug.

### 4. Locked Decision
Gift v1.0 locks a **30-Second SMT Timeout Rescue Architecture** composed of five tightly integrated layers:

1. **Progressive Verification in Dev & LSP:**
   - `gift-lsp` runs on Salsa 2022 (`<= 30ms` p95) with an out-of-Salsa, generation-gated, debounced `SmtWorkerPool` (preventing stale solver results from overwriting newer edits).
   - Dev and LSP modes **skip Alethe proof generation** (accepting Tier 1 `Unsat` or Tier 2 `z3` `unsat` cached in `GFTPC001` as `0xFF DevHole` when `FLAG_ALLOW_DEV_HOLES` is enabled). Full `cvc5` + `carcara` -> `GFC1 v2` proof generation runs only in `--strict` / `--release` / CI.
2. **`gift verify --explain` (`<= 1.5s` Diagnosis Pipeline):**
   - Automatically splits the failing VC into parallel per-branch sub-VCs (`<= 1.5s` budget) to isolate the exact offending `match`/`if` path.
   - Runs a **5-class root-cause classifier** (e.g., *Real Counterexample*, *Missing Precondition/Refinement*, *Nonlinear Arithmetic/Needs `PolyCone` Hint*, *Loop Invariant/Rank Needed*, *Axiom/Frame Omission*).
   - Launches a **500ms `bolero` / Tier 2 DST boundary fuzzer** targeting the isolated branch to rapidly surface concrete failing inputs even when SMT returns `unknown`.
3. **`MARCO` MUS / MCS Runnable Counterexamples:**
   - On `unsat` (contradictory assumptions) or `sat` (counterexample), Tier 2 runs bounded **`MARCO` MUS/MCS** (`MAX_MUS = 3`, `50ms` LSP / `200ms` CLI via `(check-sat-assuming)`).
   - Decodes exact integer and `Decimal<S>` models back into **native Gift syntax** (zero leaked `_sN`, `__bb`, or `.rs` artifacts via `GFTSPAN2`) and emits:
     - Structured NDJSON diagnostics (`gift check --json`, `gift.diag.v1`) with `MachineApplicable` `fix_edits`;
     - A copy-pasteable, runnable `example` or `simulate` regression test reproducing the exact counterexample;
     - LSP Quick-Fixes (`when` guard synthesis, `prefer`, or `@test`/`example` insertion).
4. **Zero-Trust AI CEGIS Ghost Lemma Synthesis Loop:**
   - When a VC escalates past Tier 1/2 (e.g., complex loop invariant, `PolyCone` witness, or `by rank` function), Gift supports a **Counterexample-Guided Inductive Synthesis (CEGIS)** loop where an untrusted LLM proposes candidate ghost lemmas, loop invariants, or rank expressions.
   - **Anti-Reward-Hacking Lock (`spec_immutable: true`):** During automated repair/synthesis, `gift check --json` cryptographically pins the SHA-256 hash of all `spec` clauses; any edit touching a `spec` law is rejected immediately.
   - **Zero-Trust Verification:** Every AI-synthesized lemma must be discharged by Wall 1 into a valid `GFC1 v2` certificate and independently accepted by **Wall 2 `gift-verifier`**. The LLM has **zero TCB privilege**.
5. **Dev Runtime Guard vs. `--strict` Fail-Closed Boundary:**
   - **`--dev` mode:** Unproved or timed-out VCs may be parked temporarily behind `0xFF DevHole` (`FLAG_ALLOW_DEV_HOLES`), which lowers to a checked `CoreErr` runtime guard so developers can iterate at `<= 50ms` in `gift-vm`.
   - **`--strict` / `--release` mode:** Wall 2 **unconditionally rejects `0xFF DevHole`**. Every law must be either `GFC1 v2`-verified (`by smt`/`induction`/`rank`), explicitly `by dst` (within Evidence Lattice rules), or governed by an active, audited `by trust(reason, ticket, expires)` (ADR-018).

### 5. Formal & Practical Consequences
- **Formal:** Preserves 100% Wall 2 soundness—neither progressive LSP shortcuts, `MARCO` heuristics, nor AI CEGIS loops can ever bypass `GFC1 v2` checking in `--strict`/`--release`.
- **Practical:** Turns opaque 30-second `unknown` walls into actionable `<1.5s` diagnostics, concrete Gift counterexamples, and automated zero-trust lemma repair.

### 6. Cross-References
- **ADRs:** ADR-012 (Dual-Wall), ADR-014 (`0xFF DevHole`), ADR-015 (Tier 1/2/3 Solvers), ADR-018 (`by trust`).
- **Master Spec:** `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Laws #1–#2), `09_DX_AI_AUTHORING_AND_SMT_RESCUE.md`, `APPENDIX_C_MILESTONE_1_TO_30_LEDGER.md` (M23 Track 6, M26 Track 6).

---

## ADR-020: Macro-Free Safe Compile-Time Metaprogramming (`P3.75` `const` in `gift-vm` Role 4 + Read-Only `std.reflect` with `opaque`/`Secret<T>` Firewalls) & `+0 LOC` Wall 2 TCB Proof

- **Status:** Locked (Milestone 32 Track 5)
- **Affected Layers & Crates:** L0 (`gift-syntax`), L2/L3 (`gift-check`, `gift-vm` Role 4, `P3.75` const-eval pass), Wall 2 (`gift-verifier` — **+0 LOC**)
- **Governing Principles:** CTO Principle #2 (Zero-`@`, Exact 30 Global Keywords), Zero-RCE Supply-Chain Security (M23 Track 8), Zero Wall 2 TCB Expansion

### 1. Context
Production backend languages need ergonomic compile-time computation and structural code specialization: lookup tables, compile-time regex/DFA tables, wire-layout assertions, fixed-size buffer capacities (`Str<N>`, `[U8; N]`), and generic field-traversal utilities (e.g., redacting/formatting/serializing domain structs without runtime reflection overhead).

However, traditional metaprogramming systems catastrophically violate Gift's core guarantees:
- **Rust `proc-macro` + `build.rs`** execute arbitrary native code at compile time, creating supply-chain RCE vectors (explicitly banned by M23 Track 8), breaking cross-OS bit-exact build reproducibility, and crippling incremental LSP analysis.
- **Zig arbitrary `comptime`** allows functions to mutate/synthesize arbitrary types and perform duck-typed structural dispatch, breaking Gift's decidable principal typeability, `GFI1 v2` 4-hash early-cutoff boundaries, and LL(1) readability.
- **Runtime Reflection (RTTI — Go/Java)** requires heap allocation and runtime type tables (violating `#![no_std]` zero-alloc `core_m0`) and risks leaking `opaque type` invariants or Mode 3 `Secret<T>` payloads at runtime.

Milestone 32 Track 5 solved this by designing a **macro-free, zero-RCE, read-only compile-time metaprogramming tier** powered by Gift's existing `#![forbid(unsafe_code)]` bytecode engine (`gift-vm`).

### 2. Considered Options
| Option | Mechanism | Supply-Chain / RCE Risk | Type System & `GFI1 v2` Impact | Wall 2 TCB Impact |
| :--- | :--- | :--- | :--- | :--- |
| **Option A (Locked): `P3.75` `const` in Air-Gapped `gift-vm` Role 4 + Read-Only `std.reflect`** | Contextual `const` (`const fn`, `const let`, `const if`, `const for`, `const N`) evaluated at `P3.75` in `gift-vm` (`with []` pure only, fuel-bounded, `SafeBumpSlab`, `BLAKE3` cached) + read-only comptime `std.reflect` with `opaque`/`Secret<T>`/RTTI firewalls. | **Zero RCE** — air-gapped bytecode VM, zero I/O, deterministic across OS/arch. | **Clean** — strictly typed, read-only reflection, zero new global keywords, preserves `GFI1 v2` early cutoff. | **`+0 LOC`** — completely evaluated & erased before P6 SMT and P8 Wall 2. |
| **Option B: Rust-Style `proc-macro` / `build.rs`** | Compile and run arbitrary native plugins that rewrite token streams. | **Severe RCE** — any dependency can exfiltrate secrets during `gift check`. | Breaks IDE/LSP predictability and reproducible builds. | Indirectly destabilizes generated `M0-ANF` auditing. |
| **Option C: Zig-Style Arbitrary `comptime` Type Synthesis** | Allow arbitrary `comptime` functions to construct/mutate types and duck-type fields. | Low (if sandboxed), but non-terminating. | **Destructive** — breaks principal typeability, `GFI1 v2` interface hashing, and clean error reporting. | High — forces Wall 2 or pre-Wall-2 normalization to handle arbitrary synthesized nominal types. |
| **Option D: Runtime Reflection / RTTI** | Emit runtime type descriptors and dynamic field accessors. | Zero build-time RCE. | Violates `#![no_std]` zero-alloc `core_m0`; leaks `opaque` and `Secret<T>` boundaries. | Would force Wall 2 to model dynamic reflection dispatch. |

### 3. Rejected Alternatives & Exact Failure Modes
1. **Rust `proc-macro` / `build.rs` (Option B) — Failure Modes:**
   - **Failure Mode 1 (Build-Time Supply-Chain RCE):** Directly contradicts Gift's M23 Track 8 Zero-RCE package security model (`archive_guard`, zero `build.rs`, zero proc-macros, monotonic effect-budget sandbox).
   - **Failure Mode 2 (Non-Determinism):** Macros can read wall clocks, env vars, or filesystem state, breaking `gift doctor --verify-repro` bit-exact cross-OS builds.
2. **Arbitrary `comptime` Type Mutation (Option C) — Failure Modes:**
   - **Failure Mode 1 (Type-Inference & LSP Collapse):** When a function's return *type* depends on arbitrary Turing-complete evaluation, Salsa 2022 incremental checking cannot isolate body edits from interface signatures (`GFI1 v2`).
   - **Failure Mode 2 (Encapsulation Breach):** Unrestricted structural reflection over foreign types violates `opaque type` invariants.
3. **Runtime Reflection / RTTI (Option D) — Failure Modes:**
   - **Failure Mode 1 (Zone A Violation):** Dynamic type descriptors and boxed `Any` values violate Zone A's zero-alloc, statically stack-bounded `core_m0` contract.
   - **Failure Mode 2 (Mode 3 IFC Leak):** Generic runtime serializers using RTTI can inadvertently inspect and serialize `Secret<T>` or `SealedPii` fields, violating Termination-Insensitive Non-Interference (TINI).

### 4. Locked Decision
1. **Contextual `const` Syntax (Zero New Global Keywords):**
   - `const` is a strictly contextual modifier (not in the 30 global reserved words), supporting:
     - `const fn` (pure compile-time-evaluable functions),
     - `const let` (compile-time constants),
     - `const if` / `const for` (statically unrolled compile-time branching and field/variant iteration),
     - `const N` (const generic parameters, e.g., `Str<N>`, `[U8; N]`, `Decimal<S>`).
2. **`P3.75` Pipeline Placement & Air-Gapped `gift-vm` Role 4:**
   - Runs at Pass **`P3.75`** — strictly *after* type/effect checking (`P1`–`P3`) and *before* Zone A SMT VC extraction (`P6`), Rust codegen (`P7`), and Wall 2 auditing (`P8`).
   - Executes inside **`gift-vm` Role 4** (extending the existing 3-role `#![forbid(unsafe_code)]` `GFVM1` engine: Role 1 `<=50ms` dev/test, Role 2 `std.plugin`, Role 3 Path C DDC oracle):
     - **Pure Effect Row Only (`with []`):** Zero I/O, zero network, zero filesystem, zero wall clock, zero RNG — mathematically zero build-time RCE.
     - **Resource-Bounded & Deterministic:** Enforces weighted fuel (`ChargeFuel` + `WCF_upper`) and `SafeBumpSlab` memory bounds (`gift.toml [limits.vm]`), sharing exact `gift-core-axioms::kernels` so comptime arithmetic is bit-identical to AOT `rustc`.
     - **Incremental Caching:** Memoized in Salsa 2022 under domain-separated `BLAKE3("GIFT:CONST:V1\0")`.
3. **Read-Only Comptime-Only `std.reflect` With 3 Hard Firewalls:**
   - Provides strictly read-only structural inspection intrinsics usable only inside `const` contexts: `type_info<T>()`, `fields_of<T>()`, `variants_of<T>()`.
   - **Firewall 1 (`opaque type` Encapsulation):** Inspecting the internal representation of a foreign `opaque type` fails compilation with **`E-REFLECT-OPAQUE-TYPE`**.
   - **Firewall 2 (Mode 3 IFC `Secret<T>` Non-Leakage):** Reflecting over or branching on the value/layout of `Secret<T>` or `SealedPii` in a way that leaks into non-secret channels or `Display`/`Codec` fails compilation with **`E-IFC-SECRET-LEAK`**.
   - **Firewall 3 (Zero RTTI / Runtime Escape):** Attempting to pass `TypeInfo`, `FieldInfo`, or `VariantInfo` values past `P3.75` into runtime code fails compilation with **`E-REFLECT-RUNTIME-ESCAPE`**.
4. **Formal `+0 LOC` Wall 2 TCB Proof:**
   - **Theorem:** *Adding `P3.75` `const` and `std.reflect` requires strictly `+0 LOC` in Wall 2 (`gift-verifier`) and introduces zero new trust assumptions.*
   - **Proof Sketch:**
     1. Every `const let`, `const fn` call, `const if` branch, `const for` loop, and `std.reflect` intrinsic is **totally evaluated and erased** at `P3.75` into concrete ground literals, dead-branch-eliminated `M0-ANF` expressions, and statically unrolled field accesses.
     2. By the time `P6` (`gift-verify`) extracts VCs and `P7` (`gift-codegen-rust`) emits `core_m0.rs`, **zero `const` evaluation constructs and zero `std.reflect` types exist** in the emitted Rust AST or `GFC1 v2` certificate.
     3. Even if `gift-vm` Role 4 or `P3.75` suffered a miscompilation bug (e.g., evaluating a `const fn` table incorrectly), Wall 2 (`gift-verifier`) still independently parses the *resulting concrete `core_m0.rs` AST*, re-extracts `vc_sha256`, and verifies every `spec` invariant against the actual materialized values.
     4. Therefore, `gift-vm` Role 4 remains strictly inside untrusted Wall 1, Wall 2's `{syn, sha2}` dependency graph is unchanged, and Wall 2's TCB growth is identically **`+0 LOC`**.

### 5. Formal & Practical Consequences
- **Formal:** Delivers expressive compile-time specialization and zero-boilerplate generic field traversal with zero RCE, zero RTTI, zero TINI leakage, and mathematically zero expansion of the Wall 2 TCB.
- **Practical:** Reuses the already-built `gift-vm` bytecode engine (Anti-NIH), keeps `gift check`/`gift lsp` fast via `BLAKE3("GIFT:CONST:V1\0")` caching, and eliminates the entire ecosystem demand for unsafe procedural macros.

### 6. Cross-References
- **ADRs:** ADR-012 (Dual-Wall Architecture), ADR-013 (Wall 2 Dependency Hygiene & Zero LOC Caps), ADR-014 (`GFC1 v2`).
- **Master Spec:** `05_GIFT_VM_GFVM1_SPEC.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 5), `13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (§2 Contextual Keywords), `APPENDIX_A_FROZEN_EBNF.ebnf`.
