// SPDX-License-Identifier: GPL-3.0-only

//! The one-time ask about the GNOME Shell extension: its decision
//! table, the Shell's extension manager over the session bus, and the
//! extension's identity as this binary embeds it.
//!
//! The decision is pure, so the whole table is pinned with no bus
//! ([`ask_decision`]). The Shell client is `org.gnome.Shell.Extensions`
//! as `gnome-extensions enable` reaches it (extensions-tool
//! `src/main.c:104-116` at gnome-48): the Shell itself at
//! `/org/gnome/Shell`, not the activatable helper. Two members are all
//! the ask needs, and both are plain session-bus calls, so zbus
//! carries them and no dependency joins.
//!
//! Everything the Shell says is another program's word. It is read
//! with checked forms only, and an answer that cannot be read decides
//! nothing.

use std::collections::HashMap;
use std::future::Future;
use std::sync::LazyLock;
use std::time::Duration;

use serde::Deserialize;
use zbus::proxy;
use zbus::zvariant::{OwnedValue, Value};

use crate::core::transport::Verdict;

/// `state` in `GetExtensionInfo`'s answer when the extension is
/// switched on (`ExtensionState.ACTIVE`, `js/misc/extensionUtils.js`).
const ACTIVE: u8 = 1;
/// `state` in `GetExtensionInfo`'s answer when the Shell knows the
/// extension and it is switched off (`ExtensionState.INACTIVE`).
const INACTIVE: u8 = 2;

/// Bounds each call to the Shell. zbus 5 carries no default method
/// timeout, and a Shell that never answers must not hold the ask's
/// thread for good. The system-mode watch holds its boot read to the
/// same five seconds.
const CALL_DEADLINE: Duration = Duration::from_secs(5);

/// The extension's metadata as this binary embeds it
/// (`gnome-extension/metadata.json`): the two words the ask speaks.
#[derive(Deserialize)]
struct Metadata {
    uuid: String,
    #[serde(rename = "version-name")]
    version_name: String,
}

/// Parsed once. The tests in `main.rs` pin the file to parse and to
/// carry the crate's version, so a failure here cannot reach a build
/// that passed `just check`.
static METADATA: LazyLock<Metadata> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../gnome-extension/metadata.json"))
        .expect("gnome-extension/metadata.json parses: main.rs pins it")
});

/// The extension's uuid: the name of its install directory, and the
/// name the Shell knows it by.
pub fn uuid() -> &'static str {
    &METADATA.uuid
}

/// The version the Shell reports for the extension, equal to this
/// binary's version. A different one from an active extension means
/// the Shell still runs the copy an earlier install left.
pub fn version_name() -> &'static str {
    &METADATA.version_name
}

/// What the Shell said about the extension when boot asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// No `org.gnome.Shell` answered: not a GNOME Shell session, or
    /// one that could not be reached.
    Absent,
    /// An empty dictionary: the Shell has not scanned the extension,
    /// which is what an install during this session leaves.
    Unscanned,
    /// A non-empty answer that does not read as a state. It decides
    /// nothing.
    Unreadable,
    /// The state the Shell reported (`js/misc/extensionUtils.js`:
    /// `ACTIVE` 1, `INACTIVE` 2, `ERROR` 3, `OUT_OF_DATE` 4,
    /// `DOWNLOADING` 5, `INITIALIZED` 6, `DEACTIVATING` 7,
    /// `ACTIVATING` 8).
    State(u8),
}

