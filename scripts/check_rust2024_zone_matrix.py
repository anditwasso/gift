#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Validate `spec/rust2024_zone_abc_matrix.json` structural integrity and verdicts.

Zero external dependencies (Python standard library only). Checks:
1. Required top-level metadata, status legend, zone definitions, and lint profiles.
2. Exact category/rule count consistency and unique category IDs, table numbers, and prefixes.
3. Rule ID uniqueness, valid category references, and prefix consistency.
4. Valid RFC-2119 verdict statuses across Zone A, Zone B, and Zone C (`status`, `c_safe`, `c_ffi`).
5. Referential integrity of `p0_adjudications[*].affected_rules`.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_MATRIX_PATH = ROOT / "spec/rust2024_zone_abc_matrix.json"

REQUIRED_TOP_KEYS = (
    "spec_version",
    "title",
    "rust_edition",
    "msrv",
    "normative_language",
    "rule_count",
    "category_count",
    "status_legend",
    "zone_definitions",
    "p0_adjudications",
    "lint_profiles",
    "categories",
    "rules",
)

EXPECTED_VERDICTS = frozenset({"ALLOW", "RESTRICT", "FORBID", "PERM_FORBID", "REQUIRED"})
EXPECTED_ZONES = ("zone_a", "zone_b", "zone_c_safe", "zone_c_ffi")
REQUIRED_RULE_KEYS = (
    "id",
    "category",
    "construct",
    "fls_reference",
    "zone_a",
    "zone_b",
    "zone_c",
    "enforcement",
    "rationale",
)


