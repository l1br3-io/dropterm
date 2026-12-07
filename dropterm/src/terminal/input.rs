// SPDX-License-Identifier: GPL-3.0-only

//! The input halves (gpui-terminal Task 2): GPUI keystrokes through
//! core's keybind model (the default chords plus the
//! `custom_key_binds` overlay) to the pane's actions, and the
//! key-to-bytes translation the libcosmic widget owns — both pure
//! over GPUI's keystroke data, headless-tested. The pointer half
//! lives in the view.
//!
//! The action set is this slice's: clipboard, selection,
//! scrollback-clearing, zoom, and the surface hide. The tab, menu,
//! settings, and completion actions arrive with their own slices;
//! their chords stay unbound here, falling through to the shell
//! exactly as an unbound chord does in the libcosmic build.

use std::collections::{BTreeMap, HashMap, HashSet};

use dropterm::core::keybinds::{Binding, ModifierName};
use gpui::{Keystroke, Modifiers};

/// The pane's actions — the terminal-view slice of the libcosmic
/// frontend's `Action` set, the same stable ids.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum TermAction {
    Copy,
    CopyPrimary,
    Paste,
    PastePrimary,
    SelectAll,
    ClearScrollback,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Hide,
    /// Scroll the viewport to the bottom (`Ctrl+Shift+End`) — the
    /// status band's scrolled chip's jump verb as a chord, the same
    /// engine call the chip's click routes.
    ScrollToBottom,
    // The shell-owned family (the keyboard route the menus always
    // had — the reference app's whole table, wired through the
    // pane's key handler because the pane is where every keystroke
    // lands): each verb hands up to the shell's own funnels, the
    // ones the menus call; the pane owns only the match.
    NewTab,
    NewTabHome,
    DuplicateTab,
    CloseTab,
    RenameTab,
    NextTab,
    PrevTab,
    MoveTabLeft,
    MoveTabRight,
    /// Activate tab N (1-based, 1..=9 — 0 is [`Self::ActivateLastTab`]).
    ActivateTab(u8),
    ActivateLastTab,
    Settings,
    ImagesPanel,
    ToggleStatusBar,
    /// Show or hide the band `id` (panel-bands ruling 15): a shell
    /// verb like the rail's toggle. A plugin's band ships unbound
    /// under `toggle_band_<id>`, and a withdrawn band's id still
    /// parses, so the press reaches the shell, which answers with one
    /// line. The tab strip's own row, `toggle_tab_strip`, ships bound
    /// on `Ctrl+Shift+J`.
    ToggleBand(String),
    /// Summon the Panel `id` (panel-float decision 15): a shell verb
    /// like the band's toggle, shipped unbound. Its id is
    /// `panel/<id>`, and a gone Panel's id still parses, so the press
    /// reaches the shell, which answers with one line.
    PanelSummon(String),
    /// Stand or remove the side panel (rail-settings spec): a shell
    /// verb like the band's toggle, shipped unbound.
    TogglePanelRail,
    /// Stand or remove the left side panel (left-rail spec): the right
    /// rail's toggle's shape, a shell verb shipped unbound.
    ToggleLeftRail,
    /// A script-registered command, dispatched by id through the same
    /// pane action path as every builtin verb (the `script/<name>`
    /// namespace in `action_id`, script-commands spec). Execution is
    /// a fire-and-forget host call the shell sends — no reply arm;
    /// the handler's powers are the runtime's full trust plus
    /// `dropterm.send_text`.
    ScriptCommand(String),
    /// Open or dismiss the command palette (`Ctrl+Shift+P`) — the
    /// shell-owned toggle (command-palette spec): the verb hands up
    /// like every shell verb, the shell decides open vs. dismiss.
    CommandPalette,
    /// Open or dismiss the link picker (`Ctrl+Shift+E`), the
    /// shell-owned toggle's shape again (link-picker spec): the list
    /// of every link on the visible screen, its Enter opening through
    /// the one open path.
    LinkPicker,
    /// End the event loop — the palette's Quit row and the context
    /// menu's Quit `DropTerm` hand up here; the shell queues the tray
    /// Quit's verb, so the session persists first. Ships with no
    /// default chord (the registry row is unbound).
    Quit,
}

impl TermAction {
    /// Whether the verb belongs to the shell (its funnels are the
    /// menus' own) rather than the pane — the key handler's routing
    /// gate between `perform_action` and the shell handoff.
    pub(crate) fn is_shell_verb(&self) -> bool {
        matches!(
            self,
            TermAction::NewTab
                | TermAction::NewTabHome
                | TermAction::DuplicateTab
                | TermAction::CloseTab
                | TermAction::RenameTab
                | TermAction::NextTab
                | TermAction::PrevTab
                | TermAction::MoveTabLeft
                | TermAction::MoveTabRight
                | TermAction::ActivateTab(_)
                | TermAction::ActivateLastTab
                | TermAction::Settings
                | TermAction::ImagesPanel
                | TermAction::ToggleStatusBar
                | TermAction::ToggleBand(_)
                | TermAction::PanelSummon(_)
                | TermAction::TogglePanelRail
                | TermAction::ToggleLeftRail
                | TermAction::ScriptCommand(_)
                | TermAction::CommandPalette
                | TermAction::LinkPicker
                | TermAction::Quit
        )
    }
}

/// The stable string id of an action — the `custom_key_binds` key,
/// identical to the libcosmic frontend's ids (the file-format
/// contract one id set across frontends). The numbered seats are
/// per-slot ids (`activate_tab_1` … `activate_tab_9`) and resolve
/// through [`activate_slot_id`]; the payload form carries no single
/// id, so it answers `None`. A script command's id is its slug under
/// core keybinds' `script/` namespace (owned — a command name is
/// runtime state).
// Not consumed outside the tests yet: the id vocabulary's other
// consumers (the settings editor) arrive with their slice, and the
// round-trip test holds the contract until then.
#[allow(dead_code)]
pub(crate) fn action_id(action: &TermAction) -> Option<String> {
    match action {
        TermAction::Copy => Some("copy".into()),
        TermAction::CopyPrimary => Some("copy_primary".into()),
        TermAction::Paste => Some("paste".into()),
        TermAction::PastePrimary => Some("paste_primary".into()),
        TermAction::SelectAll => Some("select_all".into()),
        TermAction::ClearScrollback => Some("clear_scrollback".into()),
        TermAction::ZoomIn => Some("zoom_in".into()),
        TermAction::ZoomOut => Some("zoom_out".into()),
        TermAction::ZoomReset => Some("zoom_reset".into()),
        TermAction::Hide => Some("hide".into()),
        TermAction::ScrollToBottom => Some("scroll_to_bottom".into()),
        TermAction::NewTab => Some("new_tab".into()),
        TermAction::NewTabHome => Some("new_tab_home".into()),
        TermAction::DuplicateTab => Some("duplicate_tab".into()),
        TermAction::CloseTab => Some("close_tab".into()),
        TermAction::RenameTab => Some("rename_tab".into()),
        TermAction::NextTab => Some("next_tab".into()),
        TermAction::PrevTab => Some("prev_tab".into()),
        TermAction::MoveTabLeft => Some("move_tab_left".into()),
        TermAction::MoveTabRight => Some("move_tab_right".into()),
        TermAction::ActivateTab(_) => None,
        TermAction::ActivateLastTab => Some("activate_last_tab".into()),
        TermAction::Settings => Some("settings".into()),
        TermAction::ImagesPanel => Some("images_panel".into()),
        TermAction::ToggleStatusBar => Some("toggle_status_bar".into()),
        TermAction::ToggleBand(band) => {
            Some(if band == dropterm::core::plugins_manifest::SHELL_BAND_ID {
                "toggle_tab_strip".to_owned()
            } else {
                dropterm::core::keybinds::band_toggle_id(band)
            })
        }
        TermAction::PanelSummon(panel) => Some(dropterm::core::keybinds::panel_id(panel)),
        TermAction::TogglePanelRail => Some("toggle_panel_rail".into()),
        TermAction::ToggleLeftRail => Some("toggle_left_rail".into()),
        TermAction::ScriptCommand(name) => Some(dropterm::core::keybinds::script_command_id(name)),
        TermAction::CommandPalette => Some("command_palette".into()),
        TermAction::LinkPicker => Some("link_picker".into()),
        TermAction::Quit => Some("quit".into()),
    }
}

