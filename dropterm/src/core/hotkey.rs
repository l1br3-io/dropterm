// SPDX-License-Identifier: GPL-3.0-only

//! The summon hotkey's portable half (macos-hotkey mh-1): the pure,
//! total parser for the config's `hotkey` string — `"Alt+Space"` —
//! and the parse-error vocabulary the drawer's field shows. The
//! registration shell (mac's `src/hotkey.rs`) converts a parsed
//! [`Hotkey`] onto its binding crate; Linux parses the key and
//! registers nothing, so the parser runs and is tested on both OSes.
//!
//! The grammar is one fixed shape: `Modifier+…+Key`, split on `+`,
//! tokens trimmed, the last token the key and every earlier one a
//! modifier. Names match case-insensitively and `Display`
//! canonicalizes (`"super+ctrl+t"` parses to `"Ctrl+Super+T"`), so
//! the stored string stays the user's while the registered chord is
//! one deterministic thing. A bare key is refused
//! ([`HotkeyParseError::NoModifier`]): a global chord without a
//! modifier would swallow that key system-wide, exactly the hostile
//! listener the spec forbids.

use std::fmt;

/// The modifier flags one hotkey carries — the same four-shape the
/// house chords persist (`core::keybinds`), named for the summon
/// string's own grammar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "chord contract: the four named modifier flags are the shape the house chords persist, mirroring global_shortcut::Modifiers"
)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
}

/// The key half of a parsed hotkey. Single ASCII alphanumerics ride
/// [`Key::Char`]; everything the named table knows rides its own
/// variant, so the registration shell's conversion can be total
/// over what the parser produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A single ASCII letter (canonical uppercase) or digit.
    Char(char),
    /// A function key, F1 through F12.
    F(u8),
    Space,
    Tab,
    Return,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    Backspace,
    Backquote,
}

/// A parsed summon chord: the flags and the key, one deterministic
/// shape for the registration shell to convert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: Modifiers,
    pub key: Key,
}

/// Why [`parse_hotkey`] refused a spec — the drawer's field shows
/// this and the default stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyParseError {
    /// The spec, or some `+`-segment of it, trims to nothing.
    Empty,
    /// The spec ends on a modifier name — no key was given
    /// (`"Alt"`, `"Alt+Ctrl"`).
    NoKey,
    /// A bare key — no modifier at all. Refused because a global
    /// chord without a modifier would swallow the key everywhere.
    NoModifier,
    /// The same modifier appears twice (`Alt+Alt+Space`).
    DuplicateModifier(String),
    /// A modifier name the table does not know.
    UnknownModifier(String),
    /// A key name the table does not know.
    UnknownKey(String),
}

impl fmt::Display for HotkeyParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the hotkey string has an empty segment"),
            Self::NoKey => write!(f, "the hotkey ends on a modifier — add a key"),
            Self::NoModifier => {
                write!(f, "a summon hotkey needs at least one modifier")
            }
            Self::DuplicateModifier(name) => write!(f, "the modifier {name} appears twice"),
            Self::UnknownModifier(name) => write!(f, "unknown modifier {name}"),
            Self::UnknownKey(name) => write!(f, "unknown key {name}"),
        }
    }
}

impl std::error::Error for HotkeyParseError {}

/// One parsed modifier — the four flags the summon chord carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Super,
}

impl Modifier {
    /// The canonical Display form.
    fn canonical(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl",
            Self::Alt => "Alt",
            Self::Shift => "Shift",
            Self::Super => "Super",
        }
    }

    /// Set the flag on `modifiers`.
    fn set(self, modifiers: &mut Modifiers) {
        match self {
            Self::Ctrl => modifiers.ctrl = true,
            Self::Alt => modifiers.alt = true,
            Self::Shift => modifiers.shift = true,
            Self::Super => modifiers.logo = true,
        }
    }

    /// Read the flag off `modifiers`.
    fn is_set(self, modifiers: Modifiers) -> bool {
        match self {
            Self::Ctrl => modifiers.ctrl,
            Self::Alt => modifiers.alt,
            Self::Shift => modifiers.shift,
            Self::Super => modifiers.logo,
        }
    }
}

