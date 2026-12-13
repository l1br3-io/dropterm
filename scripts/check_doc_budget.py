#!/usr/bin/env python3
"""The docs word-budget gate (SPEC docs-site-structure, DS-8; SPEC
docs-rewrite, DR-2): every on-site page and README against its class
bar.

The measurement rule, fixed once here: `wc -w` — `len(text.split())` —
over the body after the frontmatter, outside fenced code blocks; the
home counts the markdown in `index.mdx` plus the `blurb` of each of
its cards, with the JSX import line and component tags excluded (no
word a reader reads). A reference page's bar also excludes markdown
table rows: the enumerables live in tables, and the bar measures the
prose a reader reads.

A page's class is the table below; a page with no class fails (DR-2).
The temporary `PENDING_REWRITE` exemption set lived here from DR1 to
DR32: installed with the five page classes, spent page by page as the
chunk's tasks locked their pages, re-installed once for the post-merge
re-land (2026-12-04), and deleted whole when the last page landed —
the chunk's own words: any page missing from the class table always
fails immediately. `OVER_BAR_ALLOWED` is different and stays (owner
rulings 2026-12-04, chunks DR9–DR14): those pages are measured and
classed, floor above their bars with every fact kept, and the rulings
exempt them standing.

On failure prints one line per page over its bar and exits 1; silent
when clean. Standard library only.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs" / "docs"
HOME = DOCS / "index.mdx"
README = ROOT / "README.md"
NAV = ROOT / "docs" / "_data" / "docs_nav.json"

FRONTMATTER = re.compile(r"\A---\s*\n.*?\n(?:---|\.\.\.)\s*\n", re.S)
FENCE = re.compile(r"^```", re.M)
IMPORT_LINE = re.compile(r"^import .*$", re.M)
JSX_TAG = re.compile(r"</?[A-Z][A-Za-z0-9.]*[^<>]*>")

# The three contributor pages left the site for GitHub
# (contributor-pages DC-2): the site's bars are not their problem.
OFF_SITE_PAGES = frozenset({"development.md", "testing.md", "architecture.md"})

# The gallery's own bar (twenty-eight example cards plus the two shipped
# core cards, one caption + one example line each; the alt texts - two per
# card, the same words twice - are the bulk of it). Re-derived from the
# original formula when the page grew from twenty cards: 2400 ÷ 20 ≈
# 120 words a card, 28 cards + the intro and the category headings floor
# at ~3,212 with every fact kept (owner ruling 2026-12-13, the gallery
# categories chunk), bar 3300.
GALLERY_BAR = 3300
HOME_BAR = 600
GETTING_STARTED_BAR = 600
FEATURE_BAR = 1500
REFERENCE_BAR = 1500
README_BAR = 1000

# The feature class (DR-2): the feature pages and the plugins
# overview. DR-10 shrank the retired status-bar to its opening
# paragraph; status-segments left the tree in the owner's main merges
# (49b4f5d3 deleted the page, its nav entry, and its links); missing
# files are skipped, so an old class entry is gone with the page.
FEATURE_PAGES = frozenset(
    {
        "plugins.md",
        "animation.md",
        "autosuggestions.md",
        "bell.md",
        "command-palette.md",
        "dropterm-links.md",
        "faq.md",
        "howto.md",
        "images.md",
        "links.md",
        "memory-diagnostics.md",
        "panel-containers.md",
        "rich-input.md",
        "script-commands.md",
        "sessions.md",
        "settings.md",
        "shell-integration.md",
        "styling.md",
        "tab-titles.md",
        "tabs.md",
        "theming.md",
    }
)

# The reference class (DR-2): tables excluded from the count. The
# seven plugin API pages register now; their files land in DR4/DR5.
# bands.md joined by owner ruling 2026-12-04 (chunk DR10): API
# reference whose enumerables live in tables, the plugin pages' class.
REFERENCE_PAGES = frozenset(
    {
        "bands.md",
        "cli.md",
        "configuration.md",
        "dbus.md",
        "keybindings.md",
        "known-issues.md",
        "releases.md",
        "plugin-authoring.md",
        "plugin-dialogs.md",
        "plugin-manifest.md",
        "plugin-output.md",
        "plugin-panels.md",
        "plugin-runtime.md",
        "plugin-state.md",
    }
)

# name -> (bar, tables excluded from the count, card blurbs counted).
# Only the home counts blurbs; only reference pages drop tables.
PAGE_CLASSES = {
    "index.mdx": (HOME_BAR, False, True),
    "plugin-gallery.md": (GALLERY_BAR, False, False),
    "getting-started.md": (GETTING_STARTED_BAR, False, False),
    "README.md": (README_BAR, False, False),
    **{name: (FEATURE_BAR, False, False) for name in FEATURE_PAGES},
    **{name: (REFERENCE_BAR, True, False) for name in REFERENCE_PAGES},
}

# A page classified here may be a page its task has not created yet
# (getting-started, the plugin API pages): missing files are skipped.
# The home is the one page that must exist — DS-8's original pin.

# The class table and the bars are the whole of the enforcement:
# DR32 deleted the temporary PENDING_REWRITE exemption set whole
# (an unclassed page always fails; a page over its bar fails unless
# OVER_BAR_ALLOWED names it, below).

# The standing exemptions (owner rulings 2026-12-04, chunks DR9,
# DR10, DR11, and DR12): settings.md's unique UI mechanics - the setup
# wizard's paths, captures, and refusals, the profile form and draft
# rules, search, the popup layering - floor at ~2,012 words with every
# fact kept (Feature class); bands.md, reclassed Reference by ruling
# (its enumerables live in tables, the plugin pages' class), floors at
# ~1,828 prose words with every fact kept; autosuggestions.md's
# behavior rules - history seeding and prompt truth, the path and
# catalog rule sets, the curated-table walk, the git-generator
# contract, the menu's scoping - floor at ~2,880 words with every fact
# kept (Feature class); shell-integration.md's wire protocols,
# per-shell mechanisms, WSL rules, and rc-file contracts floor at
# ~2,067 words with every fact kept (Feature class); images.md's paste
# pipeline, images-panel UI, and kitty wire contract floor at ~1,848
# words with every fact kept (Feature class); faq.md's own answers -
# the uninstall file list, the vim mouse escape hatch, the dock and
# Alt-Tab absence, the tray and About card, the tab-strip scroll
# mechanics, the single-instance design - floor at ~1,697 words with
# every fact kept (Feature class), the same ruling pre-applied by the
# owner at DR13; howto.md's task-shaped bullets - the summon and tray
# paths, the context menu's More folder, the Keys section's bind,
# clear, and summon-key walks, the scripting and directory recipes -
# floor at ~1,534 words with every fact kept (Feature class), the
# keybind-clear chunk's "Clear one" bullet tipping the page over its
# bar at the owner's ruling of 2026-12-05; plugin-manifest.md's
# Tab menu rows section - the tab-menu key's example, key table, and
# fault table, on a page that stood 44 words under its bar - floors
# at ~1,659 words with every fact kept (Reference class), at the
# owner's ruling of 2026-12-05 (plugin-tab-menu PTM-1); links.md's
# sections for hovering, opening, the plugins' say, file paths and
# custom rules stood at 1,499 words, one under its bar, when the
# clickable-text modules gave the page more to carry, the keyboard
# picker's section first and the links-from-other-apps section
# after it; it floors at ~2,020 words with every fact kept
# (Feature class), at the owner's ruling of 2026-12-08 (link-picker
# task 5), which scheme-registration task 7's section rides;
# plugins.md stood at 1,498 words, two under its bar, when the jobs
# module added the Background jobs row to its capability table
# (criterion 10); the page is exempt with the row, at the owner's
# ruling of 2026-12-08 (plugin-jobs task 5); plugin-runtime.md stood
# at 1,121 words on main when the jobs module gave it its Background
# jobs section, 429 words in the spec's own placement, and the lane
# alone measured 1,499, one under its bar, until its rebase onto main
# set the page at 1,550; the page is exempt with the section, at the
# owner's ruling of 2026-12-08 (the rebase onto main, before the
# merge). All are measured and classed, and exempt from failing their
# bars. DR32 does not touch this set.
OVER_BAR_ALLOWED = frozenset(
    {
        "settings.md",
        "bands.md",
        "autosuggestions.md",
        "shell-integration.md",
        "images.md",
        "faq.md",
        "howto.md",
        "plugin-manifest.md",
        "links.md",
        "plugins.md",
        "plugin-runtime.md",
    }
)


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


def outside_tables(text: str) -> str:
    """The prose a reference page's bar measures: a markdown table row
    opens with a pipe, and its enumerables are not prose."""
    return "\n".join(
        line for line in text.splitlines() if not line.lstrip().startswith("|")
    )


def page_count(page_text: str, nav: dict, drop_tables: bool, blurbs: bool) -> int:
    text = body_words(page_text)
    if drop_tables:
        text = outside_tables(text)
    count = len(text.split())
    if blurbs:
        count += sum(
            len(str(card.get("blurb", "")).split())
            for card in nav.get("home_cards", [])
        )
    return count


def page_problems(page: Path, nav: dict) -> list[str]:
    """One line when the page is over its class bar (and not exempt),
    or when it has no class at all."""
    entry = PAGE_CLASSES.get(page.name)
    if entry is None:
        return [f"{page}: on-site page with no class entry in check_doc_budget.py"]
    bar, drop_tables, blurbs = entry
    count = page_count(page.read_text(encoding="utf-8"), nav, drop_tables, blurbs)
    if count > bar and page.name not in OVER_BAR_ALLOWED:
        return [f"{page}: {count} words, over the {bar}-word bar by {count - bar}"]
    return []


def tree_problems(docs_dir: Path, readme: Path, nav_file: Path) -> list[str]:
    """One line per page over its bar or missing its class."""
    try:
        nav = json.loads(nav_file.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as err:
        return [f"{nav_file}: invalid JSON: {err}"]
    problems: list[str] = []
    if not HOME.is_file():
        problems.append(f"{HOME}: no such file")
    for page in sorted(docs_dir.iterdir()):
        if page.suffix not in (".md", ".mdx") or not page.is_file():
            continue
        if page.name in OFF_SITE_PAGES:
            continue
        problems += page_problems(page, nav)
    if readme.is_file():
        problems += page_problems(readme, nav)
    return problems


def main() -> int:
    problems = tree_problems(DOCS, README, NAV)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
