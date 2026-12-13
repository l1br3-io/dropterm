// SPDX-License-Identifier: GPL-3.0-only

//! the standing pages: the onboarding wizard, its extension page, the About card

use std::sync::Arc;

#[cfg(target_os = "linux")]
use super::Action;
use super::{App, Context, Entity, Shell, Window, shell_extension};

use dropterm::core::config::{DropTermConfig, InputMode};
#[cfg(target_os = "linux")]
use dropterm::core::transport::Verdict;
use gpui::div;
use gpui::prelude::*;
/// Which consultation a look serves: a cold boot's, or the replay
/// one a "Run setup again" open starts. The purpose rides the
/// look's answer back, because it decides where the answer may
/// land: only a boot look opens a wizard by itself, and only a
/// replay look skips the asked key's short-circuit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LookPurpose {
    Boot,
    /// The one a replay open starts; its offer only joins.
    Replay,
}

/// The extension page's two calls out of the process, as closures
/// so the test platform can stand in for the GNOME Shell. A fresh
/// shell holds the real ones.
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

/// The wizard as the shell holds it while one stands: the view,
/// and its keyboard handle, read once at the record. The close
/// runs inside the view's own update (the view reports
/// `Request::Close` from its press handlers), where a read of the
/// view would panic, so the close's repair takes the handle from
/// here and never from the view.
pub(crate) struct StandingWizard {
    /// The wizard's view.
    view: Entity<crate::onboarding::WizardView>,
    /// The wizard's own keyboard handle, the one the top-popup
    /// rules answer while it shows.
    pub(super) focus: gpui::FocusHandle,
}

/// The cold-boot wizard consultation: the check reads the shell
/// and the open runs at App level, never inside a shell update,
/// because `open_onboarding` reads the shell's snapshot itself and
/// a read while the shell is being updated panics (a fresh-dev-
/// config boot once panicked the launch on exactly that, before
/// the first frame). The model decides (`core::onboarding::landing`):
/// a page owed opens the wizard on it, nothing owed opens nothing.
pub(super) fn maybe_open_onboarding_at_boot(cx: &mut App, shell: &Entity<Shell>) {
    let facts = shell.read(cx).onboarding_facts();
    if dropterm::core::onboarding::landing(&facts).is_some() {
        crate::onboarding::open_onboarding(cx, shell, crate::onboarding::Origin::FirstRun);
    }
}

/// A consultation about the wizard's GNOME Shell extension page
/// (the old ask's gate on the summon page is gone). The two cheap
/// facts are read off the shell first: a consultation they settle
/// ends here, with no thread and no window. Otherwise the look at
/// the Shell runs on a thread of its own, in the `system_mode`
/// watch's shape, and the caller never waits on it: the thread
/// hands its decision to the tick, which applies it.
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

/// A decision about the page in one line: the table's own words
/// for a retire or a skip, and one of this module's for the offer
/// itself.
pub(super) fn shell_extension_line(decision: shell_extension::Decision) -> &'static str {
    match decision {
        shell_extension::Decision::Offer => "the extension is off; offering the setup page",
        shell_extension::Decision::Retire(line) | shell_extension::Decision::Skip(line) => line,
    }
}

/// Which desktop a build runs on, as far as the wizard's facts care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
    Linux,
    Macos,
    Windows,
    /// Any other target: neither road's page is askable there.
    Other,
}

impl Platform {
    /// The platform this build runs on.
    pub(crate) const THIS: Self = if cfg!(target_os = "linux") {
        Self::Linux
    } else if cfg!(target_os = "macos") {
        Self::Macos
    } else if cfg!(target_os = "windows") {
        Self::Windows
    } else {
        Self::Other
    };
}

/// The wizard's facts over the platform's word, the config's flags,
/// and the shell's two live words (`summon_bound`,
/// `extension_askable`), which only a Linux session has. Pure, so
/// every platform's answer pins on a Linux host.
pub(super) fn onboarding_facts_for(
    platform: Platform,
    config: &DropTermConfig,
    summon_bound: bool,
    extension_askable: bool,
) -> dropterm::core::onboarding::Facts {
    let linux = platform == Platform::Linux;
    dropterm::core::onboarding::Facts {
        // The platform's word, never the session verdict's: a mac
        // boots under an inert layer-shell verdict, and no summon key
        // exists off Linux, so the wizard is never owed the summon
        // page there.
        summon_askable: linux,
        summon_bound: linux && summon_bound,
        summon_settled: config.onboarding_dismissed,
        // The page is askable only on a look's word in this
        // process, never on the flag: the drain records that
        // word, and only a Linux session runs a look.
        extension_askable: linux && extension_askable,
        extension_settled: config.gnome_extension_asked,
        // The global mode reads shell-side; a profile's own
        // pick is the profile's.
        suggestions_on: config.input_mode == InputMode::Rich,
        suggestions_settled: config.onboarding_autocomplete_settled,
        // The flag alone decides the page, read shell-side so
        // the model stays pure.
        plugins_settled: config.onboarding_plugins_settled,
        // The settled flag reads shell-side.
        start_at_login_settled: config.onboarding_start_at_login_settled,
        // The platform's word (the spec's Amendments, 4): the page is
        // owed where the entry can exist and nowhere else, which is
        // the macOS LaunchAgent and the Windows Run key.
        start_at_login_askable: matches!(platform, Platform::Macos | Platform::Windows),
        // The entry's own state, read shell-side: the model
        // decides what an entry already on means for the page.
        start_at_login_on: config.start_at_login,
    }
}

