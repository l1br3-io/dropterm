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
/// zero warnings, thirteen advisory notes. Every dir scans as a plugin,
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
        13,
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

/// Every relative link in every kit README and in the corpus resolves
/// — the file and, when the link carries one, its anchor. Absolute and
/// `mailto:` links are skipped, as docs-check skips them.
#[test]
fn examples_pin_the_kits_links_resolve() {
    let mut bad: Vec<String> = Vec::new();
    let mut files = kit_readmes();
    files.push(examples_dir().join("corpus.md"));
    for file in files {
        bad.extend(dangling_links_in(&file));
    }
    assert!(
        bad.is_empty(),
        "dangling kit links:\n  {}",
        bad.join("\n  ")
    );
}

/// The relative links in one markdown file that resolve to no file, or
/// to a file without the anchor they name.
fn dangling_links_in(file: &Path) -> Vec<String> {
    let mut bad = Vec::new();
    let text =
        fs::read_to_string(file).unwrap_or_else(|err| panic!("read {}: {err}", file.display()));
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
                bad.push(format!("{}: missing anchor {target}", file.display()));
            }
            continue;
        }
        let resolved = file
            .parent()
            .expect("a markdown file always has a parent dir")
            .join(path_part);
        if !resolved.is_file() {
            bad.push(format!("{}: missing file {target}", file.display()));
            continue;
        }
        if let Some(fragment) = fragment {
            let target_text = fs::read_to_string(&resolved)
                .unwrap_or_else(|err| panic!("read {}: {err}", resolved.display()));
            if !heading_anchors(&target_text).contains(&fragment.to_string()) {
                bad.push(format!("{}: missing anchor {target}", file.display()));
            }
        }
    }
    bad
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
        VocabGroup::TabMenuRowKey => "Tab-menu-row keys",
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

/// One example's two files as the coverage pin reads them.
struct ExampleFiles {
    dir: String,
    manifest: Option<serde_json::Value>,
    script: Option<String>,
}

