#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Zero-dependency CI gate for Gift professionalism, hygiene, SSOT lock, test separation, and Rustdoc.

Enforces five fail-closed checks across a Gift repository:
  1. PROF-JARGON : Blocks development-diary jargon (Wave N, Track N, Milestone N, Star-11, 94d27b90)
                   and promotional superlatives (GOD_TIER, MASTERPIECE, world-class, etc.).
  2. HYGIENE-PATH: Blocks leaked host/container absolute paths (/working_dir/, /Users/, /home/, etc.).
  3. SSOT-LOCK   : Verifies spec/SSOT_LOCK.json file hashes, byte sizes, totals, and path hygiene.
  4. TEST-SEP    : Enforces physical separation of tests from production src/*.rs using a lexical Rust
                   scanner (Wall 2 TCB: zero tests in src/; Wall 1: zero inline #[cfg(test)] blocks).
  5. RUSTDOC-API : Verifies production src/*.rs files have `//!` module docs, `pub fn` items have `///`
                   docstrings, and `pub fn -> Result<...>` items document `# Errors`.

Exit codes:
  0 : All selected gates passed (or --warn-only was specified).
  1 : One or more blocking violations were detected.
  2 : Usage or repository-path error.
"""

from __future__ import annotations

import argparse
import collections
import dataclasses
import hashlib
import json
import os
import re
import sys
from pathlib import Path
from typing import Dict, Iterable, List, Optional, Sequence, Set, Tuple

# ---------------------------------------------------------------------------
# Constants & Configuration
# ---------------------------------------------------------------------------

ALL_GATES = ("PROF-JARGON", "HYGIENE-PATH", "SSOT-LOCK", "TEST-SEP", "RUSTDOC-API")

SKIP_DIRS: Set[str] = {
    ".git",
    ".lake",
    "target",
    "node_modules",
    "__pycache__",
    ".venv",
    "venv",
    "dist",
    "build",
}

BINARY_EXTENSIONS: Set[str] = {
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".webp",
    ".ico",
    ".pdf",
    ".zip",
    ".tar",
    ".gz",
    ".bz2",
    ".xz",
    ".7z",
    ".wasm",
    ".o",
    ".a",
    ".so",
    ".dylib",
    ".dll",
    ".exe",
    ".bin",
    ".olean",
    ".ilean",
    ".c",
    ".ttf",
    ".woff",
    ".woff2",
    ".mp4",
    ".mov",
    ".pyc",
}

# Files exempt from PROF-JARGON (historical changelogs, archives, lockfiles, and this script).
JARGON_EXEMPT_PREFIXES: Tuple[str, ...] = (
    "docs/archive/",
    "docs/i18n/zh-CN/docs/archive/",
    "docs/adr/superseded/",
)
JARGON_EXEMPT_FILES: Set[str] = {
    "CHANGELOG.md",
    "docs/i18n/zh-CN/CHANGELOG.md",
    "Cargo.lock",
    "scripts/check_professionalism_and_hygiene.py",
    "docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md",
}

# Files exempt from HYGIENE-PATH (only this linter script itself, which contains the regexes).
PATH_EXEMPT_FILES: Set[str] = {
    "scripts/check_professionalism_and_hygiene.py",
    "docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md",
}

# Wall 2 TCB crate prefixes (15 crates: gift-tcb-core, 12 microkernels, verdict-mux, gift-verifier).
WALL2_CRATE_PREFIXES: Tuple[str, ...] = (
    "crates/gift-tcb-core/",
    "tcb/",
    "bin/gift-verifier/",
)

WHITEBOX_SLOC_LIMIT = 250

# Gate 1: Diary jargon & promotional superlatives.
JARGON_PATTERNS: Tuple[Tuple[str, re.Pattern[str]], ...] = (
    ("diary-wave", re.compile(r"\bWave\s*\d+\b", re.IGNORECASE)),
    ("diary-track", re.compile(r"\bTrack\s*\d+\b", re.IGNORECASE)),
    ("diary-milestone", re.compile(r"\bMilestone\s*\d+\b", re.IGNORECASE)),
    ("diary-star11", re.compile(r"(?<!E-)\bStar[-_ ]?11\b", re.IGNORECASE)),
    ("diary-hash", re.compile(r"\b94d27b90\b", re.IGNORECASE)),
    ("promo-god-tier", re.compile(r"\bGOD[-_ ]?TIER\b", re.IGNORECASE)),
    ("promo-masterpiece", re.compile(r"\bMASTERPIECE\b", re.IGNORECASE)),
    ("promo-world-class", re.compile(r"\bworld[- ]class\b", re.IGNORECASE)),
    ("promo-world-standard", re.compile(r"\bworld[- ]standard\b", re.IGNORECASE)),
    ("promo-wheel-hype", re.compile(r"\bsota" + r"[-_]wheels\b", re.IGNORECASE)),
    ("promo-superlative", re.compile(r"\b(?:flawless|unrivaled|holy[- ]grail|battle[- ]tested)\b", re.IGNORECASE)),
)

# Gate 2: Host/container absolute path leaks.
HOST_PATH_PATTERNS: Tuple[Tuple[str, re.Pattern[str]], ...] = (
    ("working-dir", re.compile(r"/working_dir/")),
    ("macos-users", re.compile(r"/Users/[A-Za-z0-9._-]+/")),
    ("linux-home", re.compile(r"/home/[A-Za-z0-9._-]+/")),
    ("win-users", re.compile(r"[A-Za-z]:\\Users\\")),
    ("sandbox-artifacts", re.compile(r"artifacts/file_generation")),
    ("sandbox-ttl", re.compile(r"ttl=63d")),
)


@dataclasses.dataclass
class Finding:
    gate: str
    rule: str
    path: str
    line: int
    message: str

    def to_dict(self) -> Dict[str, object]:
        return {
            "gate": self.gate,
            "rule": self.rule,
            "path": self.path,
            "line": self.line,
            "message": self.message,
        }


# ---------------------------------------------------------------------------
# File Discovery Helpers
# ---------------------------------------------------------------------------

def iter_repo_files(repo_root: Path) -> Iterable[Tuple[Path, str]]:
    """Yield (absolute_path, posix_relative_path) for all non-skipped files in repo_root."""
    for dirpath, dirnames, filenames in os.walk(repo_root):
        dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS)
        base = Path(dirpath)
        for fname in sorted(filenames):
            fpath = base / fname
            if fpath.is_symlink():
                continue
            rel = fpath.relative_to(repo_root).as_posix()
            yield fpath, rel


def is_text_file(path: Path) -> bool:
    if path.suffix.lower() in BINARY_EXTENSIONS:
        return False
    try:
        with path.open("rb") as fh:
            sample = fh.read(4096)
        return b"\x00" not in sample
    except OSError:
        return False


def read_utf8(path: Path) -> Optional[str]:
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None


def is_wall2_crate(rel_path: str) -> bool:
    return any(rel_path.startswith(prefix) for prefix in WALL2_CRATE_PREFIXES)


def is_prod_rust_src(rel_path: str) -> bool:
    if not rel_path.endswith(".rs"):
        return False
    parts = rel_path.split("/")
    if len(parts) < 4:
        return False
    return parts[0] in {"crates", "tcb", "bin"} and parts[2] == "src"


def is_external_whitebox_test_file(rel_path: str) -> bool:
    name = Path(rel_path).name
    return name == "tests.rs" or name.endswith("_tests.rs")


# ---------------------------------------------------------------------------
# Lexical Rust Scanner (Handles comments, nested /* */, raw strings, chars)
# ---------------------------------------------------------------------------

