"""Tests for the docs word-budget gate, scripts/check_doc_budget.py.

One fixture per measurement rule, plus the bar itself (SPEC
docs-site-structure, DS-8): frontmatter does not count, fenced code
does not count, JSX imports and component tags do not count, the
home's card blurbs do count, one word over the bar fails with one
line. unittest, temporary directories, standard library only.
"""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_doc_budget

HOME_600 = " ".join(["word"] * 600)

HOME_601 = " ".join(["word"] * 601)

HOME_599 = " ".join(["word"] * 599)


class DocBudgetTests(unittest.TestCase):
    """Each fixture pins one rule of the fixed measurement."""

    def measure(self, page, nav=None, budget=600):
        """Write a fixture home (and, when given, its navigation data);
        return the gate's problem lines against `budget`."""
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        page_path = root / "index.mdx"
        page_path.write_text(page, encoding="utf-8")
        nav_path = root / "docs_nav.json"
        nav_path.write_text(nav or '{"home_cards": []}', encoding="utf-8")
        return check_doc_budget.measure(page_path, nav_path, budget)

    def test_home_at_the_bar_passes(self):
        self.assertEqual(self.measure(HOME_600), [])

    def test_one_word_over_fails_with_one_line(self):
        problems = self.measure(HOME_601)
        self.assertEqual(len(problems), 1)
        self.assertIn("601", problems[0])
        self.assertIn("600", problems[0])

    def test_frontmatter_does_not_count(self):
        page = "---\ntitle: Documentation\nhide_title: true\n---\n\n" + HOME_600
        self.assertEqual(self.measure(page), [])

    def test_fenced_code_does_not_count(self):
        page = HOME_599 + "\n```bash\n" + " ".join(["code"] * 500) + "\n```\n"
        self.assertEqual(self.measure(page), [])

    def test_unclosed_fence_counts_as_prose(self):
        # A fence the file never closes is prose to a reader; the
        # words count, so 599 body words plus 500 fence words are over.
        page = HOME_599 + "\n```bash\n" + " ".join(["code"] * 500) + "\n"
        self.assertEqual(len(self.measure(page)), 1)

    def test_jsx_import_and_tags_do_not_count(self):
        page = (
            'import HomeSeam from "../src/components/HomeSeam";\n\n'
            + HOME_599
            + "\n\n<HomeSeam />\n"
        )
        self.assertEqual(self.measure(page), [])

    def test_card_blurbs_count_on_the_home(self):
        nav = (
            '{"home_cards": [{"path": "howto.md", "icon": "tasks",'
            ' "blurb": "one two three four five six seven eight nine ten"}]}'
        )
        # 590 body words + the blurb's ten = the bar exactly.
        page = " ".join(["word"] * 590)
        self.assertEqual(self.measure(page, nav), [])
        # One body word more and the blurb pushes the home over.
        page = " ".join(["word"] * 591)
        self.assertEqual(len(self.measure(page, nav)), 1)


if __name__ == "__main__":
    unittest.main()
