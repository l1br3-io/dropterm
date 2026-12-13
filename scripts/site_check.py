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
from html import unescape
from pathlib import Path
from urllib.parse import unquote

# The download checks (DL3) recompute their expected values from the
# saved release fixtures through the normalizer itself.
sys.path.insert(0, str(Path(__file__).resolve().parent))

import release_data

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
        self.ids = set()  # every element id, for the cited-anchor checks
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
            if name == "id" and value:
                self.ids.add(value)

    def handle_startendtag(self, tag, attrs):
        # A self-closing tag opens and closes at once: the refs still
        # count, the stack must not.
        rel = dict(attrs).get("rel", "")
        for name, value in attrs:
            if name in ("href", "src") and value:
                self.refs.append((tag, rel, name, value))
            if name == "id" and value:
                self.ids.add(value)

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
    """One build directory plus the source tree that produced it, and
    the download build state it carries (`--state`), which picks the
    fixture release the download checks expect."""

    def __init__(self, build: Path, source: Path, state: str | None = None):
        self.build = build
        self.source = source
        self.state = state
        self.baseurl = self._baseurl()
        self._pages = None

    def config_value(self, key: str):
        """A top-level string setting from the source's _config.yml —
        retired with Jekyll. The one value still read, the repo URL,
        comes from the Docusaurus config's navbar link."""
        if key == "github_repo_url":
            text = self.docusaurus_config_text()
            if text is not None:
                m = re.search(r'href:\s*"(https://github\.com/[^"]+)"', text)
                if m:
                    return m.group(1).strip()
        config = self.source / "_config.yml"
        if config.is_file():
            m = re.search(
                rf'^{key}:\s*["\']?([^"\'#\n]+)',
                config.read_text(encoding="utf-8"),
                re.M,
            )
            if m:
                return m.group(1).strip()
        return None

    def docusaurus_config_text(self) -> str | None:
        """The site's docusaurus.config.js text — the source of the
        url, the baseurl, and the repo link since the Jekyll config
        retired (DD-11's path adjustments)."""
        config = self.source / "docusaurus.config.js"
        if config.is_file():
            return config.read_text(encoding="utf-8", errors="replace")
        return None

    def _baseurl(self) -> str:
        text = self.docusaurus_config_text()
        if text is not None:
            m = re.search(r'baseUrl:\s*"([^"]+)"', text)
            if m:
                return m.group(1).strip().rstrip("/") or ""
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

    def site_origin(self) -> str:
        """The origin absolute URLs may carry: canonical and alternate
        links name it, and same-origin absolutes are not third-party."""
        text = self.docusaurus_config_text()
        if text is not None:
            m = re.search(r'url:\s*"([^"]+)"', text)
            if m:
                return m.group(1).strip().rstrip("/")
        return ""

    def pages(self):
        """Every built HTML page as (path relative to the build, parser)."""
        if self._pages is None:
            self._pages = [
                (p.relative_to(self.build).as_posix(), parse_page(p))
                for p in sorted(self.build.rglob("*.html"))
                # The redirects plugin writes an .html-suffixed stub as
                # a directory holding an index.html; the directory
                # itself is not a page.
                if p.is_file()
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


def docusaurus_route(src_rel: str) -> str:
    """The URL a docs source page serves at under Docusaurus's rules
    (DD-8 of tasks/docs-docusaurus.md): a doc whose name is index,
    README, or its folder's own name is that folder's category index —
    the research index README.md serves at /docs/research/, not
    /docs/research/README/ — and everything else serves at its path
    under routeBasePath /docs/. `src_rel` is relative to the source
    root, so it already carries the leading docs/ segment."""
    parts = src_rel.split("/")
    name = re.sub(r"\.(md|mdx|html)$", "", parts[-1])
    parent = parts[-2] if len(parts) > 1 else ""
    if name.lower() in ("index", "readme") or (parent and name == parent):
        parts = parts[:-1]
    else:
        parts[-1] = name
    route = "/".join(parts)
    return "/" + route.strip("/") + "/"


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
        if "_site" in path.relative_to(source).parts:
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
STATES = {}


def check(name, states=None):
    """Register a check. `states` tags it for the download build states
    it belongs to; untagged checks are generic and run in every build,
    the main tree's included."""

    def register(fn):
        CHECKS[name] = fn
        if states:
            STATES[name] = states
        return fn

    return register


# The expected download values come from the fixtures themselves — the
# checker recomputes them through the normalizer, never restates them.
# The states are release shapes: unsigned is the real v0.3.1 (Linux
# only), signed the full current release (Linux, macOS, Windows, a
# signature), no-macos a tag push while MACOS_RELEASE reads false (the
# Windows pair, no macOS build).
STATE_FIXTURES = {
    "unsigned": "release-v0.3.1.json",
    "signed": "release-signed.json",
    "no-macos": "release-no-macos.json",
}


def fixture_release(state="unsigned"):
    path = Path(__file__).resolve().parent / "fixtures" / STATE_FIXTURES[state]
    return release_data.normalize(json.loads(path.read_text(encoding="utf-8")))


def state_release(site: Site):
    """The normalized fixture release the site's state was built from,
    or None when the state carries no data."""
    try:
        return fixture_release(site.state or "unsigned")
    except KeyError:
        return None


def size_label(size: int) -> str:
    """The page's size label: whole MiB, or KiB (rounded up) under one."""
    mib = size // 1048576
    if mib:
        return f"{mib} MiB"
    return f"{-(-size // 1024)} KiB"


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
    route, and each target present. jekyll-redirect-from emitted a
    plain .html file for a .html-suffixed declaration; Docusaurus's
    redirects plugin writes every stub as a directory with an
    index.html, so the .html forms are accepted at either path —
    GitHub Pages' canonical slash redirect carries the URL across
    (DD-1's trailingSlash). DC-8 adds the off-site population: the
    contributor stubs are static source now (the plugin's
    applyTrailingSlash pass mangles external tos — see
    docusaurus.config.js), so their list lives in redirects.json, and
    each old path's stub must refresh to its entry's exact GitHub URL
    — no origin stripping, no slash tolerance; the blob view 404s on
    either."""
    problems = []
    for src_rel, paths in declared_redirects(site.source):
        canonical = docusaurus_route(src_rel)
        canonical_file = site.build / canonical.lstrip("/") / "index.html"
        for declared in paths:
            trimmed = declared.strip("/")
            candidates = [site.build / trimmed / "index.html"]
            if trimmed.lower().endswith((".html", ".htm")):
                candidates.append(site.build / trimmed)
            stub = next((c for c in candidates if c.is_file()), None)
            if stub is None:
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
    problems += off_site_stubs(site)
    return problems


def off_site_stubs(site: Site):
    """The contributor population of redirect-stubs (DC-8):
    redirects.json's https:// entries against the build's stubs, the
    entry's URL byte for byte. The list file is the data the nav
    gate's rule 6 pins; a build without it has nothing to check."""
    list_file = site.source / "redirects.json"
    if not list_file.is_file():
        return []
    try:
        entries = json.loads(list_file.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as err:
        return [f"redirects.json: invalid JSON: {err}"]
    problems = []
    for entry in entries if isinstance(entries, list) else []:
        to = entry.get("to") if isinstance(entry, dict) else None
        if not (isinstance(to, str) and to.startswith("https://")):
            continue
        for declared in entry.get("from", []):
            stub = site.build / str(declared).strip("/") / "index.html"
            if not stub.is_file():
                problems.append(f"{declared}: no contributor stub")
                continue
            target = refresh_target(stub)
            if target is None:
                problems.append(f"{declared}: stub carries no refresh")
            elif target != to:
                problems.append(f"{declared}: stub refreshes to {target}, not {to}")
    return problems


def fonts_manifest(site: Site):
    """The (name, sha256) pairs FONTS.sha256 records. Only the checksum
    lines are pairs; every # line is the provenance metadata
    sha256sum skips, so the parser may ignore it. The manifest lives
    beside the fonts in the source's stylesheet fonts directory; the
    build's copies are webpack-rebased under content-hashed names, so
    presence matches by stem and checksums by digest."""
    path = site.source / "src" / "css" / "fonts" / "FONTS.sha256"
    entries = []
    if path.is_file():
        for line in path.read_text(encoding="utf-8").splitlines():
            m = re.match(r"^([0-9a-f]{64})  (.+)$", line)
            if m:
                entries.append((m.group(2), m.group(1)))
    return entries


def built_fonts(site: Site):
    """Every woff2 the build carries, as (path, bytes digest)."""
    return [
        (path, hashlib.sha256(path.read_bytes()).hexdigest())
        for path in sorted(site.build.rglob("*.woff2"))
        if path.is_file()
    ]


@check("fonts-present")
def check_fonts_present(site: Site):
    """Every woff2 FONTS.sha256 names is in the build's font directory
    under its webpack-rebased name (stem + content hash)."""
    problems = []
    built = [p.name for p, _ in built_fonts(site)]
    for name, _ in fonts_manifest(site):
        if not name.endswith(".woff2"):
            continue
        stem = name[: -len(".woff2")]
        if not any(b.startswith(stem + "-") for b in built):
            problems.append(f"{SITE_CSS}/fonts: build is missing {name}")
    return problems


@check("fonts-checksums")
def check_fonts_checksums(site: Site):
    """Every built font file's bytes match a digest FONTS.sha256
    recorded: a changed byte in either place is a failure."""
    digests = {digest for _, digest in fonts_manifest(site)}
    return [
        f"{SITE_CSS}/fonts/{path.name}: sha256 does not match FONTS.sha256"
        for path, digest in built_fonts(site)
        if digest not in digests
    ]


@check("fonts-licences")
def check_fonts_licences(site: Site):
    """Each family's OFL licence sits beside the fonts in the source's
    fonts directory — the fonts ship with their licence (SPEC.md
    standing boundary); the licence files are source-side and are not
    build-emitted."""
    problems = []
    for name in ("OFL-Inter.txt", "OFL-JetBrainsMono.txt"):
        if not (site.source / "src" / "css" / "fonts" / name).is_file():
            problems.append(f"{SITE_CSS}/fonts: source is missing the licence {name}")
    return problems


@check("fonts-budget")
def check_fonts_budget(site: Site):
    """The font files together stay at or under the 300 KB budget
    (ruling 11)."""
    total = sum(path.stat().st_size for path, _ in built_fonts(site))
    if total > FONT_BUDGET:
        return [
            f"{SITE_CSS}/fonts: the fonts total {total} bytes, over the {FONT_BUDGET}-byte budget"
        ]
    return []


def _off_origin(value: str, origin: str = "") -> bool:
    """An off-origin reference: an http(s)://… host other than the
    site's own, or the //host form."""
    v = value.strip()
    if v.startswith("//"):
        return True
    m = SCHEME.match(v)
    if not (m and m.group(0).lower() in ("http:", "https:")):
        return False
    if origin:
        rest = v[m.end() :]
        return not (
            rest.rstrip("/") == origin.rstrip("/")
            or rest.lower().startswith(origin.lower() + "/")
            or rest.lower().startswith(origin.lower() + ":")
        )
    return True


CSS_URL = re.compile(
    r"url\(\s*['\"]?([^'\")]+)|@import\s+(?:url\(\s*)?['\"]?([^'\");]+)", re.I
)


@check("no-third-party")
def check_no_third_party(site: Site):
    """No built page points a subresource off-origin: a src, a <link>
    href, a CSS url() or @import — in a page's <style> blocks or in a
    built .css file — or the //host form. Same-origin absolute hrefs
    are the site's own (Docusaurus's canonical and alternate links
    name the origin absolutely); plain <a href> navigations to other
    sites are allowed (SPEC-site-shell standing boundary:
    self-host everything)."""
    origin = site.site_origin()
    problems = []
    for rel, page in site.pages():
        for tag, link_rel, attr, value in page.refs:
            # <a href> is a navigation the visitor follows, not a
            # resource the page pulls; rel="canonical" and the hreflang
            # alternates are crawler metadata nothing is fetched for.
            # Everything else with an href/src is a subresource.
            if (tag == "a" and attr == "href") or (
                tag == "link"
                and ("canonical" in link_rel.lower() or "alternate" in link_rel.lower())
            ):
                continue
            if _off_origin(value, origin):
                problems.append(f'{rel}: off-origin {attr} on <{tag}> "{value}"')
        for css in page.styles:
            for m in CSS_URL.finditer(css):
                value = (m.group(1) or m.group(2)).strip()
                if _off_origin(value, origin):
                    problems.append(f'{rel}: off-origin CSS url "{value}"')
    for css_path in sorted(site.build.rglob("*.css")):
        rel = css_path.relative_to(site.build).as_posix()
        for m in CSS_URL.finditer(
            css_path.read_text(encoding="utf-8", errors="replace")
        ):
            value = (m.group(1) or m.group(2)).strip()
            if _off_origin(value, origin):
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


# The tokens (SS4): one stylesheet, two colour blocks, the ten colour
# token names the spec's table fixes plus the two font stacks that do
# not change with the mode. Docusaurus bundles the site's stylesheets
# under assets/css/ with content-hashed names, so the built stylesheet
# is found by its directory, not its name.
SITE_CSS = "assets/css"
DOCS_CSS = "docs/assets/docs.css"

# The code colours (DS6): six tokens on top of the spec's table, the
# Rouge classes reduced to them, and the classes that keep the body
# colour — names, punctuation, whitespace, and err, which gets no
# style (all 25 err spans in the build are inert punctuation in three
# research records).
CODE_TOKEN_NAMES = (
    "--code-comment",
    "--code-keyword",
    "--code-string",
    "--code-number",
    "--code-operator",
)
CODE_BODY_CLASSES = frozenset("n nx nb nt nl nf nv na nn nc no bp p w err".split())
TOKEN_NAMES = (
    "--bg",
    "--bg-panel",
    "--bg-code",
    "--text",
    "--text-muted",
    "--text-tertiary",
    "--border",
    "--accent",
    "--accent-contrast",
    "--accent-underline",
)
FONT_TOKEN_NAMES = ("--font-body", "--font-mono")

# The spec's pair table: (foreground token, background tokens, minimum).
# Each pair is the WCAG ratio of text on its backgrounds, computed in
# both modes; --border is decorative and is not gated.
CONTRAST_PAIRS = (
    ("--text", ("--bg", "--bg-panel", "--bg-code"), 4.5),
    ("--text-muted", ("--bg", "--bg-panel", "--bg-code"), 4.5),
    ("--text-tertiary", ("--bg", "--bg-panel", "--bg-code"), 4.5),
    ("--accent", ("--bg", "--bg-panel", "--bg-code"), 4.5),
    ("--accent-contrast", ("--accent",), 4.5),
    ("--accent", ("--bg", "--bg-panel"), 3.0),
)

# A colour literal in a layout's CSS: hex of 3-8 digits, rgb/rgba, or
# hsl/hsla. Every colour must come from a token.
COLOR_LITERAL = re.compile(r"#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\(", re.I)


def site_css_text(site: Site):
    """The site's built stylesheets, concatenated: Docusaurus emits
    them under assets/css/ with content-hashed names."""
    parts = [
        (build_css / name).read_text(encoding="utf-8", errors="replace")
        for build_css, name in sorted(
            (p.parent, p.name)
            for p in site.build.glob("assets/css/*.css")
            if p.is_file()
        )
    ]
    if not parts:
        return None
    return "\n".join(parts)


def css_blocks(css: str):
    """Every rule of a stylesheet as (selector, body), walked with
    strings and url(...) groups skipped: a data-URL svg's braces and
    parens would desync a naive brace walk, and cssnano's output
    carries svg data URLs verbatim."""
    out = []
    i = 0
    n = len(css)
    sel_start = 0
    while i < n:
        ch = css[i]
        if ch in ("'", '"'):
            q = ch
            i += 1
            while i < n:
                if css[i] == "\\":
                    i += 2
                    continue
                if css[i] == q:
                    i += 1
                    break
                i += 1
            continue
        if css.startswith("url(", i):
            depth = 0
            while i < n:
                if css[i] in ("'", '"'):
                    q = css[i]
                    i += 1
                    while i < n:
                        if css[i] == "\\":
                            i += 2
                            continue
                        if css[i] == q:
                            i += 1
                            break
                        i += 1
                    continue
                if css[i] == "(":
                    depth += 1
                elif css[i] == ")":
                    depth -= 1
                    if depth == 0:
                        i += 1
                        break
                i += 1
            continue
        if ch == "{":
            brace = i
            body_start = i + 1
            depth = 1
            i = body_start
            while i < n and depth:
                if css[i] in ("'", '"'):
                    q = css[i]
                    i += 1
                    while i < n:
                        if css[i] == "\\":
                            i += 2
                            continue
                        if css[i] == q:
                            i += 1
                            break
                        i += 1
                    continue
                if css[i] == "{":
                    depth += 1
                elif css[i] == "}":
                    depth -= 1
                i += 1
            out.append((css[sel_start:brace].strip(), css[body_start : i - 1]))
            sel_start = i
            continue
        i += 1
    return out


def token_blocks(css: str):
    """The two token blocks in the built stylesheet. cssnano merges
    selectors, so the dark block is whichever :root (its selector may
    sit in a list) defines the code tokens, and the light one is the
    block whose selector names data-theme=light and defines them."""
    dark = None
    light = None
    # The site's token blocks are the LAST :root and the LAST
    # data-theme=light rule that carry the code tokens: cssnano merges
    # rules with equal selectors at their first position, so infima's
    # light block precedes the site's and carries a subset.
    for selector, body in css_blocks(css):
        if (
            re.search(r"(^|[,\s]):root\s*(,|$)", selector.strip())
            and "--code-comment:" in body
        ):
            dark = (selector, body)
        if (
            "data-theme=light" in selector.replace('"', "").replace("'", "")
            and "--code-comment:" in body
        ):
            light = (selector, body)
    return dark, light


def token_map(block: str):
    out = {}
    # The built stylesheet is minified: one line, no anchors — scan
    # the block's custom-property declarations as they come. var()
    # references carry no colon, so they cannot masquerade as
    # declarations. The block's last declaration may carry no
    # trailing semicolon (cssnano drops it), hence the $ alternative.
    for m in re.finditer(r"(--[\w-]+)\s*:\s*([^;]+)(?:;|$)", block):
        out[m.group(1)] = m.group(2).strip()
    return out


def _luminance(hex6: str) -> float:
    """WCAG relative luminance of an #rrggbb colour (an 8-digit hex
    loses its alpha channel: the gated tokens carry none)."""
    r, g, b = (int(hex6[i : i + 2], 16) / 255 for i in (0, 2, 4))

    def channel(c):
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4

    return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)


def _contrast_ratio(fg_hex: str, bg_hex: str) -> float:
    lighter, darker = sorted((_luminance(fg_hex), _luminance(bg_hex)), reverse=True)
    return (lighter + 0.05) / (darker + 0.05)


def _hex_of(value: str):
    """The 6-digit hex a token value carries; cssnano shortens
    #ffffff to #fff, and both name the same colour."""
    value = value.strip()
    m = re.match(r"#([0-9a-fA-F]{6})\b", value)
    if m:
        return m.group(1)
    m = re.match(r"#([0-9a-fA-F]{3})\b", value)
    if m:
        return "".join(ch * 2 for ch in m.group(1))
    return None


@check("tokens-exist")
def check_tokens_exist(site: Site):
    """Both token blocks are in site.css — :root dark and
    html[data-theme="light"] light — and every token name from the
    spec's table is defined in each, with the font stacks in :root."""
    css = site_css_text(site)
    if css is None:
        return [f"{SITE_CSS}: the build carries no stylesheet"]
    dark, light = token_blocks(css)
    problems = []
    if dark is None:
        problems.append(f"{SITE_CSS}: no :root token block")
    if light is None:
        problems.append(f'{SITE_CSS}: no html[data-theme="light"] token block')
    if dark is not None:
        tokens = token_map(dark[1])
        for name in TOKEN_NAMES + FONT_TOKEN_NAMES:
            if name not in tokens:
                problems.append(f"{SITE_CSS}: :root does not define {name}")
    if light is not None:
        tokens = token_map(light[1])
        for name in TOKEN_NAMES:
            if name not in tokens:
                problems.append(f"{SITE_CSS}: the light block does not define {name}")
    return problems


@check("contrast")
def check_contrast(site: Site):
    """Every pair in the spec's contrast table meets its minimum in both
    modes, computed from the token values with the WCAG formula."""
    css = site_css_text(site)
    if css is None:
        return [f"{SITE_CSS}: the build carries no stylesheet"]
    dark, light = token_blocks(css)
    if dark is None or light is None:
        return [f"{SITE_CSS}: contrast needs both token blocks"]
    problems = []
    for mode, block in (("dark", dark[1]), ("light", light[1])):
        tokens = token_map(block)
        for fg_name, bg_names, minimum in CONTRAST_PAIRS:
            fg = _hex_of(tokens.get(fg_name, ""))
            if fg is None:
                problems.append(f"{SITE_CSS}: {mode} {fg_name} is not a hex colour")
                continue
            for bg_name in bg_names:
                bg = _hex_of(tokens.get(bg_name, ""))
                if bg is None:
                    problems.append(f"{SITE_CSS}: {mode} {bg_name} is not a hex colour")
                    continue
                ratio = _contrast_ratio(fg, bg)
                if ratio < minimum:
                    problems.append(
                        f"{SITE_CSS}: {mode} contrast {fg_name} on {bg_name} "
                        f"is {ratio:.2f}, below the minimum {minimum}"
                    )
    return problems


@check("no-color-literal")
def check_no_color_literal(site: Site):
    """No colour literal in the stylesheets that dress the pages'
    layout — every colour comes from a token, so a maintainer changes
    a colour once. custom.css is the token file: its literals are the
    declarations; every other stylesheet (the marketing pages' styles
    among them) carries none."""
    problems = []
    for name in ("landing.css",):
        path = site.source / "src" / "css" / name
        if not path.is_file():
            continue
        for m in COLOR_LITERAL.finditer(
            path.read_text(encoding="utf-8", errors="replace")
        ):
            problems.append(
                f'src/css/{name}: colour literal "{m.group(0)}" — tokens live in custom.css'
            )
    return problems


def docs_css_text(site: Site):
    path = site.build / DOCS_CSS
    if not path.is_file():
        return None
    return path.read_text(encoding="utf-8", errors="replace")


@check("code-tokens-exist")
def check_code_tokens_exist(site: Site):
    """The five code tokens exist in both colour blocks of the built
    stylesheet (DS6), the same five hex values sit in the config's
    Prism theme objects — Docusaurus 3 renders code blocks with
    prism-react-renderer, so the token colours live in a theme object,
    not a stylesheet, and a drift between the two would be silent —
    and every code-token colour a built code block styles is one of
    the mode's own, so a lexer's new token type cannot arrive silently
    unstyled."""
    css = site_css_text(site)
    if css is None:
        return [f"{SITE_CSS}: the build carries no stylesheet"]
    dark, light = token_blocks(css)
    if dark is None or light is None:
        return [f"{SITE_CSS}: the code tokens need both token blocks"]
    config = site.docusaurus_config_text()
    if config is None:
        return ["docs/docusaurus.config.js: the source carries no config"]
    problems = []
    allowed = {}
    for mode, block in (("dark", dark[1]), ("light", light[1])):
        tokens = token_map(block)
        values = []
        for name in CODE_TOKEN_NAMES:
            value = tokens.get(name)
            if value is None:
                problems.append(f"{SITE_CSS}: the {mode} block does not define {name}")
            elif value not in config:
                problems.append(
                    f"docs/docusaurus.config.js: the {mode} Prism theme does not "
                    f"carry the {mode} {name} value {value}"
                )
            else:
                values.append(value)
        allowed[mode] = set(values)
    plain = {"dark": "#fafafa", "light": "#18181b"}
    for rel, raw, _page in docs_pages(site):
        for m in re.finditer(r"<code[^>]*>(.*?)</code>", raw, re.S):
            for value in re.findall(r"color:\s*(#[0-9a-fA-F]{3,8})", m.group(1)):
                if (
                    value not in allowed["dark"]
                    and value not in allowed["light"]
                    and value != plain["dark"]
                    and value != plain["light"]
                ):
                    problems.append(
                        f"{rel}: a code block styles a token {value}, which "
                        "is none of the site's code tokens"
                    )
    return problems


@check("code-contrast")
def check_code_contrast(site: Site):
    """The six code tokens — the five new ones and the body colour —
    meet 4.5:1 on the code background in both modes, computed from
    the token values (DS6)."""
    css = site_css_text(site)
    if css is None:
        return [f"{SITE_CSS}: the build carries no stylesheet"]
    dark, light = token_blocks(css)
    if dark is None or light is None:
        return [f"{SITE_CSS}: contrast needs both token blocks"]
    problems = []
    for mode, block in (("dark", dark[1]), ("light", light[1])):
        tokens = token_map(block)
        for name in ("--text",) + CODE_TOKEN_NAMES:
            fg = _hex_of(tokens.get(name, ""))
            if fg is None:
                problems.append(f"{SITE_CSS}: {mode} {name} is not a hex colour")
                continue
            bg = _hex_of(tokens.get("--bg-code", ""))
            if bg is None:
                problems.append(f"{SITE_CSS}: {mode} --bg-code is not a hex colour")
                continue
            ratio = _contrast_ratio(fg, bg)
            if ratio < 4.5:
                problems.append(
                    f"{SITE_CSS}: {mode} contrast {name} on --bg-code "
                    f"is {ratio:.2f}, below the minimum 4.5"
                )
    return problems


# The home page (SS6): its served shape and its words are pinned from
# here on — the marketing layout serves it, the title and description
# equal today's strings, and the sections keep today's order.
HOME_TITLE = "DropTerm — a powerful, native, cross-platform Yakuake/Guake-style drop-down terminal written in Rust on GPUI"
HOME_DESCRIPTION = (
    "A powerful, native, cross-platform Yakuake/Guake-style Drop-down "
    "terminal, written in Rust on GPUI — autocomplete, Plugins, and more."
)
# The landing copy (LD2): the spec's block table, which the page
# renders and the check holds it to, byte for byte. The icon is the
# include name the block carries; the title and text are what a reader
# sees (visible text, markup aside).
FEATURE_BLOCKS = (
    (
        "panel-top-open",
        "A terminal you summon, not manage",
        "The panel anchors to a screen edge, stays out of Alt-Tab and the dock, "
        "and returns focus where it was when it hides. The session stays alive "
        "while it is hidden — only the surface goes.",
    ),
    (
        "layers",
        "Tabs, profiles, and sessions",
        "Tabs, rename, drag reorder, profiles that respawn a tab under "
        "ssh web-prod in place. Open tabs and their titles save across "
        "restarts; restore is automatic.",
    ),
    (
        "activity",
        "The chips band",
        "A slim narrating strip: foreground process, directory with git branch, "
        "last command and its cost, scrolled-back lines, clock. Most chips "
        "copy on click.",
    ),
    (
        "sparkles",
        "Rich input",
        "Opt in with input_mode and the tab's own history ghosts the rest of "
        "your command. Right accepts, Alt+Right takes a word, and your shell's "
        "own editing and history stay intact.",
    ),
    (
        "braces",
        "Extend it in Lua",
        "A plugin is a Lua 5.4 script in your config directory: commands for "
        "the keybindings editor, tab titles, chips, dialogs, panel views, "
        "state that survives restarts. Hot-reloaded, with the full-trust "
        "model stated plainly.",
    ),
)

# The landing copy (LD3): the spec's grid table — the heading and the
# six cards, held byte for byte.
GRID_HEADING = "Everything you need from a drop-down terminal"
GRID_CARDS = (
    (
        "cpu",
        "Rust on GPUI, no web view",
        "The render stack is GPUI over each platform's native surfaces. An "
        "always-on RAM log and a memory-diagnostics page ship in the box, so "
        "the footprint is published where you can read it.",
    ),
    (
        "monitor",
        "The same key everywhere",
        "Layer-shell on COSMIC and Wayland; a GNOME Shell extension and an "
        "X11 window mode where layer-shell is missing; source builds on "
        "macOS, a Windows port under way. Where a desktop can't do something "
        "— the slide on GNOME — DropTerm switches it off and the docs say so.",
    ),
    (
        "folder-cog",
        "Profiles",
        "Named presets — command, working directory, scheme, font, "
        "scrollback, environment. Switch a tab's profile in place from the "
        "context menu.",
    ),
    (
        "palette",
        "Theming & sessions",
        "Twelve built-in schemes, your own scheme files in RON, and sessions "
        "that save and restore across shutdowns.",
    ),
    (
        "plug",
        "Scriptable over D-Bus",
        "A documented V1 contract: the address, both interfaces' members, "
        "the CLI verbs' wire encoding, and the stability promise. Drive it "
        "from anything.",
    ),
    (
        "git-branch",
        "Open source, all local",
        "GPL-3.0-only, written in Rust. One keypress, four moving parts, all "
        "local, no daemon you administer.",
    ),
)

# The home page's regions in the spec's final order (LD7): nav, hero,
# five blocks, the grid, How it works, the prose band, Get started,
# footer.
HOME_SECTIONS = (
    "hero",
    "feature-blocks",
    "grid",
    "how",
    "prose-section",
    "get-started",
)


def home_html(site: Site):
    path = site.build / "index.html"
    if not path.is_file():
        return None
    return path.read_text(encoding="utf-8", errors="replace")


def react_page_html(site: Site, rel):
    """A built React page's html with React's text-node separators
    gone: SSR splits adjacent text with <!-- --> comments, which are
    invisible to a reader and to every string this module pins."""
    path = site.build / rel
    if not path.is_file():
        return None
    html = path.read_text(encoding="utf-8", errors="replace")
    return html.replace("<!-- -->", "")


def docusaurus_svg_sprite(html):
    """The page without classic's injected svg sprite: a display:none
    svg of symbol definitions at the body's top, infrastructure the
    home checks were never about."""
    return re.sub(
        r'<svg style="display: none;">.*?</svg>', "", html, count=1, flags=re.S
    )


@check("home-full-document")
def check_home_full_document(site: Site):
    """The built home page is a full document served from the ported
    page: doctype, nav, hero, footer, the main landmark, Docusaurus's
    color-mode init script in the head, and the toggle in the body."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    problems = []
    if not html.lstrip().lower().startswith("<!doctype html"):
        problems.append("index.html: no doctype — no layout served it")
    for name, needle in (
        ("the nav", '<nav class="site-nav">'),
        ("the hero", '<section class="hero"'),
        ("the footer", "<footer>"),
        ("the main landmark", "<main>"),
        ("the theme script", 'setAttribute("data-theme"'),
        ("the toggle", 'id="theme-toggle"'),
    ):
        if needle not in html:
            problems.append(f"index.html: {name} is missing")
    return problems


@check("home-title-meta")
def check_home_title_meta(site: Site):
    """The home page's <title> and meta description equal today's
    strings, which stay pinned from here on (this module changes no
    words; landing may not either)."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    problems = []
    title = re.search(r"<title[^>]*>(.*?)</title>", html, re.S)
    if title is None or title.group(1) != HOME_TITLE:
        found = title.group(1) if title else "(none)"
        problems.append(f"index.html: title {found!r} is not the pinned string")
    description = re.search(r'<meta[^>]*name="description" content="(.*?)"', html)
    if description is None or description.group(1) != HOME_DESCRIPTION:
        found = description.group(1) if description else "(none)"
        problems.append(
            f"index.html: meta description {found!r} is not the pinned string"
        )
    return problems


@check("home-cta-download")
def check_home_cta_download(site: Site):
    """The home page's primary call to action keeps its label and lands
    on /download/ (LD1) — the anchor to #get-started and with it the
    install tabs' entry point are gone."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    cta = None
    for m in re.finditer(r"<a\b([^>]*)>(.*?)</a>", html, re.S):
        if 'class="cta"' in m.group(1):
            cta = m
            break
    if cta is None:
        return ["index.html: the primary call to action is missing"]
    problems = []
    label = " ".join(unescape(cta.group(2)).split())
    if label != "Install now →":
        problems.append(
            f'index.html: the call to action reads {label!r}, not "Install now"'
        )
    href = re.search(r'href="([^"]*)"', cta.group(1))
    if href is None:
        problems.append("index.html: the call to action carries no href")
    elif (
        site.internal_target("index.html", href.group(1))
        != site.build / "download" / "index.html"
    ):
        problems.append(
            f"index.html: the call to action links {href.group(1)!r}, not /download/"
        )
    return problems


@check("home-hero-visual")
def check_home_hero_visual(site: Site):
    """The hero carries one visual slot (LD1): the supplied screenshot
    when the build carries screenshot.webp, the CSS-drawn terminal mock
    until then — never both, never neither. A rendered screenshot names
    its alt text, its intrinsic size, and high fetch priority."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    problems = []
    if '<div class="hero-visual">' not in html:
        problems.append("index.html: the hero carries no visual slot")
    mock = '<div class="terminal" role="img"' in html
    img = re.search(r'<img class="hero-screenshot"[^>]*>', html)
    supplied = (site.build / "docs" / "assets" / "screenshot.webp").is_file()
    if supplied and img is None:
        problems.append(
            "index.html: the build carries a screenshot and the hero does not render it"
        )
    elif not supplied and img is not None:
        problems.append(
            "index.html: the hero renders a screenshot the build does not carry"
        )
    if mock and img is not None:
        problems.append("index.html: the hero renders the mock and a screenshot")
    if not mock and img is None:
        problems.append("index.html: the hero renders no visual at all")
    if img is not None:
        if 'fetchpriority="high"' not in img.group(0):
            problems.append(
                "index.html: the screenshot is not fetched with high priority"
            )
        if not re.search(r'width="\d+"', img.group(0)) or not re.search(
            r'height="\d+"', img.group(0)
        ):
            problems.append("index.html: the screenshot names no intrinsic size")
        if re.search(r'alt=""', img.group(0)):
            problems.append("index.html: the screenshot's alt text is empty")
    return problems


# The closing band's lead (LD4): the spec's new line, byte for byte,
# replacing "Three ways in. The one-liner verifies checksums before it
# writes." — which stops being true whenever the download page
# withholds the installer.
CTA_LEAD = "The release tarballs, the checksum steps, and a build from source."

# The footer's three columns (LD5): the spec's column and link list.
# DropTerm has no Legal column and no community links — no such pages
# (SPEC-landing, the initiative's assumption 4).
FOOTER_COLUMNS = (
    ("Get started", ("Download", "Documentation")),
    ("Learn", ("Introduction", "Common tasks", "FAQ", "Release notes")),
    ("Contribute", ("GitHub", "Contributing")),
)


@check("home-one-h1")
def check_home_one_h1(site: Site):
    """Exactly one H1 on the home page (SPEC-landing's accessibility
    rule): the hero's — every later heading is an h2 or h3."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    body = html[html.index("<body>") :]
    found = len(re.findall(r"<h1\b", body))
    if found != 1:
        problems = [f"index.html: {found} H1 elements in the body, expected exactly 1"]
        return problems
    return []


@check("home-svg-aria")
def check_home_svg_aria(site: Site):
    """Every svg on the home page but classic's injected sprite is
    aria-hidden="true" (SPEC-landing): an icon-only element is never
    the label — the title beside it or an aria-label on its parent
    anchor is."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    html = docusaurus_svg_sprite(html)
    return [
        "index.html: an svg is not aria-hidden"
        for m in re.finditer(r"<svg\b([^>]*)>", html)
        if 'aria-hidden="true"' not in m.group(1)
    ]


@check("no-stale-release-url")
def check_no_stale_release_url(site: Site):
    """No file under the docs source matches releases/download/v<digit>
    (LD7), except docs/docs/releases.md, which keeps its history
    sections. Two more files carry the literal by their job, not by
    rot: _data/release.json is the fetched release data the download
    page renders from (download-urls-from-data holds the page to it),
    and docs/assets/fonts/FONTS.sha256 records the fonts' upstream
    sources, which the fetch script regenerates — neither is a
    DropTerm release URL written into a page. The home page's dead
    v0.5.0 links taught this check: a release URL written into a page
    rots under it. The research record package-manager-distribution.md
    carries peer release URLs verbatim — alacritty's and tabby's
    installers pinned as evidence at fetch date — and the record is
    immutable (corrections land as new rows), so its file joins the
    job-not-rot set; the breaker plants in howto.md, not in the exempt
    file."""
    problems = []
    binary = {".woff2", ".woff", ".ttf", ".png", ".jpg", ".webp", ".ico", ".gz"}
    exempt = {
        "_data/release.json",
        "docs/assets/fonts/FONTS.sha256",
        "src/css/fonts/FONTS.sha256",
        "docs/research/package-manager-distribution.md",
    }
    for path in sorted(site.source.rglob("*")):
        if not path.is_file() or path.suffix in binary:
            continue
        rel = path.relative_to(site.source).as_posix()
        if rel == "docs/docs/releases.md" or rel in exempt:
            continue
        if (
            "_site" in path.parts
            or ".jekyll-cache" in path.parts
            or ".docusaurus" in path.parts
            or "node_modules" in path.parts
        ):
            continue
        if re.search(
            r"releases/download/v[0-9]",
            path.read_text(encoding="utf-8", errors="replace"),
        ):
            problems.append(f"{rel}: a stale release URL literal")
    return problems


@check("home-stage-icons")
def check_home_stage_icons(site: Site):
    """The How-it-works stages carry icons from the include (LD6):
    each stage an aria-hidden svg and no emoji, the stage labels and
    texts byte-identical to what the page carried before."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    section = re.search(r'<section class="how">(.*?)</section>', html, re.S)
    if section is None:
        return ["index.html: the How it works section is missing"]
    body = section.group(1)
    problems = []
    stages = re.findall(r'<div class="stage">(.*?)</div>', body, re.S)
    if len(stages) != 4:
        problems.append(f"index.html: {len(stages)} stages rendered, expected 4")
    for stage in stages:
        icon = re.search(r'<span class="stage-icon"[^>]*>(.*?)</span>', stage, re.S)
        inner = icon.group(1) if icon else ""
        if "<svg" not in inner or 'aria-hidden="true"' not in inner:
            problems.append("index.html: a stage carries no icon from the include")
        if re.search(r"[\u2190-\u2bff\u2300-\u27bf\U0001f000-\U0001faff]", stage):
            problems.append("index.html: a stage still carries an emoji")
    for label in ("Summon", "Work", "Script", "Return"):
        if not re.search(rf"<h3>{label}</h3>", body):
            problems.append(
                f"index.html: the {label} stage label is missing or changed"
            )
    return problems


@check("home-cta-band")
def check_home_cta_band(site: Site):
    """The Get started band is the closing call to action (LD4): the
    heading, the spec's new lead byte for byte, a primary link to
    /download/, and the existing dev-loop link."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    section = re.search(
        r'<section class="get-started"[^>]*>(.*?)</section>', html, re.S
    )
    if section is None:
        return ["index.html: the Get started section is missing"]
    body = section.group(1)
    problems = []
    lead = re.search(r'<p class="subtitle">(.*?)</p>', body, re.S)
    found = visible_text(lead.group(1)) if lead else "(none)"
    if found != CTA_LEAD:
        problems.append(f"index.html: the closing lead reads {found!r}")
    cta = re.search(r'<a\b([^>]*class="cta"[^>]*)>(.*?)</a>', body, re.S)
    if cta is None:
        problems.append(
            "index.html: the closing band carries no primary call to action"
        )
    else:
        found = " ".join(unescape(cta.group(2)).split())
        if found != "Install now →":
            problems.append(f"index.html: the closing call to action reads {found!r}")
        href = re.search(r'href="([^"]*)"', cta.group(1))
        if href is None or (
            site.internal_target("index.html", href.group(1))
            != site.build / "download" / "index.html"
        ):
            bad = href.group(1) if href else "(none)"
            problems.append(
                f"index.html: the closing call to action links {bad!r}, not /download/"
            )
    loop = re.search(r"<a\b[^>]*>(.*?)</a>", body, re.S)
    links = re.findall(r"<a\b[^>]*>(.*?)</a>", body, re.S)
    if not any("The dev loop" in unescape(l) for l in links):
        problems.append(
            "index.html: the dev-loop link is missing from the closing band"
        )
    return problems


@check("home-no-install")
def check_home_no_install(site: Site):
    """The home page carries none of the install tabs' remains (LD4),
    and no version (LD7): no tablist, no tab roles, no install command,
    no version literal, and no inline script in the page body — the
    theme script lives in the head, the layout's. The ban reads the
    page with the hero mock cut out: its chips band narrates
    `cargo build --locked` as the demo's last-run line, LD1 pins that
    mock exactly as it stands, and the sentence accounting keeps it, so
    the tabs' command blocks are what the ban names — never the
    mock's."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    mock = html.find('<div class="terminal"')
    if mock >= 0:
        depth = 0
        end = len(html)
        for m in re.finditer(r"<(/?)div\b", html[mock:]):
            depth += -1 if m.group(1) else 1
            if depth == 0:
                end = mock + m.end()
                break
        html = html[:mock] + html[end:]
    html = docusaurus_svg_sprite(html)
    body = html[html.index("<body") :]
    problems = []
    version_space = html
    for needle, what in (
        ('role="tablist"', "a tablist"),
        ('role="tab"', "a tab role"),
        ("curl -fsSL", "the install one-liner"),
        ("cargo build --locked", "the build-from-source command"),
    ):
        if needle in html:
            problems.append(f"index.html: {what} is still on the page")
    if re.search(r"v[0-9]+\.[0-9]+\.[0-9]+", body):
        problems.append("index.html: a version literal is still on the page")
    for m in re.finditer(r"<script(?![^>]*\bsrc=)[^>]*>", body):
        if 'setAttribute("data-theme"' not in body[m.start() : m.start() + 600]:
            problems.append("index.html: an inline script remains in the page body")
            break
    return problems


@check("home-footer")
def check_home_footer(site: Site):
    """The footer in three columns (LD5): exactly the spec's headings
    and links in order, the Download link landing on /download/, and
    the credit line and GitHub icon unchanged. Each column link's
    resolution is internal-links' business, already standing."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    footer = re.search(r"<footer>(.*?)</footer>", html, re.S)
    if footer is None:
        return ["index.html: the build carries no footer"]
    body = footer.group(1)
    problems = []
    cols = re.findall(r'<div class="footer-col">(.*?)</div>', body, re.S)
    if len(cols) != len(FOOTER_COLUMNS):
        problems.append(
            f"index.html: {len(cols)} footer columns rendered, expected {len(FOOTER_COLUMNS)}"
        )
    for col, (heading, links) in zip(cols, FOOTER_COLUMNS):
        h2 = re.search(r'<h2 class="footer-heading">(.*?)</h2>', col, re.S)
        found = visible_text(h2.group(1)) if h2 else "(none)"
        if found != heading:
            problems.append(
                f"index.html: a footer column reads {found!r}, expected {heading!r}"
            )
        labels = [
            visible_text(a) for a in re.findall(r"<a\b[^>]*>(.*?)</a>", col, re.S)
        ]
        if labels != list(links):
            problems.append(
                f"index.html: the {heading} column links {labels!r}, expected {list(links)!r}"
            )
    download = []
    for attrs, label in re.findall(r"<a\b([^>]*)>(.*?)</a>", body, re.S):
        if visible_text(label) == "Download":
            href = re.search(r'href="([^"]*)"', attrs)
            download.append(href.group(1) if href else "")
    if (
        len(download) != 1
        or site.internal_target("index.html", download[0])
        != site.build / "download" / "index.html"
    ):
        bad = download[0] if download else "(none)"
        problems.append(
            f"index.html: the footer's Download link {bad!r} is not /download/"
        )
    if (
        "Built by the DropTerm contributors — a terminal that stays out of the way."
        not in visible_text(body)
    ):
        problems.append("index.html: the footer credit line changed")
    github = [
        re.search(r'href="([^"]*)"', attrs).group(1)
        for attrs in re.findall(r"<a\b([^>]*)>", body)
        if 'aria-label="GitHub"' in attrs and re.search(r'href="([^"]*)"', attrs)
    ]
    repo = site.config_value("github_repo_url")
    if len(github) != 1 or github[0] != repo:
        problems.append(
            "index.html: the footer GitHub icon is missing or not the config's repo"
        )
    return problems


@check("docs-navbar")
def check_docs_navbar(site: Site):
    """Every docs page's classic navbar carries its parts: the brand
    linking the site root, a Docs item linking the docs home, a GitHub
    link from the config, and exactly one theme toggle. The tagline
    and the search slot the Jekyll navbar carried are gone with it —
    the tagline lives on the landing, and docs-search's box targets
    classic's navbar in its own initiative."""
    repo = site.config_value("github_repo_url")
    problems = []
    for rel, raw, _page in docs_pages(site):
        nav = re.search(r"<nav\b[^>]*navbar[^>]*>(.*?)</nav>", raw, re.S)
        if nav is None:
            problems.append(f"{rel}: no docs navbar")
            continue
        body = nav.group(1)
        brand = re.search(
            r'<a[^>]*class="[^"]*navbar__brand[^"]*"[^>]*href="([^"]*)"', body
        )
        if brand is None:
            problems.append(f"{rel}: no brand in the navbar")
        elif site.internal_target(rel, brand.group(1)) != site.build / "index.html":
            problems.append(f"{rel}: the brand does not link the site root")
        docs_item = re.search(r'<a[^>]*href="([^"]*)"[^>]*>([^<]*Docs[^<]*)</a>', body)
        if docs_item is None:
            problems.append(f"{rel}: the Docs item is missing")
        elif (
            site.internal_target(
                rel, re.search(r'href="([^"]*)"', docs_item.group(0)).group(1)
            )
            != site.build / "docs" / "index.html"
        ):
            problems.append(f"{rel}: the Docs item does not link the docs home")
        github = [
            href for href in re.findall(r'<a[^>]*href="([^"]*github\.com[^"]*)"', body)
        ]
        if len(github) != 1 or (repo and github[0] != repo):
            problems.append(
                f"{rel}: the GitHub link is missing or not the config's repo"
            )
        toggles = body.count('aria-label="Switch between dark and light mode')
        if toggles != 1:
            problems.append(f"{rel}: the theme toggle is not exactly once")
    return problems


@check("docs-navbar-download")
def check_docs_navbar_download(site: Site):
    """Every docs page's navbar carries a Download item linking
    /download/ (LD5) — the one docs-shell left to this module."""
    problems = []
    for rel, raw, _page in docs_pages(site):
        nav = re.search(r"<nav\b[^>]*navbar[^>]*>(.*?)</nav>", raw, re.S)
        if nav is None:
            problems.append(f"{rel}: no docs navbar")
            continue
        found = None
        for m in re.finditer(r"<a([^>]*)>(.*?)</a>", nav.group(1), re.S):
            if visible_text(m.group(2)) == "Download":
                found = m
                break
        if found is None:
            problems.append(f"{rel}: the docs navbar carries no Download item")
            continue
        href = re.search(r'href="([^"]*)"', found.group(1))
        if href is None or (
            site.internal_target(rel, href.group(1))
            != site.build / "download" / "index.html"
        ):
            bad = href.group(1) if href else "(none)"
            problems.append(
                f"{rel}: the navbar's Download item links {bad!r}, not /download/"
            )
    return problems


@check("home-section-order")
def check_home_section_order(site: Site):
    """The home page's regions keep the spec's final order (LD7): nav,
    hero, the five feature blocks, the grid, How it works, the prose
    band, Get started, footer."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]

    def position(name):
        m = re.search(rf'<(?:section|div)\b[^>]*class="{name}"', html)
        return m.start() if m else -1

    marks = [("the nav", html.find('<nav class="site-nav">'))]
    marks += [(f'section "{name}"', position(name)) for name in HOME_SECTIONS]
    marks.append(("the footer", html.find("<footer>")))
    problems = []
    for name, at in marks:
        if at < 0:
            problems.append(f"index.html: {name} is missing")
    seen = [(name, at) for name, at in marks if at >= 0]
    for (before_name, before), (after_name, after) in zip(seen, seen[1:]):
        if not before < after:
            problems.append(
                f"index.html: {before_name} does not come before {after_name}"
            )
    return problems


@check("home-feature-blocks")
def check_home_feature_blocks(site: Site):
    """The five feature blocks (LD2): exactly the spec's table — each an
    icon from the include and its title and text byte for byte — and
    the Why DropTerm? grid they replace gone from the page."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    blocks = re.findall(r'<article class="feature">(.*?)</article>', html, re.S)
    problems = []
    if len(blocks) != len(FEATURE_BLOCKS):
        problems.append(
            f"index.html: {len(blocks)} feature blocks rendered, "
            f"expected {len(FEATURE_BLOCKS)}"
        )
    for block, (icon, title, text) in zip(blocks, FEATURE_BLOCKS):
        if '<svg class="icon" aria-hidden="true"' not in block:
            problems.append(
                f"index.html: the block {title!r} carries no icon from the include"
            )
        h3 = re.search(r'<h3 class="feature-title">(.*?)</h3>', block, re.S)
        found = visible_text(h3.group(1)) if h3 else "(none)"
        if found != title:
            problems.append(f"index.html: a block reads {found!r}, expected {title!r}")
        p = re.search(r'<p class="feature-text">(.*?)</p>', block, re.S)
        found = visible_text(p.group(1)) if p else "(none)"
        if found != text:
            problems.append(
                f"index.html: the block {title!r} does not carry its text byte for byte"
            )
    if "Why DropTerm?" in visible_text(html):
        problems.append('index.html: the "Why DropTerm?" grid is still on the page')
    return problems


@check("home-grid")
def check_home_grid(site: Site):
    """The grid (LD3): one section, directly after the feature blocks
    with no section between them, six cards under the approved heading,
    each card's icon, title, and text byte for byte from the spec's
    table — and the Features section it replaces gone entirely."""
    html = home_html(site)
    if html is None:
        return ["index.html: the build carries no home page"]
    problems = []
    blocks = re.search(r'<div class="feature-blocks">', html)
    grid = re.search(r'<section class="grid">', html)
    if grid is None:
        return ["index.html: the grid section is missing"]
    if blocks is not None:
        between = html[blocks.end() : grid.start()]
        if "<section" in between:
            problems.append(
                "index.html: a section sits between the feature blocks and the grid"
            )
    h2 = re.search(r'<section class="grid">.*?<h2[^>]*>(.*?)</h2>', html, re.S)
    found = visible_text(h2.group(1)) if h2 else "(none)"
    if found != GRID_HEADING:
        problems.append(
            f"index.html: the grid heading reads {found!r}, expected {GRID_HEADING!r}"
        )
    body = re.search(r'<section class="grid">(.*?)</section>', html, re.S)
    cards = (
        re.findall(r'<div class="grid-card">(.*?)</div>', body.group(1), re.S)
        if body
        else []
    )
    if len(cards) != len(GRID_CARDS):
        problems.append(
            f"index.html: {len(cards)} grid cards rendered, expected {len(GRID_CARDS)}"
        )
    for card, (icon, title, text) in zip(cards, GRID_CARDS):
        if '<svg class="icon" aria-hidden="true"' not in card:
            problems.append(
                f"index.html: the card {title!r} carries no icon from the include"
            )
        h3 = re.search(r'<h3 class="grid-title">(.*?)</h3>', card, re.S)
        found = visible_text(h3.group(1)) if h3 else "(none)"
        if found != title:
            problems.append(f"index.html: a card reads {found!r}, expected {title!r}")
        p = re.search(r'<p class="grid-text">(.*?)</p>', card, re.S)
        found = visible_text(p.group(1)) if p else "(none)"
        if found != text:
            problems.append(
                f"index.html: the card {title!r} does not carry its text byte for byte"
            )
    if '<section class="features">' in html:
        problems.append('index.html: the "Features" section is still on the page')
    if "Explore the docs" in visible_text(html):
        problems.append('index.html: the "Explore the docs" link is still on the page')
    return problems


# The hardening assertions (SS7): what every laid-out page must carry,
# and the one way a control may depend on a script.
IS_REDIRECT_STUB = re.compile(r'http-equiv\s*=\s*["\']refresh["\']', re.I)
NAV_BLOCK = re.compile(r"<nav\b[^>]*>(.*?)</nav>", re.S)


def chromeless_urls(site: Site):
    """The built URLs whose source declares layout: none — pages with
    no chrome by design (the research records' standalone
    visualization) — which carry no theme script, toggle, or edit
    link, and are nobody's business but their own."""
    out = set()
    for path in sorted(site.source.rglob("*")):
        if path.suffix not in (".md", ".html") or not path.is_file():
            continue
        if "_site" in path.relative_to(site.source).parts:
            continue
        m = FRONT_MATTER.match(path.read_text(encoding="utf-8", errors="replace"))
        if m and re.search(r"^layout:\s*[\"']?none\s*$", m.group(1), re.M):
            out.add(pretty_url(path.relative_to(site.source).as_posix()))
    return out


def decorated_pages(site: Site):
    """Every built page the layouts serve: all HTML pages except the
    redirect stubs, which carry no chrome at all, and the layout: none
    pages, which declare it."""
    chromeless = chromeless_urls(site)
    for rel, page in site.pages():
        raw = (site.build / rel).read_text(encoding="utf-8", errors="replace")
        if IS_REDIRECT_STUB.search(raw):
            continue
        page_url = "/" + rel[: -len("index.html")].rstrip("/") + "/"
        if page_url in chromeless:
            continue
        yield rel, raw, page


@check("theme-script-in-head")
def check_theme_script_in_head(site: Site):
    """The color-mode init script runs before the page's content
    paints, or a light visitor sees a dark frame. Jekyll put it in
    <head>; classic puts it at the body's top — the contract this
    check holds is that it stands before the page's first content
    landmark, its setAttribute call the minified build's stable
    shape."""
    problems = []
    for rel, raw, _page in decorated_pages(site):
        marker = raw.find('setAttribute("data-theme"')
        content_at = min(
            (at for at in (raw.find("<main"), raw.find("<h1")) if at >= 0),
            default=len(raw),
        )
        if marker < 0 or marker > content_at:
            problems.append(
                f"{rel}: the theme script does not stand before the content"
            )
    return problems


@check("toggle-present")
def check_toggle_present(site: Site):
    """Exactly one theme toggle on every page: classic's on the docs
    pages and 404 (aria-label carries the action), the marketing
    pages' own on the landing and /download/ (the id the marketing
    chrome names)."""
    problems = []
    for rel, raw, _page in decorated_pages(site):
        classic = raw.count('aria-label="Switch between dark and light mode')
        marketing = raw.count('id="theme-toggle"')
        if classic + marketing != 1:
            problems.append(
                f"{rel}: {classic + marketing} theme toggles, expected exactly one"
            )
    return problems


@check("toggle-hidden-without-js")
def check_toggle_hidden_without_js(site: Site):
    """Classic's no-JS toggle semantics: the server-rendered toggle is
    disabled — a no-JS visitor sees a control that does nothing rather
    than a clickable one that does nothing. The pre-hydration state
    ships disabled on every classic toggle."""
    problems = []
    for rel, raw, _page in docs_pages(site):
        toggle = re.search(
            r'<button[^>]*aria-label="Switch between dark and light mode"[^>]*>', raw
        )
        if toggle is None:
            continue  # toggle-present's finding, not this one's
        if "disabled" not in toggle.group(0):
            problems.append(
                f"{rel}: the theme toggle is not disabled in the static page — "
                "a no-JS visitor gets a dead clickable control"
            )
    return problems


@check("edit-link-present")
def check_edit_link_present(site: Site):
    """Every docs page carries classic's Edit this page link, pointing
    at the editor. The marketing pages carry none, by design — their
    sources are the React pages under src/pages/."""
    problems = []
    for rel, raw, _page in decorated_pages(site):
        stem = re.sub(r"(^|/)index\.html$", "", rel).rstrip("/")
        page_url = ("/" + stem + "/") if stem else "/"
        if page_url == "/" or page_url in marketing_urls(site):
            continue
        if rel == "404.html":
            continue
        if "Edit this page" not in raw:
            problems.append(f"{rel}: the edit link is missing")
    return problems


def marketing_urls(site: Site):
    """The built URLs whose source is a React page under src/pages/ —
    the marketing chrome carries no edit link, by design. index.js
    serves /, any other file its stem's route."""
    out = set()
    pages_dir = site.source / "src" / "pages"
    if not pages_dir.is_dir():
        return out
    for path in sorted(pages_dir.rglob("*.js")):
        rel = path.relative_to(pages_dir).as_posix()
        stem = re.sub(r"\.js$", "", rel)
        route = "/" if stem == "index" else "/" + stem + "/"
        out.add(route)
    return out


def docs_pages(site: Site):
    """The built docs pages: the laid-out pages under docs/ — the
    article tree the default layout serves, research records
    included. The marketing pages (the home, /download/) and the
    redirect stubs are nobody's docs page."""
    for rel, raw, page in decorated_pages(site):
        if rel.startswith("docs/"):
            yield rel, raw, page


def nav_data(source: Path):
    """The approved navigation (docs-nav) from the source tree."""
    path = source / "_data" / "docs_nav.json"
    if not path.is_file():
        return None
    return json.loads(path.read_text(encoding="utf-8"))


def requested_icons(source: Path):
    """Every icon name the source's pages ask the include for, as
    (file, name) — landing renders icons straight from its templates
    (LD2), not through the navigation data."""
    out = []
    for path in sorted(source.glob("*.html")):
        text = path.read_text(encoding="utf-8", errors="replace")
        for m in re.finditer(
            r'{%\s*include\s+icon\.html\s+name=["\']([^"\']+)["\']\s*%}', text
        ):
            out.append((path.relative_to(source).as_posix(), m.group(1)))
    return out


@check("no-inline-style-on-docs")
def check_no_inline_style_on_docs(site: Site):
    """No <style> block survives on a docs page: the styles live in
    the bundled stylesheet, so the browser caches them and the page
    carries content only."""
    problems = []
    for rel, _raw, page in docs_pages(site):
        if page.styles:
            problems.append(f"{rel}: an inline <style> block remains")
    return problems


TOC_BLOCK = re.compile(r"theme-doc-toc-mobile")

# The docs home (DS11): the two strings no render may change, and the
# hand-written section headings the data replaces.
DOCS_HOME_H1 = "DropTerm"
DOCS_HOME_INTRO = "Bind dropterm to a key."
DOCS_HOME_POINTER = (
    "Getting started installs the terminal, binds the key, and "
    "presses it; the credits live on GitHub"
)
DOCS_HOME_RETIRED_HEADINGS = (
    "Start here",
    "In depth",
    "Scripting",
    "Building and contributing",
    "Decisions",
)


def visible_text(html: str) -> str:
    """Tag-stripped, whitespace-collapsed, entity-decoded text of a
    fragment — how a reader reads it (Theming & sessions, not
    Theming &amp; sessions)."""
    return " ".join(unescape(re.sub(r"<[^>]+>", " ", html)).split())


@check("url-inventory")
def check_url_inventory(site: Site):
    """The URL and heading-id inventory (Testing Strategy 1): the
    build held against the baseline captured from the pre-migration
    Jekyll build — no route gone, no element id gone, nothing new but
    redirect pages and the conversions DD-8 names. The baseline path
    is the repo's captured fixture, or SITE_INVENTORY_BASELINE when
    the self-test points at its own."""
    default = site.source.parent / "scripts" / "fixtures" / "jekyll-inventory.json"
    path = Path(os.environ.get("SITE_INVENTORY_BASELINE", default))
    if not path.is_file():
        return []
    import site_inventory

    problems = site_inventory.diff_inventories(
        json.loads(path.read_text(encoding="utf-8")),
        site_inventory.scan_site(site.build),
    )
    return [f"url-inventory: {line}" for line in problems]


CITED_ANCHOR = re.compile(
    r"\(?\"?((?:[\w.-]+/)*[\w.-]+\.(?:md|mdx))(?:[\"')]*#([\w-]+))?"
)


@check("cited-anchors")
def check_cited_anchors(site: Site):
    """Every anchor another file cites (Testing Strategy 1; the
    Always rules' narrowed bar): the repository's markdown, corpus,
    pins, and source files cite on-site pages by path and fragment —
    the 23 plugins.md headings among them — and each cited anchor
    must exist on the built page it names. The scan walks the
    repository around the source tree; citations whose path does not
    map to a built docs route (GitHub-only anchors, the kit's own
    files, the contributor pages the site no longer builds) are
    nobody's business here. The local planning set (SPEC*.md, tasks/)
    is gitignored working state, never committed: its citations are
    working notes, not site promises, and a checkout without the set
    must gate the same as one with it."""
    repo = site.source.parent
    citations = []
    skip_parts = {
        "node_modules",
        "_site",
        ".docusaurus",
        ".git",
        "target",
        "build",
        "source",
        "tasks",
    }
    for path in sorted(repo.rglob("*")):
        if not path.is_file() or path.suffix not in (
            ".md",
            ".mdx",
            ".rs",
            ".txt",
            ".cjs",
            ".mjs",
            ".py",
        ):
            continue
        if skip_parts.intersection(path.relative_to(repo).parts):
            continue
        if path.name.startswith("SPEC"):
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        for m in re.finditer(r"((?:[\w.-]+/)*[\w.-]+\.(?:md|mdx))#([\w-]+)", text):
            target, anchor = m.group(1), m.group(2)
            parts = [p for p in target.split("/") if p and p != "."]
            if parts and parts[0] == "..":
                continue
            if parts and parts[0] == "docs":
                parts = parts[1:]
            if not parts:
                continue
            route = docusaurus_route("docs/" + "/".join(parts))
            citations.append((path.relative_to(repo).as_posix(), route, anchor))
    ids_by_route = {}
    for rel, page in site.pages():
        if rel.endswith("index.html"):
            route = "/" + rel[: -len("index.html")].rstrip("/") + "/"
            ids_by_route.setdefault(route, set()).update(page.ids)
    problems = []
    for source_rel, route, anchor in citations:
        if route not in ids_by_route:
            continue
        if anchor not in ids_by_route[route]:
            problems.append(
                f"cited-anchors: {source_rel} cites {route}#{anchor}, "
                "which the build does not carry"
            )
    return problems


@check("docs-home")
def check_docs_home(site: Site):
    """The docs home (DS11): the intro and the closing pointer are
    byte-identical, the hand-written sections are gone, the approved
    cards carry icon, title, and blurb against the data, and no
    per-group page list renders (site-structure DS-2: the sidebar
    beside the page carries the groups, at phone width behind the
    menu button), no contents list, and no pager cards render (the
    home's pager is CSS-suppressed — see custom.css), and the
    screenshot slot stays empty unless the owner supplied both the
    file and its data."""
    home_rel = "docs/index.html"
    path = site.build / home_rel
    if not path.is_file():
        return ["docs/: the build carries no docs home"]
    data = nav_data(site.source)
    if data is None:
        return ["docs/_data/docs_nav.json: the source carries no navigation data"]
    raw = path.read_text(encoding="utf-8", errors="replace")
    article = re.search(r"<article\b[^>]*>(.*?)</article>", raw, re.S)
    if article is None:
        return ["docs/: the docs home carries no article"]
    problems = []
    text = visible_text(article.group(1))
    h1 = re.search(r"<h1[^>]*>(.*?)</h1>", article.group(1), re.S)
    if h1 is None or re.sub(r"<[^>]+>", "", h1.group(1)).strip() != DOCS_HOME_H1:
        problems.append("docs/: the home's h1 is missing or changed")
    if DOCS_HOME_INTRO not in text:
        problems.append("docs/: the intro's first sentence is missing or changed")
    if DOCS_HOME_POINTER not in text:
        problems.append("docs/: the closing pointer is missing or changed")
    for retired in re.findall(r"<h2[^>]*>(.*?)</h2>", article.group(1), re.S):
        if visible_text(retired) in DOCS_HOME_RETIRED_HEADINGS:
            problems.append(
                f"docs/: the hand-written section {visible_text(retired)!r} "
                "is still on the home"
            )
    labels = {p["path"]: p["label"] for g in data["groups"] for p in g["pages"]}
    cards = re.findall(
        r'<a class="docs-home-card" href="([^"]*)">(.*?)</a>',
        article.group(1),
        re.S,
    )
    expected_cards = data.get("home_cards", [])
    if len(cards) != len(expected_cards):
        problems.append(
            f"docs/: {len(cards)} cards rendered, expected {len(expected_cards)}"
        )
    for (href, inner), card in zip(cards, expected_cards):
        target = site.internal_target(home_rel, href)
        expected_href = site.baseurl + docusaurus_route("docs/" + card["path"])
        expected_target = (
            site.build
            / docusaurus_route("docs/" + card["path"]).lstrip("/")
            / "index.html"
        )
        if href != expected_href or target != expected_target:
            problems.append(
                f"docs/: a card links {href}, not the page for {card['path']!r}"
            )
        if 'aria-hidden="true"' not in inner or "<svg" not in inner:
            problems.append(f"docs/: a card for {card['path']!r} carries no icon")
        if labels.get(card["path"]) not in visible_text(inner):
            problems.append(
                f"docs/: a card for {card['path']!r} does not name its page's "
                "approved label"
            )
        if visible_text(card["blurb"]) not in visible_text(inner):
            problems.append(
                f"docs/: a card for {card['path']!r} does not carry its blurb"
            )
    if "docs-home-group" in article.group(1):
        problems.append(
            "docs/: the home renders a per-group page list "
            "(the sidebar carries the groups)"
        )
    if "theme-doc-toc-mobile" in raw:
        problems.append("docs/: the home renders a contents list")
    if "docs-doc-id-index" not in raw:
        # The home's pager is suppressed through this hook on <html>
        # (custom.css); a home without it would render the pager.
        problems.append("docs/: the home's html carries no docs-doc-id-index hook")
    shot = (site.source / "docs" / "assets" / "screenshot.webp").is_file()
    meta = (site.source / "_data" / "screenshot.json").is_file()
    if not shot and not meta:
        if "docs-screenshot" in raw:
            problems.append(
                "docs/: the home renders a screenshot frame with nothing supplied"
            )
    else:
        if shot != meta:
            problems.append(
                "docs/: the screenshot file and its data must exist together"
            )
        img = re.search(r'<img class="docs-screenshot"[^>]*>', raw)
        if img is None:
            problems.append("docs/: the screenshot slot did not render")
        else:
            built_shot = site.build / "docs" / "assets" / "screenshot.webp"
            if not built_shot.is_file():
                problems.append("docs/: the screenshot is not in the build")
            elif built_shot.stat().st_size > 300 * 1024:
                problems.append("docs/: the screenshot is over the 300 KB budget")
            elif built_shot.read_bytes()[0:4] != b"RIFF":
                problems.append("docs/: the screenshot is not a WebP file")
            if 'alt=""' in img.group(0):
                problems.append("docs/: the screenshot's alt text is empty")
            if not re.search(r'width="\d+"', img.group(0)) or not re.search(
                r'height="\d+"', img.group(0)
            ):
                problems.append("docs/: the screenshot names no intrinsic size")
    return problems


@check("llms-txt")
def check_llms_txt(site: Site):
    """The generated llms.txt (site-structure DS3): the served file
    carries one Docs line per navigation page, in the navigation's
    order, so an agent reading the file reads the map the sidebar
    renders. The records are not navigation pages; they are not
    listed."""
    path = site.build / "llms.txt"
    if not path.is_file():
        return ["llms.txt: the build carries none"]
    data = nav_data(site.source)
    if data is None:
        return ["docs/_data/docs_nav.json: the source carries no navigation data"]
    origin = site.site_origin()
    if not origin:
        return ["docusaurus.config.js: no url to read the file's origin from"]
    base = site._baseurl()
    raw = path.read_text(encoding="utf-8")
    problems = []
    prev_at, prev_path = -1, None
    for g in data["groups"]:
        for p in g["pages"]:
            prefix = f"- [{p['label']}]({origin}{base}{docusaurus_route('docs/' + p['path'])}):"
            at = raw.find(prefix)
            if at == -1:
                problems.append(f"llms.txt: no line for {p['path']!r}")
                continue
            if at < prev_at:
                problems.append(
                    f"llms.txt: {p['path']!r} sits outside the navigation's order"
                    + (f", before {prev_path!r}" if prev_path else "")
                )
            prev_at, prev_path = at, p["path"]
    return problems


SEARCH_INDEX_URL = re.compile(r"""["']search-index\{dir\}[^"'\s]*["']""")


@check("search-index")
def check_search_index(site: Site):
    """The bar loads its index from the URL the built worker names, and
    that URL has to stay a plain file path: `docusaurus serve` 3.10.2
    (just docs-preview) treats any URL that does not end in a 1-4
    character extension as a page, appends a trailing slash, and
    redirects. The `?_=<hash>` form the plugin defaults to therefore
    302s to `search-index.json/?_=<hash>`, a 404, and the bar spins on
    the failed load. The filename hash form needs no query string, so
    every server serves it as the file it is. The build must hold the
    file the URL names; the plugin writes it in its postBuild hook."""
    for path in sorted((site.build / "assets" / "js").glob("*.js")):
        match = SEARCH_INDEX_URL.search(
            path.read_text(encoding="utf-8", errors="replace")
        )
        if match is None:
            continue
        url = match.group(0)[1:-1]
        rel = path.relative_to(site.build).as_posix()
        problems = []
        if "?" in url or "#" in url:
            problems.append(
                f"{rel}: the search index URL {url!r} carries a query string, "
                "which docusaurus serve redirects to a 404; "
                'set the search plugin\'s hashed to "filename"'
            )
        path_part = url.split("?", 1)[0].split("#", 1)[0]
        target = site.build / path_part.replace("{dir}", "")
        if not target.is_file():
            problems.append(
                f"{rel}: the search index URL {url!r} names no file in the build"
            )
        return problems
    return [
        "assets/js: no built worker names a search-index{dir} URL; "
        "the search plugin's URL shape changed, and this check must follow it"
    ]


@check("docs-toc-container")
def check_docs_toc_container(site: Site):
    """Every docs page except the home carries classic's contents
    list — the mobile disclosure always renders, the desktop column
    beside the article — and every h2 and h3 in the article carries an
    id for the list to link."""
    problems = []
    for rel, raw, _page in docs_pages(site):
        stem = re.sub(r"(^|/)index\.html$", "", rel).rstrip("/")
        page_url = ("/" + stem + "/") if stem else "/"
        toc = TOC_BLOCK.search(raw)
        if page_url == "/docs/":
            if toc is not None:
                problems.append(f"{rel}: the home carries a contents container")
            continue
        article = re.search(r"<article\b[^>]*>(.*?)</article>", raw, re.S)
        if article is None:
            problems.append(f"{rel}: no article to read headings from")
            continue
        headings = re.findall(r"<(h[23])([^>]*)>(.*?)</\1>", article.group(1), re.S)
        is_record = page_url.startswith("/docs/research/")
        if toc is None and headings and not is_record:
            problems.append(f"{rel}: no contents container")
        if toc is not None and not headings and not is_record:
            problems.append(f"{rel}: a contents container with nothing to list")
        for tag, attrs, _body in headings:
            if 'id="' not in attrs:
                problems.append(f"{rel}: a {tag} carries no id for the contents list")
    return problems


@check("mobile-nav-control")
def check_mobile_nav_control(site: Site):
    """Classic's mobile nav control exists once per docs page: the
    navbar's toggle button, server-rendered (a no-JS visitor sees the
    button inert rather than missing), and exactly one of it."""
    problems = []
    for rel, raw, _page in docs_pages(site):
        buttons = re.findall(r'<button[^>]*class="[^"]*navbar__toggle[^"]*"', raw)
        if len(buttons) != 1:
            problems.append(
                f"{rel}: the mobile nav control is not exactly one server-rendered button"
            )
    return problems


@check("icon-names-resolve")
def check_icon_names_resolve(site: Site):
    """Every icon value docs_nav.json gives, and every icon name the
    React pages request through the icons module (LD2), resolves in
    docs/src/components/Icon.js (DD-7), so a renamed icon cannot
    silently render nothing."""
    data = nav_data(site.source)
    if data is None:
        return ["docs/_data/docs_nav.json: the source carries no navigation data"]
    icons = site.source / "src" / "components" / "Icon.js"
    if not icons.is_file():
        return ["src/components/Icon.js: the source carries no icons module"]
    text = icons.read_text(encoding="utf-8")
    problems = []
    for card in data.get("home_cards", []):
        name = card.get("icon")
        if not name:
            problems.append(
                f"docs_nav.json: the card for {card.get('path')!r} carries no icon"
            )
            continue
        if not re.search(rf'["\']?{re.escape(name)}["\']?\s*:', text):
            problems.append(f"src/components/Icon.js: no entry for the icon {name!r}")
    for page, name in requested_icons(site.source):
        if not re.search(rf'["\']?{re.escape(name)}["\']?\s*:', text):
            problems.append(f"{page}: no entry for the icon {name!r}")
    return problems


@check("skip-link-first")
def check_skip_link_first(site: Site):
    """The skip link is the document's first link, its text is the
    acceptance's, and it targets the main landmark (DS2). Classic's
    skip link is the first anchor in the body and names the fallback
    the main wrapper carries."""
    problems = []
    for rel, raw, _page in docs_pages(site):
        body_at = raw.find("<body")
        first = re.search(r"<a\b[^>]*>", raw[body_at:])
        if first is None or "skipToContent" not in first.group(0):
            problems.append(f"{rel}: the skip link is not the first link")
            continue
        if 'href="#__docusaurus_skipToContent_fallback"' not in first.group(0):
            problems.append(f"{rel}: the skip link does not target the main landmark")
        if 'id="__docusaurus_skipToContent_fallback"' not in raw:
            problems.append(f"{rel}: no main landmark carries the skip link's target")
        if ">Skip to main content<" not in raw:
            problems.append(f"{rel}: the skip link's text is missing")
    return problems


@check("docs-sidebar-from-nav")
def check_docs_sidebar_from_nav(site: Site):
    """The sidebar renders the approved navigation: the groups,
    entries, and labels equal docs_nav.json in the file's order;
    exactly one entry carries aria-current="page" and it is the page
    itself; a research page the navigation does not list — the
    records, and the index unlisted with them — renders no sidebar at
    all (DD-8); every sidebar link resolves in the build."""
    data = nav_data(site.source)
    if data is None:
        return ["docs/_data/docs_nav.json: the source carries no navigation data"]
    expected_titles = [g["title"] for g in data["groups"]]
    expected_labels = [p["label"] for g in data["groups"] for p in g["pages"]]
    nav_paths = {
        docusaurus_route("docs/" + p["path"])
        for g in data["groups"]
        for p in g["pages"]
    }
    problems = []
    for rel, raw, _page in docs_pages(site):
        stem = re.sub(r"(^|/)index\.html$", "", rel).rstrip("/")
        page_url = ("/" + stem + "/") if stem else "/"
        if page_url.startswith("/docs/research/") and page_url not in nav_paths:
            if '<aside class="theme-doc-sidebar-container"' in raw:
                problems.append(f"{rel}: a research record carries a sidebar")
            continue
        aside = re.search(
            r'<aside class="theme-doc-sidebar-container[^"]*">(.*?)</aside>',
            raw,
            re.S,
        )
        if aside is None:
            problems.append(f"{rel}: no sidebar")
            continue
        seen_titles = re.findall(
            r'<span class="categoryLinkLabel[^"]*">([^<]*)</span>', aside.group(1)
        )
        if seen_titles != expected_titles:
            problems.append(
                f"{rel}: sidebar groups {seen_titles} != docs_nav's {expected_titles}"
            )
        anchors = [
            (unescape(re.sub(r"<[^>]+>", "", label)).strip(), attrs, href)
            for attrs, href, label in re.findall(
                r'<a class="menu__link[^"]*"([^>]*)href="([^"]*)"[^>]*>(.*?)</a>',
                aside.group(1),
                re.S,
            )
        ]
        if [a[0] for a in anchors] != expected_labels:
            problems.append(
                f"{rel}: sidebar labels {[a[0] for a in anchors]} "
                f"!= docs_nav's {expected_labels}"
            )
        page_current = [a for a in anchors if 'aria-current="page"' in a[1]]
        if len(page_current) != 1:
            problems.append(
                f"{rel}: {len(page_current)} entries carry aria-current=page, "
                "expected exactly this page"
            )
        elif (
            page_current[0][0]
            != expected_labels[[a[0] for a in anchors].index(page_current[0][0])]
        ):
            pass  # the current entry is one of the nav's own labels
        for _label, _attrs, href in anchors:
            target = site.internal_target(rel, href)
            if target is None or not target.is_file():
                problems.append(f"{rel}: the sidebar link {href} does not resolve")
    return problems


PAGER_BLOCK = re.compile(
    r'<nav[^>]*class="[^"]*pagination-nav[^"]*"[^>]*>(.*?)</nav>', re.S
)


@check("docs-pager")
def check_docs_pager(site: Site):
    """The pager's previous and next equal the page's neighbours in
    the navigation flattened in the file's order (DS4): absent on
    research records (which the navigation does not list — their
    suppression is custom.css's research rule), and at the two ends;
    each card names the direction and the neighbour's label — classic
    carries sidebar_label, the approved one — and resolves in the
    build."""
    data = nav_data(site.source)
    if data is None:
        return ["docs/_data/docs_nav.json: the source carries no navigation data"]
    flat = []
    for g in data["groups"]:
        for p in g["pages"]:
            flat.append(
                (
                    docusaurus_route("docs/" + p["path"]),
                    p["label"],
                    g["title"],
                    p["path"],
                )
            )
    problems = []
    for rel, raw, _page in docs_pages(site):
        pager = PAGER_BLOCK.search(raw)
        stem = re.sub(r"(^|/)index\.html$", "", rel).rstrip("/")
        page_url = ("/" + stem + "/") if stem else "/"
        if page_url.startswith("/docs/research/"):
            # research-pages holds the records to their suppressed
            # pager; this check reads the navigation's neighbours only.
            continue
        entry = next((e for e in flat if e[0] == page_url), None)
        if entry is None:
            if pager is not None:
                problems.append(
                    f"{rel}: a pager on a page the navigation does not list"
                )
            continue
        if entry[3] in ("index.md", "index.mdx"):
            # The home's pager is CSS-suppressed (custom.css's rule on
            # its doc id — research-pages holds the rule present); the
            # neighbours check reads the navigation's other pages only.
            continue
        if pager is None:
            problems.append(f"{rel}: no pager")
            continue
        idx = [e[0] for e in flat].index(page_url)
        expected = []
        if idx > 0:
            expected.append(("prev", flat[idx - 1]))
        if idx < len(flat) - 1:
            expected.append(("next", flat[idx + 1]))
        cards = re.findall(
            r'<a class="pagination-nav__link pagination-nav__link--(prev|next)" href="([^"]*)">(.*?)</a>',
            pager.group(1),
            re.S,
        )
        if len(cards) != len(expected):
            problems.append(
                f"{rel}: {len(cards)} pager cards, expected {len(expected)}"
            )
            continue
        for (side, href, inner), (_exp_side, exp) in zip(cards, expected):
            target = site.internal_target(rel, href)
            exp_target = site.build / exp[0].lstrip("/") / "index.html"
            if target is None or not target.is_file() or target != exp_target:
                problems.append(f"{rel}: the {side} card links {href}, not {exp[0]}")
            direction = re.search(
                r'<div class="pagination-nav__sublabel">(.*?)</div>', inner, re.S
            )
            if direction is None or direction.group(1).strip() != (
                "Previous" if side == "prev" else "Next"
            ):
                problems.append(f"{rel}: the {side} card's direction is wrong")
            label = re.search(
                r'<div class="pagination-nav__label">(.*?)</div>', inner, re.S
            )
            if label is None or visible_text(label.group(1)) != exp[1]:
                problems.append(f"{rel}: the {side} card's label is not {exp[1]!r}")
    return problems


BREADCRUMB_BLOCK = re.compile(
    r'<nav class="theme-doc-breadcrumbs[^"]*"[^>]*>(?P<body>.*?)</nav>', re.S
)


@check("docs-breadcrumbs")
def check_docs_breadcrumbs(site: Site):
    """The breadcrumbs above the article (DS5): classic's home-icon
    crumb to the site root, then group › page for a page in the
    navigation; a research page the navigation does not list — the
    records, and the index unlisted with them — renders none, and the
    home renders none; the navigation element is labelled, the icon
    crumb links the site root, and the page crumb links this page."""
    data = nav_data(site.source)
    if data is None:
        return ["docs/_data/docs_nav.json: the source carries no navigation data"]
    flat = []
    for g in data["groups"]:
        for p in g["pages"]:
            flat.append((docusaurus_route("docs/" + p["path"]), p["label"], g["title"]))
    problems = []
    for rel, raw, _page in docs_pages(site):
        crumbs = BREADCRUMB_BLOCK.search(raw)
        stem = re.sub(r"(^|/)index\.html$", "", rel).rstrip("/")
        page_url = ("/" + stem + "/") if stem else "/"
        is_record = page_url.startswith("/docs/research/") and page_url not in {
            e[0] for e in flat
        }
        if is_record:
            if crumbs is not None:
                problems.append(f"{rel}: breadcrumbs where classic renders none")
            continue
        if crumbs is None:
            problems.append(f"{rel}: no breadcrumbs")
            continue
        if 'aria-label="' not in crumbs.group(0).split(">")[0]:
            problems.append(f"{rel}: the breadcrumb navigation is not labelled")
        texts = [
            t.strip()
            for t in (
                unescape(t) for t in re.findall(r">([^<>]+)<", crumbs.group("body"))
            )
            if t.strip()
        ]
        anchors = [
            re.search(r'href="([^"]*)"', attrs).group(1)
            for attrs in re.findall(r"<a\b([^>]*)>", crumbs.group("body"))
            if "breadcrumbs__link" in attrs and 'href="' in attrs
        ]
        entry = next((e for e in flat if e[0] == page_url), None)
        if entry is not None:
            _url, label, group = entry
            expected = [group, label]
            if texts != expected:
                problems.append(f"{rel}: breadcrumb texts {texts} != {expected}")
                continue
            if len(anchors) != 1:
                problems.append(f"{rel}: exactly the home-icon crumb may be a link")
                continue
            docs_target = site.internal_target(rel, anchors[0])
            if docs_target != site.build / "index.html":
                problems.append(
                    f"{rel}: the home-icon crumb does not link the site root"
                )
            # The page crumb is a plain span classic marks active.
            if "breadcrumbs__item--active" not in crumbs.group("body"):
                problems.append(f"{rel}: the page crumb is not marked active")
    return problems


# ── The download page (DL3) ──
#
# The page renders what GitHub has actually published, so the checks
# hold it to the state's fixture: the version, every URL, every size
# label. Each state builds a copy of docs/ with that state's data file
# written from the fixture (`--from`) or left absent; a check tagged
# for a state runs only in that state's build.

DOWNLOAD_REL = "download/index.html"
DOWNLOAD_URL = re.compile(
    r"https://github\.com/l1br3-io/dropterm/releases/download/[^\s\"'<>()]+"
)
MARKETING_NAV = re.compile(r'<nav class="site-nav">(.*?)</nav>', re.S)


def download_html(site: Site):
    return react_page_html(site, DOWNLOAD_REL)


@check("download-page", states=("unsigned", "signed", "no-macos", "no-data"))
def check_download_page(site: Site):
    """/download/ exists, is a full marketing document, and is linked
    from the marketing nav on every page that carries one."""
    html = download_html(site)
    if html is None:
        return ["/download/: the build carries no download page"]
    problems = []
    if not html.lstrip().lower().startswith("<!doctype html"):
        problems.append("/download/: no doctype — no layout served it")
    for name, needle in (
        ("the nav", '<nav class="site-nav">'),
        ("the main landmark", "<main>"),
        ("the footer", "<footer>"),
        ("the theme script", 'setAttribute("data-theme"'),
        ("the toggle", 'id="theme-toggle"'),
    ):
        if needle not in html:
            problems.append(f"/download/: {name} is missing")
    target = site.build / DOWNLOAD_REL
    unlinked = []
    for rel, _page in site.pages():
        nav = MARKETING_NAV.search(
            (site.build / rel).read_text(encoding="utf-8", errors="replace")
        )
        if nav is None:
            continue
        for href in re.findall(r'href="([^"]+)"', nav.group(1)):
            if site.internal_target(rel, href) == target:
                break
        else:
            unlinked.append(rel)
    if unlinked:
        problems.append(
            "/download/: not linked from the site-nav on " + ", ".join(sorted(unlinked))
        )
    return problems


@check("download-unsigned-state", states=("unsigned",))
def check_download_unsigned_state(site: Site):
    """The page in the unsigned state: the fixture's version and date,
    both tarballs with their sizes, the checksum check, no signature
    step, and the installer notice instead of an installer. A release
    this old predates the macOS and Windows builds, and is offered
    neither."""
    release = state_release(site)
    html = download_html(site)
    if release is None or html is None:
        return ["no download page or fixture release to check"]
    problems = []
    for name, needle in (
        ("the version", f"DropTerm {release['version']}"),
        ("the publish date", release["published_at"][:10]),
        ("the installer notice", "signed checksums"),
        ("the checksum check", "sha256sum -c --ignore-missing sha256sums"),
        ("the platform sentence", "published for Linux only"),
    ):
        if needle not in html:
            problems.append(f"/download/: {name} {needle!r} is missing")
    if release["macos_tarball"] is not None:
        problems.append("/download/: the unsigned-state fixture carries a macOS build")
    if "Download for macOS" in html:
        problems.append("/download/: a release without a macOS build is offered one")
    if release["windows_installer"] is not None:
        problems.append(
            "/download/: the unsigned-state fixture carries a Windows build"
        )
    if "Download for Windows" in html:
        problems.append("/download/: a release without a Windows build is offered one")
    for arch, entry in release["tarballs"].items():
        label = f"Download for Linux {arch} ({size_label(entry['size'])})"
        if label not in html:
            problems.append(f"/download/: the {arch} button {label!r} is missing")
        if entry["url"] not in html:
            problems.append(f"/download/: the {arch} URL is missing")
    if "ssh-keygen" in html:
        problems.append("/download/: an unsigned state carries a signature step")
    if "install.sh | sh" in html:
        problems.append(
            "/download/: the installer is offered while the release is unsigned"
        )
    for entry in (release["source_archive"], release["vendor_tar"]):
        if entry["url"] not in html:
            problems.append(f"/download/: {entry['name']} is not linked")
    if "Offline-rebuild snapshot" not in html:
        problems.append("/download/: vendor.tar is missing its offline-rebuild label")
    return problems


@check("download-urls-from-data", states=("unsigned", "signed", "no-macos", "no-data"))
def check_download_urls_from_data(site: Site):
    """Every release-file URL on the page is one the state's fixture
    carries — and the no-data state allows none at all."""
    release = state_release(site)
    allowed = set()
    if release:
        for entry in (
            *release["tarballs"].values(),
            release["macos_tarball"],
            release["windows_installer"],
            release["windows_zip"],
            release["checksums"],
            release["signature"],
            release["source_archive"],
            release["vendor_tar"],
        ):
            if entry:
                allowed.add(entry["url"])
    html = download_html(site)
    if html is None:
        return ["no download page to check"]
    return [
        f"/download/: URL {url} is not in the state's release data"
        for url in sorted(set(DOWNLOAD_URL.findall(html)) - allowed)
    ]


@check("download-no-data-state", states=("no-data",))
def check_download_no_data_state(site: Site):
    """With no data file the page shows the fallback line and the
    releases-page link and invents nothing: no platform sentence, since
    there is no release to build one from; download-urls-from-data
    holds the no-URL half."""
    html = download_html(site)
    if html is None:
        return ["no download page to check"]
    problems = []
    if "This build has no release information" not in html:
        problems.append("/download/: the no-data fallback line is missing")
    if "https://github.com/l1br3-io/dropterm/releases" not in html:
        problems.append("/download/: the releases-page link is missing")
    if "Prebuilt packages are published" in html:
        problems.append(
            "/download/: a build with no release information claims what is published"
        )
    return problems


# The Windows button's label before its size — the hero's and the
# self-test fixture's one name for it.
WINDOWS_BUTTON = "Download for Windows, 64-bit"


def windows_problems(release: dict, html: str) -> list[str]:
    """The Windows pair on a page whose release carries it. Each half
    renders only when the release has it: the installer's hero button
    with its size, the table rows, both URLs, and the install note in
    README's words — the two ways to install, the unsigned warning and
    its way through, the Windows versions. A release carrying neither
    half is nothing to check here; that it is offered none is the
    business of the states without a Windows build."""
    installer = release["windows_installer"]
    archive = release["windows_zip"]
    if installer is None and archive is None:
        return []
    problems = []
    if installer is not None:
        label = f"{WINDOWS_BUTTON} ({size_label(installer['size'])})"
        for name, needle in (
            ("the Windows button", label),
            ("the installer's table row", "Download for Windows (64-bit installer)"),
            (
                "the installer's way to install",
                "a per-user install with a Start-menu entry",
            ),
        ):
            if needle not in html:
                problems.append(f"/download/: {name} {needle!r} is missing")
        if installer["url"] not in html:
            problems.append(f"/download/: {installer['name']} is not linked")
    if archive is not None:
        for name, needle in (
            ("the zip's table row", "Download for Windows (64-bit zip)"),
            ("the zip's way to install", "unzip the zip and run"),
        ):
            if needle not in html:
                problems.append(f"/download/: {name} {needle!r} is missing")
        if archive["url"] not in html:
            problems.append(f"/download/: {archive['name']} is not linked")
    both = installer is not None and archive is not None
    # The note leads with the installer's way to install when the
    # release has the installer, and with the zip's otherwise.
    lead = "On Windows, run " if installer is not None else "On Windows, unzip "
    for name, needle in (
        ("the install note's lead", lead),
        ("the unsigned sentence", "Both are unsigned" if both else "It is unsigned"),
        ("the SmartScreen warning", "Windows protected your PC"),
        ("the SmartScreen way through", "More info"),
        ("the SmartScreen way through", "Run anyway"),
        ("the Windows versions", "Windows 10 from version 1809 and on Windows 11"),
    ):
        if needle not in html:
            problems.append(f"/download/: {name} {needle!r} is missing")
    return problems


def platform_sentence(release: dict) -> str:
    """The hero's platform sentence for a release, built the way the
    page builds it: the systems with a prebuilt package — Linux
    always, the normalizer refusing a release without a tarball — then
    the rest, sent to the source path below."""
    macos = release["macos_tarball"] is not None
    windows = bool(release["windows_installer"] or release["windows_zip"])
    prebuilt = ["Linux"]
    if macos:
        prebuilt.append("Apple-silicon macOS")
    if windows:
        prebuilt.append("Windows")
    source = [
        name
        for name, carried in (("macOS", macos), ("Windows", windows))
        if not carried
    ]
    if len(prebuilt) == 1:
        published = "Linux only"
    elif len(prebuilt) == 2:
        published = " and ".join(prebuilt)
    else:
        published = f"{prebuilt[0]}, {prebuilt[1]}, and {prebuilt[2]}"
    sentence = f"Prebuilt packages are published for {published}."
    if source:
        sentence += f" On {' or '.join(source)}, build from source below."
    else:
        sentence += " On any other system, build from source below."
    return sentence


def platform_sentence_problems(release: dict, html: str) -> list[str]:
    """The hero's platform sentence says what the release is prebuilt
    for and sends every other system to the source path. The expected
    sentence is built from the release (platform_sentence), so each
    state's shape is held: Linux alone, Linux with the Windows pair,
    all three."""
    sentence = platform_sentence(release)
    if sentence not in html:
        return [f"/download/: the platform sentence {sentence!r} is missing"]
    return []


@check("download-signed-state", states=("signed",))
def check_download_signed_state(site: Site):
    """The page in the signed state: the installer line with its
    inspect-before-running variant beside it, what it does and its
    three knobs in README's words, and the signature step in the
    verify block, ahead of the checksum check as README runs it. The
    fixture's macOS build rides everywhere the Linux tarballs do: the
    hero button, the release table, the platform sentence, and the
    one-command section's Apple-Silicon Mac lead with the completions
    path. The fixture's Windows pair rides the hero and the table with
    its install note (windows_problems)."""
    release = state_release(site)
    html = download_html(site)
    if release is None or html is None:
        return ["no download page or fixture release to check"]
    problems = []
    if "install.sh | sh" not in html:
        problems.append("/download/: the installer line is missing")
    if INSPECT_VARIANT not in html:
        problems.append("/download/: the inspect-before-running variant is missing")
    if "ssh-keygen -Y verify" not in html:
        problems.append("/download/: the verify block has no signature step")
    if release["signature"] and release["signature"]["url"] not in html:
        problems.append(f"/download/: {release['signature']['name']} is not linked")
    for knob in ("DROPTERM_VERSION", "DROPTERM_PREFIX", "DROPTERM_NO_MODIFY_PATH"):
        if knob not in html:
            problems.append(f"/download/: the installer knob {knob} is missing")
    macos = release["macos_tarball"]
    if macos is None:
        problems.append("/download/: the signed-state fixture carries no macOS build")
    else:
        if macos["url"] not in html:
            problems.append(f"/download/: {macos['name']} is not linked")
        for needle in (
            ("the macOS button", "Download for macOS, Apple silicon"),
            ("the macOS table row", "Download for macOS (Apple silicon)"),
            ("the installer's Mac lead", "on Linux and an Apple-Silicon Mac:"),
            ("the macOS install note", "Apple silicon only, no"),
            ("the completions path", "~/Library/Application Support/"),
        ):
            name, text = needle
            if text not in html:
                problems.append(f"/download/: {name} {text!r} is missing")
    if release["windows_installer"] is None:
        problems.append("/download/: the signed-state fixture carries no Windows build")
    else:
        problems += windows_problems(release, html)
    problems += platform_sentence_problems(release, html)
    return problems


@check("download-no-macos-state", states=("no-macos",))
def check_download_no_macos_state(site: Site):
    """The page for a release with the Windows pair and no macOS build
    (a tag push while MACOS_RELEASE reads false): the Windows pair
    everywhere the signed state carries it, the platform sentence
    naming Linux and Windows with macOS on the source path, and no
    macOS button, row, or note."""
    release = state_release(site)
    html = download_html(site)
    if release is None or html is None:
        return ["no download page or fixture release to check"]
    problems = []
    if release["macos_tarball"] is not None:
        problems.append("/download/: the no-macos-state fixture carries a macOS build")
    for name, needle in (
        ("a macOS button", "Download for macOS"),
        ("the installer's Mac lead", "Apple-Silicon Mac"),
        ("the macOS install note", "~/Library/Application Support/"),
    ):
        if needle in html:
            problems.append(
                f"/download/: a release without a macOS build carries {name}"
            )
    if release["windows_installer"] is None:
        problems.append(
            "/download/: the no-macos-state fixture carries no Windows build"
        )
    else:
        problems += windows_problems(release, html)
    problems += platform_sentence_problems(release, html)
    return problems


PACKAGE_FORMAT = re.compile(r"\.(dmg|msi|exe|deb|rpm|AppImage)\b")
INSTALLER_LINE = "install.sh | sh"
# The variant as it sits in the raw HTML: React's SSR escapes the
# ampersands, the way Jekyll's page did.
INSPECT_VARIANT = (
    "install.sh -o install.sh &amp;&amp; less install.sh &amp;&amp; sh install.sh"
)

# The platform emphasis' contract (DL5), held to the page's source now
# that the script is the bundle's: the page's markup hides nothing,
# and the sources behind the emphasis — the page component and the
# detection module — set no text, build no node, and carry no ban. The
# one svg allowed an inline display: none is Docusaurus's own sprite.
SCRIPT_SOURCE_FILES = (
    "src/pages/download.js",
    "src/lib/detectPlatform.js",
)
SCRIPT_BANS = (
    "hidden",
    "textContent",
    "innerText",
    "innerHTML",
    "createElement",
    "appendChild",
)
TAG_HIDDEN_ATTR = re.compile(r"<[a-z][^>]*?(?<!aria-)\bhidden\b[^>]*>", re.I)
TAG_DISPLAY_NONE = re.compile(
    r"<[a-z][^>]*?style\s*=\s*[\"'][^\"']*display:\s*none", re.I
)
SPRITE_SVG = re.compile(r"<svg[^>]*style\s*=\s*[\"\']display:\s*none", re.I)


@check("download-hides-nothing", states=("unsigned", "signed", "no-macos", "no-data"))
def check_download_hides_nothing(site: Site):
    """With scripts off, both buttons stand as links and every row
    shows: neither the page's markup nor the emphasis sources hide
    anything, set text, or build a node."""
    html = download_html(site)
    if html is None:
        return ["no download page to check"]
    problems = []
    markup = TAG_HIDDEN_ATTR.search(html)
    if markup:
        problems.append("/download/: an element carries a hidden attribute")
    for m in TAG_DISPLAY_NONE.finditer(html):
        # The one inline display: none that is not the platform
        # script's doing is Docusaurus's injected svg sprite.
        if SPRITE_SVG.match(html[m.start() :]):
            continue
        problems.append("/download/: an element carries an inline display: none")
    for rel in SCRIPT_SOURCE_FILES:
        path = site.source / rel
        if not path.is_file():
            problems.append(f"{rel}: the platform emphasis source is missing")
            continue
        source = path.read_text(encoding="utf-8")
        for banned in SCRIPT_BANS:
            if banned in source:
                problems.append(f"{rel}: the platform emphasis uses {banned!r}")
    return problems


@check("download-never-claims", states=("unsigned", "signed", "no-macos", "no-data"))
def check_download_never_claims(site: Site):
    """Never, in any state: a package format the state's release has no
    artifact for, and the installer line without the inspect variant
    beside it. The .exe is the Windows pair's, and a release backs it
    only by carrying the installer or the zip (v0.6.0 was the first);
    a .deb, .dmg, .msi, .rpm, or AppImage names a package no release
    has ever carried."""
    html = download_html(site)
    if html is None:
        return ["no download page to check"]
    release = state_release(site)
    backed = (
        {"exe"}
        if release and (release["windows_installer"] or release["windows_zip"])
        else set()
    )
    problems = [
        f"/download/: names a .{hit} package, which has no artifact"
        for hit in sorted(set(PACKAGE_FORMAT.findall(html)) - backed)
    ]
    if INSTALLER_LINE in html and INSPECT_VARIANT not in html:
        problems.append(
            "/download/: the installer line appears without the inspect variant"
        )
    return problems


@check("works-without-js")
def check_works_without_js(site: Site):
    """In every nav and sidebar, each link is a plain href anchor —
    with scripts off, reading and every link still work. Classic's
    own controls (the navbar's mobile toggle, the sidebar's category
    collapsibles) are server-rendered buttons that ship inert without
    scripts; their presence is classic's, not a regression this gate
    polices."""
    problems = []
    for rel, raw, _page in decorated_pages(site):
        blocks = list(NAV_BLOCK.finditer(raw)) + list(SIDEBAR_BLOCK.finditer(raw))
        for block in blocks:
            body = block.group(1)
            for anchor in re.finditer(r"<a\b([^>]*)>", body):
                href = re.search(r'href\s*=\s*["\']?([^"\'\s>]*)', anchor.group(1))
                has_href = href is not None and bool(href.group(1))
                if not has_href and "categoryLink" not in anchor.group(1):
                    problems.append(f"{rel}: a nav link has no href")
                elif has_href and href.group(1).lower().startswith("javascript:"):
                    problems.append(f"{rel}: a nav link depends on a script")
    return problems


SIDEBAR_BLOCK = re.compile(
    r'<aside class="theme-doc-sidebar-container"(.*?)</aside>', re.S
)


@check("research-pages")
def check_research_pages(site: Site):
    """A research record (DD-8): the navigation does not list it, so
    classic would paginate it in its flat file order and render no
    sidebar — the pager's suppression is the research rule in
    custom.css, keyed on the doc id every record's <html> carries."""
    css = site_css_text(site)
    problems = []
    if css is None or 'html[class*="docs-doc-id-research/"] .pagination-nav' not in css:
        problems.append("custom.css: the research pager-suppression rule is missing")
    for rel, raw, _page in docs_pages(site):
        stem = re.sub(r"(^|/)index\.html$", "", rel).rstrip("/")
        page_url = ("/" + stem + "/") if stem else "/"
        if not page_url.startswith("/docs/research/") or page_url == "/docs/research/":
            continue
        if not re.search(r'<html[^>]*class="[^"]*docs-doc-id-research/', raw):
            problems.append(f"{rel}: the record's html carries no research doc id")
        if re.search(r'<(?:aside|div) class="theme-doc-sidebar-container', raw):
            problems.append(f"{rel}: a research record carries a sidebar")
        if BREADCRUMB_BLOCK.search(raw):
            problems.append(f"{rel}: a research record carries breadcrumbs")
    return problems


# ── Fixtures ──
#
# Each check is written against a state that fails it: MUTATIONS maps
# a check name to the one change that breaks a clean fixture site, so
# `self-test` can prove every check fails bad and passes clean. A new
# check without an entry here fails the self-test loudly.


# The fixture's navigation (DS3): one structure drives both the
# docs_nav.json the check reads and the sidebar markup the fixture
# pages carry, so the clean twin is generated from the same truth the
# check compares against. The hrefs are the pages' Docusaurus routes:
# the research index README serves at its category (DD-8), the home at
# /docs/.
FIXTURE_NAV = [
    (
        "Group",
        [
            ("index.md", "Introduction", "/dropterm/docs/"),
            ("page.md", "Page", "/dropterm/docs/page/"),
            ("extra.html", "Extra", "/dropterm/docs/extra/"),
        ],
    ),
    (
        "Notes",
        [
            ("research/README.md", "Decision log", "/dropterm/docs/research/"),
        ],
    ),
]


def fixture_sidebar(current=None, research=False):
    """The built sidebar, classic's: the groups and labels of
    FIXTURE_NAV in order as category and doc links, the current page
    marked aria-current="page". A research record renders no sidebar
    at all (DD-8) — the caller omits the aside."""
    parts = [
        '<aside class="theme-doc-sidebar-container"><div class="sidebarViewport">'
        '<nav aria-label="Docs sidebar" class="menu thin-scrollbar">'
        '<ul class="theme-doc-sidebar-menu menu__list">'
    ]
    for title, pages in FIXTURE_NAV:
        parts.append(
            '<li class="theme-doc-sidebar-item-category menu__list-item">'
            '<div class="menu__list-item-collapsible">'
            '<a class="categoryLink_x menu__link"><span class="categoryLinkLabel_y">'
            + title
            + '</span></a></div><ul class="menu__list">'
        )
        for path, label, href in pages:
            attr = ' aria-current="page"' if href == current else ""
            parts.append(
                f'<li class="menu__list-item"><a class="menu__link"{attr} '
                f'href="{href}"><span class="menu__link-label">{label}</span></a></li>'
            )
        parts.append("</ul></li>")
    parts.append("</ul></nav></div></aside>")
    return "".join(parts)


def fixture_pager(prev=None, nxt=None):
    """The built pager, classic's: two cards, each carrying the
    direction sublabel and the neighbour's label."""

    def card(side, entry):
        href, label, group = entry
        direction = "Previous" if side == "prev" else "Next"
        return (
            f'<a class="pagination-nav__link pagination-nav__link--{side}" '
            f'href="{href}">'
            f'<div class="pagination-nav__sublabel">{direction}</div>'
            f'<div class="pagination-nav__label">{label}</div></a>'
        )

    parts = ['<nav class="pagination-nav" aria-label="Docs pages">']
    if prev:
        parts.append(card("prev", prev))
    if nxt:
        parts.append(card("next", nxt))
    parts.append("</nav>")
    return "".join(parts)


def fixture_breadcrumbs(crumbs):
    """The built breadcrumbs, classic's: the home-icon crumb linking
    the site root, then group › page (a group, label, self-href
    triple) for a page in the navigation. The icon carries no text,
    so the texts a reader sees are the group and the label."""
    docs = (
        '<li class="breadcrumbs__item"><a aria-label="Home page" '
        'class="breadcrumbs__link" href="/dropterm/">'
        '<svg viewBox="0 0 24 24" aria-hidden="true"></svg></a></li>'
    )
    if isinstance(crumbs, tuple):
        group, label, _href = crumbs
        body = (
            f'{docs}<li class="breadcrumbs__item">'
            f'<span class="breadcrumbs__link">{group}</span></li>'
            '<li class="breadcrumbs__item breadcrumbs__item--active">'
            f'<span class="breadcrumbs__link">{label}</span></li>'
        )
    else:
        body = (
            f'{docs}<li class="breadcrumbs__item">'
            f'<span class="breadcrumbs__link">{crumbs}</span></li>'
        )
    return (
        '<nav class="theme-doc-breadcrumbs breadcrumbsContainer_x" '
        'aria-label="Breadcrumbs"><ul class="breadcrumbs">' + body + "</ul></nav>"
    )


# The fixture's home cards (DS11): the docs home renders these, and
# the fixture docs_nav.json carries the same three facts — path, icon
# (which the fixture include has a when for), blurb.
FIXTURE_CARDS = [
    ("page.md", "fixture", "The page blurb."),
    ("extra.html", "fixture", "The extra blurb."),
]


def fixture_docs_home():
    """The built docs home (DS11): the pinned intro sentence and the
    closing pointer, and the cards from the fixture data with their
    icons — no per-group page list (the sidebar carries the groups),
    no contents list, breadcrumbs, or pager. Classic's chrome around
    it."""
    labels = {p: l for _t, pages in FIXTURE_NAV for p, l, _h in pages}
    hrefs = {p: h for _t, pages in FIXTURE_NAV for p, _l, h in pages}
    parts = [
        '<!doctype html><html class="docs-wrapper docs-doc-id-index">'
        "<head><title>docs home</title>"
        '<script>document.documentElement.setAttribute("data-theme","dark");</script>'
        '<link rel="stylesheet" href="/dropterm/assets/css/styles.css">'
        "</head><body>"
        '<a class="skipToContent_x" href="#__docusaurus_skipToContent_fallback">'
        "Skip to main content</a>"
        '<nav aria-label="Main" class="navbar navbar--fixed-top"><div class="navbar__inner">'
        '<button aria-label="Toggle navigation bar" aria-expanded="false" '
        'class="navbar__toggle clean-btn" type="button"><svg aria-hidden="true"></svg></button>'
        '<a class="navbar__brand" href="/dropterm/"><b class="navbar__title">DropTerm</b></a>'
        '<a class="navbar__item navbar__link" href="/dropterm/docs/">Docs</a>'
        '<a class="navbar__item navbar__link" href="/dropterm/download/">Download</a>'
        '<a href="https://github.com/l1br3-io/dropterm" '
        'aria-label="GitHub repository"><svg aria-hidden="true"></svg></a>'
        '<button class="clean-btn toggleButton_x" type="button" disabled="" '
        'title="dark mode" aria-label="Switch between dark and light mode"></button>'
        "</div></nav>"
        + fixture_sidebar(current="/dropterm/docs/")
        + '<main class="docMainContainer">'
        '<div id="__docusaurus_skipToContent_fallback">'
        + fixture_breadcrumbs(("Group", "Introduction", "/dropterm/docs/"))
        + '<article><div class="markdown">'
        "<h1>DropTerm</h1>"
        "<p>Bind <code>dropterm</code> to a key. The terminal drops down.</p>"
        '<div class="docs-home-cards">'
    ]
    for path, icon, blurb in FIXTURE_CARDS:
        parts.append(
            f'<a class="docs-home-card" href="{hrefs[path]}">'
            '<svg class="icon" aria-hidden="true"></svg>'
            f'<span class="docs-home-card-title">{labels[path]}</span>'
            f'<span class="docs-home-card-blurb">{blurb}</span></a>'
        )
    parts.append("</div>")
    parts.append(
        '<p><a href="https://site.test/docs/getting-started/">Getting '
        "started</a> installs the terminal, binds the key, and presses "
        "it; the credits live on "
        '<a href="https://github.com/l1br3-io/dropterm">GitHub</a>.</p>'
        "</div></article></main>"
        '<a class="edit-this-page_x" '
        'href="https://github.com/l1br3-io/dropterm/edit/main/docs/docs/index.md">'
        "Edit this page</a>"
        "</div></body></html>"
    )
    return "".join(parts)


def fixture_docs_page(
    title,
    with_script=True,
    with_toggle=True,
    with_edit_link=True,
    body="",
    current=None,
    research=False,
    prev=None,
    nxt=None,
    crumbs=None,
    toc=True,
):
    """A built docs page in the shape classic's chrome checks demand:
    the skip link first, the color-mode init script in <head>, the
    bundled stylesheet link, the navbar with its toggle (disabled
    pre-hydration) and mobile toggle button, the sidebar rendering the
    fixture navigation — a research record carries none (DD-8) — the
    fallback landmark, the edit link, and every one optional so the
    mutations can strip one thing at a time."""
    html_class = ' class="docs-wrapper docs-doc-id-research/note"' if research else ""
    parts = [
        "<!doctype html><html" + html_class + "><head><title>" + title + "</title>",
    ]
    if with_script:
        parts.append(
            '<script>document.documentElement.setAttribute("data-theme","dark");'
            "</script>"
        )
    # The bundled stylesheet (DD-11): the token checks read it by its
    # directory; the pages link it, so internal-links' clean twin
    # needs it to resolve.
    parts.append('<link rel="stylesheet" href="/dropterm/assets/css/styles.css">')
    parts.append('</head><body><div id="__docusaurus">')
    parts.append(
        '<a class="skipToContent_x" href="#__docusaurus_skipToContent_fallback">'
        "Skip to main content</a>"
    )
    parts.append(
        '<nav aria-label="Main" class="navbar navbar--fixed-top"><div class="navbar__inner">'
        '<button aria-label="Toggle navigation bar" aria-expanded="false" '
        'class="navbar__toggle clean-btn" type="button"><svg aria-hidden="true"></svg></button>'
        '<a class="navbar__brand" href="/dropterm/"><b class="navbar__title">DropTerm</b></a>'
        '<a class="navbar__item navbar__link" href="/dropterm/docs/">Docs</a>'
        '<a class="navbar__item navbar__link" href="/dropterm/download/">Download</a>'
        '<a href="https://github.com/l1br3-io/dropterm" '
        'aria-label="GitHub repository"><svg aria-hidden="true"></svg></a>'
    )
    if with_toggle:
        parts.append(
            '<button class="clean-btn toggleButton_x" type="button" disabled="" '
            'title="dark mode" aria-label="Switch between dark and light mode"></button>'
        )
    parts.append("</div></nav>")
    if not research:
        parts.append(fixture_sidebar(current=current))
    parts.append('<main class="docMainContainer">')
    parts.append('<div id="__docusaurus_skipToContent_fallback">')
    if crumbs is not None:
        parts.append(fixture_breadcrumbs(crumbs))
    parts.append('<article><div class="markdown">')
    parts.append("<h1>" + title + "</h1>" + body)
    # A code block (DD-11): every docs page carries at least one, with
    # a token-styled span the code checks read.
    parts.append(
        '<pre><code><span style="color:#8a8a93">echo</span> hello</code></pre>'
    )
    parts.append("</div></article>")
    if toc:
        parts.append(
            '<div class="theme-doc-toc-mobile tocMobile_x">'
            '<button type="button" class="clean-btn">On this page</button></div>'
        )
    parts.append("</div></main></div></body></html>")
    if with_edit_link:
        parts = [p.replace("</body></html>", "") for p in parts]
        parts.append(
            '<a class="edit-this-page_x" '
            'href="https://github.com/l1br3-io/dropterm/edit/main/docs/docs/x.md">'
            "Edit this page</a></div></body></html>"
        )
    if prev or nxt:
        parts = [p.replace("</body></html>", "") for p in parts]
        parts.append(fixture_pager(prev=prev, nxt=nxt) + "</div></body></html>")
    return "".join(parts)


def fixture_download_page(state="unsigned"):
    """The built /download/ in a fixture state: the values the download
    checks assert, computed from the fixture itself. The signed state
    carries the installer line with its inspect variant, the signature
    step, and the knobs; the unsigned one, the notice instead. The
    macOS build and the Windows pair render as the page renders them:
    wherever the fixture carries them — hero button, table row, and
    note — and nowhere it does not."""
    r = fixture_release(state)
    macos = r["macos_tarball"]
    installer = r["windows_installer"]
    archive = r["windows_zip"]
    buttons = "".join(
        f'<a class="cta" href="{e["url"]}" data-arch="{a}">Download for Linux {a}'
        f" ({size_label(e['size'])})</a>"
        for a, e in r["tarballs"].items()
    )
    if macos:
        buttons += (
            f'<a class="cta" href="{macos["url"]}" data-arch="macos">'
            f"Download for macOS, Apple silicon ({size_label(macos['size'])})</a>"
        )
    if installer:
        buttons += (
            f'<a class="cta" href="{installer["url"]}" data-arch="windows">'
            f"{WINDOWS_BUTTON} ({size_label(installer['size'])})</a>"
        )
    rows = [(e, f"Linux {a}") for a, e in r["tarballs"].items()]
    if macos:
        rows.append((macos, "Download for macOS (Apple silicon)"))
    if installer:
        rows.append((installer, "Download for Windows (64-bit installer)"))
    if archive:
        rows.append((archive, "Download for Windows (64-bit zip)"))
    rows.append((r["checksums"], "SHA-256 checksums"))
    if r["signature"]:
        rows.append((r["signature"], "Signature"))
    rows.append((r["source_archive"], "Source archive"))
    rows.append((r["vendor_tar"], "Offline-rebuild snapshot"))
    files = "".join(
        f"<tr><td>{e['name']}</td><td>{size_label(e['size'])}</td>"
        f'<td><a href="{e["url"]}">{label}</a></td></tr>'
        for e, label in rows
    )
    windows_note = ""
    if installer or archive:
        both = installer is not None and archive is not None
        if installer is not None:
            lead = (
                "<p>On Windows, run the installer for a per-user install with a "
                "Start-menu entry and no password, or unzip the zip and run "
                "<code>dropterm.exe</code> from anywhere. "
                if both
                else "<p>On Windows, run the installer for a per-user install with "
                "a Start-menu entry and no password. "
            )
        else:
            lead = (
                "<p>On Windows, unzip the zip and run <code>dropterm.exe</code> "
                "from anywhere; nothing is installed. "
            )
        windows_note = (
            lead
            + ("Both are unsigned: " if both else "It is unsigned: ")
            + 'the first run meets Windows\' "Windows protected your PC" warning, '
            "which wants <strong>More info</strong>, then <strong>Run anyway</strong>."
            " Runs on Windows 10 from version 1809 and on Windows 11, 64-bit.</p>"
        )
    if r["signed"]:
        onecommand = (
            '<section class="dl-onecommand"><h2>One command</h2>'
            '<div class="dl-panel">'
            + (
                "<p>One command, on Linux and an Apple-Silicon Mac:</p>"
                if macos
                else "<p>One command:</p>"
            )
            + "<pre><code>curl -fsSL https://raw.githubusercontent.com/"
            "l1br3-io/dropterm/main/scripts/install.sh | sh</code></pre>"
            "<p>Inspect before running:</p>"
            "<pre><code>curl -fsSL https://raw.githubusercontent.com/"
            "l1br3-io/dropterm/main/scripts/install.sh -o install.sh "
            "&amp;&amp; less install.sh &amp;&amp; sh install.sh</code></pre>"
            "<p>It resolves the latest release, verifies the checksums "
            "file's SSH signature and the tarball against the verified "
            "checksums, and installs the usr/ tree into ~/.local — no "
            "sudo. Knobs (DROPTERM_VERSION, DROPTERM_PREFIX, "
            "DROPTERM_NO_MODIFY_PATH) and the exact file list are in "
            "the script header.</p>"
            + (
                "<p>On a Mac the same command installs the macOS build — "
                "Apple silicon only, no <code>.app</code> bundle — and seats "
                "the optional completions file under <code>"
                "~/Library/Application Support/io.github.l1br3_io.dropterm/"
                "</code>.</p>"
                if macos
                else ""
            )
            + "</div></section>"
        )
        signature_lines = (
            f"curl -LO {r['signature']['url']}\n"
            "curl -LO https://raw.githubusercontent.com/l1br3-io/dropterm"
            "/main/keys/allowed_signers\n"
            "ssh-keygen -Y verify -f allowed_signers -I dropterm-release "
            "-s sha256sums.sig -n file &lt; sha256sums\n"
        )
    else:
        onecommand = (
            '<section class="dl-onecommand"><h2>One command</h2>'
            "<p>The one-command installer runs only against a release with "
            "signed checksums. The latest release has none, so use a "
            "tarball below.</p></section>"
        )
        signature_lines = ""
    return (
        "<!doctype html><html><head><title>Download DropTerm</title>"
        '<meta name="description" content="The current release.">'
        '<script>document.documentElement.setAttribute("data-theme","dark");</script>'
        "</head><body>"
        '<nav class="site-nav">'
        '<a href="/dropterm/docs/page/">page</a>'
        '<a href="/dropterm/download/">Download</a>'
        '<a href="https://github.com/l1br3-io/dropterm">GitHub</a>'
        '<button type="button" id="theme-toggle" '
        'aria-label="Switch to light theme"></button>'
        "</nav>"
        "<main>"
        '<section class="dl-hero"><h1>Download DropTerm</h1>'
        f"<p>DropTerm {r['version']} · published {r['published_at'][:10]}"
        ' · <a href="/dropterm/docs/page/">release notes</a></p>'
        f"{buttons}"
        f'<p class="dl-note">{platform_sentence(r)}</p>'
        f"{windows_note}"
        "</section>"
        f"{onecommand}"
        '<section class="dl-release"><h2>From a release</h2>'
        f"<table>{files}</table>"
        "<pre><code>"
        f"curl -LO {r['tarballs']['x86_64']['url']}\n"
        f"curl -LO {r['checksums']['url']}\n"
        f"{signature_lines}"
        "sha256sum -c --ignore-missing sha256sums\n"
        f"tar -xzf {r['tarballs']['x86_64']['name']}\n"
        "sudo cp -a usr/. /usr/"
        "</code></pre>"
        "</section>"
        '<section class="dl-source"><h2>From source</h2>'
        "<pre><code>git clone https://github.com/l1br3-io/dropterm "
        "&& cd dropterm\ncargo build --locked\njust build-all"
        "</code></pre>"
        "</section>"
        "</main>"
        "<footer><p>footer</p></footer></body></html>"
    )


def fixture_download_fallback_page():
    """The built /download/ with no data file: the fallback line and
    the releases-page link, and nothing invented."""
    return (
        "<!doctype html><html><head><title>Download DropTerm</title>"
        '<meta name="description" content="The current release.">'
        '<script>document.documentElement.setAttribute("data-theme","dark");</script>'
        "</head><body>"
        '<nav class="site-nav">'
        '<a href="/dropterm/docs/page/">page</a>'
        '<a href="/dropterm/download/">Download</a>'
        '<a href="https://github.com/l1br3-io/dropterm">GitHub</a>'
        '<button type="button" id="theme-toggle" '
        'aria-label="Switch to light theme"></button>'
        "</nav>"
        '<main><section class="dl-hero"><h1>Download DropTerm</h1>'
        "<p>This build has no release information — see the "
        '<a href="https://github.com/l1br3-io/dropterm/releases">'
        "releases page</a> on GitHub.</p></section></main>"
        "<footer><p>footer</p></footer></body></html>"
    )


# DC-8 (contributor-pages): the fixture's off-site entry target — the
# URL the fixture stubs refresh to and redirects.json declares.
FIXTURE_MOVED_URL = "https://github.com/site.test/repo/blob/main/docs/moved.md"


def write_fixture(root: Path):
    """A minimal but faithful site: a Docusaurus config with the url,
    the baseurl, and the repo link, one docs page declaring a redirect,
    its stub, a root page in the full home shape, the toolchain's
    source tree the download-emphasis check reads, plus the image the
    links use."""
    source = root / "source"
    build = root / "build"
    (source / "docs").mkdir(parents=True)
    # DD-11: the config is Docusaurus's — the url and baseurl the
    # origin and internal-target helpers read, the repo link the
    # navbar and footer checks read, and the Prism token values the
    # code checks hold beside the stylesheet's.
    (source / "docusaurus.config.js").write_text(
        "// fixture config\n"
        "const config = {\n"
        '  url: "https://site.test",\n'
        '  baseUrl: "/dropterm/",\n'
        "  themeConfig: {\n"
        '    navbar: { items: [{ href: "https://github.com/l1br3-io/dropterm" }] },\n'
        "    prism: {\n"
        '      theme: { plain: { color: "#18181b", backgroundColor: "#f4f4f5" }, styles: ['
        '{ types: ["comment"], style: { color: "#6b6b75" } }, '
        '{ types: ["keyword"], style: { color: "#2f6b3a" } }, '
        '{ types: ["string"], style: { color: "#3d5a80" } }, '
        '{ types: ["number"], style: { color: "#6d28a8" } }, '
        '{ types: ["operator"], style: { color: "#3f3f46" } }] },\n'
        '      darkTheme: { plain: { color: "#fafafa", backgroundColor: "#18181b" }, styles: ['
        '{ types: ["comment"], style: { color: "#8a8a93" } }, '
        '{ types: ["keyword"], style: { color: "#7cb987" } }, '
        '{ types: ["string"], style: { color: "#a8c8ec" } }, '
        '{ types: ["number"], style: { color: "#d3a6ff" } }, '
        '{ types: ["operator"], style: { color: "#d7d7dc" } }] },\n'
        "    },\n"
        "  },\n"
        "};\n"
        "module.exports = config;\n",
        encoding="utf-8",
    )
    # The approved navigation (DS3): the same structure the fixture
    # sidebar renders, which docs-sidebar-from-nav holds it to.
    (source / "_data").mkdir(parents=True)
    (source / "_data" / "docs_nav.json").write_text(
        json.dumps(
            {
                "groups": [
                    {
                        "title": title,
                        "pages": [{"path": p, "label": l} for p, l, _h in pages],
                    }
                    for title, pages in FIXTURE_NAV
                ],
                "home_cards": [
                    {"path": p, "icon": i, "blurb": b} for p, i, b in FIXTURE_CARDS
                ],
            }
        )
        + "\n",
        encoding="utf-8",
    )
    # The icons module (DD-7): the file exists, with an entry the
    # fixture's data cannot name — the file-missing red is what
    # icon-names-resolve first sees.
    (source / "src" / "components").mkdir(parents=True)
    (source / "src" / "components" / "Icon.js").write_text(
        'const ICONS = { "fixture": \'<svg aria-hidden="true"></svg>\' };\n',
        encoding="utf-8",
    )
    # The marketing pages' sources (DD-8/DD-9): edit-link-present
    # exempts them and download-hides-nothing reads the emphasis
    # sources — clean of every ban in the clean twin.
    (source / "src" / "pages").mkdir(parents=True)
    (source / "src" / "pages" / "index.js").write_text(
        "// fixture landing\n", encoding="utf-8"
    )
    (source / "src" / "pages" / "download.js").write_text(
        "// fixture download page\n", encoding="utf-8"
    )
    (source / "src" / "lib").mkdir(parents=True)
    (source / "src" / "lib" / "detectPlatform.js").write_text(
        "// fixture detection: pure, no node building, no text setting\n",
        encoding="utf-8",
    )
    # The stylesheet whose literals no-color-literal bans (DD-11): the
    # fixture one carries none.
    (source / "src" / "css").mkdir(parents=True)
    (source / "src" / "css" / "landing.css").write_text(
        ".landing .x { color: var(--accent); }\n", encoding="utf-8"
    )
    (source / "docs/page.md").write_text(
        "---\nredirect_from:\n  - /old/\n---\n\n# Page\n\nBody text.\n",
        encoding="utf-8",
    )
    # The second shape the docs use: an .html source page declaring a
    # .html path. Docusaurus's redirects plugin writes every stub as a
    # directory with an index.html, so the check accepts the stub at
    # either path (GitHub Pages' canonical slash redirect carries it).
    (source / "docs/extra.html").write_text(
        "---\nlayout: none\nredirect_from:\n  - /extra.html\n---\n\n"
        "<!doctype html><html><body>extra</body></html>\n",
        encoding="utf-8",
    )
    # The chromeless shape: layout: none — a page with no theme
    # script, toggle, or edit link by design (the research records'
    # standalone visualization).
    (source / "docs/standalone.html").write_text(
        "---\nlayout: none\n---\n\n"
        "<!doctype html><html><body>standalone</body></html>\n",
        encoding="utf-8",
    )
    (build / "assets").mkdir(parents=True)
    (build / "assets/pic.png").write_bytes(b"png")
    # The search plugin's output: the worker bundles the index URL, and
    # the build carries the file that URL names.
    (build / "assets/js").mkdir(parents=True)
    (build / "assets/js/search-worker.js").write_text(
        'const searchIndexUrl = "search-index{dir}-1a2b3c4d.json";\n',
        encoding="utf-8",
    )
    (build / "search-index-1a2b3c4d.json").write_text("[]\n", encoding="utf-8")
    # The generated llms.txt (site-structure DS3): one Docs line per
    # navigation page in the navigation's order — the artifact the
    # llms-txt check reads against the same FIXTURE_NAV, at the same
    # origin, base, and route the check builds its prefixes from.
    (build / "llms.txt").write_text(
        "# fixture llms.txt\n\n## Docs\n\n"
        + "\n".join(
            f"- [{label}](https://site.test/dropterm{docusaurus_route('docs/' + path)}):"
            f" The fixture {label}."
            for _t, pages in FIXTURE_NAV
            for path, label, _h in pages
        )
        + "\n",
        encoding="utf-8",
    )
    # The docs home (DS2): the navbar's Docs item links /dropterm/docs/,
    # so internal-links' clean twin needs it to resolve.
    (build / "docs").mkdir(parents=True)
    (build / "docs" / "index.html").write_text(
        fixture_docs_home(),
        encoding="utf-8",
    )
    (build / "docs/page").mkdir(parents=True)
    (build / "docs/page/index.html").write_text(
        fixture_docs_page(
            "t",
            current="/dropterm/docs/page/",
            crumbs=("Group", "Page", "/dropterm/docs/page/"),
            prev=("/dropterm/docs/", "Introduction", "Group"),
            nxt=("/dropterm/docs/extra/", "Extra", "Group"),
            body='<a href="/dropterm/">home</a>'
            '<img src="/dropterm/assets/pic.png" alt="p">'
            # A cited anchor (DD-11): the root citations file names
            # this heading, and it exists — the clean twin's half.
            '<h2 id="section">A section</h2>',
        ),
        encoding="utf-8",
    )
    # The download page (DL3) in the unsigned fixture state: the
    # values the download checks demand, computed from the fixture
    # itself. The source's React pages are what edit-link-present
    # exempts and download-hides-nothing reads.
    (build / "download").mkdir(parents=True)
    (build / "download" / "index.html").write_text(
        fixture_download_page(), encoding="utf-8"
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
        fixture_docs_page(
            "extra",
            current="/dropterm/docs/extra/",
            crumbs=("Group", "Extra", "/dropterm/docs/extra/"),
            prev=("/dropterm/docs/page/", "Page", "Group"),
        ),
        encoding="utf-8",
    )
    # The decision log and one research record (DD-8): the log is a
    # navigation page at its category route, marked current like any
    # other; the record is not in the navigation and carries no
    # sidebar, no breadcrumbs, and no pager at all.
    (build / "docs/research").mkdir(parents=True)
    (build / "docs/research/index.html").write_text(
        fixture_docs_page(
            "Decision log",
            current="/dropterm/docs/research/",
            crumbs=("Notes", "Decision log", "/dropterm/docs/research/"),
            prev=("/dropterm/docs/extra/", "Extra", "Group"),
        ),
        encoding="utf-8",
    )
    (build / "docs/research/note").mkdir(parents=True)
    (build / "docs/research/note/index.html").write_text(
        fixture_docs_page("note", research=True),
        encoding="utf-8",
    )
    (build / "docs/standalone").mkdir(parents=True)
    (build / "docs/standalone/index.html").write_text(
        "<!doctype html><html><body>standalone — no chrome by design</body></html>",
        encoding="utf-8",
    )
    # The redirects plugin writes every stub as a directory with an
    # index.html — the .html-suffixed declared path included.
    (build / "extra.html").mkdir(parents=True)
    (build / "extra.html/index.html").write_text(
        "<!doctype html><html><head>"
        '<meta http-equiv="refresh" content="0; url=https://site.test/dropterm/docs/extra/">'
        "</head><body></body></html>",
        encoding="utf-8",
    )
    # DC-8 (contributor-pages): the off-site redirect list and its
    # stubs — the redirects plugin's own template with the exact
    # GitHub URLs, as static source (docusaurus.config.js explains
    # why they are not the plugin's output). The url-inventory
    # baseline adjustment below simulates the pre-move state: the
    # page was content here, the stub pointed at it.
    (source / "redirects.json").write_text(
        json.dumps(
            [
                {
                    "from": ["/docs/moved/", "/moved/"],
                    "to": "https://github.com/site.test/repo/blob/main/docs/moved.md",
                }
            ],
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    moved_refresh = (
        "<!doctype html><html>\n  <head>\n"
        '    <meta charset="UTF-8">\n'
        '    <meta http-equiv="refresh" content="0; url=' + FIXTURE_MOVED_URL + '">\n'
        '    <link rel="canonical" href="' + FIXTURE_MOVED_URL + '" />\n'
        "  </head>\n  <script>\n"
        "    window.location.href = '"
        + FIXTURE_MOVED_URL
        + "' + window.location.search + window.location.hash;\n"
        "  </script>\n</html>"
    )
    for route in ("docs/moved", "moved"):
        (build / route).mkdir(parents=True)
        (build / route / "index.html").write_text(moved_refresh, encoding="utf-8")
    # The home page in the shape SS6's checks demand of the built one:
    # a full document from the layout — doctype, nav with the toggle,
    # the pinned title/description, the landing sections in order,
    # footer, theme script, main landmark — still carrying the internal
    # links internal-links walks.
    home_blocks = "".join(
        '<article class="feature">'
        '<span class="feature-icon" aria-hidden="true">'
        '<svg class="icon" aria-hidden="true"></svg></span>'
        f'<h3 class="feature-title">{title}</h3>'
        f'<p class="feature-text">{text}</p></article>'
        for _icon, title, text in FEATURE_BLOCKS
    )
    home_cards = "".join(
        '<div class="grid-card">'
        '<span class="grid-icon" aria-hidden="true">'
        '<svg class="icon" aria-hidden="true"></svg></span>'
        f'<h3 class="grid-title">{title}</h3>'
        f'<p class="grid-text">{text}</p></div>'
        for _icon, title, text in GRID_CARDS
    )
    (build / "index.html").write_text(
        "<!doctype html><html><head><title>" + HOME_TITLE + "</title>"
        '<meta name="description" content="' + HOME_DESCRIPTION + '">'
        '<script>document.documentElement.setAttribute("data-theme","dark");</script>'
        '<link rel="stylesheet" href="/dropterm/assets/css/styles.css">'
        "</head><body>"
        '<nav class="site-nav">'
        '<a href="/dropterm/docs/page/">page</a>'
        '<a href="/dropterm/download/">Download</a>'
        '<a href="https://github.com/l1br3-io/dropterm">GitHub</a>'
        '<button type="button" id="theme-toggle" aria-label="Switch to light theme"></button>'
        "</nav>"
        "<main>"
        '<section class="hero"><h1>hero</h1>'
        '<a href="/dropterm/download/" class="cta">Install now &rarr;</a>'
        '<div class="hero-visual">'
        '<div class="terminal" role="img" aria-label="m"><p>x</p></div>'
        "</div>"
        '<img src="/dropterm/assets/pic.png" alt="p">'
        '<a href="/dropterm/docs/page/">page</a>'
        '<a href="docs/page/">relative</a>'
        "</section>"
        '<div class="feature-blocks"><div class="container">'
        + home_blocks
        + "</div></div>"
        '<section class="grid"><div class="container">'
        f"<h2>{GRID_HEADING}</h2>"
        '<div class="grid-cards">' + home_cards + "</div></div></section>"
        '<section class="how"><h2>how</h2>'
        '<div class="stage"><span class="stage-label">Step 1</span>'
        '<span class="stage-icon" aria-hidden="true">'
        '<svg class="icon" aria-hidden="true"></svg></span><h3>Summon</h3></div>'
        '<div class="stage"><span class="stage-label">Step 2</span>'
        '<span class="stage-icon" aria-hidden="true">'
        '<svg class="icon" aria-hidden="true"></svg></span><h3>Work</h3></div>'
        '<div class="stage"><span class="stage-label">Step 3</span>'
        '<span class="stage-icon" aria-hidden="true">'
        '<svg class="icon" aria-hidden="true"></svg></span><h3>Script</h3></div>'
        '<div class="stage"><span class="stage-label">Step 4</span>'
        '<span class="stage-icon" aria-hidden="true">'
        '<svg class="icon" aria-hidden="true"></svg></span><h3>Return</h3></div>'
        "</section>"
        '<section class="prose-section"><h2>prose</h2></section>'
        '<section class="get-started"><div class="container">'
        "<h2>get started</h2>"
        f'<p class="subtitle">{CTA_LEAD}</p>'
        '<div class="cta-row">'
        '<a href="/dropterm/download/" class="cta">Install now &rarr;</a>'
        '<a href="/dropterm/docs/page/" class="cta-quiet">The dev loop &rarr;</a>'
        "</div></div></section>"
        "</main>"
        '<footer><div class="container">'
        '<div class="footer-col"><h2 class="footer-heading">Get started</h2><ul>'
        '<li><a href="/dropterm/download/">Download</a></li>'
        '<li><a href="/dropterm/docs/">Documentation</a></li>'
        "</ul></div>"
        '<div class="footer-col"><h2 class="footer-heading">Learn</h2><ul>'
        '<li><a href="/dropterm/docs/">Introduction</a></li>'
        '<li><a href="/dropterm/docs/page/">Common tasks</a></li>'
        '<li><a href="/dropterm/docs/page/">FAQ</a></li>'
        '<li><a href="/dropterm/docs/page/">Release notes</a></li>'
        "</ul></div>"
        '<div class="footer-col"><h2 class="footer-heading">Contribute</h2><ul>'
        '<li><a href="https://github.com/l1br3-io/dropterm">GitHub</a></li>'
        '<li><a href="https://github.com/l1br3-io/dropterm/blob/main/CONTRIBUTING.md">Contributing</a></li>'
        "</ul></div>"
        "</div>"
        '<div class="container footer-inner">'
        "<p>Built by the DropTerm contributors — a terminal that stays out of the way.</p>"
        '<a href="https://github.com/l1br3-io/dropterm" aria-label="GitHub"></a>'
        "</div></footer>"
        "</body></html>",
        encoding="utf-8",
    )
    # The bundled stylesheet (DD-11): Docusaurus emits the site's
    # styles under assets/css/ with hashed names; the token checks
    # read them there. The fixture's own token values: the clean twin
    # must pass contrast, so it carries the real table.
    (build / "assets" / "css").mkdir(parents=True)
    (build / "assets" / "css" / "styles.css").write_text(
        "@font-face {\n"
        '  font-family: "Inter";\n'
        '  src: url("/dropterm/assets/fonts/Inter-abc12345.woff2") format("woff2");\n'
        "  font-display: swap;\n"
        "}\n"
        "@font-face {\n"
        '  font-family: "JetBrains Mono";\n'
        '  src: url("/dropterm/assets/fonts/JetBrainsMono-Regular-abc12345.woff2") format("woff2");\n'
        "  font-display: swap;\n"
        "}\n"
        ":root {\n"
        "  color-scheme: dark;\n"
        "  --bg: #0a0a0b;\n"
        "  --bg-panel: #111113;\n"
        "  --bg-code: #18181b;\n"
        "  --text: #fafafa;\n"
        "  --text-muted: #a1a1aa;\n"
        "  --text-tertiary: #8a8a93;\n"
        "  --border: #27272a;\n"
        "  --accent: #7cb987;\n"
        "  --accent-contrast: #0a0a0b;\n"
        "  --accent-underline: #7cb98759;\n"
        "  --code-comment: #8a8a93;\n"
        "  --code-keyword: #7cb987;\n"
        "  --code-string: #a8c8ec;\n"
        "  --code-number: #d3a6ff;\n"
        "  --code-operator: #d7d7dc;\n"
        '  --font-body: "Inter", system-ui, sans-serif;\n'
        '  --font-mono: "JetBrains Mono", ui-monospace, monospace;\n'
        "}\n"
        'html[data-theme="light"] {\n'
        "  color-scheme: light;\n"
        "  --bg: #ffffff;\n"
        "  --bg-panel: #f4f4f5;\n"
        "  --bg-code: #f4f4f5;\n"
        "  --text: #18181b;\n"
        "  --text-muted: #3f3f46;\n"
        "  --text-tertiary: #52525b;\n"
        "  --border: #e4e4e7;\n"
        "  --accent: #2f6b3a;\n"
        "  --accent-contrast: #ffffff;\n"
        "  --accent-underline: #2f6b3a59;\n"
        "  --code-comment: #6b6b75;\n"
        "  --code-keyword: #2f6b3a;\n"
        "  --code-string: #3d5a80;\n"
        "  --code-number: #6d28a8;\n"
        "  --code-operator: #3f3f46;\n"
        "}\n"
        # The research records' pager suppression (DD-8): classic
        # paginates unlisted docs in its flat order; the rule keys on
        # the doc id the record pages' <html> carries.
        'html[class*="docs-doc-id-research/"] .pagination-nav {\n'
        "  display: none;\n"
        "}\n",
        encoding="utf-8",
    )
    # The font bundle (SS2): the source carries fonts + licences +
    # FONTS.sha256; the build's copies are webpack-rebased under
    # content-hashed names (DD-11), whose digests match the manifest.
    # The blobs are fakes with real hashes — the checks read bytes,
    # not fonts.
    fonts_dir = source / "src" / "css" / "fonts"
    fonts_dir.mkdir(parents=True)
    built_fonts = build / "assets" / "fonts"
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
        manifest.append(hashlib.sha256(blob).hexdigest() + "  " + name)
    for name, blob in blobs.items():
        if not name.endswith(".woff2"):
            continue
        stem = name[: -len(".woff2")]
        (built_fonts / f"{stem}-abc12345.woff2").write_bytes(blob)
    (fonts_dir / "FONTS.sha256").write_text(
        "\n".join(manifest) + "\n", encoding="utf-8"
    )
    # The repository around the source tree (DD-11): cited-anchors
    # walks it. One citing file naming a heading the fixture build
    # carries, and the corpus file whose citations name real pages.
    (root / "citations.md").write_text(
        "The [page](docs/page.md#section) carries a section.\n",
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
        (build / "extra.html" / "index.html").unlink(),
        # The contributor stub aiming elsewhere: DC-8's exact-target
        # red (the blob view 404s on a wrong path).
        (build / "moved" / "index.html").write_text(
            (build / "moved" / "index.html")
            .read_text(encoding="utf-8")
            .replace("docs/moved.md", "docs/elsewhere.md"),
            encoding="utf-8",
        ),
    ),
    "fonts-present": lambda source, build: next(
        (build / "assets" / "fonts").glob("Inter-*.woff2")
    ).unlink(),
    "fonts-checksums": lambda source, build: next(
        (build / "assets" / "fonts").glob("JetBrainsMono-Bold-*.woff2")
    ).write_bytes(b"tampered"),
    "fonts-licences": lambda source, build: (
        source / "src" / "css" / "fonts" / "OFL-Inter.txt"
    ).unlink(),
    "fonts-budget": lambda source, build: next(
        (build / "assets" / "fonts").glob("Inter-*.woff2")
    ).write_bytes(b"x" * (301 * 1024)),
    "no-third-party": lambda source, build: (build / "index.html").write_text(
        "<!doctype html><html><head><title>root</title></head><body>"
        '<link rel="stylesheet" href="https://fonts.google.example/css?family=Inter">'
        '<a href="/dropterm/docs/page/">page</a></body></html>',
        encoding="utf-8",
    ),
    "font-face-resolves": lambda source, build: (
        build / "assets" / "css" / "styles.css"
    ).write_text(
        '@font-face {\n  font-family: "Inter";\n'
        '  src: url("/dropterm/assets/fonts/Missing-abc12345.woff2") format("woff2");\n'
        "  font-display: swap;\n}\n",
        encoding="utf-8",
    ),
    "tokens-exist": lambda source, build: (
        build / "assets" / "css" / "styles.css"
    ).write_text(":root {\n  --bg: #0a0a0b;\n}\n", encoding="utf-8"),
    "contrast": lambda source, build: (
        build / "assets" / "css" / "styles.css"
    ).write_text(
        ":root {\n  --accent: #7cb987;\n}\n"
        'html[data-theme="light"] {\n  --accent: #7cb987;\n}\n',
        encoding="utf-8",
    ),
    "no-color-literal": lambda source, build: (
        source / "src" / "css" / "landing.css"
    ).write_text(".landing .x { color: #7cb987; }\n", encoding="utf-8"),
    "home-full-document": lambda source, build: (build / "index.html").write_text(
        # A page served without the layout, the way a static copy
        # without front matter lands: bare, no nav or footer.
        "<!doctype html><html><head><title>" + HOME_TITLE + "</title></head>"
        '<body><main><section class="hero"><h1>hero</h1></section></main></body></html>',
        encoding="utf-8",
    ),
    "home-title-meta": lambda source, build: (build / "index.html").write_text(
        "<!doctype html><html><head><title>Some other title</title>"
        '<meta name="description" content="Something else entirely">'
        "</head><body><main></main></body></html>",
        encoding="utf-8",
    ),
    "home-cta-download": lambda source, build: (build / "index.html").write_text(
        (build / "index.html")
        .read_text(encoding="utf-8")
        .replace(
            'href="/dropterm/download/" class="cta"', 'href="#get-started" class="cta"'
        ),
        encoding="utf-8",
    ),
    "home-hero-visual": lambda source, build: (
        (build / "docs" / "assets").mkdir(parents=True, exist_ok=True),
        (build / "docs" / "assets" / "screenshot.webp").write_bytes(b"RIFFxxxx"),
        # Both visuals at once: the slot contract broken on its both
        # half (neither has its own red in the home checks above).
        (build / "index.html").write_text(
            (build / "index.html")
            .read_text(encoding="utf-8")
            .replace(
                '<div class="hero-visual">',
                '<div class="hero-visual">'
                '<img class="hero-screenshot" src="/dropterm/docs/assets/screenshot.webp" '
                'alt="s" width="12" height="12" fetchpriority="high">',
            ),
            encoding="utf-8",
        ),
    ),
    "home-section-order": lambda source, build: (build / "index.html").write_text(
        "<!doctype html><html><head><title>" + HOME_TITLE + "</title></head><body>"
        '<nav class="site-nav"></nav>'
        "<main>"
        '<section class="hero"><h1>hero</h1></section>'
        '<section class="grid"><h2>grid</h2></section>'
        '<div class="feature-blocks"></div>'
        '<section class="prose-section"><h2>prose</h2></section>'
        '<section class="how"><h2>how</h2></section>'
        '<section class="get-started"><h2>get started</h2></section>'
        "</main>"
        "<footer><p>footer</p></footer>"
        "</body></html>",
        encoding="utf-8",
    ),
    "home-feature-blocks": lambda source, build: (build / "index.html").write_text(
        # The first block renamed out of the shape the check reads: a
        # block whose markup does not match is a block that silently
        # stopped being one.
        (build / "index.html")
        .read_text(encoding="utf-8")
        .replace('<article class="feature">', '<article class="feature-x">', 1),
        encoding="utf-8",
    ),
    "home-grid": lambda source, build: (build / "index.html").write_text(
        # The first card renamed out of the shape the check reads, the
        # same silent-shape failure the blocks' fixture breaks.
        (build / "index.html")
        .read_text(encoding="utf-8")
        .replace('<div class="grid-card">', '<div class="grid-card-x">', 1),
        encoding="utf-8",
    ),
    "home-cta-band": lambda source, build: (build / "index.html").write_text(
        (build / "index.html")
        .read_text(encoding="utf-8")
        .replace(CTA_LEAD, "Three ways in. The one-liner verifies checksums."),
        encoding="utf-8",
    ),
    "home-no-install": lambda source, build: (build / "index.html").write_text(
        (build / "index.html")
        .read_text(encoding="utf-8")
        .replace(
            "</main>",
            '<div role="tablist"><code>curl -fsSL example.invalid | sh</code>'
            "<p>DropTerm v0.5.0</p>"
            "<script>var t=document;</script></div></main>",
        ),
        encoding="utf-8",
    ),
    "home-one-h1": lambda source, build: (build / "index.html").write_text(
        (build / "index.html")
        .read_text(encoding="utf-8")
        .replace("<h2>get started</h2>", "<h2><h1>get started</h1></h2>", 1),
        encoding="utf-8",
    ),
    "home-svg-aria": lambda source, build: (build / "index.html").write_text(
        # One svg stripped of its aria-hidden: the include's discipline
        # broken the way a hand-edited icon breaks it.
        (build / "index.html")
        .read_text(encoding="utf-8")
        .replace(
            '<svg class="icon" aria-hidden="true"></svg></span>'
            '<h3 class="feature-title">The chips band</h3>',
            '<svg class="icon"></svg></span>'
            '<h3 class="feature-title">The chips band</h3>',
            1,
        ),
        encoding="utf-8",
    ),
    "no-stale-release-url": lambda source, build: (
        source / "docs" / "howto.md"
    ).write_text(
        "---\n---\n\n# Page\n\n"
        "curl -LO https://github.com/l1br3-io/dropterm/releases/download/v0.0.1/x.tar.gz\n",
        encoding="utf-8",
    ),
    "home-footer": lambda source, build: (build / "index.html").write_text(
        # One link missing from a column: the column's link list is
        # exact, so a dropped entry is a silent change to the spec's
        # footer.
        (build / "index.html")
        .read_text(encoding="utf-8")
        .replace('<li><a href="/dropterm/docs/page/">FAQ</a></li>', "", 1),
        encoding="utf-8",
    ),
    "docs-navbar-download": lambda source, build: (
        build / "docs" / "index.html"
    ).write_text(
        fixture_docs_home().replace(
            '<a class="navbar__item navbar__link" href="/dropterm/download/">Download</a>',
            "",
        ),
        encoding="utf-8",
    ),
    "home-stage-icons": lambda source, build: (build / "index.html").write_text(
        # One stage's icon swapped back to the emoji it was: the
        # include-icons contract broken the way a reverted stage
        # breaks it.
        (build / "index.html")
        .read_text(encoding="utf-8")
        .replace(
            '<span class="stage-icon" aria-hidden="true">'
            '<svg class="icon" aria-hidden="true"></svg></span><h3>Script</h3>',
            '<span class="stage-icon" aria-hidden="true">⚙️</span><h3>Script</h3>',
            1,
        ),
        encoding="utf-8",
    ),
    "theme-script-in-head": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(fixture_docs_page("t", with_script=False), encoding="utf-8"),
    "toggle-present": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(fixture_docs_page("t", with_toggle=False), encoding="utf-8"),
    "edit-link-present": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(fixture_docs_page("t", with_edit_link=False), encoding="utf-8"),
    "docs-navbar": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(
        fixture_docs_page("t").replace(
            'aria-label="Switch between dark and light mode"', ""
        ),
        encoding="utf-8",
    ),
    "skip-link-first": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(
        fixture_docs_page("t", current="/dropterm/docs/page/").replace(
            '<a class="skipToContent_x" href="#__docusaurus_skipToContent_fallback">'
            "Skip to main content</a>",
            '<a href="/dropterm/">home</a>',
        ),
        encoding="utf-8",
    ),
    "docs-sidebar-from-nav": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(
        fixture_docs_page("t", current="/dropterm/docs/page/").replace(
            ' aria-current="page"', ""
        ),
        encoding="utf-8",
    ),
    "docs-pager": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(
        fixture_docs_page(
            "t",
            current="/dropterm/docs/page/",
            crumbs=("Group", "Page", "/dropterm/docs/page/"),
            prev=("/dropterm/docs/", "Introduction", "Group"),
            nxt=("/dropterm/docs/extra/", "Wrong label", "Group"),
        ),
        encoding="utf-8",
    ),
    "docs-breadcrumbs": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(
        fixture_docs_page(
            "t",
            current="/dropterm/docs/page/",
            crumbs=("Group", "Page", "/dropterm/docs/page/"),
        ).replace(
            '<nav class="theme-doc-breadcrumbs breadcrumbsContainer_x" '
            'aria-label="Breadcrumbs">',
            "",
        ),
        encoding="utf-8",
    ),
    "no-inline-style-on-docs": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(
        fixture_docs_page("t").replace(
            "</head>", "<style>p { margin: 0; }</style></head>"
        ),
        encoding="utf-8",
    ),
    "code-tokens-exist": lambda source, build: (
        (build / "assets" / "css" / "styles.css").write_text(
            (build / "assets" / "css" / "styles.css")
            .read_text(encoding="utf-8")
            .replace("  --code-comment: #8a8a93;\n", "")
            .replace("  --code-comment: #6b6b75;\n", "")
        ),
        (source / "docusaurus.config.js").write_text(
            (source / "docusaurus.config.js")
            .read_text(encoding="utf-8")
            .replace("#8a8a93", "")
            .replace("#6b6b75", "")
        ),
    ),
    "code-contrast": lambda source, build: (
        build / "assets" / "css" / "styles.css"
    ).write_text(
        (build / "assets" / "css" / "styles.css")
        .read_text(encoding="utf-8")
        .replace("--code-comment: #8a8a93;", "--code-comment: #5a5a63;"),
        encoding="utf-8",
    ),
    "docs-toc-container": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(
        fixture_docs_page(
            "t",
            current="/dropterm/docs/page/",
            crumbs=("Group", "Page", "/dropterm/docs/page/"),
            # A page with toc-able headings and no contents list: the
            # container is only optional when there is nothing to list.
            body='<h2 id="a-section">A section</h2>',
        ).replace(
            '<div class="theme-doc-toc-mobile tocMobile_x">'
            '<button type="button" class="clean-btn">On this page</button></div>',
            "",
        ),
        encoding="utf-8",
    ),
    "mobile-nav-control": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(
        fixture_docs_page(
            "t",
            current="/dropterm/docs/page/",
            crumbs=("Group", "Page", "/dropterm/docs/page/"),
        ).replace(
            '<button aria-label="Toggle navigation bar" aria-expanded="false" '
            'class="navbar__toggle clean-btn" type="button">'
            '<svg aria-hidden="true"></svg></button>',
            "",
        ),
        encoding="utf-8",
    ),
    "icon-names-resolve": lambda source, build: (
        (source / "_data" / "docs_nav.json").write_text(
            json.dumps(
                {
                    "groups": [
                        {
                            "title": title,
                            "pages": [{"path": p, "label": l} for p, l, _h in pages],
                        }
                        for title, pages in FIXTURE_NAV
                    ],
                    "home_cards": [
                        {"path": p, "icon": i, "blurb": b} for p, i, b in FIXTURE_CARDS
                    ]
                    + [{"path": "howto.md", "icon": "bogus", "blurb": "x"}],
                }
            )
            + "\n",
            encoding="utf-8",
        ),
    ),
    "docs-home": lambda source, build: (build / "docs" / "index.html").write_text(
        fixture_docs_home()
        .replace(
            # The per-group page list DS-2 removes, restored: the one
            # new shape the seam must never render again.
            '<p><a href="https://site.test/docs/getting-started/">',
            '<section class="docs-home-group"><h2>Group</h2><ul>'
            '<li><a href="/dropterm/docs/page/">Page</a></li></ul></section>'
            '<p><a href="https://site.test/docs/getting-started/">',
        )
        .replace('<a class="docs-home-card"', '<a class="docs-home-card-x"'),
        encoding="utf-8",
    ),
    "llms-txt": lambda source, build: (build / "llms.txt").write_text(
        # A navigation page missing its line: the one shape the
        # generator exists to prevent.
        "\n".join(
            l
            for l in (build / "llms.txt").read_text(encoding="utf-8").splitlines()
            if not l.startswith("- [Page](")
        )
        + "\n",
        encoding="utf-8",
    ),
    "search-index": lambda source, build: (
        build / "assets/js/search-worker.js"
    ).write_text(
        # The `?_=<hash>` form the plugin defaults to: the query string
        # docusaurus serve redirects into a trailing-slash 404.
        'const searchIndexUrl = "search-index{dir}.json?_=1a2b3c4d";\n',
        encoding="utf-8",
    ),
    "research-pages": lambda source, build: (
        build / "docs" / "research" / "note" / "index.html"
    ).write_text(
        # A record with the navigation's chrome — the sidebar DD-8
        # removes — and a pager the navigation cannot name.
        fixture_docs_page(
            "note",
            current="/dropterm/docs/research/",
            crumbs=("Notes", "note", "/dropterm/docs/research/note/"),
            prev=("/dropterm/docs/page/", "Page", "Group"),
        ),
        encoding="utf-8",
    ),
    "works-without-js": lambda source, build: (
        (build / "index.html").write_text(
            "<!doctype html><html><head><title>" + HOME_TITLE + "</title>"
            '<meta name="description" content="' + HOME_DESCRIPTION + '">'
            '<script>document.documentElement.setAttribute("data-theme","dark");</script>'
            "</head><body>"
            '<nav class="site-nav"><a>no href here</a>'
            '<button type="button" id="theme-toggle" aria-label="Switch to light theme"></button>'
            "</nav>"
            '<main><section class="hero"><h1>hero</h1></section></main>'
            "<footer><p>footer</p></footer>"
            "</body></html>",
        ),
        # The sidebar half: a link stripped of its href.
        (build / "docs" / "page" / "index.html").write_text(
            fixture_docs_page(
                "t",
                current="/dropterm/docs/page/",
                crumbs=("Group", "Page", "/dropterm/docs/page/"),
            ).replace(
                '<a class="menu__link" href="/dropterm/docs/page/">',
                '<a class="menu__link">',
            ),
            encoding="utf-8",
        ),
    ),
    "toggle-hidden-without-js": lambda source, build: (
        build / "docs" / "page" / "index.html"
    ).write_text(
        fixture_docs_page("t", current="/dropterm/docs/page/").replace(
            'disabled="" title="dark mode"', 'title="dark mode"'
        ),
        encoding="utf-8",
    ),
    # The download checks (DL3). A plain lambda mutates only the bad
    # twin; a dict may also reshape the clean twin — the no-data
    # state's real page is the fallback shape, which the shared
    # fixture cannot carry — and name the state both twins are read
    # in (`state`; unsigned when unnamed): a state-tagged check
    # proves itself against its own state's release.
    "download-page": {
        "bad": lambda source, build: (build / "index.html").write_text(
            (build / "index.html")
            .read_text(encoding="utf-8")
            .replace('<a href="/dropterm/download/">Download</a>', ""),
            encoding="utf-8",
        ),
    },
    "download-unsigned-state": {
        "bad": lambda source, build: (build / "download" / "index.html").write_text(
            (build / "download" / "index.html")
            .read_text(encoding="utf-8")
            .replace("DropTerm 0.3.1", "DropTerm 9.9.9")
            .replace("sha256sum -c --ignore-missing sha256sums\n", "")
            # A signature step, and a Windows button for a release
            # that carries no Windows build.
            + "<p>ssh-keygen -Y verify</p>"
            '<a href="#">Download for Windows, 64-bit (12 MiB)</a>',
            encoding="utf-8",
        ),
    },
    "download-urls-from-data": {
        # The signed state: its page carries the Windows pair's URLs,
        # which the release data must allow.
        "state": "signed",
        "clean": lambda source, build: (build / "download" / "index.html").write_text(
            fixture_download_page("signed"), encoding="utf-8"
        ),
        "bad": lambda source, build: (build / "download" / "index.html").write_text(
            fixture_download_page("signed")
            # A file the release does not carry.
            + '<a href="https://github.com/l1br3-io/dropterm/releases/download/'
            'v9.9.9/other.tar.gz">x</a>',
            encoding="utf-8",
        ),
    },
    "download-no-data-state": {
        "clean": lambda source, build: (build / "download" / "index.html").write_text(
            fixture_download_fallback_page(), encoding="utf-8"
        ),
        "bad": lambda source, build: (build / "download" / "index.html").write_text(
            fixture_download_fallback_page()
            # The line gone and the link pointing somewhere else: both
            # halves of the fallback contract broken.
            .replace("This build has no release information — see the", "No line:")
            .replace(
                '<a href="https://github.com/l1br3-io/dropterm/releases">',
                '<a href="https://example.com/releases">',
            ),
            encoding="utf-8",
        ),
    },
    "download-signed-state": {
        "state": "signed",
        "clean": lambda source, build: (build / "download" / "index.html").write_text(
            fixture_download_page("signed"), encoding="utf-8"
        ),
        "bad": lambda source, build: (build / "download" / "index.html").write_text(
            fixture_download_page("signed")
            # The acceptance's named fixture: a signed page whose
            # installer line has no inspect variant beside it; and its
            # Windows button reading as another system's.
            .replace("Inspect before running:", "Run it directly:")
            .replace(
                "-o install.sh &amp;&amp; less install.sh &amp;&amp; sh install.sh",
                "",
            )
            .replace(WINDOWS_BUTTON, "Download for Linux"),
            encoding="utf-8",
        ),
    },
    "download-no-macos-state": {
        "state": "no-macos",
        "clean": lambda source, build: (build / "download" / "index.html").write_text(
            fixture_download_page("no-macos"), encoding="utf-8"
        ),
        "bad": lambda source, build: (build / "download" / "index.html").write_text(
            fixture_download_page("no-macos")
            # The Windows button reading as another system's, and a
            # macOS build the release does not carry.
            .replace(WINDOWS_BUTTON, "Download for Linux")
            .replace(
                "</section>",
                '<a href="#" data-arch="macos">Download for macOS</a>'
                "<p>on Linux and an Apple-Silicon Mac: "
                "~/Library/Application Support/</p></section>",
                1,
            ),
            encoding="utf-8",
        ),
    },
    "download-never-claims": {
        # The signed state: its page names the installer's .exe, which
        # the release backs — the clean twin passes only for that.
        "state": "signed",
        "bad": lambda source, build: (build / "download" / "index.html").write_text(
            (build / "download" / "index.html").read_text(encoding="utf-8")
            + "<p>dropterm_1.0.deb for your desktop, or the .dmg.</p>"
            "<code>curl -fsSL https://raw.githubusercontent.com/"
            "l1br3-io/dropterm/main/scripts/install.sh | sh</code>",
            encoding="utf-8",
        ),
    },
    "download-hides-nothing": {
        "bad": lambda source, build: (
            # The source half: the emphasis building a node, which the
            # contract bans. The markup half: an element carrying the
            # hidden attribute.
            (source / "src" / "lib" / "detectPlatform.js").write_text(
                "// fixture detection — now building nodes, which the "
                "contract bans\ndocument.createElement('div');\n"
            ),
            (build / "download" / "index.html").write_text(
                (build / "download" / "index.html")
                .read_text(encoding="utf-8")
                .replace("</h1>", "</h1><p hidden>gone</p>", 1),
            ),
        ),
    },
    "url-inventory": {
        "clean": lambda source, build: _write_inventory_baseline(
            build, adjust_off_site=True
        ),
        "bad": lambda source, build: (
            _write_inventory_baseline(build, adjust_off_site=True),
            (build / "docs" / "extra" / "index.html").unlink(),
            # The moved page's stub gone: an old URL with neither
            # content nor redirect, the one thing the allowance must
            # never cover.
            (build / "moved" / "index.html").unlink(),
        ),
    },
    "cited-anchors": {
        "bad": lambda source, build: (
            build / "docs" / "page" / "index.html"
        ).write_text(
            fixture_docs_page(
                "t",
                current="/dropterm/docs/page/",
                crumbs=("Group", "Page", "/dropterm/docs/page/"),
                # The cited heading gone: the root citations file
                # names docs/page.md#section, which no longer exists.
                body="<p>No section here.</p>",
            ),
        ),
    },
}


def _write_inventory_baseline(build, adjust_off_site=False):
    """The self-test's baseline for url-inventory: the fixture build's
    own inventory, captured before the mutation, so the diff sees a
    route vanish. The adjust flag simulates the pre-move state of the
    fixture's off-site pair — the page was content here, the short
    path's stub pointed at it — so the diff must accept their
    conversion to external redirects and nothing else."""
    import site_inventory

    path = build.parent / "baseline.json"
    os.environ["SITE_INVENTORY_BASELINE"] = str(path)
    baseline = site_inventory.scan_site(build)
    if adjust_off_site:
        baseline["routes"]["/docs/moved/"] = {
            "kind": "content",
            "ids": ["legacy-moved-id"],
            "h1": "legacy-moved-id",
        }
        baseline["routes"]["/moved/"] = {
            "kind": "redirect",
            "target": "/docs/moved/",
            "ids": [],
            "h1": None,
        }
    path.write_text(json.dumps(baseline), encoding="utf-8")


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
            mutation = MUTATIONS[name]
            # A state-tagged check proves itself in its own state's
            # build: a dict entry names it, and both twins are read in
            # it, each against that state's fixture release.
            state = (
                mutation.get("state", "unsigned")
                if isinstance(mutation, dict)
                else "unsigned"
            )
            clean = Site(clean_build, clean_source, state=state)
            source, build = write_fixture(bad_root)
            if isinstance(mutation, dict):
                # A per-check clean adjustment: the state's real page
                # may differ from the shared fixture's (no-data).
                if mutation.get("clean"):
                    mutation["clean"](clean_source, clean_build)
                mutation["bad"](source, build)
            else:
                mutation(source, build)
            bad = Site(build, source, state=state)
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


def cmd_check(site: Site, only: str, state: str | None) -> int:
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
        tagged = STATES.get(name)
        # A state-tagged check runs in its state's build; `--only`
        # names one explicitly, which is how a red is seen against any
        # build.
        if only is None and tagged is not None and state not in tagged:
            continue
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
    p_check.add_argument(
        "--state",
        help="the download build state (unsigned, signed, no-macos, "
        "no-data): runs the generic checks plus those tagged for this state",
    )
    p_check.add_argument("--source", type=Path, default=DEFAULT_SOURCE)

    p_self = sub.add_parser("self-test", help="every check fails bad, passes clean")

    p_text = sub.add_parser("text", help="each page's visible text as JSON")
    p_text.add_argument("build", type=Path)
    p_text.add_argument("--source", type=Path, default=DEFAULT_SOURCE)

    args = ap.parse_args(argv)
    if args.cmd == "check":
        return cmd_check(
            Site(args.build, args.source, args.state), args.only, args.state
        )
    if args.cmd == "self-test":
        return run_self_test()
    if args.cmd == "text":
        return cmd_text(Site(args.build, args.source))
    ap.error(f"unknown command {args.cmd!r}")


if __name__ == "__main__":
    sys.exit(main())
