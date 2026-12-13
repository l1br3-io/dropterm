use super::*;
// --- a profile's font and opacity: the editor (per-profile
// settings, profile-appearance F4) ---

/// The open draft's font-family pick, `None` when unset or no
/// draft stands.
fn draft_font_name(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Option<String> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.font_name.clone())
    })
}

/// The open draft's opacity override, `None` when unset or no
/// draft stands.
fn draft_opacity(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Option<u8> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.opacity)
    })
}

fn no_draft_open(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> bool {
    cx.update(|cx| shell.read(cx).settings.profile_draft.is_none())
}

/// One pick on the font-family dropdown moves the draft's family
/// through the one pure rule, read against the list the dropdown
/// was built from: a family row writes its name, the leading row
/// the unset field, a stale row nothing. With no draft open,
/// nothing moves and none opens.
#[gpui::test]
fn the_font_pick_writes_the_draft_field(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "font-pick");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            // The list the dropdown showed: the drawer's scan,
            // held by the shell.
            shell.settings.font_families = vec!["Mono".to_string(), "Noto Sans Mono".to_string()];
        });
    });
    assert_eq!(draft_font_name(&shell, cx), None, "no draft stands");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_font_name(1, cx));
    });
    assert!(no_draft_open(&shell, cx), "with no draft open, none opens");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_font_name(1, cx));
    });
    assert_eq!(
        draft_font_name(&shell, cx),
        Some("Mono".to_string()),
        "a family row writes its name"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_font_name(3, cx));
    });
    assert_eq!(
        draft_font_name(&shell, cx),
        Some("Mono".to_string()),
        "a stale row writes nothing"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_font_name(0, cx));
    });
    assert_eq!(
        draft_font_name(&shell, cx),
        None,
        "the leading row writes the unset field"
    );
}

/// The opacity control's two halves write the one draft field: the
/// slider's figure with the toggle on, `None` with it off, and the
/// pick retires the field's stale error. With no draft open,
/// nothing moves and none opens.
#[gpui::test]
fn the_opacity_toggle_and_slider_write_the_draft_field(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "opacity-pick");
    assert_eq!(draft_opacity(&shell, cx), None, "no draft stands");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_opacity(true, 80, cx));
    });
    assert!(no_draft_open(&shell, cx), "with no draft open, none opens");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft {
                errors: vec![(
                    dropterm::core::settings::ProfileField::Opacity,
                    dropterm::core::settings::ProfileFieldError::OpacityOutOfRange,
                )],
                ..dropterm::core::settings::ProfileDraft::add()
            });
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_opacity(true, 80, cx));
    });
    assert_eq!(
        draft_opacity(&shell, cx),
        Some(80),
        "the toggle on writes the slider's figure"
    );
    let errors = cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .expect("the open draft")
            .errors
            .clone()
    });
    assert!(errors.is_empty(), "not empty: {errors:?}");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_opacity(false, 80, cx));
    });
    assert_eq!(
        draft_opacity(&shell, cx),
        None,
        "the toggle off writes the unset field"
    );
}

/// The profile form renders the pick list and a press reaches the
/// handler: with the draft unset every installed plugin's box is
/// checked, and pressing `git`'s unchecks it in the draft.
#[gpui::test]
fn a_plugin_checkbox_press_flips_the_draft_pick_through_the_form(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "pick-press");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
            cx.notify();
        });
    });
    let mut settings =
        settings_rig_over(&shell, cx, dropterm::core::settings::SettingsPage::Profiles);
    click_selector(&mut settings, "profile-plugin-git");
    assert_eq!(
        draft_plugins(&shell, cx),
        Some(vec!["core-chips".to_owned()]),
        "the press reached the draft through the form"
    );
}

// --- the pane's own profile on the options pass (per-profile
// settings, profile-pane-options O3) ---

/// A paneless Shell over one profile, `sh`, with three tabs: the
/// first under it, the second plain, the third under `ghost`, a
/// name the live config no longer carries (deleted, or
/// hand-edited away).
fn shell_with_a_profile_tab(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    let shell = shell_with_tabs(cx, tag, 3);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![sh_profile()];
            // The extended completions tier stays off: the echo's
            // reload reads the machine's installed table when it
            // is on, and its first parse runs to seconds — the pin
            // is the options pass, not the tier.
            shell.config.autosuggestions_completions_extended = false;
            let ids: [TabId; 3] = std::array::from_fn(|index| shell.tabs.records()[index].id);
            shell
                .tabs
                .note_spawn_facts(ids[0], Some("sh".to_owned()), false);
            shell
                .tabs
                .note_spawn_facts(ids[2], Some("ghost".to_owned()), false);
        });
    });
    shell
}

/// A `shell_with_a_profile_tab` fleet's ids, strip order: the tab
/// under `sh`, the plain tab, the tab under the dangling `ghost`.
fn profile_tab_ids(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> [TabId; 3] {
    cx.update(|cx| std::array::from_fn(|index| shell.read(cx).tabs.records()[index].id))
}

/// The echo's landed table: the tick's completion call, repeated
/// until the reload the echo armed has landed and the pass has
/// taken it. Bounded, because the load rides a real thread.
fn landed_table(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> SpecsTable {
    for _ in 0..2000 {
        cx.update(|cx| shell.update(cx, Shell::drain_completions));
        if let Some(table) = cx.update(|cx| shell.read(cx).specs.table.clone()) {
            return table;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the echo's reload never landed: ten seconds of the tick's call");
}

#[gpui::test]
fn profile_of_tab_answers_none_for_a_plain_tab_and_a_dangling_id(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_profile_tab(cx, "profile-of-tab");
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell
                .profile_of_tab(under)
                .map(|profile| profile.name.as_str()),
            Some("sh"),
            "a tab under a live profile answers the profile"
        );
        assert!(
            shell.profile_of_tab(plain).is_none(),
            "a plain tab answers no profile"
        );
        assert!(
            shell.profile_of_tab(dangling).is_none(),
            "a recorded id the list no longer carries answers no profile"
        );
    });
}

/// No pane boots here: a live PTY's reader thread cannot run in
/// the suite (docs/docs/research/pty-test-gate.md). The pin is
/// the options the pass hands each pane, through the pass's own
/// call, once a real echo of a profile edit has landed.
#[gpui::test]
fn after_an_echo_a_profiles_pane_carries_its_overrides_and_a_plain_pane_the_global(
    cx: &mut gpui::TestAppContext,
) {
    // The echo's source: the store's `sh` profile turns the ghost
    // and the images off and sets a delay, each against a live
    // config holding the global defaults.
    let shell = shell_with_a_profile_tab(cx, "pane-options-echo");
    let store = store_with_profiles(
        "pane-options-echo-store",
        vec![Profile {
            input_ghost: Some(false),
            images_enabled: Some(false),
            autosuggestions_delay_ms: Some(300),
            ..sh_profile()
        }],
    );
    let [under, plain, _] = profile_tab_ids(&shell, cx);
    let standing: SpecsTable = Arc::from(vec![]);
    let before = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.pane_options_for(under, &standing),
            shell.pane_options_for(plain, &standing),
        )
    });
    assert_eq!(
        before.0, before.1,
        "before the echo both tabs stand on the global set"
    );
    assert!(
        cx.update(|cx| shell.read(cx).specs.table.is_none()),
        "the fixture holds no landed table before the echo"
    );

    echo_the_store(&shell, &store, cx);

    let table = landed_table(&shell, cx);
    let (under_options, plain_options, global) = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.pane_options_for(under, &table),
            shell.pane_options_for(plain, &table),
            crate::terminal::suggest::pane_options(&shell.config, Some(&table), None),
        )
    });
    assert!(
        !under_options.autosuggestions_enabled,
        "the profile's pane carries its ghost override: {:?}",
        under_options.autosuggestions_enabled
    );
    assert!(
        !under_options.images_enabled,
        "the profile's pane carries its images override"
    );
    assert_eq!(
        under_options.autosuggestions_delay_ms, 300,
        "the profile's pane carries its delay override"
    );
    assert_eq!(
        plain_options, global,
        "the plain pane keeps the global set: what a profile-less pass hands"
    );
}

