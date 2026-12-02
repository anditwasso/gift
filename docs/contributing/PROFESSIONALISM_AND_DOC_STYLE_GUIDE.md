> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md)

# Gift Professionalism, Formal Rigor, and Documentation Style Guide

- **Status**: Normative (RFC-2119)
- **Scope**: Root documentation, `docs/`, `spec/`, `proofs/lean4/`, `crates/`, `tcb/`, `bin/`, and `scripts/`
- **Standards Baseline**: BCP 14 (IETF RFC 2119 & RFC 8174), Rust API Guidelines & RFC 1574, Lean 4 / Mathlib4 Documentation Conventions, and POPL / PLDI / SOSP Artifact Evaluation Standards

## 1. Normative Prose and Terminology Honesty (RFC-2119)

The key words **MUST**, **MUST NOT**, **REQUIRED**, **SHALL**, **SHALL NOT**, **SHOULD**, **SHOULD NOT**, **RECOMMENDED**, **MAY**, and **OPTIONAL** in normative Gift specifications are to be interpreted as described in RFC 2119 and RFC 8174 when, and only when, they appear in all capitals.

### 1.1 Timeless Truth and Prohibition of Internal Jargon

Public specifications, root documents, source files, diagrams, and proof modules **MUST** read as timeless technical specifications rather than chronological development logs.

- **Prohibited Development-Diary Tokens**: Active root documents, `docs/` (excluding `docs/archive/`), `spec/`, `proofs/`, and Rust crates **MUST NOT** contain internal batch numbers, legacy workspace codenames, or temporary audit hashes (including numbered batch/lane/stage counters, historical 11-crate workspace nicknames on a 27-crate workspace, or legacy read-only audit commit prefixes). Historical release notes belong exclusively in `CHANGELOG.md`.
- **Prohibited Promotional Rhetoric**: Filenames, document titles, public Rust/Lean identifiers, code comments, and emitted code templates **MUST NOT** use self-congratulatory or marketing modifiers (such as superlative tier labels, hype adjectives for quality or perfection, or vendor/crate buzzwords). Use descriptive, falsifiable technical nouns instead (e.g., `rust0_emitter`, `multi_target_codegen_standard`, `crate_catalog_synth`).
- **Prohibited Host Path Leaks**: No tracked file in the repository **MAY** contain local machine or sandbox container absolute paths (such as container working roots, user home directories on macOS/Linux/Windows, or temporary build artifact directories). All manifests and lockfiles (including `spec/SSOT_LOCK.json`) **MUST** use repository-relative POSIX paths.
- **Pure-English Documentation and Diagram Hygiene**: The active repository trunk (root docs, `docs/`, `proofs/`, `crates/`, `tcb/`, `bin/`, and all rendered/source SVG, Mermaid, and ASCII diagrams) **MUST** use clear, consistent technical English with ASCII-clean identifiers. Markdown documents **MUST NOT** use standalone `---` horizontal rule dividers (rely on hierarchical `##`/`###` headings for section structure). Translations, if maintained, **MUST** live in dedicated mirrors under `docs/i18n/<locale>/`.

### 1.2 Evidence-Tier Honesty Taxonomy (`T0`–`T3`)

All formal-assurance claims **MUST** use the five mutually exclusive evidence tiers defined normatively in the [Verification & Proof Matrix](../concepts/VERIFICATION_AND_PROOF_MATRIX.md). Constant-parity scripts **MUST NOT** be labeled `L2.5` or `T2.5`, which is strictly reserved for mechanical Rust-to-Lean extraction of the Wall 2 TCB:

