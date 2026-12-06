// SPDX-License-Identifier: GPL-3.0-only

//! the window: its outputs, the show and hide intents, the window
//! actions, the tray and hotkey triggers, the measuring probe

use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::{Action, App, Context, Entity, Shell, Verdict, Window, resize_probe};

use dropterm::core::intent::SurfaceExecutor;
use dropterm::core::surface_lifecycle::{SurfaceInputs, SurfaceState};

use crate::cli;

use gpui::{Pixels, div, prelude::*};

use gpui_component::Root as KitRoot;

/// Window mode's output size: the first display's bounds. Each
/// backend fills that slot differently (gpui-pre-linux 0.3.12).
/// Wayland returns one display per output in registry order, and its
/// `primary_display` is unimplemented and returns `None`
/// (`wayland/client.rs:1263`). X11 returns one display per X screen,
/// and a screen spans every monitor (`x11/client.rs:1647`,
/// `x11/display.rs:40`), so there the percents size the window
/// against all of them together. Rounded display metadata, not the
/// layer path's fractional-safe granted bounds — the accepted
/// trade of sizing a toplevel with no measuring surface (the spec's
/// plain-mode open question 3); `None` when the session advertises
/// no display at all, a broken session the caller refuses on.
pub(super) fn primary_output(cx: &App) -> Option<(u32, u32)> {
    let size = cx.displays().first()?.bounds().size;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a display's bounds px are non-negative and fit u32 by any display standard"
    )]
    Some((
        size.width.as_f32().round() as u32,
        size.height.as_f32().round() as u32,
    ))
}

/// Window mode found no display to size its window under. No show
/// could then open a window, so the boot ends here.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct NoDisplay;

/// The machine's name, read once at boot, feeding the status band and
/// the is-this-folder-on-another-machine check. Linux reads the
/// kernel's `/proc/sys/kernel/hostname`; Windows reads
/// `COMPUTERNAME`, which every Windows sets (windows-boot, P48).
/// Trailing whitespace is the file's line ending or the env's own;
/// `None` when the read or the lookup fails.
pub(super) fn hostname() -> Option<String> {
    #[cfg(not(target_os = "windows"))]
    {
        std::fs::read_to_string("/proc/sys/kernel/hostname")
            .ok()
            .map(|host| host.trim().to_string())
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var("COMPUTERNAME")
            .ok()
            .map(|host| host.trim().to_string())
    }
}

/// Window mode's retained output, seeded at boot from display
/// metadata: no measuring surface exists for a toplevel, so the
/// machine's retained-output arm turns every show into the
/// steady-state direct open, with no `Measure` intent and no probe
/// window. A layer-shell boot retains nothing: its probe is the
/// fractional-safe read, and it never reads display metadata.
pub(super) fn seed_window_mode_output(
    cx: &mut App,
    shell: &Entity<Shell>,
    mode: Verdict,
) -> Result<(), NoDisplay> {
    if mode.is_window_mode() {
        let output = primary_output(cx).ok_or(NoDisplay)?;
        println!(
            "dropterm: plain-window mode: retained output {output:?} from display metadata \
             (no measuring pass)"
        );
        shell.update(cx, |shell, _| shell.machine.output_size = Some(output));
    }
    Ok(())
}

/// The drop-down boot's retained output (windows-surface task 3):
/// the first display's usable size, from the same read that seeded
/// the executor's display list — the measure-free show, the mac
/// backend's shape. [`seed_window_mode_output`] stays Linux's.
#[cfg(target_os = "windows")]
pub(super) fn seed_popup_output(
    cx: &mut App,
    shell: &Entity<Shell>,
    displays: &[crate::executor::popup::DisplayArea],
) -> Result<(), NoDisplay> {
    let Some(primary) = displays.first() else {
        return Err(NoDisplay);
    };
    println!(
        "dropterm: popup backend: retained output {:?} from display metadata \
         (no measuring pass)",
        primary.usable.size
    );
    let output = primary.usable.size;
    shell.update(cx, |shell, _| shell.machine.output_size = Some(output));
    Ok(())
}

/// A window's viewport in whole pixels, the unit window options take.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a viewport's px are non-negative and fit u32 by any display standard"
)]
pub(super) fn viewport_px(size: gpui::Size<Pixels>) -> (u32, u32) {
    (
        size.width.as_f32().round() as u32,
        size.height.as_f32().round() as u32,
    )
}