/// The ask's whole decision, pure so it is a table test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Open the ask.
    Ask,
    /// Set `gnome_extension_asked` and show nothing. The line says why.
    Retire(&'static str),
    /// Set nothing and show nothing. The line says why.
    Skip(&'static str),
}

/// Whether a cold boot asks about the extension.
///
/// The cheap facts come first, so a boot they settle never looks at
/// the Shell at all. The ask opens under four conditions together: the
/// boot verdict is [`Verdict::PlainWindow`], the key is not set, the
/// first-run guide is retired (the two never open together), and the
/// Shell reports the extension `INACTIVE`. An `ACTIVE` extension was
/// switched on by hand, which sets the key and asks nothing.
///
/// `version_matches` says whether the version the Shell reported
/// equals [`version_name`]; `None` when it reported none. A mismatch
/// means the Shell still holds an earlier copy, which only a login
/// replaces, so nothing is asked or set until then.
/// What the three facts a boot already holds settle, before the Shell
/// is consulted: `Some(decision)` when they end the matter with no
/// look, `None` when the answer depends on what the Shell says.
/// [`ask_decision`] starts here, so a boot these settle never starts
/// the look's thread.
pub const fn settled_without_the_shell(
    mode: Verdict,
    asked: bool,
    guide_retired: bool,
) -> Option<Decision> {
    match (mode, asked, guide_retired) {
        (Verdict::X11Window, _, _) => {
            Some(Decision::Skip("an X11 session runs no GNOME Shell to ask"))
        }
        (Verdict::LayerShell, _, _) => {
            Some(Decision::Skip("a layer-shell desktop needs no extension"))
        }
        (Verdict::PlainWindow, true, _) => Some(Decision::Skip("the question was asked before")),
        (Verdict::PlainWindow, false, false) => Some(Decision::Skip(
            "the first-run guide is still in use; the question waits",
        )),
        (Verdict::PlainWindow, false, true) => None,
    }
}

pub const fn ask_decision(
    mode: Verdict,
    asked: bool,
    guide_retired: bool,
    seen: Seen,
    version_matches: Option<bool>,
) -> Decision {
    if let Some(settled) = settled_without_the_shell(mode, asked, guide_retired) {
        return settled;
    }
    match seen {
        Seen::Absent => Decision::Skip("no GNOME Shell answered; nothing to ask"),
        Seen::Unscanned => Decision::Skip(
            "the Shell has not scanned the extension yet; log out and back in after the install",
        ),
        Seen::Unreadable => Decision::Skip("the Shell's answer could not be read; nothing to ask"),
        Seen::State(ACTIVE) => match version_matches {
            Some(false) => Decision::Retire(
                "the extension is already on, from an earlier copy than this build ships; log out and back in",
            ),
            Some(true) | None => Decision::Retire("the extension is already on"),
        },
        Seen::State(INACTIVE) => match version_matches {
            Some(false) => Decision::Skip(
                "the Shell scanned an earlier copy of the extension than this build ships; log out and back in",
            ),
            Some(true) | None => Decision::Ask,
        },
        Seen::State(state) => Decision::Skip(other_state_line(state)),
    }
}

/// The line for a state that is neither off nor on. The words are the
/// names `js/misc/extensionUtils.js` gives them.
const fn other_state_line(state: u8) -> &'static str {
    match state {
        3 => "the Shell holds the extension in error; nothing is asked",
        4 => "the Shell holds the extension out of date for this Shell; nothing is asked",
        5 => "the Shell is downloading the extension; nothing is asked",
        6 => "the Shell has loaded the extension but not switched it on; nothing is asked",
        7 | 8 => "the Shell is changing the extension's state; nothing is asked this start",
        _ => "the Shell reports the extension in an unknown state; nothing is asked",
    }
}

/// One answer of `GetExtensionInfo`, read: the state it names, and
/// whether the version it reports equals the embedded one (`None`
/// when it reports none).
fn read(info: &HashMap<String, OwnedValue>) -> (Seen, Option<bool>) {
    if info.is_empty() {
        return (Seen::Unscanned, None);
    }
    let Some(state) = info.get("state").and_then(|value| whole_u8(value)) else {
        return (Seen::Unreadable, None);
    };
    let version_matches = info
        .get("version-name")
        .and_then(|value| String::try_from(&**value).ok())
        .map(|reported| reported == version_name());
    (Seen::State(state), version_matches)
}

