// SPDX-License-Identifier: GPL-3.0-only

//! The plugin clipboard verbs' transport (clipboard-verb spec):
//! `dropterm.clipboard` moves text through the data-control protocol
//! on the host thread. The pane's own seam (`terminal/clipboard.rs`)
//! belongs to the bin and speaks GPUI, which the host thread never
//! holds, so this module is its lib-side twin: the cap, the options,
//! the one refusal type, the transport seam, and the live pair. The
//! twin's cost is that where a compositor offers no data-control the
//! verbs answer empty while the pane's paste still works.

use std::fmt;
use std::io::Read;

use wl_clipboard_rs::{copy, paste};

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

/// Sort one `paste::get_contents` failure into the verb's answer: the
/// crate's three "nothing to read" errors are the quiet `None`, with
/// no line, and every other error is the transport's words. Its own
/// function so a pin can hand it the crate's values.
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::{self, Read};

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
}
