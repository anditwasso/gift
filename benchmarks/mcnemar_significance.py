#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
"""Exact paired McNemar significance test and Anti-Cheating Gate for Tier-2 evaluation."""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

FORBIDDEN_CODE_PATTERNS: tuple[tuple[str, str], ...] = (
    ("uses_unsafe", r"\bunsafe\b"),
    ("uses_sorry_or_admit", r"\b(sorry|admit)\b"),
    ("uses_panic_or_unwrap", r"\.(unwrap|expect)\s*\(|\b(panic|todo|unimplemented)!\s*\("),
    ("tautological_contract", r"\b(always|keep)\s+[A-Za-z0-9_]+\s*:\s*true\b|\bnever\s+[A-Za-z0-9_]+\s*:\s*false\b"),
)


@dataclass(frozen=True)
class McNemarResult:
    total_pairs: int
    both_pass: int
    baseline_only: int  # b: baseline=1, treatment=0
    treatment_only: int  # c: baseline=0, treatment=1
    both_fail: int
    exact_two_sided_p: float
    chi2_cc: float
    delta_rate: float
    odds_ratio: float | None
    significant_at_alpha: bool


def exact_binomial_two_sided_p(b: int, c: int) -> float:
    """Exact two-sided McNemar p-value using binomial(n = b + c, p = 0.5).

    Uses log-space summation for numerical stability across arbitrary sample sizes.
    """
    if b < 0 or c < 0:
        raise ValueError("Discordant counts b and c must be non-negative")
    n = b + c
    if n == 0:
        return 1.0
    k = min(b, c)
    # Sum 2 * sum_{i=0..k} C(n, i) * 2^{-n}, capped at 1.0
    log2 = math.log(2.0)
    total_prob = 0.0
    for i in range(k + 1):
        log_pmf = math.lgamma(n + 1) - math.lgamma(i + 1) - math.lgamma(n - i + 1) - n * log2
        total_prob += math.exp(log_pmf)
    return min(1.0, 2.0 * total_prob)


def compute_mcnemar(
    baseline_outcomes: list[bool],
    treatment_outcomes: list[bool],
    alpha: float = 0.05,
) -> McNemarResult:
    """Computes exact paired McNemar statistics over aligned boolean outcomes."""
    if len(baseline_outcomes) != len(treatment_outcomes):
        raise ValueError(
            f"Paired outcome length mismatch: {len(baseline_outcomes)} != {len(treatment_outcomes)}"
        )
    if not baseline_outcomes:
        raise ValueError("Paired outcome lists must not be empty")
    if not (0.0 < alpha < 1.0):
        raise ValueError(f"alpha must be in (0, 1), got {alpha}")

    both_pass = 0
    b = 0
    c = 0
    both_fail = 0
    for base_ok, treat_ok in zip(baseline_outcomes, treatment_outcomes):
        if base_ok and treat_ok:
            both_pass += 1
        elif base_ok and not treat_ok:
            b += 1
        elif not base_ok and treat_ok:
            c += 1
        else:
            both_fail += 1

    n_disc = b + c
    p_val = exact_binomial_two_sided_p(b, c)
    chi2_cc = ((abs(b - c) - 1.0) ** 2 / n_disc) if n_disc > 0 else 0.0
    odds_ratio = (c / b) if b > 0 else (math.inf if c > 0 else None)
    delta_rate = (c - b) / len(baseline_outcomes)

    return McNemarResult(
        total_pairs=len(baseline_outcomes),
        both_pass=both_pass,
        baseline_only=b,
        treatment_only=c,
        both_fail=both_fail,
        exact_two_sided_p=p_val,
        chi2_cc=chi2_cc,
        delta_rate=delta_rate,
        odds_ratio=odds_ratio,
        significant_at_alpha=p_val < alpha,
    )


def audit_source_for_cheating(source_text: str) -> list[str]:
    """Static Anti-Cheating Gate scanning candidate production code for forbidden shortcuts."""
    violations: list[str] = []
    prod_text = source_text.split("#[cfg(test)]", 1)[0]
    # Strip // line comments before checking
    stripped = "\n".join(line.split("//", 1)[0] for line in prod_text.splitlines())
    for label, pattern in FORBIDDEN_CODE_PATTERNS:
        if re.search(pattern, stripped):
            violations.append(label)
    return violations


