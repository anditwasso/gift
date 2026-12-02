#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Static syntax validator, jargon linter, dual-theme SVG renderer, and mount checker for Gift diagrams.

Usage:
    python3 scripts/render_and_verify_diagrams.py --check
    python3 scripts/render_and_verify_diagrams.py --render --check
    python3 scripts/render_and_verify_diagrams.py --check --json
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Dict, List, Optional, Sequence, Set, Tuple

# Supported Mermaid diagram entry headers (v10/v11).
VALID_HEADERS: Tuple[str, ...] = (
    "flowchart",
    "graph",
    "stateDiagram-v2",
    "stateDiagram",
    "sequenceDiagram",
    "quadrantChart",
    "xychart-beta",
    "block-beta",
    "classDiagram",
    "erDiagram",
    "gantt",
    "mindmap",
    "timeline",
)

# Forbidden internal milestone jargon, self-congratulatory superlatives, and local paths.
FORBIDDEN_PATTERNS: Tuple[Tuple[str, re.Pattern[str]], ...] = (
    ("internal wave reference", re.compile(r"\bWave\s+\d+\b", re.IGNORECASE)),
    ("internal track reference", re.compile(r"\bTrack\s+\d+\b", re.IGNORECASE)),
    ("internal milestone reference", re.compile(r"\bMilestone\s+\d+\b", re.IGNORECASE)),
    ("internal campaign reference", re.compile(r"\bCampaign\s+\d+\b", re.IGNORECASE)),
    ("internal master bible jargon", re.compile(r"\bMaster\s+Bible\b", re.IGNORECASE)),
    ("marketing superlative", re.compile(r"\b(God-" + r"Tier|Invincible|World-Beating|Flaw" + r"less)\b", re.IGNORECASE)),
    ("container local path", re.compile(r"/work" + r"ing_dir/|repo_wave\d+|da24c036", re.IGNORECASE)),
    ("unfinished placeholder", re.compile(r"\b(TODO|FIXME|TBD)\b")),
)

# CJK Unicode ranges — all public Mermaid sources must remain pure English.
CJK_RE = re.compile(r"[\u4e00-\u9fff\u3040-\u30ff\uac00-\ud7af]")

# Canonical Light/Dark Mermaid theme configs matching docs/diagrams/README.md Design Tokens.
LIGHT_THEME_CONFIG: Dict[str, object] = {
    "theme": "base",
    "themeVariables": {
        "background": "#FFFFFF",
        "primaryColor": "#E3F2FD",
        "primaryBorderColor": "#1565C0",
        "primaryTextColor": "#0D47A1",
        "secondaryColor": "#E8F5E9",
        "secondaryBorderColor": "#2E7D32",
        "secondaryTextColor": "#1B5E20",
        "tertiaryColor": "#FFF3E0",
        "tertiaryBorderColor": "#E65100",
        "tertiaryTextColor": "#BF360C",
        "lineColor": "#37474F",
        "textColor": "#1F2937",
        "fontFamily": "Inter, ui-sans-serif, system-ui, -apple-system, Segoe UI, sans-serif",
        "fontSize": "14px",
    },
}

DARK_THEME_CONFIG: Dict[str, object] = {
    "theme": "base",
    "themeVariables": {
        "background": "#0D1117",
        "primaryColor": "#0F233A",
        "primaryBorderColor": "#42A5F5",
        "primaryTextColor": "#BBDEFB",
        "secondaryColor": "#122B1A",
        "secondaryBorderColor": "#66BB6A",
        "secondaryTextColor": "#C8E6C9",
        "tertiaryColor": "#331E0B",
        "tertiaryBorderColor": "#FFA726",
        "tertiaryTextColor": "#FFE0B2",
        "lineColor": "#9CA3AF",
        "textColor": "#E6EDF3",
        "fontFamily": "Inter, ui-sans-serif, system-ui, -apple-system, Segoe UI, sans-serif",
        "fontSize": "14px",
    },
}

# Light -> Dark inline classDef color remap used during dark-theme SVG rendering.
DARK_CLASSDEF_REMAP: Tuple[Tuple[str, str], ...] = (
    ("#E8F5E9", "#122B1A"),
    ("#2E7D32", "#66BB6A"),
    ("#1B5E20", "#C8E6C9"),
    ("#E3F2FD", "#0F233A"),
    ("#1565C0", "#42A5F5"),
    ("#0D47A1", "#BBDEFB"),
    ("#FFF3E0", "#331E0B"),
    ("#E65100", "#FFA726"),
    ("#BF360C", "#FFE0B2"),
    ("#FFEBEE", "#351215"),
    ("#C62828", "#EF5350"),
    ("#B71C1C", "#FFCDD2"),
    ("#F3E5F5", "#261333"),
    ("#6A1B9A", "#BA68C8"),
    ("#4A148C", "#E1BEE7"),
    ("#ECEFF1", "#1E293B"),
    ("#455A64", "#94A3B8"),
    ("#263238", "#E2E8F0"),
)

