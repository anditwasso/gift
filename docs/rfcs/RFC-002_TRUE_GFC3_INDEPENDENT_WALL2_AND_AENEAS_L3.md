> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md)

# RFC-002: True GFC3 Contract Lowering, Physically Independent Wall 2 Verification, and Charon/Aeneas T2.5/T3 Extraction

- **RFC ID**: RFC-002
- **Status**: Normative Pre-Implementation Specification
- **Target Crates & Trees**: `bin/giftc/`, `bin/gift-verifier/`, `crates/gift-ir/`, `crates/gift-verify/`, `crates/gift-tcb-core/`, `tcb/gift-mk-src-za/`, `tcb/gift-mk-memir/`, `tcb/gift-mk-crypto-ct/`, `tcb/gift-mk-mach-{x86,a64,rv64,wasm}/`, `tcb/gift-verdict-mux/`, `proofs/lean4/Gift/`, `scripts/`
- **Normative Anchors & Cross-RFC Dependencies**:
  - [Clean Spec §06: Verification & Wall 2 TCB](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) (5-plane trust boundary, `T0–T3` proof tiers, 5-level evidence lattice, 4-gate `mk_mask = 0x1FFF` partition)
  - [RFC-001: Escape `i64` & Backend Consolidation](RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) (Typed IR `TypeTable` and non-erased HIR/UPQ representation)
  - [RFC-003: Zero-Vulnerability Runtime, C-ABI & SSOT](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) (`#![deny(clippy::indexing_slicing, ...)]`, `SafeSliceCursor`, `SealedGateReport` in `gift-verdict-mux`, and x86/Wasm decoder hardening)
  - [RFC-004: Ten-Domain Industry Closure](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) (`+0 Wall 2 TCB` guarantee across all 10 computing industries `D01–D10`)
  - [RFC-005: Dual-Axis MECE Concept Boundary Constitution](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) (Dual-wall isolation, `S1–S4` cross-zone seams, `T0–T3` proof tiers, and Lean 4 3-axiom cap)
- **Normative Language**: RFC 2119 (`MUST`, `MUST NOT`, `SHALL`, `SHALL NOT`, `SHOULD`, `MAY`).

## 1. Executive Summary & Forensic Problem Statement

The formal verification pipeline currently contains six structural hollow closures that prevent claiming genuine end-to-end `T2` artifact soundness, `T2.5` extracted TCB refinement, or `T3` certified codegen:

### 1.1 Forensic Defect Matrix

