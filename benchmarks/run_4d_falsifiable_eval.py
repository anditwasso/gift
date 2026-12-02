#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
"""Four-dimensional falsifiable benchmark evaluator and static anti-cheating gate."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

from mcnemar_significance import anti_cheating_gate, audit_source_for_cheating, compute_mcnemar


def load_manifest(manifest_path: Path) -> dict[str, Any]:
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    tasks = data.get("tasks", [])
    if not tasks:
        raise ValueError(f"No tasks found in manifest: {manifest_path}")
    return data


def audit_manifest_references(repo_root: Path, manifest: dict[str, Any]) -> list[str]:
    """Verifies every non-null reference_spec path in tasks_manifest.json exists and passes anti-cheating."""
    issues: list[str] = []
    for task in manifest["tasks"]:
        ref = task.get("reference_spec")
        if ref is None:
            continue
        ref_path = repo_root / ref
        if not ref_path.is_file():
            issues.append(f"{task['id']}: missing reference_spec {ref}")
            continue
        src = ref_path.read_text(encoding="utf-8")
        violations = audit_source_for_cheating(src)
        if violations:
            issues.append(f"{task['id']}: anti-cheating violation in {ref}: {violations}")
    return issues


def score_4d_dimensions(records: list[dict[str, Any]]) -> dict[str, float]:
    """Aggregates the four falsifiable benchmark dimensions across evaluation records."""
    n = len(records)
    if n == 0:
        return {
            "D1_compile_and_verify_pass_at_1": 0.0,
            "D2_mutation_kill_rate": 0.0,
            "D3_adversarial_vector_rejection": 0.0,
            "D4_determinism_and_zero_panic": 0.0,
        }
    d1 = sum(1 for r in records if r.get("d1_verified", False)) / n
    d2 = sum(float(r.get("d2_mutation_kill_rate", 0.0)) for r in records) / n
    d3 = sum(float(r.get("d3_negative_rejection_rate", 0.0)) for r in records) / n
    d4 = sum(1 for r in records if r.get("d4_deterministic_zero_panic", False)) / n
    return {
        "D1_compile_and_verify_pass_at_1": round(d1, 6),
        "D2_mutation_kill_rate": round(d2, 6),
        "D3_adversarial_vector_rejection": round(d3, 6),
        "D4_determinism_and_zero_panic": round(d4, 6),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Run 4D falsifiable benchmark evaluation")
    parser.add_argument(
        "--manifest",
        type=Path,
        default=Path(__file__).resolve().parent / "tasks_manifest.json",
        help="Path to tasks_manifest.json",
    )
    parser.add_argument(
        "--paired-results",
        type=Path,
        help="Optional paired baseline/treatment JSON results for 4D scoring + McNemar test",
    )
    parser.add_argument("--alpha", type=float, default=0.05, help="McNemar alpha threshold")
    parser.add_argument("--audit-only", action="store_true", help="Validate manifest and reference specs only")
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    manifest = load_manifest(args.manifest)
    ref_issues = audit_manifest_references(repo_root, manifest)
    if ref_issues:
        print(json.dumps({"status": "FAILED", "manifest_issues": ref_issues}, indent=2))
        return 1

    if args.audit_only or not args.paired_results:
        print(
            json.dumps(
                {
                    "status": "OK",
                    "suite_name": manifest["suite_name"],
                    "task_count": len(manifest["tasks"]),
                    "dimensions": manifest["dimensions"],
                    "reference_spec_audit": "PASSED",
                },
                indent=2,
            )
        )
        return 0

    payload = json.loads(args.paired_results.read_text(encoding="utf-8"))
    base_recs = payload.get("baseline", [])
    treat_recs = payload.get("treatment", [])

    gate_ok, gate_errors = anti_cheating_gate(base_recs, treat_recs)
    if not gate_ok:
        print(json.dumps({"status": "REJECTED", "anti_cheating_errors": gate_errors}, indent=2))
        return 2

    mcnemar = compute_mcnemar(
        [bool(r.get("passed", False)) for r in base_recs],
        [bool(r.get("passed", False)) for r in treat_recs],
        alpha=args.alpha,
    )
    report = {
        "status": "PASSED",
        "anti_cheating_gate": "PASSED",
        "baseline_4d": score_4d_dimensions(base_recs),
        "treatment_4d": score_4d_dimensions(treat_recs),
        "mcnemar": {
            "total_pairs": mcnemar.total_pairs,
            "baseline_only": mcnemar.baseline_only,
            "treatment_only": mcnemar.treatment_only,
            "exact_two_sided_p": mcnemar.exact_two_sided_p,
            "delta_rate": mcnemar.delta_rate,
            "significant_at_alpha": mcnemar.significant_at_alpha,
        },
    }
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
