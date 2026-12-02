#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check links, heading anchors, 5-Plane SSOT registry, anti-stub rules, and CLI/sync parity."""

from collections import Counter, defaultdict
from functools import cache
from html import unescape
from pathlib import Path, PurePosixPath
from posixpath import normpath
import re
import subprocess
import sys
import tomllib
import unicodedata
from urllib.parse import unquote, urlsplit

from sync_docs import parse_giftc_surface, parse_gift_ops_surface, parse_gift_verifier_options


ROOT = Path(__file__).resolve().parent.parent
INDEX = "docs/README.md"
ROOT_DOC = "README.md"
LAYOUT = "docs/ARCHITECTURE.toml"
FENCE = re.compile(r"^ *(?:(?:[-+*]|\d+[.)])[ \t]+)?(`{3,}|~{3,})(.*)$")
QUOTE = re.compile(r"^(?: {0,3}>[ \t]?)+")
COMMENT = re.compile(r"<!--.*?-->", re.DOTALL)
CODE = re.compile(r"(?<!`)(`+)(?!`).*?(?<!`)\1(?!`)")
LABEL = r"(?<!\\)!?\[((?:[^\[\]\\]|\\.|(?:\[[^\[\]\n]*\]))*)\]"
DESTINATION = r"(?:<([^>\n]+)>|((?:[^\s()]|\([^\s()]*\))+))"
TITLE = r"""(?:[ \t]+(?:"[^"]*"|'[^']*'|\([^()]*\)))?"""
INLINE = re.compile(LABEL + r"\([ \t]*" + DESTINATION + TITLE + r"[ \t]*\)")
DEFINITION = re.compile(r"^ {0,3}\[([^\]]+)\]:[ \t]*" + DESTINATION + TITLE + r"[ \t]*$")
REFERENCE = re.compile(LABEL + r"(?:\[([^\]]*)\])?")
HEADING = re.compile(r"^ {0,3}#{1,6}[ \t]+(.+?)(?:[ \t]+#+)?[ \t]*$")
SETEXT = re.compile(r"^ {0,3}(?:=+|-+)[ \t]*$")
HTML_ID = re.compile(r"""<[^>]+?\s(?:id|name)=["']([^"']+)["']""")
TABLE_DIVIDER = re.compile(r"^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)+\|?\s*$")


def markdown_lines(source):
    """Yield numbered prose lines outside fenced code and HTML comments."""
    source = COMMENT.sub(lambda match: "\n" * match[0].count("\n"), source)
    fence = None
    for number, line in enumerate(source.splitlines(), 1):
        quote = QUOTE.match(line)
        quoted = bool(quote)
        content = line[quote.end():] if quote else line
        marker = FENCE.match(content)
        if fence and quoted == fence[1]:
            opener = fence[0]
            if marker and marker[1][0] == opener[0] and len(marker[1]) >= len(opener) and not marker[2].strip():
                fence = None
            continue
        if marker:
            fence = marker[1], quoted
        elif not content.startswith(("    ", "\t")):
            yield number, content


def anchors(lines):
    names = set()
    heading_names = set()
    previous = ""
    for _, line in lines:
        names.update(HTML_ID.findall(line))
        heading = HEADING.match(line)
        if heading or (previous.strip() and SETEXT.fullmatch(line)):
            title = heading[1] if heading else previous.strip()
            title = unescape(INLINE.sub(lambda match: match[1], title))
            slug = "".join(
                char for char in title.lower().replace(" ", "-")
                if char in "-_" or unicodedata.category(char)[0] in "LMN"
            )
            name = slug
            suffix = 1
            while name in heading_names:
                name = f"{slug}-{suffix}"
                suffix += 1
            heading_names.add(name)
        previous = line
    return names | heading_names


def reference_key(label):
    return " ".join(label.split()).casefold()


def document_targets(lines):
    definitions = {}
    for _, line in lines:
        if match := DEFINITION.fullmatch(line):
            definitions.setdefault(reference_key(match[1]), match[2] or match[3])

    for number, line in lines:
        if DEFINITION.fullmatch(line):
            continue
        masked = CODE.sub(lambda match: " " * len(match[0]), line)
        for match in INLINE.finditer(masked):
            group = 2 if match[2] is not None else 3
            yield number, line[match.start(group):match.end(group)]
        for ref in REFERENCE.finditer(INLINE.sub("", masked)):
            target = definitions.get(reference_key(ref[2] or ref[1]))
            if target:
                yield number, target