/// The echo's cadence, read off the source the way the boot-order
/// pin reads the tick: an echo arms the completions reload, the
/// tick's completion call drains it into the options pass, and
/// the pass hands every pane its own tab's profile. A profile
/// write only persists (`write_profile`), so this chain is what
/// carries a profile edit to a live pane.
#[test]
fn an_echo_arms_the_reload_and_the_tick_drains_it_into_the_options_pass() {
    let source = include_str!("../../app_shell/config_reload.rs");
    let reload = source
            .split(
                "    pub(super) fn apply_config_reload(&mut self, dir: &std::path::Path, actions: &mut Vec<Action>) {",
            )
            .nth(1)
            .expect("the echo's reload stands")
            .split("\n    }\n")
            .next()
            .expect("the reload's body");
    assert!(
        reload.contains("self.specs.arm_reload(&config);"),
        "the echo arms the completions reload:\n{reload}"
    );
    let tick = include_str!("../../app_shell.rs")
        .split("let pumped = shell.update(cx, Shell::pump);")
        .nth(1)
        .expect("the tick pumps the shell")
        .split("shell.update(cx, Shell::pump_session_save);")
        .next()
        .expect("the tick saves the session after the drain");
    assert!(
        tick.contains("shell.update(cx, Shell::drain_completions);"),
        "the tick drains the landed table into the options pass:\n{tick}"
    );
    let pass = include_str!("../../app_shell/plugins.rs")
        .split("    pub(super) fn drain_completions(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the completion pass stands")
        .split("\n    }\n")
        .next()
        .expect("the pass's body");
    assert!(
        pass.contains("self.pane_options_for(*id, &table)"),
        "the pass hands each pane its own tab's profile:\n{pass}"
    );
}

// --- the behavior keys on the tab's own profile (per-profile
// settings, profile-behavior B3) ---

/// The wiring no paneless pin can run, read off the source the way
/// the echo-cadence pin reads the tick: both close gates and the
/// bell poll resolve the key through the tab's own resolver, never
/// the global off the config.
#[test]
fn both_close_gates_and_the_bell_poll_read_the_tab_s_own_key() {
    let close_source = include_str!("../../app_shell/close.rs");
    let tabs_source = include_str!("../../app_shell/tabs.rs");
    for (source, gate) in [
        (
            close_source,
            "    pub(super) fn request_close(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {",
        ),
        (
            tabs_source,
            "    pub(super) fn request_close_windowless(&mut self, id: TabId, cx: &mut Context<Self>) {",
        ),
    ] {
        let body = source
            .split(gate)
            .nth(1)
            .unwrap_or_else(|| panic!("the close gate stands: {gate}"))
            .split("\n    }\n")
            .next()
            .expect("the gate's body");
        assert!(
            body.contains("confirm_needed(self.close_confirmation_of_tab(id), running)"),
            "the gate hands the confirm gate the tab's own key:\n{body}"
        );
    }
    let poll = include_str!("../../app_shell/pump.rs")
        .split("    pub(super) fn poll_tab_attention(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the attention poll stands")
        .split("\n    }\n")
        .next()
        .expect("the poll's body");
    assert!(
        poll.contains("should_notify(") && poll.contains("self.bell_notification_of_tab(id)"),
        "the bell poll hands the notify gate the tab's own key:\n{poll}"
    );
}

/// No pane boots in these pins: a live PTY's reader thread cannot
/// run in the suite (docs/docs/research/pty-test-gate.md). The
/// pins are the keys the gates read, through the gates' own
/// resolvers; `running` and the hidden surface are handed to the
/// pure gates as a pane with a foreground child and a hidden
/// terminal would hand them.

#[gpui::test]
fn closing_a_tab_under_a_profile_with_the_override_off_does_not_ask(cx: &mut gpui::TestAppContext) {
    // The override off under a global on leaves a running child's
    // close unasked; a plain tab and a dangling id ask per the
    // global.
    let shell = shell_with_a_profile_tab(cx, "close-override-off");
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![Profile {
                close_confirmation_enabled: Some(false),
                ..sh_profile()
            }];
        });
        let shell = shell.read(cx);
        assert!(
            !tab_bar::confirm_needed(shell.close_confirmation_of_tab(under), true),
            "a running child's close under the override-off profile does not ask"
        );
        assert!(
            tab_bar::confirm_needed(shell.close_confirmation_of_tab(plain), true),
            "a plain tab asks per the global"
        );
        assert!(
            tab_bar::confirm_needed(shell.close_confirmation_of_tab(dangling), true),
            "a dangling id asks per the global"
        );
    });
}

#[gpui::test]
fn closing_a_tab_under_a_profile_with_the_override_on_asks_under_a_global_off(
    cx: &mut gpui::TestAppContext,
) {
    // The override's other direction: on under a global off asks,
    // and a plain tab follows the global off.
    let shell = shell_with_a_profile_tab(cx, "close-override-on");
    let [under, plain, _] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.close_confirmation_enabled = false;
            shell.config.profiles = vec![Profile {
                close_confirmation_enabled: Some(true),
                ..sh_profile()
            }];
        });
        let shell = shell.read(cx);
        assert!(
            tab_bar::confirm_needed(shell.close_confirmation_of_tab(under), true),
            "a running child's close under the override-on profile asks"
        );
        assert!(
            !tab_bar::confirm_needed(shell.close_confirmation_of_tab(plain), true),
            "a plain tab follows the global off"
        );
    });
}

