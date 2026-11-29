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
}

/// The wizard's pages in their walk order (R12) — the cold boot walks
/// them front to back, and the declaration order is that order.
pub const PAGES: &[Page] = &[Page::SummonKey];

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
pub struct Facts {
    /// Whether a COSMIC custom shortcut summoning this binary is on
    /// disk — the Global row's own snapshot.
    pub summon_bound: bool,
    /// Whether the summon page was answered on an earlier run (R9):
    /// the `onboarding_dismissed` flag.
    pub summon_settled: bool,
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
    /// page is always askable (R7: it is answered on every desktop).
    pub fn askable(self, _facts: &Facts) -> bool {
        let Self::SummonKey = self;
        true
    }

    /// Whether its outcome already holds without the wizard: a bound
    /// COSMIC key satisfies the summon page without writing (R9).
    pub fn satisfied(self, facts: &Facts) -> bool {
        let Self::SummonKey = self;
        facts.summon_bound
    }

    /// Whether it was answered on an earlier run — one config flag per
    /// page (R3).
    pub fn settled(self, facts: &Facts) -> bool {
        let Self::SummonKey = self;
        facts.summon_settled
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
        let Self::SummonKey = self;
        PlannedWrite::OnboardingDismissed(true)
    }

    /// The step indicator's label, the pages' own (PW4).
    pub fn label(self) -> &'static str {
        let Self::SummonKey = self;
        "Summon key"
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
        }
    }

    /// Where the session was opened from.
    pub fn origin(&self) -> Origin {
        self.origin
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
                // An open page cannot stand at the final page — a page
                // is passed only by an answer — so this arm answers
                // the skipped line; it is unreachable.
                PageState::Answered(Answer::Skipped) | PageState::Open => {
                    format!("{}: skipped", slot.page.label())
                }
                PageState::SettledEarlier => {
                    format!("{}: left as it was", slot.page.label())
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
        assert_eq!(PAGES, &[Page::SummonKey]);
    }

    #[test]
    fn the_landing_is_the_first_owed_page_or_nothing() {
        // The product of bound × settled: the summon page is owed in
        // one cell only — unbound and never answered.
        let cells = [
            (false, false, Some(Page::SummonKey)),
            (false, true, None),
            (true, false, None),
            (true, true, None),
        ];
        for (bound, settled, owed) in cells {
            let facts = Facts {
                summon_bound: bound,
                summon_settled: settled,
            };
            assert_eq!(landing(&facts), owed, "bound={bound} settled={settled}");
        }
    }

    #[test]
    fn a_first_run_session_shows_every_owed_page_from_the_landing_on() {
        // The one owed cell shows the landing page and every later
        // owed page; the other three cells owe nothing and show none.
        let cells = [
            (false, false, vec![Page::SummonKey]),
            (false, true, Vec::<Page>::new()),
            (true, false, Vec::<Page>::new()),
            (true, true, Vec::<Page>::new()),
        ];
        for (bound, settled, shown) in cells {
            let facts = Facts {
                summon_bound: bound,
                summon_settled: settled,
            };
            assert_eq!(
                pages(Origin::FirstRun, &facts),
                shown,
                "bound={bound} settled={settled}"
            );
        }
    }

    #[test]
    fn a_replay_session_shows_an_askable_page_settled_or_not() {
        // "Run setup again" shows every askable page whatever the
        // facts: seen once means it may be asked again on purpose.
        for (bound, settled) in [(false, false), (false, true), (true, false), (true, true)] {
            let facts = Facts {
                summon_bound: bound,
                summon_settled: settled,
            };
            assert_eq!(
                pages(Origin::Replay, &facts),
                vec![Page::SummonKey],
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
        assert!(session.at_tail(), "the cursor advanced past the page");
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
        assert!(session.at_tail());
    }

    #[test]
    fn the_forward_button_reads_skip_on_first_run_and_next_once_settled_or_in_replay() {
        let mut fresh = Session::new(Origin::FirstRun, &Facts::default());
        assert_eq!(fresh.forward_label(), Some("Skip"));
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
        assert!(session.at_tail(), "the press advances");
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
        assert!(session.at_tail());
        assert!(
            session.back(),
            "back moves from the final page to the last question page"
        );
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
            vec!["Summon key: F12".to_string()],
            "the chord the page confirmed"
        );

        let mut by_hand = Session::new(Origin::FirstRun, &Facts::default());
        by_hand.complete(Answer::SummonSetByHand);
        assert_eq!(
            by_hand.outcome_lines(),
            vec!["Summon key: set by hand".to_string()]
        );

        let mut skipped = Session::new(Origin::FirstRun, &Facts::default());
        skipped.forward();
        assert_eq!(
            skipped.outcome_lines(),
            vec!["Summon key: skipped".to_string()]
        );

        let earlier = Facts {
            summon_settled: true,
            ..Facts::default()
        };
        let replay = Session::new(Origin::Replay, &earlier);
        assert_eq!(
            replay.outcome_lines(),
            vec!["Summon key: left as it was".to_string()],
            "a page settled on an earlier run and not answered again (PW3)"
        );
    }

    #[test]
    fn the_indicator_holds_one_item_per_page_and_one_for_the_final_page() {
        let mut session = Session::new(Origin::FirstRun, &Facts::default());
        assert_eq!(session.indicator(), vec!["Summon key", "Done"]);
        assert_eq!(session.indicator_index(), 0, "the summon page selected");
        session.forward();
        assert_eq!(
            session.indicator_index(),
            1,
            "the final page selected after Skip"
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
