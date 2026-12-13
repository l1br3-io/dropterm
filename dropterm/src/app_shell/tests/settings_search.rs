use super::*;
// --- the sidebar search (settings-search SS2) ---

#[gpui::test]
fn an_empty_query_lists_every_page(cx: &mut gpui::TestAppContext) {
    // Acceptance: an empty query shows the search box, every
    // page, and the full page — the window unfiltered.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    assert!(
        settings.debug_bounds("settings-search").is_some(),
        "the search box rendered in the nav's header slot"
    );
    for hook in NAV_PAGE_HOOKS {
        assert!(
            settings.debug_bounds(hook).is_some(),
            "{hook} rendered no row"
        );
    }
    for header in [
        "settings-nav-header-terminal",
        "settings-nav-header-profiles-keys",
    ] {
        assert!(
            settings.debug_bounds(header).is_some(),
            "{header} rendered no group header"
        );
    }
    assert!(
        settings.debug_bounds("settings-row-font_name").is_some(),
        "the font row rendered"
    );
    assert!(
        settings.debug_bounds("settings-row-opacity").is_some(),
        "the opacity row rendered"
    );
    // The query is empty, so nothing about the shell's search
    // state moved.
    cx.update(|_, cx| {
        let read = shell.read(cx);
        assert!(read.settings.search.is_empty());
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Appearance
        );
    });
}

#[gpui::test]
fn a_query_narrows_the_nav_and_the_rows(cx: &mut gpui::TestAppContext) {
    // Acceptance: a query leaves only the pages with a match in
    // the nav, under their headers (a header with no visible page
    // hides), and only the matching rows in the content pane.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("font size".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-appearance").is_some(),
        "the matching page stays in the nav"
    );
    assert!(
        settings.debug_bounds("settings-nav-profiles").is_none(),
        "a page without a match leaves the nav"
    );
    assert!(
        settings
            .debug_bounds("settings-nav-header-terminal")
            .is_some(),
        "a header with a visible page stays"
    );
    assert!(
        settings
            .debug_bounds("settings-nav-header-profiles-keys")
            .is_none(),
        "a header with no visible page hides"
    );
    assert!(
        settings.debug_bounds("settings-row-font_size").is_some(),
        "the matching row rendered"
    );
    assert!(
        settings.debug_bounds("settings-row-opacity").is_none(),
        "a row without a match left the pane"
    );
}

#[gpui::test]
fn a_toggle_in_a_filtered_row_writes(cx: &mut gpui::TestAppContext) {
    // Acceptance: a control in a filtered row still writes
    // through the single path — the filtered switch's press lands
    // in the store of the test's own.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Advanced);
    let store = ScratchDir::new("settings-search-toggle");
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    // The switch starts on, so its press is the flip off.
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.config.hide_on_focus_loss = true);
    });
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("focus".to_string(), cx);
        });
    });
    cx.run_until_parked();
    let toggle = settings
        .debug_bounds("settings-toggle-hide_on_focus_loss")
        .expect("the filtered toggle rendered");
    settings.simulate_click(toggle.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    let written = dropterm::core::config::store::load::<DropTermConfig>(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
    )
    .expect("the toggle's press persisted the section");
    assert!(
        !written.hide_on_focus_loss,
        "the filtered toggle wrote the flip (the switch started on)"
    );
}

/// The General page hosts the Dropdown section between the General
/// information block and the Advanced section, and the nav lists no page
/// of its own for it.
#[gpui::test]
fn the_general_page_stacks_general_information_then_dropdown_then_advanced(
    cx: &mut gpui::TestAppContext,
) {
    let (_shell, mut settings, _cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Advanced);
    assert!(
        settings.debug_bounds("settings-nav-dropdown").is_none(),
        "the nav lists no Dropdown page"
    );
    for hook in [
        "settings-row-hide_on_focus_loss",
        "settings-row-slide_animation_enabled",
    ] {
        assert!(
            settings.debug_bounds(hook).is_some(),
            "{hook} renders on the General page"
        );
    }
    assert_stacked_in_order(
        &mut settings,
        &[
            "settings-general-version",
            "settings-general-link",
            "settings-section-dropdown",
        ],
        "the General information block stands above the Dropdown section",
    );
    // Advanced shows on Linux alone.
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        assert!(
            settings
                .debug_bounds("settings-row-respect_panel")
                .is_some(),
            "Respect panel renders on the General page"
        );
        assert_stacked_in_order(
            &mut settings,
            &["settings-section-dropdown", "settings-section-advanced"],
            "the Dropdown section stands above the Advanced section",
        );
    }
}

