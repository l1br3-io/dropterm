use super::link_hooks::{recording_opener, refusing_opener};
use super::*;
// --- link-open Task 4: the one door, and its settle ---

/// The claim: the plugin takes the link.
const CLAIM: &str = "return { handled = true }";

/// The refusal: the plugin hands back the text the verdict shows.
const WARN: &str = "return { warn = 'not from this plugin' }";

/// The pass: the plugin leaves the link to the floor.
pub(super) const PASS: &str = "return nil";

/// A handler that outlives the bound before it claims: nothing
/// answers inside the 100 ms, and what answers then is stale.
const DAWDLE: &str = "io.popen('sleep 0.3'):close() local i = 0 \
     while i < 200000 do i = i + 1 end return { handled = true }";

/// One plugin whose `link-open` handler notes what the ask carried
/// (the way in, the tab, the address) into `<scratch>/saw` and then
/// answers as `answer` says. Its `mark` handler writes the file it is
/// told to: the host is serial, so that file stands only once every
/// command before the mark was answered.
fn plugin_script(scratch: &std::path::Path, answer: &str) -> String {
    format!(
        "local d = require('dropterm')\n\
         d.on('link-open', function(p)\n\
         local f = assert(io.open('{}/saw', 'w'))\n\
         f:write(p.via, '\\t', p.tab, '\\t', p.url, '\\n')\n\
         f:close()\n\
         {answer}\n\
         end)\n\
         d.on('mark', function(p)\n\
         local f = assert(io.open(p.path, 'w'))\n\
         f:write('x')\n\
         f:close()\n\
         end)",
        scratch.display()
    )
}

/// A shell over that one plugin, its opener recording every address
/// it is handed, and no tab: the settle tests' rig before its tab
/// stands. The scratch dir comes back for the files the fixture
/// writes.
fn link_shell_tabless(
    tag: &str,
    answer: &str,
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<Shell>,
    std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    std::path::PathBuf,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new(tag);
    let plugins = dir.0.join("plugins");
    std::fs::create_dir_all(plugins.join("one")).expect("plugin dir");
    std::fs::write(
        plugins.join("one").join("plugin.lua"),
        plugin_script(&dir.0, answer),
    )
    .expect("fixture script");
    let shell = shell_over_plugins(plugins, cx);
    let scratch = dir.0.clone();
    keep_scratch(dir);
    let (opener, seen) = recording_opener();
    cx.update(|cx| shell.update(cx, |shell, _| shell.open_url_opener = opener));
    (shell, seen, scratch)
}

/// `link_shell_tabless` with one tab standing: the rig every settle
/// test drives.
pub(super) fn link_shell(
    tag: &str,
    answer: &str,
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<Shell>,
    std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    std::path::PathBuf,
) {
    let (shell, seen, scratch) = link_shell_tabless(tag, answer, cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    (shell, seen, scratch)
}

/// A tagged hit for `url`.
fn a_link(url: &str) -> dropterm::core::links::LinkHit {
    dropterm::core::links::LinkHit {
        kind: dropterm::core::links::LinkKind::Tagged,
        url: url.to_owned(),
        text: url.to_owned(),
        path: None,
        line: None,
        col: None,
    }
}

/// Open one link through the one door, the way the click arm and
/// the menu row do.
fn open_a_link(
    shell: &Entity<Shell>,
    via: dropterm::core::links::LinkVia,
    url: &str,
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| shell.update(cx, |shell, cx| shell.open_link(via, a_link(url), cx)));
}