/// The plain strategy's close hook: the window manager's close request
/// (the frame's X button, alt-F4) queues a hide and is refused, so GPUI
/// never destroys the window on its own. The hide then rides the one
/// path every hide rides, which keeps the machine, the published phase,
/// and the executor's registry truthful. A destroy-first close would
/// leave the machine `Shown` over no window, and `--is-visible` would
/// answer true with nothing on screen. `Window::on_window_should_close`
/// is the public hook at the pin. The App's window-close observer slot
/// takes one subscriber, and nothing registers it (onboarding-popup
/// spec, POP8): the wizard was its last user, and it is a popup now. A
/// shell that is already gone cannot queue the hide, and then the
/// window is allowed to close.
pub(super) fn register_window_close_hook(window: &mut Window, cx: &mut App, shell: &Entity<Shell>) {
    let shell = shell.downgrade();
    window.on_window_should_close(cx, move |_, cx| {
        shell
            .update(cx, |shell, _| {
                println!(
                    "dropterm: window close requested -> hide queued at +{}ms",
                    shell.boot.elapsed().as_millis()
                );
                shell.queue_verb(cli::Action::Hide);
            })
            .is_err()
    });
}

/// The tray drain's one mapping (tray Task T3): the tray port's
/// neutral vocabulary onto the verb queue's own actions. About maps to
/// no verb: it is the card's open action (about-popup spec, R1), queued
/// by the drain with a show in front of it, never a phantom verb.
pub(super) fn tray_verb(action: crate::tray::TrayAction) -> Option<cli::Action> {
    // The tray's activations: the backends are Linux's and Windows's,
    // the pins beside them (windows-build, W8; windows-desktop;
    // windows-tray, P1).
    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    match action {
        crate::tray::TrayAction::Toggle => Some(cli::Action::Toggle),
        crate::tray::TrayAction::Quit => Some(cli::Action::Quit),
        crate::tray::TrayAction::About => None,
    }
    // No tray backend stands off the two: no activation reaches the
    // drain, and the enum carries no variant there.
    #[cfg(not(any(target_os = "linux", target_os = "windows", test)))]
    {
        let _ = action;
        None
    }
}

/// Whether a tray Toggle arriving against a hidden-or-hiding surface
/// is swallowed by the SAME click's focus-loss hide: the click that
/// activates the tray also unfocuses the shown surface (the host
/// shell takes the pointer at press, the SNI `Activate` arrives at
/// release), so with `hide_on_focus_loss` on, a hide-click lands as a
/// focus-loss hide first — the surface `Hiding` its slide-out or
/// already `Hidden` — and the Toggle a tick later; without the
/// swallow, the Toggle re-shows (or reverse-shows) what its own click
/// just hid. The window is the toggle debounce's own
/// same-interaction span: a later, deliberate click shows normally.
pub(super) fn tray_toggle_swallowed(
    state: &SurfaceState,
    focus_loss_hide_at: Option<Instant>,
    now: Instant,
) -> bool {
    matches!(state, SurfaceState::Hidden | SurfaceState::Hiding(_))
        && focus_loss_hide_at.is_some_and(|at| {
            now.duration_since(at) < dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE
        })
}

/// Resets the show window's frame watch — the counter, the show
/// instant, the bounds cache, and the activation carry the render-time
/// logs, the slide re-base, and the focus-loss classification ride.
/// Every open or swap that brings the show surface back calls it.
pub(super) fn reset_show_watch(cx: &mut App, shell: &Entity<Shell>) {
    shell.update(cx, |shell, _| {
        shell.show_open = Instant::now();
        shell.frames = 0;
        shell.last_bounds = None;
        // The activation carry resets with the watch: it belongs to the
        // window being watched, and a carried `Some(true)` from a dead
        // predecessor turns the fresh show's pre-grant inactive frame
        // (every surface's first frame reads LOST before the
        // compositor grants the exclusive keyboard) into a queued
        // focus loss — the steady-state re-show hid itself in that
        // window (the toggle-show flash of 2026-11-18). A fresh open
        // starts seatless, exactly like the first boot show.
        shell.last_active = None;
        // The palette dies with the surface (command-palette spec):
        // a palette open at hide is gone at the next show, never
        // re-opening over the resurrected band.
        shell.palette = None;
        // The dialog dies with the surface too: a dialog open at hide
        // is gone at the next show (the palette's own rule).
        shell.dialog = None;
        // The rail's inputs die with the window that built them
        // (panel-controls): the Kit binds their focus and blur
        // listeners to it. The ledger keeps the text, and the next
        // show's first frame builds the new window its own.
        shell.panel_inputs.clear();
        // The Settings popup's view dies with that window for the same
        // reason (settings-popup spec, R4): carried into the shown
        // window, its inputs would never report focus or blur again,
        // so a field's blur commit would never land. The shell's
        // settings state is the ledger — the page, the query, the
        // drafts — and the shown window's first frame builds its own
        // view from it (`Shell::ensure_settings_view`).
        shell.settings_view = None;
    });
}

