"""Tests for the docs navigation gate, scripts/check_docs_nav.py.

One failing fixture per gate rule (SPEC-docs-nav.md, "What the gate
checks"; rule 6 from SPEC-docs-contributor-pages.md DC-2), plus the
clean case: unittest, temporary directories, standard library only.
"""

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_docs_nav

MIN_PAGE = "# A page\n\nText.\n"

OFF_SITE_GITHUB = "https://github.com/l1br3-io/dropterm/blob/main/docs/docs/{name}.md"


def off_site_redirects(names=("development", "testing", "architecture")):
    """docs/redirects.json as DC-3 writes the three off-site entries."""
    return (
        json.dumps(
            [
                {
                    "from": [f"/docs/{name}/", f"/{name}/"],
                    "to": OFF_SITE_GITHUB.format(name=name),
                }
                for name in names
            ],
            indent=2,
        )
        + "\n"
    )


TWO_PAGE_NAV = """{
  "groups": [
    {
      "title": "Getting started",
      "pages": [
        { "path": "index.md", "label": "Introduction" },
        { "path": "howto.md", "label": "Common tasks" }
      ]
    }
  ],
  "home_cards": []
}
"""

ONE_PAGE_NAV = """{
  "groups": [
    {
      "title": "Getting started",
      "pages": [
        { "path": "index.md", "label": "Introduction" }
      ]
    }
  ],
  "home_cards": []
}
"""