/// Drain the host one event at a time until `done` holds, the lua-host
/// tests' wait rule: no silence heuristic, the deadline bounds the
/// loop. Whether it ever held is the caller's first assert.
pub(super) fn drain_until(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    done: impl Fn(&Shell) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let held = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                loop {
                    if done(shell) {
                        return true;
                    }
                    if !shell.drain_one_lua_host_event(cx) {
                        return false;
                    }
                }
            })
        });
        if held || Instant::now() >= deadline {
            return held;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Wait until the host answered the open: a `mark` command queued
/// behind the ask leaves its file once the ask was answered, so the
/// reply then stands in the shell's channel, unread. Whether it ever
/// landed is the caller's first assert.
fn wait_for_the_answer(
    shell: &Entity<Shell>,
    scratch: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> bool {
    let marker = scratch.join("answered");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "mark".to_owned(),
                    payload: serde_json::json!({ "path": marker }),
                });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if marker.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// Let the open's timer fire: the test clock moves past the bound
/// and the queued work runs.
fn let_the_timer_fire(cx: &mut gpui::TestAppContext) {
    cx.executor().advance_clock(Duration::from_millis(101));
    cx.run_until_parked();
}

pub(super) fn opens_standing(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> usize {
    cx.update(|cx| shell.read(cx).link_opens.len())
}

fn the_verdict(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Option<String> {
    cx.update(|cx| shell.read(cx).link_verdict.clone())
        .map(|(text, _)| text)
}

/// The pins the chunk's `just test settle_link` reaches, alone in a
/// module so the filter selects exactly these.
mod settle_link {
    use super::*;
    use dropterm::core::links::LinkVia;
    use dropterm::core::lua_host::LinkAnswer;

    /// A claim ends the open: nothing opens, nothing shows, and the
    /// ask carried the way in and the active tab.
    #[gpui::test]
    fn a_claimed_answer_settles_the_open_with_nothing_shown(cx: &mut gpui::TestAppContext) {
        let (shell, seen, scratch) = link_shell("settle-claimed", CLAIM, cx);
        let tab = cx
            .update(|cx| shell.read(cx).tabs.active_id())
            .expect("a tab stands");
        open_a_link(&shell, LinkVia::Click, "https://example.org/a", cx);
        assert_eq!(opens_standing(&shell, cx), 1, "the open stands as pending");
        let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
        assert!(settled, "the claim settled the open");
        assert!(
            seen.borrow().is_empty(),
            "a claim opens nothing through the floor: {:?}",
            seen.borrow()
        );
        assert_eq!(the_verdict(&shell, cx), None, "and shows nothing");
        assert_eq!(
            std::fs::read_to_string(scratch.join("saw")).expect("the handler's note"),
            format!("click\t{}\thttps://example.org/a\n", tab.0),
            "the ask carried the way in and the active tab"
        );
    }

    /// A refusal shows its text as the verdict and opens nothing.
    #[gpui::test]
    fn a_warn_answer_shows_the_verdict(cx: &mut gpui::TestAppContext) {
        let (shell, seen, scratch) = link_shell("settle-warn", WARN, cx);
        open_a_link(&shell, LinkVia::Menu, "https://example.org/b", cx);
        let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
        assert!(settled, "the refusal settled the open");
        assert_eq!(
            the_verdict(&shell, cx).as_deref(),
            Some("not from this plugin"),
            "the verdict shows the plugin's text"
        );
        assert!(
            seen.borrow().is_empty(),
            "a refusal opens nothing: {:?}",
            seen.borrow()
        );
        assert!(
            std::fs::read_to_string(scratch.join("saw"))
                .is_ok_and(|note| note.starts_with("menu\t")),
            "the menu's way in rode the ask"
        );
    }

    /// A pass runs the safety net: the rule's open, through the
    /// opener seam, landing the way a landed launch does.
    #[gpui::test]
    fn a_pass_answer_runs_the_safety_net(cx: &mut gpui::TestAppContext) {
        let (shell, seen, _scratch) = link_shell("settle-pass", PASS, cx);
        open_a_link(&shell, LinkVia::Click, "https://example.org/c", cx);
        let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
        assert!(settled, "the pass settled the open");
        assert_eq!(
            seen.borrow().as_slice(),
            ["https://example.org/c"],
            "the floor opened it once"
        );
        assert_eq!(
            the_verdict(&shell, cx),
            None,
            "an open that lands shows nothing"
        );
        assert!(
            matches!(
                cx.update(|cx| shell.read(cx).pane_signals.try_recv()),
                Ok(view::PaneSignal::Hide)
            ),
            "the landed open hides: the funnel's signal stands"
        );
    }

    /// Nothing answers inside the bound: the timer runs the safety
    /// net, and the answer that comes after it opens nothing more.
    #[gpui::test]
    fn the_timer_runs_the_safety_net_when_nothing_answers(cx: &mut gpui::TestAppContext) {
        let (shell, seen, scratch) = link_shell("settle-timer", DAWDLE, cx);
        open_a_link(&shell, LinkVia::Click, "https://example.org/d", cx);
        let_the_timer_fire(cx);
        assert_eq!(
            seen.borrow().as_slice(),
            ["https://example.org/d"],
            "the bound's end runs the safety net"
        );
        assert_eq!(opens_standing(&shell, cx), 0, "the timer settled the open");
        assert!(
            wait_for_the_answer(&shell, &scratch, cx),
            "the dawdler answered in the end"
        );
        cx.update(|cx| shell.update(cx, Shell::drain_lua_host));
        assert_eq!(
            seen.borrow().len(),
            1,
            "the stale answer that landed opens nothing more"
        );
        assert_eq!(the_verdict(&shell, cx), None);
    }

    /// A host that is gone skips the ask and the timer: the floor
    /// runs inside the open, and nothing follows.
    #[gpui::test]
    fn a_dead_host_runs_the_safety_net_at_once(cx: &mut gpui::TestAppContext) {
        let (shell, seen, _scratch) = link_shell("settle-dead-host", CLAIM, cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.lua_host = dropterm::core::lua_host::LuaHost::dead();
            });
        });
        open_a_link(&shell, LinkVia::Click, "https://example.org/e", cx);
        assert_eq!(
            seen.borrow().as_slice(),
            ["https://example.org/e"],
            "the floor ran inside the open"
        );
        assert_eq!(
            opens_standing(&shell, cx),
            0,
            "nothing waits on a host that is gone"
        );
        let_the_timer_fire(cx);
        assert_eq!(seen.borrow().len(), 1, "and no timer follows");
        assert_eq!(the_verdict(&shell, cx), None);
    }

    /// An answer for an open the timer already settled moves
    /// nothing: neither a claim nor a refusal after the fact.
    #[gpui::test]
    fn a_late_answer_for_a_settled_open_changes_nothing(cx: &mut gpui::TestAppContext) {
        let (shell, seen, _scratch) = link_shell("settle-late", DAWDLE, cx);
        open_a_link(&shell, LinkVia::Click, "https://example.org/f", cx);
        let token = cx.update(|cx| shell.read(cx).link_opens[0].token);
        let_the_timer_fire(cx);
        assert_eq!(seen.borrow().len(), 1, "the timer settled it first");
        for late in [
            LinkAnswer::Claimed,
            LinkAnswer::Warn("after the fact".to_owned()),
        ] {
            cx.update(|cx| shell.update(cx, |shell, cx| shell.settle_link(token, Some(late), cx)));
        }
        assert_eq!(seen.borrow().len(), 1, "a late answer opens nothing more");
        assert_eq!(the_verdict(&shell, cx), None, "and shows nothing");
        assert_eq!(opens_standing(&shell, cx), 0);
    }

    /// A second answer for an open a first already settled moves
    /// nothing, the real reply that follows it included.
    #[gpui::test]
    fn a_repeated_answer_for_a_settled_open_changes_nothing(cx: &mut gpui::TestAppContext) {
        let (shell, seen, scratch) = link_shell("settle-repeated", CLAIM, cx);
        open_a_link(&shell, LinkVia::Click, "https://example.org/g", cx);
        let token = cx.update(|cx| shell.read(cx).link_opens[0].token);
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.settle_link(token, Some(LinkAnswer::Warn("once".to_owned())), cx);
                shell.settle_link(token, Some(LinkAnswer::Pass), cx);
            });
        });
        assert_eq!(
            the_verdict(&shell, cx).as_deref(),
            Some("once"),
            "the first answer stands"
        );
        assert!(
            wait_for_the_answer(&shell, &scratch, cx),
            "the plugin answered in the end"
        );
        cx.update(|cx| shell.update(cx, Shell::drain_lua_host));
        let_the_timer_fire(cx);
        assert!(
            seen.borrow().is_empty(),
            "the repeated answer opened nothing: {:?}",
            seen.borrow()
        );
        assert_eq!(the_verdict(&shell, cx).as_deref(), Some("once"));
    }

    /// A stale answer settles nothing: the drain drops it as every
    /// ask's is dropped, the open still stands, and the timer is what
    /// settles it.
    #[gpui::test]
    fn a_stale_answer_is_dropped_and_the_timer_settles(cx: &mut gpui::TestAppContext) {
        let (shell, seen, scratch) = link_shell("settle-stale", DAWDLE, cx);
        open_a_link(&shell, LinkVia::Click, "https://example.org/h", cx);
        assert!(
            wait_for_the_answer(&shell, &scratch, cx),
            "the dawdler answered"
        );
        cx.update(|cx| shell.update(cx, Shell::drain_lua_host));
        assert_eq!(
            opens_standing(&shell, cx),
            1,
            "a stale answer settles nothing"
        );
        assert!(seen.borrow().is_empty(), "and opens nothing");
        let_the_timer_fire(cx);
        assert_eq!(
            seen.borrow().as_slice(),
            ["https://example.org/h"],
            "the timer settles the open the stale answer left standing"
        );
        assert_eq!(opens_standing(&shell, cx), 0);
    }

    /// An answer that crossed the channel before the bound's timer
    /// ran is read first: the claim stands and the floor never runs.
    #[gpui::test]
    fn an_answer_racing_the_timer_is_read_before_the_safety_net(cx: &mut gpui::TestAppContext) {
        let (shell, seen, scratch) = link_shell("settle-racing", CLAIM, cx);
        open_a_link(&shell, LinkVia::Click, "https://example.org/i", cx);
        assert!(
            wait_for_the_answer(&shell, &scratch, cx),
            "the plugin answered"
        );
        assert_eq!(
            opens_standing(&shell, cx),
            1,
            "nothing has read the answer yet"
        );
        let_the_timer_fire(cx);
        assert!(
            seen.borrow().is_empty(),
            "the answer was read first: the claim stands, the floor never ran: {:?}",
            seen.borrow()
        );
        assert_eq!(opens_standing(&shell, cx), 0, "the claim settled the open");
        assert_eq!(the_verdict(&shell, cx), None);
    }
}

