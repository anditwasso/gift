> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md)

# Gift Self-Hosting, Fuel-Bounded Termination, and Trust-Boundary Strategy

> This architectural specification codifies Gift's first-principles position on non-Turing-complete Zone A compilation, fuel-bounded termination, why full Wall 1 (`giftc`) self-hosting is rejected, how the 3-binary toolchain and 6-layer runtime stack maintain strict privilege separation, and how Wall 1 (Rust + Anti-NIH industrial wheels) and Wall 2 (zero-dependency Rust TCB) evolve across unified `T0`–`T3` proof tiers. For live SLOC and binary footprints, see [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology) and [`BENCHMARKS.md`](../../BENCHMARKS.md).

**ID**: `GIFT-ARCH-BOOTSTRAP-TRUST-STRATEGY-2026` · **Version**: `v0.3.0` · **Layer**: Engineering Architecture Specification (`docs/architecture/`) · **Vocabulary**: RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY`).

**Cross-References**: Trust boundary, SLOC budgets & security ([`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md), [`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md), [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)); 4-tier wheel quarantine & backend architecture ([`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md)); 10-industry zero-keyword domain architectures (`D01`–`D10`, [`docs/domains/README.md`](../domains/README.md)); live crate topology & verified footprints ([`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology), [`BENCHMARKS.md`](../../BENCHMARKS.md)); formal proof matrix & open gaps ([`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md), [`OPEN_GAPS.md`](../../OPEN_GAPS.md)); `T2.5` Rust-to-Lean equivalence bridge ([`TcbRustEquivalence.lean`](../../proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean), [`verify_l25_tcb_equivalence.py`](../../scripts/verify_l25_tcb_equivalence.py)); Permanent Rust `giftc` non-self-hosting decision ([`ADR-078`](../adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md)); Language Expressiveness, Stage-0 Determinism & 4-Target Execution Parity Reference Suite ([`compiler/README.md`](../../compiler/README.md), [`compiler/bootstrap_driver.gift`](../../compiler/bootstrap_driver.gift)).

## 1. Why Compiler Passes Do Not Require Unbounded Turing Completeness

A recurring misconception in systems language design is that a language must allow arbitrary unbounded loops in its core tier in order to express compiler passes or verify programs. First-principles compiler theory demonstrates the opposite:

1. **Finite-Input Structural & Bounded Passes**: Every core front-end, verification, and IR transformation operates over a finite, immutable input artifact (source byte slice, AST, SSA arena, or proof certificate):
   - **Lexical scanning** (`compiler/zone_a/lexer.gift`) is a finite-state transducer running in strict $O(n)$ steps over input bytes.
   - **LL(1) parsing** (`compiler/zone_a/parser.gift`, `k = 1`, nesting depth `<= 64`) is structurally bounded by token count and grammar depth.
   - **Type unification, linear MemIR loan checking, and effect-row discharge** (`compiler/zone_b/{typeck,memir,effect}.gift`) operate over finite symbol tables, finite basic blocks, and finite effect rows.
   - **SSA construction, dominance, and `GFC3-v1` certificate checking** (`cytron_ssa`, `compiler/zone_a/tcb_check.gift`, `gift-tcb-core`) traverse finite graphs or linear proof streams with deterministic step bounds.
2. **The CompCert Precedent**: CompCert (Leroy et al.) proved at industrial scale that an optimizing C compiler (front-end, RTL/SSA optimizations, register allocation validation, and multi-target machine emission) can be written almost entirely inside Coq's **non-Turing-complete**, total Gallina language. Structurally decreasing passes terminate by construction; non-structural fixpoint iterations (such as dataflow analysis) accept an explicit decreasing fuel counter; and OS I/O, CLI orchestration, and untrusted heuristic pre-passes live in a thin host shell.
3. **Gift's 3-Zone Separation (`Zone C -> Zone B -> Zone A`) and 6-Layer Runtime Stack**: Gift enforces the same architectural boundary across both language semantics and the 6-layer acyclic runtime stack ([`SECURITY_AND_THREAT_MODEL.md §2`](../reference/SECURITY_AND_THREAT_MODEL.md)):
   - **Zone A (`core_m0`)**: Pure, total, non-Turing-complete kernel (`0` heap allocation, `0` `port`/FFI, `0` `unsafe`). Hosts deterministic state machines, lexical/syntax predictors, and `GFC3-v1` step validation.
   - **Zone B (`dist_m2`)**: Managed, deterministic analysis and fuel-bounded fixpoint passes (structural type checking, MemIR loan balance, effect-row discharge, IR optimization) with no direct OS or FFI access.
   - **Zone C (`app_host`)**: Host boundary owning OS I/O, filesystem/network/LSP transport, heuristic search orchestration, and audited external runtime wheels—exposed across the 6-layer runtime stack (L0 quarantined `gift-secret-mem`/`gift-ffi-bridge` -> L1 single-owner resource kernel -> L2 `OsKernelHost` 13-bit capability sandbox -> L3 `StdHostBridge` -> L4 `UpqVm` & `NativeHostRuntime` -> L5 `TestOnly` DST/Jepsen harnesses).

