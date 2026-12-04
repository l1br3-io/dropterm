// SPDX-License-Identifier: GPL-3.0-only

//! The plugin manager verbs' engine (plugin-verbs chunk): resolve an
//! install SOURCE to one located plugin dir, gate it, land it, and
//! remove or inventory what landed. The verbs' parse surface lives in
//! [`crate::cli`]; this module is the filesystem half — no display
//! server, no bus. The one outward act is the `git` shell-out a URL
//! source needs; every refusal is an [`InstallFault`] rendered into
//! the `dropterm: plugins:` namespace, never a panic and never a
//! partially landed plugin.

use std::path::{Path, PathBuf};

/// One refusal, already rendered into the verb's namespace: the
/// pipeline's faults all exit 1, warnings never existing at this
/// layer (`plugins_check` owns classification). Carrying the finished
/// line keeps the exit semantics in one place and the printing
/// uniform with `validate`'s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallFault(String);

impl InstallFault {
    pub(crate) fn new(message: impl std::fmt::Display) -> Self {
        Self(format!("dropterm: plugins: install: {message}"))
    }

    /// The rendered line, exactly as the verb prints it.
    pub(crate) fn line(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for InstallFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What kind of install SOURCE the verb was handed. An existing local
/// path wins over URL parsing — a plugin dir named like a URL is the
/// author's dir, not a remote — and an archive is only ever a local
/// file: a URL that happens to end in `.zip` clones, it does not
/// download (the verb is offline of everything but `git`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceKind {
    /// A plugin dir on disk, installed by copy or `--link`.
    Local(PathBuf),
    /// A git URL, cloned and stripped of its history before landing.
    Git { url: String, ref_: Option<String> },
    /// A local archive file, extracted before locating.
    Archive(PathBuf),
}

/// The archive extensions install accepts, longest first so
/// `.tar.gz` is classified before `.gz` could ever matter. A `.tar`
/// is accepted (ruling 11's "plain tar" was nearly free beside the
/// compressed ones).
const ARCHIVE_EXTENSIONS: [&str; 8] = [
    ".tar.gz", ".tar.xz", ".tar.bz2", ".tgz", ".txz", ".tbz2", ".zip", ".tar",
];

/// Classify a SOURCE argument. The rules, in order: an existing dir
/// is local; an existing file with an archive extension is an
/// archive; any other existing file is neither — the fault says so
/// rather than guessing; a missing path with a URL shape is git; a
/// missing path without one was meant as a local path, and the fault
/// names it.
pub(crate) fn classify(source: &str) -> Result<SourceKind, InstallFault> {
    let path = Path::new(source);
    if path.exists() {
        if path.is_dir() {
            return Ok(SourceKind::Local(path.to_path_buf()));
        }
        let lower = source.to_ascii_lowercase();
        if ARCHIVE_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
            return Ok(SourceKind::Archive(path.to_path_buf()));
        }
        return Err(InstallFault::new(format!(
            "{source} is a file, not a plugin dir or a recognized archive \
             (.zip, .tar, .tar.gz, .tgz, .tar.xz, .txz, .tar.bz2, .tbz2)"
        )));
    }
    let is_scp_shape = source.starts_with("git@") && source.contains(':');
    if is_scp_shape || source.contains("://") {
        return Ok(SourceKind::Git {
            url: source.to_string(),
            ref_: None,
        });
    }
    Err(InstallFault::new(format!(
        "{source} does not exist — pass a plugin dir, a git URL, or an archive"
    )))
}

/// Locate the plugin dir inside a resolved source, by the manifest:
/// `plugin.json` at the root, else exactly one subdir carrying one.
/// Zero or several candidates is a fault listing what was found —
/// one install lands one plugin, and the locator's opinion ends
/// there. The manifest anchors the rule (the layout is the format);
/// a bare-script dir without one is the nudge case the runtime
/// tolerates, not one install guesses at.
pub(crate) fn locate(dir: &Path) -> Result<PathBuf, InstallFault> {
    if dir.join("plugin.json").is_file() {
        return Ok(dir.to_path_buf());
    }
    let mut carriers: Vec<PathBuf> = Vec::new();
    let entries = std::fs::read_dir(dir)
        .map_err(|err| InstallFault::new(format!("{} is unreadable: {err}", dir.display())))?;
    for entry in entries {
        let entry = entry.map_err(|err| InstallFault::new(format!("{}: {err}", dir.display())))?;
        let sub = entry.path();
        if sub.is_dir() && sub.join("plugin.json").is_file() {
            carriers.push(sub);
        }
    }
    carriers.sort();
    match carriers.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(InstallFault::new(format!(
            "no plugin.json in {} or in any single dir under it",
            dir.display()
        ))),
        many => {
            let names: Vec<String> = many
                .iter()
                .map(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.to_string_lossy().to_string())
                })
                .collect();
            Err(InstallFault::new(format!(
                "{} carries more than one plugin ({}); install one dir at a time",
                dir.display(),
                names.join(", ")
            )))
        }
    }
}

