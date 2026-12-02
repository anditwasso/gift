#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Exercise documentation checks, 5-Plane registry enforcement, anti-stub, and archive firewall."""

from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest

from check_documentation import _check_partition, _check_retirement_indexes, inspect, markdown_lines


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

    def test_five_plane_registry_anti_stub_and_unregistered_doc_detection(self):
        body = "\n".join(["# Title", "", "Overview line.", "", "## Details", "", "Substantive text."]) + "\n"
        self.write("README.md", "# Gift\n\nRoot intro.\n\n## Entry\n\nSee [docs](docs/README.md).\n")
        self.write("docs/README.md", "# Portal\n\nPortal intro.\n\n## Map\n\nSee [guide](guides/ok.md) and [archive](archive/README.md).\n")
        self.write("docs/guides/ok.md", body)
        self.write("docs/archive/README.md", "# Archive\n\nPreserved records.\n\n## Items\n\nSee [old](old.md).\n")
        self.write("docs/archive/old.md", "# Old\n")
        self.write("docs/rogue.md", body)
        self.write("docs/guides/stub.md", "# Stub\n\n[redirect](../README.md)\n")
        self.write("docs/ARCHITECTURE.toml", '''
schema = "gift.docs-architecture/1"
[architecture]
model = "5-plane"
portal = "docs/README.md"
root_entrypoint = "README.md"
archive_portal = "docs/archive/README.md"
[ownership]
guide = "docs/guides/ok.md"
[planes]
plane1 = []
plane2 = ["README.md"]
community_templates = []
plane3_tutorials = []
plane3_guides = ["docs/guides/ok.md", "docs/guides/stub.md"]
plane3_reference = []
plane3_concepts = []
plane3_architecture = []
plane3_governance = ["docs/README.md"]
plane3_adrs = []
plane4_generated = []
plane5_archive_prefixes = ["docs/archive/"]
skill_snapshot_prefixes = []
anti_stub_prefixes = ["docs/guides/"]
anti_stub_exact = ["README.md", "docs/README.md"]
''')
        errors, _ = inspect(self.root)
        self.assertTrue(any("docs/rogue.md: unregistered document" in e for e in errors), errors)
        self.assertTrue(any("docs/guides/stub.md: fails anti-stub gate" in e for e in errors), errors)
        self.assertTrue(any("docs/guides/stub.md: active page is unreachable" in e for e in errors), errors)

    def test_spine_ownership_consumer_link_and_duplicate_table_detection(self):
        tbl = "\n".join([
            "| Rule | Description |",
            "| --- | --- |",
            "| `R01` | Forbid unsafe |",
            "| `R02` | Forbid allow |",
            "| `R03` | Forbid unwrap |",
            "| `R04` | Forbid panic |",
        ])
        self.write("README.md", "# Gift\n\nRoot intro.\n\n## Entry\n\nSee [docs](docs/README.md).\n")
        self.write("docs/README.md", "# Portal\n\nMap.\n\n## Map\n\n[arch](architecture/owner.md) [guide](guides/consumer.md) [dup](guides/dup.md) [archive](archive/README.md)\n")
        self.write("docs/architecture/owner.md", f"# Owner\n\nSpec.\n\n## Rules\n\n{tbl}\n")
        # Consumer declared in [spines] without linking to owner, plus duplicate table
        self.write("docs/guides/consumer.md", "# Consumer\n\nGuide.\n\n## Notes\n\nMissing link to owner.\n")
        self.write("docs/guides/dup.md", f"# Dup\n\nGuide.\n\n## Cloned Rules\n\n{tbl}\n")
        self.write("docs/archive/README.md", "# Archive\n\nArchived records.\n\n## Index\n\nNone.\n")
        self.write("docs/ARCHITECTURE.toml", '''
schema = "gift.docs-architecture/1"
[architecture]
model = "5-plane"
portal = "docs/README.md"
root_entrypoint = "README.md"
archive_portal = "docs/archive/README.md"
[ownership]
rules = "docs/architecture/owner.md"
[planes]
plane1 = []
plane2 = ["README.md"]
community_templates = []
plane3_tutorials = []
plane3_guides = ["docs/guides/consumer.md", "docs/guides/dup.md"]
plane3_reference = []
plane3_concepts = []
plane3_architecture = ["docs/architecture/owner.md"]
plane3_governance = ["docs/README.md"]
plane3_adrs = []
plane4_generated = []
plane5_archive_prefixes = ["docs/archive/"]
skill_snapshot_prefixes = []
anti_stub_prefixes = ["docs/guides/", "docs/architecture/"]
anti_stub_exact = ["README.md", "docs/README.md"]

[spines.rules]
owner = "docs/architecture/owner.md"
consumers = ["docs/guides/consumer.md"]
forbid_outside_owner_regex = ['(?m)^\\|\\s*`R01`\\s*\\|']
''')
        errors, _ = inspect(self.root)
        self.assertTrue(any("declared consumer of [spines.rules] must link directly" in e for e in errors), errors)
        self.assertTrue(any("duplicates [spines.rules]" in e for e in errors), errors)
        self.assertTrue(any("duplicate multi-row summary table signature" in e for e in errors), errors)

    def test_mece_ownership_bijection_automation_parity_and_entity_overlap(self):
        self.write("README.md", "# Gift\n\nRoot intro.\n\n## Entry\n\nSee [docs](docs/README.md) and [archive](docs/archive/README.md).\n")
        self.write("docs/README.md", "# Portal\n\nMap.\n\n## Links\n\n[a](guides/alpha.md) [b](guides/beta.md) [g](governance/DOCS_ARCHITECTURE.md)\n")
        self.write("docs/governance/DOCS_ARCHITECTURE.md", "# Docs Arch\n\nGovernance.\n\n## Spines\n\n`alpha_spine`\n")
        self.write("docs/archive/README.md", "# Archive\n\nArchive portal.\n\n## Items\n\nNone.\n")
        self.write("scripts/README.md", "# Scripts\n\nTooling.\n\n## Verification Commands\n\n`just test` is supported. `undocumented-recipe` is a mention only.\n")
        self.write("AGENTS.md", "# Agents\n\nSkills.\n\n## Skills\n\n[Alpha](.agents/skills/gift-alpha/SKILL.md). Mention gift-undoc without a link.\n")
        self.write(".agents/skills/gift-alpha/SKILL.md", "# Alpha\n\nAlpha.\n\n## Use\n\nOK.\n")
        self.write(".agents/skills/gift-undoc/SKILL.md", "# Undoc\n\nUndoc.\n\n## Use\n\nOK.\n")
        self.write("justfile", "test:\n\techo test\n\nundocumented-recipe:\n\techo x\n")
        # Different column headers covering exact same 4 entities
        self.write("docs/guides/alpha.md", "\n".join([
            "# Alpha", "", "Text.", "", "## Table A", "",
            "| Command | Flags |", "| --- | --- |",
            "| `pkg` | f1 |", "| `sysroot` | f2 |", "| `ddc` | f3 |", "| `sbom` | f4 |",
        ]) + "\n")
        self.write("docs/guides/beta.md", "\n".join([
            "# Beta", "", "Text.", "", "## Table B", "",
            "| Workflow | Scope |", "| --- | --- |",
            "| `pkg` | s1 |", "| `sysroot` | s2 |", "| `ddc` | s3 |", "| `sbom` | s4 |",
        ]) + "\n")
        self.write("docs/ARCHITECTURE.toml", '''
schema = "gift.docs-architecture/1"
[architecture]
model = "5-plane"
portal = "docs/README.md"
root_entrypoint = "README.md"
archive_portal = "docs/archive/README.md"
enforce_mece = true

[ownership]
root_overview = "README.md"
docs_portal = "docs/README.md"
docs_architecture = "docs/governance/DOCS_ARCHITECTURE.md"
verification_tooling = "scripts/README.md"
agents = "AGENTS.md"
archive_misclassified = "docs/archive/README.md"
alpha_guide = "docs/guides/alpha.md"
dup_owner = "docs/guides/alpha.md"
# Note: docs/guides/beta.md intentionally left unowned to verify MECE completeness!

[planes]
plane1 = []
plane2 = ["README.md", "scripts/README.md", "AGENTS.md", ".agents/skills/gift-alpha/SKILL.md", ".agents/skills/gift-undoc/SKILL.md"]
community_templates = []
plane3_tutorials = []
plane3_guides = ["docs/guides/alpha.md", "docs/guides/beta.md"]
plane3_reference = []
plane3_concepts = []
plane3_architecture = []
plane3_governance = ["docs/README.md", "docs/governance/DOCS_ARCHITECTURE.md"]
plane3_adrs = []
plane4_generated = []
plane5_archive_prefixes = ["docs/archive/"]
skill_snapshot_prefixes = []
anti_stub_prefixes = []
anti_stub_exact = []

[spines.alpha_spine]
owner = "docs/guides/alpha.md"
consumers = []

[spines.unlisted_spine]
owner = "docs/guides/alpha.md"
consumers = []
''')
        errors, _ = inspect(self.root)
        self.assertTrue(any("duplicates target already owned by" in e for e in errors), errors)
        self.assertTrue(any("docs/guides/beta.md: active Plane 2/3 page has no single owner key" in e for e in errors), errors)
        self.assertTrue(any("AGENTS.md: missing skill entrypoint `gift-undoc`" in e for e in errors), errors)
        self.assertTrue(any("undocumented justfile recipe `undocumented-recipe`" in e for e in errors), errors)
        self.assertTrue(any("[spines.unlisted_spine].owner overlaps with [spines.alpha_spine]" in e for e in errors), errors)
        self.assertTrue(any("docs/archive/README.md: [ownership] applies only to active Plane 2/3 pages" in e for e in errors), errors)
        self.assertTrue(any(".agents/skills/gift-alpha/SKILL.md: active Plane 2/3 page has no single owner key" in e for e in errors), errors)
        self.assertTrue(any("overlaps 4 table entities" in e for e in errors), errors)

    def test_partition_requires_one_row_for_each_key(self):
        owner = "docs/categories.md"
        partition = {"anchor": "categories", "members": ["alpha", "beta"]}
        table = (
            '<a id="categories"></a>\n\n'
            '| Key | Description |\n'
            '| :-: | --- |\n'
            '| `alpha` | First |\n'
            '| `beta` | Second |\n'
        )
        self.assertEqual(_check_partition(self.root, owner, partition, list(markdown_lines(table))), [])
        broken = table.replace('| `beta` | Second |', '| `alpha` | Again |\n| `retired` | Stale |')
        errors = _check_partition(self.root, owner, partition, list(markdown_lines(broken)))
        self.assertEqual(errors, [
            f"{owner}#categories: missing partition member `beta`",
            f"{owner}#categories: unexpected partition member `retired`",
            f"{owner}#categories: duplicate partition member `alpha`",
        ])
        misplaced = table.replace('\n\n| Key', '\n\nParagraph.\n\n| Key')
        self.assertIn('followed by a Markdown table', _check_partition(self.root, owner, partition, list(markdown_lines(misplaced)))[0])

    def test_target_partition_uses_live_alias_and_filename(self):
        path = "bin/giftc/src/main.rs"
        owner = "docs/cli.md"
        partition = {"anchor": "targets", "source": "giftc_targets"}
        self.write(path, '''
const SUBCOMMANDS: &[(&str, Subcommand)] = &[("build", Subcommand::Build)];
const TARGET_TABLE: &[Row] = &[
    (BuildTarget::Native, &["native", "alias"], "out.bin", "Example"),
];
''')
        table = (
            '<a id="targets"></a>\n\n'
            '| Key | Aliases | Output |\n'
            '| --- | --- | --- |\n'
            '| `native` | `native`, `alias` | `out.bin` |\n'
        )
        self.assertEqual(_check_partition(self.root, owner, partition, list(markdown_lines(table))), [])
        stale = table.replace('`alias`', '`former`').replace('out.bin', 'old.bin')
        errors = _check_partition(self.root, owner, partition, list(markdown_lines(stale)))
        self.assertEqual(len(errors), 2, errors)
        self.assertIn("expected ('native', 'alias')", errors[0])
        self.assertIn("expected ('out.bin',)", errors[1])
        self.write(path, "// dispatch source format changed\n")
        error = _check_partition(self.root, owner, partition, list(markdown_lines(table)))[0]
        self.assertIn("cannot read partition universe", error)

    def test_history_verifies_obligation_coverage_and_retired_original(self):
        matrix = "historical.md"
        self.write(matrix, (
            "| **`GIFT-REQ-MEM-01/02`** | Old requirement |\n"
            "| `GIFT-REQ-REF-01` | Reverse reference only |\n"
            "| `H45-01` | Old obligation |\n"
            "| `W37-T3` | Another obligation |\n"
        ))
        self.write("old-script.sh", "# Original content\n")
        subprocess.run(["git", "add", "--", matrix, "old-script.sh"], cwd=self.root, check=True)
        subprocess.run(
            ["git", "-c", "user.name=Docs Fixture", "-c", "user.email=docs@example.invalid",
             "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "Fixture"],
            cwd=self.root, check=True,
        )
        revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=self.root, text=True).strip()
        history = {
            "revision": revision, "obligation_matrix": matrix, "retirement_revision": revision,
            "retirement_roots": ["old-script.sh"], "retirement_index": "retired",
        }
        partition = {"anchor": "obligations", "source": "historical_obligations"}
        table = (
            '<a id="obligations"></a>\n\n'
            '| ID | Route |\n'
            '| --- | --- |\n'
            '| `H45-01` | Current route |\n'
        )
        errors = _check_partition(self.root, "OPEN_GAPS.md", partition, list(markdown_lines(table)), history=history)
        self.assertEqual(errors, ["OPEN_GAPS.md#obligations: missing partition member `W37-T3`"])
        full_table = table + "| `W37-T3` | Current route |\n"
        self.assertEqual(_check_partition(self.root, "OPEN_GAPS.md", partition, list(markdown_lines(full_table)), history=history), [])
        requirement_partition = {"anchor": "requirements", "source": "historical_requirements"}
        requirements = table.replace("obligations", "requirements").replace("H45-01", "GIFT-REQ-MEM-01")
        errors = _check_partition(
            self.root, "OPEN_GAPS.md", requirement_partition, list(markdown_lines(requirements)), history=history,
        )
        self.assertEqual(errors, ["OPEN_GAPS.md#requirements: missing partition member `GIFT-REQ-MEM-02`"])
        requirements += "| `GIFT-REQ-MEM-02` | Current route |\n"
        self.assertEqual(_check_partition(
            self.root, "OPEN_GAPS.md", requirement_partition, list(markdown_lines(requirements)), history=history,
        ), [])
        requirement_partition["route_column"] = 2
        current_routes = {"docs/current.md"}
        errors = _check_partition(
            self.root, "OPEN_GAPS.md", requirement_partition, list(markdown_lines(requirements)),
            history=history, route_targets=current_routes,
        )
        self.assertEqual(len(errors), 2, errors)
        self.assertTrue(all("current owner link" in error for error in errors))
        linked_requirements = requirements.replace("Current route", "[Current](docs/current.md)")
        self.assertEqual(_check_partition(
            self.root, "OPEN_GAPS.md", requirement_partition, list(markdown_lines(linked_requirements)),
            history=history, route_targets=current_routes,
        ), [])
        portal = "docs/archive/README.md"
        active = {"docs/current.md"}
        batches = [{"anchor": "retired", "revision": revision, "roots": ["old-script.sh"]}]
        inventory = (
            '<a id="retired"></a>\n\n'
            '| Original path | Evidence | Owner |\n'
            '| --- | --- | --- |\n'
            '| `old-script.sh` | Original local check | [Current](../current.md) |\n'
        )
        def check_retirement(text, check_batches=batches):
            live_paths = {"old-script.sh"} if (self.root / "old-script.sh").is_file() else set()
            return _check_retirement_indexes(self.root, check_batches, portal, list(markdown_lines(text)), live_paths, active)
        self.assertTrue(any("unexpected partition member" in error for error in check_retirement(inventory)))
        (self.root / "old-script.sh").unlink()
        self.assertEqual(check_retirement(inventory), [])
        for text, expected in (
            (inventory.replace("[Current](../current.md)", "Unresolved owner"), "current owner link"),
            (inventory.replace("Original local check", ""), "requires original content"),
            (inventory.rsplit("| `old-script.sh`", 1)[0], "missing partition member"),
        ):
            self.assertTrue(any(expected in error for error in check_retirement(text)))

        # A second retirement batch must exclude paths already retired in later batches or live on disk.
        self.write("second-old.sh", "# Second retired script\n")
        subprocess.run(["git", "add", "--", "second-old.sh"], cwd=self.root, check=True)
        subprocess.run(
            ["git", "-c", "user.name=Docs Fixture", "-c", "user.email=docs@example.invalid",
             "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "Second fixture"],
            cwd=self.root, check=True,
        )
        revision2 = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=self.root, text=True).strip()
        (self.root / "second-old.sh").unlink()
        two_batches = [
            {"anchor": "retired", "revision": revision, "roots": ["old-script.sh", "second-old.sh"]},
            {"anchor": "retired-2", "revision": revision2, "roots": ["second-old.sh"]},
        ]
        two_inventory = (
            inventory
            + '\n<a id="retired-2"></a>\n\n'
            + '| Original path | Evidence | Owner |\n'
            + '| --- | --- | --- |\n'
            + '| `second-old.sh` | Second local check | [Current](../current.md) |\n'
        )
        self.assertEqual(check_retirement(two_inventory, two_batches), [])

    def test_enforces_zero_archive_landfill_plane4_purity_and_list_mece(self):
        self.write("README.md", "# Gift\n\nRoot intro.\n\n## Entry\n\nSee [docs](docs/README.md) and [archive](docs/archive/README.md).\n")
        self.write("docs/README.md", "# Docs\n\nPortal.\n\n## Spines\n\nSee [arch](governance/DOCS_ARCHITECTURE.md) and [A](guides/a.md) and [B](guides/b.md).\n")
        self.write("docs/governance/DOCS_ARCHITECTURE.md", "# Arch\n\n## Spines\n\n`s1`.\n")
        self.write("scripts/README.md", "# Scripts\n\n## Gates\n\nOK.\n")
        self.write("AGENTS.md", "# Agents\n\nSkills.\n")
        self.write("docs/archive/README.md", "# Archive\n\nPortal.\n\n## Provenance\n\nSee [old](old.md).\n")
        self.write("docs/archive/old.md", "# Old Draft\n\n## Landfill\n\nTrash.\n")
        self.write("docs/generated/stale.svg", "<svg/>")
        self.write("docs/guides/a.md", "# A\n\n## List\n\n- **ItemOne**: x\n- **ItemTwo**: y\n- **ItemThree**: z\n- **ItemFour**: w\n")
        self.write("docs/guides/b.md", "# B\n\n## Closed Historical Items\n\nDraft ⊑ Guarded\n\n- **ItemOne**: x\n- **ItemTwo**: y\n- **ItemThree**: z\n- **ItemFour**: w\n")
        self.write("docs/ARCHITECTURE.toml", '''
schema = "gift.docs-architecture/1"
[architecture]
model = "5-plane"
portal = "docs/README.md"
root_entrypoint = "README.md"
archive_portal = "docs/archive/README.md"
enforce_mece = true
forbid_archive_landfill = true
strict_plane4_purity = true
forbid_closed_history_in_active_docs = true

[ownership]
root_overview = "README.md"
docs_portal = "docs/README.md"
docs_architecture = "docs/governance/DOCS_ARCHITECTURE.md"
verification_tooling = "scripts/README.md"
agents = "AGENTS.md"
guide_a = "docs/guides/a.md"
guide_b = "docs/guides/b.md"

[planes]
plane1 = []
plane2 = ["README.md", "scripts/README.md", "AGENTS.md"]
community_templates = []
plane3_tutorials = []
plane3_guides = ["docs/guides/a.md", "docs/guides/b.md"]
plane3_reference = []
plane3_concepts = []
plane3_architecture = []
plane3_governance = ["docs/README.md", "docs/governance/DOCS_ARCHITECTURE.md"]
plane3_adrs = []
plane4_generated = []
plane5_archive_prefixes = ["docs/archive/"]
skill_snapshot_prefixes = []
anti_stub_prefixes = []
anti_stub_exact = []

[spines.s1]
owner = "docs/guides/a.md"
consumers = []
''')
        errors, _ = inspect(self.root)
        self.assertTrue(any("archive landfill forbidden on HEAD" in e for e in errors), errors)
        self.assertTrue(any("stale un-synced asset inside Plane 4" in e for e in errors), errors)
        self.assertTrue(any("overlaps 4 list-item keys" in e for e in errors), errors)
        self.assertTrue(any("closed-history section" in e for e in errors), errors)
        self.assertTrue(any("stale v0.1 Draft/Guarded evidence tier" in e for e in errors), errors)


if __name__ == "__main__":
    unittest.main()