- Tier `T0` (`T0_ConstantParity`): Automated cross-check verifying byte-exact equality of wire constants, opcodes, bitmasks, and domain-separation tags between Rust and Lean/JSON. Non-goal: does **not** prove semantic refinement or translation validation of executable verifier logic.
- Tier `T1` (`T1_AbstractModel`): Machine-checked Lean 4 proofs over abstract language, IR, or protocol models (`0 sorry`, `0` custom axioms, `0 unsafe`, `0 partial`). Non-goal: establishes design consistency only; does **not** prove correctness of the Rust implementation.
- Tier `T2` (`T2_ArtifactCert`): Per-compilation export of `GFC3-v1` proof certificates and domain receipts verified independently by the air-gapped Wall 2 verifier kernel. Non-goal: soundness holds up to the Wall 2 kernel implementation and explicit threat-model assumptions.
- Tier `T2.5` (`T2_5_ExtractedTcb` / `L2.5`): Mechanical Rust-to-Lean extraction (e.g., Charon/Aeneas) proving functional refinement of executable Wall 2 TCB crates (`gift-tcb-core`, `gift-verdict-mux`). Non-goal: **MUST NOT** be claimed until mechanical extraction and refinement proofs compile cleanly in CI.
- Tier `T3` (`T3_CertifiedCodegen`): Machine-checked end-to-end refinement or translation validation linking `.gift` source semantics through IR to emitted machine code. Non-goal: **MUST NOT** be claimed until concrete backend bisimulation compiles cleanly in CI.

### 1.3 Simulation vs. Bisimulation Precision

- A unidirectional simulation proof **MUST** be named `ForwardSimulation` or `BackwardSimulation`.
- The term `Bisimulation` **MUST NOT** be used unless the module proves a symmetric bidirectional step relation (or an instantiated semantic equivalence theorem over concrete source and target semantics).
- Bitwise operations in Lean 4 models **MUST** be formalized using `BitVec` (e.g., `BitVec 64` with `^^^`, `|||`, `&&&`) or uninterpreted abstract parameters, never approximated by signed integer arithmetic (`|a| - |b|` or `a + b`).

### 1.4 Academic Rigor for Specifications and Complexity Claims

1. **Formal Semantics Required**: Core language, memory, and proof-checker specifications (`spec/02`, `spec/03`, `spec/06`) **MUST** express typing judgments via standard inference rules, heap/reference-count state machines via labeled transition systems (LTS), and certificate opcodes via explicit deduction rules rather than prose alone.
2. **Three-Part Binding for Complexity and Optimality Claims**: Every complexity bound, information-theoretic lower bound, or optimality claim **MUST** state in the same section: (a) exact preconditions (e.g., strict Conventional SSA without ABI pre-coloring conflicts), (b) worst-case degradation or fallback behavior (e.g., DEXPTIME-complete worst case for nested `let`-polymorphism; heuristic IRC fallback), and (c) primary peer-reviewed citation (author, venue, year).
3. **Mandatory `Failure Modes & Non-Goals` Section**: Every security, verification, or determinism specification **MUST** include an explicit `Failure Modes & Non-Goals` section stating out-of-scope attacker models (e.g., Spectre transient execution, physical DPA) and falsifiable failure conditions.
4. **Zero-Prose-Number SSOT**: Prose documents (`README.md`, `PROJECT_STATUS.md`, `OPEN_GAPS.md`, `BENCHMARKS.md`) **MUST NOT** hardcode volatile repository counts (module counts, theorem counts, SLOC, example counts). Volatile metrics **MUST** reference generated views (`docs/generated/SYSTEM_SNAPSHOT.md`, `proofs/THEOREM_INDEX.md`) or deterministic `<!-- AUTO-METRIC:<key> -->` anchors synchronized by CI.

## 2. MECE Boundary Review Checklist (Mandatory for Every PR and RFC)

Every pull request and RFC touching specifications, compiler passes, Wall 2 microkernels, standard-library modules, or Lean 4 models **MUST** pass both halves of the MECE Boundary Review before merge.

### 2.1 Containing-Boundary Audit (Cross-Component Disjointness)