/// A section with no row answering the query renders no card, so the
/// General page never shows an empty section under a search.
#[gpui::test]
fn under_a_query_the_general_page_renders_only_the_sections_with_a_match(
    cx: &mut gpui::TestAppContext,
) {
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Advanced);
    let search = |cx: &mut gpui::VisualTestContext, query: &str| {
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| shell.settings_search(query.to_string(), cx));
        });
        cx.run_until_parked();
    };
    search(cx, "focus loss");
    assert!(
        settings.debug_bounds("settings-section-dropdown").is_some(),
        "the Dropdown section answers the query"
    );
    assert!(
        settings
            .debug_bounds("settings-row-slide_animation_enabled")
            .is_none(),
        "a row the query misses leaves its section"
    );
    assert!(
        settings.debug_bounds("settings-section-advanced").is_none(),
        "the Advanced section has no match and renders no card"
    );
    assert!(
        settings.debug_bounds("settings-general-version").is_none(),
        "the General information block stands down under a query"
    );
    // The other direction needs the Advanced section, which Linux alone shows.
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        search(cx, "layer");
        assert!(
            settings.debug_bounds("settings-row-layer").is_some(),
            "the Advanced section answers the query"
        );
        assert!(
            settings.debug_bounds("settings-section-dropdown").is_none(),
            "the Dropdown section has no match and renders no card"
        );
    }
}

#[gpui::test]
fn no_match_shows_the_empty_state(cx: &mut gpui::TestAppContext) {
    // Acceptance: no match shows a state naming the query and
    // nothing else — no pages, no rows — and the search itself
    // never writes.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("settings-search-no-match");
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("zzqqx".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-no-match").is_some(),
        "the empty state rendered"
    );
    assert!(
        settings.debug_bounds("settings-nav-appearance").is_none(),
        "no page lists in the nav"
    );
    assert!(
        settings
            .debug_bounds("settings-nav-header-terminal")
            .is_none(),
        "no header lists either"
    );
    assert!(
        settings.debug_bounds("settings-row-font_name").is_none(),
        "no page row renders behind the state"
    );
    assert!(
        !store
            .0
            .join(dropterm::core::config::store::SETTINGS_FILE)
            .exists(),
        "the search wrote nothing"
    );
}

#[gpui::test]
fn clearing_the_query_restores_the_pages_and_the_selection(cx: &mut gpui::TestAppContext) {
    // Acceptance: clearing restores every page and lands on the
    // page the selection rule names — the page picked during the
    // search, else the page open before it was typed.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    // "tab" matches the Tabs page and the Keybindings page's
    // binding rows; the pick goes to the former, a section page
    // whose full rows carry hooks the assertion can read.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("tab".to_string(), cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.set_settings_page(dropterm::core::settings::SettingsPage::Tabs, cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-appearance").is_none(),
        "the query still narrows the nav before the clear"
    );
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search(String::new(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-appearance").is_some(),
        "every page is back after the clear"
    );
    assert!(
        settings.debug_bounds("settings-row-new_tab_cwd").is_some(),
        "the picked page's full rows are back after the clear"
    );
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.page,
            dropterm::core::settings::SettingsPage::Tabs,
            "the picked page wins the clear"
        );
    });
    // The origin leg: a query typed and cleared with no pick
    // returns to the page that was open when it started — now the
    // Tabs page itself.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("tab".to_string(), cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search(String::new(), cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.page,
            dropterm::core::settings::SettingsPage::Tabs,
            "no pick returns to the origin page"
        );
    });
}

#[gpui::test]
fn the_keybindings_page_under_a_query_hides_its_own_search_box(cx: &mut gpui::TestAppContext) {
    // SS3: under the sidebar's query the Keybindings page answers
    // with its own rows (the predicate its own box uses) and
    // hides its own box — two search boxes on one page would
    // compete. The own text survives untouched and governs again
    // when the global query clears.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Keybindings);
    // The page's own query first: it narrows the page's rows.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_search("select".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-keybind-search").is_some(),
        "the page's own box renders with no global query"
    );
    assert!(
        settings
            .debug_bounds("settings-keybind-row-select_all")
            .is_some(),
        "the own query narrows the page's rows"
    );
    // The global query takes the page over: the own box hides,
    // the rows answer the global query.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("copy".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-keybind-search").is_none(),
        "the page's own box hides under the global query"
    );
    assert!(
        settings.debug_bounds("settings-keybind-row-copy").is_some(),
        "the page's rows answer the global query"
    );
    assert!(
        settings
            .debug_bounds("settings-keybind-row-select_all")
            .is_none(),
        "a row the global query misses leaves the page"
    );
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.keybind_search,
            "select",
            "the own query text survives the detour"
        );
    });
    // The global query clears: the box returns, the own text
    // governs again.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search(String::new(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-keybind-search").is_some(),
        "the own box returns when the global query clears"
    );
    assert!(
        settings
            .debug_bounds("settings-keybind-row-select_all")
            .is_some(),
        "the own text governs the rows again"
    );
    assert!(
        settings.debug_bounds("settings-keybind-row-copy").is_none(),
        "a row the own text misses stays hidden"
    );
}

