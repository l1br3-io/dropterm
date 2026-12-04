// SPDX-License-Identifier: GPL-3.0-only

//! The startup transport's halves, shared by both frontends: the
//! bus-name ownership decision, the second-launch forward through the
//! activation member, the forward's outcome decision, the
//! platform-data dictionary (moved from the frontend's `main.rs`
//! beside the contract they serve — both frontends serve the same
//! activation shape, so the halves live where the contract does), and
//! the startup decision in its pure halves: which display server the
//! session names, the verdict a Wayland registry earns, and the
//! dispatch from one to the other with its two refusals. The registry
//! probe itself is the frontend's, a wayland-client connection it
//! wires its own way.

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

/// The control socket's types per system (windows-transport, W20):
/// tokio's on mac — the serve loop's accept and the builder's
/// `unix_stream` take them — and `uds_windows`'s on Windows, where
/// tokio has no unix socket types (zbus fact 5) and
/// `Builder::async_io_unix_stream` takes the raw socket and wraps
/// it itself (connection/builder.rs:747).
#[cfg(target_os = "macos")]
pub type ControlListener = std::os::unix::net::UnixListener;
#[cfg(target_os = "windows")]
pub type ControlListener = uds_windows::UnixListener;
#[cfg(target_os = "macos")]
pub type ControlStream = tokio::net::UnixStream;
#[cfg(target_os = "windows")]
pub type ControlStream = uds_windows::UnixStream;

/// What a bind at the control socket's path found (SPEC
/// decision 3's single-instance rule: the bind IS the ownership):
/// the probe is the socket twin of [`bus_name_status`], asked once
/// per launch before any surface exists.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub enum SocketProbe {
    /// Nobody was bound: this launch owns the control channel, and
    /// the returned listener is already bound — serve on it, never
    /// re-bind (no window between the probe and the serve for a
    /// second launch to slip into).
    Owner(ControlListener),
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
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn probe_socket(path: &std::path::Path) -> std::io::Result<SocketProbe> {
    // The socket types per system: the same names both sides
    // (bind, connect, accept), so the probe's body is one text.
    #[cfg(target_os = "macos")]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(target_os = "macos")]
    use std::os::unix::net::{UnixListener, UnixStream};
    #[cfg(target_os = "windows")]
    use uds_windows::{UnixListener, UnixStream};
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
    // The 0600 chmod is mac's (the socket file is the access
    // boundary there); Windows has no file mode for sockets (spec
    // fact 8) — the folder is the protection, and P38's answer
    // documents its limit.
    #[cfg(target_os = "macos")]
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(SocketProbe::Owner(listener))
}

/// The p2p server guid the control socket serves its handshake under
/// — the `dbus_state` wire harness's own pattern (a connection
/// identifier, not a secret; the 0600 socket file is the access
/// boundary).
#[cfg(any(target_os = "macos", target_os = "windows"))]
const SOCKET_SERVER_GUID: &str = "7c1e9a4b2d8f4e0ca6b5d3f7e2a8c4d1";

