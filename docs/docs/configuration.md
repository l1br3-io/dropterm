---
redirect_from:
  - /configuration/
---

# Configuration

DropTerm keeps every setting in plain RON files under one directory and reloads them live - a change made in [Settings](settings.md) or by editing a file directly applies without a restart.

```
~/.config/io.github.l1br3_io.dropterm/
├── config.ron        the settings keys
├── profiles.ron      profiles and default_profile
├── keybinds.ron      custom_key_binds
└── completions.toml  optional: your own completions
```

The directory follows `$XDG_CONFIG_HOME` (`~/.config` when it is unset) on Linux; on macOS it is `~/Library/Application Support/io.github.l1br3_io.dropterm/`; on Windows it is `%APPDATA%\io.github.l1br3_io.dropterm\`. An absolute `$XDG_CONFIG_HOME` wins on every platform. Each `.ron` file is one map of keys, and none of them has to exist: a missing file, or a key a file leaves out, uses its default. So a `config.ron` can be as short as the keys you care about:

```ron
// ~/.config/io.github.l1br3_io.dropterm/config.ron
(
    height_percent: 60,
    h_align: Left,
)
```

Most keys are editable in [Settings](settings.md); one is reserved for behavior that does not ship yet ([Parked and reserved keys](#parked-and-reserved-keys)).

This layout starts fresh: versions before it kept settings under `~/.config/cosmic/<app id>/v1/` (one file per key, through cosmic-config), and nothing here reads or imports them - the first start of this version begins from the defaults. Copy over any setting you want to keep by writing it into the section file that owns it.

## How edits apply

- **Live.** Saving a file applies it at once, like a drawer change - the two are one path. Live apply rides the store's file watcher: if the watcher cannot start (a system at its inotify watch limit, say), writes still persist and apply at the next start - they stop applying mid-session.
- **A file that does not parse is ignored while DropTerm runs.** The last good values stay in effect until the file parses again, so a half-saved edit or a typo never resets anything mid-session. A deleted file likewise changes nothing until the next start.
- **A file that parses replaces its section whole.** Keys the file omits reset to their defaults on the live surface - the file is the section, not an overlay on the running values. (Keys a file leaves out when no file parsed before are simply defaults; the next rule covers the ones that do not parse at all.)
- **At startup, a file that does not parse is moved aside** to `<name>.bak` (`config.ron.bak`) and its keys start from their defaults; the other files are unaffected. Correct the `.bak` and move it back.
- **The drawer rewrites the whole file it saves.** It re-reads the file first, so hand-edited keys are kept - but every key is written out, and comments are not preserved. If the file does not parse at that moment, it is moved aside to `.bak` and the save starts from the settings DropTerm is running with, so a typo never turns one toggle into a reset.
- **Optional values are written `Some(...)`.** `shell`, `default_cwd`, `default_profile`, `output`, and `background_image` are unset by leaving the key out (or writing `None`) and set as `Some("/usr/bin/fish")` - a bare `"/usr/bin/fish"` does not parse.
- **The bands' arrangement is state, not config.** `panels.ron` ([Bands](#bands)) is read once, at startup, and rewritten whole after you hide, move, or resize a band; the rules above are the config files'.

## The default config directory

A fresh install has no files here - each appears the first time something in it is saved. These are the defaults: every key that has one, with its value as it is written in `config.ron` (a genuine string quoted; an enum, a number, or a bool bare). Pinned to the code by a test, so it cannot drift:

| Key | Default |
|---|---|
| `height_percent` | `50` |
| `width_percent` | `100` |
| `h_align` | `Center` |
| `edge` | `Top` |
| `layer` | `Top` |
| `keyboard_mode` | `Exclusive` |
| `respect_panel` | `true` |
| `font_name` | `"Noto Sans Mono"` (Linux) / `"Menlo"` (macOS) / `"Consolas"` (Windows) |
| `font_size` | `14` |
| `color_scheme_dark` | `"GitHub Dark"` |
| `color_scheme_light` | `"GitHub Light"` |
| `opacity` | `100` |
| `background_image` | unset |
| `background_image_mode` | `Cover` |
| `background_image_opacity` | `100` |
| `scrollback_lines` | `10000` |
| `hide_on_focus_loss` | `false` |
| `hotkey` | `"Alt+Space"` (Linux, macOS) / `` "Ctrl+`" `` (Windows) |
| `session_persistence_enabled` | `true` |
| `slide_animation_enabled` | `false` |
| `bell_notification_enabled` | `true` |
| `command_finish_notification_enabled` | `true` |
| `command_finish_notification_after_secs` | `5` |
| `new_tab_after_current` | `true` |
| `close_confirmation_enabled` | `true` |
| `hide_button_enabled` | `true` |
| `theme_preference` | `System` |
| `new_tab_cwd` | `Inherit` |
| `panel_rail_enabled` | `false` |
| `left_rail_enabled` | `false` |
| `input_mode` | `Native` |
| `input_ghost` | `true` |
| `input_menu` | `true` |
| `input_auto_popup` | `true` |
| `input_descriptions` | `true` |
| `input_badges` | `true` |
| `input_icons` | `true` |
| `input_argument_hint` | `true` |
| `input_compact_rows` | `false` |
| `autosuggestions_paths_enabled` | `true` |
| `autosuggestions_commands_enabled` | `true` |
| `autosuggestions_completions_extended` | `true` |
| `autosuggestions_history_context` | `true` |
| `autosuggestions_delay_ms` | `0` |
| `images_enabled` | `true` |
| `onboarding_dismissed` | `false` |
| `gnome_extension_asked` | `false` |
| `onboarding_autocomplete_settled` | `false` |
| `onboarding_plugins_settled` | `false` |
| `start_at_login` | `false` |
| `onboarding_start_at_login_settled` | `false` |
| `shell_integration` | `true` |

