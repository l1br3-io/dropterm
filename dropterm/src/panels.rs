// SPDX-License-Identifier: GPL-3.0-only

//! The host-owned panel containers (panel-containers spec): named
//! regions the shell declares and positions — the fixed-workbench
//! moment. Three kinds in this enum: an edge rail per side (the
//! containers `panel-slot` docks a right-rail view into and `left-rail`
//! a left-rail view, each behind its own config gate), overlay panels
//! (the images panel's genus), and bands (the panel-bands spec: strips
//! at the drawer column's top or bottom edge, which a plugin's manifest
//! may declare too). Pure state: the shell owns the transitions, this
//! module pins them headless; the shell's rail painter reads a
//! container's edge and width off it.

/// The edge an edge-rail container rides: one per side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailEdge {
    Right,
    Left,
}

impl RailEdge {
    /// The rail a view seats on, as the registry's row names it.
    pub fn of(seat: dropterm::core::lua_host::PanelSeat) -> Self {
        match seat {
            dropterm::core::lua_host::PanelSeat::RightRail => RailEdge::Right,
            dropterm::core::lua_host::PanelSeat::LeftRail => RailEdge::Left,
        }
    }

    /// Whether this is the left rail, whose border faces right.
    pub fn is_left(self) -> bool {
        self == RailEdge::Left
    }

    /// The rail's scroll container id: each rail keeps its own scroll,
    /// and the right's is the id it has always had.
    pub fn element_id(self) -> &'static str {
        match self {
            RailEdge::Right => "panel-rail",
            RailEdge::Left => "panel-rail-left",
        }
    }
}

/// The rail's width floor and default live in `core::config`
/// (rail-resize spec): the config clamp and the rail model's resize
/// both need them and core must not import shell code, so the
/// constants sit beside the `width_percent` band and the floor
/// re-exports here. The default has no shell-side reader - the
/// config default is its only reader.
pub use dropterm::core::config::MIN_RAIL_WIDTH;

/// The open state's focus-return claim: an opaque token the shell
/// maps to the real handle that held the keyboard at open. The
/// model carries it back at close — the shell hands the keyboard
/// there (the modal repairs' own shape, one abstraction up).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusClaim(pub String);

/// One edge-rail container: declared, sized by the per-edge memory
/// (the stood default — one memory per edge, not per consumer), and
/// standing behind its own config gate.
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
/// script at runtime; a band is also declared by a plugin's manifest
/// (panel-bands). `panel-slot` registers views into these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelContainer {
    Edge(EdgeRail),
    Overlay(OverlayPanel),
    #[cfg_attr(
        all(not(test), any(target_os = "linux", target_os = "macos")),
        expect(
            dead_code,
            reason = "the column constructs bands once a view seats into one"
        )
    )]
    Band(BandContainer),
}

impl PanelContainer {
    /// The declared right rail at a width, clamped to the floor.
    pub fn right_rail(width: u32) -> Self {
        Self::edge_rail(RailEdge::Right, width)
    }

    /// The declared left rail at a width, the right rail's twin
    /// (left-rail spec).
    pub fn left_rail(width: u32) -> Self {
        Self::edge_rail(RailEdge::Left, width)
    }

    fn edge_rail(edge: RailEdge, width: u32) -> Self {
        PanelContainer::Edge(EdgeRail {
            edge,
            width: width.max(MIN_RAIL_WIDTH),
        })
    }

    /// The Edge kind's edge and px width. `None` for an overlay or a
    /// band. The shell's rail painter reads the width off a standing
    /// rail, and takes the edge from the seat that named it.
    pub fn rail(&self) -> Option<(RailEdge, f32)> {
        match self {
            PanelContainer::Edge(rail) => Some((rail.edge, rail.width_px())),
            PanelContainer::Overlay(_) | PanelContainer::Band(_) => None,
        }
    }

    /// The overlay's armed delete row, read-only (the render's
    /// cluster choice). `None` for a rail — no delete seat there.
    pub fn armed(&self) -> Option<&std::path::Path> {
        match self {
            PanelContainer::Overlay(overlay) => overlay.armed.as_deref(),
            PanelContainer::Edge(_) | PanelContainer::Band(_) => None,
        }
    }

    /// The container's open door: an overlay that takes the keyboard
    /// records where it sat (`Some`); the images panel's genus never
    /// does (`None` — the pane keeps the keyboard under its veil). An
    /// edge rail's door is the config gate, never this transition. A
    /// band's door is its hidden flag: open shows it, and a band
    /// keeps no claim.
    pub fn open(&mut self, claim: Option<FocusClaim>) {
        if let PanelContainer::Overlay(overlay) = self
            && !overlay.open
        {
            overlay.open = true;
            overlay.focus_claim = claim;
        }
        if let PanelContainer::Band(band) = self {
            band.hidden = false;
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
            PanelContainer::Band(band) => {
                band.hidden = true;
                None
            }
        }
    }

    /// Whether the container stands open (an overlay's door; an edge
    /// rail stands by its gate — never this model's).
    pub fn is_open(&self) -> bool {
        match self {
            PanelContainer::Overlay(overlay) => overlay.open,
            PanelContainer::Edge(_) => false,
            PanelContainer::Band(band) => !band.hidden,
        }
    }
}

impl EdgeRail {
    /// Resize the rail: the edge's memory, clamped to the floor.
    /// The memory survives open/close whole — there is no close for
    /// a rail, only the gate. The echo's width sync calls it
    /// (rail-resize spec); the settle lands through the target fn's
    /// own bounds, the pin holds the clamp rule.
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

// --- the rail width drag (rail-resize spec) ---

use std::time::Instant;

use dropterm::core::geometry::drag_apply_due;

/// The drawer column's guaranteed room: a rail's ceiling sits this
/// far below the window's width, so whichever rails stand, the
/// column the terminal paints into keeps at least this much.
pub const MIN_COLUMN_ROOM_PX: f32 = 320.0;

/// The pure anchor a rail width drag recomputes every target from:
/// the width the rail had when the drag armed, and the pointer's
/// window x at the arm. Targets recompute absolutely — never by
/// accumulating deltas — because the rail is layout inside a fixed
/// window, so travel since the arm is exact; the height drag's
/// `applied` rebase has no job here, because nothing in the rail's
/// window moves as it grows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailDragAnchor {
    /// The rail width (px) when the drag armed.
    pub anchored_px: u32,
    /// The pointer's window-absolute x when the drag armed.
    pub press_x: f32,
}

/// A live rail width drag's runtime state: which rail it moves, the
/// pure anchor, the latest reported pointer x (the settle uses the
/// latest move, not the last target the cadence landed), the last
/// live apply for the change-gated apply cadence, and the window
/// width the last move ran under (the trailing fire's bounds
/// context — the shell's tick keeps no window). The state sits in
/// the shell's one armed-drag slot, beside the containers —
/// `EdgeRail` is a plain value type and this carries an `Instant`,
/// the height drag's own split (`Drag` on the machine, the height
/// in the geometry).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailDrag {
    /// The rail this drag moves: it names the dragged container and
    /// the settle's direction.
    pub edge: RailEdge,
    pub anchor: RailDragAnchor,
    pub pointer_x: f32,
    /// The last live apply, for the cadence gate.
    pub applied: Option<(Instant, u32)>,
    /// The window's width as of the last move.
    pub window_width: f32,
}

/// Arm-or-track a live rail width drag: arms on the press —
/// anchored at the width the rail has right now — then retargets
/// absolutely per move in pixels: one pixel of pointer travel is one
/// pixel of rail. The arming apply is the standing width, and later
/// applies pass the grab bar's shared cadence gate
/// (`drag_apply_due`): every apply reflows the terminal column and
/// its pty, the same storm the height drag's interval bounds, so a
/// fast drag cannot storm the pipeline; skipped targets land via the
/// trailing apply, and the release settle is exact and immediate.
/// `drag` is the caller's one armed slot (`None` before the press),
/// `rail` the dragged rail's container. Returns the width this move
/// applied, `None` when the gate throttled it.
pub fn rail_drag_move(
    drag: &mut Option<RailDrag>,
    rail: &mut EdgeRail,
    edge: RailEdge,
    pointer_x: f32,
    now: Instant,
    window_width: f32,
) -> Option<u32> {
    let armed_px = rail.width;
    let slot = drag.get_or_insert(RailDrag {
        edge,
        anchor: RailDragAnchor {
            anchored_px: armed_px,
            press_x: pointer_x,
        },
        pointer_x,
        applied: None,
        window_width,
    });
    slot.pointer_x = pointer_x;
    slot.window_width = window_width;
    let (anchor, applied) = (slot.anchor, slot.applied);
    let target = rail_drag_target_px(edge, window_width, anchor, pointer_x);
    if !drag_apply_due(applied, now, target) {
        return None;
    }
    slot.applied = Some((now, target));
    rail.width = target;
    Some(target)
}

/// The trailing apply of a throttled live drag: recompute from the
/// latest reported pointer and apply if the gate allows; a fire
/// after the drag ended (or with nothing armed) does nothing — and
/// never re-arms itself. The window width comes from the slot (the
/// shell's tick keeps no window).
pub fn rail_drag_trailing(
    drag: &mut Option<RailDrag>,
    rail: &mut EdgeRail,
    now: Instant,
) -> Option<u32> {
    let armed = drag.as_ref()?;
    let (edge, pointer_x, window_width) = (armed.edge, armed.pointer_x, armed.window_width);
    rail_drag_move(drag, rail, edge, pointer_x, now, window_width)
}

