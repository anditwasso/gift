#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Static verification gate for the Gift 16-Cell Proof Matrix and Universal Pareto Frontier.

Zero external dependencies (Python 3.8+ standard library only).
Never invokes cargo, rustc, lean, or lake.

Verifies four mechanical gates across the Gift monorepo:
  1. Lean 4 68-Module Suite & Zero-Escape Audit:
     All 68 leaf modules (`Gift01`..`Gift68`) exist under `proofs/lean4/Gift/`
     with sorry=0 (including `sorryAx`), axiom=0, admit=0, partial=0, and
     broken_imports=0 (skipping `--`, single-line `/-! ... -/`, and nested
     `/- ... -/` comments plus string/char literals).
  2. Universal forall-L Pareto & Proof Interconnection Check:
     - `Gift59..Gift64` and `Gift68` declare the exact universal theorems:
       `giftOptimal_no_feasible_dominator`,
       `giftOptimal_dominates_overloaded_19kw`,
       `core_ground_is_lexicographic_pareto_special_case`,
       `amortized_kl_tax_dominated_by_permanent_structural_gain`,
       `intent_boundary_decomposition_unique_frontier`,
       `four_phase_reduces_to_two_part_lexicographic_pareto`,
       `hop1_g04_pareto_optimal`, `hop2_g08_pareto_optimal`,
       `hop3_g12_pareto_optimal`, `hop4_g16_pareto_optimal`,
       `eb2_hybrid_three_zone_self_hosting_optimal`,
       `eb3_vertical_spine_monotonic_soundness`,
       `grand_16cell_full_chain_and_pareto_master`,
       `grand_lexicographic_and_edge_boundary_closure`,
       `grand_full_boundary_and_self_hosting_closure`,
       `quotientFactor_bijective`,
       `eliminable_iff_in_kernel`,
       `no_strictly_smaller_faithful_syntax`,
       `universal_quotient_dominates_all_faithful_languages`,
       `universal_target_derived_syntax_optimality`,
       `no_universal_silent_mechanization`,
       `mechanization_tier_and_red_line_master`,
       `generated_rust_arch_determinism_master`,
       `algorithmic_optimality_master`.
     - `Gift42` declares `flp_async_consensus_impossible`.
     - Proof interconnection imports hold (14/14):
       `Gift61` imports `Gift41`; `Gift62` imports `Gift42`;
       `Gift60..Gift63` import `Gift59`;
       `Gift64` imports `Gift48`, `Gift58..Gift63`, and
       `Gift.Frontend.Gift68_TargetDerivedSyntaxQuotient`.
     - Primary Pareto theorems do NOT rely (directly or transitively) on
       finite 7-language `LangDesign` enums.
  3. P-1 Zero-Overload 22-Keyword Self-Hosting Knee Grammar Symmetry:
     - `docs/spec/ref/tokens.json` declares the exact 22 keywords =
       16 global (`type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`,
       `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`,
       `false`) + 4 contextual (`in`, `by`, `within`, `round`) +
       2 loop-domain (`break`, `continue`), with ZERO bloated keywords
       (`pub`, `let`, `var`, `if`, `while`, `decreases`, `with_lease`,
       `return`, `as`).
     - 100% 22/22 bidirectional symmetry between `docs/spec/ref/tokens.json`
       and `docs/spec/ref/grammar.ebnf` with ZERO bloated keywords.
  4. Proof Matrix Specification Coverage & Boundary Contracts:
     - `docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md`
       exists and is non-empty.
     - `docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md` and
       `docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md` both exist and are
       non-empty.
     - Root `llms.txt` exists, is non-empty, and has `<= 450` whitespace-delimited
       words (strict EB-1 contract).
     - `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md` maps all 20 goals
       (`G-01`..`G-20`) to `Gift01..Gift67`, all 8 global objectives
       (`O1`..`O8`), Selective Control, all 5 Impossibility Laws, and all 3
       Edge Boundaries (`EB-1`, `EB-2`, `EB-3`).

Exits 0 iff all 4 gates pass; exits 1 otherwise.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Dict, FrozenSet, List, Optional, Sequence, Set, Tuple


# ---------------------------------------------------------------------------
# Constants & Canonical Requirements
# ---------------------------------------------------------------------------

EXPECTED_LEAF_RANGE = range(1, 69)   # Gift01..Gift68
PARETO_MODULE_RANGE = range(59, 65)  # Gift59..Gift64
PARETO_MODULE_NUMS: Tuple[int, ...] = tuple(PARETO_MODULE_RANGE) + (68,)  # Gift59..Gift64, Gift68
EXPECTED_GOALS: Tuple[str, ...] = tuple(f"G-{i:02d}" for i in range(1, 21))

LEAN_ROOT_REL = Path("proofs/lean4")
LEAN_GIFT_REL = Path("proofs/lean4/Gift")
TOKENS_JSON_REL = Path("docs/spec/ref/tokens.json")
GRAMMAR_EBNF_REL = Path("docs/spec/ref/grammar.ebnf")
PROOF_MATRIX_REL = Path("docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md")
ADR073_REL = Path("docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md")
DESIGN_EPISTEMOLOGY_REL = Path("docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md")
V01_SPINE_CHECKLIST_REL = Path("docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md")
LLMS_TXT_REL = Path("llms.txt")
LLMS_TXT_MAX_WORDS = 450

# Gate 2: Required universal theorems per owning Lean 4 module.
REQUIRED_UNIVERSAL_THEOREMS: Tuple[Tuple[int, str], ...] = (
    (59, "giftOptimal_no_feasible_dominator"),
    (59, "giftOptimal_dominates_overloaded_19kw"),
    (59, "core_ground_is_lexicographic_pareto_special_case"),
    (59, "amortized_kl_tax_dominated_by_permanent_structural_gain"),
    (59, "intent_boundary_decomposition_unique_frontier"),
    (59, "four_phase_reduces_to_two_part_lexicographic_pareto"),
    (60, "hop1_g04_pareto_optimal"),
    (61, "hop2_g08_pareto_optimal"),
    (62, "hop3_g12_pareto_optimal"),
    (63, "hop4_g16_pareto_optimal"),
    (63, "eb2_hybrid_three_zone_self_hosting_optimal"),
    (63, "eb3_vertical_spine_monotonic_soundness"),
    (64, "grand_16cell_full_chain_and_pareto_master"),
    (64, "grand_lexicographic_and_edge_boundary_closure"),
    (64, "grand_full_boundary_and_self_hosting_closure"),
    (68, "quotientFactor_bijective"),
    (68, "eliminable_iff_in_kernel"),
    (68, "no_strictly_smaller_faithful_syntax"),
    (68, "universal_quotient_dominates_all_faithful_languages"),
    (68, "universal_target_derived_syntax_optimality"),
    (68, "no_universal_silent_mechanization"),
    (68, "mechanization_tier_and_red_line_master"),
    (68, "generated_rust_arch_determinism_master"),
    (68, "algorithmic_optimality_master"),
)
REQUIRED_IMPOSSIBILITY_THEOREMS: Tuple[Tuple[int, str], ...] = (
    (42, "flp_async_consensus_impossible"),
)

