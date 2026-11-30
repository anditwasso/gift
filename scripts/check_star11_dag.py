#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Wave 0 / Wave 7 Mechanical Gate: Star-11 Acyclic DAG, TCB Isolation, and Attribute Audit.

Invokes `cargo metadata --format-version 1 --no-deps` to verify:
  1. Star-11 workspace dependency graph is strictly acyclic.
  2. `gift-tcb-core`, all `tcb/*` micro-kernels/mux, and `gift-verifier` have
     literally 0 external dependencies; furthermore, `tcb/gift-mk-*` micro-kernels
     may ONLY depend on `gift-tcb-core` (forbidding lateral micro-kernel-to-micro-kernel
     and non-TCB workspace dependencies).
  3. `gift-tcb-core` has out-degree 0 (0 workspace and 0 external dependencies).
  4. `gift-mem`, `gift-effect`, and `gift-verify` have 0 lateral dependencies
     (neither direct nor transitive).
  5. ALL non-TCB workspace crates (not just `giftc` and `gift-ops`) have 0
     dependency paths reaching `tcb_island` (`gift-tcb-core` or any `tcb/*` crate).
  6. `#![forbid(unsafe_code)]` on `gift-tcb-core`, `tcb/*`, and `gift-verifier`;
     `#![no_std]` on `gift-tcb-core` and `tcb/*`; and 0 `unsafe` tokens in their
     `src/**/*.rs`.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from collections import deque
from pathlib import Path
from typing import Dict, List, Optional, Set, Tuple


LAYER2_LATERAL_CRATES = ("gift-mem", "gift-effect", "gift-verify")
FORBIDDEN_TCB_REACHERS = ("giftc", "gift-ops")


def strip_rust_comments_and_strings(src: str, keep_strings: bool = True) -> str:
    """Strip Rust line comments (`//`) and nested block comments (`/* ... */`).

    When `keep_strings` is False, string and char literal contents are also
    replaced with spaces so keyword scans (e.g., `unsafe`) ignore string text.
    """
    out: List[str] = []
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
                out.append("\n")
                i += 1
            else:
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
        raw_prefix_len = 0
        if ch == "r":
            raw_prefix_len = 1
        elif ch in ("b", "c") and nxt == "r":
            raw_prefix_len = 2

        if raw_prefix_len > 0:
            j = i + raw_prefix_len
            hashes = 0
            while j < n and src[j] == "#":
                hashes += 1
                j += 1
            if j < n and src[j] == '"':
                start = i
                j += 1
                end_seq = '"' + ("#" * hashes)
                end_idx = src.find(end_seq, j)
                if end_idx == -1:
                    raw_lit = src[start:]
                    i = n
                else:
                    raw_lit = src[start : end_idx + len(end_seq)]
                    i = end_idx + len(end_seq)
                if keep_strings:
                    out.append(raw_lit)
                else:
                    out.append(" " + ("\n" * raw_lit.count("\n")) + " ")
                continue

        # Normal or byte/C string literal
        if ch == '"' or (ch in ("b", "c") and nxt == '"'):
            start = i
            i += 1 if ch == '"' else 2
            while i < n:
                if src[i] == "\\" and i + 1 < n:
                    i += 2
                elif src[i] == '"':
                    i += 1
                    break
                else:
                    i += 1
            lit = src[start:i]
            if keep_strings:
                out.append(lit)
            else:
                out.append(" " + ("\n" * lit.count("\n")) + " ")
            continue

        # Char literal (avoid lifetimes like 'a)
        if ch == "'":
            if i + 2 < n and src[i + 1] == "\\":
                j = i + 2
                while j < n and src[j] != "'" and src[j] != "\n":
                    j += 1
                if j < n and src[j] == "'":
                    lit = src[i : j + 1]
                    i = j + 1
                    out.append(lit if keep_strings else " ")
                    continue
            elif i + 2 < n and src[i + 2] == "'" and src[i + 1] != "\n":
                lit = src[i : i + 3]
                i += 3
                out.append(lit if keep_strings else " ")
                continue

        out.append(ch)
        i += 1

    return "".join(out)


