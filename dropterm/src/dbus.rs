// SPDX-License-Identifier: GPL-3.0-only

//! The control bus beside GPUI's render loop (gpui-scaffold Task 4,
//! grown by gpui-surface): the V1 state interface and the activation
//! interface served on a zbus connection held for the process
//! lifetime — the spike's check-10 coexistence shape, grown onto
//! core's real contract — while the forwarded verbs a second launch
//! sends now queue for the render loop's surface machine: the drainer
//! forwards, the machine decides, and the served state mirrors what
//! the shell publishes (the machine's phase, the fleet's size, and the
//! config's placement: the truth, never a local guess).
//!
//! Coexistence is the design: zbus's tasks ride the tokio runtime this
//! module builds on its own thread, GPUI's executor runs the render
//! loop beside it (the spike's proof, and the dropped-`_conn` lesson
//! is why the connection is bound across the serve loop and verified
//! with a `NameHasOwner` self-check row).
//!
//! The mac arm (macos-transport mt-2) is the same contract over a
//! different binding: no session bus exists there, so the served loop
//! binds the control socket the startup probe hands it and serves
//! each accepted client over its own p2p connection — one mirror
//! tending every live peer. The Linux D-Bus loop is byte-identical to
//! what it was.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dropterm::core::dbus_state::{self, Forwarded, SurfacePhase};

use crate::cli::{self, Action};

/// The action a forwarded activation carries: `Activate` is the bare
/// summon (the app's default, Toggle); `ActivateAction` carries the
/// Display name plus any words, reconstructed through the CLI's own
/// clap definitions (the libcosmic receiver's `parse_forwarded_action`
/// shape, so either frontend's sender decodes here) — a malformed
/// payload degrades to the plain Toggle, never an error surface.
/// `Open` carries URI words: the `dropterm://` ones among them become
/// the links' action, the same one door one sends for them, built by
/// the CLI's own helper, which prints one line a word it drops; with
/// no link left there is no action, and the drainer's ignore line
/// answers the payload. The outside gate is not applied here: decode
/// runs on the serve thread with no config, and the queued action
/// passes through the shell's handoff, where the allow-list lives
/// (scheme-registration).
fn decode(forwarded: &Forwarded) -> Option<Action> {
    match forwarded {
        Forwarded::Activate => Some(Action::Toggle),
        Forwarded::ActivateAction { action, args } => {
            let mut words = vec![action.clone()];
            words.extend(args.iter().cloned());
            cli::parse_forwarded_action(&words).map_or_else(
                || {
                    eprintln!(
                        "dropterm: malformed forwarded action {action:?} {args:?}; \
                         answering with the plain toggle"
                    );
                    Some(Action::Toggle)
                },
                Some,
            )
        }
        Forwarded::Open { uris } => cli::uri_action(uris),
    }
}

/// What the served loop shares with the render loop: the machine
/// phase, the tab count, and the placement the shell publishes (the
/// served state's one truth, mirrored under the same write) and the
/// action queue the shell drains. The shell boots hidden, so the
/// served state does too.
pub(crate) struct Served {
    pub(crate) phase: Arc<Mutex<SurfacePhase>>,
    /// The fleet's size, written by the shell at every change and
    /// mirrored into the served `TabCount`.
    pub(crate) tabs: Arc<Mutex<u32>>,
    /// The config's `edge` and `h_align`, written by the shell at
    /// boot and at every config echo and mirrored into the served
    /// `Edge` and `HAlign`.
    pub(crate) placement: Arc<Mutex<dbus_state::Placement>>,
    pub(crate) verbs: Receiver<Action>,
    /// Sender half of `verbs` for in-process macOS `on_reopen` callbacks.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) verbs_tx: Sender<Action>,
}

impl Served {
    fn new() -> (Self, Arc<Mutex<dbus_state::State>>, Sender<Action>) {
        let phase = Arc::new(Mutex::new(SurfacePhase::Hidden));
        // No tabs until the fleet boots.
        let tabs = Arc::new(Mutex::new(0));
        let placement = Arc::new(Mutex::new(dbus_state::Placement::default()));
        // Seeded through the same read the mirror polls with, so the
        // bus answers, from its first read, what the mirror would
        // derive for itself.
        let state = Arc::new(Mutex::new(published(&phase, &tabs, &placement)));
        let (verbs_tx, verbs) = mpsc::channel();
        (
            Self {
                phase: Arc::clone(&phase),
                tabs,
                placement,
                verbs,
                #[cfg(any(target_os = "macos", test))]
                verbs_tx: verbs_tx.clone(),
            },
            state,
            verbs_tx,
        )
    }
}

