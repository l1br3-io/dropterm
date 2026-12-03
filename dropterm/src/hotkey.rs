// SPDX-License-Identifier: GPL-3.0-only

//! The summon hotkey's mac registration shell (macos-hotkey): the
//! portable half lives in [`dropterm::core::hotkey`] — the parser,
//! its truth table, and the registration-state machine — and this
//! module converts a parsed chord onto `global-hotkey`'s Carbon-backed
//! registration, owns the registrar's lifecycle, and hands the fired
//! key to the shell's pump, which drives the same toggle decision the
//! forwarded CLI verb feeds ([`crate::app_shell::Shell::dispatch`]).
//! No parallel show/hide path exists to drift.
//!
//! Lifecycle: the registrar is created on the main thread at boot
//! (the manager registers its Carbon handler on the application event
//! target, serviced by GPUI's `NSApp` loop), the config's chord
//! registers before the first frame, an echo-driven edit
//! re-registers live, and the manager's own `Drop` — the app's quit —
//! unregisters every key and removes the handler. A refused
//! registration (the key taken by another app) surfaces in the
//! drawer's field ([`dropterm::core::hotkey::RegistrationState`]);
//! the CLI verbs keep working regardless.

use dropterm::core::hotkey::{Hotkey, Key};

/// The parsed chord onto the binding crate's shape — total over what
/// the parser produces (single ASCII letters and digits, F1 through
/// F12, and the named-key table), so no registration ever meets an
/// untranslatable key.
pub(crate) fn to_global_hotkey(hotkey: Hotkey) -> global_hotkey::hotkey::HotKey {
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};

    let mut mods = Modifiers::empty();
    if hotkey.modifiers.ctrl {
        mods |= Modifiers::CONTROL;
    }
    if hotkey.modifiers.alt {
        mods |= Modifiers::ALT;
    }
    if hotkey.modifiers.shift {
        mods |= Modifiers::SHIFT;
    }
    if hotkey.modifiers.logo {
        // META is the crate's current spelling of the Command flag;
        // register maps it (and the deprecated SUPER alias) onto the
        // same Carbon cmdKey mask.
        mods |= Modifiers::META;
    }
    let key = match hotkey.key {
        Key::Char(ch) => letter_or_digit_code(ch),
        Key::F(n) => match n {
            1 => Code::F1,
            2 => Code::F2,
            3 => Code::F3,
            4 => Code::F4,
            5 => Code::F5,
            6 => Code::F6,
            7 => Code::F7,
            8 => Code::F8,
            9 => Code::F9,
            10 => Code::F10,
            11 => Code::F11,
            _ => Code::F12,
        },
        Key::Space => Code::Space,
        Key::Tab => Code::Tab,
        Key::Return => Code::Enter,
        Key::Escape => Code::Escape,
        Key::Up => Code::ArrowUp,
        Key::Down => Code::ArrowDown,
        Key::Left => Code::ArrowLeft,
        Key::Right => Code::ArrowRight,
        Key::Home => Code::Home,
        Key::End => Code::End,
        Key::PageUp => Code::PageUp,
        Key::PageDown => Code::PageDown,
        Key::Insert => Code::Insert,
        Key::Delete => Code::Delete,
        Key::Backspace => Code::Backspace,
        Key::Backquote => Code::Backquote,
    };
    HotKey::new(Some(mods), key)
}

/// The single-character half of the code table: one ASCII letter or
/// digit onto its physical-key code.
fn letter_or_digit_code(ch: char) -> global_hotkey::hotkey::Code {
    use global_hotkey::hotkey::Code;
    match ch {
        'A' => Code::KeyA,
        'B' => Code::KeyB,
        'C' => Code::KeyC,
        'D' => Code::KeyD,
        'E' => Code::KeyE,
        'F' => Code::KeyF,
        'G' => Code::KeyG,
        'H' => Code::KeyH,
        'I' => Code::KeyI,
        'J' => Code::KeyJ,
        'K' => Code::KeyK,
        'L' => Code::KeyL,
        'M' => Code::KeyM,
        'N' => Code::KeyN,
        'O' => Code::KeyO,
        'P' => Code::KeyP,
        'Q' => Code::KeyQ,
        'R' => Code::KeyR,
        'S' => Code::KeyS,
        'T' => Code::KeyT,
        'U' => Code::KeyU,
        'V' => Code::KeyV,
        'W' => Code::KeyW,
        'X' => Code::KeyX,
        'Y' => Code::KeyY,
        'Z' => Code::KeyZ,
        '0' => Code::Digit0,
        '1' => Code::Digit1,
        '2' => Code::Digit2,
        '3' => Code::Digit3,
        '4' => Code::Digit4,
        '5' => Code::Digit5,
        '6' => Code::Digit6,
        '7' => Code::Digit7,
        '8' => Code::Digit8,
        _ => Code::Digit9,
    }
}

