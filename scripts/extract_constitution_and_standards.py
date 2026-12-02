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
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple

from check_star11_dag import check_attributes_and_unsafe, is_under_dir, run_cargo_metadata
from check_tcb_sloc import measure_crate_sloc


DEFAULT_OUTPUT_REL = "docs/governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md"

# ---------------------------------------------------------------------------
# Lean source inventory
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
def extract_workspace_and_tcb(repo_root: Path) -> Tuple[Dict[str, Any], Dict[str, Any], List[Dict[str, Any]]]:
    meta = run_cargo_metadata(repo_root)
    member_ids = set(meta.get("workspace_members", []))
    packages: Dict[str, Dict[str, Any]] = {}
    for pkg in meta.get("packages", []):
        if pkg["id"] in member_ids:
            packages[pkg["name"]] = pkg

    workspace_names = set(packages.keys())
    tcb_dir = (repo_root / "tcb").resolve()

    tcb_sub_names = {
        name for name, pkg in packages.items() if is_under_dir(Path(pkg["manifest_path"]), tcb_dir)
    }
    tcb_all_names = tcb_sub_names | {"gift-tcb-core", "gift-verifier"}
    role_by_crate = {
        "gift-tcb-core": "Core TCB",
        "gift-verdict-mux": "Verdict Mux",
        "gift-verifier": "CLI Verifier",
    }

    crate_inventory: List[Dict[str, Any]] = []
    tcb_rows: List[Dict[str, Any]] = []
    wheel_map: Dict[str, List[Dict[str, Any]]] = defaultdict(list)

    for name in sorted(packages.keys()):
        pkg = packages[name]
        manifest_dir = Path(pkg["manifest_path"]).parent
        rel_dir = manifest_dir.resolve().relative_to(repo_root.resolve()).as_posix()
        sloc, test_sloc, sources = measure_crate_sloc(manifest_dir)
        rs_files = len(sources)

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
            require_no_std = name != "gift-verifier"
            violations: List[str] = []
            check_attributes_and_unsafe(pkg, require_no_std, violations)
            external_dependencies = {
                dep["name"]
                for dep in pkg["dependencies"]
                if dep["name"] not in workspace_names or dep.get("path") is None
            }
            tcb_rows.append(
                {
                    "name": name,
                    "role": role_by_crate.get(name, "Micro-Kernel"),
                    "path": rel_dir,
                    "sloc": sloc,
                    "inline_test_sloc": test_sloc,
                    "rs_files": rs_files,
                    "external_dep_count": len(external_dependencies),
                    "workspace_deps": ws_deps,
                    "source_invariants_pass": not violations and test_sloc == 0,
                }
            )

    # Sort TCB rows: gift-tcb-core, gift-verdict-mux, gift-verifier, then 12 micro-kernels sorted
    priority = {"gift-tcb-core": 0, "gift-verdict-mux": 1, "gift-verifier": 2}
    tcb_rows.sort(key=lambda r: (priority.get(r["name"], 3), r["name"]))

    tcb_summary = {
        "crate_count": len(tcb_rows),
        "microkernel_count": sum(1 for r in tcb_rows if r["role"] == "Micro-Kernel"),
        "total_live_sloc": sum(r["sloc"] for r in tcb_rows),
        "total_external_deps": sum(r["external_dep_count"] for r in tcb_rows),
        "air_gap_zero_ext_deps": all(r["external_dep_count"] == 0 for r in tcb_rows),
        "all_source_invariants_pass": all(r["source_invariants_pass"] for r in tcb_rows),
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
        for fp in (repo_root / "examples" / "v1_showcase").rglob("*.gift")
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
            "name": "Permanent Rust Compiler and Stage-0 Verification",
            "anchors": [
                "docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md",
                "scripts/verify_bootstrap.py",
            ],
            "required_pattern": r"non.goal|stage[ -]?0",
            "summary": "ADR-078 keeps the compiler in Rust. The Stage-0 fixture checks determinism and four-target execution parity.",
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
def render_markdown(prin: Dict[str, Any]) -> str:
    lines: List[str] = [
        "> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md)",
        "",
        "<!-- SPDX-License-Identifier: MPL-2.0 -->",
        "<!-- GENERATED BY scripts/extract_constitution_and_standards.py — DO NOT EDIT BY HAND -->",
        "",
        "# Gift Extracted Principles, Rules, and Standards (SSOT)",
        "",
        "Regenerate this page with `python -B scripts/extract_constitution_and_standards.py --write`. "
        "The `--json` mode exports the current source inventory.",
        "",
        "## 1. Constitutional Summary Snapshot",
        "",
        "Use the [governance contract](../../GOVERNANCE.md) and the "
        "[documentation authority map](DOCS_ARCHITECTURE.md) for current policy.",
        "",
        "## 2. Lean 4 Formal Verification Inventory",
        "",
        "The [theorem index](../../proofs/THEOREM_INDEX.md) projects the proof source inventory and "
        "pinned axiom-audit baseline. The [Lean build and audit](../../proofs/lean4/README.md) describe "
        "live verification.",
        "",
        "## 3. Wall 2 TCB Hard Security Invariants, Live SLOC Telemetry, and 0-Dep Air-Gap",
        "",
        "Run `just dag` and `just sloc` to check the [Wall 2 trust boundary](../../TRUST_BOUNDARY.md). "
        "The [system snapshot](../generated/SYSTEM_SNAPSHOT.md) reports SLOC as telemetry.",
        "",
        "## 4. Workspace Crate Inventory and Tier-2 Rust Wheels",
        "",
        "The [system snapshot](../generated/SYSTEM_SNAPSHOT.md) lists the workspace crates, trust walls, "
        "direct dependencies, and feature gates. The extracted JSON inventory includes dependency "
        "version requirements from Cargo metadata.",
        "",
        "## 5. Gift v1.0 Surface Lexicon and Live Corpus",
        "",
        "See the [Clean Spec](../../spec/README.md) for the language surface and wire contracts, the "
        "[standard library catalog](../reference/STDLIB_CATALOG.md) for shipped modules, and the "
        "[compiler conformance corpus](../../compiler/README.md) for Stage-0 fixtures.",
        "",
    ]

    # Section 6: Core Architectural & Security Principles
    lines.append("## 6. Core Architectural and Security Principles")
    lines.append("")
    lines.append(
        "Anchor checks confirm that the referenced sources contain the expected markers. "
        "Run the owning build or test for execution evidence."
    )
    lines.append("")
    lines.append("| ID | Principle | Anchor Status | Repository Anchors | Scope |")
    lines.append("| --- | --- | --- | --- | --- |")
    for p in prin["principles"]:
        st = "PRESENT" if p["verified"] else "MISSING"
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

    if args.json:
        print(json.dumps(extract_all(repo_root), indent=2))
        return 0

    principles = extract_principles(repo_root)
    if not principles["all_verified"]:
        for principle in principles["principles"]:
            for anchor in principle["anchors"]:
                if not anchor["pattern_matched"]:
                    print(f"FAIL: {principle['id']} anchor missing: {anchor['path']}", file=sys.stderr)
        return 1
    rendered = render_markdown(principles)

    if args.stdout:
        sys.stdout.write(rendered)
        return 0

    if args.write:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(rendered, encoding="utf-8", newline="\n")
        print(f"WROTE {out_path.relative_to(repo_root).as_posix()}")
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
