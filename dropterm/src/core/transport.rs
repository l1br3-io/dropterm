// SPDX-License-Identifier: GPL-3.0-only

//! The startup transport's halves, shared by both frontends: the
//! bus-name ownership decision, the second-launch forward through the
//! activation member, the forward's outcome decision, the
//! platform-data dictionary (moved from the frontend's `main.rs`
//! beside the contract they serve — both frontends serve the same
//! activation shape, so the halves live where the contract does), and
//! the layer-shell startup verdict (moved from the libcosmic
//! frontend's `layer_shell` module at gpui-scaffold Task 3: both
//! frontends refuse identically where the session offers no
//! `zwlr_layer_shell_v1`, so the verdict function lives where both
//! reach it; the registry probe itself stays per-frontend, a
//! wayland-client connection each toolkit wires its own way).

use crate::core::dbus_state;

/// Who owns the control bus's name, asked on a throwaway connection:
/// the ownership itself is taken later, on the long-lived connection
/// the app's runtime builds (a zbus connection's tasks ride the
/// runtime that built it — a name taken here would die with this
/// connection).
pub enum BusName {
    Unowned,
    OwnedByAnother,
    NoBus,
}

pub fn bus_name_status() -> BusName {
    // The query path's runtime pattern: current-thread is enough for
    // one synchronous-looking question.
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return BusName::NoBus;
    };
    runtime.block_on(async {
        let conn = match zbus::connection::Builder::session() {
            Ok(builder) => match builder.build().await {
                Ok(conn) => conn,
                Err(_) => return BusName::NoBus,
            },
            Err(_) => return BusName::NoBus,
        };
        let Ok(name) = dbus_state::BUS_NAME.try_into() else {
            return BusName::NoBus;
        };
        match zbus::fdo::DBusProxy::new(&conn).await {
            Ok(dbus) => match dbus.name_has_owner(name).await {
                Ok(true) => BusName::OwnedByAnother,
                Ok(false) => BusName::Unowned,
                Err(_) => BusName::NoBus,
            },
            Err(_) => BusName::NoBus,
        }
    })
}

/// The platform-data dictionary the forward carries, from the env a
/// launcher sets: the activation token (`XDG_ACTIVATION_TOKEN`) and the
/// startup id (`DESKTOP_STARTUP_ID`). Exactly libcosmic's keys — the
/// wire is the compatibility surface across an upgrade, and an
/// old-served instance still reads them.
pub fn platform_data(
    activation_token: Option<String>,
    desktop_startup_id: Option<String>,
) -> std::collections::HashMap<&'static str, zbus::zvariant::Value<'static>> {
    let mut data = std::collections::HashMap::new();
    if let Some(token) = activation_token {
        data.insert("activation-token", zbus::zvariant::Value::Str(token.into()));
    }
    if let Some(startup_id) = desktop_startup_id {
        data.insert(
            "desktop-startup-id",
            zbus::zvariant::Value::Str(startup_id.into()),
        );
    }
    data
}

