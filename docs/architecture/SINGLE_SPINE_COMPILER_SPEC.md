# Gift v1.0 Single-Spine Compiler Specification (`SINGLE_SPINE_COMPILER_SPEC`)

- **Document ID**: `GIFT-SPEC-SPINE-Spine Baseline-2026`
- **Normative Standards**: ISO/IEC/IEEE 42010:2022, RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`)
- **Architecture Alignment**: Single-Spine Assembly, Phase B/C/D Convergence, Full-Feature Intersection, & Spine Baseline Zero-Remainder Closure (`crates/gift-v1-frontend`, `crates/gift-kernel-checker`, `crates/gift-vm`, `crates/gift-cli`)
- **Security & Determinism Baseline**: `#![forbid(unsafe_code)]`, zero `HashMap`/`HashSet` (`BTreeMap`/`BTreeSet` only), zero compile-time AI dependencies, zero `@` surface syntax (`E-SYN-NO-AT-ATTR`), zero `#[allow(...)]` warning suppressions in emitted code, zero `dyn` trait-object dispatch, live Wall 2 `GFC1` certification with zero `GfcRule::TrustHole`
- **Cross-References**:
  - [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md)
  - [`docs/architecture/ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)
  - [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)

---

## 1. Mandatory Non-Bypassable 6-Stage Single-Spine Pipeline

All Gift v1.0 compilation, static analysis, proof verification, VM execution, native Rust-0 emission, multi-target emission (`wasm32-wasip2` WIT / `#![no_std]` / polyglot SDKs), LSP diagnostics, and 24-diagram projection **MUST** execute through the single non-bypassable 6-stage pipeline orchestrated by `spine_driver` (and `spine_workspace_compiler` for multi-file workspaces). No CLI subcommand, backend emitter, or analysis tool **MAY** invoke a downstream stage directly or bypass an upstream invariant gate.

### 1.1 Pipeline Topology

```text
[.gift Source Text / Multi-File Workspace (gift.toml / dir)]
                         |
                         v
              +--------------------+
              |    spine_driver /  |  (Sole Non-Bypassable Orchestrators:
              |  spine_workspace_  |   giftc check | build | run | spine | fuzz
              |     compiler       |         workspace | audit | multitarget | dst)
              +---------+----------+
                        |
        [Stage 0-2]     v
              +--------------------+
              | spine_stage1_cst_  |  Lossless CST (error_recovering_cst + TriviaMap)
              | hir                |  -> Surface Desugarer (surface_desugarer)
              |                    |     (|>, |x|, A | B, when, .Variant, { ..base, f: v },
              |                    |      N-ary spec conserves f1 + f2 + ... + fk;,
              |                    |      top-level handle Effect, generic unit enums)
              |                    |  -> Multi-File Linker (cross_module_linker, Kahn DAG)
              |                    |  -> Resolved HIR (single_spine_hir / SemanticProjectIR)
              +---------+----------+
                        |
        [Stage 3]       v
              +--------------------+
              | spine_stage3_thir  |  Bidirectional HM (type_inference_engine)
              |                    |  -> Rémy Effect Rows (effect_row_solver)
              |                    |  -> Static Evidence Monomorphization Verifier
              |                    |     (spine_effect_evidence_verifier — zero `dyn`)
              |                    |  -> RFC-2451 Coherence (protocol_monomorphizer)
              |                    |  -> IFC/TINI & Zone C Gate (ifc_checker, zone_c_ffi_gate)
              +---------+----------+
                        |
        [Stage 4]       v
              +--------------------+
              | spine_stage4_mir   |  Maranget Decision Trees (pattern_decision_tree)
              |                    |  -> CFG Ownership & Liveness (cfg_dataflow_ownership)
              |                    |  -> Monomorphization (protocol_monomorphizer)
              |                    |  -> Whole-Program Reachability & Zero-#[allow] Hygiene
              |                    |     (spine_deadcode_hygiene_pass)
              |                    |  -> SSA MIR & Optimization (mir_ssa_optimizer)
              +---------+----------+
                        |
        [Stage 5]       v
              +--------------------+
              | spine_stage5_      |  WP VCGen & Counterexamples (vcgen_wall2_certifier)
              | verify             |  -> Live Wall 2 GFC1 Check (gift-kernel-checker)
              |                    |  -> 16 KiB Stack / Termination Bound (stack_bound)
              |                    |  -> Proof-Driven Erasure (spine_proof_erasure_bridge)
              |                    |  -> Seeded Design DST (spine_design_dst_verifier)
              +----+----------+----+
                   |          |
        [Stage 6A/M] v        v [Stage 6B]
     +-----------------+  +-----------------+
     | spine_stage6_   |  | spine_stage6_vm |
     | rust0 +         |  |                 |
     | spine_multi-    |  | (vm_full_       |
     | target_emitter  |  |  compiler ->    |
     | + 10,000 bps    |  |  gift-vm +      |
     |   Quality Audit |  |  EffectHandler  |
     |                 |  |  Table)         |
     +--------+--------+  +--------+--------+
              |                    |
              v                    v
       Live rustc --edition   gift-vm Bytecode
       2024 --crate-type lib  Exact wcf_upper Fuel
       -C opt-level=3         Checked i128 Traps
       -D warnings            VmVal::Str + Effects
       (Rust-0 + #![no_std])       |
              \                    /
               +========  ========+
                 Bit-Exact 3-Way
                Differential Parity
             (1,000-2,000+ Fuzz Oracle
              + 12-Dim Master Fuzzer
              + Workspace & Adversarial
                Self-Host Verification)
```

### 1.2 Stage Contracts, Inputs, Outputs & Fail-Closed Gates

| Stage | Module | Core Engines Wired | Output Artifact | Mandatory Fail-Closed Gate |
| :--- | :--- | :--- | :--- | :--- |
| **Orchestrator** | `spine_driver`, `spine_workspace_compiler` | Coordinates Stages 0–6 across single-file and multi-file workspaces, aggregates `UnifiedDiagnostic` vectors (including Stage 0 `parse_desugar_diagnostic` propagation), enforces stage ordering and `GFI1` early-cutoff caching (`spine_incremental_salsa_bridge`) | `SpineCheckReport` / `SpineBuildOutput` / `WorkspaceCompileOutput` / `SpineVmRun` | Aborts downstream lowering on any error diagnostic; zero silent recovery past Stage 3 |
| **Stage 0–2** | `surface_desugarer`, `spine_stage1_cst_hir` | `error_recovering_cst`, `surface_desugarer` (including N-ary `spec conserves`, top-level `handle Effect`, and generic unit-variant enums `type Outcome<T, E> = Ok \| Err;`), `cross_module_linker`, `single_spine_hir`, `source_map_traceability` | `LosslessCst` + `TriviaMap` + Desugared `ResolvedHir` (`SemanticProjectIR`) + `GFTSPAN1` | Rejects `@` tokens (`E-SYN-NO-AT-ATTR`), unbounded `while`/`loop` (`E-TOT-UNBOUNDED-LOOP`), malformed surface sugar, import cycles (`E-PKG-CYCLE`), visibility violations (`Private`/`PubPkg`/`Pub`), ambiguous imports, and unresolved symbols (`E-PKG-*`) |
| **Stage 3** | `spine_stage3_thir`, `spine_effect_evidence_verifier` | `type_inference_engine`, `effect_row_solver`, `spine_effect_evidence_verifier`, `protocol_monomorphizer`, `ifc_checker`, `zone_c_ffi_gate` | `TypedEffectThir` (fully resolved types, effect rows, statically monomorphized evidence parameters, protocol dictionaries, security labels) | Rejects unification/occurs-check failures (`E-TYP-*`), unhandled effects (`E-EFF-*`), dynamic `dyn` evidence leaks, orphan/incoherent impls & polymorphic recursion (`E-COH-*`), `High -> Low` IFC leaks, and Zone A/B -> FFI contamination |
| **Stage 4** | `spine_stage4_mir`, `spine_deadcode_hygiene_pass` | `pattern_decision_tree`, `cfg_dataflow_ownership`, `spine_deadcode_hygiene_pass`, `mir_ssa_optimizer`, `protocol_monomorphizer` | `SsaMir` (exhaustive switch tables, CFG-verified moves, reachability-pruned zero-`#[allow]` monomorphized functions, folded constants) | Rejects non-exhaustive `match` (with concrete missing witness) and unreachable arms (`E-PAT-*`), use-after-move, move-in-loop, partial moves (`E-OWN-*`), compile-time overflow, and division by zero |
| **Stage 5** | `spine_stage5_verify`, `spine_proof_erasure_bridge`, `spine_design_dst_verifier` | `vcgen_wall2_certifier`, `gift-kernel-checker`, `proof_erased_codegen`, `stack_bound`, `real_design_dst` | `VerifiedProofErasedMir` + live Wall 2 `GFC1` certificate + `ProofErasureReport` + `SpineDesignDstReport` | Rejects unproven `spec`/`must`/`forbid`/N-ary `conserves` obligations (with concrete counterexample, `E-VER-*`), any `GfcRule::TrustHole`, unbounded loops, or Zone A stack > 16 KiB / 32 frames |
| **Stage 6A / 6M** | `spine_stage6_rust0`, `rust_codegen_quality_auditor`, `spine_multitarget_emitter`, `spine_nostd_live_verifier` | `rust0_master_backend`, `perf_zero_alloc_codegen`, `idiomatic_rust_optimizer`, `wasm_no_std_targets`, `polyglot_sdk_bindgen` | `#![forbid(unsafe_code)]` Rust 2024 crate (`10,000 bps` audited), live-verified `#![no_std]` (`<= 16 KiB`), `wasm32-wasip2` WIT (`cap <= 5`), OpenAPI 3.1 / Protobuf v3 / TS / Python SDKs | Must compile cleanly under live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` (both Rust-0 and `#![no_std]`) with zero warnings, zero `#[allow]`, zero `dyn`, and `10,000 bps` quality score |
| **Stage 6B** | `spine_stage6_vm` | `vm_full_compiler`, `gift-vm`, `EffectHandlerTable` | Deterministic single-file or cross-module register bytecode + exact `wcf_upper` fuel bound + `VmVal::Str` + deterministic effect handler trace | Must execute deterministically under `gift-vm` with checked `i128` arithmetic traps and produce bit-exact results matching `spine_stage6_rust0` |

### 1.3 Non-Bypassability Rules

1. **No Back-Door Emission**: `spine_stage6_rust0`, `spine_multitarget_emitter`, and `spine_stage6_vm` **MUST** accept only a `VerifiedProofErasedMir` token produced by `spine_stage5_verify`. They **MUST NOT** accept raw source strings, untyped CSTs, or unverified HIR/AST nodes.
2. **Deterministic Ordering**: All internal symbol tables, dependency graphs, basic-block maps, and diagnostic lists across Stages 0–6 **MUST** use `BTreeMap`/`BTreeSet` so identical inputs yield byte-identical IR, proofs, diagnostics, and generated code.
3. **Traceability Continuity**: Every IR node from Stage 1 CST through Stage 6 emission **MUST** preserve its `GFTSPAN1` `SpanRecord` (`file_id`, `start_byte..end_byte`, `line`, `col`) so any verification failure or runtime trap maps back to the exact `.gift` source span.

### 1.4 Surface Ergonomics Desugaring Layer (`surface_desugarer.rs`)

Milestones 63–70 host `surface_desugarer.rs` at **Stage 0** inside `spine_driver` and `spine_stage1_cst_hir` so high-ergonomics Gift v1.0 syntax, N-ary conservation laws, top-level static effect handlers, and generic unit-variant enums normalize into canonical core forms before Stage 3 THIR checking, adding zero new keywords and zero Wall 2 TCB lines:

| Surface Construct | Desugaring Rule | Invariant Preserved |
| :--- | :--- | :--- |
| **`\|>` Pipes** | `lhs \|> f(args...)` -> `{ let __t = lhs; f(__t, args...) }` | Left-to-right single evaluation and `GFTSPAN1` attribution |
| **`\|x\|` Closures** | `\|x\| body` -> deterministic lifted closure capture struct + `apply` | Deterministic `BTreeSet` capture order; CFG ownership checks apply cleanly |
| **`A \| B` Or-Patterns** | Alternation arms expand into canonical decision-tree alternatives sharing body semantics | Scrutinee evaluated once; binding symmetry checked before `pattern_decision_tree` |
| **`when` Guards** | `Pat when cond => body` (including compound `when a && b` and `!expr`) -> guarded conditional branch with fallthrough to remaining decision subtree | Guarded arms never falsely satisfy Maranget exhaustiveness; Stage 5 Wall 2 extracts all conjunctive lower bounds |
| **`.Variant` Inference** | Shorthand `.Variant` resolved from bidirectional expected enum type into `Enum.Variant` | Ambiguous or context-free `.Variant` fails closed with `E-TYP-*` |
| **`{ ..base, field: val }` Record Spreads** | Expands into explicit full-field record construction copying unspecified fields from single-evaluated `__base` (excluding `->` return types and `0..n` range loops) | Single evaluation of `base`; unknown or duplicate fields fail closed with `E-TYP-*` |
| **`spec conserves f1 + f2 + ... + fk;`** | Normalizes N-ary (`k >= 2`) linear sum conservation clauses into canonical left-associated Stage 5 conservation obligations (see **§5.1**) | Zero new keywords; zero Wall 2 TCB expansion; concrete counterexample on any multi-party imbalance |
| **Top-Level `handle Effect { fn op(...) -> Ret { ... } }`** | Lowers top-level static effect handler declarations into deterministic handler functions and statically resolves `perform Effect.op(...)` call sites (while preserving external `EffectHandlerTable` execution for un-handled effects) | Zero `dyn` trait objects; deterministic static dispatch with bit-exact VM/Rust-0 parity |
| **Generic Unit-Variant Enums (`type Outcome<T, E> = Ok \| Err;`)** | Monomorphizes parameterized unit-variant enum declarations and references into deterministic concrete enum symbols prior to Stage 3 THIR | Zero-heap fixed-tag representation; full Maranget exhaustiveness preserved |

### 1.5 Gift v1.0 5-Layer Grammar Hierarchy & Full 16-Operator Precedence Table

Gift v1.0 enforces a clean, deterministic **5-layer grammar hierarchy** parsed by the Pratt parser in `crates/gift-v1-frontend/src/lib.rs` (after Stage 0 canonicalization in `surface_desugarer.rs`) with zero `@` surface attributes (`E-SYN-NO-AT-ATTR`) and zero unbounded loops (`E-TOT-UNBOUNDED-LOOP`).

#### Layer 1 — Top-Level Declarations (7 Primitives)

| # | Primitive | Canonical Syntax | Role & Spine Lowering |
| :-: | :--- | :--- | :--- |
| **1** | **`module` / `use`** | `module a.b;` / `use a.b;` | Module path declaration and deterministic Kahn-DAG workspace imports (`Pub` / `PubPkg` / `Private` visibility enforced at Stage 1–2) |
| **2** | **`type`** | `[pub] type Name = { f: T, ... };` / `type Pair<A, B> = { ... };` / `type Status = Open \| Closed;` / `type Outcome<T, E> = Ok \| Err;` | Value records (concrete or generic, zero-clone `Copy` lowering) and unit-variant enums (concrete or generic monomorphized at Stage 0) |
| **3** | **`fn`** | `[pub] fn name<T...>(p: Type, ...) -> Ret [with E1, E2] { ... }` | Pure or effect-annotated functions with bidirectional HM type inference, Rémy effect rows, and static monomorphization |
| **4** | **`effect`** | `effect Audit { fn log(code: Int) -> Int; }` | Algebraic effect interface declarations defining typed operations invoked via `perform Effect.op(...)` or `Effect.op(...)` |
| **5** | **`handle`** | `handle Audit { fn log(code: Int) -> Int { ... } }` | Top-level deterministic static effect handler declarations lowered by `surface_desugarer.rs` (un-handled effects remain dispatchable via `EffectHandlerTable` / `StaticEvidence`) |
| **6** | **`design`** | `[pub] design Vault { state { ... } spec must ...; spec forbid ...; spec conserves ...; on Ev(...) when guard { ... } }` | Formally verified state machines discharged live by Stage 5 Wall 2 `GFC1` and 5,000-step `SplitMix64` DST |
| **7** | **`spec`** | `spec conserves f1 + f2 + ... + fk;` (top-level or in-`design`), plus in-`design` `spec must <expr>;` and `spec forbid <expr>;` | Declarative safety, prohibition (`forbid e` -> `Must(!e)`), and N-ary conservation invariants verified by Wall 2 |

#### Layer 2 — Literals & Types

| Category | Grammar Forms | Semantics & Target Representation |
| :--- | :--- | :--- |
| **Literals** | `IntLit` (`0`, `42`), `DecimalLit` (`12.50d`), `DurationLit` (`500ms`, `10s`), `BoolLit` (`true`, `false`), `StrLit` (`"utf-8"`) | Checked `i128`, fixed-point `Decimal<S>` (zero IEEE-754 float), deterministic millisecond `Duration`, `bool`, and lossless UTF-8 `String` (`VmVal::Str` in VM) |
| **Primitive Types** | `Int`, `Bool`, `String`, `Decimal<S>`, `Duration` | Built-in value types with deterministic sizing and zero implicit narrowing |
| **Composite & Effect Types** | Record `Name` / `Pair<A, B>`, Enum `Status` / `Outcome<T, E>`, Effect Row `with E1, E2` / `<E>` | Value-semantic records/enums monomorphized prior to Stage 6; zero `dyn` trait objects |

#### Layer 3 — Statements (`Stmt`)

| Statement Form | Syntax | Static & Totality Rules |
| :--- | :--- | :--- |
| **Immutable Binding** | `let name[: Type] = expr;` | Single-assignment SSA binding tracked by Stage 4 CFG ownership |
| **Mutable Local Binding** | `var name[: Type] = expr;` | Local mutable slot; redundant `mut` qualifiers pruned by `spine_deadcode_hygiene_pass` |
| **Assignment** | `name = expr;` | Updates `var` locals or `design` `state` fields inside `on` transitions |
| **Bounded Loop** | `for i in start..end { ... }` | Statically bounded total iteration with exact `wcf_upper` fuel bound; `while` and `loop` are frozen keywords that fail closed with `E-TOT-UNBOUNDED-LOOP` |
| **Return** | `return expr;` | Explicit function return checked against declared `-> Ret` |
| **Expression Statement** | `expr;` | Evaluates side-effecting or pure expressions for sequencing |

#### Layer 4 — Expressions (`Expr`)

- **Atoms & Composites**: Literals (`IntLit`, `DecimalLit`, `DurationLit`, `BoolLit`, `StrLit`), variable references (`Var`), parenthesized expressions `(expr)`, block expressions `{ stmts...; tail }`, record literals `Name { f: v, ... }`, record spreads `{ ..base, f: v }`, and enum variants `Enum.Variant` / `.Variant`.
- **Operations & Calls**: Unary `-expr` / `!expr`, all 16 infix binary operators, postfix field access `expr.field`, function/generic calls `f(args...)` / `f<T>(args...)`, pipelines `lhs |> f(args...)`, inline closures `|x| body`, and effect invocations `perform Effect.op(args...)` / `Effect.op(args...)`.
- **Control Flow**: General conditional `if cond { then_expr } else { else_expr }` (supported across all 6 stages and DST) and exhaustive `match scrutinee { Pat1 | Pat2 when guard => body, ... }` (lowered via Maranget decision trees).

#### Layer 5 — Full 16-Operator Binary Precedence Table (with Prefix, Postfix & Pipeline Binding Powers)

Precedence is enforced by the Pratt parser in `crates/gift-v1-frontend/src/lib.rs` (`parse_expr_inner`, `parse_prefix_expr`, `infix_binding_power`). Higher binding power (`bp`) binds tighter:

| Precedence Level | Binding Power `(l_bp, r_bp)` | Associativity | Operators | AST / `BinOp` Variants | Type Signature & Semantics |
| :-: | :-: | :--- | :--- | :--- | :--- |
| **1 (Tightest)** | `50` (postfix) | Left | `.field`, `.Variant`, `.op(...)` | `FieldAccess`, `EnumVariant`, `Perform` | Record projection, enum variant, or `Effect.op(...)` invocation |
| **2** | `40` (prefix) | Right | `-`, `!` | `Expr::UnaryNeg`, `Expr::UnaryNot` | `-`: `Int -> Int` (checked neg); `!`: `Bool -> Bool` (logical NOT; flipped in Wall 2 guards) |
| **3** | `(30, 31)` | Left | `*`, `*?`, `/?`, `%?` | `BinOp::{Mul, CheckedMul, CheckedDiv, CheckedMod}` | `Int × Int -> Int`; `/?` and `%?` trap on zero/overflow unless erased by Wall 2 non-zero proof |
| **4** | `(20, 21)` | Left | `+`, `-`, `+?`, `-?` | `BinOp::{Add, Sub, CheckedAdd, CheckedSub}` | `Int × Int -> Int` (and `Decimal`/`Duration` where typed); checked variants trap on overflow unless proof-erased |
| **5** | `(10, 11)` | Left | `==`, `!=`, `<`, `<=`, `>`, `>=` | `BinOp::{Eq, Ne, Lt, Le, Gt, Ge}` | Ordered comparison (`Int`/`Decimal`/`Duration`) and equality (`Int`/`Bool`/`String`/`Enum` for `==`/`!=`) -> `Bool` |
| **6** | `(8, 9)` | Left | `&&` | `BinOp::And` | `Bool × Bool -> Bool` (short-circuiting logical AND; natively decomposed in Wall 2 `when a && b` guards) |
| **7** | `(6, 7)` | Left | `\|\|` | `BinOp::Or` | `Bool × Bool -> Bool` (short-circuiting logical OR) |
| **8 (Loosest)** | `5` (infix pipe) | Left | `\|>` | Desugared to `Expr::Call` | Pipeline `lhs \|> f(args...)` -> `f(lhs, args...)` with single left-to-right evaluation |

> **Operator Count Verification**: Levels 3–7 cover all **16 binary operators** in `pub enum BinOp` (`*`, `*?`, `/?`, `%?`, `+`, `-`, `+?`, `-?`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`), paired with prefix `-`/`!`, postfix `.`, and pipeline `|>`.

---

## 2. Zero-Catchall Total Lowering Invariant & Diagnostic Mutation Audit

Every lowering, type-checking, optimization, verification, and code-emission `match` across Stages 0–6 **MUST** satisfy the **Zero-Catchall Total Lowering** invariant.

### 2.1 Prohibition of Silent Wildcards

- Silent fallback arms (`_ => Ok(...)`, `_ => continue`, `_ => Default::default()`, or swallowing unsupported AST/HIR/THIR/MIR variants with dummy values) are **STRICTLY FORBIDDEN** in all spine modules.
- Every language construct **MUST** satisfy a strict dichotomy:
  1. **Total Certified Lowering**: The construct lowers cleanly through all 6 stages with preserved types, effects, ownership, and proof obligations; **OR**
  2. **Explicit Proof-Level Rejection**: The stage immediately emits a structured `UnifiedDiagnostic` and halts downstream code emission.

### 2.2 `UnifiedDiagnostic` Contract

Every rejected construct **MUST** emit a `UnifiedDiagnostic` conforming to the Gift v1.0 Diagnostic Constitution (`crates/gift-v1-frontend/src/diagnostics_constitution.rs`, `CATALOG_SIZE = 65`) with all five mandatory payload fields populated:

| Mandatory Field | Normative Requirement |
| :--- | :--- |
| **1. Exact Source Span** | Byte-accurate `GFTSPAN1` span (`file`, 1-based `line`, 1-based `col`) pointing to the exact offending token, expression, arm, or transition. |
| **2. Canonical Prefix Code** | Strictly one of the 65 canonical codes across all 8 prefixes (`E-SYN`, `E-TYP`, `E-EFF`, `E-OWN`, `E-VER`, `E-PKG`, `E-LIT`, `E-COL`). |
| **3. Derivation Chain** | Ordered, deterministic provenance trace explaining how the compiler derived the contradiction (e.g., unification constraint path, effect-row propagation chain, CFG move path, Maranget matrix specialization, or WP weakest-precondition step sequence). |
| **4. Concrete Witness / Counterexample** | For semantic, exhaustiveness, ownership, coherence, or verification failures, a minimal concrete witness or counterexample (e.g., Maranget missing pattern witness, conflicting CFG branch path, conflicting impl pair, or concrete state-variable assignment violating `spec conserves` / `must` / `forbid`). |
| **5. Actionable Fix-It** | Plain-language explanation (free of banned academic jargon: `monad`, `endofunctor`, `bi-abduction`, `homomorphism`, `existential`) paired with a concrete `fix_hint` or mechanical edit suggestion. |

### 2.3 8-Prefix 65-Code Proof-Level Diagnostic Mutation Audit (`diagnostic_mutation_suite.rs`)

Milestones 63–64 lock `diagnostic_mutation_suite.rs` to continuously verify both **24+ adversarial `.gift` mutations** across all 8 prefixes and **65/65 full Diagnostic Constitution catalog integrity** (`verify_all_65_diagnostic_codes_proof_grade`), including zero banned-jargon leaks and valid SARIF 2.1.0 projection. Full per-mutation details are governed by [`docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](../governance/REQUIREMENTS_TRACEABILITY_MATRIX.md) (`GIFT-REQ-VER-03`) and [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md).

---

## 3. Grammar-Guided `.gift` Source Text Combinatorial Fuzzer & Batched Live `rustc` Differential Oracle

To enforce end-to-end compiler soundness beyond hand-written unit tests, `combinatorial_fuzzer.rs` provides a deterministic, grammar-guided `.gift` source text generator and **3-Way Differential Oracle** scaled from 500 cases to **1,000 + 200 ergonomic cases** (Phase D Convergence) and **2,000+ cases** (Deep Hardening) with batched live `rustc` execution (`run_live_rustc_differential_batch`).

### 3.1 Grammar-Guided Generation Scope

- **Deterministic Seeded Synthesis**: Uses a deterministic PRNG (`SplitMix64`, zero OS entropy) to synthesize syntactically and semantically diverse `.gift` programs across all core and ergonomic `FuzzCaseKind` buckets.
- **Dual Corpus Strategy**:
  - **Valid Program Corpus**: Checked arithmetic, bounded loops, nested records/enums, ergonomic pipelines (`|>`, `|x|`, `A | B`, `when`, `.Variant`, `{ ..base, f: v }`), and `design` vaults — well-typed, effect-contained, exhaustive, ownership-safe, invariant-preserving `.gift` programs.
  - **Adversarial / Mutant Corpus**: `@` attribute injections, type mismatches, non-exhaustive `match` arms, pure-to-impure effect leaks, unknown record/spread fields, and malformed syntax — verifying fail-closed canonical `E-*` rejection and zero-panic resilience.

### 3.2 Batched Live `rustc` Differential Oracle (`run_live_rustc_differential_batch`)

`run_live_rustc_differential_batch` aggregates valid Rust-0 outputs emitted by `spine_stage6_rust0` into namespace-isolated submodules inside a single `#![forbid(unsafe_code)]` Rust 2024 harness crate, compiles it live via `rustc --edition 2024 -C opt-level=3 -D warnings`, executes the resulting native binary, and verifies bit-exact output equality against both `spine_stage6_vm` (`gift-vm`) and the analytical reference oracle.

### 3.3 Mandatory 3-Way Oracle Contract

Every fuzzed `.gift` program executed through `combinatorial_fuzzer.rs` **MUST** satisfy all four oracle invariants:

| Oracle Axis | Invariant | Failure Condition (Hard CI Blocker) |
| :--- | :--- | :--- |
| **1. Zero-Panic Resilience** | Running `spine_driver` on any generated or mutated `.gift` text **MUST NOT** panic, abort, overflow the compiler stack, or hang. | Any Rust `panic!`, `unwrap()` crash, or unbounded recursion inside Stages 0–6. |
| **2. Proof-Level Rejection (Invalid Corpus)** | Every invalid `.gift` program **MUST** be rejected before Stage 6 emission with at least one `UnifiedDiagnostic` carrying a canonical `E-*` code, non-empty span, derivation chain, witness/counterexample (when applicable), and fix-it. | Silent acceptance of an invalid program, silent `_ =>` drop, empty diagnostic code, or missing span. |
| **3. Native Rust-0 Zero-Warning Compilation (Valid Corpus)** | Every valid `.gift` program accepted by Stage 5 **MUST** emit Rust-0 code via `spine_stage6_rust0` that compiles with exit code `0` under live `rustc --edition 2024 -C opt-level=3 -D warnings` (verified via `run_live_rustc_differential_batch`). | Any `rustc` compile error, borrow-checker rejection, dead-code/unused warning, `#[allow]` suppression, or `#![forbid(unsafe_code)]` violation. |
| **4. Bit-Exact VM vs Native Rust Parity (Valid Corpus)** | Executing the compiled native Rust-0 binary (`spine_stage6_rust0`) and executing the `gift-vm` bytecode (`spine_stage6_vm`) on identical inputs **MUST** produce bit-exact outputs (`i128` result or matching checked trap outcome). | Any divergence between native Rust-0 execution and `gift-vm` execution (differential miscompilation). |

### 3.4 Minimal Counterexample Shrinking

When any of the four oracle invariants fails on seed `S`, `combinatorial_fuzzer.rs` **MUST** report the exact reproducing seed, the offending `.gift` source text, and the divergent oracle outputs (diagnostic vs `rustc` stderr vs `gift-vm` vs native binary stdout) so the failure can be frozen permanently as a regression test.

---

## 4. Unified Default CLI Routing & Legacy Dual-Track Retirement Checklist

Milestones 62–70 progressively converged all CLI entry points onto the 6-stage single spine (`spine_driver` and `spine_workspace_compiler`), with Milestone 70 Tail 2 closing the last top-level Stage-0 bypass in `cmd_check`, `cmd_build`, and `cmd_run`. All 25 `giftc` subcommands are documented in [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md).

### 4.1 Unified Single-Spine CLI Routing Matrix

| CLI Command | Single-Spine Pipeline Route | Primary Backend / Verifier |
| :--- | :--- | :--- |
| `giftc check <file.gift> [--json\|--deep\|--sarif]` | Stage 0 `desugar_surface_gift` + `spine_driver::spine_check_source` (Stages 0–5) | `UnifiedDiagnostic` / SARIF 2.1.0 |
| `giftc build <file.gift> [--out <dir>\|--workspace <gift.toml>]` | Stage 0 `desugar_surface_gift` + `spine_driver::spine_build_source` (Stages 0–6A) | `#![forbid(unsafe_code)]` Rust 2024 crate |
| `giftc run <file.gift> [--fuel <N>]` | Stage 0 `desugar_surface_gift` + `spine_driver::spine_run_source` (Stages 0–6B) | `gift-vm` deterministic bytecode |
| `giftc spine <check\|build\|run> <file.gift>` | Explicit `spine_driver` JSON driver (Stages 0–6) | `SpineCheckReport` / `SpineBuildOutput` / `SpineVmRun` |
| `giftc fuzz [--cases <N>] [--seed <S>]` | `combinatorial_fuzzer::run_combinatorial_oracle` | 1,000–2,000+ `.gift`-text 3-way oracle |
| `giftc workspace <check\|build\|run> <dir_or_files...> [--entry main] [--out <dir>]` | `spine_workspace_compiler` (Kahn DAG, Stages 0–6A/6B) | Multi-file Rust-0 crate & cross-module `gift-vm` |
| `giftc audit <file.gift> [--strict]` | `rust_codegen_quality_auditor` + `spine_proof_erasure_bridge` | `10,000 bps` 8-point quality gate & erasure ratio |
| `giftc multitarget <file.gift> [--out <dir>]` | `spine_multitarget_emitter` (Stages 0–6M) | `wasm32-wasip2` WIT + `#![no_std]` (`<= 16 KiB`) + OpenAPI 3.1/Protobuf v3/TS/Python |
| `giftc dst <file.gift> [--seeds 100] [--steps 50]` | `spine_design_dst_verifier` (Stage 5 Wall 2 + `real_design_dst`) | Wall 2 static proof + 5,000-step `SplitMix64` DST |
| `giftc hygiene <dir_or_files...> [--entry main] [--out <dir>]` | `spine_deadcode_hygiene_pass` (Stages 0–6A) | Whole-program reachability pruning & zero-`#[allow]` Rust 2024 crate |
| `giftc self-host` | `spine_self_host_suite` (Zero-I/O Stages 0–6B) | Flagship `examples/blueprints/` end-to-end self-verification |
| `giftc perf [--iterations <N>]` | `spine_live_perf_verifier` (Stage 6A live `rustc -O3 -D warnings`) | 1,000,000-step zero-alloc `step_in_place` throughput & conservation gate |
| `giftc nostd-check <file_or_dir...>` | `spine_nostd_live_verifier` (Stages 0–6M live `rustc`) | Live `rustc --crate-type lib -O3 -D warnings` Rust-0 & `#![no_std]` (`<= 16 KiB`) gate |
| `giftc cross-crate [<file.gift> \| --batch <N>] [--entry main]` | `spine_cross_crate_kernel_bridge` (Stages 0–6 + Wall 2 + `gift-vm` + `rustc`) | 3-engine cross-crate proof & bit-exact execution equivalence verifier |

### 4.2 Legacy-to-Spine Migration & Retirement Matrix

| Legacy Module / Path | Legacy Role | Single-Spine Replacement | Retirement Status / Gate |
| :--- | :--- | :--- | :--- |
| `gift-cli` default `check` / `build` / `run` legacy dispatch | Invoked standalone `check_program`, `lower_to_rust0`, `lower_main_to_vm` directly | Unified default routing through Stage 0 `desugar_surface_gift` + `spine_driver` alongside `spine`, `fuzz`, `workspace`, `audit`, `multitarget`, `dst` | [x] Routed default and Phase D/D+ commands through 6-stage single spine; Stage-0 bypass eliminated in Spine Baseline (`crates/gift-cli/tests/integration/`) |
| Surface sugar helpers (`loops_and_pipelines.rs`, `closures_hof_lowering.rs` ad-hoc hooks) | Scattered per-feature surface rewrites | `surface_desugarer.rs` inside Stage 0–2 | [x] Consolidated `|>`, `|x|`, `A | B`, `when`, `.Variant`, `{ ..base, f: v }`, N-ary `spec conserves`, top-level `handle`, and generic unit enums (M63–Spine Baseline) |
| `module_resolver.rs` | Early single-pass module resolver | `cross_module_linker` + `spine_workspace_compiler` | [x] Superseded by Stage 1–2 Kahn DAG workspace linker (M63–M64) |
| `unifier_mgu.rs` | Standalone MGU unifier stub | `type_inference_engine` inside `spine_stage3_thir` | [x] Superseded by Stage 3 `type_inference_engine` (M63) |
| `effect_handler_lowering.rs` | Early standalone effect handler lowering | `effect_row_solver` + `spine_effect_evidence_verifier` + Stage 0 top-level `handle` | [x] Superseded by Stage 0/3 static monomorphized evidence passing (M63–Spine Baseline) |
| `coherence_orphan.rs` & `generics_mono.rs` | Split coherence & generic monomorphization stubs | `protocol_monomorphizer` across Stages 3–4 | [x] Consolidated into Stage 3–4 `protocol_monomorphizer` (M63) |
| `maranget_matrix.rs` | Standalone pattern matrix prototype | `pattern_decision_tree` inside `spine_stage4_mir` | [x] Consolidated into Stage 4 `pattern_decision_tree` (M63) |
| `borrow_nll.rs` | Early lexical borrow checker stub | `cfg_dataflow_ownership` inside `spine_stage4_mir` | [x] Consolidated into Stage 4 `cfg_dataflow_ownership` (M63) |
| `design_sm_lowering.rs` direct-to-Rust path | Bypassed MIR/VCGen directly to Rust strings | `spine_stage5_verify` (`vcgen_wall2_certifier` -> `spine_proof_erasure_bridge`) -> `spine_stage6_rust0` | [x] Routed `design` verification & proof erasure through Stage 5 Wall 2 gate (M63–M64) |
| `lib.rs` `lower_to_rust0` & `lower_main_to_vm` | Legacy duplicated Rust-0 and VM emitters | `spine_stage6_rust0` (`rust0_master_backend`) & `spine_stage6_vm` (`vm_full_compiler`) | [x] Default `giftc build` & `giftc run` routed through Stage 6A/6B (M63–Spine Baseline) |
| `lib.rs` ad-hoc legacy helper exports & `ast_graph_extract.rs` fallback | Historical compatibility exports | `single_spine_hir` (`SemanticProjectIR`) + `spine_deadcode_hygiene_pass` | [ ] Final deprecation sweep scheduled after downstream crate cleanup |

---

## 5. Phase D & D+ Deep Hardening Architecture (Deep Hardening)

Building on the Phase D Convergence Lock (consolidated in [`docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md) and [`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)), **Deep Hardening** eliminates the final subtle soundness, hygiene, target-compilation, and adversarial-fuzzing gaps across the single spine without adding any new language keywords or expanding the Wall 2 TCB.

### 5.1 N-ary Conservation Law Desugaring (`surface_desugarer.rs`)

Production financial, clearing, and multi-party escrow `design` state machines routinely conserve value across three or more ledger buckets (e.g., `buyer`, `escrow`, `seller`, `fee`, `tax_pool`). Deep Hardening generalizes `spec conserves` from 2-field sums (`a + b`) to arbitrary **N-ary linear sums** (`k >= 2`):

```gift
spec conserves f1 + f2 + ... + fk;
```

- **Stage 0 Canonical Normalization (`surface_desugarer.rs`)**:
  1. Parses arbitrary `+`-separated state-field chains `f_1 + f_2 + ... + f_k` (`k >= 2`) inside `design` blocks while validating that every `f_i` resolves to a declared numeric `state` field of the enclosing `design` (unknown fields fail closed with `E-VER-UNKNOWN-STATE-FIELD` and exact `GFTSPAN1` span).
  2. Desugars the N-ary clause into a deterministic left-associated canonical conservation sum `(((f_1 + f_2) + ...) + f_k)` and attaches the exact field-set signature `BTreeSet<FieldId>` to the `DesignDecl` metadata without adding any new keywords or Wall 2 kernel rules.
- **Stage 5 Wall 2 VCGen & Counterexample Linkage**:
  - For every transition `on Event(args...) when guard { body }`, `vcgen_wall2_certifier` emits the weakest-precondition obligation:
    $$\text{guard}(s, \text{args}) \implies \sum_{i=1}^{k} f_i(s') = \sum_{i=1}^{k} f_i(s)$$
  - Discharged obligations compile into `GFC1 v2` linear-arithmetic proof steps checked live by `gift-kernel-checker` (zero `GfcRule::TrustHole`).
  - Any unbalanced multi-party transition (e.g., crediting `seller` and `fee` without debiting `escrow` by `payout + fee`) fails closed with `E-VER-CONSERVATION-VIOLATED`, reporting the exact delta imbalance and concrete state counterexample.
  - `spine_design_dst_verifier.rs` evaluates the exact same N-ary sum `Σ f_i` after every simulated `SplitMix64` transition to enforce 100% static-dynamic conservation parity.

### 5.2 Whole-Program Reachability & Zero-`#[allow]` Hygiene Pass (`spine_deadcode_hygiene_pass.rs`)

Generated Rust-0 code **MUST** compile under `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` purely on the strength of clean code generation—**never** by papering over dead code or unused bindings with `#[allow(dead_code)]`, `#[allow(unused_variables)]`, `#[allow(unused_mut)]`, or `#[allow(warnings)]`.

- **Deterministic Whole-Program Reachability Analysis**:
  1. Constructs the complete call graph, type-reference graph, and `design` transition graph over Stage 4 `SsaMir` using `BTreeMap`/`BTreeSet`.
  2. Roots reachability at all public exports (`pub fn`, `pub type`, `pub design`, and entry `main`), then computes the exact transitive closure of reachable functions, structs, enum variants, and helper bindings.
  3. Prunes unreachable private helpers, unreferenced local bindings, and redundant `mut` qualifiers before Stage 6A Rust-0 emission.
- **Hard Hygiene Gate**:
  - Asserts zero occurrences of `#[allow(` in emitted `src/lib.rs` and `no_std_core.rs` artifacts.
  - Guarantees that single-file and multi-module workspace artifacts pass `-D warnings` with zero compiler warnings and zero suppression attributes, reinforcing Point 8 of `rust_codegen_quality_auditor.rs` (`10,000 bps`).

### 5.3 Static Monomorphized Effect-Row Evidence Passing (`spine_effect_evidence_verifier.rs`)

Gift v1.0 models side effects via Rémy effect rows (`effect_row_solver.rs`), but runtime execution in Zone A and `#![no_std]` targets forbids heap-allocated closures and trait-object vtables. `spine_effect_evidence_verifier.rs` enforces **100% static monomorphized evidence passing** across Stages 3–6A:

- **Static Evidence Lowering Invariant**:
  - Every polymorphic effect row `<E>` is specialized at call sites during Stage 4 monomorphization into concrete zero-sized or stack-allocated handler evidence structs passed by value or `&mut` reference.
  - Effect dispatch resolves statically at compile time so LLVM (`-C opt-level=3`, `lto = "fat"`) can inline handler bodies across module boundaries with zero indirect jumps.
- **Hard Zero-`dyn` Verification Gate**:
  - Scans both Stage 4 monomorphized MIR and Stage 6A/6M emitted Rust code to reject any occurrence of `dyn `, `&dyn `, `Box<dyn `, `Arc<dyn `, or `Rc<dyn ` (`E-EFF-DYNAMIC-DISPATCH-FORBIDDEN`).
  - Directly certifies `zero_dyn_dispatch == true` in `RustQualityAuditReport` and guarantees compatibility with `#![no_std]` targets lacking a global allocator.

### 5.4 Live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` Verification for Rust-0 & `#![no_std]` (`spine_nostd_live_verifier.rs`)

String-based static checks alone cannot catch subtle Rust 2024 borrow-checker, lifetime-elision, or `#![no_std]` prelude errors (such as accidental `std::` or `String`/`Vec` references in embedded output). `spine_nostd_live_verifier.rs` executes the **live host `rustc` compiler** as a mandatory verification gate on both native Rust-0 and embedded `#![no_std]` artifacts:

| Verification Leg | Exact `rustc` Invocation | Mandatory Enforced Properties |
| :--- | :--- | :--- |
| **Leg A — Native Rust-0 Library** | `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` | `#![forbid(unsafe_code)]`, zero `#[allow(...)]`, zero `dyn`, zero warnings, `10,000 bps` quality audit pass |
| **Leg B — Embedded `#![no_std]` Core** | `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` (with `#![no_std]` crate attribute and zero `extern crate alloc`) | `#![no_std]` + `#![forbid(unsafe_code)]`, zero `std::` / `alloc::` imports, `PTR=4` static stack proof `max_stack_bytes_ptr4 <= 16_384` (16 KiB), `EMBEDDED_OUTBOX_CAPACITY = 16`, zero warnings |

Any non-zero `rustc` exit status or stderr warning immediately fails the verification gate and surfaces the exact emitted Rust snippet and `GFTSPAN1` mapping for root-cause fixing.

### 5.5 Multi-File Workspace Combinatorial Fuzzer & 500-Case Adversarial Lexer/Parser Mutation Fuzzer

Deep Hardening expands fuzzing coverage beyond single-file valid/invalid programs to two high-risk compiler boundaries:

1. **Multi-File Workspace Combinatorial Fuzzer (`spine_workspace_fuzzer.rs`)**:
   - Uses deterministic `SplitMix64` seeding to synthesize multi-file `.gift` workspaces (3–5 modules per workspace) exercising linear chains, diamond DAGs (`A -> B, C -> D`), cross-module record/enum/function imports, and `Pub` / `PubPkg` / `Private` visibility boundaries.
   - Injects adversarial workspace mutants: import cycles (`A -> B -> A` -> `E-PKG-CYCLE`), cross-module `Private` accesses (`E-PKG-PRIVATE-ITEM`), missing modules (`E-PKG-UNKNOWN-MODULE`), and duplicate imports (`E-PKG-DUPLICATE-IMPORT`).
   - Enforces the full 3-way oracle on valid workspaces: `compile_workspace_spine` + `run_workspace_on_vm` + live `rustc --edition 2024 -C opt-level=3 -D warnings` execution MUST match bit-for-bit with `0` panics and `0` failures.
2. **500-Case Adversarial Lexer/Parser Mutation Fuzzer (`adversarial_lexer_parser_fuzzer.rs`)**:
   - Deterministically generates **500 hostile byte/character/token inputs** targeting `error_recovering_cst`, `surface_desugarer`, and `spine_stage1_cst_hir`:
     - Truncated multi-byte UTF-8 boundaries, NUL/control characters, and zero-length inputs.
     - Unterminated string literals, block/line comments, and deeply nested delimiters (`((((...))))`, `{{{{...}}}}`) testing recursion-depth bounds.
     - Hostile `@` attribute placements (`@unsafe`, `@extern`, `@derive`), malformed `design`/`on`/`spec conserves` clauses, and random byte/token splices of valid `.gift` programs.
   - **Hard Invariant**: `500/500` cases **MUST** terminate deterministically with `0` panics, `0` stack overflows, `0` infinite loops, and structured `UnifiedDiagnostic` output on every malformed input.

### 5.6 Flagship Self-Host Verification Suite (`spine_self_host_suite.rs`) & Phase D / Deep Hardening Verification Matrices

`spine_self_host_suite.rs` exercises representative end-to-end flagship `.gift` systems—multi-party N-ary conservation escrow `design` machines, multi-module finance/settlement workspaces, ergonomic pipe/closure/or-pattern/spread pipelines, and `#![no_std]` embedded state controllers—simultaneously across all 6 stages, quality auditing, proof erasure, multi-target emission, live `rustc` (`Rust-0` + `#![no_std]`), 5,000-step DST, Salsa `GFI1` early cutoff, and binary wire bundles (`GFTSPAN1`/`GFI1`/`GFC1`).

#### Phase D Convergence Verification Matrix

| Verification Axis | Target Module / Engine | Quantitative Acceptance Gate |
| :--- | :--- | :--- |
| **Combinatorial + Ergonomic Fuzzer** | `combinatorial_fuzzer.rs` | `1,000` combinatorial + `200` ergonomic cases; `0` panics, `0` failures |
| **Live `rustc` Differential Batch** | `run_live_rustc_differential_batch` | `50/50` live `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` bit-exact |
| **65-Code Diagnostic Constitution** | `diagnostic_mutation_suite.rs` | `65/65` canonical codes across `8/8` prefixes; `0` banned-jargon violations; valid SARIF 2.1.0 |
| **Multi-File Workspace Parity** | `spine_workspace_compiler.rs` | 3-module workspace (`finance.types`/`pricing`/`app`) live `rustc -O3 -D warnings` == `gift-vm` (`1810`) |
| **Rust 2024 Codegen Quality & Erasure** | `rust_codegen_quality_auditor.rs`, `spine_proof_erasure_bridge.rs` | `quality_score_bps == 10_000` (`8/8` PASS); `erased_sites > 0`; zero `TrustHole` |
| **Multi-Target & Wire Bundle** | `spine_multitarget_emitter.rs`, `spine_wire_bundle_emitter.rs` | `wasm32-wasip2` WIT (`zero_wasi_default_deny: true`), `#![no_std]` `<= 16 KiB`, OpenAPI 3.1/Protobuf v3/TS/Python, `GFTSPAN1`/`GFI1`/`GFC1` roundtrip |
| **Design DST & Salsa Incremental** | `spine_design_dst_verifier.rs`, `spine_incremental_salsa_bridge.rs` | `100` seeds × `50` steps = `5,000` transitions (`100%` invariants held); `GFI1` body-only early cutoff bit-exact |

#### Deep Hardening Verification Matrix

| Verification Axis | Target Module / Engine | Quantitative Acceptance Gate |
| :--- | :--- | :--- |
| **N-ary Conservation Desugaring & Proof** | `surface_desugarer.rs` + `vcgen_wall2_certifier.rs` + `spine_design_dst_verifier.rs` | `k >= 3` multi-party `spec conserves f1 + f2 + ... + fk;` passes Wall 2 `GFC1` + 5,000-step DST; unbalanced mutant fails closed with `E-VER-CONSERVATION-VIOLATED` counterexample |
| **Whole-Program Reachability & Zero-`#[allow]` Hygiene** | `spine_deadcode_hygiene_pass.rs` | `0` `#[allow(...)]` attributes in emitted Rust-0 and `#![no_std]` code; dead helpers pruned cleanly; `0` `-D warnings` diagnostics |
| **Static Monomorphized Effect Evidence** | `spine_effect_evidence_verifier.rs` | `0` `dyn` trait objects across Stage 4 MIR and Stage 6A/6M output (`zero_dyn_dispatch == true`) |
| **Live Dual `rustc` (`Rust-0` + `#![no_std]`)** | `spine_nostd_live_verifier.rs` | Both `#![forbid(unsafe_code)]` Rust-0 and `#![no_std]` (`PTR=4 <= 16 KiB`, zero `std`/`alloc`) compile cleanly under live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` |
| **Multi-File Workspace Fuzzer & 500-Case Adversarial Lexer/Parser Fuzzer** | `spine_workspace_fuzzer.rs`, `adversarial_lexer_parser_fuzzer.rs` | Multi-file DAG workspaces pass 3-way oracle (`0` panics, `0` parity mismatches); `500/500` adversarial lexer/parser mutations terminate cleanly with `0` panics |
| **Flagship Self-Host Suite & 20-Subcommand CLI Parity** | `spine_self_host_suite.rs`, `crates/gift-cli` | All flagship `.gift` workloads pass end-to-end single-spine verification, `10,000 bps` audit, and 20-subcommand `giftc` CLI contract (`spine`, `fuzz`, `workspace`, `audit`, `multitarget`, `dst`) |
| **Zero-Drift Documentation Sync** | `CLI_REFERENCE.md`, `SINGLE_SPINE_COMPILER_SPEC.md`, `docs/spec/` | All `giftc` subcommands and Phase D/D+ hardening invariants synchronized with zero architectural drift |

---

## 6. Full-Feature Intersection & Reproducible Verification Architecture

**Full-Feature Intersection**, extended through the **Spine Baseline** integration suite (`crates/gift-cli/tests/integration/`), closes the final verification frontier between isolated per-feature test suites and real-world production programs where **every language, workspace, formatter, LSP, diagnostic, wire tamper-detection, and reproducible-build invariant collides simultaneously**. All verification engines execute strictly through the non-bypassable 6-stage single spine with `#![forbid(unsafe_code)]`, `BTreeMap`/`BTreeSet` determinism, zero floating-point arithmetic, and zero `GfcRule::TrustHole`.

### 6.1 Cross-Module Generic Function & Generic Record Propagation (`spine_workspace_compiler.rs` + `spine_workspace_fuzzer.rs`)

Earlier phases monomorphized generic functions (`fn f<T>(...)`) and generic records (`type Pair<A, B> = { first: A, second: B }`) within single-module compilation units. Full-Feature Intersection extends Stage 0–4 generic resolution seamlessly across multi-file Kahn-topologically ordered workspaces:

- **Cross-Module Generic Interface Export (`spine_workspace_compiler.rs`)**:
  1. Upstream modules export `pub fn` generic templates and `pub type` parameterized record templates through the topological workspace linker while strictly enforcing 3-level visibility (`Private < PubPkg < Pub`; unauthorized private generic instantiation fails closed with `E-PKG-PRIVATE-ITEM`).
  2. Downstream modules instantiate imported generic functions and generic records—including nested compositions such as `wrap<Pair<Int, Bool>>(make_pair<Int, Bool>(...))`—via bottom-up fixed-point monomorphization into deterministic, `-D non_snake_case`-safe concrete symbols (`_mono_`) prior to Stage 3 THIR and Stage 4 MIR lowering.
  3. Cross-module monomorphized records preserve zero-clone `Copy` value semantics and exact `GFTSPAN1` origin attribution back to both definition and instantiation sites.
- **Stateful Multi-Module Generic Workspace Fuzzer (`spine_workspace_fuzzer.rs`)**:
  - Synthesizes deterministic `SplitMix64` multi-file DAG workspaces combining exported generic functions, exported generic records, cross-module `design` state machines, and adversarial visibility/cycle mutants.
  - Enforces full 3-way equivalence across every valid workspace: `compile_workspace_spine` + `run_workspace_on_vm` (`gift-vm`) + live `rustc --edition 2024 -C opt-level=3 -D warnings` native execution **MUST** agree bit-for-bit with `0` panics and `0` warnings.

### 6.2 12-Dimension "Everything-At-Once" Master Combinatorial Fuzzer (`spine_everything_master_fuzzer.rs`)

Testing language features one axis at a time can miss interaction bugs at desugaring, monomorphization, ownership, and codegen boundaries. `spine_everything_master_fuzzer.rs` generates deterministic `SplitMix64` programs that **simultaneously combine all 12 Gift v1.0 feature dimensions inside every unified test case** (expanded from 10 dimensions to 12 orthogonal dimensions in the Spine Baseline integration suite):

| # | Intersected Feature Dimension | Interaction Surface Exercised |
| :-: | :--- | :--- |
| 1 | **N-ary Conservation `design`** | `spec must` / `spec forbid` / `spec conserves f1 + f2 + ... + fk;` verified live by Wall 2 `GFC1` (`gift-kernel-checker`) |
| 2 | **Nested Generic Functions** | Bottom-up fixed-point instantiation (`outer<T>(inner<U>(...))`) across expressions |
| 3 | **Generic Records & Generic Unit Enums** | Parameterized value records (`Pair<A, B>`, `Envelope<T>`) and generic unit-variant enums (`Outcome<T, E>`) with zero-clone `Copy` lowering |
| 4 | **Pipes (`\|>`)** | Chained left-to-right single-evaluation desugaring into generic & arithmetic callees |
| 5 | **Or-Patterns (`A \| B`)** | Multi-alternative Maranget decision-tree lowering with binding symmetry & exhaustiveness |
| 6 | **Record Spreads (`{ ..base, f: v }`)** | Single-evaluated base copying over concrete and monomorphized generic records |
| 7 | **`Decimal` / `Duration`** | Fixed-point financial arithmetic (`Decimal<2>`) and deterministic temporal units (`Duration`) |
| 8 | **Bounded Loops** | Statically bounded `for i in 0..n` iteration with exact `wcf_upper` fuel & termination bounds |
| 9 | **`std.*` Module Imports** | Frozen `std.*` prelude/library imports under deterministic `BTreeMap` resolution |
| 10 | **Checked Div/Mod & Boolean Logic (`/?`, `%?`, `&&`, `\|\|`, `!`)** | Full 16-operator arithmetic/logic precedence, compound `when a && b` guards, and Wall 2 non-zero proof erasure |
| 11 | **UTF-8 `String` Equality (`VmVal::Str`)** | Lossless UTF-8 `String` equality (`==`/`!=`) across Stage 6A Rust-0 and Stage 6B `gift-vm` |
| 12 | **3-Engine Spine Closure** | Stage 5 Wall 2 `GFC1` + Stage 6A live `rustc -O3 -D warnings` + Stage 6B `gift-vm` bit-exact parity |

- **Hard Acceptance Gate**: Every unified case **MUST** complete with `0` panics, `0` silent catchall drops, `0` live `rustc -D warnings` diagnostics, and `100%` bit-exact parity between Stage 6A Rust-0 and Stage 6B `gift-vm`.

### 6.3 Canonical Formatter Idempotence & Semantic Zero-Drift Oracle (`spine_fmt_idempotence_fuzzer.rs`)

A canonical formatter (`giftc fmt`) **MUST** never alter program meaning or oscillate on repeated invocations. `spine_fmt_idempotence_fuzzer.rs` executes **300+ deterministic `SplitMix64` cases** (covering `//` and `///` `TriviaMap` comments, pipes, closures, or-patterns, record spreads, generics, `design` blocks with `spec must`/`spec forbid`/`spec conserves`, compound `when a && b` guards, `/?`, `%?`, `&&`, `||`, `!`, and `String` equality) against two hard mathematical invariants:

1. **Byte-Exact Syntactic Idempotence**:
   $$\text{fmt}(\text{fmt}(x)) \equiv \text{fmt}(x)$$
   Every formatted output **MUST** be a strict fixed point on the second pass with zero comment loss and zero whitespace oscillation.
2. **Semantic Zero-Drift Equivalence**:
   - Compiling original source $x$ and canonically formatted source $\text{fmt}(x)$ through the 6-stage single spine **MUST** yield **byte-identical Stage 6A Rust-0** output (`rust0(x) == rust0(fmt(x))`).
   - Executing both through **Stage 6B `gift-vm`** **MUST** yield identical `VmVal` results and identical fuel consumption (`vm(x) == vm(fmt(x))`).

### 6.4 LSP & `GFTSPAN1` Source-Map Span Bounds Oracle (`spine_lsp_trace_fuzzer.rs`)

IDE responsiveness and audit traceability depend on airtight byte- and line/column-span accounting across both valid and malformed `.gift` buffers. `spine_lsp_trace_fuzzer.rs` drives **250 deterministic `SplitMix64` cases** through `giftc lsp` (`textDocument/didOpen`, `textDocument/didChange`, `textDocument/hover`, `textDocument/definition`, `textDocument/formatting`, `textDocument/publishDiagnostics`) and the `GFTSPAN1` binary wire encoder/decoder:

- **Strict Byte & UTF-8 Boundary Invariant**: Every `GFTSPAN1` `SpanRecord` (`start_byte..end_byte`) **MUST** satisfy `start_byte <= end_byte <= src.len()` with both endpoints landing on valid UTF-8 character boundaries (`src.is_char_boundary(...)`), and every 0-based LSP `Range` (`start.{line, character}` .. `end.{line, character}`) **MUST** lie within the document's line table.
- **Bidirectional Traceability & Zero-Panic Editing**: Partial, truncated, and mid-keystroke incremental edits **MUST** produce `0` panics, deterministic `BTreeMap`-ordered diagnostics, and lossless `GFTSPAN1` roundtrip decoding linked to Stage 5 `GFC1` obligations.

### 6.5 MARCO Minimal Unsatisfiable Core (MUS) & Fix-It Self-Healing Convergence Verifier (`spine_diagnostic_mus_minimizer_verifier.rs`)

Proof-grade diagnostics are actionable only when they pinpoint the **minimal root cause** and their mechanical fix-its genuinely repair the program. `spine_diagnostic_mus_minimizer_verifier.rs` enforces two closed-loop diagnostic guarantees:

1. **MARCO Minimal Unsatisfiable Core (MUS) Minimization**:
   - On multi-constraint and multi-obligation failures (conflicting type/effect constraints, redundant `spec` contradictions, or compound workspace errors), invokes MARCO MUS subset minimization to isolate an irreducible minimal unsatisfiable subset—removing any single constraint from the reported core renders the remaining subset satisfiable—eliminating cascading secondary noise.
2. **8/8 Prefix Fix-It Self-Healing Convergence**:
   - Mutates valid `.gift` programs to trigger canonical errors across all **8/8 diagnostic prefixes** (`E-SYN`, `E-TYP`, `E-EFF`, `E-OWN`, `E-VER`, `E-PKG`, `E-LIT`, `E-COL`).
   - Mechanically applies the structured `fix_hint` / edit emitted inside each `UnifiedDiagnostic`, re-runs the full 6-stage single spine, and verifies **100% convergence back to clean, zero-warning Stage 6A Rust-0** (`rustc --edition 2024 -C opt-level=3 -D warnings`, `0` diagnostics).

### 6.6 SHA-256 Permutation-Invariant Reproducible Build & Wire Tamper-Detection Verifier (`spine_repro_determinism_verifier.rs`)

Supply-chain attestation (`giftc repro`) requires that build outputs depend **solely** on logical workspace contents—never on filesystem directory traversal order, argument ordering, or host environment ordering—and that binary wire contracts reject any byte-level tampering. `spine_repro_determinism_verifier.rs` runs **180 multi-file workspace permutation builds** under a fixed `SOURCE_DATE_EPOCH` plus **150+ wire tamper-detection mutations** (Spine Baseline Tail 6):

- **Adversarial Input Permutations**: Across multi-module `.gift` workspaces (linear chains, diamond DAGs, and generic-sharing workspaces), deterministically permutes file arrival order, module list order, and invocation schedules using `SplitMix64`.
- **Zero SHA-256 Drift Invariant**: Computes SHA-256 digests across all emitted artifacts—Stage 6A Rust-0 (`src/lib.rs`, `src/main.rs`, `Cargo.toml`), `GFTSPAN1`/`GFI1`/`GFC1` binary wire bundles, Stage 6B `gift-vm` bytecode images, and `ReproBuildAttestation` JSON—and asserts **180/180 bit-exact identical SHA-256 hashes** (`zero_sha256_drift == true`).
- **100% Wire Contract Tamper Detection**: Runs **150+ byte-level corruption mutations** across `GFTSPAN1`/`GFI1`/`GFC1` wire bundles and asserts **100% tamper detection (`false_accepts == 0`)**.

### 6.7 Full-Feature Intersection & Reproducible Verification Matrix

| Gate Check Axis | Target Module / CLI Entry | Quantitative Acceptance Gate |
| :--- | :--- | :--- |
| **Cross-Module Generic Fn & Record Propagation** | `spine_workspace_compiler.rs` + `spine_workspace_fuzzer.rs` | Exported `pub fn<T>` & `pub type Record<A, B>` propagate across Kahn DAG workspaces; 3-way parity (`gift-vm` == live `rustc -O3 -D warnings`); `0` panics |
| **12-Dimension "Everything-At-Once" Fuzzer** | `spine_everything_master_fuzzer.rs` | Unified 12-axis cases (incl. `spec must`/`forbid`/`conserves`, `when a && b`, `/?`, `%?`, `&&`, `\|\|`, `!`, `String` eq) pass Wall 2 `GFC1` + Stage 6A Rust-0 + Stage 6B `gift-vm` bit-exact; `0` panics, `0` failures |
| **Formatter Idempotence & Semantic Zero-Drift** | `spine_fmt_idempotence_fuzzer.rs` | `300+` cases (incl. `spec` clauses & full 16-op set) satisfy `fmt(fmt(x)) == fmt(x)`, byte-identical Stage 6A Rust-0, and bit-exact Stage 6B `gift-vm` parity |
| **LSP & `GFTSPAN1` Span Bounds Oracle** | `spine_lsp_trace_fuzzer.rs` | `250/250` LSP & `GFTSPAN1` cases stay strictly within UTF-8/byte/line bounds; `0` panics on malformed edits |
| **MARCO MUS & 8/8 Prefix Fix-It Self-Healing** | `spine_diagnostic_mus_minimizer_verifier.rs` | Minimal unsatisfiable core verified; `8/8` error prefixes mechanically self-heal to clean zero-warning Rust-0 |
| **SHA-256 Repro Builds & Wire Tamper Fuzzing** | `spine_repro_determinism_verifier.rs` | `180/180` multi-file workspace permutation builds yield `0` SHA-256 drift; `150+` byte-level `GFTSPAN1`/`GFI1`/`GFC1` corruption mutations achieve `false_accepts == 0` |
| **3-Engine Cross-Crate CLI Closure & Production Blueprints** | `giftc cross-crate`, `spine_self_host_suite.rs`, `examples/blueprints/` | `gift-v1-frontend` × `gift-kernel-checker` × `gift-vm` (incl. `EffectHandlerTable` 3-trace Flagship 03) × live `rustc -O3 -D warnings` `100%` bit-exact; 3 production blueprints verified |

---

## 7. Retirement & Release Verification Criteria

A legacy track may be marked retired (`[x]`) in **§4.2** and in [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md), and a release baseline locked, **ONLY** when:

1. Zero `gift-cli` production call sites invoke any legacy bypass path directly.
2. All workspace tests (`gift-v1-frontend`, `gift-kernel-checker`, `gift-vm`, `gift-cli`, `diagnostic_mutation_suite.rs`, `spine_self_host_suite.rs`, and the consolidated CLI integration suite `crates/gift-cli/tests/integration/main.rs`) pass through the single spine with `0` errors and `0` warnings.
3. All combinatorial, differential, formatter, LSP, MUS, tamper-detection, and reproducibility suites (`combinatorial_fuzzer.rs`, `spine_workspace_fuzzer.rs`, `adversarial_lexer_parser_fuzzer.rs`, `spine_everything_master_fuzzer.rs` [12 dimensions], `spine_fmt_idempotence_fuzzer.rs` [300+ cases], `spine_lsp_trace_fuzzer.rs` [250 cases], `spine_diagnostic_mus_minimizer_verifier.rs` [8/8 prefixes], `spine_repro_determinism_verifier.rs` [180 permutations + 150+ wire tamper mutations], and `giftc cross-crate`) pass with `0` panics, proof-level rejection on invalid inputs, clean live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` compilation for both Rust-0 and `#![no_std]`, zero SHA-256 drift, zero wire false-accepts, and bit-exact 3-engine parity.
4. [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md), [`docs/adr/`](../adr/README.md) (`docs/adr/*`), [`docs/architecture/ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md), [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md), [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md), `docs/spec/*`, `proofs/lean4/*`, and [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) remain synchronized with zero architectural drift via `giftc docs-sync` and `python3 scripts/check_ssot.py`.

---

## 8. Single-Language Convergence & `[INTERNAL COMPATIBILITY IR]` Boundary (`ADR-054`)

- **Sole User-Facing Surface**: All user-facing workflows target Gift's **3-primitive / 14+3+2-keyword / single `{ ... }` block / `<= 44` LL(1) / 14-level Pratt** language specified normatively in [`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md), [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md), and machine-checked in [`proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`](../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean).
- **Legacy Core-IR Demotion**: Legacy 7-construct / 30-keyword syntax (`fn`/`design`/`spec`/`let`/`var`/`+?`) documented in §1.5 above is strictly an **`[INTERNAL COMPATIBILITY IR]`** used during the unified frontend transition and MUST NOT be exposed as a second user language.
- **Explicit v1.1 Long-Horizon Boundaries (`[Tier-B]`)**: (1) Recursive Payload ADTs (`BoundedArena` in Zone A / `AutoBox` in Zone B); (2) Capturing closures & dynamic local `handle ... with`; (3) Async `PersistedCps<S>` runtime (`ALG-16`); (4) External Z3/cvc5 SMT worker pool; (5) Zone B/C real network/WAL/OTLP/PubGrub host adapters (`ALG-19..26`).
