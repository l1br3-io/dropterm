// SPDX-License-Identifier: GPL-3.0-only

//! The CLI surface (py-5): the surface verbs and the tab verbs one
//! clap enum owns — the words both halves speak. The second launch
//! serializes its action as the Display name plus [`forward_words`]'s
//! payload; the running instance reconstructs the exact action
//! through [`parse_forwarded_action`] (the libcosmic encoder's wire,
//! kept verbatim so either receiver decodes either sender).

use clap::Parser;

/// The frontend's argument surface: `--is-visible` is a query;
/// pairing it with an action subcommand is a contradiction, rejected
/// at parse (the libcosmic frontend's rule verbatim).
#[derive(Debug, Clone, Parser)]
#[command(
    name = "dropterm",
    version,
    about,
    args_conflicts_with_subcommands = true
)]
pub(crate) struct Args {
    /// Print whether the running terminal's surface is visible
    /// (true/false) and exit with a matching code (0 visible, 1
    /// hidden or not running). Never summons the terminal.
    #[arg(long)]
    pub(crate) is_visible: bool,

    /// Boot the listener with no surface action: the summon key
    /// registers and the terminal stays hidden until it summons — the
    /// login entry's word (`start_at_login` writes it), and a boot
    /// beside the entry must summon nothing. Takes no second word:
    /// the query and the verbs each decide visibility their own way,
    /// refused at parse.
    #[arg(long, conflicts_with = "is_visible")]
    pub(crate) hidden: bool,

    /// `dropterm://` links another program sent, as a bare launch's
    /// words (the desktop's `dropterm %U`): they forward to the running
    /// instance as one action. A word that is no such link is dropped
    /// with a line, and neither flag rides beside them. These conflicts
    /// are also what refuses a flag beside any bare word, a verb's name
    /// included: once a flag appears, clap routes every bare word here
    /// and never to a subcommand (the `--is-visible show` error names
    /// this positional, not a verb). The login entries are unaffected:
    /// their `argv` is the executable, then `--hidden`, and no bare word.
    #[arg(value_name = "URI", conflicts_with_all = ["is_visible", "hidden"])]
    pub(crate) uris: Vec<String>,

    #[command(subcommand)]
    pub(crate) action: Option<Action>,
}

/// Whether this launch wants to print to its invoker's terminal: a
/// verb (its output and exit code must reach the caller) or the
/// visibility query (its answer is the whole point). The bare launch
/// — double-click, the tray, the login entry — wants nothing
/// printed, and stays console-free (windows-release, P71).
pub(crate) fn wants_parent_console(args: &Args) -> bool {
    args.is_visible || args.action.is_some()
}

