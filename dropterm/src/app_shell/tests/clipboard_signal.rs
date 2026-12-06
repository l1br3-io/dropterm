use super::*;
// --- the clipboard watch's feed: boot, rescan (clipboard-signal, CS4) ---

/// The bin's clipboard-watch fake: a session whose `open` counts,
/// whose `next` parks on a channel until the stop, and which says
/// each of those two moments on `notes` (`"open"`, `"ended"`). The
/// lib's own fake is `#[cfg(test)]` there and does not reach the
/// bin, as `RecordingExecutor` is core tests' own.
struct ParkingSession {
    opens: Arc<std::sync::atomic::AtomicUsize>,
    stops: Arc<std::sync::atomic::AtomicUsize>,
    notes: std::sync::mpsc::Sender<&'static str>,
    /// The parked `next`'s own wake, sent by `stop`.
    wake: std::sync::mpsc::Sender<()>,
    parked: Mutex<std::sync::mpsc::Receiver<()>>,
    stopped: std::sync::atomic::AtomicBool,
}

impl dropterm::core::clipboard::WatchSession for ParkingSession {
    fn open(&self) -> Result<(), String> {
        self.opens.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let _ = self.notes.send("open");
        Ok(())
    }

    fn next(&self) -> dropterm::core::clipboard::WatchStep {
        use dropterm::core::clipboard::WatchStep;
        if self.stopped.load(std::sync::atomic::Ordering::SeqCst) {
            return WatchStep::Stopped;
        }
        // Park until the stop wakes it, as the crate's call parks
        // until a change or its cancel.
        let _ = self.parked.lock().expect("test state").recv();
        let _ = self.notes.send("ended");
        WatchStep::Stopped
    }

    fn stop(&self) {
        self.stops.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.stopped
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.wake.send(());
    }
}

/// The fake's factory with its two counters (opens, stops).
fn parking_sessions(
    notes: std::sync::mpsc::Sender<&'static str>,
) -> (
    dropterm::core::clipboard::SessionFactory,
    Arc<std::sync::atomic::AtomicUsize>,
    Arc<std::sync::atomic::AtomicUsize>,
) {
    let opens = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let stops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let factory: dropterm::core::clipboard::SessionFactory = {
        let (opens, stops) = (Arc::clone(&opens), Arc::clone(&stops));
        Box::new(move || {
            let (wake, parked) = std::sync::mpsc::channel();
            Box::new(ParkingSession {
                opens: Arc::clone(&opens),
                stops: Arc::clone(&stops),
                notes: notes.clone(),
                wake,
                parked: Mutex::new(parked),
                stopped: std::sync::atomic::AtomicBool::new(false),
            })
        })
    };
    (factory, opens, stops)
}

/// Rescan a shell's manifests, the watcher's wake shape.
fn rescan(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
}

#[gpui::test]
fn the_boot_scan_and_the_rescan_feed_the_clipboard_permitted_set(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("clipboard-feed");
    let plugins = dir.0.join("plugins");
    let watcher = r#"{ "permissions": ["clipboard-watch"], "activation": ["on_startup"] }"#;
    let plain = r#"{ "activation": ["on_startup"] }"#;
    write_manifest(&plugins, "clip", watcher);
    let (notes, moments) = std::sync::mpsc::channel::<&'static str>();
    let (sessions, opens, stops) = parking_sessions(notes);
    let mut host = dropterm::core::lua_host::LuaHost::new(plugins.clone());
    host.watch_clipboard(sessions);
    let shell = shell_over_host(host, &absent_panels_state(), cx);
    let wait = |moment: &'static str| {
        assert_eq!(
            moments.recv_timeout(Duration::from_secs(5)),
            Ok(moment),
            "the watch's thread reaches {moment}"
        );
    };
    let permitted = |shell: &Entity<Shell>, cx: &mut gpui::TestAppContext| {
        cx.update(|cx| {
            dropterm::core::plugins_manifest::clipboard_watchers(&shell.read(cx).plugin_manifests)
        })
    };
    // Construction alone opens one watch: the boot scan's feed.
    wait("open");
    assert_eq!(opens.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        permitted(&shell, cx),
        ["clip"].into_iter().map(str::to_owned).collect(),
        "the boot scan holds the permission"
    );
    // A rescan that keeps the permission opens none: no thread
    // reaches its open, and the one watch stands (never stopped).
    rescan(&shell, cx);
    assert!(
        moments.recv_timeout(Duration::from_millis(50)).is_err(),
        "a rescan that keeps the permission opens none"
    );
    assert_eq!(opens.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(stops.load(std::sync::atomic::Ordering::SeqCst), 0);
    // The permission leaves the manifest: the rescan stops the
    // watch once, and the thread ends.
    write_manifest(&plugins, "clip", plain);
    rescan(&shell, cx);
    assert_eq!(
        stops.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the rescan that drops the permission stops the watch"
    );
    wait("ended");
    assert!(
        permitted(&shell, cx).is_empty(),
        "the fresh scan holds none"
    );
    // And it returns: a rescan opens a second.
    write_manifest(&plugins, "clip", watcher);
    rescan(&shell, cx);
    wait("open");
    assert_eq!(
        opens.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "the rescan that restores the permission opens a second"
    );
    // The pin leaves no thread standing.
    write_manifest(&plugins, "clip", plain);
    rescan(&shell, cx);
    assert_eq!(stops.load(std::sync::atomic::Ordering::SeqCst), 2);
    wait("ended");

    // The same construction over an unarmed host: the inert
    // default. The door it calls is the lib's own pin
    // (`an_unarmed_host_ignores_the_clipboard_permitted_set`); what
    // the bin can see is that the feed's input is the same scan.
    let plain_shell = shell_over_plugins(plugins.clone(), cx);
    assert!(permitted(&plain_shell, cx).is_empty());
    write_manifest(&plugins, "clip", watcher);
    rescan(&plain_shell, cx);
    assert_eq!(permitted(&plain_shell, cx).len(), 1);
}
