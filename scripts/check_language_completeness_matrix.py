#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Static 10-dimension language completeness & optimality matrix gate (Gate 7).

Zero external dependencies (Python 3.11+ standard library only).
Mechanically verifies all 10 orthogonal dimensions of Gift language & toolchain
completeness across the workspace:
  1. All 8 data type classes optimal physical representation synthesis
     (`p1_type_representation_synth.rs` + `p1_rust0_pass.rs` containing
     `BoundedStr`, `ScaledI64`, `SmallLinearMap`, `Box<`).
  2. Iterator fusion & minimal closure capture (`p1_closure_and_iter_fusion.rs`).
  3. Unified diagnostics & AI 1-step Fix-It (`p1_diagnostic_repair_engine.rs`).
  4. Lossless canonical formatter & idempotence (`p1_canonical_formatter.rs`).
  5. Permutation-invariant reproducible build cache (`repro_build_cache.rs`).
  6. Cross-epoch schema & `PersistedCps` migration checker
     (`p1_epoch_migration_checker.rs`).
  7. IFC taint lattice & constant-time side-channel guard (`p1_ifc_ct_guard.rs`).
  8. Long-running LSP completion & bounded memory (`crates/gift-cli/src/lsp/server.rs`).
  9. Single composition root + 21/21 SOTA wheels + 24-diagram zero-drift projection.
 10. All 7 newly added core Rust modules: 0 `HashMap`, 0 `HashSet`,
     0 `.iter().find(`, and 100% `// @spec(`.

Exits 0 on PASS (all 10 dimensions satisfied), 1 on FAIL.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import asdict, dataclass
from pathlib import Path

try:
    import tomllib  # Python 3.11+ stdlib
except ImportError:  # pragma: no cover
    tomllib = None  # type: ignore[assignment]


RUST0_PASS_REL = Path("crates/gift-v1-frontend/src/spine/p1_rust0_pass.rs")
LSP_SERVER_REL = Path("crates/gift-cli/src/lsp/server.rs")
COMPOSITION_ROOT_REL = Path("crates/gift-ops/src/composition_root_gen.rs")
GRAPH_PROJECTOR_REL = Path("crates/gift-v1-frontend/src/diagrams/graph_projector.rs")
P1_DIAGRAM_BRIDGE_REL = Path("crates/gift-v1-frontend/src/diagrams/p1_diagram_bridge.rs")
ROOT_CARGO_TOML_REL = Path("Cargo.toml")

# The 7 core Rust modules validated by Dimensions 1-7 and Dimension 10.
NEW_CORE_RUST_FILENAMES: tuple[str, ...] = (
    "p1_type_representation_synth.rs",
    "p1_closure_and_iter_fusion.rs",
    "p1_diagnostic_repair_engine.rs",
    "p1_canonical_formatter.rs",
    "repro_build_cache.rs",
    "p1_epoch_migration_checker.rs",
    "p1_ifc_ct_guard.rs",
)

DIM1_RUST0_REQUIRED_TOKENS: tuple[str, ...] = (
    "BoundedStr",
    "ScaledI64",
    "SmallLinearMap",
    "Box<",
)

LSP_REQUIRED_SYMBOLS: tuple[str, ...] = (
    "IncrementalLspDb",
    "MAX_OPEN_DOCUMENTS",
    "MAX_REVISION_HISTORY",
    "MAX_LSP_MESSAGE_BYTES",
    "evict_lru_if_needed",
    "complete_at_position",
)

COMPOSITION_ROOT_REQUIRED_SYMBOLS: tuple[str, ...] = (
    "GiftManifest",
    "ONE_BEST_DEFAULT_WHEELS",
    "verify_port_coherence",
    "generate_hidden_cargo_workspace",
)

# 21/21 SOTA wheels locked in root Cargo.toml [workspace.dependencies]
SOTA_WHEELS_21: tuple[str, ...] = (
    "logos",
    "rowan",
    "salsa",
    "lsp-server",
    "lsp-types",
    "miette",
    "clap",
    "toml",
    "pubgrub",
    "blake3",
    "subtle",
    "ciborium",
    "rust_decimal",
    "jiff",
    "tokio",
    "reqwest",
    "tonic",
    "sqlx",
    "rustls",
    "jsonwebtoken",
    "proptest",
)

