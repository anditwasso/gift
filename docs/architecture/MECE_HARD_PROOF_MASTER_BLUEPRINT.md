> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/architecture/MECE_HARD_PROOF_MASTER_BLUEPRINT.md)

# Proof-Grade 6-Plane Full-Information Fractal MECE Architecture Blueprint

- **Status**: Normative Architecture Lock — mechanically verified by [`scripts/check_mece_blueprint.py`](../../scripts/check_mece_blueprint.py), [`scripts/check_star11_dag.py`](../../scripts/check_star11_dag.py), [`scripts/check_semantic_mece.py`](../../scripts/check_semantic_mece.py), and [`.github/workflows/lean4-and-mece-ci.yml`](../../.github/workflows/lean4-and-mece-ci.yml).
- **Constitutional Principle**: Architectural partitioning is derived strictly from trust boundaries, artifact kinds, acyclic dependency strata, and algebraic completeness — **never** from arbitrary line-count caps or ad-hoc file carving.
- **Cross-Reference**: Algorithm-level fusion invariants and the **Homomorphic Fusion Axioms (`F1`–`F4`)** are formally specified in [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md).

$$\text{Level 1 (Macro: } \mathcal{U} = \bigsqcup_{i=1}^{6} S_i\text{)} \;\supset\; \text{Level 2 (Meso: 6 Planes } A\text{–}F \text{ \& 27-Crate Dual-Wall DAG)} \;\supset\; \text{Level 3 (Micro: 101-OpCode 12-Family Algebra } \times \text{ 7 Consumers + Checks A–F)}$$

## 1. Level 1 — Macro 6-Stratum Whole-Crate Quotient ($\mathcal{U} = \bigsqcup_{i=1}^{6} S_i$)

Let $\mathcal{U}$ be the finite set of all existing repository files (normalized POSIX relative paths, excluding `.git/`, `target/`, `__pycache__/`, `node_modules/`, and `*.pyc`). Six order-independent, whole-crate prefix predicates $P_1, \dots, P_6$ partition $\mathcal{U}$ into six minimal orthogonal strata:

| Stratum | Whole-Crate / Path Basis | Architectural & Trust Role |
| :--- | :--- | :--- |
| **`S1`** | `crates/gift-syntax/`, `crates/gift-typeck/`, `crates/gift-ir/` | Language frontend (21-word LL(1) lexer/parser/CST/fmt/doc), bidirectional type system, representation synthesis (`repr_synth`), and canonical 128-bit UPQ-SSA IR |
| **`S2`** | `crates/gift-verify/`, `crates/gift-tcb-core/`, `tcb/`, `bin/gift-verifier/`, `proofs/lean4/`, `tests/` | Wall 1 SMT portfolio verification (`z3` + `cvc5`), air-gapped Wall 2 TCB (`0` external deps, `#![no_std]`, `#![forbid(unsafe_code)]`, `GFC3-v1` + 12 microkernels), Lean 4 metatheory (`L1`), and red-team suites |
| **`S3`** | `crates/gift-mem/`, `crates/gift-effect/`, `crates/gift-codegen/`, `crates/gift-runtime/`, `crates/gift-ops-core/`, `bin/gift-ops/` | Ownership/NLL/Perceus & algebraic effect analysis, multi-target codegen (`x86_64`, `aarch64`, `riscv64`, `wasm32`, `cranelift`, `rust0`, `spirv`), deterministic `UpqVm`/C-ABI runtime, and Day-2 `gift-ops` CLI |
| **`S4`** | `std/`, `examples/` | Gift-authored standard library (`58` modules) and executable showcase corpus (`7` `v1_showcase` + `10` `product_showcase` + `1` `langsec_http1_framer`) |
| **`S5`** | `bin/giftc/`, `crates/gift-lsp/`, `crates/gift-wasm-client/`, `playground/`, `editors/`, `compiler/` | Interactive developer tooling (`giftc` CLI, LSP 3.17, DAP 1.68, live Wasm32 Playground), editor integrations, and self-hosted Gift bootstrap compiler |
| **`S6`** | Root files, `docs/`, `spec/`, `scripts/`, `rfcs/`, `benchmarks/`, `contracts/`, `LICENSES/`, `.github/`, `.agents/`, `.cargo/`, `.devcontainer/`, `proofs/{README,THEOREM_INDEX}.md` | SSOT specifications, diagnostic/wire registries, architecture diagrams (`G01`–`G30`), Diataxis docs, and fail-closed CI verification gates |

