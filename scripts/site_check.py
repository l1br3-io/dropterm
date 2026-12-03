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
import hashlib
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

# The fonts (SS2): one directory in the build, the four files the fetch
# script writes, their two licences, and the ruling-11 budget.
FONT_DIR = "docs/assets/fonts"
FONT_BUDGET = 300 * 1024


class PageParser(HTMLParser):
    """Collects every href/src value with its tag, each <style> block,
    and a page's visible text.

    Visible means what a reader sees: everything after <body> except
    script and template content. The extractor is kept deterministic
    and stable on purpose — later site modules diff their output
    against a baseline captured with exactly this code.
    """

    SKIP_TEXT = {"script", "template"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.refs = []  # (tag, rel, attribute, value)
        self.styles = []  # <style> block text, for the CSS assertions
        self.text = []
        self._stack = []
        self._in_head = False

    def handle_starttag(self, tag, attrs):
        self._stack.append(tag)
        if tag == "head":
            self._in_head = True
        rel = dict(attrs).get("rel", "")
        for name, value in attrs:
            if name in ("href", "src") and value:
                self.refs.append((tag, rel, name, value))

    def handle_startendtag(self, tag, attrs):
        # A self-closing tag opens and closes at once: the refs still
        # count, the stack must not.
        rel = dict(attrs).get("rel", "")
        for name, value in attrs:
            if name in ("href", "src") and value:
                self.refs.append((tag, rel, name, value))

    def handle_endtag(self, tag):
        if tag == "head":
            self._in_head = False
        # Pop to the matching open tag, tolerating the implied ends
        # HTML parsing allows (<li>, <p>).
        while self._stack:
            if self._stack.pop() == tag:
                break

    def handle_data(self, data):
        if "style" in self._stack:
            self.styles.append(data)
            return
        if self._in_head or any(t in self.SKIP_TEXT for t in self._stack):
            return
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
        for tag, _rel, attr, value in page.refs:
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


def fonts_manifest(site: Site):
    """The (name, sha256) pairs FONTS.sha256 records. Only the checksum
    lines are pairs; every # line is the provenance metadata
    sha256sum skips, so the parser may ignore it."""
    path = site.source / FONT_DIR / "FONTS.sha256"
    entries = []
    if path.is_file():
        for line in path.read_text(encoding="utf-8").splitlines():
            m = re.match(r"^([0-9a-f]{64})  (.+)$", line)
            if m:
                entries.append((m.group(2), m.group(1)))
    return entries


@check("fonts-present")
def check_fonts_present(site: Site):
    """Every file FONTS.sha256 names is in the build's font directory."""
    problems = []
    for name, _ in fonts_manifest(site):
        if not (site.build / FONT_DIR / name).is_file():
            problems.append(f"{FONT_DIR}: build is missing {name}")
    return problems


@check("fonts-checksums")
def check_fonts_checksums(site: Site):
    """Every built font file matches the hash FONTS.sha256 recorded: a
    changed byte in either place is a failure."""
    problems = []
    for name, digest in fonts_manifest(site):
        path = site.build / FONT_DIR / name
        if not path.is_file():
            continue  # absence is fonts-present's finding, not this one's
        if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
            problems.append(f"{FONT_DIR}/{name}: sha256 does not match FONTS.sha256")
    return problems


@check("fonts-licences")
def check_fonts_licences(site: Site):
    """Each family's OFL licence sits beside its files in the build —
    the fonts ship with their licence (SPEC.md standing boundary)."""
    problems = []
    for name in ("OFL-Inter.txt", "OFL-JetBrainsMono.txt"):
        if not (site.build / FONT_DIR / name).is_file():
            problems.append(f"{FONT_DIR}: build is missing the licence {name}")
    return problems


@check("fonts-budget")
def check_fonts_budget(site: Site):
    """The font files together stay at or under the 300 KB budget
    (ruling 11)."""
    total = sum(path.stat().st_size for path in (site.build / FONT_DIR).glob("*.woff2"))
    if total > FONT_BUDGET:
        return [
            f"{FONT_DIR}: the fonts total {total} bytes, over the {FONT_BUDGET}-byte budget"
        ]
    return []


def _off_origin(value: str) -> bool:
    """An off-origin reference: http(s)://… or the //host form."""
    v = value.strip()
    if v.startswith("//"):
        return True
    m = SCHEME.match(v)
    return bool(m and m.group(0).lower() in ("http:", "https:"))


CSS_URL = re.compile(
    r"url\(\s*['\"]?([^'\")]+)|@import\s+(?:url\(\s*)?['\"]?([^'\");]+)", re.I
)


@check("no-third-party")
def check_no_third_party(site: Site):
    """No built page points a subresource off-origin: a src, a <link>
    href, a CSS url() or @import — in a page's <style> blocks or in a
    built .css file — or the //host form. Plain <a href> navigations
    to other sites are allowed (SPEC-site-shell standing boundary:
    self-host everything)."""
    problems = []
    for rel, page in site.pages():
        for tag, link_rel, attr, value in page.refs:
            # <a href> is a navigation the visitor follows, not a
            # resource the page pulls; rel="canonical" is crawler
            # metadata nothing is fetched for (every redirect stub
            # carries one, absolute, from jekyll-redirect-from).
            # Everything else with an href/src is a subresource.
            if (tag == "a" and attr == "href") or (
                tag == "link" and "canonical" in link_rel.lower()
            ):
                continue
            if _off_origin(value):
                problems.append(f'{rel}: off-origin {attr} on <{tag}> "{value}"')
        for css in page.styles:
            for m in CSS_URL.finditer(css):
                value = (m.group(1) or m.group(2)).strip()
                if _off_origin(value):
                    problems.append(f'{rel}: off-origin CSS url "{value}"')
    for css_path in sorted(site.build.rglob("*.css")):
        rel = css_path.relative_to(site.build).as_posix()
        for m in CSS_URL.finditer(
            css_path.read_text(encoding="utf-8", errors="replace")
        ):
            value = (m.group(1) or m.group(2)).strip()
            if _off_origin(value):
                problems.append(f'{rel}: off-origin CSS url "{value}"')
    return problems


FONT_FACE = re.compile(r"@font-face\s*\{([^}]*)\}", re.I | re.S)


@check("font-face-resolves")
def check_font_face_resolves(site: Site):
    """Every @font-face source in the built CSS resolves to a file in
    the build, relative to the stylesheet that names it (a browser's
    rule, so relative urls need no baseurl); both families are
    declared, each with font-display: swap."""
    problems = []
    families = {}
    for css_path in sorted(site.build.rglob("*.css")):
        rel = css_path.relative_to(site.build).as_posix()
        css = css_path.read_text(encoding="utf-8", errors="replace")
        for block in FONT_FACE.finditer(css):
            body = block.group(1)
            family_m = re.search(r'font-family\s*:\s*["\']?([^"\';]+)', body, re.I)
            display_m = re.search(r"font-display\s*:\s*([^;\s]+)", body, re.I)
            src_m = re.search(r'src\s*:[^;]*?url\(\s*["\']?([^"\')]+)', body, re.I)
            family = family_m.group(1).strip() if family_m else "?"
            families.setdefault(family, []).append(
                display_m.group(1).strip() if display_m else None
            )
            if not src_m:
                problems.append(f"{rel}: @font-face for {family} has no url() source")
                continue
            target = src_m.group(1).strip()
            if target.startswith("data:"):
                continue
            if target.startswith("/"):
                base = site.baseurl
                if base and (target == base or target.startswith(base + "/")):
                    target = target[len(base) :] or "/"
                resolved = Path(os.path.normpath(site.build / target.lstrip("/")))
            else:
                resolved = Path(os.path.normpath(css_path.parent / target))
            if not resolved.is_file():
                problems.append(
                    f'{rel}: @font-face source "{target}" ({family}) does not resolve'
                )
    for family, displays in sorted(families.items()):
        if any(display is None for display in displays):
            problems.append(f"@font-face for {family} lacks font-display: swap")
    for family in ("Inter", "JetBrains Mono"):
        if family not in families:
            problems.append(f"no @font-face declares the family {family}")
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
        '<link rel="stylesheet" href="/dropterm/docs/assets/site.css">'
        '<a href="/dropterm/docs/page/">page</a>'
        '<a href="https://github.com/l1br3-io/dropterm">GitHub</a>'
        '<a href="docs/page/">relative</a></body></html>',
        encoding="utf-8",
    )
    # The stylesheet (SS3): both families declared with resolvable
    # sources and font-display: swap — the state font-face-resolves
    # demands; the fonts themselves were written above.
    (build / "docs" / "assets").mkdir(parents=True)
    (build / "docs" / "assets" / "site.css").write_text(
        "@font-face {\n"
        '  font-family: "Inter";\n'
        '  src: url("fonts/Inter.woff2") format("woff2");\n'
        "  font-display: swap;\n"
        "}\n"
        "@font-face {\n"
        '  font-family: "JetBrains Mono";\n'
        '  src: url("fonts/JetBrainsMono-Regular.woff2") format("woff2");\n'
        "  font-display: swap;\n"
        "}\n",
        encoding="utf-8",
    )
    # The font bundle (SS2): the source carries fonts + licences +
    # FONTS.sha256, Jekyll copies them into the build. The blobs are
    # fakes with real hashes — the checks read bytes, not fonts. The
    # source path mirrors the real tree, whose source root is docs/
    # and whose fonts sit at docs/docs/assets/fonts: here, that is
    # <source>/docs/assets/fonts — the same path fonts_manifest reads.
    fonts_dir = source / "docs" / "assets" / "fonts"
    fonts_dir.mkdir(parents=True)
    built_fonts = build / "docs" / "assets" / "fonts"
    built_fonts.mkdir(parents=True)
    blobs = {
        "Inter.woff2": b"inter-font-blob",
        "JetBrainsMono-Regular.woff2": b"jbmono-regular-blob",
        "JetBrainsMono-Medium.woff2": b"jbmono-medium-blob",
        "JetBrainsMono-Bold.woff2": b"jbmono-bold-blob",
        "OFL-Inter.txt": b"inter licence text",
        "OFL-JetBrainsMono.txt": b"jbmono licence text",
    }
    manifest = ["# fixture provenance"]
    for name, blob in blobs.items():
        (fonts_dir / name).write_bytes(blob)
        (built_fonts / name).write_bytes(blob)
        manifest.append(hashlib.sha256(blob).hexdigest() + "  " + name)
    (fonts_dir / "FONTS.sha256").write_text(
        "\n".join(manifest) + "\n", encoding="utf-8"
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
    "fonts-present": lambda source, build: (
        build / "docs" / "assets" / "fonts" / "Inter.woff2"
    ).unlink(),
    "fonts-checksums": lambda source, build: (
        build / "docs" / "assets" / "fonts" / "JetBrainsMono-Bold.woff2"
    ).write_bytes(b"tampered"),
    "fonts-licences": lambda source, build: (
        build / "docs" / "assets" / "fonts" / "OFL-Inter.txt"
    ).unlink(),
    "fonts-budget": lambda source, build: (
        build / "docs" / "assets" / "fonts" / "Inter.woff2"
    ).write_bytes(b"x" * (301 * 1024)),
    "no-third-party": lambda source, build: (build / "index.html").write_text(
        "<!doctype html><html><head><title>root</title></head><body>"
        '<link rel="stylesheet" href="https://fonts.google.example/css?family=Inter">'
        '<a href="/dropterm/docs/page/">page</a></body></html>',
        encoding="utf-8",
    ),
    "font-face-resolves": lambda source, build: (
        build / "docs" / "assets" / "site.css"
    ).write_text(
        "@font-face {\n"
        '  font-family: "Inter";\n'
        '  src: url("fonts/Missing.woff2") format("woff2");\n'
        "  font-display: swap;\n"
        "}\n",
        encoding="utf-8",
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
            clean_source, clean_build = write_fixture(clean_root)
            clean = Site(clean_build, clean_source)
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
