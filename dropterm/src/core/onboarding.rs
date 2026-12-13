// SPDX-License-Identifier: GPL-3.0-only

//! The onboarding wizard's pure model (onboarding-wizard spec). A
//! wizard asks each setup question once, a page at a time; the shell
//! reads the facts, this module decides, the view renders and reports.
//! Nothing here reads the disk or the session: every fact arrives in
//! [`Facts`], so the whole landing table is pinned with no window.
//!
//! The pieces: [`Page`], the question pages in their walk order; the
//! three questions asked of the facts — askable, satisfied, settled —
//! and what a cold boot opens ([`landing`]); the session's pages per
//! [`Origin`] ([`pages`]); each page's settled write. The wizard's
//! session state, the presses, and the final page join in the same
//! module's second half.

use crate::core::settings::PlannedWrite;
use std::path::Path;

/// A question page of the wizard (R2, R12): one setup question, asked
/// once. A closed enum whose declaration order is the wizard's order;
/// later modules append their variants after the last one. The final
/// page is the wizard's tail, not a variant: it asks nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    /// The summon key's question (R1): is a key bound to summon this
    /// binary, and the three ways the page can be answered.
    SummonKey,
    /// The GNOME Shell extension's question (onboarding-extension R1):
    /// turn the Shell's extension on, or skip it. Offered only when
    /// the Shell reports it installed, scanned, and switched off (R2).
    GnomeExtension,
    /// The suggestions page's question (onboarding-autocomplete R3,
    /// 2026-11-29): turn the shipped rich mode on, or skip it. The
    /// mode itself is `input_mode`; the page owns only the question.
    /// Never offered while the mode is already on (R5).
    Suggestions,
    /// The plugins page (onboarding-plugins R1, R3, R4, 2026-12-01): a
    /// heads-up that `DropTerm` takes plugins, naming the folder they go
    /// in and the full access a plugin runs with. It asks nothing and
    /// has no completing press; the footer's forward button is its only
    /// answer. Nothing satisfies it early, so it is owed until the flag
    /// settles it.
    Plugins,
    /// The login page (windows-hotkey P58): run the binary at
    /// sign-in, or skip it. The shell answers whether the platform
    /// seats an entry at all (`start_at_login_askable`, the spec's
    /// Amendments, 4); the switch ships on (W10).
    StartWithWindows,
}

/// The wizard's pages in their walk order (R12) — the cold boot walks
/// them front to back, and the declaration order is that order.
pub const PAGES: &[Page] = &[
    Page::SummonKey,
    Page::GnomeExtension,
    Page::Suggestions,
    Page::Plugins,
    Page::StartWithWindows,
];

/// The step indicator's label for the wizard's tail (PW4): the final
/// page asks nothing, and "Done" says so.
pub const FINAL_LABEL: &str = "Done";

/// Where a wizard session was opened from (the spec's "What each
/// origin shows"): the origin decides which pages show and what the
/// footer offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    /// A cold boot with a page owed: the landing page and every later
    /// owed page, the forward button reading Skip (R3, R10).
    #[default]
    FirstRun,
    /// "Run setup again" (R11): every askable page, settled or not,
    /// with Back, Next, and Close.
    Replay,
    /// "Set up the summon key…" (R11): the summon page alone, with a
    /// Close button and no forward button.
    SummonKey,
}

/// What the shell reads and hands the model (the spec's "Three facts
/// decide what shows"): the world's state, gathered shell-side, so the
/// model stays pure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the facts are the world's eleven independent answers, gathered shell-side; a state machine would misstate them"
)]
pub struct Facts {
    /// Whether the summon page can be posed at all (windows-boot,
    /// P47): the shell answers `false` on Windows, where the page is
    /// not owed until `windows-hotkey` replaces it with its own.
    /// `true` by default — every desktop but Windows owes the page,
    /// R7's old always-true answer become a fact like
    /// `extension_askable`.
    pub summon_askable: bool,
    /// Whether a COSMIC custom shortcut summoning this binary is on
    /// disk — the Global row's own snapshot.
    pub summon_bound: bool,
    /// Whether the summon page was answered on an earlier run (R9):
    /// the `onboarding_dismissed` flag.
    pub summon_settled: bool,
    /// Whether the Shell reported the extension installed, scanned,
    /// and switched off (onboarding-extension R2). It defaults to
    /// false: the Shell is only believed after a look answered in
    /// this process, never from the flag alone.
    pub extension_askable: bool,
    /// Whether the extension page was answered on an earlier run:
    /// the `gnome_extension_asked` flag.
    pub extension_settled: bool,
    /// Whether the global `input_mode` is `Rich`
    /// (onboarding-autocomplete): the mode is read shell-side and
    /// arrives as a fact, so the model stays pure. A profile's own
    /// pick is the profile's — this is the global's alone.
    pub suggestions_on: bool,
    /// Whether the suggestions page was answered on an earlier run:
    /// the `onboarding_autocomplete_settled` flag (R6).
    pub suggestions_settled: bool,
    /// Whether the plugins page was answered on an earlier run: the
    /// `onboarding_plugins_settled` flag (onboarding-plugins R2, R5,
    /// 2026-12-01). The page's one fact, since nothing but the flag
    /// decides it (R4).
    pub plugins_settled: bool,
    /// Whether the Start with Windows page was answered on an
    /// earlier run: the `onboarding_start_at_login_settled` flag
    /// (windows-hotkey P58).
    pub start_at_login_settled: bool,
    /// Whether the Start with Windows page can be posed at all
    /// (windows-hotkey P58, the spec's Amendments, 4): the shell
    /// answers `true` on Windows and `false` elsewhere, straight
    /// from the platform.
    pub start_at_login_askable: bool,
    /// Whether the login entry is already on: the `start_at_login`
    /// config value, read shell-side. An entry already on satisfies
    /// the login page without writing, so a first run skips the
    /// page, and the final page's line reads the setting itself, on
    /// or off, where the page was skipped or settled on an earlier
    /// run.
    pub start_at_login_on: bool,
}

impl Default for Facts {
    /// A Linux first run: the summon page owed and askable
    /// (`summon_askable: true`, windows-boot P47 — the shell hands
    /// `false` on Windows), every settled flag, the extension
    /// look's word, and the login entry's state off.
    fn default() -> Self {
        Self {
            summon_askable: true,
            summon_bound: false,
            summon_settled: false,
            extension_askable: false,
            extension_settled: false,
            suggestions_on: false,
            suggestions_settled: false,
            plugins_settled: false,
            start_at_login_settled: false,
            // A Linux first run: the page is never owed where the
            // entry cannot exist (the spec's Amendments, 4).
            start_at_login_askable: false,
            start_at_login_on: false,
        }
    }
}

/// The page a cold boot opens the wizard on: the first page that is
/// owed, or `None` when nothing is (R10; the spec's "The model's
/// heart"). Pure by design, so the whole table is pinned with no
/// window. A warm launch is never consulted.
pub fn landing(facts: &Facts) -> Option<Page> {
    PAGES.iter().copied().find(|page| page.owed(facts))
}

/// The session's pages, in walk order, for one origin over the facts
/// (the spec's origin table): first run keeps the owed pages, replay
/// shows every askable page settled or not, and the summon-only origin
/// shows the summon page alone whatever the facts.
pub fn pages(origin: Origin, facts: &Facts) -> Vec<Page> {
    match origin {
        Origin::FirstRun => PAGES
            .iter()
            .copied()
            .filter(|page| page.owed(facts))
            .collect(),
        Origin::Replay => PAGES
            .iter()
            .copied()
            .filter(|page| page.askable(facts))
            .collect(),
        Origin::SummonKey => vec![Page::SummonKey],
    }
}

impl Page {
    /// Whether the question can be posed in this session. The summon
    /// page is askable per the shell's fact (windows-boot P47: not on
    /// Windows, until windows-hotkey replaces the page; R7's
    /// always-askable answer held when the fact was missing); the
    /// suggestions page is always askable (onboarding-autocomplete
    /// R8: "Run setup again" shows it whatever the facts).
    pub fn askable(self, facts: &Facts) -> bool {
        match self {
            // P47 here: the shell's summon_askable fact; R8
            // (onboarding-autocomplete) for the walk's third page;
            // onboarding-plugins R4 (2026-12-01) for the fourth, which
            // nothing hides but its flag.
            Self::SummonKey => facts.summon_askable,
            Self::Suggestions | Self::Plugins => true,
            // R2: only what the Shell said in this process.
            Self::GnomeExtension => facts.extension_askable,
            // P58, the spec's Amendments, 4: the platform's word,
            // carried shell-side.
            Self::StartWithWindows => facts.start_at_login_askable,
        }
    }