class DocsNavGateTests(unittest.TestCase):
    """Each fixture breaks exactly one gate rule."""

    def gate(self, nav, pages, redirects=None):
        """Write a fixture docs tree; return the gate's problem lines.

        `nav` is the text of docs/_data/docs_nav.json, or None to leave
        the file absent. `pages` maps paths relative to docs/docs/ to
        markdown text. `redirects` is the text of docs/redirects.json,
        or None to leave the file absent.
        """
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        docs_dir = root / "docs" / "docs"
        for name, text in pages.items():
            page = docs_dir / name
            page.parent.mkdir(parents=True, exist_ok=True)
            page.write_text(text, encoding="utf-8")
        data_file = root / "docs" / "_data" / "docs_nav.json"
        if nav is not None:
            data_file.parent.mkdir(parents=True)
            data_file.write_text(nav, encoding="utf-8")
        redirects_file = root / "docs" / "redirects.json"
        if redirects is not None:
            redirects_file.write_text(redirects, encoding="utf-8")
        return check_docs_nav.check(data_file, docs_dir, redirects_file)

    def test_missing_data_file(self):
        problems = self.gate(None, {"index.md": MIN_PAGE})
        self.assertEqual(len(problems), 1)
        self.assertIn("no such file", problems[0])

    def test_malformed_json(self):
        problems = self.gate('{\n  "groups": [\n', {"index.md": MIN_PAGE})
        self.assertTrue(any("invalid JSON" in p for p in problems))

    def test_page_absent_from_navigation(self):
        problems = self.gate(ONE_PAGE_NAV, {"index.md": MIN_PAGE, "howto.md": MIN_PAGE})
        self.assertTrue(any("page not in navigation: howto.md" in p for p in problems))

    def test_mdx_page_absent_from_navigation(self):
        # DD-10: the docs home becomes index.mdx; the gate must see
        # .mdx pages exactly as it sees .md pages.
        problems = self.gate(
            ONE_PAGE_NAV, {"index.md": MIN_PAGE, "howto.mdx": MIN_PAGE}
        )
        self.assertTrue(any("page not in navigation: howto.mdx" in p for p in problems))

    def test_mdx_page_in_navigation_passes(self):
        problems = self.gate(
            ONE_PAGE_NAV.replace('"index.md"', '"index.mdx"'),
            {"index.mdx": MIN_PAGE},
        )
        self.assertEqual(problems, [])

    def test_duplicate_entry(self):
        nav = """{
  "groups": [
    {
      "title": "One",
      "pages": [
        { "path": "index.md", "label": "Introduction" },
        { "path": "howto.md", "label": "Common tasks" }
      ]
    },
    {
      "title": "Two",
      "pages": [
        { "path": "howto.md", "label": "Tasks again" }
      ]
    }
  ],
  "home_cards": []
}
"""
        problems = self.gate(nav, {"index.md": MIN_PAGE, "howto.md": MIN_PAGE})
        self.assertTrue(any("duplicate page: howto.md" in p for p in problems))

    def test_dangling_path(self):
        nav = TWO_PAGE_NAV.replace(
            '{ "path": "howto.md", "label": "Common tasks" }',
            '{ "path": "no-such.md", "label": "Common tasks" }',
        )
        problems = self.gate(nav, {"index.md": MIN_PAGE, "howto.md": MIN_PAGE})
        self.assertTrue(any("missing file: no-such.md" in p for p in problems))

    def test_empty_label(self):
        nav = TWO_PAGE_NAV.replace(
            '{ "path": "howto.md", "label": "Common tasks" }',
            '{ "path": "howto.md", "label": "" }',
        )
        problems = self.gate(nav, {"index.md": MIN_PAGE, "howto.md": MIN_PAGE})
        self.assertTrue(any("label" in p and "non-empty" in p for p in problems))

    def test_repeated_label(self):
        nav = """{
  "groups": [
    {
      "title": "One",
      "pages": [
        { "path": "theming.md", "label": "Theming" }
      ]
    },
    {
      "title": "Two",
      "pages": [
        { "path": "styling.md", "label": "Theming" }
      ]
    }
  ],
  "home_cards": []
}
"""
        pages = {"theming.md": MIN_PAGE, "styling.md": MIN_PAGE}
        problems = self.gate(nav, pages)
        self.assertTrue(any('repeated label: "Theming"' in p for p in problems))

    def test_card_page_not_in_navigation(self):
        nav = TWO_PAGE_NAV.replace(
            '"home_cards": []',
            '"home_cards": [\n    { "path": "theming.md", "icon": "palette", "blurb": "Schemes." }\n  ]',
        )
        problems = self.gate(nav, {"index.md": MIN_PAGE, "theming.md": MIN_PAGE})
        self.assertTrue(
            any("card page not in navigation: theming.md" in p for p in problems)
        )

    def test_card_anchor_missing(self):
        nav = TWO_PAGE_NAV.replace(
            '"home_cards": []',
            '"home_cards": [\n    { "path": "howto.md", "icon": "tasks", "blurb": "One hop.", "anchor": "no-such-anchor" }\n  ]',
        )
        problems = self.gate(
            nav, {"index.md": MIN_PAGE, "howto.md": "## A page\n\nText.\n"}
        )
        self.assertTrue(any('missing anchor: "no-such-anchor"' in p for p in problems))

    def test_clean_file_passes(self):
        nav = TWO_PAGE_NAV.replace(
            '"home_cards": []',
            '"home_cards": [\n    { "path": "howto.md", "icon": "tasks", "blurb": "One hop.", "anchor": "a-page" }\n  ]',
        )
        problems = self.gate(
            nav,
            {"index.md": MIN_PAGE, "howto.md": "## A page\n\nText.\n"},
            redirects=off_site_redirects(),
        )
        self.assertEqual(problems, [])

    def test_off_site_page_needs_no_navigation_entry(self):
        # DC-2: the three contributor pages are repository files, not
        # site pages; rule 2 skips them, rule 6 holds them to DC-3's
        # redirect entries instead.
        problems = self.gate(
            ONE_PAGE_NAV,
            {"index.md": MIN_PAGE, "development.md": MIN_PAGE},
            redirects=off_site_redirects(("development",)),
        )
        self.assertEqual(problems, [])

    def test_off_site_page_without_redirect_entry_fails(self):
        problems = self.gate(
            ONE_PAGE_NAV,
            {"index.md": MIN_PAGE, "development.md": MIN_PAGE},
            redirects="[]",
        )
        self.assertTrue(
            any(
                "development.md" in p and "lacks its redirect entry" in p
                for p in problems
            )
        )

    def test_off_site_page_redirect_entry_missing_old_path_fails(self):
        # DC-3 writes two old paths per page; either one missing is an
        # old URL left without its redirect.
        partial = json.dumps(
            [
                {
                    "from": ["/development/"],
                    "to": OFF_SITE_GITHUB.format(name="development"),
                }
            ]
        )
        problems = self.gate(
            ONE_PAGE_NAV,
            {"index.md": MIN_PAGE, "development.md": MIN_PAGE},
            redirects=partial,
        )
        self.assertTrue(
            any(
                "development.md" in p and "lacks its redirect entry" in p
                for p in problems
            )
        )

    def test_off_site_page_wrong_redirect_target_fails(self):
        wrong = off_site_redirects(("development",)).replace(
            OFF_SITE_GITHUB.format(name="development"), "/docs/development/"
        )
        problems = self.gate(
            ONE_PAGE_NAV,
            {"index.md": MIN_PAGE, "development.md": MIN_PAGE},
            redirects=wrong,
        )
        self.assertTrue(
            any(
                "not " + OFF_SITE_GITHUB.format(name="development") in p
                for p in problems
            )
        )

    def test_missing_redirects_file_fails_when_off_site_pages_exist(self):
        problems = self.gate(
            ONE_PAGE_NAV,
            {"index.md": MIN_PAGE, "development.md": MIN_PAGE},
        )
        self.assertTrue(
            any("redirects.json" in p and "no such file" in p for p in problems)
        )

    def test_missing_redirects_file_passes_without_off_site_pages(self):
        # Rule 6's subject is the off-site pages; a docs tree with none
        # (every gate fixture until DC-2) needs no redirects file.
        problems = self.gate(
            ONE_PAGE_NAV,
            {"index.md": MIN_PAGE},
        )
        self.assertEqual(problems, [])


