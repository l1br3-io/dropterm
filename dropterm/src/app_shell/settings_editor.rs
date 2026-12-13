// SPDX-License-Identifier: GPL-3.0-only

//! the shell's side of the settings window: open and close, search, the
//! profiles and keybinds gestures, the writes

use super::{App, Context, DismissSettings, Duration, Entity, Instant, Shell, Window};

use gpui::div;
use gpui::prelude::*;

/// The global-summon snapshot's cold-start load: the session
/// family off `XDG_CURRENT_DESKTOP` and the COSMIC custom map's
/// own-stem toggle chords. Absent files, unreadable paths, and
/// unparseable maps all answer the empty snapshot, so the Global
/// row's guidance and the onboarding's decision degrade, never an
/// error surface. Env-and-filesystem glue around core's pure
/// model (its tests pin every decision). The onboarding's
/// "Check again" and the confirmation refresh call it again.
// The summon key's road is a Linux-session shape.
#[cfg(target_os = "linux")]
pub(crate) fn load_summon_snapshot() -> crate::settings::SummonSnapshot {
    use dropterm::core::global_shortcut as gs;
    let environment = gs::detect_environment(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref());
    let mut display = Vec::new();
    let mut marker = false;
    if environment == gs::Environment::Cosmic {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let loaded = match home {
            Some(home) => gs::read_custom(&gs::custom_shortcuts_path(&home)),
            None => gs::ReadCustom::Absent,
        };
        if let gs::ReadCustom::Loaded(shortcuts) = loaded {
            let stem = gs::own_exe_stem().unwrap_or_default();
            display = gs::summon_entries(&shortcuts, &stem)
                .iter()
                .map(gs::binding_display)
                .collect();
            marker = shortcuts
                .0
                .iter()
                .any(|(binding, value)| gs::is_marker(binding, value, &stem));
        }
    }
    crate::settings::SummonSnapshot {
        environment,
        display,
        marker,
    }
}

impl Shell {
    /// The one path every profile write takes (`write_config`'s
    /// discipline for the list-shaped key): persist through core,
    /// the echo drives every apply.
    pub(crate) fn write_profile(&mut self, write: &dropterm::core::settings::ProfileWrite) {
        println!(
            "dropterm: profile write at +{}ms",
            self.boot.elapsed().as_millis()
        );
        if let Err(err) = write.persist(&dropterm::core::config::store::store_dir(), &self.config) {
            eprintln!("dropterm: failed to persist profile write: {err}");
            return;
        }
        self.config_quiet_until = None;
    }

    /// The Profiles page's gestures, each one landing in core's
    /// model and (at most) one write — the libcosmic arms' rules
    /// verbatim, the draft lock held by the disabled rendering (no
    /// list gesture is reachable while a draft is open).
    pub(crate) fn profile_select(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(profile) = self.config.profiles.get(index) {
            self.settings.profile_selection = Some(index);
            self.settings.profile_draft =
                Some(dropterm::core::settings::ProfileDraft::edit(index, profile));
            cx.notify();
        }
    }

    pub(crate) fn profile_add(&mut self, cx: &mut Context<Self>) {
        self.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        cx.notify();
    }

