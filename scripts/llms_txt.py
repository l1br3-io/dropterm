#!/usr/bin/env python3
"""The llms.txt generator (SPEC docs-site-structure, DS-3/DS-4):
docs/static/llms.txt is written, never hand-edited, from
docs/_data/docs_nav.json and each navigation page's frontmatter
description.

One line per navigation page in navigation order — the home included —
plus the two anchor entries and the kit's four GitHub links, kept as
data here. research/README.md is a record this initiative does not
edit: its line is the literal below, and the generator reads no file
under docs/docs/research/. The title and tagline mirror
docusaurus.config.js, whose JS a standard-library script does not
parse; when the tagline changes there, --check fails and this literal
moves with it in the same commit.

`--write` regenerates the file; `--check` fails on any byte difference
from the committed one, on a page without a description, on one over
the 200-character bar, or on an anchor entry whose heading its page
lacks. Silent on success, one line per problem on failure, exit 1.
Standard library only.
"""

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAV = ROOT / "docs" / "_data" / "docs_nav.json"
DOCS = ROOT / "docs" / "docs"
OUT = ROOT / "docs" / "static" / "llms.txt"

SITE = "https://l1br3-io.github.io/dropterm/docs"

# The record's map, in the page's own words: no frontmatter description
# exists to carry over.
RESEARCH_INDEX = "research/README.md"
RESEARCH_DESC = (
    "The records' map: every non-trivial feature's peer survey, graded"
    " recommendation, and rejected alternatives — the project's ADRs."
)

# The two entries that name an anchor into a page (DS-3): label,
# anchor, and the line's text, as data because no page frontmatter
# carries them.
ANCHOR_ENTRIES = [
    (
        "Your own completions",
        "configuration/#the-completions-data-file",
        "completions.toml, the file that teaches the suggestions a"
        " command's subcommands, flags, and argument values: where it"
        " lives, its shape, and how it merges with the built-in tiers",
    ),
    (
        "Authoring a plugin with the kit",
        "plugins/#authoring-a-plugin-with-the-kit",
        "the section pointing at the kit, the loop, and the offline verbs",
    ),
]

# The title and tagline mirror docusaurus.config.js (see docstring).
HEADER = """# DropTerm

> A powerful, native, cross-platform Yakuake/Guake-style Drop-down
> terminal, written in Rust on GPUI — autocomplete, Plugins, and more.

This file indexes DropTerm's documentation for agents and crawlers.
The site is the `docs/` directory built by Docusaurus under
`https://l1br3-io.github.io/dropterm/`.

## Docs
"""

TAIL = """

## The plugin kit (GitHub, not served by this site)

The authoring kit is in the repository; the Pages site does not carry
it.

- [plugin-kit/README.md](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/README.md): the single entry point — the kit's map and the whole authoring loop
- [plugin-kit/examples/](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/README.md): the gallery: one concept per dir, few-shot material
- [plugin-kit/examples/corpus.md](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/corpus.md): the whole gallery in one file, generated from the dirs
- [plugin-kit/skills/dropterm-plugin-authoring/SKILL.md](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/skills/dropterm-plugin-authoring/SKILL.md): the authoring loop as a skill an agent harness loads on its own

## About this file's links

Every link above is either an HTML page this site serves or a GitHub
URL. There are deliberately no `.md`-on-site links: the build serves
rendered pages, never the raw markdown, so a `.md` link would rot.
The kit is not served here at all: the site builds from `docs/`
alone. Its GitHub links name `main`, and they resolve when this file
itself is served, because both ship in the same merge.
"""

FRONTMATTER = re.compile(r"\A---\s*\n(.*?\n)---\s*\n", re.S)
DESCRIPTION = re.compile(r'^description: "((?:[^"\\]|\\.)*)"$', re.M)
HEADING = re.compile(r"^#+\s+(.*)$", re.M)


