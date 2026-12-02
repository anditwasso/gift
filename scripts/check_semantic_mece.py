#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Level-3 Proof-Grade Semantic MECE Verifier.

Mechanically verifies four semantic invariants across the Gift repository
using only the Python 3 standard library:
  - Check A: 101-OpCode algebraic completeness (`OpCodeFamily`, `ALL_OPCODES`)
    and 100% explicit variant handling across all 7 core IR consumers.
  - Check B: Diagnostic code registration (`crates/gift-ir/src/diag.rs`
    `define_diag_codes!` E-* codes subset of `spec/machine/diagnostics_v1.json`).
  - Check C: Zero arbitrary SLOC cap regressions in governance scripts and
    whole-crate atomicity in the 6-stratum (`S1`..`S6`) MECE partition.
  - Check D: `rust0` monolith decomposition (6 cohesive submodules + thin
    `rust0_masterpiece.rs` facade <= 50 lines) and external Lean 4 / MECE CI guard.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import re
import sys
from pathlib import Path
from typing import Dict, List, Set, Tuple

ROOT = Path(__file__).resolve().parent.parent

EXPECTED_OPCODE_COUNT = 101

CORE_OPCODE_CONSUMERS: List[Tuple[str, str]] = [
    ("UpqVm", "crates/gift-runtime/src/vm.rs"),
    ("cranelift_backend", "crates/gift-codegen/src/cranelift_backend.rs"),
    ("wasm_emit", "crates/gift-codegen/src/wasm_emit.rs"),
    ("x86_64", "crates/gift-codegen/src/x86_64.rs"),
    ("aarch64", "crates/gift-codegen/src/aarch64.rs"),
    ("riscv64", "crates/gift-codegen/src/riscv64.rs"),
    ("vc_gen", "crates/gift-verify/src/vc_gen.rs"),
]

FORBIDDEN_SLOC_BUDGET_TOKENS: Tuple[str, ...] = (
    "ADVISORY_PROD_BUDGETS",
    "ADVISORY_MK_BUDGET",
)

SLOC_CHECK_SCRIPTS: Tuple[str, ...] = (
    "scripts/check_tcb_sloc.py",
    "scripts/sync_docs.py",
)

DIAG_ERROR_RE = re.compile(r'"(E-[A-Z]+-[A-Z0-9-]+)"')

RUST0_SUBMODULES: Tuple[str, ...] = (
    "mod.rs",
    "types.rs",
    "emit_expr.rs",
    "emit_fn.rs",
    "workspace.rs",
    "audit.rs",
)
RUST0_FACADE_PATH = "crates/gift-codegen/src/rust0_masterpiece.rs"
RUST0_FACADE_MAX_LINES = 50
LEAN4_CI_WORKFLOW_PATH = ".github/workflows/lean4-and-mece-ci.yml"
LEAN4_CI_REQUIRED_TOKENS: Tuple[str, ...] = (
    "leanprover/lean4:v4.36.0",
    "check_semantic_mece.py",
)


def parse_frozen_opcodes(upq_path: Path) -> Tuple[List[str], bool, bool]:
    """Extract all frozen `OpCode` variants from `define_opcodes!` in `upq.rs`."""
    src = upq_path.read_text(encoding="utf-8")
    m_block = re.search(r"define_opcodes!\s*\{(.*?)\n\}", src, re.S)
    if not m_block:
        return [], False, False
    opcodes = re.findall(
        r"^\s*([A-Z][A-Za-z0-9]+)\s*=\s*0x[0-9A-Fa-f]+",
        m_block.group(1),
        re.M,
    )
    has_family = bool(re.search(r"\bpub\s+enum\s+OpCodeFamily\b", src))
    has_all_opcodes = bool(re.search(r"\bALL_OPCODES\b", src))
    return opcodes, has_family, has_all_opcodes


