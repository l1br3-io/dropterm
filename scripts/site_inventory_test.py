"""Tests for the site inventory tool, scripts/site_inventory.py.

The inventory is the URL-parity oracle for the Jekyll → Docusaurus
migration (tasks/docs-docusaurus.md, DD1): every HTML route path and
every element id per route, captured from the pre-migration build,
diffed against candidate builds. Over synthetic site trees, never the
real build. unittest, standard library only.
"""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import site_inventory
import site_check

SCRIPT = Path(__file__).resolve().parent / "site_inventory.py"


def content_page(*ids):
    """A minimal content page carrying the given element ids."""
    body = "".join(f'<h2 id="{i}">Section</h2>' for i in ids)
    return (
        f"<!doctype html><html><head><title>t</title></head><body>{body}</body></html>"
    )


def stub_page(target):
    """The jekyll-redirect-from stub, in the shape the build emits."""
    return (
        "<!DOCTYPE html><html><title>Redirecting&hellip;</title>"
        f'<link rel="canonical" href="https://l1br3-io.github.io/dropterm{target}">'
        f'<meta http-equiv="refresh" content="0; url=https://l1br3-io.github.io/dropterm{target}">'
        "</html>"
    )


def build_site(root, routes):
    """Materialize {route: html} as index.html files under root."""
    for route, html in routes.items():
        page = root / route.lstrip("/") / "index.html"
        page.parent.mkdir(parents=True, exist_ok=True)
        page.write_text(html, encoding="utf-8")


def routes_of(inventory):
    return inventory["routes"]


