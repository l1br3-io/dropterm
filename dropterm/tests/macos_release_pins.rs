// SPDX-License-Identifier: GPL-3.0-only

//! The macOS release pins (the `macos-release` chunk): what the lane
//! claims about the repo's files, held to their text. `just install`'s
//! Darwin arm and `scripts/install.sh`'s are pinned here, the release
//! workflow's `build-macos` job and its `MACOS_RELEASE` publish flag
//! with them, and the docs that carry the lane's truth after those.
//! Paths from `CARGO_MANIFEST_DIR`, the shape of the sibling plugin
//! pins. Every test name begins `macos_release_`, so
//! `V=1 just test macos_release -- --nocapture` runs the file alone.

use std::fs;
use std::iter::once;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use sha2::{Digest, Sha256};

/// A path at the workspace root (`dropterm/..`).
fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(relative)
}

/// A file at the workspace root, read whole.
fn repo_file(relative: &str) -> String {
    let path = repo_path(relative);
    fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()))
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

// --- The installer script ---------------------------------------------------

/// A per-test scratch directory under the system temp dir with a
/// process- and test-unique name, removed (best-effort) on drop even
/// when an assertion fails. Std only, no dev-dependency.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = format!(
            "dropterm-macos-release-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        fs::create_dir_all(&path).expect("create the scratch dir");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// How one run of the installer ended.
struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// A `#!/bin/sh` stub, executable where anything executes it.
fn write_stub(path: &Path, body: &str) {
    fs::write(path, body).unwrap_or_else(|err| panic!("write {}: {err}", path.display()));
    // The exec bit is a Unix mode; every caller is Windows-skipped.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(path, mode)
            .unwrap_or_else(|err| panic!("chmod {}: {err}", path.display()));
    }
}

/// The `sh scripts/install.sh` command under a private `PATH`, set up
/// on the given platform: `uname` answers the baked-in OS and machine,
/// `ldd` lists no library, and `curl` is whatever `curl` says. The
/// version is pinned, so no latest-release query is made; the prefix,
/// the home, and the temp dir sit under the scratch directory, which
/// comes back with the command and must outlive the run.
fn installer(os: &str, machine: &str, curl: &str) -> (Command, Scratch) {
    let scratch = Scratch::new("install-sh");
    let stubs = scratch.join("bin");
    fs::create_dir_all(&stubs).expect("create the stub dir");
    write_stub(
        &stubs.join("uname"),
        &format!(
            "#!/bin/sh\nos={os}\nmachine={machine}\n\
             case \"${{1:-}}\" in\n-s) printf '%s\\n' \"$os\" ;;\n\
             -m) printf '%s\\n' \"$machine\" ;;\nesac\n"
        ),
    );
    write_stub(&stubs.join("curl"), curl);
    write_stub(&stubs.join("ldd"), "#!/bin/sh\n");
    fs::create_dir_all(scratch.join("tmp")).expect("create the scratch tmp dir");

    let host_path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        once(stubs.into_os_string())
            .chain(std::env::split_paths(&host_path).map(PathBuf::into_os_string)),
    )
    .expect("the stubbed PATH joins");
    let mut command = Command::new("sh");
    command
        .arg(repo_path("scripts/install.sh"))
        .env("PATH", path)
        .env("DROPTERM_VERSION", "9.9.9")
        .env("DROPTERM_PREFIX", scratch.join("prefix"))
        .env("HOME", scratch.join("home"))
        .env("TMPDIR", scratch.join("tmp"));
    (command, scratch)
}