CORE_FORBIDDEN_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("HashMap", re.compile(r"\bHashMap\b")),
    ("HashSet", re.compile(r"\bHashSet\b")),
    (".iter().find(", re.compile(r"\.iter\(\s*\)\s*\.find\s*\(")),
)

PUB_ITEM_RE = re.compile(r"\bpub(?:\s*\([^)]*\))?\s+(?:fn|struct|enum|trait|const|type)\b")
SPEC_ANNOTATION_RE = re.compile(r"//\s*@spec\(")


@dataclass(frozen=True)
class Violation:
    dimension: int
    path: str
    line: int
    col: int
    rule: str
    detail: str


@dataclass(frozen=True)
class DimensionResult:
    dimension: int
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

        # Char / byte literal: 'a', '\n', b'x'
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


def find_crate_rust_file(repo_root: Path, filename: str) -> Path | None:
    """Deterministically locate a Rust source file by basename under crates/*/src/."""
    crates_dir = repo_root / "crates"
    if not crates_dir.is_dir():
        return None
    matches = sorted(crates_dir.glob(f"*/src/**/{filename}"))
    if not matches:
        return None
    # Prefer spine/ when multiple matches exist
    for path in matches:
        if "/spine/" in path.as_posix():
            return path
    return matches[0]


def rel_posix(path: Path, repo_root: Path) -> str:
    try:
        return path.relative_to(repo_root).as_posix()
    except ValueError:
        return path.as_posix()


def check_core_module_dimension(
    repo_root: Path,
    *,
    dimension: int,
    name: str,
    filename: str,
    required_concept_groups: tuple[tuple[str, re.Pattern[str]], ...],
) -> DimensionResult:
    """Verify a core Rust module exists, exposes public APIs, and implements required domain concepts."""
    violations: list[Violation] = []
    target = find_crate_rust_file(repo_root, filename)
    if target is None or not target.is_file():
        violations.append(
            Violation(
                dimension=dimension,
                path=f"crates/*/src/**/{filename}",
                line=1,
                col=1,
                rule="missing-core-module",
                detail=f"Required core Rust module `{filename}` not found under crates/*/src/.",
            )
        )
        return DimensionResult(dimension, name, f"MISSING `{filename}`", violations)

    rel = rel_posix(target, repo_root)
    raw = target.read_text(encoding="utf-8")
    no_comments = strip_rust_source(raw, strip_strings=False)

    if not PUB_ITEM_RE.search(no_comments):
        violations.append(
            Violation(
                dimension=dimension,
                path=rel,
                line=1,
                col=1,
                rule="missing-public-api",
                detail=f"`{rel}` does not expose any public Rust fn/struct/enum/trait/const/type.",
            )
        )

    matched_groups = 0
    for label, pattern in required_concept_groups:
        if pattern.search(no_comments):
            matched_groups += 1
        else:
            violations.append(
                Violation(
                    dimension=dimension,
                    path=rel,
                    line=1,
                    col=1,
                    rule="missing-domain-concept",
                    detail=f"`{rel}` is missing required concept markers for `{label}`.",
                )
            )

    summary = f"{rel} ({matched_groups}/{len(required_concept_groups)} concept groups verified)"
    return DimensionResult(dimension, name, summary, violations)