The remaining keys default to unset or empty. In `config.ron`: `shell` (unset falls back to `$SHELL`, then `/bin/sh`; on Windows to the first of `pwsh.exe` and `powershell.exe` found on `PATH`, then the literal `powershell.exe`), `args`, `default_cwd`, `autosuggestions_aliases` (empty - no alias re-targets anything), `output` (reserved - nothing reads it yet), `panel_rail_sections` (unset - every standing section shows, in the rail's own order), `left_rail_sections` (unset - every standing left-rail view shows, in registration order), and `context_menu_rows` (unset - every plugin's menu rows show, as declared). In `profiles.ron`: `profiles` and `default_profile`. In `keybinds.ron`: `custom_key_binds`.

## Geometry

| Key | Values | Default | What it does |
|---|---|---|---|
| `height_percent` | 10-100 | `50` | Surface height as a percentage of the output height. Written automatically after a grab-bar drag settles. In window mode (experimental) a resize of the window's border is never written here: that size is remembered for the session, and an edit to this key or to `width_percent`, or a grab-bar drag, replaces it. |
| `width_percent` | 30-100 | `100` | Surface width as a percentage of the output width. `100` is the original full-width surface. On an X11 session the width is a share of the whole screen, every monitor together, so `100` spans them all (experimental [window mode](known-issues.md)). |
| `h_align` | `Left`, `Center`, `Right` | `Center` | Horizontal placement of the surface. Only meaningful below `width_percent` 100. Applies on layer-shell desktops and on GNOME with the Shell extension switched on (experimental). Elsewhere a window-mode window is placed by the desktop. |
| `edge` | `Top`, `Bottom` | `Top` | The screen edge the terminal drops from. Applies on layer-shell desktops and on GNOME with the Shell extension switched on (experimental). Elsewhere a window-mode window is placed by the desktop. On Windows the terminal drops from the configured edge of the work area - `Top` and `Bottom` both apply. |

Geometry applies live: a shown surface is reshaped in place, a hidden one picks the new geometry up on its next show.

## Appearance

| Key | Values | Default | What it does |
|---|---|---|---|
| `font_name` | font family name | `Noto Sans Mono` (Linux) / `Menlo` (macOS) / `Consolas` (Windows) | The terminal's typeface. The default family ships inside the app, so it renders on every platform — including systems that install no fonts at all (box-drawing and block glyphs included); the macOS default, Menlo, additionally ships with every stock install, and so does the Windows default, Consolas — the bundled Noto faces stay registered on Windows as the fallback a name the system does not hold falls back through. Settings' picker lists the installed monospace families; a name the renderer cannot resolve falls back through the platform natives (Menlo, Consolas, and their peers) to the bundled default, keeping your value in the file. |
| `font_size` | points | `14` | The terminal's font size. |
| `opacity` | 0-100 | `100` | Background opacity. Below `100` it needs a running compositor: on an X11 session with the compositor off, there is nothing behind the window to show through (experimental [window mode](known-issues.md)). |
| `color_scheme_dark` | scheme name | `GitHub Dark` | Scheme used while the system is in dark mode. |
| `color_scheme_light` | scheme name | `GitHub Light` | Scheme used while the system is in light mode. |
| `theme_preference` | `System`, `Dark`, `Light` | `System` | Follow the OS light/dark setting, or pin one. |
| `background_image` | image file path | unset | An image painted under the terminal grid, behind every default-background cell - a cell an app paints with its own background keeps covering it. A leading `~` expands against your home directory; a relative path resolves against the directory DropTerm was started from. A dead or undecodable path logs one line and falls back to the flat scheme background. |
| `background_image_mode` | `Cover`, `Contain`, `Stretch` | `Cover` | How the image fills the pane: `Cover` scales to fill and crops the overflow at the pane's edge, `Contain` scales to fit whole with the scheme background showing beside it, `Stretch` fills the pane exactly. |
| `background_image_opacity` | 0-100 | `100` | How much of the image shows through - the readability knob once an image is set; the scheme background stays behind it. |

Scheme names come from the built-in registry - the same names the drawer's pickers offer ([Theming](theming.md#color-schemes)). A name the registry does not know falls back to the GitHub pair and is never rewritten. All nine keys apply live.

### Background image

`background_image` (default unset) paints one image under the terminal grid, behind every default-background cell - a cell an app paints with its own background (a vim theme, `SGR 41`) keeps covering it. Unset, the panes show the flat scheme background, and the other two keys do nothing.

A leading `~` expands against your home directory (`~/Pictures/wall.jpg`; a bare `~` is the home itself). Nothing else expands - no `$VAR`, no `~user` - and any other path is used as given, a relative path resolving against the directory DropTerm was started from. The file keeps what you typed; the expansion happens when the image is resolved.

`background_image_mode` (default `Cover`) decides how the image fills the pane. `Cover` scales it to fill the pane and crops the overflow at the pane's edge; `Contain` scales it to fit whole and centers it, the scheme background showing beside it; `Stretch` fills the pane exactly, ignoring the image's own proportions.

`background_image_opacity` (default `100`) is how much of the image shows - the readability knob over a busy wallpaper. It composes with `opacity`: the desktop shows through exactly `1 - opacity` with or without an image, and at `0` you are back to the flat paint.

PNG, JPEG, GIF, and WebP decode, through the same guard the inline images use: dimensions up to 8192 px a side and a 16.7-megapixel budget, so a 6K wallpaper is over it and is refused. An animated file paints its first frame.

A dead or undecodable path logs one quiet `dropterm:` line and the panes stay on the flat scheme background - never an error surface. The cache keys by path, failures included: the same path stays flat until the path changes or DropTerm restarts, and an edited file at the same path needs a restart to reload. The three keys themselves apply live: a changed path, fit, or image opacity lands on the running panes on the next tick, no restart.

## Bands

The bands are the slim strips at the top and bottom edges of the drop-down's column: the chips band, carrying DropTerm's own chips; the tab strip's band; and any band a plugin's manifest declares ([bands](bands.md) is the author's page, [panel containers](panel-containers.md) the model's). No key governs a band. You arrange one by hand: `Ctrl+Shift+B` hides and shows the chips band, `Ctrl+Shift+J` the tab strip (and brings it back once its own menu hid it), a band's right-click menu moves or hides it, and its handle resizes it.