/// The numbered seat's per-slot id (`activate_tab_4` for seat 4).
#[cfg(test)]
pub(crate) fn activate_slot_id(slot: u8) -> String {
    format!("activate_tab_{slot}")
}

/// The action an id string resolves to, for the actions this slice
/// owns; `None` for anything else (a stale hand-edited entry). A
/// `script/<name>` id parses structurally — the namespace is
/// uncollidable with builtin ids (core keybinds' pin) and a dead
/// command's binding stays live as a chord, its press resolving at
/// the host (script-commands spec).
pub(crate) fn action_from_id(id: &str) -> Option<TermAction> {
    match id {
        "copy" => Some(TermAction::Copy),
        "copy_primary" => Some(TermAction::CopyPrimary),
        "paste" => Some(TermAction::Paste),
        "paste_primary" => Some(TermAction::PastePrimary),
        "select_all" => Some(TermAction::SelectAll),
        "clear_scrollback" => Some(TermAction::ClearScrollback),
        "zoom_in" => Some(TermAction::ZoomIn),
        "zoom_out" => Some(TermAction::ZoomOut),
        "zoom_reset" => Some(TermAction::ZoomReset),
        "hide" => Some(TermAction::Hide),
        "scroll_to_bottom" => Some(TermAction::ScrollToBottom),
        "new_tab" => Some(TermAction::NewTab),
        "new_tab_home" => Some(TermAction::NewTabHome),
        "duplicate_tab" => Some(TermAction::DuplicateTab),
        "close_tab" => Some(TermAction::CloseTab),
        "rename_tab" => Some(TermAction::RenameTab),
        "next_tab" => Some(TermAction::NextTab),
        "prev_tab" => Some(TermAction::PrevTab),
        "move_tab_left" => Some(TermAction::MoveTabLeft),
        "move_tab_right" => Some(TermAction::MoveTabRight),
        "activate_last_tab" => Some(TermAction::ActivateLastTab),
        "settings" => Some(TermAction::Settings),
        "images_panel" => Some(TermAction::ImagesPanel),
        "toggle_status_bar" => Some(TermAction::ToggleStatusBar),
        "toggle_tab_strip" => Some(TermAction::ToggleBand(
            dropterm::core::plugins_manifest::SHELL_BAND_ID.to_owned(),
        )),
        "toggle_panel_rail" => Some(TermAction::TogglePanelRail),
        "toggle_left_rail" => Some(TermAction::ToggleLeftRail),
        "command_palette" => Some(TermAction::CommandPalette),
        "link_picker" => Some(TermAction::LinkPicker),
        "quit" => Some(TermAction::Quit),
        // The numbered seats (`activate_tab_1` … `activate_tab_9`);
        // a seat past 9 is not this table's.
        _ => {
            if let Some(slot) = id
                .strip_prefix("activate_tab_")
                .and_then(|slot| slot.parse::<u8>().ok())
                .filter(|slot| (1..=9).contains(slot))
            {
                return Some(TermAction::ActivateTab(slot));
            }
            // A band's toggle: the band's id under `toggle_band_`,
            // taken whole (the structural rule, the script namespace's).
            if let Some(band) = dropterm::core::keybinds::band_from_toggle_id(id) {
                return Some(TermAction::ToggleBand(band.to_owned()));
            }
            // A Panel's summon: the Panel's id under `panel/`, a slug
            // (live-or-dead is the shell's call).
            if let Some(panel) = dropterm::core::keybinds::panel_from_id(id) {
                return Some(TermAction::PanelSummon(panel.to_owned()));
            }
            // The script-command namespace: any non-empty slug
            // without the separator parses (the structural rule —
            // live-or-dead is the host's call).
            dropterm::core::keybinds::command_name_from_id(id)
                .filter(|name| !name.contains('/'))
                .map(|name| TermAction::ScriptCommand(name.to_owned()))
        }
    }
}

/// One runtime chord: the modifier state and the GPUI key name.
/// Equality is exact (the libcosmic `KeyBind`'s rule), so the
/// Shift-held forms of the zoom cluster are their own chords.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Chord {
    pub modifiers: Modifiers,
    pub key: String,
}

/// A chord builder for the defaults and the tests, in the
/// libcosmic vocabulary.
pub(crate) fn chord(modifiers: &[ModifierName], key: &str) -> Chord {
    let mut state = Modifiers::default();
    for modifier in modifiers {
        match modifier {
            ModifierName::Ctrl => state.control = true,
            ModifierName::Shift => state.shift = true,
            ModifierName::Alt => state.alt = true,
            ModifierName::Super => state.platform = true,
        }
    }
    Chord {
        modifiers: state,
        key: key.to_string(),
    }
}

/// The default chords this slice owns — the libcosmic frontend's
/// map filtered to the pane's actions (every default chord of an
/// unimplemented action stays absent, falling through to the shell).
pub(crate) fn default_key_binds() -> HashMap<Chord, TermAction> {
    let mut map = HashMap::new();
    let primary = dropterm::core::keybinds::PRIMARY_MODIFIER;
    let cs = &[primary, ModifierName::Shift];
    let p = &[primary];
    map.insert(chord(cs, "c"), TermAction::Copy);
    map.insert(chord(cs, "v"), TermAction::Paste);
    map.insert(
        chord(&[ModifierName::Shift], "insert"),
        TermAction::PastePrimary,
    );
    map.insert(chord(cs, "a"), TermAction::SelectAll);
    map.insert(chord(cs, "k"), TermAction::ClearScrollback);
    // The zoom cluster: the physical keys with primary modifier, their
    // Shift-held forms (kitty's bind, the layouts where `=` and `-`
    // survive Shift), and the literal plus chord.
    map.insert(chord(p, "="), TermAction::ZoomIn);
    map.insert(chord(p, "+"), TermAction::ZoomIn);
    map.insert(chord(cs, "+"), TermAction::ZoomIn);
    map.insert(chord(cs, "="), TermAction::ZoomIn);
    map.insert(chord(p, "-"), TermAction::ZoomOut);
    map.insert(chord(cs, "-"), TermAction::ZoomOut);
    map.insert(chord(p, "0"), TermAction::ZoomReset);
    map.insert(chord(cs, "q"), TermAction::Hide);
    map.insert(chord(cs, "end"), TermAction::ScrollToBottom);
    // The shell-owned family — the reference table's own defaults
    // (core `keybinds::BINDING_ROWS`), one chord for one verb, the
    // pane matching and the shell executing. The pair audit against
    // the pane's own fifteen above: every letter seat (t h d w r i
    // p b o j e) is fresh, the numbered seats ride Primary+Shift+1..9
    // with the last-tab seat on Primary+Shift+0 — all outside the
    // Primary-held 0/-/=/+ zoom cluster, whose Shift-held forms
    // carry only +/=/- — and the PageUp/Down
    // seats split by modifier exactly as the reference does —
    // Primary+PageUp/Down cycles, Primary+Shift+PageUp/Down moves, the
    // bare Shift+PageUp/Down scroll staying the translation's own.
    map.insert(chord(cs, "t"), TermAction::NewTab);
    map.insert(chord(cs, "h"), TermAction::NewTabHome);
    map.insert(chord(cs, "d"), TermAction::DuplicateTab);
    map.insert(chord(cs, "w"), TermAction::CloseTab);
    map.insert(chord(cs, "r"), TermAction::RenameTab);
    map.insert(chord(cs, "p"), TermAction::CommandPalette);
    map.insert(chord(p, "pagedown"), TermAction::NextTab);
    map.insert(chord(p, "tab"), TermAction::NextTab);
    map.insert(chord(p, "pageup"), TermAction::PrevTab);
    map.insert(chord(cs, "tab"), TermAction::PrevTab);
    map.insert(chord(cs, "pageup"), TermAction::MoveTabLeft);
    map.insert(chord(cs, "pagedown"), TermAction::MoveTabRight);
    for slot in 1..=9u8 {
        map.insert(chord(cs, &slot.to_string()), TermAction::ActivateTab(slot));
    }
    map.insert(chord(cs, "0"), TermAction::ActivateLastTab);
    map.insert(chord(cs, "i"), TermAction::Settings);
    map.insert(chord(cs, "o"), TermAction::ImagesPanel);
    // The link picker (link-picker spec), the palette's shape: the
    // shell decides open vs. dismiss.
    map.insert(chord(cs, "e"), TermAction::LinkPicker);
    map.insert(chord(cs, "b"), TermAction::ToggleStatusBar);
    // The tab bar's toggle is the strip band's own verb under its
    // registry row, the way back once the strip's menu hid it.
    map.insert(
        chord(cs, "j"),
        TermAction::ToggleBand(dropterm::core::plugins_manifest::SHELL_BAND_ID.to_owned()),
    );
    map
}

