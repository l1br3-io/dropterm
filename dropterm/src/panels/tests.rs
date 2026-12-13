use super::*;
use dropterm::core::config::{DEFAULT_RAIL_WIDTH, Edge};
use dropterm::core::plugins_manifest::{
    Activation, DeclaredBand, DeclaredEdge, SHELL_BAND_ID, ScannedPlugin,
};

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

/// The left rail is built like the right (left-rail spec): the
/// floor's clamp, 280 by default, and `rail()` answering its edge
/// and its px width. An overlay answers no rail.
#[test]
fn the_left_rail_is_built_like_the_right_and_names_its_edge() {
    let mut left = PanelContainer::left_rail(100);
    assert_eq!(
        left.rail().map(|(edge, _)| edge),
        Some(RailEdge::Left),
        "the left edge"
    );
    assert_eq!(
        left.rail().map(|(_, width)| width),
        PanelContainer::right_rail(100)
            .rail()
            .map(|(_, width)| width),
        "the floor's clamp, the right rail's own"
    );
    assert_eq!(
        PanelContainer::left_rail(DEFAULT_RAIL_WIDTH).rail(),
        Some((RailEdge::Left, 280.)),
        "280 by default"
    );
    assert_eq!(
        PanelContainer::right_rail(DEFAULT_RAIL_WIDTH).rail(),
        Some((RailEdge::Right, 280.)),
        "the right rail reads the same way"
    );
    assert_eq!(
        PanelContainer::Overlay(OverlayPanel::default()).rail(),
        None,
        "an overlay is no rail"
    );
    assert!(!left.is_open(), "a rail stands by its gate");
    assert_eq!(left.close(), None, "and has no close door");
}

/// Each edge knows its side and its element id (left-rail spec):
/// the right keeps `panel-rail`, the left is `panel-rail-left`, so
/// each rail keeps its own scroll. `RailEdge::of` maps a seat.
#[test]
fn each_edge_knows_its_side_and_its_element_id() {
    assert!(!RailEdge::Right.is_left());
    assert!(RailEdge::Left.is_left());
    assert_eq!(RailEdge::Right.element_id(), "panel-rail");
    assert_eq!(RailEdge::Left.element_id(), "panel-rail-left");
    assert_eq!(
        RailEdge::of(dropterm::core::lua_host::PanelSeat::RightRail),
        RailEdge::Right
    );
    assert_eq!(
        RailEdge::of(dropterm::core::lua_host::PanelSeat::LeftRail),
        RailEdge::Left
    );
}

// --- the rail width drag (rail-resize spec) ---

use std::time::{Duration, Instant};

/// The arm: the press anchors at the width the rail has right
/// now and applies it at once; the first true move past the
/// interval applies - no grab latency carried over.
#[test]
fn a_rail_drag_arms_at_the_standing_width_and_applies_the_first_move() {
    let mut rail = EdgeRail {
        edge: RailEdge::Left,
        width: 280,
    };
    let mut drag = None;
    assert!(drag.is_none(), "nothing armed before a press");
    let t0 = Instant::now();
    // The press itself: the anchor lands, the target is the
    // standing width (no travel yet).
    let applied = rail_drag_move(&mut drag, &mut rail, RailEdge::Left, 280.0, t0, 1280.0);
    assert_eq!(applied, Some(280), "the arming apply is the standing width");
    assert_eq!(rail.width, 280);
    assert!(drag.is_some());
    let armed = drag.expect("armed");
    assert_eq!(
        armed.anchor.anchored_px, 280,
        "anchored at the standing width"
    );
    assert_eq!(armed.anchor.press_x, 280.0, "anchored at the press");
    assert_eq!(armed.edge, RailEdge::Left, "the slot names its rail");
    // The first move past the interval applies at once.
    let applied = rail_drag_move(
        &mut drag,
        &mut rail,
        RailEdge::Left,
        330.0,
        t0 + Duration::from_millis(90),
        1280.0,
    );
    assert_eq!(applied, Some(330), "the first move applies");
    assert_eq!(rail.width, 330, "the memory took it");
}

/// The two rails' directions: the right rail's inner edge is its
/// left boundary, so leftward travel widens it; the left rail's
/// is its right boundary, so rightward widens.
#[test]
fn the_right_rail_widens_leftward_and_the_left_widens_rightward() {
    let anchor = |press_x| RailDragAnchor {
        anchored_px: 280,
        press_x,
    };
    assert_eq!(
        rail_drag_target_px(RailEdge::Right, 1280.0, anchor(1000.0), 940.0),
        340,
        "the right rail follows the pointer left"
    );
    assert_eq!(
        rail_drag_target_px(RailEdge::Right, 1280.0, anchor(1000.0), 1030.0),
        250,
        "and shrinks rightward"
    );
    assert_eq!(
        rail_drag_target_px(RailEdge::Left, 1280.0, anchor(280.0), 340.0),
        340,
        "the left rail follows the pointer right"
    );
    assert_eq!(
        rail_drag_target_px(RailEdge::Left, 1280.0, anchor(280.0), 250.0),
        250,
        "and shrinks leftward"
    );
}

