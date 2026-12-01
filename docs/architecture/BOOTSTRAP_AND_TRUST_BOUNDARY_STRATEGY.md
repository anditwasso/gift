# Gift Self-Hosting, Fuel-Bounded Termination, and Trust-Boundary Strategy

> This architectural decision record codifies Gift's first-principles position on non-Turing-complete Zone A compilation, fuel-bounded termination, why full Wall 1 (`giftc`) self-hosting is rejected, and how Wall 1 (Rust + Anti-NIH industrial wheels) and Wall 2 (zero-dependency Rust TCB) evolve from L1+L2+L2.5 toward L3 assurance. For live SLOC and binary footprints, see [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology) and [`BENCHMARKS.md`](../../BENCHMARKS.md).

- **Document ID**: `GIFT-ARCH-BOOTSTRAP-TRUST-STRATEGY-2026` · **Version**: `v0.3.0` (Wave 31–33)
- **Architecture Layer**: Engineering Architecture Specification (`docs/architecture/`)
- **Normative Vocabulary**: RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY`)
- **Authoritative Cross-References**:
  - Trust boundary, SLOC budgets & assurance tiers: [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)
  - Dual-lane Anti-NIH industrial wheel stack: [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md)
  - Live crate topology & verified footprints (SSOT): [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology) · [`BENCHMARKS.md`](../../BENCHMARKS.md)
  - Formal proof matrix & open gaps: [`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md)
  - L2.5 Rust-to-Lean equivalence bridge: [`TcbRustEquivalence.lean`](../../proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean) · [`verify_l25_tcb_equivalence.py`](../../scripts/verify_l25_tcb_equivalence.py)
  - Gift bootstrap modules & differential driver: [`compiler/README.md`](../../compiler/README.md) · [`compiler/bootstrap_driver.gift`](../../compiler/bootstrap_driver.gift)

---

## 1. Why Compiler Passes Do Not Require Unbounded Turing Completeness

A recurring misconception in systems language design is that a language must allow arbitrary unbounded loops in its core tier in order to express compiler passes or verify programs. First-principles compiler theory demonstrates the opposite:

1. **Finite-Input Structural & Bounded Passes**: Every core front-end, verification, and IR transformation operates over a finite, immutable input artifact (source byte slice, AST, SSA arena, or proof certificate):
   - **Lexical scanning** (`compiler/zone_a/lexer.gift`) is a finite-state transducer running in strict $O(n)$ steps over input bytes.
   - **LL(1) parsing** (`compiler/zone_a/parser.gift`, `k = 1`, nesting depth `<= 64`) is structurally bounded by token count and grammar depth.
   - **Type unification, linear MemIR loan checking, and effect-row discharge** (`compiler/zone_b/{typeck,memir,effect}.gift`) operate over finite symbol tables, finite basic blocks, and finite effect rows.
   - **SSA construction, dominance, and `GFC3-v1` certificate checking** (`cytron_ssa`, `compiler/zone_a/tcb_check.gift`, `gift-tcb-core`) traverse finite graphs or linear proof streams with deterministic step bounds.
2. **The CompCert Precedent**: CompCert (Leroy et al.) proved at industrial scale that an optimizing C compiler (front-end, RTL/SSA optimizations, register allocation validation, and multi-target machine emission) can be written almost entirely inside Coq's **non-Turing-complete**, total Gallina language. Structurally decreasing passes terminate by construction; non-structural fixpoint iterations (such as dataflow analysis) accept an explicit decreasing fuel counter; and OS I/O, CLI orchestration, and untrusted heuristic pre-passes live in a thin host shell.
3. **Gift's 3-Zone Separation (`Zone C -> Zone B -> Zone A`)**: Gift enforces the same architectural boundary directly in the language and compiler topology:
   - **Zone A (`core_m0`)**: Pure, total, non-Turing-complete kernel (`0` heap allocation, `0` `port`/FFI, `0` `unsafe`). Hosts deterministic state machines, lexical/syntax predictors, and `GFC3-v1` step validation.
   - **Zone B (`dist_m2`)**: Managed, deterministic analysis and fuel-bounded fixpoint passes (structural type checking, MemIR loan balance, effect-row discharge, IR optimization) with no direct OS or FFI access.
   - **Zone C (`app_host`)**: Host boundary owning OS I/O, filesystem/network/LSP transport, heuristic search orchestration, and audited external runtime wheels—exposed to native (`cranelift-exe`, `elf64`, `macho64`, `pe64`), `rust0`, and `wasm` targets via `gift-runtime`'s `#![forbid(unsafe_code)]` `#[repr(C)]` [`c_abi`](../../crates/gift-runtime/src/c_abi.rs) (`NativeHostAbi` / `NativeHostRuntime`) and [`StdHostBridge`](../../crates/gift-runtime/src/std_host_bridge.rs).

