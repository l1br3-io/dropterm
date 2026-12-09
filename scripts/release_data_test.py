"""Tests for the release normalizer, scripts/release_data.py.

Over saved payloads, never the network (SPEC-download.md, "Testing
strategy"): the real v0.3.1 release, pinned by release id; a synthetic
signed release under the current asset naming; and the same signed
shape carrying the Windows pair and no macOS build, which a tag push
publishes while MACOS_RELEASE reads false.
unittest, standard library only.
"""

import io
import json
import subprocess
import sys
import tempfile
import unittest
import urllib.error
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import release_data

FIXTURES = Path(__file__).resolve().parent / "fixtures"
V031 = FIXTURES / "release-v0.3.1.json"
SIGNED = FIXTURES / "release-signed.json"
NO_MACOS = FIXTURES / "release-no-macos.json"


def payload_of(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def without_asset(payload: dict, name: str) -> dict:
    """The payload less one asset, nothing else touched."""
    return {
        **payload,
        "assets": [a for a in payload["assets"] if a["name"] != name],
    }


class FakeResponse(io.BytesIO):
    """A urllib response double: readable, usable as a context."""

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()
        return False


class RecordingOpener:
    """An opener double: records every request, answers or raises.

    `payload` builds a fresh response per call, so one opener can
    serve more than one fetch.
    """

    def __init__(self, payload: bytes = b"", error=None):
        self.requests = []
        self._payload = payload
        self._error = error

    def open(self, request, timeout=None):
        self.requests.append(request)
        if self._error is not None:
            raise self._error
        return FakeResponse(self._payload)


class V031FixtureTests(unittest.TestCase):
    """The published latest (as of 2026-12-03) normalizes as the spec pins."""

    def setUp(self):
        self.out = release_data.normalize(payload_of(V031))

    def test_version_tag_date_notes(self):
        self.assertEqual(self.out["version"], "0.3.1")
        self.assertEqual(self.out["tag"], "v0.3.1")
        self.assertEqual(self.out["published_at"], "2026-11-07T17:58:43Z")
        self.assertEqual(
            self.out["notes_url"],
            "https://github.com/l1br3-io/dropterm/releases/tag/v0.3.1",
        )

    def test_unsigned_with_checksums(self):
        self.assertFalse(self.out["signed"])
        self.assertEqual(self.out["checksums"]["name"], "sha256sums")
        self.assertEqual(self.out["checksums"]["size"], 370)
        self.assertIsNone(self.out["signature"])

    def test_tarballs_carry_the_fixtures_urls_and_sizes(self):
        assets = {a["name"]: a for a in payload_of(V031)["assets"]}
        self.assertEqual(sorted(self.out["tarballs"]), ["aarch64", "x86_64"])
        for arch in ("x86_64", "aarch64"):
            name = f"cosmic-ext-dropterm-0.3.1-{arch}.tar.gz"
            asset = assets[name]
            self.assertEqual(
                self.out["tarballs"][arch],
                {
                    "name": name,
                    "url": asset["browser_download_url"],
                    "size": asset["size"],
                },
            )

    def test_macos_tarball_absent(self):
        self.assertIsNone(self.out["macos_tarball"])

    def test_windows_pair_absent(self):
        self.assertIsNone(self.out["windows_installer"])
        self.assertIsNone(self.out["windows_zip"])

    def test_source_archive_and_vendor_tar(self):
        self.assertEqual(self.out["source_archive"]["name"], "v0.3.1.tar.gz")
        self.assertEqual(self.out["source_archive"]["size"], 3326941)
        self.assertEqual(self.out["vendor_tar"]["name"], "vendor.tar")
        self.assertEqual(self.out["vendor_tar"]["size"], 1000519680)


class SignedFixtureTests(unittest.TestCase):
    """A signed release under the current `dropterm-` naming."""

    def setUp(self):
        self.out = release_data.normalize(payload_of(SIGNED))

    def test_signed_with_signature_entry(self):
        self.assertTrue(self.out["signed"])
        self.assertEqual(self.out["signature"]["name"], "sha256sums.sig")
        self.assertEqual(self.out["signature"]["size"], 313)

    def test_tarballs_use_the_current_prefix(self):
        self.assertEqual(sorted(self.out["tarballs"]), ["aarch64", "x86_64"])
        for arch in ("x86_64", "aarch64"):
            self.assertEqual(
                self.out["tarballs"][arch]["name"],
                f"dropterm-9.9.9-{arch}.tar.gz",
            )
        self.assertEqual(self.out["version"], "9.9.9")

    def test_macos_tarball(self):
        assets = {a["name"]: a for a in payload_of(SIGNED)["assets"]}
        asset = assets["dropterm-9.9.9-aarch64-macos.tar.gz"]
        self.assertEqual(
            self.out["macos_tarball"],
            {
                "name": "dropterm-9.9.9-aarch64-macos.tar.gz",
                "url": asset["browser_download_url"],
                "size": asset["size"],
            },
        )

    def test_windows_pair(self):
        assets = {a["name"]: a for a in payload_of(SIGNED)["assets"]}
        for key, name in (
            ("windows_installer", "DropTerm-Setup-9.9.9.exe"),
            ("windows_zip", "dropterm-9.9.9-x86_64-windows.zip"),
        ):
            asset = assets[name]
            self.assertEqual(
                self.out[key],
                {
                    "name": name,
                    "url": asset["browser_download_url"],
                    "size": asset["size"],
                },
            )


class NoMacosFixtureTests(unittest.TestCase):
    """A signed release with the Windows pair and no macOS build."""

    def setUp(self):
        self.payload = payload_of(NO_MACOS)
        self.out = release_data.normalize(self.payload)

    def test_windows_pair_without_macos(self):
        self.assertTrue(self.out["signed"])
        self.assertIsNone(self.out["macos_tarball"])
        self.assertEqual(
            self.out["windows_installer"]["name"], "DropTerm-Setup-9.9.8.exe"
        )
        self.assertEqual(
            self.out["windows_zip"]["name"],
            "dropterm-9.9.8-x86_64-windows.zip",
        )

    def test_either_half_alone_is_still_normalized(self):
        """The pair is two assets, and a missing one is null, never
        invented and never a refusal: the page offers what is there."""
        installer_only = release_data.normalize(
            without_asset(self.payload, "dropterm-9.9.8-x86_64-windows.zip")
        )
        self.assertEqual(installer_only["windows_installer"]["name"], "DropTerm-Setup-9.9.8.exe")
        self.assertIsNone(installer_only["windows_zip"])
        zip_only = release_data.normalize(
            without_asset(self.payload, "DropTerm-Setup-9.9.8.exe")
        )
        self.assertIsNone(zip_only["windows_installer"])
        self.assertEqual(zip_only["windows_zip"]["name"], "dropterm-9.9.8-x86_64-windows.zip")


class RefusalTests(unittest.TestCase):
    """Each broken payload exits non-zero, with a message."""

    def normalize_raw(self, text: str) -> dict:
        return release_data.normalize(json.loads(text))

    def test_payload_without_tarball_is_refused(self):
        raw = json.dumps(
            {
                "tag_name": "v0.0.1",
                "published_at": "2026-01-01T00:00:00Z",
                "html_url": "https://example.com/v0.0.1",
                "assets": [
                    {
                        "name": "sha256sums",
                        "browser_download_url": "https://example.com/sha256sums",
                        "size": 1,
                    }
                ],
            }
        )
        with self.assertRaises(release_data.ReleaseError) as ctx:
            self.normalize_raw(raw)
        self.assertIn("tarball", str(ctx.exception))

    def test_two_assets_claiming_one_arch_is_refused(self):
        raw = json.dumps(
            {
                "tag_name": "v0.0.1",
                "published_at": "2026-01-01T00:00:00Z",
                "html_url": "https://example.com/v0.0.1",
                "assets": [
                    {
                        "name": "dropterm-0.0.1-x86_64.tar.gz",
                        "browser_download_url": "https://example.com/a.tar.gz",
                        "size": 1,
                    },
                    {
                        "name": "other-x86_64.tar.gz",
                        "browser_download_url": "https://example.com/b.tar.gz",
                        "size": 2,
                    },
                ],
            }
        )
        with self.assertRaises(release_data.ReleaseError) as ctx:
            self.normalize_raw(raw)
        self.assertIn("x86_64", str(ctx.exception))

    def test_two_assets_claiming_macos_is_refused(self):
        raw = json.dumps(
            {
                "tag_name": "v0.0.1",
                "published_at": "2026-01-01T00:00:00Z",
                "html_url": "https://example.com/v0.0.1",
                "assets": [
                    {
                        "name": "dropterm-0.0.1-aarch64-macos.tar.gz",
                        "browser_download_url": "https://example.com/m.tar.gz",
                        "size": 1,
                    },
                    {
                        "name": "other-macos.tar.gz",
                        "browser_download_url": "https://example.com/n.tar.gz",
                        "size": 2,
                    },
                ],
            }
        )
        with self.assertRaises(release_data.ReleaseError) as ctx:
            self.normalize_raw(raw)
        self.assertIn("macOS", str(ctx.exception))

    def test_two_assets_claiming_the_windows_installer_is_refused(self):
        raw = json.dumps(
            {
                "tag_name": "v0.0.1",
                "published_at": "2026-01-01T00:00:00Z",
                "html_url": "https://example.com/v0.0.1",
                "assets": [
                    {
                        "name": "DropTerm-Setup-0.0.1.exe",
                        "browser_download_url": "https://example.com/a.exe",
                        "size": 1,
                    },
                    {
                        "name": "DropTerm-Setup-0.0.1-other.exe",
                        "browser_download_url": "https://example.com/b.exe",
                        "size": 2,
                    },
                ],
            }
        )
        with self.assertRaises(release_data.ReleaseError) as ctx:
            self.normalize_raw(raw)
        self.assertIn("Windows installer", str(ctx.exception))

    def test_two_assets_claiming_the_windows_zip_is_refused(self):
        raw = json.dumps(
            {
                "tag_name": "v0.0.1",
                "published_at": "2026-01-01T00:00:00Z",
                "html_url": "https://example.com/v0.0.1",
                "assets": [
                    {
                        "name": "dropterm-0.0.1-x86_64-windows.zip",
                        "browser_download_url": "https://example.com/a.zip",
                        "size": 1,
                    },
                    {
                        "name": "dropterm-0.0.1-aarch64-windows.zip",
                        "browser_download_url": "https://example.com/b.zip",
                        "size": 2,
                    },
                ],
            }
        )
        with self.assertRaises(release_data.ReleaseError) as ctx:
            self.normalize_raw(raw)
        self.assertIn("Windows zip", str(ctx.exception))

    def test_malformed_json_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            bad = Path(tmp) / "bad.json"
            bad.write_text("{ not json", encoding="utf-8")
            with self.assertRaises(release_data.ReleaseError) as ctx:
                release_data.load_payload(bad)
            self.assertIn("invalid JSON", str(ctx.exception))

    def test_cli_exits_non_zero_with_a_message(self):
        with tempfile.TemporaryDirectory() as tmp:
            bad = Path(tmp) / "bad.json"
            bad.write_text(
                json.dumps({"tag_name": "v0.0.1", "assets": []}),
                encoding="utf-8",
            )
            proc = subprocess.run(
                [sys.executable, str(release_data.__file__), "--from", str(bad)],
                capture_output=True,
                text=True,
            )
        self.assertNotEqual(proc.returncode, 0)
        self.assertTrue(proc.stderr.strip(), "a refusal must say why")


class DeterminismTests(unittest.TestCase):
    """The same input gives byte-identical output."""

    def test_render_is_stable(self):
        out = release_data.normalize(payload_of(V031))
        first = release_data.render(out)
        second = release_data.render(release_data.normalize(payload_of(V031)))
        self.assertIsInstance(first, str)
        self.assertEqual(first, second)

    def test_key_order_is_the_spec_shape(self):
        out = release_data.normalize(payload_of(V031))
        self.assertEqual(
            list(out),
            [
                "version",
                "tag",
                "published_at",
                "notes_url",
                "signed",
                "tarballs",
                "macos_tarball",
                "windows_installer",
                "windows_zip",
                "checksums",
                "signature",
                "source_archive",
                "vendor_tar",
            ],
        )
        self.assertEqual(list(out["tarballs"]), ["x86_64", "aarch64"])
        for entry in (out["tarballs"]["x86_64"], out["checksums"]):
            self.assertEqual(list(entry), ["name", "url", "size"])

    def test_file_and_printed_output_agree(self):
        out = release_data.normalize(payload_of(SIGNED))
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "release.json"
            release_data.write(out, path)
            self.assertEqual(path.read_text(encoding="utf-8"), release_data.render(out))


class FetchTests(unittest.TestCase):
    """The network half, through injected openers — never the network."""

    def fetch_fixture(self, fixture: Path):
        opener = RecordingOpener(payload=fixture.read_bytes())
        payload = release_data.fetch(opener, token=None)
        return release_data.render(release_data.normalize(payload))

    def test_fetch_matches_from_for_every_fixture(self):
        for fixture in (V031, SIGNED, NO_MACOS):
            via_from = release_data.render(release_data.normalize(payload_of(fixture)))
            self.assertEqual(self.fetch_fixture(fixture), via_from)

    def test_token_sent_only_when_provided(self):
        opener = RecordingOpener(payload=V031.read_bytes())
        release_data.fetch(opener, token=None)
        self.assertNotIn("Authorization", opener.requests[0].headers)
        release_data.fetch(opener, token="tok")
        self.assertEqual(opener.requests[1].headers["Authorization"], "Bearer tok")

    def test_exhausted_rate_limit_is_refused(self):
        for code in (403, 429):
            headers = {"X-RateLimit-Remaining": "0"}
            error = urllib.error.HTTPError(
                release_data.RELEASES_URL, code, "Too Many Requests", headers, None
            )
            opener = RecordingOpener(error=error)
            with self.assertRaises(release_data.ReleaseError) as ctx:
                release_data.fetch(opener, token=None)
            self.assertIn("rate limit", str(ctx.exception))

    def test_http_error_is_refused(self):
        error = urllib.error.HTTPError(
            release_data.RELEASES_URL, 404, "Not Found", {}, None
        )
        opener = RecordingOpener(error=error)
        with self.assertRaises(release_data.ReleaseError) as ctx:
            release_data.fetch(opener, token=None)
        self.assertIn("404", str(ctx.exception))

    def test_connection_error_is_refused(self):
        opener = RecordingOpener(error=urllib.error.URLError("connection refused"))
        with self.assertRaises(release_data.ReleaseError) as ctx:
            release_data.fetch(opener, token=None)
        self.assertIn("connection refused", str(ctx.exception))

    def test_non_json_body_is_refused(self):
        opener = RecordingOpener(payload=b"<html>nope</html>")
        with self.assertRaises(release_data.ReleaseError) as ctx:
            release_data.fetch(opener, token=None)
        self.assertIn("invalid JSON", str(ctx.exception))


if __name__ == "__main__":
    unittest.main()
