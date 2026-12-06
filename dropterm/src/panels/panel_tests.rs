use super::*;
use dropterm::core::lua_host::{PanelViewRow, RIGHT_RAIL};
use dropterm::core::plugins_manifest::{Activation, DeclaredPanel, ScannedPlugin, SummonAct};

/// A scanned plugin `id` whose display name is `name`, declaring
/// the Panels `(id, title, act)`, and nothing else.
fn declaring(id: &str, name: Option<&str>, panels: &[(&str, &str, SummonAct)]) -> ScannedPlugin {
    ScannedPlugin {
        id: id.to_owned(),
        display_name: name.map(str::to_owned),
        has_script: true,
        has_manifest: true,
        activation: Activation::Lazy,
        commands: Vec::new(),
        settings: Vec::new(),
        styles: Vec::new(),
        profiles: Vec::new(),
        bands: Vec::new(),
        panels: panels
            .iter()
            .map(|(id, title, act)| DeclaredPanel {
                id: (*id).to_owned(),
                title: (*title).to_owned(),
                on_summon: *act,
            })
            .collect(),
        menu: Vec::new(),
        tab_menu: Vec::new(),
        permissions: Vec::new(),
        embedded: false,
    }
}

/// A sync row seated in the rail, under `plugin`, naming `panel`.
fn rail_view(id: &str, plugin: Option<&str>, panel: Option<&str>) -> PanelViewRow {
    PanelViewRow {
        id: id.to_owned(),
        title: id.to_owned(),
        container: RIGHT_RAIL.to_owned(),
        panel: panel.map(str::to_owned),
        plugin: plugin.map(str::to_owned),
    }
}

/// An open channel of `plugin`, naming `panel`.
fn channel<'a>(plugin: &'a str, name: &'a str, panel: Option<&'a str>) -> OutputSection<'a> {
    OutputSection {
        plugin,
        name,
        lines: &[],
        panel,
    }
}

/// The Panels of one derivation, in order.
fn derived(
    manifests: &[ScannedPlugin],
    views: &[PanelViewRow],
    channels: &[OutputSection<'_>],
) -> Vec<PanelRow> {
    let mut registry = PanelRegistry::default();
    registry.derive(manifests, views, channels.iter().copied());
    registry.rows().to_vec()
}

/// The member lists of `rows`, each as its addresses.
fn members(rows: &[PanelRow]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| row.members.iter().map(PanelMember::address).collect())
        .collect()
}

/// `(x, y, w, h)`: the bounds as one comparable tuple.
fn xywh(bounds: PanelBounds) -> (f32, f32, f32, f32) {
    (bounds.x, bounds.y, bounds.w, bounds.h)
}

const WINDOW: PanelSize = PanelSize { w: 1000., h: 800. };

// --- the registry ---

#[test]
fn an_auto_panel_holds_every_rail_view_and_channel_of_a_plugin_that_declares_nothing() {
    let rows = derived(
        &[declaring("toolkit", Some("Toolbox"), &[])],
        &[
            rail_view("tasks", Some("toolkit"), None),
            rail_view("git", Some("toolkit"), None),
        ],
        &[channel("toolkit", "build", None)],
    );
    assert_eq!(
        rows,
        vec![PanelRow {
            id: "toolkit".to_owned(),
            title: "Toolbox".to_owned(),
            on_summon: SummonAct::Reveal,
            declared: false,
            members: vec![
                PanelMember::View("tasks".to_owned()),
                PanelMember::View("git".to_owned()),
                PanelMember::Channel {
                    plugin: "toolkit".to_owned(),
                    name: "build".to_owned(),
                },
            ],
        }],
        "one Panel, titled with the plugin's display name: {rows:?}"
    );
}

#[test]
fn an_auto_panel_without_a_display_name_is_titled_by_the_plugin_id() {
    let rows = derived(
        &[declaring("toolkit", None, &[])],
        &[rail_view("tasks", Some("toolkit"), None)],
        &[],
    );
    assert_eq!(rows[0].title, "toolkit");
}

