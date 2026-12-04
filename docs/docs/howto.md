---
title: Common tasks
sidebar_label: Common tasks
hide_title: true
description: "The task-shaped entry point: the exact key or verb for what you want to do, one hop from the detail."
redirect_from:
  - /howto/
---

# Common tasks

Task-shaped entry point for DropTerm, the cross-platform drop-down terminal: the task, the exact key or verb that does it, a link to the page that owns the detail. "Writing" a key means either edit path: a toggle or field in the [Settings](settings.md), or the RON files under `~/.config/io.github.l1br3_io.dropterm/` ([configuration](configuration.md)).

## First run

- **Install and summon once** - Take the release tarball or build from source ([README: Installing](https://github.com/l1br3-io/dropterm#installing)). Bind `dropterm` to a COSMIC custom shortcut (`F12` is a safe pick) and press it - the walk, including why it must be a COSMIC shortcut: [README: Setting up the shortcut](https://github.com/l1br3-io/dropterm#setting-up-the-shortcut). No shortcut configured: launch the binary from a terminal - one instance runs, every further launch toggles the overlay ([development(](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md#running-locally-without-a-shortcut)).
- **On Windows, start at sign-in** - Confirm the setup wizard's **Start with Windows** page (asks once, switch on): it writes the login entry that runs `dropterm.exe --hidden`, so `` Ctrl+` `` summons after a reboot. The **Start with Windows** switch in Settings' Drop-down card edits it live ([keybindings](keybindings.md#the-summon-key)).

## Shape and placement

- **Drop from the bottom edge instead of the top** - write `edge` (`Top`/`Bottom`); geometry applies live ([configuration](configuration.md#geometry)).
- **Take less than the full width, or center it** - write `width_percent` (30-100) and `h_align` (`Left`/`Center`/`Right`); drag the grab bar at the surface's edge to set the height - remembered ([configuration](configuration.md#geometry)).
- **Keep the panel and dock visible** - `respect_panel` is `true` by default and the drop-down sits inside the compositor's usable area; write `respect_panel: false` to cover them ([configuration](configuration.md#layer-focus-and-panels)). Window mode (GNOME, X11): disabled and pinned on - the GNOME extension always places the terminal below the top bar, and on X11 the desktop places the window ([known issues](known-issues.md)).
- **Sit above fullscreen windows - or below them** - `layer` picks `Overlay` (above) or `Top` (below, friendlier to input methods) ([configuration](configuration.md#layer-focus-and-panels)).

## Tabs, profiles, and directories

- **Open an ssh session (or any preset) as a one-click tab** - create a profile carrying its command, directory, scheme, font size, scrollback, environment; launch from the context menu, the `+` dropdown, or as the default every plain new tab runs ([configuration: profiles](configuration.md#profiles)).
- **Make every new tab start in one fixed directory** - set `new_tab_cwd` to `Default` and `default_cwd` to the path; `Inherit` (the default) follows the active tab's directory ([configuration](configuration.md#shell-and-directories)).
- **Keep the session across reboots** - on by default: tabs, their directories and profiles save on change and restore on launch; `session_persistence_enabled` is the switch ([sessions](sessions.md)).
- **Close a tab without the confirmation prompt** - the guardrail asks before closing tabs that run a foreground process; `close_confirmation_enabled: false` restores instant closes ([configuration](configuration.md#close-confirmation)).
- **Reach a tab the strip cannot show** - each tab keeps the width its title asks for (a too-long title ends with an `…` on one line); the strip scrolls rather than squeezing rows. Once full: a wheel or trackpad swipe over the tabs scrolls them, `+` and the gear stay at the right corner, and the active tab scrolls into view on its own - a tab switched to, opened, or restored at the far end shows whole ([bands](bands.md)).
- **Wrap a long tab title, or fill a tab with your own rows** - a plugin opts a tab into wrapping, or replaces its title with buttons and text of its own, through `dropterm.tab_rows`; a wrapped title takes two lines once the strip is dragged to about twice its height; a filled tab keeps its close button, menu, drag, and rename ([filling a tab](bands.md#filling-a-tab-droptermtab_rows)).
- **Bring the tab strip back after hiding it** - the strip's right-click menu can hide the whole band, gear and all; `Ctrl+Shift+J` shows it again, or **Toggle the tab bar** in the [command palette](command-palette.md) (`Ctrl+Shift+P`) ([keybindings](keybindings.md)).

## Look and feel

- **Pin light or dark regardless of the system theme** - `theme_preference` (`System`/`Dark`/`Light`), with a scheme per mode (`color_scheme_dark`/`color_scheme_light`) from the twelve built-ins ([configuration](configuration.md#appearance), [theming](theming.md#color-schemes)).
- **Animate the show and hide** - instant by default; `slide_animation_enabled: true` adds the 150 ms slide ([configuration](configuration.md#behavior-toggles), [animation](animation.md)).
- **Tailor the chips band** - hide it (`Ctrl+Shift+B`), move it to the other edge or drag its handle to resize (it remembers), or replace any chip with a plugin's own view ([bands](bands.md)).
- **Run a tab in its own colors and font size** - the same profile fields: a set field wins for that tab, an unset one inherits the global look ([configuration: profiles](configuration.md#profiles)).

## Behavior and feedback

- **Copy text out of a program that grabs the mouse (vim, tmux, htop)** - hold Shift: Shift+drag selects, Shift+right-click opens the context menu, `Ctrl+Shift+C` copies. Without Shift the program owns the pointer; the wheel stays its either way ([FAQ](faq.md)).
- **Hide on clicking another window** - `hide_on_focus_loss` is `false` by default; write `true` for the hotkey-driven drop-down: click away, it is gone; press the key, it is back ([configuration](configuration.md#behavior-toggles)).
- **Summon on Windows** - press `` Ctrl+` `` anywhere (the default global hotkey, registered through `RegisterHotKey`), or run `dropterm.exe toggle` from any terminal. Change the key in Settings' **Summon hotkey** field; a taken key leaves nothing registered until a free one is picked there ([keybindings](keybindings.md#the-summon-key), [known issues](known-issues.md)).
- **Windows: drags and edits land at once** - the grab bar resizes live while the pointer moves; a width, alignment, or edge edit in the drawer moves the window in place; it opens on the monitor the mouse is on ([known issues](known-issues.md)).
- **The tray on Windows** - the icon is always in the notification area: left-click toggles the terminal, right-click opens Toggle, About, and Quit.
- **Silence the bell - or its desktop notifications** - `bell_notification_enabled` gates the hidden-terminal notification and `command_finish_notification_enabled` the finished-command one; a visible terminal never notifies, it only marks the tab ([bell](bell.md)).
- **Get fish-style suggestions - or turn them off** - new on main, shipping in the release after v0.2.0. Set `input_mode` to `Rich` (Settings' Auto complete page, or [configuration](configuration.md#auto-complete)): dim ghost text after the cursor completes the most recent matching command from this tab's own history - Right accepts it, Alt+Right takes one word, Escape clears it until the line changes. Path, command-name, and flag completion ride the same gate; `input_ghost` is the kill switch ([autosuggestions](autosuggestions.md)).
- **Suggestions never appear over ssh** - by design: suggestions are local-machine knowledge; no action needed ([autosuggestions](autosuggestions.md)).
- **Teach the suggestions your own command's subcommands and flags** - write its `[[commands]]` table in `completions.toml` in the config directory (`~/.config/io.github.l1br3_io.dropterm/`). A new command adds beside the built-ins; re-declaring one replaces it whole; a new tab reads the file. The ghost and the menu need `input_mode` at `Rich` ([configuration: the completions data file](configuration.md#the-completions-data-file)).

## Keys

- **Summon without a bound key** - click the DropTerm icon in your app library: with nothing running, starts the app and drops the terminal down; while it runs, toggles the dropdown; in window mode, toggles the window too. Or run `dropterm` from any terminal - the same toggle verb a bound key runs ([README: Setting up the shortcut](https://github.com/l1br3-io/dropterm#setting-up-the-shortcut))
- **Summon or quit from the tray** - on desktops hosting status icons (the COSMIC panel, KDE, XFCE, waybar): left-click the tray icon toggles the dropdown; right-click opens Toggle, About, and Quit. A desktop without an SNI host - vanilla GNOME without the AppIndicator extension - shows no icon and loses nothing ([FAQ](faq.md))
- **Put it away or quit from the terminal itself** - right-click the terminal, open the context menu's **More** folder: **Hide DropTerm** dismisses the dropdown, session kept alive for the next summon; the four **Show** rows toggle the tab bar, the status bar, and the two side panels (each checkmarked while it stands); **Show Command Palette** opens the palette; **Quit DropTerm** - last row, below Settings - ends the app like the tray's Quit, session saved first ([keybindings](keybindings.md))
- **See every default chord** - the full table with each action's config id ([keybindings](keybindings.md)).
- **Rebind one** - Settings' Keybindings editor (arm, press the chord) or hand-edit `custom_key_binds`; a committed rebind applies to the next key press ([keybindings: customizing](keybindings.md#customizing)).
- **Set the summon key from inside the app** - the Keybindings tab's Global group lists the chords that already summon DropTerm and shows the setup walk; "Set up the summon key…" opens the summon page alone. First launch with nothing bound: the setup wizard opens on the same page, offering to set the key up by hand (**I've set the key** settles it), by a re-read on COSMIC (**Check again**), or - where the session can deliver it - configured for you. Any answer, Skip included, settles the page for good; so does any bound key (on COSMIC, where DropTerm can see it) ([settings: Keybindings](settings.md#keybindings-page)). Walk again: Settings, the Advanced page, **Run setup again**.

## Scripting and control

- **Open or manage tabs from a script or keybind** - `dropterm new-tab` with `--cwd`/`--cmd`/`--profile`, the tab verbs (`close-tab`, `rename-tab`, `duplicate-tab`, `switch-profile-tab`, `select-tab`), and `--is-visible` for scripts that ask - all delivered to the one running instance (a second launch never starts a second app) ([CLI reference](cli.md)).
- **Give show and hide their own keys** - bind `dropterm show` and `hide` to dedicated shortcuts instead of one toggle ([CLI reference](cli.md)).
- **Run a development copy beside the installed one** - the `just dev*` recipes run a separate `-dev` identity: own config, own bus name, own launcher - the installed release never sees it ([development: launcher(](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md#development-launcher)).
