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

/// [`socket_path`] against the real environment: launchd's `$TMPDIR`
/// and this process's uid. Mac only — the socket is the mac control
/// channel's binding.
#[cfg(target_os = "macos")]
pub fn socket_path_from_env() -> Result<std::path::PathBuf, SocketPathError> {
    // SAFETY: getuid only reads the process's own identity; it
    // modifies no state and cannot fail.
    let uid = unsafe { libc::getuid() };
    socket_path(std::env::var("TMPDIR").ok().as_deref(), uid)
}

/// What a bind at the control socket's path found (SPEC
/// decision 3's single-instance rule: the bind IS the ownership):
/// the probe is the socket twin of [`bus_name_status`], asked once
/// per launch before any surface exists.
#[cfg(target_os = "macos")]
pub enum SocketProbe {
    /// Nobody was bound: this launch owns the control channel, and
    /// the returned listener is already bound — serve on it, never
    /// re-bind (no window between the probe and the serve for a
    /// second launch to slip into).
    Owner(std::os::unix::net::UnixListener),
    /// A live owner answered the probe's connect: this launch is a
    /// second launch and forwards (never a duplicate instance).
    Live,
    /// The socket file exists but nobody answers — the owner crashed.
    /// The recovery (unlink and rebind) is the caller's.
    Stale,
}

/// Ask the control socket's path who owns it: bind, and the bind
/// itself is the ownership; a taken address is decided by whether a
/// live listener answers behind it. Every bind failure other than a
/// taken address (a missing parent directory, permissions) is the
/// caller's error to report — not a forward-or-serve verdict. The
/// bound socket file is tightened to user-only: launchd's `$TMPDIR`
/// is per-user already, but the `/tmp` fallback lives beside every
/// account on the machine, and connect permission on a unix socket
/// is file permission.
#[cfg(target_os = "macos")]
pub fn probe_socket(path: &std::path::Path) -> std::io::Result<SocketProbe> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    let listener = match UnixListener::bind(path) {
        Ok(listener) => listener,
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
            // A connect decides Live from Stale: a listener present
            // completes the connect from its backlog even wedged
            // (the forward's own deadline bounds that case), a
            // crashed owner's leftover file refuses it.
            return Ok(match UnixStream::connect(path) {
                Ok(_answered) => SocketProbe::Live,
                Err(_) => SocketProbe::Stale,
            });
        }
        Err(err) => return Err(err),
    };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(SocketProbe::Owner(listener))
}

/// The p2p server guid the control socket serves its handshake under
/// — the `dbus_state` wire harness's own pattern (a connection
/// identifier, not a secret; the 0600 socket file is the access
/// boundary).
#[cfg(target_os = "macos")]
const SOCKET_SERVER_GUID: &str = "7c1e9a4b2d8f4e0ca6b5d3f7e2a8c4d1";

/// Serve one accepted client on the control socket: both interfaces
/// at the one object path over a p2p connection — the wire-test
/// harness's per-connection shape (`dbus_state.rs`), promoted from
/// socketpair to production. Each connection gets its own interface
/// instances; the V1 getters share the one state, and every
/// connection's activation feeds the one channel.
#[cfg(target_os = "macos")]
pub async fn serve_socket_stream(
    stream: tokio::net::UnixStream,
    state: std::sync::Arc<std::sync::Mutex<dbus_state::State>>,
    verbs: tokio::sync::mpsc::Sender<dbus_state::Forwarded>,
) -> zbus::Result<zbus::Connection> {
    let guid: zbus::Guid = SOCKET_SERVER_GUID
        .parse()
        .expect("the fixed server guid is valid hex");
    zbus::connection::Builder::unix_stream(stream)
        .server(guid)?
        .p2p()
        .serve_at(dbus_state::OBJECT_PATH, dbus_state::V1::new(state))?
        .serve_at(dbus_state::OBJECT_PATH, dbus_state::Activation::new(verbs))?
        .build()
        .await
}

