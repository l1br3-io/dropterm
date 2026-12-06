// SPDX-License-Identifier: GPL-3.0-only

//! the standing pages: the onboarding wizard, its extension page, the About card

use std::sync::Arc;

use super::{Action, App, Context, Entity, Shell, Window, shell_extension};

use dropterm::core::config::InputMode;
use dropterm::core::transport::Verdict;
use gpui::div;
use gpui::prelude::*;
/// Which consultation a look serves (onboarding-extension R6, R7): a
/// cold boot's, or the replay one a "Run setup again" open starts. The
/// purpose rides the look's answer back, because it decides where the
/// answer may land: only a boot look opens a wizard by itself, and
/// only a replay look skips the asked key's short-circuit (PE1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LookPurpose {
    /// The cold boot's consultation.
    Boot,
    /// The one a replay open starts; its offer only joins.
    Replay,
}

/// The extension page's two calls out of the process (onboarding-
/// extension), as closures so the test platform can stand in for the
/// GNOME Shell (gnome-extension F9). A fresh shell holds the real ones.
#[derive(Clone)]
pub(crate) struct ShellExtensionSeams {
    /// Asks the GNOME Shell about the extension. It blocks until the
    /// Shell answers or the deadline passes, so it runs on a thread of
    /// its own and never on the render loop.
    pub(super) look: Arc<dyn Fn() -> (shell_extension::Seen, Option<bool>) + Send + Sync>,
    /// Switches the extension on, by uuid. It answers at once: the real
    /// one makes its call on a thread of its own and logs what the
    /// Shell said.
    pub(super) switch_on: Arc<dyn Fn(&'static str) + Send + Sync>,
}

impl Default for ShellExtensionSeams {
    fn default() -> Self {
        Self {
            look: Arc::new(shell_extension::look_blocking),
            switch_on: Arc::new(|uuid| {
                std::thread::spawn(move || match shell_extension::enable_blocking(uuid) {
                    shell_extension::Switched::On => {
                        println!("dropterm: shell extension switched on ({uuid})");
                    }
                    shell_extension::Switched::Refused => eprintln!(
                        "dropterm: the Shell did not switch the extension on: it does not know \
                         {uuid} yet, which a login after the install changes"
                    ),
                    shell_extension::Switched::Unanswered(why) => eprintln!(
                        "dropterm: could not ask the Shell to switch the extension on: {why}"
                    ),
                });
            }),
        }
    }
}

/// The wizard as the shell holds it while one stands (onboarding-popup
/// spec, the seat's state rule): the view, and its keyboard handle,
/// read once at the record. The close runs inside the view's own
/// update (the view reports `Request::Close` from its press handlers),
/// where a read of the view would panic, so the close's repair takes
/// the handle from here and never from the view.
#[cfg(target_os = "linux")]
pub(crate) struct StandingWizard {
    /// The wizard's view.
    view: Entity<crate::onboarding::WizardView>,
    /// The wizard's own keyboard handle (POP4), the one the top-popup
    /// rules answer while it shows.
    pub(super) focus: gpui::FocusHandle,
}

/// The cold-boot wizard consultation (onboarding-wizard spec; the
/// summon-onboarding check walked into at 2026-11-23's settings-window
/// handoff): the check reads the shell and the open runs at App level
/// — never inside a shell update, because `open_onboarding` reads the
/// shell's snapshot itself, and a read while the shell is being
/// updated panics. The fresh-dev-config boot hit exactly that: the
/// summon page owed, and the old inline `shell.update` call site
/// panicked the launch before the first frame. The model decides
/// (`core::onboarding::landing`): a page owed opens the wizard on it,
/// nothing owed opens nothing.
#[cfg(target_os = "linux")]
pub(super) fn maybe_open_onboarding_at_boot(cx: &mut App, shell: &Entity<Shell>) {
    let facts = shell.read(cx).onboarding_facts();
    if dropterm::core::onboarding::landing(&facts).is_some() {
        crate::onboarding::open_onboarding(cx, shell, crate::onboarding::Origin::FirstRun);
    }
}

/// A consultation about the wizard's GNOME Shell extension page
/// (onboarding-extension; the old ask's gate on the summon page is
/// gone, R3). The two cheap facts are read off the shell first: a
/// consultation they settle ends here, with no thread and no window.
/// Otherwise the look at the Shell runs on a thread of its own, in the
/// `system_mode` watch's shape, and the caller never waits on it: the
/// thread hands its decision to the tick, which applies it.
#[cfg(target_os = "linux")]
pub(crate) fn start_shell_extension_look(
    cx: &mut App,
    shell: &Entity<Shell>,
    purpose: LookPurpose,
) {
    if let Some(look) = shell.update(cx, |shell, _| shell.shell_extension_look_to_run(purpose)) {
        std::thread::spawn(look);
    }
}

/// A decision about the page in one line: the table's own words for a
/// retire or a skip, and one of this module's for the offer itself
/// (PE4).
pub(super) fn shell_extension_line(decision: shell_extension::Decision) -> &'static str {
    match decision {
        shell_extension::Decision::Offer => "the extension is off; offering the setup page",
        shell_extension::Decision::Retire(line) | shell_extension::Decision::Skip(line) => line,
    }
}

