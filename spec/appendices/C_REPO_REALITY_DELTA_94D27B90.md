> **Language**: **English** | [简体中文](../../docs/i18n/zh-CN/spec/appendices/C_REPO_REALITY_DELTA_94D27B90.md)

# Appendix C · Historical Baseline Commit Reality-Delta Audit vs. Current Verified Repository State

This appendix preserves the empirical reality-delta audit anchor against the read-only historical baseline repository (prior baseline commit: 14 crates, 624 `.rs` files / `504,749 LOC` + 81 `.lean` files / `30,823 LOC` with 0 `sorry`) and contrasts it with the current verified repository baseline (see [09 Workspace & Execution Plan](../09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) §7 for the detailed execution plan and [`OPEN_GAPS.md`](../../OPEN_GAPS.md) for remaining engineering gaps).

## 1. Current Verified Repository State Snapshot

Compared against the historical baseline commit, the current Dual-Wall workspace has landed and verified the following baseline:

| Dimension | Historical Baseline (prior baseline commit) | Current Verified Repository State | Notes & Honesty Boundaries |
| :--- | :--- | :--- | :--- |
| **Rust Workspace Topology** | 14 crates (Wall 2 depended on `syn`/`sha2`) | **27 Rust crates** (11 core compiler/runtime/LSP/ops + 13 zero-external-dep Wall 2 TCB + 3 CLI) | `#![forbid(unsafe_code)]` across all entrypoints; Wall 2 maintains 0 external dependencies and physical air-gap |
| **Automated Test Suite** | Partial baseline tests | **911 / 911 tests passing** | Covers lexing, typing, MemIR, codegen, differential oracle, and Wall 2 micro-kernels |
| **Core & Formal Specifications** | Drafts and scattered docs | **14 Clean Spec + POPL formal specifications** | Single source of truth (`spec/`) backed by machine-readable manifests and static consistency checks |
| **Industry Domain Specs** | 0 documents | **10 industry domain architecture specs** (`docs/domains/D01..D10`) | Zero added global keywords, zero Wall 2 TCB bloat |
| **Lean 4 Formal Proofs** | 81 `.lean` files (L1 abstract model) | **96 Lean 4 files / 1,775 public theorems** (0 `sorry`, 0 custom `axiom`) | Covers Level 1 abstract models + Level 2 wire/IR refinement + T0 constant parity; Level 3 mechanical Rust source extraction remains tracked in `OPEN_GAPS.md` |

## 2. Historical Baseline `GAP-P0-1`..`GAP-P0-8` Audit Anchors & `S1`–`S6` Remediation Comparison

