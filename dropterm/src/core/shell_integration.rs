//! Shell integration (shell-integration spec): `DropTerm`'s own
//! emitter scripts — the OSC 133 prompt/command marks and the OSC 7
//! cwd report, written from the public specs alone (the clean-room
//! discipline: no bytes from any project's shell-integration text).
//! The scripts are embedded here and materialized under the cache
//! seat at spawn time; the injection decision below is this
//! module's other half.

use crate::core::config::DropTermConfig;
use crate::core::spawn::{SpawnCommand, SpawnParts};
use crate::core::wsl::{self, InnerShell, WslFacts, WslShell, WslTab, wsl_launch, wsl_shell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The bash half: the `--rcfile` wrapper — sources the user's
/// `~/.bashrc`, then chains the hooks around whatever it set.
const BASH_RCFILE: &str = include_str!("shell-integration/dropterm.bash");

/// The zsh chain: a bootstrap ZDOTDIR whose four startup files source
/// their originals from the preserved ZDOTDIR, `.zshrc` appending the
/// hooks behind the user's own.
const ZSH_ZSHENV: &str = include_str!("shell-integration/zsh/.zshenv");
const ZSH_ZPROFILE: &str = include_str!("shell-integration/zsh/.zprofile");
const ZSH_ZLOGIN: &str = include_str!("shell-integration/zsh/.zlogin");
const ZSH_ZSHRC: &str = include_str!("shell-integration/zsh/.zshrc");

/// The fish half: the init-command source — fish's own prompt/command
/// event hooks, installed after fish's config has run.
const FISH_EMITTER: &str = include_str!("shell-integration/dropterm.fish");

/// The PowerShell half: the `-Command` dot-source emitter — the marks
/// printed from PowerShell's own `prompt` function and `PSReadLine`'s
/// read line, after the user's profiles have run.
const POWERSHELL_EMITTER: &str = include_str!("shell-integration/dropterm.ps1");

/// Every script the seat carries: its path under the seat and its
/// embedded bytes, in materialization order.
const SEAT_FILES: &[(&str, &str)] = &[
    ("dropterm.bash", BASH_RCFILE),
    ("zsh/.zshenv", ZSH_ZSHENV),
    ("zsh/.zprofile", ZSH_ZPROFILE),
    ("zsh/.zlogin", ZSH_ZLOGIN),
    ("zsh/.zshrc", ZSH_ZSHRC),
    ("dropterm.fish", FISH_EMITTER),
    ("dropterm.ps1", POWERSHELL_EMITTER),
];

/// The integration's cache seat: `dropterm/shell-integration` under
/// the XDG cache dir (the paste cache's sibling pattern). `None`
/// when no cache dir resolves.
pub fn integration_cache_dir() -> Option<std::path::PathBuf> {
    dirs::cache_dir().map(|dir| dir.join("dropterm").join("shell-integration"))
}

/// Write every script under `dir`: absent or stale bytes rewritten,
/// unchanged bytes skipped (a byte-compare, never a timestamp).
/// Returns how many files were written — the unchanged-skip pin's
/// observable. `pub(crate)` for the live harness's temp seat
/// (windows-powershell, P35): never the user's own.
pub(crate) fn materialize_into(dir: &std::path::Path) -> usize {
    let mut written = 0;
    for (rel, bytes) in SEAT_FILES {
        let path = dir.join(rel);
        let stands = std::fs::read(&path).is_ok_and(|standing| standing == bytes.as_bytes());
        if stands {
            continue;
        }
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {
            return written;
        }
        if std::fs::write(&path, bytes).is_err() {
            return written;
        }
        written += 1;
    }
    written
}

/// Materialize the seat (the spawn path's entry): every script
/// stands under the cache dir, fresh or verified. `None` when no
/// cache dir resolves or the seat does not fully stand — a missing
/// emitter must never half-integrate, so the caller skips injection
/// whole.
pub fn materialize() -> Option<std::path::PathBuf> {
    let dir = integration_cache_dir()?;
    materialize_into(&dir);
    let stands = SEAT_FILES.iter().all(|(rel, bytes)| {
        std::fs::read(dir.join(rel)).is_ok_and(|standing| standing == bytes.as_bytes())
    });
    stands.then_some(dir)
}

/// The spawn's integration verdict — the one function the spawn seam
/// needs.
#[derive(Debug, PartialEq)]
pub enum Injection {
    /// The spawn's argv/env gain the integration; `parts` is the
    /// integrated variant.
    Injected(SpawnParts),
    /// Untouched, and why — the skip log line's vocabulary.
    Skipped(SkipReason),
}

/// Why a spawn stayed untouched (shell-integration spec): the skip's
/// one-word story, the log line's vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The switch is off (the global key, or a profile's override):
    /// the whole path — seat, argv, env — never runs.
    KillSwitch,
    /// The program's basename is not bash, zsh, or fish — `sh` (the
    /// default fallback), `nu`, any program: spawn truth,
    /// never a process-name heuristic.
    UnsupportedShell,
    /// The user's own setup already carries the choice this
    /// injection would make (a `--rcfile`, fish's init flag, a
    /// profile env's `ZDOTDIR`): never fight the user's file
    /// choice.
    UserFlagConflict,
    /// A `--cmd` spawn: a line carries its own arguments and never
    /// inherits — `DropTerm` does not decorate a user's explicit
    /// program.
    CommandSpawn,
    /// The seat could not be materialized (no cache dir resolves, a
    /// write failed): a missing emitter must never half-integrate.
    Unmaterialized,
    /// The distribution did not answer its reads in time
    /// (windows-wsl, Amendment 4): the tab opens bare and the next
    /// spawn reads again — nothing waits.
    Unanswered,
}

/// The shells this build integrates, from the spawn's program word.
#[expect(
    clippy::enum_variant_names,
    reason = "Shell::PowerShell is the chunk's name for the table's new column (windows-powershell task 2)"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shell {
    Bash,
    Zsh,
    Fish,
    PowerShell,
}

impl Shell {
    /// The basename discrimination — spawn truth, the pty program's
    /// own file name, never a running-process guess.
    fn of(program: &str) -> Option<Self> {
        match Path::new(program).file_name()?.to_str()? {
            "bash" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            "pwsh" | "pwsh.exe" | "powershell" | "powershell.exe" => Some(Self::PowerShell),
            _ => None,
        }
    }
}

/// Whether the user's own setup already carries the choice injection
/// would make — the never-fight rule's scan.
fn flag_conflict(shell: Shell, trailing: &[String], env: &HashMap<String, String>) -> bool {
    match shell {
        Shell::Bash => trailing
            .iter()
            .any(|arg| arg == "--rcfile" || arg.starts_with("--rcfile=")),
        Shell::Fish => trailing.iter().any(|arg| {
            arg == "-C" || arg == "--init-command" || arg.starts_with("--init-command=")
        }),
        Shell::PowerShell => trailing.iter().any(|arg| {
            arg == "-NoProfile"
                || arg == "-Command"
                || arg.starts_with("-Command:")
                || arg == "-c"
                || arg.starts_with("-c:")
        }),
        Shell::Zsh => env.contains_key("ZDOTDIR"),
    }
}