def run_cargo_metadata(workspace_root: Path) -> dict:
    cmd = ["cargo", "metadata", "--format-version", "1", "--no-deps"]
    proc = subprocess.run(
        cmd,
        cwd=str(workspace_root),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"`{' '.join(cmd)}` failed (exit {proc.returncode}):\n{proc.stderr.strip()}"
        )
    return json.loads(proc.stdout)


def find_cycle(adj: Dict[str, Set[str]]) -> Optional[List[str]]:
    """Return a directed cycle path if one exists, else None."""
    state: Dict[str, int] = {}  # 0=unvisited, 1=visiting, 2=done
    parent: Dict[str, Optional[str]] = {}

    for start in sorted(adj.keys()):
        if state.get(start, 0) != 0:
            continue
        stack: List[Tuple[str, List[str], int]] = [(start, sorted(adj.get(start, ())), 0)]
        state[start] = 1
        parent[start] = None
        while stack:
            node, neighbors, idx = stack[-1]
            if idx < len(neighbors):
                stack[-1] = (node, neighbors, idx + 1)
                nxt = neighbors[idx]
                st = state.get(nxt, 0)
                if st == 1:
                    cycle = [nxt, node]
                    cur = parent.get(node)
                    while cur is not None and cur != nxt:
                        cycle.append(cur)
                        cur = parent.get(cur)
                    cycle.append(nxt)
                    cycle.reverse()
                    return cycle
                if st == 0:
                    state[nxt] = 1
                    parent[nxt] = node
                    stack.append((nxt, sorted(adj.get(nxt, ())), 0))
            else:
                state[node] = 2
                stack.pop()
    return None


def shortest_path(adj: Dict[str, Set[str]], src: str, dst: str) -> Optional[List[str]]:
    """Return shortest directed path from src to dst (length >= 1), or None."""
    if src not in adj:
        return None
    q: deque[List[str]] = deque()
    visited: Set[str] = set()
    for nxt in sorted(adj.get(src, ())):
        if nxt == dst:
            return [src, nxt]
        if nxt not in visited:
            visited.add(nxt)
            q.append([src, nxt])
    while q:
        path = q.popleft()
        cur = path[-1]
        for nxt in sorted(adj.get(cur, ())):
            if nxt == dst:
                return path + [nxt]
            if nxt not in visited:
                visited.add(nxt)
                q.append(path + [nxt])
    return None


def is_under_dir(path: Path, directory: Path) -> bool:
    try:
        path.resolve().relative_to(directory.resolve())
        return True
    except ValueError:
        return False


def get_crate_root_files(pkg: dict) -> List[Path]:
    roots: List[Path] = []
    for target in pkg.get("targets", []):
        kinds = set(target.get("kind", []))
        if kinds & {"lib", "rlib", "staticlib", "cdylib", "dylib", "proc-macro", "bin"}:
            p = Path(target["src_path"])
            if p not in roots:
                roots.append(p)
    return roots


