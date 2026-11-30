#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Wave 0 / Wave 7 Mechanical Gate: TCB SLOC Hard Budget Audit.

Counts non-empty, non-comment Rust source lines (SLOC) under `src/**/*.rs`
and enforces the constitutional Wave 0 / Gift Core v1.0 ceilings:
  - gift-tcb-core    <= 2000 SLOC
  - gift-verdict-mux <= 220  SLOC
  - gift-verifier    <= 400  SLOC
  - all 12 `tcb/gift-mk-*` micro-kernels <= 450 SLOC each
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path
from typing import Dict, List, Optional, Tuple


SLOC_BUDGETS: Dict[str, int] = {
    "gift-tcb-core": 2000,
    "gift-verdict-mux": 220,
    "gift-verifier": 400,
}

MICROKERNEL_SLOC_BUDGET: int = 450
EXPECTED_MICROKERNEL_COUNT: int = 12

FALLBACK_PATHS: Dict[str, Tuple[str, ...]] = {
    "gift-tcb-core": ("crates/gift-tcb-core", "tcb/gift-tcb-core"),
    "gift-verdict-mux": ("tcb/gift-verdict-mux", "tcb/verdict-mux", "crates/gift-verdict-mux"),
    "gift-verifier": ("bin/gift-verifier", "crates/gift-verifier", "tcb/gift-verifier"),
}


def count_rust_sloc(src: str) -> int:
    """Count non-empty, non-comment lines in Rust source code.

    Handles `//` line comments, nested `/* ... */` block comments,
    normal/byte/C string literals, raw string literals (`r#"..."#`), and
    character literals so comment tokens inside strings are not miscounted.
    """
    sloc = 0
    has_code_on_line = False
    i = 0
    n = len(src)
    block_depth = 0

    while i < n:
        ch = src[i]
        nxt = src[i + 1] if i + 1 < n else ""

        if block_depth > 0:
            if ch == "/" and nxt == "*":
                block_depth += 1
                i += 2
            elif ch == "*" and nxt == "/":
                block_depth -= 1
                i += 2
            elif ch == "\n":
                if has_code_on_line:
                    sloc += 1
                    has_code_on_line = False
                i += 1
            else:
                i += 1
            continue

        if ch == "\n":
            if has_code_on_line:
                sloc += 1
                has_code_on_line = False
            i += 1
            continue

        if ch in (" ", "\t", "\r"):
            i += 1
            continue

        # Line comment
        if ch == "/" and nxt == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue

        # Block comment start
        if ch == "/" and nxt == "*":
            block_depth = 1
            i += 2
            continue

        # Raw string literal: r"...", r#"..."#, br#"..."#, cr#"..."#
        raw_prefix = 0
        if ch == "r":
            raw_prefix = 1
        elif ch in ("b", "c") and nxt == "r":
            raw_prefix = 2

        if raw_prefix > 0:
            j = i + raw_prefix
            hashes = 0
            while j < n and src[j] == "#":
                hashes += 1
                j += 1
            if j < n and src[j] == '"':
                has_code_on_line = True
                j += 1
                end_seq = '"' + ("#" * hashes)
                end_idx = src.find(end_seq, j)
                lit_end = n if end_idx == -1 else end_idx + len(end_seq)
                # Count each line spanned by a multi-line raw string as code
                for c in src[i:lit_end]:
                    if c == "\n":
                        sloc += 1
                        has_code_on_line = True
                i = lit_end
                continue

        # Normal/byte/C string literal
        if ch == '"' or (ch in ("b", "c") and nxt == '"'):
            has_code_on_line = True
            i += 1 if ch == '"' else 2
            while i < n:
                if src[i] == "\\" and i + 1 < n:
                    if src[i + 1] == "\n":
                        sloc += 1
                        has_code_on_line = True
                    i += 2
                elif src[i] == '"':
                    i += 1
                    break
                else:
                    if src[i] == "\n":
                        sloc += 1
                        has_code_on_line = True
                    i += 1
            continue

        # Any other non-whitespace token counts as code on this line
        has_code_on_line = True
        i += 1

    if has_code_on_line:
        sloc += 1

    return sloc


def parse_package_name(cargo_toml: Path) -> Optional[str]:
    in_package = False
    name_re = re.compile(r'^\s*name\s*=\s*"([^"]+)"')
    for raw_line in cargo_toml.read_text(encoding="utf-8").splitlines():
        line = raw_line.split("#", 1)[0].strip()
        if not line:
            continue
        if line.startswith("["):
            in_package = line == "[package]"
            continue
        if in_package:
            m = name_re.match(line)
            if m:
                return m.group(1)
    return None


