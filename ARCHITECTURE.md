> **Language**: **English** | [简体中文](docs/i18n/zh-CN/ARCHITECTURE.md)

# Gift System Architecture

This document defines the compiler, runtime, verification, and domain architecture of the Gift workspace ([`Cargo.toml`](Cargo.toml)). Live per-crate dependencies, lockfile package totals, and Wall 2 SLOC counts are projected deterministically in [`docs/generated/SYSTEM_SNAPSHOT.md`](docs/generated/SYSTEM_SNAPSHOT.md) rather than duplicated here.

## 1. Dual-Wall Trust Boundary (Wall 1 vs. Wall 2)

Gift physically partitions its 27-crate workspace into two air-gapped trust walls enforced mechanically by [`scripts/check_star11_dag.py`](scripts/check_star11_dag.py) (`just dag`) and [`scripts/check_tcb_sloc.py`](scripts/check_tcb_sloc.py) (`just sloc`):

- **Wall 1 — Untrusted Compiler, Solvers, Runtime, and Ops (`12` crates)**: Frontend parsing (`crates/gift-syntax`), shared 128-bit GPQ-SSA `UpqNode` IR and optimization passes (`crates/gift-ir`), type/memory/effect/SMT verification lowering (`crates/gift-typeck`, `crates/gift-mem`, `crates/gift-effect`, `crates/gift-verify`, including optional external SMT/Z3 solver bridges), multi-target emission (`crates/gift-codegen`), deterministic VM runtime (`crates/gift-runtime`), LSP/MCP server (`crates/gift-lsp`), operations core (`crates/gift-ops-core`), and developer CLIs (`bin/giftc`, `bin/gift-ops`). Wall 1 MAY enable audited third-party dependencies behind explicit Cargo feature gates in [`Cargo.lock`](Cargo.lock).
- **Wall 2 — Isolated Verification TCB (`15` crates, `0` external dependencies)**: `crates/gift-tcb-core` (`#![no_std]`, dependency out-degree `0`, `GFC3-v1` proof checker), `12` `#![no_std]` domain microkernels (`tcb/gift-mk-*`), `tcb/gift-verdict-mux` (`#![no_std]` 4-gate fail-closed multiplexer), and the standalone CLI `bin/gift-verifier`. Wall 2 accepts zero incoming edges from Wall 1, imports zero third-party crates, enforces `#![forbid(unsafe_code)]`, and enforces `0` inline `#[cfg(test)]` in `src/` with zero arbitrary LOC/SLOC caps ([`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md)).

```text
Wall 1 (Untrusted Compiler, SMT/Z3 & Runtime)     Wall 2 (Isolated TCB Island, 0 External Deps)
=============================================     =============================================
bin/giftc ──> crates/gift-{syntax,typeck,         bin/gift-verifier
               mem,effect,verify,codegen,            ├──> tcb/gift-verdict-mux (#![no_std])
               runtime,lsp} ──> gift-ir              ├──> 12 x tcb/gift-mk-*   (#![no_std])
bin/gift-ops ─> gift-ops-core ─> gift-ir             └──> crates/gift-tcb-core (#![no_std], out=0)
                     │                                                ▲
                     └──── Untrusted Artifact + GFC3-v1 Cert ─────────┘
                     (Zero Cargo dependency edges cross from Wall 1 into Wall 2)
```

## 2. Six-Layer Runtime Stack

The Wall 1 runtime (`crates/gift-runtime`) is organized as a strictly acyclic six-layer stack separating memory hygiene, OS capabilities, standard-library host bridges, execution engines, and deterministic simulation:

| Layer | Responsibility | Key Invariant |
| :--- | :--- | :--- |
| **L0 — Secret Memory & FFI Boundary** | Hardware-aligned secret buffers, volatile zeroization, and foreign ABI quarantine | Zero secret leakage across FFI (`E-ABI-SECRET-EXPORT`); `Secret<T>` isolated from public serialization |
| **L1 — Arenas, `SecretArena` & Structured Scheduler** | Perceus/bounded arenas, `SecretArena` lifecycle, structured nursery scheduler (`FailFast`/`CollectAll`/`RaceFirstOk`), and `SIGTERM` quiesce coordinator | Deterministic scheduling (`PCT-d`), `NoCancelRegion` protection, and Head-Pinned `SuppressedCleanupRing<4>` |
| **L2 — `OsKernelHost` Capability Gate** | Deny-by-default host authority bitmask (`AllowNet`, `AllowFs`, `AllowClock`, `AllowEnv`, `AllowSubproc`, `AllowFfi`, `AllowAi`) | Undeclared package capabilities fail statically (`E-PKG-CAP-EXCEEDED`); wall-clock banned in deterministic deadlines |
| **L3 — `StdHostBridge` (`std.*`)** | Host service implementations backing the 58 modules in [`std/MANIFEST.json`](std/MANIFEST.json) | All external outputs return wrapped in `Untrusted<T>` at the ingress seam |
| **L4 — `UpqVm` & Native Host ABI** | Deterministic bytecode/SSA evaluator and `GFABI1` native host bridge | Bit-exact `ArithFault` (`0x0010..0x0015`) and `Outcome4` (`Ok(0) < Fail(1) < Cancel(2) < Halt(3)`) semantics |
| **L5 — `SimHost`, DST & Differential Oracle** | Deterministic simulation (`GFTREC01` replay), fault injection, and `--verify-diff` pre/post-opt equivalence | Bit-identical `CausalFrame` and `causal_hash_blake3` across supported target architectures |

## 3. Three-Zone Selective Control and Rust 2024 Zone Partition

Gift enforces **Three-Zone Selective Control** (`ZoneA <: ZoneB <: ZoneC`, plus pure zone-polymorphic `PolyZone` helpers), physically mirrored in ejected Rust 2024 workspaces ([`docs/reference/RUST_2024_ZONE_PARTITION.md`](docs/reference/RUST_2024_ZONE_PARTITION.md)):

| Zone | Ejected Crate / Role | Isolation, Memory & Verification Contract |
| :--- | :--- | :--- |
| **`Zone A`** | `core_domain/` (Core Decision Kernel) | `#![no_std]`, `#![forbid(unsafe_code)]`, `0` external deps, terminating, bounded stack (`<= 16 KiB` default), `never: CowClone`, `Proven` (`T2`) target |
| **`Zone B`** | `app_workflow/` (Managed Orchestration) | `#![forbid(unsafe_code)]`, algebraic effects (`by ...`), `PersistedCPS` (`GSP2`), structured concurrency, `Proven` or gated `Dst` evidence |
| **`Zone C-Safe`** | `host_runtime/` (Safe Rust Host Adapters) | `#![forbid(unsafe_code)]`, validates `Untrusted<T>` ingress, enforces `CryptoSecret` vs. `PrivacyPhi` Dual Taint separation, hosts `catch_unwind` Panic Firewall |
| **`Zone C-UnsafeFFI`** | Quarantined Foreign / Hardware Shims | Isolated C/C++/OS/MMIO bindings strictly behind `GFABI1`/`GFPORT1` (`S4`) or Wasm-Det/RLBox sandboxes; always `Trust` (`T0`) evidence |

Cross-zone traffic passes strictly through four canonical seams (`S1` Ingress `ZoneC -> ZoneB`, `S2` Validation `ZoneB -> ZoneA`, `S3` Effect Dispatch `ZoneB -> ZoneC-Safe`, and `S4` Foreign Quarantine `ZoneC-Safe -> ZoneC-UnsafeFFI`), preventing reverse calls (`E-ZONE-BOUNDARY`) and evidence laundering (`E-VER-LAUNDER`).

## 4. Execution, Compilation, and Verification Planes

| Subsystem | Role | Normative & Source Owners |
| :--- | :--- | :--- |
| **Syntax & Core IR** | Frozen 21-word LL(1) surface grammar (`17` global, `2` contextual, `2` loop-only) and 128-bit `UpqNode` SSA spine (`101` opcodes) with deterministic `BTreeMap`/`BTreeSet` storage | [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`](spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) · [`crates/gift-ir`](crates/gift-ir/) |
| **Static Semantics & Cost** | `JPI_5` Rank-1 principal inference, 5-axis `CapVec5`, Dual Taint Lattice (`Clean`, `Untrusted`, `PrivacyPhi`, `CryptoSecret`), `Outcome4` vs. `UnwindTier`, 6x6 recovery (`R1`–`R8`), CALM, and Calf/AARA cost semantics | [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`spec/02_OPERATIONAL_AND_COST_SEMANTICS.md`](spec/02_OPERATIONAL_AND_COST_SEMANTICS.md) · [`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`](spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) |
| **Code Generation & Interop** | Direct native/Wasm/SPIR-V/Rust-0 emitters, Cranelift ELF object backends, `giftc eject` 3-Zone Rust 2024 workspaces, and `giftc bindgen` (`rust`, `ts`, `py`, `wit`) | [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [`docs/guides/CODEGEN_AND_TARGETS.md`](docs/guides/CODEGEN_AND_TARGETS.md) · [`crates/gift-codegen`](crates/gift-codegen/) |
| **Independent Verification (`T0`–`T3`)** | Unified `T0` (wire parity), `T1` (Lean 4 abstract models), `T2` (Wall 2 `gift-verifier` over `GFC3-v1` + 4-gate microkernels), and planned `T3` (mechanized compiler refinement) | [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md) |
| **AI-Native Observability** | Single-SSOT `gift.causal_quadruple.v1` (`GFTSPAN1`, MARCO MUS/MCS, `decide` resolution) powering `--llm-compact`, SARIF, LSP 3.17, and 8 MCP 2.0 tools | [`spec/causal_quadruple.schema.json`](spec/causal_quadruple.schema.json) · [`llms-spec.txt`](llms-spec.txt) · [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) |

### Assembly, Identity, and Invalidation

For a configured port binding, validate one selected provider against the declared interface and capability budget. Keep the assembly decision at its owner and derive manifests or graphs from it. A deployment or diagram view can propose a change to the assembly but applies it only through a reviewed and validated source transaction. Real provider resolution, denial, and readback belong to [production acceptance](OPEN_GAPS.md#historical-obligation-routing).

Preserve semantic identities across projection and code generation. Digests commit to a particular representation or revision; identity, content digest, and evidence cache key therefore carry distinct fields. Cache reuse MUST bind the source revision, tool and policy versions, applicable configuration, and evidence inputs. Dependency invalidation follows the interface facts actually consumed, including type, effect, or proof facts when they affect a consumer ([`docs/architecture/README.md`](docs/architecture/README.md)).

When reviewing removal or a cross-module transformation, use the checked symbol and dependency graph. Exported names, foreign symbols, and persisted state or decoder versions are reachability roots even when no local call references them. Check shadowing and conflicts, migrate dependent callers, and verify type, effect, stored-state, and ABI compatibility before changing the authoritative source. Multi-file changes to a published boundary require an atomic integration or a staged compatibility transition whose incomplete states can be recovered ([delivery acceptance](OPEN_GAPS.md#historical-obligation-routing)).

## 5. Zero-Keyword Ten-Industry Domain Architecture (`D01`–`D10`)

Gift Core v1.0 covers ten mutually exclusive, collectively exhaustive (MECE) industrial domains—from finance/clearing (`D01`), cloud/SaaS (`D02`), cryptography/LangSec (`D03`), safety-critical embedded/automotive/aerospace (`D04`), and ERP/supply chain (`D05`) through scientific/AI (`D06`), games/DSP (`D07`), healthcare/MedTech (`D08`), telecom/networking/storage (`D09`), and local-first UI/Wasm/DevTools (`D10`)—with **`+0` global keywords** and **`+0` Wall 2 TCB SLOC**. Domain invariants compose existing primitives (`Decimal<S>`, `unit`, `Outcome4`, `CapVec5`, Dual Taint, `PersistedCPS`, `BufLease`, `CALM`, AARA/Calf, and existing Wall 2 microkernels) as documented in [`docs/domains/README.md`](docs/domains/README.md) and codified in [`docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md).

## 6. MECE Concept Boundary Constitution and Visual Architecture Atlas

- **MECE Concept Boundary Constitution ([`RFC-005`](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md))**: Governs all ten architectural pillars under the **Dual-Axis MECE Law**—pairwise-disjoint, collectively exhaustive sibling partitions (Containing Boundary) paired with total, fail-closed internal state machines and lattices (Intrinsic Boundary), anchored to single machine-readable registries (`spec/machine/*.json`, `Cargo.toml`, `std/MANIFEST.json`).
- **Visual Architecture Atlas ([`docs/diagrams/README.md`](docs/diagrams/README.md))**: Provides 28 source-controlled, dual-theme Mermaid diagrams (`G01`–`G28`) spanning entry mental models (`L0`), core algebra and zones (`L1`), compiler spine and Wall 2 dataflow (`L2`), proof tiers and security (`L3`), and AI-native causal tooling and documentation IA (`L4`).

## 7. Build Profiles and Feature Lanes

Wall 1 includes direct emitters and delegates selected targets to feature-gated industrial backends. The [toolchain reference](docs/reference/TOOLCHAIN.md#2-build-feature-profiles-wall-1-dual-lane-vs-wall-2-zero-dep) details package-level feature selections and dependency closures, and the [workspace snapshot](docs/generated/SYSTEM_SNAPSHOT.md#workspace-topology) maps each feature to its declaring manifest.

## 8. Canonical References

- End-to-end compilation pipeline & ISO 42010 viewpoints: [`docs/architecture/README.md`](docs/architecture/README.md)
- Dual-Axis MECE Concept Boundary Constitution: [`docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- Ten-Industry Domain Closure & Dual Taint Lattice: [`docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [`docs/domains/README.md`](docs/domains/README.md)
- Rust 2024 Zone Partition & Ejection Contract: [`docs/reference/RUST_2024_ZONE_PARTITION.md`](docs/reference/RUST_2024_ZONE_PARTITION.md)
- Visual Architecture Atlas (`G01`–`G28`): [`docs/diagrams/README.md`](docs/diagrams/README.md)
- Normative language & VM contract: [`spec/README.md`](spec/README.md) · [`BOUNDARY_MANIFEST.json`](BOUNDARY_MANIFEST.json)
- Architectural Decision Records: [`docs/adr/README.md`](docs/adr/README.md)
- Live crate, dependency, SLOC, and CLI inventory: [`docs/generated/SYSTEM_SNAPSHOT.md`](docs/generated/SYSTEM_SNAPSHOT.md)