| Defect Class | Exact File : Line : Symbol | Verified Root Cause |
| :--- | :--- | :--- |
| **`GAP-V3-01` Toy SMT & Fake GFC3** | `bin/giftc/src/main.rs:670-807` (`verify_module`) | `L709-729` ignores contract `expr_src` and function bodies, constructing the tautology `obl_i_fns == fn_count && obl_i_len == label.len() |- obl_i_fns + obl_i_len >= 0`. `L743-795` hashes label strings into dummy `sym_p`/`sym_q`, injects `c_prem:[p]`, `c_imp:[!p, q]`, fixed witness `AntiTaut{p=true, q=true}`, and refutes only `last_chain` (`L780-794`). |
| **Hollow Emitter & Unwired Portfolio** | `crates/gift-verify/src/gfc3_emit.rs:1369-1483` (`verify_module_contracts_and_emit_gfc3`), `e2e_bridge.rs:16-91`, `portfolio.rs:54-58` | `L1373` disables anti-tautology (`Gfc3Emitter::new(false)`); `L1380-1404` pads the Term DAG with dummy `fn_var <= arena.nodes.len()`; `L1408-1450` checks only literal constants and injects fake `add_refutation_pair(ob_var)` (`[ob_var]`, `[!ob_var]`) without invoking `SolverPortfolio` or `BuiltinDecisionEngine`. `portfolio.rs:54-58` permits `UncheckedExternalUnsat`, and neither `BuiltinTrace` nor `CarcaraVerifiedAlethe` is bridged to `Gfc3Emitter`. |
| **IR & GFC3 Protocol Bottlenecks** | `crates/gift-ir/src/module.rs:121-125` (`ContractDef`); `crates/gift-tcb-core/src/gfc3.rs:37-44, 1089-1263` | `ContractDef` stores only raw `expr_src: String` without `fn_def_id`, typed AST root, or `GFTSPAN1` span. `gfc3.rs` hardcodes `CAP_TERMS=512, CAP_CLAUSES=512, CAP_LITS=4096, CAP_LIN_VARS=64`; `OP_ANTI_TAUT` supports only `sub5 == 0` (premise satisfiability `w_sat`) and lacks violation-reachability witness `w_viol`; `L1244` returns `Val::Unset` for `TermNode::App` and `TermNode::AdtProj`. |
| **Wall 2 Blind Trust of Wall 1** | `tcb/gift-mk-src-za/src/lib.rs:34-70, 147-180`; `tcb/gift-mk-memir/src/lib.rs:70-77, 182-278`; `tcb/gift-mk-crypto-ct/src/lib.rs:79-134, 237-387`; `bin/gift-verifier/src/main.rs:221-275` | Gate 2 (`gift-mk-src-za`, `gift-mk-memir`) trusts Wall 1 booleans (`ZoneAPurityFlags`) and scalars (`stack_frame_bytes`, `cow_fallback_count`, `cfg_paths`, `reuse_tokens`) without independently re-parsing `source_bytes` or decoding `MEMIR1`. Gate 3 (`gift-mk-crypto-ct`) inspects abstract `CtInstr`/`EpilogueOp` enums and `in_gift_ct_section: bool` without inspecting machine-code bytes. `gift-verifier --verify-gfc3` runs only Gate 1; the 12 microkernels are only exercised with hardcoded structs in `--self-test`. |
| **Regex-Only `T0` vs `T2.5` Aeneas Blockers** | `scripts/verify_l25_tcb_equivalence.py:66-258`; `proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean:1-245`; `crates/gift-tcb-core/src/gfc3.rs:269, 359, 432, 549, 616-622, 741, 1238, 1254, 1308, 1315, 1485` | Current parity checks only 28 static wire constants via regex (`T0` constant parity, 0% function-body semantics). `gfc3.rs` blocks Charon/Aeneas `T2.5` extraction via `ExtCheckerFn` function pointer (`L269`), const-generic `read_bytes<const N>` (`L359`), capturing closures/iterator chains, `unreachable!()` (`L1485`), nested `Cursor<'a>` borrows, and 30+ bare `[i]` indexing sites. |
| **Assumed `ForwardSim`, Missing Cost Bisim, Utopia Box Point** | `BackendBisimulation.lean:138-204`; `Gift03_Mvs2aOwnershipPerceus.lean:147-181`; `Gift57_PerceusAndZoneCSoundness.lean:48-92`; `Gift59_ParetoOptimalityFoundations.lean:130-241`; `Gift64:137-143` | `BackendBisimulation` accepts `simElf`/`simWasm`/`simRust` as external parameters rather than constructing them; `stepCtInstr` emits constant `.aluStep` (making CT independence `rfl`) and misdefines `ctXor`/`ctOr`. `Gift03`/`Gift57` lack Calf phase-separated cost monads, AARA binomial potential (aligned with `smtlib.rs:1449-1547`), and multi-step FBIP zero-alloc cost bisimulation. `Gift59` defines `FeasibleUniverse` as an uncoupled Cartesian box where `giftOptimal` weakly dominates every feasible language (utopia tautology). |

## 2. Architectural Specification

### 2.1 Wall 1 vs. Wall 2 Isolation, `S1–S4` Evidence Ratchet & `+0 Wall 2 TCB` Industry Guarantee

Aligned with [Clean Spec §06](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) and [RFC-005](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md):