Dependencies **MUST** flow strictly downward (`Zone C -> Zone B -> Zone A`). Placing I/O and heuristic search in Zone B/C keeps Zone A total, decidable, and trivially auditable.

---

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
| **`UpqVm` Reference VM** | [`crates/gift-ir`](../../crates/gift-ir/) | Bounds differential evaluation (`giftc build --verify-diff`) and constant-folding loops so pathological IR terminates deterministically instead of hanging the compiler. |
| **`StructuredScheduler` & `c_abi` / `StdHostBridge`** | [`crates/gift-runtime`](../../crates/gift-runtime/src/) | Cooperative deterministic async tasks execute under `fuel_budget`; exhaustion emits `StepResult::FuelExhausted` -> `TaskOutcome::Cancel(CancelReason::FuelExhausted { budget })`. Safe `#![forbid(unsafe_code)]` `#[repr(C)]` [`c_abi`](../../crates/gift-runtime/src/c_abi.rs) and [`StdHostBridge`](../../crates/gift-runtime/src/std_host_bridge.rs) enforce fail-closed capability gating across native/Cranelift, Rust-0, and Wasm host calls. |
| **`decide` SMT / Proof Search** | [`crates/gift-verify`](../../crates/gift-verify/) · [`diag.rs`](../../crates/gift-ir/src/diag.rs) | Bounds solver search steps; exhaustion emits diagnostic `E-DECIDE-FUEL-EXHAUSTED` rather than stalling on undecidable arithmetic (`QF_NIA`). |
| **E-Graph & Octagon CEGAR** | [`crates/gift-ir`](../../crates/gift-ir/) · [`range_cert.rs`](../../crates/gift-verify/src/range_cert.rs) | Stage 4 UW PLSE `egg` equality saturation runs under fixed iteration/node fuel; local CEGAR packed-octagon refinement is capped at `DEFAULT_OCTAGON_FUEL = 4_096` (max `24` variables) and fails closed to sound scalar intervals. |

---

## 3. Why Full Wall 1 (`giftc`) Self-Hosting Is Explicitly Rejected as Anti-Architectural

Gift **explicitly rejects** the traditional vanity milestone of rewriting the entire production compiler (`giftc` and all Wall 1 crates) in Gift itself. Two first-principles reasons govern this decision:

