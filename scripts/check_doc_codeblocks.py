# SPDX-License-Identifier: MPL-2.0
"""Executable doctest & static syntax gate for Gift Markdown code blocks.

Scans ``README.md``, ``README.zh-CN.md``, and ``docs/tutorials/**/*.md``
(optionally ``docs/guides/**/*.md`` via ``--include-guides``) for fenced
```` ```gift ```` blocks, enforcing:

1. Zero deprecated v0.1 syntax (``@`` attributes, ``struct ``, ``impl ``,
   ``pub ``) outside comments and string literals.
2. Balanced delimiters (``()``, ``{}``, ``[]``) and Clean Spec v1.0 surface
   hygiene (no block comments ``/* ... */`` or stray semicolons ``;``).
3. Explicit fence tag handling: ``gift,ignore``, ``gift,fragment``, and
   ``gift,compile_fail``, plus automatic zero-false-positive fragment detection.
4. Optional real ``giftc check`` execution via ``--giftc <path>`` on every
   complete module/function block (combining preceding declarations from the
   same file for multi-step tutorials).
"""

from __future__ import annotations

import argparse
import dataclasses
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Iterable

FENCE_OPEN_RE = re.compile(r"^\s*```([^\s`]*)\s*$")
FENCE_CLOSE_RE = re.compile(r"^\s*```\s*$")

TOP_LEVEL_DECL_RE = re.compile(
    r"^\s*(?:fn|type|port|unit|bind|always|keep|never)\b", re.MULTILINE
)
TOP_TYPE_NAME_RE = re.compile(r"^\s*(?:type|port|unit)\s+([A-Z][A-Za-z0-9_]*)\b", re.MULTILINE)
TOP_FN_NAME_RE = re.compile(r"^\s*fn\s+([a-z_][A-Za-z0-9_]*)\b", re.MULTILINE)
UPPER_IDENT_RE = re.compile(r"\b([A-Z][A-Za-z0-9_]*)\b")
CALL_IDENT_RE = re.compile(r"\b([a-z_][A-Za-z0-9_]*)\s*\(")

LEGACY_PATTERNS: list[tuple[str, re.Pattern[str]]] = [
    ("deprecated `@` attribute syntax", re.compile(r"@")),
    ("deprecated `struct ` keyword (use `type Name { ... }`)", re.compile(r"\bstruct\s+")),
    ("deprecated `impl ` keyword", re.compile(r"\bimpl\s+")),
    ("deprecated `pub ` keyword (use leading `_` for private)", re.compile(r"\bpub\s+")),
]

CLEAN_SPEC_FORBIDDEN: list[tuple[str, re.Pattern[str]]] = [
    ("forbidden block comment `/*` (use `//`)", re.compile(r"/\*")),
    ("forbidden semicolon `;` (Gift uses newline ASI)", re.compile(r";")),
]


@dataclasses.dataclass(frozen=True)
class CodeBlock:
    path: Path
    start_line: int
    info: str
    tags: frozenset[str]
    code: str


def strip_comments_and_strings(code: str) -> str:
    """Replace string literals and line comments with spaces while preserving newlines."""
    out: list[str] = []
    i = 0
    n = len(code)
    while i < n:
        ch = code[i]
        # Line comment //, ///, //!
        if ch == "/" and i + 1 < n and code[i + 1] == "/":
            while i < n and code[i] != "\n":
                out.append(" ")
                i += 1
            continue
        # Double-quoted string literal
        if ch == '"':
            out.append(" ")
            i += 1
            while i < n and code[i] != "\n":
                if code[i] == "\\" and i + 1 < n:
                    out.append("  ")
                    i += 2
                    continue
                if code[i] == '"':
                    out.append(" ")
                    i += 1
                    break
                out.append(" ")
                i += 1
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def extract_gift_blocks(md_path: Path) -> list[CodeBlock]:
    """Extract all ```gift (and ```gift,<tags>) fenced code blocks from a Markdown file."""
    lines = md_path.read_text(encoding="utf-8").splitlines()
    blocks: list[CodeBlock] = []
    in_block = False
    info = ""
    start_line = 0
    buf: list[str] = []

    for lineno, line in enumerate(lines, start=1):
        if not in_block:
            m = FENCE_OPEN_RE.match(line)
            if m:
                raw_info = m.group(1)
                parts = [p.strip().lower() for p in raw_info.split(",") if p.strip()]
                if parts and parts[0] == "gift":
                    in_block = True
                    info = raw_info
                    start_line = lineno
                    buf = []
        else:
            if FENCE_CLOSE_RE.match(line):
                parts = [p.strip().lower() for p in info.split(",") if p.strip()]
                tags = frozenset(parts[1:])
                blocks.append(
                    CodeBlock(
                        path=md_path,
                        start_line=start_line,
                        info=info,
                        tags=tags,
                        code="\n".join(buf),
                    )
                )
                in_block = False
            else:
                buf.append(line)
    return blocks