#[gpui::test]
fn escape_clears_the_query_and_leaves_settings_open(cx: &mut gpui::TestAppContext) {
    // SS3 (spec assumption 6): Escape with a non-empty query
    // clears it and Settings stands; with an empty one it goes on
    // to the next layer — the close.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("font".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-profiles").is_none(),
        "the query narrowed the nav"
    );
    // Escape's dispatch (the SW7 layering test's shape): the
    // action the keymap's Escape binding fires in the
    // settings-window context — the fixture registers no keymap,
    // so the test binds the same line production's boot does.
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    settings.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-profiles").is_some(),
        "the clear restored every page"
    );
    cx.update(|_, cx| {
        assert!(
            shell.read(cx).settings.search.is_empty(),
            "Escape cleared the query"
        );
        assert!(
            shell.read(cx).settings.open,
            "Settings stands after the query's Escape"
        );
    });
    // The query is empty now: Escape goes on to the next layer.
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    settings.run_until_parked();
    cx.update(|_, cx| {
        assert!(
            !shell.read(cx).settings.open,
            "the empty query's Escape closed Settings"
        );
    });
}

#[test]
fn the_nav_click_writes_nothing() {
    // The nav is navigation (settings-window SW5): its one job is
    // swapping the content pane — the single write path must stay
    // out of its click handler, pinned against the source the way
    // the band chrome's builder is.
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/settings.rs"))
        .expect("the settings source beside the crate root");
    let start = source
        .find("fn nav_column(")
        .expect("the nav's builder beside its doc");
    let end = source[start..]
        .find("\n    fn ")
        .map(|at| start + at)
        .or_else(|| source[start..].find("\n}\n").map(|at| start + at))
        .expect("the next method closes the builder's slice");
    let body = &source[start..end];
    assert!(
        !body.contains("write_settings"),
        "the nav click must never write config:\n{body}"
    );
}

#[gpui::test]
fn escape_cancels_a_profile_draft_before_closing(cx: &mut gpui::TestAppContext) {
    // Escape's layering in the window (settings-window SW7): an
    // open profile draft cancels first — the window stands, the
    // draft is gone — and only the next Escape closes, queuing
    // the return.
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    cx.update(|cx| shell.update(cx, Shell::pump));
    // An open draft.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft {
                mode: dropterm::core::settings::ProfileDraftMode::Add,
                name: "half-typed".to_string(),
                command: String::new(),
                cwd: String::new(),
                scheme: None,
                font_size: String::new(),
                scrollback: String::new(),
                plugins: None,
                font_name: None,
                opacity: None,
                input_mode: None,
                input_ghost: None,
                input_menu: None,
                input_auto_popup: None,
                input_descriptions: None,
                input_badges: None,
                input_icons: None,
                input_argument_hint: None,
                input_compact_rows: None,
                autosuggestions_paths_enabled: None,
                autosuggestions_commands_enabled: None,
                autosuggestions_history_context: None,
                autosuggestions_delay_ms: String::new(),
                images_enabled: None,
                shell_integration: None,
                bell_notification_enabled: None,
                close_confirmation_enabled: None,
                env_rows: Vec::new(),
                errors: Vec::new(),
            });
            cx.notify();
        });
    });
    let mut settings =
        settings_rig_over(&shell, cx, dropterm::core::settings::SettingsPage::Profiles);
    // The first Escape: the draft cancels, Settings stands.
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    settings.run_until_parked();
    cx.update(|cx| {
        let read = shell.read(cx);
        assert!(
            read.settings.profile_draft.is_none(),
            "the first Escape canceled the draft"
        );
        assert!(read.settings.open, "Settings stood");
    });
    // The second Escape: Settings closes and nothing rides.
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    settings.run_until_parked();
    cx.update(|cx| {
        let read = shell.read(cx);
        assert!(!read.settings.open, "the second Escape closed");
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "the surface stands hidden before the tick"
        );
        assert!(
            read.pane_signals.try_recv().is_err(),
            "the close sent nothing down the wire"
        );
    });
    pump_and_apply(&shell, cx.add_empty_window());
    cx.update(|cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "no return was queued: an idle tick leaves the surface hidden"
        );
    });
}