/// The drag's release settle: the pointer's latest x decides — the
/// release is exact and immediate, wherever the cadence landed — the
/// rail's memory takes the settled width under the same bounds the
/// target math owns, and the return is the settled px when it
/// differs from `config_px`, the persisted half's
/// write-only-if-changed: a drag settling back on the standing width
/// persists nothing. The slot is taken whole - a settle with nothing
/// armed changes nothing, and one with a drag leaves the slot empty.
pub fn rail_drag_settle(
    drag: &mut Option<RailDrag>,
    rail: &mut EdgeRail,
    window_width: f32,
    config_px: u32,
) -> Option<u32> {
    let armed = drag.take()?;
    let settled = rail_drag_target_px(armed.edge, window_width, armed.anchor, armed.pointer_x);
    rail.width = settled;
    (settled != config_px).then_some(settled)
}

/// The pixel width a rail drag currently implies: `pointer_x` is the
/// pointer's *window-absolute* x this move. The rail's inner edge
/// follows the pointer — the right rail's inner edge is its left
/// boundary, so leftward travel widens it; the left rail widens
/// rightward — and the target recomputes absolutely from the
/// press-time anchor. Bounds: the model's floor, and a ceiling one
/// [`MIN_COLUMN_ROOM_PX`] below the window's width; the ceiling
/// wins the collision (a window narrower than floor plus room), and
/// the target never lands below zero.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "px-band drag math: rail px < 2^24 exact in f32; round+clamp keeps px nonnegative"
)]
pub fn rail_drag_target_px(
    edge: RailEdge,
    window_width: f32,
    drag: RailDragAnchor,
    pointer_x: f32,
) -> u32 {
    let travel = match edge {
        // Inner edge on the left: dragging left grows.
        RailEdge::Right => drag.press_x - pointer_x,
        // Inner edge on the right: dragging right grows.
        RailEdge::Left => pointer_x - drag.press_x,
    };
    let ceiling = (window_width - MIN_COLUMN_ROOM_PX).max(0.0);
    let bounded = (drag.anchored_px as f32 + travel)
        .round()
        .clamp(0.0, ceiling);
    let floor = MIN_RAIL_WIDTH as f32;
    bounded.max(floor.min(ceiling)) as u32
}

// --- the bands: the model and the state file (panel-bands spec) ---

use dropterm::core::lua_host::PanelSeat;
use dropterm::core::plugins_manifest::{
    DeclaredBand, DeclaredEdge, SHELL_BAND_ID, ScannedPlugin, SummonAct,
};
use serde::{Deserialize, Serialize};

/// A band's height when nothing remembers another (panel-bands
/// spec): one chip row.
pub const DEFAULT_BAND_HEIGHT: u32 = 28;

/// A band's height floor: a band cannot shrink to nothing, and a
/// remembered height below it reads the floor.
pub const MIN_BAND_HEIGHT: u32 = 20;

/// The drawer-column edge a band lays at (panel-bands spec), once a
/// `free` edge is resolved against the anchor. A type of its own: the
/// drawer's `Edge` names the anchor, and `RailEdge` the rails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandEdge {
    Top,
    Bottom,
}

impl BandEdge {
    /// Where a band lays: its own edge when it has one, else the
    /// edge opposite the drawer's anchor.
    pub fn resolve(edge: DeclaredEdge, anchor: dropterm::core::config::Edge) -> Self {
        match edge {
            DeclaredEdge::Top => Self::Top,
            DeclaredEdge::Bottom => Self::Bottom,
            DeclaredEdge::Free => match anchor {
                dropterm::core::config::Edge::Top => Self::Bottom,
                dropterm::core::config::Edge::Bottom => Self::Top,
            },
        }
    }
}

/// One band container (panel-bands spec): a slim strip docked to the
/// drawer column's top or bottom edge, declared by a plugin's
/// manifest or by the shell. The edge is the declared or the
/// user-set one, `free` included; it resolves at the lay. The height
/// and the hidden flag are the user's, remembered in `panels.ron`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BandContainer {
    pub id: String,
    pub edge: DeclaredEdge,
    pub height_px: u32,
    pub hidden: bool,
    /// Whether a session moved the edge. A rescan keeps a moved edge
    /// over the file's memory and the author's declaration; an edge
    /// nobody moved takes the file's, else the author's.
    edge_moved: bool,
}

impl BandContainer {
    /// The edge the strip band holds until a hand moves it: the
    /// column's top, whatever the screen anchor. A pinned edge, not
    /// `free`: the tab bar does not follow the anchor.
    const STRIP_EDGE: DeclaredEdge = DeclaredEdge::Top;

    /// A declared band as it starts: at its declared edge, shown, at
    /// the default height.
    fn of(declared: &DeclaredBand) -> Self {
        Self {
            id: declared.id.clone(),
            edge: declared.edge,
            height_px: DEFAULT_BAND_HEIGHT,
            hidden: false,
            edge_moved: false,
        }
    }

    /// The shell's own band, the strip (panel-bands decision 2): the
    /// reserved id, [`Self::STRIP_EDGE`], and its own default height.
    pub(crate) fn strip() -> Self {
        Self {
            id: SHELL_BAND_ID.to_owned(),
            edge: Self::STRIP_EDGE,
            height_px: STRIP_BAND_HEIGHT,
            hidden: false,
            edge_moved: false,
        }
    }

    /// The band's height when nothing remembers another: the strip's
    /// own, every other band's default.
    fn default_height(&self) -> u32 {
        if self.id == SHELL_BAND_ID {
            STRIP_BAND_HEIGHT
        } else {
            DEFAULT_BAND_HEIGHT
        }
    }

    /// What `panels.ron` remembers for the band, as it stands.
    fn state(&self) -> BandState {
        BandState {
            edge: self.edge,
            hidden: self.hidden,
            height_px: self.height_px,
        }
    }

    /// The most a band takes of a column `column_px` tall: half of
    /// it, and never under the height floor, so a short column still
    /// lays a band. A drag clamps to it, and a band growing to wrap
    /// its chips stops there.
    pub fn cap(column_px: u32) -> u32 {
        (column_px / 2).max(MIN_BAND_HEIGHT)
    }

    /// The least height the band lays at: a chips band takes the
    /// shared floor; the strip takes its own default, which carries
    /// the bar's breathing (`tab_bar::STRIP_PAD_Y`) — a shorter strip
    /// crushes the pills instead of the padding.
    fn min_height(&self) -> u32 {
        if self.id == SHELL_BAND_ID {
            STRIP_BAND_HEIGHT
        } else {
            MIN_BAND_HEIGHT
        }
    }

    /// Resize the band to `height_px`, clamped (panel-bands spec, the
    /// open question's heights): never under the floor, never over
    /// [`Self::cap`], so a band never takes the column whole. A column
    /// too short for the floor caps it.
    pub fn resize(&mut self, height_px: u32, column_px: u32) {
        let cap = Self::cap(column_px);
        self.height_px = height_px.clamp(self.min_height().min(cap), cap);
    }

    /// Move the band to the column's `edge`.
    pub fn move_to(&mut self, edge: BandEdge) {
        self.edge = match edge {
            BandEdge::Top => DeclaredEdge::Top,
            BandEdge::Bottom => DeclaredEdge::Bottom,
        };
        self.edge_moved = true;
    }

    /// Hide the band: it lays nothing and costs no height, its seat
    /// and its views' content standing.
    pub fn hide(&mut self) {
        self.hidden = true;
    }

    /// Take what the file remembers: the edge, the hidden flag, and
    /// the height over its floor. A strip height under the strip's own
    /// floor takes the floor: entries below it were written before the
    /// bar kept padding at its edges, and that room now lives in the
    /// band's height.
    fn remember(&mut self, state: BandState) {
        self.edge = state.edge;
        self.hidden = state.hidden;
        self.height_px = state.height_px.max(self.min_height());
    }
}

/// What `panels.ron` remembers for one band (panel-bands spec).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BandState {
    pub edge: DeclaredEdge,
    pub hidden: bool,
    pub height_px: u32,
}

/// The schema version `panels.ron` carries, as `session.ron` carries
/// its own: a file of another version is one line and the defaults.
pub const PANELS_VERSION: u32 = 1;

/// `panels.ron`'s shape (panel-bands spec): the version, a `bands`
/// map keyed by band id, and (panel-float) a `panels` map of each
/// floating Panel's remembered bounds. The map rides version 1 with a
/// default, so a file written before it parses, and nothing bumps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelsFile {
    pub version: u32,
    #[serde(default)]
    pub bands: BTreeMap<String, BandState>,
    #[serde(default)]
    pub panels: BTreeMap<String, PanelBounds>,
}

impl Default for PanelsFile {
    fn default() -> Self {
        Self {
            version: PANELS_VERSION,
            bands: BTreeMap::new(),
            panels: BTreeMap::new(),
        }
    }
}

