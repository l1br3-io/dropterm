"""Tests for DropTerm.app macOS packaging assets and staging script.

Covers Info.plist template parsing and required keys, DropTerm.icns container
and PNG chunk integrity, and scripts/stage-macos-bundle.sh output and input
validation. unittest, temporary directories, standard library only.
"""

import os
import plistlib
import stat
import struct
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
INFO_PLIST = REPO_ROOT / "res" / "packaging" / "macos" / "Info.plist"
ICNS_PATH = REPO_ROOT / "res" / "icons" / "DropTerm.icns"
STAGE_SCRIPT = REPO_ROOT / "scripts" / "stage-macos-bundle.sh"
EXTENDED_COMPLETIONS = REPO_ROOT / "data" / "completions-extended.toml"

PNG_MAGIC = b"\x89PNG\r\n\x1a\n"
EXPECTED_ICNS_CHUNKS = {
    b"icp4": 16,
    b"icp5": 32,
    b"icp6": 64,
    b"ic07": 128,
    b"ic08": 256,
    b"ic09": 512,
    b"ic10": 1024,
    b"ic11": 32,
    b"ic12": 64,
    b"ic13": 256,
    b"ic14": 512,
}


class InfoPlistTemplateTest(unittest.TestCase):
    def test_template_has_placeholders_and_parses_after_stamping(self):
        raw = INFO_PLIST.read_text(encoding="utf-8")
        self.assertIn("@VERSION@", raw)
        stamped = raw.replace("@VERSION@", "0.7.0").encode("utf-8")
        plist = plistlib.loads(stamped)

        self.assertEqual(plist["CFBundleIdentifier"], "io.github.l1br3_io.dropterm")
        self.assertEqual(plist["CFBundleName"], "DropTerm")
        self.assertEqual(plist["CFBundleDisplayName"], "DropTerm")
        self.assertEqual(plist["CFBundleExecutable"], "dropterm")
        self.assertEqual(plist["CFBundleIconFile"], "DropTerm")
        self.assertEqual(plist["CFBundlePackageType"], "APPL")
        self.assertEqual(plist["CFBundleShortVersionString"], "0.7.0")
        self.assertEqual(plist["CFBundleVersion"], "0.7.0")
        self.assertEqual(plist["LSMinimumSystemVersion"], "11.0")
        self.assertIs(plist["LSUIElement"], True)
        self.assertIs(plist["NSHighResolutionCapable"], True)


class DropTermIcnsTest(unittest.TestCase):
    def test_icns_container_and_png_chunks(self):
        data = ICNS_PATH.read_bytes()
        self.assertGreaterEqual(len(data), 8)
        magic, total_len = struct.unpack(">4sI", data[:8])
        self.assertEqual(magic, b"icns")
        self.assertEqual(total_len, len(data))

        seen = {}
        offset = 8
        while offset < len(data):
            self.assertLessEqual(offset + 8, len(data))
            chunk_type, chunk_len = struct.unpack(">4sI", data[offset : offset + 8])
            self.assertGreaterEqual(chunk_len, 8)
            end = offset + chunk_len
            self.assertLessEqual(end, len(data))
            payload = data[offset + 8 : end]
            self.assertTrue(
                payload.startswith(PNG_MAGIC),
                f"chunk {chunk_type!r} does not start with PNG signature",
            )
            # PNG IHDR starts at byte 8 (4-byte len, 4-byte 'IHDR', width, height).
            self.assertEqual(payload[12:16], b"IHDR")
            width, height = struct.unpack(">II", payload[16:24])
            self.assertEqual(width, height)
            seen[chunk_type] = width
            offset = end

        self.assertEqual(offset, len(data))
        self.assertEqual(seen, EXPECTED_ICNS_CHUNKS)


class StageMacosBundleTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.fake_bin = self.root / "dropterm"
        self.fake_bin.write_bytes(b"#!/bin/sh\necho fake-dropterm\n")
        os.chmod(self.fake_bin, 0o644)

    def tearDown(self):
        self.tmp.cleanup()

    def test_shell_syntax(self):
        res = subprocess.run(
            ["sh", "-n", str(STAGE_SCRIPT)],
            capture_output=True,
            text=True,
        )
        self.assertEqual(res.returncode, 0, res.stderr)

    def test_stages_complete_bundle_and_stamps_version(self):
        out_dir = self.root / "stage"
        res = subprocess.run(
            ["sh", str(STAGE_SCRIPT), str(self.fake_bin), "0.8.0-rc.1", str(out_dir)],
            capture_output=True,
            text=True,
        )
        self.assertEqual(res.returncode, 0, res.stderr)

        bundle = out_dir / "DropTerm.app"
        plist_path = bundle / "Contents" / "Info.plist"
        exe_path = bundle / "Contents" / "MacOS" / "dropterm"
        icns_path = bundle / "Contents" / "Resources" / "DropTerm.icns"
        comp_path = bundle / "Contents" / "Resources" / "completions-extended.toml"

        for path in (plist_path, exe_path, icns_path, comp_path):
            self.assertTrue(path.is_file(), f"missing staged file: {path}")

        plist = plistlib.loads(plist_path.read_bytes())
        self.assertEqual(plist["CFBundleShortVersionString"], "0.8.0-rc.1")
        self.assertEqual(plist["CFBundleVersion"], "0.8.0-rc.1")
        self.assertIs(plist["LSUIElement"], True)
        self.assertNotIn("@VERSION@", plist_path.read_text(encoding="utf-8"))

        mode = stat.S_IMODE(exe_path.stat().st_mode)
        self.assertEqual(mode, 0o755)
        self.assertEqual(exe_path.read_bytes(), self.fake_bin.read_bytes())
        self.assertEqual(icns_path.read_bytes(), ICNS_PATH.read_bytes())
        self.assertEqual(comp_path.read_bytes(), EXTENDED_COMPLETIONS.read_bytes())

    def test_rejects_malformed_versions(self):
        out_dir = self.root / "stage-bad"
        for bad in (
            "",
            "v0.7.0",
            "0.7",
            "0.7.0&bad",
            "0.7.0<tag>",
            "0.7.0/x",
            "0.7.0\n0.8.0",
        ):
            with self.subTest(version=bad):
                res = subprocess.run(
                    ["sh", str(STAGE_SCRIPT), str(self.fake_bin), bad, str(out_dir)],
                    capture_output=True,
                    text=True,
                )
                self.assertNotEqual(res.returncode, 0, f"accepted bad version {bad!r}")
                self.assertIn("invalid version", res.stderr)
                self.assertFalse((out_dir / "DropTerm.app").exists())

    def test_rejects_missing_binary(self):
        out_dir = self.root / "stage-missing"
        res = subprocess.run(
            ["sh", str(STAGE_SCRIPT), str(self.root / "nope"), "0.7.0", str(out_dir)],
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("binary not found", res.stderr)


if __name__ == "__main__":
    unittest.main()