/// The second launch's half of the control bus (control-transport):
/// hand this launch's verb to the running instance through the
/// activation member and exit. The member is `ActivateAction` with
/// the verb's Display name and its forward words — exactly what
/// libcosmic's client sent (`DropTerm`'s `CosmicFlags::action` is
/// always `Some`, so the plain `Activate` member never fired for it).
/// The caller serializes its own verb into `action` and `args`; the
/// words are opaque here, so every frontend forwards through the same
/// member with its own CLI's serialization. Fire-and-forget: the
/// call's reply carries no payload, its success is the signal.
pub fn forward_to_running(action: &str, args: Vec<&str>) -> Result<(), zbus::Error> {
    // The throwaway-connection pattern of the queries: zbus needs a
    // runtime with io and time; a current-thread runtime is enough
    // for one synchronous-looking call. Its feature set arrives
    // through zbus's own tokio dependency.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| zbus::Error::Handshake(format!("no runtime: {err}")))?;
    runtime.block_on(async {
        let conn = zbus::connection::Builder::session()
            .map_err(|err| zbus::Error::Handshake(err.to_string()))?
            .build()
            .await?;
        let proxy = dbus_state::ActivationInterfaceProxy::new(
            &conn,
            dbus_state::BUS_NAME,
            dbus_state::OBJECT_PATH,
        )
        .await?;
        let data = platform_data(
            std::env::var("XDG_ACTIVATION_TOKEN").ok(),
            std::env::var("DESKTOP_STARTUP_ID").ok(),
        );
        // zbus 5 carries no default method timeout, so a wedged owner
        // (alive, name held, never answering — the stale-binary window
        // the refusal exists for) would hang this launch forever:
        // every keybind press blocks. Bound the wait; silence past the
        // deadline is the same refusal as a failed send. Found on the
        // gpui-scaffold walk against a SIGSTOPped holder (sf-4,
        // 2026-11-13); the bound applies to both frontends.
        let deadline = std::time::Duration::from_secs(FORWARD_DEADLINE_SECS);
        match tokio::time::timeout(deadline, proxy.activate_action(action, args, data)).await {
            Ok(result) => result,
            Err(_) => Err(zbus::Error::Handshake(format!(
                "no answer from the bus name owner within {FORWARD_DEADLINE_SECS} s"
            ))),
        }
    })
}

/// How long a second launch waits for the running instance to take its
/// verb before refusing (see [`forward_to_running`]): generous against
/// a busy instance answering in milliseconds, short against a wedged
/// one blocking every summon.
pub const FORWARD_DEADLINE_SECS: u64 = 5;

/// What a forward's result means for this launch, pure so the one
/// deliberate delta from libcosmic's second-launch behavior is
/// pinned headless: a delivered verb exits 0 (the contract's code),
/// and a name owned but unanswered — a stale binary mid-upgrade —
/// refuses with exit 1, where libcosmic fell through to a full
/// duplicate instance (two terminals, the applet talking to the
/// corpse).
pub enum ForwardOutcome {
    /// The running instance took the verb; this launch exits 0.
    Delivered,
    /// Nobody answered behind the owned name; this launch exits 1
    /// with the stale-binary note.
    Refused,
}

pub fn forward_outcome(result: &Result<(), zbus::Error>) -> ForwardOutcome {
    match result {
        Ok(()) => ForwardOutcome::Delivered,
        Err(_) => ForwardOutcome::Refused,
    }
}

// --- the mac control channel's address (macos-transport mt-1) -----------

/// The unix-socket address capacity `bind` can ever accept on macOS:
/// `sockaddr_un::sun_path` is 104 bytes including the NUL the kernel
/// appends, so a path at or over this length can never bind — the
/// resolver refuses it by name instead (SPEC-macos-transport
/// decision 2's sanity check).
const SOCKET_PATH_LIMIT: usize = 104;

/// Why [`socket_path`] refused to compose an address.
#[derive(Debug, PartialEq, Eq)]
pub enum SocketPathError {
    /// The composed path is this many bytes — at or over
    /// [`SOCKET_PATH_LIMIT`], so no `bind` could ever accept it
    /// (a hand-mangled `$TMPDIR`; the launch cannot own its control
    /// channel there).
    TooLong(usize),
}

impl std::fmt::Display for SocketPathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLong(len) => write!(
                f,
                "the socket path is {len} bytes, at or over the \
                 {SOCKET_PATH_LIMIT}-byte unix socket address limit"
            ),
        }
    }
}

impl std::error::Error for SocketPathError {}

/// The control socket's filename stem for this build's identity — the
/// socket twin of the [`dbus_state::BUS_NAME`] release/dev split: the
/// two identities coexist as two sockets, never contending for one
/// (the same two-slot rule `APP_ID`/`APP_ID.Dev` carries on Linux).
#[cfg(not(feature = "dev-identity"))]
const SOCKET_STEM: &str = "dropterm";
#[cfg(feature = "dev-identity")]
const SOCKET_STEM: &str = "dropterm-dev";

