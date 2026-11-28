// SPDX-License-Identifier: GPL-3.0-only

//! The host-owned panel containers (panel-containers spec): named
//! regions the shell declares and positions — the fixed-workbench
//! moment. Two kinds: an edge rail per side (the dormant seam
//! `panel-slot` docks into, config-gated off until a tenant lands)
//! and overlay panels (the images panel's genus). Pure state: the
//! shell owns the transitions, this module pins them headless. No
//! plugin surface lives here — `panel-slot` registers views into
//! these once the containers stand.

/// The edge an edge-rail container rides.
// PC1 ships the model whole, unwired (the chunk's own task law);
// PC2's re-parent and PC3's rail consume these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailEdge {
    Right,
}

/// The rail's width floor — a rail the user cannot shrink into
/// nothing.
pub const MIN_RAIL_WIDTH: u32 = 160;

/// The rail's declared width — the shared per-edge memory's birth
/// value (panel-containers PC3); nothing resizes it until a tenant
/// needs to.
pub const DEFAULT_RAIL_WIDTH: u32 = 280;

/// The open state's focus-return claim: an opaque token the shell
/// maps to the real handle that held the keyboard at open. The
/// model carries it back at close — the shell hands the keyboard
/// there (the modal repairs' own shape, one abstraction up).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusClaim(pub String);

/// One edge-rail container: declared, sized by the shared per-edge
/// memory (the stood default — one memory per edge, not per
/// consumer), dormant until `panel-slot` fills it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeRail {
    pub edge: RailEdge,
    /// The rail's width in px — the edge's size memory, surviving
    /// open/close whole.
    pub width: u32,
}

/// One overlay panel's state (the images panel's genus): the open
/// door, the armed delete row (the single-arm seat — an armed pair
/// never survives a close), and the focus claim taken at open.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlayPanel {
    pub open: bool,
    pub armed: Option<std::path::PathBuf>,
    pub focus_claim: Option<FocusClaim>,
}

/// A host-owned panel container. Declared by the shell, never by a
/// script; `panel-slot` registers views into these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelContainer {
    Edge(EdgeRail),
    Overlay(OverlayPanel),
}

impl PanelContainer {
    /// The declared right rail at a width — PC3's dormant container,
    /// the shell's one construction of the Edge kind.
    pub fn right_rail(width: u32) -> Self {
        PanelContainer::Edge(EdgeRail {
            edge: RailEdge::Right,
            width: width.max(MIN_RAIL_WIDTH),
        })
    }

    /// The overlay's armed delete row, read-only (the render's
    /// cluster choice). `None` for a rail — no delete seat there.
    pub fn armed(&self) -> Option<&std::path::Path> {
        match self {
            PanelContainer::Overlay(overlay) => overlay.armed.as_deref(),
            PanelContainer::Edge(_) => None,
        }
    }

    /// The container's open door: an overlay that takes the keyboard
    /// records where it sat (`Some`); the images panel's genus never
    /// does (`None` — the pane keeps the keyboard under its veil). An
    /// edge rail's door is the config gate, never this transition.
    pub fn open(&mut self, claim: Option<FocusClaim>) {
        if let PanelContainer::Overlay(overlay) = self
            && !overlay.open
        {
            overlay.open = true;
            overlay.focus_claim = claim;
        }
    }

    /// The container's close door: the open drops, the armed pair
    /// dies with it (an armed pair never survives the close), and
    /// the focus claim comes back for the shell's handback. Closing
    /// a closed container returns nothing.
    pub fn close(&mut self) -> Option<FocusClaim> {
        match self {
            PanelContainer::Overlay(overlay) => {
                if !overlay.open {
                    return None;
                }
                overlay.open = false;
                overlay.armed = None;
                overlay.focus_claim.take()
            }
            PanelContainer::Edge(_) => None,
        }
    }

    /// Whether the container stands open (an overlay's door; an edge
    /// rail stands by its gate — never this model's).
    pub fn is_open(&self) -> bool {
        match self {
            PanelContainer::Overlay(overlay) => overlay.open,
            PanelContainer::Edge(_) => false,
        }
    }
}

impl EdgeRail {
    /// Resize the rail: the edge's memory, clamped to the floor.
    /// The memory survives open/close whole — there is no close for
    /// a rail, only the gate. Nothing calls it until a tenant needs
    /// a resize seam (panel-slot); the pin holds the clamp rule.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the resize seam waits for its tenant")
    )]
    pub fn resize(&mut self, width: u32) {
        self.width = width.max(MIN_RAIL_WIDTH);
    }

    /// The rail's width as the painter's px value — the u32 memory's
    /// one conversion, the cast's home.
    pub fn width_px(&self) -> f32 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a px width from a u32 memory: f32's mantissa is exact for any rail width"
        )]
        let px = self.width as f32;
        px
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The overlay's open→close round trip: the claim comes back,
    /// the armed pair dies with the close (the images panel's own
    /// rule), and the door shuts.
    #[test]
    fn an_overlay_close_returns_the_claim_and_kills_the_armed_pair() {
        let mut panel = PanelContainer::Overlay(OverlayPanel::default());
        panel.open(Some(FocusClaim("pane-42".to_owned())));
        assert!(panel.is_open());
        if let PanelContainer::Overlay(overlay) = &mut panel {
            overlay.armed = Some(std::path::PathBuf::from("/tmp/a.png"));
        }
        let claim = panel.close().expect("an open panel closes");
        assert_eq!(claim, FocusClaim("pane-42".to_owned()));
        assert!(!panel.is_open());
        if let PanelContainer::Overlay(overlay) = &panel {
            assert!(overlay.armed.is_none(), "the armed pair never survives");
            assert!(overlay.focus_claim.is_none(), "the claim is spent");
        }
    }

    /// Closing a closed container returns nothing and changes
    /// nothing — the idempotent door.
    #[test]
    fn closing_a_closed_container_is_a_no_op() {
        let mut panel = PanelContainer::Overlay(OverlayPanel::default());
        assert!(panel.close().is_none());
        assert!(!panel.is_open());
    }

    /// Opening an open panel keeps the first claim — a re-open does
    /// not steal the keyboard's origin.
    #[test]
    fn reopening_keeps_the_first_claim() {
        let mut panel = PanelContainer::Overlay(OverlayPanel::default());
        panel.open(Some(FocusClaim("first".to_owned())));
        panel.open(Some(FocusClaim("second".to_owned())));
        let claim = panel.close().expect("still open");
        assert_eq!(claim, FocusClaim("first".to_owned()));
    }

    /// The rail's size memory: clamped to the floor, surviving
    /// whole — there is no close for a rail.
    #[test]
    fn the_rails_memory_clamps_and_survives() {
        let mut rail = PanelContainer::Edge(EdgeRail {
            edge: RailEdge::Right,
            width: 320,
        });
        assert!(!rail.is_open(), "a rail stands by its gate");
        if let PanelContainer::Edge(edge) = &mut rail {
            edge.resize(480);
        }
        if let PanelContainer::Edge(edge) = &rail {
            assert_eq!(edge.width, 480);
        }
        if let PanelContainer::Edge(edge) = &mut rail {
            edge.resize(10);
        }
        if let PanelContainer::Edge(edge) = &rail {
            assert_eq!(edge.width, MIN_RAIL_WIDTH, "the floor holds");
        }
        assert!(rail.close().is_none(), "a rail has no close door");
        if let PanelContainer::Edge(edge) = &rail {
            assert_eq!(edge.width, MIN_RAIL_WIDTH, "the memory survives");
        }
    }
}