What you do to a band is state, not config, and it lives in `panels.ron` under the state home: `$XDG_STATE_HOME/io.github.l1br3_io.dropterm/panels.ron`, or `~/.local/state/io.github.l1br3_io.dropterm/panels.ron` when `XDG_STATE_HOME` is unset (`$XDG_STATE_HOME` is honored when set to an absolute path). DropTerm reads the file once, at startup, and rewrites it whole after a change; it does not watch it.

```ron
(version: 1, bands: { "chips": (edge: top, hidden: false, height_px: 40) })
```

| The file holds | |
|---|---|
| `version` | the file's schema version, `1` today |
| `bands` | one entry per band, keyed by the band's id |

An entry has three fields: `edge` (`top`, `bottom`, or `free`), `hidden` (`true` or `false`), and `height_px`. With no entry a band starts as its declaration gives it: at its declared edge (`free` unless the manifest says otherwise, which lays at the edge opposite the screen anchor), shown, and 28 px tall, one chip row; the tab strip's band starts at 32 px. A drag never takes a band under 20 px or over half the column, and a remembered height under the floor reads the floor. The height is a minimum: a band grows past it, up to half the column, while its chips need more rows, and shrinks back when they fit again. An edge you move by hand stands over the declaration.

A missing file is the default state, at no line. One that does not parse, or carries another version, is one line and the defaults, and nothing is quarantined, unlike `session.ron`. An entry for a band no manifest declares any more is kept: the band comes back as you left it.

## Context menu

