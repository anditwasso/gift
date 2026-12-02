#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Fail-closed Proof-Grade 6-Stratum Minimal Orthogonal MECE Partition & Corpus Verifier.

Verifies two invariants across the repository:
1. Every existing repository file maps to exactly one architectural domain
   (S1 through S6) under six order-independent, whole-crate, pairwise-disjoint predicates:
     - unowned == 0 (collective exhaustiveness)
     - multi_owned == 0 (pairwise disjointness)
2. Canonical corpus file counts match the locked specification exactly:
     - std/ (.gift) == 58
     - examples/v1_showcase/ (.gift) == 7
     - examples/product_showcase/ (.gift) == 10
     - examples/langsec_http1_framer/ (.gift) == 1
     - compiler/ (.gift) == 10
     - proofs/lean4/ (.lean) == 96
     - docs/diagrams/mmd/ (.mmd) == 30
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Dict, List, Tuple

ROOT = Path(__file__).resolve().parent.parent
EXCLUDED_DIRS = {".git", "target", "__pycache__", "node_modules"}

DOMAIN_TITLES: List[Tuple[str, str]] = [
    ("S1", "Language Frontend, Type System & Canonical UPQ-SSA IR"),
    ("S2", "Formal Verification, Independent Wall-2 TCB & Lean 4 Metatheory"),
    ("S3", "Static Semantics (Mem/Effects), Multi-Target Codegen & Runtime/Ops"),
    ("S4", "Standard Library (std/) & Executable Showcase Corpus"),
    ("S5", "Developer Tooling (CLI/LSP/DAP/Wasm), Playground, Editors & Bootstrap"),
    ("S6", "Specifications, Architecture Governance, Diagrams & CI Automation"),
]

# (corpus_label, path_prefix, file_suffix, expected_count)
CORPUS_EXPECTATIONS: List[Tuple[str, str, str, int]] = [
    ("std/", "std/", ".gift", 63),
    ("examples/v1_showcase/", "examples/v1_showcase/", ".gift", 7),
    ("examples/product_showcase/", "examples/product_showcase/", ".gift", 10),
    ("examples/langsec_http1_framer/", "examples/langsec_http1_framer/", ".gift", 1),
    ("compiler/", "compiler/", ".gift", 10),
    ("proofs/lean4/", "proofs/lean4/", ".lean", 97),
    ("docs/diagrams/mmd/", "docs/diagrams/mmd/", ".mmd", 30),
]


def list_repo_files(root: Path) -> List[str]:
    """Collect existing repository files via `git ls-files` + `os.walk`.

    Gracefully excludes working-tree deletions (e.g., retired legacy playground
    or snippet files not yet removed from the git index) while including newly
    created untracked files before staging.
    """
    walked = set(_walk_repo_files(root))
    if (root / ".git").exists():
        try:
            proc = subprocess.run(
                ["git", "ls-files"],
                cwd=str(root),
                capture_output=True,
                text=True,
                check=False,
            )
            if proc.returncode == 0 and proc.stdout.strip():
                tracked = {
                    p.strip()
                    for p in proc.stdout.splitlines()
                    if p.strip() and (root / p.strip()).is_file()
                }
                return sorted(tracked | walked)
        except OSError:
            pass
    return sorted(walked)


def _walk_repo_files(root: Path) -> List[str]:
    out: List[str] = []
    for cur, dirs, fnames in os.walk(root):
        dirs[:] = sorted(d for d in dirs if d not in EXCLUDED_DIRS)
        for fn in sorted(fnames):
            if fn.endswith(".pyc"):
                continue
            rel = Path(cur, fn).relative_to(root).as_posix()
            out.append(rel)
    return sorted(out)


def match_domains(path: str) -> List[str]:
    """Evaluate all 6 minimal orthogonal stratum predicates; MECE requires len == 1.

    Every Cargo crate belongs wholly to a single stratum (zero intra-crate carving).
    """
    hits: List[str] = []

    if path.startswith(("crates/gift-syntax/", "crates/gift-typeck/", "crates/gift-ir/")):
        hits.append("S1")

    if path.startswith(
        (
            "crates/gift-verify/",
            "crates/gift-tcb-core/",
            "tcb/",
            "bin/gift-verifier/",
            "proofs/lean4/",
            "tests/",
        )
    ):
        hits.append("S2")

    if path.startswith(
        (
            "crates/gift-mem/",
            "crates/gift-effect/",
            "crates/gift-codegen/",
            "crates/gift-runtime/",
            "crates/gift-ops-core/",
            "bin/gift-ops/",
        )
    ):
        hits.append("S3")

    if path.startswith(("std/", "examples/")):
        hits.append("S4")

    if path.startswith(
        (
            "bin/giftc/",
            "crates/gift-lsp/",
            "crates/gift-wasm-client/",
            "playground/",
            "editors/",
            "compiler/",
        )
    ):
        hits.append("S5")

    if (
        "/" not in path
        or path.startswith(
            (
                "docs/", "website/",
                "spec/",
                "scripts/",
                "rfcs/",
                "benchmarks/",
                "contracts/",
                "LICENSES/",
                ".github/",
                ".agents/",
                ".cargo/",
                ".devcontainer/",
            )
        )
        or path in ("proofs/README.md", "proofs/THEOREM_INDEX.md")
    ):
        hits.append("S6")

    return hits