#[test]
fn a_left_rail_view_joins_its_plugins_auto_panel() {
    // A view on either rail is a Panel member (left-rail spec);
    // only a view seated in the strip or a band joins none.
    let rows = derived(
        &[declaring("toolkit", Some("Toolbox"), &[])],
        &[PanelViewRow {
            container: "left-rail".to_owned(),
            ..rail_view("notes", Some("toolkit"), None)
        }],
        &[],
    );
    assert_eq!(
        members(&rows),
        vec![vec!["notes".to_owned()]],
        "the left-rail view is its plugin's auto-Panel's member: {rows:?}"
    );
}

#[test]
fn a_declared_panel_holds_the_members_that_name_it_and_an_unnamed_view_gives_two_panels() {
    // Ruling 19: a view joins a named Panel only by naming it, so
    // the plugin's unnamed view still makes its auto-Panel.
    let rows = derived(
        &[declaring(
            "toolkit",
            Some("Toolbox"),
            &[("review", "Review", SummonAct::Float)],
        )],
        &[
            rail_view("tasks", Some("toolkit"), Some("review")),
            rail_view("loose", Some("toolkit"), None),
        ],
        &[channel("toolkit", "review-log", Some("review"))],
    );
    assert_eq!(
        rows,
        vec![
            PanelRow {
                id: "review".to_owned(),
                title: "Review".to_owned(),
                on_summon: SummonAct::Float,
                declared: true,
                members: vec![
                    PanelMember::View("tasks".to_owned()),
                    PanelMember::Channel {
                        plugin: "toolkit".to_owned(),
                        name: "review-log".to_owned(),
                    },
                ],
            },
            PanelRow {
                id: "toolkit".to_owned(),
                title: "Toolbox".to_owned(),
                on_summon: SummonAct::Reveal,
                declared: false,
                members: vec![PanelMember::View("loose".to_owned())],
            },
        ],
        "two Panels: {rows:?}"
    );
}

#[test]
fn a_shared_panel_takes_the_lowest_plugin_ids_title_and_act() {
    // Ruling 21. `zed` is scanned after `alpha` here by id, but
    // the rule is the id, not the scan's position.
    let rows = derived(
        &[
            declaring("zed", None, &[("review", "Zed's", SummonAct::Float)]),
            declaring("alpha", None, &[("review", "Alpha's", SummonAct::Reveal)]),
        ],
        &[
            rail_view("zed-tasks", Some("zed"), Some("review")),
            rail_view("alpha-tasks", Some("alpha"), Some("review")),
        ],
        &[],
    );
    assert_eq!(rows.len(), 1, "one Panel, one row: {rows:?}");
    assert_eq!(rows[0].title, "Alpha's");
    assert_eq!(rows[0].on_summon, SummonAct::Reveal);
    assert!(rows[0].declared);
    assert_eq!(
        members(&rows),
        vec![vec!["zed-tasks".to_owned(), "alpha-tasks".to_owned()]],
        "a member of each plugin"
    );
}

#[test]
fn a_bare_panel_members_name_and_nobody_declares_is_titled_by_its_id_with_reveal() {
    let rows = derived(
        &[declaring("toolkit", Some("Toolbox"), &[])],
        &[rail_view("tasks", Some("toolkit"), Some("notes"))],
        &[],
    );
    assert_eq!(
        rows,
        vec![PanelRow {
            id: "notes".to_owned(),
            title: "notes".to_owned(),
            on_summon: SummonAct::Reveal,
            declared: false,
            members: vec![PanelMember::View("tasks".to_owned())],
        }],
        "the bare Panel: {rows:?}"
    );
}

