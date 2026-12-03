// SPDX-License-Identifier: GPL-3.0-only

//! The `PopUp` executor (windows-surface's shared core, lifted from
//! the macos-surface executor): turns each surface
//! intent into GPUI window actions against a `WindowKind::PopUp`
//! panel — the `NSPanel` with `NonactivatingPanel` styling the pinned
//! mac backend builds for that kind (`NSPopUpWindowLevel`,
//! `CanJoinAllSpaces | FullScreenAuxiliary`: the over-fullscreen and
//! across-Spaces mechanisms, gpui-pre-macos 0.3.12 `window.rs:1043,
//! 1255-1261`).
//!
//! The reconcile rule the spec ruled: `Window::resize` is
//! `setContentSize:` (bottom-left origin fixed, no move API at this
//! pin), so a height-only change rides an in-place resize and any
//! move of what creation fixed — edge, alignment, width, output —
//! recreates at the newly mapped bounds, the house-proven path.
//! Placement maps through [`geometry::popup_bounds`] against the
//! display's *usable* area (`visibleFrame`: menu bar and dock
//! excluded — the platform reports it directly, so no inset is
//! guessed). [`Action`] is inspectable like the layer-shell
//! executor's, so the whole translation is headless-pinnable.
//!
//! The focus path is the shell's shared one, verified rather than
//! re-wired (macos-surface ms-4): the Render-time activation poll
//! reads `Window::is_window_active`, whose mac value the backend
//! computes from `isKeyWindow` (gpui-pre-macos `window.rs:1849,
//! 3221`) — the correct key status for a `NonactivatingPanel`, which
//! takes the keyboard without activating the app — and the
//! LOST-after-GAINED funnel (`activation_loss_queues`,
//! `decide_focus_loss`) is target-independent core+shell code that
//! compiles unchanged. Keyboard lands on show through the open-time
//! grant: `WindowOptions::focus` makes the open `makeKeyAndOrderFront`
//! (gpui-pre-macos `window.rs:1315-1319`), and both configured
//! keyboard modes ride it identically — mac has no exclusive-grab
//! knob, so `Exclusive` and `OnDemand` differ in nothing here, and a
//! `Hold` change is honestly nothing (pinned in the tests below).

use std::collections::HashMap;
use std::fmt;

use gpui::{
    AnyWindowHandle, Bounds, DisplayId, Size, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, point, px,
};

use dropterm::core::config::{KeyboardMode, Layer};
// The anchored edge is the mac rule's word (windows-surface task 8):
// the Windows rule answers bounds without reading it, so the import
// follows the rule's gate.
#[cfg(not(target_os = "windows"))]
use dropterm::core::config::Edge;
use dropterm::core::geometry::{self, Geometry, UsableArea};
use dropterm::core::intent::{
    ExclusiveZone, ShapeHeight, SurfaceExecutor, SurfaceHandle, SurfaceIntent,
};
use dropterm::core::surface_lifecycle::DragMode;

// The reconcile rule is per-system (windows-surface task 8): on
// Windows every shape is one in-place move-and-size
// ([`super::windows::reconcile`]); the mac rule below —
// `setContentSize:` fixing the bottom-left corner, so a moved anchor
// can only recreate — stands on the other systems, its seven tests
// beside it. The shared call site names `reconcile` once.
#[cfg(target_os = "windows")]
use super::windows::reconcile;

/// One window-system action the `PopUp` executor derives from an
/// intent: the mac twin of the layer-shell executor's list, the same
/// inspectable role. The shell applies these against live windows;
/// deriving them is pure, so the tests pin the translation
/// headlessly.
#[derive(Debug)]
pub(crate) enum Action {
    /// Open the shaped `PopUp` panel under a handle that never opened
    /// one: the show's direct open (there is no measuring pass on
    /// mac — the shell seeds the retained output at boot).
    OpenShaped {
        handle: SurfaceHandle,
        options: WindowOptions,
    },
    /// Destroy the handle's live window and open a fresh one with
    /// `options`: the recreate path for every edit that moves what
    /// creation fixed (edge, alignment, width, output) — the only
    /// way a window moves at this pin, there being no public move
    /// API.
    SwapWindow {
        handle: SurfaceHandle,
        options: WindowOptions,
        reason: SwapReason,
    },
    /// Resize the handle's window in place: the 80 ms drag cadence
    /// and every height-only edit. Both axes carry concrete pixels —
    /// mac has no compositor-fill convention, fill is the usable
    /// width.
    Resize {
        handle: SurfaceHandle,
        width: u32,
        height: u32,
    },
    /// Move and size the handle's window in place, both at once: the
    /// Windows rule's answer to every shape (windows-surface task 8,
    /// P51 and W19) — `SetWindowPos` carries the move and the size in
    /// one call, so no edit needs the recreate a mac move would. The
    /// bounds are logical pixels at the newly mapped bounds.
    SetBounds {
        handle: SurfaceHandle,
        origin: (i32, i32),
        size: (u32, u32),
    },
    /// Destroy the handle's window now (hide completions, teardown).
    Remove { handle: SurfaceHandle },
    /// Route keyboard into the terminal input — the layer-shell
    /// twin; the input itself is the shell's apply.
    FocusTerminal { handle: SurfaceHandle },
    /// Open the About card: the layer-shell vocabulary's own variant,
    /// here so the Windows drain can queue it. No surface handle: the
    /// card is shell state, mounted by the render, and the executor
    /// never tracks it.
    OpenAbout,
}

