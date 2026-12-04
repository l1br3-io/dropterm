---
title: Slide animation
sidebar_label: Slide animation
hide_title: true
description: "The 150 ms slide and its reversal rules, on layer-shell desktops and on GNOME."
---
# Slide animation

Showing and hiding slide the whole drawer in from, and back out toward, the
anchored screen edge over about 150 ms - pure translation, deliberately cheap
for the compositor.

On a layer-shell desktop the drawer is everything you see - terminal, tab bar
when one is shown, grab bar, its 1 px frame - sliding as one window over the
desktop. The surface is a transparent canvas the size of the resting drawer,
and the drawer carries all of its own paint, so the vacated area shows through
while it travels. Cubic ease-out curve on the way in, ease-in on the way out,
no fade. Toggle with `slide_animation_enabled` (default `false`, the Dropdown
page of the [Settings](settings.md)): `true` opts into the slide, `false`
keeps show/hide instant. Either way the surface's geometry never changes
during the animation - only the content's painted offset does - so the
compositor sees no resize traffic. A toggle arriving mid-animation reverses
the slide from wherever the content stands - nothing teleports, nothing is
dropped or queued. PTYs keep running throughout: keyboard focus stays with
the drawer and is released at the completion destroy, the surface dying with
it. A hide that catches the surface still measuring (a toggle within the
show's measuring window) skips the animation and destroys immediately.

## On GNOME

With the bundled [Shell extension](known-issues.md) switched on
(experimental), the terminal is an ordinary window the extension places at
its `edge`, above other windows and on every workspace. **The terminal does
not slide there.** A Debian 13 machine (GNOME 48, Wayland, 2026-11-29)
showed no animation: "there is no animation, it always below the panel". The
missing slide is a limitation of window mode on GNOME, documented rather than
worked around ([known issues](known-issues.md)). DropTerm serves the toggle
as off there, the extension skips GNOME's own scale-and-fade with it, and the
terminal appears and leaves at once, resting inside the work area below the
top bar. The **Slide animation** switch in Settings is disabled on GNOME and
always reads off; `respect_panel` is pinned on there the same way, the panel
always respected. On a layer-shell desktop (COSMIC, sway) neither pin exists
and the switch behaves as before.

The [D-Bus contract](dbus.md)'s `SlideAnimationEnabled` keeps its shape: it
says whether the extension should animate a window's show and hide, and
window mode's answer is always `false`. GNOME's own animation rules stand
besides the pin - where GNOME animates no window (a software-rendered
session, VNC, a remote desktop, the accessibility setting), nothing animates
anyway ([known issues](known-issues.md)).

## On Windows

The app draws the slide inside the window, as on layer-shell desktops: the
drop-down is a transparent canvas the size of the resting drawer, and the
drawer's painted offset carries the travel while the window itself never
moves during the animation. `slide_animation_enabled` (default `false`) opts
in; a toggle arriving mid-animation reverses the slide from wherever the
content stands, the same rules any slide follows.

The toggle's row is [configuration](configuration.md#behavior-toggles)' and the switch lives on the Dropdown page of [Settings](settings.md); the GNOME limitations' rows are [known issues](known-issues.md)'; the D-Bus member is [the contract](dbus.md)'s `SlideAnimationEnabled`.