/// The door with no tab to open from (beyond the chunk's nine pins):
/// the ask is never made, so nothing stands and nothing follows.
mod no_tab {
    use super::*;
    use dropterm::core::links::LinkVia;

    #[gpui::test]
    fn an_open_with_no_tab_standing_asks_nothing(cx: &mut gpui::TestAppContext) {
        let (shell, seen, _scratch) = link_shell_tabless("door-no-tab", CLAIM, cx);
        open_a_link(&shell, LinkVia::Click, "https://example.org/k", cx);
        assert_eq!(opens_standing(&shell, cx), 0, "nothing stands as pending");
        let_the_timer_fire(cx);
        assert!(
            seen.borrow().is_empty(),
            "nothing opens and no timer follows: {:?}",
            seen.borrow()
        );
        assert_eq!(the_verdict(&shell, cx), None);
    }
}

/// The floor's own three arms, each through the settle (beyond the
/// chunk's nine pins: the acceptance names all three).
mod the_floor {
    use super::*;
    use dropterm::core::links::LinkVia;

    /// An open the system refuses shows its verdict and lands
    /// nothing: no hide follows a launch that never happened.
    #[gpui::test]
    fn a_refused_open_shows_the_verdict_and_lands_nothing(cx: &mut gpui::TestAppContext) {
        let (shell, _default, _scratch) = link_shell("floor-refused", PASS, cx);
        let (opener, asked) = refusing_opener("no handler for this kind");
        cx.update(|cx| shell.update(cx, |shell, _| shell.open_url_opener = opener));
        open_a_link(&shell, LinkVia::Click, "https://example.org/j", cx);
        let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
        assert!(settled, "the pass settled the open");
        assert_eq!(asked.borrow().len(), 1, "the opener was asked once");
        assert_eq!(
            the_verdict(&shell, cx).as_deref(),
            Some(dropterm::core::links::NOTHING_OPENS_THIS_KIND),
            "the refusal is the verdict"
        );
        assert!(
            cx.update(|cx| shell.read(cx).pane_signals.try_recv())
                .is_err(),
            "a refused open lands nothing"
        );
    }