#[test]
fn a_panel_whose_declarer_left_keeps_its_last_title_and_act_for_the_session() {
    // The spec's open question 14: nothing is stored but the last
    // declaration that stood, so the window does not rename itself
    // under the user.
    let mut registry = PanelRegistry::default();
    registry.derive(
        &[declaring(
            "toolkit",
            None,
            &[("review", "Review", SummonAct::Float)],
        )],
        &[rail_view("tasks", Some("toolkit"), Some("review"))],
        [],
    );
    assert_eq!(registry.row("review").map(|row| row.declared), Some(true));
    // The declaring plugin leaves the scan; the view, of another
    // plugin, still names the Panel.
    registry.derive(
        &[declaring("other", None, &[])],
        &[rail_view("tasks", Some("other"), Some("review"))],
        [],
    );
    assert_eq!(
        registry.rows(),
        vec![PanelRow {
            id: "review".to_owned(),
            title: "Review".to_owned(),
            on_summon: SummonAct::Float,
            declared: false,
            members: vec![PanelMember::View("tasks".to_owned())],
        }],
        "bare now, titled and acting as it last stood: {:?}",
        registry.rows()
    );
}

#[test]
fn a_declared_panel_with_no_member_stands() {
    let rows = derived(
        &[declaring(
            "toolkit",
            None,
            &[("review", "Review", SummonAct::Float)],
        )],
        &[],
        &[],
    );
    assert_eq!(
        rows,
        vec![PanelRow {
            id: "review".to_owned(),
            title: "Review".to_owned(),
            on_summon: SummonAct::Float,
            declared: true,
            members: Vec::new(),
        }]
    );
}

#[test]
fn a_view_under_no_plugin_and_no_panel_belongs_to_none() {
    let rows = derived(&[], &[rail_view("orphan", None, None)], &[]);
    assert!(
        rows.is_empty(),
        "the case has no reachable path; the rule only names it: {rows:?}"
    );
}

#[test]
fn the_rows_stand_in_id_order() {
    let rows = derived(
        &[declaring(
            "zed",
            None,
            &[
                ("alpha", "Alpha", SummonAct::Reveal),
                ("mid", "Mid", SummonAct::Reveal),
            ],
        )],
        &[rail_view("v", Some("zed"), None)],
        &[],
    );
    let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, vec!["alpha", "mid", "zed"]);
}

#[test]
fn a_view_seated_outside_the_rail_joins_no_panel() {
    // The owner's ruling of 2026-11-30: a band-seated or
    // strip-seated view is no member, so the core chips never
    // gain an auto-Panel.
    let mut seated = rail_view("clock", Some("core-chips"), None);
    seated.container = "chips".to_owned();
    let rows = derived(&[declaring("core-chips", None, &[])], &[seated], &[]);
    assert!(rows.is_empty(), "{rows:?}");
}

#[test]
fn a_plugin_may_declare_a_panel_under_its_own_id_and_its_unnamed_views_join_it() {
    // The spec's open question 3: one flat id space.
    let rows = derived(
        &[declaring(
            "toolkit",
            Some("Toolbox"),
            &[("toolkit", "Tools", SummonAct::Float)],
        )],
        &[rail_view("tasks", Some("toolkit"), None)],
        &[],
    );
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].title, "Tools");
    assert_eq!(rows[0].on_summon, SummonAct::Float);
    assert!(rows[0].declared);
    assert_eq!(members(&rows), vec![vec!["tasks".to_owned()]]);
}

#[test]
fn a_derivation_with_nothing_standing_clears_the_rows_and_the_memory_stays() {
    let mut registry = PanelRegistry::default();
    registry.derive(
        &[declaring(
            "toolkit",
            None,
            &[("review", "Review", SummonAct::Float)],
        )],
        &[],
        [],
    );
    assert_eq!(registry.rows().len(), 1);
    registry.derive(&[], &[], []);
    assert!(registry.rows().is_empty());
    // A member naming it later finds the last declaration again.
    registry.derive(&[], &[rail_view("tasks", Some("x"), Some("review"))], []);
    assert_eq!(
        registry.row("review").map(|row| row.title.as_str()),
        Some("Review")
    );
}

