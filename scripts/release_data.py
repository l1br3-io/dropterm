#!/usr/bin/env python3
"""release_data.py — the latest GitHub release as a normalized data file.

`--from <payload.json>` turns a saved GitHub release API payload into
the normalized shape SPEC-download.md pins and writes it to `--out`
(or prints it). Without `--from` the script requests the latest
release and writes `docs/_data/release.json`.

The page renders what GitHub has actually published, never what a
file says: version, file names, sizes, and links all come from the
payload, and the script never invents a field — anything missing is
null. It refuses, non-zero with a message, a payload that is not
JSON, one without a tarball, and one where two assets claim the same
slot — an architecture, the macOS build, or either half of the
Windows pair — an ambiguity it will not settle by picking one.

Python standard library only.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import urllib.error
import urllib.request
from pathlib import Path

ARCHES = ("x86_64", "aarch64")
MACOS_SUFFIX = "-macos.tar.gz"
# The Windows pair release.yml's build-windows job publishes: the Inno
# Setup installer (res/packaging/windows/dropterm.iss's
# OutputBaseFilename) and the zip packed beside it.
WINDOWS_INSTALLER_PREFIX = "DropTerm-Setup-"
WINDOWS_ZIP_SUFFIX = "-windows.zip"

RELEASES_URL = "https://api.github.com/repos/l1br3-io/dropterm/releases/latest"
DEFAULT_OUT = Path("docs/_data/release.json")

CHECKSUMS_NAME = "sha256sums"
SIGNATURE_NAME = "sha256sums.sig"
VENDOR_NAME = "vendor.tar"


class ReleaseError(Exception):
    """A payload or request the script refuses, with the reason."""


def tarball_arch(asset_name: str) -> str | None:
    """The arch a release asset is a tarball for, or None."""
    for arch in ARCHES:
        if asset_name.endswith(f"-{arch}.tar.gz"):
            return arch
    return None


def _file_entry(asset: dict) -> dict:
    return {
        "name": asset["name"],
        "url": asset["browser_download_url"],
        "size": asset["size"],
    }


def _require(payload: dict, field: str):
    if field not in payload:
        raise ReleaseError(f"payload has no {field!r}")
    return payload[field]


def _claim(slot: str, held: dict | None, asset: dict) -> dict:
    """The entry for an asset claiming `slot`, refusing a second one."""
    if held is not None:
        raise ReleaseError(
            f"two assets claim the {slot}: {held['name']} and {asset['name']}"
        )
    return _file_entry(asset)


def normalize(payload: dict) -> dict:
    """The API payload in the spec's normalized shape.

    Matching rules (SPEC-download.md, "The normalized release"): a
    tarball is an asset whose name ends `-<arch>.tar.gz` for one of
    ARCHES — both the published `cosmic-ext-dropterm-` prefix and the
    current `dropterm-` prefix match; the macOS build is the asset
    whose name ends `-macos.tar.gz` (Apple silicon, per install.sh's
    suffix); the Windows installer is the asset named
    `DropTerm-Setup-<version>.exe` and the Windows zip the asset whose
    name ends `-windows.zip`; `checksums`, `signature`,
    `source_archive` (`<tag>.tar.gz`), and `vendor_tar` match by
    exact name. Each is null when the release carries none, so a
    release predating a build is never offered one.
    """
    tag = _require(payload, "tag_name")
    if not isinstance(tag, str) or not tag:
        raise ReleaseError("payload 'tag_name' is not a non-empty string")
    _require(payload, "published_at")
    _require(payload, "html_url")
    assets = _require(payload, "assets")
    if not isinstance(assets, list):
        raise ReleaseError("payload 'assets' is not a list")
    for asset in assets:
        for field in ("name", "browser_download_url", "size"):
            if field not in asset:
                raise ReleaseError(f"asset has no {field!r}: {asset}")

    tarballs: dict[str, dict] = {}
    macos_tarball: dict | None = None
    windows_installer: dict | None = None
    windows_zip: dict | None = None
    for asset in assets:
        name = asset["name"]
        if name.endswith(MACOS_SUFFIX):
            macos_tarball = _claim("macOS build", macos_tarball, asset)
        elif name.startswith(WINDOWS_INSTALLER_PREFIX) and name.endswith(".exe"):
            windows_installer = _claim("Windows installer", windows_installer, asset)
        elif name.endswith(WINDOWS_ZIP_SUFFIX):
            windows_zip = _claim("Windows zip", windows_zip, asset)
        else:
            arch = tarball_arch(name)
            if arch is not None:
                tarballs[arch] = _claim(
                    f"{arch} architecture", tarballs.get(arch), asset
                )
    if not tarballs:
        raise ReleaseError("release has no installable tarball")

    by_name = {asset["name"]: asset for asset in assets}
    signature = (
        _file_entry(by_name[SIGNATURE_NAME]) if SIGNATURE_NAME in by_name else None
    )
    source_name = f"{tag}.tar.gz"
    source_archive = (
        _file_entry(by_name[source_name]) if source_name in by_name else None
    )
    checksums = (
        _file_entry(by_name[CHECKSUMS_NAME]) if CHECKSUMS_NAME in by_name else None
    )
    vendor_tar = _file_entry(by_name[VENDOR_NAME]) if VENDOR_NAME in by_name else None

    return {
        "version": tag.removeprefix("v"),
        "tag": tag,
        "published_at": payload["published_at"],
        "notes_url": payload["html_url"],
        "signed": signature is not None,
        "tarballs": {arch: tarballs[arch] for arch in ARCHES},
        "macos_tarball": macos_tarball,
        "windows_installer": windows_installer,
        "windows_zip": windows_zip,
        "checksums": checksums,
        "signature": signature,
        "source_archive": source_archive,
        "vendor_tar": vendor_tar,
    }


def load_payload(path: Path) -> dict:
    """Read a saved API payload; refuse anything that is not JSON."""
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise ReleaseError(f"{path}: invalid JSON ({exc})") from exc


def render(normalized: dict) -> str:
    """The data file's exact bytes: key order fixed, no timestamps."""
    return json.dumps(normalized, indent=2, ensure_ascii=False) + "\n"


