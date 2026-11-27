#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Triage decide("LIFT-HOLE ...") holes across .gift files and gift-lift.lock.json.

Zero third-party dependencies. Deterministic BTree-like sorting by Zone (A -> B -> C),
source file path, and line/symbol. Outputs structured JSON or Markdown convergence
batches for incremental polyglot migration.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import stat
import sys
from collections import defaultdict
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

MAX_DEPTH = 32
MAX_FILE_BYTES = 4 * 1024 * 1024  # 4 MiB per SPEC-LIFT-01 §4.3
BINARY_SNIFF_BYTES = 8192

DECIDE_HOLE_RE = re.compile(
    r'decide\s*\(\s*"([^"]*LIFT-HOLE[^"]*)"\s*\)',
    re.MULTILINE,
)
ZONE_TAG_RE = re.compile(r"\bZONE[\s_-]*([ABC])\b", re.IGNORECASE)
REASON_CODE_RE = re.compile(r"\b(LIFT-HOLE(?:-[A-Z0-9_]+)?|E-LIFT-[A-Z0-9-]+)\b")
FN_DECL_RE = re.compile(r"^\s*(?:fn|type|port)\s+([A-Za-z_][A-Za-z0-9_]*)")

ZONE_C_SIGNALS = (
    "unsafe",
    "ffi",
    "asm",
    "raw_ptr",
    "raw pointer",
    "cgo",
    "ctypes",
    "cffi",
    "eval",
    "metaclass",
    "allocator",
    "globalalloc",
    "setjmp",
    "longjmp",
    "n-api",
    "ub",
    "tier 3",
    "tier3",
    "zone_c",
    "zone c",
)

ZONE_B_SIGNALS = (
    "port",
    "within",
    "async",
    "await",
    "goroutine",
    "channel",
    "io",
    "http",
    "net",
    "db",
    "cps",
    "saga",
    "event",
    "cron",
    "retry",
    "timeout",
    "effect",
    "zone_b",
    "zone b",
    "upstreamconflict",
    "upstream_conflict",
)

ZONE_ORDER = {"A": 0, "B": 1, "C": 2}
ZONE_LABELS = {
    "A": "Zone A (Pure Deterministic Core -> Target: VerifiedPure / Proven)",
    "B": "Zone B (Effect & Orchestration Boundary -> Target: ShadowChecked / Dst)",
    "C": "Zone C (Permanent FFI / Unsafe Firewall -> Target: Trust Port Isolation)",
}


@dataclass(frozen=True)
class LiftHole:
    hole_id: str
    zone: str
    file_path: str
    line: int
    symbol: str
    reason_code: str
    message: str
    source_kind: str  # "gift_source" | "lockfile"
    honesty_label: str


def compute_hole_id(rel_path: str, symbol: str, line: int, message: str) -> str:
    payload = f"GIFT-LIFT-HOLE-V1\0{rel_path}\0{symbol}\0{line}\0{message}".encode("utf-8")
    return "sha256:" + hashlib.sha256(payload).hexdigest()[:24]


def classify_zone(message: str, file_path: str, symbol: str) -> str:
    m_explicit = ZONE_TAG_RE.search(message)
    if m_explicit:
        return m_explicit.group(1).upper()

    haystack = f"{message} {file_path} {symbol}".lower()
    for sig in ZONE_C_SIGNALS:
        if sig in haystack:
            return "C"
    for sig in ZONE_B_SIGNALS:
        if sig in haystack:
            return "B"
    return "A"


def extract_reason_code(message: str) -> str:
    m = REASON_CODE_RE.search(message)
    return m.group(1) if m else "LIFT-HOLE"


def is_safe_regular_file(path: Path) -> bool:
    try:
        st = os.lstat(path)
    except OSError:
        return False
    if stat.S_ISLNK(st.st_mode) or not stat.S_ISREG(st.st_mode):
        return False
    if st.st_size > MAX_FILE_BYTES:
        return False
    return True


