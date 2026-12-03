#!/usr/bin/env python3
"""site_check.py — assertions over the built docs site (`just site-check`).

Three subcommands:

  check <build-dir> [--only NAME] [--source DIR]
      Run the named checks (all of them by default) over a Jekyll
      build. Silent on success; on failure prints one block per
      failing check, every line naming the file and the broken value,
      and exits non-zero — the shape `docs-check` uses.

  self-test
      Build a clean and a deliberately broken fixture site for every
      check and require each check to fail its bad fixture and pass
      its clean twin. A check with no fixture entry is itself a
      failure: every assertion must be written against a state that
      fails it (the spec's "the checker proves it can fail").

  text <build-dir>
      Every built page's visible text as one JSON object (path →
      text), for the before/after comparisons the site-parity spec
      pins: the modules must change no words, and the diff against
      the captured baseline must stay empty.

Python standard library only.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import tempfile
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote

# The checker lives in scripts/, the site source in docs/.
DEFAULT_SOURCE = Path(__file__).resolve().parent.parent / "docs"

SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")


class PageParser(HTMLParser):
    """Collects every href/src value and a page's visible text.

    Visible means what a reader sees: everything after <body> except
    script, style, and template content. The extractor is kept
    deterministic and stable on purpose — later site modules diff
    their output against a baseline captured with exactly this code.
    """

    SKIP_TEXT = {"script", "style", "template"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.refs = []
        self.text = []
        self._skip = 0
        self._in_head = False

    def handle_starttag(self, tag, attrs):
        if tag in self.SKIP_TEXT:
            self._skip += 1
        elif tag == "head":
            self._in_head = True
        for name, value in attrs:
            if name in ("href", "src") and value:
                self.refs.append((name, value))

    def handle_startendtag(self, tag, attrs):
        # A self-closing tag opens and closes at once: the refs still
        # count, the skip depth must not.
        for name, value in attrs:
            if name in ("href", "src") and value:
                self.refs.append((name, value))

    def handle_endtag(self, tag):
        if tag in self.SKIP_TEXT and self._skip:
            self._skip -= 1
        elif tag == "head":
            self._in_head = False

    def handle_data(self, data):
        if not self._skip and not self._in_head:
            self.text.append(data)


def parse_page(path: Path) -> PageParser:
    parser = PageParser()
    parser.feed(path.read_text(encoding="utf-8", errors="replace"))
    return parser


class Site:
    """One build directory plus the source tree that produced it."""

    def __init__(self, build: Path, source: Path):
        self.build = build
        self.source = source
        self.baseurl = self._baseurl()
        self._pages = None

    def _baseurl(self) -> str:
        config = self.source / "_config.yml"
        if config.is_file():
            m = re.search(
                r'^baseurl:\s*["\']?([^"\'#\n]+)',
                config.read_text(encoding="utf-8"),
                re.M,
            )
            if m:
                return m.group(1).strip().rstrip("/")
        return ""

    def pages(self):
        """Every built HTML page as (path relative to the build, parser)."""
        if self._pages is None:
            self._pages = [
                (p.relative_to(self.build).as_posix(), parse_page(p))
                for p in sorted(self.build.rglob("*.html"))
            ]
        return self._pages

    def internal_target(self, page_rel: str, url: str):
        """The build file an href/src names, or None when the value is
        not an internal path at all: fragment-only, another origin, a
        protocol-relative form, a data or mailto URI. Off-origin
        subresources are `no-third-party`'s business, not this one's.
        Directory URLs map to their index.html, as a web server would.
        """
        if not url or url.startswith("#") or url.startswith("//"):
            return None
        if SCHEME.match(url):
            return None
        path = unquote(url.split("#", 1)[0].split("?", 1)[0])
        if not path:
            return None
        if path.startswith("/"):
            base = self.baseurl
            if base and (path == base or path.startswith(base + "/")):
                path = path[len(base) :] or "/"
            target = Path(os.path.normpath(self.build / path.lstrip("/")))
        else:
            target = Path(os.path.normpath((self.build / page_rel).parent / path))
        if target.is_dir():
            target = target / "index.html"
        return target


def pretty_url(src_rel: str) -> str:
    """The URL a source page is emitted at under `permalink: pretty`:
    docs/cli.md → /docs/cli/, docs/index.md → /docs/."""
    stem = re.sub(r"\.(md|html)$", "", src_rel)
    stem = re.sub(r"(^|/)index$", r"\1", stem).strip("/")
    return "/" + stem + "/" if stem else "/"


FRONT_MATTER = re.compile(r"\A---\s*\n(.*?)\n---\s*\n", re.S)


def declared_redirects(source: Path):
    """Every source page that declares `redirect_from`, as (path
    relative to the source root, declared paths). The declarations live
    only in the source's front matter — the build carries the stubs,
    not the declarations — so the front matter is read here with a
    parser for exactly the two list shapes the docs use."""

    def front(text):
        m = FRONT_MATTER.match(text)
        return m.group(1) if m else None

    def redirect_paths(front_matter):
        inline = re.search(r"^redirect_from:\s*\[(.*?)\]\s*$", front_matter, re.M)
        if inline:
            return [
                v.strip().strip("\"'") for v in inline.group(1).split(",") if v.strip()
            ]
        paths = []
        in_block = False
        for line in front_matter.splitlines():
            if re.match(r"^redirect_from:\s*$", line):
                in_block = True
            elif in_block:
                m = re.match(r"^\s*-\s+(.+?)\s*$", line)
                if m:
                    paths.append(m.group(1).strip().strip("\"'"))
                elif line.strip():
                    in_block = False
        return paths

    out = []
    for path in sorted(source.rglob("*")):
        if path.suffix not in (".md", ".html") or not path.is_file():
            continue
        # A local `just docs-serve` leaves its build under docs/_site;
        # built pages carry no front matter, but skip it anyway.
        if "_site/" in path.relative_to(source).parts:
            continue
        front_matter = front(path.read_text(encoding="utf-8", errors="replace"))
        if not front_matter:
            continue
        paths = redirect_paths(front_matter)
        if paths:
            out.append((path.relative_to(source).as_posix(), paths))
    return out


def refresh_target(stub: Path):
    """The url= of a stub page's meta refresh, attribute order aside."""
    html = stub.read_text(encoding="utf-8", errors="replace")
    for meta in re.finditer(r"<meta\b[^>]*>", html, re.I):
        tag = meta.group(0)
        if not re.search(r'http-equiv\s*=\s*["\']refresh["\']', tag, re.I):
            continue
        content = re.search(r'content\s*=\s*["\']([^"\']*)["\']', tag, re.I)
        if content:
            m = re.search(r"url=(.+)$", content.group(1), re.I)
            if m:
                return m.group(1).strip()
    return None


