// SPDX-License-Identifier: GPL-3.0-only

//! The pure spawn resolution: what a new tab runs and where, resolved
//! from the config and a profile list with no toolkit anywhere. The
//! rules here — the command-then-shell wrap (ruling 2026-10-12), the
//! unrunnable-program degradations, the cwd-mode compositions — are
//! the one implementation both frontends spawn through. (Moved from
//! the libcosmic frontend's app/spawn.rs by gpui-parity's py-5: the
//! GPUI frontend needed the same resolution and the rules are
//! frontend-free by construction; the libcosmic module is a re-export
//! front over this one.)

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::core::config::{DropTermConfig, NewTabCwd, program_is_runnable};
use crate::core::profile;
use crate::core::tabs;
use crate::core::wsl;

/// What a new tab runs: the user's shell — config-resolved or per-tab
/// recorded — paired with the config's shell arguments, an explicit
/// whitespace-split command line whose exit closes the tab and whose
/// tabs are session-transient, or a profile: a named preset resolved
/// before spawn so the tab can record the id it launched under.
/// Profile tabs persist in the session and re-resolve by id at
/// restore; that is the explicit opt-in a raw `--cmd` tab
/// deliberately is not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnCommand {
    Shell(String),
    CommandLine(String),
    /// The resolved preset: the id (recorded on the tab, saved by the
    /// session) plus the command line, cwd, and env map the id
    /// resolves to at spawn time. Handed to the frontend's spawn
    /// already resolved — spawn applies a profile, it never looks one
    /// up.
    Profile {
        name: String,
        command: String,
        cwd: Option<PathBuf>,
        env: Option<BTreeMap<String, String>>,
    },
}

/// Resolves the effective default for a plain new tab (ruling 1): a
/// set, existing `default_profile` becomes the full profile spawn —
/// id recorded, session-persisted — while an unset or dangling one
/// keeps the plain shell (the module-1 seam's contract: the load
/// never rewrites the config, and nothing chains onto another
/// profile). The plain-spawn sites — the new-tab keybind, a bare
/// remote `new-tab`, and the never-empty startup/respawn — all route
/// through here; `duplicate-tab` and every explicit CLI flag do not.
pub fn default_spawn_command(config: &DropTermConfig) -> SpawnCommand {
    match profile::effective_default(&config.profiles, config.default_profile.as_deref()) {
        Some(profile) => SpawnCommand::Profile {
            name: profile.name.clone(),
            command: profile.command.clone(),
            cwd: profile.cwd.clone(),
            env: profile.env.clone(),
        },
        None => SpawnCommand::Shell(config.resolved_shell()),
    }
}

/// Resolves a menu profile pick — the submenu's index into the
/// config's profile list — into the spawn it runs: the Profile arm
/// with the preset's stored cwd (the call site composes the live
/// filter and inheritance on top). `None` when the index is stale, a
/// config edited while the menu was open: the caller warns and no-ops.
pub fn profile_pick(config: &DropTermConfig, index: usize) -> Option<SpawnCommand> {
    config
        .profiles
        .get(index)
        .map(|profile| SpawnCommand::Profile {
            name: profile.name.clone(),
            command: profile.command.clone(),
            cwd: profile.cwd.clone(),
            env: profile.env.clone(),
        })
}

/// The live-directory filter a configured cwd passes at spawn: dead →
/// warn and `None` — the `--cwd` degradation, never an error surface —
/// so the next leg of the composition applies instead. `what` names
/// the owning key in the warning (`"profile ssh"`, `default_cwd`).
pub fn live_dir(what: &str, cwd: Option<&PathBuf>) -> Option<PathBuf> {
    cwd.cloned().filter(|dir| {
        let live = dir.is_dir();
        if !live {
            log::warn!("ignoring {what} cwd {}: not a directory", dir.display());
        }
        live
    })
}

/// The preset-cwd case of [`live_dir`] — the profile spawn sites'
/// spelling of the shared warn-and-degrade rule.
pub fn live_preset_cwd(name: &str, cwd: Option<&PathBuf>) -> Option<PathBuf> {
    live_dir(&format!("profile {name}"), cwd)
}

/// The plain-arm cwd composition the plain spawn sites share — the
/// new-tab keybind, the bare remote `new-tab`, and the
/// startup/respawn fresh tab: [`tabs::resolve_plain_spawn_cwd`] over
/// the live-checked `default_cwd`. The check runs only when the leg
/// is actually consulted — `Inherit` never reads the key (a dead
/// default cannot warn from a mode that ignores it), and an explicit
/// request wins in both modes before the default leg matters (an
/// overridden spawn never warns about a key it did not use). Profile
/// spawns never route here: a set, existing `default_profile` still
/// owns the cwd outright (ruling 4).
pub fn plain_spawn_cwd(
    config: &DropTermConfig,
    explicit: Option<PathBuf>,
    inherited: Option<PathBuf>,
) -> Option<PathBuf> {
    match (config.new_tab_cwd, explicit.as_ref()) {
        (NewTabCwd::Inherit, _) | (NewTabCwd::Default, Some(_)) => {
            tabs::resolve_plain_spawn_cwd(config.new_tab_cwd, explicit, inherited, None)
        }
        (NewTabCwd::Default, None) => tabs::resolve_plain_spawn_cwd(
            NewTabCwd::Default,
            None,
            inherited,
            live_dir("default_cwd", config.default_cwd.as_ref()),
        ),
    }
}

/// The pty env a profile spawn applies: the preset's map in the pty
/// options' env shape, or empty when the preset carries none. Called
/// only from the runnable-preset branch of the Profile arm below —
/// the degraded blank-command-line branch records no `profile_id` and
/// applies no profile env either: a degraded tab must not carry half
/// a profile's identity. The merge over the inherited environment is
/// the pty builder's own (each entry applied with `Command::env` at
/// exec).
fn preset_env(map: Option<&BTreeMap<String, String>>) -> HashMap<String, String> {
    map.map(|entries| {
        entries
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    })
    .unwrap_or_default()
}