/// A bus value as a `u8`, when it is a whole number that fits. The
/// Shell sends its numbers from JavaScript, as doubles or as integers
/// of any width. A fraction, a non-number, or a value out of range is
/// not a number this build can use.
fn whole_u8(value: &Value<'_>) -> Option<u8> {
    let whole = match value {
        Value::U8(n) => i128::from(*n),
        Value::I16(n) => i128::from(*n),
        Value::U16(n) => i128::from(*n),
        Value::I32(n) => i128::from(*n),
        Value::U32(n) => i128::from(*n),
        Value::I64(n) => i128::from(*n),
        Value::U64(n) => i128::from(*n),
        Value::F64(n) => {
            // Whole when truncation changes nothing: a fraction stops
            // here. NaN and infinity do not, since each subtracts to
            // NaN, which is greater than nothing.
            if (n.trunc() - *n).abs() > f64::EPSILON {
                return None;
            }
            // The text route turns the double into an exact integer
            // with no cast, and it is what rejects NaN and infinity,
            // whose text is no number.
            n.trunc().to_string().parse().ok()?
        }
        _ => return None,
    };
    u8::try_from(whole).ok()
}

/// The Shell's own extension manager, as `gnome-extensions enable`
/// reaches it (extensions-tool `src/main.c:104-116` at gnome-48): the
/// Shell itself at `/org/gnome/Shell`, not the activatable helper.
/// Two members are all the ask needs, and both are plain session-bus
/// calls, so zbus carries them and no dependency joins.
#[proxy(
    interface = "org.gnome.Shell.Extensions",
    default_service = "org.gnome.Shell",
    default_path = "/org/gnome/Shell"
)]
trait ShellExtensions {
    /// `GetExtensionInfo(uuid) → a{sv}`. An empty dictionary is the
    /// Shell's answer for a uuid it has not scanned
    /// (`js/ui/shellDBus.js:442-445`).
    fn get_extension_info(&self, uuid: &str) -> zbus::Result<HashMap<String, OwnedValue>>;

    /// `EnableExtension(uuid) → b`. False for an unscanned uuid, and
    /// then nothing is written (`js/ui/extensionSystem.js:275-277`).
    fn enable_extension(&self, uuid: &str) -> zbus::Result<bool>;
}

/// Asks the Shell what it knows about the extension, and reads the
/// answer.
///
/// Every failure is [`Seen::Absent`]: no Shell owns the name (a
/// compositor that is neither layer-shell nor GNOME), no session bus,
/// a transport error, or silence past the deadline. None of those is
/// something a person can act on, so none is reported as an error.
pub async fn look() -> (Seen, Option<bool>) {
    match zbus::Connection::session().await {
        Ok(connection) => look_on(&connection).await,
        Err(_) => (Seen::Absent, None),
    }
}

/// [`look`] on a connection the caller already holds.
pub async fn look_on(connection: &zbus::Connection) -> (Seen, Option<bool>) {
    let call = async {
        let shell = ShellExtensionsProxy::new(connection).await?;
        shell.get_extension_info(uuid()).await
    };
    match tokio::time::timeout(CALL_DEADLINE, call).await {
        Ok(Ok(info)) => read(&info),
        Ok(Err(_)) | Err(_) => (Seen::Absent, None),
    }
}

/// What one ask to switch the extension on came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Switched {
    /// The Shell switched the extension on.
    On,
    /// The Shell answered false: it knows no such uuid, and it wrote
    /// nothing. A login after the install makes it known.
    Refused,
    /// No answer came. The text says which failure, for the log.
    Unanswered(String),
}

/// Switches the extension `uuid` names on, the call `gnome-extensions
/// enable` makes. The call is bounded by [`CALL_DEADLINE`] and every
/// outcome is a value, so the thread it runs on has nothing to unwrap.
pub async fn enable(uuid: &str) -> Switched {
    let call = async {
        let connection = zbus::Connection::session().await?;
        ShellExtensionsProxy::new(&connection)
            .await?
            .enable_extension(uuid)
            .await
    };
    match tokio::time::timeout(CALL_DEADLINE, call).await {
        Ok(Ok(true)) => Switched::On,
        Ok(Ok(false)) => Switched::Refused,
        Ok(Err(err)) => Switched::Unanswered(err.to_string()),
        Err(_) => Switched::Unanswered(format!(
            "no answer within {} seconds",
            CALL_DEADLINE.as_secs()
        )),
    }
}