    /// A `dropterm.` action nobody took runs its palette row on the
    /// tab the link was opened from.
    #[gpui::test]
    fn the_floor_runs_a_dropterm_action_through_the_palette_row(cx: &mut gpui::TestAppContext) {
        let (shell, seen, _scratch) = link_shell("floor-run", PASS, cx);
        let tab = cx
            .update(|cx| shell.read(cx).tabs.active_id())
            .expect("a tab stands");
        open_a_link(
            &shell,
            LinkVia::Click,
            "dropterm://dropterm.close-others",
            cx,
        );
        let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
        assert!(settled, "the pass settled the open");
        let parked = cx.update(|cx| shell.read(cx).pending_row_run.clone());
        let (on, command) = parked.expect("the floor parked the row's run");
        assert_eq!(on, tab, "on the tab the link was opened from");
        assert_eq!(command.id, "close-others", "the row the address names");
        assert!(seen.borrow().is_empty(), "a row run opens no address");
        assert_eq!(the_verdict(&shell, cx), None);
    }

    /// A file on another machine is the rule's verdict, shown.
    #[gpui::test]
    fn the_floor_shows_a_foreign_file_s_verdict(cx: &mut gpui::TestAppContext) {
        let (shell, seen, _scratch) = link_shell("floor-verdict", PASS, cx);
        open_a_link(&shell, LinkVia::Click, "file://otherhost/etc/passwd", cx);
        let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
        assert!(settled, "the pass settled the open");
        assert_eq!(
            the_verdict(&shell, cx).as_deref(),
            Some(dropterm::core::links::THAT_FILE_IS_ON_ANOTHER_MACHINE),
            "the rule's verdict shows"
        );
        assert!(seen.borrow().is_empty(), "and nothing opens");
    }
}