/// One resolved, located source: the plugin dir plus whatever keeps
/// it alive and describes it. The staging tempdir (git and archive
/// sources) dies with this value, so the pipeline holds it until the
/// landing swap has finished — never a mid-install vanish. A local
/// dir stages nothing: the land step reads the source itself.
#[derive(Debug)]
pub(crate) struct Staged {
    /// The located plugin dir (inside the staging root for git and
    /// archive sources; the source itself for a local dir).
    pub dir: PathBuf,
    /// The resolved commit for a git source; none otherwise.
    pub(crate) commit: Option<String>,
    _staging: Option<tempfile::TempDir>,
}

impl Staged {
    /// The staging root the located dir sits in; a local dir has none.
    pub(crate) fn staging_root(&self) -> Option<&Path> {
        self._staging.as_ref().map(tempfile::TempDir::path)
    }
}

/// Resolve a SOURCE argument the way the verb speaks it: classify,
/// stage (clone or extract as the kind needs), locate. `ref_` applies
/// only to a git source — handing it beside a local dir or archive is
/// a fault, not an ignored flag.
pub(crate) fn resolve(source: &str, ref_: Option<&str>) -> Result<Staged, InstallFault> {
    match classify(source)? {
        SourceKind::Git { url, .. } => stage_git(&url, ref_),
        kind @ (SourceKind::Local(_) | SourceKind::Archive(_)) => {
            if ref_.is_some() {
                return Err(InstallFault::new("--ref applies only to a git URL source"));
            }
            let root = match kind {
                SourceKind::Local(dir) => dir,
                SourceKind::Archive(archive) => stage_archive(&archive)?.dir,
                SourceKind::Git { .. } => unreachable!("matched above"),
            };
            let dir = locate(&root)?;
            Ok(Staged {
                dir,
                commit: None,
                _staging: None,
            })
        }
    }
}

/// Stage an archive source: extract the archive into a fresh
/// tempdir, then locate the plugin dir inside it. Extraction is the
/// hardening gate: an entry whose path escapes the staging root
/// (absolute or a `..` component) and a symlink or hardlink entry
/// are faults — install never reproduces links it did not make, and
/// nothing lands outside the staging root even when the archive lies.
pub(crate) fn stage_archive(archive: &Path) -> Result<Staged, InstallFault> {
    let staging =
        tempfile::tempdir().map_err(|err| InstallFault::new(format!("staging dir: {err}")))?;
    let name = archive
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let open = || {
        std::fs::File::open(archive)
            .map_err(|err| InstallFault::new(format!("{} is unreadable: {err}", archive.display())))
    };
    if name.ends_with(".zip") {
        stage_zip(staging.path(), archive)?;
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        stage_tar(staging.path(), flate2::read::GzDecoder::new(open()?))?;
    } else if name.ends_with(".tar.xz") || name.ends_with(".txz") {
        stage_tar(staging.path(), xz2::read::XzDecoder::new(open()?))?;
    } else if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") {
        stage_tar(staging.path(), bzip2::read::BzDecoder::new(open()?))?;
    } else if name.ends_with(".tar") {
        stage_tar(staging.path(), open()?)?;
    } else {
        return Err(InstallFault::new(format!(
            "{} is not an archive install reads \
             (.zip, .tar, .tar.gz, .tgz, .tar.xz, .txz, .tar.bz2, .tbz2)",
            archive.display()
        )));
    }
    let dir = locate(staging.path())?;
    Ok(Staged {
        dir,
        commit: None,
        _staging: Some(staging),
    })
}

/// Refuse any entry path that would leave the staging root:
/// absolute, a `..` component (either separator — Windows-made
/// archives name entries with backslashes), or a drive-letter shape.
fn check_entry_path(name: &str) -> Result<(), InstallFault> {
    let normalized = name.replace('\\', "/");
    let absolute = normalized.starts_with('/');
    let parent = normalized.split('/').any(|component| component == "..");
    let drive = normalized
        .split('/')
        .next()
        .is_some_and(|first| first.contains(':'));
    if absolute || parent || drive {
        return Err(InstallFault::new(format!(
            "archive entry {name:?} escapes the staging root; \
             install refuses archives that leave it"
        )));
    }
    Ok(())
}

/// Stage a git URL source: clone into a fresh tempdir, resolve the
/// commit, strip the history, locate the plugin dir. Branch and tag
/// refs clone shallow; a raw SHA fetches that commit (a shallow fetch
/// by SHA is not portable across hosts, so this one fetches full and
/// the host's answer is the user's answer).
pub(crate) fn stage_git(url: &str, ref_: Option<&str>) -> Result<Staged, InstallFault> {
    stage_git_with("git", url, ref_)
}