def repository_paths(root):
    listing = subprocess.check_output(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"], cwd=root,
    ).decode("utf-8")
    return {name for name in listing.split("\0") if name and (root / name).exists()}


def reachable_from(graph, starts, allowed):
    reached = set()
    pending = [s for s in starts if s in allowed]
    while pending:
        name = pending.pop()
        if name not in reached:
            reached.add(name)
            pending.extend((graph[name] & allowed) - reached)
    return reached


def _historical_matrix(root, history):
    revision = history["revision"]
    matrix = history["obligation_matrix"]
    try:
        return subprocess.check_output(
            ["git", "show", f"{revision}:{matrix}"], cwd=root, encoding="utf-8",
            stderr=subprocess.PIPE,
        )
    except subprocess.CalledProcessError as error:
        raise ValueError(f"cannot retrieve {revision}:{matrix}; check out the repository history") from error


def _historical_requirements(source):
    # The old forward table combined same-domain IDs using slash suffixes.
    pattern = re.compile(r"\|\s*\*\*`(GIFT-REQ-[A-Z]+-)(\d+(?:/\d+)*)`\*\*\s*\|")
    return [(match[1] + number, ()) for line in source.splitlines()
            if (match := pattern.match(line)) for number in match[2].split("/")]


def _retirement_universe(root, batch, excluded_paths):
    """Read the removed paths from a fixed tree, independent of the staged diff."""
    revision = batch["revision"]
    tree = subprocess.run(
        ["git", "ls-tree", "-r", "-z", revision, "--", *batch["roots"]],
        cwd=root, capture_output=True,
    )
    if tree.returncode:
        raise ValueError(f"cannot retrieve retirement baseline {revision}; retain it in the checkout history")
    retired = {}
    for entry in tree.stdout.decode("utf-8").split("\0"):
        if not entry:
            continue
        metadata, path = entry.split("\t", 1)
        _, kind, object_id = metadata.split()
        if kind == "blob" and path not in excluded_paths:
            retired[path] = object_id
    return retired


def _check_retirement_indexes(root, batches, portal, lines, live_paths, current_owners):
    errors = []
    excluded_paths = set(live_paths)
    for batch in reversed(batches):
        try:
            originals = _retirement_universe(root, batch, excluded_paths)
        except (OSError, ValueError) as error:
            errors.append(f"{portal}: {error}")
            continue
        errors.extend(_check_retirement_index(root, batch, portal, lines, originals, current_owners))
        excluded_paths.update(originals)
    return errors


def _check_retirement_index(root, batch, portal, lines, originals, current_owners):
    errors = _check_partition(
        root, portal, {"anchor": batch["anchor"], "members": list(originals), "route_column": 3}, lines,
        route_targets=current_owners,
    )
    if not originals:
        return errors
    revision = batch["revision"]
    result = subprocess.run(
        ["git", "cat-file", "--batch-check=%(objecttype)"], cwd=root, encoding="utf-8",
        input="".join(f"{object_id}\n" for object_id in originals.values()), capture_output=True,
    )
    objects = result.stdout.splitlines()
    if result.returncode or len(objects) != len(originals):
        return [f"{LAYOUT}: could not read all registered retired paths from Git"]
    for path, kind in zip(originals, objects, strict=True):
        if kind != "blob":
            errors.append(f"{path}: retirement requires an original blob at {revision}:{path}")
    return errors


def _partition_source(root, source, history):
    """Return row keys and any source-owned columns in document order."""
    if source in {"giftc_commands", "giftc_targets"}:
        commands, targets = parse_giftc_surface(root)
        if source == "giftc_commands":
            return [(command, ()) for command in commands]
        return [(key, (tuple(aliases), (filename,))) for key, aliases, filename, _ in targets]
    if source == "gift_ops_commands":
        return [(command, ()) for command in parse_gift_ops_surface(root)]
    if source == "gift_verifier_options":
        return [(options[0], (tuple(options[1:]),)) for options in parse_gift_verifier_options(root)]
    if source == "rust0_audit_rules":
        path = root / "crates/gift-codegen/src/rust0/audit.rs"
        rules = re.findall(r'AuditRule \{\s*id: "([^"]+)",\s*diag: "([^"]+)"', path.read_text(encoding="utf-8"))
        return [(key, ((diagnostic,),)) for key, diagnostic in rules]
    if source == "adr_records":
        adr_dir = root / "docs/adr"
        records = list(adr_dir.glob("ADR-*.md")) + list((adr_dir / "superseded").glob("ADR-*.md"))
        return [(match[1], ()) for path in sorted(records)
                if (match := re.match(r"(ADR-\d+)_", path.name)) and match[1] != "ADR-000"]
    if source == "historical_obligations":
        pattern = re.compile(r"\|\s*`(H45-\d+|W(?:37|38)-T\d+|W39-S\d+)`\s*\|")
        return [(match[1], ()) for line in _historical_matrix(root, history).splitlines()
                if (match := pattern.match(line))]
    if source == "historical_requirements":
        return _historical_requirements(_historical_matrix(root, history))
    raise ValueError(f"unknown partition source {source!r}")