/// Opens a KitRoot-hosted window under `handle` and adopts it — the
/// open+adopt apply shape the steady-state show and the swap share
/// (the Kit's Root hosts its overlays, the per-tab menu's popover
/// path — the manual wrap the kit-pass C3 ruling names, the kill
/// check's own shape). `label` names the pass in the log; a failure
/// is loud and quits.
pub(super) fn open_shaped_window(
    cx: &mut App,
    shell: &Entity<Shell>,
    handle: dropterm::core::intent::SurfaceHandle,
    options: gpui::WindowOptions,
    label: &str,
) {
    match cx.open_window(options, |window, cx| {
        // A framed toplevel has a close button. Its request has to
        // reach the shell as a hide, or the machine would read `Shown`
        // over no window once the user clicked it. The drop-down has
        // no close button, but Alt+F4 sends the same ask (P54): the
        // hook arms wherever `hides_on_window_close()` holds.
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if shell.read(cx).mode.hides_on_window_close() {
            register_window_close_hook(window, cx, shell);
        }
        // The system-mode feeder's macOS arm (macos-parity mpar-3):
        // the window's own appearance is the mac truth source — read
        // once here (the portal watch's boot-read shape) and followed
        // through the snapshot's appearance subscription. Every
        // (re)open re-arms, so a recreated window cannot hold a
        // stale mode.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        dropterm::core::system_mode::arm_window_feeder(window);
        // The slide's canvas rule: the Kit styles the window root with
        // the theme background (WindowState's root styling) — a
        // full-window opaque backdrop in the terminal's own background
        // color, behind the drawer's sliding band. Against it the band
        // reads as content moving inside a static rectangle, not as a
        // window sliding (the fifth slide walk's root cause; the
        // surface itself is already `Transparent` in the window
        // options). The root goes transparent: the drawer paints its
        // whole self — strip, pane, band, its own frame overlay — and
        // the vacated area shows the desktop, so the drawer itself is
        // what slides.
        cx.new(|cx| KitRoot::new(shell.clone(), window, cx).bg(gpui::transparent_black()))
    }) {
        Ok(window) => {
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            shell.update(cx, |shell, _| shell.executor.adopt(handle, window.into()));
            println!(
                "dropterm: {label} opened at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Err(err) => {
            eprintln!("dropterm: {label} open failed: {err:?}");
            cx.quit();
        }
    }
}

/// Applies one window action against live windows — App-level work by
/// necessity (see [`Shell::pump`]): opens draw their root view
/// synchronously, so no shell update may be on the stack. The
/// layer-shell action list's apply (macos-surface ms-2's split: the
/// `PopUp` twin lives below).
#[cfg(target_os = "linux")]
#[expect(
    clippy::too_many_lines,
    reason = "the tick's whole apply surface — one arm per window action, the walks read them in order"
)]
pub(super) fn apply_action(cx: &mut App, shell: &Entity<Shell>, action: Action) {
    match action {
        // The layer-shell show's: Linux's (windows-build, W8).
        #[cfg(target_os = "linux")]
        Action::OpenMeasuring { handle, options } => {
            let slot = shell.read(cx).measured_slot();
            let opened = Instant::now();
            match cx.open_window(options, |_, cx| {
                cx.new(|_| MeasureProbe {
                    slot,
                    opened,
                    fired: false,
                })
            }) {
                Ok(window) => {
                    shell.update(cx, |shell, _| shell.executor.adopt(handle, window.into()));
                    println!(
                        "dropterm: two-surface show pass 1: measuring window opened at \
                         +{}ms",
                        shell.read(cx).boot.elapsed().as_millis()
                    );
                }
                Err(err) => {
                    eprintln!("dropterm: measuring window open failed: {err:?}");
                    cx.quit();
                }
            }
        }
        Action::OpenShaped { handle, options } => {
            // The steady-state show's direct open (the retained-output
            // re-show): the shaped surface opens outright — one
            // surface, one map, no probe to destroy and no swap's
            // double paint.
            reset_show_watch(cx, shell);
            open_shaped_window(cx, shell, handle, options, "steady-state show");
        }
        // The layer-shell show's: Linux's (windows-build, W8).
        #[cfg(target_os = "linux")]
        Action::SwapWindow {
            handle,
            options,
            reason,
        } => {
            let old = shell.read(cx).executor.window_of(handle);
            let _ = old.update(cx, |_, window, _| window.remove_window());
            reset_show_watch(cx, shell);
            open_shaped_window(
                cx,
                shell,
                handle,
                options,
                &format!("window swap ({reason})"),
            );
        }
        Action::Resize {
            handle,
            width,
            height,
        } => {
            let window = shell.read(cx).executor.window_of(handle);
            #[expect(
                clippy::cast_precision_loss,
                reason = "px of a <= 2^24 output share: exact in f32"
            )]
            let _ = window.update(cx, |_, window, _| {
                // A fill surface's width is compositor-controlled:
                // carry the live width so the resize never asks for a
                // degenerate zero width.
                let w = width.map_or_else(|| window.viewport_size().width, |w| gpui::px(w as f32));
                window.resize(gpui::Size::new(w, gpui::px(height as f32)));
            });
            println!(
                "dropterm: resized to {}x{height} at +{}ms",
                width.map_or_else(|| "fill".to_string(), |w| w.to_string()),
                shell.read(cx).boot.elapsed().as_millis()
            );
            resize_probe(window, width, height, cx);
        }
        Action::Remove { handle } => {
            let window = shell.read(cx).executor.window_of(handle);
            // The size memory's one read: every hide of a plain window
            // ends in this arm (the verb, a focus loss, the X button),
            // so the window's last live size is taken here, before the
            // removal makes it unreachable. The executor keeps it only
            // under the plain strategy.
            let live = window
                .update(cx, |_, window, _| window.viewport_size())
                .ok()
                .map(viewport_px);
            if let Some(px) = live {
                shell.update(cx, |shell, _| {
                    shell
                        .executor
                        .remember_window_size(px, shell.inputs.geometry);
                });
            }
            let _ = window.update(cx, |_, window, _| window.remove_window());
            shell.update(cx, |shell, _| shell.executor.retire(handle));
            println!(
                "dropterm: surface destroyed at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::Activate { handle } => {
            // The plain strategy's focus-on-show: the platform's
            // activation ask (the xdg-activation token path on
            // wayland). Whether the compositor grants focus is its own
            // policy: GNOME gives a custom-shortcut launch no token to
            // forward, and mutter focuses a new normal window under its
            // default `focus-new-windows='smart'`, while `strict`
            // downgrades this ask to an attention banner. The docs say
            // the window may need a click; this arm makes the ask.
            let window = shell.read(cx).executor.window_of(handle);
            let _ = window.update(cx, |_, window, _| window.activate_window());
            println!(
                "dropterm: window activated at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::OfferExtensionPage => {
            // The wizard's extension page (onboarding-extension R6):
            // the standing view decides under the cursor rule, and the
            // join's line reads here, at the App-level apply point.
            let facts = shell.read(cx).onboarding_facts();
            if let Some(view) = shell.read(cx).wizard_view() {
                if view.update(cx, |view, cx| {
                    view.offer(dropterm::core::onboarding::Page::GnomeExtension, facts, cx)
                }) {
                    println!("dropterm: setup wizard: the extension page joined");
                }
            } else {
                // The boot's offer, with no wizard standing, opens the
                // wizard on the page — or on the summon page, when that
                // one is still owed and comes first in the walk. The
                // line names the page that actually opened; the walks
                // grep it.
                let view = crate::onboarding::open_onboarding(
                    cx,
                    shell,
                    crate::onboarding::Origin::FirstRun,
                );
                if view.read(cx).current_page()
                    == Some(dropterm::core::onboarding::Page::GnomeExtension)
                {
                    println!("dropterm: setup wizard: opened on the extension page");
                } else {
                    println!("dropterm: setup wizard: opened");
                }
            }
        }
        Action::OpenAbout => {
            // The tray's About (about-popup spec, R1): the card is
            // shell state, built here at the App-level apply point
            // and mounted by the render — no window anywhere. The
            // show half rode the drain; this arm only opens.
            shell.update(cx, Shell::open_about);
            println!(
                "dropterm: about opened at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::FocusTerminal { handle } => {
            // The pane holds the keyboard by construction (its focus
            // handle grabs on first render inside the surface), so the
            // intent applies as the pane already standing; the row is
            // the focus decision landing.
            println!(
                "dropterm: terminal focus for {handle:?} (the pane holds the \
                 keyboard by construction) at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
    }
}

/// The `PopUp` action list's apply — the twin of the layer-shell
/// apply above (macos-surface ms-2's split; Windows joins it,
/// windows-surface task 3): the same
/// open/swap/remove/focus shapes against `WindowKind::PopUp`
/// windows, with the mac vocabulary's own simplifications — the
/// resize carries concrete pixels on both axes (no compositor-fill
/// convention exists here), and neither a measuring window nor an
/// activation ask exists (the open-time focus flag is the grant, so
/// `Action::Activate`/`Action::OpenMeasuring` are not in the
/// vocabulary at all).
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(super) fn apply_action(cx: &mut App, shell: &Entity<Shell>, action: Action) {
    match action {
        Action::OpenShaped { handle, options } => {
            // The measure-free show's direct open: no probe ever
            // existed, one surface, one map.
            reset_show_watch(cx, shell);
            open_shaped_window(cx, shell, handle, options, "popup show");
        }
        Action::SwapWindow {
            handle,
            options,
            reason,
        } => {
            let old = shell.read(cx).executor.window_of(handle);
            let _ = old.update(cx, |_, window, _| window.remove_window());
            reset_show_watch(cx, shell);
            open_shaped_window(
                cx,
                shell,
                handle,
                options,
                &format!("window swap ({reason})"),
            );
        }
        Action::Resize {
            handle,
            width,
            height,
        } => {
            let window = shell.read(cx).executor.window_of(handle);
            #[expect(
                clippy::cast_precision_loss,
                reason = "px of a <= 2^24 output share: exact in f32"
            )]
            let _ = window.update(cx, |_, window, _| {
                window.resize(gpui::Size::new(
                    gpui::px(width as f32),
                    gpui::px(height as f32),
                ));
            });
            println!(
                "dropterm: resized to {width}x{height} at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
            resize_probe(window, Some(width), height, cx);
        }
        Action::SetBounds {
            handle,
            origin,
            size,
        } => {
            // The Windows rule's whole answer (windows-surface
            // task 8): one in-place move-and-size, `SetWindowPos`
            // carrying the move and the size in one call.
            let window = shell.read(cx).executor.window_of(handle);
            set_bounds_in_place(window, origin, size, cx);
            let (x, y) = origin;
            let (w, h) = size;
            println!(
                "dropterm: bounds set to {w}x{h} at ({x},{y}) at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::Remove { handle } => {
            let window = shell.read(cx).executor.window_of(handle);
            let _ = window.update(cx, |_, window, _| window.remove_window());
            shell.update(cx, |shell, _| shell.executor.retire(handle));
            println!(
                "dropterm: surface destroyed at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::OpenAbout => {
            // The tray's About, the Linux arm's twin (windows-tray):
            // `Action` is a different enum on each side of the target
            // split, so the arm is written twice against the one card.
            // The show half rode the drain; this arm only opens.
            shell.update(cx, Shell::open_about);
            println!(
                "dropterm: about opened at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::FocusTerminal { handle } => {
            // The linux twin's row: the pane holds the keyboard by
            // construction, and on mac and Windows the open-time
            // focus flag is the grant — this row is the focus
            // decision landing.
            println!(
                "dropterm: terminal focus for {handle:?} (the pane holds the \
                 keyboard by construction) at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
    }
}

/// The Windows rule's apply: one in-place move-and-size. The `HWND`
/// is read from the live window's raw handle — the Kit's own read
/// (`native_menu/windows.rs` `hwnd_ptr`: `HasWindowHandle`, the
/// `Win32` arm, the `hwnd`) — the logical-pixel bounds are scaled to
/// the window's device pixels as the toolkit's own resize scales
/// (`to_device_pixels(scale_factor)`, gpui-pre-windows 0.3.12
/// `window.rs:658`), and one `SetWindowPos` lands the move and the
/// size in a single call, the z-order and the activation left alone.
#[cfg(target_os = "windows")]
fn set_bounds_in_place(
    window: gpui::AnyWindowHandle,
    origin: (i32, i32),
    size: (u32, u32),
    cx: &mut App,
) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};

    let _ = window.update(cx, |_, window, _| {
        let raw = HasWindowHandle::window_handle(window)
            .expect("a live window carries a raw window handle")
            .as_raw();
        let RawWindowHandle::Win32(raw) = raw else {
            panic!("the Windows drop-down's window is a Win32 window");
        };
        let hwnd = raw.hwnd.get() as windows_sys::Win32::Foundation::HWND;
        // The scaling reads the window's own factor: a `SetBounds`
        // lands within one monitor (the machine's output changes only
        // at hidden shows, which ride the open, not this arm), so the
        // window's factor is the target display's. A cross-monitor
        // `SetBounds` would need the target display's factor instead.
        #[expect(
            clippy::cast_precision_loss,
            reason = "px of a <= 2^24 display share: exact in f32"
        )]
        let device = gpui::Bounds {
            origin: gpui::point(gpui::px(origin.0 as f32), gpui::px(origin.1 as f32)),
            size: gpui::Size::new(gpui::px(size.0 as f32), gpui::px(size.1 as f32)),
        }
        .to_device_pixels(window.scale_factor());
        // SAFETY: `hwnd` is the live window's own handle, read above
        // from the window this update owns; the call moves and sizes
        // that window and touches nothing else, with the z-order and
        // activation flags left unchanged. GetLastError is read
        // before anything else can run on the thread.
        let applied = unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                device.origin.x.0,
                device.origin.y.0,
                device.size.width.0,
                device.size.height.0,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        if applied == 0 {
            // The walk's evidence hinges on `bounds set to` lines
            // naming what landed: a failed call says so, with the
            // error code, instead of letting the successor record and
            // the log claim a move that never happened.
            let error = unsafe { windows_sys::Win32::Foundation::GetLastError() };
            println!("dropterm: bounds apply failed (SetWindowPos error {error})");
        }
    });
}

/// The mac twin of the apply seam: the variant cannot occur here —
/// `popup` picks the mac rule off Windows, so no `SetBounds` is ever
/// planned — and the arm stays loud if a decision bug ever
/// contradicts that. macos alone: Linux compiles the layer-shell
/// apply, not this one.
#[cfg(target_os = "macos")]
fn set_bounds_in_place(
    _window: gpui::AnyWindowHandle,
    _origin: (i32, i32),
    _size: (u32, u32),
    _cx: &mut App,
) {
    unreachable!("SetBounds is the Windows rule's plan; the mac rule never answers one");
}

// The layer-shell show's: Linux's (windows-build, W8).
/// The measuring probe: the two-surface show's first pass. A
/// transparent full-output stretch whose granted bounds carry the
/// output's real size, reported through a slot the shell's tick
/// polls. Two timing facts shape the report: `open_window` draws once
/// before the compositor's configure arrives (the first render sees
/// the degenerate pre-configure bounds, so the probe waits for bounds
/// that grew past it), and the probe must never touch the shell from
/// inside its render — queued entity updates flush inside the
/// caller's borrow, so the report rides plain shared state instead.
#[cfg(target_os = "linux")]
pub(super) struct MeasureProbe {
    slot: Arc<Mutex<Option<(u32, u32)>>>,
    opened: Instant,
    fired: bool,
}

#[cfg(target_os = "linux")]
impl gpui::Render for MeasureProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let b = window.bounds().size;
        let granted = b.width.as_f32() > 1. && b.height.as_f32() > 1.;
        if !self.fired && granted {
            self.fired = true;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "granted logical px of an output: round keeps the compositor's size; positive by the guard above"
            )]
            let output = (
                b.width.as_f32().round().max(1.) as u32,
                b.height.as_f32().round().max(1.) as u32,
            );
            println!(
                "dropterm: measure pass granted {}x{} at +{}ms",
                output.0,
                output.1,
                self.opened.elapsed().as_millis()
            );
            if let Ok(mut slot) = self.slot.lock() {
                *slot = Some(output);
            }
        } else if !self.fired {
            // Keep frames coming until the configure lands (the
            // pre-configure draw alone never re-renders on its own).
            cx.notify();
        }
        div()
    }
}