/// The env a zsh integration adds: the bootstrap dir as ZDOTDIR, the
/// original (the process's ZDOTDIR, else HOME) preserved for the
/// chain to source from. A machine with neither keeps
/// `DROPTERM_ZDOTDIR` unset — the bootstrap's own `:-$HOME` fallback
/// then sources nothing, the honest degrade.
fn zsh_env(seat: &Path, env: &mut HashMap<String, String>) {
    env.insert("ZDOTDIR".to_owned(), seat.join("zsh").display().to_string());
    if let Ok(original) = std::env::var("ZDOTDIR").or_else(|_| std::env::var("HOME")) {
        env.insert("DROPTERM_ZDOTDIR".to_owned(), original);
    }
}

/// The plain-spawn composition: bash gains the rcfile wrapper at the
/// head of the trailing arguments (the config's own args standing
/// behind it), zsh gains the bootstrap env with the argv untouched,
/// fish gains the init flag sourcing the emitter, PowerShell gains
/// the launch's bare words with the dot-source in front.
fn integrate_plain(shell: Shell, parts: &SpawnParts, seat: &Path) -> SpawnParts {
    let mut integrated = SpawnParts {
        program: parts.program.clone(),
        trailing: parts.trailing.clone(),
        profile_id: parts.profile_id.clone(),
        env: parts.env.clone(),
        wrapped: parts.wrapped,
    };
    match shell {
        Shell::Bash => {
            let mut trailing = vec![
                "--rcfile".to_owned(),
                seat.join("dropterm.bash").display().to_string(),
            ];
            trailing.append(&mut integrated.trailing);
            integrated.trailing = trailing;
        }
        Shell::Zsh => zsh_env(seat, &mut integrated.env),
        Shell::Fish => {
            let mut trailing = vec![
                "-C".to_owned(),
                format!("source {}", seat.join("dropterm.fish").display()),
            ];
            trailing.append(&mut integrated.trailing);
            integrated.trailing = trailing;
        }
        Shell::PowerShell => {
            let mut trailing = vec![
                "-NoLogo".to_owned(),
                "-NoExit".to_owned(),
                "-Command".to_owned(),
                format!(". '{}'", seat.join("dropterm.ps1").display()),
            ];
            trailing.append(&mut integrated.trailing);
            integrated.trailing = trailing;
        }
    }
    integrated
}

/// The profile-tail composition: the command-then-shell wrap's exec
/// line becomes the integrated spawn — the rcfile wrapper / the fish
/// flag on the exec'd shell itself, the ZDOTDIR env riding for the
/// tail alone to read — so the preamble phase emits nothing and the
/// status timer never sees a preamble's verdict.
fn integrate_tail(shell: Shell, parts: &SpawnParts, seat: &Path) -> Option<SpawnParts> {
    let mut integrated = SpawnParts {
        program: parts.program.clone(),
        trailing: parts.trailing.clone(),
        profile_id: parts.profile_id.clone(),
        env: parts.env.clone(),
        wrapped: parts.wrapped,
    };
    // The PowerShell tail rides its wrap's own `-Command` word: the
    // dot-source lands in front of the command, pre-quoted with its
    // single quotes (windows-powershell, P43). The wrap `spawn_parts`
    // builds is the only shape rewritten — anything else is `None`,
    // today's answer.
    if shell == Shell::PowerShell {
        if integrated.trailing.len() != 3
            || integrated.trailing[0] != "-NoExit"
            || integrated.trailing[1] != "-Command"
        {
            return None;
        }
        let command = integrated.trailing[2].clone();
        integrated.trailing[2] = format!(". '{}'; {command}", seat.join("dropterm.ps1").display());
        return Some(integrated);
    }
    let suffix = format!("; exec {}", parts.program);
    let line = integrated.trailing.get(1)?;
    let prefix = line.strip_suffix(&suffix)?;
    let exec = match shell {
        Shell::Bash => {
            format!(
                "; exec {} --rcfile {}",
                parts.program,
                seat.join("dropterm.bash").display()
            )
        }
        Shell::Fish => {
            format!(
                "; exec {} -C 'source {}'",
                parts.program,
                seat.join("dropterm.fish").display()
            )
        }
        // Handled above with its own rewrite; the arm keeps the match
        // exhaustive.
        Shell::PowerShell => unreachable!("the PowerShell tail returns above"),
        Shell::Zsh => {
            zsh_env(seat, &mut integrated.env);
            suffix
        }
    };
    integrated.trailing[1] = format!("{prefix}{exec}");
    Some(integrated)
}

/// The decision, seat-resolved: the pure table the pins exercise.
/// The kill switch is `decide`'s own first gate, so this table
/// assumes the feature is on and the seat stands. `pub(crate)` for
/// the live harness's shell line (windows-powershell, P35): the
/// launch built through the decision, never by hand.
pub(crate) fn decide_against_seat(
    command: &SpawnCommand,
    parts: &SpawnParts,
    seat: &Path,
) -> Injection {
    // The `--cmd` rule reads across whole: never decorate a user's
    // explicit program, whatever it resolves to.
    if matches!(command, SpawnCommand::CommandLine(_)) {
        return Injection::Skipped(SkipReason::CommandSpawn);
    }
    let Some(shell) = Shell::of(&parts.program) else {
        return Injection::Skipped(SkipReason::UnsupportedShell);
    };
    // A wrapped profile spawn's wrap words are DropTerm's own: for
    // PowerShell the scan reads direct spawns' arguments only
    // (windows-powershell, P43) — the `-Command` riding the wrap is
    // never the user's choice. Direct shell profiles scan their own
    // arguments like plain spawns so `-NoProfile` is respected.
    let scanned: &[String] = if shell == Shell::PowerShell && parts.wrapped {
        &[]
    } else {
        &parts.trailing
    };
    if flag_conflict(shell, scanned, &parts.env) {
        log::warn!(
            "shell integration suppressed: the spawn's own arguments \
             already carry its file choice"
        );
        return Injection::Skipped(SkipReason::UserFlagConflict);
    }
    // A wrapped profile spawn integrates the interactive tail only;
    // direct interactive shell profiles and plain/degraded spawns
    // integrate directly.
    let integrated = if parts.wrapped {
        integrate_tail(shell, parts, seat)
    } else {
        Some(integrate_plain(shell, parts, seat))
    };
    match integrated {
        Some(parts) => Injection::Injected(parts),
        // Untouched is the safe answer when the tail cannot be
        // rewritten: a PowerShell profile before its wrap task, or a
        // wrap line that no longer ends the way `spawn_parts` built
        // it.
        None => Injection::Skipped(SkipReason::UnsupportedShell),
    }
}

/// The spawn's integration verdict (shell-integration spec): whether
/// this spawn's argv/env gain the emitters. `shell_integration` is the
/// switch as the caller resolved it for this spawn, the profile's
/// override else the global, through
/// [`crate::core::profile::effective_shell_integration`]. Off gates
/// whole — no materialization, no argv/env change, byte-identical to
/// today — then the seat materializes, then the pure table decides.
pub fn decide(command: &SpawnCommand, parts: &SpawnParts, shell_integration: bool) -> Injection {
    if !shell_integration {
        return Injection::Skipped(SkipReason::KillSwitch);
    }
    let Some(seat) = materialize() else {
        return Injection::Skipped(SkipReason::Unmaterialized);
    };
    decide_against_seat(command, parts, &seat)
}

