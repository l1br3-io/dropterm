use super::link_hooks::recording_opener;
use super::link_open::{drain_until, opens_standing};
use super::*;
// --- scheme-registration Task 4: the links another program sent, through the gate ---

/// A palette row, in the namespace the shell owns.
const STATUS_BAR: &str = "dropterm://dropterm.toggle_status_bar";

/// A second palette row of the shell's own, for the order of a batch.
const CLOSE_OTHERS: &str = "dropterm://dropterm.close-others";

/// An address in a namespace the shell does not own: the gate takes
/// it only when `agent` is listed.
const AGENT_PING: &str = "dropterm://agent.ping";

/// One plugin whose `link-open` handler appends what the ask carried
/// to `<scratch>/saw`, one line an ask (the way in, the tab, the
/// address, the kind, the text), and claims the link, so a settle
/// shows nothing and opens nothing. The plugins dir comes back for
/// the host.
fn noting_plugin(scratch: &std::path::Path) -> std::path::PathBuf {
    let plugins = scratch.join("plugins");
    std::fs::create_dir_all(plugins.join("one")).expect("plugin dir");
    std::fs::write(
        plugins.join("one").join("plugin.lua"),
        format!(
            "local d = require('dropterm')\n\
             d.on('link-open', function(p)\n\
             local f = assert(io.open('{}/saw', 'a'))\n\
             f:write(p.via, '\\t', p.tab, '\\t', p.url, '\\t', p.kind, '\\t', p.text, '\\n')\n\
             f:close()\n\
             return {{ handled = true }}\n\
             end)",
            scratch.display()
        ),
    )
    .expect("fixture script");
    plugins
}

/// The gate pins' rig handles: the shell, its verb wire, the
/// recording opener's list, the scratch dir the plugin notes into,
/// and the window context the verb wire stands on.
type OutsideWire<'a> = (
    Entity<Shell>,
    std::sync::mpsc::Sender<cli::Action>,
    std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    std::path::PathBuf,
    &'a mut gpui::VisualTestContext,
);

/// A shell on the verb wire, one tab standing, over the noting
/// plugin and the recording opener, its scaffold's startup action
/// retired so a pump reads the queued action alone. The scaffold is
/// built with the list empty and `listed` is written after it, the
/// way a reload lands: the gate is seen reading the live config.
fn outside_shell<'a>(
    tag: &str,
    listed: &[&str],
    cx: &'a mut gpui::TestAppContext,
) -> OutsideWire<'a> {
    let (shell, verbs, _tray, cx) = shell_with_verb_wire(cx, window_test_config());
    let dir = ScratchDir::new(tag);
    let plugins = noting_plugin(&dir.0);
    let scratch = dir.0.clone();
    keep_scratch(dir);
    let (opener, seen) = recording_opener();
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.lua_host = dropterm::core::lua_host::LuaHost::new(plugins);
            shell.open_url_opener = opener;
            shell.config.outside_link_namespaces =
                listed.iter().map(|name| (*name).to_owned()).collect();
        });
    });
    (shell, verbs, seen, scratch, cx)
}

