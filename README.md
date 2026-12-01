# Gift

Gift is a systems programming language with a frozen **21-keyword** LL(1) surface, explicit effect typing, deterministic `UpqVm` execution, multi-target native/Wasm/SPIR-V/Rust-0 code generation, and an isolated **Wall 2** certificate verifier.

> Structured strictly under the **MECE Five-Plane & Relational Spine Architecture** governed by [DOCS_ARCHITECTURE.md](docs/governance/DOCS_ARCHITECTURE.md) and enforced via [docs/ARCHITECTURE.toml](docs/ARCHITECTURE.toml). Live generated crate/SLOC/theorem inventories live solely in [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md) and [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md).

## Quick Start

From a checkout with the pinned [Rust toolchain](rust-toolchain.toml):

```sh
cargo build --locked -p giftc -p gift-verifier -p gift-ops
cargo run --locked -p giftc -- check examples/v1_showcase/02_fib_compute.gift
cargo run --locked -p giftc -- run examples/v1_showcase/02_fib_compute.gift
cargo run --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target wasm -o target/fib.wasm
```

Follow the step-by-step [Quickstart Tutorial](docs/tutorials/QUICKSTART.md) to emit targets, inspect representations (`giftc inspect`), produce a demonstration certificate, and verify it with `gift-verifier`.

## Navigation Index

| Domain | Single-Owner Entrypoints |
| --- | --- |
| **Executable Normative Truth & Gates** | [Clean Spec v1.0](spec/README.md) · [Cargo.toml](Cargo.toml) · [proofs/](proofs/README.md) · [scripts/](scripts/README.md) |
| **System Architecture, Status & Roadmap** | [ARCHITECTURE.md](ARCHITECTURE.md) · [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) · [PROJECT_STATUS.md](PROJECT_STATUS.md) -> [OPEN_GAPS.md](OPEN_GAPS.md) -> [ROADMAP.md](ROADMAP.md) · [BENCHMARKS.md](BENCHMARKS.md) |
| **Knowledge Portal, Guides & Governance** | [docs/README.md](docs/README.md) · [CLI_REFERENCE.md](docs/reference/CLI_REFERENCE.md) · [TOOLCHAIN.md](docs/reference/TOOLCHAIN.md) · [docs/adr/](docs/adr/README.md) · [GOVERNANCE.md](GOVERNANCE.md) · [CONTRIBUTING.md](CONTRIBUTING.md) · [STABILITY.md](STABILITY.md) · [SECURITY.md](SECURITY.md) |
| **Source assets and interfaces** | [Examples](examples/README.md) · [Standard library](std/README.md) · [Compiler bootstrap](compiler/README.md) · [Cross-language contracts](contracts/README.md) |
| **Measurements and history** | [System snapshot](docs/generated/SYSTEM_SNAPSHOT.md) · [Git provenance](docs/archive/README.md) |

## Licensing

Code and executable artifacts are licensed under **MPL-2.0** ([LICENSE](LICENSE)). Normative specifications and documentation are licensed under **CC-BY-4.0**, as mapped in [REUSE.toml](REUSE.toml). See [NOTICE](NOTICE) and [CITATION.cff](CITATION.cff).