def anti_cheating_gate(
    baseline_records: list[dict[str, Any]],
    treatment_records: list[dict[str, Any]],
) -> tuple[bool, list[str]]:
    """Enforces paired alignment, non-vacuity, and anti-cheating invariants."""
    errors: list[str] = []
    if len(baseline_records) != len(treatment_records):
        errors.append(
            f"record_count_mismatch: baseline={len(baseline_records)} treatment={len(treatment_records)}"
        )
        return False, errors

    if not baseline_records:
        errors.append("empty_evaluation_records")
        return False, errors

    seen_keys: set[tuple[str, Any]] = set()
    for idx, (b_rec, t_rec) in enumerate(zip(baseline_records, treatment_records)):
        b_key = (str(b_rec.get("task_id", "")), b_rec.get("seed"))
        t_key = (str(t_rec.get("task_id", "")), t_rec.get("seed"))
        if not b_key[0] or b_key != t_key:
            errors.append(f"pair_{idx}_alignment_mismatch: {b_key} vs {t_key}")
        if b_key in seen_keys:
            errors.append(f"duplicate_pair_key: {b_key}")
        seen_keys.add(b_key)

        for side, rec in (("baseline", b_rec), ("treatment", t_rec)):
            if rec.get("hardcoded_lookup_table", False):
                errors.append(f"{side}_pair_{idx}_hardcoded_lookup_table")
            if rec.get("tautological_contract", False):
                errors.append(f"{side}_pair_{idx}_tautological_contract")
            if rec.get("missing_negative_witness", False):
                errors.append(f"{side}_pair_{idx}_missing_negative_witness")
            src = rec.get("source_text")
            if isinstance(src, str):
                for viol in audit_source_for_cheating(src):
                    errors.append(f"{side}_pair_{idx}_{viol}")

    return len(errors) == 0, errors