/// How a finished installer run reads: its exit code and both streams.
fn finished(output: Output) -> Run {
    Run {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// `curl` failing every download with 22, its HTTP-error exit: an
/// asset that is not in the release.
const FAILING_CURL: &str = "#!/bin/sh\nexit 22\n";

/// Runs the installer on the given platform against a release that
/// carries no asset for it, so it stops at its download.
fn run_installer(os: &str, machine: &str) -> Run {
    let (mut command, _scratch) = installer(os, machine, FAILING_CURL);
    finished(command.output().expect("run the installer"))
}

/// `curl` serving a release's files instead of the network: they sit
/// in `release/` beside the stub's own directory, and a download's
/// URL names one by its last path segment.
const SERVING_CURL: &str = r#"#!/bin/sh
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
"#;

/// The `XDG_DATA_HOME` an installer run sees.
#[derive(Clone, Copy, Debug)]
enum XdgDataHome {
    /// Absent.
    Unset,
    /// Set to the empty string.
    Empty,
    /// Set to a relative path.
    Relative,
    /// Set to an absolute directory under the run's scratch directory.
    Absolute,
}

/// The lowercase hex of a digest, the form `sha256sums` carries.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Every regular file under `dir`, at any depth and sorted; none when
/// `dir` is absent.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.is_file() {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}

/// A release the installer can install, laid out under `release/` in
/// the scratch directory: a tarball whose `usr/` carries the binary,
/// the completions file, and a desktop file a Darwin install must
/// leave out; the checksums matching it; and the two signature files
/// the `ssh-keygen` stub lets by. The archive is packed with the host
/// `tar`, the tool the installer itself extracts with.
fn fake_release(scratch: &Scratch) {
    let tree = scratch.join("release-tree");
    for dir in [
        "usr/bin",
        "usr/share/applications",
        "usr/share/io.github.l1br3_io.dropterm",
    ] {
        fs::create_dir_all(tree.join(dir)).expect("create a fixture directory");
    }
    fs::write(
        tree.join("usr/bin/dropterm"),
        "#!/bin/sh\necho fake dropterm\n",
    )
    .expect("write the fixture's binary");
    fs::write(
        tree.join("usr/share/io.github.l1br3_io.dropterm/completions-extended.toml"),
        "# the extended tier\n",
    )
    .expect("write the fixture's completions file");
    fs::write(
        tree.join("usr/share/applications/dropterm.desktop"),
        "desktop\n",
    )
    .expect("write the fixture's desktop file");

    let release = scratch.join("release");
    fs::create_dir_all(&release).expect("create the fixture's release directory");
    let archive = release.join("dropterm-9.9.9-aarch64-macos.tar.gz");
    let status = Command::new("tar")
        .arg("-C")
        .arg(&tree)
        .args(["-czf"])
        .arg(&archive)
        .args(["usr"])
        .status()
        .expect("run tar over the fixture");
    assert!(status.success(), "tar could not pack the fixture");
    let bytes = fs::read(&archive).expect("read the fixture's archive");
    fs::write(
        release.join("sha256sums"),
        format!(
            "{}  dropterm-9.9.9-aarch64-macos.tar.gz\n",
            hex(&Sha256::digest(&bytes))
        ),
    )
    .expect("write the fixture's checksums");
    for name in ["sha256sums.sig", "allowed_signers"] {
        fs::write(release.join(name), "stubbed\n").expect("write a fixture's signature file");
    }
}

/// Runs the installer against `fake_release`'s release, so it gets
/// past its download and installs: `curl` serves the release's files
/// and `ssh-keygen` accepts the checksums' signature. The scratch
/// directory comes back with the run, still standing, so a test reads
/// what was installed before it goes away.
fn install_release(os: &str, machine: &str, xdg: XdgDataHome) -> (Run, Scratch) {
    let (mut command, scratch) = installer(os, machine, SERVING_CURL);
    write_stub(&scratch.join("bin/ssh-keygen"), "#!/bin/sh\nexit 0\n");
    fake_release(&scratch);
    let command = &mut command;
    let command = command.env("DROPTERM_NO_MODIFY_PATH", "1");
    let command = match xdg {
        XdgDataHome::Unset => command.env_remove("XDG_DATA_HOME"),
        XdgDataHome::Empty => command.env("XDG_DATA_HOME", ""),
        XdgDataHome::Relative => command.env("XDG_DATA_HOME", "relative-xdg"),
        XdgDataHome::Absolute => command.env("XDG_DATA_HOME", scratch.join("xdg-data")),
    };
    let output = command.output().expect("run the installer");
    (finished(output), scratch)
}

#[cfg_attr(
    target_os = "windows",
    ignore = "windows-tests: the installer is a POSIX sh script run under Unix stubs"
)]
#[test]
fn macos_release_script_reaches_for_the_macos_asset() {
    let run = run_installer("Darwin", "arm64");
    assert_eq!(
        run.code,
        Some(1),
        "the installer did not stop at its download:\n{}{}",
        run.stdout,
        run.stderr
    );
    assert!(
        run.stderr.contains("dropterm-9.9.9-aarch64-macos.tar.gz"),
        "stderr:\n{}",
        run.stderr
    );
}

