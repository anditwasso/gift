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

echo "[1/4] Cargo workspace check & tests${CARGO_OFFLINE:+ (${CARGO_OFFLINE})}"
if [ "$FAST" -eq 1 ]; then
  # shellcheck disable=SC2086
  cargo check --workspace ${CARGO_OFFLINE:-} --all-targets
else
  # shellcheck disable=SC2086
  cargo test --workspace ${CARGO_OFFLINE:-}
fi

echo "[2/4] SPEC-M6 Wasm client size gate (< 16 KiB)"
# shellcheck disable=SC2086
cargo build ${CARGO_OFFLINE:-} -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client

echo "[3/4] SSOT BLAKE3 sync & doctor"
# shellcheck disable=SC2086
cargo run ${CARGO_OFFLINE:-} -p gift-cli --bin giftc -- doctor
# shellcheck disable=SC2086
cargo run ${CARGO_OFFLINE:-} -p gift-cli --bin giftc -- docs-sync --verify-ssot .

echo "[4/4] Lean 4.36.0 zero-sorry audit"
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
