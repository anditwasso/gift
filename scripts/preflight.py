#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Gift Monorepo Unified Preflight Entrypoint.

Runs the 5 falsifiable Core Hard Gates by default (per WS-40 & WS-43) and
prints a crisp single-screen summary table. Deprecated legacy matrix audits
are strictly isolated behind --all so they never slow down or pollute default
preflight runs.

Execution model:
  - Gate 1 (`gen_ssot_projections.py --check`) runs first serially.
  - Independent read-only gates 2..N run concurrently via ThreadPoolExecutor
    with CPU-aware worker bounding and heaviest-first scheduling (pass --serial
    to fall back to deterministic sequential execution).
  - Table output and failure details are always emitted in deterministic order.
  - Zero third-party dependencies. Always sets PYTHONDONTWRITEBYTECODE=1 and
    passes `-B` to child interpreters to guarantee zero `.pyc` residue.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import os
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path

sys.dont_write_bytecode = True
os.environ["PYTHONDONTWRITEBYTECODE"] = "1"

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent

CORE_GROUP_LABEL = "Core Hard Gates"
LEGACY_GROUP_LABEL = "Deprecated Legacy Audits (--all only)"


@dataclass(frozen=True)
class GateSpec:
    script: str
    args: tuple[str, ...]
    label: str
    description: str
    weight: int = 1


CORE_GATES: tuple[GateSpec, ...] = (
    GateSpec(
        script="gen_ssot_projections.py",
        args=("--check",),
        label="gen_ssot_projections.py --check",
        description="SSOT projection zero-drift",
        weight=3,
    ),
    GateSpec(
        script="check_ll1_grammar.py",
        args=(),
        label="check_ll1_grammar.py",
        description="LL(1) 0-conflict closed grammar",
        weight=1,
    ),
    GateSpec(
        script="check_examples_p1.py",
        args=(),
        label="check_examples_p1.py",
        description="73 positive .gift corpus + Bidi/syntax guard",
        weight=2,
    ),
    GateSpec(
        script="check_ssot.py",
        args=(),
        label="check_ssot.py",
        description="45/45 SSOT, link, DAG, WS-39/41/42/43 & hygiene gate",
        weight=10,
    ),
    GateSpec(
        script="check_rust0_codegen_quality.py",
        args=(),
        label="check_rust0_codegen_quality.py",
        description="Rust-0 codegen & zero-residue contract",
        weight=8,
    ),
)

LEGACY_GATES: tuple[GateSpec, ...] = (
    GateSpec(
        script="check_pareto_16cell.py",
        args=(),
        label="check_pareto_16cell.py",
        description="16-cell Pareto frontier audit (deprecated legacy)",
        weight=5,
    ),
    GateSpec(
        script="check_language_completeness_matrix.py",
        args=(),
        label="check_language_completeness_matrix.py",
        description="Language completeness matrix (deprecated -> 0.2.0)",
        weight=6,
    ),
    GateSpec(
        script="check_50dim_completeness_matrix.py",
        args=(),
        label="check_50dim_completeness_matrix.py",
        description="50-dim completeness matrix (deprecated -> 0.2.0)",
        weight=2,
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


def run_gates(
    planned: list[tuple[GateSpec, str]],
    child_env: dict[str, str],
    serial: bool,
) -> tuple[list[GateResult], int]:
    t_wall0 = time.perf_counter()
    if not planned:
        return [], 0

    if serial or len(planned) == 1:
        results = [run_gate(spec, group, child_env) for spec, group in planned]
        wall_ms = int(round((time.perf_counter() - t_wall0) * 1000))
        return results, wall_ms

    # Gate 1 (`gen_ssot_projections.py --check`) always runs serially first.
    first_spec, first_group = planned[0]
    first_result = run_gate(first_spec, first_group, child_env)

    # Gates 2..N are independent read-only static gates; schedule heaviest first
    # (LPT) with CPU-aware worker bounding to prevent oversubscription thrash
    # in constrained containers while preserving deterministic output order.
    rest = planned[1:]
    rest_results: list[GateResult | None] = [None] * len(rest)
    cpu_budget = max(2, (os.cpu_count() or 2) + 1)
    max_workers = min(len(rest), cpu_budget)
    schedule_order = sorted(range(len(rest)), key=lambda i: -rest[i][0].weight)
    with concurrent.futures.ThreadPoolExecutor(max_workers=max_workers) as executor:
        future_to_idx = {
            executor.submit(run_gate, rest[idx][0], rest[idx][1], child_env): idx
            for idx in schedule_order
        }
        for fut in concurrent.futures.as_completed(future_to_idx):
            idx = future_to_idx[fut]
            rest_results[idx] = fut.result()

    # Reassemble in strict deterministic order.
    ordered: list[GateResult] = [first_result]
    ordered.extend(r for r in rest_results if r is not None)
    wall_ms = int(round((time.perf_counter() - t_wall0) * 1000))
    return ordered, wall_ms


def print_table(
    results: list[GateResult],
    include_legacy: bool,
    wall_ms: int,
    serial: bool,
) -> None:
    label_w = max(len(r.spec.label) for r in results)
    desc_w = max(len(r.spec.description) for r in results)
    hdr = f"  {'#':>2}  {'Gate':<{label_w}}  {'Check':<{desc_w}}  {'Status':<6}  {'Elapsed':>8}"
    rule = "  " + "-" * (len(hdr) - 2)

    scope = (
        "Core Hard Gates + Deprecated Legacy Audits"
        if include_legacy
        else "Core Hard Gates (default; pass --all for deprecated legacy audits)"
    )
    exec_mode = "serial" if serial else "parallel"
    print(f"\nGift Preflight ({scope} | {exec_mode})")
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
    sum_ms = sum(r.elapsed_ms for r in results)
    verdict = "PASS" if passed == total else "FAIL"
    print(f"  TOTAL: {passed}/{total} {verdict} (wall {wall_ms} ms, cumulative {sum_ms} ms)\n")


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
        description=(
            "Run Gift monorepo Python preflight gates. Runs only the 5 Core Hard Gates "
            "by default (WS-40/WS-43); pass --all to also run deprecated legacy audits."
        )
    )
    parser.add_argument(
        "--all",
        action="store_true",
        help="Also run deprecated legacy completeness & Pareto audits (isolated from default preflight).",
    )
    parser.add_argument(
        "--serial",
        action="store_true",
        help="Run all gates sequentially instead of executing read-only gates 2..N concurrently.",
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

    planned: list[tuple[GateSpec, str]] = [
        (spec, CORE_GROUP_LABEL) for spec in CORE_GATES
    ]
    if args.all:
        planned.extend((spec, LEGACY_GROUP_LABEL) for spec in LEGACY_GATES)

    results, wall_ms = run_gates(planned, child_env, serial=args.serial)

    print_table(results, include_legacy=args.all, wall_ms=wall_ms, serial=args.serial)
    print_details(results, verbose=args.verbose)
    return 0 if all(r.passed for r in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
