use super::*;

use crate::panels::order_rail_sections;
use crate::panels::{LaidItem, LaidRow};

/// A scratch dir with a state dir in it, and the band state
/// file's path under that.
pub(super) fn band_state_scratch(tag: &str) -> (ScratchDir, std::path::PathBuf) {
    let dir = ScratchDir::new(tag);
    let state = dir.0.join("state").join("panels.ron");
    std::fs::create_dir_all(state.parent().expect("the state dir")).expect("the state dir");
    (dir, state)
}

/// Whether `inner` lays inside `band` and clear of the lane the
/// frame keeps for its handle at the pane-facing edge: under the
/// lane for a band below the pane, above it for a band above.
pub(super) fn clear_of_the_lane(
    band: gpui::Bounds<gpui::Pixels>,
    inner: gpui::Bounds<gpui::Pixels>,
    edge: crate::panels::BandEdge,
) -> bool {
    let lane = px(crate::band::HANDLE_ROOM);
    let (top, bottom) = (band.origin.y, band.origin.y + band.size.height);
    let (inner_top, inner_bottom) = (inner.origin.y, inner.origin.y + inner.size.height);
    match edge {
        crate::panels::BandEdge::Bottom => inner_top >= top + lane && inner_bottom <= bottom,
        crate::panels::BandEdge::Top => inner_top >= top && inner_bottom <= bottom - lane,
    }
}

/// Whether `panel` floats, read off the shell.
pub(super) fn floats(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>, panel: &str) -> bool {
    cx.update(|cx| shell.read(cx).floating.floats(panel))
}

/// A band's height and edge as the shell lays it, read through
/// the shell's own stand rule: `None` when it stands no row.
pub(super) fn laid_band(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    id: &str,
) -> Option<(crate::panels::BandEdge, u32)> {
    cx.update(|cx| {
        standing_bands(shell.read(cx), Edge::Top)
            .into_iter()
            .find(|(band, _, _)| band == id)
            .map(|(_, edge, height)| (edge, height))
    })
}

/// The file's last modification, nanoseconds since the epoch.
pub(super) fn modified(state: &std::path::Path) -> u128 {
    std::fs::metadata(state)
        .expect("the file stands")
        .modified()
        .expect("a modification time")
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_nanos()
}

/// The tick's apply point for the band state file.
pub(super) fn pump_panels(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| shell.update(cx, |shell, _| shell.pump_panels_save()));
}

/// The chips band as the shell holds it: `(edge, hidden, height)`.
/// Read through the set's one accessor by id, which is the
/// mutable one: nothing in the app reads a band by id alone.
pub(super) fn read_chips_band(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> (DeclaredEdge, bool, u32) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let band = shell.bands.get_mut("chips").expect("the band");
            (band.edge, band.hidden, band.height_px)
        })
    })
}

