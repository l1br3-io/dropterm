// SPDX-License-Identifier: GPL-3.0-only

//! The pane's clipboard seam (gpui-terminal Task 3): one door for
//! every text copy and paste, and two backends behind it.
//!
//! On Wayland a write rides GPUI's own clipboard only while the pane
//! holds the keyboard and the target is the regular clipboard. GPUI's
//! Wayland write needs a focus and an input serial, which the focused
//! pane has by construction (check 8's ruling; the libcosmic build's
//! anchor surface does not port). Every other write, and the primary
//! read, ride the data-control protocol (`wl-clipboard-rs`), which
//! needs neither. Each data-control copy serves on its own detached
//! thread, exactly the libcosmic clipboard module's shape.
//!
//! On X11 there is no data-control protocol, and GPUI's X11 clipboard
//! gates nothing, so every text road rides GPUI there, focused or not.
//! The reads run on the UI thread: GPUI's reads take `&App`, and its
//! X11 read blocks the calling thread for the roundtrip, for up to
//! 4 s if the selection's owner never answers (gpui-pre-linux 0.3.12,
//! `x11/clipboard.rs:104`). That wait is the accepted cost of having
//! no other road.
//!
//! The backend is told once at boot, from the dispatch's verdict
//! ([`set_backend`]). Until then, and in every test that never tells
//! it, the seam answers Wayland.

#[cfg(target_os = "linux")]
use std::io::Read as _;

use gpui::{App, ClipboardItem};

use dropterm::core::transport::Verdict;

/// Which backend the session's clipboard rides, told once at boot
/// from the dispatch's verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Backend {
    /// Wayland: GPUI for the focused regular write and the regular
    /// read, the data-control protocol for every other road.
    Wayland,
    /// X11: GPUI for every text road.
    X11,
    /// Windows: GPUI for the focused regular write and every read
    /// (Windows has no primary selection, so a primary paste reads
    /// the clipboard); a primary write has no road (the no-op
    /// data-control arm answers it); pictures are
    /// `windows-desktop`'s (P15).
    Windows,
}

impl Backend {
    /// The backend a dispatch's verdict boots under. Exhaustive, so a
    /// fourth verdict has to say which clipboard it has.
    pub(crate) fn for_verdict(verdict: Verdict) -> Self {
        match verdict {
            Verdict::LayerShell | Verdict::PlainWindow => Backend::Wayland,
            Verdict::X11Window => Backend::X11,
            Verdict::Windows => Backend::Windows,
        }
    }
}

static BACKEND: std::sync::OnceLock<Backend> = std::sync::OnceLock::new();

/// Tells the seam which backend this process booted under. Called
/// once, from the dispatch's verdict, before any pane exists. The
/// first call wins.
pub(crate) fn set_backend(backend: Backend) {
    let _ = BACKEND.set(backend);
}

/// The seam's backend from what it holds: Wayland when it holds
/// nothing.
fn backend_of(held: Option<Backend>) -> Backend {
    held.unwrap_or(Backend::Wayland)
}

/// The seam's held backend, for the callers that branch on it before
/// the seam's own functions are reached.
pub(crate) fn backend() -> Backend {
    backend_of(BACKEND.get().copied())
}

/// Whether a text write rides GPUI on `backend`. On Wayland only the
/// focused regular write does, because GPUI's primary write there
/// needs a serial an unfocused copy does not have. On X11 every write
/// does.
pub(crate) fn write_rides_gpui(backend: Backend, focused: bool, primary: bool) -> bool {
    match backend {
        Backend::X11 => true,
        Backend::Wayland => focused && !primary,
        // Windows: the focused regular write rides GPUI; a primary
        // write takes the no-op data-control arm (Windows has no
        // primary selection, windows-boot P78).
        Backend::Windows => !primary,
    }
}

/// Whether the images panel's Copy image has a road on `backend`: the
/// data-control write on Wayland, and none on X11. GPUI's X11
/// clipboard writes text only at the pin (gpui-pre-linux 0.3.12,
/// `x11/client.rs:1828-1853`: both writes hand `item.text()` to
/// `set_text`), so the verb says so in one line there instead of
/// dropping the copy silently.
fn image_copy_rides_data_control(backend: Backend) -> bool {
    match backend {
        Backend::Wayland => true,
        // Windows as X11: GPUI's Windows clipboard writes text only at
        // this pin, so pictures wait for `windows-desktop` (P15).
        Backend::Windows | Backend::X11 => false,
    }
}

/// Whether the images panel's Copy image rides GPUI on `backend`
/// (windows-desktop, P15): GPUI's Windows clipboard carries images,
/// so the verb writes through it there — and nowhere else.
#[cfg(any(target_os = "windows", test))]
fn image_copy_rides_gpui(backend: Backend) -> bool {
    matches!(backend, Backend::Windows)
}