impl PanelsFile {
    /// The file at `path`, with the lines it cost. A missing file is
    /// the default state at no line; one that does not parse, or
    /// carries another version, is one line and the defaults. Nothing
    /// is quarantined, unlike `session.ron`.
    pub fn load(path: &std::path::Path) -> (Self, Vec<String>) {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return (Self::default(), Vec::new());
            }
            Err(err) => {
                return (
                    Self::default(),
                    vec![format!(
                        "{} is unreadable: {err}; using the defaults",
                        path.display()
                    )],
                );
            }
        };
        match Self::parse(&text) {
            Ok(file) => (file, Vec::new()),
            Err(line) => (Self::default(), vec![line]),
        }
    }

    /// The file's text; `Err` is the one line a malformed text, or
    /// another version, costs.
    pub fn parse(text: &str) -> Result<Self, String> {
        match ron::from_str::<Self>(text) {
            Ok(file) if file.version == PANELS_VERSION => Ok(file),
            Ok(file) => Err(format!(
                "panels.ron carries version {}, not {PANELS_VERSION}; using the defaults",
                file.version
            )),
            Err(err) => Err(format!(
                "panels.ron does not parse: {err}; using the defaults"
            )),
        }
    }

    /// The file as `panels.ron`'s text.
    pub fn encode(&self) -> String {
        ron::to_string(self).expect("a map of plain values always serializes")
    }
}

/// The drawer column's bands (panel-bands spec): what the manifests
/// declare, merged with what `panels.ron` remembers. Pure state: the
/// shell owns the transitions.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BandSet {
    /// The declared bands, in scan order.
    bands: Vec<BandContainer>,
    /// The remembered entries, kept whole: an entry nothing declares
    /// waits here for the scan that declares it, and goes back to the
    /// file.
    remembered: BTreeMap<String, BandState>,
}

impl BandSet {
    /// The bands a scan declares, each at its defaults.
    pub fn declared(scan: &[ScannedPlugin]) -> Self {
        let mut set = Self::default();
        set.redeclare(scan);
        set
    }

    /// A scan's declarations, the strip band's own first. The scan is
    /// in plugin id order, so the lowest plugin's declaration of a
    /// shared id stands, at no line. A band the set already holds
    /// keeps what the session made of it (panel-bands ruling 5): a
    /// hide or a resize is the user's, and the edge is the user's when
    /// a session moved it. An edge nobody moved takes what the file
    /// remembers, else the declaration, so a declaration the author
    /// changed reaches a band nobody touched. A band the scan no
    /// longer declares has its state banked when the user shaped it:
    /// it comes back as it was left, and goes back to the file
    /// meanwhile.
    pub fn redeclare(&mut self, scan: &[ScannedPlugin]) {
        let live = std::mem::take(&mut self.bands);
        let declared = |id: &str| {
            scan.iter()
                .flat_map(|plugin| &plugin.bands)
                .find(|band| band.id == id)
        };
        let mut bands: Vec<BandContainer> = Vec::new();
        for id in std::iter::once(SHELL_BAND_ID).chain(
            scan.iter()
                .flat_map(|plugin| &plugin.bands)
                .map(|band| band.id.as_str()),
        ) {
            if bands.iter().any(|band| band.id == id) {
                continue;
            }
            let remembered = self.remembered.get(id).copied();
            let Some(live_band) = live.iter().find(|band| band.id == id) else {
                let mut band = if id == SHELL_BAND_ID {
                    BandContainer::strip()
                } else {
                    BandContainer::of(declared(id).expect("a scanned band is declared"))
                };
                if let Some(state) = remembered {
                    band.remember(state);
                }
                bands.push(band);
                continue;
            };
            let mut band = live_band.clone();
            if !band.edge_moved {
                // No manifest declares the strip, so its own edge
                // stands for the declaration.
                band.edge = remembered.map_or_else(
                    || declared(id).map_or(BandContainer::STRIP_EDGE, |band| band.edge),
                    |state| state.edge,
                );
            }
            bands.push(band);
        }
        for band in &live {
            let withdrawn = !bands.iter().any(|standing| standing.id == band.id);
            let shaped = band.edge_moved
                || band.hidden
                || band.height_px != band.default_height()
                || self.remembered.contains_key(&band.id);
            if withdrawn && shaped {
                self.remembered.insert(band.id.clone(), band.state());
            }
        }
        self.bands = bands;
    }

    /// Merge the remembered state: a declared band with an entry
    /// takes it; an entry nothing declares is kept and lays nothing.
    /// A strip entry on the free edge is no choice of edge, so the
    /// strip's own edge stands over it.
    pub fn remember(&mut self, mut file: PanelsFile) {
        // No move writes `free`, so a strip entry carrying it is
        // nobody's pick: its hide and height are the user's, its edge
        // is not.
        if let Some(strip) = file.bands.get_mut(SHELL_BAND_ID)
            && strip.edge == DeclaredEdge::Free
        {
            strip.edge = BandContainer::STRIP_EDGE;
        }
        self.remembered = file.bands;
        for band in &mut self.bands {
            if let Some(state) = self.remembered.get(&band.id).copied() {
                band.remember(state);
            }
        }
    }

    /// The bands that lay, in declaration order, each at its resolved
    /// edge: a hidden band lays nothing, and so does a band no view
    /// is seated in (it costs no height).
    pub fn standing(
        &self,
        anchor: dropterm::core::config::Edge,
        seated: impl Fn(&str) -> bool,
    ) -> Vec<(&BandContainer, BandEdge)> {
        self.bands
            .iter()
            .filter(|band| !band.hidden && seated(&band.id))
            .map(|band| (band, BandEdge::resolve(band.edge, anchor)))
            .collect()
    }

    /// The band `id`, to read it — the checkmark half of the context
    /// menu's More folder, the state [`Self::get_mut`] changes.
    pub fn get(&self, id: &str) -> Option<&BandContainer> {
        self.bands.iter().find(|band| band.id == id)
    }

    /// The band `id`, to change it.
    pub fn get_mut(&mut self, id: &str) -> Option<&mut BandContainer> {
        self.bands.iter_mut().find(|band| band.id == id)
    }

    /// Every band's id, shown or hidden alike, in declaration order.
    pub fn ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.bands.iter().map(|band| band.id.as_str())
    }

    /// The state file as the set would write it (panel-bands spec):
    /// every declared band as it stands, and the entries nothing
    /// declares, kept for the scan that declares them again.
    pub fn to_file(&self) -> PanelsFile {
        let mut bands = self.remembered.clone();
        bands.extend(
            self.bands
                .iter()
                .map(|band| (band.id.clone(), band.state())),
        );
        PanelsFile {
            version: PANELS_VERSION,
            bands,
            panels: BTreeMap::new(),
        }
    }
}

/// The strip band's height in px when nothing remembers another
/// (panel-bands decision 20): the height the fixed tab strip had,
/// grown by the bar's breathing and its free edge's mirror of the
/// frame's own room (`tab_bar::STRIP_PAD_Y` and
/// `crate::band::HANDLE_ROOM`, both edges of the pills), which the
/// band's height now carries. It is also the strip's floor: a file's
/// entry under it was written before the bar kept padding, and takes
/// it.
pub const STRIP_BAND_HEIGHT: u32 = 48;

/// The tabs a strip band needs before it shows its own chrome
/// (panel-bands ruling 23, superseded 2026-12-02 at the owner's
/// call): its rows, the `+`, and the gear. One tab shows them.
pub const STRIP_CHROME_FROM_TABS: usize = 1;

/// The strip band's existence rule (panel-bands decision 2,
/// superseded 2026-12-02 at the owner's call): any tab, or one
/// docked view. No tab and no view lays nothing.
pub fn strip_stands(tab_count: usize, docked_views: usize) -> bool {
    strip_shows_chrome(tab_count) || docked_views > 0
}

/// Whether the strip band shows its own chrome, its rows, the `+`,
/// and the gear (panel-bands ruling 23, superseded 2026-12-02 at the
/// owner's call): from one tab on, so a docked view never stands
/// alone.
pub fn strip_shows_chrome(tab_count: usize) -> bool {
    tab_count >= STRIP_CHROME_FROM_TABS
}

/// One row of a column edge (panel-bands decision 4): the strip band,
/// or a band by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnRow {
    Strip,
    Band(String),
}

/// The column's two edge groups (panel-bands decision 4), each top to
/// bottom: the bottom group under the pane, the top group above it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ColumnRows {
    pub top: Vec<ColumnRow>,
    pub bottom: Vec<ColumnRow>,
}

/// The column's rows per edge (panel-bands decision 4) over the bands
/// that stand. The strip band, when it stands, is the strip row: it
/// is home at its own edge, nearest the pane, and the first declared
/// band lays nearest it. A strip band that does not stand (no tab
/// and no docked view, or hidden) lays no strip row, and the other
/// bands keep their slots.
pub fn column_rows(standing: &[(&BandContainer, BandEdge)]) -> ColumnRows {
    let (mut top, mut bottom): (Vec<ColumnRow>, Vec<ColumnRow>) = (Vec::new(), Vec::new());
    for (band, edge) in standing {
        let row = if band.id == SHELL_BAND_ID {
            ColumnRow::Strip
        } else {
            ColumnRow::Band(band.id.clone())
        };
        match edge {
            BandEdge::Bottom => bottom.push(row),
            BandEdge::Top => top.push(row),
        }
    }
    // At the top edge the rows reverse, so the band first declared
    // lays nearest the pane, and so nearest the strip when it stands
    // above: the strip closes its edge.
    top.reverse();
    ColumnRows { top, bottom }
}

