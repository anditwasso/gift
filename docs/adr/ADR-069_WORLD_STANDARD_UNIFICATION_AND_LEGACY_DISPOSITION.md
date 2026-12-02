> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md)

---
id: ADR-069
status: frozen
cell: I1..I5->O1..O4/SSOT
discipline: Meta/Standard-Unification
axis: Full-Convergence-And-Disposal
---

# ADR-069: Repository-Wide Standard Unification, Single-Spine Convergence, and Legacy Asset Disposition

- **Status**: `Accepted (Historical Gen 6 disposition baseline; physical retirement completed by ADR-070; Clean Spec v1.0 Dual-Wall architecture converged in ADR-076)`
- **Date**: 2026-11-27
- **Scope**: Repository directory hygiene, single-spine compiler convergence, ISO/IEC/IEEE 42010 documentation architecture, and final disposition of historical and redundant assets

## 1. Unified Single-Spine Compiler Baseline (Gen 6 Historical Record)

At the time of this decision, Gift converged onto a single four-layer authority chain and single compilation spine to eliminate dual-track documentation and implementation drift:

1. **Unified Surface Syntax**:
   - Three irreducible intent primitives (`Entity+Law`, `Causal Rule`, `World Boundary`) and six orthogonal intent slots.
   - Single `{ ... }` block delimiters, zero-conflict LL(1) grammar, pure bindings vs. explicit state transitions, and Perceus `refcount == 1` in-place reuse. (Subsequent syntax convergence proceeded through [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) and [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) before locking at the frozen 21-word Clean Spec v1.0 grammar in [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md).)
2. **Single Compilation Spine & Independent Verifier**:
   - Single frontend pipeline lowering into a unified SSA/IR spine and independent Wall 2 verification, with external OS/FFI dependencies quarantined behind Zone C firewalls (`catch_unwind` + `Untrusted<T>` + `within`).
   - Deterministic Wasm client boundary (`< 16 KiB` micro-client budget) and pure Rust operational control-plane primitives (`atomic_publish`, graceful drain, GDPR PITR tombstones).
   - Note: The earlier `{syn, sha2}` Wall 2 verifier and `GFC1 v2` certificate baseline recorded at Gen 6 were subsequently superseded by the air-gapped **0-external-dependency Wall 2 TCB** and **`GFC3-v1 Raw`** protocol locked in [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) and [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md).
3. **Honest Evolution Boundary**:
   - Legacy removal proceeded in phased gates tracked under [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) (now superseded) with open implementation gaps explicitly logged rather than obscured.

## 2. Canonical Asset Disposition Matrix

| Disposition Class | Asset Paths | Outcome | Rationale & Consumer Verification |
| :--- | :--- | :--- | :--- |
| **Permanently Deleted (Redundant / Cache Residue)** | `target/`, local IDE cache directories, transitional integration manifests, and duplicate legacy ADR lineage tables | **Physically Deleted** | Build caches, temporary agent scratch logs, and redundant indexes with zero active build or test consumers. |
| **Archived (Historical Governance & Ledgers)** | Transitional governance directories and convergence ledgers | **Read-Only Archived** | Enduring engineering governance rules were distilled into pure-ASCII [`GOVERNANCE.md`](../../GOVERNANCE.md), eliminating non-ASCII active paths and ledger drift. |
| **Physically Retired (Legacy Compatibility Kernel & Control Plane)** | `legacy/`, `crates/gift-author-kernel/`, legacy non-ASCII example directory, `schema/` | **Retired per `ADR-070`** | After 100% of enduring invariants were absorbed into active crates and normative specs, all four trees were removed from the active working tree under [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) (preserved in read-only Git history) and guarded by [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json). |
| **Active Single Source of Truth (SSOT)** | Normative `spec/` tree, `docs/adr/` ([`ADR_LINEAGE_MASTER.md`](ADR_LINEAGE_MASTER.md) and [`README.md`](README.md)), [`GOVERNANCE.md`](../../GOVERNANCE.md), `proofs/lean4/`, and [`Cargo.toml`](../../Cargo.toml) workspace crates | **Active & CI-Gated** | Enforced by automated zero-drift, link-integrity, pure-ASCII path, and Lean axiom-audit CI gates. |

## MECE & Normative Cross-References

- **Ten-Domain Industrial Closure**: [`RFC-004: Ten-Domain Industrial Closure`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **Dual-Axis MECE Constitution**: [`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Normative Core Specifications**: [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) · [`spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) · [`spec/README.md`](../../spec/README.md)