/// The clipboard item for an image's bytes, in their own sniffed
/// format (windows-desktop, P15): the paste cache's sniff into a
/// `gpui::Image`. `None` when the sniff answers nothing — the copy
/// has no format to offer.
#[cfg(any(target_os = "windows", test))]
fn image_clipboard_item(bytes: Vec<u8>) -> Option<ClipboardItem> {
    let format = match dropterm::core::paste_cache::sniff_image_format(&bytes)? {
        dropterm::core::paste_cache::SniffedFormat::Png => gpui::ImageFormat::Png,
        dropterm::core::paste_cache::SniffedFormat::Jpeg => gpui::ImageFormat::Jpeg,
        dropterm::core::paste_cache::SniffedFormat::Gif => gpui::ImageFormat::Gif,
        dropterm::core::paste_cache::SniffedFormat::Webp => gpui::ImageFormat::Webp,
        dropterm::core::paste_cache::SniffedFormat::Bmp => gpui::ImageFormat::Bmp,
    };
    Some(ClipboardItem::new_image(&gpui::Image::from_bytes(
        format, bytes,
    )))
}

/// The images panel's Copy image (py-6): the file's bytes, in their
/// sniffed format, to the clipboard, by backend. The read runs on its
/// own thread, since the file can be megabytes. On Wayland the bytes
/// take the data-control write. On X11 there is no road for them
/// ([`image_copy_rides_data_control`]): one line says so, and the
/// file is not read at all.
#[cfg(target_os = "linux")]
pub(crate) fn copy_image_file(path: std::path::PathBuf) {
    if !image_copy_rides_data_control(backend()) {
        println!(
            "dropterm: panel Copy image — unavailable on X11 (GPUI's X11 clipboard writes \
             text only at this pin); nothing copied"
        );
        return;
    }
    std::thread::spawn(move || match std::fs::read(&path) {
        Ok(bytes) => {
            let mime = dropterm::core::paste_cache::sniff_image_format(&bytes)
                .map_or("application/octet-stream", |format| format.mime());
            write_image_data_control(bytes, mime);
        }
        Err(err) => {
            println!(
                "dropterm: panel image read failed for {}: {err}",
                path.display()
            );
        }
    });
}

/// The Windows twin (windows-desktop, P15): the pane's shape — the
/// file's read off the UI thread (the background executor; the file
/// can be megabytes), the write on it through GPUI, whose Windows
/// clipboard carries images. An unknown sniff has no format to
/// offer: one line, nothing copied.
#[cfg(target_os = "windows")]
pub(crate) fn copy_image_file(path: std::path::PathBuf, cx: &App) {
    use gpui::AppContext as _;
    if !image_copy_rides_gpui(backend()) {
        println!("dropterm: panel Copy image — no road on this backend; nothing copied");
        return;
    }
    let display = path.display().to_string();
    cx.spawn(async move |cx| {
        let read = cx
            .background_spawn(async move { std::fs::read(&path) })
            .await;
        match read {
            Ok(bytes) => {
                if let Some(item) = image_clipboard_item(bytes) {
                    cx.update(|cx| cx.write_to_clipboard(item));
                } else {
                    println!(
                        "dropterm: panel Copy image — the file's format is not one the \
                         clipboard offers; nothing copied"
                    );
                }
            }
            Err(err) => {
                println!("dropterm: panel image read failed for {display}: {err}");
            }
        }
    })
    .detach();
}

/// Whether a text read rides GPUI on `backend`. On Wayland only the
/// regular read does; the primary read keeps its data-control road.
/// On X11 every read does. Focus is no input here: the regular read
/// is GPUI's whether or not the pane is focused, which is why this is
/// a second predicate and not [`write_rides_gpui`] reused.
pub(crate) fn read_rides_gpui(backend: Backend, primary: bool) -> bool {
    match backend {
        // Windows and X11 read everything through GPUI: Windows has
        // no primary selection, so a primary paste reads the
        // clipboard (windows-boot P78, `Shift+Insert`).
        Backend::Windows | Backend::X11 => true,
        // On Wayland the primary read keeps its data-control road.
        Backend::Wayland => !primary,
    }
}

/// Serve one data-control copy on its own thread: the call returns
/// once the selection is set, and wl-clipboard-rs's own serving
/// thread keeps the offer alive until something replaces it. Never
/// blocks the UI thread; a failure logs once — there is no focused
/// fallback to hand the text to when the write is being made
/// precisely because the pane is unfocused.
#[cfg(target_os = "linux")]
pub(crate) fn write_data_control(text: String, primary: bool) {
    std::thread::spawn(move || {
        let mut options = wl_clipboard_rs::copy::Options::new();
        // Parity with the libcosmic module's pinned copy shape: text
        // verbatim, a copied shell line keeps its trailing newline.
        options.trim_newline(false).clipboard(if primary {
            wl_clipboard_rs::copy::ClipboardType::Primary
        } else {
            wl_clipboard_rs::copy::ClipboardType::Regular
        });
        let result = wl_clipboard_rs::copy::copy(
            options,
            wl_clipboard_rs::copy::Source::Bytes(text.into_bytes().into_boxed_slice()),
            wl_clipboard_rs::copy::MimeType::Text,
        );
        if let Err(err) = result {
            println!("dropterm: data-control write failed ({err})");
        }
    });
}