/// Every verb the CLI speaks — the surface verbs and the tab verbs
/// (the libcosmic `ToggleAction`'s definitions verbatim, payloads
/// and help included).
#[derive(Debug, Clone, PartialEq, Eq, Default, clap::Subcommand)]
pub(crate) enum Action {
    #[default]
    Toggle,
    Show,
    Hide,
    /// Open a new tab — remotely (a second launch) or at first
    /// startup — optionally in an explicit working directory and/or
    /// running an explicit command line. Implies showing the overlay.
    NewTab {
        /// Working directory for the new tab; defaults to the active
        /// tab's cwd.
        #[arg(long)]
        cwd: Option<std::path::PathBuf>,
        /// Command line to run instead of the shell —
        /// whitespace-split, no quoting support.
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        cmd: Option<String>,
        /// Name of the profile to launch: resolved against the
        /// running instance's config; a name that no longer exists
        /// warns and spawns the plain shell. An explicit `--cwd`
        /// composes with it and wins over the profile's cwd.
        #[arg(
            long,
            value_parser = clap::builder::NonEmptyStringValueParser::new(),
            conflicts_with = "cmd"
        )]
        profile: Option<String>,
    },
    /// Close a tab remotely — the active tab, or the 1-based
    /// `--tab-index` target. Out-of-range targets no-op with a
    /// warning; the overlay is not shown.
    CloseTab {
        /// 1-based index of the tab to close; defaults to the active tab.
        #[arg(long, value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..))]
        tab_index: Option<usize>,
    },
    /// Activate a tab remotely — the strict 1-based `N`, no wrap and
    /// no `9 = last` keybind idiom. Out-of-range indices no-op with a
    /// warning; a resolved activation shows the overlay, exactly like
    /// a `new-tab`.
    SelectTab {
        /// 1-based index of the tab to activate.
        #[arg(value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..))]
        index: usize,
    },
    /// Rename a tab remotely — the active tab, or the 1-based
    /// `--tab-index` target. A non-empty TITLE becomes the sticky
    /// override shell OSC titles never clobber; the empty TITLE is
    /// the documented reset, clearing the override so shell titles
    /// resume. Quiet: the overlay is not shown.
    RenameTab {
        /// New title; the empty string clears the override.
        title: String,
        /// 1-based index of the tab to rename; defaults to the active tab.
        #[arg(long, value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..))]
        tab_index: Option<usize>,
    },
    /// Duplicate a tab remotely — the active tab, or the 1-based
    /// `--tab-index` target: a fresh shell opens in that tab's cwd —
    /// the running command is never copied — lands after the active
    /// tab, and becomes active. Implies showing the overlay; an
    /// unresolvable target degrades to the bare new-tab inheritance
    /// with a warning.
    DuplicateTab {
        /// 1-based index of the tab to duplicate; defaults to the active tab.
        #[arg(long, value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..))]
        tab_index: Option<usize>,
    },
    /// Switch a live tab's profile remotely — the active tab, or the
    /// 1-based `--tab-index` target: the tab's terminal is replaced
    /// in place by a fresh one running `--profile`'s resolved
    /// command/cwd (the running command and scrollback are lost, the
    /// same close+reopen cost), keeping the tab's slot, activation
    /// state, and sticky user rename; the tab is a persistent profile
    /// tab from then on. Implies showing the overlay; an unknown
    /// profile name or unresolvable target warns and edits nothing.
    SwitchProfileTab {
        /// Name of the profile to switch to: exact, case-sensitive,
        /// first-match against the running instance's config.
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        profile: String,
        /// 1-based index of the tab to switch; defaults to the active tab.
        #[arg(long, value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..))]
        tab_index: Option<usize>,
    },
    /// Quit the running instance cleanly: the session persists, then
    /// the event loop ends and the process exits (the PTY children
    /// die with their masters). A first launch holding this verb with
    /// nothing to forward into exits 0 — never a boot (the tray
    /// spec's ruling; the tray menu's Quit rides this same verb).
    Quit,
    /// The offline plugin-authoring verbs (plugin-verbs chunk):
    /// validate a plugins root or a single plugin dir, or print the
    /// contract's vocabulary reference. They exit before any surface
    /// or bus attempt — never forwarded, never a boot.
    Plugin {
        #[command(subcommand)]
        command: PluginCommand,
    },
    /// The links another program sent, as the one action both doors
    /// forward (scheme-registration, door one). No verb to type: clap
    /// skips it, the words arrive bare and [`uri_action`] builds it.
    #[command(skip)]
    OpenLinks {
        /// The `dropterm://` addresses, in the order sent.
        uris: Vec<String>,
    },
}

/// The offline plugin verbs' own subcommands (plugin-verbs chunk):
/// the filesystem is the only thing they touch — no display server,
/// no bus, never forwarded, never a boot. `install` alone shells out
/// (to `git`, for a URL source); every other verb stays strictly
/// offline.
#[derive(Debug, Clone, PartialEq, Eq, clap::Subcommand)]
pub(crate) enum PluginCommand {
    /// Scan plugin dirs, byte-compile every `plugin.lua` (compile
    /// only — nothing executes), and lint advisory vocabulary usage:
    /// exit 0 until a fault (a plugin skipped, a script that does not
    /// compile), warnings never change the code.
    Validate {
        /// A plugins root (many plugin dirs) or a single plugin dir;
        /// defaults to the config dir's `plugins/`.
        dir: Option<std::path::PathBuf>,
    },
    /// Print the vocabulary reference: every closed name of the
    /// plugin contract, pinned and advisory marked.
    Docs,
    /// Install a plugin from SOURCE — a local plugin dir, a git URL,
    /// or an archive (zip, plain or compressed tar) — into the
    /// plugins root: locate the dir, gate it through the checks
    /// `validate` runs, confirm (unless `--yes`) with the full-access
    /// warning, then land a verified copy. The install records where
    /// the plugin came from; `DropTerm` picks it up at its next launch.
    Install {
        /// A local plugin dir, a git URL, or an archive file.
        #[arg(value_parser = clap::builder::NonEmptyStringValueParser::new())]
        source: String,
        /// Plugins root to install into; defaults to the config
        /// dir's `plugins/`.
        dir: Option<std::path::PathBuf>,
        /// Symlink the source instead of copying it — the authoring
        /// loop's free dev round. Unix only.
        #[arg(long)]
        link: bool,
        /// Replace an installed plugin of the same id: the whole dir
        /// swaps, contents never merge.
        #[arg(long)]
        force: bool,
        /// Skip the confirm prompt; required when stdin is not a
        /// terminal.
        #[arg(long)]
        yes: bool,
        /// Git sources only: the branch, tag, or SHA to install;
        /// defaults to the remote's HEAD.
        #[arg(long = "ref")]
        ref_: Option<String>,
    },
    /// List the plugins installed in the root: id, display name,
    /// a `(linked)` marker, and the recorded origin.
    List {
        /// A plugins root; defaults to the config dir's `plugins/`.
        dir: Option<std::path::PathBuf>,
    },
    /// Remove an installed plugin by id — its dir name. The user's
    /// saved settings and state stay, so a reinstall restores them.
    Uninstall {
        /// The plugin id: its dir name in the plugins root.
        id: String,
        /// A plugins root; defaults to the config dir's `plugins/`.
        dir: Option<std::path::PathBuf>,
        /// Skip the confirm prompt; required when stdin is not a
        /// terminal.
        #[arg(long)]
        yes: bool,
    },
}