/// Why an [`Action::SwapWindow`] recreates the window.
#[derive(Debug)]
pub(crate) enum SwapReason {
    /// A show over a handle whose window is somehow already live
    /// (the decision layer's states make it unreachable; the arm
    /// stays total).
    Reshow,
    /// An edit that moved what creation fixed: edge, alignment,
    /// width, or output.
    AnchorEdit,
}

impl fmt::Display for SwapReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Reshow => "reshow",
            Self::AnchorEdit => "anchor-edit",
        };
        f.write_str(name)
    }
}

/// One display the executor may anchor to: the platform id
/// [`WindowOptions::display_id`] takes, plus the usable area the
/// bounds mapper anchors inside (`visibleFrame` on mac — menu bar
/// and dock excluded, `PlatformDisplay::visible_bounds`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DisplayArea {
    pub id: DisplayId,
    pub usable: UsableArea,
}

/// The seeded display list from the platform — the shell's one boot
/// read: each display's id and its *usable* area
/// ([`PlatformDisplay::visible_bounds`], the menu-bar/dock-excluded
/// rect; the module's first implementation fact, evidence in the
/// geometry mapper's docs). Primary first is the platform's own
/// order; the executor's selection keeps it as the fallback.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "display px are non-negative and fit i32/u32 by any display standard"
)]
pub(crate) fn display_areas(cx: &gpui::App) -> Vec<DisplayArea> {
    cx.displays()
        .iter()
        .map(|display| {
            let usable = display.visible_bounds();
            DisplayArea {
                id: display.id(),
                usable: UsableArea {
                    origin: (
                        usable.origin.x.as_f32().round() as i32,
                        usable.origin.y.as_f32().round() as i32,
                    ),
                    size: (
                        usable.size.width.as_f32().round() as u32,
                        usable.size.height.as_f32().round() as u32,
                    ),
                },
            }
        })
        .collect()
}

/// The display an intent's retained output names: the first whose
/// usable area matches its size, else the first display. The shell
/// seeds the list primary-first at boot, so the fallback is the
/// primary. `pub(crate)`: the Windows rule (windows-surface task 8,
/// another file) reconciles through it.
pub(crate) fn display_for(displays: &[DisplayArea], output: (u32, u32)) -> DisplayArea {
    displays
        .iter()
        .find(|display| display.usable.size == output)
        .copied()
        .unwrap_or_else(|| {
            displays
                .first()
                .copied()
                .expect("the platform reports at least the primary display")
        })
}

/// The height in pixels a shape language resolves to against a
/// display's usable height: percent quantized, live drag pixels
/// as-is — the layer-shell `sized` twin. `pub(crate)`: the Windows
/// rule (windows-surface task 8, another file) maps through it.
#[expect(
    clippy::cast_precision_loss,
    reason = "display px are < 2^24, exact in f32"
)]
pub(crate) fn height_px(geometry: Geometry, usable_h: u32, height: ShapeHeight) -> u32 {
    match height {
        ShapeHeight::Percent => geometry::surface_height(usable_h as f32, geometry.height_percent),
        ShapeHeight::Pixels(px) => px,
    }
}

/// The shaped panel's options: the mapped bounds on the display, the
/// `PopUp` kind (the `NSPanel` class the backend builds for it), the
/// open-time focus flag — `makeKeyAndOrderFront`, which a
/// `NonactivatingPanel` takes as keyboard-without-activation: the
/// map-time grant — and nothing user-movable: the drawer moves only
/// through its own grab-bar intents.
#[expect(
    clippy::cast_precision_loss,
    reason = "px of a <= 2^24 display share: exact in f32"
)]
pub(crate) fn popup_options(
    geometry: Geometry,
    display: DisplayArea,
    height: ShapeHeight,
) -> WindowOptions {
    let bounds = geometry::popup_bounds(
        geometry,
        display.usable,
        height_px(geometry, display.usable.size.1, height),
    );
    WindowOptions {
        titlebar: None,
        focus: true,
        is_movable: false,
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(bounds.origin.0 as f32), px(bounds.origin.1 as f32)),
            size: Size::new(px(bounds.size.0 as f32), px(bounds.size.1 as f32)),
        })),
        display_id: Some(display.id),
        app_id: Some(dropterm::core::APP_ID.to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::PopUp,
        // The layer-shell twin's unarm: the slide's smoothest frames
        // belong to a surface the default pacer would throttle.
        inactive_frame_interval: None,
        ..Default::default()
    }
}