CHECKS = {}


def check(name):
    def register(fn):
        CHECKS[name] = fn
        return fn

    return register


@check("internal-links")
def check_internal_links(site: Site):
    """Every internal href and src on every built HTML page resolves to
    a file in the build, after stripping the baseurl and mapping a
    directory URL to its index.html."""
    problems = []
    for rel, page in site.pages():
        for attr, value in page.refs:
            target = site.internal_target(rel, value)
            if target is not None and not target.is_file():
                problems.append(f'{rel}: {attr} "{value}" does not resolve')
    return problems


@check("redirect-stubs")
def check_redirect_stubs(site: Site):
    """Every page that declares `redirect_from` has one stub per
    declared path in the build, each a refresh to that page's own
    pretty URL, and each target present."""
    problems = []
    for src_rel, paths in declared_redirects(site.source):
        canonical = pretty_url(src_rel)
        canonical_file = site.build / canonical.lstrip("/") / "index.html"
        for declared in paths:
            # jekyll-redirect-from emits a directory stub (…/index.html)
            # for an extension-less path and a plain file for one that
            # names .html — the research records use both shapes.
            trimmed = declared.strip("/")
            if trimmed.lower().endswith((".html", ".htm")):
                stub = site.build / trimmed
            else:
                stub = site.build / trimmed / "index.html"
            if not stub.is_file():
                problems.append(f"{src_rel}: no stub for declared path {declared}")
                continue
            target = refresh_target(stub)
            if target is None:
                problems.append(f"{src_rel}: stub {declared} carries no refresh")
                continue
            path = re.sub(r"^[A-Za-z][A-Za-z0-9+.-]*://[^/]*", "", target) or "/"
            base = site.baseurl
            if base and (path == base or path.startswith(base + "/")):
                path = path[len(base) :] or "/"
            if path.rstrip("/") != canonical.rstrip("/"):
                problems.append(
                    f"{src_rel}: stub {declared} refreshes to {target}, not {canonical}"
                )
            elif not canonical_file.is_file():
                problems.append(
                    f"{src_rel}: stub {declared} refreshes to a page missing from the build"
                )
    return problems


# ── Fixtures ──
#
# Each check is written against a state that fails it: MUTATIONS maps
# a check name to the one change that breaks a clean fixture site, so
# `self-test` can prove every check fails bad and passes clean. A new
# check without an entry here fails the self-test loudly.