impl Shell {
    /// The two facts a cold boot already holds about the page, as
    /// `(verdict, asked)`.
    #[cfg(target_os = "linux")]
    pub(super) fn shell_extension_facts(&self) -> (Verdict, bool) {
        (self.mode, self.config.gnome_extension_asked)
    }

    /// The wizard's facts, one pair per page (onboarding-wizard spec;
    /// the suggestions page's pair from onboarding-autocomplete; the
    /// plugins page's flag from onboarding-plugins): what a COSMIC
    /// binding summons, what the Shell said, the global `input_mode`,
    /// and the four settled flags.
    #[cfg(target_os = "linux")]
    pub(crate) fn onboarding_facts(&self) -> dropterm::core::onboarding::Facts {
        dropterm::core::onboarding::Facts {
            // Never false on Linux: the Windows arm of this fact
            // lives where `mode` lives (windows-boot P47 — the Linux
            // fn cannot see a Windows verdict).
            summon_askable: !matches!(self.mode, Verdict::Windows),
            #[cfg(target_os = "linux")]
            summon_bound: !self.settings.summon.display.is_empty(),
            // No summon key exists off Linux (windows-build, W8): the
            // wizard is never owed the summon page there.
            #[cfg(not(target_os = "linux"))]
            summon_bound: false,
            summon_settled: self.config.onboarding_dismissed,
            // R2: the page is askable only on a look's word in this
            // process, never on the flag — the drain records that word.
            extension_askable: self.extension_askable,
            extension_settled: self.config.gnome_extension_asked,
            // onboarding-autocomplete R5: the global mode read
            // shell-side; a profile's own pick is the profile's.
            suggestions_on: self.config.input_mode == InputMode::Rich,
            suggestions_settled: self.config.onboarding_autocomplete_settled,
            // onboarding-plugins R2, R4 (2026-12-01): the flag alone
            // decides the page, read shell-side so the model stays pure.
            plugins_settled: self.config.onboarding_plugins_settled,
            // windows-hotkey P58: the settled flag read shell-side.
            start_at_login_settled: self.config.onboarding_start_at_login_settled,
            // The platform's word (the spec's Amendments, 4): the
            // page is owed where the entry can exist and nowhere
            // else.
            #[cfg(target_os = "windows")]
            start_at_login_askable: true,
            #[cfg(not(target_os = "windows"))]
            start_at_login_askable: false,
        }
    }

