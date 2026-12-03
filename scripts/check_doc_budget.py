#!/usr/bin/env python3
"""The docs word-budget gate (SPEC docs-site-structure, DS-8): the
docs home against its 600-word bar.

The measurement rule, fixed once here: `wc -w` — `len(text.split())` —
over the body after the frontmatter, outside fenced code blocks; the
home counts the markdown in `index.mdx` plus the `blurb` of each of
its cards, with the JSX import line and component tags excluded (no
word a reader reads). `docs-rewrite` (DR-2) extends the gate to every
page and README; this module starts it on the home only.

On failure prints one line per page over its bar and exits 1; silent
when clean. Standard library only.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HOME = ROOT / "docs" / "docs" / "index.mdx"
NAV = ROOT / "docs" / "_data" / "docs_nav.json"
BUDGET = 600

FRONTMATTER = re.compile(r"\A---\s*\n.*?\n(?:---|\.\.\.)\s*\n", re.S)
FENCE = re.compile(r"^```", re.M)
IMPORT_LINE = re.compile(r"^import .*$", re.M)
JSX_TAG = re.compile(r"</?[A-Z][A-Za-z0-9.]*[^<>]*>")


def body_words(page_text: str) -> str:
    """The page's prose: no frontmatter, no fenced code block, no JSX
    import or component tag — what a reader reads."""
    text = FRONTMATTER.sub("", page_text)
    # A fence the file never closes is prose to a reader: only words
    # between a matched pair drop out, and the words from an unmatched
    # opener on count.
    lines = text.splitlines(keepends=True)
    kept, inside, open_at = [], False, None
    for i, line in enumerate(lines):
        if FENCE.match(line):
            inside = not inside
            if inside:
                open_at = i
            continue
        if not inside:
            kept.append(line)
    if inside:
        kept.extend(lines[open_at + 1 :])
    text = IMPORT_LINE.sub("", "".join(kept))
    return JSX_TAG.sub(" ", text)


def home_words(page_text: str, nav: dict) -> int:
    """The home's count: the body plus every card blurb's words."""
    count = len(body_words(page_text).split())
    for card in nav.get("home_cards", []):
        count += len(str(card.get("blurb", "")).split())
    return count


def measure(page: Path, nav_file: Path, budget: int) -> list[str]:
    """One line per page over its bar."""
    if not page.is_file():
        return [f"{page}: no such file"]
    try:
        nav = json.loads(nav_file.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as err:
        return [f"{nav_file}: invalid JSON: {err}"]
    count = home_words(page.read_text(encoding="utf-8"), nav)
    if count > budget:
        return [
            f"{page}: {count} words, over the {budget}-word bar by {count - budget}"
        ]
    return []


def main() -> int:
    problems = measure(HOME, NAV, BUDGET)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
