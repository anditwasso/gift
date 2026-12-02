#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Zero-drift EN <-> zh-CN bilingual documentation verifier and lock manager.

Enforces the Gift Canonical Zero-Drift Bilingual Documentation Constitution:
1. Canonical EN docs (all tracked *.md outside docs/i18n/ and README.zh-CN.md)
   must be 100% pure English (zero stray CJK characters outside the bilingual
   top-of-page switcher line).
2. Exact 1:1 isomorphic bijection between every canonical EN Markdown file and
   its zh-CN mirror (README.md <-> README.zh-CN.md; <p> <-> docs/i18n/zh-CN/<p>).
3. Cryptographic SHA-256 staleness lock in docs/i18n/I18N_LOCK.json.
4. Structural parity: identical fenced code block count, valid bidirectional
   top language switcher, non-empty Chinese content in every zh-CN mirror.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
I18N_ROOT = ROOT / "docs" / "i18n"
ZH_ROOT = I18N_ROOT / "zh-CN"
GLOSSARY_PATH = I18N_ROOT / "GLOSSARY.toml"
LOCK_PATH = I18N_ROOT / "I18N_LOCK.json"

EXCLUDED_DIRS = {".git", "target", "node_modules", ".lake", "__pycache__"}
CJK_RE = re.compile(r"[\u4e00-\u9fff]")
FENCE_RE = re.compile(r"^\s*(`{3,}|~{3,})")
EN_SWITCHER_RE = re.compile(r"^>\s*\*\*Language\*\*:\s*\*\*English\*\*\s*\|\s*\[简体中文\]\(([^)]+)\)\s*$")
ZH_SWITCHER_RE = re.compile(r"^>\s*\*\*语言\*\*:\s*\[English\]\(([^)]+)\)\s*\|\s*\*\*简体中文\*\*(?:.*)$")


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def canonical_en_docs() -> list[str]:
    docs: list[str] = []
    for p in sorted(ROOT.rglob("*.md")):
        if any(part in EXCLUDED_DIRS for part in p.parts):
            continue
        rel = p.relative_to(ROOT).as_posix()
        if rel == "README.zh-CN.md" or rel.startswith("docs/i18n/"):
            continue
        docs.append(rel)
    return docs


def mirror_path_for(en_rel: str) -> str:
    if en_rel == "README.md":
        return "README.zh-CN.md"
    return f"docs/i18n/zh-CN/{en_rel}"


def existing_zh_mirrors() -> list[str]:
    mirrors: list[str] = []
    if (ROOT / "README.zh-CN.md").exists():
        mirrors.append("README.zh-CN.md")
    if ZH_ROOT.exists():
        for p in sorted(ZH_ROOT.rglob("*.md")):
            mirrors.append(p.relative_to(ROOT).as_posix())
    return sorted(mirrors)


def count_fences(text: str) -> int:
    return sum(1 for line in text.splitlines() if FENCE_RE.match(line))


def strip_switcher_lines(text: str) -> str:
    kept = []
    for line in text.splitlines():
        if EN_SWITCHER_RE.match(line.strip()):
            continue
        kept.append(line)
    return "\n".join(kept)


def check_switcher_target(doc_rel: str, rel_link: str) -> bool:
    doc_dir = (ROOT / doc_rel).parent
    resolved = (doc_dir / rel_link).resolve()
    return resolved.exists() and resolved.is_file()


