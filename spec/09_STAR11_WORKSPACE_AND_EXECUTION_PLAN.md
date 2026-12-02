> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md)

# 09 · 11-Crate Acyclic Core Workspace Topology, Performance Budgets, and Phased Execution Plan

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-09` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Status** | `Normative` |
| **Prerequisites** | Specifications `00`–`08` (21-word grammar, $\mathbf{JPI}_5$, MVS-2A, 16B `GPQ-SSA`, 0-`rustc` 6 backends, 4-gate microkernel Wall 2, `GFI2-GUA`/`GFC3-v1 Raw`/`GFABI1`) |
| **Normative Language** | `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Hard Architectural Invariants

1. **Zero `rustc` Primary Compilation Path**: `giftc` `MUST NOT` transpile source into Rust and shell out to `rustc` on its primary compilation path; native machine-code emission `MUST` flow through the 0-`rustc` Direct-IR pipeline.
2. **Zero-Out-Degree TCB & Physical Isolation**: `gift-tcb-core` `MUST` maintain zero outgoing crate dependencies. The 12 microkernels under `tcb/` and `gift-verdict-mux` may depend only unidirectionally on `gift-tcb-core`. Wall-2 crates `MUST NOT` depend on third-party crates, and all Wall-2 library crates `MUST` declare `#![no_std]` and `#![forbid(unsafe_code)]`. Wall-2 governance enforces these hard structural invariants rather than arbitrary SLOC caps.
3. **Physical Test-Code Separation (Wall 1 & Wall 2)**: Production `src/` trees across all 15 Wall-2 crates `MUST NOT` contain any inline `#[cfg(test)]` modules or test helpers (`0` test lines; all tests reside in standalone `tests/` directories). Wall-1 black-box/public-API tests with zero private-symbol dependencies `MUST` likewise reside in `<crate>/tests/`.
4. **Proof-Tier Honesty**: Strictly distinguish `T0` (wire/constant parity), `L1` (abstract Lean 4 metatheory), `L2` (live SMT portfolio + Wall-2 `GFC3-v1` checking), `L2.5` (Charon/Aeneas mechanical Rust-to-Lean TCB extraction), and `L3` (certified backend translation validation), forbidding any tier inflation.

## 2. 11-Crate Acyclic Core Workspace Topology and 3-Binary Split

### 2.1 Eleven Core Crates and the Air-Gapped TCB Island

The core compiler and operations workspace partitions into **11 acyclic crates (`crates/*`)**, with `gift-tcb-core` isolated as a physical zero-out-degree island (the 12 domain microkernels `tcb/gift-mk-*` and `gift-verdict-mux` depend strictly one-way on `gift-tcb-core` and link exclusively into `gift-verifier`). Audited L0 `unsafe` isolation primitives outside the core compiler (`gift-secret-mem`, `gift-ffi-bridge`) may be called only one-way by L1/L4 runtime adapters and never depend on the compiler or Wall 2:

