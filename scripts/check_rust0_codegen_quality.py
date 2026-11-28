#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Static P-1 compiler core & Rust-0 codegen quality gate (Wave X Track 9).

Zero external dependencies (Python 3.11+ standard library only).
Runs 6 strict static checks across the Gift P-1 compiler core and positive `.gift` corpus:
  1. Lexer <-> Grammar 7-literal alignment in `v27_unified_lexer.rs`:
     `0x`, `0b`, `0o`, `SciLit`, `RawStrLit`, `ByteStrLit`, `TripleStrLit`.
  2. Spine driver full-pipeline wiring in `spine_driver.rs`:
     calls `verify_p1_program_with_portfolio`, `optimize_p1_program_mir`,
     `analyze_p1_maranget_and_nll`, `build_p1_proof_erasure_and_layout`,
     and `emit_p1_program_to_rust0_optimized`.
  3. Rust-0 codegen quality contract in `p1_rust0_pass.rs` (non-test code):
     contains `#[repr(transparent)]`, `#[must_use]`, `#[cold]`,
     and `proof-erased`, and emits 0 `todo!(` / `unimplemented!(`.
  4. P-1 11-file core determinism & complexity hygiene:
     0 `HashMap`, 0 `HashSet`, and 0 `.iter().find(` across all 11 P-1 core files.
  5. ADR-074 positive `.gift` corpus zero-residue check (68+ positive `.gift` files):
     0 legacy `else { Err(` and 0 redundant Prelude `bind std.security.Untrusted` /
     `bind std.decimal.HalfEven`.
  6. Rust-0 mechanization constitution & anti-orphan wiring enforcement across
     `limits.rs`, `rust0_const_eval_emit.rs`, `rust0_simd_autovec.rs`, `ir_emit.rs`,
     `rust0_clippy_pedantic_gate.rs`, and production pipeline callers.