/// The asks the plugin noted, a line each.
fn notes(scratch: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(scratch.join("saw"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The surface's state as the machine holds it.
fn surface_state(
    shell: &Entity<Shell>,
    cx: &mut gpui::VisualTestContext,
) -> dropterm::core::surface_lifecycle::SurfaceState {
    cx.update(|_window, cx| shell.read(cx).machine.state)
}

/// An accepted link reaches the door once, asked on the active tab
/// with the outside way in and the hit the gate returned; two links
/// are two asks, in their order.
#[gpui::test]
fn an_accepted_outside_link_opens_from_the_active_tab(cx: &mut gpui::TestAppContext) {
    let (shell, verbs, seen, scratch, cx) = outside_shell("outside-open", &["dropterm"], cx);
    let tab = cx
        .update(|_window, cx| shell.read(cx).tabs.active_id())
        .expect("a tab stands");
    verbs
        .send(cli::Action::OpenLinks {
            uris: vec![STATUS_BAR.to_owned(), CLOSE_OTHERS.to_owned()],
        })
        .expect("the links queue");
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    assert_eq!(
        opens_standing(&shell, cx),
        2,
        "each accepted link stands as one open"
    );
    let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
    assert!(settled, "the claims settled both opens");
    assert_eq!(
        notes(&scratch),
        [
            format!("outside\t{}\t{STATUS_BAR}\ttagged\t{STATUS_BAR}", tab.0),
            format!("outside\t{}\t{CLOSE_OTHERS}\ttagged\t{CLOSE_OTHERS}", tab.0),
        ],
        "each ask carried the outside way in, the active tab and the hit the gate returned, once"
    );
    assert!(
        seen.borrow().is_empty(),
        "a claim opens nothing through the floor: {:?}",
        seen.borrow()
    );
}

/// A refused link never reaches the door and costs one line, the
/// address and the gate's reason in it. An empty list refuses every
/// link, one line each.
#[gpui::test]
fn a_refused_outside_link_never_opens_and_costs_one_log_line(cx: &mut gpui::TestAppContext) {
    let (shell, verbs, seen, scratch, cx) = outside_shell("outside-refused", &[], cx);
    let tab = cx.update(|_window, cx| shell.read(cx).tabs.active_id());
    verbs
        .send(cli::Action::OpenLinks {
            uris: vec![STATUS_BAR.to_owned(), AGENT_PING.to_owned()],
        })
        .expect("the links queue");
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    assert_eq!(
        opens_standing(&shell, cx),
        0,
        "a refused link opens nothing"
    );
    cx.executor().advance_clock(Duration::from_millis(101));
    cx.run_until_parked();
    assert!(notes(&scratch).is_empty(), "the host was never asked");
    assert!(
        seen.borrow().is_empty(),
        "and the floor never ran: {:?}",
        seen.borrow()
    );
    let listed = cx.update(|_window, cx| shell.read(cx).config.outside_link_namespaces.clone());
    let lines: Vec<String> = [STATUS_BAR, AGENT_PING]
        .into_iter()
        .map(|uri| outside_link_outcome(uri, &listed, tab).expect_err("refused"))
        .collect();
    assert_eq!(lines.len(), 2, "one line a refused link");
    assert_eq!(
        lines,
        [
            format!(
                "dropterm: outside link '{STATUS_BAR}' refused: {}",
                dropterm::core::links::outside_link_not_allowed("dropterm")
            ),
            format!(
                "dropterm: outside link '{AGENT_PING}' refused: {}",
                dropterm::core::links::outside_link_not_allowed("agent")
            ),
        ],
        "each line names the address and the gate's reason"
    );
}

/// With no tab standing, an accepted link is dropped with one line
/// and the door is never reached: nothing is asked, nothing stands,
/// and no floor follows.
#[gpui::test]
fn an_outside_link_with_no_open_tab_is_dropped_logged(cx: &mut gpui::TestAppContext) {
    let dir = ScratchDir::new("outside-no-tab");
    let plugins = noting_plugin(&dir.0);
    let scratch = dir.0.clone();
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    let (opener, seen) = recording_opener();
    let listed = vec!["dropterm".to_owned()];
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.open_url_opener = opener;
            shell.config.outside_link_namespaces = listed.clone();
        });
    });
    assert!(
        cx.update(|cx| shell.read(cx).tabs.active_id()).is_none(),
        "no tab stands"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.outside_links(&[STATUS_BAR.to_owned()], cx);
        });
    });
    assert_eq!(opens_standing(&shell, cx), 0, "nothing stands as pending");
    cx.executor().advance_clock(Duration::from_millis(101));
    cx.run_until_parked();
    assert!(
        seen.borrow().is_empty(),
        "nothing opens and no timer follows: {:?}",
        seen.borrow()
    );
    assert!(notes(&scratch).is_empty(), "the host was never asked");
    let line = outside_link_outcome(STATUS_BAR, &listed, None).expect_err("dropped");
    assert_eq!(
        line,
        format!("dropterm: outside link '{STATUS_BAR}' dropped: no tab stands"),
        "one line, naming the address"
    );
}

/// The line is one line whatever the address carries. A printed line
/// cannot be read headless, so the pin reads the string the shell
/// prints: a control character in an address another program sent
/// never reaches it raw, and a long address is cut, on either road.
#[test]
fn an_outside_line_names_the_address_as_one_line() {
    let carried = "https://example.org/x\nY";
    assert_eq!(
        outside_link_outcome(carried, &[], Some(TabId(0))).expect_err("refused"),
        format!(
            "dropterm: outside link 'https://example.org/x\\nY' refused: {}",
            dropterm::core::links::outside_link_not_allowed("https://example.org/x\\nY")
        ),
        "the refused road, its reason included"
    );
    let listed = vec!["agent".to_owned()];
    let long = format!(
        "dropterm://agent.open?x={}&y={}",
        "a".repeat(150),
        "b".repeat(150)
    );
    assert!(
        dropterm::core::links::outside_link(&long, &listed).is_ok(),
        "the long address is one the gate accepts"
    );
    assert_eq!(
        outside_link_outcome(&long, &listed, None).expect_err("dropped"),
        format!(
            "dropterm: outside link '{}...' dropped: no tab stands",
            &long[..dropterm::core::links::PRINTED_LINK_CHARS]
        ),
        "the dropped road"
    );
}