// --- the chip fit (panel-bands spec) ---

/// A chip's two widths in px: as written, and elided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChipWidth {
    pub natural: f32,
    pub elided: f32,
}

/// Where the fit put one chip: its index among the chips it was
/// given, and whether it lays elided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChipPlace {
    pub index: usize,
    pub elided: bool,
}

/// How many chip rows a band `height_px` tall lays: one at the
/// default height, one more per height unit, never none.
pub fn band_rows(height_px: u32) -> usize {
    usize::try_from((height_px / DEFAULT_BAND_HEIGHT).max(1)).unwrap_or(1)
}

/// The height `rows` chip rows lay in, the inverse of [`band_rows`]
/// over a whole count: one height unit per row, and nothing for none.
/// A count past u32 saturates.
pub fn rows_height(rows: usize) -> u32 {
    u32::try_from(rows)
        .unwrap_or(u32::MAX)
        .saturating_mul(DEFAULT_BAND_HEIGHT)
}

/// The chip fit (panel-bands rulings 26 and 29). Chips lay left to
/// right in the order given, with no right cluster and no
/// separators, and wrap onto further rows while the band has them.
/// On the last row a chip that does not fit finds one remedy, the
/// longest chip on the row eliding, and when that does not seat it,
/// it drops and costs no space: the chips after it take the room.
pub fn fit_chips<T>(
    width: f32,
    rows: usize,
    gap: f32,
    chips: &[T],
    width_of: impl Fn(&T) -> ChipWidth,
) -> Vec<Vec<ChipPlace>> {
    let widths: Vec<ChipWidth> = chips.iter().map(&width_of).collect();
    let rows = rows.max(1);
    let laid_width = |row: &[ChipPlace]| -> f32 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a chip count as f32: a row holds a handful of chips, exact in any mantissa"
        )]
        let gaps = gap * (row.len().saturating_sub(1)) as f32;
        row.iter()
            .map(|place| {
                let chip = widths[place.index];
                if place.elided {
                    chip.elided
                } else {
                    chip.natural
                }
            })
            .sum::<f32>()
            + gaps
    };
    let seats = |row: &[ChipPlace], next: f32| -> bool {
        laid_width(row) + if row.is_empty() { 0.0 } else { gap } + next <= width
    };
    let mut laid: Vec<Vec<ChipPlace>> = Vec::new();
    for index in 0..widths.len() {
        let chip = widths[index];
        let natural = ChipPlace {
            index,
            elided: false,
        };
        let elided = ChipPlace {
            index,
            elided: true,
        };
        if let Some(row) = laid.last_mut()
            && seats(row, chip.natural)
        {
            row.push(natural);
        } else if laid.len() < rows && chip.natural <= width {
            laid.push(vec![natural]);
        } else if laid.len() < rows && chip.elided <= width {
            // Wider than any row whole, with a row still to come:
            // it wraps to that row elided. The last row's remedies
            // are the last row's; they never squeeze the row before
            // it.
            laid.push(vec![elided]);
        } else if laid.is_empty() {
            // Wider than the band even elided, with no row to share:
            // nothing lays.
        } else {
            // The last row overflows: one remedy, the longest chip on
            // the row eliding, seats the newcomer whole.
            let last = laid.len() - 1;
            let row = &mut laid[last];
            let longest = row
                .iter()
                .enumerate()
                .filter(|(_, place)| !place.elided)
                .max_by(|(_, a), (_, b)| {
                    widths[a.index].natural.total_cmp(&widths[b.index].natural)
                });
            let mut seated = false;
            if let Some((slot, _)) = longest
                && widths[row[slot].index].natural > chip.natural
            {
                row[slot].elided = true;
                if seats(row, chip.natural) {
                    row.push(natural);
                    seated = true;
                } else {
                    row[slot].elided = false;
                }
            }
            if !seated && seats(row, chip.elided) {
                row.push(elided);
            }
        }
    }
    laid
}

/// The chip fit behind leading chips that drop first (panel-bands
/// decision 8): the shell's own chips lead the chips band, and when
/// the band overflows they give their seats in order, before the fit's
/// own end drops, so the chips after them stand. `drops_first` counts
/// those leading chips; at zero, or with room for every chip, this is
/// [`fit_chips`]. The places still index `chips`.
pub fn fit_chips_leading<T>(
    width: f32,
    rows: usize,
    gap: f32,
    chips: &[T],
    width_of: impl Fn(&T) -> ChipWidth,
    drops_first: usize,
) -> Vec<Vec<ChipPlace>> {
    let laid = fit_chips(width, rows, gap, chips, &width_of);
    let seated: usize = laid.iter().map(Vec::len).sum();
    if drops_first == 0 || seated == chips.len() {
        return laid;
    }
    // One more pass without the first of them: its drop is the
    // overflow's first remedy, and a band that still overflows drops
    // the next the same way, before anything drops from the end. The
    // places come back one index low, the dropped chip being gone
    // from what they count.
    fit_chips_leading(width, rows, gap, &chips[1..], width_of, drops_first - 1)
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|place| ChipPlace {
                    index: place.index + 1,
                    elided: place.elided,
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests;

// --- the rail's ask/drain state (panel-slot, PS2) ---

use dropterm::core::lua_host::{PanelAnswerRow, PanelViewRow};
use dropterm::core::settings::ReorderDirection;
use dropterm::core::slots::{PanelContent, PanelField, PanelItem};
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
/// the press target, a field, or a chip, laid as the answer gave it.
/// A field composes no runs and carries no press id: it is no button,
/// and its events name it by its own id. A chip is the same: it is no
/// row-press target, and a band paints it.
#[derive(Debug, Clone, PartialEq)]
pub enum LaidItem {
    Row(LaidRow),
    Field(dropterm::core::slots::PanelField),
    Chip(dropterm::core::slots::PanelChip),
}

/// The soonest a changed mirror may ask again after the previous ask
/// (panel-bands ruling 28): a scroll or a clock tick re-asks a band
/// view, but not faster than this.
pub const MIRROR_ASK_FLOOR: std::time::Duration = std::time::Duration::from_millis(250);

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
    /// One ask the drop-down's hidden-to-shown turn armed, spent by
    /// the next ask (panel-bands ruling 20).
    show_armed: bool,
    /// The mirror the last ask carried: a band view's ctx is diffed
    /// against it (panel-bands ruling 28).
    last_mirror: Option<serde_json::Value>,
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
    /// The requery decision. An empty registry never fires. Hidden,
    /// nothing fires but the boot ask, which fires once at launch so
    /// the first summon paints fresh. Shown, one ask fires for the
    /// ask the show armed, a drained dirty pull, the interval past
    /// the last dispatch, or a changed mirror once the floor has
    /// passed since the previous ask (only a registry holding a view
    /// seated in a band reads the mirror). The token bumps and the
    /// clock and the mirror stamp. Returns the dispatch's token for
    /// the send.
    pub fn requery_due(
        &mut self,
        now: std::time::Instant,
        shown: bool,
        mirror: Option<&serde_json::Value>,
    ) -> Option<u64> {
        if self.views.is_empty() {
            return None;
        }
        let interval = dropterm::core::status::SCRIPT_QUERY_INTERVAL;
        let interval_due = self.queried_at.is_none_or(|at| now >= at + interval);
        let floor_passed = self
            .queried_at
            .is_none_or(|at| now >= at + MIRROR_ASK_FLOOR);
        let mirror_due = shown
            && floor_passed
            && self.last_mirror.as_ref() != mirror
            && self.views.iter().any(|view| view.seat().is_none());
        if !self.boot_armed
            && !(shown && (self.show_armed || self.dirty || interval_due))
            && !mirror_due
        {
            return None;
        }
        self.boot_armed = false;
        self.show_armed = false;
        self.dirty = false;
        self.queried_at = Some(now);
        self.last_mirror = mirror.cloned();
        self.token += 1;
        Some(self.token)
    }

    /// The drop-down turned shown: one ask is armed, so the bands
    /// paint as they stand at each summon. Spent by the next ask.
    pub fn note_shown(&mut self) {
        self.show_armed = true;
    }

    /// The ask's view ids, in registration order.
    pub fn due_views(&self) -> Vec<String> {
        self.views.iter().map(|row| row.id.clone()).collect()
    }

    /// The registered views seated in the right rail, in registration
    /// order (panel-bands): the registry carries the bands' and the
    /// left rail's views too, and the right rail's own consumers read
    /// these alone.
    pub fn rail_views(&self) -> Vec<PanelViewRow> {
        self.views_on(dropterm::core::lua_host::PanelSeat::RightRail)
    }

    /// The registered views seated on `seat`, in registration order
    /// (left-rail spec): a rail's resolver, its two lines, and the
    /// Side panel page read these alone.
    pub fn views_on(&self, seat: dropterm::core::lua_host::PanelSeat) -> Vec<PanelViewRow> {
        self.views
            .iter()
            .filter(|view| view.container == seat.word())
            .cloned()
            .collect()
    }

    /// The rail the view `view` seats on (left-rail spec): `None` for
    /// a view the registry does not list, or one seated in the strip
    /// or a band.
    pub fn seat_of(&self, view: &str) -> Option<dropterm::core::lua_host::PanelSeat> {
        self.views.iter().find(|row| row.id == view)?.seat()
    }

    /// The registered views seated in the band `band`, in registration
    /// order.
    pub fn band_views(&self, band: &str) -> Vec<&PanelViewRow> {
        self.views
            .iter()
            .filter(|view| view.container == band)
            .collect()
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

    /// Every field the rail's content carries (panel-controls spec):
    /// view by view in registration order, row by row in answer order.
    /// A view with no content carries none, so a nil answer and a
    /// vanished view both empty a view's fields here; an omitted view
    /// and a stale reply leave them standing. Nothing here reads the
    /// gate or the section list: a hidden view keeps its fields.
    pub fn fields(&self) -> Vec<FieldRef<'_>> {
        self.views
            .iter()
            .filter_map(|view| {
                let PanelContent::Rows { rows } = self.sections.get(&view.id)? else {
                    return None;
                };
                Some(rows.iter().filter_map(|item| match item {
                    PanelItem::Field(field) => Some(FieldRef {
                        view: view.id.as_str(),
                        field,
                    }),
                    PanelItem::Row(_) | PanelItem::Chip(_) => None,
                }))
            })
            .flatten()
            .collect()
    }

    /// Whether a view has content to paint (panel-controls spec): a
    /// section standing in the rail, whatever its answer's shape.
    pub fn has_content(&self, view_id: &str) -> bool {
        self.sections.contains_key(view_id)
    }

    /// The field Tab lands on from `field` inside its view
    /// (panel-controls spec): the next in row order, or the previous
    /// when `backward` is set, wrapping at both ends. A view's only
    /// field is its own neighbour. `None` when the view has no content
    /// or holds no field of that id.
    pub fn tab_neighbour(&self, view_id: &str, field: &str, backward: bool) -> Option<&str> {
        let PanelContent::Rows { rows } = self.sections.get(view_id)? else {
            return None;
        };
        let fields: Vec<&str> = rows
            .iter()
            .filter_map(|item| match item {
                PanelItem::Field(field) => Some(field.field.as_str()),
                PanelItem::Row(_) | PanelItem::Chip(_) => None,
            })
            .collect();
        let current = fields.iter().position(|id| *id == field)?;
        let count = fields.len();
        let next = if backward {
            (current + count - 1) % count
        } else {
            (current + 1) % count
        };
        fields.get(next).copied()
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
                        let runs = dropterm::core::status::script_runs(slot, engine);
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
                            ),
                            class: row.class.clone(),
                            id: row.id,
                            style: row.style.clone(),
                        }),
                        PanelItem::Field(field) => LaidItem::Field(field.clone()),
                        PanelItem::Chip(chip) => LaidItem::Chip(chip.clone()),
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
mod rail_tests;

