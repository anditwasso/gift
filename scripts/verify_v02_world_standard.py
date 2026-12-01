#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Wave 8 Unified World-Standard Preflight Gate (v0.2 Hygiene & Constitutional Audit).

Performs a complete, zero-mercy world-standard hygiene and constitutional audit
in a single command using only the Python 3 standard library:

  1. Forbidden Legacy v0.1 Zombie String Scan:
     Scans `.github/workflows/*.yml`, `scripts/*` (excluding this script),
     root `*.md`, `BOUNDARY_MANIFEST.json`, and `llms.txt` for deleted v0.1
     identifiers (`gift-v1-frontend`, `gift-cli`, `gift-client-wasm`,
     `sota-wheels`, `{syn, sha2}`).
     Historical mentions are permitted strictly inside `CHANGELOG.md` under
     the `## [0.1.0]` section.

  2. Constitutional Mechanical Sub-Gates:
     Executes and asserts exit code 0 for:
       - `scripts/check_star11_dag.py`
       - `scripts/check_tcb_sloc.py`
       - `spec/machine/check_clean_spec.py`

  3. Exact Asset Counts & Legacy Artifact Absence:
     Verifies exact file counts:
       - `examples/v1_showcase/` : 6 files
       - `std/`                  : 58 `.gift` files
       - `compiler/`             : 10 `.gift` files
       - `proofs/lean4/`         : 95 `.lean` files
     And asserts legacy paths are completely removed:
       - `examples/basics`
       - `.github/workflows/rust-lean-ci.yml`
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Dict, List, Optional, Sequence, Tuple


FORBIDDEN_ZOMBIE_STRINGS: Tuple[str, ...] = (
    "gift-v1-frontend",
    "gift-cli",
    "gift-client-wasm",
    "sota-wheels",
    "{syn, sha2}",
)

CONSTITUTIONAL_SUBGATES: Tuple[str, ...] = (
    "scripts/check_star11_dag.py",
    "scripts/check_tcb_sloc.py",
    "spec/machine/check_clean_spec.py",
)

EXPECTED_ASSET_COUNTS: Tuple[Tuple[str, Optional[str], int], ...] = (
    ("examples/v1_showcase", None, 6),
    ("std", ".gift", 58),
    ("compiler", ".gift", 10),
    ("proofs/lean4", ".lean", 95),
)

FORBIDDEN_LEGACY_PATHS: Tuple[str, ...] = (
    "examples/basics",
    ".github/workflows/rust-lean-ci.yml",
)

CHANGELOG_SECTION_RE = re.compile(r"^##\s+\[([^\]]+)\]")
ALLOWED_CHANGELOG_SECTION = "0.1.0"


@dataclass
class ZombieHit:
    file: str
    line: int
    token: str
    excerpt: str


@dataclass
class SubgateResult:
    script: str
    returncode: int
    passed: bool
    stdout: str
    stderr: str


@dataclass
class AssetCountResult:
    directory: str
    extension: Optional[str]
    expected: int
    actual: int
    passed: bool
    exists: bool


@dataclass
class LegacyPathResult:
    path: str
    absent: bool


@dataclass
class AuditReport:
    repo_root: str
    zombie_files_scanned: int = 0
    zombie_hits: List[ZombieHit] = field(default_factory=list)
    zombie_missing_targets: List[str] = field(default_factory=list)
    subgates: List[SubgateResult] = field(default_factory=list)
    asset_counts: List[AssetCountResult] = field(default_factory=list)
    legacy_paths: List[LegacyPathResult] = field(default_factory=list)

    @property
    def gate1_passed(self) -> bool:
        return not self.zombie_hits and not self.zombie_missing_targets

    @property
    def gate2_passed(self) -> bool:
        return bool(self.subgates) and all(g.passed for g in self.subgates)

    @property
    def gate3_passed(self) -> bool:
        return (
            all(a.passed for a in self.asset_counts)
            and all(p.absent for p in self.legacy_paths)
        )

    @property
    def overall_passed(self) -> bool:
        return self.gate1_passed and self.gate2_passed and self.gate3_passed


