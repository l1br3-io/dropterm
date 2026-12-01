// SPDX-License-Identifier: GPL-3.0-only

//! The plugin clipboard verbs' transport (clipboard-verb spec):
//! `dropterm.clipboard` moves text through the data-control protocol
//! on the host thread. The pane's own seam (`terminal/clipboard.rs`)
//! belongs to the bin and speaks GPUI, which the host thread never
//! holds, so this module is its lib-side twin: the cap, the options,
//! the one refusal type, the transport seam, and the live pair. The
//! twin's cost is that where a compositor offers no data-control the
//! verbs answer empty while the pane's paste still works.
//!
//! Beside the verbs the file holds the clipboard watch (clipboard-
//! signal spec): the session every start makes, the real one over the
//! same protocol, and the owner that keeps one watcher thread while a
//! plugin declares `clipboard-watch`. The watch shares the verbs' cap
//! and drain, so one number bounds both roads.

use std::collections::BTreeSet;
use std::fmt;
use std::io::Read;
use std::sync::PoisonError;
// The Linux watch and the tests' fakes read it.
#[cfg(any(target_os = "linux", test))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

// The crate speaks Wayland's data-control protocol and sits behind the
// Linux dependency table (windows-build; the owner's ruling at Task 2's
// stop, B): every item below that names it is Linux's, and an arm
// beside each answers the protocol's absence off Linux.
#[cfg(target_os = "linux")]
use wl_clipboard_rs::{copy, paste, watch};

/// The most text one clipboard verb moves, in bytes (clipboard-verb
/// spec): a write over it is refused before any socket opens, and a
/// read stops one byte past it, so a larger offer never waits for the
/// rest. At exactly the cap both pass.
pub const CLIPBOARD_CAP: usize = 1024 * 1024;

/// Which clipboard a verb addresses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ClipboardOptions {
    /// Address the primary selection, not the regular clipboard.
    pub primary: bool,
}

/// Why a clipboard call answered nil or false (clipboard-verb spec).
/// The port prints `clipboard <verb> ` and then this; it matches
/// nothing per verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ClipboardRefusal {
    /// The text a `write` carried more bytes than the cap: its size.
    TextOverCap(usize),
    /// A read's offer ran past the cap; its true size is unknown,
    /// since the read stops one byte past it.
    OfferOverCap,
    /// The compositor could not serve the call: the transport's words.
    Unavailable(String),
    /// The offer's bytes are not UTF-8 text.
    NotUtf8,
}

impl fmt::Display for ClipboardRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TextOverCap(size) => write!(
                f,
                "refused: {size} bytes is over the {CLIPBOARD_CAP}-byte clipboard cap"
            ),
            Self::OfferOverCap => write!(
                f,
                "refused: the offer is over the {CLIPBOARD_CAP}-byte clipboard cap"
            ),
            Self::Unavailable(words) => write!(f, "failed: {words}"),
            Self::NotUtf8 => f.write_str("failed: the offer is not UTF-8 text"),
        }
    }
}

/// The one road the verbs' bytes take. A pin stands a recorder in
/// front of the compositor here: the suite can run inside the owner's
/// own session, and a test call over the live pair would replace or
/// read the clipboard.
pub(crate) trait ClipboardTransport {
    /// Put `text` on the regular clipboard, or on the primary
    /// selection when `primary` is set.
    ///
    /// # Errors
    ///
    /// The compositor refused the clipboard or could not serve the
    /// call.
    fn write(&self, text: &str, primary: bool) -> Result<(), ClipboardRefusal>;

    /// The text the clipboard holds, or `None` when it holds no text.
    ///
    /// # Errors
    ///
    /// The offer ran past the cap, its bytes are not UTF-8 text, or
    /// the compositor refused or could not serve the call.
    fn read(&self, primary: bool) -> Result<Option<String>, ClipboardRefusal>;
}

/// The live transport: the data-control protocol, called on the
/// calling thread. A write returns once the selection is set, and
/// that wait is what makes its answer honest; the crate's own serving
/// thread keeps the offer alive until something replaces it. A read
/// waits on the offering process, and nothing cuts that wait short: a
/// source that never writes parks the caller, with every other plugin
/// behind it.
pub(crate) struct DataControl;

#[cfg(target_os = "linux")]
impl ClipboardTransport for DataControl {
    fn write(&self, text: &str, primary: bool) -> Result<(), ClipboardRefusal> {
        // The pane's seam makes this same call: text verbatim, so a
        // copied shell line keeps its trailing newline.
        let mut options = copy::Options::new();
        options.trim_newline(false).clipboard(if primary {
            copy::ClipboardType::Primary
        } else {
            copy::ClipboardType::Regular
        });
        copy::copy(
            options,
            copy::Source::Bytes(text.as_bytes().into()),
            copy::MimeType::Text,
        )
        .map_err(|err| ClipboardRefusal::Unavailable(err.to_string()))
    }