/// The non-Linux arm (macos-build mb-2): no data-control protocol
/// exists off Wayland, and no pane exists to call this before a
/// surface backend does (macos-surface's call). The payload drops —
/// the honest no-op, never a fake success.
#[cfg(not(target_os = "linux"))]
pub(crate) fn write_data_control(text: String, primary: bool) {
    let _ = (text, primary);
}

/// Serve one data-control image copy on its own thread (the images
/// panel's Copy-image verb, py-6): the row's bytes in their sniffed
/// format. The Wayland road, and the only one Copy image has: X11 has
/// no data-control protocol, and GPUI's X11 clipboard writes text
/// only, so there the verb has no road
/// ([`image_copy_rides_data_control`]).
#[cfg(target_os = "linux")]
pub(crate) fn write_image_data_control(bytes: Vec<u8>, mime: &'static str) {
    std::thread::spawn(move || {
        let options = wl_clipboard_rs::copy::Options::new();
        let result = wl_clipboard_rs::copy::copy(
            options,
            wl_clipboard_rs::copy::Source::Bytes(bytes.into_boxed_slice()),
            wl_clipboard_rs::copy::MimeType::Specific(mime.to_string()),
        );
        if let Err(err) = result {
            println!("dropterm: data-control image write failed ({err})");
        }
    });
}

/// The non-Linux arm (mb-2): the image twin of the text no-op above.
#[cfg(not(target_os = "linux"))]
pub(crate) fn write_image_data_control(bytes: Vec<u8>, mime: &'static str) {
    let _ = (bytes, mime);
}

/// One copy out of the pane. The road is the backend's
/// ([`write_rides_gpui`]): on Wayland the focused regular write rides
/// GPUI's clipboard (the `wl_data_device` set-selection, where focus
/// and serial are the pane's by construction) and every other write
/// rides data-control, which needs neither; on X11 every write rides
/// GPUI. Callers that copy while unfocused by nature, the OSC 52 store
/// among them, pass `focused = false` and let the backend decide.
pub(crate) fn write(text: String, primary: bool, focused: bool, cx: &App) {
    write_on(backend(), text, primary, focused, cx);
}

/// [`write`] under a given backend. The tests reach the X11 roads
/// through here without touching the process-wide setting.
fn write_on(backend: Backend, text: String, primary: bool, focused: bool, cx: &App) {
    if !write_rides_gpui(backend, focused, primary) {
        write_data_control(text, primary);
        return;
    }
    let item = ClipboardItem::new_string(text);
    if primary {
        // The primary write is the X11 road (a Wayland-focused copy is
        // never primary); nothing off Linux carries the selection.
        #[cfg(target_os = "linux")]
        cx.write_to_primary(item);
        #[cfg(not(target_os = "linux"))]
        let _ = (cx, item);
    } else {
        cx.write_to_clipboard(item);
    }
}

/// The first text entry of a clipboard item: `None` for an offer
/// holding no text entry.
fn text_of(item: ClipboardItem) -> Option<String> {
    item.entries.into_iter().find_map(|entry| match entry {
        gpui::ClipboardEntry::String(string) => Some(string.text),
        _ => None,
    })
}

/// The string one paste reads off GPUI's regular clipboard: `None`
/// for an empty clipboard or an offer holding no text entry.
pub(crate) fn read(cx: &App) -> Option<String> {
    cx.read_from_clipboard().and_then(text_of)
}

/// The string one paste reads off GPUI's primary selection: `None`
/// for an empty selection or an offer holding no text entry. The X11
/// road, read on the UI thread (the module docs say why).
pub(crate) fn read_primary(cx: &App) -> Option<String> {
    #[cfg(target_os = "linux")]
    return cx.read_from_primary().and_then(text_of);
    // Windows has no primary selection (windows-boot P78): the
    // primary paste reads the clipboard, which is what `Shift+Insert`
    // means there. The road is the regular read's own.
    #[cfg(target_os = "windows")]
    {
        cx.read_from_clipboard().and_then(text_of)
    }
    // No primary selection exists on the other non-Linux systems; the
    // honest `None` is the same answer an empty selection gives.
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = cx;
        None
    }
}