// --- the rail's ask/drain state (panel-slot, PS2) ---

use dropterm::core::lua_host::{PanelAnswerRow, PanelViewRow};
use dropterm::core::slots::{PanelContent, PanelItem};
use std::collections::HashMap;

/// One laid section of the rail's view (panel-slot): the view's id,
/// its title, and its rows — each text row's painted runs with the
/// element id its press carries (the script-named `id`, else the
/// positional index as a string), each field as the answer gave it.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelSectionVm {
    pub id: String,
    pub title: String,
    pub rows: Vec<LaidItem>,
}

/// One laid row (panel-slot, style-engine SE4): the composed runs
/// beside the row's own style hooks — the `row` node's inputs, the
/// shell's resolve at the render seam.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidRow {
    /// The row's press id: the script-named `id`, else the
    /// positional index.
    pub press_id: String,
    pub runs: Vec<dropterm::core::status::BandScriptRunVm>,
    /// The row's class hook, whole (the shell splits at resolve).
    pub class: Option<String>,
    /// The row's numeric event id — the `#id`'s string form.
    pub id: Option<u32>,
    /// The row's inline declarations.
    pub style: Vec<dropterm::core::style_engine::Declaration>,
}

/// One laid entry of a view's rows (panel-controls spec): a text row,
/// the press target, or a field, laid as the answer gave it. A field
/// composes no runs and carries no press id: it is no button, and its
/// events name it by its own id.
#[derive(Debug, Clone, PartialEq)]
pub enum LaidItem {
    Row(LaidRow),
    Field(dropterm::core::slots::PanelField),
}

/// The right rail's live state (panel-slot): the registry's sync rows
/// (the titled sections' truth), each view's last painted content
/// (the stale-degrade keeps priors), and the one cadence's
/// bookkeeping — the boot ask, the status-refresh pull, and the
/// interval, the stood default's triggers. Pure state: the shell
/// owns the sends, this pins the decisions headless.
#[derive(Debug, Default)]
pub struct PanelRail {
    views: Vec<PanelViewRow>,
    sections: HashMap<String, PanelContent>,
    token: u64,
    queried_at: Option<std::time::Instant>,
    dirty: bool,
    boot_armed: bool,
}

impl PanelRail {
    /// Apply a registry sync: the titled sections' truth. Vanished
    /// views' sections sweep; the sync arms the boot ask (the
    /// registry's first report is the rail's first reason to ask —
    /// the no-views report never fires).
    pub fn note_views(&mut self, views: Vec<PanelViewRow>) {
        let fresh = views != self.views;
        self.views = views;
        let ids: std::collections::HashSet<&str> =
            self.views.iter().map(|row| row.id.as_str()).collect();
        self.sections.retain(|id, _| ids.contains(id.as_str()));
        if fresh {
            self.boot_armed = true;
        }
    }

    /// The status-refresh pull's mark (the stood default's second
    /// trigger — one cadence with the segments').
    pub fn note_dirty(&mut self) {
        self.dirty = true;
    }

    /// The requery decision: an empty registry never fires; the boot
    /// ask, a drained dirty pull, or the interval past the last
    /// dispatch fires one ask — the token bumps and the clock
    /// stamps. Returns the dispatch's token for the send.
    pub fn requery_due(&mut self, now: std::time::Instant) -> Option<u64> {
        if self.views.is_empty() {
            return None;
        }
        let interval = dropterm::core::status::SCRIPT_QUERY_INTERVAL;
        let interval_due = self.queried_at.is_none_or(|at| now >= at + interval);
        if !self.boot_armed && !self.dirty && !interval_due {
            return None;
        }
        self.boot_armed = false;
        self.dirty = false;
        self.queried_at = Some(now);
        self.token += 1;
        Some(self.token)
    }

    /// The ask's view ids, in registration order.
    pub fn due_views(&self) -> Vec<String> {
        self.views.iter().map(|row| row.id.clone()).collect()
    }

    /// Apply a reply: a stale flag or a superseded token drops it
    /// whole; a nil clears that view's content this round (a fresh
    /// hide — the section renders nothing); an omitted id keeps its
    /// prior (the stale-degrade).
    pub fn apply_reply(&mut self, token: u64, stale: bool, rows: Vec<PanelAnswerRow>) {
        if stale || token != self.token {
            return;
        }
        for row in rows {
            match row.content {
                Some(content) => {
                    self.sections.insert(row.id, content);
                }
                None => {
                    self.sections.remove(&row.id);
                }
            }
        }
    }

    /// The press decision (panel-slot PS3): the row press's
    /// slot-event, `None` when the view is not registered — a
    /// reloaded-away view's press is the shell's one log line, the
    /// registry the truth about who answers.
    pub fn press_event(
        &self,
        view_id: &str,
        row_id: &str,
    ) -> Option<dropterm::core::slots::SlotEvent> {
        let registered = self.views.iter().any(|view| view.id == view_id);
        if !registered {
            return None;
        }
        Some(dropterm::core::slots::SlotEvent {
            surface: "panel".to_owned(),
            slot: view_id.to_owned(),
            element_id: row_id.to_owned(),
            kind: "press".to_owned(),
            request_id: None,
            value: None,
        })
    }

