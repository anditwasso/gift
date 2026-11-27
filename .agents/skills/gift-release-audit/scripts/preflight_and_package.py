#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Gift Monorepo Release Preflight Audit & Dual-Archive Packager.

Runs with PYTHONDONTWRITEBYTECODE=1:
  1. scripts/preflight.py --all (or --core-only)
  2. scripts/check_ssot.py explicit full SSOT & naming-hygiene gate audit
  3. REUSE.toml & LICENSES/ SPDX coverage audit
  4. Cargo.toml / Cargo.lock hygiene, 11-crate workspace version consistency & local path leak check
  5. GitHub Actions 40-char Commit SHA pinning audit
  6. Zero .pyc / __pycache__ residue check across the repository
  7. Optional --package <out_dir> producing deterministic <prefix>-git.zip and <prefix>-clean.zip
     with normalized cross-platform POSIX permissions (0o100644 / 0o100755)
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import zipfile
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

try:
    import tomllib  # Python 3.11+
except ImportError:
    tomllib = None  # type: ignore[assignment]

sys.dont_write_bytecode = True
os.environ["PYTHONDONTWRITEBYTECODE"] = "1"

REPRO_ZIP_TIME = (2026, 1, 1, 0, 0, 0)
EXPECTED_WORKSPACE_CRATE_COUNT = 11
EXCLUDED_DIRS_COMMON = {"target", ".gift_cache", "__pycache__", ".pytest_cache", ".mypy_cache"}
EXCLUDED_SUFFIXES = (".pyc", ".pyo")
EXCLUDED_FILES = {".DS_Store", "Thumbs.db"}

SPDX_ID_RE = re.compile(r'SPDX-License-Identifier\s*=\s*"([^"]+)"')
SPDX_CP_RE = re.compile(r'SPDX-FileCopyrightText\s*=\s*"([^"]+)"')
REUSE_PATH_RE = re.compile(r'path\s*=\s*(\[[^\]]+\]|"[^"]+")')
ACTIONS_USES_RE = re.compile(r"^\s*(?:-\s*)?uses:\s*([^\s#]+)", re.MULTILINE)
PINNED_SHA_RE = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_./-]+@[0-9a-f]{40}$")
ABS_PATH_LEAK_RE = re.compile(r'path\s*=\s*"(?:[A-Za-z]:\\|/home/|/Users/|/mnt/|/working_dir/|/root/)')
WORKSPACE_VER_RE = re.compile(r'^\s*version\s*=\s*"([^"]+)"', re.MULTILINE)
SSOT_OVERALL_RE = re.compile(r"Overall:\s*(\d+/\d+\s+checks\s+passed\.?)")


@dataclass
class CheckOutcome:
    name: str
    passed: bool
    summary: str
    details: list[str]


def _clean_python_env() -> dict[str, str]:
    env = dict(os.environ)
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    return env


def find_repo_root(explicit: str | None) -> Path:
    if explicit:
        return Path(explicit).resolve()
    here = Path(__file__).resolve()
    for parent in here.parents:
        if (parent / "Cargo.toml").exists() and (parent / "scripts" / "preflight.py").exists():
            return parent
    return Path.cwd().resolve()


def _parse_toml_file(path: Path) -> dict[str, Any] | None:
    text = path.read_text(encoding="utf-8", errors="replace")
    if tomllib is not None:
        try:
            data = tomllib.loads(text)
            return data if isinstance(data, dict) else None
        except Exception:
            return None
    return None


def _parse_workspace_meta(root_cargo: Path) -> tuple[str | None, list[str]]:
    parsed = _parse_toml_file(root_cargo)
    if parsed is not None:
        ws = parsed.get("workspace", {})
        ws_pkg = ws.get("package", {}) if isinstance(ws, dict) else {}
        version = ws_pkg.get("version") if isinstance(ws_pkg, dict) else None
        members = ws.get("members", []) if isinstance(ws, dict) else []
        return (
            str(version) if isinstance(version, str) else None,
            [str(m) for m in members] if isinstance(members, list) else [],
        )

    text = root_cargo.read_text(encoding="utf-8", errors="replace")
    m_ver = WORKSPACE_VER_RE.search(text)
    version = m_ver.group(1) if m_ver else None
    m_mem = re.search(r"\[workspace\].*?members\s*=\s*\[(.*?)\]", text, re.S)
    members = re.findall(r'"([^"]+)"', m_mem.group(1)) if m_mem else []
    return version, members