1. **Physical Dual-Wall Partition**: **Plane 1 (Wall 1)** comprises `12` untrusted compiler, solver, runtime, and ops crates (`0 TCB`, zero dependency edges into Wall 2). **Plane 2 (Wall 2)** comprises `15` physically isolated, zero-external-dependency crates (`#![forbid(unsafe_code)]`, `#![no_std]` for all 14 library crates, DAG depth `<= 2`): `crates/gift-tcb-core` (Bit `0`, out-degree `0`), `12` domain microkernels `tcb/gift-mk-*` (Bits `1..12`), `tcb/gift-verdict-mux`, and `bin/gift-verifier`.
2. **`S1–S4` Cross-Zone Seams & 5-Level Evidence Ratchet**: All verification verdicts compose along the bounded meet-semilattice $\bot = \mathbf{Unproved}\;(0) \prec \mathbf{Trust}\;(1) \prec \mathbf{Runtime}\;(2) \prec \mathbf{Dst}\;(3) \prec \mathbf{Proven}\;(4) = \top$ with `meet(a, b) = min(a, b)` (empty fold = `Unproved`), strictly orthogonal to `GateStatus ::= Passed(1) | Refuted(2) | Malformed(3) | Inconclusive(4)`. Across the canonical `S1–S4` cross-zone seams (`S1` Ingress `ZoneC -> ZoneB`, `S2` Validation `ZoneB -> ZoneA`, `S3` Effect Dispatch `ZoneB -> ZoneC-Safe`, `S4` Foreign Quarantine `ZoneC-Safe -> ZoneC-UnsafeFFI`), evidence ratchets monotonically downward on any unverified hop and may reach `Proven` **only** via a sealed Plane 2 Wall 2 `VerdictMux` receipt (`E-VER-EVIDENCE-LAUNDERING`, `E-VER-LAUNDER`, `E-TCB-SELF-CERT`).
3. **`+0 Wall 2 TCB` Across All 10 Computing Industries ([RFC-004](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md))**: Every industry architecture in `D01–D10` (Finance, Cloud/SaaS/CDC, Cryptography/LangSec, Embedded/RTIC, E-Commerce/Enterprise, Scientific/AI Tensors, Games/DSP, Healthcare/MedTech, Telecom/Storage, Local-First UI/DevTools) lowers strictly onto the frozen `GFC3-v1 Raw` format and the 12 microkernels covered by `mk_mask = 0x1FFF`. Domain libraries live in Zone A/B/C and add **`+0` Wall 2 crates**, **`+0` Wall 2 SLOC**, and **`+0` new `mk_mask` bits**.

### 2.2 Pillar 1: True GFC3-v1.1 Contract Lowering & Dual-Witness Anti-Tautology

1. **Typed Contract IR (`crates/gift-ir/src/module.rs`)**:

```rust
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum ContractKind { Always, Keep, Never }

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum ContractScope {
    ModuleInvariant,
    FunctionPre { fn_def_id: u64 },
    FunctionPost { fn_def_id: u64 },
    StateTransition { fn_def_id: u64 },
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct TypedContractDef {
    pub contract_id: u32,
    pub kind: ContractKind,
    pub scope: ContractScope,
    pub name: Option<String>,
    pub span_offset: u32,
    pub span_len: u32,
    pub expr_root: u32, // Index into UpqModule::vc_expr_arena
    pub bound_vars: Vec<(String, u32, TypeId)>,
    pub expr_src: String, // Diagnostic display only; MUST NOT be parsed for semantics
}
```

2. **WP/SP VC Generation & Proof-Producing Portfolio (`crates/gift-verify/src/{vc_gen,portfolio,gfc3_emit}.rs`)**:
   - `generate_module_vcs(module: &UpqModule) -> Result<Vec<VcObligation>, VcGenError>` MUST lower SSA basic blocks, branch guards, checked arithmetic, ADT projections, and linear conservation laws from `UpqFunctionArena` into premise clauses `P`, goal clauses `G`, and negated goal clauses `!G`.
   - `PortfolioConfig::forbid_unchecked_unsat` MUST default to `true` in production (`giftc verify`); `ProofCertificate::UncheckedExternalUnsat` MUST fail closed.
   - Tier 1 (`BuiltinDecisionEngine::ProofTrace`) and Tier 2 (`cvc5 --produce-proofs --proof-format-mode=alethe` verified by `carcara`) MUST translate losslessly into `Gfc3Emitter` steps (`RUP_ADD`, `FARKAS_I256`, `EQ_CHAIN`, `ADT_RULE`, `RES_CONS`).
   - Two distinct SAT queries MUST succeed before emitting a certificate:
     - `SAT(P)` yielding premise-satisfiability witness `w_sat` (blocks ex falso quodlibet vacuity when `P == false`).
     - `SAT(!G_ctx)` yielding violation-reachability witness `w_viol` (blocks trivial/tautological goals where `G == true`).