    /// The laid sections, in registration order: only views standing
    /// in the registry, only sections with content, each row's runs
    /// composed and its press id resolved (the script-named `id`,
    /// else the positional index).
    pub fn sections_laid(
        &self,
        engine: &dropterm::core::style_engine::StyleSet,
    ) -> Vec<PanelSectionVm> {
        self.views
            .iter()
            .filter_map(|view| {
                let content = self.sections.get(&view.id)?;
                let rows = match content {
                    PanelContent::Rows { rows } => rows,
                    PanelContent::Slot(slot) => {
                        // A Slot-shaped answer paints one section of
                        // its own text — one row.
                        let runs = dropterm::core::status::script_runs(slot, engine, None);
                        return Some(PanelSectionVm {
                            id: view.id.clone(),
                            title: view.title.clone(),
                            rows: vec![LaidItem::Row(LaidRow {
                                press_id: String::new(),
                                runs,
                                class: None,
                                id: None,
                                style: Vec::new(),
                            })],
                        });
                    }
                };
                let laid = rows
                    .iter()
                    .enumerate()
                    .map(|(index, item)| match item {
                        PanelItem::Row(row) => LaidItem::Row(LaidRow {
                            press_id: row
                                .id
                                .map_or_else(|| index.to_string(), |id| id.to_string()),
                            runs: dropterm::core::status::script_runs(
                                &dropterm::core::slots::SlotContent::Styled {
                                    spans: row.spans.clone(),
                                },
                                engine,
                                None,
                            ),
                            class: row.class.clone(),
                            id: row.id,
                            style: row.style.clone(),
                        }),
                        PanelItem::Field(field) => LaidItem::Field(field.clone()),
                    })
                    .collect();
                Some(PanelSectionVm {
                    id: view.id.clone(),
                    title: view.title.clone(),
                    rows: laid,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod rail_tests {
    use super::*;
    use dropterm::core::slots::{PanelField, Span};

    fn view(id: &str) -> PanelViewRow {
        PanelViewRow {
            id: id.to_owned(),
            title: id.to_owned(),
        }
    }

    /// The sync arms the boot ask; the ask's token bumps once; an
    /// empty registry never fires.
    #[test]
    fn the_boot_ask_fires_once_and_an_empty_registry_never() {
        let mut rail = PanelRail::default();
        assert!(
            rail.requery_due(std::time::Instant::now()).is_none(),
            "no views, no ask"
        );
        rail.note_views(vec![view("tasks")]);
        let token = rail
            .requery_due(std::time::Instant::now())
            .expect("the boot ask fires");
        assert_eq!(token, 1);
        assert!(
            rail.requery_due(std::time::Instant::now()).is_none(),
            "the boot ask is spent; the interval has not elapsed"
        );
        assert_eq!(rail.due_views(), vec!["tasks".to_owned()]);
    }

    /// The stale-degrade: a fresh answer replaces, a nil hides this
    /// round, an omitted id keeps its prior, and a stale or
    /// superseded reply drops whole.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one token/stale walk over one rail: the guards' whole shape in sequence"
    )]
    fn replies_apply_under_token_and_stale_guards() {
        use dropterm::core::slots::{SlotContent, Span};
        let mut rail = PanelRail::default();
        rail.note_views(vec![view("tasks")]);
        let token = rail
            .requery_due(std::time::Instant::now())
            .expect("the boot ask");
        // A stale reply drops whole — nothing stored.
        rail.apply_reply(
            token,
            true,
            vec![PanelAnswerRow {
                id: "tasks".to_owned(),
                content: Some(PanelContent::Slot(SlotContent::Text("stale".to_owned()))),
            }],
        );
        assert!(
            rail.sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .is_empty()
        );
        // A superseded token drops too.
        rail.apply_reply(
            token + 7,
            false,
            vec![PanelAnswerRow {
                id: "tasks".to_owned(),
                content: Some(PanelContent::Slot(SlotContent::Text(
                    "superseded".to_owned(),
                ))),
            }],
        );
        assert!(
            rail.sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .is_empty()
        );
        // The matching fresh reply lands.
        rail.apply_reply(
            token,
            false,
            vec![PanelAnswerRow {
                id: "tasks".to_owned(),
                content: Some(PanelContent::Slot(SlotContent::Text(
                    "three tasks".to_owned(),
                ))),
            }],
        );
        let laid = rail.sections_laid(&dropterm::core::style_engine::StyleSet::default());
        assert_eq!(laid.len(), 1);
        assert_eq!(laid[0].id, "tasks");
        assert_eq!(laid[0].rows.len(), 1);
        assert_eq!(text_row(&laid[0].rows[0]).runs[0].text, "three tasks");
        // The next trip hides it (nil): the section renders nothing.
        let next = rail
            .requery_due(std::time::Instant::now() + dropterm::core::status::SCRIPT_QUERY_INTERVAL);
        assert!(next.is_some(), "the interval fires");
        rail.apply_reply(
            next.expect("the token"),
            false,
            vec![PanelAnswerRow {
                id: "tasks".to_owned(),
                content: None,
            }],
        );
        assert!(
            rail.sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .is_empty(),
            "a nil hides this round"
        );
        // A fresh styled answer lays one row per spans row, with the
        // positional press ids.
        let again = rail.requery_due(
            std::time::Instant::now() + 2 * dropterm::core::status::SCRIPT_QUERY_INTERVAL,
        );
        rail.apply_reply(
            again.expect("the token"),
            false,
            vec![PanelAnswerRow {
                id: "tasks".to_owned(),
                content: Some(PanelContent::Rows {
                    rows: vec![
                        dropterm::core::slots::PanelItem::Row(dropterm::core::slots::PanelRow {
                            spans: vec![Span {
                                text: "one".to_owned(),
                                class: None,
                                id: None,
                                style: Vec::new(),
                            }],
                            id: Some(9),
                            class: None,
                            style: Vec::new(),
                        }),
                        dropterm::core::slots::PanelItem::Row(dropterm::core::slots::PanelRow {
                            spans: vec![Span {
                                text: "two".to_owned(),
                                class: None,
                                id: None,
                                style: Vec::new(),
                            }],
                            id: None,
                            class: None,
                            style: Vec::new(),
                        }),
                    ],
                }),
            }],
        );
        let laid = rail.sections_laid(&dropterm::core::style_engine::StyleSet::default());
        let rows: Vec<_> = laid[0].rows.iter().map(text_row).collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].press_id, "9", "the script-named id rides");
        assert_eq!(rows[1].press_id, "1", "the positional index stands in");
        assert_eq!(rows[0].runs[0].text, "one");
    }

    /// The press routing: a registered view's row press yields the
    /// exact slot-event payload; a reloaded-away view's press yields
    /// nothing — the shell's one line.
    #[test]
    fn the_press_event_names_the_registered_view_and_drops_the_gone() {
        let mut rail = PanelRail::default();
        assert!(
            rail.press_event("tasks", "0").is_none(),
            "an unregistered view's press is None"
        );
        rail.note_views(vec![view("tasks")]);
        let event = rail.press_event("tasks", "3").expect("registered");
        assert_eq!(
            event,
            dropterm::core::slots::SlotEvent {
                surface: "panel".to_owned(),
                slot: "tasks".to_owned(),
                element_id: "3".to_owned(),
                kind: "press".to_owned(),
                request_id: None,
                value: None,
            },
            "the payload's four keys, exactly"
        );
        rail.note_views(vec![view("git")]);
        assert!(
            rail.press_event("tasks", "3").is_none(),
            "the reload swept the seat — the press is the shell's line"
        );
    }

    /// A vanished view's section sweeps at the sync; the survivors
    /// keep their priors across the gap.
    #[test]
    fn a_vanished_view_sweeps_and_survivors_keep_their_priors() {
        use dropterm::core::slots::{PanelContent, SlotContent};
        let mut rail = PanelRail::default();
        rail.note_views(vec![view("a"), view("b")]);
        let token = rail.requery_due(std::time::Instant::now()).expect("asks");
        rail.apply_reply(
            token,
            false,
            vec![
                PanelAnswerRow {
                    id: "a".to_owned(),
                    content: Some(PanelContent::Slot(SlotContent::Text("a's".to_owned()))),
                },
                PanelAnswerRow {
                    id: "b".to_owned(),
                    content: Some(PanelContent::Slot(SlotContent::Text("b's".to_owned()))),
                },
            ],
        );
        rail.note_views(vec![view("a")]);
        let laid = rail.sections_laid(&dropterm::core::style_engine::StyleSet::default());
        assert_eq!(laid.len(), 1, "b's section swept with its seat");
        assert_eq!(laid[0].id, "a");
        assert_eq!(
            text_row(&laid[0].rows[0]).runs[0].text,
            "a's",
            "the survivor keeps"
        );
    }

    /// The text row an entry holds: every entry of these pins'
    /// answers is one.
    fn text_row(item: &LaidItem) -> &LaidRow {
        match item {
            LaidItem::Row(row) => row,
            LaidItem::Field(_) => panic!("the entry is a text row"),
        }
    }

    // --- the field entries in the lay (panel-controls, CTL1) ---

    /// A text row of one span, with the id the script named or none.
    fn text_item(text: &str, id: Option<u32>) -> PanelItem {
        PanelItem::Row(dropterm::core::slots::PanelRow {
            spans: vec![Span {
                text: text.to_owned(),
                class: None,
                id: None,
                style: Vec::new(),
            }],
            id,
            class: None,
            style: Vec::new(),
        })
    }

    /// A field row as a bare answer carries it.
    fn field_item(id: &str, placeholder: &str) -> PanelItem {
        PanelItem::Field(PanelField {
            field: id.to_owned(),
            placeholder: Some(placeholder.to_owned()),
            value: None,
            set: None,
        })
    }

    /// The lay keeps a field where the answer had it, as its own
    /// entry with no press id, and the positional press ids count it:
    /// a view with no field numbers its rows exactly as before.
    #[test]
    fn the_lay_keeps_a_field_where_the_answer_had_it_and_counts_it_in_the_press_ids() {
        let mut rail = PanelRail::default();
        rail.note_views(vec![view("search")]);
        let token = rail
            .requery_due(std::time::Instant::now())
            .expect("the boot ask");
        rail.apply_reply(
            token,
            false,
            vec![PanelAnswerRow {
                id: "search".to_owned(),
                content: Some(PanelContent::Rows {
                    rows: vec![
                        field_item("q", "Filter…"),
                        text_item("alpha", None),
                        field_item("go", "Jump to a number"),
                        text_item("bravo", None),
                    ],
                }),
            }],
        );
        let laid = rail.sections_laid(&dropterm::core::style_engine::StyleSet::default());
        let [section] = laid.as_slice() else {
            panic!("one section: {laid:?}");
        };
        assert_eq!(
            section.rows.len(),
            4,
            "one entry per answer row, in its order"
        );
        let [q, alpha, go, bravo] = section.rows.as_slice() else {
            panic!("four entries: {:?}", section.rows);
        };
        assert_eq!(
            q,
            &LaidItem::Field(PanelField {
                field: "q".to_owned(),
                placeholder: Some("Filter…".to_owned()),
                value: None,
                set: None,
            }),
            "the field lays as the answer gave it: no runs, no press id"
        );
        assert_eq!(
            go,
            &LaidItem::Field(PanelField {
                field: "go".to_owned(),
                placeholder: Some("Jump to a number".to_owned()),
                value: None,
                set: None,
            })
        );
        let (LaidItem::Row(alpha), LaidItem::Row(bravo)) = (alpha, bravo) else {
            panic!("the second and fourth entries are text rows");
        };
        assert_eq!(
            (alpha.press_id.as_str(), bravo.press_id.as_str()),
            ("1", "3"),
            "each field takes a place in the positional ids, so a text row after a field \
             numbers as the entry it is"
        );
        assert_eq!(alpha.runs[0].text, "alpha");
        assert_eq!(bravo.runs[0].text, "bravo");
    }
}

// --- the output channels (output-channels, OC2) ---

/// The most lines one channel keeps: a ring, the oldest leaving
/// first. The bound guards the rail's layout pass, which lays out
/// every kept line of every channel on each repaint.
pub const MAX_CHANNEL_LINES: usize = 200;

/// One output channel: a seat keyed by its plugin and its name,
/// holding its lines oldest first. The content lives in the shell,
/// never in the interpreter, so it survives every reload.
#[derive(Debug, Default, PartialEq, Eq)]
struct Channel {
    plugin: String,
    name: String,
    lines: Vec<String>,
}

/// The host-owned output channels (output-channels spec): one seat
/// per (plugin id, name), each a ring of at most
/// [`MAX_CHANNEL_LINES`] lines, kept in creation order. Pure state,
/// the `PanelRail` discipline beside it: the shell owns the drain and
/// the sweep, this pins the decisions headless.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OutputChannels {
    channels: Vec<Channel>,
    /// Whether a channel has already opened where the rail could not
    /// show it — the shell's notice is said once a session, and the
    /// store lives as long as the session.
    opened_unseen: bool,
}

/// One channel as the rail paints it ([`OutputChannels::sections`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputSection<'a> {
    /// The plugin that owns the channel.
    pub plugin: &'a str,
    /// The channel's slug, the section's title.
    pub name: &'a str,
    /// The channel's lines, oldest first.
    pub lines: &'a [String],
}