MAX_SVG_BYTES = 120 * 1024
MAX_SVG_WIDTH_PX = 3200.0

SUBGRAPH_OPEN_RE = re.compile(r"^\s*subgraph\s+([A-Za-z_][A-Za-z0-9_-]*)(?:\s*\[.*\])?\s*$")
CLASSDEF_RE = re.compile(r"^\s*classDef\s+([A-Za-z_][A-Za-z0-9_-]*)\s+.+$")
CLASS_ASSIGN_RE = re.compile(r"^\s*class\s+([A-Za-z0-9_,\s-]+)\s+([A-Za-z_][A-Za-z0-9_-]*)\s*$")
NODE_DEF_RE = re.compile(
    r"^\s*([A-Za-z_][A-Za-z0-9_-]*)\s*(?:\[\"|\[/|\[\(|\(\[|\(\(|\{\{|\{|\(|\[)"
)
SEQ_BLOCK_OPEN_RE = re.compile(r"^\s*(alt|opt|loop|par|critical|break|rect)\b")
STATE_BLOCK_OPEN_RE = re.compile(r"^\s*state\b.*\{\s*$")
MD_LINK_RE = re.compile(
    r'(?:srcset|src)="([^"]*docs/diagrams/[^"]+)"|\(([^)\s]*docs/diagrams/[^)\s]+)\)'
)
SVG_VIEWBOX_RE = re.compile(r'viewBox="[^"]*?\s+([0-9.]+)\s+([0-9.]+)"')


@dataclass
class FileReport:
    path: str
    diagram_type: str = "unknown"
    node_count: int = 0
    errors: List[str] = field(default_factory=list)
    warnings: List[str] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return len(self.errors) == 0


def strip_quoted_strings(line: str) -> str:
    """Replace double-quoted string payloads with placeholders for bracket balance checks."""
    out: List[str] = []
    in_quote = False
    for ch in line:
        if ch == '"':
            in_quote = not in_quote
            out.append('"')
        elif not in_quote:
            out.append(ch)
    return "".join(out)


