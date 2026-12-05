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
    /// reserved id, the free edge, and its own default height.
    pub(crate) fn strip() -> Self {
        Self {
            id: SHELL_BAND_ID.to_owned(),
            edge: DeclaredEdge::Free,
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
                band.edge = remembered.map_or_else(
                    || declared(id).map_or(DeclaredEdge::Free, |band| band.edge),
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
    pub fn remember(&mut self, file: PanelsFile) {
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
mod tests {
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
                        state(DeclaredEdge::Free, false, STRIP_BAND_HEIGHT)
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
        // A top-anchored drawer: the free edge is the bottom, where
        // the strip stands.
        let rows = column_rows(&set.standing(Edge::Top, |_| true));
        assert_eq!(
            named(&rows.bottom),
            [("strip", ""), ("band", "chips"), ("band", "logs")],
            "the strip leads its edge, then the bands in declaration order"
        );
        assert_eq!(
            named(&rows.top),
            [("band", "build")],
            "no strip at the top edge: the band keeps its order"
        );
        // Two bands at the top edge: the order reverses, so the first
        // declared stays nearest the strip below.
        set.get_mut("logs")
            .expect("the band")
            .move_to(BandEdge::Top);
        let rows = column_rows(&set.standing(Edge::Top, |_| true));
        assert_eq!(named(&rows.top), [("band", "logs"), ("band", "build")]);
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
    /// at the free edge and the strip's own height, and shaped by the
    /// file's entry like any band.
    #[test]
    fn the_strip_band_is_the_sets_own_instance_first_in_order() {
        let empty = BandSet::declared(&[]);
        assert_eq!(
            strip_of(&empty),
            (
                "tab-strip".to_owned(),
                DeclaredEdge::Free,
                false,
                STRIP_BAND_HEIGHT
            )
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
        // Both free, a top-anchored drawer: both resolve to the bottom
        // edge, the strip nearest the pane.
        let rows = column_rows(&set.standing(Edge::Top, |_| true));
        assert_eq!(named(&rows.bottom), [("strip", ""), ("band", "build")]);
        assert!(rows.top.is_empty());
        // The strip does not stand: the band keeps its slot and no
        // strip row lays.
        let rows = column_rows(&set.standing(Edge::Top, |id| id != SHELL_BAND_ID));
        assert_eq!(named(&rows.bottom), [("band", "build")], "no strip row");
        assert_eq!(named(&rows.top), []);
        // The strip moved to the other edge (the band menu's door):
        // it takes its own edge, and the band keeps the free one.
        set.get_mut(SHELL_BAND_ID)
            .expect("the strip band")
            .move_to(BandEdge::Top);
        let rows = column_rows(&set.standing(Edge::Top, |_| true));
        assert_eq!(named(&rows.top), [("strip", "")]);
        assert_eq!(named(&rows.bottom), [("band", "build")]);
    }
}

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
mod rail_tests {
    use super::*;
    use dropterm::core::slots::{PanelField, Span};

    fn view(id: &str) -> PanelViewRow {
        PanelViewRow {
            id: id.to_owned(),
            title: id.to_owned(),
            container: dropterm::core::lua_host::RIGHT_RAIL.to_owned(),
            panel: None,
            plugin: None,
        }
    }

    /// The sync arms the boot ask; the ask's token bumps once; an
    /// empty registry never fires.
    #[test]
    fn the_boot_ask_fires_once_and_an_empty_registry_never() {
        let mut rail = PanelRail::default();
        assert!(
            rail.requery_due(std::time::Instant::now(), true, None)
                .is_none(),
            "no views, no ask"
        );
        rail.note_views(vec![view("tasks")]);
        let token = rail
            .requery_due(std::time::Instant::now(), true, None)
            .expect("the boot ask fires");
        assert_eq!(token, 1);
        assert!(
            rail.requery_due(std::time::Instant::now(), true, None)
                .is_none(),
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
            .requery_due(std::time::Instant::now(), true, None)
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
        let next = rail.requery_due(
            std::time::Instant::now() + dropterm::core::status::SCRIPT_QUERY_INTERVAL,
            true,
            None,
        );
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
            true,
            None,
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
        let token = rail
            .requery_due(std::time::Instant::now(), true, None)
            .expect("asks");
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
            LaidItem::Field(_) | LaidItem::Chip(_) => panic!("the entry is a text row"),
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
            .requery_due(std::time::Instant::now(), true, None)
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

    // --- the chip entries in the lay (panel-bands, PB1) ---

    /// A chip row as a bare answer carries it: its text, no spans.
    fn chip_item(id: &str, text: &str) -> PanelItem {
        PanelItem::Chip(dropterm::core::slots::PanelChip {
            chip: id.to_owned(),
            text: Some(text.to_owned()),
            spans: None,
            badge: None,
            tip: None,
            class: None,
            copy: None,
            action: None,
        })
    }

    /// The laid chip's id and label, or `None` for any other entry.
    fn chip_of(item: &LaidItem) -> Option<(&str, &str)> {
        match item {
            LaidItem::Chip(chip) => Some((chip.chip.as_str(), chip.text.as_deref()?)),
            _ => None,
        }
    }

    /// The lay keeps a chip where the answer had it, as its own entry
    /// with no press id, and the positional press ids count it: a
    /// chip takes a place, the field's rule.
    #[test]
    fn the_lay_keeps_a_chip_where_the_answer_had_it_and_counts_it_in_the_press_ids() {
        let mut rail = PanelRail::default();
        rail.note_views(vec![view("chips")]);
        let token = rail
            .requery_due(std::time::Instant::now(), true, None)
            .expect("the boot ask");
        rail.apply_reply(
            token,
            false,
            vec![PanelAnswerRow {
                id: "chips".to_owned(),
                content: Some(PanelContent::Rows {
                    rows: vec![
                        chip_item("clock", "12:30"),
                        text_item("alpha", None),
                        chip_item("cwd", "~"),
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
        let [clock, alpha, cwd, bravo] = section.rows.as_slice() else {
            panic!("four entries: {:?}", section.rows);
        };
        assert_eq!(
            (chip_of(clock), chip_of(cwd)),
            (Some(("clock", "12:30")), Some(("cwd", "~"))),
            "each chip lays as the answer gave it: no runs, no press id"
        );
        let (LaidItem::Row(alpha), LaidItem::Row(bravo)) = (alpha, bravo) else {
            panic!("the second and fourth entries are text rows");
        };
        assert_eq!(
            (alpha.press_id.as_str(), bravo.press_id.as_str()),
            ("1", "3"),
            "each chip takes a place in the positional ids, so a text row after a chip \
             numbers as the entry it is"
        );
        assert_eq!(alpha.runs[0].text, "alpha");
        assert_eq!(bravo.runs[0].text, "bravo");
    }

    /// A chip is no field to the field walk and to Tab: the walk names
    /// the fields alone, Tab steps over a chip, and a chip's id is no
    /// field's.
    #[test]
    fn a_chip_is_no_field_to_the_walk_and_to_tab() {
        let mut rail = PanelRail::default();
        rail.note_views(vec![view("search")]);
        let token = rail
            .requery_due(std::time::Instant::now(), true, None)
            .expect("the boot ask");
        rail.apply_reply(
            token,
            false,
            vec![PanelAnswerRow {
                id: "search".to_owned(),
                content: Some(PanelContent::Rows {
                    rows: vec![
                        field_item("q", "Filter…"),
                        chip_item("clock", "12:30"),
                        field_item("go", "Jump to a number"),
                    ],
                }),
            }],
        );
        let walked: Vec<(&str, &str)> = rail
            .fields()
            .iter()
            .map(|field| (field.view, field.field.field.as_str()))
            .collect();
        assert_eq!(walked, [("search", "q"), ("search", "go")]);
        assert_eq!(rail.tab_neighbour("search", "q", false), Some("go"));
        assert_eq!(rail.tab_neighbour("search", "go", true), Some("q"));
        assert_eq!(
            rail.tab_neighbour("search", "clock", false),
            None,
            "a chip's id is no field's"
        );
    }

    // --- the registry's two readers (panel-bands, PB4) ---

    /// A registered view seated in `container`.
    fn seated_view(id: &str, container: &str) -> PanelViewRow {
        PanelViewRow {
            id: id.to_owned(),
            title: id.to_owned(),
            container: container.to_owned(),
            panel: None,
            plugin: None,
        }
    }

    /// The registry carries every registered view, the rail's and the
    /// bands': the two readers split them, and the ask still names
    /// every view, one trip for all.
    #[test]
    fn the_split_readers_name_their_own_rows_and_the_ask_names_both() {
        let mut rail = PanelRail::default();
        rail.note_views(vec![
            view("rail-a"),
            seated_view("in-band", "chips"),
            view("rail-b"),
            seated_view("strip", "tab-strip"),
        ]);
        let ids = |views: Vec<PanelViewRow>| {
            views
                .into_iter()
                .map(|view| view.id)
                .collect::<Vec<String>>()
        };
        assert_eq!(ids(rail.rail_views()), ["rail-a", "rail-b"]);
        let in_band = |band: &str| -> Vec<String> {
            rail.band_views(band)
                .into_iter()
                .map(|view| view.id.clone())
                .collect()
        };
        assert_eq!(in_band("chips"), ["in-band"]);
        assert_eq!(in_band("tab-strip"), ["strip"]);
        assert!(in_band("nowhere").is_empty());
        assert_eq!(
            rail.due_views(),
            ["rail-a", "in-band", "rail-b", "strip"],
            "the ask names both, in registration order"
        );
    }

    // --- the ask's two inputs (panel-bands, PB5) ---

    /// The interval and the floor, for the pins' clocks.
    const INTERVAL: std::time::Duration = dropterm::core::status::SCRIPT_QUERY_INTERVAL;
    const FLOOR: std::time::Duration = MIRROR_ASK_FLOOR;

    /// The status mirror with `scrolled_back` lines.
    fn mirror(scrolled_back: u32) -> serde_json::Value {
        serde_json::json!({ "scrolled_back": scrolled_back })
    }

    /// A rail over one view seated in `container`, its boot ask spent
    /// at `t0` carrying `mirror`.
    fn asked_rail(
        container: &str,
        t0: std::time::Instant,
        mirror: Option<&serde_json::Value>,
    ) -> PanelRail {
        let mut rail = PanelRail::default();
        rail.note_views(vec![seated_view("v", container)]);
        rail.requery_due(t0, true, mirror).expect("the boot ask");
        rail
    }

    #[test]
    fn hidden_nothing_fires_but_the_boot_ask_once() {
        let t0 = std::time::Instant::now();
        let mut rail = PanelRail::default();
        rail.note_views(vec![seated_view("v", "chips")]);
        assert_eq!(
            rail.requery_due(t0, false, Some(&mirror(0))),
            Some(1),
            "the boot ask fires once at launch, so the first summon paints"
        );
        assert!(
            rail.requery_due(t0, false, Some(&mirror(9))).is_none(),
            "not a mirror change"
        );
        rail.note_dirty();
        assert!(
            rail.requery_due(t0, false, None).is_none(),
            "not a dirty pull"
        );
        assert!(
            rail.requery_due(t0 + 2 * INTERVAL, false, None).is_none(),
            "not the interval"
        );
        assert_eq!(
            rail.requery_due(t0 + 2 * INTERVAL, true, None),
            Some(2),
            "shown, the pull that waited fires"
        );
    }

    #[test]
    fn a_show_arms_one_ask_and_it_spends() {
        let t0 = std::time::Instant::now();
        let mut rail = asked_rail("right-rail", t0, None);
        assert!(
            rail.requery_due(t0, true, None).is_none(),
            "shown by itself asks nothing: the turn arms the ask"
        );
        rail.note_shown();
        assert_eq!(rail.requery_due(t0, true, None), Some(2), "the show's ask");
        assert!(rail.requery_due(t0, true, None).is_none(), "spent");
    }

    #[test]
    fn a_changed_mirror_asks_once_the_floor_has_passed_and_never_inside_it() {
        let t0 = std::time::Instant::now();
        let mut rail = asked_rail("chips", t0, Some(&mirror(0)));
        assert!(
            rail.requery_due(t0 + FLOOR / 2, true, Some(&mirror(9)))
                .is_none(),
            "inside the floor"
        );
        assert_eq!(
            rail.requery_due(t0 + FLOOR, true, Some(&mirror(9))),
            Some(2),
            "the floor passed and the mirror changed"
        );
        assert!(
            rail.requery_due(t0 + 3 * FLOOR, true, Some(&mirror(9)))
                .is_none(),
            "an unchanged mirror fires nothing"
        );
        assert_eq!(
            rail.requery_due(t0 + FLOOR + INTERVAL, true, Some(&mirror(9))),
            Some(3),
            "the interval fires with no change"
        );
    }

    #[test]
    fn a_registry_of_rail_views_alone_never_asks_on_the_mirror() {
        let t0 = std::time::Instant::now();
        let mut rail = asked_rail("right-rail", t0, Some(&mirror(0)));
        assert!(
            rail.requery_due(t0 + 3 * FLOOR, true, Some(&mirror(9)))
                .is_none(),
            "no band view watches the mirror"
        );
        assert_eq!(
            rail.requery_due(t0 + INTERVAL, true, Some(&mirror(9))),
            Some(2),
            "the interval still fires"
        );
    }

    #[test]
    fn a_registry_of_left_rail_views_alone_never_asks_on_the_mirror() {
        // The left rail is a rail (left-rail spec): its views are asked
        // on the rail's cadence, and no mirror change re-asks them.
        let t0 = std::time::Instant::now();
        let mut rail = asked_rail("left-rail", t0, Some(&mirror(0)));
        assert!(
            rail.requery_due(t0 + 3 * FLOOR, true, Some(&mirror(9)))
                .is_none(),
            "no rail view watches the mirror, on either rail"
        );
        assert_eq!(
            rail.requery_due(t0 + INTERVAL, true, Some(&mirror(9))),
            Some(2),
            "the interval still fires"
        );
    }

    #[test]
    fn views_on_lists_each_rail_s_rows_and_rail_views_is_the_right_s() {
        // One registry, one row list (left-rail spec): the per-rail
        // read hands each rail its own rows, in registration order,
        // and a band's view reaches neither.
        let mut rail = PanelRail::default();
        rail.note_views(vec![
            view("tasks"),
            seated_view("notes", "left-rail"),
            view("git"),
            seated_view("chips", "chips"),
        ]);
        let ids = |rows: Vec<PanelViewRow>| -> Vec<String> {
            rows.into_iter().map(|row| row.id).collect()
        };
        assert_eq!(
            ids(rail.views_on(dropterm::core::lua_host::PanelSeat::RightRail)),
            ["tasks", "git"],
            "the right rail's rows"
        );
        assert_eq!(
            ids(rail.views_on(dropterm::core::lua_host::PanelSeat::LeftRail)),
            ["notes"],
            "the left rail's rows"
        );
        assert_eq!(
            rail.rail_views(),
            rail.views_on(dropterm::core::lua_host::PanelSeat::RightRail)
        );
    }

    #[test]
    fn hidden_a_changed_mirror_asks_nothing_and_the_show_carries_the_new_mirror() {
        let t0 = std::time::Instant::now();
        let mut rail = asked_rail("chips", t0, Some(&mirror(0)));
        assert!(
            rail.requery_due(t0 + 3 * INTERVAL, false, Some(&mirror(9)))
                .is_none(),
            "hidden, the mirror's change waits"
        );
        rail.note_shown();
        assert_eq!(
            rail.requery_due(t0 + 3 * INTERVAL, true, Some(&mirror(9))),
            Some(2),
            "one ask at the show"
        );
        assert!(
            rail.requery_due(t0 + 3 * INTERVAL + FLOOR, true, Some(&mirror(9)))
                .is_none(),
            "the mirror that ask carried is the baseline"
        );
    }

    // --- the chip fit (panel-bands, PB6) ---

    /// One chip's widths: `natural` as written, half of it elided.
    fn width_of(natural: f32) -> ChipWidth {
        ChipWidth {
            natural,
            elided: natural / 2.0,
        }
    }

    /// The fit over chips whose widths are given in order, no gap:
    /// each row as `(index, elided)`.
    fn fit(width: f32, rows: usize, widths: &[f32]) -> Vec<Vec<(usize, bool)>> {
        fit_chips(width, rows, 0.0, widths, |&natural| width_of(natural))
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|place| (place.index, place.elided))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn chips_lay_in_order_and_wrap_onto_further_rows() {
        assert_eq!(
            fit(100.0, 2, &[30.0, 30.0, 30.0, 30.0]),
            [vec![(0, false), (1, false), (2, false)], vec![(3, false)]],
            "a row fills until the next chip does not fit, then wraps"
        );
        assert_eq!(
            fit(100.0, 1, &[30.0, 30.0, 30.0]),
            [vec![(0, false), (1, false), (2, false)]],
            "one row at the default height"
        );
    }

    /// The fit behind leading chips that drop first (panel-bands
    /// decision 8): on overflow they give their seats in order, before
    /// the fit's own end drops, so the chips after them stand.
    #[test]
    fn the_leading_chips_that_drop_first_give_their_seats_in_order_before_the_end_drops() {
        let widths: [f32; 4] = [30.0; 4];
        let leading = |width: f32, drops_first: usize| {
            fit_chips_leading(
                width,
                1,
                0.0,
                &widths,
                |&natural| width_of(natural),
                drops_first,
            )
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|place| (place.index, place.elided))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
        };
        // Four chips of 30 px in a 100 px row: the fourth does not
        // fit, and one elision frees too little to seat it.
        assert_eq!(
            fit(100.0, 1, &[30.0, 30.0, 30.0, 30.0]),
            [vec![(0, false), (1, false), (2, false)]],
            "plain, the fourth drops"
        );
        assert_eq!(
            leading(100.0, 0),
            [vec![(0, false), (1, false), (2, false)]],
            "with none counted, the first chip is a chip like any other"
        );
        assert_eq!(
            leading(100.0, 1),
            [vec![(1, false), (2, false), (3, false)]],
            "one counted: it gives its seat, and the other three stand"
        );
        assert_eq!(
            leading(100.0, 2),
            [vec![(1, false), (2, false), (3, false)]],
            "two counted: the first gives its seat, and that seats the rest"
        );
        // With room for every chip the leaders stand.
        assert_eq!(
            leading(130.0, 2),
            [vec![(0, false), (1, false), (2, false), (3, false)]]
        );
        // When the rest overflow too, the end drops after the leaders.
        assert_eq!(leading(70.0, 1), [vec![(1, false), (2, false)]]);
        assert_eq!(
            leading(60.0, 2),
            [vec![(2, false), (3, false)]],
            "both leaders give their seats in turn, and the end two stand"
        );
        // A row too narrow for the first chip alone: the next chip
        // takes its seat, elided.
        assert_eq!(leading(20.0, 1), [vec![(1, true)]]);
    }

    #[test]
    fn on_an_overflowing_row_the_longest_elides_first() {
        assert_eq!(
            fit(100.0, 1, &[40.0, 30.0, 20.0, 30.0]),
            [vec![(0, true), (1, false), (2, false), (3, false)]],
            "the longest chip on the row gives its text half to seat the next"
        );
    }

    #[test]
    fn an_overflowing_chip_no_elision_seats_drops_and_costs_no_space() {
        assert_eq!(
            fit(100.0, 1, &[40.0, 30.0, 20.0, 70.0, 10.0]),
            [vec![(0, false), (1, false), (2, false), (4, false)]],
            "the 70 px chip drops, nothing elides for it, and the 10 px chip after takes the room"
        );
        assert_eq!(
            fit(100.0, 1, &[40.0, 30.0, 20.0, 60.0]),
            [vec![(0, false), (1, false), (2, false)]],
            "one elision is the remedy; when it does not seat the chip, the chip drops and the row stands as it was"
        );
    }

    #[test]
    fn the_overflowing_chip_itself_elides_when_it_is_the_longest() {
        assert_eq!(
            fit(100.0, 1, &[200.0]),
            [vec![(0, true)]],
            "a chip wider than the band alone elides to its half"
        );
        assert_eq!(
            fit(100.0, 1, &[40.0, 30.0, 45.0]),
            [vec![(0, false), (1, false), (2, true)]],
            "the longest is the one at the door: it elides, and the row does not"
        );
        assert!(
            fit(10.0, 1, &[30.0, 30.0]).is_empty(),
            "nothing fits, nothing lays"
        );
    }

    #[test]
    fn the_gap_counts_and_the_rows_follow_the_height() {
        let widths = [30.0, 30.0, 30.0, 30.0];
        let laid = fit_chips(100.0, 1, 5.0, &widths, |&natural| width_of(natural));
        assert_eq!(
            laid,
            [vec![
                ChipPlace {
                    index: 0,
                    elided: false
                },
                ChipPlace {
                    index: 1,
                    elided: false
                },
                ChipPlace {
                    index: 2,
                    elided: false
                },
            ]],
            "three chips and two gaps fill 100 px; the fourth would need elision it cannot afford alone"
        );
        assert_eq!(band_rows(28), 1);
        assert_eq!(band_rows(56), 2);
        assert_eq!(band_rows(100), 3);
        assert_eq!(band_rows(20), 1, "the floor's band still lays one row");
    }

    #[test]
    fn a_chip_too_wide_for_any_row_wraps_elided_onto_the_next_row() {
        // Two rows, and a chip wider than the band itself: it takes
        // the next row elided, and never squeezes the row before it.
        assert_eq!(
            fit(100.0, 2, &[30.0, 140.0, 20.0]),
            [vec![(0, false)], vec![(1, true), (2, false)]],
            "the wide chip wraps elided and the row before it stands whole"
        );
        // One row: no row to wrap to, so the last row's own remedy
        // seats it, elided beside the first.
        assert_eq!(fit(100.0, 1, &[30.0, 140.0]), [vec![(0, false), (1, true)]]);
    }

    /// Tab's order and wrap (panel-controls): a view's fields in row
    /// order, next and previous, wrapping at both ends; a lone field
    /// is its own neighbour; an unknown id, or a view without content,
    /// names none.
    #[test]
    fn tab_moves_through_a_views_fields_in_row_order_and_wraps() {
        let mut rail = PanelRail::default();
        rail.note_views(vec![view("search"), view("notes")]);
        let token = rail
            .requery_due(std::time::Instant::now(), true, None)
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
                        field_item("go", "Jump"),
                        text_item("bravo", None),
                        field_item("z", "Last"),
                    ],
                }),
            }],
        );
        assert!(
            rail.has_content("search") && !rail.has_content("notes"),
            "a view that answered has content; a view that never did has none"
        );
        assert_eq!(
            rail.tab_neighbour("search", "q", false),
            Some("go"),
            "the next field in row order, the text rows skipped"
        );
        assert_eq!(rail.tab_neighbour("search", "go", false), Some("z"));
        assert_eq!(
            rail.tab_neighbour("search", "z", false),
            Some("q"),
            "the list wraps at its end"
        );
        assert_eq!(
            rail.tab_neighbour("search", "q", true),
            Some("z"),
            "and backwards at its start"
        );
        assert_eq!(rail.tab_neighbour("search", "go", true), Some("q"));
        assert_eq!(
            rail.tab_neighbour("search", "nope", false),
            None,
            "an id the view does not hold"
        );
        assert_eq!(
            rail.tab_neighbour("notes", "q", false),
            None,
            "a view with no content"
        );
    }
}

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
mod field_tests {
    use super::*;
    use dropterm::core::slots::PanelContent;

    fn view(id: &str) -> PanelViewRow {
        PanelViewRow {
            id: id.to_owned(),
            title: id.to_owned(),
            container: dropterm::core::lua_host::RIGHT_RAIL.to_owned(),
            panel: None,
            plugin: None,
        }
    }

    fn key(view: &str, field: &str) -> FieldKey {
        FieldKey {
            view: view.to_owned(),
            field: field.to_owned(),
        }
    }

    /// A field row: its id, the script's `value` and `set` together
    /// or neither, and no hint.
    fn field(id: &str, value: Option<&str>, set: Option<u64>) -> PanelItem {
        PanelItem::Field(PanelField {
            field: id.to_owned(),
            placeholder: None,
            value: value.map(str::to_owned),
            set,
        })
    }

    /// One ask-and-reply round over a rail holding the given views:
    /// the dirty pull's ask, then the reply landing fresh.
    fn reply(rail: &mut PanelRail, views: &[&str], rows: Vec<PanelAnswerRow>) {
        rail.note_views(views.iter().map(|id| view(id)).collect());
        rail.note_dirty();
        let token = rail
            .requery_due(std::time::Instant::now(), true, None)
            .expect("a dirty rail asks");
        rail.apply_reply(token, false, rows);
    }

    /// The answer that `view`'s rows are `rows`.
    fn rows_of(view: &str, rows: Vec<PanelItem>) -> PanelAnswerRow {
        PanelAnswerRow {
            id: view.to_owned(),
            content: Some(PanelContent::Rows { rows }),
        }
    }

    fn change(view: &str, field: &str, text: &str, set: Option<u64>) -> FieldChange {
        FieldChange {
            key: key(view, field),
            text: text.to_owned(),
            set,
            placeholder: None,
        }
    }

    /// A first sight builds from the script's `value`, and from then
    /// on a constant `set` never applies again: the typed text stands
    /// across any number of replies.
    #[test]
    fn the_typed_text_stands_across_replies_carrying_a_constant_set() {
        let mut rail = PanelRail::default();
        let mut ledger = PanelFields::default();
        let first = vec![rows_of("search", vec![field("q", Some(""), Some(0))])];
        reply(&mut rail, &["search"], first.clone());
        let plan = ledger.plan(&rail.fields(), |_| false);
        assert_eq!(
            plan,
            FieldPlan {
                build: vec![change("search", "q", "", Some(0))],
                ..FieldPlan::default()
            },
            "a first sight builds from the script's value, its set riding the seed"
        );
        ledger.apply(&plan);
        ledger.note_typed(&key("search", "q"), "bra".to_owned());
        for _ in 0..3 {
            reply(&mut rail, &["search"], first.clone());
            let plan = ledger.plan(&rail.fields(), |_| true);
            assert_eq!(
                plan,
                FieldPlan::default(),
                "a constant set never applies again"
            );
        }
        // The typed text is what the ledger keeps: a parked input
        // rebuilds from it.
        assert_eq!(
            ledger.plan(&rail.fields(), |_| false).build,
            [change("search", "q", "bra", Some(0))],
            "the typed text stands"
        );
    }

    /// A changed `set` applies: the plan names the script's text and
    /// the ledger takes it; the same answer again is quiet.
    #[test]
    fn a_changed_set_applies_and_the_ledger_takes_the_scripts_text() {
        let mut rail = PanelRail::default();
        let mut ledger = PanelFields::default();
        reply(
            &mut rail,
            &["search"],
            vec![rows_of("search", vec![field("q", Some(""), Some(0))])],
        );
        ledger.apply(&ledger.plan(&rail.fields(), |_| false));
        ledger.note_typed(&key("search", "q"), "bra".to_owned());
        reply(
            &mut rail,
            &["search"],
            vec![rows_of("search", vec![field("q", Some("cha"), Some(1))])],
        );
        let plan = ledger.plan(&rail.fields(), |_| true);
        assert_eq!(
            plan,
            FieldPlan {
                apply: vec![change("search", "q", "cha", Some(1))],
                ..FieldPlan::default()
            },
            "a changed set applies the script's value"
        );
        ledger.apply(&plan);
        assert_eq!(
            ledger.plan(&rail.fields(), |_| false).build,
            [change("search", "q", "cha", Some(1))],
            "the ledger takes the script's text"
        );
        assert_eq!(
            ledger.plan(&rail.fields(), |_| true),
            FieldPlan::default(),
            "the same set again is quiet"
        );
    }

    /// A nil answer or a vanished view drops the field: the plan
    /// names the key in `drop`, and the ledger forgets its text.
    #[test]
    fn a_nil_answer_or_a_vanished_view_drops_the_field() {
        let mut rail = PanelRail::default();
        let mut ledger = PanelFields::default();
        let built = vec![rows_of("search", vec![field("q", None, None)])];
        reply(&mut rail, &["search"], built.clone());
        ledger.apply(&ledger.plan(&rail.fields(), |_| false));
        reply(
            &mut rail,
            &["search"],
            vec![PanelAnswerRow {
                id: "search".to_owned(),
                content: None,
            }],
        );
        assert_eq!(
            ledger.plan(&rail.fields(), |_| true),
            FieldPlan {
                drop: vec![key("search", "q")],
                ..FieldPlan::default()
            },
            "a nil answer drops the field"
        );
        ledger.apply(&ledger.plan(&rail.fields(), |_| true));
        assert_eq!(
            ledger.plan(&[], |_| true),
            FieldPlan::default(),
            "the ledger forgot the field: nothing is left to drop"
        );

        reply(&mut rail, &["search"], built);
        assert_eq!(
            ledger.plan(&rail.fields(), |_| false).build,
            [change("search", "q", "", None)],
            "the field is back as a first sight, seeded from the script"
        );
        ledger.apply(&ledger.plan(&rail.fields(), |_| false));
        rail.note_views(Vec::new());
        assert_eq!(
            ledger.plan(&rail.fields(), |_| true).drop,
            [key("search", "q")],
            "a vanished view drops its fields"
        );
    }

    /// An omitted view and a stale reply keep the field: neither
    /// changes the rail's content, so the plan is quiet.
    #[test]
    fn an_omitted_view_and_a_stale_reply_keep_the_field() {
        let mut rail = PanelRail::default();
        let mut ledger = PanelFields::default();
        reply(
            &mut rail,
            &["search", "notes"],
            vec![
                rows_of("search", vec![field("q", None, None)]),
                rows_of("notes", vec![field("z", None, None)]),
            ],
        );
        ledger.apply(&ledger.plan(&rail.fields(), |_| false));
        // The next reply omits `search`: its content keeps.
        reply(
            &mut rail,
            &["search", "notes"],
            vec![rows_of("notes", vec![field("z", None, None)])],
        );
        assert_eq!(
            ledger.plan(&rail.fields(), |_| true),
            FieldPlan::default(),
            "an omitted view keeps its field"
        );
        // A stale reply is dropped whole, whatever it says.
        rail.note_dirty();
        let token = rail
            .requery_due(std::time::Instant::now(), true, None)
            .expect("a dirty rail asks");
        rail.apply_reply(
            token,
            true,
            vec![PanelAnswerRow {
                id: "search".to_owned(),
                content: None,
            }],
        );
        assert_eq!(
            ledger.plan(&rail.fields(), |_| true),
            FieldPlan::default(),
            "a stale reply keeps the field"
        );
        // The plan's teeth, shown in the same breath: a fresh nil
        // answer does drop the field.
        reply(
            &mut rail,
            &["search", "notes"],
            vec![
                PanelAnswerRow {
                    id: "search".to_owned(),
                    content: None,
                },
                rows_of("notes", vec![field("z", None, None)]),
            ],
        );
        assert_eq!(
            ledger.plan(&rail.fields(), |_| true).drop,
            [key("search", "q")],
            "so the quiet above was the omission and the staleness, not a plan that names nothing"
        );
    }

    /// The plan names exactly the keys the content names: a field the
    /// content gains is built, one it lost is dropped, and a standing
    /// one with an unchanged `set` is left alone. The content lists
    /// views in registration order and a view's fields in row order.
    #[test]
    fn the_plan_names_exactly_the_keys_the_content_names() {
        let mut rail = PanelRail::default();
        let mut ledger = PanelFields::default();
        reply(
            &mut rail,
            &["notes", "search"],
            vec![
                rows_of("notes", vec![field("z", None, None)]),
                rows_of(
                    "search",
                    vec![field("old", None, None), field("q", None, None)],
                ),
            ],
        );
        ledger.apply(&ledger.plan(&rail.fields(), |_| false));
        reply(
            &mut rail,
            &["notes", "search"],
            vec![
                rows_of("notes", vec![field("z", None, None)]),
                rows_of(
                    "search",
                    vec![
                        field("go", None, None),
                        field("q", None, None),
                        PanelItem::Row(dropterm::core::slots::PanelRow {
                            spans: Vec::new(),
                            id: None,
                            class: None,
                            style: Vec::new(),
                        }),
                    ],
                ),
            ],
        );
        let order: Vec<(&str, &str)> = rail
            .fields()
            .iter()
            .map(|entry| (entry.view, entry.field.field.as_str()))
            .collect();
        assert_eq!(
            order,
            [("notes", "z"), ("search", "go"), ("search", "q")],
            "views in registration order, a view's fields in row order"
        );
        let plan = ledger.plan(&rail.fields(), |_| true);
        assert_eq!(
            plan,
            FieldPlan {
                build: vec![change("search", "go", "", None)],
                drop: vec![key("search", "old")],
                ..FieldPlan::default()
            },
            "exactly the keys the content names: one gained, one lost, the rest left alone"
        );
    }

    /// A parked input rebuilds from the text the ledger kept, its
    /// `set` unchanged; parked with a changed `set`, it rebuilds from
    /// the script's value.
    #[test]
    fn a_parked_field_rebuilds_from_the_ledgers_text() {
        let mut rail = PanelRail::default();
        let mut ledger = PanelFields::default();
        reply(
            &mut rail,
            &["search"],
            vec![rows_of("search", vec![field("q", Some(""), Some(0))])],
        );
        ledger.apply(&ledger.plan(&rail.fields(), |_| false));
        ledger.note_typed(&key("search", "q"), "bra".to_owned());
        assert_eq!(
            ledger.plan(&rail.fields(), |_| false),
            FieldPlan {
                build: vec![change("search", "q", "bra", Some(0))],
                ..FieldPlan::default()
            },
            "a parked input rebuilds from the ledger's text"
        );
        reply(
            &mut rail,
            &["search"],
            vec![rows_of("search", vec![field("q", Some("cha"), Some(1))])],
        );
        assert_eq!(
            ledger.plan(&rail.fields(), |_| false),
            FieldPlan {
                build: vec![change("search", "q", "cha", Some(1))],
                ..FieldPlan::default()
            },
            "parked with a changed set, the script's value seeds it"
        );
    }

    /// A changed `set` and a changed hint in one answer are both in
    /// the plan: the set's apply does not swallow the hint.
    #[test]
    fn a_changed_set_and_a_changed_hint_ride_one_answer() {
        let mut rail = PanelRail::default();
        let mut ledger = PanelFields::default();
        reply(
            &mut rail,
            &["search"],
            vec![rows_of("search", vec![field("q", Some(""), Some(0))])],
        );
        ledger.apply(&ledger.plan(&rail.fields(), |_| false));
        reply(
            &mut rail,
            &["search"],
            vec![rows_of(
                "search",
                vec![PanelItem::Field(PanelField {
                    field: "q".to_owned(),
                    placeholder: Some("Filter…".to_owned()),
                    value: Some("cha".to_owned()),
                    set: Some(1),
                })],
            )],
        );
        let mut expected = FieldPlan {
            apply: vec![FieldChange {
                placeholder: Some("Filter…".to_owned()),
                ..change("search", "q", "cha", Some(1))
            }],
            ..FieldPlan::default()
        };
        expected
            .hint
            .push((key("search", "q"), Some("Filter…".to_owned())));
        assert_eq!(
            ledger.plan(&rail.fields(), |_| true),
            expected,
            "the set applies and the hint follows"
        );
    }

    /// A changed hint is in the plan once, and the ledger remembers
    /// it: the same hint again is quiet.
    #[test]
    fn a_changed_hint_is_in_the_plan_once() {
        let mut rail = PanelRail::default();
        let mut ledger = PanelFields::default();
        let hinted = PanelItem::Field(PanelField {
            field: "q".to_owned(),
            placeholder: Some("Filter…".to_owned()),
            value: None,
            set: None,
        });
        reply(
            &mut rail,
            &["search"],
            vec![rows_of("search", vec![field("q", None, None)])],
        );
        ledger.apply(&ledger.plan(&rail.fields(), |_| false));
        reply(
            &mut rail,
            &["search"],
            vec![rows_of("search", vec![hinted.clone()])],
        );
        assert_eq!(
            ledger.plan(&rail.fields(), |_| true).hint,
            [(key("search", "q"), Some("Filter…".to_owned()))],
            "a changed hint is in the plan"
        );
        ledger.apply(&ledger.plan(&rail.fields(), |_| true));
        assert_eq!(
            ledger.plan(&rail.fields(), |_| true),
            FieldPlan::default(),
            "the same hint again is quiet"
        );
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
            store.open("toolkit", "build", None),
            "the first open creates the seat"
        );
        assert!(
            !store.open("toolkit", "build", None),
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
        store.open("a", "build", None);
        store.open("b", "build", None);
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
        store.open("toolkit", "build", None);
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
        store.open("toolkit", "build", None);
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
        store.open("toolkit", "build", None);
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
            store.open(plugin, name, None);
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
        store.open("toolkit", "build", None);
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
            store.open("toolkit", name, None);
        }
        store.open("toolkit", "deploy", None);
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
mod rail_section_tests {
    use super::*;

    fn view(id: &str) -> PanelViewRow {
        PanelViewRow {
            id: id.to_owned(),
            title: id.to_owned(),
            container: dropterm::core::lua_host::RIGHT_RAIL.to_owned(),
            panel: None,
            plugin: None,
        }
    }

    /// A store holding one channel per (plugin, name), opened in
    /// order.
    fn channels(seats: &[(&str, &str)]) -> OutputChannels {
        let mut store = OutputChannels::default();
        for (plugin, name) in seats {
            store.open(plugin, name, None);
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

    /// A memo names its rail in both its lines (left-rail spec): the
    /// left rail's memo says `left rail sections`, and the right's,
    /// the default, says `rail sections`, the wording RS3 froze.
    #[test]
    fn a_memo_names_its_rail_in_its_two_lines() {
        let views = [view("notes")];
        let gapped = order_rail_sections(&views, std::iter::empty(), Some(&list(&["ghost"])));
        let mut left = RailSectionNotices::for_seat(dropterm::core::lua_host::PanelSeat::LeftRail);
        left.note_registry_report();
        assert_eq!(
            left.note(&gapped),
            [
                "dropterm: plugins: left rail sections configured but not standing: [\"ghost\"]",
                "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
            ],
            "the left rail's wording"
        );
        let mut right =
            RailSectionNotices::for_seat(dropterm::core::lua_host::PanelSeat::RightRail);
        right.note_registry_report();
        assert_eq!(
            right.note(&gapped),
            [
                "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                "dropterm: plugins: rail sections standing but not listed: [\"notes\"]",
            ],
            "the right rail's wording, the default's"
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
mod rail_setting_tests {
    use super::*;

    fn view(id: &str, title: &str) -> PanelViewRow {
        PanelViewRow {
            id: id.to_owned(),
            title: title.to_owned(),
            container: dropterm::core::lua_host::RIGHT_RAIL.to_owned(),
            panel: None,
            plugin: None,
        }
    }

    /// A store holding one channel per (plugin, name), opened in
    /// order.
    fn channels(seats: &[(&str, &str)]) -> OutputChannels {
        let mut store = OutputChannels::default();
        for (plugin, name) in seats {
            store.open(plugin, name, None);
        }
        store
    }

    /// The user's list, set.
    fn list(entries: &[&str]) -> Vec<String> {
        entries.iter().map(|entry| (*entry).to_owned()).collect()
    }

    /// The rows as (address, label, ticked, loaded).
    fn shape(rows: &[RailSettingRow]) -> Vec<(&str, &str, bool, bool)> {
        rows.iter()
            .map(|row| {
                (
                    row.address.as_str(),
                    row.label.as_str(),
                    row.ticked,
                    row.loaded,
                )
            })
            .collect()
    }

    /// Unset is today: the registry's views in registration order,
    /// then the channels in creation order, every row ticked and
    /// loaded.
    #[test]
    fn an_unset_list_gives_todays_order_with_every_row_ticked() {
        let views = [view("tasks", "Tasks"), view("git", "Git")];
        let store = channels(&[("ops", "build"), ("ops", "test")]);
        let rows = rail_setting_rows(None, &views, store.sections());
        assert_eq!(
            shape(&rows),
            [
                ("tasks", "Tasks", true, true),
                ("git", "Git", true, true),
                ("ops/build", "build", true, true),
                ("ops/test", "test", true, true),
            ]
        );
    }

    /// Set means the list: each listed entry in its place, a listed id
    /// nothing stands behind ticked and not loaded, then the standing
    /// sections the list leaves out, unticked, in the rail's own
    /// order.
    #[test]
    fn a_set_list_keeps_its_order_with_a_not_loaded_row_in_its_place() {
        let views = [view("tasks", "Tasks"), view("git", "Git")];
        let store = channels(&[("ops", "build"), ("ops", "test")]);
        let list = list(&["ghost/panel", "git", "ops/build"]);
        let rows = rail_setting_rows(Some(&list), &views, store.sections());
        assert_eq!(
            shape(&rows),
            [
                ("ghost/panel", "ghost/panel", true, false),
                ("git", "Git", true, true),
                ("ops/build", "build", true, true),
                ("tasks", "Tasks", false, true),
                ("ops/test", "test", false, true),
            ]
        );
    }

    /// A repeated entry keeps its first place, as one row.
    #[test]
    fn a_repeated_entry_is_one_row() {
        let views = [view("tasks", "Tasks"), view("git", "Git")];
        let store = OutputChannels::default();
        let list = list(&["git", "tasks", "git"]);
        let rows = rail_setting_rows(Some(&list), &views, store.sections());
        assert_eq!(
            shape(&rows),
            [("git", "Git", true, true), ("tasks", "Tasks", true, true)]
        );
    }

    /// An empty list hides every standing section: each is an unticked
    /// row in the rail's own order, so the page can tick it again.
    #[test]
    fn an_empty_list_leaves_every_standing_section_unticked() {
        let views = [view("tasks", "Tasks")];
        let store = channels(&[("ops", "build")]);
        let rows = rail_setting_rows(Some(&[]), &views, store.sections());
        assert_eq!(
            shape(&rows),
            [
                ("tasks", "Tasks", false, true),
                ("ops/build", "build", false, true),
            ]
        );
    }

    /// A slashed id reads as the resolver reads it: the channel's
    /// address while that channel stands, otherwise the view's own id.
    #[test]
    fn a_view_id_carrying_a_slash_reads_as_the_resolver_reads_it() {
        let views = [view("ops/build", "Build view")];
        let list = list(&["ops/build"]);

        // No channel stands behind the address: the entry is the
        // view's own id.
        let store = OutputChannels::default();
        let rows = rail_setting_rows(Some(&list), &views, store.sections());
        assert_eq!(shape(&rows), [("ops/build", "Build view", true, true)]);

        // The channel stands: the entry names it, and the view is the
        // unticked row after it.
        let store = channels(&[("ops", "build")]);
        let rows = rail_setting_rows(Some(&list), &views, store.sections());
        assert_eq!(
            shape(&rows),
            [
                ("ops/build", "build", true, true),
                ("ops/build", "Build view", false, true),
            ]
        );
    }

    /// The unticked rows are the resolver's own `hidden` list, in its
    /// order: the page decides nothing for itself about what the list
    /// leaves out.
    #[test]
    fn the_unticked_rows_are_the_resolver_s_hidden_list() {
        let views = [view("tasks", "Tasks"), view("git", "Git")];
        let store = channels(&[("ops", "build"), ("ops", "test")]);
        for entries in [
            list(&[]),
            list(&["git"]),
            list(&["ops/test", "ghost", "tasks"]),
        ] {
            let order = order_rail_sections(&views, store.sections(), Some(&entries));
            let rows = rail_setting_rows(Some(&entries), &views, store.sections());
            let unticked: Vec<&str> = rows
                .iter()
                .filter(|row| !row.ticked)
                .map(|row| row.address.as_str())
                .collect();
            assert_eq!(unticked, order.hidden, "the list {entries:?}");
        }
    }

    // --- the planners (rail-settings RT4) ---

    /// The fixture the planner pins stand on: the views `tasks` and
    /// `git`, the channels `ops/build` and `ops/test`, read through the
    /// user's `list`.
    fn rows_for(list: Option<&[String]>) -> Vec<RailSettingRow> {
        let views = [view("tasks", "Tasks"), view("git", "Git")];
        let mut store = OutputChannels::default();
        store.open("ops", "build", None);
        store.open("ops", "test", None);
        rail_setting_rows(list, &views, store.sections())
    }

    /// The list a plan writes, or `None`.
    fn written(plan: Option<&[String]>) -> Option<Vec<&str>> {
        plan.map(|entries| entries.iter().map(String::as_str).collect())
    }

    /// A view seated on the left rail (left-rail spec): the left
    /// list's rows are the left rail's alone, with no channel.
    fn left_view(id: &str, title: &str) -> PanelViewRow {
        PanelViewRow {
            container: dropterm::core::lua_host::LEFT_RAIL.to_owned(),
            ..view(id, title)
        }
    }

    /// Nothing is written before a press, so the first untick with the
    /// list unset writes the whole standing list, without the row.
    #[test]
    fn the_first_untick_on_an_unset_list_writes_the_standing_list_without_the_row() {
        let rows = rows_for(None);
        assert_eq!(
            written(plan_rail_section_toggle(&rows, "git", false).as_deref()),
            Some(vec!["tasks", "ops/build", "ops/test"])
        );
    }

    /// The left list goes through the same builder and planners as the
    /// right's (left-rail spec), with no channel: the first untick on
    /// an unset left list writes the standing left list without the
    /// row.
    #[test]
    fn the_first_untick_on_an_unset_left_list_writes_the_standing_left_list_without_the_row() {
        let views = [left_view("notes", "Notes"), left_view("scratch", "Scratch")];
        let rows = rail_setting_rows(None, &views, std::iter::empty());
        assert_eq!(
            written(plan_rail_section_toggle(&rows, "notes", false).as_deref()),
            Some(vec!["scratch"]),
            "the other left view, alone"
        );
    }

    /// A ticked-again left view joins the left list at its end: the
    /// page keeps no place for an unticked row.
    #[test]
    fn a_ticked_again_left_view_joins_the_left_list_at_its_end() {
        let views = [left_view("notes", "Notes"), left_view("scratch", "Scratch")];
        let list = list(&["notes"]);
        let rows = rail_setting_rows(Some(&list), &views, std::iter::empty());
        assert_eq!(
            written(plan_rail_section_toggle(&rows, "scratch", true).as_deref()),
            Some(vec!["notes", "scratch"]),
            "after the listed view"
        );
    }

    /// A right view's id in the left list is a not-loaded row: the
    /// left rows are the left rail's alone, so nothing stands behind
    /// it there.
    #[test]
    fn a_right_view_s_id_in_the_left_list_is_a_not_loaded_row() {
        let views = [left_view("notes", "Notes")];
        let list = list(&["tasks"]);
        let rows = rail_setting_rows(Some(&list), &views, std::iter::empty());
        assert_eq!(
            shape(&rows),
            [
                ("tasks", "tasks", true, false),
                ("notes", "Notes", false, true),
            ],
            "the right view's id not loaded, then the left view unlisted"
        );
    }

    /// The first move with the list unset writes today's order with the
    /// swap.
    #[test]
    fn the_first_move_on_an_unset_list_writes_todays_order_with_the_swap() {
        let rows = rows_for(None);
        assert_eq!(
            written(plan_rail_section_move(&rows, "git", ReorderDirection::Up).as_deref()),
            Some(vec!["git", "tasks", "ops/build", "ops/test"])
        );
    }

    /// A move trades a ticked row with its neighbor in the list, and
    /// leaves the unticked rows out of what it writes.
    #[test]
    fn a_move_trades_a_ticked_row_with_its_neighbor_in_the_list() {
        let list = list(&["ops/build", "git", "tasks"]);
        let rows = rows_for(Some(&list));
        assert_eq!(
            written(plan_rail_section_move(&rows, "git", ReorderDirection::Up).as_deref()),
            Some(vec!["git", "ops/build", "tasks"])
        );
        assert_eq!(
            written(plan_rail_section_move(&rows, "git", ReorderDirection::Down).as_deref()),
            Some(vec!["ops/build", "tasks", "git"])
        );
    }

    /// A tick appends the row: the page keeps no place for an unticked
    /// row, so the row returns at the end of the list.
    #[test]
    fn a_tick_appends_the_row_to_the_list() {
        let list = list(&["git"]);
        let rows = rows_for(Some(&list));
        assert_eq!(
            written(plan_rail_section_toggle(&rows, "ops/build", true).as_deref()),
            Some(vec!["git", "ops/build"])
        );
    }

    /// An untick of a not-loaded row removes its entry: the row is how
    /// the user drops an id nothing stands behind.
    #[test]
    fn an_untick_of_a_not_loaded_row_removes_it() {
        let list = list(&["ghost/panel", "git"]);
        let rows = rows_for(Some(&list));
        assert_eq!(
            written(plan_rail_section_toggle(&rows, "ghost/panel", false).as_deref()),
            Some(vec!["git"])
        );
    }

    /// A press asking for the row's standing state plans nothing: never
    /// a same-value write.
    #[test]
    fn a_press_asking_for_the_row_s_standing_state_plans_nothing() {
        let list = list(&["git"]);
        let rows = rows_for(Some(&list));
        assert_eq!(
            plan_rail_section_toggle(&rows, "git", true),
            None,
            "ticking a ticked row"
        );
        assert_eq!(
            plan_rail_section_toggle(&rows, "tasks", false),
            None,
            "unticking an unticked row"
        );
    }

    /// A press on a row whose section left between the render and the
    /// click plans nothing, whatever it asks.
    #[test]
    fn a_press_on_an_address_no_row_carries_plans_nothing() {
        let rows = rows_for(None);
        assert_eq!(plan_rail_section_toggle(&rows, "gone", true), None);
        assert_eq!(plan_rail_section_toggle(&rows, "gone", false), None);
        assert_eq!(
            plan_rail_section_move(&rows, "gone", ReorderDirection::Up),
            None
        );
    }

    /// An unticked row has no place in the list, so its move plans
    /// nothing.
    #[test]
    fn an_unticked_row_s_move_plans_nothing() {
        let list = list(&["git"]);
        let rows = rows_for(Some(&list));
        assert_eq!(
            plan_rail_section_move(&rows, "tasks", ReorderDirection::Up),
            None
        );
        assert_eq!(
            plan_rail_section_move(&rows, "tasks", ReorderDirection::Down),
            None
        );
    }

    /// A boundary press plans nothing: the first row has no row above
    /// it, the last none below.
    #[test]
    fn a_boundary_press_plans_nothing() {
        let rows = rows_for(None);
        assert_eq!(
            plan_rail_section_move(&rows, "tasks", ReorderDirection::Up),
            None
        );
        assert_eq!(
            plan_rail_section_move(&rows, "ops/test", ReorderDirection::Down),
            None
        );
    }

    /// Unticking the last standing row gives the empty list: the rail
    /// stands and shows no section.
    #[test]
    fn unticking_every_row_gives_the_empty_list() {
        let rows = [RailSettingRow {
            address: "tasks".to_owned(),
            label: "Tasks".to_owned(),
            ticked: true,
            loaded: true,
        }];
        assert_eq!(
            written(plan_rail_section_toggle(&rows, "tasks", false).as_deref()),
            Some(vec![])
        );
    }

    /// The disabled rule: Up and Down would write nothing on an
    /// unticked row and at the list's ends.
    #[test]
    fn up_and_down_are_disabled_on_an_unticked_row_and_at_the_ends() {
        let rows = rows_for(None);
        for (address, direction, can) in [
            ("tasks", ReorderDirection::Up, false),
            ("tasks", ReorderDirection::Down, true),
            ("git", ReorderDirection::Up, true),
            ("git", ReorderDirection::Down, true),
            ("ops/test", ReorderDirection::Up, true),
            ("ops/test", ReorderDirection::Down, false),
        ] {
            assert_eq!(
                rail_row_can_move(&rows, address, direction),
                can,
                "{address} {direction:?}"
            );
        }
        let list = list(&["git"]);
        let rows = rows_for(Some(&list));
        assert!(
            !rail_row_can_move(&rows, "tasks", ReorderDirection::Down),
            "an unticked row"
        );
    }

    /// A tick whose address already stands in the list through another
    /// row plans nothing: the rail could show nothing more, and a write
    /// would only append a repeat.
    #[test]
    fn a_tick_whose_address_already_stands_in_the_list_plans_nothing() {
        let views = [view("ops/build", "Build view")];
        let mut store = OutputChannels::default();
        store.open("ops", "build", None);
        let list = list(&["ops/build"]);
        let rows = rail_setting_rows(Some(&list), &views, store.sections());
        assert_eq!(
            rows.iter().map(|row| row.ticked).collect::<Vec<_>>(),
            [true, false],
            "the channel is listed; the view is its unticked twin"
        );
        assert_eq!(plan_rail_section_toggle(&rows, "ops/build", true), None);
    }
}

#[cfg(test)]
mod panel_tests {
    use super::*;
    use dropterm::core::lua_host::{PanelViewRow, RIGHT_RAIL};
    use dropterm::core::plugins_manifest::{Activation, DeclaredPanel, ScannedPlugin, SummonAct};

    /// A scanned plugin `id` whose display name is `name`, declaring
    /// the Panels `(id, title, act)`, and nothing else.
    fn declaring(
        id: &str,
        name: Option<&str>,
        panels: &[(&str, &str, SummonAct)],
    ) -> ScannedPlugin {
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
}