    /// Arms the wizard's extension page (onboarding-extension) and
    /// answers with the whole body of the look's thread, when this
    /// purpose needs one. A second look replaces the receiver, so an
    /// answer still in flight decides nothing.
    #[cfg(target_os = "linux")]
    pub(super) fn shell_extension_look_to_run(
        &mut self,
        purpose: LookPurpose,
    ) -> Option<impl FnOnce() + Send + use<>> {
        let (mode, flag) = self.shell_extension_facts();
        // PE1: a replay look reads the key as unset — "Run setup
        // again" must offer the page after a Skip — so both the cheap
        // facts and the table consult without it. The verdict arms
        // still settle a replay.
        let asked = match purpose {
            LookPurpose::Boot => flag,
            LookPurpose::Replay => false,
        };
        if let Some(decided) = shell_extension::settled_without_the_shell(mode, asked) {
            println!(
                "dropterm: shell extension ask settled without the Shell: {}",
                shell_extension_line(decided)
            );
            return None;
        }
        let (answered, decisions) = std::sync::mpsc::channel();
        self.extension_page_decisions = decisions;
        let look = Arc::clone(&self.extension_page.look);
        Some(move || {
            let (seen, version_matches) = look();
            let decided = shell_extension::extension_decision(mode, asked, seen, version_matches);
            let _ = answered.send((purpose, decided));
        })
    }

    /// The wizard page's **Turn on** (onboarding-extension R4): the
    /// same call out of the process, one line over the seam. The seam
    /// makes its call on a thread of its own and logs what the Shell
    /// said; the page never waits on the Shell.
    pub(crate) fn switch_extension_on(&self) {
        (self.extension_page.switch_on)(shell_extension::uuid());
    }

    /// The standing wizard's view, if one does (PE2): the door an
    /// offer knocks on.
    #[cfg(target_os = "linux")]
    pub(crate) fn wizard_view(&self) -> Option<Entity<crate::onboarding::WizardView>> {
        self.wizard.as_ref().map(|wizard| wizard.view.clone())
    }

    /// Records the wizard now standing (PE2) and asks for the frame
    /// that mounts it: the render lays the popup over the terminal
    /// (onboarding-popup spec, R1). The keyboard handle is read here,
    /// at App level, where nothing leases the view. The close clears
    /// the record; this sets it.
    #[cfg(target_os = "linux")]
    pub(crate) fn record_wizard(
        &mut self,
        view: Entity<crate::onboarding::WizardView>,
        cx: &mut Context<Self>,
    ) {
        let focus = view.read(cx).focus_handle();
        self.wizard = Some(StandingWizard { view, focus });
        // A close's repair slot dies with the reopen, the Settings
        // reopen's rule: the popup's own claim holds the keyboard now.
        self.wizard_focus_repair = None;
        cx.notify();
    }