def collect_zombie_scan_targets(
    repo_root: Path, self_path: Path
) -> Tuple[List[Path], List[str]]:
    """Collect deterministic sorted file list for Gate 1 scanning."""
    targets: Dict[Path, None] = {}
    missing_targets: List[str] = []

    # 1. .github/workflows/*.yml
    workflows_dir = repo_root / ".github" / "workflows"
    if workflows_dir.is_dir():
        for path in sorted(workflows_dir.glob("*.yml")):
            if path.is_file():
                targets[path.resolve()] = None
    else:
        missing_targets.append(".github/workflows")

    # 2. scripts/* (excluding this script and bytecode/directories)
    scripts_dir = repo_root / "scripts"
    if scripts_dir.is_dir():
        for path in sorted(scripts_dir.iterdir()):
            if not path.is_file():
                continue
            resolved = path.resolve()
            if resolved == self_path:
                continue
            if path.suffix in {".pyc", ".pyo"}:
                continue
            targets[resolved] = None
    else:
        missing_targets.append("scripts")

    # 3. Root *.md
    for path in sorted(repo_root.glob("*.md")):
        if path.is_file():
            targets[path.resolve()] = None

    # 4. Root BOUNDARY_MANIFEST.json and llms.txt
    for rel in ("BOUNDARY_MANIFEST.json", "llms.txt"):
        p = repo_root / rel
        if p.is_file():
            targets[p.resolve()] = None
        else:
            missing_targets.append(rel)

    sorted_targets = sorted(
        targets.keys(), key=lambda p: p.relative_to(repo_root.resolve()).as_posix()
    )
    return sorted_targets, missing_targets


def scan_file_for_zombies(
    file_path: Path, repo_root: Path
) -> List[ZombieHit]:
    """Scan a single file for forbidden v0.1 zombie tokens.

    For root `CHANGELOG.md`, lines strictly inside the `## [0.1.0]` section
    are exempt so historical release notes remain intact.
    """
    rel_posix = file_path.resolve().relative_to(repo_root.resolve()).as_posix()
    is_changelog = rel_posix == "CHANGELOG.md"

    text = file_path.read_text(encoding="utf-8", errors="replace")
    hits: List[ZombieHit] = []
    current_section: Optional[str] = None

    for lineno, line in enumerate(text.splitlines(), start=1):
        if is_changelog:
            m = CHANGELOG_SECTION_RE.match(line)
            if m:
                current_section = m.group(1).strip()
            if current_section == ALLOWED_CHANGELOG_SECTION:
                continue

        for token in FORBIDDEN_ZOMBIE_STRINGS:
            if token in line:
                excerpt = line.strip()
                if len(excerpt) > 120:
                    excerpt = excerpt[:117] + "..."
                hits.append(
                    ZombieHit(
                        file=rel_posix,
                        line=lineno,
                        token=token,
                        excerpt=excerpt,
                    )
                )
    return hits


def run_gate1_zombie_audit(
    repo_root: Path, self_path: Path
) -> Tuple[int, List[ZombieHit], List[str]]:
    """Gate 1: Scan active workflows, scripts, and root docs for v0.1 zombies."""
    targets, missing = collect_zombie_scan_targets(repo_root, self_path)
    all_hits: List[ZombieHit] = []
    for path in targets:
        all_hits.extend(scan_file_for_zombies(path, repo_root))
    return len(targets), all_hits, missing


def run_gate2_constitutional_subgates(repo_root: Path) -> List[SubgateResult]:
    """Gate 2: Run Star-11 DAG, TCB SLOC, and Clean Spec verification scripts."""
    results: List[SubgateResult] = []
    for rel_script in CONSTITUTIONAL_SUBGATES:
        script_path = repo_root / rel_script
        if not script_path.is_file():
            results.append(
                SubgateResult(
                    script=rel_script,
                    returncode=127,
                    passed=False,
                    stdout="",
                    stderr=f"Missing required gate script: {rel_script}",
                )
            )
            continue

        proc = subprocess.run(
            [sys.executable, str(script_path)],
            cwd=str(repo_root),
            capture_output=True,
            text=True,
            check=False,
        )
        results.append(
            SubgateResult(
                script=rel_script,
                returncode=proc.returncode,
                passed=proc.returncode == 0,
                stdout=proc.stdout.strip(),
                stderr=proc.stderr.strip(),
            )
        )
    return results


def run_gate3_assets_and_legacy(
    repo_root: Path,
) -> Tuple[List[AssetCountResult], List[LegacyPathResult]]:
    """Gate 3: Verify exact asset counts and removal of legacy v0.1 paths."""
    asset_results: List[AssetCountResult] = []
    for rel_dir, ext, expected in EXPECTED_ASSET_COUNTS:
        dir_path = repo_root / rel_dir
        if not dir_path.is_dir():
            asset_results.append(
                AssetCountResult(
                    directory=rel_dir,
                    extension=ext,
                    expected=expected,
                    actual=0,
                    passed=False,
                    exists=False,
                )
            )
            continue

        if ext is None:
            actual = sum(1 for p in dir_path.rglob("*") if p.is_file())
        else:
            actual = sum(
                1 for p in dir_path.rglob(f"*{ext}") if p.is_file()
            )
        asset_results.append(
            AssetCountResult(
                directory=rel_dir,
                extension=ext,
                expected=expected,
                actual=actual,
                passed=actual == expected,
                exists=True,
            )
        )

    legacy_results: List[LegacyPathResult] = []
    for rel_path in FORBIDDEN_LEGACY_PATHS:
        target = repo_root / rel_path
        legacy_results.append(
            LegacyPathResult(path=rel_path, absent=not target.exists())
        )

    return asset_results, legacy_results


