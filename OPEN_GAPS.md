# Open Gaps & Honest `v0.3 -> v1.0` Roadmap

> **`[Temporal Axis: As-Is Open Gaps & Pre-1.0 Roadmap — v0.2.0]`**
> This document is the single honest ledger of what is **not yet finished** in Gift `v0.2.0` and what is required to progress from `v0.2.0` through `v0.3` to `v1.0.0`. For what is already delivered and mechanically verified in `v0.2.0`, see [PROJECT_STATUS.md](PROJECT_STATUS.md).

## 1. Active Engineering Gaps (`v0.3 -> v1.0`)

| Gap ID | Target | Current `v0.2.0` State | Remaining Work to Close |
| :--- | :---: | :--- | :--- |
| **`GAP-V3-01` Source obligations and independent proof verification** | `v0.3` | `giftc verify` emits a demonstration Boolean proof bound to the source SHA-256. `gift-verifier --verify-gfc3` checks Gate 1. The four-gate self-test uses built-in evidence. | Lower real source contracts to proof obligations, bind certificates to the declared build input and output, and independently check the required gates. Exercise pinned Z3 and cvc5 in CI and verify their certificate translation end to end. |
| **`GAP-V3-02` Stage-2 Self-Hosting Bootstrap** | `v0.3` | All 9 bootstrap compiler files (`compiler/zone_a/{lexer,parser,tcb_check}.gift`, `zone_b/{effect,memir,typeck}.gift`, `zone_c/{codegen,ops,runtime}.gift`) exist in-tree and parse/check against the Clean Spec v1.0. | Compile the 9 bootstrap `.gift` modules with Stage-1 `giftc` into a standalone Stage-2 `giftc` binary, then achieve bit-for-bit Stage-2 vs. Stage-3 fixed-point reproducibility (`gift-ops ddc`). |
| **`GAP-V3-03` Native optimization evidence** | `v0.3` | The workspace has direct emitters and a Cranelift object backend. `build --verify-diff` compares VM results before and after optimization. | Establish per-target correctness and performance with emitted-code execution, and demonstrate independent machine-code verification for enabled backends. |
| **`GAP-V3-04` Production `gift-ops` backends** | `v0.4` | `gift-ops` exercises sample registries, digests and metrics. Formal release artifacts and SBOMs are produced through the private release workflow. | Connect independent build results to DDC, persistent package and registry data to package operations, and an external receiver to telemetry. Verify real outcomes through the normal CLI paths. |
| **`GAP-V1-01` Hardware targets and cross-platform runners** | `v1.0` | AArch64 and RV64 output paths and their machine-code verification microkernels exist. See the [target table](docs/reference/TOOLCHAIN.md#构建目标). | Verify emitted output end to end on the declared AArch64, RISC-V, and Windows environments. Collect hardware-in-the-loop evidence where required. |
| **`GAP-V1-02` Hosted provenance and wire freeze** | `v1.0` | The [private release workflow](.github/workflows/release.yml) produces checksums and a CycloneDX SBOM. [Wire format conventions](spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) define the intended interfaces. | Establish hosted provenance where the provider permits it and freeze the interfaces covered by the [stability contract](STABILITY.md). |

## 2. Verification & Environment Boundaries

- **Lean 4 kernel and axiom evidence**. `just proofs` requires `lake` and runs the build and audit in the proof workspace. `just clean-spec` provides static source and registry evidence. The [CI proof job](.github/workflows/ci.yml) defines the hosted build and audit.
- **Pre-`1.0.0` Compatibility**: Until `v1.0.0`, wire formats (`GFC3-v1`, `GFTREC01`), internal `UpqNode` opcodes, and `gift-ops` CLI flags may evolve between minor releases (`0.2.x -> 0.3.x`).

## 3. Closed Historical Gaps (Archived from `v0.1.0`)

- **`GAP-01`..`GAP-03` (Closed in `v0.1.0`)**: Dimensional unit literals, HIR paradigm checker wiring, and multi-file workspace linking were closed prior to `v0.2.0` and superseded by the unified 27-crate Star-11 Clean Spec v1.0 pipeline.
- **Wall 2 isolation and direct code generation (`v0.2.0`)**. Star-11 isolates the zero-third-party-dependency TCB and adds direct output paths. See the [trust boundary](TRUST_BOUNDARY.md) and [architecture](ARCHITECTURE.md).