3. **GFC3-v1.1 Dual-Witness Protocol & External Workspace (`crates/gift-tcb-core/src/gfc3.rs`)**:
   - Header flag: `pub const GFC3_FLAG_REQ_DUAL_WITNESS: u16 = 0x0002;` (`GFC3_ALLOWED_FLAGS_MASK = 0x0003`, reserved bits `0xFFFC` MUST be zero).
   - Clause flag: `pub const CLAUSE_FLAG_IS_GOAL: u8 = 0x02;` (mutually exclusive with `CLAUSE_FLAG_IS_PREMISE = 0x01`; `0x00` denotes negated goal `!G`; `0x03` and `0xFC` rejected fail-closed).
   - `OP_ANTI_TAUT (0b100)` semantics:
     - `sub5 == 0` (`w_sat`): verifies assignment `sigma` satisfies every `CLAUSE_FLAG_IS_PREMISE` clause.
     - `sub5 == 1` (`w_viol`): verifies assignment `tau` violates at least one `CLAUSE_FLAG_IS_GOAL` clause while respecting type-domain constraints.
   - `exec_anti_taut` MUST evaluate `TermNode::AdtProj` via structural beta-reduction (`Val::AdtCtor` tag match + `field_idx < len`) and `TermNode::App` via an optional finite function-graph table `uf_entries: [(fn_id, arg_vals[], ret_val)]` checked for functional congruence.
   - Caller-provided `#![no_std]` zero-heap workspace `Gfc3Workspace<'w>` SHALL replace fixed `CAP_*` limits, providing `default_64k()` (embedded) and `standard_4m()` (`terms <= 16_384, clauses <= 16_384, lits <= 131_072, lin_vars <= 256`), plus per-obligation streaming proof units aggregated by Merkle root in `VerdictMux`.

### 2.3 Pillar 2: Physically Independent Wall 2 Four-Gate Re-Parsing (`mk_mask = 0x1FFF`)

All 12 Wall 2 microkernels and `gift-tcb-core` MUST reject Wall 1 summary booleans and operate solely on raw artifact bytes, partitioned cleanly across the four canonical `VerdictMux` gates (`0x0001 | 0x0006 | 0x1878 | 0x0780 == 0x1FFF`, reserved `0xE000 == 0`) and bound end-to-end by `CrossGateBinding` in `tcb/gift-verdict-mux`:

| Gate (`GateId`) | `allowed_mk_mask` | Owning Microkernels (`mk_mask` Bits `0..12`) | Sole Permitted Input (Raw Bytes) | Eliminated Wall 1 Lie Fields | Produced Commitments |
| :--- | :---: | :--- | :--- | :--- | :--- |
| **Gate 1 (`Gate1Gfc3`, `0x01`)** | `0x0001` | `gift-tcb-core` (Bit `0`) | `gfc3_bytes: &[u8]`, `src_sha256`, `canonical_vc_skeleton_sha256` | Unbound proofs, missing `w_sat`/`w_viol`, composite `RES_CONS` masks | `vc_sha256`, `cert_sha256`, `dual_witness_ok` (sole gate permitting non-zero `invoked_ext_mask` in `0x000F`) |
| **Gate 2 (`Gate2SrcMem`, `0x02`)** | `0x0006` | `gift-mk-src-za` (Bit `1`), `gift-mk-memir` (Bit `2`) | Raw Zone A UTF-8 `source_bytes: &[u8]` + raw `memir_bytes: &[u8]` (`MEMIR1`) | `ZoneAPurityFlags`, `inputs`/`outputs`, `termination_steps`, `cfg_paths`, `active_borrows`, `stack_frame_bytes`, `reuse_tokens`, `cow_fallback_count` | `src_sha256`, `canonical_vc_skeleton_sha256`, `ct_abi_taint_sha256`, `memir_sha256`, `verified_max_stack_bytes`, `verified_zero_cow` |
| **Gate 3 (`Gate3MachSec`, `0x04`)** | `0x1878` | `gift-mk-mach-{rv64,a64,x86,wasm}` (Bits `3..6`), `gift-mk-mpk-x86` (Bit `11`), `gift-mk-crypto-ct` (Bit `12`) | Final ELF64/Mach-O/Wasm binary image, `ct_abi_taint_sha256`, `memir_sha256` | `CtInstr`, `EpilogueOp`, `in_gift_ct_section`, `loads_secret`, `returns_secret` | `bin_sha256`, `ct_section_sha256`, `taint_fixpoint_digest` |
| **Gate 4 (`Gate4Domain`, `0x08`)** | `0x0780` | `gift-mk-epoch-lens` (Bit `7`), `gift-mk-gpu-spirv` (Bit `8`), `gift-mk-mmio-svd` (Bit `9`), `gift-mk-rtic-srp` (Bit `10`) | Raw lens/SPIR-V/SVD/SRP artifact bytes anchored to `gift.lock` | Unverified schema/GPU/MMIO/priority metadata | `domain_artifact_sha256`, per-kernel sealed receipt |

