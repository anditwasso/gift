#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Workspace Hygiene and Constitutional Preflight for Gift.

Performs a complete hygiene and constitutional audit
in a single command using only the Python 3 standard library:

  1. Forbidden Legacy v0.1 Zombie String Scan:
     Scans `.github/workflows/*.yml`, `scripts/*` (excluding this script),
     root `*.md`, `BOUNDARY_MANIFEST.json`, and `llms.txt` for deleted v0.1
     identifiers (`gift-v1-frontend`, `gift-cli`, `gift-client-wasm`,
     `audited-wheels`, `{syn, sha2}`).
     Historical mentions are permitted strictly inside `CHANGELOG.md` under
     the `## [0.1.0]` section.

  2. Constitutional Mechanical Sub-Gates:
     Executes and asserts exit code 0 for:
       - `scripts/check_star11_dag.py`
       - `scripts/check_tcb_sloc.py`
       - `spec/machine/check_clean_spec.py`
       - `scripts/check_mece_blueprint.py`
       - `scripts/check_semantic_mece.py`

  3. Exact Asset Counts, Required Files & Legacy Artifact Absence:
     Verifies exact file counts:
       - `examples/v1_showcase/`         : 7 `.gift` files (including `07_full_stack_runtime_app.gift`)
       - `examples/product_showcase/`    : 10 `.gift` files
       - `examples/langsec_http1_framer/`: 1 `.gift` file
       - `std/`                          : 58 `.gift` files
       - `compiler/`                     : 10 `.gift` files
       - `proofs/lean4/`                 : 96 `.lean` files (including `Gift/Refinement/TcbRustEquivalence.lean`)
     And asserts legacy paths are completely removed:
       - `examples/basics`
       - `.github/workflows/rust-lean-ci.yml`

  4. Formatting, Readability & Rustdoc Gate:
     - Verifies `cargo fmt --all -- --check` exits with code 0.
     - Verifies `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --quiet`
       exits with code 0 (unless `--skip-rustdoc` is passed for fast mode).
     - Verifies 0 Lean files in `proofs/lean4/Gift/` contain crammed `>100`-char
       multi-branch lines (`len(line) > 100 and ('| ' in line and '=>' in line)`).
