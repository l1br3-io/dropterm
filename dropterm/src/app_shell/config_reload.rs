// SPDX-License-Identifier: GPL-3.0-only

//! the config echo: the reload and its followers, the login entry, the session write

use std::time::{Duration, Instant};

use super::{
    Action, Context, DropTermConfig, ExclusiveZone, KeyboardHold, Shell, SurfaceInputs, TabId,
    shown_keyboard_mode, tab_bar,
};

/// The fleet's structural truth the session save detects changes
/// against: ids in strip order with each tab's pin, rename override,
/// cwd, and profile id, plus the active index. Shell-title churn
/// stays out (the libcosmic cwd gate's Guake cadence — a vim
/// statusline is not a save trigger), and so does everything the
/// write recomputes fresh.
pub(super) type SessionShape = (
    Vec<(
        TabId,
        bool,
        Option<String>,
        Option<std::path::PathBuf>,
        Option<String>,
        Option<dropterm::core::tabs::TabLabel>,
    )>,
    usize,
);

/// One tab's session-write inputs, collected before the snapshots
/// borrow them (the libcosmic `write_session` shape): the resolved
/// title, the rename pin, the pin, the fresh cwd readlink, the
/// spawn truth's program word, and the spawn facts (the profile id,
/// the `--cmd` ephemeral flag).
pub(super) type SessionRow<'a> = (
    &'a str,
    Option<&'a str>,
    bool,
    Option<std::path::PathBuf>,
    String,
    Option<&'a str>,
    bool,
    Option<&'a dropterm::core::tabs::TabLabel>,
);

pub(super) fn session_shape(tabs: &tab_bar::TabList) -> SessionShape {
    (
        tabs.records()
            .iter()
            .map(|tab| {
                (
                    tab.id,
                    tab.pinned,
                    tab.title_override.clone(),
                    tab.cwd.clone(),
                    tab.profile.clone(),
                    tab.label.clone(),
                )
            })
            .collect(),
        tabs.active_index(),
    )
}

/// Whether a `notify` event from the config or themes directory can
/// represent a real on-disk change. `notify`'s Linux inotify backend
/// reports opens and read-closes as `EventKind::Access`, so forwarding
/// every event feeds `apply_config_reload`'s own reads back into the
/// channel.
pub(super) fn is_config_change_event(event: &notify::Result<notify::Event>) -> bool {
    match event {
        Ok(event) => {
            event.need_rescan()
                || matches!(
                    event.kind,
                    notify::EventKind::Create(_)
                        | notify::EventKind::Modify(_)
                        | notify::EventKind::Remove(_)
                        | notify::EventKind::Any
                )
        }
        Err(_) => false,
    }
}

