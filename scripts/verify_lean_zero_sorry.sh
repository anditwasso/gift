#!/usr/bin/env bash
set -euo pipefail


# Gift Lean 4 Zero-Sorry / Zero-Admit / Zero-Axiom Verification Gate
# Supports:
#   1) Offline static audit (when Lean 4 is not installed locally)
#   2) Full Lean 4.36.0 `lake build` + `#print axioms` kernel verification


LEAN_DIR="proofs/lean4"
EXPECTED_LEAN_VERSION="4.36.0"
STATIC_ONLY=0
REQUIRE_LEAN=0
STRICT_VERSION=0


usage() {
  cat <<'EOF'
Usage: scripts/verify_lean_zero_sorry.sh [OPTIONS]
  --dir <path>       Directory containing .lean proof files (default: proofs/lean4)
  --static-only      Run static zero-sorry/zero-axiom audit only
  --require-lean     Fail with exit code 2 if Lean 4 / Lake is not installed (CI mode)
  --strict-version   Fail if installed Lean version does not contain 4.36.0
  -h, --help         Show this help message
EOF
}


while [[ $# -gt 0 ]]; do
  case "$1" in
    --dir) LEAN_DIR="$2"; shift 2 ;;
    --static-only) STATIC_ONLY=1; shift ;;
    --require-lean) REQUIRE_LEAN=1; shift ;;
    --strict-version) STRICT_VERSION=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "[ERROR] Unknown argument: $1" >&2; usage; exit 1 ;;
  esac
done


if [[ ! -d "$LEAN_DIR" ]]; then
  echo "[ERROR] Lean directory not found: $LEAN_DIR" >&2
  exit 1
fi