### Level 1 Proof Obligations (Mechanically Discharged)

1. **Pairwise Disjointness ($\forall i \neq j,\; S_i \cap S_j = \emptyset$)**: Every predicate $P_i$ is evaluated independently without short-circuiting; [`scripts/check_mece_blueprint.py`](../../scripts/check_mece_blueprint.py) asserts $|\{i \mid P_i(f)\}| = 1$ for every $f \in \mathcal{U}$ (`0` overlaps).
2. **Collective Exhaustiveness ($\bigcup_{i=1}^{6} S_i = \mathcal{U}$)**: [`scripts/check_mece_blueprint.py`](../../scripts/check_mece_blueprint.py) asserts `0` unowned files across the entire repository.
3. **Whole-Crate Atomicity**: Zero intra-crate file carving — every Cargo package belongs wholly to a single stratum (`S1`, `S2`, `S3`, or `S5`), co-verified by [`scripts/check_semantic_mece.py`](../../scripts/check_semantic_mece.py) Check C.
4. **Minimality (Irreducibility)**: Merging any two strata collapses an irreducible architectural boundary:
   - `S1` vs `S2`: separates untrusted syntax/IR construction from formal verification and the air-gapped Wall-2 TCB.
   - `S2` vs `S3`: separates proof generation/checking from lowering, codegen, and execution runtime.
   - `S3` vs `S4`: separates Rust compiler/runtime implementation from Gift-authored libraries and verification programs.
   - `S4` vs `S5`: separates passive Gift corpora from interactive developer tooling and the self-hosting bootstrap compiler.
   - `S5` vs `S6`: separates executable tooling from passive SSOT specifications, diagrams, and CI governance.

## 2. Complete 6-Plane Full-Information Fractal MECE Matrix

Nested cleanly inside the `S1..S6` whole-crate quotient, every information-bearing concern of the Gift platform projects onto exactly one of six orthogonal semantic planes (**Plane A** through **Plane F**). Cross-plane compositions are governed by the **Homomorphic Fusion Axioms (`F1`–`F4`)** in [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md), ensuring that multi-stage fusion preserves structure, determinism, and trust-boundary isolation without duplicating state or breaking whole-crate atomicity.

| Plane | Full-Information Concern | Stratum Anchor(s) | Core Semantic Objects & Invariants | Governing Fusion & Gate Link |
| :--- | :--- | :---: | :--- | :--- |
| **Plane A** | **Language Ontology** | `S1` | 21-word LL(1) grammar, lossless CST ($\text{text}(\text{CST}(s)) \equiv s$), pure-intent surface syntax, nominal types, refinements, exact `Decimal`, canonical formatting (`fmt`), and doc extraction | `F1`–`F4` in [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md); CST/fmt idempotence |
| **Plane B** | **Compiler & IR Semantics** | `S1`, `S3` *(analysis)* | CST-to-IR lowering, bidirectional type & multiplicity inference, representation synthesis (`repr_synth`), 128-bit UPQ-SSA 101-`OpCode` 12-family algebra, `PlaceTrie`/NLL/Perceus ownership, algebraic row effects, and Recovery Algebra `R1`–`R8` | `Check A`, `Check B` in [`scripts/check_semantic_mece.py`](../../scripts/check_semantic_mece.py) |
| **Plane C** | **Verification & Air-Gapped Wall-2 TCB** | `S2` | IR-to-VC extraction (`vc_gen`), bounded SMT portfolio, `decide` holes & MARCO MUS, `GFC3-v1` proof certificates, 15 air-gapped Wall-2 crates (`0` external deps, `#![no_std]`, `#![forbid(unsafe_code)]`), Lean 4 (`v4.36.0`) metatheory (`L1`), and red-team suites | [`scripts/check_star11_dag.py`](../../scripts/check_star11_dag.py); [`.github/workflows/lean4-and-mece-ci.yml`](../../.github/workflows/lean4-and-mece-ci.yml) |
| **Plane D** | **Execution, Codegen & Targets** | `S3` *(backends & runtime)* | 7 execution/codegen engines (`UpqVm`, `x86_64`, `aarch64`, `riscv64`, `wasm32`, `cranelift`, `rust0/`), `SPIR-V`, polyglot SDK bindgen, `GFABI1` C-ABI, security arenas, and Day-2 `gift-ops` telemetry | `Check A`, `Check D` in [`scripts/check_semantic_mece.py`](../../scripts/check_semantic_mece.py) |
| **Plane E** | **Ecosystem, DX & Executable Corpus** | `S4`, `S5` | `58`-module `std/` library, `18` showcase programs (`7` `v1_showcase`, `10` `product_showcase`, `1` `langsec_http1_framer`), `giftc` CLI, LSP 3.17, DAP 1.68, Wasm32 Playground, editor grammars, and `10`-module self-hosting `compiler/` | [`scripts/check_mece_blueprint.py`](../../scripts/check_mece_blueprint.py) corpus lock |
| **Plane F** | **Knowledge, Specs, Diagrams & Gates** | `S6` | Machine-checked specs & registries (`spec/machine/`), Diataxis architecture & reference docs ([`docs/README.md`](../README.md)), `30` Mermaid diagrams (`G01`–`G30`), `RFC-001`–`RFC-005`, proof-tier honesty (`T0`–`L3`), and fail-closed CI gates | `Check C`, `Check E`, `Check F` in [`scripts/check_semantic_mece.py`](../../scripts/check_semantic_mece.py) |