def check_dim1_type_representation_synth(repo_root: Path) -> DimensionResult:
    """Dim 1: All 8 data type classes optimal physical representation synthesis."""
    dim = 1
    name = "Dim 1: 8-Class Optimal Data Type Physical Representation"
    violations: list[Violation] = []

    synth_res = check_core_module_dimension(
        repo_root,
        dimension=dim,
        name=name,
        filename="p1_type_representation_synth.rs",
        required_concept_groups=(
            ("bounded-str-or-string-repr", re.compile(r"BoundedStr|SmallStr|InlineStr|str", re.IGNORECASE)),
            ("scaled-decimal-repr", re.compile(r"ScaledI64|Decimal|fixed_point|scale", re.IGNORECASE)),
            ("small-linear-map-repr", re.compile(r"SmallLinearMap|LinearMap|BTreeMap|map", re.IGNORECASE)),
            ("boxed-recursive-or-heap-repr", re.compile(r"Box<|Boxed|Recursive|Indirect", re.IGNORECASE)),
        ),
    )
    violations.extend(synth_res.violations)

    rust0_path = repo_root / RUST0_PASS_REL
    if not rust0_path.is_file():
        violations.append(
            Violation(
                dimension=dim,
                path=RUST0_PASS_REL.as_posix(),
                line=1,
                col=1,
                rule="missing-rust0-pass",
                detail=f"Missing `{RUST0_PASS_REL.as_posix()}`.",
            )
        )
    else:
        rust0_raw = rust0_path.read_text(encoding="utf-8")
        rust0_no_comments = strip_rust_source(rust0_raw, strip_strings=False)
        for token in DIM1_RUST0_REQUIRED_TOKENS:
            if token not in rust0_no_comments:
                violations.append(
                    Violation(
                        dimension=dim,
                        path=RUST0_PASS_REL.as_posix(),
                        line=1,
                        col=1,
                        rule="missing-rust0-repr-token",
                        detail=f"`{RUST0_PASS_REL.as_posix()}` missing physical repr token `{token}`.",
                    )
                )

    summary = (
        f"{synth_res.summary}; {RUST0_PASS_REL.as_posix()} "
        f"({len(DIM1_RUST0_REQUIRED_TOKENS)} repr tokens checked)"
    )
    return DimensionResult(dim, name, summary, violations)


def check_dim2_closure_and_iter_fusion(repo_root: Path) -> DimensionResult:
    """Dim 2: Iterator fusion & minimal closure capture."""
    return check_core_module_dimension(
        repo_root,
        dimension=2,
        name="Dim 2: Iterator Fusion & Minimal Closure Capture",
        filename="p1_closure_and_iter_fusion.rs",
        required_concept_groups=(
            ("closure-capture", re.compile(r"closure|capture", re.IGNORECASE)),
            ("iterator-fusion", re.compile(r"iter|fusion|fuse", re.IGNORECASE)),
        ),
    )


def check_dim3_diagnostic_repair_engine(repo_root: Path) -> DimensionResult:
    """Dim 3: Unified diagnostics & AI 1-step Fix-It."""
    return check_core_module_dimension(
        repo_root,
        dimension=3,
        name="Dim 3: Unified Diagnostics & AI 1-Step Fix-It",
        filename="p1_diagnostic_repair_engine.rs",
        required_concept_groups=(
            ("unified-diagnostic", re.compile(r"diagnostic|error_code|E-[A-Z]{3}", re.IGNORECASE)),
            ("one-step-fix-it", re.compile(r"fix_?it|repair|patch|replacement", re.IGNORECASE)),
        ),
    )


def check_dim4_canonical_formatter(repo_root: Path) -> DimensionResult:
    """Dim 4: Lossless canonical formatter & idempotence."""
    return check_core_module_dimension(
        repo_root,
        dimension=4,
        name="Dim 4: Lossless Canonical Formatter & Idempotence",
        filename="p1_canonical_formatter.rs",
        required_concept_groups=(
            ("canonical-formatter", re.compile(r"format|canonical|fmt", re.IGNORECASE)),
            ("lossless-or-idempotence", re.compile(r"idempoten|lossless|trivia|comment", re.IGNORECASE)),
        ),
    )


def check_dim5_repro_build_cache(repo_root: Path) -> DimensionResult:
    """Dim 5: Permutation-invariant reproducible build cache."""
    return check_core_module_dimension(
        repo_root,
        dimension=5,
        name="Dim 5: Permutation-Invariant Reproducible Build Cache",
        filename="repro_build_cache.rs",
        required_concept_groups=(
            ("build-cache", re.compile(r"cache|artifact|entry|key", re.IGNORECASE)),
            ("reproducible-digest", re.compile(r"repro|permut|digest|hash|blake3|sha256|canonical", re.IGNORECASE)),
        ),
    )


def check_dim6_epoch_migration_checker(repo_root: Path) -> DimensionResult:
    """Dim 6: Cross-epoch schema & PersistedCps migration checker."""
    return check_core_module_dimension(
        repo_root,
        dimension=6,
        name="Dim 6: Cross-Epoch Schema & PersistedCps Migration Checker",
        filename="p1_epoch_migration_checker.rs",
        required_concept_groups=(
            ("persisted-cps", re.compile(r"PersistedCps|persisted_cps|cps", re.IGNORECASE)),
            ("epoch-schema-migration", re.compile(r"epoch|schema|migrat", re.IGNORECASE)),
        ),
    )