1. **Five-Plane Ownership**: Every modified artifact belongs to exactly one trust plane (Wall 0 Proposer, Wall 1 Untrusted Producer, Wall 2 Air-Gapped 15-Crate TCB, Plane 3 Lean 4 Proof Plane, or Plane 4 Runtime/Hardware). Zero dependency edges cross from Wall 1 into Wall 2 (`just dag`).
2. **Three-Zone Call Law**: Zone A (`core_m0`) never calls or captures Zone B/C ports, `PtrInt`, `port Atomic`, or `TestOnly` modules; Zone C ingress always wraps raw external bytes in `Untrusted<T>`.
3. **Zero Surface and TCB Bloat**: Domain features, stdlib additions, and bug fixes add `+0` global keywords beyond the frozen 21-word LL(1) surface and `+0` external dependencies or unbudgeted SLOC to Wall 2 crates.
4. **Wall 1 vs. Wall 2 Physical Test Separation**: Wall 2 `src/` directories contain **0** test lines (`G-TS-1`); Wall 1 `src/*.rs` files contain **0** inline `#[cfg(test)] mod { ... }` blocks (`G-TS-2`) and any white-box `src/<mod>/tests.rs` file stays `<= 250 SLOC` (`G-TS-3`).
5. **Single-Owner Documentation SSOT**: Every concept, diagnostic code, and wire-format table has exactly one canonical owner registered in `docs/ARCHITECTURE.toml` and `spec/machine/*.json` (zero unregistered `E-*` codes, zero duplicated prose tables).

### 2.2 Intrinsic-Boundary Audit (Internal Exhaustiveness and Non-Overlap)

1. **Disjoint Algebraic Partitions**: Every enum, bitmask, opcode `sub5` selector, `GateId`/`mk_mask` mapping, and `UnknownReason` taxonomy is pairwise disjoint and collectively exhaustive, with all reserved bits rejected fail-closed.
2. **Explicit Lattice Bottom and Orthogonal Polarity**: Bounded lattices (such as `EvidenceLevel`: `Unproved < Trust < Runtime < Dst < Proven`) define an explicit absorbing bottom element and never conflate verdict polarity (`GateStatus`) with assurance strength (`EvidenceLevel`).
3. **Fail-Closed Unknown Handling**: Solvers, `decide` holes, MARCO MUS oracles, and parsers never upgrade `Unknown` or budget exhaustion to `Unique` or `Unsat`, and never silently fall back after `InfraAbort`.
4. **Hygienic Verification Conditions**: Declarative invariants (`always`, `keep`, `never`) never self-assume their own goal as a premise, carry dual anti-tautology witnesses (`w_sat` + `w_viol`) where required, and bind all security-critical metadata into cryptographic digests.
5. **Monotone Proof-Tier Honesty**: Every theorem, RFC, and README claim cites its exact `T0`–`T3` tier and states explicit non-goals.

## 3. Rust API Guidelines & RFC 1574 Documentation Standard

### 3.1 Crate, Module, and Item Coverage

- Every non-test `.rs` file **MUST** begin with crate-level or module-level `//!` documentation summarizing its responsibility, protocol/spec anchor, and key invariants.
- Every public (`pub`) module, struct, enum, variant, trait, type alias, constant, static, and function **MUST** have `///` documentation.
- All Wall 1 crate roots (`src/lib.rs`) **MUST** enable `#![warn(missing_docs)]` (graduating to `#![deny(missing_docs)]`). All 15 Wall 2 TCB crates **MUST** enable `#![deny(missing_docs)]` alongside `#![forbid(unsafe_code)]` and `#![cfg_attr(not(test), deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable))]`.
- CI **MUST** enforce `RUSTDOCFLAGS="-D warnings -D rustdoc::broken_intra_doc_links" cargo doc --workspace --no-deps`.

### 3.2 RFC 1574 Summary Sentence Grammar

- Function and method `///` docstrings **MUST** start with a concise, third-person singular indicative verb phrase (`Parses ...`, `Verifies ...`, `Computes ...`, `Returns ...`, `Emits ...`).
- Imperative openers (`Parse ...`, `Compute ...`, `Emit ...`) and filler prefixes (`This function ...`, `This method ...`) **MUST NOT** be used.
- Type and module summaries **SHOULD** start with a concise noun phrase (`Decoded 48-byte GFC3-v1 container header.`).

