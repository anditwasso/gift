#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""T1 Abstract-Model Check & L2.5 Charon/Aeneas Extraction Readiness Verifier.

Strictly separates two distinct verification levels:
  1. Local Readiness & T1 Model Check (default mode; does NOT prove L2.5 or L3):
     - Scans `crates/gift-tcb-core/src/{gfc3_kernel.rs, i256.rs}` for Charon/Aeneas
       syntax blockers (`ExtCheckerFn`, `unreachable!`, `Cursor<'`, `const N: usize`,
       `.iter()` chains, `as_chunks_mut`).
     - Checks `Gfc3L3Refinement.lean` and `BackendBisimulation.lean` for required T1
       abstract-model declarations, zero forbidden Lean tokens (`sorry`, `admit`,
       `axiom`, `unsafe`, `partial`, `native_decide`), zero vacuous `∨ True` clauses,
       and `<= 100`-char line hygiene.
  2. Real Mechanical Charon/Aeneas L2.5 Extraction (`--run-charon-aeneas`):
     - Invokes installed `charon` and `aeneas` binaries to extract `gift-tcb-core`
       into LLBC and Lean 4. Only a passing `--run-charon-aeneas` run constitutes
       mechanical L2.5 extraction progress.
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
T1_GFC3_LEAN = Path("proofs/lean4/Gift/Refinement/Gfc3L3Refinement.lean")
T1_BACKEND_LEAN = Path("proofs/lean4/Gift/Refinement/BackendBisimulation.lean")

AENEAS_BLOCKERS: Tuple[Tuple[str, str], ...] = (
    ("ExtCheckerFn", r"\bExtCheckerFn\b"),
    ("unreachable!", r"\bunreachable!\s*\("),
    ("Cursor<'a>", r"\bCursor\s*<"),
    ("const_generic_usize", r"<\s*const\s+[A-Za-z_][A-Za-z0-9_]*\s*:\s*usize\s*>"),
    ("iterator_chain", r"\.iter\(\)\s*\."),
    ("as_chunks_mut", r"\.as_chunks_mut\b"),
)

REQUIRED_T1_MODEL_DECLS: Tuple[Tuple[Path, str], ...] = (
    (T1_GFC3_LEAN, "i256_checked_add_sound"),
    (T1_GFC3_LEAN, "i256_checked_mul_sound"),
    (T1_GFC3_LEAN, "decode_encode_roundtrip"),
    (T1_GFC3_LEAN, "exec_rup_l3_sound"),
    (T1_GFC3_LEAN, "exec_farkas_l3_sound"),
    (T1_GFC3_LEAN, "exec_anti_taut_dual_l3_sound"),
    (T1_GFC3_LEAN, "verifyGfc3Model"),
    (T1_GFC3_LEAN, "rust_verify_gfc3_l3_sound"),
    (T1_BACKEND_LEAN, "wasmCore_deterministic"),
    (T1_BACKEND_LEAN, "rust0Core_deterministic"),
    (T1_BACKEND_LEAN, "upqToWasmForwardSim"),
    (T1_BACKEND_LEAN, "upqToRust0ForwardSim"),
    (T1_BACKEND_LEAN, "concrete_multi_target_bisim"),
    (T1_BACKEND_LEAN, "CtProgramTaintSafe"),
    (T1_BACKEND_LEAN, "ct_taint_free_trace_equiv"),
)

FORBIDDEN_LEAN_TOKENS = ("sorry", "admit", "axiom", "unsafe", "partial", "native_decide")
MAX_LEAN_LINE_LEN = 100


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
    code_only = re.sub(r"/-.*?-/", "", src, flags=re.S)
    code_only = re.sub(r"--[^\n]*", "", code_only)
    for tok in FORBIDDEN_LEAN_TOKENS:
        if re.search(rf"\b{tok}\b", code_only):
            errs.append(f"{rel_path}: forbidden Lean token `{tok}` present")
    if re.search(r"∨\s*True\b", code_only):
        errs.append(f"{rel_path}: vacuous `∨ True` disjunction found")
    for idx, line in enumerate(src.splitlines(), 1):
        if len(line) > MAX_LEAN_LINE_LEN:
            errs.append(f"{rel_path}:{idx}: line length {len(line)} > {MAX_LEAN_LINE_LEN}")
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
        description="Verify T1 abstract-model proofs and L2.5 Charon/Aeneas extraction readiness."
    )
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument(
        "--run-charon-aeneas",
        action="store_true",
        help="Invoke installed charon & aeneas binaries to extract gift-tcb-core (real L2.5 step)",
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
    for rel in (T1_GFC3_LEAN, T1_BACKEND_LEAN):
        fp = root / rel
        if not fp.is_file():
            errors.append(f"Missing Lean refinement file: {rel}")
            continue
        src = fp.read_text(encoding="utf-8")
        loaded_lean[rel] = src
        errors.extend(scan_lean_refinement(rel, src))

    for rel, sym in REQUIRED_T1_MODEL_DECLS:
        src = loaded_lean.get(rel, "")
        if not re.search(rf"\b(?:theorem|def)\s+{re.escape(sym)}\b", src):
            errors.append(f"{rel}: missing required T1 model declaration `{sym}`")

    if args.run_charon_aeneas:
        errors.extend(run_charon_aeneas(root, args.extract_dir))

    if errors:
        print("FAIL: T1 model / L2.5 Aeneas readiness check failed:", file=sys.stderr)
        for e in errors:
            print(f"  - {e}", file=sys.stderr)
        return 1

    if args.run_charon_aeneas:
        print(
            "[L2.5 Charon/Aeneas Extraction] PASS: 0 blockers; "
            f"{len(REQUIRED_T1_MODEL_DECLS)}/{len(REQUIRED_T1_MODEL_DECLS)} T1 model declarations "
            "verified; charon + aeneas extraction succeeded."
        )
    else:
        print(
            "[T1 Model & L2.5 Readiness] PASS: 0 Aeneas blockers in gfc3_kernel.rs/i256.rs; "
            f"{len(REQUIRED_T1_MODEL_DECLS)}/{len(REQUIRED_T1_MODEL_DECLS)} T1 model declarations "
            "verified (real Charon/Aeneas L2.5 extraction NOT run; pass --run-charon-aeneas in CI)."
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