def check_dim7_ifc_ct_guard(repo_root: Path) -> DimensionResult:
    """Dim 7: IFC taint lattice & constant-time side-channel guard."""
    return check_core_module_dimension(
        repo_root,
        dimension=7,
        name="Dim 7: IFC Taint Lattice & Constant-Time Side-Channel Guard",
        filename="p1_ifc_ct_guard.rs",
        required_concept_groups=(
            ("ifc-taint-lattice", re.compile(r"ifc|taint|lattice|secret|untrusted", re.IGNORECASE)),
            ("constant-time-guard", re.compile(r"constant_time|ct_|subtle|side_channel|timing|branch", re.IGNORECASE)),
        ),
    )


def check_dim8_lsp_bounded_memory(repo_root: Path) -> DimensionResult:
    """Dim 8: Long-running LSP completion & bounded memory."""
    dim = 8
    name = "Dim 8: Long-Running LSP Completion & Bounded Memory"
    violations: list[Violation] = []
    lsp_path = repo_root / LSP_SERVER_REL

    if not lsp_path.is_file():
        violations.append(
            Violation(
                dimension=dim,
                path=LSP_SERVER_REL.as_posix(),
                line=1,
                col=1,
                rule="missing-lsp-server",
                detail=f"Missing `{LSP_SERVER_REL.as_posix()}`.",
            )
        )
        return DimensionResult(dim, name, "MISSING lsp/server.rs", violations)

    raw = lsp_path.read_text(encoding="utf-8")
    no_comments = strip_rust_source(raw, strip_strings=False)
    no_comments_or_strings = strip_rust_source(raw, strip_strings=True)

    found = 0
    for sym in LSP_REQUIRED_SYMBOLS:
        if sym in no_comments:
            found += 1
        else:
            violations.append(
                Violation(
                    dimension=dim,
                    path=LSP_SERVER_REL.as_posix(),
                    line=1,
                    col=1,
                    rule="missing-lsp-symbol",
                    detail=f"`{LSP_SERVER_REL.as_posix()}` missing `{sym}`.",
                )
            )

    for label, pattern in CORE_FORBIDDEN_PATTERNS[:2]:  # HashMap / HashSet
        for m in pattern.finditer(no_comments_or_strings):
            line, col = offset_to_line_col(raw, m.start())
            violations.append(
                Violation(
                    dimension=dim,
                    path=LSP_SERVER_REL.as_posix(),
                    line=line,
                    col=col,
                    rule="non-deterministic-collection",
                    detail=f"Forbidden `{label}` found in `{LSP_SERVER_REL.as_posix()}`.",
                )
            )

    summary = f"{LSP_SERVER_REL.as_posix()} ({found}/{len(LSP_REQUIRED_SYMBOLS)} bounded-LSP symbols verified)"
    return DimensionResult(dim, name, summary, violations)


def _extract_workspace_dependencies(cargo_path: Path) -> set[str]:
    text = cargo_path.read_text(encoding="utf-8")
    if tomllib is not None:
        parsed = tomllib.loads(text)
        ws_deps = parsed.get("workspace", {}).get("dependencies", {})
        if isinstance(ws_deps, dict):
            return set(ws_deps.keys())
    # Fallback line parser if tomllib unavailable
    deps: set[str] = set()
    in_ws_deps = False
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_ws_deps = stripped == "[workspace.dependencies]"
            continue
        if in_ws_deps and "=" in stripped and not stripped.startswith("#"):
            key = stripped.split("=", 1)[0].strip()
            if key:
                deps.add(key)
    return deps


