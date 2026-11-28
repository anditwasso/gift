#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Synchronize SSOT projections and verify zero metric drift across core docs.

Runs with PYTHONDONTWRITEBYTECODE=1:
  1. scripts/gen_ssot_projections.py (or with --check)
  2. scripts/check_ssot.py
  3. Cross-document consistency check across:
     - README.md
     - PROJECT_STATUS.md
     - docs/MASTER_STATUS_TABLE.md
     - docs/spec/00_CONSTITUTION_AND_NUMBERS.md
     verifying Lean module count, Lean theorem count (100% aligned with
     scripts/gen_ssot_projections.py), positive example count,
     std module count, and CLI subcommand count (closed-loop target: 53)
     against live Layer 0 sources.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

TARGET_DOCS: tuple[str, ...] = (
    "README.md",
    "PROJECT_STATUS.md",
    "docs/MASTER_STATUS_TABLE.md",
    "docs/spec/00_CONSTITUTION_AND_NUMBERS.md",
)

# Four-stage closed-loop engineering workflow target CLI command count
# (50 baseline + spec-trace + evidence-gate + closed-loop companion command).
CLOSED_LOOP_EXPECTED_CLI_COMMANDS: int = 53

# 100% aligned with scripts/gen_ssot_projections.py (RE_LEAN_DECL & RE_LEAN_CHAR_LIT).
LEAN_THEOREM_DECL_RE = re.compile(
    r"^\s*(?:@\[[^\]]*\]\s*)*"
    r"(?:(?:private|protected|noncomputable|unsafe|partial|scoped|local)\s+)*"
    r"(theorem|lemma)\s+([A-Za-z0-9_'.]+)",
    re.MULTILINE,
)
LEAN_CHAR_LIT_RE = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u[0-9a-fA-F]{4}|[^\n])|[^'\\\n])'")
CLI_ARM_RE = re.compile(r'^\s*"([a-z0-9-]+)"(?:\s*\|\s*"[a-z0-9-]+")*\s*=>', re.MULTILINE)


@dataclass(frozen=True)
class LiveMetrics:
    lean_modules: int
    lean_theorems: int
    examples_corpus: int
    examples_dir_only: int
    std_modules: int
    cli_commands: int
    cli_commands_closed_loop_target: int = CLOSED_LOOP_EXPECTED_CLI_COMMANDS


@dataclass(frozen=True)
class DriftFinding:
    file: str
    metric: str
    line: int
    observed: int
    expected: int
    snippet: str


def find_repo_root(explicit: str | None) -> Path:
    if explicit:
        return Path(explicit).resolve()
    here = Path(__file__).resolve()
    for parent in here.parents:
        if (parent / "Cargo.toml").exists() and (parent / "scripts" / "check_ssot.py").exists():
            return parent
    return Path.cwd().resolve()


def strip_lean_comments_and_strings(src: str) -> str:
    """Replace Lean 4 block comments (nested /- ... -/), line comments (-- ...),
    char literals, and string literals with spaces while preserving line structure.
    Matches scripts/gen_ssot_projections.py verbatim."""
    out: list[str] = []
    i = 0
    n = len(src)
    block_depth = 0
    in_str = False
    while i < n:
        ch = src[i]
        if block_depth > 0:
            if ch == "/" and i + 1 < n and src[i + 1] == "-":
                block_depth += 1
                out.append("  ")
                i += 2
            elif ch == "-" and i + 1 < n and src[i + 1] == "/":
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
            if ch == "/" and i + 1 < n and src[i + 1] == "-":
                block_depth = 1
                out.append("  ")
                i += 2
            elif ch == "-" and i + 1 < n and src[i + 1] == "-":
                while i < n and src[i] != "\n":
                    out.append(" ")
                    i += 1
            elif ch == "'" and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] in ("_", "'"))):
                m_char = LEAN_CHAR_LIT_RE.match(src, i)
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
    return "".join(out)


