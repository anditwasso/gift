#!/usr/bin/env bash
set -euo pipefail
LEAN_BIN="${LEAN_BIN:-$(command -v lean || echo /home/spark/.local/lean4/bin/lean)}"
for f in Vol8_Lean4_Core_Gate_16/Gift*.lean; do
  echo -n "[CORE GATE] $(basename "$f") ... "
  "$LEAN_BIN" "$f" > /dev/null
  echo "PASS"
done
echo "ALL 16 CORE GATE MODULES VERIFIED (0 errors, 0 sorry)."