class DocsHomeLinksTests(unittest.TestCase):
    def test_cards_reject_links_outside_the_site_base(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, build = site_check.write_fixture(Path(tmp))
            site = site_check.Site(build, source)
            self.assertEqual([], site_check.check_docs_home(site))
            home = build / "docs" / "index.html"
            html = home.read_text(encoding="utf-8")
            home.write_text(
                html.replace(
                    'class="docs-home-card" href="/dropterm/docs/page/"',
                    'class="docs-home-card" href="/docs/page/"',
                ),
                encoding="utf-8",
            )
            self.assertTrue(site_check.check_docs_home(site))


class ScanTests(unittest.TestCase):
    def test_root_route_is_a_single_slash(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_site(root, {"/": content_page("top")})
            routes = routes_of(site_inventory.scan_site(root))
            self.assertEqual(["/"], sorted(routes))

    def test_content_route_has_its_ids_sorted_and_unique(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            body = (
                "<!doctype html><html><head><title>t</title></head><body>"
                '<div id="zeta">z</div><div id="alpha">a</div><div id="zeta">z</div>'
                "</body></html>"
            )
            build_site(root, {"/docs/one/": body})
            routes = routes_of(site_inventory.scan_site(root))
            self.assertEqual(routes["/docs/one/"]["ids"], ["alpha", "zeta"])
            self.assertEqual(routes["/docs/one/"]["kind"], "content")

    def test_meta_refresh_page_is_a_redirect_with_its_route_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_site(root, {"/one/": stub_page("/docs/one/")})
            routes = routes_of(site_inventory.scan_site(root))
            self.assertEqual(routes["/one/"]["kind"], "redirect")
            self.assertEqual(routes["/one/"]["target"], "/docs/one/")

    def test_scan_is_deterministic(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_site(
                root,
                {
                    "/": content_page("top"),
                    "/docs/one/": content_page("a", "b"),
                    "/one/": stub_page("/docs/one/"),
                },
            )
            self.assertEqual(
                site_inventory.scan_site(root), site_inventory.scan_site(root)
            )
            self.assertEqual(
                list(routes_of(site_inventory.scan_site(root))),
                sorted(routes_of(site_inventory.scan_site(root))),
            )

    def test_non_html_files_are_not_routes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_site(root, {"/": content_page()})
            (root / "llms.txt").write_text("hello", encoding="utf-8")
            (root / "assets").mkdir()
            (root / "assets" / "icon.svg").write_text("<svg/>", encoding="utf-8")
            self.assertEqual(["/"], sorted(routes_of(site_inventory.scan_site(root))))

    def test_a_directory_named_like_an_html_file_is_not_scanned_as_a_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_site(root, {"/docs/one/": content_page("a")})
            # The redirects plugin writes an .html-suffixed stub as a
            # directory holding an index.html.
            build_site(root, {"/research/rec.html/": stub_page("/docs/research/rec/")})
            routes = routes_of(site_inventory.scan_site(root))
            self.assertEqual(["/docs/one/", "/research/rec.html/"], sorted(routes))
            self.assertEqual(routes["/research/rec.html/"]["kind"], "redirect")

    def test_leading_h1_id_is_captured_per_route(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            page = (
                "<!doctype html><html><body>"
                '<article><h1 id="the-title">The title</h1>'
                '<h2 id="section">S</h2></article></body></html>'
            )
            build_site(root, {"/docs/one/": page})
            entry = routes_of(site_inventory.scan_site(root))["/docs/one/"]
            self.assertEqual(entry["h1"], "the-title")
            self.assertEqual(entry["ids"], ["section", "the-title"])

    def test_route_without_an_h1_records_none(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_site(root, {"/one/": stub_page("/docs/one/")})
            entry = routes_of(site_inventory.scan_site(root))["/one/"]
            self.assertIsNone(entry["h1"])


class DiffTests(unittest.TestCase):
    def scan(self, routes):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            build_site(root, routes)
            return site_inventory.scan_site(root)

    def test_identical_builds_diff_clean(self):
        baseline = self.scan(
            {"/docs/one/": content_page("a"), "/one/": stub_page("/docs/one/")}
        )
        candidate = self.scan(
            {"/docs/one/": content_page("a"), "/one/": stub_page("/docs/one/")}
        )
        self.assertEqual([], site_inventory.diff_inventories(baseline, candidate))

    def test_missing_route_is_flagged(self):
        baseline = self.scan(
            {"/docs/one/": content_page("a"), "/docs/two/": content_page("b")}
        )
        candidate = self.scan({"/docs/one/": content_page("a")})
        problems = site_inventory.diff_inventories(baseline, candidate)
        self.assertEqual(1, len(problems))
        self.assertIn("/docs/two/", problems[0])

    def test_dropped_heading_id_is_flagged(self):
        baseline = self.scan({"/docs/one/": content_page("keep", "drop")})
        candidate = self.scan({"/docs/one/": content_page("keep")})
        problems = site_inventory.diff_inventories(baseline, candidate)
        self.assertEqual(1, len(problems))
        self.assertIn("/docs/one/", problems[0])
        self.assertIn("drop", problems[0])

    def test_new_ids_on_a_kept_route_are_not_flagged(self):
        baseline = self.scan({"/docs/one/": content_page("a")})
        candidate = self.scan({"/docs/one/": content_page("a", "new-theme-id")})
        self.assertEqual([], site_inventory.diff_inventories(baseline, candidate))

    def test_content_route_may_become_a_stub_whose_target_resolves_with_the_ids(self):
        baseline = self.scan({"/docs/research/README/": content_page("idx-head")})
        candidate = self.scan(
            {
                "/docs/research/README/": stub_page("/docs/research/"),
                "/docs/research/": content_page("idx-head"),
            }
        )
        self.assertEqual([], site_inventory.diff_inventories(baseline, candidate))

    def test_content_route_become_stub_with_broken_target_is_flagged(self):
        baseline = self.scan({"/docs/research/README/": content_page("idx-head")})
        candidate = self.scan({"/docs/research/README/": stub_page("/docs/research/")})
        problems = site_inventory.diff_inventories(baseline, candidate)
        self.assertEqual(1, len(problems))
        self.assertIn("/docs/research/", problems[0])

    def test_converted_routes_ids_are_checked_at_the_final_target(self):
        baseline = self.scan({"/docs/research/README/": content_page("idx-head")})
        candidate = self.scan(
            {
                "/docs/research/README/": stub_page("/docs/research/"),
                "/docs/research/": content_page("other"),
            }
        )
        problems = site_inventory.diff_inventories(baseline, candidate)
        self.assertEqual(1, len(problems))
        self.assertIn("idx-head", problems[0])

    def test_stub_chain_that_never_reaches_content_is_flagged(self):
        baseline = self.scan({"/one/": stub_page("/docs/one/")})
        candidate = self.scan(
            {"/one/": stub_page("/docs/one/"), "/docs/one/": stub_page("/docs/one/")}
        )
        problems = site_inventory.diff_inventories(baseline, candidate)
        self.assertEqual(1, len(problems))

    def test_broken_stub_target_in_candidate_is_flagged(self):
        baseline = self.scan({"/one/": stub_page("/docs/one/")})
        candidate = self.scan({"/one/": stub_page("/docs/nowhere/")})
        problems = site_inventory.diff_inventories(baseline, candidate)
        self.assertEqual(1, len(problems))

    def test_new_content_route_is_flagged_but_new_stub_is_not(self):
        baseline = self.scan({"/": content_page()})
        candidate = self.scan(
            {"/": content_page(), "/docs/new-page/": content_page("n")}
        )
        problems = site_inventory.diff_inventories(baseline, candidate)
        self.assertEqual(1, len(problems))
        self.assertIn("/docs/new-page/", problems[0])

        candidate2 = self.scan({"/": content_page(), "/new/": stub_page("/")})
        self.assertEqual([], site_inventory.diff_inventories(baseline, candidate2))

    def test_retired_shell_ids_are_exempt(self):
        baseline = self.scan({"/docs/one/": content_page("main-content", "real")})
        candidate = self.scan({"/docs/one/": content_page("real")})
        self.assertEqual([], site_inventory.diff_inventories(baseline, candidate))

    def test_a_leading_h1_id_gone_is_exempt(self):
        # Docusaurus renders the content title without an id (its own
        # site ships the same); the baseline h1 id may vanish.
        baseline = self.scan({"/docs/one/": content_page("the-title", "kept")})
        baseline["routes"]["/docs/one/"]["h1"] = "the-title"
        candidate = self.scan({"/docs/one/": content_page("kept")})
        self.assertEqual([], site_inventory.diff_inventories(baseline, candidate))

    def test_only_the_h1_id_is_exempt_not_other_ids(self):
        baseline = self.scan({"/docs/one/": content_page("the-title", "real")})
        baseline["routes"]["/docs/one/"]["h1"] = "the-title"
        candidate = self.scan({"/docs/one/": content_page()})
        problems = site_inventory.diff_inventories(baseline, candidate)
        self.assertEqual(1, len(problems))
        self.assertIn("real", problems[0])

    def test_an_html_suffixed_stub_may_reappear_as_a_directory(self):
        baseline = self.scan({"/": content_page()})
        baseline["routes"]["/research/rec.html"] = {
            "kind": "redirect",
            "target": "/docs/research/rec/",
            "ids": [],
            "h1": None,
        }
        candidate = self.scan(
            {
                "/": content_page(),
                "/research/rec.html/": stub_page("/docs/research/rec/"),
            }
        )
        self.assertEqual([], site_inventory.diff_inventories(baseline, candidate))

    def test_slash_variant_stub_with_a_changed_target_is_flagged(self):
        baseline = self.scan({"/": content_page()})
        baseline["routes"]["/research/rec.html"] = {
            "kind": "redirect",
            "target": "/docs/research/rec/",
            "ids": [],
            "h1": None,
        }
        candidate = self.scan(
            {
                "/": content_page(),
                "/research/rec.html/": stub_page("/docs/research/elsewhere/"),
            }
        )
        problems = site_inventory.diff_inventories(baseline, candidate)
        self.assertEqual(1, len(problems))

    def test_the_not_found_page_is_not_a_new_content_route(self):
        # Docusaurus emits 404.html; GitHub Pages serves it on both
        # stacks. Jekyll's baseline never had one.
        baseline = self.scan({"/": content_page()})
        candidate = self.scan({"/": content_page()})
        candidate["routes"]["/404.html"] = {
            "kind": "content",
            "ids": ["nf"],
            "h1": None,
        }
        self.assertEqual([], site_inventory.diff_inventories(baseline, candidate))


class CliTests(unittest.TestCase):
    def build(self, root, routes):
        build_site(Path(root), routes)

    def test_diff_exits_zero_silently_on_a_clean_pair(self):
        with tempfile.TemporaryDirectory() as tmp:
            base, cand = Path(tmp) / "b", Path(tmp) / "c"
            self.build(base, {"/docs/one/": content_page("a")})
            self.build(cand, {"/docs/one/": content_page("a")})
            baseline = Path(tmp) / "inv.json"
            baseline.write_text(
                json.dumps(site_inventory.scan_site(base)), encoding="utf-8"
            )
            out = subprocess.run(
                [sys.executable, str(SCRIPT), "diff", str(baseline), str(cand)],
                capture_output=True,
                text=True,
            )
            self.assertEqual(0, out.returncode, out.stdout + out.stderr)
            self.assertEqual("", out.stdout)
            self.assertEqual("", out.stderr)

    def test_diff_exits_one_with_one_line_per_problem(self):
        with tempfile.TemporaryDirectory() as tmp:
            base, cand = Path(tmp) / "b", Path(tmp) / "c"
            self.build(
                base,
                {
                    "/docs/one/": content_page("a", "gone"),
                    "/docs/two/": content_page("b"),
                },
            )
            self.build(cand, {"/docs/one/": content_page("a")})
            baseline = Path(tmp) / "inv.json"
            baseline.write_text(
                json.dumps(site_inventory.scan_site(base)), encoding="utf-8"
            )
            out = subprocess.run(
                [sys.executable, str(SCRIPT), "diff", str(baseline), str(cand)],
                capture_output=True,
                text=True,
            )
            self.assertEqual(1, out.returncode)
            lines = [l for l in out.stdout.splitlines() if l]
            self.assertEqual(2, len(lines))

    def test_scan_prints_the_inventory_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "s"
            self.build(root, {"/docs/one/": content_page("a")})
            out = subprocess.run(
                [sys.executable, str(SCRIPT), "scan", str(root)],
                capture_output=True,
                text=True,
            )
            self.assertEqual(0, out.returncode, out.stderr)
            self.assertEqual(
                routes_of(site_inventory.scan_site(root)),
                routes_of(json.loads(out.stdout)),
            )


if __name__ == "__main__":
    unittest.main()
