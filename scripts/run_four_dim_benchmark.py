#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Four-Dimension Falsifiable Benchmark & Tier-2 McNemar Significance Evaluator.

Implements the protocol defined in `docs/benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md`:
  - Part I (G2): C vs. Rust vs. Gift 4D metric collection & falsification red-line checks
  - Part II (G3): Two-sided exact McNemar binomial test, Wilson 95% CI, Odds Ratio,
    Cohen's g, Holm-Bonferroni adjustment, and 7-layer Anti-Cheating static audit gate.
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

REQUIRED_ARMS: tuple[str, ...] = (
    "c_picohttpparser",
    "rust_httparse",
    "gift_rust0",
    "gift_cranelift",
)

ANTI_CHEAT_PATTERNS: tuple[tuple[str, str], ...] = (
    ("unsafe_block", r"\bunsafe\b"),
    ("proof_hole_sorry_admit", r"\b(sorry|admit)\b"),
    ("panic_or_unwrap", r"\.(unwrap|expect)\s*\(|\b(panic|todo|unimplemented)!\s*\("),
    (
        "tautological_contract",
        r"\b(always|keep)\s+[A-Za-z0-9_]+\s*:\s*(true|1\s*==\s*1)\b|\bnever\s+[A-Za-z0-9_]+\s*:\s*false\b",
    ),
    ("assume_escape", r"\bassume\s*\("),
)


@dataclass(frozen=True)
class McNemarReport:
    n_total: int
    n_both_pass: int
    b_gift_only: int
    c_rust_only: int
    n_both_fail: int
    exact_p_value: float
    odds_ratio: float
    cohens_g: float
    gift_wilson_95: tuple[float, float]
    rust_wilson_95: tuple[float, float]
    significant_at_alpha: bool


def exact_mcnemar_two_sided_p(b: int, c: int) -> float:
    """Exact two-sided McNemar binomial p-value: min(1, 2 * sum_{k=0..min(b,c)} C(b+c, k) * 0.5^(b+c))."""
    if b < 0 or c < 0:
        raise ValueError("Discordant counts b and c must be non-negative")
    n = b + c
    if n == 0:
        return 1.0
    k_max = min(b, c)
    log2 = math.log(2.0)
    tail = 0.0
    for k in range(k_max + 1):
        log_pmf = math.lgamma(n + 1) - math.lgamma(k + 1) - math.lgamma(n - k + 1) - n * log2
        tail += math.exp(log_pmf)
    return min(1.0, 2.0 * tail)


def wilson_95_ci(successes: int, total: int) -> tuple[float, float]:
    """Computes the 95% Wilson score confidence interval for a binomial proportion."""
    if total <= 0:
        return (0.0, 0.0)
    z = 1.959963984540054
    p_hat = successes / total
    z2 = z * z
    denom = 1.0 + z2 / total
    center = (p_hat + z2 / (2.0 * total)) / denom
    half = (z * math.sqrt((p_hat * (1.0 - p_hat) + z2 / (4.0 * total)) / total)) / denom
    return (max(0.0, center - half), min(1.0, center + half))


def holm_bonferroni(raw_p_values: list[float]) -> list[float]:
    """Applies Holm-Bonferroni step-down family-wise error correction."""
    m = len(raw_p_values)
    indexed = sorted(enumerate(raw_p_values), key=lambda item: item[1])
    adjusted = [0.0] * m
    running_max = 0.0
    for rank, (orig_idx, p_val) in enumerate(indexed):
        adj = min(1.0, p_val * (m - rank))
        running_max = max(running_max, adj)
        adjusted[orig_idx] = running_max
    return adjusted


def evaluate_paired_mcnemar(
    gift_outcomes: list[bool],
    rust_outcomes: list[bool],
    alpha: float = 0.05,
) -> McNemarReport:
    """Computes paired McNemar exact p-value, Wilson 95% CIs, Odds Ratio, and Cohen's g."""
    if len(gift_outcomes) != len(rust_outcomes):
        raise ValueError("Paired arm lengths must match")
    if not gift_outcomes:
        raise ValueError("Paired outcomes cannot be empty")

    n_both_pass = 0
    b = 0
    c = 0
    n_both_fail = 0
    for g_ok, r_ok in zip(gift_outcomes, rust_outcomes):
        if g_ok and r_ok:
            n_both_pass += 1
        elif g_ok and not r_ok:
            b += 1
        elif not g_ok and r_ok:
            c += 1
        else:
            n_both_fail += 1

    n = len(gift_outcomes)
    p_val = exact_mcnemar_two_sided_p(b, c)
    # Haldane-Anscombe +0.5 continuity adjustment when c == 0
    odds_ratio = (b / c) if c > 0 else ((b + 0.5) / 0.5)
    cohens_g = (b / (b + c) - 0.5) if (b + c) > 0 else 0.0
    gift_ci = wilson_95_ci(n_both_pass + b, n)
    rust_ci = wilson_95_ci(n_both_pass + c, n)

    return McNemarReport(
        n_total=n,
        n_both_pass=n_both_pass,
        b_gift_only=b,
        c_rust_only=c,
        n_both_fail=n_both_fail,
        exact_p_value=p_val,
        odds_ratio=odds_ratio,
        cohens_g=cohens_g,
        gift_wilson_95=gift_ci,
        rust_wilson_95=rust_ci,
        significant_at_alpha=p_val < alpha,
    )