### 3.3 Mandatory Contract Sections (`C-FAILURE`, `C-PANIC`, `C-SAFETY`)

- **`# Errors`**: Every `pub fn` returning `Result<T, E>` **MUST** include an `# Errors` section enumerating the error variants (or failure classes) and the exact conditions that trigger them.
- **`# Panics`**: Every `pub fn` that can panic (via `panic!`, `unwrap`, `expect`, unchecked indexing, or assertion) **MUST** include a `# Panics` section documenting the panic conditions.
- **`# Safety`**: Every `pub unsafe fn` **MUST** include a `# Safety` section specifying every invariant the caller must uphold. Every `unsafe { ... }` block **MUST** be preceded by a `// SAFETY: ...` comment proving why those invariants hold at that call site.
- **`# Examples`**: Core public algorithms and wire-format codecs **SHOULD** include minimal, runnable doctests under `# Examples`.
- **Clippy Enforcement**: CI **MUST** run `cargo clippy --workspace --all-targets -- -D warnings -D clippy::missing_errors_doc -D clippy::missing_panics_doc -D clippy::missing_safety_doc -D clippy::undocumented_unsafe_blocks`.

### 3.4 Inline Comments (`//`): Why, Not What

Inline `//` comments **MUST** explain non-obvious invariants, security trade-offs, boundary conditions, or canonical spec clauses (e.g., `// Spec 06 §3.1: reject non-zero reserved flags fail-closed.`). Comments **MUST NOT** narrate literal control flow, leave commented-out dead code, or record chronological development history.

## 4. Lean 4 / Mathlib4 Docstring Standard

### 4.1 Module Header Template (`/-! ... -/`)

Every `.lean` file under `proofs/lean4/` **MUST** open with a `/-! ... -/` module docstring (never bare `--` header comments) containing:

```lean
-- SPDX-License-Identifier: MPL-2.0
/-!
# <Concise Technical Title>

`[Evidence: T1 Abstract Model]`

<One-paragraph summary of what this module formalizes.>

## Main definitions
* `Namespace.DefName`: <Plain-language meaning.>

## Main statements
* `Namespace.theorem_name`: <Plain-language theorem statement.>

## Scope and Non-Goals
* <Explicit boundaries and what is NOT proved here.>

## References
* <Author(s), Venue Year.>
-/
```

### 4.2 Declaration Docstrings (`/-- ... -/`) and Kernel Hygiene

- Every public `def`, `abbrev`, `structure`, `inductive`, `class`, and `theorem` **MUST** carry a `/-- ... -/` docstring explaining its mathematical or engineering meaning in plain English rather than restating Lean syntax.
- For multi-line docstrings, `/--` and `-/` **MUST** appear on their own lines, aligned with the declaration and wrapped at `<= 100` columns.
- `proofs/lean4/lakefile.toml` **MUST** enable `autoImplicit = false`, `warningAsError = true`, and (once backlog docstrings are closed) `weak.linter.missingDocs = true`.
- Declarations **MUST** preserve idiomatic multi-line formatting (one `| constructor` or `| branch =>` per line for multi-branch definitions) and maintain zero `sorry`, zero `admit`, zero custom `axiom`, zero `unsafe`, zero `partial`, and zero `native_decide`.

## 5. Eight Canonical Before-and-After Rewrite Examples

The eight pairs below illustrate concrete upgrades from legacy patterns to normative Gift style.

### Example 1: Root Documentation — Removing Diary Jargon and Fixing Evidence Tiers (`README.md`)

**Before:**
```markdown
## Verified Architecture (Internal Batch 31-33)

- **Lean 4.36.0 Formal Library (L1 + L2 + L2.5)**: 96 `.lean` modules, 27,697 audited declarations
  covering L1 Abstract Models, L2 Wire/IR Refinement (`BackendBisimulation.lean`), and
  L2.5 Rust-to-Lean TCB Cross-Equivalence (`TcbRustEquivalence.lean`: 28/28 constants checked).
```

