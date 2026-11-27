#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Static Rust TCB & hygiene auditor for Gift's 11-crate workspace.

Scans production Rust source files under crates/*/src/ (excluding #[cfg(test)]
blocks, #[cfg(test)]-gated submodules, and *_tests.rs test modules) for:
  1. Ungated unsafe_code usage & missing #![forbid(unsafe_code)] in crate roots
     (positive wasm32-gated unsafe blocks such as wasm_abi.rs are separated into
     `wasm32_gated_unsafe` rather than counted as native violations)
  2. Panicking / incomplete constructs: .unwrap(), .expect(, panic!(, todo!(, unimplemented!(
  3. Non-test #[allow(...)] suppressions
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

RE_UNSAFE = re.compile(r"(?:\bunsafe\s*(?:\{|fn\b|impl\b|trait\b|extern\b)|#\[\s*unsafe\s*\()")
RE_PANIC_OPS = re.compile(r"(?:\.unwrap\s*\(|\.expect\s*\(|\bpanic!\s*\(|\btodo!\s*\(|\bunimplemented!\s*\()")
RE_ALLOW = re.compile(r"#!?\s*\[\s*allow\s*\([^]]*\)\s*\]")
RE_HASH_COLL = re.compile(r"\b(?:HashMap|HashSet)\b")
RE_FNV = re.compile(r"(?:0xcbf29ce484222325|0x100000001b3|\bfnv1a\b|\bfnv_1a\b)", re.IGNORECASE)
RE_PUB_TYPE = re.compile(r"^\s*pub\s+(?:struct|enum)\s+([A-Z][A-Za-z0-9_]*)\b")
RE_MOD_DECL = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*;")
RE_PATH_ATTR = re.compile(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]')
RE_INCLUDE_MACRO = re.compile(r'\binclude!\s*\(\s*"([^"]+)"\s*\)')
RE_CHAR_LITERAL = re.compile(r"^'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,6}\}|.)|[^'\\])'")
RE_CFG_TEST_PREFIX = re.compile(r"^#\[\s*cfg\s*\(\s*(?:test|all\s*\(\s*test\b[^)]*\))\s*\)\s*\]")
RE_CFG_ATTR_PREFIX = re.compile(r"^#\[\s*cfg\s*\((.+)\)\s*\]")
RE_FORBID_UNSAFE = re.compile(
    r'#!\s*\[\s*(?:forbid\s*\(\s*unsafe_code\s*\)|cfg_attr\s*\(\s*not\s*\(\s*target_arch\s*=\s*"wasm32"\s*\)\s*,\s*forbid\s*\(\s*unsafe_code\s*\)\s*\))\s*\]'
)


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


def _lex_rust_lines(text: str) -> list[tuple[int, str, str, str]]:
    """Lex Rust source line-by-line, stripping comments and string/char literals accurately.

    Handles:
      - Nested /* ... */ block comments and // line comments
      - Character literals ('a', '"', '\\'', '\\x7f', '\\u{1234}') & byte char literals (b'"')
        without confusing them with Rust lifetimes ('a, 'static, '_)
      - Normal strings ("..."), byte strings (b"..."), C-strings (c"...")
      - Raw strings (r"...", r#"..."#, br#"..."#, cr#"..."#) including multiline spans

    Returns (1-based lineno, raw_line, no_comment_line, code_only_line).
    """
    raw_lines = text.splitlines()
    results: list[tuple[int, str, str, str]] = []
    block_depth = 0
    in_str = False
    raw_hashes: int | None = None

    for idx, line in enumerate(raw_lines):
        no_comment: list[str] = []
        code_out: list[str] = []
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
                        no_comment.append(line[i : i + 1 + raw_hashes])
                        i += 1 + raw_hashes
                        raw_hashes = None
                        continue
                no_comment.append(line[i])
                i += 1
                continue

            if in_str:
                if line[i] == "\\" and i + 1 < n:
                    no_comment.append(line[i : i + 2])
                    i += 2
                elif line[i] == '"':
                    no_comment.append('"')
                    in_str = False
                    i += 1
                else:
                    no_comment.append(line[i])
                    i += 1
                continue

            if line[i : i + 2] == "//":
                break
            if line[i : i + 2] == "/*":
                block_depth += 1
                i += 2
                continue

            prev_is_ident = i > 0 and (line[i - 1].isalnum() or line[i - 1] == "_")

            # Byte character literal: b'...' (e.g. b'"', b'\'')
            if not prev_is_ident and line[i] == "b" and i + 1 < n and line[i + 1] == "'":
                cm = RE_CHAR_LITERAL.match(line[i + 1 :])
                if cm:
                    tok_end = i + 1 + cm.end()
                    no_comment.append(line[i:tok_end])
                    code_out.append("b' '")
                    i = tok_end
                    continue

            # Character literal: '...' (distinct from lifetimes like 'a or 'static)
            if line[i] == "'":
                cm = RE_CHAR_LITERAL.match(line[i:])
                if cm:
                    tok_end = i + cm.end()
                    no_comment.append(line[i:tok_end])
                    code_out.append("' '")
                    i = tok_end
                    continue

            # Prefixed strings: r"...", r#"..."#, br#"..."#, cr#"..."#, b"...", c"..."
            if not prev_is_ident:
                if line[i : i + 2] in ("br", "cr"):
                    j = i + 2
                    hashes = 0
                    while j < n and line[j] == "#":
                        hashes += 1
                        j += 1
                    if j < n and line[j] == '"':
                        raw_hashes = hashes
                        no_comment.append(line[i : j + 1])
                        code_out.append('""')
                        i = j + 1
                        continue
                elif line[i] == "r":
                    j = i + 1
                    hashes = 0
                    while j < n and line[j] == "#":
                        hashes += 1
                        j += 1
                    if j < n and line[j] == '"':
                        raw_hashes = hashes
                        no_comment.append(line[i : j + 1])
                        code_out.append('""')
                        i = j + 1
                        continue
                elif line[i] in ("b", "c") and i + 1 < n and line[i + 1] == '"':
                    in_str = True
                    no_comment.append(line[i : i + 2])
                    code_out.append('""')
                    i += 2
                    continue

            if line[i] == '"':
                in_str = True
                no_comment.append('"')
                code_out.append('""')
                i += 1
                continue

            no_comment.append(line[i])
            code_out.append(line[i])
            i += 1

        results.append((idx + 1, line, "".join(no_comment), "".join(code_out)))
    return results


def strip_rust_comments_and_strings(text: str) -> list[tuple[int, str, str]]:
    """Strip comments and string/char literals, returning (1-based lineno, raw_line, code_only_line)."""
    return [(lineno, raw, code) for lineno, raw, _nc, code in _lex_rust_lines(text)]


def is_positive_wasm32_cfg(no_comment_stripped: str) -> bool:
    """Return True only for positive wasm32 target gates, never for `not(...wasm32...)` or `any(...)`."""
    m = RE_CFG_ATTR_PREFIX.match(no_comment_stripped)
    if not m:
        return False
    expr = m.group(1).strip()
    if re.fullmatch(r'target_arch\s*=\s*"wasm32"', expr):
        return True
    if expr.startswith("all(") and expr.endswith(")"):
        inner = expr[4:-1]
        if re.search(r'not\s*\([^)]*target_arch\s*=\s*"wasm32"', inner):
            return False
        if re.search(r'target_arch\s*=\s*"wasm32"', inner):
            return True
    return False


def _advance_gated_scope(code_fragment: str, awaiting_block: bool, brace_depth: int) -> tuple[bool, bool, int]:
    """Update (still_in_scope, awaiting_block, brace_depth) for a cfg-gated item/block."""
    stripped = code_fragment.strip()
    opens = code_fragment.count("{")
    closes = code_fragment.count("}")
    if awaiting_block:
        if opens > 0:
            brace_depth += opens - closes
            awaiting_block = False
            if brace_depth <= 0:
                return False, False, 0
        elif stripped.endswith(";") and not stripped.startswith("#["):
            return False, False, 0
        return True, awaiting_block, brace_depth

    brace_depth += opens - closes
    if brace_depth <= 0:
        return False, False, 0
    return True, False, brace_depth


def extract_prod_lines_with_gate(text: str) -> list[tuple[int, str, str, bool]]:
    """Return (lineno, raw_line, code_line, is_wasm32_gated) excluding #[cfg(test)] items/blocks."""
    entries = _lex_rust_lines(text)
    prod: list[tuple[int, str, str, bool]] = []

    skip_cfg_test = False
    test_awaiting_block = False
    test_brace_depth = 0

    in_wasm32_gate = False
    wasm32_awaiting_block = False
    wasm32_brace_depth = 0

    for lineno, raw, no_comment, code in entries:
        code_stripped = code.strip()
        nc_stripped = no_comment.strip()

        if not skip_cfg_test:
            tm = RE_CFG_TEST_PREFIX.match(code_stripped)
            if tm:
                skip_cfg_test = True
                test_awaiting_block = True
                test_brace_depth = 0
                rest = code_stripped[tm.end() :]
                if rest.strip():
                    skip_cfg_test, test_awaiting_block, test_brace_depth = _advance_gated_scope(
                        rest, test_awaiting_block, test_brace_depth
                    )
                continue

        if skip_cfg_test:
            skip_cfg_test, test_awaiting_block, test_brace_depth = _advance_gated_scope(
                code, test_awaiting_block, test_brace_depth
            )
            continue

        line_wasm32_gated = in_wasm32_gate
        if not in_wasm32_gate and is_positive_wasm32_cfg(nc_stripped):
            in_wasm32_gate = True
            wasm32_awaiting_block = True
            wasm32_brace_depth = 0
            line_wasm32_gated = True
            cm_code = RE_CFG_ATTR_PREFIX.match(code_stripped)
            rest_code = code_stripped[cm_code.end() :] if cm_code else ""
            if rest_code.strip():
                in_wasm32_gate, wasm32_awaiting_block, wasm32_brace_depth = _advance_gated_scope(
                    rest_code, wasm32_awaiting_block, wasm32_brace_depth
                )
        elif in_wasm32_gate:
            in_wasm32_gate, wasm32_awaiting_block, wasm32_brace_depth = _advance_gated_scope(
                code, wasm32_awaiting_block, wasm32_brace_depth
            )

        prod.append((lineno, raw, code, line_wasm32_gated))
    return prod


def extract_prod_lines(text: str) -> list[tuple[int, str, str]]:
    """Return (lineno, raw_line, code_line) excluding #[cfg(test)] items/blocks."""
    return [(lineno, raw, code) for lineno, raw, code, _w in extract_prod_lines_with_gate(text)]


def collect_cfg_test_subfiles(crate_dir: pathlib.Path) -> set[pathlib.Path]:
    """Identify external .rs files declared strictly under #[cfg(test)]."""
    src_dir = crate_dir / "src"
    if not src_dir.is_dir():
        return set()

    test_files: set[pathlib.Path] = set()
    for rs_file in sorted(src_dir.rglob("*.rs")):
        text = rs_file.read_text(encoding="utf-8", errors="replace")
        parent = rs_file.parent
        sub_base = parent if rs_file.name in ("lib.rs", "main.rs", "mod.rs") else (parent / rs_file.stem)

        pending_cfg_test = False
        pending_path: str | None = None
        for _lineno, _raw, no_comment, code in _lex_rust_lines(text):
            c_strip = code.strip()
            nc_strip = no_comment.strip()
            if not c_strip:
                continue
            if RE_CFG_TEST_PREFIX.match(c_strip):
                pending_cfg_test = True
                continue
            pm = RE_PATH_ATTR.search(nc_strip)
            if pm:
                pending_path = pm.group(1)
                continue
            mm = RE_MOD_DECL.match(c_strip)
            if mm:
                if pending_cfg_test:
                    mod_name = mm.group(1)
                    if pending_path:
                        for base in (parent, sub_base):
                            cand = (base / pending_path).resolve()
                            if cand.is_file():
                                test_files.add(cand)
                    else:
                        for base in (sub_base, parent):
                            for cand in (base / f"{mod_name}.rs", base / mod_name / "mod.rs"):
                                if cand.is_file():
                                    test_files.add(cand.resolve())
                pending_cfg_test = False
                pending_path = None
            elif not c_strip.startswith("#["):
                pending_cfg_test = False
                pending_path = None
    return test_files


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
        for _lineno, _raw, no_comment, code in _lex_rust_lines(text):
            for inc in RE_INCLUDE_MACRO.finditer(no_comment):
                inc_rel = inc.group(1)
                for base in (parent, sub_base, src_dir):
                    cand = (base / inc_rel).resolve()
                    if cand.is_file():
                        declared_targets.add(cand)
            pm = RE_PATH_ATTR.search(no_comment)
            if pm:
                pending_path = pm.group(1)
                continue
            mm = RE_MOD_DECL.match(code)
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
            elif code.strip() and not code.strip().startswith("#["):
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
        "wasm32_gated_unsafe": [],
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
                has_forbid = any(RE_FORBID_UNSAFE.search(nc) for _ln, _raw, nc, _code in _lex_rust_lines(rtxt))
                if not has_forbid:
                    findings["missing_forbid_unsafe"].append(
                        {"crate": cdir.name, "file": str(rp.relative_to(repo_root))}
                    )

        for orphan in find_orphan_modules(cdir):
            rel = str(pathlib.Path(orphan).relative_to(repo_root))
            findings["orphan_modules"].append({"crate": cdir.name, "file": rel})

        cfg_test_subfiles = collect_cfg_test_subfiles(cdir)

        for rs_file in sorted(src_dir.rglob("*.rs")):
            if is_test_only_file(rs_file) or rs_file.resolve() in cfg_test_subfiles:
                continue
            files_scanned += 1
            rel = str(rs_file.relative_to(repo_root))
            text = rs_file.read_text(encoding="utf-8", errors="replace")
            for lineno, raw, code, is_wasm32_gated in extract_prod_lines_with_gate(text):
                if not code.strip():
                    continue
                if RE_UNSAFE.search(code):
                    entry = {"crate": cdir.name, "file": rel, "line": lineno, "snippet": raw.strip()[:120]}
                    if is_wasm32_gated:
                        findings["wasm32_gated_unsafe"].append(entry)
                    else:
                        findings["unsafe_code"].append(entry)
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
