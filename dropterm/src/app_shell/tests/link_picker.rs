use super::gnome_extension::terminal_window;
use super::link_open::{PASS, drain_until, link_shell, opens_standing};
use super::*;
// --- link-picker Task 4: the chord stands the picker, Enter opens ---

use alacritty_terminal::term::TermMode;
use dropterm::core::links::LinkHit;

/// Two addresses nothing else on the rig's screen spells.
const FIRST: &str = "https://example.org/a";
const SECOND: &str = "https://example.org/b";

type Engine = Arc<Mutex<dropterm::core::terminal::Terminal>>;

const PRIMARY_SHIFT_E: &str = if cfg!(target_os = "macos") {
    "cmd-shift-e"
} else {
    "ctrl-shift-e"
};

/// The picker's rig: a live `/bin/sh` pane under the one tab, the
/// link plugin passing every open to the floor, its opener recording
/// what opens, and the shell hosted in its own window the way the app
/// hosts it, with the boot's own Escape for the palette's context
/// bound. The pane is real I/O, so the rig allows parking itself.
#[allow(clippy::type_complexity)]
fn picker_rig(
    tag: &str,
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<Shell>,
    Engine,
    gpui::VisualTestContext,
    std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    std::path::PathBuf,
) {
    let (shell, seen, scratch) = link_shell(tag, PASS, cx);
    cx.update(|cx| cx.background_executor().allow_parking());
    let (_pane, engine) = boot_a_live_pane(&shell, cx);
    // The boot's palette binding: the container's own Escape.
    cx.update(|cx| {
        cx.bind_keys([gpui::KeyBinding::new(
            "escape",
            crate::app_shell::DismissPalette,
            Some("palette"),
        )]);
    });
    let visual = terminal_window(&shell, cx);
    (shell, engine, visual, seen, scratch)
}

/// The active tab's id: the tab every verb here is fired on.
fn active_tab(visual: &mut gpui::VisualTestContext, shell: &Entity<Shell>) -> TabId {
    visual.update(|_, cx| shell.read(cx).tabs.active_id().expect("a tab stands"))
}

/// Fire a shell verb the way the keyboard's handoff fires it, on the
/// active tab, in the rig's window.
fn fire(
    visual: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    action: &crate::terminal::input::TermAction,
) {
    let tab = active_tab(visual, shell);
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.shell_verb(action, tab, window, cx));
    });
}

/// The link picker's verb.
fn picker_verb(visual: &mut gpui::VisualTestContext, shell: &Entity<Shell>) {
    fire(
        visual,
        shell,
        &crate::terminal::input::TermAction::LinkPicker,
    );
}

/// The command palette's verb.
fn palette_verb(visual: &mut gpui::VisualTestContext, shell: &Entity<Shell>) {
    fire(
        visual,
        shell,
        &crate::terminal::input::TermAction::CommandPalette,
    );
}

/// Whatever stands in the shell's one palette seat.
fn seat(
    visual: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
) -> Option<Entity<crate::palette::Palette>> {
    visual.update(|_, cx| shell.read(cx).palette.clone())
}

/// Type `line` into the shell and run it.
fn run_in_the_shell(engine: &Engine, line: &str) {
    engine
        .lock()
        .expect("engine lock")
        .input_no_scroll(format!("{line}\r").into_bytes());
}