Dependencies **MUST** flow strictly downward (`Zone C -> Zone B -> Zone A`). Placing I/O and heuristic search in Zone B/C keeps Zone A total, decidable, and trivially auditable across all ten industry domains ([`docs/domains/README.md`](../domains/README.md)).

## 2. Fuel-Bounded Termination (`fuel`)

Where an algorithm involves open-ended search, cooperative multitasking, or fixpoint iteration whose termination is not statically guaranteed by structural recursion, Gift replaces unbounded loops with **fuel-bounded execution**.

### 2.1 Formal Definition

`fuel` is an explicit, strictly monotonically decreasing step budget ($f \in \mathbb{N}$, represented as `u64` at runtime) passed into every potentially non-terminating evaluation or search state—directly analogous to **Wasmtime fuel** and **EVM gas**:

```text
Step : (State, fuel: u64) ->
  | Done(Value, fuel_rem)                where fuel_rem <= fuel
  | Yield(State', fuel - cost)           where cost >= 1 and fuel >= cost
  | Cancel(FuelExhausted { budget })     when  fuel < cost
```

- **Strict Monotonicity**: Every elementary transition consumes a deterministic cost $c \ge 1$, guaranteeing termination in at most $\lfloor \text{budget} / c_{\min} \rfloor$ steps.
- **Deterministic Fail-Closed Outcome**: Exhausting `fuel` **MUST NOT** hang, panic unsafely, or produce non-deterministic wall-clock timeouts. It transitions deterministically into `Cancel(FuelExhausted)` (or an explicit solver-exhaustion diagnostic), preserving bit-exact reproducibility across machines and targets.

### 2.2 Enforcement Across Gift Engines

| Engine / Subsystem | Crate / Location | Fuel Mechanism & Deterministic Exhaustion Behavior |
| :--- | :--- | :--- |
| **`UpqVm` Reference VM** | [`crates/gift-runtime`](../../crates/gift-runtime/src/vm.rs) | Incremental `VmStepper` bounds differential evaluation (`giftc build --verify-diff`) and execution loops; arithmetic faults (`0x0010..0x0015`) map to non-retryable `Outcome4::Halt`. |
| **`StructuredScheduler` & `c_abi` / `StdHostBridge`** | [`crates/gift-runtime`](../../crates/gift-runtime/src/) | Cooperative deterministic async tasks execute under host-metered `fuel_budget`; exhaustion emits `TaskOutcome::Cancel(CancelReason::FuelExhausted { budget })`. L2–L4 capability policies and L0 `gift-ffi-bridge` enforce fail-closed gating across native/Cranelift, Rust-0, and Wasm host calls. |
| **`decide` SMT / Proof Search** | [`crates/gift-verify`](../../crates/gift-verify/) · [`diag.rs`](../../crates/gift-ir/src/diag.rs) | Bounds solver search steps; exhaustion emits diagnostic `E-DECIDE-FUEL-EXHAUSTED` rather than stalling on undecidable arithmetic (`QF_NIA`). |
| **E-Graph & Octagon CEGAR** | [`crates/gift-ir`](../../crates/gift-ir/) · [`range_cert.rs`](../../crates/gift-verify/src/range_cert.rs) | Stage 4 UW PLSE `egg` equality saturation runs under fixed iteration/node fuel; local CEGAR packed-octagon refinement is capped at `DEFAULT_OCTAGON_FUEL = 4_096` (max `24` variables) and fails closed to sound scalar intervals. |

## 3. Why Full Wall 1 (`giftc`) Self-Hosting Is Explicitly Rejected as Anti-Architectural

Gift **explicitly rejects** the traditional vanity milestone of rewriting the entire production compiler (`giftc` and all Wall 1 crates) in Gift itself. Two first-principles reasons govern this decision:

