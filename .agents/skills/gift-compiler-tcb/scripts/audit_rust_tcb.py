#!/usr/bin/env python3
"""Static Rust TCB & hygiene auditor for Gift's 11-crate workspace.

Scans production Rust source files under crates/*/src/ (excluding #[cfg(test)]
blocks and *_tests.rs test modules) for:
  1. unsafe_code usage & missing #![forbid(unsafe_code)] in crate roots
  2. Panicking / incomplete constructs: .unwrap(), .expect(, panic!(, todo!(, unimplemented!(
  3. #[allow(...)] suppressions
  4. Nondeterministic collections: HashMap / HashSet
  5. Non-cryptographic FNV-1a64 constants or helpers
  6. Duplicate public struct/enum definitions across production modules
  7. Orphan .rs modules not declared via `mod <name>`, `#[path = ...]`, or `include!(...)`

Outputs a structured JSON report and exits non-zero when hard violations exist
(or when --strict is passed and any warning/finding exists).
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys
from collections import defaultdict
from typing import Any

RE_UNSAFE = re.compile(r"\bunsafe\s*(?:\{|fn\b|impl\b|trait\b|extern\b)")
RE_PANIC_OPS = re.compile(r"(?:\.unwrap\s*\(|\.expect\s*\(|\bpanic!\s*\(|\btodo!\s*\(|\bunimplemented!\s*\()")
RE_ALLOW = re.compile(r"#!?\s*\[\s*allow\s*\([^]]*\)\s*\]")
RE_HASH_COLL = re.compile(r"\b(?:HashMap|HashSet)\b")
RE_FNV = re.compile(r"(?:0xcbf29ce484222325|0x100000001b3|\bfnv1a\b|\bfnv_1a\b)", re.IGNORECASE)
RE_PUB_TYPE = re.compile(r"^\s*pub\s+(?:struct|enum)\s+([A-Z][A-Za-z0-9_]*)\b")
RE_MOD_DECL = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*;")
RE_PATH_ATTR = re.compile(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]')
RE_INCLUDE_MACRO = re.compile(r'\binclude!\s*\(\s*"([^"]+)"\s*\)')


def find_repo_root(start: pathlib.Path) -> pathlib.Path:
    cur = start.resolve()
    for cand in [cur, *cur.parents]:
        if (cand / "Cargo.toml").is_file() and (cand / "crates").is_dir():
            return cand
    script_based = pathlib.Path(__file__).resolve().parents[4]
    if (script_based / "Cargo.toml").is_file() and (script_based / "crates").is_dir():
        return script_based
    raise FileNotFoundError("Could not locate Gift repository root with Cargo.toml and crates/")


def is_test_only_file(path: pathlib.Path) -> bool:
    name = path.name
    if name.endswith("_tests.rs") or name.endswith("_test.rs") or name.startswith("test_"):
        return True
    parts = set(path.parts)
    if "tests" in parts or "fuzzers" in parts or "benches" in parts:
        return True
    return False


def strip_rust_comments_and_strings(text: str) -> list[tuple[int, str, str]]:
    """Strip /* */ comments, // comments, normal strings, and raw strings (r#\"...\"#),
    returning (1-based lineno, raw_line, code_only_line) for each line."""
    raw_lines = text.splitlines()
    code_lines: list[str] = []
    block_depth = 0
    in_str = False
    raw_hashes: int | None = None  # None when not inside a raw string

    for line in raw_lines:
        out: list[str] = []
        i = 0
        n = len(line)
        while i < n:
            if block_depth > 0:
                if line[i : i + 2] == "/*":
                    block_depth += 1
                    i += 2
                elif line[i : i + 2] == "*/":
                    block_depth -= 1
                    i += 2
                else:
                    i += 1
                continue
            if raw_hashes is not None:
                if line[i] == '"':
                    end_seq = "#" * raw_hashes
                    if line[i + 1 : i + 1 + raw_hashes] == end_seq:
                        i += 1 + raw_hashes
                        raw_hashes = None
                        continue
                i += 1
                continue
            if in_str:
                if line[i] == "\\" and i + 1 < n:
                    i += 2
                elif line[i] == '"':
                    in_str = False
                    i += 1
                else:
                    i += 1
                continue

            if line[i : i + 2] == "//":
                break
            if line[i : i + 2] == "/*":
                block_depth += 1
                i += 2
                continue
            # Raw string start: r"...", r#"..."#, br#"..."#
            if (line[i] == "r" or (line[i : i + 2] == "br")) and (i == 0 or not (line[i - 1].isalnum() or line[i - 1] == "_")):
                j = i + (2 if line[i : i + 2] == "br" else 1)
                hashes = 0
                while j < n and line[j] == "#":
                    hashes += 1
                    j += 1
                if j < n and line[j] == '"':
                    raw_hashes = hashes
                    out.append('""')
                    i = j + 1
                    continue
            if line[i] == '"':
                in_str = True
                out.append('""')
                i += 1
                continue
            out.append(line[i])
            i += 1
        code_lines.append("".join(out))
    return [(idx + 1, raw_lines[idx], code_lines[idx]) for idx in range(len(raw_lines))]


def extract_prod_lines(text: str) -> list[tuple[int, str, str]]:
    """Return (lineno, raw_line, code_line) excluding #[cfg(test)] items/blocks."""
    entries = strip_rust_comments_and_strings(text)
    prod: list[tuple[int, str, str]] = []
    skip_cfg_test = False
    brace_depth = 0
    awaiting_block = False

    for lineno, raw, code in entries:
        stripped = code.strip()
        if not skip_cfg_test and re.match(r"^#\[\s*cfg\s*\(\s*test\s*\)\s*\]", stripped):
            skip_cfg_test = True
            awaiting_block = True
            brace_depth = 0
            continue

        if skip_cfg_test:
            opens = code.count("{")
            closes = code.count("}")
            if awaiting_block:
                if opens > 0:
                    brace_depth += opens - closes
                    awaiting_block = False
                    if brace_depth <= 0:
                        skip_cfg_test = False
                elif stripped.endswith(";") and not stripped.startswith("#["):
                    skip_cfg_test = False
            else:
                brace_depth += opens - closes
                if brace_depth <= 0:
                    skip_cfg_test = False
            continue

        prod.append((lineno, raw, code))
    return prod


