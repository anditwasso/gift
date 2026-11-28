#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Triage decide("LIFT-HOLE ...") and decide("INCIDENT-...") holes across .gift files and gift-lift.lock.json.

Zero third-party dependencies. Deterministic BTree-like sorting by Zone (A -> B -> C),
source file path, and line/symbol. Outputs structured JSON or Markdown convergence
batches for incremental polyglot migration and Stage 4 incident feedback triage.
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
MAX_TOTAL_BYTES = 256 * 1024 * 1024  # 256 MiB total repo cap per SPEC-LIFT-01 §4.3
MAX_TOTAL_FILES = 50_000  # 50,000 files cap per SPEC-LIFT-01 §4.3
BINARY_SNIFF_BYTES = 8192

DECIDE_HOLE_RE = re.compile(
    r'decide\s*\(\s*"([^"]*(?:LIFT-HOLE|INCIDENT-)[^"]*)"\s*\)',
    re.MULTILINE,
)
ZONE_TAG_RE = re.compile(r"\bZONE[\s_-]*([ABC])\b", re.IGNORECASE)
REASON_CODE_RE = re.compile(
    r"\b(LIFT-HOLE(?:-[A-Z0-9_]+)?|INCIDENT-[A-Z0-9_-]+|E-LIFT-[A-Z0-9-]+)\b"
)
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

ZONE_C_RE = re.compile(
    r"\b(?:" + "|".join(re.escape(sig) for sig in ZONE_C_SIGNALS) + r")\b",
    re.IGNORECASE,
)
ZONE_B_RE = re.compile(
    r"\b(?:" + "|".join(re.escape(sig) for sig in ZONE_B_SIGNALS) + r")\b",
    re.IGNORECASE,
)

ZONE_ORDER = {"A": 0, "B": 1, "C": 2}
ZONE_LABELS = {
    "A": "Zone A (Pure Deterministic Core -> Target: Proven)",
    "B": "Zone B (Effect & Orchestration Boundary -> Target: Dst)",
    "C": "Zone C (Permanent FFI / Unsafe Firewall -> Target: Guarded)",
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
    honesty_label: str  # Unified lattice: Draft ⊑ Guarded ⊑ Dst ⊑ Proven


def compute_hole_id(rel_path: str, symbol: str, line: int, message: str) -> str:
    payload = f"GIFT-LIFT-HOLE-V1\0{rel_path}\0{symbol}\0{line}\0{message}".encode("utf-8")
    return "sha256:" + hashlib.sha256(payload).hexdigest()[:24]


def strip_line_comment(line: str) -> str:
    """Strip '//' comments outside double-quoted string literals."""
    in_str = False
    i = 0
    n = len(line)
    while i < n:
        ch = line[i]
        if in_str:
            if ch == "\\" and i + 1 < n:
                i += 2
                continue
            if ch == '"':
                in_str = False
            i += 1
            continue
        if ch == '"':
            in_str = True
            i += 1
            continue
        if ch == "/" and i + 1 < n and line[i + 1] == "/":
            return line[:i]
        i += 1
    return line


def classify_zone(message: str, file_path: str, symbol: str) -> str:
    m_explicit = ZONE_TAG_RE.search(message)
    if m_explicit:
        return m_explicit.group(1).upper()

    # Replace underscores and path separators with spaces so word boundaries work cleanly
    # while eliminating substring false positives like "ub" in "public" or "io" in "function".
    haystack = f"{message} {file_path} {symbol}".replace("_", " ").replace("/", " ").replace(".", " ")
    if ZONE_C_RE.search(haystack):
        return "C"
    if ZONE_B_RE.search(haystack):
        return "B"
    return "A"


def extract_reason_code(message: str) -> str:
    m = REASON_CODE_RE.search(message)
    if m:
        return m.group(1)
    if "INCIDENT-" in message:
        return "INCIDENT"
    return "LIFT-HOLE"


def is_safe_regular_file(path: Path) -> int | None:
    """Return file size if safe regular file within MAX_FILE_BYTES, else None."""
    try:
        st = os.lstat(path)
    except OSError:
        return None
    if stat.S_ISLNK(st.st_mode) or not stat.S_ISREG(st.st_mode):
        return None
    if st.st_size > MAX_FILE_BYTES:
        return None
    return st.st_size


def read_text_safely(path: Path, budget: dict[str, int]) -> str | None:
    size = is_safe_regular_file(path)
    if size is None:
        return None
    if budget["bytes_read"] + size > MAX_TOTAL_BYTES:
        print(
            f"[WARN] Total byte cap ({MAX_TOTAL_BYTES} bytes) reached; skipping {path}",
            file=sys.stderr,
        )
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
            if total > MAX_FILE_BYTES or budget["bytes_read"] + total > MAX_TOTAL_BYTES:
                return None
            chunks.append(buf)
        raw = b"".join(chunks)
    finally:
        os.close(fd)

    budget["bytes_read"] += len(raw)

    if b"\x00" in raw[:BINARY_SNIFF_BYTES]:
        return None
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        return None


def scan_gift_file(path: Path, base_dir: Path, budget: dict[str, int]) -> list[LiftHole]:
    text = read_text_safely(path, budget)
    if text is None:
        return []

    try:
        rel_path = path.resolve().relative_to(base_dir.resolve()).as_posix()
    except ValueError:
        rel_path = path.name

    lines = text.splitlines()
    current_symbol = "<module>"
    holes: list[LiftHole] = []

    for idx, raw_line in enumerate(lines, start=1):
        code_line = strip_line_comment(raw_line)
        if not code_line.strip():
            continue
        decl = FN_DECL_RE.match(code_line)
        if decl:
            current_symbol = decl.group(1)
        for match in DECIDE_HOLE_RE.finditer(code_line):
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
                    honesty_label="Draft",
                )
            )
    return holes