def print_human_report(report: AuditReport, verbose: bool = False) -> None:
    """Emit concise, scannable audit output to stdout."""
    print("=== Wave 8 Unified World-Standard Preflight Gate (v0.2) ===")

    # Gate 1
    g1_tag = "PASS" if report.gate1_passed else "FAIL"
    print(
        f"[{g1_tag}] Gate 1: Legacy v0.1 Zombie Hygiene "
        f"({report.zombie_files_scanned} files scanned, "
        f"{len(report.zombie_hits)} hits, "
        f"{len(report.zombie_missing_targets)} missing targets)"
    )
    for missing in report.zombie_missing_targets:
        print(f"  [MISS] Required scan target missing: {missing}")
    for hit in report.zombie_hits:
        print(
            f"  [ZOMBIE] {hit.file}:{hit.line} matched {hit.token!r} -> {hit.excerpt}"
        )

    # Gate 2
    g2_tag = "PASS" if report.gate2_passed else "FAIL"
    g2_ok = sum(1 for g in report.subgates if g.passed)
    print(
        f"[{g2_tag}] Gate 2: Constitutional Sub-Gates "
        f"({g2_ok}/{len(report.subgates)} passed)"
    )
    for sub in report.subgates:
        s_tag = "OK  " if sub.passed else "FAIL"
        print(f"  [{s_tag}] {sub.script} (exit={sub.returncode})")
        if verbose or not sub.passed:
            if sub.stdout:
                for line in sub.stdout.splitlines():
                    print(f"         stdout: {line}")
            if sub.stderr:
                for line in sub.stderr.splitlines():
                    print(f"         stderr: {line}")

    # Gate 3
    g3_tag = "PASS" if report.gate3_passed else "FAIL"
    print(f"[{g3_tag}] Gate 3: Exact Asset Counts & Legacy Deletion")
    for asset in report.asset_counts:
        a_tag = "OK  " if asset.passed else "FAIL"
        kind = f"*{asset.extension} files" if asset.extension else "files"
        suffix = "" if asset.exists else " (directory missing)"
        print(
            f"  [{a_tag}] {asset.directory}/: {asset.actual} / {asset.expected} {kind}{suffix}"
        )
    for legacy in report.legacy_paths:
        l_tag = "OK  " if legacy.absent else "FAIL"
        status = "removed" if legacy.absent else "STILL EXISTS"
        print(f"  [{l_tag}] legacy path {legacy.path}: {status}")

    if report.overall_passed:
        print("PASS: v0.2 World-Standard Preflight Gate verified (3/3 gates clean).")
    else:
        print("FAIL: v0.2 World-Standard Preflight Gate failed. See violations above.")


def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Wave 8 Unified World-Standard Preflight Gate for Gift v0.2."
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Path to the repository root (defaults to parent of scripts/).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit full audit report as JSON.",
    )
    parser.add_argument(
        "--verbose",
        action="store_true",
        help="Print full stdout/stderr from passing constitutional sub-gates.",
    )
    return parser.parse_args(argv)


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = parse_args(argv)
    repo_root = args.repo_root.resolve()
    self_path = Path(__file__).resolve()

    scanned_count, zombie_hits, missing_targets = run_gate1_zombie_audit(
        repo_root, self_path
    )
    subgates = run_gate2_constitutional_subgates(repo_root)
    asset_counts, legacy_paths = run_gate3_assets_and_legacy(repo_root)

    report = AuditReport(
        repo_root=str(repo_root),
        zombie_files_scanned=scanned_count,
        zombie_hits=zombie_hits,
        zombie_missing_targets=missing_targets,
        subgates=subgates,
        asset_counts=asset_counts,
        legacy_paths=legacy_paths,
    )

    if args.json:
        payload = asdict(report)
        payload["gate1_passed"] = report.gate1_passed
        payload["gate2_passed"] = report.gate2_passed
        payload["gate3_passed"] = report.gate3_passed
        payload["overall_passed"] = report.overall_passed
        print(json.dumps(payload, indent=2))
    else:
        print_human_report(report, verbose=args.verbose)

    return 0 if report.overall_passed else 1


if __name__ == "__main__":
    sys.exit(main())
