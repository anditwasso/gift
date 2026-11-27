#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Gift Monorepo Unified Preflight Entrypoint.

Runs the 5 Core Engineering Gates in order and prints a crisp single-screen
summary table. Pass --all to also run the optional Legacy Matrix Audits.

Zero third-party dependencies. Always sets PYTHONDONTWRITEBYTECODE=1 for
child runs to prevent scripts/__pycache__ debris.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path

sys.dont_write_bytecode = True

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent


@dataclass(frozen=True)
class GateSpec:
    script: str
    args: tuple[str, ...]
    label: str
    description: str


CORE_GATES: tuple[GateSpec, ...] = (
    GateSpec(
        script="gen_ssot_projections.py",
        args=("--check",),
        label="gen_ssot_projections.py --check",
        description="SSOT projection zero-drift",
    ),
    GateSpec(
        script="check_ll1_grammar.py",
        args=(),
        label="check_ll1_grammar.py",
        description="LL(1) 0-conflict closed grammar",
    ),
    GateSpec(
        script="check_examples_p1.py",
        args=(),
        label="check_examples_p1.py",
        description="73 positive .gift corpus + Bidi/syntax guard",
    ),
    GateSpec(
        script="check_ssot.py",
        args=(),
        label="check_ssot.py",
        description="15/15 SSOT, link, DAG, orphan & public hygiene gate",
    ),
    GateSpec(
        script="check_rust0_codegen_quality.py",
        args=(),
        label="check_rust0_codegen_quality.py",
        description="Rust-0 codegen & zero-residue contract",
    ),
)

LEGACY_GATES: tuple[GateSpec, ...] = (
    GateSpec(
        script="check_pareto_16cell.py",
        args=(),
        label="check_pareto_16cell.py",
        description="16-cell Pareto frontier audit (legacy)",
    ),
    GateSpec(
        script="check_language_completeness_matrix.py",
        args=(),
        label="check_language_completeness_matrix.py",
        description="Language completeness matrix (deprecated -> 0.2.0)",
    ),
    GateSpec(
        script="check_50dim_completeness_matrix.py",
        args=(),
        label="check_50dim_completeness_matrix.py",
        description="50-dim completeness matrix (deprecated -> 0.2.0)",
    ),
)


@dataclass
class GateResult:
    spec: GateSpec
    group: str
    passed: bool
    returncode: int
    elapsed_ms: int
    stdout: str
    stderr: str


def run_gate(spec: GateSpec, group: str, child_env: dict[str, str]) -> GateResult:
    script_path = SCRIPTS_DIR / spec.script
    cmd = [sys.executable, "-B", str(script_path), *spec.args]
    t0 = time.perf_counter()
    proc = subprocess.run(
        cmd,
        cwd=str(REPO_ROOT),
        env=child_env,
        capture_output=True,
        text=True,
        check=False,
    )
    elapsed_ms = int(round((time.perf_counter() - t0) * 1000))
    return GateResult(
        spec=spec,
        group=group,
        passed=proc.returncode == 0,
        returncode=proc.returncode,
        elapsed_ms=elapsed_ms,
        stdout=proc.stdout,
        stderr=proc.stderr,
    )


def print_table(results: list[GateResult], include_legacy: bool) -> None:
    label_w = max(len(r.spec.label) for r in results)
    desc_w = max(len(r.spec.description) for r in results)
    hdr = f"  {'#':>2}  {'Gate':<{label_w}}  {'Check':<{desc_w}}  {'Status':<6}  {'Elapsed':>8}"
    rule = "  " + "-" * (len(hdr) - 2)

    mode = "Core + Legacy Audits" if include_legacy else "Core Engineering Gates"
    print(f"\nGift Preflight ({mode})")
    print(rule)
    print(hdr)
    print(rule)

    current_group = ""
    for idx, res in enumerate(results, start=1):
        if res.group != current_group:
            if current_group:
                print(rule)
            print(f"  [{res.group}]")
            current_group = res.group
        status = "PASS" if res.passed else "FAIL"
        print(
            f"  {idx:>2}  {res.spec.label:<{label_w}}  "
            f"{res.spec.description:<{desc_w}}  {status:<6}  {res.elapsed_ms:>6} ms"
        )

    print(rule)
    passed = sum(1 for r in results if r.passed)
    total = len(results)
    total_ms = sum(r.elapsed_ms for r in results)
    verdict = "PASS" if passed == total else "FAIL"
    print(f"  TOTAL: {passed}/{total} {verdict} ({total_ms} ms)\n")


def print_details(results: list[GateResult], verbose: bool) -> None:
    for res in results:
        if not res.passed or verbose:
            tag = "PASS" if res.passed else f"FAIL (exit {res.returncode})"
            print(f"=== {res.spec.label} [{tag}] ===", flush=True)
            if res.stdout.strip():
                print(res.stdout.rstrip(), flush=True)
            if res.stderr.strip():
                print(res.stderr.rstrip(), flush=True)
            print(flush=True)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run Gift monorepo Python preflight gates."
    )
    parser.add_argument(
        "--all",
        action="store_true",
        help="Also run optional/deprecated legacy completeness & Pareto audits.",
    )
    parser.add_argument(
        "-v",
        "--verbose",
        action="store_true",
        help="Print full stdout/stderr of passing gates as well as failures.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    child_env = dict(os.environ)
    child_env["PYTHONDONTWRITEBYTECODE"] = "1"

    results: list[GateResult] = []
    for spec in CORE_GATES:
        results.append(run_gate(spec, "Core Engineering Gates", child_env))

    if args.all:
        for spec in LEGACY_GATES:
            results.append(run_gate(spec, "Legacy Matrix Audits", child_env))

    print_table(results, include_legacy=args.all)
    print_details(results, verbose=args.verbose)
    return 0 if all(r.passed for r in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
