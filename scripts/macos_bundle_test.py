"""Tests for DropTerm.app macOS packaging assets and staging script.

Covers Info.plist template parsing and required keys, DropTerm.icns container
and PNG chunk integrity, and scripts/stage-macos-bundle.sh output and input
validation. unittest, temporary directories, standard library only.
"""

import hashlib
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
INSTALL_SCRIPT = REPO_ROOT / "scripts" / "install.sh"
JUSTFILE = REPO_ROOT / "justfile"
RELEASE_WORKFLOW = REPO_ROOT / ".github" / "workflows" / "release.yml"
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


SERVING_CURL = """#!/bin/sh
release="$(dirname "$0")/../release"
dest=""
while [ $# -gt 0 ]; do
    case "$1" in
        -o) dest="$2"; shift ;;
        --proto) shift ;;
        -*) ;;
        *) url="$1" ;;
    esac
    shift
done
cp "$release/$(basename "$url")" "$dest"
"""


def write_stub(path: Path, body: str) -> None:
    path.write_text(body, encoding="utf-8")
    os.chmod(path, 0o755)


class InstallShMacosBundleTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.stubs = self.root / "stubs"
        self.release = self.root / "release"
        self.prefix = self.root / "prefix"
        self.app_dir = self.root / "Applications"
        self.home = self.root / "home"
        self.scratch_tmp = self.root / "tmp"
        for d in (self.stubs, self.release, self.home, self.scratch_tmp):
            d.mkdir(parents=True, exist_ok=True)
        write_stub(
            self.stubs / "uname",
            '#!/bin/sh\ncase "${1:-}" in\n-s) echo Darwin ;;\n-m) echo arm64 ;;\nesac\n',
        )
        write_stub(self.stubs / "curl", SERVING_CURL)
        write_stub(self.stubs / "ssh-keygen", "#!/bin/sh\nexit 0\n")

    def tearDown(self):
        self.tmp.cleanup()

    def _pack_release(self, version: str, stage_dir: Path, root_member: str) -> None:
        archive_name = f"dropterm-{version}-aarch64-macos.tar.gz"
        archive_path = self.release / archive_name
        subprocess.run(
            ["tar", "-C", str(stage_dir), "-czf", str(archive_path), root_member],
            check=True,
        )
        digest = hashlib.sha256(archive_path.read_bytes()).hexdigest()
        (self.release / "sha256sums").write_text(
            f"{digest}  {archive_name}\n", encoding="utf-8"
        )
        (self.release / "sha256sums.sig").write_text("stub\n", encoding="utf-8")
        (self.release / "allowed_signers").write_text("stub\n", encoding="utf-8")

    def _run_install(self, version: str, extra_env: dict[str, str] | None = None):
        env = os.environ.copy()
        env["PATH"] = f"{self.stubs}:{env.get('PATH', '')}"
        env["DROPTERM_VERSION"] = version
        env["DROPTERM_PREFIX"] = str(self.prefix)
        env["DROPTERM_APP_DIR"] = str(self.app_dir)
        env["DROPTERM_NO_MODIFY_PATH"] = "1"
        env["HOME"] = str(self.home)
        env["TMPDIR"] = str(self.scratch_tmp)
        env.pop("XDG_DATA_HOME", None)
        if extra_env:
            env.update(extra_env)
        return subprocess.run(
            ["sh", str(INSTALL_SCRIPT)],
            capture_output=True,
            text=True,
            env=env,
        )

    def test_install_sh_syntax(self):
        res = subprocess.run(
            ["sh", "-n", str(INSTALL_SCRIPT)],
            capture_output=True,
            text=True,
        )
        self.assertEqual(res.returncode, 0, res.stderr)

    def test_installs_app_bundle_replaces_regular_bin_with_symlink_and_seats_completions(
        self,
    ):
        fake_bin = self.root / "dropterm-bin"
        fake_bin.write_text("#!/bin/sh\necho bundled-dropterm\n", encoding="utf-8")
        os.chmod(fake_bin, 0o755)

        stage_dir = self.root / "bundle-stage"
        subprocess.run(
            ["sh", str(STAGE_SCRIPT), str(fake_bin), "0.8.0", str(stage_dir)],
            check=True,
        )
        self._pack_release("0.8.0", stage_dir, "DropTerm.app")

        # Seed a legacy regular binary and a stale bundle file to verify clean upgrade.
        (self.prefix / "bin").mkdir(parents=True)
        (self.prefix / "bin" / "dropterm").write_text("old-binary\n", encoding="utf-8")
        stale = self.app_dir / "DropTerm.app" / "Contents" / "stale.txt"
        stale.parent.mkdir(parents=True)
        stale.write_text("stale\n", encoding="utf-8")

        res = self._run_install("0.8.0")
        self.assertEqual(
            res.returncode, 0, f"stdout:\n{res.stdout}\nstderr:\n{res.stderr}"
        )

        installed_app = self.app_dir / "DropTerm.app"
        installed_exe = installed_app / "Contents" / "MacOS" / "dropterm"
        self.assertTrue((installed_app / "Contents" / "Info.plist").is_file())
        self.assertTrue(installed_exe.is_file())
        self.assertTrue(
            (installed_app / "Contents" / "Resources" / "DropTerm.icns").is_file()
        )
        self.assertTrue(
            (
                installed_app / "Contents" / "Resources" / "completions-extended.toml"
            ).is_file()
        )
        self.assertFalse(stale.exists(), "stale file survived bundle replacement")

        cli_link = self.prefix / "bin" / "dropterm"
        self.assertTrue(
            cli_link.is_symlink(), "prefix/bin/dropterm should be a symlink"
        )
        self.assertEqual(os.readlink(cli_link), str(installed_exe))

        run_cli = subprocess.run([str(cli_link)], capture_output=True, text=True)
        self.assertEqual(run_cli.returncode, 0)
        self.assertEqual(run_cli.stdout.strip(), "bundled-dropterm")

        support_comp = (
            self.home
            / "Library"
            / "Application Support"
            / "io.github.l1br3_io.dropterm"
            / "completions-extended.toml"
        )
        self.assertTrue(support_comp.is_file())
        self.assertEqual(support_comp.read_bytes(), EXTENDED_COMPLETIONS.read_bytes())
        self.assertIn("DropTerm.app", res.stdout)
        self.assertIn("open -a DropTerm", res.stdout)

    def test_bundle_install_respects_absolute_xdg_data_home(self):
        fake_bin = self.root / "dropterm-bin"
        fake_bin.write_text("#!/bin/sh\necho xdg-dropterm\n", encoding="utf-8")
        os.chmod(fake_bin, 0o755)

        stage_dir = self.root / "bundle-stage-xdg"
        subprocess.run(
            ["sh", str(STAGE_SCRIPT), str(fake_bin), "0.8.0", str(stage_dir)],
            check=True,
        )
        self._pack_release("0.8.0", stage_dir, "DropTerm.app")

        xdg_dir = self.root / "xdg-data"
        res = self._run_install("0.8.0", {"XDG_DATA_HOME": str(xdg_dir)})
        self.assertEqual(
            res.returncode, 0, f"stdout:\n{res.stdout}\nstderr:\n{res.stderr}"
        )
        self.assertTrue(
            (
                xdg_dir / "io.github.l1br3_io.dropterm" / "completions-extended.toml"
            ).is_file()
        )

    def test_legacy_usr_tarball_fallback_still_installs_bare_binary(self):
        legacy_tree = self.root / "legacy-tree"
        (legacy_tree / "usr" / "bin").mkdir(parents=True)
        (legacy_tree / "usr" / "share" / "io.github.l1br3_io.dropterm").mkdir(
            parents=True
        )
        legacy_bin = legacy_tree / "usr" / "bin" / "dropterm"
        legacy_bin.write_text("#!/bin/sh\necho legacy-dropterm\n", encoding="utf-8")
        os.chmod(legacy_bin, 0o755)
        (
            legacy_tree
            / "usr"
            / "share"
            / "io.github.l1br3_io.dropterm"
            / "completions-extended.toml"
        ).write_text("# legacy completions\n", encoding="utf-8")
        self._pack_release("0.7.0", legacy_tree, "usr")

        res = self._run_install("0.7.0")
        self.assertEqual(
            res.returncode, 0, f"stdout:\n{res.stdout}\nstderr:\n{res.stderr}"
        )

        installed_bin = self.prefix / "bin" / "dropterm"
        self.assertTrue(installed_bin.is_file())
        self.assertFalse(installed_bin.is_symlink())
        self.assertFalse((self.app_dir / "DropTerm.app").exists())
        support_comp = (
            self.home
            / "Library"
            / "Application Support"
            / "io.github.l1br3_io.dropterm"
            / "completions-extended.toml"
        )
        self.assertEqual(
            support_comp.read_text(encoding="utf-8"), "# legacy completions\n"
        )


class PackagingWiringTest(unittest.TestCase):
    def test_justfile_exposes_stage_macos_bundle_and_updates_darwin_install_uninstall(
        self,
    ):
        text = JUSTFILE.read_text(encoding="utf-8")
        self.assertIn("stage-macos-bundle", text)
        self.assertIn("scripts/stage-macos-bundle.sh", text)
        self.assertIn("DropTerm.app", text)

    def test_release_workflow_stages_and_tars_dropterm_app(self):
        text = RELEASE_WORKFLOW.read_text(encoding="utf-8")
        start = text.index("\n  build-macos:\n")
        end = text.index("\n  release:\n")
        job = text[start:end]
        self.assertIn("stage-macos-bundle", job)
        self.assertIn(
            'tar -C stage -czf "dropterm-${ver}-aarch64-macos.tar.gz" DropTerm.app', job
        )


if __name__ == "__main__":
    unittest.main()
