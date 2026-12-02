> **Language**: **English** | [简体中文](../../docs/i18n/zh-CN/proofs/lean4/README.md)

# Gift Core v1.0 Unified Lean 4.36.0 Formal Proof Project

This directory contains a standalone Lean 4.36.0 unified formal proof project supporting `lake build` and `lake exe axiom-check` (`autoImplicit = false`, `relaxedAutoImplicit = false`, `warningAsError = true`, 0 external network dependencies, 0 `sorry`, 0 custom `axiom`, 0 `unsafe`, 0 `partial`).

## 1. Verified Machine Baseline

The following results record the checked-in Lean 4.36.0 verification baseline, reproducible in this directory by running `lake build` and `lake exe axiom-check`:
- **`lake build`**: All **95** `.lean` modules and **193** build jobs compile 100%, totaling **1,820** machine-checked theorems (**1,771** public theorems + **49** private theorems; 0 `sorry`, 0 `admit`, 0 custom `axiom`), spanning both the L1 abstract metatheory core and the L2 wire-protocol/IR backend refinement modules.
- **`lake exe axiom-check`**: Machine-audited **27,337** declarations (covering all core `Gift.*` leaf modules, `Gift/Refinement/*` L2 refinement modules, and `Audit.GoldenVectors`), depending solely on the three standard Lean 4 axioms `[propext, Classical.choice, Quot.sound]`.

## 2. Clean Spec v1.0 Core Modules (`Gift/V1/`) & L2 Refinement Modules (`Gift/Refinement/`)

### `Gift/V1/` (L1 Abstract Models: 11 Leaf Modules + 1 Barrel)
1. `Gift/V1/LambdaGuaPurifiedCore.lean`: Rebuilds and upgrades the $\lambda_{\text{GUA}}$ 4+1 core algebra, $\mathbf{JPI}_5$ 5-axis negative-capability lattice $\mathbb{B}^5$, `!PureFrozen(Secret<T>)`, single-source visibility lattice, `ArithFault 0x0010..0x0015`, and SI 7-dimensional unit algebra.
2. `Gift/V1/Grammar21WordLL1.lean`: Binds the 21-word vocabulary (17+2+2), lexical `__*` double-underscore rejection, 18-level Pratt `|>`/`..` partial order, `DelimStack` ASI, and the Universal Global Pareto theorem over infinite design spaces.
3. `Gift/V1/MemoryPerceusAndForkJoin.lean`: MVS-2A + Perceus 3-state `rc_word` monotone transitions, forbidding `reuse` when `rc_word < 0`, `perceus_free_shell` `Acquire` fence, Place Trie `(1,1) ∧ ¬PartialMoved`, and Fork-Join `ZstLinear` safety.
4. `Gift/V1/UpqSpineAndWireABI.lean`: 128-bit `UpqNode`, 101 contiguous opcodes `0x00..=0x64`, 32-bit `VecDesc`, 17 wire-protocol sizes, `GFC3-v1 Raw` Section 2 length-prefix injectivity (eliminating `lit==0` collisions), and `GFTREC01` `H_n[0..48]` chained hashing.
5. `Gift/V1/Wall2TCBAndCTSignal.lean`: Independent 16-bit `mk_mask` and `invoked_ext_mask` bitmasks, forbidding `Secret<T>` across all `Direct Wasm-Det` modes, `.text.gift_ct` closure, `R-02` NaN canonicalization, `SIGTERM` quiesce with pure AS-safe `SIGSEGV`/`SIGBUS`, and `A09-Core` vs `A09-Ext-Log`.
6. `Gift/V1/ToolchainCapsAndDDC.lean`: Diamond call-edge capability attenuation with `!Escape(C)` preventing closure smuggling, `TestOnly` production-domain isolation, zero in-degree white-box `*_test.gift` files, and two-stage DDC convergence.
7. `Gift/V1/AdjointEffectCalculus.lean`, `Gift/V1/SpacetimeAdjoint.lean`, `Gift/V1/Round15CoreTheorems.lean`, `Gift/V1/GaloisMBSEReflection.lean`, `Gift/V1/EpochMigrationL1.lean`: L1 adjoint effects, spacetime light-cone conservation, `NoAllocGate`/`Lex4`/`PolyCone`/`PO-8`, Galois MBSE, and hot-upgrade bisimulation.

### `Gift/Refinement/` (L2 Wire-Protocol & IR Backend Refinement: 2 Modules)
1. `Gift/Refinement/Gfc3WireRefinement.lean`: `GFC3-CERT-v1` header/flags/SHA-256 binding, anti-tautology ADT structural equality soundness, and 12-microkernel Wall 2 conjunctive refinement (mirroring `crates/gift-tcb-core/src/gfc3.rs`, `tcb/gift-verdict-mux/src/lib.rs`, and `bin/gift-verifier/src/main.rs`).
2. `Gift/Refinement/BackendBisimulation.lean`: UPQ SSA observable trace semantics, ELF64 / Wasm32 / Rust-0 forward simulation, branchless `ct_select` constant-time trace independence, and multi-target observable equivalence (mirroring `crates/gift-ir/` and `crates/gift-codegen/`).

## 3. Honest Boundary Statement
- This project achieves Lean 4.36.0 machine-checked proofs for **Level 1 abstract metatheory models** and **Level 2 wire-protocol/IR backend refinement models** (`Gfc3WireRefinement.lean`, `BackendBisimulation.lean`).
- **Level 3 mechanized Rust-to-Lean source extraction** (directly proving implementation equivalence of the Rust compiler and verifier source code) is not yet complete; see [Trust Boundary](../../TRUST_BOUNDARY.md) and [Open Gaps](../../OPEN_GAPS.md) for the evidence boundaries of actual Rust sources, backends, and machine artifacts.