#[gpui::test]
fn leaving_the_profiles_page_clears_the_draft(cx: &mut gpui::TestAppContext) {
    // Leaving Profiles (settings-window SW7): the draft and any
    // armed delete clear — core's apply_profile_draft_transition
    // finally gains its caller — whatever route swaps the page.
    let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_, cx| {
        Shell::open_settings(&shell, dropterm::core::settings::SettingsPage::Profiles, cx);
    });
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft {
                mode: dropterm::core::settings::ProfileDraftMode::Add,
                name: "unsaved".to_string(),
                command: String::new(),
                cwd: String::new(),
                scheme: None,
                font_size: String::new(),
                scrollback: String::new(),
                plugins: None,
                font_name: None,
                opacity: None,
                input_mode: None,
                input_ghost: None,
                input_menu: None,
                input_auto_popup: None,
                input_descriptions: None,
                input_badges: None,
                input_icons: None,
                input_argument_hint: None,
                input_compact_rows: None,
                autosuggestions_paths_enabled: None,
                autosuggestions_commands_enabled: None,
                autosuggestions_history_context: None,
                autosuggestions_delay_ms: String::new(),
                images_enabled: None,
                shell_integration: None,
                bell_notification_enabled: None,
                close_confirmation_enabled: None,
                env_rows: Vec::new(),
                errors: Vec::new(),
            });
            shell.settings.profile_delete_armed = Some(0);
            cx.notify();
        });
    });
    // The nav route out of Profiles.
    cx.update(|_, cx| {
        Shell::open_settings(
            &shell,
            dropterm::core::settings::SettingsPage::Appearance,
            cx,
        );
    });
    cx.update(|_, cx| {
        let read = shell.read(cx);
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Appearance
        );
        assert!(
            read.settings.profile_draft.is_none(),
            "the draft cleared on leaving Profiles"
        );
        assert!(
            read.settings.profile_delete_armed.is_none(),
            "the armed delete cleared too"
        );
    });
}

#[gpui::test]
fn the_capture_holds_the_keyboard_in_settings(cx: &mut gpui::TestAppContext) {
    // A capture armed from the popup (settings-window SW7): the
    // capture handle focuses in its window — the pane's claim
    // never reaches across, the popup's key context holds the
    // keyboard while the capture stands.
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    let mut settings = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::Keybindings,
    );
    // Arm a capture through the handler the row drives: the
    // capture handle takes the keyboard inside the window that
    // tracks it.
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_capture_start("zoom_in".to_string(), window, cx);
        });
    });
    settings.update(|window, cx| {
        let capture = shell.read(cx).settings_capture_focus.clone();
        assert!(
            capture.is_focused(window),
            "the capture handle holds the keyboard in Settings"
        );
    });
}

