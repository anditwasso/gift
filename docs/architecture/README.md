> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/architecture/README.md)

# Gift Compiler, Runtime, Industry Domains & Independent Verification Architecture Atlas (ISO 42010)

This page is the **Plane 3 Architecture Viewpoint Atlas**, connecting the end-to-end compilation pipeline, 6-layer acyclic runtime stack, 3-binary privilege split, 4-tier wheel quarantine, unified `T0`–`T3` proof tiers, and zero-keyword 10-industry domain architecture into a single authoritative guide. The normative language definition lives in [Clean Spec v1.0](../../spec/README.md), workspace boundaries and dependency closures live in [root ARCHITECTURE.md](../../ARCHITECTURE.md), the threat model lives in [Security & Threat Model Reference](../reference/SECURITY_AND_THREAT_MODEL.md), live crate/SLOC/CLI inventories are projected in [System Snapshot](../generated/SYSTEM_SNAPSHOT.md), and verification gate entrypoints live in [`scripts/README.md`](../../scripts/README.md).

## 1. End-to-End 27-Crate Compilation Pipeline, 6-Layer Runtime Stack & Dual-Wall Trust Boundary

```text
  [.gift Source (21-word LL(1), Zero @/; / /* */ · 10 Industries D01-D10, +0 Keywords)]
        │
        ▼  gift-syntax (SWAR Lexer + AsiMachine + Pratt/LL(1) + CST + Lowering)
  [UpqModule: 128-bit (16B) UpqNode SSA Spine, 101 Opcodes, BTreeMap/BTreeSet]
        │
        ├──► gift-typeck (HM/Jpi5 + B^5 CapMask + Decimal<S>/unit + Maranget + Tarjan SCC)
        ├──► gift-mem    (PlaceTrie + 64-loan NLL + 3-state Perceus + Bounded collections)
        ├──► gift-effect (EffectRow + BufLease DMA + Outcome4 + R1..R8 + PersistedCps/CALM)
        │
        ▼  gift-ir Middle-End (unified_kernel + PassManager: IPO -> SCCP/GVN/LICM -> E-Graph -> GCM -> Polyhedral/SLP -> Pettis-Hansen -> ReprSynth -> Structurizer)
        │
        ├──────────────────────────────┬──────────────────────────────┬──────────────────────────┐
        ▼                              ▼                              ▼                          ▼
  [gift-codegen · 4-Tier Wheels] [gift-runtime · 6-Layer Stack] [gift-verify (Wall 1)]     [gift-lsp / gift-ops]
  • Tier 1 Direct (7 targets)    • L0: gift-secret-mem / ffi    • range_cert (i128 +       • GFI2-GUA / PRIV / SRC
  • Tier 2A Cranelift + Wasm     • L1: Arena/SecretArena/Sched    CEGAR Octagon)           • LSP 3.17 & 8-tool MCP
  • Tier 2B Rust-0 (9-pass,      • L2: OsKernelHost 13-bit Cap  • Nelson-Oppen + AARA LP   • MVS, GFCAS2, 6-Way DDC
    3-Zone, R01-R16 10,000bps)   • L3: StdHostBridge (58 std.*) • MARCO MUS + GFC3 emit    • PITR, SPDX/CDX SBOM
  • Tier 3 Zone C 21/21 wheels   • L4: UpqVm + NativeHostABI                               • 3-Binary: giftc |
                                 • L5: SimHost/Jepsen/Oracle                                 gift-verifier | gift-ops
        │                                                             │
        └──────────────(Untrusted Artifact + GFC3-v1 Cert)────────────┘
 ══════════════════════════════ WALL 1 / WALL 2 AIR-GAP (0 External Deps) ══════════════════════════════
                                        │
                                        ▼
  [Tier 0 · Wall 2 TCB Island (`15` crates, `#![forbid(unsafe_code)]`, `#![no_std]` libs, 0 src/ tests)]
  • Gate 1: gift-tcb-core (GFC3-v1 + I256 + SHA-256, hard security invariants + neutral SLOC telemetry)
  • Gates 2–4: 12 × tcb/gift-mk-* microkernels + gift-verdict-mux (0 external deps, bounds-checked)
  • Standalone CLI: bin/gift-verifier (all 4 gates externally invocable)