### Homomorphic Fusion Alignment (`F1`–`F4`)

Every cross-plane pass composition MUST satisfy the four **Homomorphic Fusion Axioms (`F1`–`F4`)** documented in [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md):

- **`F1` (Structure Preservation)**: Fusing adjacent analyses or lowering steps across Planes A–D preserves exact `UpqModule` semantics and `GFABI1` layout invariants.
- **`F2` (Determinism Preservation)**: Fused passes use strictly ordered maps and sets (`BTreeMap`/`BTreeSet`, zero `HashMap`/`HashSet`) so artifact hashes remain bit-identical across runs and hosts.
- **`F3` (Trust-Boundary Non-Crossing)**: Fusion NEVER merges Wall-1 heuristic compilation (Planes A, B, D) into Wall-2 independent proof checking (Plane C).
- **`F4` (Fail-Closed Exhaustiveness)**: Every fused consumer handles all `101` frozen `OpCode` variants and all registered diagnostic codes explicitly with zero silent fallthrough.

## 3. Level 2 — Meso Crate, Pass, Dual-Wall DAG & `rust0/` Decomposition

Inside the macro strata and six planes, the workspace decomposes into an acyclic **27-crate Dual-Wall DAG** verified by [`scripts/check_star11_dag.py`](../../scripts/check_star11_dag.py):

- **Acyclic Stratum Flow**: `S1 -> {S2 (Wall 1), S3} -> S5 -> S4`, governed orthogonally by `S6`.
- **Dual-Wall Isolation**: The **12** Wall-1 crates (`gift-syntax`, `gift-typeck`, `gift-ir`, `gift-verify`, `gift-mem`, `gift-effect`, `gift-codegen`, `gift-runtime`, `gift-ops-core`, `gift-lsp`, `gift-wasm-client`, plus CLI binaries `giftc` and `gift-ops`) have **zero** reverse dependencies from the **15** air-gapped Wall-2 TCB crates (`gift-tcb-core`, `gift-verdict-mux`, `12` `tcb/gift-mk-*` microkernels, and `bin/gift-verifier`). Every Wall-2 library crate enforces `#![no_std]`, `#![forbid(unsafe_code)]`, `0` external crate dependencies, and `0` inline `#[cfg(test)]` modules.
- **Pass-Stage Disjointness**: Each compiler stage owns a single data-domain transition: UTF-8 source $\to$ lossless CST (`gift-syntax`) $\to$ typed/layout-synthesized `UpqModule` (`gift-typeck` + `gift-ir`) $\to$ ownership/effect verdicts (`gift-mem` + `gift-effect`) $\to$ SMT/GFC3 certificates (`gift-verify` + `gift-tcb-core`) $\to$ target artifacts (`gift-codegen`) / deterministic execution (`gift-runtime`).

### `crates/gift-codegen/src/rust0/` 6-Submodule MECE Decomposition

To eliminate monolithic codegen coupling without introducing arbitrary line-count caps, the three-zone ejectable Rust-0 backend is decomposed into six pairwise-disjoint submodules under `crates/gift-codegen/src/rust0/` behind a thin facade (`crates/gift-codegen/src/rust0_masterpiece.rs`, $\le 50$ lines):