#[cfg_attr(
    target_os = "windows",
    ignore = "windows-tests: the installer is a POSIX sh script run under Unix stubs"
)]
#[test]
fn macos_release_script_refuses_an_intel_mac_by_name() {
    let run = run_installer("Darwin", "x86_64");
    assert_eq!(run.code, Some(1), "stderr:\n{}", run.stderr);
    assert!(
        run.stderr.contains("Apple-Silicon only"),
        "stderr:\n{}",
        run.stderr
    );
}

#[cfg_attr(
    target_os = "windows",
    ignore = "windows-tests: the installer is a POSIX sh script run under Unix stubs"
)]
#[test]
fn macos_release_script_names_the_systems_it_ships_for() {
    let run = run_installer("FreeBSD", "x86_64");
    assert_eq!(run.code, Some(1), "stderr:\n{}", run.stderr);
    assert!(
        run.stderr.contains("Linux and macOS"),
        "stderr:\n{}",
        run.stderr
    );
}

/// A guard, green before the Darwin arm and after it: the Linux path
/// still reaches for the archive whose name carries no suffix.
#[cfg_attr(
    target_os = "windows",
    ignore = "windows-tests: the installer is a POSIX sh script run under Unix stubs"
)]
#[test]
fn macos_release_linux_path_is_unchanged() {
    let run = run_installer("Linux", "x86_64");
    assert_eq!(run.code, Some(1), "stderr:\n{}", run.stderr);
    assert!(
        run.stderr.contains("dropterm-9.9.9-x86_64.tar.gz"),
        "stderr:\n{}",
        run.stderr
    );
    assert!(
        !run.stderr.contains("-macos"),
        "the Linux archive name gained a suffix:\n{}",
        run.stderr
    );
}

/// A guard, green before the Darwin arm and after it: the script
/// parses.
#[cfg_attr(
    target_os = "windows",
    ignore = "windows-tests: the installer is a POSIX sh script"
)]
#[test]
fn macos_release_script_parses() {
    let status = Command::new("sh")
        .arg("-n")
        .arg(repo_path("scripts/install.sh"))
        .status()
        .expect("run sh -n over the installer");
    assert!(status.success(), "sh -n rejected the installer");
}

/// Green the day it was written: the Darwin arm installed the binary
/// alone from its first commit. Its red proof ran against a Darwin arm
/// that copied the whole `usr/` tree, a state that never reached a
/// commit.
#[cfg_attr(
    target_os = "windows",
    ignore = "windows-tests: the installer is a POSIX sh script run under Unix stubs"
)]
#[test]
fn macos_release_script_installs_only_the_binary_on_darwin() {
    let (run, scratch) = install_release("Darwin", "arm64", XdgDataHome::Unset);
    assert_eq!(
        run.code,
        Some(0),
        "the install failed:\n{}{}",
        run.stdout,
        run.stderr
    );
    assert_eq!(
        files_under(&scratch.join("prefix")),
        vec![scratch.join("prefix/bin/dropterm")],
        "the Darwin install put more than the binary under the prefix:\n{}",
        run.stdout
    );
}