impl Shell {
    /// The plain strategy's one inputs patch (gnome-window's
    /// plain-mode ceiling): a toplevel cannot slide itself
    /// off-screen, so an armed slide would animate content inside a
    /// static rectangle — the flag dies here, the decision layer's
    /// own gates doing the work. The config-echo refresh re-applies
    /// it — `from_config` reads the user's toggle, moot in this mode.
    pub(super) fn plain_mode_inputs(mode: Verdict, mut inputs: SurfaceInputs) -> SurfaceInputs {
        if mode.is_window_mode() {
            inputs.slide_animation_enabled = false;
        }
        inputs
    }

    /// The probe's granted-bounds slot, cloned into each measuring
    /// window this shell opens.
    // The layer-shell show's: Linux's (windows-build, W8).
    #[cfg(target_os = "linux")]
    pub(super) fn measured_slot(&self) -> Arc<Mutex<Option<(u32, u32)>>> {
        Arc::clone(&self.measured)
    }

    /// Whether this session runs in window mode: a plain toplevel the
    /// desktop places (GNOME with the Shell extension, or X11), the
    /// verdict [`Self::plain_mode_inputs`] patches and
    /// [`Self::publish_placement`] pins on. The Settings window reads
    /// it to disable the two toggles window mode pins (owner ruling,
    /// 2026-11-29).
    #[cfg_attr(not(target_os = "linux"), allow(clippy::unused_self))]
    pub(crate) fn is_window_mode(&self) -> bool {
        #[cfg(target_os = "linux")]
        return self.mode.is_window_mode();
        #[cfg(not(target_os = "linux"))]
        false
    }