def mask_rust_non_code(source: str) -> str:
    """Replace Rust comments, string literals, raw strings, and char literals with spaces.

    Preserves exact string length and all newline positions so byte offsets and line
    numbers map 1:1 back to the original source.
    """
    n = len(source)
    out = list(source)
    i = 0

    def blank_range(start: int, end: int) -> None:
        for k in range(start, end):
            if out[k] != "\n":
                out[k] = " "

    while i < n:
        ch = source[i]

        # Line comment: // ... \n
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            start = i
            i += 2
            while i < n and source[i] != "\n":
                i += 1
            blank_range(start, i)
            continue

        # Nested block comment: /* ... */
        if ch == "/" and i + 1 < n and source[i + 1] == "*":
            start = i
            i += 2
            depth = 1
            while i < n and depth > 0:
                if source[i] == "/" and i + 1 < n and source[i + 1] == "*":
                    depth += 1
                    i += 2
                elif source[i] == "*" and i + 1 < n and source[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    i += 1
            blank_range(start, i)
            continue

        # Raw string literal: r"...", r#"..."#, br#"..."#, cr#"..."#
        raw_prefix_len = 0
        if ch == "r":
            raw_prefix_len = 1
        elif ch in ("b", "c") and i + 1 < n and source[i + 1] == "r":
            raw_prefix_len = 2

        if raw_prefix_len:
            # Ensure not part of an identifier (e.g., `for`, `bar`).
            prev_ok = (i == 0) or not (source[i - 1].isalnum() or source[i - 1] == "_")
            if prev_ok:
                j = i + raw_prefix_len
                hashes = 0
                while j < n and source[j] == "#":
                    hashes += 1
                    j += 1
                if j < n and source[j] == '"':
                    start = i
                    j += 1
                    closing = '"' + ("#" * hashes)
                    end_pos = source.find(closing, j)
                    if end_pos == -1:
                        i = n
                    else:
                        i = end_pos + len(closing)
                    blank_range(start, i)
                    continue

        # Normal or byte/C string literal: "...", b"...", c"..."
        str_start = -1
        if ch == '"':
            str_start = i
            j = i + 1
        elif ch in ("b", "c") and i + 1 < n and source[i + 1] == '"':
            prev_ok = (i == 0) or not (source[i - 1].isalnum() or source[i - 1] == "_")
            if prev_ok:
                str_start = i
                j = i + 2

        if str_start != -1:
            while j < n:
                if source[j] == "\\":
                    j += 2
                    continue
                if source[j] == '"':
                    j += 1
                    break
                j += 1
            blank_range(str_start, min(j, n))
            i = min(j, n)
            continue

        # Char literal (distinguished from Rust lifetime 'a / 'static):
        # Matches 'x', '\n', '\'', '\x7f', '\u{...}', b'x'
        if ch == "'":
            # Escaped char literal: '\...'
            if i + 1 < n and source[i + 1] == "\\":
                j = i + 2
                while j < n and source[j] != "'" and source[j] != "\n":
                    if source[j] == "\\":
                        j += 2
                    else:
                        j += 1
                if j < n and source[j] == "'":
                    blank_range(i, j + 1)
                    i = j + 1
                    continue
            # Single-character literal: 'x'
            elif i + 2 < n and source[i + 1] != "\n" and source[i + 2] == "'":
                blank_range(i, i + 3)
                i += 3
                continue

        i += 1

    return "".join(out)


def offset_to_line(source: str, offset: int) -> int:
    return source.count("\n", 0, offset) + 1


def find_matching_brace(masked: str, open_idx: int) -> int:
    """Return index of matching '}' for '{' at open_idx, or len(masked) - 1 if unclosed."""
    depth = 0
    n = len(masked)
    i = open_idx
    while i < n:
        c = masked[i]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return n - 1


@dataclasses.dataclass
class CfgTestBlock:
    start_line: int
    end_line: int
    start_offset: int
    end_offset: int
    is_inline_block: bool
    is_external_decl: bool
    mod_name: str


CFG_TEST_RE = re.compile(r"#\s*\[\s*cfg\s*\((?!\s*not\s*\(\s*test\s*\))[^\]]*\btest\b[^\]]*\)\s*\]")
MOD_HEADER_RE = re.compile(
    r"(?:(?:#\s*\[[^\]]*\]\s*)*)(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*([\{;])"
)
BARE_TEST_ATTR_RE = re.compile(r"#\s*\[\s*(?:core::prelude::v1::)?test\s*\]")


def find_cfg_test_blocks(source: str, masked: str) -> List[CfgTestBlock]:
    """Locate all #[cfg(test)] items/modules in a Rust source file using the masked code."""
    blocks: List[CfgTestBlock] = []
    pos = 0
    n = len(masked)

    while pos < n:
        m = CFG_TEST_RE.search(masked, pos)
        if not m:
            break
        attr_start = m.start()
        after_attr = m.end()

        # Skip whitespace and any chained attributes like #[path = "..."] or #[allow(...)]
        ws_end = after_attr
        while ws_end < n and masked[ws_end].isspace():
            ws_end += 1

        mod_m = MOD_HEADER_RE.match(masked, ws_end)
        if mod_m:
            mod_name = mod_m.group(1)
            delim = mod_m.group(2)
            if delim == ";":
                end_off = mod_m.end()
                blocks.append(
                    CfgTestBlock(
                        start_line=offset_to_line(source, attr_start),
                        end_line=offset_to_line(source, end_off),
                        start_offset=attr_start,
                        end_offset=end_off,
                        is_inline_block=False,
                        is_external_decl=True,
                        mod_name=mod_name,
                    )
                )
                pos = end_off
                continue
            else:
                open_brace = mod_m.end() - 1
                close_brace = find_matching_brace(masked, open_brace)
                blocks.append(
                    CfgTestBlock(
                        start_line=offset_to_line(source, attr_start),
                        end_line=offset_to_line(source, close_brace),
                        start_offset=attr_start,
                        end_offset=close_brace + 1,
                        is_inline_block=True,
                        is_external_decl=False,
                        mod_name=mod_name,
                    )
                )
                pos = close_brace + 1
                continue

        # Not a `mod` — could be #[cfg(test)] fn / use / struct / impl / const
        # Advance to next `{...}` block or `;`.
        j = ws_end
        while j < n and masked[j] not in "{;":
            j += 1
        if j < n and masked[j] == "{":
            close_brace = find_matching_brace(masked, j)
            blocks.append(
                CfgTestBlock(
                    start_line=offset_to_line(source, attr_start),
                    end_line=offset_to_line(source, close_brace),
                    start_offset=attr_start,
                    end_offset=close_brace + 1,
                    is_inline_block=True,
                    is_external_decl=False,
                    mod_name="<item>",
                )
            )
            pos = close_brace + 1
        else:
            end_off = min(j + 1, n)
            blocks.append(
                CfgTestBlock(
                    start_line=offset_to_line(source, attr_start),
                    end_line=offset_to_line(source, end_off),
                    start_offset=attr_start,
                    end_offset=end_off,
                    is_inline_block=False,
                    is_external_decl=False,
                    mod_name="<stmt>",
                )
            )
            pos = end_off

    return blocks


def count_rust_sloc(masked: str) -> int:
    return sum(1 for line in masked.splitlines() if line.strip())


# ---------------------------------------------------------------------------
# Gate 1: PROF-JARGON
# ---------------------------------------------------------------------------

def check_prof_jargon(repo_root: Path, files: Sequence[Tuple[Path, str]]) -> List[Finding]:
    findings: List[Finding] = []
    for fpath, rel in files:
        if rel in JARGON_EXEMPT_FILES or any(rel.startswith(p) for p in JARGON_EXEMPT_PREFIXES):
            continue

        # Check filename/path itself for promotional/diary tokens.
        for rule_id, pat in JARGON_PATTERNS:
            m = pat.search(rel)
            if m:
                findings.append(
                    Finding(
                        gate="PROF-JARGON",
                        rule=f"path-{rule_id}",
                        path=rel,
                        line=0,
                        message=f"Prohibited token in path: {m.group(0)!r}",
                    )
                )

        if not is_text_file(fpath):
            continue
        text = read_utf8(fpath)
        if text is None:
            continue

        for lineno, line in enumerate(text.splitlines(), start=1):
            if "lint-ignore: PROF-JARGON" in line:
                continue
            for rule_id, pat in JARGON_PATTERNS:
                m = pat.search(line)
                if m:
                    findings.append(
                        Finding(
                            gate="PROF-JARGON",
                            rule=rule_id,
                            path=rel,
                            line=lineno,
                            message=f"Prohibited diary/promotional token {m.group(0)!r}",
                        )
                    )
                    break  # One finding per line keeps output concise.
    return findings


# ---------------------------------------------------------------------------
# Gate 2: HYGIENE-PATH
# ---------------------------------------------------------------------------

def check_hygiene_paths(repo_root: Path, files: Sequence[Tuple[Path, str]]) -> List[Finding]:
    findings: List[Finding] = []
    for fpath, rel in files:
        if rel in PATH_EXEMPT_FILES:
            continue
        if not is_text_file(fpath):
            continue
        text = read_utf8(fpath)
        if text is None:
            continue
        for lineno, line in enumerate(text.splitlines(), start=1):
            if "lint-ignore: HYGIENE-PATH" in line:
                continue
            for rule_id, pat in HOST_PATH_PATTERNS:
                m = pat.search(line)
                if m:
                    findings.append(
                        Finding(
                            gate="HYGIENE-PATH",
                            rule=f"host-path-{rule_id}",
                            path=rel,
                            line=lineno,
                            message=f"Leaked host/sandbox path pattern {m.group(0)!r}",
                        )
                    )
                    break
    return findings


# ---------------------------------------------------------------------------
# Gate 3: SSOT-LOCK
# ---------------------------------------------------------------------------

def check_ssot_lock(repo_root: Path) -> Tuple[List[Finding], Dict[str, int]]:
    findings: List[Finding] = []
    stats = {"locked_files": 0, "matched_files": 0, "drifted_files": 0, "missing_files": 0}
    lock_path = repo_root / "spec" / "SSOT_LOCK.json"
    rel_lock = "spec/SSOT_LOCK.json"

    if not lock_path.is_file():
        findings.append(
            Finding(
                gate="SSOT-LOCK",
                rule="missing-lockfile",
                path=rel_lock,
                line=0,
                message="spec/SSOT_LOCK.json not found",
            )
        )
        return findings, stats

    try:
        data = json.loads(lock_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        findings.append(
            Finding(
                gate="SSOT-LOCK",
                rule="invalid-json",
                path=rel_lock,
                line=0,
                message=f"Failed to parse spec/SSOT_LOCK.json: {exc}",
            )
        )
        return findings, stats

    # Check top-level source_root for leaked absolute path.
    source_root = data.get("source_root")
    if isinstance(source_root, str) and (
        source_root.startswith("/") or re.match(r"^[A-Za-z]:\\", source_root)
    ):
        findings.append(
            Finding(
                gate="SSOT-LOCK",
                rule="absolute-source-root",
                path=rel_lock,
                line=0,
                message=f"Absolute host path in source_root: {source_root!r}",
            )
        )

    entries = data.get("files")
    if not isinstance(entries, list):
        findings.append(
            Finding(
                gate="SSOT-LOCK",
                rule="missing-files-array",
                path=rel_lock,
                line=0,
                message="spec/SSOT_LOCK.json missing 'files' array",
            )
        )
        return findings, stats

    stats["locked_files"] = len(entries)
    actual_total_bytes = 0
    spec_root = repo_root / "spec"

    for entry in entries:
        rel_entry = entry.get("path", "")
        expected_sha = entry.get("sha256", "")
        expected_bytes = entry.get("bytes", -1)
        target = spec_root / rel_entry
        if not target.is_file():
            stats["missing_files"] += 1
            findings.append(
                Finding(
                    gate="SSOT-LOCK",
                    rule="missing-spec-file",
                    path=f"spec/{rel_entry}",
                    line=0,
                    message="File listed in SSOT_LOCK.json is missing on disk",
                )
            )
            continue

        raw = target.read_bytes()
        actual_bytes = len(raw)
        actual_sha = hashlib.sha256(raw).hexdigest()
        actual_total_bytes += actual_bytes

        if actual_sha != expected_sha or actual_bytes != expected_bytes:
            stats["drifted_files"] += 1
            findings.append(
                Finding(
                    gate="SSOT-LOCK",
                    rule="hash-drift",
                    path=f"spec/{rel_entry}",
                    line=0,
                    message=(
                        f"SHA-256/byte drift: locked={expected_sha[:12]}({expected_bytes}B) "
                        f"actual={actual_sha[:12]}({actual_bytes}B)"
                    ),
                )
            )
        else:
            stats["matched_files"] += 1

    expected_total_files = data.get("total_files")
    if isinstance(expected_total_files, int) and expected_total_files != len(entries):
        findings.append(
            Finding(
                gate="SSOT-LOCK",
                rule="total-files-mismatch",
                path=rel_lock,
                line=0,
                message=f"total_files={expected_total_files} != len(files)={len(entries)}",
            )
        )

    expected_total_bytes = data.get("total_bytes")
    if isinstance(expected_total_bytes, int) and expected_total_bytes != actual_total_bytes:
        findings.append(
            Finding(
                gate="SSOT-LOCK",
                rule="total-bytes-mismatch",
                path=rel_lock,
                line=0,
                message=(
                    f"total_bytes={expected_total_bytes} != actual={actual_total_bytes} "
                    f"(delta {actual_total_bytes - expected_total_bytes:+d}B); bundle_sha256 stale"
                ),
            )
        )

    return findings, stats


# ---------------------------------------------------------------------------
# Gate 4: TEST-SEP
# ---------------------------------------------------------------------------

def check_test_separation(
    files: Sequence[Tuple[Path, str]],
) -> Tuple[List[Finding], Dict[str, int], Dict[str, Tuple[str, str, List[CfgTestBlock]]]]:
    """Audit src/*.rs files for inline #[cfg(test)] violations and cache lexical masks."""
    findings: List[Finding] = []
    stats = {
        "src_rs_files": 0,
        "wall2_tcb_violations": 0,
        "wall1_inline_files": 0,
        "inline_test_lines": 0,
        "whitebox_sloc_violations": 0,
    }
    rust_cache: Dict[str, Tuple[str, str, List[CfgTestBlock]]] = {}

    for fpath, rel in files:
        if not is_prod_rust_src(rel):
            continue
        source = read_utf8(fpath)
        if source is None:
            continue
        masked = mask_rust_non_code(source)
        blocks = find_cfg_test_blocks(source, masked)
        rust_cache[rel] = (source, masked, blocks)
        stats["src_rs_files"] += 1

        wall2 = is_wall2_crate(rel)
        is_wb = is_external_whitebox_test_file(rel)

        if wall2:
            if is_wb:
                stats["wall2_tcb_violations"] += 1
                findings.append(
                    Finding(
                        gate="TEST-SEP",
                        rule="wall2-whitebox-file",
                        path=rel,
                        line=1,
                        message="Wall 2 TCB src/ MUST NOT contain tests.rs or *_tests.rs",
                    )
                )
            elif blocks:
                stats["wall2_tcb_violations"] += 1
                total_lines = sum(b.end_line - b.start_line + 1 for b in blocks)
                stats["inline_test_lines"] += total_lines
                findings.append(
                    Finding(
                        gate="TEST-SEP",
                        rule="wall2-inline-test",
                        path=rel,
                        line=blocks[0].start_line,
                        message=(
                            f"Wall 2 TCB src/ contains {len(blocks)} #[cfg(test)] block(s) "
                            f"({total_lines} lines); zero test code permitted in Wall 2 src/"
                        ),
                    )
                )
            elif BARE_TEST_ATTR_RE.search(masked):
                stats["wall2_tcb_violations"] += 1
                m = BARE_TEST_ATTR_RE.search(masked)
                assert m is not None
                findings.append(
                    Finding(
                        gate="TEST-SEP",
                        rule="wall2-bare-test",
                        path=rel,
                        line=offset_to_line(source, m.start()),
                        message="Wall 2 TCB src/ contains bare #[test] function",
                    )
                )
            continue

        # Wall 1 crate
        if is_wb:
            sloc = count_rust_sloc(masked)
            if sloc > WHITEBOX_SLOC_LIMIT:
                stats["whitebox_sloc_violations"] += 1
                findings.append(
                    Finding(
                        gate="TEST-SEP",
                        rule="wall1-whitebox-sloc",
                        path=rel,
                        line=1,
                        message=(
                            f"White-box test file exceeds {WHITEBOX_SLOC_LIMIT} SLOC ceiling "
                            f"({sloc} SLOC)"
                        ),
                    )
                )
            continue

        inline_blocks = [b for b in blocks if b.is_inline_block]
        if inline_blocks:
            stats["wall1_inline_files"] += 1
            total_lines = sum(b.end_line - b.start_line + 1 for b in inline_blocks)
            stats["inline_test_lines"] += total_lines
            findings.append(
                Finding(
                    gate="TEST-SEP",
                    rule="wall1-inline-cfg-test",
                    path=rel,
                    line=inline_blocks[0].start_line,
                    message=(
                        f"Inline #[cfg(test)] block ({total_lines} lines) in production src/; "
                        "move to <crate>/tests/ or external #[cfg(test)] mod tests;"
                    ),
                )
            )
            continue

        # Check for bare #[test] outside #[cfg(test)] blocks
        for m in BARE_TEST_ATTR_RE.finditer(masked):
            in_block = any(b.start_offset <= m.start() < b.end_offset for b in blocks)
            if not in_block:
                stats["wall1_inline_files"] += 1
                findings.append(
                    Finding(
                        gate="TEST-SEP",
                        rule="wall1-bare-test",
                        path=rel,
                        line=offset_to_line(source, m.start()),
                        message="Bare #[test] function in production src/ file",
                    )
                )
                break

    return findings, stats, rust_cache


# ---------------------------------------------------------------------------
# Gate 5: RUSTDOC-API
# ---------------------------------------------------------------------------

PUB_FN_RE = re.compile(
    r"^[ \t]*pub(?:\s+(?:const|async|unsafe))*\s+(?:extern\s+(?:\"[^\"]*\"\s+)?)?fn\s+([A-Za-z_][A-Za-z0-9_]*)\b"
)


def extract_preceding_doc_block(lines: Sequence[str], fn_line_idx: int) -> Tuple[bool, str]:
    """Walk upward from fn_line_idx - 1 over attributes and `///` doc comments."""
    doc_lines: List[str] = []
    i = fn_line_idx - 1
    in_attr_parens = 0

    while i >= 0:
        stripped = lines[i].strip()
        if stripped.startswith("///"):
            doc_lines.append(stripped[3:].strip())
            i -= 1
            continue
        if stripped.startswith("#[") or in_attr_parens > 0:
            # Handle single-line or multi-line attributes above the fn.
            in_attr_parens += stripped.count("]") - stripped.count("[")
            i -= 1
            continue
        if stripped == "":
            # Allow at most one blank line only if we haven't seen docs yet? No, Rustdoc
            # attaches across attributes but stops at blank lines only if non-doc precedes.
            break
        break

    doc_lines.reverse()
    return (len(doc_lines) > 0, "\n".join(doc_lines))


def extract_fn_signature(lines: Sequence[str], fn_line_idx: int) -> str:
    """Collect the function signature from fn_line_idx until '{' or ';'."""
    chunks: List[str] = []
    max_end = min(len(lines), fn_line_idx + 25)
    for idx in range(fn_line_idx, max_end):
        line = lines[idx]
        # Strip line comment for signature inspection
        code_part = line.split("//", 1)[0]
        chunks.append(code_part)
        if "{" in code_part or ";" in code_part:
            break
    sig = " ".join(chunks)
    # Trim body after '{'
    if "{" in sig:
        sig = sig.split("{", 1)[0]
    return sig


def fn_returns_result(sig: str) -> bool:
    if "->" not in sig:
        return False
    ret_part = sig.split("->", 1)[1]
    if "where" in ret_part:
        ret_part = ret_part.split("where", 1)[0]
    return bool(re.search(r"\b(?:[A-Za-z0-9_]+::)*Result\s*(?:<|\b)", ret_part))


def check_rustdoc_api(
    files: Sequence[Tuple[Path, str]],
    rust_cache: Dict[str, Tuple[str, str, List[CfgTestBlock]]],
) -> Tuple[List[Finding], Dict[str, int]]:
    findings: List[Finding] = []
    stats = {
        "files_checked": 0,
        "missing_mod_doc_files": 0,
        "total_pub_fns": 0,
        "missing_pub_fn_docs": 0,
        "pub_result_fns": 0,
        "missing_errors_doc": 0,
    }

    for fpath, rel in files:
        if not is_prod_rust_src(rel) or is_external_whitebox_test_file(rel):
            continue
        cached = rust_cache.get(rel)
        if cached is not None:
            source, masked, blocks = cached
        else:
            source = read_utf8(fpath)
            if source is None:
                continue
            masked = mask_rust_non_code(source)
            blocks = find_cfg_test_blocks(source, masked)

        stats["files_checked"] += 1
        lines = source.splitlines()

        # Check for module-level `//!` doc comment near the top of the file.
        has_mod_doc = False
        for line in lines[:40]:
            s = line.strip()
            if s.startswith("//!"):
                has_mod_doc = True
                break
            if s and not (s.startswith("//") or s.startswith("#![")):
                break
        if not has_mod_doc:
            stats["missing_mod_doc_files"] += 1
            findings.append(
                Finding(
                    gate="RUSTDOC-API",
                    rule="missing-module-doc",
                    path=rel,
                    line=1,
                    message="Production Rust file missing `//!` module-level documentation",
                )
            )

        # Build set of 1-based line numbers inside #[cfg(test)] blocks to skip.
        test_lines: Set[int] = set()
        for b in blocks:
            if b.is_inline_block:
                test_lines.update(range(b.start_line, b.end_line + 1))

        masked_lines = masked.splitlines()
        for idx, mline in enumerate(masked_lines):
            lineno = idx + 1
            if lineno in test_lines:
                continue
            m = PUB_FN_RE.match(mline)
            if not m:
                continue
            # Exclude pub(crate) / pub(super) / pub(in ...) — PUB_FN_RE already rejects `pub(`.
            fn_name = m.group(1)
            stats["total_pub_fns"] += 1

            has_doc, doc_text = extract_preceding_doc_block(lines, idx)
            sig = extract_fn_signature(lines, idx)
            is_result = fn_returns_result(sig)
            if is_result:
                stats["pub_result_fns"] += 1

            if not has_doc:
                stats["missing_pub_fn_docs"] += 1
                findings.append(
                    Finding(
                        gate="RUSTDOC-API",
                        rule="missing-pub-fn-doc",
                        path=rel,
                        line=lineno,
                        message=f"`pub fn {fn_name}` is missing `///` documentation",
                    )
                )
            if is_result and "# Errors" not in doc_text:
                stats["missing_errors_doc"] += 1
                findings.append(
                    Finding(
                        gate="RUSTDOC-API",
                        rule="missing-errors-section",
                        path=rel,
                        line=lineno,
                        message=f"`pub fn {fn_name}` returns `Result` but lacks `# Errors` doc section",
                    )
                )

    return findings, stats


# ---------------------------------------------------------------------------
# Reporting & CLI Entrypoint
# ---------------------------------------------------------------------------

def render_text_report(
    repo_root: Path,
    enabled_gates: Sequence[str],
    findings: Sequence[Finding],
    gate_stats: Dict[str, Dict[str, int]],
    max_samples: int,
) -> str:
    by_gate: Dict[str, List[Finding]] = collections.defaultdict(list)
    for f in findings:
        by_gate[f.gate].append(f)

    out: List[str] = []
    out.append(f"Gift Professionalism & Hygiene Audit Report")
    out.append(f"Repository : {repo_root}")
    out.append(f"Gates      : {', '.join(enabled_gates)}")
    out.append("-" * 72)

    for gate in enabled_gates:
        g_findings = by_gate.get(gate, [])
        status = "PASS" if not g_findings else "FAIL"
        out.append(f"[{status}] {gate}: {len(g_findings)} violation(s)")
        if gate in gate_stats:
            kv = ", ".join(f"{k}={v}" for k, v in gate_stats[gate].items())
            out.append(f"       metrics: {kv}")
        rule_counts = collections.Counter(f.rule for f in g_findings)
        if rule_counts:
            rc = ", ".join(f"{r}={c}" for r, c in rule_counts.most_common())
            out.append(f"       rules  : {rc}")
        for sample in g_findings[:max_samples]:
            loc = f"{sample.path}:{sample.line}" if sample.line else sample.path
            out.append(f"       - [{sample.rule}] {loc}: {sample.message}")
        if len(g_findings) > max_samples:
            out.append(f"       ... and {len(g_findings) - max_samples} more")

    out.append("-" * 72)
    out.append(f"TOTAL VIOLATIONS: {len(findings)}")
    return "\n".join(out)


def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Zero-dependency CI gate for Gift professionalism, path hygiene, SSOT lock, test separation, and Rustdoc."
    )
    parser.add_argument(
        "--repo",
        type=Path,
        default=Path("."),
        help="Path to the Gift repository root (default: current directory).",
    )
    parser.add_argument(
        "--gates",
        type=str,
        default=",".join(ALL_GATES),
        help=f"Comma-separated subset of gates to run (default: {','.join(ALL_GATES)}).",
    )
    parser.add_argument(
        "--max-samples",
        type=int,
        default=5,
        help="Maximum sample findings printed per gate in text mode (default: 5).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON summary to stdout.",
    )
    parser.add_argument(
        "--warn-only",
        action="store_true",
        help="Always exit 0 even when violations are found (read-only audit mode).",
    )
    return parser.parse_args(argv)


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = parse_args(argv)
    repo_root = args.repo.resolve()
    if not repo_root.is_dir():
        print(f"error: repository path is not a directory: {repo_root}", file=sys.stderr)
        return 2

    enabled_gates = [g.strip().upper() for g in args.gates.split(",") if g.strip()]
    unknown = [g for g in enabled_gates if g not in ALL_GATES]
    if unknown:
        print(f"error: unknown gate(s): {', '.join(unknown)}", file=sys.stderr)
        return 2

    files = list(iter_repo_files(repo_root))
    all_findings: List[Finding] = []
    gate_stats: Dict[str, Dict[str, int]] = {}
    rust_cache: Dict[str, Tuple[str, str, List[CfgTestBlock]]] = {}

    if "PROF-JARGON" in enabled_gates:
        j_findings = check_prof_jargon(repo_root, files)
        all_findings.extend(j_findings)
        gate_stats["PROF-JARGON"] = {
            "files_scanned": len(files),
            "violations": len(j_findings),
        }

    if "HYGIENE-PATH" in enabled_gates:
        p_findings = check_hygiene_paths(repo_root, files)
        all_findings.extend(p_findings)
        gate_stats["HYGIENE-PATH"] = {
            "files_scanned": len(files),
            "violations": len(p_findings),
        }

    if "SSOT-LOCK" in enabled_gates:
        s_findings, s_stats = check_ssot_lock(repo_root)
        all_findings.extend(s_findings)
        gate_stats["SSOT-LOCK"] = s_stats

    if "TEST-SEP" in enabled_gates:
        t_findings, t_stats, rust_cache = check_test_separation(files)
        all_findings.extend(t_findings)
        gate_stats["TEST-SEP"] = t_stats

    if "RUSTDOC-API" in enabled_gates:
        r_findings, r_stats = check_rustdoc_api(files, rust_cache)
        all_findings.extend(r_findings)
        gate_stats["RUSTDOC-API"] = r_stats

    if args.json:
        by_gate_counts = collections.Counter(f.gate for f in all_findings)
        payload = {
            "repo": str(repo_root),
            "enabled_gates": enabled_gates,
            "total_violations": len(all_findings),
            "counts_by_gate": {g: by_gate_counts.get(g, 0) for g in enabled_gates},
            "stats": gate_stats,
            "findings": [f.to_dict() for f in all_findings],
        }
        print(json.dumps(payload, indent=2))
    else:
        print(render_text_report(repo_root, enabled_gates, all_findings, gate_stats, args.max_samples))

    if all_findings and not args.warn_only:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