/// [`look`] for a thread of its own: a current-thread runtime, blocked
/// on until the look answers (the system-mode watch's shape).
pub fn look_blocking() -> (Seen, Option<bool>) {
    block_on(look()).unwrap_or((Seen::Absent, None))
}

/// [`enable`] for a thread of its own, on the same shape.
pub fn enable_blocking(uuid: &str) -> Switched {
    block_on(enable(uuid)).unwrap_or_else(Switched::Unanswered)
}

/// Runs `call` to its end on a runtime built for this one call. A
/// runtime that cannot be built is one more way of not being answered.
fn block_on<T>(call: impl Future<Output = T>) -> Result<T, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let runtime = runtime.map_err(|err| format!("no runtime for the call: {err}"))?;
    Ok(runtime.block_on(call))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use futures::join;
    use zbus::connection;

    /// Bounded so a broken wire path fails the test instead of hanging it.
    const WIRE_TEST_TIMEOUT: Duration = Duration::from_secs(30);

    fn current_thread_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
    }

    // --- the embedded metadata ---

    #[test]
    fn uuid_and_version_come_from_the_embedded_file() {
        assert_eq!(uuid(), "dropterm@l1br3-io.github.io");
        assert_eq!(version_name(), env!("CARGO_PKG_VERSION"));
    }

    // --- reading one answer ---

    /// An answer dictionary out of `(name, value)` pairs.
    fn info(entries: &[(&str, Value<'_>)]) -> HashMap<String, OwnedValue> {
        entries
            .iter()
            .map(|(name, value)| {
                (
                    (*name).to_string(),
                    OwnedValue::try_from(value.clone()).expect("a valid value"),
                )
            })
            .collect()
    }

    #[test]
    fn an_empty_answer_is_unscanned() {
        assert_eq!(read(&HashMap::new()), (Seen::Unscanned, None));
    }

    #[test]
    fn the_state_reads_from_every_numeric_shape_the_bus_carries() {
        for state in [
            Value::F64(f64::from(INACTIVE)),
            Value::U8(INACTIVE),
            Value::U16(u16::from(INACTIVE)),
            Value::U32(u32::from(INACTIVE)),
            Value::U64(u64::from(INACTIVE)),
            Value::I16(i16::from(INACTIVE)),
            Value::I32(i32::from(INACTIVE)),
            Value::I64(i64::from(INACTIVE)),
        ] {
            assert_eq!(
                read(&info(&[("state", state.clone())])),
                (Seen::State(INACTIVE), None),
                "{state:?}"
            );
        }
    }

    #[test]
    fn a_state_that_is_not_a_whole_u8_leaves_the_answer_unreadable() {
        for state in [
            Value::F64(2.5),
            Value::F64(f64::NAN),
            Value::F64(f64::INFINITY),
            Value::F64(-2.0),
            Value::F64(256.0),
            Value::U16(u16::MAX),
            Value::U32(u32::MAX),
            Value::U64(u64::MAX),
            Value::I32(-1),
            Value::Str("2".into()),
            Value::Bool(true),
        ] {
            assert_eq!(
                read(&info(&[("state", state.clone())])),
                (Seen::Unreadable, None),
                "{state:?}"
            );
        }
    }

    #[test]
    fn an_answer_with_no_state_is_unreadable() {
        // Non-empty, so not the Shell's "unscanned": it says nothing
        // this build can act on.
        let only_a_version = info(&[("version-name", Value::from(version_name()))]);

        assert_eq!(read(&only_a_version), (Seen::Unreadable, None));
    }

    #[test]
    fn the_reported_version_is_compared_with_the_embedded_one() {
        let state = || ("state", Value::F64(f64::from(ACTIVE)));
        let same = info(&[state(), ("version-name", Value::from(version_name()))]);
        let other = info(&[state(), ("version-name", Value::from("0.0.1"))]);
        let not_a_string = info(&[state(), ("version-name", Value::U32(1))]);
        let none = info(&[state()]);

        assert_eq!(read(&same), (Seen::State(ACTIVE), Some(true)));
        assert_eq!(read(&other), (Seen::State(ACTIVE), Some(false)));
        assert_eq!(read(&not_a_string), (Seen::State(ACTIVE), None));
        assert_eq!(read(&none), (Seen::State(ACTIVE), None));
    }

    // --- the decision table ---

    /// Every answer the table can meet, beyond the three shapes.
    fn every_seen() -> Vec<Seen> {
        let mut seen = vec![Seen::Absent, Seen::Unscanned, Seen::Unreadable];
        seen.extend((0..=9).map(Seen::State));
        seen.push(Seen::State(u8::MAX));
        seen
    }

    #[test]
    fn the_one_ask_is_an_unasked_plain_window_boot_with_the_guide_retired_and_the_extension_off() {
        for version_matches in [None, Some(true)] {
            assert_eq!(
                ask_decision(
                    Verdict::PlainWindow,
                    false,
                    true,
                    Seen::State(INACTIVE),
                    version_matches
                ),
                Decision::Ask
            );
        }
    }

    #[test]
    fn the_whole_table_asks_in_one_situation_only() {
        // The product of every input: three verdicts, both values of
        // the key and of the guide, every answer, and all three
        // version answers. One situation asks, the row of the test
        // above, spelled once for a Shell that reports no version and
        // once for one that reports this build's.
        let mut asking = Vec::new();
        for mode in [
            Verdict::PlainWindow,
            Verdict::X11Window,
            Verdict::LayerShell,
        ] {
            for asked in [false, true] {
                for guide_retired in [false, true] {
                    for seen in every_seen() {
                        for version_matches in [None, Some(true), Some(false)] {
                            if asks(ask_decision(
                                mode,
                                asked,
                                guide_retired,
                                seen,
                                version_matches,
                            )) {
                                asking.push((mode, asked, guide_retired, seen, version_matches));
                            }
                        }
                    }
                }
            }
        }

        assert_eq!(
            asking,
            vec![
                (
                    Verdict::PlainWindow,
                    false,
                    true,
                    Seen::State(INACTIVE),
                    None,
                ),
                (
                    Verdict::PlainWindow,
                    false,
                    true,
                    Seen::State(INACTIVE),
                    Some(true),
                ),
            ]
        );
    }

    fn asks(decision: Decision) -> bool {
        decision == Decision::Ask
    }

    #[test]
    fn the_cheap_facts_settle_every_boot_but_an_unasked_plain_window_with_the_guide_retired() {
        for mode in [Verdict::X11Window, Verdict::LayerShell] {
            for asked in [false, true] {
                for guide_retired in [false, true] {
                    let settled = settled_without_the_shell(mode, asked, guide_retired);
                    assert!(
                        matches!(settled, Some(Decision::Skip(_))),
                        "{mode:?}, asked={asked}, guide={guide_retired}: {settled:?}"
                    );
                }
            }
        }
        for (asked, guide_retired) in [(true, false), (true, true), (false, false)] {
            let settled = settled_without_the_shell(Verdict::PlainWindow, asked, guide_retired);
            assert!(
                matches!(settled, Some(Decision::Skip(_))),
                "asked={asked}, guide={guide_retired}: {settled:?}"
            );
        }
        assert_eq!(
            settled_without_the_shell(Verdict::PlainWindow, false, true),
            None
        );
    }

    #[test]
    fn a_settled_boot_decides_the_same_whatever_the_shell_would_have_said() {
        // The whole point of consulting the cheap facts first: their
        // decision is the table's, with no look at the Shell.
        for mode in [
            Verdict::PlainWindow,
            Verdict::X11Window,
            Verdict::LayerShell,
        ] {
            for asked in [false, true] {
                for guide_retired in [false, true] {
                    if let Some(settled) = settled_without_the_shell(mode, asked, guide_retired) {
                        for seen in every_seen() {
                            assert_eq!(
                                ask_decision(mode, asked, guide_retired, seen, None),
                                settled,
                                "{mode:?}, asked={asked}, guide={guide_retired}, {seen:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn another_verdict_skips_whatever_else_is_true() {
        for mode in [Verdict::X11Window, Verdict::LayerShell] {
            for asked in [false, true] {
                for guide_retired in [false, true] {
                    for seen in every_seen() {
                        let Decision::Skip(line) =
                            ask_decision(mode, asked, guide_retired, seen, None)
                        else {
                            panic!(
                                "{mode:?} must skip, asked={asked}, guide={guide_retired}, {seen:?}"
                            );
                        };
                        assert!(!line.is_empty(), "the skip says why");
                    }
                }
            }
        }
    }

    #[test]
    fn an_asked_key_skips() {
        for guide_retired in [false, true] {
            for seen in every_seen() {
                let decision = ask_decision(Verdict::PlainWindow, true, guide_retired, seen, None);
                assert!(matches!(decision, Decision::Skip(_)), "{decision:?}");
            }
        }
    }

    #[test]
    fn an_unretired_guide_skips_and_sets_nothing() {
        for seen in every_seen() {
            let decision = ask_decision(Verdict::PlainWindow, false, false, seen, None);
            assert!(matches!(decision, Decision::Skip(_)), "{decision:?}");
        }
    }

    #[test]
    fn no_shell_on_the_bus_skips_with_one_line() {
        let decision = ask_decision(Verdict::PlainWindow, false, true, Seen::Absent, None);

        assert_eq!(
            decision,
            Decision::Skip("no GNOME Shell answered; nothing to ask")
        );
    }

    #[test]
    fn an_unscanned_extension_skips_and_a_login_is_the_line() {
        let decision = ask_decision(Verdict::PlainWindow, false, true, Seen::Unscanned, None);
        let Decision::Skip(line) = decision else {
            panic!("{decision:?}")
        };

        assert!(line.contains("log out and back in"), "{line}");
    }

    #[test]
    fn an_unreadable_answer_skips() {
        assert!(matches!(
            ask_decision(Verdict::PlainWindow, false, true, Seen::Unreadable, None),
            Decision::Skip(_)
        ));
    }

    #[test]
    fn an_active_extension_retires_the_key_and_asks_nothing() {
        for version_matches in [None, Some(true)] {
            assert_eq!(
                ask_decision(
                    Verdict::PlainWindow,
                    false,
                    true,
                    Seen::State(ACTIVE),
                    version_matches
                ),
                Decision::Retire("the extension is already on")
            );
        }
    }

    #[test]
    fn a_stale_active_extension_retires_the_key_and_says_to_log_out() {
        let Decision::Retire(line) = ask_decision(
            Verdict::PlainWindow,
            false,
            true,
            Seen::State(ACTIVE),
            Some(false),
        ) else {
            panic!("an active extension retires the key")
        };

        assert!(line.contains("log out and back in"), "{line}");
    }

    #[test]
    fn a_stale_inactive_extension_is_not_asked_about_yet() {
        // The Shell holds an earlier copy than this build ships. The
        // key stays unset, so the ask can open after a login.
        let decision = ask_decision(
            Verdict::PlainWindow,
            false,
            true,
            Seen::State(INACTIVE),
            Some(false),
        );
        let Decision::Skip(line) = decision else {
            panic!("{decision:?}")
        };

        assert!(line.contains("log out and back in"), "{line}");
    }

    #[test]
    fn every_state_but_off_and_on_skips_with_its_own_line() {
        let expected = [
            (0, "unknown"),
            (3, "error"),
            (4, "out of date"),
            (5, "downloading"),
            (6, "loaded"),
            (7, "changing"),
            (8, "changing"),
            (9, "unknown"),
            (u8::MAX, "unknown"),
        ];
        for (state, word) in expected {
            let decision =
                ask_decision(Verdict::PlainWindow, false, true, Seen::State(state), None);
            let Decision::Skip(line) = decision else {
                panic!("state {state} must skip: {decision:?}")
            };
            assert!(line.contains(word), "state {state}: {line}");
        }
    }

    // --- the Shell client, over a peer-to-peer pair ---

    /// The Shell's two members as a mock serves them: what it says
    /// about the extension, what it answers to a switch-on, and every
    /// uuid it was asked for.
    struct ShellMock {
        scanned: bool,
        state: u8,
        version_name: Option<String>,
        switches_on: bool,
        asked: Arc<Mutex<Vec<String>>>,
    }

    #[zbus::interface(name = "org.gnome.Shell.Extensions")]
    impl ShellMock {
        fn get_extension_info(&self, uuid: String) -> HashMap<String, OwnedValue> {
            self.asked.lock().expect("asked lock").push(uuid);
            let mut info = HashMap::new();
            if self.scanned {
                let state =
                    OwnedValue::try_from(Value::F64(f64::from(self.state))).expect("a valid value");
                info.insert("state".to_string(), state);
                if let Some(version_name) = &self.version_name {
                    let version = OwnedValue::try_from(Value::from(version_name.as_str()))
                        .expect("a valid value");
                    info.insert("version-name".to_string(), version);
                }
            }
            info
        }

        fn enable_extension(&self, uuid: String) -> bool {
            self.asked.lock().expect("asked lock").push(uuid);
            self.switches_on
        }
    }

    /// A peer-to-peer pair with the mock served at the Shell's object
    /// path, the shape `dbus_state`'s wire tests use: both ends of the
    /// handshake are driven together, or the SASL exchange deadlocks.
    async fn shell_pair(mock: ShellMock) -> (zbus::Connection, zbus::Connection) {
        let guid: zbus::Guid = "664a0d6b8db84a7e9e41e46a2d2817ba"
            .parse()
            .expect("valid guid");
        let (server_stream, client_stream) =
            tokio::net::UnixStream::pair().expect("unix socket pair");
        let (server, client) = join!(
            connection::Builder::unix_stream(server_stream)
                .server(guid)
                .expect("server guid")
                .p2p()
                .serve_at("/org/gnome/Shell", mock)
                .expect("serve the mock")
                .build(),
            connection::Builder::unix_stream(client_stream)
                .p2p()
                .build()
        );

        (
            server.expect("server connection"),
            client.expect("client connection"),
        )
    }

    fn asked_log() -> Arc<Mutex<Vec<String>>> {
        Arc::new(Mutex::new(Vec::new()))
    }

    #[test]
    fn an_unscanned_uuid_comes_back_unscanned() {
        current_thread_runtime().block_on(async {
            tokio::time::timeout(WIRE_TEST_TIMEOUT, async {
                let asked = asked_log();
                let (_server, client) = shell_pair(ShellMock {
                    scanned: false,
                    state: 0,
                    version_name: None,
                    switches_on: false,
                    asked: Arc::clone(&asked),
                })
                .await;

                assert_eq!(look_on(&client).await, (Seen::Unscanned, None));
                assert_eq!(*asked.lock().expect("asked lock"), [uuid()]);
            })
            .await
            .expect("wire test timed out");
        });
    }

    #[test]
    fn a_scanned_uuid_comes_back_in_its_state_with_its_version() {
        current_thread_runtime().block_on(async {
            tokio::time::timeout(WIRE_TEST_TIMEOUT, async {
                let (_server, client) = shell_pair(ShellMock {
                    scanned: true,
                    state: INACTIVE,
                    version_name: Some(version_name().to_string()),
                    switches_on: false,
                    asked: asked_log(),
                })
                .await;

                assert_eq!(look_on(&client).await, (Seen::State(INACTIVE), Some(true)));
            })
            .await
            .expect("wire test timed out");
        });
    }

    #[test]
    fn the_switch_on_call_returns_the_shell_answer_and_names_the_uuid() {
        for switches_on in [true, false] {
            current_thread_runtime().block_on(async {
                tokio::time::timeout(WIRE_TEST_TIMEOUT, async {
                    let asked = asked_log();
                    let (_server, client) = shell_pair(ShellMock {
                        scanned: true,
                        state: INACTIVE,
                        version_name: None,
                        switches_on,
                        asked: Arc::clone(&asked),
                    })
                    .await;
                    let proxy = ShellExtensionsProxy::new(&client).await.expect("proxy");

                    assert_eq!(proxy.enable_extension(uuid()).await, Ok(switches_on));
                    assert_eq!(*asked.lock().expect("asked log"), [uuid()]);
                })
                .await
                .expect("wire test timed out");
            });
        }
    }
}