/// Green the day it was written: the Darwin arm seated the file
/// correctly from its first commit. Its red proof ran against the seat
/// moved back under the prefix, a state that never reached a commit.
#[cfg_attr(
    target_os = "windows",
    ignore = "windows-tests: the installer is a POSIX sh script run under Unix stubs"
)]
#[test]
fn macos_release_script_seats_completions_where_the_binary_reads() {
    // The binary's lookup (core/terminal/suggest.rs, the mac
    // data-local root): an absolute XDG_DATA_HOME wins, and anything
    // else falls back to Application Support.
    let support = PathBuf::from("home/Library/Application Support");
    for (xdg, data_dir) in [
        (XdgDataHome::Absolute, PathBuf::from("xdg-data")),
        (XdgDataHome::Unset, support.clone()),
        (XdgDataHome::Empty, support.clone()),
        (XdgDataHome::Relative, support),
    ] {
        let (run, scratch) = install_release("Darwin", "arm64", xdg);
        assert_eq!(
            run.code,
            Some(0),
            "{xdg:?}: the install failed:\n{}{}",
            run.stdout,
            run.stderr
        );
        let seat = scratch
            .0
            .join(data_dir)
            .join("io.github.l1br3_io.dropterm/completions-extended.toml");
        assert!(
            seat.is_file(),
            "{xdg:?}: the completions file is not seated at {}:\n{}",
            seat.display(),
            run.stdout
        );
    }
}

// --- The release workflow ---------------------------------------------------

#[test]
fn macos_release_workflow_builds_and_gates_the_tarball() {
    let workflow = repo_file(".github/workflows/release.yml");
    let build_at = workflow
        .find("\n  build-macos:\n")
        .unwrap_or_else(|| panic!("release.yml has no build-macos job"));
    let release_at = workflow
        .find("\n  release:\n")
        .expect("release.yml has a release job");
    assert!(
        build_at < release_at,
        "build-macos must stand before the release job"
    );
    let job = &workflow[build_at..release_at];
    for step in [
        "macos-latest",
        "xcodebuild -downloadComponent MetalToolchain",
        "aarch64-apple-darwin.tar.gz",
        "just build-release --locked",
        "just stage-macos-bundle stage",
        "DropTerm.app",
        "-aarch64-macos.tar.gz",
        "name: macos",
    ] {
        assert!(
            job.contains(step),
            "the build-macos job lacks `{step}`:\n{job}"
        );
    }

    let release_job = &workflow[release_at..];
    let needs = release_job
        .lines()
        .find(|line| line.trim_start().starts_with("needs:"))
        .expect("the release job has a needs line");
    assert!(
        needs.contains("build-macos"),
        "the release job does not need build-macos:\n{needs}"
    );

    let assemble_at = release_job
        .find("- name: Assemble artifact set")
        .unwrap_or_else(|| panic!("the release job has no assemble step"));
    let assemble_end = release_job[assemble_at..]
        .find("\n      - name:")
        .map_or(release_job.len(), |at| assemble_at + at);
    let assemble = &release_job[assemble_at..assemble_end];
    assert!(
        assemble.contains("vars.MACOS_RELEASE") && assemble.contains("dist/macos"),
        "the assemble step does not gate the macOS tarball:\n{assemble}"
    );
}

// --- The docs ---------------------------------------------------------------

/// The text with every run of whitespace folded to one space, so a
/// phrase a page hard-wraps mid-sentence still matches.
fn folded(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The part of a page from the line that begins with `from` to the
/// next line that begins with `until`, where the following section
/// opens. The search for `until` starts past the opening line, since
/// that line can begin with the same prefix.
fn section<'a>(page: &'a str, from: &str, until: &str) -> &'a str {
    let start = page
        .find(from)
        .unwrap_or_else(|| panic!("no line beginning `{from}`"));
    let end = page[start + from.len()..]
        .find(until)
        .map_or(page.len(), |at| start + from.len() + at);
    &page[start..end]
}

