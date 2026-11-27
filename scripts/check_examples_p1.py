#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Static P-1 positive-source gate for Gift (.gift) files (Track 10).

Zero external dependencies (Python 3.11 standard library only).
Loads the authoritative 22-keyword lexicon from docs/spec/ref/tokens.json and
scans all required positive `.gift` source directories across the repository
(failing closed if any required directory is missing or empty):
  - `examples/**/*.gift`
  - `tests/conformance/crucible/*.gift`
  - `std/**/*.gift`
  - `compiler/**/*.gift`

Each file is checked on raw source for Trojan Source Unicode Bidi controls and
after stripping `//` line comments, double-quoted strings, and single-quoted
character literals for forbidden syntax.

Checks:
  (a) 0 forbidden semicolons (`;`)
  (b) 0 forbidden attribute sigils (`@`)
  (c) 0 forbidden block comments (`/*`)
  (d) 0 retired/bloated keywords as standalone identifiers:
      pub, let, var, if, while, return, decreases, with_lease
  (e) 0 forbidden optional chaining operators (`?.`)
  (f) 0 Unicode Bidi Trojan Source control characters (`U+202A`..`U+202E`, `U+2066`..`U+2069`)

Exits 0 on PASS, 1 on FAIL.
"""

from __future__ import annotations

import json
import re
import sys
from dataclasses import dataclass
from pathlib import Path

EXPECTED_KEYWORD_COUNT = 22
TOKENS_JSON_REL = Path("docs/spec/ref/tokens.json")
SCAN_SPECS: tuple[tuple[str, str], ...] = (
    ("examples", "examples/**/*.gift"),
    ("tests/conformance/crucible", "tests/conformance/crucible/*.gift"),
    ("std", "std/**/*.gift"),
    ("compiler", "compiler/**/*.gift"),
)
SCAN_GLOBS: tuple[str, ...] = tuple(pattern for _, pattern in SCAN_SPECS)
RETIRED_KEYWORDS: tuple[str, ...] = (
    "pub",
    "let",
    "var",
    "if",
    "while",
    "return",
    "decreases",
    "with_lease",
)
RETIRED_KEYWORD_RE = re.compile(
    r"(?<![A-Za-z0-9_])(" + "|".join(re.escape(kw) for kw in RETIRED_KEYWORDS) + r")(?![A-Za-z0-9_])"
)
BIDI_TROJAN_RE = re.compile(r"[\u202A-\u202E\u2066-\u2069]")


@dataclass(frozen=True)
class Violation:
    path: str
    line: int
    col: int
    rule: str
    detail: str


def load_authoritative_keywords(repo_root: Path) -> list[str]:
    """Read and validate the authoritative 22-keyword list from tokens.json."""
    tokens_path = repo_root / TOKENS_JSON_REL
    if not tokens_path.is_file():
        raise FileNotFoundError(f"Missing authoritative lexicon: {tokens_path}")

    data = json.loads(tokens_path.read_text(encoding="utf-8"))
    keywords = data.get("keywords")
    if not isinstance(keywords, list) or not all(isinstance(k, str) for k in keywords):
        raise ValueError(f"Invalid 'keywords' array in {TOKENS_JSON_REL}")

    if len(keywords) != EXPECTED_KEYWORD_COUNT:
        raise ValueError(
            f"Expected {EXPECTED_KEYWORD_COUNT} authoritative keywords in {TOKENS_JSON_REL}, "
            f"found {len(keywords)}"
        )

    overlap = sorted(set(keywords).intersection(RETIRED_KEYWORDS))
    if overlap:
        raise ValueError(
            f"Retired keywords unexpectedly present in {TOKENS_JSON_REL}: {', '.join(overlap)}"
        )

    return keywords


def strip_comments_and_literals(source: str) -> str:
    """Strip `//` line comments and double/single-quoted literals while preserving line/col layout.

    Note: `/*` is intentionally NOT stripped so forbidden block-comment openers remain detectable.
    """
    out: list[str] = []
    n = len(source)
    i = 0

    while i < n:
        ch = source[i]

        # Line comment: // ... up to newline
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            out.append("  ")
            i += 2
            while i < n and source[i] != "\n":
                out.append(" ")
                i += 1
            continue

        # Triple-quoted string literal: """ ... """
        if ch == '"' and i + 2 < n and source[i + 1] == '"' and source[i + 2] == '"':
            out.append("   ")
            i += 3
            while i < n:
                if source[i] == "\\" and i + 1 < n:
                    out.append(" ")
                    out.append("\n" if source[i + 1] == "\n" else " ")
                    i += 2
                elif (
                    source[i] == '"'
                    and i + 2 < n
                    and source[i + 1] == '"'
                    and source[i + 2] == '"'
                ):
                    out.append("   ")
                    i += 3
                    break
                else:
                    out.append("\n" if source[i] == "\n" else " ")
                    i += 1
            continue

        # Double-quoted string literal: "..."
        if ch == '"':
            out.append(" ")
            i += 1
            while i < n and source[i] != "\n":
                if source[i] == "\\" and i + 1 < n and source[i + 1] != "\n":
                    out.append("  ")
                    i += 2
                elif source[i] == '"':
                    out.append(" ")
                    i += 1
                    break
                else:
                    out.append(" ")
                    i += 1
            continue

        # Single-quoted character literal: '...'
        if ch == "'":
            out.append(" ")
            i += 1
            while i < n and source[i] != "\n":
                if source[i] == "\\" and i + 1 < n and source[i + 1] != "\n":
                    out.append("  ")
                    i += 2
                elif source[i] == "'":
                    out.append(" ")
                    i += 1
                    break
                else:
                    out.append(" ")
                    i += 1
            continue

        out.append(ch)
        i += 1

    return "".join(out)


def check_file(repo_root: Path, file_path: Path) -> list[Violation]:
    """Run all P-1 static checks on a single `.gift` file."""
    rel = file_path.relative_to(repo_root).as_posix()
    raw = file_path.read_text(encoding="utf-8")
    stripped = strip_comments_and_literals(raw)
    violations: list[Violation] = []

    # (f) Forbidden Unicode Bidi Trojan Source control characters (checked on raw text incl. comments/strings)
    for lineno, raw_line in enumerate(raw.splitlines(), start=1):
        for match in BIDI_TROJAN_RE.finditer(raw_line):
            cp = ord(match.group(0))
            violations.append(
                Violation(
                    rel,
                    lineno,
                    match.start() + 1,
                    "E-LEX-BIDI-TROJAN",
                    f"forbidden Unicode Bidi control U+{cp:04X}",
                )
            )

    for lineno, line in enumerate(stripped.splitlines(), start=1):
        # (a) Forbidden semicolon `;`
        for match in re.finditer(r";", line):
            violations.append(
                Violation(rel, lineno, match.start() + 1, "E-SYN-NO-SEMICOLON", "forbidden ';'")
            )

        # (b) Forbidden attribute sigil `@`
        for match in re.finditer(r"@", line):
            violations.append(
                Violation(rel, lineno, match.start() + 1, "E-SYN-NO-AT-ATTR", "forbidden '@'")
            )

        # (c) Forbidden block comment opener `/*`
        for match in re.finditer(r"/\*", line):
            violations.append(
                Violation(rel, lineno, match.start() + 1, "E-LEX-NO-BLOCK-COMMENT", "forbidden '/*'")
            )

        # (d) Retired/bloated keywords as standalone identifiers
        for match in RETIRED_KEYWORD_RE.finditer(line):
            kw = match.group(1)
            violations.append(
                Violation(
                    rel,
                    lineno,
                    match.start() + 1,
                    "E-SYN-RETIRED-KEYWORD",
                    f"retired keyword '{kw}'",
                )
            )

        # (e) Forbidden optional chaining operator `?.`
        for match in re.finditer(r"\?\.", line):
            violations.append(
                Violation(
                    rel,
                    lineno,
                    match.start() + 1,
                    "E-SYN-FORBIDDEN-OPT-CHAIN",
                    "forbidden '?.'",
                )
            )

    return violations


def collect_target_files_by_dir(
    repo_root: Path,
) -> tuple[list[Path], list[tuple[str, int]], list[str]]:
    """Collect sorted positive `.gift` files and per-directory counts for required scan roots.

    Returns (sorted_files, dir_counts, dir_errors) where `dir_errors` flags any
    missing or empty required scan directory so the gate fails closed.
    """
    found: set[Path] = set()
    dir_counts: list[tuple[str, int]] = []
    dir_errors: list[str] = []
    for base_dir, pattern in SCAN_SPECS:
        dir_path = repo_root / base_dir
        if not dir_path.is_dir():
            dir_counts.append((base_dir, 0))
            dir_errors.append(f"missing required scan directory: {base_dir}")
            continue
        matched = sorted(path.resolve() for path in repo_root.glob(pattern) if path.is_file())
        dir_counts.append((base_dir, len(matched)))
        if not matched:
            dir_errors.append(f"empty required scan directory (0 .gift files): {base_dir}")
            continue
        found.update(matched)
    return sorted(found), dir_counts, dir_errors


def collect_target_files(repo_root: Path) -> list[Path]:
    """Collect and sort all positive `.gift` files across configured globs."""
    files, _, _ = collect_target_files_by_dir(repo_root)
    return files


def main() -> int:
    repo_root = Path(__file__).resolve().parent.parent

    try:
        keywords = load_authoritative_keywords(repo_root)
    except (OSError, ValueError, json.JSONDecodeError) as exc:
        print(f"ERROR: failed to load {TOKENS_JSON_REL}: {exc}", file=sys.stderr)
        print("STATUS: FAIL")
        return 1

    target_files, dir_counts, dir_errors = collect_target_files_by_dir(repo_root)
    if dir_errors:
        for err in dir_errors:
            print(f"ERROR: {err}", file=sys.stderr)
        print("STATUS: FAIL")
        return 1

    if not target_files:
        print("ERROR: no target .gift files found under configured paths", file=sys.stderr)
        print("STATUS: FAIL")
        return 1

    all_violations: list[Violation] = []
    for path in target_files:
        all_violations.extend(check_file(repo_root, path))

    dir_summary = ", ".join(f"{name} ({count})" for name, count in dir_counts)
    print(f"Authoritative lexicon : {TOKENS_JSON_REL.as_posix()} ({len(keywords)} keywords)")
    print(f"Scanned directories   : {dir_summary}")
    print(f"Files checked         : {len(target_files)}")
    print(f"Violations found      : {len(all_violations)}")

    if all_violations:
        for v in all_violations:
            print(f"  {v.path}:{v.line}:{v.col} [{v.rule}] {v.detail}")
        print("STATUS: FAIL")
        return 1

    print("STATUS: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