**After:**
```markdown
## Architecture & Verification Scope (`v0.2.0`)

- **Formal Assurance Boundary** (counts synchronized via `docs/generated/SYSTEM_SNAPSHOT.md`):
  - **T1 (Abstract Mechanized Models)**: Lean 4.36.0 modules verified by `lake exe axiom-check`
    with zero `sorry` and zero custom axioms. These proofs establish abstract design consistency
    and do **not** prove semantic refinement of the Rust implementation.
  - **T0 (TCB Wire-Constant Parity)**: `scripts/verify_tcb_constant_parity.py` checks byte-exact
    equality of 28 wire constants, opcodes, bitmasks, and domain-separation tags between
    `crates/gift-tcb-core` / `tcb/gift-verdict-mux` and `Gift/Refinement/TcbWireConstants.lean`.
  - **T2.5 / T3 (Certified Implementation Refinement — Open)**: Mechanical Rust-to-Lean extraction
    (e.g., via Charon/Aeneas) remains open; see [OPEN_GAPS.md](OPEN_GAPS.md).
```

### Example 2: Lean T0 Parity Module — Removing `Translation-Validation` Misuse (`TcbWireConstants.lean`)

**Before:**
```lean
-- SPDX-License-Identifier: MPL-2.0
/-!
Gift Core v1.0 L2.5 Translation-Validation / Rust-to-Lean TCB Cross-Equivalence Bridge.

Formalizes the exact wire constants, opcodes, bitmasks, and domain-separation tags from:
- `crates/gift-tcb-core/src/gfc3.rs`
- `tcb/gift-verdict-mux/src/lib.rs`
-/
```

**After:**
```lean
-- SPDX-License-Identifier: MPL-2.0
/-!
# GFC3 & Verdict-Mux Wire-Constant Parity Specification

`[Evidence: T0 Constant Parity]`

Mirrors the 28 normative wire constants, 3-bit proof opcodes, bitmasks, and domain-separation
tags defined in `crates/gift-tcb-core/src/gfc3.rs` and `tcb/gift-verdict-mux/src/lib.rs`.

## Scope and Non-Goals
* Byte-level equality between these Lean definitions and Rust source literals is checked by
  `scripts/verify_tcb_constant_parity.py`.
* This module does **not** perform translation validation or prove semantic refinement of the
  Rust verifier functions.

## Main definitions
* `GFC3_RAW_MAGIC`, `GFC3_VERSION`, `GFC3_ALLOWED_FLAGS_MASK`: Container header constants.
* `OP_RUP_ADD` .. `OP_RES_CONS`: Section 3 proof-step 3-bit opcodes.
* `MK_ALL_12_MASK`, `ALL_GATES_MASK`: Verdict-multiplexer bitmask constants.
-/
```

### Example 3: Lean Simulation Model — Fixing `Bisimulation` Naming and `BitVec 64` Semantics

**Before:**
```lean
-- Gift Core v1.0 L2 IR/Backend Refinement: UPQ SSA trace LTS, forward simulation,
-- branchless CT, multi-target equivalence.
namespace Gift.Refinement.BackendBisimulation

def stepCtInstr (pc : Nat) (rf : RegFile) (ins : CtInstr) : RegFile × CtLeakEvent :=
  let rf' := match ins with
    | .ctSelect dst c t f => rf.set dst (ctSelectVal (rf c) (rf t) (rf f))
    | .ctXor dst a b      => rf.set dst (Int.ofNat (rf a).natAbs - Int.ofNat (rf b).natAbs)
    | .ctOr dst a b       => rf.set dst (rf a + rf b)
  (rf', .aluStep pc ins.opTag)
```

