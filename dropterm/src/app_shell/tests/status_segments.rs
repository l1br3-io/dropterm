use super::*;
// --- the script-segment shell wiring (status-segments, SG2) ---

impl Drop for ScratchDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The rail's painted width follows its memory (rail-resize
/// spec): the seat box lays at the container's width, the scroll
/// container fills it, and both rails' selectors read their
/// bounds. The right rail gained its selector with the drag.
#[gpui::test]
fn the_rails_painted_width_follows_its_memory(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_host(
        dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
        &absent_panels_state(),
        cx,
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            if let PanelContainer::Edge(rail) = &mut shell.rail {
                rail.resize(400);
            }
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let rail = visual
        .debug_bounds("panel-rail")
        .expect("the right rail painted");
    let width = rail.size.width.as_f32();
    assert!(
        (width - 400.0).abs() <= 2.0,
        "the painted rail stands at the memory's width: {rail:?}"
    );
}

/// A restart builds the rail from its key (rail-resize spec):
/// the constructor reads the config's width, and a floor-clamped
/// hand edit still lands through the container's own clamp.
#[test]
fn the_rails_are_born_at_the_config_width() {
    let (_, rail, _) = plugin_surfaces(320);
    assert_eq!(
        rail.rail().map(|(_, width)| width),
        Some(320.0),
        "the right rail at the config's width"
    );
    let (_, rail, _) = plugin_surfaces(1);
    assert_eq!(
        rail.rail().map(|(_, width)| width),
        Some(160.0),
        "the floor holds at birth"
    );
}

/// A plugin dir whose one plugin's manifest declares the `bands`
/// array `bands`, and nothing else.
fn declare_bands(dir: &ScratchDir, bands: &str) {
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        format!(r#"{{ "bands": [{bands}] }}"#),
    )
    .expect("the manifest");
}

/// The scan's bands the set holds, hidden ones left out, as
/// `(id, edge, height)`: what a file or a rescan made of the
/// declarations, whatever stands. The strip band, the set's own,
/// is left out: it has its own pins.
fn held_bands(shell: &Shell) -> Vec<(String, crate::panels::BandEdge, u32)> {
    shell
        .bands
        .standing(Edge::Top, |id| {
            id != dropterm::core::plugins_manifest::SHELL_BAND_ID
        })
        .into_iter()
        .map(|(band, edge)| (band.id.clone(), edge, band.height_px))
        .collect()
}

/// The shell reads its bands from the path it was given
/// (panel-bands): the manifest's declarations merged with the
/// remembered state, a declared band with no entry at its
/// defaults.
#[gpui::test]
fn the_shell_reads_its_bands_from_the_path_it_was_given(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("bands-state");
    declare_bands(
        &dir,
        r#"{ "id": "build", "edge": "top" }, { "id": "chips" }"#,
    );
    let (plugins, state) = (dir.0.join("plugins"), dir.0.join("panels.ron"));
    std::fs::write(
        &state,
        crate::panels::PanelsFile {
            version: crate::panels::PANELS_VERSION,
            panels: std::collections::BTreeMap::new(),
            bands: std::collections::BTreeMap::from([(
                "chips".to_owned(),
                crate::panels::BandState {
                    edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
                    hidden: false,
                    height_px: 40,
                },
            )]),
        }
        .encode(),
    )
    .expect("the state file");
    keep_scratch(dir);
    let shell = shell_over_plugins_with_state(plugins, &state, cx);
    let standing = cx.update(|cx| held_bands(shell.read(cx)));
    assert_eq!(
        standing
            .iter()
            .map(|(id, edge, height)| (id.as_str(), *edge, *height))
            .collect::<Vec<_>>(),
        [
            ("build", crate::panels::BandEdge::Top, 28),
            ("chips", crate::panels::BandEdge::Top, 40),
        ],
        "`build` at its declared edge and default height, `chips` as its entry remembers it"
    );
}

/// A rescan re-declares the bands from the fresh scan
/// (panel-bands): a band still declared keeps its state, one that
/// left goes, and a new one starts at its defaults.
#[gpui::test]
fn a_rescan_redeclares_the_bands_from_the_fresh_scan(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("bands-rescan");
    declare_bands(&dir, r#"{ "id": "build" }, { "id": "chips" }"#);
    let (plugins, state) = (dir.0.join("plugins"), dir.0.join("panels.ron"));
    std::fs::write(
        &state,
        crate::panels::PanelsFile {
            version: crate::panels::PANELS_VERSION,
            panels: std::collections::BTreeMap::new(),
            bands: std::collections::BTreeMap::from([(
                "chips".to_owned(),
                crate::panels::BandState {
                    edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
                    hidden: false,
                    height_px: 40,
                },
            )]),
        }
        .encode(),
    )
    .expect("the state file");
    keep_scratch(dir);
    let shell = shell_over_plugins_with_state(plugins.clone(), &state, cx);

    let manifest = plugins.join("toolkit").join("plugin.json");
    std::fs::write(
        &manifest,
        r#"{ "bands": [{ "id": "logs", "edge": "bottom" }, { "id": "chips" }] }"#,
    )
    .expect("the edited manifest");
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
    let standing = cx.update(|cx| held_bands(shell.read(cx)));
    assert_eq!(
        standing
            .iter()
            .map(|(id, edge, height)| (id.as_str(), *edge, *height))
            .collect::<Vec<_>>(),
        [
            ("logs", crate::panels::BandEdge::Bottom, 28),
            ("chips", crate::panels::BandEdge::Top, 40),
        ],
        "`build` left, `logs` is new, and `chips` kept what the file remembered"
    );
}

/// With bands declared and remembered, the column is a bandless
/// shell's while no view is seated in a band (panel-bands): a
/// band nothing sits in lays nothing and costs no height.
#[gpui::test]
fn the_column_is_a_bandless_shells_while_no_view_is_seated_in_a_band(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let plain_dir = ScratchDir::new("bands-column-plain");
    let plain = shell_over_plugins(plain_dir.0.join("plugins"), cx);
    keep_scratch(plain_dir);
    let banded_dir = ScratchDir::new("bands-column-banded");
    declare_bands(
        &banded_dir,
        r#"{ "id": "chips" }, { "id": "build", "edge": "top" }"#,
    );
    let banded = shell_over_plugins(banded_dir.0.join("plugins"), cx);
    keep_scratch(banded_dir);
    let mut plain_visual = draw_rail_probe(&plain, cx);
    let mut banded_visual = draw_rail_probe(&banded, cx);
    for selector in ["probe-root", "probe-column"] {
        assert_eq!(
            banded_visual.debug_bounds(selector),
            plain_visual.debug_bounds(selector),
            "{selector}"
        );
    }
}

/// A Shell over one plugin that declares the band `build` and
/// seats a view in it beside two rail views, drained until every
/// view's answer lands: the ask names the band's view too.
fn shell_with_a_band_seated_view(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let dir = ScratchDir::new("band-seat");
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
    )
    .expect("the manifest");
    let script = [
        "local d = require('dropterm')",
        "d.panel_view('rail', { container = 'right-rail', title = 'Rail' }, function()",
        "  return { rows = { { text = 'in the rail' } } }",
        "end)",
        "d.panel_view('other', { container = 'right-rail', title = 'Other' }, function()",
        "  return { rows = { { text = 'also in the rail' } } }",
        "end)",
        "d.panel_view('inband', { container = 'build', title = 'In band' }, function()",
        "  return { rows = { { text = 'in the band' } } }",
        "end)",
    ]
    .join("\n")
        + &format!("\nd.output('{OUTPUT_SENTINEL}')");
    std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 3),
        "the registry's report lands: three views, the band's among them"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            ["rail", "other", "inband"]
                .iter()
                .all(|id| shell.panel_rail.has_content(id))
        }),
        "every view answers the ask, the band's too"
    );
    shell
}

