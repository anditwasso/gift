#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Tiered fast test and build runner for the Gift workspace.

Tiers:
  Tier 0 (<5s)    : Pure in-memory unit tests (--lib, skips live rustc/fuzz spawns).
  Tier 1 (<15s)   : Crate-scoped clippy (-D warnings) + lib unit tests.
  Tier 2 (~30-45s): Full workspace --lib + fast non-CLI integration tests.
  Tier 3 (CI)     : Full workspace --all-targets including --ignored tests.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import List, Optional, Sequence

REPO_ROOT = Path(__file__).resolve().parent.parent

# Unit-test name filters skipped in Tier 0 to avoid spawning live rustc/fuzzers.
TIER0_SKIP_FILTERS: tuple[str, ...] = (
    "live_rustc",
    "rustc_",
    "live_perf",
    "fuzzer",
    "fuzz_",
)

DEFAULT_TIER1_CRATE = "gift-v1-frontend"
SOTA_WHEELS_CRATES: tuple[str, ...] = ("gift-codec", "gift-numerics", "gift-security")


def _has_nextest() -> bool:
    return shutil.which("cargo-nextest") is not None


def _base_cargo_args(jobs: Optional[int]) -> List[str]:
    args: List[str] = ["--locked"]
    if jobs is not None and jobs > 0:
        args.extend(["--jobs", str(jobs)])
    return args


def _build_tier0_commands(
    crate: Optional[str],
    jobs: Optional[int],
    use_nextest: bool,
    extra: Sequence[str],
) -> List[List[str]]:
    base = _base_cargo_args(jobs)
    scope = ["-p", crate] if crate else ["--workspace"]
    if use_nextest:
        filter_expr = " and ".join(f"not test({pat})" for pat in TIER0_SKIP_FILTERS)
        cmd = [
            "cargo",
            "nextest",
            "run",
            *scope,
            "--lib",
            *base,
            "-E",
            filter_expr,
            *extra,
        ]
        return [cmd]

    skip_args: List[str] = []
    for pat in TIER0_SKIP_FILTERS:
        skip_args.extend(["--skip", pat])
    cmd = ["cargo", "test", *scope, "--lib", *base, "--", *skip_args, *extra]
    return [cmd]


def _build_tier1_commands(
    crate: str,
    jobs: Optional[int],
    use_nextest: bool,
    extra: Sequence[str],
) -> List[List[str]]:
    base = _base_cargo_args(jobs)
    clippy_cmd = [
        "cargo",
        "clippy",
        "-p",
        crate,
        "--lib",
        *base,
        "--",
        "-D",
        "warnings",
    ]
    if use_nextest:
        test_cmd = ["cargo", "nextest", "run", "-p", crate, "--lib", *base, *extra]
    else:
        test_cmd = ["cargo", "test", "-p", crate, "--lib", *base]
        if extra:
            test_cmd.extend(["--", *extra])
    return [clippy_cmd, test_cmd]


def _build_tier2_commands(
    jobs: Optional[int],
    use_nextest: bool,
    extra: Sequence[str],
) -> List[List[str]]:
    base = _base_cargo_args(jobs)
    if use_nextest:
        lib_cmd = ["cargo", "nextest", "run", "--workspace", "--lib", *base, *extra]
        fast_int_cmd = [
            "cargo",
            "nextest",
            "run",
            "--workspace",
            "--exclude",
            "gift-cli",
            "--tests",
            *base,
            *extra,
        ]
    else:
        lib_cmd = ["cargo", "test", "--workspace", "--lib", *base]
        fast_int_cmd = [
            "cargo",
            "test",
            "--workspace",
            "--exclude",
            "gift-cli",
            "--tests",
            *base,
        ]
        if extra:
            lib_cmd.extend(["--", *extra])
            fast_int_cmd.extend(["--", *extra])
    return [lib_cmd, fast_int_cmd]


def _build_tier3_commands(
    jobs: Optional[int],
    use_nextest: bool,
    extra: Sequence[str],
) -> List[List[str]]:
    base = _base_cargo_args(jobs)
    if use_nextest:
        cmd = [
            "cargo",
            "nextest",
            "run",
            "--workspace",
            "--all-targets",
            "--run-ignored",
            "all",
            *base,
            *extra,
        ]
        return [cmd]

    cmd = [
        "cargo",
        "test",
        "--workspace",
        "--all-targets",
        *base,
        "--",
        "--include-ignored",
        *extra,
    ]
    return [cmd]


