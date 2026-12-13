# PLAN — the plugin figures

Written before geometry. Every visible string below is verbatim from the
plugin sources (truth notes at the bottom).

## The object

A flat DropTerm window: the tab strip at the top, the pane with a real idle
session, the chips band at the bottom edge, and the right rail when a figure
needs it. Drawn 2D, no scenery — the window is the whole figure. Each figure
configures the same renderer so the plugin's surface is the lit accent,
wearing the plugin's own colors.

## Color

- Window chrome and terminal text use the app's default scheme (GitHub Dark /
  GitHub Light, `dropterm/src/core/theme_source.rs`): fg `#e6edf3`/`#1f2328`,
  accent (bright blue) `#2f81f7`/`#0969da`, red `#ff7b72`/`#cf222e`, green
  `#3fb950`/`#116329`, bright_yellow `#e3b341`/`#633c01`. Grounds: pane
  `#0d1117`/`#ffffff`, strip/band `#161b22`/`#f4f4f5`, chips `#1b1f24`/`#e4e4e7`,
  borders `#27272a`/`#e4e4e7` (the docs site's own tokens where they exist).
- Every token has a dark and a light value (`lib/theme.mjs`), keyed on the
  `data-theme` attribute each SVG carries.
- Plugins that set fixed hexes (tab-rows: `#331122`/`#ff9999`) keep them in
  both themes, because that is what the plugin paints.

## The shared window (all figures)

- **Tab strip**: `Terminal 1` active (accent fill, on-accent label), `Terminal 2`,
  a `+` for a new tab; close marks on each tab.
- **Pane**: `$ just check`, its `ok  fmt · clippy · test · docs-check` line,
  then the prompt `$` with block cursor and the app's ghost suggestion
  `just check` (DropTerm's own, not a plugin surface). History stacks upward
  toward the prompt, as a terminal does. Figures whose plugin types into the
  pane (paste-uptime, toggle-greet) replace this session with their own lines.
- **Chips band**: gapped glyph chips, verbatim core-chips formats: `○ zsh`,
  `⌂ ~/dropterm4`, `⎇ main`, `⧗ build 2:41`, `◷ 12:34`. No separators
  (retired), no `↑` chip unless the pane is scrolled, no activity/pasted chips
  (absent at zero/visible).
- **Rail**: drawn only in the seven rail figures (clipboard-history, tasks,
  deploy-progress, build-log, job-spawn, tab-tools, color-showcase) - the
  app's rail is gated off by default, which the captions say.

## The figures — surface, accent, caption source

All twenty-eight examples plus the shipped core chips and core labels
stand, one card each on the gallery page, grouped by the surface each
takes, core last.
Every figure lights one surface; color-showcase lights more than one
at once - the band, the strip, the rail and a dialog, all from one
sheet.

| Figure | Surface drawn | Lit accent |
|---|---|---|
| `paste-uptime` | the chord's typed line at the prompt (`uptime -p` format) | typed line, fg |
| `selection-tools` | context menu over a selection: `Upper case`, `Lower case` above a divider and `Settings…` | accent selection highlight |
| `pomodoro` | chips band gains `◐ 24:59` | scheme red |
| `deploy-where` | pick dialog over the pane: **Deploy where?**, `Staging` (accent focus ring), `Production` (danger red) | accent + red |
| `remote-chip` | chips band gains `⇅ somewhere` | fg on the destination |
| `clipboard-history` | rail section **Clipboard**: three clips, newest first | fg rows |
| `tasks-panel` | rail section **Tasks**: field `Filter…`, `○ ship the examples`, `◉ update the docs` | green on the done row |
| `deploy-panel` | the Panel floated: titled window **Deploy**, `Dock` button, `Deploy target: this machine` | window |
| `deploy-progress` | `◐ Deploying 30%` LEADS the chips band; rail **Deploy**: `Step 3 of 10. Click the chip to cancel.` | fg chip + section |
| `build-log` | rail output channel **build**: `job started 14:03:22`, `Linux`, the uptime lines, `job done` (green) | green done line |
| `ssh-profiles` | the strip's `+` folder open: `New tab`, then `web-prod`, `db-staging`, `build-box` | fg rows |
| `toggle-greet` | `greet` typed: the formal greeting, `Have a good one.`, `-- you` | fg block |
| `tab-titles-by-dir` | tabs named by directory: `dropterm4`, `docs`, `deploy` + a `remote` profile badge | badge |
| `tab-rows` | remote tab filled: `⧉ ⇄ web-prod` | the fixed pair `#331122`/`#ff9999` |
| `tab-tools` | rail section **Tabs**: one row per tab, the current one ringed in accent | accent ring |
| `bell-notify` | notification card beside the window: **DropTerm**, `Tab 3 rang the bell` | inverted card |
| `job-exit` | notification card: **DropTerm**, `Tab 3: job finished (exit 0)` | inverted card |
| `accent-styles` | active tab title accent + bold; scrolled chip `↑12` bright yellow; scrolled session | accent + bright_yellow |
| `color-showcase` | chips band gains four swatch chips and the palette name chip; classed tabs; rail **Palette** (name, four fill rows, six specimens); the palette card over the pane | the candy fills, their measured inks, and the token inks |
| `bottom-band` | dock strip below the chips band, chip `❯ dropterm4` | accent blue |
| `dir-history` | the return trip's `cd '/tmp'` written at the prompt as if typed | typed line, fg |
| `project-go` | the pick dialog **Go to project**: `app` (accent focus ring), `dropterm`, `notes` | accent |
| `command-watch` | chips band gains `▶ running` behind the clock; `sleep 30` typed at the prompt | fg |
| `pane-note` | chips band gains `deploying` behind the clock; the README's printf typed at the prompt | fg |
| `job-spawn` | rail output channel **job**: `job 1 started` (dim), `job 1 exited 0,` / `wrote: done` | fg rows |
| `link-guard` | the pane's printed `dropterm://dropterm.quit` underlined; the verdict chip `quit is refused from a link` leads the band | scheme red |
| `link-opener` | the pane's printed `http://localhost:3000` underlined, the prompt alive below; the window stays put | fg underline |
| `core-chips` | the full chips band (all eight views, incl. `●` attention and `▦ 3 images`) + the band's right-click menu | band |

Captions live in `docs/docs/plugin-gallery.md` (one per figure, true to the
sources) and each example's README embeds its figure above its walkthrough.

## Truth notes

- deploy-where never types into the pane: inside `slot-event` the `send_text`
  verb drops; the only output is the log line `deploy-where: picked staging|prod`.
- pomodoro at rest shows no chip; the figure draws the running state (`◐ 24:59`).
- The scrolled chip exists only when the pane is scrolled; only the
  accent-styles figure shows it (its rule targets `chip.scrolled`), with the
  prompt scrolled off and four history lines filling the pane.
- tasks-panel's done row is green with `◉`; undone rows are default color with
  `○`. The README's own walkthrough task is `ship the examples`; the second row
  (`update the docs`) is a stand-in task a user could have added.
- core-chips chips carry no separators; gaps only. The chips band's edge is
  `free` (bottom of the column); the bottom-band figure's dock strip stands
  below it.
- tab-rows' remote tab is inactive — the active tab keeps its own highlight.
- accent-styles draws the active tab as the README describes the result —
  accent, bold title — rather than accent text on the app's own accent fill,
  which would be unreadable.
- Glyphs are SVG text drawn by the viewer's fonts; all in use (◐ ○ ● ◉ ⌂ ⎇ ⧗
  ◷ ❯ ⧉ ⇄ ↑ ▦ ⇅) render monochrome in the common mono fallbacks.
- Clipboard rows, the Tasks second row and the uptime string are stand-ins for
  user/machine content - the plugin's contract is "whatever the user copied /
  added / the machine reports", and each caption says so where it matters.
- tab-tools' README mentions a switcher badge on the current tab, but the
  shipped code answers `{}` from tab_chips (it paints nothing) - the figure
  draws the rail view, which is what the code produces.
- The right rail is gated (Settings → Side Panel → Show the right side panel);
  the rail figures' captions note it.
- The two link figures underline their printed addresses: a link hit draws
  underlined on the grid (the draw hooks in `engine/links.rs`).
- link-guard's verdict renders as one chip leading the band in the scheme's
  attention red - the refused paste's own seat (`app_shell/bands.rs`, the
  link-verdict chip) - not a line in the pane.
- command-watch's and pane-note's chips stand behind the clock: the shell's
  own chips (progress, refusal, verdict) lead the band, plugin chips follow
  in registration order.
- job-spawn's result row wraps in the rail's width; the figure lays it out
  in two lines, the way deploy-progress's note does.
- color-showcase draws the candy palette as its one sheet: the swatch labels
  are the manifest's hexes, the name chip spells `Candy` in the four ink
  tokens, the rail rows read `<hex> - <token>`, the six specimens are the
  script's fixed spans, and the card is `Palette: Candy` with the script's
  three lines and its three buttons. The fixed fills and inks hold in both
  themes; the token inks wear the app's default schemes
  (`theme_source.rs`).