/// Absolute tracking: one pixel of pointer travel is one pixel of
/// rail, and travel out and back lands the target exactly where
/// it started - no accumulated drift (the height drag's own
/// rule, one axis over).
#[test]
fn rail_targets_track_the_pointer_pixel_by_pixel_without_accumulating() {
    let anchor = RailDragAnchor {
        anchored_px: 280,
        press_x: 1000.0,
    };
    // One pixel of pointer travel, one pixel of rail, four steps
    // out.
    for (pointer, target) in [(999.0, 281), (998.0, 282), (997.0, 283), (996.0, 284)] {
        assert_eq!(
            rail_drag_target_px(RailEdge::Right, 1280.0, anchor, pointer),
            target,
            "one px of travel, one px of rail"
        );
    }
    assert_eq!(
        rail_drag_target_px(RailEdge::Right, 1280.0, anchor, 1000.0),
        280,
        "the travel out and back is the anchor again"
    );
}

/// The bounds: the model's floor, a ceiling one column-room below
/// the window's width, the ceiling winning the collision on a
/// narrow window, and the target never landing below zero.
#[test]
fn rail_targets_clamp_to_the_floor_and_the_windows_room() {
    // Floor: leftward travel on a left rail past the floor clamps
    // at 160.
    let floor_anchor = RailDragAnchor {
        anchored_px: 280,
        press_x: 640.0,
    };
    assert_eq!(
        rail_drag_target_px(RailEdge::Left, 1280.0, floor_anchor, 0.0),
        MIN_RAIL_WIDTH,
        "the floor holds against a shrinking hand"
    );
    // Ceiling: an already-wide rail dragged wider stops one
    // column-room below the window.
    let wide_anchor = RailDragAnchor {
        anchored_px: 900,
        press_x: 640.0,
    };
    assert_eq!(
        rail_drag_target_px(RailEdge::Right, 1280.0, wide_anchor, 0.0),
        960,
        "the ceiling is the window less the column's room"
    );
    // Collision: on a window under 480 px the ceiling sits under
    // the floor, and the column's room wins.
    let collision_anchor = RailDragAnchor {
        anchored_px: 160,
        press_x: 300.0,
    };
    assert_eq!(
        rail_drag_target_px(RailEdge::Left, 400.0, collision_anchor, 400.0),
        80,
        "the ceiling governs a narrow window"
    );
    // Degenerate: a window no wider than the room itself targets
    // zero, not a negative.
    assert_eq!(
        rail_drag_target_px(RailEdge::Left, 300.0, collision_anchor, 400.0),
        0,
        "never below zero"
    );
}

/// The cadence rides the grab bar's shared gate: the arming
/// apply lands at once; a small fast move throttles; a
/// deadband-sized move once the interval elapses applies once.
#[test]
fn the_rail_drag_rides_the_shared_cadence_gate() {
    let mut rail = EdgeRail {
        edge: RailEdge::Left,
        width: 280,
    };
    let mut drag = None;
    let t0 = Instant::now();
    let move_at = |drag: &mut Option<RailDrag>, rail: &mut EdgeRail, x, ms| {
        rail_drag_move(
            drag,
            rail,
            RailEdge::Left,
            x,
            t0 + Duration::from_millis(ms),
            1280.0,
        )
    };
    assert_eq!(
        move_at(&mut drag, &mut rail, 280.0, 0),
        Some(280),
        "arming applies"
    );
    assert_eq!(
        move_at(&mut drag, &mut rail, 300.0, 10),
        None,
        "a deadband-sized move inside the interval throttles"
    );
    assert_eq!(rail.width, 280, "the throttled move changed nothing");
    assert_eq!(
        move_at(&mut drag, &mut rail, 330.0, 90),
        Some(330),
        "past deadband and interval, it applies"
    );
}

/// The trailing apply lands the throttled target without
/// re-arming, and a fire after the release does nothing.
#[test]
fn the_trailing_apply_lands_the_throttled_target_without_re_arming() {
    let mut rail = EdgeRail {
        edge: RailEdge::Left,
        width: 280,
    };
    let mut drag = None;
    let t0 = Instant::now();
    // The press arms at 300; the arming apply is the standing
    // width.
    assert_eq!(
        rail_drag_move(&mut drag, &mut rail, RailEdge::Left, 300.0, t0, 1280.0),
        Some(280)
    );
    // A deadband-sized move inside the interval throttles; the
    // target it implied waits for the trailing fire.
    assert_eq!(
        rail_drag_move(
            &mut drag,
            &mut rail,
            RailEdge::Left,
            340.0,
            t0 + Duration::from_millis(10),
            1280.0
        ),
        None,
        "the move inside the interval throttles"
    );
    assert_eq!(rail.width, 280);
    let fired = rail_drag_trailing(&mut drag, &mut rail, t0 + Duration::from_millis(95));
    assert_eq!(fired, Some(320), "the skipped target lands");
    assert_eq!(rail.width, 320);
    rail_drag_settle(&mut drag, &mut rail, 1280.0, 320);
    assert_eq!(
        rail_drag_trailing(&mut drag, &mut rail, t0 + Duration::from_millis(200)),
        None,
        "a fire after the release never re-arms"
    );
    assert!(
        drag.is_none(),
        "the settle took the slot; trailing left it alone"
    );
}

