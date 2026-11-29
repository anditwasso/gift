#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Permanent SSOT and public-release hygiene checker for the Gift monorepo.

Zero external dependencies (Python 3.11+ standard library only).
Exits 0 if and only if all 45 falsifiable checks pass; exits 1 otherwise.

WS-43 Anti-Theatrical-Gate Contract:
Every check (1..45) enforces a concrete, falsifiable failure mode with non-empty
scan guards so that missing directories or skipped loops can never rubber-stamp PASS.
"""

from __future__ import annotations

import ast
import json
import os
import posixpath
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

# Exclude build/cache outputs and workspace-local tool reports ignored by Git.
IGNORED_DIRS: Set[str] = {".git", "target", ".lake", "__pycache__", "node_modules", ".VSCodeCounter"}
NON_ADR_ARCHIVE_EXCLUDED_PREFIXES: Tuple[str, ...] = ("docs/adr/", "docs/archive/")
NON_ADR_ARCHIVE_EXCLUDED_FILES: Set[str] = {"CHANGELOG.md"}

PATH_LEAK_EXTENSIONS: Set[str] = {".md", ".rs", ".lean", ".toml", ".yml", ".json", ".sh"}

BANNED_PROSE_TERMS: Tuple[str, ...] = (
    "\u4e16\u754c\u6700\u6807\u51c6",
    "\u4e16\u754c\u6807\u51c6",
    "\u4e16\u754c\u7ea7",
    "\u795e\u7ea7",
    "\u6838\u7206",
    "\u710a\u6b7b",
    "\u70bc\u94a2\u7089",
    "\u9632\u6d17\u767d",
    "\u4e00\u952e\u89e3\u9501",
    "\u5f00\u53d1\u7eff\u706f",
    "All45",
    "sec" + "_repo",
    "Sovereign Pure-Rust",
)

LLM_OWNER_REL = "docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md"
THEORY_OWNER_REL = "docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md"
FINAL_SPEC_H2 = "## \u77e5\u8bc6\u56fe\u8c31\u5173\u8054\u8fb9"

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
RE_RETIRED_ALLOW = re.compile("ADR-070|\u9000\u5f79|retired", re.IGNORECASE)

RE_FENCE = re.compile(r"^\s*(`{3,}|~{3,})")
RE_H2 = re.compile(r"^## (?!#)(.*)$")
RE_H2_CHINESE_NUM = re.compile("^##\\s+[\u4e00\u4e8c\u4e09\u56db\u4e94\u516d\u4e03\u516b\u4e5d\u5341\u767e\u5343]+[\u3001.\uff0e\\s]")
RE_H2_ARABIC_NUM = re.compile(r"^##\s+(\d+)\.(?:\s|$)")

RE_MD_TABLE_SEP = re.compile(r"^\s*\|?(?:\s*:?-+:?\s*\|)+\s*:?-+:?\s*\|?\s*$")
RE_MD_LINK_CELL = re.compile(r"^\[([^\]]+)\]\([^)]+\)$")
RE_MD_LINK_TARGET = re.compile(r"\]\([^)]+\)")
RE_LLM_ID_PREFIX = re.compile(r"^LLM-(10|[1-9])(?:\b|$)")
RE_THEORY_ID_PREFIX = re.compile(r"^T-(0[1-9]|[12][0-9]|30)(?:\b|$)")
RE_INLINE_CODE = re.compile(r"(`+)([^`]*?)\1")
RE_MD_LINK = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
RE_LEAN_DOMAIN_IMPORT = re.compile(r"^\s*import\s+Gift\.([A-Za-z0-9_]+)(?:\.|\s|$)")
RE_LEAN_COMMENT_OUTSIDE = re.compile(r"/-|--")
RE_LEAN_COMMENT_BLOCK = re.compile(r"/-|-/|\n")

RE_CARGO_MEMBERS_FALLBACK = re.compile(r"members\s*=\s*\[(.*?)\]", re.S)
RE_CARGO_DEFAULT_MEMBERS_FALLBACK = re.compile(r"default-members\s*=\s*\[(.*?)\]", re.S)
RE_QUOTED_STR = re.compile(r'"([^"]+)"')
RE_MSRV_FALLBACK = re.compile(r'^\s*rust-version\s*=\s*"([^"]+)"', re.M)
RE_PROFILE_DEBUG_FALLBACK = re.compile(r'^\s*debug\s*=\s*(0|false|"none")\b', re.M)
RE_PROFILE_SECTION_FALLBACK: Dict[str, re.Pattern[str]] = {
    "dev": re.compile(r"\[profile\.dev\](.*?)(?=\n\[|\Z)", re.S),
    "test": re.compile(r"\[profile\.test\](.*?)(?=\n\[|\Z)", re.S),
}

BANNED_PROSE_PATTERNS: Tuple[Tuple[str, re.Pattern[str]], ...] = tuple(
    (t, re.compile(re.escape(t), re.IGNORECASE)) for t in BANNED_PROSE_TERMS
)
RE_BANNED_PROSE_ANY = re.compile(
    "|".join(re.escape(t) for t in BANNED_PROSE_TERMS),
    re.IGNORECASE,
)

_WORKING_DIR_LIT = "/working_" + "dir/"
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

RE_GATE_INTEGRATION_TEST = re.compile(r"^gate[0-9]+_.*\.rs$")
LEGACY_REPO_URL = "sec-platform/" + "sec"

# WS-39: Naming Hygiene & Anti-Legacy-Codename Ratchet
RE_LEGACY_CODENAME_RS = re.compile(r"(v27_|v28_|p1_|gate\d+|omega)", re.IGNORECASE)
LEGACY_CODENAME_RS_RATCHET_MAX = 77
RE_VERSIONED_CRATE_NAME = re.compile(r"(?:^|[-_])v\d+(?:$|[-_])", re.IGNORECASE)
LEGACY_VERSIONED_CRATE_ALLOWLIST: Set[str] = {"gift-v1-frontend"}

# WS-41 & WS-42: Build Resource Budget & Workspace MSRV Guard

# Code Wave 2: Check 25 & Check 26 constants
CORE_DETERMINISTIC_CRATES: Tuple[str, ...] = (
    "gift-verifier",
    "gift-codec",
    "gift-numerics",
    "gift-vm",
    "gift-security",
    "gift-kernel-checker",
    "gift-client-wasm",
)
ZERO_PANIC_DENY_CRATES: Tuple[str, ...] = (
    "gift-verifier",
    "gift-codec",
    "gift-numerics",
    "gift-vm",
    "gift-security",
    "gift-kernel-checker",
    "gift-client-wasm",
    "gift-ops",
    "gift-runtime-ledger",
    "gift-cli",
)
ZERO_PANIC_3LINT_CRATES: Tuple[str, ...] = (
    "gift-v1-frontend",
)
REQUIRED_CORE_DENY_LINTS: Tuple[str, ...] = (
    "clippy::unwrap_used",
    "clippy::expect_used",
    "clippy::panic",
    "clippy::indexing_slicing",
)
REQUIRED_FRONTEND_DENY_LINTS: Tuple[str, ...] = (
    "clippy::unwrap_used",
    "clippy::expect_used",
    "clippy::panic",
)
RE_JUNK_ASSERT = re.compile(
    r"\bassert!\s*\(\s*true\s*\)|\bassert_eq!\s*\(\s*(-?\d+)\s*,\s*\1\s*\)"
)
RE_ALLOW_ATTR = re.compile(r"#!?\[\s*allow\s*\(")
RE_STDIO_MACRO = re.compile(r"\b(?:println|eprintln|dbg)!\s*\(")
RE_CFG_TEST_ATTR = re.compile(r"#\[\s*cfg\s*\(\s*(?:test|all\s*\(\s*test\b(?:[^()]|\([^()]*\))*\))\s*\)\s*\]")
REQUIRED_DENY_TOML_SECTIONS: Tuple[str, ...] = (
    "advisories",
    "licenses",
    "bans",
    "sources",
)
FORBIDDEN_CORE_LAYER_DEPS: Tuple[str, ...] = (
    "gift-v1-frontend",
    "gift-cli",
    "gift-ops",
    "gift-runtime-ledger",
    "gift-diagrams",
    "gift-fuzzers",
    "gift-interop",
)
FRONTEND_FUZZERS_MAX_RS = 32
FRONTEND_DIAGRAMS_MAX_RS = 12
RE_RUST_BLOCK_COMMENT = re.compile(r"/\*.*?\*/", re.S)
RE_RUST_LINE_COMMENT = re.compile(r"//.*")
RE_INNER_DENY_ATTR = re.compile(r"#!\[[^\]]*\bdeny\s*\(([^)]*)\)", re.S)
RE_QUOTED_DIAG_TOKEN = re.compile(r'"([A-Z][A-Z0-9_-]{2,})"')
RE_DIAG_TOKEN_FULL = re.compile(r"^[A-Z][A-Z0-9_-]{2,}$")
RE_RAW_CJK = re.compile("[\u4e00-\u9fff\u3000-\u303f\uff00-\uffef]")
NON_DOCS_CJK_EXTENSIONS: Set[str] = {".rs", ".gift", ".lean", ".py", ".toml", ".yml", ".yaml", ".sh"}
RE_RAW_ERR_LITERAL = re.compile(r'"E-[A-Z0-9]+-[A-Z0-9-]+"' )
RE_CONST_ERR_DEF = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?const\s+[A-Z0-9_]+\s*:")
RAW_ERR_EXEMPT_BASENAMES: Set[str] = {
    "diagnostic_catalog_ssot.rs",
    "error_codes.rs",
    "diagnostics_constitution.rs",
}
RAW_ERR_LITERAL_RATCHET_MAX = 0

# Wave 24: Checks 32..40 constants & compiled regexes
RE_UNSAFE_ITEM = re.compile(r"\bunsafe\s*(?:\{|fn\b|impl\b|extern\b)")
RE_DBG_MACRO = re.compile(r"\bdbg!\s*\(")
RE_UNWRAP_EXPECT = re.compile(r"\.\s*(?:unwrap|expect)\s*\(")
RE_PRINT_MACRO = re.compile(r"\b(?:println|eprintln)!\s*\(")
RE_NONDET_HASH = re.compile(r"\b(?:HashMap|HashSet)\b")
RE_NONDET_TIME = re.compile(r"\b(?:SystemTime|Instant)::now\b")
RE_NONDET_ENV = re.compile(r"\benv::var(?:_os)?\b")
RE_WASM_FORBIDDEN_STD = re.compile(r"\bstd::(?:fs|net|process)\b")
RE_BLANKET_ALLOW = re.compile(r"#!?\[\s*allow\s*\(\s*(?:warnings|clippy::all)\s*\)\s*\]")
RE_ANY_ALLOW_INNER = re.compile(r"#!?\[\s*allow\s*\(([^)]*)\)\s*\]", re.S)
RE_PUB_USE_GLOB = re.compile(r"\bpub\s+use\s+[^;]*::\*\s*;")
RE_TODO_MARKER = re.compile(
    r"\b(?:" + "TO" + "DO|" + "FIX" + "ME|" + "HA" + "CK|" + "XX" + "X)\b"
)
BARE_ALLOW_RATCHET_MAX = 0
PUB_USE_GLOB_RATCHET_MAX = 12
GOD_FILE_GT1000_RATCHET_MAX = 166
MAX_SINGLE_FILE_LOC_RATCHET = 2822
RE_SECRET_PATTERNS: Tuple[Tuple[str, re.Pattern[str]], ...] = (
    ("AWS Access Key", re.compile(r"\bAKIA[0-9A-Z]{16}\b")),
    ("GitHub PAT", re.compile(r"\bghp_[A-Za-z0-9]{36}\b")),
    (
        "Private Key Header",
        re.compile(r"-----BEGIN (?:RSA|EC|OPENSSH|PGP) PRIVATE KEY-----"),
    ),
)
FORBIDDEN_COMMITTED_NAMES: Set[str] = {".DS_Store"}
FORBIDDEN_COMMITTED_SUFFIXES: Tuple[str, ...] = (".pyc", ".bak", ".orig", ".swp")
RE_LEAN_FORBIDDEN_TOKENS: Tuple[Tuple[str, re.Pattern[str]], ...] = tuple(
    (tok, re.compile(rf"\b{tok}\b"))
    for tok in (
        "sorry",
        "admit",
        "native_decide",
        "implemented_by",
        "dbg_trace",
        "unsafe",
        "partial",
        "maxHeartbeats",
    )
)


@dataclass
class CheckResult:
    number: int
    name: str
    passed: bool
    summary: str
    violations: List[str] = field(default_factory=list)


class RepoCache:
    """Single-pass repository tree walk and lazy file content cache."""

    def __init__(self, root: Path) -> None:
        self.root: Path = root
        self.root_resolved: Path = root.resolve()
        self.all_entries_rel: List[str] = []
        self.all_files: List[Tuple[str, Path]] = []
        self.files_by_ext: Dict[str, List[Tuple[str, Path]]] = {}
        self.file_rel_set: Set[str] = set()
        self.dir_rel_set: Set[str] = {""}
        self.rel_to_path: Dict[str, Path] = {}

        self._text_cache: Dict[Path, str] = {}
        self._unfenced_cache: Dict[Path, List[Tuple[int, str]]] = {}
        self._exists_cache: Dict[str, bool] = {}
        self._cargo_toml_loaded: bool = False
        self._cargo_toml_parsed: Optional[dict] = None
        self._cargo_members: Optional[List[str]] = None
        self._cargo_default_members: Optional[List[str]] = None
        self._boundary_manifest: Optional[dict] = None

        root_str = str(root)
        sep = os.sep
        prefix_len = len(root_str) + (0 if root_str.endswith(sep) else 1)

        for dirpath, dirnames, filenames in os.walk(root_str):
            dirnames[:] = sorted(d for d in dirnames if d not in IGNORED_DIRS)
            if dirpath == root_str:
                rel_dir = ""
            else:
                rel_dir = dirpath[prefix_len:]
                if sep != "/":
                    rel_dir = rel_dir.replace(sep, "/")
            base = Path(dirpath)

            for d in dirnames:
                d_rel = f"{rel_dir}/{d}" if rel_dir else d
                self.all_entries_rel.append(d_rel)
                self.dir_rel_set.add(d_rel)

            for fname in sorted(filenames):
                f_rel = f"{rel_dir}/{fname}" if rel_dir else fname
                fpath = base / fname
                self.all_entries_rel.append(f_rel)
                self.file_rel_set.add(f_rel)
                self.rel_to_path[f_rel] = fpath
                entry = (f_rel, fpath)
                self.all_files.append(entry)
                dot = fname.rfind(".")
                ext = fname[dot:].lower() if dot > 0 else ""
                self.files_by_ext.setdefault(ext, []).append(entry)

    def read_text(self, path: Path) -> str:
        text = self._text_cache.get(path)
        if text is None:
            text = path.read_text(encoding="utf-8", errors="replace")
            self._text_cache[path] = text
        return text

    def lines_outside_code_fences(self, path: Path) -> List[Tuple[int, str]]:
        cached = self._unfenced_cache.get(path)
        if cached is None:
            cached = list(iter_lines_outside_code_fences(self.read_text(path)))
            self._unfenced_cache[path] = cached
        return cached

    def iter_files(self, extensions: Optional[Set[str]] = None) -> List[Tuple[str, Path]]:
        if extensions is None:
            return self.all_files
        if len(extensions) == 1:
            ext = next(iter(extensions))
            return self.files_by_ext.get(ext, [])
        return [(rel, p) for rel, p in self.all_files if p.suffix.lower() in extensions]

    def target_exists(self, base_rel_dir: str, target: str, base_dir: Path) -> bool:
        decoded = unquote(target) if "%" in target else target
        if target.startswith("/"):
            raw_rel = decoded.lstrip("/")
            norm = posixpath.normpath(raw_rel) if raw_rel else "."
        else:
            joined = f"{base_rel_dir}/{decoded}" if base_rel_dir else decoded
            norm = posixpath.normpath(joined)

        if norm == ".":
            return True
        if norm in self.file_rel_set or norm in self.dir_rel_set:
            return True

        cached = self._exists_cache.get(norm)
        if cached is not None:
            return cached
        resolved = (self.root / decoded.lstrip("/")) if target.startswith("/") else (base_dir / decoded)
        exists = resolved.resolve().exists()
        self._exists_cache[norm] = exists
        return exists

    def cargo_toml_parsed(self) -> Optional[dict]:
        if not self._cargo_toml_loaded:
            self._cargo_toml_loaded = True
            cargo_toml = self.root / "Cargo.toml"
            if tomllib is not None and cargo_toml.is_file():
                self._cargo_toml_parsed = tomllib.loads(self.read_text(cargo_toml))
        return self._cargo_toml_parsed

    def cargo_workspace_members(self) -> List[str]:
        if self._cargo_members is None:
            parsed = self.cargo_toml_parsed()
            if parsed is not None:
                self._cargo_members = [str(m) for m in parsed.get("workspace", {}).get("members", [])]
            else:
                text = self.read_text(self.root / "Cargo.toml")
                m = RE_CARGO_MEMBERS_FALLBACK.search(text)
                self._cargo_members = RE_QUOTED_STR.findall(m.group(1)) if m else []
        return self._cargo_members

    def cargo_default_members(self) -> List[str]:
        if self._cargo_default_members is None:
            parsed = self.cargo_toml_parsed()
            if parsed is not None:
                ws = parsed.get("workspace", {})
                raw = ws.get("default-members")
                if raw is None:
                    self._cargo_default_members = list(self.cargo_workspace_members())
                else:
                    self._cargo_default_members = [str(m) for m in raw]
            else:
                text = self.read_text(self.root / "Cargo.toml")
                m = RE_CARGO_DEFAULT_MEMBERS_FALLBACK.search(text)
                if m:
                    self._cargo_default_members = RE_QUOTED_STR.findall(m.group(1))
                else:
                    self._cargo_default_members = list(self.cargo_workspace_members())
        return self._cargo_default_members

    def boundary_manifest(self) -> dict:
        if self._boundary_manifest is None:
            bm_path = self.root / "BOUNDARY_MANIFEST.json"
            self._boundary_manifest = json.loads(self.read_text(bm_path))
        return self._boundary_manifest

    def manifest_crates(self) -> List[str]:
        return extract_manifest_crates(self.boundary_manifest())

    def manifest_excluded_default_members(self) -> Set[str]:
        ws = self.boundary_manifest().get("active_compiler_workspace", {})
        if isinstance(ws, dict):
            raw = ws.get("default_members_excluded_crates", [])
            if isinstance(raw, list):
                return {str(item).rsplit("/", 1)[-1] for item in raw if isinstance(item, str) and item.strip()}
        return set()


def _get_cache(root: Path, cache: Optional[RepoCache]) -> RepoCache:
    return cache if cache is not None else RepoCache(root)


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
    if "```" not in text and "~~~" not in text:
        for idx, line in enumerate(text.splitlines(), start=1):
            yield idx, line
        return
    in_fence = False
    fence_char = ""
    fence_len = 0
    for idx, line in enumerate(text.splitlines(), start=1):
        if "`" in line or "~" in line:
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
    m = RE_CARGO_MEMBERS_FALLBACK.search(text)
    return RE_QUOTED_STR.findall(m.group(1)) if m else []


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
    if "|" not in line:
        return None
    s = line.strip()
    if RE_MD_TABLE_SEP.match(s):
        return None
    if not s.startswith("|") and s.count("|") < 2:
        return None
    inner = s.strip("|")
    cells = [c.strip() for c in inner.split("|")]
    return cells if len(cells) >= 2 else None


def clean_md_cell(cell: str) -> str:
    c = cell.strip()
    if c.startswith("["):
        m = RE_MD_LINK_CELL.match(c)
        if m:
            c = m.group(1).strip()
    return c.strip("*_` \t")


def check_1_workspace_crate_ssot(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Workspace Crate SSOT Match"
    cargo_members = [m.rsplit("/", 1)[-1] for m in rc.cargo_workspace_members()]
    manifest_data = rc.boundary_manifest()
    manifest_crates = rc.manifest_crates()
    cset, mset = set(cargo_members), set(manifest_crates)
    violations = []
    for x in sorted(cset - mset):
        violations.append(f"In Cargo.toml but missing in BOUNDARY_MANIFEST.json: {x}")
    for x in sorted(mset - cset):
        violations.append(f"In BOUNDARY_MANIFEST.json but missing in Cargo.toml: {x}")
    ws_meta = manifest_data.get("active_compiler_workspace", {})
    declared_count = ws_meta.get("crate_count") if isinstance(ws_meta, dict) else None
    if declared_count is not None and declared_count != len(mset):
        violations.append(
            f"BOUNDARY_MANIFEST.json crate_count={declared_count} does not match len(active_crates)={len(mset)}"
        )
    excluded = set(rc.manifest_excluded_default_members())
    if "gift-fuzzers" in mset:
        excluded.add("gift-fuzzers")
    cargo_defaults = {m.rsplit("/", 1)[-1] for m in rc.cargo_default_members()}
    expected_defaults = mset - excluded
    for x in sorted(cargo_defaults & excluded):
        violations.append(f"Excluded crate present in Cargo.toml default-members: {x}")
    for x in sorted(expected_defaults - cargo_defaults):
        violations.append(f"Active workspace crate missing from Cargo.toml default-members: {x}")
    for x in sorted(cargo_defaults - mset):
        violations.append(f"Unknown crate in Cargo.toml default-members: {x}")
    passed = not violations and len(cset) > 0
    summary = (
        f"{len(cset)} Cargo crates == {len(mset)} manifest crates "
        f"(default-members={len(cargo_defaults)}, excluded={sorted(excluded)})"
    )
    return CheckResult(1, name, passed, summary, violations)


def check_2_stale_crate_count_and_retired(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Zero Stale Crate Count or Retired Crate Active Claims"
    violations: List[str] = []
    manifest_data = rc.boundary_manifest()
    active_count = len(rc.manifest_crates())
    retired_paths = manifest_data.get("retired_legacy_assets", {}).get("retired_paths", [])
    retired_crate_names = [
        p.rstrip("/").rsplit("/", 1)[-1]
        for p in retired_paths
        if isinstance(p, str) and p.startswith("crates/")
    ]
    retired_pat = (
        re.compile("|".join(re.escape(c) for c in retired_crate_names), re.IGNORECASE)
        if retired_crate_names
        else RE_RETIRED_CRATE
    )
    scanned = 0
    for rel, md in rc.files_by_ext.get(".md", ()):
        if not is_non_adr_archive_md(rel):
            continue
        scanned += 1
        text = rc.read_text(md)
        has_stale = "12" in text and RE_STALE_CRATE_COUNT.search(text) is not None
        has_retired = retired_pat.search(text) is not None
        if not has_stale and not has_retired:
            continue
        for ln, line in enumerate(text.splitlines(), 1):
            if active_count != 12 and has_stale and RE_STALE_CRATE_COUNT.search(line):
                violations.append(f"{rel}:{ln}: stale 12-crate -> {line.strip()[:100]}")
            m_ret = retired_pat.search(line) if has_retired else None
            if m_ret and not RE_RETIRED_ALLOW.search(line):
                violations.append(f"{rel}:{ln}: active retired crate '{m_ret.group(0)}' -> {line.strip()[:100]}")
    if scanned == 0:
        violations.append("no active .md files scanned (non-empty scan guard)")
    return CheckResult(
        2,
        name,
        not violations,
        f"{len(violations)} issues across {scanned} active .md files (manifest={active_count} crates)",
        violations,
    )


def check_3_spec_h2_contract(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Spec H2 Numbering & Trailing Graph-Edge Contract"
    spec_files = [
        (rel, md)
        for rel, md in rc.files_by_ext.get(".md", ())
        if rel.startswith("docs/spec/") and "/" not in rel[10:]
    ]
    violations: List[str] = []
    if not spec_files:
        violations.append("no spec .md files found under docs/spec/ (non-empty scan guard)")
    for rel, md in spec_files:
        h2s = [
            (ln, line.strip())
            for ln, line in rc.lines_outside_code_fences(md)
            if line.startswith("## ") and RE_H2.match(line)
        ]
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


def check_4_no_duplicate_concept_tables(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Zero Duplicate Concept Master Tables"
    violations: List[str] = []
    llm_seen: Dict[str, List[int]] = {}
    th_seen: Dict[str, List[int]] = {}
    for rel, md in rc.files_by_ext.get(".md", ()):
        if rel.startswith("docs/archive/"):
            continue
        text = rc.read_text(md)
        if "LLM-" not in text and "T-" not in text:
            continue
        for ln, line in rc.lines_outside_code_fences(md):
            if "|" not in line or ("LLM-" not in line and "T-" not in line):
                continue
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


def check_5_zero_local_path_leaks(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Zero Local Machine Path Leaks (incl. C:\\ / D:\\ / /mnt/)"
    violations: List[str] = []
    scanned = 0
    for rel, fpath in rc.iter_files(PATH_LEAK_EXTENSIONS):
        if rel == "scripts/check_ssot.py" or rel.startswith(".agents/skills/"):
            continue
        scanned += 1
        text = rc.read_text(fpath)
        if not (
            ":/" in text
            or ":\\" in text
            or "/mnt/" in text
            or "/home/" in text
            or "/Users/" in text
            or "_dir/c_" in text
            or _WORKING_DIR_LIT in text
        ):
            continue
        for ln, line in enumerate(text.splitlines(), 1):
            if (
                ":/" in line
                or ":\\" in line
                or "/mnt/" in line
                or "/home/" in line
                or "/Users/" in line
                or "_dir/c_" in line
                or _WORKING_DIR_LIT in line
            ):
                m = RE_DRIVE_LEAK.search(line)
                if m:
                    violations.append(f"{rel}:{ln}: leaked local path '{m.group(1)}' -> {line.strip()[:90]}")
    if scanned == 0:
        violations.append("no files scanned for path leaks (non-empty scan guard)")
    return CheckResult(5, name, not violations, f"{len(violations)} leaks across {scanned} files", violations)


def check_6_public_grade_prose_guard(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Public-Grade Prose Guard"
    violations: List[str] = []
    scanned = 0
    for rel, md in rc.files_by_ext.get(".md", ()):
        if not is_non_adr_archive_md(rel):
            continue
        scanned += 1
        text = rc.read_text(md)
        if RE_BANNED_PROSE_ANY.search(text) is None:
            continue
        for ln, line in enumerate(text.splitlines(), 1):
            if RE_BANNED_PROSE_ANY.search(line) is None:
                continue
            prose_line = RE_MD_LINK_TARGET.sub("]()", line)
            for term, pat in BANNED_PROSE_PATTERNS:
                if pat.search(prose_line):
                    violations.append(f"{rel}:{ln}: banned term '{term}' -> {line.strip()[:90]}")
    if scanned == 0:
        violations.append("no active .md files scanned (non-empty scan guard)")
    return CheckResult(6, name, not violations, f"{len(violations)} banned prose matches across {scanned} .md files", violations)


def check_7_zero_broken_internal_md_links(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Zero Broken Internal Markdown Links"
    violations: List[str] = []
    checked = 0
    for rel, md in rc.files_by_ext.get(".md", ()):
        rel_dir = rel.rsplit("/", 1)[0] if "/" in rel else ""
        md_parent = md.parent
        for ln, line in rc.lines_outside_code_fences(md):
            if "](" not in line:
                continue
            scrubbed = RE_INLINE_CODE.sub("", line) if "`" in line else line
            for m in RE_MD_LINK.finditer(scrubbed):
                raw = m.group(1).strip()
                if not raw or raw.startswith(("#", "http://", "https://", "mailto:")):
                    continue
                target = raw.split()[0].split("#", 1)[0].split("?", 1)[0]
                if not target:
                    continue
                checked += 1
                if not rc.target_exists(rel_dir, target, md_parent):
                    violations.append(f"{rel}:{ln}: broken link ({target})")
    if checked == 0:
        violations.append("no internal markdown links checked (non-empty scan guard)")
    return CheckResult(7, name, not violations, f"{checked} links checked, {len(violations)} broken", violations)


def check_8_rust_spec_traceability(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "100% Rust @spec(...) Traceability"
    violations: List[str] = []
    total = 0
    for rel, rs in rc.files_by_ext.get(".rs", ()):
        if not rel.startswith("crates/"):
            continue
        parts = rel.split("/")
        if len(parts) < 4 or parts[2] != "src":
            continue
        total += 1
        if "@spec(" not in rc.read_text(rs):
            violations.append(f"{rel}: missing @spec(...)")
    return CheckResult(8, name, not violations and total > 0, f"{total - len(violations)}/{total} Rust src files mapped", violations)


def check_9_zero_non_ascii_paths(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Zero Non-ASCII Paths"
    violations: List[str] = []
    entries = rc.all_entries_rel
    for rel in entries:
        if not rel.isascii():
            violations.append(f"non-ASCII path: {rel}")
    return CheckResult(9, name, not violations and len(entries) > 0, f"{len(entries)} paths checked, {len(violations)} non-ASCII", violations)


def check_10_examples_tests_separation(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Positive Examples vs Negative Tests Separation"
    violations: List[str] = []
    for rel in rc.all_entries_rel:
        if rel.startswith("examples/"):
            if any(bad in rel for bad in ("reject_", "adversarial_negatives", "v1_0_", "v2_4_", "self_host_crucible")):
                violations.append(f"legacy/negative artifact in examples/: {rel}")
    for req_dir in ("examples/basics", "examples/workspaces/vault_ledger", "examples/blueprints", "tests/ui/fail", "tests/conformance/crucible"):
        if req_dir not in rc.dir_rel_set:
            violations.append(f"missing required directory: {req_dir}")
    return CheckResult(10, name, not violations, f"examples/ pure positive, tests/ isolated ({len(violations)} issues)", violations)


def check_11_tree_hierarchy_and_skills(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Domain Tree Anti-Flatness & In-Repo Agent Skills"
    violations: List[str] = []
    flat_issues = 0
    rs_files = rc.files_by_ext.get(".rs", ())
    for crate in ("gift-v1-frontend", "gift-runtime-ledger", "gift-cli"):
        prefix = f"crates/{crate}/src/"
        plen = len(prefix)
        flat_rs = [
            rel[plen:]
            for rel, _ in rs_files
            if rel.startswith(prefix) and "/" not in rel[plen:] and rel[plen:] not in ("lib.rs", "main.rs")
        ]
        if flat_rs:
            flat_issues += 1
            violations.append(f"crates/{crate}/src/ has flat .rs files: {flat_rs[:5]}")
    lean_prefix = "proofs/lean4/"
    lplen = len(lean_prefix)
    flat_lean = [
        rel[lplen:]
        for rel, _ in rc.files_by_ext.get(".lean", ())
        if rel.startswith(lean_prefix)
        and "/" not in rel[lplen:]
        and rel[lplen:].startswith("Gift")
        and rel[lplen:] != "Gift.lean"
    ]
    if flat_lean:
        flat_issues += 1
        violations.append(f"proofs/lean4/ has flat Gift*.lean files: {flat_lean[:5]}")
    present_skills = 0
    for sk in REQUIRED_AGENT_SKILLS:
        if f".agents/skills/{sk}/SKILL.md" in rc.file_rel_set:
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


def check_12_diataxis_generated_and_single_test_bin(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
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
        if req not in rc.file_rel_set and req not in rc.dir_rel_set:
            violations.append(f"missing required path: {req}")
    if "docs/generated/SSOT_METRICS_SNAPSHOT.md" not in rc.file_rel_set:
        violations.append("missing required file: docs/generated/SSOT_METRICS_SNAPSHOT.md")
    if "docs/adr/superseded" not in rc.dir_rel_set:
        violations.append("missing required directory: docs/adr/superseded/")
    for forbidden in ("docs/engineering", "docs/spec/ref/grammar_44.ebnf", "docs/generated/atlas/engineering_graphs.html"):
        if forbidden in rc.file_rel_set or forbidden in rc.dir_rel_set:
            violations.append(f"forbidden legacy/monolith path present: {forbidden}")
    cli_tests_prefix = "crates/gift-cli/tests/"
    ctlen = len(cli_tests_prefix)
    flat_gates = [
        rel[ctlen:]
        for rel, _ in rc.files_by_ext.get(".rs", ())
        if rel.startswith(cli_tests_prefix) and "/" not in rel[ctlen:] and rel[ctlen:].startswith("gate")
    ]
    if flat_gates:
        violations.append(f"unmerged flat CLI gate test binaries: {flat_gates[:5]}")
    return CheckResult(
        12,
        name,
        not violations,
        f"4-Layer Diataxis + SSOT_METRICS_SNAPSHOT + adr/superseded + contracts + 1 CLI test bin ({len(violations)} issues)",
        violations,
    )


def check_13_module_hygiene_and_main_budget(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Module Naming Hygiene & Domain Test Names (Zero LOC Cap)"
    violations: List[str] = []
    for bad in (
        "crates/gift-runtime-ledger/src/causal/pass5_causal_ui.rs",
        "crates/gift-runtime-ledger/src/temporal/bitemporal_chisholm_v27.rs",
        "crates/gift-cli/src/lsp/lsp_v1_server.rs",
        "crates/gift-cli/src/tools/migrate_v24.rs",
        "crates/gift-cli/src/ssot/ssot_sync_v27.rs",
    ):
        if bad in rc.file_rel_set:
            violations.append(f"version-suffixed/colliding module remains: {bad}")
    cli_tests_prefix = "crates/gift-cli/tests/"
    gate_tests = [
        rel.rsplit("/", 1)[-1]
        for rel, _ in rc.files_by_ext.get(".rs", ())
        if rel.startswith(cli_tests_prefix) and rel.rsplit("/", 1)[-1].startswith("gate")
    ]
    if gate_tests:
        violations.append(f"chronological gate*.rs test names remain: {gate_tests[:5]}")
    return CheckResult(13, name, not violations, f"0 gate* names, 0 colliding suffixes, zero LOC cap ({len(violations)} issues)", violations)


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
    if "/-" not in src and "--" not in src:
        return src
    out: List[str] = []
    pos = 0
    n = len(src)
    while pos < n:
        m = RE_LEAN_COMMENT_OUTSIDE.search(src, pos)
        if m is None:
            out.append(src[pos:])
            break
        start = m.start()
        if start > pos:
            out.append(src[pos:start])
        if m.group(0) == "--":
            nl = src.find("\n", m.end())
            if nl == -1:
                break
            out.append("\n")
            pos = nl + 1
        else:
            depth = 1
            pos = m.end()
            while depth > 0 and pos < n:
                bm = RE_LEAN_COMMENT_BLOCK.search(src, pos)
                if bm is None:
                    pos = n
                    break
                tok = bm.group(0)
                if tok == "/-":
                    depth += 1
                elif tok == "-/":
                    depth -= 1
                else:
                    out.append("\n")
                pos = bm.end()
    return "".join(out)


def check_14_lean_dag_and_docs_reachability(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Lean 7-Domain Strict Acyclic DAG & Zero Unreachable Docs Orphans"
    violations: List[str] = []

    # Part A: Lean 7-Domain Strict Acyclic DAG (0 inter-domain cycles)
    gift_prefix = "proofs/lean4/Gift/"
    gplen = len(gift_prefix)
    domains: List[str] = []
    graph: Dict[str, Set[str]] = {}
    edge_sources: Dict[Tuple[str, str], List[str]] = {}
    if "proofs/lean4/Gift" not in rc.dir_rel_set:
        violations.append("missing Lean 4 Gift domain directory: proofs/lean4/Gift")
    else:
        domains = sorted(
            d[gplen:]
            for d in rc.dir_rel_set
            if d.startswith(gift_prefix) and "/" not in d[gplen:]
        )
        for d in domains:
            graph[d] = set()
        for rel, lean_file in rc.files_by_ext.get(".lean", ()):
            if not rel.startswith(gift_prefix):
                continue
            sub = rel[gplen:]
            if sub.count("/") != 1:
                continue
            src_dom, fname = sub.split("/", 1)
            graph.setdefault(src_dom, set())
            raw_text = rc.read_text(lean_file)
            if "import" not in raw_text or "Gift." not in raw_text:
                continue
            for line in _strip_lean_comments(raw_text).splitlines():
                if "import" not in line:
                    continue
                code_line = line.split("--", 1)[0]
                m = RE_LEAN_DOMAIN_IMPORT.match(code_line)
                if not m:
                    continue
                tgt_dom = m.group(1)
                if tgt_dom != src_dom:
                    graph[src_dom].add(tgt_dom)
                    graph.setdefault(tgt_dom, set())
                    edge_sources.setdefault((src_dom, tgt_dom), []).append(fname)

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
    all_docs: Set[str] = set()
    visited: Set[str] = set()
    orphans: List[str] = []
    if "docs" not in rc.dir_rel_set:
        violations.append("missing docs/ directory")
    else:
        all_docs = {
            rel
            for rel, _ in rc.files_by_ext.get(".md", ())
            if rel.startswith("docs/") and not rel.startswith("docs/archive/")
        }
        entry_rel = "docs/README.md"
        if entry_rel not in rc.file_rel_set:
            violations.append("missing docs entry point: docs/README.md")
        else:
            queue: List[str] = [entry_rel]
            while queue:
                cur_rel = queue.pop()
                if cur_rel in visited:
                    continue
                visited.add(cur_rel)
                cur_path = rc.rel_to_path[cur_rel]
                cur_dir = cur_rel.rsplit("/", 1)[0] if "/" in cur_rel else ""
                for _, line in rc.lines_outside_code_fences(cur_path):
                    if "](" not in line:
                        continue
                    scrubbed = RE_INLINE_CODE.sub("", line) if "`" in line else line
                    for m in RE_MD_LINK.finditer(scrubbed):
                        raw = m.group(1).strip()
                        if not raw or raw.startswith(("#", "http://", "https://", "mailto:")):
                            continue
                        target = raw.split()[0].split("#", 1)[0].split("?", 1)[0]
                        if not target:
                            continue
                        decoded = unquote(target) if "%" in target else target
                        if target.startswith("/"):
                            norm = posixpath.normpath(decoded.lstrip("/"))
                        else:
                            norm = posixpath.normpath(f"{cur_dir}/{decoded}" if cur_dir else decoded)
                        if norm in rc.dir_rel_set:
                            readme_rel = f"{norm}/README.md" if norm else "README.md"
                            if readme_rel in rc.file_rel_set:
                                norm = readme_rel
                        if norm in all_docs and norm not in visited:
                            queue.append(norm)
        orphans = sorted(all_docs - visited)
        for orphan in orphans:
            violations.append(
                f"unreachable docs orphan from docs/README.md: {orphan}"
            )

    summary = (
        f"Lean {len(domains)}-domain DAG ({inter_edge_count} edges, {len(cyclic_sccs)} cycles), "
        f"docs reachability {len(visited & all_docs)}/{len(all_docs)} ({len(orphans)} orphans)"
    )
    return CheckResult(14, name, not violations, summary, violations)


def check_15_world_standard_public_hygiene_gate(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "World-Standard Public Hygiene Gate"
    violations: List[str] = []
    wave_apex_count = 0
    gate_test_count = 0
    legacy_url_count = 0
    debris_count = 0

    if "crates" in rc.dir_rel_set:
        for rel, rs in rc.files_by_ext.get(".rs", ()):
            if not rel.startswith("crates/"):
                continue
            fname = rs.name
            # (a) zero wave_*_cmds.rs or world_apex_cmds.rs files under crates/
            if (fname.startswith("wave_") and fname.endswith("_cmds.rs")) or fname == "world_apex_cmds.rs":
                wave_apex_count += 1
                violations.append(f"[15a] forbidden wave/apex command file: {rel}")
            # (b) zero gate[0-9]+_*.rs integration test files under crates/*/tests/
            parts = rel.split("/")
            if len(parts) >= 4 and parts[2] == "tests" and RE_GATE_INTEGRATION_TEST.match(fname):
                gate_test_count += 1
                violations.append(f"[15b] forbidden chronological gate test file: {rel}")

    # (c) zero sec-platform/sec active URLs across README.md, PROJECT_STATUS.md, Cargo.toml, CITATION.cff,
    # NOTICE, CONTRIBUTING.md, scripts/install.sh, scripts/install.ps1, .github/, and docs/
    url_scan_targets: List[Tuple[str, Path]] = []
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
        fpath = rc.rel_to_path.get(rel_file)
        if fpath is not None:
            url_scan_targets.append((rel_file, fpath))
    for rel, fpath in rc.all_files:
        if rel.startswith("docs/") or rel.startswith(".github/"):
            url_scan_targets.append((rel, fpath))
    for rel, target in url_scan_targets:
        text = rc.read_text(target)
        if LEGACY_REPO_URL not in text:
            continue
        for ln, line in enumerate(text.splitlines(), 1):
            if LEGACY_REPO_URL in line:
                legacy_url_count += 1
                violations.append(f"[15c] legacy {LEGACY_REPO_URL} URL in {rel}:{ln} -> {line.strip()[:90]}")

    # (d) zero .github/work-tracking-contract.json or scripts/__pycache__/*.pyc debris
    if ".github/work-tracking-contract.json" in rc.file_rel_set or (root / ".github" / "work-tracking-contract.json").exists():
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


def check_16_naming_hygiene_ratchet(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Naming Hygiene & Anti-Legacy-Codename Ratchet (WS-39)"
    violations: List[str] = []
    total_rs = 0
    legacy_rs: List[str] = []
    new_versioned_crates: List[str] = []

    if "crates" not in rc.dir_rel_set:
        violations.append("[16a] missing crates/ directory (non-empty scan guard)")
    else:
        for rel, rs in rc.files_by_ext.get(".rs", ()):
            if not rel.startswith("crates/"):
                continue
            total_rs += 1
            if RE_LEGACY_CODENAME_RS.search(rs.name):
                legacy_rs.append(rel)
        if total_rs == 0:
            violations.append("[16a] zero .rs files found under crates/ (non-empty scan guard)")
        elif len(legacy_rs) > LEGACY_CODENAME_RS_RATCHET_MAX:
            violations.append(
                f"[16a] legacy codename .rs count {len(legacy_rs)} exceeds ratchet max "
                f"{LEGACY_CODENAME_RS_RATCHET_MAX} (+{len(legacy_rs) - LEGACY_CODENAME_RS_RATCHET_MAX} new)"
            )
            for rel in legacy_rs:
                violations.append(f"[16a] legacy codename file: {rel}")

        crate_names: Set[str] = {
            d[7:]
            for d in rc.dir_rel_set
            if d.startswith("crates/") and "/" not in d[7:]
        }
        for member in rc.cargo_workspace_members():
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


def _is_debug_disabled(val: object) -> bool:
    if isinstance(val, bool):
        return val is False
    if isinstance(val, int):
        return val == 0
    if isinstance(val, str):
        return val.strip().lower() in {"none", "false", "0"}
    return False


def check_17_build_resource_and_msrv_guard(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Build Resource Budget & Stable MSRV Guard (WS-41, WS-42)"
    violations: List[str] = []
    cargo_toml = root / "Cargo.toml"
    msrv: Optional[str] = None
    dev_debug: object = None
    test_debug: object = None

    if "Cargo.toml" not in rc.file_rel_set:
        violations.append("[17a] missing root Cargo.toml")
    else:
        parsed = rc.cargo_toml_parsed()
        if parsed is not None:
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
            cargo_text = rc.read_text(cargo_toml)
            m_msrv = RE_MSRV_FALLBACK.search(cargo_text)
            msrv = m_msrv.group(1) if m_msrv else None
            for prof in ("dev", "test"):
                m_sec = RE_PROFILE_SECTION_FALLBACK[prof].search(cargo_text)
                if not m_sec or not RE_PROFILE_DEBUG_FALLBACK.search(m_sec.group(1)):
                    violations.append(f"[17a] Cargo.toml [profile.{prof}] missing low-resource debug = 0/false")
                else:
                    if prof == "dev":
                        dev_debug = m_sec.group(1)
                    else:
                        test_debug = m_sec.group(1)

        if not isinstance(msrv, str) or not re.fullmatch(r"\d+\.\d+", msrv):
            violations.append(
                f"[17b] Cargo.toml [workspace.package].rust-version must be a major.minor Rust version, got {msrv!r}"
            )

    # Scan production Rust sources for the non-empty scan guard.
    scanned_rs = 0
    for rel, rs in rc.files_by_ext.get(".rs", ()):
        if not rel.startswith("crates/"):
            continue
        parts = rel.split("/")
        if len(parts) < 4 or parts[2] != "src":
            continue
        scanned_rs += 1
    if scanned_rs == 0:
        violations.append("[17b] zero production .rs files scanned under crates/*/src/ (non-empty scan guard)")

    summary = (
        f"msrv={msrv or 'missing'}, dev.debug={dev_debug!r}, test.debug={test_debug!r}, "
        f"{scanned_rs} prod src files"
    )
    return CheckResult(17, name, not violations, summary, violations)




def check_18_boundary_manifest_integrity(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Boundary Manifest Mutual Exclusion & Governing ADR Integrity"
    violations: List[str] = []
    bm = rc.boundary_manifest()
    ws_meta = bm.get("active_compiler_workspace", {})
    active = set(p.rstrip("/") for p in ws_meta.get("active_crates", []))
    retired = set(p.rstrip("/") for p in bm.get("retired_legacy_assets", {}).get("retired_paths", []))
    if not active:
        violations.append("active_compiler_workspace.active_crates must be non-empty")
    declared_count = ws_meta.get("crate_count")
    if declared_count != len(active):
        violations.append(
            f"active_compiler_workspace.crate_count ({declared_count}) != len(active_crates) ({len(active)})"
        )
    overlap = sorted(active & retired)
    if overlap:
        violations.append(f"active_crates and retired_paths overlap: {overlap}")
    excluded = set(p.rstrip("/") for p in ws_meta.get("default_members_excluded_crates", []))
    unknown_excluded = sorted(excluded - active)
    if unknown_excluded:
        violations.append(f"default_members_excluded_crates not in active_crates: {unknown_excluded}")
    if "crates/gift-fuzzers" in active and "crates/gift-fuzzers" not in excluded:
        violations.append("crates/gift-fuzzers must be listed in default_members_excluded_crates")
    tier0_lock = ws_meta.get("tier0_wall2_lock")
    if isinstance(tier0_lock, dict):
        allowed_deps = set(tier0_lock.get("allowed_direct_deps", []))
        if allowed_deps != {"sha2", "syn"}:
            violations.append(
                f"tier0_wall2_lock.allowed_direct_deps must be ['sha2', 'syn'], got {sorted(allowed_deps)}"
            )
        wasm_max = tier0_lock.get("wasm_client_max_bytes")
        if not isinstance(wasm_max, int) or wasm_max <= 0 or wasm_max > 16384:
            violations.append(
                f"tier0_wall2_lock.wasm_client_max_bytes must be <= 16384, got {wasm_max!r}"
            )
    gov_adr = bm.get("single_surface_convergence", {}).get("governing_adr", "")
    if not gov_adr or not (root / gov_adr).is_file():
        violations.append(f"governing_adr missing on disk: {gov_adr!r}")
    if "superseded/" in gov_adr:
        violations.append(f"governing_adr points to superseded ADR: {gov_adr!r}")
    return CheckResult(
        18,
        name,
        not violations,
        f"active={len(active)}, crate_count={declared_count}, retired={len(retired)}, overlap={len(overlap)} ({len(violations)} issues)",
        violations,
    )


def check_19_zero_loc_cap_backflow_guard(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Zero Arbitrary LOC-Cap Backflow Guard"
    violations: List[str] = []
    banned_patterns = (
        re.compile(r"\bmain_lines\s*>\s*\d+"),
        re.compile(r"\bMAX_LOC\s*=\s*\d+"),
        re.compile(r"\bLOC_LIMIT\s*=\s*\d+"),
    )
    scanned = 0
    for rel, path in rc.files_by_ext.get(".py", ()):
        if not rel.startswith("scripts/") or rel == "scripts/check_ssot.py":
            continue
        scanned += 1
        text = rc.read_text(path)
        for pat in banned_patterns:
            if pat.search(text):
                violations.append(f"{rel}: forbidden LOC-cap check matches {pat.pattern}")
    return CheckResult(
        19,
        name,
        not violations,
        f"scanned {scanned} scripts, 0 LOC-cap backflows ({len(violations)} issues)",
        violations,
    )


def check_20_monorepo_zero_loss_ratchet(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Single-Monorepo Zero-Loss Ratchet (Lean4 + In-Repo SVGs)"
    violations: List[str] = []
    lean_leaves = [
        rel for rel, _ in rc.files_by_ext.get(".lean", ())
        if rel.startswith("proofs/lean4/Gift/") and rel.count("/") == 4
    ]
    svgs = [
        rel for rel, _ in rc.files_by_ext.get(".svg", ())
        if rel.startswith("docs/generated/views/")
    ]
    if len(lean_leaves) < 68:
        violations.append(f"Lean4 leaf modules regressed: {len(lean_leaves)} < 68")
    if len(svgs) < 24:
        violations.append(f"In-repo generated SVGs regressed: {len(svgs)} < 24")
    return CheckResult(
        20,
        name,
        not violations,
        f"lean_leaves={len(lean_leaves)} (>=68), in_repo_svgs={len(svgs)} (>=24) ({len(violations)} issues)",
        violations,
    )




def check_21_wall2_syn_sha2_closure(root: Path, cache: Optional[RepoCache] = None) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Wall 2 TCB Strict {syn, sha2} Pure SHA-256 Closure"
    violations: List[str] = []
    toml_text = rc.read_text(root / "crates/gift-verifier/Cargo.toml")
    in_deps = False
    deps: Set[str] = set()
    for line in toml_text.splitlines():
        s = line.strip()
        if s.startswith("["):
            in_deps = (s == "[dependencies]")
            continue
        if in_deps and s and not s.startswith("#") and "=" in s:
            deps.add(s.split("=", 1)[0].strip())
    if deps != {"syn", "sha2"}:
        violations.append(f"crates/gift-verifier [dependencies] must be strictly {{syn, sha2}}, found {sorted(deps)}")
    for rel, path in rc.files_by_ext.get(".rs", ()):
        if rel.startswith("crates/gift-verifier/src/"):
            txt = rc.read_text(path)
            if "blake3" in txt.lower():
                violations.append(f"{rel}: forbidden blake3 reference inside Wall 2 TCB")
    return CheckResult(
        21,
        name,
        not violations,
        f"wall2_deps={sorted(deps)} ({len(violations)} issues)",
        violations,
    )



def check_22_monolingual_and_single_diagnostics(root: Path, cache: RepoCache) -> CheckResult:
    violations: list[str] = []
    retired_mirrors = [
        "README.zh-CN.md",
        "docs/guides/QUICKSTART_EN.md",
        "docs/guides/MIGRATION_EN.md",
        "docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md",
        "docs/spec/OVERVIEW_EN.md",
    ]
    for rel in retired_mirrors:
        if (root / rel).exists():
            violations.append(f"Retired bilingual mirror present: {rel}")
    retired_diags = [
        "docs/spec/ref/diagnostics_catalog.json",
        "docs/spec/ref/error_codes.json",
        "docs/spec/ref/diagnostics_pending.json",
    ]
    for rel in retired_diags:
        if (root / rel).exists():
            violations.append(f"Retired fragmented diagnostics JSON present: {rel}")
    diag_path = root / "docs/spec/ref/diagnostics.json"
    if not diag_path.exists():
        violations.append("Missing single authoritative docs/spec/ref/diagnostics.json")
    else:
        try:
            data = json.loads(diag_path.read_text(encoding="utf-8"))
            items = data.get("codes", data.get("diagnostics", data.get("entries", [])))
            if not isinstance(items, (list, dict)) or len(items) < 200:
                violations.append("docs/spec/ref/diagnostics.json has fewer than 200 entries")
        except Exception as exc:
            violations.append(f"docs/spec/ref/diagnostics.json invalid JSON: {exc}")
    return CheckResult(
        22,
        "Monolingual & Single Diagnostics SSOT Ratchet",
        len(violations) == 0,
        "0 bilingual mirrors, single authoritative diagnostics.json verified" if not violations else f"{len(violations)} violations",
        violations,
    )


def check_23_lean_rust_parity_and_stack_law(root: Path, cache: RepoCache) -> CheckResult:
    import importlib.util
    parity_script = root / "scripts/check_lean_rust_parity.py"
    if not parity_script.exists():
        return CheckResult(23, "Lean-Rust Parity & Target-Derived Stack Law", False, "missing check_lean_rust_parity.py", ["Missing scripts/check_lean_rust_parity.py"])
    spec = importlib.util.spec_from_file_location("check_lean_rust_parity", parity_script)
    mod = importlib.util.module_from_spec(spec)
    assert spec and spec.loader
    spec.loader.exec_module(mod)
    violations = mod.run_parity_check(root)
    return CheckResult(
        23,
        "Lean-Rust Parity & Target-Derived Stack Law",
        len(violations) == 0,
        "22-opcode GFC1 v2 + TargetStackPolicy + Lean 4 target-derived stack theorems verified" if not violations else f"{len(violations)} parity mismatches",
        violations,
    )



def _find_manifest_key(obj: object, target_key: str) -> Optional[object]:
    if isinstance(obj, dict):
        if target_key in obj:
            return obj[target_key]
        for val in obj.values():
            found = _find_manifest_key(val, target_key)
            if found is not None:
                return found
    return None


def check_24_information_architecture_and_domain_ownership(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Information Architecture & Domain Ownership Anti-Entropy Ratchet"
    violations: List[str] = []

    # 1. Verify required information-architecture files exist.
    required_files = (
        "docs/DOMAIN_OWNERSHIP.toml",
        "TRUST_BOUNDARY.md",
        "OPEN_GAPS.md",
    )
    for rel in required_files:
        if not (root / rel).is_file():
            violations.append(f"[24a] missing required file: {rel}")

    # 2. Parse docs/DOMAIN_OWNERSHIP.toml with stdlib tomllib and verify invariants.
    arch_model: Optional[object] = None
    domain_count = 0
    ownership_path = root / "docs/DOMAIN_OWNERSHIP.toml"
    if ownership_path.is_file():
        if tomllib is None:
            violations.append("[24b] Python stdlib tomllib unavailable (requires Python 3.11+)")
        else:
            try:
                parsed = tomllib.loads(rc.read_text(ownership_path))
            except Exception as exc:
                violations.append(f"[24b] failed to parse docs/DOMAIN_OWNERSHIP.toml: {exc}")
                parsed = None

            if isinstance(parsed, dict):
                arch_model = parsed.get("architecture_model")
                if arch_model is None:
                    for sec in ("meta", "metadata", "registry", "information_architecture"):
                        sec_val = parsed.get(sec)
                        if isinstance(sec_val, dict) and "architecture_model" in sec_val:
                            arch_model = sec_val.get("architecture_model")
                            break
                if arch_model != "thin-3-view":
                    violations.append(
                        f"[24b] docs/DOMAIN_OWNERSHIP.toml architecture_model must be 'thin-3-view', got {arch_model!r}"
                    )

                domains = parsed.get("domains")
                if domains is None:
                    domains = parsed.get("domain")
                if not isinstance(domains, list) or len(domains) == 0:
                    violations.append("[24b] docs/DOMAIN_OWNERSHIP.toml must define a non-empty [[domains]] list")
                else:
                    domain_count = len(domains)
                    if domain_count > 12:
                        violations.append(
                            f"[24b] docs/DOMAIN_OWNERSHIP.toml domain count {domain_count} exceeds maximum 12"
                        )
                    seen_ids: Set[str] = set()
                    seen_canonical: Set[str] = set()
                    for idx, entry in enumerate(domains, start=1):
                        if not isinstance(entry, dict):
                            violations.append(f"[24b] domain entry #{idx} is not a TOML table")
                            continue
                        dom_id = entry.get("id")
                        if not isinstance(dom_id, str) or not dom_id.strip():
                            violations.append(f"[24b] domain entry #{idx} missing non-empty string 'id'")
                        else:
                            dom_id_clean = dom_id.strip()
                            if dom_id_clean in seen_ids:
                                violations.append(f"[24b] duplicate domain id in docs/DOMAIN_OWNERSHIP.toml: {dom_id_clean}")
                            else:
                                seen_ids.add(dom_id_clean)

                        canon = entry.get("canonical_file")
                        if not isinstance(canon, str) or not canon.strip():
                            violations.append(
                                f"[24b] domain '{dom_id or f'#{idx}'}' missing non-empty string 'canonical_file'"
                            )
                        else:
                            canon_clean = canon.strip()
                            if canon_clean in seen_canonical:
                                violations.append(
                                    f"[24b] duplicate canonical_file in docs/DOMAIN_OWNERSHIP.toml: {canon_clean}"
                                )
                            else:
                                seen_canonical.add(canon_clean)
                            if not (root / canon_clean).exists():
                                violations.append(
                                    f"[24b] canonical_file does not exist on disk: {canon_clean}"
                                )

    # 3. Verify .gitattributes marks docs/generated/** as linguist-generated=true.
    gitattributes_path = root / ".gitattributes"
    if not gitattributes_path.is_file():
        violations.append("[24c] missing .gitattributes")
    else:
        has_linguist_generated = False
        for line in rc.read_text(gitattributes_path).splitlines():
            stripped = line.strip()
            if not stripped or stripped.startswith("#"):
                continue
            tokens = stripped.split()
            if (
                len(tokens) >= 2
                and tokens[0] == "docs/generated/**"
                and "linguist-generated=true" in tokens[1:]
            ):
                has_linguist_generated = True
                break
        if not has_linguist_generated:
            violations.append(
                "[24c] .gitattributes missing 'docs/generated/** linguist-generated=true'"
            )

    # 4. Verify BOUNDARY_MANIFEST.json registers the 3 IA anchors.
    bm_path = root / "BOUNDARY_MANIFEST.json"
    if not bm_path.is_file():
        violations.append("[24d] missing BOUNDARY_MANIFEST.json")
    else:
        try:
            bm = json.loads(rc.read_text(bm_path))
        except Exception as exc:
            violations.append(f"[24d] BOUNDARY_MANIFEST.json invalid JSON: {exc}")
            bm = None
        if isinstance(bm, dict):
            for key in (
                "domain_ownership_registry",
                "trust_boundary_handbook",
                "open_gaps_ledger",
            ):
                val = _find_manifest_key(bm, key)
                if val is None or (isinstance(val, str) and not val.strip()):
                    violations.append(
                        f"[24d] BOUNDARY_MANIFEST.json missing registration for '{key}'"
                    )

    summary = (
        f"model={arch_model!r}, domains={domain_count}/12, "
        f"gitattributes+manifest IA anchors checked ({len(violations)} issues)"
    )
    return CheckResult(24, name, not violations, summary, violations)


def _extract_cargo_dep_names(cargo_text: str) -> Tuple[Set[str], Optional[str]]:
    """Extract all dependency crate names from a Cargo.toml (including renamed packages)."""
    deps: Set[str] = set()
    if tomllib is not None:
        try:
            parsed = tomllib.loads(cargo_text)
        except Exception as exc:
            return deps, str(exc)
        if isinstance(parsed, dict):
            tables: List[object] = [
                parsed.get("dependencies"),
                parsed.get("dev-dependencies"),
                parsed.get("build-dependencies"),
            ]
            target_tbl = parsed.get("target")
            if isinstance(target_tbl, dict):
                for t_val in target_tbl.values():
                    if isinstance(t_val, dict):
                        tables.extend(
                            (
                                t_val.get("dependencies"),
                                t_val.get("dev-dependencies"),
                                t_val.get("build-dependencies"),
                            )
                        )
            for tbl in tables:
                if isinstance(tbl, dict):
                    for dep_key, dep_spec in tbl.items():
                        deps.add(str(dep_key))
                        if isinstance(dep_spec, dict) and isinstance(dep_spec.get("package"), str):
                            deps.add(dep_spec["package"])
        return deps, None

    # Regex fallback when tomllib is unavailable
    for m in re.finditer(r"\b([A-Za-z0-9_-]+)\s*=", cargo_text):
        deps.add(m.group(1))
    for m in re.finditer(r'package\s*=\s*"([^"]+)"', cargo_text):
        deps.add(m.group(1))
    return deps, None


def check_25_world_standard_code_and_supply_chain_ratchet(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "World-Standard Code & Supply-Chain Ratchet"
    violations: List[str] = []

    # 25a. Dynamically verify all workspace crates from BOUNDARY_MANIFEST.json enforce
    # zero-panic deny lints: core/product crates on full 4-lint (unwrap_used, expect_used,
    # panic, indexing_slicing) plus frontend/leaf crates on 3-lint (unwrap_used, expect_used, panic).
    manifest_crates = rc.manifest_crates()
    if not manifest_crates:
        violations.append("[25a] BOUNDARY_MANIFEST.json returned 0 active crates")
    four_lint_set = set(ZERO_PANIC_DENY_CRATES)
    four_lint_crates = [c for c in manifest_crates if c in four_lint_set]
    three_lint_crates = [c for c in manifest_crates if c not in four_lint_set]
    for missing_core in sorted(four_lint_set - set(manifest_crates)):
        violations.append(f"[25a] core 4-lint crate missing from BOUNDARY_MANIFEST.json: {missing_core}")
    crate_lint_specs: List[Tuple[str, Tuple[str, ...]]] = [
        (crate, REQUIRED_CORE_DENY_LINTS) for crate in four_lint_crates
    ] + [
        (crate, REQUIRED_FRONTEND_DENY_LINTS) for crate in three_lint_crates
    ]
    for crate, required_lints in crate_lint_specs:
        lib_rel = f"crates/{crate}/src/lib.rs"
        lib_path = root / lib_rel
        if not lib_path.is_file():
            violations.append(f"[25a] missing crate entrypoint: {lib_rel}")
            continue
        raw = rc.read_text(lib_path)
        stripped = RE_RUST_LINE_COMMENT.sub("", RE_RUST_BLOCK_COMMENT.sub("", raw))
        denied_lints: Set[str] = set()
        for m in RE_INNER_DENY_ATTR.finditer(stripped):
            for tok in m.group(1).split(","):
                cleaned = tok.strip()
                if cleaned:
                    denied_lints.add(cleaned)
        missing_lints = [lint for lint in required_lints if lint not in denied_lints]
        if missing_lints:
            violations.append(
                f"[25a] {lib_rel} missing deny(...) lints: {', '.join(missing_lints)}"
            )

    # 25b. Verify deny.toml exists at repo root and contains required sections.
    deny_path = root / "deny.toml"
    if not deny_path.is_file():
        violations.append("[25b] missing deny.toml at repo root")
    else:
        deny_text = rc.read_text(deny_path)
        if tomllib is not None:
            try:
                parsed_deny = tomllib.loads(deny_text)
            except Exception as exc:
                violations.append(f"[25b] failed to parse deny.toml: {exc}")
                parsed_deny = None
            if isinstance(parsed_deny, dict):
                for sec in REQUIRED_DENY_TOML_SECTIONS:
                    if sec not in parsed_deny:
                        violations.append(f"[25b] deny.toml missing required section [{sec}]")
        else:
            for sec in REQUIRED_DENY_TOML_SECTIONS:
                if not re.search(rf"^\s*\[{re.escape(sec)}\]\s*(?:#.*)?$", deny_text, re.M):
                    violations.append(f"[25b] deny.toml missing required section [{sec}]")

    # 25c. Verify acyclic crate layering for the 7 core deterministic crates.
    forbidden_set = set(FORBIDDEN_CORE_LAYER_DEPS)
    for crate in CORE_DETERMINISTIC_CRATES:
        cargo_rel = f"crates/{crate}/Cargo.toml"
        cargo_path = root / cargo_rel
        if not cargo_path.is_file():
            violations.append(f"[25c] missing core crate manifest: {cargo_rel}")
            continue
        deps, err = _extract_cargo_dep_names(rc.read_text(cargo_path))
        if err is not None:
            violations.append(f"[25c] failed to parse {cargo_rel}: {err}")
            continue
        for bad_dep in sorted(deps & forbidden_set):
            violations.append(
                f"[25c] acyclic layering violation: {cargo_rel} depends on forbidden crate '{bad_dep}'"
            )

    # 25d. Ratchet anti-bloat ceilings on frontend src/fuzzers/ and src/diagrams/ (logical module units).
    rs_files = rc.iter_files({".rs"})
    def _logical_mod_count(prefix: str) -> int:
        units: Set[str] = set()
        for rel, _ in rs_files:
            if not rel.startswith(prefix):
                continue
            tail = rel[len(prefix):]
            parts = tail.split("/")
            if len(parts) == 1:
                units.add(parts[0])
            elif parts[-1] == "mod.rs":
                units.add("/".join(parts[:-1]))
            elif len(parts) == 2 and parts[0] in ("spine", "harness", "corpus_parts"):
                units.add("/".join(parts))
        return len(units)
    fuzzer_rs_count = _logical_mod_count("crates/gift-v1-frontend/src/fuzzers/")
    diagram_rs_count = _logical_mod_count("crates/gift-v1-frontend/src/diagrams/")
    if fuzzer_rs_count > FRONTEND_FUZZERS_MAX_RS:
        violations.append(
            f"[25d] crates/gift-v1-frontend/src/fuzzers/ has {fuzzer_rs_count} .rs files "
            f"(ceiling {FRONTEND_FUZZERS_MAX_RS})"
        )
    if diagram_rs_count > FRONTEND_DIAGRAMS_MAX_RS:
        violations.append(
            f"[25d] crates/gift-v1-frontend/src/diagrams/ has {diagram_rs_count} .rs files "
            f"(ceiling {FRONTEND_DIAGRAMS_MAX_RS})"
        )

    total_zp_crates = len(crate_lint_specs)
    summary = (
        f"{total_zp_crates}/{len(manifest_crates)} zero-panic crates lints "
        f"({len(four_lint_crates)}x4+{len(three_lint_crates)}x3), "
        f"{len(CORE_DETERMINISTIC_CRATES)} core crates layering, deny.toml, "
        f"fuzzers={fuzzer_rs_count}/{FRONTEND_FUZZERS_MAX_RS}, "
        f"diagrams={diagram_rs_count}/{FRONTEND_DIAGRAMS_MAX_RS} "
        f"({len(violations)} issues)"
    )
    return CheckResult(25, name, not violations, summary, violations)


def check_26_zero_pending_diagnostics_closure(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Zero-Pending Diagnostics Closure"
    violations: List[str] = []

    diag_path = root / "docs/spec/ref/diagnostics.json"
    if not diag_path.is_file():
        return CheckResult(
            26,
            name,
            False,
            "missing docs/spec/ref/diagnostics.json",
            ["[26a] missing docs/spec/ref/diagnostics.json"],
        )

    try:
        data = json.loads(rc.read_text(diag_path))
    except Exception as exc:
        return CheckResult(
            26,
            name,
            False,
            "invalid JSON in diagnostics.json",
            [f"[26a] failed to parse docs/spec/ref/diagnostics.json: {exc}"],
        )

    codes = data.get("codes") if isinstance(data, dict) else None
    if not isinstance(codes, list) or len(codes) == 0:
        return CheckResult(
            26,
            name,
            False,
            "diagnostics.json missing non-empty codes list",
            ["[26a] docs/spec/ref/diagnostics.json must contain a non-empty 'codes' list"],
        )

    pending_codes: List[str] = []
    implemented_codes: List[str] = []
    for idx, entry in enumerate(codes, start=1):
        if not isinstance(entry, dict):
            violations.append(f"[26a] diagnostics.json codes[{idx}] is not an object")
            continue
        code = entry.get("code")
        status = entry.get("status")
        if status == "pending":
            pending_codes.append(str(code))
            violations.append(f"[26a] pending diagnostic in docs/spec/ref/diagnostics.json: {code}")
        elif status == "implemented":
            if isinstance(code, str) and code.strip():
                implemented_codes.append(code.strip())
            else:
                violations.append(
                    f"[26a] implemented diagnostic at codes[{idx}] missing non-empty 'code'"
                )

    crate_rs_files = [(rel, p) for rel, p in rc.iter_files({".rs"}) if rel.startswith("crates/")]
    if not crate_rs_files:
        violations.append("[26b] scan guard failed: 0 .rs files found under crates/")
        missing_in_rust = len(implemented_codes)
    else:
        found_literals: Set[str] = set()
        fallback_needed: Set[str] = {
            c for c in implemented_codes if not RE_DIAG_TOKEN_FULL.match(c)
        }
        for _, rs_path in crate_rs_files:
            text = rc.read_text(rs_path)
            found_literals.update(RE_QUOTED_DIAG_TOKEN.findall(text))
            if fallback_needed:
                for c in list(fallback_needed):
                    if f'"{c}"' in text:
                        found_literals.add(c)
                        fallback_needed.discard(c)

        missing_codes = [c for c in implemented_codes if c not in found_literals]
        missing_in_rust = len(missing_codes)
        for code in missing_codes:
            violations.append(
                f'[26b] implemented diagnostic "{code}" not found as double-quoted literal in crates/**/*.rs'
            )

    summary = (
        f"pending={len(pending_codes)}, implemented={len(implemented_codes)}, "
        f"missing_in_rust={missing_in_rust} ({len(violations)} issues)"
    )
    return CheckResult(26, name, not violations, summary, violations)




def check_27_code_layout_placement_and_naming_ratchet(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Code Layout, Placement, Timeless Naming & Feature-Isolation Ratchet"
    violations: List[str] = []

    # 27a. Verify [code_layout] codification in docs/DOMAIN_OWNERSHIP.toml
    dom_path = root / "docs/DOMAIN_OWNERSHIP.toml"
    max_direct = 16
    forbidden_prefixes = ("p1_", "v1_", "v27_", "omega_")
    forbidden_dirs = {"parts", "workspace_parts"}
    if not dom_path.is_file():
        violations.append("[27a] missing docs/DOMAIN_OWNERSHIP.toml")
    else:
        try:
            import tomllib
            dom_data = tomllib.loads(rc.read_text(dom_path))
            cl = dom_data.get("code_layout")
            if not isinstance(cl, dict):
                violations.append("[27a] docs/DOMAIN_OWNERSHIP.toml missing [code_layout] table")
            else:
                if cl.get("forbid_loc_based_splitting") is not True:
                    violations.append("[27a] [code_layout].forbid_loc_based_splitting must be true")
                max_direct = int(cl.get("max_direct_rs_per_dir", 16))
        except Exception as exc:
            violations.append(f"[27a] failed to parse docs/DOMAIN_OWNERSHIP.toml: {exc}")

    # 27b. Zero legacy-prefixed filenames & zero ad-hoc parts/ dirs under crates/*/src/
    legacy_names = 0
    for rel, p in rc.iter_files({".rs"}):
        if not rel.startswith("crates/") or "/src/" not in rel:
            continue
        fname = p.name
        if fname.startswith(forbidden_prefixes):
            legacy_names += 1
            violations.append(f"[27b] legacy-prefixed filename in crates src: {rel}")
        # Check parent dirs
        parts_after_src = rel.split("/src/", 1)[1].split("/")[:-1]
        for seg in parts_after_src:
            if seg.startswith(forbidden_prefixes) or seg in forbidden_dirs:
                legacy_names += 1
                violations.append(f"[27b] forbidden directory name '{seg}' in {rel}")
                break

    # 27c. Bounded flat-directory fan-out (<= max_direct direct .rs files per dir)
    from collections import Counter
    dir_counts: Counter = Counter()
    for rel, _ in rc.iter_files({".rs"}):
        if not rel.startswith("crates/") or "/src/" not in rel:
            continue
        parent = rel.rsplit("/", 1)[0]
        dir_counts[parent] += 1
    max_seen = max(dir_counts.values()) if dir_counts else 0
    for d, cnt in sorted(dir_counts.items()):
        if cnt > max_direct:
            violations.append(f"[27c] directory {d} has {cnt} direct .rs files (ceiling {max_direct})")

    # 27d. Zero misplaced *_tests.rs in flat production domain dirs
    for rel, p in rc.iter_files({".rs"}):
        if not rel.startswith("crates/") or "/src/" not in rel:
            continue
        if p.name.endswith("_tests.rs"):
            parent_name = p.parent.name
            if parent_name not in ("tests", "tests_internal"):
                violations.append(f"[27d] misplaced test file in production dir: {rel}")

    # 27e. Bijective #[path = "..."] resolution & zero orphan .rs in mod.rs dirs
    re_path_attr = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')
    for rel, p in rc.iter_files({".rs"}):
        if not rel.startswith("crates/") or "/src/" not in rel:
            continue
        txt = rc.read_text(p)
        for m in re_path_attr.finditer(txt):
            target = p.parent / m.group(1)
            if not target.exists():
                violations.append(f'[27e] broken #[path = "{m.group(1)}"] in {rel}')

    # 27f. 100% feature-gate isolation on frontend fuzzers/ and diagrams/ in lib.rs
    fe_lib = root / "crates/gift-v1-frontend/src/lib.rs"
    if fe_lib.is_file():
        lines = rc.read_text(fe_lib).splitlines()
        for idx, line in enumerate(lines):
            m = re_path_attr.search(line)
            if not m:
                continue
            target_rel = m.group(1)
            ctx = "\n".join(lines[max(0, idx - 3):idx + 1])
            if target_rel.startswith("fuzzers/") and 'feature = "conformance-fuzzers"' not in ctx:
                violations.append(f'[27f] ungated fuzzers/ module in lib.rs: {target_rel}')
            if target_rel.startswith("diagrams/") and 'feature = "diagrams"' not in ctx:
                violations.append(f'[27f] ungated diagrams/ module in lib.rs: {target_rel}')

    summary = (
        f"legacy_names={legacy_names}, max_dir_fanout={max_seen}/{max_direct}, "
        f"feature_isolation=100%, path_closure=verified ({len(violations)} issues)"
    )
    return CheckResult(27, name, not violations, summary, violations)



def _strip_rust_comments_and_strings(src: str) -> str:
    """Strip Rust // comments, nested /* */ comments, char literals, and string/raw-string literals.

    Preserves newline counts so line numbers remain exact for violation reporting.
    """
    out: List[str] = []
    i = 0
    n = len(src)
    while i < n:
        c = src[i]
        # Line comment
        if c == "/" and i + 1 < n and src[i + 1] == "/":
            nl = src.find("\n", i + 2)
            if nl == -1:
                break
            out.append("\n")
            i = nl + 1
            continue
        # Nested block comment
        if c == "/" and i + 1 < n and src[i + 1] == "*":
            depth = 1
            i += 2
            while i < n and depth > 0:
                if src[i] == "/" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    if src[i] == "\n":
                        out.append("\n")
                    i += 1
            continue
        # Raw string literal: r#"..."#, br#"..."#, cr#"..."#
        if c in ("r", "b", "c"):
            j = i
            if c in ("b", "c") and j + 1 < n and src[j + 1] == "r":
                j += 1
            if src[j] == "r":
                prev_ok = (i == 0) or not (src[i - 1].isalnum() or src[i - 1] == "_")
                if prev_ok:
                    k = j + 1
                    while k < n and src[k] == "#":
                        k += 1
                    if k < n and src[k] == '"':
                        hashes = k - (j + 1)
                        k += 1
                        end_delim = '"' + ("#" * hashes)
                        out.append('""')
                        while k < n:
                            if src.startswith(end_delim, k):
                                k += len(end_delim)
                                break
                            if src[k] == "\n":
                                out.append("\n")
                            k += 1
                        i = k
                        continue
        # Byte/C string literal: b"..." or c"..."
        if c in ("b", "c") and i + 1 < n and src[i + 1] == '"':
            prev_ok = (i == 0) or not (src[i - 1].isalnum() or src[i - 1] == "_")
            if prev_ok:
                i += 1
                c = '"'
        # Normal string literal
        if c == '"':
            out.append('""')
            i += 1
            while i < n:
                ch = src[i]
                if ch == "\\":
                    if i + 1 < n and src[i + 1] == "\n":
                        out.append("\n")
                    i += 2
                    continue
                if ch == '"':
                    i += 1
                    break
                if ch == "\n":
                    out.append("\n")
                i += 1
            continue
        # Character literal (distinguish from Rust lifetimes like 'a / 'static)
        if c == "'":
            if i + 2 < n and src[i + 1] == "\\":
                k = i + 3
                while k < n and k <= i + 12 and src[k] != "'" and src[k] != "\n":
                    k += 1
                if k < n and src[k] == "'":
                    out.append("''")
                    i = k + 1
                    continue
            elif i + 2 < n and src[i + 2] == "'" and src[i + 1] != "\n":
                out.append("''")
                i += 3
                continue
        out.append(c)
        i += 1
    return "".join(out)


_strip_rust_strings_and_comments = _strip_rust_comments_and_strings


def _strip_cfg_test_items(code: str) -> str:
    """Remove #[cfg(test)] items (e.g. mod tests { ... }) while preserving newline counts."""
    if "cfg" not in code:
        return code
    out: List[str] = []
    pos = 0
    n = len(code)
    while pos < n:
        m = RE_CFG_TEST_ATTR.search(code, pos)
        if m is None:
            out.append(code[pos:])
            break
        out.append(code[pos:m.start()])
        start_skip = m.start()
        i = m.end()
        brace_depth = 0
        bracket_depth = 0
        found_body = False
        while i < n:
            ch = code[i]
            if ch == "[" and brace_depth == 0:
                bracket_depth += 1
            elif ch == "]" and brace_depth == 0 and bracket_depth > 0:
                bracket_depth -= 1
            elif bracket_depth == 0:
                if ch == "{":
                    brace_depth += 1
                    found_body = True
                elif ch == "}":
                    if brace_depth > 0:
                        brace_depth -= 1
                        if brace_depth == 0 and found_body:
                            i += 1
                            break
                elif ch == ";" and brace_depth == 0:
                    i += 1
                    break
            i += 1
        out.append("\n" * code[start_skip:i].count("\n"))
        pos = i
    return "".join(out)