/// One data-control read of the primary selection, the Wayland road:
/// the blocking twin the caller runs off the UI thread. GPUI has a
/// primary read too ([`read_primary`]), which the X11 backend uses on
/// the UI thread. An empty selection answers `None`; a transport
/// failure warns once and answers `None` (the pane is focused when
/// its paste actions fire, so the regular read has the focused path
/// covered and this one has no fallback worth retrying into).
#[cfg(target_os = "linux")]
pub(crate) fn read_primary_blocking() -> Option<String> {
    let (mut pipe, _mime) = wl_clipboard_rs::paste::get_contents(
        wl_clipboard_rs::paste::ClipboardType::Primary,
        wl_clipboard_rs::paste::Seat::Unspecified,
        wl_clipboard_rs::paste::MimeType::Text,
    )
    .inspect_err(|err| println!("dropterm: data-control primary read failed ({err})"))
    .ok()?;
    let mut text = String::new();
    std::io::Read::read_to_string(&mut pipe, &mut text)
        .inspect_err(|err| println!("dropterm: data-control primary read failed ({err})"))
        .ok()?;
    Some(text)
}

/// The non-Linux arm (mb-2): no primary selection exists to read —
/// the honest `None`, same answer an empty selection gives.
#[cfg(not(target_os = "linux"))]
pub(crate) fn read_primary_blocking() -> Option<String> {
    None
}

/// What one image read resolved to — the paste road's outcome (the
/// audit's F7): the bytes, the honest silence (no image offer stood:
/// an empty clipboard, no PNG offer, a transport failure — a normal
/// paste state, no verdict owed), or the refusal the band's verdict
/// chip narrates.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ImageRead {
    Bytes(Vec<u8>),
    None,
    Refused(dropterm::core::status::PasteRefusal),
}

/// The read's verdict split — the pure half the test pins: payload
/// bytes under the cap, the over-cap refusal at it. The OSC 52
/// store/load guards ride the same split (ra-3): one cap, every
/// clipboard payload.
pub(crate) fn classify_read(len: usize) -> Option<dropterm::core::status::PasteRefusal> {
    (len > dropterm::core::paste_cache::PASTE_PAYLOAD_CAP)
        .then_some(dropterm::core::status::PasteRefusal::OverCap)
}

/// What one text read resolved to — the text twin of [`ImageRead`]
/// (ra-3's ruling: text offers carry the paste cap images already
/// had): the text, the honest silence (no text offer stood), or the
/// refusal the band's verdict chip narrates.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TextRead {
    Text(String),
    None,
    Refused(dropterm::core::status::PasteRefusal),
}

/// One paste's regular-clipboard text read through GPUI, capped.
pub(crate) fn read_text_capped(cx: &App) -> TextRead {
    capped(read(cx))
}

/// One paste's primary-selection text read through GPUI, capped: the
/// X11 road, read on the UI thread (the module docs say why).
pub(crate) fn read_primary_text_capped_gpui(cx: &App) -> TextRead {
    capped(read_primary(cx))
}

/// A GPUI text read under the paste cap. GPUI has read the offer by
/// the time the app sees it, so the cap lands as the post-read check:
/// over it the paste refuses before a byte reaches the engine, the
/// string dropped whole (ra-3).
fn capped(text: Option<String>) -> TextRead {
    let Some(text) = text else {
        return TextRead::None;
    };
    match classify_read(text.len()) {
        None => TextRead::Text(text),
        Some(refusal) => {
            println!(
                "dropterm: text offer refused — {} bytes over the {}-byte paste cap",
                text.len(),
                dropterm::core::paste_cache::PASTE_PAYLOAD_CAP
            );
            TextRead::Refused(refusal)
        }
    }
}

/// One paste's primary-selection text read, capped: the blocking
/// twin stops the pipe one byte past the cap — the true read-side
/// bound this road can apply — and over it the paste refuses whole
/// (ra-3).
#[cfg(target_os = "linux")]
pub(crate) fn read_primary_text_capped() -> TextRead {
    let cap = u64::try_from(dropterm::core::paste_cache::PASTE_PAYLOAD_CAP + 1)
        .expect("the paste cap is a constant far below u64::MAX");
    let (pipe, _mime) = match wl_clipboard_rs::paste::get_contents(
        wl_clipboard_rs::paste::ClipboardType::Primary,
        wl_clipboard_rs::paste::Seat::Unspecified,
        wl_clipboard_rs::paste::MimeType::Text,
    ) {
        Ok(pair) => pair,
        Err(err) => {
            println!("dropterm: data-control primary read failed ({err})");
            return TextRead::None;
        }
    };
    let mut text = String::new();
    let mut offer = pipe.take(cap);
    if let Err(err) = std::io::Read::read_to_string(&mut offer, &mut text) {
        println!("dropterm: data-control primary read failed ({err})");
        return TextRead::None;
    }
    match classify_read(text.len()) {
        None => TextRead::Text(text),
        Some(refusal) => {
            println!(
                "dropterm: primary text offer refused — over the {}-byte paste cap",
                dropterm::core::paste_cache::PASTE_PAYLOAD_CAP
            );
            TextRead::Refused(refusal)
        }
    }
}