| Submodule | Exclusive Responsibility |
| :--- | :--- |
| `mod.rs` | Public Rust-0 API surface, zone orchestration, and entrypoints |
| `types.rs` | `IrTypeInfo` $\to$ Rust type/struct/enum/scalar projection and `GFABI1` layout emission |
| `emit_expr.rs` | Pure SSA expression lowering, checked arithmetic, casts, and `F64` canonical NaN helpers |
| `emit_fn.rs` | Function signature, CFG/block, control-flow, and `Outcome4`/contract emission |
| `workspace.rs` | Three-zone (`ZoneA` / `ZoneB` / `ZoneC`) Cargo workspace & manifest synthesis |
| `audit.rs` | Post-emission static zone-purity, `#![forbid(unsafe_code)]`, and `#![deny(unsafe_op_in_unsafe_fn)]` checks |

## 4. Level 3 — Micro 101-`OpCode` 12-Family Algebra $\times$ 7 Consumers & Checks `A`–`F`

At the instruction, diagnostic, and cross-plane level, [`scripts/check_semantic_mece.py`](../../scripts/check_semantic_mece.py) mechanically enforces six semantic checks (`Check A` through `Check F`).

### 4.1 101-`OpCode` 12-Family Partition (`crates/gift-ir/src/upq.rs`)

All **101** frozen `GPQ-SSA` opcodes (`0x00..=0x64`, `ALL_OPCODES`) partition disjointly across the **12** `OpCodeFamily` variants:

| # | `OpCodeFamily` | Count | Frozen Opcodes Covered |
|---:|---|---:|---|
| 1 | `Arithmetic` | `8` | `IAdd`, `ISub`, `IMul`, `IDivS`, `IDivU`, `IRemS`, `IRemU`, `INeg` |
| 2 | `Float` | `6` | `FAdd`, `FSub`, `FMul`, `FDiv`, `FNeg`, `FRem` |
| 3 | `BitwiseShift` | `7` | `BitAnd`, `BitOr`, `BitXor`, `BitNot`, `Shl`, `ShrU`, `ShrS` |
| 4 | `ComparisonSelect` | `3` | `ICmp`, `FCmp`, `Select` |
| 5 | `ConversionCast` | `6` | `SExt`, `ZExt`, `Trunc`, `BitCast`, `IntToFloat`, `FloatToInt` |
| 6 | `ControlFlow` | `11` | `Param`, `Phi`, `Jump`, `Branch`, `Switch`, `Return`, `Call`, `TailCall`, `CallIndirect`, `Trap`, `Unreachable` |
| 7 | `MemoryPerceus` | `15` | `StackSlot`, `Load`, `Store`, `FieldAddr`, `IndexAddr`, `BorrowShared`, `BorrowMut`, `EndLoan`, `Alloc`, `Dup`, `Drop`, `DropReuse`, `ReuseConstruct`, `CowCheck`, `MemCopy` |
| 8 | `AggregateClosure` | `14` | `TupleNew`, `TupleProj`, `StructNew`, `StructProj`, `EnumNew`, `EnumTag`, `EnumPayload`, `ArrayNew`, `SliceNew`, `SliceLen`, `SliceGet`, `SliceSet`, `ClosureNew`, `ClosureEnv` |
| 9 | `EffectContractCost` | `14` | `EffPerform`, `EffHandle`, `EffResume`, `EffAbort`, `EvidenceGet`, `EvidencePush`, `EvidencePop`, `Assert`, `Assume`, `ProofWitness`, `GhostEval`, `CostTick`, `PotentialShift`, `ZoneBridge` |
| 10 | `ConcurrencyBarrier` | `2` | `Fence`, `EpochBarrier` |
| 11 | `SimdVector` | `6` | `VecSplat`, `VecLoad`, `VecStore`, `VecBinOp`, `VecReduce`, `VecShuffle` |
| 12 | `SystemConstant` | `9` | `Nop`, `ConstInt`, `ConstFloat`, `ConstBool`, `ConstSym`, `ConstUnit`, `ZeroInit`, `CtDeclassify`, `CtSelect` |
| | **Total** | **`101`** | $\sum_{k=1}^{12} |\text{Family}_k| = 101$ (`0` overlaps, `0` uncategorized opcodes) |

### 4.2 Seven Core IR Consumers (100% Explicit Dispatch, Zero Silent Catchalls)