/// The modifier-name table, case-insensitive: the four flags with
/// the aliases a mac or linux hand would reach for.
fn modifier_flag(name: &str) -> Option<Modifier> {
    match name.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(Modifier::Ctrl),
        "alt" | "option" => Some(Modifier::Alt),
        "shift" => Some(Modifier::Shift),
        "super" | "cmd" | "meta" | "logo" => Some(Modifier::Super),
        _ => None,
    }
}

/// The named-key table, case-insensitive — the keys a summon chord
/// realistically binds, with the aliases `Enter` and `Esc`.
fn named_key(name: &str) -> Option<Key> {
    let lowered = name.to_ascii_lowercase();
    match lowered.as_str() {
        "space" => Some(Key::Space),
        "tab" => Some(Key::Tab),
        "enter" | "return" => Some(Key::Return),
        "esc" | "escape" => Some(Key::Escape),
        "up" => Some(Key::Up),
        "down" => Some(Key::Down),
        "left" => Some(Key::Left),
        "right" => Some(Key::Right),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        "pageup" => Some(Key::PageUp),
        "pagedown" => Some(Key::PageDown),
        "insert" => Some(Key::Insert),
        "delete" => Some(Key::Delete),
        "backspace" => Some(Key::Backspace),
        "backquote" | "grave" | "`" => Some(Key::Backquote),
        _ => None,
    }
}

/// The last token as a key: the named table, then `F1`–`F12`, then
/// a single ASCII letter or digit.
fn parse_key(token: &str) -> Option<Key> {
    if let Some(key) = named_key(token) {
        return Some(key);
    }
    let trimmed = token.trim();
    if let Some(digits) = trimmed
        .strip_prefix('F')
        .or_else(|| trimmed.strip_prefix('f'))
    {
        if let Ok(n) = digits.parse::<u8>()
            && (1..=12).contains(&n)
        {
            return Some(Key::F(n));
        }
        return None;
    }
    let mut chars = trimmed.chars();
    let (Some(single), None) = (chars.next(), chars.next()) else {
        return None;
    };
    single
        .is_ascii_alphanumeric()
        .then(|| Key::Char(single.to_ascii_uppercase()))
}

/// `"Alt+Space"` → [`Hotkey`] `{ modifiers: alt, key: Space }`; an
/// unparsable string is [`Err`](HotkeyParseError) — the drawer's
/// field refuses it, the default stands. Total over every `&str`:
/// no panic, every input an `Ok` or one of the five refusals.
///
/// # Errors
/// [`HotkeyParseError::Empty`] for an empty spec or segment,
/// [`HotkeyParseError::NoKey`] for a spec ending on a modifier,
/// [`HotkeyParseError::NoModifier`] for a bare key,
/// [`HotkeyParseError::DuplicateModifier`] for a repeated modifier,
/// [`HotkeyParseError::UnknownModifier`] / `UnknownKey` for names
/// the tables do not know.
pub fn parse_hotkey(spec: &str) -> Result<Hotkey, HotkeyParseError> {
    let tokens: Vec<&str> = spec.split('+').map(str::trim).collect();
    if tokens.iter().any(|token| token.is_empty()) {
        return Err(HotkeyParseError::Empty);
    }
    let (key_token, modifier_tokens) = tokens
        .split_last()
        .expect("split_last on a non-empty vec never fails");
    if modifier_flag(key_token).is_some() {
        return Err(HotkeyParseError::NoKey);
    }
    if modifier_tokens.is_empty() {
        return Err(HotkeyParseError::NoModifier);
    }
    let mut modifiers = Modifiers::default();
    for token in modifier_tokens {
        let Some(modifier) = modifier_flag(token) else {
            return Err(HotkeyParseError::UnknownModifier((*token).to_string()));
        };
        if modifier.is_set(modifiers) {
            return Err(HotkeyParseError::DuplicateModifier(
                modifier.canonical().to_string(),
            ));
        }
        modifier.set(&mut modifiers);
    }
    let Some(key) = parse_key(key_token) else {
        return Err(HotkeyParseError::UnknownKey((*key_token).to_string()));
    };
    Ok(Hotkey { modifiers, key })
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Char(ch) => write!(f, "{ch}"),
            Self::F(n) => write!(f, "F{n}"),
            Self::Space => write!(f, "Space"),
            Self::Tab => write!(f, "Tab"),
            Self::Return => write!(f, "Return"),
            Self::Escape => write!(f, "Escape"),
            Self::Up => write!(f, "Up"),
            Self::Down => write!(f, "Down"),
            Self::Left => write!(f, "Left"),
            Self::Right => write!(f, "Right"),
            Self::Home => write!(f, "Home"),
            Self::End => write!(f, "End"),
            Self::PageUp => write!(f, "PageUp"),
            Self::PageDown => write!(f, "PageDown"),
            Self::Insert => write!(f, "Insert"),
            Self::Delete => write!(f, "Delete"),
            Self::Backspace => write!(f, "Backspace"),
            Self::Backquote => write!(f, "`"),
        }
    }
}