#[test]
fn floating_members_lists_the_listed_members_first_and_the_hidden_after() {
    let row = PanelRow {
        id: "review".to_owned(),
        title: "Review".to_owned(),
        on_summon: SummonAct::Reveal,
        declared: true,
        members: vec![
            PanelMember::View("notes".to_owned()),
            PanelMember::View("tasks".to_owned()),
            PanelMember::Channel {
                plugin: "toolkit".to_owned(),
                name: "review-log".to_owned(),
            },
        ],
    };
    let order = RailOrder {
        sections: vec![
            RailSectionRef::View("loose"),
            RailSectionRef::Channel {
                plugin: "toolkit",
                name: "review-log",
            },
            RailSectionRef::View("tasks"),
        ],
        hidden: vec!["zz-sentinel".to_owned(), "notes".to_owned()],
        ..RailOrder::default()
    };
    assert_eq!(
        floating_members(&order, &row)
            .iter()
            .map(PanelMember::address)
            .collect::<Vec<_>>(),
        vec!["toolkit/review-log", "tasks", "notes"],
        "the resolver's order among the laid, then the rail's own among the hidden"
    );
}

// --- the floating list ---

#[test]
fn nothing_floats_at_construction() {
    let floating = FloatingPanels::default();
    assert!(floating.is_empty());
    assert!(!floating.floats("review"));
}

#[test]
fn float_bring_an_id_to_the_front_is_idempotent_and_dock_removes_it() {
    let mut floating = FloatingPanels::default();
    floating.float("alpha");
    floating.float("beta");
    floating.float("alpha");
    assert_eq!(
        floating.floating(),
        vec!["beta".to_owned(), "alpha".to_owned()],
        "last to front, and a second float moves rather than repeats"
    );
    assert!(floating.floats("alpha"));
    floating.dock("alpha");
    assert_eq!(floating.floating(), vec!["beta".to_owned()]);
    floating.dock("alpha");
    assert_eq!(
        floating.floating(),
        vec!["beta".to_owned()],
        "dock is idempotent"
    );
}

#[test]
fn retain_stand_drops_only_ids_whose_panel_left() {
    let mut floating = FloatingPanels::default();
    for id in ["alpha", "beta", "gamma"] {
        floating.float(id);
    }
    let stands = |id: &str| PanelRow {
        id: id.to_owned(),
        title: id.to_owned(),
        on_summon: SummonAct::Reveal,
        declared: false,
        members: Vec::new(),
    };
    let left = floating.retain_stand(&[stands("gamma"), stands("alpha")]);
    assert_eq!(
        left,
        vec!["beta".to_owned()],
        "the ones that left, in their order"
    );
    assert_eq!(
        floating.floating(),
        vec!["alpha".to_owned(), "gamma".to_owned()],
        "the rest keep their order"
    );
}

// --- the geometry ---

#[test]
fn bounds_clamp_to_the_window_and_to_the_minimum() {
    assert_eq!(
        xywh(clamp_bounds(
            PanelBounds {
                x: -10.,
                y: -5.,
                w: 100.,
                h: 50.
            },
            WINDOW
        )),
        (0., 0., 240., 160.),
        "never under the minimum, never off the top or left"
    );
    assert_eq!(
        xywh(clamp_bounds(
            PanelBounds {
                x: 900.,
                y: 700.,
                w: 480.,
                h: 320.
            },
            WINDOW
        )),
        (520., 480., 480., 320.),
        "whole inside the drop-down"
    );
    assert_eq!(
        xywh(clamp_bounds(
            PanelBounds {
                x: 10_000.,
                y: 10_000.,
                w: 100.,
                h: 50.
            },
            WINDOW
        )),
        (760., 640., 240., 160.),
        "a window pushed out by every side comes back at the nearest corner"
    );
}

#[test]
fn a_window_smaller_than_the_minimum_fills_it() {
    let tiny = PanelSize { w: 200., h: 100. };
    assert_eq!(
        xywh(clamp_bounds(
            PanelBounds {
                x: 50.,
                y: 50.,
                w: 480.,
                h: 320.
            },
            tiny
        )),
        (0., 0., 200., 100.),
        "whole inside wins when the two rules cannot both hold"
    );
}