impl Shell {
    /// The two facts a cold boot already holds about the page, as
    /// `(verdict, asked)`.
    #[cfg(target_os = "linux")]
    pub(super) fn shell_extension_facts(&self) -> (Verdict, bool) {
        (self.mode, self.config.gnome_extension_asked)
    }

    /// The wizard's facts, one pair per page: what a COSMIC
    /// binding summons, what the Shell said, the global
    /// `input_mode`, and the settled flags, over the platform's word
    /// for which pages a session here can ask at all.
    pub(crate) fn onboarding_facts(&self) -> dropterm::core::onboarding::Facts {
        #[cfg(target_os = "linux")]
        let (summon_bound, extension_askable) = (
            !self.settings.summon.display.is_empty(),
            self.extension_askable,
        );
        // Off Linux no summon key and no GNOME Shell exist, so no live
        // word is read there; the helper keeps both false whatever it
        // is handed.
        #[cfg(not(target_os = "linux"))]
        let (summon_bound, extension_askable) = (false, false);
        onboarding_facts_for(
            Platform::THIS,
            &self.config,
            summon_bound,
            extension_askable,
        )
    }

    /// Arms the wizard's extension page and answers with the whole
    /// body of the look's thread, when this purpose needs one. A
    /// second look replaces the receiver, so an answer still in
    /// flight decides nothing.
    #[cfg(target_os = "linux")]
    pub(super) fn shell_extension_look_to_run(
        &mut self,
        purpose: LookPurpose,
    ) -> Option<impl FnOnce() + Send + use<>> {
        let (mode, flag) = self.shell_extension_facts();
        // A replay look reads the key as unset, because "Run setup
        // again" must offer the page after a Skip: both the cheap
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

    /// The wizard page's **Turn on**: the same call out of the
    /// process, one line over the seam. The seam makes its call on
    /// a thread of its own and logs what the Shell said; the page
    /// never waits on the Shell.
    pub(crate) fn switch_extension_on(&self) {
        (self.extension_page.switch_on)(shell_extension::uuid());
    }

    /// The standing wizard's view, if one does: the door an offer
    /// knocks on.
    pub(crate) fn wizard_view(&self) -> Option<Entity<crate::onboarding::WizardView>> {
        self.wizard.as_ref().map(|wizard| wizard.view.clone())
    }

    /// Records the wizard now standing and asks for the frame that
    /// mounts it: the render lays the popup over the terminal. The
    /// keyboard handle is read here, at App level, where nothing
    /// leases the view. The close clears the record; this sets it.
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

    /// Every wizard close's landing: the header's close, Escape
    /// with no capture armed, the footer's Close, Finish, and a
    /// second opener's replacement, each through the view's one
    /// `Request::Close`. The wizard leaves and the page stays owed:
    /// nothing is written, nothing is hidden, and nothing is sent.
    /// The repair slot returns the keyboard to the popup beneath,
    /// Settings when it is showing, else the active pane; the
    /// handle outlives the view, so the pane's claim would never
    /// fire on its own.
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

    /// The card's open: the view entity built with a close report
    /// that lands here. No window exists, because the render
    /// mounts the card, the top popup of the seat.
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

    /// Every card close's landing: the header's close, Escape, and
    /// a scrim press, each through the view's one report. The card
    /// leaves and nothing is written, hidden, or sent. The repair
    /// slot returns the keyboard to the popup beneath (the wizard's,
    /// Settings when it is showing, else the active pane) on the
    /// close's own frame. The close focuses nothing itself: on the
    /// scrim route a focus applied here did not hold, and the
    /// departed handle kept the keyboard until the slot moved it.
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

    /// The page decision's landing: the thread only decides, and
    /// the decision is applied here, where a settings write and a
    /// queued window open both have the context they need.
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
                    // The Shell's word, recorded for the model's
                    // facts: the page is askable in this process.
                    self.extension_askable = true;
                    match (purpose, self.wizard.is_some()) {
                        // The page joins the standing wizard; a
                        // boot look with none standing opens the
                        // wizard on the page (it is owed by
                        // construction).
                        (_, true) | (LookPurpose::Boot, false) => {
                            actions.push(Action::OfferExtensionPage);
                        }
                        // A replay look with none standing: a
                        // closed wizard does not reopen.
                        (LookPurpose::Replay, false) => {}
                    }
                }
                shell_extension::Decision::Retire(_) => self.settle_shell_extension_page(),
                shell_extension::Decision::Skip(_) => {}
            }
        }
    }

    pub(super) fn settle_shell_extension_page(&mut self) {
        // The shell's own copy flips at once, so nothing in this run
        // consults the Shell about the question a second time; the
        // file echo later confirms it from disk.
        self.config.gnome_extension_asked = true;
        self.write_settings(&dropterm::core::settings::PlannedWrite::GnomeExtensionAsked(true));
    }

    /// Composes the standing wizard over the band and the Settings
    /// layer: the band beneath, Settings over it, the wizard above
    /// both whole, a sibling of the terminal's column and never
    /// inside the pane's div, so no key bubbles into the pane or
    /// into Settings. The render applies it before the slide, like
    /// the Settings layer.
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

    /// Composes the About card over the band and every popup
    /// beneath it: the seat's second card, the band beneath,
    /// Settings and the wizard above that, the card above them
    /// whole, a sibling of the terminal's column and never inside
    /// the pane's div. The render applies it before the slide,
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