    /// Whether its outcome already holds without the wizard: a bound
    /// COSMIC key satisfies the summon page without writing (R9), the
    /// global mode being `Rich` satisfies the suggestions page
    /// without writing (onboarding-autocomplete R5, so it is never
    /// offered while the mode is already on), and a login entry
    /// already on satisfies the login page (so a first run skips
    /// it).
    pub fn satisfied(self, facts: &Facts) -> bool {
        match self {
            Self::SummonKey => facts.summon_bound,
            Self::Suggestions => facts.suggestions_on,
            Self::StartWithWindows => facts.start_at_login_on,
            // Never by themselves: an extension already on is settled
            // by the boot's Retire arm (onboarding-extension R5), and
            // the plugins page is a heads-up that turns nothing on
            // (onboarding-plugins R4), so it is owed until the flag
            // settles it.
            Self::GnomeExtension | Self::Plugins => false,
        }
    }

    /// Whether it was answered on an earlier run — one config flag per
    /// page (R3).
    pub fn settled(self, facts: &Facts) -> bool {
        match self {
            Self::SummonKey => facts.summon_settled,
            Self::GnomeExtension => facts.extension_settled,
            Self::Suggestions => facts.suggestions_settled,
            Self::Plugins => facts.plugins_settled,
            Self::StartWithWindows => facts.start_at_login_settled,
        }
    }

    /// Whether this cold boot owes the person the page: askable in the
    /// session, its outcome not already holding, and never answered
    /// (R10).
    pub fn owed(self, facts: &Facts) -> bool {
        self.askable(facts) && !self.satisfied(facts) && !self.settled(facts)
    }

    /// The one `PlannedWrite` that settles the page — the page's own
    /// flag through the settings write path (R3, R9).
    pub fn settled_write(self) -> PlannedWrite {
        match self {
            Self::SummonKey => PlannedWrite::OnboardingDismissed(true),
            Self::GnomeExtension => PlannedWrite::GnomeExtensionAsked(true),
            Self::Suggestions => PlannedWrite::OnboardingAutocompleteSettled(true),
            // The plugins page has no completing press
            // (onboarding-plugins R3, R5, 2026-12-01): the footer's
            // forward button is its only answer, and it writes this.
            Self::Plugins => PlannedWrite::OnboardingPluginsSettled(true),
            Self::StartWithWindows => PlannedWrite::OnboardingStartAtLoginSettled(true),
        }
    }

    /// The step indicator's label, the pages' own (PW4).
    pub fn label(self) -> &'static str {
        match self {
            Self::SummonKey => "Summon key",
            Self::GnomeExtension => "GNOME extension",
            Self::Suggestions => "Suggestions",
            // onboarding-plugins assumption 8 (2026-12-01).
            Self::Plugins => "Plugins",
            // windows-hotkey P58: the variant keeps its Windows name,
            // and the label follows the platform.
            Self::StartWithWindows => start_at_login_label(cfg!(target_os = "macos")),
        }
    }
}

/// How a page was answered this session (R3, R7, R8): the chord the
/// page confirmed, the user's word that the key is bound, or the
/// footer's forward press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// A chord found by Check again or written by the seat (R8).
    SummonConfirmed(String),
    /// "I've set the key": the user's word, nothing read (R7).
    SummonSetByHand,
    /// The footer's forward press (R3).
    Skipped,
    /// The extension page's **Turn on** press (onboarding-extension
    /// R4).
    ExtensionTurnOn,
    /// The suggestions page's **Turn on suggestions** press
    /// (onboarding-autocomplete R4): the mode write is the press's
    /// own, answered by the view before this settles the flag.
    SuggestionsOn,
    /// The Start with Windows page's confirming press
    /// (windows-hotkey P58): carries the switch's word — on writes
    /// the entry, off removes it.
    StartAtLogin(bool),
}

impl Answer {
    /// The press's own write, before the settled flag's
    /// (windows-hotkey task 6): the Start with Windows answer
    /// writes the entry's flag first, and `complete` settles the
    /// page's question second — the suggestions press's mode write
    /// is this seam's shape (onboarding-autocomplete R4).
    pub fn own_write(&self) -> Option<PlannedWrite> {
        match self {
            Self::StartAtLogin(on) => Some(PlannedWrite::StartAtLogin(*on)),
            _ => None,
        }
    }
}

/// Where one page of a standing session stands (R3, PW1): still owed,
/// answered on an earlier run, or answered in this session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageState {
    /// The question still stands.
    Open,
    /// Answered on an earlier run; never rewritten (PW1).
    SettledEarlier,
    /// Answered in this session, with its answer.
    Answered(Answer),
}

/// One page of a standing session: the page and where it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Slot {
    page: Page,
    state: PageState,
}

/// The standing wizard's state — the spec's "What settles a page" and
/// origin table as code. The pages of one origin over the facts, where
/// each stands, and the cursor; its methods are the footer's and the
/// presses' whole logic, so the view has none. Every press that
/// settles a page answers with the one `PlannedWrite` it owes, or
/// `None` when it owes nothing (PW1). The session is the truth within
/// a session: the write path persists and lets the watcher's echo
/// apply, so the shell's config copy does not flip at the press, and
/// the session never re-reads the flag.
#[derive(Debug)]
pub struct Session {
    origin: Origin,
    slots: Vec<Slot>,
    cursor: usize,
    /// The suggestions fact at open, or at a late join
    /// (onboarding-autocomplete PA3): the final page's line reads the
    /// mode at open — a settled-earlier flag says only that the page
    /// was answered, never which way the mode itself went — and the
    /// view's R8 arm reads it too.
    suggestions_on: bool,
    /// The login entry's state at open: where the login page was
    /// skipped or settled on an earlier run, neither answer says
    /// which way the setting went, so the final page's line reads
    /// this.
    start_at_login_on: bool,
}

impl Session {
    /// The session for one origin over the facts: the origin's pages,
    /// each open, or settled-earlier where the flag already says
    /// settled (R3, R6). First run is all open by construction.
    pub fn new(origin: Origin, facts: &Facts) -> Self {
        Self {
            origin,
            slots: pages(origin, facts)
                .into_iter()
                .map(|page| {
                    let state = if page.settled(facts) {
                        PageState::SettledEarlier
                    } else {
                        PageState::Open
                    };
                    Slot { page, state }
                })
                .collect(),
            cursor: 0,
            suggestions_on: facts.suggestions_on,
            start_at_login_on: facts.start_at_login_on,
        }
    }