// --- the rail's fields (panel-controls, CTL2) ---

use std::collections::BTreeMap;

/// One field's address (panel-controls spec): the view's id plus the
/// field's own id inside it. Never a rail: the store is keyed the same
/// whichever rail paints the view.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldKey {
    pub view: String,
    pub field: String,
}

/// What the field ledger keeps for one field: the text it holds, the
/// last `set` the host applied, and the hint it last showed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldText {
    pub text: String,
    /// The `set` that last put text in the field; `None` until a
    /// script's `value` first applied.
    pub applied_set: Option<u64>,
    /// The hint the input last showed.
    pub placeholder: Option<String>,
}

/// One field as the rail's content carries it ([`PanelRail::fields`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldRef<'a> {
    pub view: &'a str,
    pub field: &'a PanelField,
}

/// One field the render-head pass builds or re-seeds: the text the
/// input takes, the `set` that text stands for, and the hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldChange {
    pub key: FieldKey,
    pub text: String,
    pub set: Option<u64>,
    pub placeholder: Option<String>,
}

/// The render-head pass's plan (panel-controls spec), pure over the
/// rail's content and the ledger.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FieldPlan {
    /// Fields to build an input for: a first sight, seeded from the
    /// script's `value`, or a parked one, seeded from the ledger.
    pub build: Vec<FieldChange>,
    /// Fields whose `set` changed since the ledger last applied one:
    /// the script's text replaces what the input holds.
    pub apply: Vec<FieldChange>,
    /// Fields whose hint changed.
    pub hint: Vec<(FieldKey, Option<String>)>,
    /// Ledger entries the content no longer carries.
    pub drop: Vec<FieldKey>,
}

/// The field ledger (panel-controls spec): per field the typed text,
/// the last `set` the host applied, and the hint it last showed. Pure
/// state beside
/// [`PanelRail`], under the same law: the shell owns the transitions
/// and the Kit inputs, this pins the decisions headless.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PanelFields {
    entries: BTreeMap<FieldKey, FieldText>,
}

impl PanelFields {
    /// Plan the render-head pass over the rail's content. `standing`
    /// says whether an input already stands for a key.
    ///
    /// A field with no entry builds: its seed is the script's `value`,
    /// and the `set` it rides is the one applied. A field with an
    /// entry applies only when its `set` is given and differs from
    /// the last one applied, so an answer repeating a constant `set`
    /// never replaces the typed text. A parked field (no input stands)
    /// builds again from the ledger's text, or from the script's value
    /// when its `set` changed while it was away. A changed hint is its
    /// own entry, whatever `set` did. An entry the content no longer
    /// carries is dropped.
    pub fn plan(
        &self,
        content: &[FieldRef<'_>],
        standing: impl Fn(&FieldKey) -> bool,
    ) -> FieldPlan {
        let mut plan = FieldPlan::default();
        let mut carried = std::collections::HashSet::new();
        for FieldRef { view, field } in content {
            let key = FieldKey {
                view: (*view).to_owned(),
                field: field.field.clone(),
            };
            carried.insert(key.clone());
            let script_text = || FieldChange {
                key: key.clone(),
                text: field.value.clone().unwrap_or_default(),
                set: field.set,
                placeholder: field.placeholder.clone(),
            };
            let Some(entry) = self.entries.get(&key) else {
                plan.build.push(script_text());
                continue;
            };
            let set_changed = field.set.is_some() && field.set != entry.applied_set;
            if !standing(&key) {
                plan.build.push(if set_changed {
                    script_text()
                } else {
                    FieldChange {
                        key: key.clone(),
                        text: entry.text.clone(),
                        set: entry.applied_set,
                        placeholder: field.placeholder.clone(),
                    }
                });
                continue;
            }
            if field.placeholder != entry.placeholder {
                plan.hint.push((key.clone(), field.placeholder.clone()));
            }
            if set_changed {
                plan.apply.push(script_text());
            }
        }
        plan.drop = self
            .entries
            .keys()
            .filter(|key| !carried.contains(*key))
            .cloned()
            .collect();
        plan
    }

    /// Take a plan: a built or applied field's text, `set`, and hint
    /// are the ledger's from here on, and a dropped field is
    /// forgotten, its text with it.
    pub fn apply(&mut self, plan: &FieldPlan) {
        for change in plan.build.iter().chain(&plan.apply) {
            self.entries.insert(
                change.key.clone(),
                FieldText {
                    text: change.text.clone(),
                    applied_set: change.set,
                    placeholder: change.placeholder.clone(),
                },
            );
        }
        for (key, placeholder) in &plan.hint {
            if let Some(entry) = self.entries.get_mut(key) {
                entry.placeholder.clone_from(placeholder);
            }
        }
        for key in &plan.drop {
            self.entries.remove(key);
        }
    }

    /// Note what the user typed into one field.
    pub fn note_typed(&mut self, key: &FieldKey, text: String) {
        self.entries.entry(key.clone()).or_default().text = text;
    }
}

#[cfg(test)]
mod field_tests;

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
    /// The Panel the channel's latest `output` call named (panel-float
    /// spec): `None` when none, and then the channel joins its plugin's
    /// auto-Panel.
    panel: Option<String>,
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
    /// The Panel the channel joins (panel-float spec): the one its
    /// latest `output` call named, `None` when none.
    pub panel: Option<&'a str>,
}

impl OutputChannels {
    /// Take the channel's seat. Idempotent: `true` when this call
    /// created the seat, `false` when it already stood. The call's
    /// `panel` sets the channel's Panel every time (panel-float
    /// decision 2), so a reloaded script's call stands.
    pub fn open(&mut self, plugin: &str, name: &str, panel: Option<String>) -> bool {
        if let Some(channel) = self.channel(plugin, name) {
            channel.panel = panel;
            return false;
        }
        self.channels.push(Channel {
            plugin: plugin.to_owned(),
            name: name.to_owned(),
            lines: Vec::new(),
            panel,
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
            panel: channel.panel.as_deref(),
        })
    }

    fn channel(&mut self, plugin: &str, name: &str) -> Option<&mut Channel> {
        self.channels
            .iter_mut()
            .find(|channel| channel.plugin == plugin && channel.name == name)
    }
}

// --- Panels and the floating state (panel-float, PF4) ---

/// One member of a Panel (panel-float spec): a rail section's address,
/// owned. A view by its id, a channel by its plugin and its name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PanelMember {
    View(String),
    Channel { plugin: String, name: String },
}