/// Resolve the mac control channel's address, pure so the truth table
/// is unit-testable on every OS (SPEC-macos-transport decision 2):
/// `$TMPDIR/dropterm[-dev].sock` — launchd's per-user scratch dir is
/// short enough for the socket limit and per-user already — falling
/// back to `/tmp/dropterm[-dev]-<uid>.sock` when `$TMPDIR` is unset
/// or empty, the uid scoping this user's slot in the shared sticky
/// `/tmp`. A composed path at or over [`SOCKET_PATH_LIMIT`] is
/// [`SocketPathError::TooLong`] — the caller refuses the launch with
/// that message rather than letting `bind` fail opaquely.
pub fn socket_path(tmpdir: Option<&str>, uid: u32) -> Result<std::path::PathBuf, SocketPathError> {
    let path = match tmpdir.filter(|dir| !dir.is_empty()) {
        Some(dir) => std::path::Path::new(dir).join(format!("{SOCKET_STEM}.sock")),
        None => std::path::Path::new("/tmp").join(format!("{SOCKET_STEM}-{uid}.sock")),
    };
    let len = path.as_os_str().len();
    if len >= SOCKET_PATH_LIMIT {
        return Err(SocketPathError::TooLong(len));
    }
    Ok(path)
}

/// The global a drop-down surface needs: the wlr layer-shell
/// protocol's single registry name (every published version 1–4 binds
/// through it; the version is negotiated at bind, not a separate
/// global).
const LAYER_SHELL_GLOBAL: &str = "zwlr_layer_shell_v1";

/// The docs page the unsupported error links: the known-issues row
/// explaining the verdict.
const UNSUPPORTED_DOCS_URL: &str = "https://l1br3-io.github.io/dropterm/known-issues/";

/// Which surface strategy this session's compositor satisfies (the
/// dispatch decision the startup probe hands the executor — the
/// layer-shell guard's verdict, extended from support-or-refuse to a
/// choice between two bootable surfaces): a registry that roundtripped
/// either advertises [`LAYER_SHELL_GLOBAL`] or it does not. The
/// refusal lives in the probe's error channel alone (no Wayland
/// connection at all), which [`unsupported_startup_error`] still
/// word-for-word reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The registry advertises [`LAYER_SHELL_GLOBAL`] (COSMIC, sway):
    /// the layer surface, unchanged.
    LayerShell,
    /// Wayland without the layer-shell global (GNOME on Debian, a
    /// sandbox, any layer-shell-less compositor): a plain
    /// xdg-toplevel window — positioned by the compositor, driven by
    /// the verbs.
    PlainWindow,
}

/// Decide the surface strategy from the registry's advertised global
/// names. Pure — no I/O — so the decision is unit-testable headless;
/// the frontend's probe feeds it the real registry's names.
pub fn verdict(globals: &[&str]) -> Verdict {
    if globals.contains(&LAYER_SHELL_GLOBAL) {
        Verdict::LayerShell
    } else {
        Verdict::PlainWindow
    }
}

/// The startup error for the probe's error channel — the only refusal
/// left: names the missing protocol and links the docs (the spec's
/// always-boundary). `reason` — present when the probe could not even
/// ask (no Wayland session, a broken connection) — rides along after
/// that text.
pub fn unsupported_startup_error(reason: Option<&str>) -> String {
    let mut msg = format!(
        "dropterm: this session offers no {LAYER_SHELL_GLOBAL} \
         (the Wayland layer-shell protocol a drop-down terminal's surface \
         needs), so DropTerm cannot start here; see {UNSUPPORTED_DOCS_URL}"
    );
    if let Some(reason) = reason {
        // write! into a String cannot fail; clippy::format_push_string
        // prefers it over push_str(&format!(..)).
        let _ = std::fmt::Write::write_fmt(&mut msg, format_args!(" (probe: {reason})"));
    }
    msg
}

/// libcosmic's debug escape hatch, kept (control-transport) and moved
/// here at gpui-scaffold Task 4 — both frontends' launch decisions
/// need it: `COSMIC_SINGLE_INSTANCE=false` (or `0`) runs this launch
/// as a plain instance — no forwarding, no name ownership, no applet
/// state — so a broken primary never blocks debugging a fresh one.
/// Read once per process: the launch decision and the served loop must
/// agree for the whole run.
pub fn single_instance_disabled() -> bool {
    static DISABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DISABLED.get_or_init(|| {
        std::env::var("COSMIC_SINGLE_INSTANCE")
            .is_ok_and(|value| value.to_lowercase() == "false" || value == "0")
    })
}

