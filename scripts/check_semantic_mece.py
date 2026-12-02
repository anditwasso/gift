#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Full-Information Fractal MECE & Algorithm Lower-Bound Verifier.

Mechanically verifies seven semantic and structural invariants across the Gift
repository using only the Python 3 standard library:
  - Check A: 101-OpCode algebraic completeness (`OpCodeFamily`, `ALL_OPCODES`)
    and 100% explicit variant handling across all 7 core IR consumers.
  - Check B: Diagnostic code registration (`crates/gift-ir/src/diag.rs`
    `define_diag_codes!` E-* codes subset of `spec/machine/diagnostics_v1.json`).
  - Check C: Zero arbitrary SLOC cap regressions in governance scripts and
    whole-crate atomicity in the 6-stratum (`S1`..`S6`) MECE partition.
  - Check D: Monolith decomposition (`rust0/` 6 modules + thin facade <= 50 lines,
    `gift-lsp/src/ide/` >= 5 modules + thin `ide_features.rs` <= 50 lines,
    `bin/giftc/src/{render,build_targets,commands}.rs`,
    `editors/vscode-gift/src/{rpc,providers,dap_factory}.js`) and external
    Lean 4 / MECE CI guard.
  - Check E: Wall-2 12-micro-kernel bitmask bijection (`tcb/gift-mk-*` == 12,
    `MK_VALID_MASK == 0x1FFF`, `ALL_GATES_MASK == 0xF`).
  - Check F: `SyntaxKind` CST coverage (`parser.rs`, `fmt.rs`, `lower.rs`) and
    Algorithm Lower-Bound Ledger Homomorphic Fusion Axioms (`F1..F4`).
  - Check G: Unified 6-Plane Full-Information Fractal MECE Summary (`17` wire
    structs, `64` red-team vectors, `30` Mermaid diagrams `G01..G30`,
    non-empty Diátaxis 4 quadrants, and `gift-syntax/src/parser/` submodules).
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import re
import sys
from pathlib import Path
from typing import Dict, List, Optional, Set, Tuple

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

IDE_DIR_PATH = "crates/gift-lsp/src/ide"
IDE_MIN_SUBMODULES = 5
IDE_FACADE_PATH = "crates/gift-lsp/src/ide_features.rs"
IDE_FACADE_MAX_LINES = 50

GIFTC_REQUIRED_MODULES: Tuple[str, ...] = (
    "bin/giftc/src/render.rs",
    "bin/giftc/src/build_targets.rs",
    "bin/giftc/src/commands.rs",
)

VSCODE_REQUIRED_MODULES: Tuple[str, ...] = (
    "editors/vscode-gift/src/rpc.js",
    "editors/vscode-gift/src/providers.js",
    "editors/vscode-gift/src/dap_factory.js",
)

LEAN4_CI_WORKFLOW_PATH = ".github/workflows/lean4-and-mece-ci.yml"
LEAN4_CI_REQUIRED_TOKENS: Tuple[str, ...] = (
    "leanprover/lean4:v4.36.0",
    "check_semantic_mece.py",
)

EXPECTED_MK_COUNT = 12
EXPECTED_MK_VALID_MASK = 0x1FFF
EXPECTED_ALL_GATES_MASK = 0x0F
VERDICT_MUX_PATH = "tcb/gift-verdict-mux/src/lib.rs"

CST_PATH = "crates/gift-syntax/src/cst.rs"
SYNTAX_CONSUMERS: Tuple[Tuple[str, str], ...] = (
    ("parser", "crates/gift-syntax/src/parser.rs"),
    ("fmt", "crates/gift-syntax/src/fmt.rs"),
    ("lower", "crates/gift-syntax/src/lower.rs"),
)
ALGORITHM_LEDGER_PATH = "docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md"
REQUIRED_FUSION_AXIOMS: Tuple[str, ...] = ("F1", "F2", "F3", "F4")

