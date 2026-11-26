# Gift Unified Monorepo v2.9 Production Architecture & SRE Runbook


> **Path**: `docs/engineering/ARCHITECTURE_RUNBOOK_V29.md`
> **Baseline**: Rust 2024 Edition · `#![forbid(unsafe_code)]` · 12-Crate Acyclic DAG · Standalone Wall 2 (`gift-verifier`) · Pure-Rust Control Plane (`gift-ops`) · `< 16 KiB` Wasm (`gift-client-wasm`: verified **6,149 bytes**)


## 1. 12-Crate Acyclic DAG & Low-Memory Build Iron Laws


### Workspace Topology (Tier 0 → Tier 4)
- **Tier 0**: `gift-numerics`, `gift-codec`, `gift-security`, `gift-verifier` (standalone Wall 2 `{syn, sha2, blake3}`), `gift-ops` (Day-2 control plane), `gift-client-wasm` (`no_std` Wasm sidecar, verified `6,149 B`)
- **Tier 1**: `gift-kernel-checker` (`wire_codecs` 22 domains), `gift-vm` (`GFVM1`), `gift-runtime-ledger` (`det_collections`, `slice_ref`, `cps_async_bridge`, `recovery_algebra`, `bitemporal_chisholm`, `calm_epoch`, `schema_lens`)
- **Tier 2**: `gift-v1-frontend` (14-keyword LL(1) lexer/CST, paradigm checker, Perceus, Zone C gate, Lean/Quint exporters, polyglot bindgen)
- **Tier 3**: `gift-author-kernel` (frozen compatibility kernel) / conformance & diagram suites
- **Tier 4**: `gift-cli` (`giftc` unified binary invoking `gift-verifier` as a black-box subprocess)


### Sandbox / CI Low-Memory Build Locks
```bash
export CARGO_BUILD_JOBS=1
export RUST_TEST_THREADS=1
export CARGO_INCREMENTAL=0
export RUSTFLAGS="-C debuginfo=0 -C link-arg=-fuse-ld=bfd"
export CARGO_TARGET_DIR="/var/tmp/cargo_target"
export ELAN_HOME="/var/tmp/elan"
```
- Monitor ALL volumes (`df -h / /var/tmp /tmp /working_dir` and `free -h`) before every run.
- Never overlap toolchain installs (`elan`/`rustup`) with concurrent subagents.
- Run one centralized serial `cargo test --offline -p <crate> -- --test-threads=1` pass after merging patches.


## 2. `giftc` & `gift-verifier` Toolchain Reference
- `giftc check [--json | --llm-compact] <file.gift>` — Full static check & MARCO MUS compact diagnostics.
- `giftc build --strict -o <out> <file.gift>` — Lowers to Rust-0, invokes standalone `gift-verifier --strict` (fail-closed deletion on reject).
- `giftc run [--fuel <N>] <file.gift>` — Deterministic `GFVM1` execution (Path C DDC oracle).
- `giftc docs-sync --verify-ssot .` — Hard gate: 100% `@spec` coverage, 0 `sorry` across 57 Lean 4 modules, 0 broken links, `IN_SYNC` BLAKE3 lock.
- `giftc migrate-v24 [--dry-run] <file.gift>` — Lossless v2.3 → v2.4+ migration.
- `giftc fmt --check <path>` / `giftc doctor --offline .` — Canonical formatting & workspace DAG/health check.
- `gift-verifier --rust0 <f.rs> --cert <f.gfc1> --strict --max-stack 16384` — Exit codes: `0` PASS, `10` AST reject, `11` cert/hash reject, `12` I/O error.


## 3. Day-2 `gift-ops` SRE & Disaster Recovery SOP
- **Atomic Publish (`gift_ops::atomic_publish`)**: Same-filesystem temp file → `sync_all()` → atomic `rename` → parent dir `fsync` → BLAKE3 keyed-MAC `PUBLISH_MANIFEST.json`. Constant-time verification before traffic cutover.
- **Git Worktree CAS (`gift_ops::worktree_settle`)**: Clean-tree guard → RAII isolated worktree → deterministic diff policy audit (blocks `legacy/`) → CAS ref check (`BaseRefDrifted` fail-closed).
- **Control Plane (`gift_ops::control_plane_rt`)**: Isolated `:9090` probes (`/livez` stays `200` through drain; `/readyz` flips `503` at Phase 1; `/metrics` deterministic Prometheus `0.0.4`) + 5-phase `SIGTERM` graceful drain (`25,000 ms` grace).
- **GDPR PITR (`gift_ops::pitr_gdpr`)**: Restoring any historical snapshot MUST replay all future `shred_tombstones` and verify Merkle root integrity fail-closed so erased subjects can never resurrect.


## 4. `SPEC-M6` Client Integration (`< 16 KiB` Wasm)
```bash
cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --release
# Verified artifact: 6,149 bytes (6.0 KiB < 16,384 bytes budget)
```
- Thin TypeScript wrapper (`crates/gift-client-wasm/js/gift_client_wasm.ts`, `< 50 LOC`) calls Wasm validator + `StaleView<E>` 4-phase state machine and attaches `X-Gift-Schema-FP` and 128-bit lowercase-hex `Idempotency-Key` headers on every write.