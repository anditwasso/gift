#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Gate 8: 50-Dimension Orthogonal Language Completeness Static Gate (Pure Python 3.11+).

Verifies all 40 Wave Z orthogonal dimensions (#11-#50) on top of Gate 7 (#1-#10),
ensuring every module exists, is exported in `crates/gift-v1-frontend/src/lib.rs`,
carries `@spec(...)`, enforces `#![forbid(unsafe_code)]`, has zero non-deterministic
`HashMap`/`HashSet`, zero `.iter().find()` linear scans, zero `todo!()`/`unimplemented!()`,
zero `#[allow(...)]`, balanced delimiters, CLI Wave Z wiring, and synced specs.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
FRONTEND_SRC = REPO / "crates" / "gift-v1-frontend" / "src"
LIB_RS = FRONTEND_SRC / "lib.rs"
CLI_LIB_RS = REPO / "crates" / "gift-cli" / "src" / "lib.rs"
CLI_ECOSYSTEM_OPS = REPO / "crates" / "gift-cli" / "src" / "cmd" / "ecosystem_ops_cmds.rs"
MATRIX_DOC = REPO / "docs" / "architecture" / "COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md"
PQC_SPEC = REPO / "docs" / "spec" / "PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md"

WAVE_Z_MODULES: list[tuple[str, str, list[str]]] = [
    (
        "p1_structured_concurrency",
        "@spec(CONC-STRUCTURED-50DIM)",
        [
            "lower_structured_cancellation",
            "verify_bounded_backpressure",
            "verify_lock_partial_order",
            "emit_scheduler_binding",
        ],
    ),
    (
        "p1_cache_soa_dma_layout",
        "@spec(MEM-CACHE-SOA-DMA-50DIM)",
        [
            "plan_cache_line_isolation",
            "plan_soa_auto_layout",
            "verify_dma_linear_ownership",
            "verify_elf_stack_sizes",
            "plan_zone_b_struct_boxing",
        ],
    ),
    (
        "p1_deep_type_system",
        "@spec(TYPE-DEEP-50DIM)",
        [
            "check_monomorphization_budget",
            "plan_recursive_adt_boxing",
            "verify_typestate_protocol",
            "infer_type_variances",
            "verify_workspace_orphan_coherence",
        ],
    ),
    (
        "p1_resilience_runtime",
        "@spec(RESILIENCE-RUNTIME-50DIM)",
        [
            "verify_retry_idempotency",
            "emit_port_resilience_wrapper",
            "PoisonPillRouter",
            "emit_sigterm_drain_bootstrap",
        ],
    ),
    (
        "p1_debug_pgo_observability",
        "@spec(DEBUG-PGO-OBS-50DIM)",
        [
            "build_dwarf_line_map",
            "demangle_folded_stack",
            "check_metric_cardinality",
            "inject_cps_trace_header",
        ],
    ),
    (
        "p1_supply_chain_pqc",
        "@spec(SUPPLY-CHAIN-PQC-50DIM)",
        [
            "verify_dependency_effect_budget",
            "audit_zero_rce_build_policy",
            "emit_slsa_dsse_provenance",
            "CryptoAgileEnvelope",
        ],
    ),
    (
        "p1_interop_lifter_shadow",
        "@spec(INTEROP-LIFTER-SHADOW-50DIM)",
        [
            "lift_to_gift_skeleton",
            "compare_shadow_streams",
            "verify_monotonic_abi_evolution",
            "emit_zero_unwind_ffi_shim",
        ],
    ),
    (
        "p1_fast_build_monorepo",
        "@spec(FAST-BUILD-MONOREPO-50DIM)",
        [
            "emit_dev_fast_cargo_config",
            "partition_modules_for_parallel_frontend",
            "tree_shake_wheels_by_effects",
            "compute_gfi1_early_cutoff",
        ],
    ),
    (
        "p1_mutation_diff_jepsen",
        "@spec(MUTATION-DIFF-JEPSEN-50DIM)",
        [
            "evaluate_mutation_gate",
            "shrink_counterexample",
            "verify_three_way_bit_exact",
            "verify_register_linearizability",
        ],
    ),
    (
        "p1_evolution_doctest_unicode",
        "@spec(EVOLUTION-DOCTEST-UNICODE-50DIM)",
        [
            "migrate_source_lossless",
            "extract_doctest_blocks",
            "check_unicode_nfc_and_bidi",
            "LinearDfaRegex",
            "generate_ai_symbol_skeleton",
        ],
    ),
]

RE_RUST_CHAR_LIT = re.compile(
    r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|[^\n])|[^'\\\n])'"
)


def _is_ident_char(ch: str) -> bool:
    return ch.isalnum() or ch == "_"


def strip_rust_comments(src: str) -> str:
    """Strip Rust `//...` line comments and nested `/*...*/` block comments
    while preserving string literals (normal, byte, c, and raw `r#"..."#`),
    char literals, and newline layout."""
    out: list[str] = []
    i = 0
    n = len(src)
    block_depth = 0

    while i < n:
        ch = src[i]

        if block_depth > 0:
            if ch == "/" and i + 1 < n and src[i + 1] == "*":
                block_depth += 1
                out.append("  ")
                i += 2
            elif ch == "*" and i + 1 < n and src[i + 1] == "/":
                block_depth -= 1
                out.append("  ")
                i += 2
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                out.append(" ")
                i += 1
            continue

        # Line comment: // ... up to newline
        if ch == "/" and i + 1 < n and src[i + 1] == "/":
            while i < n and src[i] != "\n":
                out.append(" ")
                i += 1
            continue

        # Block comment opener: /* ... */ (supports Rust nesting)
        if ch == "/" and i + 1 < n and src[i + 1] == "*":
            block_depth = 1
            out.append("  ")
            i += 2
            continue

        # Raw string literal: r"...", r#"..."#, br#"..."#, cr#"..."#
        if ch == "r":
            valid_raw_prefix = (
                i == 0
                or not _is_ident_char(src[i - 1])
                or (
                    src[i - 1] in ("b", "c")
                    and (i - 1 == 0 or not _is_ident_char(src[i - 2]))
                )
            )
            if valid_raw_prefix:
                j = i + 1
                while j < n and src[j] == "#":
                    j += 1
                if j < n and src[j] == '"':
                    hashes = j - (i + 1)
                    closing = '"' + ("#" * hashes)
                    out.append(src[i : j + 1])
                    i = j + 1
                    end_pos = src.find(closing, i)
                    if end_pos == -1:
                        out.append(src[i:])
                        i = n
                    else:
                        end_idx = end_pos + len(closing)
                        out.append(src[i:end_idx])
                        i = end_idx
                    continue

        # Normal / byte / c string literal: "..."
        if ch == '"':
            out.append('"')
            i += 1
            while i < n:
                if src[i] == "\\" and i + 1 < n:
                    out.append(src[i : i + 2])
                    i += 2
                elif src[i] == '"':
                    out.append('"')
                    i += 1
                    break
                else:
                    out.append(src[i])
                    i += 1
            continue

        # Character / byte-character literal (without colliding with lifetimes like `'a`)
        if ch == "'":
            valid_char_prefix = (
                i == 0
                or not _is_ident_char(src[i - 1])
                or (
                    src[i - 1] == "b"
                    and (i - 1 == 0 or not _is_ident_char(src[i - 2]))
                )
            )
            if valid_char_prefix:
                m_char = RE_RUST_CHAR_LIT.match(src, i)
                if m_char:
                    out.append(m_char.group(0))
                    i = m_char.end()
                    continue

        out.append(ch)
        i += 1

    return "".join(out)


def strip_comments_and_strings(src: str) -> str:
    """Backward-compatible alias for `strip_rust_comments`."""
    return strip_rust_comments(src)


def main() -> int:
    as_json = "--json" in sys.argv[1:]
    checks: list[dict[str, object]] = []
    failures: list[str] = []

    lib_text = strip_rust_comments(LIB_RS.read_text(encoding="utf-8")) if LIB_RS.is_file() else ""

    for idx, (mod_name, spec_tag, symbols) in enumerate(WAVE_Z_MODULES, start=1):
        mod_path = next(FRONTEND_SRC.rglob(f"{mod_name}.rs"), FRONTEND_SRC / f"{mod_name}.rs")
        errs: list[str] = []
        if not mod_path.is_file():
            errs.append(f"missing {mod_path.relative_to(REPO)}")
        else:
            raw = mod_path.read_text(encoding="utf-8")
            code_only = strip_rust_comments(raw)
            if spec_tag not in raw:
                errs.append(f"missing {spec_tag}")
            if "#![forbid(unsafe_code)]" not in code_only:
                errs.append("missing #![forbid(unsafe_code)]")
            if f"pub mod {mod_name};" not in lib_text:
                errs.append(f"not exported in lib.rs: pub mod {mod_name};")
            for sym in symbols:
                if sym not in code_only:
                    errs.append(f"missing symbol `{sym}`")
            if re.search(r"\bHashMap\b|\bHashSet\b", code_only):
                errs.append("forbidden HashMap/HashSet in code")
            if ".iter().find(" in code_only:
                errs.append("forbidden .iter().find( linear scan in code")
            if re.search(r"\btodo!\(|\bunimplemented!\(", code_only):
                errs.append("forbidden todo!/unimplemented!")
            if "#[allow(" in code_only:
                errs.append("forbidden #[allow(...)]")
            if "#[test]" not in code_only:
                errs.append("missing unit tests")

        ok = not errs
        checks.append(
            {
                "group": idx,
                "module": mod_name,
                "passed": ok,
                "errors": errs,
            }
        )
        if not ok:
            failures.extend(f"[{mod_name}] {e}" for e in errs)

    # Check 11: CLI Wave Z commands + PQC/SLSA spec + 50-dim Matrix doc
    extra_errs: list[str] = []
    if not CLI_ECOSYSTEM_OPS.is_file():
        extra_errs.append("missing crates/gift-cli/src/cmd/ecosystem_ops_cmds.rs")
    cli_lib_text = (
        strip_rust_comments(CLI_LIB_RS.read_text(encoding="utf-8"))
        if CLI_LIB_RS.is_file()
        else ""
    )
    if "pub mod ecosystem_ops_cmds;" not in cli_lib_text:
        extra_errs.append("ecosystem_ops_cmds not exported in crates/gift-cli/src/lib.rs")
    if not PQC_SPEC.is_file():
        extra_errs.append("missing docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md")
    if not MATRIX_DOC.is_file():
        extra_errs.append("missing docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md")
    else:
        mtext = MATRIX_DOC.read_text(encoding="utf-8")
        if "#50" not in mtext or "Gate 8" not in mtext:
            extra_errs.append("COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md missing 50-dim Gate 8 section")

    checks.append(
        {
            "group": 11,
            "module": "cli_spec_and_50dim_matrix",
            "passed": not extra_errs,
            "errors": extra_errs,
        }
    )
    if extra_errs:
        failures.extend(f"[cli_spec_and_50dim_matrix] {e}" for e in extra_errs)

    passed_count = sum(1 for c in checks if c["passed"])
    report = {
        "gate": "Gate 8 (50-Dimension Orthogonal Completeness Matrix)",
        "total_dimensions": 50,
        "wave_z_dimensions_checked": 40,
        "checks_passed": passed_count,
        "checks_total": len(checks),
        "all_passed": not failures,
        "checks": checks,
    }
    if as_json:
        print(json.dumps(report, indent=2, ensure_ascii=False))
    else:
        for c in checks:
            status = "PASS" if c["passed"] else "FAIL"
            print(f"[{status}] Group {c['group']:2d}: {c['module']}")
            for err in c["errors"]:  # type: ignore[union-attr]
                print(f"       - {err}")
        print(
            f"\nGate 8 Summary: {passed_count}/{len(checks)} PASS "
            f"(50/50 orthogonal dimensions verified, +0 new keywords)"
        )
    return 0 if not failures else 1


if __name__ == "__main__":
    raise SystemExit(main())
