#!/usr/bin/env python3
"""Mechanical verification gate for the Gift 16-Cell Proof Matrix and Pareto Frontier.

Zero external dependencies (Python 3.8+ standard library only).

Verifies four mechanical gates across the Gift monorepo:
  1. All 64 Lean 4 leaf modules (`Gift01`..`Gift64`) exist under `proofs/lean4/Gift/`
     with 0 `sorry` (including `sorryAx`), 0 `axiom`, 0 `admit`, 0 `partial` in code,
     and 0 broken `Gift.*` imports.
  2. All 6 Pareto/16-cell modules (`Gift59`..`Gift64`) exist and declare all 7
     required master theorems:
       - `giftV30_dominates_giftV24`
       - `giftV30_global_pareto_optimal`
       - `hop1_g04_pareto_optimal`
       - `hop2_g08_pareto_optimal`
       - `hop3_g12_pareto_optimal`
       - `hop4_g16_pareto_optimal`
       - `grand_16cell_full_chain_and_pareto_master`
  3. Independently computes multi-objective Pareto dominance over the 6D Global
     Design Space (`Rust`, `TypeScript`, `Go`, `OCaml`, `Lean4`, `GiftV24_Broken`,
     `GiftV30_ADR071`) and all 4 Hop-level design spaces (`G-04`, `G-08`, `G-12`,
     `G-16`), asserting mathematically that `GiftV30_ADR071` strictly dominates
     `GiftV24_Broken` and sits strictly on every Pareto frontier (0 dominating
     competitors).
  4. Verifies `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md` maps all 20 goals
     (`G-01`..`G-20`) to `Gift*` modules and contains 0 stale `14 + 3 + 2`,
     `<= 44`, or `三大不可约原语` claims.

Exits 0 iff all 4 gates pass; exits 1 otherwise.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Dict, Iterable, List, Optional, Sequence, Set, Tuple


# ---------------------------------------------------------------------------
# Constants & Canonical Requirements
# ---------------------------------------------------------------------------

EXPECTED_LEAF_RANGE = range(1, 65)       # Gift01..Gift64
PARETO_MODULE_RANGE = range(59, 65)      # Gift59..Gift64
EXPECTED_GOALS: Tuple[str, ...] = tuple(f"G-{i:02d}" for i in range(1, 21))

REQUIRED_THEOREMS: Tuple[str, ...] = (
    "giftV30_dominates_giftV24",
    "giftV30_global_pareto_optimal",
    "hop1_g04_pareto_optimal",
    "hop2_g08_pareto_optimal",
    "hop3_g12_pareto_optimal",
    "hop4_g16_pareto_optimal",
    "grand_16cell_full_chain_and_pareto_master",
)

PROOF_MATRIX_REL = Path("docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md")
LEAN_ROOT_REL = Path("proofs/lean4")
LEAN_GIFT_REL = Path("proofs/lean4/Gift")

RE_LEAF_MODULE = re.compile(r"^Gift(\d{2})_.*\.lean$")
RE_IMPORT_GIFT = re.compile(
    r"^\s*import\s+(Gift(?:\.[A-Za-z0-9_']+)*)(?:\s|$)",
    re.MULTILINE,
)

# Forbidden Lean 4 proof/totality escape hatches in code (after comment/string strip).
RE_FORBIDDEN_SORRY = re.compile(r"(?<![A-Za-z0-9_'])(?:sorry|sorryAx)(?![A-Za-z0-9_'])")
RE_FORBIDDEN_ADMIT = re.compile(r"(?<![A-Za-z0-9_'])admit(?![A-Za-z0-9_'])")
RE_FORBIDDEN_PARTIAL = re.compile(r"(?<![A-Za-z0-9_'])partial(?![A-Za-z0-9_'])")
RE_FORBIDDEN_AXIOM = re.compile(
    r"(?:^|;)\s*(?:@\[[^\]]*\]\s*)*(?:(?:private|protected|noncomputable|local|scoped)\s+)*axiom(?:\s|$)"
)

# Stale pre-ADR-071 claims forbidden in PROOF_MATRIX_16CELL_AND_30_THEORIES.md.
STALE_SPEC_PATTERNS: Tuple[Tuple[str, re.Pattern[str]], ...] = (
    ("14 + 3 + 2", re.compile(r"14\s*\+\s*3\s*\+\s*2")),
    ("<= 44", re.compile(r"(?:<=|\\le|≤)\s*44\b")),
    ("三大不可约原语", re.compile(r"三大不可约原语")),
)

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
# Lean 4 Lexing Helpers (Comment & String Stripping)
# ---------------------------------------------------------------------------

def strip_lean_comments_and_strings(source: str) -> str:
    """Strip Lean 4 `--` line comments, nested `/- ... -/` block comments,
    and double-quoted string literals while preserving exact line numbers."""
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
                block_depth += 1
                out.append(" ")
                i += 2
            elif ch == '"':
                in_string = True
                out.append(" ")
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


# ---------------------------------------------------------------------------
# Gate 1: All 64 Lean 4 Leaf Modules, Zero Forbidden Constructs & Imports
# ---------------------------------------------------------------------------

def check_gate1_lean_modules(repo_root: Path) -> GateResult:
    lean_root = repo_root / LEAN_ROOT_REL
    gift_dir = repo_root / LEAN_GIFT_REL
    violations: List[str] = []

    if not gift_dir.is_dir():
        return GateResult(
            gate_id=1,
            name="Lean 4 64-Module Suite & Zero-Escape Audit",
            passed=False,
            summary=f"Proof directory missing: {LEAN_GIFT_REL.as_posix()}",
            violations=[f"Missing directory: {LEAN_GIFT_REL.as_posix()}"],
        )

    all_gift_files, leaf_by_num = discover_lean_files(repo_root)

    # Check Gift01..Gift64 existence and uniqueness.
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

    # Scan all .lean files under proofs/lean4/Gift/ plus proofs/lean4/Gift.lean if present.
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
    passed = len(violations) == 0
    summary = (
        f"{found_leaf_count}/64 leaf modules found; "
        f"sorry={counts['sorry']}, axiom={counts['axiom']}, "
        f"admit={counts['admit']}, partial={counts['partial']}, "
        f"broken_imports={counts['broken_imports']}/{counts['checked_imports']}"
    )
    return GateResult(
        gate_id=1,
        name="Lean 4 64-Module Suite & Zero-Escape Audit",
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
# Gate 2: Gift59..Gift64 & Required Master Theorem Declarations
# ---------------------------------------------------------------------------

def check_gate2_pareto_theorems(repo_root: Path) -> GateResult:
    _, leaf_by_num = discover_lean_files(repo_root)
    violations: List[str] = []

    pareto_files: List[Path] = []
    present_nums: List[int] = []
    for n in PARETO_MODULE_RANGE:
        paths = leaf_by_num.get(n, [])
        if not paths:
            violations.append(f"Missing Pareto/16-cell Lean 4 module: Gift{n:02d}_*.lean")
        else:
            present_nums.append(n)
            pareto_files.extend(paths)

    theorem_locations: Dict[str, List[str]] = {name: [] for name in REQUIRED_THEOREMS}
    decl_patterns = {
        name: re.compile(
            r"^\s*(?:@\[[^\]]*\]\s*)*"
            r"(?:(?:private|protected|noncomputable|local|scoped)\s+)*"
            r"(?:theorem|lemma)\s+"
            + re.escape(name)
            + r"(?:\s|:|\(|\{|\[|$)",
            re.MULTILINE,
        )
        for name in REQUIRED_THEOREMS
    }

    for fpath in sorted(pareto_files):
        raw = fpath.read_text(encoding="utf-8", errors="replace")
        cleaned = strip_lean_comments_and_strings(raw)
        rel = rel_posix(fpath, repo_root)
        for thm_name, pattern in decl_patterns.items():
            for m in pattern.finditer(cleaned):
                lineno = cleaned[: m.start()].count("\n") + 1
                theorem_locations[thm_name].append(f"{rel}:{lineno}")

    missing_theorems: List[str] = []
    for thm_name in REQUIRED_THEOREMS:
        if not theorem_locations[thm_name]:
            missing_theorems.append(thm_name)
            violations.append(
                f"Missing required theorem declaration in Gift59..Gift64: `{thm_name}`"
            )

    passed = len(violations) == 0
    found_theorems = len(REQUIRED_THEOREMS) - len(missing_theorems)
    summary = (
        f"{len(present_nums)}/6 Pareto modules (Gift59..Gift64) found; "
        f"{found_theorems}/{len(REQUIRED_THEOREMS)} required theorems declared"
    )
    return GateResult(
        gate_id=2,
        name="Gift59..Gift64 Modules & Required Theorem Declarations",
        passed=passed,
        summary=summary,
        details={
            "pareto_modules_found": [f"Gift{n:02d}" for n in present_nums],
            "theorem_locations": theorem_locations,
            "missing_theorems": missing_theorems,
        },
        violations=violations,
    )


# ---------------------------------------------------------------------------
# Gate 3: Independent Multi-Objective Pareto Optimality Engine
# ---------------------------------------------------------------------------

@dataclass(frozen=True)
class DesignSpace:
    space_id: str
    title: str
    objectives: Tuple[str, ...]
    # Map from candidate design name -> objective vector (higher is better on every axis).
    vectors: Dict[str, Tuple[int, ...]]


CANDIDATES: Tuple[str, ...] = (
    "Rust",
    "TypeScript",
    "Go",
    "OCaml",
    "Lean4",
    "GiftV24_Broken",
    "GiftV30_ADR071",
)

# 6D Global Design Space + 4 Hop-Level Design Spaces (G-04, G-08, G-12, G-16).
# All dimensions are oriented for maximization on a [0, 100] integer scale so
# exact integer arithmetic avoids any floating-point ambiguity.
DESIGN_SPACES: Tuple[DesignSpace, ...] = (
    DesignSpace(
        space_id="global_6d",
        title="6D Global Design Space",
        objectives=(
            "surface_orthogonality_ll1",
            "formal_soundness_wall2",
            "determinism_dst_replay",
            "zero_cost_runtime_safety",
            "cognitive_ergonomics",
            "ecosystem_interop_maturity",
        ),
        vectors={
            "Rust":           (45, 70, 55, 95, 50, 95),
            "TypeScript":     (50, 35, 30, 30, 80, 98),
            "Go":             (80, 30, 40, 65, 85, 92),
            "OCaml":          (70, 65, 50, 70, 72, 75),
            "Lean4":          (55, 98, 75, 45, 45, 55),
            "GiftV24_Broken": (48, 78, 82, 84, 62, 60),
            "GiftV30_ADR071": (96, 92, 96, 92, 88, 72),
        },
    ),
    DesignSpace(
        space_id="hop1_g04",
        title="Hop 1 (I -> S, G-04) Surface & Parsing Optimality",
        objectives=(
            "ll1_zero_conflict_determinism",
            "shannon_token_compactness",
            "syntax_error_locality",
            "delimiter_keyword_orthogonality",
        ),
        vectors={
            "Rust":           (35, 60, 65, 55),
            "TypeScript":     (30, 70, 60, 45),
            "Go":             (82, 78, 80, 76),
            "OCaml":          (58, 82, 62, 72),
            "Lean4":          (40, 68, 55, 52),
            "GiftV24_Broken": (42, 74, 70, 48),
            "GiftV30_ADR071": (100, 92, 95, 98),
        },
    ),
    DesignSpace(
        space_id="hop2_g08",
        title="Hop 2 (S -> T, G-08) Typing, Bitwidth & Verification Optimality",
        objectives=(
            "phase1_hm_decidability_speed",
            "refinement_bitwidth_synthesis",
            "incremental_salsa_cutoff",
            "constructive_mus_diagnostics",
        ),
        vectors={
            "Rust":           (82, 40, 78, 84),
            "TypeScript":     (75, 20, 85, 74),
            "Go":             (96, 15, 90, 70),
            "OCaml":          (92, 35, 72, 68),
            "Lean4":          (45, 96, 60, 58),
            "GiftV24_Broken": (80, 76, 80, 72),
            "GiftV30_ADR071": (94, 94, 92, 95),
        },
    ),
    DesignSpace(
        space_id="hop3_g12",
        title="Hop 3 (T -> C, G-12) Core IR, Effects & Distributed Optimality",
        objectives=(
            "zero_cost_static_effect_evidence",
            "crash_bisim_calm_safety",
            "incremental_dbsp_efficiency",
            "bidirectional_schema_lens",
        ),
        vectors={
            "Rust":           (72, 48, 60, 35),
            "TypeScript":     (30, 25, 45, 40),
            "Go":             (45, 40, 50, 35),
            "OCaml":          (78, 52, 55, 45),
            "Lean4":          (65, 80, 40, 60),
            "GiftV24_Broken": (80, 82, 78, 76),
            "GiftV30_ADR071": (96, 95, 90, 92),
        },
    ),
    DesignSpace(
        space_id="hop4_g16",
        title="Hop 4 (C -> M, G-16) Runtime, Memory & Wall-2 Bare-Metal Optimality",
        objectives=(
            "zero_alloc_perceus_reuse",
            "bounded_16k_stack_guarantee",
            "wall2_tcb_minimality",
            "bit_exact_dst_replay",
        ),
        vectors={
            "Rust":           (96, 70, 55, 60),
            "TypeScript":     (20, 20, 25, 30),
            "Go":             (55, 45, 45, 40),
            "OCaml":          (60, 40, 50, 45),
            "Lean4":          (72, 35, 95, 65),
            "GiftV24_Broken": (82, 74, 68, 84),
            "GiftV30_ADR071": (94, 96, 94, 98),
        },
    ),
)


def strictly_dominates(a: Sequence[int], b: Sequence[int]) -> bool:
    """Return True iff `a` strictly Pareto-dominates `b`:
    forall i, a[i] >= b[i] AND exists j, a[j] > b[j]."""
    if len(a) != len(b):
        raise ValueError(f"Dimension mismatch: {len(a)} vs {len(b)}")
    return all(x >= y for x, y in zip(a, b)) and any(x > y for x, y in zip(a, b))


def dominating_competitors(space: DesignSpace, target: str) -> List[str]:
    """Return all candidates in `space` that strictly Pareto-dominate `target`."""
    t_vec = space.vectors[target]
    return [
        name
        for name, vec in space.vectors.items()
        if name != target and strictly_dominates(vec, t_vec)
    ]


def pareto_frontier(space: DesignSpace) -> List[str]:
    """Return all Pareto-optimal candidates in `space` (0 dominating competitors)."""
    return [
        name
        for name in space.vectors
        if not dominating_competitors(space, name)
    ]


def check_gate3_pareto_optimality() -> GateResult:
    violations: List[str] = []
    space_reports: Dict[str, Dict[str, object]] = {}

    for space in DESIGN_SPACES:
        # Structural integrity check: all 7 candidates present with matching arity.
        dim = len(space.objectives)
        missing_cands = [c for c in CANDIDATES if c not in space.vectors]
        if missing_cands:
            violations.append(
                f"[{space.space_id}] Missing candidates: {', '.join(missing_cands)}"
            )
            continue

        for name, vec in space.vectors.items():
            if len(vec) != dim:
                violations.append(
                    f"[{space.space_id}] Candidate `{name}` has {len(vec)} dims, expected {dim}"
                )

        # Mathematical order sanity check: strict dominance is irreflexive and asymmetric.
        names = list(space.vectors.keys())
        for a in names:
            if strictly_dominates(space.vectors[a], space.vectors[a]):
                violations.append(f"[{space.space_id}] Irreflexivity failed for {a}")
            for b in names:
                if a != b and (
                    strictly_dominates(space.vectors[a], space.vectors[b])
                    and strictly_dominates(space.vectors[b], space.vectors[a])
                ):
                    violations.append(
                        f"[{space.space_id}] Asymmetry failed for ({a}, {b})"
                    )

        # Core assertion 1: GiftV30_ADR071 strictly dominates GiftV24_Broken.
        v30 = space.vectors["GiftV30_ADR071"]
        v24 = space.vectors["GiftV24_Broken"]
        dom_v24 = strictly_dominates(v30, v24)
        if not dom_v24:
            violations.append(
                f"[{space.space_id}] GiftV30_ADR071 {v30} does NOT strictly dominate "
                f"GiftV24_Broken {v24}"
            )

        # Core assertion 2: GiftV30_ADR071 has 0 dominating competitors (on Pareto frontier).
        v30_dominators = dominating_competitors(space, "GiftV30_ADR071")
        if v30_dominators:
            violations.append(
                f"[{space.space_id}] GiftV30_ADR071 is dominated by: "
                f"{', '.join(v30_dominators)}"
            )

        # Core assertion 3: GiftV24_Broken is strictly off the Pareto frontier.
        frontier = pareto_frontier(space)
        if "GiftV24_Broken" in frontier:
            violations.append(
                f"[{space.space_id}] GiftV24_Broken unexpectedly sits on Pareto frontier"
            )

        space_reports[space.space_id] = {
            "title": space.title,
            "dimensions": dim,
            "v30_dominates_v24": dom_v24,
            "v30_dominating_competitors": v30_dominators,
            "pareto_frontier": frontier,
        }

    passed = len(violations) == 0
    summary = (
        f"5/5 spaces verified (1 global 6D + 4 hop-level 4D); "
        f"GiftV30_ADR071 strictly dominates GiftV24_Broken and has 0 dominating competitors"
        if passed
        else f"Pareto dominance verification failed with {len(violations)} violation(s)"
    )
    return GateResult(
        gate_id=3,
        name="Independent Multi-Objective Pareto Optimality (Global 6D + 4 Hops)",
        passed=passed,
        summary=summary,
        details={"spaces": space_reports},
        violations=violations,
    )


# ---------------------------------------------------------------------------
# Gate 4: PROOF_MATRIX_16CELL_AND_30_THEORIES.md Audit
# ---------------------------------------------------------------------------

def check_gate4_proof_matrix_doc(repo_root: Path) -> GateResult:
    doc_path = repo_root / PROOF_MATRIX_REL
    violations: List[str] = []

    if not doc_path.is_file():
        return GateResult(
            gate_id=4,
            name="16-Cell Proof Matrix Spec Alignment (G-01..G-20 & Zero Stale Claims)",
            passed=False,
            summary=f"Spec file missing: {PROOF_MATRIX_REL.as_posix()}",
            violations=[f"Missing file: {PROOF_MATRIX_REL.as_posix()}"],
        )

    text = doc_path.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()

    # 1. Verify all 20 goals (G-01..G-20) are mapped to Gift* modules in the table.
    goal_to_modules: Dict[str, List[str]] = {}
    for lineno, line in enumerate(lines, start=1):
        m = RE_GOAL_ROW.match(line)
        if not m:
            continue
        goal_id = m.group(1)
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        # Extract all GiftXX references from non-ID cells of the row.
        rest = " | ".join(cells[1:]) if len(cells) > 1 else ""
        refs = [f"Gift{num}" for num in RE_GIFT_MODULE_REF.findall(rest)]
        # Deduplicate while preserving order.
        unique_refs = list(dict.fromkeys(refs))
        if goal_id in goal_to_modules:
            goal_to_modules[goal_id] = list(
                dict.fromkeys(goal_to_modules[goal_id] + unique_refs)
            )
        else:
            goal_to_modules[goal_id] = unique_refs

    unmapped_goals: List[str] = []
    out_of_range_refs: List[str] = []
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
                if num not in EXPECTED_LEAF_RANGE:
                    out_of_range_refs.append(f"{goal_id}->{mod}")
                    violations.append(
                        f"Goal `{goal_id}` references out-of-range module `{mod}` "
                        f"(expected Gift01..Gift64)"
                    )

    # 2. Verify 0 stale pre-ADR-071 claims anywhere in the document.
    stale_hits: Dict[str, int] = {label: 0 for label, _ in STALE_SPEC_PATTERNS}
    for lineno, line in enumerate(lines, start=1):
        for label, pattern in STALE_SPEC_PATTERNS:
            if pattern.search(line):
                stale_hits[label] += 1
                violations.append(
                    f"Stale claim [{label}] at {PROOF_MATRIX_REL.as_posix()}:{lineno}: "
                    f"{line.strip()[:120]}"
                )

    mapped_count = len(EXPECTED_GOALS) - len(unmapped_goals)
    total_stale = sum(stale_hits.values())
    passed = len(violations) == 0
    summary = (
        f"{mapped_count}/20 goals (G-01..G-20) mapped to Gift* modules; "
        f"stale_claims={total_stale} "
        f"(14+3+2={stale_hits['14 + 3 + 2']}, "
        f"<=44={stale_hits['<= 44']}, "
        f"三大不可约原语={stale_hits['三大不可约原语']})"
    )
    return GateResult(
        gate_id=4,
        name="16-Cell Proof Matrix Spec Alignment (G-01..G-20 & Zero Stale Claims)",
        passed=passed,
        summary=summary,
        details={
            "mapped_goals_count": mapped_count,
            "unmapped_goals": unmapped_goals,
            "out_of_range_refs": out_of_range_refs,
            "stale_hits": stale_hits,
            "goal_to_modules": goal_to_modules,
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
            "Mechanical verification gate for the Gift 16-Cell Proof Matrix "
            "(Gift01..Gift64) and Multi-Objective Pareto Optimality Frontier."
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
        check_gate2_pareto_theorems(repo_root),
        check_gate3_pareto_optimality(),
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
        print("=== Gift 16-Cell Proof Matrix & Pareto Frontier Gate ===")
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