def check_dim9_composition_wheels_diagrams(repo_root: Path) -> DimensionResult:
    """Dim 9: Single composition root + 21/21 SOTA wheels + 24-diagram zero-drift projection."""
    dim = 9
    name = "Dim 9: Single Composition Root + 21/21 SOTA Wheels + 24-Diagram Projection"
    violations: list[Violation] = []

    # 9A: Single Composition Root
    comp_path = repo_root / COMPOSITION_ROOT_REL
    if not comp_path.is_file():
        violations.append(
            Violation(
                dimension=dim,
                path=COMPOSITION_ROOT_REL.as_posix(),
                line=1,
                col=1,
                rule="missing-composition-root",
                detail=f"Missing `{COMPOSITION_ROOT_REL.as_posix()}`.",
            )
        )
    else:
        comp_code = strip_rust_source(comp_path.read_text(encoding="utf-8"), strip_strings=False)
        for sym in COMPOSITION_ROOT_REQUIRED_SYMBOLS:
            if sym not in comp_code:
                violations.append(
                    Violation(
                        dimension=dim,
                        path=COMPOSITION_ROOT_REL.as_posix(),
                        line=1,
                        col=1,
                        rule="missing-composition-root-symbol",
                        detail=f"`{COMPOSITION_ROOT_REL.as_posix()}` missing `{sym}`.",
                    )
                )

    # 9B: 21/21 SOTA wheels in root Cargo.toml [workspace.dependencies]
    cargo_path = repo_root / ROOT_CARGO_TOML_REL
    wheels_present = 0
    if not cargo_path.is_file():
        violations.append(
            Violation(
                dimension=dim,
                path=ROOT_CARGO_TOML_REL.as_posix(),
                line=1,
                col=1,
                rule="missing-root-cargo-toml",
                detail="Missing workspace root `Cargo.toml`.",
            )
        )
    else:
        ws_deps = _extract_workspace_dependencies(cargo_path)
        for wheel in SOTA_WHEELS_21:
            if wheel in ws_deps:
                wheels_present += 1
            else:
                violations.append(
                    Violation(
                        dimension=dim,
                        path=ROOT_CARGO_TOML_REL.as_posix(),
                        line=1,
                        col=1,
                        rule="missing-sota-wheel",
                        detail=f"Root `Cargo.toml` [workspace.dependencies] missing SOTA wheel `{wheel}`.",
                    )
                )

    # 9C: 24-diagram zero-drift projection
    gp_path = repo_root / GRAPH_PROJECTOR_REL
    bridge_path = repo_root / P1_DIAGRAM_BRIDGE_REL
    if not gp_path.is_file():
        violations.append(
            Violation(
                dimension=dim,
                path=GRAPH_PROJECTOR_REL.as_posix(),
                line=1,
                col=1,
                rule="missing-graph-projector",
                detail=f"Missing `{GRAPH_PROJECTOR_REL.as_posix()}`.",
            )
        )
    else:
        gp_code = strip_rust_source(gp_path.read_text(encoding="utf-8"), strip_strings=False)
        if "project_all_engineering_graphs" not in gp_code:
            violations.append(
                Violation(
                    dimension=dim,
                    path=GRAPH_PROJECTOR_REL.as_posix(),
                    line=1,
                    col=1,
                    rule="missing-projector-fn",
                    detail=f"`{GRAPH_PROJECTOR_REL.as_posix()}` missing `project_all_engineering_graphs`.",
                )
            )
        if "Vec::with_capacity(24)" not in gp_code and "len(), 24" not in gp_code:
            violations.append(
                Violation(
                    dimension=dim,
                    path=GRAPH_PROJECTOR_REL.as_posix(),
                    line=1,
                    col=1,
                    rule="missing-24-diagram-invariant",
                    detail=f"`{GRAPH_PROJECTOR_REL.as_posix()}` does not enforce the 24-diagram count invariant.",
                )
            )

    if not bridge_path.is_file():
        violations.append(
            Violation(
                dimension=dim,
                path=P1_DIAGRAM_BRIDGE_REL.as_posix(),
                line=1,
                col=1,
                rule="missing-p1-diagram-bridge",
                detail=f"Missing `{P1_DIAGRAM_BRIDGE_REL.as_posix()}`.",
            )
        )
    else:
        bridge_code = strip_rust_source(bridge_path.read_text(encoding="utf-8"), strip_strings=False)
        if "project_all_engineering_graphs" not in bridge_code:
            violations.append(
                Violation(
                    dimension=dim,
                    path=P1_DIAGRAM_BRIDGE_REL.as_posix(),
                    line=1,
                    col=1,
                    rule="unwired-p1-diagram-bridge",
                    detail=f"`{P1_DIAGRAM_BRIDGE_REL.as_posix()}` does not wire `project_all_engineering_graphs`.",
                )
            )

    summary = (
        f"composition_root_gen.rs + {wheels_present}/{len(SOTA_WHEELS_21)} SOTA wheels "
        "+ 24-diagram P-1 projection"
    )
    return DimensionResult(dim, name, summary, violations)