def collect_live_metrics(repo_root: Path) -> LiveMetrics:
    # 1. Lean 4 leaf modules & theorems under proofs/lean4/Gift/<Domain>/*.lean
    # 100% aligned with scripts/gen_ssot_projections.py: scan direct domain subdirectories.
    gift_lean_root = repo_root / "proofs" / "lean4" / "Gift"
    lean_modules = 0
    lean_theorems = 0
    if gift_lean_root.is_dir():
        for domain_dir in sorted(p for p in gift_lean_root.iterdir() if p.is_dir()):
            for lean_file in sorted(domain_dir.glob("*.lean")):
                lean_modules += 1
                stripped = strip_lean_comments_and_strings(
                    lean_file.read_text(encoding="utf-8", errors="replace")
                )
                lean_theorems += len(LEAN_THEOREM_DECL_RE.findall(stripped))

    # 2. Positive P-1 corpus & examples/ count (matching scripts/check_examples_p1.py)
    examples_dir_files = (
        list((repo_root / "examples").rglob("*.gift")) if (repo_root / "examples").exists() else []
    )
    crucible_files = (
        list((repo_root / "tests" / "conformance" / "crucible").rglob("*.gift"))
        if (repo_root / "tests" / "conformance" / "crucible").exists()
        else []
    )
    std_files = list((repo_root / "std").rglob("*.gift")) if (repo_root / "std").exists() else []
    examples_corpus = len(examples_dir_files) + len(crucible_files) + len(std_files)

    # 3. CLI subcommands from crates/gift-cli/src/main.rs (excluding help flags)
    cli_main = repo_root / "crates" / "gift-cli" / "src" / "main.rs"
    cli_commands = 0
    if cli_main.exists():
        arms = CLI_ARM_RE.findall(cli_main.read_text(encoding="utf-8", errors="replace"))
        cli_commands = sum(1 for a in arms if a not in {"-h", "--help", "help"})

    return LiveMetrics(
        lean_modules=lean_modules,
        lean_theorems=lean_theorems,
        examples_corpus=examples_corpus,
        examples_dir_only=len(examples_dir_files),
        std_modules=len(std_files),
        cli_commands=cli_commands,
        cli_commands_closed_loop_target=CLOSED_LOOP_EXPECTED_CLI_COMMANDS,
    )


def parse_int(raw: str) -> int:
    return int(raw.replace(",", "").strip())


