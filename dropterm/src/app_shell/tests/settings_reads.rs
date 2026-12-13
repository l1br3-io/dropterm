use super::*;

// --- the Settings open's reads run off the UI thread ---

/// The open never waits on its reads: the view is built on the UI
/// thread from what the shell's ledger already holds, the font scan
/// runs elsewhere, and the header says so until the reads land. The
/// test reads the state between the open and its first read: nothing
/// is parked, so the executors have run nothing the open queued.
#[gpui::test]
fn the_open_builds_its_view_before_its_reads_land(cx: &mut gpui::TestAppContext) {
    use dropterm::core::settings::SettingsPage;
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let ledger = cx.update(|cx| shell.read(cx).settings.font_families.clone());

    let mut settings = open_settings_rig(&shell, cx, SettingsPage::Appearance, 960., 720.);

    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(
            read.settings_view.is_some(),
            "arranged: the view stands, no read having run"
        );
        assert_eq!(
            read.settings.font_families, ledger,
            "the open's build left the font ledger alone: the scan does not run on the UI thread"
        );
    });
    assert!(
        settings.debug_bounds("settings-popup-loading").is_some(),
        "the header carries the loading mark while a read is in flight"
    );

    settings.run_until_parked();
    draw_a_frame(&mut settings);
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert_eq!(
            read.settings.font_families,
            dropterm::core::font_list::load_monospace_families(),
            "the scan landed on the ledger"
        );
    });
    assert!(
        settings.debug_bounds("settings-popup-loading").is_none(),
        "the loading mark left with the last read"
    );
}

/// A scan that lands under a standing view re-seeds the font picker
/// from the ledger: its rows become the landed list, and the stored
/// family stays what it shows, at the landed list's own row.
#[gpui::test]
fn a_landed_scan_reseeds_the_font_picker_and_keeps_the_stored_family(
    cx: &mut gpui::TestAppContext,
) {
    use dropterm::core::settings::SettingsPage;
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let stored = cx.update(|cx| shell.read(cx).config.font_name.clone());
    let mut settings = settings_rig_over(&shell, cx, SettingsPage::Appearance);
    // A list the picker has never seen, the stored family last.
    let landed = vec!["A Mono".to_string(), "B Mono".to_string(), stored.clone()];

    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.land_font_families(landed, Duration::ZERO, cx);
        });
    });
    draw_a_frame(&mut settings);

    settings.update(|_, cx| {
        let view = shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands")
            .read(cx);
        let picker = view.font_picker().state.read(cx);
        assert_eq!(
            picker.selected_value(),
            Some(&stored),
            "the stored family stays what the picker shows"
        );
        assert_eq!(
            picker.selected_index(cx).map(|index| index.row),
            Some(2),
            "the rows are the landed list: the stored family sits at its row"
        );
    });
}

/// A scan that lands under an open profile form re-seeds the form's
/// family dropdown the same way, and a pick on its rows resolves
/// against the ledger the rows came from.
#[gpui::test]
fn a_landed_scan_reseeds_the_form_s_font_rows_and_a_pick_resolves_against_the_ledger(
    cx: &mut gpui::TestAppContext,
) {
    use dropterm::core::settings::{ProfileDraft, SettingsPage};
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let mut settings = settings_rig_over(&shell, cx, SettingsPage::Profiles);
    // A draft on a family no scan has listed yet.
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = Some(ProfileDraft {
                font_name: Some("C Mono".to_string()),
                ..ProfileDraft::add()
            });
            cx.notify();
        });
    });
    paint_settings(&mut settings);
    settings.update(|_, cx| {
        let view = shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands")
            .read(cx);
        assert_ne!(
            view.form_font_selected(cx).as_deref(),
            Some("C Mono"),
            "arranged: the family the list lacks is not what the dropdown shows"
        );
    });

    let landed = || {
        vec![
            "A Mono".to_string(),
            "B Mono".to_string(),
            "C Mono".to_string(),
        ]
    };
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.land_font_families(landed(), Duration::ZERO, cx);
        });
    });
    paint_settings(&mut settings);
    settings.update(|_, cx| {
        let view = shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands")
            .read(cx);
        assert_eq!(
            view.form_font_selected(cx).as_deref(),
            Some("C Mono"),
            "the dropdown shows the draft's family now that the list holds it"
        );
        // A pick on a row only the landed list holds.
        let select = view.form_font_select().expect("the form stands");
        select.update(cx, |_, cx| {
            cx.emit(gpui_component::select::SelectEvent::Confirm(Some(
                "B Mono".into(),
            )));
        });
    });
    settings.update(|_, cx| {
        let draft = shell
            .read(cx)
            .settings
            .profile_draft
            .clone()
            .expect("the draft stands");
        assert_eq!(
            draft.font_name.as_deref(),
            Some("B Mono"),
            "the pick resolved against the live ledger"
        );
    });
}