impl Shell {
    /// The followers of a swapped-in config (the served placement's
    /// `Edge`/`HAlign` on the bus, the context menu's rows, and the
    /// scope map a profile edit may have changed): one call after
    /// `apply_config_reload` lands the config.
    pub(super) fn after_config_swap(&mut self) {
        self.publish_placement();
        self.note_menu_rows();
        // A profile edit holds from the next dispatch: the swap is
        // the moment the live profiles change, so the map crosses
        // here instead of waiting for the tick.
        self.sync_tab_scopes();
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn drain_config_changes(&mut self, actions: &mut Vec<Action>) {
        self.drain_config_changes_at(
            &dropterm::core::config::store::store_dir(),
            Instant::now(),
            actions,
        );
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn drain_config_changes_at(
        &mut self,
        dir: &std::path::Path,
        now: Instant,
        actions: &mut Vec<Action>,
    ) {
        while self.config_changes.try_recv().is_ok() {
            self.config_reload_pending = true;
        }
        if !self.config_reload_pending {
            return;
        }
        if let Some(quiet_until) = self.config_quiet_until
            && now < quiet_until
        {
            // Defer instead of discarding so edits arriving during the
            // cooldown reload once it expires.
            return;
        }
        self.config_reload_pending = false;
        self.config_quiet_until = None;
        self.apply_config_reload(dir, actions);
    }

    /// The reload half of the config echo: re-read the store at
    /// `dir`, stage what the new snapshot changes, and reshape when
    /// the decision inputs moved. The dir is a parameter so a pin can
    /// aim the reload at a scratch store, never the real one.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn apply_config_reload(&mut self, dir: &std::path::Path, actions: &mut Vec<Action>) {
        let config = DropTermConfig::reload_from(dir, &self.config);
        // A profile edit arms the appearance pass: the profiles
        // section compares before the swap lands the new one, because
        // a profile's scheme, family, or opacity rides none of the
        // global keys the stages below compare.
        let profiles_changed = config.profiles_section() != self.config.profiles_section();
        // The summon key's live re-registration: an edited `hotkey`
        // unregisters the standing chord and registers the new one
        // before the echo's other stages run. A refusal (the key
        // taken, a parse miss) surfaces in the drawer's field; the
        // CLI verbs keep working regardless.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            let spec = config.hotkey.clone();
            self.follow_hotkey(&spec);
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        self.apply_login_entry_change(&config);
        // The strip's placement, border, and title mode read the
        // live config at render/sync time, so the echo lands the
        // snapshot the next frame reads.
        let binds_changed = config.custom_key_binds != self.config.custom_key_binds;
        self.config.clone_from(&config);
        self.after_config_swap();
        // The rails' widths follow the file on the echo, each
        // deferring to an armed drag on its rail: the settle's write
        // outranks the file, and the next echo carries a deferred
        // edit.
        self.sync_rail_widths();
        self.settings.config_epoch += 1;
        // The key map is the fleet's to take on the tick, staged
        // here because this reload has no context.
        self.pending_binds |= binds_changed;
        // The config echo reloads the completions table on a
        // background thread, so an edited `completions.toml` or the
        // extended toggle's flip applies live at the pane pass below
        // (the libcosmic echo's own re-arm).
        self.specs.arm_reload(&config);
        // Every echo re-reads the themes dir (the themes watch and
        // the config watch share this channel), so a dropped,
        // edited, or deleted scheme file is current before the theme
        // stage compares (and a deleted worn scheme's GitHub-pair
        // fallback re-themes through the colors arm of the
        // identity).
        self.user_schemes = dropterm::core::theme_files::load_dir(&dir.join("themes"));
        self.stage_appearance_edits(&config, profiles_changed);
        let new_inputs = SurfaceInputs::from_config(&config);
        let old_geometry = self.inputs.geometry;
        let old_zone = ExclusiveZone::from_panel_respect(self.inputs.respect_panel);
        let new_zone = ExclusiveZone::from_panel_respect(new_inputs.respect_panel);
        // The stay-open flip's live half: both resolutions pair over
        // the OLD keyboard mode on purpose, so `keyboard_mode` itself
        // stays a next-show key and only the `hide_on_focus_loss`
        // flip's hold change (exclusive -> OnDemand, the hostage rule)
        // lands here.
        let old_hold = KeyboardHold::from(shown_keyboard_mode(
            self.inputs.keyboard_mode,
            self.inputs.hide_on_focus_loss,
        ));
        let new_hold = KeyboardHold::from(shown_keyboard_mode(
            self.inputs.keyboard_mode,
            new_inputs.hide_on_focus_loss,
        ));
        let geometry_changed = old_geometry != new_inputs.geometry;
        let zone_changed = old_zone != new_zone;
        let hold_changed = old_hold != new_hold;
        let drag_armed = self.machine.drag.is_some();
        // The plain-mode patch below is the Linux strategy's — the
        // only mutation — so mac's arm leaves the rebinding plain.
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut new_inputs = new_inputs;
        // The plain strategy's slide-less patch, re-applied (the
        // constructor's own comment): `from_config` reads the user's
        // toggle back in, and it stays moot in this mode.
        #[cfg(target_os = "linux")]
        if self.mode.is_window_mode() {
            new_inputs.slide_animation_enabled = false;
        }
        let mut intents =
            self.machine
                .decide_reshape(old_geometry, new_inputs.geometry, drag_armed);
        intents.extend(self.machine.decide_rezone(old_zone, new_zone, drag_armed));
        intents.extend(self.machine.decide_rehold(old_hold, new_hold, drag_armed));
        // The in-memory inputs land on every path — the surface
        // decisions read them hereafter: a deferred reshape, rezone,
        // or re-hold (drag armed, slide animating) applies on the next
        // show, and the next-show keys (`layer`, `keyboard_mode`)
        // reach their next decision fresh. Skipping this update froze
        // the old values until a geometry edit or a restart — a
        // `respect_panel` flip never reached the show at all.
        self.inputs = new_inputs;
        if intents.is_empty() {
            // Nothing the surface decisions read (or a drag or slide
            // deferred the apply): absorb the rest of the burst
            // quietly — a pending theme (a scheme-only edit) still
            // rides the tick's apply.
            if !geometry_changed && !zone_changed && !hold_changed {
                self.config_quiet_until = Some(Instant::now() + Duration::from_millis(300));
            }
            return;
        }
        println!(
            "dropterm: config changed -> reshape decision: {} intent(s) \
             (geometry {}%/{}% {:?} {:?} -> {}%/{}% {:?} {:?}{})",
            intents.len(),
            old_geometry.height_percent,
            old_geometry.width_percent,
            old_geometry.h_align,
            old_geometry.edge,
            self.inputs.geometry.height_percent,
            self.inputs.geometry.width_percent,
            self.inputs.geometry.h_align,
            self.inputs.geometry.edge,
            if zone_changed {
                format!(", panel-respect {old_zone:?} -> {new_zone:?}")
            } else {
                String::new()
            },
        );
        self.execute_into(intents, actions);
    }

    /// The login entry follows the setting on the echo: a change
    /// applies at once over the binary's own path and logs the
    /// outcome; the seed makes a boot write nothing.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    pub(super) fn apply_login_entry_change(&mut self, config: &DropTermConfig) {
        sync_login_entry(
            &mut self.start_at_login_applied,
            config.start_at_login,
            write_login_entry,
        );
    }

