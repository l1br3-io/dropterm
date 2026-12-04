"""Tests for the GitHub-anchor gate, scripts/check_docs_links.py.

One failing fixture per rule (SPEC-docs-contributor-pages.md DC-8),
plus the clean and the exemption cases: unittest, temporary
directories, standard library only.
"""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_docs_links

BLOB = "https://github.com/l1br3-io/dropterm/blob/main/"

PAGE = "# A page\n\nBody.\n"
TARGET = "# Development\n\n## The dev launcher\n\nBody.\n"


class DocsLinksGateTests(unittest.TestCase):
    """Each fixture breaks exactly one rule."""

    def gate(self, pages, js=""):
        """Write a fixture repository; return the gate's problem lines.

        `pages` maps paths relative to the repository root to text;
        `js` is the landing page's text (docs/src/pages/index.js).
        """
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        for name, text in pages.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        if js:
            path = root / "docs" / "src" / "pages" / "index.js"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(js, encoding="utf-8")
        return check_docs_links.check(root)

    def test_clean_tree_passes(self):
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE,
                "docs/docs/development.md": TARGET,
            },
            js=f'<a href="{BLOB}docs/docs/development.md#the-dev-launcher">dev</a>',
        )
        self.assertEqual(problems, [])

    def test_relative_link_into_off_site_page_fails(self):
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE + "\n[dev](development.md)\n",
                "docs/docs/development.md": TARGET,
            }
        )
        self.assertTrue(any("page.md" in p and "development.md" in p for p in problems))

    def test_off_site_page_links_stay_allowed(self):
        # DC-1: the three files keep their bodies, and their own
        # relative links resolve on GitHub.
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE,
                "docs/docs/development.md": TARGET + "\n[testing](testing.md)\n",
                "docs/docs/testing.md": "# Testing\n\nBody.\n",
            }
        )
        self.assertEqual(problems, [])

    def test_research_record_links_stay_allowed(self):
        # DC-2: the records are immutable; their links rewrite at
        # build time, so rule 2 never reads docs/docs/research/.
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE,
                "docs/docs/research/record.md": "# R\n\n[testing](../testing.md)\n",
                "docs/docs/testing.md": "# Testing\n\nBody.\n",
            }
        )
        self.assertEqual(problems, [])

    def test_github_link_missing_file_fails(self):
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE + f"\n[dev]({BLOB}docs/docs/missing.md)\n",
            }
        )
        self.assertTrue(any("missing.md" in p for p in problems))

    def test_github_link_missing_anchor_fails(self):
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE,
                "docs/docs/development.md": TARGET,
                "docs/src/pages/index.js": "",
            }
        )
        self.assertEqual(problems, [])
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE
                + f"\n[dev]({BLOB}docs/docs/development.md#no-such-heading)\n",
                "docs/docs/development.md": TARGET,
            }
        )
        self.assertTrue(any("no-such-heading" in p for p in problems))

    def test_github_link_resolves_file_and_anchor(self):
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE
                + f"\n[dev]({BLOB}docs/docs/development.md#the-dev-launcher)\n",
                "docs/docs/development.md": TARGET,
            }
        )
        self.assertEqual(problems, [])

    def test_github_link_without_anchor_checks_the_file(self):
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE
                + f"\n[dev]({BLOB}docs/docs/development.md)\n",
                "docs/docs/development.md": TARGET,
            }
        )
        self.assertEqual(problems, [])
        problems = self.gate(
            {
                "docs/docs/page.md": PAGE + f"\n[dev]({BLOB}no/such/path.md)\n",
            }
        )
        self.assertTrue(any("no/such/path.md" in p for p in problems))

    def test_landing_js_hrefs_are_checked(self):
        problems = self.gate(
            {
                "docs/docs/development.md": TARGET,
            },
            js=f'<a href="{BLOB}docs/docs/development.md" className="docs-link">dev</a>',
        )
        self.assertEqual(problems, [])
        problems = self.gate(
            {
                "docs/docs/development.md": TARGET,
            },
            js=f'<a href="{BLOB}docs/docs/development.md#no-such-heading">dev</a>',
        )
        self.assertTrue(any("no-such-heading" in p for p in problems))


if __name__ == "__main__":
    unittest.main()
