#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Unified Gift Monorepo Verification Entrypoint (v2.9+)
# Usage: bash scripts/verify_all.sh [--serial] [--fast]
set -euo pipefail

SCRIPT_DIR="$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(CDPATH='' cd -- "${SCRIPT_DIR}/.." && pwd)"
cd "$REPO_ROOT"

SERIAL=0
FAST=0
for arg in "$@"; do
  case "$arg" in
    --serial) SERIAL=1 ;;
    --fast) FAST=1 ;;
    *) echo "Unknown flag: $arg" >&2; exit 2 ;;
  esac
done

CARGO_OFFLINE_ARGS=()
case "${CARGO_OFFLINE:-}" in
  "") ;;
  --offline|1|true|TRUE|yes|YES)
    CARGO_OFFLINE_ARGS=(--offline)
    ;;
  0|false|FALSE|no|NO) ;;
  *)
    echo "ERROR: Invalid CARGO_OFFLINE value '${CARGO_OFFLINE}' (expected empty, --offline, 1/true, or 0/false)" >&2
    exit 2
    ;;
esac

OFFLINE_NOTE=""
if [ "${#CARGO_OFFLINE_ARGS[@]}" -gt 0 ]; then
  OFFLINE_NOTE=" (--offline)"
fi

HOST_RUSTFLAGS="${RUSTFLAGS:-}"
if [ "$SERIAL" -eq 1 ]; then
  export CARGO_BUILD_JOBS=1
  export RUST_TEST_THREADS=1
  export CARGO_INCREMENTAL=0
  HOST_RUSTFLAGS="${HOST_RUSTFLAGS:+${HOST_RUSTFLAGS} }-C debuginfo=0"
  if [ "$(uname -s)" = "Linux" ]; then
    HOST_RUSTFLAGS="${HOST_RUSTFLAGS} -C link-arg=-fuse-ld=bfd"
  fi
fi

run_host_cargo() {
  if [ -n "$HOST_RUSTFLAGS" ]; then
    RUSTFLAGS="$HOST_RUSTFLAGS" cargo "$@"
  else
    cargo "$@"
  fi
}

echo "[1/5] Cargo fmt & Clippy lints${OFFLINE_NOTE}"
cargo fmt --all -- --check
run_host_cargo clippy --workspace --all-targets --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -- -D warnings

echo "[2/5] Cargo workspace check & tests${OFFLINE_NOTE}"
if [ "$FAST" -eq 1 ]; then
  run_host_cargo check --workspace --all-targets --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"}
else
  run_host_cargo test --workspace --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"}
fi

echo "[3/5] SPEC-M6 Wasm client size gate (< 16 KiB / 16384 bytes)"
env -u RUSTFLAGS cargo build --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
WASM_PATH="${TARGET_DIR}/wasm32-unknown-unknown/gift-wasm-client/gift_client_wasm.wasm"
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
run_host_cargo run --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -p gift-cli --bin giftc -- doctor
run_host_cargo run --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -p gift-cli --bin giftc -- docs-sync --verify-ssot .

echo "[5/5] Lean 4.36.0 zero-sorry audit"
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