/// Wait until `done` reads true off the engine, pumping it the way
/// the pane's paint does; false at the deadline, five seconds. The
/// reader thread parses the child's output under the same lock, so a
/// look can land mid-line: a caller's witness is a whole state, never
/// a row that merely appeared.
fn wait_for_engine(
    engine: &Engine,
    done: impl Fn(&dropterm::core::terminal::Terminal) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let held = {
            let mut engine = engine.lock().expect("engine lock");
            engine.update();
            done(&engine)
        };
        if held || Instant::now() >= deadline {
            return held;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The screen's rows, as the engine reads them.
fn screen_rows(engine: &Engine) -> Vec<String> {
    engine.lock().expect("engine lock").visible_rows()
}

/// The links on the pane's visible screen, in reading order, the
/// gather the picker's own open reads.
fn links_on_screen(engine: &Engine) -> Vec<LinkHit> {
    engine.lock().expect("engine lock").links_on_screen()
}

fn urls(hits: &[LinkHit]) -> Vec<&str> {
    hits.iter().map(|hit| hit.url.as_str()).collect()
}

/// The row printed after the links: the shell's prompt lands after
/// the last line a command printed, and plain text keeps it off a
/// link.
const PLAIN: &str = "plain text, no link in it";

/// Print `links` on the pane's screen, each on a row of its own
/// under an empty first row, after `lead` (the escapes a child
/// prints first, none for most pins), and wait until the engine
/// gathers exactly those links: the screen settled and pumped, the
/// state a chord lands on. The shell echoes what is typed, and the
/// command's own output wipes that echo away. Returns the gather.
fn print_links(engine: &Engine, lead: &str, links: &[&str]) -> Vec<LinkHit> {
    let formats = "\n%s".repeat(links.len() + 1);
    let words = links
        .iter()
        .chain(std::iter::once(&PLAIN))
        .map(|line| format!("'{line}'"))
        .collect::<Vec<_>>()
        .join(" ");
    run_in_the_shell(
        engine,
        &format!("printf '{lead}\\033[2J\\033[H{formats}' {words}"),
    );
    let settled = wait_for_engine(engine, |engine| {
        let rows = engine.visible_rows();
        !rows.iter().any(|row| row.contains("printf")) && urls(&engine.links_on_screen()) == links
    });
    assert!(
        settled,
        "the screen never settled on its links: rows {:?}, gathered {:?}",
        screen_rows(engine),
        urls(&links_on_screen(engine))
    );
    links_on_screen(engine)
}

/// The chord stands the picker over the active pane with that
/// screen's links as its rows, and the chord again closes it
/// (link-picker spec, criteria 1 and 2): the verb fired the way the
/// keyboard's handoff fires it, and the chord pressed on the picker's
/// own keyboard, where it is the surface's toggle.
#[gpui::test]
fn the_link_picker_chord_opens_over_the_active_pane(cx: &mut gpui::TestAppContext) {
    let (shell, engine, mut visual, _seen, _scratch) = picker_rig("picker-opens", cx);
    let hits = print_links(&engine, "", &[FIRST, SECOND]);

    picker_verb(&mut visual, &shell);
    let picker = seat(&mut visual, &shell).expect("the chord stands the picker");
    assert_eq!(
        visual.update(|_, cx| picker.read(cx).catalog(cx)),
        crate::palette::link_rows(&hits),
        "the picker's rows are that screen's links, in reading order"
    );

    picker_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_none(),
        "the chord again closes it"
    );

    picker_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_some(),
        "arranged: the picker stands again"
    );
    visual.run_until_parked();
    visual.simulate_keystrokes(PRIMARY_SHIFT_E);
    visual.run_until_parked();
    assert!(
        seat(&mut visual, &shell).is_none(),
        "the chord pressed while the picker holds the keyboard closes it"
    );
}

/// One key-context modal at a time (link-picker spec, criterion 6):
/// the picker and the command palette share the shell's one seat, so
/// each chord closes the other's surface instead of stacking a second
/// modal over it.
#[gpui::test]
fn the_link_picker_and_the_command_palette_close_each_other(cx: &mut gpui::TestAppContext) {
    let (shell, engine, mut visual, _seen, _scratch) = picker_rig("picker-seat", cx);
    print_links(&engine, "", &[FIRST]);

    picker_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_some(),
        "arranged: the picker stands"
    );
    palette_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_none(),
        "the command palette's chord closes the picker"
    );

    palette_verb(&mut visual, &shell);
    let palette = seat(&mut visual, &shell).expect("arranged: the command palette stands");
    assert!(
        visual
            .update(|_, cx| palette.read(cx).catalog(cx))
            .iter()
            .any(|row| row.section != dropterm::core::palette::Section::Links),
        "and it is the command palette, over its command rows"
    );
    picker_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_none(),
        "the picker's chord closes the command palette"
    );
}