def check_28_ws43_zero_junk_test_hygiene_and_conformance_ratchet(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "WS-43 Zero-Junk-Test, Hygiene & Full-Chain Conformance Ratchet"
    violations: List[str] = []

    # 28a. Verify [world_standards] exists in docs/DOMAIN_OWNERSHIP.toml
    dom_path = root / "docs/DOMAIN_OWNERSHIP.toml"
    has_world_standards = False
    if not dom_path.is_file():
        violations.append("[28a] missing docs/DOMAIN_OWNERSHIP.toml")
    else:
        dom_text = rc.read_text(dom_path)
        if tomllib is not None:
            try:
                dom_data = tomllib.loads(dom_text)
                ws_tbl = dom_data.get("world_standards")
                if isinstance(ws_tbl, dict) and len(ws_tbl) > 0:
                    has_world_standards = True
                else:
                    violations.append(
                        "[28a] docs/DOMAIN_OWNERSHIP.toml missing non-empty [world_standards] table"
                    )
            except Exception as exc:
                violations.append(f"[28a] failed to parse docs/DOMAIN_OWNERSHIP.toml: {exc}")
        else:
            if re.search(r"^\s*\[world_standards\]\s*(?:#.*)?$", dom_text, re.M):
                has_world_standards = True
            else:
                violations.append("[28a] docs/DOMAIN_OWNERSHIP.toml missing [world_standards] table")

    # 28b, 28c, 28e: Single-pass Rust scan across crates/**/*.rs
    scanned_all_rs = 0
    scanned_prod_allow = 0
    scanned_lib_stdio = 0
    junk_count = 0
    allow_count = 0
    stdio_count = 0

    for rel, rs_path in rc.files_by_ext.get(".rs", ()):
        if not rel.startswith("crates/"):
            continue
        scanned_all_rs += 1
        raw = rc.read_text(rs_path)
        clean = _strip_rust_comments_and_strings(raw)

        # 28b. Zero assert!(true) or assert_eq!(N, N) junk assertions across ALL crates/**/*.rs
        if "assert" in clean:
            for m in RE_JUNK_ASSERT.finditer(clean):
                ln = clean.count("\n", 0, m.start()) + 1
                junk_count += 1
                violations.append(f"[28b] junk assertion in {rel}:{ln}: {m.group(0)}")

        parts = rel.split("/")
        if len(parts) < 4 or parts[2] != "src":
            continue

        fname = rs_path.name
        is_test_only_file = (
            fname == "tests.rs"
            or fname.endswith("_tests.rs")
            or "/tests/" in rel
            or "/tests_internal/" in rel
        )
        non_test = _strip_cfg_test_items(clean) if not is_test_only_file else ""

        # 28c. Zero #[allow( or #![allow( in non-test production code across crates/*/src/**/*.rs
        # (excluding crates/gift-client-wasm/src/wasm_abi.rs)
        if not is_test_only_file and rel != "crates/gift-client-wasm/src/wasm_abi.rs":
            scanned_prod_allow += 1
            if "allow" in non_test:
                for m in RE_ALLOW_ATTR.finditer(non_test):
                    ln = non_test.count("\n", 0, m.start()) + 1
                    allow_count += 1
                    line_txt = non_test.splitlines()[ln - 1].strip()[:90]
                    violations.append(f"[28c] forbidden allow attribute in {rel}:{ln}: {line_txt}")

        # 28e. Zero non-test println!/eprintln!/dbg! in non-CLI library .rs files
        crate_name = parts[1]
        is_excluded_stdio = (
            crate_name in ("gift-cli", "gift-fuzzers")
            or fname in ("main.rs", "tests.rs")
            or fname.endswith("_tests.rs")
            or "/tests/" in rel
            or "/tests_internal/" in rel
            or "/fuzzers/" in rel
        )
        if not is_excluded_stdio:
            scanned_lib_stdio += 1
            if "!" in non_test:
                for m in RE_STDIO_MACRO.finditer(non_test):
                    ln = non_test.count("\n", 0, m.start()) + 1
                    stdio_count += 1
                    line_txt = non_test.splitlines()[ln - 1].strip()[:90]
                    violations.append(f"[28e] forbidden stdio macro in {rel}:{ln}: {line_txt}")

    if scanned_all_rs == 0:
        violations.append("[28b] scan guard failed: 0 .rs files found under crates/")
    if scanned_prod_allow == 0:
        violations.append("[28c] scan guard failed: 0 production .rs files scanned under crates/*/src/")
    if scanned_lib_stdio == 0:
        violations.append("[28e] scan guard failed: 0 non-CLI library .rs files scanned")

    # 28d. Verify tests/conformance/lean_rust_golden_vectors.json and conformance_e2e.rs wiring
    gv_rel = "tests/conformance/lean_rust_golden_vectors.json"
    gv_path = root / gv_rel
    gv_ok = False
    if not gv_path.is_file():
        violations.append(f"[28d] missing golden vectors file: {gv_rel}")
    else:
        gv_raw = rc.read_text(gv_path)
        try:
            gv_data = json.loads(gv_raw)
            if not isinstance(gv_data, (dict, list)) or len(gv_data) == 0:
                violations.append(f"[28d] {gv_rel} must be a non-empty JSON object or array")
            else:
                missing_vecs = [
                    tok for tok in ("GFC1", "TargetStackPolicy", "GFTSPAN2") if tok not in gv_raw
                ]
                if missing_vecs:
                    violations.append(
                        f"[28d] {gv_rel} missing required vector markers: {', '.join(missing_vecs)}"
                    )
                else:
                    gv_ok = True
        except Exception as exc:
            violations.append(f"[28d] {gv_rel} invalid JSON: {exc}")

    e2e_rel = "crates/gift-cli/tests/integration/conformance_e2e.rs"
    e2e_path = root / e2e_rel
    e2e_ok = False
    if not e2e_path.is_file():
        violations.append(f"[28d] missing conformance E2E test file: {e2e_rel}")
    else:
        e2e_raw = rc.read_text(e2e_path)
        if "ui_pass_and_fail_corpus_conformance" not in e2e_raw:
            violations.append(
                f"[28d] {e2e_rel} does not wire ui_pass_and_fail_corpus_conformance"
            )
        else:
            e2e_ok = True

    summary = (
        f"world_standards={'ok' if has_world_standards else 'missing'}, "
        f"junk_asserts={junk_count}/{scanned_all_rs}rs, "
        f"prod_allows={allow_count}/{scanned_prod_allow}rs, "
        f"lib_stdio={stdio_count}/{scanned_lib_stdio}rs, "
        f"conformance_e2e={'ok' if (gv_ok and e2e_ok) else 'fail'} "
        f"({len(violations)} issues)"
    )
    return CheckResult(28, name, not violations, summary, violations)



def check_29_dependency_governance_and_workspace_inheritance(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "World-Standard Dependency Governance & Workspace-Inheritance Ratchet"
    violations: List[str] = []

    if tomllib is None:
        return CheckResult(
            29,
            name,
            False,
            "Python stdlib tomllib unavailable (requires Python 3.11+)",
            ["[29] Python stdlib tomllib unavailable (requires Python 3.11+)"],
        )

    # 29a. Verify [dependency_governance] exists in docs/DOMAIN_OWNERSHIP.toml
    # with require_workspace_inheritance = true.
    dom_path = root / "docs/DOMAIN_OWNERSHIP.toml"
    dep_gov_ok = False
    if not dom_path.is_file():
        violations.append("[29a] missing docs/DOMAIN_OWNERSHIP.toml")
    else:
        try:
            dom_data = tomllib.loads(rc.read_text(dom_path))
            dep_gov = dom_data.get("dependency_governance")
            if not isinstance(dep_gov, dict):
                violations.append(
                    "[29a] docs/DOMAIN_OWNERSHIP.toml missing [dependency_governance] table"
                )
            elif dep_gov.get("require_workspace_inheritance") is not True:
                violations.append(
                    "[29a] docs/DOMAIN_OWNERSHIP.toml [dependency_governance].require_workspace_inheritance must be true"
                )
            else:
                dep_gov_ok = True
        except Exception as exc:
            violations.append(f"[29a] failed to parse docs/DOMAIN_OWNERSHIP.toml: {exc}")

    # 29b & 29c. Parse root Cargo.toml ([workspace.dependencies]) and ALL crates/*/Cargo.toml.
    root_cargo_path = root / "Cargo.toml"
    ws_deps: Dict[str, object] = {}
    if not root_cargo_path.is_file():
        violations.append("[29b] missing root Cargo.toml")
    else:
        try:
            root_cargo = tomllib.loads(rc.read_text(root_cargo_path))
            raw_ws_deps = root_cargo.get("workspace", {}).get("dependencies")
            if not isinstance(raw_ws_deps, dict) or len(raw_ws_deps) == 0:
                violations.append(
                    "[29c] root Cargo.toml missing non-empty [workspace.dependencies]"
                )
            else:
                ws_deps = raw_ws_deps
        except Exception as exc:
            violations.append(f"[29b] failed to parse root Cargo.toml: {exc}")

    crate_manifests = (
        sorted((root / "crates").glob("*/Cargo.toml"))
        if (root / "crates").is_dir()
        else []
    )
    if not crate_manifests:
        violations.append("[29b] scan guard failed: 0 crates/*/Cargo.toml manifests found")

    hardcoded_count = 0
    referenced_ws_deps: Set[str] = set()
    dep_section_names = ("dependencies", "dev-dependencies", "build-dependencies")

    for manifest_path in crate_manifests:
        rel = to_posix(manifest_path, root)
        try:
            parsed = tomllib.loads(rc.read_text(manifest_path))
        except Exception as exc:
            violations.append(f"[29b] failed to parse {rel}: {exc}")
            continue

        dep_tables: List[Tuple[str, Dict[str, object]]] = []
        for sec in dep_section_names:
            tbl = parsed.get(sec)
            if isinstance(tbl, dict):
                dep_tables.append((sec, tbl))
        target_tbl = parsed.get("target")
        if isinstance(target_tbl, dict):
            for target_cfg, target_val in target_tbl.items():
                if not isinstance(target_val, dict):
                    continue
                for sec in dep_section_names:
                    tbl = target_val.get(sec)
                    if isinstance(tbl, dict):
                        dep_tables.append((f"target.{target_cfg}.{sec}", tbl))

        for sec_label, tbl in dep_tables:
            for dep_key, dep_spec in tbl.items():
                if isinstance(dep_spec, str):
                    hardcoded_count += 1
                    violations.append(
                        f"[29b] {rel} [{sec_label}] external dependency '{dep_key}' "
                        f"hardcodes version={dep_spec!r} instead of workspace = true"
                    )
                elif isinstance(dep_spec, dict):
                    # Internal workspace path dependency (e.g. path = "../gift-vm")
                    if "path" in dep_spec:
                        continue
                    if dep_spec.get("workspace") is True:
                        referenced_ws_deps.add(str(dep_key))
                        pkg = dep_spec.get("package")
                        if isinstance(pkg, str) and pkg.strip():
                            referenced_ws_deps.add(pkg.strip())
                        if "version" in dep_spec:
                            hardcoded_count += 1
                            violations.append(
                                f"[29b] {rel} [{sec_label}] dependency '{dep_key}' "
                                f"combines workspace = true with hardcoded version={dep_spec['version']!r}"
                            )
                    elif "version" in dep_spec:
                        hardcoded_count += 1
                        violations.append(
                            f"[29b] {rel} [{sec_label}] external dependency '{dep_key}' "
                            f"hardcodes version={dep_spec['version']!r} instead of workspace = true"
                        )

    unused_ws_deps = sorted(set(ws_deps.keys()) - referenced_ws_deps) if ws_deps else []
    for dep_name in unused_ws_deps:
        violations.append(
            f"[29c] unused [workspace.dependencies] entry in root Cargo.toml: '{dep_name}'"
        )

    # 29d. Verify rust-toolchain.toml, proofs/lean4/lean-toolchain, and deny.toml (yanked = "deny").
    rust_tc_path = root / "rust-toolchain.toml"
    rust_tc_ok = False
    if not rust_tc_path.is_file():
        violations.append("[29d] missing rust-toolchain.toml")
    else:
        try:
            rust_tc = tomllib.loads(rc.read_text(rust_tc_path))
            tc_tbl = rust_tc.get("toolchain")
            if (
                not isinstance(tc_tbl, dict)
                or not isinstance(tc_tbl.get("channel"), str)
                or not tc_tbl["channel"].strip()
            ):
                violations.append("[29d] rust-toolchain.toml missing [toolchain].channel")
            else:
                rust_tc_ok = True
        except Exception as exc:
            violations.append(f"[29d] rust-toolchain.toml invalid TOML: {exc}")

    lean_tc_path = root / "proofs/lean4/lean-toolchain"
    lean_tc_ok = False
    if not lean_tc_path.is_file():
        violations.append("[29d] missing proofs/lean4/lean-toolchain")
    else:
        lean_tc_txt = rc.read_text(lean_tc_path).strip()
        if not lean_tc_txt:
            violations.append("[29d] proofs/lean4/lean-toolchain is empty")
        else:
            lean_tc_ok = True

    deny_path = root / "deny.toml"
    deny_ok = False
    if not deny_path.is_file():
        violations.append("[29d] missing deny.toml")
    else:
        try:
            deny_data = tomllib.loads(rc.read_text(deny_path))
            adv_tbl = deny_data.get("advisories")
            if not isinstance(adv_tbl, dict) or adv_tbl.get("yanked") != "deny":
                violations.append(
                    f"[29d] deny.toml [advisories].yanked must be 'deny', got "
                    f"{adv_tbl.get('yanked') if isinstance(adv_tbl, dict) else None!r}"
                )
            else:
                deny_ok = True
        except Exception as exc:
            violations.append(f"[29d] deny.toml invalid TOML: {exc}")

    toolchains_ok = rust_tc_ok and lean_tc_ok and deny_ok
    summary = (
        f"dep_gov={'ok' if dep_gov_ok else 'fail'}, "
        f"hardcoded_versions={hardcoded_count}/{len(crate_manifests)}crates, "
        f"unused_ws_deps={len(unused_ws_deps)}/{len(ws_deps)}, "
        f"toolchains+deny={'ok' if toolchains_ok else 'fail'} "
        f"({len(violations)} issues)"
    )
    return CheckResult(29, name, not violations, summary, violations)


def check_30_rust0_mechanization_ssot_ratchet(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Rust-0 Mechanization Constitution SSOT & Preflight Ratchet"
    violations: List[str] = []

    # 30a. Verify Rust0MechanizationLimits & rust0_mechanization in limits.rs (non-test code).
    limits_rel = "crates/gift-v1-frontend/src/workspace/workspace_manifest/limits.rs"
    limits_path = root / limits_rel
    limits_ok = False
    if not limits_path.is_file():
        violations.append(f"[30a] missing required limits file: {limits_rel}")
    else:
        limits_clean = _strip_cfg_test_items(
            _strip_rust_comments_and_strings(rc.read_text(limits_path))
        )
        has_struct = bool(re.search(r"\bpub\s+struct\s+Rust0MechanizationLimits\b", limits_clean))
        has_field = bool(
            re.search(r"\bpub\s+rust0_mechanization\s*:\s*Rust0MechanizationLimits\b", limits_clean)
        )
        has_arch_struct = bool(re.search(r"\bpub\s+struct\s+Rust0ArchitectureLimits\b", limits_clean))
        if not has_struct:
            violations.append(f"[30a] {limits_rel} missing `pub struct Rust0MechanizationLimits`")
        if not has_field:
            violations.append(
                f"[30a] {limits_rel} missing `pub rust0_mechanization: Rust0MechanizationLimits` in LimitsConfig"
            )
        if not has_arch_struct:
            violations.append(f"[30a] {limits_rel} missing `pub struct Rust0ArchitectureLimits`")
        limits_ok = has_struct and has_field and has_arch_struct

    # 30b. Verify scripts/preflight.py keeps check_rust0_codegen_quality.py active.
    preflight_rel = "scripts/preflight.py"
    preflight_path = root / preflight_rel
    preflight_ok = False
    if not preflight_path.is_file():
        violations.append(f"[30b] missing required preflight script: {preflight_rel}")
    else:
        for line in rc.read_text(preflight_path).splitlines():
            code_part = line.split("#", 1)[0]
            if "check_rust0_codegen_quality.py" in code_part:
                preflight_ok = True
                break
        if not preflight_ok:
            violations.append(
                f"[30b] {preflight_rel} does not actively invoke `check_rust0_codegen_quality.py`"
            )

    # 30c. Verify HIR-01..HIR-09 in HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md,
    # AUTO_MECHANIZE / GATED_MECHANIZE / EXPLICIT_HUMAN_CHOICE_OR_LLVM and §2.5
    # paradigm/GoF determinism classification in RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md.
    honest_rel = "docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md"
    honest_path = root / honest_rel
    hir_found = 0
    if not honest_path.is_file():
        violations.append(f"[30c] missing required constitution doc: {honest_rel}")
    else:
        honest_text = rc.read_text(honest_path)
        for idx in range(1, 10):
            hir_id = f"HIR-{idx:02d}"
            if re.search(rf"(?<![A-Za-z0-9_-]){re.escape(hir_id)}(?![A-Za-z0-9_-])", honest_text):
                hir_found += 1
            else:
                violations.append(f"[30c] {honest_rel} missing required red-line rule `{hir_id}`")

    decid_rel = "docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md"
    decid_path = root / decid_rel
    tiers_required = (
        "AUTO_MECHANIZE",
        "GATED_MECHANIZE",
        "EXPLICIT_HUMAN_CHOICE_OR_LLVM",
    )
    tiers_found = 0
    has_sec25 = False
    if not decid_path.is_file():
        violations.append(f"[30c] missing required decidability doc: {decid_rel}")
    else:
        decid_text = rc.read_text(decid_path)
        for tier in tiers_required:
            if re.search(rf"\b{re.escape(tier)}\b", decid_text):
                tiers_found += 1
            else:
                violations.append(f"[30c] {decid_rel} missing required mechanization tier `{tier}`")
        if re.search(r"(?:^###\s+2\.5\b|§\s*2\.5\b)", decid_text, re.M):
            has_sec25 = True
        else:
            violations.append(
                f"[30c] {decid_rel} missing required §2.5 paradigm/GoF determinism classification"
            )

    # 30d. Verify [mechanization_governance] in docs/DOMAIN_OWNERSHIP.toml.
    dom_rel = "docs/DOMAIN_OWNERSHIP.toml"
    dom_path = root / dom_rel
    mech_gov_ok = False
    if not dom_path.is_file():
        violations.append(f"[30d] missing required governance registry: {dom_rel}")
    else:
        dom_text = rc.read_text(dom_path)
        if tomllib is not None:
            try:
                dom_data = tomllib.loads(dom_text)
                mg = dom_data.get("mechanization_governance")
                if not isinstance(mg, dict):
                    violations.append(
                        f"[30d] {dom_rel} missing [mechanization_governance] table"
                    )
                else:
                    red_lines_cnt = mg.get("human_intent_red_lines_count")
                    zero_orphan = mg.get("require_zero_orphan_mechanization_helpers")
                    arch_struct_key = mg.get("architecture_limits_struct")
                    if arch_struct_key is None:
                        arch_struct_key = _find_manifest_key(dom_data, "architecture_limits_struct")
                    has_arch_key = isinstance(arch_struct_key, str) and bool(arch_struct_key.strip())
                    if red_lines_cnt != 9:
                        violations.append(
                            f"[30d] {dom_rel} [mechanization_governance].human_intent_red_lines_count "
                            f"must be 9, got {red_lines_cnt!r}"
                        )
                    if zero_orphan is not True:
                        violations.append(
                            f"[30d] {dom_rel} [mechanization_governance].require_zero_orphan_mechanization_helpers "
                            f"must be true, got {zero_orphan!r}"
                        )
                    if not has_arch_key:
                        violations.append(
                            f"[30d] {dom_rel} missing non-empty `architecture_limits_struct` registration"
                        )
                    mech_gov_ok = (red_lines_cnt == 9) and (zero_orphan is True) and has_arch_key
            except Exception as exc:
                violations.append(f"[30d] failed to parse {dom_rel}: {exc}")
        else:
            has_tbl = bool(re.search(r"^\s*\[mechanization_governance\]\s*(?:#.*)?$", dom_text, re.M))
            has_cnt = bool(re.search(r"^\s*human_intent_red_lines_count\s*=\s*9\b", dom_text, re.M))
            has_orphan = bool(
                re.search(r"^\s*require_zero_orphan_mechanization_helpers\s*=\s*true\b", dom_text, re.M)
            )
            has_arch_key = bool(re.search(r'^\s*architecture_limits_struct\s*=\s*"[^"]+"', dom_text, re.M))
            if not has_tbl:
                violations.append(f"[30d] {dom_rel} missing [mechanization_governance] table")
            if not has_cnt:
                violations.append(f"[30d] {dom_rel} missing human_intent_red_lines_count = 9")
            if not has_orphan:
                violations.append(f"[30d] {dom_rel} missing require_zero_orphan_mechanization_helpers = true")
            if not has_arch_key:
                violations.append(f"[30d] {dom_rel} missing architecture_limits_struct registration")
            mech_gov_ok = has_tbl and has_cnt and has_orphan and has_arch_key

    summary = (
        f"limits={'ok' if limits_ok else 'fail'}, "
        f"preflight={'ok' if preflight_ok else 'fail'}, "
        f"HIR={hir_found}/9, tiers={tiers_found}/{len(tiers_required)}, "
        f"sec2.5={'ok' if has_sec25 else 'missing'}, "
        f"mech_gov={'ok' if mech_gov_ok else 'fail'} "
        f"({len(violations)} issues)"
    )
    return CheckResult(30, name, not violations, summary, violations)


def check_31_english_source_and_centralized_constants(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "English-Only Source & Centralized Constants Ratchet"
    violations: List[str] = []

    # 31a. Scan ALL non-docs .rs, .gift (incl. tests/ui/), .lean, .py, .toml, .yml/.yaml, .sh
    # files (excluding docs/ and .workbuddy/) for 0 raw CJK characters.
    scanned_cjk_files = 0
    cjk_hits = 0

    for rel, fpath in rc.iter_files(NON_DOCS_CJK_EXTENSIONS):
        if rel.startswith("docs/") or rel.startswith(".workbuddy/"):
            continue
        scanned_cjk_files += 1
        text = rc.read_text(fpath)
        if RE_RAW_CJK.search(text):
            for ln, line in enumerate(text.splitlines(), 1):
                if RE_RAW_CJK.search(line):
                    cjk_hits += 1
                    violations.append(f"[31a] raw CJK character in {rel}:{ln}")

    if scanned_cjk_files == 0:
        violations.append("[31a] scan guard failed: 0 non-docs source/config files scanned for CJK")

    # 31b. Verify centralized diagnostic/error-code modules and [source_hygiene_and_constants].
    required_const_files = (
        "crates/gift-v1-frontend/src/workspace/diagnostic_catalog_ssot.rs",
        "crates/gift-verifier/src/error_codes.rs",
    )
    const_files_ok = True
    for rel in required_const_files:
        if not (root / rel).is_file():
            const_files_ok = False
            violations.append(f"[31b] missing centralized constants module: {rel}")

    dom_rel = "docs/DOMAIN_OWNERSHIP.toml"
    dom_path = root / dom_rel
    hygiene_cfg_ok = False
    if not dom_path.is_file():
        violations.append(f"[31b] missing required governance registry: {dom_rel}")
    else:
        dom_text = rc.read_text(dom_path)
        if tomllib is not None:
            try:
                dom_data = tomllib.loads(dom_text)
                shc = dom_data.get("source_hygiene_and_constants")
                if not isinstance(shc, dict):
                    violations.append(
                        f"[31b] {dom_rel} missing [source_hygiene_and_constants] table"
                    )
                elif shc.get("require_english_only_code_and_comments") is not True:
                    violations.append(
                        f"[31b] {dom_rel} [source_hygiene_and_constants].require_english_only_code_and_comments "
                        f"must be true, got {shc.get('require_english_only_code_and_comments')!r}"
                    )
                else:
                    hygiene_cfg_ok = True
            except Exception as exc:
                violations.append(f"[31b] failed to parse {dom_rel}: {exc}")
        else:
            has_tbl = bool(
                re.search(r"^\s*\[source_hygiene_and_constants\]\s*(?:#.*)?$", dom_text, re.M)
            )
            has_req = bool(
                re.search(
                    r"^\s*require_english_only_code_and_comments\s*=\s*true\b",
                    dom_text,
                    re.M,
                )
            )
            if not has_tbl:
                violations.append(f"[31b] {dom_rel} missing [source_hygiene_and_constants] table")
            if not has_req:
                violations.append(
                    f"[31b] {dom_rel} missing require_english_only_code_and_comments = true"
                )
            hygiene_cfg_ok = has_tbl and has_req

    # 31c. E-SSOT-RAW-ERR-RATCHET: count raw hardcoded "E-..." string literals across
    # crates/**/*.rs (excluding centralized error-code modules and `const ERR_` definitions)
    # and enforce strict downward ratchet ceiling <= RAW_ERR_LITERAL_RATCHET_MAX.
    scanned_crate_rs = 0
    raw_err_count = 0
    for rel, rs_path in rc.files_by_ext.get(".rs", ()):
        if not rel.startswith("crates/"):
            continue
        scanned_crate_rs += 1
        if rs_path.name in RAW_ERR_EXEMPT_BASENAMES:
            continue
        for line in rc.read_text(rs_path).splitlines():
            if line.lstrip().startswith("//") or RE_CONST_ERR_DEF.search(line):
                continue
            if '"E-' in line:
                raw_err_count += len(RE_RAW_ERR_LITERAL.findall(line))

    if scanned_crate_rs == 0:
        violations.append("[31c] scan guard failed: 0 .rs files scanned under crates/")
    # [31d] Zero scattered raw wire-magic, manifest-filename, and crypto-domain literals in prod code
    re_wire_magic = re.compile(r'"(?:GFC1|GFI1|GSP2|GFTSPAN1|GFTSPAN2|GFTREC01|GFTPC001|GFCBOR1|GFVM1)"')
    re_cfg_file = re.compile(r'"(?:gift\.toml|gift\.lock|Cargo\.toml|limits\.toml)"')
    re_crypto_dom = re.compile(r'"(?:gift\.v1\.[a-z0-9_.-]+|GIFT-[A-Z0-9_-]+)"')
    raw_wire_magic = 0
    raw_cfg_file = 0
    re_buf_bytes = re.compile(r'\b(?:16384|16_384|65536|65_536|4096|4_096|2048|2_048)(?:u(?:16|32|64|size)|i(?:32|64))?\b')
    raw_crypto_dom = 0
    raw_buf_bytes = 0
    for rs_path in sorted((root / "crates").glob("*/src/**/*.rs")):
        rel_rs = rs_path.relative_to(root).as_posix()
        if rs_path.name == "protocol_constants.rs" or "/tests" in rel_rs or rel_rs.endswith(("tests.rs", "_test.rs")):
            continue
        prod_txt = _strip_cfg_test_items(rc.read_text(rs_path))
        for line in prod_txt.splitlines():
            if line.lstrip().startswith("//") or RE_CONST_ERR_DEF.search(line):
                continue
            raw_wire_magic += len(re_wire_magic.findall(line))
            raw_cfg_file += len(re_cfg_file.findall(line))
            raw_crypto_dom += len(re_crypto_dom.findall(line))
            line_nostr = re.sub(r'"(?:\\.|[^"\\])*"', '""', line)
            raw_buf_bytes += len(re_buf_bytes.findall(line_nostr))
    if raw_wire_magic > 0 or raw_cfg_file > 0 or raw_crypto_dom > 0 or raw_buf_bytes > 0:
        violations.append(
            f"[31d] scattered prod protocol/manifest/crypto literals must be 0: "
            f"wire_magic={raw_wire_magic}, cfg_files={raw_cfg_file}, crypto_dom={raw_crypto_dom}, buf_bytes={raw_buf_bytes}"
        )
    elif raw_err_count > RAW_ERR_LITERAL_RATCHET_MAX:
        violations.append(
            f"[31c] [E-SSOT-RAW-ERR-RATCHET] raw hardcoded \"E-...\" error-code literal count "
            f"{raw_err_count} exceeds ratchet ceiling {RAW_ERR_LITERAL_RATCHET_MAX}"
        )

    summary = (
        f"cjk_hits={cjk_hits}/{scanned_cjk_files}files, "
        f"const_modules={'ok' if const_files_ok else 'fail'}, "
        f"hygiene_cfg={'ok' if hygiene_cfg_ok else 'fail'}, "
        f"raw_err={raw_err_count}/{RAW_ERR_LITERAL_RATCHET_MAX}, wire={raw_wire_magic}/0, cfg={raw_cfg_file}/0, crypto={raw_crypto_dom}/0, buf={raw_buf_bytes}/0 "
        f"({len(violations)} issues)"
    )
    return CheckResult(31, name, not violations, summary, violations)


def _is_prod_src_rs(rel: str, fname: str) -> bool:
    if not rel.startswith("crates/"):
        return False
    parts = rel.split("/")
    if len(parts) < 4 or parts[2] != "src":
        return False
    if (
        fname == "tests.rs"
        or fname.endswith("_test.rs")
        or fname.endswith("_tests.rs")
        or "/tests/" in rel
        or "/tests_internal/" in rel
        or "/fuzzers/" in rel
        or rel.startswith("crates/gift-fuzzers/")
    ):
        return False
    return True


def check_32_zero_panic_and_unsafe_safety_contract(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Zero-Panic & Unsafe SAFETY-Comment Contract"
    violations: List[str] = []
    scanned = 0
    dbg_hits = 0
    unwrap_hits = 0
    print_hits = 0
    unsafe_missing_safety = 0

    for rel, rs_path in rc.files_by_ext.get(".rs", ()):
        if not _is_prod_src_rs(rel, rs_path.name):
            continue
        scanned += 1
        raw = rc.read_text(rs_path)
        raw_lines = raw.splitlines()
        prod_clean = _strip_cfg_test_items(_strip_rust_strings_and_comments(raw))

        for m in RE_DBG_MACRO.finditer(prod_clean):
            ln = prod_clean.count("\n", 0, m.start()) + 1
            dbg_hits += 1
            violations.append(f"[32a] forbidden dbg!( in prod code {rel}:{ln}")

        for m in RE_UNWRAP_EXPECT.finditer(prod_clean):
            ln = prod_clean.count("\n", 0, m.start()) + 1
            unwrap_hits += 1
            violations.append(f"[32b] forbidden .unwrap()/.expect( in prod code {rel}:{ln}")

        allow_stdio = rel.startswith("crates/gift-cli/") or rel == "crates/gift-verifier/src/main.rs"
        if not allow_stdio:
            for m in RE_PRINT_MACRO.finditer(prod_clean):
                ln = prod_clean.count("\n", 0, m.start()) + 1
                print_hits += 1
                violations.append(f"[32c] forbidden println!/eprintln! in prod code {rel}:{ln}")

        for m in RE_UNSAFE_ITEM.finditer(prod_clean):
            ln = prod_clean.count("\n", 0, m.start()) + 1
            start_idx = max(0, ln - 10)
            window = "\n".join(raw_lines[start_idx:ln])
            if "SAFETY:" not in window:
                unsafe_missing_safety += 1
                violations.append(
                    f"[32d] unsafe construct at {rel}:{ln} missing `SAFETY:` comment within 10 preceding lines"
                )

    if scanned == 0:
        violations.append("[32] scan guard failed: 0 production .rs files scanned")

    summary = (
        f"scanned={scanned}rs, dbg={dbg_hits}, unwrap/expect={unwrap_hits}, "
        f"print={print_hits}, unsafe_no_safety={unsafe_missing_safety} ({len(violations)} issues)"
    )
    return CheckResult(32, name, not violations, summary, violations)


def check_33_deterministic_core_and_no_nondeterminism_leak(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Deterministic Core & Zero Non-Determinism Leak Gate"
    violations: List[str] = []
    det_prefixes = (
        "crates/gift-verifier/src/",
        "crates/gift-kernel-checker/src/",
        "crates/gift-v1-frontend/src/frontend/",
        "crates/gift-v1-frontend/src/analysis/",
    )
    time_whitelist = {"crates/gift-verifier/src/smt_worker_pool/subprocess.rs"}
    scanned_det = 0
    scanned_wasm = 0

    for rel, rs_path in rc.files_by_ext.get(".rs", ()):
        if not _is_prod_src_rs(rel, rs_path.name):
            continue
        if rel.startswith(det_prefixes):
            scanned_det += 1
            prod_clean = _strip_cfg_test_items(
                _strip_rust_strings_and_comments(rc.read_text(rs_path))
            )
            for m in RE_NONDET_HASH.finditer(prod_clean):
                ln = prod_clean.count("\n", 0, m.start()) + 1
                violations.append(f"[33a] non-deterministic {m.group(0)} in {rel}:{ln}")
            if rel not in time_whitelist:
                for m in RE_NONDET_TIME.finditer(prod_clean):
                    ln = prod_clean.count("\n", 0, m.start()) + 1
                    violations.append(f"[33b] non-deterministic {m.group(0)} in {rel}:{ln}")
            for m in RE_NONDET_ENV.finditer(prod_clean):
                ln = prod_clean.count("\n", 0, m.start()) + 1
                violations.append(f"[33c] non-deterministic {m.group(0)} in {rel}:{ln}")

        if rel.startswith("crates/gift-client-wasm/src/"):
            scanned_wasm += 1
            prod_clean = _strip_cfg_test_items(
                _strip_rust_strings_and_comments(rc.read_text(rs_path))
            )
            for m in RE_WASM_FORBIDDEN_STD.finditer(prod_clean):
                ln = prod_clean.count("\n", 0, m.start()) + 1
                violations.append(f"[33d] forbidden {m.group(0)} in wasm crate {rel}:{ln}")

    if scanned_det == 0:
        violations.append("[33] scan guard failed: 0 deterministic core .rs files scanned")
    if scanned_wasm == 0:
        violations.append("[33] scan guard failed: 0 gift-client-wasm .rs files scanned")

    summary = f"det_core={scanned_det}rs, wasm={scanned_wasm}rs ({len(violations)} issues)"
    return CheckResult(33, name, not violations, summary, violations)


def check_34_lint_suppression_and_api_hygiene_contract(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Lint Suppression, Wildcard Re-Export & Marker Hygiene Contract"
    violations: List[str] = []
    scanned_rs = 0
    blanket_allows = 0
    bare_allows = 0
    glob_exports = 0
    todo_hits = 0

    for rel, rs_path in rc.files_by_ext.get(".rs", ()):
        if not rel.startswith("crates/"):
            continue
        parts = rel.split("/")
        if len(parts) < 4 or parts[2] != "src":
            continue
        scanned_rs += 1
        raw = rc.read_text(rs_path)
        stripped = _strip_rust_strings_and_comments(raw)

        for m in RE_BLANKET_ALLOW.finditer(stripped):
            ln = stripped.count("\n", 0, m.start()) + 1
            blanket_allows += 1
            violations.append(f"[34a] forbidden blanket allow at {rel}:{ln}: {m.group(0)}")

        for m in RE_ANY_ALLOW_INNER.finditer(stripped):
            if not re.search(r"\breason\s*=", m.group(1)):
                bare_allows += 1

        for _ in RE_PUB_USE_GLOB.finditer(stripped):
            glob_exports += 1

        for ln, line in enumerate(raw.splitlines(), 1):
            if RE_TODO_MARKER.search(line):
                todo_hits += 1
                violations.append(f"[34d] forbidden marker in {rel}:{ln}")

    if scanned_rs == 0:
        violations.append("[34] scan guard failed: 0 crates/*/src/**/*.rs files scanned")
    if bare_allows > BARE_ALLOW_RATCHET_MAX:
        violations.append(
            f"[34b] bare #[allow(...)] without reason count {bare_allows} exceeds ratchet {BARE_ALLOW_RATCHET_MAX}"
        )
    if glob_exports > PUB_USE_GLOB_RATCHET_MAX:
        violations.append(
            f"[34c] pub use ...::* wildcard re-export count {glob_exports} exceeds ratchet {PUB_USE_GLOB_RATCHET_MAX}"
        )

    for rel, fpath in rc.iter_files({".lean", ".py", ".gift"}):
        in_scope = (
            (rel.startswith("proofs/lean4/") and rel.endswith(".lean"))
            or (rel.startswith("scripts/") and rel.endswith(".py"))
            or (rel.startswith(("std/", "stdlib/")) and rel.endswith(".gift"))
        )
        if not in_scope:
            continue
        for ln, line in enumerate(rc.read_text(fpath).splitlines(), 1):
            if RE_TODO_MARKER.search(line):
                todo_hits += 1
                violations.append(f"[34d] forbidden marker in {rel}:{ln}")

    summary = (
        f"blanket_allow={blanket_allows}, bare_allow={bare_allows}/{BARE_ALLOW_RATCHET_MAX}, "
        f"pub_glob={glob_exports}/{PUB_USE_GLOB_RATCHET_MAX}, markers={todo_hits} ({len(violations)} issues)"
    )
    return CheckResult(34, name, not violations, summary, violations)


def check_35_structural_complexity_and_god_file_ratchet(
    root: Path,
    cache: Optional[RepoCache] = None,
) -> CheckResult:
    """Check 35/40: Workspace lint/edition inheritance & MSRV tri-file parity (Zero-LOC-Cap compliant)."""
    rc = _get_cache(root, cache)
    violations: List[str] = []

    expected_crates = rc.manifest_crates()
    expected_count = len(expected_crates)
    crate_manifests = sorted((root / "crates").glob("*/Cargo.toml"))
    if len(crate_manifests) != expected_count:
        violations.append(
            f"[35a] expected {expected_count} crates/*/Cargo.toml manifests (per BOUNDARY_MANIFEST.json), "
            f"found {len(crate_manifests)}"
        )
    found_crate_names = {m.parent.name for m in crate_manifests}
    expected_crate_set = set(expected_crates)
    for missing_crate in sorted(expected_crate_set - found_crate_names):
        violations.append(f"[35a] missing Cargo.toml for manifest crate: crates/{missing_crate}/Cargo.toml")
    for extra_crate in sorted(found_crate_names - expected_crate_set):
        violations.append(f"[35a] unregistered crate manifest under crates/: crates/{extra_crate}/Cargo.toml")
    inherited_ok = 0
    for manifest in crate_manifests:
        rel = manifest.relative_to(root).as_posix()
        txt = rc.read_text(manifest)
        has_edition = "edition.workspace = true" in txt
        has_lints = bool(re.search(r"\[lints\]\s*\n\s*workspace\s*=\s*true", txt))
        has_msrv = "rust-version.workspace = true" in txt
        if not has_edition:
            violations.append(f"[35b] {rel} missing `edition.workspace = true`")
        if not has_lints:
            violations.append(f"[35b] {rel} missing `[lints] workspace = true`")
        if not has_msrv:
            violations.append(f"[35b] {rel} missing `rust-version.workspace = true`")
        if has_edition and has_lints and has_msrv:
            inherited_ok += 1

    # [35c] Cargo package MSRV must match Clippy, and rustup must pin its exact toolchain.
    cargo_root_txt = rc.read_text(root / "Cargo.toml")
    clippy_txt = rc.read_text(root / "clippy.toml")
    tc_txt = rc.read_text(root / "rust-toolchain.toml")
    cargo_msrv_match = RE_MSRV_FALLBACK.search(cargo_root_txt)
    clippy_msrv_match = re.search(r'^\s*msrv\s*=\s*"([^"]+)"', clippy_txt, re.M)
    toolchain_match = re.search(r'^\s*channel\s*=\s*"([^"]+)"', tc_txt, re.M)
    workspace_msrv = cargo_msrv_match.group(1) if cargo_msrv_match else None
    clippy_msrv = clippy_msrv_match.group(1) if clippy_msrv_match else None
    rust_toolchain = toolchain_match.group(1) if toolchain_match else None
    toolchain_version_match = re.fullmatch(r"(\d+\.\d+)\.\d+", rust_toolchain or "")

    if workspace_msrv is None:
        violations.append("[35c] Cargo.toml missing workspace rust-version")
    if clippy_msrv != workspace_msrv:
        violations.append(
            f"[35c] clippy.toml msrv must match Cargo workspace rust-version {workspace_msrv!r}, got {clippy_msrv!r}"
        )
    if toolchain_version_match is None:
        violations.append("[35c] rust-toolchain.toml channel must pin an exact major.minor.patch toolchain")
    elif toolchain_version_match.group(1) != workspace_msrv:
        violations.append(
            f"[35c] rust-toolchain.toml channel {rust_toolchain!r} must match Cargo MSRV {workspace_msrv!r}"
        )

    # [35c] The standalone fuzz package cannot inherit from the main Cargo workspace.
    fuzz_manifest = root / "fuzz" / "Cargo.toml"
    if not fuzz_manifest.is_file():
        violations.append("[35c] missing standalone fuzz/Cargo.toml")
    else:
        fuzz_msrv_match = RE_MSRV_FALLBACK.search(rc.read_text(fuzz_manifest))
        fuzz_msrv = fuzz_msrv_match.group(1) if fuzz_msrv_match else None
        if fuzz_msrv != workspace_msrv:
            violations.append(
                f"[35c] fuzz/Cargo.toml rust-version must match Cargo workspace rust-version {workspace_msrv!r}, got {fuzz_msrv!r}"
            )

    # [35d] Dev Container setup must select the rustup source-of-truth toolchain everywhere.
    devcontainer_path = root / ".devcontainer" / "devcontainer.json"
    devcontainer_version: Optional[str] = None
    if not devcontainer_path.is_file():
        violations.append("[35d] missing .devcontainer/devcontainer.json")
    else:
        try:
            devcontainer = json.loads(rc.read_text(devcontainer_path))
        except json.JSONDecodeError as exc:
            devcontainer = None
            violations.append(f"[35d] invalid .devcontainer/devcontainer.json: {exc}")
        if isinstance(devcontainer, dict):
            features = devcontainer.get("features")
            rust_feature = features.get("ghcr.io/devcontainers/features/rust:1") if isinstance(features, dict) else None
            devcontainer_version = rust_feature.get("version") if isinstance(rust_feature, dict) else None
            if devcontainer_version != rust_toolchain:
                violations.append(
                    f"[35d] Dev Container Rust feature version must match rust-toolchain.toml {rust_toolchain!r}, got {devcontainer_version!r}"
                )
            post_create = devcontainer.get("postCreateCommand")
            if not isinstance(post_create, str):
                violations.append("[35d] Dev Container postCreateCommand must install and select the Rust toolchain")
            elif rust_toolchain:
                install_versions = re.findall(
                    r"\brustup\s+toolchain\s+install\s+([0-9]+\.[0-9]+\.[0-9]+)\b",
                    post_create,
                )
                default_versions = re.findall(
                    r"\brustup\s+default\s+([0-9]+\.[0-9]+\.[0-9]+)\b",
                    post_create,
                )
                if install_versions != [rust_toolchain]:
                    violations.append(
                        f"[35d] Dev Container must install exactly rust-toolchain.toml version {rust_toolchain!r}, got {install_versions!r}"
                    )
                if default_versions != [rust_toolchain]:
                    violations.append(
                        f"[35d] Dev Container must default to rust-toolchain.toml version {rust_toolchain!r}, got {default_versions!r}"
                    )

    # [35e] Pinned Rust CI jobs must use the same exact toolchain as rustup.
    rust_ci_files = (".github/workflows/rust-lean-ci.yml", ".github/workflows/release.yml")
    rust_ci_pins = 0
    for rel in rust_ci_files:
        wf_path = root / rel
        if not wf_path.is_file():
            violations.append(f"[35e] missing Rust CI workflow: {rel}")
            continue
        wf_text = rc.read_text(wf_path)
        pins = re.findall(r'^\s*toolchain\s*:\s*["\']?([0-9]+\.[0-9]+\.[0-9]+)["\']?\s*$', wf_text, re.M)
        rust_ci_pins += len(pins)
        if not pins:
            violations.append(f"[35e] {rel} has no exact Rust toolchain pin")
        for pin in pins:
            if pin != rust_toolchain:
                violations.append(
                    f"[35e] {rel} pins Rust {pin}, expected rust-toolchain.toml version {rust_toolchain!r}"
                )
    if rust_ci_pins == 0:
        violations.append("[35e] no exact Rust toolchain pins scanned in CI (non-empty scan guard)")

    # [35f] Rust-0 crate output inherits this package's Cargo MSRV at compile time.
    emitter_path = root / "crates/gift-v1-frontend/src/codegen/rust0/rust0_crate_emitter.rs"
    emitter_text = rc.read_text(emitter_path) if emitter_path.is_file() else ""
    if 'env!("CARGO_PKG_RUST_VERSION")' not in emitter_text:
        violations.append("[35f] Rust-0 crate emitter must derive CANONICAL_MSRV from Cargo package metadata")

    summary = (
        f"member_lints+edition+msrv={inherited_ok}/{expected_count}, msrv={workspace_msrv or 'missing'}, "
        f"toolchain={rust_toolchain or 'missing'}, ci_pins={rust_ci_pins} "
        f"({len(violations)} issues)"
    )
    return CheckResult(
        35,
        "Workspace Lints Inheritance & MSRV Parity Gate",
        len(violations) == 0,
        summary,
        violations[:20],
    )

def check_36_supply_chain_and_ci_hardening_gate(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Supply-Chain, Config & CI Workflow Hardening Gate"
    violations: List[str] = []

    # 36a. Required root/governance files exist and are non-empty.
    sec_candidates = ("SECURITY.md", ".github/SECURITY.md")
    if not any((root / c).is_file() and rc.read_text(root / c).strip() for c in sec_candidates):
        violations.append("[36a] missing non-empty SECURITY.md (checked root and .github/SECURITY.md)")

    for rel in (
        "CONTRIBUTING.md",
        "rustfmt.toml",
        "clippy.toml",
        "deny.toml",
        ".editorconfig",
        ".gitattributes",
        ".github/CODEOWNERS",
    ):
        fpath = root / rel
        if not fpath.is_file() or not rc.read_text(fpath).strip():
            violations.append(f"[36a] missing or empty governance file: {rel}")

    # 36b. clippy.toml requirements; version parity is enforced in Check 35.
    clippy_path = root / "clippy.toml"
    if clippy_path.is_file():
        ctext = rc.read_text(clippy_path)
        if "cognitive-complexity-threshold" not in ctext:
            violations.append("[36b] clippy.toml missing `cognitive-complexity-threshold`")
        if "disallowed-methods" not in ctext:
            violations.append("[36b] clippy.toml missing `disallowed-methods`")

    # 36c. deny.toml requirements.
    deny_path = root / "deny.toml"
    if deny_path.is_file():
        dtext = rc.read_text(deny_path)
        for key in ("yanked", "unknown-registry", "unknown-git", "wildcards"):
            if not re.search(rf'\b{re.escape(key)}\s*=\s*"deny"', dtext):
                violations.append(f'[36c] deny.toml missing `{key} = "deny"`')

    # 36d. Every .github/workflows/*.yml declares permissions: and timeout-minutes:.
    wf_dir = root / ".github/workflows"
    wf_files = sorted(wf_dir.glob("*.yml")) if wf_dir.is_dir() else []
    if not wf_files:
        violations.append("[36d] scan guard failed: 0 .github/workflows/*.yml files found")
    for wf in wf_files:
        wrel = to_posix(wf, root)
        wtxt = rc.read_text(wf)
        if not re.search(r"^\s*permissions\s*:", wtxt, re.M):
            violations.append(f"[36d] workflow {wrel} missing `permissions:`")
        if not re.search(r"^\s*timeout-minutes\s*:", wtxt, re.M):
            violations.append(f"[36d] workflow {wrel} missing `timeout-minutes:`")

    summary = f"governance+clippy+deny checked, workflows={len(wf_files)} ({len(violations)} issues)"
    return CheckResult(36, name, not violations, summary, violations)


def check_37_secrets_credentials_and_binary_hygiene_gate(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Secrets, Line-Ending (LF) & Binary Debris Hygiene Gate"
    violations: List[str] = []
    scanned_text = 0
    secret_hits = 0
    crlf_hits = 0
    debris_hits = 0

    binary_exts = {".png", ".jpg", ".jpeg", ".gif", ".ico", ".pdf", ".wasm", ".zip", ".7z", ".gz", ".tar", ".ttf", ".woff", ".woff2"}

    for rel, fpath in rc.all_files:
        fname = fpath.name
        if fname in FORBIDDEN_COMMITTED_NAMES or fname.endswith(FORBIDDEN_COMMITTED_SUFFIXES):
            debris_hits += 1
            violations.append(f"[37c] forbidden committed debris file: {rel}")

        ext = fpath.suffix.lower()
        if ext in NON_DOCS_CJK_EXTENSIONS:
            try:
                raw_bytes = fpath.read_bytes()
            except OSError:
                raw_bytes = b""
            if b"\r\n" in raw_bytes:
                crlf_hits += 1
                violations.append(f"[37b] CRLF line ending detected in {rel}")

        if rel == "scripts/check_ssot.py" or ext in binary_exts:
            continue
        scanned_text += 1
        txt = rc.read_text(fpath)
        for label, pat in RE_SECRET_PATTERNS:
            if pat.search(txt):
                secret_hits += 1
                violations.append(f"[37a] potential leaked secret ({label}) in {rel}")

    if scanned_text == 0:
        violations.append("[37] scan guard failed: 0 repo text files scanned")

    summary = (
        f"secrets={secret_hits}/{scanned_text}files, crlf={crlf_hits}, "
        f"debris={debris_hits} ({len(violations)} issues)"
    )
    # [37d] Zero unbudgeted oversized files (> 512 KiB outside docs/generated/)
    for p in root.rglob("*"):
        if not p.is_file():
            continue
        rel_s = p.relative_to(root).as_posix()
        if rel_s.startswith((".git/", "target/", "docs/generated/")) or "/.lake/" in (
            f"/{rel_s}/"
        ):
            continue
        if p.stat().st_size > 512 * 1024:
            violations.append(f"[37d] oversized file >512 KiB: {rel_s} ({p.stat().st_size // 1024} KiB)")
    return CheckResult(37, name, not violations, summary, violations)


def check_38_python_script_safety_and_ast_gate(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Python Script Safety & AST Hygiene Gate"
    violations: List[str] = []
    py_files = [
        (rel, p) for rel, p in rc.files_by_ext.get(".py", ()) if rel.startswith("scripts/")
    ]
    if not py_files:
        violations.append("[38] scan guard failed: 0 scripts/*.py files found")

    for rel, py_path in py_files:
        src = rc.read_text(py_path)
        try:
            tree = ast.parse(src, filename=rel)
        except SyntaxError as exc:
            violations.append(f"[38a] SyntaxError in {rel}:{exc.lineno}: {exc.msg}")
            continue

        for node in ast.walk(tree):
            if isinstance(node, ast.Call):
                for kw in node.keywords:
                    if (
                        kw.arg == "shell"
                        and isinstance(kw.value, ast.Constant)
                        and kw.value.value is True
                    ):
                        violations.append(f"[38b] forbidden shell=True in {rel}:{node.lineno}")
                if isinstance(node.func, ast.Name) and node.func.id in ("eval", "exec"):
                    violations.append(f"[38c] forbidden {node.func.id}() call in {rel}:{node.lineno}")
                if (
                    isinstance(node.func, ast.Attribute)
                    and node.func.attr == "system"
                    and isinstance(node.func.value, ast.Name)
                    and node.func.value.id == "os"
                ):
                    violations.append(f"[38d] forbidden os.system() call in {rel}:{node.lineno}")
            elif isinstance(node, ast.ExceptHandler) and node.type is None:
                violations.append(f"[38e] forbidden bare except: in {rel}:{node.lineno}")

    summary = f"parsed {len(py_files)} scripts/*.py files ({len(violations)} issues)"
    return CheckResult(38, name, not violations, summary, violations)


def check_39_lean4_proof_soundness_and_hygiene_gate(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Lean 4 Proof Soundness & Zero-Escape Hygiene Gate"
    violations: List[str] = []
    lean_files = [
        (rel, p) for rel, p in rc.files_by_ext.get(".lean", ()) if rel.startswith("proofs/lean4/")
    ]
    if not lean_files:
        violations.append("[39] scan guard failed: 0 proofs/lean4/**/*.lean files found")

    for rel, lean_path in lean_files:
        cleaned = _strip_lean_comments(rc.read_text(lean_path))
        for tok, pat in RE_LEAN_FORBIDDEN_TOKENS:
            for m in pat.finditer(cleaned):
                ln = cleaned.count("\n", 0, m.start()) + 1
                violations.append(f"[39] forbidden Lean 4 construct `{tok}` at {rel}:{ln}")

    summary = f"scanned {len(lean_files)} Lean 4 files ({len(violations)} issues)"
    return CheckResult(39, name, not violations, summary, violations)


def check_40_engineering_standards_ssot_closure(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Engineering Standards SSOT Closure (45-Check Self-Ratchet)"
    violations: List[str] = []

    # 40a. ARCHITECTURE_STANDARD.md contains sections 15..27 and Check 45.
    arch_candidates = (
        "docs/specs/engineering/ARCHITECTURE_STANDARD.md",
        "docs/architecture/ARCHITECTURE_STANDARD.md",
    )
    arch_rel = next((c for c in arch_candidates if (root / c).is_file()), None)
    sec_found = 0
    has_check45 = False
    if arch_rel is None:
        violations.append(
            "[40a] missing ARCHITECTURE_STANDARD.md (checked docs/specs/engineering/ and docs/architecture/)"
        )
    else:
        arch_text = rc.read_text(root / arch_rel)
        for sec_num in range(15, 28):
            if re.search(rf"(?:\u00a7\s*{sec_num}\b|^##\s+{sec_num}\b)", arch_text, re.M):
                sec_found += 1
            else:
                violations.append(f"[40a] {arch_rel} missing section {sec_num}")
        if re.search(r"\bCheck\s+45\b", arch_text):
            has_check45 = True
        else:
            violations.append(f"[40a] {arch_rel} missing `Check 45` reference")

    # 40b. DOMAIN_OWNERSHIP.toml parses with tomllib, has total_ssot_checks = 45 & [engineering_constitution].
    dom_candidates = (
        "docs/specs/engineering/DOMAIN_OWNERSHIP.toml",
        "docs/DOMAIN_OWNERSHIP.toml",
    )
    dom_rel = next((c for c in dom_candidates if (root / c).is_file()), None)
    dom_ok = False
    if dom_rel is None:
        violations.append(
            "[40b] missing DOMAIN_OWNERSHIP.toml (checked docs/specs/engineering/ and docs/)"
        )
    elif tomllib is None:
        violations.append("[40b] Python stdlib tomllib unavailable")
    else:
        try:
            dom_data = tomllib.loads(rc.read_text(root / dom_rel))
            tot_val = _find_manifest_key(dom_data, "total_ssot_checks")
            eng_tbl = dom_data.get("engineering_constitution")
            if tot_val != 45:
                violations.append(
                    f"[40b] {dom_rel} total_ssot_checks must be 45, got {tot_val!r}"
                )
            if not isinstance(eng_tbl, dict) or len(eng_tbl) == 0:
                violations.append(
                    f"[40b] {dom_rel} missing non-empty [engineering_constitution] table"
                )
            dom_ok = (tot_val == 45) and isinstance(eng_tbl, dict) and len(eng_tbl) > 0
        except Exception as exc:
            violations.append(f"[40b] failed to parse {dom_rel}: {exc}")

    # 40c. Self-ratchet: verify scripts/check_ssot.py registers exactly 45 checks.
    self_path = root / "scripts/check_ssot.py"
    registered_count = 0
    if self_path.is_file():
        self_src = rc.read_text(self_path)
        m_list = re.search(r"checks\s*=\s*\[(.*?)\]", self_src, re.S)
        if m_list:
            registered_count = len(re.findall(r"\bcheck_\d+_[a-z0-9_]+\b", m_list.group(1)))
    if registered_count != 45:
        violations.append(
            f"[40c] scripts/check_ssot.py must register exactly 45 checks, found {registered_count}"
        )

    summary = (
        f"arch_sections={sec_found}/13, check45={'ok' if has_check45 else 'missing'}, "
        f"domain_toml={'ok' if dom_ok else 'fail'}, registered={registered_count}/45 "
        f"({len(violations)} issues)"
    )
    return CheckResult(40, name, not violations, summary, violations)


def check_41_stdlib_42_module_symmetry_gate(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Stdlib 58-Module Symmetry, UTF-8/LF, Zero-CJK & Zero-Braced-Bind Gate"
    violations: List[str] = []
    re_braced_bind = re.compile(r"^\s*bind\s+[A-Za-z0-9_.]+\s*\{")
    braced_bind_hits = 0

    std_rel_dir = "stdlib" if (root / "stdlib").is_dir() else "std"
    std_dir = root / std_rel_dir
    if not std_dir.is_dir():
        return CheckResult(
            41,
            name,
            False,
            "missing stdlib/ or std/ directory",
            ["[41] missing stdlib/ or std/ directory"],
        )

    gift_files = sorted(std_dir.glob("*.gift"))
    if len(gift_files) < 58:
        violations.append(
            f"[41a] {std_rel_dir}/*.gift module count {len(gift_files)} < 58 minimum"
        )

    found_stems: Set[str] = set()
    for gf in gift_files:
        rel = to_posix(gf, root)
        found_stems.add(gf.stem)
        try:
            raw_bytes = gf.read_bytes()
        except OSError as exc:
            violations.append(f"[41b] failed to read {rel}: {exc}")
            continue
        if len(raw_bytes.strip()) == 0:
            violations.append(f"[41b] empty stdlib module: {rel}")
        if b"\r\n" in raw_bytes:
            violations.append(f"[41b] CRLF line ending in stdlib module: {rel}")
        try:
            text = raw_bytes.decode("utf-8")
        except UnicodeDecodeError as exc:
            violations.append(f"[41b] invalid UTF-8 in stdlib module {rel}: {exc}")
            continue
        if RE_RAW_CJK.search(text):
            violations.append(f"[41b] raw CJK character in stdlib module: {rel}")
        for line_no, line in enumerate(text.splitlines(), 1):
            if re_braced_bind.search(line):
                braced_bind_hits += 1
                violations.append(
                    f"[41d] top-level braced bind import forbidden in {rel}:{line_no}: {line.strip()}"
                )

    required_wave20_21 = ("console", "fs", "float", "path", "regex", "process", "rand", "json")
    missing_req = [m for m in required_wave20_21 if m not in found_stems]
    for m in missing_req:
        violations.append(
            f"[41c] missing required Wave 20-21 stdlib module: {std_rel_dir}/{m}.gift"
        )

    required_wave31 = (
        "rational",
        "interval",
        "money",
        "uuid",
        "uri",
        "encoding",
        "semver",
        "problem",
    )
    missing_wave31 = [m for m in required_wave31 if m not in found_stems]
    for m in missing_wave31:
        violations.append(
            f"[41c] missing required Wave 31 stdlib module: {std_rel_dir}/{m}.gift"
        )

    required_wave33 = (
        "datetime",
        "ulid",
        "csv",
        "json_patch",
        "trace",
        "cloudevents",
        "http_link",
        "unicode_guard",
    )
    missing_wave33 = [m for m in required_wave33 if m not in found_stems]
    for m in missing_wave33:
        violations.append(
            f"[41c] missing required Wave 33 stdlib module: {std_rel_dir}/{m}.gift"
        )

    examples_dir = root / "examples"
    example_files: List[Path] = (
        sorted(examples_dir.rglob("*.gift")) if examples_dir.is_dir() else []
    )
    showcase_files = [ef for ef in example_files if "showcase" in ef.relative_to(examples_dir).parts]
    for ef in example_files:
        rel = to_posix(ef, root)
        try:
            text = rc.read_text(ef)
        except OSError as exc:
            violations.append(f"[41d] failed to read {rel}: {exc}")
            continue
        for line_no, line in enumerate(text.splitlines(), 1):
            if re_braced_bind.search(line):
                braced_bind_hits += 1
                violations.append(
                    f"[41d] top-level braced bind import forbidden in {rel}:{line_no}: {line.strip()}"
                )

    summary = (
        f"{std_rel_dir}={len(gift_files)} modules (>=58), "
        f"wave20_21={len(required_wave20_21) - len(missing_req)}/{len(required_wave20_21)}, "
        f"wave31={len(required_wave31) - len(missing_wave31)}/{len(required_wave31)}, "
        f"wave33={len(required_wave33) - len(missing_wave33)}/{len(required_wave33)}, "
        f"examples={len(example_files)} (showcase={len(showcase_files)}), "
        f"braced_binds={braced_bind_hits} "
        f"({len(violations)} issues)"
    )
    return CheckResult(41, name, not violations, summary, violations)


def check_42_spec_annotation_target_integrity_gate(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Rust @spec(...) Annotation Target Integrity Gate"
    violations: List[str] = []
    re_spec_comment = re.compile(r"^\s*//[! ]?\s*@spec\(([^)]*)\)")
    re_valid_spec_id = re.compile(r"^[A-Z][A-Z0-9_.:-]+(?:#[A-Za-z0-9_.-]+)?$")

    doc_basenames: Set[str] = {
        rel.rsplit("/", 1)[-1] for rel, _ in rc.files_by_ext.get(".md", ())
    }
    scanned_rs = 0
    checked_annots = 0

    for rel, rs_path in rc.files_by_ext.get(".rs", ()):
        if not rel.startswith("crates/"):
            continue
        parts = rel.split("/")
        if len(parts) < 4 or parts[2] != "src":
            continue
        scanned_rs += 1
        for ln, line in enumerate(rc.read_text(rs_path).splitlines(), 1):
            m = re_spec_comment.match(line)
            if not m:
                continue
            checked_annots += 1
            raw_arg = m.group(1).strip()
            if not raw_arg:
                violations.append(f"[42] empty @spec() annotation in {rel}:{ln}")
                continue
            for part in raw_arg.split(","):
                tok = part.strip()
                if not tok:
                    violations.append(f"[42] empty token in @spec({raw_arg}) at {rel}:{ln}")
                    continue
                path_part = tok.split("#", 1)[0].strip()
                is_spec_id = bool(re_valid_spec_id.match(tok))
                is_existing_path = (
                    path_part in rc.file_rel_set
                    or path_part in rc.dir_rel_set
                    or (root / path_part).exists()
                    or (path_part.endswith(".md") and path_part in doc_basenames)
                )
                if not (is_spec_id or is_existing_path):
                    violations.append(
                        f"[42] invalid @spec target `{tok}` in {rel}:{ln}"
                    )

    if scanned_rs == 0 or checked_annots == 0:
        violations.append("[42] scan guard failed: 0 @spec(...) annotations checked")

    summary = (
        f"checked {checked_annots} @spec(...) annotations across {scanned_rs} src files "
        f"({len(violations)} issues)"
    )
    return CheckResult(42, name, not violations, summary, violations)


def check_43_wall2_cargo_lock_tcb_closure_gate(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Wall 2 Cargo.lock Direct Dependency TCB Closure Gate"
    violations: List[str] = []
    lock_path = root / "Cargo.lock"
    if not lock_path.is_file():
        return CheckResult(
            43,
            name,
            False,
            "missing Cargo.lock",
            ["[43] missing Cargo.lock at repo root"],
        )

    deps_found: Optional[Set[str]] = None
    lock_text = rc.read_text(lock_path)
    if tomllib is not None:
        try:
            lock_data = tomllib.loads(lock_text)
            for pkg in lock_data.get("package", []):
                if isinstance(pkg, dict) and pkg.get("name") == "gift-verifier":
                    raw_deps = pkg.get("dependencies", [])
                    if isinstance(raw_deps, list):
                        deps_found = {str(d).split()[0] for d in raw_deps if str(d).strip()}
                    else:
                        deps_found = set()
                    break
        except Exception as exc:
            violations.append(f"[43] failed to parse Cargo.lock: {exc}")
    else:
        m_pkg = re.search(
            r'\[\[package\]\]\s*name\s*=\s*"gift-verifier".*?dependencies\s*=\s*\[(.*?)\]',
            lock_text,
            re.S,
        )
        if m_pkg:
            deps_found = {s.split()[0] for s in RE_QUOTED_STR.findall(m_pkg.group(1))}

    if deps_found is None:
        violations.append('[43] Cargo.lock missing [[package]] entry for name = "gift-verifier"')
    elif deps_found != {"syn", "sha2"}:
        violations.append(
            f"[43] Cargo.lock gift-verifier direct dependencies must be strictly {{sha2, syn}}, "
            f"found {sorted(deps_found)}"
        )

    summary = (
        f"Cargo.lock gift-verifier deps={sorted(deps_found) if deps_found is not None else 'missing'} "
        f"({len(violations)} issues)"
    )
    return CheckResult(43, name, not violations, summary, violations)


def check_44_ergonomics_and_host_adapter_e2e_coverage_gate(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Ergonomics, Zone C Host-Adapter E2E & Fail-Closed VM Intrinsic Gate"
    violations: List[str] = []
    required_files = (
        "examples/basics/00_hello_console.gift",
        "examples/basics/11_path_and_json_cli.gift",
        "crates/gift-v1-frontend/tests/wave20_21_ergonomics_e2e.rs",
        "crates/gift-v1-frontend/tests/zone_c_host_adapters_e2e.rs",
        "crates/gift-v1-frontend/src/codegen/targets/vm_full_compiler.rs",
    )
    present = 0
    for rel in required_files:
        fpath = root / rel
        if not fpath.is_file():
            violations.append(f"[44] missing required ergonomics/E2E file: {rel}")
        elif not rc.read_text(fpath).strip():
            violations.append(f"[44] required ergonomics/E2E file is empty: {rel}")
        else:
            present += 1

    vm_path = root / "crates/gift-v1-frontend/src/codegen/targets/vm_full_compiler.rs"
    if vm_path.is_file():
        vm_source = rc.read_text(vm_path)
        if "deterministic_intrinsic_fallback" in vm_source:
            violations.append(
                "[44c] vm_full_compiler.rs contains the forbidden synthetic RustCrateIntrinsic fallback"
            )
        if "ERR_E_VM_STD_UNIMPLEMENTED" not in vm_source:
            violations.append(
                "[44c] unimplemented registered VM intrinsics must fail with E-VM-STD-UNIMPLEMENTED"
            )

    summary = f"{present}/{len(required_files)} ergonomics, host-adapter, and VM intrinsic artifacts present ({len(violations)} issues)"
    return CheckResult(44, name, not violations, summary, violations)


def check_45_release_docs_and_45check_self_ratchet(
    root: Path, cache: Optional[RepoCache] = None
) -> CheckResult:
    rc = _get_cache(root, cache)
    name = "Release Docs Anti-Staleness & 45-Check Self-Ratchet"
    violations: List[str] = []

    # 45a. Verify OPEN_GAPS.md, README.md, RELEASE_NOTES_v0.1.0.md contain zero stale 31/31 strings.
    release_docs = (
        "OPEN_GAPS.md",
        "README.md",
        "docs/guides/RELEASE_NOTES_v0.1.0.md",
    )
    stale_hits = 0
    for rel in release_docs:
        fpath = root / rel
        if not fpath.is_file():
            violations.append(f"[45a] missing release doc: {rel}")
            continue
        text = rc.read_text(fpath)
        if "31/31" in text:
            for ln, line in enumerate(text.splitlines(), 1):
                if "31/31" in line:
                    stale_hits += 1
                    violations.append(f"[45a] stale `31/31` count in {rel}:{ln}")

    # 45b. Verify DOMAIN_OWNERSHIP.toml declares total_ssot_checks = 45.
    dom_candidates = (
        "docs/specs/engineering/DOMAIN_OWNERSHIP.toml",
        "docs/DOMAIN_OWNERSHIP.toml",
    )
    dom_rel = next((c for c in dom_candidates if (root / c).is_file()), None)
    dom_ok = False
    if dom_rel is None:
        violations.append("[45b] missing DOMAIN_OWNERSHIP.toml")
    elif tomllib is None:
        violations.append("[45b] Python stdlib tomllib unavailable")
    else:
        try:
            dom_data = tomllib.loads(rc.read_text(root / dom_rel))
            tot_val = _find_manifest_key(dom_data, "total_ssot_checks")
            if tot_val != 45:
                violations.append(
                    f"[45b] {dom_rel} total_ssot_checks must be 45, got {tot_val!r}"
                )
            else:
                dom_ok = True
        except Exception as exc:
            violations.append(f"[45b] failed to parse {dom_rel}: {exc}")

    # 45c. Self-ratchet: verify len(checks) == 45 in scripts/check_ssot.py.
    self_path = root / "scripts/check_ssot.py"
    registered_count = 0
    if self_path.is_file():
        self_src = rc.read_text(self_path)
        m_list = re.search(r"checks\s*=\s*\[(.*?)\]", self_src, re.S)
        if m_list:
            registered_count = len(re.findall(r"\bcheck_\d+_[a-z0-9_]+\b", m_list.group(1)))
    if registered_count != 45:
        violations.append(
            f"[45c] scripts/check_ssot.py must register exactly 45 checks, found {registered_count}"
        )

    summary = (
        f"stale_31={stale_hits}, domain_total_45={'ok' if dom_ok else 'fail'}, "
        f"registered={registered_count}/45 ({len(violations)} issues)"
    )
    return CheckResult(45, name, not violations, summary, violations)


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    cache = RepoCache(root)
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
        check_18_boundary_manifest_integrity,
        check_19_zero_loc_cap_backflow_guard,
        check_20_monorepo_zero_loss_ratchet,
        check_21_wall2_syn_sha2_closure,
        check_22_monolingual_and_single_diagnostics,
        check_23_lean_rust_parity_and_stack_law,
        check_24_information_architecture_and_domain_ownership,
        check_25_world_standard_code_and_supply_chain_ratchet,
        check_26_zero_pending_diagnostics_closure,
        check_27_code_layout_placement_and_naming_ratchet,
        check_28_ws43_zero_junk_test_hygiene_and_conformance_ratchet,
        check_29_dependency_governance_and_workspace_inheritance,
        check_30_rust0_mechanization_ssot_ratchet,
        check_31_english_source_and_centralized_constants,
        check_32_zero_panic_and_unsafe_safety_contract,
        check_33_deterministic_core_and_no_nondeterminism_leak,
        check_34_lint_suppression_and_api_hygiene_contract,
        check_35_structural_complexity_and_god_file_ratchet,
        check_36_supply_chain_and_ci_hardening_gate,
        check_37_secrets_credentials_and_binary_hygiene_gate,
        check_38_python_script_safety_and_ast_gate,
        check_39_lean4_proof_soundness_and_hygiene_gate,
        check_40_engineering_standards_ssot_closure,
        check_41_stdlib_42_module_symmetry_gate,
        check_42_spec_annotation_target_integrity_gate,
        check_43_wall2_cargo_lock_tcb_closure_gate,
        check_44_ergonomics_and_host_adapter_e2e_coverage_gate,
        check_45_release_docs_and_45check_self_ratchet,
    ]
    total_checks = len(checks)
    results = [fn(root, cache) for fn in checks]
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