    fn read(&self, primary: bool) -> Result<Option<String>, ClipboardRefusal> {
        let (pipe, _mime) = match paste::get_contents(
            if primary {
                paste::ClipboardType::Primary
            } else {
                paste::ClipboardType::Regular
            },
            paste::Seat::Unspecified,
            paste::MimeType::Text,
        ) {
            Ok(offered) => offered,
            Err(err) => return classify_paste_error(err),
        };
        drain_offer(pipe).map(Some)
    }
}

// The one line every off-Linux arm of this file answers (windows-build;
// the owner's ruling at Task 2's stop, B): the commands and the watch
// exist on every system, and say here that no road stands.
#[cfg(not(target_os = "linux"))]
const NO_DATA_CONTROL: &str = "no Wayland data-control protocol on this system";

// No data-control protocol exists off Wayland: the commands answer
// `Unavailable`, the refusal a compositor without the protocol already
// gets. `windows-desktop` fills the road or leaves the gap.
#[cfg(not(target_os = "linux"))]
impl ClipboardTransport for DataControl {
    fn write(&self, _text: &str, _primary: bool) -> Result<(), ClipboardRefusal> {
        Err(ClipboardRefusal::Unavailable(NO_DATA_CONTROL.to_owned()))
    }

    fn read(&self, _primary: bool) -> Result<Option<String>, ClipboardRefusal> {
        Err(ClipboardRefusal::Unavailable(NO_DATA_CONTROL.to_owned()))
    }
}

/// Sort one `paste::get_contents` failure into the verb's answer: the
/// crate's three "nothing to read" errors are the quiet `None`, with
/// no line, and every other error is the transport's words. Its own
/// function so a pin can hand it the crate's values. Linux's alone:
/// its parameter is the crate's own error type.
#[cfg(target_os = "linux")]
pub(crate) fn classify_paste_error(err: paste::Error) -> Result<Option<String>, ClipboardRefusal> {
    match err {
        paste::Error::ClipboardEmpty | paste::Error::NoMimeType | paste::Error::NoSeats => Ok(None),
        other => Err(ClipboardRefusal::Unavailable(other.to_string())),
    }
}

/// Take one clipboard offer off `pipe`, under the cap: the text when
/// the offer ends at or before it, and a refusal otherwise. The read
/// stops one byte past the cap, so a larger offer moves no more than
/// that and never waits for the rest.
///
/// # Errors
///
/// The offer ran one byte past the cap, its bytes are not UTF-8 text,
/// or the pipe failed before the offer ended.
pub(crate) fn drain_offer(pipe: impl Read) -> Result<String, ClipboardRefusal> {
    let limit = u64::try_from(CLIPBOARD_CAP + 1).expect("the cap is a constant far below u64::MAX");
    let mut capped = pipe.take(limit);
    let mut bytes = Vec::new();
    capped
        .read_to_end(&mut bytes)
        .map_err(|err| ClipboardRefusal::Unavailable(err.to_string()))?;
    if bytes.len() > CLIPBOARD_CAP {
        return Err(ClipboardRefusal::OfferOverCap);
    }
    String::from_utf8(bytes).map_err(|_| ClipboardRefusal::NotUtf8)
}

// --- the clipboard watch (clipboard-signal spec) ---

/// One watch over the regular clipboard (clipboard-signal spec): made
/// by the owner at each start and driven by the watcher thread alone,
/// except `stop`, which any thread may call. The crate's watcher is a
/// blocking call with no timed form, so it sits on a thread of its own.
pub trait WatchSession: Send + Sync {
    /// Open the watch; `Err` carries the transport's words.
    fn open(&self) -> Result<(), String>;
    /// Block until the next text offer, a change with no text, a
    /// failure, or the stop.
    fn next(&self) -> WatchStep;
    /// Return at once; the next `next` answers [`WatchStep::Stopped`].
    fn stop(&self);
}

/// What one [`WatchSession::next`] found.
pub enum WatchStep {
    /// A text offer's pipe, not yet read: the bytes cross
    /// [`drain_offer`] under [`CLIPBOARD_CAP`] on the watcher thread.
    Text(Box<dyn Read + Send>),
    /// A change carrying no text (an image, a cleared clipboard): an
    /// event for nobody.
    Untexted,
    /// The transport failed, in its own words. The watch ends.
    Failed(String),
    /// The stop landed. The watch ends.
    Stopped,
}

/// Makes one session per start, so a stopped thread and a new one
/// never share a session.
pub type SessionFactory = Box<dyn Fn() -> Box<dyn WatchSession> + Send + Sync>;

/// What the watcher thread hands its owner: a line for the log, or a
/// change to deliver.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WatchOut {
    Line(String),
    Change(String),
}

/// The real session: the crate's `Watcher` over the regular clipboard,
/// connected inside [`WatchSession::open`] on the watcher thread. The
/// primary selection is never watched, and wlr-data-control v1 serves.
#[cfg(target_os = "linux")]
struct DataControlWatch {
    /// The watcher, from a successful open until the watch ends: a
    /// dead watch holds no connection.
    watcher: Mutex<Option<watch::Watcher>>,
    /// The stop's reach into a blocked `next`. It is kept outside the
    /// lock `next` holds, so a stop never waits on that lock.
    cancel: Mutex<Option<watch::CancelHandle>>,
    /// Set by `stop`; `next` reads it on both sides of the crate's
    /// blocking call.
    stopped: AtomicBool,
}