/// What a spawn actually runs once its command resolves: the program
/// the pty execs, the trailing arguments handed to it, the profile
/// identity the spawn carries — id and env only ever together, and
/// only when the preset's command line actually runs — and whether
/// the command is wrapped in `DropTerm`'s command-then-shell preamble.
#[derive(Debug, PartialEq, Eq)]
pub struct SpawnParts {
    pub program: String,
    pub trailing: Vec<String>,
    pub profile_id: Option<String>,
    pub env: HashMap<String, String>,
    /// True when the spawn wraps a profile's command line inside
    /// `DropTerm`'s command-then-shell preamble (`<shell> -c "<cmd>; exec <shell>"`,
    /// PowerShell `-NoExit -Command <cmd>`, or `cmd /K <cmd>`), so shell
    /// integration rewrites the tail rather than the direct shell invocation.
    pub wrapped: bool,
}

/// Whether `program`'s basename names a known interactive shell.
pub fn is_known_shell(program: &str) -> bool {
    let Some(name) = Path::new(program).file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    matches!(
        name.to_ascii_lowercase().as_str(),
        "bash"
            | "zsh"
            | "fish"
            | "sh"
            | "dash"
            | "ksh"
            | "csh"
            | "tcsh"
            | "mksh"
            | "ash"
            | "rbash"
            | "nu"
            | "elvish"
            | "ion"
            | "xonsh"
            | "bash.exe"
            | "pwsh"
            | "pwsh.exe"
            | "powershell"
            | "powershell.exe"
            | "cmd"
            | "cmd.exe"
    )
}

/// Shell syntax or quotes that require a shell `-c` parser rather than
/// direct whitespace-split exec.
fn has_shell_syntax(line: &str) -> bool {
    line.chars().any(|c| {
        matches!(
            c,
            ';' | '|' | '&' | '<' | '>' | '`' | '$' | '(' | ')' | '\'' | '"' | '\n' | '\r'
        )
    })
}

/// Whether `(program, trailing)` launches an interactive shell directly
/// rather than executing a command/script and exiting.
fn is_interactive_shell_invocation(program: &str, trailing: &[String]) -> bool {
    let Some(name) = Path::new(program).file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "pwsh" | "pwsh.exe" | "powershell" | "powershell.exe" => trailing.iter().all(|arg| {
            if !arg.starts_with('-') {
                return false;
            }
            let flag = arg.to_ascii_lowercase();
            let head = flag.split_once(':').map_or(flag.as_str(), |(name, _)| name);
            !matches!(
                head,
                "-c" | "-command"
                    | "-f"
                    | "-file"
                    | "-e"
                    | "-ec"
                    | "-encodedcommand"
                    | "-noninteractive"
                    | "-noni"
            )
        }),
        "cmd" | "cmd.exe" => trailing.is_empty(),
        "bash" | "zsh" | "fish" | "sh" | "dash" | "ksh" | "csh" | "tcsh" | "mksh" | "ash"
        | "rbash" | "nu" | "elvish" | "ion" | "xonsh" | "bash.exe" => {
            let mut expect_value = false;
            for arg in trailing {
                if expect_value {
                    expect_value = false;
                    continue;
                }
                if arg == "--" || arg == "-" || !arg.starts_with('-') {
                    return false;
                }
                if arg == "-c" || arg == "--command" || arg == "-s" || arg.starts_with("--command=")
                {
                    return false;
                }
                if arg == "--rcfile" || arg == "--init-file" || arg == "--init-command" {
                    expect_value = true;
                } else if !arg.starts_with("--") {
                    if lower == "fish" && arg == "-C" {
                        expect_value = true;
                    } else if arg[1..].chars().any(|c| matches!(c, 'c' | 's')) {
                        return false;
                    }
                }
            }
            !expect_value
        }
        _ => false,
    }
}

/// If `command` is a runnable direct interactive shell invocation (including
/// a kept WSL value), return its direct `(program, trailing)` so a profile
/// runs the shell directly as the PTY child instead of nesting it under
/// `<shell> -c "<command>; exec <shell>"`.
fn direct_shell_parts(command: &str) -> Option<(String, Vec<String>)> {
    if has_shell_syntax(command) {
        return None;
    }
    if let Some((program, distro)) = wsl::split(command) {
        return program_is_runnable(&program).then(|| {
            let trailing = distro
                .map(|name| vec!["-d".to_owned(), name])
                .unwrap_or_default();
            (program, trailing)
        });
    }
    let (program, trailing) = profile::command_line_parts(command)?;
    (is_interactive_shell_invocation(&program, &trailing) && program_is_runnable(&program))
        .then_some((program, trailing))
}