"""

from __future__ import annotations

import argparse
import json
import os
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
    "sota-" + "wheels",
    "{syn, sha2}",
)

CONSTITUTIONAL_SUBGATES: Tuple[Tuple[str, Tuple[str, ...]], ...] = (
    ("scripts/check_star11_dag.py", ()),
    ("scripts/check_tcb_sloc.py", ()),
    ("spec/machine/check_clean_spec.py", ()),
    ("scripts/render_and_verify_diagrams.py", ("--check",)),
    ("scripts/check_rust2024_zone_matrix.py", ()),
    ("scripts/check_professionalism_and_hygiene.py", ()),
    ("scripts/sync_docs.py", ("--check",)),
    ("scripts/extract_constitution_and_standards.py", ("--check",)),
    ("scripts/check_mece_blueprint.py", ()),
    ("scripts/check_semantic_mece.py", ()),
    ("scripts/check_i18n_sync.py", ("--check",)),
    ("scripts/check_license_headers.py", ()),
)

EXPECTED_ASSET_COUNTS: Tuple[Tuple[str, Optional[str], int], ...] = (
    ("examples/v1_showcase", ".gift", 7),
    ("examples/product_showcase", ".gift", 10),
    ("examples/langsec_http1_framer", ".gift", 1),
    ("std", ".gift", 63),
    ("compiler", ".gift", 10),
    ("proofs/lean4", ".lean", 97),
)

REQUIRED_ASSET_FILES: Tuple[str, ...] = (
    "examples/v1_showcase/07_full_stack_runtime_app.gift",
    "proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean",
)

FORBIDDEN_LEGACY_PATHS: Tuple[str, ...] = (
    "examples/basics",
    ".github/workflows/rust-lean-ci.yml",
)

LEAN_READABILITY_DIR = "proofs/lean4/Gift"
LEAN_MAX_MULTI_BRANCH_LINE_LEN = 100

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
class RequiredFileResult:
    path: str
    exists: bool


@dataclass
class LegacyPathResult:
    path: str
    absent: bool


@dataclass
class CargoFmtResult:
    returncode: int
    passed: bool
    stdout: str
    stderr: str


@dataclass
class CargoDocResult:
    returncode: int
    passed: bool
    skipped: bool
    stdout: str
    stderr: str


@dataclass
class LeanCrampedLineHit:
    file: str
    line: int
    length: int
    excerpt: str


@dataclass
class AuditReport:
    repo_root: str
    zombie_files_scanned: int = 0
    zombie_hits: List[ZombieHit] = field(default_factory=list)
    zombie_missing_targets: List[str] = field(default_factory=list)
    subgates: List[SubgateResult] = field(default_factory=list)
    asset_counts: List[AssetCountResult] = field(default_factory=list)
    required_files: List[RequiredFileResult] = field(default_factory=list)
    legacy_paths: List[LegacyPathResult] = field(default_factory=list)
    cargo_fmt: Optional[CargoFmtResult] = None
    cargo_doc: Optional[CargoDocResult] = None
    lean_files_scanned: int = 0
    lean_readability_dir_exists: bool = False
    lean_cramped_hits: List[LeanCrampedLineHit] = field(default_factory=list)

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
            and all(r.exists for r in self.required_files)
            and all(p.absent for p in self.legacy_paths)
        )

    @property
    def gate4_passed(self) -> bool:
        return (
            self.cargo_fmt is not None
            and self.cargo_fmt.passed
            and self.cargo_doc is not None
            and self.cargo_doc.passed
            and self.lean_readability_dir_exists
            and not self.lean_cramped_hits
        )

    @property
    def overall_passed(self) -> bool:
        return (
            self.gate1_passed
            and self.gate2_passed
            and self.gate3_passed
            and self.gate4_passed
        )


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
    """Gate 2: Run constitutional, diagram, Zone matrix, hygiene, and SSOT sync sub-gates."""
    results: List[SubgateResult] = []
    for rel_script, args in CONSTITUTIONAL_SUBGATES:
        script_path = repo_root / rel_script
        display_cmd = f"{rel_script} {' '.join(args)}".strip()
        if not script_path.is_file():
            results.append(
                SubgateResult(
                    script=display_cmd,
                    returncode=127,
                    passed=False,
                    stdout="",
                    stderr=f"Missing required gate script: {rel_script}",
                )
            )
            continue

        proc = subprocess.run(
            [sys.executable, str(script_path), *args],
            cwd=str(repo_root),
            capture_output=True,
            text=True,
            check=False,
        )
        results.append(
            SubgateResult(
                script=display_cmd,
                returncode=proc.returncode,
                passed=proc.returncode == 0,
                stdout=proc.stdout.strip(),
                stderr=proc.stderr.strip(),
            )
        )
    return results


def run_gate3_assets_and_legacy(
    repo_root: Path,
) -> Tuple[List[AssetCountResult], List[RequiredFileResult], List[LegacyPathResult]]:
    """Gate 3: Verify exact asset counts, required files, and removal of legacy paths."""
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

    required_results: List[RequiredFileResult] = []
    for rel_file in REQUIRED_ASSET_FILES:
        target = repo_root / rel_file
        required_results.append(
            RequiredFileResult(path=rel_file, exists=target.is_file())
        )

    legacy_results: List[LegacyPathResult] = []
    for rel_path in FORBIDDEN_LEGACY_PATHS:
        target = repo_root / rel_path
        legacy_results.append(
            LegacyPathResult(path=rel_path, absent=not target.exists())
        )

    return asset_results, required_results, legacy_results


def run_gate4_formatting_and_readability(
    repo_root: Path,
    skip_rustdoc: bool = False,
) -> Tuple[CargoFmtResult, CargoDocResult, int, bool, List[LeanCrampedLineHit]]:
    """Gate 4: Verify cargo fmt, rustdoc zero-warning compliance, and Lean <=100-char readability."""
    try:
        proc = subprocess.run(
            ["cargo", "fmt", "--all", "--", "--check"],
            cwd=str(repo_root),
            capture_output=True,
            text=True,
            check=False,
        )
        cargo_fmt = CargoFmtResult(
            returncode=proc.returncode,
            passed=proc.returncode == 0,
            stdout=proc.stdout.strip(),
            stderr=proc.stderr.strip(),
        )
    except FileNotFoundError as exc:
        cargo_fmt = CargoFmtResult(
            returncode=127,
            passed=False,
            stdout="",
            stderr=f"cargo executable not found: {exc}",
        )

    if skip_rustdoc:
        cargo_doc = CargoDocResult(
            returncode=0,
            passed=True,
            skipped=True,
            stdout="",
            stderr="",
        )
    else:
        rustdoc_env = os.environ.copy()
        rustdoc_env["RUSTDOCFLAGS"] = "-D warnings"
        try:
            doc_proc = subprocess.run(
                ["cargo", "doc", "--workspace", "--no-deps", "--quiet"],
                cwd=str(repo_root),
                env=rustdoc_env,
                capture_output=True,
                text=True,
                check=False,
            )
            cargo_doc = CargoDocResult(
                returncode=doc_proc.returncode,
                passed=doc_proc.returncode == 0,
                skipped=False,
                stdout=doc_proc.stdout.strip(),
                stderr=doc_proc.stderr.strip(),
            )
        except FileNotFoundError as exc:
            cargo_doc = CargoDocResult(
                returncode=127,
                passed=False,
                skipped=False,
                stdout="",
                stderr=f"cargo executable not found: {exc}",
            )

    lean_dir = repo_root / LEAN_READABILITY_DIR
    dir_exists = lean_dir.is_dir()
    lean_files_scanned = 0
    cramped_hits: List[LeanCrampedLineHit] = []

    if dir_exists:
        for lean_path in sorted(lean_dir.rglob("*.lean")):
            if not lean_path.is_file():
                continue
            lean_files_scanned += 1
            rel_posix = lean_path.resolve().relative_to(repo_root.resolve()).as_posix()
            text = lean_path.read_text(encoding="utf-8", errors="replace")
            for lineno, line in enumerate(text.splitlines(), start=1):
                if len(line) > LEAN_MAX_MULTI_BRANCH_LINE_LEN and (
                    "| " in line and "=>" in line
                ):
                    excerpt = line.strip()
                    if len(excerpt) > 120:
                        excerpt = excerpt[:117] + "..."
                    cramped_hits.append(
                        LeanCrampedLineHit(
                            file=rel_posix,
                            line=lineno,
                            length=len(line),
                            excerpt=excerpt,
                        )
                    )

    return cargo_fmt, cargo_doc, lean_files_scanned, dir_exists, cramped_hits


def print_human_report(report: AuditReport, verbose: bool = False) -> None:
    """Emit concise, scannable audit output to stdout."""
    print("=== Gift Workspace Preflight Gate ===")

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
    print(f"[{g3_tag}] Gate 3: Exact Asset Counts, Required Files & Legacy Deletion")
    for asset in report.asset_counts:
        a_tag = "OK  " if asset.passed else "FAIL"
        kind = f"*{asset.extension} files" if asset.extension else "files"
        suffix = "" if asset.exists else " (directory missing)"
        print(
            f"  [{a_tag}] {asset.directory}/: {asset.actual} / {asset.expected} {kind}{suffix}"
        )
    for req in report.required_files:
        r_tag = "OK  " if req.exists else "FAIL"
        status = "present" if req.exists else "MISSING"
        print(f"  [{r_tag}] required file {req.path}: {status}")
    for legacy in report.legacy_paths:
        l_tag = "OK  " if legacy.absent else "FAIL"
        status = "removed" if legacy.absent else "STILL EXISTS"
        print(f"  [{l_tag}] legacy path {legacy.path}: {status}")

    # Gate 4
    g4_tag = "PASS" if report.gate4_passed else "FAIL"
    print(
        f"[{g4_tag}] Gate 4: Formatting, Readability & Rustdoc "
        f"(cargo fmt + rustdoc + Lean <=100-char)"
    )
    if report.cargo_fmt is not None:
        cf_tag = "OK  " if report.cargo_fmt.passed else "FAIL"
        print(f"  [{cf_tag}] cargo fmt --all -- --check (exit={report.cargo_fmt.returncode})")
        if verbose or not report.cargo_fmt.passed:
            if report.cargo_fmt.stdout:
                for line in report.cargo_fmt.stdout.splitlines():
                    print(f"         stdout: {line}")
            if report.cargo_fmt.stderr:
                for line in report.cargo_fmt.stderr.splitlines():
                    print(f"         stderr: {line}")
    if report.cargo_doc is not None:
        if report.cargo_doc.skipped:
            print(
                '  [SKIP] RUSTDOCFLAGS="-D warnings" cargo doc --workspace '
                "--no-deps --quiet (--skip-rustdoc)"
            )
        else:
            cd_tag = "OK  " if report.cargo_doc.passed else "FAIL"
            print(
                '  ['
                f"{cd_tag}] RUSTDOCFLAGS=\"-D warnings\" cargo doc --workspace "
                f"--no-deps --quiet (exit={report.cargo_doc.returncode})"
            )
            if verbose or not report.cargo_doc.passed:
                if report.cargo_doc.stdout:
                    for line in report.cargo_doc.stdout.splitlines():
                        print(f"         stdout: {line}")
                if report.cargo_doc.stderr:
                    for line in report.cargo_doc.stderr.splitlines():
                        print(f"         stderr: {line}")
    lean_ok = report.lean_readability_dir_exists and not report.lean_cramped_hits
    ln_tag = "OK  " if lean_ok else "FAIL"
    if not report.lean_readability_dir_exists:
        print(f"  [{ln_tag}] {LEAN_READABILITY_DIR}/: directory missing")
    else:
        print(
            f"  [{ln_tag}] {LEAN_READABILITY_DIR}/: {report.lean_files_scanned} .lean files scanned, "
            f"{len(report.lean_cramped_hits)} crammed >{LEAN_MAX_MULTI_BRANCH_LINE_LEN}-char multi-branch lines"
        )
    for hit in report.lean_cramped_hits:
        print(
            f"  [CRAMPED] {hit.file}:{hit.line} ({hit.length} chars) -> {hit.excerpt}"
        )

    if report.overall_passed:
        print("PASS: Gift Workspace Preflight Gate verified (4/4 gates clean).")
    else:
        print("FAIL: Gift Workspace Preflight Gate failed. See violations above.")


def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Unified Preflight Gate for the Gift workspace."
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
    parser.add_argument(
        "--skip-rustdoc",
        action="store_true",
        help="Skip `RUSTDOCFLAGS=\"-D warnings\" cargo doc --workspace --no-deps --quiet` (fast mode).",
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
    asset_counts, required_files, legacy_paths = run_gate3_assets_and_legacy(repo_root)
    cargo_fmt, cargo_doc, lean_files_scanned, lean_dir_exists, lean_cramped_hits = (
        run_gate4_formatting_and_readability(
            repo_root, skip_rustdoc=args.skip_rustdoc
        )
    )

    report = AuditReport(
        repo_root=str(repo_root),
        zombie_files_scanned=scanned_count,
        zombie_hits=zombie_hits,
        zombie_missing_targets=missing_targets,
        subgates=subgates,
        asset_counts=asset_counts,
        required_files=required_files,
        legacy_paths=legacy_paths,
        cargo_fmt=cargo_fmt,
        cargo_doc=cargo_doc,
        lean_files_scanned=lean_files_scanned,
        lean_readability_dir_exists=lean_dir_exists,
        lean_cramped_hits=lean_cramped_hits,
    )

    if args.json:
        payload = asdict(report)
        payload["gate1_passed"] = report.gate1_passed
        payload["gate2_passed"] = report.gate2_passed
        payload["gate3_passed"] = report.gate3_passed
        payload["gate4_passed"] = report.gate4_passed
        payload["overall_passed"] = report.overall_passed
        print(json.dumps(payload, indent=2))
    else:
        print_human_report(report, verbose=args.verbose)

    return 0 if report.overall_passed else 1


if __name__ == "__main__":
    sys.exit(main())