/// Serve one accepted client on the control socket: both interfaces
/// at the one object path over a p2p connection — the wire-test
/// harness's per-connection shape (`dbus_state.rs`), promoted from
/// socketpair to production. Each connection gets its own interface
/// instances; the V1 getters share the one state, and every
/// connection's activation feeds the one channel.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub async fn serve_socket_stream(
    stream: ControlStream,
    state: std::sync::Arc<std::sync::Mutex<dbus_state::State>>,
    verbs: tokio::sync::mpsc::Sender<dbus_state::Forwarded>,
) -> zbus::Result<zbus::Connection> {
    let guid: zbus::Guid = SOCKET_SERVER_GUID
        .parse()
        .expect("the fixed server guid is valid hex");
    // The builder's stream entry per system: tokio's stream on
    // mac; the raw uds_windows stream on Windows, which zbus wraps
    // itself (`async_io_unix_stream`'s `Async::new`).
    #[cfg(target_os = "macos")]
    let builder = zbus::connection::Builder::unix_stream(stream).server(guid)?;
    #[cfg(target_os = "windows")]
    let builder = zbus::connection::Builder::async_io_unix_stream(stream).server(guid)?;
    builder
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
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub async fn connect_socket(path: &std::path::Path) -> zbus::Result<zbus::Connection> {
    // The connect is blocking on Windows — a bounded one-call ask
    // (the forward's deadline wraps it) — so it rides
    // spawn_blocking off the async thread.
    #[cfg(target_os = "macos")]
    let stream = tokio::net::UnixStream::connect(path).await?;
    #[cfg(target_os = "windows")]
    let stream = {
        let path = path.to_path_buf();
        tokio::task::spawn_blocking(move || uds_windows::UnixStream::connect(path))
            .await
            .expect("the connect thread joins")?
    };
    #[cfg(target_os = "macos")]
    let builder = zbus::connection::Builder::unix_stream(stream);
    #[cfg(target_os = "windows")]
    let builder = zbus::connection::Builder::async_io_unix_stream(stream);
    builder.p2p().build().await
}

/// The socket twin of [`forward_to_running`] (mt-3): hand this
/// launch's verb to the owner behind the path through the same
/// activation member and the same proxies, over the p2p connection.
/// The platform-data dictionary rides empty (SPEC decision 4 — the
/// XDG tokens do not exist on mac; the member's shape stays intact),
/// and the 5 s deadline wraps the connect and the handshake too, not
/// just the call: the wedged owner this bound exists for never
/// answers the handshake any more than the call.
#[cfg(any(target_os = "macos", target_os = "windows"))]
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
/// [`FORWARD_DEADLINE_SECS`] bound, pinned beside the test. The
/// socket road's own, like everything it names: ungated, Linux
/// builds the helper and finds no `connect_socket`.
#[cfg(any(target_os = "macos", target_os = "windows"))]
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
#[cfg(any(target_os = "macos", target_os = "windows"))]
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
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn recover_stale_socket(path: &std::path::Path) -> std::io::Result<ControlListener> {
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

/// The docs page both refusals link: the known-issues rows that
/// explain them.
const UNSUPPORTED_DOCS_URL: &str = "https://l1br3-io.github.io/dropterm/docs/known-issues/";

/// Which surface strategy this session's compositor satisfies (the
/// dispatch decision the startup probe hands the executor — the
/// layer-shell guard's verdict, extended from support-or-refuse to a
/// choice between bootable surfaces): on Wayland, a registry that
/// roundtripped either advertises [`LAYER_SHELL_GLOBAL`] or it does
/// not; an X11 session is the third. The refusals are not verdicts:
/// [`dispatch`] reports a session that names no display server, or a
/// Wayland display the probe cannot reach, as a [`Refusal`].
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
    /// An X11 session, one that names no Wayland display and names an
    /// X display. The window is [`Verdict::PlainWindow`]'s, on GPUI's
    /// X11 backend, and the executor gives it the same translation.
    /// It is a verdict of its own because the backend is visible
    /// outside the executor: the clipboard seam routes on it, since
    /// X11 has no data-control protocol to ride.
    X11Window,
    /// Windows: a plain toplevel window on GPUI's Windows backend,
    /// driven by the same verbs — the third binding's platform
    /// (windows-boot, P45). The drop-down shape is
    /// `windows-surface`'s; until then it is an ordinary window at
    /// the primary monitor's top-left.
    Windows,
}

impl Verdict {
    /// Whether this surface is a toplevel in window mode: no slide,
    /// no measuring pass, and the close hook armed. Both backends'
    /// window verdicts answer true. Exhaustive on purpose: a fourth
    /// verdict has to say which side it is on.
    pub fn is_window_mode(self) -> bool {
        match self {
            Verdict::LayerShell | Verdict::Windows => false,
            // The drop-down is its own shape (windows-surface, P54):
            // the slide draws and the plain-mode inputs unpin, the
            // two window-mode keys on this answer.
            Verdict::PlainWindow | Verdict::X11Window => true,
        }
    }

    /// Whether the session's window manager can ask this surface to
    /// close: a toplevel carries the compositor's close request (the
    /// frame's X button, alt-F4), and the app answers it with a hide;
    /// a layer surface is never framed, so no request ever reaches it.
    /// Exhaustive on purpose: a new verdict has to say which side it
    /// falls on.
    pub fn hides_on_window_close(self) -> bool {
        match self {
            Verdict::LayerShell => false,
            // The same ordinary window: a title bar's close ask
            // reaches it and the app answers with a hide. The
            // drop-down keeps the hook armed too (windows-surface,
            // P54): Alt+F4 hides it instead of destroying the
            // surface under the machine's feet.
            Verdict::PlainWindow | Verdict::X11Window | Verdict::Windows => true,
        }
    }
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

/// Which display server the session names, read the way GPUI's own
/// `select_backend` reads it (gpui-pre-linux 0.3.12,
/// `src/linux/display_connection.rs:23`): Wayland when
/// `WAYLAND_DISPLAY` is set and non-empty, else X11 when `DISPLAY`
/// is. The dispatch has to connect where GPUI will, so it asks the
/// same two variables in the same order and never infers a backend
/// from a connection that happened to succeed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    Wayland,
    X11,
    /// Neither variable names a display: the one unbootable session.
    None,
}

/// Pure, so the decision is a table test: no I/O, the caller reads
/// the environment. "Set" means non-empty, and whitespace counts as
/// set, because GPUI tests emptiness alone.
pub fn detect_session(
    wayland_display: Option<&std::ffi::OsStr>,
    x11_display: Option<&std::ffi::OsStr>,
) -> Session {
    let is_set = |value: Option<&std::ffi::OsStr>| value.is_some_and(|value| !value.is_empty());
    if is_set(wayland_display) {
        Session::Wayland
    } else if is_set(x11_display) {
        Session::X11
    } else {
        Session::None
    }
}

/// Why the dispatch refused to boot this session. Each is one line on
/// stderr, then exit 1; neither is a verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Neither `WAYLAND_DISPLAY` nor `DISPLAY` names a display server.
    NoDisplay,
    /// `WAYLAND_DISPLAY` names a display, but the registry probe could
    /// not reach it.
    UnreachableWaylandDisplay {
        /// The probe's own reason.
        reason: String,
    },
}