/// The settle: the pointer's latest x decides, the memory takes
/// the settled width, and the write comes back only when it
/// differs from the standing config width.
#[test]
fn a_release_settles_at_the_pointer_and_writes_only_if_changed() {
    let mut rail = EdgeRail {
        edge: RailEdge::Left,
        width: 280,
    };
    let mut drag = None;
    let t0 = Instant::now();
    // The press arms at 280; the move to 300 throttles inside the
    // interval, but the pointer is tracked for the settle.
    rail_drag_move(&mut drag, &mut rail, RailEdge::Left, 280.0, t0, 1280.0);
    rail_drag_move(
        &mut drag,
        &mut rail,
        RailEdge::Left,
        300.0,
        t0 + Duration::from_millis(10),
        1280.0,
    );
    assert_eq!(rail.width, 280, "the throttled move applied nothing");
    let write = rail_drag_settle(&mut drag, &mut rail, 1280.0, 280);
    assert_eq!(
        write,
        Some(300),
        "the pointer's latest x decides, not the last apply"
    );
    assert_eq!(rail.width, 300, "the memory took the settled width");
    assert!(drag.is_none(), "the settle took the slot");
    // Settling back on the standing width persists nothing: a
    // fresh drag with no travel settles where the config stands.
    let mut drag = None;
    rail_drag_move(
        &mut drag,
        &mut rail,
        RailEdge::Left,
        300.0,
        Instant::now(),
        1280.0,
    );
    let write = rail_drag_settle(&mut drag, &mut rail, 1280.0, 300);
    assert_eq!(
        write, None,
        "a drag that settles on the standing width persists nothing"
    );
    assert_eq!(rail.width, 300, "the memory still took it");
}

/// A settle with nothing armed changes nothing.
#[test]
fn a_settle_with_nothing_armed_changes_nothing() {
    let mut rail = EdgeRail {
        edge: RailEdge::Right,
        width: 280,
    };
    let mut drag = None;
    assert_eq!(rail_drag_settle(&mut drag, &mut rail, 1280.0, 280), None);
    assert_eq!(rail.width, 280, "the memory stood still");
    assert!(drag.is_none());
}

// --- the bands: the model and the state file (panel-bands, PB3) ---

/// A scanned plugin carrying only bands, as the set takes a scan:
/// `(band id, edge)` in declaration order.
fn banded(plugin: &str, bands: &[(&str, DeclaredEdge)]) -> ScannedPlugin {
    ScannedPlugin {
        id: plugin.to_owned(),
        display_name: None,
        has_script: false,
        has_manifest: true,
        activation: Activation::Lazy,
        commands: Vec::new(),
        settings: Vec::new(),
        styles: Vec::new(),
        profiles: Vec::new(),
        bands: bands
            .iter()
            .map(|(id, edge)| DeclaredBand {
                id: (*id).to_owned(),
                edge: *edge,
            })
            .collect(),
        panels: Vec::new(),
        menu: Vec::new(),
        tab_menu: Vec::new(),
        permissions: Vec::new(),
        embedded: false,
    }
}

/// A remembered entry.
fn state(edge: DeclaredEdge, hidden: bool, height_px: u32) -> BandState {
    BandState {
        edge,
        hidden,
        height_px,
    }
}

/// The scan's standing bands as `(id, edge, height)`. The strip
/// band, the set's own, is left out: it has its own pins.
fn standing(
    set: &BandSet,
    anchor: Edge,
    seated: impl Fn(&str) -> bool,
) -> Vec<(String, BandEdge, u32)> {
    set.standing(anchor, |id| id != SHELL_BAND_ID && seated(id))
        .into_iter()
        .map(|(band, edge)| (band.id.clone(), edge, band.height_px))
        .collect()
}

#[test]
fn the_merge_keeps_the_lowest_plugin_ids_declaration_of_a_shared_band() {
    // The scan is in plugin id order, so the first declaration of a
    // shared id is the lowest plugin's, and it costs no line.
    let set = BandSet::declared(&[
        banded(
            "alpha",
            &[("shared", DeclaredEdge::Top), ("a", DeclaredEdge::Free)],
        ),
        banded(
            "beta",
            &[("shared", DeclaredEdge::Bottom), ("b", DeclaredEdge::Top)],
        ),
    ]);
    let ids: Vec<(&str, DeclaredEdge)> = set
        .standing(Edge::Top, |id| id != SHELL_BAND_ID)
        .into_iter()
        .map(|(band, _)| (band.id.as_str(), band.edge))
        .collect();
    assert_eq!(
        ids,
        [
            ("shared", DeclaredEdge::Top),
            ("a", DeclaredEdge::Free),
            ("b", DeclaredEdge::Top),
        ],
        "scan order, and alpha's `shared` stands"
    );
}