/// A read that lands after the close opens nothing: the ledger takes
/// the list, no view stands, and the next open is built from that
/// list without waiting for its own scan.
#[gpui::test]
fn a_read_that_lands_after_the_close_opens_nothing_and_the_next_open_carries_its_list(
    cx: &mut gpui::TestAppContext,
) {
    use dropterm::core::settings::SettingsPage;
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let mut settings = open_settings_rig(&shell, cx, SettingsPage::Appearance, 960., 720.);
    settings.update(|_, cx| shell.update(cx, Shell::close_settings));
    settings.run_until_parked();
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(!read.settings.open, "Settings stays closed");
        assert!(read.settings_view.is_none(), "the landing built no view");
    });

    settings.update(|_, cx| Shell::open_settings(&shell, SettingsPage::Appearance, cx));
    settings.update(|_, cx| {
        let read = shell.read(cx);
        let stored = read.config.font_name.clone();
        let view = read
            .settings_view
            .as_ref()
            .expect("the reopen built its view at once")
            .read(cx);
        assert_eq!(
            view.font_picker()
                .state
                .read(cx)
                .selected_index(cx)
                .map(|index| index.row),
            Some(dropterm::core::settings::font_picker_selected(
                &read.settings.font_families,
                &stored
            )),
            "the reopened picker was built from the landed list"
        );
    });
}

/// Where the reads run, against the source: the arm starts both on
/// the background executor, and the view's build names neither. The
/// WSL read is Windows's alone and no Linux run can watch it move, so
/// the source is its pin.
#[test]
fn the_reads_ride_the_background_executor_and_the_build_names_neither() {
    fn item<'a>(source: &'a str, head: &str) -> &'a str {
        let start = source
            .find(head)
            .unwrap_or_else(|| panic!("{head} stands in the source"));
        let end = start
            + source[start..]
                .find("\n    }\n")
                .unwrap_or_else(|| panic!("{head} ends at its own brace"));
        &source[start..end]
    }
    let editor = include_str!("../../app_shell/settings_editor.rs");
    let arm = item(editor, "fn arm_settings_reads(");
    assert!(
        arm.contains("load_monospace_families"),
        "the arm starts the font scan"
    );
    assert!(
        arm.contains("wsl::refresh_list"),
        "the arm starts the shell list read"
    );
    assert_eq!(
        arm.matches("background_spawn").count(),
        2,
        "both reads run on the background executor, one spawn each"
    );

    let settings = include_str!("../../settings.rs");
    let build = item(settings, "pub(crate) fn new(");
    assert!(
        !build.contains("load_monospace_families"),
        "the view's build scans no fonts"
    );

    let controls = include_str!("../../settings/controls.rs");
    let shell_control = item(controls, "pub(super) fn build_shell_control(");
    assert!(
        !shell_control.contains("refresh_list"),
        "the shell control's build reads no WSL list"
    );
}