    /// Whether the running verdict is the Windows drop-down
    /// (windows-surface task 11): the Settings door's third way —
    /// P53 pins the panel alone there, the slide's switch free.
    /// Linux compiles the arm and never sees the verdict (its boot
    /// picks among the layer-shell and plain windows), and mac has
    /// no mode field at all — where `self` reads nothing.
    #[cfg_attr(target_os = "macos", allow(clippy::unused_self))]
    pub(crate) fn is_windows_drop_down(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        return matches!(self.mode, Verdict::Windows);
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        false
    }

    /// Applies what the look's thread decided about the page
    /// (onboarding-extension): the thread only decides, and the
    /// decision is applied here, where a settings write and a queued
    /// window open both have the context they need.
    /// The tray's activations, mapped onto the verb queue's own
    /// actions: a tray Toggle rides the debounced funnel, a tray Quit
    /// the bypassing peel, and About arrives as the card's open
    /// action. A Toggle the click's own focus loss already
    /// satisfied is swallowed (only the tray's — a click on the icon
    /// unfocuses the surface, a forwarded verb never does).
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn drain_tray_actions(
        &mut self,
        cx: &mut Context<Self>,
        actions: &mut Vec<Action>,
        tab_verbs: &mut Vec<cli::Action>,
    ) {
        while let Ok(action) = self.tray_actions.try_recv() {
            if let Some(verb) = tray_verb(action) {
                if matches!(verb, cli::Action::Toggle)
                    && tray_toggle_swallowed(
                        &self.machine.state,
                        self.focus_loss_hide_at,
                        Instant::now(),
                    )
                {
                    println!(
                        "dropterm: tray toggle swallowed — the same click's focus loss \
                         already hid the surface at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    continue;
                }
                self.dispatch(cx, verb, actions, tab_verbs);
            } else {
                // The tray's About (about-popup spec, R3): a hidden or
                // hiding terminal is shown first — the show half every
                // tab-facing verb rides — then the card opens over it.
                // A showing terminal gains the card alone.
                if matches!(
                    self.machine.state,
                    SurfaceState::Hidden | SurfaceState::Hiding(_)
                ) {
                    self.show_intent(cx, actions);
                }
                println!(
                    "dropterm: tray about -> the card at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                // The tray is SNI on Linux and the notification area
                // on Windows; on mac the receiver drains empty and
                // this arm never runs.
                #[cfg(any(target_os = "linux", target_os = "windows"))]
                actions.push(Action::OpenAbout);
            }
        }
    }

    /// The summon key's fired events (macos-hotkey mh-3), drained
    /// beside the verbs: every event is one press of the standing
    /// chord (the manager holds only ours), and each maps onto the
    /// same dispatch funnel the forwarded verb uses — no parallel
    /// show/hide path exists to drift. Each press toggles, so a
    /// fast double-press hides again exactly as the user means it.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(super) fn hotkey_fire_tick(
        &mut self,
        cx: &mut Context<Self>,
        actions: &mut Vec<Action>,
        tab_verbs: &mut Vec<cli::Action>,
    ) {
        let Some(events) = &self.hotkey_events else {
            return;
        };
        let mut fired = 0;
        while events.try_recv().is_ok() {
            fired += 1;
        }
        for _ in 0..fired {
            println!("dropterm: the summon key fired -> toggle");
            self.dispatch(cx, cli::Action::Toggle, actions, tab_verbs);
        }
    }

    /// External config edits: coalesce every signaled change into one
    /// reload, recompute the decision inputs, and reshape the live
    /// surface if the geometry actually changed (the machine's own
    /// guards defer while a drag is armed or a slide animates).
    /// The summon key's registration attempt (macos-hotkey mh-3):
    /// the registrar applies the spec, the pure mapping lands the
    /// outcome in the drawer's state, and both sides of the verdict
    /// log loudly. Boot's first registration and every echo-driven
    /// re-registration ride this one path.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(super) fn reregister_hotkey(&mut self, spec: &str) {
        let Some(registrar) = self.hotkey_registrar.as_mut() else {
            return;
        };
        let outcome = registrar.apply(spec);
        self.hotkey_state = dropterm::core::hotkey::registration_state(spec, &outcome);
        match outcome {
            Ok(()) => {
                self.hotkey_applied = Some(spec.to_string());
                println!("dropterm: summon hotkey registered: {spec}");
            }
            Err(reason) => {
                println!("dropterm: summon hotkey refused ({spec}): {reason}");
            }
        }
    }

