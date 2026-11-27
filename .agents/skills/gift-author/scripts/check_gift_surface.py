#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Static surface validator for Gift (.gift) files.

Dynamically loads docs/spec/ref/tokens.json, docs/spec/ref/grammar.ebnf, and
docs/spec/ref/diagnostics.json to check target .gift files for:
  - Forbidden surface lexemes (';', '/* */', '@', '?.')
  - Trojan Source Bidi control characters (CVE-2021-42574)
  - Zone A raw float usage (f32/f64/Float types, float suffixes, scientific floats
    outside Zone C / TotalF64 / Decimal contexts)
  - Mandatory registered `//~ ERROR <CODE>` directives for files under tests/ui/fail/

Outputs structured JSON to stdout and exits non-zero if any error is found.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys
from typing import Any

BIDI_CODEPOINTS = {
    0x061C: "ALM (U+061C)",
    0x200E: "LRM (U+200E)",
    0x200F: "RLM (U+200F)",
    0x202A: "LRE (U+202A)",
    0x202B: "RLE (U+202B)",
    0x202C: "PDF (U+202C)",
    0x202D: "LRO (U+202D)",
    0x202E: "RLO (U+202E)",
    0x2066: "LRI (U+2066)",
    0x2067: "RLI (U+2067)",
    0x2068: "FSI (U+2068)",
    0x2069: "PDI (U+2069)",
}

ERROR_DIRECTIVE_RE = re.compile(r"//~\s*ERROR\s+([A-Z]+-[A-Z0-9-]+)")
FLOAT_SUFFIX_RE = re.compile(r"\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?(?:f32|f64)\b")
FLOAT_TYPE_RE = re.compile(r":\s*(?:f32|f64|Float32|Float64|Float)\b")
RAW_FLOAT_LIT_RE = re.compile(r"(?<![\w.])\d+\.\d+(?:[eE][+-]?\d+)?(?![\w.])")
ROUND_WORD_RE = re.compile(r"\bround\b")


def find_repo_root(start: pathlib.Path) -> pathlib.Path:
    cur = start.resolve()
    for cand in [cur, *cur.parents]:
        if (cand / "docs/spec/ref/tokens.json").is_file():
            return cand
    script_based = pathlib.Path(__file__).resolve().parents[4]
    if (script_based / "docs/spec/ref/tokens.json").is_file():
        return script_based
    raise FileNotFoundError("Could not locate repo root containing docs/spec/ref/tokens.json")


def load_spec_truth(repo_root: pathlib.Path) -> dict[str, Any]:
    tokens_path = repo_root / "docs/spec/ref/tokens.json"
    grammar_path = repo_root / "docs/spec/ref/grammar.ebnf"
    diag_path = repo_root / "docs/spec/ref/diagnostics.json"

    tokens_data = json.loads(tokens_path.read_text(encoding="utf-8"))
    grammar_text = grammar_path.read_text(encoding="utf-8")
    diag_data = json.loads(diag_path.read_text(encoding="utf-8"))

    forbidden_map: dict[str, tuple[str, str]] = {}
    for entry in tokens_data.get("forbidden_lexemes", []):
        forbidden_map[entry["lexeme"]] = (
            entry.get("diagnostic_code", "E-SYN-FORBIDDEN"),
            entry.get("reason", "Forbidden lexeme"),
        )
    # Ensure core forbidden lexemes are always covered even if schema evolves
    forbidden_map.setdefault(";", ("E-SYN-NO-SEMICOLON", "Semicolons are forbidden"))
    forbidden_map.setdefault("/*", ("E-LEX-NO-BLOCK-COMMENT", "Block comments are forbidden"))
    forbidden_map.setdefault("@", ("E-SYN-NO-AT-ATTR", "Attribute prefix '@' is forbidden"))
    forbidden_map.setdefault("?.", ("E-SYN-FORBIDDEN-OPT-CHAIN", "Optional chaining '?.' is forbidden"))

    registered_codes = {item["code"] for item in diag_data.get("codes", []) if "code" in item}
    grammar_rules = len(re.findall(r"^[A-Za-z_][A-Za-z0-9_]*\s*::=", grammar_text, re.M))

    return {
        "spec_alignment": tokens_data.get("spec_alignment", "unknown"),
        "keyword_count": len(tokens_data.get("keywords", [])),
        "raw_float_literal_token": tokens_data.get("summary", {}).get("raw_float_literal_token", False),
        "forbidden_map": forbidden_map,
        "grammar_rule_count": grammar_rules,
        "registered_codes": registered_codes,
    }