| Gap ID | Historical Baseline (prior baseline commit) Reality Issue | Corresponding `S1`–`S6` Remediation & Current Progress |
| :--- | :--- | :--- |
| **`GAP-P0-1`** | **Fake SMT proofs**: `gift-v1-frontend/.../smt_portfolio.rs:84-289` never spawned Z3/cvc5 and fabricated `GFC1-V2-ALETHE`, while `gift-verifier/src/smt_worker_pool/subprocess.rs` had an unwired real subprocess pool | `S3`: Removed fabricated branch and established independent `GFC3-v1 Raw` verification; full arbitrary source-contract SMT VC lowering remains tracked in `OPEN_GAPS.md` (`GAP-V3-01`) |
| **`GAP-P0-2`** | **Zone A zero-heap split-brain**: `collections_lowering.rs:146-254` lowered `BoundedVec` onto heap `Vec::with_capacity`, while `gift-runtime-ledger/src/collections/det_collections.rs` had an unwired `no_std` zero-heap implementation | `S3`: Switched to `no_std` zero-heap static SoA contracts enforced by Gate 0 (`gift-mk-src-za`) and Gate 2 (`gift-mk-memir`) for zero heap allocation and `<= 16 KiB` stack bounds |
| **`GAP-P0-3`** | **Backend fragmentation**: 4 intertwined `Rust-0` emitters (`~37K LOC`) with 0 hits for Direct-IR backends (`Wasm-Det`/`RV64IMAC`/`Cranelift`) | `S4`: Consolidated into the unified `gift-codegen` multi-target Direct-IR emitter (ELF64/PE64/Mach-O64/RV64/Wasm-Det/SPIR-V/Cranelift), relegating `Rust-0` to optional Three-Zone ejection and `giftc bindgen` interop |
| **`GAP-P0-4`** | **Wall 2 dual-track duplication & `syn` coupling**: `gift-verifier` and `gift-kernel-checker` each maintained `rust0_ast_verifier.rs` and depended on `syn = "3.0.10"` | `S1`: **Closed** — stripped `syn`/`sha2` completely and built the physically air-gapped island `gift-tcb-core` (0 external deps) + 12 domain micro-kernels + `gift-verdict-mux` + `gift-verifier` |
| **`GAP-P0-5`** | **5-way frontend lexer fragmentation**: `lib.rs` exported a 30-word legacy `core_lexer`; 22 call sites invoked permissive `unified_lexer::lex(` allowing legacy `@` attributes, with 0 calls to strict `lex_strict_p1(` | `S2`: **Closed** — consolidated onto the single 21-word (17 global + 2 contextual + 2 loop-only) strict `LL(1)` `gift-syntax` frontend that lexically rejects `@`, `;`, `/* */`, `?.`, and `unsafe` |
| **`GAP-P0-6`** | **0 hits for core lower-bound algorithms**: `LexBFS=0`, `Octagon=0`, `AARA=0`, `CEGAR=0`; `perceus_reuse_lower.rs` silently fell back to `CowFallback` | `S3`: Landed zero-dependency core algorithms (Chordal LexBFS-PEO + George-Appel IRC, E-Graph, SCCP/GVN/LICM, GCM, Polyhedral/SLP) and enforced Zone A `cow_fallback_count == 0` in `gift-mk-memir` |
| **`GAP-P0-7`** | **0 hits for OS survival & stdlib + fake `zeroize`**: `gift-security/src/lib.rs:272-290` used a hand-rolled `black_box` wipe loop with industrial permissive crates unwired | `S4`/`S5`: Established the 4-tier Anti-NIH permissive wheel isolation constitution (`default-features = false`) and specified non-elidable `SecretArena` zeroization and `SIGTERM` dual-ring shutdown semantics |
| **`GAP-P0-8`** | **Lean 4 stalled at L1 abstract model**: 71 leaf modules with 0 `sorry`, no source extraction or `L3` translation validation | `S5`/`S6`: Expanded to **96 Lean 4 files / 1,775 public theorems** (0 `sorry`, 0 custom `axiom`, including Level 2 wire/IR refinement and T0 constant parity); Level 3 mechanical extraction continues to be tracked in `OPEN_GAPS.md` |

## 3. Machine-Fused Anchor Manifest (`machine/repo_fused/` Historical Index)

- `machine/repo_fused/stdlib_58_manifest.json`: Full signature and hash index of the 58 `std/*.gift` standard library modules (6,342 lines) from the historical baseline repository.
- `machine/repo_fused/contracts_index.json`: Index of the 7 `contracts/*` specifications from the historical baseline repository.
- `machine/repo_fused/repo_diagnostics_crosswalk.json`: Preserves import status of 231 historical baseline diagnostics (`DIRECT_MATCH` 3 / `MAPPED_TO_V1` 111 / `RETIRED_LEGACY` 117). These counts reflect import provenance; normative diagnostic semantics are governed by `machine/diagnostics_v1.json` and actual emission sites.
- `machine/repo_fused/repo_governance_fusion.json`: Historical governance snapshot (`TRUST_BOUNDARY.md`, `OPEN_GAPS.md`, `BOUNDARY_MANIFEST.json`).
- `machine/repo_fused/repo_extra_anchors.json`: Indexes historical reference anchors, self-hosting compiler sources `compiler/zone_*/*.gift`, and `GAP-P0-1`/`GAP-P0-2` remediation anchors (`subprocess.rs`, `det_collections.rs`).
- `machine/proof_registry_v1.json`: Machine-readable proof registry index; the current full Lean 4 proof tree contains **96 `.lean` files / 1,775 public theorems** (`lake build` + `lake exe axiom-check` with 0 `sorry` and 0 custom `axiom`).