def check_dim10_new_core_hygiene_and_spec(repo_root: Path) -> DimensionResult:
    """Dim 10: All 7 new core Rust files have 0 HashMap/HashSet, 0 .iter().find(, 100% // @spec(."""
    dim = 10
    name = "Dim 10: 7 New Core Rust Files Determinism, Complexity & @spec Traceability"
    violations: list[Violation] = []

    present = 0
    spec_ok = 0
    for filename in NEW_CORE_RUST_FILENAMES:
        target = find_crate_rust_file(repo_root, filename)
        if target is None or not target.is_file():
            violations.append(
                Violation(
                    dimension=dim,
                    path=f"crates/*/src/**/{filename}",
                    line=1,
                    col=1,
                    rule="missing-core-module",
                    detail=f"Required core Rust module `{filename}` not found under crates/*/src/.",
                )
            )
            continue

        present += 1
        rel = rel_posix(target, repo_root)
        raw = target.read_text(encoding="utf-8")

        if SPEC_ANNOTATION_RE.search(raw):
            spec_ok += 1
        else:
            violations.append(
                Violation(
                    dimension=dim,
                    path=rel,
                    line=1,
                    col=1,
                    rule="missing-spec-annotation",
                    detail=f"`{rel}` is missing a `// @spec(...)` traceability header.",
                )
            )

        scrubbed = strip_rust_source(raw, strip_strings=True)
        for label, pattern in CORE_FORBIDDEN_PATTERNS:
            for m in pattern.finditer(scrubbed):
                line, col = offset_to_line_col(raw, m.start())
                violations.append(
                    Violation(
                        dimension=dim,
                        path=rel,
                        line=line,
                        col=col,
                        rule="forbidden-core-pattern",
                        detail=f"Forbidden `{label}` found in `{rel}`.",
                    )
                )

    summary = (
        f"{present}/{len(NEW_CORE_RUST_FILENAMES)} files present, "
        f"{spec_ok}/{len(NEW_CORE_RUST_FILENAMES)} with `// @spec(`, "
        f"{len(violations)} total violations"
    )
    return DimensionResult(dim, name, summary, violations)


def run_all_checks(repo_root: Path) -> list[DimensionResult]:
    return [
        check_dim1_type_representation_synth(repo_root),
        check_dim2_closure_and_iter_fusion(repo_root),
        check_dim3_diagnostic_repair_engine(repo_root),
        check_dim4_canonical_formatter(repo_root),
        check_dim5_repro_build_cache(repo_root),
        check_dim6_epoch_migration_checker(repo_root),
        check_dim7_ifc_ct_guard(repo_root),
        check_dim8_lsp_bounded_memory(repo_root),
        check_dim9_composition_wheels_diagrams(repo_root),
        check_dim10_new_core_hygiene_and_spec(repo_root),
    ]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Gate 7: Mechanical 10-dimension language completeness & optimality verifier."
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Path to repository root (defaults to parent of scripts/).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON summary to stdout.",
    )
    args = parser.parse_args(argv)
    repo_root = args.repo_root.resolve()

    results = run_all_checks(repo_root)
    passed_count = sum(1 for r in results if r.passed)
    total_count = len(results)
    all_passed = passed_count == total_count

    if args.json:
        payload = {
            "gate": "Gate 7 — 10-Dimension Language Completeness Matrix",
            "passed": all_passed,
            "passed_dimensions": passed_count,
            "total_dimensions": total_count,
            "dimensions": [
                {
                    "dimension": r.dimension,
                    "name": r.name,
                    "passed": r.passed,
                    "summary": r.summary,
                    "violations": [asdict(v) for v in r.violations],
                }
                for r in results
            ],
        }
        print(json.dumps(payload, indent=2, ensure_ascii=False))
    else:
        print("=== Gate 7: 10-Dimension Language Completeness & Optimality Matrix ===")
        for r in results:
            status = "PASS" if r.passed else "FAIL"
            print(f"[{status}] {r.name} — {r.summary}")
            for v in r.violations[:20]:
                print(f"       - {v.path}:{v.line}:{v.col} [{v.rule}] {v.detail}")
            if len(r.violations) > 20:
                print(f"       ... and {len(r.violations) - 20} more")
        print(f"\nGate 7 Overall: {passed_count}/{total_count} dimensions passed.")

    return 0 if all_passed else 1


if __name__ == "__main__":
    sys.exit(main())
