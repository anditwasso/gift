#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Exercise documentation checks against small Git worktrees."""

from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest

from check_documentation import inspect


class DocumentationTests(unittest.TestCase):
    def setUp(self):
        worktree = TemporaryDirectory()
        self.addCleanup(worktree.cleanup)
        self.root = Path(worktree.name)
        subprocess.run(["git", "init", "--quiet", str(self.root)], check=True)

    def write(self, name, content):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")

    def test_navigation_with_escaped_paths_and_anchors(self):
        self.write("docs/README.md", (
            '# [Start](README.md "title")\n'
            '[component](component/)\n'
            '[quick][guide]\n'
            '[duplicate](<How to.md#使用-1>)\n'
            '[self](#start)\n'
            '[guide]: ../spec/a(b).md "guide title"\n'
        ))
        self.write("docs/component/README.md", '<a id="custom"></a>\n[here](#custom)\n')
        self.write("docs/How to.md", "# 使用\n\n## 使用\n")
        self.write("spec/a(b).md", "# Guide\n")
        self.assertEqual(inspect(self.root), ([], 4))

    def test_missing_path_and_anchor_and_unreachable_document(self):
        self.write("docs/README.md", (
            "[bad path](missing.md)\n"
            "[wrong case](Guide.md)\n"
            "[bad anchor](guide.md#absent)\n"
            "[unused]: orphan.md\n"
        ))
        self.write("docs/guide.md", "# Present\n")
        self.write("docs/orphan.md", "# No route from the index\n")
        self.assertEqual(inspect(self.root)[0], [
            "docs/README.md:1: missing repository target missing.md",
            "docs/README.md:2: missing repository target Guide.md",
            "docs/README.md:3: missing Markdown anchor guide.md#absent",
            "docs/orphan.md: unreachable from docs/README.md",
        ])

    def test_ignores_code_comments_and_incomplete_links(self):
        self.write("docs/README.md", (
            '<!-- [hidden](absent.md) -->\n'
            '`[code](absent.md)`\n'
            '[unfinished](absent.md\n\n'
            '    [indented](absent.md)\n\n'
            '> ```md\n'
            '> [quoted code](absent.md)\n'
            '> ```\n\n'
            '```md\n'
            '[fenced](absent.md)\n'
            '```\n'
            '[`local label`](README.md)\n'
        ))
        self.assertEqual(inspect(self.root), ([], 1))


if __name__ == "__main__":
    unittest.main()