def locate_crate_dirs(workspace_root: Path) -> Dict[str, Path]:
    found: Dict[str, Path] = {}
    search_roots = ("crates", "tcb", "bin")
    for sub in search_roots:
        base = workspace_root / sub
        if not base.is_dir():
            continue
        for cargo_toml in sorted(base.rglob("Cargo.toml")):
            pkg_name = parse_package_name(cargo_toml)
            if pkg_name in SLOC_BUDGETS and pkg_name not in found:
                found[pkg_name] = cargo_toml.parent

    for pkg_name, candidates in FALLBACK_PATHS.items():
        if pkg_name in found:
            continue
        for rel in candidates:
            cand = workspace_root / rel
            if (cand / "src").is_dir():
                found[pkg_name] = cand
                break
    return found


def locate_microkernel_dirs(workspace_root: Path) -> Dict[str, Path]:
    found: Dict[str, Path] = {}
    tcb_dir = workspace_root / "tcb"
    if not tcb_dir.is_dir():
        return found
    for entry in sorted(tcb_dir.iterdir()):
        if not entry.is_dir() or not entry.name.startswith("gift-mk-"):
            continue
        cargo_toml = entry / "Cargo.toml"
        pkg_name = parse_package_name(cargo_toml) if cargo_toml.is_file() else entry.name
        found[pkg_name or entry.name] = entry
    return found


def measure_crate_sloc(crate_dir: Path) -> Tuple[int, List[Tuple[Path, int]]]:
    src_dir = crate_dir / "src"
    if not src_dir.is_dir():
        return 0, []
    total = 0
    per_file: List[Tuple[Path, int]] = []
    for rs_file in sorted(src_dir.rglob("*.rs")):
        lines = count_rust_sloc(rs_file.read_text(encoding="utf-8"))
        total += lines
        per_file.append((rs_file, lines))
    return total, per_file


def main() -> int:
    parser = argparse.ArgumentParser(description="TCB SLOC hard budget check")
    parser.add_argument(
        "--workspace-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Path to the Cargo workspace root",
    )
    parser.add_argument(
        "--verbose",
        action="store_true",
        help="Print per-file SLOC breakdown",
    )
    args = parser.parse_args()
    workspace_root = args.workspace_root.resolve()

    crate_dirs = locate_crate_dirs(workspace_root)
    errors: List[str] = []

    for pkg_name, budget in SLOC_BUDGETS.items():
        crate_dir = crate_dirs.get(pkg_name)
        if crate_dir is None or not (crate_dir / "src").is_dir():
            errors.append(f"{pkg_name}: crate `src/` directory not found")
            continue

        total, per_file = measure_crate_sloc(crate_dir)
        rel_dir = crate_dir.relative_to(workspace_root)
        status = "OK" if total <= budget else "OVER"
        print(f"  [{status:4s}] {pkg_name:<20s} {total:5d} / {budget:<4d} SLOC  ({len(per_file)} files, {rel_dir})")
        if args.verbose:
            for fpath, cnt in per_file:
                print(f"         - {fpath.relative_to(workspace_root)}: {cnt}")
        if total > budget:
            errors.append(
                f"{pkg_name}: SLOC {total} exceeds hard budget <= {budget} (+{total - budget})"
            )

    mk_dirs = locate_microkernel_dirs(workspace_root)
    if len(mk_dirs) != EXPECTED_MICROKERNEL_COUNT:
        errors.append(
            f"tcb/gift-mk-*: expected {EXPECTED_MICROKERNEL_COUNT} micro-kernel crates, "
            f"found {len(mk_dirs)}"
        )

    for pkg_name in sorted(mk_dirs.keys()):
        crate_dir = mk_dirs[pkg_name]
        if not (crate_dir / "src").is_dir():
            errors.append(f"{pkg_name}: micro-kernel `src/` directory not found")
            continue

        total, per_file = measure_crate_sloc(crate_dir)
        rel_dir = crate_dir.relative_to(workspace_root)
        status = "OK" if total <= MICROKERNEL_SLOC_BUDGET else "OVER"
        print(
            f"  [{status:4s}] {pkg_name:<20s} {total:5d} / {MICROKERNEL_SLOC_BUDGET:<4d} SLOC  "
            f"({len(per_file)} files, {rel_dir})"
        )
        if args.verbose:
            for fpath, cnt in per_file:
                print(f"         - {fpath.relative_to(workspace_root)}: {cnt}")
        if total > MICROKERNEL_SLOC_BUDGET:
            errors.append(
                f"{pkg_name}: SLOC {total} exceeds per-microkernel ceiling <= "
                f"{MICROKERNEL_SLOC_BUDGET} (+{total - MICROKERNEL_SLOC_BUDGET})"
            )

    if errors:
        print(f"FAIL: TCB SLOC gate failed ({len(errors)} error(s)):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"PASS: All TCB SLOC hard budgets satisfied "
        f"(3 constitutional TCB crates + {len(mk_dirs)} micro-kernels <= {MICROKERNEL_SLOC_BUDGET} SLOC)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