/// The wire name of the links' action (scheme-registration): the one
/// action's name clap does not spell as a subcommand.
const OPEN_LINKS: &str = "open-links";

impl std::fmt::Display for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Toggle => "toggle",
            Self::Show => "show",
            Self::Hide => "hide",
            Self::NewTab { .. } => "new-tab",
            Self::CloseTab { .. } => "close-tab",
            Self::SelectTab { .. } => "select-tab",
            Self::RenameTab { .. } => "rename-tab",
            Self::DuplicateTab { .. } => "duplicate-tab",
            Self::SwitchProfileTab { .. } => "switch-profile-tab",
            Self::Quit => "quit",
            Self::Plugin { .. } => "plugin",
            Self::OpenLinks { .. } => OPEN_LINKS,
        };
        f.write_str(name)
    }
}

/// Encodes the arguments a second launch forwards alongside the
/// action's Display name — the libcosmic `forward_words` encoder
/// verbatim: everything the receiving instance needs to reconstruct
/// the exact action through [`parse_forwarded_action`]. Actions
/// without payloads forward nothing.
pub(crate) fn forward_words(action: &Action) -> Vec<String> {
    let mut forwarded = Vec::new();
    match action {
        Action::NewTab { cwd, cmd, profile } => {
            // A non-UTF-8 path cannot cross the wire: the forwarded
            // action then simply carries no `--cwd`, and the
            // receiving instance opens the tab in the inherited
            // directory.
            if let Some(dir) = cwd.as_deref().and_then(std::path::Path::to_str) {
                forwarded.push("--cwd".to_string());
                forwarded.push(dir.to_string());
            }
            if let Some(cmd) = cmd {
                forwarded.push("--cmd".to_string());
                forwarded.push(cmd.clone());
            }
            if let Some(name) = profile {
                forwarded.push("--profile".to_string());
                forwarded.push(name.clone());
            }
        }
        Action::CloseTab {
            tab_index: Some(index),
        }
        | Action::DuplicateTab {
            tab_index: Some(index),
        } => {
            forwarded.push("--tab-index".to_string());
            forwarded.push(index.to_string());
        }
        Action::SelectTab { index } => {
            forwarded.push(index.to_string());
        }
        Action::RenameTab { title, tab_index } => {
            forwarded.push(title.clone());
            if let Some(index) = tab_index {
                forwarded.push("--tab-index".to_string());
                forwarded.push(index.to_string());
            }
        }
        Action::SwitchProfileTab { profile, tab_index } => {
            forwarded.push("--profile".to_string());
            forwarded.push(profile.clone());
            if let Some(index) = tab_index {
                forwarded.push("--tab-index".to_string());
                forwarded.push(index.to_string());
            }
        }
        Action::OpenLinks { uris } => forwarded.extend(uris.iter().cloned()),
        _ => {}
    }
    forwarded
}

/// What a first launch does with the startup action — the libcosmic
/// `startup_action` degradation verbatim: the tab verbs have no
/// running state to act on (no tabs exist yet), so they degrade to
/// the plain default `Toggle`, never a fabricated close, rename,
/// duplicate, or profile switch on a restored-or-fresh session; only
/// `new-tab` carries startup application (the boot opens that tab
/// alongside any restored session tabs), and the surface verbs apply
/// as-is. A link another program sent degrades the same way, and is
/// dropped, never queued into a boot (scheme-registration, criterion
/// 7): the boots print one line a link.
pub(crate) fn startup_action(action: &Action) -> Action {
    match action {
        Action::CloseTab { .. }
        | Action::SelectTab { .. }
        | Action::RenameTab { .. }
        | Action::DuplicateTab { .. }
        | Action::SwitchProfileTab { .. }
        | Action::OpenLinks { .. } => Action::Toggle,
        startup => startup.clone(),
    }
}

/// The startup application a first launch owes, `None` when the
/// launch is `--hidden`: the login entry's boot registers the summon
/// key and applies nothing — the surface rests Hidden, the machine's
/// own resting state, until the key summons it. The flag cannot ride
/// beside a verb (the parse refuses), so the hidden word reaches a
/// boot only bare.
pub(crate) fn startup_application(hidden: bool, action: &Action) -> Option<Action> {
    (!hidden).then(|| startup_action(action))
}

/// Whether a first launch holding `action`, with no running instance
/// to forward into, exits instead of booting: a quit is already
/// satisfied — there is nothing to quit — so the launch exits 0 with
/// one line, never a boot and never a fabricated start (the tray
/// spec's ruling; every other verb keeps its startup application).
pub(crate) fn first_launch_exits_zero(action: &Action) -> bool {
    matches!(action, Action::Quit)
}