def _check_member_crate_version(crate_cargo: Path, expected_version: str) -> str | None:
    """Return error message if crate version does not inherit or match expected_version, else None."""
    parsed = _parse_toml_file(crate_cargo)
    if parsed is not None:
        pkg = parsed.get("package", {})
        if not isinstance(pkg, dict):
            return "missing [package] section"
        ver = pkg.get("version")
        if isinstance(ver, dict) and ver.get("workspace") is True:
            return None
        if isinstance(ver, str):
            if ver == expected_version:
                return None
            return f'version = "{ver}" (expected "{expected_version}" or version.workspace = true)'
        return "missing package.version"

    text = crate_cargo.read_text(encoding="utf-8", errors="replace")
    pkg_match = re.search(r"^\[package\]\s*(.*?)(?=^\[|\Z)", text, re.S | re.M)
    if not pkg_match:
        return "missing [package] section"
    pkg_block = pkg_match.group(1)
    if re.search(r"^\s*version\.workspace\s*=\s*true\b", pkg_block, re.M):
        return None
    if re.search(r"^\s*version\s*=\s*\{\s*workspace\s*=\s*true\s*\}", pkg_block, re.M):
        return None
    m_ver = WORKSPACE_VER_RE.search(pkg_block)
    if m_ver:
        if m_ver.group(1) == expected_version:
            return None
        return f'version = "{m_ver.group(1)}" (expected "{expected_version}" or version.workspace = true)'
    return "missing package.version"