| # | Crate Name | Layer | Core Responsibility | Permitted Internal Deps | Forbidden Deps (CI Hard Gate) |
| :---: | :--- | :---: | :--- | :--- | :--- |
| 01 | `gift-tcb-core` | Layer 0 | Tier 0 independent verification core (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` external deps, `GFC3-v1 Raw`, 3 primitives, inline FIPS 180-4 SHA-256; zero arbitrary SLOC caps) | **None (out-degree = 0)** | **All other 10 `gift-*` crates and all external crates** |
| 02 | `gift-ir` | Layer 0 | 16B `UpqNode` / `GPQ-SSA`, `GFTSPAN1`/`GFTDEC01`/`GFI2-GUA`/`GFI2-PRIV`/`GFC3-v1 Raw` wire structures, static Causal Quadruple, and diagnostic model | **None (out-degree = 0)** | `gift-tcb-core` and Layers 1–4 |
| 03 | `gift-syntax` | Layer 1 | 21-word SWAR lexer, ASI Mealy machine, LL(1)+Pratt parser, `UpqSink`/`RowanSink`, `fmt`/`doc`/`lint` | `gift-ir` | `gift-tcb-core`, `gift-typeck`, Layers 2–4 |
| 04 | `gift-typeck` | Layer 1 | $\mathbf{JPI}_5$ principal inference, 7 subgraphs, `GFI2-GUA`/`GFI2-PRIV` interface split, coherence, 5-axis negative capability lattice, and 6 boundary gates | `gift-ir`, `gift-syntax` | `gift-tcb-core`, Layers 2–4 |
| 05 | `gift-mem` | Layer 2 | MVS-2A, 3-state `rc_word`, Place Trie × 64-Loan NLL, Perceus-2, Octagon Fork-Join | `gift-ir` | `gift-tcb-core`, Layer 1, `gift-effect`/`gift-verify`, Layers 3–4 |
| 06 | `gift-effect` | Layer 2 | `PersistedCps`, `CausalFrame-M64`, `GFCBOR1`/`GFTREC01`/`GSP2`, `BufLease`, `EpochLens` compatibility | `gift-ir` | `gift-tcb-core`, Layer 1, `gift-mem`/`gift-verify`, Layers 3–4 |
| 07 | `gift-verify` | Layer 2 | Wall-1 Tier 1 solver, Z3/cvc5 + `carcara` portfolio, MARCO MUS, and `GFC3-v1 Raw` emitter | `gift-ir` | `gift-tcb-core`, Layer 1, `gift-mem`/`gift-effect`, Layers 3–4 |
| 08 | `gift-codegen` | Layer 3 | 0-`rustc` 6-backend Direct-IR, `cranelift-object`, `gimli`, `GpqCovPass`, linker driver (linking target `sysroot/gift-libm`), and modular `rust0/` three-zone emitter | `gift-ir`, `gift-mem`, `gift-effect` | `gift-tcb-core`, `gift-syntax`/`typeck`/`verify`/`runtime`/`lsp`/`ops-core` |
| 09 | `gift-runtime` | Layer 3 | 6-layer acyclic runtime stack (L1 resource kernel + L2 unified 13-bit capabilities & OS sandbox + L3 `std.*` bridge + L4 `UpqVm`/`NativeHostRuntime` + L5 DST/Jepsen/diff oracle) | `gift-ir` | `gift-tcb-core`, Layers 1–2, `gift-codegen`/`lsp`/`ops-core` |
| 10 | `gift-lsp` | Layer 3 | Salsa 2022 incremental DB, `fst` + 64B `IdentBloom`, LSP 3.17 refactorings, MCP 2.0 bridge, and fixed-point `giftc fix` | `gift-ir`, `gift-syntax`, `gift-typeck`, `gift-mem`, `gift-effect`, `gift-verify` | `gift-tcb-core`, `gift-codegen`/`runtime`/`ops-core` |
| 11 | `gift-ops-core` | Layer 4 | 6-module orthogonal ops core: `mvs_pkg` (MVS/`MajorCompat`/`GFCAS2-Pkg`), `ddc_audit` (6-way DDC), `pitr_gdpr` (GDPR PITR shredding), `sbom_supply_chain` (SPDX 2.3/CycloneDX), `health_probes` (illegal-state-free FSM), `flight_recorder` (unified `GFTREC01` `0x0001..0x000C`) | `gift-ir`, `gift-syntax`, `gift-typeck` | `gift-tcb-core`, Layers 2–3 (`gift-mem`/`effect`/`verify`/`codegen`/`runtime`/`lsp`) |

- **Mechanical Gate & Physical Directory Boundaries**: These 11 core crates define the canonical `crates/` workspace topology. Active dependency edges are governed by [Cargo.toml](../Cargo.toml) and member manifests. The [Workspace DAG Gate](../scripts/check_star11_dag.py) inspects `cargo metadata --no-deps` to enforce acyclicity, zero out-degree on `gift-tcb-core`, layer isolation, and zero third-party dependencies in Wall 2.

### 2.2 Orthogonal 3-Binary Distribution Split

1. **`giftc`** (`bin/giftc`, Wall 1): Exclusively owns authoring, checking, building, local execution, testing, formatting, fixed-point fixing, docs, Causal Quadruple export, cross-language bindgen, LSP 3.17, MCP 2.0, compiler-subsystem `doctor`, and local `pkg` (delegating to `gift-ops-core::mvs_pkg`), obeying the 3-way exit code contract (`0`/`1`/`2`) and `--format <human|json|sarif|llm-compact>`. Current verification entrypoints and boundaries live in [TRUST_BOUNDARY.md](../TRUST_BOUNDARY.md).
2. **`gift-verifier`** (`bin/gift-verifier`, Wall 2): Standalone offline/CI 4-Gate final-approval verifier with a thin fail-closed CLI shell, `#![forbid(unsafe_code)]`, literally `0` external third-party dependencies, and zero inline tests, statically linking `gift-tcb-core` + 12 `tcb/gift-mk-*` microkernels + `gift-verdict-mux` (passing `&[MkEntry; 12]` and `S3 &[ExtCheckerFn]`), dispatching by 16-bit profile mask across all four gates (`verify-gfc3`, `verify-gate2`, `verify-gate3`, `verify-gate4`, `gates`, `self-test`).
3. **`gift-ops`** (`bin/gift-ops`, Wall 1 Ops Control Plane): Exclusively owns hermetic sysroots, 6-way cross-architecture DDC, SPDX 2.3/CycloneDX SBOMs, release signing, GDPR PITR shredding audits, chaos/calibration, Kubernetes probes & metrics (`probe` exclusively serving `/startupz`, `/livez`, `/readyz`, `/metrics`), OTLP telemetry export (`telemetry` push only), production `GFTREC01` replay (`replay`), and ops control-plane health (`doctor` reporting `ops_hardening_posture`, strictly distinct from Wall-2 TCB), linking `gift-ops-core`, `gift-ir`, `gift-syntax`, and `gift-typeck`.

## 3. 1K / 100K / 1M LOC Performance and Memory Budget Model (0-`rustc` Path)

| Workload Mode | 1K LOC | 100K LOC | 1M LOC Baseline | Classification & CI Policy |
| :--- | :--- | :--- | :--- | :--- |
| **Dev Cold Build** (`giftc build`) | `~18–35 ms` / `~38 MiB` | `~0.42–0.55 s` / `~210 MiB` | **`~3.8–4.8 s` / `~1.20 GiB` RSS** | Engineering budget (calibrated in P2-1) |
| **LSP Hot Edit** (single-fn P50) | `~0.8–1.2 ms` / `~42 MiB` | `~2.0–2.5 ms` / `~95 MiB` | **`~3–5 ms` / `~200–250 MiB` RSS** | Engineering budget (P99 target `<= 15 ms`) |
| **`--strict` Full Build** | `~120–200 ms` / `~65 MiB` | `~4.0–5.2 s` / `~520 MiB` | **`~38–48 s` / `~2.85 GiB` RSS** | Engineering budget (calibrated in P2-3) |
| **4-Gate TCB Independent Verify** (`gift-verifier`) | `< 5 ms` / `< 8 MiB` | `< 110 ms` / `< 32 MiB` | **`< 1.0 s` (reference CI SLO) / `< 128 MiB` RSS** | **Semantic fail-closed relies strictly on `16 * bytes` step & memory quotas (zero wall-clock verdicts); `< 1.0 s` is a reference-hardware CI regression SLO only** |

> **Honesty Statement**: The `< 1.0 s` 4-Gate TCB target is a reference-hardware CI performance regression SLO (never a semantic wall-clock timeout); 100K/1M LOC figures are analytical engineering budgets until empirically calibrated and backfilled under Section 6 P2 benchmarks.

## 4. Two-Phase Commercially Permissive Delivery Roadmap

1. **Phase 1 (v0.1–v0.5 — Minimal Direct-IR Integration Boundary)**:
   - Integrates `cranelift-object`, `compiler-builtins`, unified [`CORE-MATH`](https://gitlab.inria.fr/core-math/core-math), `lld`/host linker, and `gimli` `.debug_line` through a minimal, auditable Direct-IR adapter boundary with zero `rustc` dependency on the primary path and zero arbitrary line-count caps.
2. **Phase 2 (v1.0)**:
   - Fully hermetic `lld` + `musl` / `libSystem.tbd` / Win32 `.def` zero-host-SDK sysroot, deterministic SPDX 2.3 (with `SOURCE_DATE_EPOCH` `created` and complete license metadata) & CycloneDX 1.5 SBOMs, and GDPR PITR cryptographic shredding;
   - Mechanical Charon/Aeneas extraction of `gift-tcb-core` into a zero-`sorry` Lean 4 model closing `L2.5` certification and advancing `L3` translation validation;
   - **6-Way Cross-Verified DDC CI Gate**: Verifies both (a) semantic equivalence across all 6 independent codegen/execution lanes (`DirectX86_64`, `DirectAArch64`, `DirectRiscv64`, `CraneliftX86_64`, `WasmDet`, `ReferenceVm`) and (b) 2 heterogeneous bootstrap paths (`Path A` pinned `rustc`+LLVM+`lld` vs. `Path B` `rustc_codegen_cranelift` / GNU Guix, pinned in `bootstrap.lock`) × 3 heterogeneous build hosts (`x86_64-linux-musl` / `aarch64-linux-musl` / `darwin`) cross-compiling the same target triple (`gift-verifier`, `giftc`, `gift-ops`, `sysroot/gift-libm`) under `SOURCE_DATE_EPOCH=0`, `LC_ALL=C`, `TZ=UTC`, `--remap-path-prefix=/gift-src`, and deterministic strip flags (ELF `--build-id=none`, Mach-O `-no_uuid`, PE `/Brepro`), requiring bit-identical SHA-256 across all 6 artifacts (`E-DDC-HASH-MISMATCH` on any 1-bit delta).

## 5. Mechanically Verifiable 64-Vector Red-Team Conformance Matrix

64 adversarial vectors (`RT-01`–`RT-64`, 8 domains × 8 vectors) live under `tests/redteam/`, requiring **`64/64 PASS`** for v1.0 release:
- **D1 (`RT-01..08`)**: 11-crate core topology cycle rejection (`E-STAR11-COUPLING`), `gift-tcb-core` zero-out-degree and `#![forbid(unsafe_code)]` enforcement, and `GFC3-v1 Raw` tamper/OOM/domain-tag attacks. <!-- lint-ignore: PROF-JARGON -->
- **D2 (`RT-09..16`)**: 21-word LL(1) boundaries, deep-nesting stack-overflow resistance, `GFTSPAN1`/`GFTDEC01` bounds, `giftc fmt` triple gate, and observability projection checks.
- **D3 (`RT-17..24`)**: Three-Zone privilege escalation, evidence laundering, 5-axis negative capability lattice & 6 gates (including `.expose_scoped` `!CPS`, `pc_secret`), and `GFI2-GUA` slot incompatibilities.
- **D4 (`RT-25..32`)**: Static stack bounds, `never: CowClone`, `PureFrozen`/`FrozenView` collisions, `ZstLinear` late erasure, Place Trie partial moves, and `perceus_free_shell`.
- **D5 (`RT-33..40`)**: `BufLease` early-cancellation `OrphanDmaTable`, Octagon disjointness, Zone A raw-atomic prohibition, `IdempotencyKey` `code_epoch` prohibition, and `SIGTERM` dual-ring protection.
- **D6 (`RT-41..48`)**: `AntiTautologyWitness` anti-vacuity, `rlimit` deterministic bounds (no wall-clock timeouts), `GFC3-v1 Raw` replay resistance, and concurrent solver determinism.
- **D7 (`RT-49..56`)**: `R-01..04` 6-target semantic equivalence (`INT_MIN/-1`, 128-bit `k==0`, `CORE-MATH`, 24B `Outcome4`, `ChaCha12`), pre/post-strip `.text` identity, and Direct-IR adapter boundary integrity.
- **D8 (`RT-57..64`)**: 6-way cross-architecture DDC 1-bit divergence detection, `GFCAS2-Pkg` poisoning & zero-execution `EffectManifest`, 4-Gate `< 1.0 s` SLO, Lean 4 zero-`sorry` audit, and SPDX permissive-license gate.

## 6. Four Empirical P2 Calibration Benchmarks

| Calibration Item | Measurement Target & Method | Corrective Trigger |
| :--- | :--- | :--- |
| **P2-1 · 100K+ LOC Cache Inflection** | Measure `UpqSpine` L1d hit rate, `RevDepCSR` memory, and Dev cold-build RSS across 100K / 500K / 1M LOC synthetic and real corpora | If 1M LOC RSS exceeds `1.20 GiB` by `> +15%`, tune `PackedSlab` shard granularity |
| **P2-2 · Static Analysis False-Positive Rate** | Measure Zone A `never: CowClone`, packed Octagon ($W_{\max}=16$), and 64-Loan NLL false-positive rates on real algorithm corpora | If false-positive rate `> 5%`, add local rewrite suggestions or tune packing heuristics |
| **P2-3 · Solver P99 Tail Latency** | Measure Tier 1 `Op-Count` escalation rate and Tier 2 `carcara` P99 latency under 100K+ LOC `--strict` | If P99 exceeds budget, split large VCs or tighten `Op-Count` tier thresholds |
| **P2-4 · Real-World MDL Authoring Friction** | Measure authoring friction and first-pass acceptance rate on end-to-end systems projects (storage/protocols/financial ledgers) under 21 words, zero `@`, and zero `usize` | Optimize solely via Tier 1 stdlib APIs or diagnostic fixes; never exceed the 21-word budget |

## 7. Surgical Implementation Sequence (S1–S6 / Commit Clusters 1–5)

Anchored to the repository reality delta in `appendices/C_REPO_REALITY_DELTA_94D27B90.md`, execution advances through six minimal-surface stages (five atomic verifiable commit clusters):
- **S1 (Commit 1 · Workspace Skeleton, TCB Island & Test Separation)**: Lock the 11-crate acyclic core DAG and CI gates; strip all external dependencies and inline tests from `gift-tcb-core` and Wall-2 `src/`, inline FIPS 180-4 SHA-256 with `#![no_std]` and `#![forbid(unsafe_code)]`; pass `RT-01..08`.
- **S2 (Commit 2 · 21-Word Frontend & Type Determinism)**: Freeze the 21-word vocabulary (`within` promoted to global) + `UpqSink`/`RowanSink`; abolish `usize`/`isize`, unify `ArithFault 0x0010..0x0015`, 5-axis negative capability lattice, and three-tier `GFI2-GUA`/`GFI2-PRIV`/`GFI2-SRC`; pass `RT-09..24`.
- **S3 (Commit 3 · MVS-2A, Linear Unwind & Wall 1/2 Closure)**: Land 16B `UpqNode`, 3-state `rc_word`/`FrozenView`, Place Trie × 64-Loan NLL, `BufLease` + `OrphanDmaTable`, deterministic Wall-1 `Op-Count`, and end-to-end `GFC3-v1 Raw` verification; pass `RT-25..48`.
- **S4 (Commit 4 · 0-`rustc` Backends & 6-Layer Runtime Closure)**: Cut `rustc` from the primary path (`Rust-0` reserved for `--rust-ffi` / three-zone ejection), land `cranelift-object` + `CORE-MATH` + `gimli` + `R-01..04` + pre/post-strip `.text` identity and the 6-layer acyclic runtime stack; pass `RT-49..56`.
- **S5 (Commit 5 · 1M-LOC LSP/MCP, Package Security & 6-Way DDC)**: Land Salsa 2022 + `fst` + 64B `IdentBloom` + MCP 2.0, zero-execution `GFCAS2-Pkg` `EffectManifest`, hermetic sysroot, `gift-tcb-core` Aeneas/Lean 4 `L2.5` extraction, GDPR PITR, and 6-way DDC; pass `RT-57..64`.
- **S6 (P2 Empirical Calibration & v1.0 Freeze)**: Complete P2-1..P2-4 real-corpus calibration backfill and sign the `Gift Core v1.0` release with its 3-binary verification manifest.

> **Bootstrap Crucible & Reality-Gap Anchors**: Exact digests for the self-hosting `compiler/zone_*/*.gift` sources, `self_host_crucible_manifest.json`, and `GAP-P0-1` (`subprocess.rs`) / `GAP-P0-2` (`det_collections.rs`) are anchored in `machine/repo_fused/repo_extra_anchors.json` and `appendices/C_REPO_REALITY_DELTA_94D27B90.md`.