    /// The toggle-dump trace (`DROPTERM_TOGGLE_DEBUG`): the active
    /// pane's visible grid at every accepted surface action — the
    /// prompt-duplication repro's missing half. The log the app
    /// already writes narrates what it drove (each pane resize with
    /// its grid); this narrates what the shell did with it —
    /// duplicated prompts present in the dump arrived through the
    /// PTY (grid-side), prompts seen on screen but absent from the
    /// dump are a paint-side artifact. Appended to
    /// /tmp/dropterm-toggle.log and echoed to stdout, one walk's
    /// evidence per file — the process's first dump truncates the log
    /// (ra-1), so the append never accumulates across runs.
    pub(super) fn dump_visible_grid(&self, label: &str, cx: &Context<Self>) {
        // The trace's own bound (ra-1): the process's first dump
        // truncates the log, later dumps append — the append-per-dump
        // growth never crosses runs.
        static LOG_FRESH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        if std::env::var_os("DROPTERM_TOGGLE_DEBUG").is_none() {
            return;
        }
        let ms = self.boot.elapsed().as_millis();
        let block = match self.active_pane() {
            Some(pane) => {
                use std::fmt::Write as _;
                let rows = pane.read(cx).visible_rows();
                let mut block = format!(
                    "dropterm: toggle-dump {label} at +{ms}ms — {} rows",
                    rows.len()
                );
                for (n, row) in rows.iter().enumerate() {
                    let _ = write!(block, "\n  {n:>3}| {row}");
                }
                block
            }
            None => format!("dropterm: toggle-dump {label} at +{ms}ms — no pane yet"),
        };
        println!("{block}");
        let reset = LOG_FRESH.swap(false, std::sync::atomic::Ordering::Relaxed);
        let _ = Self::append_toggle_dump(
            std::path::Path::new("/tmp/dropterm-toggle.log"),
            reset,
            &block,
        );
    }

