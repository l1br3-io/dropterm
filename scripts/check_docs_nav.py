#!/usr/bin/env python3
"""The docs navigation gate: docs/_data/docs_nav.json against its
rules (SPEC-docs-nav.md, "What the gate checks"; rule 6 from
SPEC-docs-contributor-pages.md DC-2):

1. The file exists, parses, and matches the schema — the keys and
   types, and nothing else (keys beginning with "_" are comments).
2. Every markdown file directly under docs/docs/ appears in exactly
   one group, exactly once — except the three contributor pages, which
   are repository files and leave the site (DC-2).
3. Every entry's path names a file that exists (relative to docs/docs/).
4. Every label is non-empty, and no label repeats.
5. Every card's path is a page in the navigation, and its anchor,
   when present, is a heading in that page under the slug rule
   `docs-check` applies to markdown links.
6. Every off-site page carries its GitHub redirect entry, both old
   paths, in docs/redirects.json (DC-3): no old URL is left without
   its redirect.

On failure prints `broken docs navigation:` and one line per problem,
then exits 1; silent when clean. Standard library only.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "docs" / "_data" / "docs_nav.json"
DOCS_DIR = ROOT / "docs" / "docs"
REDIRECTS = ROOT / "docs" / "redirects.json"

# The three contributor pages (DC-1/DC-2): repository files beside
# their markdown, not site pages. Rule 2 skips them; rule 6 holds each
# to the redirect entry DC-3 writes for it.
OFF_SITE_PAGES = {
    "development.md": "https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md",
    "testing.md": "https://github.com/l1br3-io/dropterm/blob/main/docs/docs/testing.md",
    "architecture.md": "https://github.com/l1br3-io/dropterm/blob/main/docs/docs/architecture.md",
}

GROUP_KEYS = ("title", "pages")
PAGE_KEYS = ("path", "label")
CARD_KEYS = ("path", "icon", "blurb", "anchor")


def pages_on_disk(docs_dir: Path) -> list[str]:
    """Top-level markdown pages, relative to docs_dir, sorted.

    .mdx counts as markdown: the docs home is one (DD-10 of
    tasks/docs-docusaurus.md). The off-site pages are repository
    files, not navigation pages (DC-2).
    """
    return sorted(
        p.name
        for p in docs_dir.iterdir()
        if p.suffix in (".md", ".mdx") and p.name not in OFF_SITE_PAGES
    )


def anchors(text: str) -> set[str]:
    """Heading ids of a markdown file, the slug rule `docs-check` uses."""
    heads = re.findall(r"^#+\s+(.*)$", text, re.M)
    return {
        re.sub(r"\s+", "-", re.sub(r"[^\w\s-]", "", h.strip().lower())) for h in heads
    }


def _unknown_keys(where: str, obj: dict, allowed: tuple[str, ...]) -> list[str]:
    return [
        f'{where}: unknown key "{key}"'
        for key in obj
        if not key.startswith("_") and key not in allowed
    ]


def _string(where: str, obj: dict, key: str) -> tuple[str | None, str | None]:
    """(value, problem) for a required non-empty-string key."""
    value = obj.get(key)
    if isinstance(value, str) and value:
        return value, None
    return None, f'{where}: "{key}" must be a non-empty string'


def _off_site_redirects(redirects_file: Path, docs_dir: Path) -> list[str]:
    """Rule 6 (DC-3): every off-site page on disk carries its GitHub
    redirect entry — both old paths, the repository URL — in
    docs/redirects.json. The subject is the off-site pages: a docs
    tree with none needs no redirects file."""
    present = [name for name in OFF_SITE_PAGES if (docs_dir / name).is_file()]
    if not present:
        return []
    if not redirects_file.is_file():
        return [f"{redirects_file}: no such file"]
    try:
        data = json.loads(redirects_file.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as err:
        return [f"{redirects_file}: invalid JSON: {err}"]
    if not isinstance(data, list):
        return [f"{redirects_file}: top level must be an array"]

    def from_paths(entry) -> set[str]:
        paths = entry.get("from")
        if not isinstance(paths, list):
            return set()
        return {
            "/" + str(path).strip("/") + "/" for path in paths if str(path).strip("/")
        }

    problems = []
    for name in present:
        stem = name[: -len(".md")]
        wanted = {f"/docs/{stem}/", f"/{stem}/"}
        github = OFF_SITE_PAGES[name]
        entry = next((e for e in data if from_paths(e) == wanted), None)
        if entry is None:
            problems.append(
                f"{redirects_file}: off-site page {name} lacks its "
                f"redirect entry ({' and '.join(sorted(wanted))} -> {github})"
            )
        elif entry.get("to") != github:
            problems.append(
                f"{redirects_file}: off-site page {name} redirects to "
                f"{entry.get('to')}, not {github}"
            )
    return problems


def check(data_file: Path, docs_dir: Path, redirects_file: Path) -> list[str]:
    """Every problem with the navigation file, one line each."""
    if not data_file.is_file():
        return [f"{data_file}: no such file"]
    try:
        data = json.loads(data_file.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as err:
        return [f"{data_file}: invalid JSON: {err}"]
    if not isinstance(data, dict):
        return [f"{data_file}: top level must be an object"]

    problems: list[str] = []
    problems += _unknown_keys(str(data_file), data, ("groups", "home_cards"))

    nav_paths: list[str] = []
    labels: list[str] = []
    groups = data.get("groups")
    if not isinstance(groups, list):
        problems.append(f'{data_file}: "groups" must be an array')
        groups = []
    for gi, group in enumerate(groups):
        where = f"{data_file}: groups[{gi}]"
        if not isinstance(group, dict):
            problems.append(f"{where} must be an object")
            continue
        problems += _unknown_keys(where, group, GROUP_KEYS)
        _, problem = _string(where, group, "title")
        if problem:
            problems.append(problem)
        pages = group.get("pages")
        if not isinstance(pages, list):
            problems.append(f'{where}: "pages" must be an array')
            continue
        for pi, page in enumerate(pages):
            pwhere = f"{where}.pages[{pi}]"
            if not isinstance(page, dict):
                problems.append(f"{pwhere} must be an object")
                continue
            problems += _unknown_keys(pwhere, page, PAGE_KEYS)
            path, problem = _string(pwhere, page, "path")
            if problem:
                problems.append(problem)
            label, problem = _string(pwhere, page, "label")
            if problem:
                problems.append(problem)
            if path is not None:
                if (docs_dir / path).is_file():
                    nav_paths.append(path)
                else:
                    problems.append(f"{data_file}: missing file: {path}")
            if label is not None:
                labels.append(label)

    seen: dict[str, int] = {}
    for path in nav_paths:
        seen[path] = seen.get(path, 0) + 1
    problems += [
        f"{data_file}: duplicate page: {path}"
        for path, count in seen.items()
        if count > 1
    ]
    problems += [
        f"{data_file}: page not in navigation: {name}"
        for name in pages_on_disk(docs_dir)
        if name not in seen
    ]

    counts: dict[str, int] = {}
    for label in labels:
        counts[label] = counts.get(label, 0) + 1
    problems += [
        f'{data_file}: repeated label: "{label}"'
        for label, count in counts.items()
        if count > 1
    ]

    cards = data.get("home_cards")
    if not isinstance(cards, list):
        problems.append(f'{data_file}: "home_cards" must be an array')
        cards = []
    nav_set = set(nav_paths)
    for ci, card in enumerate(cards):
        where = f"{data_file}: home_cards[{ci}]"
        if not isinstance(card, dict):
            problems.append(f"{where} must be an object")
            continue
        problems += _unknown_keys(where, card, CARD_KEYS)
        path, problem = _string(where, card, "path")
        if problem:
            problems.append(problem)
        if path is None:
            continue
        if path not in nav_set:
            problems.append(f"{data_file}: card page not in navigation: {path}")
        elif "anchor" in card:
            anchor = card["anchor"]
            if isinstance(anchor, str) and anchor:
                page_text = (docs_dir / path).read_text(encoding="utf-8")
                if anchor not in anchors(page_text):
                    problems.append(
                        f'{data_file}: missing anchor: "{anchor}" in {path}'
                    )
            else:
                problems.append(f'{where}: "anchor" must be a non-empty string')
        for key in ("icon", "blurb"):
            _, problem = _string(where, card, key)
            if problem:
                problems.append(problem)
    problems += _off_site_redirects(redirects_file, docs_dir)
    return problems


def main() -> int:
    problems = check(DATA, DOCS_DIR, REDIRECTS)
    if problems:
        print("broken docs navigation:\n  " + "\n  ".join(problems), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
