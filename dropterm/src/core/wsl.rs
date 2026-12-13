//! WSL distributions as shells (windows-wsl spec, P61-P64): the pure
//! half. The list `wsl.exe --list --quiet` prints decodes here (UTF-16
//! behind its byte-order mark); the launch line per inner shell, the
//! per-distribution reads, and the `\\wsl$` history path build here.
//! The runner (the `wsl.exe` calls, the deadline, the session caches)
//! lives in this module's spawn half, behind these functions.
//!
//! Every word built here stands raw: the carried Windows PTY's escaper
//! quotes the arguments at join time (`escape_args: true`, P77) and
//! the quoting is its job alone (windows-powershell task 3's ruling).

use crate::core::shell_integration::integration_cache_dir;
use crate::core::terminal::suggest::shell_history_file;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The distributions `wsl.exe --list --quiet` names: UTF-16LE text
/// behind the byte-order mark `FF FE`, one name per line, CRLF or LF,
/// blank lines dropped. No mark, an odd byte length, empty bytes, or
/// an undecodable answer the empty list — absent WSL is silence
/// (P64), never a message.
pub(crate) fn parse_list(bytes: &[u8]) -> Vec<String> {
    let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) else {
        return Vec::new();
    };
    let (pairs, tail) = rest.as_chunks::<2>();
    if !tail.is_empty() {
        return Vec::new();
    }
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let Ok(text) = String::from_utf16(&units) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The inner shells the add-on integrates inside a distribution — the
/// Linux three, `Other` for everything else (the bare line, as on
/// Linux).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InnerShell {
    Bash,
    Zsh,
    Fish,
    Other,
}

impl InnerShell {
    /// The basename discrimination — spawn truth, the path's own file
    /// name, never a running-process guess (`Shell::of`'s mechanism).
    pub(crate) fn of(path: &str) -> Self {
        match Path::new(path).file_name().and_then(|name| name.to_str()) {
            Some("bash") => Self::Bash,
            Some("zsh") => Self::Zsh,
            Some("fish") => Self::Fish,
            _ => Self::Other,
        }
    }
}

/// The launch line per inner shell (P61): `wsl.exe` head, the `-d`
/// pair for a named distribution (an empty `distro` is the default and
/// leaves the pair out), the tab's Linux folder on `--cd`, and the
/// add-on on the `--exec` line — bash's `--rcfile`, zsh's `env`
/// wrapper carrying `ZDOTDIR` and the distribution's own `ZDOTDIR` or
/// home as `DROPTERM_ZDOTDIR`, fish's `-C` source. `Other` launches
/// bare: no `--exec`, no add-on words. Linux paths join as text with
/// `/`, never `Path::join` — the words cross into the distribution.
/// The user's own args ride behind, appended by the caller.
pub(crate) fn wsl_launch(
    shell: InnerShell,
    distro: &str,
    seat_in_distro: &str,
    zdotdir: &str,
    cwd: Option<&str>,
) -> Vec<String> {
    let mut line = vec!["wsl.exe".to_owned()];
    if !distro.is_empty() {
        line.push("-d".to_owned());
        line.push(distro.to_owned());
    }
    if let Some(cwd) = cwd {
        line.push("--cd".to_owned());
        line.push(cwd.to_owned());
    }
    match shell {
        InnerShell::Bash => {
            line.extend([
                "--exec".to_owned(),
                "bash".to_owned(),
                "--rcfile".to_owned(),
                format!("{seat_in_distro}/dropterm.bash"),
            ]);
        }
        InnerShell::Zsh => {
            line.extend([
                "--exec".to_owned(),
                "env".to_owned(),
                format!("ZDOTDIR={seat_in_distro}/zsh"),
                format!("DROPTERM_ZDOTDIR={zdotdir}"),
                "zsh".to_owned(),
            ]);
        }
        InnerShell::Fish => {
            line.extend([
                "--exec".to_owned(),
                "fish".to_owned(),
                "-C".to_owned(),
                format!("source {seat_in_distro}/dropterm.fish"),
            ]);
        }
        InnerShell::Other => {}
    }
    line
}

/// The `-d` pair's head for a named distribution; an empty `distro`
/// names the default and takes no pair.
fn distribution_head(distro: &str) -> Vec<String> {
    if distro.is_empty() {
        Vec::new()
    } else {
        vec!["-d".to_owned(), distro.to_owned()]
    }
}

/// A read's argv: the distribution head, `--exec`, then the words —
/// the shape every request shares.
fn exec_read(distro: &str, words: &[&str]) -> Vec<String> {
    let mut argv = distribution_head(distro);
    argv.push("--exec".to_owned());
    argv.extend(words.iter().map(|word| (*word).to_owned()));
    argv
}