/// The spawn's verdict with its effective words and folder
/// (windows-wsl, P61): what to run, and what working directory the
/// PTY may hold. A spawn naming WSL goes to the WSL arm — even with
/// the integration off, its bare line carries the folder on `--cd` —
/// and every WSL row leaves the PTY no working directory; any other
/// spawn answers [`decide`], the folder untouched.
pub struct Decision {
    /// The verdict — the log line's story and, injected, the same
    /// spawn as `parts`.
    pub injection: Injection,
    /// The spawn as decided: injected or original, or the bare
    /// `wsl.exe` line a WSL skip row builds.
    pub parts: SpawnParts,
    /// The folder the PTY may take: the tab's own for a plain spawn,
    /// `None` for a WSL row (its folder rides the line's `--cd`).
    pub cwd: Option<PathBuf>,
    /// The distribution's seed facts, when the reads answered and a
    /// name rode the spawn (windows-wsl, P62): the history seed's
    /// thread reads through them. `None` on every plain spawn and on
    /// a WSL row whose facts never landed.
    pub spawn_wsl: Option<WslTab>,
}

/// The parts, field-cloned — `SpawnParts` carries no derive; the
/// integration's own compositions rebuild it the same way.
fn clone_parts(parts: &SpawnParts) -> SpawnParts {
    SpawnParts {
        program: parts.program.clone(),
        trailing: parts.trailing.clone(),
        profile_id: parts.profile_id.clone(),
        env: parts.env.clone(),
        wrapped: parts.wrapped,
    }
}

/// The decision with the folder in hand (windows-wsl, P61): the
/// plain arm for any spawn that names no WSL — the folder returned
/// untouched — the WSL arm for one that does, every WSL row answering
/// the PTY no working directory.
pub fn decide_in(
    command: &SpawnCommand,
    parts: &SpawnParts,
    config: &DropTermConfig,
    cwd: Option<PathBuf>,
) -> Decision {
    // The switch is the spawn's effective one, the profile's override
    // else the global, resolved once here so both arms answer it: an
    // edit governs the shells spawned after it.
    let profile = parts
        .profile_id
        .as_deref()
        .and_then(|id| crate::core::profile::find(&config.profiles, id));
    let shell_integration =
        crate::core::profile::effective_shell_integration(profile, config.shell_integration);
    let Some(wsl) = wsl_shell(&parts.program, &parts.trailing) else {
        let injection = decide(command, parts, shell_integration);
        let spawned = match &injection {
            Injection::Injected(spawned) => clone_parts(spawned),
            Injection::Skipped(_) => clone_parts(parts),
        };
        return Decision {
            injection,
            parts: spawned,
            cwd,
            spawn_wsl: None,
        };
    };
    decide_wsl(command, parts, shell_integration, &wsl, cwd.as_deref())
}

/// The WSL arm (windows-wsl, P61): the kill switch first, before any
/// seat work and any read — even switched off (the spawn's effective
/// switch), the folder keeps working on the bare line's `--cd`. The
/// rows below fetch in their own order, so a `--cmd` or a conflicting
/// spawn never materializes the seat nor reads the distribution, and
/// the pure table re-derives every verdict from what was fetched.
fn decide_wsl(
    command: &SpawnCommand,
    parts: &SpawnParts,
    shell_integration: bool,
    wsl: &WslShell,
    cwd: Option<&Path>,
) -> Decision {
    let folder = if carries_user_cd(&parts.trailing) {
        None
    } else {
        cwd
    };
    if !shell_integration {
        return bare_decision(SkipReason::KillSwitch, wsl, parts, folder, None);
    }
    if matches!(command, SpawnCommand::CommandLine(_)) {
        return bare_decision(SkipReason::CommandSpawn, wsl, parts, folder, None);
    }
    if wsl_conflict(&parts.trailing) {
        log::warn!(
            "shell integration suppressed: the WSL spawn's own arguments \
             already carry a wsl.exe flag"
        );
        return bare_decision(SkipReason::UserFlagConflict, wsl, parts, folder, None);
    }
    let seat = materialize();
    let facts = seat
        .as_ref()
        .and_then(|_| wsl::facts(wsl.distro.as_deref().unwrap_or("")));
    wsl_arm(command, parts, seat.as_deref(), wsl, facts.as_ref(), cwd)
}

/// Whether the WSL spawn's own words carry a flag `wsl.exe` consumes
/// — a second `-d` pair, or `--exec`, `-e`, `--shell`, `-s` (the
/// value grammar, windows-wsl): never fought, the bare line.
fn wsl_conflict(trailing: &[String]) -> bool {
    let mut pairs = 0usize;
    let mut consumed_next = false;
    for (idx, word) in trailing.iter().enumerate() {
        if consumed_next {
            consumed_next = false;
            continue;
        }
        if word == "-d" || word == "--distribution" {
            pairs += 1;
            if trailing.get(idx + 1).is_some() {
                consumed_next = true;
            }
        } else if word.starts_with("-d=") || word.starts_with("--distribution=") {
            pairs += 1;
        } else if matches!(word.as_str(), "--exec" | "-e" | "--shell" | "-s") {
            return true;
        }
    }
    pairs > 1
}

/// Whether the spawn's own words carry the folder choice — a `--cd`
/// pair the user wrote: it stands, and the tab's folder is then not
/// passed (no second one).
fn carries_user_cd(trailing: &[String]) -> bool {
    trailing
        .iter()
        .any(|word| word == "--cd" || word.starts_with("--cd="))
}

/// The tab's folder as the line's `--cd` value, or `None` where the
/// folder is not passed.
fn cd_word(cwd: Option<&Path>) -> Option<String> {
    cwd.map(|folder| folder.display().to_string())
}

/// The spawn as the launch line built it: the line's head is the
/// program word (`wsl_launch` always opens with one), the user's env
/// and profile id riding as they were.
fn wsl_line_parts(mut line: Vec<String>, original: &SpawnParts) -> SpawnParts {
    let program = line.remove(0);
    SpawnParts {
        program,
        trailing: line,
        profile_id: original.profile_id.clone(),
        env: original.env.clone(),
        wrapped: original.wrapped,
    }
}

/// The bare `wsl.exe` line a skip row spawns (windows-wsl, P61): the
/// loader head, the distribution's pair, the folder on `--cd` (unless
/// the user's own stands), then the user's own args — no add-on, no
/// working directory for the PTY.
fn bare_wsl_parts(wsl: &WslShell, original: &SpawnParts, folder: Option<&Path>) -> SpawnParts {
    let mut line = wsl_launch(
        InnerShell::Other,
        wsl.distro.as_deref().unwrap_or(""),
        "",
        "",
        cd_word(folder).as_deref(),
    );
    line.extend(wsl.args.iter().cloned());
    wsl_line_parts(line, original)
}

/// A skip row's verdict: the reason, the bare line, the PTY no
/// working directory, the facts the row used.
fn bare_decision(
    reason: SkipReason,
    wsl: &WslShell,
    original: &SpawnParts,
    folder: Option<&Path>,
    spawn_wsl: Option<WslTab>,
) -> Decision {
    Decision {
        injection: Injection::Skipped(reason),
        parts: bare_wsl_parts(wsl, original, folder),
        cwd: None,
        spawn_wsl,
    }
}