/// The non-Linux arm (mb-2): no primary selection exists — the
/// paste's honest silence.
#[cfg(not(target_os = "linux"))]
pub(crate) fn read_primary_text_capped() -> TextRead {
    TextRead::None
}

/// One data-control read of the clipboard's image offer — the paste
/// path's image road (paste-image spec, PI-1; the libcosmic
/// `load_image` port): PNG, the one interchange format every
/// compositor converts clipboard images to, read under the paste
/// cap. [`ImageRead::None`] is every no-image state — an empty
/// clipboard, no PNG offer, a transport failure — each the paste's
/// honest silence (warned once where owed); the refusals name
/// themselves for the band's verdict chip.
#[cfg(target_os = "linux")]
pub(crate) fn read_image_blocking(primary: bool) -> ImageRead {
    let cap = u64::try_from(dropterm::core::paste_cache::PASTE_PAYLOAD_CAP + 1)
        .expect("the paste cap is a constant far below u64::MAX");
    let (pipe, _mime) = match wl_clipboard_rs::paste::get_contents(
        if primary {
            wl_clipboard_rs::paste::ClipboardType::Primary
        } else {
            wl_clipboard_rs::paste::ClipboardType::Regular
        },
        wl_clipboard_rs::paste::Seat::Unspecified,
        wl_clipboard_rs::paste::MimeType::Specific("image/png"),
    ) {
        Ok(pair) => pair,
        Err(err) => {
            println!("dropterm: data-control image read — no offer ({err})");
            return ImageRead::None;
        }
    };
    let mut bytes = Vec::new();
    let mut offer = pipe.take(cap);
    if let Err(err) = std::io::Read::read_to_end(&mut offer, &mut bytes) {
        println!("dropterm: data-control image read failed ({err})");
        return ImageRead::Refused(dropterm::core::status::PasteRefusal::Failed);
    }
    if let Some(refusal) = classify_read(bytes.len()) {
        println!(
            "dropterm: image offer refused — over the {}-byte paste cap",
            dropterm::core::paste_cache::PASTE_PAYLOAD_CAP
        );
        return ImageRead::Refused(refusal);
    }
    ImageRead::Bytes(bytes)
}

/// The non-Linux arm (mb-2): no image offer can stand off the
/// data-control road — the paste's honest silence. (The GPUI road
/// exists everywhere: mac's regular image paste rides
/// [`read_image_gpui`], the platform clipboard.)
#[cfg(not(target_os = "linux"))]
pub(crate) fn read_image_blocking(primary: bool) -> ImageRead {
    let _ = primary;
    ImageRead::None
}

/// Whether the paste cache holds an image offer's format. It decodes
/// PNG, JPEG, GIF, and WebP, and — since windows-desktop P66 — BMP,
/// the DIB Windows's own clipboard conversion writes. GPUI's X11
/// clipboard can answer in four more (gpui-pre-linux 0.3.12,
/// `x11/clipboard.rs:1026-1057`, over its `ImageFormat`'s nine), and
/// those have no road here.
pub(crate) fn paste_cache_holds(format: gpui::ImageFormat) -> bool {
    matches!(
        format,
        gpui::ImageFormat::Png
            | gpui::ImageFormat::Jpeg
            | gpui::ImageFormat::Gif
            | gpui::ImageFormat::Webp
            | gpui::ImageFormat::Bmp
    )
}

/// One image read through GPUI, the X11 road, on the UI thread (the
/// module docs say why). GPUI's X11 read answers with the offer's own
/// bytes, in the offer's format. No image entry is the paste's honest
/// silence. An entry in a format the paste cache does not hold takes
/// the road an undecodable offer takes, the failed refusal, and names
/// the format in one line. The paste cap lands after the read, as
/// after every other. The cache's own sniff of the bytes stays the
/// content gate; the format named here is never trusted for it.
#[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
pub(crate) fn read_image_gpui(cx: &App, primary: bool) -> ImageRead {
    #[cfg(target_os = "linux")]
    let item = if primary {
        cx.read_from_primary()
    } else {
        cx.read_from_clipboard()
    };
    #[cfg(not(target_os = "linux"))]
    let item = cx.read_from_clipboard();
    let Some((format, bytes)) = image_offer_of(item) else {
        return ImageRead::None;
    };
    if !paste_cache_holds(format) {
        println!(
            "dropterm: image offer refused — {format:?}, a format the paste cache does not hold"
        );
        return ImageRead::Refused(dropterm::core::status::PasteRefusal::Failed);
    }
    match classify_read(bytes.len()) {
        None => ImageRead::Bytes(bytes),
        Some(refusal) => {
            println!(
                "dropterm: image offer refused — over the {}-byte paste cap",
                dropterm::core::paste_cache::PASTE_PAYLOAD_CAP
            );
            ImageRead::Refused(refusal)
        }
    }
}