impl OutputChannels {
    /// Take the channel's seat. Idempotent: `true` when this call
    /// created the seat, `false` when it already stood.
    pub fn open(&mut self, plugin: &str, name: &str) -> bool {
        if self.channel(plugin, name).is_some() {
            return false;
        }
        self.channels.push(Channel {
            plugin: plugin.to_owned(),
            name: name.to_owned(),
            lines: Vec::new(),
        });
        true
    }

    /// Append one line. Past [`MAX_CHANNEL_LINES`] the oldest line
    /// leaves. A channel that does not stand takes nothing.
    pub fn line(&mut self, plugin: &str, name: &str, text: String) {
        let Some(channel) = self.channel(plugin, name) else {
            return;
        };
        if channel.lines.len() == MAX_CHANNEL_LINES {
            channel.lines.remove(0);
        }
        channel.lines.push(text);
    }

    /// Empty the channel. Its seat stands: a clear is not a close. A
    /// channel that does not stand changes nothing.
    pub fn clear(&mut self, plugin: &str, name: &str) {
        if let Some(channel) = self.channel(plugin, name) {
            channel.lines.clear();
        }
    }

    /// Drop every channel whose plugin is absent from
    /// `live_plugins`; returns how many left.
    pub fn sweep<'a>(&mut self, live_plugins: impl IntoIterator<Item = &'a str>) -> usize {
        let live: std::collections::HashSet<&str> = live_plugins.into_iter().collect();
        let before = self.channels.len();
        self.channels
            .retain(|channel| live.contains(channel.plugin.as_str()));
        before - self.channels.len()
    }

    /// Record that a channel opened where the rail could not show it;
    /// `true` the first time in this store's life.
    pub fn note_opened_unseen(&mut self) -> bool {
        let first = !self.opened_unseen;
        self.opened_unseen = true;
        first
    }

    /// The channels in creation order.
    pub fn sections(&self) -> impl Iterator<Item = OutputSection<'_>> {
        self.channels.iter().map(|channel| OutputSection {
            plugin: &channel.plugin,
            name: &channel.name,
            lines: channel.lines.as_slice(),
        })
    }

    fn channel(&mut self, plugin: &str, name: &str) -> Option<&mut Channel> {
        self.channels
            .iter_mut()
            .find(|channel| channel.plugin == plugin && channel.name == name)
    }
}