#[gpui::test]
fn a_bell_under_a_profile_with_the_override_off_does_not_notify(cx: &mut gpui::TestAppContext) {
    // The override off under a global on leaves a hidden bell
    // unnotified; a plain tab and a dangling id notify per the
    // global.
    let shell = shell_with_a_profile_tab(cx, "bell-override-off");
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![Profile {
                bell_notification_enabled: Some(false),
                ..sh_profile()
            }];
        });
        let shell = shell.read(cx);
        assert!(
            !crate::notify::should_notify(true, shell.bell_notification_of_tab(under), false),
            "a hidden bell under the override-off profile does not notify"
        );
        assert!(
            crate::notify::should_notify(true, shell.bell_notification_of_tab(plain), false),
            "a plain tab notifies per the global"
        );
        assert!(
            crate::notify::should_notify(true, shell.bell_notification_of_tab(dangling), false),
            "a dangling id notifies per the global"
        );
    });
}

#[gpui::test]
fn a_bell_under_a_profile_with_the_override_on_notifies_under_a_global_off(
    cx: &mut gpui::TestAppContext,
) {
    // The override's other direction: on under a global off
    // notifies, and a plain tab follows the global off.
    let shell = shell_with_a_profile_tab(cx, "bell-override-on");
    let [under, plain, _] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.bell_notification_enabled = false;
            shell.config.profiles = vec![Profile {
                bell_notification_enabled: Some(true),
                ..sh_profile()
            }];
        });
        let shell = shell.read(cx);
        assert!(
            crate::notify::should_notify(true, shell.bell_notification_of_tab(under), false),
            "a hidden bell under the override-on profile notifies"
        );
        assert!(
            !crate::notify::should_notify(true, shell.bell_notification_of_tab(plain), false),
            "a plain tab follows the global off"
        );
    });
}

// --- the pane-option picks: the editor (per-profile settings,
// profile-pane-options O5) ---

use dropterm::core::settings::ProfileField;

/// The open draft's boolean pick for `field`, `None` when unset or
/// no draft stands.
fn draft_boolean_pick(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    field: ProfileField,
) -> Option<bool> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.boolean_pick(field))
    })
}

/// The open draft's mode pick, `None` when unset or no draft
/// stands.
fn draft_input_mode(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> Option<dropterm::core::config::InputMode> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.input_mode)
    })
}

/// One confirmed dropdown row for `field`, the way the form's
/// select hands it to the shell.
fn confirm_pick(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    field: ProfileField,
    row: usize,
) {
    cx.update(|cx| shell.update(cx, |shell, cx| shell.profile_draft_pick(field, row, cx)));
}

/// One confirmed row of a boolean dropdown, through the one
/// handler every dropdown of the section shares: "On" and "Off"
/// write their explicit value under the row's own field alone,
/// "Use the global setting" the unset field, a stale row nothing.
/// With no draft open, nothing moves and none opens.
#[gpui::test]
fn a_boolean_pick_writes_the_draft_field(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "boolean-pick");
    confirm_pick(&shell, cx, ProfileField::InputGhost, 1);
    assert!(no_draft_open(&shell, cx), "with no draft open, none opens");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });

    confirm_pick(&shell, cx, ProfileField::InputGhost, 1);
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::InputGhost),
        Some(true),
        "the on row writes an explicit true"
    );
    confirm_pick(&shell, cx, ProfileField::InputGhost, 2);
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::InputGhost),
        Some(false),
        "the off row writes an explicit false"
    );
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::InputMenu),
        None,
        "a pick under one field leaves the others alone"
    );

    confirm_pick(&shell, cx, ProfileField::ImagesEnabled, 3);
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::ImagesEnabled),
        None,
        "a stale row writes nothing"
    );

    confirm_pick(&shell, cx, ProfileField::InputGhost, 0);
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::InputGhost),
        None,
        "the global row writes the unset field"
    );
}

/// The behavior dropdowns share the handler (profile-behavior B4):
/// a confirmed row under each of the three fields writes that
/// field alone, on the same rows as every boolean dropdown.
#[gpui::test]
fn a_behavior_pick_writes_the_draft_field(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "behavior-pick");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });
    for field in [
        ProfileField::ShellIntegration,
        ProfileField::BellNotificationEnabled,
        ProfileField::CloseConfirmationEnabled,
    ] {
        confirm_pick(&shell, cx, field, 1);
        assert_eq!(
            draft_boolean_pick(&shell, cx, field),
            Some(true),
            "the on row under {field:?}"
        );
        confirm_pick(&shell, cx, field, 2);
        assert_eq!(
            draft_boolean_pick(&shell, cx, field),
            Some(false),
            "the off row under {field:?}"
        );
        confirm_pick(&shell, cx, field, 3);
        assert_eq!(
            draft_boolean_pick(&shell, cx, field),
            Some(false),
            "a stale row under {field:?} writes nothing"
        );
        confirm_pick(&shell, cx, field, 0);
        assert_eq!(
            draft_boolean_pick(&shell, cx, field),
            None,
            "the global row under {field:?}"
        );
    }
}

/// The mode dropdown shares the handler: "Rich" and "Native" write
/// their mode, the global row the unset field, a stale row nothing
/// — and a row under a field that has no dropdown moves nothing.
#[gpui::test]
fn the_mode_pick_writes_the_draft_field(cx: &mut gpui::TestAppContext) {
    use dropterm::core::config::InputMode;
    let shell = shell_over_two_plugins(cx, "mode-pick");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });

    confirm_pick(&shell, cx, ProfileField::InputMode, 1);
    assert_eq!(
        draft_input_mode(&shell, cx),
        Some(InputMode::Rich),
        "the rich row writes the mode"
    );
    confirm_pick(&shell, cx, ProfileField::InputMode, 2);
    assert_eq!(
        draft_input_mode(&shell, cx),
        Some(InputMode::Native),
        "the native row writes the mode"
    );
    confirm_pick(&shell, cx, ProfileField::InputMode, 3);
    assert_eq!(
        draft_input_mode(&shell, cx),
        Some(InputMode::Native),
        "a stale row writes nothing"
    );
    confirm_pick(&shell, cx, ProfileField::InputMode, 0);
    assert_eq!(
        draft_input_mode(&shell, cx),
        None,
        "the global row writes the unset field"
    );

    // A field with no dropdown in the section: its row moves
    // nothing — the font size keeps its text.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            if let Some(draft) = shell.settings.profile_draft.as_mut() {
                draft.font_size = "12".to_string();
            }
        });
    });
    confirm_pick(&shell, cx, ProfileField::FontSize, 1);
    let font_size = cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .map(|draft| draft.font_size.clone())
    });
    assert_eq!(
        font_size.as_deref(),
        Some("12"),
        "a text input's field is no dropdown's to write"
    );
}

// --- the echo's profile arm (per-profile settings,
// profile-live-apply L1) ---