#[test]
fn a_declared_band_with_no_entry_reads_its_defaults() {
    let mut set = BandSet::declared(&[banded("p", &[("chips", DeclaredEdge::Free)])]);
    set.remember(PanelsFile::default());
    let (band, _) = set.standing(Edge::Top, |id| id != SHELL_BAND_ID)[0];
    assert_eq!(band.edge, DeclaredEdge::Free);
    assert!(!band.hidden);
    assert_eq!(band.height_px, DEFAULT_BAND_HEIGHT);
}

#[test]
fn a_remembered_entry_shapes_its_band_and_an_entry_nothing_declares_waits() {
    // `a` takes its entry; `b`, with none, keeps its defaults; `gone`
    // lays nothing while nothing declares it, and its entry is kept
    // for the scan that declares it again.
    let mut set = BandSet::declared(&[banded(
        "p",
        &[("a", DeclaredEdge::Free), ("b", DeclaredEdge::Free)],
    )]);
    set.remember(PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([
            ("a".to_owned(), state(DeclaredEdge::Top, false, 40)),
            ("gone".to_owned(), state(DeclaredEdge::Bottom, true, 99)),
        ]),
        panels: BTreeMap::new(),
    });
    assert_eq!(
        standing(&set, Edge::Top, |_| true),
        [
            ("a".to_owned(), BandEdge::Top, 40),
            ("b".to_owned(), BandEdge::Bottom, DEFAULT_BAND_HEIGHT),
        ]
    );
    set.redeclare(&[banded(
        "p",
        &[("a", DeclaredEdge::Free), ("gone", DeclaredEdge::Free)],
    )]);
    assert_eq!(
        standing(&set, Edge::Top, |_| true),
        [("a".to_owned(), BandEdge::Top, 40)],
        "`gone` came back hidden, and `b` left with its declaration"
    );
    assert!(
        set.standing(Edge::Top, |_| true)
            .iter()
            .all(|(band, _)| band.id != "b")
    );
}

#[test]
fn a_redeclare_takes_the_remembered_entry_else_the_fresh_declaration() {
    // The author moves `build` to `free` and declares `chips`
    // free too. The file remembers `chips` on the top edge, so
    // only `build`, which the user never touched, follows.
    let mut set = BandSet::declared(&[banded("p", &[("build", DeclaredEdge::Top)])]);
    set.remember(PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([("chips".to_owned(), state(DeclaredEdge::Top, false, 40))]),
        panels: BTreeMap::new(),
    });
    set.redeclare(&[banded(
        "p",
        &[("build", DeclaredEdge::Free), ("chips", DeclaredEdge::Free)],
    )]);
    assert_eq!(
        standing(&set, Edge::Top, |_| true),
        [
            ("build".to_owned(), BandEdge::Bottom, DEFAULT_BAND_HEIGHT),
            ("chips".to_owned(), BandEdge::Top, 40),
        ]
    );
}

#[test]
fn free_resolves_opposite_the_anchor_on_both_anchors() {
    let set = BandSet::declared(&[banded(
        "p",
        &[("free", DeclaredEdge::Free), ("pinned", DeclaredEdge::Top)],
    )]);
    assert_eq!(
        standing(&set, Edge::Top, |_| true)
            .into_iter()
            .map(|(_, edge, _)| edge)
            .collect::<Vec<_>>(),
        [BandEdge::Bottom, BandEdge::Top]
    );
    assert_eq!(
        standing(&set, Edge::Bottom, |_| true)
            .into_iter()
            .map(|(_, edge, _)| edge)
            .collect::<Vec<_>>(),
        [BandEdge::Top, BandEdge::Top],
        "a pinned edge does not move with the anchor"
    );
}

#[test]
fn a_hidden_band_and_a_band_with_no_seated_view_lay_nothing() {
    let mut set = BandSet::declared(&[banded(
        "p",
        &[
            ("hidden", DeclaredEdge::Top),
            ("empty", DeclaredEdge::Top),
            ("seated", DeclaredEdge::Top),
            ("later", DeclaredEdge::Top),
        ],
    )]);
    set.remember(PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([("hidden".to_owned(), state(DeclaredEdge::Top, true, 28))]),
        panels: BTreeMap::new(),
    });
    assert_eq!(
        standing(&set, Edge::Top, |id| id != "empty"),
        [
            ("seated".to_owned(), BandEdge::Top, 28),
            ("later".to_owned(), BandEdge::Top, 28)
        ],
        "declaration order within the edge"
    );
    assert!(set.standing(Edge::Top, |_| false).is_empty());
}

#[test]
fn a_band_containers_door_is_its_hidden_flag() {
    let mut band = PanelContainer::Band(BandContainer {
        id: "chips".to_owned(),
        edge: DeclaredEdge::Free,
        height_px: DEFAULT_BAND_HEIGHT,
        hidden: true,
        edge_moved: false,
    });
    assert!(!band.is_open(), "a hidden band lays nothing");
    assert!(band.armed().is_none(), "a band has no delete seat");
    band.open(Some(FocusClaim("pane".to_owned())));
    assert!(band.is_open(), "open shows a band");
    assert!(band.close().is_none(), "a band holds no claim to give back");
    assert!(!band.is_open(), "close hides a band");
}