fn stage_git_with(program: &str, url: &str, ref_: Option<&str>) -> Result<Staged, InstallFault> {
    let staging =
        tempfile::tempdir().map_err(|err| InstallFault::new(format!("staging dir: {err}")))?;
    let root = staging.path().to_path_buf();
    let root_str = root.to_string_lossy().to_string();
    if ref_.is_some_and(|name| is_commit_sha(name)) {
        // A SHA: init a working repo, fetch exactly that commit, check
        // it out. The host's fetch rules are the user's answer.
        git(program, &["init"], Some(&root))?;
        git(program, &["remote", "add", "origin", url], Some(&root))?;
        git(
            program,
            &["fetch", "origin", ref_.unwrap_or_default()],
            Some(&root),
        )?;
        git(program, &["checkout", "-q", "FETCH_HEAD"], Some(&root))?;
    } else if let Some(ref_name) = ref_ {
        git(
            program,
            &[
                "clone", "--depth", "1", "--branch", ref_name, url, &root_str,
            ],
            None,
        )?;
    } else {
        git(program, &["clone", "--depth", "1", url, &root_str], None)?;
    }
    let commit = git(program, &["rev-parse", "HEAD"], Some(&root))?;
    // The history is the clone's business, not an installed plugin's:
    // strip it so the landed dir is pure content.
    let dotgit = root.join(".git");
    if dotgit.exists() {
        std::fs::remove_dir_all(&dotgit)
            .map_err(|err| InstallFault::new(format!("stripping the clone's history: {err}")))?;
    }
    let dir = locate(&root)?;
    Ok(Staged {
        dir,
        commit: Some(commit),
        _staging: Some(staging),
    })
}

/// A 40- or 64-hex-digit name is a commit SHA, not a branch or tag —
/// the two shapes git's own transports speak.
fn is_commit_sha(name: &str) -> bool {
    (name.len() == 40 || name.len() == 64) && name.chars().all(|c| c.is_ascii_hexdigit())
}

/// One git invocation: never a terminal prompt (a private repo is a
/// fault with git's own words, never a hang), stderr carried verbatim
/// into the fault, stdout trimmed back.
fn git(program: &str, args: &[&str], cwd: Option<&Path>) -> Result<String, InstallFault> {
    let mut command = std::process::Command::new(program);
    command
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "")
        .stdin(std::process::Stdio::null());
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    let output = command.output().map_err(|err| {
        InstallFault::new(format!(
            "a git URL source needs the {program} binary \
             and it could not be run: {err}"
        ))
    })?;
    if !output.status.success() {
        return Err(InstallFault::new(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Extract a zip into the staging root, entry by entry, refusing
/// escapes and symlinks outright.
fn stage_zip(staging: &Path, archive: &Path) -> Result<(), InstallFault> {
    let file = std::fs::File::open(archive)
        .map_err(|err| InstallFault::new(format!("{} is unreadable: {err}", archive.display())))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|err| {
        InstallFault::new(format!(
            "{} is not a readable zip: {err}",
            archive.display()
        ))
    })?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|err| {
            InstallFault::new(format!(
                "{} has an unreadable entry: {err}",
                archive.display()
            ))
        })?;
        // zip 9 hands the name back as a Result<Cow>: an entry whose
        // name does not decode is the archive's lie, and the fault
        // says so.
        let name = entry
            .name()
            .map_err(|err| {
                InstallFault::new(format!(
                    "{} has an undecodable entry name: {err}",
                    archive.display()
                ))
            })?
            .to_string();
        check_entry_path(&name)?;
        // The file-type bits of the stored unix mode: 0o120000 is
        // S_IFLNK, and a zip that carries links is not install's to
        // reproduce.
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170_000 == 0o120_000)
        {
            return Err(InstallFault::new(format!(
                "archive entry {name:?} is a symlink; \
                 install refuses archives that carry links"
            )));
        }
        let target = staging.join(&name);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|err| InstallFault::new(format!("archive dir {name:?}: {err}")))?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|err| InstallFault::new(format!("archive dir {name:?}: {err}")))?;
            }
            let mut out = std::fs::File::create(&target)
                .map_err(|err| InstallFault::new(format!("archive entry {name:?}: {err}")))?;
            std::io::copy(&mut entry, &mut out)
                .map_err(|err| InstallFault::new(format!("archive entry {name:?}: {err}")))?;
        }
    }
    Ok(())
}