/// The registration shell the shell owns: the manager held from boot
/// to quit (its `Drop` unregisters every key and removes the Carbon
/// handler), the standing chord tracked for the echo path's live
/// re-registration.
pub(crate) struct HotkeyRegistrar {
    manager: Option<global_hotkey::GlobalHotKeyManager>,
    registered: Option<global_hotkey::hotkey::HotKey>,
}

impl HotkeyRegistrar {
    /// The boot-time manager, on the main thread. A creation failure
    /// (never yet seen in the wild) degrades to a dead registrar:
    /// every later apply refuses with its reason, logged loudly, and
    /// the CLI verbs keep working.
    pub(crate) fn boot() -> Self {
        match global_hotkey::GlobalHotKeyManager::new() {
            Ok(manager) => Self {
                manager: Some(manager),
                registered: None,
            },
            Err(err) => {
                eprintln!("dropterm: the global hotkey manager failed to start: {err}");
                Self {
                    manager: None,
                    registered: None,
                }
            }
        }
    }

    /// Apply `spec`: parse, unregister whatever stands, register the
    /// chord. The `Err` text is the drawer field's refusal reason.
    pub(crate) fn apply(&mut self, spec: &str) -> Result<(), String> {
        let hotkey = dropterm::core::hotkey::parse_hotkey(spec).map_err(|err| err.to_string())?;
        let chord = to_global_hotkey(hotkey);
        let manager = self
            .manager
            .as_ref()
            .ok_or_else(|| "the hotkey manager is not running".to_string())?;
        if let Some(current) = self.registered.take() {
            manager
                .unregister(current)
                .map_err(|err| format!("the standing chord would not release: {err}"))?;
        }
        manager
            .register(chord)
            .map_err(|err| format!("the key is already taken or refused: {err}"))?;
        self.registered = Some(chord);
        Ok(())
    }
}

/// The delivery hook, installed once at boot. The crate reports one
/// press of the registered chord as two events: `Pressed` at key-down
/// and `Released` at key-up. Only the press half is a summon, so each
/// press owes the pump one wake ([`deliver`]). The wake carries no
/// payload because the manager holds only our chord, and the pump's
/// drain maps each wake onto the toggle. The closure rides the
/// crate's `Send + Sync` contract; the std sender needs the mutex
/// for it.
pub(crate) fn install_event_handler(wake: std::sync::mpsc::Sender<()>) {
    let wake = std::sync::Mutex::new(wake);
    global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(move |event| {
        deliver(event, &wake.lock().expect("the wake sender never poisons"));
    }));
}