#[cfg(test)]
mod tests {
    use super::*;
    use dropterm::core::onboarding::Facts;

    /// A config with every flag the wizard reads set, so each fact's
    /// source shows in the answer.
    fn every_flag_set() -> DropTermConfig {
        DropTermConfig {
            onboarding_dismissed: true,
            gnome_extension_asked: true,
            input_mode: InputMode::Rich,
            onboarding_autocomplete_settled: true,
            onboarding_plugins_settled: true,
            onboarding_start_at_login_settled: true,
            start_at_login: true,
            ..DropTermConfig::default()
        }
    }

    #[test]
    fn linux_owes_the_summon_page_and_never_the_login_page() {
        // A Linux session carries the summon page and the GNOME
        // extension page, with the shell's two live words as they
        // stand. No login entry exists there, so its page is never
        // askable, whatever the config says.
        assert_eq!(Platform::THIS, Platform::Linux, "this build's platform");
        assert_eq!(
            onboarding_facts_for(Platform::Linux, &DropTermConfig::default(), false, false),
            Facts::default(),
            "a fresh Linux session is the model's own default"
        );
        assert_eq!(
            onboarding_facts_for(Platform::Linux, &every_flag_set(), true, true),
            Facts {
                summon_askable: true,
                summon_bound: true,
                summon_settled: true,
                extension_askable: true,
                extension_settled: true,
                suggestions_on: true,
                suggestions_settled: true,
                plugins_settled: true,
                start_at_login_settled: true,
                start_at_login_askable: false,
                start_at_login_on: true,
            }
        );
    }

    #[test]
    fn macos_owes_the_login_page_and_no_summon_page() {
        // desktop-onboarding: a mac boots under an inert layer-shell
        // verdict and has no summon page, no summon key, and no GNOME
        // Shell, so the Linux words make nothing askable there however
        // they read. The LaunchAgent makes the login page askable, and
        // its state is the config's.
        let no_road = Facts {
            summon_askable: false,
            summon_bound: false,
            start_at_login_askable: true,
            ..Facts::default()
        };
        assert_eq!(
            onboarding_facts_for(Platform::Macos, &DropTermConfig::default(), true, true),
            no_road,
            "a fresh mac session, even with the Linux words set"
        );
        assert_eq!(
            onboarding_facts_for(Platform::Macos, &every_flag_set(), true, true),
            Facts {
                summon_settled: true,
                extension_settled: true,
                suggestions_on: true,
                suggestions_settled: true,
                plugins_settled: true,
                start_at_login_settled: true,
                start_at_login_on: true,
                ..no_road
            }
        );
    }

    #[test]
    fn windows_owes_the_login_page_and_no_summon_page() {
        // The Run key makes the login page askable; the summon page has
        // no road there either.
        let no_road = Facts {
            summon_askable: false,
            summon_bound: false,
            start_at_login_askable: true,
            ..Facts::default()
        };
        assert_eq!(
            onboarding_facts_for(Platform::Windows, &DropTermConfig::default(), true, true),
            no_road
        );
        assert_eq!(
            onboarding_facts_for(Platform::Windows, &every_flag_set(), true, true),
            Facts {
                summon_settled: true,
                extension_settled: true,
                suggestions_on: true,
                suggestions_settled: true,
                plugins_settled: true,
                start_at_login_settled: true,
                start_at_login_on: true,
                ..no_road
            }
        );
    }

    #[test]
    fn no_other_target_owes_either_road() {
        // The model's own default is a Linux first run, so the base
        // turns the summon page off by hand.
        let neither_road = Facts {
            summon_askable: false,
            ..Facts::default()
        };
        assert_eq!(
            onboarding_facts_for(Platform::Other, &every_flag_set(), true, true),
            Facts {
                summon_settled: true,
                extension_settled: true,
                suggestions_on: true,
                suggestions_settled: true,
                plugins_settled: true,
                start_at_login_settled: true,
                start_at_login_on: true,
                ..neither_road
            }
        );
    }
}