def read_text_safely(path: Path) -> str | None:
    if not is_safe_regular_file(path):
        return None
    flags = os.O_RDONLY
    if hasattr(os, "O_NOFOLLOW"):
        flags |= os.O_NOFOLLOW
    try:
        fd = os.open(str(path), flags)
    except OSError:
        return None
    try:
        chunks: list[bytes] = []
        total = 0
        while True:
            buf = os.read(fd, 65536)
            if not buf:
                break
            total += len(buf)
            if total > MAX_FILE_BYTES:
                return None
            chunks.append(buf)
        raw = b"".join(chunks)
    finally:
        os.close(fd)

    if b"\x00" in raw[:BINARY_SNIFF_BYTES]:
        return None
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        return None


def scan_gift_file(path: Path, base_dir: Path) -> list[LiftHole]:
    text = read_text_safely(path)
    if text is None:
        return []

    try:
        rel_path = path.resolve().relative_to(base_dir.resolve()).as_posix()
    except ValueError:
        rel_path = path.name

    lines = text.splitlines()
    current_symbol = "<module>"
    holes: list[LiftHole] = []

    for idx, line_str in enumerate(lines, start=1):
        decl = FN_DECL_RE.match(line_str)
        if decl:
            current_symbol = decl.group(1)
        for match in DECIDE_HOLE_RE.finditer(line_str):
            msg = match.group(1).strip()
            zone = classify_zone(msg, rel_path, current_symbol)
            reason = extract_reason_code(msg)
            hid = compute_hole_id(rel_path, current_symbol, idx, msg)
            holes.append(
                LiftHole(
                    hole_id=hid,
                    zone=zone,
                    file_path=rel_path,
                    line=idx,
                    symbol=current_symbol,
                    reason_code=reason,
                    message=msg,
                    source_kind="gift_source",
                    honesty_label="UnverifiedHole",
                )
            )
    return holes


def scan_lockfile(path: Path, base_dir: Path) -> list[LiftHole]:
    text = read_text_safely(path)
    if text is None:
        return []
    try:
        data: Any = json.loads(text)
    except json.JSONDecodeError as exc:
        print(f"[WARN] Invalid JSON in {path}: {exc}", file=sys.stderr)
        return []

    try:
        rel_path = path.resolve().relative_to(base_dir.resolve()).as_posix()
    except ValueError:
        rel_path = path.name

    symbols = data.get("symbols", {})
    if not isinstance(symbols, dict):
        return []

    holes: list[LiftHole] = []
    for sym_name in sorted(symbols.keys()):
        entry = symbols[sym_name]
        if not isinstance(entry, dict):
            continue
        label = str(entry.get("honesty_label", "UnverifiedHole"))
        unresolved = entry.get("unresolved_holes", [])
        if isinstance(unresolved, list) and unresolved:
            for item in unresolved:
                if isinstance(item, dict):
                    msg = str(item.get("message") or item.get("reason") or "LIFT-HOLE unresolved")
                    zone = str(item.get("zone") or classify_zone(msg, rel_path, sym_name)).upper()
                    if zone not in ZONE_ORDER:
                        zone = classify_zone(msg, rel_path, sym_name)
                    hid = str(item.get("hole_id") or compute_hole_id(rel_path, sym_name, 0, msg))
                    reason = extract_reason_code(msg)
                else:
                    msg = str(item)
                    zone = classify_zone(msg, rel_path, sym_name)
                    hid = compute_hole_id(rel_path, sym_name, 0, msg)
                    reason = extract_reason_code(msg)
                holes.append(
                    LiftHole(
                        hole_id=hid,
                        zone=zone,
                        file_path=str(entry.get("gift_path") or rel_path),
                        line=0,
                        symbol=sym_name,
                        reason_code=reason,
                        message=msg,
                        source_kind="lockfile",
                        honesty_label=label,
                    )
                )
        elif label in {"UnverifiedHole", "UpstreamConflict"}:
            msg = f"LIFT-HOLE lockfile status={label} for {sym_name}"
            zone = classify_zone(msg, rel_path, sym_name)
            hid = compute_hole_id(rel_path, sym_name, 0, msg)
            holes.append(
                LiftHole(
                    hole_id=hid,
                    zone=zone,
                    file_path=str(entry.get("gift_path") or rel_path),
                    line=0,
                    symbol=sym_name,
                    reason_code=f"LIFT-HOLE-{label.upper()}",
                    message=msg,
                    source_kind="lockfile",
                    honesty_label=label,
                )
            )
    return holes