WIRE_PROTOCOLS_PATH = "spec/machine/wire_protocols_v1.json"
EXPECTED_WIRE_STRUCT_COUNT = 17
REDTEAM_MANIFEST_PATH = "spec/machine/redteam_64_manifest.json"
EXPECTED_REDTEAM_VECTOR_COUNT = 64
MERMAID_DIAGRAMS_DIR = "docs/diagrams/mmd"
EXPECTED_MERMAID_DIAGRAM_COUNT = 30
MERMAID_DIAGRAM_RE = re.compile(r"^G(?:0[1-9]|[12][0-9]|30)_.*\.mmd$")
DIATAXIS_QUADRANTS: Tuple[str, ...] = (
    "docs/tutorials",
    "docs/how-to",
    "docs/reference",
    "docs/architecture",
)
PARSER_DIR_PATH = "crates/gift-syntax/src/parser"
PARSER_REQUIRED_SUBMODULES: Tuple[str, ...] = (
    "items.rs",
    "expr.rs",
    "types_pats.rs",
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
    """Check D: Monolith decomposition (`rust0`, `ide`, `giftc`, `vscode-gift`) & Lean 4 CI guard."""
    rust0_dir = root / "crates/gift-codegen/src/rust0"
    missing_rust0 = [name for name in RUST0_SUBMODULES if not (rust0_dir / name).is_file()]
    rust0_facade_fp = root / RUST0_FACADE_PATH
    rust0_facade_lines = (
        len(rust0_facade_fp.read_text(encoding="utf-8").splitlines())
        if rust0_facade_fp.is_file()
        else -1
    )
    rust0_facade_thin = rust0_facade_fp.is_file() and rust0_facade_lines <= RUST0_FACADE_MAX_LINES

    ide_dir = root / IDE_DIR_PATH
    ide_modules = (
        sorted(p.name for p in ide_dir.glob("*.rs") if not p.name.endswith("_tests.rs"))
        if ide_dir.is_dir()
        else []
    )
    ide_facade_fp = root / IDE_FACADE_PATH
    ide_facade_lines = (
        len(ide_facade_fp.read_text(encoding="utf-8").splitlines())
        if ide_facade_fp.is_file()
        else -1
    )
    ide_facade_thin = ide_facade_fp.is_file() and ide_facade_lines <= IDE_FACADE_MAX_LINES

    missing_giftc = [rel for rel in GIFTC_REQUIRED_MODULES if not (root / rel).is_file()]
    missing_vscode = [rel for rel in VSCODE_REQUIRED_MODULES if not (root / rel).is_file()]

    ci_fp = root / LEAN4_CI_WORKFLOW_PATH
    ci_exists = ci_fp.is_file()
    ci_txt = ci_fp.read_text(encoding="utf-8") if ci_exists else ""
    missing_ci_tokens = [tok for tok in LEAN4_CI_REQUIRED_TOKENS if tok not in ci_txt]

    ok = (
        len(missing_rust0) == 0
        and rust0_facade_thin
        and len(ide_modules) >= IDE_MIN_SUBMODULES
        and ide_facade_thin
        and len(missing_giftc) == 0
        and len(missing_vscode) == 0
        and ci_exists
        and len(missing_ci_tokens) == 0
    )
    return {
        "ok": ok,
        "rust0_submodules_present": len(RUST0_SUBMODULES) - len(missing_rust0),
        "rust0_submodules_expected": len(RUST0_SUBMODULES),
        "missing_rust0_submodules": missing_rust0,
        "rust0_facade_lines": rust0_facade_lines,
        "rust0_facade_max_lines": RUST0_FACADE_MAX_LINES,
        "ide_submodules_present": len(ide_modules),
        "ide_submodules_expected": IDE_MIN_SUBMODULES,
        "ide_facade_lines": ide_facade_lines,
        "ide_facade_max_lines": IDE_FACADE_MAX_LINES,
        "missing_giftc_modules": missing_giftc,
        "missing_vscode_modules": missing_vscode,
        "ci_workflow_exists": ci_exists,
        "missing_ci_tokens": missing_ci_tokens,
    }


def parse_rust_const_int(src: str, name: str) -> Optional[int]:
    """Parse a `pub const NAME: <uint> = <int_lit>;` declaration from Rust source."""
    m = re.search(
        rf"\bpub\s+const\s+{re.escape(name)}\s*:\s*(?:u8|u16|u32|u64|usize)\s*=\s*([^;]+);",
        src,
    )
    if not m:
        return None
    raw = re.sub(r"(?:u8|u16|u32|u64|usize)$", "", m.group(1).strip()).replace("_", "")
    try:
        return int(raw, 0)
    except ValueError:
        return None


def check_e_wall2_bitmask_bijection(root: Path) -> Dict[str, object]:
    """Check E: Wall-2 12-micro-kernel bitmask bijection (`tcb/gift-mk-*` & `gift-verdict-mux`)."""
    tcb_dir = root / "tcb"
    mk_crates = (
        sorted(
            p.name
            for p in tcb_dir.iterdir()
            if p.is_dir() and p.name.startswith("gift-mk-") and (p / "Cargo.toml").is_file()
        )
        if tcb_dir.is_dir()
        else []
    )
    mux_fp = root / VERDICT_MUX_PATH
    mux_src = mux_fp.read_text(encoding="utf-8") if mux_fp.is_file() else ""
    mk_valid_mask = parse_rust_const_int(mux_src, "MK_VALID_MASK")
    all_gates_mask = parse_rust_const_int(mux_src, "ALL_GATES_MASK")

    expected_bijection_mask = (1 << (1 + len(mk_crates))) - 1
    ok = (
        len(mk_crates) == EXPECTED_MK_COUNT
        and mk_valid_mask == EXPECTED_MK_VALID_MASK
        and mk_valid_mask == expected_bijection_mask
        and all_gates_mask == EXPECTED_ALL_GATES_MASK
    )
    return {
        "ok": ok,
        "microkernel_count": len(mk_crates),
        "expected_microkernel_count": EXPECTED_MK_COUNT,
        "mk_valid_mask": f"0x{mk_valid_mask:04X}" if mk_valid_mask is not None else None,
        "expected_mk_valid_mask": f"0x{EXPECTED_MK_VALID_MASK:04X}",
        "all_gates_mask": f"0x{all_gates_mask:02X}" if all_gates_mask is not None else None,
        "expected_all_gates_mask": f"0x{EXPECTED_ALL_GATES_MASK:02X}",
    }


def check_f_syntax_and_algorithm_ledger(root: Path) -> Dict[str, object]:
    """Check F: `SyntaxKind` coverage (`parser`/`fmt`/`lower`) & Algorithm Ledger `F1..F4`."""
    cst_fp = root / CST_PATH
    cst_src = cst_fp.read_text(encoding="utf-8") if cst_fp.is_file() else ""
    m_enum = re.search(r"pub\s+enum\s+SyntaxKind\s*\{(.*?)\n\}", cst_src, re.S)
    variants = (
        re.findall(r"^\s*([A-Z][A-Za-z0-9]+)\s*=\s*\d+", m_enum.group(1), re.M)
        if m_enum
        else []
    )
    variant_set = set(variants)

    consumer_hits: Dict[str, int] = {}
    combined_covered: Set[str] = set()
    for name, rel in SYNTAX_CONSUMERS:
        fp = root / rel
        if not fp.is_file():
            consumer_hits[name] = 0
            continue
        txt = fp.read_text(encoding="utf-8")
        # Match `SyntaxKind::Var`, `S::Var`, `T::Var`, or `TokenKind::Var`.
        hits = {
            v
            for v in variant_set
            if re.search(rf"\b(?:SyntaxKind|S|T|TokenKind)::{v}\b", txt)
        }
        consumer_hits[name] = len(hits)
        combined_covered |= hits

    ledger_fp = root / ALGORITHM_LEDGER_PATH
    ledger_exists = ledger_fp.is_file()
    ledger_txt = ledger_fp.read_text(encoding="utf-8") if ledger_exists else ""
    missing_axioms = [
        ax for ax in REQUIRED_FUSION_AXIOMS if not re.search(rf"\b{ax}\b", ledger_txt)
    ]

    ok = (
        len(variants) > 0
        and all(count > 0 for count in consumer_hits.values())
        and ledger_exists
        and len(missing_axioms) == 0
    )
    return {
        "ok": ok,
        "syntax_kind_count": len(variants),
        "combined_covered": len(combined_covered),
        "consumer_hits": consumer_hits,
        "ledger_exists": ledger_exists,
        "missing_fusion_axioms": missing_axioms,
    }


def check_g_unified_6plane_summary(root: Path) -> Dict[str, object]:
    """Check G: Unified 6-Plane Full-Information Fractal MECE Summary."""
    wire_fp = root / WIRE_PROTOCOLS_PATH
    wire_structs = 0
    if wire_fp.is_file():
        wire_data = json.loads(wire_fp.read_text(encoding="utf-8"))
        structs = wire_data.get("structs", {})
        wire_structs = len(structs) if isinstance(structs, (dict, list)) else 0

    rt_fp = root / REDTEAM_MANIFEST_PATH
    redteam_vectors = 0
    if rt_fp.is_file():
        rt_data = json.loads(rt_fp.read_text(encoding="utf-8"))
        vectors = rt_data.get("vectors", [])
        redteam_vectors = len(vectors) if isinstance(vectors, (list, dict)) else 0

    mmd_dir = root / MERMAID_DIAGRAMS_DIR
    mermaid_files = (
        sorted(p.name for p in mmd_dir.iterdir() if p.is_file() and MERMAID_DIAGRAM_RE.match(p.name))
        if mmd_dir.is_dir()
        else []
    )

    diataxis_counts: Dict[str, int] = {}
    empty_quadrants: List[str] = []
    for rel in DIATAXIS_QUADRANTS:
        qdir = root / rel
        count = sum(1 for f in qdir.rglob("*") if f.is_file()) if qdir.is_dir() else 0
        diataxis_counts[rel] = count
        if count == 0:
            empty_quadrants.append(rel)

    parser_dir = root / PARSER_DIR_PATH
    missing_parser_submodules = [
        name for name in PARSER_REQUIRED_SUBMODULES if not (parser_dir / name).is_file()
    ]

    ok = (
        wire_structs == EXPECTED_WIRE_STRUCT_COUNT
        and redteam_vectors == EXPECTED_REDTEAM_VECTOR_COUNT
        and len(mermaid_files) == EXPECTED_MERMAID_DIAGRAM_COUNT
        and len(empty_quadrants) == 0
        and len(missing_parser_submodules) == 0
    )
    return {
        "ok": ok,
        "wire_structs": wire_structs,
        "expected_wire_structs": EXPECTED_WIRE_STRUCT_COUNT,
        "redteam_vectors": redteam_vectors,
        "expected_redteam_vectors": EXPECTED_REDTEAM_VECTOR_COUNT,
        "mermaid_diagrams": len(mermaid_files),
        "expected_mermaid_diagrams": EXPECTED_MERMAID_DIAGRAM_COUNT,
        "diataxis_quadrants": diataxis_counts,
        "empty_diataxis_quadrants": empty_quadrants,
        "parser_submodules_present": len(PARSER_REQUIRED_SUBMODULES) - len(missing_parser_submodules),
        "parser_submodules_expected": len(PARSER_REQUIRED_SUBMODULES),
        "missing_parser_submodules": missing_parser_submodules,
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Full-Information Fractal MECE & Algorithm Lower-Bound Verifier (Checks A-G)."
    )
    parser.add_argument("--json", action="store_true", help="Emit machine-readable JSON report")
    args = parser.parse_args()

    res_a = check_a_opcodes(ROOT)
    res_b = check_b_diagnostics(ROOT)
    res_c = check_c_sloc_and_atomicity(ROOT)
    res_d = check_d_monolith_and_ci(ROOT)
    res_e = check_e_wall2_bitmask_bijection(ROOT)
    res_f = check_f_syntax_and_algorithm_ledger(ROOT)
    res_g = check_g_unified_6plane_summary(ROOT)
    passed = bool(
        res_a["ok"]
        and res_b["ok"]
        and res_c["ok"]
        and res_d["ok"]
        and res_e["ok"]
        and res_f["ok"]
        and res_g["ok"]
    )

    if args.json:
        print(
            json.dumps(
                {
                    "status": "PASS" if passed else "FAIL",
                    "check_a_opcodes": res_a,
                    "check_b_diagnostics": res_b,
                    "check_c_sloc_and_atomicity": res_c,
                    "check_d_monolith_and_ci": res_d,
                    "check_e_wall2_bitmask_bijection": res_e,
                    "check_f_syntax_and_algorithm_ledger": res_f,
                    "check_g_unified_6plane_summary": res_g,
                },
                indent=2,
            )
        )
        return 0 if passed else 1

    print("=== Full-Information Fractal MECE Verification (Checks A-G) ===")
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
        f"[Check D] Monolith & CI Guard: rust0={res_d['rust0_submodules_present']}/{res_d['rust0_submodules_expected']} "
        f"(facade={res_d['rust0_facade_lines']}<={res_d['rust0_facade_max_lines']}), "
        f"ide={res_d['ide_submodules_present']}>={res_d['ide_submodules_expected']} "
        f"(facade={res_d['ide_facade_lines']}<={res_d['ide_facade_max_lines']}), "
        f"missing_giftc={res_d['missing_giftc_modules']}, "
        f"missing_vscode={res_d['missing_vscode_modules']}, "
        f"ci={res_d['ci_workflow_exists']}"
    )
    print(
        f"[Check E] Wall-2 Bitmask Bijection: mk_crates={res_e['microkernel_count']}/{res_e['expected_microkernel_count']}, "
        f"MK_VALID_MASK={res_e['mk_valid_mask']} (expected {res_e['expected_mk_valid_mask']}), "
        f"ALL_GATES_MASK={res_e['all_gates_mask']} (expected {res_e['expected_all_gates_mask']})"
    )
    print(
        f"[Check F] SyntaxKind & Algorithm Ledger: SyntaxKind={res_f['syntax_kind_count']} "
        f"(covered={res_f['combined_covered']}, consumers={res_f['consumer_hits']}), "
        f"ledger={res_f['ledger_exists']}, missing_axioms={res_f['missing_fusion_axioms']}"
    )
    print(
        f"[Check G] Unified 6-Plane Summary: wire_structs={res_g['wire_structs']}/{res_g['expected_wire_structs']}, "
        f"redteam_vectors={res_g['redteam_vectors']}/{res_g['expected_redteam_vectors']}, "
        f"diagrams={res_g['mermaid_diagrams']}/{res_g['expected_mermaid_diagrams']}, "
        f"diataxis_empty={res_g['empty_diataxis_quadrants']}, "
        f"parser={res_g['parser_submodules_present']}/{res_g['parser_submodules_expected']}"
        + (f" missing={res_g['missing_parser_submodules']}" if res_g["missing_parser_submodules"] else "")
    )
    if passed:
        print("PASS: Full-Information Fractal MECE verified (Checks A-G all green)")
        return 0

    print("FAIL: Full-Information Fractal MECE gate detected violations")
    return 1


if __name__ == "__main__":
    sys.exit(main())
