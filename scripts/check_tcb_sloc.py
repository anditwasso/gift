#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Wall 2 TCB Security Invariant Gate & Advisory Production SLOC Audit.

Hard security invariants enforced for all 15 Wall 2 TCB crates
(gift-tcb-core, gift-verdict-mux, gift-verifier, and 12 `tcb/gift-mk-*` micro-kernels):
  1. Zero third-party external dependencies in `[dependencies]` (only local path / `gift-*` crates).
  2. `#![forbid(unsafe_code)]` present in crate root (`src/lib.rs` or `src/main.rs`).
  3. `#![no_std]` present in all 14 TCB library crates (`gift-verifier` is the CLI binary).
  4. Exactly 12 micro-kernel crates under `tcb/gift-mk-*`.

Production SLOC (excluding `#[cfg(test)]` modules) and test SLOC are measured and
reported as non-blocking advisory audit metrics so canonical `rustfmt` readability
and thorough unit tests are never penalized by Goodhart-style line-cramping.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path
from typing import Dict, List, Optional, Tuple


ADVISORY_PROD_BUDGETS: Dict[str, int] = {
    "gift-tcb-core": 2000,
    "gift-verdict-mux": 220,
    "gift-verifier": 400,
}

ADVISORY_MK_BUDGET: int = 450
EXPECTED_MICROKERNEL_COUNT: int = 12

FALLBACK_PATHS: Dict[str, Tuple[str, ...]] = {
    "gift-tcb-core": ("crates/gift-tcb-core", "tcb/gift-tcb-core"),
    "gift-verdict-mux": ("tcb/gift-verdict-mux", "tcb/verdict-mux", "crates/gift-verdict-mux"),
    "gift-verifier": ("bin/gift-verifier", "crates/gift-verifier", "tcb/gift-verifier"),
}


def strip_cfg_test_blocks(src: str) -> Tuple[str, str]:
    """Split Rust source into (production_src, test_src) by separating `#[cfg(test)]` items."""
    lines = src.splitlines(keepends=True)
    prod_lines: List[str] = []
    test_lines: List[str] = []
    i = 0
    n = len(lines)

    while i < n:
        stripped = lines[i].strip()
        if stripped.startswith("#[cfg(test)]"):
            # Capture the attribute line plus the attached item/block
            buf = [lines[i]]
            i += 1
            brace_depth = 0
            started = False
            while i < n:
                line = lines[i]
                buf.append(line)
                # Track braces outside line comments
                code_part = line.split("//", 1)[0]
                if "{" in code_part:
                    started = True
                brace_depth += code_part.count("{") - code_part.count("}")
                i += 1
                if started and brace_depth <= 0:
                    break
                if not started and ";" in code_part:
                    break
            test_lines.extend(buf)
        else:
            prod_lines.append(lines[i])
            i += 1

    return "".join(prod_lines), "".join(test_lines)


def count_rust_sloc(src: str) -> int:
    """Count non-empty, non-comment lines in Rust source code."""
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

        if ch == "/" and nxt == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue

        if ch == "/" and nxt == "*":
            block_depth = 1
            i += 2
            continue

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
                for c in src[i:lit_end]:
                    if c == "\n":
                        sloc += 1
                        has_code_on_line = True
                i = lit_end
                continue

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


def find_external_deps(cargo_toml: Path) -> List[str]:
    """Return any non-local / third-party crate listed under `[dependencies]`."""
    external: List[str] = []
    in_deps = False
    for raw_line in cargo_toml.read_text(encoding="utf-8").splitlines():
        line = raw_line.split("#", 1)[0].strip()
        if not line:
            continue
        if line.startswith("["):
            in_deps = line == "[dependencies]"
            continue
        if in_deps and "=" in line:
            dep_name, dep_val = [part.strip() for part in line.split("=", 1)]
            if "path" not in dep_val and not dep_name.startswith("gift-"):
                external.append(dep_name)
    return external


def check_security_invariants(pkg_name: str, crate_dir: Path, require_no_std: bool) -> List[str]:
    errs: List[str] = []
    cargo_toml = crate_dir / "Cargo.toml"
    if not cargo_toml.is_file():
        return [f"{pkg_name}: Cargo.toml missing"]

    ext_deps = find_external_deps(cargo_toml)
    if ext_deps:
        errs.append(f"{pkg_name}: forbidden external dependencies in Wall 2 TCB: {ext_deps}")

    root_rs = crate_dir / "src" / ("lib.rs" if require_no_std else "main.rs")
    if not root_rs.is_file():
        root_rs = crate_dir / "src" / "lib.rs"
    if not root_rs.is_file():
        return errs + [f"{pkg_name}: crate root rs file missing"]

    root_src = root_rs.read_text(encoding="utf-8")
    if "#![forbid(unsafe_code)]" not in root_src:
        errs.append(f"{pkg_name}: missing `#![forbid(unsafe_code)]` in {root_rs.name}")
    if require_no_std and "#![no_std]" not in root_src and "#![cfg_attr(not(test), no_std)]" not in root_src:
        errs.append(f"{pkg_name}: missing `#![no_std]` in {root_rs.name}")

    return errs


