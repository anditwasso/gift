#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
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
  export RUSTFLAGS="${RUSTFLAGS:-} -C debuginfo=0"
  if [ "$(uname -s)" = "Linux" ]; then
    export RUSTFLAGS="${RUSTFLAGS} -C link-arg=-fuse-ld=bfd"
  fi
fi

echo "[1/5] Cargo fmt & Clippy lints${CARGO_OFFLINE:+ (${CARGO_OFFLINE})}"
cargo fmt --all -- --check
# shellcheck disable=SC2086
cargo clippy --workspace --all-targets --locked ${CARGO_OFFLINE:-} -- -D warnings

echo "[2/5] Cargo workspace check & tests${CARGO_OFFLINE:+ (${CARGO_OFFLINE})}"
if [ "$FAST" -eq 1 ]; then
  # shellcheck disable=SC2086
  cargo check --workspace --all-targets --locked ${CARGO_OFFLINE:-}
else
  # shellcheck disable=SC2086
  cargo test --workspace --locked ${CARGO_OFFLINE:-}
fi

echo "[3/5] SPEC-M6 Wasm client size gate (< 16 KiB / 16384 bytes)"
# shellcheck disable=SC2086
cargo build --locked ${CARGO_OFFLINE:-} -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client
WASM_PATH="target/wasm32-unknown-unknown/gift-wasm-client/gift_client_wasm.wasm"
if [ ! -f "$WASM_PATH" ]; then
  echo "ERROR: Expected Wasm artifact not found at ${WASM_PATH}" >&2
  exit 1
fi
WASM_BYTES="$(wc -c < "$WASM_PATH" | tr -d '[:space:]')"
echo "gift_client_wasm.wasm size=${WASM_BYTES} bytes (budget < 16384 bytes)"
if [ "$WASM_BYTES" -ge 16384 ]; then
  echo "ERROR: gift_client_wasm.wasm (${WASM_BYTES} bytes) exceeds 16384-byte (16 KiB) budget" >&2
  exit 1
fi

echo "[4/5] SSOT BLAKE3 sync & doctor"
# shellcheck disable=SC2086
cargo run --locked ${CARGO_OFFLINE:-} -p gift-cli --bin giftc -- doctor
# shellcheck disable=SC2086
cargo run --locked ${CARGO_OFFLINE:-} -p gift-cli --bin giftc -- docs-sync --verify-ssot .

echo "[5/5] Lean 4.36.0 zero-sorry audit"
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
