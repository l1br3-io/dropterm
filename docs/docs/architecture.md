# Architecture

One package with two halves, one module inventory, a handful of load-bearing seams, and where the reasoning behind each lives. Since the GPUI cutover there is one terminal binary - the libcosmic frontend it replaced is deleted, its reasoning preserved in the [research records](research/README.md) and the [portability plan](research/portability-plan.md) - and the 2026-11-15 collapse (cu-4) dissolved the crate split into one package, the panel applet leaving the tree with it.

## One package, two halves

- **The bin** (`dropterm/src/main.rs` + the bin's modules) - the terminal itself, a GPUI program: the surface, the terminal pane, the chrome (tab strip, the chips band, the Settings popup, the setup wizard, the About card, menus), and the CLI. Built on the ruled `gpui-pre` pin through the [Kit](research/kit-root-border.md).
- **The lib** (`dropterm/src/lib.rs` + the `core` module) - the toolkit-neutral core: the config store, session, profiles, the engine, the pure models (spawn resolution, tabs, geometry, keybinds, the status mirror and the chip rows behind the bands, context-menu rows), and `dbus_state`. No toolkit dependency, pinned by test; the bin consumes it by name.

## How it connects

One process, one bus name, one surface. Every external touch goes through a seam the diagrams below make visible. GitHub renders them; the raw markdown carries the same text.

```mermaid
flowchart LR
    subgraph clients["Session-bus clients"]
        CLI["dropterm CLI (second launch)"]
    end
    subgraph process["dropterm bin (GPUI frontend)"]
        MAIN["main.rs: clap verbs, single-instance handoff"]
        DBUS["dbus.rs: V1 + activation served beside the render loop"]
        SHELL["app_shell.rs: the shell entity — the composition root"]
        MACHINE["SurfaceMachine (headless decisions)"]
        EXEC["GpuiExecutor"]
        CONFIG["config store: RON sections + watcher"]
        TABS["tab fleet: core's model + the pane entities"]
        CHROME["chrome: tab strip, chips band, settings popup, setup wizard, about card, menus, images panel"]
        THEME["theme_gen over theme_source: scheme registry"]
    end
    subgraph desktop["Desktop"]
        BUS[("session bus")]
        WL["Wayland compositor (layer-shell)"]
        FILES[("XDG_CONFIG_HOME/dropterm")]
        STATE[("XDG_STATE_HOME session file")]
    end
    CLI -->|forward verb| BUS
    BUS --> DBUS
    MAIN -->|owns name or forwards| BUS
    MAIN --> SHELL
    DBUS -->|remote verbs, state| SHELL
    SHELL --> MACHINE
    SHELL --> TABS
    SHELL --> CHROME
    SHELL --> CONFIG
    MACHINE -->|SurfaceIntent| EXEC
    EXEC -->|layer-shell windows| WL
    CHROME --> TABS
    THEME --> TABS
    CONFIG <--> FILES
    TABS -->|capture/restore| STATE
```

## Module inventory

The recurring split is *pure model* vs *wiring*, and the shared-core split made it a crate boundary: the `core` rows are the toolkit-neutral half (model, math, decisions), the `bin` rows the GPUI wiring that needs a compositor or a window. Unit tests live inline in `#[cfg(test)]` sibling modules (`*/tests.rs` in either crate).

| Crate | Module | Role |
|---|---|---|
| bin | `main.rs` | CLI entry: the startup dispatch's ordering, the check-harness dispatch (`DROPTERM_CHECK`), the single-instance handoff; the CLI surface itself lives in `cli.rs` |
| bin | `cli.rs` | The clap verbs - surface and tab alike - the forward-word encoder, the first-launch degradation, and the reconstruction parse the dbus decode rides (one truth for launch, forward, and receive) |
| bin | `startup.rs` | The startup dispatch: the display server the session names, read from `WAYLAND_DISPLAY` and then `DISPLAY` the way GPUI reads them. A Wayland session gets the registry probe on this binary's own wayland-client connection and core's verdict (the layer shell, or the experimental window mode a compositor without the protocol gets). An X11 session gets no probe and boots window mode outright. Two sessions refuse and exit: one naming no display server, one whose Wayland display the probe cannot reach |
| bin | `app_shell.rs` + `app_shell/` | The shell entity, the composition root: the root holds the type, its construction and boot, and the re-exports; `app_shell/` holds the fifteen areas, each the shell's own side of one use case - `bands` (the band column), `close` (the gated close), `config_reload` (the config echo), `dialog` (the dialog slot), `pages` (the standing pages), `palette` (the command palette), `panels` (the panels), `plugins` (the plugin host's shell side), `pump` (the tick), `rail` (the edge rails), `resize` (the drag edges), `settings_editor` (the settings window's shell side), `surface` (the window), `tabs` (the tab fleet), `appearance` (the shell's look) |
| bin | `dbus.rs` | The control bus beside the render loop: V1 + activation on a held zbus connection, the action decode, the served-state mirror (`Visible`, `TabCount`, `Edge`, `HAlign`, `SlideAnimationEnabled`) |
| bin | `executor.rs` | The surface executors' router: the layer-shell translation (`executor/layer_shell.rs`, Linux) translates each intent into the layer-shell window sequence (measure, two-surface show, the 80 ms cadence reshape), or, where the session has no layer-shell to offer (a Wayland compositor without the protocol, or an X11 session), into the window-mode sequence (one normal window, opened per show and destroyed per hide, its size remembered for the run; experimental); the shared PopUp translation (`executor/popup.rs`, every system) Windows boots for the drop-down, its reconcile rule picked per system - the mac rule recreates what creation fixed (the degraded drag), and the Windows rule (`executor/windows.rs`) answers every shape with one in-place move-and-size, nothing recreates, the drag live |
| bin | `onboarding.rs` | The setup wizard: a popup over the terminal, on the seat the Settings popup builds, stacked over Settings when both are open, with its own header; it asks each setup question once, a page at a time (the summon key; the GNOME Shell extension, when the Shell reports it switched off; suggestions as you type; plugins). The model is core's `onboarding.rs` (`Page`, `Facts`, `Session`); the view reports each press and each close, and the shell writes, calls, and drops it |
| bin | `terminal/view.rs` | The terminal pane: the render entity over the engine's grid (per-row shaping, damage discipline, the two-pass image paint), `boot_pane` and `PaneRequest` (the one spawn construction path); under `view/`: `actions.rs` (what reaches the pane from outside: the shell's option setters, the actions, pastes and keys), `pointer.rs` (the pointer events: press, link hover, the scrollbar, the selection drag, the wheel), `paint.rs` (one frame's paint: the pane, its background and resize, the kept rows, the overlay menu) |
| bin | `terminal/` | The pane's halves: `input.rs` (key/mouse translation; the pane's own outside-facing block is `view/actions.rs`, so the two `input.rs` files do not meet), `grid.rs` (the projection), `selection.rs`, `images.rs` (the render-image cache), `clipboard.rs` (the clipboard seam, by backend: on Wayland GPUI's clipboard + the data-control focus-free half; on X11 GPUI's clipboard for every text road, read on the UI thread), `host.rs` (the `TextHost` impl), `suggest.rs` (the view-model over core's completions model) |
| bin | `tab_bar.rs` | The tab strip: view-only records over core's model, drag reorder, inline rename, the per-tab menu (the Switch Profile section included), the `+` and its dropdown, the content a `dropterm.tab_rows` source fills a tab with (its marks ahead, chips and text rows in place of the title, wrapped onto the lines the row has room for), and the row area that scrolls once the rows - each at the width its own title asks for - outgrow it, bringing the active tab into view |
| bin | `band.rs` | One band of the drawer column: the `BandView` each standing band composes over the pure fit, a chip as the Kit `Tag` with its badge and tip, the click fork (`copy`, `action`, or a press to the owning plugin) routed back through the shell, the copy flash, the band's menu rows, the frame with its resize handle, and the style palette and painters a styled answer resolves through |
| bin | `settings.rs` | The Settings popup window: the window's type and state, its construction, the render, the header and search slot, the nav column; under `settings/`: `controls.rs` (the Kit states, the control row, the cards and buttons every page builds from), `profiles_page.rs` (the Profiles page and its form), `keybindings_page.rs` (the Keybindings page: rows, live sections, the capture chip), `section_pages.rs` (the open page, General and the Side panel's rail rows), `plugins_page.rs` (the Plugins page: group cards, the offered profiles, the setting editors). This `settings/` is the window's view; `core/settings/` is the model |
| bin | `context_menu.rs` | The terminal context menu: core's rows through the Kit popover, the profile folders as Kit submenus, and a plugin's rows, each pick carrying the site its open read |
| bin | `images_panel.rs` | The pasted-images panel: the band menu's Pasted Images… row, newest-first rows, the labeled delete pair |
| bin | `panel_float.rs` | The floating [Panel](plugins.md#panels) window: the Kit's dock button, title label, resize handles, and empty state over the theme's tokens, the header's press that begins a drag, and the pointer capture the shell's float, dock, drag, resize, and raise ride |
| bin | `pickers.rs` | The Kit Select font/scheme pickers (the libcosmic fidelity) |
| bin | `notify.rs` | Bell → freedesktop desktop notification (direct D-Bus) |
| bin | `theme_gen.rs` | The carried C4 generator: Alacritty scheme → Kit ThemeConfig (the spike's file, verbatim-plus-compile) |
| bin | `terminal_walk.rs`, `kit_check.rs` | The walk harnesses (evidence machinery, `DROPTERM_CHECK`-armed) |
| core | `config.rs` + `config/` | The on-disk config (`DropTermConfig`) and the plain-RON section store with its watcher contract |
| core | `dbus_state.rs` | The served contract at the owned bus name: the read-only `Visible`/`TabCount`/`Edge`/`HAlign`/`SlideAnimationEnabled` V1 interface and the `org.freedesktop.DBus` activation members a second launch forwards through |
| core | `shell_extension.rs` | The extension page's pure decision table (the two cheap facts first, then what the Shell said), the `org.gnome.Shell.Extensions` client over the session bus, and the extension's uuid and version, embedded from its `metadata.json` |
| core | `onboarding.rs` | The wizard's pure model: the pages in their walk order, the facts each decides over, the cold-boot landing, the session's cursor and answers, and the late-answer rule that joins a Shell answer to a standing session |
| core | `transport.rs` | The startup transport halves: the bus-name ownership decision, `forward_to_running` (parameterized over the frontend's own verb serialization), `forward_outcome`, the platform-data dictionary |
| core | `intent.rs` | The toolkit-neutral surface intent vocabulary (`SurfaceIntent`, `SurfaceHandle`) and the executor trait |
| core | `surface_lifecycle.rs` | The headless `SurfaceMachine`, its guards, the toggle funnel (`ToggleIntent`), `shown_keyboard_mode` |
| core | `slide.rs` | The 150 ms slide *model*: direction, play state, offset/reverse/finished - machine state, no drawing |
| core | `spawn.rs` | The pure spawn resolution: `SpawnCommand`, the command-then-shell wrap, the unrunnable degradations, the cwd compositions |
| core | `geometry.rs` | Pure geometry math: percent mapping, drag throttling, the write-back machine |
| core | `keybinds.rs` | The default chord map plus the per-action `custom_key_binds` overlay (pure model) |
| core | `profile.rs` | The profile model and its pure resolution seams (`profile ?? global`, per field) |
| core | `session.rs` | Session persistence: versioned RON schema, capture/restore planning (profile ids re-resolved), corrupt-file quarantine, atomic save |
| core | `tabs.rs` | The pure tab model: insert/close/reorder/cycle, titles, the respawn plan, the pasted-image ledger |
| core | `status.rs` | The status-band model: segments, the fit and drop order, the click/copy values |
| core | `context_menu.rs` | The context-menu rows, the profile-folder composition, and the plugin rows' composition over the click's site (`compose_menu`, the word rule) |
| core | `settings.rs` | The window's framework-free half: the control→key map, the write planners, the profile-draft transaction; under `settings/`: `search.rs` (the searchable rows and the filter), `writes.rs` (what a control commits, when it takes effect, the drafts buffered until it does), `profiles.rs` (the profile list and the profile form's draft, save, offer, delete and reorder plans), `picks.rs` (the dropdown rows a profile field and a global control choose from) |
| core | `terminal/` | The engine adapted from cosmic-term: `engine.rs` (the root: PTY + `alacritty_terminal` grid behind the `TextHost` seam), `engine/` (`links.rs` the grid's links and the hint post-processor, `generators.rs` the suggestion generators, `menu.rs` the overlay gates and the menu, `buffer.rs` the cosmic-text buffer and the rebuild on update, `status.rs` what the status band reads, `images.rs` the OSC 1337 and kitty pipelines, the store and the decoders), `suggest.rs` (the autosuggestion pure model, `SpecCommand` and the tier merge) with `suggest/` beside it (`history.rs` the persisted history store and the shell's own history files, `menu.rs` the completion menu and its state, `walker.rs` the specs-table walker), `host.rs` (the `TextHost` trait - shaping without a toolkit) |
| core | `theme_glue.rs` | The pure theme decisions: `window_bg_color`, `effective_colors`, `effective_is_dark`, `theme_override` |
| core | `theme_source.rs` | The 12-scheme registry with per-scheme license provenance |
| extension | `gnome-extension/` | The GNOME Shell extension itself (experimental), a separate program the tarball carries: `extension.js` (the entry, the only file that imports a Shell resource), the engine-agnostic `app.js`, `window.js`, `geometry.js`, and `slide.js` (the slide's model, the app's own curve transcribed), and `contract.js`, the words and the slide's duration it and the binary both pin; `just ext-check` is its gate |

`main.rs` and the lib's `lib.rs` also carry the pedantic-lint table `just clippy` enforces - `standing:` owner-approved exceptions and `transient:` worklist entries that self-clean as their lint class is cleared.

## The load-bearing seams

- **Single-instance D-Bus.** A second launch never starts a second app: `dropterm` owns its bus name itself (the control transport, `dbus_state`'s activation interface served beside the render loop), and instead forwards its verb - surface or tab, payload words included - through `org.freedesktop.DBus` to the running instance (`cli.rs`'s one encoder/decoder pair keeps the wire identical either direction). State flows out read-only through `dbus_state`'s V1 interface. Everything on this seam is fire-and-forget: it structurally cannot offer replies. The trust boundary is the session bus: any process in the same session can drive the verbs, including `--cmd`'s shell execution.
- **Config as the source of truth.** Every setting lives in plain RON under `$XDG_CONFIG_HOME` (the config store, `dropterm/src/core/config/store.rs`): one file per writer - settings, profiles, keybinds - plus `completions.toml`, all watched live. Settings is a *writer* with the same contract - write-through per commit point, no Apply button - so Settings edits and hand edits are the same event stream to the app.
- **One surface-intent path.** The surface lifecycle decides in the headless `SurfaceMachine` (core's `surface_lifecycle.rs`) and emits declarative intents (`intent.rs`, also core); the GPUI executor (`executor.rs`, frontend) translates each into the window sequence the session's strategy uses: the layer-shell sequence, or the experimental window-mode one. Every reshape still lands through one geometry triple, so no path can leave a stale anchor, margin, or size.
- **One spawn funnel.** Core's `spawn.rs` decides what a new tab runs - shell, `--cmd`, or profile - and where it starts, composing `new_tab_cwd`/`default_cwd`/profile cwd with explicit degradation, never an error surface; the frontend's one spawning body (`PaneRequest::for_command` over `boot_pane`) applies it, per-profile appearance included.
- **Theme by name.** Schemes are registry names resolved in core's `theme_source.rs`; the profile appearance rule is `profile ?? global` per field, re-resolved on every config pass so live tabs follow edits; the Kit tokens come from the carried `theme_gen.rs` generator applied at boot and at every scheme echo. The chrome - the Kit's tokens and the shell's own painted strip, bands, and rails - resolves the same rule for the active tab, so it wears a profile's scheme while that profile's tab is showing and follows a tab switch in the same frame as the pane.

## The adapter surfaces

Every toolkit-shaped or desktop-shaped duty sits behind a named contract: which backend answers is always a lookup. The surface lifecycle is the worked example - a trait with two implementations; the rest of the table is the same shape at smaller seams.

```mermaid
classDiagram
    class SurfaceHandle {
        monotonic u64
        +next() SurfaceHandle
    }
    class SurfaceIntent {
        <<enum: declarative desired state>>
        Measure(handle keyboard)
        Show(handle geometry output layer keyboard zone)
        Shape(handle geometry output height)
        Focus(handle)
        Hold(handle keyboard)
        Destroy(handle)
    }
    class SurfaceExecutor {
        <<trait>>
        +execute(SurfaceIntent) Effect
    }
    class RecordingExecutor {
        <<test-only>>
        +recorded() intents in order
    }
    class GpuiExecutor {
        two-surface show
        80 ms cadence reshape
        layer-shell windows
    }
    class SurfaceMachine {
        headless decision layer
        show hide drag edit focus-loss
    }
    class Geometry {
        edge height_percent width_percent h_align
    }
    SurfaceExecutor <|.. RecordingExecutor
    SurfaceExecutor <|.. GpuiExecutor
    SurfaceMachine ..> SurfaceIntent : emits
    SurfaceIntent o-- SurfaceHandle : carries
    SurfaceIntent o-- Geometry : shaped by
```

| Backend surface | Contract | Implementations |
|---|---|---|
| Surface lifecycle | `SurfaceExecutor` over `SurfaceIntent` (core's `intent.rs`) | `GpuiExecutor` (`executor.rs`, frontend); `RecordingExecutor` (core tests) |
| Control transport | V1 interface + `DbusActivation` at the owned bus name (core's `dbus_state.rs`, zbus) | the terminal binary serves; the CLI (`cli.rs`) is the client |
| Config backend | section files, one per writer (core's `config/store.rs`) | plain RON + `notify` watcher; Settings is just another writer |
| Session backend | versioned RON state file (core's `session.rs`) | capture / restore planning / quarantine / atomic save |
| Theme | scheme registry names resolving to `alacritty` `Colors` (core's `theme_source.rs`) | the 12-scheme registry; `profile ?? global` re-resolved per config pass, for each pane through its own tab and for the chrome through the active tab |
| Clipboard | copy and paste paths | On Wayland: GPUI's clipboard while the pane holds the keyboard (focus+serial by construction); wl-clipboard-rs data-control for every focus-free write (OSC 52, the primary selection, the panel's image copies); core's `clipboard.rs` over the same data-control for the plugin verbs `dropterm.clipboard.read` and `dropterm.clipboard.write`, called on the host thread and capped at 1 MiB; the same file's watch half - the crate's `watch` over data-control for the `clipboard-change` event - on one thread (`dropterm-clipboard-watch`) while a plugin declares `clipboard-watch`. On X11 (experimental window mode) there is no data-control protocol: every text road rides GPUI's clipboard, its reads run on the UI thread, and a clipboard owner that never answers holds a paste for up to 4 s. Copy image has no road there and says so |
| Terminal engine | the `alacritty_terminal` grid (core's `terminal/engine.rs`; its rebuild into the cosmic-text buffer is `terminal/engine/buffer.rs`) | PTY + grid + the two patched forks carrying OSC 133;D passthrough |
| Surface backend dispatch | the startup dispatch (`startup.rs`) | the session's two variables first, so an X11 session boots window mode with no probe; on Wayland a registry roundtrip asking for `zwlr_layer_shell_v1`, which picks the layer shell or experimental window mode; refuse and exit only for a session naming no display server, or a Wayland display the probe cannot reach |

The libcosmic frontend that used to fill the bin rows kept its own executor on the same trait. How the GPUI side was chosen and proven: the portability initiative's [plan](research/portability-plan.md) and [spike record](research/gpui-spike.md). The interactive [desktop-seams view](research/porting-architecture.html) predates the cutover and stands as a research artifact.

## Testing posture

- **Headless** - the pure modules above carry `#[cfg(test)]` unit tests; `cargo test` (or `just test`) runs them.
- **On hardware** - anything needing a real compositor is verified by the [manual test checklist](testing.md); there is no middle tier by design. The walk harnesses (`terminal_walk.rs`, `kit_check.rs`) arm through `DROPTERM_CHECK` for evidence-gathering runs.
- `just check` (format, clippy `-D warnings`, test, docs-check) is the change Definition of Done.

## Where the why lives

Module doc-comments carry the local reasoning (dated rulings, gotchas); the feature-level reasoning - peer surveys, recommendations, rejected alternatives - lives in the research records, indexed by the [decision log](research/README.md).