/// The image entry of a GPUI clipboard read, when it holds one: the
/// offer's format and its bytes in that format.
fn image_offer_of(item: Option<ClipboardItem>) -> Option<(gpui::ImageFormat, Vec<u8>)> {
    item?.into_entries().find_map(|entry| match entry {
        gpui::ClipboardEntry::Image(image) => Some((image.format, image.bytes)),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seam's policy is the split itself — which write rides
    /// which transport — and the split is decided by a pure
    /// predicate over (focused, primary) the test pins. The two
    /// transports' own behavior is compositor-evidenced (the walk).
    fn rides_gpui(focused: bool, primary: bool) -> bool {
        focused && !primary
    }

    #[test]
    fn the_read_verdict_split_is_the_cap() {
        // At the cap the bytes are the paste's payload; past it the
        // refusal is the band verdict's input.
        assert_eq!(
            classify_read(dropterm::core::paste_cache::PASTE_PAYLOAD_CAP),
            None
        );
        assert_eq!(
            classify_read(dropterm::core::paste_cache::PASTE_PAYLOAD_CAP + 1),
            Some(dropterm::core::status::PasteRefusal::OverCap)
        );
    }

    #[test]
    fn the_focused_regular_write_is_the_gpui_one() {
        // Check 8's ruling: focus plus input serial, satisfied by
        // construction when the pane holds the keyboard.
        assert!(rides_gpui(true, false));
    }

    #[test]
    fn the_primary_selection_and_unfocused_writes_ride_data_control() {
        // GPUI's clipboard has no primary API, and an unfocused pane
        // has no serial — data-control needs neither.
        assert!(!rides_gpui(true, true));
        assert!(!rides_gpui(false, false));
        assert!(!rides_gpui(false, true));
    }

    #[test]
    fn the_windows_backend_rides_gpui_for_the_regular_roads_alone() {
        // Windows (windows-boot, P30/P78): GPUI rides the regular read
        // and the focused regular write; a primary write has no road
        // (Windows has no primary selection — the no-op data-control
        // arm answers it), and a primary PASTE reads the clipboard,
        // which is what `Shift+Insert` means there. Pictures wait for
        // `windows-desktop` (P15).
        assert_eq!(Backend::for_verdict(Verdict::Windows), Backend::Windows);
        assert!(read_rides_gpui(Backend::Windows, false));
        assert!(read_rides_gpui(Backend::Windows, true));
        assert!(write_rides_gpui(Backend::Windows, true, false));
        // The unfocused regular write rides GPUI too: Windows's arm
        // keys on the selection alone, not the focus.
        assert!(write_rides_gpui(Backend::Windows, false, false));
        assert!(!write_rides_gpui(Backend::Windows, true, true));
        assert!(!image_copy_rides_data_control(Backend::Windows));
    }

    // --- the backend split (x11-window Task 5) ---
    //
    // The X11 roads are exercised for real: every one of them stays
    // inside GPUI's test platform. No test invokes a data-control
    // road, because on this machine that would write to or read from
    // the developer's live Wayland clipboard.

    #[test]
    fn an_x11_verdict_is_the_x11_backend_and_every_other_verdict_is_waylands() {
        use dropterm::core::transport::Verdict;
        assert_eq!(Backend::for_verdict(Verdict::X11Window), Backend::X11);
        assert_eq!(Backend::for_verdict(Verdict::LayerShell), Backend::Wayland);
        assert_eq!(Backend::for_verdict(Verdict::PlainWindow), Backend::Wayland);
    }

    #[test]
    fn an_untold_seam_answers_wayland() {
        // The seam is told its backend once at boot. Before that, and
        // in every test that never tells it, it routes as Wayland.
        assert_eq!(backend_of(None), Backend::Wayland);
        assert_eq!(backend_of(Some(Backend::X11)), Backend::X11);
    }

    #[test]
    fn the_x11_backend_sends_every_text_road_to_gpui() {
        // X11 has no data-control protocol, and GPUI's X11 clipboard
        // gates nothing: no focus, no serial. So every write and
        // every read rides GPUI there, whatever the focus and the
        // selection.
        for focused in [true, false] {
            for primary in [true, false] {
                assert!(
                    write_rides_gpui(Backend::X11, focused, primary),
                    "write, focused={focused} primary={primary}"
                );
                assert!(
                    read_rides_gpui(Backend::X11, primary),
                    "read, primary={primary}"
                );
            }
        }
    }

    #[test]
    fn the_wayland_backend_keeps_the_landed_split() {
        // The write's split keys on focus and selection; the read's
        // on the selection alone. Two predicates, because the regular
        // read is GPUI's whether or not the pane is focused.
        assert!(write_rides_gpui(Backend::Wayland, true, false));
        assert!(!write_rides_gpui(Backend::Wayland, true, true));
        assert!(!write_rides_gpui(Backend::Wayland, false, false));
        assert!(!write_rides_gpui(Backend::Wayland, false, true));
        assert!(read_rides_gpui(Backend::Wayland, false));
        assert!(!read_rides_gpui(Backend::Wayland, true));
    }

    #[gpui::test]
    #[cfg(target_os = "linux")]
    fn an_x11_regular_write_lands_in_gpuis_clipboard_and_nowhere_else(
        cx: &mut gpui::TestAppContext,
    ) {
        // Unfocused, because an OSC 52 store is unfocused by nature
        // and is one of the writes that used to bypass the seam.
        cx.update(|cx| write_on(Backend::X11, "plain".into(), false, false, cx));
        assert_eq!(
            cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text())),
            Some("plain".to_string())
        );
        assert!(
            cx.update(|cx| cx.read_from_primary().is_none()),
            "a regular write leaves the primary selection alone"
        );
    }

    #[gpui::test]
    #[cfg(target_os = "linux")]
    fn an_x11_primary_write_lands_in_gpuis_primary_selection_and_nowhere_else(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(|cx| write_on(Backend::X11, "selected".into(), true, true, cx));
        assert_eq!(
            cx.update(|cx| cx.read_from_primary().and_then(|item| item.text())),
            Some("selected".to_string())
        );
        assert!(
            cx.update(|cx| cx.read_from_clipboard().is_none()),
            "a primary write leaves the regular clipboard alone"
        );
    }

    #[gpui::test]
    #[cfg(target_os = "linux")]
    fn an_x11_primary_read_reads_gpuis_primary_selection_and_nothing_else(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(|cx| cx.write_to_primary(ClipboardItem::new_string("selected".into())));
        assert_eq!(
            cx.update(|cx| read_primary(cx)),
            Some("selected".to_string())
        );
        assert!(
            cx.update(|cx| read(cx)).is_none(),
            "the regular read does not answer for the primary selection"
        );
    }

    #[gpui::test]
    #[cfg(target_os = "linux")]
    fn an_x11_primary_paste_read_carries_the_paste_cap(cx: &mut gpui::TestAppContext) {
        // The cap lands after the X11 read, as after every other: at
        // it the text is the paste's payload, one byte past it the
        // read refuses.
        let cap = dropterm::core::paste_cache::PASTE_PAYLOAD_CAP;
        cx.update(|cx| cx.write_to_primary(ClipboardItem::new_string("x".repeat(cap))));
        assert_eq!(
            cx.update(|cx| read_primary_text_capped_gpui(cx)),
            TextRead::Text("x".repeat(cap))
        );
        cx.update(|cx| cx.write_to_primary(ClipboardItem::new_string("x".repeat(cap + 1))));
        assert_eq!(
            cx.update(|cx| read_primary_text_capped_gpui(cx)),
            TextRead::Refused(dropterm::core::status::PasteRefusal::OverCap)
        );
    }

    // --- the image roads (x11-window Task 6) ---

    #[test]
    fn copy_image_has_a_data_control_road_on_wayland_and_none_on_x11() {
        // GPUI's X11 clipboard writes text only at the pin, so the
        // images panel's Copy image has no road on X11. The verb says
        // so in one line; this is the decision it prints for.
        assert!(image_copy_rides_data_control(Backend::Wayland));
        assert!(!image_copy_rides_data_control(Backend::X11));
    }

    #[test]
    fn the_paste_cache_holds_five_formats_bmp_among_them() {
        use gpui::ImageFormat::{Bmp, Gif, Ico, Jpeg, Png, Pnm, Svg, Tiff, Webp};
        for held in [Png, Jpeg, Gif, Webp, Bmp] {
            assert!(paste_cache_holds(held), "{held:?}");
        }
        for unheld in [Svg, Tiff, Ico, Pnm] {
            assert!(!paste_cache_holds(unheld), "{unheld:?}");
        }
    }

    #[test]
    fn image_copy_rides_gpui_on_windows_and_nowhere_else() {
        // The Copy image decision (windows-desktop, P15): GPUI's
        // Windows clipboard carries images, so the verb writes through
        // it there — the data-control road stays Wayland's, and X11
        // keeps its one-line message.
        assert!(image_copy_rides_gpui(Backend::Windows));
        assert!(!image_copy_rides_gpui(Backend::Wayland));
        assert!(!image_copy_rides_gpui(Backend::X11));
    }

    #[test]
    fn a_sniffed_file_becomes_a_clipboard_image_in_its_own_format() {
        // The Windows copy's pure core (windows-desktop, P15): the
        // bytes' own sniffed format is the offer's format, five of
        // them; bytes the sniff does not know answer `None`.
        for (bytes, format) in [
            (b"\x89PNG\r\n\x1a\nfake".as_slice(), gpui::ImageFormat::Png),
            (&[0xFF, 0xD8, 0xFF, 0xE0][..], gpui::ImageFormat::Jpeg),
            (b"GIF89afake".as_slice(), gpui::ImageFormat::Gif),
            (b"RIFF0000WEBPfake".as_slice(), gpui::ImageFormat::Webp),
        ] {
            let item = image_clipboard_item(bytes.to_vec())
                .unwrap_or_else(|| panic!("{format:?} bytes become an item"));
            let entries: Vec<_> = item.into_entries().collect();
            assert_eq!(entries.len(), 1, "{format:?} becomes one image entry");
            match entries.into_iter().next() {
                Some(gpui::ClipboardEntry::Image(image)) => {
                    assert_eq!(image.format, format, "the offer's own format");
                    assert_eq!(image.bytes, bytes.to_vec(), "the bytes as offered");
                }
                other => panic!("an image entry, got {other:?}"),
            }
        }
        let mut bmp = vec![0u8; 30];
        bmp[..2].copy_from_slice(b"BM");
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        let item =
            image_clipboard_item(bmp.clone()).unwrap_or_else(|| panic!("BMP bytes become an item"));
        let entries: Vec<_> = item.into_entries().collect();
        match entries.into_iter().next() {
            Some(gpui::ClipboardEntry::Image(image)) => {
                assert_eq!(image.format, gpui::ImageFormat::Bmp);
                assert_eq!(image.bytes, bmp);
            }
            other => panic!("an image entry, got {other:?}"),
        }
        assert!(image_clipboard_item(b"<svg/>".to_vec()).is_none());
    }

    #[gpui::test]
    #[cfg(target_os = "linux")]
    fn a_windows_primary_write_lands_nowhere(cx: &mut gpui::TestAppContext) {
        // Windows has no primary selection (windows-boot, P78): a
        // primary write rides the no-op data-control arm, so the
        // text lands in neither clipboard — the honest drop.
        cx.update(|cx| write_on(Backend::Windows, "dropped".into(), true, true, cx));
        assert!(
            cx.update(|cx| cx.read_from_clipboard().is_none()),
            "the regular clipboard holds nothing"
        );
        assert!(
            cx.update(|cx| cx.read_from_primary().is_none()),
            "the primary selection holds nothing"
        );
    }

    /// A clipboard item holding one image entry, its bytes in `format`.
    // The X11 pin's, Linux's (windows-build, W8).
    #[cfg(target_os = "linux")]
    fn image_item(format: gpui::ImageFormat, bytes: &[u8]) -> ClipboardItem {
        ClipboardItem::new_image(&gpui::Image::from_bytes(format, bytes.to_vec()))
    }

    #[gpui::test]
    #[cfg(target_os = "linux")]
    fn an_x11_image_paste_read_answers_in_the_three_outcomes(cx: &mut gpui::TestAppContext) {
        use dropterm::core::paste_cache::PASTE_PAYLOAD_CAP;
        use dropterm::core::status::PasteRefusal;
        use gpui::ImageFormat::{Gif, Png, Svg};

        // No image offer is the paste's honest silence, on either
        // selection.
        assert_eq!(cx.update(|cx| read_image_gpui(cx, false)), ImageRead::None);
        assert_eq!(cx.update(|cx| read_image_gpui(cx, true)), ImageRead::None);
        // A text offer is no image offer.
        cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("text".into())));
        assert_eq!(cx.update(|cx| read_image_gpui(cx, false)), ImageRead::None);

        // An image entry in a format the cache holds is the paste's
        // payload: the offer's bytes, as offered.
        let png = b"\x89PNG\r\n\x1a\nfake".to_vec();
        cx.update(|cx| cx.write_to_clipboard(image_item(Png, &png)));
        assert_eq!(
            cx.update(|cx| read_image_gpui(cx, false)),
            ImageRead::Bytes(png)
        );
        let gif = b"GIF89afake".to_vec();
        cx.update(|cx| cx.write_to_primary(image_item(Gif, &gif)));
        assert_eq!(
            cx.update(|cx| read_image_gpui(cx, true)),
            ImageRead::Bytes(gif)
        );

        // An entry in a format the cache does not hold takes the road
        // an undecodable offer takes: the failed refusal.
        cx.update(|cx| cx.write_to_clipboard(image_item(Svg, b"<svg/>")));
        assert_eq!(
            cx.update(|cx| read_image_gpui(cx, false)),
            ImageRead::Refused(PasteRefusal::Failed)
        );

        // The paste cap lands after the read, as after every other.
        cx.update(|cx| cx.write_to_clipboard(image_item(Png, &vec![0; PASTE_PAYLOAD_CAP + 1])));
        assert_eq!(
            cx.update(|cx| read_image_gpui(cx, false)),
            ImageRead::Refused(PasteRefusal::OverCap)
        );
    }
}
