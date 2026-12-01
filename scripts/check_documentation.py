#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check local inline/reference Markdown links and navigation using repository paths."""

from collections import defaultdict
from functools import cache
from html import unescape
from pathlib import Path, PurePosixPath
from posixpath import normpath
import re
import subprocess
import sys
import unicodedata
from urllib.parse import unquote, urlsplit


ROOT = Path(__file__).resolve().parent.parent
INDEX = "docs/README.md"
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
        # Ignore link-looking code while retaining the content of real link labels.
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


def inspect(root):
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

    reachable = set()
    pending = [INDEX] if INDEX in documents else []
    while pending:
        name = pending.pop()
        if name in reachable:
            continue
        reachable.add(name)
        pending.extend(graph[name] - reachable)
    if not reachable:
        errors.append(f"missing documentation index: {INDEX}")
    for name in sorted(documents - reachable):
        if name.startswith(("docs/", "spec/")):
            errors.append(f"{name}: unreachable from {INDEX}")
    return errors, len(documents)


def main():
    errors, count = inspect(ROOT)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"PASS: checked repository-local links and navigation in {count} documents.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