/// Enter opens the highlighted link once, through the one open path
/// (link-picker spec, criteria 3 and 5): the ask carries the picker
/// as the way in and the highlighted hit, the picker closes first,
/// and nothing else of the open machinery is the picker's.
#[gpui::test]
fn the_link_picker_s_enter_opens_the_highlighted_link(cx: &mut gpui::TestAppContext) {
    let (shell, engine, mut visual, seen, scratch) = picker_rig("picker-enter", cx);
    let hits = print_links(&engine, "", &[FIRST, SECOND]);
    let tab = active_tab(&mut visual, &shell);
    let token = visual.update(|_, cx| shell.read(cx).link_token);

    picker_verb(&mut visual, &shell);
    let picker = seat(&mut visual, &shell).expect("the chord stands the picker");
    visual.run_until_parked();
    assert!(
        visual
            .update(|_, cx| picker.read(cx).highlighted_row(cx))
            .is_none(),
        "nothing is highlighted at open, as on the command palette"
    );
    visual.simulate_keystrokes("down");
    visual.run_until_parked();
    let highlighted = visual
        .update(|_, cx| picker.read(cx).highlighted_row(cx))
        .expect("Down highlights the first row");
    assert_eq!(
        highlighted.verb,
        dropterm::core::palette::Verb::OpenLink(hits[0].clone()),
        "the highlight sits on the screen's first link"
    );

    visual.simulate_keystrokes("enter");
    visual.run_until_parked();
    assert!(
        seat(&mut visual, &shell).is_none(),
        "Enter closes the picker"
    );
    let settled = drain_until(&shell, &mut visual, |shell| shell.link_opens.is_empty());
    assert!(settled, "the open settled");
    assert_eq!(
        std::fs::read_to_string(scratch.join("saw")).expect("the plugin's note"),
        format!("picker\t{}\t{}\n", tab.0, hits[0].url),
        "the ask carried the picker as the way in, the tab and the highlighted link"
    );
    assert_eq!(
        seen.borrow().as_slice(),
        [FIRST],
        "the highlighted link opened, once"
    );
    assert_eq!(
        opens_standing(&shell, &mut visual),
        0,
        "nothing stands pending"
    );
    assert_eq!(
        visual.update(|_, cx| shell.read(cx).link_token),
        token + 1,
        "exactly one open was asked"
    );
    assert_eq!(
        visual.update(|_, cx| shell.read(cx).link_verdict.clone()),
        None,
        "an open that lands shows nothing"
    );
}

/// Escape closes the picker and returns the keyboard to the pane
/// (link-picker spec, criterion 3): the close path runs the palette's
/// own, capturing the repair handle at the same moment.
#[gpui::test]
fn the_link_picker_s_escape_closes_and_returns_the_keyboard(cx: &mut gpui::TestAppContext) {
    let (shell, engine, mut visual, _seen, _scratch) = picker_rig("picker-escape", cx);
    print_links(&engine, "", &[FIRST]);
    let pane_focus = visual.update(|_, cx| {
        shell
            .read(cx)
            .active_pane()
            .expect("the live pane is seated")
            .read(cx)
            .focus_handle()
    });

    picker_verb(&mut visual, &shell);
    let handle = visual
        .update(|_, cx| shell.read(cx).palette_focus.clone())
        .expect("the open captured the picker's handle");
    visual.run_until_parked();
    assert!(
        visual.update(|window, _| handle.is_focused(window)),
        "arranged: the picker's search holds the keyboard"
    );

    // Escape, and the close's capture read before any frame runs: the
    // first frame after a close is the repair itself, which hands the
    // keyboard back and drops the slot.
    visual.update(|window, cx| {
        window.dispatch_keystroke(gpui::Keystroke::parse("escape").expect("a keystroke"), cx);
        let read = shell.read(cx);
        assert!(read.palette.is_none(), "Escape closes the picker");
        assert!(
            read.palette_focus.is_none(),
            "the open's handle leaves with it"
        );
        assert_eq!(
            read.palette_focus_repair,
            Some(handle.clone()),
            "the close path captures the repair handle"
        );
    });
    visual.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    assert!(
        visual.update(|window, _| pane_focus.is_focused(window)),
        "one frame later the keyboard is back on the pane"
    );
    assert!(
        visual.update(|_, cx| shell.read(cx).palette_focus_repair.is_none()),
        "the repair slot drops once the keyboard has landed"
    );
}

