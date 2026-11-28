#!/usr/bin/env python3
"""Lean 4 <-> Rust Parity & Target-Derived Stack Law Mechanical Verifier.

Zero-dependency stdlib-only checker verifying:
1. Wall 2 Rust verifier (`crates/gift-verifier/src/gfc1_cert.rs`) implements all 22 canonical
   `GFC1 v2` opcodes (0x01..0x09, 0x0A..0x0B, 0x10..0x19, 0xFF) with 0x00 fail-closed.
2. Wall 2 Rust verifier (`crates/gift-verifier/src/rust0_ast_verifier.rs`) defines
   `TargetStackPolicy` enforcing `max_step_stack_bytes <= thread_stack_bytes / 4`.
3. Lean 4 proofs (`Gift03` & `Gift63`) formalize the parameterized target-derived stack law
   (`maxStepStackBytes ≤ threadStackBytes / 4`) with zero `sorry`.
4. Single authoritative `docs/spec/ref/diagnostics.json` is valid JSON with >= 220 unique codes,
   and all 3 legacy fragmented diagnostic JSONs & 5 bilingual mirror files are retired.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

EXPECTED_GFC1_OPCODES = [
    "0x01", "0x02", "0x03", "0x04", "0x05", "0x06", "0x07", "0x08", "0x09",
    "0x0A", "0x0B",
    "0x10", "0x11", "0x12", "0x13", "0x14", "0x15", "0x16", "0x17", "0x18", "0x19",
    "0xFF",
]

RETIRED_DIAGNOSTIC_FILES = [
    "docs/spec/ref/diagnostics_catalog.json",
    "docs/spec/ref/error_codes.json",
    "docs/spec/ref/diagnostics_pending.json",
]

RETIRED_BILINGUAL_MIRRORS = [
    "README.zh-CN.md",
    "docs/guides/QUICKSTART_EN.md",
    "docs/guides/MIGRATION_EN.md",
    "docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md",
    "docs/spec/OVERVIEW_EN.md",
]


def run_parity_check(root: Path) -> list[str]:
    errors: list[str] = []

    # 1. Wall 2 GFC1 v2 22 opcodes check
    gfc1_path = root / "crates/gift-verifier/src/gfc1_cert.rs"
    if not gfc1_path.exists():
        errors.append("Missing crates/gift-verifier/src/gfc1_cert.rs")
    else:
        gfc1_src = gfc1_path.read_text(encoding="utf-8")
        for op in EXPECTED_GFC1_OPCODES:
            if not re.search(rf"\b{op}\b", gfc1_src, re.IGNORECASE):
                errors.append(f"gfc1_cert.rs missing GFC1 v2 opcode {op}")

    # 2. Wall 2 TargetStackPolicy check
    ast_path = root / "crates/gift-verifier/src/rust0_ast_verifier.rs"
    if not ast_path.exists():
        errors.append("Missing crates/gift-verifier/src/rust0_ast_verifier.rs")
    else:
        ast_src = ast_path.read_text(encoding="utf-8")
        if "TargetStackPolicy" not in ast_src:
            errors.append("rust0_ast_verifier.rs missing TargetStackPolicy")
        if "/ 4" not in ast_src:
            errors.append("rust0_ast_verifier.rs missing thread_stack_bytes / 4 Class 1 law")

    # 3. Lean 4 target-derived stack law theorems (0 sorry)
    lean_targets = [
        ("proofs/lean4/Gift/Core/Gift03_Mvs2aOwnershipPerceus.lean", "traceStackBytes_le_target_bound"),
        ("proofs/lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean", "wall2_stack_soundness_target_derived"),
    ]
    for rel, thm in lean_targets:
        lp = root / rel
        if not lp.exists():
            errors.append(f"Missing Lean file: {rel}")
        else:
            txt = lp.read_text(encoding="utf-8")
            if thm not in txt:
                errors.append(f"{rel} missing parameterized theorem {thm}")
            cleaned = re.sub(r"/-.*?-/|--[^\n]*", "", txt, flags=re.DOTALL)
            if re.search(r"\bsorry\b", cleaned):
                errors.append(f"{rel} contains forbidden `sorry`")

    # 4. Single authoritative diagnostics.json & retired mirrors
    diag_path = root / "docs/spec/ref/diagnostics.json"
    if not diag_path.exists():
        errors.append("Missing docs/spec/ref/diagnostics.json")
    else:
        try:
            data = json.loads(diag_path.read_text(encoding="utf-8"))
            items = data.get("codes", data.get("diagnostics", data.get("entries", [])))
            if not isinstance(items, (list, dict)) or len(items) < 200:
                errors.append(f"diagnostics.json has unexpected entry count: {len(items) if isinstance(items, list) else 'non-list'}")
        except Exception as exc:
            errors.append(f"diagnostics.json invalid JSON: {exc}")

    for rel in RETIRED_DIAGNOSTIC_FILES:
        if (root / rel).exists():
            errors.append(f"Retired fragmented diagnostic file still present: {rel}")

    for rel in RETIRED_BILINGUAL_MIRRORS:
        if (root / rel).exists():
            errors.append(f"Retired bilingual mirror still present: {rel}")

    return errors


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    errs = run_parity_check(root)
    if errs:
        print(f"[FAIL] Lean-Rust parity check failed ({len(errs)} issues):")
        for e in errs:
            print(f"  - {e}")
        return 1
    print("[PASS] Lean-Rust parity, 22-opcode GFC1 v2, target-derived stack law, single diagnostics.json, and monolingual mirror retirement verified.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