mapfile -t LEAN_FILES < <(find "$LEAN_DIR" -type f -name '*.lean' | sort)
if [[ ${#LEAN_FILES[@]} -eq 0 ]]; then
  echo "[ERROR] No .lean files found in $LEAN_DIR" >&2
  exit 1
fi


echo "==> [Phase 1] Static Zero-Sorry / Zero-Admit / Zero-Axiom Audit (${#LEAN_FILES[@]} files)"


if command -v python3 >/dev/null 2>&1; then
  python3 - "$LEAN_DIR" "${LEAN_FILES[@]}" <<'PYEOF'
import re
import sys
from pathlib import Path


lean_dir = sys.argv[1]
files = sys.argv[2:]


FORBIDDEN = [
    ("sorry", re.compile(r"\bsorry\b")),
    ("admit", re.compile(r"\badmit\b")),
    ("custom_axiom", re.compile(r"(?m)^\s*(?:private\s+|protected\s+)?axiom\b")),
    ("native_decide", re.compile(r"\bnative_decide\b")),
    ("unsafe", re.compile(r"\bunsafe\b")),
    ("implemented_by", re.compile(r"\bimplemented_by\b")),
    ("extern_attr", re.compile(r"@\[\s*extern\b")),
]


def strip_lean_comments(src: str) -> str:
    out = []
    i, n, depth = 0, len(src), 0
    in_str = False
    while i < n:
        if in_str:
            out.append(" ")
            if src[i] == "\\" and i + 1 < n:
                out.append(" ")
                i += 2
                continue
            if src[i] == '"':
                in_str = False
            i += 1
            continue
        if depth == 0 and src[i] == '"':
            in_str = True
            out.append(" ")
            i += 1
            continue
        if src[i:i+2] == "/-":
            depth += 1
            out.append("  ")
            i += 2
            continue
        if depth > 0 and src[i:i+2] == "-/":
            depth -= 1
            out.append("  ")
            i += 2
            continue
        if depth > 0:
            out.append("\n" if src[i] == "\n" else " ")
            i += 1
            continue
        if src[i:i+2] == "--":
            while i < n and src[i] != "\n":
                out.append(" ")
                i += 1
            continue
        out.append(src[i])
        i += 1
    return "".join(out)


violations = 0
for path_str in files:
    raw = Path(path_str).read_text(encoding="utf-8")
    cleaned = strip_lean_comments(raw)
    for label, pattern in FORBIDDEN:
        for m in pattern.finditer(cleaned):
            line_no = cleaned.count("\n", 0, m.start()) + 1
            print(f"[FAIL] {path_str}:{line_no}: forbidden `{label}` detected")
            violations += 1


if violations > 0:
    print(f"[ERROR] Static audit failed with {violations} violation(s).")
    sys.exit(1)


print(f"[PASS] Static audit passed: 0 sorry, 0 admit, 0 custom axiom, 0 native_decide across {len(files)} file(s).")
PYEOF
else
  # Fallback POSIX grep audit (when python3 is absent)
  if grep -rnE '(^|[^[:alnum:]_])(sorry|admit|native_decide|unsafe)([^[:alnum:]_]|$)|^[[:space:]]*axiom[[:space:]]' "$LEAN_DIR" --include='*.lean'; then
    echo "[ERROR] Static fallback audit detected forbidden tokens." >&2
    exit 1
  fi
  echo "[PASS] Static fallback audit passed."
fi


if [[ "$STATIC_ONLY" -eq 1 ]]; then
  echo "==> Skipping Lean kernel build (--static-only)."
  exit 0
fi


echo "==> [Phase 2] Lean 4 Kernel Build & Axiom Verification"


if ! command -v lean >/dev/null 2>&1; then
  if [[ "$REQUIRE_LEAN" -eq 1 ]]; then
    echo "[ERROR] `lean` binary not found in PATH (--require-lean enforced)." >&2
    exit 2
  fi
  echo "[WARN] `lean` not found in PATH; static audit succeeded, skipping `lake build`."
  exit 0
fi


LEAN_VER_STR="$(lean --version)"
echo "    Detected: $LEAN_VER_STR"
if [[ "$LEAN_VER_STR" != *"$EXPECTED_LEAN_VERSION"* ]]; then
  if [[ "$STRICT_VERSION" -eq 1 ]]; then
    echo "[ERROR] Expected Lean $EXPECTED_LEAN_VERSION, got: $LEAN_VER_STR" >&2
    exit 1
  else
    echo "[WARN] Expected Lean $EXPECTED_LEAN_VERSION, continuing with: $LEAN_VER_STR"
  fi
fi


if [[ -f "lakefile.lean" || -f "lakefile.toml" ]] && command -v lake >/dev/null 2>&1; then
  echo "    Running `lake build`..."
  lake build
else
  JOBS=4
  if command -v nproc >/dev/null 2>&1; then
    JOBS="$(nproc)"
  fi
  echo "    No lakefile found in CWD; checking ${#LEAN_FILES[@]} .lean files in parallel (jobs=$JOBS)..."
  printf '%s\0' "${LEAN_FILES[@]}" | xargs -0 -n 1 -P "$JOBS" lean
fi


# Verify exported core theorems depend only on standard Lean axioms
TMP_AUDIT="$(mktemp /tmp/gift_axiom_audit_XXXXXX.lean)"
trap 'rm -f "$TMP_AUDIT"' EXIT


{
  if [[ -f "$LEAN_DIR/Gift14_Complete44LL1Grammar.lean" ]]; then
    cat "$LEAN_DIR/Gift14_Complete44LL1Grammar.lean"
    cat <<'EOF'
#print axioms Gift14.frozen_keywords_count
#print axioms Gift14.grammar44_count
#print axioms Gift14.gift14_first_follow_disjoint
#print axioms Gift14.gift14_ll1_deterministic
EOF
  fi
  if [[ -f "$LEAN_DIR/Gift57_PerceusAndZoneCSoundness.lean" ]]; then
    cat "$LEAN_DIR/Gift57_PerceusAndZoneCSoundness.lean"
    cat <<'EOF'
#print axioms Gift57.perceus_reuse_obs_equiv
#print axioms Gift57.perceus_step_obs_equiv_all_rc
#print axioms Gift57.zoneC_firewall_invariant_preservation
#print axioms Gift57.coreM0_concrete_bounded_conservation
EOF
  fi
} > "$TMP_AUDIT"


if [[ -s "$TMP_AUDIT" ]]; then
  AXIOM_OUT="$(lean "$TMP_AUDIT" 2>&1)"
  echo "$AXIOM_OUT"
  if echo "$AXIOM_OUT" | grep -qE 'sorryAx|ofReduceBool|trustCompiler'; then
    echo "[ERROR] Forbidden non-standard axiom detected in #print axioms output!" >&2
    exit 1
  fi
fi


echo "[PASS] All Lean 4 proofs compiled and passed zero-sorry / zero-custom-axiom verification."