def collect_targets(inputs: list[Path]) -> tuple[list[Path], list[Path]]:
    gift_files: list[Path] = []
    lock_files: list[Path] = []
    seen: set[Path] = set()

    for target in inputs:
        if not target.exists():
            print(f"[WARN] Path does not exist, skipping: {target}", file=sys.stderr)
            continue
        if target.is_file():
            resolved = target.resolve()
            if resolved in seen:
                continue
            seen.add(resolved)
            if target.suffix == ".gift":
                gift_files.append(target)
            elif target.name == "gift-lift.lock.json" or target.suffix == ".json":
                lock_files.append(target)
        elif target.is_dir():
            base_depth = len(target.resolve().parts)
            for root, dirs, files in os.walk(target, followlinks=False):
                root_path = Path(root)
                depth = len(root_path.resolve().parts) - base_depth
                if depth >= MAX_DEPTH:
                    dirs[:] = []
                    continue
                dirs[:] = sorted(
                    d for d in dirs if d not in {".git", "target", "__pycache__", "node_modules"}
                )
                for fname in sorted(files):
                    fpath = root_path / fname
                    if fpath.is_symlink():
                        continue
                    resolved = fpath.resolve()
                    if resolved in seen:
                        continue
                    if fname.endswith(".gift"):
                        seen.add(resolved)
                        gift_files.append(fpath)
                    elif fname == "gift-lift.lock.json":
                        seen.add(resolved)
                        lock_files.append(fpath)
    return sorted(gift_files), sorted(lock_files)


def build_report(holes: list[LiftHole], batch_size: int, top: int | None) -> dict[str, Any]:
    ordered = sorted(
        holes,
        key=lambda h: (ZONE_ORDER.get(h.zone, 9), h.file_path, h.line, h.symbol, h.hole_id),
    )
    if top is not None and top > 0:
        ordered = ordered[:top]

    by_zone_counts: dict[str, int] = {"A": 0, "B": 0, "C": 0}
    by_file_groups: dict[str, dict[str, list[LiftHole]]] = {
        "A": defaultdict(list),
        "B": defaultdict(list),
        "C": defaultdict(list),
    }
    for hole in ordered:
        by_zone_counts[hole.zone] = by_zone_counts.get(hole.zone, 0) + 1
        by_file_groups[hole.zone][hole.file_path].append(hole)

    batches: list[dict[str, Any]] = []
    batch_idx = 1
    for zone in ("A", "B", "C"):
        zone_holes = [h for h in ordered if h.zone == zone]
        for start in range(0, len(zone_holes), max(1, batch_size)):
            chunk = zone_holes[start : start + max(1, batch_size)]
            batches.append(
                {
                    "batch_id": f"BATCH-{batch_idx:02d}-ZONE-{zone}",
                    "zone": zone,
                    "zone_label": ZONE_LABELS[zone],
                    "count": len(chunk),
                    "files": sorted({h.file_path for h in chunk}),
                    "holes": [asdict(h) for h in chunk],
                }
            )
            batch_idx += 1

    per_file_summary: list[dict[str, Any]] = []
    for zone in ("A", "B", "C"):
        for fpath in sorted(by_file_groups[zone].keys()):
            items = by_file_groups[zone][fpath]
            per_file_summary.append(
                {
                    "zone": zone,
                    "file_path": fpath,
                    "hole_count": len(items),
                    "symbols": sorted({h.symbol for h in items}),
                }
            )

    return {
        "schema_version": 1,
        "total_holes": len(ordered),
        "by_zone": by_zone_counts,
        "per_file_summary": per_file_summary,
        "convergence_batches": batches,
    }


