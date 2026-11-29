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
}

/// The wizard's pages in their walk order (R12) — the cold boot walks
/// them front to back, and the declaration order is that order.
pub const PAGES: &[Page] = &[Page::SummonKey, Page::GnomeExtension, Page::Suggestions];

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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the facts are the world's six independent answers, gathered shell-side; a state machine would misstate them"
)]
pub struct Facts {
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
    /// page is always askable (R7: it is answered on every desktop);
    /// so is the suggestions page (onboarding-autocomplete R8: "Run
    /// setup again" shows it whatever the facts).
    pub fn askable(self, facts: &Facts) -> bool {
        match self {
            // R7 here; R8 (onboarding-autocomplete) for the walk's
            // third page.
            Self::SummonKey | Self::Suggestions => true,
            // R2: only what the Shell said in this process.
            Self::GnomeExtension => facts.extension_askable,
        }
    }

    /// Whether its outcome already holds without the wizard: a bound
    /// COSMIC key satisfies the summon page without writing (R9); the
    /// global mode being `Rich` satisfies the suggestions page without
    /// writing (onboarding-autocomplete R5 — it is never offered while
    /// the mode is already on).
    pub fn satisfied(self, facts: &Facts) -> bool {
        match self {
            Self::SummonKey => facts.summon_bound,
            // Never by itself: an extension already on is settled by
            // the boot's Retire arm (onboarding-extension R5).
            Self::GnomeExtension => false,
            Self::Suggestions => facts.suggestions_on,
        }
    }

    /// Whether it was answered on an earlier run — one config flag per
    /// page (R3).
    pub fn settled(self, facts: &Facts) -> bool {
        match self {
            Self::SummonKey => facts.summon_settled,
            Self::GnomeExtension => facts.extension_settled,
            Self::Suggestions => facts.suggestions_settled,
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
        }
    }

    /// The step indicator's label, the pages' own (PW4).
    pub fn label(self) -> &'static str {
        match self {
            Self::SummonKey => "Summon key",
            Self::GnomeExtension => "GNOME extension",
            Self::Suggestions => "Suggestions",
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
        }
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
        if self.origin == Origin::SummonKey || self.slots.iter().any(|slot| slot.page == page) {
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
            .map(|slot| match &slot.state {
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
                // An open page cannot stand at the final page — a page
                // is passed only by an answer — so this arm answers
                // the skipped line; it is unreachable. The suggestions
                // page's line reads off (PA3): the mode stayed off.
                PageState::Answered(Answer::Skipped) | PageState::Open => {
                    let word = if slot.page == Page::Suggestions {
                        "off"
                    } else {
                        "skipped"
                    };
                    format!("{}: {word}", slot.page.label())
                }
                PageState::SettledEarlier => {
                    // PA3: the suggestions line follows the mode at
                    // open; every other page reads "left as it was".
                    let word = match slot.page {
                        Page::Suggestions if self.suggestions_on => "on",
                        Page::Suggestions => "off",
                        _ => "left as it was",
                    };
                    format!("{}: {word}", slot.page.label())
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_stand_in_the_wizards_order() {
        // R3 (onboarding-autocomplete): the walk's third question page
        // follows the extension page's.
        assert_eq!(
            PAGES,
            &[Page::SummonKey, Page::GnomeExtension, Page::Suggestions]
        );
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
        // there): only the summon and suggestions pages are always
        // askable.
        for on in [false, true] {
            for settled in [false, true] {
                let facts = Facts {
                    suggestions_on: on,
                    suggestions_settled: settled,
                    ..Facts::default()
                };
                assert_eq!(
                    pages(Origin::Replay, &facts),
                    vec![Page::SummonKey, Page::Suggestions],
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
            vec!["Summon key: skipped", "Suggestions: on"]
        );

        let mut skipped = Session::new(Origin::FirstRun, &Facts::default());
        skipped.forward();
        skipped.forward();
        assert_eq!(
            skipped.outcome_lines(),
            vec!["Summon key: skipped", "Suggestions: off"]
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
            vec!["Summon key: skipped", "Suggestions: on"]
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
            vec!["Summon key: skipped", "Suggestions: off"]
        );
    }

    #[test]
    fn a_late_page_inserts_nothing_once_a_later_page_is_current() {
        // PA5, closing the extension chunk's deferred arm: in replay
        // over a Shell-silent boot the walk is summon then
        // suggestions; Next stands the cursor on the suggestions page,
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
            vec![Page::SummonKey, Page::Suggestions],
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
                vec![Page::SummonKey, Page::GnomeExtension, Page::Suggestions]
            } else {
                vec![Page::SummonKey, Page::Suggestions]
            };
            assert_eq!(pages(Origin::Replay, &facts), expected, "askable={askable}");
        }
    }

    #[test]
    fn a_first_run_session_lands_on_the_extension_page_when_only_it_is_owed() {
        // The summon page settled on an earlier run, the Shell now
        // says askable: the landing is the extension page, and the
        // first run walks it and the suggestions page after it.
        let facts = Facts {
            summon_settled: true,
            extension_askable: true,
            ..Facts::default()
        };
        assert_eq!(landing(&facts), Some(Page::GnomeExtension));
        assert_eq!(
            pages(Origin::FirstRun, &facts),
            vec![Page::GnomeExtension, Page::Suggestions]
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
            vec![Page::SummonKey, Page::GnomeExtension, Page::Suggestions]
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
            vec![Page::SummonKey, Page::Suggestions]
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
            vec![Page::SummonKey, Page::GnomeExtension, Page::Suggestions]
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
                "Suggestions: off"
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
                "Suggestions: off"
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
                "Suggestions: off"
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
            ..Facts::default()
        };
        assert_eq!(landing(&all_hold), None, "every page holds: nothing opens");
    }

    #[test]
    fn a_first_run_session_shows_every_owed_page_from_the_landing_on() {
        // The one summon-owed cell shows the landing page first; the
        // suggestions page follows it in every cell — its question is
        // owed until it is answered or already on, and only a settled
        // flag (or an on mode) takes it out of the walk.
        let cells = [
            (false, false, vec![Page::SummonKey, Page::Suggestions]),
            (false, true, vec![Page::Suggestions]),
            (true, false, vec![Page::Suggestions]),
            (true, true, vec![Page::Suggestions]),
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
                vec![Page::SummonKey, Page::Suggestions],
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
        assert!(session.at_tail());
        assert!(
            session.back(),
            "back moves from the final page to the last question page"
        );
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
                "Suggestions: off".to_string()
            ],
            "the chord the page confirmed"
        );

        let mut by_hand = Session::new(Origin::FirstRun, &Facts::default());
        by_hand.complete(Answer::SummonSetByHand);
        assert_eq!(
            by_hand.outcome_lines(),
            vec![
                "Summon key: set by hand".to_string(),
                "Suggestions: off".to_string()
            ]
        );

        let mut skipped = Session::new(Origin::FirstRun, &Facts::default());
        skipped.forward();
        assert_eq!(
            skipped.outcome_lines(),
            vec![
                "Summon key: skipped".to_string(),
                "Suggestions: off".to_string()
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
                "Suggestions: off".to_string()
            ],
            "a page settled on an earlier run and not answered again (PW3)"
        );
    }

    #[test]
    fn the_indicator_holds_one_item_per_page_and_one_for_the_final_page() {
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        assert_eq!(
            session.indicator(),
            vec!["Summon key", "Suggestions", "Done"]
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
            "the final page selected after the walk"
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
