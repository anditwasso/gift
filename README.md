# Gift

Gift is a systems programming language with a frozen **21-keyword** LL(1) surface, explicit effect typing, deterministic `UpqVm` + `gift-runtime` (`GenerationalArena`, `OsIoHost`, `StructuredScheduler`, safe `#[repr(C)]` [`c_abi`](crates/gift-runtime/src/c_abi.rs), and [`StdHostBridge`](crates/gift-runtime/src/std_host_bridge.rs)) execution, multi-target native/Cranelift AOT/Wasm32/SPIR-V/Rust-0 code generation, and an isolated **Wall 2** certificate verifier.

> Structured strictly under the **MECE Five-Plane & Relational Spine Architecture** governed by [DOCS_ARCHITECTURE.md](docs/governance/DOCS_ARCHITECTURE.md) and enforced via [docs/ARCHITECTURE.toml](docs/ARCHITECTURE.toml). Live generated crate/SLOC/theorem inventories live in [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md) and [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md).

## Verified Wave 31–33 Architecture

- **Lean 4.36.0 Formal Library (L1 + L2 + L2.5)**: **96** `.lean` modules, **27,697** audited declarations (`lake exe axiom-check`, 0 `sorry`, 0 custom `axiom`), covering **L1 Abstract Models**, **L2 Wire/IR Refinement** (`Gfc3WireRefinement.lean`, `BackendBisimulation.lean`), and **L2.5 Rust-to-Lean TCB Cross-Equivalence** ([`TcbRustEquivalence.lean`](proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean): **28/28** wire constants, opcodes, bitmasks, and domain-separation tags mechanically cross-checked against `gift-tcb-core` and `gift-verdict-mux` via [`scripts/verify_l25_tcb_equivalence.py`](scripts/verify_l25_tcb_equivalence.py)). **L3 Charon/Aeneas mechanical Rust extraction** remains explicitly open in [OPEN_GAPS.md](OPEN_GAPS.md) (L2.5 verifies constant/predicate identity, not full Rust-to-Lean semantic refinement).
- **Live Cross-Target Showcase & Native Runtime**: **7/7** `examples/v1_showcase/*.gift` apps (`01_payment_ledger`, `02_fib_compute`, `03_outcome4_async`, `04_ct_mac`, `05_multifile_stdlib_app` linking `std.core.{math,num}` with `9/17` tree-shaking, `06_crypto_ledger_e2e`, and [`07_full_stack_runtime_app.gift`](examples/v1_showcase/07_full_stack_runtime_app.gift)) verified across **Cranelift AOT native executables** (`--target cranelift-exe`), `elf64`, `macho64`, `pe64`, `wasm` (`wasm32`), `rust0` (`rustc -C opt-level=3 -D warnings`), `aarch64-elf64`, `riscv64-elf64`, `cranelift` object, `UpqVm`, and Wall 2 `GFC3` (`gift-verifier`) via [`scripts/verify_cross_target_live.py`](scripts/verify_cross_target_live.py). `gift-runtime` exposes a `#![forbid(unsafe_code)]` `#[repr(C)]` [`c_abi`](crates/gift-runtime/src/c_abi.rs) (`NativeHostAbi` / `NativeHostRuntime`) and [`StdHostBridge`](crates/gift-runtime/src/std_host_bridge.rs) for capability-gated `std.sys.*` and `std.dist.*` host operations.
- **Bootstrap, Stdlib & Wall 2 TCB**: **10/10** `compiler/**/*.gift` bootstrap modules ([`scripts/verify_bootstrap.py`](scripts/verify_bootstrap.py)), **58/58** `std/*/*.gift` domain modules, and **Wall 2 TCB** (15 crates, `0` external deps, 12 micro-kernels wired in `gift-verifier`, audited by [`scripts/check_tcb_sloc.py`](scripts/check_tcb_sloc.py)).
- **Formatting, Documentation & Hygiene Gates**: Enforced via `cargo fmt --all -- --check`, Lean `<= 100`-char multi-branch readability checks ([`scripts/verify_v02_world_standard.py`](scripts/verify_v02_world_standard.py)), `RUSTDOCFLAGS="-D warnings" cargo doc`, and [`scripts/check_tcb_sloc.py`](scripts/check_tcb_sloc.py).
- **IDE, Operations & Security**: Full **LSP 3.17** IDE suite, **VS Code extension v1.0**, **Day-2 SRE `gift-ops`** (`GFTREC01`, `/metrics`, `/livez`/`/readyz`, `doctor`), and polyglot `Secret` redaction.

## Quick Start

From a checkout with the pinned [Rust toolchain](rust-toolchain.toml):

```sh
cargo build --locked -p giftc -p gift-verifier -p gift-ops
cargo run --locked -p giftc -- check examples/v1_showcase/07_full_stack_runtime_app.gift
cargo run --locked -p giftc -- run examples/v1_showcase/07_full_stack_runtime_app.gift
cargo run --locked -p giftc -- build examples/v1_showcase/07_full_stack_runtime_app.gift --target cranelift-exe -o target/full_stack_app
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