def check_balanced_delimiters(stripped: str) -> str | None:
    """Verify (), {}, and [] are properly balanced in stripped code."""
    pairs = {")": "(", "}": "{", "]": "["}
    stack: list[str] = []
    for ch in stripped:
        if ch in "({[":
            stack.append(ch)
        elif ch in ")}]":
            if not stack or stack[-1] != pairs[ch]:
                return f"unbalanced closing delimiter `{ch}`"
            stack.pop()
    if stack:
        return f"unclosed delimiter `{stack[-1]}`"
    return None


def classify_block(block: CodeBlock, stripped: str) -> str:
    """Classify a block as ignore, compile_fail, fragment, or complete."""
    if "ignore" in block.tags:
        return "ignore"
    if "compile_fail" in block.tags:
        return "compile_fail"
    if "fragment" in block.tags:
        return "fragment"
    if not stripped.strip():
        return "fragment"
    if "..." in stripped:
        return "fragment"
    if not TOP_LEVEL_DECL_RE.search(stripped):
        return "fragment"
    return "complete"


def needs_prior_context(
    stripped: str,
    prior_types: set[str],
    prior_fns: set[str],
) -> bool:
    """Return True if this block references types or functions declared in earlier blocks."""
    local_types = set(TOP_TYPE_NAME_RE.findall(stripped))
    local_fns = set(TOP_FN_NAME_RE.findall(stripped))
    used_types = set(UPPER_IDENT_RE.findall(stripped)) - local_types
    used_calls = set(CALL_IDENT_RE.findall(stripped)) - local_fns
    return bool((used_types & prior_types) or (used_calls & prior_fns))