/// A view seated in a band is still asked, and is the rail's in no
/// way (panel-bands): it paints no rail section, stands in no Side
/// panel page row, and no gap line names it.
#[gpui::test]
fn a_band_seated_view_is_still_asked_and_is_never_the_rails(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_band_seated_view(cx);
    let asked = cx.update(|cx| shell.read(cx).panel_rail.due_views());
    assert_eq!(
        asked,
        ["rail", "other", "inband"],
        "the ask names every view, one trip for all"
    );
    let mut visual = rail_on(&shell, cx);
    assert!(
        visual.debug_bounds("panel-view-rail").is_some(),
        "a rail view paints its section"
    );
    assert!(
        visual.debug_bounds("panel-view-inband").is_none(),
        "a band view paints no rail section"
    );
    let rows: Vec<String> = cx.update(|cx| {
        shell
            .read(cx)
            .rail_setting_rows(PanelSeat::RightRail)
            .into_iter()
            .map(|row| row.address)
            .collect()
    });
    assert_eq!(
        rows,
        ["rail", "other", "toolkit/zz-sentinel"],
        "the page lists the rail's views and its channel, and the band's view never"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(section_list(&["rail"]));
            assert_eq!(
                shell.note_rail_sections(),
                ["dropterm: plugins: rail sections standing but not listed: \
                         [\"other\", \"toolkit/zz-sentinel\"]"],
                "the gap line names the rail view left out, and the band's view never"
            );
        });
    });
}