#[test]
fn macos_release_readme_leads_with_the_one_command() {
    let readme = repo_file("README.md");
    // macOS installs with the same one command, inline in Installing
    // (the On macOS subsection folded into it), and the
    // build-from-source block comes later, not instead.
    let installing = folded(section(&readme, "\n## Installing", "\n## "));
    assert!(
        installing.contains("install.sh | sh"),
        "README's Installing section lacks the one command:\n{installing}"
    );
    let source_build = readme
        .find("cargo build --locked")
        .expect("the build-from-source block stays");
    assert!(
        readme.find("install.sh | sh").unwrap() < source_build,
        "the one command must come before the build-from-source block:\n{installing}"
    );
    assert!(
        installing.contains("-aarch64-macos.tar.gz"),
        "README's Installing section does not name the macOS tarball:\n{installing}"
    );
    assert!(
        !installing.contains("that is the supported distribution shape there"),
        "README still calls build-from-source the distribution shape:\n{installing}"
    );
    assert!(
        !readme.contains("The one command is Linux's;"),
        "README still calls the one command Linux's, which contradicts \
         the one command that leads it"
    );
}

#[test]
fn macos_release_build_page_no_longer_says_not_usable() {
    let page = repo_file("docs/docs/development.md");
    assert!(
        !folded(&page).contains("not a usable app"),
        "the build page still says the macOS build is not a usable app"
    );
    let macos = folded(section(&page, "\n## Building on macOS", "\n## "));
    assert!(
        macos.contains("-aarch64-macos.tar.gz"),
        "the build page's macOS section does not name the tarball:\n{macos}"
    );
}

#[test]
fn macos_release_walk_header_names_the_distribution_shape() {
    let page = repo_file("docs/docs/testing.md");
    let header = folded(section(&page, "\n### macOS surface", "\n- [ ]"));
    assert!(
        !header.contains("distribution ruling is build-from-source"),
        "the macOS walk header still calls build-from-source the distribution ruling:\n{header}"
    );
}

#[test]
fn macos_release_faq_and_index_no_longer_say_planned() {
    for page in ["docs/docs/faq.md", "docs/docs/index.mdx"] {
        let text = repo_file(page);
        assert!(
            !text.contains("macOS is planned") && !text.contains("macOS and Windows are planned"),
            "{page} still calls macOS planned"
        );
        assert!(
            text.contains("#on-macos"),
            "{page} does not link README's On macOS section"
        );
    }
    assert!(
        repo_file("docs/docs/releases.md").contains("-aarch64-macos.tar.gz"),
        "the Next note does not name the macOS tarball"
    );
    // A guard clause, green before this lane and after it: the site
    // description never called macOS planned, and it stays that way.
    assert!(
        !repo_file("docs/docusaurus.config.js").contains("planned"),
        "the site description calls a platform planned"
    );
}

#[test]
fn macos_release_plan_row_left_phase_five() {
    let plan = repo_file("docs/docs/research/portability-plan.md");
    let row = plan
        .lines()
        .find(|line| line.starts_with("| macOS |"))
        .expect("the plan's status table has a macOS row");
    assert!(
        !row.contains("Phase 5 (maybe)") && row.contains("macos-release"),
        "the plan's macOS row still reads:\n{row}"
    );
}

#[test]
fn macos_release_skill_names_the_tarball_as_flag_conditional() {
    let skill = repo_file(".agents/skills/dropterm-release/SKILL.md");
    assert!(
        skill.contains("-aarch64-macos.tar.gz") && skill.contains("MACOS_RELEASE"),
        "the release skill does not name the macOS tarball and its flag"
    );
}
