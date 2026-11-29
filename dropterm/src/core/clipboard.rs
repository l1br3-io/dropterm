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

use wl_clipboard_rs::copy::{self, ClipboardType, MimeType, Options, Source};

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
    /// The compositor could not serve the call: the transport's words.
    Unavailable(String),
}

impl fmt::Display for ClipboardRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TextOverCap(size) => write!(
                f,
                "refused: {size} bytes is over the {CLIPBOARD_CAP}-byte clipboard cap"
            ),
            Self::Unavailable(words) => write!(f, "failed: {words}"),
        }
    }
}

/// The one road the verbs' bytes take. A pin stands a recorder in
/// front of the compositor here: the suite can run inside the owner's
/// own session, and a test write over the live pair would replace the
/// clipboard.
pub(crate) trait ClipboardTransport {
    /// Put `text` on the regular clipboard, or on the primary
    /// selection when `primary` is set.
    ///
    /// # Errors
    ///
    /// The compositor refused the clipboard or could not serve the
    /// call.
    fn write(&self, text: &str, primary: bool) -> Result<(), ClipboardRefusal>;
}

/// The live transport: the data-control protocol, called on the
/// calling thread. A write returns once the selection is set, and
/// that wait is what makes its answer honest; the crate's own serving
/// thread keeps the offer alive until something replaces it.
pub(crate) struct DataControl;

impl ClipboardTransport for DataControl {
    fn write(&self, text: &str, primary: bool) -> Result<(), ClipboardRefusal> {
        // The pane's seam makes this same call: text verbatim, so a
        // copied shell line keeps its trailing newline.
        let mut options = Options::new();
        options.trim_newline(false).clipboard(if primary {
            ClipboardType::Primary
        } else {
            ClipboardType::Regular
        });
        copy::copy(
            options,
            Source::Bytes(text.as_bytes().into()),
            MimeType::Text,
        )
        .map_err(|err| ClipboardRefusal::Unavailable(err.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