/// One fired crate event onto the pump's wake queue: a press wakes
/// once, and the same press's release never does. Waking on both
/// turned one press into two toggles, the first undone at key-up
/// whenever the release outlived the toggle debounce.
fn deliver(event: global_hotkey::GlobalHotKeyEvent, wake: &std::sync::mpsc::Sender<()>) {
    if event.state() == global_hotkey::HotKeyState::Pressed {
        let _ = wake.send(());
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod delivery_tests {
    // The press/release seam's pins: the crate reports one press of
    // the chord as two events, and only the press half is a summon.
    use super::deliver;
    use global_hotkey::{GlobalHotKeyEvent, HotKeyState};

    fn event(state: HotKeyState) -> GlobalHotKeyEvent {
        GlobalHotKeyEvent { id: 0, state }
    }

    #[test]
    fn one_press_wakes_the_pump_once_its_release_wakes_nothing() {
        let (wake, fired) = std::sync::mpsc::channel::<()>();
        deliver(event(HotKeyState::Pressed), &wake);
        deliver(event(HotKeyState::Released), &wake);
        assert_eq!(
            fired.try_iter().count(),
            1,
            "one press is one toggle: the release is the same press's echo"
        );
    }

    #[test]
    fn a_release_alone_wakes_nothing() {
        let (wake, fired) = std::sync::mpsc::channel::<()>();
        deliver(event(HotKeyState::Released), &wake);
        assert_eq!(fired.try_iter().count(), 0);
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod conversion_tests {
    // The conversion's headless pins: the modifier flags and the key
    // table land on the crate's shape, one representative per family
    // plus the whole single-character space — the totality claim the
    // registration shell leans on.
    use super::to_global_hotkey;
    use dropterm::core::hotkey::{Hotkey, Key, parse_hotkey};
    use global_hotkey::hotkey::{Code, Modifiers};

    #[test]
    fn the_default_chord_converts_onto_alt_space() {
        let hotkey = parse_hotkey("Alt+Space").expect("the default parses");
        let chord = to_global_hotkey(hotkey);
        assert_eq!(chord.key, Code::Space);
        assert!(chord.mods.contains(Modifiers::ALT));
        assert!(!chord.mods.contains(Modifiers::CONTROL));
    }

    #[test]
    fn modifier_flags_convert_whole() {
        let hotkey = parse_hotkey("Ctrl+Shift+Super+T").expect("parses");
        let chord = to_global_hotkey(hotkey);
        assert!(chord.mods.contains(Modifiers::CONTROL));
        assert!(chord.mods.contains(Modifiers::SHIFT));
        assert!(chord.mods.contains(Modifiers::META));
        assert_eq!(chord.key, Code::KeyT);
    }

    #[test]
    fn every_family_of_key_converts() {
        let cases = [
            ("Ctrl+A", Code::KeyA),
            ("Ctrl+5", Code::Digit5),
            ("Alt+F9", Code::F9),
            ("Alt+Return", Code::Enter),
            ("Alt+Esc", Code::Escape),
            ("Super+Up", Code::ArrowUp),
            ("Super+End", Code::End),
            ("Ctrl+PageDown", Code::PageDown),
            ("Ctrl+Insert", Code::Insert),
            ("Ctrl+Backspace", Code::Backspace),
            ("Ctrl+`", Code::Backquote),
        ];
        for (spec, code) in cases {
            let hotkey = parse_hotkey(spec).expect("the spec parses");
            assert_eq!(to_global_hotkey(hotkey).key, code, "{spec}");
        }
    }

    #[test]
    fn every_key_the_parser_can_produce_converts() {
        // Totality over the parser's whole output space: every ASCII
        // letter and digit, F1 through F12, and every named variant —
        // no key the drawer can commit ever meets a missing arm.
        let keys = (1u8..=12)
            .map(Key::F)
            .chain([
                Key::Space,
                Key::Tab,
                Key::Return,
                Key::Escape,
                Key::Up,
                Key::Down,
                Key::Left,
                Key::Right,
                Key::Home,
                Key::End,
                Key::PageUp,
                Key::PageDown,
                Key::Insert,
                Key::Delete,
                Key::Backspace,
                Key::Backquote,
            ])
            .chain(
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
                    .iter()
                    .map(|b| Key::Char(*b as char)),
            )
            .collect::<Vec<_>>();
        assert_eq!(keys.len(), 12 + 16 + 36);
        for key in keys {
            let hotkey = Hotkey {
                modifiers: dropterm::core::hotkey::Modifiers::default(),
                key,
            };
            let _ = to_global_hotkey(hotkey);
        }
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod probe {
    // mh-2's integration probe (decision 1): the crate's manager
    // comes up in a plain mac process, takes a throwaway key
    // (F19 — nothing a user binds), registers through Carbon's
    // RegisterEventHotKey (the Ok), and lets it go cleanly.
    // Registration is the agent-observable half of the probe;
    // delivery rides the GPUI loop the shell wires (the crate's
    // designed integration for NSApp-loop applications — the same
    // shape winit/tao run) and the owner's C2 walk pins the
    // end-to-end truth.
    #[test]
    #[ignore = "hand-run probe: registers a real global hotkey (F19) for its duration; run with just test the_probe_registers_and_releases_a_thrownaway_key -- --exact --ignored"]
    fn the_probe_registers_and_releases_a_thrownaway_key() {
        use global_hotkey::hotkey::{Code, HotKey};

        let manager =
            global_hotkey::GlobalHotKeyManager::new().expect("the manager comes up on the mac");
        let throwaway = HotKey::new(None, Code::F19);
        // Carbon's RegisterEventHotKey answers noErr — the crate's
        // Ok — the registration evidence itself.
        manager
            .register(throwaway)
            .expect("the throwaway key registers");
        manager
            .unregister(throwaway)
            .expect("the throwaway key releases");
    }

    // The registrar's own probe, the same hand-run shape: two
    // different chords apply in sequence — the edit → re-register
    // cycle over real Carbon registrations.
    #[test]
    #[ignore = "hand-run probe: registers two real global hotkeys in sequence; run with just test the_registrar_applies_two_chords_in_sequence -- --exact --ignored"]
    fn the_registrar_applies_two_chords_in_sequence() {
        let mut registrar = super::HotkeyRegistrar::boot();
        registrar
            .apply("Ctrl+F19")
            .expect("the first chord registers");
        registrar
            .apply("Alt+F19")
            .expect("the re-registered chord registers");
        // A refused spec leaves the standing chord gone (the honest
        // state): the parse miss refuses before any Carbon call.
        assert!(registrar.apply("Hyper+F19").is_err());
    }
}
