"""Tests for the docs frontmatter helper, scripts/add_doc_frontmatter.py.

DD5 of tasks/docs-docusaurus.md: give the 30 top-level docs pages the
three keys Docusaurus needs — title (the page's first H1),
sidebar_label (its label in docs_nav.json), hide_title: true — without
moving a byte below the frontmatter fence. Over synthetic trees, never
the real docs. unittest, standard library only.
"""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import add_doc_frontmatter

SCRIPT = Path(__file__).resolve().parent / "add_doc_frontmatter.py"

NAV = {"one.md": "One", "two.md": "The second page"}


def write_docs(root, pages):
    for rel, text in pages.items():
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")


def run_helper(root, extra=()):
    return subprocess.run(
        [sys.executable, str(SCRIPT), str(root), *(a for a in extra)],
        capture_output=True,
        text=True,
    )


class TransformTests(unittest.TestCase):
    def transform(self, text):
        return add_doc_frontmatter.transform(text, "One")

    def test_adds_the_three_keys_above_the_declared_redirects(self):
        page = "---\nredirect_from:\n  - /one/\n---\n\n# One\n\nBody.\n"
        result = self.transform(page)
        assert result is not None
        assert (
            "---\ntitle: One\nsidebar_label: One\nhide_title: true\nredirect_from:\n  - /one/\n---\n"
            in result
        )
        assert result.endswith("\n\n# One\n\nBody.\n")

    def test_body_bytes_below_the_fence_are_untouched(self):
        body = "\n# One\n\nA paragraph.\n\n```rust\nlet x = 1;\n```\n\n---\n\nA rule, not a fence.\n"
        result = self.transform("---\nredirect_from:\n  - /one/\n---\n" + body)
        assert result is not None
        assert result.split("---\n", 2)[2] == body

    def test_title_with_a_colon_is_quoted(self):
        result = add_doc_frontmatter.transform(
            "---\n---\n\n# Setup: the first run\n", "Setup"
        )
        assert result is not None
        assert 'title: "Setup: the first run"' in result

    def test_no_frontmatter_fence_gains_one(self):
        result = self.transform("# One\n\nBody.\n")
        assert result is not None
        assert (
            result
            == "---\ntitle: One\nsidebar_label: One\nhide_title: true\n---\n# One\n\nBody.\n"
        )

    def test_page_without_a_heading_is_an_error(self):
        with self.assertRaises(add_doc_frontmatter.FrontmatterError):
            add_doc_frontmatter.transform("---\n---\n\nNo heading here.\n", "One")

    def test_rerun_on_done_page_changes_nothing(self):
        page = "---\ntitle: One\nsidebar_label: One\nhide_title: true\nredirect_from:\n  - /one/\n---\n\n# One\n\nBody.\n"
        assert add_doc_frontmatter.transform(page, "One") is None


class RunTests(unittest.TestCase):
    def test_run_over_a_tree_touches_only_top_level_pages(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_docs(
                root,
                {
                    "one.md": "---\nredirect_from:\n  - /one/\n---\n\n# One\n\nBody.\n",
                    "index.md": "---\ntitle: Documentation\n---\n\n# DropTerm\n",
                    Path("research")
                    / "rec.md": "---\nredirect_from:\n  - /research/rec/\n---\n\n# A record\n",
                },
            )
            nav = root / "nav.json"
            nav.write_text(
                __import__("json").dumps(
                    {
                        "groups": [
                            {"pages": [{"path": k, "label": v} for k, v in NAV.items()]}
                        ]
                    }
                ),
                encoding="utf-8",
            )
            out = run_helper(root, (str(nav),))
            self.assertEqual(0, out.returncode, out.stdout + out.stderr)
            one = (root / "one.md").read_text(encoding="utf-8")
            self.assertIn("hide_title: true", one)
            self.assertIn("sidebar_label: One", one)
            # index.md and research/ are out of scope: untouched.
            self.assertEqual(
                (root / "index.md").read_text(encoding="utf-8"),
                "---\ntitle: Documentation\n---\n\n# DropTerm\n",
            )
            self.assertIn(
                "# A record", (root / "research" / "rec.md").read_text(encoding="utf-8")
            )
            self.assertNotIn(
                "hide_title", (root / "research" / "rec.md").read_text(encoding="utf-8")
            )

    def test_page_missing_from_nav_is_an_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_docs(root, {"one.md": "---\n---\n\n# One\n"})
            nav = root / "nav.json"
            nav.write_text('{"groups": []}', encoding="utf-8")
            out = run_helper(root, (str(nav),))
            self.assertEqual(1, out.returncode)
            self.assertIn("one.md", out.stdout + out.stderr)


if __name__ == "__main__":
    unittest.main()
