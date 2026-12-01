# Project Status

This page describes the current checkout. [Clean Spec v1.0](spec/README.md) defines the intended behavior. [Open gaps](OPEN_GAPS.md) tracks remaining implementation and verification work. [CHANGELOG.md](CHANGELOG.md) records release history.

| Area | Current checkout | Evidence owner |
| --- | --- | --- |
| Workspace | Star-11 contains 27 Rust crates. Wall 1 uses third-party dependencies. The Wall 2 dependency graph is isolated and uses workspace-local crates. | [Cargo.toml](Cargo.toml), [Cargo.lock](Cargo.lock), [DAG check](scripts/check_star11_dag.py) |
| Language and runtime | `giftc` parses and checks source, emits artifacts for selected targets, and runs programs in `UpqVm` with capability controls. | [Compiler CLI](bin/giftc/src/main.rs), [runtime](crates/gift-runtime/), [examples](examples/README.md) |
| Code generation | Direct targets include ELF, PE, Mach-O, Wasm, and SPIR-V. Cranelift emits object files. Rust-0 source and language bindings have dedicated output paths. | [Target dispatch](bin/giftc/src/main.rs), [Cargo features](crates/gift-codegen/Cargo.toml) |
| Verification | The CLI emits a demonstration GFC3 certificate whose SHA-256 commitment covers the input source. The independent CLI checks Gate 1 for that input. The four-gate self-test runs separately. | [Trust boundary](TRUST_BOUNDARY.md), [open gaps](OPEN_GAPS.md) |
| Formal models | Lean sources formalize language, IR, and verification models. The proof registry records the source inventory. CI defines a pinned Lean build and axiom audit. | [Proof project](proofs/lean4/README.md), [proof registry](spec/machine/proof_registry_v1.json), [CI](.github/workflows/ci.yml) |
| Bootstrap and libraries | The repository carries Zone A/B/C bootstrap sources, a standard-library inventory, and a red-team vector manifest. | [Bootstrap](compiler/README.md), [standard library](std/README.md), [red-team manifest](spec/machine/redteam_64_manifest.json) |

For operational commands, use the [quickstart](docs/guides/QUICKSTART_HUMAN_5MIN.md) and the [contribution guide](CONTRIBUTING.md). For publication, use the [release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure).