#[cfg(test)]
mod channel_tests {
    use super::*;

    /// The seats in creation order, each as (plugin, name).
    fn seats(store: &OutputChannels) -> Vec<(String, String)> {
        store
            .sections()
            .map(|section| (section.plugin.to_owned(), section.name.to_owned()))
            .collect()
    }

    /// One channel's lines, oldest first — `None` when no such
    /// channel stands.
    fn lines(store: &OutputChannels, plugin: &str, name: &str) -> Option<Vec<String>> {
        store
            .sections()
            .find(|section| section.plugin == plugin && section.name == name)
            .map(|section| section.lines.to_vec())
    }

    /// A channel opened is one seat; opened again it is the same
    /// seat, and only the first open says it created one.
    #[test]
    fn opening_twice_is_one_seat_and_only_the_first_open_creates_it() {
        let mut store = OutputChannels::default();
        assert!(seats(&store).is_empty(), "a fresh store holds no seat");
        assert!(
            store.open("toolkit", "build"),
            "the first open creates the seat"
        );
        assert!(
            !store.open("toolkit", "build"),
            "the second open finds the seat standing"
        );
        assert_eq!(
            seats(&store),
            vec![("toolkit".to_owned(), "build".to_owned())],
            "one seat, empty until its first line"
        );
        assert_eq!(
            lines(&store, "toolkit", "build"),
            Some(Vec::new()),
            "the section exists from creation, with no line"
        );
    }

    /// A channel is scoped to its plugin: two plugins may both open
    /// `build` and hold two channels apart.
    #[test]
    fn two_plugins_hold_the_same_named_channel_apart() {
        let mut store = OutputChannels::default();
        store.open("a", "build");
        store.open("b", "build");
        store.line("a", "build", "a's line".to_owned());
        store.line("b", "build", "b's line".to_owned());
        assert_eq!(
            seats(&store),
            vec![
                ("a".to_owned(), "build".to_owned()),
                ("b".to_owned(), "build".to_owned())
            ]
        );
        assert_eq!(
            lines(&store, "a", "build"),
            Some(vec!["a's line".to_owned()]),
            "a's line never reaches b's channel"
        );
        assert_eq!(
            lines(&store, "b", "build"),
            Some(vec!["b's line".to_owned()])
        );
    }

    /// Lines append in call order.
    #[test]
    fn lines_append_in_call_order() {
        let mut store = OutputChannels::default();
        store.open("toolkit", "build");
        store.line("toolkit", "build", "compile started".to_owned());
        store.line("toolkit", "build", "compile done in 12.4s".to_owned());
        store.line("toolkit", "build", "42".to_owned());
        assert_eq!(
            lines(&store, "toolkit", "build"),
            Some(vec![
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned(),
                "42".to_owned()
            ])
        );
    }

    /// The ring: a channel keeps its newest 200 lines, the oldest
    /// leaving first.
    #[test]
    fn the_201st_line_evicts_the_oldest() {
        let mut store = OutputChannels::default();
        store.open("toolkit", "build");
        for number in 1..=201 {
            store.line("toolkit", "build", number.to_string());
        }
        let kept = lines(&store, "toolkit", "build").expect("the channel stands");
        assert_eq!(kept.len(), MAX_CHANNEL_LINES, "the ring holds its bound");
        assert_eq!(kept[0], "2", "the first line left");
        assert_eq!(kept[MAX_CHANNEL_LINES - 1], "201", "the newest stays");
        store.line("toolkit", "build", "202".to_owned());
        let kept = lines(&store, "toolkit", "build").expect("the channel stands");
        assert_eq!(kept.len(), MAX_CHANNEL_LINES);
        assert_eq!(kept[0], "3", "the ring keeps turning");
        assert_eq!(kept[MAX_CHANNEL_LINES - 1], "202");
    }

    /// `clear` empties the channel; the seat stands and takes lines
    /// again.
    #[test]
    fn clear_empties_the_channel_and_the_seat_stands() {
        let mut store = OutputChannels::default();
        store.open("toolkit", "build");
        store.line("toolkit", "build", "first".to_owned());
        store.clear("toolkit", "build");
        assert_eq!(
            seats(&store),
            vec![("toolkit".to_owned(), "build".to_owned())],
            "clear is not a close"
        );
        assert_eq!(lines(&store, "toolkit", "build"), Some(Vec::new()));
        store.line("toolkit", "build", "after the clear".to_owned());
        assert_eq!(
            lines(&store, "toolkit", "build"),
            Some(vec!["after the clear".to_owned()]),
            "the channel writes on after a clear"
        );
    }

    /// A line or a clear for a channel that was never opened changes
    /// nothing: no seat, no line.
    #[test]
    fn a_line_or_clear_for_an_unopened_channel_changes_nothing() {
        let mut store = OutputChannels::default();
        store.line("toolkit", "build", "orphan".to_owned());
        store.clear("toolkit", "build");
        assert!(
            seats(&store).is_empty(),
            "no seat is created by a line: {:?}",
            seats(&store)
        );
    }

