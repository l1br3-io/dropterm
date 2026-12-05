---
title: Plugin gallery
sidebar_label: Plugin Gallery
hide_title: true
description: "The example plugins drawn as pictures: one figure per plugin, showing the surface it takes - the chips band, the rail, a band of your own, a filled tab, a dialog, a notification, and a style sheet."
---
# Plugin gallery

Each example plugin is drawn the way it looks. The examples live in the repository, under [`plugin-kit/examples/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples). To run one, add it to your `plugins/` dir - copy the folder in yourself, or install it straight from GitHub:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/paste-uptime
```

Every figure is the same DropTerm window, with the plugin's surface as the one lit part in its colors. Every visible string comes from the plugin's source. All twenty-one examples are drawn here, and the shipped core chips and core labels too.

:::warning
Settings' Plugins page lists a plugin only when its manifest declares something for it - a settings row (an entry in `settings[]`, see [Settings rows](plugin-manifest.md#settings-rows)), an offered profile, or a permission. Most of the examples here declare none, so a plugin can work exactly as drawn and still never appear on that page.
:::

## paste-uptime — a chord that types

![The DropTerm window with paste-uptime's chord result: the system uptime typed at the prompt as if entered by hand, up 2 weeks, 3 days, 4 hours, 51 minutes.](../static/docs/assets/figures/paste-uptime.svg)
![The DropTerm window with paste-uptime's chord result: the system uptime typed at the prompt as if entered by hand, up 2 weeks, 3 days, 4 hours, 51 minutes.](../static/docs/assets/figures/paste-uptime-light.svg)

Bind **paste-uptime** to a chord and the system uptime lands in the pane as if you typed it - `uptime -p`'s line, then a newline, and the command runs.

Example: [`plugin-kit/examples/paste-uptime/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/paste-uptime) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/paste-uptime/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/paste-uptime
```

## selection-tools — menu rows on the selection

![The DropTerm window with the selection-tools plugin's context menu open over a selected line: the rows Upper case and Lower case standing above Settings… behind their own divider.](../static/docs/assets/figures/selection-tools.svg)
![The DropTerm window with the selection-tools plugin's context menu open over a selected line: the rows Upper case and Lower case standing above Settings… behind their own divider.](../static/docs/assets/figures/selection-tools-light.svg)

Select text and right-click: **Upper case** and **Lower case** stand above **Settings…** behind their own divider. Picking one pastes the selection re-cased and flattened, as if typed.

Example: [`plugin-kit/examples/selection-tools/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/selection-tools) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/selection-tools/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/selection-tools
```

## pomodoro — a focus chip

![The DropTerm window with the pomodoro plugin's chip in the chips band: a red ◐ 24:59 counting down between the git branch chip and the clock.](../static/docs/assets/figures/pomodoro.svg)
![The DropTerm window with the pomodoro plugin's chip in the chips band: a red ◐ 24:59 counting down between the git branch chip and the clock.](../static/docs/assets/figures/pomodoro-light.svg)

Run *Start a 25-minute focus timer* and a `◐ 25:00` chip counts down in the chips band, beside the clock. At zero a dialog says *25 minutes are up. Take a break.* Click the chip any time to stop it, and it disappears.

Example: [`plugin-kit/examples/pomodoro/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/pomodoro) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/pomodoro/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/pomodoro
```

## deploy-where — a pick dialog

![The DropTerm window with the deploy-where plugin's pick dialog over the pane: the title Deploy where? above two rows, Staging highlighted in the accent color and Production in red.](../static/docs/assets/figures/deploy-where.svg)
![The DropTerm window with the deploy-where plugin's pick dialog over the pane: the title Deploy where? above two rows, Staging highlighted in the accent color and Production in red.](../static/docs/assets/figures/deploy-where-light.svg)

A pick dialog asks *Deploy where?*: Staging, or Production in the danger class. Up/Down move the highlight, Enter or a click picks - and the shared `dropterm:` log gains one line, `deploy-where: picked staging`.

Example: [`plugin-kit/examples/deploy-where/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/deploy-where) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/deploy-where/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/deploy-where
```

## remote-chip — the ssh chip

![The DropTerm window with the remote-chip plugin's chip in the chips band: ⇅ somewhere, the pane's SSH destination, sitting between the last-command chip and the clock.](../static/docs/assets/figures/remote-chip.svg)
![The DropTerm window with the remote-chip plugin's chip in the chips band: ⇅ somewhere, the pane's SSH destination, sitting between the last-command chip and the clock.](../static/docs/assets/figures/remote-chip-light.svg)

SSH somewhere and a `⇅ somewhere` chip appears in the chips band. Click it to copy the destination. When you are local, no chip appears. Exit the session and the chip is gone.

Example: [`plugin-kit/examples/remote-chip/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/remote-chip) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/remote-chip/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/remote-chip
```

## clipboard-history — clips in the rail

![The DropTerm window with the clipboard-history plugin's Clipboard section in the right rail: three copied lines, newest first, any of which a click puts back on the clipboard.](../static/docs/assets/figures/clipboard-history.svg)
![The DropTerm window with the clipboard-history plugin's Clipboard section in the right rail: three copied lines, newest first, any of which a click puts back on the clipboard.](../static/docs/assets/figures/clipboard-history-light.svg)

The **Clipboard** section in the right rail: every text copy lands as a row, newest first. Click a row to put that clip back on the clipboard. *Entries to keep* is a settings row - default 10, clamped to 1..50.

Example: [`plugin-kit/examples/clipboard-history/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/clipboard-history) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/clipboard-history/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/clipboard-history
```

## tasks-panel — a rail of tasks

![The DropTerm window with the tasks-panel plugin's Tasks section in the right rail: a Filter field, one open task with an open-circle icon, and one done task in green with a filled-circle icon.](../static/docs/assets/figures/tasks-panel.svg)
![The DropTerm window with the tasks-panel plugin's Tasks section in the right rail: a Filter field, one open task with an open-circle icon, and one done task in green with a filled-circle icon.](../static/docs/assets/figures/tasks-panel-light.svg)

A task list in the right rail: type in the `Filter…` field to narrow it, click a task to turn it green with a `◉`, click again to reopen it, and add more from the *New task* dialog.

Example: [`plugin-kit/examples/tasks-panel/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tasks-panel) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tasks-panel/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tasks-panel
```

## deploy-panel — a floating panel

![The DropTerm window with the deploy-panel plugin's Deploy panel floated as a titled window.](../static/docs/assets/figures/deploy-panel.svg)
![The DropTerm window with the deploy-panel plugin's Deploy panel floated as a titled window.](../static/docs/assets/figures/deploy-panel-light.svg)

A declared Panel titled **Deploy**: pick it under *Plugin panels* in the palette and it pops out as a titled window inside the drop-down - drag it where you like, and `deploy-dock` puts it back in the right rail.

Example: [`plugin-kit/examples/deploy-panel/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/deploy-panel) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/deploy-panel/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/deploy-panel
```

## deploy-progress — a progress chip

![The DropTerm window with the deploy-progress plugin running: its percentage chip and the rail's Deploy section.](../static/docs/assets/figures/deploy-progress.svg)
![The DropTerm window with the deploy-progress plugin running: its percentage chip and the rail's Deploy section.](../static/docs/assets/figures/deploy-progress-light.svg)

Run *Start a 10-step demo deploy* and the chip `◐ Deploying <n>%` leads the chips band, climbing once a second, while the rail's **Deploy** section counts the steps. Click the chip to cancel. At ten, the section flashes **Deployed. 10 of 10 steps.**

Example: [`plugin-kit/examples/deploy-progress/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/deploy-progress) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/deploy-progress/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/deploy-progress
```

## build-log — a log in the rail

![The DropTerm window with the build-log plugin's build section in the right rail: a start stamp, the machine's facts from uname and uptime, and the done line, one row per streamed line.](../static/docs/assets/figures/build-log.svg)
![The DropTerm window with the build-log plugin's build section in the right rail: a start stamp, the machine's facts from uname and uptime, and the done line, one row per streamed line.](../static/docs/assets/figures/build-log-light.svg)

`log-run` streams a demo job into a **build** section below the rail's panel views: a start stamp, the machine's facts, a done line. `log-clear` empties it. The newest 200 lines stand (4,096 bytes each).

Example: [`plugin-kit/examples/build-log/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/build-log) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/build-log/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/build-log
```

## ssh-profiles — offered profiles

![The DropTerm window with the ssh-profiles plugin's offered profiles in the tab strip's plus folder: web-prod, db-staging and build-box, ready to open as profiles.](../static/docs/assets/figures/ssh-profiles.svg)
![The DropTerm window with the ssh-profiles plugin's offered profiles in the tab strip's plus folder: web-prod, db-staging and build-box, ready to open as profiles.](../static/docs/assets/figures/ssh-profiles-light.svg)

Three offered profiles - **web-prod**, **db-staging**, **build-box** - stand as cards on the Plugins settings page. *Add to profiles* makes them yours, and they show in the tab strip's `+` folder, the palette's **Switch Profile** and the Profiles page. The plugin is manifest-only: no script at all.

Example: [`plugin-kit/examples/ssh-profiles/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/ssh-profiles) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/ssh-profiles/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/ssh-profiles
```

## toggle-greet — settings rows that steer a command

![The DropTerm window with the toggle-greet plugin's greeting typed into the pane: the formal greeting, the extra line Have a good one., and the sign-off -- you.](../static/docs/assets/figures/toggle-greet.svg)
![The DropTerm window with the toggle-greet plugin's greeting typed into the pane: the formal greeting, the extra line Have a good one., and the sign-off -- you.](../static/docs/assets/figures/toggle-greet-light.svg)

Four settings rows on the Plugins page - a toggle, a choice strip and two JSON areas - steer what `greet` types: the formal greeting, the extra line, the sign-off. Flip **Loud greetings** on and it SHOUTS. Pick **kernely** and it dawns in kernel-speak.

Example: [`plugin-kit/examples/toggle-greet/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/toggle-greet) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/toggle-greet/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/toggle-greet
```

## tab-titles-by-dir — tabs named by directory

![The DropTerm window with the tab-titles-by-dir plugin's tabs in the strip: tabs named after their directories - dropterm4, docs and deploy - with one tab wearing its profile's name as a badge.](../static/docs/assets/figures/tab-titles-by-dir.svg)
![The DropTerm window with the tab-titles-by-dir plugin's tabs in the strip: tabs named after their directories - dropterm4, docs and deploy - with one tab wearing its profile's name as a badge.](../static/docs/assets/figures/tab-titles-by-dir-light.svg)

Each tab is named after its directory. A manual rename always wins, and a tab running a profile wears the profile's name as a badge.

Example: [`plugin-kit/examples/tab-titles-by-dir/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tab-titles-by-dir) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-titles-by-dir/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tab-titles-by-dir
```

## tab-rows — a filled remote tab

![The DropTerm window with the tab-rows plugin's remote tab in the strip: a dark maroon tab named web-prod wearing the manifest's colors, with two small buttons ahead of its name.](../static/docs/assets/figures/tab-rows.svg)
![The DropTerm window with the tab-rows plugin's remote tab in the strip: a dark maroon tab named web-prod wearing the manifest's colors, with two small buttons ahead of its name.](../static/docs/assets/figures/tab-rows-light.svg)

A tab running `ssh web-prod` wears the manifest's colors and shows two buttons before its name: `⧉` duplicates the tab, `⇄` copies the host and flashes `✓`. The close button, rename and drag still work.

Example: [`plugin-kit/examples/tab-rows/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tab-rows) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-rows/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tab-rows
```

## tab-tools — acting on tabs

![The DropTerm window with the tab-tools plugin's Tabs section in the right rail: one row per tab, a press on which selects it.](../static/docs/assets/figures/tab-tools.svg)
![The DropTerm window with the tab-tools plugin's Tabs section in the right rail: one row per tab, a press on which selects it.](../static/docs/assets/figures/tab-tools-light.svg)

Six tab verbs from chords - new, close, pin, duplicate, move-to-first, rename (it asks in a dialog) - and a **Tabs** view in the right rail listing every tab. Press a row to select it.

Example: [`plugin-kit/examples/tab-tools/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tab-tools) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-tools/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tab-tools
```

## bell-notify — the doorbell pattern

![The DropTerm window, and beside it the bell-notify plugin's desktop notification: a card titled DropTerm reading Tab 3 rang the bell.](../static/docs/assets/figures/bell-notify.svg)
![The DropTerm window, and beside it the bell-notify plugin's desktop notification: a card titled DropTerm reading Tab 3 rang the bell.](../static/docs/assets/figures/bell-notify-light.svg)

A long build that ends with `printf '\a'` becomes a desktop notification - *Tab 3 rang the bell* - even when the drop-down is hidden. The plugin owns no surface in the terminal. It is one listener on the bell event.

Example: [`plugin-kit/examples/bell-notify/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/bell-notify) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/bell-notify/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/bell-notify
```

## job-exit — exit statuses that reach you

![The DropTerm window, and beside it the job-exit plugin's desktop notification: a card titled DropTerm reading Tab 3: job finished (exit 0).](../static/docs/assets/figures/job-exit.svg)
![The DropTerm window, and beside it the job-exit plugin's desktop notification: a card titled DropTerm reading Tab 3: job finished (exit 0).](../static/docs/assets/figures/job-exit-light.svg)

A finished job notifies with its exit status - *Tab 3: job finished (exit 0)* - and a closed pane announces the shell itself exiting.

Example: [`plugin-kit/examples/job-exit/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/job-exit) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/job-exit/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/job-exit
```

## accent-styles — two style rules

![The DropTerm window with the accent-styles plugin's two rules applied: the active tab's title bold in the scheme's accent blue, and the scrolled-back chip in bright yellow with an up arrow.](../static/docs/assets/figures/accent-styles.svg)
![The DropTerm window with the accent-styles plugin's two rules applied: the active tab's title bold in the scheme's accent blue, and the scrolled-back chip in bright yellow with an up arrow.](../static/docs/assets/figures/accent-styles-light.svg)

Two rules from the manifest: the active tab's title in the scheme's accent, bold, and the scrolled-back chip bright yellow with an `↑`. Palette-pick *style-red* and the title goes the scheme's red. *style-restore* re-asserts the manifest.

Example: [`plugin-kit/examples/accent-styles/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/accent-styles) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/accent-styles/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/accent-styles
```

## bottom-band — a band of your own

![The DropTerm window with the bottom-band plugin's own dock strip below the chips band at the bottom edge, carrying one accent chip: greater-than sign, dropterm4.](../static/docs/assets/figures/bottom-band.svg)
![The DropTerm window with the bottom-band plugin's own dock strip below the chips band at the bottom edge, carrying one accent chip: greater-than sign, dropterm4.](../static/docs/assets/figures/bottom-band-light.svg)

A plugin-declared band stands at the bottom edge from install, with no interpreter: one chip, `❯ <directory>`, copies the full path on click and follows the pane's working directory.

Example: [`plugin-kit/examples/bottom-band/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/bottom-band) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/bottom-band/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/bottom-band
```

## color-showcase — every surface at once

![The DropTerm window with the color-showcase plugin painting its candy palette everywhere: swatch chips, classed tabs, the Palette rail view, and the palette card.](../static/docs/assets/figures/color-showcase.svg)
![The DropTerm window with the color-showcase plugin painting its candy palette everywhere: swatch chips, classed tabs, the Palette rail view, and the palette card.](../static/docs/assets/figures/color-showcase-light.svg)

Every surface a plugin can color, painted at once: swatch chips,
classed tabs, the Palette rail view (open the right side panel), a
tinted log. *palette-ocean* or the palette card's own buttons flip the
whole window between the candy, ocean and sunset sheets; the log takes
a line per flip.

Example: [`plugin-kit/examples/color-showcase/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/color-showcase) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/color-showcase/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/color-showcase
```

## tab-menu — rows on a tab's own menu

![The DropTerm window with the tab-menu example's Plugins submenu open on a tab's menu.](../static/docs/assets/figures/tab-menu.svg)
![The DropTerm window with the tab-menu example's Plugins submenu open on a tab's menu.](../static/docs/assets/figures/tab-menu-light.svg)

Right-click a tab and open **Plugins ▸**: **Mark for review** sets a yellow *review* badge, **Clear label** removes it. The rows are the manifest's `tab-menu`, the label is `dropterm.tabs.label`, and the badge is the core labels plugin's paint.

Example: [`plugin-kit/examples/tab-menu/`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tab-menu) · [README](https://github.com/l1br3-io/dropterm/blob/main/plugin-kit/examples/tab-menu/README.md)

Install:

```
dropterm plugin install https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/tab-menu
```

## core-chips — the shipped chips

![The DropTerm window with its full chips band and the band's right-click menu open above it.](../static/docs/assets/figures/core-chips.svg)
![The DropTerm window with its full chips band and the band's right-click menu open above it.](../static/docs/assets/figures/core-chips-light.svg)

DropTerm's own chips - the foreground process, the working directory, the git branch, the last command, the scrolled-back lines, the clock, the missed-activity mark and the tab's pasted images - are one Lua plugin embedded in the binary. Your chips take seats in the same band, and a user plugin named `core-chips` can take a chip's seat or replace the whole set.

Shipped in the binary: [`dropterm/src/core/plugins/core-chips/`](https://github.com/l1br3-io/dropterm/tree/main/dropterm/src/core/plugins/core-chips)

## core-labels — the shipped labels

A label is a short colored text beside a tab's title, saved with the session. The **Label…** command picks a recent label or a typed one and a color; the recents live in `state`. It is one Lua plugin embedded in the binary, painting through `tab_chips` with a `tab-badge.<word>` rule per palette word; a user plugin named `core-labels` replaces it whole.

Shipped in the binary: [`dropterm/src/core/plugins/core-labels/`](https://github.com/l1br3-io/dropterm/tree/main/dropterm/src/core/plugins/core-labels)