#[test]
fn the_first_window_takes_the_anchor_each_next_one_steps_and_wraps() {
    let mut floating = FloatingPanels::default();
    // The anchor: 16 px in from the right edge, 48 px down.
    assert_eq!(
        xywh(floating.bounds("one", WINDOW)),
        (504., 48., 480., 320.)
    );
    assert_eq!(
        xywh(floating.bounds("two", WINDOW)),
        (480., 72., 480., 320.)
    );
    assert_eq!(
        xywh(floating.bounds("three", WINDOW)),
        (456., 96., 480., 320.)
    );
    // The last step that fits: 18 steps of 24 leave the bottom
    // edge at exactly the window's.
    for nth in 4..=19 {
        let id = format!("window-{nth}");
        let bounds = floating.bounds(&id, WINDOW);
        assert!(
            bounds.y + bounds.h <= WINDOW.h,
            "{nth}th still inside: {bounds:?}"
        );
    }
    assert_eq!(
        xywh(floating.bounds("window-19", WINDOW)),
        (72., 480., 480., 320.),
        "the eighteenth step, the last that fits"
    );
    assert_eq!(
        xywh(floating.bounds("twenty", WINDOW)),
        (504., 48., 480., 320.),
        "the next one would leave the window, and wraps to the anchor"
    );
    assert_eq!(
        xywh(floating.bounds("twenty-one", WINDOW)),
        (480., 72., 480., 320.)
    );
}

#[test]
fn bounds_prefer_the_live_entry_and_the_cascade_does_not_advance() {
    let mut floating = FloatingPanels::default();
    floating.float("review");
    let first = floating.bounds("review", WINDOW);
    floating.float("other");
    let others = floating.bounds("other", WINDOW);
    assert_eq!(xywh(first), (504., 48., 480., 320.));
    assert_eq!(xywh(others), (480., 72., 480., 320.));
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        xywh(first),
        "a second read answers the live entry"
    );
    // A docked Panel's session bounds are reused when it floats
    // again (decision 9), and the next first float takes the step
    // after `other`'s.
    floating.dock("review");
    floating.float("review");
    assert_eq!(xywh(floating.bounds("review", WINDOW)), xywh(first));
    assert_eq!(
        xywh(floating.bounds("third", WINDOW)),
        (456., 96., 480., 320.)
    );
}

#[test]
fn a_live_entry_is_clamped_at_every_read() {
    let mut floating = FloatingPanels::default();
    floating.float("review");
    let full = floating.bounds("review", WINDOW);
    let small = PanelSize { w: 600., h: 400. };
    assert_eq!(
        xywh(floating.bounds("review", small)),
        (120., 48., 480., 320.),
        "read through the smaller window, clamped to it"
    );
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        xywh(full),
        "the entry keeps the user's place: the clamp is a read, not a write"
    );
}

// --- the suggestion (panel-verbs, PV3) ---

/// A suggested first-open geometry.
const ASKED: PanelBounds = PanelBounds {
    x: 40.,
    y: 48.,
    w: 560.,
    h: 320.,
};

/// A suggestion applies when nothing is stored for the Panel: both
/// maps read it, as given, and a later float reuses it.
#[test]
fn panel_call_suggestion_applies_when_nothing_is_stored_and_both_maps_read_it() {
    let mut floating = FloatingPanels::default();
    assert!(floating.suggest("review", ASKED));
    assert_eq!(
        floating.stored().get("review"),
        Some(&ASKED),
        "stored as given: the clamp is the read's"
    );
    assert_eq!(
        xywh(floating.live("review", WINDOW).expect("a live entry")),
        (40., 48., 560., 320.)
    );
    floating.float("review");
    floating.dock("review");
    floating.float("review");
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (40., 48., 560., 320.),
        "a later float opens at the suggestion"
    );
    // A place past the edge and sizes under the minimum are the
    // clamp's at every read, and the entry keeps what was asked.
    let odd = PanelBounds {
        x: -50.,
        y: 900.,
        w: 100.,
        h: 0.,
    };
    assert!(floating.suggest("odd", odd));
    assert_eq!(floating.stored().get("odd"), Some(&odd));
    assert_eq!(
        xywh(floating.bounds("odd", WINDOW)),
        (0., 640., 240., 160.),
        "clamped at the read, never under the minimum, whole inside"
    );
    assert_eq!(
        floating.stored().get("odd"),
        Some(&odd),
        "and the entry is as asked"
    );
}

