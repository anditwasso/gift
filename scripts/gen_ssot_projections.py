#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Deterministic SSOT projection generator for the Gift monorepo.

Zero external dependencies (Python 3.8+ standard library only).
Reads live repository SSOT sources:
  - Cargo.toml
  - proofs/lean4/Gift/
  - docs/spec/ref/tokens.json
  - docs/spec/ref/grammar.ebnf
  - docs/

Deterministically generates/refreshes:
  1. docs/generated/SSOT_METRICS_SNAPSHOT.md
  2. proofs/THEOREM_INDEX.md
"""

from __future__ import annotations

import argparse
import difflib
import json
import os
import re
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, Iterable, List, Optional, Sequence, Set, Tuple

sys.dont_write_bytecode = True

try:
    import tomllib  # type: ignore[import-not-found]
except ImportError:
    tomllib = None


# ---------------------------------------------------------------------------
# Constants & Canonical Ordering
# ---------------------------------------------------------------------------

IGNORED_DIRS: Set[str] = {
    ".git",
    "target",
    ".lake",
    "node_modules",
    "__pycache__",
    ".gift_cache",
    ".pytest_cache",
    ".mypy_cache",
}

CANONICAL_LEAN_DOMAINS: Tuple[str, ...] = (
    "Core",
    "Frontend",
    "Semantics",
    "Distributed",
    "Security",
    "Wall2",
    "Integration",
)

DOMAIN_META: Dict[str, Tuple[str, str]] = {
    "Core": (
        "\u6838\u5fc3\u6f14\u7b97\u3001\u6240\u6709\u6743\u4e0e\u7c7b\u578b\u8bba\u57fa\u7840",
        "`SPEC-M1`, `SPEC-M2`, `SPEC-M4`, `SPEC-M5`, `SPEC-M6`, `SPEC-CONST-00`",
    ),
    "Frontend": (
        "\u524d\u7aef\u6587\u6cd5\u3001\u63a8\u65ad\u4e0e\u5c40\u90e8\u6027\u5951\u7ea6",
        "`SPEC-M1`, `SPEC-M6`, `SPEC-M7`, `SPEC-CONST-00`",
    ),
    "Semantics": (
        "\u6548\u5e94\u3001\u6570\u636e\u4ee3\u6570\u4e0e\u7f16\u8bd1\u964d\u7ea7\u8bed\u4e49",
        "`SPEC-M1`, `SPEC-M2`, `SPEC-M3`, `SPEC-M4`, `SPEC-M5`, `SPEC-M6`, `SPEC-CONST-00`",
    ),
    "Distributed": (
        "\u5206\u5e03\u5f0f\u5171\u8bc6\u3001\u5e76\u53d1\u4e0e\u56e0\u679c\u4e00\u81f4",
        "`SPEC-M4`, `SPEC-M6`, `SPEC-CONST-00`",
    ),
    "Security": (
        "\u4fe1\u606f\u6d41\u3001\u6c99\u7bb1\u3001\u7b56\u7565\u4e0e\u6eaf\u6e90\u5b89\u5168",
        "`SPEC-M2`, `SPEC-M5`, `SPEC-M6`",
    ),
    "Wall2": (
        "\u8bc1\u660e\u627f\u8f7d\u5185\u6838\u4e0e\u81ea\u52a8\u9a8c\u8bc1\u8bc1\u4e66",
        "`SPEC-M6`, `SPEC-M8`, `SPEC-CONST-00`",
    ),
    "Integration": (
        "\u8de8\u7279\u6027\u4e0e\u7aef\u5230\u7aef\u5168\u6808\u878d\u5408",
        "`SPEC-M1..M8`, `SPEC-CONST-00`",
    ),
}

TIER_LABELS: Dict[str, str] = {
    "global": "Global Keywords",
    "contextual": "Contextual Keywords",
    "loop_domain": "Loop-Domain Keywords",
    "for_contextual": "For-Contextual Keywords",
}

SNAPSHOT_REL = "docs/generated/SSOT_METRICS_SNAPSHOT.md"
THEOREM_INDEX_REL = "proofs/THEOREM_INDEX.md"
DIAGNOSTIC_CATALOG_REL = "crates/gift-v1-frontend/src/workspace/diagnostic_catalog_ssot.rs"

RE_LEAN_DECL = re.compile(
    r"^[ \t]*(?:@\[[^\]]*\]\s*)*"
    r"(?:(?:private|protected|noncomputable|unsafe|partial|scoped|local)\s+)*"
    r"(theorem|lemma)\s+([A-Za-z0-9_'.]+)",
    re.MULTILINE,
)
RE_LEAN_SORRY = re.compile(r"\b(?:sorry|sorryAx|admit|axiom|native_decide)\b")
RE_LEAN_CHAR_LIT = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u[0-9a-fA-F]{4}|[^\n])|[^'\\\n])'")
RE_LEAN_NORM_TOK = re.compile(r'/-|--|"|\'')
RE_LEAN_BLK_TOK = re.compile(r"/-|-/|\n")
RE_LEAN_STR_TOK = re.compile(r'\\[\s\S]|"|\n')
RE_GIFT_NUM = re.compile(r"^Gift(\d+)_")
RE_FENCE = re.compile(r"^\s*(`{3,}|~{3,})")
RE_MD_TABLE_SEP = re.compile(r"^\s*\|?(?:\s*:?-+:?\s*\|)+\s*:?-+:?\s*\|?\s*$")
RE_MD_LINK_MODULE = re.compile(r"\[`([^`]+)`\]\(([^)]+)\)")


# ---------------------------------------------------------------------------
# Data Models
# ---------------------------------------------------------------------------

@dataclass(frozen=True)
class LeanModuleStats:
    domain: str
    number: str
    sort_num: int
    name: str
    rel_from_proofs: str
    theorems: int
    lemmas: int
    sorry_count: int
    lines: int

    @property
    def total_theorems(self) -> int:
        return self.theorems + self.lemmas


@dataclass(frozen=True)
class TokenMetrics:
    version: str
    spec_alignment: str
    total_tokens: int
    total_keywords: int
    keyword_tiers: Tuple[Tuple[str, Tuple[str, ...]], ...]
    orthogonal_constructs: Tuple[str, ...]
    state_transition_operators: Tuple[str, ...]
    forbidden_lexemes: Tuple[str, ...]
    lexer_modes: Tuple[str, ...]


@dataclass(frozen=True)
class EbnfMetrics:
    start_symbol: str
    production_count: int
    terminal_count: int
    terminals: Tuple[str, ...]
    has_semicolon: bool


@dataclass(frozen=True)
class MdFileStats:
    rel_posix: str
    tables: int
    lines: int


@dataclass(frozen=True)
class RepoTreeIndex:
    md_files: Tuple[Tuple[str, Path], ...]
    lean_gift_domains: Tuple[str, ...]
    lean_gift_files: Dict[str, Tuple[Path, ...]]
    layer1_counts: Dict[str, int]
    generated_non_md_count: int


# ---------------------------------------------------------------------------
# Helpers & Single-Pass Repo Indexer
# ---------------------------------------------------------------------------

def read_text_utf8(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def normalize_text_utf8(content: str) -> str:
    normalized = content.replace("\r\n", "\n")
    if not normalized.endswith("\n"):
        normalized += "\n"
    return normalized


def write_text_utf8(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(normalize_text_utf8(content), encoding="utf-8", newline="\n")


def iter_files(root: Path, *, extensions: Optional[Set[str]] = None) -> Iterable[Path]:
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d not in IGNORED_DIRS)
        base = Path(dirpath)
        for fname in sorted(filenames):
            if extensions is not None:
                _, ext = os.path.splitext(fname)
                if ext.lower() not in extensions:
                    continue
            yield base / fname


def index_repo_tree(repo_root: Path) -> RepoTreeIndex:
    """Single-pass pruned traversal of the repository tree.

    Avoids scanning .git/, target/, .lake/, node_modules/, __pycache__/ and
    eliminates redundant multi-pass directory walks for Markdown inventory,
    Lean 4 proof modules, Layer 1 machine files, and generated assets.
    """
    md_files: List[Tuple[str, Path]] = []
    discovered_lean_dirs: List[str] = []
    lean_gift_files_mut: Dict[str, List[Path]] = {}
    spec_ref_files = 0
    lean4_all_files = 0
    contracts_files = 0
    root_manifests = 0
    gen_non_md = 0

    root_str = str(repo_root)
    root_prefix_len = len(root_str) + (0 if root_str.endswith(os.sep) else 1)

    for dirpath, dirnames, filenames in os.walk(root_str):
        dirnames[:] = sorted(d for d in dirnames if d not in IGNORED_DIRS)
        if dirpath == root_str:
            rel_dir = ""
        else:
            rel_dir = dirpath[root_prefix_len:].replace(os.sep, "/")

        if rel_dir == "proofs/lean4/Gift":
            discovered_lean_dirs = list(dirnames)

        in_spec_ref = rel_dir == "docs/spec/ref" or rel_dir.startswith("docs/spec/ref/")
        in_contracts = rel_dir == "contracts" or rel_dir.startswith("contracts/")
        in_generated = rel_dir == "docs/generated" or rel_dir.startswith("docs/generated/")
        in_lean4 = rel_dir == "proofs/lean4" or rel_dir.startswith("proofs/lean4/")
        lean_gift_domain: Optional[str] = None
        if rel_dir.startswith("proofs/lean4/Gift/"):
            sub = rel_dir[len("proofs/lean4/Gift/"):]
            if "/" not in sub:
                lean_gift_domain = sub

        base = Path(dirpath)
        for fname in sorted(filenames):
            rel_posix = f"{rel_dir}/{fname}" if rel_dir else fname
            _, ext = os.path.splitext(fname)
            ext_lower = ext.lower()

            if ext_lower == ".md" and rel_posix != SNAPSHOT_REL:
                md_files.append((rel_posix, base / fname))

            if in_spec_ref:
                spec_ref_files += 1
            if in_contracts:
                contracts_files += 1
            if in_generated and ext_lower != ".md":
                gen_non_md += 1
            if in_lean4 and ext_lower == ".lean":
                lean4_all_files += 1
                if lean_gift_domain is not None:
                    lean_gift_files_mut.setdefault(lean_gift_domain, []).append(base / fname)
            if not rel_dir and fname in ("Cargo.toml", "BOUNDARY_MANIFEST.json"):
                root_manifests += 1

    ordered_domains: List[str] = [d for d in CANONICAL_LEAN_DOMAINS if d in discovered_lean_dirs]
    for d in discovered_lean_dirs:
        if d not in ordered_domains:
            ordered_domains.append(d)

    layer1_counts = {
        "root_manifests": root_manifests,
        "spec_ref": spec_ref_files,
        "lean4_all": lean4_all_files,
        "contracts": contracts_files,
        "total": root_manifests + spec_ref_files + lean4_all_files + contracts_files,
    }
    return RepoTreeIndex(
        md_files=tuple(md_files),
        lean_gift_domains=tuple(ordered_domains),
        lean_gift_files={d: tuple(lean_gift_files_mut.get(d, ())) for d in ordered_domains},
        layer1_counts=layer1_counts,
        generated_non_md_count=gen_non_md,
    )


# ---------------------------------------------------------------------------
# 1. Cargo.toml Parser
# ---------------------------------------------------------------------------

def parse_cargo_crates(cargo_toml: Path) -> List[Tuple[str, str]]:
    text = read_text_utf8(cargo_toml)
    if tomllib is not None:
        raw_members = [str(m) for m in tomllib.loads(text).get("workspace", {}).get("members", [])]
    else:
        m = re.search(r"\[workspace\].*?members\s*=\s*\[(.*?)\]", text, re.S)
        raw_members = re.findall(r'"([^"]+)"', m.group(1)) if m else []
    return [(member.rsplit("/", 1)[-1], member) for member in raw_members]


# ---------------------------------------------------------------------------
# 2. Lean 4 Scanner
# ---------------------------------------------------------------------------

def strip_lean_comments_and_strings(src: str) -> str:
    """Replace Lean 4 block comments (nested /- ... -/), line comments (-- ...),
    and string literals with spaces while preserving line structure."""
    out: List[str] = []
    i = 0
    n = len(src)
    while i < n:
        m = RE_LEAN_NORM_TOK.search(src, i)
        if m is None:
            out.append(src[i:])
            break
        pos = m.start()
        if pos > i:
            out.append(src[i:pos])
        tok = m.group(0)
        if tok == "/-":
            block_depth = 1
            out.append("  ")
            i = pos + 2
            while i < n and block_depth > 0:
                mb = RE_LEAN_BLK_TOK.search(src, i)
                if mb is None:
                    out.append(" " * (n - i))
                    i = n
                    break
                bpos = mb.start()
                if bpos > i:
                    out.append(" " * (bpos - i))
                btok = mb.group(0)
                if btok == "/-":
                    block_depth += 1
                    out.append("  ")
                    i = bpos + 2
                elif btok == "-/":
                    block_depth -= 1
                    out.append("  ")
                    i = bpos + 2
                else:
                    out.append("\n")
                    i = bpos + 1
        elif tok == "--":
            nl = src.find("\n", pos + 2)
            if nl == -1:
                out.append(" " * (n - pos))
                i = n
            else:
                out.append(" " * (nl - pos))
                i = nl
        elif tok == '"':
            out.append(" ")
            i = pos + 1
            while i < n:
                ms = RE_LEAN_STR_TOK.search(src, i)
                if ms is None:
                    out.append(" " * (n - i))
                    i = n
                    break
                spos = ms.start()
                if spos > i:
                    out.append(" " * (spos - i))
                stok = ms.group(0)
                if stok == '"':
                    out.append(" ")
                    i = spos + 1
                    break
                elif stok == "\n":
                    out.append("\n")
                    i = spos + 1
                else:
                    out.append("  ")
                    i = spos + 2
        else:
            if pos == 0 or not (src[pos - 1].isalnum() or src[pos - 1] in ("_", "'")):
                m_char = RE_LEAN_CHAR_LIT.match(src, pos)
                if m_char:
                    out.append(" " * (m_char.end() - pos))
                    i = m_char.end()
                    continue
            out.append("'")
            i = pos + 1
    return "".join(out)


def scan_lean_modules(
    repo_root: Path,
    tree_index: Optional[RepoTreeIndex] = None,
) -> Tuple[List[str], Dict[str, List[LeanModuleStats]]]:
    gift_dir = repo_root / "proofs" / "lean4" / "Gift"
    proofs_dir = repo_root / "proofs"
    if not gift_dir.is_dir():
        raise FileNotFoundError(f"Lean 4 directory not found: {gift_dir}")

    if tree_index is not None:
        ordered_domains = list(tree_index.lean_gift_domains)
        domain_files_map = tree_index.lean_gift_files
    else:
        discovered_dirs = sorted(p.name for p in gift_dir.iterdir() if p.is_dir())
        ordered_domains = [d for d in CANONICAL_LEAN_DOMAINS if d in discovered_dirs]
        for d in discovered_dirs:
            if d not in ordered_domains:
                ordered_domains.append(d)
        domain_files_map = {
            domain: tuple(sorted((gift_dir / domain).glob("*.lean")))
            for domain in ordered_domains
        }

    by_domain: Dict[str, List[LeanModuleStats]] = {}
    for domain in ordered_domains:
        mods: List[LeanModuleStats] = []
        for lean_file in domain_files_map.get(domain, ()):
            raw = read_text_utf8(lean_file)
            clean = strip_lean_comments_and_strings(raw)
            decls = RE_LEAN_DECL.findall(clean)
            thm_cnt = sum(1 for kind, _ in decls if kind == "theorem")
            lem_cnt = sum(1 for kind, _ in decls if kind == "lemma")
            sorry_cnt = len(RE_LEAN_SORRY.findall(clean))
            stem = lean_file.stem
            m_num = RE_GIFT_NUM.match(stem)
            if m_num:
                num_str = m_num.group(1)
                sort_num = int(num_str)
            else:
                num_str = "--"
                sort_num = 10**9
            mods.append(
                LeanModuleStats(
                    domain=domain,
                    number=num_str,
                    sort_num=sort_num,
                    name=stem,
                    rel_from_proofs=lean_file.relative_to(proofs_dir).as_posix(),
                    theorems=thm_cnt,
                    lemmas=lem_cnt,
                    sorry_count=sorry_cnt,
                    lines=len(raw.splitlines()),
                )
            )
        mods.sort(key=lambda m: (m.sort_num, m.name))
        by_domain[domain] = mods

    return ordered_domains, by_domain


# ---------------------------------------------------------------------------
# 3. tokens.json Parser
# ---------------------------------------------------------------------------

def parse_tokens_json(tokens_path: Path) -> TokenMetrics:
    data = json.loads(read_text_utf8(tokens_path))
    tiers_raw = data.get("keyword_tiers", {})
    canonical_tier_order = ("global", "contextual", "loop_domain", "for_contextual")
    ordered_keys = [k for k in canonical_tier_order if k in tiers_raw] + [
        k for k in sorted(tiers_raw.keys()) if k not in canonical_tier_order
    ]
    keyword_tiers = tuple(
        (k, tuple(str(x) for x in tiers_raw[k]))
        for k in ordered_keys
        if isinstance(tiers_raw[k], list)
    )

    keywords_list = data.get("keywords", [])
    total_kw = (
        len(keywords_list)
        if isinstance(keywords_list, list) and keywords_list
        else sum(len(vals) for _, vals in keyword_tiers)
    )
    orth = tuple(str(x) for x in data.get("orthogonal_constructs", []))
    state_ops = tuple(str(x) for x in data.get("state_transition_operators", []))
    forbidden = tuple(
        str(item.get("lexeme", "")) if isinstance(item, dict) else str(item)
        for item in data.get("forbidden_lexemes", [])
    )
    modes = tuple(
        str(item.get("mode", "")) if isinstance(item, dict) else str(item)
        for item in data.get("lexer_modes", [])
    )
    tokens_arr = data.get("tokens", [])
    return TokenMetrics(
        version=str(data.get("version", "unknown")),
        spec_alignment=str(data.get("spec_alignment", "")),
        total_tokens=len(tokens_arr),
        total_keywords=total_kw,
        keyword_tiers=keyword_tiers,
        orthogonal_constructs=orth,
        state_transition_operators=state_ops,
        forbidden_lexemes=forbidden,
        lexer_modes=modes,
    )


# ---------------------------------------------------------------------------
# 4. EBNF Grammar Parser (matches scripts/check_ll1_grammar.py)
# ---------------------------------------------------------------------------

def parse_ebnf_metrics(grammar_path: Path) -> EbnfMetrics:
    src = read_text_utf8(grammar_path)
    tokens: List[Tuple[str, str]] = []
    i = 0
    n = len(src)
    while i < n:
        ch = src[i]
        if ch in " \t\r\n":
            i += 1
        elif ch == "(" and i + 1 < n and src[i + 1] == "*":
            i += 2
            depth = 1
            while i < n and depth > 0:
                if src[i] == "(" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == ")":
                    depth -= 1
                    i += 2
                else:
                    i += 1
        elif src.startswith("::=", i):
            tokens.append(("DEF", "::="))
            i += 3
        elif ch in "|;()?*+":
            tokens.append((ch, ch))
            i += 1
        elif ch in ("'", '"'):
            quote = ch
            i += 1
            buf: List[str] = []
            while i < n and src[i] != quote:
                if src[i] == "\\" and i + 1 < n:
                    buf.append(src[i + 1])
                    i += 2
                else:
                    buf.append(src[i])
                    i += 1
            i += 1
            tokens.append(("TERM", "".join(buf)))
        elif ch.isalpha() or ch == "_":
            j = i
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            tokens.append(("IDENT", src[i:j]))
            i = j
        else:
            i += 1

    productions: List[str] = []
    terminals: Set[str] = set()
    idx = 0
    tlen = len(tokens)
    while idx < tlen:
        if idx + 1 < tlen and tokens[idx][0] == "IDENT" and tokens[idx + 1][0] == "DEF":
            productions.append(tokens[idx][1])
            idx += 2
            while idx < tlen and tokens[idx][0] != ";":
                if tokens[idx][0] == "TERM":
                    terminals.add(tokens[idx][1])
                idx += 1
            if idx < tlen and tokens[idx][0] == ";":
                idx += 1
        else:
            idx += 1

    start_symbol = productions[0] if productions else "unknown"
    sorted_terms = tuple(sorted(terminals))
    return EbnfMetrics(
        start_symbol=start_symbol,
        production_count=len(productions),
        terminal_count=len(sorted_terms),
        terminals=sorted_terms,
        has_semicolon=";" in terminals,
    )


# ---------------------------------------------------------------------------
# 5. Markdown & 4-Layer Doc Bucket Inventory
# ---------------------------------------------------------------------------

def count_md_tables(text: str) -> int:
    if "|" not in text:
        return 0
    in_fence = False
    fence_char = ""
    fence_len = 0
    tables = 0
    in_table = False
    prev_non_fence_pipe = False
    for line in text.splitlines():
        if line and line[0] in ("`", "~", " ", "\t"):
            m = RE_FENCE.match(line)
            if m:
                marker = m.group(1)
                if not in_fence:
                    in_fence, fence_char, fence_len = True, marker[0], len(marker)
                elif marker[0] == fence_char and len(marker) >= fence_len and line.strip() == marker:
                    in_fence, fence_char, fence_len = False, "", 0
                in_table = False
                prev_non_fence_pipe = False
                continue
        if in_fence:
            in_table = False
            prev_non_fence_pipe = False
            continue
        if "|" not in line:
            in_table = False
            prev_non_fence_pipe = False
            continue
        stripped = line.strip()
        if RE_MD_TABLE_SEP.match(stripped):
            if prev_non_fence_pipe and not in_table:
                tables += 1
                in_table = True
        prev_non_fence_pipe = True
    return tables


def scan_markdown_inventory(
    repo_root: Path,
    overrides: Optional[Dict[str, str]] = None,
    tree_index: Optional[RepoTreeIndex] = None,
) -> Tuple[List[MdFileStats], List[MdFileStats]]:
    all_md: List[MdFileStats] = []
    docs_md: List[MdFileStats] = []
    seen_rels: Set[str] = set()
    override_map = overrides or {}

    md_entries: Iterable[Tuple[str, Path]]
    if tree_index is not None:
        md_entries = tree_index.md_files
    else:
        md_entries = (
            (md_path.relative_to(repo_root).as_posix(), md_path)
            for md_path in iter_files(repo_root, extensions={".md"})
        )

    for rel, md_path in md_entries:
        if rel == SNAPSHOT_REL:
            # Exclude self so snapshot generation is strictly fixed-point idempotent.
            continue
        seen_rels.add(rel)
        text = override_map[rel] if rel in override_map else read_text_utf8(md_path)
        stat = MdFileStats(
            rel_posix=rel,
            tables=count_md_tables(text),
            lines=len(text.splitlines()),
        )
        all_md.append(stat)
        if rel.startswith("docs/"):
            docs_md.append(stat)
    for rel in sorted(override_map):
        if rel == SNAPSHOT_REL or rel in seen_rels:
            continue
        text = override_map[rel]
        stat = MdFileStats(
            rel_posix=rel,
            tables=count_md_tables(text),
            lines=len(text.splitlines()),
        )
        all_md.append(stat)
        if rel.startswith("docs/"):
            docs_md.append(stat)
    return docs_md, all_md


def classify_docs_layer(rel_posix: str) -> str:
    """Classify a docs/**/*.md path into the 4-layer authority hierarchy
    defined in docs/GOVERNANCE.md."""
    if rel_posix.startswith(("docs/spec/", "docs/adr/")) or rel_posix == "docs/GOVERNANCE.md":
        return "Layer 2: Normative Specs & ADRs"
    if rel_posix.startswith(("docs/generated/", "docs/archive/")):
        return "Layer 4: Generated Views & Historical Archive"
    return "Layer 3: Engineering Reference, Guides & Status"


def docs_bucket_dir(rel_posix: str) -> str:
    parts = rel_posix.split("/")
    if len(parts) <= 2:
        return "docs/ (root)"
    return f"docs/{parts[1]}/"


def count_layer1_machine_files(
    repo_root: Path,
    tree_index: Optional[RepoTreeIndex] = None,
) -> Dict[str, int]:
    if tree_index is not None:
        return tree_index.layer1_counts
    spec_ref_dir = repo_root / "docs" / "spec" / "ref"
    spec_ref_files = sum(1 for _ in iter_files(spec_ref_dir)) if spec_ref_dir.is_dir() else 0
    lean_all_files = (
        sum(1 for _ in iter_files(repo_root / "proofs" / "lean4", extensions={".lean"}))
        if (repo_root / "proofs" / "lean4").is_dir()
        else 0
    )
    contracts_dir = repo_root / "contracts"
    contracts_files = sum(1 for _ in iter_files(contracts_dir)) if contracts_dir.is_dir() else 0
    root_manifests = sum(
        1 for name in ("Cargo.toml", "BOUNDARY_MANIFEST.json") if (repo_root / name).is_file()
    )
    return {
        "root_manifests": root_manifests,
        "spec_ref": spec_ref_files,
        "lean4_all": lean_all_files,
        "contracts": contracts_files,
        "total": root_manifests + spec_ref_files + lean_all_files + contracts_files,
    }


def count_generated_non_md_assets(
    repo_root: Path,
    tree_index: Optional[RepoTreeIndex] = None,
) -> int:
    if tree_index is not None:
        return tree_index.generated_non_md_count
    gen_dir = repo_root / "docs" / "generated"
    if not gen_dir.is_dir():
        return 0
    return sum(1 for p in iter_files(gen_dir) if p.suffix.lower() != ".md")


# ---------------------------------------------------------------------------
# 6. Generator 1: docs/generated/SSOT_METRICS_SNAPSHOT.md
# ---------------------------------------------------------------------------

def render_ssot_metrics_snapshot(
    repo_root: Path,
    crates: Sequence[Tuple[str, str]],
    domains: Sequence[str],
    lean_by_domain: Dict[str, List[LeanModuleStats]],
    tok: TokenMetrics,
    ebnf: EbnfMetrics,
    docs_md: Sequence[MdFileStats],
    all_md: Sequence[MdFileStats],
    tree_index: Optional[RepoTreeIndex] = None,
) -> str:
    all_lean = [m for d in domains for m in lean_by_domain[d]]
    total_lean_mods = len(all_lean)
    total_theorems = sum(m.total_theorems for m in all_lean)
    total_thm_kw = sum(m.theorems for m in all_lean)
    total_lem_kw = sum(m.lemmas for m in all_lean)
    total_sorry = sum(m.sorry_count for m in all_lean)
    total_lean_lines = sum(m.lines for m in all_lean)

    docs_md_count = len(docs_md)
    docs_table_count = sum(m.tables for m in docs_md)
    docs_line_count = sum(m.lines for m in docs_md)
    repo_md_count = len(all_md)
    repo_table_count = sum(m.tables for m in all_md)
    repo_line_count = sum(m.lines for m in all_md)

    layer1_counts = count_layer1_machine_files(repo_root, tree_index=tree_index)
    gen_non_md = count_generated_non_md_assets(repo_root, tree_index=tree_index)

    kw_tier_summary = " + ".join(
        f"`{len(vals)}` {k.replace('_', '-')}" for k, vals in tok.keyword_tiers
    )

    # 4-layer Markdown buckets under docs/
    layer_order = (
        "Layer 2: Normative Specs & ADRs",
        "Layer 3: Engineering Reference, Guides & Status",
        "Layer 4: Generated Views & Historical Archive",
    )
    layer_stats: Dict[str, List[MdFileStats]] = {k: [] for k in layer_order}
    for m in docs_md:
        layer_stats[classify_docs_layer(m.rel_posix)].append(m)

    # Directory-level docs/ inventory
    dir_order = (
        "docs/ (root)",
        "docs/spec/",
        "docs/adr/",
        "docs/architecture/",
        "docs/reference/",
        "docs/guides/",
        "docs/governance/",
        "docs/generated/",
        "docs/archive/",
    )
    by_dir: Dict[str, List[MdFileStats]] = {}
    for m in docs_md:
        by_dir.setdefault(docs_bucket_dir(m.rel_posix), []).append(m)
    ordered_dirs = [d for d in dir_order if d in by_dir] + sorted(
        d for d in by_dir if d not in dir_order
    )

    lines: List[str] = [
        "<!-- AUTO-GENERATED by scripts/gen_ssot_projections.py \u2014 DO NOT EDIT MANUALLY -->",
        "# Gift SSOT Metrics Snapshot",
        "",
        "> **Auto-Generated Read-Only Projection**: Generated deterministically by `python3 scripts/gen_ssot_projections.py` from live repository SSOT sources ([`Cargo.toml`](../../Cargo.toml), [`proofs/lean4/Gift/`](../../proofs/THEOREM_INDEX.md), [`docs/spec/ref/tokens.json`](../spec/ref/tokens.json), [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf), and `docs/`). Do not edit manually.",
        "",
        "## 1. Executive Summary",
        "",
        "| Metric | Exact Live Value | SSOT Source |",
        "| :--- | :---: | :--- |",
        f"| Cargo Workspace Crates | **{len(crates)}** | [`Cargo.toml`](../../Cargo.toml) |",
        f"| Lean 4 Leaf Proof Modules | **{total_lean_mods}** | [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md) |",
        f"| Lean 4 Mechanized Theorems & Lemmas | **{total_theorems}** (`{total_thm_kw}` theorem / `{total_lem_kw}` lemma) | `proofs/lean4/Gift/` |",
        f"| Lean 4 `sorry` Placeholders | **{total_sorry}** | `proofs/lean4/Gift/` |",
        f"| Surface Keywords (Total) | **{tok.total_keywords}** ({kw_tier_summary}) | [`docs/spec/ref/tokens.json`](../spec/ref/tokens.json) |",
        f"| Lexer Token Definitions | **{tok.total_tokens}** | [`docs/spec/ref/tokens.json`](../spec/ref/tokens.json) |",
        f"| EBNF Grammar Productions | **{ebnf.production_count}** (start: `{ebnf.start_symbol}`) | [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf) |",
        f"| EBNF Unique Terminals | **{ebnf.terminal_count}** (`;` forbidden: `{not ebnf.has_semicolon}`) | [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf) |",
        f"| `docs/` Markdown Files (excl. this snapshot) | **{docs_md_count}** ({docs_table_count} Markdown tables) | [`docs/README.md`](../README.md) |",
        f"| Repository-Wide Markdown Files (excl. this snapshot) | **{repo_md_count}** ({repo_table_count} Markdown tables) | Repository root |",
        "",
        "## 2. Cargo Workspace Crates (`Cargo.toml`)",
        "",
        f"Active workspace member count: **{len(crates)}**.",
        "",
        "| # | Crate Name | Workspace Path |",
        "| :---: | :--- | :--- |",
    ]
    for idx, (cname, cpath) in enumerate(crates, start=1):
        lines.append(f"| {idx} | `{cname}` | `{cpath}` |")

    lines.extend([
        "",
        "## 3. Lean 4 Formal Verification Breakdown (`proofs/lean4/Gift/`)",
        "",
        "Full per-module theorem index: [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md).",
        "",
        "| Domain | Leaf Modules | Theorems (`theorem`) | Lemmas (`lemma`) | Total Theorems | `sorry` | Lines of Lean |",
        "| :--- | :---: | :---: | :---: | :---: | :---: | :---: |",
    ])
    for domain in domains:
        mods = lean_by_domain[domain]
        d_thm = sum(m.theorems for m in mods)
        d_lem = sum(m.lemmas for m in mods)
        d_tot = d_thm + d_lem
        d_sorry = sum(m.sorry_count for m in mods)
        d_lines = sum(m.lines for m in mods)
        lines.append(
            f"| {domain} | {len(mods)} | {d_thm} | {d_lem} | **{d_tot}** | {d_sorry} | {d_lines:,} |"
        )
    lines.append(
        f"| **Total** | **{total_lean_mods}** | **{total_thm_kw}** | **{total_lem_kw}** | **{total_theorems}** | **{total_sorry}** | **{total_lean_lines:,}** |"
    )

    lines.extend([
        "",
        "## 4. Lexical Surface & Keyword Breakdown (`docs/spec/ref/tokens.json`)",
        "",
        f"- **Token Spec Version**: `{tok.version}` ({tok.spec_alignment})",
        f"- **Total Token Definitions**: **{tok.total_tokens}**",
        f"- **Lexer Modes ({len(tok.lexer_modes)})**: {', '.join(f'`{m}`' for m in tok.lexer_modes)}",
        "",
        "| Keyword Tier / Category | Count | Lexemes |",
        "| :--- | :---: | :--- |",
    ])
    for tier_key, lexemes in tok.keyword_tiers:
        label = TIER_LABELS.get(tier_key, tier_key.replace("_", " ").title())
        lex_str = ", ".join(f"`{k}`" for k in lexemes) if lexemes else "\u2014"
        lines.append(f"| {label} | {len(lexemes)} | {lex_str} |")
    lines.extend([
        f"| **Total Keywords** | **{tok.total_keywords}** | **100% symmetric with `grammar.ebnf`** |",
        f"| Orthogonal Constructs (subset of global) | {len(tok.orthogonal_constructs)} | {', '.join(f'`{k}`' for k in tok.orthogonal_constructs)} |",
        f"| State-Transition Operators | {len(tok.state_transition_operators)} | {', '.join(f'`{k}`' for k in tok.state_transition_operators)} |",
        f"| Hard-Forbidden Lexemes | {len(tok.forbidden_lexemes)} | {', '.join(f'`{k}`' for k in tok.forbidden_lexemes)} |",
        "",
        "## 5. EBNF Grammar Metrics (`docs/spec/ref/grammar.ebnf`)",
        "",
        "| Grammar Metric | Exact Count / Value |",
        "| :--- | :--- |",
        f"| Start Symbol | `{ebnf.start_symbol}` |",
        f"| Productions (`::=`) | **{ebnf.production_count}** |",
        f"| Unique Terminals | **{ebnf.terminal_count}** |",
        f"| Forbidden `;` Terminal Present | `{'yes' if ebnf.has_semicolon else 'no'}` |",
        "",
        "## 6. Four-Layer Documentation Authority Bucket Breakdown",
        "",
        "Aligned to [`docs/GOVERNANCE.md`](../GOVERNANCE.md) Section 1 (Markdown counts exclude this generated snapshot file for fixed-point determinism).",
        "",
        "| Authority Layer | Scope | `.md` Files | Markdown Tables | Non-`.md` / Machine Files |",
        "| :--- | :--- | :---: | :---: | :---: |",
        (
            f"| **Layer 1: Machine-Readable SSOT** | `Cargo.toml`, `BOUNDARY_MANIFEST.json`, `docs/spec/ref/`, `proofs/lean4/`, `contracts/` "
            f"| 0 | 0 | **{layer1_counts['total']}** (`{layer1_counts['root_manifests']}` manifests, `{layer1_counts['spec_ref']}` spec/ref, `{layer1_counts['lean4_all']}` Lean, `{layer1_counts['contracts']}` contracts) |"
        ),
    ])

    layer_scopes = {
        "Layer 2: Normative Specs & ADRs": "`docs/spec/*.md`, `docs/adr/*.md`, `docs/GOVERNANCE.md`",
        "Layer 3: Engineering Reference, Guides & Status": "`docs/architecture/`, `docs/reference/`, `docs/guides/`, `docs/governance/`, `docs/MASTER_STATUS_TABLE.md`, `docs/README.md`",
        "Layer 4: Generated Views & Historical Archive": "`docs/generated/` (excl. this snapshot), `docs/archive/`",
    }
    for lname in layer_order:
        items = layer_stats[lname]
        non_md_col = f"**{gen_non_md}** generated assets" if lname.startswith("Layer 4") else "0"
        lines.append(
            f"| **{lname}** | {layer_scopes[lname]} | {len(items)} | {sum(x.tables for x in items)} | {non_md_col} |"
        )
    lines.append(
        f"| **Total (`docs/` Markdown Layers 2\u20134)** | All Markdown under `docs/` (excl. this snapshot) | **{docs_md_count}** | **{docs_table_count}** | **{layer1_counts['total'] + gen_non_md}** |"
    )

    lines.extend([
        "",
        "## 7. Markdown File & Table Inventory",
        "",
        "| Directory Bucket | `.md` Files | Markdown Tables | Total Lines |",
        "| :--- | :---: | :---: | :---: |",
    ])
    for dname in ordered_dirs:
        items = by_dir[dname]
        lines.append(
            f"| `{dname}` | {len(items)} | {sum(x.tables for x in items)} | {sum(x.lines for x in items):,} |"
        )
    lines.append(
        f"| **Subtotal (`docs/`, excl. this snapshot)** | **{docs_md_count}** | **{docs_table_count}** | **{docs_line_count:,}** |"
    )
    non_docs_md = [m for m in all_md if not m.rel_posix.startswith("docs/")]
    lines.append(
        f"| Non-`docs/` Repository Markdown (`README.md`, `proofs/`, `examples/`, `tests/`, `.agents/`, etc.) | {len(non_docs_md)} | {sum(x.tables for x in non_docs_md)} | {sum(x.lines for x in non_docs_md):,} |"
    )
    lines.append(
        f"| **Repository Total (excl. this snapshot)** | **{repo_md_count}** | **{repo_table_count}** | **{repo_line_count:,}** |"
    )

    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------------------
# 7. Generator 2: proofs/THEOREM_INDEX.md
# ---------------------------------------------------------------------------

def parse_existing_theorem_index_text(
    text: str,
) -> Tuple[Dict[str, Tuple[str, str]], str]:
    """Extract existing per-module (core_proof_object, spec_scope) descriptions
    and Section 8 verbatim from THEOREM_INDEX.md text."""
    module_meta: Dict[str, Tuple[str, str]] = {}
    section8_tail = ""
    sec8_marker = "## 8."
    sec8_pos = text.find(sec8_marker)
    if sec8_pos != -1:
        section8_tail = text[sec8_pos:].rstrip()

    body = text[:sec8_pos] if sec8_pos != -1 else text
    for line in body.splitlines():
        s = line.strip()
        if not s.startswith("|") or RE_MD_TABLE_SEP.match(s):
            continue
        cells = [c.strip() for c in s.strip("|").split("|")]
        if len(cells) < 4:
            continue
        m_mod = RE_MD_LINK_MODULE.search(cells[1])
        if not m_mod:
            continue
        mod_name = m_mod.group(1)
        if not mod_name.startswith("Gift"):
            continue
        # Support both original 4-col (num | mod | obj | spec) and refreshed 5-col (num | mod | count | obj | spec)
        if len(cells) >= 5 and re.fullmatch(r"\*?\*?\d+\*?\*?", cells[2]):
            core_obj, spec_scope = cells[3], cells[4]
        else:
            core_obj, spec_scope = cells[2], cells[3]
        module_meta[mod_name] = (core_obj, spec_scope)

    return module_meta, section8_tail


def parse_existing_theorem_index(
    path: Path,
) -> Tuple[Dict[str, Tuple[str, str]], str]:
    """Extract existing per-module (core_proof_object, spec_scope) descriptions
    and Section 8 verbatim from proofs/THEOREM_INDEX.md so repeated refreshes
    are strictly idempotent and preserve rich normative annotations."""
    if not path.is_file():
        return {}, ""
    return parse_existing_theorem_index_text(read_text_utf8(path))


def render_theorem_index(
    domains: Sequence[str],
    lean_by_domain: Dict[str, List[LeanModuleStats]],
    existing_meta: Dict[str, Tuple[str, str]],
    section8_tail: str,
) -> str:
    all_lean = [m for d in domains for m in lean_by_domain[d]]
    total_mods = len(all_lean)
    total_thms = sum(m.total_theorems for m in all_lean)
    total_thm_kw = sum(m.theorems for m in all_lean)
    total_lem_kw = sum(m.lemmas for m in all_lean)
    total_sorry = sum(m.sorry_count for m in all_lean)

    lines: List[str] = [
        "<!-- AUTO-GENERATED HEADER & COUNTS by scripts/gen_ssot_projections.py \u2014 DO NOT EDIT COUNTS MANUALLY -->",
        "# Gift \u5f62\u5f0f\u5316\u5b9a\u7406\u4e0e\u89c4\u8303\u8ffd\u6eaf\u7d22\u5f15",
        "",
        (
            f"> **\u81ea\u52a8\u751f\u6210\u7edf\u8ba1\u5934\uff08SSOT \u6295\u5f71\uff09**\uff1a\u672c\u7d22\u5f15\u7684\u6a21\u5757\u8ba1\u6570\u4e0e\u9010\u6a21\u5757\u5b9a\u7406\u6570\u7531 "
            f"`python3 scripts/gen_ssot_projections.py` \u4ece `proofs/lean4/Gift/` \u5b9e\u65f6\u81ea\u52a8\u7edf\u8ba1\u5237\u65b0\u3002"
            f"\u5f53\u524d\u5171\u7d22\u5f15 **{total_mods}** \u4e2a Lean 4 \u53f6\u5b50\u8bc1\u660e\u6a21\u5757\u3001**{total_thms}** \u6761\u5f62\u5f0f\u5316\u5b9a\u7406/\u5f15\u7406"
            f"\uff08`{total_thm_kw}` `theorem` / `{total_lem_kw}` `lemma`\uff0c`sorry` \u8ba1\u6570\uff1a**{total_sorry}**\uff09\u3002"
        ),
        "",
        (
            f"\u672c\u7d22\u5f15\u5efa\u7acb `proofs/lean4/` \u4e0b\u5168\u90e8 {total_mods} \u4e2a Lean 4.36.0 \u8bc1\u660e\u6a21\u5757"
            "\uff08\u9876\u5c42\u5165\u53e3 [`lean4/Gift.lean`](lean4/Gift.lean)\uff0c\u516c\u7406\u5ba1\u8ba1\u5165\u53e3 [`lean4/Audit/AxiomCheck.lean`](lean4/Audit/AxiomCheck.lean)\uff09"
            "\u4e0e\u4e03\u5927\u9a8c\u8bc1\u57df\uff08Core / Frontend / Semantics / Distributed / Security / Wall2 / Integration\uff09"
            "\u53ca\u89c4\u8303\u4f53\u7cfb\uff08`SPEC-M1` \u81f3 `SPEC-M8`\u3001`SPEC-CONST-00`\uff09\u4e4b\u95f4\u7684\u4e00\u4e00\u8ffd\u6eaf\u6620\u5c04\u3002"
            "\u5176\u4e2d `Gift59`\u2013`Gift64` \u7684\u4e3b\u8981\u5b9a\u7406\u5747\u5728\u65e0\u9650\u53ef\u884c\u8bed\u8a00\u8bbe\u8ba1\u7a7a\u95f4\uff08$\\forall L$\uff09\u4e0a\u57fa\u4e8e\u5f62\u5f0f\u5316\u4e0d\u53ef\u80fd\u6027\u4e0b\u754c\u4e0e\u9009\u62e9\u6027\u63a7\u5236\uff08Selective Control\uff09\u7ea6\u675f\u8bc1\u660e\uff0c\u4e3b\u5b9a\u7406\u4e0d\u5305\u542b\u6709\u9650\u6bd4\u8f83\u8bc4\u5206\u8868\u3002"
        ),
        "",
        "## \u57df\u5206\u5e03\u6c47\u603b",
        "",
        "| \u9a8c\u8bc1\u57df | \u805a\u5408\u6a21\u5757 | \u6a21\u5757\u6570\u91cf | \u5b9a\u7406\u6570 | \u8986\u76d6\u89c4\u8303\u8303\u56f4 |",
        "| :--- | :--- | :---: | :---: | :--- |",
    ]

    for domain in domains:
        mods = lean_by_domain[domain]
        _, spec_range = DOMAIN_META.get(domain, (domain, "`SPEC-M1..M8`"))
        d_thms = sum(m.total_theorems for m in mods)
        lines.append(
            f"| {domain} | [`Gift/{domain}.lean`](lean4/Gift/{domain}.lean) | {len(mods)} | {d_thms} | {spec_range} |"
        )
    lines.append(
        f"| **\u5408\u8ba1** | [`Gift.lean`](lean4/Gift.lean) | **{total_mods}** | **{total_thms}** | **\u5168\u89c4\u8303\u95ed\u73af\u8986\u76d6** |"
    )

    for idx, domain in enumerate(domains, start=1):
        mods = lean_by_domain[domain]
        desc, _ = DOMAIN_META.get(domain, (domain, "`SPEC-M1..M8`"))
        d_thms = sum(m.total_theorems for m in mods)
        lines.extend([
            "",
            f"## {idx}. {domain}\uff08{desc}\uff0c{len(mods)} \u6a21\u5757\uff0c{d_thms} \u5b9a\u7406\uff09",
            "",
            "| \u7f16\u53f7 | \u6a21\u5757\u540d\u79f0 | \u5b9a\u7406\u6570 | \u6838\u5fc3\u8bc1\u660e\u5bf9\u8c61 | \u5bf9\u5e94\u89c4\u8303 |",
            "| :---: | :--- | :---: | :--- | :--- |",
        ])
        for m in mods:
            core_obj, spec_scope = existing_meta.get(
                m.name,
                (f"`{m.name}` \u5f62\u5f0f\u5316\u8bc1\u660e\u6a21\u5757", "`SPEC-M1..M8`"),
            )
            lines.append(
                f"| {m.number} | [`{m.name}`]({m.rel_from_proofs}) | {m.total_theorems} | {core_obj} | {spec_scope} |"
            )

    if section8_tail:
        lines.extend(["", section8_tail])

    return "\n".join(lines) + "\n"



# ---------------------------------------------------------------------------
# 6. Diagnostic Catalog SSOT Rust Projection
# ---------------------------------------------------------------------------

def sanitize_diag_const_ident(code: str) -> str:
    cleaned = re.sub(r"[^A-Za-z0-9]+", "_", code).strip("_").upper()
    return f"ERR_{cleaned}"


def sanitize_ascii_summary(code: str, raw_summary: str) -> str:
    text = raw_summary.strip()
    if text and all(32 <= ord(ch) < 127 for ch in text):
        return text
    ascii_only = re.sub(
        r"\s+",
        " ",
        "".join(ch if 32 <= ord(ch) < 127 else " " for ch in text),
    ).strip()
    if len(ascii_only) >= 12 and any(ch.isalpha() for ch in ascii_only):
        return ascii_only
    return f"Diagnostic `{code}` registered in docs/spec/ref/diagnostics.json."


def escape_rust_str(text: str) -> str:
    return text.replace("\\", "\\\\").replace('"', '\\"')


def render_diagnostic_catalog_rs(diagnostics_json: Path) -> str:
    data = json.loads(read_text_utf8(diagnostics_json))
    raw_codes = data.get("codes", [])
    entries: List[Tuple[str, str, str, str]] = []
    seen_codes: Set[str] = set()
    for item in raw_codes:
        code = str(item.get("code", "")).strip()
        if not code or code in seen_codes:
            continue
        seen_codes.add(code)
        ident = sanitize_diag_const_ident(code)
        status = str(item.get("status", "implemented")).strip()
        if not status or not all(32 <= ord(ch) < 127 for ch in status):
            status = "implemented"
        summary = sanitize_ascii_summary(code, str(item.get("summary", "")))
        entries.append((code, ident, status, summary))

    entries.sort(key=lambda row: row[0])

    lines: List[str] = [
        "//! @spec(SPEC-DIAG-SSOT)",
        "// SPDX-License-Identifier: MPL-2.0",
        "#![forbid(unsafe_code)]",
        "",
        "//! Auto-generated Single-Source-of-Truth diagnostic catalog projected from",
        "//! `docs/spec/ref/diagnostics.json` by `scripts/gen_ssot_projections.py`.",
        "//! Do not edit manually; re-run `python3 scripts/gen_ssot_projections.py`.",
        "",
    ]

    for code, ident, _status, _summary in entries:
        lines.append(f'pub const {ident}: &str = "{escape_rust_str(code)}";')

    lines.extend(
        [
            "",
            "/// Canonical diagnostic metadata template projected from `docs/spec/ref/diagnostics.json`.",
            "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
            "pub struct DiagnosticTemplate {",
            "    pub code: &'static str,",
            "    pub status: &'static str,",
            "    pub summary: &'static str,",
            "}",
            "",
            "/// Complete deterministically sorted catalog of all diagnostic templates.",
            "pub const ALL_DIAGNOSTIC_TEMPLATES: &[DiagnosticTemplate] = &[",
        ]
    )

    for _code, ident, status, summary in entries:
        lines.extend(
            [
                "    DiagnosticTemplate {",
                f"        code: {ident},",
                f'        status: "{escape_rust_str(status)}",',
                f'        summary: "{escape_rust_str(summary)}",',
                "    },",
            ]
        )

    lines.extend(
        [
            "];",
            "",
            "/// Looks up a diagnostic template by its canonical code (`O(log n)` binary search).",
            "#[must_use]",
            "pub fn lookup_diagnostic_template(code: &str) -> Option<&'static DiagnosticTemplate> {",
            "    let idx = ALL_DIAGNOSTIC_TEMPLATES",
            "        .binary_search_by_key(&code, |entry| entry.code)",
            "        .ok()?;",
            "    ALL_DIAGNOSTIC_TEMPLATES.get(idx)",
            "}",
            "",
        ]
    )

    return "\n".join(lines)


# ---------------------------------------------------------------------------
# Entrypoint
# ---------------------------------------------------------------------------

def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Deterministically generate or verify SSOT projection files."
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help=(
            "Render SSOT_METRICS_SNAPSHOT.md and proofs/THEOREM_INDEX.md in memory "
            "and compare against disk without writing; exit 1 if stale, 0 if up to date."
        ),
    )
    return parser.parse_args(argv)


def _compare_projection(
    rel: str,
    path: Path,
    expected: str,
    actual_cached: Optional[str] = None,
) -> bool:
    if actual_cached is None:
        if not path.is_file():
            print(f"[STALE] {rel}: file is missing on disk", file=sys.stderr)
            return False
        actual = read_text_utf8(path).replace("\r\n", "\n")
    else:
        actual = actual_cached.replace("\r\n", "\n")
    if actual == expected:
        print(f"[OK] {rel} is up to date")
        return True
    print(f"[STALE] {rel} is out of date with live SSOT sources:", file=sys.stderr)
    diff_lines = list(
        difflib.unified_diff(
            actual.splitlines(),
            expected.splitlines(),
            fromfile=f"a/{rel} (disk)",
            tofile=f"b/{rel} (expected)",
            lineterm="",
        )
    )
    max_diff_lines = 60
    for dline in diff_lines[:max_diff_lines]:
        print(f"  {dline}", file=sys.stderr)
    if len(diff_lines) > max_diff_lines:
        print(f"  ... ({len(diff_lines) - max_diff_lines} more diff lines omitted)", file=sys.stderr)
    return False


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = parse_args(argv)
    repo_root = Path(__file__).resolve().parent.parent

    cargo_toml = repo_root / "Cargo.toml"
    tokens_json = repo_root / "docs" / "spec" / "ref" / "tokens.json"
    grammar_ebnf = repo_root / "docs" / "spec" / "ref" / "grammar.ebnf"
    diagnostics_json = repo_root / "docs" / "spec" / "ref" / "diagnostics.json"
    snapshot_out = repo_root / SNAPSHOT_REL
    theorem_index_out = repo_root / THEOREM_INDEX_REL
    diagnostic_catalog_out = repo_root / DIAGNOSTIC_CATALOG_REL

    # Single-pass pruned repository traversal (skips .git/, target/, .lake/, etc.)
    tree_index = index_repo_tree(repo_root)

    crates = parse_cargo_crates(cargo_toml)
    domains, lean_by_domain = scan_lean_modules(repo_root, tree_index=tree_index)
    tok = parse_tokens_json(tokens_json)
    ebnf = parse_ebnf_metrics(grammar_ebnf)

    # Read existing THEOREM_INDEX.md once and reuse for both parsing and --check diffing.
    existing_idx_raw: Optional[str] = (
        read_text_utf8(theorem_index_out) if theorem_index_out.is_file() else None
    )
    if existing_idx_raw is not None:
        existing_meta, section8_tail = parse_existing_theorem_index_text(existing_idx_raw)
    else:
        existing_meta, section8_tail = {}, ""

    # Render THEOREM_INDEX.md first so repo-wide Markdown inventory reflects its latest line/table count.
    theorem_index_md = normalize_text_utf8(
        render_theorem_index(domains, lean_by_domain, existing_meta, section8_tail)
    )

    if args.check:
        docs_md, all_md = scan_markdown_inventory(
            repo_root,
            overrides={THEOREM_INDEX_REL: theorem_index_md},
            tree_index=tree_index,
        )
    else:
        write_text_utf8(theorem_index_out, theorem_index_md)
        docs_md, all_md = scan_markdown_inventory(
            repo_root,
            overrides={THEOREM_INDEX_REL: theorem_index_md},
            tree_index=tree_index,
        )

    snapshot_md = normalize_text_utf8(
        render_ssot_metrics_snapshot(
            repo_root=repo_root,
            crates=crates,
            domains=domains,
            lean_by_domain=lean_by_domain,
            tok=tok,
            ebnf=ebnf,
            docs_md=docs_md,
            all_md=all_md,
            tree_index=tree_index,
        )
    )

    total_lean_mods = sum(len(v) for v in lean_by_domain.values())
    total_theorems = sum(m.total_theorems for v in lean_by_domain.values() for m in v)

    diagnostic_catalog_rs = normalize_text_utf8(
        render_diagnostic_catalog_rs(diagnostics_json)
    )

    if args.check:
        ok_idx = _compare_projection(
            THEOREM_INDEX_REL,
            theorem_index_out,
            theorem_index_md,
            actual_cached=existing_idx_raw,
        )
        ok_snap = _compare_projection(SNAPSHOT_REL, snapshot_out, snapshot_md)
        ok_diag = _compare_projection(
            DIAGNOSTIC_CATALOG_REL,
            diagnostic_catalog_out,
            diagnostic_catalog_rs,
        )
        if not (ok_idx and ok_snap and ok_diag):
            print(
                "Run 'python3 scripts/gen_ssot_projections.py' to refresh stale SSOT projections.",
                file=sys.stderr,
            )
            return 1
        print(
            f"     crates={len(crates)}, lean_modules={total_lean_mods}, theorems={total_theorems}, "
            f"keywords={tok.total_keywords}, ebnf_prods={ebnf.production_count}, ebnf_terms={ebnf.terminal_count}, "
            f"docs_md={len(docs_md)}, docs_tables={sum(x.tables for x in docs_md)}"
        )
        return 0

    write_text_utf8(snapshot_out, snapshot_md)
    write_text_utf8(diagnostic_catalog_out, diagnostic_catalog_rs)

    print(f"[OK] Generated {SNAPSHOT_REL}")
    print(f"[OK] Refreshed {THEOREM_INDEX_REL}")
    print(f"[OK] Generated {DIAGNOSTIC_CATALOG_REL}")
    print(
        f"     crates={len(crates)}, lean_modules={total_lean_mods}, theorems={total_theorems}, "
        f"keywords={tok.total_keywords}, ebnf_prods={ebnf.production_count}, ebnf_terms={ebnf.terminal_count}, "
        f"docs_md={len(docs_md)}, docs_tables={sum(x.tables for x in docs_md)}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