/// The config format's key name onto GPUI's — the persisted
/// vocabulary (`"C"`, `"PageUp"`, `"Space"`, `"Insert"`, …) onto the
/// platform's (`"c"`, `"pageup"`, `"space"`, `"insert"`, …). Single
/// ASCII letters canonicalize to lowercase (the default map's form;
/// `Chord`'s derived equality is case-sensitive while matching
/// presses arrive lowercase). The palette's chord chips read the
/// same table (one spelling authority per persisted name).
pub(crate) fn gpui_key_name(name: &str) -> String {
    let mapped = match name {
        "Insert" => "insert",
        "Delete" => "delete",
        "Home" => "home",
        "End" => "end",
        "PageUp" => "pageup",
        "PageDown" => "pagedown",
        "Tab" => "tab",
        "Backspace" => "backspace",
        "Enter" => "enter",
        "Escape" => "escape",
        "ArrowLeft" | "Left" => "left",
        "ArrowRight" | "Right" => "right",
        "ArrowUp" | "Up" => "up",
        "ArrowDown" | "Down" => "down",
        "Space" | "space" => "space",
        _ => return name.to_lowercase(),
    };
    mapped.to_string()
}

/// A persisted [`Binding`] as a runtime chord, or `None` for a
/// cleared entry (the empty key), which binds no chord.
fn to_chord(binding: &Binding) -> Option<Chord> {
    if binding.is_cleared() {
        return None;
    }
    Some(chord(&binding.modifiers, &gpui_key_name(&binding.key)))
}

/// The effective map the pane matches against: the defaults with
/// every customized action's chords replaced by its one custom
/// binding, the libcosmic `effective_key_binds` rule. A cleared
/// entry (the empty key) retires its action's defaults and binds
/// nothing in their place. Entries for actions this slice does not
/// own resolve to nothing and are skipped with a warn (their owners'
/// slices land their own defaults).
pub(crate) fn effective_key_binds(
    custom: &BTreeMap<String, Binding>,
) -> HashMap<Chord, TermAction> {
    let mut customized: Vec<(TermAction, Option<Chord>)> = Vec::new();
    for (id, binding) in custom {
        let Some(action) = action_from_id(id) else {
            println!("dropterm: ignoring custom key bind {id:?}: {binding:?}");
            continue;
        };
        customized.push((action, to_chord(binding)));
    }
    let retired: HashSet<TermAction> = customized
        .iter()
        .map(|(action, _)| action.clone())
        .collect();

    let mut binds = default_key_binds();
    binds.retain(|_, action| !retired.contains(action));
    for (action, pressed) in customized {
        if let Some(pressed) = pressed {
            binds.insert(pressed, action);
        }
    }
    binds
}

/// The digit a shifted glyph folds onto, or `None` when the key is
/// not a digit row glyph: the Linux keystroke spells the produced
/// character (`gpui_linux` folds the layout's keysym, so Shift+9
/// arrives as `(`), while the seats bind the digit names — and the
/// same spelling reaches the persisted bindings a Windows capture
/// wrote. The fold runs at the match, the zoom cluster's
/// multi-spelling answer expressed once instead of per chord.
fn shifted_glyph_digit(key: &str) -> Option<u8> {
    match key {
        "!" => Some(1),
        "@" => Some(2),
        "#" => Some(3),
        "$" => Some(4),
        "%" => Some(5),
        "^" => Some(6),
        "&" => Some(7),
        "*" => Some(8),
        "(" => Some(9),
        ")" => Some(0),
        _ => None,
    }
}

/// The digit a numbered-seat chord carries (`Ctrl+Shift+N`, `0` the
/// last tab), or `None` for any other chord shape: the platform's
/// primary modifier plus Shift over a digit key, nothing else held —
/// the only shape the glyph fold serves.
fn numbered_seat_digit(chord: &Chord) -> Option<u8> {
    if !chord.modifiers.shift || chord.modifiers.alt {
        return None;
    }
    let (primary, secondary) = if cfg!(target_os = "macos") {
        (chord.modifiers.platform, chord.modifiers.control)
    } else {
        (chord.modifiers.control, chord.modifiers.platform)
    };
    if !primary || secondary {
        return None;
    }
    chord.key.parse::<u8>().ok().filter(|digit| *digit <= 9)
}

/// Whether a keystroke matches a chord: exact on the four binding
/// modifiers and the key name (function is not a binding modifier),
/// with one platform fold over the numbered seats. The Linux
/// keystroke not only spells the produced glyph — it also consumes
/// the shift bit once shift produced it (the dev trace: Ctrl+Shift+1
/// arrives as key `!`, `shift=false`), so no modifier-set equality
/// can ever pair the press with its Ctrl+Shift+digit chord. The fold
/// keys the glyph back onto the seat's digit over the primary
/// modifier, however the platform reports shift — and only there:
/// the bare digit (Ctrl+2, the shell's byte) and the typed glyph
/// (`!` with no modifier) never fold.
pub(crate) fn chord_matches(chord: &Chord, keystroke: &Keystroke) -> bool {
    let m = &keystroke.modifiers;
    let state = Modifiers {
        control: m.control,
        shift: m.shift,
        alt: m.alt,
        platform: m.platform,
        function: false,
    };
    if state == chord.modifiers && keystroke.key == chord.key {
        return true;
    }
    numbered_seat_digit(chord).is_some_and(|digit| {
        let (primary, secondary) = if cfg!(target_os = "macos") {
            (m.platform, m.control)
        } else {
            (m.control, m.platform)
        };
        primary && !secondary && !m.alt && shifted_glyph_digit(&keystroke.key) == Some(digit)
    })
}

/// The action a keystroke fires, if any — the entry the view's key
/// handler consults before the byte translation (a matched action
/// swallows the press).
pub(crate) fn matched_action(
    key_binds: &HashMap<Chord, TermAction>,
    keystroke: &Keystroke,
) -> Option<TermAction> {
    key_binds
        .iter()
        .find(|(chord, _)| chord_matches(chord, keystroke))
        .map(|(_, action)| action.clone())
}

/// What one keystroke becomes on the pane: bytes for the PTY, an
/// action, or nothing (swallowed or unmapped).
#[derive(Debug, Clone)]
pub(crate) enum KeyInput {
    /// Bytes for the PTY.
    Bytes(Vec<u8>),
    /// The matched action — the press is the app's, not the shell's.
    Action(TermAction),
    /// The press maps to nothing the pane sends (a bare Super chord,
    /// the app's own Escape-with-selection case): swallowed.
    Swallowed,
    /// A scroll the keys themselves ask for (Shift+PageUp/Down,
    /// Shift+Home/End — the libcosmic widget's own special cases).
    Scroll(dropterm::core::terminal::TerminalScroll),
}

