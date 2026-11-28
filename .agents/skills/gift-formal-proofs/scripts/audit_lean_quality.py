#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Static Lean 4.36.0 proof quality & 7-domain DAG auditor for Gift.

Scans all .lean files under proofs/lean4/ for:
  1. Forbidden kernel/escape constructs: sorry, sorryAx, admit, native_decide,
     axiom (including attributed), partial (including attributed), opaque, unsafe,
     @[extern], @[implemented_by]
  2. #print axioms pollution in library modules (excluding Audit/ harnesses such as
     Audit/AxiomCheck.lean and Audit/GoldenVectors.lean)
  3. Theorem/lemma counts aligned 1:1 with scripts/gen_ssot_projections.py (1,434
     substantive theorems after -35.6% streamlining across 68 leaf modules under
     proofs/lean4/Gift/<Domain>/*.lean, 0 sorry) and trivial (<= 3 lines) ratio
  4. Cross-module import graph & 7-domain DAG acyclicity check
     (Core, Frontend, Semantics, Distributed, Security, Wall2, Integration)

Outputs structured JSON and exits non-zero if any forbidden construct,
library #print axioms leak, or import/domain cycle is detected.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys
from collections import defaultdict
from typing import Any

DOMAINS = ("Core", "Frontend", "Semantics", "Distributed", "Security", "Wall2", "Integration")

RE_IMPORT = re.compile(r"^\s*import\s+([A-Za-z0-9_.]+)")
RE_PRINT_AXIOMS = re.compile(r"^\s*#print\s+axioms\b")
RE_LEAN_CHAR_LIT = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u[0-9a-fA-F]{4}|[^\n])|[^'\\\n])'")

# Aligned 1:1 with scripts/gen_ssot_projections.py RE_LEAN_DECL
RE_THEOREM_START = re.compile(
    r"^\s*(?:@\[[^\]]*\]\s*)*"
    r"(?:(?:private|protected|noncomputable|unsafe|partial|scoped|local)\s+)*"
    r"(?:theorem|lemma)\s+([A-Za-z0-9_'.]+)"
)
RE_TOP_DECL_START = re.compile(
    r"^\s*(?:@\[[^\]]*\]\s*)*"
    r"(?:(?:private|protected|noncomputable|scoped|local|unsafe|partial)\s+)*"
    r"(?:abbrev|def|theorem|lemma|structure|inductive|class|instance|axiom|opaque|section|namespace|end|#)\b"
)

_DECL_PREFIX = (
    r"^\s*(?:@\[[^\]]*\]\s*)*"
    r"(?:(?:private|protected|noncomputable|scoped|local)\s+)*"
)

FORBIDDEN_PATTERNS: list[tuple[str, re.Pattern[str]]] = [
    ("sorry", re.compile(r"\bsorry\b")),
    ("sorryAx", re.compile(r"\bsorryAx\b")),
    ("admit", re.compile(r"\badmit\b")),
    ("native_decide", re.compile(r"\bnative_decide\b")),
    ("axiom", re.compile(_DECL_PREFIX + r"(?:unsafe\s+)?axiom\b")),
    ("partial", re.compile(_DECL_PREFIX + r"(?:unsafe\s+)?partial\s+(?:def|theorem|lemma|instance)\b")),
    ("opaque", re.compile(_DECL_PREFIX + r"(?:unsafe\s+)?opaque\b")),
    ("unsafe", re.compile(_DECL_PREFIX + r"unsafe\s+(?:def|inductive|structure|axiom|opaque)\b")),
    ("@[extern]", re.compile(r"@\[[^\]]*\bextern\b[^\]]*\]")),
    ("@[implemented_by]", re.compile(r"@\[[^\]]*\bimplemented_by\b[^\]]*\]")),
]


def find_repo_root(start: pathlib.Path) -> pathlib.Path:
    cur = start.resolve()
    for cand in [cur, *cur.parents]:
        if (cand / "proofs/lean4").is_dir():
            return cand
    script_based = pathlib.Path(__file__).resolve().parents[4]
    if (script_based / "proofs/lean4").is_dir():
        return script_based
    raise FileNotFoundError("Could not locate Gift repository root containing proofs/lean4/")


def strip_lean_comments_and_strings(text: str) -> list[tuple[int, str]]:
    """Strip /- ... -/ block comments (nested), -- line comments, char literals, and string literals,
    returning (1-based lineno, cleaned_line) preserving line numbers."""
    out: list[str] = []
    i = 0
    n = len(text)
    block_depth = 0
    in_str = False
    while i < n:
        ch = text[i]
        if block_depth > 0:
            if ch == "/" and i + 1 < n and text[i + 1] == "-":
                block_depth += 1
                out.append("  ")
                i += 2
            elif ch == "-" and i + 1 < n and text[i + 1] == "/":
                block_depth -= 1
                out.append("  ")
                i += 2
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                out.append(" ")
                i += 1
        elif in_str:
            if ch == "\\" and i + 1 < n:
                out.append("  ")
                i += 2
            elif ch == '"':
                in_str = False
                out.append(" ")
                i += 1
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                out.append(" ")
                i += 1
        else:
            if ch == "/" and i + 1 < n and text[i + 1] == "-":
                block_depth = 1
                out.append("  ")
                i += 2
            elif ch == "-" and i + 1 < n and text[i + 1] == "-":
                while i < n and text[i] != "\n":
                    out.append(" ")
                    i += 1
            elif ch == "'" and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] in ("_", "'"))):
                m_char = RE_LEAN_CHAR_LIT.match(text, i)
                if m_char:
                    out.append(" " * (m_char.end() - i))
                    i = m_char.end()
                else:
                    out.append(ch)
                    i += 1
            elif ch == '"':
                in_str = True
                out.append(" ")
                i += 1
            else:
                out.append(ch)
                i += 1
    cleaned_text = "".join(out)
    return list(enumerate(cleaned_text.splitlines(), start=1))


def path_to_module(lean_file: pathlib.Path, lean_root: pathlib.Path) -> str:
    rel = lean_file.relative_to(lean_root).with_suffix("")
    return ".".join(rel.parts)


def module_domain(mod_name: str) -> str | None:
    parts = mod_name.split(".")
    if len(parts) >= 2 and parts[0] == "Gift" and parts[1] in DOMAINS:
        return parts[1]
    return None


def find_cycles(graph: dict[str, set[str]]) -> list[list[str]]:
    visited: set[str] = set()
    on_stack: set[str] = set()
    stack: list[str] = []
    cycles: list[list[str]] = []

    def dfs(node: str) -> None:
        visited.add(node)
        on_stack.add(node)
        stack.append(node)
        for nxt in sorted(graph.get(node, set())):
            if nxt not in visited:
                dfs(nxt)
            elif nxt in on_stack:
                idx = stack.index(nxt)
                cycles.append(stack[idx:] + [nxt])
        stack.pop()
        on_stack.remove(node)

    for node in sorted(graph.keys()):
        if node not in visited:
            dfs(node)
    return cycles


def count_theorems_and_trivial(cleaned_lines: list[tuple[int, str]]) -> tuple[int, int]:
    total = 0
    trivial = 0
    n = len(cleaned_lines)
    i = 0
    while i < n:
        _, line = cleaned_lines[i]
        if RE_THEOREM_START.match(line):
            total += 1
            non_empty_span = 1
            j = i + 1
            while j < n:
                _, nxt = cleaned_lines[j]
                if RE_THEOREM_START.match(nxt) or (
                    RE_TOP_DECL_START.match(nxt) and not nxt.startswith("  ") and not nxt.startswith("\t")
                ):
                    break
                if nxt.strip():
                    non_empty_span += 1
                j += 1
            if non_empty_span <= 3:
                trivial += 1
            i = j
        else:
            i += 1
    return total, trivial


def audit_lean(repo_root: pathlib.Path) -> dict[str, Any]:
    lean_root = repo_root / "proofs/lean4"
    lean_files = sorted(lean_root.rglob("*.lean"))

    forbidden_hits: dict[str, list[dict[str, Any]]] = {name: [] for name, _ in FORBIDDEN_PATTERNS}
    library_print_axioms_hits: list[dict[str, Any]] = []
    audit_harness_print_axioms_count = 0

    module_graph: dict[str, set[str]] = defaultdict(set)
    domain_graph: dict[str, set[str]] = {d: set() for d in DOMAINS}
    domain_module_counts: dict[str, int] = {d: 0 for d in DOMAINS}

    total_theorems = 0
    total_trivial = 0
    module_trivial_stats: list[dict[str, Any]] = []

    for lf in lean_files:
        rel = str(lf.relative_to(repo_root))
        mod_name = path_to_module(lf, lean_root)
        is_audit_harness = mod_name.startswith("Audit.")
        dom = module_domain(mod_name)
        is_leaf_domain_mod = dom is not None and len(mod_name.split(".")) >= 3
        if is_leaf_domain_mod:
            domain_module_counts[dom] += 1

        text = lf.read_text(encoding="utf-8", errors="replace")
        cleaned = strip_lean_comments_and_strings(text)

        module_graph.setdefault(mod_name, set())
        for lineno, line in cleaned:
            im = RE_IMPORT.match(line)
            if im:
                target = im.group(1)
                if target.startswith("Gift"):
                    module_graph[mod_name].add(target)
                    tdom = module_domain(target)
                    if is_leaf_domain_mod and tdom is not None and tdom != dom:
                        domain_graph[dom].add(tdom)

            if RE_PRINT_AXIOMS.match(line):
                if is_audit_harness:
                    audit_harness_print_axioms_count += 1
                else:
                    library_print_axioms_hits.append({"file": rel, "line": lineno, "snippet": line.strip()})

            for pname, pat in FORBIDDEN_PATTERNS:
                if pat.search(line):
                    forbidden_hits[pname].append({"file": rel, "line": lineno, "snippet": line.strip()[:120]})

        # Align theorem counts strictly with scripts/gen_ssot_projections.py (7-domain leaf modules)
        if is_leaf_domain_mod:
            thms, triv = count_theorems_and_trivial(cleaned)
            total_theorems += thms
            total_trivial += triv
            if thms > 0:
                module_trivial_stats.append(
                    {
                        "module": mod_name,
                        "theorems": thms,
                        "trivial_le_3_lines": triv,
                        "trivial_ratio": round(triv / thms, 4),
                    }
                )

    module_cycles = find_cycles(module_graph)
    domain_cycles = find_cycles(domain_graph)
    forbidden_total = sum(len(v) for v in forbidden_hits.values())
    hard_violations = forbidden_total + len(library_print_axioms_hits) + len(module_cycles) + len(domain_cycles)

    hotspots = sorted(module_trivial_stats, key=lambda x: (-x["trivial_ratio"], -x["trivial_le_3_lines"]))[:10]

    return {
        "tool": "audit_lean_quality",
        "repo_root": str(repo_root),
        "lean_files_scanned": len(lean_files),
        "domain_leaf_counts": domain_module_counts,
        "forbidden_summary": {k: len(v) for k, v in forbidden_hits.items()},
        "library_print_axioms_pollution": len(library_print_axioms_hits),
        "audit_harness_print_axioms_checks": audit_harness_print_axioms_count,
        "theorem_metrics": {
            "total_theorems_and_lemmas": total_theorems,
            "trivial_le_3_lines": total_trivial,
            "trivial_ratio": round(total_trivial / total_theorems, 4) if total_theorems else 0.0,
            "top_trivial_hotspots": hotspots,
        },
        "dag_verification": {
            "seven_domain_edges": {d: sorted(targets) for d, targets in domain_graph.items()},
            "domain_dag_acyclic": len(domain_cycles) == 0,
            "domain_cycles": domain_cycles,
            "module_dag_acyclic": len(module_cycles) == 0,
            "module_cycles": module_cycles,
        },
        "hard_violation_count": hard_violations,
        "status": "PASS" if hard_violations == 0 else "FAIL",
        "forbidden_hits": {k: v[:20] for k, v in forbidden_hits.items() if v},
        "library_print_axioms_hits": library_print_axioms_hits[:20],
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Audit Lean 4.36.0 proofs for kernel hygiene, quality, and 7-domain DAG acyclicity.")
    parser.add_argument("--repo-root", default=None, help="Explicit Gift repository root path")
    args = parser.parse_args(argv)

    repo_root = pathlib.Path(args.repo_root).resolve() if args.repo_root else find_repo_root(pathlib.Path.cwd())
    report = audit_lean(repo_root)
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if report["hard_violation_count"] == 0 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