    /// Every wizard close's landing (onboarding-popup spec, R3): the
    /// header's close, Escape with no capture armed, the footer's
    /// Close, Finish, and a second opener's replacement, each through
    /// the view's one `Request::Close`. The wizard leaves and the
    /// page stays owed: nothing is written, nothing is hidden, and
    /// nothing is sent. The repair slot (keyboard rule 3) returns the
    /// keyboard to the popup beneath, Settings when it is showing,
    /// else the active pane; the handle outlives the view, so the
    /// pane's claim would never fire on its own.
    #[cfg(target_os = "linux")]
    pub(crate) fn close_wizard(&mut self, cx: &mut Context<Self>) {
        let Some(wizard) = self.wizard.take() else {
            return;
        };
        self.wizard_focus_repair = Some(wizard.focus);
        println!(
            "dropterm: setup wizard closed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// The card's open (about-popup spec, R1, PAB1): the view entity
    /// built with a close report that lands here. No window exists —
    /// the render mounts the card, the top popup of the seat.
    pub(crate) fn open_about(&mut self, cx: &mut Context<Self>) {
        if self.about.is_some() {
            return;
        }
        let shell = cx.entity();
        let about = cx.new(|cx| {
            crate::tray::AboutView::new(
                std::rc::Rc::new(move |_window: &mut Window, cx: &mut App| {
                    shell.update(cx, Shell::close_about);
                }),
                cx,
            )
        });
        self.about_focus = Some(about.read(cx).focus.clone());
        self.about = Some(about);
        // A close's repair slot dies with the reopen, the Settings
        // reopen's rule: the popup's own claim holds the keyboard now.
        self.about_focus_repair = None;
        cx.notify();
    }

    /// Every card close's landing (about-popup spec, R2): the header's
    /// close, Escape, and a scrim press, each through the view's one
    /// report. The card leaves and nothing is written, hidden, or sent.
    /// The repair slot (keyboard rule 3) returns the keyboard to the
    /// popup beneath — the wizard's, Settings when it is showing, else
    /// the active pane — on the close's own frame, the wizard close's
    /// rule. The close focuses nothing itself: on the scrim route a
    /// focus applied here did not hold, and the departed handle kept
    /// the keyboard until the slot moved it.
    pub(super) fn close_about(&mut self, cx: &mut Context<Self>) {
        if self.about.take().is_none() {
            return;
        }
        self.about_focus_repair = self.about_focus.take();
        println!(
            "dropterm: about card closed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    #[cfg(target_os = "linux")]
    pub(super) fn drain_extension_page_decisions(&mut self, actions: &mut Vec<Action>) {
        let decisions: Vec<_> = self.extension_page_decisions.try_iter().collect();
        for (purpose, decision) in decisions {
            println!(
                "dropterm: shell extension ask: {}",
                shell_extension_line(decision)
            );
            match decision {
                shell_extension::Decision::Offer => {
                    // The Shell's word, recorded for the model's facts
                    // (R2): the page is askable in this process.
                    self.extension_askable = true;
                    match (purpose, self.wizard.is_some()) {
                        // The page joins the standing wizard (R6); a
                        // boot look with none standing opens the wizard
                        // on the page (it is owed by construction).
                        (_, true) | (LookPurpose::Boot, false) => {
                            actions.push(Action::OfferExtensionPage);
                        }
                        // A replay look with none standing: a closed
                        // wizard does not reopen (assumption 2).
                        (LookPurpose::Replay, false) => {}
                    }
                }
                shell_extension::Decision::Retire(_) => self.settle_shell_extension_page(),
                shell_extension::Decision::Skip(_) => {}
            }
        }
    }

    /// Retires the question by writing the key.
    pub(super) fn settle_shell_extension_page(&mut self) {
        // The shell's own copy flips at once, so nothing in this run
        // consults the Shell about the question a second time; the
        // file echo later confirms it from disk.
        self.config.gnome_extension_asked = true;
        self.write_settings(&dropterm::core::settings::PlannedWrite::GnomeExtensionAsked(true));
    }

    /// Composes the standing wizard over the band and the Settings
    /// layer (onboarding-popup spec, R1, R5): the band beneath,
    /// Settings over it, the wizard above both whole, a sibling of
    /// the terminal's column and never inside the pane's div, so no
    /// key bubbles into the pane or into Settings. The render applies
    /// it before the slide, like the Settings layer.
    #[cfg(target_os = "linux")]
    pub(super) fn wizard_layer(&self, band: impl IntoElement) -> gpui::AnyElement {
        let Some(wizard) = self.wizard.as_ref() else {
            return band.into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(band.into_any_element())
            .child(wizard.view.clone())
            .into_any_element()
    }

    /// Composes the About card over the band and every popup beneath
    /// it (about-popup spec, R1, R5): the seat's second card — the
    /// band beneath, Settings and the wizard above that, the card
    /// above them whole, a sibling of the terminal's column and never
    /// inside the pane's div. The render applies it before the slide,
    /// like the layers beneath it.
    pub(super) fn about_layer(&self, band: impl IntoElement) -> gpui::AnyElement {
        let Some(about) = self.about.as_ref() else {
            return band.into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(band.into_any_element())
            .child(about.clone())
            .into_any_element()
    }
}