/// The terminal mode flags the translation consults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyModes {
    pub app_cursor: bool,
    pub has_selection: bool,
}

/// Translate one keystroke, the libcosmic widget's mapping onto
/// GPUI's keystroke shape. A matched chord fires its action; the
/// named keys carry their CSI/SS3 sequences with the xterm modifier
/// number; Escape cancels a selection before it ever reaches the
/// shell; character keys follow the ctrl/alt/shift rules (including
/// Ctrl+Space's NUL and Ctrl+Shift+`_`'s 0x1F).
/// One mapping table in one function: the xterm rules read together
/// or not at all (the libcosmic widget's own shape — splitting the
/// named-key table from the modifier rules scatters one protocol).
#[expect(
    clippy::too_many_lines,
    reason = "the xterm key translation is one protocol table; the named-key arm and the modifier arms read together"
)]
pub(crate) fn translate(
    keystroke: &Keystroke,
    binds: &HashMap<Chord, TermAction>,
    modes: KeyModes,
) -> KeyInput {
    // The keybind swallow first: a matched action owns the press.
    if let Some(action) = matched_action(binds, keystroke) {
        return KeyInput::Action(action);
    }

    let modifiers = &keystroke.modifiers;
    let mod_no = modifier_number(*modifiers);
    let alt_prefix = if modifiers.alt { "\x1b" } else { "" };
    let key = keystroke.key.as_str();

    // The named keys.
    let named = match key {
        "insert" => Some(csi("2", "~", mod_no)),
        "delete" => Some(csi("3", "~", mod_no)),
        "pageup" => {
            if modifiers.shift {
                return KeyInput::Scroll(dropterm::core::terminal::TerminalScroll::PageUp);
            }
            Some(csi("5", "~", mod_no))
        }
        "pagedown" => {
            if modifiers.shift {
                return KeyInput::Scroll(dropterm::core::terminal::TerminalScroll::PageDown);
            }
            Some(csi("6", "~", mod_no))
        }
        "end" => {
            if modifiers.shift {
                return KeyInput::Scroll(dropterm::core::terminal::TerminalScroll::Bottom);
            }
            Some(if modes.app_cursor {
                ss3("F", mod_no)
            } else {
                csi2("F", mod_no)
            })
        }
        "home" => {
            if modifiers.shift {
                return KeyInput::Scroll(dropterm::core::terminal::TerminalScroll::Top);
            }
            Some(if modes.app_cursor {
                ss3("H", mod_no)
            } else {
                csi2("H", mod_no)
            })
        }
        "up" => Some(arrow("A", modes.app_cursor, mod_no)),
        "down" => Some(arrow("B", modes.app_cursor, mod_no)),
        "right" => Some(arrow("C", modes.app_cursor, mod_no)),
        "left" => Some(arrow("D", modes.app_cursor, mod_no)),
        "f1" => Some(ss3("P", mod_no)),
        "f2" => Some(ss3("Q", mod_no)),
        "f3" => Some(ss3("R", mod_no)),
        "f4" => Some(ss3("S", mod_no)),
        "f5" => Some(csi("15", "~", mod_no)),
        "f6" => Some(csi("17", "~", mod_no)),
        "f7" => Some(csi("18", "~", mod_no)),
        "f8" => Some(csi("19", "~", mod_no)),
        "f9" => Some(csi("20", "~", mod_no)),
        "f10" => Some(csi("21", "~", mod_no)),
        "f11" => Some(csi("23", "~", mod_no)),
        "f12" => Some(csi("24", "~", mod_no)),
        "backspace" => Some(
            format!(
                "{alt_prefix}{}",
                if modifiers.control { "\x08" } else { "\x7f" }
            )
            .into_bytes(),
        ),
        "enter" => Some(format!("{alt_prefix}\r").into_bytes()),
        "escape" => {
            // Escape with any modifier cancels a selection first;
            // with none standing it is the shell's own byte.
            if modes.has_selection {
                return KeyInput::Swallowed;
            }
            Some(format!("{alt_prefix}\x1b").into_bytes())
        }
        "tab" => Some(
            format!(
                "{alt_prefix}{}",
                if modifiers.shift { "\x1b[Z" } else { "\x09" }
            )
            .into_bytes(),
        ),
        _ => None,
    };
    if let Some(bytes) = named {
        return KeyInput::Bytes(bytes);
    }

    // The character keys: `key` is the lowercase printed key,
    // `key_char` the typed character (Shift's case, Alt's symbol)
    // — where the platform reports one. Real hardware reports
    // `None` for every modified press (the rig's synthesized keys
    // always carried it, so the walks never met this shape — the
    // first `just dev` hardware loop's catch): Ctrl and Alt still
    // own the press, so the character derives from `key` itself
    // through [`bare_key_char`]. Shift-held presses guess nothing —
    // the typed case is the layout's, never ours.
    let typed = keystroke
        .key_char
        .as_deref()
        .and_then(|c| c.chars().next())
        .or_else(|| bare_key_char(key, *modifiers));
    match (
        modifiers.platform,
        modifiers.control,
        modifiers.alt,
        modifiers.shift,
    ) {
        // Super chords are never the shell's.
        (true, _, _, _) => KeyInput::Swallowed,
        // Ctrl+Alt: the control-character or literal pairing,
        // ESC-prefixed.
        (false, true, true, _) => {
            if let Some(typed) = typed
                && (!typed.is_control() || (u32::from(typed) < 32))
            {
                let mut buf = vec![0x1b];
                let mut char_buf = [0; 4];
                buf.extend_from_slice(typed.encode_utf8(&mut char_buf).as_bytes());
                KeyInput::Bytes(buf)
            } else {
                KeyInput::Swallowed
            }
        }
        // Ctrl (no shift): the typed control character itself
        // (Ctrl-A's 0x01 — the platform carries the control code in
        // `key_char` while `key` holds the printed letter, and the
        // key_char-less press derives the same code from `key`).
        (false, true, false, false) => {
            if let Some(typed) = typed
                && typed.is_control()
            {
                let mut buf = [0; 4];
                KeyInput::Bytes(typed.encode_utf8(&mut buf).as_bytes().to_vec())
            } else {
                KeyInput::Swallowed
            }
        }
        // Ctrl+Shift: the one pairing the libcosmic build honors —
        // Ctrl+Shift+_ sends 0x1F (xterm's rule; bare Ctrl+_ is the
        // same byte through the control-character path above on the
        // layouts where `_` survives Shift-less). The arm reads
        // `key`, never `key_char`, so it stands on the key_char-less
        // platform shape too.
        (false, true, false, true) => {
            if keystroke.key == "_" {
                KeyInput::Bytes(b"\x1f".to_vec())
            } else {
                KeyInput::Swallowed
            }
        }
        // Alt (no ctrl): the typed character, ESC-prefixed.
        (false, false, true, _) => typed.map_or(KeyInput::Swallowed, |typed| {
            KeyInput::Bytes(no_ctrl_input(typed, true))
        }),
        // Bare: the typed character, Shift's case included.
        (false, false, false, _) => typed.map_or(KeyInput::Swallowed, |typed| {
            KeyInput::Bytes(no_ctrl_input(typed, false))
        }),
    }
}