/// The client half of the control socket: connect and complete the
/// p2p handshake — the one connection every second-launch ask (a
/// forward, an `--is-visible` read) speaks through, the socket twin
/// of the session-bus connection the same asks ride on Linux.
#[cfg(target_os = "macos")]
pub async fn connect_socket(path: &std::path::Path) -> zbus::Result<zbus::Connection> {
    let stream = tokio::net::UnixStream::connect(path).await?;
    zbus::connection::Builder::unix_stream(stream)
        .p2p()
        .build()
        .await
}

/// The socket twin of [`forward_to_running`] (mt-3): hand this
/// launch's verb to the owner behind the path through the same
/// activation member and the same proxies, over the p2p connection.
/// The platform-data dictionary rides empty (SPEC decision 4 — the
/// XDG tokens do not exist on mac; the member's shape stays intact),
/// and the 5 s deadline wraps the connect and the handshake too, not
/// just the call: the wedged owner this bound exists for never
/// answers the handshake any more than the call.
#[cfg(target_os = "macos")]
pub fn forward_to_running_socket(
    path: &std::path::Path,
    action: &str,
    args: Vec<&str>,
) -> Result<(), zbus::Error> {
    // The throwaway-runtime pattern of the bus half: one
    // synchronous-looking call.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| zbus::Error::Handshake(format!("no runtime: {err}")))?;
    runtime.block_on(forward_within(
        path,
        action,
        args,
        std::time::Duration::from_secs(FORWARD_DEADLINE_SECS),
    ))
}

/// The deadline-parameterized half the wedged-owner pin drives with
/// a short bound (mt-4): the shipped forward always runs the
/// [`FORWARD_DEADLINE_SECS`] bound, pinned beside the test.
async fn forward_within(
    path: &std::path::Path,
    action: &str,
    args: Vec<&str>,
    deadline: std::time::Duration,
) -> Result<(), zbus::Error> {
    {
        let sent = async {
            let conn = connect_socket(path).await?;
            let proxy = dbus_state::ActivationInterfaceProxy::new(
                &conn,
                dbus_state::BUS_NAME,
                dbus_state::OBJECT_PATH,
            )
            .await?;
            proxy
                .activate_action(action, args, std::collections::HashMap::new())
                .await
        };
        match tokio::time::timeout(deadline, sent).await {
            Ok(result) => result,
            Err(_) => Err(zbus::Error::Handshake(format!(
                "no answer from the control socket owner within {FORWARD_DEADLINE_SECS} s"
            ))),
        }
    }
}

/// The socket twin of [`query_visibility`] (mt-3): `Some(visible)`
/// when the owner answered, `None` when nobody listens (no note
/// owed — the not-running truth), when the handshake or the read
/// fails past a live connect (stale binary, noted), or when silence
/// passes the forward's own 5 s deadline (wedged owner, noted).
/// Query-only: nothing here summons the terminal.
#[cfg(target_os = "macos")]
pub fn query_visibility_socket(path: &std::path::Path) -> Option<bool> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    runtime.block_on(async {
        let deadline = std::time::Duration::from_secs(FORWARD_DEADLINE_SECS);
        // Stage one, bounded: the connect itself. An immediate
        // failure is the not-running answer — silent, the bus twin's
        // unowned-name row; a hang past the deadline is the wedged
        // owner.
        let conn = if let Ok(conn) = tokio::time::timeout(deadline, connect_socket(path)).await {
            conn.ok()?
        } else {
            eprintln!(
                "dropterm: no answer from the control socket owner within \
                 {FORWARD_DEADLINE_SECS} s; treating as not visible"
            );
            return None;
        };
        // Stage two, bounded: the read, with the deadline the bus
        // twin applies at this same seam.
        let read = async {
            dbus_state::V1InterfaceProxy::new(&conn, dbus_state::BUS_NAME, dbus_state::OBJECT_PATH)
                .await?
                .visible()
                .await
        };
        match tokio::time::timeout(deadline, read).await {
            Ok(Ok(visible)) => Some(visible),
            Ok(Err(_)) => {
                eprintln!(
                    "dropterm: the control socket answered without the V1 state \
                     interface (stale binary?); treating as not visible"
                );
                None
            }
            Err(_) => {
                eprintln!(
                    "dropterm: no answer from the control socket owner within \
                     {FORWARD_DEADLINE_SECS} s; treating as not visible"
                );
                None
            }
        }
    })
}

