// SPDX-License-Identifier: GPL-3.0-only

//! the drag edges: the window's resize grip, the rail's width drag

use std::time::{Duration, Instant};

use super::{Action, App, Context, Entity, Shell, SurfaceMachine, Window};

use crate::panels::{
    PanelContainer, RailEdge, rail_drag_move, rail_drag_settle, rail_drag_trailing,
};

use gpui::prelude::*;

/// The drag edge's grab strip height: the reference grab bar's own
/// `BAR_HEIGHT` — high enough to grab, thin enough to read as a
/// handle's footprint rather than chrome.
pub(super) const DRAG_EDGE_PX: f32 = 8.0;

/// The drag edge's resting pointer: the platform's vertical-resize
/// arrow, the reference bar's `ResizingVertically` — the strip
/// resizes the height and nothing else, and says so before it is
/// pressed.
pub(super) const DRAG_EDGE_CURSOR: gpui::CursorStyle = gpui::CursorStyle::ResizeUpDown;

/// The pointer an armed drag wears: the closed hand, the reference
/// bar's `Grabbing`, held for the whole window for as long as the
/// machine's drag stands — the strip is `DRAG_EDGE_PX` tall, so a
/// drag leaves its hover behind on the first pixel.
pub(super) const DRAG_HELD_CURSOR: gpui::CursorStyle = gpui::CursorStyle::ClosedHand;

/// The rail width drag's pointer, at rest on a rail's strip and held
/// window-wide for the drag's whole life (rail-resize spec): the
/// platform's horizontal-resize arrow — the strip resizes the width
/// and nothing else, and keeps saying so while it does. The height
/// drag's held `ClosedHand` is a grab metaphor; an edge resize
/// keeps the resize cursor.
pub(super) const RAIL_DRAG_CURSOR: gpui::CursorStyle = gpui::CursorStyle::ResizeLeftRight;

pub(super) fn grab_bar_at_rest(machine: &SurfaceMachine) -> bool {
    dropterm::core::surface_lifecycle::grab_bar_acts_on(&machine.state, machine.slide.is_some())
}

/// One mouse-handler step against the shell: mutate under the
/// shell's update (collecting window actions), then queue them for
/// the tick's App-level apply point instead of applying inline. The
/// 2026-11-16 drag walk caught the inline apply dead: a resize
/// driven from inside the window's own mouse dispatch never reached
/// gpui's client bounds (no pane relayout, no frame-mapped line, the
/// compositor surface never moved), while the walk harness — which
/// resizes from a timer — resizes live. Window-adjacent actions
/// apply outside input dispatch, the codebase's own rule; the queue
/// buys at most one tick (100 ms) of drag latency, under the drag's
/// own apply cadence.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(super) fn queue_shell_actions(
    shell: &Entity<Shell>,
    cx: &mut App,
    step: impl FnOnce(&mut Shell, &mut Vec<Action>),
) {
    shell.update(cx, |shell, _| {
        let mut actions = Vec::new();
        step(shell, &mut actions);
        shell.deferred_actions.extend(actions);
    });
    shell.update(cx, |_, cx| cx.notify());
}

/// The 2026-11-16 drag walk's probe: the walk's resizes logged yet
/// the viewport never followed (no pane relayout, no frame-mapped
/// line) — so every resize re-reads the viewport a beat later. The
/// viewport matching the ask closes the loop; a stuck viewport means
/// the request died client-side.
pub(super) fn resize_probe(
    window: gpui::AnyWindowHandle,
    width: Option<u32>,
    height: u32,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        let _ = window.update(cx, |_, window, _| {
            let size = window.viewport_size();
            println!(
                "dropterm: resize probe +300ms: viewport {:.0}x{:.0} (asked {}x{height})",
                size.width,
                size.height,
                width.map_or_else(|| "fill".to_string(), |w| w.to_string()),
            );
        });
    })
    .detach();
}