def _build_sota_wheels_commands(
    jobs: Optional[int],
    use_nextest: bool,
    extra: Sequence[str],
) -> List[List[str]]:
    base = _base_cargo_args(jobs)
    pkg_args: List[str] = []
    for pkg in SOTA_WHEELS_CRATES:
        pkg_args.extend(["-p", pkg])
    if use_nextest:
        cmd = [
            "cargo",
            "nextest",
            "run",
            *pkg_args,
            "--features",
            "sota-wheels",
            *base,
            *extra,
        ]
        return [cmd]

    cmd = [
        "cargo",
        "test",
        *pkg_args,
        "--features",
        "sota-wheels",
        *base,
    ]
    if extra:
        cmd.extend(["--", *extra])
    return [cmd]


def build_commands(
    tier: Optional[int],
    crate: Optional[str],
    jobs: Optional[int],
    use_nextest: bool,
    extra: Sequence[str],
    sota_wheels: bool = False,
) -> List[List[str]]:
    if sota_wheels and tier is None:
        return _build_sota_wheels_commands(jobs, use_nextest, extra)

    effective_tier = 0 if tier is None else tier
    if effective_tier == 0:
        cmds = _build_tier0_commands(crate, jobs, use_nextest, extra)
    elif effective_tier == 1:
        target_crate = crate or DEFAULT_TIER1_CRATE
        cmds = _build_tier1_commands(target_crate, jobs, use_nextest, extra)
    elif effective_tier == 2:
        cmds = _build_tier2_commands(jobs, use_nextest, extra)
    elif effective_tier == 3:
        cmds = _build_tier3_commands(jobs, use_nextest, extra)
    else:
        raise ValueError(f"unsupported tier: {effective_tier}")

    if sota_wheels:
        cmds.extend(_build_sota_wheels_commands(jobs, use_nextest, extra))
    return cmds


def run_commands(commands: Sequence[Sequence[str]], dry_run: bool) -> int:
    env = os.environ.copy()
    start = time.monotonic()
    for idx, cmd in enumerate(commands, start=1):
        rendered = " ".join(cmd)
        print(f"[test_fast] ({idx}/{len(commands)}) $ {rendered}")
        if dry_run:
            continue
        try:
            proc = subprocess.run(
                list(cmd),
                cwd=str(REPO_ROOT),
                env=env,
                check=False,
            )
        except OSError as exc:
            print(f"[test_fast] failed to launch command: {exc}", file=sys.stderr)
            return 127
        if proc.returncode != 0:
            elapsed = time.monotonic() - start
            print(
                f"[test_fast] FAIL (exit {proc.returncode}) after {elapsed:.2f}s",
                file=sys.stderr,
            )
            return proc.returncode
    elapsed = time.monotonic() - start
    status = "DRY-RUN" if dry_run else "PASS"
    print(f"[test_fast] {status} ({len(commands)} step(s)) in {elapsed:.2f}s")
    return 0


def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Gift 4-tier fast test & build runner.",
    )
    parser.add_argument(
        "--tier",
        type=int,
        choices=(0, 1, 2, 3),
        default=None,
        help="Execution tier: 0=pure unit, 1=crate clippy+lib, 2=workspace fast, 3=full+ignored.",
    )
    parser.add_argument(
        "--sota-wheels",
        action="store_true",
        help="Run sota-wheels bridge tests (gift-codec, gift-numerics, gift-security); combinable with --tier 2 or --tier 3.",
    )
    parser.add_argument(
        "--crate",
        type=str,
        default=None,
        help=f"Target crate name (optional for Tier 0; defaults to {DEFAULT_TIER1_CRATE} for Tier 1).",
    )
    parser.add_argument(
        "-j",
        "--jobs",
        type=int,
        default=None,
        help="Optional Cargo build job count (--jobs N).",
    )
    parser.add_argument(
        "--no-nextest",
        action="store_true",
        help="Use standard cargo test even when cargo-nextest is installed.",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print planned commands without invoking cargo.",
    )
    parser.add_argument(
        "extra",
        nargs="*",
        help="Optional extra arguments forwarded to the test runner.",
    )
    return parser.parse_args(argv)


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = parse_args(argv)
    use_nextest = (not args.no_nextest) and _has_nextest()
    commands = build_commands(
        tier=args.tier,
        crate=args.crate,
        jobs=args.jobs,
        use_nextest=use_nextest,
        extra=args.extra,
        sota_wheels=args.sota_wheels,
    )
    return run_commands(commands, dry_run=args.dry_run)


if __name__ == "__main__":
    raise SystemExit(main())
