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

// The probe is Wayland's (windows-build, W8): the crate is Linux's,
// and Windows has no dispatch until `windows-boot`.
#[cfg(target_os = "linux")]
use wayland_client::globals::{self, GlobalListContents};
#[cfg(target_os = "linux")]
use wayland_client::protocol::wl_registry;
#[cfg(target_os = "linux")]
use wayland_client::{Connection, Dispatch, QueueHandle};

// The probe's module; the tests name its refusals on every system.
#[cfg(any(target_os = "linux", test))]
use dropterm::core::transport;
use dropterm::core::transport::Verdict;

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

/// The Windows dispatch's one line (windows-build, W8; the Objective):
/// the reason, the module that removes it, and the known-issues page,
/// in the startup refusals' shape. Compiled on every system so its pin
/// runs on Linux; `windows-boot` replaces the refusal with a dispatch.
// On Linux the program never prints it: the non-Linux dispatch and the
// pin alone read it (windows-build, W8).
#[cfg_attr(
    all(target_os = "linux", not(test)),
    expect(dead_code, reason = "only the non-Linux dispatch prints it")
)]
pub(crate) fn windows_refusal() -> String {
    format!(
        "dropterm: this is Windows, where DropTerm has no window yet (the windows-boot \
         module lifts this), so DropTerm cannot start here; see {KNOWN_ISSUES_URL}"
    )
}

/// The docs page the refusal links, spelled as `core::transport`'s
/// refusals spell it.
const KNOWN_ISSUES_URL: &str = "https://l1br3-io.github.io/dropterm/known-issues/";

/// The startup dispatch: read the session, decide, and return the
/// surface strategy it boots under. This is the launch path's one
/// read of the environment, and the caller reaches it only after the
/// `--is-visible` query has exited, so the query never reads it. The
/// decision itself is core's and pure; the probe is this module's.
/// Either refusal prints its message and exits 1.
pub(crate) fn surface_mode_or_exit() -> Verdict {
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
    #[cfg(not(target_os = "linux"))]
    {
        eprintln!("{}", windows_refusal());
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                message.ends_with("https://l1br3-io.github.io/dropterm/known-issues/"),
                "{message}"
            );
        }
    }

    #[test]
    fn the_windows_refusal_names_its_reason_its_module_and_the_known_issues_page() {
        // The same template, for the arm Windows takes until
        // `windows-boot`: it opens with the program's name, closes at
        // the known-issues page, and names the reason and the module
        // that removes it.
        let message = windows_refusal();
        assert!(message.starts_with("dropterm: "), "{message}");
        assert!(
            message.ends_with("https://l1br3-io.github.io/dropterm/known-issues/"),
            "{message}"
        );
        assert!(message.contains("Windows"), "{message}");
        assert!(message.contains("windows-boot"), "{message}");
    }
}