#[cfg(target_os = "linux")]
impl DataControlWatch {
    fn new() -> Self {
        Self {
            watcher: Mutex::new(None),
            cancel: Mutex::new(None),
            stopped: AtomicBool::new(false),
        }
    }
}

#[cfg(target_os = "linux")]
impl WatchSession for DataControlWatch {
    fn open(&self) -> Result<(), String> {
        let mut watcher =
            watch::Watcher::new(watch::ClipboardType::Regular, paste::Seat::Unspecified)
                .map_err(|err| err.to_string())?;
        // The crate's first call reports the selection that stood when
        // the watcher was made, not a change: the text before the watch
        // began is none. A plugin that wants it calls `clipboard.read()`.
        watcher.next_event().map_err(|err| err.to_string())?;
        *self.cancel.lock().expect("held briefly") = Some(watcher.cancel_handle());
        *self
            .watcher
            .lock()
            .expect("the watcher thread alone locks it") = Some(watcher);
        Ok(())
    }

    fn next(&self) -> WatchStep {
        let mut slot = self
            .watcher
            .lock()
            .expect("the watcher thread alone locks it");
        let Some(watcher) = slot.as_mut() else {
            return WatchStep::Stopped;
        };
        let step = read_step(watcher, &self.stopped);
        if matches!(step, WatchStep::Failed(_) | WatchStep::Stopped) {
            *slot = None;
        }
        step
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(cancel) = self.cancel.lock().expect("held briefly").as_ref() {
            cancel.cancel();
        }
    }
}

/// The crate's next event as the step it means. The event's offer
/// borrows the watcher, so the borrow ends with this call and `next`
/// can drop the watcher after a step that ends the watch.
#[cfg(target_os = "linux")]
fn read_step(watcher: &mut watch::Watcher, stopped: &AtomicBool) -> WatchStep {
    if stopped.load(Ordering::SeqCst) {
        return WatchStep::Stopped;
    }
    let event = match watcher.next_event() {
        Err(err) => return WatchStep::Failed(err.to_string()),
        // The crate answers `None` only when cancelled.
        Ok(None) => return WatchStep::Stopped,
        Ok(Some(event)) => event,
    };
    // A stop that landed while the call was blocked: the event it
    // raced home is dropped, so only a text already read can trail a
    // stop.
    if stopped.load(Ordering::SeqCst) {
        return WatchStep::Stopped;
    }
    match event {
        watch::ClipboardEvent::Cleared { .. } => WatchStep::Untexted,
        watch::ClipboardEvent::Changed {
            mime_types,
            mut offer,
            ..
        } => match paste::select_mime_type(mime_types, paste::MimeType::Text) {
            // The crate's own text choice: an offer carrying none of
            // the text types is not a text copy.
            None => WatchStep::Untexted,
            Some(mime) => match offer.receive(&mime) {
                Ok(pipe) => WatchStep::Text(Box::new(pipe)),
                Err(err) => WatchStep::Failed(err.to_string()),
            },
        },
    }
}

/// The factory `run` arms the host with (clipboard-signal spec): the
/// crate's watcher over the live compositor, connected on the watcher
/// thread at each start. The one constructor that reaches the live
/// session, which is why every pin passes a fake instead.
#[cfg(target_os = "linux")]
pub fn data_control_sessions() -> SessionFactory {
    Box::new(|| Box::new(DataControlWatch::new()))
}

// The session off Linux (windows-build; the owner's ruling at Task 2's
// stop, B): no data-control protocol exists there, so the watch says so
// once at its open and ends, on the line the loop already prints.
#[cfg(not(target_os = "linux"))]
struct NoDataControl;

#[cfg(not(target_os = "linux"))]
impl WatchSession for NoDataControl {
    fn open(&self) -> Result<(), String> {
        Err(NO_DATA_CONTROL.to_owned())
    }

    fn next(&self) -> WatchStep {
        WatchStep::Stopped
    }

    fn stop(&self) {}
}

#[cfg(not(target_os = "linux"))]
pub fn data_control_sessions() -> SessionFactory {
    Box::new(|| Box::new(NoDataControl))
}

/// The watch's owner (clipboard-signal spec): one watcher thread while
/// the permitted set is non-empty, none while it is empty. Its door
/// never blocks its caller, since the connect is the watcher thread's
/// own work; its `Drop` stops whatever stands. The thread is detached
/// and never joined: one parked in a silent source's read cannot be
/// woken, so at most one such thread stands per start.
pub(crate) struct ClipboardWatcher {
    sessions: SessionFactory,
    out: Arc<dyn Fn(WatchOut) + Send + Sync>,
    /// The session of the thread that stands, dead or alive. A failed
    /// start or a dead watch keeps its session here until the set
    /// empties, and that is the rule: nothing restarts the watch.
    standing: Mutex<Option<Arc<dyn WatchSession>>>,
}

impl ClipboardWatcher {
    pub(crate) fn new(sessions: SessionFactory, out: Arc<dyn Fn(WatchOut) + Send + Sync>) -> Self {
        Self {
            sessions,
            out,
            standing: Mutex::new(None),
        }
    }