def route(page_path: str) -> str:
    """The page's URL path under /docs/: the home at the root, a
    category's README at its directory, everything else at its stem."""
    if page_path in ("index.md", "index.mdx"):
        return ""
    m = re.match(r"^(.+)/README\.mdx?$", page_path)
    if m:
        return m.group(1) + "/"
    return re.sub(r"\.(md|mdx)$", "", page_path) + "/"


def slug(heading: str) -> str:
    """A heading's anchor, the slug rule `docs-check` applies."""
    return re.sub(r"\s+", "-", re.sub(r"[^\w\s-]", "", heading.strip().lower()))


def unescape(value: str) -> str:
    return value.replace('\\"', '"').replace("\\\\", "\\")


def description_of(page_text: str, where: str) -> tuple[str | None, str | None]:
    """(value, problem): the page's double-quoted description, present
    and within the 200-character bar."""
    m = FRONTMATTER.match(page_text)
    if not m:
        return None, f"{where}: no frontmatter to read a description from"
    d = DESCRIPTION.search(m.group(1))
    if not d:
        return None, f"{where}: no description in frontmatter"
    value = unescape(d.group(1))
    if len(value) > 200:
        return None, f"{where}: description is {len(value)} characters, over 200"
    return value, None


def anchor_problem(anchor: str, docs_dir: Path) -> str | None:
    """The anchor entry must name a heading its page carries."""
    page, _, frag = anchor.partition("#")
    page = page.rstrip("/")
    for suffix in (".md", ".mdx"):
        path = docs_dir / (page + suffix)
        if path.is_file():
            heads = {slug(h) for h in HEADING.findall(path.read_text(encoding="utf-8"))}
            if frag in heads:
                return None
            return f"{anchor}: {page} carries no heading {frag!r}"
    return f"{anchor}: no page {page!r} under {docs_dir}"


def generate(nav_file: Path, docs_dir: Path) -> tuple[str, list[str]]:
    """The file's text, plus one problem line per broken page or
    anchor entry."""
    try:
        nav = json.loads(nav_file.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as err:
        return "", [f"{nav_file}: invalid JSON: {err}"]
    problems: list[str] = []
    lines: list[str] = []
    for group in nav.get("groups", []):
        for entry in group.get("pages", []):
            path, label = entry["path"], entry["label"]
            if path == RESEARCH_INDEX:
                desc = RESEARCH_DESC
            else:
                page = docs_dir / path
                if not page.is_file():
                    problems.append(f"{path}: no such page under {docs_dir}")
                    continue
                desc, problem = description_of(
                    page.read_text(encoding="utf-8"), entry["path"]
                )
                if problem:
                    problems.append(problem)
                    continue
            lines.append(f"- [{label}]({SITE}/{route(path)}): {desc}")
    for label, anchor, desc in ANCHOR_ENTRIES:
        problem = anchor_problem(anchor, docs_dir)
        if problem:
            problems.append(problem)
            continue
        lines.append(f"- [{label}]({SITE}/{anchor}): {desc}")
    return HEADER + "\n".join(lines) + TAIL, problems


def check_file(out: Path, nav_file: Path, docs_dir: Path) -> list[str]:
    """One line per problem: a broken page, or the committed file one
    byte off the regeneration."""
    text, problems = generate(nav_file, docs_dir)
    if problems:
        return problems
    if not out.is_file():
        return [f"{out}: no such file — regenerate with llms_txt.py --write"]
    if out.read_text(encoding="utf-8") != text:
        return [f"{out}: stale — regenerate with llms_txt.py --write"]
    return []


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = ap.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true", help="regenerate the file")
    mode.add_argument("--check", action="store_true", help="fail if the file is stale")
    args = ap.parse_args()
    if args.write:
        text, problems = generate(NAV, DOCS)
        if problems:
            print("\n".join(problems), file=sys.stderr)
            return 1
        OUT.write_text(text, encoding="utf-8")
        return 0
    problems = check_file(OUT, NAV, DOCS)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