// It writes `settings.summon`, Linux's (windows-build, W8).
#[cfg(target_os = "linux")]
#[gpui::test]
fn the_boot_onboarding_check_opens_fresh_and_stays_shut_bound_or_retired(
    cx: &mut gpui::TestAppContext,
) {
    // The boot consultation's arms (onboarding-wizard spec;
    // pinned at the settings-window handoff after the fresh
    // dev-config boot panicked on the old inline shape): nothing
    // bound and nothing settled, the summon page is owed and the
    // wizard opens; each page's flag retires its own page, and
    // nothing opens once every page holds — the walk's later
    // pages are settled in the fixture, so these two arms isolate
    // the summon page's own facts. The check itself must run at
    // App level — the old shape ran `open_onboarding` inside a
    // shell update and panicked on its own snapshot read. The
    // wizard is a popup (onboarding-popup spec, R4): a cold boot
    // that owes a page records it on the shell, and the render
    // mounts it with the terminal's first show, so the arms read
    // the record, not a window count.
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();

    // Fresh: the flow owes, the wizard is recorded on the shell,
    // on the landing page.
    let ((shell, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
        let view = shell
            .read(cx)
            .wizard_view()
            .expect("a fresh config records the wizard on the shell");
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::SummonKey),
            "the wizard stands on the landing page"
        );
    });

    // Bound: the key retires the summon page; with the walk's
    // later pages settled too, nothing is owed and nothing is
    // recorded.
    let ((shell2, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell2.update(cx, |shell, cx| {
            shell.settings.summon.display = vec!["Ctrl+Shift+Q".to_string()];
            shell.config.onboarding_autocomplete_settled = true;
            shell.config.onboarding_plugins_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
        assert!(
            shell2.read(cx).wizard_view().is_none(),
            "a bound key records no wizard"
        );
    });

    // Retired: the flag retires the flow too — the arm settles the
    // walk's later pages itself (the third and the fourth) and does
    // not rely on the bound arm's fixture, so a fresh shell here
    // stays green.
    cx.update(|_window, cx| {
        shell2.update(cx, |shell, cx| {
            shell.settings.summon.display = Vec::new();
            shell.config.onboarding_dismissed = true;
            shell.config.onboarding_autocomplete_settled = true;
            shell.config.onboarding_plugins_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
        assert!(
            shell2.read(cx).wizard_view().is_none(),
            "a retired flow records no wizard"
        );
    });
}

#[gpui::test]
fn a_cold_boot_lands_on_the_suggestions_page_and_a_rich_boot_opens_nothing(
    cx: &mut gpui::TestAppContext,
) {
    // The boot's two arms for the walk's third page
    // (onboarding-autocomplete criterion 7): with the summon page
    // settled, the extension not askable, the mode `Native`, and
    // the flag false, the suggestions page is owed and the wizard
    // opens on it; the same boot in `Rich` owes nothing — the page
    // is never offered while the mode is already on (R5) — and
    // nothing opens. The record is the read (onboarding-popup R4).
    let ((shell, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell.update(cx, |shell, cx| {
            shell.config.onboarding_dismissed = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
        let view = shell
            .read(cx)
            .wizard_view()
            .expect("a native boot owing only the suggestions page records the wizard");
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::Suggestions),
            "the wizard stands on the suggestions page"
        );
    });

    // The same boot in `Rich`: nothing is owed, nothing opens —
    // the suggestions page is satisfied and the plugins page's
    // flag is settled, so no later page is owed either.
    let ((shell2, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell2.update(cx, |shell, cx| {
            shell.config.onboarding_dismissed = true;
            shell.config.input_mode = dropterm::core::config::InputMode::Rich;
            shell.config.onboarding_plugins_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
        assert!(
            shell2.read(cx).wizard_view().is_none(),
            "no wizard stands over a rich boot"
        );
    });
}

#[gpui::test]
fn a_cold_boot_lands_on_the_plugins_page_and_a_settled_boot_opens_nothing(
    cx: &mut gpui::TestAppContext,
) {
    // The boot's two arms for the walk's fourth page
    // (onboarding-plugins criterion 6): with the summon page
    // settled, the extension not askable, the suggestions page
    // settled, and the plugins flag false (its default), the
    // plugins page is owed and the wizard opens on it — the
    // upgrading user's path, one more wizard, opening here. The
    // same boot with the flag true owes nothing and nothing opens.
    // The record is the read (onboarding-popup R4).
    let ((shell, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell.update(cx, |shell, cx| {
            shell.config.onboarding_dismissed = true;
            shell.config.onboarding_autocomplete_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
        let view = shell
            .read(cx)
            .wizard_view()
            .expect("a boot owing only the plugins page records the wizard");
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::Plugins),
            "the wizard stands on the plugins page"
        );
    });

    // The same boot with the flag true: nothing is owed, nothing
    // opens.
    let ((shell2, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell2.update(cx, |shell, cx| {
            shell.config.onboarding_dismissed = true;
            shell.config.onboarding_autocomplete_settled = true;
            shell.config.onboarding_plugins_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
        assert!(
            shell2.read(cx).wizard_view().is_none(),
            "no wizard stands over a boot whose plugins page is settled"
        );
    });
}

// The live-opacity fix's model half: the fleet's baseline is the
// booted config's own opacity (not a hard-coded full alpha), the
// tick's apply point consumes a staged pass exactly once and
// records what it landed, and an idle tick retunes nothing. The
// echo half (the watcher's reload staging the pass) needs a real
// config dir — the manual walk's row.
#[gpui::test]
fn an_opacity_edit_stages_one_fleet_retune(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let config = DropTermConfig {
        opacity: 80,
        ..DropTermConfig::default()
    };
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                Some(cli::Action::default()),
                tab_bar::TabList::default(),
                HashMap::new(),
                config.clone(),
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).rendered_opacity,
            80,
            "the booted fleet's baseline is the config's own opacity"
        );
    });

    // The staged pass lands once and records; the staging empties.
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.pending_opacity = Some(40));
        shell.update(cx, Shell::apply_pending_opacity);
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell.rendered_opacity, 40,
            "the pass lands the staged value"
        );
        assert!(
            shell.pending_opacity.is_none(),
            "the pass consumes its staging"
        );
    });

    // An idle tick retunes nothing.
    cx.update(|_, cx| shell.update(cx, Shell::apply_pending_opacity));
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).rendered_opacity,
            40,
            "an idle tick must not retune"
        );
    });
}