def check_corpus_counts(files: List[str]) -> Tuple[Dict[str, Dict[str, int]], List[Dict[str, object]]]:
    """Verify exact file counts for all canonical Gift corpora."""
    report: Dict[str, Dict[str, int]] = {}
    mismatches: List[Dict[str, object]] = []
    for label, prefix, suffix, expected in CORPUS_EXPECTATIONS:
        actual = sum(1 for p in files if p.startswith(prefix) and p.endswith(suffix))
        report[label] = {"actual": actual, "expected": expected}
        if actual != expected:
            mismatches.append(
                {
                    "corpus": label,
                    "suffix": suffix,
                    "actual": actual,
                    "expected": expected,
                }
            )
    return report, mismatches


def main() -> int:
    parser = argparse.ArgumentParser(
        description=(
            "Verify exact 10-domain MECE file ownership partition and canonical corpus counts."
        )
    )
    parser.add_argument("--json", action="store_true", help="Emit machine-readable JSON report")
    args = parser.parse_args()

    files = list_repo_files(ROOT)
    counts: Dict[str, int] = {code: 0 for code, _ in DOMAIN_TITLES}
    unowned: List[str] = []
    multi_owned: List[Dict[str, object]] = []

    for rel in files:
        hits = match_domains(rel)
        if len(hits) == 0:
            unowned.append(rel)
        elif len(hits) > 1:
            multi_owned.append({"path": rel, "domains": hits})
        else:
            counts[hits[0]] += 1

    corpus_counts, corpus_mismatches = check_corpus_counts(files)
    assigned = sum(counts.values())
    partition_ok = len(unowned) == 0 and len(multi_owned) == 0 and assigned == len(files)
    corpus_ok = len(corpus_mismatches) == 0
    passed = partition_ok and corpus_ok

    if args.json:
        print(
            json.dumps(
                {
                    "status": "PASS" if passed else "FAIL",
                    "total_files": len(files),
                    "assigned_files": assigned,
                    "unowned": len(unowned),
                    "multi_owned": len(multi_owned),
                    "domain_counts": counts,
                    "corpus_counts": corpus_counts,
                    "corpus_mismatches": corpus_mismatches,
                    "unowned_paths": unowned[:50],
                    "multi_owned_paths": multi_owned[:50],
                },
                indent=2,
            )
        )
        return 0 if passed else 1

    print("Domain | Files | Responsibility")
    print("-------+-------+---------------------------------------------------------------")
    for code, title in DOMAIN_TITLES:
        print(f"{code:<6} | {counts[code]:>5} | {title}")
    print("-------+-------+---------------------------------------------------------------")
    print("Corpus                           | Actual | Expected | Status")
    print("---------------------------------+--------+----------+-------")
    for label, _, _, _ in CORPUS_EXPECTATIONS:
        actual = corpus_counts[label]["actual"]
        expected = corpus_counts[label]["expected"]
        status = "OK" if actual == expected else "MISMATCH"
        print(f"{label:<32} | {actual:>6} | {expected:>8} | {status}")
    print("---------------------------------+--------+----------+-------")

    if passed:
        print(
            f"PASS: MECE 6-stratum minimal orthogonal partition & 7 corpus counts verified "
            f"({assigned}/{len(files)} files, 0 unowned, 0 overlapping)"
        )
        return 0

    print(
        f"FAIL: MECE verification failed "
        f"({assigned}/{len(files)} assigned, {len(unowned)} unowned, "
        f"{len(multi_owned)} overlapping, {len(corpus_mismatches)} corpus mismatches)"
    )
    for rel in unowned[:20]:
        print(f"  UNOWNED: {rel}")
    for entry in multi_owned[:20]:
        print(f"  OVERLAP: {entry['path']} -> {entry['domains']}")
    for entry in corpus_mismatches:
        print(
            f"  CORPUS_MISMATCH: {entry['corpus']} "
            f"(actual={entry['actual']}, expected={entry['expected']})"
        )
    return 1


if __name__ == "__main__":
    sys.exit(main())
