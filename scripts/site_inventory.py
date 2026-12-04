"""Site inventory: every HTML route and element id in a built docs site.

The URL-parity oracle for the Jekyll → Docusaurus migration (DD1 of
tasks/docs-docusaurus.md): `scan` emits a deterministic JSON inventory
of one build; `diff` holds a candidate build against a captured
baseline — silent only when no route vanished and no element id did.
A baseline content route may become a meta-refresh stub only when the
stub's target resolves and carries the ids; a candidate may add
redirect pages and ids, nothing else.
Standard library only.
"""

import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlparse

# The site's base path (baseUrl): absolute stub URLs carry it, and the
# route space of the inventory is what follows it.
BASE_PATH = "/dropterm"

# A stub chain that never lands is broken; this bounds the walk.
MAX_REDIRECT_HOPS = 5


class _PageParser(HTMLParser):
    """Collects element ids and a meta-refresh target from one page."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.ids = set()
        self.refresh_target = None
        self.h1_id = None

    def handle_starttag(self, tag, attrs):
        self._tag(tag, attrs)

    def handle_startendtag(self, tag, attrs):
        self._tag(tag, attrs)

    def _tag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "h1" and self.h1_id is None:
            self.h1_id = attrs.get("id")
        if attrs.get("id"):
            self.ids.add(attrs["id"])
        if (
            attrs.get("http-equiv", "").lower() == "refresh"
            and "url=" in attrs.get("content", "").lower()
        ):
            after = attrs["content"].split("=", 1)[1]
            self.refresh_target = after.strip().strip("'\"")
        if (
            attrs.get("http-equiv", "").lower() == "refresh"
            and "url=" in attrs.get("content", "").lower()
        ):
            after = attrs["content"].split("=", 1)[1]
            self.refresh_target = after.strip().strip("'\"")


def _target_route(url):
    """One URL as it sits in a stub, as a route path in this inventory."""
    path = urlparse(url).path or "/"
    if path.startswith(BASE_PATH + "/"):
        path = path[len(BASE_PATH) :]
    elif path == BASE_PATH:
        path = "/"
    return path if path.endswith("/") else path + "/"


def _external_target(url):
    """The URL when it is an off-site redirect target: an absolute
    http(s) URL whose path leaves this site's route space. A
    same-origin absolute (origin plus BASE_PATH) stays internal —
    the route space is what follows BASE_PATH. Anything without a
    host is internal by construction."""
    parts = urlparse(url)
    if not parts.netloc:
        return None
    if not parts.scheme.lower() in ("http", "https"):
        return None
    path = parts.path or "/"
    if path == BASE_PATH or path.startswith(BASE_PATH + "/"):
        return None
    return url


# _resolve's sentinel: the walk landed on an off-site redirect — the
# chain ends outside this inventory, where no id of this site can be
# checked (contributor-pages DC-3; the docs gate holds the citations).
EXTERNAL = "\0external"


def scan_site(site_dir):
    """Inventory one built site: {route: {kind, target?, ids}}, sorted."""
    routes = {}
    for page in sorted(Path(site_dir).rglob("*.html")):
        # The redirects plugin writes an .html-suffixed stub as a
        # directory holding an index.html; the directory itself is not
        # a page.
        if not page.is_file():
            continue
        rel = page.parent.relative_to(site_dir).as_posix()
        route = "/" if rel == "." else "/" + rel + "/"
        if page.name != "index.html":
            route = "/" + page.relative_to(site_dir).as_posix()
        parser = _PageParser()
        parser.feed(page.read_text(encoding="utf-8", errors="replace"))
        entry = {
            "kind": "content",
            "ids": sorted(parser.ids),
            "h1": parser.h1_id,
        }
        if parser.refresh_target:
            external = _external_target(parser.refresh_target)
            if external is not None:
                entry = {
                    "kind": "redirect",
                    "external": external,
                    "ids": entry["ids"],
                    "h1": None,
                }
            else:
                entry = {
                    "kind": "redirect",
                    "target": _target_route(parser.refresh_target),
                    "ids": entry["ids"],
                    "h1": None,
                }
        routes[route] = entry
    return {"routes": {r: routes[r] for r in sorted(routes)}}


def _resolve(routes, path):
    """Follow stubs to their content route, or None if the chain is
    broken. EXTERNAL when the walk lands on an off-site redirect."""
    for _ in range(MAX_REDIRECT_HOPS):
        entry = routes.get(path)
        if entry is None:
            return None
        if entry["kind"] == "content":
            return path
        if entry.get("external"):
            return EXTERNAL
        path = entry["target"]
    return None


def _missing_ids(wanted, have):
    return sorted(set(wanted) - set(have))


# The retired Jekyll shell's element ids (enumerated from the
# layouts' and includes' markup before the chrome retired — the ids
# travel in the captured baseline): the chrome they belong to is
# replaced wholesale by Docusaurus's classic theme, which carries its
# own ids, so a baseline id in this set can never survive.
SHELL_IDS = {"main-content", "nav-toggle", "theme-toggle"}

# Docusaurus's not-found page: Jekyll's baseline never had one, and
# GitHub Pages serves 404.html on both stacks.
NOT_FOUND_ROUTE = "/404.html"


def diff_inventories(baseline, candidate):
    """Every parity problem as one line; an empty list is a clean diff."""
    problems = []
    old, new = baseline["routes"], candidate["routes"]
    # Routes a converted baseline page now lives at: they are new
    # content routes by construction (the research index moves from
    # /docs/research/README/ to /docs/research/), and their ids were
    # checked where the conversion lands them.
    converted_targets = set()
    for route in sorted(old):
        entry = new.get(route)
        if (
            entry is not None
            and entry["kind"] == "redirect"
            and not entry.get("external")
            and old[route]["kind"] == "content"
        ):
            final = _resolve(new, entry["target"])
            if final is not None:
                converted_targets.add(final)
    for route in sorted(old):
        entry = new.get(route)
        if entry is None:
            # An .html-suffixed stub is written as a directory, so its
            # route gains a slash; GitHub Pages' canonical redirect
            # carries the URL the rest of the way.
            slashed = new.get(route + "/")
            if (
                slashed is not None
                and slashed["kind"] == "redirect"
                and old[route]["kind"] == "redirect"
                and slashed["target"] == old[route]["target"]
            ):
                continue
            problems.append(f"missing route: {route}")
            continue
        if entry["kind"] == "content":
            for missing in _missing_ids(old[route]["ids"], entry["ids"]):
                if missing in SHELL_IDS:
                    continue
                if missing and missing == old[route].get("h1"):
                    # The page's own title heading: Docusaurus renders
                    # the content title without an id (its own docs
                    # site ships the same), and nothing in the
                    # repository cites a leading-H1 id.
                    continue
                problems.append(f"missing id on {route}: #{missing}")
            continue
        if entry.get("external"):
            # The route moved off-site (contributor-pages DC-3): the
            # stub is an absolute URL outside this route space, where
            # no id of this site can be checked. The stub's exact
            # target and the moved page's citations are the docs
            # gates' business (DC-8), not the inventory's.
            continue
        final = _resolve(new, entry["target"])
        if final is EXTERNAL:
            # The chain walked into a route that moved off-site: the
            # same acceptance, reached through a stub (the moved
            # page's own short path).
            continue
        if final is None:
            problems.append(
                f"route {route} now resolves through {entry['target']} to nowhere"
            )
            continue
        for missing in _missing_ids(old[route]["ids"], new[final]["ids"]):
            if missing in SHELL_IDS or missing == old[route].get("h1"):
                continue
            problems.append(f"missing id on {route} (now at {final}): #{missing}")
    for route in sorted(new):
        if (
            route not in old
            and route not in converted_targets
            and new[route]["kind"] != "redirect"
        ):
            if route == NOT_FOUND_ROUTE:
                continue
            problems.append(f"new content route: {route}")
    return problems


def main(argv):
    if len(argv) == 2 and argv[0] == "scan":
        print(json.dumps(scan_site(Path(argv[1])), sort_keys=True, indent=1))
        return 0
    if len(argv) == 3 and argv[0] == "diff":
        baseline = json.loads(Path(argv[1]).read_text(encoding="utf-8"))
        problems = diff_inventories(baseline, scan_site(Path(argv[2])))
        for line in problems:
            print(line)
        return 1 if problems else 0
    print(
        "usage: site_inventory.py scan <site-dir>\n"
        "       site_inventory.py diff <baseline.json> <site-dir>",
        file=sys.stderr,
    )
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
