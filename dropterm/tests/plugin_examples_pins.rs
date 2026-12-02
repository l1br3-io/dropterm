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
use dropterm::core::plugins_vocabulary::{self, VocabGroup};

/// The gallery at its new home, from the crate's manifest dir.
fn examples_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("plugin-kit")
        .join("examples")
}

/// The gallery's READMEs: the kit's own entry point, the index at the
/// top of the gallery, then one per example dir, in dir order. The
/// kit README rides the same structural check (plugin-authoring-guide
/// chunk, the open question 4 boundary) until docs-check learns
/// `plugin-kit/`.
fn kit_readmes() -> Vec<PathBuf> {
    let kit_readme = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("plugin-kit")
        .join("README.md");
    let mut readmes = vec![kit_readme, examples_dir().join("README.md")];
    let mut dirs: Vec<PathBuf> = fs::read_dir(examples_dir())
        .expect("read the examples dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    readmes.extend(dirs.into_iter().map(|dir| dir.join("README.md")));
    readmes
}

/// The gallery's example dirs, sorted by name.
fn example_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(examples_dir())
        .expect("read the examples dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs
}

/// The ruled verdict over the gallery: the pinned line, zero faults,
/// zero warnings, nine advisory notes. Every dir scans as a plugin,
/// every script byte-compiles, and no script-side lint finds anything
/// to say about a shipped example. The standing count derives from the
/// dir itself, so every example dir standing up is the pin and a new
/// example rides it unchanged.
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
    assert_eq!(
        verdict.warning_count(),
        0,
        "zero warnings over the gallery: {:?}",
        verdict.findings
    );
    assert_eq!(
        verdict.advisory_count(),
        9,
        "the gallery's advisory notes, all container words: {:?}",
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

// ── The index and the corpus (plugin-examples chunk Task 5) ─────────

/// The map section's title for one vocabulary group — the coverage
/// map's own headers, mirrored here so the pin can walk the map by
/// group (the house shape of the sibling pins' title mirrors).
fn map_group_title(group: VocabGroup) -> &'static str {
    match group {
        VocabGroup::ManifestKey => "Manifest keys",
        VocabGroup::CommandKey => "Command keys",
        VocabGroup::SettingRowKey => "Setting-row keys",
        VocabGroup::SettingKind => "Setting kinds",
        VocabGroup::ProfileKey => "Profile keys",
        VocabGroup::BandKey => "Band keys",
        VocabGroup::EdgeWord => "Edge words",
        VocabGroup::PanelKey => "Panel keys",
        VocabGroup::SummonWord => "Summon words",
        VocabGroup::MenuRowKey => "Menu-row keys",
        VocabGroup::WhenWord => "When words",
        VocabGroup::PermissionSlug => "Permission slugs",
        VocabGroup::ActivationToken => "Activation tokens",
        VocabGroup::StyleRuleKey => "Style-rule keys",
        VocabGroup::TerminalEvent => "Terminal events",
        VocabGroup::BusEvent => "Other bus events",
        VocabGroup::ModuleName => "Module names",
        VocabGroup::NestedCall => "Nested calls",
        VocabGroup::ContainerWord => "Container words",
        VocabGroup::IdGrammar => "Id grammar",
    }
}

/// Every example appears in the index: the top README names each dir
/// under the gallery.
#[test]
fn examples_pin_the_index_carries_every_example() {
    let index =
        fs::read_to_string(examples_dir().join("README.md")).expect("read the index README");
    let mut missing: Vec<String> = Vec::new();
    for dir in example_dirs() {
        let name = dir
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .expect("example dir names are UTF-8");
        if !index.contains(name) {
            missing.push(name.to_string());
        }
    }
    assert!(
        missing.is_empty(),
        "the index misses these examples: {}",
        missing.join(", ")
    );
}

/// Every vocabulary row is mapped: the coverage map's section for the
/// row's group carries the row's name on a table row, and that row is
/// explicit — it names an example, waives with a reason, or says
/// gap. Nothing silently absent.
#[test]
fn examples_pin_the_map_carries_every_vocabulary_row() {
    let map = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("plugin-kit")
            .join("coverage.md"),
    )
    .expect("read the coverage map");
    let mut bad: Vec<String> = Vec::new();
    for row in plugins_vocabulary::rows() {
        let title = map_group_title(row.group);
        let Some(section_start) = map.find(&format!("## {title}\n")) else {
            bad.push(format!("the map has no `{title}` section"));
            continue;
        };
        let rest = &map[section_start..];
        let section_end = rest[3..]
            .find("\n## ")
            .map(|offset| offset + 4)
            .unwrap_or(rest.len());
        let section = &rest[..section_end];
        let line_prefix = format!("| `{}` ", row.name);
        let Some(line) = section.lines().find(|line| line.starts_with(&line_prefix)) else {
            bad.push(format!("the map's `{title}` section misses `{}`", row.name));
            continue;
        };
        if !(line.contains("example") || line.contains("waived") || line.contains("gap")) {
            bad.push(format!(
                "the map's row for `{}` ({title}) names neither an example, a waiver, nor a gap: {line}",
                row.name
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "the coverage map does not carry every vocabulary row:\n  {}",
        bad.join("\n  ")
    );
}

/// One fenced block of the corpus: a heading, then the file's text
/// behind a fence long enough to out-run any fence run inside it.
fn corpus_block(title: &str, language: &str, text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat(longest.max(2) + 1);
    let text = if text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    };
    format!("### {title}\n\n{fence}{language}\n{text}{fence}\n")
}

/// The corpus, rendered from the dirs — the whole gallery in one
/// document: the index README, then each example's README and files,
/// in dir order, files sorted. The dirs are the source; the corpus is
/// never hand-edited (decision 7).
fn corpus_text() -> String {
    let root = examples_dir();
    let mut out = String::from("# The corpus — the whole gallery in one file\n\n");
    out.push_str(
        "Generated from the example dirs; never hand-edited — the dirs\n\
         are the source (SPEC decision 7). Held byte-equal by\n\
         `examples_corpus_held_byte_equal` in\n\
         `dropterm/tests/plugin_examples_pins.rs`; regenerate after any\n\
         dir change with:\n\n\
         \x20   DROPTERM_REGENERATE_CORPUS=1 just test examples_corpus\n\n",
    );
    let index = fs::read_to_string(root.join("README.md")).expect("read the index README");
    out.push_str(&corpus_block("README.md (the index)", "markdown", &index));
    for dir in example_dirs() {
        let name = dir
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .expect("example dir names are UTF-8")
            .to_string();
        out.push_str(&format!("\n## {name}\n\n"));
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)
            .expect("read the example dir")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        // The README leads; the rest follow, each group alphabetical.
        let (readmes, rest): (Vec<PathBuf>, Vec<PathBuf>) = files
            .into_iter()
            .partition(|path| path.file_name() == Some(std::ffi::OsStr::new("README.md")));
        for path in readmes.into_iter().chain(rest) {
            let file_name = path
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .expect("example file names are UTF-8");
            let text = fs::read_to_string(&path)
                .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
            let language = match file_name.rsplit_once('.').map(|(_, ext)| ext) {
                Some("json") => "json",
                Some("lua") => "lua",
                Some("md") => "markdown",
                _ => "",
            };
            out.push_str(&corpus_block(file_name, language, &text));
            out.push('\n');
        }
    }
    out
}

/// The corpus is the dirs, byte for byte: any dir change without a
/// regeneration fails here.
#[test]
fn examples_corpus_held_byte_equal() {
    let corpus_path = examples_dir().join("corpus.md");
    let rendered = corpus_text();
    let standing = fs::read_to_string(&corpus_path).unwrap_or_else(|err| {
        panic!(
            "read {}: {err} — regenerate it with DROPTERM_REGENERATE_CORPUS=1 just test examples_corpus",
            corpus_path.display()
        )
    });
    assert_eq!(
        rendered, standing,
        "the corpus drifted from the dirs — regenerate with DROPTERM_REGENERATE_CORPUS=1 just test examples_corpus"
    );
}

/// The corpus's regeneration path, blessed like a snapshot tool: a
/// normal run writes nothing; with `DROPTERM_REGENERATE_CORPUS` set
/// the rendered corpus overwrites the file. The env var is read and
/// never restored — the write is the requested behavior.
#[test]
fn examples_corpus_regenerate_when_asked() {
    let Ok(bless) = std::env::var("DROPTERM_REGENERATE_CORPUS") else {
        return;
    };
    if bless.is_empty() {
        return;
    }
    let corpus_path = examples_dir().join("corpus.md");
    fs::write(&corpus_path, corpus_text())
        .unwrap_or_else(|err| panic!("write {}: {err}", corpus_path.display()));
}