GOLDEN_LABELS = [
    "Introduction",
    "Getting started",
    "Common tasks",
    "Command palette",
    "Settings window",
    "Bands and chips",
    "Panel containers",
    "Session persistence",
    "Slide animation",
    "Theming",
    "Rich input",
    "Autosuggestions",
    "Shell integration",
    "Inline images",
    "Bell notifications",
    "Status bar (retired)",
    "Configuration",
    "Keybindings",
    "CLI reference",
    "D-Bus contract",
    "Known issues",
    "Memory diagnostics",
    "Plugins",
    "Authoring with the kit",
    "The manifest",
    "The runtime",
    "Dialogs",
    "Panels and panel views",
    "Output and progress",
    "State and clipboard",
    "Script commands",
    "Tab titles",
    "Styling",
    "Status segments (retired)",
    "FAQ",
    "Release notes",
    "Research & decision log",
]

GOLDEN_CARDS = [
    {
        "path": "getting-started.md",
        "icon": "arrow-down-to-line",
        "blurb": "One command, one key: install DropTerm and press it.",
    },
    {
        "path": "howto.md",
        "icon": "tasks",
        "blurb": "The exact key or verb for what you want to do, one hop from the detail.",
    },
    {
        "path": "configuration.md",
        "icon": "sliders",
        "blurb": "Every config key with its values and default, profiles, and direct editing.",
    },
    {
        "path": "keybindings.md",
        "icon": "keyboard",
        "blurb": "Every default chord, and how to rebind it.",
    },
    {
        "path": "cli.md",
        "icon": "terminal",
        "blurb": "Script the running instance: new tabs, the tab verbs, `--is-visible`.",
    },
    {
        "path": "plugins.md",
        "icon": "puzzle",
        "blurb": "Your own Lua 5.4 scripts: commands, chips, dialogs, panel views, hot reload.",
    },
    {
        "path": "theming.md",
        "icon": "palette",
        "blurb": "The theme pin, the built-in color schemes, and your own scheme files.",
    },
]


class GoldenNavigationTests(unittest.TestCase):
    """Pins docs/_data/docs_nav.json to the approved table (SPEC-docs-nav.md).

    A reorder or a reworded blurb fails `just check` until the spec
    changes: reordering is a spec change, approved first.
    """

    def data(self):
        return json.loads(check_docs_nav.DATA.read_text(encoding="utf-8"))

    def test_flattened_labels_match_the_approved_table(self):
        flattened = [
            page["label"] for group in self.data()["groups"] for page in group["pages"]
        ]
        self.assertEqual(flattened, GOLDEN_LABELS)

    def test_home_cards_match_the_approved_table(self):
        self.assertEqual(self.data()["home_cards"], GOLDEN_CARDS)


if __name__ == "__main__":
    unittest.main()
