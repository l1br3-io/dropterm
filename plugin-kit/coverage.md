# Coverage map: every name, and the example that shows it

Start here when you know the name and want the example. Each row is one
name of the plugin contract's vocabulary, the set `dropterm plugin docs`
prints, and the example that demonstrates it, or the reason none does.
A pin keeps every row true to the files: a cited example really uses
the name, an example that uses the name is cited, and a waived name is
used nowhere.

A row is one of three things:

- **Covered**: the demonstrating example dir(s), and the file the name
  lives in: `plugin.json` for manifest keys and words, `plugin.lua`
  for calls and events.
- **Waived**: no example carries it, and the reason says why. The
  surface is retired, reserved, or a one-value variant of a key an
  example already teaches, and no example is promised; or the module
  that ships the demonstrating example is named, and the row becomes
  its citation when that example lands.
- **Gap**: no example carries it and no waiver reason holds. None is
  named today.

To reach an example's walkthrough, follow its link; each README names
the surfaces its files demonstrate.

## Manifest keys

| Name | Demonstrated by |
|---|---|
| `name` | every example (`plugin.json`) |
| `commands` | [paste-uptime](examples/paste-uptime/README.md), [selection-tools](examples/selection-tools/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [tasks-panel](examples/tasks-panel/README.md), [accent-styles](examples/accent-styles/README.md), [build-log](examples/build-log/README.md), [deploy-panel](examples/deploy-panel/README.md), [deploy-where](examples/deploy-where/README.md), [tab-tools](examples/tab-tools/README.md), [toggle-greet](examples/toggle-greet/README.md), [color-showcase](examples/color-showcase/README.md), [tab-menu](examples/tab-menu/README.md), [dir-history](examples/dir-history/README.md), [project-go](examples/project-go/README.md), [job-spawn](examples/job-spawn/README.md) (`plugin.json`) |
| `settings` | [clipboard-history](examples/clipboard-history/README.md), [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `profiles` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `bands` | [bottom-band](examples/bottom-band/README.md) (`plugin.json`) |
| `panels` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |
| `menu` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |
| `tab-menu` | [tab-menu](examples/tab-menu/README.md) (`plugin.json`) |
| `permissions` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `styles` | [accent-styles](examples/accent-styles/README.md), [tab-rows](examples/tab-rows/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.json`) |
| `activation` | [paste-uptime](examples/paste-uptime/README.md), [selection-tools](examples/selection-tools/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [tasks-panel](examples/tasks-panel/README.md), [accent-styles](examples/accent-styles/README.md), [build-log](examples/build-log/README.md), [deploy-panel](examples/deploy-panel/README.md), [deploy-where](examples/deploy-where/README.md), [tab-tools](examples/tab-tools/README.md), [toggle-greet](examples/toggle-greet/README.md), [bell-notify](examples/bell-notify/README.md), [bottom-band](examples/bottom-band/README.md), [clipboard-history](examples/clipboard-history/README.md), [job-exit](examples/job-exit/README.md), [remote-chip](examples/remote-chip/README.md), [tab-titles-by-dir](examples/tab-titles-by-dir/README.md), [tab-rows](examples/tab-rows/README.md), [color-showcase](examples/color-showcase/README.md), [tab-menu](examples/tab-menu/README.md), [link-guard](examples/link-guard/README.md), [link-opener](examples/link-opener/README.md), [dir-history](examples/dir-history/README.md), [command-watch](examples/command-watch/README.md), [pane-note](examples/pane-note/README.md), [project-go](examples/project-go/README.md), [job-spawn](examples/job-spawn/README.md) (`plugin.json`)

## Command keys

| Name | Demonstrated by |
|---|---|
| `id` | [paste-uptime](examples/paste-uptime/README.md), [selection-tools](examples/selection-tools/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [tasks-panel](examples/tasks-panel/README.md), [accent-styles](examples/accent-styles/README.md), [build-log](examples/build-log/README.md), [deploy-panel](examples/deploy-panel/README.md), [deploy-where](examples/deploy-where/README.md), [tab-tools](examples/tab-tools/README.md), [toggle-greet](examples/toggle-greet/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.json`) |
| `description` | [paste-uptime](examples/paste-uptime/README.md), [selection-tools](examples/selection-tools/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [tasks-panel](examples/tasks-panel/README.md), [accent-styles](examples/accent-styles/README.md), [build-log](examples/build-log/README.md), [deploy-panel](examples/deploy-panel/README.md), [deploy-where](examples/deploy-where/README.md), [tab-tools](examples/tab-tools/README.md), [toggle-greet](examples/toggle-greet/README.md), [color-showcase](examples/color-showcase/README.md), [tab-menu](examples/tab-menu/README.md), [dir-history](examples/dir-history/README.md), [project-go](examples/project-go/README.md), [job-spawn](examples/job-spawn/README.md) (`plugin.json`) |

## Setting-row keys

| Name | Demonstrated by |
|---|---|
| `key` | [clipboard-history](examples/clipboard-history/README.md), [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `type` | [clipboard-history](examples/clipboard-history/README.md), [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `label` | [clipboard-history](examples/clipboard-history/README.md), [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `default` | [clipboard-history](examples/clipboard-history/README.md), [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `description` | [clipboard-history](examples/clipboard-history/README.md), [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `enum` | [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |

## Setting kinds

| Name | Demonstrated by |
|---|---|
| `number` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `boolean` | [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `string` | waived: the row shape is clipboard-history's number row; only the type word changes |
| `enum` | [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `array` | [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |
| `object` | [toggle-greet](examples/toggle-greet/README.md) (`plugin.json`) |

## Profile keys

| Name | Demonstrated by |
|---|---|
| `id` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `name` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `command` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `cwd` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `env` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |
| `color-scheme` | waived: a one-key variant of the row ssh-profiles teaches |
| `font-size` | waived: a one-key variant of the row ssh-profiles teaches |
| `scrollback-lines` | [ssh-profiles](examples/ssh-profiles/README.md) (`plugin.json`) |

## Band keys

| Name | Demonstrated by |
|---|---|
| `id` | [bottom-band](examples/bottom-band/README.md) (`plugin.json`) |
| `edge` | [bottom-band](examples/bottom-band/README.md) (`plugin.json`) |

## Edge words

| Name | Demonstrated by |
|---|---|
| `top` | waived: the other value of the `edge` key bottom-band teaches |
| `bottom` | [bottom-band](examples/bottom-band/README.md) (`plugin.json`) |
| `free` | waived: the other value of the `edge` key bottom-band teaches |

## Panel keys

| Name | Demonstrated by |
|---|---|
| `id` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |
| `title` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |
| `on_summon` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |

## Summon words

| Name | Demonstrated by |
|---|---|
| `reveal` | waived: the `on_summon` default when the key is absent; deploy-panel teaches the key with its other value |
| `float` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.json`) |

## Menu-row keys

| Name | Demonstrated by |
|---|---|
| `label` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |
| `command` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |
| `when` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |

## When words

| Name | Demonstrated by |
|---|---|
| `selection` | [selection-tools](examples/selection-tools/README.md) (`plugin.json`) |
| `word` | waived: the other value of the `when` key selection-tools teaches |

## Tab-menu-row keys

| Name | Demonstrated by |
|---|---|
| `label` | [tab-menu](examples/tab-menu/README.md) (`plugin.json`) |
| `command` | [tab-menu](examples/tab-menu/README.md) (`plugin.json`) |

## Permission slugs

| Name | Demonstrated by |
|---|---|
| `clipboard-watch` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.json`) |
| `link-watch` | waived: no example declares it; `link-guard` answers `link-open` alone, and no example watches hovers |

## Activation tokens

| Name | Demonstrated by |
|---|---|
| `on_startup` | [bell-notify](examples/bell-notify/README.md), [remote-chip](examples/remote-chip/README.md), [clipboard-history](examples/clipboard-history/README.md), [tab-titles-by-dir](examples/tab-titles-by-dir/README.md), [bottom-band](examples/bottom-band/README.md), [job-exit](examples/job-exit/README.md), [tab-rows](examples/tab-rows/README.md), [color-showcase](examples/color-showcase/README.md), [link-guard](examples/link-guard/README.md), [link-opener](examples/link-opener/README.md), [dir-history](examples/dir-history/README.md), [command-watch](examples/command-watch/README.md), [pane-note](examples/pane-note/README.md), [job-spawn](examples/job-spawn/README.md) (`plugin.json`) |
| `on_startup_finished` | waived: a load-timing variant of `on_startup`; bell-notify teaches loading at startup |
| `on_command:<id>` | [paste-uptime](examples/paste-uptime/README.md) and every example declaring `commands` (`plugin.json`): each declared command derives one |

## Style-rule keys

| Name | Demonstrated by |
|---|---|
| `selector` | [accent-styles](examples/accent-styles/README.md), [tab-rows](examples/tab-rows/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.json`, `plugin.lua`)
| `declarations` | [accent-styles](examples/accent-styles/README.md), [tab-rows](examples/tab-rows/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.json`, `plugin.lua`)

## Terminal events

| Name | Demonstrated by |
|---|---|
| `bell` | [bell-notify](examples/bell-notify/README.md) (`plugin.lua`) |
| `exit` | [job-exit](examples/job-exit/README.md) (`plugin.lua`) |
| `cwd-changed` | [dir-history](examples/dir-history/README.md) (`plugin.lua`) |
| `command-started` | [command-watch](examples/command-watch/README.md) (`plugin.lua`) |
| `child-exit` | [job-exit](examples/job-exit/README.md), [command-watch](examples/command-watch/README.md) (`plugin.lua`) |
| `title` | waived: the registration pattern is bell-notify's; the provider side of titles is tab-titles-by-dir |
| `title-reset` | waived: the registration pattern is bell-notify's; the provider side of titles is tab-titles-by-dir |
| `user-var-changed` | [pane-note](examples/pane-note/README.md) (`plugin.lua`) |
| `focus-gained` | waived: the registration pattern is bell-notify's |
| `focus-lost` | waived: the registration pattern is bell-notify's |
| `link-open` | [link-guard](examples/link-guard/README.md), [link-opener](examples/link-opener/README.md) (`plugin.lua`) |
| `link-hover` | waived: no example declares it; the `link-watch` permission it needs is waived above, and the registration pattern is bell-notify's |

## Other bus events

| Name | Demonstrated by |
|---|---|
| `clipboard-change` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.lua`) |
| `status-refresh` | [tasks-panel](examples/tasks-panel/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.lua`): the one reserved emit word, emitted and never listened for |
| `slot-event` | [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [deploy-where](examples/deploy-where/README.md), [tab-tools](examples/tab-tools/README.md), [tab-rows](examples/tab-rows/README.md), [color-showcase](examples/color-showcase/README.md), [project-go](examples/project-go/README.md) (`plugin.lua`)

## Module names

| Name | Demonstrated by |
|---|---|
| `on` | [bell-notify](examples/bell-notify/README.md), [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [deploy-where](examples/deploy-where/README.md), [job-exit](examples/job-exit/README.md), [tab-tools](examples/tab-tools/README.md), [tab-rows](examples/tab-rows/README.md), [color-showcase](examples/color-showcase/README.md), [link-guard](examples/link-guard/README.md), [link-opener](examples/link-opener/README.md), [dir-history](examples/dir-history/README.md), [command-watch](examples/command-watch/README.md), [pane-note](examples/pane-note/README.md), [project-go](examples/project-go/README.md), [job-spawn](examples/job-spawn/README.md) (`plugin.lua`) |
| `emit` | [tasks-panel](examples/tasks-panel/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.lua`) |
| `styles` | [accent-styles](examples/accent-styles/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.lua`) |
| `status_segment` | waived: retired; a status chip in the `chips` band replaces it, as [remote-chip](examples/remote-chip/README.md) shows |
| `tab_title` | [tab-titles-by-dir](examples/tab-titles-by-dir/README.md) (`plugin.lua`) |
| `tab_chips` | [tab-titles-by-dir](examples/tab-titles-by-dir/README.md), [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tab_rows` | [tab-rows](examples/tab-rows/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.lua`) |
| `command` | [paste-uptime](examples/paste-uptime/README.md), [selection-tools](examples/selection-tools/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [tasks-panel](examples/tasks-panel/README.md), [accent-styles](examples/accent-styles/README.md), [build-log](examples/build-log/README.md), [deploy-panel](examples/deploy-panel/README.md), [deploy-where](examples/deploy-where/README.md), [tab-tools](examples/tab-tools/README.md), [toggle-greet](examples/toggle-greet/README.md), [color-showcase](examples/color-showcase/README.md), [tab-menu](examples/tab-menu/README.md), [dir-history](examples/dir-history/README.md), [project-go](examples/project-go/README.md), [job-spawn](examples/job-spawn/README.md) (`plugin.lua`) |
| `send_text` | [paste-uptime](examples/paste-uptime/README.md), [selection-tools](examples/selection-tools/README.md), [toggle-greet](examples/toggle-greet/README.md), [dir-history](examples/dir-history/README.md) (`plugin.lua`) |
| `open_url` | [link-opener](examples/link-opener/README.md) (`plugin.lua`) |
| `hide` | waived: no example calls it |
| `run` | waived: no example calls it; the host's own floor is the caller (the embedded `core-links` plugin, a host file and no kit example) |
| `dialog` | [pomodoro](examples/pomodoro/README.md), [tasks-panel](examples/tasks-panel/README.md), [deploy-where](examples/deploy-where/README.md), [tab-tools](examples/tab-tools/README.md), [color-showcase](examples/color-showcase/README.md), [project-go](examples/project-go/README.md) (`plugin.lua`) |
| `panel_view` | [remote-chip](examples/remote-chip/README.md), [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [bottom-band](examples/bottom-band/README.md), [deploy-panel](examples/deploy-panel/README.md), [tab-tools](examples/tab-tools/README.md), [color-showcase](examples/color-showcase/README.md), [command-watch](examples/command-watch/README.md), [pane-note](examples/pane-note/README.md) (`plugin.lua`) |
| `output` | [build-log](examples/build-log/README.md), [color-showcase](examples/color-showcase/README.md), [job-spawn](examples/job-spawn/README.md) (`plugin.lua`) |
| `state` | [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [color-showcase](examples/color-showcase/README.md), [dir-history](examples/dir-history/README.md) (`plugin.lua`) |
| `progress` | [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `tabs` | [tab-tools](examples/tab-tools/README.md), [tab-rows](examples/tab-rows/README.md), [tab-menu](examples/tab-menu/README.md), [project-go](examples/project-go/README.md) (`plugin.lua`)
| `clipboard` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.lua`) |
| `panels` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.lua`) |
| `spawn` | [job-spawn](examples/job-spawn/README.md) (`plugin.lua`) |

## Nested calls

| Name | Demonstrated by |
|---|---|
| `state.get` | [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [color-showcase](examples/color-showcase/README.md), [dir-history](examples/dir-history/README.md) (`plugin.lua`) |
| `state.set` | [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [pomodoro](examples/pomodoro/README.md), [deploy-progress](examples/deploy-progress/README.md), [color-showcase](examples/color-showcase/README.md), [dir-history](examples/dir-history/README.md) (`plugin.lua`) |
| `progress.open` | [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `progress.advance` | [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `progress.finish` | [deploy-progress](examples/deploy-progress/README.md) (`plugin.lua`) |
| `tabs.new` | [tab-tools](examples/tab-tools/README.md), [project-go](examples/project-go/README.md) (`plugin.lua`) |
| `tabs.select` | [tab-tools](examples/tab-tools/README.md), [project-go](examples/project-go/README.md) (`plugin.lua`) |
| `tabs.close` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.rename` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.duplicate` | [tab-tools](examples/tab-tools/README.md), [tab-rows](examples/tab-rows/README.md) (`plugin.lua`)
| `tabs.move` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.pin` | [tab-tools](examples/tab-tools/README.md) (`plugin.lua`) |
| `tabs.label` | [tab-menu](examples/tab-menu/README.md) (`plugin.lua`) |
| `tabs.list` | [project-go](examples/project-go/README.md) (`plugin.lua`) |
| `panels.open` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.lua`) |
| `panels.float` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.lua`) |
| `panels.dock` | [deploy-panel](examples/deploy-panel/README.md) (`plugin.lua`) |
| `clipboard.read` | waived: the other verb of the module clipboard-history teaches, which writes |
| `clipboard.write` | [clipboard-history](examples/clipboard-history/README.md) (`plugin.lua`) |
| `output.line` | [build-log](examples/build-log/README.md), [color-showcase](examples/color-showcase/README.md), [job-spawn](examples/job-spawn/README.md) (`plugin.lua`: a call on the handle `dropterm.output` returns) |
| `output.clear` | [build-log](examples/build-log/README.md), [job-spawn](examples/job-spawn/README.md) (`plugin.lua`: a call on the handle `dropterm.output` returns) |

## Container words

A container names a standing band by its id. The words below are the
ones the shell ships; the referee notes their use as advisory, never a
fault.

| Name | Demonstrated by |
|---|---|
| `chips` | [remote-chip](examples/remote-chip/README.md), [pomodoro](examples/pomodoro/README.md), [color-showcase](examples/color-showcase/README.md), [command-watch](examples/command-watch/README.md), [pane-note](examples/pane-note/README.md) (`plugin.lua`) |
| `right-rail` | [clipboard-history](examples/clipboard-history/README.md), [tasks-panel](examples/tasks-panel/README.md), [deploy-progress](examples/deploy-progress/README.md), [deploy-panel](examples/deploy-panel/README.md), [tab-tools](examples/tab-tools/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.lua`) |
| `left-rail` | waived: the mirror of the rail the five right-rail examples teach |

## Id grammar

| Name | Demonstrated by |
|---|---|
| `lowercase-slug` | every example: the dir names, command ids, profile ids and view ids all follow it |
| `tab-strip` | waived: reserved for the shell's own band; a manifest band may not take it, so nothing may demonstrate it |

## Dialog kinds

Dialog kinds are not vocabulary rows; the gallery covers all three.

| Kind | Demonstrated by |
|---|---|
| plain dialog (`body` + `buttons`) | [pomodoro](examples/pomodoro/README.md), [color-showcase](examples/color-showcase/README.md) (`plugin.lua`) |
| `input` dialog | [tasks-panel](examples/tasks-panel/README.md) (`plugin.lua`) |
| `pick` dialog | [deploy-where](examples/deploy-where/README.md) (`plugin.lua`) |