    /// The only door. An empty set stops what stands; a non-empty set
    /// with nothing standing starts one; anything else does nothing.
    pub(crate) fn reconcile(&self, permitted: &BTreeSet<String>) {
        let mut standing = self.lock_standing();
        if permitted.is_empty() {
            if let Some(session) = standing.take() {
                session.stop();
            }
            return;
        }
        if standing.is_some() {
            return;
        }
        let session: Arc<dyn WatchSession> = Arc::from((self.sessions)());
        *standing = Some(Arc::clone(&session));
        let out = Arc::clone(&self.out);
        let spawned = thread::Builder::new()
            .name("dropterm-clipboard-watch".to_owned())
            .spawn(move || watch_loop(&session, out.as_ref()));
        if let Err(err) = spawned {
            // The session stays standing, dead: the set must empty and
            // refill before another start is attempted.
            (self.out)(WatchOut::Line(format!(
                "clipboard watch failed: its thread could not start: {err}"
            )));
        }
    }

    /// Plain data behind the lock: a poisoned lock is recovered, never
    /// carried into the caller (a `Drop` must not panic over it).
    fn lock_standing(&self) -> MutexGuard<'_, Option<Arc<dyn WatchSession>>> {
        self.standing.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for ClipboardWatcher {
    fn drop(&mut self) {
        if let Some(session) = self.lock_standing().take() {
            session.stop();
        }
    }
}

/// The watcher thread's whole life: open, say so, then step until the
/// session ends the watch. A panic in the session ends the thread
/// alone, at one line.
fn watch_loop(session: &Arc<dyn WatchSession>, out: &dyn Fn(WatchOut)) {
    // The session and the sink are not `UnwindSafe` by construction,
    // and nothing reads them after a panic: the thread is the boundary.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Err(words) = session.open() {
            out(WatchOut::Line(format!(
                "clipboard watch unavailable: {words}"
            )));
            return;
        }
        out(WatchOut::Line("clipboard watch armed".to_owned()));
        loop {
            match session.next() {
                WatchStep::Text(pipe) => match drain_offer(pipe) {
                    // An empty text is also what an offer superseded in
                    // a burst reads back as, so it fires nothing.
                    Ok(text) if text.is_empty() => {}
                    Ok(text) => out(WatchOut::Change(text)),
                    Err(refusal) => out(WatchOut::Line(format!("clipboard change {refusal}"))),
                },
                WatchStep::Untexted => {}
                WatchStep::Failed(words) => {
                    out(WatchOut::Line(format!("clipboard watch failed: {words}")));
                    return;
                }
                WatchStep::Stopped => {
                    out(WatchOut::Line("clipboard watch stopped".to_owned()));
                    return;
                }
            }
        }
    }));
    if result.is_err() {
        out(WatchOut::Line(
            "clipboard watch failed: its thread panicked".to_owned(),
        ));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;
    use std::io::{self, Read};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;

    /// The pipe a test read drains: `rest` handed out in order, each
    /// byte counted into `pulled`, and at the end either a clean EOF
    /// or, when `dies` is set, the failure of a source that went away
    /// mid-offer.
    struct Offer<'a> {
        rest: &'a [u8],
        pulled: &'a Cell<usize>,
        dies: bool,
    }

    impl Read for Offer<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.rest.is_empty() {
                return if self.dies {
                    Err(io::Error::other("the source closed the pipe"))
                } else {
                    Ok(0)
                };
            }
            let taken = self.rest.len().min(buf.len());
            let (head, tail) = self.rest.split_at(taken);
            buf[..taken].copy_from_slice(head);
            self.rest = tail;
            self.pulled.set(self.pulled.get() + taken);
            Ok(taken)
        }
    }

    #[test]
    fn the_clipboard_cap_is_one_mebibyte() {
        assert_eq!(CLIPBOARD_CAP, 1_048_576);
    }

    #[test]
    fn a_clipboard_text_over_the_cap_renders_its_size_and_the_cap() {
        assert_eq!(
            ClipboardRefusal::TextOverCap(1_048_577).to_string(),
            "refused: 1048577 bytes is over the 1048576-byte clipboard cap"
        );
    }

    #[test]
    fn an_unavailable_clipboard_transport_renders_after_failed() {
        assert_eq!(
            ClipboardRefusal::Unavailable("no seat".to_owned()).to_string(),
            "failed: no seat"
        );
    }

    #[test]
    fn a_clipboard_drain_of_an_empty_offer_answers_the_empty_text() {
        assert_eq!(drain_offer(io::Cursor::new(Vec::new())), Ok(String::new()));
    }

    #[test]
    fn a_clipboard_drain_takes_text_at_the_cap_whole() {
        let text = drain_offer(io::Cursor::new(vec![b'a'; CLIPBOARD_CAP]))
            .expect("text at the cap passes");
        assert_eq!(text.len(), CLIPBOARD_CAP);
    }

    #[test]
    fn a_clipboard_drain_stops_one_byte_past_the_cap() {
        let pulled = Cell::new(0);
        let bytes = vec![b'a'; CLIPBOARD_CAP + 5];
        let offer = Offer {
            rest: &bytes,
            pulled: &pulled,
            dies: false,
        };
        assert_eq!(drain_offer(offer), Err(ClipboardRefusal::OfferOverCap));
        assert_eq!(
            pulled.get(),
            CLIPBOARD_CAP + 1,
            "a larger offer moves one byte past the cap and no more"
        );
    }

    #[test]
    fn a_clipboard_drain_of_bytes_that_are_not_utf8_answers_not_utf8() {
        assert_eq!(
            drain_offer(io::Cursor::new(vec![0xff, 0xfe])),
            Err(ClipboardRefusal::NotUtf8)
        );
    }

    #[test]
    fn a_clipboard_drain_of_a_source_that_dies_answers_its_words() {
        let pulled = Cell::new(0);
        let bytes = b"half an off".to_vec();
        let offer = Offer {
            rest: bytes.as_slice(),
            pulled: &pulled,
            dies: true,
        };
        assert_eq!(
            drain_offer(offer),
            Err(ClipboardRefusal::Unavailable(
                "the source closed the pipe".to_owned()
            ))
        );
    }

    // The crate's own error values: Linux's with `classify_paste_error`.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_clipboard_read_maps_the_crate_s_three_empty_answers_to_the_quiet_nil() {
        for empty in [
            paste::Error::ClipboardEmpty,
            paste::Error::NoMimeType,
            paste::Error::NoSeats,
        ] {
            let name = format!("{empty:?}");
            assert_eq!(classify_paste_error(empty), Ok(None), "{name}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_clipboard_read_maps_every_other_crate_error_to_the_transport_s_words() {
        assert_eq!(
            classify_paste_error(paste::Error::SeatNotFound),
            Err(ClipboardRefusal::Unavailable(
                "The requested seat was not found".to_owned()
            ))
        );
        assert_eq!(
            classify_paste_error(paste::Error::MissingProtocol {
                name: "ext-data-control, or wlr-data-control",
                version: 1,
            }),
            Err(ClipboardRefusal::Unavailable(
                "A required Wayland protocol (ext-data-control, or wlr-data-control version 1) \
                 is not supported by the compositor"
                    .to_owned()
            ))
        );
    }

    #[test]
    fn the_two_clipboard_read_refusals_render_their_lines() {
        assert_eq!(
            ClipboardRefusal::OfferOverCap.to_string(),
            "refused: the offer is over the 1048576-byte clipboard cap"
        );
        assert_eq!(
            ClipboardRefusal::NotUtf8.to_string(),
            "failed: the offer is not UTF-8 text"
        );
    }

    // --- the clipboard watch's fake (the host's pins reach it too) ---

    /// The ceiling for a wait that ends on a specific line.
    const LONG_WAIT: Duration = Duration::from_secs(5);

    /// One step a fake session is fed through its watch.
    pub(crate) enum FakeStep {
        /// The next change is a text offer holding these bytes.
        Text(Vec<u8>),
        /// The next change carries no text.
        Untexted,
        /// The transport fails, in these words.
        Fail(&'static str),
        /// The session's `next` panics.
        Panic,
    }

    /// What every session of one [`FakeWatch`] shares.
    struct FakeShared {
        /// The step inlets, one per session made, in make order.
        inlets: Mutex<Vec<mpsc::Sender<FakeStep>>>,
        /// What each coming `open` answers, in make order; no entry
        /// is `Ok`.
        openings: Mutex<std::collections::VecDeque<Result<(), &'static str>>>,
        /// A gate a coming `open` waits at until the pin releases it.
        gate: Mutex<Option<mpsc::Receiver<()>>>,
        /// Every session's `open` and `stop` calls, in call order.
        calls: Mutex<Vec<&'static str>>,
        /// The same calls, as a channel a pin waits on.
        call_tx: mpsc::Sender<&'static str>,
        call_rx: Mutex<mpsc::Receiver<&'static str>>,
    }

    /// A factory of fake sessions, with the handles a pin reads.
    pub(crate) struct FakeWatch(Arc<FakeShared>);

    impl FakeWatch {
        pub(crate) fn new() -> Self {
            let (call_tx, call_rx) = mpsc::channel();
            Self(Arc::new(FakeShared {
                inlets: Mutex::new(Vec::new()),
                openings: Mutex::new(std::collections::VecDeque::new()),
                gate: Mutex::new(None),
                calls: Mutex::new(Vec::new()),
                call_tx,
                call_rx: Mutex::new(call_rx),
            }))
        }

        /// The factory an owner is built over.
        pub(crate) fn sessions(&self) -> SessionFactory {
            let shared = Arc::clone(&self.0);
            Box::new(move || {
                let (inlet, steps) = mpsc::channel();
                let opening = shared
                    .openings
                    .lock()
                    .expect("test state")
                    .pop_front()
                    .unwrap_or(Ok(()));
                shared
                    .inlets
                    .lock()
                    .expect("test state")
                    .push(inlet.clone());
                Box::new(FakeSession {
                    shared: Arc::clone(&shared),
                    steps: Mutex::new(steps),
                    wake: inlet,
                    opening,
                    stopped: AtomicBool::new(false),
                })
            })
        }

        /// Feed the newest session one step.
        pub(crate) fn feed(&self, step: FakeStep) {
            self.0
                .inlets
                .lock()
                .expect("test state")
                .last()
                .expect("a session was made")
                .send(step)
                .expect("the session stands");
        }

        /// The next session's `open` fails with `words`.
        pub(crate) fn fail_open(&self, words: &'static str) {
            self.0
                .openings
                .lock()
                .expect("test state")
                .push_back(Err(words));
        }

        /// Hold the next session's `open` until the returned sender is
        /// used once.
        pub(crate) fn hold_open(&self) -> mpsc::Sender<()> {
            let (release, gate) = mpsc::channel();
            *self.0.gate.lock().expect("test state") = Some(gate);
            release
        }

        /// How many sessions the factory made.
        pub(crate) fn opens(&self) -> usize {
            self.0.inlets.lock().expect("test state").len()
        }

        /// How many times a session was told to stop.
        pub(crate) fn stops(&self) -> usize {
            self.0
                .calls
                .lock()
                .expect("test state")
                .iter()
                .filter(|call| **call == "stop")
                .count()
        }

        /// The next call a session makes, or `None` when none comes in
        /// `within`.
        pub(crate) fn call_within(&self, within: Duration) -> Option<&'static str> {
            self.0
                .call_rx
                .lock()
                .expect("test state")
                .recv_timeout(within)
                .ok()
        }
    }

    /// One fake session: fed its steps over a channel, woken by its
    /// stop as the cancel handle wakes the crate's blocked call.
    struct FakeSession {
        shared: Arc<FakeShared>,
        steps: Mutex<mpsc::Receiver<FakeStep>>,
        /// The inlet's own sender, so `stop` can wake a blocked `next`.
        wake: mpsc::Sender<FakeStep>,
        opening: Result<(), &'static str>,
        stopped: AtomicBool,
    }

    impl WatchSession for FakeSession {
        fn open(&self) -> Result<(), String> {
            self.note("open");
            if let Some(gate) = self.shared.gate.lock().expect("test state").take() {
                let _ = gate.recv();
            }
            self.opening.map_err(str::to_owned)
        }

        fn next(&self) -> WatchStep {
            if self.stopped.load(Ordering::SeqCst) {
                return WatchStep::Stopped;
            }
            let Ok(step) = self.steps.lock().expect("test state").recv() else {
                return WatchStep::Stopped;
            };
            if self.stopped.load(Ordering::SeqCst) {
                return WatchStep::Stopped;
            }
            match step {
                FakeStep::Text(bytes) => WatchStep::Text(Box::new(io::Cursor::new(bytes))),
                FakeStep::Untexted => WatchStep::Untexted,
                FakeStep::Fail(words) => WatchStep::Failed(words.to_owned()),
                FakeStep::Panic => panic!("the fake session's next panics"),
            }
        }

        fn stop(&self) {
            self.note("stop");
            self.stopped.store(true, Ordering::SeqCst);
            let _ = self.wake.send(FakeStep::Untexted);
        }
    }

    impl FakeSession {
        /// Record one call in the log and on the channel.
        fn note(&self, call: &'static str) {
            self.shared.calls.lock().expect("test state").push(call);
            let _ = self.shared.call_tx.send(call);
        }
    }

    /// A sink over a channel: what the watcher thread hands its owner.
    fn sink() -> (
        Arc<dyn Fn(WatchOut) + Send + Sync>,
        mpsc::Receiver<WatchOut>,
    ) {
        let (tx, rx) = mpsc::channel();
        let out = move |event: WatchOut| {
            let _ = tx.send(event);
        };
        (Arc::new(out), rx)
    }

    /// The permitted set of these plugin ids.
    fn permitted(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// The lines the sink carries until `wanted` lands (it included),
    /// or the wait runs out. A change met on the way is written down
    /// as itself, so a pin that expected only lines sees it.
    fn lines_until(rx: &mpsc::Receiver<WatchOut>, wanted: &str) -> Vec<String> {
        let mut lines = Vec::new();
        let deadline = Instant::now() + LONG_WAIT;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(remaining) {
                Ok(WatchOut::Line(line)) => {
                    let hit = line == wanted;
                    lines.push(line);
                    if hit {
                        return lines;
                    }
                }
                Ok(WatchOut::Change(text)) => lines.push(format!("<a change: {text}>")),
                Err(_) => return lines,
            }
        }
        lines
    }

    /// The lines the sink carries until it goes quiet (200 ms with
    /// nothing).
    fn lines_until_quiet(rx: &mpsc::Receiver<WatchOut>) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(WatchOut::Line(line)) => lines.push(line),
                Ok(WatchOut::Change(text)) => lines.push(format!("<a change: {text}>")),
                Err(_) => return lines,
            }
        }
    }

    // It pins the crate, which is Linux's.
    #[cfg(target_os = "linux")]
    #[test]
    fn only_text_types_count_as_clipboard_text() {
        // The crate's text choice with no compositor: the claim the
        // watch rests on. It pins the crate, so it is green from its
        // first run.
        let types =
            |list: &[&str]| -> Vec<String> { list.iter().map(|mime| (*mime).to_owned()).collect() };
        assert_eq!(
            paste::select_mime_type(types(&["image/png"]), paste::MimeType::Text),
            None,
            "an image-only offer is not a text copy"
        );
        assert_eq!(
            paste::select_mime_type(
                types(&["image/png", "text/html", "text/plain;charset=utf-8"]),
                paste::MimeType::Text
            ),
            Some("text/plain;charset=utf-8".to_owned())
        );
        assert_eq!(
            paste::select_mime_type(types(&["UTF8_STRING"]), paste::MimeType::Text),
            Some("UTF8_STRING".to_owned())
        );
    }

    #[test]
    fn an_empty_permitted_set_starts_no_clipboard_watch() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        watcher.reconcile(&permitted(&[]));
        watcher.reconcile(&BTreeSet::new());
        assert_eq!(fake.opens(), 0, "nothing stands, so nothing starts");
        assert!(
            rx.recv_timeout(Duration::from_millis(50)).is_err(),
            "and no line is paid"
        );
    }

    #[test]
    fn one_clipboard_watch_stands_while_the_set_stays_non_empty() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        watcher.reconcile(&permitted(&["clip"]));
        assert_eq!(
            lines_until(&rx, "clipboard watch armed"),
            ["clipboard watch armed".to_owned()],
            "a non-empty set opens one session"
        );
        assert_eq!(fake.opens(), 1);
        // The same set again, a set that grows, and a set that shrinks
        // to another plugin: the one watch stands.
        watcher.reconcile(&permitted(&["clip"]));
        watcher.reconcile(&permitted(&["clip", "other"]));
        watcher.reconcile(&permitted(&["other"]));
        assert_eq!(fake.opens(), 1, "no second session");
        watcher.reconcile(&permitted(&[]));
        lines_until(&rx, "clipboard watch stopped");
    }

    #[test]
    fn the_last_permitted_plugin_leaving_stops_the_clipboard_watch() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        watcher.reconcile(&permitted(&["clip", "other"]));
        lines_until(&rx, "clipboard watch armed");
        watcher.reconcile(&permitted(&["clip"]));
        assert_eq!(fake.stops(), 0, "one permitted plugin still stands");
        watcher.reconcile(&permitted(&[]));
        assert_eq!(
            lines_until(&rx, "clipboard watch stopped"),
            ["clipboard watch stopped".to_owned()],
            "the set emptying stops it"
        );
        assert_eq!(fake.stops(), 1, "the session's stop, once");
        assert!(lines_until_quiet(&rx).is_empty(), "and nothing follows");
    }

    #[test]
    fn a_clipboard_text_step_reaches_the_sink_once() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        watcher.reconcile(&permitted(&["clip"]));
        lines_until(&rx, "clipboard watch armed");
        fake.feed(FakeStep::Text(b"hello".to_vec()));
        assert_eq!(
            rx.recv_timeout(LONG_WAIT),
            Ok(WatchOut::Change("hello".to_owned())),
            "a text step reaches the sink as the change"
        );
        assert!(
            rx.recv_timeout(Duration::from_millis(50)).is_err(),
            "once, and nothing else for it"
        );
        watcher.reconcile(&permitted(&[]));
        lines_until(&rx, "clipboard watch stopped");
    }

    #[test]
    fn an_empty_clipboard_text_and_a_textless_change_reach_nobody() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        watcher.reconcile(&permitted(&["clip"]));
        lines_until(&rx, "clipboard watch armed");
        fake.feed(FakeStep::Untexted);
        fake.feed(FakeStep::Text(Vec::new()));
        fake.feed(FakeStep::Text(b"next".to_vec()));
        assert_eq!(
            rx.recv_timeout(LONG_WAIT),
            Ok(WatchOut::Change("next".to_owned())),
            "the first thing the sink hears is the third step's text: a textless change and an empty text reach nobody"
        );
        watcher.reconcile(&permitted(&[]));
        lines_until(&rx, "clipboard watch stopped");
    }

    #[test]
    fn the_clipboard_cap_binds_the_change() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        watcher.reconcile(&permitted(&["clip"]));
        lines_until(&rx, "clipboard watch armed");
        fake.feed(FakeStep::Text(vec![b'a'; CLIPBOARD_CAP]));
        match rx.recv_timeout(LONG_WAIT) {
            Ok(WatchOut::Change(text)) => assert_eq!(text.len(), CLIPBOARD_CAP),
            other => panic!("text at the cap passes whole: {other:?}"),
        }
        fake.feed(FakeStep::Text(vec![b'a'; CLIPBOARD_CAP + 1]));
        assert_eq!(
            rx.recv_timeout(LONG_WAIT),
            Ok(WatchOut::Line(
                "clipboard change refused: the offer is over the 1048576-byte clipboard cap"
                    .to_owned()
            )),
            "one byte more is exactly the refused line"
        );
        fake.feed(FakeStep::Text(vec![0xff, 0xfe]));
        assert_eq!(
            rx.recv_timeout(LONG_WAIT),
            Ok(WatchOut::Line(
                "clipboard change failed: the offer is not UTF-8 text".to_owned()
            )),
            "bytes that are not UTF-8 are exactly the failed line"
        );
        // The watch goes on after each.
        fake.feed(FakeStep::Text(b"after".to_vec()));
        assert_eq!(
            rx.recv_timeout(LONG_WAIT),
            Ok(WatchOut::Change("after".to_owned())),
            "the watch goes on after each"
        );
        watcher.reconcile(&permitted(&[]));
        lines_until(&rx, "clipboard watch stopped");
    }

    #[test]
    fn a_failed_clipboard_watch_open_costs_one_line_and_no_retry() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        fake.fail_open("no seat here");
        watcher.reconcile(&permitted(&["clip"]));
        assert_eq!(
            lines_until_quiet(&rx),
            ["clipboard watch unavailable: no seat here".to_owned()],
            "a failed open is one line, with the transport's words"
        );
        // A reconcile while the set stays non-empty opens nothing.
        watcher.reconcile(&permitted(&["clip"]));
        watcher.reconcile(&permitted(&["clip", "late"]));
        assert_eq!(fake.opens(), 1, "no second session");
        assert!(lines_until_quiet(&rx).is_empty(), "and no further line");
    }

    #[test]
    fn a_clipboard_watch_that_fails_does_not_restart_until_the_set_refills() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        watcher.reconcile(&permitted(&["clip"]));
        lines_until(&rx, "clipboard watch armed");
        fake.feed(FakeStep::Fail("the compositor went away"));
        assert_eq!(
            rx.recv_timeout(LONG_WAIT),
            Ok(WatchOut::Line(
                "clipboard watch failed: the compositor went away".to_owned()
            )),
            "a failing step is one line"
        );
        watcher.reconcile(&permitted(&["clip"]));
        watcher.reconcile(&permitted(&["other"]));
        assert_eq!(fake.opens(), 1, "a reconcile opens nothing");
        assert!(lines_until_quiet(&rx).is_empty(), "and nothing follows");
        // The set empties: the dead session is let go, and no thread
        // stands to say stopped.
        watcher.reconcile(&permitted(&[]));
        assert_eq!(fake.stops(), 1, "the dead session is stopped all the same");
        assert!(lines_until_quiet(&rx).is_empty());
        // And refills: a fresh session.
        watcher.reconcile(&permitted(&["clip"]));
        assert_eq!(fake.opens(), 2, "a fresh session");
        assert_eq!(
            lines_until(&rx, "clipboard watch armed"),
            ["clipboard watch armed".to_owned()]
        );
        watcher.reconcile(&permitted(&[]));
        lines_until(&rx, "clipboard watch stopped");
    }

    #[test]
    fn dropping_the_clipboard_watch_owner_stops_it() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        watcher.reconcile(&permitted(&["clip"]));
        lines_until(&rx, "clipboard watch armed");
        drop(watcher);
        assert_eq!(fake.stops(), 1, "the owner's drop stops what stands");
        assert_eq!(
            lines_until(&rx, "clipboard watch stopped"),
            ["clipboard watch stopped".to_owned()],
            "and the thread ends at stopped"
        );
    }

    #[test]
    fn a_stop_during_the_clipboard_watch_open_is_honored() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        let release = fake.hold_open();
        watcher.reconcile(&permitted(&["clip"]));
        // The thread is inside `open`, held at the gate.
        assert_eq!(
            fake.call_within(LONG_WAIT),
            Some("open"),
            "the session's open began"
        );
        watcher.reconcile(&permitted(&[]));
        assert_eq!(fake.stops(), 1, "the stop lands while the open is held");
        release.send(()).expect("release the open");
        assert_eq!(
            lines_until_quiet(&rx),
            [
                "clipboard watch armed".to_owned(),
                "clipboard watch stopped".to_owned()
            ],
            "the thread ends at stopped"
        );
        assert_eq!(
            fake.opens(),
            1,
            "nothing is delivered, and nothing restarts"
        );
    }

    #[test]
    fn a_panicking_clipboard_watch_costs_one_line() {
        let fake = FakeWatch::new();
        let (out, rx) = sink();
        let watcher = ClipboardWatcher::new(fake.sessions(), out);
        watcher.reconcile(&permitted(&["clip"]));
        lines_until(&rx, "clipboard watch armed");
        fake.feed(FakeStep::Panic);
        assert_eq!(
            lines_until(&rx, "clipboard watch failed: its thread panicked"),
            ["clipboard watch failed: its thread panicked".to_owned()],
            "a panic is one line"
        );
        assert!(lines_until_quiet(&rx).is_empty(), "and nothing follows");
        watcher.reconcile(&permitted(&["clip"]));
        assert_eq!(fake.opens(), 1, "no restart while the set stays non-empty");
        watcher.reconcile(&permitted(&[]));
        watcher.reconcile(&permitted(&["clip"]));
        assert_eq!(
            fake.opens(),
            2,
            "a set that empties and refills starts afresh"
        );
        lines_until(&rx, "clipboard watch armed");
        watcher.reconcile(&permitted(&[]));
        lines_until(&rx, "clipboard watch stopped");
    }
}