/// The character a `key_char`-less press stands for, if any: the
/// platform reported no typed character (every modified press on
/// real hardware), so Ctrl derives the control code from the
/// printed letter (`l` → 0x0C, xterm's rule) and Alt takes the key
/// itself for the ESC prefix. Shift-held and Super presses, and
/// keys that are not a single ASCII character, stay `None` — the
/// swallow stands (the layout's case is never ours to guess, and
/// Ctrl's non-letter pairings have no xterm byte to send).
fn bare_key_char(key: &str, modifiers: Modifiers) -> Option<char> {
    if modifiers.shift || modifiers.platform {
        return None;
    }
    let mut chars = key.chars();
    let printed = chars.next()?;
    if chars.next().is_some() || !printed.is_ascii_lowercase() {
        return None;
    }
    if modifiers.control {
        // `a`..=`z` → 0x01..=0x1A, the same byte the platform carries
        // in `key_char` where it reports one.
        char::from_u32(u32::from(printed) - u32::from(b'a') + 1)
    } else {
        modifiers.alt.then_some(printed)
    }
}

/// A character's bytes, optionally ESC-prefixed — the plain and Alt
/// character paths.
fn no_ctrl_input(character: char, alt: bool) -> Vec<u8> {
    let mut input = Vec::with_capacity(5);
    if alt {
        input.push(0x1b);
    }
    let mut buf = [0; 4];
    input.extend_from_slice(character.encode_utf8(&mut buf).as_bytes());
    input
}

/// The xterm modifier number off the modifier state (1 = none).
fn modifier_number(modifiers: Modifiers) -> u8 {
    let mut number = 1;
    if modifiers.shift {
        number += 1;
    }
    if modifiers.alt {
        number += 2;
    }
    if modifiers.control {
        number += 4;
    }
    if modifiers.platform {
        number += 8;
    }
    number
}

fn csi(code: &str, suffix: &str, modifiers: u8) -> Vec<u8> {
    if modifiers == 1 {
        format!("\x1b[{code}{suffix}").into_bytes()
    } else {
        format!("\x1b[{code};{modifiers}{suffix}").into_bytes()
    }
}

/// CSI 1 ; modifier {ABCDEFHPQS} — the legacy functional keys.
fn csi2(code: &str, modifiers: u8) -> Vec<u8> {
    if modifiers == 1 {
        format!("\x1b[{code}").into_bytes()
    } else {
        format!("\x1b[1;{modifiers}{code}").into_bytes()
    }
}

fn ss3(code: &str, modifiers: u8) -> Vec<u8> {
    if modifiers == 1 {
        format!("\x1bO{code}").into_bytes()
    } else {
        format!("\x1b[1;{modifiers}{code}").into_bytes()
    }
}

fn arrow(code: &str, app_cursor: bool, modifiers: u8) -> Vec<u8> {
    if app_cursor {
        ss3(code, modifiers)
    } else {
        csi2(code, modifiers)
    }
}