/// Extract a tar (over whatever decoder wraps it) into the staging
/// root, refusing escapes, links, and entry types install has no
/// business reproducing.
fn stage_tar<R: std::io::Read>(staging: &Path, reader: R) -> Result<(), InstallFault> {
    let mut archive = tar::Archive::new(reader);
    let entries = archive
        .entries()
        .map_err(|err| InstallFault::new(format!("unreadable tar: {err}")))?;
    for entry in entries {
        let mut entry =
            entry.map_err(|err| InstallFault::new(format!("unreadable tar entry: {err}")))?;
        let rel = entry
            .path()
            .map_err(|err| InstallFault::new(format!("unreadable tar entry path: {err}")))?
            .to_path_buf();
        check_entry_path(&rel.to_string_lossy())?;
        match entry.header().entry_type() {
            tar::EntryType::Symlink | tar::EntryType::Link => {
                return Err(InstallFault::new(format!(
                    "archive entry {:?} is a symlink or hardlink; \
                     install refuses archives that carry links",
                    rel.to_string_lossy()
                )));
            }
            tar::EntryType::Regular | tar::EntryType::Directory | tar::EntryType::Continuous => {
                entry.unpack(staging.join(&rel)).map_err(|err| {
                    InstallFault::new(format!("tar entry {}: {err}", rel.display()))
                })?;
            }
            other => {
                return Err(InstallFault::new(format!(
                    "unsupported tar entry type ({other:?}); \
                     install refuses archives that carry it"
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tempdir whose plugin dir is built to a fixture shape; the
    /// helper returns the dir's path and keeps the tempdir alive in
    /// the caller's binding.
    fn fixture_dir(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().to_path_buf();
        for (name, contents) in files {
            let file = root.join(name);
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).expect("fixture parent");
            }
            std::fs::write(&file, contents).expect("fixture file");
        }
        (temp, root)
    }

    const MANIFEST: &str = r#"{"name": "fixture"}"#;

    // ── classify ──

    #[test]
    fn an_existing_dir_classifies_local_even_when_named_like_a_url() {
        let (_temp, root) = fixture_dir(&[("plugin.json", MANIFEST)]);
        let weird = root.join("weird.zip");
        std::fs::create_dir(&weird).expect("dir named like an archive");
        assert_eq!(
            classify(&weird.to_string_lossy()),
            Ok(SourceKind::Local(weird))
        );
    }

    #[test]
    fn urls_classify_git_with_the_ref_left_for_the_pipeline() {
        // The parse surface carries --ref separately; classify sees
        // the bare source and answers Git for every URL shape git
        // itself accepts.
        for url in [
            "https://example.com/p.git",
            "http://example.com/p",
            "ssh://git@example.com/p",
            "git@example.com:p",
            "file:///tmp/some-repo",
        ] {
            assert_eq!(
                classify(url),
                Ok(SourceKind::Git {
                    url: url.to_string(),
                    ref_: None
                }),
                "{url} is a git source"
            );
        }
    }

    #[test]
    fn existing_archive_files_classify_archive_by_extension() {
        for name in [
            "p.zip",
            "p.tar",
            "p.tar.gz",
            "p.tgz",
            "p.tar.xz",
            "p.txz",
            "p.tar.bz2",
            "p.tbz2",
            "P.ZIP",
        ] {
            let (temp, root) = fixture_dir(&[(name, "bytes")]);
            let archive = root.join(name);
            assert_eq!(
                classify(&archive.to_string_lossy()),
                Ok(SourceKind::Archive(archive)),
                "{name} is an archive source"
            );
            drop(temp);
        }
    }

    #[test]
    fn a_missing_bare_path_faults_naming_itself() {
        let fault = classify("/nowhere/my-plugin").expect_err("missing path faults");
        assert!(fault.line().contains("/nowhere/my-plugin"));
        assert!(fault.line().starts_with("dropterm: plugins: install: "));
    }

    #[test]
    fn an_existing_non_archive_file_faults_instead_of_guessing() {
        let (temp, root) = fixture_dir(&[("notes.txt", "hello")]);
        let file = root.join("notes.txt");
        let fault = classify(&file.to_string_lossy()).expect_err("a stray file faults");
        assert!(
            fault
                .line()
                .contains("not a plugin dir or a recognized archive")
        );
        drop(temp);
    }

    // ── locate ──

    #[test]
    fn a_root_manifest_locates_the_root_itself() {
        let (_temp, root) = fixture_dir(&[("plugin.json", MANIFEST), ("plugin.lua", "return")]);
        assert_eq!(locate(&root), Ok(root.clone()));
    }

    #[test]
    fn one_subdir_layout_locates_that_subdir() {
        let (temp, root) = fixture_dir(&[]);
        let sub = root.join("repo-main");
        std::fs::create_dir_all(sub.join("deep")).expect("subdir");
        std::fs::write(sub.join("plugin.json"), MANIFEST).expect("manifest");
        std::fs::write(sub.join("deep").join("plugin.lua"), "return").expect("script");
        assert_eq!(locate(&root), Ok(sub));
        drop(temp);
    }

    #[test]
    fn zero_candidates_faults_naming_the_root() {
        let (temp, root) = fixture_dir(&[("README.md", "nothing here")]);
        let fault = locate(&root).expect_err("no manifest anywhere faults");
        assert!(fault.line().contains(&root.to_string_lossy().as_ref()));
        assert!(fault.line().contains("no plugin.json"));
        drop(temp);
    }

    #[test]
    fn several_candidates_fault_listing_them_in_dir_order() {
        let (temp, root) = fixture_dir(&[]);
        for name in ["beta", "alpha"] {
            let sub = root.join(name);
            std::fs::create_dir(&sub).expect("candidate");
            std::fs::write(sub.join("plugin.json"), MANIFEST).expect("manifest");
        }
        let fault = locate(&root).expect_err("two candidates fault");
        assert!(fault.line().contains("alpha, beta"), "{}", fault.line());
        assert!(fault.line().contains("install one dir at a time"));
        drop(temp);
    }

    #[test]
    fn a_subdir_without_a_manifest_is_not_a_candidate() {
        // The locator wants the manifest: a dir with only a script is
        // the runtime's nudge case, not an install candidate.
        let (temp, root) = fixture_dir(&[("plugin.lua", "return")]);
        assert!(locate(&root).is_err());
        drop(temp);
    }

    #[test]
    fn an_unreadable_root_faults_instead_of_panicking() {
        let fault = locate(Path::new("/nowhere/at-all")).expect_err("missing root faults");
        assert!(fault.line().contains("/nowhere/at-all"));
    }

    // ── archive staging (cycle 2) ──

    /// A zip whose plugin sits at the archive root stages and locates.
    #[test]
    fn a_zip_with_a_root_manifest_stages_and_locates() {
        let (temp, root) = fixture_dir(&[]);
        let archive = root.join("p.zip");
        write_zip(
            &archive,
            &[("plugin.json", MANIFEST), ("plugin.lua", "return")],
        );
        let staged = stage_archive(&archive).expect("zip stages");
        assert_eq!(
            Some(staged.dir.as_path()),
            staged.staging_root(),
            "the root layout locates the staging root itself"
        );
        let manifest =
            std::fs::read_to_string(staged.dir.join("plugin.json")).expect("manifest landed");
        assert_eq!(manifest, MANIFEST);
        drop(temp);
    }

    /// GitHub's Source-code zip nests the repo under one dir; the
    /// locator finds the plugin inside it.
    #[test]
    fn a_zip_with_one_prefixed_dir_stages_the_nested_layout() {
        let (temp, root) = fixture_dir(&[]);
        let archive = root.join("p.zip");
        write_zip(
            &archive,
            &[
                ("repo-main/plugin.json", MANIFEST),
                ("repo-main/plugin.lua", "return"),
                ("repo-main/README.md", "docs"),
            ],
        );
        let staged = stage_archive(&archive).expect("nested zip stages");
        assert!(staged.dir.ends_with("repo-main"));
        drop(temp);
    }

    /// An entry escaping the staging root is a fault, and the file it
    /// tried to write is nowhere on disk.
    #[test]
    fn a_zip_entry_escaping_the_staging_root_is_a_fault() {
        let (temp, root) = fixture_dir(&[]);
        let archive = root.join("slip.zip");
        let wrote = write_zip_raw(&archive, &[("../slip.txt", "owned")]);
        if !wrote {
            // The writer refuses to name an entry with `..`: build the
            // bytes by hand instead (a one-entry zip, local header +
            // data + central directory, stored method).
            write_zip_bytes_slip_fixture(&archive);
        }
        let fault = stage_archive(&archive).expect_err("the escape is a fault");
        assert!(fault.line().contains("escapes"), "{}", fault.line());
        let parent = archive.parent().unwrap();
        assert!(!parent.join("slip.txt").exists(), "nothing landed outside");
        drop(temp);
    }

    /// A symlink entry is a fault — install never reproduces links it
    /// did not make.
    #[test]
    fn a_zip_symlink_entry_is_a_fault() {
        let (temp, root) = fixture_dir(&[]);
        let archive = root.join("link.zip");
        let wrote = write_zip_with_symlink(&archive, "plugin.json", MANIFEST);
        if !wrote {
            // A writer without symlink support: a hand-built symlink
            // fixture rides the same refusal either way.
            write_zip_bytes_symlink_fixture(&archive);
        }
        let fault = stage_archive(&archive).expect_err("the symlink is a fault");
        assert!(fault.line().contains("symlink"), "{}", fault.line());
        drop(temp);
    }

    /// Truncated archive bytes fault instead of panicking.
    #[test]
    fn a_truncated_zip_faults() {
        let (temp, root) = fixture_dir(&[]);
        let archive = root.join("bad.zip");
        std::fs::write(&archive, b"PK\x03\x04truncated").expect("bytes");
        assert!(stage_archive(&archive).is_err());
        drop(temp);
    }

    /// Every tar shape stages a root-manifest plugin.
    #[test]
    fn every_tar_shape_stages_a_root_manifest() {
        for (name, kind) in [
            ("p.tar", TarKind::Plain),
            ("p.tar.gz", TarKind::Gz),
            ("p.tgz", TarKind::Gz),
            ("p.tar.xz", TarKind::Xz),
            ("p.txz", TarKind::Xz),
            ("p.tar.bz2", TarKind::Bz2),
            ("p.tbz2", TarKind::Bz2),
        ] {
            let (temp, root) = fixture_dir(&[]);
            let archive = root.join(name);
            write_tar(
                &archive,
                kind,
                &[("plugin.json", MANIFEST), ("plugin.lua", "return")],
            );
            let staged =
                stage_archive(&archive).unwrap_or_else(|fault| panic!("{name} stages: {fault}"));
            assert_eq!(
                Some(staged.dir.as_path()),
                staged.staging_root(),
                "{name} locates the root"
            );
            drop(temp);
        }
    }

    /// A tar entry escaping the staging root is a fault.
    #[test]
    fn a_tar_entry_escaping_the_staging_root_is_a_fault() {
        let (temp, root) = fixture_dir(&[]);
        let archive = root.join("slip.tar.gz");
        if !write_tar_raw(&archive, TarKind::Gz, &[("../slip.txt", "owned")]) {
            write_tar_bytes_escape_fixture(&archive);
        }
        let fault = stage_archive(&archive).expect_err("the escape is a fault");
        assert!(fault.line().contains("escapes"), "{}", fault.line());
        let parent = archive.parent().unwrap();
        assert!(!parent.join("slip.txt").exists(), "nothing landed outside");
        drop(temp);
    }

    /// A tar symlink entry is a fault, whatever it points at.
    #[test]
    fn a_tar_symlink_entry_is_a_fault() {
        let (temp, root) = fixture_dir(&[]);
        let archive = root.join("link.tar");
        write_tar_symlink(&archive, "sneaky.lua", "/etc/dropterm-pwned");
        let fault = stage_archive(&archive).expect_err("the symlink is a fault");
        assert!(fault.line().contains("symlink"), "{}", fault.line());
        drop(temp);
    }

    // ── git staging (cycle 3) ──

    /// A local repository fixture: one commit on `main` carrying a
    /// root-manifest plugin, tagged `v1`, with a second commit after
    /// the tag (so ref tests can tell HEAD from the tag), a `side`
    /// branch with its own content, and SHA fetches allowed.
    /// Returns (tempdir, repo path, HEAD sha, the tag's sha, the
    /// side branch's sha).
    #[allow(clippy::type_complexity)]
    fn fixture_repo() -> (tempfile::TempDir, PathBuf, String, String, String) {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = temp.path().join("repo");
        std::fs::create_dir(&repo).expect("repo dir");
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(&repo)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .output()
                .expect("git runs")
        };
        assert!(git(&["init", "-b", "main"]).status.success());
        assert!(
            git(&["config", "uploadpack.allowAnySHA1InWant", "true"])
                .status
                .success()
        );
        std::fs::write(repo.join("plugin.json"), MANIFEST).expect("fixture manifest");
        std::fs::write(repo.join("plugin.lua"), "return 1").expect("fixture script");
        assert!(git(&["add", "."]).status.success());
        assert!(git(&["commit", "-m", "first"]).status.success());
        assert!(git(&["tag", "v1"]).status.success());
        let tag_sha = {
            let out = git(&["rev-parse", "v1"]);
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        std::fs::write(repo.join("plugin.lua"), "return 2").expect("fixture script v2");
        assert!(git(&["add", "."]).status.success());
        assert!(git(&["commit", "-m", "second"]).status.success());
        let head_sha = {
            let out = git(&["rev-parse", "HEAD"]);
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        assert!(git(&["checkout", "-q", "-b", "side"]).status.success());
        std::fs::write(repo.join("plugin.lua"), "return side").expect("side script");
        assert!(git(&["add", "."]).status.success());
        assert!(git(&["commit", "-m", "side"]).status.success());
        let side_sha = {
            let out = git(&["rev-parse", "side"]);
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        assert!(git(&["checkout", "-q", "main"]).status.success());
        (temp, repo, head_sha, tag_sha, side_sha)
    }

    /// HEAD is what installs when no ref is given: the commit is
    /// recorded, the history is stripped, and the manifest lands.
    #[test]
    fn a_git_source_clones_head_strips_the_history_and_records_the_commit() {
        let (temp, repo, head, _tag, _side) = fixture_repo();
        let staged = stage_git(&repo.to_string_lossy(), None).expect("HEAD clone stages");
        assert_eq!(staged.commit.as_deref(), Some(head.as_str()));
        let manifest =
            std::fs::read_to_string(staged.dir.join("plugin.json")).expect("manifest landed");
        assert_eq!(manifest, MANIFEST);
        assert!(
            !staged.staging_root().unwrap().join(".git").exists(),
            "the clone's history is stripped"
        );
        let script = std::fs::read_to_string(staged.dir.join("plugin.lua")).expect("script landed");
        assert_eq!(script.trim(), "return 2", "HEAD, not the tag");
        drop(temp);
    }

    /// `--ref` with a tag installs the tag's commit.
    #[test]
    fn a_tag_ref_installs_that_tag() {
        let (temp, repo, _head, tag, _side) = fixture_repo();
        let staged = stage_git(&repo.to_string_lossy(), Some("v1")).expect("tag ref stages");
        assert_eq!(staged.commit.as_deref(), Some(tag.as_str()));
        let script = std::fs::read_to_string(staged.dir.join("plugin.lua")).expect("script landed");
        assert_eq!(script.trim(), "return 1", "the tagged content");
        drop(temp);
    }

    /// `--ref` with a branch installs that branch's content.
    #[test]
    fn a_branch_ref_installs_that_branch() {
        let (temp, repo, _head, _tag, side) = fixture_repo();
        let staged = stage_git(&repo.to_string_lossy(), Some("side")).expect("branch ref stages");
        assert_eq!(staged.commit.as_deref(), Some(side.as_str()));
        let script = std::fs::read_to_string(staged.dir.join("plugin.lua")).expect("script landed");
        assert_eq!(script.trim(), "return side", "the branch's content");
        drop(temp);
    }

    /// `--ref` with a raw SHA installs that commit — the
    /// allow-SHA-fetch the fixture sets makes the local host answer.
    #[test]
    fn a_raw_sha_ref_installs_that_commit() {
        let (temp, repo, _head, tag, _side) = fixture_repo();
        let staged = stage_git(&repo.to_string_lossy(), Some(&tag)).expect("sha fetch stages");
        assert_eq!(staged.commit.as_deref(), Some(tag.as_str()));
        drop(temp);
    }

    /// A clone that git refuses faults with git's own words — the
    /// host's reason is the user's reason.
    #[test]
    fn a_failed_clone_faults_with_gits_own_stderr() {
        let (_temp, root) = fixture_dir(&[]);
        let url = root.join("not-a-repo").to_string_lossy().to_string();
        let fault = stage_git(&url, None).expect_err("not a repo faults");
        assert!(fault.line().contains("does not exist"), "{}", fault.line());
    }

    /// A missing git binary faults naming what the verb needs.
    #[test]
    fn a_missing_git_binary_faults_naming_the_need() {
        let (_temp, root) = fixture_dir(&[]);
        let url = root.join("any-repo").to_string_lossy().to_string();
        let fault = stage_git_with("/nonexistent-dir/git", &url, None).expect_err("no git faults");
        assert!(fault.line().contains("git"), "{}", fault.line());
    }

    /// `--ref` beside a non-git source is a fault, not an ignored
    /// flag.
    #[test]
    fn a_ref_beside_a_non_git_source_is_a_fault() {
        let (_temp, root) = fixture_dir(&[("plugin.json", MANIFEST)]);
        let fault = resolve(&root.to_string_lossy(), Some("v1"))
            .expect_err("--ref with a local dir faults");
        assert!(fault.line().contains("--ref"), "{}", fault.line());
        drop(_temp);
    }

    /// The whole resolve path for a local dir: classify, locate,
    /// no staging, no commit.
    #[test]
    fn resolve_runs_a_local_dir_to_its_located_dir() {
        let (temp, root) = fixture_dir(&[("plugin.json", MANIFEST), ("plugin.lua", "return")]);
        let staged = resolve(&root.to_string_lossy(), None).expect("local resolves");
        assert_eq!(staged.dir, root);
        assert_eq!(staged.commit, None);
        assert_eq!(staged.staging_root(), None);
        drop(temp);
    }

    // ── archive fixture builders ──

    /// The tar compression shapes the tests walk, one enum so the
    /// every-shape test stays one loop.
    #[derive(Debug, Clone, Copy)]
    enum TarKind {
        Plain,
        Gz,
        Xz,
        Bz2,
    }

    /// Write a tar (in `kind`'s compression) of regular files.
    fn write_tar(path: &Path, kind: TarKind, entries: &[(&str, &str)]) {
        assert!(
            write_tar_raw(path, kind, entries),
            "the writer accepted these names"
        );
    }

    /// True when the writer accepted every entry name (it refuses
    /// `..` paths outright — then the hand-built fixture stands in).
    fn write_tar_raw(path: &Path, kind: TarKind, entries: &[(&str, &str)]) -> bool {
        let file = std::fs::File::create(path).expect("tar file");
        let sink: Box<dyn std::io::Write> = match kind {
            TarKind::Plain => Box::new(file),
            TarKind::Gz => Box::new(flate2::write::GzEncoder::new(
                file,
                flate2::Compression::fast(),
            )),
            TarKind::Xz => Box::new(xz2::write::XzEncoder::new(file, 0)),
            TarKind::Bz2 => Box::new(bzip2::write::BzEncoder::new(
                file,
                bzip2::Compression::fast(),
            )),
        };
        let mut builder = tar::Builder::new(sink);
        for (name, contents) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(contents.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            if builder
                .append_data(&mut header, name, contents.as_bytes())
                .is_err()
            {
                let _ = builder.into_inner();
                return false;
            }
        }
        builder.into_inner().is_ok()
    }

    /// Write a tar carrying one symlink entry.
    fn write_tar_symlink(path: &Path, name: &str, target: &str) {
        let file = std::fs::File::create(path).expect("tar file");
        let mut builder = tar::Builder::new(file);
        let mut header = tar::Header::new_gnu();
        header.set_size(0);
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_mode(0o777);
        header.set_cksum();
        builder
            .append_link(&mut header, name, target)
            .expect("symlink entry");
        builder.into_inner().expect("tar finish");
    }

    /// Write a zip of regular files. True when the writer accepted
    /// every name (it may refuse an entry path it considers unsafe —
    /// then the hand-built fixture below stands in).
    fn write_zip(path: &Path, entries: &[(&str, &str)]) {
        assert!(
            write_zip_raw(path, entries),
            "the writer accepted these names"
        );
    }

    fn write_zip_raw(path: &Path, entries: &[(&str, &str)]) -> bool {
        let file = std::fs::File::create(path).expect("zip file");
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, contents) in entries {
            if zip.start_file(*name, options).is_err() {
                let _ = zip.finish();
                return false;
            }
            if std::io::Write::write_all(&mut zip, contents.as_bytes()).is_err() {
                let _ = zip.finish();
                return false;
            }
        }
        zip.finish().is_ok()
    }

    /// Write a zip carrying one symlink entry; true when the writer
    /// supports symlinks.
    fn write_zip_with_symlink(path: &Path, name: &str, target: &str) -> bool {
        let file = std::fs::File::create(path).expect("zip file");
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        let linked = zip.add_symlink(name, target, options).is_ok();
        let _ = zip.finish();
        linked
    }

    /// CRC-32 (the IEEE form zip uses), bit-wise — the hand-built
    /// fixtures below need it for the stored entries' headers.
    fn fixture_crc32(bytes: &[u8]) -> u32 {
        let mut crc: u32 = 0xFFFF_FFFF;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    /// Assemble a minimal one-entry stored zip by hand: local header,
    /// data, central directory, end record. `attrs` is the external
    /// attributes field (unix mode<<16); the symlink fixture uses it
    /// to set S_IFLNK.
    fn write_zip_bytes_one_entry(path: &Path, name: &[u8], data: &[u8], attrs: u32) {
        let mut out = Vec::new();
        let crc = fixture_crc32(data);
        let mut local = Vec::new();
        local.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        local.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        local.extend_from_slice(&0_u16.to_le_bytes()); // flags
        local.extend_from_slice(&0_u16.to_le_bytes()); // stored
        local.extend_from_slice(&0_u16.to_le_bytes()); // time
        local.extend_from_slice(&0_u16.to_le_bytes()); // date
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&(data.len() as u32).to_le_bytes());
        local.extend_from_slice(&(data.len() as u32).to_le_bytes());
        local.extend_from_slice(&(name.len() as u16).to_le_bytes());
        local.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        local.extend_from_slice(name);
        out.extend_from_slice(&local);
        out.extend_from_slice(data);

        let mut central = Vec::new();
        central.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0_u16.to_le_bytes()); // flags
        central.extend_from_slice(&0_u16.to_le_bytes()); // stored
        central.extend_from_slice(&0_u16.to_le_bytes()); // time
        central.extend_from_slice(&0_u16.to_le_bytes()); // date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes()); // extra
        central.extend_from_slice(&0_u16.to_le_bytes()); // comment
        central.extend_from_slice(&0_u16.to_le_bytes()); // disk
        central.extend_from_slice(&0_u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&attrs.to_le_bytes());
        central.extend_from_slice(&0_u32.to_le_bytes()); // local header offset
        central.extend_from_slice(name);

        let central_offset = out.len() as u32;
        out.extend_from_slice(&central);
        let mut end = Vec::new();
        end.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
        end.extend_from_slice(&0_u16.to_le_bytes()); // disk
        end.extend_from_slice(&0_u16.to_le_bytes()); // dir disk
        end.extend_from_slice(&1_u16.to_le_bytes()); // entries here
        end.extend_from_slice(&1_u16.to_le_bytes()); // entries total
        end.extend_from_slice(&(central.len() as u32).to_le_bytes());
        end.extend_from_slice(&central_offset.to_le_bytes());
        end.extend_from_slice(&0_u16.to_le_bytes()); // comment len
        out.extend_from_slice(&end);
        std::fs::write(path, out).expect("fixture zip bytes");
    }

    /// The escape fixture, for when the zip writer refuses the name.
    fn write_zip_bytes_slip_fixture(path: &Path) {
        write_zip_bytes_one_entry(path, b"../slip.txt", b"owned", 0o100_644 << 16);
    }

    /// The symlink fixture, for when the writer lacks symlink support:
    /// S_IFLNK (0o120000) in the mode's high bits, the target as the
    /// entry's data.
    fn write_zip_bytes_symlink_fixture(path: &Path) {
        write_zip_bytes_one_entry(path, b"plugin.json", b"/etc/nowhere", 0o120_777 << 16);
    }

    /// A one-entry ustar by hand carrying the `..` name the writer
    /// refuses: header block, data padded to 512, the two end blocks —
    /// gzip-wrapped for the .tar.gz the test hands stage_archive.
    fn write_tar_bytes_escape_fixture(path: &Path) {
        let data = b"owned";
        let mut block = [0u8; 512];
        block[..11].copy_from_slice(b"../slip.txt");
        block[100..108].copy_from_slice(b"0000644\0"); // mode
        block[108..116].copy_from_slice(b"0000000\0"); // uid
        block[116..124].copy_from_slice(b"0000000\0"); // gid
        let size = format!("{:011o}\0", data.len());
        block[124..136].copy_from_slice(size.as_bytes()); // size
        block[136..148].copy_from_slice(b"00000000000\0"); // mtime
        block[148..156].copy_from_slice(b"        "); // chksum placeholder
        block[156] = b'0'; // typeflag: regular
        block[257..263].copy_from_slice(b"ustar\0");
        block[263..265].copy_from_slice(b"00");
        let checksum: u32 = block.iter().map(|byte| u32::from(*byte)).sum();
        let chk = format!("{:06o}\0 ", checksum);
        block[148..156].copy_from_slice(chk.as_bytes());
        let mut raw = block.to_vec();
        raw.extend_from_slice(data);
        raw.resize(raw.len() + (512 - data.len() % 512) % 512, 0);
        raw.extend_from_slice(&[0u8; 1024]); // the end
        let file = std::fs::File::create(path).expect("fixture tar file");
        let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        std::io::Write::write_all(&mut encoder, &raw).expect("fixture gzip");
        encoder.finish().expect("fixture gzip finish");
    }
}