    /// The toggle log's one bound (resource-audit ra-1): `reset`
    /// truncates before the append — the env-gated trace appends per
    /// dump by design, and the process's first dump starting the file
    /// fresh keeps it one session's evidence, never a cross-run
    /// accumulation.
    pub(super) fn append_toggle_dump(
        path: &std::path::Path,
        reset: bool,
        block: &str,
    ) -> std::io::Result<()> {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(!reset)
            .truncate(reset)
            .open(path)?;
        writeln!(file, "{block}")
    }

    /// The show-from-hidden's aim (windows-surface task 9, P52): the
    /// display list is read again into the executor, the cursor's
    /// display picked — the monitor the mouse is on — and the
    /// machine's retained output set to its usable size, so
    /// `decide_show`'s intent carries it and `display_for` opens
    /// there. A failed cursor read falls back to the primary; an
    /// empty list is boot's business (it quits) and leaves the
    /// retained output alone. A mid-slide reversal keeps its live
    /// window and never runs this (plan decision).
    #[cfg(target_os = "windows")]
    pub(super) fn aim_show_at_cursor(&mut self, cx: &Context<Self>) {
        let areas = crate::executor::popup::display_areas(cx);
        let whole: Vec<gpui::Bounds<gpui::Pixels>> = cx
            .displays()
            .iter()
            .map(|display| display.bounds())
            .collect();
        let point = crate::executor::windows::cursor_point();
        let index = point.map_or(0, |point| {
            crate::executor::windows::display_under_the_point(point, &whole)
        });
        let Some(picked) = areas.get(index) else {
            return;
        };
        println!(
            "dropterm: popup backend: show aims at display {index} (usable {:?})",
            picked.usable.size
        );
        let output = picked.usable.size;
        // The picked display seeds FIRST (windows-surface review fix
        // 3): `display_for` opens on the first display whose usable
        // size matches the retained output, and two monitors of one
        // size are a real desk — with the picked one ahead of its
        // twin, the first match is the monitor the mouse is on, at
        // any pair of sizes.
        let ordered = std::iter::once(*picked)
            .chain(areas.iter().filter(|area| area.id != picked.id).copied())
            .collect();
        self.executor.set_displays(ordered);
        self.machine.output_size = Some(output);
    }