/// The WSL arm's pure table (windows-wsl, P61): the rows in order —
/// `--cmd`, the conflict flags, no seat, no facts in time, an inner
/// shell the add-on does not integrate, and the three shells. Every
/// skip row spawns the bare line with the folder on `--cd` and leaves
/// the PTY no working directory; the pins give the facts, never a
/// real `wsl.exe`.
fn wsl_arm(
    command: &SpawnCommand,
    parts: &SpawnParts,
    seat: Option<&Path>,
    wsl: &WslShell,
    facts: Option<&WslFacts>,
    cwd: Option<&Path>,
) -> Decision {
    let folder = if carries_user_cd(&parts.trailing) {
        None
    } else {
        cwd
    };
    // The seed facts, when the reads answered and a name rode the
    // spawn (windows-wsl, P62): every row carries them — a bare
    // inner shell's seed stays silent at the read.
    let spawn_wsl = match (&wsl.distro, facts) {
        (Some(distro), Some(used)) => Some(WslTab {
            distro: distro.clone(),
            inner: used.inner,
        }),
        _ => None,
    };
    if matches!(command, SpawnCommand::CommandLine(_)) {
        return bare_decision(SkipReason::CommandSpawn, wsl, parts, folder, spawn_wsl);
    }
    if wsl_conflict(&parts.trailing) {
        return bare_decision(SkipReason::UserFlagConflict, wsl, parts, folder, spawn_wsl);
    }
    if seat.is_none() {
        return bare_decision(SkipReason::Unmaterialized, wsl, parts, folder, spawn_wsl);
    }
    let Some(facts) = facts else {
        return bare_decision(SkipReason::Unanswered, wsl, parts, folder, spawn_wsl);
    };
    if facts.inner == InnerShell::Other {
        return bare_decision(SkipReason::UnsupportedShell, wsl, parts, folder, spawn_wsl);
    }
    let mut line = wsl_launch(
        facts.inner,
        wsl.distro.as_deref().unwrap_or(""),
        &facts.seat_in_distro,
        &facts.zdotdir,
        cd_word(folder).as_deref(),
    );
    line.extend(wsl.args.iter().cloned());
    let spawned = wsl_line_parts(line, parts);
    Decision {
        injection: Injection::Injected(clone_parts(&spawned)),
        parts: spawned,
        cwd: None,
        spawn_wsl,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn seat_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dropterm-shell-integration-tests-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("test seat dir");
        dir
    }

    #[test]
    fn the_seat_carries_every_script_byte_exact() {
        // All seven files land under the seat with the embedded
        // bytes: the bash rcfile, the fish emitter, the PowerShell
        // emitter, and zsh's four-file chain.
        let dir = seat_dir("fresh");
        assert_eq!(materialize_into(&dir), 7);
        for (rel, bytes) in SEAT_FILES {
            assert_eq!(
                std::fs::read(dir.join(rel)).expect("the file stands"),
                bytes.as_bytes(),
                "the seat's {rel} must be the embedded bytes"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unchanged_seat_is_not_rewritten() {
        // The byte-compare skip: a second pass over its own output
        // writes nothing.
        let dir = seat_dir("skip");
        materialize_into(&dir);
        assert_eq!(materialize_into(&dir), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stale_file_is_rebuilt() {
        // Stale bytes — an older DropTerm's script, a truncated
        // write — are rewritten in place; the fresh files around
        // them are skipped.
        let dir = seat_dir("stale");
        materialize_into(&dir);
        std::fs::write(dir.join("dropterm.bash"), "old bytes").expect("age the file");
        assert_eq!(materialize_into(&dir), 1);
        assert_eq!(
            std::fs::read(dir.join("dropterm.bash")).expect("the file stands"),
            BASH_RCFILE.as_bytes()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_script_carries_the_acd_and_osc7_shapes() {
        // The wire, one consistent terminator (BEL): each shell's
        // script carries the exact mark bytes — D with the code, A,
        // C, and the file:// URL — whatever quoting the shell's
        // hook needs around them (bash's PS0 substitution carries
        // double quotes; the rest single). The consumer's pins and
        // the emitters cannot drift apart silently.
        for script in [BASH_RCFILE, ZSH_ZSHRC, FISH_EMITTER] {
            assert!(script.contains(r"\033]133;A\007"), "the A mark");
            assert!(script.contains(r"\033]133;C\007"), "the C mark");
            assert!(
                script.contains(r"\033]133;D;%d\007"),
                "the D mark with its code"
            );
            assert!(
                script.contains(r"\033]7;file://%s%s\007"),
                "the OSC 7 cwd report"
            );
        }
        // The PowerShell half (windows-powershell): the same four
        // marks, the script's own spellings fixed for this pin, in the
        // script's own order — D with the code, A, the OSC 7 report,
        // then C behind the read line.
        let mut cursor = 0;
        for (mark, what) in [
            (
                "$__droptermEsc]133;D;$code$__droptermBel",
                "the D mark with its code",
            ),
            ("$__droptermEsc]133;A$__droptermBel", "the A mark"),
            ("$__droptermEsc]7;file://", "the OSC 7 cwd report"),
            ("$__droptermEsc]133;C$__droptermBel", "the C mark"),
        ] {
            let Some(at) = POWERSHELL_EMITTER[cursor..].find(mark) else {
                panic!("the PowerShell script's {what}, in order");
            };
            cursor += at + mark.len();
        }
    }

    #[test]
    fn the_powershell_script_installs_nothing_and_titles_nothing() {
        // The kill switch's PowerShell half (windows-powershell): the
        // seat's script is the run's only artifact — nothing installs
        // into a profile, nothing writes a file or sets an
        // environment variable, and no title escape (]0; / ]2;) and
        // no 133;B ever prints.
        for banned in [
            "133;B",
            "]0;",
            "]2;",
            "$PROFILE",
            "Set-Content",
            "Add-Content",
            "Out-File",
            "New-Item",
            "SetEnvironmentVariable",
        ] {
            assert!(
                !POWERSHELL_EMITTER.contains(banned),
                "the PowerShell script must not carry {banned}"
            );
        }
    }

    #[test]
    fn the_user_hooks_chain_behind_the_report() {
        // Never fight the user's own setup: bash composes onto their
        // PROMPT_COMMAND, zsh's chain sources each original from the
        // preserved ZDOTDIR, and fish rides events (whose own
        // handlers always coexist).
        assert!(BASH_RCFILE.contains(
            "PROMPT_COMMAND=\"__dropterm_prompt_command${PROMPT_COMMAND:+;$PROMPT_COMMAND}\""
        ));
        for (chain, original) in [
            (ZSH_ZSHENV, ".zshenv"),
            (ZSH_ZPROFILE, ".zprofile"),
            (ZSH_ZLOGIN, ".zlogin"),
            (ZSH_ZSHRC, ".zshrc"),
        ] {
            assert!(
                chain.contains(&format!("${{DROPTERM_ZDOTDIR:-$HOME}}/{original}")),
                "the {original} chain sources its original"
            );
        }
        assert!(ZSH_ZSHRC.contains("precmd_functions=(__dropterm_precmd $precmd_functions)"));
        assert!(ZSH_ZSHRC.contains("preexec_functions=(__dropterm_preexec $preexec_functions)"));
    }

    #[test]
    fn the_cwd_report_escapes_the_bytes_a_url_must_not_carry() {
        // The consumer percent-decodes (`ReportedCwd::parse`), so a
        // literal `%` or space in the path would mis-decode or
        // mangle the URL: every shell escapes both before the
        // report, and the decode round-trips.
        assert!(BASH_RCFILE.contains("${PWD//[%]/%25}"));
        assert!(BASH_RCFILE.contains("${__dropterm_path//[ ]/%20}"));
        assert!(ZSH_ZSHRC.contains("${PWD//[%]/%25}"));
        assert!(ZSH_ZSHRC.contains("${__dropterm_path//[ ]/%20}"));
        assert!(FISH_EMITTER.contains("string replace --all -- '%' '%25'"));
        assert!(FISH_EMITTER.contains("string replace --all -- ' ' '%20'"));
    }

    // --- the injection decision (SI-6) ---

    use crate::core::spawn::{SpawnCommand, SpawnParts};
    use std::collections::HashMap;

    fn parts(program: &str, trailing: &[&str]) -> SpawnParts {
        SpawnParts {
            program: program.to_owned(),
            trailing: trailing.iter().map(|s| (*s).to_owned()).collect(),
            profile_id: None,
            env: HashMap::new(),
            wrapped: false,
        }
    }

    fn profile_parts(program: &str, command: &str) -> SpawnParts {
        SpawnParts {
            trailing: vec!["-c".to_owned(), format!("{command}; exec {program}")],
            profile_id: Some("named".to_owned()),
            wrapped: true,
            ..parts(program, &[])
        }
    }

    fn shell_command(shell: &str) -> SpawnCommand {
        SpawnCommand::Shell(shell.to_owned())
    }

    /// The original ZDOTDIR the spawn preserves — the same
    /// resolution the decision reads (the process's ZDOTDIR, else
    /// HOME), mirrored so the pin and the code cannot drift.
    fn preserved_zdotdir() -> String {
        std::env::var("ZDOTDIR")
            .or_else(|_| std::env::var("HOME"))
            .expect("a ZDOTDIR or HOME in the test environment")
    }

    #[test]
    fn bash_gains_the_rcfile_wrapper_with_the_config_args_preserved() {
        // The wrapper rides at the head of the trailing arguments,
        // the config's own args standing behind it — `--login`
        // composes.
        let seat = seat_dir("decide-bash");
        let verdict = decide_against_seat(
            &shell_command("/bin/bash"),
            &parts("/bin/bash", &["--login"]),
            &seat,
        );
        match verdict {
            Injection::Injected(parts) => {
                assert_eq!(parts.program, "/bin/bash");
                assert_eq!(
                    parts.trailing,
                    vec![
                        "--rcfile".to_owned(),
                        seat.join("dropterm.bash").display().to_string(),
                        "--login".to_owned(),
                    ]
                );
            }
            Injection::Skipped(_) => panic!("a bash spawn integrates"),
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn zsh_gains_the_zdotdir_bootstrap_with_the_original_preserved() {
        // The argv stands untouched; the env carries the bootstrap
        // ZDOTDIR and the original the chain sources from.
        let seat = seat_dir("decide-zsh");
        let verdict = decide_against_seat(&shell_command("zsh"), &parts("zsh", &[]), &seat);
        match verdict {
            Injection::Injected(parts) => {
                assert_eq!(parts.trailing, Vec::<String>::new());
                assert_eq!(
                    parts.env.get("ZDOTDIR").map(String::as_str),
                    Some(seat.join("zsh").display().to_string().as_str())
                );
                assert_eq!(
                    parts.env.get("DROPTERM_ZDOTDIR").map(String::as_str),
                    Some(preserved_zdotdir().as_str())
                );
            }
            Injection::Skipped(_) => panic!("a zsh spawn integrates"),
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn fish_gains_the_init_flag_with_the_config_args_preserved() {
        // fish's own `-C` init command sources the emitter after
        // fish's config has run; the config's own args stand behind
        // the flag.
        let seat = seat_dir("decide-fish");
        let verdict = decide_against_seat(
            &shell_command("/usr/bin/fish"),
            &parts("/usr/bin/fish", &["--private"]),
            &seat,
        );
        match verdict {
            Injection::Injected(parts) => {
                assert_eq!(
                    parts.trailing,
                    vec![
                        "-C".to_owned(),
                        format!("source {}", seat.join("dropterm.fish").display()),
                        "--private".to_owned(),
                    ]
                );
            }
            Injection::Skipped(_) => panic!("a fish spawn integrates"),
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn powershell_integrates_under_its_four_names() {
        // Spawn truth by file name: the four PowerShell names — bare
        // or `.exe`, a full path included — integrate, the plain
        // shape's verdict and nothing more.
        let seat = seat_dir("decide-powershell-names");
        for program in [
            "pwsh",
            "pwsh.exe",
            "powershell",
            "powershell.exe",
            "/opt/pwsh/pwsh.exe",
        ] {
            match decide_against_seat(&shell_command(program), &parts(program, &[]), &seat) {
                Injection::Injected(_) => {}
                Injection::Skipped(reason) => panic!("{program} must integrate, got {reason:?}"),
            }
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn the_powershell_launch_words_are_raw() {
        // The PTY's escaper owns the quoting on Windows; the launch
        // owns none of its own — the words are P41's, raw, in order:
        // the flags, then the dot-source word with its single quotes
        // and its space, unquoted here.
        let seat = seat_dir("launch-words");
        let verdict =
            decide_against_seat(&shell_command("pwsh.exe"), &parts("pwsh.exe", &[]), &seat);
        match verdict {
            Injection::Injected(integrated) => {
                assert_eq!(integrated.program, "pwsh.exe");
                assert_eq!(
                    integrated.trailing,
                    vec![
                        "-NoLogo".to_owned(),
                        "-NoExit".to_owned(),
                        "-Command".to_owned(),
                        format!(". '{}'", seat.join("dropterm.ps1").display()),
                    ]
                );
            }
            Injection::Skipped(_) => panic!("a plain PowerShell spawn integrates"),
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn a_powershell_flag_conflict_suppresses_the_injection() {
        // Never fight the user's own PowerShell choice: their
        // `-NoProfile`, their `-Command` bare or joined to its value
        // with a colon, their `-c` — the spawn stays byte-for-byte.
        let seat = seat_dir("decide-powershell-conflict");
        for trailing in [
            &["-NoProfile"][..],
            &["-Command", "Get-Date"][..],
            &["-c", "Get-Date"][..],
            &["-Command:Get-Date"][..],
        ] {
            let conflict = parts("pwsh.exe", trailing);
            match decide_against_seat(&shell_command("pwsh.exe"), &conflict, &seat) {
                Injection::Skipped(reason) => {
                    assert_eq!(reason, SkipReason::UserFlagConflict, "{trailing:?}");
                }
                Injection::Injected(_) => panic!("{trailing:?} must suppress"),
            }
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn unsupported_shells_and_programs_spawn_untouched() {
        // Spawn truth, never a heuristic: sh (the default fallback),
        // nu, bash.exe, cmd.exe, and any program a `--cmd` resolves
        // to stay byte-for-byte — the same parts back, the skip
        // naming why.
        let seat = seat_dir("decide-unsupported");
        for program in ["/bin/sh", "sh", "nu", "bash.exe", "cmd.exe", "htop"] {
            let original = parts(program, &["--login"]);
            match decide_against_seat(&shell_command(program), &original, &seat) {
                Injection::Skipped(reason) => {
                    assert_eq!(reason, SkipReason::UnsupportedShell, "{program}");
                }
                Injection::Injected(_) => panic!("{program} must not integrate"),
            }
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn a_cmd_spawn_never_integrates_whatever_it_resolves_to() {
        // The CommandLine arm's own rule reads across: a line
        // carries its own arguments and never inherits — not even a
        // `--cmd bash` or a `--cmd pwsh.exe` gets decorated.
        let seat = seat_dir("decide-cmd");
        for line in ["htop", "bash", "pwsh.exe"] {
            let original = parts("/bin/bash", &[]);
            match decide_against_seat(
                &SpawnCommand::CommandLine(line.to_owned()),
                &original,
                &seat,
            ) {
                Injection::Skipped(reason) => {
                    assert_eq!(reason, SkipReason::CommandSpawn, "{line}");
                }
                Injection::Injected(_) => panic!("--cmd {line} must not integrate"),
            }
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn a_user_flag_conflict_suppresses_the_injection() {
        // Never fight the user's own file choice: their `--rcfile`,
        // their fish init flag, their profile env's ZDOTDIR — the
        // spawn stays byte-for-byte.
        let seat = seat_dir("decide-conflict");
        let bash_conflict = parts("/bin/bash", &["--rcfile", "/my/own/rc"]);
        match decide_against_seat(&shell_command("/bin/bash"), &bash_conflict, &seat) {
            Injection::Skipped(reason) => assert_eq!(reason, SkipReason::UserFlagConflict),
            Injection::Injected(_) => panic!("a user --rcfile must suppress"),
        }
        let fish_conflict = parts("fish", &["--init-command=source /my/own.fish"]);
        match decide_against_seat(&shell_command("fish"), &fish_conflict, &seat) {
            Injection::Skipped(reason) => assert_eq!(reason, SkipReason::UserFlagConflict),
            Injection::Injected(_) => panic!("a user fish init flag must suppress"),
        }
        let mut zsh_env = HashMap::new();
        zsh_env.insert("ZDOTDIR".to_owned(), "/my/own/zdotdir".to_owned());
        let zsh_conflict = SpawnParts {
            env: zsh_env,
            ..parts("zsh", &[])
        };
        match decide_against_seat(&shell_command("zsh"), &zsh_conflict, &seat) {
            Injection::Skipped(reason) => assert_eq!(reason, SkipReason::UserFlagConflict),
            Injection::Injected(_) => panic!("a user ZDOTDIR must suppress"),
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn a_profile_spawn_integrates_the_interactive_tail_only() {
        // The command-then-shell wrap's exec line becomes the
        // integrated spawn; the preamble phase emits nothing — no
        // rcfile flag on the outer shell, the ZDOTDIR env riding
        // for the tail alone to read, the fish flag on the exec
        // line.
        let seat = seat_dir("decide-profile");
        let profile = SpawnCommand::Profile {
            name: "watch".to_owned(),
            command: "htop".to_owned(),
            cwd: None,
            env: None,
        };

        match decide_against_seat(&profile, &profile_parts("/bin/bash", "htop"), &seat) {
            Injection::Injected(parts) => {
                assert_eq!(parts.trailing[0], "-c");
                assert_eq!(
                    parts.trailing[1],
                    format!(
                        "htop; exec /bin/bash --rcfile {}",
                        seat.join("dropterm.bash").display()
                    )
                );
            }
            Injection::Skipped(_) => panic!("a bash-tailed profile integrates"),
        }

        match decide_against_seat(&profile, &profile_parts("zsh", "htop"), &seat) {
            Injection::Injected(parts) => {
                // The wrap line stands untouched; the env carries
                // the bootstrap for the exec'd tail.
                assert_eq!(parts.trailing[1], "htop; exec zsh");
                assert_eq!(
                    parts.env.get("ZDOTDIR").map(String::as_str),
                    Some(seat.join("zsh").display().to_string().as_str())
                );
            }
            Injection::Skipped(_) => panic!("a zsh-tailed profile integrates"),
        }

        match decide_against_seat(&profile, &profile_parts("fish", "htop"), &seat) {
            Injection::Injected(parts) => {
                assert_eq!(
                    parts.trailing[1],
                    format!(
                        "htop; exec fish -C 'source {}'",
                        seat.join("dropterm.fish").display()
                    )
                );
            }
            Injection::Skipped(_) => panic!("a fish-tailed profile integrates"),
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn a_powershell_profile_integrates_its_tail_with_the_dot_source_in_front() {
        // The wrap the profile spawn builds is the shape rewritten
        // (windows-powershell, P43): the add-on's dot-source rides in
        // front of the command inside the wrap's own `-Command` word,
        // pre-quoted; the preamble phase emits nothing.
        let seat = seat_dir("decide-powershell-profile");
        let profile = SpawnCommand::Profile {
            name: "watch".to_owned(),
            command: "htop".to_owned(),
            cwd: None,
            env: None,
        };
        let wrapped = SpawnParts {
            trailing: vec![
                "-NoExit".to_owned(),
                "-Command".to_owned(),
                "htop".to_owned(),
            ],
            profile_id: Some("named".to_owned()),
            wrapped: true,
            ..parts("pwsh.exe", &[])
        };
        match decide_against_seat(&profile, &wrapped, &seat) {
            Injection::Injected(integrated) => {
                assert_eq!(
                    integrated.trailing,
                    vec![
                        "-NoExit".to_owned(),
                        "-Command".to_owned(),
                        format!(". '{}'; htop", seat.join("dropterm.ps1").display()),
                    ]
                );
            }
            Injection::Skipped(reason) => {
                panic!("a PowerShell profile integrates, got {reason:?}")
            }
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn a_cmd_profile_stays_untouched() {
        // cmd takes its `/K` wrap in spawn_parts and never
        // integrates: its basename matches no `Shell`, the spawn
        // stays byte-for-byte.
        let seat = seat_dir("decide-cmd-profile");
        let profile = SpawnCommand::Profile {
            name: "watch".to_owned(),
            command: "dir".to_owned(),
            cwd: None,
            env: None,
        };
        let wrapped = SpawnParts {
            trailing: vec!["/K".to_owned(), "dir".to_owned()],
            profile_id: Some("named".to_owned()),
            wrapped: true,
            ..parts("cmd.exe", &[])
        };
        match decide_against_seat(&profile, &wrapped, &seat) {
            Injection::Skipped(reason) => assert_eq!(reason, SkipReason::UnsupportedShell),
            Injection::Injected(_) => panic!("cmd never integrates"),
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn a_direct_shell_profile_integrates_directly_and_keeps_its_identity() {
        let seat = seat_dir("decide-direct-profile");
        let bash_cmd = SpawnCommand::Profile {
            name: "Sandbox".to_owned(),
            command: "/usr/bin/bash".to_owned(),
            cwd: None,
            env: None,
        };
        let direct_bash = SpawnParts {
            profile_id: Some("Sandbox".to_owned()),
            ..parts("/usr/bin/bash", &["--login"])
        };
        match decide_against_seat(&bash_cmd, &direct_bash, &seat) {
            Injection::Injected(parts) => {
                assert_eq!(parts.program, "/usr/bin/bash");
                assert_eq!(parts.profile_id.as_deref(), Some("Sandbox"));
                assert!(!parts.wrapped);
                assert_eq!(
                    parts.trailing,
                    vec![
                        "--rcfile".to_owned(),
                        seat.join("dropterm.bash").display().to_string(),
                        "--login".to_owned(),
                    ]
                );
            }
            Injection::Skipped(reason) => panic!("direct bash profile integrates, got {reason:?}"),
        }

        let direct_pwsh = SpawnParts {
            profile_id: Some("PS".to_owned()),
            ..parts("pwsh.exe", &[])
        };
        match decide_against_seat(&bash_cmd, &direct_pwsh, &seat) {
            Injection::Injected(parts) => {
                assert_eq!(parts.profile_id.as_deref(), Some("PS"));
                assert_eq!(
                    parts.trailing,
                    vec![
                        "-NoLogo".to_owned(),
                        "-NoExit".to_owned(),
                        "-Command".to_owned(),
                        format!(". '{}'", seat.join("dropterm.ps1").display()),
                    ]
                );
            }
            Injection::Skipped(reason) => panic!("direct pwsh profile integrates, got {reason:?}"),
        }

        let direct_pwsh_conflict = SpawnParts {
            profile_id: Some("PS".to_owned()),
            ..parts("pwsh.exe", &["-NoProfile"])
        };
        assert_eq!(
            decide_against_seat(&bash_cmd, &direct_pwsh_conflict, &seat),
            Injection::Skipped(SkipReason::UserFlagConflict)
        );
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn a_degraded_profile_line_integrates_as_a_plain_shell() {
        // The blank-line degradation lands on the plain shell with
        // no id — the wrap is gone, so the plain shape integrates
        // (basename rules, argv), never a tail rewrite.
        let seat = seat_dir("decide-degraded");
        match decide_against_seat(
            &SpawnCommand::Profile {
                name: "broken".to_owned(),
                command: "   ".to_owned(),
                cwd: None,
                env: None,
            },
            &parts("/bin/bash", &[]),
            &seat,
        ) {
            Injection::Injected(parts) => {
                assert_eq!(parts.trailing.len(), 2, "the plain rcfile shape");
                assert_eq!(parts.trailing[0], "--rcfile");
            }
            Injection::Skipped(_) => panic!("a degraded profile line still integrates its shell"),
        }
        let _ = std::fs::remove_dir_all(&seat);
    }

    #[test]
    fn the_kill_switch_skips_whole_before_any_seat_work() {
        // The off-switch `decide` pin: the switch is consulted before
        // materialization, so an off switch never writes a byte — and
        // answers Skipped(KillSwitch) with no seat to read.
        match decide(&shell_command("/bin/bash"), &parts("/bin/bash", &[]), false) {
            Injection::Skipped(reason) => assert_eq!(reason, SkipReason::KillSwitch),
            Injection::Injected(_) => panic!("the kill switch skips whole"),
        }
    }

    #[test]
    fn decide_skips_injection_under_a_profile_with_the_override_off() {
        // The switch `decide` consults is the caller's resolved one: a
        // profile that turns the integration off is the whole skip
        // under a global on, before any seat work.
        let unintegrated: crate::core::profile::Profile =
            ron::from_str(r#"(name: "ssh", command: "ssh web", shell_integration: Some(false))"#)
                .expect("profile loads");
        assert_eq!(
            decide(
                &shell_command("/bin/bash"),
                &parts("/bin/bash", &[]),
                crate::core::profile::effective_shell_integration(Some(&unintegrated), true),
            ),
            Injection::Skipped(SkipReason::KillSwitch)
        );
    }

    // --- the WSL arm of the decision (windows-wsl, P61-P64) ---

    /// A WSL value the spawn resolved to: the distribution its `-d`
    /// pair named, plus the user's own words.
    fn wsl_value(distro: Option<&str>, args: &[&str]) -> WslShell {
        WslShell {
            distro: distro.map(str::to_owned),
            args: args.iter().map(|word| (*word).to_owned()).collect(),
        }
    }

    /// Facts as the distribution answered them, the seat in its
    /// `/mnt` form given — never a real `wsl.exe`.
    fn facts_with(inner: InnerShell, seat_in_distro: &str) -> WslFacts {
        WslFacts {
            inner,
            seat_in_distro: seat_in_distro.to_owned(),
            zdotdir: "/home/u".to_owned(),
        }
    }

    fn facts_for(inner: InnerShell) -> WslFacts {
        facts_with(inner, "/mnt/c/seat")
    }

    /// The table's common input: a `wsl.exe -d Ubuntu` spawn, a
    /// materialized seat, the distribution's facts given.
    fn arm(inner: InnerShell, trailing: &[&str], cwd: Option<&str>) -> Decision {
        wsl_arm(
            &shell_command("wsl.exe"),
            &parts("wsl.exe", trailing),
            Some(Path::new("/mock/seat")),
            &wsl_value(Some("Ubuntu"), &[]),
            Some(&facts_for(inner)),
            cwd.map(Path::new),
        )
    }

    fn assert_injected(verdict: &Decision, what: &str) {
        match verdict.injection {
            Injection::Injected(_) => {}
            Injection::Skipped(reason) => panic!("{what} integrates, got {reason:?}"),
        }
    }

    #[test]
    fn wsl_arm_injects_the_bash_addon_with_the_folder_on_cd() {
        let verdict = arm(InnerShell::Bash, &["-d", "Ubuntu"], Some("/tmp"));
        assert_injected(&verdict, "bash inside Ubuntu");
        assert_eq!(verdict.parts.program, "wsl.exe");
        assert_eq!(
            verdict.parts.trailing,
            [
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
        assert_eq!(verdict.cwd, None, "the folder rides the line, not the PTY");
    }

    #[test]
    fn wsl_arm_injects_the_bash_addon_without_a_folder() {
        let verdict = arm(InnerShell::Bash, &["-d", "Ubuntu"], None);
        assert_injected(&verdict, "bash inside Ubuntu");
        assert_eq!(
            verdict.parts.trailing,
            [
                "-d",
                "Ubuntu",
                "--exec",
                "bash",
                "--rcfile",
                "/mnt/c/seat/dropterm.bash",
            ]
        );
    }

    #[test]
    fn wsl_arm_injects_the_zsh_addon_with_the_zdotdir_word() {
        let verdict = arm(InnerShell::Zsh, &["-d", "Ubuntu"], Some("/tmp"));
        assert_injected(&verdict, "zsh inside Ubuntu");
        assert_eq!(
            verdict.parts.trailing,
            [
                "-d",
                "Ubuntu",
                "--cd",
                "/tmp",
                "--exec",
                "env",
                "ZDOTDIR=/mnt/c/seat/zsh",
                "DROPTERM_ZDOTDIR=/home/u",
                "zsh",
            ]
        );
    }

    #[test]
    fn wsl_arm_injects_the_fish_addon_without_a_folder() {
        let verdict = arm(InnerShell::Fish, &["-d", "Ubuntu"], None);
        assert_injected(&verdict, "fish inside Ubuntu");
        assert_eq!(
            verdict.parts.trailing,
            [
                "-d",
                "Ubuntu",
                "--exec",
                "fish",
                "-C",
                "source /mnt/c/seat/dropterm.fish",
            ]
        );
    }

    #[test]
    fn wsl_arm_spawns_another_inner_shell_bare_with_the_folder_on_cd() {
        let verdict = arm(InnerShell::Other, &["-d", "Ubuntu"], Some("/tmp"));
        match verdict.injection {
            Injection::Skipped(SkipReason::UnsupportedShell) => {}
            other => panic!("a shell off the three spawns bare, got {other:?}"),
        }
        assert_eq!(verdict.parts.trailing, ["-d", "Ubuntu", "--cd", "/tmp"]);
        assert_eq!(verdict.cwd, None);
    }

    #[test]
    fn wsl_arm_spawns_bare_when_the_facts_miss_the_deadline() {
        let verdict = wsl_arm(
            &shell_command("wsl.exe"),
            &parts("wsl.exe", &["-d", "Ubuntu"]),
            Some(Path::new("/mock/seat")),
            &wsl_value(Some("Ubuntu"), &[]),
            None,
            Some(Path::new("/tmp")),
        );
        match verdict.injection {
            Injection::Skipped(SkipReason::Unanswered) => {}
            other => panic!("no facts in time spawns bare, got {other:?}"),
        }
        assert_eq!(verdict.parts.trailing, ["-d", "Ubuntu", "--cd", "/tmp"]);
        assert_eq!(verdict.cwd, None);
    }

    #[test]
    fn wsl_arm_spawns_bare_when_the_seat_does_not_stand() {
        let verdict = wsl_arm(
            &shell_command("wsl.exe"),
            &parts("wsl.exe", &["-d", "Ubuntu"]),
            None,
            &wsl_value(Some("Ubuntu"), &[]),
            Some(&facts_for(InnerShell::Bash)),
            Some(Path::new("/tmp")),
        );
        match verdict.injection {
            Injection::Skipped(SkipReason::Unmaterialized) => {}
            other => panic!("no seat spawns bare, got {other:?}"),
        }
        assert_eq!(verdict.parts.trailing, ["-d", "Ubuntu", "--cd", "/tmp"]);
        assert_eq!(verdict.cwd, None);
    }

    #[test]
    fn wsl_arm_spawns_bare_on_a_second_pair() {
        // The spawn's own words carry a second `-d` pair: never
        // fought, the bare line, the user's words riding verbatim.
        let verdict = wsl_arm(
            &shell_command("wsl.exe"),
            &parts("wsl.exe", &["-d", "Ubuntu", "-d", "Debian"]),
            Some(Path::new("/mock/seat")),
            &wsl_value(Some("Ubuntu"), &["-d", "Debian"]),
            Some(&facts_for(InnerShell::Bash)),
            Some(Path::new("/tmp")),
        );
        match verdict.injection {
            Injection::Skipped(SkipReason::UserFlagConflict) => {}
            other => panic!("a second pair spawns bare, got {other:?}"),
        }
        assert_eq!(
            verdict.parts.trailing,
            ["-d", "Ubuntu", "--cd", "/tmp", "-d", "Debian"]
        );
        assert_eq!(verdict.cwd, None);
    }

    #[test]
    fn wsl_arm_spawns_bare_on_a_consumed_flag_too() {
        // `--exec` in the user's own words: the same bare line.
        let verdict = wsl_arm(
            &shell_command("wsl.exe"),
            &parts("wsl.exe", &["-d", "Ubuntu", "--exec", "bash"]),
            Some(Path::new("/mock/seat")),
            &wsl_value(Some("Ubuntu"), &["--exec", "bash"]),
            Some(&facts_for(InnerShell::Bash)),
            Some(Path::new("/tmp")),
        );
        match verdict.injection {
            Injection::Skipped(SkipReason::UserFlagConflict) => {}
            other => panic!("a consumed flag spawns bare, got {other:?}"),
        }
        assert_eq!(
            verdict.parts.trailing,
            ["-d", "Ubuntu", "--cd", "/tmp", "--exec", "bash"]
        );
        assert_eq!(verdict.cwd, None);
    }

    #[test]
    fn wsl_arm_spawns_a_command_line_bare() {
        // A `--cmd` line carries its own arguments and never
        // inherits — the bare line, the words riding.
        let verdict = wsl_arm(
            &SpawnCommand::CommandLine("wsl.exe -d Ubuntu -- bash".to_owned()),
            &parts("wsl.exe", &["-d", "Ubuntu", "--", "bash"]),
            Some(Path::new("/mock/seat")),
            &wsl_value(Some("Ubuntu"), &["--", "bash"]),
            Some(&facts_for(InnerShell::Bash)),
            Some(Path::new("/tmp")),
        );
        match verdict.injection {
            Injection::Skipped(SkipReason::CommandSpawn) => {}
            other => panic!("a --cmd spawn never integrates, got {other:?}"),
        }
        assert_eq!(
            verdict.parts.trailing,
            ["-d", "Ubuntu", "--cd", "/tmp", "--", "bash"]
        );
        assert_eq!(verdict.cwd, None);
    }

    #[test]
    fn a_users_cd_stands_and_no_second_one_is_added() {
        // The spawn's own words carry the folder choice: it rides
        // verbatim after the add-on, and the tab's folder is then
        // not passed.
        let verdict = wsl_arm(
            &shell_command("wsl.exe"),
            &parts("wsl.exe", &["-d", "Ubuntu", "--cd", "/opt"]),
            Some(Path::new("/mock/seat")),
            &wsl_value(Some("Ubuntu"), &["--cd", "/opt"]),
            Some(&facts_for(InnerShell::Bash)),
            Some(Path::new("/tmp")),
        );
        assert_injected(&verdict, "bash with the user's own --cd");
        assert_eq!(
            verdict.parts.trailing,
            [
                "-d",
                "Ubuntu",
                "--exec",
                "bash",
                "--rcfile",
                "/mnt/c/seat/dropterm.bash",
                "--cd",
                "/opt",
            ]
        );
        assert_eq!(verdict.cwd, None);
    }

    #[test]
    fn a_name_and_a_seat_with_a_space_stay_one_word_each() {
        // The quoting is the carried PTY escaper's, and nobody
        // else's (windows-powershell task 3): the words stand raw,
        // one word per value, no quote characters anywhere.
        let verdict = wsl_arm(
            &shell_command("wsl.exe"),
            &parts("wsl.exe", &["-d", "Debian 12"]),
            Some(Path::new("/mock/seat")),
            &wsl_value(Some("Debian 12"), &[]),
            Some(&facts_with(
                InnerShell::Bash,
                "/mnt/c/Users/John Smith/seat",
            )),
            Some(Path::new("/tmp")),
        );
        assert_injected(&verdict, "bash inside Debian 12");
        for word in &verdict.parts.trailing {
            assert!(
                !word.contains('"'),
                "{word:?} is not the escaper's business"
            );
        }
        assert_eq!(
            verdict.parts.trailing,
            [
                "-d",
                "Debian 12",
                "--cd",
                "/tmp",
                "--exec",
                "bash",
                "--rcfile",
                "/mnt/c/Users/John Smith/seat/dropterm.bash",
            ]
        );
    }

    #[test]
    fn the_kill_switch_spawns_the_bare_line_with_the_folder_on_cd() {
        // The switch is the WSL arm's first row, before any seat
        // work and any read: even switched off, the folder keeps
        // working, on the bare line's `--cd`, and the PTY gets no
        // working directory.
        let config = DropTermConfig {
            shell_integration: false,
            ..DropTermConfig::default()
        };
        let verdict = decide_in(
            &shell_command("wsl.exe"),
            &parts("wsl.exe", &["-d", "Ubuntu"]),
            &config,
            Some(PathBuf::from("/tmp")),
        );
        match verdict.injection {
            Injection::Skipped(SkipReason::KillSwitch) => {}
            other => panic!("the switch answers KillSwitch, got {other:?}"),
        }
        assert_eq!(verdict.parts.program, "wsl.exe");
        assert_eq!(verdict.parts.trailing, ["-d", "Ubuntu", "--cd", "/tmp"]);
        assert_eq!(verdict.cwd, None);
    }
}
