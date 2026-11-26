#!/usr/bin/env bash
# Unified Gift Monorepo Verification Entrypoint (v2.9+)
# Usage: bash scripts/verify_all.sh [--serial] [--fast]
set -euo pipefail

SERIAL=0
FAST=0
for arg in "$@"; do
  case "$arg" in
    --serial) SERIAL=1 ;;
    --fast) FAST=1 ;;
    *) echo "Unknown flag: $arg" >&2; exit 2 ;;
  esac
done

if [ "$SERIAL" -eq 1 ]; then
  export CARGO_BUILD_JOBS=1
  export RUST_TEST_THREADS=1
  export CARGO_INCREMENTAL=0
  export RUSTFLAGS="${RUSTFLAGS:-} -C debuginfo=0 -C link-arg=-fuse-ld=bfd"
fi

echo "[1/4] Cargo workspace check & tests (offline)"
if [ "$FAST" -eq 1 ]; then
  cargo check --workspace --offline --all-targets
else
  cargo test --workspace --offline
fi

echo "[2/4] SPEC-M6 Wasm client size gate (< 16 KiB)"
cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client

echo "[3/4] SSOT BLAKE3 sync & doctor"
cargo run --offline -p gift-cli --bin giftc -- doctor
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .

echo "[4/4] Lean 4.36.0 zero-sorry audit"
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