def strip_strings_and_line_comments(line: str) -> list[tuple[int, str]]:
    """Return list of (0-based col, char) outside string literals and '//' comments."""
    out: list[tuple[int, str]] = []
    i = 0
    n = len(line)
    in_str = False
    while i < n:
        ch = line[i]
        if in_str:
            if ch == "\\" and i + 1 < n:
                i += 2
                continue
            if ch == '"':
                in_str = False
            i += 1
            continue
        if ch == '"':
            in_str = True
            i += 1
            continue
        if ch == "/" and i + 1 < n and line[i + 1] == "/":
            break
        out.append((i, ch))
        i += 1
    return out


def is_ui_fail_path(file_path: pathlib.Path, repo_root: pathlib.Path) -> bool:
    try:
        rel = file_path.resolve().relative_to(repo_root.resolve())
        parts = rel.parts
    except ValueError:
        parts = file_path.parts
    for idx in range(len(parts) - 2):
        if parts[idx : idx + 3] == ("tests", "ui", "fail"):
            return True
    return False


def is_zone_c_or_decimal_line(line: str, file_text: str) -> bool:
    markers = ("TotalF64", "std.float", "Decimal", "round(", "scale", "unit ", "Zone C")
    if any(m in line for m in markers):
        return True
    if "bind std.decimal" in file_text or "std.float.TotalF64" in file_text:
        return True
    return False


def check_file(file_path: pathlib.Path, repo_root: pathlib.Path, spec: dict[str, Any]) -> dict[str, Any]:
    text = file_path.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()
    ui_fail = is_ui_fail_path(file_path, repo_root)
    violations: list[dict[str, Any]] = []
    expected_codes: list[str] = []

    if ui_fail:
        for lineno, line in enumerate(lines, start=1):
            for m in ERROR_DIRECTIVE_RE.finditer(line):
                code = m.group(1)
                expected_codes.append(code)
                if code not in spec["registered_codes"]:
                    violations.append(
                        {
                            "file": str(file_path),
                            "line": lineno,
                            "col": m.start(1) + 1,
                            "code": "E-DIAG-UNREGISTERED",
                            "severity": "error",
                            "message": f"UI fail directive references unregistered diagnostic code '{code}' (not in docs/spec/ref/diagnostics.json)",
                        }
                    )
        if not expected_codes:
            violations.append(
                {
                    "file": str(file_path),
                    "line": 1,
                    "col": 1,
                    "code": "E-UI-MISSING-ERROR-DIRECTIVE",
                    "severity": "error",
                    "message": "Negative fixture under tests/ui/fail/ must contain at least one '//~ ERROR <CODE>' directive",
                }
            )

    forbidden_map = spec["forbidden_map"]
    surface_findings: list[dict[str, Any]] = []

    for lineno, line in enumerate(lines, start=1):
        # 1. Trojan Source Bidi check (applies everywhere, including strings and comments)
        for col_idx, ch in enumerate(line):
            cp = ord(ch)
            if cp in BIDI_CODEPOINTS:
                surface_findings.append(
                    {
                        "file": str(file_path),
                        "line": lineno,
                        "col": col_idx + 1,
                        "code": "E-LEX-BIDI-CONTROL",
                        "severity": "error",
                        "message": f"Trojan Source Bidi control character {BIDI_CODEPOINTS[cp]} is forbidden",
                    }
                )

        # Build code-only segment preserving original column positions
        code_chars = strip_strings_and_line_comments(line)
        code_str = "".join(c for _, c in code_chars)
        col_lookup = [pos for pos, _ in code_chars]

        # 2. Forbidden lexemes from tokens.json (';', '/*', '@', '?.')
        for lexeme, (diag_code, reason) in forbidden_map.items():
            start = 0
            while True:
                idx = code_str.find(lexeme, start)
                if idx == -1:
                    break
                surface_findings.append(
                    {
                        "file": str(file_path),
                        "line": lineno,
                        "col": col_lookup[idx] + 1,
                        "code": diag_code,
                        "severity": "error",
                        "message": f"Forbidden lexeme '{lexeme}': {reason}",
                    }
                )
                start = idx + len(lexeme)

        # 3. Zone A raw float checks (f32/f64/Float types, float suffixes, raw float literals outside Decimal/TotalF64)
        for m in FLOAT_SUFFIX_RE.finditer(code_str):
            surface_findings.append(
                {
                    "file": str(file_path),
                    "line": lineno,
                    "col": col_lookup[m.start()] + 1,
                    "code": "E-TYP-ZONE-A-FLOAT",
                    "severity": "error",
                    "message": f"Raw float literal '{m.group(0)}' is forbidden in Zone A; use exact Decimal or std.float.TotalF64 in Zone C",
                }
            )
        for m in FLOAT_TYPE_RE.finditer(code_str):
            if "TotalF64" not in line:
                surface_findings.append(
                    {
                        "file": str(file_path),
                        "line": lineno,
                        "col": col_lookup[m.start()] + 1,
                        "code": "E-TYP-ZONE-A-FLOAT",
                        "severity": "error",
                        "message": f"Raw IEEE-754 float type '{m.group(0).strip()}' is forbidden in Zone A; use Decimal or std.float.TotalF64",
                    }
                )
        if not spec["raw_float_literal_token"] and not is_zone_c_or_decimal_line(line, text):
            for m in RAW_FLOAT_LIT_RE.finditer(code_str):
                # Distinguish Decimal literal in explicit decimal/unit files vs bare Zone A float literal
                if "Decimal" not in text and "unit " not in text and not ROUND_WORD_RE.search(text):
                    surface_findings.append(
                        {
                            "file": str(file_path),
                            "line": lineno,
                            "col": col_lookup[m.start()] + 1,
                            "code": "E-TYP-ZONE-A-FLOAT",
                            "severity": "error",
                            "message": f"Unqualified fractional literal '{m.group(0)}' in Zone A without Decimal/unit context",
                        }
                    )

    if ui_fail:
        # Negative fixtures are expected to contain intentional surface violations matching //~ ERROR
        expected_surface_hits = surface_findings
    else:
        violations.extend(surface_findings)
        expected_surface_hits = []

    return {
        "file": str(file_path),
        "is_ui_fail_fixture": ui_fail,
        "declared_error_codes": expected_codes,
        "expected_negative_hits": len(expected_surface_hits),
        "violations": violations,
    }