/// A suggestion is refused while an entry stands, from the file,
/// from an earlier suggestion, or from a drag; it never touches
/// another Panel.
#[test]
fn panel_call_suggestion_is_refused_while_an_entry_stands_and_never_touches_another_panel() {
    let stored = PanelBounds {
        x: 100.,
        y: 120.,
        w: 400.,
        h: 300.,
    };
    let mut floating = FloatingPanels::default();
    floating.remember(BTreeMap::from([("filed".to_owned(), stored)]));
    assert!(!floating.suggest("filed", ASKED), "the file's entry wins");
    assert_eq!(floating.stored().get("filed"), Some(&stored));
    assert!(
        floating.stored().get("review").is_none(),
        "and no other Panel is touched"
    );

    assert!(floating.suggest("review", ASKED));
    assert!(
        !floating.suggest("review", stored),
        "an earlier suggestion's entry wins the same way"
    );
    assert_eq!(floating.stored().get("review"), Some(&ASKED));

    // A drag's entry: the release stores it, and a suggestion after
    // it is refused.
    floating.float("dragged");
    let _ = floating.bounds("dragged", WINDOW);
    floating.press("dragged", (600., 60.));
    assert!(floating.move_to((660., 100.), WINDOW));
    let (dragged_id, dragged) = floating.release().expect("the move stored an entry");
    assert_eq!(dragged_id, "dragged");
    assert!(!floating.suggest("dragged", ASKED), "the drag's entry wins");
    assert_eq!(floating.stored().get("dragged"), Some(&dragged));
    assert_eq!(floating.stored().get("review"), Some(&ASKED));
    assert_eq!(floating.stored().get("filed"), Some(&stored));
}

// --- drag, resize, raise, remember (panel-float, PF5) ---

#[test]
fn a_stored_entry_wins_at_the_first_float_and_a_later_float_reuses_the_session_s_bounds() {
    let mut floating = FloatingPanels::default();
    floating.remember(BTreeMap::from([
        (
            "review".to_owned(),
            PanelBounds {
                x: 100.,
                y: 120.,
                w: 400.,
                h: 300.,
            },
        ),
        (
            "wide".to_owned(),
            PanelBounds {
                x: 5_000.,
                y: 5_000.,
                w: 480.,
                h: 320.,
            },
        ),
    ]));
    assert!(floating.is_empty(), "remembering floats nothing");
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (100., 120., 400., 300.)
    );
    floating.float("review");
    floating.dock("review");
    floating.float("review");
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (100., 120., 400., 300.),
        "a later float reuses the session's bounds"
    );
    assert_eq!(
        xywh(floating.bounds("fresh", WINDOW)),
        (504., 48., 480., 320.),
        "a Panel with no stored entry takes the anchor: the stored one took no step"
    );
    assert_eq!(
        xywh(floating.bounds("wide", WINDOW)),
        (520., 480., 480., 320.),
        "a stored bounds larger than the window reads whole and clamps"
    );
}

#[test]
fn a_move_clamps_at_every_step_and_never_leaves_the_window() {
    let mut floating = FloatingPanels::default();
    floating.float("review");
    let _ = floating.bounds("review", WINDOW);
    floating.press("review", (600., 60.));
    assert!(floating.drag().is_some(), "the press arms the drag");
    assert!(floating.move_to((-500., -500.), WINDOW));
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (0., 0., 480., 320.)
    );
    assert!(floating.move_to((5_000., 5_000.), WINDOW));
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (520., 480., 480., 320.)
    );
    assert!(floating.move_to((300., 200.), WINDOW));
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (204., 188., 480., 320.),
        "the pointer keeps its place in the window"
    );
    assert!(floating.release().is_some());
}