/// A screen with no link stands the picker on no rows, carrying the
/// message for it (link-picker spec, criterion 6): Enter there opens
/// nothing, and Escape closes it.
#[gpui::test]
fn the_link_picker_stands_on_an_empty_screen(cx: &mut gpui::TestAppContext) {
    let (shell, engine, mut visual, seen, _scratch) = picker_rig("picker-empty", cx);
    print_links(&engine, "", &[]);
    let token = visual.update(|_, cx| shell.read(cx).link_token);

    picker_verb(&mut visual, &shell);
    let picker =
        seat(&mut visual, &shell).expect("the chord stands the picker on a screen with no link");
    let (rows, empty) =
        visual.update(|_, cx| (picker.read(cx).catalog(cx), picker.read(cx).empty_line(cx)));
    assert!(rows.is_empty(), "no row shows");
    assert_eq!(
        empty,
        Some("No links on this screen"),
        "the surface carries the message for a screen with no link"
    );

    visual.run_until_parked();
    visual.simulate_keystrokes("enter");
    visual.run_until_parked();
    assert!(
        seen.borrow().is_empty(),
        "Enter on no row opens nothing: {:?}",
        seen.borrow()
    );
    assert_eq!(
        visual.update(|_, cx| shell.read(cx).link_token),
        token,
        "and asks nothing"
    );

    visual.simulate_keystrokes("escape");
    visual.run_until_parked();
    assert!(seat(&mut visual, &shell).is_none(), "Escape closes it");
}

/// With the child reporting the mouse the chord still stands the
/// picker (link-picker spec, criterion 4): the mouse gate belongs to
/// the pointer alone, and the verb's path never consults it.
#[gpui::test]
fn the_link_picker_opens_while_the_child_reports_the_mouse(cx: &mut gpui::TestAppContext) {
    let (shell, engine, mut visual, _seen, _scratch) = picker_rig("picker-mouse", cx);
    // The switch vim and tmux throw, printed by the child itself.
    print_links(&engine, "\\033[?1002h\\033[?1006h", &[FIRST]);
    let reporting = {
        let engine = engine.lock().expect("engine lock");
        engine.term.lock().mode().intersects(TermMode::MOUSE_MODE)
    };
    assert!(reporting, "arranged: the child reports the mouse");

    picker_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_some(),
        "the chord stands the picker over a child that reports the mouse"
    );
    let still = {
        let engine = engine.lock().expect("engine lock");
        engine.term.lock().mode().intersects(TermMode::MOUSE_MODE)
    };
    assert!(still, "and the child keeps reporting it");
}

/// The chord is swallowed under a close confirmation (link-picker
/// spec, criterion 6: the command palette's own guards): the modal
/// holds the one key context, so the chord stands nothing, and once
/// the confirmation is gone the same chord stands the picker.
#[gpui::test]
fn the_link_picker_s_chord_is_swallowed_under_a_close_confirmation(cx: &mut gpui::TestAppContext) {
    let (shell, engine, mut visual, _seen, _scratch) = picker_rig("picker-close-confirm", cx);
    print_links(&engine, "", &[FIRST]);
    let tab = active_tab(&mut visual, &shell);

    visual.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.pending_close = Some(tab);
            cx.notify();
        });
    });
    picker_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_none(),
        "the chord stands nothing while a close confirmation holds the modal"
    );

    visual.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.pending_close = None;
            cx.notify();
        });
    });
    picker_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_some(),
        "and stands the picker once the confirmation is gone"
    );
}

/// While Settings shows the chord stands nothing (link-picker spec,
/// criterion 6: the command palette's own guard, one thing over the
/// terminal), and once Settings is gone the same chord stands the
/// picker.
#[gpui::test]
fn the_link_picker_s_chord_is_swallowed_while_settings_shows(cx: &mut gpui::TestAppContext) {
    let (shell, engine, mut visual, _seen, _scratch) = picker_rig("picker-settings", cx);
    print_links(&engine, "", &[FIRST]);
    visual.update(|_, cx| {
        Shell::open_settings(
            &shell,
            dropterm::core::settings::SettingsPage::Appearance,
            cx,
        );
    });
    assert!(
        visual.update(|_, cx| shell.read(cx).settings.open),
        "arranged: Settings shows"
    );

    picker_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_none(),
        "the picker opened over Settings"
    );

    visual.update(|_, cx| shell.update(cx, Shell::close_settings));
    assert!(
        !visual.update(|_, cx| shell.read(cx).settings.open),
        "arranged: Settings is gone"
    );
    picker_verb(&mut visual, &shell);
    assert!(
        seat(&mut visual, &shell).is_some(),
        "and the chord stands the picker once it is"
    );
}
