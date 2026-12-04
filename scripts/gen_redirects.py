"""Generate docs/redirects.json from `redirect_from` frontmatter.

DD2 of tasks/docs-docusaurus.md: every `/<name>/`, `/research/<name>/`,
`/research/`, and `/research/<name>.html` stub declared in frontmatter
today becomes one @docusaurus/plugin-client-redirects entry, plus the
DD-8 amendment entry that sends the research index's current content
URL (`/docs/research/README/`) to its new category-index route
(`/docs/research/`). The frontmatter lines stay in place — inert under
Docusaurus until docs-site-structure removes them.
Standard library only.
"""

import json
import re
import sys
from pathlib import Path

# The research index's route moves at the cutover (SPEC-docs-docusaurus
# DD-8): its content lands at the category index, its old URL becomes a
# stub to it.
RESEARCH_README_REL = "research/README.md"
RESEARCH_INDEX_ROUTE = "/docs/research/"
RESEARCH_README_ROUTE = "/docs/research/README/"

ITEM = re.compile(r"^\s*-\s+(\S+)\s*$")


class RedirectError(Exception):
    """A redirect list the plugin would refuse."""


def parse_redirect_from(text):
    """Every path a file's `redirect_from:` frontmatter declares."""
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return []
    end = None
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            end = i
            break
    if end is None:
        return []
    declared = []
    collecting = False
    for line in lines[1:end]:
        if line.rstrip() == "redirect_from:":
            collecting = True
            continue
        if collecting:
            item = ITEM.match(line)
            if item is None:
                break
            declared.append(item.group(1))
    return declared


def route_for(rel):
    """A page's own route: docs/<name>.md serves /docs/<name>/."""
    rel = rel.as_posix() if isinstance(rel, Path) else rel
    stem = re.sub(r"\.(md|html)$", "", rel)
    return "/docs/" + stem + "/"


def build(docs_dir):
    """The redirect entries for one docs content tree, sorted, validated."""
    entries = []
    content_routes = set()
    for page in sorted(docs_dir.rglob("*")):
        if page.suffix not in (".md", ".html"):
            continue
        rel = page.relative_to(docs_dir).as_posix()
        text = page.read_text(encoding="utf-8")
        declared = parse_redirect_from(text)
        if rel == RESEARCH_README_REL:
            content_routes.add(RESEARCH_INDEX_ROUTE)
            if declared:
                entries.append({"from": declared, "to": RESEARCH_INDEX_ROUTE})
            entries.append(
                {"from": [RESEARCH_README_ROUTE], "to": RESEARCH_INDEX_ROUTE}
            )
            continue
        content_routes.add(route_for(rel))
        if declared:
            entries.append({"from": declared, "to": route_for(rel)})
    _validate(entries, content_routes)
    return sorted(entries, key=lambda e: (e["to"], e["from"]))


def _validate(entries, content_routes):
    owners = {}
    problems = []
    for entry in entries:
        for path in entry["from"]:
            if path in content_routes:
                problems.append(f"{path} is a live content route, not a stub")
            owners.setdefault(path, []).append(entry["to"])
    for path, tos in sorted(owners.items()):
        if len(tos) > 1:
            problems.append(f"{path} is declared twice, aiming at {tos}")
    if problems:
        raise RedirectError("\n".join(problems))


def main(argv):
    docs_dir = Path(argv[0]) if argv else Path("docs/docs")
    out = Path(argv[1]) if len(argv) > 1 else Path("docs/redirects.json")
    if docs_dir == out or docs_dir in out.parents or not docs_dir.is_dir():
        print(
            f"gen_redirects: {docs_dir} is not a docs content directory",
            file=sys.stderr,
        )
        return 2
    try:
        entries = build(docs_dir)
    except RedirectError as error:
        print(str(error), file=sys.stderr)
        return 1
    out.write_text(json.dumps(entries, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