#[test]
fn release_answers_an_entry_only_when_the_bounds_moved() {
    let mut floating = FloatingPanels::default();
    floating.float("review");
    let _ = floating.bounds("review", WINDOW);
    floating.press("review", (600., 60.));
    assert_eq!(
        floating.release(),
        None,
        "a press with no move stores nothing"
    );
    assert!(floating.drag().is_none(), "and the drag ends");
    floating.press("review", (600., 60.));
    assert!(
        !floating.move_to((600., 60.), WINDOW),
        "a move back to the same place moves nothing"
    );
    assert_eq!(floating.release(), None);
    floating.press("review", (600., 60.));
    assert!(floating.move_to((660., 100.), WINDOW));
    // 660 less the 96 px offset asks for x = 564; a 480-wide
    // window in a 1000-wide surface stops at 520.
    let moved = PanelBounds {
        x: 520.,
        y: 88.,
        w: 480.,
        h: 320.,
    };
    assert_eq!(floating.release(), Some(("review".to_owned(), moved)));
    assert_eq!(
        floating.stored().get("review").copied(),
        Some(moved),
        "stored, for the file"
    );
    // A Panel that does not float arms nothing.
    floating.press("walk", (600., 60.));
    assert!(floating.drag().is_none());
}

#[test]
fn a_resize_floors_at_the_minimum_and_ceilings_at_the_window() {
    let mut floating = FloatingPanels::default();
    floating.float("review");
    let _ = floating.bounds("review", WINDOW);
    let width = ResizeStart {
        axis: ResizeAxis::Width,
        pointer: (984., 200.),
        size: (480., 320.),
    };
    assert!(floating.resize("review", width, (1_204., 200.), WINDOW));
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (504., 48., 496., 320.),
        "the width alone, grown to the window's right edge and no further; the place unmoved"
    );
    assert!(floating.resize("review", width, (304., 200.), WINDOW));
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (504., 48., 240., 320.),
        "never under 240 wide"
    );
    // The stored entry is the resize's own answer, unclamped: a
    // read would clamp a missing floor away and hide it.
    assert_eq!(
        floating.settle("review"),
        Some((
            "review".to_owned(),
            PanelBounds {
                x: 504.,
                y: 48.,
                w: 240.,
                h: 320.
            }
        ))
    );
    let height = ResizeStart {
        axis: ResizeAxis::Height,
        pointer: (600., 368.),
        size: (480., 320.),
    };
    assert!(floating.resize("review", height, (600., 100.), WINDOW));
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (504., 48., 240., 160.),
        "the height alone, never under 160"
    );
    assert_eq!(
        floating.settle("review"),
        Some((
            "review".to_owned(),
            PanelBounds {
                x: 504.,
                y: 48.,
                w: 240.,
                h: 160.
            }
        ))
    );
    assert!(floating.resize("review", height, (600., 900.), WINDOW));
    assert_eq!(
        xywh(floating.bounds("review", WINDOW)),
        (504., 48., 240., 752.),
        "grown to the window's bottom edge"
    );
    assert!(
        !floating.resize("walk", height, (600., 900.), WINDOW),
        "a Panel that does not float resizes nothing"
    );
    // A release stores the entry, once.
    assert_eq!(
        floating.settle("review"),
        Some((
            "review".to_owned(),
            PanelBounds {
                x: 504.,
                y: 48.,
                w: 240.,
                h: 752.
            }
        ))
    );
    assert_eq!(floating.settle("review"), None, "and once only");
}

#[test]
fn raise_moves_one_id_to_the_front_and_leaves_the_rest() {
    let mut floating = FloatingPanels::default();
    for id in ["alpha", "beta", "gamma"] {
        floating.float(id);
    }
    assert!(floating.raise("beta"));
    assert_eq!(
        floating.floating(),
        vec!["alpha".to_owned(), "gamma".to_owned(), "beta".to_owned()],
        "the others keep their order"
    );
    assert!(floating.raise("gamma"));
    assert_eq!(
        floating.floating(),
        vec!["alpha".to_owned(), "beta".to_owned(), "gamma".to_owned()]
    );
    assert!(!floating.raise("gamma"), "the front stays the front");
    assert!(
        !floating.raise("delta"),
        "a Panel that does not float raises nothing"
    );
    assert_eq!(floating.floating().len(), 3);
}