impl PanelMember {
    /// Whether `section`, as the rail's resolver names it, is this
    /// member.
    pub fn names(&self, section: &RailSectionRef<'_>) -> bool {
        match (self, section) {
            (PanelMember::View(id), RailSectionRef::View(section)) => id == section,
            (
                PanelMember::Channel { plugin, name },
                RailSectionRef::Channel {
                    plugin: section_plugin,
                    name: section_name,
                },
            ) => plugin == section_plugin && name == section_name,
            _ => false,
        }
    }

    /// The member's address, the form the user's list and the log
    /// lines share.
    pub fn address(&self) -> String {
        match self {
            PanelMember::View(id) => RailSectionRef::View(id).address(),
            PanelMember::Channel { plugin, name } => {
                RailSectionRef::Channel { plugin, name }.address()
            }
        }
    }
}

/// One Panel that stands (panel-float spec): the slug that names it,
/// the title its window and its palette row show, what one summon
/// does, whether an installed manifest declares it, and its members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelRow {
    pub id: String,
    pub title: String,
    pub on_summon: SummonAct,
    pub declared: bool,
    pub members: Vec<PanelMember>,
}

impl PanelRow {
    /// Whether the view `view` is a member.
    pub fn has_view(&self, view: &str) -> bool {
        self.members
            .iter()
            .any(|member| matches!(member, PanelMember::View(id) if id == view))
    }
}

/// One Panel while a derivation gathers it.
#[derive(Debug, Clone)]
struct PanelDraft {
    title: String,
    act: SummonAct,
    /// The plugin that declares it; `None` for an auto-Panel and for a
    /// bare Panel.
    declarer: Option<String>,
    members: Vec<PanelMember>,
}

impl PanelDraft {
    fn declared(title: String, act: SummonAct, declarer: &str) -> Self {
        Self {
            title,
            act,
            declarer: Some(declarer.to_owned()),
            members: Vec::new(),
        }
    }

    /// A Panel no manifest declares: an auto-Panel takes its plugin's
    /// display name (falling back to the id, as the Plugins page does),
    /// and a bare Panel the last declaration that stood this session,
    /// else its own id with `reveal`.
    fn bare(
        id: &str,
        display_name: Option<&str>,
        last_declared: Option<&(String, SummonAct)>,
    ) -> Self {
        let (title, act) = match (display_name, last_declared) {
            (Some(name), _) => (name.to_owned(), SummonAct::Reveal),
            (None, Some((title, act))) => (title.clone(), *act),
            (None, None) => (id.to_owned(), SummonAct::Reveal),
        };
        Self {
            title,
            act,
            declarer: None,
            members: Vec::new(),
        }
    }
}

/// The Panels that stand (panel-float spec): a derivation of three
/// inputs the shell already holds, never a store of rows of its own
/// (decision 1). The one thing carried across derivations is each
/// Panel's last standing declaration, so a Panel whose declarer leaves
/// keeps its title and its act for the session (the spec's open
/// question 14). Pure state: the shell owns the transitions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PanelRegistry {
    rows: Vec<PanelRow>,
    last_declared: BTreeMap<String, (String, SummonAct)>,
}

impl PanelRegistry {
    /// The standing Panels, in id order.
    pub fn rows(&self) -> &[PanelRow] {
        &self.rows
    }

    /// The Panel `id`, when it stands.
    pub fn row(&self, id: &str) -> Option<&PanelRow> {
        self.rows.iter().find(|row| row.id == id)
    }

    /// Derive the standing Panels (decision 1). A declared Panel
    /// stands with or without a member; an auto-Panel appears with its
    /// plugin's first member; a view's or a channel's `panel` names its
    /// Panel and with none it joins its plugin's auto-Panel; a shared
    /// id is one Panel whose title and act are the lowest plugin id's,
    /// at no line (ruling 21); a view under no plugin and no `panel`
    /// belongs to none. The views are the rails' rows alone (the
    /// owner's ruling of 2026-11-30), so a view seated in a band or the
    /// strip joins no Panel.
    pub fn derive<'a>(
        &mut self,
        manifests: &[ScannedPlugin],
        views: &[PanelViewRow],
        channels: impl IntoIterator<Item = OutputSection<'a>>,
    ) {
        let display_name = |plugin: &str| {
            manifests
                .iter()
                .find(|scanned| scanned.id == plugin)
                .and_then(|scanned| scanned.display_name.as_deref())
        };
        let mut drafts: BTreeMap<String, PanelDraft> = BTreeMap::new();
        for plugin in manifests {
            for panel in &plugin.panels {
                let lowest = drafts.get(&panel.id).is_none_or(|kept| {
                    kept.declarer
                        .as_deref()
                        .is_some_and(|declarer| plugin.id.as_str() < declarer)
                });
                if lowest {
                    drafts.insert(
                        panel.id.clone(),
                        PanelDraft::declared(panel.title.clone(), panel.on_summon, &plugin.id),
                    );
                }
            }
        }
        for view in views.iter().filter(|view| view.seat().is_some()) {
            let Some(panel) = view.panel.clone().or_else(|| view.plugin.clone()) else {
                continue;
            };
            let draft = drafts.entry(panel.clone()).or_insert_with(|| {
                PanelDraft::bare(&panel, display_name(&panel), self.last_declared.get(&panel))
            });
            draft.members.push(PanelMember::View(view.id.clone()));
        }
        for channel in channels {
            // A channel is always a plugin's, so it always joins one:
            // the Panel it named, else its plugin's auto-Panel.
            let panel = channel
                .panel
                .map_or_else(|| channel.plugin.to_owned(), ToOwned::to_owned);
            let draft = drafts.entry(panel.clone()).or_insert_with(|| {
                PanelDraft::bare(&panel, display_name(&panel), self.last_declared.get(&panel))
            });
            draft.members.push(PanelMember::Channel {
                plugin: channel.plugin.to_owned(),
                name: channel.name.to_owned(),
            });
        }
        let last_declared = &mut self.last_declared;
        self.rows = drafts
            .into_iter()
            .map(|(id, draft)| {
                let declared = draft.declarer.is_some();
                if declared {
                    last_declared.insert(id.clone(), (draft.title.clone(), draft.act));
                }
                PanelRow {
                    id,
                    title: draft.title,
                    on_summon: draft.act,
                    declared,
                    members: draft.members,
                }
            })
            .collect();
    }
}

/// What one summon does, decided before anything moves (panel-float
/// spec).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Summon {
    /// The Panel floats: its row docks it back.
    Float(String),
    /// The Panel docks back: its row found it floating (ruling 16).
    Dock(String),
    /// Flash these members where they stand in the rail.
    Flash(Vec<String>),
}

/// Ruling 16 first (a floating Panel docks back, whatever its act),
/// then the declared act, with `reveal`'s fallback when no member
/// would paint (ruling 24). `paintable` names the members that would
/// paint in the rail as things stand: the rail's gate on, the user's
/// list not hiding them, and content to show (a channel always
/// shows). The flash carries the paintable members in the order given,
/// and an address that is no member of the Panel is no flash.
pub fn resolve_summon(panel: &PanelRow, floating: bool, paintable: &[String]) -> Summon {
    if floating {
        return Summon::Dock(panel.id.clone());
    }
    let flashing: Vec<String> = {
        let members: Vec<String> = panel.members.iter().map(PanelMember::address).collect();
        paintable
            .iter()
            .filter(|address| members.contains(address))
            .cloned()
            .collect()
    };
    match panel.on_summon {
        SummonAct::Float => Summon::Float(panel.id.clone()),
        SummonAct::Reveal if flashing.is_empty() => Summon::Float(panel.id.clone()),
        SummonAct::Reveal => Summon::Flash(flashing),
    }
}

/// The members of `panel` that paint in its window (ruling 17): those
/// the resolver lays, in the resolver's order, then those the user's
/// list hides, in the rail's own order. A listed view that stands
/// without content is in neither list, and paints nothing.
pub fn floating_members(order: &RailOrder<'_>, panel: &PanelRow) -> Vec<PanelMember> {
    order
        .sections
        .iter()
        .filter_map(|section| {
            panel
                .members
                .iter()
                .find(|member| member.names(section))
                .cloned()
        })
        .chain(order.hidden.iter().filter_map(|address| {
            panel
                .members
                .iter()
                .find(|member| &member.address() == address)
                .cloned()
        }))
        .collect()
}

/// One floating window's place and size, in px (panel-float spec).
/// `panels.ron` remembers it as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PanelBounds {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl From<dropterm::core::lua_host::PanelSuggestion> for PanelBounds {
    /// A plugin's suggestion, as the shell's geometry keeps it (panel-
    /// verbs decision 8): the four numbers as the port read them.
    fn from(suggestion: dropterm::core::lua_host::PanelSuggestion) -> Self {
        Self {
            x: suggestion.x,
            y: suggestion.y,
            w: suggestion.w,
            h: suggestion.h,
        }
    }
}

/// The drop-down's size a floating window is placed and clamped
/// against, in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelSize {
    pub w: f32,
    pub h: f32,
}

/// A first open's size (the spec's open question 8).
pub const PANEL_FIRST: (f32, f32) = (480., 320.);

/// The smallest a floating window keeps: a clamped bounds never reads
/// under it.
pub const PANEL_MINIMUM: (f32, f32) = (240., 160.);

/// How far a first open stands in from the drop-down's right edge: the
/// palette's own margin.
const PANEL_ANCHOR_INSET: f32 = 16.;