# Gate 2: Required module-to-module proof interconnection imports (14 edges).
REQUIRED_IMPORTS: Dict[int, Tuple[int, ...]] = {
    60: (59,),
    61: (41, 59),
    62: (42, 59),
    63: (59,),
    64: (48, 58, 59, 60, 61, 62, 63, 68),
}
REQUIRED_EXACT_IMPORTS: Dict[int, Tuple[str, ...]] = {
    64: ("Gift.Frontend.Gift68_TargetDerivedSyntaxQuotient",),
}

# Gate 2: Finite 7-language enum symbols forbidden in primary Pareto proofs.
FINITE_ENUM_SEED_SYMBOLS: FrozenSet[str] = frozenset(
    {"LangDesign", "allLangDesigns", "langScore"}
)

# Gate 3: P-1 Zero-Overload 22-Keyword Self-Hosting Knee (16 + 4 + 2 = 22).
GLOBAL_16: Tuple[str, ...] = (
    "type",
    "fn",
    "port",
    "unit",
    "bind",
    "always",
    "keep",
    "never",
    "when",
    "else",
    "check",
    "match",
    "for",
    "decide",
    "true",
    "false",
)
CONTEXTUAL_4: Tuple[str, ...] = ("in", "by", "within", "round")
LOOP_DOMAIN_2: Tuple[str, ...] = ("break", "continue")

EXPECTED_P1_KEYWORDS: Set[str] = (
    set(GLOBAL_16) | set(CONTEXTUAL_4) | set(LOOP_DOMAIN_2)
)

FORBIDDEN_BLOATED_KEYWORDS: Tuple[str, ...] = (
    "pub",
    "let",
    "var",
    "if",
    "while",
    "decreases",
    "with_lease",
    "return",
    "as",
)

# Gate 4: 8 Global Objectives (O1..O8), Selective Control, and 5 Impossibility Laws.
SUBSCRIPT_DIGITS = "₀₁₂₃₄₅₆₇₈₉"

OBJECTIVE_PATTERNS: Tuple[Tuple[str, re.Pattern[str]], ...] = tuple(
    (
        f"O{i}",
        re.compile(
            rf"(?<![A-Za-z0-9_-])O(?:[-_]?{i}|{SUBSCRIPT_DIGITS[i]})(?![A-Za-z0-9_])"
        ),
    )
    for i in range(1, 9)
)

RE_SELECTIVE_CONTROL = re.compile(
    "(?:selective\\s+control|\u9009\u62e9\u6027\u63a7\u5236)",
    re.IGNORECASE,
)

IMPOSSIBILITY_LAW_PATTERNS: Tuple[Tuple[str, re.Pattern[str]], ...] = (
    (
        "Law 1 (Halting / Rice / QF_NIA)",
        re.compile("(?:Halting|Rice|QF_NIA|\u505c\u673a|\u4e0d\u53ef\u5224\u5b9a)", re.IGNORECASE),
    ),
    (
        "Law 2 (Specification-Intent Gap)",
        re.compile(
            "(?:Spec(?:ification)?\\s*[-\u2013\u2014]\\s*Intent|Intent\\s+Gap|\u89c4\u7ea6\\s*[-\u2013\u2014]\\s*\u610f\u56fe)",
            re.IGNORECASE,
        ),
    ),
    (
        "Law 3 (External Oracle Drift)",
        re.compile("(?:Oracle|\u9884\u8a00\u673a)", re.IGNORECASE),
    ),
    (
        "Law 4 (Hardware / Compiler TCB)",
        re.compile(
            "(?:Hardware\\s*/\\s*rustc|Compiler\\s+TCB|Hardware.*TCB|\u786c\u4ef6\\s*/\\s*rustc|\u786c\u4ef6.*TCB)",
            re.IGNORECASE,
        ),
    ),
    (
        "Law 5 (CAP / FLP / Two-Generals / BFT)",
        re.compile("(?:\\bCAP\\b|\\bFLP\\b|Two[- ]Generals|\u4e24\u5c06\u519b)", re.IGNORECASE),
    ),
)

EXPECTED_EDGE_BOUNDARIES: Tuple[str, ...] = ("EB-1", "EB-2", "EB-3")

EDGE_BOUNDARY_PATTERNS: Tuple[Tuple[str, re.Pattern[str]], ...] = tuple(
    (
        eb_id,
        re.compile(rf"(?<![A-Za-z0-9_-]){re.escape(eb_id)}(?![A-Za-z0-9_-])"),
    )
    for eb_id in EXPECTED_EDGE_BOUNDARIES
)

# Shared regexes.
RE_LEAF_MODULE = re.compile(r"^Gift(\d{2})_.*\.lean$")
RE_IMPORT_GIFT = re.compile(
    r"^\s*import\s+(Gift(?:\.[A-Za-z0-9_']+)*)(?:\s|$)",
    re.MULTILINE,
)
RE_GIFT_NUM_IN_IMPORT = re.compile(r"(?:^|\.)Gift(\d{2})(?:_|$)")

RE_FORBIDDEN_SORRY = re.compile(r"(?<![A-Za-z0-9_'])(?:sorry|sorryAx)(?![A-Za-z0-9_'])")
RE_FORBIDDEN_ADMIT = re.compile(r"(?<![A-Za-z0-9_'])admit(?![A-Za-z0-9_'])")
RE_FORBIDDEN_PARTIAL = re.compile(r"(?<![A-Za-z0-9_'])partial(?![A-Za-z0-9_'])")
RE_FORBIDDEN_AXIOM = re.compile(
    r"(?:^|;)\s*(?:@\[[^\]]*\]\s*)*(?:(?:private|protected|noncomputable|local|scoped)\s+)*axiom(?:\s|$)"
)

RE_DECL_HEADER = re.compile(
    r"^\s*(?:@\[[^\]]*\]\s*)*"
    r"(?:(?:private|protected|noncomputable|local|scoped)\s+)*"
    r"(theorem|lemma|def|abbrev|inductive|structure|class|instance)\s+"
    r"([A-Za-z_][A-Za-z0-9_']*)",
    re.MULTILINE,
)
RE_SECTION_BOUNDARY = re.compile(
    r"^\s*(?:namespace|section|end)\b",
    re.MULTILINE,
)
RE_IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_']*")
RE_LOWER_KW_TERMINAL = re.compile(r"^[a-z][a-z0-9_]*$")

RE_GOAL_ROW = re.compile(
    r"^\|\s*(?:\*\*)?`?(G-(?:0[1-9]|1[0-9]|20))`?(?:\*\*)?\s*\|"
)
RE_GIFT_MODULE_REF = re.compile(r"\bGift(\d{2})(?:_[A-Za-z0-9_]+)?\b")


# ---------------------------------------------------------------------------
# Result Model
# ---------------------------------------------------------------------------

@dataclass
class GateResult:
    gate_id: int
    name: str
    passed: bool
    summary: str
    details: Dict[str, object] = field(default_factory=dict)
    violations: List[str] = field(default_factory=list)


# ---------------------------------------------------------------------------
# Lean 4 Lexing & Discovery Helpers
# ---------------------------------------------------------------------------