#[test]
fn the_state_file_round_trips_and_carries_its_version_and_map() {
    let file = PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([
            ("chips".to_owned(), state(DeclaredEdge::Top, false, 40)),
            (
                "build".to_owned(),
                state(DeclaredEdge::Free, true, DEFAULT_BAND_HEIGHT),
            ),
        ]),
        panels: BTreeMap::new(),
    };
    let text = file.encode();
    assert_eq!(PanelsFile::parse(&text).expect("its own text parses"), file);
    assert!(
        text.starts_with("(version:1,bands:{")
            && text.contains(r#""chips":(edge:top,hidden:false,height_px:40)"#),
        "compact RON, the version first, the bands keyed by id: {text}"
    );
    assert!(
        text.contains("chips") && text.contains("bands"),
        "keyed by band id: {text}"
    );
    // A hand-written file is the same shape.
    let hand = PanelsFile::parse(
        r#"(version: 1, bands: { "chips": (edge: top, hidden: false, height_px: 40) })"#,
    )
    .expect("a hand-written file parses");
    assert_eq!(hand.bands["chips"], state(DeclaredEdge::Top, false, 40));
}

#[test]
fn a_missing_state_file_is_the_default_state() {
    let missing = std::env::temp_dir().join("dropterm-panels-absent-state.ron");
    let (file, lines) = PanelsFile::load(&missing);
    assert_eq!(file, PanelsFile::default());
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn a_malformed_state_file_is_one_line_and_the_defaults() {
    for text in ["not ron at all", "(version: 7, bands: {})", "(bands: {})"] {
        let line = PanelsFile::parse(text).expect_err("a file that does not parse is refused");
        assert!(line.contains("using the defaults"), "for {text:?}: {line}");
    }
    let path = std::env::temp_dir().join(format!(
        "dropterm-panels-malformed-{}.ron",
        std::process::id()
    ));
    std::fs::write(&path, "not ron at all").expect("the file");
    let (file, lines) = PanelsFile::load(&path);
    let _ = std::fs::remove_file(&path);
    assert_eq!(file, PanelsFile::default());
    assert_eq!(lines.len(), 1, "{lines:?}");
}

// --- the band controls (panel-bands, PB8) ---

/// A band as its declaration makes it: at the free edge, shown,
/// the default height.
fn band(id: &str) -> BandContainer {
    BandContainer::of(&DeclaredBand {
        id: id.to_owned(),
        edge: DeclaredEdge::Free,
    })
}

/// The rows of one edge as `(kind, id)` pairs: `"strip"` for the
/// strip band, a band's id for a band.
fn named(rows: &[ColumnRow]) -> Vec<(&'static str, &str)> {
    rows.iter()
        .map(|row| match row {
            ColumnRow::Strip => ("strip", ""),
            ColumnRow::Band(id) => ("band", id.as_str()),
        })
        .collect()
}

#[test]
fn a_resize_clamps_to_the_floor_and_half_the_column() {
    let mut band = band("chips");
    band.resize(56, 800);
    assert_eq!(band.height_px, 56, "a taller band, as dragged");
    band.resize(4, 800);
    assert_eq!(band.height_px, MIN_BAND_HEIGHT, "the floor");
    band.resize(700, 800);
    assert_eq!(
        band.height_px, 400,
        "half the column: a band never takes it whole"
    );
    band.resize(56, 30);
    assert_eq!(
        band.height_px, MIN_BAND_HEIGHT,
        "a column too short for its own half keeps the floor"
    );
    band.resize(u32::MAX, 1000);
    assert_eq!(band.height_px, 500, "no overflow at the extreme");
}

#[test]
fn a_move_and_a_hide_change_the_container_and_nothing_else() {
    let mut band = band("chips");
    band.resize(56, 800);
    band.move_to(BandEdge::Top);
    assert_eq!(
        (band.id.as_str(), band.edge, band.height_px, band.hidden),
        ("chips", DeclaredEdge::Top, 56, false)
    );
    band.hide();
    assert_eq!(
        (band.edge, band.height_px, band.hidden),
        (DeclaredEdge::Top, 56, true),
        "the hide touches the flag alone"
    );
    // Through the set: a hidden band stands on neither edge.
    let mut set = BandSet::declared(&[banded("p", &[("chips", DeclaredEdge::Free)])]);
    assert_eq!(standing(&set, Edge::Top, |_| true).len(), 1);
    set.get_mut("chips").expect("the band").hide();
    assert!(standing(&set, Edge::Top, |_| true).is_empty());
    assert!(set.get_mut("nowhere").is_none());
}

#[test]
fn the_file_the_set_writes_carries_every_band_and_the_orphans() {
    let mut set = BandSet::declared(&[banded(
        "p",
        &[("chips", DeclaredEdge::Free), ("build", DeclaredEdge::Top)],
    )]);
    set.remember(PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([("gone".to_owned(), state(DeclaredEdge::Bottom, true, 99))]),
        panels: BTreeMap::new(),
    });
    set.get_mut("chips").expect("the band").resize(56, 800);
    set.get_mut("chips").expect("the band").hide();
    assert_eq!(
        set.to_file(),
        PanelsFile {
            version: PANELS_VERSION,
            panels: BTreeMap::new(),
            bands: BTreeMap::from([
                ("build".to_owned(), state(DeclaredEdge::Top, false, 28)),
                ("chips".to_owned(), state(DeclaredEdge::Free, true, 56)),
                ("gone".to_owned(), state(DeclaredEdge::Bottom, true, 99)),
                (
                    "tab-strip".to_owned(),
                    state(DeclaredEdge::Top, false, STRIP_BAND_HEIGHT)
                ),
            ]),
        },
        "each band as it stands, the strip included, and the entry nothing declares, for the next launch"
    );
}

