# Coverage map — the gallery against the vocabulary

Every surface in the vocabulary table
(`dropterm/src/core/plugins_vocabulary.rs`, the contract's single
source of names) against the gallery at
[`examples/`](examples/README.md), one row per name, nothing silently
absent. A row is one of three things:

- **Covered** — the demonstrating example dir(s) and file(s) name it.
- **Waived** — no example carries it, with the reason. A waiver is a
  ruling, not an omission: the surface is retired, reserved,
  incidental to an already-demonstrated shape, or has no honest
  one-concept example (decision 7: one concept per directory).
- **Gap** — no example carries it and none of the waiver reasons
  holds. Gaps are the input to the owner's gap pick
  (`tasks/plugin-examples.md`, the checkpoint before Task 4); the
  candidate examples are listed at the bottom.

State of the gallery: ten dirs, read at HEAD `df81c997`, 2026-12-02.
The measured baseline (`SPEC.md`) named the sparse surfaces; each
appears below covered, waived, or a gap.

## Manifest keys

| Surface | Demonstrated by |
|---|---|
| `name` | every example (`plugin.json`) |
| `commands` | [paste-uptime](examples/paste-uptime/README.md), [selection-tools](examples/selection-tools/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [tasks-panel](examples/tasks-panel/README.md) (`plugin.json`) |
| `settings` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `profiles` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `bands` | [bottom-band](examples/bottom-band/README.md) (`plugin.json`) |
| `panels` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |
| `menu` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |
| `permissions` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `styles` | [accent-styles](examples/accent-styles/README.md) (`plugin.json`) |
| `activation` | [bell-notify](examples/bell-notify/README.md), [remote-chip](examples/remote-chip/README.md), [clipboard-history](examples/clipboard-history/README.md), [tab-titles-by-dir](examples/tab-titles-by-dir/README.md) (`plugin.json`) |

## Command keys

| Surface | Demonstrated by |
|---|---|
| `id` | [paste-uptime](examples/paste-uptime/README.md) and every commands example (`plugin.json`) |
| `description` | [paste-uptime](examples/paste-uptime/README.md) and every commands example (`plugin.json`) |

## Setting-row keys

| Surface | Demonstrated by |
|---|---|
| `key` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `type` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `label` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `default` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `description` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `enum` | [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |

## Setting kinds

| Surface | Demonstrated by |
|---|---|
| `number` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `boolean` | [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `string` | waived — incidental: the row shape is clipboard-history's; only the type word changes |
| `enum` | [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `array` | **gap** — a structured settings value; likely a waive at the pick (no honest one-concept plugin centers on it) |
| `object` | **gap** — a structured settings value; likely a waive at the pick |

## Profile keys

| Surface | Demonstrated by |
|---|---|
| `id` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `name` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `command` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `cwd` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `env` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `color-scheme` | waived — incidental: a one-key variant of ssh-profiles' demonstrated row shape |
| `font-size` | waived — incidental: a one-key variant of ssh-profiles' demonstrated row shape |
| `scrollback-lines` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |

## Band keys

| Surface | Demonstrated by |
|---|---|
| `id` | [bottom-band](examples/bottom-band/README.md) (`plugin.json`) |
| `edge` | [bottom-band](examples/bottom-band/README.md) (`plugin.json`) |

## Edge words

| Surface | Demonstrated by |
|---|---|
| `top` | waived — incidental: the same `edge` key's other value; bottom-band teaches the key |
| `bottom` | [bottom-band](examples/bottom-band/README.md) (`plugin.json`) |
| `free` | waived — incidental: the same `edge` key's other value; bottom-band teaches the key |

## Panel keys

| Surface | Demonstrated by |
|---|---|
| `id` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |
| `title` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |
| `on_summon` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |

## Summon words

| Surface | Demonstrated by |
|---|---|
| `reveal` | waived — incidental: the same `on_summon` key's other value (and the default when the key is absent); deploy-panel teaches the key |
| `float` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |

## Menu-row keys

| Surface | Demonstrated by |
|---|---|
| `label` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |
| `command` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |
| `when` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |

## When words

| Surface | Demonstrated by |
|---|---|
| `selection` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |
| `word` | waived — incidental: one value of the same `when` key; selection-tools teaches the key |

## Permission slugs

| Surface | Demonstrated by |
|---|---|
| `clipboard-watch` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |

## Activation tokens

| Surface | Demonstrated by |
|---|---|
| `on_startup` | [bell-notify](examples/bell-notify/README.md), [remote-chip](examples/remote-chip/README.md), [clipboard-history](examples/clipboard-history/README.md), [tab-titles-by-dir](examples/tab-titles-by-dir/README.md) (`plugin.json`) |
| `on_startup_finished` | waived — incidental: a load-timing variant of `on_startup` (docs/docs/plugins.md: the first-frame rule); no honest one-concept plugin centers on it |
| `on_command:<id>` | [paste-uptime](examples/paste-uptime/README.md) — implicit: every declared command derives it (docs/docs/plugins.md, Activation) |

## Style-rule keys

| Surface | Demonstrated by |
|---|---|
| `selector` | [accent-styles](examples/accent-styles/README.md) (`plugin.json`, `plugin.lua`) |
| `declarations` | [accent-styles](examples/accent-styles/README.md) (`plugin.json`, `plugin.lua`) |

## Terminal events

| Surface | Demonstrated by |
|---|---|
| `bell` | [bell-notify](examples/bell-notify/README.md) (`plugin.lua`) |
| `exit` | [job-exit](examples/job-exit/README.md) (`plugin.lua`) |
| `child-exit` | [job-exit](examples/job-exit/README.md) (`plugin.lua`) |
| `title` | waived — the provider side of titles is [tab-titles-by-dir](examples/tab-titles-by-dir/README.md) (`tab_title`); the event side adds no concept beyond bell-notify's registration pattern |
| `title-reset` | waived — same: see `title` |
| `focus-gained` | waived — the registration pattern is bell-notify's; no honest one-concept plugin centers on focus |
| `focus-lost` | waived — same: see `focus-gained` |

## Other bus events

| Surface | Demonstrated by |
|---|---|
| `clipboard-change` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.lua`) |
| `status-refresh` | [tasks-panel](examples/tasks-panel/README.md) (`plugin.lua`) |
| `slot-event` | [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [deploy-where](examples/deploy-where/README.md), [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |

## Module names

| Surface | Demonstrated by |
|---|---|
| `on` | [bell-notify](examples/bell-notify/README.md), [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `emit` | [tasks-panel](examples/tasks-panel/README.md) (`plugin.lua`) |
| `styles` | **gap** — shared with the `styles` manifest key |
| `status_segment` | waived — retired 2026-11-29 (panel-bands): a status chip in the `chips` band replaces it; the table carries the retirement on the row; never documented as live |
| `tab_title` | [tab-titles-by-dir](examples/tab-titles-by-dir/README.md) (`plugin.lua`) |
| `tab_chips` | [tab-titles-by-dir](examples/tab-titles-by-dir/README.md) (`plugin.lua`) |
| `command` | [paste-uptime](examples/paste-uptime/README.md), [selection-tools](examples/selection-tools/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [tasks-panel](examples/tasks-panel/README.md) (`plugin.lua`) |
| `send_text` | [paste-uptime](examples/paste-uptime/README.md), [selection-tools](examples/selection-tools/README.md) (`plugin.lua`) |
| `dialog` | [pomodoro](examples/pomodoro/README.md), [tasks-panel](examples/tasks-panel/README.md) (`plugin.lua`) |
| `panel_view` | [remote-chip](examples/remote-chip/README.md), [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `output` | [build-log](examples/build-log/README.md) (`plugin.lua`) |
| `state` | [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `progress` | [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `tabs` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `clipboard` | [clipboard-history](examples/clipboard-history/README.md) (`clipboard.write`, `plugin.lua`) |
| `panels` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.lua`) |

## Nested calls

| Surface | Demonstrated by |
|---|---|
| `state.get` | [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `state.set` | same four examples as `state.get` (`plugin.lua`) |
| `progress.open` | [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `progress.advance` | [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `progress.finish` | [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `tabs.new` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.select` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.close` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.rename` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.duplicate` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.move` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.pin` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `panels.open` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.lua`) |
| `panels.float` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.lua`) |
| `panels.dock` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.lua`) |
| `clipboard.read` | waived — incidental: clipboard-history demonstrates the module and its permission; read is the same surface's other verb |
| `clipboard.write` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.lua`) |
| `output.line` | [build-log](examples/build-log/README.md) (`plugin.lua`) |
| `output.clear` | [build-log](examples/build-log/README.md) (`plugin.lua`) |

## Container words

Advisory rows (decision 9): a container may name any standing band id,
so the lint warns and never errors. The examples use the words
legally; the warnings on `dropterm plugin validate` are the advisory
lint, not faults.

| Surface | Demonstrated by |
|---|---|
| `chips` | [remote-chip](examples/remote-chip/README.md), [pomodoro](examples/pomodoro/README.md) (`plugin.lua`) |
| `right-rail` | [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `left-rail` | waived — incidental: the mirror of the demonstrated `right-rail` |

## Id grammar

| Surface | Demonstrated by |
|---|---|
| `lowercase-slug` | every example — the dir names, command ids, profile ids, and view ids all follow it |
| `tab-strip` | waived — reserved: the shell's own band id (`plugins_manifest::SHELL_BAND_ID`); a manifest band may not take it, so nothing may demonstrate it |

## Outside the vocabulary table (from the measured baseline)

Dialog kinds are not vocabulary rows; the baseline counted three.

| Surface | Demonstrated by |
|---|---|
| plain dialog (`body` + `buttons`) | [pomodoro](examples/pomodoro/README.md) (`plugin.lua`) |
| `input` dialog | [tasks-panel](examples/tasks-panel/README.md) (`plugin.lua`) |
| `pick` dialog | [deploy-where](examples/deploy-where/README.md) (`plugin.lua`) |

## The gap list (the checkpoint's outcome)

The checkpoint of 2026-12-02 picked all eight candidates; each landed
as its example (deploy-panel, tab-tools, build-log, job-exit,
accent-styles, bottom-band, toggle-greet, deploy-where) and its rows
flipped above. What remains a named gap:

- **Structured settings values** — the `array` and `object` kinds: no
  honest one-concept plugin centers on them. Waive or example at a
  future pass, owner's call.
