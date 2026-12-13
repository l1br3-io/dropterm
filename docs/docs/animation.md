---
title: Slide animation
sidebar_label: Slide animation
hide_title: true
description: "The 150 ms slide and its reversal rules, on layer-shell desktops, GNOME, and Windows."
---
# Slide animation

When the slide is on, showing and hiding the terminal slides the whole drawer in from, and back out toward, the screen edge it is anchored to, over about 150 milliseconds. It is pure movement - no fade - and the drawer never changes size mid-slide.

You toggle it with `slide_animation_enabled` (default `false`; the switch is in the Dropdown section on the General page of [Settings](settings.md)): `true` opts into the slide, and `false` keeps show and hide instant.

The rules the slide follows everywhere:

- The window's size never changes during the slide; only the content's painted position moves.
- Toggling the animation mid-slide reverses the slide from wherever the content stands. Nothing teleports; nothing is dropped or queued.
- Your session keeps running throughout. The keyboard stays with the drawer while it slides, and on a hide, focus returns to your work as soon as the slide completes.
- A hide arriving within the show's first moments skips the slide: the drawer vanishes at once instead of sliding back out.

## On layer-shell desktops

On COSMIC or sway, the drawer is everything you see - terminal, tab bar when one is shown, grab bar, its 1 px frame - sliding as one window over the desktop. It travels in with an ease-out curve and back out with an ease-in, and the vacated area shows the desktop through while it moves.

## On GNOME

With the bundled [Shell extension](known-issues.md) switched on (experimental), the terminal is an ordinary window the extension places at your chosen edge, above other windows and on every workspace. **The terminal does not slide there.** That is a limitation of window mode on GNOME, documented rather than worked around ([known issues](known-issues.md)): the terminal appears and leaves at once, resting inside the work area below the top bar, and the extension skips GNOME's own scale-and-fade while the toggle is off.

The **Slide animation** switch in Settings is disabled on GNOME and always reads off, and `respect_panel` is pinned on there: the panel is always respected. On a layer-shell desktop neither pin exists, and the switch behaves normally.

The [D-Bus contract](dbus.md)'s `SlideAnimationEnabled` keeps its shape: it says whether the extension should animate a window's show and hide, and in window mode the answer is always `false`. Where GNOME animates no window at all - a software-rendered session, VNC, a remote desktop, the accessibility setting - nothing animates anyway ([known issues](known-issues.md)).

## On Windows

The slide runs inside the window exactly as on layer-shell desktops: the drop-down is a transparent canvas the size of the resting drawer, and the content's painted offset carries the travel while the window never moves. `slide_animation_enabled` (default `false`) opts in, and a toggle arriving mid-slide reverses it, the same rules as everywhere else.

Where to read more: the toggle's row in [configuration](configuration.md#behavior-toggles), the switch on the General page of [Settings](settings.md), the GNOME limitations in [known issues](known-issues.md), and the D-Bus member `SlideAnimationEnabled` in [the contract](dbus.md).