/// The Panel the reveal seat names, when one is set.
pub(super) fn reveal_seat(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> Option<String> {
    cx.update(|cx| {
        shell
            .read(cx)
            .reveal_flash
            .as_ref()
            .map(|(panel, _)| panel.clone())
    })
}

/// Summon `panel` through its row's door; the line it cost, if any.
pub(super) fn summon(
    cx: &mut gpui::TestAppContext,
    shell: &Entity<Shell>,
    panel: &str,
) -> Option<String> {
    cx.update(|cx| shell.update(cx, |shell, cx| shell.summon_panel(panel, cx)))
}

/// Whether the written entry satisfies `check`; `false` with no
/// file.
pub(super) fn written(
    state: &std::path::Path,
    check: impl FnOnce(&crate::panels::BandState) -> bool,
) -> bool {
    written_chips(state).is_some_and(|entry| check(&entry))
}

/// The chips band's entry as the state file holds it; `None`
/// when no file stands.
pub(super) fn written_chips(state: &std::path::Path) -> Option<crate::panels::BandState> {
    let text = std::fs::read_to_string(state).ok()?;
    let mut file = crate::panels::PanelsFile::parse(&text).expect("the file parses");
    file.bands.remove("chips")
}

/// The state file as it stands, parsed.
pub(super) fn written_file(state: &std::path::Path) -> crate::panels::PanelsFile {
    let text = std::fs::read_to_string(state).expect("the file stands");
    crate::panels::PanelsFile::parse(&text).expect("the file parses")
}

/// The strip band's written entry, `None` while no file stands.
pub(super) fn written_strip(state: &std::path::Path) -> Option<crate::panels::BandState> {
    let text = std::fs::read_to_string(state).ok()?;
    let mut file = crate::panels::PanelsFile::parse(&text).expect("the file parses");
    file.bands.remove(SHELL_BAND_ID)
}

/// The text row a laid entry holds: every entry of these pins'
/// answers is one.
pub(super) fn laid_text_row(item: &LaidItem) -> &LaidRow {
    match item {
        LaidItem::Row(row) => row,
        LaidItem::Field(_) | LaidItem::Chip(_) => panic!("the entry is a text row"),
    }
}

/// The user's section list, set.
pub(super) fn section_list(entries: &[&str]) -> Vec<String> {
    entries.iter().map(|entry| (*entry).to_owned()).collect()
}

/// The shell's resolved rail order, read the way the paint and the
/// log lines read it: over the rail's own rows, handed to `read`.
pub(super) fn with_rail_order(shell: &Shell, read: impl FnOnce(&crate::panels::RailOrder<'_>)) {
    let views = shell.panel_rail.rail_views();
    read(&order_rail_sections(
        &views,
        shell.output_channels.sections(),
        shell.config.panel_rail_sections.as_deref(),
    ));
}

/// A `panels.ron` path nothing wrote: the state file's defaults,
/// and never the owner's real file.
pub(super) fn absent_panels_state() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("dropterm-panels-absent-{}.ron", std::process::id()))
}

/// The bands the shell lays for a shown drop-down with every
/// view's answer landed, at `anchor`: `(id, edge, height)`, read
/// through the shell's own stand rule, the strip band's included.
pub(super) fn standing_bands(
    shell: &Shell,
    anchor: Edge,
) -> Vec<(String, crate::panels::BandEdge, u32)> {
    shell
        .standing(anchor)
        .into_iter()
        .map(|(band, edge)| (band.id.clone(), edge, band.height_px))
        .collect()
}

#[test]
fn branch_dir_prefers_local_reported_cwd_and_skips_remote() {
    use dropterm::core::terminal::ReportedCwd;
    use std::path::Path;

    let fallback = Path::new("/fallback");
    assert_eq!(
        crate::app_shell::bands::branch_dir(Some(fallback), None, Some("box")),
        Some(fallback)
    );
    let local = ReportedCwd {
        host: Some("box".to_owned()),
        path: "/reported".to_owned(),
    };
    assert_eq!(
        crate::app_shell::bands::branch_dir(Some(fallback), Some(&local), Some("box")),
        Some(Path::new("/reported"))
    );
    let remote = ReportedCwd {
        host: Some("web-prod".to_owned()),
        path: "/srv/app".to_owned(),
    };
    assert_eq!(
        crate::app_shell::bands::branch_dir(Some(fallback), Some(&remote), Some("box")),
        None
    );
}

#[test]
fn active_shell_name_uses_the_pane_s_shell_for_shell_profiles_and_falls_back_otherwise() {
    let config = DropTermConfig {
        shell: Some("/bin/sh".to_owned()),
        ..DropTermConfig::default()
    };
    assert_eq!(
        crate::app_shell::bands::active_shell_name("/usr/bin/zsh", &config),
        "/usr/bin/zsh"
    );
    assert_eq!(
        crate::app_shell::bands::active_shell_name("htop", &config),
        "/bin/sh"
    );
    assert_eq!(
        crate::app_shell::bands::active_shell_name("", &config),
        "/bin/sh"
    );
}