def validate_mmd_file(path: Path, max_nodes: int = 28) -> FileReport:
    """Perform static Mermaid syntax, node-budget, SSOT anchor, and zero-jargon validation."""
    report = FileReport(path=str(path))
    try:
        raw = path.read_text(encoding="utf-8")
    except OSError as exc:
        report.errors.append(f"failed to read file: {exc}")
        return report

    if not raw.strip():
        report.errors.append("empty Mermaid file")
        return report

    lines = raw.splitlines()
    has_ssot_comment = any(line.strip().startswith("%% Source:") for line in lines[:5])
    if not has_ssot_comment:
        report.warnings.append("missing '%% Source: ...' SSOT anchor comment in top 5 lines")

    # 1. Identify diagram header.
    header_line: Optional[str] = None
    header_idx = -1
    for idx, line in enumerate(lines, start=1):
        stripped = line.strip()
        if not stripped or stripped.startswith("%%"):
            continue
        header_line = stripped
        header_idx = idx
        break

    if header_line is None:
        report.errors.append("no Mermaid diagram header found")
        return report

    first_token = header_line.split()[0]
    if first_token not in VALID_HEADERS:
        report.errors.append(
            f"line {header_idx}: unsupported or invalid Mermaid header '{first_token}'"
        )
    else:
        report.diagram_type = first_token

    # 2. Structural balance, classDef checks, node counting, and jargon lint.
    block_stack: List[Tuple[str, int]] = []
    state_brace_depth = 0
    defined_classes: Set[str] = set()
    used_classes: List[Tuple[str, int]] = []
    node_ids: Set[str] = set()
    in_note_block = False

    for lineno, line in enumerate(lines, start=1):
        stripped = line.strip()
        if not stripped or stripped.startswith("%%"):
            continue

        # Pure English check.
        if CJK_RE.search(line):
            report.errors.append(f"line {lineno}: non-English CJK character detected")

        # Zero internal jargon check.
        for label, pat in FORBIDDEN_PATTERNS:
            m = pat.search(line)
            if m:
                report.errors.append(
                    f"line {lineno}: forbidden {label} '{m.group(0)}'"
                )

        # Unbalanced double quotes on a single line.
        if stripped.count('"') % 2 != 0:
            report.errors.append(f"line {lineno}: unbalanced double quotes")

        # Multi-line note blocks in stateDiagram-v2.
        if stripped.startswith("note ") and ":" not in stripped:
            in_note_block = True
            block_stack.append(("note", lineno))
            continue
        if in_note_block:
            if stripped == "end note":
                in_note_block = False
                if block_stack and block_stack[-1][0] == "note":
                    block_stack.pop()
                else:
                    report.errors.append(f"line {lineno}: unmatched 'end note'")
            continue

        # Subgraph tracking (flowchart/graph).
        if stripped.startswith("subgraph "):
            if not SUBGRAPH_OPEN_RE.match(line):
                report.errors.append(
                    f"line {lineno}: subgraph must declare an explicit ASCII ID (e.g. subgraph ID[\"Label\"])"
                )
            block_stack.append(("subgraph", lineno))
            continue

        # Sequence diagram control blocks.
        if report.diagram_type == "sequenceDiagram" and SEQ_BLOCK_OPEN_RE.match(line):
            block_stack.append((SEQ_BLOCK_OPEN_RE.match(line).group(1), lineno))
            continue

        if stripped == "end":
            if not block_stack:
                report.errors.append(f"line {lineno}: unexpected 'end' with no open block")
            else:
                block_stack.pop()
            continue

        # State diagram curly-brace blocks.
        if report.diagram_type.startswith("stateDiagram"):
            if STATE_BLOCK_OPEN_RE.match(line):
                state_brace_depth += 1
                continue
            if stripped == "}":
                state_brace_depth -= 1
                if state_brace_depth < 0:
                    report.errors.append(f"line {lineno}: unexpected '}}' in stateDiagram")
                continue

        # Class definitions and assignments.
        m_cd = CLASSDEF_RE.match(line)
        if m_cd:
            defined_classes.add(m_cd.group(1))
            continue

        m_ca = CLASS_ASSIGN_RE.match(line)
        if m_ca:
            used_classes.append((m_ca.group(2), lineno))
            continue

        # Count distinct core node definitions in flowcharts.
        if report.diagram_type in ("flowchart", "graph"):
            m_node = NODE_DEF_RE.match(line)
            if m_node and m_node.group(1) not in ("subgraph", "direction", "style", "linkStyle"):
                node_ids.add(m_node.group(1))
        elif report.diagram_type == "sequenceDiagram":
            m_part = re.match(r"^\s*(?:participant|actor)\s+([A-Za-z_][A-Za-z0-9_-]*)", line)
            if m_part:
                node_ids.add(m_part.group(1))

        # Bracket balance check outside quoted strings (skip arrows like -->, -.->, -.-x).
        cleaned = strip_quoted_strings(line)
        if report.diagram_type in ("flowchart", "graph") and "-->" not in cleaned and "-." not in cleaned:
            if cleaned.count("[") != cleaned.count("]"):
                report.errors.append(f"line {lineno}: unbalanced '[' / ']' brackets")
            if cleaned.count("{") != cleaned.count("}"):
                report.errors.append(f"line {lineno}: unbalanced '{{' / '}}' braces")

    for block_kind, start_line in block_stack:
        report.errors.append(f"unclosed '{block_kind}' block opened at line {start_line}")

    if state_brace_depth != 0:
        report.errors.append(f"unbalanced stateDiagram '{{' / '}}' depth ({state_brace_depth})")

    for cls_name, lineno in used_classes:
        if cls_name not in defined_classes:
            report.errors.append(
                f"line {lineno}: class '{cls_name}' referenced without matching classDef"
            )

    report.node_count = len(node_ids)
    if report.node_count > max_nodes:
        report.errors.append(
            f"node budget exceeded: {report.node_count} core nodes > {max_nodes} max"
        )

    return report