A plugin can put its declared commands in the terminal's context menu
with one manifest key, `menu` ([plugins](plugins.md) carries the
author's side). The rows stand above "Settings…" behind a divider of
their own, are always enabled, and a pick runs the command as a
palette pick does.

`context_menu_rows` (default unset) says which of them show, and in
what order:

```ron
    context_menu_rows: Some(["case-helpers/upper", "ops/search"]),
```

A row is named by its plugin id and its command id joined by one
slash (`case-helpers/upper`). Unset, the menu holds every row whose
`when` holds, plugin by plugin in directory order and each plugin's
rows as declared. Set, exactly the listed rows show, in the list's
order. An empty list (`Some([])`) shows no plugin row: the menu is
DropTerm's own.

A row's `when` is judged each time the menu opens, so a listed row can
be absent from one open to the next, and that absence costs no line.
An address no plugin declares lays nothing and is named in one quiet
`dropterm:` log line, each time the plugins are rescanned or the
config reloads. An entry listed more than once keeps its first place.
A hand edit applies on the config echo's next view pass. No script
writes the key: the list is the user's.

## Panel rail

`panel_rail_enabled` (default `false`) stands the host-owned right
edge rail - the container plugin views dock into (the panel-slot
seam). Off, nothing in the composition changes; on, the rail stands
beside the drawer's column at the rail's remembered width (280 px,
nothing resizes it until a tenant needs to). Two plugin surfaces fill
it, one titled section each: [panel views](plugins.md#panel-views)
and [output channels](plugins.md#output-channels).

`panel_rail_sections` (default unset) says which of those sections
show, and in what order:

```ron
    panel_rail_sections: Some(["ops-helpers/build", "tasks", "ops-helpers/test"]),
```

A panel view is named by its view id (`tasks`). An output channel
is named by its plugin id and its name joined by one slash
(`ops-helpers/build`). Unset, the rail is as the plugins built it:
every view in registration order, then every channel in the order
the scripts opened them. Set, exactly the listed sections that exist
show, in the list's order, and the two kinds interleave as listed - a
channel may stand above a view. An empty list (`Some([])`) leaves
the rail standing and shows no section.

A section the list leaves out is hidden, and hiding is on the paint
side: it keeps its seat and its content, a hidden view is still
asked on the rail's cadence, a hidden channel still takes its lines,
and listing it again shows it again with what it kept. Two quiet
`dropterm:` log lines explain the gaps between the list and what
stands, each said once when its set changes:
`rail sections configured but not standing: [...]` for a listed id
nothing stands behind (a plugin not installed, or a lazy one not
loaded yet), and `rail sections standing but not listed: [...]` for
a section the list leaves out. An entry listed more than once keeps
its first place, and its later copies are named in the first line.
An id with exactly one slash is a channel's address only while that
channel stands; otherwise it is a view id, so a view whose id
carries a slash cannot be listed while a channel with that plugin
and name stands.

`panel_rail_enabled` stands above the list: with the rail off, the
list changes nothing in the composition, though the two log lines
are still said. Both keys are edited on the Side panel page of the
[Settings](settings.md#side-panel-page), and the gate also
flips from the palette's `Toggle the side panel` row; a press in
either lands at once. A hand edit to either key applies live, on the
config echo's next view pass. No script writes either one: they are
the user's.

### The left rail

`left_rail_enabled` (default `false`) stands a second edge rail, at the
drawer's left, and `left_rail_sections` (default unset) is that rail's
own section list. Both take the right pair's rules above, one rail
over:

```ron
    left_rail_enabled: true,
    left_rail_sections: Some(["notes"]),
```

The author's `container` word decides which rail a view seats on
(`right-rail` or `left-rail`); the user decides whether each rail
stands, and does not move a view between them. An output channel
stands on the right rail alone, so every entry in the left list is a
view id. Unset, the left rail shows its views in registration order;
set, exactly the listed views that exist show, in list order, and an
empty list (`Some([])`) leaves the rail standing and shows no section.
A view the list leaves out is hidden on the paint side and keeps its
seat and its content. The same two quiet `dropterm:` lines explain the
left list's gaps, each said once when its set changes, saying `left
rail sections configured but not standing: [...]` and `left rail
sections standing but not listed: [...]`. `left_rail_enabled` stands
above its list, as on the right. Both keys are edited on the Side panel
page of the [Settings](settings.md#side-panel-page), and the
gate also flips from the palette's `Toggle the left side panel` row; a
press in either lands at once. No script writes either one.

## Close confirmation

`close_confirmation_enabled` (default `true`) asks before closing a tab whose terminal runs a foreground process - through an in-surface modal, one prompt at a time, including the tab context menu's Close Other Tabs and Close Tabs to the Right sweeps (pinned tabs never close). `false` restores instant, unconfirmed closes.

A shell exiting on its own never confirms. The key is read at request time, so a flip applies to the very next close.

## Shell and directories

| Key | Values | Default | What it does |
|---|---|---|---|
| `shell` | path to a binary | unset | The shell plain new tabs run. Unset falls back to `$SHELL`, then `/bin/sh` - on Windows to the first of `pwsh.exe` and `powershell.exe` found on `PATH`, then the literal `powershell.exe`. On Linux the value must be a path (`/usr/bin/fish`), not a bare name; on Windows it may be a path with either separator or a bare name. On Windows a PowerShell path integrates under its four names (`pwsh`, `pwsh.exe`, `powershell`, `powershell.exe`) and `cmd.exe` does not ([shell integration](shell-integration.md)). A Windows value may also name WSL: `wsl.exe` runs the default distribution, `wsl.exe -d <name>` a named one - the distribution's default shell (bash, zsh, or fish) runs with the integration, the tab's folder rides `--cd`, and a name carrying spaces cannot be spelled (`wsl.exe -d Debian 12` falls back to the shell chain). The dropdown lists what `/etc/shells` holds on Linux; on Windows it walks `PATH` for `pwsh.exe`, `powershell.exe`, and `cmd.exe` - each at the first directory that holds it - and adds every installed distribution as `WSL: <name>`, offering the two literals when nothing is found, never a Unix path. |
| `args` | extra arguments | empty | Arguments for that shell, split on whitespace with no quoting. In a WSL tab they reach the distribution's inner shell, behind the add-on; one `-d` pair (`-d <name>`, `-d=<name>`, `--distribution <name>`, `--distribution=<name>`) names the distribution there instead. A second `-d` pair, or `--exec`, `-e`, `--shell`, or `-s`, refuses the whole value - the shell chain answers - and your own `--cd` stands, keeping the tab's folder from riding. |
| `new_tab_cwd` | `Inherit`, `Default` | `Inherit` | Where plain new tabs open. `Inherit` follows the default chain (an explicit `--cwd`, else the active tab's directory, else the pty default); `Default` opens in `default_cwd` instead. |
| `default_cwd` | directory | unset | The directory `Default` mode opens in. Not existence-checked until the spawn: a dead path logs a warning and the tab opens in the pty default. |

`shell` and `args` apply to the next spawn only - a running tab is never re-launched. `new_tab_cwd` covers the plain spawns (`Ctrl+Shift+T`, the tab bar `+`, the context menus' plain New Tab, a bare remote `new-tab`, the fresh-startup tab); it never applies to `Ctrl+Shift+H` (home is that bind's contract), duplicates, profile launches, or session restore. An explicit `--cwd` wins in both modes.

```ron
// config.ron
(
    new_tab_cwd: Default,
    default_cwd: Some("/srv/work"),
)
```

## Behavior toggles

| Key | Default | What it does |
|---|---|---|
| `hide_on_focus_loss` | `false` | Hide the terminal when it loses keyboard focus. Off, the terminal stays open when you click another window and shares keyboard focus like a normal window - click away to type elsewhere, click the terminal to take focus back - instead of holding an exclusive grab; the summon key, the tray, the close button, or `Ctrl+Shift+Q` put it away. Write `true` for the hotkey-driven drop-down: click away, it is gone; press the key, it is back. Applies live: a shown drop-down's keyboard grab downgrades (or returns to the configured mode) in place; a hidden one resolves on its next show. A stay-open surface also follows the images panel's launches out on its own (Open / Open folder hand it a hide), so a launched viewer is never left sitting behind the mapped drop-down. Applies in window mode too: with the switch on, the window hides when it loses keyboard focus, and on an X11 session under a window manager set to focus-follows-mouse that means it hides as soon as the pointer leaves it (experimental [window mode](known-issues.md)). |
| `hotkey` | Modifier+Key string | `Alt+Space` (macOS, Linux) / `` Ctrl+` `` (Windows) | The summon hotkey: `Modifier+…+Key`, e.g. `Alt+Space` or `Ctrl+Shift+T`, parsed by DropTerm's own truth table. On macOS it is the native in-app global summon key - pressing it anywhere toggles the drop-down, no Accessibility permission - and Settings' **Summon hotkey** field (the Drop-down card) edits it: submit commits, an invalid spec refuses and snaps back, and the field carries the registration state beneath it (the chord when registered, the refusal's reason when the key is taken), live re-registering on save. On Linux the key parses and is inert: the compositor's external binding stays the summon path (see [keybindings](keybindings.md)). |
| `start_at_login` | `false` | Run at login (Windows): with the switch on, the login entry runs the binary `--hidden` at sign-in, so the summon key works after a reboot ([keybindings](keybindings.md)); off removes the entry. The setup wizard's **Start with Windows** page asks once and the Drop-down card's switch live-edits it. On macOS and Linux the key loads and does nothing - each OS keeps its own autostart. |
| `session_persistence_enabled` | `true` | Save the session on change and restore it on launch ([sessions](sessions.md)). `false` stops saves and skips restore; the saved file is never deleted, so re-enabling resumes over it. |
| `slide_animation_enabled` | `false` | Animate show/hide with the 150 ms slide ([animation](animation.md)): on layer-shell desktops the app draws it, and `true` opts into the animation there. On GNOME (window mode, experimental) the slide is not supported - the walk found no animation - so the switch is disabled in Settings and the terminal appears and leaves at once whatever the file says ([known issues](known-issues.md)). On Windows the app draws the slide and `true` opts in. |
| `bell_notification_enabled` | `true` | Post a desktop notification when a bell rings while the terminal is hidden ([bell](bell.md)). |
| `command_finish_notification_enabled` | `true` | Post a desktop notification when a command finishes while the terminal is hidden, carrying its duration and its name when one was sampled ([bell](bell.md)). One notification per tab per hide period; `false` silences them. |
| `command_finish_notification_after_secs` | `5` | Minimum command duration, in seconds, that posts the finished-command notification. A hidden `ls` never pings; a finish exactly at the threshold counts. |
| `images_enabled` | `true` | Inline images ([images](images.md)): OSC 1337 sequences - iTerm2's `imgcat` in both its forms, `wezterm imgcat`, and forced-mode `chafa -f iterm`/`timg`/`viu` - decode in place and ride the grid like text, scrolling away with the output and reflowing with the window. PNG, JPEG, GIF, and WebP decode under strict size ceilings; oversized or malformed payloads render nothing, never half. Defaults to `true` (kitty and Ghostty ship images on); `false` makes the whole pipeline inert - the sequence stays parsed but nothing ever decodes or places. Sixel stays deferred, and `inline=0` sequences render nothing either way. Applies live. |
| `shell_integration` | `true` | Shell integration ([shell-integration](shell-integration.md)): every spawned bash, zsh, and fish - and PowerShell on Windows, under its four names - is injected with DropTerm's own emitter scripts - argv/env changes only, never an edit to your rc files - so prompt marks (OSC 133), exit codes, and working-directory reports (OSC 7) arrive with no configuration: the rich-mode editor claims every prompt including the ones the grid cannot parse, and the exit-code and cwd surfaces light up on every injected shell. `sh`, `nushell`, ssh remotes, `cmd.exe` and `bash.exe` (Git Bash) on Windows, and `--cmd` programs spawn untouched; a user-configured `--rcfile`, fish's init flag, or PowerShell's `-NoProfile`, `-Command`, or `-c` suppresses injection for that spawn; a hand-installed integration you already run is consumed as-is. `false` skips the whole path - no scripts materialized, no argv/env change - and the passive, grid-read behavior stands byte-identical. Applies to shells spawned after the edit; a running shell keeps the integration it was spawned with. |
| `onboarding_dismissed` | `false` | The setup wizard's summon page, settled ([settings](settings.md)): `true` means the page was answered, by its own button or by **Skip**, and a cold start never offers it again. A bound COSMIC shortcut satisfies the page without writing this key. The binding itself lives in the system's shortcut config; this key owns only the question. |
| `gnome_extension_asked` | `false` | The setup wizard's GNOME extension page, settled ([settings](settings.md)): on GNOME, and any session without layer-shell, the page is offered when the Shell reports the extension installed and switched off. **Turn on** and **Skip** both set this key, so the page is asked once and never again at a cold start. To change your mind, use GNOME's Extensions app, run `gnome-extensions enable dropterm@l1br3-io.github.io`, or open the page again with **Run setup again** (Settings, the Advanced page) (experimental). |
| `onboarding_autocomplete_settled` | `false` | The setup wizard's suggestions page, settled ([settings](settings.md)): `true` means the page was answered, by **Turn on suggestions** or by **Skip**, and a cold start never offers it again. The mode itself is `input_mode`, whose default stays `native`; this key owns only the question. |
| `onboarding_plugins_settled` | `false` | The setup wizard's plugins page, settled ([settings](settings.md)): `true` means the page was answered, by **Skip** or **Next**, and a cold start never offers it again. This key owns only the question; plugins themselves need no switch ([plugins](plugins.md)). |
| `onboarding_start_at_login_settled` | `false` | The setup wizard's Start with Windows page, settled ([settings](settings.md)): `true` means the page was answered, by its switch or by **Skip**, and a cold start never offers it again. The switch itself is `start_at_login`; this key owns only the question. | a cold start never offers it again. This key owns only the question; plugins themselves need no switch ([plugins](plugins.md)). |
| `new_tab_after_current` | `true` | New tabs land directly after the active tab. `false` appends at the end of the list (Guake's ordering); `duplicate-tab` always lands after the active tab. |
| `hide_button_enabled` | `true` | A toggle on the tab strip that puts the terminal away, the `Ctrl+Shift+Q` action. Its arrow follows `edge`. It lays with the `+` and the gear, whenever the strip stands. Applies live. |
| `scrollback_lines` | `10000` | Scrollback capacity per terminal - a hard ring cap. Applies to the next spawn - capacity is fixed when a terminal is created. Worst-case resident cost at the default and 200 columns: ~53 MB (50.5 MiB) per saturated tab - one 24-byte cell per column per line, history plus visible rows plus the engine's ≤1 000-row reallocation headroom - so ten saturated tabs sit near 0.5 GB; the cost scales linearly with this value. |

The toggles apply at their next natural trigger - the session toggle at the next save/restore cycle, the slide toggle at the next transition, the bell toggle at the next bell, placement at the next new tab.

## Auto complete

The suggestions over the prompt line. `input_mode` picks whether they show: `Native` - the default - is the bare shell, every keystroke forwarded verbatim and nothing suggested; `Rich` keeps the shell's own line and draws the ghost and the completion menu over it at a live prompt ([rich input](rich-input.md)). The three old keys - `autosuggestions_enabled`, `autosuggestions_menu_enabled`, `autosuggestions_menu_auto` - are gone outright, no migration: their roles live under the decoupled names below, and a config file still carrying the old lines loads and ignores them.

| Key | Default | What it does |
|---|---|---|
| `input_mode` | `Native` | Whether the suggestions show (per-profile through the profile field of the same name; unset follows this global). `Native` is the bare shell - every keystroke reaches the PTY verbatim, no ghost, no menu. `Rich` leaves the line the shell's own and draws two overlays over the prompt row at a live, focused, unscrolled prompt: the ghost and the completion menu; a foreground program or a prompt DropTerm cannot recognize stands both aside and every key is the shell's. Applies live. |
| `input_ghost` | `true` | Ghost text over the shell's prompt row: the dim rest-of-command after the cursor, Right accepting it whole, Alt+Right one word, and Escape clearing it until the line changes - the old `autosuggestions_enabled` role. `false` darkens the ghost alone. Applies live. |
| `input_menu` | `true` | The completion menu ([the menu](autosuggestions.md#the-menu)): a panel over the prompt row listing every provider's candidates for the segment being typed, shown by `Ctrl+Space` when a row has letters to add, over what is left after a Tab types the letters matching rows share, and - with `input_auto_popup` - as you type - the old `autosuggestions_menu_enabled` role. `false` removes the menu surface exactly; the ghost is untouched. Applies live: a showing menu closes the moment the switch lands. |
| `input_auto_popup` | `true` | The menu's as-you-type path: an idle prompt whose typed segment changes - at the line end, past the two-character floor - pops the menu without a key, a single qualifying row included - the old `autosuggestions_menu_auto` role. `false` leaves the list to Tab and `Ctrl+Space`. Applies live. |
| `input_descriptions` | `true` | Menu rows carry the completions corpus' descriptions. `false` hides the description column. Applies live. |
| `input_badges` | `true` | Menu rows carry their type badges - cmd/flag/folder/file/hist/env/sub. `false` hides the badges. Applies live. |
| `input_icons` | `true` | Menu rows carry their icons. `false` hides the icons. Applies live. |
| `input_argument_hint` | `true` | The argument hint line renders above the menu. `false` hides the hint. Applies live. |
| `input_compact_rows` | `false` | The menu's density: comfortable rows by default, `true` compact. Applies live. |
| `autosuggestions_paths_enabled` | `true` | Path completion joins the suggestions: a typed path token (`~/sr`, `../co`, `./te`, `/usr/bi`) ghosts its first sorted match from the parent directory, directories suffixed `/`, names the shell would mangle backslash-escaped or not suggested at all ([autosuggestions](autosuggestions.md)). Local-machine knowledge - silent over ssh. `false` restores history-only suggestions. |
| `autosuggestions_commands_enabled` | `true` | Command-name completion joins the suggestions: at the command position the typed word ghosts its shortest match among the executables on the tab's spawn-time `$PATH` (ties alphabetical; the match must extend the word) - so a fresh tab with an empty history finishes `gi` → `git`, and after one real run history takes over invisibly ([autosuggestions](autosuggestions.md)). A spawn-time snapshot, never rescanned; local-machine knowledge - silent over ssh. `false` restores history-only suggestions. |
| `autosuggestions_completions_extended` | `true` | The installed extended completions tier: the packaged `completions-extended.toml` - every corpus command beyond the embedded floor's core tranche, found in the XDG data dirs - adds beside the embedded floor while the key is on, so a default install knows ~624 commands' subcommands, flags, and argument suggestions instead of the core tranche's ninety-two ([autosuggestions](autosuggestions.md)). Defaults to `true` - the file ships inside the package, so generosity costs no download and no network; the toggle is the kill switch, not the opt-in. An absent, unreadable, or invalid file answers the embedded floor whatever the key says, and the user's own `completions.toml` overrides both tiers. Flips apply live. |
| `autosuggestions_history_context` | `true` | History remembers its directory: an Enter-committed command records the shell's working directory beside it and merges into DropTerm's own `history.ron` under the XDG state seat (`~/.local/state/…`), capped and deduped like the in-memory ring, seeded back at boot before the shell's own contextless history file - so commands you ran in this project carry this project's context, wherever the shell's file has nothing - and the menu's history rows and the ghost rank those cwd-matching entries first, recency among equals. Defaults to `true` (the suggest-depth ruling, OQ-1); `false` restores the recency-only ring exactly - no cwd capture, and an off run never touches the store file, so a corrupt one waits untouched for the key to come back. Applies live at the next commit. |
| `autosuggestions_delay_ms` | `0` | The suggest idle delay, in milliseconds: a qualifying suggestion is withheld until the typed segment has been stable this long - so no ghost churns while you type fast, it appears once at the pause (200-300 suits that complaint; `0` is fish parity, today's behavior). Any keystroke restarts the wait and dismisses a showing ghost instantly; Right/Alt+Right are unchanged the moment the ghost shows, and the knob changes *when* a suggestion is seen, never *which* one wins ([autosuggestions](autosuggestions.md)). Applies live. |
| `autosuggestions_aliases` | `{}` | The user-declared alias map, hand-edited in the config file (the map is author-sized, not toggle-sized): alias → expansion, `gc = "git checkout"`, re-targeting the specs and catalog completions at the expansion's words - a mapped alias ghosts what its expansion ghosts (`gc --dr` ghosts git's `--dry-run`, `gc che` ghosts `ckout`), with history still outranking always and silent over ssh. Authoritative for exactly what you declare: DropTerm never reads or parses your shell rc files and never runs anything in the session to discover aliases, and an accept still writes only the suggestion's suffix - never the expansion unless you accepted ghost text that spelled it ([autosuggestions](autosuggestions.md)). Chains resolve recursively (an alias mapping to another alias), depth-capped at 3 and cycle-safe. Applies live at the next typed prefix. |

The alias map is written by hand in `config.ron`, one expansion per declared alias:

```ron
// config.ron
(
    autosuggestions_aliases: {
        "gc": "git checkout",
    },
)
```

## Layer, focus, and panels

| Key | Values | Default | What it does |
|---|---|---|---|
| `layer` | `Overlay`, `Top` | `Top` | `Overlay` sits above fullscreen windows; `Top` — the default — sits below them but behaves better with input methods. Layer-shell desktops only; window mode (experimental) has no layers. |
| `keyboard_mode` | `Exclusive`, `OnDemand` | `Exclusive` | How the surface asks for keyboard focus. `Exclusive` always grabs the keyboard while shown; `OnDemand` is gentler but not auto-focused by every compositor. A fresh config keeps `hide_on_focus_loss` off, and a shown surface runs `OnDemand` while that switch is off, whatever this key says: an exclusive grab held by a stay-open surface would keep winning the keyboard back from every other input. `Exclusive` applies only with the switch on. |
| `respect_panel` | `true`/`false` | `true` | `true` places the drop-down inside the compositor's usable area instead of covering panels and docks, staying on its configured layer. Applies immediately — a shown drop-down re-places itself in place; a hidden one picks the value up on its next show. Layer-shell desktops only. In window mode (experimental) the switch is disabled and the setting has no effect: on GNOME the extension places the terminal inside the work area, below the top bar, so the panel is respected whatever the file says, and on X11 the window manager places the window ([known issues](known-issues.md)). On Windows the switch is disabled and pinned on: the setting has no effect - the taskbar is always kept clear, the drawer places inside the work area. |

With an autohide panel, the hidden panel still reserves its handle strip, so a respecting drop-down sits a few pixels below the screen edge. To cover panels and docks instead, write `false` — on a layer-shell desktop:

```ron
// config.ron
(
    respect_panel: false,
)
```

## Profiles

Profiles are named presets of what a tab runs, managed on [Settings](settings.md)' Profiles page - or hand-edited in `profiles.ron`, in this shape:

```ron
// ~/.config/io.github.l1br3_io.dropterm/profiles.ron
(
    profiles: [
        (
            name: "web-prod",
            command: "ssh web-prod",
            cwd: Some("/srv/web"),
            color_scheme: Some("Dracula"),
            font_size: Some(11),
            scrollback_lines: Some(50000),
            env: Some({
                "DROPTERM_PROFILE": "prod",
                "HTTP_PROXY": "http://bastion:3128",
            }),
        ),
        (name: "top", command: "htop"),
    ],
    default_profile: Some("web-prod"),
)
```

| Field | Default | What it does | Takes effect |
|---|---|---|---|
| `name` | required | The profile's id - matched exactly, case-sensitively. | - |
| `command` | required | The run line, split on whitespace like `args`. | next spawn |
| `cwd` | unset | Working directory; existence-checked at the spawn, never rewritten. | next spawn |
| `color_scheme` | unset | A built-in scheme name for this profile's tabs - one name, independent of light/dark mode. | on the config echo |
| `font_size` | unset | Font size in points for this profile's tabs. | on the config echo |
| `font_name` | unset | Font family for this profile's tabs; unset follows the global `font_name`. | on the config echo |
| `opacity` | unset | Background opacity for this profile's tabs, on the global `opacity`'s scale; unset follows the global `opacity`. | on the config echo |
| `scrollback_lines` | unset | Scrollback capacity; capacity is fixed when the terminal is created. | next spawn |
| `input_mode` | unset | Whether this profile's tabs show the suggestions - `Rich` (the ghost and the menu over the shell's line) or `Native` (the bare shell); unset follows the global `input_mode`. | live |
| `input_ghost` | unset | Ghost text over the prompt row for this profile's tabs; unset follows the global `input_ghost`. | on the config echo |
| `input_menu` | unset | The completion menu for this profile's tabs; unset follows the global `input_menu`. | on the config echo |
| `input_auto_popup` | unset | The menu popping up as you type for this profile's tabs; unset follows the global `input_auto_popup`. | on the config echo |
| `input_descriptions` | unset | Descriptions on this profile's menu rows; unset follows the global `input_descriptions`. | on the config echo |
| `input_badges` | unset | Type badges on this profile's menu rows; unset follows the global `input_badges`. | on the config echo |
| `input_icons` | unset | Icons on this profile's menu rows; unset follows the global `input_icons`. | on the config echo |
| `input_argument_hint` | unset | The argument hint line above this profile's menu; unset follows the global `input_argument_hint`. | on the config echo |
| `input_compact_rows` | unset | Compact menu rows for this profile's tabs; unset follows the global `input_compact_rows`. | on the config echo |
| `autosuggestions_paths_enabled` | unset | Path completion joining this profile's suggestions; unset follows the global `autosuggestions_paths_enabled`. | on the config echo |
| `autosuggestions_commands_enabled` | unset | Command-name completion joining this profile's suggestions; unset follows the global `autosuggestions_commands_enabled`. | on the config echo |
| `autosuggestions_history_context` | unset | History keeping its directory context for this profile's tabs; unset follows the global `autosuggestions_history_context`. | on the config echo |
| `autosuggestions_delay_ms` | unset | The suggest idle delay in milliseconds for this profile's tabs, any whole number up to 65535; unset follows the global `autosuggestions_delay_ms`. | on the config echo |
| `images_enabled` | unset | Inline images in this profile's tabs; unset follows the global `images_enabled`. | on the config echo |
| `env` | unset | Extra environment variables, merged over the inherited environment at spawn. | next spawn |
| `plugins` | unset | The ids of the plugins whose per-tab output (chips and titles, terminal events, script commands, context-menu rows) reaches this profile's tabs; unset runs every plugin. | next dispatch |
| `shell_integration` | unset | Whether this profile's shells get the integration injected; unset follows the global `shell_integration`. | next spawn |
| `bell_notification_enabled` | unset | Whether a bell in this profile's tabs posts a notification while the terminal is hidden; unset follows the global `bell_notification_enabled`. | at the next bell |
| `close_confirmation_enabled` | unset | Whether closing one of this profile's tabs asks first while it runs a process; unset follows the global `close_confirmation_enabled`. | at the next close |

The appearance fields resolve per field, never per profile: a set field wins, an unset field inherits the global value. A profile deleted while its tabs run degrades them to the global picks field by field, never rewritten, never an error. The window background follows the active tab's resolution, so the fallback background moves with a tab switch.

`env` values are verbatim strings - no expansion or interpolation, ever; keys must be non-empty and free of `=`. A profile whose `command` is blank (a hand-edited file) degrades to a plain shell and carries none of the profile's identity.

`default_profile` (default unset) sits beside the list in `profiles.ron` and names the profile plain new tabs launch: `Ctrl+Shift+T`, the tab bar `+`, the context menu's plain New Tab, a bare remote `new-tab`, and the fresh-startup tab all run it. A name the list no longer carries quietly falls back to the plain shell. Profiles are also launched six other ways - `new-tab --profile NAME`, the context menus' profile submenus and Switch Profile folders, and the tab bar `+`'s right-click dropdown. A Switch Profile pick respawns *that* tab in place under the chosen profile: the running command and scrollback are lost, while the slot, the activation, and a pinned rename stay.

## Keybindings

Keybindings are customized in Settings' Keybindings page or by hand in `keybinds.ron`. `custom_key_binds` (default empty - all defaults) maps one action id to one binding; the full action-id table lives in [keybindings](keybindings.md):

```ron
// ~/.config/io.github.l1br3_io.dropterm/keybinds.ron
(
    custom_key_binds: {
        "copy": (modifiers: [Ctrl, Alt], key: "C"),
        "activate_tab_3": (modifiers: [], key: "F2"),
    },
)
```

A binding spells modifier names (`Ctrl`, `Shift`, `Alt`, `Super`) plus a key name - single letters case-insensitive, named keys spelled out (`Tab`, `PageUp`, `F1`, `Space`). Rules:

- A custom binding replaces *all* of that action's default chords; removing the entry reverts to the defaults.
- A chord two actions claim resolves to the later id in the file.
- Entries with unknown ids or an empty key are skipped with a warning - never fatal.
- The map is watched live: the very next key press after a write uses the new bindings.

## Parked and reserved keys

One key loads and persists today but changes no behavior:

- `output` (default unset) is **reserved** for monitor selection - naming the Wayland output the drop-down shows on. Nothing reads it yet; see the [roadmap](https://github.com/l1br3-io/dropterm/blob/main/ROADMAP.md).

## The completions data file

One more file can live in the config directory beside the three `.ron` files: `completions.toml`, the autosuggestions' subcommand and flag table. The embedded core tier is built into the binary, `git`, `cargo`, `docker`, `systemctl`, and `npm` among its commands; this file extends the table with your own commands - a command you declare adds beside the built-ins, and a command you re-declare replaces its built-in entry whole. DropTerm ships that tier's file to start from: [`data/completions.toml`](https://github.com/l1br3-io/dropterm/blob/main/data/completions.toml) in the repository - ninety-two commands with menu descriptions, converted from withfig/autocomplete at a pinned version (MIT) - copy it to the config directory and edit from there. Whatever the file says reaches the screen only in [`rich` mode](rich-input.md#the-two-modes): the ghost and the completions menu need `input_mode` set to `Rich`, and under `native`, the default, an entry suggests nothing.

```toml
# ~/.config/io.github.l1br3_io.dropterm/completions.toml

# One table per command. `name` is the command word the table
# answers for - through the alias map too, so a mapped alias
# re-targets here exactly as it does the built-ins.
[[commands]]
name = "gh"

# Subcommands complete the first argument seat (`gh pr` ghosts
# and lists them). Every entry is a `name` plus an optional
# `description` - the completions menu shows it beside the row,
# dimmed; the ghost ignores descriptions (it is text only).
[[commands.subcommands]]
name = "pr"
description = "Manage pull requests"

[[commands.subcommands]]
name = "pr-check"

# Long flags complete the flag seat from any argument position
# (`gh --rep` finishes `--repo`). A flag's other forms - short
# ones included - belong in its `aliases`, never as their own
# entries: short forms are recognized, never suggested.
[[commands.flags]]
name = "--repo"
description = "Select another repository"
```

The shape is recursive: a `[[commands.subcommands]]` entry is itself a command, taking the same keys and its own `subcommands`, `flags`, and positional `args`, so `docker compose` and everything under it are described as `docker` is. A command or subcommand also takes `aliases` (its other names, `co` for `checkout`), `hidden` (suggested only when typed exactly), `priority` (a 0-100 ordering hint), and `filter_strategy` (`"prefix"`, the default, or `"fuzzy"`). A flag entry takes `aliases` for its other forms - short forms included, so the table knows a typed `-d` is `--detach`, while short forms themselves are never suggested - plus `persistent` (the flag rides into every subcommand), `exclusive_on` (flags that hide it once typed), `hidden`, `priority`, and the `args` it consumes. An `args` entry takes `optional`, `variadic` (consumes every following token), `command` (the argument is itself a command word - the `sudo` shape), `template` (`"filepaths"` or `"folders"`, a path-shaped argument), and literal `suggestions` (a list of `name` + `description` entries). Every key at every depth is optional with a default - an entry carrying none of them is the plain `name`-plus-`description` shape above - and the same rejection rule holds at every depth: an unknown key anywhere fails the whole file. The top level's `subcommands` and `flags` complete as they always have; the nested tiers ride the table for the completion walker that reads them.

Rules the loader holds:

- **No executable content - ever.** The schema rejects unknown keys, so a file carrying a `script` field (or any key the format does not define) fails whole: DropTerm logs at debug level and answers with the built-in table, never a half-loaded one. Data imports; scripts never arrive.
- The file is optional. No file, an unreadable file, or an invalid file is exactly the built-in behavior - the embedded floor and the installed tier, unchanged.
- **The installed tier is one file, first found.** The loader walks the user data directory (`~/.local/share` on Linux) ahead of the system data directories, each under the app id, and reads the first `completions-extended.toml` it meets. A file at `~/.local/share/io.github.l1br3_io.dropterm/completions-extended.toml` therefore stands in for the packaged one whole, and *Extended completions* switches that file off with it. That seat belongs to the package; an override belongs in this file, which replaces the one command it re-declares and leaves every other alone.
- Entries sort by name at load (the match policy - strict prefix, must extend, shortest wins, ties alphabetical - rides sorted lists); an unsorted file is fine.
- An edit applies live: the file is watched alongside the `.ron` files, so saving it reloads the table, and tabs already open pick it up at their next typed prefix. A tab you open reads it fresh.