```

## 2. Core Compilation, Execution & Cross-Cutting Paths

| Pipeline Stage / Responsibility | Input -> Output Transformation | Current Authoritative Entrypoint & Evidence Boundary |
| :--- | :--- | :--- |
| **Frontend & Semantic Checking** | `.gift` source -> Tokens / lossless CST -> `UpqModule` -> static type, borrow, and effect checks | [`compile_frontend`](../../bin/giftc/src/main.rs) · [Lexer & Grammar](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [Intent vs. Representation Separation](PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) |
| **Middle-End Shared Kernels & Optimizations** | Checked `UpqModule` -> deterministic domtree/lattice/congruence/GCM/vectorization/layout-optimized IR | [Dual-Track Backend & 4-Tier Wheel Isolation](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) · [4+1 Mother Algebra & 5 Shared Kernels](UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [95-Algorithm Universe Ledger](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) |
| **6-Layer Runtime Stack & Differential Oracle** | `UpqModule` -> L0–L5 acyclic runtime execution & capability sandbox; `--verify-diff` captures `Return`/`Trap` terminals and step equivalence | [Security & Threat Model Reference](../reference/SECURITY_AND_THREAT_MODEL.md) · [CLI Current Behavior](../reference/CLI_REFERENCE.md#giftc-commands) · [Verification & Proof Matrix](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) |
| **Multi-Target Native & Bytecode Emission** | Optimized `UpqModule` -> Direct-IR 7 targets / Cranelift ELF objects / 4-language `bindgen` | [Build Targets](../reference/CLI_REFERENCE.md#build-targets) · [Multi-Target Codegen Standard](MULTI_TARGET_CODEGEN_STANDARD.md) |
| **Rust-0 & Three-Zone Workspace Ejection** | `UpqModule` + Wall-1 `VerifiedRange` -> single-file `rust0` or Three-Zone acyclic workspace (`core_domain` / `app_workflow` / `host_runtime`) | [Rust-0 Standard & Live Boundary](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) · [Asymptotic Complexity & Zone C 21/21 Wheels](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) · [Decidability & HIR-01..09](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) |
| **Independent Wall-2 TCB Verification (`T0`–`T3`)** | Candidate `GFC3-v1` certificate + artifact SHA-256 -> `gift-verifier` independent check; `T0` const parity / `T1` Lean abstract models / `T2` artifact verification / `T2.5` cross-extraction / `T3` certified extraction | [Trust Boundary](../../TRUST_BOUNDARY.md) · [Bootstrap & Trust Boundary Strategy](BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md) · [End-to-End Verification Gaps](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) |
| **3-Binary Editing, Operations & Release** | `giftc` (dev/build/LSP 3.17/8-tool MCP 2.0/local `pkg`) · `gift-verifier` (Wall-2 verdict) · `gift-ops` (6-way DDC/PITR/SBOM/probes/replay) | [Testing, Diagnostics & IDE Guide](../guides/TESTING_AND_DIAGNOSTICS.md) · [Security Operations Guide](../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) · [Release Procedure](../governance/REPOSITORY_HYGIENE.md#release-procedure) |
| **10-Industry Zero-Keyword Domain Architecture (`D01`–`D10`)** | Finance, Cloud/SaaS, Security/PQC, Embedded/Safety-Critical, ERP/Supply Chain, Scientific/AI, Games/DSP, Healthcare, Telecom/Storage, Local-First/UI/Wasm/DevTools | [10-Industry Domain Atlas (`docs/domains/README.md`)](../domains/README.md) (`+0` global keywords, `+0` Wall-2 TCB crates) |

## 3. ISO 42010 Stakeholder Viewpoint Routing

| Stakeholder / Engineering Concern | Core Questions Addressed | Primary Plane 3 Architecture Spec & Evidence Authority |
| :--- | :--- | :--- |
| **Language Architects & Spec Authors** | How are human intent and machine representation orthogonally separated? Which decisions MUST NOT be silently mechanized? | [`PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) (`HIR-01`–`HIR-09`) |
| **Middle-End Optimization & Algorithm Engineers** | Which passes share the same algebraic kernel? Which module and complexity bound owns each algorithm `#001`–`#095`? | [`UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) |
| **Backend & Rust-0 Codegen Engineers** | How is 4-tier wheel quarantine layered? How are `R01`–`R16`, `R-01`–`R-03`, and the 21/21 Zone C wheels gated? | [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) · [`MULTI_TARGET_CODEGEN_STANDARD.md`](MULTI_TARGET_CODEGEN_STANDARD.md) · [Rust-0 Codegen Standard](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) |
| **Security Auditors & Verification Engineers** | How are Wall 1 and Wall 2 physically air-gapped? Where are the 6-layer runtime stack, dual-taint lattice, and `T0`–`T3` proof tiers defined? | [`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md`](BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md) · [`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) |
| **Industry Application Architects (`D01`–`D10`)** | How do all 10 industries map onto Three-Zone primitives with `+0` global keywords and `+0` Wall-2 TCB bloat? | [`docs/domains/README.md`](../domains/README.md) · [`WASM_PLAYGROUND_G1_SPEC.md`](WASM_PLAYGROUND_G1_SPEC.md) |
| **Systems Integration & SRE Engineers** | Where are the 27-crate dependency DAG, 3-binary surface, recovery acceptance criteria, and historical views traced? | [`ARCHITECTURE.md`](../../ARCHITECTURE.md) · [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md) · [Operations & Recovery](../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) · [Retired File Inventory](../archive/README.md#retired-file-inventory) |

## 4. Cross-Viewpoint Modeling & Evidence Discipline

Every viewpoint MUST explicitly declare its concerns, semantic entities, and evidence boundaries (historical static DOT/Mermaid/SVG/SysML/PNML/PLCopen artifacts are archived in [`docs/archive/README.md`](../archive/README.md#retired-file-inventory)):

- **No Cross-Layer Entity/Edge Mixing**: System context, module source dependencies, Cargo crate DAGs, the 6-layer runtime stack, and live process topologies each maintain distinct node and edge types; call edges originate from resolved symbols, control-flow edges from block terminators, and deployment edges from verified configuration and readback.
- **Behavioral & Recovery Properties Preserved**: Reconstructed state-machine, sequence, or compensation views MUST preserve guards, timeout budgets, idempotency keys, compensation order, resource ceilings, and failure assumptions.
- **Strict Separation of Unified `T0`–`T3` Proof Tiers**: `T0` byte-exact wire-constant parity, `T1` Lean 4 abstract model proofs, `T2` independent Wall-2 artifact verification and differential oracles, `T2.5` Rust-to-Lean cross-extraction equivalence, and `T3` end-to-end mechanically certified refinement each belong to their respective authoritative entrypoints and MUST NEVER be conflated.

[Documentation Portal](../README.md) · [10-Industry Domain Atlas](../domains/README.md) · [ADR Catalog](../adr/README.md) · [Lean Theorem Index](../../proofs/THEOREM_INDEX.md)
