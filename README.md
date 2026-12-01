# Gift

Gift is a systems programming language with a 21-keyword surface, explicit effects, a deterministic reference VM, and an independent verifier for proof certificates. The Star-11 workspace builds `giftc` for compilation and development, `gift-verifier` for independent verification, and `gift-ops` for operations and supply-chain tooling.

## Try the compiler

From a checkout with the pinned [Rust toolchain](rust-toolchain.toml), build the workspace tools and run the bundled Fibonacci example:

```sh
cargo build --locked -p giftc -p gift-verifier -p gift-ops
cargo run --locked -p giftc -- check examples/v1_showcase/02_fib_compute.gift
cargo run --locked -p giftc -- run examples/v1_showcase/02_fib_compute.gift
cargo run --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target wasm -o target/fib.wasm
```

The [quickstart](docs/guides/QUICKSTART_HUMAN_5MIN.md) covers source builds, certificate inspection, and command discovery. The [private release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) records the publication requirements for installable artifacts.

## Architecture and evidence

- The [Clean Spec v1.0](spec/README.md) defines the language, compiler, formats, and verification model. [Project status](PROJECT_STATUS.md) describes the current checkout, and [Open gaps](OPEN_GAPS.md) tracks remaining work.
- The compiler uses third-party libraries on the Wall 1 side. The [Wall 2 trust boundary](TRUST_BOUNDARY.md) confines independent verification to a dependency-isolated subsystem with no third-party crates. See [Architecture](ARCHITECTURE.md) for the available code generation paths.
- The [Lean model](proofs/lean4/README.md), the [static specification check](spec/machine/check_clean_spec.py), and the independent verifier provide different evidence. See the [trust boundary](TRUST_BOUNDARY.md#2-证书与独立验证) for the current certificate command's scope.

## Documentation and contribution

See the [documentation index](docs/README.md), [example catalogue](examples/README.md), [command reference](docs/reference/TOOLCHAIN.md), and [benchmark record](BENCHMARKS.md). For development and release work, see the [local tool setup](scripts/README.md#local-tool-setup), [contribution guide](CONTRIBUTING.md), [stability policy](STABILITY.md), and [security reporting process](SECURITY.md).

Code and executable artifacts use MPL-2.0. Documentation uses CC-BY-4.0 as mapped in [REUSE.toml](REUSE.toml). See [NOTICE](NOTICE) and [CITATION.cff](CITATION.cff).