/// Neither path moves the surface: hidden or shown, the machine's
/// state is the same before and after, and nothing rides the pump:
/// no show, no hide, no focus, no tab verb, no pane signal. The
/// accepted link is still asked, so quiet is not idle.
#[gpui::test]
fn an_outside_link_never_requests_a_show_or_toggle(cx: &mut gpui::TestAppContext) {
    let (shell, verbs, _seen, scratch, cx) = outside_shell("outside-quiet", &["dropterm"], cx);
    let tab = cx
        .update(|_window, cx| shell.read(cx).tabs.active_id())
        .expect("a tab stands");
    let batch = || cli::Action::OpenLinks {
        uris: vec![STATUS_BAR.to_owned(), AGENT_PING.to_owned()],
    };
    let send_and_pump = |cx: &mut gpui::VisualTestContext| {
        verbs.send(batch()).expect("the links queue");
        cx.update(|_window, cx| shell.update(cx, Shell::pump))
    };

    // Hidden: the usual state when a link arrives.
    let before = surface_state(&shell, cx);
    assert_eq!(before, SurfaceState::Hidden, "the scaffold stands hidden");
    let pumped = send_and_pump(cx);
    assert_eq!(
        surface_state(&shell, cx),
        before,
        "hidden before, hidden after"
    );
    assert!(
        pumped.actions.is_empty(),
        "no show, hide or focus rides the pump: {:?}",
        pumped.actions
    );
    assert!(pumped.tab_verbs.is_empty(), "no tab verb rides it");
    assert!(!pumped.quit, "and it is no quit");
    assert_eq!(
        opens_standing(&shell, cx),
        1,
        "the accepted link was still asked"
    );

    // Shown: a toggle arriving here would hide.
    let handle = dropterm::core::intent::SurfaceHandle::next();
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.machine.state = SurfaceState::Shown(handle);
        });
    });
    let pumped = send_and_pump(cx);
    assert_eq!(
        surface_state(&shell, cx),
        SurfaceState::Shown(handle),
        "shown before, shown after"
    );
    assert!(
        pumped.actions.is_empty(),
        "no show, hide or focus rides the pump: {:?}",
        pumped.actions
    );
    assert!(pumped.tab_verbs.is_empty() && !pumped.quit);
    assert!(
        cx.update(|_window, cx| shell.read(cx).pane_signals.try_recv())
            .is_err(),
        "no pane signal stands"
    );

    let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
    assert!(settled, "the claims settled both opens");
    let note = format!("outside\t{}\t{STATUS_BAR}\ttagged\t{STATUS_BAR}", tab.0);
    assert_eq!(
        notes(&scratch),
        [note.clone(), note],
        "the accepted link was asked once a batch, and the refused one never"
    );
}

/// The arm peels off ahead of the toggle debounce: a toggle and a
/// link queued together are dispatched inside one pump, and the
/// window the toggle arms is still closed when the pump has returned,
/// so it was closed when the link was dispatched behind the toggle
/// inside it. The link reaches the door anyway.
#[gpui::test]
fn an_outside_link_survives_the_toggle_debounce(cx: &mut gpui::TestAppContext) {
    let (shell, verbs, _seen, scratch, cx) = outside_shell("outside-debounce", &["dropterm"], cx);
    let tab = cx
        .update(|_window, cx| shell.read(cx).tabs.active_id())
        .expect("a tab stands");
    verbs.send(cli::Action::Toggle).expect("the toggle queues");
    verbs
        .send(cli::Action::OpenLinks {
            uris: vec![STATUS_BAR.to_owned()],
        })
        .expect("the links queue");
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    let armed = cx.update(|_window, cx| {
        shell.update(cx, |shell, _| shell.machine.toggle_accepted(Instant::now()))
    });
    assert!(
        !armed,
        "the toggle's debounce window is still closed after the pump"
    );
    assert_eq!(
        opens_standing(&shell, cx),
        1,
        "the link reached the door inside the window"
    );
    let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
    assert!(settled, "the claim settled the open");
    assert_eq!(
        notes(&scratch),
        [format!(
            "outside\t{}\t{STATUS_BAR}\ttagged\t{STATUS_BAR}",
            tab.0
        )],
        "the ask carried the outside way in and the active tab"
    );
}