def _table_fields(line):
    return [cell.strip() for cell in re.split(r"(?<!\\)\|", line.strip().strip("|"))]


def _check_partition(root, owner, partition, lines, *, history=None, route_targets=None):
    """Compare a declared table with the finite universe it claims to cover."""
    anchor = partition["anchor"]
    location = f"{owner}#{anchor}"
    if ("source" in partition) == ("members" in partition):
        return [f"{location}: partition must declare either source or members"]
    try:
        expected_rows = (
            _partition_source(root, partition["source"], history or {}) if "source" in partition
            else [(member, ()) for member in partition["members"]]
        )
    except (OSError, RuntimeError, ValueError) as error:
        return [f"{location}: cannot read partition universe: {error}"]
    expected = dict(expected_rows)
    if (not expected and ("source" in partition or route_targets is None)) or len(expected) != len(expected_rows):
        return [f"{location}: partition universe is empty or contains duplicate keys"]

    anchor_line = f'<a id="{anchor}"></a>'
    positions = [i for i, (_, line) in enumerate(lines) if line.strip() == anchor_line]
    if len(positions) != 1:
        return [f"{location}: partition requires exactly one explicit anchor before its table"]
    table = [(number, line.strip()) for number, line in lines[positions[0] + 1:] if line.strip()]
    if len(table) < 2 or not table[0][1].startswith("|") or not TABLE_DIVIDER.fullmatch(table[1][1]):
        return [f"{location}: partition anchor must be followed by a Markdown table"]

    errors = []
    seen = Counter()
    columns = len(_table_fields(table[0][1]))
    if table[1][0] != table[0][0] + 1 or len(_table_fields(table[1][1])) != columns:
        return [f"{location}: partition Markdown table header and divider must align"]
    route_column = partition.get("route_column")
    if route_targets is not None and (type(route_column) is not int or not 2 <= route_column <= columns):
        return [f"{location}: route_column must select a non-key table column"]
    previous = table[1][0]
    for number, line in table[2:]:
        if number != previous + 1 or not line.startswith("|"):
            break
        previous = number
        fields = _table_fields(line)
        key = re.fullmatch(r"`([^`]+)`", fields[0].strip("*"))
        if not key or len(fields) != columns:
            errors.append(f"{owner}:{number}: {anchor} row requires a code key and {columns} cells")
            continue
        key = key[1]
        seen[key] += 1
        if route_targets is not None:
            routes = {
                normpath(f"{PurePosixPath(owner).parent}/{unquote(url.path)}") if url.path else owner
                for _, href in document_targets([(number, fields[route_column - 1])])
                if not (url := urlsplit(href)).scheme and not url.netloc
            }
            if any(not cell for cell in fields) or not routes & route_targets:
                errors.append(f"{owner}:{number}: {anchor} requires original content and a current owner link for {key}")
        if key in expected:
            for column, wanted in enumerate(expected[key], 1):
                found = tuple(re.findall(r"`([^`]+)`", fields[column])) if column < columns else ()
                if found != wanted:
                    errors.append(f"{owner}:{number}: {anchor} `{key}` column {column + 1} expected {wanted}, got {found}")
    for key in sorted(expected.keys() - seen.keys()):
        errors.append(f"{location}: missing partition member `{key}`")
    for key in sorted(seen.keys() - expected.keys()):
        errors.append(f"{location}: unexpected partition member `{key}`")
    for key, count in sorted(seen.items()):
        if count > 1:
            errors.append(f"{location}: duplicate partition member `{key}`")
    return errors


