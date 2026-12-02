> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-079_LAYERED_MECE_OPEN_SOURCE_LICENSING_AND_CLA.md)

---
id: ADR-079
title: "Layered MECE Open-Source Licensing Architecture, Contributor License Agreement (CLA) & Mechanical Compliance Gates"
status: accepted
date: 2026-12-03
generation: "Gen 6"
spec_domain: "Governance/Licensing/Supply-Chain-Compliance"
supersedes: []
superseded_by: []
depends_on:
  - ADR-075
  - ADR-078
---

# ADR-079: Layered MECE Open-Source Licensing Architecture, Contributor License Agreement (CLA) & Mechanical Compliance Gates

- **Status**: `Accepted`
- **Date**: 2026-12-03
- **Decision Scope**: [`LICENSE`](../../LICENSE), [`REUSE.toml`](../../REUSE.toml), [`NOTICE`](../../NOTICE), [`CLA.md`](../../CLA.md), [`deny.toml`](../../deny.toml), [`scripts/check_license_headers.py`](../../scripts/check_license_headers.py)
- **Preceding Lineage**: Aligns with [`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) (Three-Zone zero-lock-in Rust-0 ejection) and [`ADR-078`](ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) (permanent Rust `giftc` compiler and Dual-Wall TCB separation).

## 1. Context & Problem

A programming language monorepo ships four fundamentally distinct artifact categories—(1) the compiler and verification toolchain executed at build time, (2) standard-library and runtime components linked into or emitted into user executables, (3) formal Lean 4 proof libraries aligned with the Lean/Mathlib ecosystem, and (4) normative specifications and documentation. Applying a single uniform license across all four categories creates an irreducible legal conflict:

1. **Uniform permissive licensing (`Apache-2.0` / `MIT` everywhere)** allows cloud providers or proprietary vendors to fork and enclose core Wall-1 compiler passes and Wall-2 TCB verification kernels (`gift-tcb-core`, `gift-verifier`) without contributing improvements back upstream.
2. **Uniform copyleft licensing (`MPL-2.0` / `GPL` / `AGPL` everywhere)** introduces linking or source-disclosure obligations into user-compiled binaries (`std/`, `gift-runtime`, ejected `rust0` code), causing enterprise legal teams to reject the language outright.
3. **Non-OSI source-available licenses (`BSL` / `SSPL`)** break OSI Open Source Definition compliance, block Linux distribution and enterprise dependency whitelists, and erode developer trust.

Gift therefore requires a **Layered Mutually Exclusive, Collectively Exhaustive (MECE) Open-Source Licensing Architecture** paired with a clear Contributor License Agreement and automated compliance gates.

## 2. Decision: Four-Layer MECE Licensing & Governance Architecture

Gift partitions every file in the repository into **four disjoint license layers**, governed mechanically by [`REUSE.toml`](../../REUSE.toml), [`deny.toml`](../../deny.toml), and [`scripts/check_license_headers.py`](../../scripts/check_license_headers.py).

### 2.1 Four-Layer MECE License Partition

| Layer | Repository Paths & Artifacts | SPDX License | Rationale & Downstream Effect |
| :--- | :--- | :--- | :--- |
| **Layer 1: Compiler, Wall-2 TCB, Toolchain & Scripts** | `bin/giftc`, `bin/gift-verifier`, `bin/gift-ops`, `crates/gift-{syntax,ir,typeck,mem,effect,verify,codegen,lsp,ops-core,tcb-core,wasm-client}`, `tcb/*`, `editors/*`, `playground/*`, `scripts/*` | **`MPL-2.0`** | File-level weak copyleft with explicit patent grant and GPLv2/GPLv3 secondary-license compatibility. Protects core compiler and Wall-2 verifier modifications from silent proprietary enclosure while remaining strictly inside the build-time toolchain boundary. |
| **Layer 2: User-Linked Runtime, Stdlib, Contracts, Examples & Emitted Output** | `std/**`, `crates/gift-runtime/**`, `contracts/**`, `examples/**`, `benchmarks/**`, and compiler-emitted `rust0` / Wasm / native scaffolding | **`Apache-2.0 WITH LLVM-exception`** | Explicit patent grant and defensive patent termination, while waiving Apache-2.0 Sections 4(a), 4(b), and 4(d) attribution for object forms embedded via compilation and resolving `GPL-2.0-only` linking incompatibility. Guarantees zero copyleft contagion and zero binary `NOTICE` burden on user products. |
| **Layer 3: Formal Proof Library** | `proofs/lean4/**` | **`Apache-2.0`** | Matches upstream Lean 4 (`leanprover/lean4`) and Mathlib licensing conventions so mechanized theorems and tactics interoperate cleanly with the Lean ecosystem without license friction. |
| **Layer 4: Specifications & Documentation** | `docs/**`, `spec/*.md`, root documentation (`README.md`, `ARCHITECTURE.md`, etc.) | **`CC-BY-4.0`** *(inline code snippets under **`MIT-0`**)* | Protects normative specification attribution while exempting inline code blocks and examples under `MIT-0` so developers may copy-paste reference snippets into any proprietary or open-source codebase with zero attribution overhead. |

### 2.2 Why Confining `MPL-2.0` to the Toolchain Boundary Avoids Enterprise Bans

Enterprise open-source review boards (including large technology, finance, automotive, and defense organizations) distinguish sharply between **build-time tools** and **runtime-linked dependencies**:

1. **Zero Contamination of User Artifacts**: `MPL-2.0` applies strictly to standalone build-time executables (`giftc`, `gift-verifier`, `gift-ops`) and editor/CI tooling. Every library or code fragment that enters a user's compiled binary or ejected Rust-0 workspace (`std/`, `crates/gift-runtime/`, emitted scaffolding) is licensed under **`Apache-2.0 WITH LLVM-exception`**. User executables never link `MPL-2.0` code.
2. **File-Level Scope vs. Program-Level Copyleft**: Unlike `GPL`/`AGPL`, `MPL-2.0` is strictly file-scoped (Section 3.3 permits combining `MPL-2.0` files with proprietary files in a Larger Work without relicensing the Larger Work) and includes an explicit patent grant (Section 2.1(b)). Major corporate policies classify `MPL-2.0` as an approved weak-copyleft license for build tools and standalone binaries, whereas `AGPL-3.0` and non-OSI licenses face blanket bans.
3. **Zero Vendor Lock-In for `giftc eject`**: Because ejected Rust-0 workspaces contain zero Gift compiler crates and emit runtime scaffolding under `Apache-2.0 WITH LLVM-exception` (with user-authored domain logic remaining 100% under the user's own license), enterprises can adopt or exit Gift without legal encumbrance.

### 2.3 Contributor License Agreement (CLA) & Mechanical Compliance Gates

1. **Dual ICLA + CCLA ([`CLA.md`](../../CLA.md))**: External contributors execute an Individual CLA (ICLA) or Corporate CLA (CCLA) modeled on standard Apache-style contributor agreements, confirming copyright/patent authority for inbound contributions and enabling clean dual-track stewardship without requiring copyright assignment.
2. **REUSE 3.3 Machine-Readable Mapping ([`REUSE.toml`](../../REUSE.toml))**: Declares authoritative per-path SPDX annotations across all four layers so automated SBOM generators and enterprise license scanners resolve every file deterministically.
3. **Dependency License Whitelist ([`deny.toml`](../../deny.toml))**: Enforces `cargo-deny` allowlists across Wall-1 transitive dependencies (rejecting `GPL`/`AGPL`/`SSPL`/`Unlicense` and unapproved licenses) while Wall-2 remains strictly zero external dependencies.
4. **Automated Header Gate ([`scripts/check_license_headers.py`](../../scripts/check_license_headers.py))**: Mechanically verifies that every tracked source file carries the exact `SPDX-License-Identifier` matching its MECE layer in `REUSE.toml`, failing closed in CI on missing or mismatched headers.

## 3. Rejected Alternatives & Trade-Off Analysis

| Rejected Option | Primary Engineering / Legal Failure Mode | Why Rejected |
| :--- | :--- | :--- |
| **Repository-Wide `Apache-2.0`** | Permits proprietary forks of `giftc` and the Wall-2 `gift-tcb-core` / `gift-verifier` kernels by cloud vendors with zero obligation to return core verifier fixes upstream. | Undermines sustainable stewardship of the core compiler and verification TCB without offering any downstream user benefit over Layer 2 `Apache-2.0 WITH LLVM-exception`. |
| **Repository-Wide `GPL-3.0` or `AGPL-3.0`** | Triggers corporate legal blanket bans (especially `AGPL-3.0` at major cloud, finance, and enterprise organizations) and complicates commercial adoption even for build tools and verification pipelines. | Directly conflicts with Gift's goal of ten-industry (`D01`–`D10`) enterprise adoption. |
| **Source-Available (`BSL-1.1` / `SSPL`)** | Fails the OSI Open Source Definition; rejected by Linux distributions, Debian/Fedora packaging, and standard enterprise open-source intake policies; damages community contributor trust. | Incompatible with a foundational programming language and formal verification toolchain. |
| **Repository-Wide `MPL-2.0`** | Extends `MPL-2.0` into `std/`, `crates/gift-runtime/`, and emitted `rust0` output; static linking and inline monomorphization of `std/` into user binaries create source-disclosure and attribution ambiguity for proprietary firmware and SaaS binaries. | Solved cleanly by confining `MPL-2.0` to Layer 1 (toolchain) and placing Layer 2 (user-linked runtime/stdlib/output) under `Apache-2.0 WITH LLVM-exception`. |

## 4. Consequences & Verification Gates

1. **Zero Ambiguity Across All Four Layers**: Every new crate, standard-library module, proof file, or document MUST map cleanly to exactly one of the four layers in [`REUSE.toml`](../../REUSE.toml) and carry its matching `SPDX-License-Identifier` header.
2. **Mandatory CI Enforcement**: [`scripts/check_license_headers.py`](../../scripts/check_license_headers.py) and [`deny.toml`](../../deny.toml) gate all pull requests and release artifacts, preventing license drift or accidental inclusion of unapproved third-party crates.
3. **Clean Commercial & Open-Source Adoption**: Users compiling or ejecting Gift programs receive unambiguous permissive rights (`Apache-2.0 WITH LLVM-exception`) for all linked runtime/stdlib code and `MIT-0` rights for documentation code snippets, while core toolchain and Wall-2 TCB improvements remain protected under `MPL-2.0`.