/// How far a first open stands down from the drop-down's top, clearing
/// the tab strip.
const PANEL_ANCHOR_TOP: f32 = 48.;

/// Each further first open's step: that far left, and that far down.
const PANEL_CASCADE_STEP: f32 = 24.;

/// Keep one floating window whole inside the drop-down and never under
/// [`PANEL_MINIMUM`]. A drop-down smaller than the minimum cannot hold
/// both rules, and the window fills it.
pub fn clamp_bounds(bounds: PanelBounds, window: PanelSize) -> PanelBounds {
    let w = bounds.w.max(PANEL_MINIMUM.0).min(window.w);
    let h = bounds.h.max(PANEL_MINIMUM.1).min(window.h);
    PanelBounds {
        x: bounds.x.clamp(0., (window.w - w).max(0.)),
        y: bounds.y.clamp(0., (window.h - h).max(0.)),
        w,
        h,
    }
}

/// What a floating window's header drag carries (panel-float spec):
/// the Panel, and where the pointer stood in the window when the drag
/// began.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelDrag {
    id: String,
    /// The pointer's offset into the window at the press.
    offset_x: f32,
    offset_y: f32,
    /// Whether a move changed the bounds since the press.
    moved: bool,
}

/// The edge a floating window resizes from (panel-float spec): the
/// right one grows the width, the bottom one the height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeAxis {
    Width,
    Height,
}

/// Where a resize drag began (panel-float spec): the pointer's window
/// place and the window's size in the frame the drag began in. A drag's
/// payload carries it, so it outlives the frames a drag repaints.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResizeStart {
    pub axis: ResizeAxis,
    pub pointer: (f32, f32),
    pub size: (f32, f32),
}

/// Where a floating window stands (panel-float spec): the Panels that
/// float, last to front, each one's bounds, and what the state file
/// remembered. Pure state: the shell owns the transitions, this pins
/// the decisions headless.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FloatingPanels {
    /// The floating Panels' ids, last to front.
    floating: Vec<String>,
    /// Each Panel's bounds for the session: a floating one's live
    /// place, and a docked one's, reused when it floats again
    /// (decision 9).
    live: BTreeMap<String, PanelBounds>,
    /// What `panels.ron` remembered when the shell was built, and
    /// what it is written from: a Panel's first float of the session
    /// takes its entry (decision 10). An entry for a Panel that no
    /// longer stands is kept, the way a stored chord is.
    stored: BTreeMap<String, PanelBounds>,
    /// How many Panels have taken a first float this launch (decision
    /// 9); the cascade steps by it, and it resets only at launch.
    cascade: u32,
    /// The header drag under way.
    drag: Option<PanelDrag>,
}

impl FloatingPanels {
    /// Whether `id` floats.
    pub fn floats(&self, id: &str) -> bool {
        self.floating.iter().any(|floating| floating == id)
    }

    /// The floating Panels' ids, last to front.
    pub fn floating(&self) -> &[String] {
        &self.floating
    }

    /// Whether nothing floats.
    pub fn is_empty(&self) -> bool {
        self.floating.is_empty()
    }

    /// Float `id`: bring it to the front. Idempotent.
    pub fn float(&mut self, id: &str) {
        self.dock(id);
        self.floating.push(id.to_owned());
    }

    /// Dock `id`: it leaves the floating list, and keeps its session
    /// bounds. Idempotent.
    pub fn dock(&mut self, id: &str) {
        self.floating.retain(|floating| floating != id);
    }

    /// Drop every Panel that left the registry: out of the floating
    /// list and out of the session's bounds, and nothing else (ruling
    /// 9). Answers the ids that were floating and left, in their order.
    pub fn retain_stand(&mut self, panels: &[PanelRow]) -> Vec<String> {
        let stands = |id: &str| panels.iter().any(|row| row.id == id);
        let left: Vec<String> = self
            .floating
            .iter()
            .filter(|id| !stands(id))
            .cloned()
            .collect();
        self.floating.retain(|id| stands(id));
        self.live.retain(|id, _| stands(id));
        left
    }

    /// The bounds `id`'s window paints at, clamped to `window` at
    /// every read (decision 13): the session's live entry when it has
    /// one; else, at the Panel's first float, what the file remembered
    /// (decision 10) when it remembered the Panel; else the cascade's
    /// answer, which counts a step. The answer is kept as live from
    /// now on.
    pub fn bounds(&mut self, id: &str, window: PanelSize) -> PanelBounds {
        let bounds = if let Some(live) = self.live.get(id) {
            *live
        } else if let Some(stored) = self.stored.get(id) {
            *stored
        } else {
            let first = self.cascade_bounds(window);
            self.cascade += 1;
            first
        };
        let bounds = clamp_bounds(bounds, window);
        self.live.entry(id.to_owned()).or_insert(bounds);
        bounds
    }

    /// `id`'s live bounds as it floats, clamped to `window`; `None`
    /// when it holds none.
    pub fn live(&self, id: &str, window: PanelSize) -> Option<PanelBounds> {
        self.live.get(id).map(|live| clamp_bounds(*live, window))
    }

    /// Remember what `panels.ron` held when the shell was built.
    /// Nothing floats for the remembering.
    pub fn remember(&mut self, stored: BTreeMap<String, PanelBounds>) {
        self.stored = stored;
    }

    /// Take a plugin's suggestion for where the Panel `id` first opens
    /// (panel-verbs decision 8): it applies only while the file holds
    /// nothing for the Panel, and then it is the Panel's geometry,
    /// stored and live as given, until the user drags or resizes the
    /// window. Answers whether it applied; an entry from a drag or an
    /// earlier suggestion wins, and nothing is touched. The clamp is
    /// the read's, as for every entry.
    pub fn suggest(&mut self, id: &str, bounds: PanelBounds) -> bool {
        if self.stored.contains_key(id) {
            return false;
        }
        self.stored.insert(id.to_owned(), bounds);
        self.live.insert(id.to_owned(), bounds);
        true
    }

    /// What the state file is written from: every entry a release
    /// stored, and every one the file remembered.
    pub fn stored(&self) -> &BTreeMap<String, PanelBounds> {
        &self.stored
    }

    /// The header drag under way.
    pub fn drag(&self) -> Option<&PanelDrag> {
        self.drag.as_ref()
    }

    /// Arm the header drag of the floating Panel `id`: the pointer's
    /// offset into its window at the press. A Panel that does not
    /// float arms nothing.
    pub fn press(&mut self, id: &str, pointer: (f32, f32)) {
        if !self.floats(id) {
            return;
        }
        let Some(bounds) = self.live.get(id) else {
            return;
        };
        self.drag = Some(PanelDrag {
            id: id.to_owned(),
            offset_x: pointer.0 - bounds.x,
            offset_y: pointer.1 - bounds.y,
            moved: false,
        });
    }

    /// Move the dragged window so the pointer keeps its place in it,
    /// clamped to `window` at every step. Answers whether the bounds
    /// changed; no drag armed changes nothing.
    pub fn move_to(&mut self, pointer: (f32, f32), window: PanelSize) -> bool {
        let Some(drag) = &mut self.drag else {
            return false;
        };
        let Some(bounds) = self.live.get_mut(&drag.id) else {
            return false;
        };
        let moved_to = clamp_bounds(
            PanelBounds {
                x: pointer.0 - drag.offset_x,
                y: pointer.1 - drag.offset_y,
                w: bounds.w,
                h: bounds.h,
            },
            window,
        );
        if *bounds == moved_to {
            return false;
        }
        *bounds = moved_to;
        drag.moved = true;
        true
    }

    /// End the header drag. Answers the Panel and the bounds it
    /// stored when a move changed them, `None` when none did.
    pub fn release(&mut self) -> Option<(String, PanelBounds)> {
        let drag = self.drag.take()?;
        if !drag.moved {
            return None;
        }
        self.settle(&drag.id)
    }

    /// Store the floating Panel `id`'s live bounds when they differ
    /// from what the file remembers: the entry to write, `None` when
    /// the file is already right.
    pub fn settle(&mut self, id: &str) -> Option<(String, PanelBounds)> {
        if !self.floats(id) {
            return None;
        }
        let bounds = *self.live.get(id)?;
        if self.stored.get(id) == Some(&bounds) {
            return None;
        }
        self.stored.insert(id.to_owned(), bounds);
        Some((id.to_owned(), bounds))
    }

    /// Size the floating Panel `id` from a resize drag's start to the
    /// pointer: the start's size grown by the pointer's travel along
    /// the axis, never under [`PANEL_MINIMUM`] and never past the
    /// window's edge the handle rides. The window's place does not
    /// move. Answers whether the bounds changed.
    pub fn resize(
        &mut self,
        id: &str,
        start: ResizeStart,
        pointer: (f32, f32),
        window: PanelSize,
    ) -> bool {
        if !self.floats(id) {
            return false;
        }
        let Some(bounds) = self.live.get_mut(id) else {
            return false;
        };
        let sized = match start.axis {
            ResizeAxis::Width => {
                let room = (window.w - bounds.x).max(PANEL_MINIMUM.0);
                let width =
                    (start.size.0 + (pointer.0 - start.pointer.0)).clamp(PANEL_MINIMUM.0, room);
                PanelBounds {
                    w: width,
                    ..*bounds
                }
            }
            ResizeAxis::Height => {
                let room = (window.h - bounds.y).max(PANEL_MINIMUM.1);
                let height =
                    (start.size.1 + (pointer.1 - start.pointer.1)).clamp(PANEL_MINIMUM.1, room);
                PanelBounds {
                    h: height,
                    ..*bounds
                }
            }
        };
        if *bounds == sized {
            return false;
        }
        *bounds = sized;
        true
    }

