#!/usr/bin/env python3
"""The file-length cap: rustc's own number, enforced here.

`src/tools/tidy/src/style.rs` in rust-lang/rust caps every source file at
`const LINES: usize = 3000` and lets a file opt out with
`ignore-tidy-file-filelength`. This gate adopts the cap without the silent
opt-out: a file already over it is pinned in
`scripts/file-size-allowlist.txt` at its current length, may not grow a
single line, and must leave the list once it drops back to the cap. The
list is therefore a ratchet that can only shrink.

Scope: `dropterm/`, the crate this repository owns. `carried/` is vendored
third-party code and is not measured.

Silent when clean; on failure prints one line per problem and exits 1.
Standard library only.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIMIT = 3000
ALLOWLIST = ROOT / "scripts" / "file-size-allowlist.txt"
SCAN_ROOT = "dropterm"


def line_count(path):
    """Lines as rustc's tidy counts them: newline-delimited rows."""
    return len(path.read_text(encoding="utf-8", errors="replace").splitlines())


def scan(root):
    """Every `.rs` under root, target/ excluded, as relative posix path."""
    found = {}
    base = root / SCAN_ROOT
    for path in sorted(base.rglob("*.rs")):
        rel = path.relative_to(root)
        if "target" in rel.parts:
            continue
        found[rel.as_posix()] = line_count(path)
    return found


def load_allowlist(path):
    """`<relative path> <pinned lines>` rows; `#` comments and blanks skipped."""
    pinned = {}
    for number, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        parts = line.split()
        if len(parts) != 2 or not parts[1].isdigit():
            raise ValueError(f"{path.name}:{number}: expected `<path> <lines>`")
        rel, count = parts[0], int(parts[1])
        if rel in pinned:
            raise ValueError(f"{path.name}:{number}: duplicate entry for {rel}")
        if not rel.endswith(".rs"):
            raise ValueError(f"{path.name}:{number}: not a Rust file: {rel}")
        pinned[rel] = count
    return pinned


def failures(measured, pinned, limit=LIMIT):
    """One message per violation; empty means clean."""
    problems = []
    for rel, count in sorted(measured.items()):
        if rel in pinned:
            if count > pinned[rel]:
                problems.append(
                    f"{rel}: grew to {count} lines, pinned at {pinned[rel]} — "
                    "split it or lower the pin, never raise it"
                )
            elif count <= limit:
                problems.append(
                    f"{rel}: {count} lines, at or under the {limit}-line cap — "
                    f"delete its entry from {ALLOWLIST.name}"
                )
        elif count > limit:
            problems.append(
                f"{rel}: too many lines ({count} > {limit}) — split it, or pin "
                f"it in {ALLOWLIST.name} at its current length"
            )
    for rel in sorted(pinned):
        if rel not in measured:
            problems.append(f"{rel}: pinned in {ALLOWLIST.name} but not found under {SCAN_ROOT}/")
    return problems


def main():
    try:
        pinned = load_allowlist(ALLOWLIST)
    except (OSError, ValueError) as error:
        print(f"size-check: {error}", file=sys.stderr)
        return 1
    problems = failures(scan(ROOT), pinned)
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