def _check_anti_stub(root, path):
    content = (root / path).read_text(encoding="utf-8")
    non_empty = [ln.strip() for ln in content.splitlines() if ln.strip() and not ln.strip().startswith("<!--")]
    headings = [ln for ln in non_empty if HEADING.match(ln)]
    if len(non_empty) < 6 or len(headings) < 2:
        return f"{path}: fails anti-stub gate ({len(non_empty)} non-empty lines, {len(headings)} headings; expected >=6 lines and >=2 headings)"
    return None


def _check_sync_freshness(root, generator):
    sync_script = root / generator
    if not sync_script.is_file():
        return [f"missing Plane 4 projection generator: {generator}"]
    res = subprocess.run([sys.executable, "-B", str(sync_script), "--check"], cwd=root, capture_output=True, text=True)
    if res.returncode != 0:
        msg = res.stderr.strip() or res.stdout.strip() or "sync_docs.py --check failed"
        return [f"Plane 4 projection drift detected: {msg}"]
    return []


def _extract_table_info(lines):
    """Extract (headers_tuple, first_three_row_keys, normalized_entity_set) for tables with >= 2 rows."""
    tables = []
    line_list = [ln for _, ln in lines]
    i = 0
    while i + 2 < len(line_list):
        hdr = line_list[i].strip()
        sep = line_list[i + 1].strip()
        if hdr.startswith("|") and TABLE_DIVIDER.fullmatch(sep):
            headers = tuple(" ".join(c.lower().split()) for c in _table_fields(hdr))
            ordered_keys = []
            entity_set = set()
            j = i + 2
            while j < len(line_list) and line_list[j].strip().startswith("|"):
                raw_cell = _table_fields(line_list[j])[0]
                clean = re.sub(r"\[([^\]]+)\]\([^\)]+\)", r"\1", raw_cell)
                clean = re.sub(r"[`*_#\[\]]+", "", clean).strip().lower()
                if clean:
                    ordered_keys.append(clean)
                    tok = re.split(r"\s+[\(—·-]\s*|\s*[:|]\s*", clean)[0].strip()
                    if tok and not tok.isdecimal() and not tok.startswith(("total", "subtotal", "workspace total")):
                        entity_set.add(tok)
                j += 1
            if len(headers) >= 2 and len(ordered_keys) >= 2:
                tables.append((headers, tuple(ordered_keys[:3]), len(ordered_keys), entity_set))
            i = j
        else:
            i += 1
    return tables


_KEYED_ITEM_RE = re.compile(r"^\s*(?:[-*]|\d+\.)\s+(?:\*\*([^*\n:]+?)\*\*|`([^`\n]+?)`)")


def _extract_keyed_lists(lines):
    """Extract sets of normalized bold/code leading item keys from contiguous >= 4-item lists."""
    blocks = []
    current = set()
    for _, ln in lines:
        m = _KEYED_ITEM_RE.match(ln)
        if m:
            raw = (m.group(1) or m.group(2)).strip().lower().rstrip(":")
            tok = re.split(r"[\s(:—·-]+", raw)[0]
            if tok and len(tok) > 1:
                current.add(tok)
        elif ln.startswith("  ") and ln.strip():
            continue
        else:
            if len(current) >= 4:
                blocks.append(current)
            current = set()
    if len(current) >= 4:
        blocks.append(current)
    return blocks


def _find_entity_overlaps(doc_sets, *, min_shared, label):
    """Detect pairwise entity overlaps across distinct documents without duplicating loop logic."""
    doc_sets = [(d, s) for d, s in doc_sets if d != "README.zh-CN.md" and not d.startswith("docs/i18n/")]
    errors = []
    seen = []
    for doc, entity_set in doc_sets:
        if len(entity_set) < min_shared:
            continue
        for prev_doc, prev_entities in seen:
            if prev_doc == doc:
                continue
            shared = entity_set & prev_entities
            if len(shared) >= min_shared:
                errors.append(
                    f"{doc}: overlaps {len(shared)} {label} {sorted(shared)[:6]} with {prev_doc}; assign single spine owner"
                )
        seen.append((doc, entity_set))
    return errors


