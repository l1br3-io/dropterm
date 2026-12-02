// SPDX-License-Identifier: GPL-3.0-only

//! Bell → desktop notification (gpui-parity Task 3): the libcosmic
//! `src/notify.rs` gate and post over the same notify-rust transport
//! — direct D-Bus `org.freedesktop.Notifications` on Linux, the
//! interface COSMIC's own daemon serves (no portal); on macOS the
//! same call rides notify-rust's `NSUserNotificationCenter` stack
//! (deprecated on macOS 14+ but working, the backend's own word),
//! degraded honestly: `appname` is a documented no-op there — the
//! notification groups under whatever app delivers it — and no other
//! hint is set by this port, so nothing else is lost. The backend's
//! mac `show()` hands back a lazy handle and sends on its drop with
//! errors swallowed, so the post's failure log below is the Linux
//! arm in practice; whether a mac banner renders is the owner's C1
//! walk row either way. The finished-command notification rides the
//! status module's own slice; this port carries the bell alone.

/// The bell notification's app name — what the notification daemon
/// groups and displays the notification under. Identity-split: with a
/// dev instance and an installed release both running, `DropTerm`
/// alone cannot say which one rang.
#[cfg(not(feature = "dev-identity"))]
const NOTIFY_APP_NAME: &str = "DropTerm";
/// The dev build's twin — matches the `DropTerm (Dev)` names of the
/// dev launcher's desktop file and the dev applet's panel entry.
#[cfg(feature = "dev-identity")]
const NOTIFY_APP_NAME: &str = "DropTerm (Dev)";

/// Whether a bell posts a desktop notification: only while the overlay
/// is hidden (kitty/iTerm2 semantics — when visible, the tab-bar 🔔
/// marker alone carries the signal), only when the setting is enabled,
/// and only once per tab per hide period (the anti-spam latch, cleared
/// on every show).
pub(crate) fn should_notify(
    surface_hidden: bool,
    bell_notifications_enabled: bool,
    already_notified_this_hide: bool,
) -> bool {
    surface_hidden && bell_notifications_enabled && !already_notified_this_hide
}

/// The Windows toast's identity pair (windows-desktop, P65): the app
/// id the toolkit registers at boot and the bell's own name — the
/// same split the tray title and the bell already make, so a dev
/// build's toasts say "`DropTerm` (Dev)" under the `.Dev` id.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn toast_identity() -> (&'static str, &'static str) {
    (dropterm::core::APP_ID, NOTIFY_APP_NAME)
}

/// The Windows twin (windows-desktop, P65): the Linux chain, byte for
/// byte, with the app id first — the one call the library's Windows
/// backend reads. Unset, a toast posts under PowerShell's id.
#[cfg(target_os = "windows")]
pub(crate) fn post_bell_notification(tab_title: String) {
    std::thread::spawn(move || {
        let result = notify_rust::Notification::new()
            .app_id(toast_identity().0)
            .appname(NOTIFY_APP_NAME)
            .summary(&tab_title)
            .body("A bell rang while the terminal was hidden.")
            .show();
        if let Err(err) = result {
            println!("dropterm: failed to post bell notification: {err}");
        }
    });
}

/// Posts the bell notification, off the UI thread: D-Bus round-trips
/// must never stall it (the config watcher's thread precedent). A
/// failed post (no notification daemon) logs a warning and vanishes —
/// the terminal is unaffected.
// Linux's and mac's (windows-desktop gives Windows its twin below).
#[cfg(not(target_os = "windows"))]
pub(crate) fn post_bell_notification(tab_title: String) {
    std::thread::spawn(move || {
        let result = notify_rust::Notification::new()
            .appname(NOTIFY_APP_NAME)
            .summary(&tab_title)
            .body("A bell rang while the terminal was hidden.")
            .show();
        if let Err(err) = result {
            println!("dropterm: failed to post bell notification: {err}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{NOTIFY_APP_NAME, should_notify};

    #[test]
    fn a_bell_notifies_only_while_the_terminal_is_hidden() {
        assert!(should_notify(true, true, false));
        // Visible: the tab-bar marker carries the signal instead.
        assert!(!should_notify(false, true, false));
    }

    #[test]
    fn a_disabled_setting_never_notifies() {
        assert!(!should_notify(true, false, false));
    }

    #[test]
    fn a_latched_tab_does_not_notify_again_until_the_next_show() {
        // One notification per tab per hide period: the latch arms on
        // the first notification and clears only when the surface is
        // shown again.
        assert!(!should_notify(true, true, true));
    }

    #[test]
    #[cfg(not(feature = "dev-identity"))]
    fn the_release_build_notifies_as_dropterm() {
        assert_eq!(NOTIFY_APP_NAME, "DropTerm");
    }

    #[test]
    #[cfg(feature = "dev-identity")]
    fn the_dev_build_notifies_as_dropterm_dev() {
        assert_eq!(NOTIFY_APP_NAME, "DropTerm (Dev)");
    }

    #[cfg(any(target_os = "windows", test))]
    #[test]
    fn the_toast_identity_is_the_app_id_and_the_bells_name() {
        // The Windows toast's identity (windows-desktop, P65): the
        // pair the toolkit registers and the bell's Windows chain
        // sends — the app id first, the bell's own name beside it.
        assert_eq!(
            super::toast_identity(),
            (dropterm::core::APP_ID, NOTIFY_APP_NAME)
        );
    }

    /// mpar-4's verify-first probe (SPEC macos-parity decision 4):
    /// notify-rust's mac backend in practice. `show()` returns a
    /// lazy handle — the drop below is the actual send — so a pass
    /// means the backend accepted the request through the whole
    /// deprecated-NS stack (bundle defaulting included) without
    /// panic or refusal; whether a banner renders is the owner's C1
    /// walk row. Ignored by default: neither CI nor a plain
    /// `cargo test` may ever post a real notification; run it by
    /// hand with `just test the_mac_bell_backend -- --ignored`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "posts a real notification - run by hand, never in CI"]
    fn the_mac_bell_backend_accepts_the_notification() {
        let handle = notify_rust::Notification::new()
            .appname(NOTIFY_APP_NAME)
            .summary("mpar-4 probe")
            .body("notify-rust mac backend probe - a banner here means the bell's transport posts.")
            .show()
            .expect("the mac backend accepts the notification request");
        drop(handle);
    }
}
