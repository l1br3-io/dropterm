// SPDX-License-Identifier: GPL-3.0-only

//! The gallery's pins (plugin-examples chunk Task 2): the moved
//! examples check green through the core check function — every dir
//! scans as a plugin, every script byte-compiles, zero faults — and
//! every relative link in the kit's READMEs resolves, anchors
//! included. The link half applies the `just docs-check` recipe's
//! semantics to `plugin-kit/`, which that recipe does not read yet
//! (open question 4), so the kit's links are held structurally until
//! it does. Paths from `CARGO_MANIFEST_DIR`, the lib through
//! `dropterm::core` — the house shape of the sibling pins.

use std::fs;
use std::path::{Path, PathBuf};

use dropterm::core::plugins_check;

/// The gallery at its new home, from the crate's manifest dir.
fn examples_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("plugin-kit")
        .join("examples")
}

/// The gallery's READMEs: the index at the top, then one per example
/// dir, in dir order.
fn kit_readmes() -> Vec<PathBuf> {
    let root = examples_dir();
    let mut readmes = vec![root.join("README.md")];
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)
        .expect("read the examples dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    readmes.extend(dirs.into_iter().map(|dir| dir.join("README.md")));
    readmes
}

/// The ruled verdict over the gallery: zero faults — every dir scans
/// as a plugin, every script byte-compiles, warnings allowed. The
/// standing count derives from the dir itself, so every example dir
/// standing up is the pin and a new example rides it unchanged.
#[test]
fn examples_pin_the_gallery_checks_green_through_the_check_function() {
    let dir = examples_dir();
    let standing = fs::read_dir(&dir)
        .expect("read the examples dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .count();
    assert!(
        standing > 0,
        "the gallery stands: no example dirs under {}",
        dir.display()
    );
    let verdict = plugins_check::check(&dir);
    assert_eq!(
        verdict.fault_count(),
        0,
        "zero faults over the gallery: {:?}",
        verdict.findings
    );
    assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
    assert_eq!(
        verdict.plugins, standing,
        "every dir under the gallery stood up as a plugin: {:?}",
        verdict.findings
    );
}

/// Every relative link in every kit README resolves — the file and,
/// when the link carries one, its anchor. Absolute and `mailto:`
/// links are skipped, as docs-check skips them.
#[test]
fn examples_pin_the_kits_links_resolve() {
    let mut bad: Vec<String> = Vec::new();
    for readme in kit_readmes() {
        let text = fs::read_to_string(&readme)
            .unwrap_or_else(|err| panic!("read {}: {err}", readme.display()));
        let own_anchors = heading_anchors(&text);
        for target in link_targets(&text) {
            if target.contains("://") || target.starts_with("mailto:") {
                continue;
            }
            let (path_part, fragment) = match target.split_once('#') {
                Some((path, fragment)) => (path, Some(fragment)),
                None => (target.as_str(), None),
            };
            if path_part.is_empty() {
                if let Some(fragment) = fragment
                    && !own_anchors.contains(&fragment.to_string())
                {
                    bad.push(format!("{}: missing anchor {target}", readme.display()));
                }
                continue;
            }
            let resolved = readme
                .parent()
                .expect("a readme always has a parent dir")
                .join(path_part);
            if !resolved.is_file() {
                bad.push(format!("{}: missing file {target}", readme.display()));
                continue;
            }
            if let Some(fragment) = fragment {
                let target_text = fs::read_to_string(&resolved)
                    .unwrap_or_else(|err| panic!("read {}: {err}", resolved.display()));
                if !heading_anchors(&target_text).contains(&fragment.to_string()) {
                    bad.push(format!("{}: missing anchor {target}", readme.display()));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "dangling kit links:\n  {}",
        bad.join("\n  ")
    );
}

/// The doc-link targets in one markdown text — the docs-check
/// recipe's link scan with its verbatim semantics: `[text](target
/// "title")`, the target ending at the first `)` or whitespace, an
/// optional quoted title after it. Anything else is not a link the
/// recipe sees.
fn link_targets(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut targets = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'[' {
            i += 1;
            continue;
        }
        let Some(close) = bytes[i + 1..]
            .iter()
            .position(|&b| b == b']')
            .map(|offset| i + 1 + offset)
        else {
            break;
        };
        if bytes.get(close + 1) != Some(&b'(') {
            i = close + 1;
            continue;
        }
        let open = close + 1;
        let Some(inner_end) = bytes[open + 1..]
            .iter()
            .position(|&b| b == b')')
            .map(|offset| open + 1 + offset)
        else {
            break;
        };
        let inner = &text[open + 1..inner_end];
        let target = inner.split_whitespace().next().unwrap_or("");
        let after = &inner[target.len()..];
        let title_shape = after.trim_start().starts_with('"') && after.trim_end().ends_with('"');
        if !target.is_empty() && (after.is_empty() || title_shape) {
            targets.push(target.to_string());
        }
        i = inner_end + 1;
    }
    targets
}

/// The heading anchors of one markdown text — the docs-check
/// recipe's derivation: each `#`-heading lowercased, characters
/// outside word/whitespace/dash dropped, whitespace runs collapsed
/// to one dash.
fn heading_anchors(text: &str) -> Vec<String> {
    let mut anchors = Vec::new();
    for line in text.lines() {
        let after_hashes = line.trim_start_matches('#');
        let headed = after_hashes.len() != line.len()
            && after_hashes.starts_with(|c: char| c.is_whitespace());
        if !headed {
            continue;
        }
        let stripped: String = after_hashes
            .trim()
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || c.is_whitespace() || *c == '-')
            .collect();
        let mut anchor = String::new();
        let mut in_space = false;
        for c in stripped.chars() {
            if c.is_whitespace() {
                in_space = true;
            } else {
                if in_space && !anchor.is_empty() {
                    anchor.push('-');
                }
                in_space = false;
                anchor.push(c);
            }
        }
        anchors.push(anchor);
    }
    anchors
}