def strip_lean_comments_and_strings(source: str) -> str:
    """Strip Lean 4 `--` line comments, single-line `/-! ... -/` and nested
    `/- ... -/` block comments, double-quoted strings, and char literals while
    preserving exact 1-indexed line numbers."""
    out: List[str] = []
    i = 0
    n = len(source)
    block_depth = 0
    in_string = False

    while i < n:
        ch = source[i]
        ch2 = source[i : i + 2]

        if block_depth > 0:
            if ch2 == "/-":
                block_depth += 1
                i += 2
            elif ch2 == "-/":
                block_depth -= 1
                i += 2
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                i += 1
        elif in_string:
            if ch == "\\" and i + 1 < n:
                if source[i + 1] == "\n":
                    out.append("\n")
                i += 2
            elif ch == '"':
                in_string = False
                out.append(" ")
                i += 1
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                i += 1
        else:
            if ch2 == "--":
                while i < n and source[i] != "\n":
                    i += 1
            elif ch2 == "/-":
                # Handles `/- ... -/`, `/-- ... -/`, and single-line `/-! ... -/`.
                block_depth += 1
                out.append(" ")
                i += 2
            elif ch == '"':
                in_string = True
                out.append(" ")
                i += 1
            elif ch == "'" and (i == 0 or not (source[i - 1].isalnum() or source[i - 1] in "_'")):
                # Skip single-quoted character literals like `'"'` or `'\n'`.
                if i + 2 < n and source[i + 1] == "\\" and i + 3 < n and source[i + 3] == "'":
                    out.append(" ")
                    i += 4
                elif i + 2 < n and source[i + 1] != "\n" and source[i + 2] == "'":
                    out.append(" ")
                    i += 3
                else:
                    out.append(ch)
                    i += 1
            else:
                out.append(ch)
                i += 1

    return "".join(out)


def discover_lean_files(repo_root: Path) -> Tuple[List[Path], Dict[int, List[Path]]]:
    """Discover all `.lean` files under `proofs/lean4/Gift/` and index leaf modules."""
    gift_dir = repo_root / LEAN_GIFT_REL
    if not gift_dir.is_dir():
        return [], {}

    all_files = sorted(gift_dir.rglob("*.lean"))
    leaf_by_num: Dict[int, List[Path]] = {}
    for path in all_files:
        match = RE_LEAF_MODULE.match(path.name)
        if match:
            num = int(match.group(1))
            leaf_by_num.setdefault(num, []).append(path)

    return all_files, leaf_by_num


def rel_posix(path: Path, root: Path) -> str:
    return path.relative_to(root).as_posix()


def extract_imported_gift_modules(cleaned_lean: str) -> Set[str]:
    """Extract all fully-qualified `Gift.*` module names imported in a Lean 4 file."""
    return {m.group(1) for m in RE_IMPORT_GIFT.finditer(cleaned_lean)}


def extract_imported_gift_nums(cleaned_lean: str) -> Set[int]:
    """Extract all leaf module numbers (`GiftXX`) imported in a Lean 4 file."""
    nums: Set[int] = set()
    for mod_name in extract_imported_gift_modules(cleaned_lean):
        num_m = RE_GIFT_NUM_IN_IMPORT.search(mod_name)
        if num_m:
            nums.add(int(num_m.group(1)))
    return nums


def extract_lean_declarations(
    cleaned_lean: str, rel_path: str
) -> List[Tuple[str, str, int, str]]:
    """Extract `(kind, name, lineno, body_text)` tuples for declarations in a
    comment-stripped Lean 4 file."""
    matches = list(RE_DECL_HEADER.finditer(cleaned_lean))
    boundaries = sorted(
        {m.start() for m in matches}
        | {m.start() for m in RE_SECTION_BOUNDARY.finditer(cleaned_lean)}
        | {len(cleaned_lean)}
    )
    decls: List[Tuple[str, str, int, str]] = []
    for m in matches:
        start = m.start()
        end = len(cleaned_lean)
        for b in boundaries:
            if b > start:
                end = b
                break
        kind = m.group(1)
        name = m.group(2)
        lineno = cleaned_lean[:start].count("\n") + 1
        body = cleaned_lean[start:end]
        decls.append((kind, name, lineno, body))
    return decls


# ---------------------------------------------------------------------------
# Gate 1: All 67 Lean 4 Leaf Modules, Zero Forbidden Constructs & Imports
# ---------------------------------------------------------------------------

def check_gate1_lean_modules(repo_root: Path) -> GateResult:
    lean_root = repo_root / LEAN_ROOT_REL
    gift_dir = repo_root / LEAN_GIFT_REL
    violations: List[str] = []

    if not gift_dir.is_dir():
        return GateResult(
            gate_id=1,
            name="Lean 4 68-Module Suite & Zero-Escape Audit",
            passed=False,
            summary=f"Proof directory missing: {LEAN_GIFT_REL.as_posix()}",
            violations=[f"Missing directory: {LEAN_GIFT_REL.as_posix()}"],
        )

    all_gift_files, leaf_by_num = discover_lean_files(repo_root)

    missing_nums = [n for n in EXPECTED_LEAF_RANGE if n not in leaf_by_num]
    duplicate_nums = {
        n: [rel_posix(p, repo_root) for p in paths]
        for n, paths in sorted(leaf_by_num.items())
        if len(paths) > 1
    }
    for n in missing_nums:
        violations.append(f"Missing Lean 4 leaf module: Gift{n:02d}_*.lean")
    for n, paths in duplicate_nums.items():
        violations.append(f"Duplicate Lean 4 leaf module Gift{n:02d}: {', '.join(paths)}")

    scan_files = list(all_gift_files)
    umbrella = lean_root / "Gift.lean"
    if umbrella.is_file():
        scan_files.append(umbrella)

    counts = {
        "sorry": 0,
        "axiom": 0,
        "admit": 0,
        "partial": 0,
        "broken_imports": 0,
        "checked_imports": 0,
    }

    for fpath in scan_files:
        raw = fpath.read_text(encoding="utf-8", errors="replace")
        cleaned = strip_lean_comments_and_strings(raw)
        rel = rel_posix(fpath, repo_root)

        for lineno, line in enumerate(cleaned.splitlines(), start=1):
            if RE_FORBIDDEN_SORRY.search(line):
                counts["sorry"] += 1
                violations.append(f"Forbidden [sorry] at {rel}:{lineno}: {line.strip()}")
            if RE_FORBIDDEN_ADMIT.search(line):
                counts["admit"] += 1
                violations.append(f"Forbidden [admit] at {rel}:{lineno}: {line.strip()}")
            if RE_FORBIDDEN_PARTIAL.search(line):
                counts["partial"] += 1
                violations.append(f"Forbidden [partial] at {rel}:{lineno}: {line.strip()}")
            if RE_FORBIDDEN_AXIOM.search(line):
                counts["axiom"] += 1
                violations.append(f"Forbidden [axiom] at {rel}:{lineno}: {line.strip()}")

        for m in RE_IMPORT_GIFT.finditer(cleaned):
            mod_name = m.group(1)
            counts["checked_imports"] += 1
            parts = mod_name.split(".")
            target = lean_root.joinpath(*parts).with_suffix(".lean")
            if not target.is_file():
                counts["broken_imports"] += 1
                lineno = cleaned[: m.start()].count("\n") + 1
                violations.append(
                    f"Broken import at {rel}:{lineno}: `import {mod_name}` "
                    f"(expected {rel_posix(target, repo_root)})"
                )

    found_leaf_count = sum(1 for n in EXPECTED_LEAF_RANGE if n in leaf_by_num)
    total_numbered_leaves = len(leaf_by_num)
    passed = len(violations) == 0
    summary = (
        f"{total_numbered_leaves} numbered leaf modules found ({found_leaf_count}/68 baseline); "
        f"sorry={counts['sorry']}, axiom={counts['axiom']}, "
        f"admit={counts['admit']}, partial={counts['partial']}, "
        f"broken_imports={counts['broken_imports']}/{counts['checked_imports']}"
    )
    return GateResult(
        gate_id=1,
        name="Lean 4 68-Module Suite & Zero-Escape Audit",
        passed=passed,
        summary=summary,
        details={
            "leaf_modules_found": found_leaf_count,
            "missing_leaf_modules": [f"Gift{n:02d}" for n in missing_nums],
            "total_lean_files_scanned": len(scan_files),
            **counts,
        },
        violations=violations,
    )