impl Refusal {
    /// The line to print before exit 1. Each names its cause, so a
    /// person on a console can tell a session with no display server
    /// from a Wayland display that is down, and each links the
    /// known-issues page.
    pub fn message(&self) -> String {
        match self {
            Refusal::NoDisplay => format!(
                "dropterm: this session names no display server (WAYLAND_DISPLAY and DISPLAY \
                 are both unset or empty), so DropTerm cannot start here; see \
                 {UNSUPPORTED_DOCS_URL}"
            ),
            Refusal::UnreachableWaylandDisplay { reason } => format!(
                "dropterm: WAYLAND_DISPLAY names a display DropTerm cannot reach (probe: \
                 {reason}), so DropTerm cannot start here; see {UNSUPPORTED_DOCS_URL}"
            ),
        }
    }
}

/// The dispatch: the surface strategy a session boots under, from the
/// session and the Wayland registry probe. Pure in the session. The
/// probe runs on the Wayland arm alone, and once: an X11 session is
/// decided by its variable and connects nowhere until GPUI does, and
/// a session naming no display has nothing to probe.
pub fn dispatch(
    session: Session,
    probe: impl FnOnce() -> Result<Verdict, String>,
) -> Result<Verdict, Refusal> {
    match session {
        Session::Wayland => probe().map_err(|reason| Refusal::UnreachableWaylandDisplay { reason }),
        Session::X11 => Ok(Verdict::X11Window),
        Session::None => Err(Refusal::NoDisplay),
    }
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
}

// --- the session decision and the dispatch (x11-window Task 4) --------