def audit_doc_metrics(
    repo_root: Path,
    live: LiveMetrics,
    expected_cli_commands: int | None = None,
) -> list[DriftFinding]:
    findings: list[DriftFinding] = []
    cli_expected = live.cli_commands if expected_cli_commands is None else expected_cli_commands

    lean_mod_patterns = [
        re.compile(r"\*\*(\d+)\*\*\s*(?:leaf\s+modules|" "\u4e2a" r"\s*Lean\s*4(?:\.\d+\.\d+)?\s*" "\u6a21\u5757" r")"),
        re.compile(r"\b(\d+)\s*(?:Lean\s*4(?:\.\d+\.\d+)?\s*modules|" "\u4e2a" r"\s*Lean\s*4(?:\.\d+\.\d+)?\s*" "\u6a21\u5757" r")"),
        re.compile("\u5171" r"\s*(\d+)\s*" "\u6a21\u5757" r"\s*/\s*[\d,]+\s*" "\u6761" r"?" "\u5b9a\u7406"),
        re.compile(r"Lean\s*4\s*" "\u6a21\u5757\u6570" r"[^\n]*?\|\s*\*\*(\d+)\*\*"),
        re.compile(r"N-11\s*\|\s*Lean\s*4\s*" "\u5f62\u5f0f\u5316\u8bc1\u660e\u6a21\u5757\u6570" r"\s*\|\s*`(\d+)`"),
    ]
    lean_thm_patterns = [
        re.compile(r"\*\*([\d,]+)\*\*\s*(?:mechanized\s+theorems|" "\u6761\u673a\u68b0\u5316\u5b9a\u7406" r")"),
        re.compile(r"/\s*([\d,]+)\s*(?:theorems|" "\u6761" r"(?:" "\u673a\u68b0\u5316" r")?" "\u5b9a\u7406" r"|" "\u5b9a\u7406" r")"),
        re.compile(r"`([\d,]+)`\s*" "\u6761\u5b9a\u7406"),
        re.compile("\u5b9e\u6d4b" r"\s*`theorem`/`lemma`\s*" "\u603b\u6570" r"[^\n]*?\|\s*\*\*([\d,]+)"),
    ]
    examples_patterns = [
        re.compile(r"\*\*(\d+)\*\*\s*(?:" "\u4e2a\u6b63\u5411" r"\s*`?\.gift`?\s*" "\u793a\u4f8b" r"|positive\s+P-1\s+`?\.gift`?\s+examples)"),
        re.compile(r"\b(\d+)\s*(?:P-1\s+examples|" "\u4e2a\u6b63\u5411" r"\s*`?\.gift`?\s*" "\u793a\u4f8b" r")"),
    ]
    std_mod_patterns = [
        re.compile(r"\b(\d+)\s*(?:`?std(?:\.\*)?`?\s+modules|" "\u4e2a" r"\s*`?std(?:\.\*)?`?\s*" "\u6807\u51c6\u5e93\u6a21\u5757" r"|" "\u4e2a\u6807\u51c6\u5e93\u6a21\u5757" r")"),
    ]
    cli_cmd_patterns = [
        re.compile(
            r"(?:\*\*)?\b(\d+)\b(?:\*\*)?\s*(?:" "\u4e2a" r"\s*)?(?:`?giftc`?\s+)?(?:CLI\s+)?(?:subcommands|commands|" "\u5b50\u547d\u4ee4" r")"
        ),
    ]

    for rel in TARGET_DOCS:
        fpath = repo_root / rel
        if not fpath.exists():
            findings.append(
                DriftFinding(
                    file=rel,
                    metric="file_missing",
                    line=0,
                    observed=0,
                    expected=1,
                    snippet=f"Required document missing: {rel}",
                )
            )
            continue

        lines = fpath.read_text(encoding="utf-8", errors="replace").splitlines()
        for lineno, line in enumerate(lines, start=1):
            if "58 \u6a21\u5757\u57fa\u7ebf" in line and "65 \u6a21\u5757" not in line:
                continue

            for pat in lean_mod_patterns:
                for m in pat.finditer(line):
                    val = parse_int(m.group(1))
                    if val != live.lean_modules:
                        findings.append(
                            DriftFinding(rel, "lean_modules", lineno, val, live.lean_modules, line.strip()[:120])
                        )

            for pat in lean_thm_patterns:
                for m in pat.finditer(line):
                    val = parse_int(m.group(1))
                    if val >= 500 and val != live.lean_theorems:
                        findings.append(
                            DriftFinding(rel, "lean_theorems", lineno, val, live.lean_theorems, line.strip()[:120])
                        )

            for pat in examples_patterns:
                for m in pat.finditer(line):
                    val = parse_int(m.group(1))
                    if val not in {live.examples_corpus, live.examples_dir_only}:
                        findings.append(
                            DriftFinding(rel, "examples_count", lineno, val, live.examples_corpus, line.strip()[:120])
                        )

            for pat in std_mod_patterns:
                for m in pat.finditer(line):
                    val = parse_int(m.group(1))
                    if val != live.std_modules:
                        findings.append(
                            DriftFinding(rel, "std_modules", lineno, val, live.std_modules, line.strip()[:120])
                        )

            m_split = re.search(r"`7`\s*" "\u6838\u5fc3" r"\s*\+\s*`23`\s*" "\u6269\u5c55", line)
            if m_split and live.std_modules != 30:
                findings.append(
                    DriftFinding(rel, "std_modules", lineno, 30, live.std_modules, line.strip()[:120])
                )

            for pat in cli_cmd_patterns:
                for m in pat.finditer(line):
                    val = parse_int(m.group(1))
                    if val != cli_expected:
                        findings.append(
                            DriftFinding(rel, "cli_commands", lineno, val, cli_expected, line.strip()[:120])
                        )

    unique: dict[tuple[str, str, int, int], DriftFinding] = {}
    for f in findings:
        unique[(f.file, f.metric, f.line, f.observed)] = f
    return [unique[k] for k in sorted(unique.keys())]