def check_a_opcodes(root: Path) -> Dict[str, object]:
    """Check A: 101-OpCode algebraic completeness and 7-consumer coverage."""
    upq_path = root / "crates/gift-ir/src/upq.rs"
    opcodes, has_family, has_all_opcodes = parse_frozen_opcodes(upq_path)
    opcode_set = set(opcodes)

    consumer_reports: Dict[str, Dict[str, object]] = {}
    all_consumers_complete = True
    for name, rel in CORE_OPCODE_CONSUMERS:
        fp = root / rel
        if not fp.is_file():
            consumer_reports[name] = {
                "path": rel,
                "covered": 0,
                "total": len(opcodes),
                "missing": sorted(opcode_set),
                "ok": False,
            }
            all_consumers_complete = False
            continue
        txt = fp.read_text(encoding="utf-8")
        mentioned = {op for op in opcode_set if re.search(rf"\bOpCode::{op}\b", txt)}
        missing = sorted(opcode_set - mentioned)
        ok = len(missing) == 0 and len(opcodes) == EXPECTED_OPCODE_COUNT
        if not ok:
            all_consumers_complete = False
        consumer_reports[name] = {
            "path": rel,
            "covered": len(mentioned),
            "total": len(opcodes),
            "missing": missing,
            "ok": ok,
        }

    ok = (
        len(opcodes) == EXPECTED_OPCODE_COUNT
        and has_family
        and has_all_opcodes
        and all_consumers_complete
    )
    return {
        "ok": ok,
        "opcode_count": len(opcodes),
        "expected_opcode_count": EXPECTED_OPCODE_COUNT,
        "has_opcode_family": has_family,
        "has_all_opcodes": has_all_opcodes,
        "consumers": consumer_reports,
    }


def check_b_diagnostics(root: Path) -> Dict[str, object]:
    """Check B: Every `E-*` code in `diag.rs::define_diag_codes!` is in `diagnostics_v1.json`."""
    json_path = root / "spec/machine/diagnostics_v1.json"
    diag_path = root / "crates/gift-ir/src/diag.rs"

    registry = json.loads(json_path.read_text(encoding="utf-8"))
    registered_codes: Set[str] = set(registry.get("diagnostics", {}).keys())

    diag_src = diag_path.read_text(encoding="utf-8")
    m_def = re.search(r"define_diag_codes!\s*\{(.*?)\n\}", diag_src, re.S)
    block = m_def.group(1) if m_def else ""
    emitted_errors: Set[str] = set(DIAG_ERROR_RE.findall(block))
    unregistered = sorted(emitted_errors - registered_codes)

    return {
        "ok": len(emitted_errors) > 0 and len(unregistered) == 0,
        "registered_total": len(registered_codes),
        "diag_rs_error_codes": len(emitted_errors),
        "unregistered_count": len(unregistered),
        "unregistered": unregistered,
    }


def parse_workspace_members(cargo_toml: Path) -> List[str]:
    """Parse `[workspace].members` list from root `Cargo.toml` without external TOML libs."""
    txt = cargo_toml.read_text(encoding="utf-8")
    m_members = re.search(r"members\s*=\s*\[(.*?)\]", txt, re.S)
    if not m_members:
        return []
    return re.findall(r'"([^"]+)"', m_members.group(1))


def check_c_sloc_and_atomicity(root: Path) -> Dict[str, object]:
    """Check C: Zero arbitrary SLOC cap regressions and whole-crate S1..S6 atomicity."""
    sloc_violations: List[str] = []
    for rel in SLOC_CHECK_SCRIPTS:
        fp = root / rel
        if not fp.is_file():
            sloc_violations.append(f"missing script: {rel}")
            continue
        txt = fp.read_text(encoding="utf-8")
        for token in FORBIDDEN_SLOC_BUDGET_TOKENS:
            if token in txt:
                sloc_violations.append(f"{rel} contains forbidden token `{token}`")

    bp_path = root / "scripts/check_mece_blueprint.py"
    bp_src = bp_path.read_text(encoding="utf-8")
    has_six_strata = all(f'"{s}"' in bp_src for s in ("S1", "S2", "S3", "S4", "S5", "S6"))
    intra_crate_carving = bool(re.search(r'and\s+not\s+path\.startswith\(\s*"crates/', bp_src))

    spec = importlib.util.spec_from_file_location("check_mece_blueprint", bp_path)
    split_crates: List[Dict[str, object]] = []
    members = parse_workspace_members(root / "Cargo.toml")
    if spec and spec.loader:
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        for member in members:
            probe_paths = [f"{member}/Cargo.toml", f"{member}/src/lib.rs", f"{member}/src/main.rs"]
            strata: Set[str] = set()
            for probe in probe_paths:
                for hit in mod.match_domains(probe):
                    strata.add(hit)
            if len(strata) != 1:
                split_crates.append({"crate": member, "strata": sorted(strata)})
    else:
        sloc_violations.append("failed to import scripts/check_mece_blueprint.py")

    ok = (
        len(sloc_violations) == 0
        and has_six_strata
        and not intra_crate_carving
        and len(members) > 0
        and len(split_crates) == 0
    )
    return {
        "ok": ok,
        "sloc_violations": sloc_violations,
        "has_six_strata": has_six_strata,
        "intra_crate_carving": intra_crate_carving,
        "workspace_crates_checked": len(members),
        "split_crates": split_crates,
    }


