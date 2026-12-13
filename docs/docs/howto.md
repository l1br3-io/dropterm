---
title: Common tasks
sidebar_label: Common tasks
hide_title: true
description: "The task-shaped entry point: the exact key or verb for what you want to do, one hop from the detail."
---
# Common tasks

The task-shaped entry point for DropTerm, the cross-platform drop-down terminal: what you most often want to do, the exact key or verb that does it, and a link to the page that owns the detail. "Writing" a key below means either of the two edit paths - a toggle or field in the [Settings](settings.md), or the RON files under `~/.config/io.github.l1br3_io.dropterm/` ([configuration](configuration.md)). Nothing here repeats the reference - every entry is one hop from the full story.

## First run

- **Install it and bring it down once** - [Getting started](getting-started.md) installs it and binds the key, including why the bind must be a COSMIC shortcut (`F12` is a safe pick). No shortcut configured yet? Launch the binary from a terminal - one instance runs, and every further launch toggles the overlay ([development](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md#running-locally-without-a-shortcut)).
- **On Windows and macOS, let it start at sign-in** - the setup wizard asks once on both, with the switch on: its **Start with Windows** page on Windows, its **Start at login** page on macOS. **Confirm** writes the login entry; **Skip** leaves the setting as it is. The switch lives beside Settings' **Summon hotkey** field and follows it live ([keybindings: the summon key](keybindings.md#the-summon-key)).

## Shape and placement

- **Drop from the bottom edge instead of the top** - write `edge` (`Top`/`Bottom`). Geometry applies live ([configuration](configuration.md#geometry)).
- **Take less than the full width, or center it** - `width_percent` (30-100) plus `h_align` (`Left`/`Center`/`Right`). Drag the grab bar at the surface's edge to set the height and it is remembered ([configuration](configuration.md#geometry)).
- **Keep the panel and dock visible** - `respect_panel` is `true` by default and the drop-down sits inside the compositor's usable area. Write `respect_panel: false` to cover them ([configuration](configuration.md#layer-focus-and-panels)). In window mode (GNOME, X11) the setting is disabled and pinned on: the GNOME extension always places the terminal below the top bar ([known issues](known-issues.md)).
- **Sit above fullscreen windows - or below them** - `layer` picks `Overlay` (above) or `Top` (below, friendlier to input methods) ([configuration](configuration.md#layer-focus-and-panels)).

## Tabs, profiles, and directories

- **Open an ssh session (or any preset) as a one-click tab** - create a profile carrying its command, directory, scheme, font size, scrollback, and environment. Launch it from the context menu, the `+` dropdown, or as the default every plain new tab runs ([configuration: profiles](configuration.md#profiles)).
- **Make every new tab start in one fixed directory** - set `new_tab_cwd` to `Default` and `default_cwd` to the path. `Inherit` (the default) instead follows the active tab's directory ([configuration](configuration.md#shell-and-directories)).
- **Keep the session across reboots** - on by default: tabs, their directories and profiles save on change and restore on launch. `session_persistence_enabled` is the switch ([sessions](sessions.md)).
- **Close a tab without the confirmation prompt** - the guardrail asks before closing tabs that run a foreground process. `close_confirmation_enabled: false` restores instant closes ([configuration](configuration.md#close-confirmation)).
- **Reach a tab the strip cannot show** - each tab keeps the width its title asks for (a too-long title ends with an `…` on one line), and the strip scrolls rather than squeezing its rows: a wheel or a trackpad swipe over the tabs, the `+` and the gear fixed at the right corner, and the active tab - switched to, new, or restored at the far end - scrolls into view on its own ([FAQ](faq.md), [bands](bands.md)).
- **Wrap a long tab title, or fill a tab with your own rows** - a plugin opts a tab into wrapping, or replaces its title with buttons and text of its own, through `dropterm.tab_rows`. A wrapped title takes two lines once the strip is dragged to about 70 px (its default is 48 px), and a filled tab keeps its close button, menu, drag, and rename ([filling a tab](bands.md#filling-a-tab-droptermtab_rows)).
- **Mark a tab at a glance** - right-click a tab, open **Plugins ▸**, and pick **Label…** to type a short label and pick a color; it paints beside the title and comes back after a restart ([labels](bands.md#the-core-labels)).
- **Bring the tab strip back after hiding it** - the strip's right-click menu can hide the whole band, gear and all; `Ctrl+Shift+J` shows it again, and so does **Toggle the tab bar** in the [command palette](command-palette.md) (`Ctrl+Shift+P`) ([keybindings](keybindings.md)).

## Look and feel

- **Pin light or dark regardless of the system theme** - `theme_preference` (`System`/`Dark`/`Light`), with a scheme per mode (`color_scheme_dark`/`color_scheme_light`) from the twelve built-ins ([configuration](configuration.md#appearance), [theming](theming.md#color-schemes)).
- **Animate the show and hide** - show/hide is instant by default. `slide_animation_enabled: true` adds the 150 ms slide ([configuration](configuration.md#behavior-toggles), [animation](animation.md)).
- **Tailor the chips band** - hide it (`Ctrl+Shift+B`), move it to the other edge or drag its handle to resize it (it remembers where you left it), or replace any one of its chips with a plugin's own view ([bands](bands.md)).
- **Run a tab in its own colors and font size** - the same profile fields: a set field wins for that tab, an unset one inherits the global look ([configuration: profiles](configuration.md#profiles)).

## Behavior and feedback

- **Copy text out of a program that grabs the mouse (vim, tmux, htop)** - hold **Shift**: Shift+drag selects, Shift+right-click opens the context menu, and `Ctrl+Shift+C` copies the selection. Without Shift the program owns the pointer, and the wheel stays the program's either way ([FAQ](faq.md)).
- **Open a link** - `Ctrl+click` it (`Cmd+click` on macOS), inside a program that grabs the mouse too, or right-click it and pick **Open link**. Your plugins are asked first; when none takes the link the core rules open it or show in the chips band why nothing opened ([links](links.md#opening-a-link)).
- **Copy a link's address** - right-click the link and pick **Copy link address**. The row stands only over a link ([links](links.md#opening-a-link)).
- **Make it hide when you click another window** - write `hide_on_focus_loss: true` for the hotkey-driven drop-down - click away, it is gone; press the key, it is back, shell intact ([configuration](configuration.md#behavior-toggles)).
- **Summon it on Windows** - press `` Ctrl+` `` anywhere, or run `dropterm.exe toggle`. The key, its taken-key rule, and the Settings field ([keybindings: the summon key](keybindings.md#the-summon-key)).
- **The Windows drag and edits land at once** - the grab bar resizes live while the pointer moves, a width, alignment, or edge edit in the drawer moves the window in place, and it opens on the monitor the mouse is on ([known issues](known-issues.md)).
- **The tray on Windows** - the icon is always in the notification area: left-click toggles the terminal, right-click opens the menu with Toggle, About, and Quit ([FAQ](faq.md)).
- **Silence the bell - or its desktop notifications** - `bell_notification_enabled` gates the hidden-terminal notification and `command_finish_notification_enabled` the finished-command one. A visible terminal never notifies, it only marks the tab ([bell](bell.md)).
- **Get fish-style suggestions - or turn them off** - set `input_mode` to `Rich` (Settings' Auto complete page, or [configuration](configuration.md#auto-complete)) and dim ghost text after the cursor completes the most recent matching command from this tab's own history. `input_ghost` is the kill switch ([autosuggestions](autosuggestions.md)).
- **Stop the suggestion ghost from appearing over ssh** - no action needed: suggestions are local-machine knowledge and stay silent over ssh by design ([autosuggestions](autosuggestions.md)).
- **Teach the suggestions your own command's subcommands and flags** - write its `[[commands]]` table in `completions.toml` in the config directory (`~/.config/io.github.l1br3_io.dropterm/`): a new command adds beside the built-in ones, re-declaring one replaces it whole, and a new tab reads the file ([configuration: the completions data file](configuration.md#the-completions-data-file)).

## Keys

- **Summon it without a bound key** - click the DropTerm icon in your app library (a cold click starts the app and drops the terminal down, a warm click toggles the drop-down; in window mode, toggles the window too), or run `dropterm` from any terminal, the same toggle verb a bound key runs ([FAQ](faq.md))
- **Summon or quit it from the tray** - on desktops that host status icons (the COSMIC panel, KDE, XFCE, waybar): left-clicking the icon toggles the drop-down, right-clicking gives Toggle, About, and Quit. A desktop without an SNI host (vanilla GNOME without AppIndicator) shows no icon and loses nothing ([FAQ](faq.md))
- **Put it away or quit it from the terminal itself** - right-click the terminal for the context menu's **More** folder: **Hide DropTerm** dismisses the drop-down with the session kept alive. The four **Show** rows toggle the tab bar, the status bar, and the two side panels (each checkmarked while it stands). **Show Command Palette** opens the palette. **Quit DropTerm** - the menu's last row, below Settings - ends the app the way the tray's Quit does, the session saved first ([keybindings](keybindings.md))
- **See every default chord** - the full table with each action's config id ([keybindings](keybindings.md)).
- **Rebind one** - Settings' Keybindings editor (arm, press the chord) or hand-edit `custom_key_binds`. A committed rebind applies to the next key press ([keybindings: customizing](keybindings.md#customizing)).
- **Clear one** - the row's **Clear** button in Settings' Keybindings editor unbinds the action: no chord fires it and the row reads `None`. **Revert** brings the default back. By hand, an entry with an empty key does the same ([keybindings: customizing](keybindings.md#customizing)).
- **Set the summon key from inside the app** - the Keybindings tab's Global group lists the chords that already summon DropTerm, and its "Set up the summon key…" button opens the summon page alone. On first launch with nothing bound the setup wizard opens on the same page, and any answer, Skip included, settles the page for good, as does any bound key ([settings: Keybindings](settings.md#keybindings-page)). To walk the questions again: Settings, the General page, **Run setup again**.

## Scripting and control

- **Open or manage tabs from a script or keybind** - `dropterm new-tab` with `--cwd`/`--cmd`/`--profile`, the tab verbs (`close-tab`, `rename-tab`, `duplicate-tab`, `switch-profile-tab`, `select-tab`), and `--is-visible` for scripts that ask - all delivered to the one running instance ([CLI reference](cli.md)).
- **Give show and hide their own keys** - bind `dropterm show` and `hide` to dedicated shortcuts instead of one toggle ([CLI reference](cli.md)).
- **Run a development copy beside the installed one** - the `just dev*` recipes run a separate `-dev` identity: own config, own bus name, own launcher - the installed release never sees it ([development: launcher](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md#development-launcher)).
