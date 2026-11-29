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
}