def run_giftc_check(giftc: Path, source: str, label: str) -> tuple[bool, str]:
    """Run `<giftc> check <tmpfile>` and return (passed, diagnostic_output)."""
    with tempfile.NamedTemporaryFile(
        mode="w",
        suffix=".gift",
        prefix="gift_doctest_",
        encoding="utf-8",
        delete=True,
    ) as tmp:
        tmp.write(source)
        tmp.write("\n")
        tmp.flush()
        proc = subprocess.run(
            [str(giftc), "check", tmp.name],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode == 0:
            return True, ""
        detail = (proc.stderr or proc.stdout).strip()
        return False, f"giftc check failed for {label} (exit {proc.returncode}): {detail}"


def collect_target_files(root: Path, include_guides: bool) -> list[Path]:
    files: list[Path] = []
    for rel in ("README.md", "README.zh-CN.md"):
        p = root / rel
        if p.is_file():
            files.append(p)
    tutorials_dir = root / "docs" / "tutorials"
    if tutorials_dir.is_dir():
        files.extend(sorted(tutorials_dir.rglob("*.md")))
    if include_guides:
        guides_dir = root / "docs" / "guides"
        if guides_dir.is_dir():
            files.extend(sorted(guides_dir.rglob("*.md")))
    return files


def check_files(
    root: Path,
    files: Iterable[Path],
    giftc: Path | None,
    verbose: bool,
) -> tuple[dict[str, int], list[str]]:
    stats = {
        "files_scanned": 0,
        "blocks_total": 0,
        "complete": 0,
        "fragment": 0,
        "compile_fail": 0,
        "ignore": 0,
        "giftc_checked": 0,
    }
    errors: list[str] = []

    for md_path in files:
        stats["files_scanned"] += 1
        blocks = extract_gift_blocks(md_path)
        rel = md_path.relative_to(root)

        prior_sources: list[str] = []
        prior_types: set[str] = set()
        prior_fns: set[str] = set()

        for block in blocks:
            stats["blocks_total"] += 1
            stripped = strip_comments_and_strings(block.code)
            kind = classify_block(block, stripped)
            stats[kind] += 1
            loc = f"{rel}:{block.start_line}"

            if verbose:
                print(f"  [{kind:12s}] {loc} ({block.info}, {len(block.code.splitlines())}L)")

            if kind == "ignore":
                continue

            # 1. Deprecated v0.1 syntax ban (all non-ignore, non-compile_fail blocks)
            if kind != "compile_fail":
                for desc, pat in LEGACY_PATTERNS:
                    if pat.search(stripped):
                        errors.append(f"{loc}: {desc}")

            # 2. Clean Spec v1.0 surface hygiene & balanced delimiters
            if kind in ("complete", "fragment"):
                for desc, pat in CLEAN_SPEC_FORBIDDEN:
                    if pat.search(stripped):
                        errors.append(f"{loc}: {desc}")
                delim_err = check_balanced_delimiters(stripped)
                if delim_err is not None:
                    errors.append(f"{loc}: {delim_err}")

            # 3. Optional live `giftc check` execution
            if giftc is not None and kind in ("complete", "compile_fail"):
                if kind == "complete" and needs_prior_context(stripped, prior_types, prior_fns):
                    source_to_check = "\n\n".join([*prior_sources, block.code])
                else:
                    source_to_check = block.code
                ok, msg = run_giftc_check(giftc, source_to_check, loc)
                stats["giftc_checked"] += 1
                if kind == "complete" and not ok:
                    errors.append(msg)
                elif kind == "compile_fail" and ok:
                    errors.append(f"{loc}: marked `compile_fail` but `giftc check` succeeded")

            # Accumulate declarations from valid complete blocks for multi-step tutorials
            if kind == "complete":
                prior_sources.append(block.code)
                prior_types.update(TOP_TYPE_NAME_RE.findall(stripped))
                prior_fns.update(TOP_FN_NAME_RE.findall(stripped))

    return stats, errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Verify Gift fenced code blocks in README and tutorial docs."
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Gift repository root (default: parent of scripts/).",
    )
    parser.add_argument(
        "--giftc",
        type=Path,
        default=None,
        help="Optional path to `giftc` binary to run live `giftc check` on complete blocks.",
    )
    parser.add_argument(
        "--include-guides",
        action="store_true",
        help="Also scan `docs/guides/**/*.md` in addition to READMEs and tutorials.",
    )
    parser.add_argument(
        "--verbose",
        action="store_true",
        help="Print per-block classification details.",
    )
    args = parser.parse_args(argv)

    root = args.root.resolve()
    giftc: Path | None = None
    if args.giftc is not None:
        giftc = args.giftc.resolve()
        if not giftc.is_file():
            print(f"ERROR: --giftc binary not found: {giftc}", file=sys.stderr)
            return 2

    files = collect_target_files(root, include_guides=args.include_guides)
    stats, errors = check_files(root, files, giftc=giftc, verbose=args.verbose)

    mode = f"live (`{giftc}`)" if giftc is not None else "static (no --giftc)"
    if errors:
        print(f"FAIL: doc codeblock gate [{mode}] found {len(errors)} violation(s):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"PASS: doc codeblock gate [{mode}] — "
        f"files={stats['files_scanned']}, blocks={stats['blocks_total']} "
        f"(complete={stats['complete']}, fragment={stats['fragment']}, "
        f"compile_fail={stats['compile_fail']}, ignore={stats['ignore']}, "
        f"giftc_checked={stats['giftc_checked']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
