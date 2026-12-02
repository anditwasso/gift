#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""L2.5 Charon/Aeneas Extraction Readiness & L3 Certified Backend Bridge Verifier.

Mechanically verifies:
  1. Zero Charon/Aeneas blockers in `crates/gift-tcb-core/src/{gfc3_kernel.rs, i256.rs}`
     (no `ExtCheckerFn`, no `unreachable!`, no `Cursor<'`, no `const N: usize`,
     no `.iter()` / `as_chunks_mut`).
  2. Required L2.5/L3 theorems exist with zero forbidden tokens (`sorry`, `admit`,
     `axiom`, `unsafe`, `partial`) in:
       - `proofs/lean4/Gift/Refinement/Gfc3L3Refinement.lean`
       - `proofs/lean4/Gift/Refinement/BackendBisimulation.lean`
  3. Optional `--run-charon-aeneas`: when `charon` and `aeneas` are installed on
     PATH (or via `--charon-bin` / `--aeneas-bin`), runs mechanical LLBC extraction
     (`charon cargo --crate gift-tcb-core --preset=aeneas`) and Lean generation.
"""

from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import List, Tuple


ROOT = Path(__file__).resolve().parent.parent

KERNEL_PATH = Path("crates/gift-tcb-core/src/gfc3_kernel.rs")
I256_PATH = Path("crates/gift-tcb-core/src/i256.rs")
L3_GFC3_LEAN = Path("proofs/lean4/Gift/Refinement/Gfc3L3Refinement.lean")
L3_BACKEND_LEAN = Path("proofs/lean4/Gift/Refinement/BackendBisimulation.lean")

AENEAS_BLOCKERS: Tuple[Tuple[str, str], ...] = (
    ("ExtCheckerFn", r"\bExtCheckerFn\b"),
    ("unreachable!", r"\bunreachable!\s*\("),
    ("Cursor<'a>", r"\bCursor\s*<"),
    ("const_generic_usize", r"<\s*const\s+[A-Za-z_][A-Za-z0-9_]*\s*:\s*usize\s*>"),
    ("iterator_chain", r"\.iter\(\)\s*\."),
    ("as_chunks_mut", r"\.as_chunks_mut\b"),
)

REQUIRED_L3_THEOREMS: Tuple[Tuple[Path, str], ...] = (
    (L3_GFC3_LEAN, "i256_checked_add_sound"),
    (L3_GFC3_LEAN, "i256_checked_mul_sound"),
    (L3_GFC3_LEAN, "decode_encode_roundtrip"),
    (L3_GFC3_LEAN, "exec_rup_l3_sound"),
    (L3_GFC3_LEAN, "exec_farkas_l3_sound"),
    (L3_GFC3_LEAN, "exec_anti_taut_dual_l3_sound"),
    (L3_GFC3_LEAN, "rust_verify_gfc3_l3_sound"),
    (L3_BACKEND_LEAN, "wasmCore_deterministic"),
    (L3_BACKEND_LEAN, "rust0Core_deterministic"),
    (L3_BACKEND_LEAN, "upqToWasmForwardSim"),
    (L3_BACKEND_LEAN, "upqToRust0ForwardSim"),
    (L3_BACKEND_LEAN, "concrete_multi_target_bisim"),
    (L3_BACKEND_LEAN, "ct_taint_free_trace_equiv"),
)

FORBIDDEN_LEAN_TOKENS = ("sorry", "admit", "axiom", "unsafe", "partial")


def strip_rust_comments(src: str) -> str:
    """Remove line comments so doc prose describing avoided constructs does not false-trigger."""
    return "\n".join(line.split("//", 1)[0] for line in src.splitlines())


def scan_aeneas_blockers(rel_path: Path, src: str) -> List[str]:
    errs: List[str] = []
    code_only = strip_rust_comments(src)
    for label, pat in AENEAS_BLOCKERS:
        for m in re.finditer(pat, code_only):
            line = code_only[: m.start()].count("\n") + 1
            errs.append(f"{rel_path}:{line}: Charon/Aeneas blocker `{label}` found")
    return errs


def scan_lean_refinement(rel_path: Path, src: str) -> List[str]:
    errs: List[str] = []
    for tok in FORBIDDEN_LEAN_TOKENS:
        if re.search(rf"\b{tok}\b", src):
            errs.append(f"{rel_path}: forbidden Lean token `{tok}` present")
    return errs


def run_charon_aeneas(root: Path, out_dir: Path) -> List[str]:
    charon = shutil.which("charon")
    aeneas = shutil.which("aeneas")
    if not charon or not aeneas:
        return [
            "charon/aeneas binaries not found on PATH; run inside CI Linux container with Charon & Aeneas installed"
        ]
    out_dir.mkdir(parents=True, exist_ok=True)
    llbc = out_dir / "gift_tcb_core.llbc"
    lean_out = out_dir / "lean"
    lean_out.mkdir(parents=True, exist_ok=True)
    p1 = subprocess.run(
        [
            charon,
            "cargo",
            "--crate",
            "gift-tcb-core",
            "--preset=aeneas",
            "--dest-file",
            str(llbc),
        ],
        cwd=str(root),
        text=True,
        capture_output=True,
        check=False,
    )
    if p1.returncode != 0:
        return [f"charon failed (exit={p1.returncode}): {p1.stderr.strip()}"]
    p2 = subprocess.run(
        [aeneas, "-backend", "lean", "-split-files", "-dest", str(lean_out), str(llbc)],
        cwd=str(root),
        text=True,
        capture_output=True,
        check=False,
    )
    if p2.returncode != 0:
        return [f"aeneas failed (exit={p2.returncode}): {p2.stderr.strip()}"]
    return []


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify L2.5 Charon/Aeneas extraction readiness and L3 certified backend theorems."
    )
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument(
        "--run-charon-aeneas",
        action="store_true",
        help="Invoke installed charon & aeneas binaries to extract gift-tcb-core",
    )
    parser.add_argument(
        "--extract-dir",
        type=Path,
        default=ROOT / "target" / "aeneas-extract",
    )
    args = parser.parse_args()
    root = args.root.resolve()
    errors: List[str] = []

    for rel in (KERNEL_PATH, I256_PATH):
        fp = root / rel
        if not fp.is_file():
            errors.append(f"Missing Rust extraction unit: {rel}")
            continue
        errors.extend(scan_aeneas_blockers(rel, fp.read_text(encoding="utf-8")))

    loaded_lean = {}
    for rel in (L3_GFC3_LEAN, L3_BACKEND_LEAN):
        fp = root / rel
        if not fp.is_file():
            errors.append(f"Missing Lean refinement file: {rel}")
            continue
        src = fp.read_text(encoding="utf-8")
        loaded_lean[rel] = src
        errors.extend(scan_lean_refinement(rel, src))

    for rel, sym in REQUIRED_L3_THEOREMS:
        src = loaded_lean.get(rel, "")
        if not re.search(rf"\b(?:theorem|def)\s+{re.escape(sym)}\b", src):
            errors.append(f"{rel}: missing required L2.5/L3 declaration `{sym}`")

    if args.run_charon_aeneas:
        errors.extend(run_charon_aeneas(root, args.extract_dir))

    if errors:
        print("FAIL: L2.5/L3 Aeneas bridge verification failed:", file=sys.stderr)
        for e in errors:
            print(f"  - {e}", file=sys.stderr)
        return 1

    print(
        "[L2.5/L3 Bridge] PASS: 0 Aeneas blockers in gfc3_kernel.rs/i256.rs; "
        f"{len(REQUIRED_L3_THEOREMS)}/{len(REQUIRED_L3_THEOREMS)} L2.5/L3 declarations verified."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
