---
id: ADR-LINEAGE-MASTER-001-065
title: Gift Immutable Architecture Decision Lineage Master (ADR-001 to ADR-065)
version: v2.9
status: frozen
date: 2026-11-26
format: MADR v3.0 / ISO/IEC/IEEE 42010:2022 Clause 5.8
ssot_layer: 1
coverage: ADR-001..ADR-065
---


# Gift Immutable Architecture Decision Lineage Master (`ADR-001` – `ADR-065`)


> **Governance Iron Law**: Historical ADRs are never deleted or renumbered. Superseded clauses are explicitly marked `Superseded` with forward pointers forming an auditable DAG across all 5 evolution generations (`60 Accepted` / `5 Superseded`).


## Evolution Generations Overview


| Generation | Version | ADR Range | Count | Core Architectural Theme | Status |
| :--- | :---: | :---: | :-: | :--- | :--- |
| **Gen 1** | `v0.x` | `ADR-001`–`ADR-013` | 13 | Core kernel, falsification SOP, Rule 34 M0 5 primitives, exclusion axioms, pure Rust & supply-chain bans | 13 Accepted |
| **Gen 2** | `v1.0` | `ADR-014`–`ADR-042` | 29 | 9-Crate single-spine compiler, wire codecs (`GFTSPAN1`/`GFI1`/`GFC1`/`GFCBOR1`), MVS-2A, Wall 2, `gift-vm`, numerics, IFC, CPS/CALM, 8-prefix diagnostics | 28 Accepted / 1 Superseded (`ADR-040`) |
| **Gen 3** | `v2.0` | `ADR-043`–`ADR-055` | 13 | Gift Ω 3-primitive minimal syntax, Flow-SMT bitwidth synthesis, ISO 42010 SSOT fusion | 10 Accepted / 3 Superseded (`ADR-044`, `ADR-053`, `ADR-054`) |
| **Gen 4** | `v2.4+` | `ADR-056`–`ADR-064` | 9 | `FE-01..FE-07`, 14 frozen global keywords, single `{ ... }` block mode, 4×4 16-cell proof closure (`ADR-063`), Shannon 6-slot optimality (`ADR-064`) | 8 Accepted / 1 Superseded (`ADR-057` indent clause) |
| **Gen 5** | `v2.7–v2.9` | `ADR-065` | 1 | All-45 backlog convergence, standalone Wall 2 TCB (`gift-verifier`), Zone C firewall, `SPEC-M6` `<16 KiB` Wasm (`6,149 B`), pure-Rust `gift-ops` & TS physical quarantine | 1 Accepted |


## Key Supersession Chains
- `ADR-040` (30-keyword surface) → `ADR-043`/`ADR-044` (3 primitives / 12 keywords) → `ADR-063`/`ADR-064` (14 frozen global keywords + 3 contextual + 2 loop-scoped).
- `ADR-053` / `ADR-057` (dual `{ ... }` + `:` indent mode) → `ADR-063`/`ADR-064`/`ADR-065` (single `{ ... }` block mode, `<= 44` strict LL(1) rules in `Gift14_Complete44LL1Grammar.lean`).
- `ADR-054` (transitional dual CLI/frontend) → `ADR-061` (`FE-06` unified `giftc` CLI) → `ADR-065` (12-crate pure-Rust workspace + `legacy/sec-ts-control-plane/` physical quarantine).


## Full Spec Domain Binding (`SPEC-M1`–`SPEC-M8`, `SPEC-INFO-01/02`)
- `SPEC-M1` Lexer & Physical (`ADR-028`, `ADR-044`, `ADR-045`, `ADR-057`)
- `SPEC-M2` Syntax, LL(1) CST & Fmt (`ADR-043`, `ADR-051`, `ADR-053`, `ADR-056`, `ADR-063`, `ADR-064`)
- `SPEC-M3` Scope, Modules & Edition (`ADR-013`, `ADR-024`, `ADR-039`, `ADR-049`, `ADR-050`, `ADR-058`, `ADR-059`)
- `SPEC-M4` Semantics, Types, Memory & Proofs (`ADR-002`, `ADR-004`, `ADR-012`, `ADR-014`, `ADR-016`–`ADR-027`, `ADR-029`–`ADR-030`, `ADR-034`, `ADR-046`–`ADR-048`, `ADR-052`, `ADR-060`)
- `SPEC-M5` Toolchain, CLI, LSP & SSOT (`ADR-001`, `ADR-003`, `ADR-007`, `ADR-011`, `ADR-036`–`ADR-038`, `ADR-041`, `ADR-055`, `ADR-061`, `ADR-062`)
- `SPEC-M6` UI/Client Boundary & `<16 KiB` Wasm (`ADR-042`, `ADR-065`)
- `SPEC-M7` `Rust-0` Syntax Boundary & Wall 2 TCB (`ADR-017`, `ADR-018`, `ADR-020`, `ADR-021`, `ADR-022`, `ADR-065`)
- `SPEC-M8` 16-Cell Proof Matrix, 30 Theories & Crucible (`ADR-063`, `ADR-064`, `ADR-065`)