def check_d_monolith_and_ci(root: Path) -> Dict[str, object]:
    """Check D: `rust0` monolith decomposition and external Lean 4 / MECE CI guard."""
    rust0_dir = root / "crates/gift-codegen/src/rust0"
    missing_submodules = [
        name for name in RUST0_SUBMODULES if not (rust0_dir / name).is_file()
    ]

    facade_fp = root / RUST0_FACADE_PATH
    facade_exists = facade_fp.is_file()
    facade_lines = (
        len(facade_fp.read_text(encoding="utf-8").splitlines())
        if facade_exists
        else -1
    )
    facade_thin = facade_exists and facade_lines <= RUST0_FACADE_MAX_LINES

    ci_fp = root / LEAN4_CI_WORKFLOW_PATH
    ci_exists = ci_fp.is_file()
    ci_txt = ci_fp.read_text(encoding="utf-8") if ci_exists else ""
    missing_ci_tokens = [
        tok for tok in LEAN4_CI_REQUIRED_TOKENS if tok not in ci_txt
    ]

    ok = (
        len(missing_submodules) == 0
        and facade_thin
        and ci_exists
        and len(missing_ci_tokens) == 0
    )
    return {
        "ok": ok,
        "rust0_submodules_present": len(RUST0_SUBMODULES) - len(missing_submodules),
        "rust0_submodules_expected": len(RUST0_SUBMODULES),
        "missing_submodules": missing_submodules,
        "facade_path": RUST0_FACADE_PATH,
        "facade_lines": facade_lines,
        "facade_max_lines": RUST0_FACADE_MAX_LINES,
        "ci_workflow_exists": ci_exists,
        "missing_ci_tokens": missing_ci_tokens,
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Level-3 Proof-Grade Semantic MECE Verifier (OpCodes, Diagnostics, Atomicity)."
    )
    parser.add_argument("--json", action="store_true", help="Emit machine-readable JSON report")
    args = parser.parse_args()

    res_a = check_a_opcodes(ROOT)
    res_b = check_b_diagnostics(ROOT)
    res_c = check_c_sloc_and_atomicity(ROOT)
    res_d = check_d_monolith_and_ci(ROOT)
    passed = bool(res_a["ok"] and res_b["ok"] and res_c["ok"] and res_d["ok"])

    if args.json:
        print(
            json.dumps(
                {
                    "status": "PASS" if passed else "FAIL",
                    "check_a_opcodes": res_a,
                    "check_b_diagnostics": res_b,
                    "check_c_sloc_and_atomicity": res_c,
                    "check_d_monolith_and_ci": res_d,
                },
                indent=2,
            )
        )
        return 0 if passed else 1

    print("=== Level-3 Semantic MECE Verification ===")
    print(
        f"[Check A] Frozen OpCodes: {res_a['opcode_count']}/{res_a['expected_opcode_count']} "
        f"(OpCodeFamily={res_a['has_opcode_family']}, ALL_OPCODES={res_a['has_all_opcodes']})"
    )
    for name, info in res_a["consumers"].items():  # type: ignore[union-attr]
        status = "OK" if info["ok"] else "MISSING"
        print(
            f"  - {name:<18s} {info['covered']:>3}/{info['total']:<3} [{status}]"
            + (f" missing={info['missing'][:5]}" if info["missing"] else "")
        )
    print(
        f"[Check B] Diagnostics: {res_b['diag_rs_error_codes']} diag.rs E-* codes vs "
        f"{res_b['registered_total']} registered ({res_b['unregistered_count']} unregistered)"
    )
    print(
        f"[Check C] Atomicity & Zero SLOC Caps: S1..S6={res_c['has_six_strata']}, "
        f"intra_crate_carving={res_c['intra_crate_carving']}, "
        f"crates={res_c['workspace_crates_checked']}, "
        f"split_crates={len(res_c['split_crates'])}, "  # type: ignore[arg-type]
        f"sloc_violations={len(res_c['sloc_violations'])}"  # type: ignore[arg-type]
    )
    print(
        f"[Check D] Monolith & CI Guard: rust0_submodules="
        f"{res_d['rust0_submodules_present']}/{res_d['rust0_submodules_expected']}, "
        f"facade_lines={res_d['facade_lines']}<={res_d['facade_max_lines']}, "
        f"ci_workflow={res_d['ci_workflow_exists']}, "
        f"missing_ci_tokens={res_d['missing_ci_tokens']}"
    )
    if passed:
        print("PASS: Level-3 Semantic MECE verified (101/101 opcodes, 0 unregistered diagnostics, whole-crate S1..S6, rust0+CI guard)")
        return 0

    print("FAIL: Level-3 Semantic MECE gate detected violations")
    return 1


if __name__ == "__main__":
    sys.exit(main())