/// The gallery's examples with their parsed manifest and their script
/// text, in dir order.
fn example_files() -> Vec<ExampleFiles> {
    example_dirs()
        .into_iter()
        .map(|dir| {
            let manifest = fs::read(dir.join("plugin.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok());
            let script = fs::read_to_string(dir.join("plugin.lua")).ok();
            ExampleFiles {
                dir: dir
                    .file_name()
                    .and_then(std::ffi::OsStr::to_str)
                    .expect("example dir names are UTF-8")
                    .to_owned(),
                manifest,
                script,
            }
        })
        .collect()
}

/// The files a group's names are read from: the manifest for its keys
/// and words, the script for its calls and events, both for a style
/// rule's keys (declared in the manifest or written through
/// `dropterm.styles`). A derived name (a grammar row) is written by no
/// file and answers `None`.
fn reads_from(group: VocabGroup, grammar: bool) -> Option<&'static [&'static str]> {
    if grammar {
        return None;
    }
    match group {
        VocabGroup::ModuleName
        | VocabGroup::NestedCall
        | VocabGroup::TerminalEvent
        | VocabGroup::BusEvent
        | VocabGroup::ContainerWord => Some(&["plugin.lua"]),
        VocabGroup::StyleRuleKey => Some(&["plugin.json", "plugin.lua"]),
        _ => Some(&["plugin.json"]),
    }
}

/// Whether an example's manifest uses `name` as the group's kind of
/// thing: a top-level key, a row key, a row's word, or an entry of a
/// list.
fn manifest_uses(manifest: &serde_json::Value, group: VocabGroup, name: &str) -> bool {
    use serde_json::Value;
    let rows = |key: &str| -> &[Value] {
        manifest
            .get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    };
    let has_key = |items: &[Value], key: &str| items.iter().any(|item| item.get(key).is_some());
    let has_word = |items: &[Value], key: &str, word: &str| {
        items
            .iter()
            .any(|item| item.get(key).and_then(Value::as_str) == Some(word))
    };
    let lists = |key: &str, word: &str| rows(key).iter().any(|entry| entry.as_str() == Some(word));
    match group {
        VocabGroup::ManifestKey => manifest.get(name).is_some(),
        VocabGroup::CommandKey => has_key(rows("commands"), name),
        VocabGroup::SettingRowKey => has_key(rows("settings"), name),
        VocabGroup::SettingKind => has_word(rows("settings"), "type", name),
        VocabGroup::ProfileKey => has_key(rows("profiles"), name),
        VocabGroup::BandKey => has_key(rows("bands"), name),
        VocabGroup::EdgeWord => has_word(rows("bands"), "edge", name),
        VocabGroup::PanelKey => has_key(rows("panels"), name),
        VocabGroup::SummonWord => has_word(rows("panels"), "on_summon", name),
        VocabGroup::MenuRowKey => has_key(rows("menu"), name),
        VocabGroup::WhenWord => has_word(rows("menu"), "when", name),
        VocabGroup::TabMenuRowKey => has_key(rows("tab-menu"), name),
        VocabGroup::PermissionSlug => lists("permissions", name),
        VocabGroup::ActivationToken => lists("activation", name),
        VocabGroup::StyleRuleKey => has_key(rows("styles"), name),
        // The one id-grammar word a manifest could write: the shell's
        // own band id.
        VocabGroup::IdGrammar => has_word(rows("bands"), "id", name),
        _ => false,
    }
}

/// Whether an example uses `name` as the group's kind of thing, read
/// from the files the group's names live in.
fn uses(example: &ExampleFiles, group: VocabGroup, name: &str) -> bool {
    let Some(files) = reads_from(group, false) else {
        return false;
    };
    files.iter().any(|file| match *file {
        "plugin.json" => example
            .manifest
            .as_ref()
            .is_some_and(|manifest| manifest_uses(manifest, group, name)),
        _ => example
            .script
            .as_ref()
            .is_some_and(|script| plugins_check::script_uses(script, group, name)),
    })
}

/// One map row's "Demonstrated by" cell, parsed.
enum MapRow {
    /// The cited example dirs (`every example` names them all) and,
    /// when the row names them, the files.
    Covered {
        dirs: Vec<String>,
        files: Vec<String>,
    },
    /// Waived or a gap: no example carries the name.
    NotCarried,
}

fn parse_map_row(line: &str, every: &[String]) -> MapRow {
    let cell = line.split('|').nth(2).unwrap_or_default().trim();
    if cell.starts_with("waived") || cell.starts_with("**gap**") {
        return MapRow::NotCarried;
    }
    let mut dirs: Vec<String> = cell
        .match_indices("](examples/")
        .filter_map(|(at, matched)| {
            cell[at + matched.len()..]
                .split("/README.md)")
                .next()
                .map(str::to_owned)
        })
        .collect();
    if cell.contains("every example") {
        dirs.extend(every.iter().cloned());
    }
    let files: Vec<String> = ["plugin.json", "plugin.lua"]
        .iter()
        .filter(|file| cell.contains(&format!("`{file}`")))
        .map(|file| (*file).to_owned())
        .collect();
    MapRow::Covered { dirs, files }
}

/// The coverage map is true in both directions. A covered row's cited
/// examples really use the name, in the file the row names, and every
/// example using the name is cited; a waived or gap name is used by no
/// example. "Used" is what the referee's scanner and the manifest's
/// parsed keys say, so the map cannot drift from the files. A derived
/// name (a grammar row) is written by no file and is checked for
/// presence alone, by the pin above.
#[test]
fn examples_pin_the_map_is_true_in_both_directions() {
    let map = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("plugin-kit")
            .join("coverage.md"),
    )
    .expect("read the coverage map");
    let examples = example_files();
    let every: Vec<String> = examples.iter().map(|example| example.dir.clone()).collect();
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
        let line_prefix = format!("| `{}` ", row.name);
        let Some(line) = rest[..section_end]
            .lines()
            .find(|l| l.starts_with(&line_prefix))
        else {
            bad.push(format!("the map's `{title}` section misses `{}`", row.name));
            continue;
        };
        let Some(files) = reads_from(row.group, row.grammar.is_some()) else {
            continue;
        };
        let users: Vec<&str> = examples
            .iter()
            .filter(|example| uses(example, row.group, row.name))
            .map(|example| example.dir.as_str())
            .collect();
        match parse_map_row(line, &every) {
            MapRow::NotCarried => {
                if !users.is_empty() {
                    bad.push(format!(
                        "`{}` ({title}) is waived or a gap, but {} use it",
                        row.name,
                        users.join(", ")
                    ));
                }
            }
            MapRow::Covered { dirs, files: cited } => {
                let mut want: Vec<&str> = files.to_vec();
                want.sort_unstable();
                let mut got = cited.clone();
                got.sort_unstable();
                if got != want {
                    bad.push(format!(
                        "`{}` ({title}) cites files {cited:?}; its names live in {want:?}",
                        row.name
                    ));
                }
                for dir in &dirs {
                    match examples.iter().find(|example| &example.dir == dir) {
                        None => bad.push(format!(
                            "`{}` ({title}) cites `{dir}`, which is not an example",
                            row.name
                        )),
                        Some(example) if !uses(example, row.group, row.name) => bad.push(format!(
                            "`{}` ({title}) cites `{dir}`, which does not use it",
                            row.name
                        )),
                        Some(_) => {}
                    }
                }
                let missing: Vec<&str> = users
                    .iter()
                    .copied()
                    .filter(|user| !dirs.iter().any(|dir| dir.as_str() == *user))
                    .collect();
                if !missing.is_empty() {
                    bad.push(format!(
                        "`{}` ({title}) misses {}, which use it",
                        row.name,
                        missing.join(", ")
                    ));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "the coverage map is not true to the gallery:\n  {}",
        bad.join("\n  ")
    );
}

/// Every example README carries the one section set, in order: the
/// bold **What you should see** lead-in, the files walkthrough, the
/// surfaces list, an optional Customize, and Reading further. A section
/// of a README's own may stand between the surfaces and the reading.
/// No README carries its own install steps: the index holds the single
/// copy.
#[test]
fn examples_pin_every_readme_carries_the_section_set() {
    let mut bad: Vec<String> = Vec::new();
    for dir in example_dirs() {
        let name = dir
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .expect("example dir names are UTF-8");
        let readme = fs::read_to_string(dir.join("README.md"))
            .unwrap_or_else(|err| panic!("read {}: {err}", dir.display()));
        let headings: Vec<&str> = readme
            .lines()
            .filter(|line| line.starts_with("## "))
            .collect();
        let position = |heading: &str| headings.iter().position(|found| *found == heading);
        let (Some(files), Some(surfaces), Some(reading)) = (
            position("## The files, one by one"),
            position("## Surfaces this demonstrates"),
            position("## Reading further"),
        ) else {
            bad.push(format!(
                "{name}: the section set's headings, found {headings:?}"
            ));
            continue;
        };
        if !(files < surfaces && surfaces < reading) {
            bad.push(format!("{name}: the sections out of order: {headings:?}"));
        }
        if !readme.contains("**What you should see:**") {
            bad.push(format!("{name}: no **What you should see** lead-in"));
        }
        if headings.contains(&"## Install") {
            bad.push(format!("{name}: carries its own install steps"));
        }
    }
    assert!(
        bad.is_empty(),
        "the example READMEs do not share the section set:\n  {}",
        bad.join("\n  ")
    );
}

/// The skill ships in the kit and in the repo's pack as one body: the
/// two homes are byte-equal, so a checkout loads it in one read and
/// the kit carries it to everyone else.
#[test]
fn skill_pin_the_two_homes_are_one_body() {
    let kit = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("plugin-kit/skills/dropterm-plugin-authoring/SKILL.md"),
    )
    .expect("read the kit's copy of the skill");
    let pack = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(".agents/skills/dropterm-plugin-authoring/SKILL.md"),
    )
    .expect("read the pack's copy of the skill");
    assert_eq!(kit, pack, "the kit's skill and the pack's are one body");
}

