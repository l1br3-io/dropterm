// SPDX-License-Identifier: GPL-3.0-only

//! The GPUI frontend's startup dispatch: the surface-strategy
//! decision, run before any GPUI initialization — the registry probe
//! on this binary's own wayland-client connection, core's verdict,
//! and the refuse-and-exit branch for the one unbootable session (no
//! Wayland connection at all), with the same message and exit code
//! the guard era kept. A Wayland session without
//! `zwlr_layer_shell_v1` returns [`Verdict::PlainWindow`] and boots
//! the plain-window strategy; only the probe's error arm refuses.
//! The mac arm (macos-surface ms-3) boots the cfg-picked `PopUp`
//! backend — probe-free, refusal-free; every platform without a
//! backend keeps the honest refusal.

// The module itself is the Linux Err arm's wording source; the
// `Verdict` type is shared by the arms.
#[cfg(target_os = "linux")]
use dropterm::core::transport;
use dropterm::core::transport::Verdict;

#[cfg(target_os = "linux")]
use wayland_client::globals::{self, GlobalListContents};
#[cfg(target_os = "linux")]
use wayland_client::protocol::wl_registry;
#[cfg(target_os = "linux")]
use wayland_client::{Connection, Dispatch, QueueHandle};

/// The registry probe's dispatch state. `registry_queue_init` records
/// the globals itself in the registry's object data; this state sees
/// only the dynamic add/remove events after that, which a one-shot
/// startup probe ignores — the libcosmic twin's shape exactly.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct RegistryProbe;

#[cfg(target_os = "linux")]
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for RegistryProbe {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

/// Probe the session before any surface or toolkit exists: connect to
/// Wayland, enumerate the registry once, and hand the interface names
/// to core's verdict. A failure to connect or roundtrip is an error —
/// a session with no Wayland at all is one of the unsupported cases,
/// so the reason travels back with the verdict for the startup error.
#[cfg(target_os = "linux")]
pub(crate) fn startup_verdict() -> Result<Verdict, String> {
    let conn = Connection::connect_to_env().map_err(|err| err.to_string())?;
    let (globals, _queue) =
        globals::registry_queue_init::<RegistryProbe>(&conn).map_err(|err| err.to_string())?;
    let global_list = globals.contents().clone_list();
    let names: Vec<&str> = global_list
        .iter()
        .map(|global| global.interface.as_str())
        .collect();
    Ok(transport::verdict(&names))
}

/// The mac dispatch (macos-surface ms-3): the backend exists and is
/// cfg-picked — the shell's executor is the `PopUp` translation — so
/// the dispatch is probe-free and cannot refuse; the boot proceeds.
/// The `Verdict` the Linux boot threads is a wayland-session
/// question: mac returns the layer-shell value as a documented inert
/// thread (nothing on mac reads it — every branch on it in the shell
/// is cfg(linux)), keeping [`crate::app_shell::boot`]'s one
/// signature.
#[cfg(target_os = "macos")]
// The `Result` is the dispatch contract the other arms share
// (`surface_mode_or_exit` matches on it); the mac arm's `Ok` is
// total by design — the backend exists.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the dispatch contract's shape; the mac arm never refuses (ms-3)"
)]
pub(crate) fn startup_verdict() -> Result<Verdict, String> {
    Ok(Verdict::LayerShell)
}

/// The remaining stub arm (macos-build mb-2): every platform without
/// a surface backend refuses — never a probe, never a false
/// `Supported`. The message is the full startup error here (it does
/// not ride core's layer-shell wording, which would name the wrong
/// missing piece).
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn startup_verdict() -> Result<Verdict, String> {
    Err(unsupported_platform_startup_error())
}

/// The no-backend refusal — the marker a future backend module
/// replaces. Mirrors core's unsupported-startup error's shape: the
/// platform named, the reason, the docs link.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn unsupported_platform_startup_error() -> String {
    "dropterm: this platform is not yet supported — no surface backend \
     exists here; see https://l1br3-io.github.io/dropterm/known-issues/"
        .to_string()
}

/// The startup dispatch: probe the session and return the surface
/// strategy it boots under. Refuses — core's unsupported-startup
/// error naming the missing protocol, linking the docs, carrying the
/// probe's reason, then exit 1 — only where the probe could not even
/// ask: a session with no Wayland connection at all. Both verdicts
/// are bootable; the caller threads the choice into the executor.
pub(crate) fn surface_mode_or_exit() -> Verdict {
    match startup_verdict() {
        Ok(mode) => mode,
        Err(reason) => {
            // Linux: the probe's failure reason rides core's message.
            // The no-backend stub: the Err IS the full message
            // already.
            #[cfg(target_os = "linux")]
            eprintln!("{}", transport::unsupported_startup_error(Some(&reason)));
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            eprintln!("{reason}");
            // Unreachable on mac — the arm never refuses (ms-3) —
            // but the binding still needs its consumer under
            // -D warnings.
            #[cfg(target_os = "macos")]
            let _ = reason;
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Core's wording is platform-independent; the module-level
    // `transport` import is Linux-only (the mac probe arm never
    // formats it), so the tests carry their own path.
    use dropterm::core::transport;

    #[test]
    fn the_dispatch_refusal_is_core_message_plus_exit_one_shape() {
        // The refusal (now the probe's error arm alone) keeps the
        // guard-era contract: the message is exactly core's —
        // protocol named, docs linked, the probe reason riding only
        // when the probe could not even ask — and the exit is 1. The
        // refuse arm itself calls exit(1), so what is testable
        // headless is that each refusal message is core's function of
        // its reason arm.
        let asked_and_no = transport::unsupported_startup_error(None);
        assert!(asked_and_no.contains("zwlr_layer_shell_v1"));
        assert!(
            !asked_and_no.contains("(probe:"),
            "no probe reason: {asked_and_no}"
        );
        let cannot_ask = transport::unsupported_startup_error(Some("no wayland socket"));
        assert!(cannot_ask.contains("(probe: no wayland socket)"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_macos_arm_boots_the_backend_and_never_refuses() {
        // ms-3's pinned dispatch, the refusal test it replaces: the
        // backend exists and is cfg-picked (the shell's executor is
        // the PopUp translation), so the dispatch cannot refuse —
        // what mb-2 guarded against was a false Supported letting the
        // boot run into a backend that does not exist, and this is
        // the state where it does. The verdict value itself is the
        // documented inert thread: every branch on it in the shell is
        // cfg(linux), structurally nothing on mac reads it.
        let Ok(mode) = startup_verdict() else {
            panic!("the mac arm must boot, never refuse");
        };
        assert_eq!(mode, Verdict::LayerShell);
    }
}