    /// The sweep drops only the channels whose plugin is gone, keeps
    /// the survivors' lines and order, and says how many left.
    #[test]
    fn the_sweep_drops_only_the_gone_plugins_channels() {
        let mut store = OutputChannels::default();
        for (plugin, name) in [
            ("a", "build"),
            ("b", "build"),
            ("a", "deploy"),
            ("c", "test"),
        ] {
            store.open(plugin, name);
            store.line(plugin, name, format!("{name}, by {plugin}"));
        }
        assert_eq!(store.sweep(["b", "c"]), 2, "a's two channels left");
        assert_eq!(
            seats(&store),
            vec![
                ("b".to_owned(), "build".to_owned()),
                ("c".to_owned(), "test".to_owned())
            ],
            "the survivors keep their seats and their creation order"
        );
        assert_eq!(
            lines(&store, "b", "build"),
            Some(vec!["build, by b".to_owned()]),
            "a survivor keeps its lines"
        );
        assert_eq!(
            store.sweep(["b", "c"]),
            0,
            "a sweep with nothing to drop is quiet"
        );
        assert_eq!(store.sweep([]), 2, "an empty scan sweeps everything");
    }

    /// A channel the sweep removed is not resurrected by a line or a
    /// clear that arrives late from the old interpreter.
    #[test]
    fn a_swept_channel_is_not_resurrected_by_a_late_line() {
        let mut store = OutputChannels::default();
        store.open("toolkit", "build");
        assert_eq!(store.sweep(["other"]), 1, "the plugin left the scan");
        store.line("toolkit", "build", "late".to_owned());
        store.clear("toolkit", "build");
        assert!(
            seats(&store).is_empty(),
            "a swept channel stays swept: {:?}",
            seats(&store)
        );
    }

    /// The unseen-open notice is the store's to say once: the first
    /// record answers `true`, every later one `false`.
    #[test]
    fn an_unseen_open_is_recorded_once() {
        let mut store = OutputChannels::default();
        assert!(
            store.note_opened_unseen(),
            "the first channel opening unseen is news"
        );
        assert!(
            !store.note_opened_unseen(),
            "the next one is not: the notice is said once"
        );
    }

    /// Sections come in creation order, and reaching for a standing
    /// channel again moves nothing.
    #[test]
    fn sections_come_in_creation_order() {
        let mut store = OutputChannels::default();
        for name in ["deploy", "build", "test"] {
            store.open("toolkit", name);
        }
        store.open("toolkit", "deploy");
        assert_eq!(
            store
                .sections()
                .map(|section| section.name)
                .collect::<Vec<_>>(),
            vec!["deploy", "build", "test"]
        );
    }
}

// --- the rail's section list (rail-sections, RS2) ---

/// One section of the rail as the user's list names it (rail-sections
/// spec): a panel view by its view id, an output channel by its
/// plugin and its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailSectionRef<'a> {
    View(&'a str),
    Channel { plugin: &'a str, name: &'a str },
}

impl RailSectionRef<'_> {
    /// The section's address, the form the user's list and the log
    /// lines share: a view's id, a channel's `plugin/name`.
    pub fn address(&self) -> String {
        match self {
            RailSectionRef::View(id) => (*id).to_owned(),
            RailSectionRef::Channel { plugin, name } => format!("{plugin}/{name}"),
        }
    }
}

/// The rail's order as the user's list resolves it (rail-sections
/// spec). `sections` are the sections the rail lays; the other three
/// lists name the gaps between the list and what stands, for the log
/// lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RailOrder<'a> {
    /// The sections to lay, in order: unset, every view in
    /// registration order and then every channel in creation order;
    /// set, each distinct listed entry that stands, in list order.
    pub sections: Vec<RailSectionRef<'a>>,
    /// The listed addresses nothing stands behind, each once, in
    /// list order. Empty when the list is unset.
    pub absent: Vec<String>,
    /// The listed addresses that stand and are listed more than once,
    /// each once, in list order. Empty when the list is unset.
    pub repeated: Vec<String>,
    /// The standing sections the list leaves out: views in
    /// registration order, then channels in creation order. Empty
    /// when the list is unset.
    pub hidden: Vec<String>,
}

/// Resolve the rail's order (rail-sections spec). Unset, the order is
/// today's: the registry's views in registration order, then the
/// channels in the order they were opened. Set, exactly the listed
/// entries that stand lay, in list order, and a repeated entry keeps
/// its first place.
///
/// A view stands while the registry lists it, whatever its last
/// answer was; a channel stands while its seat does. A listed view
/// that stands without content paints nothing and sits in neither gap
/// list.
///
/// An entry is a channel address only when it has exactly one slash
/// and that channel stands; every other entry is a view id, matched
/// exactly, with no trim and no case fold. So a view whose id carries
/// a slash cannot be listed while a channel with that plugin and name
/// stands: the entry names the channel, and `hidden` names the view.
pub fn order_rail_sections<'a>(
    views: &'a [PanelViewRow],
    channels: impl Iterator<Item = OutputSection<'a>>,
    order: Option<&[String]>,
) -> RailOrder<'a> {
    let channels: Vec<OutputSection<'a>> = channels.collect();
    let Some(order) = order else {
        return RailOrder {
            sections: standing_rail_sections(views, &channels).collect(),
            ..RailOrder::default()
        };
    };
    let mut resolved = RailOrder::default();
    for (index, entry) in order.iter().enumerate() {
        // A repeated entry keeps its first place.
        if order[..index].contains(entry) {
            continue;
        }
        let Some(section) = resolve_rail_section(entry, views, &channels) else {
            resolved.absent.push(entry.clone());
            continue;
        };
        if order[index + 1..].contains(entry) {
            resolved.repeated.push(entry.clone());
        }
        resolved.sections.push(section);
    }
    resolved.hidden = standing_rail_sections(views, &channels)
        .filter(|section| !resolved.sections.contains(section))
        .map(|section| section.address())
        .collect();
    resolved
}

/// Every standing section in the rail's own order: the registry's
/// views in registration order, then the channels in creation order.
/// The iterator holds the `channels` slice only while it lives and
/// yields `'a` data alone, so a caller may collect it over a local.
fn standing_rail_sections<'a, 'channels>(
    views: &'a [PanelViewRow],
    channels: &'channels [OutputSection<'a>],
) -> impl Iterator<Item = RailSectionRef<'a>> + use<'a, 'channels> {
    views
        .iter()
        .map(|view| RailSectionRef::View(view.id.as_str()))
        .chain(channels.iter().map(|channel| RailSectionRef::Channel {
            plugin: channel.plugin,
            name: channel.name,
        }))
}

/// The section one list entry names (rail-sections ruling 2): the
/// channel whose plugin and name stand around the entry's one slash,
/// else the view whose id is the whole entry. `None` when neither
/// stands.
fn resolve_rail_section<'a>(
    entry: &str,
    views: &'a [PanelViewRow],
    channels: &[OutputSection<'a>],
) -> Option<RailSectionRef<'a>> {
    let channel = entry
        .split_once('/')
        .filter(|(_, name)| !name.contains('/'))
        .and_then(|(plugin, name)| {
            channels
                .iter()
                .find(|channel| channel.plugin == plugin && channel.name == name)
        })
        .map(|channel| RailSectionRef::Channel {
            plugin: channel.plugin,
            name: channel.name,
        });
    channel.or_else(|| {
        views
            .iter()
            .find(|view| view.id == entry)
            .map(|view| RailSectionRef::View(view.id.as_str()))
    })
}

