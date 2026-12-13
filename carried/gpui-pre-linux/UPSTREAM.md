# The carry: gpui-pre-linux 0.3.12 + Zed PR #61368's layer-shell zero-size fix

This carry (`carried/gpui-pre-linux`) is `gpui-pre-linux` 0.3.12
exactly as published on crates.io, with one file patched:
`src/linux/wayland/window.rs` carries Zed [PR #61368] (merged
2026-12-07 as commit `20c5486`), keeping zero-valued Wayland
layer-shell protocol requests separate from the internal drawable size.

## What it fixes

Opening a Wayland layer-shell surface with a compositor-assigned zero
dimension (`0x0` for DropTerm's measuring probe, or `0xH` for a
full-width drawer anchored `LEFT | RIGHT`) fails at any display scale
other than 100% (1.0), including 125% fractional scaling:

1. `WaylandWindowState::new` initialized `bounds` to `options.bounds`
   (`0x0` or `0xH`) and `scale` to `1.0`.
2. On compositors that send `wp_fractional_scale_v1.preferred_scale`
   before the first `zwlr_layer_surface_v1.configure`, `set_size_and_scale`
   saw `scale != 1.0` and called `wp_viewport.set_destination(0, 0)` (or
   `(0, H)`).
3. Per the Wayland viewporter protocol, any zero destination dimension
   raises a fatal `wp_viewport::Error::BadValue`, and the compositor
   closes the client's Wayland connection.
4. On DropTerm's measuring-show swap, the subsequent `open_window` for
   the shaped surface queried Vulkan surface capabilities against the
   terminated `wl_display` and failed with:
   `Adapter ... is not compatible with the display surface for this window.`
5. In addition, `WaylandSurfaceState::set_geometry` previously wrote the
   configured pixel size back via `layer_surface.set_size`, overwriting
   compositor-assigned zero dimensions after the first configure.

PR #61368 preserves zero dimensions in `zwlr_layer_surface_v1.set_size`,
floors the internal layer-shell drawable bounds at `1.0` until the first
configure arrives, stops `set_geometry` from overwriting layer-shell size
requests, and waits for configure on runtime layer-shell resizes.

## Upstream

- [Zed PR #61368](https://github.com/zed-industries/zed/pull/61368)
  — merged 2026-12-07 (`20c5486`).
- [longbridge/gpui-fast#173](https://github.com/longbridge/gpui-fast/pull/173)
  — confirms the same `wp_viewport.set_destination(0, ...)` `BadValue`
  disconnect on `cosmic-comp` and `sway`.

## Why not bump gpui-pre itself

`gpui-component` 0.9.1 (the Kit pin in `dropterm/Cargo.toml`) exact-pins
the `gpui-pre` 0.3.12 crate set, which predates PR #61368 (snapshot of
`zed@d2a4fb6`). `[patch.crates-io]` cannot widen an exact version pin, so
this carry applies the merged upstream patch directly to the 0.3.12
sources.

## Checking it (owner-run walk)

On a Wayland layer-shell session (COSMIC or sway):
1. Set display scale to 125% (or another non-100% scale) and launch or
   toggle DropTerm; the measuring pass and shaped drawer must open with
   no `wp_viewport` protocol error and no Vulkan adapter compatibility
   failure.
2. Switch scale live between 100% and 125%, then hide and toggle again;
   the drawer must re-measure and open sized for the new scale.

## Retirement

Once DropTerm's Kit/GPUI bump moves onto a `gpui-pre` release carrying
Zed commit `20c5486` (`gpui-pre` after 2026-12-07), delete
`carried/gpui-pre-linux/`, remove its `exclude` and `[patch.crates-io]`
entries in the root `Cargo.toml`, and remove the drift-gate test in
`dropterm/src/main.rs`.

[PR #61368]: https://github.com/zed-industries/zed/pull/61368
