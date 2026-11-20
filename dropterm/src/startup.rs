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
//!
//! Two sessions refuse, each with a message that names its cause, the
//! known-issues link, and exit 1: one that names no display server at
//! all, and one whose `WAYLAND_DISPLAY` the probe cannot reach.

// The module itself is the Linux Err arm's wording source; the
// `Verdict` type is shared by both arms.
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
/// to core's verdict. A failure to connect or roundtrip is an error:
/// the dispatch reports it as the unreachable-display refusal, so the
/// reason travels back with the verdict.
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

/// The non-Linux arm (macos-build mb-2): no surface backend exists on
/// this platform yet, so the verdict refuses — never a probe, never a
/// false `Supported`. The message is the full startup error here (it
/// does not ride core's layer-shell wording, which would name the
/// wrong missing piece).
#[cfg(not(target_os = "linux"))]
pub(crate) fn startup_verdict() -> Result<Verdict, String> {
    Err(unsupported_platform_startup_error())
}

/// The macOS refusal — the marker `macos-surface` replaces (the
/// spec's success criterion: `toggle` exits non-zero with a message
/// naming macOS as not yet supported). Mirrors core's
/// unsupported-startup error's shape: the platform named, the reason,
/// the docs link.
#[cfg(not(target_os = "linux"))]
fn unsupported_platform_startup_error() -> String {
    "dropterm: macOS is not yet supported — no surface backend exists \
     here until the macos-surface module lands; see \
     https://l1br3-io.github.io/dropterm/known-issues/"
        .to_string()
}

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
    #[cfg(not(target_os = "linux"))]
    {
        match startup_verdict() {
            Ok(mode) => mode,
            Err(reason) => {
                eprintln!("{reason}");
                std::process::exit(1);
            }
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

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn the_macos_arm_refuses_naming_the_platform_and_the_successor() {
        // mb-2's pinned refusal path, the layer-shell-guard verdict
        // test's shape on the mac side: the verdict is a refusal (a
        // false Supported would let the boot run into a backend that
        // does not exist), the message names the platform and the
        // module that replaces it — the exact marker macos-surface
        // swaps for the real dispatch.
        let Err(reason) = startup_verdict() else {
            panic!("the non-Linux arm must refuse, never report support");
        };
        assert!(
            reason.contains("macOS"),
            "the refusal names the platform: {reason}"
        );
        assert!(
            reason.contains("macos-surface"),
            "the refusal names the module that replaces it: {reason}"
        );
        assert!(
            reason.contains("https://l1br3-io.github.io/dropterm/known-issues/"),
            "the refusal links the docs like core's does: {reason}"
        );
    }
}