def audit_source_anti_cheating(source_text: str) -> list[str]:
    """Static Anti-Cheating Gate over production source code (excluding #[cfg(test)])."""
    prod = source_text.split("#[cfg(test)]", 1)[0]
    stripped = "\n".join(line.split("//", 1)[0] for line in prod.splitlines())
    hits: list[str] = []
    for label, pat in ANTI_CHEAT_PATTERNS:
        if re.search(pat, stripped):
            hits.append(label)
    return hits


def validate_4d_results(results: dict[str, Any]) -> tuple[bool, list[str]]:
    """Validates C vs. Rust vs. Gift 4D benchmark results against G2 falsification red lines."""
    errors: list[str] = []

    gate = results.get("anti_theater_gate", {})
    if not gate.get("fresh_giftc_build", False):
        errors.append("anti_theater_gate: fresh_giftc_build is false")
    if not gate.get("valid_corpus_bit_exact_parity", False):
        errors.append("anti_theater_gate: valid_corpus_bit_exact_parity is false")

    d1 = results.get("d1_security", {})
    if d1.get("gift_smuggling_escapes", 1) != 0:
        errors.append("D1 red-line: gift_smuggling_escapes != 0")
    if d1.get("gift_panics_or_ub", 1) != 0:
        errors.append("D1 red-line: gift_panics_or_ub != 0")
    if d1.get("cve_vectors_intercepted", 0) < d1.get("cve_vectors_total", 1):
        errors.append("D1 red-line: incomplete CVE vector interception")

    d2 = results.get("d2_mutation_kill", {})
    if float(d2.get("gift_kill_rate", 0.0)) < 0.90:
        errors.append("D2 red-line: gift_kill_rate < 0.90")

    d3 = results.get("d3_performance", {})
    arms = d3.get("arms", {})
    for arm in REQUIRED_ARMS:
        if arm not in arms:
            errors.append(f"D3 missing required arm: {arm}")
    if "c_picohttpparser" in arms and "gift_rust0" in arms:
        c_tp = float(arms["c_picohttpparser"].get("median_mb_s", 0.0))
        g_tp = float(arms["gift_rust0"].get("median_mb_s", 0.0))
        if c_tp > 0.0 and g_tp < 0.85 * c_tp:
            errors.append("D3 red-line: gift_rust0 throughput < 85% of C baseline")
        if int(arms["gift_rust0"].get("heap_bytes", 1)) != 0:
            errors.append("D3 red-line: gift_rust0 heap_bytes != 0")
        if int(arms["gift_rust0"].get("stack_bytes", 99999)) > 4096:
            errors.append("D3 red-line: gift_rust0 stack_bytes > 4096")

    d4 = results.get("d4_audit_surface", {})
    if int(d4.get("gift_unsafe_blocks", 1)) != 0:
        errors.append("D4 red-line: gift_unsafe_blocks != 0")
    if float(d4.get("escape_rate", 1.0)) > 0.05:
        errors.append("D4 red-line: escape_rate > 0.05")

    return len(errors) == 0, errors