/// The `dropterm://` links among a launch's words, in their order,
/// each other word dropped at one `dropterm:` line naming it. Printed,
/// the app's lines' shape: the app installs no `log` logger, and a
/// logged line would be dropped.
fn links_among(words: &[String]) -> Vec<String> {
    let mut links = Vec::new();
    for word in words {
        if word.starts_with(dropterm::core::links::ACTION_PREFIX) {
            links.push(word.clone());
        } else {
            println!(
                "dropterm: '{}' is not a dropterm:// link: dropped",
                dropterm::core::links::printable(word)
            );
        }
    }
    links
}

/// The links another program sent a launch, as the one action both
/// doors forward (scheme-registration, door one): the `dropterm://`
/// words in their order. `None` when no word is one: there is no
/// action and nothing forwards, and the launch is the bare one.
pub(crate) fn uri_action(uris: &[String]) -> Option<Action> {
    let uris = links_among(uris);
    (!uris.is_empty()).then_some(Action::OpenLinks { uris })
}

/// Parses a forwarded action — the action name plus any arguments
/// the second launch sent along — back into an [`Action`], reusing
/// the clap definitions above as the single source of truth for the
/// surface. `None` when the words do not form a valid action.
pub(crate) fn parse_forwarded_action(words: &[String]) -> Option<Action> {
    // The links' action is the one clap does not spell: its name, then
    // the links. With no link left it is still that action, an empty
    // one the surface loop answers with nothing: never the plain
    // toggle a malformed payload degrades to, for a link that arrived
    // must not summon the terminal (scheme-registration).
    if words.first().is_some_and(|word| word == OPEN_LINKS) {
        return Some(Action::OpenLinks {
            uris: links_among(&words[1..]),
        });
    }
    let argv: Vec<String> = std::iter::once("dropterm".to_string())
        .chain(words.iter().cloned())
        .collect();
    Args::try_parse_from(argv).ok()?.action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surface_verbs_parse_and_default_to_toggle() {
        let bare = Args::parse_from(["dropterm"]);
        assert_eq!(bare.action, None);
        assert_eq!(bare.action.unwrap_or_default(), Action::Toggle);
        assert_eq!(
            Args::parse_from(["dropterm", "show"]).action,
            Some(Action::Show)
        );
        assert_eq!(
            Args::parse_from(["dropterm", "hide"]).action,
            Some(Action::Hide)
        );
    }

    #[test]
    fn is_visible_parses_alone_and_conflicts_with_subcommands() {
        let alone = Args::try_parse_from(["dropterm", "--is-visible"]).expect("parses alone");
        assert!(alone.is_visible);
        assert_eq!(alone.action, None);
        assert!(Args::try_parse_from(["dropterm", "--is-visible", "show"]).is_err());
        assert!(Args::try_parse_from(["dropterm", "show", "--is-visible"]).is_err());
    }

    #[test]
    fn first_launch_tab_verbs_start_plain() {
        // With no running instance to act on, the tab verbs degrade
        // to the default Toggle — never a fabricated close, rename,
        // duplicate, or profile switch on a restored-or-fresh
        // session.
        for action in [
            Action::CloseTab { tab_index: None },
            Action::SelectTab { index: 2 },
            Action::RenameTab {
                title: "work".to_string(),
                tab_index: None,
            },
            Action::DuplicateTab { tab_index: None },
            Action::SwitchProfileTab {
                profile: "htop".to_string(),
                tab_index: None,
            },
        ] {
            assert_eq!(startup_action(&action), Action::Toggle);
        }
    }

    #[test]
    fn first_launch_keeps_new_tab_and_surface_verbs() {
        // Only the tab verbs degrade: new-tab carries startup
        // meaning, and the surface verbs apply as-is.
        let new_tab = Action::NewTab {
            cwd: None,
            cmd: None,
            profile: None,
        };
        assert_eq!(startup_action(&new_tab), new_tab);
        assert_eq!(startup_action(&Action::Show), Action::Show);
    }

    #[test]
    fn a_first_launch_quit_exits_zero_instead_of_booting() {
        // The tray spec's quit ruling: `dropterm quit` with no running
        // instance has nothing to act on and nothing to forward into —
        // the first launch exits 0 with one line, never a boot and
        // never a fabricated start. The verb survives the startup
        // dispatch unchanged (never degraded to a summoning Toggle);
        // the exit decision itself is `first_launch_exits_zero`'s.
        assert!(first_launch_exits_zero(&Action::Quit));
        assert!(!first_launch_exits_zero(&Action::Toggle));
        assert!(!first_launch_exits_zero(&Action::Show));
        assert!(!first_launch_exits_zero(&Action::Hide));
        assert!(!first_launch_exits_zero(&Action::NewTab {
            cwd: None,
            cmd: None,
            profile: None
        }));
        assert_eq!(
            startup_action(&Action::Quit),
            Action::Quit,
            "the startup dispatch never turns a quit into a summon"
        );
    }

    #[test]
    fn a_malformed_forward_degrades_to_none() {
        // Words clap rejects yield None, which the dbus decode turns
        // into a plain toggle — never an error surface (here, a bad
        // --tab-index).
        let words: Vec<String> = ["close-tab", "--tab-index", "0"]
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(parse_forwarded_action(&words), None);
    }

    /// Door one (scheme-registration): a launch holding the links
    /// another program sent parses to the URI words, which become one
    /// action carrying all of them, in their order; a verb cannot ride
    /// beside them.
    #[test]
    fn uri_words_become_the_link_action() {
        let one = "dropterm://dropterm.toggle_status_bar";
        let args =
            Args::try_parse_from(["dropterm", one]).expect("a bare launch with a link parses");
        assert_eq!(args.uris, [one]);
        assert_eq!(args.action, None, "the words carry no verb");
        assert_eq!(
            uri_action(&args.uris),
            Some(Action::OpenLinks {
                uris: vec![one.to_owned()]
            })
        );

        let two = "dropterm://agent.ping?x=1";
        let three = "dropterm://dropterm.scheme:Dracula";
        let args =
            Args::try_parse_from(["dropterm", one, two, three]).expect("several links parse");
        assert_eq!(
            uri_action(&args.uris),
            Some(Action::OpenLinks {
                uris: vec![one.to_owned(), two.to_owned(), three.to_owned()]
            })
        );
        assert_eq!(
            Action::OpenLinks { uris: Vec::new() }.to_string(),
            "open-links"
        );

        // A verb never rides beside the links: after a link its name
        // is only a word, dropped as any other; before one, clap
        // refuses the launch.
        let verb_after = Args::try_parse_from(["dropterm", one, "show"])
            .expect("a verb's name after a link is a word here");
        assert_eq!(verb_after.uris, [one, "show"]);
        assert_eq!(verb_after.action, None);
        assert_eq!(
            uri_action(&verb_after.uris),
            Some(Action::OpenLinks {
                uris: vec![one.to_owned()]
            })
        );
        assert!(Args::try_parse_from(["dropterm", "show", one]).is_err());
        assert!(Args::try_parse_from(["dropterm", "--is-visible", one]).is_err());
    }

    /// A word that is no `dropterm://` link is dropped, at one line
    /// each, and the links around it still forward; words with no link
    /// among them make no action, and the launch is the bare one. The
    /// receiving side reads the same links out of the wire's words.
    #[test]
    fn uri_words_filter_to_dropterm_links() {
        let words = |words: &[&str]| {
            words
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        let first = "dropterm://dropterm.toggle_status_bar";
        let second = "dropterm://agent.ping";
        assert_eq!(
            uri_action(&words(&[
                "https://example.org",
                first,
                "DROPTERM://dropterm.show",
                second,
                "show"
            ])),
            Some(Action::OpenLinks {
                uris: vec![first.to_owned(), second.to_owned()]
            })
        );
        assert_eq!(uri_action(&words(&["show", "https://example.org"])), None);
        assert_eq!(uri_action(&[]), None);
        assert_eq!(
            parse_forwarded_action(&words(&["open-links", "https://example.org", first])),
            Some(Action::OpenLinks {
                uris: vec![first.to_owned()]
            })
        );
    }

    /// A link sent with no running instance is dropped, never queued
    /// into a boot: the launch starts plain, the tab verbs' own
    /// degradation (scheme-registration, criterion 7).
    #[test]
    fn a_link_launch_with_no_instance_starts_plain() {
        let links = Action::OpenLinks {
            uris: vec!["dropterm://dropterm.toggle_status_bar".to_owned()],
        };
        assert_eq!(startup_action(&links), Action::Toggle);
        assert!(
            !first_launch_exits_zero(&links),
            "the launch boots; the links are what drop"
        );
    }

    // ── the hidden boot (mac-login): the login entry's word ──

    /// `--hidden` parses alone, and a bare launch without it is not
    /// hidden.
    #[test]
    fn the_hidden_flag_parses_alone() {
        let hidden = Args::try_parse_from(["dropterm", "--hidden"]).expect("the flag parses bare");
        assert!(hidden.hidden);
        assert_eq!(hidden.action, None);
        assert!(
            !Args::parse_from(["dropterm"]).hidden,
            "a bare launch is not hidden"
        );
    }

    /// The hidden boot takes no second word, and the parse says so:
    /// the query, a verb, a bare word, and a link are all refused
    /// beside `--hidden`, in either order. Once a flag appears clap
    /// routes bare words to the URI positional instead of resolving a
    /// subcommand (probed against the built binary: `--is-visible show`
    /// refuses on the URI conflict, not a verb's), so that positional's
    /// conflict with the flag is what refuses a word — and the login
    /// entry's own `argv` carries none to refuse.
    #[test]
    fn the_hidden_flag_refuses_every_pairing_at_parse() {
        for argv in [
            ["dropterm", "--hidden", "--is-visible"],
            ["dropterm", "--is-visible", "--hidden"],
            ["dropterm", "--hidden", "show"],
            ["dropterm", "show", "--hidden"],
            ["dropterm", "--hidden", "foo"],
            ["dropterm", "foo", "--hidden"],
            ["dropterm", "--hidden", "dropterm://dropterm.show"],
            ["dropterm", "dropterm://dropterm.show", "--hidden"],
        ] {
            assert!(
                Args::try_parse_from(argv).is_err(),
                "{argv:?} must not parse: the hidden boot takes no second word"
            );
        }
    }

    /// A hidden boot applies no startup action: the listener rests
    /// Hidden — the machine's own resting state — registers the summon
    /// key, and summons nothing. A launch without the flag keeps
    /// `startup_action`'s answer whole.
    #[test]
    fn the_hidden_boot_suppresses_the_startup_toggle() {
        assert_eq!(startup_application(true, &Action::Toggle), None);
        assert_eq!(startup_application(true, &Action::Show), None);
        assert_eq!(
            startup_application(false, &Action::Toggle),
            Some(Action::Toggle)
        );
        assert_eq!(
            startup_application(false, &Action::Show),
            Some(Action::Show)
        );
    }

    /// The login entry's `argv` parses: the executable is `argv[0]`
    /// and `--hidden` is the one word after it — the shape both
    /// launchers hand over (the Run key's value, word-split by Windows;
    /// launchd's `ProgramArguments` array, never split). Before the
    /// flag existed clap refused it, and the Windows entry had been
    /// dead since it shipped (windows-hotkey P57); the pin is that
    /// bug's regression, with no word left over.
    #[test]
    fn the_login_entry_argv_parses_hidden_with_no_other_word() {
        let line = crate::start_at_login::command_line(std::path::Path::new(
            r"C:\Program Files\DropTerm\dropterm.exe",
        ));
        let (program, switch) = line.rsplit_once(' ').expect("the value is two words");
        let args = Args::try_parse_from([program.trim_matches('"'), switch])
            .expect("the entry's argv parses");
        assert!(args.hidden);
        assert_eq!(args.action, None);
        assert!(args.uris.is_empty(), "no word is left over");
    }

    // ── the plugin verbs (plugin-verbs chunk): parse/dispatch pins ──

    /// `plugin validate` parses bare (the config dir's plugins/ is
    /// then the default root) and with an explicit DIR.
    #[test]
    fn plugins_verb_validate_parses_with_and_without_a_dir() {
        let bare =
            Args::try_parse_from(["dropterm", "plugin", "validate"]).expect("bare validate parses");
        assert_eq!(
            bare.action,
            Some(Action::Plugin {
                command: PluginCommand::Validate { dir: None }
            })
        );
        let with_dir = Args::try_parse_from(["dropterm", "plugin", "validate", "/tmp/plugins"])
            .expect("validate DIR parses");
        assert_eq!(
            with_dir.action,
            Some(Action::Plugin {
                command: PluginCommand::Validate {
                    dir: Some("/tmp/plugins".into())
                }
            })
        );
    }

    /// `plugin docs` parses bare — no arguments.
    #[test]
    fn plugins_verb_docs_parses_bare() {
        let docs = Args::try_parse_from(["dropterm", "plugin", "docs"]).expect("docs parses");
        assert_eq!(
            docs.action,
            Some(Action::Plugin {
                command: PluginCommand::Docs
            })
        );
    }

    /// `plugin install` parses its SOURCE positional and every flag,
    /// with and without the explicit DIR root.
    #[test]
    fn plugins_verb_install_parses_source_flags_and_root() {
        let bare = Args::try_parse_from(["dropterm", "plugin", "install", "/tmp/my-plugin"])
            .expect("bare install parses");
        assert_eq!(
            bare.action,
            Some(Action::Plugin {
                command: PluginCommand::Install {
                    source: "/tmp/my-plugin".to_string(),
                    dir: None,
                    link: false,
                    force: false,
                    yes: false,
                    ref_: None,
                }
            })
        );
        let full = Args::try_parse_from([
            "dropterm",
            "plugin",
            "install",
            "--link",
            "--force",
            "--yes",
            "--ref",
            "v1.2",
            "/tmp/my-plugin",
            "/tmp/root",
        ])
        .expect("fully flagged install parses");
        assert_eq!(
            full.action,
            Some(Action::Plugin {
                command: PluginCommand::Install {
                    source: "/tmp/my-plugin".to_string(),
                    dir: Some("/tmp/root".into()),
                    link: true,
                    force: true,
                    yes: true,
                    ref_: Some("v1.2".to_string()),
                }
            })
        );
    }

    /// `plugin list` parses with and without the DIR root.
    #[test]
    fn plugins_verb_list_parses_with_and_without_a_dir() {
        let bare = Args::try_parse_from(["dropterm", "plugin", "list"]).expect("bare list parses");
        assert_eq!(
            bare.action,
            Some(Action::Plugin {
                command: PluginCommand::List { dir: None }
            })
        );
        let with_dir = Args::try_parse_from(["dropterm", "plugin", "list", "/tmp/plugins"])
            .expect("list DIR parses");
        assert_eq!(
            with_dir.action,
            Some(Action::Plugin {
                command: PluginCommand::List {
                    dir: Some("/tmp/plugins".into())
                }
            })
        );
    }

    /// `plugin uninstall` parses its ID positional, `--yes`, and the
    /// DIR root.
    #[test]
    fn plugins_verb_uninstall_parses_id_yes_and_root() {
        let bare =
            Args::try_parse_from(["dropterm", "plugin", "uninstall", "git"]).expect("parses");
        assert_eq!(
            bare.action,
            Some(Action::Plugin {
                command: PluginCommand::Uninstall {
                    id: "git".to_string(),
                    dir: None,
                    yes: false,
                }
            })
        );
        let full = Args::try_parse_from([
            "dropterm",
            "plugin",
            "uninstall",
            "--yes",
            "git",
            "/tmp/root",
        ])
        .expect("fully flagged uninstall parses");
        assert_eq!(
            full.action,
            Some(Action::Plugin {
                command: PluginCommand::Uninstall {
                    id: "git".to_string(),
                    dir: Some("/tmp/root".into()),
                    yes: true,
                }
            })
        );
    }

    /// The manager verbs ride the plugin verb's wire contract: the
    /// Display name covers the whole `plugin` verb, the encoder
    /// forwards no payload for them, and their own exit code — not a
    /// bare first-launch exit-zero — is the contract's.
    #[test]
    fn plugins_manager_verbs_never_forward_and_own_their_exit() {
        for command in [
            PluginCommand::Install {
                source: "/tmp/my-plugin".to_string(),
                dir: None,
                link: false,
                force: false,
                yes: false,
                ref_: None,
            },
            PluginCommand::List { dir: None },
            PluginCommand::Uninstall {
                id: "git".to_string(),
                dir: None,
                yes: false,
            },
        ] {
            let action = Action::Plugin { command };
            assert_eq!(action.to_string(), "plugin");
            assert!(forward_words(&action).is_empty());
            assert!(
                !first_launch_exits_zero(&action),
                "the verb's own exit code is the contract's"
            );
        }
    }

    /// `plugin` alone is rejected (a subcommand is required), the
    /// verb's wire name is stable, and — though the verbs exit before
    /// any forwarding happens — the encoder's catch-all forwards no
    /// payload for them.
    #[test]
    fn plugins_verb_never_carries_a_forwarded_payload() {
        assert!(Args::try_parse_from(["dropterm", "plugin"]).is_err());
        let action = Action::Plugin {
            command: PluginCommand::Docs,
        };
        assert_eq!(action.to_string(), "plugin");
        assert!(forward_words(&action).is_empty());
        assert!(
            !first_launch_exits_zero(&action),
            "the verb's own exit code is the contract's"
        );
    }

    #[test]
    fn forwarded_actions_survive_the_dbus_round_trip() {
        // The second launch serializes the action as its Display name
        // plus forward_words' payload; the running instance
        // reconstructs it through parse_forwarded_action. Every
        // action must survive exactly, serialized by the real encoder
        // — no hand-rolled words.
        let actions = [
            Action::Toggle,
            Action::Show,
            Action::Hide,
            Action::Quit,
            Action::NewTab {
                cwd: None,
                cmd: None,
                profile: None,
            },
            Action::NewTab {
                cwd: Some("/tmp".into()),
                cmd: None,
                profile: None,
            },
            Action::NewTab {
                cwd: None,
                cmd: Some("htop".to_string()),
                profile: None,
            },
            Action::NewTab {
                cwd: Some("/tmp".into()),
                cmd: Some("htop -u root".to_string()),
                profile: None,
            },
            Action::NewTab {
                cwd: None,
                cmd: None,
                profile: Some("ssh-web".to_string()),
            },
            Action::NewTab {
                cwd: Some("/tmp".into()),
                cmd: None,
                profile: Some("ssh-web".to_string()),
            },
            Action::CloseTab { tab_index: None },
            Action::CloseTab { tab_index: Some(2) },
            Action::SelectTab { index: 1 },
            Action::SelectTab { index: 3 },
            Action::RenameTab {
                title: "work".to_string(),
                tab_index: None,
            },
            Action::RenameTab {
                title: String::new(),
                tab_index: None,
            },
            Action::RenameTab {
                title: "logs".to_string(),
                tab_index: Some(3),
            },
            Action::DuplicateTab { tab_index: None },
            Action::DuplicateTab { tab_index: Some(2) },
            Action::SwitchProfileTab {
                profile: "htop".to_string(),
                tab_index: None,
            },
            Action::SwitchProfileTab {
                profile: "ssh-web".to_string(),
                tab_index: Some(2),
            },
            Action::OpenLinks {
                uris: vec![
                    "dropterm://dropterm.toggle_status_bar".to_string(),
                    "dropterm://agent.ping?x=1".to_string(),
                ],
            },
            // The links' action with no link left is still itself: an
            // empty one, which opens nothing, never the toggle a
            // malformed payload degrades to.
            Action::OpenLinks { uris: Vec::new() },
        ];
        for action in actions {
            let words = std::iter::once(action.to_string())
                .chain(forward_words(&action))
                .collect::<Vec<String>>();
            assert_eq!(parse_forwarded_action(&words), Some(action));
        }
    }

    /// The sidecar's declared names, every depth: subcommand names
    /// under `subcommands`, and long flag names under `options` (a
    /// name may be one string or a list of forms; only the `--` long
    /// forms seat — short aliases are recognized-never-offered).
    fn sidecar_names(value: &serde_json::Value, subs: &mut Vec<String>, flags: &mut Vec<String>) {
        if let Some(list) = value.get("subcommands").and_then(|v| v.as_array()) {
            for sub in list {
                if let Some(name) = sub.get("name").and_then(|v| v.as_str()) {
                    subs.push(name.to_string());
                    sidecar_names(sub, subs, flags);
                }
            }
        }
        if let Some(list) = value.get("options").and_then(|v| v.as_array()) {
            for flag in list {
                let forms: Vec<&str> = match flag.get("name") {
                    Some(serde_json::Value::String(text)) => vec![text.as_str()],
                    Some(serde_json::Value::Array(forms)) => {
                        forms.iter().filter_map(|v| v.as_str()).collect()
                    }
                    _ => vec![],
                };
                for form in forms.into_iter().filter(|form| form.starts_with("--")) {
                    flags.push(form.trim_start_matches('-').to_string());
                }
            }
        }
    }

    /// The clap surface's declared names, every depth: subcommand
    /// names and long flags. `root` includes the auto `--help` and
    /// `--version` (the sidecar's root entries); at subcommand depth
    /// they are clap's own noise, not part of the declared surface.
    fn clap_surface(
        command: &clap::Command,
        root: bool,
        subs: &mut Vec<String>,
        flags: &mut Vec<String>,
    ) {
        for sub in command.get_subcommands() {
            // clap auto-seats `help` beside the derived verbs; the
            // sidecar does not list it and no gate rides on it.
            if sub.get_name() == "help" {
                continue;
            }
            subs.push(sub.get_name().to_string());
            clap_surface(sub, false, subs, flags);
        }
        for arg in command.get_arguments() {
            let auto = matches!(arg.get_id().as_str(), "help" | "version");
            if (root || !auto)
                && let Some(long) = arg.get_long()
            {
                flags.push(long.to_string());
            }
        }
    }

    /// The completions sidecar (suggest-corpus): clap is the one truth
    /// for this surface, and `scripts/completions-dropterm.json` — the
    /// extractor's input for the core tier's `dropterm` entry — is the
    /// derived shadow. The gate runs both directions: a verb or flag
    /// added here without the sidecar fails by name, and a sidecar
    /// name clap no longer speaks fails too. Positional argument names
    /// are excluded by design (clap's ids and the fig-format display
    /// names never agreed); short-form flag aliases are
    /// recognized-never-offered and ride no gate.
    #[test]
    fn the_suggest_sidecar_tracks_the_clap_surface() {
        use clap::CommandFactory;

        let sidecar: serde_json::Value =
            serde_json::from_str(include_str!("../../scripts/completions-dropterm.json"))
                .expect("the sidecar parses as JSON");

        let mut command = Args::command();
        command.build();
        let mut clap_subs = Vec::new();
        let mut clap_flags = Vec::new();
        clap_surface(&command, true, &mut clap_subs, &mut clap_flags);
        let mut side_subs = Vec::new();
        let mut side_flags = Vec::new();
        sidecar_names(&sidecar, &mut side_subs, &mut side_flags);

        for name in &clap_subs {
            assert!(
                side_subs.contains(name),
                "the sidecar misses the subcommand '{name}' — update \
                 scripts/completions-dropterm.json and regenerate data/"
            );
        }
        for name in &side_subs {
            assert!(
                clap_subs.contains(name),
                "the sidecar declares '{name}', a subcommand the clap surface does not speak"
            );
        }
        for name in &clap_flags {
            assert!(
                side_flags.contains(name),
                "the sidecar misses the flag '--{name}' — update \
                 scripts/completions-dropterm.json and regenerate data/"
            );
        }
        for name in &side_flags {
            assert!(
                clap_flags.contains(name),
                "the sidecar declares '--{name}', a flag the clap surface does not speak"
            );
        }
    }
}