def _check_ownership_and_automation_mece(root, layout, files, graph):
    errors = []
    ownership = layout["ownership"]
    planes = layout["planes"]
    enforce_mece = bool(layout["architecture"].get("enforce_mece", False))

    # Mutual exclusivity of [ownership]: zero two keys point to the same document
    seen_targets = {}
    for key, target in sorted(ownership.items()):
        if target in seen_targets:
            errors.append(
                f"{LAYOUT}: [ownership].{key} duplicates target already owned by [ownership].{seen_targets[target]}: {target}"
            )
        else:
            seen_targets[target] = key

    if enforce_mece:
        expected_owned = set(planes["plane2"])
        for key in ("plane3_tutorials", "plane3_guides", "plane3_reference", "plane3_concepts", "plane3_architecture", "plane3_governance", "plane3_adrs"):
            expected_owned.update(planes[key])
        owners = set(ownership.values())
        for doc in sorted(expected_owned - owners):
            errors.append(f"{doc}: active Plane 2/3 page has no single owner key in {LAYOUT} [ownership]")
        for doc in sorted(owners - expected_owned):
            errors.append(f"{doc}: [ownership] applies only to active Plane 2/3 pages")

        # Skill completeness in AGENTS.md
        agent_index = ownership.get("agent_index", "AGENTS.md")
        if agent_index in files:
            for path in sorted(files - graph[agent_index]):
                if not path.startswith("docs/i18n/") and PurePosixPath(path).match(".agents/skills/*/SKILL.md"):
                    errors.append(f"{agent_index}: missing skill entrypoint `{PurePosixPath(path).parent.name}`")

        # justfile recipe completeness in verification_tooling (scripts/README.md)
        if (root / "justfile").is_file() and "verification_tooling" in ownership:
            vt_path = ownership["verification_tooling"]
            vt_txt = (root / vt_path).read_text(encoding="utf-8")
            for recipe in re.findall(r"^([a-z0-9-]+):", (root / "justfile").read_text(encoding="utf-8"), flags=re.M):
                if f"`just {recipe}`" not in vt_txt:
                    errors.append(f"{vt_path}: undocumented justfile recipe `{recipe}`")

    return errors


def _check_spines_and_duplicates(root, layout, declared_exact, files, graph, read_fn):
    errors = []
    arch = layout["architecture"]
    spines = layout.get("spines", {})
    planes = layout["planes"]
    active_writable = (
        declared_exact
        - set(planes.get("plane1", []))
        - set(planes.get("plane3_adr_history", []))
        - set(planes.get("community_templates", []))
        - {"CHANGELOG.md"}
    )
    scan_targets = sorted(active_writable & files)

    spine_owners = {}
    for spine_id, spec in sorted(spines.items()):
        owner = spec.get("owner")
        if not owner or owner not in files or owner not in declared_exact:
            errors.append(f"{LAYOUT}: [spines.{spine_id}].owner must reference an active registered file: {owner}")
            continue
        if owner in spine_owners:
            errors.append(
                f"{LAYOUT}: [spines.{spine_id}].owner overlaps with [spines.{spine_owners[owner]}]: {owner}"
            )
        else:
            spine_owners[owner] = spine_id

        partitions = spec.get("partitions", [])
        anchors = [partition["anchor"] for partition in partitions]
        if len(anchors) != len(set(anchors)):
            errors.append(f"{LAYOUT}: [spines.{spine_id}] declares a partition anchor more than once")
        for partition in partitions:
            routes = declared_exact if "route_column" in partition else None
            errors.extend(_check_partition(
                root, owner, partition, read_fn(owner), history=layout.get("history"), route_targets=routes,
            ))

        for consumer in spec.get("consumers", []):
            if consumer not in files:
                errors.append(f"{LAYOUT}: [spines.{spine_id}] consumer missing on disk: {consumer}")
            elif owner not in graph[consumer]:
                errors.append(f"{consumer}: declared consumer of [spines.{spine_id}] must link directly to owner {owner}")

        patterns = [re.compile(pat) for pat in spec.get("forbid_outside_owner_regex", [])]
        if patterns:
            for doc in scan_targets:
                if doc == owner:
                    continue
                prose = "\n".join(ln for _, ln in read_fn(doc))
                for pat in patterns:
                    if pat.search(prose):
                        errors.append(
                            f"{doc}: duplicates [spines.{spine_id}] content owned exclusively by {owner} (matched `{pat.pattern}`)"
                        )

    seen_tables = {}
    table_sets = []
    list_sets = []
    forbid_closed = bool(arch.get("forbid_closed_history_in_active_docs", False))
    for doc in scan_targets:
        lines = read_fn(doc)
        if forbid_closed:
            prose = "\n".join(ln for _, ln in lines)
            if re.search(r"^#{1,6}\s+.*Closed Historical", prose, flags=re.I | re.M):
                errors.append(f"{doc}: contains closed-history section (belongs strictly in CHANGELOG.md / Git provenance)")
            if re.search(r"Draft\s*⊑\s*Guarded|Guarded\s*⊑\s*Dst", prose):
                errors.append(f"{doc}: references stale v0.1 Draft/Guarded evidence tier (use Trust ⊑ Dst ⊑ Proven)")
        for headers, row_sig, row_count, entity_set in _extract_table_info(lines):
            if row_count >= 4:
                sig = (headers, row_sig)
                if sig in seen_tables:
                    other = seen_tables[sig]
                    errors.append(
                        f"{doc}: duplicate multi-row summary table signature {sig[0]} matching {other}; unify or hyperlink instead"
                    )
                else:
                    seen_tables[sig] = doc
            table_sets.append((doc, entity_set))
        for key_set in _extract_keyed_lists(lines):
            list_sets.append((doc, key_set))

    errors.extend(_find_entity_overlaps(table_sets, min_shared=3, label="table entities"))
    errors.extend(_find_entity_overlaps(list_sets, min_shared=4, label="list-item keys"))
    return errors


