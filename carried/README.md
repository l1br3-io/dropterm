# Carried patches

Private source copies that replace a published crate through the root
manifest's `[patch.crates-io]` — never public forks. The ledger, the
upgrade ritual, and the verification every bump re-runs live in
[docs/docs/development.md](../docs/docs/development.md)'s carried-patches
section.

| Copy | Replaces | The change |
|---|---|---|
| `gpui-component/` | gpui-component 0.9.1 | one const: the Linux `SHADOW_SIZE` in `src/window_border.rs` zeroed, so a Client-decorated layer surface negotiates its configured size instead of 2×20 px larger |
| `accesskit-macos/` | accesskit_macos 0.26.3 | one file: AccessKit PR #835's `src/subclass.rs` — the adapter `Drop` no longer un-subclasses a content view AppKit's Touch Bar support has KVO-subclassed, ending the macOS `_NSTouchBarFinderObservation` SIGABRT (mechanism and the owner-run walk: `accesskit-macos/UPSTREAM.md`) |