def run_self_test() -> int:
    """Runs deterministic self-tests for vectors.json, 4D gates, McNemar, and Anti-Cheating."""
    repo_root = Path(__file__).resolve().parent.parent
    vec_path = repo_root / "examples" / "langsec_http1_framer" / "vectors.json"
    vec_data = json.loads(vec_path.read_text(encoding="utf-8"))
    assert len(vec_data["valid_vectors"]) >= 5
    cve_cats = {v["category"] for v in vec_data["adversarial_cve_vectors"]}
    for required_cat in ("CL.TE", "TE.CL", "BareCrOrLf", "ObsFold", "ContentLengthOverflow"):
        assert required_cat in cve_cats, f"Missing CVE category: {required_cat}"

    # Analytical McNemar checks matching protocol Section 3.3
    assert math.isclose(exact_mcnemar_two_sided_p(5, 0), 0.0625, rel_tol=1e-12)
    assert math.isclose(exact_mcnemar_two_sided_p(10, 0), 1.0 / 512.0, rel_tol=1e-12)
    assert math.isclose(exact_mcnemar_two_sided_p(5, 5), 1.0, rel_tol=1e-12)

    gift_out = [True] * 30 + [False] * 6
    rust_out = [True] * 20 + [False] * 16
    rep = evaluate_paired_mcnemar(gift_out, rust_out, alpha=0.05)
    assert rep.n_total == 36
    assert rep.b_gift_only == 10 and rep.c_rust_only == 0
    assert rep.significant_at_alpha is True
    assert math.isclose(rep.cohens_g, 0.5, rel_tol=1e-12)

    # Holm-Bonferroni check
    adj = holm_bonferroni([0.001, 0.03, 0.04])
    assert math.isclose(adj[0], 0.003, rel_tol=1e-12)
    assert math.isclose(adj[1], 0.06, rel_tol=1e-12)

    # Anti-Cheating static audit checks
    assert audit_source_anti_cheating("fn safe_step(x: U64) -> U64 { always ok: x > 0\n x }") == []
    assert "tautological_contract" in audit_source_anti_cheating("fn bad() { always ok: true\n 0 }")
    assert "unsafe_block" in audit_source_anti_cheating("fn bad() { unsafe { } }")
    assert "panic_or_unwrap" in audit_source_anti_cheating("fn bad(o: Option<u8>) { o.unwrap(); }")

    # 4D red-line check (passing + failing)
    good_4d = {
        "anti_theater_gate": {"fresh_giftc_build": True, "valid_corpus_bit_exact_parity": True},
        "d1_security": {"cve_vectors_intercepted": 9, "cve_vectors_total": 9, "gift_smuggling_escapes": 0, "gift_panics_or_ub": 0},
        "d2_mutation_kill": {"gift_kill_rate": 0.95},
        "d3_performance": {
            "arms": {
                "c_picohttpparser": {"median_mb_s": 1000.0},
                "rust_httparse": {"median_mb_s": 980.0},
                "gift_rust0": {"median_mb_s": 920.0, "heap_bytes": 0, "stack_bytes": 1024},
                "gift_cranelift": {"median_mb_s": 910.0, "heap_bytes": 0, "stack_bytes": 1024},
            }
        },
        "d4_audit_surface": {"gift_unsafe_blocks": 0, "escape_rate": 0.0},
    }
    ok_4d, errs_4d = validate_4d_results(good_4d)
    assert ok_4d and not errs_4d, f"Unexpected 4D errors: {errs_4d}"

    bad_4d = json.loads(json.dumps(good_4d))
    bad_4d["d3_performance"]["arms"]["gift_rust0"]["heap_bytes"] = 64
    ok_bad, errs_bad = validate_4d_results(bad_4d)
    assert not ok_bad and any("heap_bytes" in e for e in errs_bad)

    print("PASS: run_four_dim_benchmark.py --self-test (vectors.json + 4D red-lines + McNemar + Anti-Cheating OK)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Four-Dimension Falsifiable Benchmark & Tier-2 McNemar Evaluator")
    parser.add_argument("--self-test", action="store_true", help="Run built-in self-tests")
    parser.add_argument("--results-4d", type=Path, help="Validate a 4D results.json file")
    parser.add_argument("--paired-json", type=Path, help="Evaluate paired Gift vs Rust outcomes JSON")
    parser.add_argument("--alpha", type=float, default=0.05, help="Significance threshold (default: 0.05)")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if args.results_4d:
        data = json.loads(args.results_4d.read_text(encoding="utf-8"))
        ok, errs = validate_4d_results(data)
        print(json.dumps({"status": "PASSED" if ok else "FAILED", "errors": errs}, indent=2))
        return 0 if ok else 2

    if args.paired_json:
        data = json.loads(args.paired_json.read_text(encoding="utf-8"))
        rep = evaluate_paired_mcnemar(
            [bool(x) for x in data["gift"]],
            [bool(x) for x in data["rust"]],
            alpha=args.alpha,
        )
        print(json.dumps(rep.__dict__, indent=2))
        return 0

    parser.print_help()
    return 0


if __name__ == "__main__":
    sys.exit(main())