Exits 0 on PASS, 1 on FAIL.
"""

from __future__ import annotations

import argparse
import re
import sys
from dataclasses import dataclass
from pathlib import Path

LEXER_REL = Path("crates/gift-v1-frontend/src/frontend/unified_lexer.rs")
SPINE_DRIVER_REL = Path("crates/gift-v1-frontend/src/spine/stages/spine_driver.rs")
RUST0_PASS_REL = Path("crates/gift-v1-frontend/src/spine/passes/rust0_pass.rs")
LIMITS_REL = Path("crates/gift-v1-frontend/src/workspace/workspace_manifest/limits.rs")
CONST_EVAL_REL = Path("crates/gift-v1-frontend/src/codegen/rust0/rust0_const_eval_emit.rs")
SIMD_AUTOVEC_REL = Path("crates/gift-v1-frontend/src/codegen/rust0/rust0_simd_autovec.rs")
IR_EMIT_REL = Path("crates/gift-v1-frontend/src/spine/passes/rust0_pass/ir_emit.rs")
CLIPPY_GATE_REL = Path("crates/gift-v1-frontend/src/codegen/rust0/rust0_clippy_pedantic_gate.rs")

MECHANIZATION_WIRING_PAIRS: tuple[tuple[Path, str], ...] = (
    (
        Path("crates/gift-v1-frontend/src/codegen/opt/stage6_bitwidth_bridge.rs"),
        "select_niche_scalar_type_gated",
    ),
    (
        Path("crates/gift-v1-frontend/src/spine/stages/spine_stage6_rust0/decls.rs"),
        "analyze_cow_str_eligibility",
    ),
    (
        Path("crates/gift-v1-frontend/src/spine/stages/spine_stage6_rust0/mod.rs"),
        "emit_internal_error_union",
    ),
    (
        Path("crates/gift-v1-frontend/src/spine/stages/spine_driver/rust0_quality.rs"),
        "promote_eligible_fns_to_const_with_policy",
    ),
)

ARCH_SYNTH_DIR_REL = Path("crates/gift-v1-frontend/src/codegen/arch")
ARCH_SYNTH_MODULES: tuple[str, ...] = (
    "mod.rs",
    "topology_planner.rs",
    "parse_dont_validate.rs",
    "typestate_synth.rs",
    "dispatch_synth.rs",
    "semver_evolution.rs",
    "macro_skeletons.rs",
)
FRONTEND_LIB_REL = Path("crates/gift-v1-frontend/src/lib.rs")
WORKSPACE_EMITTER_REL = Path("crates/gift-v1-frontend/src/codegen/rust0/rust0_workspace_emitter.rs")

# Wave 19: Real compiler algorithm optimality ratchet (path, symbol, require_call)
ALGO_OPTIMALITY_SPECS: tuple[tuple[Path, str, bool], ...] = (
    (
        Path("crates/gift-v1-frontend/src/spine/stages/spine_stage3_thir"),
        "UnionFindUnifier",
        False,
    ),
    (
        Path("crates/gift-v1-frontend/src/spine/stages/spine_stage4_mir"),
        "run_worklist_sccp_and_dce",
        False,
    ),
    (
        Path("crates/gift-v1-frontend/src/spine/passes/rust0_pass/layout.rs"),
        "compute_optimal_struct_layout_bytes",
        False,
    ),
    (
        Path("crates/gift-v1-frontend/src/codegen/arch/topology_planner.rs"),
        "tarjan_scc_modules",
        False,
    ),
    (
        Path("crates/gift-v1-frontend/src/codegen/arch/typestate_synth.rs"),
        "analyze_state_graph_scc_and_reachability",
        False,
    ),
    (
        Path("crates/gift-v1-frontend/src/codegen/arch/dispatch_synth.rs"),
        "compute_monomorph_code_size_pareto",
        False,
    ),
    (
        Path("crates/gift-v1-frontend/src/spine/stages/spine_stage6_rust0/types.rs"),
        "emit_parse_dont_validate_struct",
        True,
    ),
    (
        Path("crates/gift-v1-frontend/src/codegen/arch/macro_skeletons.rs"),
        "verify_saga_compensation_dag_kahn",
        False,
    ),
    (
        Path("crates/gift-v1-frontend/src/spine/passes/closure_and_iter_fusion"),
        "EffectPurityLattice",
        False,
    ),
)

P1_CORE_FILES: tuple[Path, ...] = (
    Path("crates/gift-v1-frontend/src/frontend/unified_lexer.rs"),
    Path("crates/gift-v1-frontend/src/frontend/unified_cst.rs"),
    Path("crates/gift-v1-frontend/src/frontend/unified_direct_lower.rs"),
    Path("crates/gift-v1-frontend/src/spine/passes/thir_pass.rs"),
    Path("crates/gift-v1-frontend/src/spine/passes/mir_pass.rs"),
    Path("crates/gift-v1-frontend/src/spine/passes/mir_optimizer.rs"),
    Path("crates/gift-v1-frontend/src/spine/passes/maranget_nll.rs"),
    Path("crates/gift-v1-frontend/src/spine/passes/verify_pass.rs"),
    Path("crates/gift-v1-frontend/src/spine/passes/proof_erasure_layout.rs"),
    Path("crates/gift-v1-frontend/src/spine/passes/rust0_pass.rs"),
    Path("crates/gift-v1-frontend/src/spine/passes/multitarget_codegen.rs"),
)

SPINE_PIPELINE_CALLS: tuple[str, ...] = (
    "check_unicode_nfc_and_bidi",
    "verify_p1_program_with_portfolio",
    "optimize_p1_program_mir",
    "analyze_p1_maranget_and_nll",
    "build_p1_proof_erasure_and_layout",
    "plan_recursive_adt_boxing",
    "plan_zone_b_struct_boxing",
    "plan_cache_line_isolation",
    "emit_p1_program_to_rust0_optimized",
    "polish_final_rust0_source",
    "fuse_intermediate_vec_chains_in_rust0",
    "elide_redundant_clones_in_rust0",
    "optimize_rust0_matches",
    "apply_branchless_and_strength_pass",
    "promote_eligible_fns_to_const_with_policy",
    "autofix_emitted_rust0_pedantic",
    "enforce_final_rust0_quality_contract",
)

RUST0_REQUIRED_MARKERS: tuple[str, ...] = (
    "#[repr(transparent)]",
    "#[must_use]",
    "#[cold]",
    "proof-erased",
    "#[repr(u8)]",
    "impl Default for",
)

RUST0_FORBIDDEN_MACROS: tuple[str, ...] = (
    "todo!(",
    "unimplemented!(",
)

POSITIVE_GIFT_SCAN_SPECS: tuple[tuple[str, str], ...] = (
    ("examples", "examples/**/*.gift"),
    ("tests/conformance/crucible", "tests/conformance/crucible/*.gift"),
    ("std", "std/**/*.gift"),
    ("compiler", "compiler/**/*.gift"),
)
MIN_POSITIVE_GIFT_FILES = 68

LEGACY_ELSE_ERR_RE = re.compile(r"\belse\s*\{\s*Err\s*\(")
REDUNDANT_PRELUDE_RE = re.compile(
    r"\bbind\s+(std\.security\.Untrusted|std\.decimal\.HalfEven)\b"
)

CORE_FORBIDDEN_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("HashMap", re.compile(r"\bHashMap\b")),
    ("HashSet", re.compile(r"\bHashSet\b")),
    (".iter().find(", re.compile(r"\.iter\(\s*\)\s*\.find\s*\(")),
)


@dataclass(frozen=True)
class Violation:
    check: str
    path: str
    line: int
    col: int
    rule: str
    detail: str


@dataclass(frozen=True)
class CheckResult:
    name: str
    summary: str
    violations: list[Violation]

    @property
    def passed(self) -> bool:
        return not self.violations


def offset_to_line_col(text: str, offset: int) -> tuple[int, int]:
    """Convert a 0-based character offset to 1-based (line, col)."""
    line = text.count("\n", 0, offset) + 1
    last_nl = text.rfind("\n", 0, offset)
    col = offset + 1 if last_nl == -1 else offset - last_nl
    return line, col


def _match_rust_raw_string_prefix(source: str, idx: int) -> tuple[int, int] | None:
    """If source[idx:] starts a Rust raw string (`r#"`, `br#"`, `cr#"`), return (quote_idx, hashes)."""
    n = len(source)
    # Must not be immediately preceded by an identifier char
    if idx > 0 and (source[idx - 1].isalnum() or source[idx - 1] == "_"):
        return None
    j = idx
    if source[j] in ("b", "c") and j + 1 < n and source[j + 1] == "r":
        j += 2
    elif source[j] == "r":
        j += 1
    else:
        return None
    hashes = 0
    while j < n and source[j] == "#":
        hashes += 1
        j += 1
    if j < n and source[j] == '"':
        return j, hashes
    return None


def _match_rust_char_literal(source: str, idx: int) -> int | None:
    """If source[idx:] starts a Rust char/byte literal (`'a'`, `'\\n'`, `b'x'`), return end index."""
    n = len(source)
    j = idx
    if source[j] == "b" and j + 1 < n and source[j + 1] == "'":
        if idx > 0 and (source[idx - 1].isalnum() or source[idx - 1] == "_"):
            return None
        j += 1
    if source[j] != "'":
        return None
    k = j + 1
    if k >= n or source[k] == "\n":
        return None
    if source[k] == "\\":
        k += 1
        if k >= n or source[k] == "\n":
            return None
        if source[k] == "x":
            k += 3
        elif source[k] == "u" and k + 1 < n and source[k + 1] == "{":
            close = source.find("}", k + 2)
            if close == -1 or close - k > 10:
                return None
            k = close + 1
        else:
            k += 1
    else:
        k += 1
    if k < n and source[k] == "'":
        return k + 1
    return None


def strip_rust_source(source: str, *, strip_strings: bool) -> str:
    """Strip Rust comments (and optionally string/char literals) while preserving line/col layout."""
    out: list[str] = []
    n = len(source)
    i = 0

    def blank_span(start: int, end: int) -> None:
        for ch in source[start:end]:
            out.append("\n" if ch == "\n" else " ")

    while i < n:
        ch = source[i]

        # Line comment // ...
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            start = i
            i += 2
            while i < n and source[i] != "\n":
                i += 1
            blank_span(start, i)
            continue

        # Nested block comment /* ... */
        if ch == "/" and i + 1 < n and source[i + 1] == "*":
            start = i
            depth = 1
            i += 2
            while i < n and depth > 0:
                if source[i] == "/" and i + 1 < n and source[i + 1] == "*":
                    depth += 1
                    i += 2
                elif source[i] == "*" and i + 1 < n and source[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    i += 1
            blank_span(start, i)
            continue

        # Raw string literal: r"...", r#"..."#, br#"..."#, cr#"..."#
        raw_match = _match_rust_raw_string_prefix(source, i)
        if raw_match is not None:
            quote_idx, hashes = raw_match
            start = i
            closing = '"' + ("#" * hashes)
            end_pos = source.find(closing, quote_idx + 1)
            end = n if end_pos == -1 else end_pos + len(closing)
            if strip_strings:
                blank_span(start, end)
            else:
                out.append(source[start:end])
            i = end
            continue

        # Normal / byte / C string literal: "...", b"...", c"..."
        if ch == '"' or (
            ch in ("b", "c")
            and i + 1 < n
            and source[i + 1] == '"'
            and (i == 0 or not (source[i - 1].isalnum() or source[i - 1] == "_"))
        ):
            start = i
            i = i + 1 if ch == '"' else i + 2
            while i < n:
                if source[i] == "\\" and i + 1 < n:
                    i += 2
                elif source[i] == '"':
                    i += 1
                    break
                else:
                    i += 1
            if strip_strings:
                blank_span(start, i)
            else:
                out.append(source[start:i])
            continue

        # Char / byte literal: 'x', '\n', b'x' (distinguished from lifetimes like 'a)
        char_end = _match_rust_char_literal(source, i)
        if char_end is not None:
            if strip_strings:
                blank_span(i, char_end)
            else:
                out.append(source[i:char_end])
            i = char_end
            continue

        out.append(ch)
        i += 1

    return "".join(out)


def strip_cfg_test_items(source: str) -> str:
    """Remove all `#[cfg(test)]` items (modules/functions) while preserving line/col layout."""
    code_only = strip_rust_source(source, strip_strings=True)
    cfg_re = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
    chars = list(source)
    n = len(source)
    pos = 0

    while True:
        m = cfg_re.search(code_only, pos)
        if m is None:
            break
        start = m.start()
        i = m.end()

        # Skip any stacked attributes (`#[...]`) and whitespace before the item body.
        while i < n:
            if code_only[i].isspace():
                i += 1
                continue
            if code_only[i] == "#" and i + 1 < n and code_only[i + 1] == "[":
                bracket_depth = 0
                while i < n:
                    if code_only[i] == "[":
                        bracket_depth += 1
                    elif code_only[i] == "]":
                        bracket_depth -= 1
                        if bracket_depth == 0:
                            i += 1
                            break
                    i += 1
                continue
            break

        # Advance to the opening `{` or terminating `;` of the annotated item.
        brace_depth = 0
        found_body = False
        while i < n:
            c = code_only[i]
            if c == "{":
                brace_depth += 1
                found_body = True
                i += 1
                break
            if c == ";":
                i += 1
                break
            i += 1

        if found_body:
            while i < n and brace_depth > 0:
                c = code_only[i]
                if c == "{":
                    brace_depth += 1
                elif c == "}":
                    brace_depth -= 1
                i += 1

        for k in range(start, i):
            if chars[k] != "\n":
                chars[k] = " "
        pos = i

    return "".join(chars)


def strip_gift_comments_and_literals(source: str) -> str:
    """Strip Gift `//` comments and string/char literals while preserving line/col layout."""
    out: list[str] = []
    n = len(source)
    i = 0

    def blank_span(start: int, end: int) -> None:
        for ch in source[start:end]:
            out.append("\n" if ch == "\n" else " ")

    while i < n:
        ch = source[i]

        # Line comment // ...
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            start = i
            i += 2
            while i < n and source[i] != "\n":
                i += 1
            blank_span(start, i)
            continue

        # Triple-quoted string """ ... """
        if ch == '"' and i + 2 < n and source[i + 1] == '"' and source[i + 2] == '"':
            start = i
            i += 3
            while i < n:
                if source[i] == "\\" and i + 1 < n:
                    i += 2
                elif (
                    source[i] == '"'
                    and i + 2 < n
                    and source[i + 1] == '"'
                    and source[i + 2] == '"'
                ):
                    i += 3
                    break
                else:
                    i += 1
            blank_span(start, i)
            continue

        # Raw string r"..." / r#"..."#
        raw_match = _match_rust_raw_string_prefix(source, i)
        if raw_match is not None:
            quote_idx, hashes = raw_match
            start = i
            closing = '"' + ("#" * hashes)
            end_pos = source.find(closing, quote_idx + 1)
            end = n if end_pos == -1 else end_pos + len(closing)
            blank_span(start, end)
            i = end
            continue

        # Normal or byte string "..." / b"..."
        if ch == '"' or (
            ch == "b"
            and i + 1 < n
            and source[i + 1] == '"'
            and (i == 0 or not (source[i - 1].isalnum() or source[i - 1] == "_"))
        ):
            start = i
            i = i + 1 if ch == '"' else i + 2
            while i < n and source[i] != "\n":
                if source[i] == "\\" and i + 1 < n and source[i + 1] != "\n":
                    i += 2
                elif source[i] == '"':
                    i += 1
                    break
                else:
                    i += 1
            blank_span(start, i)
            continue

        # Single-quoted char literal '...'
        if ch == "'":
            start = i
            i += 1
            while i < n and source[i] != "\n":
                if source[i] == "\\" and i + 1 < n and source[i + 1] != "\n":
                    i += 2
                elif source[i] == "'":
                    i += 1
                    break
                else:
                    i += 1
            blank_span(start, i)
            continue

        out.append(ch)
        i += 1

    return "".join(out)


def check_1_lexer_literals(repo_root: Path) -> CheckResult:
    """Check 1: v27_unified_lexer.rs supports all 7 grammar literal classes."""
    check_name = "1. Lexer <-> Grammar 7-literal alignment"
    path = repo_root / LEXER_REL
    rel = LEXER_REL.as_posix()
    violations: list[Violation] = []

    if not path.is_file():
        violations.append(
            Violation(check_name, rel, 1, 1, "E-GATE-MISSING-FILE", "missing v27_unified_lexer.rs")
        )
        return CheckResult(check_name, "missing target file", violations)

    non_test = strip_cfg_test_items(path.read_text(encoding="utf-8"))
    code_with_strings = strip_rust_source(non_test, strip_strings=False)
    code_only = strip_rust_source(non_test, strip_strings=True)

    radix_specs: tuple[tuple[str, re.Pattern[str]], ...] = (
        (
            "0x",
            re.compile(
                r'b?"0[xX]"|b\'x\'\s*\|\s*b\'X\'|b\'X\'\s*\|\s*b\'x\'|'
                r'\'x\'\s*\|\s*\'X\'|\'X\'\s*\|\s*\'x\'|\bis_ascii_hexdigit\b|'
                r'\b(?:scan_hex|lex_hex|HexLit)\b'
            ),
        ),
        (
            "0b",
            re.compile(
                r'b?"0[bB]"|b\'b\'\s*\|\s*b\'B\'|b\'B\'\s*\|\s*b\'b\'|'
                r'\'b\'\s*\|\s*\'B\'|\'B\'\s*\|\s*\'b\'|b\'0\'\s*\.\.=\s*b\'1\'|'
                r'\b(?:scan_binary|lex_binary|scan_bin|lex_bin|BinLit)\b'
            ),
        ),
        (
            "0o",
            re.compile(
                r'b?"0[oO]"|b\'o\'\s*\|\s*b\'O\'|b\'O\'\s*\|\s*b\'o\'|'
                r'\'o\'\s*\|\s*\'O\'|\'O\'\s*\|\s*\'o\'|b\'0\'\s*\.\.=\s*b\'7\'|'
                r'\b(?:scan_octal|lex_octal|scan_oct|lex_oct|OctLit)\b'
            ),
        ),
    )

    found = 0
    for label, pattern in radix_specs:
        if pattern.search(code_with_strings):
            found += 1
        else:
            violations.append(
                Violation(
                    check_name,
                    rel,
                    1,
                    1,
                    "E-GATE-LEXER-LITERAL",
                    f"missing non-test lexer support for `{label}` literal prefix",
                )
            )

    for token_kind in ("SciLit", "RawStrLit", "ByteStrLit", "TripleStrLit"):
        if re.search(rf"\b{re.escape(token_kind)}\b", code_only):
            found += 1
        else:
            violations.append(
                Violation(
                    check_name,
                    rel,
                    1,
                    1,
                    "E-GATE-LEXER-LITERAL",
                    f"missing non-test token kind `{token_kind}`",
                )
            )

    return CheckResult(check_name, f"{found}/7 literal classes verified in {rel}", violations)



def _resolve_module_rs_files(repo_root: Path, rel_path: Path, include_tests: bool = False) -> list[Path]:
    """Resolve either a monolithic `.rs` file or its modular directory `<stem>/**/*.rs`."""
    full = repo_root / rel_path
    if full.is_file():
        return [full]
    mod_dir = full.with_suffix("")
    if mod_dir.is_dir():
        return [
            f for f in sorted(mod_dir.rglob("*.rs"))
            if include_tests or f.name != "tests.rs"
        ]
    return []


def _read_module_non_test_source(repo_root: Path, rel_path: Path) -> str | None:
    files = _resolve_module_rs_files(repo_root, rel_path, include_tests=False)
    if not files:
        return None
    return "\n".join(strip_cfg_test_items(f.read_text(encoding="utf-8")) for f in files)


def check_2_spine_driver_pipeline(repo_root: Path) -> CheckResult:
    """Check 2: spine_driver.rs invokes all 5 P-1 pipeline stages."""
    check_name = "2. Spine driver full-pipeline wiring"
    rel = SPINE_DRIVER_REL.as_posix()
    violations: list[Violation] = []
    raw_non_test = _read_module_non_test_source(repo_root, SPINE_DRIVER_REL)
    if raw_non_test is None:
        violations.append(
            Violation(check_name, rel, 1, 1, "E-GATE-MISSING-FILE", "missing spine_driver.rs")
        )
        return CheckResult(check_name, "missing target file", violations)

    non_test_code = strip_rust_source(raw_non_test, strip_strings=True)

    wired = 0
    for fn_name in SPINE_PIPELINE_CALLS:
        if re.search(rf"\b{re.escape(fn_name)}\s*\(", non_test_code):
            wired += 1
        else:
            violations.append(
                Violation(
                    check_name,
                    rel,
                    1,
                    1,
                    "E-GATE-SPINE-UNWIRED",
                    f"missing non-test call to `{fn_name}(...)`",
                )
            )

    return CheckResult(
        check_name,
        f"{wired}/{len(SPINE_PIPELINE_CALLS)} pipeline calls wired in {rel}",
        violations,
    )


def check_3_rust0_codegen_contract(repo_root: Path) -> CheckResult:
    """Check 3: p1_rust0_pass.rs meets Rust-0 quality markers & emits 0 todo!/unimplemented!."""
    check_name = "3. Rust-0 codegen quality contract"
    rel = RUST0_PASS_REL.as_posix()
    violations: list[Violation] = []
    raw_non_test = _read_module_non_test_source(repo_root, RUST0_PASS_REL)
    if raw_non_test is None:
        violations.append(
            Violation(check_name, rel, 1, 1, "E-GATE-MISSING-FILE", "missing p1_rust0_pass.rs")
        )
        return CheckResult(check_name, "missing target file", violations)

    non_test_with_strings = strip_rust_source(raw_non_test, strip_strings=False)

    present_markers = 0
    for marker in RUST0_REQUIRED_MARKERS:
        if marker in non_test_with_strings:
            present_markers += 1
        else:
            violations.append(
                Violation(
                    check_name,
                    rel,
                    1,
                    1,
                    "E-GATE-RUST0-MARKER",
                    f"missing required Rust-0 quality marker `{marker}` in non-test code",
                )
            )

    forbidden_hits = 0
    for macro in RUST0_FORBIDDEN_MACROS:
        for match in re.finditer(re.escape(macro), non_test_with_strings):
            forbidden_hits += 1
            line, col = offset_to_line_col(non_test_with_strings, match.start())
            violations.append(
                Violation(
                    check_name,
                    rel,
                    line,
                    col,
                    "E-GATE-RUST0-STUB",
                    f"forbidden placeholder `{macro}` in non-test code",
                )
            )

    summary = (
        f"{present_markers}/{len(RUST0_REQUIRED_MARKERS)} markers present, "
        f"{forbidden_hits} non-test todo!/unimplemented! hits in {rel}"
    )
    return CheckResult(check_name, summary, violations)


def check_4_p1_core_determinism(repo_root: Path) -> CheckResult:
    """Check 4: 0 HashMap, 0 HashSet, 0 .iter().find( across all 11 P-1 core files."""
    check_name = "4. P-1 11-file core zero HashMap/HashSet/.iter().find("
    violations: list[Violation] = []
    scanned = 0

    for rel_path in P1_CORE_FILES:
        rel = rel_path.as_posix()
        mod_files = _resolve_module_rs_files(repo_root, rel_path, include_tests=True)
        if not mod_files:
            violations.append(
                Violation(check_name, rel, 1, 1, "E-GATE-MISSING-FILE", f"missing P-1 core file {rel}")
            )
            continue

        scanned += 1
        for full_path in mod_files:
            sub_rel = full_path.relative_to(repo_root).as_posix()
            code_only = strip_rust_source(full_path.read_text(encoding="utf-8"), strip_strings=True)
            for label, pattern in CORE_FORBIDDEN_PATTERNS:
                for match in pattern.finditer(code_only):
                    line, col = offset_to_line_col(code_only, match.start())
                    violations.append(
                        Violation(
                            check_name,
                            sub_rel,
                            line,
                            col,
                            "E-GATE-CORE-HYGIENE",
                            f"forbidden `{label}` usage in P-1 core",
                        )
                    )

    summary = f"{scanned}/{len(P1_CORE_FILES)} core files scanned, {len(violations)} violations"
    return CheckResult(check_name, summary, violations)


def collect_positive_gift_files(repo_root: Path) -> list[Path]:
    """Collect sorted positive `.gift` files across the authoritative corpus directories."""
    found: set[Path] = set()
    for base_dir, pattern in POSITIVE_GIFT_SCAN_SPECS:
        if not (repo_root / base_dir).is_dir():
            continue
        for path in repo_root.glob(pattern):
            if path.is_file():
                found.add(path.resolve())
    return sorted(found)


def check_5_adr074_corpus_clean(repo_root: Path) -> CheckResult:
    """Check 5: 0 legacy `else { Err(` and 0 redundant Prelude binds across 68+ positive `.gift` files."""
    check_name = "5. ADR-074 positive .gift corpus zero-residue"
    violations: list[Violation] = []
    positive_files = collect_positive_gift_files(repo_root)

    if len(positive_files) < MIN_POSITIVE_GIFT_FILES:
        violations.append(
            Violation(
                check_name,
                ".",
                1,
                1,
                "E-GATE-CORPUS-COUNT",
                f"expected at least {MIN_POSITIVE_GIFT_FILES} positive .gift files, "
                f"found {len(positive_files)}",
            )
        )

    for file_path in positive_files:
        rel = file_path.relative_to(repo_root).as_posix()
        stripped = strip_gift_comments_and_literals(file_path.read_text(encoding="utf-8"))

        for match in LEGACY_ELSE_ERR_RE.finditer(stripped):
            line, col = offset_to_line_col(stripped, match.start())
            violations.append(
                Violation(
                    check_name,
                    rel,
                    line,
                    col,
                    "E-GATE-ADR074-ELSE-ERR",
                    "legacy `else { Err(` residue",
                )
            )

        for match in REDUNDANT_PRELUDE_RE.finditer(stripped):
            line, col = offset_to_line_col(stripped, match.start())
            sym = match.group(1)
            violations.append(
                Violation(
                    check_name,
                    rel,
                    line,
                    col,
                    "E-GATE-ADR074-PRELUDE",
                    f"redundant Prelude import `bind {sym}`",
                )
            )

    summary = f"{len(positive_files)} positive .gift files scanned, {len(violations)} violations"
    return CheckResult(check_name, summary, violations)


def check_6_rust0_mechanization_constitution(repo_root: Path) -> CheckResult:
    """Check 6: Enforce the locked Rust-0 mechanization constitution, wiring & algorithmic optimality (6a..6i)."""
    check_name = "6. Rust-0 mechanization constitution"
    violations: list[Violation] = []
    subchecks_passed = 0
    subchecks_total = 9

    # 6a. limits.rs: Rust0MechanizationLimits struct, LimitsConfig field, and fail-closed defaults.
    limits_path = repo_root / LIMITS_REL
    limits_rel = LIMITS_REL.as_posix()
    limits_ok = True
    if not limits_path.is_file():
        limits_ok = False
        violations.append(
            Violation(check_name, limits_rel, 1, 1, "E-GATE-MISSING-FILE", f"missing {limits_rel}")
        )
    else:
        limits_code = strip_rust_source(
            strip_cfg_test_items(limits_path.read_text(encoding="utf-8")),
            strip_strings=True,
        )
        required_limits_patterns: tuple[tuple[str, str], ...] = (
            ("pub struct Rust0MechanizationLimits", r"\bpub\s+struct\s+Rust0MechanizationLimits\b"),
            (
                "pub rust0_mechanization: Rust0MechanizationLimits",
                r"\bpub\s+rust0_mechanization\s*:\s*Rust0MechanizationLimits\b",
            ),
            ("forbid_pub_const_fn_auto: true", r"\bforbid_pub_const_fn_auto\s*:\s*true\b"),
            ("require_explicit_callsite_try: true", r"\brequire_explicit_callsite_try\s*:\s*true\b"),
            ("forbid_silent_aos_to_soa: true", r"\bforbid_silent_aos_to_soa\s*:\s*true\b"),
            ("forbid_blind_cacheline_align: true", r"\bforbid_blind_cacheline_align\s*:\s*true\b"),
            ("forbid_silent_simd_chunk_rewrite: true", r"\bforbid_silent_simd_chunk_rewrite\s*:\s*true\b"),
        )
        for label, pat in required_limits_patterns:
            if not re.search(pat, limits_code):
                limits_ok = False
                violations.append(
                    Violation(
                        check_name,
                        limits_rel,
                        1,
                        1,
                        "E-GATE-MECH-LIMITS",
                        f"missing required mechanization limit contract `{label}` in non-test code",
                    )
                )
    if limits_ok:
        subchecks_passed += 1

    # 6b. rust0_const_eval_emit.rs: PublicApiSemVer + promote_eligible_fns_to_const_with_policy.
    const_path = repo_root / CONST_EVAL_REL
    const_rel = CONST_EVAL_REL.as_posix()
    const_ok = True
    if not const_path.is_file():
        const_ok = False
        violations.append(
            Violation(check_name, const_rel, 1, 1, "E-GATE-MISSING-FILE", f"missing {const_rel}")
        )
    else:
        const_code = strip_rust_source(
            strip_cfg_test_items(const_path.read_text(encoding="utf-8")),
            strip_strings=True,
        )
        for sym in ("PublicApiSemVer", "promote_eligible_fns_to_const_with_policy"):
            if not re.search(rf"\b{re.escape(sym)}\b", const_code):
                const_ok = False
                violations.append(
                    Violation(
                        check_name,
                        const_rel,
                        1,
                        1,
                        "E-GATE-MECH-CONST-OPTIN",
                        f"missing required symbol `{sym}` in non-test code",
                    )
                )
    if const_ok:
        subchecks_passed += 1

    # 6c. rust0_simd_autovec.rs: explicit_opt_in present and no mandatory `if !src.contains("#[inline]")`.
    simd_path = repo_root / SIMD_AUTOVEC_REL
    simd_rel = SIMD_AUTOVEC_REL.as_posix()
    simd_ok = True
    if not simd_path.is_file():
        simd_ok = False
        violations.append(
            Violation(check_name, simd_rel, 1, 1, "E-GATE-MISSING-FILE", f"missing {simd_rel}")
        )
    else:
        simd_non_test = strip_cfg_test_items(simd_path.read_text(encoding="utf-8"))
        simd_code_only = strip_rust_source(simd_non_test, strip_strings=True)
        simd_with_strings = strip_rust_source(simd_non_test, strip_strings=False)
        if not re.search(r"\bexplicit_opt_in\b", simd_code_only):
            simd_ok = False
            violations.append(
                Violation(
                    check_name,
                    simd_rel,
                    1,
                    1,
                    "E-GATE-MECH-SIMD-OPTIN",
                    "missing required `explicit_opt_in` gate in non-test code",
                )
            )
        blanket_inline_re = re.compile(r'if\s*!\s*src\s*\.\s*contains\s*\(\s*"#\[inline\]"\s*\)')
        for m in blanket_inline_re.finditer(simd_with_strings):
            simd_ok = False
            line, col = offset_to_line_col(simd_with_strings, m.start())
            violations.append(
                Violation(
                    check_name,
                    simd_rel,
                    line,
                    col,
                    "E-GATE-MECH-SIMD-INLINE",
                    'forbidden mandatory blanket inline check `if !src.contains("#[inline]")`',
                )
            )
    if simd_ok:
        subchecks_passed += 1

    # 6d. ir_emit.rs: forbid blind align(64) coupling `erasure_plan.enable_layout_opt || erasure_plan.cache_aligned_designs`.
    ir_emit_path = repo_root / IR_EMIT_REL
    ir_emit_rel = IR_EMIT_REL.as_posix()
    ir_emit_ok = True
    if not ir_emit_path.is_file():
        ir_emit_ok = False
        violations.append(
            Violation(check_name, ir_emit_rel, 1, 1, "E-GATE-MISSING-FILE", f"missing {ir_emit_rel}")
        )
    else:
        ir_emit_code = strip_rust_source(
            strip_cfg_test_items(ir_emit_path.read_text(encoding="utf-8")),
            strip_strings=True,
        )
        blind_align_re = re.compile(
            r"\berasure_plan\s*\.\s*enable_layout_opt\s*\|\|\s*erasure_plan\s*\.\s*cache_aligned_designs\b"
        )
        for m in blind_align_re.finditer(ir_emit_code):
            ir_emit_ok = False
            line, col = offset_to_line_col(ir_emit_code, m.start())
            violations.append(
                Violation(
                    check_name,
                    ir_emit_rel,
                    line,
                    col,
                    "E-GATE-MECH-BLIND-ALIGN64",
                    "forbidden blind align(64) condition `erasure_plan.enable_layout_opt || erasure_plan.cache_aligned_designs`",
                )
            )
    if ir_emit_ok:
        subchecks_passed += 1

    # 6e. rust0_clippy_pedantic_gate.rs: NoBlindCacheLineAlign & NoBlanketInline rules present.
    clippy_path = repo_root / CLIPPY_GATE_REL
    clippy_rel = CLIPPY_GATE_REL.as_posix()
    clippy_ok = True
    if not clippy_path.is_file():
        clippy_ok = False
        violations.append(
            Violation(check_name, clippy_rel, 1, 1, "E-GATE-MISSING-FILE", f"missing {clippy_rel}")
        )
    else:
        clippy_code = strip_rust_source(
            strip_cfg_test_items(clippy_path.read_text(encoding="utf-8")),
            strip_strings=True,
        )
        for sym in ("NoBlindCacheLineAlign", "NoBlanketInline"):
            if not re.search(rf"\b{re.escape(sym)}\b", clippy_code):
                clippy_ok = False
                violations.append(
                    Violation(
                        check_name,
                        clippy_rel,
                        1,
                        1,
                        "E-GATE-MECH-CLIPPY-GATE",
                        f"missing required mechanization pedantic rule `{sym}` in non-test code",
                    )
                )
    if clippy_ok:
        subchecks_passed += 1

    # 6f. Anti-Orphan Wiring Ratchet: verify all 4 core mechanization passes are
    # actively called in non-test production compiler pipeline callers.
    wiring_ok = True
    for caller_rel_path, callee_name in MECHANIZATION_WIRING_PAIRS:
        caller_full = repo_root / caller_rel_path
        caller_rel = caller_rel_path.as_posix()
        if not caller_full.is_file():
            wiring_ok = False
            violations.append(
                Violation(
                    check_name,
                    caller_rel,
                    1,
                    1,
                    "E-GATE-MISSING-FILE",
                    f"missing mechanization pipeline caller {caller_rel}",
                )
            )
            continue
        caller_code = strip_rust_source(
            strip_cfg_test_items(caller_full.read_text(encoding="utf-8")),
            strip_strings=True,
        )
        if not re.search(rf"\b{re.escape(callee_name)}\s*\(", caller_code):
            wiring_ok = False
            violations.append(
                Violation(
                    check_name,
                    caller_rel,
                    1,
                    1,
                    "E-GATE-MECH-ZERO-ORPHAN-WIRING",
                    f"orphan mechanization helper: missing non-test call to `{callee_name}(...)`",
                )
            )
    if wiring_ok:
        subchecks_passed += 1

    # 6g. Architecture synthesis wiring ratchet (E-GATE-ARCH-SYNTH-WIRING).
    arch_ok = True
    for mod_name in ARCH_SYNTH_MODULES:
        mod_rel_path = ARCH_SYNTH_DIR_REL / mod_name
        if not (repo_root / mod_rel_path).is_file():
            arch_ok = False
            violations.append(
                Violation(
                    check_name,
                    mod_rel_path.as_posix(),
                    1,
                    1,
                    "E-GATE-ARCH-SYNTH-WIRING",
                    f"missing required architecture synthesis module `{mod_rel_path.as_posix()}`",
                )
            )

    if limits_path.is_file():
        arch_limits_code = strip_rust_source(
            strip_cfg_test_items(limits_path.read_text(encoding="utf-8")),
            strip_strings=True,
        )
        for label, pat in (
            ("Rust0ArchitectureLimits", r"\bRust0ArchitectureLimits\b"),
            (
                "pub rust0_architecture: Rust0ArchitectureLimits",
                r"\bpub\s+rust0_architecture\s*:\s*Rust0ArchitectureLimits\b",
            ),
        ):
            if not re.search(pat, arch_limits_code):
                arch_ok = False
                violations.append(
                    Violation(
                        check_name,
                        limits_rel,
                        1,
                        1,
                        "E-GATE-ARCH-SYNTH-WIRING",
                        f"missing required architecture limits declaration `{label}` in non-test code",
                    )
                )
    else:
        arch_ok = False

    fe_lib_path = repo_root / FRONTEND_LIB_REL
    fe_lib_rel = FRONTEND_LIB_REL.as_posix()
    if not fe_lib_path.is_file():
        arch_ok = False
        violations.append(
            Violation(check_name, fe_lib_rel, 1, 1, "E-GATE-MISSING-FILE", f"missing {fe_lib_rel}")
        )
    else:
        fe_lib_code = strip_rust_source(
            strip_cfg_test_items(fe_lib_path.read_text(encoding="utf-8")),
            strip_strings=True,
        )
        if not re.search(r"\bpub\s+mod\s+rust0_arch_synth\s*;", fe_lib_code):
            arch_ok = False
            violations.append(
                Violation(
                    check_name,
                    fe_lib_rel,
                    1,
                    1,
                    "E-GATE-ARCH-SYNTH-WIRING",
                    "missing `pub mod rust0_arch_synth;` export in non-test code",
                )
            )

    ws_emitter_path = repo_root / WORKSPACE_EMITTER_REL
    ws_emitter_rel = WORKSPACE_EMITTER_REL.as_posix()
    if not ws_emitter_path.is_file():
        arch_ok = False
        violations.append(
            Violation(
                check_name, ws_emitter_rel, 1, 1, "E-GATE-MISSING-FILE", f"missing {ws_emitter_rel}"
            )
        )
    else:
        ws_emitter_code = strip_rust_source(
            strip_cfg_test_items(ws_emitter_path.read_text(encoding="utf-8")),
            strip_strings=True,
        )
        if not re.search(r"\bsynthesize_rust0_architecture\s*\(", ws_emitter_code):
            arch_ok = False
            violations.append(
                Violation(
                    check_name,
                    ws_emitter_rel,
                    1,
                    1,
                    "E-GATE-ARCH-SYNTH-WIRING",
                    "missing non-test call to `synthesize_rust0_architecture(...)`",
                )
            )

    if arch_ok:
        subchecks_passed += 1

    # 6h. Algorithmic optimality anti-toy-stub ratchet (E-GATE-ALGO-OPTIMALITY).
    algo_ok = True
    for target_rel_path, symbol, require_call in ALGO_OPTIMALITY_SPECS:
        target_rel = target_rel_path.as_posix()
        raw_non_test = _read_module_non_test_source(repo_root, target_rel_path)
        if raw_non_test is None:
            algo_ok = False
            violations.append(
                Violation(
                    check_name,
                    target_rel,
                    1,
                    1,
                    "E-GATE-MISSING-FILE",
                    f"missing algorithmic optimality target `{target_rel}`",
                )
            )
            continue
        code_only = strip_rust_source(raw_non_test, strip_strings=True)
        pattern = (
            rf"\b{re.escape(symbol)}\s*\("
            if require_call
            else rf"\b{re.escape(symbol)}\b"
        )
        if not re.search(pattern, code_only):
            algo_ok = False
            kind_msg = f"call to `{symbol}(...)`" if require_call else f"real compiler algorithm `{symbol}`"
            violations.append(
                Violation(
                    check_name,
                    target_rel,
                    1,
                    1,
                    "E-GATE-ALGO-OPTIMALITY",
                    f"missing required non-test {kind_msg}",
                )
            )
    if algo_ok:
        subchecks_passed += 1

    # 6i. Default Zone C host adapters in rust0_workspace_emitter.rs (E-GATE-ZONE-C-STD-ADAPTERS).
    adapters_ok = True
    if not ws_emitter_path.is_file():
        adapters_ok = False
        violations.append(
            Violation(
                check_name,
                ws_emitter_rel,
                1,
                1,
                "E-GATE-MISSING-FILE",
                f"missing {ws_emitter_rel}",
            )
        )
    else:
        ws_emitter_with_strings = strip_rust_source(
            strip_cfg_test_items(ws_emitter_path.read_text(encoding="utf-8")),
            strip_strings=False,
        )
        for adapter in ("StdConsoleAdapter", "StdFsAdapter", "StdProcessAdapter"):
            if not re.search(rf"\b{re.escape(adapter)}\b", ws_emitter_with_strings):
                adapters_ok = False
                violations.append(
                    Violation(
                        check_name,
                        ws_emitter_rel,
                        1,
                        1,
                        "E-GATE-ZONE-C-STD-ADAPTERS",
                        f"missing default Zone C host adapter `{adapter}` in non-test code",
                    )
                )
    if adapters_ok:
        subchecks_passed += 1

    summary = f"{subchecks_passed}/{subchecks_total} mechanization gates verified, {len(violations)} violations"
    return CheckResult(check_name, summary, violations)


def run_all_checks(repo_root: Path) -> list[CheckResult]:
    return [
        check_1_lexer_literals(repo_root),
        check_2_spine_driver_pipeline(repo_root),
        check_3_rust0_codegen_contract(repo_root),
        check_4_p1_core_determinism(repo_root),
        check_5_adr074_corpus_clean(repo_root),
        check_6_rust0_mechanization_constitution(repo_root),
    ]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Static P-1 compiler core & Rust-0 codegen quality gate."
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Path to the Gift repository root (defaults to parent of scripts/).",
    )
    args = parser.parse_args(argv)
    repo_root = args.repo_root.resolve()

    results = run_all_checks(repo_root)
    total_violations = sum(len(r.violations) for r in results)

    print(f"Repository root       : {repo_root}")
    for res in results:
        tag = "PASS" if res.passed else "FAIL"
        print(f"  [{tag}] {res.name}: {res.summary}")

    print(f"Total violations      : {total_violations}")

    if total_violations > 0:
        for res in results:
            for v in res.violations:
                print(f"  {v.path}:{v.line}:{v.col} [{v.rule}] {v.detail}")
        print("STATUS: FAIL")
        return 1

    print("STATUS: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