    /// The show half every tab-facing verb rides (the libcosmic
    /// `show_intent_surface`): show-from-hidden, a mid-slide-out
    /// reversal on the live surface, and nothing while already on its
    /// way — the machine's own guards decide.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    #[cfg_attr(
        not(target_os = "windows"),
        expect(
            unused_variables,
            reason = "the aim is the Windows arm's (windows-surface task 9); Linux and mac read no display list on the show path"
        )
    )]
    pub(super) fn show_intent(&mut self, cx: &Context<Self>, actions: &mut Vec<Action>) {
        match self.machine.state {
            SurfaceState::Hidden => {
                // The aim (windows-surface task 9, P52): before the
                // decision, the monitor the mouse is on — the display
                // list read fresh, the cursor's display picked, the
                // machine's retained output set to its usable size.
                #[cfg(target_os = "windows")]
                self.aim_show_at_cursor(cx);
                let intents = self.machine.decide_show(self.inputs);
                self.execute_into(intents, actions);
            }
            // A mid-slide reversal: the live surface is reused, the
            // slide re-targets `In`, and the keyboard re-holds at the
            // resolved mode — task 3's wire, served.
            SurfaceState::Hiding(handle) => {
                let intents = self.machine.decide_reverse_show(handle, self.inputs);
                self.execute_into(intents, actions);
            }
            // Already shown or on its way: the decision layer's own
            // guards leave these with nothing.
            SurfaceState::Measuring(_) | SurfaceState::Shown(_) => {}
        }
        self.publish_phase();
    }

    /// The measuring window's granted bounds: the output's real size,
    /// read off the surface the compositor just configured — never
    /// `cx.displays()`, so fractional outputs mis-size nothing. Runs
    /// the first-configure decision and lands the shaped window.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn measured(&mut self, output: (u32, u32), actions: &mut Vec<Action>) {
        println!(
            "dropterm: measuring window granted {}x{} at +{}ms — pass 1 complete",
            output.0,
            output.1,
            self.boot.elapsed().as_millis()
        );
        let intents = self.machine.decide_configure(output, self.inputs);
        self.execute_into(intents, actions);
        self.publish_phase();
    }

    /// Executes intents through the GPUI executor, logging each intent
    /// row (the wire evidence the walks read) and collecting the
    /// actions for the tick to apply.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn execute_into(
        &mut self,
        intents: Vec<dropterm::core::intent::SurfaceIntent>,
        actions: &mut Vec<Action>,
    ) {
        for intent in intents {
            println!(
                "dropterm: surface intent {intent:?} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            actions.extend(self.executor.execute(intent));
        }
    }
}
