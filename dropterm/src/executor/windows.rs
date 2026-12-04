// SPDX-License-Identifier: GPL-3.0-only

//! The Windows reconcile rule (windows-surface task 8, P51 and W19):
//! every shape is one in-place move-and-size. `SetWindowPos` carries
//! the move and the size in one call, so nothing a shape edit changes
//! — edge, alignment, width, output, height, either edge — needs the
//! recreate a mac move does: [`reconcile`] answers
//! [`ShapePlan::SetBounds`] at the newly mapped bounds for every
//! intent, and the shell's `SetBounds` arm lands them in place.
//! Placement maps through [`geometry::popup_bounds`] against the
//! display's *usable* area — the work area, the taskbar excluded
//! (P53's promise needs no setting read).

use dropterm::core::geometry::{self, Geometry};
use dropterm::core::intent::ShapeHeight;
use gpui::{Bounds, Pixels};

use super::popup::{Creation, DisplayArea, ShapePlan, display_for, height_px};

/// The Windows reconcile rule: the mac rule's twin signature, a total
/// answer. The live creation belongs to the signature's contract (the
/// pick site in `popup` is shared with the mac rule) and is consulted
/// by nothing: every shape lands at the newly mapped bounds, and
/// nothing recreates.
pub(crate) fn reconcile(
    _live: &Creation,
    geometry: Geometry,
    output: (u32, u32),
    height: ShapeHeight,
    displays: &[DisplayArea],
) -> ShapePlan {
    let display = display_for(displays, output);
    let height = height_px(geometry, display.usable.size.1, height);
    let bounds = geometry::popup_bounds(geometry, display.usable, height);
    ShapePlan::SetBounds {
        origin: bounds.origin,
        size: bounds.size,
    }
}

/// The display a screen point falls on (windows-surface task 9,
/// P52): the index of the first display whose *whole* bounds hold
/// the point — the toolkit's `PlatformDisplay::bounds()` unit,
/// logical pixels in display-frame coordinates — else `0`, the
/// primary (the shell seeds the list primary-first). Pure: the
/// `GetCursorPos` read sits alone behind it, `cfg(windows)` in
/// [`cursor_point`].
#[expect(
    clippy::cast_precision_loss,
    reason = "display px are < 2^24, exact in f32"
)]
pub(crate) fn display_under_the_point(point: (i32, i32), displays: &[Bounds<Pixels>]) -> usize {
    displays
        .iter()
        .position(|bounds| {
            let x = bounds.origin.x.as_f32();
            let y = bounds.origin.y.as_f32();
            let width = bounds.size.width.as_f32();
            let height = bounds.size.height.as_f32();
            point.0 as f32 >= x
                && (point.0 as f32) < x + width
                && point.1 as f32 >= y
                && (point.1 as f32) < y + height
        })
        .unwrap_or(0)
}