#[test]
fn column_rows_orders_the_edges_with_the_first_declared_nearest_the_strip() {
    let mut set = BandSet::declared(&[banded(
        "p",
        &[
            ("chips", DeclaredEdge::Free),
            ("build", DeclaredEdge::Top),
            ("logs", DeclaredEdge::Free),
        ],
    )]);
    // A top-anchored drawer: the strip at its own top edge, the
    // free edge the bottom, where the free bands stand.
    let rows = column_rows(&set.standing(Edge::Top, |_| true));
    assert_eq!(
        named(&rows.bottom),
        [("band", "chips"), ("band", "logs")],
        "the free bands in declaration order"
    );
    assert_eq!(
        named(&rows.top),
        [("band", "build"), ("strip", "")],
        "the strip closes the top edge, the band above it"
    );
    // Two bands at the top edge: the order reverses, so the first
    // declared lays farthest from the strip.
    set.get_mut("logs")
        .expect("the band")
        .move_to(BandEdge::Top);
    let rows = column_rows(&set.standing(Edge::Top, |_| true));
    assert_eq!(
        named(&rows.top),
        [("band", "logs"), ("band", "build"), ("strip", "")]
    );
    assert_eq!(
        named(&rows.bottom),
        [("band", "chips")],
        "the free band keeps the free edge"
    );
    // A bottom-anchored drawer: the free edge is the top, so the
    // free bands follow the anchor there, and the strip closes the
    // group.
    let rows = column_rows(&set.standing(Edge::Bottom, |_| true));
    assert_eq!(
        named(&rows.top),
        [
            ("band", "logs"),
            ("band", "build"),
            ("band", "chips"),
            ("strip", "")
        ],
        "the strip closes its edge, the first declared just above it"
    );
    assert!(rows.bottom.is_empty(), "the free bands followed the anchor");
    // A hidden band stands in no group.
    set.get_mut("logs").expect("the band").hide();
    let rows = column_rows(&set.standing(Edge::Bottom, |_| true));
    assert_eq!(
        named(&rows.top),
        [("band", "build"), ("band", "chips"), ("strip", "")]
    );
}

// --- the strip band joins the set (panel-bands, PB12) ---

/// The strip band's id and `(edge, hidden, height)` as the set
/// holds it.
fn strip_of(set: &BandSet) -> (String, DeclaredEdge, bool, u32) {
    let mut set = set.clone();
    let strip = set.get_mut(SHELL_BAND_ID).expect("the strip band");
    (strip.id.clone(), strip.edge, strip.hidden, strip.height_px)
}

/// One band's state as the set holds it: `(edge, hidden,
/// height)`.
fn state_of(set: &BandSet, id: &str) -> (DeclaredEdge, bool, u32) {
    let mut set = set.clone();
    let band = set.get_mut(id).unwrap_or_else(|| panic!("the band `{id}`"));
    (band.edge, band.hidden, band.height_px)
}

/// The strip band is the set's own instance (panel-bands decision
/// 2): first in declaration order, whatever the scan declares,
/// at the top edge and the strip's own height, and shaped by the
/// file's entry like any band.
#[test]
fn the_strip_band_is_the_sets_own_instance_first_in_order() {
    let empty = BandSet::declared(&[]);
    assert_eq!(
        strip_of(&empty),
        (
            "tab-strip".to_owned(),
            DeclaredEdge::Top,
            false,
            STRIP_BAND_HEIGHT
        )
    );
    // Its own edge is a pinned one: the top on a bottom anchor too,
    // where a free band follows the anchor.
    assert_eq!(
        empty
            .standing(Edge::Bottom, |_| true)
            .into_iter()
            .map(|(band, edge)| (band.id.as_str(), edge))
            .collect::<Vec<_>>(),
        [("tab-strip", BandEdge::Top)]
    );
    let set = BandSet::declared(&[banded("p", &[("chips", DeclaredEdge::Free)])]);
    let ids: Vec<String> = set.ids().map(str::to_owned).collect();
    assert_eq!(
        ids,
        ["tab-strip", "chips"],
        "the strip leads the scan's bands"
    );
    // The file's entry shapes it like any band's, but never under
    // the strip's own floor: heights below it were written before
    // the bar kept padding at its edges, and that room now lives
    // in the band's height. A dragged height stays.
    let mut set = BandSet::declared(&[]);
    set.remember(PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([("tab-strip".to_owned(), state(DeclaredEdge::Top, true, 48))]),
        panels: BTreeMap::new(),
    });
    assert_eq!(state_of(&set, SHELL_BAND_ID), (DeclaredEdge::Top, true, 48));
    set.remember(PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([("tab-strip".to_owned(), state(DeclaredEdge::Top, false, 20))]),
        panels: BTreeMap::new(),
    });
    assert_eq!(
        state_of(&set, SHELL_BAND_ID),
        (DeclaredEdge::Top, false, STRIP_BAND_HEIGHT),
        "a strip memory under the floor takes the floor"
    );
}

