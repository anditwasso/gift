#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Unified static preflight gate runner for Gift repository checks.

Zero external dependencies (Python standard library only). Integrates:
1. `scripts/render_and_verify_diagrams.py --check` (28 Mermaid diagrams)
2. `scripts/check_rust2024_zone_matrix.py` (Rust 2024 Zone A/B/C SSOT matrix)
3. `scripts/check_professionalism_and_hygiene.py` (with tiered `--strict` / `--warn-hygiene`)
4. `scripts/sync_docs.py --check` (optional / included in full preflight)
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Sequence

ROOT = Path(__file__).resolve().parent.parent


@dataclass
class GateOutcome:
    name: str
    command: list[str]
    tier: str
    returncode: int
    passed: bool
    warned: bool
    stdout: str
    stderr: str


def run_gate(
    repo_root: Path,
    name: str,
    rel_script: str,
    extra_args: Sequence[str],
    tier: str = "required",
) -> GateOutcome:
    """Execute a Python gate script and return a structured outcome."""
    script_path = repo_root / rel_script
    cmd = [sys.executable, str(script_path), *extra_args]
    if not script_path.is_file():
        return GateOutcome(
            name=name,
            command=cmd,
            tier=tier,
            returncode=127,
            passed=(tier == "warning"),
            warned=(tier == "warning"),
            stdout="",
            stderr=f"missing gate script: {rel_script}",
        )
    proc = subprocess.run(
        cmd,
        cwd=str(repo_root),
        capture_output=True,
        text=True,
        check=False,
    )
    ok = proc.returncode == 0
    warned = (not ok) and (tier == "warning")
    return GateOutcome(
        name=name,
        command=cmd,
        tier=tier,
        returncode=proc.returncode,
        passed=(ok or warned),
        warned=warned,
        stdout=proc.stdout.strip(),
        stderr=proc.stderr.strip(),
    )


def parse_args(argv: Sequence[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run Gift static preflight gates."
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=ROOT,
        help="Path to the repository root (defaults to parent of scripts/).",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Fail on all professionalism and hygiene violations (disables warning tier).",
    )
    parser.add_argument(
        "--warn-hygiene",
        action="store_true",
        help="Run professionalism/hygiene gate in warning-only tier for legacy backlog.",
    )
    parser.add_argument(
        "--with-sync-docs",
        action="store_true",
        help="Also run scripts/sync_docs.py --check.",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON report.",
    )
    return parser.parse_args(argv)


def main(argv: Sequence[str] | None = None) -> int:
    args = parse_args(argv)
    repo_root = args.repo_root.resolve()
    hygiene_tier = "required" if (args.strict or not args.warn_hygiene) else "warning"
    hygiene_args = ["--repo", str(repo_root)]
    if hygiene_tier == "warning":
        hygiene_args.append("--warn-only")

    outcomes = [
        run_gate(
            repo_root,
            "mermaid-diagrams",
            "scripts/render_and_verify_diagrams.py",
            ["--check"],
            tier="required",
        ),
        run_gate(
            repo_root,
            "rust2024-zone-matrix",
            "scripts/check_rust2024_zone_matrix.py",
            [],
            tier="required",
        ),
        run_gate(
            repo_root,
            "professionalism-and-hygiene",
            "scripts/check_professionalism_and_hygiene.py",
            hygiene_args,
            tier=hygiene_tier,
        ),
    ]
    if args.with_sync_docs:
        outcomes.append(
            run_gate(
                repo_root,
                "sync-docs",
                "scripts/sync_docs.py",
                ["--check"],
                tier="required",
            )
        )

    all_passed = all(o.passed for o in outcomes)
    if args.json:
        print(
            json.dumps(
                {
                    "ok": all_passed,
                    "hygiene_tier": hygiene_tier,
                    "gates": [asdict(o) for o in outcomes],
                },
                indent=2,
            )
        )
    else:
        for o in outcomes:
            tag = "WARN" if o.warned else ("PASS" if o.passed else "FAIL")
            print(f"[{tag}] {o.name} (tier={o.tier}, exit={o.returncode})")
            if not o.passed or o.warned:
                for line in (o.stdout or o.stderr).splitlines()[:10]:
                    print(f"       {line}")
        print(
            f"Summary: {'PASS' if all_passed else 'FAIL'} "
            f"({sum(1 for o in outcomes if o.passed)}/{len(outcomes)} gates satisfied)"
        )
    return 0 if all_passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