def check_attributes_and_unsafe(
    pkg: dict,
    require_no_std: bool,
    errors: List[str],
) -> None:
    name = pkg["name"]
    manifest_dir = Path(pkg["manifest_path"]).parent
    roots = get_crate_root_files(pkg)
    if not roots:
        errors.append(f"[Check 6] {name}: no lib/bin target found in cargo metadata")
        return

    forbid_re = re.compile(r"#!\s*\[\s*forbid\s*\(\s*unsafe_code\s*\)\s*\]")
    no_std_re = re.compile(
        r"#!\s*\[\s*(?:no_std|cfg_attr\s*\([^]]*,\s*no_std\s*\))\s*\]"
    )
    unsafe_kw_re = re.compile(r"\bunsafe\b")

    for root in roots:
        if not root.exists():
            errors.append(f"[Check 6] {name}: target root file missing: {root}")
            continue
        cleaned = strip_rust_comments_and_strings(root.read_text(encoding="utf-8"), keep_strings=True)
        if not forbid_re.search(cleaned):
            errors.append(
                f"[Check 6] {name}: `{root}` is missing `#![forbid(unsafe_code)]`"
            )
        if require_no_std and not no_std_re.search(cleaned):
            errors.append(f"[Check 6] {name}: `{root}` is missing `#![no_std]`")

    src_dir = manifest_dir / "src"
    if src_dir.is_dir():
        for rs_file in sorted(src_dir.rglob("*.rs")):
            code_only = strip_rust_comments_and_strings(
                rs_file.read_text(encoding="utf-8"), keep_strings=False
            )
            if unsafe_kw_re.search(code_only):
                errors.append(
                    f"[Check 6] {name}: forbidden `unsafe` token found in `{rs_file}`"
                )