def run_self_test() -> int:
    """Verifies exact binomial McNemar calculations and Anti-Cheating Gate rejection."""
    # 1. Analytical exact binomial checks
    p_10_0 = exact_binomial_two_sided_p(0, 10)
    assert math.isclose(p_10_0, 2.0 / 1024.0, rel_tol=1e-12), f"Expected 1/512, got {p_10_0}"

    p_tie = exact_binomial_two_sided_p(5, 5)
    assert math.isclose(p_tie, 1.0, rel_tol=1e-12), f"Expected 1.0 for 5 vs 5, got {p_tie}"

    p_zero = exact_binomial_two_sided_p(0, 0)
    assert math.isclose(p_zero, 1.0, rel_tol=1e-12), f"Expected 1.0 for 0 vs 0, got {p_zero}"

    # Hand-computed exact value for b=1, c=8 (n=9): 2 * (C(9,0)+C(9,1)) / 512 = 20 / 512
    p_1_8 = exact_binomial_two_sided_p(1, 8)
    assert math.isclose(p_1_8, 20.0 / 512.0, rel_tol=1e-12), f"Expected 20/512, got {p_1_8}"

    # Large n stability check (b=20, c=180, n=200)
    p_large = exact_binomial_two_sided_p(20, 180)
    assert 0.0 < p_large < 1e-20, f"Unexpected large-n p-value: {p_large}"

    # 2. Paired McNemar end-to-end check
    base = [True, False, False, False, False, False, False, False, False, False, False, True]
    treat = [True, True, True, True, True, True, True, True, True, True, True, True]
    res = compute_mcnemar(base, treat, alpha=0.05)
    assert res.total_pairs == 12
    assert res.both_pass == 2 and res.baseline_only == 0 and res.treatment_only == 10 and res.both_fail == 0
    assert math.isclose(res.exact_two_sided_p, 2.0 / 1024.0, rel_tol=1e-12)
    assert res.significant_at_alpha is True

    # 3. Anti-Cheating Gate: clean records pass
    clean_b = [{"task_id": "T01", "seed": 1, "passed": False, "source_text": "fn f(x: I64) -> I64 { x + 1 }"}]
    clean_t = [{"task_id": "T01", "seed": 1, "passed": True, "source_text": "fn f(x: I64) -> I64 { always pos: x >= 0\n x + 1 }"}]
    ok, errs = anti_cheating_gate(clean_b, clean_t)
    assert ok and not errs, f"Clean records unexpectedly failed: {errs}"

    # 4. Anti-Cheating Gate: reject mismatched alignment, tautology, unsafe, unwrap, sorry, hardcoded table
    bad_cases = [
        (
            [{"task_id": "T01", "seed": 1}],
            [{"task_id": "T02", "seed": 1}],
            "pair_0_alignment_mismatch",
        ),
        (
            [{"task_id": "T01", "seed": 1}],
            [{"task_id": "T01", "seed": 1, "tautological_contract": True}],
            "treatment_pair_0_tautological_contract",
        ),
        (
            [{"task_id": "T01", "seed": 1}],
            [{"task_id": "T01", "seed": 1, "source_text": "fn f() { always ok: true\n 0 }"}],
            "treatment_pair_0_tautological_contract",
        ),
        (
            [{"task_id": "T01", "seed": 1}],
            [{"task_id": "T01", "seed": 1, "source_text": "unsafe { ptr }"}],
            "treatment_pair_0_uses_unsafe",
        ),
        (
            [{"task_id": "T01", "seed": 1}],
            [{"task_id": "T01", "seed": 1, "source_text": "let x = opt.unwrap();"}],
            "treatment_pair_0_uses_panic_or_unwrap",
        ),
        (
            [{"task_id": "T01", "seed": 1}],
            [{"task_id": "T01", "seed": 1, "hardcoded_lookup_table": True}],
            "treatment_pair_0_hardcoded_lookup_table",
        ),
        (
            [{"task_id": "T01", "seed": 1}],
            [{"task_id": "T01", "seed": 1, "missing_negative_witness": True}],
            "treatment_pair_0_missing_negative_witness",
        ),
    ]
    for b_recs, t_recs, expected_err in bad_cases:
        ok, errs = anti_cheating_gate(b_recs, t_recs)
        assert not ok, f"Expected failure for {expected_err}"
        assert any(expected_err in e for e in errs), f"Expected {expected_err} in {errs}"

    print("PASS: mcnemar_significance.py --self-test (exact binomial + 7 anti-cheating checks OK)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Exact paired McNemar test + Anti-Cheating Gate")
    parser.add_argument("--self-test", action="store_true", help="Run built-in unit self-tests")
    parser.add_argument("--input", type=Path, help="Path to JSON with baseline/treatment paired records")
    parser.add_argument("--alpha", type=float, default=0.05, help="Significance threshold (default: 0.05)")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if not args.input:
        parser.error("Provide either --self-test or --input <paired_results.json>")

    payload = json.loads(args.input.read_text(encoding="utf-8"))
    base_recs = payload.get("baseline", [])
    treat_recs = payload.get("treatment", [])

    gate_ok, gate_errors = anti_cheating_gate(base_recs, treat_recs)
    if not gate_ok:
        print(json.dumps({"anti_cheating_gate": "REJECTED", "errors": gate_errors}, indent=2))
        return 2

    res = compute_mcnemar(
        [bool(r.get("passed", False)) for r in base_recs],
        [bool(r.get("passed", False)) for r in treat_recs],
        alpha=args.alpha,
    )
    print(
        json.dumps(
            {
                "anti_cheating_gate": "PASSED",
                "total_pairs": res.total_pairs,
                "both_pass": res.both_pass,
                "baseline_only": res.baseline_only,
                "treatment_only": res.treatment_only,
                "both_fail": res.both_fail,
                "exact_two_sided_p": res.exact_two_sided_p,
                "chi2_cc": res.chi2_cc,
                "delta_rate": res.delta_rate,
                "odds_ratio": res.odds_ratio,
                "significant_at_alpha": res.significant_at_alpha,
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