/// Serve the contract on a thread of this process's own, and hold the
/// connection for the process lifetime. Evidence rows are
/// `dropterm:` prefixed like the shell's: the service-up line
/// carries the unique name and the `NameHasOwner` self-check, the
/// drainer logs every action it answers while the render loop renders.
#[cfg(target_os = "linux")]
pub(crate) fn spawn_service() -> Served {
    let (served, state, verbs_tx) = Served::new();
    let phase = Arc::clone(&served.phase);
    let tabs = Arc::clone(&served.tabs);
    let placement = Arc::clone(&served.placement);
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(err) => return eprintln!("dropterm: tokio rt failed: {err:?}"),
        };
        runtime.block_on(serve(state, verbs_tx, phase, tabs, placement));
    });
    served
}

/// The socket mirror's placement read: a poisoned lock reads as the
/// last resting state. The mac socket road's own (the bus serve
/// reads the cell inline), like both of its callers.
#[cfg(any(target_os = "macos", all(target_os = "windows", test)))]
fn served_placement(placement: &Mutex<dbus_state::Placement>) -> dbus_state::Placement {
    *placement
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Reads the published machine phase (the shell writes it; a poisoned
/// lock reads as the last resting state rather than taking the bus
/// down).
fn visible_phase(phase: &Mutex<SurfacePhase>) -> SurfacePhase {
    phase.lock().map_or(SurfacePhase::Hidden, |phase| *phase)
}

/// The snapshot the three published cells derive right now. A
/// poisoned lock reads as the resting value (hidden, no tabs, the
/// default placement) rather than taking the bus down.
fn published(
    phase: &Mutex<SurfacePhase>,
    tabs: &Mutex<u32>,
    placement: &Mutex<dbus_state::Placement>,
) -> dbus_state::State {
    dbus_state::derive(
        visible_phase(phase),
        tabs.lock().map_or(0, |tabs| *tabs),
        placement
            .lock()
            .map_or(dbus_state::Placement::default(), |placement| *placement),
    )
}

/// One poll of the served-state mirror: the snapshot the published
/// cells derive now, or `None` when it differs in nothing from the
/// snapshot already mirrored. The mirror emits nothing for `None`, so
/// a no-op write on the shell's side never reaches the bus.
fn mirror_step(
    mirrored: dbus_state::State,
    phase: &Mutex<SurfacePhase>,
    tabs: &Mutex<u32>,
    placement: &Mutex<dbus_state::Placement>,
) -> Option<dbus_state::State> {
    let snapshot = published(phase, tabs, placement);
    (!dbus_state::changed(mirrored, snapshot).is_empty()).then_some(snapshot)
}

/// The serve loop: both interfaces at the one object path, the name
/// taken without queueing, then the forwarded-verb drain — every step
/// the libcosmic app's control-bus subscription runs, on this
/// frontend's own runtime.
#[cfg(target_os = "linux")]
async fn serve(
    state: Arc<Mutex<dbus_state::State>>,
    verbs: Sender<Action>,
    phase: Arc<Mutex<SurfacePhase>>,
    tabs: Arc<Mutex<u32>>,
    placement: Arc<Mutex<dbus_state::Placement>>,
) {
    let (tx, mut rx) = tokio::sync::mpsc::channel(dbus_state::FORWARD_CAPACITY);
    let builder = match zbus::connection::Builder::session()
        .and_then(|builder| {
            builder.serve_at(dbus_state::OBJECT_PATH, dbus_state::Activation::new(tx))
        })
        .and_then(|builder| {
            builder.serve_at(
                dbus_state::OBJECT_PATH,
                dbus_state::V1::new(Arc::clone(&state)),
            )
        }) {
        Ok(builder) => builder,
        Err(err) => return eprintln!("dropterm: dbus builder failed: {err}"),
    };
    // The connection must be bound to a variable that outlives this
    // match — binding it inside an arm (the spike's dropped-`_conn`
    // bug) releases the bus name microseconds after "service up"
    // prints.
    let conn = match builder.build().await {
        Ok(conn) => conn,
        Err(err) => return eprintln!("dropterm: dbus connection failed: {err}"),
    };
    match conn
        .request_name_with_flags(
            dbus_state::BUS_NAME,
            zbus::fdo::RequestNameFlags::DoNotQueue.into(),
        )
        .await
    {
        Ok(zbus::fdo::RequestNameReply::PrimaryOwner) => {}
        // Exists, in any wording: a concurrent first launch took the
        // name; this instance's serving is unreachable, and the loop
        // parks quietly (the loser-stays-quiet rule; the launch
        // decision in main should have forwarded instead of getting
        // here — this is the race backstop).
        Ok(reply) => {
            eprintln!(
                "dropterm: another instance owns the bus name ({reply}); control bus off this run"
            );
            std::future::pending::<()>().await;
        }
        Err(err) => {
            eprintln!("dropterm: failed to own the bus name: {err}");
            std::process::exit(1);
        }
    }
    // Self-verification: ask the bus whether the well-known name is
    // really owned, so a dropped-connection regression shows up as a
    // missing/false row instead of a silent no-name.
    let owned = match zbus::fdo::DBusProxy::new(&conn).await {
        Ok(dbus) => match zbus::names::BusName::try_from(dbus_state::BUS_NAME) {
            Ok(name) => dbus.name_has_owner(name).await.unwrap_or(false),
            Err(_) => false,
        },
        Err(_) => false,
    };
    let unique = conn
        .unique_name()
        .map(ToString::to_string)
        .unwrap_or_default();
    println!(
        "dropterm: dbus service up: {} (unique {unique}, name_has_owner={owned})",
        dbus_state::BUS_NAME
    );
    // The served state mirrors what the shell publishes (the machine's
    // phase, the fleet's size, and the config's placement): the action
    // queue carries the decisions to the render loop, and this poller
    // carries the answers back — `Visible` flips when the machine's
    // phase actually flipped, `TabCount` when the fleet's size
    // actually changed, `Edge` and `HAlign` when the config's
    // placement actually changed, never on a local guess. It rides its
    // own task on this runtime, beside the drainer below.
    tokio::spawn(mirror(conn, state, phase, tabs, placement));
    while let Some(forwarded) = rx.recv().await {
        let Some(action) = decode(&forwarded) else {
            eprintln!("dropterm: forwarded Open ignored: {forwarded:?}");
            continue;
        };
        println!("dropterm: dbus action {action} forwarded to the surface loop");
        // The queue is unbounded and this send never blocks; a closed
        // receiver means the render loop is gone and the forward is
        // moot either way.
        let _ = verbs.send(action);
    }
}

/// The served-state mirror's poll loop (py-5 grew it the `TabCount`
/// half; gnome-extension Task 3 the placement half): the shell's
/// published cells derive the served snapshot, a real flip writes it
/// and emits the flipped property's changed signal — never a local
/// guess. One poll's decision is [`mirror_step`], pure so it is
/// tested with no bus.
#[cfg(target_os = "linux")]
async fn mirror(
    conn: zbus::Connection,
    state: Arc<Mutex<dbus_state::State>>,
    phase: Arc<Mutex<SurfacePhase>>,
    tabs: Arc<Mutex<u32>>,
    placement: Arc<Mutex<dbus_state::Placement>>,
) {
    // The first snapshot is the served state itself: the mirror starts
    // out agreeing with what the bus already answers, whatever the
    // published cells hold by now, so the first real change is the
    // first emission.
    let mut mirrored = *state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let Some(snapshot) = mirror_step(mirrored, &phase, &tabs, &placement) else {
            continue;
        };
        let diff = dbus_state::changed(mirrored, snapshot);
        *state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = snapshot;
        mirrored = snapshot;
        if diff.visible {
            println!(
                "dropterm: surface phase mirrored -> visible={}",
                snapshot.visible
            );
        }
        if diff.edge || diff.h_align {
            println!(
                "dropterm: placement mirrored -> edge={} h_align={}",
                snapshot.placement.edge_word(),
                snapshot.placement.h_align_word()
            );
        }
        if diff.slide_animation {
            println!(
                "dropterm: slide mirrored -> slide_animation={}",
                snapshot.placement.slide_animation
            );
        }
        // The changed-helper emissions mirror the app's
        // sync_dbus_state: only a real flip emits.
        if let Ok(iface_ref) = conn
            .object_server()
            .interface::<_, dbus_state::V1>(dbus_state::OBJECT_PATH)
            .await
        {
            let iface = iface_ref.get().await;
            if diff.visible {
                let _ = iface
                    .visible_changed(iface_ref.signal_emitter())
                    .await
                    .inspect_err(|err| {
                        eprintln!("dropterm: Visible change emit failed: {err}");
                    });
            }
            if diff.tab_count {
                let _ = iface
                    .tab_count_changed(iface_ref.signal_emitter())
                    .await
                    .inspect_err(|err| {
                        eprintln!("dropterm: TabCount change emit failed: {err}");
                    });
            }
            if diff.edge {
                let _ = iface
                    .edge_changed(iface_ref.signal_emitter())
                    .await
                    .inspect_err(|err| {
                        eprintln!("dropterm: Edge change emit failed: {err}");
                    });
            }
            if diff.h_align {
                let _ = iface
                    .h_align_changed(iface_ref.signal_emitter())
                    .await
                    .inspect_err(|err| {
                        eprintln!("dropterm: HAlign change emit failed: {err}");
                    });
            }
            if diff.slide_animation {
                let _ = iface
                    .slide_animation_enabled_changed(iface_ref.signal_emitter())
                    .await
                    .inspect_err(|err| {
                        eprintln!("dropterm: SlideAnimationEnabled change emit failed: {err}");
                    });
            }
        }
    }
}

/// The plain-instance stand-in (the `COSMIC_SINGLE_INSTANCE` debug
/// escape, Linux's own rule): the mirrors and the verb queue exist —
/// the shell boots against them — but nothing serves, so this launch
/// owns no control channel and forwards to nobody.
#[cfg(any(target_os = "macos", all(target_os = "windows", test)))]
pub(crate) fn plain_served() -> Served {
    let (served, _state, _verbs) = Served::new();
    served
}

/// The mac serve arm (mt-2): the startup probe's bound listener,
/// promoted to the served loop — the Linux `spawn_service`'s shape
/// with the socket standing in for the session bus. The thread and
/// runtime are the same pattern (zbus's tasks ride the runtime that
/// built them, beside GPUI's executor).
#[cfg(any(target_os = "macos", all(target_os = "windows", test)))]
pub(crate) fn spawn_socket_service(listener: dropterm::core::transport::ControlListener) -> Served {
    let (served, state, verbs_tx) = Served::new();
    let phase = Arc::clone(&served.phase);
    let tabs = Arc::clone(&served.tabs);
    let placement = Arc::clone(&served.placement);
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(err) => return eprintln!("dropterm: tokio rt failed: {err:?}"),
        };
        runtime.block_on(serve_socket(
            listener, state, verbs_tx, phase, tabs, placement,
        ));
    });
    served
}

