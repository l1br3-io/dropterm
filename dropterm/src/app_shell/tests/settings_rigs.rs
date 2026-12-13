use super::*;

/// The nav's page hooks (settings-window SW5): lowercase,
/// hyphenated — the static forms the debug-bounds lookups take,
/// one per page in page order.
pub(super) const NAV_PAGE_HOOKS: [&str; 10] = [
    "settings-nav-appearance",
    "settings-nav-window",
    "settings-nav-tabs",
    "settings-nav-side-panel",
    "settings-nav-terminal",
    "settings-nav-auto-complete",
    "settings-nav-general",
    "settings-nav-profiles",
    "settings-nav-keybindings",
    "settings-nav-plugins",
];

/// The hooks' rows stand top to bottom: each starts at or below
/// the end of the one before it.
pub(super) fn assert_stacked_in_order(
    page: &mut gpui::VisualTestContext,
    hooks: &[&'static str],
    because: &str,
) {
    let mut end = None;
    for hook in hooks {
        let bounds = page
            .debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered nothing: {because}"));
        if let Some(end) = end {
            assert!(
                bounds.origin.y >= end,
                "{hook} stands above the row before it: {because}"
            );
        }
        end = Some(bounds.origin.y + bounds.size.height);
    }
}

/// One painted frame, as a repaint after a focus change would be.
pub(super) fn paint_settings(settings: &mut gpui::VisualTestContext) {
    settings.run_until_parked();
    settings.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// The SS2 rig: the signal-wire shell, pumped once, and Settings
/// open on `page` in its own window — the shape every search test
/// drives. The third handle is an empty window's, for App-level
/// updates and parking.
pub(super) fn search_rig(
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
) -> (
    Entity<Shell>,
    gpui::VisualTestContext,
    &mut gpui::VisualTestContext,
) {
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    let settings = settings_rig_over(&shell, cx, page);
    let cx = cx.add_empty_window();
    (shell, settings, cx)
}

/// Whether the `search` section paints in the last frame.
pub(super) fn section_paints(visual: &mut gpui::VisualTestContext) -> bool {
    visual.debug_bounds("panel-view-search").is_some()
}

/// [`settings_rig_over`] on the signal-wire shell: the shell and
/// its window, Settings open on `page`.
pub(super) fn settings_rig(
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
) -> (Entity<Shell>, gpui::VisualTestContext) {
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let settings = settings_rig_over(&shell, cx, page);
    (shell, settings)
}

/// Host `shell` in a test window under the Kit Root, the app's own
/// hosting, with Settings open on `page` (settings-popup spec,
/// PSP11): the rig every settings, search, nav, and escape test
/// reads through. At the old window's size, so the layouts the
/// tests knew stand.
pub(super) fn settings_rig_over(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
) -> gpui::VisualTestContext {
    settings_rig_sized(shell, cx, page, 960., 720.)
}

/// [`settings_rig_over`] in a window of the given size, for the
/// layout pins: the width picks the page list's shape, and the
/// height decides whether the content scrolls.
pub(super) fn settings_rig_sized(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
    width: f32,
    height: f32,
) -> gpui::VisualTestContext {
    let settings = open_settings_rig(shell, cx, page, width, height);
    settings.run_until_parked();
    settings
}

/// [`settings_rig_sized`] with nothing parked: the window stands and
/// Settings is open on `page`, and whatever the open queued on the
/// executors stays queued, so a test reads the state between the open
/// and its reads landing.
pub(super) fn open_settings_rig(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
    width: f32,
    height: f32,
) -> gpui::VisualTestContext {
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(gpui::px(width), gpui::px(height)),
                })),
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| KitRoot::new(shell.clone(), window, cx).bg(gpui::transparent_black()))
            },
        )
        .expect("the window opens")
    });
    let mut settings = gpui::VisualTestContext::from_window(window.into(), cx);
    settings.update(|_, cx| Shell::open_settings(shell, page, cx));
    settings
}

/// A live pane under the signal-wire shell's one tab, through
/// [`boot_a_live_pane`]: the seat's keyboard rig, with the pane's
/// engine returned too, for reading what reached it.
pub(super) fn settings_rig_with_a_pane(
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
) -> (
    Entity<Shell>,
    gpui::Entity<view::TerminalPane>,
    std::sync::Arc<Mutex<dropterm::core::terminal::Terminal>>,
    gpui::VisualTestContext,
) {
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    cx.update(|cx| cx.background_executor().allow_parking());
    let (live_pane, terminal) = boot_a_live_pane(&shell, cx);
    let settings = settings_rig_over(&shell, cx, page);
    (shell, live_pane, terminal, settings)
}

/// The Side panel page of Settings over `shell`, drawn once: the
/// rail rows' render pins.
pub(super) fn side_panel_page_over(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    let mut page = settings_rig_over(shell, cx, dropterm::core::settings::SettingsPage::SidePanel);
    draw_a_frame(&mut page);
    page
}

/// A view's last text row, as `last_text_row` reads the `search`
/// view's.
pub(super) fn view_text(shell: &Shell, view: &str) -> Option<String> {
    let laid = shell
        .panel_rail
        .sections_laid(&dropterm::core::style_engine::StyleSet::default());
    let section = laid.iter().find(|section| section.id == view)?;
    Some(laid_text_row(section.rows.last()?).runs[0].text.clone())
}

/// Every hook that must not draw, each resolving to nothing.
pub(super) fn assert_no_hook(
    page: &mut gpui::VisualTestContext,
    hooks: &[&'static str],
    because: &str,
) {
    for hook in hooks {
        assert!(
            page.debug_bounds(hook).is_none(),
            "{hook} rendered: {because}"
        );
    }
}