impl fmt::Display for Hotkey {
    /// The canonical form: `Ctrl`, `Alt`, `Shift`, `Super` in that
    /// order, joined `+` with the key — the same shape the config's
    /// default spells, so a round trip through the parser reads
    /// back byte-identically.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let modifiers = self.modifiers;
        if modifiers.ctrl {
            write!(f, "Ctrl+")?;
        }
        if modifiers.alt {
            write!(f, "Alt+")?;
        }
        if modifiers.shift {
            write!(f, "Shift+")?;
        }
        if modifiers.logo {
            write!(f, "Super+")?;
        }
        write!(f, "{}", self.key)
    }
}

/// Where the summon key's registration stands (macos-hotkey mh-3) —
/// the state the registration shell tracks and the drawer's field
/// shows. Portable and pinned headless on both OSes; the shell's
/// registrar produces the outcomes this maps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistrationState {
    /// No registration attempted — Linux's inert half, or before
    /// the shell arms.
    Inert,
    /// The spec is registered, carried verbatim for the drawer.
    Registered(String),
    /// The registration refused: the spec and the reason (the key
    /// taken by another app, a parse miss) — the honest state the
    /// drawer's field shows, the CLI verbs unaffected.
    Refused(String, String),
}

/// The registration outcome's mapping onto the state — the pure
/// transition the shell applies on every attempt (boot's first
/// registration and every echo-driven re-registration alike).
pub fn registration_state(spec: &str, outcome: &Result<(), String>) -> RegistrationState {
    match outcome {
        Ok(()) => RegistrationState::Registered(spec.to_string()),
        Err(reason) => RegistrationState::Refused(spec.to_string(), reason.clone()),
    }
}

/// Result of pressing a key while the Global summon-hotkey chip is
/// armed in Settings -> Keybindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureVerdict {
    /// Valid `Modifier+...+Key` chord, canonicalized for persistence.
    Commit(String),
    /// Matches the already-stored chord (canonically); disarm quietly.
    Own,
    /// Modifier key pressed alone; remain armed.
    BareModifier,
    /// Non-modifier key pressed with no modifier; refuse and remain armed.
    NoModifier,
    /// Key not representable in the global hotkey grammar; refuse and remain armed.
    Unsupported(String),
}

fn is_bare_modifier_key(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "" | "shift"
            | "control"
            | "ctrl"
            | "alt"
            | "option"
            | "super"
            | "meta"
            | "logo"
            | "platform"
            | "command"
            | "cmd"
    )
}

/// Maps a GPUI keystroke's modifier flags and key name onto a
/// [`CaptureVerdict`] against the currently stored `current` chord.
pub fn capture_hotkey(modifiers: Modifiers, key: &str, current: &str) -> CaptureVerdict {
    // Reject empty or bare modifier keys first so holding Alt/Ctrl/Cmd
    // never flashes an error while the user composes a chord.
    if is_bare_modifier_key(key) {
        return CaptureVerdict::BareModifier;
    }
    if !(modifiers.ctrl || modifiers.alt || modifiers.shift || modifiers.logo) {
        return CaptureVerdict::NoModifier;
    }
    let parsed_key = if key == " " {
        Some(Key::Space)
    } else {
        parse_key(key)
    };
    let Some(parsed_key) = parsed_key else {
        return CaptureVerdict::Unsupported(key.to_string());
    };
    let captured = Hotkey {
        modifiers,
        key: parsed_key,
    };
    if parse_hotkey(current).ok() == Some(captured) {
        return CaptureVerdict::Own;
    }
    CaptureVerdict::Commit(captured.to_string())
}