def write_fixture(root: Path):
    """A minimal but faithful site: a config with the baseurl, one docs
    page declaring a redirect, its stub, and a root page linking it —
    once site-absolute, once relative — plus the image that link uses."""
    source = root / "source"
    build = root / "build"
    (source / "docs").mkdir(parents=True)
    (source / "_config.yml").write_text(
        "title: Fixture\nbaseurl: /dropterm\nurl: https://site.test\n",
        encoding="utf-8",
    )
    (source / "docs/page.md").write_text(
        "---\nredirect_from:\n  - /old/\n---\n\n# Page\n\nBody text.\n",
        encoding="utf-8",
    )
    # The second shape the docs use: an .html source page declaring a
    # .html path, whose stub is a plain file, not a directory.
    (source / "docs/extra.html").write_text(
        "---\nlayout: none\nredirect_from:\n  - /extra.html\n---\n\n"
        "<!doctype html><html><body>extra</body></html>\n",
        encoding="utf-8",
    )
    (build / "assets").mkdir(parents=True)
    (build / "assets/pic.png").write_bytes(b"png")
    (build / "docs/page").mkdir(parents=True)
    (build / "docs/page/index.html").write_text(
        "<!doctype html><html><head><title>t</title></head><body>"
        '<h1>Page</h1><a href="/dropterm/">home</a>'
        '<img src="/dropterm/assets/pic.png" alt="p"></body></html>',
        encoding="utf-8",
    )
    (build / "old").mkdir(parents=True)
    (build / "old/index.html").write_text(
        "<!doctype html><html><head>"
        '<meta http-equiv="refresh" content="0; url=https://site.test/dropterm/docs/page/">'
        '<link rel="canonical" href="https://site.test/dropterm/docs/page/">'
        '</head><body><p>Redirecting to <a href="/dropterm/docs/page/">the page</a>…'
        "</p></body></html>",
        encoding="utf-8",
    )
    (build / "docs/extra").mkdir(parents=True)
    (build / "docs/extra/index.html").write_text(
        "<!doctype html><html><head><title>extra</title></head>"
        "<body>extra</body></html>",
        encoding="utf-8",
    )
    (build / "extra.html").write_text(
        "<!doctype html><html><head>"
        '<meta http-equiv="refresh" content="0; url=https://site.test/dropterm/docs/extra/">'
        "</head><body></body></html>",
        encoding="utf-8",
    )
    (build / "index.html").write_text(
        "<!doctype html><html><head><title>root</title></head><body>"
        '<a href="/dropterm/docs/page/">page</a>'
        '<a href="docs/page/">relative</a></body></html>',
        encoding="utf-8",
    )
    return source, build


MUTATIONS = {
    "internal-links": lambda source, build: (build / "index.html").write_text(
        "<!doctype html><html><head><title>root</title></head><body>"
        '<a href="/dropterm/missing/">broken</a></body></html>',
        encoding="utf-8",
    ),
    "redirect-stubs": lambda source, build: (
        (build / "old" / "index.html").unlink(),
        (build / "extra.html").unlink(),
    ),
}


def run_self_test() -> int:
    missing = sorted(set(CHECKS) - set(MUTATIONS))
    for name in missing:
        print(f"{name}: no fixture entry — a check without one cannot prove it fails")
    failures = bool(missing)
    with tempfile.TemporaryDirectory() as tmp:
        for name in sorted(CHECKS):
            if name not in MUTATIONS:
                continue
            clean_root = Path(tmp) / name / "clean"
            bad_root = Path(tmp) / name / "bad"
            clean_root.mkdir(parents=True)
            bad_root.mkdir(parents=True)
            clean = Site(*write_fixture(clean_root))
            source, build = write_fixture(bad_root)
            MUTATIONS[name](source, build)
            bad = Site(build, source)
            clean_problems = CHECKS[name](clean)
            bad_problems = CHECKS[name](bad)
            if clean_problems or not bad_problems:
                failures = True
                detail = []
                if clean_problems:
                    detail.append(f"clean fixture failed: {clean_problems}")
                if not bad_problems:
                    detail.append("bad fixture passed clean")
                print(f"{name}: UNEXPECTED — {', '.join(detail)}")
            else:
                print(
                    f"{name}: failed the bad fixture ({len(bad_problems)} problem(s)), "
                    "passed the clean twin"
                )
    return 1 if failures else 0


def cmd_check(site: Site, only: str) -> int:
    if only is not None and only not in CHECKS:
        print(
            f"unknown check {only!r} (have: {', '.join(sorted(CHECKS))})",
            file=sys.stderr,
        )
        return 2
    names = [only] if only else sorted(CHECKS)
    failed = False
    blocks = []
    for name in names:
        problems = CHECKS[name](site)
        if problems:
            failed = True
            blocks.append(name + ":")
            blocks.extend("  " + p for p in problems)
    if failed:
        print("\n".join(blocks))
        return 1
    return 0


def cmd_text(site: Site) -> int:
    pages = {rel: " ".join("".join(page.text).split()) for rel, page in site.pages()}
    print(json.dumps(pages, sort_keys=True))
    return 0


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_check = sub.add_parser("check", help="run checks over a build directory")
    p_check.add_argument("build", type=Path)
    p_check.add_argument("--only", help="run one named check")
    p_check.add_argument("--source", type=Path, default=DEFAULT_SOURCE)

    p_self = sub.add_parser("self-test", help="every check fails bad, passes clean")

    p_text = sub.add_parser("text", help="each page's visible text as JSON")
    p_text.add_argument("build", type=Path)
    p_text.add_argument("--source", type=Path, default=DEFAULT_SOURCE)

    args = ap.parse_args(argv)
    if args.cmd == "check":
        return cmd_check(Site(args.build, args.source), args.only)
    if args.cmd == "self-test":
        return run_self_test()
    if args.cmd == "text":
        return cmd_text(Site(args.build, args.source))
    ap.error(f"unknown command {args.cmd!r}")


if __name__ == "__main__":
    sys.exit(main())