/// The strip's own edge stands wherever nobody chose one: a rescan
/// of an unmoved strip is nobody's move, so the strip keeps its
/// default edge instead of falling back to the free one.
#[test]
fn a_rescan_leaves_an_unmoved_strip_at_its_own_edge() {
    let mut set = BandSet::declared(&[banded("p", &[("chips", DeclaredEdge::Free)])]);
    set.redeclare(&[]);
    assert_eq!(
        strip_of(&set),
        (
            "tab-strip".to_owned(),
            DeclaredEdge::Top,
            false,
            STRIP_BAND_HEIGHT
        ),
        "no entry, no move: the strip keeps its own edge"
    );
    // A session's move stands over it, as for any band.
    set.get_mut(SHELL_BAND_ID)
        .expect("the strip band")
        .move_to(BandEdge::Bottom);
    set.redeclare(&[banded("q", &[("build", DeclaredEdge::Free)])]);
    assert_eq!(
        state_of(&set, SHELL_BAND_ID),
        (DeclaredEdge::Bottom, false, STRIP_BAND_HEIGHT),
        "a moved strip keeps the move through a rescan"
    );
}

/// A strip entry still on the free edge is nobody's move: no move
/// writes `free`, so the entry was written before the strip had an
/// edge of its own. It reads as no choice - the strip lays at its
/// own edge - while the entry's hide and height stay the user's.
#[test]
fn a_strip_entry_on_the_free_edge_is_no_move_and_takes_the_strip_s_own_edge() {
    let mut set = BandSet::declared(&[]);
    set.remember(PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([("tab-strip".to_owned(), state(DeclaredEdge::Free, true, 60))]),
        panels: BTreeMap::new(),
    });
    assert_eq!(
        state_of(&set, SHELL_BAND_ID),
        (DeclaredEdge::Top, true, 60),
        "the stale edge reads as the strip's own; the hide and the height stand"
    );
    // A rescan reads the same entry the same way, and the next write
    // carries the edge the strip lays at.
    set.redeclare(&[]);
    assert_eq!(state_of(&set, SHELL_BAND_ID), (DeclaredEdge::Top, true, 60));
    assert_eq!(
        set.to_file().bands.remove(SHELL_BAND_ID),
        Some(state(DeclaredEdge::Top, true, 60))
    );
    // A hand move is a choice: a pinned entry stands as written.
    set.remember(PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([(
            "tab-strip".to_owned(),
            state(DeclaredEdge::Bottom, false, 48),
        )]),
        panels: BTreeMap::new(),
    });
    assert_eq!(
        state_of(&set, SHELL_BAND_ID),
        (DeclaredEdge::Bottom, false, 48),
        "a strip moved by hand keeps its edge"
    );
}

/// The strip never drags under its own floor (the bar's breathing
/// lives in the band's height), and a column too short for the
/// floor caps it instead of fighting the clamp.
#[test]
fn the_strip_drags_never_under_its_own_floor() {
    let mut set = BandSet::declared(&[]);
    if let Some(band) = set.get_mut(SHELL_BAND_ID) {
        band.resize(20, 800);
        assert_eq!(
            band.height_px, STRIP_BAND_HEIGHT,
            "a drag under the strip's floor takes the floor"
        );
        band.resize(100, 800);
        assert_eq!(band.height_px, 100, "a drag over it stands");
        band.resize(10, 60);
        assert_eq!(
            band.height_px,
            BandContainer::cap(60),
            "a column too short for the floor caps the strip"
        );
    } else {
        panic!("the strip band stands");
    }
}

