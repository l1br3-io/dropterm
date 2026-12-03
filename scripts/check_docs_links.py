#!/usr/bin/env python3
"""The GitHub-anchor gate (SPEC-docs-contributor-pages.md DC-8): the
site's links into the three contributor pages are GitHub blob URLs
now, and the docs link checker (`docs-check`'s lint) skips every
`://` link — without this gate those links would never be checked.
Two rules over the docs-check file set plus the landing and download
pages (docs/src/pages/*.js), whose hrefs markdown lint cannot see:

1. A link to github.com/l1br3-io/dropterm/blob/main/<path>[#anchor]
   resolves against the working tree: the file exists, and the
   anchor, when present, is a heading under the slug rule docs-check
   applies to markdown links.
2. A relative markdown link from an on-site page (docs/docs top-level
   markdown, minus the off-site pages themselves and research/) into
   one of the off-site pages fails: those pages left the site, so an
   on-site page's relative link into them is broken in a way the
   Docusaurus build cannot see. The research records are exempt —
   their links rewrite to GitHub at build time (remark-offsite-links)
   — and the off-site pages' own links are exempt: they keep their
   bodies, and on GitHub the relative links resolve.

On failure prints `broken doc links:` and one line per problem, exits
1; silent when clean. Standard library only.
"""

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from check_docs_nav import OFF_SITE_PAGES

ROOT = Path(__file__).resolve().parent.parent

BLOB = re.compile(
    r"https://github\.com/l1br3-io/dropterm/blob/main/"
    r"([^\s)\]\"'<>#]+)(?:#([\w-]+))?"
)
LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
OFF_SITE_TARGET = re.compile(
    r"(?:\.\./)*(development|testing|architecture)\.md(?:#[\w-]+)?"
)


def anchors(text: str) -> set[str]:
    """Heading ids of a markdown file, the slug rule `docs-check` uses."""
    heads = re.findall(r"^#+\s+(.*)$", text, re.M)
    return {
        re.sub(r"\s+", "-", re.sub(r"[^\w\s-]", "", h.strip().lower())) for h in heads
    }


def scanned_files(root: Path) -> list[Path]:
    """The docs-check file set, plus the landing and download pages."""
    files = [
        f
        for f in [
            root / "README.md",
            root / "ROADMAP.md",
            root / "CONTRIBUTING.md",
            *sorted((root / "docs").rglob("*.md")),
            *sorted((root / "docs").rglob("*.mdx")),
            *sorted((root / ".github").rglob("*.md")),
            *sorted((root / "examples").rglob("*.md")),
            *sorted((root / "keys").rglob("*.md")),
            root / "carried" / "README.md",
        ]
        if f.is_file()
        and "/_site/" not in f.as_posix()
        and "carried/gpui-component/" not in f.as_posix()
        and "/node_modules/" not in f.as_posix()
    ]
    pages = root / "docs" / "src" / "pages"
    if pages.is_dir():
        files += sorted(pages.glob("*.js"))
    return files


def check(root: Path) -> list[str]:
    """Every problem, one line each."""
    problems = []
    for path in scanned_files(root):
        rel = path.relative_to(root)
        text = path.read_text(encoding="utf-8", errors="replace")
        for match in BLOB.finditer(text):
            target, fragment = match.group(1), match.group(2)
            resolved = root / target
            if not resolved.is_file():
                problems.append(f"{rel}: GitHub file missing: {target}")
                continue
            if fragment and fragment not in anchors(
                resolved.read_text(encoding="utf-8", errors="replace")
            ):
                problems.append(
                    f"{rel}: GitHub anchor missing: #{fragment} in {target}"
                )
        if (
            path.suffix in (".md", ".mdx")
            and path.parent == root / "docs" / "docs"
            and path.name not in OFF_SITE_PAGES
        ):
            for target in LINK.findall(text):
                if "://" in target:
                    continue
                if OFF_SITE_TARGET.fullmatch(target):
                    problems.append(
                        f"{rel}: on-site page links the off-site "
                        f"repository file relatively: {target}"
                    )
    return problems


def main() -> int:
    problems = check(ROOT)
    if problems:
        print("broken doc links:\n  " + "\n  ".join(problems), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