/// Everything a live window was created with (and the display it
/// anchors to): the record the reconcile reads and the recreate
/// paths rebuild from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Creation {
    pub geometry: Geometry,
    pub output: (u32, u32),
    /// The height in pixels the window last carried — the recreate
    /// paths' size floor.
    pub height_px: u32,
    pub display: DisplayArea,
}

/// The creation-fixed basis a shape intent reconciles against: the
/// anchored edge plus the derived x-origin and width — everything
/// the mapper fixes besides height. At full width every alignment
/// derives the same x, so the alignment is moot there exactly as on
/// the layer-shell side. `setContentSize:` keeps the bottom-left
/// origin and no public move API exists at this pin, so a moved x
/// (or edge, or display) can only ride a recreate; which height
/// changes may ride the resize is the anchor ruling [`reconcile`]
/// carries (bottom edge only).
#[cfg(not(target_os = "windows"))]
fn anchoring_basis(geometry: Geometry, display: DisplayArea) -> (Edge, i32, u32) {
    let bounds = geometry::popup_bounds(geometry, display.usable, 1);
    (geometry.edge, bounds.origin.0, bounds.size.0)
}

/// The reconciled plan for a shape intent against the live surface's
/// recorded creation: the layer-shell `reconcile` twin, pure so the
/// choice is unit-tested.
pub(crate) enum ShapePlan {
    ResizeInPlace {
        width: u32,
        height: u32,
    },
    /// The Windows rule's plan: land the shape at the newly mapped
    /// bounds with one in-place move-and-size (windows-surface
    /// task 8).
    SetBounds {
        origin: (i32, i32),
        size: (u32, u32),
    },
    // Boxed: `WindowOptions` dwarfs the resize arm, and the plan is
    // constructed once per shape intent, never in a hot loop.
    Recreate(Box<WindowOptions>),
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn reconcile(
    live: &Creation,
    geometry: Geometry,
    output: (u32, u32),
    height: ShapeHeight,
    displays: &[DisplayArea],
) -> ShapePlan {
    let display = display_for(displays, output);
    let basis_equal = display.id == live.display.id
        && anchoring_basis(live.geometry, live.display) == anchoring_basis(geometry, display);
    let (_, usable_h) = display.usable.size;
    let height = height_px(geometry, usable_h, height);
    // The anchor ruling (ms-5, the open question's preference order
    // resolved): `setContentSize:` keeps the bottom-left corner, so
    // an in-place height change grows upward — exactly right at the
    // bottom edge, and exactly wrong at the top, where the surface
    // must stand at the usable top while its bottom extends. A
    // height change rides the resize at the bottom edge (or not at
    // all — an unchanged height moves nothing, the moot-at-fill
    // alignment flip's case); a top-anchored height change recreates
    // at the anchored bounds.
    let height_can_ride = geometry.edge == Edge::Bottom || height == live.height_px;
    if basis_equal && height_can_ride {
        ShapePlan::ResizeInPlace {
            width: geometry::popup_bounds(geometry, display.usable, height)
                .size
                .0,
            height,
        }
    } else {
        // The recreate lands the already-resolved height exactly — no
        // re-resolution through the percent language.
        ShapePlan::Recreate(Box::new(popup_options(
            geometry,
            display,
            ShapeHeight::Pixels(height),
        )))
    }
}

/// One live surface: the handle's window — `None` between the
/// show's record and its open's adoption (the same apply pass) —
/// and what it was created with. The layer-shell twin.
#[derive(Debug, Clone, Copy)]
struct LiveWindow {
    window: Option<AnyWindowHandle>,
    creation: Option<Creation>,
}

/// The `PopUp` executor (see the module docs): maps surface handles to
/// GPUI window handles — adopted when the shell applies an open —
/// and translates each intent into ordered [`Action`]s against the
/// displays it was seeded with. Display selection and bounds mapping
/// are pure over that seed, so the whole translation runs headless.
#[derive(Debug)]
pub(crate) struct PopUpExecutor {
    displays: Vec<DisplayArea>,
    live: HashMap<SurfaceHandle, LiveWindow>,
}

impl PopUpExecutor {
    /// How this backend's surface takes a drag, the per-system rule
    /// (W19): on mac, release-only — macos-surface ms-5's ruling, the
    /// degraded drag (the mac [`reconcile`] recreates on a
    /// top-anchored height change, and a recreate destroys the window
    /// that took the press — the release with it — so nothing may
    /// apply between the press and the release; the bottom edge's
    /// in-place resize rides the same mode). From windows-surface
    /// task 8 the Windows rule answers every shape with one in-place
    /// move-and-size, so Windows drags live, like the layer shell.
    /// The shell hands whichever it compiled to the machine at
    /// construction, and the machine keeps the drag to it.
    #[cfg(target_os = "macos")]
    pub(crate) const DRAG_MODE: DragMode = DragMode::ReleaseOnly;
    #[cfg(not(target_os = "macos"))]
    pub(crate) const DRAG_MODE: DragMode = DragMode::Live;

