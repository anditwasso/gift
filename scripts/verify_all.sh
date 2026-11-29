#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Unified Gift Monorepo Verification Entrypoint (WS-40 / WS-42 / WS-43)
# Usage: bash scripts/verify_all.sh [--fast | --full] [--serial]
set -euo pipefail

SCRIPT_DIR="$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(CDPATH='' cd -- "${SCRIPT_DIR}/.." && pwd)"
cd "$REPO_ROOT"

# Default low-resource governance env vars (WS-42); compatible with wasm32 profile.
export PYTHONDONTWRITEBYTECODE="${PYTHONDONTWRITEBYTECODE:-1}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
export CARGO_PROFILE_TEST_DEBUG="${CARGO_PROFILE_TEST_DEBUG:-0}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"

MODE="fast"
SERIAL=0
for arg in "$@"; do
  case "$arg" in
    --fast) MODE="fast" ;;
    --full) MODE="full" ;;
    --serial) SERIAL=1 ;;
    -h|--help)
      cat << 'EOF'
Usage: bash scripts/verify_all.sh [--fast | --full] [--serial]

Modes:
  --fast    Default static tier: core preflight gates, without compilation or execution.
  --full    Full verification tier: core preflight + rustfmt + clippy + workspace fast &
            slow (-- --ignored) tests + wheel feature matrix + Wasm size gate +
            SSOT doctor + Lean 4 zero-sorry + twelve live workflows.

Options:
  --serial  Constrain parallelism (CARGO_BUILD_JOBS=1, RUST_TEST_THREADS=1, Linux BFD linker).
EOF
      exit 0
      ;;
    *) echo "Unknown flag: $arg (expected --fast, --full, --serial, or --help)" >&2; exit 2 ;;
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

# Host-only RUSTFLAGS (never exported globally so wasm32-unknown-unknown stays conflict-free).
HOST_RUSTFLAGS="${RUSTFLAGS:-}"
PREFLIGHT_ARGS=()
if [ "$SERIAL" -eq 1 ]; then
  export CARGO_BUILD_JOBS=1
  export RUST_TEST_THREADS=1
  PREFLIGHT_ARGS=(--serial)
  if [ "$(uname -s)" = "Linux" ]; then
    HOST_RUSTFLAGS="${HOST_RUSTFLAGS:+${HOST_RUSTFLAGS} }-C link-arg=-fuse-ld=bfd"
  fi
fi

run_host_cargo() {
  if [ -n "$HOST_RUSTFLAGS" ]; then
    RUSTFLAGS="$HOST_RUSTFLAGS" cargo "$@"
  else
    cargo "$@"
  fi
}

if [ "$MODE" = "fast" ]; then
  echo "Static preflight hard gates (scripts/preflight.py)"
  python3 -B scripts/preflight.py ${PREFLIGHT_ARGS[@]+"${PREFLIGHT_ARGS[@]}"}
  exit 0
fi

echo "[1/6] Core preflight hard gates (scripts/preflight.py)"
python3 -B scripts/preflight.py ${PREFLIGHT_ARGS[@]+"${PREFLIGHT_ARGS[@]}"}

echo "[2/6] Cargo fmt & Clippy lints${OFFLINE_NOTE}"
cargo fmt --all -- --check
run_host_cargo clippy --workspace --all-targets --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -- -D warnings

echo "[3/6] Cargo workspace tests: fast tier + slow/ignored tier${OFFLINE_NOTE}"
run_host_cargo test --workspace --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"}
run_host_cargo test --workspace --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -- --ignored

# Package feature declarations own membership in this matrix.
WHEEL_CRATES="$(cargo metadata --no-deps --format-version=1 --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} | python3 -B -c 'import json,sys; m=json.load(sys.stdin); members=set(m["workspace_members"]); print("\n".join(sorted(p["name"] for p in m["packages"] if p["id"] in members and "sota-wheels" in p["features"])))')"
if [ -z "$WHEEL_CRATES" ]; then
  echo "ERROR: workspace declares no sota-wheels feature owners" >&2
  exit 1
fi
while IFS= read -r crate; do
  echo "Wheel feature verification: ${crate}"
  run_host_cargo clippy -p "$crate" --features "${crate}/sota-wheels" --all-targets --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -- -D warnings
  run_host_cargo test -p "$crate" --features "${crate}/sota-wheels" --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"}
done <<< "$WHEEL_CRATES"

GIFT_WASM_BUDGET_BYTES="${GIFT_WASM_BUDGET_BYTES:-16384}"
echo "[4/6] SPEC-M6 Wasm client size gate (< ${GIFT_WASM_BUDGET_BYTES} bytes, [limits.targets.wasm_client])"
env -u RUSTFLAGS cargo build --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
WASM_PATH="${TARGET_DIR}/wasm32-unknown-unknown/gift-wasm-client/gift_client_wasm.wasm"
if [ ! -f "$WASM_PATH" ]; then
  echo "ERROR: Expected Wasm artifact not found at ${WASM_PATH}" >&2
  exit 1
fi
WASM_BYTES="$(wc -c < "$WASM_PATH" | tr -d '[:space:]')"
echo "gift_client_wasm.wasm size=${WASM_BYTES} bytes (budget < ${GIFT_WASM_BUDGET_BYTES} bytes)"
if [ "$WASM_BYTES" -ge "$GIFT_WASM_BUDGET_BYTES" ]; then
  echo "ERROR: gift_client_wasm.wasm (${WASM_BYTES} bytes) exceeds ${GIFT_WASM_BUDGET_BYTES}-byte budget" >&2
  exit 1
fi

echo "[5/6] SSOT BLAKE3 sync & doctor"
run_host_cargo run --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -p gift-cli --bin giftc -- doctor
run_host_cargo run --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -p gift-cli --bin giftc -- docs-sync --verify-ssot .

echo "[6/6] Lean 4.36.0 zero-sorry audit"
bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version

echo "Live workflow acceptance matrix (WF-01 through WF-12)"
run_host_cargo build --locked ${CARGO_OFFLINE_ARGS[@]+"${CARGO_OFFLINE_ARGS[@]}"} -p gift-cli --bin giftc
GIFT_EXECUTABLE="${TARGET_DIR}/debug/giftc"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) GIFT_EXECUTABLE="${GIFT_EXECUTABLE}.exe" ;;
esac
GIFT_EXECUTABLE="$(cd -- "$(dirname -- "$GIFT_EXECUTABLE")" && pwd)/$(basename -- "$GIFT_EXECUTABLE")"
python3 -B scripts/verify_all_workflows.py --giftc "$GIFT_EXECUTABLE" --json-report "${TARGET_DIR}/workflow-report.json"
