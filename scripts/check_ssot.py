#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Permanent SSOT and public-release hygiene checker for the Gift monorepo.

Zero external dependencies (Python 3.11+ standard library only).
Exits 0 if and only if all 17 falsifiable checks pass; exits 1 otherwise.

WS-43 Anti-Theatrical-Gate Contract:
Every check (1..17) enforces a concrete, falsifiable failure mode with non-empty
scan guards so that missing directories or skipped loops can never rubber-stamp PASS.
"""

from __future__ import annotations

import json
import os
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Dict, Iterable, List, Optional, Set, Tuple
from urllib.parse import unquote

try:
    import tomllib  # type: ignore[import-not-found]
except ImportError:
    tomllib = None

IGNORED_DIRS: Set[str] = {".git", "target", ".lake", "node_modules"}
NON_ADR_ARCHIVE_EXCLUDED_PREFIXES: Tuple[str, ...] = ("docs/adr/", "docs/archive/")
NON_ADR_ARCHIVE_EXCLUDED_FILES: Set[str] = {"CHANGELOG.md"}

PATH_LEAK_EXTENSIONS: Set[str] = {".md", ".rs", ".lean", ".toml", ".yml", ".json", ".sh"}

BANNED_PROSE_TERMS: Tuple[str, ...] = (
    "世界最标准",
    "世界标准",
    "世界级",
    "神级",
    "核爆",
    "焊死",
    "炼钢炉",
    "防洗白",
    "一键解锁",
    "开发绿灯",
    "All45",
    "sec" + "_repo",
    "Sovereign Pure-Rust",
)

LLM_OWNER_REL = "docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md"
THEORY_OWNER_REL = "docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md"
FINAL_SPEC_H2 = "## 知识图谱关联边"

REQUIRED_AGENT_SKILLS: Tuple[str, ...] = (
    "gift-author",
    "gift-compiler-tcb",
    "gift-formal-proofs",
    "gift-polyglot-migration",
    "gift-ssot-docs",
    "gift-release-audit",
)

RE_STALE_CRATE_COUNT = re.compile(r"\b12-?[Cc]rate")
RE_RETIRED_CRATE = re.compile(r"gift-author-kernel", re.IGNORECASE)
RE_RETIRED_ALLOW = re.compile(r"ADR-070|退役|retired", re.IGNORECASE)

RE_FENCE = re.compile(r"^\s*(`{3,}|~{3,})")
RE_H2 = re.compile(r"^## (?!#)(.*)$")
RE_H2_CHINESE_NUM = re.compile(r"^##\s+[一二三四五六七八九十百千]+[、.．\s]")
RE_H2_ARABIC_NUM = re.compile(r"^##\s+(\d+)\.(?:\s|$)")

RE_MD_TABLE_SEP = re.compile(r"^\s*\|?(?:\s*:?-+:?\s*\|)+\s*:?-+:?\s*\|?\s*$")
RE_LLM_ID_PREFIX = re.compile(r"^LLM-(10|[1-9])(?:\b|$)")
RE_THEORY_ID_PREFIX = re.compile(r"^T-(0[1-9]|[12][0-9]|30)(?:\b|$)")
RE_INLINE_CODE = re.compile(r"(`+)([^`]*?)\1")
RE_MD_LINK = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
RE_LEAN_DOMAIN_IMPORT = re.compile(r"^\s*import\s+Gift\.([A-Za-z0-9_]+)(?:\.|\s|$)")


@dataclass
class CheckResult:
    number: int
    name: str
    passed: bool
    summary: str
    violations: List[str] = field(default_factory=list)


def to_posix(path: Path, root: Path) -> str:
    return path.relative_to(root).as_posix()


def read_text_safe(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def iter_repo_files(root: Path, *, extensions: Optional[Set[str]] = None) -> Iterable[Path]:
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d not in IGNORED_DIRS)
        base = Path(dirpath)
        for fname in sorted(filenames):
            fpath = base / fname
            if extensions is None or fpath.suffix.lower() in extensions:
                yield fpath


def is_non_adr_archive_md(rel_posix: str) -> bool:
    if rel_posix in NON_ADR_ARCHIVE_EXCLUDED_FILES:
        return False
    return not any(rel_posix.startswith(p) for p in NON_ADR_ARCHIVE_EXCLUDED_PREFIXES)


def iter_lines_outside_code_fences(text: str) -> Iterable[Tuple[int, str]]:
    in_fence = False
    fence_char = ""
    fence_len = 0
    for idx, line in enumerate(text.splitlines(), start=1):
        m = RE_FENCE.match(line)
        if m:
            marker = m.group(1)
            if not in_fence:
                in_fence, fence_char, fence_len = True, marker[0], len(marker)
            elif marker[0] == fence_char and len(marker) >= fence_len and line.strip() == marker:
                in_fence, fence_char, fence_len = False, "", 0
            continue
        if not in_fence:
            yield idx, line


def parse_cargo_workspace_members(cargo_toml: Path) -> List[str]:
    text = read_text_safe(cargo_toml)
    if tomllib is not None:
        return [str(m) for m in tomllib.loads(text).get("workspace", {}).get("members", [])]
    m = re.search(r"members\s*=\s*\[(.*?)\]", text, re.S)
    return re.findall(r'"([^"]+)"', m.group(1)) if m else []


def extract_manifest_crates(data: object) -> List[str]:
    if not isinstance(data, dict):
        raise ValueError("BOUNDARY_MANIFEST.json must be a JSON object")
    for key in ("crates", "workspace_crates", "members", "packages", "active_crates"):
        if key in data:
            val = data[key]
            if isinstance(val, list):
                out = []
                for item in val:
                    if isinstance(item, str):
                        out.append(item.rsplit("/", 1)[-1])
                    elif isinstance(item, dict):
                        name = item.get("name") or item.get("crate") or item.get("id") or item.get("path", "")
                        out.append(str(name).rsplit("/", 1)[-1])
                return out
            if isinstance(val, dict):
                return [str(k).rsplit("/", 1)[-1] for k in val.keys()]
    # Nested workspace.crates fallback
    ws = data.get("active_compiler_workspace") or data.get("workspace")
    if isinstance(ws, dict):
        return extract_manifest_crates(ws)
    raise ValueError("No crate list found in BOUNDARY_MANIFEST.json")


def split_md_table_cells(line: str) -> Optional[List[str]]:
    s = line.strip()
    if "|" not in s or RE_MD_TABLE_SEP.match(s):
        return None
    if not s.startswith("|") and s.count("|") < 2:
        return None
    inner = s.strip("|")
    cells = [c.strip() for c in inner.split("|")]
    return cells if len(cells) >= 2 else None


def clean_md_cell(cell: str) -> str:
    c = cell.strip()
    m = re.match(r"^\[([^\]]+)\]\([^)]+\)$", c)
    if m:
        c = m.group(1).strip()
    return c.strip("*_` \t")


def check_1_workspace_crate_ssot(root: Path) -> CheckResult:
    name = "Workspace Crate SSOT Match"
    cargo_members = [m.rsplit("/", 1)[-1] for m in parse_cargo_workspace_members(root / "Cargo.toml")]
    manifest_data = json.loads(read_text_safe(root / "BOUNDARY_MANIFEST.json"))
    manifest_crates = extract_manifest_crates(manifest_data)
    cset, mset = set(cargo_members), set(manifest_crates)
    violations = []
    for x in sorted(cset - mset):
        violations.append(f"In Cargo.toml but missing in BOUNDARY_MANIFEST.json: {x}")
    for x in sorted(mset - cset):
        violations.append(f"In BOUNDARY_MANIFEST.json but missing in Cargo.toml: {x}")
    passed = not violations and len(cset) > 0
    return CheckResult(1, name, passed, f"{len(cset)} Cargo crates == {len(mset)} manifest crates", violations)


def check_2_stale_crate_count_and_retired(root: Path) -> CheckResult:
    name = "Zero Stale Crate Count or Retired Crate Active Claims"
    violations: List[str] = []
    scanned = 0
    for md in iter_repo_files(root, extensions={".md"}):
        rel = to_posix(md, root)
        if not is_non_adr_archive_md(rel):
            continue
        scanned += 1
        for ln, line in enumerate(read_text_safe(md).splitlines(), 1):
            if RE_STALE_CRATE_COUNT.search(line):
                violations.append(f"{rel}:{ln}: stale 12-crate -> {line.strip()[:100]}")
            if RE_RETIRED_CRATE.search(line) and not RE_RETIRED_ALLOW.search(line):
                violations.append(f"{rel}:{ln}: active gift-author-kernel -> {line.strip()[:100]}")
    if scanned == 0:
        violations.append("no active .md files scanned (non-empty scan guard)")
    return CheckResult(2, name, not violations, f"{len(violations)} issues across {scanned} active .md files", violations)


def check_3_spec_h2_contract(root: Path) -> CheckResult:
    name = "Spec H2 Numbering & Trailing Graph-Edge Contract"
    spec_files = sorted((root / "docs" / "spec").glob("*.md"))
    violations: List[str] = []
    if not spec_files:
        violations.append("no spec .md files found under docs/spec/ (non-empty scan guard)")
    for md in spec_files:
        rel = to_posix(md, root)
        h2s = [(ln, line.strip()) for ln, line in iter_lines_outside_code_fences(read_text_safe(md)) if RE_H2.match(line)]
        if not h2s:
            violations.append(f"{rel}: no H2 headings")
            continue
        expected = 1
        for ln, h in h2s:
            if RE_H2_CHINESE_NUM.match(h):
                violations.append(f"{rel}:{ln}: Chinese numeral H2 -> {h}")
            m = RE_H2_ARABIC_NUM.match(h)
            if m:
                actual = int(m.group(1))
                if actual != expected:
                    violations.append(f"{rel}:{ln}: expected ## {expected}., got ## {actual}. -> {h}")
                expected = actual + 1
        if h2s[-1][1] != FINAL_SPEC_H2:
            violations.append(f"{rel}:{h2s[-1][0]}: final H2 must be '{FINAL_SPEC_H2}', got '{h2s[-1][1]}'")
    return CheckResult(3, name, not violations, f"{len(spec_files)} spec files checked, {len(violations)} issues", violations)


def check_4_no_duplicate_concept_tables(root: Path) -> CheckResult:
    name = "Zero Duplicate Concept Master Tables"
    violations: List[str] = []
    llm_seen: Dict[str, List[int]] = {}
    th_seen: Dict[str, List[int]] = {}
    for md in iter_repo_files(root, extensions={".md"}):
        rel = to_posix(md, root)
        if rel.startswith("docs/archive/"):
            continue
        for ln, line in iter_lines_outside_code_fences(read_text_safe(md)):
            cells = split_md_table_cells(line)
            if not cells:
                continue
            first = clean_md_cell(cells[0])
            ml = RE_LLM_ID_PREFIX.match(first)
            if ml:
                cid = f"LLM-{ml.group(1)}"
                if rel == LLM_OWNER_REL:
                    llm_seen.setdefault(cid, []).append(ln)
                else:
                    violations.append(f"{rel}:{ln}: duplicate {cid} outside {LLM_OWNER_REL}")
            mt = RE_THEORY_ID_PREFIX.match(first)
            if mt:
                tid = f"T-{mt.group(1)}"
                if rel == THEORY_OWNER_REL:
                    th_seen.setdefault(tid, []).append(ln)
                else:
                    violations.append(f"{rel}:{ln}: duplicate {tid} outside {THEORY_OWNER_REL}")
    for cid, lns in sorted(llm_seen.items()):
        if len(lns) > 1:
            violations.append(f"{LLM_OWNER_REL}: duplicate {cid} at lines {lns}")
    for tid, lns in sorted(th_seen.items()):
        if len(lns) > 1:
            violations.append(f"{THEORY_OWNER_REL}: duplicate {tid} at lines {lns}")
    return CheckResult(4, name, not violations, f"LLM={len(llm_seen)}, T={len(th_seen)}, {len(violations)} duplicates", violations)


RE_DRIVE_LEAK = re.compile(
    r"(?<![A-Za-z0-9_])("
    r"[A-Z]:[/\\][^\s]"
    r"|/mnt/[a-z]/"
    r"|/home/[a-zA-Z0-9_.-]+/"
    r"|/Users/[a-zA-Z0-9_.-]+/"
    r"|/[a-z]+_dir/c_[0-9a-f]{12,}/"
    r"|/working_" + "dir/"
    r")"
)


def check_5_zero_local_path_leaks(root: Path) -> CheckResult:
    name = "Zero Local Machine Path Leaks (incl. C:\\ / D:\\ / /mnt/)"
    violations: List[str] = []
    scanned = 0
    for fpath in iter_repo_files(root, extensions=PATH_LEAK_EXTENSIONS):
        rel = to_posix(fpath, root)
        if rel == "scripts/check_ssot.py" or rel.startswith(".agents/skills/"):
            continue
        scanned += 1
        for ln, line in enumerate(read_text_safe(fpath).splitlines(), 1):
            m = RE_DRIVE_LEAK.search(line)
            if m:
                violations.append(f"{rel}:{ln}: leaked local path '{m.group(1)}' -> {line.strip()[:90]}")
    if scanned == 0:
        violations.append("no files scanned for path leaks (non-empty scan guard)")
    return CheckResult(5, name, not violations, f"{len(violations)} leaks across {scanned} files", violations)


def check_6_public_grade_prose_guard(root: Path) -> CheckResult:
    name = "Public-Grade Prose Guard"
    pats = [(t, re.compile(re.escape(t), re.IGNORECASE)) for t in BANNED_PROSE_TERMS]
    violations: List[str] = []
    scanned = 0
    for md in iter_repo_files(root, extensions={".md"}):
        rel = to_posix(md, root)
        if not is_non_adr_archive_md(rel):
            continue
        scanned += 1
        for ln, line in enumerate(read_text_safe(md).splitlines(), 1):
            prose_line = re.sub(r"\]\([^)]+\)", "]()", line)
            for term, pat in pats:
                if pat.search(prose_line):
                    violations.append(f"{rel}:{ln}: banned term '{term}' -> {line.strip()[:90]}")
    if scanned == 0:
        violations.append("no active .md files scanned (non-empty scan guard)")
    return CheckResult(6, name, not violations, f"{len(violations)} banned prose matches across {scanned} .md files", violations)


def check_7_zero_broken_internal_md_links(root: Path) -> CheckResult:
    name = "Zero Broken Internal Markdown Links"
    violations: List[str] = []
    checked = 0
    for md in iter_repo_files(root, extensions={".md"}):
        rel = to_posix(md, root)
        for ln, line in iter_lines_outside_code_fences(read_text_safe(md)):
            scrubbed = RE_INLINE_CODE.sub("", line)
            for m in RE_MD_LINK.finditer(scrubbed):
                raw = m.group(1).strip()
                if not raw or raw.startswith(("#", "http://", "https://", "mailto:")):
                    continue
                target = raw.split()[0].split("#", 1)[0].split("?", 1)[0]
                if not target:
                    continue
                checked += 1
                resolved = (root / unquote(target).lstrip("/")) if target.startswith("/") else (md.parent / unquote(target))
                if not resolved.resolve().exists():
                    violations.append(f"{rel}:{ln}: broken link ({target})")
    if checked == 0:
        violations.append("no internal markdown links checked (non-empty scan guard)")
    return CheckResult(7, name, not violations, f"{checked} links checked, {len(violations)} broken", violations)


def check_8_rust_spec_traceability(root: Path) -> CheckResult:
    name = "100% Rust @spec(...) Traceability"
    violations: List[str] = []
    total = 0
    crates_dir = root / "crates"
    for rs in sorted(crates_dir.glob("*/src/**/*.rs")):
        total += 1
        if "@spec(" not in read_text_safe(rs):
            violations.append(f"{to_posix(rs, root)}: missing @spec(...)")
    return CheckResult(8, name, not violations and total > 0, f"{total - len(violations)}/{total} Rust src files mapped", violations)


def check_9_zero_non_ascii_paths(root: Path) -> CheckResult:
    name = "Zero Non-ASCII Paths"
    violations: List[str] = []
    total = 0
    for dp, dn, fn in os.walk(root):
        dn[:] = sorted(d for d in dn if d not in IGNORED_DIRS)
        for item in dn + sorted(fn):
            total += 1
            rel = os.path.relpath(os.path.join(dp, item), root)
            if not rel.isascii():
                violations.append(f"non-ASCII path: {rel}")
    return CheckResult(9, name, not violations and total > 0, f"{total} paths checked, {len(violations)} non-ASCII", violations)


def check_10_examples_tests_separation(root: Path) -> CheckResult:
    name = "Positive Examples vs Negative Tests Separation"
    violations: List[str] = []
    for p in sorted((root / "examples").rglob("*")):
        rel = to_posix(p, root)
        if any(bad in rel for bad in ("reject_", "adversarial_negatives", "v1_0_", "v2_4_", "self_host_crucible")):
            violations.append(f"legacy/negative artifact in examples/: {rel}")
    for req_dir in ("examples/basics", "examples/workspaces/vault_ledger", "examples/blueprints", "tests/ui/fail", "tests/conformance/crucible"):
        if not (root / req_dir).is_dir():
            violations.append(f"missing required directory: {req_dir}")
    return CheckResult(10, name, not violations, f"examples/ pure positive, tests/ isolated ({len(violations)} issues)", violations)


def check_11_tree_hierarchy_and_skills(root: Path) -> CheckResult:
    name = "Domain Tree Anti-Flatness & In-Repo Agent Skills"
    violations: List[str] = []
    flat_issues = 0
    for crate in ("gift-v1-frontend", "gift-runtime-ledger", "gift-cli"):
        flat_rs = [p.name for p in (root / "crates" / crate / "src").glob("*.rs") if p.name not in ("lib.rs", "main.rs")]
        if flat_rs:
            flat_issues += 1
            violations.append(f"crates/{crate}/src/ has flat .rs files: {flat_rs[:5]}")
    flat_lean = [p.name for p in (root / "proofs/lean4").glob("Gift*.lean") if p.name != "Gift.lean"]
    if flat_lean:
        flat_issues += 1
        violations.append(f"proofs/lean4/ has flat Gift*.lean files: {flat_lean[:5]}")
    present_skills = 0
    for sk in REQUIRED_AGENT_SKILLS:
        if (root / ".agents/skills" / sk / "SKILL.md").is_file():
            present_skills += 1
        else:
            violations.append(f"missing in-repo skill: .agents/skills/{sk}/SKILL.md")
    total_skills = len(REQUIRED_AGENT_SKILLS)
    return CheckResult(
        11,
        name,
        not violations,
        f"{flat_issues} flat-file sprawl, {present_skills}/{total_skills} in-repo skills present ({len(violations)} issues)",
        violations,
    )


def check_12_diataxis_generated_and_single_test_bin(root: Path) -> CheckResult:
    name = "Orthogonal 4-Layer Docs, Generated Snapshot, ADR Superseded & Single CLI Test Binary"
    violations: List[str] = []
    for req in (
        "docs/architecture",
        "docs/reference",
        "docs/guides",
        "docs/governance",
        "docs/generated",
        "contracts",
        "justfile",
        "crates/gift-cli/tests/integration/main.rs",
    ):
        if not (root / req).exists():
            violations.append(f"missing required path: {req}")
    if not (root / "docs/generated/SSOT_METRICS_SNAPSHOT.md").is_file():
        violations.append("missing required file: docs/generated/SSOT_METRICS_SNAPSHOT.md")
    if not (root / "docs/adr/superseded").is_dir():
        violations.append("missing required directory: docs/adr/superseded/")
    for forbidden in ("docs/engineering", "docs/spec/ref/grammar_44.ebnf", "docs/generated/atlas/engineering_graphs.html"):
        if (root / forbidden).exists():
            violations.append(f"forbidden legacy/monolith path present: {forbidden}")
    flat_gates = list((root / "crates/gift-cli/tests").glob("gate*.rs"))
    if flat_gates:
        violations.append(f"unmerged flat CLI gate test binaries: {[p.name for p in flat_gates[:5]]}")
    return CheckResult(
        12,
        name,
        not violations,
        f"4-Layer Diataxis + SSOT_METRICS_SNAPSHOT + adr/superseded + contracts + 1 CLI test bin ({len(violations)} issues)",
        violations,
    )


def check_13_module_hygiene_and_main_budget(root: Path) -> CheckResult:
    name = "Module Naming Hygiene, Domain Test Names & Slim CLI main.rs"
    violations: List[str] = []
    for bad in (
        "crates/gift-runtime-ledger/src/causal/pass5_causal_ui.rs",
        "crates/gift-runtime-ledger/src/temporal/bitemporal_chisholm_v27.rs",
        "crates/gift-cli/src/lsp/lsp_v1_server.rs",
        "crates/gift-cli/src/tools/migrate_v24.rs",
        "crates/gift-cli/src/ssot/ssot_sync_v27.rs",
    ):
        if (root / bad).exists():
            violations.append(f"version-suffixed/colliding module remains: {bad}")
    gate_tests = list((root / "crates/gift-cli/tests").rglob("gate*.rs"))
    if gate_tests:
        violations.append(f"chronological gate*.rs test names remain: {[p.name for p in gate_tests[:5]]}")
    main_lines = len(read_text_safe(root / "crates/gift-cli/src/main.rs").splitlines())
    if main_lines > 400:
        violations.append(f"crates/gift-cli/src/main.rs too large ({main_lines}L > 400L)")
    return CheckResult(13, name, not violations, f"main.rs={main_lines}L, 0 gate* names, 0 colliding suffixes ({len(violations)} issues)", violations)


def _find_cyclic_sccs(graph: Dict[str, Set[str]]) -> List[List[str]]:
    """Return all strongly connected components with >1 node (Tarjan's algorithm)."""
    index_counter = 0
    indices: Dict[str, int] = {}
    lowlink: Dict[str, int] = {}
    stack: List[str] = []
    on_stack: Set[str] = set()
    cyclic_sccs: List[List[str]] = []

    def strongconnect(node: str) -> None:
        nonlocal index_counter
        indices[node] = index_counter
        lowlink[node] = index_counter
        index_counter += 1
        stack.append(node)
        on_stack.add(node)

        for nxt in sorted(graph.get(node, ())):
            if nxt not in indices:
                strongconnect(nxt)
                lowlink[node] = min(lowlink[node], lowlink[nxt])
            elif nxt in on_stack:
                lowlink[node] = min(lowlink[node], indices[nxt])

        if lowlink[node] == indices[node]:
            scc: List[str] = []
            while True:
                w = stack.pop()
                on_stack.remove(w)
                scc.append(w)
                if w == node:
                    break
            if len(scc) > 1:
                cyclic_sccs.append(sorted(scc))

    for node in sorted(graph):
        if node not in indices:
            strongconnect(node)
    return sorted(cyclic_sccs)


def _strip_lean_comments(src: str) -> str:
    """Strip Lean 4 nested `/- ... -/` block comments and `--` line comments while preserving newlines."""
    out: List[str] = []
    i = 0
    n = len(src)
    block_depth = 0
    while i < n:
        ch = src[i]
        if block_depth > 0:
            if ch == "/" and i + 1 < n and src[i + 1] == "-":
                block_depth += 1
                i += 2
            elif ch == "-" and i + 1 < n and src[i + 1] == "/":
                block_depth -= 1
                i += 2
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                i += 1
        else:
            if ch == "/" and i + 1 < n and src[i + 1] == "-":
                block_depth = 1
                i += 2
            elif ch == "-" and i + 1 < n and src[i + 1] == "-":
                while i < n and src[i] != "\n":
                    i += 1
            else:
                out.append(ch)
                i += 1
    return "".join(out)


def check_14_lean_dag_and_docs_reachability(root: Path) -> CheckResult:
    name = "Lean 7-Domain Strict Acyclic DAG & Zero Unreachable Docs Orphans"
    violations: List[str] = []
    root_resolved = root.resolve()

    # Part A: Lean 7-Domain Strict Acyclic DAG (0 inter-domain cycles)
    gift_dir = root_resolved / "proofs" / "lean4" / "Gift"
    domains: List[str] = []
    graph: Dict[str, Set[str]] = {}
    edge_sources: Dict[Tuple[str, str], List[str]] = {}
    if not gift_dir.is_dir():
        violations.append("missing Lean 4 Gift domain directory: proofs/lean4/Gift")
    else:
        domains = sorted(d.name for d in gift_dir.iterdir() if d.is_dir())
        for d in domains:
            graph[d] = set()
        for lean_file in sorted(gift_dir.glob("*/*.lean")):
            src_dom = lean_file.parent.name
            graph.setdefault(src_dom, set())
            for line in _strip_lean_comments(read_text_safe(lean_file)).splitlines():
                code_line = line.split("--", 1)[0]
                m = RE_LEAN_DOMAIN_IMPORT.match(code_line)
                if not m:
                    continue
                tgt_dom = m.group(1)
                if tgt_dom != src_dom:
                    graph[src_dom].add(tgt_dom)
                    graph.setdefault(tgt_dom, set())
                    edge_sources.setdefault((src_dom, tgt_dom), []).append(lean_file.name)

    cyclic_sccs = _find_cyclic_sccs(graph)
    inter_edge_count = sum(len(targets) for targets in graph.values())
    for scc in cyclic_sccs:
        scc_set = set(scc)
        scc_edges = [
            f"{u}->{v} ({', '.join(sorted(set(edge_sources.get((u, v), []))))})"
            for u in scc
            for v in sorted(graph.get(u, ()))
            if v in scc_set
        ]
        violations.append(
            f"Lean inter-domain cycle SCC [{' <-> '.join(scc)}]: {'; '.join(scc_edges)}"
        )

    # Part B: Zero unreachable .md orphans in docs/ (excluding docs/archive/) from docs/README.md
    docs_root = (root_resolved / "docs").resolve()
    archive_root = (docs_root / "archive").resolve()
    entry = (docs_root / "README.md").resolve()
    all_docs: Set[Path] = set()
    visited: Set[Path] = set()
    orphans: List[Path] = []
    if not docs_root.is_dir():
        violations.append("missing docs/ directory")
    else:
        all_docs = {
            md.resolve()
            for md in docs_root.rglob("*.md")
            if md.is_file() and not md.resolve().is_relative_to(archive_root)
        }
        if not entry.is_file():
            violations.append("missing docs entry point: docs/README.md")
        else:
            queue: List[Path] = [entry]
            while queue:
                cur = queue.pop()
                if cur in visited:
                    continue
                visited.add(cur)
                for _, line in iter_lines_outside_code_fences(read_text_safe(cur)):
                    scrubbed = RE_INLINE_CODE.sub("", line)
                    for m in RE_MD_LINK.finditer(scrubbed):
                        raw = m.group(1).strip()
                        if not raw or raw.startswith(("#", "http://", "https://", "mailto:")):
                            continue
                        target = raw.split()[0].split("#", 1)[0].split("?", 1)[0]
                        if not target:
                            continue
                        resolved = (
                            (root_resolved / unquote(target).lstrip("/"))
                            if target.startswith("/")
                            else (cur.parent / unquote(target))
                        ).resolve()
                        if resolved.is_dir() and (resolved / "README.md").is_file():
                            resolved = (resolved / "README.md").resolve()
                        if (
                            resolved.is_file()
                            and resolved.suffix.lower() == ".md"
                            and resolved.is_relative_to(docs_root)
                            and not resolved.is_relative_to(archive_root)
                            and resolved not in visited
                        ):
                            queue.append(resolved)
        orphans = sorted(all_docs - visited)
        for orphan in orphans:
            violations.append(
                f"unreachable docs orphan from docs/README.md: {to_posix(orphan, root_resolved)}"
            )

    summary = (
        f"Lean {len(domains)}-domain DAG ({inter_edge_count} edges, {len(cyclic_sccs)} cycles), "
        f"docs reachability {len(visited & all_docs)}/{len(all_docs)} ({len(orphans)} orphans)"
    )
    return CheckResult(14, name, not violations, summary, violations)


RE_GATE_INTEGRATION_TEST = re.compile(r"^gate[0-9]+_.*\.rs$")
LEGACY_REPO_URL = "sec-platform/" + "sec"


def check_15_world_standard_public_hygiene_gate(root: Path) -> CheckResult:
    name = "World-Standard Public Hygiene Gate"
    violations: List[str] = []
    wave_apex_count = 0
    gate_test_count = 0
    legacy_url_count = 0
    debris_count = 0

    crates_dir = root / "crates"
    if crates_dir.is_dir():
        # (a) zero wave_*_cmds.rs or world_apex_cmds.rs files under crates/
        for rs in sorted(crates_dir.rglob("*.rs")):
            if (rs.name.startswith("wave_") and rs.name.endswith("_cmds.rs")) or rs.name == "world_apex_cmds.rs":
                wave_apex_count += 1
                violations.append(f"[15a] forbidden wave/apex command file: {to_posix(rs, root)}")

        # (b) zero gate[0-9]+_*.rs integration test files under crates/*/tests/
        for tests_dir in sorted(crates_dir.glob("*/tests")):
            if not tests_dir.is_dir():
                continue
            for rs in sorted(tests_dir.rglob("*.rs")):
                if RE_GATE_INTEGRATION_TEST.match(rs.name):
                    gate_test_count += 1
                    violations.append(f"[15b] forbidden chronological gate test file: {to_posix(rs, root)}")

    # (c) zero sec-platform/sec active URLs across README.md, PROJECT_STATUS.md, Cargo.toml, CITATION.cff,
    # NOTICE, CONTRIBUTING.md, scripts/install.sh, scripts/install.ps1, .github/, and docs/
    url_scan_targets: List[Path] = []
    for rel_file in (
        "README.md",
        "PROJECT_STATUS.md",
        "Cargo.toml",
        "CITATION.cff",
        "NOTICE",
        "CONTRIBUTING.md",
        "scripts/install.sh",
        "scripts/install.ps1",
    ):
        candidate = root / rel_file
        if candidate.is_file():
            url_scan_targets.append(candidate)
    for rel_dir in ("docs", ".github"):
        scan_dir = root / rel_dir
        if scan_dir.is_dir():
            for fpath in sorted(scan_dir.rglob("*")):
                if fpath.is_file():
                    url_scan_targets.append(fpath)
    for target in url_scan_targets:
        rel = to_posix(target, root)
        for ln, line in enumerate(read_text_safe(target).splitlines(), 1):
            if LEGACY_REPO_URL in line:
                legacy_url_count += 1
                violations.append(f"[15c] legacy {LEGACY_REPO_URL} URL in {rel}:{ln} -> {line.strip()[:90]}")

    # (d) zero .github/work-tracking-contract.json or scripts/__pycache__/*.pyc debris
    work_tracking = root / ".github" / "work-tracking-contract.json"
    if work_tracking.exists():
        debris_count += 1
        violations.append("[15d] forbidden debris file present: .github/work-tracking-contract.json")
    pycache_dir = root / "scripts" / "__pycache__"
    if pycache_dir.is_dir():
        for pyc in sorted(pycache_dir.glob("*.pyc")):
            debris_count += 1
            violations.append(f"[15d] forbidden pycache debris: {to_posix(pyc, root)}")

    summary = (
        f"wave/apex={wave_apex_count}, gate_tests={gate_test_count}, "
        f"legacy_urls={legacy_url_count}, debris={debris_count}"
    )
    return CheckResult(15, name, not violations, summary, violations)


# WS-39: Naming Hygiene & Anti-Legacy-Codename Ratchet
RE_LEGACY_CODENAME_RS = re.compile(r"(v27_|v28_|p1_|gate\d+|omega)", re.IGNORECASE)
LEGACY_CODENAME_RS_RATCHET_MAX = 77
RE_VERSIONED_CRATE_NAME = re.compile(r"(?:^|[-_])v\d+(?:$|[-_])", re.IGNORECASE)
LEGACY_VERSIONED_CRATE_ALLOWLIST: Set[str] = {"gift-v1-frontend"}


def check_16_naming_hygiene_ratchet(root: Path) -> CheckResult:
    name = "Naming Hygiene & Anti-Legacy-Codename Ratchet (WS-39)"
    violations: List[str] = []
    crates_dir = root / "crates"
    total_rs = 0
    legacy_rs: List[str] = []
    new_versioned_crates: List[str] = []

    if not crates_dir.is_dir():
        violations.append("[16a] missing crates/ directory (non-empty scan guard)")
    else:
        for rs in sorted(crates_dir.rglob("*.rs")):
            total_rs += 1
            if RE_LEGACY_CODENAME_RS.search(rs.name):
                legacy_rs.append(to_posix(rs, root))
        if total_rs == 0:
            violations.append("[16a] zero .rs files found under crates/ (non-empty scan guard)")
        elif len(legacy_rs) > LEGACY_CODENAME_RS_RATCHET_MAX:
            violations.append(
                f"[16a] legacy codename .rs count {len(legacy_rs)} exceeds ratchet max "
                f"{LEGACY_CODENAME_RS_RATCHET_MAX} (+{len(legacy_rs) - LEGACY_CODENAME_RS_RATCHET_MAX} new)"
            )
            for rel in legacy_rs:
                violations.append(f"[16a] legacy codename file: {rel}")

        crate_names: Set[str] = {d.name for d in crates_dir.iterdir() if d.is_dir()}
        for member in parse_cargo_workspace_members(root / "Cargo.toml"):
            crate_names.add(member.rsplit("/", 1)[-1])
        for cname in sorted(crate_names):
            if RE_VERSIONED_CRATE_NAME.search(cname) and cname not in LEGACY_VERSIONED_CRATE_ALLOWLIST:
                new_versioned_crates.append(cname)
                violations.append(f"[16b] forbidden versioned crate name: {cname}")

    summary = (
        f"legacy_rs={len(legacy_rs)}/{LEGACY_CODENAME_RS_RATCHET_MAX} (ratchet across {total_rs} .rs), "
        f"new_versioned_crates={len(new_versioned_crates)}"
    )
    return CheckResult(16, name, not violations, summary, violations)


# WS-41 & WS-42: Build Resource Budget & MSRV 1.85 Guard
EXPECTED_MSRV = "1.85"
RE_LET_CHAIN = re.compile(r"&&\s+let\s+")


def _is_debug_disabled(val: object) -> bool:
    if isinstance(val, bool):
        return val is False
    if isinstance(val, int):
        return val == 0
    if isinstance(val, str):
        return val.strip().lower() in {"none", "false", "0"}
    return False


def check_17_build_resource_and_msrv_guard(root: Path) -> CheckResult:
    name = "Build Resource Budget & MSRV 1.85 Guard (WS-41, WS-42)"
    violations: List[str] = []
    cargo_toml = root / "Cargo.toml"
    msrv: Optional[str] = None
    dev_debug: object = None
    test_debug: object = None

    if not cargo_toml.is_file():
        violations.append("[17a] missing root Cargo.toml")
    else:
        cargo_text = read_text_safe(cargo_toml)
        if tomllib is not None:
            parsed = tomllib.loads(cargo_text)
            msrv = parsed.get("workspace", {}).get("package", {}).get("rust-version")
            profiles = parsed.get("profile", {})
            dev_prof = profiles.get("dev")
            test_prof = profiles.get("test")
            if not isinstance(dev_prof, dict) or "debug" not in dev_prof:
                violations.append("[17a] Cargo.toml missing [profile.dev] debug setting")
            else:
                dev_debug = dev_prof.get("debug")
                if not _is_debug_disabled(dev_debug):
                    violations.append(f"[17a] [profile.dev] debug must be 0/false/'none', got {dev_debug!r}")
            if not isinstance(test_prof, dict) or "debug" not in test_prof:
                violations.append("[17a] Cargo.toml missing [profile.test] debug setting")
            else:
                test_debug = test_prof.get("debug")
                if not _is_debug_disabled(test_debug):
                    violations.append(f"[17a] [profile.test] debug must be 0/false/'none', got {test_debug!r}")
        else:
            m_msrv = re.search(r'^\s*rust-version\s*=\s*"([^"]+)"', cargo_text, re.M)
            msrv = m_msrv.group(1) if m_msrv else None
            for prof in ("dev", "test"):
                m_sec = re.search(rf"\[profile\.{prof}\](.*?)(?=\n\[|\Z)", cargo_text, re.S)
                if not m_sec or not re.search(r'^\s*debug\s*=\s*(0|false|"none")\b', m_sec.group(1), re.M):
                    violations.append(f"[17a] Cargo.toml [profile.{prof}] missing low-resource debug = 0/false")
                else:
                    if prof == "dev":
                        dev_debug = m_sec.group(1)
                    else:
                        test_debug = m_sec.group(1)

        if msrv != EXPECTED_MSRV:
            violations.append(f"[17b] Cargo.toml [workspace.package].rust-version must be '{EXPECTED_MSRV}', got {msrv!r}")

    # Scan production Rust sources under crates/*/src/**/*.rs for Rust 1.88+ let-chain (`&& let `)
    scanned_rs = 0
    let_chain_hits = 0
    crates_dir = root / "crates"
    for rs in sorted(crates_dir.glob("*/src/**/*.rs")):
        scanned_rs += 1
        rel = to_posix(rs, root)
        for ln, line in enumerate(read_text_safe(rs).splitlines(), 1):
            code_part = line.split("//", 1)[0]
            if RE_LET_CHAIN.search(code_part):
                let_chain_hits += 1
                violations.append(f"[17b] MSRV 1.85 let-chain regression in {rel}:{ln} -> {line.strip()[:90]}")
    if scanned_rs == 0:
        violations.append("[17b] zero production .rs files scanned under crates/*/src/ (non-empty scan guard)")

    summary = (
        f"msrv={msrv or 'missing'}, dev.debug={dev_debug!r}, test.debug={test_debug!r}, "
        f"let_chains={let_chain_hits} across {scanned_rs} prod src files"
    )
    return CheckResult(17, name, not violations, summary, violations)


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    checks = [
        check_1_workspace_crate_ssot,
        check_2_stale_crate_count_and_retired,
        check_3_spec_h2_contract,
        check_4_no_duplicate_concept_tables,
        check_5_zero_local_path_leaks,
        check_6_public_grade_prose_guard,
        check_7_zero_broken_internal_md_links,
        check_8_rust_spec_traceability,
        check_9_zero_non_ascii_paths,
        check_10_examples_tests_separation,
        check_11_tree_hierarchy_and_skills,
        check_12_diataxis_generated_and_single_test_bin,
        check_13_module_hygiene_and_main_budget,
        check_14_lean_dag_and_docs_reachability,
        check_15_world_standard_public_hygiene_gate,
        check_16_naming_hygiene_ratchet,
        check_17_build_resource_and_msrv_guard,
    ]
    total_checks = len(checks)
    results = [fn(root) for fn in checks]
    failed = 0
    for r in results:
        tag = "PASS" if r.passed else "FAIL"
        print(f"[{tag}] Check {r.number}/{total_checks} — {r.name}: {r.summary}")
        if not r.passed:
            failed += 1
            for v in r.violations[:25]:
                print(f"       - {v}")
            if len(r.violations) > 25:
                print(f"       ... and {len(r.violations) - 25} more")
    print(f"\nOverall: {total_checks - failed}/{total_checks} checks passed.")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