/// The bus half of `--is-visible` (moved from the libcosmic frontend's
/// `main.rs` at gpui-scaffold Task 4): `Some(visible)` when a running
/// instance answered, `None` when the name is unowned (no note owed)
/// or owned without the V1 interface (stale binary mid-upgrade — noted
/// on stderr). Query-only: nothing here activates or spawns the app,
/// so the flag can never summon the terminal.
pub fn query_visibility() -> Option<bool> {
    // zbus needs a runtime with io and time; a current-thread runtime
    // is enough for one synchronous-looking query. Its feature set
    // arrives through zbus's own tokio dependency.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    runtime.block_on(async {
        let conn = zbus::connection::Builder::session().ok()?.build().await.ok()?;
        let owned = zbus::fdo::DBusProxy::new(&conn)
            .await
            .ok()?
            .name_has_owner(crate::core::dbus_state::BUS_NAME.try_into().ok()?)
            .await
            .ok()?;
        if !owned {
            return None;
        }
        let read = async {
            crate::core::dbus_state::V1InterfaceProxy::new(
                &conn,
                crate::core::dbus_state::BUS_NAME,
                crate::core::dbus_state::OBJECT_PATH,
            )
            .await?
            .visible()
            .await
        };
        // The forward's own 5 s rule (FORWARD_DEADLINE_SECS, the
        // gpui-scaffold SIGSTOPped-owner finding) applied to the one
        // owner-directed wait it missed (ra-3): a wedged owner —
        // alive, name held, never answering — must not hang
        // `--is-visible` forever. Silence past the deadline is the
        // same "not visible" as a missing interface, with its own
        // note.
        let deadline = std::time::Duration::from_secs(FORWARD_DEADLINE_SECS);
        match tokio::time::timeout(deadline, read).await {
            Ok(Ok(visible)) => Some(visible),
            Ok(Err(_)) => {
                eprintln!(
                    "dropterm: bus name owned but the V1 state interface is missing (stale binary?); treating as not visible"
                );
                None
            }
            Err(_) => {
                eprintln!(
                    "dropterm: no answer from the bus name owner within {FORWARD_DEADLINE_SECS} s; treating as not visible"
                );
                None
            }
        }
    })
}

// --- the startup verdict's decision table (gnome-window Task 1) --------

#[cfg(test)]
mod verdict_tests {
    use super::*;

    #[test]
    fn the_verdict_picks_the_surface_strategy_from_the_registry() {
        // The dispatch decision's table (gnome-window Task 1): a
        // registry that roundtripped either advertises the layer-shell
        // global or it does not, and both are bootable Wayland sessions
        // — the refusal lives in the probe's error channel alone, never
        // in this function.
        let cases: &[(&str, &[&str], Verdict)] = &[
            // A COSMIC-like registry: layer-shell among the usual
            // globals.
            (
                "layer-shell advertised",
                &[
                    "wl_compositor",
                    "wl_shm",
                    "wl_seat",
                    "xdg_wm_base",
                    "zwlr_layer_shell_v1",
                    "zcosmic_toplevel_info_v1",
                ],
                Verdict::LayerShell,
            ),
            // A GNOME-like registry: everything a toplevel app needs,
            // but no layer-shell — the plain window's session.
            (
                "gnome-like registry without layer-shell",
                &[
                    "wl_compositor",
                    "wl_shm",
                    "wl_seat",
                    "xdg_wm_base",
                    "xdg_activation_v1",
                    "zwp_idle_inhibit_manager_v1",
                ],
                Verdict::PlainWindow,
            ),
            // Degenerate input class: the roundtrip yielded no globals
            // at all (a proxy registry, or a compositor mid-shutdown) —
            // still a roundtripped registry, so the plain window.
            ("empty registry", &[], Verdict::PlainWindow),
            // No real global's name contains the protocol's today;
            // these pin the equality contract against a substring
            // refactor.
            (
                "lookalike v1_debug",
                &["zwlr_layer_shell_v1_debug"],
                Verdict::PlainWindow,
            ),
            (
                "lookalike v2",
                &["zwlr_layer_shell_v2"],
                Verdict::PlainWindow,
            ),
            // A registry that lists the global twice still counts as
            // advertised — `contains` semantics, never a count, so a
            // count-based refactor fails here.
            (
                "duplicate layer-shell globals",
                &["zwlr_layer_shell_v1", "zwlr_layer_shell_v1"],
                Verdict::LayerShell,
            ),
        ];
        for (name, globals, expected) in cases {
            assert_eq!(verdict(globals), *expected, "case: {name}");
        }
    }