/// What the tick's three apply points have staged: whether the
/// theme pass is armed, and the opacity and font passes' staged
/// globals.
fn armed_appearance(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> (bool, Option<u8>, Option<String>) {
    cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.pending_theme,
            shell.pending_opacity,
            shell.pending_font_family.clone(),
        )
    })
}

/// The tick's three apply points, in the tick's own order: drains
/// whatever an echo staged.
fn drain_the_appearance_pass(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, Shell::apply_pending_theme);
        shell.update(cx, Shell::apply_pending_opacity);
        shell.update(cx, Shell::apply_pending_font);
    });
}

/// No pane boots in these pins: a live PTY's reader thread cannot
/// run in the suite (docs/docs/research/pty-test-gate.md). The
/// pins are the staging a real echo off a scratch store arms, read
/// off the shell and drained through the tick's own apply points.
#[gpui::test]
fn a_profile_edit_arms_the_appearance_pass(cx: &mut gpui::TestAppContext) {
    // The echo's source: the store's `sh` profile gains a scheme,
    // a size, a family, and an opacity, against a live config
    // whose global keys the store leaves untouched (a store with
    // no `config.ron` keeps the live settings).
    cx.update(gpui_component::init);
    let shell = shell_with_a_profile_tab(cx, "profile-edit-arms");
    let standing = store_with_profiles("profile-edit-arms-standing", vec![sh_profile()]);
    let edited = store_with_profiles(
        "profile-edit-arms-edited",
        vec![Profile {
            color_scheme: Some("Dracula".to_owned()),
            font_size: Some(11),
            font_name: Some("Dropterm Profile Face".to_owned()),
            opacity: Some(40),
            ..sh_profile()
        }],
    );
    let global = cx.update(|cx| shell.read(cx).config.clone());
    dropterm::core::system_mode::with_system_mode(true, || {
        // The settling echo: the scaffold's placeholder theme
        // identity gives way to the config's own, and the tick's
        // apply points drain what it staged.
        echo_the_store(&shell, &standing, cx);
        drain_the_appearance_pass(&shell, cx);
        echo_the_store(&shell, &edited, cx);
    });
    assert_eq!(
        armed_appearance(&shell, cx),
        (true, Some(global.opacity), Some(global.font_name.clone())),
        "a profiles-only edit arms the theme, opacity, and font passes, \
             the two value stages holding the untouched globals"
    );
}

#[gpui::test]
fn an_unchanged_echo_arms_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    // A fleet under one profile, echoed a store carrying that
    // profile unchanged: nothing arms.
    let shell = shell_with_a_profile_tab(cx, "unchanged-echo-profile");
    let store = store_with_profiles("unchanged-echo-profile-store", vec![sh_profile()]);
    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        drain_the_appearance_pass(&shell, cx);
        echo_the_store(&shell, &store, cx);
    });
    assert_eq!(
        armed_appearance(&shell, cx),
        (false, None, None),
        "an echo that changes nothing arms nothing"
    );

    // A plain fleet, no profiles, echoed a store carrying none:
    // as today, nothing arms.
    let shell = shell_with_tabs(cx, "unchanged-echo-plain", 3);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.autosuggestions_completions_extended = false;
        });
    });
    let store = store_with_profiles("unchanged-echo-plain-store", Vec::new());
    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        drain_the_appearance_pass(&shell, cx);
        echo_the_store(&shell, &store, cx);
    });
    assert_eq!(
        armed_appearance(&shell, cx),
        (false, None, None),
        "a plain fleet behaves as today: an unchanged echo arms nothing"
    );
}

// --- the theme pass on each pane's own profile (per-profile
// settings, profile-live-apply L2) ---

use alacritty_terminal::term::color::Colors;

/// A `shell_with_a_profile_tab` fleet whose live `sh` profile
/// pins Dracula.
fn shell_with_a_schemed_profile_tab(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    let shell = shell_with_a_profile_tab(cx, tag);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![Profile {
                color_scheme: Some("Dracula".to_owned()),
                ..sh_profile()
            }];
        });
    });
    shell
}

/// The registry's palette for a built-in scheme name: the pins'
/// oracle, independent of the chain under test.
fn registry_scheme(name: &str) -> Colors {
    dropterm::core::theme_source::by_name(name).expect("the registry holds the scheme")
}

/// What the theme pass hands the tab `id`'s pane holding
/// `holding`, as the comparable palette: `None` when the pane is
/// skipped.
fn theme_pass_hands(
    shell: &Shell,
    id: TabId,
    is_dark: bool,
    holding: &Colors,
) -> Option<ThemeColors> {
    shell
        .retheme_for(id, is_dark, holding)
        .map(|colors| theme_colors(&colors))
}

/// No pane boots in these pins: a live PTY's reader thread cannot
/// run in the suite (docs/docs/research/pty-test-gate.md). The
/// pins are the colors the theme pass hands each pane, read
/// through the pass's own per-tab call after a real echo off a
/// scratch store, never pixels.
#[gpui::test]
fn a_profile_schemed_pane_rethemes_with_its_own_scheme_on_the_echo(cx: &mut gpui::TestAppContext) {
    // The echo's source: the store's `sh` profile picks Dracula,
    // against the default global pair.
    cx.update(gpui_component::init);
    let shell = shell_with_a_profile_tab(cx, "profile-scheme-echo");
    let store = store_with_profiles(
        "profile-scheme-echo-store",
        vec![Profile {
            color_scheme: Some("Dracula".to_owned()),
            ..sh_profile()
        }],
    );
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    let before = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.colors_of_tab(under, true),
            shell.colors_of_tab(plain, true),
        )
    });
    assert_eq!(
        theme_colors(&before.0),
        theme_colors(&before.1),
        "before the echo both tabs stand on the global scheme"
    );

    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        assert!(
            cx.update(|cx| shell.read(cx).pending_theme),
            "the profile edit arms the theme pass"
        );
        cx.update(|cx| shell.update(cx, Shell::apply_pending_theme));
    });

    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(!shell.pending_theme, "the pass consumes its staging");
        assert_eq!(
            theme_colors(&shell.colors_of_tab(under, true)),
            theme_colors(&registry_scheme("Dracula")),
            "the profile's pane receives its own scheme's colors"
        );
        assert_eq!(
            theme_colors(&shell.colors_of_tab(plain, true)),
            theme_colors(&registry_scheme("GitHub Dark")),
            "a plain pane receives the global's"
        );
        assert_eq!(
            theme_colors(&shell.colors_of_tab(dangling, true)),
            theme_colors(&registry_scheme("GitHub Dark")),
            "a dangling id receives the global's"
        );
    });
}