impl Shell {
    /// One tick of the drag-walk driver: the trailing apply first (a
    /// position the cadence gate skipped lands here), then one fed
    /// position — only while the grab-bar guard holds (shown, at
    /// rest) — and the settle release a beat after the last position.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn drag_walk_step(&mut self, actions: &mut Vec<Action>) {
        // The rail width drag's trailing fire (rail-resize spec): a
        // position the cadence gate skipped lands here, the tick
        // being the shell's only timer. The window width comes from
        // the slot — the tick keeps no window.
        if self.rail_drag.is_some() {
            let edge = {
                let armed = self.rail_drag.as_ref().expect("checked armed above");
                armed.edge
            };
            let container = match edge {
                RailEdge::Right => &mut self.rail,
                RailEdge::Left => &mut self.left_rail,
            };
            if let PanelContainer::Edge(rail) = container
                && let Some(applied) = rail_drag_trailing(&mut self.rail_drag, rail, Instant::now())
            {
                println!(
                    "dropterm: rail drag trailing applied width={applied}px at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
        }
        if self.machine.drag.is_some() {
            let trailing = self.machine.drag_trailing(Instant::now(), self.inputs);
            if let Some(applied) = trailing.applied {
                println!(
                    "dropterm: drag walk trailing apply landed target={applied}px at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            self.execute_into(trailing.intents, actions);
        }
        let at_rest = grab_bar_at_rest(&self.machine);
        if at_rest && let Some(pointer_y) = self.drag_walk.pop_front() {
            println!(
                "dropterm: drag walk move pointer_y={pointer_y:.0} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            let outcome = self
                .machine
                .drag_move(pointer_y, Instant::now(), self.inputs);
            if let Some(target) = outcome.applied {
                println!(
                    "dropterm: drag walk cadence applied target={target}px at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            self.execute_into(outcome.intents, actions);
            if self.drag_walk.is_empty() && self.drag_release_at.is_none() {
                // A beat after the last move: the release settle.
                self.drag_release_at = Some(Instant::now() + Duration::from_millis(300));
            }
        }
        if let Some(when) = self.drag_release_at
            && Instant::now() >= when
        {
            self.drag_release_at = None;
            let (intents, settled, write) = self.machine.drag_release(self.inputs);
            println!(
                "dropterm: drag walk release settled at {}% at +{}ms",
                settled.height_percent,
                self.boot.elapsed().as_millis()
            );
            if let Some(percent) = write {
                // The persist itself is the config-write slice's;
                // the walk logs the decision the libcosmic app would
                // write.
                println!(
                    "dropterm: drag settle would persist height_percent={percent} \
                     (persistence arrives with the config-write slice)"
                );
            }
            self.inputs.geometry = settled;
            self.execute_into(intents, actions);
        }
    }

    /// The real drag edge's press (the grab-bar port): a left press
    /// on the free-edge strip arms the machine's drag at the
    /// pointer's window y — the walk's synthetic arm, fed a real
    /// event. The guard is the walk's own: shown, at rest.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(crate) fn drag_edge_press(&mut self, pointer_y: f32, actions: &mut Vec<Action>) {
        if !grab_bar_at_rest(&self.machine) {
            return;
        }
        println!(
            "dropterm: drag edge press pointer_y={pointer_y:.0} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        let outcome = self
            .machine
            .drag_move(pointer_y, Instant::now(), self.inputs);
        self.execute_into(outcome.intents, actions);
    }

    /// The drag edge's live move: only while the machine holds the
    /// drag (a move with no press arming does nothing) — the
    /// cadence-gated applies and the trailing timer ride the same
    /// machinery the walk drove. `button_held` is the move's own
    /// button state: a move holding none cannot belong to a held
    /// drag, so it ends the drag — the release settles, whatever
    /// became of the release's own event.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(crate) fn drag_edge_move(
        &mut self,
        pointer_y: f32,
        button_held: bool,
        actions: &mut Vec<Action>,
    ) {
        if self.machine.drag.is_none() {
            return;
        }
        // A drag cannot outlive its button (the 2026-11-30 mac stuck
        // drag's lesson): the release once had one road, the MouseUp
        // event, and a drag that lost it stayed armed for good, the
        // height following the pointer. Every backend reports the
        // held button on each move — mac's dragged/moved event
        // split, Wayland's and X11's button state — so a move holding
        // none settles the drag here, at the last position the
        // pointer stood with the button down.
        if !button_held {
            println!(
                "dropterm: drag release recovered — a move with no button held reached an \
                 armed drag; settling at the last held position at +{}ms",
                self.boot.elapsed().as_millis()
            );
            self.drag_edge_release(actions);
            return;
        }
        // The mac degraded drag (macos-surface ms-5's ruling, the
        // open question's documented fallback): `setContentSize:`
        // keeps the bottom-left corner, so a live height apply at
        // the top edge walks the drawer off its anchor — and a
        // top-anchored height change recreates anyway (one swap per
        // apply is no cadence at all). Moves track the pointer
        // through the machine's pure tracking; the release settles
        // once, exactly as a live drag's would have.
        #[cfg(target_os = "macos")]
        {
            self.machine.drag_pointer(pointer_y);
        }
        // Linux and Windows: the live cadence — Windows riding its
        // task 8 rule (every shape one in-place `SetBounds`, nothing
        // recreates), the W19 ruling the window drags like Wayland.
        #[cfg(not(target_os = "macos"))]
        {
            let outcome = self
                .machine
                .drag_move(pointer_y, Instant::now(), self.inputs);
            if let Some(target) = outcome.applied {
                println!(
                    "dropterm: drag edge applied target={target}px at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            self.execute_into(outcome.intents, actions);
        }
        #[cfg(target_os = "macos")]
        let _ = actions;
    }

    /// The drag edge's release — the settle: the dragged pixels
    /// quantize to a whole percent once, and a changed percent
    /// persists through the one write path (the walk logged this
    /// decision as "would persist" until the config-write slice
    /// landed; the real edge rides the slice).
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(crate) fn drag_edge_release(&mut self, actions: &mut Vec<Action>) {
        if self.machine.drag.is_none() {
            return;
        }
        let (intents, settled, write) = self.machine.drag_release(self.inputs);
        println!(
            "dropterm: drag edge release settled at {}% at +{}ms",
            settled.height_percent,
            self.boot.elapsed().as_millis()
        );
        if let Some(percent) = write {
            self.write_settings(&dropterm::core::settings::PlannedWrite::HeightPercent(
                percent,
            ));
        }
        self.inputs.geometry = settled;
        self.execute_into(intents, actions);
    }

    /// The rail width drag's press (rail-resize spec): a left press
    /// on a rail's strip arms the slot's drag anchored at the rail's
    /// standing width — the arming apply is that width, so the press
    /// itself moves nothing; the moves carry the travel. The strip
    /// exists only while its rail paints, so no gate guards here,
    /// and a press while a drag stands hands over to it (one
    /// pointer, one drag).
    pub(crate) fn rail_drag_press(&mut self, edge: RailEdge, pointer_x: f32, window_width: f32) {
        if self.rail_drag.is_some() {
            return;
        }
        println!(
            "dropterm: rail drag press edge={edge:?} pointer_x={pointer_x:.0} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        let container = match edge {
            RailEdge::Right => &mut self.rail,
            RailEdge::Left => &mut self.left_rail,
        };
        if let PanelContainer::Edge(rail) = container {
            rail_drag_move(
                &mut self.rail_drag,
                rail,
                edge,
                pointer_x,
                Instant::now(),
                window_width,
            );
        }
    }

    /// The rail width drag's live move (rail-resize spec): only
    /// while the slot holds the drag, the cadence-gated applies
    /// riding the same machinery the model tests drove. The button
    /// rule is the height drag's own: a move holding none cannot
    /// belong to a held drag, so it ends it — the release settles at
    /// the last held position.
    pub(crate) fn rail_drag_move_handler(
        &mut self,
        pointer_x: f32,
        button_held: bool,
        window_width: f32,
    ) {
        if self.rail_drag.is_none() {
            return;
        }
        if !button_held {
            println!(
                "dropterm: rail drag release recovered — a move with no button held reached an \
                 armed drag; settling at the last held position at +{}ms",
                self.boot.elapsed().as_millis()
            );
            self.rail_drag_release();
            return;
        }
        let edge = {
            let armed = self.rail_drag.as_ref().expect("checked armed above");
            armed.edge
        };
        let container = match edge {
            RailEdge::Right => &mut self.rail,
            RailEdge::Left => &mut self.left_rail,
        };
        if let PanelContainer::Edge(rail) = container
            && let Some(width) = rail_drag_move(
                &mut self.rail_drag,
                rail,
                edge,
                pointer_x,
                Instant::now(),
                window_width,
            )
        {
            println!(
                "dropterm: rail drag applied width={width}px at +{}ms",
                self.boot.elapsed().as_millis()
            );
        }
    }

    /// The rail width drag's release — the settle (rail-resize
    /// spec): the dragged pixels settle whole, a changed width
    /// persists through the one write path under its rail's key
    /// (write-only-if-changed), and a release with nothing armed
    /// does nothing.
    pub(crate) fn rail_drag_release(&mut self) {
        let Some(armed) = self.rail_drag.as_ref() else {
            return;
        };
        let (edge, window_width) = (armed.edge, armed.window_width);
        let container = match edge {
            RailEdge::Right => &mut self.rail,
            RailEdge::Left => &mut self.left_rail,
        };
        let PanelContainer::Edge(rail) = container else {
            return;
        };
        let config_px = match edge {
            RailEdge::Right => self.config.panel_rail_width_px,
            RailEdge::Left => self.config.left_rail_width_px,
        };
        let write = rail_drag_settle(&mut self.rail_drag, rail, window_width, config_px);
        let settled_px = rail.width;
        println!(
            "dropterm: rail drag release settled edge={edge:?} width={settled_px}px at +{}ms",
            self.boot.elapsed().as_millis()
        );
        if let Some(px) = write {
            let planned = match edge {
                RailEdge::Right => dropterm::core::settings::PlannedWrite::PanelRailWidthPx(px),
                RailEdge::Left => dropterm::core::settings::PlannedWrite::LeftRailWidthPx(px),
            };
            self.write_settings(&planned);
        }
    }

    /// The rail containers' widths follow the config (rail-resize
    /// spec): construction reads the keys, and every later config
    /// landing — a drawer write's apply or an echo's reload — runs
    /// this sync, each rail deferring while its own drag stands
    /// armed (the settle's write outranks the file; the next
    /// landing carries a deferred edit).
    pub(super) fn sync_rail_widths(&mut self) {
        let right_armed = self
            .rail_drag
            .as_ref()
            .is_some_and(|drag| drag.edge == RailEdge::Right);
        if !right_armed && let PanelContainer::Edge(rail) = &mut self.rail {
            rail.resize(self.config.panel_rail_width_px);
        }
        let left_armed = self
            .rail_drag
            .as_ref()
            .is_some_and(|drag| drag.edge == RailEdge::Left);
        if !left_armed && let PanelContainer::Edge(rail) = &mut self.left_rail {
            rail.resize(self.config.left_rail_width_px);
        }
    }

    /// The band, translated by the live slide: GPUI's animation
    /// element drives the frames (the chunk's ruling — GPUI's
    /// animation replaces the libcosmic draw-time translation), while
    /// the position is core's own slide model, one clock for pixels
    /// and wire alike — a re-targeted slide remounts the frame driver
    /// through the epoch-keyed animation id, the translation staying
    /// continuous off the machine's `started`.
    /// The drag edge's grab strip: the reference bar's `BAR_HEIGHT`
    /// (8 px) at the drawer's free edge — thin enough to read as a
    /// handle's footprint rather than chrome, tall enough to grab.
    /// The press arms the drag; the strip paints the band chrome it
    /// merges into (`strip`, the pair the bands and the tab strip
    /// ride) — an unpainted slot would show the desktop behind
    /// the drawer through the border as a free-edge gap, and the
    /// adjacent band's border hairline still draws the chrome seam.
    /// At rest it wears `DRAG_EDGE_CURSOR`, announcing what it
    /// resizes before it is pressed.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn drag_edge_strip(cx: &mut Context<Self>, strip: gpui::Hsla) -> gpui::AnyElement {
        let shell = cx.entity();
        gpui::div()
            .w_full()
            .flex_none()
            .h(gpui::px(DRAG_EDGE_PX))
            .bg(strip)
            .cursor(DRAG_EDGE_CURSOR)
            .on_mouse_down(gpui::MouseButton::Left, move |event, _window, cx| {
                queue_shell_actions(&shell, cx, |shell, actions| {
                    shell.drag_edge_press(event.position.y.as_f32(), actions);
                });
            })
            .into_any_element()
    }

    /// The drag capture (the 2026-11-16 grow-drag lesson): div
    /// move/up listeners are hover-gated inside their hitbox wrapper,
    /// and a grow drag leaves the surface on its first pixel — a 10%
    /// drawer could never receive a downward move. These raw window
    /// listeners (re-registered each paint by this canvas) ride the
    /// wayland implicit grab: every move and the release reach the
    /// pressed window wherever the pointer roams, hitboxes be damned
    /// — the reference bar's own capture shape. The same canvas holds
    /// the drag's pointer (`DRAG_HELD_CURSOR`, window-wide, on every
    /// frame the drag is armed): the reference bar's "an active drag
    /// grabs the cursor wherever it roams". The rail width drag
    /// (rail-resize spec) rides the same canvas: one capture shape,
    /// one routing — an armed rail drag takes the move first (its
    /// window width snapshotted at paint), the grab-bar path
    /// otherwise; whichever drag is armed takes the release.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn drag_capture(cx: &mut Context<Self>) -> gpui::AnyElement {
        let move_shell = cx.entity();
        let up_shell = move_shell.clone();
        gpui::canvas(
            move |_, _, _| (),
            move |_, (), window: &mut Window, cx: &mut App| {
                // A window-wide style can be asked for in paint alone,
                // so it is re-asked on every frame a drag stands —
                // the press, each move, and the release all notify the
                // shell through `queue_shell_actions`, so the armed
                // frames and the first one after them are painted.
                let rail_armed = move_shell.read(cx).rail_drag.is_some();
                if rail_armed {
                    window.set_window_cursor_style(RAIL_DRAG_CURSOR);
                } else if move_shell.read(cx).machine.drag.is_some() {
                    window.set_window_cursor_style(DRAG_HELD_CURSOR);
                }
                // The rail drag's bounds context (rail-resize spec):
                // snapshotted per paint, the listeners move it into
                // the shell, and a window resize repaints before the
                // next move reads it stale.
                let window_width = window.viewport_size().width.as_f32();
                window.on_mouse_event(
                    move |event: &gpui::MouseMoveEvent,
                          phase: gpui::DispatchPhase,
                          _window: &mut Window,
                          cx: &mut App| {
                        // Capture only: raw listeners fire on both
                        // phases, and one move must drive one decide.
                        if phase != gpui::DispatchPhase::Capture {
                            return;
                        }
                        // Gate before any update: no drag armed must
                        // not so much as notify (a redraw per mouse
                        // move would burn the frame budget).
                        let (machine_armed, rail_armed, ms) = {
                            let shell = move_shell.read(cx);
                            (
                                shell.machine.drag.is_some(),
                                shell.rail_drag.is_some(),
                                shell.boot.elapsed().as_millis(),
                            )
                        };
                        if !machine_armed && !rail_armed {
                            return;
                        }
                        // The rail drag routes first: one armed slot,
                        // and the shell's handlers ignore the other
                        // drag's kind (rail-resize spec).
                        if rail_armed {
                            queue_shell_actions(&move_shell, cx, |shell, _| {
                                shell.rail_drag_move_handler(
                                    event.position.x.as_f32(),
                                    event.pressed_button.is_some(),
                                    window_width,
                                );
                            });
                            return;
                        }
                        // Every move the window receives during an
                        // armed drag, with the client's own button
                        // state: the drag walks showed zero applies on
                        // grow-drags, and this line is the ground
                        // truth — present with y past the edge means
                        // the grab delivers and the decide is wrong;
                        // absent means the events never reach the app
                        // at all.
                        println!(
                            "dropterm: drag move event y={:.0} btn={:?} at +{ms}ms",
                            event.position.y.as_f32(),
                            event.pressed_button
                        );
                        queue_shell_actions(&move_shell, cx, |shell, actions| {
                            shell.drag_edge_move(
                                event.position.y.as_f32(),
                                event.pressed_button.is_some(),
                                actions,
                            );
                        });
                    },
                );
                window.on_mouse_event(
                    move |_event: &gpui::MouseUpEvent,
                          phase: gpui::DispatchPhase,
                          _window: &mut Window,
                          cx: &mut App| {
                        if phase != gpui::DispatchPhase::Capture {
                            return;
                        }
                        let (rail_armed, machine_armed) = {
                            let shell = up_shell.read(cx);
                            (shell.rail_drag.is_some(), shell.machine.drag.is_some())
                        };
                        if rail_armed {
                            queue_shell_actions(&up_shell, cx, |shell, _| {
                                shell.rail_drag_release();
                            });
                        } else if machine_armed {
                            queue_shell_actions(&up_shell, cx, |shell, actions| {
                                shell.drag_edge_release(actions);
                            });
                        }
                    },
                );
            },
        )
        .flex_none()
        .into_any_element()
    }
}
