---
title: Known issues
sidebar_label: Known issues
hide_title: true
description: "The rough edges, with upstream links."
redirect_from:
  - /known-issues/
---

# Known issues

DropTerm's rough edges, each with the upstream link where it is tracked. Rows marked *carried* predate the GPUI cutover and describe the pin's behavior. The manual checklist's rows re-verify them on the shipped binary.

- **Fractional output scales on COSMIC (carried, this pin)** - nothing visibly lands on screen at a fractional scale. Integer-scale outputs (and sway at any scale) are unaffected. Recorded in [gpui-spike](research/gpui-spike.md).
- **Clipboard on a hide/show cycle** - copies and pastes survive the cycle. The one loss is the compositor dropping a clipboard offer when its output goes away (a monitor dropping off its link while asleep), and that copy is lost.
- **The paste cache is capped, not swept** - pasted images land in `~/.cache/dropterm/paste/`, owner-only (`0600`), and stay until the cap trims the oldest pastes past 256 MiB - the newest paste is never the one evicted. An image over 32 MiB is refused before it lands.
- **macOS: the data-control clipboard roads are honest no-ops** - an OSC 52 store from an unfocused or hidden tab, the middle-click primary selection, and image copy/paste are deliberate no-ops on mac. The focused copy/paste path works, both directions.
- **macOS: the grab-bar drag settles at release on both edges** - the drawer's height applies once, at release. The drag does not resize live.
- **Decoded inline images cap at 320 MiB per tab, not globally** - a tab carrying image output holds up to 320 MiB decoded, so several image tabs scale with the count. Recorded in [the audit](research/resource-audit.md).
- **A same-session verb flood can grow unbounded tabs** - a burst of `new-tab` verbs coalesces to about 6.7 per second (100 verbs land 3 tabs), and nothing caps the tab count over time: a script on your session bus keeps adding tabs. Closing tabs is the remedy. Recorded in [the audit](research/resource-audit.md).
- **A huge config file is read whole** - each config file is parsed in full, no size ceiling. A multi-gigabyte `config.ron` is yours to plant and yours to wait for.
- **Daily-session RAM growth: attribution open** - the known wide-glyph reflow bomb is fixed. An always-on sampler watches for a second, slower vector - its curve on a normal day is the verdict ([memory diagnostics](memory-diagnostics.md)).
- **The chips' glyphs owe the font** - a chip glyph your font lacks falls back to the text system: a slightly mismatched style at worst, tofu the rare case. A plugin replacing a chip brings its own.
- **Hiding a layer surface** - the drop-down hides by destroying its layer surface and builds a fresh one on the next show, sidestepping a compositor-connection-drop bug other layer-shell clients have hit on cosmic-comp ([cosmic-comp#2159](https://github.com/pop-os/cosmic-comp/issues/2159)).
- **A fractional scale step that keeps the same integer `wl_output` scale while hidden (for example 125% to 150%) sizes the next show from the old output** - monitor changes, resolution changes, and scale switches that cross an integer `wl_output` step (such as 100% to 125%) invalidate the cached output so the next show re-measures automatically. Steps that leave the integer `wl_output` scale unchanged (both 125% and 150% report integer scale 2) emit no `wl_output` bounds change and still need a restart to re-measure.
- **Custom shortcuts with Shift** - some Shift-modified custom shortcuts can fail to fire on COSMIC ([cosmic-epoch#2481](https://github.com/pop-os/cosmic-epoch/issues/2481)). Prefer an unshifted key such as `F12` for the toggle shortcut.
- **The Kit's debug inspector owns `Ctrl+Shift+I` in every debug build** - debug builds only: the pane intercepts the kit's chord so Settings keeps working, and a release build compiles the inspector out entirely.
- **Modifier desync after heavy toggling (carried)** - heavy hide/show churn can split a key's modifier flags from its text: a Ctrl+C arrives while the flags claim no Ctrl. A fresh press-and-release of Ctrl resyncs them. A new tab broken the same way means the desync is real - if the new tab's Ctrl+C works, the foreground program left its PTY in raw mode.
- **No GlobalShortcuts portal** - COSMIC has no XDG `GlobalShortcuts` portal, so DropTerm cannot register its own hotkey - it must be bound as a COSMIC custom shortcut (the row above).
- **No Flatpak packaging** - cosmic-comp exposes no layer-shell to sandboxed clients, so a true drop-down terminal isn't possible in a sandbox. Not planned until COSMIC exposes those protocols.
- **No layer-shell, no drop-down (window mode instead)** - GNOME, X11, and Flatpak sessions have no layer-shell: DropTerm starts in **window mode**, a normal terminal window the same shortcut and verbs summon. Experimental - none of the drop-down's shape: no edge anchoring, no keep-above, no hiding from the overview or Alt-Tab. On GNOME the bundled Shell extension gives the window the edge placement and keep-above back, with the slide unsupported and two settings pinned there (the rows below). The window may need one click before it takes the keyboard. A session naming no display server at all refuses to start with an error pointing here. COSMIC and sway are unaffected.
- **On GNOME the terminal window is still listed while it is shown** - the Shell extension places the window but cannot take it out of GNOME's window lists: while shown, Alt-Tab carries it. Nothing is listed while hidden.
- **On GNOME, log out and back in after installing or upgrading** - GNOME's Shell reads its extensions directory once per session: a freshly installed extension is invisible and an upgraded one keeps running the old copy until the next login.
- **On GNOME the terminal does not slide, and the Slide animation switch is pinned off** - the walk saw no animation. The switch is disabled and always reads off there, and the terminal appears and leaves at once ([animation](animation.md)). GNOME switches every animation off itself for software rendering, VNC, remote desktop, and its accessibility setting.
- **In window mode `respect_panel` has no effect, and on GNOME the panel is always respected** - the GNOME extension keeps the terminal inside the work area and X11's window manager places the window, so the switch is disabled and reads on there. A hand-written `respect_panel: false` changes nothing on those desktops. On COSMIC and sway it behaves as before ([configuration](configuration.md#layer-focus-and-panels)).
- **Window mode on X11: three accepted behaviors** - a `width_percent` 100 window spans every monitor. An `opacity` below 100 needs a running compositor. With focus-follows-mouse and `hide_on_focus_loss` on, the window hides when the pointer leaves it ([configuration](configuration.md)).
- **Copy image does not work on X11** - GPUI's X11 clipboard writes text only: **Copy image** says so in one log line and copies nothing. **Copy path** still works.
- **A paste on X11 can hold the window for up to 4 seconds** - X11 has no background clipboard read: a hung clipboard owner holds the paste, and the window with it, for up to 4 seconds, and the paste then ends with nothing pasted.
- **Windows: the drop-down is a `PopUp` tool window** - no frame, above other windows, no taskbar button, no Alt-Tab entry; it drops from the edge of the work area, opens on the monitor the mouse is on, and takes the keyboard the moment it shows.
- **On Windows the taskbar is always kept clear** - the terminal never covers the taskbar, whatever `respect_panel` says.
- **On Windows normal windows and borderless fullscreen are covered; true exclusive fullscreen is not** - a fullscreen game or video owns the whole screen and the drop-down stays behind it - a known limit, documented rather than worked around.
- **On Windows a taken summon key registers nothing** - DropTerm logs the refusal and the **Summon hotkey** field says so beneath the input. Nothing registers until a free chord is picked there. `dropterm.exe toggle` and the tray icon keep working either way.
- **Windows: cmd and Git Bash start without the extras (by design - PowerShell and WSL carry them)** - neither integrates: no prompt marks, no exit verdicts on the command chip, no folder inheritance, no history seeding, no still-running warning.
- **No generated suggestions in a WSL tab (by design)** - a WSL tab suggests from its own seeded history and the typed line alone ([autosuggestions](autosuggestions.md)).
- **A WSL distribution whose name carries spaces lists no row** - the dropdown leaves it out rather than offering a pick it cannot honor. Name distributions without spaces and they list.
- **On Windows the RAM figure stays dashed and the memory log is not written** - the memory engine reads `/proc`, which does not exist on Windows ([memory diagnostics](memory-diagnostics.md)).
- **Windows: the installer and the program are unsigned** - the first run meets Windows' "Windows protected your PC" warning: choose **More info**, then **Run anyway**.
- **Windows: cmd.exe does not wait for `dropterm.exe`** - a release build is a GUI program. Write `start /wait dropterm.exe --is-visible` there and the script waits. PowerShell waits when it captures the output.