def collect_gift_files(targets: list[str], repo_root: pathlib.Path) -> list[pathlib.Path]:
    files: list[pathlib.Path] = []
    if not targets:
        for default_dir in ("std", "tests/ui/fail"):
            d = repo_root / default_dir
            if d.is_dir():
                files.extend(sorted(d.rglob("*.gift")))
        return files

    for raw in targets:
        p = pathlib.Path(raw)
        if not p.is_absolute():
            cand = repo_root / p
            if cand.exists():
                p = cand
        if p.is_dir():
            files.extend(sorted(p.rglob("*.gift")))
        elif p.is_file():
            files.append(p)
        else:
            raise FileNotFoundError(f"Target path not found: {raw}")
    return files


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Validate Gift (.gift) surface syntax against live spec refs.")
    parser.add_argument("targets", nargs="*", help="Target .gift file(s) or directories (default: std/ and tests/ui/fail/)")
    parser.add_argument("--repo-root", default=None, help="Explicit Gift repository root path")
    args = parser.parse_args(argv)

    repo_root = pathlib.Path(args.repo_root).resolve() if args.repo_root else find_repo_root(pathlib.Path.cwd())
    spec = load_spec_truth(repo_root)
    files = collect_gift_files(args.targets, repo_root)

    results = [check_file(f, repo_root, spec) for f in files]
    all_violations = [v for r in results for v in r["violations"]]

    report = {
        "tool": "check_gift_surface",
        "repo_root": str(repo_root),
        "spec": {
            "alignment": spec["spec_alignment"],
            "keyword_count": spec["keyword_count"],
            "grammar_rule_count": spec["grammar_rule_count"],
            "registered_diagnostic_count": len(spec["registered_codes"]),
            "raw_float_literal_token": spec["raw_float_literal_token"],
        },
        "files_checked": len(results),
        "ui_fail_fixtures_checked": sum(1 for r in results if r["is_ui_fail_fixture"]),
        "violation_count": len(all_violations),
        "status": "PASS" if not all_violations else "FAIL",
        "violations": all_violations,
    }
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if not all_violations else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
