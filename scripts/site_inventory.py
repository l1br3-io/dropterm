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

    def handle_starttag(self, tag, attrs):
        self._tag(attrs)

    def handle_startendtag(self, tag, attrs):
        self._tag(attrs)

    def _tag(self, attrs):
        attrs = dict(attrs)
        if attrs.get("id"):
            self.ids.add(attrs["id"])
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


def scan_site(site_dir):
    """Inventory one built site: {route: {kind, target?, ids}}, sorted."""
    routes = {}
    for page in sorted(Path(site_dir).rglob("*.html")):
        rel = page.parent.relative_to(site_dir).as_posix()
        route = "/" if rel == "." else "/" + rel + "/"
        if page.name != "index.html":
            route = "/" + page.relative_to(site_dir).as_posix()
        parser = _PageParser()
        parser.feed(page.read_text(encoding="utf-8", errors="replace"))
        entry = {"kind": "content", "ids": sorted(parser.ids)}
        if parser.refresh_target:
            entry = {
                "kind": "redirect",
                "target": _target_route(parser.refresh_target),
                "ids": entry["ids"],
            }
        routes[route] = entry
    return {"routes": {r: routes[r] for r in sorted(routes)}}


def _resolve(routes, path):
    """Follow stubs to their content route, or None if the chain is broken."""
    for _ in range(MAX_REDIRECT_HOPS):
        entry = routes.get(path)
        if entry is None:
            return None
        if entry["kind"] == "content":
            return path
        path = entry["target"]
    return None


def _missing_ids(wanted, have):
    return sorted(set(wanted) - set(have))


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
            and old[route]["kind"] == "content"
        ):
            final = _resolve(new, entry["target"])
            if final is not None:
                converted_targets.add(final)
    for route in sorted(old):
        entry = new.get(route)
        if entry is None:
            problems.append(f"missing route: {route}")
            continue
        if entry["kind"] == "content":
            for missing in _missing_ids(old[route]["ids"], entry["ids"]):
                problems.append(f"missing id on {route}: #{missing}")
            continue
        final = _resolve(new, entry["target"])
        if final is None:
            problems.append(
                f"route {route} now resolves through {entry['target']} to nowhere"
            )
            continue
        for missing in _missing_ids(old[route]["ids"], new[final]["ids"]):
            problems.append(f"missing id on {route} (now at {final}): #{missing}")
    for route in sorted(new):
        if (
            route not in old
            and route not in converted_targets
            and new[route]["kind"] != "redirect"
        ):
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
