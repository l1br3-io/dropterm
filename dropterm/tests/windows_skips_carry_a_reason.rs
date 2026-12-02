// SPDX-License-Identifier: GPL-3.0-only

//! The Windows-skip pin (windows-tests spec): every test skipped on
//! Windows carries a reason that starts with `windows-tests:`. The
//! skips land as `#[cfg_attr(target_os = "windows", ignore = "...")]`
//! and rustfmt wraps the long ones, so this pin reads each attribute
//! whole — from its opening `#[cfg_attr(` to the line that closes it —
//! instead of matching a single line a wrap would hide. It pins no
//! counts (tests arrive daily); a skip without its reason fails
//! `just check` on every platform.

use std::path::{Path, PathBuf};

/// Every `.rs` file under the package's `src/` and `tests/`: the unit
/// tests live inline and in `tests.rs` siblings, and the integration
/// tests are this pin's neighbours. Each file holds test code a
/// `cfg_attr` skip could hide in.
fn test_sources() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read test source tree") {
            let path = entry.expect("read test source entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut out = Vec::new();
    walk(&root.join("src"), &mut out);
    walk(&root.join("tests"), &mut out);
    out
}

/// The attribute's text, whole: from the line holding the opening
/// `#[cfg_attr(` through the line where the parentheses opened by it
/// close again. Depth counting keeps rustfmt's wrapped house form and
/// the one-line form one code path.
fn whole_attribute(lines: &[&str], start: usize) -> String {
    let mut depth: i32 = 0;
    let mut opened = false;
    let mut text = String::new();
    for line in &lines[start..] {
        for ch in line.chars() {
            match ch {
                '(' => {
                    depth += 1;
                    opened = true;
                }
                ')' => depth -= 1,
                _ => {}
            }
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(line);
        if opened && depth <= 0 {
            return text;
        }
    }
    text
}

#[test]
fn every_windows_skip_carries_a_reason() {
    for path in test_sources() {
        let text = std::fs::read_to_string(&path).expect("read test source");
        let lines: Vec<&str> = text.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            // A comment is never an attribute: the module docs quote
            // the attribute's own shape, and the walk reads only real
            // ones.
            if line.trim_start().starts_with("//") || !line.contains("#[cfg_attr(") {
                continue;
            }
            let attribute = whole_attribute(&lines, n);
            if !attribute.contains("target_os = \"windows\"") || !attribute.contains("ignore = \"")
            {
                continue;
            }
            let reason = attribute
                .split_once("ignore = \"")
                .map(|(_, rest)| rest.split('"').next().unwrap_or_default());
            assert!(
                reason.is_some_and(|r| r.starts_with("windows-tests:")),
                "{}:{}: a Windows skip without its reason:\n{}",
                path.display(),
                n + 1,
                attribute
            );
        }
    }
}