def validate_matrix(matrix_path: Path) -> tuple[list[str], dict[str, Any]]:
    """Validate the Rust 2024 Zone A/B/C matrix JSON and return `(errors, summary)`."""
    errors: list[str] = []
    if not matrix_path.is_file():
        return [f"matrix file not found: {matrix_path}"], {}

    try:
        data = json.loads(matrix_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        return [f"invalid JSON in {matrix_path}: {exc}"], {}

    if not isinstance(data, dict):
        return ["top-level JSON value must be an object"], {}

    for key in REQUIRED_TOP_KEYS:
        if key not in data:
            errors.append(f"missing required top-level key: {key}")

    if data.get("rust_edition") != "2024":
        errors.append(f"expected rust_edition '2024', got {data.get('rust_edition')!r}")

    legend = data.get("status_legend")
    if isinstance(legend, dict):
        legend_keys = set(legend.keys())
        if legend_keys != set(EXPECTED_VERDICTS):
            errors.append(
                f"status_legend keys {sorted(legend_keys)} do not match expected {sorted(EXPECTED_VERDICTS)}"
            )
    else:
        errors.append("status_legend must be an object")

    for section_name in ("zone_definitions", "lint_profiles"):
        section = data.get(section_name)
        if isinstance(section, dict):
            for zone in EXPECTED_ZONES:
                if zone not in section:
                    errors.append(f"{section_name} missing required zone key: {zone}")
        else:
            errors.append(f"{section_name} must be an object")

    categories = data.get("categories")
    category_map: dict[str, str] = {}
    seen_tables: set[int] = set()
    seen_prefixes: set[str] = set()
    if isinstance(categories, list):
        if data.get("category_count") != len(categories):
            errors.append(
                f"category_count ({data.get('category_count')}) != len(categories) ({len(categories)})"
            )
        for idx, cat in enumerate(categories):
            if not isinstance(cat, dict):
                errors.append(f"categories[{idx}] must be an object")
                continue
            cid = cat.get("id")
            prefix = cat.get("prefix")
            table_num = cat.get("table_number")
            if not isinstance(cid, str) or not cid.strip():
                errors.append(f"categories[{idx}] missing non-empty id")
            elif cid in category_map:
                errors.append(f"duplicate category id: {cid}")
            else:
                category_map[cid] = str(prefix or "")
            if not isinstance(prefix, str) or not prefix.strip():
                errors.append(f"categories[{idx}] missing non-empty prefix")
            elif prefix in seen_prefixes:
                errors.append(f"duplicate category prefix: {prefix}")
            else:
                seen_prefixes.add(prefix)
            if not isinstance(table_num, int):
                errors.append(f"categories[{idx}] table_number must be an integer")
            elif table_num in seen_tables:
                errors.append(f"duplicate category table_number: {table_num}")
            else:
                seen_tables.add(table_num)
    else:
        errors.append("categories must be a list")

    rules = data.get("rules")
    seen_rule_ids: set[str] = set()
    verdict_counts: dict[str, int] = {v: 0 for v in sorted(EXPECTED_VERDICTS)}

    def check_verdict(rule_id: str, field: str, value: Any) -> None:
        if value not in EXPECTED_VERDICTS:
            errors.append(f"rule {rule_id}: invalid {field} verdict {value!r}")
        else:
            verdict_counts[value] += 1

    if isinstance(rules, list):
        if data.get("rule_count") != len(rules):
            errors.append(
                f"rule_count ({data.get('rule_count')}) != len(rules) ({len(rules)})"
            )
        for idx, rule in enumerate(rules):
            if not isinstance(rule, dict):
                errors.append(f"rules[{idx}] must be an object")
                continue
            rid = rule.get("id")
            if not isinstance(rid, str) or not rid.strip():
                errors.append(f"rules[{idx}] missing non-empty id")
                continue
            if rid in seen_rule_ids:
                errors.append(f"duplicate rule id: {rid}")
            seen_rule_ids.add(rid)

            for req_key in REQUIRED_RULE_KEYS:
                if req_key not in rule:
                    errors.append(f"rule {rid}: missing required key '{req_key}'")

            for text_key in ("construct", "fls_reference", "rationale"):
                val = rule.get(text_key)
                if not isinstance(val, str) or not val.strip():
                    errors.append(f"rule {rid}: '{text_key}' must be a non-empty string")

            cat_id = rule.get("category")
            if cat_id not in category_map:
                errors.append(f"rule {rid}: unknown category {cat_id!r}")
            else:
                expected_prefix = category_map[cat_id]
                if expected_prefix and not rid.startswith(f"{expected_prefix}-"):
                    errors.append(
                        f"rule {rid}: id prefix does not match category '{cat_id}' prefix '{expected_prefix}-'"
                    )

            for zone_key in ("zone_a", "zone_b"):
                zobj = rule.get(zone_key)
                if not isinstance(zobj, dict):
                    errors.append(f"rule {rid}: {zone_key} must be an object")
                    continue
                check_verdict(rid, f"{zone_key}.status", zobj.get("status"))
                cond = zobj.get("condition")
                if not isinstance(cond, str) or not cond.strip():
                    errors.append(f"rule {rid}: {zone_key}.condition must be a non-empty string")

            zc = rule.get("zone_c")
            if not isinstance(zc, dict):
                errors.append(f"rule {rid}: zone_c must be an object")
            else:
                if "status" in zc:
                    check_verdict(rid, "zone_c.status", zc.get("status"))
                if "c_safe" in zc:
                    check_verdict(rid, "zone_c.c_safe", zc.get("c_safe"))
                if "c_ffi" in zc:
                    check_verdict(rid, "zone_c.c_ffi", zc.get("c_ffi"))
                if not any(k in zc for k in ("status", "c_safe", "c_ffi")):
                    errors.append(f"rule {rid}: zone_c must declare at least one verdict field")
                cond = zc.get("condition")
                if not isinstance(cond, str) or not cond.strip():
                    errors.append(f"rule {rid}: zone_c.condition must be a non-empty string")

            enf = rule.get("enforcement")
            if not isinstance(enf, dict) or not enf:
                errors.append(f"rule {rid}: enforcement must be a non-empty object")
    else:
        errors.append("rules must be a list")

    p0s = data.get("p0_adjudications")
    if isinstance(p0s, list):
        seen_p0: set[str] = set()
        for idx, item in enumerate(p0s):
            if not isinstance(item, dict):
                errors.append(f"p0_adjudications[{idx}] must be an object")
                continue
            pid = item.get("id")
            if not isinstance(pid, str) or not pid.strip():
                errors.append(f"p0_adjudications[{idx}] missing non-empty id")
            elif pid in seen_p0:
                errors.append(f"duplicate p0_adjudications id: {pid}")
            else:
                seen_p0.add(pid)
            affected = item.get("affected_rules")
            if not isinstance(affected, list) or not affected:
                errors.append(f"p0_adjudications[{pid}] affected_rules must be a non-empty list")
            else:
                for ref in affected:
                    if ref not in seen_rule_ids:
                        errors.append(
                            f"p0_adjudications[{pid}] references unknown rule id: {ref!r}"
                        )
    else:
        errors.append("p0_adjudications must be a list")

    summary = {
        "matrix_path": str(matrix_path),
        "spec_version": data.get("spec_version"),
        "rust_edition": data.get("rust_edition"),
        "categories": len(category_map),
        "rules": len(seen_rule_ids),
        "p0_adjudications": len(p0s) if isinstance(p0s, list) else 0,
        "verdict_counts": verdict_counts,
        "errors": len(errors),
    }
    return errors, summary


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Validate spec/rust2024_zone_abc_matrix.json integrity and verdicts."
    )
    parser.add_argument(
        "--matrix",
        type=Path,
        default=DEFAULT_MATRIX_PATH,
        help="Path to rust2024_zone_abc_matrix.json",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON validation report.",
    )
    args = parser.parse_args(argv)

    errors, summary = validate_matrix(args.matrix)
    if args.json:
        print(json.dumps({"ok": not errors, "summary": summary, "errors": errors}, indent=2))
    else:
        if errors:
            for err in errors:
                print(f"[FAIL] {err}", file=sys.stderr)
            print(
                f"FAIL: {len(errors)} error(s) in {args.matrix}",
                file=sys.stderr,
            )
        else:
            print(
                f"PASS: {summary['categories']} categories, {summary['rules']} unique rules, "
                f"{summary['p0_adjudications']} P0 adjudications verified in {args.matrix.name}"
            )
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
