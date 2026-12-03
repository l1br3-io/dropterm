"""Tests for the llms.txt generator, scripts/llms_txt.py.

One fixture per rule (SPEC docs-site-structure, DS-3/DS-4): the Docs
lines follow the navigation's order with a line for the home, the
research index's line is the script's literal, the two anchor entries
follow the pages, a page without a description fails, one over 200
characters fails, an anchor entry whose heading the page lacks fails,
and --check fails a stale file and passes a fresh one. unittest,
temporary directories, standard library only.
"""

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import llms_txt

SITE = "https://l1br3-io.github.io/dropterm/docs"

NAV = {
    "groups": [
        {
            "title": "Getting started",
            "pages": [
                {"path": "index.mdx", "label": "Introduction"},
                {"path": "howto.md", "label": "Common tasks"},
            ],
        },
        {
            "title": "Reference",
            "pages": [{"path": "configuration.md", "label": "Configuration"}],
        },
    ],
    "home_cards": [],
}


def page(description=None, body="# A page\n"):
    """A fixture page: frontmatter with the one double-quoted key the
    generator reads, when given."""
    front = "---\n"
    if description is not None:
        front += f'description: "{description}"\n'
    return front + "---\n\n" + body


class LlmsTxtTests(unittest.TestCase):
    """Each fixture pins one rule of the generated file."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.docs = self.root / "docs"
        self.docs.mkdir()
        self.nav_file = self.root / "docs_nav.json"
        # The anchor entries point into configuration.md; every fixture
        # carries the heading they name unless a test removes it.
        (self.docs / "configuration.md").write_text(
            page("All 55 config keys.", "# The completions data file\n"),
            encoding="utf-8",
        )
        (self.docs / "index.mdx").write_text(
            page("DropTerm's documentation: what the terminal is."),
            encoding="utf-8",
        )
        (self.docs / "howto.md").write_text(
            page("The task-shaped entry point."),
            encoding="utf-8",
        )
        (self.docs / "plugins.md").write_text(
            page("Your own Lua 5.4 scripts.", "# Authoring a plugin with the kit\n"),
            encoding="utf-8",
        )

    def write_nav(self, nav=NAV):
        self.nav_file.write_text(json.dumps(nav), encoding="utf-8")

    def generate(self, nav=NAV):
        self.write_nav(nav)
        return llms_txt.generate(self.nav_file, self.docs)

    def docs_lines(self, text):
        """The Docs section's lines: everything before the kit's
        heading, so the kit's own GitHub lines stay out."""
        section = text.split("## The plugin kit")[0]
        return [l for l in section.splitlines() if l.startswith("- [")]

    def test_lines_follow_navigation_order_with_a_home_line(self):
        text, problems = self.generate()
        self.assertEqual(problems, [])
        # The pages in the navigation's order, the home first, then
        # the two anchor entries every fixture's pages carry.
        self.assertEqual(
            self.docs_lines(text),
            [
                f"- [Introduction]({SITE}/): DropTerm's documentation: what the terminal is.",
                f"- [Common tasks]({SITE}/howto/): The task-shaped entry point.",
                f"- [Configuration]({SITE}/configuration/): All 55 config keys.",
                f"- [Your own completions]({SITE}/configuration/#the-completions-data-file): "
                + llms_txt.ANCHOR_ENTRIES[0][2],
                f"- [Authoring a plugin with the kit]({SITE}/plugins/#authoring-a-plugin-with-the-kit): "
                + llms_txt.ANCHOR_ENTRIES[1][2],
            ],
        )

    def test_research_index_line_is_the_literal(self):
        nav = {
            "groups": [
                {
                    "title": "Help",
                    "pages": [
                        {
                            "path": "research/README.md",
                            "label": "Research & decision log",
                        }
                    ],
                }
            ],
            "home_cards": [],
        }
        # The record is not this initiative's to edit: no file is even
        # written, and the generator must not read one.
        text, problems = self.generate(nav)
        self.assertEqual(problems, [])
        self.assertIn(
            f"- [Research & decision log]({SITE}/research/): " + llms_txt.RESEARCH_DESC,
            text,
        )

    def test_missing_description_fails(self):
        (self.docs / "howto.md").write_text(page(None), encoding="utf-8")
        _, problems = self.generate()
        self.assertEqual(len(problems), 1)
        self.assertIn("howto.md", problems[0])

    def test_overlong_description_fails(self):
        (self.docs / "howto.md").write_text(
            page("word " * 50 + "end."), encoding="utf-8"
        )
        _, problems = self.generate()
        self.assertEqual(len(problems), 1)
        self.assertIn("howto.md", problems[0])

    def test_anchor_entries_follow_the_pages(self):
        text, problems = self.generate()
        self.assertEqual(problems, [])
        tail = self.docs_lines(text)[-2:]
        self.assertEqual(
            tail,
            [
                f"- [Your own completions]({SITE}/configuration/#the-completions-data-file): "
                + llms_txt.ANCHOR_ENTRIES[0][2],
                f"- [Authoring a plugin with the kit]({SITE}/plugins/#authoring-a-plugin-with-the-kit): "
                + llms_txt.ANCHOR_ENTRIES[1][2],
            ],
        )

    def test_broken_anchor_entry_fails(self):
        # The heading the completions entry names is gone from the page.
        (self.docs / "configuration.md").write_text(
            page("All 55 config keys.", "# Configuration\n"), encoding="utf-8"
        )
        _, problems = self.generate()
        self.assertEqual(len(problems), 1)
        self.assertIn("the-completions-data-file", problems[0])

    def test_check_passes_fresh_and_fails_stale(self):
        self.write_nav()
        text, problems = llms_txt.generate(self.nav_file, self.docs)
        self.assertEqual(problems, [])
        out = self.root / "llms.txt"
        out.write_text(text, encoding="utf-8")
        self.assertEqual(llms_txt.check_file(out, self.nav_file, self.docs), [])
        out.write_text(text.replace("Common tasks", "Renamed"), encoding="utf-8")
        problems = llms_txt.check_file(out, self.nav_file, self.docs)
        self.assertEqual(len(problems), 1)
        self.assertIn("stale", problems[0])


if __name__ == "__main__":
    unittest.main()
