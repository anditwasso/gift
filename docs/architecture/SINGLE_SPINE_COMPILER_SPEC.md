# Gift v1.0 Single-Spine Compiler Specification (`SINGLE_SPINE_COMPILER_SPEC`)

- **Document ID**: `GIFT-SPEC-SPINE-2026`
- **Information Architecture Role**: Layer 2 Engineering Implementation Blueprint (`docs/architecture/`) under the Orthogonal 4-Layer Information Architecture — owns Rust crate boundaries, single-spine compiler dataflow, and build/verification gates.
- **Normative Standards**: ISO/IEC/IEEE 42010:2022, RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`)
- **Active Compiler Crates**: `crates/gift-v1-frontend`, `crates/gift-kernel-checker`, `crates/gift-vm`, `crates/gift-cli` (full 11-crate workspace topology in [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) and [`Cargo.toml`](../../Cargo.toml))
- **Security & Determinism Baseline**: `#![forbid(unsafe_code)]`, zero `HashMap`/`HashSet` (`BTreeMap`/`BTreeSet` only), zero compile-time AI dependencies, zero `@` surface syntax (`E-SYN-NO-AT-ATTR`), zero `#[allow(...)]` warning suppressions in emitted code, zero `dyn` trait-object dispatch, live Wall 2 `GFC1` certification with zero `GfcRule::TrustHole`
- **SSOT Cross-References**:
  - **Constitution, Frozen Numbers & P-1 Zero-Overload 22-Keyword Knee (`ADR-072`)**: [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)
  - **16-Cell Proof Matrix (`G-01`..`G-20`), 30 Theories (`T-01`..`T-30`) & Token Economics**: [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)
  - **Live SSOT Metrics Snapshot**: [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)
  - **Surface Lexer, Syntax & Wall 2 Specs**: [`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md) · [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md) · [`docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md) · [`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
  - **Companion Engineering & Governance Docs**: [`docs/architecture/ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) · [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) · [`docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](../governance/REQUIREMENTS_TRACEABILITY_MATRIX.md) · [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md)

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
              |                    |      N-ary conservation clauses, static handlers,
              |                    |      generic unit enums)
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
             (Combinatorial + 12-Dim
              Master Fuzzer + Workspace
              & Adversarial Verification)
```

### 1.2 Stage Contracts, Crate Boundaries & Fail-Closed Gates

| Stage | Rust Crate & Modules | Core Engines Wired | Output Artifact | Mandatory Fail-Closed Gate |
| :--- | :--- | :--- | :--- | :--- |
| **Orchestrator** | `gift-v1-frontend`: `spine_driver`, `spine_workspace_compiler` | Coordinates Stages 0–6 across single-file and multi-file workspaces, aggregates `UnifiedDiagnostic` vectors (including Stage 0 `parse_desugar_diagnostic` propagation), enforces stage ordering and `GFI1` early-cutoff caching (`spine_incremental_salsa_bridge`) | `SpineCheckReport` / `SpineBuildOutput` / `WorkspaceCompileOutput` / `SpineVmRun` | Aborts downstream lowering on any error diagnostic; zero silent recovery past Stage 3 |
| **Stage 0–2** | `gift-v1-frontend`: `surface_desugarer`, `spine_stage1_cst_hir` | `error_recovering_cst`, `surface_desugarer` (pipes, closures, or-patterns, `when` guards, `.Variant`, record updates, N-ary conservation clauses, static effect handlers, generic unit-variant enums), `cross_module_linker`, `single_spine_hir`, `source_map_traceability` | `LosslessCst` + `TriviaMap` + Desugared `ResolvedHir` (`SemanticProjectIR`) + `GFTSPAN1` | Rejects `@` tokens (`E-SYN-NO-AT-ATTR`), unbounded loops (`E-TOT-UNBOUNDED-LOOP`), malformed surface sugar, import cycles (`E-PKG-CYCLE`), visibility violations (`Private`/`PubPkg`/`Pub`), ambiguous imports, and unresolved symbols (`E-PKG-*`) |
| **Stage 3** | `gift-v1-frontend`: `spine_stage3_thir`, `spine_effect_evidence_verifier` | `type_inference_engine`, `effect_row_solver`, `spine_effect_evidence_verifier`, `protocol_monomorphizer`, `ifc_checker`, `zone_c_ffi_gate` | `TypedEffectThir` (resolved types, effect rows, statically monomorphized evidence parameters, protocol dictionaries, security labels) | Rejects unification/occurs-check failures (`E-TYP-*`), unhandled effects (`E-EFF-*`), dynamic `dyn` evidence leaks, orphan/incoherent impls & polymorphic recursion (`E-COH-*`), `High -> Low` IFC leaks, and Zone A/B -> FFI contamination |
| **Stage 4** | `gift-v1-frontend`: `spine_stage4_mir`, `spine_deadcode_hygiene_pass` | `pattern_decision_tree`, `cfg_dataflow_ownership`, `spine_deadcode_hygiene_pass`, `mir_ssa_optimizer`, `protocol_monomorphizer` | `SsaMir` (exhaustive switch tables, CFG-verified moves, reachability-pruned zero-`#[allow]` monomorphized functions, folded constants) | Rejects non-exhaustive `match` (with concrete missing witness) and unreachable arms (`E-PAT-*`), use-after-move, move-in-loop, partial moves (`E-OWN-*`), compile-time overflow, and division by zero |
| **Stage 5** | `gift-v1-frontend`: `spine_stage5_verify`, `spine_proof_erasure_bridge`, `spine_design_dst_verifier` + `gift-kernel-checker` | `vcgen_wall2_certifier`, `gift-kernel-checker`, `proof_erased_codegen`, `stack_bound`, `real_design_dst` | `VerifiedProofErasedMir` + live Wall 2 `GFC1` certificate + `ProofErasureReport` + `SpineDesignDstReport` | Rejects unproven invariant/conservation obligations (with concrete counterexample, `E-VER-*`), any `GfcRule::TrustHole`, unbounded loops, or Zone A stack > 16 KiB / 32 frames |
| **Stage 6A / 6M** | `gift-v1-frontend`: `spine_stage6_rust0`, `rust_codegen_quality_auditor`, `spine_multitarget_emitter`, `spine_nostd_live_verifier` | `rust0_master_backend`, `perf_zero_alloc_codegen`, `idiomatic_rust_optimizer`, `wasm_no_std_targets`, `polyglot_sdk_bindgen` | `#![forbid(unsafe_code)]` Rust 2024 crate (`10,000 bps` audited), live-verified `#![no_std]` (`<= 16 KiB`), `wasm32-wasip2` WIT (`cap <= 5`), OpenAPI 3.1 / Protobuf v3 / TS / Python SDKs | Must compile cleanly under live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` (both Rust-0 and `#![no_std]`) with zero warnings, zero `#[allow]`, zero `dyn`, and `10,000 bps` quality score |
| **Stage 6B** | `gift-v1-frontend`: `spine_stage6_vm` + `gift-vm` | `vm_full_compiler`, `gift-vm`, `EffectHandlerTable` | Deterministic single-file or cross-module register bytecode + exact `wcf_upper` fuel bound + `VmVal::Str` + deterministic effect handler trace | Must execute deterministically under `gift-vm` with checked `i128` arithmetic traps and produce bit-exact results matching `spine_stage6_rust0` |

### 1.3 Non-Bypassability Rules

1. **No Back-Door Emission**: `spine_stage6_rust0`, `spine_multitarget_emitter`, and `spine_stage6_vm` **MUST** accept only a `VerifiedProofErasedMir` token produced by `spine_stage5_verify`. They **MUST NOT** accept raw source strings, untyped CSTs, or unverified HIR/AST nodes.
2. **Deterministic Ordering**: All internal symbol tables, dependency graphs, basic-block maps, and diagnostic lists across Stages 0–6 **MUST** use `BTreeMap`/`BTreeSet` so identical inputs yield byte-identical IR, proofs, diagnostics, and generated code.
3. **Traceability Continuity**: Every IR node from Stage 1 CST through Stage 6 emission **MUST** preserve its `GFTSPAN1` `SpanRecord` (`file_id`, `start_byte..end_byte`, `line`, `col`) so any verification failure or runtime trap maps back to the exact `.gift` source span.

### 1.4 Surface Ergonomics Desugaring Layer (`surface_desugarer.rs`)

`surface_desugarer.rs` runs at **Stage 0** inside `spine_driver` and `spine_stage1_cst_hir` to normalize surface sugar, N-ary conservation laws, static effect handlers, and generic unit-variant enums into canonical core IR before Stage 3 THIR checking, adding zero Wall 2 TCB lines:

| Surface Construct | Desugaring Rule | Invariant Preserved |
| :--- | :--- | :--- |
| **`\|>` Pipes** | `lhs \|> f(args...)` -> `{ __t = lhs; f(__t, args...) }` | Left-to-right single evaluation and `GFTSPAN1` attribution |
| **Closures** | Inline closure -> deterministic lifted capture struct + `apply` | Deterministic `BTreeSet` capture order; CFG ownership checks apply cleanly |
| **`A \| B` Or-Patterns** | Alternation arms expand into canonical decision-tree alternatives sharing body semantics | Scrutinee evaluated once; binding symmetry checked before `pattern_decision_tree` |
| **`when` Guards** | `Pat when cond => body` (including compound `when a && b` and `!expr`) -> guarded conditional branch with fallthrough to remaining decision subtree | Guarded arms never falsely satisfy Maranget exhaustiveness; Stage 5 Wall 2 extracts all conjunctive lower bounds |
| **`.Variant` Inference** | Shorthand `.Variant` resolved from bidirectional expected enum type into `Enum.Variant` | Ambiguous or context-free `.Variant` fails closed with `E-TYP-*` |
| **Record Updates** | Expands into explicit full-field record construction copying unspecified fields from single-evaluated `__base` | Single evaluation of `base`; unknown or duplicate fields fail closed with `E-TYP-*` |
| **N-ary Conservation Clauses** | Normalizes N-ary (`k >= 2`) linear sum conservation clauses into canonical left-associated Stage 5 conservation obligations (see **§5.1**) | Zero Wall 2 TCB expansion; concrete counterexample on any multi-party imbalance |
| **Static Effect Handlers** | Lowers static effect handler declarations into deterministic handler functions and statically resolves effect call sites (preserving external `EffectHandlerTable` execution for un-handled effects) | Zero `dyn` trait objects; deterministic static dispatch with bit-exact VM/Rust-0 parity |
| **Generic Unit-Variant Enums** | Monomorphizes parameterized unit-variant enum declarations and references into deterministic concrete enum symbols prior to Stage 3 THIR | Zero-heap fixed-tag representation; full Maranget exhaustiveness preserved |

### 1.5 Surface Syntax, Keyword Budget & Grammar SSOT Delegation

Under the Orthogonal 4-Layer Information Architecture, this engineering blueprint **MUST NOT** duplicate keyword tables, grammar production listings, operator precedence tables, proof matrices, or token-economics tables owned by `docs/spec/`:

- **P-1 Zero-Overload 22-Keyword Knee (`ADR-072`)**: All user-facing surface syntax, keyword partitions, single `{ ... }` block delimiting, strict `LValue` transitions (`<-`/`+=`/`-=`), and zero `@`/`;`/`/*` lexical rules are normatively owned by [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md), [`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md), [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md), and [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), with machine-checked LL(1) zero-conflict verification in [`proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`](../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean).
- **16-Cell Proof Matrix, 30 Theories & Token Economics**: Owned exclusively by [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md).
- **Live Quantitative Counts & Verification Snapshots**: Owned exclusively by [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md).
- **Internal Compatibility IR Boundary**: Any legacy 7-construct internal parser forms still parsed inside `crates/gift-v1-frontend/src/lib.rs` operate strictly as an `[INTERNAL COMPATIBILITY IR]` during lowering and **MUST NOT** be exposed as a second user language (see **§8**).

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
| **3. Derivation Chain** | Ordered, deterministic provenance trace explaining how the compiler derived the contradiction (unification constraint path, effect-row propagation chain, CFG move path, Maranget matrix specialization, or WP weakest-precondition step sequence). |
| **4. Concrete Witness / Counterexample** | For semantic, exhaustiveness, ownership, coherence, or verification failures, a minimal concrete witness or counterexample (Maranget missing pattern witness, conflicting CFG branch path, conflicting impl pair, or concrete state-variable assignment violating an invariant or conservation law). |
| **5. Actionable Fix-It** | Plain-language explanation (free of banned academic jargon) paired with a concrete `fix_hint` or mechanical edit suggestion. |

### 2.3 8-Prefix 65-Code Proof-Level Diagnostic Mutation Audit (`diagnostic_mutation_suite.rs`)

`diagnostic_mutation_suite.rs` continuously verifies adversarial `.gift` mutations across all 8 prefixes and full 65/65 Diagnostic Constitution catalog integrity (`verify_all_65_diagnostic_codes_proof_grade`), including zero banned-jargon leaks and valid SARIF 2.1.0 projection. Traceability is governed by [`docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](../governance/REQUIREMENTS_TRACEABILITY_MATRIX.md) (`GIFT-REQ-VER-03`) and [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md).

---

## 3. Grammar-Guided `.gift` Source Text Combinatorial Fuzzer & Batched Live `rustc` Differential Oracle

To enforce end-to-end compiler soundness beyond hand-written unit tests, `combinatorial_fuzzer.rs` provides a deterministic, grammar-guided `.gift` source text generator and **3-Way Differential Oracle** with batched live `rustc` execution (`run_live_rustc_differential_batch`).

### 3.1 Grammar-Guided Generation Scope

- **Deterministic Seeded Synthesis**: Uses a deterministic PRNG (`SplitMix64`, zero OS entropy) to synthesize syntactically and semantically diverse `.gift` programs across all core and ergonomic `FuzzCaseKind` buckets.
- **Dual Corpus Strategy**:
  - **Valid Program Corpus**: Checked arithmetic, bounded loops, nested records/enums, ergonomic pipelines, and stateful invariant machines — well-typed, effect-contained, exhaustive, ownership-safe, invariant-preserving `.gift` programs.
  - **Adversarial / Mutant Corpus**: `@` attribute injections, type mismatches, non-exhaustive `match` arms, pure-to-impure effect leaks, unknown record/update fields, and malformed syntax — verifying fail-closed canonical `E-*` rejection and zero-panic resilience.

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

## 4. Unified Default CLI Routing & Legacy Retirement Checklist

All `giftc` entry points converge onto the 6-stage single spine (`spine_driver` and `spine_workspace_compiler`) with zero Stage-0 bypasses in `cmd_check`, `cmd_build`, and `cmd_run`. The complete subcommand specification is maintained in [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md).

### 4.1 Unified Single-Spine CLI Routing Matrix

| CLI Command | Single-Spine Pipeline Route | Primary Backend / Verifier |
| :--- | :--- | :--- |
| `giftc check <file.gift> [--json\|--deep\|--sarif]` | Stage 0 `desugar_surface_gift` + `spine_driver::spine_check_source` (Stages 0–5) | `UnifiedDiagnostic` / SARIF 2.1.0 |
| `giftc build <file.gift> [--out <dir>\|--workspace <gift.toml>]` | Stage 0 `desugar_surface_gift` + `spine_driver::spine_build_source` (Stages 0–6A) | `#![forbid(unsafe_code)]` Rust 2024 crate |
| `giftc run <file.gift> [--fuel <N>]` | Stage 0 `desugar_surface_gift` + `spine_driver::spine_run_source` (Stages 0–6B) | `gift-vm` deterministic bytecode |
| `giftc spine <check\|build\|run> <file.gift>` | Explicit `spine_driver` JSON driver (Stages 0–6) | `SpineCheckReport` / `SpineBuildOutput` / `SpineVmRun` |
| `giftc fuzz [--cases <N>] [--seed <S>]` | `combinatorial_fuzzer::run_combinatorial_oracle` | Grammar-guided `.gift`-text 3-way oracle |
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
| `gift-cli` default `check` / `build` / `run` legacy dispatch | Invoked standalone `check_program`, `lower_to_rust0`, `lower_main_to_vm` directly | Unified default routing through Stage 0 `desugar_surface_gift` + `spine_driver` | `[x]` Routed default and verification commands through 6-stage single spine (`crates/gift-cli/tests/integration/main.rs`) |
| Surface sugar helpers (`loops_and_pipelines.rs`, `closures_hof_lowering.rs` ad-hoc hooks) | Scattered per-feature surface rewrites | `surface_desugarer.rs` inside Stage 0–2 | `[x]` Consolidated into Stage 0 desugarer |
| `module_resolver.rs` | Early single-pass module resolver | `cross_module_linker` + `spine_workspace_compiler` | `[x]` Superseded by Stage 1–2 Kahn DAG workspace linker |
| `unifier_mgu.rs` | Standalone MGU unifier stub | `type_inference_engine` inside `spine_stage3_thir` | `[x]` Superseded by Stage 3 `type_inference_engine` |
| `effect_handler_lowering.rs` | Early standalone effect handler lowering | `effect_row_solver` + `spine_effect_evidence_verifier` + Stage 0 static handlers | `[x]` Superseded by Stage 0/3 static monomorphized evidence passing |
| `coherence_orphan.rs` & `generics_mono.rs` | Split coherence & generic monomorphization stubs | `protocol_monomorphizer` across Stages 3–4 | `[x]` Consolidated into Stage 3–4 `protocol_monomorphizer` |
| `maranget_matrix.rs` | Standalone pattern matrix prototype | `pattern_decision_tree` inside `spine_stage4_mir` | `[x]` Consolidated into Stage 4 `pattern_decision_tree` |
| `borrow_nll.rs` | Early lexical borrow checker stub | `cfg_dataflow_ownership` inside `spine_stage4_mir` | `[x]` Consolidated into Stage 4 `cfg_dataflow_ownership` |
| `design_sm_lowering.rs` direct-to-Rust path | Bypassed MIR/VCGen directly to Rust strings | `spine_stage5_verify` (`vcgen_wall2_certifier` -> `spine_proof_erasure_bridge`) -> `spine_stage6_rust0` | `[x]` Routed state-machine verification & proof erasure through Stage 5 Wall 2 gate |
| `lib.rs` `lower_to_rust0` & `lower_main_to_vm` | Legacy duplicated Rust-0 and VM emitters | `spine_stage6_rust0` (`rust0_master_backend`) & `spine_stage6_vm` (`vm_full_compiler`) | `[x]` Default `giftc build` & `giftc run` routed through Stage 6A/6B |
| `lib.rs` ad-hoc compatibility exports & `ast_graph_extract.rs` fallback | Historical compatibility exports | `single_spine_hir` (`SemanticProjectIR`) + `spine_deadcode_hygiene_pass` | `[ ]` Final deprecation sweep scheduled after downstream crate cleanup |

---

## 5. Compiler Hardening Passes & Dual-Target Build Gates

Building on [`docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md) and [`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md), the single spine enforces five mandatory hardening passes without expanding the Wall 2 TCB.

### 5.1 N-ary Conservation Law Desugaring (`surface_desugarer.rs`)

Production financial, clearing, and multi-party escrow state machines routinely conserve value across three or more ledger buckets (`f_1 + f_2 + ... + f_k`, `k >= 2`):

- **Stage 0 Canonical Normalization (`surface_desugarer.rs`)**:
  1. Validates that every `f_i` resolves to a declared numeric state field of the enclosing stateful entity (unknown fields fail closed with `E-VER-UNKNOWN-STATE-FIELD` and exact `GFTSPAN1` span).
  2. Desugars the N-ary clause into a deterministic left-associated canonical conservation sum `(((f_1 + f_2) + ...) + f_k)` and attaches the exact field-set signature `BTreeSet<FieldId>` without adding Wall 2 kernel rules.
- **Stage 5 Wall 2 VCGen & Counterexample Linkage**:
  - For every transition with guard `guard(s, args)`, `vcgen_wall2_certifier` emits the weakest-precondition obligation:
    $$\text{guard}(s, \text{args}) \implies \sum_{i=1}^{k} f_i(s') = \sum_{i=1}^{k} f_i(s)$$
  - Discharged obligations compile into `GFC1 v2` linear-arithmetic proof steps checked live by `gift-kernel-checker` (zero `GfcRule::TrustHole`).
  - Any unbalanced multi-party transition fails closed with `E-VER-CONSERVATION-VIOLATED`, reporting the exact delta imbalance and concrete state counterexample.
  - `spine_design_dst_verifier.rs` evaluates the exact same N-ary sum after every simulated `SplitMix64` transition to enforce 100% static-dynamic conservation parity.

### 5.2 Whole-Program Reachability & Zero-`#[allow]` Hygiene Pass (`spine_deadcode_hygiene_pass.rs`)

Generated Rust-0 code **MUST** compile under `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` purely on clean code generation — **never** by suppressing warnings with `#[allow(dead_code)]`, `#[allow(unused_variables)]`, `#[allow(unused_mut)]`, or `#[allow(warnings)]`:

- Constructs the complete call graph, type-reference graph, and state-transition graph over Stage 4 `SsaMir` using `BTreeMap`/`BTreeSet`.
- Roots reachability at public exports and entry `main`, prunes unreachable private helpers, unreferenced local bindings, and redundant `mut` qualifiers prior to Stage 6A emission.
- Asserts zero occurrences of `#[allow(` in emitted `src/lib.rs` and `no_std_core.rs` artifacts, reinforcing Point 8 of `rust_codegen_quality_auditor.rs` (`10,000 bps`).

### 5.3 Static Monomorphized Effect-Row Evidence Passing (`spine_effect_evidence_verifier.rs`)

Runtime execution in Zone A and `#![no_std]` targets forbids heap-allocated closures and trait-object vtables. `spine_effect_evidence_verifier.rs` enforces **100% static monomorphized evidence passing** across Stages 3–6A:

- Every polymorphic effect row `<E>` is specialized at call sites during Stage 4 monomorphization into concrete zero-sized or stack-allocated handler evidence structs passed by value or `&mut` reference.
- Scans both Stage 4 monomorphized MIR and Stage 6A/6M emitted Rust code to reject any occurrence of `dyn `, `&dyn `, `Box<dyn `, `Arc<dyn `, or `Rc<dyn ` (`E-EFF-DYNAMIC-DISPATCH-FORBIDDEN`), certifying `zero_dyn_dispatch == true` in `RustQualityAuditReport`.

### 5.4 Live Dual `rustc` Gate for Rust-0 & `#![no_std]` (`spine_nostd_live_verifier.rs`)

`spine_nostd_live_verifier.rs` executes the **live host `rustc` compiler** as a mandatory verification gate on both native Rust-0 and embedded `#![no_std]` artifacts:

| Verification Leg | Exact `rustc` Invocation | Mandatory Enforced Properties |
| :--- | :--- | :--- |
| **Leg A — Native Rust-0 Library** | `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` | `#![forbid(unsafe_code)]`, zero `#[allow(...)]`, zero `dyn`, zero warnings, `10,000 bps` quality audit pass |
| **Leg B — Embedded `#![no_std]` Core** | `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` (with `#![no_std]` crate attribute and zero `extern crate alloc`) | `#![no_std]` + `#![forbid(unsafe_code)]`, zero `std::` / `alloc::` imports, `PTR=4` static stack proof `max_stack_bytes_ptr4 <= 16_384` (16 KiB), `EMBEDDED_OUTBOX_CAPACITY = 16`, zero warnings |

### 5.5 Workspace & Adversarial Lexer/Parser Fuzzing + Self-Host Verification

1. **Multi-File Workspace Combinatorial Fuzzer (`spine_workspace_fuzzer.rs`)**: Synthesizes deterministic `SplitMix64` multi-file DAG workspaces (3–5 modules) exercising linear chains, diamond DAGs, cross-module imports, and visibility boundaries alongside adversarial mutants (`E-PKG-CYCLE`, `E-PKG-PRIVATE-ITEM`, `E-PKG-UNKNOWN-MODULE`, `E-PKG-DUPLICATE-IMPORT`). Enforces bit-exact 3-way parity (`compile_workspace_spine` == `run_workspace_on_vm` == live `rustc -O3 -D warnings`).
2. **Adversarial Lexer/Parser Mutation Fuzzer (`adversarial_lexer_parser_fuzzer.rs`)**: Deterministically generates 500 hostile inputs (truncated UTF-8, NUL/control bytes, unterminated literals/comments, deep delimiter nesting, hostile `@` tokens, malformed clauses) targeting `error_recovering_cst`, `surface_desugarer`, and `spine_stage1_cst_hir`. **Hard Invariant**: `500/500` cases terminate deterministically with `0` panics, `0` stack overflows, and structured `UnifiedDiagnostic` output.
3. **Flagship Self-Host Verification Suite (`spine_self_host_suite.rs`)**: Exercises flagship `examples/blueprints/` systems across all 6 stages, quality auditing, proof erasure, multi-target emission, live `rustc` (`Rust-0` + `#![no_std]`), 5,000-step DST, Salsa `GFI1` early cutoff, and binary wire bundles (`GFTSPAN1`/`GFI1`/`GFC1`).

---

## 6. Full-Feature Intersection & Reproducible Verification Gates

The integration suite (`crates/gift-cli/tests/integration/main.rs`) closes the verification boundary where cross-module generics, formatting, LSP spans, MUS diagnostics, wire tamper-detection, and reproducible builds interact simultaneously through the non-bypassable 6-stage spine.

### 6.1 Cross-Module Generic Propagation (`spine_workspace_compiler.rs` + `spine_workspace_fuzzer.rs`)

- Upstream modules export public generic functions and parameterized records through the topological Kahn-DAG workspace linker while enforcing 3-level visibility (`Private < PubPkg < Pub`; unauthorized access fails closed with `E-PKG-PRIVATE-ITEM`).
- Downstream modules instantiate imported generics via bottom-up fixed-point monomorphization into deterministic `-D non_snake_case`-safe concrete symbols (`_mono_`) prior to Stage 3 THIR and Stage 4 MIR lowering, preserving `Copy` value semantics and exact `GFTSPAN1` origin spans.

### 6.2 12-Dimension Master Combinatorial Fuzzer (`spine_everything_master_fuzzer.rs`)

`spine_everything_master_fuzzer.rs` generates deterministic `SplitMix64` programs combining 12 orthogonal compiler feature dimensions in every test case: (1) N-ary conservation state machines verified live by Wall 2 `GFC1`, (2) nested generic functions, (3) generic records & unit enums, (4) `|>` pipes, (5) `A | B` or-patterns, (6) record updates, (7) fixed-point `Decimal` & `Duration`, (8) bounded `for` loops with exact `wcf_upper` fuel, (9) `std.*` imports, (10) checked arithmetic & compound `when a && b` guards, (11) lossless UTF-8 `String` equality (`VmVal::Str`), and (12) 3-engine spine closure (Wall 2 `GFC1` + Stage 6A live `rustc -O3 -D warnings` + Stage 6B `gift-vm`). Every unified case **MUST** complete with `0` panics, `0` silent catchall drops, `0` `rustc -D warnings` diagnostics, and bit-exact Rust-0 vs VM parity.

### 6.3 Formatter Idempotence, LSP Span Bounds, MARCO MUS & Reproducible Wire Tamper Gates

- **Canonical Formatter Idempotence (`spine_fmt_idempotence_fuzzer.rs`)**: Executes `300+` deterministic cases enforcing $\text{fmt}(\text{fmt}(x)) \equiv \text{fmt}(x)$, byte-identical Stage 6A Rust-0 (`rust0(x) == rust0(fmt(x))`), and bit-exact Stage 6B `gift-vm` parity (`vm(x) == vm(fmt(x))`).
- **LSP & `GFTSPAN1` Span Bounds (`spine_lsp_trace_fuzzer.rs`)**: Drives `250` cases through `giftc lsp` and `GFTSPAN1` encode/decode, enforcing `start_byte <= end_byte <= src.len()` on valid UTF-8 char boundaries and `0` panics on truncated/mid-keystroke edits.
- **MARCO MUS & 8/8 Prefix Fix-It Convergence (`spine_diagnostic_mus_minimizer_verifier.rs`)**: Verifies irreducible minimal unsatisfiable cores and confirms mechanical application of emitted `fix_hint` edits heals all `8/8` diagnostic prefixes back to zero-warning Rust-0.
- **SHA-256 Permutation-Invariant Repro & Wire Tamper Detection (`spine_repro_determinism_verifier.rs`)**: Runs `180` multi-file workspace permutation builds under fixed `SOURCE_DATE_EPOCH` asserting `zero_sha256_drift == true`, plus `150+` byte-level corruption mutations across `GFTSPAN1`/`GFI1`/`GFC1` asserting `false_accepts == 0`.

### 6.4 Consolidated Single-Spine Build & Verification Gate Matrix

> Live repository counts and current verification pass tallies are tracked in [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md); formal proof obligations (`G-01`..`G-20`) are owned by [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md).

| Verification Gate Axis | Target Rust Module / CLI Entry | Mandatory Acceptance Criterion |
| :--- | :--- | :--- |
| **Combinatorial, Ergonomic & 12-Dim Master Fuzzers** | `combinatorial_fuzzer.rs`, `spine_everything_master_fuzzer.rs` | `0` panics, `0` silent catchall drops, `100%` 3-way parity (`gift-vm` == live `rustc -O3 -D warnings`) |
| **Multi-File Workspace & Adversarial Lexer/Parser Fuzzers** | `spine_workspace_fuzzer.rs`, `adversarial_lexer_parser_fuzzer.rs` | Kahn DAG generic/stateful workspaces pass 3-way oracle (`0` parity mismatches); `500/500` hostile parser mutations terminate with `0` panics |
| **65-Code Diagnostic Constitution & MARCO MUS Fix-It** | `diagnostic_mutation_suite.rs`, `spine_diagnostic_mus_minimizer_verifier.rs` | `65/65` codes across `8/8` prefixes; `0` banned-jargon leaks; valid SARIF 2.1.0; `8/8` prefixes mechanically self-heal to clean Rust-0 |
| **Rust 2024 Codegen Quality, Hygiene & Static Evidence** | `rust_codegen_quality_auditor.rs`, `spine_deadcode_hygiene_pass.rs`, `spine_effect_evidence_verifier.rs` | `quality_score_bps == 10_000` (`8/8` PASS); `0` `#[allow(...)]`; `0` `dyn` dispatch (`zero_dyn_dispatch == true`); `erased_sites > 0`; `0` `TrustHole` |
| **Live Dual `rustc` (`Rust-0` + `#![no_std]`) & Multi-Target** | `spine_nostd_live_verifier.rs`, `spine_multitarget_emitter.rs` | Both Rust-0 and `#![no_std]` (`PTR=4 <= 16 KiB`, zero `std`/`alloc`) pass live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`; `wasm32-wasip2` WIT (`zero_wasi_default_deny: true`) |
| **N-ary Conservation Wall 2 + DST & Salsa `GFI1` Early Cutoff** | `vcgen_wall2_certifier.rs`, `spine_design_dst_verifier.rs`, `spine_incremental_salsa_bridge.rs` | `k >= 3` conservation passes Wall 2 `GFC1` + `100` seeds × `50` steps (`5,000` transitions) DST; body-only edits trigger bit-exact `GFI1` early cutoff |
| **Formatter Idempotence & LSP `GFTSPAN1` Bounds** | `spine_fmt_idempotence_fuzzer.rs`, `spine_lsp_trace_fuzzer.rs` | `300+` cases satisfy `fmt(fmt(x)) == fmt(x)` with zero Rust-0/VM drift; `250/250` LSP & `GFTSPAN1` spans stay within UTF-8/line bounds |
| **Reproducible Builds, Wire Tamper & 3-Engine Cross-Crate** | `spine_repro_determinism_verifier.rs`, `giftc cross-crate`, `spine_self_host_suite.rs` | `180/180` permutation builds yield `0` SHA-256 drift; `150+` wire tamper mutations yield `false_accepts == 0`; 3-engine closure `100%` bit-exact |

---

## 7. Retirement & Release Verification Criteria

A legacy track may be marked retired (`[x]`) in **§4.2** and in [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md), and a release baseline locked, **ONLY** when:

1. Zero `gift-cli` production call sites invoke any legacy bypass path directly.
2. All workspace tests (`gift-v1-frontend`, `gift-kernel-checker`, `gift-vm`, `gift-cli`, `diagnostic_mutation_suite.rs`, `spine_self_host_suite.rs`, and the consolidated CLI integration suite `crates/gift-cli/tests/integration/main.rs`) pass through the single spine with `0` errors and `0` warnings.
3. All verification gates in **§6.4** pass with `0` panics, proof-level rejection on invalid inputs, clean live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` compilation for both Rust-0 and `#![no_std]`, zero SHA-256 drift, zero wire false-accepts, and bit-exact 3-engine parity.
4. [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md), [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md), [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md), [`docs/adr/`](../adr/README.md), [`docs/architecture/ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md), [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md), [`docs/archive/00_ARCHIVE_INDEX.md`](../archive/00_ARCHIVE_INDEX.md), and [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) remain synchronized with zero architectural drift via `giftc docs-sync --verify-ssot .` and `python3 scripts/check_ssot.py`.

---

## 8. Single-Language Convergence & `[INTERNAL COMPATIBILITY IR]` Boundary (`ADR-054` / `ADR-072`)

- **Sole User-Facing Surface**: All user-facing workflows target Gift's **P-1 Zero-Overload 22-Keyword knee (`ADR-072`)** with single `{ ... }` block delimiting, strict `LValue` transitions (`<-`/`+=`/`-=`), zero `@`/`;`/`/*` tokens, and 0-conflict LL(1) + Pratt parsing, specified normatively in [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md), [`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md), [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md), and [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), and machine-checked in [`proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`](../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean).
- **Legacy Core-IR Demotion**: Any legacy 7-construct internal parser forms (`fn`/`design`/`spec`/`let`/`var`/`+?`) remaining inside `crates/gift-v1-frontend` are strictly an **`[INTERNAL COMPATIBILITY IR]`** used during the unified frontend transition and **MUST NOT** be exposed as a second user language.
- **Explicit v1.1 Long-Horizon Boundaries (`[Tier-B]`)**: (1) Recursive Payload ADTs (`BoundedArena` in Zone A / `AutoBox` in Zone B); (2) Capturing closures & dynamic local handlers; (3) Async `PersistedCps<S>` runtime; (4) External Z3/cvc5 SMT worker pool; (5) Zone B/C real network/WAL/OTLP/PubGrub host adapters (detailed in [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) **§11**).