// The background hand's wiring pin (pane-background G5): the
// tick's reconcile runs on the same apply point and stages
// nothing — no shell state holds a backdrop; each pane's hand
// rides `set_background`'s own identity check, and an idle pass
// is the same story. The pane-carried pins the chunk names (a
// dead path boots flat, a one-pixel PNG lands straight after
// `boot_pane` with the mode and `show`, an idle reconcile hands
// the same backdrop, a changed image opacity hands a different
// bake, a cleared path hands `None`, two panes under different
// effective opacities hold different bakes) need a real pane —
// this pin keeps the shell-side arms headless, and the pane-side
// halves live with the pane pins that boot one under the
// pump hand-off (pty-gate-harness).
#[gpui::test]
fn a_backdrop_reconcile_rides_the_tick_s_apply_point(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let dir = std::env::temp_dir().join(format!(
        "dropterm-backdrop-reconcile-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create the scratch dir");
    let config = DropTermConfig {
        background_image: Some(dir.join("dead.png")),
        ..DropTermConfig::default()
    };
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                Some(cli::Action::default()),
                tab_bar::TabList::default(),
                HashMap::new(),
                config.clone(),
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });

    // The pass runs against the fleet — here the scaffold's
    // empty one — and stages nothing: no shell state changes,
    // the resolution living in the path-keyed cache alone.
    cx.update(|_, cx| shell.update(cx, Shell::reconcile_backdrops));
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(
            shell.panes.is_empty(),
            "the scaffold's fleet is empty; the pass visited it"
        );
    });
    // Re-running is the same story: the pass is the tick's own
    // idempotent wiring.
    cx.update(|_, cx| shell.update(cx, Shell::reconcile_backdrops));
    std::fs::remove_dir_all(&dir).ok();
}

// The live-font fix's fleet pass, the opacity test's own shape:
// the booted baseline is the config's own `font_name` (the raw
// stored value; resolution happens at the apply), the tick's
// apply point consumes a staged edit exactly once — resolving
// the name once and landing it on the band's font — and an idle
// tick retunes nothing. The panes' own retune is the view test's
// pin (`a_pane_boots_in_the_configured_family_and_a_live_edit_lands`);
// the echo half needs a real config dir — the manual walk's row.
#[gpui::test]
fn a_font_edit_stages_one_fleet_retune(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let config = DropTermConfig::default();
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                Some(cli::Action::default()),
                tab_bar::TabList::default(),
                HashMap::new(),
                config.clone(),
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).rendered_font_family,
            config.font_name,
            "the booted fleet's baseline is the config's own font_name"
        );
    });

    // The staged pass lands once — resolving the name (an unheld
    // one falls back) — records it, and retunes the band's font
    // with the panes.
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_font_family = Some("Dropterm Unheld Test Face".to_string());
        });
        shell.update(cx, Shell::apply_pending_font);
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell.rendered_font_family, "Dropterm Unheld Test Face",
            "the pass lands the staged value"
        );
        assert!(
            shell.pending_font_family.is_none(),
            "the pass consumes its staging"
        );
        let expected = crate::terminal::host::resolve_family(
            cx.text_system(),
            Some("Dropterm Unheld Test Face"),
        );
        assert_eq!(
            shell.band_font.family.as_ref(),
            expected,
            "the band retunes to the resolved family"
        );
    });

    // An idle tick retunes nothing.
    cx.update(|_, cx| shell.update(cx, Shell::apply_pending_font));
    cx.update(|_, cx| {
        assert!(
            shell.read(cx).pending_font_family.is_none(),
            "an idle tick must not retune"
        );
    });
}