1. **Direct Violation of the Anti-NIH Constitution**:
   - Wall 1 achieves industrial codegen, optimization, and IDE quality by standing on audited ecosystem wheels behind feature gates ([`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md §5`](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md#5-tier-2-wave-22-full-anti-nih-industrial-wheel-stack-enabled-by-default)): Bytecode Alliance Cranelift (`cranelift-{codegen,frontend,module,object}`, `ISLE`, `regalloc2`, `target-lexicon`, `object`)—including **Cranelift AOT native executable emission** (`--target cranelift-exe`) alongside `elf64`, `macho64`, `pe64`, `wasm`, `rust0`, and `UpqVm`—`wasm-encoder` + `wasmparser`, UW PLSE `egg`, `blake3`, `lsp-types`, `serde`/`serde_json`/`toml`, `clap`, and `miette`, plus `rustc -C opt-level=3` (LLVM) via Lane 2B (`giftc eject` / `--target rust0`).
   - Re-implementing instruction selection, SSA register allocation, Wasm binary encoding, equality saturation, BLAKE3, and LSP protocol plumbing in Gift would burn years of maintenance budget, degrade code quality, and directly violate Gift's Anti-NIH discipline.
2. **Ken Thompson's *Reflections on Trusting Trust* (1984)**:
   - Self-hosting proves **zero formal soundness and zero security**. As Thompson demonstrated, a compromised or miscompiling Stage-0 compiler binary can silently inject the same defect into Stage-1 and Stage-2 outputs while passing a bit-exact fixed-point bootstrap check (`sha256(Stage-1) == sha256(Stage-2)`).
   - Real trust comes from **independent verification** (Wall 2 TCB), **Diverse Double-Compiling (DDC)** (`gift-ops ddc`), differential execution (`--verify-diff`), and machine-checked formal proofs—never from circular self-compilation.

**Normative Policy**: Wall 1 (`giftc`, `gift-ops`, and compiler/tooling crates) **MUST** remain a pragmatic Rust + industrial-wheels host. Effort **MUST** go into verification strength, codegen quality, and developer ergonomics rather than NIH self-hosting rewrites.

---

## 4. Zone A / Wall 2 vs. Hand-Written Zero-Dep Rust TCB Trade-off Analysis

A subtler architectural question is whether **Wall 2 (the air-gapped TCB verifier)** should be written in pure Zone A Gift or maintained as hand-written, zero-dependency, `#![no_std]`, `#![forbid(unsafe_code)]` Rust. The trade-offs are explicit:

| Dimension | Hand-Written Zero-Dep Rust Wall 2 TCB (Current SSOT) | Zone A Gift-Authored Wall 2 Verifier (Hypothetical) |
| :--- | :--- | :--- |
| **Formal Purity & Termination** | Relies on `#![no_std]`, `#![forbid(unsafe_code)]`, `just dag` (`0` external crates), `scripts/check_tcb_sloc.py` (`just sloc`), and disciplined bounded loops; Rust itself permits unbounded loops if unguarded. | Enforces totality, zero-heap, zero-`port`, and bounded execution by language construction (Zone A `core_m0` guarantees). |
| **Zero-Drift Alignment with Lean 4** | **L1 abstract models + L2 wire refinement + L2.5 [`TcbRustEquivalence.lean`](../../proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean)**: **96** `.lean` files, **27,697** audited declarations (`lake exe axiom-check`), and **28/28** wire constants, opcodes, bitmasks, and domain-separation tags mechanically cross-checked against `crates/gift-tcb-core/src/gfc3.rs` and `tcb/gift-verdict-mux/src/lib.rs` via [`verify_l25_tcb_equivalence.py`](../../scripts/verify_l25_tcb_equivalence.py). Full **L3 Charon/Aeneas** Rust-to-Lean functional extraction remains open. | Smaller semantic distance to Lean 4's pure functional core, making future direct extraction or correspondence simpler—*if* the Gift-to-machine compiler is trusted. |
| **Performance & Binary Footprint** | Compiled directly by independent host `rustc` with zero runtime overhead; historical Wave 22 baseline **`6,020` SLOC / `343 KB`** (Wave 24 snapshot **`5,672 / 8,020`** SLOC in [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)). Wave 0 constitutional ceilings (`<= 2,000` core, `<= 220` mux, `<= 400` verifier, `<= 450` per microkernel) are audited by [`check_tcb_sloc.py`](../../scripts/check_tcb_sloc.py); Wave 31–33 TCB additions have pushed 7 of 15 crates above Wave 0 ceilings while 8/12 micro-kernels remain `<= 450` SLOC. | Would depend on Gift's own codegen backend (Tier 1, Cranelift, or Rust-0 ejection) to reach native code, adding an indirection layer before matching host `rustc` auditability. |
| **Bootstrap & Wall 1 / Wall 2 Independence** | **Strictly independent of `giftc`**: zero dependency edges from Wall 1 into Wall 2 (`just dag`), eliminating circular trust between compiler and verifier. | **Breaks independence** unless compiled by an already-certified Stage-0 compiler or checked by an external translation validator—reintroducing the Trusting Trust loop. |

### 4.1 Role of `compiler/zone_{a,b,c}/*.gift`, `compiler/bootstrap_driver.gift`, and `examples/v1_showcase/`

Gift maintains a complete 10-file 3-Zone Gift compiler core (`compiler/zone_a/{lexer,parser,tcb_check}.gift`, `compiler/zone_b/{typeck,memir,effect}.gift`, `compiler/zone_c/{codegen,runtime,ops}.gift`) unified by [`compiler/bootstrap_driver.gift`](../../compiler/bootstrap_driver.gift), **not** to replace `giftc` or compromise Wall 2 independence, but as an **executable Dogfooding + Stage-1/Stage-2 bit-exact multi-target differential oracle** (`scripts/verify_bootstrap.py`), complemented by the **7-app** live showcase suite in `examples/v1_showcase/` (including [`07_full_stack_runtime_app.gift`](../../examples/v1_showcase/07_full_stack_runtime_app.gift)):

- **Language Dogfooding**: Exercises Gift's 3-Zone stratification (`core_m0` / `dist_m2` / `app_host`), `I64` total arithmetic, wire-tagged structs, exhaustive `match`, and fuel accounting on realistic compiler and runtime pipelines.
- **Multi-Target Differential Oracle**: Compiles and executes `compiler/bootstrap_driver.gift` across `elf64`, `rust0`, Node `wasm`, and `UpqVm` (`108`), while `scripts/verify_cross_target_live.py` verifies `examples/v1_showcase/01..07` across Cranelift AOT (`--target cranelift-exe`), `elf64`, `macho64`, `pe64`, `wasm`, `rust0`, and `GFC3`.
- **Bit-Exact Reproducibility Gate**: Verifies **Pass 1 == Pass 2 SHA-256** determinism across emitted `elf64`, `wasm`, `gfc3`, and `rust0` artifacts, catching non-deterministic `HashMap` iteration or host-environment leaks immediately.

---

## 5. Long-Term Path: L1 + L2 + L2.5 Today, L3 Mechanical Assurance Tomorrow

Gift's trust-boundary roadmap separates pragmatic compiler engineering from formal assurance evolution:

1. **Wall 1 (Permanent Architecture — Untrusted Industrial Host)**:
   - Keep Wall 1 in **Rust + audited industrial wheels** (`cranelift-*` including `--target cranelift-exe` native AOT emission, `wasm-encoder`/`wasmparser`, `egg`, `blake3`, `lsp-types`, `clap`, `miette`, plus Lane 2B `giftc eject` -> `rustc`/LLVM), backed by `gift-runtime`'s safe `#[repr(C)]` [`c_abi`](../../crates/gift-runtime/src/c_abi.rs) and [`StdHostBridge`](../../crates/gift-runtime/src/std_host_bridge.rs).
   - Never elevate Wall 1 outputs above `EvidenceLevel::Trust` without independent verification; expand cross-backend differential coverage (`GAP-V3-03`) and `UpqVm` `--verify-diff` checks.
2. **Wall 2 (Current L2 + L2.5 Closure & Formatting/Documentation Gates)**:
   - Preserve strictly `0` external crates, `#![no_std]` libraries, `#![forbid(unsafe_code)]`, and hard SLOC budgets (`<= 2,000` core, `<= 220` mux, `<= 400` verifier, `<= 450` per microkernel) audited by `just dag` and [`scripts/check_tcb_sloc.py`](../../scripts/check_tcb_sloc.py) (`just sloc`).
   - Enforce deterministic formatting and documentation gates across Rust and Lean: `cargo fmt --all -- --check`, Lean `<= 100`-char multi-branch readability ([`scripts/verify_v02_world_standard.py`](../../scripts/verify_v02_world_standard.py)), and `RUSTDOCFLAGS="-D warnings" cargo doc`.
   - Maintain **L2.5 Rust-to-Lean TCB Cross-Equivalence** ([`TcbRustEquivalence.lean`](../../proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean) + [`scripts/verify_l25_tcb_equivalence.py`](../../scripts/verify_l25_tcb_equivalence.py)): **96** `.lean` files, **27,697** audited declarations (`lake exe axiom-check`), and **28/28** wire constants, opcodes, bitmasks, and domain-separation tags mechanically cross-checked between Lean 4 and Rust (`gfc3.rs`, `gift-verdict-mux`).
3. **Wall 2 (Long-Term L3 Evolution — Charon/Aeneas Extraction & Translation Validation)**:
   - **Honest L2.5 vs. L3 Distinction**: L2.5 proves bit-exact constant, opcode, bitmask, and domain-tag identity plus key predicate theorems between Lean 4 and the Rust TCB; it does **not** mechanically extract or prove functional bisimulation of the full Rust TCB control flow.
   - Evolve Wall 2 from **L1/L2/L2.5** toward **L3 machine-checked refinement** as Rust-to-Lean functional translation tooling (**Charon/Aeneas**-class pipelines) matures:
     - **Path A (Verified Safe-Rust TCB via Charon/Aeneas)**: Mechanically translate the `#![no_std]`, `#![forbid(unsafe_code)]` Rust Wall 2 crates into Lean 4 and discharge full functional refinement against the L1/L2 formal specifications (`proofs/lean4/`).
     - **Path B (Translation Validation & Extraction)**: Extract certified certificate checkers from Lean 4 or pair untrusted Wall 1 codegen with formally verified translation validators, closing the L3 bisimulation gap without sacrificing Wall 1's Anti-NIH industrial performance or Wall 2's air-gapped simplicity.
