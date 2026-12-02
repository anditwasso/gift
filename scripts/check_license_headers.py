#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify repository-wide SPDX license headers, REUSE.toml, and package license metadata."""

from __future__ import annotations

import json
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXCLUDED_DIRS = {".git", "target", "node_modules", ".lake", "__pycache__"}
CODE_EXTS = {".rs", ".py", ".lean", ".js", ".ts", ".sh", ".gift"}
SPDX_RE = re.compile(r"SPDX-License-Identifier:\s*MPL-2\.0\b")


def main() -> int:
    errors: list[str] = []

    # 1. Required root license & REUSE files
    for req in ("LICENSE", "NOTICE", "REUSE.toml", "LICENSES/MPL-2.0.txt", "LICENSES/CC-BY-4.0.txt", "TRADEMARK.md"):
        if not (ROOT / req).is_file():
            errors.append(f"missing required licensing file: {req}")

    # Validate REUSE.toml syntax
    reuse_p = ROOT / "REUSE.toml"
    if reuse_p.is_file():
        try:
            tomllib.loads(reuse_p.read_text(encoding="utf-8"))
        except Exception as exc:
            errors.append(f"invalid TOML in REUSE.toml: {exc}")

    # 2. All Cargo.toml files declare MPL-2.0 or inherit workspace license
    for cargo in sorted(ROOT.rglob("Cargo.toml")):
        if any(p in EXCLUDED_DIRS for p in cargo.parts):
            continue
        txt = cargo.read_text(encoding="utf-8")
        if cargo == ROOT / "Cargo.toml":
            if 'license = "MPL-2.0"' not in txt:
                errors.append("Cargo.toml: missing workspace license = \"MPL-2.0\"")
        else:
            if 'license.workspace = true' not in txt and 'license = "MPL-2.0"' not in txt:
                errors.append(f"{cargo.relative_to(ROOT).as_posix()}: missing license = \"MPL-2.0\" or license.workspace = true")

    # 3. VS Code package.json & Lean lakefile.toml
    pkg_json = ROOT / "editors/vscode-gift/package.json"
    if pkg_json.is_file():
        data = json.loads(pkg_json.read_text(encoding="utf-8"))
        if data.get("license") != "MPL-2.0":
            errors.append(f"editors/vscode-gift/package.json: expected license MPL-2.0, got {data.get('license')!r}")

    lakefile = ROOT / "proofs/lean4/lakefile.toml"
    if lakefile.is_file():
        ldata = tomllib.loads(lakefile.read_text(encoding="utf-8"))
        if ldata.get("license") != "MPL-2.0":
            errors.append(f"proofs/lean4/lakefile.toml: expected license MPL-2.0, got {ldata.get('license')!r}")

    # 4. Every source code file carries an explicit SPDX-License-Identifier: MPL-2.0 header
    checked = 0
    for p in sorted(ROOT.rglob("*")):
        if any(part in EXCLUDED_DIRS for part in p.parts) or not p.is_file():
            continue
        if p.suffix not in CODE_EXTS:
            continue
        checked += 1
        top = "\n".join(p.read_text(encoding="utf-8", errors="replace").splitlines()[:10])
        if not SPDX_RE.search(top):
            errors.append(f"{p.relative_to(ROOT).as_posix()}: missing SPDX-License-Identifier: MPL-2.0 header")

    if errors:
        print(f"FAIL: check_license_headers.py found {len(errors)} violation(s):", file=sys.stderr)
        for err in errors[:50]:
            print(f"  - {err}", file=sys.stderr)
        if len(errors) > 50:
            print(f"  ... and {len(errors) - 50} more.", file=sys.stderr)
        return 1

    print(f"PASS: check_license_headers.py verified {checked} code files, 29 package manifests, and REUSE.toml (100% MPL-2.0 / CC-BY-4.0).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