    /// Bring the floating Panel `id` to the front; the others keep
    /// their order. Answers whether the order changed: a Panel that
    /// does not float, or already stands at the front, raises nothing.
    pub fn raise(&mut self, id: &str) -> bool {
        if !self.floats(id) || self.floating.last().is_some_and(|front| front == id) {
            return false;
        }
        self.float(id);
        true
    }

    /// The cascade's answer for a first float (the spec's open
    /// question 8): the anchor, each further first open a step left and
    /// down, wrapping to the anchor once the stepped bounds would leave
    /// the window.
    fn cascade_bounds(&self, window: PanelSize) -> PanelBounds {
        let anchor_x = window.w - PANEL_ANCHOR_INSET - PANEL_FIRST.0;
        let steps_before_leaving = anchor_x.max(0.) / PANEL_CASCADE_STEP;
        let steps_before_the_bottom =
            (window.h - PANEL_ANCHOR_TOP - PANEL_FIRST.1).max(0.) / PANEL_CASCADE_STEP;
        let fits = steps_before_leaving.min(steps_before_the_bottom).floor();
        #[expect(
            clippy::cast_precision_loss,
            reason = "a launch's float count: f32's mantissa is exact far past any session"
        )]
        let cascade = self.cascade as f32;
        let step = if fits == 0. {
            0.
        } else {
            cascade % (fits + 1.)
        };
        PanelBounds {
            x: anchor_x - PANEL_CASCADE_STEP * step,
            y: PANEL_ANCHOR_TOP + PANEL_CASCADE_STEP * step,
            w: PANEL_FIRST.0,
            h: PANEL_FIRST.1,
        }
    }
}

#[cfg(test)]
mod channel_tests;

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

/// The memo behind a rail's two gap lines (rail-sections spec). A
/// gap is news only when its list changed, so one evaluation per tick
/// never repeats a standing gap, and a list that empties is stored
/// without a line.
///
/// Nothing is news before the registry's first report: the tick loop
/// starts before the plugin host has loaded, and without that latch
/// every launch with a set list would name each listed section "not
/// standing" for one beat.
#[derive(Debug)]
pub struct RailSectionNotices {
    registry_reported: bool,
    not_standing: Vec<String>,
    hidden: Vec<String>,
    /// How the lines name this memo's rail: `rail` on the right, the
    /// wording rail-sections froze, and `left rail` on the left
    /// (left-rail spec).
    rail: &'static str,
}

impl Default for RailSectionNotices {
    /// The right rail's memo, whose lines say `rail sections`.
    fn default() -> Self {
        Self::for_seat(PanelSeat::RightRail)
    }
}

impl RailSectionNotices {
    /// The memo of `seat`'s rail (left-rail spec): its two lines name
    /// that rail.
    pub fn for_seat(seat: PanelSeat) -> Self {
        Self {
            registry_reported: false,
            not_standing: Vec::new(),
            hidden: Vec::new(),
            rail: match seat {
                PanelSeat::LeftRail => "left rail",
                PanelSeat::RightRail => "rail",
            },
        }
    }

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
        let rail = self.rail;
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
                    "dropterm: plugins: {rail} sections configured but not standing: {not_standing:?}"
                ));
            }
            self.not_standing = not_standing;
        }
        if order.hidden != self.hidden {
            if !order.hidden.is_empty() {
                lines.push(format!(
                    "dropterm: plugins: {rail} sections standing but not listed: {:?}",
                    order.hidden
                ));
            }
            self.hidden.clone_from(&order.hidden);
        }
        lines
    }
}

#[cfg(test)]
mod rail_section_tests;

// --- the Side panel page's rows (rail-settings, RT3) ---

/// One row of the Side panel page (rail-settings spec). `address` is
/// the section's address as the list spells it: a view's id, or
/// `plugin/name` for a channel. A press carries it back, never a row
/// index, because the list changes under the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailSettingRow {
    pub address: String,
    /// The rail's own title: the view's title, the channel's name. A
    /// listed id nothing stands behind has no title and carries its
    /// own address.
    pub label: String,
    /// Listed: the row's toggle is on and the section shows.
    pub ticked: bool,
    /// Something stands behind the address; `false` reads "not
    /// loaded".
    pub loaded: bool,
}

/// The Side panel page's rows (rail-settings spec), over the
/// resolver's lists. With the list set: each distinct listed entry in
/// list order, ticked, and one nothing stands behind keeps its row as
/// not loaded; then the standing sections the list leaves out,
/// unticked, in the rail's own order. Unset: every standing section,
/// ticked, in today's order.
///
/// No list entry is read here. The resolver says which entries stand
/// and which nothing stands behind, and this lays one row per entry.
pub fn rail_setting_rows<'a>(
    list: Option<&[String]>,
    views: &'a [PanelViewRow],
    channels: impl Iterator<Item = OutputSection<'a>>,
) -> Vec<RailSettingRow> {
    let channels: Vec<OutputSection<'a>> = channels.collect();
    let order = order_rail_sections(views, channels.iter().copied(), list);
    let title = |section: &RailSectionRef<'a>| match section {
        RailSectionRef::View(id) => views
            .iter()
            .find(|view| view.id == *id)
            .map_or_else(|| (*id).to_owned(), |view| view.title.clone()),
        RailSectionRef::Channel { name, .. } => (*name).to_owned(),
    };
    let row = |section: &RailSectionRef<'a>, ticked: bool| RailSettingRow {
        address: section.address(),
        label: title(section),
        ticked,
        loaded: true,
    };
    let Some(list) = list else {
        return order
            .sections
            .iter()
            .map(|section| row(section, true))
            .collect();
    };
    let mut rows: Vec<RailSettingRow> = Vec::new();
    for (index, entry) in list.iter().enumerate() {
        // A repeated entry keeps its first place.
        if list[..index].contains(entry) {
            continue;
        }
        if order.absent.contains(entry) {
            rows.push(RailSettingRow {
                address: entry.clone(),
                label: entry.clone(),
                ticked: true,
                loaded: false,
            });
        } else if let Some(section) = order
            .sections
            .iter()
            .find(|section| section.address() == *entry)
        {
            rows.push(row(section, true));
        }
    }
    // The unlisted standing sections are the resolver's `hidden`
    // list: the same sections, in the same order.
    rows.extend(
        standing_rail_sections(views, &channels)
            .filter(|section| !order.sections.contains(section))
            .map(|section| row(&section, false)),
    );
    rows
}

/// The list a toggle press writes (rail-settings spec). The list is
/// the ticked rows in page order, so the plan is their addresses with
/// this row's tick replaced: a tick appends the row, an untick removes
/// it. `None` when the press would change nothing: it asks for the
/// row's standing state, no row carries the address any more (the
/// section left between the render and the click), or the address
/// already stands in the list through another row.
pub fn plan_rail_section_toggle(
    rows: &[RailSettingRow],
    address: &str,
    ticked: bool,
) -> Option<Vec<String>> {
    // No row would change: the press asks for the row's standing
    // state, or no row carries the address.
    if !rows
        .iter()
        .any(|row| row.address == address && row.ticked != ticked)
    {
        return None;
    }
    let mut list = ticked_addresses(rows);
    if ticked {
        // Another row already carries the address into the list. The
        // rail could show nothing more, and a write would only append
        // a repeat.
        if list.iter().any(|listed| listed == address) {
            return None;
        }
        list.push(address.to_owned());
    } else {
        list.retain(|listed| listed != address);
    }
    Some(list)
}

/// The list an Up or Down press writes (rail-settings spec): a ticked
/// row trades places with its neighbor in the list. `None` for an
/// unticked row, at the list's ends, and when no row carries the
/// address.
pub fn plan_rail_section_move(
    rows: &[RailSettingRow],
    address: &str,
    direction: ReorderDirection,
) -> Option<Vec<String>> {
    let mut list = ticked_addresses(rows);
    let index = list.iter().position(|listed| listed == address)?;
    let neighbor = match direction {
        ReorderDirection::Up => index.checked_sub(1)?,
        ReorderDirection::Down => Some(index + 1).filter(|neighbor| *neighbor < list.len())?,
    };
    list.swap(index, neighbor);
    Some(list)
}

/// Whether a row's Up or Down would write a list: its press plans
/// something. The page renders the other direction disabled.
pub fn rail_row_can_move(
    rows: &[RailSettingRow],
    address: &str,
    direction: ReorderDirection,
) -> bool {
    plan_rail_section_move(rows, address, direction).is_some()
}

/// The ticked rows' addresses in page order: the list as the page
/// shows it.
fn ticked_addresses(rows: &[RailSettingRow]) -> Vec<String> {
    rows.iter()
        .filter(|row| row.ticked)
        .map(|row| row.address.clone())
        .collect()
}

#[cfg(test)]
mod rail_setting_tests;

#[cfg(test)]
mod panel_tests;