def run_child_script(repo_root: Path, script_rel: str, args: list[str]) -> tuple[bool, int, str]:
    env = dict(os.environ)
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    cmd = [sys.executable, "-B", str(repo_root / script_rel), *args]
    proc = subprocess.run(
        cmd,
        cwd=str(repo_root),
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    combined = (proc.stdout + "\n" + proc.stderr).strip()
    return proc.returncode == 0, proc.returncode, combined


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run SSOT projection sync/check, check_ssot.py, and 4-doc metric drift verification."
    )
    parser.add_argument(
        "--repo-root",
        type=str,
        default=None,
        help="Explicit repository root path (auto-detected if omitted).",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Pass --check to scripts/gen_ssot_projections.py (do not overwrite projections).",
    )
    parser.add_argument(
        "--expected-cli-commands",
        type=int,
        default=None,
        help=(
            "Override expected CLI subcommand count (defaults to live count from "
            f"crates/gift-cli/src/main.rs; closed-loop target: {CLOSED_LOOP_EXPECTED_CLI_COMMANDS})."
        ),
    )
    parser.add_argument(
        "--report-only",
        action="store_true",
        help="Report 4-doc metric drifts without returning exit code 1 for doc drift.",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit structured JSON report to stdout.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    repo_root = find_repo_root(args.repo_root)

    proj_args = ["--check"] if args.check else []
    proj_ok, proj_rc, proj_out = run_child_script(repo_root, "scripts/gen_ssot_projections.py", proj_args)
    ssot_ok, ssot_rc, ssot_out = run_child_script(repo_root, "scripts/check_ssot.py", [])

    live = collect_live_metrics(repo_root)
    drifts = audit_doc_metrics(repo_root, live, expected_cli_commands=args.expected_cli_commands)
    docs_ok = len(drifts) == 0

    payload: dict[str, Any] = {
        "repo_root": str(repo_root),
        "mode": "check" if args.check else "sync",
        "gates": {
            "gen_ssot_projections": {"passed": proj_ok, "returncode": proj_rc},
            "check_ssot": {"passed": ssot_ok, "returncode": ssot_rc},
            "core_doc_metric_consistency": {"passed": docs_ok, "drift_count": len(drifts)},
        },
        "live_metrics": asdict(live),
        "drifts": [asdict(d) for d in drifts],
    }

    if args.json:
        print(json.dumps(payload, indent=2, ensure_ascii=False))
    else:
        print("=== Gift SSOT Sync & Zero-Drift Verification ===")
        print(f"1. gen_ssot_projections.py {'--check' if args.check else ''}: {'PASS' if proj_ok else f'FAIL (rc={proj_rc})'}")
        if not proj_ok and proj_out:
            print(proj_out)
        print(f"2. check_ssot.py: {'PASS' if ssot_ok else f'FAIL (rc={ssot_rc})'}")
        if not ssot_ok and ssot_out:
            print(ssot_out)
        print("3. Live Layer-0 Ground Truth:")
        print(
            f"   - Lean 4 leaf modules : {live.lean_modules}\n"
            f"   - Lean 4 theorems     : {live.lean_theorems}\n"
            f"   - Positive .gift corpus: {live.examples_corpus} (examples/ only: {live.examples_dir_only})\n"
            f"   - std/*.gift modules  : {live.std_modules}\n"
            f"   - giftc CLI commands  : {live.cli_commands} (closed-loop target: {live.cli_commands_closed_loop_target})"
        )
        print(f"4. Core-Doc Metric Consistency ({len(TARGET_DOCS)} files): {'PASS (0 drift)' if docs_ok else f'DRIFT ({len(drifts)} findings)'}")
        for d in drifts:
            print(
                f"   [DRIFT] {d.file}:{d.line} ({d.metric}): observed={d.observed}, expected={d.expected} | {d.snippet}"
            )

    if not proj_ok or not ssot_ok:
        return 1
    if not docs_ok and not args.report_only:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