    /// A press on the login entry's switch lands on the entry at once
    /// so it does not wait for the file watcher or depend on watcher
    /// availability.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    pub(super) fn follow_login_entry(&mut self, on: bool) {
        sync_login_entry(&mut self.start_at_login_applied, on, write_login_entry);
    }

    /// Re-register the summon hotkey when `spec` differs from the
    /// standing registration, shared by Settings commits and config
    /// echoes.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(super) fn follow_hotkey(&mut self, spec: &str) {
        self.reregister_hotkey(spec);
    }

    /// The tick's session save point: the fleet's structural shape
    /// against the last written baseline detects every save trigger
    /// (opens, closes, reorders, renames, pins, switches, cwd moves),
    /// and the debounce coalesces bursts into at most one write per
    /// interval (core's own [`SessionSave`] machine, the tick the
    /// wake the libcosmic sleep task is). The toggle gates the whole
    /// path: disabled, nothing marks and a pending window's write
    /// stops, the file on disk waiting untouched.
    pub(super) fn pump_session_save(&mut self, cx: &mut Context<Self>) {
        let shape = session_shape(&self.tabs);
        let enabled = self.config.session_persistence_enabled;
        if let Some((generation, due_at)) = self.session_due
            && Instant::now() >= due_at
        {
            self.session_due = None;
            if self.session_save.due_writes(generation, enabled) {
                self.write_session(cx);
                self.session_written = Some(shape.clone());
            }
        }
        if self.session_written.as_ref() != Some(&shape)
            && let Some(generation) = self.session_save.mark_gated(enabled)
        {
            self.session_due = Some((
                generation,
                Instant::now() + dropterm::core::session::SESSION_WRITE_INTERVAL,
            ));
        }
    }

    /// Captures the live fleet and writes the session file
    /// atomically (the libcosmic `write_session` port): the cwd
    /// readlinks happen here, at write time rather than schedule
    /// time, so saved cwds are as fresh as the debounce allows and
    /// `capture` staleness-filters each one. A failed write logs and
    /// leaves the old file in place: the next dirty window retries.
    pub(super) fn write_session(&self, cx: &Context<Self>) {
        // Collected first (the libcosmic shape): the snapshots
        // borrow these locals, and capture's staleness filter reads
        // them whole.
        let collected: Vec<SessionRow<'_>> = self
            .tabs
            .records()
            .iter()
            .filter_map(|tab| {
                let pane = self.panes.get(&tab.id)?;
                let pane = pane.read(cx);
                Some((
                    tab.title.as_str(),
                    tab.title_override.as_deref(),
                    tab.pinned,
                    pane.working_directory(),
                    pane.spawn_program().to_string(),
                    tab.profile.as_deref(),
                    tab.ephemeral,
                    tab.label.as_ref(),
                ))
            })
            .collect();
        let snapshots: Vec<dropterm::core::session::TabSnapshot<'_>> = collected
            .iter()
            .map(
                |(title, title_override, pinned, cwd, shell, profile, ephemeral, label)| {
                    dropterm::core::session::TabSnapshot {
                        title,
                        title_override: *title_override,
                        shell,
                        cwd: cwd.as_deref(),
                        // The spawn facts: the profile id the tab
                        // launched under (never on a plain or degraded
                        // arm) and the `--cmd` ephemeral flag, the one
                        // fact the session saves and the other it
                        // never does.
                        profile: *profile,
                        ephemeral: *ephemeral,
                        pinned: *pinned,
                        label: *label,
                    }
                },
            )
            .collect();
        let state = dropterm::core::session::capture(&snapshots, self.tabs.active_index());
        println!(
            "dropterm: session write ({} tab(s), active {}) -> {}",
            state.tabs.len(),
            self.tabs.active_index(),
            dropterm::core::session::state_file_path().display()
        );
        if let Err(err) = dropterm::core::session::save_atomic(
            &dropterm::core::session::state_file_path(),
            &state,
        ) {
            println!("dropterm: failed to write session file: {err}");
        }
    }
}

