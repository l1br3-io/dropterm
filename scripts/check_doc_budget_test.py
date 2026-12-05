"""Tests for the docs word-budget gate, scripts/check_doc_budget.py.

One fixture per measurement rule and per class (SPEC docs-rewrite,
DR-2): frontmatter does not count, fenced code does not count, JSX
imports and component tags do not count, the home's card blurbs do
count, a reference page's table rows do not count, one word over a
class bar fails with one line, a page with no class fails, an off-site
page is skipped, and a PENDING_REWRITE page is exempt until its task
lands. unittest, temporary directories, standard library only.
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

FEATURE_1500 = " ".join(["word"] * 1500)

FEATURE_1501 = " ".join(["word"] * 1501)

PROSE_1500 = " ".join(["word"] * 1500)

PROSE_1501 = " ".join(["word"] * 1501)

# 125 table rows of 7 tokens each: 875 words a reader skims, not reads.
TABLE_ROWS = "\n".join(f"| key{i} | value words here |" for i in range(125))

README_1000 = " ".join(["word"] * 1000)

README_1001 = " ".join(["word"] * 1001)


class DocBudgetTests(unittest.TestCase):
    """Each fixture pins one rule of the fixed measurement."""

    def tree(self, files, nav=None):
        """Write fixture pages under a temporary docs/docs/ (README.md
        at the tree root when named); return the gate's problem lines
        for the whole tree. A tree that names no home gets an empty
        one, so the home's must-exist pin does not drown the rule
        under test."""
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        docs = root / "docs" / "docs"
        docs.mkdir(parents=True)
        for name, text in files.items():
            path = root / name if name == "README.md" else docs / name
            path.write_text(text, encoding="utf-8")
        if "index.mdx" not in files:
            (docs / "index.mdx").write_text("", encoding="utf-8")
        nav_path = root / "docs_nav.json"
        nav_path.write_text(nav or '{"home_cards": []}', encoding="utf-8")
        return check_doc_budget.tree_problems(docs, root / "README.md", nav_path)

    # --- the home (DS-8's rules, carried over) ---

    def test_home_at_the_bar_passes(self):
        self.assertEqual(self.tree({"index.mdx": HOME_600}), [])

    def test_home_one_word_over_fails_with_one_line(self):
        problems = self.tree({"index.mdx": HOME_601})
        self.assertEqual(len(problems), 1)
        self.assertIn("601", problems[0])
        self.assertIn("600", problems[0])

    def test_frontmatter_does_not_count(self):
        page = "---\ntitle: Documentation\nhide_title: true\n---\n\n" + HOME_600
        self.assertEqual(self.tree({"index.mdx": page}), [])

    def test_fenced_code_does_not_count(self):
        page = HOME_599 + "\n```bash\n" + " ".join(["code"] * 500) + "\n```\n"
        self.assertEqual(self.tree({"index.mdx": page}), [])

    def test_unclosed_fence_counts_as_prose(self):
        # A fence the file never closes is prose to a reader; the
        # words count, so 599 body words plus 500 fence words are over.
        page = HOME_599 + "\n```bash\n" + " ".join(["code"] * 500) + "\n"
        self.assertEqual(len(self.tree({"index.mdx": page})), 1)

    def test_jsx_import_and_tags_do_not_count(self):
        page = (
            'import HomeSeam from "../src/components/HomeSeam";\n\n'
            + HOME_599
            + "\n\n<HomeSeam />\n"
        )
        self.assertEqual(self.tree({"index.mdx": page}), [])

    def test_card_blurbs_count_on_the_home(self):
        nav = (
            '{"home_cards": [{"path": "howto.md", "icon": "tasks",'
            ' "blurb": "one two three four five six seven eight nine ten"}]}'
        )
        # 590 body words + the blurb's ten = the bar exactly.
        page = " ".join(["word"] * 590)
        self.assertEqual(self.tree({"index.mdx": page}, nav), [])
        # One body word more and the blurb pushes the home over.
        page = " ".join(["word"] * 591)
        self.assertEqual(len(self.tree({"index.mdx": page}, nav)), 1)

    # --- the feature class (DR-2) ---

    def test_feature_page_at_its_bar_passes(self):
        self.assertEqual(self.tree({"animation.md": FEATURE_1500}), [])

    def test_feature_page_one_word_over_fails_with_one_line(self):
        problems = self.tree({"animation.md": FEATURE_1501})
        self.assertEqual(len(problems), 1)
        self.assertIn("1501", problems[0])
        self.assertIn("1500", problems[0])

    # --- the reference class: tables do not count (DR-2, DR-3) ---

    def test_reference_tables_do_not_count(self):
        # 1,500 prose words + 875 table words = 2,375 total, but the
        # bar measures prose outside tables: passes.
        page = PROSE_1500 + "\n\n" + TABLE_ROWS + "\n"
        self.assertEqual(self.tree({"cli.md": page}), [])

    def test_reference_prose_one_word_over_fails(self):
        page = PROSE_1501 + "\n\n" + TABLE_ROWS + "\n"
        self.assertEqual(len(self.tree({"cli.md": page})), 1)

    # --- getting-started: the class entry exists before the page (DR-9) ---

    def test_getting_started_at_its_bar_passes(self):
        self.assertEqual(self.tree({"getting-started.md": HOME_600}), [])

    def test_getting_started_one_word_over_fails(self):
        self.assertEqual(len(self.tree({"getting-started.md": HOME_601})), 1)

    # --- README (DR-8) ---

    def test_readme_at_its_bar_passes(self):
        self.assertEqual(self.tree({"README.md": README_1000}), [])

    def test_readme_one_word_over_fails(self):
        # The bar bites: README has no pending exemption to hide
        # behind (DR32 deleted the set whole).
        self.assertEqual(len(self.tree({"README.md": README_1001})), 1)

    def test_settings_exemption_is_a_standing_ruling(self):
        # Owner ruling 2026-12-04 (chunk DR9): settings.md's unique UI
        # mechanics floor at ~2,012 words - measured, Feature-classed,
        # exempt from failing. Over-bar AND exempt passes...
        self.assertEqual(self.tree({"settings.md": " ".join(["word"] * 2012)}), [])
        # ...and removing the exemption makes it bite again.
        saved = check_doc_budget.OVER_BAR_ALLOWED
        check_doc_budget.OVER_BAR_ALLOWED = frozenset()
        try:
            self.assertEqual(
                len(self.tree({"settings.md": " ".join(["word"] * 2012)})),
                1,
            )
        finally:
            check_doc_budget.OVER_BAR_ALLOWED = saved

    def test_settings_class_entry_survives_the_exemption(self):
        # Exempt from failing, not from having a class: an over-bar
        # settings.md is still the Feature class's to measure.
        self.assertEqual(
            check_doc_budget.PAGE_CLASSES["settings.md"],
            (check_doc_budget.FEATURE_BAR, False, False),
        )

    def test_bands_exemption_is_a_standing_ruling(self):
        # Owner ruling 2026-12-04 (chunk DR10): bands.md reclassed
        # Reference, its prose floors at ~1,828 with every fact kept -
        # exempt like settings. Over-bar and exempt passes...
        self.assertEqual(self.tree({"bands.md": " ".join(["word"] * 1828)}), [])
        # ...and removing the exemption makes it bite.
        saved = check_doc_budget.OVER_BAR_ALLOWED
        check_doc_budget.OVER_BAR_ALLOWED = frozenset()
        try:
            self.assertEqual(len(self.tree({"bands.md": " ".join(["word"] * 1828)})), 1)
        finally:
            check_doc_budget.OVER_BAR_ALLOWED = saved

    def test_bands_class_entry_is_reference(self):
        # The reclass: tables excluded from the count.
        self.assertEqual(
            check_doc_budget.PAGE_CLASSES["bands.md"],
            (check_doc_budget.REFERENCE_BAR, True, False),
        )

    def test_autosuggestions_exemption_is_a_standing_ruling(self):
        # Owner ruling 2026-12-04 (chunk DR11): autosuggestions.md's
        # behavior rules floor at ~2,880 words with every fact kept -
        # exempt like settings. Over-bar and exempt passes...
        self.assertEqual(
            self.tree({"autosuggestions.md": " ".join(["word"] * 2880)}), []
        )
        # ...and removing the exemption makes it bite.
        saved = check_doc_budget.OVER_BAR_ALLOWED
        check_doc_budget.OVER_BAR_ALLOWED = frozenset()
        try:
            self.assertEqual(
                len(self.tree({"autosuggestions.md": " ".join(["word"] * 2880)})),
                1,
            )
        finally:
            check_doc_budget.OVER_BAR_ALLOWED = saved

    def test_autosuggestions_class_entry_survives_the_exemption(self):
        # Exempt from failing, not from having a class: an over-bar
        # autosuggestions.md is still the Feature class's to measure.
        self.assertEqual(
            check_doc_budget.PAGE_CLASSES["autosuggestions.md"],
            (check_doc_budget.FEATURE_BAR, False, False),
        )

    def test_shell_integration_exemption_is_a_standing_ruling(self):
        # Owner ruling 2026-12-04 (chunk DR12): shell-integration.md's
        # wire protocols, per-shell mechanisms, WSL rules, and rc-file
        # contracts floor at ~2,067 words with every fact kept -
        # exempt like settings. Over-bar and exempt passes...
        self.assertEqual(
            self.tree({"shell-integration.md": " ".join(["word"] * 2067)}), []
        )
        # ...and removing the exemption makes it bite.
        saved = check_doc_budget.OVER_BAR_ALLOWED
        check_doc_budget.OVER_BAR_ALLOWED = frozenset()
        try:
            self.assertEqual(
                len(self.tree({"shell-integration.md": " ".join(["word"] * 2067)})),
                1,
            )
        finally:
            check_doc_budget.OVER_BAR_ALLOWED = saved

    def test_shell_integration_class_entry_survives_the_exemption(self):
        # Exempt from failing, not from having a class: an over-bar
        # shell-integration.md is still the Feature class's to measure.
        self.assertEqual(
            check_doc_budget.PAGE_CLASSES["shell-integration.md"],
            (check_doc_budget.FEATURE_BAR, False, False),
        )

    def test_images_exemption_is_a_standing_ruling(self):
        # Owner ruling 2026-12-04 (chunk DR13): images.md's paste
        # pipeline, panel UI, and kitty wire contract floor at ~1,848
        # words with every fact kept - exempt like settings. Over-bar
        # and exempt passes...
        self.assertEqual(self.tree({"images.md": " ".join(["word"] * 1848)}), [])
        # ...and removing the exemption makes it bite.
        saved = check_doc_budget.OVER_BAR_ALLOWED
        check_doc_budget.OVER_BAR_ALLOWED = frozenset()
        try:
            self.assertEqual(
                len(self.tree({"images.md": " ".join(["word"] * 1848)})), 1
            )
        finally:
            check_doc_budget.OVER_BAR_ALLOWED = saved

    def test_images_class_entry_survives_the_exemption(self):
        # Exempt from failing, not from having a class: an over-bar
        # images.md is still the Feature class's to measure.
        self.assertEqual(
            check_doc_budget.PAGE_CLASSES["images.md"],
            (check_doc_budget.FEATURE_BAR, False, False),
        )

    def test_faq_exemption_is_a_standing_ruling(self):
        # Owner ruling 2026-12-04 (chunk DR14, pre-applied by the
        # DR13 ruling): faq.md's own answers floor at ~1,697 words
        # with every fact kept - exempt like settings. Over-bar and
        # exempt passes...
        self.assertEqual(self.tree({"faq.md": " ".join(["word"] * 1697)}), [])
        # ...and removing the exemption makes it bite.
        saved = check_doc_budget.OVER_BAR_ALLOWED
        check_doc_budget.OVER_BAR_ALLOWED = frozenset(
            {name for name in saved if name != "faq.md"}
        )
        try:
            self.assertEqual(len(self.tree({"faq.md": " ".join(["word"] * 1697)})), 1)
        finally:
            check_doc_budget.OVER_BAR_ALLOWED = saved

    def test_faq_class_entry_survives_the_exemption(self):
        # Exempt from failing, not from having a class: an over-bar
        # faq.md is still the Feature class's to measure.
        self.assertEqual(
            check_doc_budget.PAGE_CLASSES["faq.md"],
            (check_doc_budget.FEATURE_BAR, False, False),
        )

    def test_plugin_manifest_exemption_is_a_standing_ruling(self):
        # Owner ruling 2026-12-05 (plugin-tab-menu PTM-1): the manifest
        # page's Tab menu rows section - the tab-menu key's example,
        # key table, and fault table - floors its prose past the
        # reference bar with every fact kept - exempt like bands.
        # Over-bar and exempt passes...
        self.assertEqual(
            self.tree({"plugin-manifest.md": " ".join(["word"] * 1659)}), []
        )
        # ...and removing the exemption makes it bite.
        saved = check_doc_budget.OVER_BAR_ALLOWED
        check_doc_budget.OVER_BAR_ALLOWED = frozenset(
            {name for name in saved if name != "plugin-manifest.md"}
        )
        try:
            self.assertEqual(
                len(self.tree({"plugin-manifest.md": " ".join(["word"] * 1659)})),
                1,
            )
        finally:
            check_doc_budget.OVER_BAR_ALLOWED = saved

    def test_plugin_manifest_class_entry_survives_the_exemption(self):
        # Exempt from failing, not from having a class: an over-bar
        # plugin-manifest.md is still the Reference class's to measure.
        self.assertEqual(
            check_doc_budget.PAGE_CLASSES["plugin-manifest.md"],
            (check_doc_budget.REFERENCE_BAR, True, False),
        )

    # --- the class table is total over the on-site tree (DR-2) ---

    def test_unclassed_page_fails(self):
        problems = self.tree({"mystery.md": "ten words of prose"})
        self.assertEqual(len(problems), 1)
        self.assertIn("mystery.md", problems[0])
        self.assertIn("no class", problems[0])

    def test_off_site_pages_are_skipped(self):
        # development.md left the site for GitHub (contributor-pages
        # DC-2); the site's bars are not its problem.
        self.assertEqual(self.tree({"development.md": " ".join(["word"] * 3000)}), [])

    # --- PENDING_REWRITE: deleted whole (DR32) ---

    def test_pending_rewrite_is_gone(self):
        # DR32 deleted the temporary exemption set whole: the module
        # carries no PENDING_REWRITE any more - an over-bar page has
        # nothing to hide behind, and the class table is the whole of
        # the enforcement.
        self.assertFalse(hasattr(check_doc_budget, "PENDING_REWRITE"))


if __name__ == "__main__":
    unittest.main()