def scan_lockfile(
    path: Path, base_dir: Path, budget: dict[str, int]
) -> tuple[list[LiftHole], set[tuple[str, str, str]]]:
    """Parse Rust `GiftLiftLockfile` / `LiftLockSymbol` JSON.

    Real Rust schema (`crates/gift-v1-frontend/src/codegen/lifter/lift_sync_triage.rs`):
      GiftLiftLockfile {
        schema: String,
        upstream_commit: String,
        symbols: BTreeMap<String, LiftLockSymbol>,
      }
      LiftLockSymbol {
        rel_path: String,
        symbol: String,
        upstream_ast_hash: String,
        base_gift_hash: String,
        resolved_holes: Vec<String>,
      }

    Returns (lockfile_holes, resolved_hole_keys) where resolved_hole_keys is a set of
    (rel_path, symbol, hole_id) tuples recorded as resolved in the lockfile.
    """
    text = read_text_safely(path, budget)
    if text is None:
        return [], set()
    try:
        data: Any = json.loads(text)
    except json.JSONDecodeError as exc:
        print(f"[WARN] Invalid JSON in {path}: {exc}", file=sys.stderr)
        return [], set()

    if not isinstance(data, dict):
        return [], set()

    try:
        lock_rel_path = path.resolve().relative_to(base_dir.resolve()).as_posix()
    except ValueError:
        lock_rel_path = path.name

    symbols = data.get("symbols", {})
    if not isinstance(symbols, dict):
        return [], set()

    holes: list[LiftHole] = []
    resolved_keys: set[tuple[str, str, str]] = set()

    for map_key in sorted(symbols.keys()):
        entry = symbols[map_key]
        if not isinstance(entry, dict):
            continue

        rel_path = str(entry.get("rel_path") or lock_rel_path)
        sym_name = str(entry.get("symbol") or map_key)
        upstream_ast_hash = str(entry.get("upstream_ast_hash") or "").strip()
        base_gift_hash = str(entry.get("base_gift_hash") or "").strip()
        raw_resolved = entry.get("resolved_holes", [])
        resolved_holes = (
            [str(h) for h in raw_resolved if isinstance(h, str)]
            if isinstance(raw_resolved, list)
            else []
        )

        for rh in resolved_holes:
            resolved_keys.add((rel_path, sym_name, rh))

        # Flag malformed or uninitialized LiftLockSymbol entries lacking required hashes
        if not upstream_ast_hash:
            msg = f"LIFT-HOLE-MISSING-UPSTREAM-HASH missing upstream_ast_hash for {sym_name}"
            zone = classify_zone(msg, rel_path, sym_name)
            holes.append(
                LiftHole(
                    hole_id=compute_hole_id(rel_path, sym_name, 0, msg),
                    zone=zone,
                    file_path=rel_path,
                    line=0,
                    symbol=sym_name,
                    reason_code="LIFT-HOLE-MISSING-UPSTREAM-HASH",
                    message=msg,
                    source_kind="lockfile",
                    honesty_label="Draft",
                )
            )
        if not base_gift_hash:
            msg = f"LIFT-HOLE-MISSING-BASE-HASH missing base_gift_hash for {sym_name}"
            zone = classify_zone(msg, rel_path, sym_name)
            holes.append(
                LiftHole(
                    hole_id=compute_hole_id(rel_path, sym_name, 0, msg),
                    zone=zone,
                    file_path=rel_path,
                    line=0,
                    symbol=sym_name,
                    reason_code="LIFT-HOLE-MISSING-BASE-HASH",
                    message=msg,
                    source_kind="lockfile",
                    honesty_label="Draft",
                )
            )

        # Also support optional unresolved_holes extension if present in triage snapshots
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
                if hid in resolved_holes:
                    continue
                holes.append(
                    LiftHole(
                        hole_id=hid,
                        zone=zone,
                        file_path=rel_path,
                        line=0,
                        symbol=sym_name,
                        reason_code=reason,
                        message=msg,
                        source_kind="lockfile",
                        honesty_label="Draft",
                    )
                )

    return holes, resolved_keys