/// The memo behind the rail's two gap lines (rail-sections spec). A
/// gap is news only when its list changed, so one evaluation per tick
/// never repeats a standing gap, and a list that empties is stored
/// without a line.
///
/// Nothing is news before the registry's first report: the tick loop
/// starts before the plugin host has loaded, and without that latch
/// every launch with a set list would name each listed section "not
/// standing" for one beat.
#[derive(Debug, Default)]
pub struct RailSectionNotices {
    registry_reported: bool,
    not_standing: Vec<String>,
    hidden: Vec<String>,
}

impl RailSectionNotices {
    /// Latch the registry's first report: from here on a gap is news.
    pub fn note_registry_report(&mut self) {
        self.registry_reported = true;
    }

    /// Apply one resolved order and return the lines it is news for:
    /// the `not standing` line (the absent addresses, then the
    /// repeated entries) and the `not listed` line (the hidden set),
    /// each only when its list changed and is not empty. Both lists
    /// are stored either way. Returns nothing before the registry's
    /// first report.
    pub fn note(&mut self, order: &RailOrder<'_>) -> Vec<String> {
        if !self.registry_reported {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let not_standing: Vec<String> = order
            .absent
            .iter()
            .chain(&order.repeated)
            .cloned()
            .collect();
        if not_standing != self.not_standing {
            if !not_standing.is_empty() {
                lines.push(format!(
                    "dropterm: plugins: rail sections configured but not standing: {not_standing:?}"
                ));
            }
            self.not_standing = not_standing;
        }
        if order.hidden != self.hidden {
            if !order.hidden.is_empty() {
                lines.push(format!(
                    "dropterm: plugins: rail sections standing but not listed: {:?}",
                    order.hidden
                ));
            }
            self.hidden.clone_from(&order.hidden);
        }
        lines
    }
}

#[cfg(test)]
mod rail_section_tests {
    use super::*;

    fn view(id: &str) -> PanelViewRow {
        PanelViewRow {
            id: id.to_owned(),
            title: id.to_owned(),
        }
    }

    /// A store holding one channel per (plugin, name), opened in
    /// order.
    fn channels(seats: &[(&str, &str)]) -> OutputChannels {
        let mut store = OutputChannels::default();
        for (plugin, name) in seats {
            store.open(plugin, name);
        }
        store
    }

    /// The user's list, set.
    fn list(entries: &[&str]) -> Vec<String> {
        entries.iter().map(|entry| (*entry).to_owned()).collect()
    }

    /// The addresses a resolved order lays, in order.
    fn addresses(order: &RailOrder<'_>) -> Vec<String> {
        order.sections.iter().map(RailSectionRef::address).collect()
    }

    /// Unset is today: every registry view in registration order,
    /// then every channel in creation order, and no gap to name.
    #[test]
    fn an_unset_list_lays_the_views_then_the_channels_in_their_own_orders() {
        let views = [view("tasks"), view("git")];
        let store = channels(&[("ops", "test"), ("ops", "build")]);
        let order = order_rail_sections(&views, store.sections(), None);
        assert_eq!(addresses(&order), ["tasks", "git", "ops/test", "ops/build"]);
        assert!(
            order.absent.is_empty() && order.repeated.is_empty() && order.hidden.is_empty(),
            "an unset list names no gap: {order:?}"
        );
    }

    /// Set means exactly the list: each listed entry that stands lays
    /// once, in list order, with the two kinds interleaved as listed.
    #[test]
    fn a_set_list_lays_exactly_the_standing_listed_sections_in_list_order() {
        let views = [view("tasks"), view("git")];
        let store = channels(&[("ops", "build"), ("ops", "test")]);
        let order = order_rail_sections(
            &views,
            store.sections(),
            Some(&list(&["ops/build", "git", "tasks"])),
        );
        assert_eq!(
            order.sections,
            [
                RailSectionRef::Channel {
                    plugin: "ops",
                    name: "build",
                },
                RailSectionRef::View("git"),
                RailSectionRef::View("tasks"),
            ],
            "the list's order, a channel above a view"
        );
        assert!(
            order.absent.is_empty() && order.repeated.is_empty(),
            "every entry stands once: {order:?}"
        );
        assert_eq!(
            order.hidden,
            ["ops/test"],
            "the channel the list leaves out is hidden"
        );
    }

    /// A listed id nothing stands behind lays nothing and is
    /// reported: a view id no plugin registered, a channel address
    /// nothing opened, and an id that is neither.
    #[test]
    fn a_listed_id_nothing_stands_behind_is_reported_and_lays_nothing() {
        let views = [view("tasks")];
        let store = channels(&[("ops", "build")]);
        let order = order_rail_sections(
            &views,
            store.sections(),
            Some(&list(&[
                "ghost",
                "tasks",
                "ops/deploy",
                "nobody/build",
                "a/b/c",
            ])),
        );
        assert_eq!(
            order.sections,
            [RailSectionRef::View("tasks")],
            "the one standing entry lays alone"
        );
        assert_eq!(
            order.absent,
            ["ghost", "ops/deploy", "nobody/build", "a/b/c"],
            "each absent id once, in list order"
        );
        assert!(order.repeated.is_empty());
        assert_eq!(
            order.hidden,
            ["ops/build"],
            "the channel the list leaves out is hidden, as in any set list"
        );
    }

    /// A repeated entry keeps its first place and is named once; an
    /// absent id is absent once and never also a repeat.
    #[test]
    fn a_repeated_entry_keeps_its_first_place_and_is_reported_once() {
        let views = [view("tasks"), view("git")];
        let store = channels(&[("ops", "build")]);
        let order = order_rail_sections(
            &views,
            store.sections(),
            Some(&list(&[
                "git",
                "ops/build",
                "tasks",
                "git",
                "ops/build",
                "git",
            ])),
        );
        assert_eq!(
            addresses(&order),
            ["git", "ops/build", "tasks"],
            "each entry once, at its first place"
        );
        assert_eq!(
            order.repeated,
            ["git", "ops/build"],
            "each repeated entry named once, in list order"
        );
        assert!(order.absent.is_empty());
        assert!(order.hidden.is_empty());

        let order = order_rail_sections(
            &views,
            store.sections(),
            Some(&list(&["ghost", "tasks", "ghost"])),
        );
        assert_eq!(order.absent, ["ghost"], "an absent id is absent once");
        assert!(
            order.repeated.is_empty(),
            "and never also a repeat: an id sits in one gap list alone"
        );
    }

