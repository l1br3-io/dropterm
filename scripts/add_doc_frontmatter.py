"""Add Docusaurus frontmatter to the top-level docs pages.

DD5 of tasks/docs-docusaurus.md: each of the 30 top-level docs/docs
pages gains `title` (its first H1), `sidebar_label` (its label in
docs_nav.json), and `hide_title: true`, so the page's own heading
renders once and <title>, sidebar, and prev/next have a name. Every
declared key (redirect_from) is kept, and no byte below the
frontmatter fence moves.
Standard library only.
"""

import json
import re
import sys
from pathlib import Path


class FrontmatterError(Exception):
    """A page the helper cannot transform safely."""


FENCE = re.compile(r"^---\s*$")
HEADING = re.compile(r"^#\s+(.+?)\s*$")
LIST_ITEM = re.compile(r"^\s*-\s+(.+?)\s*$")


def yaml_value(text):
    """One frontmatter value, quoted only when YAML requires it."""
    if re.search(r"[:#{}\[\],&*?|>!%@`\"'\n]", text) or text != text.strip():
        escaped = text.replace("\\", "\\\\").replace('"', '\\"')
        return f'"{escaped}"'
    return text


def split_frontmatter(text):
    """(frontmatter lines, body) — body starts at the closing fence."""
    lines = text.splitlines(keepends=True)
    if not lines or not FENCE.match(lines[0]):
        return [], text
    for i in range(1, len(lines)):
        if FENCE.match(lines[i]):
            return lines[1:i], "".join(lines[i + 1 :])
    return [], text


def first_h1(body):
    """The page's first top-level heading text, or None."""
    for line in body.splitlines():
        match = HEADING.match(line)
        if match:
            return match.group(1)
    return None


def transform(text, label):
    """The page with its three keys added, or None if it already has them.

    `label` is the page's sidebar_label from docs_nav.json; the title
    comes from the page's own first H1. Raises FrontmatterError when
    the page has no H1 to name it.
    """
    front, body = split_frontmatter(text)
    title = first_h1(body)
    if title is None:
        raise FrontmatterError("the page has no first H1 to name it with")
    have = {line.split(":", 1)[0].strip() for line in front if ":" in line}
    if {"title", "sidebar_label", "hide_title"} <= have:
        return None
    declared = "".join(front)
    rendered = (
        "---\n"
        f"title: {yaml_value(title)}\n"
        f"sidebar_label: {yaml_value(label)}\n"
        "hide_title: true\n"
        f"{declared}"
        "---\n"
    )
    return rendered + body


def main(argv):
    docs_dir = Path(argv[0]) if argv else Path("docs/docs")
    nav_path = Path(argv[1]) if len(argv) > 1 else Path("docs/_data/docs_nav.json")
    nav = json.loads(nav_path.read_text(encoding="utf-8"))
    labels = {
        page["path"]: page["label"]
        for group in nav["groups"]
        for page in group["pages"]
    }
    problems = []
    for page in sorted(docs_dir.glob("*.md")):
        if page.name == "index.md":
            continue
        label = labels.get(page.name)
        if label is None:
            problems.append(f"{page.name}: no docs_nav.json label")
            continue
        text = page.read_text(encoding="utf-8")
        try:
            result = transform(text, label)
        except FrontmatterError as error:
            problems.append(f"{page.name}: {error}")
            continue
        if result is not None:
            page.write_text(result, encoding="utf-8")
    for line in problems:
        print(line, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