/// Recover a stale control socket (SPEC decision 3, the crashed
/// owner's row): the probe already verified nobody answers behind the
/// path, so the lingering file is a corpse's — unlink it and retake
/// the slot with the probe's own hardening. The unlink never follows
/// a symlink (a planted link goes itself, not its target), and the
/// directory the resolver chose is this user's own.
#[cfg(target_os = "macos")]
pub fn recover_stale_socket(
    path: &std::path::Path,
) -> std::io::Result<std::os::unix::net::UnixListener> {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        // Already gone — another launch recovered first; the rebind
        // below is the whole story.
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    match probe_socket(path) {
        Ok(SocketProbe::Owner(listener)) => Ok(listener),
        // Somebody retook the slot inside the recovery's window: a
        // refusal a human retry resolves, never a silent second
        // instance.
        Ok(_) => Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            "the control socket was retaken while recovering",
        )),
        Err(err) => Err(err),
    }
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

// --- the mac control channel's socket halves (macos-transport mt-2) ------

#[cfg(all(test, target_os = "macos"))]
mod socket_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Bounded so a broken socket path fails the test instead of
    /// hanging it (the wire tests' own rule).
    const SOCKET_TEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

    /// zbus's p2p support needs the tokio feature set (rt, net, time)
    /// that arrives through zbus itself — build the runtime explicitly
    /// instead of `#[tokio::test]` (the `dbus_state` wire tests' note).
    fn current_thread_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
    }

    /// A per-test socket path under the real temp dir, removed on
    /// drop so a failed test cannot leak a live listener's file.
    struct TempSocket(std::path::PathBuf);

    impl TempSocket {
        fn new(tag: &str) -> Self {
            static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Self(std::env::temp_dir().join(format!(
                "dropterm-mt-sock-{tag}-{}-{seq}.sock",
                std::process::id()
            )))
        }
    }

    impl Drop for TempSocket {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn the_socket_serves_both_interfaces_to_a_real_client() {
        // The wire harness promoted (mt-2's acceptance): the same V1
        // and activation interfaces the wire tests serve over a
        // socketpair, here over a real bound-and-connected unix socket
        // — a client proxy reads the served state and a forward lands
        // as its message, both through the one socket.
        current_thread_runtime().block_on(async {
            tokio::time::timeout(SOCKET_TEST_TIMEOUT, async {
                let sock = TempSocket::new("serve");
                let listener =
                    tokio::net::UnixListener::bind(&sock.0).expect("bind the temp socket");
                let state = Arc::new(Mutex::new(dbus_state::State {
                    visible: true,
                    tab_count: 2,
                }));
                let (tx, mut rx) = tokio::sync::mpsc::channel(dbus_state::FORWARD_CAPACITY);
                let server = tokio::spawn(async move {
                    let (stream, _) = listener.accept().await.expect("accept the client");
                    serve_socket_stream(stream, state, tx).await
                });
                let client = connect_socket(&sock.0)
                    .await
                    .expect("the client half connects and handshakes");

                let v1 = dbus_state::V1InterfaceProxy::new(
                    &client,
                    dbus_state::BUS_NAME,
                    dbus_state::OBJECT_PATH,
                )
                .await
                .expect("V1 proxy over the socket");
                assert_eq!(v1.visible().await, Ok(true));
                assert_eq!(v1.tab_count().await, Ok(2));

                let activation = dbus_state::ActivationInterfaceProxy::new(
                    &client,
                    dbus_state::BUS_NAME,
                    dbus_state::OBJECT_PATH,
                )
                .await
                .expect("activation proxy over the socket");
                activation
                    .activate_action("toggle", vec![], std::collections::HashMap::new())
                    .await
                    .expect("activate_action over the socket");
                assert_eq!(
                    rx.recv().await,
                    Some(dbus_state::Forwarded::ActivateAction {
                        action: "toggle".to_string(),
                        args: vec![]
                    })
                );
                // The served connection closes with the test's scope.
                let _ = server
                    .await
                    .expect("server task joins")
                    .expect("the served connection built");
            })
            .await
            .expect("socket test timed out");
        });
    }

    #[test]
    fn the_probe_owns_a_free_socket_and_marks_it_private() {
        // The ownership rule's first arm, plus the one hardening the
        // /tmp fallback needs: the bound socket file is this user
        // only, so another account cannot connect even where the
        // directory is traversable.
        use std::os::unix::fs::PermissionsExt;
        let sock = TempSocket::new("probe");
        let SocketProbe::Owner(listener) = probe_socket(&sock.0).expect("a free path must bind")
        else {
            panic!("a free path must be owned, not probed live or stale");
        };
        let mode = std::fs::metadata(&sock.0)
            .expect("the bound socket file")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "the control socket is user-only");

        // A live listener behind the path: the second launch's probe
        // must see it and forward (never a duplicate instance).
        assert!(matches!(probe_socket(&sock.0), Ok(SocketProbe::Live)));

        // The owner died with the file lingering: nobody answers, so
        // the path is stale — the unlink-and-rebind case (mt-3's
        // recovery).
        drop(listener);
        assert!(matches!(probe_socket(&sock.0), Ok(SocketProbe::Stale)));
    }

    #[test]
    fn a_probe_error_other_than_a_taken_name_propagates() {
        // Only "the address is taken" is a decision; every other bind
        // failure (here: no such directory) is the caller's error to
        // report, not a forward-or-serve verdict.
        let missing = std::env::temp_dir().join("dropterm-mt-no-such-dir/dropterm.sock");
        assert!(probe_socket(&missing).is_err());
    }

    /// A multi-thread runtime for the peers: its workers keep a
    /// spawned serve task alive after `block_on` returns, so the
    /// sync client halves can run their own runtimes against it —
    /// the production shape (the service thread's runtime beside the
    /// caller's).
    fn peer_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("peer runtime")
    }

    /// Serve a real peer at a temp socket and hand back its address
    /// plus the forwarded-verb channel — the shape the client half's
    /// tests share. Call inside a runtime context (it spawns).
    fn served_peer(
        state: Arc<Mutex<dbus_state::State>>,
    ) -> (
        TempSocket,
        tokio::sync::mpsc::Receiver<dbus_state::Forwarded>,
    ) {
        let sock = TempSocket::new("peer");
        let listener = tokio::net::UnixListener::bind(&sock.0).expect("bind the temp socket");
        let (tx, rx) = tokio::sync::mpsc::channel(dbus_state::FORWARD_CAPACITY);
        tokio::spawn(async move {
            // The production shape: every client gets its own served
            // connection, and each is held for the peer's lifetime —
            // dropping a zbus connection closes its socket out from
            // under the client (the failure this harness's first cut
            // taught).
            let mut held = Vec::new();
            while let Ok((stream, _)) = listener.accept().await {
                if let Ok(conn) = serve_socket_stream(stream, Arc::clone(&state), tx.clone()).await
                {
                    held.push(conn);
                }
            }
        });
        (sock, rx)
    }

    #[test]
    fn a_forward_over_the_socket_delivers_the_verb() {
        // The second launch's half (mt-3's acceptance): the verb
        // rides the same activation member over the socket, the
        // receiving instance sees exactly what the forward sent, and
        // the unchanged outcome decision maps delivery to exit 0.
        let runtime = peer_runtime();
        let (sock, mut rx) = runtime.block_on(async { served_peer(visible_off()) });
        let result = forward_to_running_socket(&sock.0, "toggle", vec![]);
        assert_eq!(result, Ok(()));
        runtime.block_on(async {
            tokio::time::timeout(SOCKET_TEST_TIMEOUT, async {
                assert_eq!(
                    rx.recv().await,
                    Some(dbus_state::Forwarded::ActivateAction {
                        action: "toggle".to_string(),
                        args: vec![]
                    })
                );
            })
            .await
            .expect("socket test timed out");
        });
        // The exit code flows through the unchanged decision.
        assert!(matches!(
            forward_outcome(&Ok(())),
            ForwardOutcome::Delivered
        ));
    }

    #[test]
    fn the_visibility_query_reads_the_served_state_over_the_socket() {
        // The `--is-visible` truth table over the socket: a served
        // instance answers its live state (both rows), and the exit
        // codes flow through the unchanged decision — 0 shown, 1
        // hidden.
        let runtime = peer_runtime();
        let state = visible_on();
        let (sock, _rx) = runtime.block_on(async { served_peer(Arc::clone(&state)) });
        assert_eq!(query_visibility_socket(&sock.0), Some(true));
        *state.lock().expect("state lock") = dbus_state::State {
            visible: false,
            tab_count: 1,
        };
        assert_eq!(query_visibility_socket(&sock.0), Some(false));
        assert_eq!(dbus_state::is_visible_decision(Some(true)), (true, 0));
        assert_eq!(dbus_state::is_visible_decision(Some(false)), (false, 1));
    }

    #[test]
    fn the_visibility_query_answers_not_running_when_nobody_listens() {
        // No listener at all: the not-running row, silently — no note
        // owed (the bus twin's unowned-name case), and the exit code
        // is the decision's 1.
        let sock = TempSocket::new("nobody");
        assert_eq!(query_visibility_socket(&sock.0), None);
        assert_eq!(dbus_state::is_visible_decision(None), (false, 1));
    }

    #[test]
    fn a_stale_socket_is_recovered_by_unlink_and_rebind() {
        // The crashed-owner case (decision 3): the file lingers, the
        // probe said Stale, and the recovery takes the slot back —
        // the kill -9-then-relaunch row, with the recovered slot
        // itself recoverable again.
        let sock = TempSocket::new("stale");
        let owner = std::os::unix::net::UnixListener::bind(&sock.0).expect("the first owner binds");
        drop(owner); // crashes: the file lingers, nobody answers
        assert!(matches!(probe_socket(&sock.0), Ok(SocketProbe::Stale)));
        let rebound = recover_stale_socket(&sock.0).expect("the stale slot is retaken");
        drop(rebound);
        assert!(matches!(probe_socket(&sock.0), Ok(SocketProbe::Stale)));
        assert!(recover_stale_socket(&sock.0).is_ok());
    }

    fn visible_off() -> Arc<Mutex<dbus_state::State>> {
        Arc::new(Mutex::new(dbus_state::State {
            visible: false,
            tab_count: 0,
        }))
    }

    fn visible_on() -> Arc<Mutex<dbus_state::State>> {
        Arc::new(Mutex::new(dbus_state::State {
            visible: true,
            tab_count: 1,
        }))
    }

    #[test]
    fn a_wedged_owner_refuses_past_the_deadline() {
        // The sf-4 finding's socket twin (mt-4's acceptance): the
        // peer's listener takes our connect into its backlog and
        // never answers the handshake — silence past the deadline is
        // the refusal, and the bound the shipped forward runs is the
        // five seconds the contract names, pinned beside it.
        let sock = TempSocket::new("wedged");
        let black_hole =
            std::os::unix::net::UnixListener::bind(&sock.0).expect("the wedged owner binds");
        current_thread_runtime().block_on(async {
            tokio::time::timeout(SOCKET_TEST_TIMEOUT, async {
                let short = std::time::Duration::from_millis(300);
                let result = forward_within(&sock.0, "toggle", vec![], short).await;
                assert!(
                    matches!(result, Err(zbus::Error::Handshake(_))),
                    "silence past the deadline is the refusal, got {result:?}"
                );
            })
            .await
            .expect("the deadline must bound a wedged owner");
        });
        // The refusal is exit 1 through the unchanged outcome
        // decision — the same call main runs.
        assert!(matches!(
            forward_outcome(&Err(zbus::Error::Handshake("wedged".into()))),
            ForwardOutcome::Refused
        ));
        // And the bound itself: five seconds, the stale-binary window
        // the Linux walks measured against.
        assert_eq!(FORWARD_DEADLINE_SECS, 5);
        drop(black_hole);
    }
}