def locate_crate_dirs(workspace_root: Path) -> Dict[str, Path]:
    found: Dict[str, Path] = {}
    for sub in ("crates", "tcb", "bin"):
        base = workspace_root / sub
        if not base.is_dir():
            continue
        for cargo_toml in sorted(base.rglob("Cargo.toml")):
            pkg_name = parse_package_name(cargo_toml)
            if pkg_name in ADVISORY_PROD_BUDGETS and pkg_name not in found:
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


def measure_crate_sloc(crate_dir: Path) -> Tuple[int, int, List[Tuple[Path, int, int]]]:
    src_dir = crate_dir / "src"
    if not src_dir.is_dir():
        return 0, 0, []
    prod_total = 0
    test_total = 0
    per_file: List[Tuple[Path, int, int]] = []
    for rs_file in sorted(src_dir.rglob("*.rs")):
        raw = rs_file.read_text(encoding="utf-8")
        prod_src, test_src = strip_cfg_test_blocks(raw)
        p_cnt = count_rust_sloc(prod_src)
        t_cnt = count_rust_sloc(test_src)
        prod_total += p_cnt
        test_total += t_cnt
        per_file.append((rs_file, p_cnt, t_cnt))
    return prod_total, test_total, per_file


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Wall 2 TCB security invariant hard gate + advisory production SLOC audit"
    )
    parser.add_argument(
        "--workspace-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Path to the Cargo workspace root",
    )
    parser.add_argument(
        "--verbose",
        action="store_true",
        help="Print per-file production/test SLOC breakdown",
    )
    args = parser.parse_args()
    workspace_root = args.workspace_root.resolve()

    crate_dirs = locate_crate_dirs(workspace_root)
    errors: List[str] = []
    advisories: List[str] = []
    total_prod = 0
    total_test = 0

    for pkg_name, ref_budget in ADVISORY_PROD_BUDGETS.items():
        crate_dir = crate_dirs.get(pkg_name)
        if crate_dir is None or not (crate_dir / "src").is_dir():
            errors.append(f"{pkg_name}: crate `src/` directory not found")
            continue

        require_no_std = pkg_name != "gift-verifier"
        inv_errs = check_security_invariants(pkg_name, crate_dir, require_no_std)
        errors.extend(inv_errs)

        prod, test, per_file = measure_crate_sloc(crate_dir)
        total_prod += prod
        total_test += test
        rel_dir = crate_dir.relative_to(workspace_root)
        tag = "FAIL" if inv_errs else ("OK" if prod <= ref_budget else "INFO")
        print(
            f"  [{tag:4s}] {pkg_name:<20s} prod={prod:4d} (ref<={ref_budget:<4d}) test={test:4d} SLOC  "
            f"({len(per_file)} files, {rel_dir})"
        )
        if prod > ref_budget:
            advisories.append(f"{pkg_name}: prod SLOC {prod} > advisory ref {ref_budget}")
        if args.verbose:
            for fpath, p_cnt, t_cnt in per_file:
                print(f"         - {fpath.relative_to(workspace_root)}: prod={p_cnt}, test={t_cnt}")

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

        inv_errs = check_security_invariants(pkg_name, crate_dir, require_no_std=True)
        errors.extend(inv_errs)

        prod, test, per_file = measure_crate_sloc(crate_dir)
        total_prod += prod
        total_test += test
        rel_dir = crate_dir.relative_to(workspace_root)
        tag = "FAIL" if inv_errs else ("OK" if prod <= ADVISORY_MK_BUDGET else "INFO")
        print(
            f"  [{tag:4s}] {pkg_name:<20s} prod={prod:4d} (ref<={ADVISORY_MK_BUDGET:<4d}) test={test:4d} SLOC  "
            f"({len(per_file)} files, {rel_dir})"
        )
        if prod > ADVISORY_MK_BUDGET:
            advisories.append(f"{pkg_name}: prod SLOC {prod} > advisory ref {ADVISORY_MK_BUDGET}")
        if args.verbose:
            for fpath, p_cnt, t_cnt in per_file:
                print(f"         - {fpath.relative_to(workspace_root)}: prod={p_cnt}, test={t_cnt}")

    if errors:
        print(f"FAIL: Wall 2 TCB security invariant gate failed ({len(errors)} error(s)):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"PASS: All 15 Wall 2 TCB crates satisfy hard security invariants "
        f"(0 ext deps, #![forbid(unsafe_code)], #![no_std] libs; "
        f"prod={total_prod} SLOC, test={total_test} SLOC, advisories={len(advisories)})."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