    /// The executor for a seeded display list, primary first (the
    /// shell's boot read of `cx.displays()`; the retained output the
    /// decision layer keeps is the same read's usable sizes).
    pub(crate) fn new(displays: Vec<DisplayArea>) -> Self {
        Self {
            displays,
            live: HashMap::new(),
        }
    }

    /// Replaces the seeded display list (windows-surface task 9, the
    /// lifted core's one new line): the show-from-hidden aim re-reads
    /// the list fresh and seeds it here, so `display_for` picks the
    /// display the cursor is on; `observe_displays` feeds the same
    /// line when the list moves while shown.
    pub(crate) fn set_displays(&mut self, displays: Vec<DisplayArea>) {
        self.displays = displays;
    }

    /// Registers the window an open action created under its handle —
    /// the apply half of [`Action::OpenShaped`] and
    /// [`Action::SwapWindow`]; a swap re-registers the successor
    /// window under the same handle. The layer-shell twin.
    pub(crate) fn adopt(&mut self, handle: SurfaceHandle, window: AnyWindowHandle) {
        match self.live.get_mut(&handle) {
            Some(live) => live.window = Some(window),
            None => {
                self.live.insert(
                    handle,
                    LiveWindow {
                        window: Some(window),
                        creation: None,
                    },
                );
            }
        }
    }

    /// The window a handle commands; loud on a miss for the same
    /// reason as the layer-shell twin — an intent always names a
    /// live, windowed surface.
    pub(crate) fn window_of(&self, handle: SurfaceHandle) -> AnyWindowHandle {
        self.live
            .get(&handle)
            .expect("an intent names a live surface")
            .window
            .expect("an intent names a windowed surface")
    }

    /// Retires a handle: the apply half of [`Action::Remove`], after
    /// the window is gone. The layer-shell twin.
    pub(crate) fn retire(&mut self, handle: SurfaceHandle) {
        self.live.remove(&handle);
    }

    /// The creation a handle's window was shaped by; loud on a miss
    /// for the same reason as [`Self::window_of`].
    pub(crate) fn creation_of(&self, handle: SurfaceHandle) -> Creation {
        self.live
            .get(&handle)
            .and_then(|live| live.creation)
            .expect("an intent names a live surface")
    }

    /// Records (or updates) a handle's creation — the successor's
    /// record lands at derivation, so a later intent reconciles
    /// against what is being applied, never a stale window. The
    /// layer-shell twin.
    fn record(&mut self, handle: SurfaceHandle, creation: Creation) {
        match self.live.get_mut(&handle) {
            Some(live) => live.creation = Some(creation),
            None => {
                self.live.insert(
                    handle,
                    LiveWindow {
                        window: None,
                        creation: Some(creation),
                    },
                );
            }
        }
    }

    /// The show's derivation: the successor's recorded creation, and
    /// the window action the handle's liveness picks. `layer`,
    /// `keyboard`, and `zone` carry no mac translation: the `PopUp`
    /// panel class fixes the level (`NSPopUpWindowLevel` over
    /// fullscreen), the open-time focus flag is the keyboard grant,
    /// and there is no exclusive zone to place — the intent arms stay
    /// total (and silent) like the plain-window strategy's.
    fn execute_show(
        &mut self,
        handle: SurfaceHandle,
        geometry: Geometry,
        output: (u32, u32),
        _layer: Layer,
        _keyboard: KeyboardMode,
        _zone: ExclusiveZone,
    ) -> Vec<Action> {
        let display = display_for(&self.displays, output);
        let height = height_px(geometry, display.usable.size.1, ShapeHeight::Percent);
        self.record(
            handle,
            Creation {
                geometry,
                output,
                height_px: height,
                display,
            },
        );
        let options = popup_options(geometry, display, ShapeHeight::Percent);
        if self
            .live
            .get(&handle)
            .is_some_and(|live| live.window.is_some())
        {
            // A show over a live window is unreachable through the
            // decision layer's states; the arm stays total.
            vec![Action::SwapWindow {
                handle,
                options,
                reason: SwapReason::Reshow,
            }]
        } else {
            vec![Action::OpenShaped { handle, options }]
        }
    }