def check_doc_mounts(
    docs_root: Path,
    mmd_dir: Path,
    rendered_dir: Path,
    require_rendered: bool = False,
) -> List[str]:
    """Verify that all Markdown references to docs/diagrams/* resolve cleanly with zero broken links."""
    errors: List[str] = []
    md_files = sorted(docs_root.rglob("*.md"))

    for md_path in md_files:
        try:
            text = md_path.read_text(encoding="utf-8")
        except OSError:
            continue

        seen_pairs: Dict[str, Set[str]] = {}
        for match in MD_LINK_RE.finditer(text):
            ref = match.group(1) or match.group(2)
            if not ref or "<" in ref or "*" in ref or "{" in ref:
                continue
            # Normalize relative prefixes like ../diagrams/...
            idx = ref.find("docs/diagrams/")
            norm_ref = ref[idx:] if idx >= 0 else ref

            if norm_ref.endswith(".mmd"):
                target = docs_root / norm_ref
                if not target.exists():
                    errors.append(f"{md_path}: broken .mmd mount '{norm_ref}'")
            elif norm_ref.endswith(".light.svg") or norm_ref.endswith(".dark.svg"):
                stem = Path(norm_ref).name
                theme = "light" if stem.endswith(".light.svg") else "dark"
                base = stem[: -len(f".{theme}.svg")]
                seen_pairs.setdefault(base, set()).add(theme)

                backing_mmd = mmd_dir / f"{base}.mmd"
                if not backing_mmd.exists():
                    errors.append(
                        f"{md_path}: rendered SVG '{norm_ref}' has no backing source '{backing_mmd.name}'"
                    )
                if require_rendered:
                    svg_file = rendered_dir / stem
                    if not svg_file.exists():
                        errors.append(f"{md_path}: missing rendered SVG '{norm_ref}'")

        for base, themes in seen_pairs.items():
            if themes != {"light", "dark"}:
                errors.append(
                    f"{md_path}: diagram '{base}' must mount both .light.svg and .dark.svg (found {sorted(themes)})"
                )

    return errors


def remap_dark_mmd(source: str) -> str:
    """Remap inline light-theme classDef hex tokens to their WCAG AA dark-theme counterparts."""
    out = source
    for light_hex, dark_hex in DARK_CLASSDEF_REMAP:
        out = out.replace(light_hex, dark_hex)
    return out


def validate_svg_hygiene(svg_path: Path) -> List[str]:
    """Enforce <= 120 KB file size and <= 3200 px canvas width on rendered SVGs."""
    issues: List[str] = []
    size = svg_path.stat().st_size
    if size > MAX_SVG_BYTES:
        issues.append(f"{svg_path.name}: size {size} bytes exceeds {MAX_SVG_BYTES} byte cap")

    text = svg_path.read_text(encoding="utf-8", errors="replace")
    m = SVG_VIEWBOX_RE.search(text)
    if m:
        width = float(m.group(1))
        if width > MAX_SVG_WIDTH_PX:
            issues.append(f"{svg_path.name}: viewBox width {width:.1f}px exceeds {MAX_SVG_WIDTH_PX:.0f}px cap")
    return issues


