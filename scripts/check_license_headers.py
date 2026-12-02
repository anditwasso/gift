#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify stratified MECE SPDX license headers, REUSE.toml, and package license metadata."""

from __future__ import annotations

import json
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXCLUDED_DIRS = {".git", "target", "node_modules", ".lake", "__pycache__"}
CODE_EXTS = {".rs", ".py", ".lean", ".js", ".ts", ".sh", ".gift"}
SPDX_EXTRACT_RE = re.compile(r"SPDX-License-Identifier:\s*([^\r\n]+)")

APACHE_LLVM_PREFIXES: tuple[str, ...] = (
    "std/",
    "crates/gift-runtime/",
    "contracts/",
    "examples/",
    "benchmarks/",
)
APACHE_ONLY_PREFIXES: tuple[str, ...] = ("proofs/lean4/",)

LICENSE_APACHE_LLVM = "Apache-2.0 WITH LLVM-exception"
LICENSE_APACHE = "Apache-2.0"
LICENSE_MPL = "MPL-2.0"


def expected_spdx_for(rel_posix: str) -> str:
    """Return the exact stratified MECE SPDX identifier for a repository-relative POSIX path."""
    if rel_posix.startswith(APACHE_LLVM_PREFIXES):
        return LICENSE_APACHE_LLVM
    if rel_posix.startswith(APACHE_ONLY_PREFIXES):
        return LICENSE_APACHE
    return LICENSE_MPL


def main() -> int:
    errors: list[str] = []

    # 1. Required root license & REUSE files
    for req in (
        "LICENSE",
        "NOTICE",
        "REUSE.toml",
        "LICENSES/MPL-2.0.txt",
        "LICENSES/CC-BY-4.0.txt",
        "TRADEMARK.md",
    ):
        if not (ROOT / req).is_file():
            errors.append(f"missing required licensing file: {req}")

    # Validate REUSE.toml syntax
    reuse_p = ROOT / "REUSE.toml"
    if reuse_p.is_file():
        try:
            tomllib.loads(reuse_p.read_text(encoding="utf-8"))
        except Exception as exc:
            errors.append(f"invalid TOML in REUSE.toml: {exc}")

    # 2. All Cargo.toml files declare valid stratified license or inherit workspace license
    manifest_count = 0
    for cargo in sorted(ROOT.rglob("Cargo.toml")):
        if any(p in EXCLUDED_DIRS for p in cargo.parts):
            continue
        manifest_count += 1
        rel = cargo.relative_to(ROOT).as_posix()
        txt = cargo.read_text(encoding="utf-8")
        if cargo == ROOT / "Cargo.toml":
            if 'license = "MPL-2.0"' not in txt:
                errors.append('Cargo.toml: missing workspace license = "MPL-2.0"')
        elif rel.startswith("crates/gift-runtime/"):
            if (
                'license = "Apache-2.0 WITH LLVM-exception"' not in txt
                and "license.workspace = true" not in txt
            ):
                errors.append(
                    f'{rel}: missing license = "Apache-2.0 WITH LLVM-exception" or license.workspace = true'
                )
        else:
            if "license.workspace = true" not in txt and 'license = "MPL-2.0"' not in txt:
                errors.append(
                    f'{rel}: missing license = "MPL-2.0" or license.workspace = true'
                )

    # 3. VS Code package.json & Lean lakefile.toml
    pkg_json = ROOT / "editors/vscode-gift/package.json"
    if pkg_json.is_file():
        manifest_count += 1
        data = json.loads(pkg_json.read_text(encoding="utf-8"))
        if data.get("license") != LICENSE_MPL:
            errors.append(
                f"editors/vscode-gift/package.json: expected license {LICENSE_MPL}, got {data.get('license')!r}"
            )

    lakefile = ROOT / "proofs/lean4/lakefile.toml"
    if lakefile.is_file():
        manifest_count += 1
        ldata = tomllib.loads(lakefile.read_text(encoding="utf-8"))
        if ldata.get("license") not in {LICENSE_APACHE, LICENSE_MPL}:
            errors.append(
                f"proofs/lean4/lakefile.toml: expected license {LICENSE_APACHE!r} (or {LICENSE_MPL!r}), got {ldata.get('license')!r}"
            )

    # 4. Every source code file carries the exact stratified MECE SPDX-License-Identifier header
    checked = 0
    tier_counts = {LICENSE_APACHE_LLVM: 0, LICENSE_APACHE: 0, LICENSE_MPL: 0}
    for p in sorted(ROOT.rglob("*")):
        if any(part in EXCLUDED_DIRS for part in p.parts) or not p.is_file():
            continue
        if p.suffix not in CODE_EXTS:
            continue
        checked += 1
        rel = p.relative_to(ROOT).as_posix()
        expected = expected_spdx_for(rel)
        tier_counts[expected] += 1
        top = "\n".join(p.read_text(encoding="utf-8", errors="replace").splitlines()[:10])
        match = SPDX_EXTRACT_RE.search(top)
        if not match:
            errors.append(f"{rel}: missing SPDX-License-Identifier: {expected} header")
        else:
            actual = match.group(1).strip()
            if actual != expected:
                errors.append(
                    f"{rel}: SPDX mismatch (expected {expected!r}, got {actual!r})"
                )

    if errors:
        print(
            f"FAIL: check_license_headers.py found {len(errors)} violation(s):",
            file=sys.stderr,
        )
        for err in errors[:50]:
            print(f"  - {err}", file=sys.stderr)
        if len(errors) > 50:
            print(f"  ... and {len(errors) - 50} more.", file=sys.stderr)
        return 1

    print(
        f"PASS: check_license_headers.py verified {checked} code files "
        f"(Apache-2.0 WITH LLVM-exception={tier_counts[LICENSE_APACHE_LLVM]}, "
        f"Apache-2.0={tier_counts[LICENSE_APACHE]}, MPL-2.0={tier_counts[LICENSE_MPL]}), "
        f"{manifest_count} package manifests, and REUSE.toml."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
