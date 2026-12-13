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
/// uniform with `validate`'s. `pub` because the bin's dispatch is a
/// separate crate from this lib.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallFault(String);

impl InstallFault {
    pub(crate) fn new(message: impl std::fmt::Display) -> Self {
        Self(format!("dropterm: plugins: install: {message}"))
    }

    /// The rendered line, exactly as the verb prints it.
    pub fn line(&self) -> &str {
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

/// What a Git source that speaks `scheme://` names once it is read:
/// the repo to clone, an optional subdirectory inside it, and an
/// optional ref the URL itself carried (`…/tree/<ref>/…`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GithubSource {
    /// The URL git clones — the repo, stripped of everything past it.
    pub(crate) repo_url: String,
    /// The path inside the clone the plugin sits at, `/`-separated.
    pub(crate) subdir: Option<String>,
    /// The ref a `tree/` URL named, if any.
    pub(crate) ref_: Option<String>,
}

/// Split a Git source that speaks `scheme://` into its repo, an
/// optional subdirectory, and an optional URL-carried ref. Only a
/// github.com host gets path treatment — the URL a browser hands
/// over installs as-is, query string, fragment, and trailing slash
/// stripped before the segments are read. Any other host clones
/// whole, today's behavior, unless the path past the repo is a
/// `tree` view, which faults with the github-only guidance (a
/// self-hosted repo's own longer path is a real repo URL, not a
/// pointer inside one). A scheme-less scp shape has no path
/// contract and stays a whole repo.
pub(crate) fn split_github(source: &str) -> Result<GithubSource, InstallFault> {
    let Some(scheme_end) = source.find("://") else {
        return Ok(whole_repo(source));
    };
    let after_scheme = &source[scheme_end + 3..];
    // The query and the fragment are the browser's, not the path's.
    let path = after_scheme
        .split(['?', '#'])
        .next()
        .unwrap_or(after_scheme)
        .trim_end_matches('/');
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let is_github = segments.first().is_some_and(|host| {
        host.eq_ignore_ascii_case("github.com") || host.eq_ignore_ascii_case("www.github.com")
    });
    if segments.len() < 3 || (!is_github && !segments[3..].contains(&"tree")) {
        // A whole repo, or a shape install cannot read — the string
        // passes through and git's clone error is the user's answer.
        return Ok(whole_repo(source));
    }
    if !is_github {
        return Err(InstallFault::new(format!(
            "{source} is a tree view, and only github.com URLs can point inside \
             a repository — install the repository's own URL, or clone it and \
             install the directory"
        )));
    }
    let rest = &segments[3..];
    if rest.first() == Some(&"blob") {
        return Err(InstallFault::new(format!(
            "{source} is a file view — install the folder's tree URL (…/tree/…) \
             or the repository"
        )));
    }
    let (parsed_ref, dirs) = match rest {
        ["tree", ref_name, dirs @ ..] => (Some(*ref_name), dirs),
        _ => (None, rest),
    };
    if dirs
        .iter()
        .any(|component| *component == ".." || *component == ".")
    {
        return Err(InstallFault::new(format!(
            "{source} carries a `..` or `.` path component — install refuses \
             paths that leave the repository"
        )));
    }
    Ok(GithubSource {
        repo_url: format!(
            "{}//{}/{}/{}",
            &source[..=scheme_end],
            segments[0],
            segments[1],
            segments[2]
        ),
        subdir: (!dirs.is_empty()).then(|| dirs.join("/")),
        ref_: parsed_ref.map(str::to_string),
    })
}

/// A [`GithubSource`] that clones the source verbatim: no subdir, no
/// ref, nothing read past the scheme.
fn whole_repo(source: &str) -> GithubSource {
    GithubSource {
        repo_url: source.to_string(),
        subdir: None,
        ref_: None,
    }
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
                    path.file_name().map_or_else(
                        || path.to_string_lossy().to_string(),
                        |name| name.to_string_lossy().to_string(),
                    )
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
    /// The plugin id this install will land under: the sanitized dir
    /// name, archive stem, or git repo basename (the runtime's id is
    /// the dir name; the source decides it, not the manifest).
    pub(crate) id: String,
    /// The located plugin dir (inside the staging root for git and
    /// archive sources; the source itself for a local dir).
    pub dir: PathBuf,
    /// The resolved commit for a git source; none otherwise.
    pub(crate) commit: Option<String>,
    /// Where the install came from, for the provenance file and
    /// `plugin list`'s origin column.
    pub(crate) origin: Origin,
    // Held for its Drop, never read: the staging tempdir must outlive
    // the pipeline, and vanish the moment the pipeline is done with it.
    #[allow(dead_code)]
    staging: Option<tempfile::TempDir>,
}

/// Where an install came from — the provenance file's substance and
/// `plugin list`'s origin line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    Local {
        path: PathBuf,
    },
    Git {
        url: String,
        ref_: Option<String>,
        commit: String,
    },
    Archive {
        path: PathBuf,
    },
}

/// The provenance file's name inside an installed plugin dir — a
/// separate file, never a `plugin.json` key (an unknown manifest key
/// warns on every boot), and never parsed by the runtime.
pub(crate) const PROVENANCE_FILE: &str = ".dropterm-source.json";

impl Staged {
    /// The staging root the located dir sits in; a local dir has none.
    #[cfg(test)]
    pub(crate) fn staging_root(&self) -> Option<&Path> {
        self.staging.as_ref().map(tempfile::TempDir::path)
    }
}

/// Resolve a SOURCE argument the way the verb speaks it: classify,
/// stage (clone or extract as the kind needs), locate. `ref_` applies
/// only to a git source — handing it beside a local dir or archive is
/// a fault, not an ignored flag.
pub(crate) fn resolve(source: &str, ref_: Option<&str>) -> Result<Staged, InstallFault> {
    let kind = classify(source)?;
    if ref_.is_some() && !matches!(kind, SourceKind::Git { .. }) {
        return Err(InstallFault::new("--ref applies only to a git URL source"));
    }
    match kind {
        SourceKind::Git { url, .. } => {
            let parsed = split_github(&url)?;
            if ref_.is_some() && parsed.ref_.is_some() {
                return Err(InstallFault::new(format!(
                    "{url} already names a ref (`{}`) — drop --ref or install the \
                     repository's bare URL",
                    parsed.ref_.as_deref().unwrap_or_default()
                )));
            }
            stage_git_with(
                "git",
                &parsed.repo_url,
                parsed.ref_.as_deref().or(ref_),
                parsed.subdir.as_deref(),
                &url,
            )
        }
        SourceKind::Local(source_dir) => {
            let dir = locate(&source_dir)?;
            let id = sanitize_id(
                &dir.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default(),
            );
            Ok(Staged {
                id,
                dir,
                commit: None,
                origin: Origin::Local { path: source_dir },
                staging: None,
            })
        }
        SourceKind::Archive(archive) => stage_archive(&archive),
    }
}

/// Stage an archive source: extract the archive into a fresh
/// tempdir, then locate the plugin dir inside it. Extraction is the
/// hardening gate: an entry whose path escapes the staging root
/// (absolute or a `..` component) and a symlink or hardlink entry
/// are faults — install never reproduces links it did not make, and
/// nothing lands outside the staging root even when the archive lies.
// The extension chain compares against `name`, lowercased above, so
// the case sensitivity the lint sees is already handled — the
// compound suffixes (.tar.gz and friends) are why this is not
// Path::extension.
#[allow(clippy::case_sensitive_file_extension_comparisons)]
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
    // A plugin at the archive's root would land under the staging
    // tempdir's throwaway name — the id comes from the archive stem,
    // so the content moves into a dir named for it, inside its own
    // staging root.
    let id = sanitize_id(
        &strip_archive_ext(
            &archive
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    );
    let dir = if dir == staging.path() {
        relocate_root_layout(staging.path(), &id)?
    } else {
        dir
    };
    Ok(Staged {
        id,
        dir,
        commit: None,
        origin: Origin::Archive {
            path: archive.to_path_buf(),
        },
        staging: Some(staging),
    })
}

