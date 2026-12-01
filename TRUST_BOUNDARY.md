# Gift Trust Boundary & Security Audit Manual

Gift separates **untrusted compiler/runtime convenience (Wall 1)** from **independent cryptographic/semantic verification (Wall 2)**. Wall 1 MAY use audited external dependencies behind feature gates in [Cargo.lock](Cargo.lock). Wall 2 MUST remain isolated, dependency-free, `#![forbid(unsafe_code)]`, and bounded by hard SLOC ceilings ([Clean Spec §6](spec/06_VERIFICATION_AND_WALL2_TCB.md)).

## 1. Dependencies and SLOC Ceilings

Two mechanical CI checks enforce Wall 2 boundaries on every change (see [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md#workspace-topology) for exact measured SLOC):

- **`just dag` (`scripts/check_star11_dag.py`)**: Inspects `cargo metadata --no-deps` to verify zero workspace cycles, zero dependency paths from Wall 1 (including `giftc` and `gift-ops`) into Wall 2, zero out-degree on `gift-tcb-core`, **zero third-party crate dependencies on Wall 2**, `#![forbid(unsafe_code)]` on every Wall 2 crate, and `#![no_std]` on every Wall 2 library crate.
- **`just sloc` (`scripts/check_tcb_sloc.py`)**: Counts non-empty, non-comment Rust source lines across all 15 Wall 2 crates and rejects any breach of the constitutional budgets below:

| Wall 2 Component | Crate Path(s) | Hard SLOC Ceiling | Runtime Attribute |
| --- | --- | ---: | --- |
| TCB Root & `GFC3-v1` Core | [`crates/gift-tcb-core`](crates/gift-tcb-core/) | `<= 2,000` | `#![no_std]`, `#![forbid(unsafe_code)]` |
| 4-Gate Fail-Closed Verdict Mux | [`tcb/gift-verdict-mux`](tcb/gift-verdict-mux/) | `<= 220` | `#![no_std]`, `#![forbid(unsafe_code)]` |
| Standalone Verifier CLI | [`bin/gift-verifier`](bin/gift-verifier/) | `<= 400` | `std` CLI, `#![forbid(unsafe_code)]` |
| 12 Domain Microkernels | `tcb/gift-mk-*` | `<= 450` each (`<= 5,400` combined) | `#![no_std]`, `#![forbid(unsafe_code)]` |

## 2. Certificate and Verifier Modes

`gift-verifier` ([bin/gift-verifier/src/main.rs](bin/gift-verifier/src/main.rs)) implements three distinct execution modes with explicit, non-inflated claim boundaries:

| Mode / Gate | Scope & What Is Actually Verified | Evidence Boundary (`v0.2.0`) |
| --- | --- | --- |
| **`gift-verifier --gates`** | Enumerates the 4 gates and 12 microkernels (`src-za`, `memir`, `mach-{rv64,a64,x86,wasm}`, `mpk-x86`, `crypto-ct`, `epoch-lens`, `gpu-spirv`, `mmio-svd`, `rtic-srp`). | Static inventory only; does not inspect source or binary artifacts. |
| **`gift-verifier --self-test`** | Exercises `gift-tcb-core` on an embedded GFC3 certificate and tests all 12 microkernels + `gift-verdict-mux` across synthetic accept/reject receipts. | Proves verifier internal logic & mux fail-closed behavior on built-in fixtures. |
| **`gift-verifier --verify-gfc3 <cert> [--artifact <file> \| --artifact-sha256 <hex64>]`** | Runs **Gate 1** (`gift-tcb-core`): checks `GFC3` certificate well-formedness, bans trust-hole opcodes (`GfcRule::TrustHole`), and checks SHA-256 input commitment when caller supplies `--artifact` or `--artifact-sha256`. | Currently `giftc verify` lowers a demonstration obligation bound to source bytes rather than full source-contract obligations or native machine-code receipts (`GAP-V3-01`). |

Individual domain microkernels (`tcb/gift-mk-*`) carry their own unit tests covering real gate inputs, while end-to-end wiring from `giftc` into Gates 2–4 remains tracked in [OPEN_GAPS.md](OPEN_GAPS.md).

## 3. Formal Models and Static Checks

Gift tracks three distinct assurance levels (see [`VERIFICATION_AND_PROOF_MATRIX.md`](docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md) for the unified `Law -> HB -> Hop -> L1/L2/L3` causal spine) so Level 1 proofs are never conflated with end-to-end Level 3 compiler soundness:

- **Level 1 (Abstract Formal Models — Lean 4)**: `proofs/lean4/` formalizes Gift's surface grammar, type/effect soundness, MVS-2A memory rules, distributed CALM/consensus safety, and Wall 2 model guarantees under `0 sorry` / `0 admit` / standard Lean axioms (`propext`, `Classical.choice`, `Quot.sound`). Audited by `just proofs` ([AxiomCheck.lean](proofs/lean4/Audit/AxiomCheck.lean)) and indexed in [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md).
- **Level 2 (Independent Artifact & Cross-Check Verification)**: `gift-verifier` (`GFC3-v1`), `giftc build --verify-diff` (`UpqVm` pre/post-opt oracle), Red-Team 64-vector suite (`just spec-check`), and mechanical Star-11/Clean-Spec/Doc CI gates (`just wave0-gate`).
- **Level 3 (Certified Compiler Bisimulation — Planned)**: Full machine-checked refinement from `.gift` source semantics through optimized IR to emitted native machine code is **not claimed in `v0.2.0`** and is tracked in [OPEN_GAPS.md](OPEN_GAPS.md).