/// Whether `current` differs from `default` in canonical parsed form.
/// Unparseable stored strings count as customized so Revert can recover them.
pub fn is_customized(current: &str, default: &str) -> bool {
    match (parse_hotkey(current), parse_hotkey(default)) {
        (Ok(cur), Ok(def)) => cur != def,
        _ => true,
    }
}

/// Human-readable registration status line for the Keybindings Global row.
pub fn registration_status_line(state: &RegistrationState) -> Option<String> {
    match state {
        RegistrationState::Inert => None,
        RegistrationState::Registered(spec) => Some(format!("registered: {spec}")),
        RegistrationState::Refused(spec, reason) => {
            Some(format!("not registered ({spec}): {reason}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_space_parses_to_the_default_chord() {
        let hotkey = parse_hotkey("Alt+Space").expect("the default parses");
        assert!(hotkey.modifiers.alt && !hotkey.modifiers.ctrl);
        assert_eq!(hotkey.key, Key::Space);
    }

    #[test]
    fn names_match_case_insensitively_and_letters_uppercase() {
        let hotkey = parse_hotkey("ctrl+shift+t").expect("lowercase parses");
        assert!(hotkey.modifiers.ctrl && hotkey.modifiers.shift);
        assert_eq!(hotkey.key, Key::Char('T'));
    }

    #[test]
    fn digits_parse_as_characters() {
        let hotkey = parse_hotkey("Ctrl+1").expect("a digit parses");
        assert_eq!(hotkey.key, Key::Char('1'));
    }

    #[test]
    fn function_keys_parse_through_twelve() {
        assert_eq!(parse_hotkey("Alt+F5").expect("F5").key, Key::F(5));
        assert_eq!(parse_hotkey("alt+f12").expect("f12").key, Key::F(12));
    }

    #[test]
    fn modifier_aliases_land_on_the_four_flags() {
        for (spec, flag) in [
            ("Option+Space", "alt"),
            ("Cmd+Space", "logo"),
            ("Meta+Space", "logo"),
            ("Logo+Space", "logo"),
            ("Control+Space", "ctrl"),
        ] {
            let hotkey = parse_hotkey(spec).expect("the alias parses");
            let hit = match flag {
                "alt" => hotkey.modifiers.alt,
                "logo" => hotkey.modifiers.logo,
                "ctrl" => hotkey.modifiers.ctrl,
                _ => unreachable!("the table above"),
            };
            assert!(hit, "{spec} must set the {flag} flag");
        }
    }

    #[test]
    fn key_aliases_resolve_to_their_canonical_variant() {
        assert_eq!(parse_hotkey("Alt+Enter").expect("enter").key, Key::Return);
        assert_eq!(parse_hotkey("Alt+Esc").expect("esc").key, Key::Escape);
    }

    #[test]
    fn backquote_parses_from_each_alias() {
        assert_eq!(
            parse_hotkey("Ctrl+Backquote").expect("backquote").key,
            Key::Backquote
        );
        assert_eq!(
            parse_hotkey("Ctrl+grave").expect("grave").key,
            Key::Backquote
        );
        assert_eq!(
            parse_hotkey("Ctrl+`").expect("the backtick itself").key,
            Key::Backquote
        );
    }

    #[test]
    fn backquote_displays_as_the_backtick() {
        assert_eq!(Key::Backquote.to_string(), "`");
    }

    #[test]
    fn whitespace_around_segments_never_changes_the_chord() {
        assert_eq!(
            parse_hotkey("  Alt + Space  ").expect("padded"),
            parse_hotkey("Alt+Space").expect("tight")
        );
    }

    #[test]
    fn an_empty_spec_or_segment_is_refused() {
        assert_eq!(parse_hotkey(""), Err(HotkeyParseError::Empty));
        assert_eq!(parse_hotkey("   "), Err(HotkeyParseError::Empty));
        assert_eq!(parse_hotkey("Alt++Space"), Err(HotkeyParseError::Empty));
    }

    #[test]
    fn a_modifier_only_spec_says_no_key_was_given() {
        assert_eq!(parse_hotkey("Alt"), Err(HotkeyParseError::NoKey));
        assert_eq!(parse_hotkey("Alt+Ctrl"), Err(HotkeyParseError::NoKey));
    }

    #[test]
    fn a_bare_key_is_refused_never_a_global_swallowed_key() {
        assert_eq!(parse_hotkey("Space"), Err(HotkeyParseError::NoModifier));
        assert_eq!(parse_hotkey("T"), Err(HotkeyParseError::NoModifier));
    }

    #[test]
    fn unknown_names_name_themselves() {
        assert_eq!(
            parse_hotkey("Hyper+Space"),
            Err(HotkeyParseError::UnknownModifier("Hyper".to_string()))
        );
        assert_eq!(
            parse_hotkey("Alt+Globe"),
            Err(HotkeyParseError::UnknownKey("Globe".to_string()))
        );
        assert_eq!(
            parse_hotkey("Alt+F13"),
            Err(HotkeyParseError::UnknownKey("F13".to_string()))
        );
    }

    #[test]
    fn a_repeated_modifier_is_refused() {
        assert_eq!(
            parse_hotkey("Alt+Alt+Space"),
            Err(HotkeyParseError::DuplicateModifier("Alt".to_string()))
        );
        assert_eq!(
            parse_hotkey("Ctrl+Control+T"),
            Err(HotkeyParseError::DuplicateModifier("Ctrl".to_string()))
        );
    }

    #[test]
    fn display_canonicalizes_the_spec() {
        assert_eq!(
            parse_hotkey("super+ctrl+t").expect("parses").to_string(),
            "Ctrl+Super+T"
        );
        assert_eq!(
            parse_hotkey("alt+space").expect("parses").to_string(),
            "Alt+Space"
        );
        assert_eq!(
            parse_hotkey("cmd+shift+3").expect("parses").to_string(),
            "Shift+Super+3"
        );
    }

    #[test]
    fn every_parsed_chord_round_trips_through_display() {
        for spec in [
            "Alt+Space",
            "Ctrl+Shift+T",
            "Super+F3",
            "Cmd+Alt+Return",
            "Ctrl+`",
        ] {
            let hotkey = parse_hotkey(spec).expect("the spec parses");
            assert_eq!(parse_hotkey(&hotkey.to_string()), Ok(hotkey));
        }
    }

    #[test]
    fn a_registration_outcome_maps_onto_the_honest_state() {
        assert_eq!(
            registration_state("Alt+Space", &Ok(())),
            RegistrationState::Registered("Alt+Space".to_string())
        );
        assert_eq!(
            registration_state(
                "Alt+F9",
                &Err("the hotkey is already registered".to_string())
            ),
            RegistrationState::Refused(
                "Alt+F9".to_string(),
                "the hotkey is already registered".to_string()
            )
        );
    }

    #[test]
    fn a_refused_chord_flips_back_to_registered_when_it_lands() {
        // The edit → re-register cycle's pin: the refused state is
        // not a tombstone — the next successful attempt replaces it.
        let refused = registration_state("Alt+Space", &Err("taken".to_string()));
        assert_eq!(
            refused,
            RegistrationState::Refused("Alt+Space".into(), "taken".into())
        );
        assert_eq!(
            registration_state("Ctrl+Q", &Ok(())),
            RegistrationState::Registered("Ctrl+Q".to_string())
        );
    }

    #[test]
    fn capture_hotkey_accepts_valid_gpui_chords() {
        let alt = Modifiers {
            alt: true,
            ..Modifiers::default()
        };
        assert_eq!(
            capture_hotkey(alt, " ", "Ctrl+`"),
            CaptureVerdict::Commit("Alt+Space".to_string())
        );
        assert_eq!(
            capture_hotkey(alt, "space", "Ctrl+`"),
            CaptureVerdict::Commit("Alt+Space".to_string())
        );

        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert_eq!(
            capture_hotkey(ctrl, "`", "Alt+Space"),
            CaptureVerdict::Commit("Ctrl+`".to_string())
        );
        assert_eq!(
            capture_hotkey(ctrl, "backquote", "Alt+Space"),
            CaptureVerdict::Commit("Ctrl+`".to_string())
        );
        assert_eq!(
            capture_hotkey(ctrl, "grave", "Alt+Space"),
            CaptureVerdict::Commit("Ctrl+`".to_string())
        );

        let ctrl_shift = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::default()
        };
        assert_eq!(
            capture_hotkey(ctrl_shift, "f12", "Alt+Space"),
            CaptureVerdict::Commit("Ctrl+Shift+F12".to_string())
        );

        let logo = Modifiers {
            logo: true,
            ..Modifiers::default()
        };
        assert_eq!(
            capture_hotkey(logo, "k", "Alt+Space"),
            CaptureVerdict::Commit("Super+K".to_string())
        );
        assert_eq!(
            capture_hotkey(alt, "enter", "Ctrl+`"),
            CaptureVerdict::Commit("Alt+Return".to_string())
        );
    }

    #[test]
    fn capture_hotkey_returns_own_on_canonical_match() {
        let alt = Modifiers {
            alt: true,
            ..Modifiers::default()
        };
        assert_eq!(
            capture_hotkey(alt, "space", "alt+space"),
            CaptureVerdict::Own
        );
        assert_eq!(
            capture_hotkey(alt, " ", "Option+Space"),
            CaptureVerdict::Own
        );
    }

    #[test]
    fn capture_hotkey_stays_armed_on_empty_or_bare_modifier() {
        let none = Modifiers::default();
        let alt = Modifiers {
            alt: true,
            ..Modifiers::default()
        };
        for key in [
            "", "shift", "control", "ctrl", "alt", "option", "super", "meta", "logo", "platform",
            "command", "cmd",
        ] {
            assert_eq!(
                capture_hotkey(none, key, "Alt+Space"),
                CaptureVerdict::BareModifier,
                "bare modifier '{key}' with no flags"
            );
            assert_eq!(
                capture_hotkey(alt, key, "Alt+Space"),
                CaptureVerdict::BareModifier,
                "bare modifier '{key}' with alt held"
            );
        }
    }

    #[test]
    fn capture_hotkey_refuses_bare_non_modifier_keys() {
        let none = Modifiers::default();
        assert_eq!(
            capture_hotkey(none, "a", "Alt+Space"),
            CaptureVerdict::NoModifier
        );
        assert_eq!(
            capture_hotkey(none, "f12", "Alt+Space"),
            CaptureVerdict::NoModifier
        );
        assert_eq!(
            capture_hotkey(none, "space", "Alt+Space"),
            CaptureVerdict::NoModifier
        );
    }

    #[test]
    fn capture_hotkey_refuses_unsupported_keys() {
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert_eq!(
            capture_hotkey(ctrl, "semicolon", "Alt+Space"),
            CaptureVerdict::Unsupported("semicolon".to_string())
        );
        assert_eq!(
            capture_hotkey(ctrl, "comma", "Alt+Space"),
            CaptureVerdict::Unsupported("comma".to_string())
        );
    }

    #[test]
    fn is_customized_compares_canonical_forms_and_flags_unparseable() {
        assert!(!is_customized("Alt+Space", "Alt+Space"));
        assert!(!is_customized("option+space", "Alt+Space"));
        assert!(!is_customized("control+backquote", "Ctrl+`"));
        assert!(is_customized("Ctrl+Shift+F12", "Alt+Space"));
        assert!(is_customized("not-a-hotkey", "Alt+Space"));
        assert!(is_customized("", "Alt+Space"));
    }

    #[test]
    fn registration_status_line_formats_each_state() {
        assert_eq!(registration_status_line(&RegistrationState::Inert), None);
        assert_eq!(
            registration_status_line(&RegistrationState::Registered("Alt+Space".to_string())),
            Some("registered: Alt+Space".to_string())
        );
        assert_eq!(
            registration_status_line(&RegistrationState::Refused(
                "Alt+Space".to_string(),
                "already taken".to_string()
            )),
            Some("not registered (Alt+Space): already taken".to_string())
        );
    }
}