    /// The shape's derivation: the reconcile split decides resize vs
    /// recreate, and the successor's record lands either way. The
    /// layer-shell twin.
    fn execute_shape(
        &mut self,
        handle: SurfaceHandle,
        geometry: Geometry,
        output: (u32, u32),
        height: ShapeHeight,
    ) -> Vec<Action> {
        let creation = self.creation_of(handle);
        match reconcile(&creation, geometry, output, height, &self.displays) {
            ShapePlan::ResizeInPlace { width, height } => {
                let display = display_for(&self.displays, output);
                let mut succeeded = creation;
                succeeded.geometry = geometry;
                succeeded.output = output;
                succeeded.height_px = height;
                succeeded.display = display;
                self.record(handle, succeeded);
                vec![Action::Resize {
                    handle,
                    width,
                    height,
                }]
            }
            ShapePlan::SetBounds { origin, size } => {
                let display = display_for(&self.displays, output);
                let mut succeeded = creation;
                succeeded.geometry = geometry;
                succeeded.output = output;
                succeeded.height_px = height_px(geometry, display.usable.size.1, height);
                succeeded.display = display;
                self.record(handle, succeeded);
                vec![Action::SetBounds {
                    handle,
                    origin,
                    size,
                }]
            }
            ShapePlan::Recreate(options) => {
                let display = display_for(&self.displays, output);
                let (_, usable_h) = display.usable.size;
                let height_px = height_px(geometry, usable_h, height);
                let mut succeeded = creation;
                succeeded.geometry = geometry;
                succeeded.output = output;
                succeeded.height_px = height_px;
                succeeded.display = display;
                self.record(handle, succeeded);
                vec![Action::SwapWindow {
                    handle,
                    options: *options,
                    reason: SwapReason::AnchorEdit,
                }]
            }
        }
    }
}

impl SurfaceExecutor for PopUpExecutor {
    type Effect = Vec<Action>;