    /// The login entry's state at open, as the final page's word.
    fn login_word(&self) -> &'static str {
        if self.start_at_login_on { "on" } else { "off" }
    }

    /// Where the session was opened from.
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// The suggestions fact at open (onboarding-autocomplete PA3):
    /// the view's R8 arm reads it — while the mode is already on the
    /// replay page says so and offers no button.
    pub fn suggestions_on(&self) -> bool {
        self.suggestions_on
    }

    /// The session's pages, in walk order.
    pub fn pages(&self) -> impl Iterator<Item = Page> + '_ {
        self.slots.iter().map(|slot| slot.page)
    }

    /// The page under the cursor, or `None` at the tail.
    pub fn current(&self) -> Option<Page> {
        self.slots.get(self.cursor).map(|slot| slot.page)
    }

    /// Where one page stands in this session, if the session shows it.
    pub fn state_of(&self, page: Page) -> Option<&PageState> {
        self.slots
            .iter()
            .find(|slot| slot.page == page)
            .map(|slot| &slot.state)
    }

    /// Whether the cursor stands past the last question page.
    pub fn at_tail(&self) -> bool {
        self.cursor >= self.slots.len()
    }

    /// Whether the final page shows: at the tail, in an origin that
    /// has one (the origin table: never in the summon-only origin).
    pub fn shows_final(&self) -> bool {
        self.at_tail() && self.origin != Origin::SummonKey
    }

    /// Whether the session is over: at the tail of the summon-only
    /// origin, whose window closes instead of showing a final page
    /// (PW5).
    pub fn ended(&self) -> bool {
        self.at_tail() && self.origin == Origin::SummonKey
    }

    /// Whether Back is offered: from the second page on; the final
    /// page counts as second (assumption 10).
    pub fn can_back(&self) -> bool {
        self.cursor > 0
    }

    /// The forward button's label: absent in the summon-only origin
    /// and at the tail; Skip on a first-run open page; Next otherwise
    /// (R3, R8; the spec's assumption 1).
    pub fn forward_label(&self) -> Option<&'static str> {
        if self.origin == Origin::SummonKey || self.at_tail() {
            return None;
        }
        let open = self.slots[self.cursor].state == PageState::Open;
        if self.origin == Origin::FirstRun && open {
            Some("Skip")
        } else {
            Some("Next")
        }
    }

    /// The footer's forward press: an open page is answered
    /// [`Answer::Skipped`] and answers its settled write; a settled
    /// page answers `None` and is never rewritten (PW1). Either way
    /// the cursor advances. `None` at the tail.
    pub fn forward(&mut self) -> Option<PlannedWrite> {
        let slot = self.slots.get_mut(self.cursor)?;
        let write = match slot.state {
            PageState::Open => {
                slot.state = PageState::Answered(Answer::Skipped);
                Some(slot.page.settled_write())
            }
            _ => None,
        };
        self.cursor += 1;
        write
    }

    /// A completing press's second half: the answer is recorded, the
    /// write is answered only when the slot was open (PW1), and the
    /// cursor advances.
    pub fn complete(&mut self, answer: Answer) -> Option<PlannedWrite> {
        self.answer_current(answer, true)
    }

    /// The inline confirmation's second half (R8): the same as
    /// [`Self::complete`], and the session stays on the page.
    pub fn confirm(&mut self, answer: Answer) -> Option<PlannedWrite> {
        self.answer_current(answer, false)
    }

    /// The presses' shared half: record the answer on the page under
    /// the cursor, answer the write only when the slot was open (PW1),
    /// and advance when the press advances.
    fn answer_current(&mut self, answer: Answer, advance: bool) -> Option<PlannedWrite> {
        let slot = self.slots.get_mut(self.cursor)?;
        let write = if slot.state == PageState::Open {
            Some(slot.page.settled_write())
        } else {
            None
        };
        slot.state = PageState::Answered(answer);
        if advance {
            self.cursor += 1;
        }
        write
    }

    /// Back: one step while a previous page exists; answers whether it
    /// moved. Never writes.
    pub fn back(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        true
    }

    /// The late-answer rule (onboarding-extension R6): a Shell answer
    /// that lands while the wizard stands inserts the page when the
    /// cursor has not passed its position. The final page counts as
    /// after every question page, so an answer that lands there joins
    /// the page before it and shows it — the cursor moves to the
    /// joined page, since a page standing open behind the tail would
    /// never be asked; once a later question page is current it
    /// inserts nothing, and the page waits for a later cold start. A
    /// page already in the session never joins twice, and the
    /// summon-only origin never takes a page (PE7). The slot's state
    /// comes from the facts at join time (`SettledEarlier` when the
    /// flag is set). Answers whether the page joined.
    pub fn join(&mut self, page: Page, facts: &Facts) -> bool {
        // The plugins page never joins (onboarding-plugins R4,
        // 2026-12-01): nothing offers it late, its flag alone decides,
        // and a first run whose flag is set must not take it back.
        if self.origin == Origin::SummonKey
            || page == Page::Plugins
            || self.slots.iter().any(|slot| slot.page == page)
        {
            return false;
        }
        let Some(join_at) = PAGES.iter().position(|known| *known == page) else {
            return false;
        };
        let at_tail = self.at_tail();
        let passed = match self.slots.get(self.cursor) {
            // A current question page later in the walk: the cursor
            // has passed the page's position.
            Some(current) => PAGES
                .iter()
                .position(|known| known == &current.page)
                .is_some_and(|at| at > join_at),
            // At the tail — the final page, after every question page.
            None => false,
        };
        if passed {
            return false;
        }
        let at = self
            .slots
            .iter()
            .position(|slot| {
                PAGES
                    .iter()
                    .position(|known| known == &slot.page)
                    .is_some_and(|at| at > join_at)
            })
            .unwrap_or(self.slots.len());
        let state = if page.settled(facts) {
            PageState::SettledEarlier
        } else {
            PageState::Open
        };
        if page == Page::Suggestions {
            // A late join carries its own facts (PA3); unreachable for
            // the suggestions page today — it is always askable, so a
            // replay walk always holds it — but the line reads the
            // joining facts, not a stale open.
            self.suggestions_on = facts.suggestions_on;
        }
        self.slots.insert(at, Slot { page, state });
        if at_tail {
            // The answer landed on the final page: the joined page
            // shows, and the walk continues from it.
            self.cursor = at;
        }
        true
    }

    /// The step indicator's items: each page's label, then the final
    /// page's (PW4). Empty in the summon-only origin, where one item
    /// reports nothing.
    pub fn indicator(&self) -> Vec<&'static str> {
        if self.origin == Origin::SummonKey {
            return Vec::new();
        }
        let mut items: Vec<&'static str> = self.pages().map(Page::label).collect();
        items.push(FINAL_LABEL);
        items
    }

    /// The cursor as the indicator's selected item.
    pub fn indicator_index(&self) -> usize {
        self.cursor
    }

    /// One line per shown page for the final page (the spec's "The
    /// final page"): the chord it confirmed, set by hand, skipped, or
    /// left as it was (PW3).
    pub fn outcome_lines(&self) -> Vec<String> {
        self.slots
            .iter()
            .map(|slot| {
                // The plugins page turns nothing on or off
                // (onboarding-plugins R9, 2026-12-01), so its line is
                // the same in every state, open and settled alike.
                if slot.page == Page::Plugins {
                    return format!("{}: nothing to set up", slot.page.label());
                }
                match &slot.state {
                    PageState::Answered(Answer::SummonConfirmed(chord)) => {
                        format!("{}: {chord}", slot.page.label())
                    }
                    PageState::Answered(Answer::SummonSetByHand) => {
                        format!("{}: set by hand", slot.page.label())
                    }
                    PageState::Answered(Answer::ExtensionTurnOn) => {
                        format!("{}: turn-on requested", slot.page.label())
                    }
                    // The suggestions page's line reads the mode, not the
                    // answer verb (onboarding-autocomplete PA3): the press
                    // turned it on this session.
                    PageState::Answered(Answer::SuggestionsOn) => {
                        format!("{}: on", slot.page.label())
                    }
                    // The Start with Windows page's line reads the
                    // switch (windows-hotkey task 6): on or off is
                    // the whole answer.
                    PageState::Answered(Answer::StartAtLogin(on)) => {
                        let word = if *on { "on" } else { "off" };
                        format!("{}: {word}", slot.page.label())
                    }
                    // An open page cannot stand at the final page — a page
                    // is passed only by an answer — so this arm answers
                    // the skipped line; it is unreachable. The suggestions
                    // page's line reads off (PA3): the mode stayed off.
                    PageState::Answered(Answer::Skipped) | PageState::Open => {
                        let word = match slot.page {
                            Page::Suggestions => "off",
                            // Skip leaves the entry untouched, so the
                            // line reads the setting as it stood at
                            // open.
                            Page::StartWithWindows => self.login_word(),
                            _ => "skipped",
                        };
                        format!("{}: {word}", slot.page.label())
                    }
                    PageState::SettledEarlier => {
                        // PA3: the suggestions line follows the mode at
                        // open, the login line the entry at open, and
                        // every other page reads "left as it was".
                        let word = match slot.page {
                            Page::Suggestions if self.suggestions_on => "on",
                            Page::Suggestions => "off",
                            Page::StartWithWindows => self.login_word(),
                            _ => "left as it was",
                        };
                        format!("{}: {word}", slot.page.label())
                    }
                }
            })
            .collect()
    }
}

/// The plugins folder as the plugins page prints it (onboarding-plugins
/// R7, assumption 1, 2026-12-01): the home folder shortened to `~`, the
/// way a prompt prints it. Component-exact — a sibling folder such as
/// `/home/alice2` is not under `/home/alice` — and a path outside
/// `home`, no `home` at all, or a `home` that is not an absolute path,
/// prints whole. Pure: the shell reads the folder and the home, this
/// only shortens.
pub fn shorten_home(path: &Path, home: Option<&Path>) -> String {
    // An empty or relative `HOME` makes the config folder relative
    // too, and `~` would then name a folder that does not exist: the
    // page prints the real folder (R7), whole.
    let Some(home) = home.filter(|home| home.is_absolute()) else {
        return path.display().to_string();
    };
    match path.strip_prefix(home) {
        // `~` for the home folder itself; `~/<the rest>` under it.
        Ok(relative) if relative.components().next().is_none() => "~".to_string(),
        Ok(relative) => format!("~/{}", relative.display()),
        Err(_) => path.display().to_string(),
    }
}