/// Resolves a [`SpawnCommand`] against the config's shell settings —
/// the pure resolution half of every frontend's spawn, extracted so
/// every rule is testable headless. A shell path pairs with the
/// config's shell arguments; an explicit `--cmd` line carries its own
/// trailing arguments and never inherits them: `--cmd htop` must not
/// run `htop --login`. A profile whose command is itself a runnable
/// interactive shell runs directly under the profile's identity so the
/// shell owns the PTY (status chips, cwd tracking, shell integration,
/// and rich input stay live); any other profile command runs as a
/// preamble of the resolved shell with a guaranteed interactive tail
/// (the command-then-shell ruling, 2026-10-12): `sh -c "<line>; exec sh"`,
/// so a command that finishes — `ls`, an unrunnable `a` — leaves the
/// tab alive with its output above the prompt and the profile's whole
/// identity intact (id, env, appearance); an unrunnable program is
/// reported by the shell in-band, never degraded. Only a blank stored
/// line — a hand-edited config — degrades to the plain shell (no id,
/// no env: never half a profile's identity). And a program that
/// cannot exec today — a typo, an uninstall, a hand-edited path, a
/// session-recorded shell the system no longer carries — degrades to
/// the config's plain shell exactly like a blank command line: warn
/// once, spawn a shell tab, never an error surface, never a spawn
/// that fails into a silent no-op.
pub fn spawn_parts(command: &SpawnCommand, config: &DropTermConfig) -> SpawnParts {
    let plain = || {
        let resolved = config.resolved_shell();
        // The split rule (windows-wsl, task 4): a resolved WSL value
        // spawns the loader word, the `-d` pair at the head of the
        // trailing before the config's args — a degradation lands on
        // working words, never the whole value exec'd as one
        // program.
        match crate::core::wsl::split(&resolved) {
            Some((program, distro)) => {
                let mut trailing = distro
                    .map(|name| vec!["-d".to_owned(), name])
                    .unwrap_or_default();
                trailing.extend(config.args.iter().cloned());
                SpawnParts {
                    program,
                    trailing,
                    profile_id: None,
                    env: HashMap::new(),
                    wrapped: false,
                }
            }
            None => SpawnParts {
                program: resolved,
                trailing: config.args.clone(),
                profile_id: None,
                env: HashMap::new(),
                wrapped: false,
            },
        }
    };
    match command {
        // A WSL value kept whole (windows-wsl, task 4): the loader
        // word is the program, the `-d` pair at the head of the
        // trailing before the config's args.
        SpawnCommand::Shell(shell) => match wsl::split(shell) {
            Some((program, distro)) if program_is_runnable(&program) => {
                let mut trailing = distro
                    .map(|name| vec!["-d".to_owned(), name])
                    .unwrap_or_default();
                trailing.extend(config.args.iter().cloned());
                SpawnParts {
                    program,
                    trailing,
                    profile_id: None,
                    env: HashMap::new(),
                    wrapped: false,
                }
            }
            _ if program_is_runnable(shell) => SpawnParts {
                program: shell.clone(),
                ..plain()
            },
            _ => {
                log::warn!("shell {shell:?} cannot run; spawning the configured shell instead");
                plain()
            }
        },
        SpawnCommand::CommandLine(line) => match profile::command_line_parts(line) {
            Some((program, trailing)) if program_is_runnable(&program) => SpawnParts {
                program,
                trailing,
                ..plain()
            },
            // A `--cmd` whose program cannot exec: degrade to the
            // plain shell — something runnable always appears.
            Some((program, ..)) => {
                log::warn!(
                    "command program {program:?} cannot run; \
                     spawning the shell instead"
                );
                plain()
            }
            // Unreachable in practice — the CLI rejects an empty
            // --cmd — but a degraded empty line still spawns the
            // default shell rather than a dying exec of "".
            None => plain(),
        },
        SpawnCommand::Profile {
            name, command, env, ..
        } => {
            // A blank stored line has no preamble to run — a hand-edited
            // config — so it keeps the old degradation: the plain shell,
            // and no id restore would keep re-wrapping a line that isn't
            // there (never half a profile's identity).
            if command.trim().is_empty() {
                log::warn!(
                    "profile {name} stores no runnable command line; \
                     spawning the shell instead"
                );
                return plain();
            }
            // A profile running an interactive shell directly must own the
            // PTY rather than nesting under `<shell> -c "<cmd>; exec <shell>"`:
            // nesting leaves the outer wrapper holding `shell_pid`, which
            // freezes `/proc/<pid>/cwd`, holds `foreground_child_running` true
            // forever, and skips shell integration on the real shell.
            if let Some((program, trailing)) = direct_shell_parts(command) {
                return SpawnParts {
                    program,
                    trailing,
                    profile_id: Some(name.clone()),
                    env: preset_env(env.as_ref()),
                    wrapped: false,
                };
            }
            // The command-then-shell ruling: the stored line becomes a
            // preamble of the resolved shell, closed by `exec` of the
            // same shell — the terminal the command leaves behind is an
            // interactive prompt in the profile's own colors and env,
            // with the command's output still on screen. The line rides
            // as one argument verbatim (no re-quoting), and an
            // unrunnable program surfaces as the shell's own "command
            // not found" above that prompt — visible, honest, identity
            // kept. The wrap also makes one-shot commands long-lived,
            // so their tabs never flash-die (the exit path keeps
            // today's close-on-exit for everything).
            let shell = config.resolved_shell();
            // The wrap follows the resolved shell's file name
            // (windows-powershell, P43): PowerShell and cmd keep their
            // tabs alive by their own flags, the command riding as one
            // argument; every other shell keeps the POSIX
            // command-then-exec line.
            let trailing = match Path::new(shell.as_str())
                .file_name()
                .and_then(|n| n.to_str())
            {
                Some("pwsh" | "pwsh.exe" | "powershell" | "powershell.exe") => {
                    vec!["-NoExit".to_owned(), "-Command".to_owned(), command.clone()]
                }
                Some("cmd" | "cmd.exe") => vec!["/K".to_owned(), command.clone()],
                _ => vec!["-c".to_owned(), format!("{command}; exec {shell}")],
            };
            SpawnParts {
                trailing,
                program: shell,
                profile_id: Some(name.clone()),
                env: preset_env(env.as_ref()),
                wrapped: true,
            }
        }
    }
}

/// The spawn-time HOME (path-suggest spec): a profile env override
/// when the preset carries one, else this process's — the environment
/// the pty exec inherits, resolved frontend-side so `~` reduces
/// against the same HOME the shell sees. `None` (no HOME anywhere)
/// leaves `~`-rooted tokens unresolvable: silence.
// The map's shape is the pty env's own (the frontend hands
// `SpawnParts::env` straight back); the hasher generic the lint wants
// would chase a parameterization no consumer ever picks.
#[expect(clippy::implicit_hasher)]
pub fn spawn_home(profile_env: &HashMap<String, String>) -> Option<String> {
    profile_env
        .get("HOME")
        .cloned()
        .or_else(|| std::env::var("HOME").ok())
}

/// The spawn-time PATH (command-catalog spec): a profile env override
/// when the preset carries one, else this process's — the environment
/// the pty exec inherits, the one the command catalog snapshots at
/// spawn (resolved frontend-side so the catalog describes the same
/// machine the shell sees). `None` (no PATH anywhere) is the empty
/// catalog.
// Same standing as `spawn_home` above: the pty env map's own shape.
#[expect(clippy::implicit_hasher)]
pub fn spawn_path(profile_env: &HashMap<String, String>) -> Option<String> {
    profile_env
        .get("PATH")
        .cloned()
        .or_else(|| std::env::var("PATH").ok())
}