# ---------------------------------------------------------------------------
# Gate 2: Universal forall-L Pareto & Proof Interconnection Check
# ---------------------------------------------------------------------------

def check_gate2_universal_pareto_and_interconnection(repo_root: Path) -> GateResult:
    _, leaf_by_num = discover_lean_files(repo_root)
    violations: List[str] = []

    target_nums = sorted({42} | set(PARETO_MODULE_NUMS))
    cleaned_by_num: Dict[int, List[Tuple[str, str]]] = {}

    for num in target_nums:
        paths = leaf_by_num.get(num, [])
        if not paths:
            violations.append(f"Missing required Lean 4 module: Gift{num:02d}_*.lean")
            cleaned_by_num[num] = []
            continue
        entries: List[Tuple[str, str]] = []
        for p in sorted(paths):
            raw = p.read_text(encoding="utf-8", errors="replace")
            entries.append((rel_posix(p, repo_root), strip_lean_comments_and_strings(raw)))
        cleaned_by_num[num] = entries

    # 1. Verify exact required theorems in Gift59..Gift64, Gift68, and Gift42.
    all_required_theorems = REQUIRED_UNIVERSAL_THEOREMS + REQUIRED_IMPOSSIBILITY_THEOREMS
    theorem_locations: Dict[str, List[str]] = {name: [] for _, name in all_required_theorems}

    for mod_num, thm_name in all_required_theorems:
        pattern = re.compile(
            r"^\s*(?:@\[[^\]]*\]\s*)*"
            r"(?:(?:private|protected|noncomputable|local|scoped)\s+)*"
            r"(?:theorem|lemma)\s+"
            + re.escape(thm_name)
            + r"(?:\s|:|\(|\{|\[|$)",
            re.MULTILINE,
        )
        for rel, cleaned in cleaned_by_num.get(mod_num, []):
            for m in pattern.finditer(cleaned):
                lineno = cleaned[: m.start()].count("\n") + 1
                theorem_locations[thm_name].append(f"{rel}:{lineno}")

        if not theorem_locations[thm_name]:
            violations.append(
                f"Missing required theorem `{thm_name}` in Gift{mod_num:02d}"
            )

    # 2. Verify proof interconnection imports (14/14) and exact module paths.
    import_report: Dict[str, Dict[str, object]] = {}
    for mod_num, req_imports in sorted(REQUIRED_IMPORTS.items()):
        actual_imports: Set[int] = set()
        actual_modules: Set[str] = set()
        for _, cleaned in cleaned_by_num.get(mod_num, []):
            actual_imports |= extract_imported_gift_nums(cleaned)
            actual_modules |= extract_imported_gift_modules(cleaned)
        missing_imports = [r for r in req_imports if r not in actual_imports]
        req_exact = REQUIRED_EXACT_IMPORTS.get(mod_num, ())
        missing_exact = [m for m in req_exact if m not in actual_modules]
        entry: Dict[str, object] = {
            "required": [f"Gift{r:02d}" for r in req_imports],
            "found": [f"Gift{n:02d}" for n in sorted(actual_imports)],
            "missing": [f"Gift{r:02d}" for r in missing_imports],
        }
        if req_exact:
            entry["required_exact"] = list(req_exact)
            entry["missing_exact"] = missing_exact
        import_report[f"Gift{mod_num:02d}"] = entry
        exact_by_num: Dict[int, str] = {}
        for req_mod in req_exact:
            num_m = RE_GIFT_NUM_IN_IMPORT.search(req_mod)
            if num_m:
                exact_by_num[int(num_m.group(1))] = req_mod
        for req in missing_imports:
            if req in exact_by_num:
                violations.append(
                    f"Missing proof interconnection import: Gift{mod_num:02d} must import "
                    f"`{exact_by_num[req]}`"
                )
            else:
                violations.append(
                    f"Missing proof interconnection import: Gift{mod_num:02d} must import Gift{req:02d}"
                )
        for req_mod in missing_exact:
            num_m = RE_GIFT_NUM_IN_IMPORT.search(req_mod)
            if not (num_m and int(num_m.group(1)) in missing_imports):
                violations.append(
                    f"Missing exact proof interconnection import: Gift{mod_num:02d} must import "
                    f"`{req_mod}`"
                )

    # 3. Verify primary Pareto theorems do NOT rely on finite 7-language `LangDesign` enums.
    # Build declaration graph across Gift59..Gift64 and Gift68 and compute transitive taint from LangDesign.
    decl_bodies: Dict[str, List[Tuple[str, int, Set[str]]]] = {}
    for mod_num in PARETO_MODULE_NUMS:
        for rel, cleaned in cleaned_by_num.get(mod_num, []):
            for kind, name, lineno, body in extract_lean_declarations(cleaned, rel):
                # Strip the declaration's own header name from its referenced identifier set.
                header_match = RE_DECL_HEADER.match(body)
                tail = body[header_match.end() :] if header_match else body
                refs = set(RE_IDENT.findall(tail))
                decl_bodies.setdefault(name, []).append((rel, lineno, refs))

    tainted: Dict[str, str] = {sym: sym for sym in FINITE_ENUM_SEED_SYMBOLS}
    changed = True
    while changed:
        changed = False
        for decl_name, entries in decl_bodies.items():
            if decl_name in tainted:
                continue
            for _, _, refs in entries:
                hit = next((r for r in sorted(refs) if r in tainted), None)
                if hit is not None:
                    tainted[decl_name] = f"{decl_name} -> {tainted[hit]}"
                    changed = True
                    break

    primary_theorem_names = [name for _, name in REQUIRED_UNIVERSAL_THEOREMS]
    tainted_primary: Dict[str, str] = {}
    for thm_name in primary_theorem_names:
        if thm_name in tainted:
            tainted_primary[thm_name] = tainted[thm_name]
            violations.append(
                f"Primary Pareto theorem `{thm_name}` relies on finite `LangDesign` enum "
                f"(dependency chain: {tainted[thm_name]})"
            )

    found_theorems = sum(1 for locs in theorem_locations.values() if locs)
    total_req_edges = sum(len(v) for v in REQUIRED_IMPORTS.values())
    missing_edges = sum(
        len(entry["missing"])  # type: ignore[arg-type]
        for entry in import_report.values()
    )
    passed = len(violations) == 0
    summary = (
        f"{found_theorems}/{len(all_required_theorems)} universal/impossibility theorems declared; "
        f"{total_req_edges - missing_edges}/{total_req_edges} interconnection imports verified; "
        f"primary_langdesign_taint={len(tainted_primary)}"
    )
    return GateResult(
        gate_id=2,
        name="Universal forall-L Pareto & Proof Interconnection Check",
        passed=passed,
        summary=summary,
        details={
            "theorem_locations": theorem_locations,
            "import_interconnection": import_report,
            "tainted_primary_theorems": tainted_primary,
        },
        violations=violations,
    )