def check_layout(root, layout, documents, files, graph, *, check_sync=False, read_fn=None):
    arch = layout["architecture"]
    ownership = layout["ownership"]
    planes = layout["planes"]
    errors = []

    portal = arch["portal"]
    root_entry = arch["root_entrypoint"]
    archive_portal = arch["archive_portal"]

    # 1. Verify [ownership] entries exist on disk
    for key, target in sorted(ownership.items()):
        if target not in files:
            errors.append(f"{LAYOUT}: [ownership].{key} missing file on disk: {target}")

    # 2. Gather declared sets across Planes 1-4 and historical/template prefixes
    plane_keys = [
        "plane1", "plane2", "community_templates",
        "plane3_tutorials", "plane3_guides", "plane3_reference",
        "plane3_concepts", "plane3_architecture", "plane3_governance", "plane3_adrs",
        "plane3_adr_history", "plane4_generated",
    ]
    declared_exact = set()
    for key in plane_keys:
        entries = list(planes.get(key, []))
        if len(entries) != len(set(entries)):
            errors.append(f"{LAYOUT}: duplicate entry in [planes].{key}")
        for entry in entries:
            if entry in declared_exact:
                errors.append(f"{LAYOUT}: file registered in multiple planes: {entry}")
            declared_exact.add(entry)

    archive_prefixes = tuple(planes["plane5_archive_prefixes"])
    i18n_prefixes = tuple(planes.get("i18n_mirror_prefixes", []))
    i18n_roots = set(planes.get("i18n_root_mirrors", []))
    for name in sorted(declared_exact):
        if name.startswith(archive_prefixes):
            errors.append(f"{LAYOUT}: file registered in both an active plane and Plane 5: {name}")

    # Every declared exact file must exist
    for name in sorted(declared_exact - documents):
        errors.append(f"{LAYOUT}: declared document missing on disk: {name}")

    # Every repository .md + llms.txt must belong to declared_exact, an i18n mirror, or Plane 5 archive
    for name in sorted(documents):
        if name in declared_exact:
            continue
        if name.startswith(archive_prefixes):
            continue
        if name in i18n_roots or (i18n_prefixes and name.startswith(i18n_prefixes)):
            continue
        errors.append(f"{name}: unregistered document (must be registered in {LAYOUT})")

    # 3. Active reachability from README.md & docs/README.md WITHOUT crossing archive_prefixes
    active_allowed = declared_exact - set(planes["community_templates"])
    if portal not in graph[root_entry]:
        errors.append(f"{root_entry}: must link directly to documentation portal {portal}")
    if archive_portal not in graph[portal] and archive_portal not in graph[root_entry]:
        errors.append(f"{portal}: must reference archive portal {archive_portal}")

    reached_active = reachable_from(graph, [root_entry, portal], active_allowed)
    for name in sorted(active_allowed - reached_active):
        errors.append(f"{name}: active page is unreachable from {root_entry} / {portal} without crossing Plane 5 archive")

    # 4. Plane 5 Archive reachability & Zero-Landfill enforcement + Plane 4 generated purity
    archive_docs = {d for d in documents if d.startswith("docs/archive/")}
    reached_archive = reachable_from(graph, [archive_portal], archive_docs)
    for name in sorted(archive_docs - reached_archive):
        errors.append(f"{name}: archived document is unreachable from {archive_portal}")
    if arch.get("forbid_archive_landfill"):
        extra_archive = {f for f in files if f.startswith("docs/archive/") and f != archive_portal}
        for name in sorted(extra_archive):
            errors.append(f"{name}: archive landfill forbidden on HEAD (only {archive_portal} allowed; store v0.1 artifacts in immutable Git history)")
    if arch.get("strict_plane4_purity"):
        allowed_gen = set(planes.get("plane4_generated", []))
        projection_portal = arch.get("projection_portal")
        if projection_portal is not None:
            if projection_portal not in planes["plane3_governance"]:
                errors.append(f"{LAYOUT}: projection portal belongs in [planes].plane3_governance: {projection_portal}")
            allowed_gen.add(projection_portal)
        for name in sorted(f for f in files if f.startswith("docs/generated/") and f not in allowed_gen):
            errors.append(f"{name}: stale un-synced asset inside Plane 4 docs/generated/ (must be synthesized by sync_docs.py)")

    # 5. Anti-stub gate
    anti_stub_targets = set(planes["anti_stub_exact"]) | {
        d for d in declared_exact if d.startswith(tuple(planes["anti_stub_prefixes"]))
    }
    for name in sorted(anti_stub_targets & files):
        if err := _check_anti_stub(root, name):
            errors.append(err)

    # 6. CLI parity, MECE ownership/automation, Plane 4 sync & [spines] uniqueness/entity-overlap gate
    errors.extend(_check_ownership_and_automation_mece(root, layout, files, graph))
    if check_sync:
        errors.extend(_check_sync_freshness(root, arch["sync_script"]))
        if (batches := layout.get("history", {}).get("retirement_batches")) and archive_portal in documents:
            errors.extend(_check_retirement_indexes(
                root, batches, archive_portal, read_fn(archive_portal), files, graph[archive_portal] & active_allowed,
            ))
    if read_fn is not None:
        errors.extend(_check_spines_and_duplicates(root, layout, declared_exact, files, graph, read_fn))

    return errors


