> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)

---
id: ADR-070
status: frozen
cell: I1..I5->O1..O4/SSOT
discipline: Meta/Legacy-Retirement
axis: Zero-Residue-Dev-Readiness
---

# ADR-070: Retirement of `gift-author-kernel`, Removal of Legacy Trees, and Development Readiness Gate

- **Status**: `Accepted (Historical Gen 6 pre-development clean-slate baseline; subsequent surface and Dual-Wall convergence in ADR-072 / ADR-074 / ADR-076)`
- **Date**: 2026-11-27
- **Scope**: `Cargo.toml`, `crates/gift-author-kernel/`, `schema/`, `legacy/`, `examples/`, `config/`, `scripts/`, `docs/adr/`

## 1. Complete Invariant Absorption Verification (Absorb Before Retiring)

Prior to physical removal, all enduring engineering invariants from the remaining legacy design assets were absorbed into active normative specifications and pure Rust crates:

| Legacy Asset Source | Absorbed Enduring Invariants | Active Target Location |
| :--- | :--- | :--- |
| `crates/gift-author-kernel/` (51 source files / 32.1K LOC) | `core_closure_lock`, `merkle_slsa`, `dbsp_zset`, `escrow_crdt`, `epoch_migration_4d`, `pass5_causal_ui`, `lean_exporter`, `quint_exporter`, `bitemporal_chisholm` | Absorbed into active compiler, security, runtime, and verification crates |
| `schema/` (72 files / 908 KB) | Local replanning contracts, two-phase binding selection/locking, explicit target profiles, structured requirement traceability slots | Distilled into archived specs ([`docs/archive/README.md`](../archive/README.md#v01-corpus-disposition)) and normative Clean Spec v1.0 |
| `examples/reference-workspace/` (3 YAML files) | Controlled human-exemption TTL escape-hatch contract (issuer, scope, TTL, audit rationale, review) | Distilled into governance and verification boundary specs |
| `config/external-capabilities/` & retired verification scripts | External capability boundary registry and serial low-memory verification procedure | [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json) and active CI verification scripts |

## 2. Physical Retirement Manifest (Zero Active Consumers)

A repository-wide reference audit confirmed zero cross-crate dependencies on `crates/gift-author-kernel/` (`gift_author_kernel` references = `0`), with its internal `tests/reader.rs` being the sole remaining consumer of `schema/`, the legacy non-ASCII example directory, and `legacy/`. Accordingly, the following atomic retirement actions were executed:

- **Physically Removed**: `crates/gift-author-kernel/`, `schema/` (72 files), the legacy non-ASCII example directory (11 files, eliminating the last non-ASCII path in the active tree), `legacy/` (4 files), `examples/reference-workspace/` (3 files), `config/external-capabilities/`, `config/verification/`, legacy TypeScript isolation and transitional packaging scripts, and duplicate generated ADR registries.
- **Steady-State Naming**: Consolidated ADR lineage tracking into [`ADR_LINEAGE_MASTER.md`](ADR_LINEAGE_MASTER.md) covering the full ADR sequence without versioned filename suffixes.
- **Lossless Historical Preservation**: All pruned and retired trees remain permanently retrievable in read-only Git history.

## 3. Clean-Slate Workspace Baseline and Lineage Continuation

With legacy trees retired, the workspace entered main-spine development with 100% `#![forbid(unsafe_code)]` Rust 2024 crates, zero non-ASCII active paths, and zero-`sorry` Lean `4.36.0` proofs aligned with [`Cargo.toml`](../../Cargo.toml).

- **Subsequent Lineage**: Building on this zero-residue baseline, [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) and [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) carried forward surface syntax and `Outcome4` convergence (closing the gaps previously logged in superseded [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md)), culminating in the 27-crate Dual-Wall Clean Spec v1.0 architecture locked in [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) and [`ADR-077`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md).

## MECE & Normative Cross-References

- **Ten-Domain Industrial Closure**: [`RFC-004: Ten-Domain Industrial Closure`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **Dual-Axis MECE Constitution**: [`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Normative Core Specifications**: [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) · [`spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) · [`spec/README.md`](../../spec/README.md)