#[gpui::test]
fn a_global_scheme_edit_reaches_a_profile_schemed_pane_as_its_own_scheme(
    cx: &mut gpui::TestAppContext,
) {
    // The bug this module closes: the live config holds the `sh`
    // profile on Dracula, and the store carries it unchanged while
    // editing the global dark scheme to Nord. The pass used to
    // hand every pane the global's palette, so the profile's pane
    // lost its scheme on the echo.
    cx.update(gpui_component::init);
    let shell = shell_with_a_schemed_profile_tab(cx, "global-scheme-echo");
    let store = store_with_profiles(
        "global-scheme-echo-store",
        vec![Profile {
            color_scheme: Some("Dracula".to_owned()),
            ..sh_profile()
        }],
    );
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &DropTermConfig {
            color_scheme_dark: "Nord".to_owned(),
            // The extended completions tier stays off: the echo's
            // reload reads the machine's installed table when it
            // is on.
            autosuggestions_completions_extended: false,
            ..DropTermConfig::default()
        },
    )
    .expect("the editor saves the scheme");
    let [under, plain, _] = profile_tab_ids(&shell, cx);

    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        assert!(
            cx.update(|cx| shell.read(cx).pending_theme),
            "the global scheme edit arms the theme pass"
        );
        cx.update(|cx| shell.update(cx, Shell::apply_pending_theme));
    });

    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell.config.color_scheme_dark, "Nord",
            "the echo landed the global edit"
        );
        assert_eq!(
            theme_colors(&shell.colors_of_tab(plain, true)),
            theme_colors(&registry_scheme("Nord")),
            "a plain pane receives the global edit"
        );
        assert_eq!(
            theme_colors(&shell.colors_of_tab(under, true)),
            theme_colors(&registry_scheme("Dracula")),
            "the profile's pane receives its own scheme, not the global edit"
        );
    });
}

#[gpui::test]
fn a_pane_already_rendering_its_resolution_is_skipped(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_schemed_profile_tab(cx, "retheme-skip");
    let [under, plain, _] = profile_tab_ids(&shell, cx);
    let (dracula, dark, light) = (
        registry_scheme("Dracula"),
        registry_scheme("GitHub Dark"),
        registry_scheme("GitHub Light"),
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            theme_pass_hands(shell, under, true, &dracula),
            None,
            "a profile's pane already in its own scheme is skipped"
        );
        assert_eq!(
            theme_pass_hands(shell, under, true, &dark),
            Some(theme_colors(&dracula)),
            "the same pane still in the global scheme is re-skinned into its own"
        );
        assert_eq!(
            theme_pass_hands(shell, plain, true, &dark),
            None,
            "a plain pane already in the global scheme is skipped"
        );
        assert_eq!(
            theme_pass_hands(shell, plain, true, &dracula),
            Some(theme_colors(&dark)),
            "a plain pane in another scheme is re-skinned into the global"
        );
        // The OS dark/light flip rides the same pass under the
        // other mode. A profile's scheme is mode-independent, so
        // its pane is skipped again; a plain pane still in the
        // dark global is re-skinned into the light one.
        assert_eq!(
            theme_pass_hands(shell, under, false, &dracula),
            None,
            "an OS flip skips a profile's pane already in its mode-independent scheme"
        );
        assert_eq!(
            theme_pass_hands(shell, plain, false, &dark),
            Some(theme_colors(&light)),
            "an OS flip re-skins a plain pane into the other mode's global"
        );
    });
}

#[gpui::test]
fn a_plain_fleet_is_unchanged(cx: &mut gpui::TestAppContext) {
    // No profiles: every pane receives the global, the applied
    // Kit theme's own palette, and a pane already there is
    // skipped.
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "plain-fleet-theme", 3);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.autosuggestions_completions_extended = false;
        });
    });
    let store = store_with_profiles("plain-fleet-theme-store", Vec::new());

    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        drain_the_appearance_pass(&shell, cx);
        echo_the_store(&shell, &store, cx);
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert!(!shell.pending_theme, "an unchanged echo arms nothing");
            let applied = resolve_theme(&shell.config, &shell.user_schemes);
            assert!(applied.dark, "the pins hold the dark seam");
            for tab in shell.tabs.records() {
                assert_eq!(
                    theme_colors(&shell.colors_of_tab(tab.id, applied.dark)),
                    theme_colors(&applied.colors),
                    "every pane receives the global, the applied theme's own palette"
                );
                assert_eq!(
                    theme_pass_hands(shell, tab.id, applied.dark, &applied.colors),
                    None,
                    "a pane already in the global is skipped"
                );
            }
        });
    });
}

/// The loop no paneless pin can run, read off the source the way
/// the echo-cadence pin reads the tick: the Kit's tokens take the
/// active tab's theme through the one funnel the switch sites call,
/// and each pane's colors come through the pass's own per-tab call
/// under the OS mode, never the chrome's worn mode and never the
/// chrome's palette.
#[test]
fn the_theme_pass_hands_each_pane_its_own_tab_s_colors() {
    let source = include_str!("../../app_shell/appearance.rs");
    let pass = source
        .split("    pub(super) fn apply_pending_theme(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the theme apply point stands")
        .split("\n    }\n")
        .next()
        .expect("the apply point's body");
    assert!(
        pass.contains("self.follow_active_theme(cx);"),
        "the Kit's tokens take the active tab's theme:\n{pass}"
    );
    assert!(
        pass.contains("self.retheme_for(*id, is_dark, pane.read(cx).colors())"),
        "each pane's colors resolve through its own tab:\n{pass}"
    );
    assert!(
        !pass.contains("pane.retheme(&theme.colors"),
        "no pane receives the chrome's palette:\n{pass}"
    );
}

// --- the chrome on the active tab's own profile (per-profile
// settings, profile-live-apply L2) ---
//
// The chrome is one surface every tab shares: the Kit's tokens and
// the shell's own painted strip, bands, rails, and dialogs. It wears
// the active tab's theme, so a profile's scheme reaches the tab bar
// and the panels the way it reaches the pane, and leaves with the
// tab.

use crate::app_shell::appearance::resolve_tab_theme;
use dropterm::core::config::ThemePreference;
use dropterm::core::palette::{Command, Section, Verb};

/// The background token the Kit parses a scheme into: the
/// generator's JSON applied to a scratch theme, the pins' oracle for
/// what the chrome's tokens read once that scheme is applied.
fn kit_background_of(name: &str, dark: bool) -> gpui::Hsla {
    let json = crate::theme_gen::kit_theme_json(&registry_scheme(name), name, dark);
    let config: gpui_component::ThemeConfig =
        serde_json::from_value(json).expect("the generated theme parses");
    let mut theme = gpui_component::Theme::default();
    theme.apply_config(&std::rc::Rc::new(config));
    theme.background
}