def inspect(root, *, require_layout=False):
    files = repository_paths(root)
    directories = {parent.as_posix() for name in files for parent in PurePosixPath(name).parents}
    documents = {name for name in files if name.lower().endswith(".md") or name == "llms.txt"}
    graph = defaultdict(set)
    errors = []

    @cache
    def read(name):
        return list(markdown_lines((root / name).read_text(encoding="utf-8")))

    @cache
    def headings(name):
        return anchors(read(name))

    for name in sorted(documents):
        for number, href in document_targets(read(name)):
            url = urlsplit(href)
            if url.scheme or url.netloc:
                continue
            path = unquote(url.path)
            target = normpath(f"{PurePosixPath(name).parent}/{path}") if path else name
            index = f"{target}/README.md" if target != "." else "README.md"
            if target in directories and index in files:
                target = index
            if path.startswith("/") or (target not in files and target not in directories):
                errors.append(f"{name}:{number}: missing repository target {href}")
                continue
            graph[name].add(target)
            fragment = unquote(url.fragment)
            if fragment and target in documents and fragment not in headings(target):
                errors.append(f"{name}:{number}: missing Markdown anchor {href}")

    if INDEX not in documents:
        errors.append(f"missing documentation index: {INDEX}")
    if LAYOUT in files:
        try:
            layout = tomllib.loads((root / LAYOUT).read_text(encoding="utf-8"))
            errors.extend(check_layout(root, layout, documents, files, graph, check_sync=require_layout, read_fn=read))
        except (tomllib.TOMLDecodeError, KeyError, TypeError) as error:
            errors.append(f"{LAYOUT}: invalid document layout: {error}")
    elif require_layout:
        errors.append(f"missing documentation structure contract: {LAYOUT}")
    else:
        reachable = reachable_from(graph, [INDEX], documents)
        for name in sorted(documents - reachable):
            if name.startswith(("docs/", "spec/")):
                errors.append(f"{name}: unreachable from {INDEX}")
    return errors, len(documents)


def main():
    errors, count = inspect(ROOT, require_layout=True)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"PASS: verified links, ownership, registered partitions, and projection freshness across {count} documents.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
