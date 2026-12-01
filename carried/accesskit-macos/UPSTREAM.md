# The carry: accesskit_macos 0.26.3 + AccessKit PR #835's subclass fix

This carry (`carried/accesskit-macos`) is accesskit_macos 0.26.3
exactly as published on crates.io, with one file replaced:
`src/subclass.rs` is AccessKit [PR #835]'s — applied as it is to the
0.26.3 sources, which leaves it byte for byte the same as 0.27.2's
`src/subclass.rs` (verified 2026-11-30 against the 0.27.2 crate). The
PR's new tests and manifest dev-deps are not carried.

## What it fixes

The macOS crash the owner's first `just dev` walks hit: ~18 s after
launch, `dropterm-dev-image` aborts (SIGABRT) from an uncaught
AppKit exception on the main thread —

    NSRangeException: Cannot remove an observer <_NSTouchBarFinderObservation 0x…>
    for the key path "nextResponder" from <NSView 0x…> because it is not
    registered as an observer.

with the throw inside AppKit's display-cycle flush
(`-_NSTouchBarFinderObservation invalidate` →
`removeObserver:forKeyPath:context:` → `NSDisplayCycleFlush` →
`CA::Transaction::commit` → `-[NSApplication run]`) and no
application frame anywhere in the backtrace.

The mechanism: both of gpui-pre's macOS backends attach an
`accesskit_macos::SubclassingAdapter` to each window's content view,
which subclasses the view at runtime. AppKit's Touch Bar support
KVO-observes the key window's responders (`nextResponder`), and KVO
subclasses that subclass in turn. When a window goes away, GPUI
drops the adapter, and 0.26.3's `Drop` sets the view's class back
unconditionally — taking KVO's subclass with it while its observers
are still registered. The Touch Bar finder's next update tries to
let go of them and AppKit throws; nothing catches it; the app dies.
The fix (`Drop` checks `object_getClass` and leaves the class alone
when KVO has subclassed ours, freeing only AccessKit's state) is
exactly PR #835, released in accesskit_macos 0.27.2.

## Upstream

- [AccessKit issue #823](https://github.com/accesskit/accesskit/issues/823)
  — the same crash and analysis.
- [AccessKit PR #835](https://github.com/accesskit/accesskit/pull/835)
  — the fix (merged 2026-10-23), released in accesskit_macos 0.27.2.
- [gpui-kit issue #3192](https://github.com/longbridge/gpui-kit/issues/3192)
  — the same exception on the same pin's mac backend.
- [Zed issue #64819](https://github.com/zed-industries/zed/issues/64819)
  / [PR #65186](https://github.com/zed-industries/zed/pull/65186)
  report and fix it the other way (dropping the dynamic subclass
  altogether).

## Why not 0.27.2 itself

gpui-pre-macos 0.3.12 (our pin, via gpui-pre =0.3.12) requires
`accesskit_macos = "0.26"` and `accesskit = "0.24"`, and 0.27.2 is
built against accesskit 0.25's types. `[patch]` cannot widen a
requirement (pointed at 0.27.2, Cargo says the patch was not used),
and 0.27.2 numbered 0.26 does not compile: GPUI's `TreeUpdate`,
`ActivationHandler` and `ActionHandler` are accesskit 0.24's types.
The carry is therefore the patch — the published 0.26.3 sources
plus the one released fix.

## Checking it (owner-run walk)

Xcode's Touch Bar simulator makes AppKit treat every app as on a
Touch Bar Mac, no hardware needed: Window → Touch Bar → Show Touch
Bar (⇧⌘8). With it showing: toggle the drop-down (show/hide) a few
dozen times, then quit; the run must exit cleanly (exit 0) instead
of dying on the exception above. The pre-fix build is worth one
round under the same walk to see the crash it replaces.

## Retirement

Once gpui-pre's mac backend depends on accesskit_macos 0.27.2 or
later (or stops using `SubclassingAdapter`), delete this directory
and its `[patch.crates-io]` line in the root manifest. If a future
gpui-pre bump moves to another 0.26.x, Cargo reports the patch as
not used: re-copy from that version and re-apply the PR's
`src/subclass.rs`.

[PR #835]: https://github.com/accesskit/accesskit/pull/835