**After (renamed to `AbstractForwardSimulation.lean`):**
```lean
-- SPDX-License-Identifier: MPL-2.0
/-!
# Abstract Forward Simulation and Branchless ALU Trace Non-Interference

`[Evidence: T1 Abstract Model]`

Defines a generic labeled transition system (`UpqLts`), weak forward simulation (`ForwardSim`),
and a deterministic-target trace-preservation theorem (Leroy, CACM 2009, §2.1). Models a 64-bit
branchless ALU core over `BitVec 64` whose program-counter/opcode trace is independent of
register values.

## Scope and Non-Goals
* Proves abstract simulation lemmas; does **not** instantiate `ForwardSim` on concrete UPQ IR
  versus x86-64/Wasm32/Rust-0 target semantics.
* `CtLeakEvent` captures only `(pc, opTag)` (program-counter model) and does **not** model
  cache-line timing, microarchitectural speculation, or power side channels.
-/
namespace Gift.Refinement.AbstractForwardSimulation

/-- Evaluates a single branchless 64-bit ALU instruction and emits its PC/opcode event. -/
def stepCtInstr (pc : Nat) (rf : RegId → BitVec 64) (ins : CtInstr) :
    (RegId → BitVec 64) × CtLeakEvent :=
  let rf' := match ins with
    | .ctSelect dst c t f => rf.set dst (if rf c != 0#64 then rf t else rf f)
    | .ctXor dst a b      => rf.set dst (rf a ^^^ rf b)
    | .ctOr dst a b       => rf.set dst (rf a ||| rf b)
  (rf', .aluStep pc ins.opTag)
```

### Example 4: Type-System Specification — Formal Inference Rules and Complexity Citations (`spec/02`)

**Before:**
```markdown
### 2.1 Five-Dimensional Joint Principal Inference (Rank-1, Zero Proof Tax)
The compiler jointly infers five static metadata components in a single fixed-point pass:
$\Gamma \vdash e : (\tau, q, \varepsilon, \phi, \kappa)$.
For any unambiguous legal expression, the solver MUST converge to a unique principal type,
or emit `E-TYP-AMBIGUOUS`.
```

**After:**
```markdown
### 2.1 Five-Component Static Judgment & Core Typing Rules

Under context $\Gamma$ (mapping variables to $(\sigma, q)$) and path constraint
$\Phi \in \mathcal{I}_{\text{Oct}}$, the judgment
$\Gamma; \Phi \vdash e : (\tau, \varepsilon, \phi, \kappa)$ assigns a Rank-1 monotype $\tau$,
effect/error row $\varepsilon = (\rho_{\text{port}}, \rho_{\text{err}})$, octagonal
postcondition $\phi$, and negative-capability vector $\kappa \in \mathbb{B}^5$.

$$\frac{(x : (\forall \bar{\alpha}.\,\tau,\, q)) \in \Gamma \quad q \in \{1, \omega\} \quad \theta = [\bar{\alpha} \mapsto \bar{\tau'}]}
       {\Gamma; \Phi \vdash x : (\theta\tau,\; \emptyset,\; \Phi,\; \kappa(\theta\tau))} \;\text{(T-Var)}$$

$$\frac{\Gamma_1; \Phi \vdash e_1 : ((\tau_1 \xrightarrow{\varepsilon_f} \tau_2),\; \varepsilon_1,\; \Phi_1,\; \kappa_1) \quad
        \Gamma_2; \Phi_1 \vdash e_2 : (\tau_1,\; \varepsilon_2,\; \Phi_2,\; \kappa_2) \quad
        \Gamma = \Gamma_1 +_{\mathcal{Q}} \Gamma_2}
       {\Gamma; \Phi \vdash e_1\;e_2 : (\tau_2,\; \varepsilon_1 \cup \varepsilon_2 \cup \varepsilon_f,\; \Phi_2,\; \kappa(\tau_2))} \;\text{(T-App)}$$

- **Normative Requirement**: For any expression free of unresolved overloaded port calls, the
  solver **MUST** compute a principal type scheme minimal under $\sqsubseteq$, or emit
  `E-TYP-AMBIGUOUS`.
- **Complexity & Failure Mode**: Rank-1 `let`-polymorphism unification is DEXPTIME-complete
  in the worst case under deeply nested `let` bindings (Mairson, POPL 1990). Implementations
  **MUST** enforce a deterministic `type_ops` budget and fail closed with `E-TYP-BUDGET-EXCEEDED`.
```