    pub(crate) fn profile_clone(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(source) = self.config.profiles.get(index) {
            self.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::clone_of(
                source,
                &self.config.profiles,
            ));
            cx.notify();
        }
    }

    pub(crate) fn profile_draft_field(
        &mut self,
        field: dropterm::core::settings::ProfileField,
        text: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            draft.set_field_text(field, text);
            cx.notify();
        }
    }

    /// A scheme pick buffers into the draft (the recolor lands on
    /// Save) and retires the scheme's stale error.
    pub(crate) fn profile_draft_scheme(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(pick) = dropterm::core::settings::profile_scheme_write(row, &self.user_schemes)
            && let Some(draft) = self.settings.profile_draft.as_mut()
        {
            draft.scheme = pick.field_value();
            draft
                .errors
                .retain(|(at, _)| *at != dropterm::core::settings::ProfileField::Scheme);
            cx.notify();
        }
    }

    /// A font-family pick buffers into the draft through the one
    /// pure rule, read against the list the dropdown was built
    /// from (the drawer's scan, held here so a click never
    /// resolves against a list it did not show). A stale row
    /// writes nothing.
    pub(crate) fn profile_draft_font_name(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(pick) =
            dropterm::core::settings::profile_font_write(row, &self.settings.font_families)
            && let Some(draft) = self.settings.profile_draft.as_mut()
        {
            draft.font_name = pick.field_value();
            cx.notify();
        }
    }

    /// A confirmed row of one of the form's "Input and
    /// suggestions" dropdowns. The row resolves through the
    /// field's own fixed row list (a boolean's "Use the global
    /// setting / On / Off", the mode's "Use the global setting /
    /// Rich / Native") and writes the draft's field; every
    /// dropdown of the section shares this one handler, keyed by
    /// its field. A stale row, a field without a dropdown, or no
    /// draft open writes nothing and opens none.
    pub(crate) fn profile_draft_pick(
        &mut self,
        field: dropterm::core::settings::ProfileField,
        row: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            match field {
                dropterm::core::settings::ProfileField::InputMode => {
                    if let Some(pick) = dropterm::core::settings::profile_mode_write(row) {
                        draft.input_mode = pick.field_value();
                        cx.notify();
                    }
                }
                field => {
                    if let Some(pick) = dropterm::core::settings::profile_boolean_write(row)
                        && draft.set_boolean_pick(field, pick.field_value())
                    {
                        cx.notify();
                    }
                }
            }
        }
    }

    /// The opacity override's pick (the follow-global toggle with the
    /// slider beside it): off writes `None`, on writes the slider's
    /// figure, and the model retires the field's stale error. With no
    /// draft open, nothing moves.
    pub(crate) fn profile_draft_opacity(&mut self, on: bool, value: u8, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            draft.set_opacity_override(on, value);
            cx.notify();
        }
    }

    /// One press on the profile form's plugin pick list
    /// (profile-plugin-scope): the draft's list moves through the one
    /// pure rule, read against the live scan. With no draft open,
    /// nothing moves.
    pub(crate) fn profile_draft_plugin_toggle(
        &mut self,
        id: &str,
        checked: bool,
        cx: &mut Context<Self>,
    ) {
        let scanned: Vec<&str> = self
            .plugin_manifests
            .iter()
            .map(|plugin| plugin.id.as_str())
            .collect();
        let Some(draft) = self.settings.profile_draft.as_mut() else {
            return;
        };
        draft.plugins = dropterm::core::settings::plugin_pick_toggle(
            &scanned,
            draft.plugins.as_deref(),
            id,
            checked,
        );
        cx.notify();
    }

    pub(crate) fn profile_draft_env_add(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            draft
                .env_rows
                .push(dropterm::core::settings::ProfileEnvRow::default());
            draft.errors.clear();
            cx.notify();
        }
    }

    pub(crate) fn profile_draft_env_remove(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            // A stale index (the "-" button's capture
            // double-fired before the re-render) removes nothing,
            // never panics: the guarded core remove.
            if draft.remove_env_row(index) {
                draft.errors.clear();
                cx.notify();
            }
        }
    }

    /// The transactional commit: one plan, at most one whole-list
    /// write plus the paired rename cascade, then the form closes on
    /// the row it wrote; an invalid Save writes nothing and errors
    /// every offending field at once.
    pub(crate) fn profile_draft_save(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.settings.profile_draft.clone() else {
            return;
        };
        let pre_append_len = self.config.profiles.len();
        let plan = dropterm::core::settings::plan_profile_save(
            &draft,
            &self.config.profiles,
            self.config.default_profile.as_deref(),
            &self.user_schemes,
        );
        match plan {
            dropterm::core::settings::ProfileSavePlan::Write {
                profiles,
                default_after_rename,
            } => {
                self.write_profile(&dropterm::core::settings::ProfileWrite::Profiles(profiles));
                if let Some(new_default) = default_after_rename {
                    self.write_profile(&dropterm::core::settings::ProfileWrite::DefaultProfile(
                        Some(new_default),
                    ));
                }
                self.settings.profile_selection = Some(
                    dropterm::core::settings::selection_after_save(&draft.mode, pre_append_len),
                );
                self.settings.profile_draft = None;
                println!(
                    "dropterm: profile saved at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            dropterm::core::settings::ProfileSavePlan::Invalid { errors } => {
                if let Some(open) = self.settings.profile_draft.as_mut() {
                    open.errors = errors;
                }
                println!(
                    "dropterm: profile save rejected (fields erroring) at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            // A stale edit or an unchanged draft closes clean — the
            // list moved under the form, or Save had nothing to do.
            _ => {
                self.settings.profile_draft = None;
            }
        }
        cx.notify();
    }

    pub(crate) fn profile_draft_cancel(&mut self, cx: &mut Context<Self>) {
        self.settings.profile_draft = None;
        cx.notify();
    }

    /// The Plugins page's accept gesture: the offer is re-read
    /// from the live scan and re-planned against the live list
    /// (`offer_plan`, the core's), so nothing the card showed
    /// when it rendered is trusted at the click. A `Write` lands
    /// through the one profile write path, the two calls the
    /// form's Save makes, and the config echo's reload refreshes
    /// every profile consumer, the page's cards included. Every
    /// other plan is one line and no write.
    pub(crate) fn profile_offer_accept(
        &mut self,
        plugin_id: &str,
        offer_id: &str,
        cx: &mut Context<Self>,
    ) {
        let Some((declared, plan)) = dropterm::core::plugins_manifest::offer_plan(
            &self.plugin_manifests,
            plugin_id,
            offer_id,
            &self.config.profiles,
            self.config.default_profile.as_deref(),
            &self.user_schemes,
        ) else {
            println!(
                "dropterm: plugins: profile '{offer_id}' from plugin '{plugin_id}' is no \
                 longer declared; nothing written"
            );
            return;
        };
        let name = declared.profile.name.trim().to_owned();
        let written = match plan {
            dropterm::core::settings::ProfileSavePlan::Write {
                profiles,
                default_after_rename,
            } => Some((profiles, default_after_rename)),
            dropterm::core::settings::ProfileSavePlan::Unchanged => {
                println!(
                    "dropterm: plugins: profile '{name}' from plugin '{plugin_id}' already \
                     matches; nothing written"
                );
                None
            }
            dropterm::core::settings::ProfileSavePlan::Invalid { errors } => {
                println!(
                    "dropterm: plugins: profile '{name}' from plugin '{plugin_id}' refused by \
                     the profile form: {}; nothing written",
                    errors.first().map_or_else(
                        || "an empty rejection".to_owned(),
                        |(_, error)| error.message().to_owned()
                    )
                );
                None
            }
            dropterm::core::settings::ProfileSavePlan::StaleEdit => {
                println!(
                    "dropterm: plugins: profile '{name}' from plugin '{plugin_id}' has no row \
                     left to update; nothing written"
                );
                None
            }
        };
        let Some((profiles, default_after_rename)) = written else {
            return;
        };
        let verb =
            if dropterm::core::settings::profile_named(&self.config.profiles, &name).is_some() {
                "updated"
            } else {
                "added"
            };
        self.write_profile(&dropterm::core::settings::ProfileWrite::Profiles(profiles));
        if let Some(new_default) = default_after_rename {
            self.write_profile(&dropterm::core::settings::ProfileWrite::DefaultProfile(
                Some(new_default),
            ));
        }
        println!("dropterm: plugins: profile '{name}' {verb} from plugin '{plugin_id}'");
        cx.notify();
    }

    /// The delete cluster: Arm swaps the armed row (single-row
    /// arming), Confirm deletes through the plan (one whole-list
    /// write plus the paired auto-clear), Keep disarms.
    pub(crate) fn profile_delete_arm(&mut self, index: usize, cx: &mut Context<Self>) {
        self.settings.profile_delete_armed =
            (self.settings.profile_delete_armed != Some(index)).then_some(index);
        cx.notify();
    }

    pub(crate) fn profile_delete_confirm(&mut self, index: usize, cx: &mut Context<Self>) {
        self.settings.profile_delete_armed = None;
        if let Some((profiles, paired)) = dropterm::core::settings::plan_profile_delete(
            &self.config.profiles,
            index,
            self.config.default_profile.as_deref(),
        ) {
            self.write_profile(&dropterm::core::settings::ProfileWrite::Profiles(profiles));
            if let Some(write) = paired {
                self.write_profile(&write);
            }
        }
        cx.notify();
    }

    pub(crate) fn profile_delete_keep(&mut self, cx: &mut Context<Self>) {
        self.settings.profile_delete_armed = None;
        cx.notify();
    }

    pub(crate) fn profile_reorder(
        &mut self,
        index: usize,
        direction: dropterm::core::settings::ReorderDirection,
        cx: &mut Context<Self>,
    ) {
        // A boundary press plans nothing (the model's own no-op).
        if let Some(write) =
            dropterm::core::settings::plan_profile_reorder(&self.config.profiles, index, direction)
        {
            self.write_profile(&dropterm::core::settings::ProfileWrite::Profiles(write));
        }
        cx.notify();
    }

    /// The default-profile picker's pick: commit on change through
    /// the module's planner (a stale index rejects inside).
    pub(crate) fn profile_pick_default(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(write) =
            dropterm::core::settings::default_picker_write(&self.config.profiles, row)
        {
            self.write_profile(&write);
        }
        cx.notify();
    }

    /// The store every keybinds read and write goes to: a test's,
    /// else the real one (`write_settings`'s rule).
    fn keybinds_store_dir(&self) -> std::path::PathBuf {
        // A test that reached the keybinds without a scratch store would
        // read a person's `keybinds.ron`, and the whole-map write replaces
        // the file's one key. Refused before the directory is answered.
        #[cfg(test)]
        assert!(
            self.settings_dir.is_some(),
            "a test's keybinds read or write needs a scratch store: set `settings_dir`"
        );
        self.settings_dir
            .clone()
            .unwrap_or_else(dropterm::core::config::store::store_dir)
    }

    /// The map a keybinds gesture plans from: the file's current
    /// map when it parses, else the running config's. The config
    /// lags the file while a hand edit's echo is pending, and
    /// until a later echo lands when the echo's quiet window
    /// dropped the first one, so a gesture that planned from the
    /// config would write the lagging map back over the file and
    /// erase the hand edit. The file's map is never behind the
    /// config: a Settings write persists before it lands.
    fn key_binds_to_plan_from(
        &self,
    ) -> std::collections::BTreeMap<String, dropterm::core::keybinds::Binding> {
        dropterm::core::config::store::peek(
            &self
                .keybinds_store_dir()
                .join(dropterm::core::config::store::KEYBINDS_FILE),
        )
        .map_or_else(
            || self.config.custom_key_binds.clone(),
            |section: dropterm::core::config::KeybindsSection| section.custom_key_binds,
        )
    }

    /// The one path every keybinds write takes: persist the
    /// whole `custom_key_binds` map to the store a test names,
    /// else the real one (`write_settings`'s rule, so no test's
    /// keybinds write can touch a person's config file). Once the
    /// file took it, the map lands on the running config and
    /// every standing pane at once (the rail keys' exception):
    /// the echo drops the signal of a write that lands inside its
    /// quiet window, and a write that only persisted left the
    /// running config behind the file for the next gesture to
    /// plan from. Answers whether the file took the write; a
    /// failed persist applies nothing.
    fn write_keybinds(
        &mut self,
        write: &dropterm::core::settings::KeybindsWrite,
        cx: &mut Context<Self>,
    ) -> bool {
        println!(
            "dropterm: keybinds write ({} custom entr{}) at +{}ms",
            write.0.len(),
            if write.0.len() == 1 { "y" } else { "ies" },
            self.boot.elapsed().as_millis()
        );
        let dir = self.keybinds_store_dir();
        if let Err(err) = write.persist(&dir) {
            eprintln!("dropterm: failed to persist keybinds write: {err}");
            return false;
        }
        self.config_quiet_until = None;
        self.config.custom_key_binds.clone_from(&write.0);
        self.hand_the_fleet_its_binds(cx);
        true
    }

    /// The Keybindings page's gestures: arm a row's capture
    /// (clearing any standing conflict), disarm, revert a row's
    /// custom entry (its defaults come back at once), clear a
    /// row's binding (the empty-key entry; no chord fires the
    /// action until the entry goes), and buffer the search box. A
    /// committed write reaches the running config and every open
    /// tab at once.
    pub(crate) fn keybind_capture_start(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.keybind_conflict = None;
        self.settings.summon_hotkey_error = None;
        println!("dropterm: keybind capture armed for {id}");
        self.settings.keybind_capture = Some(id);
        // The drawer holds the keyboard while armed: its focus handle
        // takes it, the pane's claim resumes when the capture ends.
        self.settings_capture_focus.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn keybind_capture_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keybind_capture_disarm(cx);
        // The keyboard returns to the open popup (the capture's
        // hand-off has a seat to leave from), or, with none
        // showing, to the active pane (the modal repair's rule).
        if let Some(popup) = self.top_popup_focus() {
            popup.focus(window, cx);
        } else if let Some(pane) = self.active_pane() {
            pane.read(cx).focus_handle().focus(window, cx);
        }
    }

    /// The armed capture's end with no focus move, for the close
    /// action's first layer (Escape while armed): the popup's handle
    /// already holds the keyboard there, since arming focused it.
    pub(crate) fn keybind_capture_disarm(&mut self, cx: &mut Context<Self>) {
        println!("dropterm: keybind capture canceled");
        self.settings.keybind_capture = None;
        self.settings.summon_hotkey_error = None;
        cx.notify();
    }

    /// The armed capture's key gate — every press the drawer sees
    /// while armed: Escape cancels, bare modifiers stay armed, any
    /// other chord commits through the verdict (the conflict shown
    /// inline, the write only on Commit).
    pub(crate) fn keybind_capture_key(
        &mut self,
        keystroke: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.settings.keybind_capture.clone() else {
            return;
        };
        if keystroke.key == "escape" {
            self.keybind_capture_end(window, cx);
            return;
        }
        if id == crate::settings::SUMMON_HOTKEY_CAPTURE_ID {
            let modifiers = dropterm::core::hotkey::Modifiers {
                ctrl: keystroke.modifiers.control,
                alt: keystroke.modifiers.alt,
                shift: keystroke.modifiers.shift,
                logo: keystroke.modifiers.platform,
            };
            match dropterm::core::hotkey::capture_hotkey(
                modifiers,
                &keystroke.key,
                &self.config.hotkey,
            ) {
                dropterm::core::hotkey::CaptureVerdict::Commit(spec) => {
                    self.settings.summon_hotkey_error = None;
                    self.write_settings(&dropterm::core::settings::PlannedWrite::Hotkey(spec));
                    self.keybind_capture_end(window, cx);
                }
                dropterm::core::hotkey::CaptureVerdict::Own => {
                    self.settings.summon_hotkey_error = None;
                    self.keybind_capture_end(window, cx);
                }
                dropterm::core::hotkey::CaptureVerdict::BareModifier => {}
                dropterm::core::hotkey::CaptureVerdict::NoModifier => {
                    self.settings.summon_hotkey_error =
                        Some("A summon hotkey needs at least one modifier.".to_string());
                    cx.notify();
                }
                dropterm::core::hotkey::CaptureVerdict::Unsupported(key) => {
                    self.settings.summon_hotkey_error =
                        Some(format!("'{key}' cannot be used in a summon hotkey."));
                    cx.notify();
                }
            }
            return;
        }
        let Some(key) = dropterm::core::keybinds::capture_key_name(&keystroke.key) else {
            return;
        };
        let mut modifiers = Vec::new();
        if keystroke.modifiers.control {
            modifiers.push(dropterm::core::keybinds::ModifierName::Ctrl);
        }
        if keystroke.modifiers.shift {
            modifiers.push(dropterm::core::keybinds::ModifierName::Shift);
        }
        if keystroke.modifiers.alt {
            modifiers.push(dropterm::core::keybinds::ModifierName::Alt);
        }
        if keystroke.modifiers.platform {
            modifiers.push(dropterm::core::keybinds::ModifierName::Super);
        }
        let binding = dropterm::core::keybinds::Binding { modifiers, key };
        // The gate and the plan read one map: the file's, which a hand
        // edit not yet echoed has ahead of the running config.
        let current = self.key_binds_to_plan_from();
        match dropterm::core::keybinds::capture_verdict(
            &id,
            &binding,
            &current,
            &self.script_commands,
        ) {
            dropterm::core::keybinds::CaptureVerdict::Commit => {
                let write =
                    dropterm::core::keybinds::with_custom_binding(&current, &id, binding.clone());
                if self.write_keybinds(&dropterm::core::settings::KeybindsWrite(write), cx) {
                    println!(
                        "dropterm: keybind captured for {id}: {}",
                        dropterm::core::keybinds::binding_display(&binding)
                    );
                }
                self.keybind_capture_end(window, cx);
            }
            // Already the row's own: a silent disarm.
            dropterm::core::keybinds::CaptureVerdict::Own => {
                self.keybind_capture_end(window, cx);
            }
            dropterm::core::keybinds::CaptureVerdict::Conflict(holder) => {
                self.settings.keybind_conflict = Some((id, holder));
                cx.notify();
            }
            dropterm::core::keybinds::CaptureVerdict::Unsupported => {
                eprintln!("dropterm: captured chord cannot be stored; dropping capture");
                self.keybind_capture_end(window, cx);
            }
        }
    }

    /// Reverts the Global summon hotkey to the platform default.
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows", test)),
        expect(
            dead_code,
            reason = "called by the macOS/Windows Keybindings Global row and Linux headless tests"
        )
    )]
    pub(crate) fn summon_hotkey_revert(&mut self, cx: &mut Context<Self>) {
        self.settings.summon_hotkey_error = None;
        self.write_settings(&dropterm::core::settings::PlannedWrite::Hotkey(
            dropterm::core::config::DEFAULT_HOTKEY.to_string(),
        ));
        cx.notify();
    }

    pub(crate) fn keybind_revert(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settings.keybind_conflict = None;
        let write =
            dropterm::core::keybinds::without_custom_binding(&self.key_binds_to_plan_from(), id);
        if self.write_keybinds(&dropterm::core::settings::KeybindsWrite(write), cx) {
            println!("dropterm: keybind reverted for {id}");
        }
        cx.notify();
    }

    /// The Keybindings page's Clear: the row's entry becomes the
    /// cleared one, so no chord fires the action until a capture
    /// or a Revert replaces the entry. Revert's twin: the conflict
    /// line goes, the whole map is written, one log line.
    pub(crate) fn keybind_clear(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settings.keybind_conflict = None;
        let write =
            dropterm::core::keybinds::with_cleared_binding(&self.key_binds_to_plan_from(), id);
        if self.write_keybinds(&dropterm::core::settings::KeybindsWrite(write), cx) {
            println!("dropterm: keybind cleared for {id}");
        }
        cx.notify();
    }

    pub(crate) fn keybind_search(&mut self, text: String, cx: &mut Context<Self>) {
        self.settings.keybind_search = text;
        cx.notify();
    }

    /// The sidebar search's one funnel: a query's start pins the
    /// origin page, its clear lands on the page the selection
    /// rule names (the picked page, else the origin).
    /// Display-only state: nothing writes.
    pub(crate) fn settings_search(&mut self, text: String, cx: &mut Context<Self>) {
        if self.settings.search.is_empty() && !text.is_empty() {
            self.settings.search_origin = self.settings.page;
            self.settings.search_picked = None;
        } else if !self.settings.search.is_empty() && text.is_empty() {
            self.settings.page = dropterm::core::settings::page_after_clear(
                self.settings.search_picked,
                self.settings.search_origin,
            );
            self.settings.search_picked = None;
        }
        self.settings.search = text;
        cx.notify();
    }

    /// Every trigger's one door: the chord, the context-menu row,
    /// the gear, a palette row, and the band's menu row. With
    /// Settings closed it opens on `page`; with it open it
    /// switches the page. It opens no window and sends no hide:
    /// Settings is a popup over the terminal, built at the shell's
    /// first render after the open. Call at App level, as every
    /// door does; a caller inside a shell update defers first
    /// (`Window::defer`), the chord's own shape. Swallowed while a
    /// tab's close confirmation is up.
    pub(crate) fn open_settings(
        shell: &Entity<Shell>,
        page: dropterm::core::settings::SettingsPage,
        cx: &mut App,
    ) {
        // A trigger does nothing while a tab's close confirmation
        // is up, the palette's own guard: the modal holds the
        // keyboard and its scrim covers the gear, but a palette
        // already open when a remote close arms the modal still
        // reaches this door, as does the chord's deferred call.
        if shell.read(cx).pending_close.is_some() {
            println!(
                "dropterm: settings trigger swallowed (the close-confirm holds the modal) at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
            return;
        }
        if shell.read(cx).settings.open {
            shell.update(cx, |shell, cx| {
                shell.set_settings_page(page, cx);
                println!(
                    "dropterm: settings page -> {page:?} at +{}ms",
                    shell.boot.elapsed().as_millis()
                );
            });
            return;
        }
        shell.update(cx, |shell, cx| {
            // The open commits an open rename first, exactly like the
            // reference bar's corner affordances.
            shell.commit_open_rename(cx);
            // One thing over the terminal: the palette leaves
            // before Settings stands.
            shell.close_palette(cx);
            // A close's repair slot dies with the reopen: the
            // popup's own claim holds the keyboard now.
            shell.settings_focus_repair = None;
            shell.settings.open = true;
            shell.settings.page = page;
            println!(
                "dropterm: settings opening at {page:?} at +{}ms",
                shell.boot.elapsed().as_millis()
            );
            cx.notify();
        });
        // The settings chord inside the popup binds at open: the
        // action's effective chord, a custom override included,
        // answers to the same press the pane's own map does. A
        // rebind during one open applies at the next (the newest
        // binding wins in gpui; the plan owns the trade).
        let binds = shell.read(cx).config.custom_key_binds.clone();
        if let Some(keystroke) = crate::palette::settings_chord_keystroke(&binds) {
            let predicate = gpui::KeyBindingContextPredicate::parse("settings-window")
                .unwrap()
                .into();
            match gpui::KeyBinding::load(
                &keystroke,
                Box::new(DismissSettings),
                Some(predicate),
                false,
                None,
                cx,
            ) {
                Ok(binding) => cx.bind_keys([binding]),
                Err(err) => eprintln!("dropterm: settings chord binding failed: {err:?}"),
            }
        }
    }

    /// Every close route's landing: the header's close button,
    /// Escape with nothing left to peel, and the chord from
    /// inside. The view leaves, and the drafts and the per-open
    /// page state reset, the reopen-fresh rule the window's close
    /// ran. It writes nothing, hides nothing, and sends nothing:
    /// the terminal never changed for the popup.
    pub(crate) fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.open = false;
        self.settings_view = None;
        // The repair slot (keyboard rule 3): the handle outlives the
        // popup, so the pane's claim would never fire on its own.
        self.settings_focus_repair = Some(self.settings_capture_focus.clone());
        self.settings.buffer.clear();
        self.settings.keybind_search.clear();
        self.settings.keybind_capture = None;
        self.settings.keybind_conflict = None;
        self.settings.summon_hotkey_error = None;
        // The search rides the same reopen-fresh rule: query,
        // origin, and pick drop with the popup.
        self.settings.search.clear();
        self.settings.search_origin = dropterm::core::settings::SettingsPage::Appearance;
        self.settings.search_picked = None;
        self.settings.pending_reverts.clear();
        self.settings.profile_selection = None;
        self.settings.profile_draft = None;
        self.settings.profile_delete_armed = None;
        println!(
            "dropterm: settings closed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// The top popup's focus handle while one shows: the card's
    /// while it shows, then the wizard's while one stands, then
    /// Settings' while it is open. The rules bind the top popup
    /// alone, so a popup beneath never claims while another shows
    /// over it.
    fn top_popup_focus(&self) -> Option<gpui::FocusHandle> {
        if let Some(focus) = self.about_focus.as_ref() {
            return Some(focus.clone());
        }
        if let Some(wizard) = self.wizard.as_ref() {
            return Some(wizard.focus.clone());
        }
        self.settings
            .open
            .then(|| self.settings_capture_focus.clone())
    }

    /// The departed handles' repairs, the render's own focus
    /// work after the popup's claim: a rename input's slot, a
    /// respawned pane's, the palette's list, a dialog's, a closed
    /// popup's own. Where the keyboard returns is the repair
    /// target (the top popup's handle while one shows, the active
    /// pane's otherwise), because a repair that landed on the
    /// pane under a showing popup would hold the keyboard there
    /// until the next render's claim: a frame of typing into the
    /// terminal. Each slot drops once anything else holds the
    /// keyboard.
    pub(super) fn repair_departed_handles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let repair_target = self
            .top_popup_focus()
            .or_else(|| self.active_pane().map(|pane| pane.read(cx).focus_handle()));
        // The rename's own repair: a departed input's handle hands the
        // keyboard to the repair target, the slot dropping once
        // anything else holds it.
        if let Some(departed) = self.rename_focus_repair.take()
            && departed.is_focused(window)
        {
            if let Some(target) = repair_target.as_ref() {
                target.focus(window, cx);
            }
            // Keep watching until the repair lands.
            if departed.is_focused(window) {
                self.rename_focus_repair = Some(departed);
            }
        }
        // The respawn's own repair: a profile respawn's departed pane
        // hands the keyboard to the repair target the same way (its
        // handle belongs to no live pane, so the tab swap's repair
        // can't catch it), the slot dropping once anything else holds
        // it.
        if let Some(departed) = self.respawn_focus_repair.take()
            && departed.is_focused(window)
        {
            if let Some(target) = repair_target.as_ref() {
                target.focus(window, cx);
            }
            if departed.is_focused(window) {
                self.respawn_focus_repair = Some(departed);
            }
        }
        // The palette's, the dialog's, and a closed popup's slots walk
        // the same repair, one handle at a time.
        let Self {
            palette_focus_repair,
            settings_focus_repair,
            wizard_focus_repair,
            about_focus_repair,
            dialog_focus_repair,
            ..
        } = self;
        Self::repair_modal_focus(palette_focus_repair, repair_target.as_ref(), window, cx);
        Self::repair_modal_focus(settings_focus_repair, repair_target.as_ref(), window, cx);
        Self::repair_modal_focus(wizard_focus_repair, repair_target.as_ref(), window, cx);
        Self::repair_modal_focus(about_focus_repair, repair_target.as_ref(), window, cx);
        Self::repair_modal_focus_many(dialog_focus_repair, repair_target.as_ref(), window, cx);
    }

    /// The width picks the page list's shape: read into the
    /// settings state every frame, and the view is told when it
    /// moves.
    pub(super) fn read_the_width_into_settings_nav(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let nav = dropterm::core::popup::nav_mode(window.bounds().size.width.as_f32());
        if self.settings.nav != nav {
            self.settings.nav = nav;
            if let Some(view) = self.settings_view.clone() {
                view.update(cx, |_, cx| cx.notify());
            }
        }
    }

    /// A showing popup keeps the keyboard, claimed in the shell's
    /// own render: with a top popup showing, a window with no
    /// focused element, or a pane holding the keyboard, gives it
    /// to the popup's handle, the tab-swap repair's shape. The
    /// popup's own inputs and popovers hold their own handles
    /// and are never touched, and the modal's handle is no
    /// pane's. This also carries a popup across a hide and show:
    /// the show path focuses nothing, and the pane's cooperative
    /// claim would otherwise take the keyboard on the first
    /// frame.
    pub(super) fn keep_the_keyboard_on_the_top_popup(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(popup) = self.top_popup_focus() else {
            return;
        };
        match window.focused(cx) {
            None => popup.focus(window, cx),
            Some(handle) => {
                let a_pane_holds = self
                    .panes
                    .values()
                    .any(|pane| pane.read(cx).focus_handle() == handle);
                if a_pane_holds {
                    popup.focus(window, cx);
                }
            }
        }
    }

    /// The two slow reads the view's lists feed from, started where
    /// the view is built and run on the background executor: the
    /// font scan (every platform) and the WSL list (`wsl.exe`,
    /// Windows). Neither holds the UI thread, so the open paints at
    /// once; each lands on the shell's ledger and reaches the view
    /// through its lists pass. A read already in flight serves this
    /// open too, so a reopen beside a late landing starts no second
    /// read.
    fn arm_settings_reads(&mut self, cx: &mut Context<Self>) {
        if !self.settings.reads.fonts {
            self.settings.reads.fonts = true;
            cx.spawn(async move |this, cx| {
                let started = Instant::now();
                let families = cx
                    .background_spawn(async move {
                        dropterm::core::font_list::load_monospace_families()
                    })
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    shell.land_font_families(families, started.elapsed(), cx);
                });
            })
            .detach();
        }
        if !self.settings.reads.shells {
            self.settings.reads.shells = true;
            cx.spawn(async move |this, cx| {
                let started = Instant::now();
                cx.background_spawn(async move { dropterm::core::wsl::refresh_list() })
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    shell.land_shell_list(started.elapsed(), cx);
                });
            })
            .detach();
        }
    }

    /// The font scan's landing: the ledger takes the families, the
    /// read's slot clears, and the next render re-seeds the pickers —
    /// a view's if one stands, the next open's otherwise. The log
    /// line carries the read's length, the number a slow open is
    /// read by.
    pub(crate) fn land_font_families(
        &mut self,
        families: Vec<String>,
        took: Duration,
        cx: &mut Context<Self>,
    ) {
        println!(
            "dropterm: settings font scan landed ({} families, {}ms) at +{}ms",
            families.len(),
            took.as_millis(),
            self.boot.elapsed().as_millis()
        );
        self.settings.font_families = families;
        self.settings.reads.fonts = false;
        self.settings.lists_epoch += 1;
        cx.notify();
    }

    /// The shell list read's landing: the list itself stays behind
    /// `wsl::listed`, which the shell picker's seed reads, so only
    /// the read's slot clears here.
    pub(crate) fn land_shell_list(&mut self, took: Duration, cx: &mut Context<Self>) {
        println!(
            "dropterm: settings shell list read landed ({}ms) at +{}ms",
            took.as_millis(),
            self.boot.elapsed().as_millis()
        );
        self.settings.reads.shells = false;
        self.settings.lists_epoch += 1;
        cx.notify();
    }

    /// The view is built at the shell's first render after an
    /// open: `open_settings` runs at App level with no window,
    /// and the Kit states need one. The build reads the shell, so
    /// it cannot run under the render's lease (gpui refuses a
    /// second lease of an entity): it is parked to the end of the
    /// effect cycle, where the old window's build stood. The build
    /// reads the ledger alone; the slow reads the lists feed from
    /// are started beside it and run elsewhere.
    pub(super) fn ensure_settings_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.open || self.settings_view.is_some() {
            return;
        }
        self.arm_settings_reads(cx);
        let shell = cx.entity();
        window.defer(cx, move |window, cx| {
            // A close may have landed inside the cycle.
            if !shell.read(cx).settings.open {
                return;
            }
            let view = crate::settings::SettingsWindow::new(shell.clone(), window, cx);
            shell.update(cx, |shell, cx| {
                shell.settings_view = Some(view);
                cx.notify();
            });
        });
    }

    /// The page swap's one door: leaving the Profiles page
    /// clears its draft and any armed delete (core's
    /// `apply_profile_draft_transition(Clear)` finally gains its
    /// caller), so the page never carries a stale half-form.
    pub(crate) fn set_settings_page(
        &mut self,
        page: dropterm::core::settings::SettingsPage,
        cx: &mut Context<Self>,
    ) {
        if self.settings.page == dropterm::core::settings::SettingsPage::Profiles
            && page != dropterm::core::settings::SettingsPage::Profiles
            && (self.settings.profile_draft.is_some()
                || self.settings.profile_delete_armed.is_some())
        {
            dropterm::core::settings::apply_profile_draft_transition(
                &mut self.settings.profile_draft,
                dropterm::core::settings::ProfileDraftTransition::Clear,
            );
            self.settings.profile_delete_armed = None;
        }
        self.settings.page = page;
        // A page chosen while the search stands is the picked
        // page the clear rule lands on.
        if !self.settings.search.is_empty() {
            self.settings.search_picked = Some(page);
        }
        cx.notify();
    }

    /// The one write path every drawer commit rides: clamp, persist
    /// through the store, and let the watcher's echo drive reloads while
    /// clearing any stale cooldown left by an earlier save. The rail
    /// keys, custom keybinds, login entry, and summon hotkey also apply
    /// right after persisting so rapid UI edits and OS-level
    /// registrations take effect without waiting on the watcher.
    pub(crate) fn write_settings(&mut self, write: &dropterm::core::settings::PlannedWrite) {
        let dir = self
            .settings_dir
            .clone()
            .unwrap_or_else(dropterm::core::config::store::store_dir);
        self.write_settings_in(write, &dir);
    }

    /// [`Self::write_settings`] over a chosen store dir, so a
    /// pin can write to a scratch store, never the real one. The
    /// persist comes first: a live-applied key lands on the running
    /// config and OS registrations only after the file took it, and a
    /// failed persist applies nothing.
    pub(super) fn write_settings_in(
        &mut self,
        write: &dropterm::core::settings::PlannedWrite,
        dir: &std::path::Path,
    ) {
        let write = write.clamped();
        let key = write.key();
        println!(
            "dropterm: settings write {} at +{}ms",
            key.key_name(),
            self.boot.elapsed().as_millis()
        );
        if let Err(err) = write.persist(dir, &self.config) {
            eprintln!(
                "dropterm: failed to persist settings write {}: {err}",
                key.key_name()
            );
            return;
        }
        // Clear any cooldown from an earlier reload so this save's own
        // watcher echo applies on the next tick.
        self.config_quiet_until = None;
        write.apply_live(&mut self.config);
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        match &write {
            dropterm::core::settings::PlannedWrite::StartAtLogin(on) => {
                self.follow_login_entry(*on);
            }
            dropterm::core::settings::PlannedWrite::Hotkey(spec) => {
                self.follow_hotkey(spec);
            }
            _ => {}
        }
        // The rails' width writes land on the containers at once
        // too, each deferring to an armed drag on its rail: the
        // settle's own write finds an empty slot and applies
        // itself.
        if matches!(
            write,
            dropterm::core::settings::PlannedWrite::PanelRailWidthPx(_)
                | dropterm::core::settings::PlannedWrite::LeftRailWidthPx(_)
        ) {
            self.sync_rail_widths();
        }
    }

    /// Composes the open Settings over the band: the band
    /// beneath, the popup above it whole, a sibling of the
    /// terminal's column and never inside the pane's div, so no
    /// key bubbles into the pane. The render applies it before
    /// the slide, and the terminal's own overlays mount over the
    /// slid result, as they always did.
    pub(super) fn popup_layer(&self, band: impl IntoElement) -> gpui::AnyElement {
        let Some(view) = self.settings_view.as_ref() else {
            return band.into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(band.into_any_element())
            .child(view.clone())
            .into_any_element()
    }
}
