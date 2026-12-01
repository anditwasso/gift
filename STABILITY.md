# Stability Policy

> **`[Temporal Axis: Stability & Edition Contract]`**
> This document defines the stability guarantees and edition evolution contract for Gift. For live As-Is implementation status, see [`PROJECT_STATUS.md`](./PROJECT_STATUS.md); for open gaps and verification boundaries, see [`OPEN_GAPS.md`](./OPEN_GAPS.md); for To-Be stage cutlines, see [`ROADMAP.md`](./ROADMAP.md).

Gift follows [Semantic Versioning 2.0.0](https://semver.org/) (`MAJOR.MINOR.PATCH`). The repository is currently at **`v0.2.0`** (pre-`1.0.0` public baseline). This policy defines which language, Star-11 topology, and Wall 2 TCB invariants are frozen at `v0.2.0`, which tooling and wire interfaces remain experimental across `0.2.x`, and how editions will govern post-`1.0.0` evolution.

## Stability Classification (`v0.2.0`)

| Surface | Status (`0.2.x`) | Scope & SSOT Anchors | Change Policy |
| :--- | :--- | :--- | :--- |
| **21-Word Clean Spec v1.0 Surface Syntax** | **Frozen** | 21-word unambiguous LL(1) surface grammar (`202` expanded BNF rules, `0` LL(1) conflicts), `128-bit` `UpqNode` IR (`101` opcodes), `17` byte-exact wire structs, `98` diagnostics, and `64/64` Red-Team vectors verified by [`spec/machine/check_clean_spec.py`](./spec/machine/check_clean_spec.py) and [`spec/`](./spec/). | No unannounced breaking changes. Modifications require a formal ADR in [`docs/adr/README.md`](./docs/adr/README.md), passing `just spec-check`, and explicit deprecation or edition gating. |
| **Star-11 workspace and Wall 2 invariants** | **Frozen** | [Cargo manifests](Cargo.toml) define the workspace topology. [The trust boundary](TRUST_BOUNDARY.md) scopes the zero-third-party-dependency rule to the isolated Wall 2 TCB and documents its static checks and hard SLOC ceilings. | Changes to frozen bounds follow [governance](GOVERNANCE.md#42-substantive-language-tcb-proof-and-architecture-changes). |
| **0-`rustc` 6-Lane Direct-IR & Optional Rust Interop** | **Experimental** | Primary 0-`rustc` 6-lane Direct-IR codegen (**ELF64**, **Windows PE32+ `.exe`**, **Wasm-Det**, **RV64**, **A64**, **SPIR-V**) and optional `giftc bindgen --lang rust` Rust 2024 interop in [`crates/gift-codegen/`](./crates/gift-codegen/). | Codegen layouts, ABI conventions, and generated binding signatures may evolve across `0.y.0` releases while preserving Clean Spec semantics and Wall 2 verification. |
| **CLI Binaries (`giftc`, `gift-verifier`, `gift-ops`)** | **Experimental** | Subcommand flags, JSON/human output formats, and exit codes across [`bin/giftc/`](./bin/giftc/), [`bin/gift-verifier/`](./bin/gift-verifier/), and [`bin/gift-ops/`](./bin/gift-ops/). | Stable within `0.2.z` patch releases; may change in minor `0.y.0` releases with migration notes in [`CHANGELOG.md`](./CHANGELOG.md). |
| **LSP/MCP & editor tooling** | **Experimental** | Stdio protocol endpoints in [gift-lsp](crates/gift-lsp/) and [editor integration](editors/vscode-gift/README.md). | May evolve across `0.y.0` releases until the `v1.0.0` freeze. |
| **Wire & Certificate Formats (`GFC3-v1` / `GFI2` / `GFTSPAN1` / `GFTREC01`)** | **Experimental** | Binary encodings (`GFC3-v1` proof certificates, `GFI2` interface manifests, `GFTSPAN1` source-map spans, `GFTREC01` deterministic simulation recordings) across `crates/gift-tcb-core`, `crates/gift-ir`, and `spec/`. | Subject to schema revision during `0.x`; scheduled for permanent ABI freeze at `v1.0.0` per [`ROADMAP.md`](./ROADMAP.md). |
| **Standard Library (`std/*`), Bootstrap (`compiler/zone_*`) & Internal Crates** | **Experimental** | **58 `std.*` modules** under [`std/`](./std/), **9 `compiler/zone_*/*.gift`** bootstrap files under [`compiler/`](./compiler/), and internal Rust library APIs across the 27 workspace crates. | No SemVer stability guarantee for direct Rust crate consumers prior to `v1.0.0`. |

## Pre-`1.0.0` SemVer Rules (`0.2.x`)

- **Patch releases (`0.2.z`)**: Contain bug fixes, security patches (see [`SECURITY.md`](./SECURITY.md)), documentation updates, and backward-compatible Lean 4 proofs or mechanical gates. Patch releases do not intentionally break frozen or experimental interfaces.
- **Minor releases (`0.y.0`, e.g., `0.3.0`)**: May introduce breaking changes to **Experimental** surfaces (CLIs, LSP/MCP, 6-lane Direct-IR/bindgen details, wire formats, `std.*` modules, internal Rust crates). Every breaking change must be recorded in [`CHANGELOG.md`](./CHANGELOG.md) with explicit upgrade guidance.
- **Minimum Supported Toolchains**: Baseline toolchains are pinned in [`rust-toolchain.toml`](./rust-toolchain.toml) (`channel = "1.100.0"`, workspace `rust-version = "1.100"`, Rust 2024 Edition, `0` external crates) and [`proofs/lean4/lean-toolchain`](./proofs/lean4/lean-toolchain) (`leanprover/lean4:v4.36.0`). Toolchain bumps are treated as minor (`0.y.0`) changes during `0.x`.

## Edition Evolution Guarantees (Toward `v1.0.0`)

As defined in [`ROADMAP.md`](./ROADMAP.md), **`v1.0.0`** permanently freezes the 21-word Clean Spec surface syntax, core operational semantics, stable `giftc`/`gift-verifier`/`gift-ops` CLI contracts, and `GFC3-v1`/`GFI2`/`GFTSPAN1` wire ABIs. Post-`1.0.0` language evolution will follow edition-based compatibility:

1. **Opt-In Source Editions**: Any future source-incompatible language change will require opting into a new language `edition` in package metadata; existing editions continue to compile without source modification.
2. **Cross-Edition Interoperability**: Packages targeting different Gift editions within the same workspace will interoperate cleanly through the shared `UpqNode` IR and frozen `GFI2` interface ABI.
3. **Automated Migration**: Every new edition will ship with automated migration support in `giftc fix` and documented deprecation warnings in at least one preceding minor release before removal of any deprecated feature.

## Related Documents

- [`ARCHITECTURE.md`](./ARCHITECTURE.md) — 27-crate Star-11 architecture entry point.
- [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) — Live `v0.2.0` As-Is implementation snapshot.
- [`OPEN_GAPS.md`](./OPEN_GAPS.md) — Authoritative open gaps and verification boundaries.
- [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md) — Wall 2 TCB boundary, SLOC budgets, and `<10` min security audit guide.
- [`ROADMAP.md`](./ROADMAP.md) — To-Be milestone cutlines for `v0.3.0` and `v1.0.0`.
- [`MAINTAINERS.md`](./MAINTAINERS.md) — Subsystem ownership and TCB review escalation.
- [`SECURITY.md`](./SECURITY.md) — Supported release lines and vulnerability reporting.