/// The plugin id for a git URL: the repo basename, `.git` stripped —
/// `…/dropterm-git.git` installs as `dropterm-git`.
fn git_url_basename(url: &str) -> String {
    let tail = url.rsplit(['/', ':']).next().unwrap_or(url);
    let tail = tail.strip_suffix(".git").unwrap_or(tail);
    tail.to_string()
}

/// Strip one known archive suffix chain off a file name:
/// `p.tar.gz` becomes `p`, `p.zip` becomes `p`.
// Same as stage_archive: the name arrives lowercased, and compound
// suffixes rule out Path::extension.
#[allow(clippy::case_sensitive_file_extension_comparisons)]
fn strip_archive_ext(file_name: &str) -> Option<String> {
    let lower = file_name.to_ascii_lowercase();
    let suffix = ARCHIVE_EXTENSIONS
        .iter()
        .find(|ext| lower.ends_with(*ext))?;
    Some(file_name[..file_name.len() - suffix.len()].to_string())
}

/// The id's one sanitization pass, into the runtime's own slug rule:
/// the scan skips any dir that is not a lowercase slug (letters,
/// digits, hyphens, [`MAX_COMMAND_NAME_LEN`] max), so an id outside
/// that alphabet lands a plugin the runtime would never load.
/// Anything else collapses to one `-`, the edges trim, and a name
/// with nothing left is `plugin` — never an empty dir name.
fn sanitize_id(raw: &str) -> String {
    let mut out = String::new();
    let mut last_was_dash = true;
    for c in raw.to_ascii_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
            out.push(c);
            last_was_dash = false;
        } else if !last_was_dash {
            out.push('-');
            last_was_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    let capped = trimmed[..trimmed
        .len()
        .min(crate::core::keybinds::MAX_COMMAND_NAME_LEN)]
        .to_string();
    let capped = capped.trim_end_matches('-').to_string();
    if capped.is_empty() {
        "plugin".to_string()
    } else {
        capped
    }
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
/// the host's answer is the user's answer). The tests' seam — the
/// verb goes through [`resolve`], which reads the URL first and
/// threads the parsed subdir through.
#[cfg(test)]
pub(crate) fn stage_git(url: &str, ref_: Option<&str>) -> Result<Staged, InstallFault> {
    stage_git_with("git", url, ref_, None, url)
}

fn stage_git_with(
    program: &str,
    url: &str,
    ref_: Option<&str>,
    subdir: Option<&str>,
    origin_url: &str,
) -> Result<Staged, InstallFault> {
    let staging =
        tempfile::tempdir().map_err(|err| InstallFault::new(format!("staging dir: {err}")))?;
    let root = staging.path().to_path_buf();
    let root_str = root.to_string_lossy().to_string();
    if ref_.is_some_and(is_commit_sha) {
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
    // A subdir source's id is the URL's last path segment — the folder
    // the user pointed at, not the repo that carries it.
    let id = sanitize_id(&subdir.map_or_else(
        || git_url_basename(url),
        |sub| sub.rsplit('/').next().unwrap_or(sub).to_string(),
    ));
    // The history is the clone's business, not an installed plugin's:
    // strip it so the landed dir is pure content.
    let dotgit = root.join(".git");
    if dotgit.exists() {
        std::fs::remove_dir_all(&dotgit)
            .map_err(|err| InstallFault::new(format!("stripping the clone's history: {err}")))?;
    }
    let locate_root = match subdir {
        Some(sub) => {
            let dir = root.join(sub);
            if !dir.is_dir() {
                return Err(InstallFault::new(format!(
                    "the URL's path `{sub}` does not exist in the repository"
                )));
            }
            dir
        }
        None => root.clone(),
    };
    let dir = locate(&locate_root)?;
    let dir = if dir == root {
        relocate_root_layout(&root, &id)?
    } else {
        dir
    };
    Ok(Staged {
        id,
        dir,
        commit: Some(commit.clone()),
        origin: Origin::Git {
            url: origin_url.to_string(),
            ref_: ref_.map(str::to_string),
            commit,
        },
        staging: Some(staging),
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
    crate::core::suppress_console_window(&mut command);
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

impl Origin {
    /// The provenance file's exact bytes: only the fields the source
    /// kind carries, the format version first.
    pub(crate) fn provenance_json(&self) -> String {
        let mut value = serde_json::json!({
            "dropterm-provenance": 1,
            "installed-at": rfc3339(now_unix()),
            "dropterm": env!("CARGO_PKG_VERSION"),
        });
        match self {
            Origin::Local { path } => {
                value["source"] = serde_json::json!("path");
                value["path"] = serde_json::json!(path.display().to_string());
            }
            Origin::Git { url, ref_, commit } => {
                value["source"] = serde_json::json!("git");
                value["url"] = serde_json::json!(url);
                value["commit"] = serde_json::json!(commit);
                if let Some(ref_name) = ref_ {
                    value["ref"] = serde_json::json!(ref_name);
                }
            }
            Origin::Archive { path } => {
                value["source"] = serde_json::json!("archive");
                value["archive"] = serde_json::json!(path.display().to_string());
            }
        }
        value.to_string()
    }

    /// `plugin list`'s origin column: `from <path>`, `from <url>@<ref
    /// or commit>`, `from <archive>`.
    pub(crate) fn list_label(&self) -> String {
        match self {
            Origin::Local { path } | Origin::Archive { path } => {
                format!("from {}", path.display())
            }
            Origin::Git { url, ref_, commit } => {
                let at = ref_.clone().unwrap_or_else(|| commit.clone());
                format!("from {url}@{at}")
            }
        }
    }
}

/// The provenance timestamp: RFC 3339 in UTC, hand-rolled off the
/// unix clock (no time crate for one string; the civil-from-days
/// arithmetic is Hinnant's).
pub(crate) fn rfc3339(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        secs / 3_600,
        (secs % 3_600) / 60,
        secs % 60
    )
}

/// Days since 1970-01-01 to a civil (year, month, day), leap years
/// included. The arithmetic bounds every value below: `doy` < 366,
/// `day` ≤ 31, `month` ≤ 12 — the u32 casts cannot truncate.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

// Unix seconds fit i64 for another 292 centuries — the wrap the lint
// sees is not reachable for a wall clock.
#[allow(clippy::cast_possible_wrap)]
fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// Move a staged root-layout's entries into a dir named for the id —
/// the staging tempdir's own name must never become the plugin's.
fn relocate_root_layout(root: &Path, id: &str) -> Result<PathBuf, InstallFault> {
    let named = root.join(id);
    std::fs::create_dir(&named)
        .map_err(|err| InstallFault::new(format!("staging dir {id}: {err}")))?;
    let entries =
        std::fs::read_dir(root).map_err(|err| InstallFault::new(format!("staging root: {err}")))?;
    for entry in entries {
        let entry = entry.map_err(|err| InstallFault::new(format!("staging root: {err}")))?;
        let path = entry.path();
        if path == named {
            continue;
        }
        let name = entry.file_name();
        std::fs::rename(&path, named.join(&name)).map_err(|err| {
            InstallFault::new(format!("staging move {}: {err}", name.to_string_lossy()))
        })?;
    }
    Ok(named)
}

/// Land a staged plugin into the target root: copy into a hidden
/// staging dir inside the root, write the provenance file, then
/// rename into place. An installed id refuses unless `force`, whose
/// replace renames the old dir aside first and deletes it only after
/// the new one is fully in place — a failed landing never destroys
/// the old copy and never half-lands the new one.
pub(crate) fn land(
    staged: &Staged,
    target_root: &Path,
    force: bool,
) -> Result<PathBuf, InstallFault> {
    let target = target_root.join(&staged.id);
    if target.exists() && !force {
        return Err(InstallFault::new(format!(
            "{} is already installed — pass --force to replace it",
            staged.id
        )));
    }
    // The copy stages inside the target root, so every rename below
    // is a same-filesystem rename and a crash never leaves a
    // half-written plugin sitting under the id.
    let staging = unique_sibling(target_root, ".staging")?;
    let staged_copy = copy_tree(&staged.dir, &staging).and_then(|()| {
        std::fs::write(
            staging.join(PROVENANCE_FILE),
            staged.origin.provenance_json(),
        )
        .map_err(|err| InstallFault::new(format!("writing the provenance file: {err}")))
    });
    if let Err(err) = staged_copy {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(err);
    }
    let aside = if target.exists() {
        let aside = unique_sibling(target_root, ".replaced")?;
        std::fs::rename(&target, &aside).map_err(|err| {
            InstallFault::new(format!("setting the old {} aside: {err}", staged.id))
        })?;
        Some(aside)
    } else {
        None
    };
    if let Err(err) = std::fs::rename(&staging, &target) {
        if let Some(aside_path) = &aside {
            let _ = std::fs::rename(aside_path, &target);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(InstallFault::new(format!("landing {}: {err}", staged.id)));
    }
    if let Some(aside_path) = aside {
        std::fs::remove_dir_all(&aside_path)
            .map_err(|err| InstallFault::new(format!("removing the replaced dir: {err}")))?;
    }
    Ok(target)
}

/// A unique hidden sibling dir inside the root — the landing's
/// staging spot and the force-swap's aside. Hidden: a crash-debris
/// dir is not a plugin the scanner should advertise.
fn unique_sibling(root: &Path, prefix: &str) -> Result<PathBuf, InstallFault> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    for counter in 0..1_000u32 {
        let candidate = root.join(format!(
            "{prefix}-{}-{nanos:09}-{counter}",
            std::process::id()
        ));
        if !candidate.exists() {
            // The wizard tells fresh installs their plugins dir may
            // not exist yet: create it here, mkdir -p style.
            std::fs::create_dir_all(&candidate)
                .map_err(|err| InstallFault::new(format!("staging dir: {err}")))?;
            return Ok(candidate);
        }
    }
    Err(InstallFault::new(
        "no free staging name in the plugins root",
    ))
}

/// A recursive copy that follows symlinks into their content — the
/// landed plugin is a snapshot of the source's bytes.
fn copy_tree(source: &Path, into: &Path) -> Result<(), InstallFault> {
    std::fs::create_dir_all(into)
        .map_err(|err| InstallFault::new(format!("staging dir: {err}")))?;
    let entries = std::fs::read_dir(source)
        .map_err(|err| InstallFault::new(format!("{} is unreadable: {err}", source.display())))?;
    for entry in entries {
        let entry =
            entry.map_err(|err| InstallFault::new(format!("{}: {err}", source.display())))?;
        let from = entry.path();
        let to = into.join(entry.file_name());
        if from.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)
                .map_err(|err| InstallFault::new(format!("copying {}: {err}", from.display())))?;
        }
    }
    Ok(())
}

/// The install verb's flag bundle. The seam carries the CLI's own
/// flag list — four genuinely independent switches, which is why the
/// bool-count lint is answered with a structured bundle and not with
/// fewer flags.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct InstallOptions {
    /// Symlink the source instead of copying it.
    pub(crate) link: bool,
    /// Replace an installed plugin of the same id.
    pub(crate) force: bool,
    /// Skip the confirm prompt.
    pub(crate) yes: bool,
    /// Whether stdin is a terminal (the confirm can be shown at all).
    pub(crate) interactive: bool,
}

/// The install pipeline: resolve, gate, confirm, land, and the one
/// report line. `yes` skips the confirm; a non-terminal stdin
/// requires it (a script never hangs, never silently accepts). `pub`
/// because the bin's dispatch is a separate crate.
pub fn run_install(
    source: &str,
    ref_: Option<&str>,
    link: bool,
    force: bool,
    yes: bool,
    target_root: &Path,
) -> Result<String, InstallFault> {
    let opts = InstallOptions {
        link,
        force,
        yes,
        interactive: std::io::IsTerminal::is_terminal(&std::io::stdin()),
    };
    let mut input = std::io::BufReader::new(std::io::stdin());
    install_with(source, ref_, opts, target_root, &mut input)
}

/// [`run_install`] with the terminal answered by `input` — the seam
/// every pipeline test drives.
fn install_with(
    source: &str,
    ref_: Option<&str>,
    opts: InstallOptions,
    target_root: &Path,
    input: &mut dyn std::io::BufRead,
) -> Result<String, InstallFault> {
    let InstallOptions {
        link,
        force,
        yes,
        interactive,
    } = opts;
    // 1. Resolve: one located dir, whatever the source was.
    let staged = resolve(source, ref_)?;
    // 2. The gate: validate's own checks, run against the located dir
    //    before anything lands. A fault carries the verdict verbatim.
    let warnings = gate(&staged)?;
    // 3. The confirm: the wizard's full-access warning, one prompt,
    //    `--yes` or a terminal to see it at all.
    if !yes {
        if !interactive {
            return Err(InstallFault::new(
                "stdin is not a terminal — pass --yes to install without the confirm",
            ));
        }
        let mut out = std::io::stdout();
        {
            use std::io::Write as _;
            write!(out, "{}", confirm_text(&staged, target_root, link))
                .and_then(|()| out.flush())
                .map_err(|err| InstallFault::new(format!("writing the prompt: {err}")))?;
        }
        let mut answer = String::new();
        input
            .read_line(&mut answer)
            .map_err(|err| InstallFault::new(format!("reading the answer: {err}")))?;
        let answer = answer.trim().to_ascii_lowercase();
        if answer != "y" && answer != "yes" {
            return Err(InstallFault::new("not confirmed; nothing was installed"));
        }
    }
    // 4. Land: a verified copy (or the authoring loop's link).
    let landed = if link {
        land_link(&staged, target_root, force)?
    } else {
        land(&staged, target_root, force)?
    };
    // 5. The report.
    let how = if link {
        format!(
            "linked into {} (pointing at {})",
            landed.display(),
            staged.dir.display()
        )
    } else {
        format!("installed into {}", landed.display())
    };
    let commit_note = staged
        .commit
        .as_ref()
        .map(|commit| {
            let short = commit.chars().take(12).collect::<String>();
            format!(" (commit {short})")
        })
        .unwrap_or_default();
    let mut report = String::new();
    if !warnings.is_empty() {
        report.push_str(&warnings);
    }
    {
        use std::fmt::Write as _;
        let _ = write!(
            report,
            "dropterm: plugins: install: {} {how}{commit_note} — DropTerm picks it up on \
             its next plugins reload",
            staged.id
        );
    }
    Ok(report)
}

/// The gate: `plugins_check`'s own scan over the located dir's parent
/// (its single-dir rule filters everything else out). Faults carry
/// the verdict verbatim; warnings ride the report and never change
/// the exit code.
fn gate(staged: &Staged) -> Result<String, InstallFault> {
    let verdict = crate::core::plugins_check::check(&staged.dir);
    let mut block = String::new();
    {
        use std::fmt::Write as _;
        for finding in &verdict.findings {
            let _ = writeln!(
                block,
                "dropterm: plugins: [{}] {}",
                finding.class.label(),
                finding.message
            );
        }
        if verdict.fault_count() > 0 {
            let _ = writeln!(
                block,
                "dropterm: plugins: checked {} plugin(s) over {}: {} fault(s), {} warning(s), \
                 {} advisory note(s)",
                verdict.plugins,
                staged.dir.display(),
                verdict.fault_count(),
                verdict.warning_count(),
                verdict.advisory_count()
            );
            return Err(InstallFault(block));
        }
    }
    Ok(block)
}

/// The confirm's text: what is being installed, from where, where it
/// lands, and the full-access warning the wizard shows — a plugin is
/// the user's own config executing, unsandboxed.
fn confirm_text(staged: &Staged, target_root: &Path, link: bool) -> String {
    let action = if link { "link" } else { "install" };
    format!(
        "About to {action} `{}` {}\ninto {}\n\n\
         Plugins run with full user access: a plugin is your own config executing — \
         it can read and write anything you can. Read its code before you trust it.\n\n\
         Continue? [y/N] ",
        staged.id,
        staged.origin.list_label(),
        target_root.display()
    )
}

/// The authoring loop's landing: a symlink from the plugins root to
/// the source, so edits show on `DropTerm`'s next launch without a
/// reinstall. Unix only; the gate and the confirm still ran.
fn land_link(staged: &Staged, target_root: &Path, force: bool) -> Result<PathBuf, InstallFault> {
    let target = target_root.join(&staged.id);
    let existing = target.symlink_metadata().is_ok();
    if existing && !force {
        return Err(InstallFault::new(format!(
            "{} is already installed — pass --force to replace it",
            staged.id
        )));
    }
    #[cfg(unix)]
    {
        if existing {
            if target.is_symlink() {
                std::fs::remove_file(&target)
                    .map_err(|err| InstallFault::new(format!("removing the old link: {err}")))?;
            } else {
                std::fs::remove_dir_all(&target)
                    .map_err(|err| InstallFault::new(format!("removing the old dir: {err}")))?;
            }
        }
        std::os::unix::fs::symlink(&staged.dir, &target)
            .map_err(|err| InstallFault::new(format!("linking {}: {err}", staged.dir.display())))?;
        Ok(target)
    }
    #[cfg(not(unix))]
    {
        let _ = (staged, target_root, force, existing, target);
        Err(InstallFault::new(
            "--link is not supported on this platform",
        ))
    }
}

/// The uninstall pipeline: confirm, then remove the id's dir (or
/// just the link) from the root. The user's saved settings and state
/// stay — a reinstall restores them. `pub` because the bin's
/// dispatch is a separate crate.
pub fn run_uninstall(id: &str, target_root: &Path, yes: bool) -> Result<String, InstallFault> {
    let interactive = std::io::IsTerminal::is_terminal(&std::io::stdin());
    let mut input = std::io::BufReader::new(std::io::stdin());
    uninstall_with(id, target_root, yes, interactive, &mut input)
}

/// [`run_uninstall`] with the terminal answered by `input`.
fn uninstall_with(
    id: &str,
    target_root: &Path,
    yes: bool,
    interactive: bool,
    input: &mut dyn std::io::BufRead,
) -> Result<String, InstallFault> {
    let target = target_root.join(id);
    if target.symlink_metadata().is_err() {
        let scan = crate::core::plugins_manifest::scan(target_root);
        let installed: Vec<&str> = scan.plugins.iter().map(|p| p.id.as_str()).collect();
        let names = if installed.is_empty() {
            "nothing is".to_string()
        } else {
            installed.join(", ")
        };
        return Err(InstallFault::new(format!(
            "{id} is not installed — installed: {names}"
        )));
    }
    if !yes {
        if !interactive {
            return Err(InstallFault::new(
                "stdin is not a terminal — pass --yes to uninstall without the confirm",
            ));
        }
        let mut out = std::io::stdout();
        {
            use std::io::Write as _;
            write!(
                out,
                "Remove `{id}` from {}?\nIts saved settings stay, so a reinstall \
                 restores them.\n\nContinue? [y/N] ",
                target_root.display()
            )
            .and_then(|()| out.flush())
            .map_err(|err| InstallFault::new(format!("writing the prompt: {err}")))?;
        }
        let mut answer = String::new();
        input
            .read_line(&mut answer)
            .map_err(|err| InstallFault::new(format!("reading the answer: {err}")))?;
        let answer = answer.trim().to_ascii_lowercase();
        if answer != "y" && answer != "yes" {
            return Err(InstallFault::new("not confirmed; nothing was removed"));
        }
    }
    if target.is_symlink() {
        // A linked install loses only the link: the author's dir is
        // never ours to delete.
        std::fs::remove_file(&target)
            .map_err(|err| InstallFault::new(format!("removing the link: {err}")))?;
    } else {
        std::fs::remove_dir_all(&target)
            .map_err(|err| InstallFault::new(format!("removing {id}: {err}")))?;
    }
    Ok(format!(
        "dropterm: plugins: uninstall: {id} removed from {} — its saved settings stay; \
         DropTerm drops it at its next launch",
        target_root.display()
    ))
}

/// `plugin list`: one line per installed plugin — id, display name,
/// the linked marker, the origin — plus the scan's skip lines as
/// warnings. Never a fault: a broken plugin is information, not a
/// refusal.
pub fn list(target_root: &Path) -> String {
    let scan = crate::core::plugins_manifest::scan(target_root);
    let mut out = String::new();
    {
        use std::fmt::Write as _;
        for log in &scan.logs {
            let _ = writeln!(out, "dropterm: plugins: [warning] {log}");
        }
        for plugin in &scan.plugins {
            let linked = target_root
                .join(&plugin.id)
                .symlink_metadata()
                .is_ok_and(|meta| meta.file_type().is_symlink());
            let display = plugin.display_name.as_deref().unwrap_or(&plugin.id);
            let origin = origin_from_provenance(&target_root.join(&plugin.id))
                .unwrap_or_else(|| "origin unknown".to_string());
            let marker = if linked { " (linked)" } else { "" };
            let _ = writeln!(
                out,
                "dropterm: plugins: list: {}{marker} — {display} {origin}",
                plugin.id
            );
        }
        if scan.plugins.is_empty() {
            let _ = writeln!(
                out,
                "dropterm: plugins: list: no plugins in {}",
                target_root.display()
            );
        }
    }
    out
}

/// The origin line a provenance file carries, read back loosely: a
/// missing, unreadable, or foreign file is `origin unknown`, never a
/// fault.
fn origin_from_provenance(dir: &Path) -> Option<String> {
    let bytes = std::fs::read_to_string(dir.join(PROVENANCE_FILE)).ok()?;
    let value: serde_json::Value = serde_json::from_str(&bytes).ok()?;
    if value.get("dropterm-provenance")?.as_i64() != Some(1) {
        return None;
    }
    match value.get("source")?.as_str()? {
        "path" => Some(format!("from {}", value.get("path")?.as_str()?)),
        "archive" => Some(format!("from {}", value.get("archive")?.as_str()?)),
        "git" => {
            let url = value.get("url")?.as_str()?.to_string();
            let at = value
                .get("ref")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| {
                    value
                        .get("commit")
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                })?;
            Some(format!("from {url}@{at}"))
        }
        _ => None,
    }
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
        assert!(fault.line().contains(root.to_string_lossy().as_ref()));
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

    /// A root-layout zip relocates into a dir named for the id (the
    /// archive stem) — never the staging tempdir's throwaway name.
    #[test]
    fn a_root_layout_zip_relocates_under_the_archive_stem() {
        let (temp, root) = fixture_dir(&[]);
        let archive = root.join("p.zip");
        write_zip(
            &archive,
            &[("plugin.json", MANIFEST), ("plugin.lua", "return")],
        );
        let staged = stage_archive(&archive).expect("zip stages");
        assert_eq!(staged.id, "p");
        assert!(staged.dir.ends_with("p"), "{}", staged.dir.display());
        assert!(
            staged.dir.starts_with(staged.staging_root().unwrap()),
            "the relocation stays inside the staging root"
        );
        let manifest =
            std::fs::read_to_string(staged.dir.join("plugin.json")).expect("manifest landed");
        assert_eq!(manifest, MANIFEST);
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
            assert!(
                staged.dir.ends_with("p"),
                "{name} relocates under the stem: {}",
                staged.dir.display()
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
            !staged.dir.join(".git").exists(),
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
        let fault = stage_git_with("/nonexistent-dir/git", &url, None, None, &url)
            .expect_err("no git faults");
        assert!(fault.line().contains("git"), "{}", fault.line());
    }

    /// `--ref` beside a non-git source is a fault, not an ignored
    /// flag.
    #[test]
    fn a_ref_beside_a_non_git_source_is_a_fault() {
        let (temp, root) = fixture_dir(&[("plugin.json", MANIFEST)]);
        let fault = resolve(&root.to_string_lossy(), Some("v1"))
            .expect_err("--ref with a local dir faults");
        assert!(fault.line().contains("--ref"), "{}", fault.line());
        drop(temp);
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

    // ── github.com path URLs (subdir install) ──

    #[test]
    fn whole_repo_urls_split_to_themselves() {
        for url in [
            "https://github.com/o/r",
            "https://github.com/o/r.git",
            "https://www.github.com/o/r",
            "git@github.com:o/r",
        ] {
            assert_eq!(
                split_github(url),
                Ok(GithubSource {
                    repo_url: url.to_string(),
                    subdir: None,
                    ref_: None,
                }),
                "{url} is a whole-repo source"
            );
        }
    }

    #[test]
    fn trailing_slashes_queries_and_fragments_are_stripped() {
        assert_eq!(
            split_github("https://github.com/o/r/"),
            Ok(GithubSource {
                repo_url: "https://github.com/o/r".to_string(),
                subdir: None,
                ref_: None,
            })
        );
        let parsed = split_github("https://github.com/o/r?tab=readme#readme").expect("parses");
        assert_eq!(parsed.repo_url, "https://github.com/o/r");
    }

    #[test]
    fn a_bare_github_host_passes_through_for_git_to_answer() {
        // Fewer than owner and repo is not a source install can
        // locate; the string passes through and git's own clone error
        // is the user's answer.
        assert_eq!(
            split_github("https://github.com"),
            Ok(GithubSource {
                repo_url: "https://github.com".to_string(),
                subdir: None,
                ref_: None,
            })
        );
    }

    #[test]
    fn a_bare_path_subdir_names_the_dir_at_the_default_branch() {
        assert_eq!(
            split_github("https://github.com/l1br3-io/dropterm/plugin-kit/examples/paste-uptime"),
            Ok(GithubSource {
                repo_url: "https://github.com/l1br3-io/dropterm".to_string(),
                subdir: Some("plugin-kit/examples/paste-uptime".to_string()),
                ref_: None,
            })
        );
    }

    #[test]
    fn a_tree_url_with_only_a_ref_pins_the_whole_repo() {
        assert_eq!(
            split_github("https://github.com/o/r/tree/v1.2"),
            Ok(GithubSource {
                repo_url: "https://github.com/o/r".to_string(),
                subdir: None,
                ref_: Some("v1.2".to_string()),
            })
        );
    }

    #[test]
    fn a_tree_url_with_a_ref_and_a_path_carries_both() {
        assert_eq!(
            split_github(
                "https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/paste-uptime"
            ),
            Ok(GithubSource {
                repo_url: "https://github.com/l1br3-io/dropterm".to_string(),
                subdir: Some("plugin-kit/examples/paste-uptime".to_string()),
                ref_: Some("main".to_string()),
            })
        );
    }

    #[test]
    fn a_tree_url_keeps_its_scheme_and_strips_the_code_views_query() {
        let parsed =
            split_github("http://github.com/o/r/tree/main/dir?plain=1#L1").expect("parses");
        assert_eq!(parsed.repo_url, "http://github.com/o/r");
        assert_eq!(parsed.ref_.as_deref(), Some("main"));
        assert_eq!(parsed.subdir.as_deref(), Some("dir"));
    }

    #[test]
    fn a_blob_url_is_a_fault_with_guidance() {
        let fault = split_github("https://github.com/o/r/blob/main/plugin.json")
            .expect_err("a file view is not a source");
        assert!(fault.line().contains("blob"), "{}", fault.line());
        assert!(fault.line().contains("tree"), "{}", fault.line());
    }

    #[test]
    fn parent_and_self_components_in_the_path_fault() {
        for url in [
            "https://github.com/o/r/tree/main/a/../b",
            "https://github.com/o/r/../elsewhere",
        ] {
            let fault = split_github(url).expect_err("a path that leaves the repo faults");
            assert!(fault.line().contains(".."), "{}", fault.line());
        }
    }

    #[test]
    fn a_non_github_host_clones_whole_unless_the_path_is_a_tree_view() {
        // A self-hosted repo whose URL carries a path is today's
        // whole-repo clone, untouched.
        assert_eq!(
            split_github("https://git.example.com/group/project.git"),
            Ok(GithubSource {
                repo_url: "https://git.example.com/group/project.git".to_string(),
                subdir: None,
                ref_: None,
            })
        );
        // A pasted tree view from another host faults with the
        // github-only guidance.
        let fault = split_github("https://gitlab.com/o/r/-/tree/main/dir")
            .expect_err("a pasted tree view faults");
        assert!(fault.line().contains("github.com"), "{}", fault.line());
    }

    #[test]
    fn an_scp_shape_is_always_a_whole_repo() {
        let scp = "git@github.com:o/r/tree/main/dir";
        assert_eq!(
            split_github(scp),
            Ok(GithubSource {
                repo_url: scp.to_string(),
                subdir: None,
                ref_: None,
            })
        );
    }

    #[test]
    fn a_ref_flag_beside_a_url_that_names_one_faults() {
        let fault = resolve("https://github.com/o/r/tree/main/dir", Some("v9"))
            .expect_err("two refs fault");
        assert!(fault.line().contains("--ref"), "{}", fault.line());
    }

    /// A repo whose plugin sits under a multi-level subdir — the
    /// shape a github.com path URL names.
    fn fixture_repo_nested() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = temp.path().join("repo");
        let plugin = repo.join("plugin-kit/examples/paste-uptime");
        std::fs::create_dir_all(&plugin).expect("nested plugin dir");
        std::fs::write(plugin.join("plugin.json"), MANIFEST).expect("manifest");
        std::fs::write(plugin.join("plugin.lua"), "return").expect("script");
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
        assert!(git(&["add", "."]).status.success());
        assert!(git(&["commit", "-m", "first"]).status.success());
        (temp, repo)
    }

    #[test]
    fn a_subdir_source_stages_the_dir_under_its_own_name() {
        let (temp, repo) = fixture_repo_nested();
        let staged = stage_git_with(
            "git",
            &repo.to_string_lossy(),
            None,
            Some("plugin-kit/examples/paste-uptime"),
            "https://github.com/l1br3-io/dropterm/plugin-kit/examples/paste-uptime",
        )
        .expect("a subdir source stages");
        assert_eq!(staged.id, "paste-uptime");
        assert!(staged.dir.ends_with("plugin-kit/examples/paste-uptime"));
        let manifest =
            std::fs::read_to_string(staged.dir.join("plugin.json")).expect("manifest landed");
        assert_eq!(manifest, MANIFEST);
        drop(temp);
    }

    #[test]
    fn a_subdir_with_one_manifest_child_locates_that_child() {
        let (temp, repo) = fixture_repo_nested();
        // A subdir whose manifest-carrying plugin is one level deeper
        // (a release dir inside a checkout, say) locates it, and the
        // id stays the URL's last segment.
        let outer = repo.join("releases");
        std::fs::create_dir_all(outer.join("v1")).expect("release dir");
        std::fs::write(outer.join("v1/plugin.json"), MANIFEST).expect("manifest");
        std::fs::write(outer.join("v1/plugin.lua"), "return").expect("script");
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
        assert!(git(&["add", "."]).status.success());
        assert!(git(&["commit", "-m", "releases"]).status.success());
        let staged = stage_git_with(
            "git",
            &repo.to_string_lossy(),
            None,
            Some("releases"),
            "https://github.com/o/r/releases",
        )
        .expect("stages");
        assert_eq!(staged.id, "releases");
        assert!(
            staged.dir.ends_with("releases/v1"),
            "{}",
            staged.dir.display()
        );
        drop(temp);
    }

    #[test]
    fn a_missing_subdir_faults_naming_the_path() {
        let (temp, repo) = fixture_repo_nested();
        let fault = stage_git_with(
            "git",
            &repo.to_string_lossy(),
            None,
            Some("nope/deeper"),
            "https://github.com/o/r/nope/deeper",
        )
        .expect_err("a missing path faults");
        assert!(fault.line().contains("nope/deeper"), "{}", fault.line());
        drop(temp);
    }

    // ── landing + provenance (cycle 4) ──

    /// A local-dir Staged built by hand for landing tests — no
    /// staging, no commit, the origin a plain path.
    fn local_staged(dir: &Path) -> Staged {
        Staged {
            id: dir
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
            dir: dir.to_path_buf(),
            commit: None,
            origin: Origin::Local {
                path: dir.to_path_buf(),
            },
            staging: None,
        }
    }

    #[test]
    fn landing_writes_the_plugin_and_its_provenance() {
        let (temp, root) = fixture_dir(&[("plugin.json", MANIFEST), ("plugin.lua", "return")]);
        let (target_temp, target) = fixture_dir(&[]);
        let staged = local_staged(&root);
        let landed = land(&staged, &target, false).expect("lands into an empty root");
        assert_eq!(landed, target.join(&staged.id));
        let manifest =
            std::fs::read_to_string(landed.join("plugin.json")).expect("manifest landed");
        assert_eq!(manifest, MANIFEST);
        let provenance = serde_json::from_str::<serde_json::Value>(
            &std::fs::read_to_string(landed.join(PROVENANCE_FILE)).expect("provenance landed"),
        )
        .expect("provenance parses");
        assert_eq!(provenance["dropterm-provenance"], 1);
        assert_eq!(provenance["source"], "path");
        assert_eq!(provenance["path"], root.to_string_lossy().as_ref());
        assert!(
            provenance["installed-at"]
                .as_str()
                .is_some_and(|at| at.ends_with('Z') && at.len() == 20),
            "installed-at is an RFC 3339 UTC stamp: {}",
            provenance["installed-at"]
        );
        assert!(
            provenance["dropterm"]
                .as_str()
                .is_some_and(|v| !v.is_empty()),
            "the DropTerm version rides along"
        );
        drop(temp);
        drop(target_temp);
    }

    #[test]
    fn landing_refuses_an_installed_id_without_force() {
        let (temp, root) = fixture_dir(&[("plugin.json", MANIFEST)]);
        let (target_temp, target) = fixture_dir(&[]);
        let staged = local_staged(&root);
        std::fs::create_dir_all(target.join(&staged.id)).expect("already installed");
        let fault = land(&staged, &target, false).expect_err("conflict refuses");
        assert!(fault.line().contains("--force"), "{}", fault.line());
        drop(temp);
        drop(target_temp);
    }

    #[test]
    fn force_swaps_the_whole_dir_and_leaves_no_debris() {
        let (temp, root) = fixture_dir(&[("plugin.json", MANIFEST), ("extra.txt", "new")]);
        let (target_temp, target) = fixture_dir(&[]);
        let staged = local_staged(&root);
        let old = target.join(&staged.id);
        std::fs::create_dir_all(&old).expect("old install");
        std::fs::write(old.join("plugin.json"), r#"{"name": "old"}"#).expect("old manifest");
        std::fs::write(old.join("stale.txt"), "old").expect("old extra");
        land(&staged, &target, true).expect("force lands");
        let manifest =
            std::fs::read_to_string(old.join("plugin.json")).expect("new manifest landed");
        assert_eq!(manifest, MANIFEST, "the whole dir swapped");
        assert!(
            !old.join("stale.txt").exists(),
            "old contents never merge into the new dir"
        );
        let mut entries: Vec<String> = std::fs::read_dir(&target)
            .expect("root readable")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .to_string()
            })
            .collect();
        entries.sort();
        assert_eq!(entries, vec![staged.id.clone()], "no staging debris");
        drop(temp);
        drop(target_temp);
    }

    // An unreadable file is a mode bit, a Unix notion (windows-build, W8).
    #[cfg(unix)]
    #[test]
    fn a_failed_landing_leaves_the_old_dir_intact() {
        let (temp, root) = fixture_dir(&[("plugin.json", MANIFEST), ("locked.txt", "x")]);
        let (target_temp, target) = fixture_dir(&[]);
        let staged = local_staged(&root);
        let old = target.join(&staged.id);
        std::fs::create_dir_all(&old).expect("old install");
        std::fs::write(old.join("plugin.json"), r#"{"name": "old"}"#).expect("old manifest");
        let locked = root.join("locked.txt");
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&locked).expect("meta").permissions();
            perms.set_mode(0o000);
            std::fs::set_permissions(&locked, perms).expect("lock the file");
        }
        let result = land(&staged, &target, true);
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&locked).expect("meta").permissions();
            perms.set_mode(0o644);
            std::fs::set_permissions(&locked, perms).expect("restore");
        }
        assert!(result.is_err(), "the unreadable file faults the landing");
        let manifest = std::fs::read_to_string(old.join("plugin.json")).expect("old intact");
        assert_eq!(manifest, r#"{"name": "old"}"#);
        let mut entries: Vec<String> = std::fs::read_dir(&target)
            .expect("root readable")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .to_string()
            })
            .collect();
        entries.sort();
        assert_eq!(entries, vec![staged.id.clone()], "the swap never started");
        drop(temp);
        drop(target_temp);
    }

    #[test]
    fn ids_collapse_to_the_slug_alphabet() {
        // The runtime's scan skips any dir that is not a lowercase
        // slug (letters, digits, hyphens, 64 max): the id an install
        // lands must be one, or the plugin never loads.
        assert_eq!(sanitize_id("My Plugin!"), "my-plugin");
        assert_eq!(sanitize_id("p@1.2"), "p-1-2");
        assert_eq!(sanitize_id("!!"), "plugin");
        assert_eq!(sanitize_id("..hidden.."), "hidden");
        assert_eq!(sanitize_id("already-slug_2"), "already-slug-2");
        let long = format!("{}{}", "a".repeat(70), "tail");
        assert_eq!(sanitize_id(&long).len(), 64);
        assert!(sanitize_id(&long).ends_with("aaa"));
    }

    #[test]
    fn git_urls_name_the_repo_basename() {
        assert_eq!(
            git_url_basename("https://example.com/x/dropterm-git.git"),
            "dropterm-git"
        );
        assert_eq!(git_url_basename("git@example.com:p.git"), "p");
        assert_eq!(git_url_basename("https://example.com/plain"), "plain");
    }

    #[test]
    fn archive_stems_strip_the_whole_suffix_chain() {
        assert_eq!(strip_archive_ext("p.tar.gz").as_deref(), Some("p"));
        assert_eq!(strip_archive_ext("p.zip").as_deref(), Some("p"));
        assert_eq!(strip_archive_ext("P.TGZ").as_deref(), Some("P"));
        assert_eq!(strip_archive_ext("notes.txt"), None);
    }

    #[test]
    fn rfc3339_pins_known_epochs() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(86_399), "1970-01-01T23:59:59Z");
        assert_eq!(rfc3339(86_400), "1970-01-02T00:00:00Z");
        assert_eq!(rfc3339(1_000_000_000), "2001-09-09T01:46:40Z");
        assert_eq!(rfc3339(-1), "1969-12-31T23:59:59Z");
    }

    // ── the install pipeline (cycle 5) ──

    /// A plugin dir with a fixed name inside a tempdir root, so the
    /// pipeline's id is deterministic (`my-plugin`).
    fn named_plugin_dir(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
        let (temp, root) = fixture_dir(&[]);
        let dir = root.join("my-plugin");
        std::fs::create_dir(&dir).expect("plugin dir");
        for (name, contents) in files {
            std::fs::write(dir.join(name), contents).expect("fixture file");
        }
        (temp, dir)
    }

    /// The whole verb, driveable headless: resolve, gate, confirm
    /// (from `input`, which stands in for stdin), land, report.
    #[test]
    fn the_pipeline_installs_a_local_dir_end_to_end() {
        let (temp, dir) = named_plugin_dir(&[("plugin.json", MANIFEST), ("plugin.lua", "return")]);
        let (target_temp, target) = fixture_dir(&[]);
        let report = install_with(
            &dir.to_string_lossy(),
            None,
            InstallOptions {
                link: false,
                force: false,
                yes: true,
                interactive: false,
            },
            &target,
            &mut std::io::BufReader::new(std::io::empty()),
        )
        .expect("installs");
        assert!(report.contains("my-plugin"), "{}", report);
        assert!(report.contains("picks it up"), "{}", report);
        let manifest = std::fs::read_to_string(target.join("my-plugin").join("plugin.json"))
            .expect("the plugin landed");
        assert_eq!(manifest, MANIFEST);
        drop(temp);
        drop(target_temp);
    }

    /// A script that does not byte-compile is refused with validate's
    /// verdict, and the root stays empty.
    #[test]
    fn a_gate_fault_refuses_the_install_and_lands_nothing() {
        let (temp, dir) =
            named_plugin_dir(&[("plugin.json", MANIFEST), ("plugin.lua", "ret urn!!!")]);
        let (target_temp, target) = fixture_dir(&[]);
        let fault = install_with(
            &dir.to_string_lossy(),
            None,
            InstallOptions {
                link: false,
                force: false,
                yes: true,
                interactive: false,
            },
            &target,
            &mut std::io::BufReader::new(std::io::empty()),
        )
        .expect_err("the gate refuses");
        assert!(
            fault.line().contains("dropterm: plugins: [fault]"),
            "{}",
            fault.line()
        );
        assert_eq!(
            std::fs::read_dir(&target).expect("root readable").count(),
            0,
            "nothing landed"
        );
        drop(temp);
        drop(target_temp);
    }

    /// Without a terminal and without `--yes`, the install refuses
    /// before any prompt — a script never hangs and never silently
    /// accepts.
    #[test]
    fn a_non_terminal_without_yes_faults_before_prompting() {
        let (temp, dir) = named_plugin_dir(&[("plugin.json", MANIFEST), ("plugin.lua", "return")]);
        let (target_temp, target) = fixture_dir(&[]);
        let fault = install_with(
            &dir.to_string_lossy(),
            None,
            InstallOptions {
                link: false,
                force: false,
                yes: false,
                interactive: false,
            },
            &target,
            &mut std::io::BufReader::new(std::io::empty()),
        )
        .expect_err("non-interactive without --yes faults");
        assert!(fault.line().contains("--yes"), "{}", fault.line());
        assert_eq!(
            std::fs::read_dir(&target).expect("root readable").count(),
            0
        );
        drop(temp);
        drop(target_temp);
    }

    /// A declined confirm lands nothing; an accepted one lands.
    #[test]
    fn a_declined_confirm_lands_nothing_and_an_accepted_one_lands() {
        let (temp, dir) = named_plugin_dir(&[("plugin.json", MANIFEST), ("plugin.lua", "return")]);
        let (target_temp, target) = fixture_dir(&[]);
        let fault = install_with(
            &dir.to_string_lossy(),
            None,
            InstallOptions {
                link: false,
                force: false,
                yes: false,
                interactive: true,
            },
            &target,
            &mut std::io::BufReader::new(std::io::Cursor::new(b"n\n")),
        )
        .expect_err("declined");
        assert!(fault.line().contains("not confirmed"), "{}", fault.line());
        assert_eq!(
            std::fs::read_dir(&target).expect("root readable").count(),
            0
        );
        install_with(
            &dir.to_string_lossy(),
            None,
            InstallOptions {
                link: false,
                force: false,
                yes: false,
                interactive: true,
            },
            &target,
            &mut std::io::BufReader::new(std::io::Cursor::new(b"y\n")),
        )
        .expect("accepted");
        assert!(target.join("my-plugin").join("plugin.json").exists());
        drop(temp);
        drop(target_temp);
    }

    /// The wizard tells users their plugins dir may not exist yet
    /// (fresh installs create nothing): install creates it.
    #[test]
    fn an_install_into_a_missing_root_creates_it() {
        let (temp, dir) = named_plugin_dir(&[("plugin.json", MANIFEST), ("plugin.lua", "return")]);
        let (target_temp, config) = fixture_dir(&[]);
        let root = config.join("plugins");
        install_with(
            &dir.to_string_lossy(),
            None,
            InstallOptions {
                link: false,
                force: false,
                yes: true,
                interactive: false,
            },
            &root,
            &mut silent_input(),
        )
        .expect("the root is created");
        assert!(root.join("my-plugin").join("plugin.json").exists());
        drop(temp);
        drop(target_temp);
    }

    // ── uninstall + list (cycle 6, PV-4) ──

    /// A plugins root laid out like the config dir's, with the
    /// sidecar files beside it (the config dir is the root's parent).
    fn installed_root() -> (tempfile::TempDir, PathBuf) {
        let (temp, config) = fixture_dir(&[]);
        let plugins = config.join("plugins");
        std::fs::create_dir(&plugins).expect("plugins root");
        (temp, plugins)
    }

    #[test]
    fn uninstall_removes_the_dir_and_keeps_the_sidecars() {
        let (temp, root) = installed_root();
        let plugin = root.join("my-plugin");
        std::fs::create_dir(&plugin).expect("installed");
        std::fs::write(plugin.join("plugin.json"), MANIFEST).expect("manifest");
        std::fs::write(
            root.parent().unwrap().join("plugins-settings.json"),
            r#"{"my-plugin": {"theme": "dark"}}"#,
        )
        .expect("settings sidecar");
        let report =
            uninstall_with("my-plugin", &root, true, false, &mut silent_input()).expect("goes");
        assert!(report.contains("my-plugin"), "{}", report);
        assert!(!plugin.exists(), "the dir is gone");
        let settings =
            std::fs::read_to_string(root.parent().unwrap().join("plugins-settings.json"))
                .expect("settings kept");
        assert!(
            settings.contains("my-plugin"),
            "the user's settings stay for a reinstall"
        );
        drop(temp);
    }

    #[test]
    fn uninstall_of_a_linked_plugin_removes_only_the_link() {
        let (temp, root) = installed_root();
        let (source_temp, source) = fixture_dir(&[("plugin.json", MANIFEST)]);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&source, root.join("my-plugin")).expect("linked install");
        uninstall_with("my-plugin", &root, true, false, &mut silent_input()).expect("goes");
        assert!(!root.join("my-plugin").exists(), "the link is gone");
        assert!(
            source.join("plugin.json").exists(),
            "the author's dir is untouched"
        );
        drop(temp);
        drop(source_temp);
    }

    #[test]
    fn uninstall_confirms_and_a_decline_removes_nothing() {
        let (temp, root) = installed_root();
        let plugin = root.join("my-plugin");
        std::fs::create_dir(&plugin).expect("installed");
        std::fs::write(plugin.join("plugin.json"), MANIFEST).expect("manifest");
        let fault = uninstall_with(
            "my-plugin",
            &root,
            false,
            true,
            &mut std::io::BufReader::new(std::io::Cursor::new(b"n\n")),
        )
        .expect_err("declined");
        assert!(fault.line().contains("not confirmed"), "{}", fault.line());
        assert!(plugin.exists(), "nothing removed");
        uninstall_with(
            "my-plugin",
            &root,
            false,
            true,
            &mut std::io::BufReader::new(std::io::Cursor::new(b"y\n")),
        )
        .expect("accepted");
        assert!(!plugin.exists());
        drop(temp);
    }

    #[test]
    fn uninstall_of_an_unknown_id_faults_listing_what_is_installed() {
        let (temp, root) = installed_root();
        let plugin = root.join("known");
        std::fs::create_dir(&plugin).expect("installed");
        std::fs::write(plugin.join("plugin.json"), MANIFEST).expect("manifest");
        let fault =
            uninstall_with("ghost", &root, true, false, &mut silent_input()).expect_err("no id");
        assert!(fault.line().contains("ghost"), "{}", fault.line());
        assert!(fault.line().contains("known"), "{}", fault.line());
        drop(temp);
    }

    #[test]
    fn a_non_terminal_uninstall_demands_yes() {
        let (temp, root) = installed_root();
        let plugin = root.join("my-plugin");
        std::fs::create_dir(&plugin).expect("installed");
        let fault = uninstall_with(
            "my-plugin",
            &root,
            false,
            false,
            &mut std::io::BufReader::new(std::io::empty()),
        )
        .expect_err("non-interactive refuses");
        assert!(fault.line().contains("--yes"), "{}", fault.line());
        assert!(plugin.exists());
        drop(temp);
    }

    #[test]
    fn list_prints_no_plugins_over_an_empty_root() {
        let (temp, root) = installed_root();
        let report = list(&root);
        assert!(report.contains("no plugins"), "{}", report);
        drop(temp);
    }

    #[test]
    fn list_names_the_id_and_the_recorded_origin() {
        let (temp, root) = installed_root();
        let plugin = root.join("my-plugin");
        std::fs::create_dir(&plugin).expect("installed");
        std::fs::write(plugin.join("plugin.json"), MANIFEST).expect("manifest");
        std::fs::write(
            plugin.join(PROVENANCE_FILE),
            r#"{"dropterm-provenance":1,"source":"path","path":"/tmp/elsewhere/my-plugin"}"#,
        )
        .expect("provenance");
        let report = list(&root);
        assert!(report.contains("my-plugin"), "{}", report);
        assert!(
            report.contains("from /tmp/elsewhere/my-plugin"),
            "{}",
            report
        );
        drop(temp);
    }

    // A symlink is the fixture, and `land_link` is Unix-only
    // (windows-build, W8).
    #[cfg(unix)]
    #[test]
    fn list_marks_a_linked_plugin_and_names_an_unknown_origin() {
        let (temp, root) = installed_root();
        let (source_temp, source) = fixture_dir(&[("plugin.json", MANIFEST)]);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&source, root.join("linked")).expect("linked");
        let plain = root.join("plain");
        std::fs::create_dir(&plain).expect("installed");
        std::fs::write(plain.join("plugin.json"), MANIFEST).expect("manifest");
        let report = list(&root);
        assert!(report.contains("(linked)"), "{}", report);
        assert!(report.contains("origin unknown"), "{}", report);
        drop(temp);
        drop(source_temp);
    }

    #[test]
    fn list_reports_a_broken_sibling_as_a_warning_and_stays_green() {
        let (temp, root) = installed_root();
        let good = root.join("good");
        std::fs::create_dir(&good).expect("installed");
        std::fs::write(good.join("plugin.json"), MANIFEST).expect("manifest");
        let bad = root.join("bad");
        std::fs::create_dir(&bad).expect("installed");
        std::fs::write(bad.join("plugin.json"), "not json at all").expect("broken manifest");
        let report = list(&root);
        assert!(report.contains("warning"), "{}", report);
        assert!(report.contains("good"), "{}", report);
        drop(temp);
    }

    /// Silence for the prompts no test reads.
    fn silent_input() -> impl std::io::BufRead {
        std::io::BufReader::new(std::io::empty())
    }

    /// `--link` lands a symlink to the source, and the plugin's files
    /// read through it — SC-4's install half.
    #[test]
    fn a_link_install_lands_a_symlink_to_the_source() {
        let (temp, dir) = named_plugin_dir(&[("plugin.json", MANIFEST), ("plugin.lua", "return")]);
        let (target_temp, target) = fixture_dir(&[]);
        let report = install_with(
            &dir.to_string_lossy(),
            None,
            InstallOptions {
                link: true,
                force: false,
                yes: true,
                interactive: false,
            },
            &target,
            &mut silent_input(),
        )
        .expect("links");
        assert!(report.contains("linked"), "{}", report);
        let landed = target.join("my-plugin");
        assert!(landed.is_symlink(), "the landing is a symlink");
        assert!(
            !landed.join(PROVENANCE_FILE).exists(),
            "the author's dir receives no provenance file"
        );
        let manifest = std::fs::read_to_string(landed.join("plugin.json")).expect("reads through");
        assert_eq!(manifest, MANIFEST);
        drop(temp);
        drop(target_temp);
    }

    /// A git source whose plugin sits one dir down (a monorepo clone)
    /// locates that subdir.
    #[test]
    fn a_git_clone_with_a_prefixed_layout_locates_the_subdir() {
        let (temp, repo, _head, _tag, _side) = fixture_repo();
        let nested = repo.join("plugin-dir");
        std::fs::create_dir(&nested).expect("nested dir");
        std::fs::write(nested.join("plugin.json"), MANIFEST).expect("manifest");
        std::fs::write(nested.join("plugin.lua"), "return").expect("script");
        std::fs::remove_file(repo.join("plugin.json")).expect("root manifest away");
        std::fs::remove_file(repo.join("plugin.lua")).expect("root script away");
        {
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
            assert!(git(&["add", "-A"]).status.success());
            assert!(
                git(&["commit", "-q", "-m", "nest the plugin"])
                    .status
                    .success()
            );
        }
        let staged = stage_git(&repo.to_string_lossy(), None).expect("stages");
        assert!(
            staged.dir.ends_with("plugin-dir"),
            "{}",
            staged.dir.display()
        );
        assert!(staged.dir.join("plugin.json").exists());
        drop(temp);
    }

    /// An archive with no manifest anywhere is the locator's
    /// zero-candidate fault, not a silent empty landing.
    #[test]
    fn an_archive_without_a_manifest_faults() {
        let (temp, root) = fixture_dir(&[]);
        let archive = root.join("p.zip");
        write_zip(&archive, &[("README.md", "no plugin here")]);
        let fault = stage_archive(&archive).expect_err("zero candidates fault");
        assert!(fault.line().contains("no plugin.json"), "{}", fault.line());
        drop(temp);
    }

    /// A git source whose clone carries no manifest faults the same
    /// way.
    #[test]
    fn a_git_clone_without_a_manifest_faults() {
        let (temp, repo, _head, _tag, _side) = fixture_repo();
        std::fs::remove_file(repo.join("plugin.json")).expect("manifest away");
        std::fs::remove_file(repo.join("plugin.lua")).expect("script away");
        {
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
            assert!(git(&["add", "-A"]).status.success());
            assert!(
                git(&["commit", "-q", "-m", "empty the plugin"])
                    .status
                    .success()
            );
        }
        let fault = stage_git(&repo.to_string_lossy(), None).expect_err("no manifest faults");
        assert!(fault.line().contains("no plugin.json"), "{}", fault.line());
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
    /// to set `S_IFLNK`.
    // The lengths are fixture constants — the truncation the lint
    // sees cannot happen at these sizes, and the format wants the
    // widths.
    #[allow(clippy::cast_possible_truncation)]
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
    /// `S_IFLNK` (0o120000) in the mode's high bits, the target as the
    /// entry's data.
    fn write_zip_bytes_symlink_fixture(path: &Path) {
        write_zip_bytes_one_entry(path, b"plugin.json", b"/etc/nowhere", 0o120_777 << 16);
    }

    /// A one-entry ustar by hand carrying the `..` name the writer
    /// refuses: header block, data padded to 512, the two end blocks —
    /// gzip-wrapped for the .tar.gz the test hands `stage_archive`.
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
        let chk = format!("{checksum:06o}\0 ");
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