1. **Gate 2 — Source & MemIR (`tcb/gift-mk-src-za`, `tcb/gift-mk-memir`)**:
   - `gift-mk-src-za`: Independent `#![no_std]`, 0-dependency LL(1) lexer/parser over `source_bytes`. Rejects `alloc`/`Box`/`Vec`/Zone B-C effects, `port` calls, unguarded `/` or `%`, `panic`/`todo`/`unreachable`, and loops without termination rank. Extracts canonical VC skeleton and `Secret<T>` ABI taint mask directly from the parsed AST.
   - `gift-mk-memir`: Independent decoder for `MEMIR1` (`magic = "MEMIR1\0\0"`, `src_sha256[32]`, type layout table, function/block/instruction stream). Executes forward linear-register CFG fixpoint, PC-level NLL active-borrow bitmap, Kahn topological sort over the `Call` graph + bottom-up `maxStack(entry) <= 16_384`, and `DropRcCheck` -> `ReuseAlloc` dominance with zero `CowFallback` opcodes.
2. **Gate 3 — Machine Code & Constant-Time (`tcb/gift-mk-crypto-ct` + `gift-mk-mach-*` + `gift-mk-mpk-x86`)**: Parses physical ELF64/Mach-O/Wasm headers to locate `.text.gift_ct` section bounds and symbol entries. Runs a worklist taint fixpoint over `CtTaintState { reg_taint: u64, flags_taint: bool, stack_taint: [u64; 32] }` initialized from `ct_abi_taint_sha256`, enforcing `G-CT-1..4` (no secret-tainted branches/indirect jumps/memory base-or-index operands, constant-latency ALU whitelist, strict pre-`RET` epilogue scrubbing, and hardware `DIT`/`DOITM`/`Zkt` gate) symmetrically across x86-64, AArch64, RV64, and Wasm32.
3. **Wall 2 Production Entrypoint (`bin/gift-verifier/src/main.rs`)**: Adds `--verify-bundle <dir|bundle.gfb>` invoking Gates 1–4 in sequence and passing sealed `GateReport` receipts into `VerdictMux::strict_all_gates` (enforcing `r.mk_mask != 0 && (r.mk_mask & !r.gate.allowed_mk_mask()) == 0` and full-field `attestation_sha256`). Missing gates, reserved-bit violations (`0xE000` / `0xFFF0`), or hash mismatches MUST exit non-zero (`OverallVerdict::Rejected`).

### 2.4 Pillar 3: Charon/Aeneas -> Lean 4 `T2.5` Extraction of `gfc3_kernel.rs`

1. **Aeneas-Friendly Refactoring (`crates/gift-tcb-core/src/gfc3_kernel.rs`, `i256.rs`)**:
   - Split pure verification core `verify_gfc3_core` into `gfc3_kernel.rs` (zero `ExtCheckerFn` function pointers; external dispatch lives in `gfc3_ext.rs` via closed `enum ExtSlotDispatch`).
   - Replace all capturing closures and iterator adapters (`.iter().all()`, `.take()`, `read_child`) with explicit `while i < n` loops and named free functions.
   - Replace `read_bytes<const N>` with non-generic `read_bytes8` and `read_bytes32`.
   - Replace `Cursor<'a>` lifetime-nested struct with value offset `pos: &mut usize` + explicit `data: &[u8]`.
   - Replace all bare `[i]` indexing and `unreachable!()` (`L1485`) with explicit bounds checks returning `Err(Gfc3Error::CapacityExceeded | InvalidStepSub5(_))` (coordinated with [RFC-003](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) SEC-11).