/// Every raw URL the skill names is a file in this repository, so the
/// pointers cannot rot silently: the URL's path is the repo path.
#[test]
fn skill_pin_every_raw_url_names_a_repo_path() {
    let skill = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("plugin-kit/skills/dropterm-plugin-authoring/SKILL.md"),
    )
    .expect("read the kit's copy of the skill");
    const PREFIX: &str = "https://raw.githubusercontent.com/l1br3-io/dropterm/main/";
    let urls: Vec<&str> = skill
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with(PREFIX))
        .collect();
    assert!(
        urls.len() >= 5,
        "the skill points at the kit by raw URL: {} found",
        urls.len()
    );
    for url in urls {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(url[PREFIX.len()..].trim_end_matches('/'));
        assert!(path.exists(), "the skill's URL names no repo path: {url}");
    }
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

/// The corpus, rendered from the dirs: the whole gallery in one
/// document, the index README, then each example's README and files,
/// in dir order, files sorted. The dirs are the source; the corpus is
/// only ever regenerated, never hand-edited. After any dir change:
///
/// ```text
/// DROPTERM_REGENERATE_CORPUS=1 just test examples_corpus
/// ```
fn corpus_text() -> String {
    let root = examples_dir();
    let mut out = String::from("# The corpus: the whole gallery in one file\n\n");
    out.push_str(
        "Every example's README and files in one document, generated from\n\
         the dirs under `plugin-kit/examples/`: the dirs are the source,\n\
         and this file is never hand-edited. Read it whole for one pass\n\
         over the plugin API, one surface per example, or route through\n\
         the index first. The links inside each example's README are\n\
         rewritten to this file's own depth.\n\n",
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
            // A README's relative links are written from its own dir;
            // the corpus sits one level up.
            let text = match file_name {
                "README.md" => rewrite_links(&text, &dir, &root),
                _ => text,
            };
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

/// One markdown text with every relative link re-expressed for a
/// reader standing in `to_dir` instead of `from_dir`. Links with a
/// scheme, a bare fragment, and an absolute path stay as written.
fn rewrite_links(text: &str, from_dir: &Path, to_dir: &Path) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    for target in link_targets(text) {
        if target.contains("://") || target.starts_with("mailto:") {
            continue;
        }
        let Some(at) = rest.find(&format!("]({target}")) else {
            continue;
        };
        let before = &rest[..at + 2];
        out.push_str(before);
        out.push_str(&retarget(&target, from_dir, to_dir));
        rest = &rest[at + 2 + target.len()..];
    }
    out.push_str(rest);
    out
}

/// A relative link target re-expressed from `to_dir` instead of
/// `from_dir`: `from_dir/target` with its `.` and `..` folded, then
/// made relative to `to_dir`. The fragment rides along.
fn retarget(target: &str, from_dir: &Path, to_dir: &Path) -> String {
    let (path, fragment) = match target.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment)),
        None => (target, None),
    };
    if path.is_empty() || path.starts_with('/') {
        return target.to_owned();
    }
    let folded_path = fold(from_dir.join(path));
    let base_path = fold(to_dir.to_path_buf());
    let folded: Vec<_> = folded_path.components().collect();
    let base: Vec<_> = base_path.components().collect();
    let shared = folded.iter().zip(&base).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in shared..base.len() {
        out.push("..");
    }
    for component in &folded[shared..] {
        out.push(component.as_os_str());
    }
    let mut text = out
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    if let Some(fragment) = fragment {
        text.push('#');
        text.push_str(fragment);
    }
    text
}

/// A path with its `.` entries dropped and each `..` folding the
/// entry before it, as a filesystem would resolve it.
fn fold(path: PathBuf) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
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

/// The corpus's header speaks to its reader: what the file is and that
/// the dirs are the source. The regeneration recipe and the project's
/// build state stay with the generator, out of the file an authoring
/// agent reads whole.
#[test]
fn examples_pin_the_corpus_header_speaks_to_the_reader() {
    let corpus = fs::read_to_string(examples_dir().join("corpus.md")).expect("read the corpus");
    let header = corpus.split("\n### ").next().unwrap_or_default().to_owned();
    for process in [
        "DROPTERM_REGENERATE",
        "SPEC",
        "decision",
        "tasks/",
        "checkpoint",
        "owner",
    ] {
        assert!(
            !header.contains(process),
            "the corpus header names `{process}`: {header}"
        );
    }
    assert!(
        header.contains("never hand-edited"),
        "the header says the dirs are the source: {header}"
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
