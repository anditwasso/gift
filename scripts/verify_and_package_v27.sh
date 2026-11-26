#!/usr/bin/env bash
set -euo pipefail

# ==============================================================================
# Gift Pure-Rust & Lean 4 Verification (+ Optional Clean Release Snapshot)
# Default: full host parallelism across all 12 crates, wasm32 <16KiB, SSOT & Lean.
# Options:
#   --serial     Enforce single-job Cargo/test execution for low-memory containers
#   --package    Generate clean reproducible source ZIP under dist/
#   -h, --help   Show usage
# ==============================================================================

SERIAL=0
DO_PACKAGE=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --serial) SERIAL=1; shift ;;
    --package) DO_PACKAGE=1; shift ;;
    -h|--help)
      cat <<'EOF'
Usage: scripts/verify_and_package_v27.sh [--serial] [--package]
  --serial   Run Cargo build/tests single-threaded (low-memory mode)
  --package  Emit reproducible clean source archive under dist/
EOF
      exit 0
      ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
done

if [[ "$SERIAL" -eq 1 ]]; then
  export CARGO_BUILD_JOBS=1
  export RUST_TEST_THREADS=1
  export CARGO_INCREMENTAL=0
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${REPO_ROOT}"

log() {
  printf '[%s] %s\n' "$(date +%H:%M:%S)" "$*"
}

log "Step 1/5: Zero-unsafe audit on wire codecs and TCB gates..."
if grep -rn --include='*.rs' -E '(^|[^a-zA-Z0-9_])unsafe\s*(\{|fn|impl|trait)' \
  crates/gift-kernel-checker/src/wire_codecs.rs \
  crates/gift-cli/tests/gate65_to_gate72_v28_e2e.rs; then
  echo "ERROR: forbidden unsafe code detected!" >&2
  exit 1
fi
log "Zero-unsafe static audit passed."

log "Step 2/5: Full workspace checks & tests (all 12 crates)..."
cargo check --workspace --offline --all-targets
cargo test --workspace --offline

log "Step 3/5: wasm32-unknown-unknown release build (<16 KiB budget)..."
cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --release
WASM_PATH="${REPO_ROOT}/target/wasm32-unknown-unknown/release/gift_client_wasm.wasm"
WASM_SIZE=$(wc -c < "${WASM_PATH}")
log "gift_client_wasm.wasm = ${WASM_SIZE} bytes (budget < 16384)"
if [[ "${WASM_SIZE}" -ge 16384 ]]; then
  echo "ERROR: wasm artifact exceeds 16 KiB budget (${WASM_SIZE} >= 16384)" >&2
  exit 1
fi

log "Step 4/5: giftc doctor & SSOT zero-drift verification..."
cargo run --offline -p gift-cli --bin giftc -- doctor
cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .

log "Step 5/5: Lean 4.36.0 zero-sorry formal verification..."
if command -v lean >/dev/null 2>&1; then
  bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
else
  bash scripts/verify_lean_zero_sorry.sh --static-only
fi

if [[ "${DO_PACKAGE}" -eq 1 ]]; then
  STAMP="$(date +%Y%m%d_%H%M%S)"
  DIST_DIR="${REPO_ROOT}/dist"
  ZIP_PATH="${DIST_DIR}/gift_v29_clean_snapshot_${STAMP}.zip"
  mkdir -p "${DIST_DIR}"
  rm -f "${ZIP_PATH}" "${ZIP_PATH}.sha256"
  python3 - "${REPO_ROOT}" "${ZIP_PATH}" <<'PYEOF'
import os, sys, zipfile
root, out_zip = sys.argv[1], sys.argv[2]
exclude_dirs = {"target", ".git", "dist", "__pycache__", "node_modules"}
with zipfile.ZipFile(out_zip, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d not in exclude_dirs)
        for fn in sorted(filenames):
            if fn.endswith((".swp", ".tmp")) or fn == ".DS_Store":
                continue
            full = os.path.join(dirpath, fn)
            rel = os.path.relpath(full, root)
            zf.write(full, rel)
PYEOF
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "${ZIP_PATH}" > "${ZIP_PATH}.sha256"
  fi
  log "Clean source snapshot created at ${ZIP_PATH}"
fi

log "ALL CHECKS PASSED."