def render_markdown(report: dict[str, Any]) -> str:
    lines: list[str] = []
    lines.append("# Gift Polyglot Migration — LIFT-HOLE Convergence Plan")
    lines.append("")
    lines.append("## 1. Summary by Zone")
    lines.append("")
    lines.append("| Zone | Target Evidence | Unresolved Holes |")
    lines.append("| :---: | :--- | :---: |")
    for zone in ("A", "B", "C"):
        lines.append(f"| **Zone {zone}** | {ZONE_LABELS[zone]} | **{report['by_zone'].get(zone, 0)}** |")
    lines.append(f"| **Total** | Convergence Backlog | **{report['total_holes']}** |")
    lines.append("")

    if not report["per_file_summary"]:
        lines.append("Zero `decide(\"LIFT-HOLE ...\")` holes detected.")
        return "\n".join(lines) + "\n"

    lines.append("## 2. File-Level Aggregation (Sorted by Zone A -> B -> C)")
    lines.append("")
    lines.append("| Zone | File | Holes | Symbols |")
    lines.append("| :---: | :--- | :---: | :--- |")
    for row in report["per_file_summary"]:
        syms = ", ".join(f"`{s}`" for s in row["symbols"])
        lines.append(f"| Zone {row['zone']} | `{row['file_path']}` | {row['hole_count']} | {syms} |")
    lines.append("")

    lines.append("## 3. Ordered Convergence Batches")
    lines.append("")
    for batch in report["convergence_batches"]:
        lines.append(f"### {batch['batch_id']} ({batch['count']} holes)")
        lines.append(f"- **Zone**: {batch['zone_label']}")
        lines.append(f"- **Files**: {', '.join(f'`{f}`' for f in batch['files'])}")
        lines.append("")
        lines.append("| Hole ID | File:Line | Symbol | Reason Code | Message |")
        lines.append("| :--- | :--- | :--- | :--- | :--- |")
        for h in batch["holes"]:
            loc = f"`{h['file_path']}:{h['line']}`" if h["line"] > 0 else f"`{h['file_path']}`"
            msg = h["message"].replace("|", "\\|")
            lines.append(f"| `{h['hole_id']}` | {loc} | `{h['symbol']}` | `{h['reason_code']}` | {msg} |")
        lines.append("")

    return "\n".join(lines)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Scan .gift files or gift-lift.lock.json for LIFT-HOLE markers and emit Zone A/B/C convergence batches."
    )
    parser.add_argument(
        "paths",
        nargs="+",
        help="One or more .gift files, directories, or gift-lift.lock.json paths.",
    )
    parser.add_argument(
        "--batch-size",
        type=int,
        default=10,
        help="Maximum holes per convergence batch (default: 10).",
    )
    parser.add_argument(
        "--top",
        type=int,
        default=None,
        help="Optional cap on total holes included after Zone A->B->C sorting.",
    )
    parser.add_argument(
        "--format",
        choices=("markdown", "json"),
        default="markdown",
        help="Output format: markdown or json (default: markdown).",
    )
    parser.add_argument(
        "--out",
        type=str,
        default=None,
        help="Optional output file path (defaults to stdout).",
    )
    parser.add_argument(
        "--fail-on-holes",
        action="store_true",
        help="Exit with code 1 if any unresolved LIFT-HOLE is found.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    input_paths = [Path(p) for p in args.paths]
    base_dir = input_paths[0] if input_paths[0].is_dir() else input_paths[0].parent

    gift_files, lock_files = collect_targets(input_paths)
    holes: list[LiftHole] = []
    for gf in gift_files:
        holes.extend(scan_gift_file(gf, base_dir))
    for lf in lock_files:
        holes.extend(scan_lockfile(lf, base_dir))

    report = build_report(holes, batch_size=args.batch_size, top=args.top)
    output = (
        json.dumps(report, indent=2, ensure_ascii=False) + "\n"
        if args.format == "json"
        else render_markdown(report)
    )

    if args.out:
        out_path = Path(args.out)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(output, encoding="utf-8")
    else:
        sys.stdout.write(output)

    if args.fail_on_holes and report["total_holes"] > 0:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