# ---------------------------------------------------------------------------
# Gate 3: P-1 Zero-Overload 22-Keyword Self-Hosting Knee Grammar Symmetry
# ---------------------------------------------------------------------------

def strip_ebnf_comments(source: str) -> str:
    """Strip nested `(* ... *)` EBNF comments while preserving line numbers."""
    out: List[str] = []
    i = 0
    n = len(source)
    depth = 0
    while i < n:
        ch = source[i]
        ch2 = source[i : i + 2]
        if depth > 0:
            if ch2 == "(*":
                depth += 1
                i += 2
            elif ch2 == "*)":
                depth -= 1
                i += 2
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                i += 1
        else:
            if ch2 == "(*":
                depth += 1
                out.append(" ")
                i += 2
            else:
                out.append(ch)
                i += 1
    return "".join(out)


def extract_ebnf_keywords(ebnf_source: str) -> Dict[str, List[int]]:
    """Extract all lowercase-identifier keyword terminals (`'kw'` or `"kw"`)
    from EBNF productions, mapping keyword -> sorted list of line numbers."""
    cleaned = strip_ebnf_comments(ebnf_source)
    kw_lines: Dict[str, List[int]] = {}
    i = 0
    n = len(cleaned)
    line = 1
    while i < n:
        ch = cleaned[i]
        if ch == "\n":
            line += 1
            i += 1
        elif ch in ("'", '"'):
            quote = ch
            start_line = line
            i += 1
            buf: List[str] = []
            while i < n and cleaned[i] != quote:
                if cleaned[i] == "\\" and i + 1 < n:
                    buf.append(cleaned[i + 1])
                    i += 2
                else:
                    if cleaned[i] == "\n":
                        line += 1
                    buf.append(cleaned[i])
                    i += 1
            if i < n and cleaned[i] == quote:
                i += 1
            terminal = "".join(buf)
            if RE_LOWER_KW_TERMINAL.match(terminal):
                kw_lines.setdefault(terminal, []).append(start_line)
        else:
            i += 1
    return {k: sorted(set(v)) for k, v in sorted(kw_lines.items())}


def extract_tokens_json_keywords(
    data: Dict[str, object]
) -> Tuple[Set[str], Dict[str, List[str]], Dict[str, List[str]]]:
    """Collect declared keyword lexemes from `keyword_tiers`, top-level keyword
    arrays, flat `keywords`, and `tokens` entries in `tokens.json`."""
    buckets: Dict[str, List[str]] = {}
    token_tiers: Dict[str, List[str]] = {}
    all_kws: Set[str] = set()

    # 1. Nested `keyword_tiers` object (canonical tokens.json schema).
    kw_tiers_obj = data.get("keyword_tiers")
    if isinstance(kw_tiers_obj, dict):
        for tier_name, val in kw_tiers_obj.items():
            if isinstance(val, list):
                items = [str(x) for x in val]
                buckets[f"keyword_tiers.{tier_name}"] = items
                all_kws.update(items)

    # 2. Top-level categorized or flat keyword arrays.
    for key in (
        "frozen_global_keywords",
        "global_keywords",
        "contextual_keywords",
        "loop_domain_keywords",
        "keywords",
    ):
        val = data.get(key)
        if isinstance(val, list):
            items = [str(x) for x in val]
            buckets[key] = items
            all_kws.update(items)

    # 3. `tokens` array entries whose category includes "keyword".
    tokens_list = data.get("tokens")
    token_kws: List[str] = []
    if isinstance(tokens_list, list):
        for entry in tokens_list:
            if not isinstance(entry, dict):
                continue
            cat = str(entry.get("category", "")).lower()
            lex = entry.get("lexeme")
            if "keyword" in cat and isinstance(lex, str) and lex:
                token_kws.append(lex)
                all_kws.add(lex)
                tier = entry.get("tier")
                if isinstance(tier, str) and tier:
                    token_tiers.setdefault(tier, []).append(lex)
    if token_kws:
        buckets["tokens_keyword_entries"] = token_kws

    return all_kws, buckets, token_tiers


def _check_exact_tier(
    label: str,
    actual_items: List[str],
    expected_tuple: Tuple[str, ...],
    violations: List[str],
) -> None:
    expected_set = set(expected_tuple)
    actual_set = set(actual_items)
    if len(actual_items) != len(actual_set):
        seen: Set[str] = set()
        dups: List[str] = []
        for item in actual_items:
            if item in seen and item not in dups:
                dups.append(item)
            seen.add(item)
        violations.append(
            f"tokens.json `{label}` contains duplicate keyword(s): {', '.join(sorted(dups))}"
        )
    if actual_set != expected_set:
        missing = sorted(expected_set - actual_set)
        extra = sorted(actual_set - expected_set)
        violations.append(
            f"tokens.json `{label}` mismatch (expected exact {len(expected_tuple)}): "
            f"missing={missing}, extra={extra}"
        )