/// The cursor's screen position (windows-surface task 9, P52): the
/// Win32 `GetCursorPos` read, device pixels — the same numbers as
/// the display bounds' logical ones at 100% scale, the VM's (the
/// unit gap above 100% is [`display_under_the_point`]'s known
/// limit; `WS-w9` asks for the scale setting). `None` on a failed
/// read: the caller falls back to the primary.
#[cfg(target_os = "windows")]
pub(crate) fn cursor_point() -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: the call fills this caller-owned, initialized POINT
    // and touches nothing else.
    let filled = unsafe { GetCursorPos(std::ptr::addr_of_mut!(point)) };
    (filled != 0).then_some((point.x, point.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dropterm::core::config::{Edge, HAlign};
    use dropterm::core::geometry::UsableArea;
    use gpui::DisplayId;

    /// Two displays: the built-in 1512×982 (primary) and an external
    /// 1920×1080 — the shared core's fixtures (task 2's byte-identical
    /// lift), reused here because the rule reconciles against the same
    /// display list.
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

    /// The default-ish geometry: Top edge, full width, centered, 40%.
    fn plain_geometry() -> Geometry {
        Geometry {
            edge: Edge::Top,
            height_percent: 40,
            width_percent: 100,
            h_align: HAlign::Center,
        }
    }

    /// What a show recorded: the geometry, the built-in display, the
    /// 40% height already resolved (393 of 982).
    fn creation(geometry: Geometry) -> Creation {
        Creation {
            geometry,
            output: (1512, 982),
            height_px: 393,
            display: builtin(),
        }
    }

    #[test]
    fn a_top_edge_height_edit_is_one_set_bounds() {
        // P51 at the edit the mac rule recreates for (`setContentSize:`
        // would grow away from the top anchor): on Windows the same
        // edit is one in-place move-and-size at the newly mapped
        // bounds — 40% -> 60% of 982 is 589, origin unmoved.
        let edited = Geometry {
            height_percent: 60,
            ..plain_geometry()
        };
        let plan = reconcile(
            &creation(plain_geometry()),
            edited,
            (1512, 982),
            ShapeHeight::Percent,
            &[builtin(), external()],
        );
        let ShapePlan::SetBounds { origin, size } = plan else {
            panic!("a top-edge height edit is one set-bounds: a recreate or resize answered");
        };
        assert_eq!(origin, (0, 0));
        assert_eq!(size, (1512, 589));
    }

    #[test]
    fn a_bottom_edge_height_edit_is_one_set_bounds() {
        // The other edge rides the same rule — no resize/ recreate
        // split: 60% of 982 is 589, the bottom stands at 982, so the
        // top-left moves to 393 in the same call that grows the
        // window.
        let bottom = Geometry {
            edge: Edge::Bottom,
            ..plain_geometry()
        };
        let edited = Geometry {
            height_percent: 60,
            ..bottom
        };
        let plan = reconcile(
            &creation(bottom),
            edited,
            (1512, 982),
            ShapeHeight::Percent,
            &[builtin(), external()],
        );
        let ShapePlan::SetBounds { origin, size } = plan else {
            panic!("a bottom-edge height edit is one set-bounds: a recreate or resize answered");
        };
        assert_eq!(origin, (0, 393));
        assert_eq!(size, (1512, 589));
    }

    #[test]
    fn a_width_edit_is_one_set_bounds() {
        // Width is not creation-fixed on Windows (the mac rule's
        // recreate): 100% -> 80% at Left is one move-and-size at the
        // newly mapped bounds — 80% of 1512 is 1210, the height
        // unmoved at 393.
        let edited = Geometry {
            width_percent: 80,
            h_align: HAlign::Left,
            ..plain_geometry()
        };
        let plan = reconcile(
            &creation(plain_geometry()),
            edited,
            (1512, 982),
            ShapeHeight::Percent,
            &[builtin(), external()],
        );
        let ShapePlan::SetBounds { origin, size } = plan else {
            panic!("a width edit is one set-bounds: a recreate or resize answered");
        };
        assert_eq!(origin, (0, 0));
        assert_eq!(size, (1210, 393));
    }

    #[test]
    fn an_alignment_edit_is_one_set_bounds() {
        // Center -> Left at a narrow width moves the derived x (302 ->
        // 0 at 60% of 1512 = 907 wide) — one move-and-size, not the
        // mac recreate.
        let narrow = Geometry {
            width_percent: 60,
            ..plain_geometry()
        };
        let edited = Geometry {
            h_align: HAlign::Left,
            ..narrow
        };
        let plan = reconcile(
            &creation(narrow),
            edited,
            (1512, 982),
            ShapeHeight::Percent,
            &[builtin(), external()],
        );
        let ShapePlan::SetBounds { origin, size } = plan else {
            panic!("an alignment edit is one set-bounds: a recreate or resize answered");
        };
        assert_eq!(origin, (0, 0));
        assert_eq!(size, (907, 393));
    }

    #[test]
    fn an_edge_flip_is_one_set_bounds() {
        // Top -> Bottom moves the anchor: the same window bounds at
        // the bottom edge (origin y 982 - 393 = 589) — one
        // move-and-size, not the mac recreate.
        let edited = Geometry {
            edge: Edge::Bottom,
            ..plain_geometry()
        };
        let plan = reconcile(
            &creation(plain_geometry()),
            edited,
            (1512, 982),
            ShapeHeight::Percent,
            &[builtin(), external()],
        );
        let ShapePlan::SetBounds { origin, size } = plan else {
            panic!("an edge flip is one set-bounds: a recreate or resize answered");
        };
        assert_eq!(origin, (0, 589));
        assert_eq!(size, (1512, 393));
    }

    #[test]
    fn an_output_switch_is_one_set_bounds() {
        // The retained output moves to the external display: the
        // bounds remap against its usable area (40% of 1080 is 432) —
        // one move-and-size, not the mac recreate.
        let plan = reconcile(
            &creation(plain_geometry()),
            plain_geometry(),
            (1920, 1080),
            ShapeHeight::Percent,
            &[builtin(), external()],
        );
        let ShapePlan::SetBounds { origin, size } = plan else {
            panic!("an output switch is one set-bounds: a recreate or resize answered");
        };
        assert_eq!(origin, (0, 0));
        assert_eq!(size, (1920, 432));
    }

    /// Two whole bounds side by side (the toolkit's `bounds()` unit,
    /// logical px): the primary 1512×982 at the origin, a second
    /// 1920×1080 to its right.
    fn two_displays() -> Vec<Bounds<Pixels>> {
        vec![
            Bounds {
                origin: gpui::point(gpui::px(0.), gpui::px(0.)),
                size: gpui::Size::new(gpui::px(1512.), gpui::px(982.)),
            },
            Bounds {
                origin: gpui::point(gpui::px(1512.), gpui::px(0.)),
                size: gpui::Size::new(gpui::px(1920.), gpui::px(1080.)),
            },
        ]
    }

    #[test]
    fn a_point_in_the_second_displays_bounds_picks_it() {
        // P52: the monitor the mouse is on — a point inside the
        // second display's whole bounds answers its index, not the
        // primary's.
        assert_eq!(
            display_under_the_point((2000, 100), &two_displays()),
            1,
            "a point in the second display picks the second"
        );
    }

    #[test]
    fn a_point_on_no_display_picks_the_primary() {
        // The fallback: a point no display holds — beyond both, or
        // left of everything — answers 0, the primary, the list's
        // first.
        assert_eq!(
            display_under_the_point((5000, 100), &two_displays()),
            0,
            "a point on no display falls back to the primary"
        );
        assert_eq!(
            display_under_the_point((-5, 100), &two_displays()),
            0,
            "a point left of everything falls back to the primary"
        );
    }

    /// The executor-level pin (windows-surface task 8): through the
    /// executor the shell compiles on Windows — `popup` picks this
    /// rule there — a height edit answers one `Action::SetBounds`. It
    /// cannot go red here: the cross-check proves it compiles, and it
    /// first runs in the Windows CI job.
    #[cfg(target_os = "windows")]
    mod executor_level {
        use super::*;
        use crate::executor::popup::{Action, PopUpExecutor};
        use dropterm::core::config::{KeyboardMode, Layer};
        use dropterm::core::intent::{
            ExclusiveZone, SurfaceExecutor, SurfaceHandle, SurfaceIntent,
        };
        use gpui::{DisplayId, WindowId};

        /// A headless window identity, the shared core tests' trick.
        fn fake_window(id: u64) -> gpui::AnyWindowHandle {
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
            gpui::WindowHandle::<ProbeView>::new(WindowId::from(id)).into()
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
        fn a_height_edit_answers_one_set_bounds() {
            let mut exec = PopUpExecutor::new(vec![builtin(), external()]);
            let handle = SurfaceHandle::next();
            let actions = exec.execute(show(handle, plain_geometry(), (1512, 982)));
            assert!(
                matches!(actions.as_slice(), [Action::OpenShaped { .. }]),
                "the show opens shaped"
            );
            exec.adopt(handle, fake_window(1));
            let mut edited = plain_geometry();
            edited.height_percent = 60;
            let actions = exec.execute(SurfaceIntent::Shape {
                handle,
                geometry: edited,
                output: (1512, 982),
                height: ShapeHeight::Percent,
            });
            let [Action::SetBounds { origin, size, .. }] = actions.as_slice() else {
                panic!("a height edit answers one SetBounds through the executor");
            };
            assert_eq!((*origin, *size), ((0, 0), (1512, 589)));
            assert_eq!(
                exec.creation_of(handle).height_px,
                589,
                "the successor's record lands at derivation"
            );
        }

        #[test]
        fn a_show_on_the_second_identical_display_opens_there() {
            // The aim seeds the picked display first (review fix 3):
            // two monitors of one usable size, and the executor must
            // open on the first of the seeded list — the one the aim
            // put there, the cursor's. cfg(windows): the cross-check
            // proves it compiles, the CI job's first run is its green
            // of record, and `WS-w9` is the walk's.
            let twin = builtin();
            let second = DisplayArea {
                id: DisplayId::new(2),
                usable: twin.usable,
            };
            let mut exec = PopUpExecutor::new(vec![second, twin]);
            let handle = SurfaceHandle::next();
            let actions = exec.execute(show(handle, plain_geometry(), (1512, 982)));
            let [Action::OpenShaped { options, .. }] = actions.as_slice() else {
                panic!("the show opens shaped");
            };
            assert_eq!(
                options.display_id,
                Some(DisplayId::new(2)),
                "the seeded-first display wins the identical-size match"
            );
        }
    }
}