/// The inner-shell read, as argv for `Command::args` (the `wsl.exe`
/// program word excluded): the distribution's default shell from its
/// own `$SHELL`. The spec's single quotes are notation — std quotes
/// each argv word.
pub(crate) fn inner_shell_request(distro: &str) -> Vec<String> {
    exec_read(distro, &["sh", "-c", r#"printf %s "${SHELL:-/bin/bash}""#])
}

/// The seat translation, as argv for `Command::args`: `wslpath -a`
/// turns the Windows seat into its `/mnt` form.
pub(crate) fn seat_request(distro: &str, seat: &str) -> Vec<String> {
    let mut argv = exec_read(distro, &["wslpath", "-a"]);
    argv.push(seat.to_owned());
    argv
}

/// The distribution user's home, as argv for `Command::args`: the
/// history base and zsh's `DROPTERM_ZDOTDIR` fallback.
pub(crate) fn home_request(distro: &str) -> Vec<String> {
    exec_read(distro, &["sh", "-c", r#"printf %s "$HOME""#])
}

/// The distribution's own `ZDOTDIR` (else its home), as argv for
/// `Command::args` — the zsh launch's `DROPTERM_ZDOTDIR` word.
pub(crate) fn zdotdir_request(distro: &str) -> Vec<String> {
    exec_read(distro, &["sh", "-c", r#"printf %s "${ZDOTDIR:-$HOME}""#])
}

/// The distribution's history file through the path Windows exposes
/// (P62): the UNC shape `\\wsl$\<distro>\<home minus its leading
/// slash>\<history file>`, the file being what `shell_history_file`
/// gives the inner shell. `Other`, a home not starting with `/`, or
/// an empty distro (the default distribution names no share) answers
/// `None` — the seed stays silent.
pub(crate) fn history_path(distro: &str, home: &str, shell: InnerShell) -> Option<PathBuf> {
    if distro.is_empty() {
        return None;
    }
    let file = match shell {
        InnerShell::Bash => shell_history_file("bash"),
        InnerShell::Zsh => shell_history_file("zsh"),
        InnerShell::Fish => shell_history_file("fish"),
        InnerShell::Other => return None,
    }?;
    let home_rest = home.strip_prefix('/')?;
    Some(PathBuf::from(format!(
        r"\\wsl$\{distro}\{home_rest}\{}",
        file.display()
    )))
}

/// Whether a spawn line names WSL: its first whitespace-delimited
/// word's basename is `wsl` or `wsl.exe`.
pub(crate) fn names_wsl(value: &str) -> bool {
    value
        .split_whitespace()
        .next()
        .and_then(|word| Path::new(word).file_name())
        .and_then(|name| name.to_str())
        .is_some_and(|name| matches!(name, "wsl" | "wsl.exe"))
}

/// A spawn that names WSL: the distribution its `-d` pair names
/// (`None` — the default), and the words that ride past the pair
/// (the user's own args, to the inner shell after the add-on). The
/// first `-d` pair in any spelling wins — `-d <name>`, `-d=<name>`,
/// `--distribution <name>`, `--distribution=<name>`; further `-d`
/// words stay in the args (the decision's conflict scan reads them
/// there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WslShell {
    pub(crate) distro: Option<String>,
    pub(crate) args: Vec<String>,
}

/// One trailing word's `-d`-pair shape: the pair word that takes the
/// name from the next word, the spelled word carrying its value, or a
/// plain word.
enum PairWord<'a> {
    TakesNext,
    Inline(&'a str),
    Plain,
}

fn classify(word: &str) -> PairWord<'_> {
    if word == "-d" || word == "--distribution" {
        PairWord::TakesNext
    } else if let Some(value) = word
        .strip_prefix("-d=")
        .or_else(|| word.strip_prefix("--distribution="))
        .filter(|value| !value.is_empty())
    {
        PairWord::Inline(value)
    } else {
        PairWord::Plain
    }
}

/// The spawn-side discriminator: `Some` when the program word's
/// basename is `wsl` or `wsl.exe`, with the trailing's `-d` pair
/// carved out; `None` for any other program.
pub(crate) fn wsl_shell(program: &str, trailing: &[String]) -> Option<WslShell> {
    let base = Path::new(program).file_name()?.to_str()?;
    if !matches!(base, "wsl" | "wsl.exe") {
        return None;
    }
    let mut distro: Option<String> = None;
    let mut args = Vec::with_capacity(trailing.len());
    let mut consumed_next = false;
    for (idx, word) in trailing.iter().enumerate() {
        if consumed_next {
            consumed_next = false;
            continue;
        }
        match classify(word) {
            PairWord::Plain => args.push(word.clone()),
            PairWord::Inline(value) => {
                if distro.is_none() {
                    distro = Some(value.to_owned());
                } else {
                    args.push(word.clone());
                }
            }
            PairWord::TakesNext => match distro {
                Some(_) => args.push(word.clone()),
                None => match trailing.get(idx + 1) {
                    Some(value) => {
                        distro = Some(value.clone());
                        consumed_next = true;
                    }
                    None => args.push(word.clone()),
                },
            },
        }
    }
    Some(WslShell { distro, args })
}

/// What the distribution answered once per session (windows-wsl,
/// P61, P62): the inner shell, the seat in its `/mnt` form, and the
/// zsh `DROPTERM_ZDOTDIR` word (empty off zsh).
#[derive(Debug, Clone)]
pub(crate) struct WslFacts {
    pub(crate) inner: InnerShell,
    pub(crate) seat_in_distro: String,
    pub(crate) zdotdir: String,
}

/// A WSL tab's seed facts (windows-wsl, P62): the distribution its
/// `-d` pair named and the inner shell the reads answered — carried
/// on the decision, the pane request, and the engine options, and
/// consumed by the history seed's thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WslTab {
    pub distro: String,
    pub inner: InnerShell,
}

/// One read's deadline (windows-wsl, Amendment 4, tuned after
/// WW-w2): a distribution slower than this contributes no facts to
/// that spawn — the tab opens bare and the next spawn reads again.
const READ_TIMEOUT: Duration = Duration::from_secs(3);

/// The session cache (Amendment 2): successes only — a read that
/// misses the deadline caches nothing, so the next spawn reads again.
static FACTS: Mutex<Option<HashMap<String, WslFacts>>> = Mutex::new(None);

/// The distribution's facts, cached per session: the inner-shell
/// read, the seat translation, and — for zsh — the `ZDOTDIR` read,
/// all under one [`READ_TIMEOUT`]. `None` is a distribution that did
/// not answer in time.
pub(crate) fn facts(distro: &str) -> Option<WslFacts> {
    let mut cache = FACTS.lock().ok()?;
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(known) = cache.get(distro) {
        return Some(known.clone());
    }
    let read = read_facts(distro)?;
    cache.insert(distro.to_owned(), read.clone());
    Some(read)
}

/// The reads, one deadline over them all: the inner shell, the seat
/// translation of the integration seat, and — for zsh — the
/// distribution's own `ZDOTDIR` or home. Any read missed or failed
/// answers `None`, and nothing is cached.
fn read_facts(distro: &str) -> Option<WslFacts> {
    let deadline = Instant::now() + READ_TIMEOUT;
    let seat = integration_cache_dir()?;
    let seat_read = run_read_text(&seat_request(distro, &seat.display().to_string()), deadline)?;
    let seat_in_distro = seat_read.trim().to_owned();
    if seat_in_distro.is_empty() {
        return None;
    }
    let shell_read = run_read_text(&inner_shell_request(distro), deadline)?;
    let inner = InnerShell::of(shell_read.trim());
    let zdotdir = if inner == InnerShell::Zsh {
        let zsh_read = run_read_text(&zdotdir_request(distro), deadline)?;
        zsh_read.trim().to_owned()
    } else {
        String::new()
    };
    Some(WslFacts {
        inner,
        seat_in_distro,
        zdotdir,
    })
}

fn wsl_command(argv: &[String]) -> Command {
    let mut command = Command::new("wsl.exe");
    command
        .args(argv)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::core::suppress_console_window(&mut command);
    command
}

/// One `wsl.exe` read to its deadline: a poll on `try_wait`, then
/// `kill()` — no libc, no taskkill. The answers stay bytes — the
/// reads' Linux-side texts are UTF-8, but `--list` speaks UTF-16 —
/// far under any pipe buffer, so the stdout reads after the exit.
/// `None` is a spawn that would not start, a non-zero exit, or a
/// deadline missed.
fn run_read(argv: &[String], deadline: Instant) -> Option<Vec<u8>> {
    let mut child = wsl_command(argv).spawn().ok()?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut out = Vec::new();
                child.stdout.take()?.read_to_end(&mut out).ok()?;
                return Some(out);
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
}

/// The read answers as UTF-8 text, `None` for anything else — the
/// Linux-side reads' fail-closed decode.
fn run_read_text(argv: &[String], deadline: Instant) -> Option<String> {
    String::from_utf8(run_read(argv, deadline)?).ok()
}

/// The session's distribution list (P64): what [`refresh_list`] last
/// read, in list order. Empty until a read lands — and always empty
/// off Windows, where no `wsl.exe` exists to ask.
static LIST: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Increments whenever [`LIST`] changes so open views can re-read without
/// polling the mutex.
static LIST_REVISION: AtomicU64 = AtomicU64::new(0);

/// Ensures at most one background [`refresh_list_async`] worker runs at a time.
static LIST_REFRESHING: AtomicBool = AtomicBool::new(false);

fn apply_list(slot: &mut Vec<String>, revision: &AtomicU64, next: Vec<String>) -> bool {
    if *slot == next {
        return false;
    }
    *slot = next;
    revision.fetch_add(1, Ordering::Relaxed);
    true
}

/// Reads the distribution list again (P64: once per dropdown open,
/// once at boot): `wsl.exe --list --quiet` under the deadline,
/// decoded by [`parse_list`]. A read that fails or misses the
/// deadline keeps the last list — absent WSL is silence (P64), never
/// a message. Off Windows nothing is spawned and the list stays
/// empty.
pub fn refresh_list() {
    if !cfg!(target_os = "windows") {
        return;
    }
    let deadline = Instant::now() + READ_TIMEOUT;
    let Some(bytes) = run_read(&["--list".to_owned(), "--quiet".to_owned()], deadline) else {
        return;
    };
    let Ok(mut list) = LIST.lock() else {
        return;
    };
    apply_list(&mut list, &LIST_REVISION, parse_list(&bytes));
}

struct RefreshGuard;

impl Drop for RefreshGuard {
    fn drop(&mut self) {
        LIST_REFRESHING.store(false, Ordering::Release);
    }
}

/// Refreshes the distribution list on a background thread on Windows so
/// callers on the UI thread never block on `wsl.exe`. At most one refresh
/// runs at a time. No-op off Windows.
pub fn refresh_list_async() {
    if !cfg!(target_os = "windows") {
        return;
    }
    if LIST_REFRESHING.swap(true, Ordering::AcqRel) {
        return;
    }
    if std::thread::Builder::new()
        .name("dropterm-wsl-list".to_owned())
        .spawn(|| {
            let _guard = RefreshGuard;
            refresh_list();
        })
        .is_err()
    {
        LIST_REFRESHING.store(false, Ordering::Release);
    }
}

/// Monotonic revision that increments whenever [`listed`] changes.
pub fn list_revision() -> u64 {
    LIST_REVISION.load(Ordering::Relaxed)
}

/// The last list [`refresh_list`] read, in list order.
pub fn listed() -> Vec<String> {
    LIST.lock().map(|list| list.clone()).unwrap_or_default()
}

/// The distribution's history seed (windows-wsl, P62): the home the
/// reads answered, joined through [`history_path`], the file read
/// through the injected `read`, parsed under the inner shell's own
/// format. No name, no home, or an inner shell off the three seeds
/// nothing — silence, never a guess.
pub(crate) fn wsl_history_seed(
    distro: &str,
    inner: InnerShell,
    home: Option<&str>,
    read: impl Fn(&Path) -> Option<String>,
) -> Vec<String> {
    // The seed's gates, in the order the pin names them: no name (a
    // bare `wsl.exe` names no share), no home (the read missed), an
    // inner shell off the three (no standard file everyone agrees
    // on) — silence, never a guess.
    let name = match inner {
        InnerShell::Bash => "bash",
        InnerShell::Zsh => "zsh",
        InnerShell::Fish => "fish",
        InnerShell::Other => return Vec::new(),
    };
    let Some(home) = home else {
        return Vec::new();
    };
    let Some(path) = history_path(distro, home, inner) else {
        return Vec::new();
    };
    read(&path)
        .map(|contents| crate::core::terminal::suggest::parse_shell_history(name, &contents))
        .unwrap_or_default()
}

/// The seed thread's body (windows-wsl, P62): the home read under the
/// deadline, then the file read through the `\\wsl$` path — the
/// engine's one call. Any miss seeds nothing.
pub(crate) fn wsl_history_read(distro: &str, inner: InnerShell) -> Vec<String> {
    let deadline = Instant::now() + READ_TIMEOUT;
    let home = run_read_text(&home_request(distro), deadline)
        .map(|home| home.trim().to_owned())
        .filter(|home| !home.is_empty());
    wsl_history_seed(distro, inner, home.as_deref(), |path| {
        std::fs::read_to_string(path).ok()
    })
}

/// The configured value's WSL form (windows-wsl, the value grammar):
/// `wsl` or `wsl.exe`, then nothing — the default distribution — or
/// one `-d` pair in any spelling (`-d <name>`, `-d=<name>`,
/// `--distribution <name>`, `--distribution=<name>`). Any other word
/// refuses the whole value, as any shell string with flags does
/// today; the program word returns as written.
pub(crate) fn split(value: &str) -> Option<(String, Option<String>)> {
    let mut words = value.split_whitespace();
    let program = words.next()?;
    let base = Path::new(program).file_name()?.to_str()?;
    if !matches!(base, "wsl" | "wsl.exe") {
        return None;
    }
    let rest: Vec<&str> = words.collect();
    match rest.as_slice() {
        // The loader alone: the default distribution.
        [] => Some((program.to_owned(), None)),
        // One spelled pair: `-d=<name>` or `--distribution=<name>`.
        [word] => {
            let distro = word
                .strip_prefix("-d=")
                .or_else(|| word.strip_prefix("--distribution="))
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
            distro.map(|distro| (program.to_owned(), Some(distro)))
        }
        // One split pair: `-d <name>` or `--distribution <name>`.
        [word, name] if *word == "-d" || *word == "--distribution" => {
            Some((program.to_owned(), Some((*name).to_owned())))
        }
        // Anything else — a second pair, a flag, a dangling `-d` —
        // refuses the whole value.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::terminal::suggest::{is_allowlisted_shell, shell_history_file};

    /// UTF-16LE bytes behind the `FF FE` mark — `wsl.exe --list`'s
    /// documented shape.
    fn marked(text: &str) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        bytes
    }

    #[test]
    fn of_reads_the_bare_file_name() {
        // Spawn truth, the path's own file name: a full path's last
        // component decides, as `Shell::of` discriminates.
        assert_eq!(InnerShell::of("/bin/bash"), InnerShell::Bash);
        assert_eq!(InnerShell::of("/usr/bin/zsh"), InnerShell::Zsh);
        assert_eq!(InnerShell::of("fish"), InnerShell::Fish);
    }

    #[test]
    fn of_answers_other_off_the_three() {
        // Everything the add-on does not integrate — `sh` (the plain
        // fallback), PowerShell's names, an empty word, a bare name
        // that is none of the three — is `Other`, the bare line.
        assert_eq!(InnerShell::of("sh"), InnerShell::Other);
        assert_eq!(InnerShell::of("pwsh.exe"), InnerShell::Other);
        assert_eq!(InnerShell::of(""), InnerShell::Other);
        assert_eq!(InnerShell::of("/opt/nu/bin/nu"), InnerShell::Other);
    }

    #[test]
    fn a_marked_crlf_list_parses_one_name_per_line() {
        assert_eq!(
            parse_list(&marked("Ubuntu\r\nDebian\r\n")),
            ["Ubuntu", "Debian"]
        );
    }

    #[test]
    fn a_marked_lf_list_parses_one_name_per_line() {
        assert_eq!(
            parse_list(&marked("Ubuntu\nDebian\n")),
            ["Ubuntu", "Debian"]
        );
    }

    #[test]
    fn blank_lines_dont_name_distributions() {
        assert_eq!(
            parse_list(&marked("Ubuntu\r\n\r\nDebian\r\n")),
            ["Ubuntu", "Debian"]
        );
    }

    #[test]
    fn bytes_without_the_mark_answer_no_list() {
        assert!(parse_list("Ubuntu\r\n".as_bytes()).is_empty());
    }

    #[test]
    fn an_odd_byte_length_answers_no_list() {
        let mut bytes = marked("Ubuntu");
        bytes.push(0x41); // one stray byte: the units no longer pair
        assert!(parse_list(&bytes).is_empty());
    }

    #[test]
    fn empty_bytes_answer_no_list() {
        assert!(parse_list(&[]).is_empty());
    }

    #[test]
    fn a_bare_mark_answers_no_list() {
        assert!(parse_list(&[0xFF, 0xFE]).is_empty());
    }

    #[test]
    fn the_bash_launch_carries_the_rcfile_addon() {
        let line = wsl_launch(InnerShell::Bash, "Ubuntu", "/mnt/c/seat", "", Some("/tmp"));
        assert_eq!(
            line,
            [
                "wsl.exe",
                "-d",
                "Ubuntu",
                "--cd",
                "/tmp",
                "--exec",
                "bash",
                "--rcfile",
                "/mnt/c/seat/dropterm.bash",
            ]
        );
    }

    #[test]
    fn the_zsh_launch_wraps_env_around_the_shell() {
        let line = wsl_launch(InnerShell::Zsh, "Ubuntu", "/mnt/c/seat", "/home/u", None);
        assert_eq!(
            line,
            [
                "wsl.exe",
                "-d",
                "Ubuntu",
                "--exec",
                "env",
                "ZDOTDIR=/mnt/c/seat/zsh",
                "DROPTERM_ZDOTDIR=/home/u",
                "zsh",
            ]
        );
    }

    #[test]
    fn the_fish_launch_sources_the_emitter() {
        let line = wsl_launch(InnerShell::Fish, "Ubuntu", "/mnt/c/seat", "", Some("/tmp"));
        assert_eq!(
            line,
            [
                "wsl.exe",
                "-d",
                "Ubuntu",
                "--cd",
                "/tmp",
                "--exec",
                "fish",
                "-C",
                "source /mnt/c/seat/dropterm.fish",
            ]
        );
    }

    #[test]
    fn an_empty_distro_launches_the_default_distribution() {
        let line = wsl_launch(InnerShell::Bash, "", "/mnt/c/seat", "", None);
        assert_eq!(
            line,
            [
                "wsl.exe",
                "--exec",
                "bash",
                "--rcfile",
                "/mnt/c/seat/dropterm.bash",
            ]
        );
    }

    #[test]
    fn another_inner_shell_spawns_bare() {
        let line = wsl_launch(InnerShell::Other, "Ubuntu", "/mnt/c/seat", "", None);
        assert_eq!(line, ["wsl.exe", "-d", "Ubuntu"]);
    }

    #[test]
    fn the_inner_shell_request_reads_the_shells_env() {
        assert_eq!(
            inner_shell_request("Ubuntu"),
            [
                "-d",
                "Ubuntu",
                "--exec",
                "sh",
                "-c",
                r#"printf %s "${SHELL:-/bin/bash}""#,
            ]
        );
    }

    #[test]
    fn requests_for_the_default_distro_leave_the_pair_out() {
        assert_eq!(
            home_request(""),
            ["--exec", "sh", "-c", r#"printf %s "$HOME""#]
        );
    }

    #[test]
    fn the_seat_request_translates_through_wslpath() {
        assert_eq!(
            seat_request("Ubuntu", "/mnt/c/seat"),
            ["-d", "Ubuntu", "--exec", "wslpath", "-a", "/mnt/c/seat",]
        );
    }

    #[test]
    fn the_home_request_prints_home() {
        assert_eq!(
            home_request("Ubuntu"),
            ["-d", "Ubuntu", "--exec", "sh", "-c", r#"printf %s "$HOME""#,]
        );
    }

    #[test]
    fn the_zdotdir_request_prints_zdotdir_else_home() {
        assert_eq!(
            zdotdir_request("Ubuntu"),
            [
                "-d",
                "Ubuntu",
                "--exec",
                "sh",
                "-c",
                r#"printf %s "${ZDOTDIR:-$HOME}""#,
            ]
        );
    }

    #[test]
    fn the_history_path_reads_through_the_wsl_share() {
        // The chunk's shape, literal: only the home's leading slash
        // comes off — its own separators and the file's stand as
        // given, and Win32 normalizes the tail.
        assert_eq!(
            history_path("Ubuntu", "/home/u", InnerShell::Bash),
            Some(PathBuf::from(r"\\wsl$\Ubuntu\home/u\.bash_history"))
        );
    }

    #[test]
    fn the_fish_history_reaches_its_subtree() {
        assert_eq!(
            history_path("Ubuntu", "/home/u", InnerShell::Fish),
            Some(PathBuf::from(
                r"\\wsl$\Ubuntu\home/u\.local/share/fish/fish_history"
            ))
        );
    }

    #[test]
    fn a_home_without_a_leading_slash_has_no_history_path() {
        assert_eq!(history_path("Ubuntu", "home/u", InnerShell::Bash), None);
    }

    #[test]
    fn another_inner_shell_has_no_history_path() {
        assert_eq!(history_path("Ubuntu", "/home/u", InnerShell::Other), None);
    }

    #[test]
    fn the_default_distribution_names_no_share() {
        assert_eq!(history_path("", "/home/u", InnerShell::Bash), None);
    }

    #[test]
    fn the_loader_names_wsl() {
        assert!(names_wsl("wsl"));
        assert!(names_wsl("wsl.exe"));
        assert!(names_wsl("/usr/bin/wsl.exe"));
    }

    #[test]
    fn other_programs_name_no_wsl() {
        assert!(!names_wsl("bash"));
        assert!(!names_wsl("pwsh.exe"));
        assert!(!names_wsl(""));
    }

    #[test]
    fn the_first_word_decides() {
        assert!(names_wsl("wsl.exe -d Ubuntu -- bash"));
        assert!(!names_wsl("-d Ubuntu wsl.exe"));
    }

    #[test]
    fn a_bare_loader_takes_the_default_distribution() {
        let shell = wsl_shell("wsl.exe", &[]).expect("wsl.exe names a wsl shell");
        assert_eq!(shell.distro, None);
        assert!(shell.args.is_empty());
    }

    #[test]
    fn a_dash_d_pair_names_the_distribution() {
        let trailing = vec!["-d".to_owned(), "Ubuntu".to_owned()];
        let shell = wsl_shell("wsl.exe", &trailing).expect("the pair names a distribution");
        assert_eq!(shell.distro.as_deref(), Some("Ubuntu"));
        assert!(shell.args.is_empty());
    }

    #[test]
    fn the_distribution_word_names_it_too() {
        let trailing = vec!["--distribution".to_owned(), "Debian".to_owned()];
        let shell = wsl_shell("wsl.exe", &trailing).expect("the word names a distribution");
        assert_eq!(shell.distro.as_deref(), Some("Debian"));
        assert!(shell.args.is_empty());
    }

    #[test]
    fn the_equals_spellings_carry_the_value() {
        for word in ["-d=Debian", "--distribution=Debian"] {
            let trailing = vec![word.to_owned()];
            let shell = wsl_shell("wsl.exe", &trailing).expect("the spelled value names one");
            assert_eq!(shell.distro.as_deref(), Some("Debian"));
            assert!(shell.args.is_empty());
        }
    }

    #[test]
    fn the_other_words_are_the_rest() {
        let trailing = vec![
            "-d".to_owned(),
            "Ubuntu".to_owned(),
            "--cd".to_owned(),
            "/tmp".to_owned(),
        ];
        let shell = wsl_shell("wsl.exe", &trailing).expect("the pair names a distribution");
        assert_eq!(shell.distro.as_deref(), Some("Ubuntu"));
        assert_eq!(shell.args, ["--cd", "/tmp"]);
    }

    #[test]
    fn a_second_pair_rides_the_args() {
        let trailing = vec![
            "-d".to_owned(),
            "Ubuntu".to_owned(),
            "-d".to_owned(),
            "Debian".to_owned(),
        ];
        let shell = wsl_shell("wsl.exe", &trailing).expect("the first pair names a distribution");
        assert_eq!(shell.distro.as_deref(), Some("Ubuntu"));
        assert_eq!(shell.args, ["-d", "Debian"]);
    }

    #[test]
    fn a_dangling_pair_word_is_an_arg() {
        let trailing = vec!["-d".to_owned()];
        let shell = wsl_shell("wsl.exe", &trailing).expect("wsl.exe names a wsl shell");
        assert_eq!(shell.distro, None);
        assert_eq!(shell.args, ["-d"]);
    }

    #[test]
    fn a_non_loader_answers_none() {
        assert!(wsl_shell("bash", &[]).is_none());
        assert!(wsl_shell("pwsh.exe", &[]).is_none());
    }

    #[test]
    fn wsl_maps_to_no_allowlisted_shell_nor_history_file() {
        // P63: the generators' allowlist and the history file map
        // never name the loader — a WSL tab suggests from the
        // distribution's own history alone. A guard, green when
        // written: it pins the two existing answers this module
        // stands on.
        assert!(!is_allowlisted_shell("wsl.exe"));
        assert!(!is_allowlisted_shell("wsl"));
        assert!(shell_history_file("wsl.exe").is_none());
        assert!(shell_history_file("wsl").is_none());
    }

    // --- the configured value's WSL form (windows-wsl, task 4) ---

    #[test]
    fn the_value_grammar_takes_the_loader_alone_or_one_pair() {
        // `wsl` or `wsl.exe`, then nothing — the default
        // distribution — or one `-d` pair in any spelling; the
        // program word returns as written.
        assert_eq!(split("wsl.exe"), Some(("wsl.exe".to_owned(), None)));
        assert_eq!(split("wsl"), Some(("wsl".to_owned(), None)));
        assert_eq!(
            split("wsl.exe -d Ubuntu"),
            Some(("wsl.exe".to_owned(), Some("Ubuntu".to_owned())))
        );
        assert_eq!(
            split("wsl.exe --distribution Debian"),
            Some(("wsl.exe".to_owned(), Some("Debian".to_owned())))
        );
        assert_eq!(
            split("wsl.exe -d=Kali"),
            Some(("wsl.exe".to_owned(), Some("Kali".to_owned())))
        );
        assert_eq!(
            split("wsl.exe --distribution=openSUSE"),
            Some(("wsl.exe".to_owned(), Some("openSUSE".to_owned())))
        );
    }

    #[test]
    fn any_other_word_refuses_the_value() {
        // The grammar's whole point: a value this module does not
        // keep falls to the chain, the loader never half-parsed.
        assert_eq!(split("wsl.exe --user root"), None);
        assert_eq!(split("wsl.exe -d Ubuntu -d Debian"), None);
        assert_eq!(split("wsl.exe -d"), None);
        assert_eq!(split("wsl.exe --exec bash"), None);
    }

    #[test]
    fn a_non_loader_refuses_the_value() {
        assert_eq!(split("bash"), None);
        assert_eq!(split("pwsh.exe -d Ubuntu"), None);
        assert_eq!(split(""), None);
    }

    // --- the history seed (windows-wsl, task 6) ---

    #[test]
    fn the_seed_reads_through_the_share_and_parses_the_inner_shell_s_format() {
        // The home and the name build the `\\wsl$` path; the
        // injected reader — the thread's file read — hands the
        // fixture's bytes back, parsed under the inner shell's own
        // format.
        let seed = wsl_history_seed("Ubuntu", InnerShell::Bash, Some("/home/u"), |path| {
            assert_eq!(
                path,
                Path::new(r"\\wsl$\Ubuntu\home/u\.bash_history"),
                "the seed reads through the share"
            );
            Some("# a comment line\nls -la\necho done\n".to_owned())
        });
        assert_eq!(seed, ["ls -la", "echo done"]);
    }

    #[test]
    fn no_home_seeds_nothing() {
        // The home read missed its deadline: the seed stays silent —
        // the reader is never consulted.
        assert_eq!(
            wsl_history_seed("Ubuntu", InnerShell::Bash, None, |_| {
                Some("ls -la".to_owned())
            }),
            Vec::<String>::new()
        );
    }

    #[test]
    fn another_inner_shell_seeds_nothing() {
        // The bare shells have no standard file everyone agrees on:
        // the seed stays silent.
        assert_eq!(
            wsl_history_seed("Ubuntu", InnerShell::Other, Some("/home/u"), |_| {
                Some("ls -la".to_owned())
            }),
            Vec::<String>::new()
        );
    }

    #[test]
    fn no_name_seeds_nothing() {
        // A bare `wsl.exe` names no share: the seed stays silent
        // (P62 needs a name).
        assert_eq!(
            wsl_history_seed("", InnerShell::Bash, Some("/home/u"), |_| {
                Some("ls -la".to_owned())
            }),
            Vec::<String>::new()
        );
    }

    #[test]
    fn background_commands_suppress_console_windows_on_windows() {
        assert_eq!(
            crate::core::CREATE_NO_WINDOW,
            0x0800_0000,
            "CREATE_NO_WINDOW matches Win32 WinBase.h"
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let core = std::fs::read_to_string(root.join("core.rs")).expect("read core.rs");
        assert!(
            core.contains("0x0800_0000") && core.contains("creation_flags(CREATE_NO_WINDOW)"),
            "core.rs must configure CREATE_NO_WINDOW (0x0800_0000) on Windows commands"
        );
        for rel in [
            "core/wsl.rs",
            "core/lua_host.rs",
            "core/terminal/engine/generators.rs",
            "core/plugins_install.rs",
        ] {
            let source = std::fs::read_to_string(root.join(rel)).expect("read core source");
            assert!(
                source.contains("suppress_console_window"),
                "{rel} spawns background subprocesses and must suppress Windows console windows"
            );
        }
    }

    #[test]
    fn apply_list_bumps_revision_only_when_distributions_change() {
        let mut slot = Vec::new();
        let revision = AtomicU64::new(0);

        assert!(!apply_list(&mut slot, &revision, Vec::new()));
        assert_eq!(revision.load(Ordering::Relaxed), 0);

        assert!(apply_list(
            &mut slot,
            &revision,
            vec!["Ubuntu".to_owned(), "Debian".to_owned()]
        ));
        assert_eq!(slot, ["Ubuntu", "Debian"]);
        assert_eq!(revision.load(Ordering::Relaxed), 1);

        assert!(!apply_list(
            &mut slot,
            &revision,
            vec!["Ubuntu".to_owned(), "Debian".to_owned()]
        ));
        assert_eq!(revision.load(Ordering::Relaxed), 1);

        assert!(apply_list(&mut slot, &revision, vec!["Ubuntu".to_owned()]));
        assert_eq!(slot, ["Ubuntu"]);
        assert_eq!(revision.load(Ordering::Relaxed), 2);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn refresh_list_async_is_a_noop_off_windows() {
        let before = list_revision();
        refresh_list_async();
        assert_eq!(list_revision(), before);
        assert!(listed().is_empty());
    }
}
