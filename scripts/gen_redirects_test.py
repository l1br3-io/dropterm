"""Tests for the redirect generator, scripts/gen_redirects.py.

DD2 of tasks/docs-docusaurus.md: read `redirect_from` frontmatter
across docs/docs/ and docs/docs/research/ and emit docs/redirects.json
in @docusaurus/plugin-client-redirects shape, with the DD-8 amendment
entry for the research index. Over synthetic trees, never the real
docs. unittest, standard library only.
"""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import gen_redirects

SCRIPT = Path(__file__).resolve().parent / "gen_redirects.py"


def page(frontmatter, heading="# Page"):
    return f"---\n{frontmatter}---\n\n{heading}\n"


def build_docs(root, pages):
    """pages: {relative path under root: file text}."""
    for rel, text in pages.items():
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")


class ParseTests(unittest.TestCase):
    def test_list_entries_among_other_keys_are_all_found(self):
        text = page(
            "title: One\nredirect_from:\n  - /one/\n  - /uno.html\ndescription: d\n"
        )
        self.assertEqual(
            ["/one/", "/uno.html"], gen_redirects.parse_redirect_from(text)
        )

    def test_no_redirect_frontmatter_yields_nothing(self):
        self.assertEqual([], gen_redirects.parse_redirect_from(page("title: One\n")))

    def test_parsing_stops_at_the_next_key(self):
        text = page("redirect_from:\n  - /one/\ntitle: One\n  - /not-a-path/\n")
        self.assertEqual(["/one/"], gen_redirects.parse_redirect_from(text))


class RouteTests(unittest.TestCase):
    def test_top_level_page_route(self):
        self.assertEqual("/docs/one/", gen_redirects.route_for("one.md"))

    def test_research_record_route(self):
        self.assertEqual(
            "/docs/research/slug/", gen_redirects.route_for("research/slug.md")
        )

    def test_research_html_record_route(self):
        self.assertEqual(
            "/docs/research/slug/", gen_redirects.route_for("research/slug.html")
        )


class BuildTests(unittest.TestCase):
    def docs(self, pages):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_docs(root, pages)
            return gen_redirects.build(root)

    def test_top_level_page_redirects_to_its_own_route(self):
        entries = self.docs({"one.md": page("redirect_from:\n  - /one/\n")})
        self.assertEqual([{"from": ["/one/"], "to": "/docs/one/"}], entries)

    def test_research_record_keeps_its_declared_stub(self):
        entries = self.docs(
            {"research/slug.md": page("redirect_from:\n  - /research/slug/\n")}
        )
        self.assertEqual(
            [{"from": ["/research/slug/"], "to": "/docs/research/slug/"}], entries
        )

    def test_research_html_record_preserves_its_html_stub(self):
        entries = self.docs(
            {"research/slug.html": page("redirect_from:\n  - /research/slug.html\n")}
        )
        self.assertEqual(
            [{"from": ["/research/slug.html"], "to": "/docs/research/slug/"}], entries
        )

    def test_research_index_redirects_to_the_category_root_per_dd8(self):
        entries = self.docs(
            {"research/README.md": page("redirect_from:\n  - /research/\n")}
        )
        self.assertEqual(
            [
                {"from": ["/docs/research/README/"], "to": "/docs/research/"},
                {"from": ["/research/"], "to": "/docs/research/"},
            ],
            entries,
        )

    def test_duplicate_from_paths_are_an_error(self):
        with self.assertRaises(gen_redirects.RedirectError) as ctx:
            self.docs(
                {
                    "one.md": page("redirect_from:\n  - /same/\n"),
                    "two.md": page("redirect_from:\n  - /same/\n"),
                }
            )
        self.assertIn("/same/", str(ctx.exception))

    def test_from_colliding_with_a_live_route_is_an_error(self):
        with self.assertRaises(gen_redirects.RedirectError) as ctx:
            self.docs(
                {
                    "one.md": page("redirect_from:\n  - /docs/two/\n"),
                    "two.md": page("title: Two\n"),
                }
            )
        self.assertIn("/docs/two/", str(ctx.exception))

    def test_entries_are_sorted_by_to_then_from(self):
        entries = self.docs(
            {
                "b.md": page("redirect_from:\n  - /b/\n"),
                "a.md": page("redirect_from:\n  - /a/\n"),
                "research/r.md": page("redirect_from:\n  - /research/r/\n"),
            }
        )
        self.assertEqual(
            ["/docs/a/", "/docs/b/", "/docs/research/r/"],
            [e["to"] for e in entries],
        )


class CliTests(unittest.TestCase):
    def test_writes_the_json_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_docs(root / "docs", {"one.md": page("redirect_from:\n  - /one/\n")})
            out = subprocess.run(
                [
                    sys.executable,
                    str(SCRIPT),
                    str(root / "docs"),
                    str(root / "redirects.json"),
                ],
                capture_output=True,
                text=True,
            )
            self.assertEqual(0, out.returncode, out.stdout + out.stderr)
            self.assertEqual("", out.stdout)
            written = json.loads((root / "redirects.json").read_text(encoding="utf-8"))
            self.assertEqual([{"from": ["/one/"], "to": "/docs/one/"}], written)

    def test_validation_failure_exits_one_with_a_line(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_docs(
                root / "docs",
                {
                    "one.md": page("redirect_from:\n  - /same/\n"),
                    "two.md": page("redirect_from:\n  - /same/\n"),
                },
            )
            out = subprocess.run(
                [
                    sys.executable,
                    str(SCRIPT),
                    str(root / "docs"),
                    str(root / "redirects.json"),
                ],
                capture_output=True,
                text=True,
            )
            self.assertEqual(1, out.returncode)
            self.assertIn("/same/", out.stdout + out.stderr)


if __name__ == "__main__":
    unittest.main()
