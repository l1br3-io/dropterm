// SPDX-License-Identifier: GPL-3.0-only

//! The terminal engine (shared-core spec): PTY + `alacritty_terminal`
//! grid + suggest model, toolkit-free. The cosmic-text **buffers**
//! and everything iced-typed — input translation, the render widget —
//! stay with the frontend (spike check 9's boundary: the buffers are
//! widget-serving caches with no role on GPUI's path; the font
//! system that shapes them belongs to the toolkit). The
//! [`TextHost`] trait is the seam: the frontend injects a host that
//! owns the buffer and measures through its font system.
//!
//! Originated from cosmic-term (<https://github.com/pop-os/cosmic-term>),
//! substantially diverged since; see the module-level comments in
//! `engine.rs` and `../theme_source.rs` for what changed and why.

mod engine;

// The app layer loads the spec table's data file (suggest-specs-data
// spec) and hands it down through `TerminalOptions` — the model
// itself never reads files.
pub mod suggest;

// The xterm mouse-tracking encodings, framework-free: both frontends
// consume this one implementation, each translating its own pointer
// events into the neutral shape (gpui-terminal Task 3's move).
pub mod mouse_reporter;

// The OSC 1337 `SetUserVar` grammar, consumer-side like the image
// grammar the engine owns; the bin's pane routes its InlineImage arm
// by it, so the module is the lib's public surface.
pub mod user_var;

mod host;

pub use engine::{
    ProgramState, ProgramStatus, ProgressState, ReportedCwd, ReportedProgress, Size, Terminal,
    TerminalOptions, TerminalScroll,
};

// The images panel's thumbnail decode (paste-panel spec) rides the
// engine's own decompression-bomb guard.
pub use engine::decode_image;

/// Silence the generator worker's landed-fetch wakeup — the gpui
/// view-test suite's accommodation: the wakeup wakes the event
/// channel's receiver waker from a worker thread, and the test
/// scheduler aborts on any foreign-thread wake. The app never
/// calls this. Forwards to the engine's switch (the engine module
/// itself is private).
pub fn suppress_generator_wakeups() {
    engine::suppress_generator_wakeups();
}

/// Silence the path worker's wakeup for the same reason and the same
/// suite: forwards to the engine's switch.
pub fn suppress_path_wakeups() {
    engine::suppress_path_wakeups();
}

#[cfg(test)]
pub use host::PlainHost;
pub use host::TextHost;