def write_lock() -> int:
    en_docs = canonical_en_docs()
    entries: dict[str, dict[str, str]] = {}
    for en_rel in en_docs:
        en_file = ROOT / en_rel
        zh_rel = mirror_path_for(en_rel)
        zh_file = ROOT / zh_rel
        entries[en_rel] = {
            "zh_CN": zh_rel,
            "source_sha256": sha256_bytes(en_file.read_bytes()),
            "mirror_sha256": sha256_bytes(zh_file.read_bytes()) if zh_file.exists() else "",
        }
    payload = {
        "schema": "gift.i18n-lock/1",
        "normative_locale": "en",
        "target_locale": "zh-CN",
        "glossary": "docs/i18n/GLOSSARY.toml",
        "total_pairs": len(entries),
        "entries": entries,
    }
    LOCK_PATH.parent.mkdir(parents=True, exist_ok=True)
    LOCK_PATH.write_text(json.dumps(payload, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"Wrote {LOCK_PATH.relative_to(ROOT)} ({len(entries)} EN <-> zh-CN pairs).")
    return 0


def run_check() -> int:
    errors: list[str] = []

    if not GLOSSARY_PATH.exists():
        errors.append("missing docs/i18n/GLOSSARY.toml")
    else:
        try:
            tomllib.loads(GLOSSARY_PATH.read_text(encoding="utf-8"))
        except Exception as exc:
            errors.append(f"invalid TOML in docs/i18n/GLOSSARY.toml: {exc}")

    en_docs = canonical_en_docs()
    expected_mirrors = {mirror_path_for(p): p for p in en_docs}
    actual_mirrors = set(existing_zh_mirrors())

    # 1. Bijection check
    for zh_rel, en_rel in sorted(expected_mirrors.items()):
        if zh_rel not in actual_mirrors:
            errors.append(f"missing zh-CN mirror for {en_rel}: expected {zh_rel}")
    for orphan in sorted(actual_mirrors - set(expected_mirrors)):
        errors.append(f"orphan zh-CN mirror with no canonical EN source: {orphan}")

    # 2. Lock freshness check
    lock_entries: dict[str, dict[str, str]] = {}
    if not LOCK_PATH.exists():
        errors.append("missing docs/i18n/I18N_LOCK.json (run with --write-lock)")
    else:
        try:
            lock_data = json.loads(LOCK_PATH.read_text(encoding="utf-8"))
            lock_entries = lock_data.get("entries", {})
        except Exception as exc:
            errors.append(f"invalid JSON in docs/i18n/I18N_LOCK.json: {exc}")

    # 3. Per-pair purity, switcher, fence parity, CJK presence, and SHA-256 freshness
    for en_rel in en_docs:
        zh_rel = mirror_path_for(en_rel)
        en_file = ROOT / en_rel
        zh_file = ROOT / zh_rel
        en_bytes = en_file.read_bytes()
        en_text = en_bytes.decode("utf-8")

        # Pure English check on canonical EN doc (excluding switcher line)
        en_body = strip_switcher_lines(en_text)
        cjk_in_en = CJK_RE.findall(en_body)
        if cjk_in_en:
            errors.append(
                f"{en_rel}: canonical EN doc contains {len(cjk_in_en)} CJK character(s); "
                f"keep canonical docs 100% pure English"
            )

        # EN switcher check
        en_top = en_text.splitlines()[:5]
        en_sw = next((m for ln in en_top if (m := EN_SWITCHER_RE.match(ln.strip()))), None)
        if not en_sw:
            errors.append(f"{en_rel}: missing top bilingual switcher `> **Language**: **English** | [简体中文](...)`")
        elif not check_switcher_target(en_rel, en_sw.group(1)):
            errors.append(f"{en_rel}: broken zh-CN switcher target `{en_sw.group(1)}`")

        if not zh_file.exists():
            continue

        zh_bytes = zh_file.read_bytes()
        zh_text = zh_bytes.decode("utf-8")

        # zh-CN switcher check
        zh_top = zh_text.splitlines()[:5]
        zh_sw = next((m for ln in zh_top if (m := ZH_SWITCHER_RE.match(ln.strip()))), None)
        if not zh_sw:
            errors.append(f"{zh_rel}: missing top bilingual switcher `> **语言**: [English](...) | **简体中文**`")
        elif not check_switcher_target(zh_rel, zh_sw.group(1)):
            errors.append(f"{zh_rel}: broken EN switcher target `{zh_sw.group(1)}`")

        # zh-CN must actually contain Chinese prose (not an untranslated copy)
        if len(CJK_RE.findall(zh_text)) < 5:
            errors.append(f"{zh_rel}: insufficient zh-CN content (<5 CJK chars); looks untranslated")

        # Fenced code block parity
        en_fences = count_fences(en_text)
        zh_fences = count_fences(zh_text)
        if en_fences != zh_fences:
            errors.append(f"{zh_rel}: fenced code block count mismatch (EN={en_fences}, zh-CN={zh_fences})")

        # Lock freshness
        entry = lock_entries.get(en_rel)
        if not entry:
            errors.append(f"{en_rel}: missing from docs/i18n/I18N_LOCK.json")
        else:
            cur_src_sha = sha256_bytes(en_bytes)
            cur_mir_sha = sha256_bytes(zh_bytes)
            if entry.get("source_sha256") != cur_src_sha:
                errors.append(f"{en_rel}: stale zh-CN mirror (source_sha256 changed; update {zh_rel} and re-lock)")
            if entry.get("mirror_sha256") != cur_mir_sha:
                errors.append(f"{zh_rel}: mirror_sha256 drift vs I18N_LOCK.json (re-run --write-lock)")

    if errors:
        print(f"FAIL: check_i18n_sync.py found {len(errors)} issue(s):", file=sys.stderr)
        for err in errors[:60]:
            print(f"  - {err}", file=sys.stderr)
        if len(errors) > 60:
            print(f"  ... and {len(errors) - 60} more.", file=sys.stderr)
        return 1

    print(f"PASS: check_i18n_sync.py verified {len(en_docs)}/{len(en_docs)} EN <-> zh-CN pairs (0 CJK leaks, 0 stale, 0 orphans).")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Gift bilingual documentation zero-drift gate.")
    parser.add_argument("--write-lock", action="store_true", help="Regenerate docs/i18n/I18N_LOCK.json from current files.")
    parser.add_argument("--check", action="store_true", help="Verify bilingual parity and lock freshness (default).")
    args = parser.parse_args()
    if args.write_lock:
        return write_lock()
    return run_check()


if __name__ == "__main__":
    raise SystemExit(main())
