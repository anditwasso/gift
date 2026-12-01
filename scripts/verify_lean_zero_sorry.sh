#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd -P)"
LEAN_DIR="${REPO_ROOT}/proofs/lean4"
GIFT_PROOF_DIR="${LEAN_DIR}/Gift"
AUDIT_PROOF_DIR="${LEAN_DIR}/Audit"
GIFT_ROOT_FILE="${LEAN_DIR}/Gift.lean"
TOOLCHAIN_FILE="${LEAN_DIR}/lean-toolchain"

REQUIRE_LAKE="${REQUIRE_LAKE:-0}"
STRICT_VERSION="${STRICT_VERSION:-0}"

for arg in "$@"; do
  case "${arg}" in
    --require-lean)
      REQUIRE_LAKE=1
      ;;
    --strict-version)
      STRICT_VERSION=1
      ;;
    -h|--help)
      echo "Usage: bash scripts/verify_lean_zero_sorry.sh [--require-lean] [--strict-version]"
      exit 0
      ;;
    *)
      echo "ERROR: Unknown flag: ${arg}" >&2
      exit 2
      ;;
  esac
done

if [[ ! -d "${GIFT_PROOF_DIR}" ]]; then
  echo "ERROR: Proof directory not found: ${GIFT_PROOF_DIR}" >&2
  exit 1
fi

if [[ ! -d "${AUDIT_PROOF_DIR}" ]]; then
  echo "ERROR: Audit proof directory not found: ${AUDIT_PROOF_DIR}" >&2
  exit 1
fi

if [[ ! -f "${GIFT_ROOT_FILE}" ]]; then
  echo "ERROR: Root Lean module not found: ${GIFT_ROOT_FILE}" >&2
  exit 1
fi

lean_files=()
while IFS= read -r file; do
  [[ -n "${file}" ]] && lean_files+=("${file}")
done < <(
  {
    find "${GIFT_PROOF_DIR}" -type f -name '*.lean'
    find "${AUDIT_PROOF_DIR}" -type f -name '*.lean'
    printf '%s\n' "${GIFT_ROOT_FILE}"
  } | LC_ALL=C sort -u
)

if (( ${#lean_files[@]} == 0 )); then
  echo "ERROR: No .lean files found under ${LEAN_DIR}" >&2
  exit 1
fi

echo "[INFO] Scanning ${#lean_files[@]} Lean 4 files under proofs/lean4/{Gift/,Audit/,Gift.lean}..."

awk -v repo_root="${REPO_ROOT}/" '
BEGIN { violations = 0 }
FNR == 1 { depth = 0; in_str = 0 }
{
  raw = $0; clean = ""; n = length(raw); i = 1
  while (i <= n) {
    c = substr(raw, i, 1)
    c2 = (i < n) ? substr(raw, i, 2) : ""
    if (depth > 0) {
      if (c2 == "/-") { depth++; i += 2 }
      else if (c2 == "-/") { depth--; i += 2 }
      else { i++ }
    } else if (in_str) {
      if (c == "\\" && i < n) { i += 2 }
      else if (c == "\"") { in_str = 0; clean = clean " "; i++ }
      else { i++ }
    } else {
      if (c2 == "--") { break }
      else if (c2 == "/-") { depth++; clean = clean " "; i += 2 }
      else if (c == "\"") { in_str = 1; clean = clean " "; i++ }
      else { clean = clean c; i++ }
    }
  }
  rel = FILENAME
  if (index(rel, repo_root) == 1) rel = substr(rel, length(repo_root) + 1)
  if (clean ~ /(^|[^A-Za-z0-9_])(sorry|sorryAx)([^A-Za-z0-9_]|$)/) {
    printf "FAIL [sorry]: %s:%d: %s\n", rel, FNR, raw > "/dev/stderr"; violations++
  }
  if (clean ~ /(^|[^A-Za-z0-9_])admit([^A-Za-z0-9_]|$)/) {
    printf "FAIL [admit]: %s:%d: %s\n", rel, FNR, raw > "/dev/stderr"; violations++
  }
  if (clean ~ /(^|[^A-Za-z0-9_])native_decide([^A-Za-z0-9_]|$)/) {
    printf "FAIL [native_decide]: %s:%d: %s\n", rel, FNR, raw > "/dev/stderr"; violations++
  }
  if (clean ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
    printf "FAIL [unsafe]: %s:%d: %s\n", rel, FNR, raw > "/dev/stderr"; violations++
  }
  if (clean ~ /(^|;)[[:space:]]*((@\[[^]]*\][[:space:]]*)|((private|protected|noncomputable|local|scoped)[[:space:]]+))*axiom([[:space:]]|$)/) {
    printf "FAIL [axiom]: %s:%d: %s\n", rel, FNR, raw > "/dev/stderr"; violations++
  }
}
END {
  if (violations > 0) {
    printf "ERROR: Found %d forbidden proof construct(s).\n", violations > "/dev/stderr"
    exit 1
  }
}
' "${lean_files[@]}"

echo "[PASS] Static audit passed: 0 sorry, 0 admit, 0 native_decide, 0 unsafe, 0 custom axiom across ${#lean_files[@]} files."

if [[ "${STRICT_VERSION}" == "1" ]]; then
  if [[ ! -f "${TOOLCHAIN_FILE}" ]]; then
    echo "ERROR: Pinned lean-toolchain file not found: ${TOOLCHAIN_FILE}" >&2
    exit 1
  fi
  toolchain_raw="$(tr -d '\r\n' < "${TOOLCHAIN_FILE}")"
  expected_version="${toolchain_raw##*:}"
  expected_version="${expected_version#v}"
  if [[ -z "${expected_version}" ]]; then
    echo "ERROR: Could not parse pinned Lean version from ${TOOLCHAIN_FILE} ('${toolchain_raw}')" >&2
    exit 1
  fi
  if ! command -v lean >/dev/null 2>&1; then
    echo "ERROR: lean is not available in PATH and --strict-version was set (expected ${expected_version})." >&2
    exit 1
  fi
  actual_version="$(cd "${LEAN_DIR}" && lean --version)"
  if [[ "${actual_version}" != *"${expected_version}"* ]]; then
    echo "ERROR: Lean version mismatch: expected '${expected_version}' (from ${TOOLCHAIN_FILE}), got '${actual_version}'." >&2
    exit 1
  fi
  echo "[PASS] Lean version matches pinned toolchain (${expected_version}): ${actual_version}"
fi

if command -v lake >/dev/null 2>&1; then
  echo "[INFO] lake detected; running 'cd proofs/lean4 && lake build && lake exe axiom-check'..."
  ( cd "${LEAN_DIR}" && lake build && lake exe axiom-check )
  echo "[PASS] Lean 4 kernel build and axiom-check passed."
elif [[ "${REQUIRE_LAKE}" == "1" ]]; then
  echo "ERROR: lake is not available in PATH and REQUIRE_LAKE=1 (--require-lean) was set." >&2
  exit 1
else
  echo "[INFO] lake not found in PATH; skipping 'lake build && lake exe axiom-check'."
fi