/// A rescan keeps what the session changed (panel-bands ruling 5:
/// a hide, a move, and a resize outlive a plugin's reload). A
/// hide or a resize is always the user's. The edge is the user's
/// when a session moved it; else the file's, when it remembers
/// one; else the author's, so a declaration the author changed
/// reaches a band nobody touched. A band the scan withdraws has
/// its state banked: it comes back as it was left, and goes back
/// to the file meanwhile.
#[test]
fn a_rescan_keeps_the_live_state_and_banks_a_withdrawn_bands() {
    let scan = |ids: &[(&str, DeclaredEdge)]| vec![banded("p", ids)];
    let mut set = BandSet::declared(&scan(&[
        ("build", DeclaredEdge::Free),
        ("gone", DeclaredEdge::Free),
        ("fresh", DeclaredEdge::Free),
    ]));
    // An earlier session left `build` on the top edge.
    set.remember(PanelsFile {
        version: PANELS_VERSION,
        bands: BTreeMap::from([("build".to_owned(), state(DeclaredEdge::Top, false, 40))]),
        panels: BTreeMap::new(),
    });
    assert_eq!(
        state_of(&set, "build"),
        (DeclaredEdge::Top, false, 40),
        "the file's entry shapes a declared band"
    );
    // This session: `build` is hidden and resized, `gone` moves.
    if let Some(band) = set.get_mut("build") {
        band.hide();
        band.resize(64, 800);
    }
    if let Some(band) = set.get_mut("gone") {
        band.move_to(BandEdge::Top);
    }
    // The author moves `fresh`; nobody touched it, so the
    // declaration reaches it. `build` the author moves too: the
    // file, then the session, stand over that.
    set.redeclare(&scan(&[
        ("build", DeclaredEdge::Bottom),
        ("gone", DeclaredEdge::Free),
        ("fresh", DeclaredEdge::Top),
    ]));
    assert_eq!(
        state_of(&set, "build"),
        (DeclaredEdge::Top, true, 64),
        "the session's hide and resize stand, and the file's edge over the author's"
    );
    assert_eq!(
        state_of(&set, "gone"),
        (DeclaredEdge::Top, false, 28),
        "the session's move stands"
    );
    assert_eq!(
        state_of(&set, "fresh"),
        (DeclaredEdge::Top, false, 28),
        "an untouched band follows the author"
    );
    // The plugin withdraws `gone`: its state is banked, goes back
    // to the file, and returns with the band.
    set.redeclare(&scan(&[("build", DeclaredEdge::Free)]));
    assert!(set.get_mut("gone").is_none(), "withdrawn");
    assert_eq!(
        set.to_file().bands.remove("gone"),
        Some(state(DeclaredEdge::Top, false, 28)),
        "and its state goes back to the file"
    );
    set.redeclare(&scan(&[
        ("build", DeclaredEdge::Free),
        ("gone", DeclaredEdge::Free),
    ]));
    assert_eq!(
        state_of(&set, "gone"),
        (DeclaredEdge::Top, false, 28),
        "back as it was left"
    );
    assert_eq!(
        set.to_file().bands.get("fresh").copied(),
        None,
        "and a band nobody shaped leaves nothing behind"
    );
}

/// The strip band's existence rule (panel-bands decision 2,
/// superseded 2026-12-02 at the owner's call): any tab, or one
/// docked view. No tab and no view lays nothing.
#[test]
fn the_strip_band_stands_from_one_tab_or_one_docked_view() {
    assert!(!strip_stands(0, 0), "no tab and no view lays nothing");
    assert!(strip_stands(1, 0), "one tab stands it");
    assert!(
        strip_stands(1, 1),
        "one tab and a docked view stands the band"
    );
    assert!(strip_stands(2, 0), "two tabs stand it");
    assert!(strip_stands(7, 3));
}

/// The strip's own chrome renders from one tab (panel-bands
/// ruling 23, superseded 2026-12-02 at the owner's call): its
/// rows, the `+`, and the gear, beside a docked view too.
#[test]
fn the_strips_own_chrome_renders_from_one_tab() {
    assert_eq!(STRIP_CHROME_FROM_TABS, 1);
    assert!(!strip_shows_chrome(0), "no tab: no row, no `+`, no gear");
    assert!(strip_shows_chrome(1));
    assert!(strip_shows_chrome(2));
    assert!(strip_shows_chrome(9));
}

/// `column_rows` reads a standing strip band as the strip row at
/// its own edge, and lays no strip row when it does not stand.
#[test]
fn column_rows_takes_the_strip_band_for_the_strip_row_at_its_edge() {
    let mut set = BandSet::declared(&[banded("p", &[("build", DeclaredEdge::Free)])]);
    // A top-anchored drawer: the strip at its own top edge, the
    // free band at the free one below the pane.
    let rows = column_rows(&set.standing(Edge::Top, |_| true));
    assert_eq!(named(&rows.top), [("strip", "")]);
    assert_eq!(named(&rows.bottom), [("band", "build")]);
    // The strip does not stand: the band keeps its slot and no
    // strip row lays.
    let rows = column_rows(&set.standing(Edge::Top, |id| id != SHELL_BAND_ID));
    assert_eq!(named(&rows.bottom), [("band", "build")], "no strip row");
    assert_eq!(named(&rows.top), []);
    // The strip moved to the other edge (the band menu's door):
    // it takes its own edge, nearest the pane, and the band keeps
    // the free one.
    set.get_mut(SHELL_BAND_ID)
        .expect("the strip band")
        .move_to(BandEdge::Bottom);
    let rows = column_rows(&set.standing(Edge::Top, |_| true));
    assert_eq!(named(&rows.top), []);
    assert_eq!(named(&rows.bottom), [("strip", ""), ("band", "build")]);
}