### Example 5: Memory Specification — Labeled Transition System Replacing Dense Prose (`spec/03`)

**Before:**
```markdown
- Monotonic transition law and freeze blocking: only `(>0) -> (<0)` (only legal when
  `scoped_freeze_cnt == 0`) and `(>0) -> (==0)` are permitted; `(<0)` MUST NOT return to
  `(>0)`; `(==0)` is a permanent absorbing terminal state and cannot be entered directly from
  `(<0)` to prevent concurrent UAF races.
```

**After:**
```markdown
### 1.2 Perceus Header State Machine (LTS)

Let each heap object header state be $(r, f) \in \mathbb{Z} \times [0, 2^{16}-1]$, where
$r = \text{rc\_word}$ and $f = \text{scoped\_freeze\_cnt}$. Valid transitions are strictly:

$$\frac{r > 0 \quad f = 0}{(r, f) \xrightarrow{\text{escape\_atomic}} (-r, 0)} \;\text{(RC-Escape)} \qquad
  \frac{r > 0 \quad f = 0 \quad \text{PureFrozen}(T)}{(r, f) \xrightarrow{\text{freeze\_perm}} (0, 0)} \;\text{(RC-Freeze)}$$

$$\frac{r = 1 \quad f = 0}{(r, f) \xrightarrow{\text{reuse}} (1, 0)} \;\text{(RC-Reuse)} \qquad
  \frac{r < 0 \quad r > \text{RC\_SAT}}{(r, f) \xrightarrow{\text{dec\_atomic}} (r + 1, f)} \;\text{(RC-DecAtomic)}$$

- **Normative Prohibition**: Implementations **MUST NOT** emit any transition from $r < 0$ to
  $r \ge 0$ (except deallocation upon the unique atomic transition $r: -1 \to 0$ followed by an
  `Acquire` fence) and **MUST NOT** perform in-place reuse unless $r = 1 \land f = 0$.
```

### Example 6: Rust Public API & Emitted Code — Neutral Descriptive Identifiers (`crates/gift-codegen/src/rust0_emitter.rs`)

**Before (promotional naming):**
```rust
//! Ejectable Rust-0 emitter using promotional superlative identifiers.
pub const MAX_QUALITY_BPS: u32 = 10_000;
// Emitted header written into user-generated Rust output with promotional adjectives.
```

**After (neutral, falsifiable identifiers):**
```rust
//! Ejectable Rust 2024 (`Rust-0`) code emitter and 16-rule (`R01`-`R16`) conformance auditor.
//!
//! Implements `docs/architecture/RUST0_CODEGEN_STANDARD.md`:
//! - Emits `#![forbid(unsafe_code)]` Rust 2024 code with zero `#[allow(...)]` suppressions.
//! - Guarantees byte-exact determinism via `BTreeMap`/`BTreeSet` symbol ordering.
//! - Erases overflow checks only when `gift_verify::range_cert::VerifiedRange` proves bounds in `i128`.

/// Maximum static conformance score in basis points (`100.00%`).
pub const RUST0_AUDIT_MAX_BPS: u32 = 10_000;
/// Number of normative Rust-0 conformance rules (`R01`-`R16`).
pub const RUST0_AUDIT_RULE_COUNT: u32 = 16;

// Emitted header written into user-generated Rust output:
"#![no_std]\n#![forbid(unsafe_code)]\n//! Generated Zone A Rust-0 domain crate for `{mod_display}`.\n"
```

### Example 7: Wall 2 TCB Rustdoc — Adding `//!`, `///`, and `# Errors` (`crates/gift-tcb-core/src/gfc3.rs`)

