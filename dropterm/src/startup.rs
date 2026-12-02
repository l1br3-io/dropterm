// SPDX-License-Identifier: GPL-3.0-only

//! The GPUI frontend's startup dispatch: the surface-strategy
//! decision, run before any GPUI initialization. It asks the
//! session's two variables first, the way GPUI's own backend choice
//! does, and only a Wayland session is probed:
//!
//! - `WAYLAND_DISPLAY` set: the registry probe on this binary's own
//!   wayland-client connection, and core's verdict. A session without
//!   `zwlr_layer_shell_v1` returns [`Verdict::PlainWindow`] and boots
//!   window mode.
//! - else `DISPLAY` set: [`Verdict::X11Window`], with no probe of any
//!   kind. GPUI connects to the X server itself.
//! - on Windows: no session is read and no probe runs; the dispatch
//!   prints [`windows_refusal`]'s one line and exits 1, until
//!   `windows-boot` (windows-build, W8).
//!
//! Two sessions refuse, each with a message that names its cause, the
//! known-issues link, and exit 1: one that names no display server at
//! all, and one whose `WAYLAND_DISPLAY` the probe cannot reach.
//! The mac arm (macos-surface ms-3) boots the cfg-picked `PopUp`
//! backend — probe-free, refusal-free, never reading the two
//! variables; every platform without a backend keeps the honest
//! refusal.

// The session dispatch reads core's tables; the `Verdict` type is
// shared by the arms. Linux's dispatch block reads the module; the
// tests carry their own import. The probe is Wayland's (windows-build,
// W8): the crate is Linux's, and Windows has no dispatch until
// `windows-boot`.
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
// The probe is Wayland's (windows-build, W8): the crate is Linux's,
// and Windows has no dispatch until `windows-boot`.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct RegistryProbe;

// The probe is Wayland's (windows-build, W8): the crate is Linux's,
// and Windows has no dispatch until `windows-boot`.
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
/// to core's verdict. A failure to connect or roundtrip is an error:
/// the dispatch reports it as the unreachable-display refusal, so the
/// reason travels back with the verdict.
// The probe is Wayland's (windows-build, W8): the crate is Linux's,
// and Windows has no dispatch until `windows-boot`.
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

/// The Windows dispatch's one line (windows-build, W8; the Objective):
/// the reason, the module that removes it, and the known-issues page,
/// in the startup refusals' shape. Compiled on every system so its pin
/// runs beside the other arms'; `windows-boot` replaces the refusal
/// with a dispatch. It takes the place of the macos-build mb-2 stub:
/// every platform without a surface backend refuses here — never a
/// probe, never a false `Supported`.
// Off Windows the program never prints it outside the tests: the
// Windows dispatch and the pin alone read it (windows-build, W8).
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(dead_code, reason = "only the Windows dispatch prints it")
)]
pub(crate) fn windows_refusal() -> String {
    format!(
        "dropterm: this is Windows, where DropTerm has no window yet (the windows-boot \
         module lifts this), so DropTerm cannot start here; see {KNOWN_ISSUES_URL}"
    )
}

/// The docs page the refusal links, spelled as `core::transport`'s
/// refusals spell it.
const KNOWN_ISSUES_URL: &str = "https://l1br3-io.github.io/dropterm/docs/known-issues/";

/// The startup dispatch: read the session, decide, and return the
/// surface strategy it boots under. This is the launch path's one
/// read of the environment, and the caller reaches it only after the
/// `--is-visible` query has exited, so the query never reads it. The
/// decision itself is core's and pure; the probe is this module's.
/// Either refusal prints its message and exits 1. Mac reads no
/// session variables at all (ms-3's cfg-picked backend).
pub(crate) fn surface_mode_or_exit() -> Verdict {
    // The mac dispatch never refuses (ms-3): the backend exists and is
    // cfg-picked, so the session questions below are a Linux desktop's.
    // The arm's `Ok` is total; the expect names the contract.
    #[cfg(target_os = "macos")]
    return startup_verdict().expect("the mac dispatch never refuses (macos-surface ms-3)");
    // The session questions are a Linux desktop's (windows-build, W8).
    #[cfg(target_os = "linux")]
    {
        let session = transport::detect_session(
            std::env::var_os("WAYLAND_DISPLAY").as_deref(),
            std::env::var_os("DISPLAY").as_deref(),
        );
        match transport::dispatch(session, startup_verdict) {
            Ok(mode) => mode,
            Err(refusal) => {
                eprintln!("{}", refusal.message());
                std::process::exit(1);
            }
        }
    }
    // Windows has no dispatch until `windows-boot` (windows-build, W8):
    // the refusal prints, and the launch exits 1.
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        eprintln!("{}", windows_refusal());
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    // Core's wording is platform-independent; the module-level
    // `transport` import is Linux-only (the mac probe arm never
    // formats it), so the tests carry their own path. The glob serves
    // the mac pin, the one reader of this module's arms here; Linux
    // reads nothing of this module, and the Windows refusal has no
    // pin — the exit is not testable headless.
    #[cfg(target_os = "macos")]
    use super::*;
    use dropterm::core::transport;

    #[test]
    fn both_refusals_share_the_startup_refusals_shape() {
        // The refuse arm prints the message and exits 1. The exit is
        // not testable headless; the message is. Both refusals read
        // as one line of DropTerm's: it opens with the program's name
        // and ends at the known-issues page. Their wording is pinned
        // beside `Refusal` in core.
        let refusals = [
            transport::Refusal::NoDisplay,
            transport::Refusal::UnreachableWaylandDisplay {
                reason: "no wayland socket".into(),
            },
        ];
        for refusal in refusals {
            let message = refusal.message();
            assert!(message.starts_with("dropterm: "), "{message}");
            assert!(
                message.ends_with("https://l1br3-io.github.io/dropterm/docs/known-issues/"),
                "{message}"
            );
        }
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

    #[test]
    fn the_windows_refusal_names_its_reason_its_module_and_the_known_issues_page() {
        // The same template, for the arm Windows takes until
        // `windows-boot`: it opens with the program's name, closes at
        // the known-issues page, and names the reason and the module
        // that removes it.
        let message = super::windows_refusal();
        assert!(message.starts_with("dropterm: "), "{message}");
        assert!(
            message.ends_with("https://l1br3-io.github.io/dropterm/docs/known-issues/"),
            "{message}"
        );
        assert!(message.contains("Windows"), "{message}");
        assert!(message.contains("windows-boot"), "{message}");
    }
}