    /// An empty list lays nothing and names every standing section:
    /// the rail stands and shows none of them.
    #[test]
    fn an_empty_list_lays_nothing_and_names_every_standing_section() {
        let views = [view("tasks")];
        let store = channels(&[("ops", "build"), ("ops", "test")]);
        let order = order_rail_sections(&views, store.sections(), Some(&[]));
        assert!(order.sections.is_empty());
        assert!(order.absent.is_empty() && order.repeated.is_empty());
        assert_eq!(
            order.hidden,
            ["tasks", "ops/build", "ops/test"],
            "every standing section, in the rail's own order"
        );
    }

    /// A slashed entry is the channel's address only while that
    /// channel stands; otherwise it is a view id, matched exactly.
    #[test]
    fn a_slashed_entry_is_the_standing_channel_and_otherwise_a_view_id() {
        let views = [view("ops/build")];
        // No channel stands behind the address: the entry is the
        // view's own id.
        let store = OutputChannels::default();
        let order = order_rail_sections(&views, store.sections(), Some(&list(&["ops/build"])));
        assert_eq!(order.sections, [RailSectionRef::View("ops/build")]);
        assert!(order.hidden.is_empty(), "the view is listed");

        // The collision: the channel stands, the entry names it, and
        // the view is hidden and named.
        let store = channels(&[("ops", "build")]);
        let order = order_rail_sections(&views, store.sections(), Some(&list(&["ops/build"])));
        assert_eq!(
            order.sections,
            [RailSectionRef::Channel {
                plugin: "ops",
                name: "build",
            }],
            "the channel wins the address"
        );
        assert_eq!(order.hidden, ["ops/build"], "the view is hidden and named");

        // Two slashes are never a channel address, whatever stands:
        // the entry is a view id.
        let views = [view("a/b/c")];
        let store = channels(&[("a", "b/c")]);
        let order = order_rail_sections(&views, store.sections(), Some(&list(&["a/b/c"])));
        assert_eq!(
            order.sections,
            [RailSectionRef::View("a/b/c")],
            "the view takes an entry that is not a channel address"
        );
    }

    /// A standing section the list leaves out is hidden and named, in
    /// the rail's own order; an unset list hides nothing.
    #[test]
    fn a_standing_section_the_list_leaves_out_is_hidden_and_named() {
        let views = [view("tasks"), view("git"), view("notes")];
        let store = channels(&[("ops", "build"), ("ops", "test")]);
        let order =
            order_rail_sections(&views, store.sections(), Some(&list(&["git", "ops/test"])));
        assert_eq!(
            addresses(&order),
            ["git", "ops/test"],
            "the listed two lay alone"
        );
        assert_eq!(
            order.hidden,
            ["tasks", "notes", "ops/build"],
            "the unlisted views in registration order, then the unlisted channels in creation order"
        );

        let order = order_rail_sections(&views, store.sections(), None);
        assert!(order.hidden.is_empty(), "an unset list hides nothing");
    }

    // --- the two gap lines' memo (rail-sections, RS3) ---

    /// A memo past the registry's first report.
    fn reported() -> RailSectionNotices {
        let mut notices = RailSectionNotices::default();
        notices.note_registry_report();
        notices
    }

    /// No line before the registry's first report: the tick loop
    /// starts before the plugin host has loaded, and every launch with
    /// a set list would otherwise name each listed section for a beat.
    #[test]
    fn nothing_is_said_before_the_registry_reports() {
        let mut notices = RailSectionNotices::default();
        let views = [view("tasks")];
        let store = channels(&[("ops", "build")]);
        let gapped = order_rail_sections(&views, store.sections(), Some(&list(&["ghost"])));
        assert!(
            notices.note(&gapped).is_empty(),
            "no line before the registry's first report"
        );
        notices.note_registry_report();
        assert_eq!(
            notices.note(&gapped),
            [
                "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"ops/build\"]",
            ],
            "the same order speaks once the registry has reported, not standing first"
        );
    }

    /// A line is said when its list changes and never when it empties:
    /// the emptied list is stored, so the same gap is news when it
    /// returns.
    #[test]
    fn a_line_is_said_when_its_list_changes_and_never_when_it_empties() {
        let mut notices = reported();
        let views = [view("tasks")];
        let store = channels(&[("ops", "build")]);
        // Every list here names the channel, so the hidden set stays
        // empty and the not standing list is the only news.
        let one_ghost = order_rail_sections(
            &views,
            store.sections(),
            Some(&list(&["ghost", "tasks", "ops/build"])),
        );
        assert_eq!(
            notices.note(&one_ghost),
            ["dropterm: plugins: rail sections configured but not standing: [\"ghost\"]"],
            "said once"
        );
        assert!(
            notices.note(&one_ghost).is_empty(),
            "the same list is quiet"
        );
        // The repeat stands, so its later copy joins the line after
        // the absent address; an absent id is never also a repeat.
        let repeated = order_rail_sections(
            &views,
            store.sections(),
            Some(&list(&["ghost", "tasks", "tasks", "ops/build"])),
        );
        assert_eq!(
            notices.note(&repeated),
            [
                "dropterm: plugins: rail sections configured but not standing: [\"ghost\", \"tasks\"]"
            ],
            "a changed list is said with its new content: the absent address, then the repeat"
        );
        let whole = order_rail_sections(
            &views,
            store.sections(),
            Some(&list(&["tasks", "ops/build"])),
        );
        assert!(
            notices.note(&whole).is_empty(),
            "a list that empties is stored and never said"
        );
        assert_eq!(
            notices.note(&repeated),
            [
                "dropterm: plugins: rail sections configured but not standing: [\"ghost\", \"tasks\"]"
            ],
            "and the gap returning is news again, which proves the emptied list was stored"
        );
    }

    /// The same hidden set is quiet from the second evaluation on, and
    /// an unset list, which empties both gaps without a line, lets the
    /// same set speak again.
    #[test]
    fn the_same_list_is_quiet_and_an_unset_list_lets_it_speak_again() {
        let mut notices = reported();
        let views = [view("tasks"), view("git")];
        let store = channels(&[("ops", "build")]);
        let tasks_alone = order_rail_sections(&views, store.sections(), Some(&list(&["tasks"])));
        let line =
            "dropterm: plugins: rail sections standing but not listed: [\"git\", \"ops/build\"]";
        assert_eq!(
            notices.note(&tasks_alone),
            [line],
            "the hidden set is said once"
        );
        assert!(
            notices.note(&tasks_alone).is_empty(),
            "the same list is quiet"
        );
        let unset = order_rail_sections(&views, store.sections(), None);
        assert!(
            notices.note(&unset).is_empty(),
            "an unset list empties the gaps without a line"
        );
        assert_eq!(
            notices.note(&tasks_alone),
            [line],
            "the same gap speaks again once the list returns"
        );
    }
}