/// The chrome's two halves as they stand: the palette the shell's
/// own painted chrome resolves, and the Kit's applied background
/// token.
fn chrome_pair(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> (ThemeColors, gpui::Hsla) {
    cx.update(|cx| {
        (
            theme_colors(&shell.read(cx).chrome_theme().colors),
            cx.theme().background,
        )
    })
}

/// A `shell_with_a_schemed_profile_tab` fleet with the Kit
/// initialized and the tab under `sh` (Dracula) active. The
/// preference is pinned dark so no neighbor's system-mode seam can
/// move the global pair under the pin.
fn shell_on_a_schemed_profile_tab(
    cx: &mut gpui::TestAppContext,
    tag: &str,
) -> (Entity<Shell>, [TabId; 3]) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_schemed_profile_tab(cx, tag);
    let ids = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.config.theme_preference = ThemePreference::Dark;
            shell.select_tab(ids[0], cx);
        });
    });
    (shell, ids)
}

/// The bug this section closes: a profile's scheme reached its own
/// pane and left the chrome on the global pair, because every chrome
/// read resolved the config with no profile. Under the profile the
/// chrome wears the profile's scheme, both halves; a plain tab and a
/// dangling id return it to the global. The switch lands inside the
/// select itself: no tick runs between the select and the read.
#[gpui::test]
fn the_chrome_wears_the_active_tab_s_own_scheme(cx: &mut gpui::TestAppContext) {
    let (shell, [_, plain, dangling]) = shell_on_a_schemed_profile_tab(cx, "chrome-active-scheme");
    assert_eq!(
        chrome_pair(&shell, cx),
        (
            theme_colors(&registry_scheme("Dracula")),
            kit_background_of("Dracula", true),
        ),
        "under the profile the chrome wears its scheme"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).theme.0.clone()),
        "Dracula",
        "the applied identity is the profile's scheme"
    );
    for (tab, kind) in [(plain, "a plain tab"), (dangling, "a dangling id")] {
        cx.update(|cx| shell.update(cx, |shell, cx| shell.select_tab(tab, cx)));
        assert_eq!(
            chrome_pair(&shell, cx),
            (
                theme_colors(&registry_scheme("GitHub Dark")),
                kit_background_of("GitHub Dark", true),
            ),
            "{kind} returns the chrome to the global"
        );
        assert_eq!(
            cx.update(|cx| shell.read(cx).theme.0.clone()),
            "GitHub Dark",
            "{kind}: the applied identity follows"
        );
    }
}

/// No pane boots in this pin (docs/docs/research/pty-test-gate.md).
/// The close tail hands the chrome to the successor: closing down to
/// the profile's tab leaves that tab's scheme on the chrome, with no
/// tick between the close and the read.
#[gpui::test]
fn closing_down_to_a_profile_s_tab_passes_the_chrome_to_it(cx: &mut gpui::TestAppContext) {
    let (shell, [_, plain, dangling]) =
        shell_on_a_schemed_profile_tab(cx, "chrome-close-successor");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.select_tab(plain, cx);
            shell.close_now(plain, cx);
            shell.close_now(dangling, cx);
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).tabs.records().len()),
        1,
        "the profile's tab is the one left showing"
    );
    assert_eq!(
        chrome_pair(&shell, cx),
        (
            theme_colors(&registry_scheme("Dracula")),
            kit_background_of("Dracula", true),
        ),
        "the successor's scheme is on the chrome"
    );
}

/// No pane boots in this pin (docs/docs/research/pty-test-gate.md).
/// The echo's cadence carries a profile's scheme edit to the chrome
/// through the tick's own apply point: the pass takes the active
/// tab's new theme, and a plain tab is still the global.
#[gpui::test]
fn a_profile_scheme_edit_lands_on_the_chrome_while_its_tab_is_active(
    cx: &mut gpui::TestAppContext,
) {
    // The echo's source: the store's `sh` profile picks Dracula,
    // against the default global pair.
    cx.update(gpui_component::init);
    let shell = shell_with_a_profile_tab(cx, "chrome-scheme-echo");
    let [under, plain, _] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.config.theme_preference = ThemePreference::Dark;
            shell.select_tab(under, cx);
        });
    });
    let global = (
        theme_colors(&registry_scheme("GitHub Dark")),
        kit_background_of("GitHub Dark", true),
    );
    assert_eq!(
        chrome_pair(&shell, cx),
        global,
        "before the echo the chrome stands on the global scheme"
    );
    let store = store_with_profiles(
        "chrome-scheme-echo-store",
        vec![Profile {
            color_scheme: Some("Dracula".to_owned()),
            ..sh_profile()
        }],
    );

    echo_the_store(&shell, &store, cx);
    assert!(
        cx.update(|cx| shell.read(cx).pending_theme),
        "the profile edit arms the theme pass"
    );
    cx.update(|cx| shell.update(cx, Shell::apply_pending_theme));

    assert_eq!(
        chrome_pair(&shell, cx),
        (
            theme_colors(&registry_scheme("Dracula")),
            kit_background_of("Dracula", true),
        ),
        "the active tab's own new scheme lands on the chrome"
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.select_tab(plain, cx)));
    assert_eq!(
        chrome_pair(&shell, cx),
        global,
        "a plain tab's chrome is still the global"
    );
}

/// A profile's scheme is mode-independent, so its chrome's mode is
/// the palette's own: a dark scheme is a dark chrome under a light
/// OS and a light scheme a light chrome under a dark one. A tab that
/// follows the global pair, or names a scheme nothing knows, keeps
/// the preference's mode.
#[test]
fn a_profile_s_own_scheme_decides_the_chrome_s_mode() {
    let dark = DropTermConfig {
        theme_preference: ThemePreference::Dark,
        ..DropTermConfig::default()
    };
    let light = DropTermConfig {
        theme_preference: ThemePreference::Light,
        ..DropTermConfig::default()
    };
    let schemed = |name: &str| Profile {
        color_scheme: Some(name.to_owned()),
        ..sh_profile()
    };

    let theme = resolve_tab_theme(&light, Some(&schemed("Dracula")), &[]);
    assert!(theme.dark, "Dracula is a dark chrome under a light OS");
    assert_eq!(theme.name, "Dracula");
    assert_eq!(
        theme_colors(&theme.colors),
        theme_colors(&registry_scheme("Dracula"))
    );

    let theme = resolve_tab_theme(&dark, Some(&schemed("Solarized Light")), &[]);
    assert!(
        !theme.dark,
        "Solarized Light is a light chrome under a dark OS"
    );
    assert_eq!(theme.name, "Solarized Light");

    assert!(
        !resolve_tab_theme(&light, Some(&sh_profile()), &[]).dark,
        "a tab following the global pair keeps the light mode"
    );
    assert!(
        resolve_tab_theme(&dark, Some(&sh_profile()), &[]).dark,
        "a tab following the global pair keeps the dark mode"
    );
    assert!(
        !resolve_tab_theme(&light, Some(&schemed("No Such Scheme")), &[]).dark,
        "an unknown name is no scheme of the profile's own"
    );
}