/// The login page's label for the platform it renders on: macOS
/// seats a `LaunchAgent` and reads "Start at login"; Windows seats the
/// Run key and keeps the page's own name. The page's enum variant
/// keeps its Windows name; only what the person reads follows the
/// platform. The platform arrives as an argument, so both labels
/// pin on any build host.
pub fn start_at_login_label(is_macos: bool) -> &'static str {
    if is_macos {
        "Start at login"
    } else {
        "Start with Windows"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_stand_in_the_wizards_order() {
        // R3 (onboarding-autocomplete): the walk's third question page
        // follows the extension page's; onboarding-plugins R1
        // (2026-12-01): the plugins page is the last.
        assert_eq!(
            PAGES,
            &[
                Page::SummonKey,
                Page::GnomeExtension,
                Page::Suggestions,
                Page::Plugins,
                Page::StartWithWindows
            ]
        );
    }

    #[test]
    fn the_start_at_login_page_is_owed_once_on_windows_and_never_elsewhere() {
        // P58's pin, the spec's Amendments 4: the askable fact is the
        // platform's — true on Windows, false elsewhere, the shell
        // sets it — so the page is owed once where the entry can
        // exist and never where it cannot; the settled flag keeps an
        // answered page from coming back.
        let facts = Facts {
            start_at_login_askable: true,
            ..Facts::default()
        };
        assert!(Page::StartWithWindows.askable(&facts));
        assert!(Page::StartWithWindows.owed(&facts));
        let settled = Facts {
            start_at_login_askable: true,
            start_at_login_settled: true,
            ..Facts::default()
        };
        assert!(!Page::StartWithWindows.owed(&settled));
        let facts = Facts::default();
        assert!(!Page::StartWithWindows.askable(&facts));
        assert!(!Page::StartWithWindows.owed(&facts));
    }

    #[test]
    fn the_start_at_login_answer_writes_both_keys() {
        // The press's two writes in order (windows-hotkey task 6):
        // the entry's flag first, by the seam the model owns; the
        // settled flag second, the page's own; and a second answer
        // at the tail writes nothing.
        assert_eq!(
            Answer::StartAtLogin(true).own_write(),
            Some(PlannedWrite::StartAtLogin(true))
        );
        assert_eq!(
            Answer::StartAtLogin(false).own_write(),
            Some(PlannedWrite::StartAtLogin(false))
        );
        let facts = Facts {
            summon_settled: true,
            suggestions_settled: true,
            plugins_settled: true,
            start_at_login_askable: true,
            ..Facts::default()
        };
        let mut session = Session::new(Origin::FirstRun, &facts);
        assert_eq!(session.current(), Some(Page::StartWithWindows));
        assert_eq!(
            session.complete(Answer::StartAtLogin(true)),
            Some(PlannedWrite::OnboardingStartAtLoginSettled(true))
        );
        assert_eq!(session.current(), None);
        assert_eq!(session.complete(Answer::StartAtLogin(false)), None);
    }

    #[test]
    fn the_extension_pages_settled_write_is_the_asked_flag() {
        assert_eq!(
            Page::GnomeExtension.settled_write(),
            PlannedWrite::GnomeExtensionAsked(true)
        );
    }

    #[test]
    fn the_suggestions_pages_settled_write_is_the_new_flag() {
        assert_eq!(
            Page::Suggestions.settled_write(),
            PlannedWrite::OnboardingAutocompleteSettled(true)
        );
    }

    #[test]
    fn the_suggestions_page_is_owed_exactly_when_off_and_not_settled() {
        // The product of the page's two facts (onboarding-autocomplete
        // R5, R6): owed in one cell only — the mode off and the page
        // never answered. While the mode is on the page is never owed,
        // whatever the flag: nothing is offered to anyone already in
        // rich mode.
        for on in [false, true] {
            for settled in [false, true] {
                let facts = Facts {
                    suggestions_on: on,
                    suggestions_settled: settled,
                    ..Facts::default()
                };
                assert_eq!(
                    Page::Suggestions.owed(&facts),
                    !on && !settled,
                    "on={on} settled={settled}"
                );
            }
        }
    }

    #[test]
    fn replay_shows_the_suggestions_page_whatever_the_facts() {
        // R8: "Run setup again" shows the page whatever the facts —
        // seen once or already on means it may be visited on purpose.
        // The extension page stays absent until the Shell spoke (R2
        // there): only the summon, suggestions, and plugins pages are
        // always askable.
        for on in [false, true] {
            for settled in [false, true] {
                let facts = Facts {
                    suggestions_on: on,
                    suggestions_settled: settled,
                    ..Facts::default()
                };
                assert_eq!(
                    pages(Origin::Replay, &facts),
                    vec![Page::SummonKey, Page::Suggestions, Page::Plugins],
                    "on={on} settled={settled}"
                );
            }
        }
    }

    #[test]
    fn the_final_page_names_the_suggestions_outcome() {
        // PA3: the line reads the mode, not the answer verb alone —
        // on for turned on this session and for settled earlier while
        // on; off for skipped and for settled earlier while off.
        let mut turned_on = Session::new(Origin::FirstRun, &Facts::default());
        turned_on.forward();
        assert_eq!(turned_on.current(), Some(Page::Suggestions));
        turned_on.complete(Answer::SuggestionsOn);
        assert_eq!(
            turned_on.outcome_lines(),
            vec![
                "Summon key: skipped",
                "Suggestions: on",
                "Plugins: nothing to set up"
            ]
        );

        let mut skipped = Session::new(Origin::FirstRun, &Facts::default());
        skipped.forward();
        skipped.forward();
        assert_eq!(
            skipped.outcome_lines(),
            vec![
                "Summon key: skipped",
                "Suggestions: off",
                "Plugins: nothing to set up"
            ]
        );

        let on = Facts {
            suggestions_on: true,
            suggestions_settled: true,
            ..Facts::default()
        };
        let mut earlier_on = Session::new(Origin::Replay, &on);
        earlier_on.forward();
        earlier_on.forward();
        assert_eq!(
            earlier_on.outcome_lines(),
            vec![
                "Summon key: skipped",
                "Suggestions: on",
                "Plugins: nothing to set up"
            ]
        );

        let off = Facts {
            suggestions_settled: true,
            ..Facts::default()
        };
        let mut earlier_off = Session::new(Origin::Replay, &off);
        earlier_off.forward();
        earlier_off.forward();
        assert_eq!(
            earlier_off.outcome_lines(),
            vec![
                "Summon key: skipped",
                "Suggestions: off",
                "Plugins: nothing to set up"
            ]
        );
    }

    /// The other six facts from one cell of their product, for the
    /// pins that walk every cell: bit 0 is `summon_bound` and bit 5 is
    /// `suggestions_settled`; the plugins flag is the caller's. The
    /// summon page stays askable — the pins' Linux first run — and
    /// the Start with Windows page never is (the Linux defaults; the
    /// entry cannot exist here, windows-hotkey P58).
    fn six_facts(cell: u8) -> Facts {
        Facts {
            summon_askable: true,
            summon_bound: cell & 0b0000_0001 != 0,
            summon_settled: cell & 0b0000_0010 != 0,
            extension_askable: cell & 0b0000_0100 != 0,
            extension_settled: cell & 0b0000_1000 != 0,
            suggestions_on: cell & 0b0001_0000 != 0,
            suggestions_settled: cell & 0b0010_0000 != 0,
            plugins_settled: false,
            start_at_login_settled: false,
            start_at_login_askable: false,
            start_at_login_on: false,
        }
    }

    #[test]
    fn the_plugins_pages_settled_write_is_the_new_flag() {
        // onboarding-plugins R5 (2026-12-01): the page settles through
        // its own flag, as its three siblings do.
        assert_eq!(
            Page::Plugins.settled_write(),
            PlannedWrite::OnboardingPluginsSettled(true)
        );
    }

    #[test]
    fn the_plugins_page_is_owed_exactly_when_not_settled() {
        // onboarding-plugins R4 (2026-12-01): nothing satisfies the page
        // early and it is always askable, so the flag alone decides.
        // Owed in every cell where the flag is false, whatever the
        // other six facts say; never satisfied in any.
        for cell in 0..64 {
            for settled in [false, true] {
                let facts = Facts {
                    plugins_settled: settled,
                    ..six_facts(cell)
                };
                assert!(Page::Plugins.askable(&facts), "askable: {facts:?}");
                assert!(
                    !Page::Plugins.satisfied(&facts),
                    "never satisfied: {facts:?}"
                );
                assert_eq!(Page::Plugins.settled(&facts), settled, "{facts:?}");
                assert_eq!(Page::Plugins.owed(&facts), !settled, "{facts:?}");
            }
        }
    }

    #[test]
    fn first_run_and_replay_show_the_plugins_page_and_summon_only_never_does() {
        // onboarding-plugins R1, R2, R4 (2026-12-01; the spec's origin
        // table): first run keeps the page while the flag is false, in
        // every cell of the other facts, and drops it once the flag is
        // set; replay shows it whatever the facts; the summon-only
        // origin never does. Where it shows, it is the walk's last
        // question page, after the suggestions page.
        for cell in 0..64 {
            let open = six_facts(cell);
            let settled = Facts {
                plugins_settled: true,
                ..open
            };
            assert_eq!(
                pages(Origin::FirstRun, &open).last(),
                Some(&Page::Plugins),
                "first run ends on the plugins page while the flag is false: cell {cell}"
            );
            assert!(
                !pages(Origin::FirstRun, &settled).contains(&Page::Plugins),
                "first run drops the page once the flag is set: cell {cell}"
            );
            assert_eq!(
                pages(Origin::Replay, &open).last(),
                Some(&Page::Plugins),
                "replay ends on the plugins page, flag false: cell {cell}"
            );
            assert_eq!(
                pages(Origin::Replay, &settled).last(),
                Some(&Page::Plugins),
                "replay ends on the plugins page, flag true: cell {cell}"
            );
            assert!(
                !pages(Origin::SummonKey, &open).contains(&Page::Plugins),
                "the summon-only origin never shows it: cell {cell}"
            );
        }
        // The late-answer rule: `join` never inserts a page the session
        // already holds, and never into the summon-only origin.
        let mut first_run = Session::new(Origin::FirstRun, &Facts::default());
        assert!(
            !first_run.join(Page::Plugins, &Facts::default()),
            "the first-run walk already holds the page"
        );
        let settled = Facts {
            plugins_settled: true,
            ..Facts::default()
        };
        let mut replay = Session::new(Origin::Replay, &settled);
        assert!(
            !replay.join(Page::Plugins, &settled),
            "the replay walk holds the page settled or not"
        );
        let mut only = Session::new(Origin::SummonKey, &Facts::default());
        assert!(
            !only.join(Page::Plugins, &Facts::default()),
            "the summon-only origin never takes a page"
        );
    }

    #[test]
    fn join_never_inserts_the_plugins_page_into_a_first_run_whose_flag_is_set() {
        // onboarding-plugins R4 and the Never list: the page is offered
        // once its flag is set, never. A first run builds its pages
        // from what is owed, so with the flag set the page is absent —
        // and a late offer of it must not put it back, whatever the
        // cursor rule would do for a page that can arrive late.
        let settled = Facts {
            plugins_settled: true,
            ..Facts::default()
        };
        let mut session = Session::new(Origin::FirstRun, &settled);
        assert_eq!(
            session.pages().collect::<Vec<_>>(),
            vec![Page::SummonKey, Page::Suggestions],
            "the flag takes the page out of the first-run walk"
        );
        assert!(
            !session.join(Page::Plugins, &settled),
            "nothing late-offers the plugins page"
        );
        assert_eq!(
            session.pages().collect::<Vec<_>>(),
            vec![Page::SummonKey, Page::Suggestions],
            "unchanged"
        );
    }

    #[test]
    fn the_final_page_names_the_plugins_outcome() {
        // onboarding-plugins R9 (2026-12-01): the page turns nothing on
        // or off, so its line reads the same in every state — open
        // under the cursor, skipped this session, or settled on an
        // earlier run.
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        session.forward();
        session.forward();
        assert_eq!(session.current(), Some(Page::Plugins));
        let line = "Plugins: nothing to set up";
        assert_eq!(
            session.outcome_lines().last().map(String::as_str),
            Some(line),
            "open under the cursor"
        );
        assert_eq!(
            session.forward(),
            Some(PlannedWrite::OnboardingPluginsSettled(true)),
            "the footer's forward press is the page's one answer"
        );
        assert!(session.at_tail(), "the press advances to the final page");
        assert_eq!(
            session.outcome_lines(),
            vec!["Summon key: skipped", "Suggestions: off", line],
            "skipped this session"
        );

        let settled = Facts {
            plugins_settled: true,
            ..Facts::default()
        };
        let replay = Session::new(Origin::Replay, &settled);
        assert_eq!(
            replay.state_of(Page::Plugins),
            Some(&PageState::SettledEarlier)
        );
        assert_eq!(
            replay.outcome_lines().last().map(String::as_str),
            Some(line),
            "settled on an earlier run"
        );
    }

    #[test]
    fn shorten_home_replaces_the_home_prefix_and_keeps_other_paths_whole() {
        // onboarding-plugins R7, assumption 1 (2026-12-01): the printed
        // folder shortens the home folder to `~`, by whole path
        // components, so a sibling folder keeps its name; a path
        // outside home, or no home at all, prints whole.
        let home = Path::new("/home/alice");
        assert_eq!(
            shorten_home(
                Path::new("/home/alice/.local/share/dropterm/plugins"),
                Some(home)
            ),
            "~/.local/share/dropterm/plugins"
        );
        assert_eq!(shorten_home(home, Some(home)), "~");
        assert_eq!(
            shorten_home(Path::new("/home/alice2/plugins"), Some(home)),
            "/home/alice2/plugins",
            "a sibling prefix is not the home folder"
        );
        assert_eq!(
            shorten_home(Path::new("/tmp/plugins"), Some(home)),
            "/tmp/plugins"
        );
        assert_eq!(
            shorten_home(Path::new("/home/alice/plugins"), None),
            "/home/alice/plugins",
            "no home: whole"
        );
    }

    #[test]
    fn shorten_home_prints_the_whole_path_when_the_home_is_empty_or_relative() {
        // onboarding-plugins R7, assumption 1: a home that is not an
        // absolute path is no home to shorten against. An empty `HOME`
        // makes the real config folder a relative one, and `~` would
        // name a folder that does not exist. A home with a trailing
        // separator is still the home (the last clause).
        assert_eq!(
            shorten_home(Path::new("/home/alice/plugins"), Some(Path::new(""))),
            "/home/alice/plugins",
            "an empty home"
        );
        assert_eq!(
            shorten_home(Path::new("relative/plugins"), Some(Path::new(""))),
            "relative/plugins",
            "a relative path under an empty home"
        );
        assert_eq!(
            shorten_home(Path::new("home/plugins"), Some(Path::new("home"))),
            "home/plugins",
            "a relative home"
        );
        assert_eq!(
            shorten_home(
                Path::new("/home/alice/.local/share/dropterm/plugins"),
                Some(Path::new("/home/alice/"))
            ),
            "~/.local/share/dropterm/plugins",
            "a home with a trailing separator"
        );
    }

    #[test]
    fn a_late_page_inserts_nothing_once_a_later_page_is_current() {
        // PA5, closing the extension chunk's deferred arm: in replay
        // over a Shell-silent boot the walk is summon, suggestions,
        // then plugins; Next stands the cursor on the suggestions page,
        // and the extension offer that lands there inserts nothing —
        // the page waits for a later cold start (extension R6's
        // passed rule, now with a later page to be passed by).
        let mut session = Session::new(Origin::Replay, &Facts::default());
        assert_eq!(session.forward_label(), Some("Next"));
        session.forward();
        assert_eq!(session.current(), Some(Page::Suggestions));
        assert!(
            !session.join(Page::GnomeExtension, &Facts::default()),
            "once a later page is current the offer inserts nothing"
        );
        assert_eq!(session.current(), Some(Page::Suggestions), "unchanged");
        assert_eq!(
            session.pages().collect::<Vec<_>>(),
            vec![Page::SummonKey, Page::Suggestions, Page::Plugins],
            "unchanged"
        );
    }

    #[test]
    fn the_extension_page_is_owed_exactly_when_askable_and_not_settled() {
        // The product of the page's two facts: owed in one cell only —
        // the Shell said askable and the flag is unset. It is never
        // satisfied by itself: an extension already on is settled by
        // the boot's Retire arm (R5), so `satisfied` holds no cell.
        for askable in [false, true] {
            for settled in [false, true] {
                let facts = Facts {
                    extension_askable: askable,
                    extension_settled: settled,
                    ..Facts::default()
                };
                assert_eq!(
                    Page::GnomeExtension.owed(&facts),
                    askable && !settled,
                    "askable={askable} settled={settled}"
                );
                assert!(
                    !Page::GnomeExtension.satisfied(&facts),
                    "askable={askable} settled={settled}"
                );
            }
        }
    }

    #[test]
    fn the_extension_page_is_never_owed_before_a_look_answers() {
        // `extension_askable` defaults to false, so the extension page
        // is never owed before the Shell spoke (R2): on an otherwise
        // settled boot the only page the walk can still owe is the
        // suggestions page's own question, never the Shell's.
        let facts = Facts {
            summon_settled: true,
            ..Facts::default()
        };
        assert!(!Page::GnomeExtension.owed(&facts));
        assert_eq!(landing(&facts), Some(Page::Suggestions));
    }

    #[test]
    fn replay_shows_the_extension_page_exactly_when_askable() {
        for askable in [false, true] {
            let facts = Facts {
                extension_askable: askable,
                ..Facts::default()
            };
            let expected = if askable {
                vec![
                    Page::SummonKey,
                    Page::GnomeExtension,
                    Page::Suggestions,
                    Page::Plugins,
                ]
            } else {
                vec![Page::SummonKey, Page::Suggestions, Page::Plugins]
            };
            assert_eq!(pages(Origin::Replay, &facts), expected, "askable={askable}");
        }
    }

    #[test]
    fn a_first_run_with_no_summon_seat_lands_on_suggestions() {
        // P47's shape (windows-boot): the summon page's askability is
        // a fact, and the shell hands `false` where the page is not
        // owed (Windows, until windows-hotkey). A first run then
        // skips the page entirely: the landing is Suggestions, and a
        // settled, on suggestions answer owes nothing at all. Replay
        // lists the askable pages without the summon page.
        let facts = Facts {
            summon_askable: false,
            ..Facts::default()
        };
        assert_eq!(landing(&facts), Some(Page::Suggestions));
        // The walk: the summon page is out, the plugins page rides
        // owed as its own rule holds (nothing hides it but its flag,
        // onboarding-plugins R4, 2026-12-01 — after this chunk was
        // written; the chunk's acceptance row names [Suggestions],
        // the list of its day).
        assert_eq!(
            pages(Origin::FirstRun, &facts),
            vec![Page::Suggestions, Page::Plugins]
        );
        let settled = Facts {
            summon_askable: false,
            suggestions_on: true,
            suggestions_settled: true,
            ..Facts::default()
        };
        // Suggestions settled: what remains owed is the plugins page's
        // heads-up (its own rule, 2026-12-01 — the chunk's acceptance
        // row names `None`, written before the page existed).
        assert_eq!(landing(&settled), Some(Page::Plugins));
        // And once the plugins flag settles too, nothing is owed: the
        // landing is `None`, the row's own answer.
        let all_settled = Facts {
            summon_askable: false,
            suggestions_on: true,
            suggestions_settled: true,
            plugins_settled: true,
            ..Facts::default()
        };
        assert_eq!(landing(&all_settled), None);
        // Replay lists the askable pages: the summon page is out (the
        // fact), the plugins page rides as always-askable (its own R4
        // rule, 2026-12-01, after this chunk was written — the chunk's
        // acceptance row names [Suggestions], the list of its day).
        assert_eq!(
            pages(Origin::Replay, &facts),
            vec![Page::Suggestions, Page::Plugins]
        );
    }

    #[test]
    fn a_first_run_session_lands_on_the_extension_page_when_only_it_is_owed() {
        // The summon page settled on an earlier run, the Shell now
        // says askable: the landing is the extension page, and the
        // first run walks it, the suggestions page, and the plugins
        // page after it.
        let facts = Facts {
            summon_settled: true,
            extension_askable: true,
            ..Facts::default()
        };
        assert_eq!(landing(&facts), Some(Page::GnomeExtension));
        assert_eq!(
            pages(Origin::FirstRun, &facts),
            vec![Page::GnomeExtension, Page::Suggestions, Page::Plugins]
        );
    }

    #[test]
    fn a_late_page_joins_ahead_of_the_cursor() {
        // The wizard stands on the summon page when the Shell's answer
        // lands: the page enters after it and the cursor does not move
        // (R6).
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        assert_eq!(session.current(), Some(Page::SummonKey));
        assert!(
            session.join(Page::GnomeExtension, &Facts::default()),
            "the page joins"
        );
        assert_eq!(
            session.current(),
            Some(Page::SummonKey),
            "the cursor does not move"
        );
        assert_eq!(
            session.pages().collect::<Vec<_>>(),
            vec![
                Page::SummonKey,
                Page::GnomeExtension,
                Page::Suggestions,
                Page::Plugins
            ]
        );
        assert_eq!(
            session.state_of(Page::GnomeExtension),
            Some(&PageState::Open)
        );

        // The slot's state comes from the facts at join time: a page
        // whose flag is already set joins settled-earlier (PW1) — the
        // replay walk shows only askable pages, so it is absent here
        // until the look answers.
        let settled = Facts {
            extension_settled: true,
            ..Facts::default()
        };
        let mut replay = Session::new(Origin::Replay, &settled);
        assert_eq!(
            replay.pages().collect::<Vec<_>>(),
            vec![Page::SummonKey, Page::Suggestions, Page::Plugins]
        );
        assert!(replay.join(Page::GnomeExtension, &settled));
        assert_eq!(
            replay.state_of(Page::GnomeExtension),
            Some(&PageState::SettledEarlier)
        );
    }

    #[test]
    fn a_late_page_shows_when_the_answer_lands_on_the_final_page() {
        // The final page counts as after every question page: the
        // answer that lands there joins the page before it and shows
        // it (R6).
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        session.forward();
        session.forward();
        session.forward();
        assert!(session.at_tail(), "the wizard stands on the final page");
        assert!(session.join(Page::GnomeExtension, &Facts::default()));
        assert_eq!(
            session.current(),
            Some(Page::GnomeExtension),
            "the page is current"
        );
        assert!(!session.at_tail());
    }

    #[test]
    fn a_late_page_never_joins_the_summon_only_origin() {
        // PE7: a summon-only wizard never takes a page; an offer that
        // lands while one stands is dropped.
        let mut session = Session::new(Origin::SummonKey, &Facts::default());
        assert!(!session.join(Page::GnomeExtension, &Facts::default()));
        assert_eq!(session.pages().collect::<Vec<_>>(), vec![Page::SummonKey]);
    }

    #[test]
    fn a_page_already_in_the_session_does_not_join_twice() {
        let facts = Facts {
            extension_askable: true,
            ..Facts::default()
        };
        let mut session = Session::new(Origin::Replay, &facts);
        assert!(
            !session.join(Page::GnomeExtension, &facts),
            "the walk already holds the page"
        );
        assert_eq!(
            session.pages().collect::<Vec<_>>(),
            vec![
                Page::SummonKey,
                Page::GnomeExtension,
                Page::Suggestions,
                Page::Plugins
            ]
        );
    }

    #[test]
    fn the_final_page_names_the_extension_pages_outcome() {
        let facts = Facts {
            extension_askable: true,
            ..Facts::default()
        };
        let mut turn_on = Session::new(Origin::FirstRun, &Facts::default());
        assert!(turn_on.join(Page::GnomeExtension, &facts));
        turn_on.forward();
        assert_eq!(turn_on.current(), Some(Page::GnomeExtension));
        turn_on.complete(Answer::ExtensionTurnOn);
        assert_eq!(
            turn_on.outcome_lines(),
            vec![
                "Summon key: skipped",
                "GNOME extension: turn-on requested",
                "Suggestions: off",
                "Plugins: nothing to set up"
            ]
        );

        let mut skipped = Session::new(Origin::FirstRun, &Facts::default());
        assert!(skipped.join(Page::GnomeExtension, &facts));
        skipped.forward();
        skipped.forward();
        skipped.forward();
        assert_eq!(
            skipped.outcome_lines(),
            vec![
                "Summon key: skipped",
                "GNOME extension: skipped",
                "Suggestions: off",
                "Plugins: nothing to set up"
            ]
        );

        let settled = Facts {
            extension_askable: true,
            extension_settled: true,
            ..Facts::default()
        };
        let mut earlier = Session::new(Origin::Replay, &settled);
        earlier.forward();
        earlier.forward();
        earlier.forward();
        assert_eq!(
            earlier.outcome_lines(),
            vec![
                "Summon key: skipped",
                "GNOME extension: left as it was",
                "Suggestions: off",
                "Plugins: nothing to set up"
            ]
        );
    }

    #[test]
    fn the_landing_is_the_first_owed_page_or_nothing() {
        // The product of bound × settled: the summon page is owed in
        // one cell only — unbound and never answered. In the other
        // three cells the walk's first owed page is the suggestions
        // page's, whose question every boot owes until it is answered
        // or already on; nothing is owed only when every page holds.
        let cells = [
            (false, false, Some(Page::SummonKey)),
            (false, true, Some(Page::Suggestions)),
            (true, false, Some(Page::Suggestions)),
            (true, true, Some(Page::Suggestions)),
        ];
        for (bound, settled, owed) in cells {
            let facts = Facts {
                summon_bound: bound,
                summon_settled: settled,
                ..Facts::default()
            };
            assert_eq!(landing(&facts), owed, "bound={bound} settled={settled}");
        }
        let all_hold = Facts {
            summon_bound: true,
            summon_settled: true,
            suggestions_settled: true,
            plugins_settled: true,
            ..Facts::default()
        };
        assert_eq!(landing(&all_hold), None, "every page holds: nothing opens");
    }

    #[test]
    fn a_first_run_session_shows_every_owed_page_from_the_landing_on() {
        // The one summon-owed cell shows the landing page first; the
        // suggestions page follows it in every cell — its question is
        // owed until it is answered or already on, and only a settled
        // flag (or an on mode) takes it out of the walk — and the
        // plugins page follows that in every cell, owed until its flag.
        let cells = [
            (
                false,
                false,
                vec![Page::SummonKey, Page::Suggestions, Page::Plugins],
            ),
            (false, true, vec![Page::Suggestions, Page::Plugins]),
            (true, false, vec![Page::Suggestions, Page::Plugins]),
            (true, true, vec![Page::Suggestions, Page::Plugins]),
        ];
        for (bound, settled, shown) in cells {
            let facts = Facts {
                summon_bound: bound,
                summon_settled: settled,
                ..Facts::default()
            };
            assert_eq!(
                pages(Origin::FirstRun, &facts),
                shown,
                "bound={bound} settled={settled}"
            );
        }
        let settled_page = Facts {
            summon_settled: true,
            suggestions_settled: true,
            plugins_settled: true,
            ..Facts::default()
        };
        assert_eq!(
            pages(Origin::FirstRun, &settled_page),
            Vec::<Page>::new(),
            "every page answered earlier: nothing owed"
        );
    }

    #[test]
    fn a_replay_session_shows_an_askable_page_settled_or_not() {
        // "Run setup again" shows every askable page whatever the
        // facts: seen once means it may be asked again on purpose.
        for (bound, settled) in [(false, false), (false, true), (true, false), (true, true)] {
            let facts = Facts {
                summon_bound: bound,
                summon_settled: settled,
                ..Facts::default()
            };
            assert_eq!(
                pages(Origin::Replay, &facts),
                vec![Page::SummonKey, Page::Suggestions, Page::Plugins],
                "bound={bound} settled={settled}"
            );
        }
    }

    #[test]
    fn the_summon_only_origin_is_one_page_whatever_the_facts() {
        for (bound, settled) in [(false, false), (false, true), (true, false), (true, true)] {
            let facts = Facts {
                summon_bound: bound,
                summon_settled: settled,
                ..Facts::default()
            };
            assert_eq!(
                pages(Origin::SummonKey, &facts),
                vec![Page::SummonKey],
                "bound={bound} settled={settled}"
            );
        }
    }

    #[test]
    fn the_settled_write_is_the_pages_own_flag() {
        assert_eq!(
            Page::SummonKey.settled_write(),
            PlannedWrite::OnboardingDismissed(true)
        );
    }

    #[test]
    fn forward_settles_an_open_page_with_one_write_and_advances() {
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        assert_eq!(
            session.forward(),
            Some(PlannedWrite::OnboardingDismissed(true)),
            "the press settles the page with its one write"
        );
        assert_eq!(
            session.state_of(Page::SummonKey),
            Some(&PageState::Answered(Answer::Skipped))
        );
        assert_eq!(
            session.current(),
            Some(Page::Suggestions),
            "the cursor advanced to the walk's next page"
        );
        session.forward();
        session.forward();
        assert!(session.at_tail());
    }

    #[test]
    fn forward_on_a_settled_page_advances_and_writes_nothing() {
        // Settled earlier: replay stands on a page already answered.
        let earlier = Facts {
            summon_settled: true,
            ..Facts::default()
        };
        let mut replay = Session::new(Origin::Replay, &earlier);
        assert_eq!(
            replay.state_of(Page::SummonKey),
            Some(&PageState::SettledEarlier)
        );
        assert_eq!(
            replay.forward(),
            None,
            "a settled-earlier page is never rewritten (PW1)"
        );
        assert_eq!(replay.current(), Some(Page::Suggestions));
        replay.forward();
        replay.forward();
        assert!(replay.at_tail());

        // Answered in this session: the confirmation stays on the
        // page, and the next forward advances without a second write.
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        session.confirm(Answer::SummonSetByHand);
        assert_eq!(
            session.state_of(Page::SummonKey),
            Some(&PageState::Answered(Answer::SummonSetByHand))
        );
        assert!(!session.at_tail(), "the confirmation stays on the page");
        assert_eq!(
            session.forward(),
            None,
            "an answered page is never rewritten (PW1)"
        );
        assert!(!session.at_tail(), "the walk continues on its next page");
        session.forward();
        session.forward();
        assert!(session.at_tail());
    }

    #[test]
    fn the_forward_button_reads_skip_on_first_run_and_next_once_settled_or_in_replay() {
        let mut fresh = Session::new(Origin::FirstRun, &Facts::default());
        assert_eq!(fresh.forward_label(), Some("Skip"));
        fresh.forward();
        assert_eq!(
            fresh.forward_label(),
            Some("Skip"),
            "the walk's next open page reads Skip on first run too"
        );
        fresh.forward();
        assert_eq!(
            fresh.forward_label(),
            Some("Skip"),
            "and the walk's last open page, the plugins page, reads Skip too"
        );
        fresh.forward();
        assert_eq!(fresh.forward_label(), None, "no forward button at the tail");

        let settled = Facts {
            summon_settled: true,
            ..Facts::default()
        };
        let replay = Session::new(Origin::Replay, &settled);
        assert_eq!(
            replay.forward_label(),
            Some("Next"),
            "replay reads Next even over a settled-earlier page"
        );

        let mut answered = Session::new(Origin::FirstRun, &Facts::default());
        answered.confirm(Answer::SummonSetByHand);
        assert_eq!(
            answered.forward_label(),
            Some("Next"),
            "Next once the page is settled"
        );

        let only = Session::new(Origin::SummonKey, &Facts::default());
        assert_eq!(
            only.forward_label(),
            None,
            "the summon-only origin has no forward button"
        );
    }

    #[test]
    fn a_completing_press_records_its_answer_and_advances() {
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        assert_eq!(
            session.complete(Answer::SummonSetByHand),
            Some(PlannedWrite::OnboardingDismissed(true)),
            "an open page's press answers the flag's write"
        );
        assert_eq!(
            session.state_of(Page::SummonKey),
            Some(&PageState::Answered(Answer::SummonSetByHand))
        );
        assert_eq!(
            session.current(),
            Some(Page::Suggestions),
            "the press advanced to the walk's next page"
        );
        session.forward();
        session.forward();
        assert!(session.at_tail());
    }

    #[test]
    fn the_inline_confirmation_settles_the_page_and_stays_on_it() {
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        assert_eq!(
            session.confirm(Answer::SummonConfirmed("F12".into())),
            Some(PlannedWrite::OnboardingDismissed(true))
        );
        assert_eq!(
            session.state_of(Page::SummonKey),
            Some(&PageState::Answered(Answer::SummonConfirmed("F12".into())))
        );
        assert!(!session.at_tail(), "the session stays on the page");
    }

    #[test]
    fn back_returns_to_the_previous_page_and_writes_nothing() {
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        session.forward();
        session.forward();
        session.forward();
        assert!(session.at_tail());
        assert!(
            session.back(),
            "back moves from the final page to the last question page"
        );
        assert!(session.back(), "back moves on through the walk");
        assert!(session.back(), "back moves on through the walk");
        assert_eq!(session.current(), Some(Page::SummonKey));
        assert_eq!(
            session.state_of(Page::SummonKey),
            Some(&PageState::Answered(Answer::Skipped)),
            "a page settled earlier stays settled"
        );
        assert!(!session.back(), "back from the first page does not move");
    }

    #[test]
    fn back_is_offered_only_from_the_second_page_on() {
        let fresh = Session::new(Origin::FirstRun, &Facts::default());
        assert!(!fresh.can_back(), "no back on the first page");
        let mut advanced = fresh;
        advanced.forward();
        assert!(
            advanced.can_back(),
            "back is offered on the final page (assumption 10)"
        );
    }

    #[test]
    fn the_final_page_names_each_pages_outcome() {
        let mut confirmed = Session::new(Origin::FirstRun, &Facts::default());
        confirmed.confirm(Answer::SummonConfirmed("F12".into()));
        assert_eq!(
            confirmed.outcome_lines(),
            vec![
                "Summon key: F12".to_string(),
                "Suggestions: off".to_string(),
                "Plugins: nothing to set up".to_string()
            ],
            "the chord the page confirmed"
        );

        let mut by_hand = Session::new(Origin::FirstRun, &Facts::default());
        by_hand.complete(Answer::SummonSetByHand);
        assert_eq!(
            by_hand.outcome_lines(),
            vec![
                "Summon key: set by hand".to_string(),
                "Suggestions: off".to_string(),
                "Plugins: nothing to set up".to_string()
            ]
        );

        let mut skipped = Session::new(Origin::FirstRun, &Facts::default());
        skipped.forward();
        assert_eq!(
            skipped.outcome_lines(),
            vec![
                "Summon key: skipped".to_string(),
                "Suggestions: off".to_string(),
                "Plugins: nothing to set up".to_string()
            ]
        );

        let earlier = Facts {
            summon_settled: true,
            ..Facts::default()
        };
        let replay = Session::new(Origin::Replay, &earlier);
        assert_eq!(
            replay.outcome_lines(),
            vec![
                "Summon key: left as it was".to_string(),
                "Suggestions: off".to_string(),
                "Plugins: nothing to set up".to_string()
            ],
            "a page settled on an earlier run and not answered again (PW3)"
        );
    }

    #[test]
    fn the_indicator_holds_one_item_per_page_and_one_for_the_final_page() {
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        assert_eq!(
            session.indicator(),
            vec!["Summon key", "Suggestions", "Plugins", "Done"]
        );
        assert_eq!(session.indicator_index(), 0, "the summon page selected");
        session.forward();
        assert_eq!(
            session.indicator_index(),
            1,
            "the suggestions page selected after Skip"
        );
        session.forward();
        assert_eq!(
            session.indicator_index(),
            2,
            "the plugins page selected after the second Skip"
        );
        session.forward();
        assert_eq!(
            session.indicator_index(),
            3,
            "the final page selected after the walk"
        );
    }

    #[test]
    fn the_start_at_login_page_is_owed_iff_askable_off_and_unsettled() {
        for askable in [false, true] {
            for on in [false, true] {
                for settled in [false, true] {
                    let facts = Facts {
                        start_at_login_askable: askable,
                        start_at_login_on: on,
                        start_at_login_settled: settled,
                        ..Facts::default()
                    };
                    assert_eq!(
                        Page::StartWithWindows.satisfied(&facts),
                        on,
                        "satisfied: askable={askable} on={on} settled={settled}"
                    );
                    assert_eq!(
                        Page::StartWithWindows.owed(&facts),
                        askable && !on && !settled,
                        "owed: askable={askable} on={on} settled={settled}"
                    );
                }
            }
        }
    }

    #[test]
    fn macos_and_windows_walk_omits_summon_and_skips_login_when_already_on() {
        let fresh = Facts {
            summon_askable: false,
            extension_askable: false,
            start_at_login_askable: true,
            ..Facts::default()
        };
        assert_eq!(
            pages(Origin::FirstRun, &fresh),
            vec![Page::Suggestions, Page::Plugins, Page::StartWithWindows]
        );

        let already_on = Facts {
            start_at_login_on: true,
            ..fresh
        };
        assert_eq!(
            pages(Origin::FirstRun, &already_on),
            vec![Page::Suggestions, Page::Plugins]
        );

        for on in [false, true] {
            for settled in [false, true] {
                let facts = Facts {
                    start_at_login_on: on,
                    start_at_login_settled: settled,
                    ..fresh
                };
                assert_eq!(
                    pages(Origin::Replay, &facts),
                    vec![Page::Suggestions, Page::Plugins, Page::StartWithWindows],
                    "replay always includes every askable page: on={on} settled={settled}"
                );
            }
        }
    }

    #[test]
    fn the_final_page_names_the_start_at_login_outcome() {
        let label = Page::StartWithWindows.label();
        let on_line = format!("{label}: on");
        let off_line = format!("{label}: off");
        let base = Facts {
            summon_askable: false,
            suggestions_settled: true,
            plugins_settled: true,
            start_at_login_askable: true,
            ..Facts::default()
        };

        let mut confirm_on = Session::new(Origin::FirstRun, &base);
        confirm_on.complete(Answer::StartAtLogin(true));
        assert_eq!(confirm_on.outcome_lines(), vec![on_line.clone()]);

        let mut confirm_off = Session::new(Origin::FirstRun, &base);
        confirm_off.complete(Answer::StartAtLogin(false));
        assert_eq!(confirm_off.outcome_lines(), vec![off_line.clone()]);

        let mut skip_off = Session::new(Origin::FirstRun, &base);
        skip_off.forward();
        assert_eq!(skip_off.outcome_lines(), vec![off_line.clone()]);

        let replay_unsettled_on = Facts {
            start_at_login_on: true,
            ..base
        };
        let mut skip_on = Session::new(Origin::Replay, &replay_unsettled_on);
        skip_on.forward();
        skip_on.forward();
        skip_on.forward();
        assert_eq!(
            skip_on.outcome_lines(),
            vec![
                "Suggestions: off".to_string(),
                "Plugins: nothing to set up".to_string(),
                on_line.clone(),
            ]
        );

        let settled_on = Facts {
            start_at_login_on: true,
            start_at_login_settled: true,
            ..base
        };
        let earlier_on = Session::new(Origin::Replay, &settled_on);
        assert_eq!(
            earlier_on.outcome_lines(),
            vec![
                "Suggestions: off".to_string(),
                "Plugins: nothing to set up".to_string(),
                on_line,
            ]
        );

        let settled_off = Facts {
            start_at_login_on: false,
            start_at_login_settled: true,
            ..base
        };
        let earlier_off = Session::new(Origin::Replay, &settled_off);
        assert_eq!(
            earlier_off.outcome_lines(),
            vec![
                "Suggestions: off".to_string(),
                "Plugins: nothing to set up".to_string(),
                off_line,
            ]
        );
    }

    #[test]
    fn start_at_login_label_names_macos_and_windows() {
        assert_eq!(start_at_login_label(true), "Start at login");
        assert_eq!(start_at_login_label(false), "Start with Windows");
        assert_eq!(
            Page::StartWithWindows.label(),
            start_at_login_label(cfg!(target_os = "macos"))
        );
        // The delegation itself is a build-host's word away from
        // being observable: a Linux run reads the Windows label
        // with or without it, and macOS only lints. The source is
        // where the delegation is pinned.
        let source = include_str!("onboarding.rs");
        let label = source
            .split("pub fn label(self)")
            .nth(1)
            .expect("the pages' label")
            .split("\n    }")
            .next()
            .expect("the label's own body");
        assert!(
            label.contains("start_at_login_label(cfg!(target_os = \"macos\"))"),
            "the login page's label delegates to the platform helper:\n{label}"
        );
    }

    #[test]
    fn the_summon_only_origin_ends_after_its_page_and_shows_no_final_page() {
        let mut session = Session::new(Origin::SummonKey, &Facts::default());
        assert!(!session.shows_final());
        assert!(!session.ended());
        session.forward();
        assert!(session.at_tail());
        assert!(
            !session.shows_final(),
            "no final page in the summon-only origin"
        );
        assert!(session.ended(), "the window closes instead");
    }
}
