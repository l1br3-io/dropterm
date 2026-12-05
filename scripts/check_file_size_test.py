"""Tests for the file-length gate, scripts/check_file_size.py.

One test per rule: the cap is exclusive, a pinned file may not grow, a
pinned file at or under the cap must leave the list, an unlisted file over
the cap fails, a missing pinned file fails, malformed and duplicate rows
fail, target/ stays out of scan, and non-Rust files are ignored.
unittest, temporary directories, standard library only.
"""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_file_size


def write_lines(path, count):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("x\n" * count, encoding="utf-8")


class CheckFileSizeTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.allowlist = self.root / "scripts" / "file-size-allowlist.txt"
        self.allowlist.parent.mkdir(parents=True)
        self.allowlist.write_text("", encoding="utf-8")

    def tearDown(self):
        self.tmp.cleanup()

    def src(self, rel, count):
        write_lines(self.root / rel, count)

    def run_check(self, limit=100):
        measured = check_file_size.scan(self.root)
        pinned = check_file_size.load_allowlist(self.allowlist)
        return check_file_size.failures(measured, pinned, limit=limit)

    def test_exactly_at_the_cap_passes(self):
        self.src("dropterm/src/at.rs", 100)
        self.assertEqual(self.run_check(), [])

    def test_over_the_cap_unlisted_fails(self):
        self.src("dropterm/src/big.rs", 101)
        problems = self.run_check()
        self.assertEqual(len(problems), 1)
        self.assertIn("too many lines (101 > 100)", problems[0])

    def test_pinned_file_at_its_pin_passes(self):
        self.src("dropterm/src/big.rs", 400)
        self.allowlist.write_text("dropterm/src/big.rs 400\n", encoding="utf-8")
        self.assertEqual(self.run_check(), [])

    def test_pinned_file_may_not_grow(self):
        self.src("dropterm/src/big.rs", 401)
        self.allowlist.write_text("dropterm/src/big.rs 400\n", encoding="utf-8")
        problems = self.run_check()
        self.assertEqual(len(problems), 1)
        self.assertIn("grew to 401", problems[0])

    def test_pinned_file_under_the_cap_must_leave_the_list(self):
        self.src("dropterm/src/now-small.rs", 90)
        self.allowlist.write_text("dropterm/src/now-small.rs 400\n", encoding="utf-8")
        problems = self.run_check()
        self.assertEqual(len(problems), 1)
        self.assertIn("delete its entry", problems[0])

    def test_missing_pinned_file_fails(self):
        self.allowlist.write_text("dropterm/src/gone.rs 4000\n", encoding="utf-8")
        problems = self.run_check()
        self.assertEqual(len(problems), 1)
        self.assertIn("not found", problems[0])

    def test_target_is_not_scanned(self):
        self.src("dropterm/target/debug/build.rs", 500)
        self.assertEqual(self.run_check(), [])

    def test_non_rust_files_are_ignored(self):
        self.src("dropterm/notes.txt", 500)
        self.assertEqual(self.run_check(), [])

    def test_comments_and_blanks_are_ignored(self):
        self.src("dropterm/src/big.rs", 400)
        self.allowlist.write_text(
            "# pinned 2026-12-06\n\ndropterm/src/big.rs 400  # rustc tidy cap\n",
            encoding="utf-8",
        )
        self.assertEqual(self.run_check(), [])

    def test_malformed_row_fails(self):
        self.allowlist.write_text("dropterm/src/big.rs\n", encoding="utf-8")
        with self.assertRaises(ValueError):
            check_file_size.load_allowlist(self.allowlist)

    def test_duplicate_row_fails(self):
        self.allowlist.write_text(
            "dropterm/src/big.rs 400\ndropterm/src/big.rs 400\n", encoding="utf-8"
        )
        with self.assertRaises(ValueError):
            check_file_size.load_allowlist(self.allowlist)


if __name__ == "__main__":
    unittest.main()
