# Gift

Gift is a systems programming language with a frozen **21-keyword** LL(1) surface, explicit effect typing, deterministic `UpqVm` + `gift-runtime` (`GenerationalArena`, `OsIoHost`, `StructuredScheduler`) execution, multi-target native/Wasm32/SPIR-V/Rust-0 code generation, and an isolated **Wall 2** certificate verifier.

> Structured strictly under the **MECE Five-Plane & Relational Spine Architecture** governed by [DOCS_ARCHITECTURE.md](docs/governance/DOCS_ARCHITECTURE.md) and enforced via [docs/ARCHITECTURE.toml](docs/ARCHITECTURE.toml). Live generated crate/SLOC/theorem inventories live solely in [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md) and [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md).

## Verified Wave 24–25 Baseline

- **Lean 4.36.0 Formal Library**: **95** modules, **1,820** theorems (**1,771** public + **49** private; `lake build` 193 jobs, `lake exe axiom-check` 27,337 decls, 0 `sorry`, 0 custom `axiom`), covering **L1 Abstract Model** and **L2 Wire/IR Refinement** (`Gfc3WireRefinement.lean`, `BackendBisimulation.lean`); **L3 mechanical Rust extraction** remains open in [OPEN_GAPS.md](OPEN_GAPS.md).
- **Live Cross-Target Showcase**: **6/6** `examples/v1_showcase/*.gift` (`01_payment_ledger`, `02_fib_compute`, `03_outcome4_async`, `04_ct_mac`, `05_multifile_stdlib_app` linking `std.core.{math,num}` with `9/17` tree-shaking, `06_crypto_ledger_e2e`) pass **61/61** live checks across x86_64 ELF64, Node Wasm32, `rustc -O3 -D warnings` Rust-0, Cranelift, AArch64, RISC-V 64, Mach-O64 ad-hoc SHA-256 `LC_CODE_SIGNATURE`, PE32+, and Wall 2 GFC3 (`10,168/10,168` 1-bit tamper rejection).
- **Bootstrap, Stdlib & Wall 2 TCB**: **10/10** `compiler/**/*.gift` Stage-1/Stage-2 self-hosting bootstrap (`scripts/verify_bootstrap.py`: 4-target verdict `108`, bit-exact Pass 1 == Pass 2 SHA-256), **58/58** real `std/*/*.gift` domain modules, and **Wall 2 TCB** (15/15 SLOC budgets, `0` external deps, 12 real micro-kernels wired in `gift-verifier --self-test`).
- **IDE, Operations & Security**: Full **LSP 3.17** IDE suite, **VS Code extension v1.0**, **Day-2 SRE `gift-ops`** (`GFTREC01`, `/metrics`, `/livez`/`/readyz`, `doctor`), and polyglot `Secret` redaction.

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
| **Knowledge Portal, Guides & Governance** | [docs/README.md](docs/README.md) · [CLI_REFERENCE.md](docs/reference/CLI_REFERENCE.md) · [TOOLCHAIN.md](docs/reference/TOOLCHAIN.md) · [docs/adr/](docs/adr/README.md) · [GOVERNANCE.md](GOVERNANCE.md) · [CONTRIBUTING.md](CONTRIBUTING.md) · [STABILITY.md](STABILITY.md) · [SECURITY.md](SECURITY.md) · `docs/governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md` (via `scripts/extract_constitution_and_standards.py`) |
| **Source assets and interfaces** | [Examples](examples/README.md) · [Standard library](std/README.md) · [Compiler bootstrap](compiler/README.md) · [Cross-language contracts](contracts/README.md) |
| **Measurements and history** | [System snapshot](docs/generated/SYSTEM_SNAPSHOT.md) · [Git provenance](docs/archive/README.md) |

## Licensing

Code and executable artifacts are licensed under **MPL-2.0** ([LICENSE](LICENSE)). Normative specifications and documentation are licensed under **CC-BY-4.0**, as mapped in [REUSE.toml](REUSE.toml). See [NOTICE](NOTICE) and [CITATION.cff](CITATION.cff).