/// Equality for the tests (the engine's `TerminalScroll` carries no
/// `PartialEq` of its own): the value arms compare exactly, the
/// scroll arm by its variant and delta.
impl PartialEq for KeyInput {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bytes(a), Self::Bytes(b)) => a == b,
            (Self::Action(a), Self::Action(b)) => a == b,
            (Self::Swallowed, Self::Swallowed) => true,
            (Self::Scroll(a), Self::Scroll(b)) => {
                use dropterm::core::terminal::TerminalScroll;
                matches!(
                    (a, b),
                    (TerminalScroll::PageUp, TerminalScroll::PageUp)
                        | (TerminalScroll::PageDown, TerminalScroll::PageDown)
                        | (TerminalScroll::Top, TerminalScroll::Top)
                        | (TerminalScroll::Bottom, TerminalScroll::Bottom)
                ) || matches!(
                    (a, b),
                    (TerminalScroll::Delta(x), TerminalScroll::Delta(y)) if x == y
                )
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Keystroke;

    /// A keystroke in tests: modifier flags and the platform's key
    /// name, with `key_char` the typed character when the key is a
    /// printable (the platform's shape: `key` the lowercase printed
    /// key, `key_char` the case-carrying typed char).
    fn key(modifiers: Modifiers, key: &str, typed: Option<&str>) -> Keystroke {
        Keystroke {
            modifiers,
            key: key.to_string(),
            key_char: typed.map(str::to_string),
        }
    }

    fn ctrl() -> Modifiers {
        Modifiers {
            control: true,
            ..Modifiers::default()
        }
    }

    fn ctrl_shift() -> Modifiers {
        Modifiers {
            control: true,
            shift: true,
            ..Modifiers::default()
        }
    }

    fn shift() -> Modifiers {
        Modifiers {
            shift: true,
            ..Modifiers::default()
        }
    }

    fn alt() -> Modifiers {
        Modifiers {
            alt: true,
            ..Modifiers::default()
        }
    }

    fn plain_modes() -> KeyModes {
        KeyModes {
            app_cursor: false,
            has_selection: false,
        }
    }

    #[test]
    fn the_action_ids_round_trip_across_frontends() {
        // The file-format contract: one id set across frontends. The
        // round-trip pins the whole vocabulary — the pane's own verbs
        // and the shell family — plus the numbered seats through
        // their per-slot ids.
        for action in [
            TermAction::Copy,
            TermAction::CopyPrimary,
            TermAction::Paste,
            TermAction::PastePrimary,
            TermAction::SelectAll,
            TermAction::ClearScrollback,
            TermAction::ZoomIn,
            TermAction::ZoomOut,
            TermAction::ZoomReset,
            TermAction::Hide,
            TermAction::ScrollToBottom,
            TermAction::NewTab,
            TermAction::NewTabHome,
            TermAction::DuplicateTab,
            TermAction::CloseTab,
            TermAction::RenameTab,
            TermAction::NextTab,
            TermAction::PrevTab,
            TermAction::MoveTabLeft,
            TermAction::MoveTabRight,
            TermAction::ActivateLastTab,
            TermAction::Settings,
            TermAction::ImagesPanel,
            TermAction::ToggleStatusBar,
            TermAction::TogglePanelRail,
            TermAction::ToggleLeftRail,
            TermAction::CommandPalette,
            TermAction::LinkPicker,
            TermAction::Quit,
        ] {
            let id = action_id(&action).expect("the payload-less verbs carry ids");
            assert_eq!(action_from_id(&id), Some(action));
        }
        for slot in 1..=9u8 {
            assert_eq!(
                action_from_id(&activate_slot_id(slot)),
                Some(TermAction::ActivateTab(slot))
            );
        }
        // The payload form answers None (no single id), and the seat
        // past 9 is not this table's — 0 is activate_last_tab.
        assert_eq!(action_id(&TermAction::ActivateTab(4)), None);
        assert_eq!(action_from_id("activate_tab_10"), None);
        assert_eq!(action_from_id("not_an_action"), None);
    }

    #[test]
    fn script_command_ids_round_trip_and_carry_the_namespace() {
        // The id map's script arm (script-commands spec): prefix +
        // slug both ways, and the routing gate — a command is a shell
        // verb, its execution targets the host.
        let action = TermAction::ScriptCommand("paste-uptime".to_owned());
        assert_eq!(action_id(&action).as_deref(), Some("script/paste-uptime"));
        assert_eq!(action_from_id("script/paste-uptime"), Some(action.clone()));
        assert!(action.is_shell_verb());
        // A dead command's id still parses (the structural rule): a
        // binding outliving its command keeps matching, and the press
        // resolves at the host with one line. The slug itself cannot
        // carry the separator, and an empty name is nobody's.
        assert_eq!(
            action_from_id("script/gone"),
            Some(TermAction::ScriptCommand("gone".to_owned()))
        );
        assert_eq!(action_from_id("script/a/b"), None);
        assert_eq!(action_from_id("script/"), None);
    }

    #[test]
    fn a_custom_script_binding_lives_in_the_effective_map() {
        // The persistence criterion (script-commands spec): a custom
        // entry under `script/<name>` rides the existing overlay
        // unmodified — no default to retire, the chord matches, and
        // the pane hands the verb up like any shell verb.
        let mut custom = BTreeMap::new();
        custom.insert(
            "script/greet".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Ctrl, ModifierName::Alt],
                key: "G".to_owned(),
            },
        );
        let binds = effective_key_binds(&custom);
        let mut mods = ctrl();
        mods.alt = true;
        let pressed = key(mods, "g", None);
        assert_eq!(
            matched_action(&binds, &pressed),
            Some(TermAction::ScriptCommand("greet".to_owned()))
        );
    }

    /// The side panel's toggle (rail-settings RT5) is a shell verb with
    /// its own id, matches no chord by default (the default chord was
    /// declined, so the default map stays as it was), and matches a
    /// custom chord through the overlay.
    #[test]
    fn the_side_panel_toggle_is_a_shell_verb_that_matches_only_a_custom_chord() {
        assert!(TermAction::TogglePanelRail.is_shell_verb());
        assert_eq!(
            action_id(&TermAction::TogglePanelRail).as_deref(),
            Some("toggle_panel_rail")
        );

        let defaults = default_key_binds();
        assert!(
            !defaults
                .values()
                .any(|action| *action == TermAction::TogglePanelRail),
            "no default chord fires it"
        );

        let mut custom = BTreeMap::new();
        custom.insert(
            "toggle_panel_rail".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Ctrl, ModifierName::Alt],
                key: "R".to_owned(),
            },
        );
        let binds = effective_key_binds(&custom);
        let mut mods = ctrl();
        mods.alt = true;
        let pressed = key(mods, "r", None);
        assert_eq!(
            matched_action(&binds, &pressed),
            Some(TermAction::TogglePanelRail)
        );
    }

    /// The left side panel's toggle (left-rail spec), the right rail's
    /// shape: a shell verb with its own id that matches no chord by
    /// default, so the default map stays at its count, and matches a
    /// custom chord through the overlay.
    #[test]
    fn the_left_side_panel_toggle_is_a_shell_verb_that_matches_only_a_custom_chord() {
        assert!(TermAction::ToggleLeftRail.is_shell_verb());
        assert_eq!(
            action_id(&TermAction::ToggleLeftRail).as_deref(),
            Some("toggle_left_rail")
        );
        assert_eq!(
            action_from_id("toggle_left_rail"),
            Some(TermAction::ToggleLeftRail)
        );

        let defaults = default_key_binds();
        assert!(
            !defaults
                .values()
                .any(|action| *action == TermAction::ToggleLeftRail),
            "no default chord fires it"
        );

        let mut custom = BTreeMap::new();
        custom.insert(
            "toggle_left_rail".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Ctrl, ModifierName::Alt],
                key: "L".to_owned(),
            },
        );
        let binds = effective_key_binds(&custom);
        let mut mods = ctrl();
        mods.alt = true;
        let pressed = key(mods, "l", None);
        assert_eq!(
            matched_action(&binds, &pressed),
            Some(TermAction::ToggleLeftRail)
        );
    }

    /// A plugin's band toggle (panel-bands ruling 15) is a shell verb
    /// whose id is `toggle_band_<id>`: the id round-trips, a withdrawn
    /// band's id still parses (the script namespace's structural rule),
    /// no default chord fires it, and a custom chord matches through
    /// the overlay. The tab strip's own row is the exception, with its
    /// default chord.
    #[test]
    fn a_band_toggle_s_id_round_trips_and_matches_only_a_custom_chord() {
        let action = TermAction::ToggleBand("build".to_owned());
        assert_eq!(action_id(&action).as_deref(), Some("toggle_band_build"));
        assert_eq!(action_from_id("toggle_band_build"), Some(action.clone()));
        assert!(action.is_shell_verb());
        assert_eq!(
            action_from_id("toggle_band_gone"),
            Some(TermAction::ToggleBand("gone".to_owned())),
            "a band a plugin withdrew still resolves: the shell answers the press"
        );
        assert_eq!(action_from_id("toggle_band_"), None, "no band is nobody's");

        let defaults = default_key_binds();
        assert!(
            !defaults.values().any(|action| {
                matches!(action, TermAction::ToggleBand(band) if band != dropterm::core::plugins_manifest::SHELL_BAND_ID)
            }),
            "no default chord fires a plugin's band"
        );

        let mut custom = BTreeMap::new();
        custom.insert(
            "toggle_band_build".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Ctrl, ModifierName::Alt],
                key: "G".to_owned(),
            },
        );
        let binds = effective_key_binds(&custom);
        let mut mods = ctrl();
        mods.alt = true;
        let pressed = key(mods, "g", None);
        assert_eq!(matched_action(&binds, &pressed), Some(action));
    }

    /// The tab bar's toggle is the way back from a hide: the registry
    /// id `toggle_tab_strip` round-trips to the strip band's verb, its
    /// default chord `Ctrl+Shift+J` fires it, and a binding stored
    /// under the band's structural id reaches the same verb.
    fn primary_shift() -> Modifiers {
        chord(
            &[
                dropterm::core::keybinds::PRIMARY_MODIFIER,
                ModifierName::Shift,
            ],
            "",
        )
        .modifiers
    }

    /// The primary modifier alone, as the platform spells it (Ctrl
    /// here, Cmd on macOS). The seats bind on it, and the fold declines
    /// the other one: a literal Control chord is no seat on macOS
    /// (both 2026-12-05 CI runs read `None` where the seat was due).
    fn primary() -> Modifiers {
        chord(&[dropterm::core::keybinds::PRIMARY_MODIFIER], "").modifiers
    }

    #[test]
    fn the_tab_bar_s_toggle_round_trips_and_fires_its_default_chord() {
        let action =
            TermAction::ToggleBand(dropterm::core::plugins_manifest::SHELL_BAND_ID.to_owned());
        assert_eq!(action_id(&action).as_deref(), Some("toggle_tab_strip"));
        assert_eq!(action_from_id("toggle_tab_strip"), Some(action.clone()));
        assert_eq!(
            action_from_id(&dropterm::core::keybinds::band_toggle_id(
                dropterm::core::plugins_manifest::SHELL_BAND_ID,
            )),
            Some(action.clone()),
            "the band namespace's id still reaches the same verb"
        );
        assert!(action.is_shell_verb());
        let pressed = key(primary_shift(), "j", None);
        assert_eq!(
            translate(&pressed, &default_key_binds(), plain_modes()),
            KeyInput::Action(action),
            "the default chord fires the toggle"
        );
    }

    /// The link picker's verb (link-picker spec, criterion 1): the
    /// registry id `link_picker` round-trips, the verb is the shell's,
    /// and the default chord `Ctrl+Shift+E` fires it.
    #[test]
    fn the_link_picker_is_a_shell_verb_on_ctrl_shift_e() {
        assert_eq!(
            action_id(&TermAction::LinkPicker).as_deref(),
            Some("link_picker")
        );
        assert_eq!(action_from_id("link_picker"), Some(TermAction::LinkPicker));
        assert!(TermAction::LinkPicker.is_shell_verb());
        let pressed = key(primary_shift(), "e", None);
        assert_eq!(
            translate(&pressed, &default_key_binds(), plain_modes()),
            KeyInput::Action(TermAction::LinkPicker),
            "the default chord fires the picker"
        );
    }

    /// The link picker's rebind (link-picker spec, criterion 7): a
    /// stored binding under `link_picker` retires the default chord and
    /// matches its own through the effective map.
    #[test]
    fn a_custom_overlay_moves_the_link_picker_chord() {
        let mut custom = BTreeMap::new();
        custom.insert(
            "link_picker".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Ctrl, ModifierName::Alt],
                key: "E".to_owned(),
            },
        );
        let binds = effective_key_binds(&custom);
        let mut mods = ctrl();
        mods.alt = true;
        let moved = key(mods, "e", None);
        assert_eq!(
            matched_action(&binds, &moved),
            Some(TermAction::LinkPicker),
            "the custom chord fires the picker"
        );
        let old = key(primary_shift(), "e", None);
        assert_eq!(
            matched_action(&binds, &old),
            None,
            "the default chord retired with the rebind"
        );
    }

    /// A Panel's summon (panel-float decision 15): its id is
    /// `panel/<id>`, round-trips, is a shell verb, a gone Panel's id
    /// still parses (the shell answers the press with one line), no
    /// default chord fires it, and a custom chord matches through the
    /// overlay.
    #[test]
    fn a_panel_summon_s_id_round_trips_and_matches_only_a_custom_chord() {
        let action = TermAction::PanelSummon("review".to_owned());
        assert_eq!(action_id(&action).as_deref(), Some("panel/review"));
        assert_eq!(action_from_id("panel/review"), Some(action.clone()));
        assert!(action.is_shell_verb());
        assert_eq!(
            action_from_id("panel/gone"),
            Some(TermAction::PanelSummon("gone".to_owned())),
            "a Panel that left still resolves: the shell answers the press"
        );
        assert_eq!(action_from_id("panel/"), None, "no Panel is nobody's");

        let defaults = default_key_binds();
        assert!(
            !defaults
                .values()
                .any(|action| matches!(action, TermAction::PanelSummon(_))),
            "no default chord fires it"
        );

        let mut custom = BTreeMap::new();
        custom.insert(
            "panel/review".to_owned(),
            Binding {
                modifiers: vec![ModifierName::Ctrl, ModifierName::Alt],
                key: "R".to_owned(),
            },
        );
        let binds = effective_key_binds(&custom);
        let mut mods = ctrl();
        mods.alt = true;
        let pressed = key(mods, "r", None);
        assert_eq!(matched_action(&binds, &pressed), Some(action));
    }

    #[test]
    fn every_default_chord_fires_its_action() {
        // The acceptance row: each chord in the default map, pressed
        // exactly, fires its action and nothing else.
        for (chord, action) in default_key_binds() {
            let keystroke = key(chord.modifiers, &chord.key, None);
            assert_eq!(
                translate(&keystroke, &default_key_binds(), plain_modes()),
                KeyInput::Action(action.clone()),
                "chord {chord:?} fires {action:?}"
            );
        }
        // And the counts stay honest: the pane's fourteen (the
        // clipboard pair, the primary paste, select-all,
        // clear-scrollback, the scroll-to-bottom jump, the zoom
        // cluster's six, zoom reset, the hide) plus the shell family's
        // twenty-seven (the tab verbs t h d w r, the palette, the link
        // picker, settings, images, the chips band, the tab bar, the
        // cycle pair's four, the moves' two, the nine numbered seats,
        // the last seat).
        assert_eq!(default_key_binds().len(), 41);
    }

    #[test]
    fn shifted_digit_spellings_reach_the_numbered_seats() {
        // The Linux spelling, trace-evidenced on the dev build: with
        // Shift held, the digit row arrives as the produced glyph with
        // the shift bit consumed (Ctrl+Shift+1 is `key "!"`,
        // shift=false), while the seats bind Ctrl+Shift+digit chords.
        // The fold serves the glyph to the seat's digit on the primary
        // modifier, however the platform spells the shift bit — and
        // stays off the bare digit, so Ctrl+2 without Shift remains
        // the shell's byte and typing `!` still types.
        for (glyph, slot) in [
            ('!', 1),
            ('@', 2),
            ('#', 3),
            ('$', 4),
            ('%', 5),
            ('^', 6),
            ('&', 7),
            ('*', 8),
            ('(', 9),
            (')', 0),
        ] {
            let expected = if slot == 0 {
                TermAction::ActivateLastTab
            } else {
                TermAction::ActivateTab(slot)
            };
            // The trace's shape: the primary held, the shift bit
            // cleared.
            assert_eq!(
                matched_action(
                    &default_key_binds(),
                    &key(primary(), &glyph.to_string(), None)
                ),
                Some(expected.clone()),
                "Ctrl+Shift+{glyph} fires tab {slot}"
            );
            // A platform that keeps the shift bit matches too.
            assert_eq!(
                matched_action(
                    &default_key_binds(),
                    &key(primary_shift(), &glyph.to_string(), None)
                ),
                Some(expected),
                "Ctrl+Shift+{glyph} (shift reported) fires tab {slot}"
            );
        }
        // The bare digit stays the shell's: the fold keys on the
        // glyph, never on the digit name itself.
        assert_eq!(
            matched_action(&default_key_binds(), &key(primary(), "2", None)),
            None
        );
        // Typing the glyph without the primary modifier still types.
        assert_eq!(
            matched_action(
                &default_key_binds(),
                &key(Modifiers::default(), "!", Some("!"))
            ),
            None
        );
    }

    #[test]
    fn the_settings_chord_is_ours_not_the_kit_inspectors() {
        // The collision the first `just dev` hardware walk caught:
        // the Kit's debug inspector binds Ctrl+Shift+I globally in
        // every debug build — the table's own Settings chord. The
        // match makes the press ours (and the key handler stops
        // propagation), so the chord fires Settings, never the
        // inspector.
        let cs_i = key(primary_shift(), "i", None);
        assert_eq!(
            translate(&cs_i, &default_key_binds(), plain_modes()),
            KeyInput::Action(TermAction::Settings)
        );
        // A chord the table does not own still swallows into
        // nothing here — what falls through to the keymap (the
        // inspector's dev reachability) is the handler's propagation
        // boundary, not the table's.
        let cs_y = key(primary_shift(), "y", None);
        assert_eq!(
            translate(&cs_y, &default_key_binds(), plain_modes()),
            KeyInput::Swallowed
        );
    }

    #[test]
    fn key_char_less_ctrl_letters_send_their_control_codes() {
        // The real-hardware shape (the first `just dev` hardware
        // walk, 2026-11-18): every modified press arrives with
        // `key_char: None` — the synthesized rig keys always carried
        // the control code, so only the live keyboard met the gap.
        // Ctrl+C must interrupt (`^C`), Ctrl+L must clear.
        assert_eq!(
            translate(&key(ctrl(), "c", None), &default_key_binds(), plain_modes()),
            KeyInput::Bytes(vec![0x03])
        );
        assert_eq!(
            translate(&key(ctrl(), "l", None), &default_key_binds(), plain_modes()),
            KeyInput::Bytes(vec![0x0c])
        );
    }

    #[test]
    fn key_char_less_alt_letters_take_the_esc_prefix() {
        assert_eq!(
            translate(&key(alt(), "b", None), &default_key_binds(), plain_modes()),
            KeyInput::Bytes(vec![0x1b, b'b'])
        );
        // Ctrl+Alt pairs the pair: ESC before the control code.
        let ctrl_alt = Modifiers {
            control: true,
            alt: true,
            ..Modifiers::default()
        };
        assert_eq!(
            translate(
                &key(ctrl_alt, "b", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(vec![0x1b, 0x02])
        );
    }

    #[test]
    fn key_char_less_ctrl_shift_underscore_still_sends_0x1f() {
        // The arm reads `key`, never `key_char` — readline's undo
        // survives on the key_char-less platform shape.
        assert_eq!(
            translate(
                &key(ctrl_shift(), "_", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(vec![0x1f])
        );
    }

    #[test]
    fn key_char_less_presses_still_guess_nothing() {
        // The boundary the fallback keeps: Shift-held presses (the
        // typed case is the layout's) and non-letter Ctrl pairings
        // (no xterm byte). The shell family's chords are binds now
        // (the shell-chords slice) — Ctrl+Shift+T fires NewTab in
        // the key_char-less shape like every other chord, covered by
        // the every-chord row above.
        assert_eq!(
            translate(&key(ctrl(), "1", None), &default_key_binds(), plain_modes()),
            KeyInput::Swallowed
        );
        let shift_b = shift();
        assert_eq!(
            translate(
                &key(shift_b, "b", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Swallowed
        );
        assert_eq!(
            translate(
                &key(primary_shift(), "t", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Action(TermAction::NewTab)
        );
    }

    #[test]
    fn a_custom_overlay_replaces_an_actions_chords() {
        // The libcosmic overlay rule: one custom binding replaces
        // ALL of the action's default chords; removing the entry
        // reverts. Here: copy moves to Ctrl+Alt+C, its defaults die,
        // and the freed default chord falls through to the shell.
        let mut custom = BTreeMap::new();
        custom.insert(
            "copy".to_string(),
            Binding {
                modifiers: vec![ModifierName::Ctrl, ModifierName::Alt],
                key: "C".to_string(),
            },
        );
        let binds = effective_key_binds(&custom);
        let moved = key(
            Modifiers {
                control: true,
                alt: true,
                ..Modifiers::default()
            },
            "c",
            None,
        );
        assert_eq!(
            translate(&moved, &binds, plain_modes()),
            KeyInput::Action(TermAction::Copy)
        );
        // The freed default chord reaches the widget's own rules:
        // Ctrl+Shift on a control character is swallowed there too
        // (only `_` sends its byte), so the chord dies with no
        // action and no shell bytes — the libcosmic behavior row.
        let old = key(ctrl_shift(), "c", Some("\u{3}"));
        assert_eq!(translate(&old, &binds, plain_modes()), KeyInput::Swallowed);
    }

    #[test]
    fn an_unknown_action_id_skips_and_leaves_every_default_standing() {
        // An entry under an id no action owns (a stale hand edit) is
        // logged and skipped, so every default stands.
        let mut custom = BTreeMap::new();
        custom.insert(
            "not_an_action".to_string(),
            Binding {
                modifiers: vec![
                    dropterm::core::keybinds::PRIMARY_MODIFIER,
                    ModifierName::Shift,
                ],
                key: "Y".to_string(),
            },
        );
        assert_eq!(effective_key_binds(&custom), default_key_binds());
    }

    /// A cleared entry (the empty key, keybind-clear KC2) retires its
    /// action's defaults and binds nothing: the chord the default held
    /// is any unbound chord from then on, and no other row moves.
    #[test]
    fn a_cleared_entry_retires_the_action_s_defaults_and_binds_nothing() {
        let mut custom = BTreeMap::new();
        custom.insert(
            "copy".to_string(),
            Binding {
                modifiers: Vec::new(),
                key: String::new(),
            },
        );
        let mut expected = default_key_binds();
        expected.remove(&chord(
            &[
                dropterm::core::keybinds::PRIMARY_MODIFIER,
                ModifierName::Shift,
            ],
            "c",
        ));
        let binds = effective_key_binds(&custom);
        assert_eq!(binds, expected, "only Copy's chord leaves the map");
        assert!(
            !binds.values().any(|action| *action == TermAction::Copy),
            "no chord fires Copy"
        );
        let old = key(ctrl_shift(), "c", Some("\u{3}"));
        assert_eq!(translate(&old, &binds, plain_modes()), KeyInput::Swallowed);
    }

    #[test]
    fn named_keys_carry_their_sequences() {
        let cases: [(&str, Vec<u8>); 8] = [
            ("up", b"\x1b[A".to_vec()),
            ("down", b"\x1b[B".to_vec()),
            ("right", b"\x1b[C".to_vec()),
            ("left", b"\x1b[D".to_vec()),
            ("home", b"\x1b[H".to_vec()),
            ("end", b"\x1b[F".to_vec()),
            ("f5", b"\x1b[15~".to_vec()),
            ("delete", b"\x1b[3~".to_vec()),
        ];
        for (name, bytes) in cases {
            assert_eq!(
                translate(
                    &key(Modifiers::default(), name, None),
                    &default_key_binds(),
                    plain_modes()
                ),
                KeyInput::Bytes(bytes),
                "{name}"
            );
        }
        // App-cursor mode swaps arrows to SS3.
        let app = KeyModes {
            app_cursor: true,
            has_selection: false,
        };
        assert_eq!(
            translate(
                &key(Modifiers::default(), "up", None),
                &default_key_binds(),
                app
            ),
            KeyInput::Bytes(b"\x1bOA".to_vec())
        );
        // Modified arrows carry the xterm modifier number.
        assert_eq!(
            translate(
                &key(ctrl(), "up", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x1b[1;5A".to_vec())
        );
    }

    #[test]
    fn the_special_keys_map_verbatim() {
        assert_eq!(
            translate(
                &key(Modifiers::default(), "enter", Some("\r"),),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\r".to_vec())
        );
        assert_eq!(
            translate(
                &key(Modifiers::default(), "backspace", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x7f".to_vec())
        );
        // Ctrl+Backspace sends BS, Alt+Enter the ESC-prefixed CR,
        // Tab the tab byte (the native lane's, and every declined
        // claim's, forward), Shift+Tab the back-tab sequence.
        assert_eq!(
            translate(
                &key(ctrl(), "backspace", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x08".to_vec())
        );
        assert_eq!(
            translate(
                &key(alt(), "enter", Some("\r")),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x1b\r".to_vec())
        );
        assert_eq!(
            translate(
                &key(Modifiers::default(), "tab", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x09".to_vec())
        );
        assert_eq!(
            translate(
                &key(shift(), "tab", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x1b[Z".to_vec())
        );
    }

    #[test]
    fn escape_cancels_a_selection_before_reaching_the_shell() {
        let selecting = KeyModes {
            app_cursor: false,
            has_selection: true,
        };
        assert_eq!(
            translate(
                &key(Modifiers::default(), "escape", None),
                &default_key_binds(),
                selecting
            ),
            KeyInput::Swallowed
        );
        assert_eq!(
            translate(
                &key(Modifiers::default(), "escape", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x1b".to_vec())
        );
    }

    #[test]
    fn characters_follow_the_modifier_rules() {
        // Bare: the typed character, case carried by key_char.
        assert_eq!(
            translate(
                &key(Modifiers::default(), "a", Some("a")),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"a".to_vec())
        );
        assert_eq!(
            translate(
                &key(shift(), "a", Some("A")),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"A".to_vec())
        );
        // Ctrl: the control character (key already lowercase).
        assert_eq!(
            translate(
                &key(ctrl(), "a", Some("\u{1}")),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x01".to_vec())
        );
        // Ctrl+Shift+_: 0x1F (xterm's rule).
        assert_eq!(
            translate(
                &key(ctrl_shift(), "_", Some("_")),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x1f".to_vec())
        );
        // Ctrl+Shift on another key: swallowed (never a guess).
        assert_eq!(
            translate(
                &key(ctrl_shift(), "x", Some("X")),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Swallowed
        );
        // Alt: ESC-prefixed typed character.
        assert_eq!(
            translate(
                &key(alt(), "a", Some("a")),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x1ba".to_vec())
        );
        // Super: never the shell's.
        assert_eq!(
            translate(
                &key(
                    Modifiers {
                        platform: true,
                        ..Modifiers::default()
                    },
                    "a",
                    Some("a")
                ),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Swallowed
        );
    }

    #[test]
    fn the_scroll_keys_carry_their_page_semantics() {
        // Shift+PageUp/Down scroll the scrollback; Shift+Home/End go
        // to the top and bottom — the libcosmic special cases.
        assert!(matches!(
            translate(
                &key(shift(), "pageup", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Scroll(dropterm::core::terminal::TerminalScroll::PageUp)
        ));
        assert!(matches!(
            translate(
                &key(shift(), "pagedown", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Scroll(dropterm::core::terminal::TerminalScroll::PageDown)
        ));
        assert!(matches!(
            translate(
                &key(shift(), "home", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Scroll(dropterm::core::terminal::TerminalScroll::Top)
        ));
        assert!(matches!(
            translate(
                &key(shift(), "end", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Scroll(dropterm::core::terminal::TerminalScroll::Bottom)
        ));
        // Unshifted they are the shell's own sequences.
        assert_eq!(
            translate(
                &key(Modifiers::default(), "pageup", None),
                &default_key_binds(),
                plain_modes()
            ),
            KeyInput::Bytes(b"\x1b[5~".to_vec())
        );
    }
}