Every core IR consumer MUST handle all **101** `OpCode` variants explicitly (implemented, deterministic no-op/pass-through, or explicit fail-closed unsupported error arm — zero opaque `_ =>` catchalls):

1. `UpqVm` (`crates/gift-runtime/src/vm.rs`)
2. `cranelift_backend` (`crates/gift-codegen/src/cranelift_backend.rs`)
3. `wasm_emit` (`crates/gift-codegen/src/wasm_emit.rs`)
4. `x86_64` (`crates/gift-codegen/src/x86_64.rs`)
5. `aarch64` (`crates/gift-codegen/src/aarch64.rs`)
6. `riscv64` (`crates/gift-codegen/src/riscv64.rs`)
7. `vc_gen` (`crates/gift-verify/src/vc_gen.rs`)

### 4.3 Six Mechanical Checks in `scripts/check_semantic_mece.py` (`Check A`–`Check F`)

| Check | Scope | Fail-Closed Mechanical Invariant |
| :---: | :--- | :--- |
| **Check A** | 101-`OpCode` Algebra | `OpCodeFamily` + `ALL_OPCODES` cover all `101` opcodes and all `7` core IR consumers explicitly cover `101/101` |
| **Check B** | Diagnostic Bijection | Every `E-*` code in `crates/gift-ir/src/diag.rs` (`define_diag_codes!`) is registered in [`spec/machine/diagnostics_v1.json`](../../spec/machine/diagnostics_v1.json) (`0` unregistered) |
| **Check C** | Atomicity & Zero Arbitrary SLOC Caps | Zero arbitrary LOC/SLOC cap tables in governance scripts (Wall-2 hard security invariants only: `0` external deps, `#![no_std]`, `#![forbid(unsafe_code)]`, `0` inline tests); all `27` Cargo crates map atomically to `S1..S6` |
| **Check D** | Monolith & External CI Guard | `rust0/` retains all `6` cohesive submodules + thin `rust0_masterpiece.rs` facade ($\le 50$ lines); `.github/workflows/lean4-and-mece-ci.yml` pins `leanprover/lean4:v4.36.0` and invokes `check_semantic_mece.py` |
| **Check E** | Cross-Plane Determinism & Safety | Enforces zero non-deterministic `HashMap`/`HashSet` regressions and `#![forbid(unsafe_code)]` discipline across verified analysis/verification crates |
| **Check F** | Full-Information Fusion & SSOT Parity | Verifies cross-plane blueprint, algorithm ledger (`F1`–`F4`), and machine-registry alignment without silent drift |

## 5. Automated CI Verification Gates & Locked Corpus Counts

All three fractal levels and all six planes are enforced on every pull request and push via [`.github/workflows/lean4-and-mece-ci.yml`](../../.github/workflows/lean4-and-mece-ci.yml):

| Gate Script | Level Enforced | Fail-Closed Invariant |
| :--- | :---: | :--- |
| [`scripts/check_mece_blueprint.py`](../../scripts/check_mece_blueprint.py) | Level 1 (Macro) | `unowned == 0`, `multi_owned == 0`, exact 7-corpus counts, 6-stratum `S1..S6` closure |
| [`scripts/check_star11_dag.py`](../../scripts/check_star11_dag.py) | Level 2 (Meso) | Acyclic 27-crate DAG, zero Wall-2 $\to$ Wall-1 dependencies, zero external Wall-2 deps |
| [`scripts/check_semantic_mece.py`](../../scripts/check_semantic_mece.py) | Level 3 (Micro & Cross-Plane) | Checks `A`–`F`: 101-`OpCode` completeness, diagnostic registration, whole-crate atomicity, `rust0/` split, Lean 4 CI guard, determinism & fusion parity |

### Locked Corpus Counts

| Corpus | Path | Locked Count |
| :--- | :--- | ---: |
| Standard Library | `std/**/*.gift` | `58` |
| Core Showcase Apps | `examples/v1_showcase/*.gift` | `7` |
| Product Business Domains | `examples/product_showcase/*.gift` | `10` |
| LangSec Target | `examples/langsec_http1_framer/*.gift` | `1` |
| Self-Hosting Compiler | `compiler/**/*.gift` | `10` |
| Lean 4 Metatheory | `proofs/lean4/**/*.lean` | `96` |
| Architecture Diagrams | `docs/diagrams/mmd/*.mmd` | `30` |