def collect_targets(inputs: list[Path]) -> tuple[list[Path], list[Path], bool]:
    gift_files: list[Path] = []
    lock_files: list[Path] = []
    seen: set[Path] = set()
    file_limit_hit = False

    def _can_add() -> bool:
        nonlocal file_limit_hit
        if len(seen) >= MAX_TOTAL_FILES:
            if not file_limit_hit:
                print(
                    f"[WARN] Total file cap ({MAX_TOTAL_FILES} files) reached; truncating scan",
                    file=sys.stderr,
                )
                file_limit_hit = True
            return False
        return True

    for target in inputs:
        if file_limit_hit:
            break
        if not target.exists():
            print(f"[WARN] Path does not exist, skipping: {target}", file=sys.stderr)
            continue
        if target.is_file():
            resolved = target.resolve()
            if resolved in seen or not _can_add():
                continue
            seen.add(resolved)
            if target.suffix == ".gift":
                gift_files.append(target)
            elif target.name == "gift-lift.lock.json" or target.suffix == ".json":
                lock_files.append(target)
        elif target.is_dir():
            base_depth = len(target.resolve().parts)
            for root, dirs, files in os.walk(target, followlinks=False):
                if file_limit_hit:
                    dirs[:] = []
                    break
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
                        if not _can_add():
                            break
                        seen.add(resolved)
                        gift_files.append(fpath)
                    elif fname == "gift-lift.lock.json":
                        if not _can_add():
                            break
                        seen.add(resolved)
                        lock_files.append(fpath)
    return sorted(gift_files), sorted(lock_files), file_limit_hit


