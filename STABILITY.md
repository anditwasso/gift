# Stability Policy

Gift follows [Semantic Versioning 2.0.0](https://semver.org/) (`MAJOR.MINOR.PATCH`). The repository is currently at **`v0.1.0`** (pre-`1.0.0` public baseline). This policy defines which language and verification invariants are frozen at `v0.1.0`, which tooling and wire interfaces remain experimental across `0.1.x`, and how editions will govern post-`1.0.0` evolution.

## Stability Classification (`v0.1.0`)

| Surface | Status (`0.1.x`) | Scope & SSOT Anchors | Change Policy |
| :--- | :--- | :--- | :--- |
| **P-1 22-Keyword Surface Syntax** | **Frozen** | 22 keywords (`16` global + `4` contextual + `2` loop-domain), 80 token definitions, 150 conflict-free LL(1) productions, and hard-forbidden lexemes (`;`, `?.`, `@`, `/*`) in [`docs/spec/ref/tokens.json`](./docs/spec/ref/tokens.json), [`docs/spec/ref/grammar.ebnf`](./docs/spec/ref/grammar.ebnf), and [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](./docs/spec/00_CONSTITUTION_AND_NUMBERS.md). | No unannounced breaking changes. Modifications require a formal ADR in [`docs/adr/`](./docs/adr/README.md), passing `check_ll1_grammar.py` and `check_examples_p1.py`, and explicit deprecation or edition gating. |
| **Wall 2 Verification & TCB Invariants** | **Frozen** | Independent Wall 2 verifier (`gift-verifier`) minimal-TCB budget, `#![forbid(unsafe_code)]` across all 11 crates, strict four-tier evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`), Zone A/B/C isolation ([`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json)), and `0 sorry` / `0 admit` / `0 custom axiom` Lean 4.36.0 proof discipline ([`proofs/lean4/Audit/AxiomCheck.lean`](./proofs/lean4/Audit/AxiomCheck.lean)). | Non-negotiable security and soundness invariants; weakening or bypassing these invariants is prohibited across all `0.x` and `1.x` releases. |
| **CLI (`giftc`)** | **Experimental** | Subcommand flags, human-readable output formatting, and `--json` diagnostic payload schemas in [`crates/gift-cli/`](./crates/gift-cli/) and [`docs/reference/CLI_REFERENCE.md`](./docs/reference/CLI_REFERENCE.md). | Stable within `0.1.z` patch releases; may change in minor `0.y.0` releases with migration notes in [`CHANGELOG.md`](./CHANGELOG.md). |
| **LSP & Editor Tooling** | **Experimental** | LSP 3.17 server capabilities, incremental Salsa query endpoints, quick-fix actions, and VS Code extension integration (`editors/vscode-gift/`). | May evolve across `0.y.0` releases until the `v0.2.0` LSP 3.17 milestone and `v1.0.0` freeze. |
| **Lifter & Migration Tools** | **Experimental** | Automated source lifters, skeleton generators (`giftc ai-skeleton`), and Rust-0 codegen refinement passes in [`crates/gift-v1-frontend/`](./crates/gift-v1-frontend/). | Optimization output and diagnostic hints may change across `0.y.0` releases while preserving P-1 semantics and `#![forbid(unsafe_code)]`. |
| **Wire & Certificate Formats** | **Experimental** | Binary encodings (`GFC1`, `GFI1`), canonical codec schemas ([`crates/gift-codec/`](./crates/gift-codec/)), and generated host contracts ([`contracts/`](./contracts/README.md)). | Subject to schema revision during `0.x`; scheduled for permanent ABI freeze at `v1.0.0` per [`ROADMAP.md`](./ROADMAP.md). |
| **Internal Rust Workspace Crates** | **Experimental** | Rust library APIs exported by the 11 workspace crates in [`Cargo.toml`](./Cargo.toml). | No SemVer stability guarantee for direct Rust library consumers prior to `v1.0.0`. |

## Pre-`1.0.0` SemVer Rules (`0.1.x`)

- **Patch releases (`0.1.z`)**: Contain bug fixes, security patches (see [`.github/SECURITY.md`](./.github/SECURITY.md)), documentation updates, and backward-compatible Lean 4 proofs or static gates. Patch releases do not intentionally break frozen or experimental interfaces.
- **Minor releases (`0.y.0`, e.g., `0.2.0`)**: May introduce breaking changes to **Experimental** surfaces (CLI, LSP, Lifter, Wire formats, internal Rust crates). Every breaking change must be recorded in [`CHANGELOG.md`](./CHANGELOG.md) with explicit upgrade guidance.
- **Minimum Supported Toolchains**: Baseline toolchains are pinned in [`rust-toolchain.toml`](./rust-toolchain.toml) (`rust-version = "1.85"`, Rust 2024 Edition) and `proofs/lean4/lean-toolchain` (Lean 4.36.0). Toolchain bumps are treated as minor (`0.y.0`) changes during `0.x`.

## Edition Evolution Guarantees (Toward `v1.0.0`)

As defined in [`ROADMAP.md`](./ROADMAP.md), **`v1.0.0`** permanently freezes the P-1 22-keyword surface, core operational semantics, stable `giftc` CLI contract, and `GFC1`/`GFI1` wire ABIs. Post-`1.0.0` language evolution will follow edition-based compatibility:

1. **Opt-In Source Editions**: Any future source-incompatible language change will require opting into a new language `edition` in package metadata; existing editions continue to compile without source modification.
2. **Cross-Edition Interoperability**: Packages targeting different Gift editions within the same workspace will interoperate seamlessly through a shared canonical IR and frozen `GFI1` interface ABI.
3. **Automated Migration**: Every new edition will ship with automated migration support in `giftc` and documented deprecation warnings in at least one preceding minor release before removal of any deprecated feature.

## Related Documents

- [`ROADMAP.md`](./ROADMAP.md) — Milestone exit gates for `v0.1.0`, `v0.2.0`, and `v1.0.0`.
- [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) — Live implementation vs. specification boundaries.
- [`MAINTAINERS.md`](./MAINTAINERS.md) — Subsystem ownership and TCB review escalation.
- [`.github/SECURITY.md`](./.github/SECURITY.md) — Supported release lines and vulnerability reporting.