def check_gate3_p1_22kw_grammar_symmetry(repo_root: Path) -> GateResult:
    gate_name = "P-1 Zero-Overload 22-Keyword Self-Hosting Knee Grammar Symmetry"
    tokens_path = repo_root / TOKENS_JSON_REL
    ebnf_path = repo_root / GRAMMAR_EBNF_REL
    violations: List[str] = []

    if not tokens_path.is_file():
        violations.append(f"Missing spec file: {TOKENS_JSON_REL.as_posix()}")
    if not ebnf_path.is_file():
        violations.append(f"Missing spec file: {GRAMMAR_EBNF_REL.as_posix()}")
    if violations:
        return GateResult(
            gate_id=3,
            name=gate_name,
            passed=False,
            summary="Missing required grammar/token spec file(s)",
            violations=violations,
        )

    try:
        tokens_data = json.loads(tokens_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        return GateResult(
            gate_id=3,
            name=gate_name,
            passed=False,
            summary=f"Invalid JSON in {TOKENS_JSON_REL.as_posix()}: {exc}",
            violations=[f"JSON parse error in {TOKENS_JSON_REL.as_posix()}: {exc}"],
        )

    if not isinstance(tokens_data, dict):
        return GateResult(
            gate_id=3,
            name=gate_name,
            passed=False,
            summary=f"Top-level JSON object expected in {TOKENS_JSON_REL.as_posix()}",
            violations=[f"Top-level JSON in {TOKENS_JSON_REL.as_posix()} is not an object"],
        )

    tokens_kws, buckets, token_tiers = extract_tokens_json_keywords(tokens_data)

    # 1. Verify exact 16 global + 4 contextual + 2 loop-domain tier breakdown.
    global_sources = [
        k for k in ("keyword_tiers.global", "frozen_global_keywords", "global_keywords")
        if k in buckets
    ]
    contextual_sources = [
        k for k in ("keyword_tiers.contextual", "contextual_keywords")
        if k in buckets
    ]
    loop_domain_sources = [
        k for k in ("keyword_tiers.loop_domain", "loop_domain_keywords")
        if k in buckets
    ]

    for src in global_sources:
        _check_exact_tier(src, buckets[src], GLOBAL_16, violations)
    for src in contextual_sources:
        _check_exact_tier(src, buckets[src], CONTEXTUAL_4, violations)
    for src in loop_domain_sources:
        _check_exact_tier(src, buckets[src], LOOP_DOMAIN_2, violations)

    # Reject unexpected non-empty extra tiers inside `keyword_tiers` (e.g., legacy `for_contextual`).
    allowed_kw_tiers = {"global", "contextual", "loop_domain"}
    for key, items in sorted(buckets.items()):
        if key.startswith("keyword_tiers."):
            tier_name = key.split(".", 1)[1]
            if tier_name not in allowed_kw_tiers and items:
                violations.append(
                    f"tokens.json `{key}` is an unexpected extra keyword tier "
                    f"(expected only global/contextual/loop_domain = 16+4+2; found {sorted(set(items))})"
                )

    # Verify per-token `tier` annotations in `tokens` array when present.
    if token_tiers:
        if "global" in token_tiers:
            _check_exact_tier("tokens[tier=global]", token_tiers["global"], GLOBAL_16, violations)
        else:
            violations.append("tokens.json `tokens` keyword entries missing `tier=global` (expected 16)")
        if "contextual" in token_tiers:
            _check_exact_tier(
                "tokens[tier=contextual]", token_tiers["contextual"], CONTEXTUAL_4, violations
            )
        else:
            violations.append(
                "tokens.json `tokens` keyword entries missing `tier=contextual` (expected 4)"
            )
        if "loop_domain" in token_tiers:
            _check_exact_tier(
                "tokens[tier=loop_domain]", token_tiers["loop_domain"], LOOP_DOMAIN_2, violations
            )
        else:
            violations.append(
                "tokens.json `tokens` keyword entries missing `tier=loop_domain` (expected 2)"
            )
        for tier_name, items in sorted(token_tiers.items()):
            if tier_name not in allowed_kw_tiers:
                violations.append(
                    f"tokens.json `tokens[tier={tier_name}]` is an unexpected keyword tier "
                    f"(expected only global/contextual/loop_domain = 16+4+2; found {sorted(set(items))})"
                )

    # Ensure the 16+4+2 tier breakdown is explicitly declared in tokens.json.
    if not global_sources and "global" not in token_tiers:
        violations.append(
            "tokens.json does not declare global keyword tier (expected exact 16 global keywords)"
        )
    if not contextual_sources and "contextual" not in token_tiers:
        violations.append(
            "tokens.json does not declare contextual keyword tier (expected exact 4 contextual keywords)"
        )
    if not loop_domain_sources and "loop_domain" not in token_tiers:
        violations.append(
            "tokens.json does not declare loop_domain keyword tier (expected exact 2 loop-domain keywords)"
        )

    # Verify flat `keywords` list and `tokens` keyword entries each match exact 22.
    expected_22_tuple = GLOBAL_16 + CONTEXTUAL_4 + LOOP_DOMAIN_2
    if "keywords" in buckets:
        _check_exact_tier("keywords", buckets["keywords"], expected_22_tuple, violations)
    if "tokens_keyword_entries" in buckets:
        _check_exact_tier(
            "tokens_keyword_entries",
            buckets["tokens_keyword_entries"],
            expected_22_tuple,
            violations,
        )

    # 2. Verify exact 22-keyword union (16 global + 4 contextual + 2 loop-domain) and 0 bloated.
    missing_p1 = sorted(EXPECTED_P1_KEYWORDS - tokens_kws)
    extra_in_tokens = sorted(tokens_kws - EXPECTED_P1_KEYWORDS)
    bloated_in_tokens = [kw for kw in FORBIDDEN_BLOATED_KEYWORDS if kw in tokens_kws]

    if missing_p1:
        violations.append(
            f"tokens.json missing required P-1 22-keyword(s): {', '.join(missing_p1)}"
        )
    if bloated_in_tokens:
        violations.append(
            f"tokens.json contains forbidden bloated keyword(s): {', '.join(bloated_in_tokens)}"
        )
    non_bloated_extra = [kw for kw in extra_in_tokens if kw not in bloated_in_tokens]
    if non_bloated_extra:
        violations.append(
            f"tokens.json contains unexpected extra keyword(s) outside P-1 22-keyword knee: "
            f"{', '.join(non_bloated_extra)}"
        )

    # 3. Verify 100% 22/22 bidirectional symmetry with grammar.ebnf and 0 bloated keywords.
    ebnf_text = ebnf_path.read_text(encoding="utf-8", errors="replace")
    ebnf_kw_map = extract_ebnf_keywords(ebnf_text)
    ebnf_kws = set(ebnf_kw_map.keys())

    bloated_in_ebnf = [kw for kw in FORBIDDEN_BLOATED_KEYWORDS if kw in ebnf_kws]
    undeclared_in_ebnf = sorted(ebnf_kws - tokens_kws)
    missing_in_ebnf = sorted(tokens_kws - ebnf_kws)
    outside_p1_in_ebnf = sorted(ebnf_kws - EXPECTED_P1_KEYWORDS)
    missing_p1_in_ebnf = sorted(EXPECTED_P1_KEYWORDS - ebnf_kws)

    for kw in bloated_in_ebnf:
        lines_str = ",".join(str(ln) for ln in ebnf_kw_map[kw][:5])
        violations.append(
            f"grammar.ebnf contains forbidden bloated keyword `{kw}` (line {lines_str})"
        )
    for kw in undeclared_in_ebnf:
        lines_str = ",".join(str(ln) for ln in ebnf_kw_map[kw][:5])
        violations.append(
            f"grammar.ebnf uses keyword `{kw}` (line {lines_str}) not declared in tokens.json"
        )
    for kw in outside_p1_in_ebnf:
        if kw not in bloated_in_ebnf and kw not in undeclared_in_ebnf:
            lines_str = ",".join(str(ln) for ln in ebnf_kw_map[kw][:5])
            violations.append(
                f"grammar.ebnf uses keyword `{kw}` (line {lines_str}) outside P-1 22-keyword knee"
            )
    if missing_in_ebnf:
        violations.append(
            f"grammar.ebnf missing keyword(s) declared in tokens.json (breaks 22/22 symmetry): "
            f"{', '.join(missing_in_ebnf)}"
        )
    missing_p1_only_ebnf = [kw for kw in missing_p1_in_ebnf if kw not in missing_in_ebnf]
    if missing_p1_only_ebnf:
        violations.append(
            f"grammar.ebnf missing required P-1 22-keyword(s): {', '.join(missing_p1_only_ebnf)}"
        )

    symmetric_count = len(tokens_kws & ebnf_kws & EXPECTED_P1_KEYWORDS)
    passed = len(violations) == 0
    summary = (
        f"tokens.json={len(tokens_kws)} keywords (expected 22 = 16 global + 4 contextual + 2 loop-domain), "
        f"bloated_in_tokens={len(bloated_in_tokens)}, "
        f"grammar.ebnf={len(ebnf_kws)} keywords, "
        f"bloated_in_ebnf={len(bloated_in_ebnf)}, "
        f"symmetry={symmetric_count}/22 "
        f"(undeclared_in_ebnf={len(undeclared_in_ebnf)}, missing_in_ebnf={len(missing_in_ebnf)})"
    )
    return GateResult(
        gate_id=3,
        name=gate_name,
        passed=passed,
        summary=summary,
        details={
            "tokens_keywords_count": len(tokens_kws),
            "tokens_keywords": sorted(tokens_kws),
            "missing_p1_keywords": missing_p1,
            "bloated_in_tokens": bloated_in_tokens,
            "extra_in_tokens": extra_in_tokens,
            "ebnf_keywords_count": len(ebnf_kws),
            "ebnf_keywords": sorted(ebnf_kws),
            "bloated_in_ebnf": bloated_in_ebnf,
            "undeclared_in_ebnf": undeclared_in_ebnf,
            "missing_in_ebnf": missing_in_ebnf,
            "symmetric_keywords_count": symmetric_count,
        },
        violations=violations,
    )


# ---------------------------------------------------------------------------
# Gate 4: PROOF_MATRIX_16CELL_AND_30_THEORIES.md Audit
# ---------------------------------------------------------------------------

def strip_yaml_frontmatter(markdown_text: str) -> str:
    """Strip leading YAML frontmatter (`--- ... ---`) so frontmatter metadata
    such as `cell: I1..I5->O1..O4` does not collide with body checks."""
    if not markdown_text.startswith("---"):
        return markdown_text
    lines = markdown_text.splitlines(keepends=True)
    if not lines or lines[0].strip() != "---":
        return markdown_text
    for idx in range(1, len(lines)):
        if lines[idx].strip() == "---":
            return "".join(lines[idx + 1 :])
    return markdown_text


def _check_nonempty_file(
    repo_root: Path,
    rel_path: Path,
    label: str,
    violations: List[str],
) -> bool:
    path = repo_root / rel_path
    if not path.is_file():
        violations.append(f"Missing required {label}: {rel_path.as_posix()}")
        return False
    content = path.read_text(encoding="utf-8", errors="replace")
    if not content.strip():
        violations.append(f"Required {label} is empty: {rel_path.as_posix()}")
        return False
    return True


def check_gate4_proof_matrix_doc(repo_root: Path) -> GateResult:
    gate_name = (
        "16-Cell Proof Matrix Spec & Boundary Contracts "
        "(G-01..G-20, O1..O8, Selective Control, 5 Laws, ADR-073, EB-1..EB-3, Guides/Spine/llms.txt)"
    )
    doc_path = repo_root / PROOF_MATRIX_REL
    violations: List[str] = []

    adr073_exists = _check_nonempty_file(repo_root, ADR073_REL, "ADR file", violations)
    design_epistemology_exists = _check_nonempty_file(
        repo_root, DESIGN_EPISTEMOLOGY_REL, "design epistemology guide", violations
    )
    v01_spine_checklist_exists = _check_nonempty_file(
        repo_root, V01_SPINE_CHECKLIST_REL, "v0.1 vertical spine checklist", violations
    )

    llms_path = repo_root / LLMS_TXT_REL
    llms_exists = False
    llms_word_count: Optional[int] = None
    llms_within_limit = False
    if not llms_path.is_file():
        violations.append(f"Missing required EB-1 contract file: {LLMS_TXT_REL.as_posix()}")
    else:
        llms_text = llms_path.read_text(encoding="utf-8", errors="replace")
        llms_word_count = len(llms_text.split())
        if llms_word_count == 0:
            violations.append(f"Required EB-1 contract file is empty: {LLMS_TXT_REL.as_posix()}")
        else:
            llms_exists = True
            if llms_word_count > LLMS_TXT_MAX_WORDS:
                violations.append(
                    f"EB-1 violation: {LLMS_TXT_REL.as_posix()} has {llms_word_count} words "
                    f"(strictly must be <= {LLMS_TXT_MAX_WORDS} whitespace-delimited words)"
                )
            else:
                llms_within_limit = True

    llms_status = (
        f"{llms_word_count}/{LLMS_TXT_MAX_WORDS}w"
        if llms_word_count is not None
        else "missing"
    )

    if not doc_path.is_file():
        violations.append(f"Missing file: {PROOF_MATRIX_REL.as_posix()}")
        return GateResult(
            gate_id=4,
            name=gate_name,
            passed=False,
            summary=(
                f"Spec file missing: {PROOF_MATRIX_REL.as_posix()}; "
                f"adr073={'present' if adr073_exists else 'missing'}; "
                f"epistemology_guide={'present' if design_epistemology_exists else 'missing'}; "
                f"v01_spine_checklist={'present' if v01_spine_checklist_exists else 'missing'}; "
                f"llms_txt={llms_status}"
            ),
            details={
                "adr073_path": ADR073_REL.as_posix(),
                "adr073_exists": adr073_exists,
                "design_epistemology_path": DESIGN_EPISTEMOLOGY_REL.as_posix(),
                "design_epistemology_exists": design_epistemology_exists,
                "v01_spine_checklist_path": V01_SPINE_CHECKLIST_REL.as_posix(),
                "v01_spine_checklist_exists": v01_spine_checklist_exists,
                "llms_txt_path": LLMS_TXT_REL.as_posix(),
                "llms_txt_exists": llms_exists,
                "llms_txt_word_count": llms_word_count,
                "llms_txt_max_words": LLMS_TXT_MAX_WORDS,
                "llms_txt_within_limit": llms_within_limit,
                "found_edge_boundaries": [],
                "missing_edge_boundaries": list(EXPECTED_EDGE_BOUNDARIES),
            },
            violations=violations,
        )

    raw_text = doc_path.read_text(encoding="utf-8", errors="replace")
    body_text = strip_yaml_frontmatter(raw_text)
    lines = raw_text.splitlines()

    # 1. Verify all 20 goals (G-01..G-20) are mapped to Gift01..Gift67 in the table.
    goal_to_modules: Dict[str, List[str]] = {}
    for line in lines:
        m = RE_GOAL_ROW.match(line)
        if not m:
            continue
        goal_id = m.group(1)
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        rest = " | ".join(cells[1:]) if len(cells) > 1 else ""
        refs = [f"Gift{num}" for num in RE_GIFT_MODULE_REF.findall(rest)]
        unique_refs = list(dict.fromkeys(refs))
        if goal_id in goal_to_modules:
            goal_to_modules[goal_id] = list(
                dict.fromkeys(goal_to_modules[goal_id] + unique_refs)
            )
        else:
            goal_to_modules[goal_id] = unique_refs

    unmapped_goals: List[str] = []
    out_of_range_refs: List[str] = []
    _, discovered_leaves = discover_lean_files(repo_root)
    max_allowed_leaf = max(68, max(discovered_leaves.keys(), default=68))
    for goal_id in EXPECTED_GOALS:
        mods = goal_to_modules.get(goal_id, [])
        if not mods:
            unmapped_goals.append(goal_id)
            violations.append(
                f"Goal `{goal_id}` is missing or has no mapped `Gift*` module in "
                f"{PROOF_MATRIX_REL.as_posix()}"
            )
        else:
            for mod in mods:
                num = int(mod[4:])
                if num < 1 or num > max_allowed_leaf:
                    out_of_range_refs.append(f"{goal_id}->{mod}")
                    violations.append(
                        f"Goal `{goal_id}` references out-of-range module `{mod}` "
                        f"(expected Gift01..Gift{max_allowed_leaf:02d})"
                    )

    # 2. Verify all 8 global objectives (O1..O8) are mapped in the document body.
    found_objectives: List[str] = []
    missing_objectives: List[str] = []
    for label, pattern in OBJECTIVE_PATTERNS:
        if pattern.search(body_text):
            found_objectives.append(label)
        else:
            missing_objectives.append(label)
            violations.append(
                f"Missing global objective `{label}` in {PROOF_MATRIX_REL.as_posix()}"
            )

    # 3. Verify Selective Control is explicitly documented.
    has_selective_control = bool(RE_SELECTIVE_CONTROL.search(body_text))
    if not has_selective_control:
        violations.append(
            f"Missing `Selective Control` coverage in {PROOF_MATRIX_REL.as_posix()}"
        )

    # 4. Verify all 5 Impossibility Laws are explicitly mapped.
    found_laws: List[str] = []
    missing_laws: List[str] = []
    for label, pattern in IMPOSSIBILITY_LAW_PATTERNS:
        if pattern.search(body_text):
            found_laws.append(label)
        else:
            missing_laws.append(label)
            violations.append(
                f"Missing Impossibility Law `{label}` in {PROOF_MATRIX_REL.as_posix()}"
            )

    # 5. Verify Edge Boundaries (EB-1, EB-2, EB-3) are mapped in the document body.
    found_edge_boundaries: List[str] = []
    missing_edge_boundaries: List[str] = []
    for eb_id, pattern in EDGE_BOUNDARY_PATTERNS:
        if pattern.search(body_text):
            found_edge_boundaries.append(eb_id)
        else:
            missing_edge_boundaries.append(eb_id)
            violations.append(
                f"Missing Edge Boundary mapping `{eb_id}` in {PROOF_MATRIX_REL.as_posix()}"
            )

    mapped_count = len(EXPECTED_GOALS) - len(unmapped_goals)
    passed = len(violations) == 0
    summary = (
        f"{mapped_count}/20 goals (G-01..G-20) mapped; "
        f"{len(found_objectives)}/8 global objectives (O1..O8); "
        f"selective_control={'yes' if has_selective_control else 'no'}; "
        f"{len(found_laws)}/5 impossibility laws; "
        f"adr073={'present' if adr073_exists else 'missing'}; "
        f"epistemology_guide={'present' if design_epistemology_exists else 'missing'}; "
        f"v01_spine_checklist={'present' if v01_spine_checklist_exists else 'missing'}; "
        f"llms_txt={llms_status}; "
        f"{len(found_edge_boundaries)}/3 edge boundaries (EB-1..EB-3)"
    )
    return GateResult(
        gate_id=4,
        name=gate_name,
        passed=passed,
        summary=summary,
        details={
            "mapped_goals_count": mapped_count,
            "unmapped_goals": unmapped_goals,
            "out_of_range_refs": out_of_range_refs,
            "found_objectives": found_objectives,
            "missing_objectives": missing_objectives,
            "has_selective_control": has_selective_control,
            "found_impossibility_laws": found_laws,
            "missing_impossibility_laws": missing_laws,
            "adr073_path": ADR073_REL.as_posix(),
            "adr073_exists": adr073_exists,
            "design_epistemology_path": DESIGN_EPISTEMOLOGY_REL.as_posix(),
            "design_epistemology_exists": design_epistemology_exists,
            "v01_spine_checklist_path": V01_SPINE_CHECKLIST_REL.as_posix(),
            "v01_spine_checklist_exists": v01_spine_checklist_exists,
            "llms_txt_path": LLMS_TXT_REL.as_posix(),
            "llms_txt_exists": llms_exists,
            "llms_txt_word_count": llms_word_count,
            "llms_txt_max_words": LLMS_TXT_MAX_WORDS,
            "llms_txt_within_limit": llms_within_limit,
            "found_edge_boundaries": found_edge_boundaries,
            "missing_edge_boundaries": missing_edge_boundaries,
        },
        violations=violations,
    )


# ---------------------------------------------------------------------------
# CLI Entrypoint
# ---------------------------------------------------------------------------

def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    default_root = Path(__file__).resolve().parent.parent
    parser = argparse.ArgumentParser(
        description=(
            "Pure-Python static verification gate for the Gift 16-Cell Proof Matrix "
            "(Gift01..Gift68), Universal forall-L Pareto Frontier, and P-1 Zero-Overload "
            "22-Keyword Self-Hosting Knee Grammar."
        )
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=default_root,
        help="Path to the Gift repository root (default: parent of scripts/).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON summary to stdout.",
    )
    return parser.parse_args(argv)


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = parse_args(argv)
    repo_root = args.repo_root.resolve()

    results: List[GateResult] = [
        check_gate1_lean_modules(repo_root),
        check_gate2_universal_pareto_and_interconnection(repo_root),
        check_gate3_p1_22kw_grammar_symmetry(repo_root),
        check_gate4_proof_matrix_doc(repo_root),
    ]

    all_passed = all(r.passed for r in results)

    if args.json:
        payload = {
            "passed": all_passed,
            "gates": [
                {
                    "gate_id": r.gate_id,
                    "name": r.name,
                    "passed": r.passed,
                    "summary": r.summary,
                    "details": r.details,
                    "violations": r.violations,
                }
                for r in results
            ],
        }
        print(json.dumps(payload, ensure_ascii=False, indent=2))
    else:
        print("=== Gift 16-Cell Proof Matrix & Universal Pareto Gate ===")
        for r in results:
            tag = "PASS" if r.passed else "FAIL"
            print(f"[{tag}] Gate {r.gate_id}: {r.name}")
            print(f"       {r.summary}")
            for v in r.violations[:20]:
                print(f"       - {v}")
            if len(r.violations) > 20:
                print(f"       - ... and {len(r.violations) - 20} more violation(s)")
        passed_count = sum(1 for r in results if r.passed)
        print(
            f"=== Result: {'PASS' if all_passed else 'FAIL'} "
            f"({passed_count}/{len(results)} gates passed) ==="
        )

    return 0 if all_passed else 1


if __name__ == "__main__":
    sys.exit(main())