/// No pane boots in this pin (docs/docs/research/pty-test-gate.md).
/// An OS flip owes every pane a re-resolve, whatever the active tab
/// wears: under a profile's tab the chrome keeps its
/// mode-independent scheme, and a plain pane is still handed the
/// other mode's global. The flip's own arm is set by hand, because
/// the pins never bump the mode revision their neighbors read.
#[gpui::test]
fn an_os_flip_keeps_a_profile_s_chrome_and_still_moves_the_plain_panes(
    cx: &mut gpui::TestAppContext,
) {
    let (shell, [under, plain, _]) = shell_on_a_schemed_profile_tab(cx, "chrome-os-flip");
    let (dracula, dark, light) = (
        registry_scheme("Dracula"),
        registry_scheme("GitHub Dark"),
        registry_scheme("GitHub Light"),
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.theme_preference = ThemePreference::System;
            shell.pending_theme = true;
        });
    });

    dropterm::core::system_mode::with_system_mode(false, || {
        cx.update(|cx| shell.update(cx, Shell::apply_pending_theme));
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert!(!shell.pending_theme, "the pass consumes its staging");
            assert_eq!(
                (shell.theme.0.as_str(), shell.theme.1),
                ("Dracula", true),
                "the profile's chrome keeps its scheme and its mode across the flip"
            );
            assert_eq!(
                theme_pass_hands(shell, under, false, &dracula),
                None,
                "the profile's pane is skipped: its scheme is mode-independent"
            );
            assert_eq!(
                theme_pass_hands(shell, plain, false, &dark),
                Some(theme_colors(&light)),
                "a plain pane is handed the light global"
            );
        });
    });
    assert_eq!(
        kit_background_of("Dracula", true),
        cx.update(|cx| cx.theme().background),
        "the Kit's tokens still wear the profile's scheme"
    );
}

/// The flip's arm, read off the tick the way the echo-cadence pin
/// reads it: a revision bump arms the fleet pass unconditionally. The
/// identity gate would swallow the flip under a profile's active
/// tab, whose chrome does not move, and leave every plain pane in
/// the old mode.
#[test]
fn an_os_flip_arms_the_fleet_pass_whatever_the_active_tab_wears() {
    let tick = include_str!("../../app_shell/pump.rs")
        .split("    pub(super) fn tick_system_mode(&mut self) {")
        .nth(1)
        .expect("the system-mode tick stands")
        .split("\n    }\n")
        .next()
        .expect("the tick's body");
    assert!(
        tick.contains("self.pending_theme = true;"),
        "a flip arms the fleet pass:\n{tick}"
    );
    assert!(
        !tick.contains("stage_theme_if_changed"),
        "no identity gate stands between a flip and the fleet's re-resolve:\n{tick}"
    );
}

/// A palette scheme row is a global pick, so it writes the slot of
/// the mode the global pair resolves in. A profile's dark chrome
/// over a light OS must not send the pick to the dark slot.
#[gpui::test]
fn a_palette_scheme_pick_writes_the_slot_of_the_global_mode(cx: &mut gpui::TestAppContext) {
    let (shell, [under, ..]) = shell_on_a_schemed_profile_tab(cx, "chrome-palette-pick");
    let store = ScratchDir::new("chrome-palette-pick-store");
    let pick = Command {
        id: "scheme:Nord".to_owned(),
        label: "Scheme: Nord".to_owned(),
        subtitle: None,
        section: Section::ColorSchemes,
        chord: None,
        verb: Verb::ApplyScheme("Nord".to_owned()),
    };
    let visual = cx.add_empty_window();
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.config.theme_preference = ThemePreference::Light;
            shell.settings_dir = Some(store.0.clone());
            shell.run_pick_on_tab(pick, Some(under), window, cx);
        });
    });
    // A scheme write persists alone and leaves the apply to the
    // watcher's echo, so the store is what the pick wrote.
    let stored = DropTermConfig::reload_from(&store.0, &DropTermConfig::default());
    assert_eq!(
        stored.color_scheme_light, "Nord",
        "the pick lands in the light slot, the global pair's mode"
    );
    assert_eq!(
        stored.color_scheme_dark, "GitHub Dark",
        "the dark slot is untouched"
    );
}

/// The painted chrome's every read resolves the active tab's theme,
/// read off the source: no painter resolves the config alone, so the
/// strip, the bands, the rails, the dialogs, the close card, and the
/// Settings palette can never part from the Kit's tokens.
#[test]
fn the_painted_chrome_resolves_the_active_tab_s_theme() {
    for (name, source, reads) in [
        ("the bands", include_str!("../../app_shell/bands.rs"), 3),
        ("the rails", include_str!("../../app_shell/rail.rs"), 1),
        ("the dialog", include_str!("../../app_shell/dialog.rs"), 1),
        (
            "the close card",
            include_str!("../../app_shell/close.rs"),
            1,
        ),
    ] {
        assert!(
            !source.contains("resolve_theme(&self.config"),
            "{name}: no read resolves the config alone"
        );
        assert_eq!(
            source.matches("self.chrome_theme()").count(),
            reads,
            "{name}: every read resolves the active tab's theme"
        );
    }
    let settings = include_str!("../../settings.rs");
    assert!(
        settings.contains("shell.chrome_theme().colors"),
        "the Settings palette resolves the active tab's theme"
    );
    assert!(
        !settings.contains("resolve_theme("),
        "the Settings palette never resolves the config alone"
    );
}

/// The applies no paneless pin can run, read off the source: every
/// leaf that changes the active tab, or the active tab's profile,
/// makes the chrome follow inside the same update, so the chrome and
/// the pane land in one frame; the boot hands the restored session's
/// active tab over the same funnel before any window opens.
#[test]
fn every_active_tab_change_makes_the_chrome_follow() {
    let follow = "self.follow_active_theme(cx);";
    let tabs = include_str!("../../app_shell/tabs.rs");
    for site in [
        "    pub(super) fn select_tab(&mut self, id: TabId, cx: &mut Context<Self>) {",
        "    pub(super) fn spawn_command_tab(",
        "    pub(super) fn duplicate_tab(",
        "    pub(super) fn apply_tab_verb(",
        "    pub(super) fn switch_tab_profile(",
    ] {
        let body = tabs
            .split(site)
            .nth(1)
            .unwrap_or_else(|| panic!("the leaf stands: {site}"))
            .split("\n    }\n")
            .next()
            .expect("the leaf's body");
        assert!(
            body.contains(follow),
            "{site} makes the chrome follow:\n{body}"
        );
    }
    let close = include_str!("../../app_shell/close.rs");
    let body = close
        .split("    pub(super) fn close_now(&mut self, id: TabId, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the close tail stands")
        .split("\n    }\n")
        .next()
        .expect("the close tail's body");
    assert!(
        body.contains(follow),
        "the close tail makes the chrome follow:\n{body}"
    );
    assert!(
        include_str!("../../app_shell.rs")
            .contains("shell.update(cx, Shell::follow_active_theme);"),
        "the boot hands the active tab's theme over the same funnel"
    );
}