    #[test]
    fn the_unsupported_startup_error_names_the_protocol_and_links_the_docs() {
        // The spec's always-boundary: whatever the session, the error
        // names the missing protocol and points at the docs.
        let msg = unsupported_startup_error(None);
        assert!(msg.contains(LAYER_SHELL_GLOBAL));
        assert!(msg.contains(UNSUPPORTED_DOCS_URL));
    }

    #[test]
    fn the_unsupported_startup_error_carries_the_probe_reason_when_there_is_one() {
        // A session with no Wayland at all: the reason rides along,
        // and the protocol + docs boundary still holds.
        let msg = unsupported_startup_error(Some("no wayland socket"));
        assert!(msg.contains("no wayland socket"));
        assert!(msg.contains(LAYER_SHELL_GLOBAL));
        assert!(msg.contains(UNSUPPORTED_DOCS_URL));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- the second-launch forward's platform data (control-transport T2) ---

    #[test]
    fn platform_data_carries_both_env_tokens_when_present() {
        // libcosmic's client inserted exactly these two keys; the new
        // forward keeps them so an old-served instance across an
        // upgrade still sees the wire it knows.
        fn str_of<'a>(value: &'a zbus::zvariant::Value<'_>) -> Option<&'a str> {
            match value {
                zbus::zvariant::Value::Str(text) => Some(text.as_str()),
                _ => None,
            }
        }
        let data = platform_data(Some("token-42".to_string()), Some("startup-7".to_string()));
        assert_eq!(
            data.get("activation-token").and_then(str_of),
            Some("token-42")
        );
        assert_eq!(
            data.get("desktop-startup-id").and_then(str_of),
            Some("startup-7")
        );
        assert_eq!(data.len(), 2);
    }

    #[test]
    fn platform_data_is_empty_without_the_env_tokens() {
        assert!(platform_data(None, None).is_empty());
    }

    #[test]
    fn platform_data_carries_each_token_independently() {
        // Two independent arms: one token present must not leak the
        // other's key.
        fn str_of<'a>(value: &'a zbus::zvariant::Value<'_>) -> Option<&'a str> {
            match value {
                zbus::zvariant::Value::Str(text) => Some(text.as_str()),
                _ => None,
            }
        }
        let token_only = platform_data(Some("token-42".to_string()), None);
        assert_eq!(
            token_only.get("activation-token").and_then(str_of),
            Some("token-42")
        );
        assert!(!token_only.contains_key("desktop-startup-id"));

        let startup_only = platform_data(None, Some("startup-7".to_string()));
        assert!(!startup_only.contains_key("activation-token"));
        assert_eq!(
            startup_only.get("desktop-startup-id").and_then(str_of),
            Some("startup-7")
        );
    }

    #[test]
    fn a_delivered_forward_exits_zero_and_a_dead_owner_refuses() {
        // The pinned delta from libcosmic: Ok is the 0-exit delivery;
        // any error against the owned name refuses (exit 1), never a
        // duplicate instance.
        assert!(matches!(
            forward_outcome(&Ok(())),
            ForwardOutcome::Delivered
        ));
        assert!(matches!(
            forward_outcome(&Err(zbus::Error::Handshake("stale".into()))),
            ForwardOutcome::Refused
        ));
    }
}

#[cfg(test)]
mod socket_path_tests {
    use super::*;

    // --- $TMPDIR set (the launchd-managed normal case) ---