    fn execute(&mut self, intent: SurfaceIntent) -> Vec<Action> {
        match intent {
            SurfaceIntent::Show {
                handle,
                geometry,
                output,
                layer,
                keyboard,
                zone,
            } => self.execute_show(handle, geometry, output, layer, keyboard, zone),
            SurfaceIntent::Shape {
                handle,
                geometry,
                output,
                height,
            } => self.execute_shape(handle, geometry, output, height),
            // Three intents translate to nothing. `Measure`: the show
            // is measure-free (the spec's ruling) — the shell seeds
            // the machine's retained output from `cx.displays()` at
            // boot, so no measuring window ever opens, the
            // plain-window strategy's arm. `Hold`: a panel's keyboard
            // semantics ride its class — no runtime hold API at this
            // pin. `Rezone`: mac has no exclusive zone to place. The
            // focus path's verification is macos-surface ms-4.
            SurfaceIntent::Measure { .. }
            | SurfaceIntent::Hold { .. }
            | SurfaceIntent::Rezone { .. } => Vec::new(),
            SurfaceIntent::Focus { handle } => vec![Action::FocusTerminal { handle }],
            SurfaceIntent::Destroy { handle } => {
                // Liveness asserted here (a decision bug is loud);
                // retirement itself is apply-time — the applier still
                // needs the window to remove it.
                let _ = self.window_of(handle);
                vec![Action::Remove { handle }]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dropterm::core::config::{Edge, HAlign, KeyboardMode, Layer};
    use dropterm::core::intent::{ExclusiveZone, KeyboardHold};

    /// A headless window identity, the layer-shell tests' trick.
    fn fake_window(id: u64) -> AnyWindowHandle {
        struct ProbeView;
        impl gpui::Render for ProbeView {
            fn render(
                &mut self,
                _window: &mut gpui::Window,
                _cx: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                gpui::div()
            }
        }
        gpui::WindowHandle::<ProbeView>::new(gpui::WindowId::from(id)).into()
    }

    /// Two displays: the built-in 1512×982 (primary) and an external
    /// 1920×1080.
    fn builtin() -> DisplayArea {
        DisplayArea {
            id: DisplayId::new(1),
            usable: UsableArea {
                origin: (0, 0),
                size: (1512, 982),
            },
        }
    }

    fn external() -> DisplayArea {
        DisplayArea {
            id: DisplayId::new(2),
            usable: UsableArea {
                origin: (0, 0),
                size: (1920, 1080),
            },
        }
    }

    fn exec() -> PopUpExecutor {
        PopUpExecutor::new(vec![builtin(), external()])
    }

    /// The default-ish geometry: Top edge, full width, centered, 40%.
    fn plain_geometry() -> Geometry {
        Geometry {
            edge: Edge::Top,
            height_percent: 40,
            width_percent: 100,
            h_align: HAlign::Center,
        }
    }

    fn show(handle: SurfaceHandle, geometry: Geometry, output: (u32, u32)) -> SurfaceIntent {
        SurfaceIntent::Show {
            handle,
            geometry,
            output,
            layer: Layer::Overlay,
            keyboard: KeyboardMode::Exclusive,
            zone: ExclusiveZone::CoversReserved,
        }
    }

    #[test]
    fn show_opens_a_popup_at_the_mapped_bounds() {
        // The spec's fixture row through the executor: 1512×982
        // usable, Top, 100%, Center, 40% — one open of a `PopUp` panel
        // at (0,0) 1512×393 on the matching display, with the
        // open-time focus flag set (makeKeyAndOrderFront on a
        // NonactivatingPanel: keyboard without app activation — the
        // map-time grant).
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        let actions = exec.execute(show(handle, plain_geometry(), (1512, 982)));
        let [Action::OpenShaped { handle: h, options }] = actions.as_slice() else {
            panic!("the show opens shaped: {actions:?}");
        };
        assert_eq!(*h, handle);
        assert!(matches!(options.kind, WindowKind::PopUp));
        assert_eq!(options.display_id, Some(DisplayId::new(1)));
        assert!(options.focus, "the open asks for the keyboard");
        let Some(WindowBounds::Windowed(bounds)) = options.window_bounds else {
            panic!("the popup carries windowed bounds");
        };
        assert_eq!(bounds.origin, point(px(0.), px(0.)));
        assert_eq!(bounds.size, Size::new(px(1512.), px(393.)));
        // The creation record precedes the window; adoption re-points.
        assert_eq!(exec.creation_of(handle).geometry, plain_geometry());
        exec.adopt(handle, fake_window(1));
        assert_eq!(exec.window_of(handle), fake_window(1));
    }

    #[test]
    fn both_keyboard_modes_ride_the_same_open_time_grant() {
        // ms-4's pin: mac has no exclusive-grab knob — the NonactivatingPanel
        // plus the open-time makeKey grant is the whole keyboard story — so
        // `Exclusive` and `OnDemand` derive identical options (the focus
        // flag set, nothing else keyboard-shaped to differ). The distinction
        // stays meaningful on the wayland side only; a Hold change is
        // honestly nothing (the no-op test below).
        let mut exclusive = show(SurfaceHandle::next(), plain_geometry(), (1512, 982));
        let mut on_demand = exclusive;
        if let (
            SurfaceIntent::Show {
                keyboard: keyboard_exclusive,
                ..
            },
            SurfaceIntent::Show {
                keyboard: keyboard_on_demand,
                ..
            },
        ) = (&mut exclusive, &mut on_demand)
        {
            *keyboard_exclusive = KeyboardMode::Exclusive;
            *keyboard_on_demand = KeyboardMode::OnDemand;
        }
        let exclusive_actions = exec().execute(exclusive);
        let [
            Action::OpenShaped {
                options: exclusive_options,
                ..
            },
        ] = exclusive_actions.as_slice()
        else {
            panic!("the exclusive show opens shaped");
        };
        let on_demand_actions = exec().execute(on_demand);
        let [
            Action::OpenShaped {
                options: on_demand_options,
                ..
            },
        ] = on_demand_actions.as_slice()
        else {
            panic!("the on-demand show opens shaped");
        };
        assert!(exclusive_options.focus);
        assert_eq!(on_demand_options.focus, exclusive_options.focus);
    }

    #[test]
    fn show_picks_the_display_matching_the_retained_output() {
        // The intent's output names the retained size; the display
        // whose usable area matches it is the one the drawer opens
        // on, falling back to the first when nothing matches.
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        let actions = exec.execute(show(handle, plain_geometry(), (1920, 1080)));
        let [Action::OpenShaped { options, .. }] = actions.as_slice() else {
            panic!("the show opens shaped");
        };
        assert_eq!(options.display_id, Some(DisplayId::new(2)));
        let handle = SurfaceHandle::next();
        let actions = exec.execute(show(handle, plain_geometry(), (800, 600)));
        let [Action::OpenShaped { options, .. }] = actions.as_slice() else {
            panic!("the show opens shaped");
        };
        assert_eq!(
            options.display_id,
            Some(DisplayId::new(1)),
            "an unmatched output falls back to the first display"
        );
    }

    #[test]
    fn measure_translates_to_nothing() {
        // No measuring window on mac (the spec's measure-free show):
        // the shell seeds the machine's retained output from
        // `cx.displays()` at boot, so the measuring pass never runs —
        // the plain-window strategy's twin, its arm total and silent.
        let actions = exec().execute(SurfaceIntent::Measure {
            handle: SurfaceHandle::next(),
            keyboard: KeyboardMode::Exclusive,
        });
        assert!(actions.is_empty());
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_top_edge_height_edit_recreates_at_the_anchored_top() {
        // ms-5's anchor ruling: `setContentSize:` fixes the
        // bottom-left corner, so a top-anchored surface's height
        // change would walk its top edge off the usable top (grow
        // upward, past the anchor) — only a recreate lands the new
        // height with the top standing. 40% -> 60% of 982 is 589,
        // origin unmoved at the top.
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        exec.execute(show(handle, plain_geometry(), (1512, 982)));
        exec.adopt(handle, fake_window(2));
        let mut edited = plain_geometry();
        edited.height_percent = 60;
        let actions = exec.execute(SurfaceIntent::Shape {
            handle,
            geometry: edited,
            output: (1512, 982),
            height: dropterm::core::intent::ShapeHeight::Percent,
        });
        let [
            Action::SwapWindow {
                options, reason, ..
            },
        ] = actions.as_slice()
        else {
            panic!("a top-edge height edit recreates: {actions:?}");
        };
        assert!(matches!(reason, SwapReason::AnchorEdit));
        let Some(WindowBounds::Windowed(bounds)) = options.window_bounds else {
            panic!("the swap carries windowed bounds");
        };
        assert_eq!(bounds.origin, point(px(0.), px(0.)), "the top stands");
        assert_eq!(bounds.size, Size::new(px(1512.), px(589.)));
        assert_eq!(exec.creation_of(handle).height_px, 589);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_bottom_edge_height_edit_resizes_in_place() {
        // The anchor ruling's other half: `setContentSize:` fixing
        // the bottom-left corner is exactly the bottom-anchored grow
        // direction — the one edge whose height changes ride the
        // resize. Width stays concrete (no compositor-fill
        // convention on mac).
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        let mut bottom = plain_geometry();
        bottom.edge = Edge::Bottom;
        exec.execute(show(handle, bottom, (1512, 982)));
        exec.adopt(handle, fake_window(3));
        let mut edited = bottom;
        edited.height_percent = 60;
        let actions = exec.execute(SurfaceIntent::Shape {
            handle,
            geometry: edited,
            output: (1512, 982),
            height: dropterm::core::intent::ShapeHeight::Percent,
        });
        let [
            Action::Resize {
                handle: h,
                width,
                height,
            },
        ] = actions.as_slice()
        else {
            panic!("a bottom-edge height edit resizes in place: {actions:?}");
        };
        assert_eq!(*h, handle);
        assert_eq!((*width, *height), (1512, 589));
        assert_eq!(exec.creation_of(handle).height_px, 589);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn drag_pixels_split_by_edge_like_the_percent_edits() {
        // The drag language lands on the same edge split: live pixels
        // at the bottom edge grow upward through the resize, and at
        // the top edge they recreate like the percent edit above —
        // which is why the mac drag applies at release (one swap per
        // drag, the ruled degraded drag).
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        let mut bottom = plain_geometry();
        bottom.edge = Edge::Bottom;
        exec.execute(show(handle, bottom, (1512, 982)));
        exec.adopt(handle, fake_window(4));
        let actions = exec.execute(SurfaceIntent::Shape {
            handle,
            geometry: bottom,
            output: (1512, 982),
            height: dropterm::core::intent::ShapeHeight::Pixels(500),
        });
        let [Action::Resize { width, height, .. }] = actions.as_slice() else {
            panic!("a bottom-edge drag resize resizes in place: {actions:?}");
        };
        assert_eq!((*width, *height), (1512, 500));

        let handle = SurfaceHandle::next();
        exec.execute(show(handle, plain_geometry(), (1512, 982)));
        exec.adopt(handle, fake_window(5));
        let actions = exec.execute(SurfaceIntent::Shape {
            handle,
            geometry: plain_geometry(),
            output: (1512, 982),
            height: dropterm::core::intent::ShapeHeight::Pixels(500),
        });
        assert!(
            matches!(actions.as_slice(), [Action::SwapWindow { .. }]),
            "a top-edge drag recreates: {actions:?}"
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn an_edge_edit_recreates_at_the_newly_mapped_bounds() {
        // Top -> Bottom moves what creation fixed (the anchored
        // edge): the recreate path, one swap whose options carry the
        // bottom-anchored bounds.
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        exec.execute(show(handle, plain_geometry(), (1512, 982)));
        exec.adopt(handle, fake_window(4));
        let mut edited = plain_geometry();
        edited.edge = Edge::Bottom;
        let actions = exec.execute(SurfaceIntent::Shape {
            handle,
            geometry: edited,
            output: (1512, 982),
            height: dropterm::core::intent::ShapeHeight::Percent,
        });
        let [
            Action::SwapWindow {
                handle: h,
                options,
                reason,
            },
        ] = actions.as_slice()
        else {
            panic!("an edge edit recreates: {actions:?}");
        };
        assert_eq!(*h, handle);
        assert!(matches!(reason, SwapReason::AnchorEdit));
        let Some(WindowBounds::Windowed(bounds)) = options.window_bounds else {
            panic!("the swap carries windowed bounds");
        };
        assert_eq!(bounds.origin, point(px(0.), px(589.)));
        assert_eq!(bounds.size, Size::new(px(1512.), px(393.)));
        assert_eq!(exec.creation_of(handle).geometry.edge, Edge::Bottom);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_width_edit_recreates() {
        // Width is creation-fixed on mac (the spec's list): a
        // narrower width moves the x the mapper derives — recreate,
        // never a resize that would need the absent move API.
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        exec.execute(show(handle, plain_geometry(), (1512, 982)));
        exec.adopt(handle, fake_window(5));
        let mut edited = plain_geometry();
        edited.width_percent = 80;
        edited.h_align = HAlign::Left;
        let actions = exec.execute(SurfaceIntent::Shape {
            handle,
            geometry: edited,
            output: (1512, 982),
            height: dropterm::core::intent::ShapeHeight::Percent,
        });
        assert!(matches!(
            actions.as_slice(),
            [Action::SwapWindow {
                reason: SwapReason::AnchorEdit,
                ..
            }]
        ));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn an_alignment_edit_recreates_only_at_a_narrow_width() {
        // Center -> Left at 60% moves the mapper's x: recreate. At
        // full width the alignment is moot (fill spans the usable
        // width whatever it says): the basis is unmoved, so the edit
        // rides a resize — the layer-shell semantics, kept.
        let mut exec = exec();
        let mut narrow = plain_geometry();
        narrow.width_percent = 60;
        let handle = SurfaceHandle::next();
        exec.execute(show(handle, narrow, (1512, 982)));
        exec.adopt(handle, fake_window(6));
        let mut left = narrow;
        left.h_align = HAlign::Left;
        let actions = exec.execute(SurfaceIntent::Shape {
            handle,
            geometry: left,
            output: (1512, 982),
            height: dropterm::core::intent::ShapeHeight::Percent,
        });
        assert!(
            matches!(actions.as_slice(), [Action::SwapWindow { .. }]),
            "a narrow alignment edit recreates: {actions:?}"
        );

        let handle = SurfaceHandle::next();
        exec.execute(show(handle, plain_geometry(), (1512, 982)));
        exec.adopt(handle, fake_window(7));
        let mut aligned = plain_geometry();
        aligned.h_align = HAlign::Left;
        let actions = exec.execute(SurfaceIntent::Shape {
            handle,
            geometry: aligned,
            output: (1512, 982),
            height: dropterm::core::intent::ShapeHeight::Percent,
        });
        assert!(
            matches!(actions.as_slice(), [Action::Resize { .. }]),
            "a full-width alignment flip resizes: {actions:?}"
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn an_output_switch_recreates_on_the_new_display() {
        // Same geometry on the external output: the display id moves,
        // and only a recreate can carry the window there.
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        exec.execute(show(handle, plain_geometry(), (1512, 982)));
        exec.adopt(handle, fake_window(8));
        let actions = exec.execute(SurfaceIntent::Shape {
            handle,
            geometry: plain_geometry(),
            output: (1920, 1080),
            height: dropterm::core::intent::ShapeHeight::Percent,
        });
        let [Action::SwapWindow { options, .. }] = actions.as_slice() else {
            panic!("an output switch recreates: {actions:?}");
        };
        assert_eq!(options.display_id, Some(DisplayId::new(2)));
    }

    #[test]
    fn destroy_derives_the_remove_and_retirement_is_apply_time() {
        // The layer-shell twin: liveness asserted at derivation, the
        // remove derived, retirement only after the applier removed
        // the window; a later intent naming the retired handle is
        // loud.
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        exec.execute(show(handle, plain_geometry(), (1512, 982)));
        exec.adopt(handle, fake_window(9));
        let actions = exec.execute(SurfaceIntent::Destroy { handle });
        assert!(matches!(
            actions.as_slice(),
            [Action::Remove { handle: h }] if *h == handle
        ));
        assert_eq!(exec.window_of(handle), fake_window(9));
        exec.retire(handle);
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { exec.window_of(handle) }))
                .is_err()
        );
    }

    #[test]
    fn focus_yields_the_terminal_input_action() {
        // The layer-shell twin: the intent's presence is structural;
        // the terminal input it routes to is the shell's apply.
        let actions = exec().execute(SurfaceIntent::Focus {
            handle: SurfaceHandle::next(),
        });
        assert!(matches!(actions.as_slice(), [Action::FocusTerminal { .. }]));
    }

    #[test]
    fn hold_and_rezone_are_no_ops() {
        // A NonactivatingPanel's keyboard semantics ride the panel
        // class (there is no runtime hold API at this pin), and mac
        // has no exclusive zone to place — both intents translate to
        // nothing, the plain-window strategy's twin. The focus path's
        // verification is macos-surface ms-4.
        let mut exec = exec();
        let handle = SurfaceHandle::next();
        exec.execute(show(handle, plain_geometry(), (1512, 982)));
        exec.adopt(handle, fake_window(10));
        assert!(
            exec.execute(SurfaceIntent::Hold {
                handle,
                keyboard: KeyboardHold::OnDemand,
            })
            .is_empty()
        );
        assert!(
            exec.execute(SurfaceIntent::Rezone {
                handle,
                zone: ExclusiveZone::InsideReserved,
            })
            .is_empty()
        );
    }
}
