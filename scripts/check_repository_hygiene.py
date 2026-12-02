#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check canonical repository links, Action pins, and preserved remote refs."""

import json
import os
import re
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
RECORD = ROOT / "docs/governance/REPOSITORY_HYGIENE.md"
REF_ROW = re.compile(r"^\| `(refs/tags/[^\s`]+)` \| `([0-9a-f]{40})` \|", re.MULTILINE)
ACTION = re.compile(r"^\s*(?:-\s*)?uses:\s*(\S+)", re.MULTILINE)
PIN = re.compile(r"[\w.-]+/[\w./-]+@[0-9a-f]{40}")


def resolve_repo():
    env_repo = os.environ.get("GITHUB_REPOSITORY")
    if env_repo:
        return env_repo
    try:
        return subprocess.check_output(
            ["gh", "repo", "view", "--json", "nameWithOwner", "--jq", ".nameWithOwner"],
            cwd=ROOT,
            encoding="utf-8",
            stderr=subprocess.DEVNULL,
        ).strip()
    except (FileNotFoundError, subprocess.CalledProcessError):
        return None


def verify(repo):
    errors = []
    for workflow in sorted((ROOT / ".github/workflows").glob("*.yml")):
        for action in ACTION.findall(workflow.read_text(encoding="utf-8")):
            if not (action.startswith("./") or PIN.fullmatch(action)):
                errors.append(f"{workflow.name}: action lacks a full SHA: {action}")
    stale = subprocess.run(
        ["git", "grep", "-l", "-F", "-e", "github.com/gift-lang/gift", "-e",
         "github.com/sec-platform/gift", "-e", "@gift-lang/maintainers", "--",
         "GOVERNANCE.md", "MAINTAINERS.md", "CONTRIBUTING.md", "CLA.md",
         "NOTICE", "TRADEMARK.md", "CITATION.cff",
         ".github", "editors", "rfcs", "scripts/install.sh", "scripts/install.ps1",
         "docs/README.md", "docs/tutorials", "docs/guides", "docs/reference", "docs/concepts"],
        cwd=ROOT, text=True, capture_output=True,
    )
    if stale.returncode not in (0, 1):
        raise RuntimeError(stale.stderr.strip())
    errors.extend(f"{path}: stale Gift repository identity" for path in stale.stdout.splitlines())
    rows = REF_ROW.findall(RECORD.read_text(encoding="utf-8"))
    if not rows or len(rows) != len(dict(rows)):
        raise ValueError("Missing or duplicate preserved refs in the closeout record")

    remote_checked = False
    if repo:
        try:
            response = subprocess.check_output(
                ["gh", "api", f"repos/{repo}/git/matching-refs/tags/"],
                cwd=ROOT,
                encoding="utf-8",
            )
            remote = {item["ref"]: item["object"]["sha"] for item in json.loads(response)}
            for ref, sha in rows:
                if remote.get(ref) != sha:
                    errors.append(f"{ref}: expected {sha}, found {remote.get(ref, 'missing')}")
            remote_checked = True
        except FileNotFoundError:
            pass

    if errors:
        sys.exit("\n".join(errors))
    if remote_checked:
        print(f"Verified {len(rows)} preserved refs and the current repository links and Action pins")
    else:
        print(
            f"Verified current repository links, Action pins, and {len(rows)} local closeout ref records "
            "(remote tag check skipped: GITHUB_REPOSITORY unset or gh CLI unavailable)"
        )


if __name__ == "__main__":
    verify(resolve_repo())