def find_orphan_modules(crate_dir: pathlib.Path) -> list[str]:
    src_dir = crate_dir / "src"
    if not src_dir.is_dir():
        return []

    all_rs = sorted(src_dir.rglob("*.rs"))
    declared_targets: set[pathlib.Path] = set()
    for root_name in ("lib.rs", "main.rs"):
        rp = src_dir / root_name
        if rp.is_file():
            declared_targets.add(rp.resolve())

    for rs_file in all_rs:
        text = rs_file.read_text(encoding="utf-8", errors="replace")
        parent = rs_file.parent
        sub_base = parent if rs_file.name in ("lib.rs", "main.rs", "mod.rs") else (parent / rs_file.stem)

        pending_path: str | None = None
        for line in text.splitlines():
            for inc in RE_INCLUDE_MACRO.finditer(line):
                inc_rel = inc.group(1)
                for base in (parent, sub_base, src_dir):
                    cand = (base / inc_rel).resolve()
                    if cand.is_file():
                        declared_targets.add(cand)
            pm = RE_PATH_ATTR.search(line)
            if pm:
                pending_path = pm.group(1)
                continue
            mm = RE_MOD_DECL.match(line)
            if mm:
                mod_name = mm.group(1)
                if pending_path:
                    for base in (parent, sub_base):
                        cand = (base / pending_path).resolve()
                        if cand.is_file():
                            declared_targets.add(cand)
                    pending_path = None
                else:
                    for base in (sub_base, parent):
                        for cand in (base / f"{mod_name}.rs", base / mod_name / "mod.rs"):
                            if cand.is_file():
                                declared_targets.add(cand.resolve())
            elif line.strip() and not line.strip().startswith("#[") and not line.strip().startswith("//"):
                pending_path = None

    return [str(f) for f in all_rs if f.resolve() not in declared_targets]