/// The program word the tab is *spawned as* (path-suggest spec): the
/// shell for a plain spawn and every degradation that lands on one,
/// the leading program of a `--cmd` line, and a profile command's
/// leading program — spawn truth resolved at spawn time, never a
/// process-name heuristic. The one deliberate divergence from
/// [`SpawnParts::program`]: a profile's pty wraps its command in a
/// shell preamble, but the tab is still *spawned as* that command
/// (`ssh web` is an ssh tab), so the path provider's allowlist gates
/// on the command's program, never the wrapper.
pub fn spawned_as_program(command: &SpawnCommand, config: &DropTermConfig) -> String {
    // The plain answer names the same program word a plain
    // `spawn_parts` programs: a resolved WSL value is spawned as its
    // loader word (windows-wsl, task 4).
    let plain = || {
        let resolved = config.resolved_shell();
        crate::core::wsl::split(&resolved)
            .map(|(program, _)| program)
            .unwrap_or(resolved)
    };
    match command {
        // A WSL value kept whole: the tab is spawned as the loader
        // word (windows-wsl) — the allowlist's own answer, `wsl.exe`
        // on no list.
        SpawnCommand::Shell(shell) => match wsl::split(shell) {
            Some((program, _)) if program_is_runnable(&program) => program,
            _ if program_is_runnable(shell) => shell.clone(),
            _ => plain(),
        },
        SpawnCommand::CommandLine(line) => match profile::command_line_parts(line) {
            Some((program, ..)) if program_is_runnable(&program) => program,
            _ => plain(),
        },
        // Every non-blank stored line keeps its profile identity —
        // runnable or not — so its leading program is the spawn truth
        // regardless of runnability; only the blank line (a
        // hand-edited config) degrades to the plain shell.
        SpawnCommand::Profile { command, .. } => match profile::command_line_parts(command) {
            Some((program, ..)) => program,
            None => plain(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- the default-profile application policy ---

    fn test_config(profiles: &[profile::Profile], default_profile: Option<&str>) -> DropTermConfig {
        DropTermConfig {
            shell: Some("/bin/sh".to_string()),
            profiles: profiles.to_vec(),
            default_profile: default_profile.map(str::to_owned),
            ..DropTermConfig::default()
        }
    }

    fn named_profile(name: &str, command: &str, cwd: Option<PathBuf>) -> profile::Profile {
        profile::Profile {
            name: name.to_owned(),
            command: command.to_owned(),
            cwd,
            color_scheme: None,
            env: None,
            font_size: None,
            scrollback_lines: None,
            input_mode: None,
            plugins: None,
            font_name: None,
            opacity: None,
            input_ghost: None,
            input_menu: None,
            input_auto_popup: None,
            input_descriptions: None,
            input_badges: None,
            input_icons: None,
            input_argument_hint: None,
            input_compact_rows: None,
            autosuggestions_paths_enabled: None,
            autosuggestions_commands_enabled: None,
            autosuggestions_history_context: None,
            autosuggestions_delay_ms: None,
            images_enabled: None,
            shell_integration: None,
            bell_notification_enabled: None,
            close_confirmation_enabled: None,
        }
    }

    #[test]
    fn default_spawn_command_is_the_shell_without_a_configured_default() {
        // Unset default (every default config): plain shell, exactly
        // today's plain-spawn behavior.
        let config = test_config(&[named_profile("ssh", "ssh web", None)], None);
        assert_eq!(
            default_spawn_command(&config),
            SpawnCommand::Shell("/bin/sh".to_string())
        );
    }

    #[test]
    fn default_spawn_command_resolves_a_set_and_existing_default_into_the_profile() {
        // A set, existing default turns every plain spawn into a full
        // profile tab (ruling 1): id, command, and cwd cloned from the
        // resolved profile — the spawn sites compose the live cwd
        // filter and inheritance on top.
        let config = test_config(
            &[
                named_profile("ssh", "ssh web", None),
                named_profile("top", "htop", None),
            ],
            Some("top"),
        );
        assert_eq!(
            default_spawn_command(&config),
            SpawnCommand::Profile {
                name: "top".to_string(),
                command: "htop".to_string(),
                cwd: None,
                env: None,
            }
        );
    }

    #[test]
    fn default_spawn_command_is_the_shell_on_a_dangling_default() {
        // The default names a profile the list no longer carries:
        // plain shell, never a config rewrite (the module-1 seam's
        // contract) — and never a chain onto another profile.
        let config = test_config(&[named_profile("ssh", "ssh web", None)], Some("ghost"));
        assert_eq!(
            default_spawn_command(&config),
            SpawnCommand::Shell("/bin/sh".to_string())
        );
    }

    #[test]
    fn profile_pick_resolves_the_submenu_index_into_the_profile_arm() {
        // The pick carries the preset verbatim; the call site composes
        // the live-cwd filter and inheritance on top.
        let config = test_config(
            &[
                named_profile("ssh", "ssh web", Some(PathBuf::from("/srv"))),
                named_profile("top", "htop", None),
            ],
            None,
        );
        assert_eq!(
            profile_pick(&config, 1),
            Some(SpawnCommand::Profile {
                name: "top".to_string(),
                command: "htop".to_string(),
                cwd: None,
                env: None,
            })
        );
        assert_eq!(
            profile_pick(&config, 0),
            Some(SpawnCommand::Profile {
                name: "ssh".to_string(),
                command: "ssh web".to_string(),
                cwd: Some(PathBuf::from("/srv")),
                env: None,
            })
        );
    }

    #[test]
    fn profile_pick_is_none_on_a_stale_submenu_index() {
        // The index came from the menu-open snapshot; a config edited
        // while the menu was open can leave it out of range — the
        // caller's warn + no-op, never a panic.
        let config = test_config(&[named_profile("ssh", "ssh web", None)], None);
        assert_eq!(profile_pick(&config, 1), None);
        assert_eq!(profile_pick(&config, usize::MAX), None);
    }

    // --- the preset-env application policy ---

    fn env_map() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("DROPTERM_PROFILE".to_string(), "ssh-prod".to_string()),
            ("TERM_PROGRAM".to_string(), "dropterm-ssh".to_string()),
        ])
    }

    #[test]
    fn preset_env_is_empty_when_the_preset_carries_no_map() {
        // `None` — every pre-initiative profile, every profile without
        // extra env — is a no-op: the pty inherits this process's
        // environment untouched, exactly the pre-module spawn.
        assert!(preset_env(None).is_empty());
    }

    #[test]
    fn preset_env_clones_a_set_map_into_the_pty_shape() {
        // A set map lands in the pty env verbatim, key for key and
        // value for value; the pty builder merges it over the
        // inherited environment at exec.
        assert_eq!(
            preset_env(Some(&env_map())),
            HashMap::from([
                ("DROPTERM_PROFILE".to_string(), "ssh-prod".to_string()),
                ("TERM_PROGRAM".to_string(), "dropterm-ssh".to_string()),
            ])
        );
    }

    #[test]
    fn default_spawn_command_carries_the_preset_env() {
        // The resolved default hands spawn the preset's env map with
        // the rest of the preset — spawn applies a profile, it never
        // looks one up. The runnable-vs-degraded split stays
        // `spawn_parts`'s (below), exactly as for `profile_id`.
        let config = test_config(
            &[profile::Profile {
                env: Some(env_map()),
                ..named_profile("ssh", "ssh web", None)
            }],
            Some("ssh"),
        );
        assert_eq!(
            default_spawn_command(&config),
            SpawnCommand::Profile {
                name: "ssh".to_string(),
                command: "ssh web".to_string(),
                cwd: None,
                env: Some(env_map()),
            }
        );
    }

    #[test]
    fn profile_pick_carries_the_preset_env() {
        // The menu pick resolves the whole preset, env included; the
        // call site composes the live-cwd filter on top as always.
        let config = test_config(
            &[
                profile::Profile {
                    env: Some(env_map()),
                    ..named_profile("ssh", "ssh web", None)
                },
                named_profile("top", "htop", None),
            ],
            None,
        );
        assert_eq!(
            profile_pick(&config, 0),
            Some(SpawnCommand::Profile {
                name: "ssh".to_string(),
                command: "ssh web".to_string(),
                cwd: None,
                env: Some(env_map()),
            })
        );
        // A preset without a map rides along as None — never an empty
        // map the pty arm would treat differently.
        assert_eq!(
            profile_pick(&config, 1),
            Some(SpawnCommand::Profile {
                name: "top".to_string(),
                command: "htop".to_string(),
                cwd: None,
                env: None,
            })
        );
    }

    // --- the unrunnable-program degradation policy ---

    /// A program no test installs — deterministically not runnable,
    /// as a bare name (PATH-scan miss) or as a path.
    fn dead_program() -> &'static str {
        "dropterm-not-a-real-program"
    }

    /// The plain-shell shape every degradation lands on: the test
    /// config's live `/bin/sh`, its args, and no profile identity.
    fn plain_parts() -> SpawnParts {
        SpawnParts {
            program: "/bin/sh".to_string(),
            trailing: Vec::new(),
            profile_id: None,
            env: HashMap::new(),
            wrapped: false,
        }
    }

    #[test]
    fn spawn_parts_runs_a_profile_command_as_a_shell_preamble_with_an_interactive_tail() {
        // The command-then-shell ruling (2026-10-12): the stored line
        // rides as one `-c` argument of the resolved shell, closed by
        // `exec` of the same shell — the command's output stays above
        // an interactive prompt and the profile keeps its whole
        // identity (id + env together).
        let config = test_config(&[], None);
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Profile {
                    name: "top".to_string(),
                    command: "/bin/sh -c top".to_string(),
                    cwd: None,
                    env: Some(env_map()),
                },
                &config,
            ),
            SpawnParts {
                program: "/bin/sh".to_string(),
                trailing: vec!["-c".to_string(), "/bin/sh -c top; exec /bin/sh".to_string(),],
                profile_id: Some("top".to_string()),
                env: HashMap::from([
                    ("DROPTERM_PROFILE".to_string(), "ssh-prod".to_string()),
                    ("TERM_PROGRAM".to_string(), "dropterm-ssh".to_string()),
                ]),
                wrapped: true,
            }
        );
    }

    #[test]
    fn spawn_parts_runs_an_interactive_shell_profile_directly_with_identity_intact() {
        // A profile whose command is a runnable interactive shell runs
        // directly (no outer `<shell> -c "<cmd>; exec <shell>"` wrapper),
        // keeping its profile id and env intact even when the shell path
        // differs from the global resolved shell.
        let config = test_config(&[], None);
        let bash = runnable_shell_fixture("bash");
        let bash_path = bash.to_string_lossy().into_owned();
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Profile {
                    name: "Sandbox".to_string(),
                    command: bash_path.clone(),
                    cwd: None,
                    env: Some(env_map()),
                },
                &config,
            ),
            SpawnParts {
                program: bash_path.clone(),
                trailing: Vec::new(),
                profile_id: Some("Sandbox".to_string()),
                env: HashMap::from([
                    ("DROPTERM_PROFILE".to_string(), "ssh-prod".to_string()),
                    ("TERM_PROGRAM".to_string(), "dropterm-ssh".to_string()),
                ]),
                wrapped: false,
            }
        );
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Profile {
                    name: "Login".to_string(),
                    command: format!("{bash_path} --login --norc"),
                    cwd: None,
                    env: None,
                },
                &config,
            ),
            SpawnParts {
                program: bash_path,
                trailing: vec!["--login".to_string(), "--norc".to_string()],
                profile_id: Some("Login".to_string()),
                env: HashMap::new(),
                wrapped: false,
            }
        );
        let _ = std::fs::remove_dir_all(bash.parent().expect("fixture dir"));
    }

    #[test]
    fn spawn_parts_still_wraps_non_interactive_compound_or_missing_shell_profiles() {
        let config = test_config(&[], None);
        let bash = runnable_shell_fixture("bash");
        let bash_path = bash.to_string_lossy().into_owned();
        for command in [
            format!("{bash_path} /tmp/script.sh"),
            format!("{bash_path} -lc echo"),
            format!("{bash_path}; echo done"),
            format!("{bash_path} && true"),
            format!("{bash_path} --rcfile '/tmp/my rc'"),
            "/dropterm-not-a-real-dir/bash".to_string(),
        ] {
            let result = spawn_parts(
                &SpawnCommand::Profile {
                    name: "wrapped".to_string(),
                    command: command.clone(),
                    cwd: None,
                    env: None,
                },
                &config,
            );
            assert!(
                result.wrapped,
                "{command} must keep the command-then-shell wrap"
            );
            assert_eq!(result.program, "/bin/sh", "{command}");
            assert_eq!(
                result.trailing,
                vec!["-c".to_string(), format!("{command}; exec /bin/sh")],
                "{command}"
            );
        }
        let _ = std::fs::remove_dir_all(bash.parent().expect("fixture dir"));
    }

    #[test]
    fn spawn_parts_runs_direct_powershell_cmd_and_wsl_profiles_without_wrapping() {
        let config = test_config(&[], None);
        let pwsh = runnable_shell_fixture("pwsh.exe");
        let pwsh_path = pwsh.to_string_lossy().into_owned();
        let direct_pwsh = spawn_parts(
            &SpawnCommand::Profile {
                name: "ps".to_string(),
                command: format!("{pwsh_path} -NoLogo"),
                cwd: None,
                env: None,
            },
            &config,
        );
        assert_eq!(
            direct_pwsh,
            SpawnParts {
                program: pwsh_path.clone(),
                trailing: vec!["-NoLogo".to_string()],
                profile_id: Some("ps".to_string()),
                env: HashMap::new(),
                wrapped: false,
            }
        );
        let wrapped_pwsh = spawn_parts(
            &SpawnCommand::Profile {
                name: "ps-cmd".to_string(),
                command: format!("{pwsh_path} -Command Get-Date"),
                cwd: None,
                env: None,
            },
            &config,
        );
        assert!(wrapped_pwsh.wrapped, "pwsh -Command must keep the wrap");

        let cmd = runnable_shell_fixture("cmd.exe");
        let cmd_path = cmd.to_string_lossy().into_owned();
        let direct_cmd = spawn_parts(
            &SpawnCommand::Profile {
                name: "cmd".to_string(),
                command: cmd_path.clone(),
                cwd: None,
                env: None,
            },
            &config,
        );
        assert!(!direct_cmd.wrapped);
        assert_eq!(direct_cmd.program, cmd_path);

        let (loader, wsl_cmd) = wsl_value("-d Ubuntu");
        let direct_wsl = spawn_parts(
            &SpawnCommand::Profile {
                name: "ubuntu".to_string(),
                command: wsl_cmd,
                cwd: None,
                env: None,
            },
            &config,
        );
        assert_eq!(
            direct_wsl,
            SpawnParts {
                program: loader.display().to_string(),
                trailing: vec!["-d".to_string(), "Ubuntu".to_string()],
                profile_id: Some("ubuntu".to_string()),
                env: HashMap::new(),
                wrapped: false,
            }
        );

        let _ = std::fs::remove_dir_all(pwsh.parent().expect("fixture dir"));
        let _ = std::fs::remove_dir_all(cmd.parent().expect("fixture dir"));
    }

    #[test]
    fn spawn_parts_wraps_a_profile_command_per_shell() {
        // The wrap follows the resolved shell's file name
        // (windows-powershell, P43): PowerShell keeps its tab alive by
        // its own `-NoExit -Command`, cmd by `/K`, the command riding
        // as one argument; every other shell keeps the POSIX
        // command-then-exec line.
        let pwsh_shell = runnable_shell_fixture("pwsh.exe");
        let pwsh_config = DropTermConfig {
            shell: Some(pwsh_shell.to_string_lossy().into_owned()),
            ..test_config(&[], None)
        };
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Profile {
                    name: "top".to_string(),
                    command: "htop".to_string(),
                    cwd: None,
                    env: None,
                },
                &pwsh_config,
            )
            .trailing,
            vec![
                "-NoExit".to_string(),
                "-Command".to_string(),
                "htop".to_string(),
            ],
        );
        let cmd_shell = runnable_shell_fixture("cmd.exe");
        let cmd_config = DropTermConfig {
            shell: Some(cmd_shell.to_string_lossy().into_owned()),
            ..test_config(&[], None)
        };
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Profile {
                    name: "top".to_string(),
                    command: "htop".to_string(),
                    cwd: None,
                    env: None,
                },
                &cmd_config,
            )
            .trailing,
            vec!["/K".to_string(), "htop".to_string()],
        );
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Profile {
                    name: "top".to_string(),
                    command: "htop".to_string(),
                    cwd: None,
                    env: None,
                },
                &test_config(&[], None),
            )
            .trailing,
            vec!["-c".to_string(), "htop; exec /bin/sh".to_string()],
        );
        let _ = std::fs::remove_dir_all(pwsh_shell.parent().expect("fixture dir"));
        let _ = std::fs::remove_dir_all(cmd_shell.parent().expect("fixture dir"));
    }

    /// A runnable fixture whose file name carries the wrap (`pwsh.exe`,
    /// `cmd.exe`): an executable file at a temp path, so the resolved
    /// shell reaches `spawn_parts` on every system — runnability is
    /// the path's own on unix and the `.exe` extension's on Windows.
    fn runnable_shell_fixture(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dropterm-spawn-wrap-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("fixture dir");
        let path = dir.join(name);
        std::fs::write(&path, b"").expect("fixture file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("fixture mode");
        }
        path
    }

    #[test]
    fn spawn_parts_wraps_an_unrunnable_profile_program_with_its_identity_kept() {
        // A program that cannot exec — a typo, an uninstall — is no
        // longer a degrade-to-plain-shell case: the shell reports it
        // in-band ("command not found") above the prompt, and the tab
        // keeps the id and env it launched under.
        let config = test_config(&[], None);
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Profile {
                    name: "ttttt".to_string(),
                    command: dead_program().to_string(),
                    cwd: Some(PathBuf::from("/srv")),
                    env: Some(env_map()),
                },
                &config,
            ),
            SpawnParts {
                program: "/bin/sh".to_string(),
                trailing: vec![
                    "-c".to_string(),
                    format!("{}; exec /bin/sh", dead_program()),
                ],
                profile_id: Some("ttttt".to_string()),
                env: HashMap::from([
                    ("DROPTERM_PROFILE".to_string(), "ssh-prod".to_string()),
                    ("TERM_PROGRAM".to_string(), "dropterm-ssh".to_string()),
                ]),
                wrapped: true,
            }
        );
    }

    #[test]
    fn spawn_parts_degrades_a_blank_profile_command_line() {
        // The hand-edited blank line has no preamble to wrap — the
        // one degradation left, landing on the plain shell with no
        // half identity.
        let config = test_config(&[], None);
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Profile {
                    name: "ssh".to_string(),
                    command: "   ".to_string(),
                    cwd: None,
                    env: Some(env_map()),
                },
                &config,
            ),
            plain_parts()
        );
    }

    #[test]
    fn spawn_parts_runs_a_cmd_line_with_its_trailing_arguments() {
        // The runnable `--cmd` line: program and args from the line,
        // never the config's shell arguments.
        let config = test_config(&[], None);
        assert_eq!(
            spawn_parts(
                &SpawnCommand::CommandLine("/bin/sh -c htop".to_string()),
                &config,
            ),
            SpawnParts {
                program: "/bin/sh".to_string(),
                trailing: vec!["-c".to_string(), "htop".to_string()],
                profile_id: None,
                env: HashMap::new(),
                wrapped: false,
            }
        );
    }

    #[test]
    fn spawn_parts_degrades_a_cmd_program_that_cannot_run() {
        // A `--cmd` whose program is gone degrades to the plain shell
        // rather than a silent no-op: something runnable always
        // appears.
        let config = test_config(&[], None);
        assert_eq!(
            spawn_parts(
                &SpawnCommand::CommandLine(dead_program().to_string()),
                &config,
            ),
            plain_parts()
        );
    }

    #[test]
    fn spawn_parts_pairs_the_config_args_with_the_shell() {
        // A shell path rides the config's shell arguments (`--login`
        // and kin); a live recorded shell keeps them verbatim.
        let mut config = test_config(&[], None);
        config.args = vec!["--login".to_string()];
        assert_eq!(
            spawn_parts(&SpawnCommand::Shell("/bin/sh".to_string()), &config),
            SpawnParts {
                trailing: vec!["--login".to_string()],
                ..plain_parts()
            }
        );
    }

    #[test]
    fn spawn_parts_degrades_a_recorded_shell_that_cannot_run() {
        // A session-recorded shell can outlive its system: the
        // respawn degrades through the config's live-checked chain —
        // the tab opens on a working shell, never drops silently.
        let config = test_config(&[], None);
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Shell("/dropterm-not-a-real-shell".to_string()),
                &config,
            ),
            plain_parts()
        );
    }

    // --- a configured WSL value (windows-wsl, task 4) ---

    /// One fixture for the WSL form's pins: a scratch `wsl.exe`
    /// carrying the execute bit on Unix, its path checked directly
    /// (never a `PATH` search). Returns the loader's path and the
    /// value spelling `trailing` after it.
    fn wsl_value(trailing: &str) -> (PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("dropterm-wsl-loader-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the fixture's scratch dir");
        let loader = dir.join("wsl.exe");
        std::fs::write(&loader, b"#!/bin/sh\n").expect("write the fixture loader");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            std::fs::set_permissions(&loader, std::fs::Permissions::from_mode(0o755))
                .expect("the loader carries the execute bit");
        }
        let value = if trailing.is_empty() {
            loader.display().to_string()
        } else {
            format!("{} {trailing}", loader.display())
        };
        (loader, value)
    }

    #[test]
    fn spawn_parts_splits_a_wsl_value_keeping_the_pair_at_the_head() {
        // A kept WSL value spawns the loader word, the `-d` pair at
        // the head of the trailing before the config's args.
        let (loader, value) = wsl_value("-d Ubuntu");
        let mut config = test_config(&[], None);
        config.shell = Some(value.clone());
        config.args = vec!["--login".to_string()];
        assert_eq!(
            spawn_parts(&SpawnCommand::Shell(value), &config),
            SpawnParts {
                program: loader.display().to_string(),
                trailing: vec![
                    "-d".to_string(),
                    "Ubuntu".to_string(),
                    "--login".to_string(),
                ],
                profile_id: None,
                env: HashMap::new(),
                wrapped: false,
            }
        );
    }

    #[test]
    fn spawn_parts_keeps_a_bare_wsl_value_whole() {
        // The loader alone names the default distribution: the
        // config's args ride unchanged.
        let (loader, value) = wsl_value("");
        let mut config = test_config(&[], None);
        config.shell = Some(value.clone());
        config.args = vec!["--login".to_string()];
        assert_eq!(
            spawn_parts(&SpawnCommand::Shell(value), &config),
            SpawnParts {
                program: loader.display().to_string(),
                trailing: vec!["--login".to_string()],
                profile_id: None,
                env: HashMap::new(),
                wrapped: false,
            }
        );
    }

    #[test]
    fn spawn_parts_degrades_a_wsl_value_this_system_does_not_carry() {
        // The loader missing: the value falls to the chain, the
        // warn's plain shell — never a half-parsed spawn.
        let config = test_config(&[], None);
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Shell("/dropterm-not-a-real-loader/wsl.exe -d Ubuntu".to_string()),
                &config,
            ),
            plain_parts()
        );
    }

    #[test]
    fn spawn_parts_degrades_a_wsl_value_the_grammar_refuses() {
        // `--user root`: the grammar refuses, and the degradation
        // lands on the config's own resolved spawn — the split rule's
        // words, never the whole value exec'd as one program.
        let (loader, value) = wsl_value("-d Ubuntu");
        let mut config = test_config(&[], None);
        config.shell = Some(value);
        assert_eq!(
            spawn_parts(
                &SpawnCommand::Shell("wsl.exe --user root".to_string()),
                &config
            ),
            SpawnParts {
                program: loader.display().to_string(),
                trailing: vec!["-d".to_string(), "Ubuntu".to_string()],
                profile_id: None,
                env: HashMap::new(),
                wrapped: false,
            }
        );
    }

    #[test]
    fn spawned_as_program_answers_the_loader_word_for_a_kept_wsl_value() {
        // The spawn truth of a kept WSL value is the loader word —
        // the same word `spawn_parts` programs, the allowlist's own
        // answer naming no list.
        let (loader, value) = wsl_value("-d Ubuntu");
        let mut config = test_config(&[], None);
        config.shell = Some(value.clone());
        assert_eq!(
            spawned_as_program(&SpawnCommand::Shell(value), &config),
            loader.display().to_string()
        );
        // The bare form answers the loader word too.
        let (_dir, bare) = wsl_value("");
        assert_eq!(
            spawned_as_program(&SpawnCommand::Shell(bare), &config),
            loader.display().to_string()
        );
        // The grammar's refusal: the config's resolved spawn truth,
        // the same words a degradation spawns.
        assert_eq!(
            spawned_as_program(
                &SpawnCommand::Shell("wsl.exe --user root".to_string()),
                &config
            ),
            loader.display().to_string()
        );
    }

    // --- the path provider's spawn truth (path-suggest) ---

    #[test]
    fn spawn_home_prefers_the_profile_env_override_over_the_process_home() {
        // The preset's HOME wins; without one the pty inherits this
        // process's HOME — the same merge the exec applies.
        assert_eq!(
            spawn_home(&HashMap::from([(
                "HOME".to_string(),
                "/srv/remote-home".to_string()
            )])),
            Some("/srv/remote-home".to_string())
        );
        assert_eq!(spawn_home(&HashMap::new()), std::env::var("HOME").ok());
    }

    #[test]
    fn spawn_path_prefers_the_profile_env_override_over_the_process_path() {
        // The preset's PATH wins; without one the pty inherits this
        // process's PATH — the environment the command catalog
        // snapshots at spawn (command-catalog spec).
        assert_eq!(
            spawn_path(&HashMap::from([(
                "PATH".to_string(),
                "/srv/remote-bin".to_string()
            )])),
            Some("/srv/remote-bin".to_string())
        );
        assert_eq!(spawn_path(&HashMap::new()), std::env::var("PATH").ok());
    }

    #[test]
    fn spawned_as_program_resolves_shell_and_degraded_spawns_to_the_shell() {
        // Plain shell, the unrunnable recorded shell's degradation,
        // and the unrunnable --cmd program's degradation all land on
        // a shell — exactly what the pty execs, so the spawn truth
        // matches.
        let config = test_config(&[], None);
        assert_eq!(
            spawned_as_program(&SpawnCommand::Shell("/bin/bash".to_string()), &config),
            "/bin/bash"
        );
        assert_eq!(
            spawned_as_program(
                &SpawnCommand::Shell("/dropterm-not-a-real-shell".to_string()),
                &config
            ),
            "/bin/sh"
        );
        assert_eq!(
            spawned_as_program(
                &SpawnCommand::CommandLine(dead_program().to_string()),
                &config
            ),
            "/bin/sh"
        );
    }

    #[test]
    fn spawned_as_program_resolves_a_cmd_line_to_its_leading_program() {
        // A bare PATH name resolves like the pty leg's own check —
        // `sh` is on every test PATH, `htop` is not (its degradation
        // is pinned above).
        let config = test_config(&[], None);
        assert_eq!(
            spawned_as_program(
                &SpawnCommand::CommandLine("sh -c htop".to_string()),
                &config
            ),
            "sh"
        );
    }

    #[test]
    fn spawned_as_program_resolves_a_profile_to_its_commands_leading_program() {
        // The wrapping shell never counts: an ssh profile is
        // spawned-as ssh, a python-REPL profile spawned-as python3 —
        // the path provider's allowlist shuts both out by
        // construction. An unrunnable program keeps that identity
        // (`spawn_parts` keeps it too); only the blank stored line
        // degrades to the shell.
        let config = test_config(&[], None);
        let profile = |command: &str| SpawnCommand::Profile {
            name: "p".to_string(),
            command: command.to_string(),
            cwd: None,
            env: None,
        };
        assert_eq!(spawned_as_program(&profile("ssh web"), &config), "ssh");
        assert_eq!(spawned_as_program(&profile("python3"), &config), "python3");
        assert_eq!(
            spawned_as_program(&profile(dead_program()), &config),
            dead_program()
        );
        assert_eq!(spawned_as_program(&profile("   "), &config), "/bin/sh");
    }

    // --- the plain-arm cwd composition (default-spawn DS-1) ---

    /// A path no test creates — deterministically not a directory.
    fn dead_dir() -> PathBuf {
        PathBuf::from("/dropterm-default-spawn-not-a-real-directory")
    }

    #[test]
    fn plain_spawn_cwd_inherit_mode_never_consults_the_key() {
        // Ruling 2: `Inherit` is byte-identical to today — the chain
        // is explicit → inherited → pty default, and a set (even dead)
        // `default_cwd` can neither move the spawn nor warn about
        // itself from a mode that ignores it.
        let mut config = test_config(&[], None);
        config.new_tab_cwd = NewTabCwd::Inherit;
        config.default_cwd = Some(dead_dir());
        assert_eq!(
            plain_spawn_cwd(&config, None, Some(PathBuf::from("/home/jpt/src"))),
            Some(PathBuf::from("/home/jpt/src"))
        );
        assert_eq!(plain_spawn_cwd(&config, None, None), None);
    }

    #[test]
    fn plain_spawn_cwd_default_mode_opens_in_the_live_directory() {
        let dir = std::env::temp_dir().join(format!(
            "dropterm-default-spawn-live-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("make a live test directory");
        let mut config = test_config(&[], None);
        config.new_tab_cwd = NewTabCwd::Default;
        config.default_cwd = Some(dir.clone());
        // The default leg replaces inheritance — ruling 2 — and lands
        // set-and-live exactly like a preset cwd.
        assert_eq!(
            plain_spawn_cwd(&config, None, Some(PathBuf::from("/home/jpt/src"))),
            Some(dir.clone())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plain_spawn_cwd_default_mode_degrades_a_dead_directory_to_the_pty_default() {
        // The `live_preset_cwd` rule generalized to the key's own
        // name: warn once, then the pty's default directory — the
        // inherited cwd is replaced, never kept as the fallback.
        let mut config = test_config(&[], None);
        config.new_tab_cwd = NewTabCwd::Default;
        config.default_cwd = Some(dead_dir());
        assert_eq!(
            plain_spawn_cwd(&config, None, Some(PathBuf::from("/home/jpt/src"))),
            None
        );
    }

    #[test]
    fn plain_spawn_cwd_keeps_an_explicit_request_winning_in_default_mode() {
        // An explicit `--cwd` wins in both modes — and never warns
        // about the default key it overrides.
        let mut config = test_config(&[], None);
        config.new_tab_cwd = NewTabCwd::Default;
        config.default_cwd = Some(dead_dir());
        assert_eq!(
            plain_spawn_cwd(&config, Some(PathBuf::from("/tmp")), None),
            Some(PathBuf::from("/tmp"))
        );
    }
}
