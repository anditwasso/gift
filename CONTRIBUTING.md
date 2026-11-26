# Contributing to the Gift Language & Engineering Workspace Compiler

Gift (`v2.9` Pure Unified Monorepo) is built cleanly on **Rust 2024** (`12` workspace crates), **Lean `4.36.0`** (`57` formal kernel modules under `proofs/lean4/`), and a `< 16 KiB` zero-WASI WebAssembly boundary (`gift-client-wasm`). Legacy TypeScript/Bun control-plane sources are frozen under `legacy/sec-ts-control-plane/` and are excluded from active builds and CI.

## Before contributing

Read these entry points first:

1. [`README.md`](README.md) — public project overview and quickstart.
2. [`ARCHITECTURE.md`](ARCHITECTURE.md) — 12-crate DAG, Lean formal boundary, and invariant architecture.
3. [`PROJECT_STATUS.md`](PROJECT_STATUS.md) — current verified metrics and scope boundary.
4. [`AGENTS.md`](AGENTS.md) — repository authority, document write-admission, and development rules.
5. [`docs/README.md`](docs/README.md) — canonical specification (`docs/spec/`), ADR (`docs/adr/`), and engineering (`docs/engineering/`) index.

The public summaries project the canonical specifications under `docs/spec/` and `docs/adr/`. Never let `docs/` summaries or auto-generated projections (`docs/MASTER_STATUS_TABLE.md`, `llms.txt`, `docs/.sync_lock.json`) drift from source code or specifications.

## Development environment

Use the Rust and Lean toolchains pinned at the repository root:

- `Cargo.toml` & `Cargo.lock` — 12-crate workspace (`edition = "2024"`).
- `wasm32-unknown-unknown` target via `rustup target add wasm32-unknown-unknown`.
- Lean `4.36.0` via `elan` (for `proofs/lean4/` formal verification).

## Core invariants and engineering boundaries

A contribution must preserve the project's formal and architectural redlines:

- **Zero `unsafe` in TCB & active crates**: active non-wasm/non-frozen crates enforce `#![forbid(unsafe_code)]`;
- **Wall 2 verifier minimality**: `gift-verifier` keeps strictly `{syn, sha2, blake3}` runtime dependencies;
- **Zero sorry / axiom in Lean**: `proofs/lean4/*.lean` allows `0 sorry`, `0 admit`, and `0` custom `axiom`;
- **Single source of truth & SSOT lock**: every architectural or spec change must regenerate projections cleanly via `giftc docs-sync .` and pass `giftc docs-sync --verify-ssot .` with `0` broken active links;
- **Single authority**: do not introduce a duplicate parser, verifier, state store, or legacy TypeScript dependency into the active workspace.

## Local verification before push

Run the full pure-Rust + Wasm + Lean + SSOT suite using full host parallelism:

```bash
cargo check --offline --all-targets
cargo test --offline
cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --release
cargo run --offline -p gift-cli --bin giftc -- doctor
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
```

Report the exact checks executed, revision covered, and observed counts (no skipped checks or stale results).

## Issue, PR, and branch lifecycle

- Open Issues track concrete, bounded defects or design proposals anchored to a real owner/consumer on `main`.
- Keep PRs focused, with a clear summary of root cause, changed invariants, and exact verification output.
- Do not modify `legacy/sec-ts-control-plane/` or `docs/archive/` except for archival hygiene or pointer fixes.

## Documentation updates

Follow the [documentation write-admission rules](docs/维护/规格写作与完整性.md#documentation-write-admission). Whenever `docs/spec/`, `docs/adr/`, or `proofs/lean4/` changes, run `cargo run --offline -p gift-cli --bin giftc -- docs-sync .` so `docs/MASTER_STATUS_TABLE.md`, `llms.txt`, and `docs/.sync_lock.json` stay bit-for-bit synchronized, then verify with `--verify-ssot .`.

## Licensing

Software and executable engineering material are contributed under **MPL-2.0**; documentation and specifications are contributed under **CC BY 4.0**. Exact classifications live in [`LICENSES/README.md`](LICENSES/README.md) and [`REUSE.toml`](REUSE.toml). Third-party material must retain original copyright, license, and provenance notices.