**Before:**
```rust
use crate::i256::I256;
use crate::sha256::Sha256;

pub const GFC3_HEADER_LEN: usize = 48;

pub struct Gfc3Header { ... }

impl Gfc3Header {
    pub fn parse(input: &[u8]) -> Result<Self, Gfc3Error> { ... }
}
```

**After:**
```rust
//! `GFC3-v1 Raw` certificate parser and zero-dependency proof verifier (Wall 2 Tier 0 TCB).
//!
//! Implements the 48-byte little-endian container header, Section 1 topological Term DAG,
//! Section 2 explicit-length input clauses, and Section 3 8-opcode linear proof stream
//! specified in `spec/06_VERIFICATION_AND_WALL2_TCB.md` §3.1.
//!
//! # Security Invariants
//! - Fails closed on any unknown opcode, non-zero reserved flag bit, DAG cycle, or trailing byte.
//! - Enforces bounded step quota `16 * (48 + payload_len)` to prevent algorithmic-complexity DoS.

use crate::i256::I256;
use crate::sha256::Sha256;

/// Fixed byte length of a `GFC3-v1 Raw` container header.
pub const GFC3_HEADER_LEN: usize = 48;

/// Decoded 48-byte `GFC3-v1 Raw` container header.
pub struct Gfc3Header { ... }

impl Gfc3Header {
    /// Parses and validates a 48-byte `GFC3-v1 Raw` header from the prefix of `input`.
    ///
    /// # Errors
    /// Returns [`Gfc3Error::Truncated`] if `input.len() < GFC3_HEADER_LEN`,
    /// [`Gfc3Error::BadMagic`] if the 8-byte magic differs from `GFC3RAW\0`,
    /// [`Gfc3Error::UnsupportedVersion`] if `version != 1`,
    /// [`Gfc3Error::UnknownFlags`] if any bit outside [`GFC3_ALLOWED_FLAGS_MASK`] is set,
    /// or [`Gfc3Error::PayloadTooLarge`] if `payload_len > GFC3_MAX_PAYLOAD_LEN`.
    pub fn parse(input: &[u8]) -> Result<Self, Gfc3Error> { ... }
}
```

### Example 8: RFC 1574 Third-Person Verb & `# Errors` Contract (`crates/gift-ops-core/src/flight_recorder.rs`)

**Before:**
```rust
/// Decode and verify a single `GFTREC01` frame. Rejects truncated, corrupted, or trailing bytes fail-closed.
pub fn decode_frame(bytes: &[u8]) -> Result<FlightRecordFrame, FlightRecordError>
```

**After:**
```rust
/// Decodes and authenticates a single `GFTREC01` flight-recorder frame.
///
/// # Errors
/// Returns [`FlightRecordError::Truncated`] on short input,
/// [`FlightRecordError::BadMagic`] on magic or version mismatch,
/// [`FlightRecordError::ChecksumMismatch`] if frame digest verification fails, or
/// [`FlightRecordError::TrailingBytes`] if unread bytes remain after the frame payload.
pub fn decode_frame(bytes: &[u8]) -> Result<FlightRecordFrame, FlightRecordError>
```

## 6. Automated CI Integration

All rules in this guide and in `docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md` are enforced mechanically via `scripts/check_professionalism_and_hygiene.py`, `cargo clippy`, `cargo doc`, and `lake build`:

```makefile
# justfile
prof-check:
    python3 -B scripts/check_professionalism_and_hygiene.py --repo .
    cargo clippy --workspace --all-targets -- \
        -D warnings \
        -D clippy::missing_errors_doc \
        -D clippy::missing_panics_doc \
        -D clippy::missing_safety_doc \
        -D clippy::undocumented_unsafe_blocks
    RUSTDOCFLAGS="-D warnings -D rustdoc::broken_intra_doc_links" \
        cargo doc --workspace --no-deps
```