/// The entry's one write, over this binary's own path: the login
/// entry runs the program that is running now.
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn write_login_entry(on: bool) -> Result<(), String> {
    std::env::current_exe()
        .map_err(|err| format!("the login entry skipped, the binary's path unreadable: {err}"))
        .and_then(|exe| crate::start_at_login::set_start_at_login(on, &exe))
}

/// The login entry's whole rule (windows-hotkey P57, mac-login) apart
/// from the store it drives: `applied` is the entry's standing answer
/// and `desired` the setting's. Equal, nothing happens — the seed
/// makes a boot, and a reload that changed nothing, write nothing.
/// Apart, `apply` runs with the desired word, and `applied` moves only
/// on success: a failed write leaves the answer standing, so the next
/// echo finds the two apart again and retries.
#[cfg(any(target_os = "windows", target_os = "macos", test))]
fn sync_login_entry(
    applied: &mut bool,
    desired: bool,
    apply: impl FnOnce(bool) -> Result<(), String>,
) {
    if *applied == desired {
        return;
    }
    match apply(desired) {
        Ok(()) => {
            println!(
                "dropterm: login entry {}",
                if desired { "on" } else { "off" }
            );
            *applied = desired;
        }
        Err(reason) => eprintln!("dropterm: {reason}"),
    }
}