def audit_crates(repo_root: pathlib.Path, crate_filter: list[str]) -> dict[str, Any]:
    crates_dir = repo_root / "crates"
    crate_dirs = sorted(d for d in crates_dir.iterdir() if d.is_dir() and (d / "Cargo.toml").is_file())
    if crate_filter:
        wanted = set(crate_filter)
        crate_dirs = [d for d in crate_dirs if d.name in wanted]

    findings: dict[str, list[dict[str, Any]]] = {
        "missing_forbid_unsafe": [],
        "unsafe_code": [],
        "panic_or_unwrap": [],
        "allow_attr": [],
        "nondeterministic_collections": [],
        "fnv1a64": [],
        "duplicate_pub_types": [],
        "orphan_modules": [],
    }

    pub_type_locs: dict[str, list[dict[str, Any]]] = defaultdict(list)
    files_scanned = 0

    for cdir in crate_dirs:
        src_dir = cdir / "src"
        if not src_dir.is_dir():
            continue

        for root_name in ("lib.rs", "main.rs"):
            rp = src_dir / root_name
            if rp.is_file():
                rtxt = rp.read_text(encoding="utf-8", errors="replace")
                if "#![forbid(unsafe_code)]" not in rtxt:
                    findings["missing_forbid_unsafe"].append(
                        {"crate": cdir.name, "file": str(rp.relative_to(repo_root))}
                    )

        for orphan in find_orphan_modules(cdir):
            rel = str(pathlib.Path(orphan).relative_to(repo_root))
            findings["orphan_modules"].append({"crate": cdir.name, "file": rel})

        for rs_file in sorted(src_dir.rglob("*.rs")):
            if is_test_only_file(rs_file):
                continue
            files_scanned += 1
            rel = str(rs_file.relative_to(repo_root))
            text = rs_file.read_text(encoding="utf-8", errors="replace")
            for lineno, raw, code in extract_prod_lines(text):
                if not code.strip():
                    continue
                if RE_UNSAFE.search(code):
                    findings["unsafe_code"].append({"crate": cdir.name, "file": rel, "line": lineno, "snippet": raw.strip()[:120]})
                if RE_PANIC_OPS.search(code):
                    findings["panic_or_unwrap"].append({"crate": cdir.name, "file": rel, "line": lineno, "snippet": raw.strip()[:120]})
                if RE_ALLOW.search(code):
                    findings["allow_attr"].append({"crate": cdir.name, "file": rel, "line": lineno, "snippet": raw.strip()[:120]})
                if RE_HASH_COLL.search(code):
                    findings["nondeterministic_collections"].append({"crate": cdir.name, "file": rel, "line": lineno, "snippet": raw.strip()[:120]})
                if RE_FNV.search(code):
                    findings["fnv1a64"].append({"crate": cdir.name, "file": rel, "line": lineno, "snippet": raw.strip()[:120]})

                tm = RE_PUB_TYPE.match(code)
                if tm:
                    pub_type_locs[tm.group(1)].append({"crate": cdir.name, "file": rel, "line": lineno})

    for type_name, locs in sorted(pub_type_locs.items()):
        unique_files = {loc["file"] for loc in locs}
        if len(unique_files) > 1:
            findings["duplicate_pub_types"].append({"type": type_name, "count": len(unique_files), "locations": locs})

    summary = {k: len(v) for k, v in findings.items()}
    hard_violations = (
        summary["missing_forbid_unsafe"]
        + summary["unsafe_code"]
        + summary["fnv1a64"]
        + summary["orphan_modules"]
    )
    return {
        "tool": "audit_rust_tcb",
        "repo_root": str(repo_root),
        "crates_scanned": [d.name for d in crate_dirs],
        "prod_files_scanned": files_scanned,
        "summary": summary,
        "hard_violation_count": hard_violations,
        "status": "PASS" if hard_violations == 0 else "FAIL",
        "findings": {k: v[:25] for k, v in findings.items()},
        "truncated_note": "Each category in 'findings' is capped at 25 entries; see 'summary' for exact totals.",
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Audit Gift Rust 2024 crates for TCB & hygiene invariants.")
    parser.add_argument("--repo-root", default=None, help="Explicit Gift repository root path")
    parser.add_argument("--crate", action="append", default=[], help="Restrict scan to specific crate name(s)")
    parser.add_argument("--strict", action="store_true", help="Exit non-zero if ANY category has findings")
    args = parser.parse_args(argv)

    repo_root = pathlib.Path(args.repo_root).resolve() if args.repo_root else find_repo_root(pathlib.Path.cwd())
    report = audit_crates(repo_root, args.crate)
    print(json.dumps(report, indent=2, ensure_ascii=False))

    if args.strict:
        total_any = sum(report["summary"].values())
        return 0 if total_any == 0 else 1
    return 0 if report["hard_violation_count"] == 0 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