// --- the opacity and font passes on each pane's own profile
// (per-profile settings, profile-live-apply L3) ---

/// The opacity and the family the passes hand the tab `id`'s pane,
/// through the passes' own per-tab calls.
fn appearance_pair(shell: &Shell, id: TabId) -> (u8, String) {
    (
        shell.opacity_of_tab(id),
        shell.font_name_of_tab(id).to_owned(),
    )
}

/// The tick's opacity and font apply points, in the tick's own
/// order.
fn drain_the_fleet_retune(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, Shell::apply_pending_opacity);
        shell.update(cx, Shell::apply_pending_font);
    });
}

/// No pane boots in these pins: a live PTY's reader thread cannot
/// run in the suite (docs/docs/research/pty-test-gate.md). The
/// pins are the opacity and the family each pass hands a pane,
/// read through the pass's own per-tab call after a real echo off
/// a scratch store, never the retuned skin.
#[gpui::test]
fn a_profiles_pane_retunes_to_its_own_opacity_and_family(cx: &mut gpui::TestAppContext) {
    // The echo's source: the store's `sh` profile fixes its own
    // opacity and family, against the default globals.
    cx.update(gpui_component::init);
    let shell = shell_with_a_profile_tab(cx, "retune-profile");
    let store = store_with_profiles(
        "retune-profile-store",
        vec![Profile {
            font_name: Some("Dropterm Profile Face".to_owned()),
            opacity: Some(40),
            ..sh_profile()
        }],
    );
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    let global = cx.update(|cx| {
        let shell = shell.read(cx);
        let global = appearance_pair(shell, plain);
        assert_eq!(
            appearance_pair(shell, under),
            global,
            "before the echo both tabs stand on the global pair"
        );
        global
    });

    echo_the_store(&shell, &store, cx);
    drain_the_fleet_retune(&shell, cx);

    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            appearance_pair(shell, under),
            (40, "Dropterm Profile Face".to_owned()),
            "the profile's pane retunes to its own opacity and family"
        );
        assert_eq!(
            appearance_pair(shell, plain),
            global,
            "a plain pane retunes to the global pair"
        );
        assert_eq!(
            appearance_pair(shell, dangling),
            global,
            "a dangling id retunes to the global pair"
        );
        assert_eq!(
            (shell.rendered_opacity, shell.rendered_font_family.as_str()),
            (global.0, global.1.as_str()),
            "the stage-compare baselines hold the global pair, never a profile's"
        );
        assert_eq!(
            shell.band_font.family.as_ref(),
            crate::terminal::host::resolve_family(
                cx.text_system(),
                Some(dropterm::core::config::DEFAULT_FONT)
            ),
            "the band keeps the global's family, though a profile wears another"
        );
    });
}

#[gpui::test]
fn a_plain_pane_retunes_to_the_global_pair(cx: &mut gpui::TestAppContext) {
    // No profile anywhere: a hand edit of the global `opacity` and
    // `font_name` reaches every pane as the global pair.
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "retune-plain", 3);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.autosuggestions_completions_extended = false;
        });
    });
    let store = ScratchDir::new("retune-plain-store");
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &DropTermConfig {
            font_name: "Dropterm Edited Face".to_owned(),
            opacity: 55,
            autosuggestions_completions_extended: false,
            ..DropTermConfig::default()
        },
    )
    .expect("the hand edit saves the pair");

    echo_the_store(&shell, &store, cx);
    drain_the_fleet_retune(&shell, cx);

    cx.update(|cx| {
        let shell = shell.read(cx);
        let edited = (55, "Dropterm Edited Face".to_owned());
        for tab in shell.tabs.records() {
            assert_eq!(
                appearance_pair(shell, tab.id),
                edited,
                "every pane retunes to the edited global pair"
            );
        }
        assert_eq!(
            (shell.rendered_opacity, shell.rendered_font_family.as_str()),
            (edited.0, edited.1.as_str()),
            "the baselines follow the global edit"
        );
    });
}

/// The loops no paneless pin can run, read off the source the way
/// the echo-cadence pin reads the tick: each pane takes its value
/// through the pass's own per-tab call, each distinct family
/// resolves once, and the band keeps the global's.
#[test]
fn the_opacity_and_font_passes_hand_each_pane_its_own_tab_s_pair() {
    let source = include_str!("../../app_shell/appearance.rs");
    let opacity = source
        .split("    pub(super) fn apply_pending_opacity(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the opacity apply point stands")
        .split("\n    }\n")
        .next()
        .expect("the apply point's body");
    assert!(
        opacity.contains("let opacity = self.opacity_of_tab(*id);")
            && opacity.contains("pane.set_opacity(opacity, cx)"),
        "each pane's opacity resolves through its own tab:\n{opacity}"
    );
    let font = source
        .split("    pub(super) fn apply_pending_font(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the font apply point stands")
        .split("\n    }\n")
        .next()
        .expect("the apply point's body");
    assert!(
        font.contains(".entry(self.font_name_of_tab(*id))"),
        "the panes group by their own tab's configured name:\n{font}"
    );
    assert!(
        font.contains("let family = resolve(name);"),
        "each distinct name resolves once, per group:\n{font}"
    );
    assert!(
        font.contains("let global = resolve(&configured);")
            && font.contains("self.band_font.family = global.into();"),
        "the band keeps the global's family:\n{font}"
    );
}

/// The scrollbar pass's loop, read off the source the same way
/// (terminal-scrollbar spec): the fleet takes the config's flag
/// (the key is global — no per-tab seam), and the tick carries
/// the pass on the apply point beside the backdrop's.
#[test]
fn the_scrollbar_pass_hands_the_fleet_the_configs_flag() {
    let source = include_str!("../../app_shell/appearance.rs");
    let pass = source
        .split("    pub(super) fn reconcile_scrollbars(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the scrollbar apply point stands")
        .split("\n    }\n")
        .next()
        .expect("the apply point's body");
    assert!(
        pass.contains("let visible = self.config.scrollbar_visible;")
            && pass.contains("pane.set_scrollbar(visible, cx)"),
        "every pane takes the config's flag:\n{pass}"
    );
    let tick = include_str!("../../app_shell.rs")
        .split("shell.update(cx, Shell::reconcile_backdrops);")
        .nth(1)
        .expect("the tick carries the backdrop's reconcile");
    let near: String = tick.lines().take(6).collect::<Vec<_>>().join("\n");
    assert!(
        near.contains("Shell::reconcile_scrollbars"),
        "the pass rides the tick right beside the backdrop's: {near}"
    );
}