/// The summon hotkey's registration state machine apart from the OS
/// registrar: equal to the standing chord does nothing; otherwise
/// `apply` runs, `state` records the verdict, and `applied` tracks
/// only a live registration (`None` on refusal because the registrar
/// releases any previous chord before attempting the new one, so
/// reverting to the earlier chord re-registers it).
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(super) fn sync_hotkey(
    applied: &mut Option<String>,
    state: &mut dropterm::core::hotkey::RegistrationState,
    desired: &str,
    apply: impl FnOnce(&str) -> Result<(), String>,
) {
    if applied.as_deref() == Some(desired) {
        return;
    }
    let outcome = apply(desired);
    *state = dropterm::core::hotkey::registration_state(desired, &outcome);
    match outcome {
        Ok(()) => {
            *applied = Some(desired.to_string());
            println!("dropterm: summon hotkey registered: {desired}");
        }
        Err(reason) => {
            *applied = None;
            println!("dropterm: summon hotkey refused ({desired}): {reason}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_config_change_event, sync_hotkey, sync_login_entry};
    use dropterm::core::hotkey::RegistrationState;
    use notify::event::{
        AccessKind, AccessMode, CreateKind, DataChange, Flag, ModifyKind, RemoveKind,
    };
    use std::cell::{Cell, RefCell};

    /// The seed rule: with the entry's answer equal to the setting — a
    /// boot, or a reload that changed nothing — the store is never
    /// reached.
    #[test]
    fn an_equal_answer_writes_nothing() {
        for standing in [false, true] {
            let mut applied = standing;
            sync_login_entry(&mut applied, standing, |_| panic!("an equal answer writes"));
            assert_eq!(applied, standing);
        }
    }

    /// A flip reaches the store with the setting's own word, and a
    /// success moves the answer with it, both ways.
    #[test]
    fn a_flip_writes_the_desired_word_and_the_answer_follows() {
        for (standing, desired) in [(false, true), (true, false)] {
            let mut applied = standing;
            let word = Cell::new(standing);
            sync_login_entry(&mut applied, desired, |on| {
                word.set(on);
                Ok(())
            });
            assert_eq!(word.get(), desired, "the store takes the setting's word");
            assert_eq!(applied, desired, "the answer follows a success");
        }
    }

    /// A failed write leaves the answer where it was, so the next echo
    /// finds the two apart and tries again: a "remove" that failed once
    /// is not forgotten while the entry still stands.
    #[test]
    fn a_failed_write_keeps_the_answer_apart_so_the_next_echo_retries() {
        let mut applied = true;
        let attempts = Cell::new(0);
        sync_login_entry(&mut applied, false, |_| {
            attempts.set(attempts.get() + 1);
            Err("the login entry would not remove: read-only".to_string())
        });
        assert!(applied, "the answer stands after a failure");

        sync_login_entry(&mut applied, false, |_| {
            attempts.set(attempts.get() + 1);
            Ok(())
        });
        assert_eq!(attempts.get(), 2, "the next echo wrote again");
        assert!(!applied, "and the answer followed the success");
    }

    #[test]
    fn config_watcher_filter_accepts_content_changes_and_drops_reads() {
        for kind in [
            notify::EventKind::Create(CreateKind::File),
            notify::EventKind::Modify(ModifyKind::Data(DataChange::Content)),
            notify::EventKind::Remove(RemoveKind::File),
            notify::EventKind::Any,
        ] {
            let event = Ok(notify::Event::new(kind));
            assert!(
                is_config_change_event(&event),
                "expected {kind:?} to trigger a reload"
            );
        }
        let rescan = Ok(notify::Event::new(notify::EventKind::Other).set_flag(Flag::Rescan));
        assert!(
            is_config_change_event(&rescan),
            "queue-overflow rescan must trigger a reload"
        );
        for kind in [
            notify::EventKind::Access(AccessKind::Open(AccessMode::Any)),
            notify::EventKind::Access(AccessKind::Close(AccessMode::Read)),
            notify::EventKind::Access(AccessKind::Close(AccessMode::Write)),
            notify::EventKind::Other,
        ] {
            let event = Ok(notify::Event::new(kind));
            assert!(
                !is_config_change_event(&event),
                "expected {kind:?} not to trigger a reload"
            );
        }
        let err: notify::Result<notify::Event> = Err(notify::Error::generic("watcher error"));
        assert!(!is_config_change_event(&err));
    }

    #[test]
    fn sync_hotkey_skips_matching_spec_and_applies_rapid_changes() {
        let mut applied = Some("Alt+Space".to_string());
        let mut state = RegistrationState::Registered("Alt+Space".to_string());
        let seen = RefCell::new(Vec::<String>::new());

        // Echo matching the standing chord is a no-op.
        sync_hotkey(&mut applied, &mut state, "Alt+Space", |_| {
            panic!("matching hotkey should not re-register")
        });
        assert_eq!(applied.as_deref(), Some("Alt+Space"));

        // Two consecutive edits both apply in order.
        for next in ["Ctrl+Shift+F12", "Ctrl+Shift+F11"] {
            sync_hotkey(&mut applied, &mut state, next, |spec| {
                seen.borrow_mut().push(spec.to_string());
                Ok(())
            });
            assert_eq!(applied.as_deref(), Some(next));
            assert_eq!(state, RegistrationState::Registered(next.to_string()));
        }
        assert_eq!(*seen.borrow(), vec!["Ctrl+Shift+F12", "Ctrl+Shift+F11"]);
    }

    #[test]
    fn sync_hotkey_clears_applied_on_refusal_so_revert_and_retry_both_register() {
        let mut applied = Some("Alt+Space".to_string());
        let mut state = RegistrationState::Registered("Alt+Space".to_string());

        sync_hotkey(&mut applied, &mut state, "Ctrl+Shift+F12", |_| {
            Err("already taken".to_string())
        });
        assert_eq!(applied, None, "refusal clears the standing registration");
        assert_eq!(
            state,
            RegistrationState::Refused("Ctrl+Shift+F12".to_string(), "already taken".to_string())
        );

        // Reverting back to the earlier chord must re-register it, because
        // the refused attempt already unregistered it from the OS.
        let calls = Cell::new(0);
        sync_hotkey(&mut applied, &mut state, "Alt+Space", |_| {
            calls.set(calls.get() + 1);
            Ok(())
        });
        assert_eq!(calls.get(), 1, "reverted chord re-registered");
        assert_eq!(applied.as_deref(), Some("Alt+Space"));
        assert_eq!(
            state,
            RegistrationState::Registered("Alt+Space".to_string())
        );
    }
}