/// The menu's two link rows (link-open Task 5): the pins the chunk's
/// `just test link_rows` reaches on the shell's side, alone in a
/// module so the filter selects exactly these.
mod link_rows {
    use super::*;
    use crate::context_menu::Pick;
    use dropterm::core::context_menu::Item;

    /// Pick a menu row on `shell`: a pick needs a window, and the
    /// empty one stands for it.
    fn pick(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>, item: Item) {
        cx.add_empty_window().update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.context_menu_pick(Pick::Item(item), window, cx);
            });
        });
    }

    /// The menu's Open link is the same door: the ask rides with the
    /// menu's way in and the link the row carried, and a claim ends it
    /// with nothing shown.
    #[gpui::test]
    fn open_link_from_the_menu_calls_the_same_open(cx: &mut gpui::TestAppContext) {
        let (shell, seen, scratch) = link_shell("link-rows-open", CLAIM, cx);
        pick(cx, &shell, Item::OpenLink(a_link("https://example.org/m")));
        let settled = drain_until(&shell, cx, |shell| shell.link_opens.is_empty());
        assert!(settled, "the claim settled the menu's open");
        assert!(
            seen.borrow().is_empty(),
            "a claim opens nothing: {:?}",
            seen.borrow()
        );
        assert_eq!(the_verdict(&shell, cx), None);
        assert!(
            std::fs::read_to_string(scratch.join("saw"))
                .is_ok_and(|note| note.starts_with("menu\t")),
            "the ask carried the menu's way in"
        );
    }

    /// Copy link address puts the row's address on the clipboard, the
    /// store the headless tests read, and asks nothing.
    #[gpui::test]
    fn copy_link_writes_the_address_to_the_test_clipboard_store(cx: &mut gpui::TestAppContext) {
        let (shell, seen, _scratch) = link_shell("link-rows-copy", CLAIM, cx);
        pick(
            cx,
            &shell,
            Item::CopyLink("https://example.org/n".to_owned()),
        );
        let copied = cx
            .update(|cx| cx.read_from_clipboard())
            .and_then(|copied| copied.text());
        assert_eq!(
            copied,
            Some("https://example.org/n".to_owned()),
            "the address is on the clipboard"
        );
        assert!(
            seen.borrow().is_empty(),
            "a copy opens nothing: {:?}",
            seen.borrow()
        );
        assert_eq!(opens_standing(&shell, cx), 0, "and asks nothing");
    }
}
