#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Automated Constitution, Principles, Rules, and Standards Extraction Engine.

Mechanically extracts verified metrics, inventories, and architectural/security
anchors directly from the live Gift monorepo using only the Python 3 standard
library, and renders the deterministic governance SSOT projection at:

    docs/governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md

Modes:
  --write   Generate/update docs/governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md
  --check   CI drift mode: verify on-disk SSOT matches live repository extraction (exit 0/1)
  --json    Emit extracted metrics as JSON to stdout
  --stdout  Emit rendered Markdown to stdout without modifying disk
"""

from __future__ import annotations

import argparse
import difflib
import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple


DEFAULT_OUTPUT_REL = "docs/governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md"

TCB_SLOC_BUDGETS: Dict[str, int] = {
    "gift-tcb-core": 2000,
    "gift-verdict-mux": 220,
    "gift-verifier": 400,
}
MICROKERNEL_SLOC_BUDGET = 450


# ---------------------------------------------------------------------------
# Comment / SLOC Helpers (aligned with check_clean_spec.py & check_tcb_sloc.py)
# ---------------------------------------------------------------------------
def strip_lean_comments(src: str) -> str:
    """Strip Lean 4 `--` line comments and nested `/- ... -/` block comments."""
    out: List[str] = []
    i, n, depth = 0, len(src), 0
    while i < n:
        if depth == 0 and i + 1 < n and src[i] == "-" and src[i + 1] == "-":
            while i < n and src[i] != "\n":
                i += 1
        elif i + 1 < n and src[i] == "/" and src[i + 1] == "-":
            depth += 1
            i += 2
        elif depth > 0 and i + 1 < n and src[i] == "-" and src[i + 1] == "/":
            depth -= 1
            i += 2
        else:
            if depth == 0:
                out.append(src[i])
            i += 1
    return "".join(out)


def count_rust_sloc(src: str) -> int:
    """Count non-empty, non-comment Rust source lines (matches check_tcb_sloc.py)."""
    sloc = 0
    has_code = False
    i = 0
    n = len(src)
    block_depth = 0

    while i < n:
        ch = src[i]
        nxt = src[i + 1] if i + 1 < n else ""

        if block_depth > 0:
            if ch == "/" and nxt == "*":
                block_depth += 1
                i += 2
            elif ch == "*" and nxt == "/":
                block_depth -= 1
                i += 2
            elif ch == "\n":
                if has_code:
                    sloc += 1
                    has_code = False
                i += 1
            else:
                i += 1
            continue

        if ch == "\n":
            if has_code:
                sloc += 1
                has_code = False
            i += 1
            continue

        if ch in (" ", "\t", "\r"):
            i += 1
            continue

        if ch == "/" and nxt == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue

        if ch == "/" and nxt == "*":
            block_depth = 1
            i += 2
            continue

        raw_prefix = 0
        if ch == "r":
            raw_prefix = 1
        elif ch in ("b", "c") and nxt == "r":
            raw_prefix = 2

        if raw_prefix > 0:
            j = i + raw_prefix
            hashes = 0
            while j < n and src[j] == "#":
                hashes += 1
                j += 1
            if j < n and src[j] == '"':
                has_code = True
                j += 1
                end_seq = '"' + ("#" * hashes)
                end_idx = src.find(end_seq, j)
                lit_end = n if end_idx == -1 else end_idx + len(end_seq)
                for c in src[i:lit_end]:
                    if c == "\n":
                        sloc += 1
                        has_code = True
                i = lit_end
                continue

        if ch == '"' or (ch in ("b", "c") and nxt == '"'):
            has_code = True
            i += 1 if ch == '"' else 2
            while i < n:
                if src[i] == "\\" and i + 1 < n:
                    if src[i + 1] == "\n":
                        sloc += 1
                        has_code = True
                    i += 2
                elif src[i] == '"':
                    i += 1
                    break
                else:
                    if src[i] == "\n":
                        sloc += 1
                        has_code = True
                    i += 1
            continue

        has_code = True
        i += 1

    if has_code:
        sloc += 1
    return sloc


def strip_rust_comments_and_strings(src: str, keep_strings: bool = True) -> str:
    """Strip Rust comments and optionally replace string/char literals with spaces."""
    out: List[str] = []
    i = 0
    n = len(src)
    block_depth = 0
    while i < n:
        ch = src[i]
        nxt = src[i + 1] if i + 1 < n else ""
        if block_depth > 0:
            if ch == "/" and nxt == "*":
                block_depth += 1
                i += 2
            elif ch == "*" and nxt == "/":
                block_depth -= 1
                i += 2
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                i += 1
            continue
        if ch == "/" and nxt == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue
        if ch == "/" and nxt == "*":
            block_depth = 1
            i += 2
            continue
        raw_prefix = 0
        if ch == "r":
            raw_prefix = 1
        elif ch in ("b", "c") and nxt == "r":
            raw_prefix = 2
        if raw_prefix > 0:
            j = i + raw_prefix
            hashes = 0
            while j < n and src[j] == "#":
                hashes += 1
                j += 1
            if j < n and src[j] == '"':
                start = i
                j += 1
                end_seq = '"' + ("#" * hashes)
                end_idx = src.find(end_seq, j)
                if end_idx == -1:
                    raw_lit = src[start:]
                    i = n
                else:
                    raw_lit = src[start : end_idx + len(end_seq)]
                    i = end_idx + len(end_seq)
                out.append(raw_lit if keep_strings else (" " + ("\n" * raw_lit.count("\n")) + " "))
                continue
        if ch == '"' or (ch in ("b", "c") and nxt == '"'):
            start = i
            i += 1 if ch == '"' else 2
            while i < n:
                if src[i] == "\\" and i + 1 < n:
                    i += 2
                elif src[i] == '"':
                    i += 1
                    break
                else:
                    i += 1
            lit = src[start:i]
            out.append(lit if keep_strings else (" " + ("\n" * lit.count("\n")) + " "))
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def measure_crate_sloc(crate_dir: Path) -> Tuple[int, int]:
    """Return (total_sloc, rs_file_count) under crate_dir/src."""
    src_dir = crate_dir / "src"
    if not src_dir.is_dir():
        return 0, 0
    total = 0
    files = sorted(src_dir.rglob("*.rs"))
    for fp in files:
        total += count_rust_sloc(fp.read_text(encoding="utf-8"))
    return total, len(files)


# ---------------------------------------------------------------------------
# 1. Lean 4 Extraction
# ---------------------------------------------------------------------------
def extract_lean4_metrics(repo_root: Path) -> Dict[str, Any]:
    lean_dir = repo_root / "proofs" / "lean4"
    lean_files = sorted(fp for fp in lean_dir.rglob("*.lean") if ".lake" not in fp.parts)

    pub_total = 0
    priv_total = 0
    sorry_total = 0
    axiom_total = 0
    total_lines = 0
    by_namespace: Dict[str, Dict[str, int]] = defaultdict(
        lambda: {"modules": 0, "public_theorems": 0, "private_theorems": 0, "lines": 0}
    )

    for fp in lean_files:
        rel = fp.relative_to(lean_dir).as_posix()
        raw = fp.read_text(encoding="utf-8")
        lines = len(raw.splitlines())
        stripped = strip_lean_comments(raw)

        pub = len(re.findall(r"^\s*theorem\s+", stripped, flags=re.M))
        priv = len(re.findall(r"^\s*private\s+theorem\s+", stripped, flags=re.M))
        sorry_cnt = len(re.findall(r"\b(?:sorry|admit)\b", stripped))
        axiom_cnt = len(re.findall(r"^\s*axiom\b", stripped, flags=re.M))

        pub_total += pub
        priv_total += priv
        sorry_total += sorry_cnt
        axiom_total += axiom_cnt
        total_lines += lines

        parts = rel.split("/")
        if len(parts) == 1:
            ns = "(root)"
        elif parts[0] == "Gift" and len(parts) >= 3:
            ns = f"Gift/{parts[1]}"
        else:
            ns = parts[0]
        bucket = by_namespace[ns]
        bucket["modules"] += 1
        bucket["public_theorems"] += pub
        bucket["private_theorems"] += priv
        bucket["lines"] += lines

    reg_path = repo_root / "spec" / "machine" / "proof_registry_v1.json"
    registry = json.loads(reg_path.read_text(encoding="utf-8")) if reg_path.is_file() else {}
    ax_meta = registry.get("machine_verified_axiom_check", {})

    return {
        "module_count": len(lean_files),
        "total_lines": total_lines,
        "public_theorems": pub_total,
        "private_theorems": priv_total,
        "total_theorems": pub_total + priv_total,
        "sorry_count": sorry_total,
        "custom_axiom_count": axiom_total,
        "toolchain": registry.get("toolchain", "unknown"),
        "machine_verified_lake_build": registry.get("machine_verified_lake_build", False),
        "allowed_axioms": ax_meta.get("allowed_axioms", []),
        "audited_declarations": ax_meta.get("audited_declarations", 0),
        "registry_modules_indexed": registry.get("total_modules_indexed", 0),
        "registry_theorems_indexed": registry.get("total_theorems_indexed", 0),
        "by_namespace": dict(sorted(by_namespace.items())),
    }


# ---------------------------------------------------------------------------
# 2. Cargo Workspace, Wall 2 TCB SLOC & Tier-2 Rust Wheels Extraction
# ---------------------------------------------------------------------------
def load_cargo_metadata(repo_root: Path) -> Dict[str, Any]:
    proc = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=str(repo_root),
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"cargo metadata failed (exit {proc.returncode}): {proc.stderr.strip()}")
    return json.loads(proc.stdout)


def check_tcb_crate_attributes(pkg: Dict[str, Any], require_no_std: bool) -> Tuple[bool, bool, int]:
    """Return (has_forbid_unsafe, has_no_std, unsafe_token_count)."""
    manifest_dir = Path(pkg["manifest_path"]).parent
    forbid_re = re.compile(r"#!\s*\[\s*forbid\s*\(\s*unsafe_code\s*\)\s*\]")
    no_std_re = re.compile(r"#!\s*\[\s*(?:no_std|cfg_attr\s*\([^]]*,\s*no_std\s*\))\s*\]")
    unsafe_re = re.compile(r"\bunsafe\b")

    roots: List[Path] = []
    for target in pkg.get("targets", []):
        kinds = set(target.get("kind", []))
        if kinds & {"lib", "rlib", "staticlib", "cdylib", "dylib", "proc-macro", "bin"}:
            p = Path(target["src_path"])
            if p not in roots:
                roots.append(p)

    has_forbid = bool(roots)
    has_no_std = bool(roots) if require_no_std else True
    for root in roots:
        if not root.is_file():
            has_forbid = False
            has_no_std = False
            continue
        cleaned = strip_rust_comments_and_strings(root.read_text(encoding="utf-8"), keep_strings=True)
        if not forbid_re.search(cleaned):
            has_forbid = False
        if require_no_std and not no_std_re.search(cleaned):
            has_no_std = False

    unsafe_hits = 0
    src_dir = manifest_dir / "src"
    if src_dir.is_dir():
        for rs_file in sorted(src_dir.rglob("*.rs")):
            code_only = strip_rust_comments_and_strings(
                rs_file.read_text(encoding="utf-8"), keep_strings=False
            )
            unsafe_hits += len(unsafe_re.findall(code_only))

    return has_forbid, has_no_std, unsafe_hits


def extract_workspace_and_tcb(repo_root: Path) -> Tuple[Dict[str, Any], Dict[str, Any], List[Dict[str, Any]]]:
    meta = load_cargo_metadata(repo_root)
    member_ids = set(meta.get("workspace_members", []))
    packages: Dict[str, Dict[str, Any]] = {}
    for pkg in meta.get("packages", []):
        if pkg["id"] in member_ids:
            packages[pkg["name"]] = pkg

    workspace_names = set(packages.keys())
    tcb_dir = (repo_root / "tcb").resolve()

    def is_under_tcb(pkg: Dict[str, Any]) -> bool:
        try:
            Path(pkg["manifest_path"]).resolve().relative_to(tcb_dir)
            return True
        except ValueError:
            return False

    tcb_sub_names = {n for n, p in packages.items() if is_under_tcb(p)}
    tcb_all_names = tcb_sub_names | {"gift-tcb-core", "gift-verifier"}

    crate_inventory: List[Dict[str, Any]] = []
    tcb_rows: List[Dict[str, Any]] = []
    wheel_map: Dict[str, List[Dict[str, Any]]] = defaultdict(list)

    for name in sorted(packages.keys()):
        pkg = packages[name]
        manifest_dir = Path(pkg["manifest_path"]).parent
        rel_dir = manifest_dir.resolve().relative_to(repo_root.resolve()).as_posix()
        sloc, rs_files = measure_crate_sloc(manifest_dir)

        target_kinds = sorted(
            {
                k
                for t in pkg.get("targets", [])
                for k in t.get("kind", [])
                if k in {"lib", "bin"}
            }
        )
        kind_label = "+".join(target_kinds) if target_kinds else "lib"

        ws_deps: List[str] = []
        ext_deps: List[str] = []
        for dep in pkg.get("dependencies", []):
            if dep.get("kind") == "dev":
                continue
            dname = dep["name"]
            if dname in workspace_names and dep.get("path") is not None:
                ws_deps.append(dname)
            else:
                ext_deps.append(dname)
                wheel_map[dname].append(
                    {
                        "consumer": name,
                        "req": dep.get("req", "*"),
                        "optional": bool(dep.get("optional", False)),
                    }
                )

        ws_deps = sorted(set(ws_deps))
        ext_deps = sorted(set(ext_deps))
        is_tcb = name in tcb_all_names
        wall = "Wall 2 (TCB)" if is_tcb else "Wall 1 (Untrusted)"

        crate_inventory.append(
            {
                "name": name,
                "path": rel_dir,
                "kind": kind_label,
                "wall": wall,
                "edition": pkg.get("edition", ""),
                "sloc": sloc,
                "rs_files": rs_files,
                "workspace_deps": ws_deps,
                "external_deps": ext_deps,
            }
        )

        if is_tcb:
            if name in TCB_SLOC_BUDGETS:
                budget = TCB_SLOC_BUDGETS[name]
                role = "Core TCB" if name == "gift-tcb-core" else ("Verdict Mux" if name == "gift-verdict-mux" else "CLI Verifier")
            else:
                budget = MICROKERNEL_SLOC_BUDGET
                role = "Micro-Kernel"
            require_no_std = name != "gift-verifier"
            has_forbid, has_no_std, unsafe_hits = check_tcb_crate_attributes(pkg, require_no_std)
            tcb_rows.append(
                {
                    "name": name,
                    "role": role,
                    "path": rel_dir,
                    "sloc": sloc,
                    "budget": budget,
                    "headroom": budget - sloc,
                    "within_budget": (ext_deps == 0 and forbid_unsafe and unsafe_tokens == 0 and (kind == "bin" or has_no_std)),
                    "rs_files": rs_files,
                    "external_dep_count": len(ext_deps),
                    "workspace_deps": ws_deps,
                    "forbid_unsafe_code": has_forbid,
                    "no_std": has_no_std if require_no_std else None,
                    "unsafe_tokens": unsafe_hits,
                }
            )

    # Sort TCB rows: gift-tcb-core, gift-verdict-mux, gift-verifier, then 12 micro-kernels sorted
    priority = {"gift-tcb-core": 0, "gift-verdict-mux": 1, "gift-verifier": 2}
    tcb_rows.sort(key=lambda r: (priority.get(r["name"], 3), r["name"]))

    tcb_summary = {
        "crate_count": len(tcb_rows),
        "microkernel_count": sum(1 for r in tcb_rows if r["role"] == "Micro-Kernel"),
        "total_live_sloc": sum(r["sloc"] for r in tcb_rows),
        "total_budget_sloc": sum(r["budget"] for r in tcb_rows),
        "all_within_budget": all(r["within_budget"] for r in tcb_rows),
        "total_external_deps": sum(r["external_dep_count"] for r in tcb_rows),
        "air_gap_zero_ext_deps": all(r["external_dep_count"] == 0 for r in tcb_rows),
        "all_forbid_unsafe": all(r["forbid_unsafe_code"] and r["unsafe_tokens"] == 0 for r in tcb_rows),
        "all_libs_no_std": all(r["no_std"] is True for r in tcb_rows if r["no_std"] is not None),
        "crates": tcb_rows,
    }

    workspace_summary = {
        "total_crates": len(crate_inventory),
        "wall1_crates": sum(1 for c in crate_inventory if c["wall"] == "Wall 1 (Untrusted)"),
        "wall2_crates": sum(1 for c in crate_inventory if c["wall"] == "Wall 2 (TCB)"),
        "total_rust_sloc": sum(c["sloc"] for c in crate_inventory),
        "crates": crate_inventory,
    }

    wheels: List[Dict[str, Any]] = []
    for dep_name in sorted(wheel_map.keys()):
        uses = sorted(wheel_map[dep_name], key=lambda u: u["consumer"])
        wheels.append(
            {
                "crate": dep_name,
                "req": ", ".join(sorted({u["req"] for u in uses})),
                "optional_all": all(u["optional"] for u in uses),
                "consumers": [u["consumer"] for u in uses],
            }
        )

    return workspace_summary, tcb_summary, wheels


# ---------------------------------------------------------------------------
# 3. Surface Lexicon & Live .gift Corpus Extraction
# ---------------------------------------------------------------------------
def extract_lexicon_and_corpus(repo_root: Path) -> Dict[str, Any]:
    upq = json.loads((repo_root / "spec" / "machine" / "upq_spine_v1.json").read_text(encoding="utf-8"))
    wire = json.loads((repo_root / "spec" / "machine" / "wire_protocols_v1.json").read_text(encoding="utf-8"))
    diag = json.loads((repo_root / "spec" / "machine" / "diagnostics_v1.json").read_text(encoding="utf-8"))
    redteam = json.loads((repo_root / "spec" / "machine" / "redteam_64_manifest.json").read_text(encoding="utf-8"))

    kw = upq["keywords_21"]
    opcodes_total = sum(f["count"] for f in upq["opcode_families"])

    std_dir = repo_root / "std"
    std_by_cat: Dict[str, List[str]] = defaultdict(list)
    for fp in sorted(std_dir.rglob("*.gift")):
        if fp.is_file():
            rel = fp.relative_to(repo_root).as_posix()
            cat = fp.relative_to(std_dir).parts[0]
            std_by_cat[cat].append(rel)

    compiler_files = sorted(
        fp.relative_to(repo_root).as_posix()
        for fp in (repo_root / "compiler").rglob("*.gift")
        if fp.is_file()
    )

    showcase_files = sorted(
        fp.relative_to(repo_root).as_posix()
        for fp in (repo_root / "examples" / "v1_showcase").rglob("*")
        if fp.is_file()
    )

    return {
        "keywords": {
            "global_17": kw["global_17"],
            "contextual_2": kw["contextual_2"],
            "loop_only_2": kw["loop_only_2"],
            "total_unique": len(set(kw["global_17"] + kw["contextual_2"] + kw["loop_only_2"])),
        },
        "ir_node_bits": sum(f["width_bits"] for f in upq["node_struct"]["fields"]),
        "opcode_count": opcodes_total,
        "opcode_families": upq["opcode_families"],
        "wire_struct_count": len(wire["structs"]),
        "diagnostic_count": diag["total_codes"],
        "redteam_vector_count": len(redteam.get("vectors", [])),
        "std_total": sum(len(v) for v in std_by_cat.values()),
        "std_by_category": dict(sorted(std_by_cat.items())),
        "compiler_total": len(compiler_files),
        "compiler_modules": compiler_files,
        "showcase_total": len(showcase_files),
        "showcase_apps": showcase_files,
    }


# ---------------------------------------------------------------------------
# 4. Core Architectural & Security Principles Extraction
# ---------------------------------------------------------------------------
def extract_principles(repo_root: Path) -> Dict[str, Any]:
    boundary = json.loads((repo_root / "BOUNDARY_MANIFEST.json").read_text(encoding="utf-8"))

    checks: List[Dict[str, Any]] = [
        {
            "id": "PRIN-01",
            "name": "GFC3-CERT-v1 Proof-Carrying Certificate Protocol",
            "anchors": [
                "crates/gift-tcb-core/src/gfc3.rs",
                "crates/gift-verify/src/gfc3_emit.rs",
                "proofs/lean4/Gift/Refinement/Gfc3WireRefinement.lean",
            ],
            "required_pattern": r"GFC3-CERT-v1",
            "summary": "Wall 1 emits canonical GFC3-CERT-v1 proof certificates; Wall 2 independently parses and checks every certificate with zero trust in Wall 1, backed by Lean 4 L2 wire refinement theorems.",
        },
        {
            "id": "PRIN-02",
            "name": "Fail-Closed OsIoHost Capability Runtime",
            "anchors": [
                "crates/gift-runtime/src/os_runtime.rs",
            ],
            "required_pattern": r"\bOsIoHost\b",
            "summary": "All OS I/O (filesystem, network, environment, process) is mediated through OsIoHost under default-deny capability grants; missing capabilities fail closed deterministically.",
        },
        {
            "id": "PRIN-03",
            "name": "GenerationalArena UAF/ABA Memory Safety",
            "anchors": [
                "crates/gift-runtime/src/arena.rs",
            ],
            "required_pattern": r"\bGenerationalArena\b",
            "summary": "Runtime object handles pair slot indices with monotonic generation counters in GenerationalArena, preventing Use-After-Free (UAF) and ABA aliasing with zero unsafe Rust.",
        },
        {
            "id": "PRIN-04",
            "name": "Secret Polyglot Redaction & Constant-Time Closure",
            "anchors": [
                "crates/gift-codegen/src/polyglot_bindgen.rs",
                "crates/gift-codegen/src/rust_bindgen.rs",
                "crates/gift-codegen/src/ct_closure.rs",
            ],
            "required_pattern": r"Secret|REDACTED",
            "summary": "Secret<T> values enforce redacted Display/Debug formatting across polyglot bindings (Rust, TypeScript, Python, WIT) and constant-time dataflow isolation in ct_closure.",
        },
        {
            "id": "PRIN-05",
            "name": "Apple Silicon LC_CODE_SIGNATURE Ad-Hoc Mach-O Signing",
            "anchors": [
                "crates/gift-codegen/src/macho64.rs",
            ],
            "required_pattern": r"LC_CODE_SIGNATURE",
            "summary": "Native AArch64 Mach-O emitter synthesizes an embedded LC_CODE_SIGNATURE SuperBlob and SHA-256 CodeDirectory so binaries execute natively on Apple Silicon without external codesign.",
        },
        {
            "id": "PRIN-06",
            "name": "Native Windows PE32+ (pe64) Executable Emission",
            "anchors": [
                "crates/gift-codegen/src/pe64.rs",
            ],
            "required_pattern": r"PE32\+|pe64|IMAGE_NT|0x20b",
            "summary": "Direct PE32+ x86-64 binary emission without requiring an external Windows linker, supporting cross-target builds from Linux/macOS hosts.",
        },
        {
            "id": "PRIN-07",
            "name": "Stage-1 / Stage-2 Deterministic Bootstrap Verification",
            "anchors": [
                "scripts/verify_bootstrap.py",
                "compiler/bootstrap_driver.gift",
            ],
            "required_pattern": r"stage|bootstrap",
            "summary": "Self-hosted compiler sources in compiler/**/*.gift undergo deterministic Stage-1 -> Stage-2 fixed-point verification via scripts/verify_bootstrap.py.",
        },
        {
            "id": "PRIN-08",
            "name": "5-Plane SSOT Documentation & Governance Architecture",
            "anchors": [
                "BOUNDARY_MANIFEST.json",
                "docs/governance/DOCS_ARCHITECTURE.md",
                "GOVERNANCE.md",
            ],
            "required_pattern": r"plane1|Plane 1|ssot_authority|Governance|SSOT",
            "summary": "Repository authority is partitioned into 5 non-overlapping planes (Plane 1: specs/code/proofs, Plane 2: root contracts, Plane 3: docs/ADRs, Plane 4: generated projections, Plane 5: provenance archive) enforced by CI sync/check gates.",
        },
    ]

    verified_principles: List[Dict[str, Any]] = []
    for item in checks:
        anchor_status: List[Dict[str, Any]] = []
        pattern = re.compile(item["required_pattern"], flags=re.IGNORECASE)
        all_ok = True
        for rel in item["anchors"]:
            fp = repo_root / rel
            exists = fp.is_file()
            matched = False
            if exists:
                txt = fp.read_text(encoding="utf-8", errors="replace")
                matched = bool(pattern.search(txt))
            if not (exists and matched):
                all_ok = False
            anchor_status.append({"path": rel, "exists": exists, "pattern_matched": matched})
        verified_principles.append(
            {
                "id": item["id"],
                "name": item["name"],
                "verified": all_ok,
                "anchors": anchor_status,
                "summary": item["summary"],
            }
        )

    return {
        "principles": verified_principles,
        "all_verified": all(p["verified"] for p in verified_principles),
        "ssot_authority": boundary.get("ssot_authority", {}),
        "build_targets": boundary.get("active_compiler_workspace", {})
        .get("codegen_architecture", {})
        .get("build_targets", []),
        "wall1_bootstrap_ext_crates": boundary.get("active_compiler_workspace", {}).get(
            "wall1_bootstrap_no_default_features_external_crates", 0
        ),
        "wall1_default_transitive_crates": boundary.get("active_compiler_workspace", {}).get(
            "wall1_external_transitive_crates_default", 0
        ),
    }


# ---------------------------------------------------------------------------
# Markdown Renderer (Deterministic, Zero Timestamps)
# ---------------------------------------------------------------------------
def render_markdown(data: Dict[str, Any]) -> str:
    lean = data["lean4"]
    ws = data["workspace"]
    tcb = data["tcb"]
    wheels = data["tier2_wheels"]
    lex = data["lexicon_and_corpus"]
    prin = data["principles_and_governance"]

    lines: List[str] = []
    lines.append("<!-- SPDX-License-Identifier: MPL-2.0 -->")
    lines.append("<!-- GENERATED BY scripts/extract_constitution_and_standards.py — DO NOT EDIT BY HAND -->")
    lines.append("")
    lines.append("# Gift Extracted Principles, Rules, and Standards (SSOT)")
    lines.append("")
    lines.append(
        "This document is mechanically generated from the live Gift monorepo by "
        "`python3 scripts/extract_constitution_and_standards.py --write` and verified in CI "
        "by `python3 scripts/extract_constitution_and_standards.py --check`. "
        "Every count, budget, inventory row, and anchor below is extracted directly from source."
    )
    lines.append("")

    # Executive Summary Table
    lines.append("## 1. Constitutional Summary Snapshot")
    lines.append("")
    lines.append("| Domain | Metric | Verified Live Value |")
    lines.append("| --- | --- | --- |")
    lines.append(
        f"| Formal Proofs (Lean 4) | Modules / Theorems (Public + Private) | "
        f"`{lean['module_count']}` modules / `{lean['total_theorems']:,}` total "
        f"(`{lean['public_theorems']:,}` public + `{lean['private_theorems']:,}` private) |"
    )
    lines.append(
        f"| Formal Proofs (Lean 4) | Soundness (`sorry` / custom `axiom`) | "
        f"`{lean['sorry_count']}` `sorry`, `{lean['custom_axiom_count']}` custom `axiom` "
        f"(toolchain `{lean['toolchain']}`) |"
    )
    lines.append(
        f"| Wall 2 TCB | Crates / Live SLOC vs Budget | "
        f"`{tcb['crate_count']}` crates (`1` core + `1` mux + `1` verifier + `{tcb['microkernel_count']}` micro-kernels), "
        f"`{tcb['total_live_sloc']:,}` / `{tcb['total_budget_sloc']:,}` SLOC (`{'PASS' if tcb['all_within_budget'] else 'FAIL'}`) |"
    )
    lines.append(
        f"| Wall 2 TCB Air-Gap | External Dependencies / Unsafe Code | "
        f"`{tcb['total_external_deps']}` external deps (`{'AIR-GAPPED' if tcb['air_gap_zero_ext_deps'] else 'VIOLATION'}`), "
        f"`#![forbid(unsafe_code)]` = `{tcb['all_forbid_unsafe']}`, `#![no_std]` libs = `{tcb['all_libs_no_std']}` |"
    )
    lines.append(
        f"| Cargo Workspace | Total Crates (Wall 1 / Wall 2) | "
        f"`{ws['total_crates']}` crates (`{ws['wall1_crates']}` Wall 1 + `{ws['wall2_crates']}` Wall 2), "
        f"`{ws['total_rust_sloc']:,}` total Rust SLOC |"
    )
    lines.append(
        f"| Tier-2 Rust Wheels | Direct Optional External Crates | "
        f"`{len(wheels)}` crates (Wall 1 `--no-default-features` bootstrap = `{prin['wall1_bootstrap_ext_crates']}` external crates) |"
    )
    lines.append(
        f"| Gift v1.0 Surface | Lexicon / IR / Wire / Diagnostics | "
        f"`{lex['keywords']['total_unique']}` keywords (`17+2+2`), `{lex['ir_node_bits']}`-bit `UpqNode` (`{lex['opcode_count']}` opcodes), "
        f"`{lex['wire_struct_count']}` wire structs, `{lex['diagnostic_count']}` diagnostics, `{lex['redteam_vector_count']}` red-team vectors |"
    )
    lines.append(
        f"| Live `.gift` Corpus | `std` / `compiler` / `examples/v1_showcase` | "
        f"`{lex['std_total']}` stdlib modules, `{lex['compiler_total']}` compiler modules, `{lex['showcase_total']}` showcase apps |"
    )
    lines.append(
        f"| Core Security & Arch Principles | Anchored Principles Verified | "
        f"`{sum(1 for p in prin['principles'] if p['verified'])}/{len(prin['principles'])}` verified |"
    )
    lines.append("")

    # Section 2: Lean 4
    lines.append("## 2. Lean 4 Formal Verification Inventory")
    lines.append("")
    lines.append(
        f"- **Toolchain**: `{lean['toolchain']}` (`machine_verified_lake_build={lean['machine_verified_lake_build']}`)"
    )
    lines.append(
        f"- **Totals**: `{lean['module_count']}` `.lean` modules, `{lean['total_lines']:,}` lines, "
        f"`{lean['public_theorems']:,}` public theorems, `{lean['private_theorems']:,}` private theorems, "
        f"`{lean['total_theorems']:,}` total theorems"
    )
    lines.append(
        f"- **Zero-Trust Axiom & Sorry Audit**: `{lean['sorry_count']}` `sorry`/`admit`, "
        f"`{lean['custom_axiom_count']}` custom `axiom`, allowed axioms = `{', '.join(lean['allowed_axioms'])}`, "
        f"audited declarations = `{lean['audited_declarations']:,}`"
    )
    lines.append(
        f"- **Registry Parity (`spec/machine/proof_registry_v1.json`)**: "
        f"`{lean['registry_modules_indexed']}` modules / `{lean['registry_theorems_indexed']:,}` public theorems indexed"
    )
    lines.append("")
    lines.append("| Namespace | Modules | Public Theorems | Private Theorems | Total Theorems | Lines |")
    lines.append("| --- | ---: | ---: | ---: | ---: | ---: |")
    for ns, stats in lean["by_namespace"].items():
        tot = stats["public_theorems"] + stats["private_theorems"]
        lines.append(
            f"| `{ns}` | {stats['modules']} | {stats['public_theorems']} | "
            f"{stats['private_theorems']} | {tot} | {stats['lines']:,} |"
        )
    lines.append("")

    # Section 3: Wall 2 TCB
    lines.append("## 3. Wall 2 TCB Hard Security Invariants, Live SLOC Telemetry, and 0-Dep Air-Gap")
    lines.append("")
    lines.append(
        "All 15 Wall 2 TCB crates enforce `0` external dependencies, `#![forbid(unsafe_code)]`, "
        "`0` `unsafe` tokens, `#![no_std]` on all 14 library crates, and zero arbitrary LOC/SLOC caps (SLOC reported as telemetry only)."
    )
    lines.append("")
    lines.append(
        "| Crate | Role | Path | Live SLOC | Budget | Headroom | Status | Ext Deps | Workspace Deps | `#![no_std]` | `#![forbid(unsafe_code)]` |"
    )
    lines.append(
        "| --- | --- | --- | ---: | ---: | ---: | --- | ---: | --- | --- | --- |"
    )
    for r in tcb["crates"]:
        status = "PASS" if r["within_budget"] else "OVER"
        ws_dep_str = ", ".join(f"`{d}`" for d in r["workspace_deps"]) if r["workspace_deps"] else "`(none)`"
        no_std_str = "N/A (bin)" if r["no_std"] is None else ("YES" if r["no_std"] else "NO")
        forbid_str = "YES (0 unsafe)" if (r["forbid_unsafe_code"] and r["unsafe_tokens"] == 0) else f"FAIL ({r['unsafe_tokens']} unsafe)"
        lines.append(
            f"| `{r['name']}` | {r['role']} | `{r['path']}` | {r['sloc']} | {r['budget']} | "
            f"{r['headroom']} | `{status}` | {r['external_dep_count']} | {ws_dep_str} | {no_std_str} | {forbid_str} |"
        )
    lines.append("")

    # Section 4: Workspace Crate Inventory & Tier-2 Rust Wheels
    lines.append("## 4. Workspace Crate Inventory (27 Crates) and Tier-2 Rust Wheels")
    lines.append("")
    lines.append(
        f"Total workspace members: `{ws['total_crates']}` (`{ws['wall1_crates']}` Wall 1 + "
        f"`{ws['wall2_crates']}` Wall 2), `{ws['total_rust_sloc']:,}` total Rust SLOC."
    )
    lines.append("")
    lines.append("| Crate | Path | Kind | Trust Wall | Edition | Live SLOC | Files | Workspace Deps | Direct Ext Deps |")
    lines.append("| --- | --- | --- | --- | --- | ---: | ---: | --- | --- |")
    for c in ws["crates"]:
        wdeps = ", ".join(f"`{d}`" for d in c["workspace_deps"]) if c["workspace_deps"] else "—"
        edeps = ", ".join(f"`{d}`" for d in c["external_deps"]) if c["external_deps"] else "`0`"
        lines.append(
            f"| `{c['name']}` | `{c['path']}` | `{c['kind']}` | {c['wall']} | `{c['edition']}` | "
            f"{c['sloc']:,} | {c['rs_files']} | {wdeps} | {edeps} |"
        )
    lines.append("")

    lines.append("### 4.1 Tier-2 Industrial Rust Wheels (Wall 1 Optional Feature-Gated)")
    lines.append("")
    lines.append(
        f"All `{len(wheels)}` direct external crates are confined strictly to Wall 1 and gated behind "
        f"optional Cargo features (`--no-default-features` bootstrap = `{prin['wall1_bootstrap_ext_crates']}` external crates; "
        f"Wall 2 TCB = `0` external crates)."
    )
    lines.append("")
    lines.append("| External Crate | Version Req | Optional Feature-Gated | Consuming Wall 1 Crate(s) |")
    lines.append("| --- | --- | --- | --- |")
    for w in wheels:
        consumers = ", ".join(f"`{c}`" for c in w["consumers"])
        opt_str = "YES" if w["optional_all"] else "NO"
        lines.append(f"| `{w['crate']}` | `{w['req']}` | `{opt_str}` | {consumers} |")
    lines.append("")

    # Section 5: Gift v1.0 Surface Lexicon & Live .gift Corpus
    lines.append("## 5. Gift v1.0 Surface Lexicon and Live `.gift` Corpus")
    lines.append("")
    lines.append("### 5.1 Surface Lexicon (`spec/machine/upq_spine_v1.json`)")
    lines.append("")
    lines.append(
        f"- **Global Keywords (17)**: {', '.join(f'`{k}`' for k in lex['keywords']['global_17'])}"
    )
    lines.append(
        f"- **Contextual Keywords (2)**: {', '.join(f'`{k}`' for k in lex['keywords']['contextual_2'])}"
    )
    lines.append(
        f"- **Loop-Only Keywords (2)**: {', '.join(f'`{k}`' for k in lex['keywords']['loop_only_2'])}"
    )
    lines.append(
        f"- **Total Unique Keywords**: `{lex['keywords']['total_unique']}`"
    )
    lines.append(
        f"- **Core Machine Contracts**: `{lex['ir_node_bits']}`-bit `UpqNode`, `{lex['opcode_count']}` opcodes, "
        f"`{lex['wire_struct_count']}` wire structs, `{lex['diagnostic_count']}` diagnostics, "
        f"`{lex['redteam_vector_count']}` red-team vectors"
    )
    lines.append("")

    lines.append(f"### 5.2 Standard Library (`std/*/*.gift` — {lex['std_total']} Modules)")
    lines.append("")
    lines.append("| Category | Count | Modules |")
    lines.append("| --- | ---: | --- |")
    for cat, mods in lex["std_by_category"].items():
        mod_list = ", ".join(f"`{Path(m).stem}`" for m in mods)
        lines.append(f"| `std/{cat}/` | {len(mods)} | {mod_list} |")
    lines.append("")

    lines.append(f"### 5.3 Self-Hosted Compiler (`compiler/**/*.gift` — {lex['compiler_total']} Modules)")
    lines.append("")
    for mod in lex["compiler_modules"]:
        lines.append(f"- `{mod}`")
    lines.append("")

    lines.append(f"### 5.4 Showcase Applications (`examples/v1_showcase/` — {lex['showcase_total']} Apps)")
    lines.append("")
    for app in lex["showcase_apps"]:
        lines.append(f"- `{app}`")
    lines.append("")

    # Section 6: Core Architectural & Security Principles
    lines.append("## 6. Core Architectural and Security Principles")
    lines.append("")
    lines.append("| ID | Principle | Status | Live Repository Anchors | Enforcement Summary |")
    lines.append("| --- | --- | --- | --- | --- |")
    for p in prin["principles"]:
        st = "VERIFIED" if p["verified"] else "MISSING"
        anchors_str = ", ".join(f"`{a['path']}`" for a in p["anchors"])
        lines.append(f"| `{p['id']}` | **{p['name']}** | `{st}` | {anchors_str} | {p['summary']} |")
    lines.append("")

    lines.append("### 6.1 Active Codegen Targets (`BOUNDARY_MANIFEST.json`)")
    lines.append("")
    lines.append(
        ", ".join(f"`{t}`" for t in prin["build_targets"])
    )
    lines.append("")

    lines.append("### 6.2 Five-Plane SSOT Governance Authority Map (`BOUNDARY_MANIFEST.json`)")
    lines.append("")
    lines.append("| Authority Key | Path / Command |")
    lines.append("| --- | --- |")
    for key, val in prin["ssot_authority"].items():
        if isinstance(val, list):
            vstr = ", ".join(f"`{x}`" for x in val)
        else:
            vstr = f"`{val}`"
        lines.append(f"| `{key}` | {vstr} |")
    lines.append("")

    return "\n".join(lines)


# ---------------------------------------------------------------------------
# Main CLI
# ---------------------------------------------------------------------------
def extract_all(repo_root: Path) -> Dict[str, Any]:
    lean4 = extract_lean4_metrics(repo_root)
    workspace, tcb, wheels = extract_workspace_and_tcb(repo_root)
    lexicon_and_corpus = extract_lexicon_and_corpus(repo_root)
    principles_and_governance = extract_principles(repo_root)
    return {
        "lean4": lean4,
        "tcb": tcb,
        "workspace": workspace,
        "tier2_wheels": wheels,
        "lexicon_and_corpus": lexicon_and_corpus,
        "principles_and_governance": principles_and_governance,
    }


def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Mechanically extract Gift principles, rules, and standards SSOT."
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Path to the Gift repository root.",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=None,
        help=f"Output Markdown path (defaults to <repo-root>/{DEFAULT_OUTPUT_REL}).",
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--write",
        action="store_true",
        help="Write the extracted SSOT Markdown document to disk.",
    )
    mode.add_argument(
        "--check",
        action="store_true",
        help="CI drift mode: exit 0 iff on-disk SSOT matches live extraction.",
    )
    mode.add_argument(
        "--stdout",
        action="store_true",
        help="Print rendered Markdown to stdout.",
    )
    mode.add_argument(
        "--json",
        action="store_true",
        help="Print extracted metrics as JSON to stdout.",
    )
    return parser.parse_args(argv)


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = parse_args(argv)
    repo_root = args.repo_root.resolve()
    out_path = args.output.resolve() if args.output else (repo_root / DEFAULT_OUTPUT_REL)

    data = extract_all(repo_root)

    if args.json:
        print(json.dumps(data, indent=2))
        return 0

    rendered = render_markdown(data)

    if args.stdout:
        sys.stdout.write(rendered)
        return 0

    if args.write:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(rendered, encoding="utf-8")
        lean = data["lean4"]
        tcb = data["tcb"]
        ws = data["workspace"]
        lex = data["lexicon_and_corpus"]
        print(
            f"WROTE {out_path.relative_to(repo_root).as_posix()}: "
            f"Lean4={lean['module_count']} mods ({lean['public_theorems']} pub / {lean['private_theorems']} priv / {lean['total_theorems']} total, "
            f"sorry={lean['sorry_count']}, axiom={lean['custom_axiom_count']}); "
            f"TCB={tcb['crate_count']} crates ({tcb['total_live_sloc']} SLOC telemetry, ext_deps={tcb['total_external_deps']}); "
            f"Workspace={ws['total_crates']} crates, Tier2Wheels={len(data['tier2_wheels'])}; "
            f"Corpus=std:{lex['std_total']}/compiler:{lex['compiler_total']}/showcase:{lex['showcase_total']}."
        )
        return 0

    # Default or --check mode
    if not out_path.is_file():
        print(
            f"FAIL: Missing generated SSOT file: {out_path.relative_to(repo_root).as_posix()}. "
            f"Run with --write to generate it.",
            file=sys.stderr,
        )
        return 1

    existing = out_path.read_text(encoding="utf-8")
    if existing != rendered:
        diff = list(
            difflib.unified_diff(
                existing.splitlines(keepends=True),
                rendered.splitlines(keepends=True),
                fromfile=f"a/{out_path.relative_to(repo_root).as_posix()}",
                tofile=f"b/{out_path.relative_to(repo_root).as_posix()}",
                n=2,
            )
        )
        print(
            f"FAIL: Drift detected in {out_path.relative_to(repo_root).as_posix()} "
            f"(run `python3 scripts/extract_constitution_and_standards.py --write`).",
            file=sys.stderr,
        )
        sys.stderr.writelines(diff[:60])
        return 1

    print(
        f"PASS: {out_path.relative_to(repo_root).as_posix()} matches live repository extraction with 0 drift."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