    #[test]
    fn tmpdir_set_names_the_identity_socket_under_it() {
        // launchd's $TMPDIR ends in a slash; the join must not double
        // it (mac's real /var/folders/.../T/ shape).
        let path =
            socket_path(Some("/var/folders/ab/cd/T/"), 501).expect("a sane $TMPDIR resolves");
        assert_eq!(
            path,
            std::path::PathBuf::from(format!("/var/folders/ab/cd/T/{SOCKET_STEM}.sock"))
        );
    }

    #[test]
    fn tmpdir_without_a_trailing_slash_resolves_the_same_address() {
        let path = socket_path(Some("/tmp"), 501).expect("a sane $TMPDIR resolves");
        assert_eq!(
            path,
            std::path::PathBuf::from(format!("/tmp/{SOCKET_STEM}.sock"))
        );
    }

    // --- $TMPDIR unset or empty (the fallback arm) ---

    #[test]
    fn tmpdir_unset_falls_back_to_the_uid_scoped_tmp_slot() {
        // The shared /tmp is sticky, so the uid is what scopes this
        // user's slot: two users' instances never contend.
        let path = socket_path(None, 501).expect("the fallback resolves");
        assert_eq!(
            path,
            std::path::PathBuf::from(format!("/tmp/{SOCKET_STEM}-501.sock"))
        );
    }

    #[test]
    fn tmpdir_empty_resolves_like_unset() {
        // An empty $TMPDIR names no directory; it is the unset case,
        // not a relative socket beside the cwd.
        assert_eq!(
            socket_path(Some(""), 501),
            socket_path(None, 501),
            "an empty $TMPDIR must take the fallback arm"
        );
    }

    // --- the identity split (the APP_ID/APP_ID.Dev pairing) ---

    #[cfg(not(feature = "dev-identity"))]
    #[test]
    fn release_identity_names_the_plain_socket() {
        // The pairing the two-identity rule carries: the release
        // identity's socket is the plain stem, and it is this build's
        // own APP_ID slot.
        assert_eq!(SOCKET_STEM, "dropterm");
        assert_eq!(crate::core::APP_ID, "io.github.l1br3_io.dropterm");
    }

    #[cfg(feature = "dev-identity")]
    #[test]
    fn dev_identity_names_the_dev_socket() {
        // The dev identity gets its own slot — its own socket file —
        // so release and dev instances coexist instead of contending
        // for one address.
        assert_eq!(SOCKET_STEM, "dropterm-dev");
        assert_eq!(crate::core::APP_ID, "io.github.l1br3_io.dropterm.Dev");
    }

    // --- the path-length sanity check (the ~104-byte bind limit) ---

    #[test]
    fn a_path_one_byte_under_the_limit_resolves() {
        // The boundary's pass side: the longest address bind accepts.
        let suffix = format!("/{SOCKET_STEM}.sock");
        let base = "a".repeat(SOCKET_PATH_LIMIT - suffix.len() - 1);
        assert!(socket_path(Some(&base), 501).is_ok());
    }

    #[test]
    fn a_path_at_the_limit_is_refused_by_length() {
        // The boundary's refuse side, and the absurd case in one: a
        // hand-mangled $TMPDIR composing an unbindable address is
        // refused with the length named, never an opaque bind error
        // later.
        let suffix = format!("/{SOCKET_STEM}.sock");
        let base = "a".repeat(SOCKET_PATH_LIMIT - suffix.len());
        assert_eq!(
            socket_path(Some(&base), 501),
            Err(SocketPathError::TooLong(SOCKET_PATH_LIMIT))
        );
        let absurd = "a".repeat(300);
        assert_eq!(
            socket_path(Some(&absurd), 501),
            Err(SocketPathError::TooLong(300 + suffix.len()))
        );
    }

    #[test]
    fn the_fallback_arm_can_never_refuse_by_length() {
        // /tmp plus the stem, uid, and .sock is a few dozen bytes —
        // the fallback is always bindable, so the length refusal can
        // only ever name a $TMPDIR the environment set.
        for uid in [0, 501, u32::MAX] {
            assert!(socket_path(None, uid).is_ok());
        }
    }
}