def build_report(
    holes: list[LiftHole],
    batch_size: int,
    top: int | None,
    resolved_count: int = 0,
    bytes_scanned: int = 0,
    file_limit_hit: bool = False,
) -> dict[str, Any]:
    ordered = sorted(
        holes,
        key=lambda h: (ZONE_ORDER.get(h.zone, 9), h.file_path, h.line, h.symbol, h.hole_id),
    )
    if top is not None and top > 0:
        ordered = ordered[:top]

    by_zone_counts: dict[str, int] = {"A": 0, "B": 0, "C": 0}
    incident_holes = 0
    by_file_groups: dict[str, dict[str, list[LiftHole]]] = {
        "A": defaultdict(list),
        "B": defaultdict(list),
        "C": defaultdict(list),
    }
    for hole in ordered:
        by_zone_counts[hole.zone] = by_zone_counts.get(hole.zone, 0) + 1
        by_file_groups[hole.zone][hole.file_path].append(hole)
        if hole.reason_code.startswith("INCIDENT"):
            incident_holes += 1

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
        "schema_version": 2,
        "evidence_lattice": "Draft ⊑ Guarded ⊑ Dst ⊑ Proven",
        "total_holes": len(ordered),
        "incident_holes": incident_holes,
        "lockfile_resolved_holes": resolved_count,
        "limits": {
            "max_depth": MAX_DEPTH,
            "max_file_bytes": MAX_FILE_BYTES,
            "max_total_bytes": MAX_TOTAL_BYTES,
            "max_total_files": MAX_TOTAL_FILES,
            "bytes_scanned": bytes_scanned,
            "file_limit_hit": file_limit_hit,
        },
        "by_zone": by_zone_counts,
        "per_file_summary": per_file_summary,
        "convergence_batches": batches,
    }


def render_markdown(report: dict[str, Any]) -> str:
    lines: list[str] = []
    lines.append("# Gift Polyglot Migration — LIFT-HOLE & INCIDENT Convergence Plan")
    lines.append("")
    lines.append("## 1. Summary by Zone")
    lines.append("")
    lines.append("| Zone | Target Evidence | Unresolved Holes |")
    lines.append("| :---: | :--- | :---: |")
    for zone in ("A", "B", "C"):
        lines.append(f"| **Zone {zone}** | {ZONE_LABELS[zone]} | **{report['by_zone'].get(zone, 0)}** |")
    lines.append(f"| **Total** | Convergence Backlog (incl. {report.get('incident_holes', 0)} INCIDENT holes) | **{report['total_holes']}** |")
    lines.append("")

    if not report["per_file_summary"]:
        lines.append('Zero `decide("LIFT-HOLE ...")` or `decide("INCIDENT-...")` holes detected.')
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
        description="Scan .gift files or gift-lift.lock.json for LIFT-HOLE and INCIDENT markers and emit Zone A/B/C convergence batches."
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
        help="Exit with code 1 if any unresolved LIFT-HOLE or INCIDENT hole is found.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    input_paths = [Path(p) for p in args.paths]
    base_dir = input_paths[0] if input_paths[0].is_dir() else input_paths[0].parent

    gift_files, lock_files, file_limit_hit = collect_targets(input_paths)
    budget = {"bytes_read": 0}
    holes: list[LiftHole] = []
    resolved_keys: set[tuple[str, str, str]] = set()

    for lf in lock_files:
        lf_holes, lf_resolved = scan_lockfile(lf, base_dir, budget)
        holes.extend(lf_holes)
        resolved_keys.update(lf_resolved)

    for gf in gift_files:
        for h in scan_gift_file(gf, base_dir, budget):
            if (h.file_path, h.symbol, h.hole_id) not in resolved_keys:
                holes.append(h)

    report = build_report(
        holes,
        batch_size=args.batch_size,
        top=args.top,
        resolved_count=len(resolved_keys),
        bytes_scanned=budget["bytes_read"],
        file_limit_hit=file_limit_hit,
    )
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