#[cfg(test)]
mod session_tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn the_session_follows_the_two_variables_the_way_gpui_reads_them() {
        // GPUI's `select_backend` picks Wayland when WAYLAND_DISPLAY is
        // set and non-empty, else X11 when DISPLAY is. The dispatch
        // reads the same two in the same order, so it connects where
        // GPUI will. The nine cases are every pairing of set, empty,
        // and unset.
        use Variable::{Empty, Set, Unset};
        let cases: &[(&str, Variable, Variable, Session)] = &[
            (
                "both set, every XWayland desktop",
                Set,
                Set,
                Session::Wayland,
            ),
            ("wayland set, display empty", Set, Empty, Session::Wayland),
            ("wayland set, display unset", Set, Unset, Session::Wayland),
            ("wayland empty, display set", Empty, Set, Session::X11),
            ("both empty", Empty, Empty, Session::None),
            ("wayland empty, display unset", Empty, Unset, Session::None),
            ("wayland unset, display set", Unset, Set, Session::X11),
            ("wayland unset, display empty", Unset, Empty, Session::None),
            ("both unset", Unset, Unset, Session::None),
        ];
        for (name, wayland_display, x11_display, session) in cases {
            assert_eq!(
                detect_session(wayland_display.get(), x11_display.get()),
                *session,
                "{name}"
            );
        }
    }

    #[test]
    fn a_whitespace_wayland_display_still_counts_as_set() {
        // GPUI tests emptiness alone, so whitespace is a value. The
        // dispatch must not be stricter than the backend it predicts.
        assert_eq!(
            detect_session(Some(OsStr::new(" ")), Some(OsStr::new(":0"))),
            Session::Wayland
        );
    }

    #[test]
    fn an_x11_session_yields_the_x11_window_and_runs_no_probe() {
        // No X11 connect probe. A `DISPLAY` that names an unreachable
        // server is GPUI's own startup panic, before any window
        // exists. The closure panics if the dispatch runs it.
        let verdict = dispatch(Session::X11, || panic!("the X11 arm runs no probe"));
        assert_eq!(verdict, Ok(Verdict::X11Window));
    }

    #[test]
    fn a_wayland_session_is_whatever_its_probe_decides() {
        // With `WAYLAND_DISPLAY` set the dispatch is the landed one:
        // the registry probe decides between the two Wayland verdicts.
        assert_eq!(
            dispatch(Session::Wayland, || Ok(Verdict::LayerShell)),
            Ok(Verdict::LayerShell)
        );
        assert_eq!(
            dispatch(Session::Wayland, || Ok(Verdict::PlainWindow)),
            Ok(Verdict::PlainWindow)
        );
    }

    #[test]
    fn a_wayland_session_runs_its_probe_exactly_once() {
        let mut probes = 0;
        let verdict = dispatch(Session::Wayland, || {
            probes += 1;
            Ok(Verdict::PlainWindow)
        });
        assert_eq!(verdict, Ok(Verdict::PlainWindow));
        assert_eq!(probes, 1);
    }

    #[test]
    fn an_unreachable_wayland_display_is_that_refusal_with_the_probes_reason() {
        let refusal = dispatch(Session::Wayland, || Err("no wayland socket".to_string()));
        assert_eq!(
            refusal,
            Err(Refusal::UnreachableWaylandDisplay {
                reason: "no wayland socket".to_string()
            })
        );
    }

    #[test]
    fn a_session_naming_no_display_is_the_no_display_refusal_and_runs_no_probe() {
        // The one unbootable session. Nothing is probed, because
        // there is no display named to probe.
        let refusal = dispatch(Session::None, || panic!("no display is named to probe"));
        assert_eq!(refusal, Err(Refusal::NoDisplay));
    }

    #[test]
    fn the_no_display_refusal_names_both_variables_and_blames_no_protocol() {
        // The message says what is wrong with the session. It is not
        // the missing layer-shell protocol, which a Wayland-less
        // session was told until window mode existed.
        let msg = Refusal::NoDisplay.message();
        for needle in ["WAYLAND_DISPLAY", "DISPLAY", UNSUPPORTED_DOCS_URL] {
            assert!(msg.contains(needle), "{msg:?} must name {needle}");
        }
        assert!(
            !msg.contains(LAYER_SHELL_GLOBAL),
            "{msg:?} must not blame the protocol"
        );
        assert!(!msg.contains("(probe:"), "nothing was probed: {msg:?}");
    }

    #[test]
    fn the_unreachable_display_refusal_names_the_variable_and_carries_the_reason() {
        // A `WAYLAND_DISPLAY` the probe cannot reach is said so, with
        // the probe's reason, instead of the missing protocol.
        let reason = "No such file or directory (os error 2)";
        let msg = Refusal::UnreachableWaylandDisplay {
            reason: reason.to_string(),
        }
        .message();
        for needle in ["WAYLAND_DISPLAY", UNSUPPORTED_DOCS_URL] {
            assert!(msg.contains(needle), "{msg:?} must name {needle}");
        }
        assert!(
            msg.contains(&format!("(probe: {reason})")),
            "{msg:?} must carry the probe's reason"
        );
        assert!(
            !msg.contains(LAYER_SHELL_GLOBAL),
            "{msg:?} must not blame the protocol"
        );
    }

    /// The three states one display variable can be in.
    #[derive(Debug, Clone, Copy)]
    enum Variable {
        Set,
        Empty,
        Unset,
    }

    impl Variable {
        fn get(self) -> Option<&'static OsStr> {
            match self {
                Variable::Set => Some(OsStr::new("wayland-0")),
                Variable::Empty => Some(OsStr::new("")),
                Variable::Unset => None,
            }
        }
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

    #[test]
    fn a_toplevel_hides_on_a_window_close_and_a_layer_surface_has_none() {
        // The close hook's gate: only a toplevel faces the window
        // manager's close request (the frame's X button, alt-F4). A
        // layer surface is never framed, so it never gets one. An X11
        // window is a toplevel with a server frame, so it gets one
        // like the Wayland one.
        assert!(Verdict::PlainWindow.hides_on_window_close());
        assert!(Verdict::X11Window.hides_on_window_close());
        assert!(!Verdict::LayerShell.hides_on_window_close());
    }

    #[test]
    fn window_mode_is_both_backends_verdicts_and_never_the_layer_surface() {
        // The one answer every window-mode branch keys on. Both
        // backends' toplevel verdicts are window mode; the layer
        // surface alone is not.
        assert!(Verdict::PlainWindow.is_window_mode());
        assert!(Verdict::X11Window.is_window_mode());
        assert!(!Verdict::LayerShell.is_window_mode());
    }

    #[test]
    fn the_windows_verdict_is_the_drop_down_and_still_hides_on_a_window_close() {
        // The drop-down (windows-surface, P54): not window mode —
        // the slide draws and the plain-mode inputs unpin — and the
        // close ask still hides instead of destroying the surface.
        assert!(!Verdict::Windows.is_window_mode());
        assert!(Verdict::Windows.hides_on_window_close());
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

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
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
                #[cfg(target_os = "macos")]
                let listener =
                    tokio::net::UnixListener::bind(&sock.0).expect("bind the temp socket");
                #[cfg(target_os = "windows")]
                let listener =
                    uds_windows::UnixListener::bind(&sock.0).expect("bind the temp socket");
                let state = Arc::new(Mutex::new(dbus_state::State {
                    visible: true,
                    tab_count: 2,
                    placement: dbus_state::Placement::default(),
                }));
                let (tx, mut rx) = tokio::sync::mpsc::channel(dbus_state::FORWARD_CAPACITY);
                let server = tokio::spawn(async move {
                    #[cfg(target_os = "macos")]
                    let (stream, _) = listener.accept().await.expect("accept the client");
                    #[cfg(target_os = "windows")]
                    let (stream, _) = tokio::task::spawn_blocking(move || {
                        listener.accept().expect("accept the client")
                    })
                    .await
                    .expect("the accept thread joins");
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
        let sock = TempSocket::new("probe");
        let SocketProbe::Owner(listener) = probe_socket(&sock.0).expect("a free path must bind")
        else {
            panic!("a free path must be owned, not probed live or stale");
        };
        // The mode assertion is mac's: Windows has no file mode
        // for sockets (spec fact 8); the folder is the protection.
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&sock.0)
                .expect("the bound socket file")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "the control socket is user-only");
        }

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
    ///
    /// The drop is the background shutdown, never the plain one:
    /// tokio's plain drop blocks until every spawned blocking task
    /// finishes (tokio runtime.rs: "dropping a runtime will block
    /// indefinitely for spawned blocking tasks"), and the Windows
    /// serve arm's accept is a blocking one parked for the peer's
    /// lifetime — a plain drop at a test's end would wait on it
    /// forever, hanging the suite after the asserts passed (CI,
    /// 2026-12-04: both [`served_peer`] pins sat ninety minutes
    /// past their last line). The async arms need no such grace —
    /// a plain drop abandons async tasks — but the shutdown is
    /// uniform so the harness cannot regress on one platform only.
    struct PeerRuntime(Option<tokio::runtime::Runtime>);

    impl PeerRuntime {
        fn new() -> Self {
            Self(Some(
                tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("peer runtime"),
            ))
        }
    }

    impl std::ops::Deref for PeerRuntime {
        type Target = tokio::runtime::Runtime;

        fn deref(&self) -> &Self::Target {
            self.0.as_ref().expect("the runtime lives until its drop")
        }
    }

    impl Drop for PeerRuntime {
        fn drop(&mut self) {
            if let Some(runtime) = self.0.take() {
                runtime.shutdown_background();
            }
        }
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
        #[cfg(target_os = "macos")]
        let listener = tokio::net::UnixListener::bind(&sock.0).expect("bind the temp socket");
        #[cfg(target_os = "windows")]
        let listener = uds_windows::UnixListener::bind(&sock.0).expect("bind the temp socket");
        let (tx, rx) = tokio::sync::mpsc::channel(dbus_state::FORWARD_CAPACITY);
        tokio::spawn(async move {
            // The production shape: every client gets its own served
            // connection, and each is held for the peer's lifetime —
            // dropping a zbus connection closes its socket out from
            // under the client (the failure this harness's first cut
            // taught).
            let mut held = Vec::new();
            #[cfg(target_os = "macos")]
            while let Ok((stream, _)) = listener.accept().await {
                if let Ok(conn) = serve_socket_stream(stream, Arc::clone(&state), tx.clone()).await
                {
                    held.push(conn);
                }
            }
            // Windows: no tokio unix sockets (fact 5) — each accept
            // is a blocking one on its own thread.
            #[cfg(target_os = "windows")]
            loop {
                let accepted = tokio::task::spawn_blocking({
                    let listener = listener
                        .try_clone()
                        .expect("clone the listener for the accept thread");
                    move || listener.accept()
                })
                .await
                .expect("the accept thread joins");
                let Ok((stream, _)) = accepted else {
                    break;
                };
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
        let runtime = PeerRuntime::new();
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
        let runtime = PeerRuntime::new();
        let state = visible_on();
        let (sock, _rx) = runtime.block_on(async { served_peer(Arc::clone(&state)) });
        assert_eq!(query_visibility_socket(&sock.0), Some(true));
        *state.lock().expect("state lock") = dbus_state::State {
            visible: false,
            tab_count: 1,
            placement: dbus_state::Placement::default(),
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
        let owner = ControlListener::bind(&sock.0).expect("the first owner binds");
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
            placement: dbus_state::Placement::default(),
        }))
    }

    fn visible_on() -> Arc<Mutex<dbus_state::State>> {
        Arc::new(Mutex::new(dbus_state::State {
            visible: true,
            tab_count: 1,
            placement: dbus_state::Placement::default(),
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
        let black_hole = ControlListener::bind(&sock.0).expect("the wedged owner binds");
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
