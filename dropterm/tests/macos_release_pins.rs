// SPDX-License-Identifier: GPL-3.0-only

//! The macOS release pins (the `macos-release` chunk): what the lane
//! claims about the repo's files, held to their text. `just install`'s
//! Darwin arm and `scripts/install.sh`'s are pinned here, the release
//! workflow's `build-macos` job and its `MACOS_RELEASE` publish flag
//! with them, and the docs that carry the lane's truth after those.
//! Paths from `CARGO_MANIFEST_DIR`, the shape of the sibling plugin
//! pins. Every test name begins `macos_release_`, so
//! `V=1 just test macos_release -- --nocapture` runs the file alone.

use std::path::Path;

/// A file at the workspace root (`dropterm/..`), read whole.
fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()))
}

/// One recipe of the justfile, whole: its header line and every
/// indented or blank line after it, up to the next top-level line. A
/// recipe body is always indented, so the next unindented line is
/// where a recipe, a variable, or a setting opens.
fn justfile_recipe(name: &str) -> String {
    let justfile = repo_file("justfile");
    let mut lines = justfile.lines();
    let header = lines
        .by_ref()
        .find(|line| {
            line.strip_prefix(name)
                .is_some_and(|rest| rest.starts_with(':') || rest.starts_with(' '))
        })
        .unwrap_or_else(|| panic!("the justfile has no recipe `{name}`"));
    let mut recipe = vec![header];
    recipe.extend(lines.take_while(|line| line.trim().is_empty() || line.starts_with(' ')));
    recipe.join("\n")
}

#[test]
fn macos_release_install_stages_no_desktop_files_on_darwin() {
    let recipe = justfile_recipe("install");
    assert!(
        recipe.contains("Darwin"),
        "the install recipe has no Darwin arm:\n{recipe}"
    );

    let lines: Vec<&str> = recipe.lines().collect();
    let else_at = lines
        .iter()
        .position(|line| line.trim() == "else")
        .unwrap_or_else(|| panic!("the install recipe has no else arm:\n{recipe}"));
    let (darwin_arm, linux_arm) = (&lines[..else_at], &lines[else_at + 1..]);
    let staged = |arm: &[&str], file: &str| arm.iter().filter(|line| line.contains(file)).count();

    for linux_only in ["{{desktop-src}}", "{{metainfo-src}}", "{{icon-src}}"] {
        assert_eq!(
            staged(darwin_arm, linux_only),
            0,
            "the Darwin arm stages {linux_only}:\n{recipe}"
        );
        assert!(
            staged(linux_arm, linux_only) > 0,
            "the Linux arm no longer stages {linux_only}:\n{recipe}"
        );
    }
    assert_eq!(
        staged(darwin_arm, "{{ext-dir}}/"),
        0,
        "the Darwin arm stages Shell extension files:\n{recipe}"
    );
    assert_eq!(
        staged(linux_arm, "{{ext-dir}}/"),
        7,
        "the Linux arm stages {} of its seven Shell extension files:\n{recipe}",
        staged(linux_arm, "{{ext-dir}}/")
    );

    for both in ["{{bin-src}}", "{{completions-extended-src}}"] {
        assert!(
            staged(darwin_arm, both) > 0,
            "the Darwin arm does not install {both}:\n{recipe}"
        );
        assert!(
            staged(linux_arm, both) > 0,
            "the Linux arm does not install {both}:\n{recipe}"
        );
    }
}