/// The mac serve loop: accept every client on the probe's bound
/// listener, serve each its own p2p connection (both interfaces at
/// the one object path), drain the forwarded verbs into the render
/// loop's queue, and let the one mirror below tend every live peer.
/// The listener arrived bound from the probe — binding here would
/// reopen the single-instance window the probe closed.
#[cfg(any(target_os = "macos", all(target_os = "windows", test)))]
async fn serve_socket(
    listener: dropterm::core::transport::ControlListener,
    state: Arc<Mutex<dbus_state::State>>,
    verbs: Sender<Action>,
    phase: Arc<Mutex<SurfacePhase>>,
    tabs: Arc<Mutex<u32>>,
    placement: Arc<Mutex<dbus_state::Placement>>,
) {
    // The mac listener goes async here (tokio's accept); Windows
    // keeps the std listener and accepts under spawn_blocking —
    // tokio has no unix socket types there (spec fact 5).
    #[cfg(target_os = "macos")]
    let listener = {
        if let Err(err) = listener.set_nonblocking(true) {
            return eprintln!("dropterm: control socket cannot go async: {err}");
        }
        match tokio::net::UnixListener::from_std(listener) {
            Ok(listener) => listener,
            Err(err) => return eprintln!("dropterm: control socket cannot register: {err}"),
        }
    };
    let bound = listener
        .local_addr()
        .ok()
        .and_then(|addr| as_path_string(&addr))
        .unwrap_or_else(|| "(unnamed)".to_string());
    let (tx, mut rx) = tokio::sync::mpsc::channel(dbus_state::FORWARD_CAPACITY);
    let conns: Arc<Mutex<Vec<Arc<zbus::Connection>>>> = Arc::new(Mutex::new(Vec::new()));
    tokio::spawn(mirror_sockets(
        Arc::clone(&conns),
        Arc::clone(&state),
        phase,
        tabs,
        placement,
    ));
    // The drain the Linux serve runs inline, on its own task here
    // beside the accept loop: every forwarded verb decodes through
    // the CLI's own definitions and queues for the render loop.
    tokio::spawn(async move {
        while let Some(forwarded) = rx.recv().await {
            let Some(action) = decode(&forwarded) else {
                eprintln!("dropterm: forwarded Open ignored: {forwarded:?}");
                continue;
            };
            println!("dropterm: dbus action {action} forwarded to the surface loop");
            // Unbounded and never blocking; a closed receiver means
            // the render loop is gone and the forward is moot.
            let _ = verbs.send(action);
        }
    });
    println!("dropterm: control socket up: {bound}");
    loop {
        #[cfg(target_os = "macos")]
        let accepted = listener.accept().await;
        #[cfg(target_os = "windows")]
        let accepted = tokio::task::spawn_blocking({
            let listener = listener
                .try_clone()
                .expect("clone the listener for the accept thread");
            move || listener.accept()
        })
        .await
        .expect("the accept thread joins");
        match accepted {
            Ok((stream, _)) => {
                match dropterm::core::transport::serve_socket_stream(
                    stream,
                    Arc::clone(&state),
                    tx.clone(),
                )
                .await
                {
                    Ok(conn) => conns
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(Arc::new(conn)),
                    // A client that vanished mid-handshake; the next
                    // one is a fresh accept away.
                    Err(err) => {
                        eprintln!("dropterm: control socket client handshake failed: {err}");
                    }
                }
            }
            // Transient (fd pressure, an interrupted accept): log and
            // back off a tick rather than spin the error.
            Err(err) => {
                eprintln!("dropterm: control socket accept failed: {err}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

/// The bound address's path for the service-up line — `SocketAddr`
/// carries no `Display`, and a pathname-less address (an abstract
/// namespace, which this socket never is) still deserves a word.
#[cfg(target_os = "macos")]
fn as_path_string(addr: &tokio::net::unix::SocketAddr) -> Option<String> {
    addr.as_pathname().map(|path| path.display().to_string())
}

/// The Windows twin: the accepted address is `uds_windows`'s, whose
/// `as_pathname` mirrors the std one (windows-transport, W20).
#[cfg(all(target_os = "windows", test))]
fn as_path_string(addr: &uds_windows::SocketAddr) -> Option<String> {
    addr.as_pathname().map(|path| path.display().to_string())
}

/// The mac mirror: the Linux mirror's poll (`mirror`'s own rule —
/// the shell's published truth, never a local guess) fanned out over
/// every live peer instead of the one bus connection. A dead client
/// fails its emit and is pruned, so a long-serving owner does not
/// accumulate the sockets of forwards past.
#[cfg(any(target_os = "macos", all(target_os = "windows", test)))]
async fn mirror_sockets(
    conns: Arc<Mutex<Vec<Arc<zbus::Connection>>>>,
    state: Arc<Mutex<dbus_state::State>>,
    phase: Arc<Mutex<SurfacePhase>>,
    tabs: Arc<Mutex<u32>>,
    placement: Arc<Mutex<dbus_state::Placement>>,
) {
    // The first snapshot mirrors whatever phase the shell has
    // published — hidden at boot — before any comparison runs.
    let mut mirrored = dbus_state::derive(visible_phase(&phase), 0, served_placement(&placement));
    loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        // Scoped: the guard never crosses an await (the future must
        // stay Send).
        let tab_count = {
            let guard = tabs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *guard
        };
        let snapshot = dbus_state::derive(
            visible_phase(&phase),
            tab_count,
            served_placement(&placement),
        );
        let diff = dbus_state::changed(mirrored, snapshot);
        if !diff.visible && !diff.tab_count {
            continue;
        }
        *state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = snapshot;
        mirrored = snapshot;
        if diff.visible {
            println!(
                "dropterm: surface phase mirrored -> visible={}",
                snapshot.visible
            );
        }
        let live = conns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let mut dead: Vec<Arc<zbus::Connection>> = Vec::new();
        for conn in live {
            let emit = async {
                let iface_ref = conn
                    .object_server()
                    .interface::<_, dbus_state::V1>(dbus_state::OBJECT_PATH)
                    .await?;
                let iface = iface_ref.get().await;
                if diff.visible {
                    iface.visible_changed(iface_ref.signal_emitter()).await?;
                }
                if diff.tab_count {
                    iface.tab_count_changed(iface_ref.signal_emitter()).await?;
                }
                Ok::<(), zbus::Error>(())
            };
            if let Err(err) = emit.await {
                eprintln!("dropterm: control socket emit failed (client gone?): {err}");
                dead.push(conn);
            }
        }
        if !dead.is_empty() {
            conns
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .retain(|conn| !dead.iter().any(|gone| Arc::ptr_eq(gone, conn)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dropterm::core::config::{Edge, HAlign};
    use dropterm::core::dbus_state::{Forwarded, Placement};

    #[test]
    fn the_bare_summon_forwards_as_toggle() {
        // `Activate` is a summon with no verb; the app's default is
        // Toggle (the libcosmic receiver's rule, kept).
        assert_eq!(decode(&Forwarded::Activate), Some(Action::Toggle));
    }

    #[test]
    fn the_surface_verbs_decode_by_their_display_names() {
        // Exactly the words both CLIs forward — the cross-frontend
        // wire.
        assert_eq!(
            decode(&Forwarded::ActivateAction {
                action: "toggle".into(),
                args: vec![]
            }),
            Some(Action::Toggle)
        );
        assert_eq!(
            decode(&Forwarded::ActivateAction {
                action: "show".into(),
                args: vec![]
            }),
            Some(Action::Show)
        );
        assert_eq!(
            decode(&Forwarded::ActivateAction {
                action: "hide".into(),
                args: vec![]
            }),
            Some(Action::Hide)
        );
        // The tray's Quit rides the same wire (tray Task T2): the clap
        // reconstruction hands the running instance the quit verb for
        // free — pinned anyway, the same as every surface verb.
        assert_eq!(
            decode(&Forwarded::ActivateAction {
                action: "quit".into(),
                args: vec![]
            }),
            Some(Action::Quit)
        );
    }

    #[test]
    fn a_tab_verb_decodes_with_its_payload_words() {
        // The tab verbs ride the same reconstruction the CLI's own
        // round-trip pins — Display name plus the payload words the
        // forwarding launch sent.
        assert_eq!(
            decode(&Forwarded::ActivateAction {
                action: "new-tab".into(),
                args: vec!["--cwd".into(), "/tmp".into()]
            }),
            Some(Action::NewTab {
                cwd: Some("/tmp".into()),
                cmd: None,
                profile: None
            })
        );
        assert_eq!(
            decode(&Forwarded::ActivateAction {
                action: "switch-profile-tab".into(),
                args: vec![
                    "--profile".into(),
                    "web-prod".into(),
                    "--tab-index".into(),
                    "2".into()
                ]
            }),
            Some(Action::SwitchProfileTab {
                profile: "web-prod".to_string(),
                tab_index: Some(2)
            })
        );
    }

    #[test]
    fn a_malformed_payload_degrades_to_the_plain_toggle() {
        // The libcosmic receiver's rule (a bad --tab-index): never an
        // error surface — the plain Toggle answers.
        assert_eq!(
            decode(&Forwarded::ActivateAction {
                action: "close-tab".into(),
                args: vec!["--tab-index".into(), "0".into()]
            }),
            Some(Action::Toggle)
        );
    }

    #[test]
    fn open_with_a_dropterm_uri_decodes_to_the_link_action() {
        // Door two (scheme-registration): the `dropterm://` words of an
        // `Open` become the same action door one builds for them, the
        // one the shell's outside gate then decides.
        let uri = "dropterm://dropterm.toggle_status_bar".to_owned();
        assert_eq!(
            decode(&Forwarded::Open {
                uris: vec![uri.clone()]
            }),
            Some(Action::OpenLinks {
                uris: vec![uri.clone()]
            })
        );
        assert_eq!(
            decode(&Forwarded::Open {
                uris: vec![uri.clone()]
            }),
            cli::uri_action(&[uri]),
            "the same action door one builds"
        );
    }

    #[test]
    fn open_with_a_non_dropterm_uri_stays_ignored() {
        // A URI that is not a `dropterm://` link is dropped, and with
        // no link left there is no action: the drainer's ignore line
        // covers the payload, as it covers an empty one.
        assert_eq!(
            decode(&Forwarded::Open {
                uris: vec!["https://example.org/x".into()]
            }),
            None
        );
        assert_eq!(decode(&Forwarded::Open { uris: vec![] }), None);
    }

    #[test]
    fn open_with_mixed_words_decodes_only_the_dropterm_links() {
        // The links ride in their order; the other URI is dropped.
        assert_eq!(
            decode(&Forwarded::Open {
                uris: vec![
                    "https://example.org/x".into(),
                    "dropterm://dropterm.toggle_status_bar".into(),
                    "dropterm://agent.ping".into(),
                ]
            }),
            Some(Action::OpenLinks {
                uris: vec![
                    "dropterm://dropterm.toggle_status_bar".into(),
                    "dropterm://agent.ping".into(),
                ]
            })
        );
    }

    // --- the served-state mirror's poll (gnome-extension Task 3) ---

    /// The three published cells, at their resting values: hidden, no
    /// tabs, the default placement.
    struct RestingCells {
        phase: Arc<Mutex<SurfacePhase>>,
        tabs: Arc<Mutex<u32>>,
        placement: Arc<Mutex<Placement>>,
    }

    fn resting_cells() -> RestingCells {
        RestingCells {
            phase: Arc::new(Mutex::new(SurfacePhase::Hidden)),
            tabs: Arc::new(Mutex::new(0)),
            placement: Arc::new(Mutex::new(Placement::default())),
        }
    }

    #[test]
    fn a_poll_that_changes_nothing_mirrors_nothing() {
        let RestingCells {
            phase,
            tabs,
            placement,
        } = resting_cells();
        let mirrored = published(&phase, &tabs, &placement);

        assert_eq!(mirror_step(mirrored, &phase, &tabs, &placement), None);
    }

    #[test]
    fn a_republished_placement_mirrors_nothing() {
        // A no-op edit on the shell's side writes the placement it
        // already held: nothing may reach the bus for it.
        let RestingCells {
            phase,
            tabs,
            placement,
        } = resting_cells();
        let held = Placement {
            edge: Edge::Bottom,
            h_align: HAlign::Left,
            slide_animation: false,
        };
        *placement.lock().expect("placement lock") = held;
        let mirrored = published(&phase, &tabs, &placement);
        *placement.lock().expect("placement lock") = held;

        assert_eq!(mirror_step(mirrored, &phase, &tabs, &placement), None);
    }

    #[test]
    fn a_placement_edit_is_mirrored_as_the_placement_properties_alone() {
        let RestingCells {
            phase,
            tabs,
            placement,
        } = resting_cells();
        let mirrored = published(&phase, &tabs, &placement);
        // The slide rides the default, so the edit moves the two
        // geometry properties alone whatever the toggle ships as.
        let moved = Placement {
            edge: Edge::Bottom,
            h_align: HAlign::Left,
            ..Placement::default()
        };
        *placement.lock().expect("placement lock") = moved;

        let snapshot = mirror_step(mirrored, &phase, &tabs, &placement).expect("a changed poll");
        let diff = dbus_state::changed(mirrored, snapshot);

        assert_eq!(snapshot.placement, moved);
        assert!(diff.edge);
        assert!(diff.h_align);
        assert!(!diff.slide_animation);
        assert!(!diff.visible);
        assert!(!diff.tab_count);
    }

    #[test]
    fn a_slide_toggle_edit_is_mirrored_as_the_slide_property_alone() {
        let RestingCells {
            phase,
            tabs,
            placement,
        } = resting_cells();
        let mirrored = published(&phase, &tabs, &placement);
        // The slide ships off by default (`033d0d2`), so the toggle's
        // edit flips toward the slide.
        let flipped = Placement {
            slide_animation: true,
            ..Placement::default()
        };
        *placement.lock().expect("placement lock") = flipped;

        let snapshot = mirror_step(mirrored, &phase, &tabs, &placement).expect("a changed poll");
        let diff = dbus_state::changed(mirrored, snapshot);

        assert_eq!(snapshot.placement, flipped);
        assert!(diff.slide_animation);
        assert!(!diff.edge);
        assert!(!diff.h_align);
        assert!(!diff.visible);
        assert!(!diff.tab_count);
    }

    #[test]
    fn a_phase_flip_leaves_the_placement_properties_out_of_the_change() {
        let RestingCells {
            phase,
            tabs,
            placement,
        } = resting_cells();
        let mirrored = published(&phase, &tabs, &placement);
        *phase.lock().expect("phase lock") = SurfacePhase::Shown;

        let snapshot = mirror_step(mirrored, &phase, &tabs, &placement).expect("a changed poll");
        let diff = dbus_state::changed(mirrored, snapshot);

        assert!(diff.visible);
        assert!(!diff.edge);
        assert!(!diff.h_align);
    }

    #[test]
    fn served_verbs_tx_delivers_show_to_verbs_receiver() {
        let (served, _state, _service_tx) = Served::new();
        served
            .verbs_tx
            .send(Action::Show)
            .expect("verbs_tx sends into served.verbs");
        assert_eq!(served.verbs.try_recv(), Ok(Action::Show));
    }
}

// --- the socket service over a real unix socket (macos-transport mt-2) ---

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod socket_service_tests {
    use super::*;
    use dropterm::core::transport::{self, SocketProbe};

    /// Bounded so a broken path fails the test instead of hanging it.
    const SERVICE_TEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

    fn current_thread_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
    }

    /// A per-test socket path, removed on drop.
    struct TempSocket(std::path::PathBuf);

    impl TempSocket {
        fn new(tag: &str) -> Self {
            static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Self(std::env::temp_dir().join(format!(
                "dropterm-mt-svc-{tag}-{}-{seq}.sock",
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
    fn the_socket_service_serves_and_mirrors_the_published_phase() {
        // The production serve loop over a real socket: a client
        // reads the boot state (hidden, no tabs), the shell publishes
        // a phase flip and a fleet-size flip, and the mirror carries
        // both across the socket — the changed signal arrives and the
        // fresh read answers with the new values (the p2p
        // PropertiesChanged question, answered for the socket).
        let sock = TempSocket::new("mirror");
        let SocketProbe::Owner(listener) =
            transport::probe_socket(&sock.0).expect("a free test path binds")
        else {
            panic!("the test path must be free");
        };
        let served = spawn_socket_service(listener);

        current_thread_runtime().block_on(async {
            tokio::time::timeout(SERVICE_TEST_TIMEOUT, async {
                let client = transport::connect_socket(&sock.0)
                    .await
                    .expect("client over the socket");
                // Uncached: every read is a fresh Get on the wire.
                let proxy = dbus_state::V1InterfaceProxy::builder(&client)
                    .destination(dbus_state::BUS_NAME)
                    .and_then(|builder| builder.path(dbus_state::OBJECT_PATH))
                    .expect("identity names")
                    .cache_properties(zbus::proxy::CacheProperties::No)
                    .build()
                    .await
                    .expect("proxy");
                assert_eq!(proxy.visible().await, Ok(false));
                assert_eq!(proxy.tab_count().await, Ok(0));

                // Signals off the raw message stream (the wire tests'
                // pattern: a p2p peer stamps no sender, so a spawned
                // task filters by interface and member instead).
                let (signal_tx, mut signals) = tokio::sync::mpsc::channel(4);
                let wire = client.clone();
                tokio::spawn(async move {
                    use futures::StreamExt;
                    let mut stream = zbus::MessageStream::from(wire);
                    while let Some(msg) = stream.next().await {
                        let Ok(msg) = msg else {
                            return;
                        };
                        let header = msg.header();
                        if header.message_type() != zbus::message::Type::Signal
                            || header.interface().map(ToString::to_string)
                                != Some("org.freedesktop.DBus.Properties".to_string())
                            || header.member().map(ToString::to_string)
                                != Some("PropertiesChanged".to_string())
                        {
                            continue;
                        }
                        let parsed = msg.body().deserialize::<(
                            String,
                            std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
                            Vec<String>,
                        )>();
                        let forwarded = match parsed {
                            Ok((iface_name, changed, _invalidated)) => Ok((iface_name, changed)),
                            Err(err) => Err(err.to_string()),
                        };
                        if signal_tx.send(forwarded).await.is_err() {
                            return;
                        }
                    }
                });

                // The shell publishes: shown, and a fleet of three.
                *served.phase.lock().expect("phase lock") = SurfacePhase::Shown;
                *served.tabs.lock().expect("tabs lock") = 3;

                let mut saw_visible = false;
                let mut saw_tab_count = false;
                while !(saw_visible && saw_tab_count) {
                    let (iface_name, changed) = signals
                        .recv()
                        .await
                        .expect("PropertiesChanged")
                        .expect("deserialized PropertiesChanged body");
                    assert_eq!(iface_name, dbus_state::INTERFACE);
                    for (name, value) in changed {
                        match name.as_str() {
                            "Visible" => {
                                saw_visible = true;
                                assert!(bool::try_from(value).expect("bool value"));
                            }
                            "TabCount" => {
                                saw_tab_count = true;
                                assert_eq!(u32::try_from(value).expect("u32 value"), 3);
                            }
                            other => panic!("unexpected property {other} changed"),
                        }
                    }
                }

                // Fresh reads answer with the mirrored state.
                assert_eq!(proxy.visible().await, Ok(true));
                assert_eq!(proxy.tab_count().await, Ok(3));
            })
            .await
            .expect("socket service test timed out");
        });
    }

    #[test]
    fn every_verb_delivers_over_the_socket_and_reconstructs() {
        // mt-4's parity pin, the docs/docs/cli.md table over the socket:
        // every verb's forward delivers (the second launch exits 0,
        // the outcome decision's Delivered), and the receiving
        // instance reconstructs the exact action through the same
        // clap definitions — one representative of every payload arm
        // the encoder carries.
        let sock = TempSocket::new("parity");
        let SocketProbe::Owner(listener) =
            transport::probe_socket(&sock.0).expect("a free test path binds")
        else {
            panic!("the test path must be free");
        };
        let served = spawn_socket_service(listener);
        let verbs = vec![
            Action::Toggle,
            Action::Show,
            Action::Hide,
            Action::Quit,
            Action::NewTab {
                cwd: Some("/tmp".into()),
                cmd: None,
                profile: None,
            },
            Action::NewTab {
                cwd: None,
                cmd: Some("htop".into()),
                profile: None,
            },
            Action::NewTab {
                cwd: None,
                cmd: None,
                profile: Some("web-prod".into()),
            },
            Action::CloseTab { tab_index: None },
            Action::CloseTab { tab_index: Some(2) },
            Action::SelectTab { index: 2 },
            Action::RenameTab {
                title: "work in progress".into(),
                tab_index: Some(2),
            },
            Action::RenameTab {
                title: String::new(),
                tab_index: None,
            },
            Action::DuplicateTab { tab_index: Some(3) },
            Action::DuplicateTab { tab_index: None },
            Action::SwitchProfileTab {
                profile: "web-prod".into(),
                tab_index: Some(2),
            },
        ];
        // The forwards are the production sync calls — each builds
        // its own throwaway runtime (the bus half's pattern), so they
        // run on the test thread, outside any runtime: the service
        // accepts every client on its own thread's runtime.
        for action in &verbs {
            let words = cli::forward_words(action);
            let word_refs: Vec<&str> = words.iter().map(String::as_str).collect();
            let result =
                transport::forward_to_running_socket(&sock.0, &action.to_string(), word_refs);
            assert_eq!(result, Ok(()), "the {action} forward delivers");
            assert!(matches!(
                dropterm::core::transport::forward_outcome(&result),
                dropterm::core::transport::ForwardOutcome::Delivered
            ));
        }
        for expected in verbs {
            let got = served
                .verbs
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap_or_else(|_| panic!("the {expected} verb reached the queue"));
            assert_eq!(got, expected, "the wire reconstructs the verb exactly");
        }
    }

    #[test]
    fn a_forwarded_verb_over_the_socket_reaches_the_verb_queue() {
        // The drain half: an activation call over the socket decodes
        // into the action queue the render loop drains — the socket
        // twin of the served loop's forward path.
        let sock = TempSocket::new("verbs");
        let SocketProbe::Owner(listener) =
            transport::probe_socket(&sock.0).expect("a free test path binds")
        else {
            panic!("the test path must be free");
        };
        let served = spawn_socket_service(listener);

        current_thread_runtime().block_on(async {
            tokio::time::timeout(SERVICE_TEST_TIMEOUT, async {
                let client = transport::connect_socket(&sock.0)
                    .await
                    .expect("client over the socket");
                let activation = dbus_state::ActivationInterfaceProxy::new(
                    &client,
                    dbus_state::BUS_NAME,
                    dbus_state::OBJECT_PATH,
                )
                .await
                .expect("activation proxy");
                activation
                    .activate_action(
                        "new-tab",
                        vec!["--cwd", "/tmp"],
                        std::collections::HashMap::new(),
                    )
                    .await
                    .expect("activate_action over the socket");
            })
            .await
            .expect("socket service test timed out");
        });

        // The drain task bridges the wire channel into the verb
        // queue; give the service thread a beat, then the decoded
        // action must be waiting.
        let action = served
            .verbs
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the forwarded verb reached the action queue");
        assert_eq!(
            action,
            Action::NewTab {
                cwd: Some("/tmp".into()),
                cmd: None,
                profile: None
            }
        );
    }
}