#[test]
fn the_panels_file_round_trips_the_panels_map_and_a_file_without_the_key_parses_as_empty() {
    let bounds = PanelBounds {
        x: 100.,
        y: 120.,
        w: 400.,
        h: 300.,
    };
    let file = PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::new(),
        panels: BTreeMap::from([("review".to_owned(), bounds)]),
    };
    assert_eq!(
        PanelsFile::parse(&file.encode()).expect("its own text parses"),
        file
    );
    let hand = PanelsFile::parse(r"(version: 1, bands: {})")
        .expect("a file written before the key parses");
    assert!(hand.panels.is_empty(), "as empty: {:?}", hand.panels);
    assert_eq!(PANELS_VERSION, 1, "the map rides version 1; nothing bumps");
}

// --- the summon (panel-float, PF6) ---

/// A Panel with the two views `tasks` and `notes` and the channel
/// `walk/log` as members, its act `act`.
fn panel_with_members(act: SummonAct) -> PanelRow {
    PanelRow {
        id: "review".to_owned(),
        title: "Review".to_owned(),
        on_summon: act,
        declared: true,
        members: vec![
            PanelMember::View("tasks".to_owned()),
            PanelMember::View("notes".to_owned()),
            PanelMember::Channel {
                plugin: "walk".to_owned(),
                name: "log".to_owned(),
            },
        ],
    }
}

#[test]
fn resolve_summon_docks_a_floating_panel_whatever_its_act() {
    for act in [SummonAct::Reveal, SummonAct::Float] {
        assert_eq!(
            resolve_summon(&panel_with_members(act), true, &["tasks".to_owned()]),
            Summon::Dock("review".to_owned()),
            "ruling 16: a floating Panel docks back, {act:?}"
        );
    }
}

#[test]
fn resolve_summon_floats_a_float_panel_whether_or_not_the_rail_could_show_it() {
    assert_eq!(
        resolve_summon(
            &panel_with_members(SummonAct::Float),
            false,
            &[
                "tasks".to_owned(),
                "notes".to_owned(),
                "walk/log".to_owned()
            ]
        ),
        Summon::Float("review".to_owned())
    );
    assert_eq!(
        resolve_summon(&panel_with_members(SummonAct::Float), false, &[]),
        Summon::Float("review".to_owned())
    );
}

#[test]
fn resolve_summon_flashes_the_members_that_would_paint() {
    // Ruling 17: the rail's gate on and nothing hidden, every
    // member flashes; the addresses are the resolver's.
    assert_eq!(
        resolve_summon(
            &panel_with_members(SummonAct::Reveal),
            false,
            &[
                "notes".to_owned(),
                "walk/log".to_owned(),
                "tasks".to_owned()
            ]
        ),
        Summon::Flash(vec![
            "notes".to_owned(),
            "walk/log".to_owned(),
            "tasks".to_owned()
        ]),
        "the members that paint, in the order given"
    );
    // The user's list hides two: the one left still flashes.
    assert_eq!(
        resolve_summon(
            &panel_with_members(SummonAct::Reveal),
            false,
            &["notes".to_owned(), "loose".to_owned()]
        ),
        Summon::Flash(vec!["notes".to_owned()]),
        "a member that is no member of the Panel is no flash"
    );
}

#[test]
fn resolve_summon_floats_a_reveal_panel_when_no_member_would_paint() {
    // Ruling 24: the rail off, the list hiding every member, and
    // no member with content all read as nothing to paint.
    for paintable in [&[][..], &["loose".to_owned()][..]] {
        assert_eq!(
            resolve_summon(&panel_with_members(SummonAct::Reveal), false, paintable),
            Summon::Float("review".to_owned()),
            "with {paintable:?} paintable"
        );
    }
    // A declared Panel with no member floats too.
    let memberless = PanelRow {
        members: Vec::new(),
        ..panel_with_members(SummonAct::Reveal)
    };
    assert_eq!(
        resolve_summon(&memberless, false, &[]),
        Summon::Float("review".to_owned())
    );
}