def main() -> int:
    parser = argparse.ArgumentParser(description="Star-11 DAG & TCB isolation gate")
    parser.add_argument(
        "--workspace-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Path to the Cargo workspace root",
    )
    args = parser.parse_args()
    workspace_root = args.workspace_root.resolve()

    try:
        meta = run_cargo_metadata(workspace_root)
    except Exception as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1

    member_ids: Set[str] = set(meta.get("workspace_members", []))
    packages: Dict[str, dict] = {}
    for pkg in meta.get("packages", []):
        if pkg["id"] in member_ids:
            packages[pkg["name"]] = pkg

    workspace_names: Set[str] = set(packages.keys())
    if not workspace_names:
        print("FAIL: cargo metadata returned 0 workspace members.", file=sys.stderr)
        return 1

    tcb_dir = workspace_root / "tcb"
    tcb_sub_crates: Set[str] = {
        name
        for name, pkg in packages.items()
        if is_under_dir(Path(pkg["manifest_path"]), tcb_dir)
    }
    tcb_mk_crates: Set[str] = {
        name
        for name in tcb_sub_crates
        if name.startswith("gift-mk-")
        or Path(packages[name]["manifest_path"]).parent.name.startswith("gift-mk-")
    }

    # Build directed adjacency for normal + build workspace dependencies
    adj: Dict[str, Set[str]] = {name: set() for name in workspace_names}
    for name, pkg in packages.items():
        for dep in pkg.get("dependencies", []):
            kind = dep.get("kind")  # None (normal), "build", or "dev"
            if kind == "dev":
                continue
            dep_name = dep["name"]
            if dep_name in workspace_names:
                adj[name].add(dep_name)

    errors: List[str] = []

    # Check 1: Star-11 workspace graph is acyclic
    cycle = find_cycle(adj)
    if cycle is not None:
        errors.append(f"[Check 1] Cycle detected in workspace DAG: {' -> '.join(cycle)}")

    # Check 2: Zero external dependencies for gift-tcb-core, tcb/*, and gift-verifier;
    #          tcb/gift-mk-* micro-kernels may ONLY depend on gift-tcb-core.
    zero_ext_targets: Set[str] = set(tcb_sub_crates)
    for required_pkg in ("gift-tcb-core", "gift-verifier"):
        if required_pkg not in packages:
            errors.append(f"[Check 2] Required TCB crate `{required_pkg}` not found in workspace")
        else:
            zero_ext_targets.add(required_pkg)

    for name in sorted(zero_ext_targets):
        pkg = packages[name]
        for dep in pkg.get("dependencies", []):
            dep_name = dep["name"]
            is_workspace = dep_name in workspace_names and dep.get("path") is not None
            if not is_workspace:
                errors.append(
                    f"[Check 2] `{name}` has forbidden external dependency `{dep_name}` "
                    f"(kind={dep.get('kind') or 'normal'})"
                )
            elif name in tcb_mk_crates and dep_name != "gift-tcb-core":
                if dep_name in tcb_sub_crates:
                    errors.append(
                        f"[Check 2] Micro-kernel `{name}` has forbidden lateral TCB dependency "
                        f"`{dep_name}` (micro-kernels may ONLY depend on `gift-tcb-core`)"
                    )
                else:
                    errors.append(
                        f"[Check 2] Micro-kernel `{name}` depends on forbidden workspace crate "
                        f"`{dep_name}` (micro-kernels may ONLY depend on `gift-tcb-core`)"
                    )
            elif name in tcb_sub_crates and dep_name not in (tcb_sub_crates | {"gift-tcb-core"}):
                errors.append(
                    f"[Check 2] TCB crate `{name}` depends on non-TCB workspace crate `{dep_name}`"
                )
            elif name == "gift-verifier" and dep_name not in (tcb_sub_crates | {"gift-tcb-core"}):
                errors.append(
                    f"[Check 2] `gift-verifier` depends on non-TCB workspace crate `{dep_name}`"
                )

    # Check 3: gift-tcb-core out-degree == 0
    if "gift-tcb-core" in packages:
        tcb_deps = packages["gift-tcb-core"].get("dependencies", [])
        if tcb_deps:
            dep_list = ", ".join(sorted(d["name"] for d in tcb_deps))
            errors.append(
                f"[Check 3] `gift-tcb-core` must have out-degree 0, found: {dep_list}"
            )

    # Check 4: gift-mem / gift-effect / gift-verify have 0 lateral dependencies
    for c in LAYER2_LATERAL_CRATES:
        if c not in packages:
            errors.append(f"[Check 4] Required Layer-2 crate `{c}` not found in workspace")
    for src in LAYER2_LATERAL_CRATES:
        if src not in packages:
            continue
        for dst in LAYER2_LATERAL_CRATES:
            if src == dst or dst not in packages:
                continue
            path = shortest_path(adj, src, dst)
            if path is not None:
                errors.append(
                    f"[Check 4] Forbidden Layer-2 lateral dependency: {' -> '.join(path)}"
                )

    # Check 5: ALL non-TCB workspace crates have 0 paths reaching tcb_island
    tcb_island = {"gift-tcb-core"} | tcb_sub_crates
    tcb_all = tcb_island | {"gift-verifier"}
    for bin_crate in FORBIDDEN_TCB_REACHERS:
        if bin_crate not in packages:
            errors.append(f"[Check 5] Required binary crate `{bin_crate}` not found in workspace")

    non_tcb_crates = sorted(workspace_names - tcb_all)
    for crate_name in non_tcb_crates:
        for target in sorted(tcb_island):
            if target not in packages:
                continue
            path = shortest_path(adj, crate_name, target)
            if path is not None:
                errors.append(
                    f"[Check 5] Non-TCB crate `{crate_name}` must not reach TCB crate "
                    f"`{target}`: {' -> '.join(path)}"
                )

    # Check 6: #![forbid(unsafe_code)] and #![no_std] verification
    if "gift-tcb-core" in packages:
        check_attributes_and_unsafe(packages["gift-tcb-core"], require_no_std=True, errors=errors)
    for name in sorted(tcb_sub_crates):
        check_attributes_and_unsafe(packages[name], require_no_std=True, errors=errors)
    if "gift-verifier" in packages:
        check_attributes_and_unsafe(packages["gift-verifier"], require_no_std=False, errors=errors)

    if errors:
        print(f"FAIL: Star-11 DAG & TCB isolation check failed ({len(errors)} error(s)):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"PASS: Star-11 DAG & TCB isolation verified across {len(workspace_names)} workspace crates "
        f"(0 cycles, gift-tcb-core out-degree=0, {len(zero_ext_targets)} TCB crates 0 external deps, "
        f"{len(tcb_mk_crates)} micro-kernels restricted to gift-tcb-core only, "
        f"Layer-2 lateral=0, all {len(non_tcb_crates)} non-TCB crates->tcb_island unreachable, "
        f"#![forbid(unsafe_code)] & #![no_std] OK)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
