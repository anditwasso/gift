#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Zero-intrusion, zero-drift staging projector for the Gift VitePress site.

Projects canonical repository Markdown sources and static Wasm playground assets
into `website/src/` at build time without modifying any tracked file under `docs/`
or the repository root:

  - `README.md` + root Markdown charters  -> `website/src/`
  - `docs/**/*.md` (excluding `docs/i18n`) -> `website/src/docs/`
  - `spec/**/*.md`                         -> `website/src/spec/`
  - `README.zh-CN.md`                      -> `website/src/zh-CN/index.md`
  - `docs/i18n/zh-CN/**/*.md`              -> `website/src/zh-CN/`
  - `playground/` (HTML/JS/JSON/Wasm)      -> `website/src/public/playground/`
"""

from __future__ import annotations

import argparse
import shutil
import sys
from pathlib import Path
from typing import Tuple


ROOT_MARKDOWN_FILES: Tuple[str, ...] = (
    "ARCHITECTURE.md",
    "CHANGELOG.md",
    "CONTRIBUTING.md",
    "GOVERNANCE.md",
    "MAINTAINERS.md",
    "OPEN_GAPS.md",
    "PROJECT_STATUS.md",
    "ROADMAP.md",
    "SECURITY.md",
    "STABILITY.md",
    "TRADEMARK.md",
    "TRUST_BOUNDARY.md",
)

PLAYGROUND_REQUIRED_FILES: Tuple[str, ...] = (
    "index.html",
    "app.js",
    "presets.json",
    "gift_wasm_client_bg.wasm",
)


def copy_file(src: Path, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)


def project_tree(src_root: Path, dst_root: Path, skip_prefix: Tuple[str, ...] = ()) -> int:
    count = 0
    if not src_root.is_dir():
        return 0
    for src in sorted(src_root.rglob("*.md")):
        if not src.is_file():
            continue
        rel = src.relative_to(src_root)
        if skip_prefix and rel.parts[: len(skip_prefix)] == skip_prefix:
            continue
        copy_file(src, dst_root / rel)
        count += 1
    return count


def prepare_site(repo_root: Path, out_dir: Path) -> int:
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    en_count = 0
    readme_en = repo_root / "README.md"
    if not readme_en.is_file():
        print(f"ERROR: missing canonical root README.md at {readme_en}", file=sys.stderr)
        return 1
    copy_file(readme_en, out_dir / "index.md")
    en_count += 1

    for name in ROOT_MARKDOWN_FILES:
        src = repo_root / name
        if src.is_file():
            copy_file(src, out_dir / name)
            en_count += 1

    en_count += project_tree(repo_root / "docs", out_dir / "docs", skip_prefix=("i18n",))
    en_count += project_tree(repo_root / "spec", out_dir / "spec")

    zh_count = 0
    zh_root = out_dir / "zh-CN"
    readme_zh = repo_root / "README.zh-CN.md"
    if readme_zh.is_file():
        copy_file(readme_zh, zh_root / "index.md")
        zh_count += 1
    zh_count += project_tree(repo_root / "docs" / "i18n" / "zh-CN", zh_root)

    pg_src = repo_root / "playground"
    pg_dst = out_dir / "public" / "playground"
    pg_count = 0
    if not pg_src.is_dir():
        print(f"ERROR: missing playground directory at {pg_src}", file=sys.stderr)
        return 1
    for required in PLAYGROUND_REQUIRED_FILES:
        if not (pg_src / required).is_file():
            print(f"ERROR: missing required playground asset {pg_src / required}", file=sys.stderr)
            return 1
    for item in sorted(pg_src.rglob("*")):
        if item.is_file():
            copy_file(item, pg_dst / item.relative_to(pg_src))
            pg_count += 1

    print(
        f"[prepare_site] PASS: projected {en_count} EN pages, {zh_count} zh-CN pages, "
        f"and {pg_count} playground assets into {out_dir}"
    )
    return 0


def main() -> int:
    website_dir = Path(__file__).resolve().parent.parent
    default_repo = website_dir.parent
    default_out = website_dir / "src"

    parser = argparse.ArgumentParser(
        description="Project Gift EN/zh-CN docs and Wasm playground into website/src/."
    )
    parser.add_argument("--repo-root", type=Path, default=default_repo)
    parser.add_argument("--out-dir", type=Path, default=default_out)
    args = parser.parse_args()
    return prepare_site(args.repo_root.resolve(), args.out_dir.resolve())


if __name__ == "__main__":
    sys.exit(main())