def run_preflight(repo_root: Path, core_only: bool) -> CheckOutcome:
    env = _clean_python_env()
    args = [] if core_only else ["--all"]
    cmd = [sys.executable, "-B", str(repo_root / "scripts" / "preflight.py"), *args]
    proc = subprocess.run(
        cmd,
        cwd=str(repo_root),
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    passed = proc.returncode == 0
    lines = [l for l in (proc.stdout + "\n" + proc.stderr).splitlines() if l.strip()]
    summary = "scripts/preflight.py --all PASS" if (passed and not core_only) else (
        "scripts/preflight.py PASS" if passed else f"scripts/preflight.py FAIL (rc={proc.returncode})"
    )
    return CheckOutcome("preflight", passed, summary, lines[-30:] if not passed else [])


def audit_ssot_gates(repo_root: Path) -> CheckOutcome:
    """Explicitly run scripts/check_ssot.py with PYTHONDONTWRITEBYTECODE=1
    before packaging so all current and newly added SSOT/hygiene gates are
    verified directly with zero bytecode pollution."""
    ssot_script = repo_root / "scripts" / "check_ssot.py"
    if not ssot_script.is_file():
        return CheckOutcome("check_ssot", False, "Missing scripts/check_ssot.py", ["scripts/check_ssot.py not found"])

    env = _clean_python_env()
    cmd = [sys.executable, "-B", str(ssot_script)]
    proc = subprocess.run(
        cmd,
        cwd=str(repo_root),
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    passed = proc.returncode == 0
    combined = proc.stdout + "\n" + proc.stderr
    m_overall = SSOT_OVERALL_RE.search(combined)
    overall_str = m_overall.group(1) if m_overall else f"rc={proc.returncode}"
    fail_lines = [
        line.strip()
        for line in combined.splitlines()
        if line.strip().startswith(("[FAIL]", "- "))
    ]
    if not passed and not fail_lines:
        fail_lines = [l for l in combined.splitlines() if l.strip()][-25:]

    summary = (
        f"scripts/check_ssot.py PASS ({overall_str})"
        if passed
        else f"scripts/check_ssot.py FAIL ({overall_str})"
    )
    return CheckOutcome("check_ssot", passed, summary, fail_lines[:30] if not passed else [])


def audit_reuse_spdx(repo_root: Path) -> CheckOutcome:
    details: list[str] = []
    reuse_toml = repo_root / "REUSE.toml"
    licenses_dir = repo_root / "LICENSES"

    if not reuse_toml.exists():
        return CheckOutcome("reuse_spdx", False, "Missing REUSE.toml at repo root", ["REUSE.toml not found"])

    content = reuse_toml.read_text(encoding="utf-8", errors="replace")
    spdx_ids = sorted(set(SPDX_ID_RE.findall(content)))
    copyrights = SPDX_CP_RE.findall(content)
    paths = REUSE_PATH_RE.findall(content)

    if not spdx_ids:
        details.append("REUSE.toml declares zero SPDX-License-Identifier entries")
    if not copyrights:
        details.append("REUSE.toml declares zero SPDX-FileCopyrightText entries")
    has_catchall = any('"**"' in p for p in paths)
    if not has_catchall:
        details.append('REUSE.toml lacks catch-all path = "**" rule; unannotated files may miss SPDX coverage')

    if not licenses_dir.is_dir():
        details.append("LICENSES/ directory missing")
    else:
        for lic_id in spdx_ids:
            lic_file = licenses_dir / f"{lic_id}.txt"
            if not lic_file.exists():
                details.append(f"Missing license text file: LICENSES/{lic_id}.txt")

    passed = len(details) == 0
    summary = (
        f"REUSE.toml valid ({', '.join(spdx_ids)}; catch-all={'yes' if has_catchall else 'no'})"
        if passed
        else f"REUSE/SPDX issues ({len(details)})"
    )
    return CheckOutcome("reuse_spdx", passed, summary, details)


def audit_cargo_and_lockfile(repo_root: Path) -> CheckOutcome:
    details: list[str] = []
    root_cargo = repo_root / "Cargo.toml"
    cargo_lock = repo_root / "Cargo.lock"

    if not root_cargo.exists():
        details.append("Root Cargo.toml missing")
    if not cargo_lock.exists():
        details.append("Root Cargo.lock missing (required for reproducible release builds)")

    ws_version: str | None = None
    members: list[str] = []
    if root_cargo.exists():
        ws_version, members = _parse_workspace_meta(root_cargo)
        if not ws_version:
            details.append("Root Cargo.toml missing [workspace.package].version")
        if len(members) != EXPECTED_WORKSPACE_CRATE_COUNT:
            details.append(
                f"Expected {EXPECTED_WORKSPACE_CRATE_COUNT} workspace crates in Cargo.toml, found {len(members)}"
            )
        if ws_version:
            for member in members:
                crate_cargo = repo_root / member / "Cargo.toml"
                if not crate_cargo.is_file():
                    details.append(f"Missing workspace member manifest: {member}/Cargo.toml")
                    continue
                err = _check_member_crate_version(crate_cargo, ws_version)
                if err:
                    details.append(f"{member}/Cargo.toml version mismatch: {err}")

    for cargo_file in sorted(repo_root.rglob("Cargo.toml")):
        if any(part in {".git", "target"} for part in cargo_file.parts):
            continue
        text = cargo_file.read_text(encoding="utf-8", errors="replace")
        for m in ABS_PATH_LEAK_RE.finditer(text):
            rel = cargo_file.relative_to(repo_root).as_posix()
            details.append(f"Absolute local path leak in {rel}: {m.group(0)}")

    passed = len(details) == 0
    summary = (
        f"Cargo.toml & Cargo.lock clean ({len(members)}/11 crates aligned at v{ws_version}, 0 local path leaks)"
        if passed
        else f"Cargo hygiene issues ({len(details)})"
    )
    return CheckOutcome("cargo_lockfile", passed, summary, details)


def audit_actions_sha(repo_root: Path) -> CheckOutcome:
    wf_dir = repo_root / ".github" / "workflows"
    if not wf_dir.is_dir():
        return CheckOutcome("actions_sha", True, "No .github/workflows directory present", [])

    unpinned: list[str] = []
    total_uses = 0
    for wf in sorted(wf_dir.glob("*.yml")) + sorted(wf_dir.glob("*.yaml")):
        text = wf.read_text(encoding="utf-8", errors="replace")
        rel = wf.relative_to(repo_root).as_posix()
        for m in ACTIONS_USES_RE.finditer(text):
            ref = m.group(1).strip().strip('"').strip("'")
            if ref.startswith("./") or ref.startswith("docker://"):
                continue
            total_uses += 1
            if not PINNED_SHA_RE.match(ref):
                unpinned.append(f"{rel}: unpinned action '{ref}' (expected 40-char commit SHA)")

    passed = len(unpinned) == 0
    summary = (
        f"All {total_uses} GitHub Actions uses pinned to 40-char SHA"
        if passed
        else f"{len(unpinned)}/{total_uses} GitHub Actions uses not SHA-pinned"
    )
    return CheckOutcome("actions_sha", passed, summary, unpinned)


def audit_pycache_residue(repo_root: Path) -> CheckOutcome:
    residues: list[str] = []
    for root, dirs, files in os.walk(repo_root, followlinks=False):
        root_path = Path(root)
        dirs[:] = sorted(d for d in dirs if d not in {".git", "target"})
        if "__pycache__" in dirs:
            rel = (root_path / "__pycache__").relative_to(repo_root).as_posix()
            residues.append(f"dir: {rel}/")
        for fname in sorted(files):
            if fname.endswith(EXCLUDED_SUFFIXES):
                rel = (root_path / fname).relative_to(repo_root).as_posix()
                residues.append(f"file: {rel}")

    passed = len(residues) == 0
    summary = (
        "Zero .pyc / __pycache__ residue"
        if passed
        else f"Found {len(residues)} bytecode residue entries"
    )
    return CheckOutcome("zero_pycache", passed, summary, residues)


def detect_release_prefix(repo_root: Path, explicit_prefix: str | None) -> str:
    if explicit_prefix:
        return explicit_prefix
    root_cargo = repo_root / "Cargo.toml"
    version = "0.1.0"
    if root_cargo.exists():
        ws_ver, _ = _parse_workspace_meta(root_cargo)
        if ws_ver:
            version = ws_ver
    return f"gift-v{version}"


def build_zip_archive(repo_root: Path, out_zip: Path, include_git: bool) -> dict[str, Any]:
    out_zip.parent.mkdir(parents=True, exist_ok=True)
    out_zip_resolved = out_zip.resolve()
    file_count = 0

    with zipfile.ZipFile(out_zip, mode="w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for root, dirs, files in os.walk(repo_root, followlinks=False):
            root_path = Path(root)
            pruned: list[str] = []
            for d in sorted(dirs):
                if d in EXCLUDED_DIRS_COMMON:
                    continue
                if not include_git and d == ".git":
                    continue
                pruned.append(d)
            dirs[:] = pruned

            for fname in sorted(files):
                if fname in EXCLUDED_FILES or fname.endswith(EXCLUDED_SUFFIXES):
                    continue
                fpath = root_path / fname
                if fpath.is_symlink():
                    continue
                if fpath.resolve() == out_zip_resolved:
                    continue
                arcname = fpath.relative_to(repo_root).as_posix()
                zinfo = zipfile.ZipInfo(filename=arcname, date_time=REPRO_ZIP_TIME)
                zinfo.compress_type = zipfile.ZIP_DEFLATED
                zinfo.create_system = 3  # Unix permissions for cross-platform reproducible SHA-256
                st = fpath.stat()
                norm_mode = 0o100755 if (st.st_mode & 0o111) else 0o100644
                zinfo.external_attr = norm_mode << 16
                zf.writestr(zinfo, fpath.read_bytes())
                file_count += 1

    digest = hashlib.sha256(out_zip.read_bytes()).hexdigest()
    return {
        "path": str(out_zip),
        "include_git": include_git,
        "files": file_count,
        "bytes": out_zip.stat().st_size,
        "sha256": digest,
    }


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run Gift release preflight audit and optionally build -git.zip and -clean.zip."
    )
    parser.add_argument(
        "--repo-root",
        type=str,
        default=None,
        help="Explicit repository root path (auto-detected if omitted).",
    )
    parser.add_argument(
        "--core-only",
        action="store_true",
        help="Run scripts/preflight.py without --all (core hard gates only).",
    )
    parser.add_argument(
        "--package",
        type=str,
        default=None,
        help="Output directory for dual reproducible archives (<prefix>-git.zip and <prefix>-clean.zip).",
    )
    parser.add_argument(
        "--prefix",
        type=str,
        default=None,
        help="Archive filename prefix (defaults to gift-v<workspace_version>).",
    )
    parser.add_argument(
        "--force-package",
        action="store_true",
        help="Build ZIP archives even if audit checks report failures (still returns exit code 1).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit structured JSON summary to stdout.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    repo_root = find_repo_root(args.repo_root)

    outcomes: list[CheckOutcome] = [
        run_preflight(repo_root, core_only=args.core_only),
        audit_ssot_gates(repo_root),
        audit_reuse_spdx(repo_root),
        audit_cargo_and_lockfile(repo_root),
        audit_actions_sha(repo_root),
        audit_pycache_residue(repo_root),
    ]

    all_passed = all(o.passed for o in outcomes)
    packages: list[dict[str, Any]] = []

    if args.package and (all_passed or args.force_package):
        out_dir = Path(args.package).resolve()
        prefix = detect_release_prefix(repo_root, args.prefix)
        packages.append(build_zip_archive(repo_root, out_dir / f"{prefix}-git.zip", include_git=True))
        packages.append(build_zip_archive(repo_root, out_dir / f"{prefix}-clean.zip", include_git=False))

    payload: dict[str, Any] = {
        "repo_root": str(repo_root),
        "all_passed": all_passed,
        "checks": [asdict(o) for o in outcomes],
        "packages": packages,
    }

    if args.json:
        print(json.dumps(payload, indent=2, ensure_ascii=False))
    else:
        print("=== Gift Release Preflight & Packaging Audit ===")
        for idx, o in enumerate(outcomes, start=1):
            status = "PASS" if o.passed else "FAIL"
            print(f"  {idx}. [{status}] {o.name}: {o.summary}")
            for d in o.details:
                print(f"       - {d}")
        if packages:
            print("\nGenerated Reproducible Archives:")
            for pkg in packages:
                print(
                    f"  - {pkg['path']} ({pkg['files']} files, {pkg['bytes']} bytes, sha256={pkg['sha256'][:16]}...)"
                )
        elif args.package and not all_passed:
            print("\nPackaging skipped because audit failed (pass --force-package to emit draft archives anyway).")

    return 0 if all_passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