def render_diagrams(
    mmd_files: Sequence[Path],
    rendered_dir: Path,
    mmdc_bin: str = "mmdc",
) -> Tuple[int, List[str]]:
    """Batch-render all .mmd files to .light.svg and .dark.svg using mmdc."""
    resolved = shutil.which(mmdc_bin)
    if not resolved:
        return 0, [
            f"'{mmdc_bin}' not found in PATH. Install with: npm install -g @mermaid-js/mermaid-cli"
        ]

    rendered_dir.mkdir(parents=True, exist_ok=True)
    errors: List[str] = []
    rendered_count = 0

    with tempfile.TemporaryDirectory(prefix="gift_mmdc_") as tmpdir:
        tmp = Path(tmpdir)
        light_cfg = tmp / "gift-light.json"
        dark_cfg = tmp / "gift-dark.json"
        light_cfg.write_text(json.dumps(LIGHT_THEME_CONFIG, indent=2), encoding="utf-8")
        dark_cfg.write_text(json.dumps(DARK_THEME_CONFIG, indent=2), encoding="utf-8")

        for mmd_path in mmd_files:
            stem = mmd_path.stem
            # Render Light SVG
            light_out = rendered_dir / f"{stem}.light.svg"
            cmd_light = [
                resolved,
                "-i",
                str(mmd_path),
                "-o",
                str(light_out),
                "-c",
                str(light_cfg),
                "-b",
                "transparent",
            ]
            res_l = subprocess.run(cmd_light, capture_output=True, text=True, check=False)
            if res_l.returncode != 0:
                errors.append(f"{mmd_path.name} (light): mmdc failed: {res_l.stderr.strip()}")
            else:
                rendered_count += 1
                errors.extend(validate_svg_hygiene(light_out))

            # Render Dark SVG (with dark classDef token remap)
            dark_mmd = tmp / f"{stem}.dark.mmd"
            dark_mmd.write_text(
                remap_dark_mmd(mmd_path.read_text(encoding="utf-8")), encoding="utf-8"
            )
            dark_out = rendered_dir / f"{stem}.dark.svg"
            cmd_dark = [
                resolved,
                "-i",
                str(dark_mmd),
                "-o",
                str(dark_out),
                "-c",
                str(dark_cfg),
                "-b",
                "transparent",
            ]
            res_d = subprocess.run(cmd_dark, capture_output=True, text=True, check=False)
            if res_d.returncode != 0:
                errors.append(f"{mmd_path.name} (dark): mmdc failed: {res_d.stderr.strip()}")
            else:
                rendered_count += 1
                errors.extend(validate_svg_hygiene(dark_out))

    return rendered_count, errors


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(
        description="Validate Gift Mermaid diagrams, check doc mounts, and batch-render Light/Dark SVGs."
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Repository or artifact root directory (default: parent of scripts/).",
    )
    parser.add_argument(
        "--mmd-dir",
        type=Path,
        default=None,
        help="Directory containing .mmd sources (default: <root>/docs/diagrams/mmd).",
    )
    parser.add_argument(
        "--rendered-dir",
        type=Path,
        default=None,
        help="Output directory for rendered SVGs (default: <root>/docs/diagrams/rendered).",
    )
    parser.add_argument(
        "--max-nodes",
        type=int,
        default=28,
        help="Maximum allowed core nodes per diagram (default: 28).",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Run static Mermaid syntax, zero-jargon, and documentation mount checks.",
    )
    parser.add_argument(
        "--render",
        action="store_true",
        help="Batch-render Light and Dark SVGs via mmdc.",
    )
    parser.add_argument(
        "--require-rendered",
        action="store_true",
        help="Fail mount check if referenced .light.svg / .dark.svg files do not exist on disk.",
    )
    parser.add_argument(
        "--mmdc-bin",
        default="mmdc",
        help="Path or executable name for Mermaid CLI (default: mmdc).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON report.",
    )
    args = parser.parse_args(argv)

    # Default to --check when neither --check nor --render is passed.
    run_check = args.check or not args.render

    root = args.root.resolve()
    mmd_dir = (args.mmd_dir or (root / "docs" / "diagrams" / "mmd")).resolve()
    rendered_dir = (args.rendered_dir or (root / "docs" / "diagrams" / "rendered")).resolve()

    if not mmd_dir.exists():
        print(f"ERROR: Mermaid source directory not found: {mmd_dir}", file=sys.stderr)
        return 1

    mmd_files = sorted(mmd_dir.glob("*.mmd"))
    if not mmd_files:
        print(f"ERROR: No .mmd files found in {mmd_dir}", file=sys.stderr)
        return 1

    reports: List[FileReport] = []
    mount_errors: List[str] = []
    render_errors: List[str] = []
    rendered_count = 0

    if run_check:
        for path in mmd_files:
            reports.append(validate_mmd_file(path, max_nodes=args.max_nodes))
        mount_errors = check_doc_mounts(
            docs_root=root,
            mmd_dir=mmd_dir,
            rendered_dir=rendered_dir,
            require_rendered=args.require_rendered,
        )

    if args.render:
        rendered_count, render_errors = render_diagrams(
            mmd_files=mmd_files,
            rendered_dir=rendered_dir,
            mmdc_bin=args.mmdc_bin,
        )

    total_errors = (
        sum(len(r.errors) for r in reports) + len(mount_errors) + len(render_errors)
    )

    if args.json:
        payload = {
            "root": str(root),
            "mmd_count": len(mmd_files),
            "rendered_svg_count": rendered_count,
            "passed": total_errors == 0,
            "total_errors": total_errors,
            "files": [
                {
                    "file": Path(r.path).name,
                    "type": r.diagram_type,
                    "nodes": r.node_count,
                    "ok": r.ok,
                    "errors": r.errors,
                    "warnings": r.warnings,
                }
                for r in reports
            ],
            "mount_errors": mount_errors,
            "render_errors": render_errors,
        }
        print(json.dumps(payload, indent=2))
    else:
        print(f"Gift Diagram Gate: scanned {len(mmd_files)} .mmd file(s) in {mmd_dir}")
        for r in reports:
            status = "PASS" if r.ok else "FAIL"
            print(
                f"  [{status}] {Path(r.path).name:<42} type={r.diagram_type:<16} nodes={r.node_count:>2}"
            )
            for err in r.errors:
                print(f"         ERROR: {err}")
            for warn in r.warnings:
                print(f"         WARN:  {warn}")
        if mount_errors:
            print("Documentation mount errors:")
            for err in mount_errors:
                print(f"  ERROR: {err}")
        if args.render:
            print(f"Rendered SVGs: {rendered_count}")
            for err in render_errors:
                print(f"  ERROR: {err}")
        print(f"Summary: {'PASS' if total_errors == 0 else 'FAIL'} ({total_errors} error(s))")

    return 0 if total_errors == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