2. **Mechanical Extraction & Refinement Pipeline**:
   - `charon cargo --crate gift-tcb-core --preset=aeneas --dest artifacts/llbc/gift_tcb_core.llbc`
   - `aeneas -backend lean -split-files -dest proofs/lean4/Gift/Extracted/ artifacts/llbc/gift_tcb_core.llbc`
   - Handwritten machine-checked bridge `proofs/lean4/Gift/Refinement/Gfc3L3Refinement.lean` importing `Gift.Extracted.Funs` and proving:
     - `i256_checked_add_sound` & `i256_checked_mul_sound` (`[u64; 4]` two's-complement homomorphism to `Int`)
     - `decode_encode_roundtrip` (`PrefixVarint4` bijection)
     - `exec_rup_l3_sound`, `exec_farkas_l3_sound`, `exec_anti_taut_dual_l3_sound`
     - Master `T2.5` theorem `rust_verify_gfc3_l3_sound`:
       `Funs.verify_gfc3_core input art = .ok v -> Gfc3Spec.ValidHeader input /\ Gfc3Spec.UnsatClauses (decodeInputClauses input) /\ (v.dualWitnessVerified -> NonVacuousAndNonTautological input)`
3. **Separating `T0` Constant Parity from `T2.5` Extraction (`scripts/verify_l3_aeneas_bridge.py`)**:
   - Re-extracts in CI and runs `git diff --exit-code proofs/lean4/Gift/Extracted/`, verifies `Gfc3L3Refinement.lean` imports `Gift.Extracted.Funs`, and runs `LEAN_ABORT_ON_PANIC=1 lake build && lake exe axiom-check` (strictly within the 3-axiom cap `[propext, Classical.choice, Quot.sound]`). Retains the 28-constant check strictly as a fast **`T0`** regression guard; **`T2.5`** status is granted **only** when Aeneas + `Gfc3L3Refinement.lean` pass.

### 2.5 Pillar 4: Calf/AARA/FBIP Cost Bisimulation, Concrete `BackendBisimulation` (`T3`), and `Gift59` Purification

1. **Calf Phase Separation, AARA Binomial Potential & Multi-Step FBIP (`Gift03`, `Gift57`)**:
   - Define `structure Cost3 where steps : Nat; allocs : Nat; peakStack : Nat` and `inductive Phase | extensional | intensional`.
   - Formalize `binom` and `evalPotential` isomorphic to `crates/gift-verify/src/smtlib.rs:1449-1547` (`AaraBinomialPotential`) and prove `aara_amortized_bound`: per-step `stepCost + Phi(s') <= Phi(s)` implies `sum(stepCost) <= Phi(s0) - Phi(sm) <= Phi(s0)`.
   - Upgrade `Gift57` to multi-step `execPureTrace` / `execPerceusTrace` and prove `fbip_zero_alloc_cost_bisim`: every multi-step trace satisfying Gate 2's `rc == 1` size/align reuse invariant is strongly value-bisimilar to pure functional execution with cumulative heap allocation cost strictly `0`.
2. **Concrete Small-Step Compiler Bisimulation (`BackendBisimulation.lean`)**:
   - Define concrete `UpqCoreProg`, `WasmCoreProg`, and `Rust0CoreProg` with deterministic small-step semantics (`DeterministicLts`), executable compilers `compileUpqToWasm` and `compileUpqToRust0`, and structurally constructed `upqToWasmForwardSim` / `upqToRust0ForwardSim` instances (no external `ForwardSim` hypothesis parameters).
   - Fix `ctXor`/`ctOr` to true bitwise operations (`BitVec 64` `^^^`/`|||`), upgrade `CtLeakEvent` to `{ alu(pc, opTag, latency), branch(pc, taken), memAccess(pc, addr) }`, and prove `ct_taint_free_trace_equiv` (non-interference of leakage traces for Gate 3 taint-free programs).
3. **Purifying `Gift59` (and `Gift60-64`) into a Coupled Trade-Off Manifold**:
   - Delete `giftOptimal` and `giftOptimal_weakly_dominates_all_feasible`.
   - Replace uncoupled box bounds with four cross-axis coupling inequalities in `FeasibleManifold P L`:
     1. **MDL Grammar-Corpus Hyperbolic Trade-off**: `grammarMdl L + corpusMdl L >= H_domain /\ (grammarMdl L < K_basis -> overloadCount L >= K_basis - grammarMdl L)`
     2. **Rice/Halting Coverage-Tax Trade-off** (anchored to `Gift41`): `autoProofCoverage L + decidableSafetyMargin L <= C_rice /\ (humanControlTax L = 0 -> mustEscalateOrBound L)`
     3. **Wall 2 TCB vs. Certificate Overhead Trade-off**: `wall2TcbSize L * proofOverheadFactor L >= K_check`
     4. **CAP/PACELC Consistency-Latency Trade-off** (anchored to `Gift42`): `strongConsistency L = true -> coordLatencyCost L >= delta_net \/ calmMonotonicOnly L = true`
   - Prove the anti-utopia sentinel theorem `no_utopia_point_in_coupled_manifold` (exhibiting two mutually non-dominating feasible points so no utopia point can exist) and `gift_on_nondegenerate_pareto_frontier` (proving any strict improvement on one axis forces a coupled degradation on another). Update `Gift64::g20_universal_global_pareto` to cite both theorems.

## 3. Ordered Implementation Plan (Exact Signatures & Dependency DAG)

Execution DAG: `Phase A (A1 -> A2 -> A3 || A4 -> A5)`, `Phase B (B1 || B2 || B3 -> B4)`, `Phase C (C1 -> C2 -> C3 -> C4)`, `Phase D (D1 || D2 || D3 || D4)` converge into the unified negative-test and `T2.5`/`T3` CI gate.

| Task | Target File | Exact Struct / Function / Theorem Signatures |
| :--- | :--- | :--- |
| **A1** | `crates/gift-ir/src/module.rs` | `ContractKind`, `ContractScope`, `TypedContractDef`, `UpqModule::typed_contracts: Vec<TypedContractDef>`, `VcExprArena` |
| **A2** | `crates/gift-verify/src/vc_gen.rs` *(new)* | `pub fn generate_module_vcs(module: &UpqModule) -> Result<Vec<VcObligation>, VcGenError>`, `pub fn lower_fn_to_premises(arena: &UpqFunctionArena, ...) -> Vec<Term>` |
| **A3** | `crates/gift-verify/src/{portfolio,smtlib}.rs` | `PortfolioConfig::forbid_unchecked_unsat: bool`, `translate_builtin_trace_to_gfc3`, `parse_carcara_alethe_to_gfc3` |
| **A4** | `crates/gift-tcb-core/src/gfc3.rs`, `crates/gift-verify/src/gfc3_emit.rs` | `GFC3_FLAG_REQ_DUAL_WITNESS = 0x0002`, `CLAUSE_FLAG_IS_GOAL = 0x02`, `State::exec_anti_taut(..., sub5: u8, ...)`, `Gfc3Workspace<'w>` |
| **A5** | `bin/giftc/src/main.rs`, `crates/gift-verify/src/gfc3_emit.rs` | Rewrite `verify_module` and `verify_module_contracts_and_emit_gfc3`; delete `L709-795` tautology and `L1448` fake `add_refutation_pair` |
| **B1** | `tcb/gift-mk-src-za/src/lib.rs` | Delete `ZoneAPurityFlags`; add `pub fn verify_zone_a_source(source_bytes: &[u8]) -> ZoneAVerdict`, `ZaLexer`, `ZaParser`, `check_purity_and_totality`, `extract_vc_skeleton_and_ct_abi` (Gate 2, Bit `1`) |
| **B2** | `tcb/gift-mk-memir/src/lib.rs` | Delete scalar `MemIrCertificate`; add `pub fn verify_memir_bytes(memir_bytes: &[u8], expected_src_sha256: &[u8; 32]) -> MemIrVerdict`, `decode_memir1`, `check_linear_cfg_fixpoint`, `check_nll_borrows`, `compute_dag_max_stack`, `check_perceus_reuse_dom` (Gate 2, Bit `2`) |
| **B3** | `tcb/gift-mk-crypto-ct/src/lib.rs`, `tcb/gift-mk-mach-*/src/lib.rs` | Delete `CtInstr`/`EpilogueOp`/`in_gift_ct_section`; add `pub fn verify_ct_binary(image: &[u8], arch: TargetArch, ct_abi_taint_sha256: &[u8; 32], abi_table: &[CtAbiEntry]) -> Result<CtVerdict, CtViolation>`, `CtTaintState` (Gate 3, Bits `3..6, 11..12`) |
| **B4** | `tcb/gift-verdict-mux/src/lib.rs`, `bin/gift-verifier/src/main.rs` | `CrossGateBinding`, `VerdictMux::strict_all_gates` (`mk_mask = 0x1FFF`), `gift-verifier --verify-bundle <dir>` |
| **C1** | `crates/gift-tcb-core/src/gfc3_kernel.rs` *(new)* & `i256.rs` | `pub fn verify_gfc3_core(input: &[u8], artifact_sha256: &[u8; 32], ws: &mut Gfc3Workspace) -> Result<Gfc3Verdict, Gfc3Error>` (zero Aeneas blockers) |
| **C2** | `proofs/lean4/Gift/Extracted/{Types,Funs}.lean` *(generated)* | Charon + Aeneas generated `Funs.{verify_gfc3_core, decode_prefix_varint4, exec_rup, exec_farkas, exec_anti_taut, i256_checked_add, i256_checked_mul}` |
| **C3** | `proofs/lean4/Gift/Refinement/Gfc3L3Refinement.lean` *(new)* | `i256_checked_add_sound`, `i256_checked_mul_sound`, `exec_rup_l3_sound`, `exec_farkas_l3_sound`, `exec_anti_taut_dual_l3_sound`, `rust_verify_gfc3_l3_sound` |
| **C4** | `scripts/verify_l3_aeneas_bridge.py` *(new)* | `verify_llbc_freshness()`, `verify_extracted_lean_diff()`, `verify_axiom_check_clean()` |
| **D1** | `proofs/lean4/Gift/Core/Gift03_Mvs2aOwnershipPerceus.lean` | `Cost3`, `Phase`, `binom`, `evalPotential`, `aara_amortized_bound`, `perceus_calf_extensional_bisim`, `perceus_fbip_cost_refinement` |
| **D2** | `proofs/lean4/Gift/Core/Gift57_PerceusAndZoneCSoundness.lean` | `CostTrace`, `execPureTrace`, `execPerceusTrace`, `CostBisim`, `fbip_zero_alloc_cost_bisim`, `aara_potential_matches_perceus_reuse` |
| **D3** | `proofs/lean4/Gift/Refinement/BackendBisimulation.lean` | `UpqCoreInstr`, `compileUpqToWasm`, `compileUpqToRust0`, `upqToWasmForwardSim`, `upqToRust0ForwardSim`, `concrete_multi_target_bisim`, `ct_taint_free_trace_equiv` |
| **D4** | `proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean`, `Gift60-64` | Delete `giftOptimal`; add `CouplingParams`, `FeasibleManifold`, `no_utopia_point_in_coupled_manifold`, `gift_on_nondegenerate_pareto_frontier`; update `Gift64::g20_universal_global_pareto` |

## 4. Acceptance Criteria & Adversarial Verification Gates

| Gate ID | Verification Target | Adversarial / Regression Test | Mandatory Pass Criterion |
| :--- | :--- | :--- | :--- |
| **V01** | `GAP-V3-01` Closure | Feed `.gift` fixtures with (a) contradictory premises `always x > 5 && x < 2`, (b) trivial tautology `keep 1 + 1 == 2`, (c) false invariant `keep balance >= 0` on debit without guard | All three fail closed under `giftc verify` (`ExitCode != 0`); valid guarded contract emits `.gfc3` accepted by `gift-verifier` and rejected on any 1-bit flip. |
| **V02** | Gate 2 Source Independence (`Bit 1`) | Pass Zone A source containing `alloc` or unguarded `/` with forged metadata | `gift-mk-src-za::verify_zone_a_source` rejects solely from `source_bytes`. |
| **V03** | Gate 2 MemIR Independence (`Bit 2`) | Pass `MEMIR1` stream with recursive cycle, stack depth `> 16_384`, double-consumed `ReuseToken`, or `CowFallback` | `gift-mk-memir::verify_memir_bytes` rejects 100% of violations. |
| **V04** | Gate 3 Machine-Code CT (`Bits 3..6, 11..12`) | Pass compiled `.text.gift_ct` binary with secret-tainted `Jcc`, secret SIB index, `IDIV`, or missing epilogue scrub | `gift-mk-crypto-ct::verify_ct_binary` rejects 100%; clean CT binary passes `VerdictMux::strict_all_gates`. |
| **V05** | Cross-Gate `0x1FFF` Binding | Supply valid Gate 1/2 receipts for Artifact A and valid Gate 3 receipt for Artifact B (or set any reserved bit in `0xE000`/`0xFFF0`) to `gift-verifier --verify-bundle` | `OverallVerdict::Rejected` (`ExitCode != 0`). |
| **V06** | Charon/Aeneas `T2.5` Zero-Drift | Run `scripts/verify_l3_aeneas_bridge.py` in pinned Charon/Aeneas container | `git diff --exit-code proofs/lean4/Gift/Extracted/` exits 0; `LEAN_ABORT_ON_PANIC=1 lake build && lake exe axiom-check` reports 0 `sorry`, 0 `admit`, 0 custom `axiom`, 0 `unsafe`, 0 `partial`, 0 `native_decide`. |
| **V07** | TCB Hygiene & SLOC | Run `cargo fmt --all -- --check` followed by `check_tcb_sloc.py` | `#![no_std]`, `#![forbid(unsafe_code)]`, 0 external deps, and post-`rustfmt` Wall 2 SLOC ceilings (`gift-tcb-core <= 2,000`, `gift-verdict-mux <= 220`, `gift-verifier <= 400`, each `gift-mk-*` within its constitutional ceiling) all pass. |

## 5. Proof-Tier Honesty Boundary

Until Phases A, B, C, and D all pass gates `V01..V07`, documentation MUST NOT claim `T2.5` extracted TCB refinement, `T3` certified codegen, or full Wall 2 independence. Upon completion, `T2.5` status applies specifically to `crates/gift-tcb-core/src/{gfc3_kernel.rs, i256.rs}`; all non-extracted compiler and runtime crates MUST continue to be reported honestly at their verified tier (`T0` / `T1` / `T2`).