1. **Direct Violation of the 4-Tier Anti-NIH Wheel Quarantine**:
   - Wall 1 achieves industrial codegen, optimization, and IDE quality by standing on audited ecosystem wheels behind feature gates ([`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md §5`](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md#5-tier-2--tier-3-full-anti-nih-industrial-wheel-stack-enabled-by-default)): Bytecode Alliance Cranelift (`cranelift-{codegen,frontend,module,object}`, `ISLE`, `regalloc2`, `target-lexicon`, `object`)—including **Cranelift AOT native executable emission** (`--target cranelift-exe`) alongside `elf64`, `macho64`, `pe64`, `wasm`, `rust0`, and `UpqVm`—`wasm-encoder` + `wasmparser`, UW PLSE `egg`, `blake3`, `lsp-types`, `serde`/`serde_json`/`toml`, `clap`, and `miette`, plus `rustc -C opt-level=3` (LLVM) via Lane 2B (`giftc eject` / `--target rust0`).
   - Re-implementing instruction selection, SSA register allocation, Wasm binary encoding, equality saturation, BLAKE3, and LSP protocol plumbing in Gift would burn years of maintenance budget, degrade code quality, and directly violate Gift's Anti-NIH discipline.
2. **Ken Thompson's *Reflections on Trusting Trust* (1984)**:
   - Self-hosting proves **zero formal soundness and zero security**. As Thompson demonstrated, a compromised or miscompiling Stage-0 compiler binary can silently inject the same defect into Stage-1 and Stage-2 outputs while passing a bit-exact fixed-point bootstrap check (`sha256(Stage-1) == sha256(Stage-2)`).
   - Real trust comes from **independent verification** (Wall 2 `gift-verifier`), **6-Way Diverse Double-Compiling (DDC)** (`gift-ops ddc`), differential execution (`--verify-diff`), and machine-checked formal proofs—never from circular self-compilation.

**Normative 3-Binary Policy**: Wall 1 splits cleanly into `giftc` (authoring, compilation, local execution/testing, LSP/MCP, local `pkg`) and `gift-ops` (6-way DDC, sysroot, SBOM, GDPR PITR, SRE probes, `GFTREC01` replay), while Wall 2 remains the air-gapped `gift-verifier` binary.

## 4. Zone A / Wall 2 vs. Hand-Written Zero-Dep Rust TCB Trade-off Analysis

A subtler architectural question is whether **Wall 2 (the air-gapped TCB verifier)** should be written in pure Zone A Gift or maintained as hand-written, zero-dependency, `#![no_std]`, `#![forbid(unsafe_code)]` Rust. The trade-offs are explicit:

| Dimension | Hand-Written Zero-Dep Rust Wall 2 TCB (Current SSOT) | Zone A Gift-Authored Wall 2 Verifier (Hypothetical) |
| :--- | :--- | :--- |
| **Formal Purity & Termination** | Relies on `#![no_std]`, `#![forbid(unsafe_code)]`, `just dag` (`0` external crates), `scripts/check_tcb_sloc.py` (`just sloc`), zero inline `#[cfg(test)]` lines in `src/`, and disciplined bounded loops; Rust itself permits unbounded loops if unguarded. | Enforces totality, zero-heap, zero-`port`, and bounded execution by language construction (Zone A `core_m0` guarantees). |
| **Zero-Drift Alignment with Lean 4 (`T0` / `T1` / `T2.5`)** | **`T1` abstract models + `T2` wire refinement + `T0`/`T2.5` [`TcbRustEquivalence.lean`](../../proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean)**: **96** `.lean` files, **27,697** audited declarations (`lake exe axiom-check`), and **28/28** wire constants, opcodes, bitmasks, and domain-separation tags mechanically cross-checked against `crates/gift-tcb-core/src/gfc3.rs` and `tcb/gift-verdict-mux/src/lib.rs` via [`verify_l25_tcb_equivalence.py`](../../scripts/verify_l25_tcb_equivalence.py). Full **`T3` Charon/Aeneas** Rust-to-Lean functional extraction remains open. | Smaller semantic distance to Lean 4's pure functional core, making future direct extraction or correspondence simpler—*if* the Gift-to-machine compiler is trusted. |
| **Performance & Binary Footprint** | Compiled directly by independent host `rustc` with zero runtime overhead; constitutional ceilings (`<= 2,000` core, `<= 220` mux, `<= 400` verifier, `<= 450` per microkernel) are audited by [`check_tcb_sloc.py`](../../scripts/check_tcb_sloc.py) and projected live in [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology). | Would depend on Gift's own codegen backend (Tier 1, Cranelift, or Rust-0 ejection) to reach native code, adding an indirection layer before matching host `rustc` auditability. |
| **Bootstrap & Wall 1 / Wall 2 Independence** | **Strictly independent of `giftc`**: zero dependency edges from Wall 1 into Wall 2 (`just dag`), eliminating circular trust between compiler and verifier. | **Breaks independence** unless compiled by an already-certified Stage-0 compiler or checked by an external translation validator—reintroducing the Trusting Trust loop. |

### 4.1 Role of `compiler/zone_{a,b,c}/*.gift`, `compiler/bootstrap_driver.gift`, and `examples/v1_showcase/`

Gift maintains a complete 10-file 3-Zone Gift compiler core (`compiler/zone_a/{lexer,parser,tcb_check}.gift`, `compiler/zone_b/{typeck,memir,effect}.gift`, `compiler/zone_c/{codegen,runtime,ops}.gift`) unified by [`compiler/bootstrap_driver.gift`](../../compiler/bootstrap_driver.gift), **not** to replace `giftc` or compromise Wall 2 independence, but as an **executable dogfooding and multi-target differential oracle** (`scripts/verify_bootstrap.py`), complemented by the **7-app** live showcase suite in `examples/v1_showcase/` (including [`07_full_stack_runtime_app.gift`](../../examples/v1_showcase/07_full_stack_runtime_app.gift)):

- **Language Dogfooding**: Exercises Gift's 3-Zone stratification (`core_m0` / `dist_m2` / `app_host`), `I64` total arithmetic, wire-tagged structs, exhaustive `match`, and fuel accounting on realistic compiler and runtime pipelines.
- **Multi-Target Differential Oracle**: Compiles and executes `compiler/bootstrap_driver.gift` across `elf64`, `rust0`, Node `wasm`, and `UpqVm` (`108`), while `scripts/verify_cross_target_live.py` verifies `examples/v1_showcase/01..07` across Cranelift AOT (`--target cranelift-exe`), `elf64`, `macho64`, `pe64`, `wasm`, `rust0`, and `GFC3`.
- **Bit-Exact Reproducibility Gate**: Verifies **Pass 1 == Pass 2 SHA-256** determinism across emitted `elf64`, `wasm`, `gfc3`, and `rust0` artifacts, catching non-deterministic `HashMap` iteration or host-environment leaks immediately.

## 5. Long-Term Path: Unified `T0`–`T2.5` Today, `T3` Mechanical Assurance Tomorrow

Gift's trust-boundary roadmap separates pragmatic compiler engineering from formal assurance evolution using the unified **`T0`–`T3` Proof-Tier Ladder**:

1. **Wall 1 (Permanent Architecture — Untrusted Industrial Host)**:
   - Keep Wall 1 (`giftc` and `gift-ops`) in **Rust + audited industrial wheels** (`cranelift-*`, `wasm-encoder`/`wasmparser`, `egg`, `blake3`, `lsp-types`, `clap`, `miette`, plus Lane 2B `giftc eject` -> `rustc`/LLVM), backed by the 6-layer `gift-runtime` stack.
   - Never elevate Wall 1 outputs above `EvidenceLevel::Trust` without independent verification; expand cross-backend differential coverage (`GAP-V3-03`) and `UpqVm` `--verify-diff` checks.
2. **Wall 2 (Current `T0` + `T1` + `T2` + `T2.5` Closure & Hygiene Gates)**:
   - Preserve strictly `0` external crates, `#![no_std]` libraries, `#![forbid(unsafe_code)]`, `0` inline `#[cfg(test)]` lines in `src/`, and hard SLOC budgets (`<= 2,000` core, `<= 220` mux, `<= 400` verifier, `<= 450` per microkernel) audited by `just dag` and [`scripts/check_tcb_sloc.py`](../../scripts/check_tcb_sloc.py) (`just sloc`).
   - Maintain **`T0` / `T2.5` Rust-to-Lean TCB Cross-Equivalence** ([`TcbRustEquivalence.lean`](../../proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean) + [`scripts/verify_l25_tcb_equivalence.py`](../../scripts/verify_l25_tcb_equivalence.py)): **96** `.lean` files, **27,697** audited declarations (`lake exe axiom-check`), and **28/28** wire constants, opcodes, bitmasks, and domain-separation tags mechanically cross-checked between Lean 4 and Rust (`gfc3.rs`, `gift-verdict-mux`).
3. **Wall 2 (Long-Term `T3` Evolution — Charon/Aeneas Extraction & Translation Validation)**:
   - **Honest `T2.5` vs. `T3` Distinction**: `T2.5` proves bit-exact constant, opcode, bitmask, and domain-tag identity plus key predicate theorems between Lean 4 and the Rust TCB; it does **not** mechanically extract or prove functional bisimulation of the full Rust TCB control flow.
   - Evolve Wall 2 from **`T0`–`T2.5`** toward **`T3` machine-checked refinement** as Rust-to-Lean functional translation tooling (**Charon/Aeneas**-class pipelines) matures:
     - **Path A (Verified Safe-Rust TCB via Charon/Aeneas)**: Mechanically translate the `#![no_std]`, `#![forbid(unsafe_code)]` Rust Wall 2 crates into Lean 4 and discharge full functional refinement against the `T1`/`T2` formal specifications (`proofs/lean4/`).
     - **Path B (Translation Validation & Extraction)**: Extract certified certificate checkers from Lean 4 or pair untrusted Wall 1 codegen with formally verified translation validators, closing the `T3` bisimulation gap without sacrificing Wall 1's Anti-NIH industrial performance or Wall 2's air-gapped simplicity.