def write(normalized: dict, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(render(normalized), encoding="utf-8")


def fetch(opener, token: str | None = None) -> dict:
    """Request the latest release from the GitHub API.

    `token` is the caller's GITHUB_TOKEN (or None); it rides the
    Authorization header only when present, and is never logged. The
    opener is an argument so tests inject fakes and nothing here
    touches the network in a test run.
    """
    request = urllib.request.Request(
        RELEASES_URL,
        headers={
            "Accept": "application/vnd.github+json",
            "X-GitHub-Api-Version": "2022-11-28",
            "User-Agent": "dropterm-site-build",
        },
    )
    if token:
        request.add_header("Authorization", f"Bearer {token}")
    try:
        with opener.open(request, timeout=30) as response:
            body = response.read()
    except urllib.error.HTTPError as exc:
        remaining = exc.headers.get("X-RateLimit-Remaining") if exc.headers else None
        if exc.code in (403, 429) and remaining == "0":
            raise ReleaseError(
                f"{RELEASES_URL}: rate limit exhausted (HTTP {exc.code}); "
                "set GITHUB_TOKEN to raise it"
            ) from exc
        raise ReleaseError(f"{RELEASES_URL}: HTTP {exc.code} {exc.reason}") from exc
    except urllib.error.URLError as exc:
        raise ReleaseError(f"{RELEASES_URL}: {exc.reason}") from exc
    try:
        return json.loads(body)
    except json.JSONDecodeError as exc:
        raise ReleaseError(f"{RELEASES_URL}: invalid JSON ({exc})") from exc


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--from",
        dest="from_file",
        type=Path,
        help="a saved GitHub release API payload",
    )
    parser.add_argument(
        "--out",
        dest="out",
        type=Path,
        help="write the normalized release here (default: print)",
    )
    args = parser.parse_args(argv)
    try:
        if args.from_file is not None:
            normalized = normalize(load_payload(args.from_file))
            out = args.out
        else:
            normalized = normalize(
                fetch(urllib.request.build_opener(), os.environ.get("GITHUB_TOKEN"))
            )
            # Fetching exists to produce the data file; printing is a
            # --from convenience.
            out = args.out or DEFAULT_OUT
        if out is not None:
            write(normalized, out)
        else:
            sys.stdout.write(render(normalized))
    except ReleaseError as exc:
        print(f"release_data: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
