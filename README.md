# DropTerm

The Yakuake/Guake drop-down you know, rebuilt to work everywhere: a true layer-shell overlay on Wayland, a real summonable window on macOS and Windows. Written in Rust on [GPUI](https://github.com/zed-industries/gpui).

A global key summons the terminal from the top (or bottom) edge of the screen, and it hides again when you're done - your shell session stays alive while hidden. On Wayland it is a true layer-shell overlay - not a minimize/restore window trick - so it stays above other windows and is hidden from Alt-Tab and the dock. Where layer-shell doesn't exist - on GNOME and other X11 sessions - DropTerm runs in an experimental window mode instead: the same shortcut summons a normal terminal window, and a GNOME Shell extension bundled with the tarball (experimental) gives that window the drop-down's shape at the top or bottom edge of the screen.

Platform tiers: **Linux Wayland** is the per-release-tested primary; **GNOME/X11 and macOS** are milestone-tested secondaries; **Windows** builds in CI, with its own summon key registered and hardware walks still pending.

- App ID: `io.github.l1br3_io.dropterm`
- License: GPL-3.0-only (see [Credits](#credits))

## Installing

### One command

```sh
curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh | sh
```

resolves the latest release, verifies the checksums file's SSH signature and the tarball against the verified checksums, and installs the `usr/` tree into `~/.local` — no sudo. Before laying files down it `ldd`s the binary and, when a runtime library is missing (slim server images often lack the X11 pair below), installs that library's distro package — the one sudo'd step, skipped in favor of naming the packages when sudo is unavailable. Inspect before running: `curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh -o install.sh && less install.sh && sh install.sh`. Knobs (`DROPTERM_VERSION`, `DROPTERM_PREFIX`, `DROPTERM_NO_MODIFY_PATH`) and the exact file list are in the script header. Works from v0.6.0 on, which is when signed checksums started. The one command runs on Linux and on an Apple-Silicon Mac ([On macOS](#on-macos) says when a release carries the macOS build); on Windows, take the installer or the zip — [On Windows](#on-windows).

### From a release

Grab the tarball for your architecture from the
[v0.5.0 release](https://github.com/l1br3-io/dropterm/releases/tag/v0.5.0) — it carries the binary plus the desktop file, icon, metainfo, and the GNOME Shell extension as a `usr/` tree — then verify and copy it into place:

```sh
curl -LO https://github.com/l1br3-io/dropterm/releases/download/v0.5.0/dropterm-0.5.0-x86_64.tar.gz
curl -LO https://github.com/l1br3-io/dropterm/releases/download/v0.5.0/sha256sums
sha256sum -c --ignore-missing sha256sums
tar -xzf dropterm-0.5.0-x86_64.tar.gz
sudo cp -a usr/. /usr/
```

ARM machines take the `dropterm-0.5.0-aarch64.tar.gz` asset instead. The release also ships `vendor.tar`, the complete dependency snapshot for `just build-vendored` offline rebuilds. Releases from 0.6.0 on also ship a signed `sha256sums.sig`; download it plus [keys/allowed_signers](https://raw.githubusercontent.com/l1br3-io/dropterm/main/keys/allowed_signers) and check the checksums with `ssh-keygen -Y verify -f allowed_signers -I dropterm-release -s sha256sums.sig -n file < sha256sums` before running `sha256sum -c` — [keys/README.md](keys/README.md) carries the details. (v0.5.0 predates signing.) To uninstall, remove the two `dropterm*` binaries from `/usr/bin`, the `io.github.l1br3_io.dropterm*` files under `/usr/share/{applications,icons,metainfo}/`, and the `dropterm@l1br3-io.github.io` directory under `/usr/share/gnome-shell/extensions/` — or, from a source checkout, `sudo just uninstall`.

On GNOME the extension lands in `/usr/share/gnome-shell/extensions/dropterm@l1br3-io.github.io/`. GNOME's Shell reads that directory once per session, so log out and back in after installing, and again after upgrading, before the extension (experimental) can be switched on. The first DropTerm start after that login offers to turn it on, on its setup wizard's GNOME extension page (**Turn on**, or **Skip**); with it on, the terminal opens at the edge of the screen instead of wherever the desktop puts it ([known issues](docs/docs/known-issues.md)).

The binary loads two X11 libraries on every desktop, Wayland included, because both backends are compiled into it and the session picks one at run time: `libxcb.so.1` and `libxkbcommon-x11.so.0` (`libxcb1` and `libxkbcommon-x11-0` on Debian and Ubuntu). `ldd dropterm` shows whether both are present, and its list is the whole of the X11 side: the graphics driver loads its own libraries at run time, which `ldd` cannot see. The official installer runs that same check itself and installs the missing libraries' packages through apt, dnf, pacman, or zypper before writing anything; the manual tarball steps above leave the check to you.

### On Windows

Windows builds ship on the [releases page](https://github.com/l1br3-io/dropterm/releases) in two shapes: the installer, `DropTerm-Setup-<version>.exe`, which installs per user — no password, a Start-menu entry, an uninstall entry in the Apps list; and the zip, `dropterm-<version>-x86_64-windows.zip`, which runs from anywhere — unzip it and start `dropterm.exe`, with the note inside describing the optional completions file. Both are unsigned, so the first run meets Windows' "Windows protected your PC" warning: choose **More info**, then **Run anyway** ([known issues](docs/docs/known-issues.md)).

The drop-down works the way the other platforms' do: `Ctrl+`` ` is the built-in summon key, changeable in Settings; Start with Windows is asked once in the setup wizard; and every WSL distribution on the machine lists in the shell dropdown, alongside PowerShell. DropTerm runs on Windows 10 from version 1809 and on Windows 11, 64-bit. winget, Scoop, and Chocolatey are not part of this release — take the installer or the zip from the releases page.

### From source

See [Building](#building) below.

## Status

DropTerm v0.5.0 is released — see [Installing](#installing); [release notes](docs/docs/releases.md) curate what each version changed. Development continues toward the next release on the [roadmap](ROADMAP.md)'s V4 and Later lines; the feature list below describes the current main build.

## Building

### Build dependencies (Linux)

Nothing to install by hand: the build and install recipes run a prerequisite gate first (`just deps` runs it standalone) — it checks the C toolchain, `pkg-config`, the system libraries, and cargo, and installs whatever is missing, through apt, dnf, pacman, or zypper. Rust comes via [rustup](https://rustup.rs/) (stable, minimal profile) when `cargo` is absent — never as root, so `sudo just install` never writes a root-owned toolchain. With everything already present the gate is a silent no-op that touches neither `sudo` nor the network, so CI and packaging environments are unaffected. Only `just` itself must be present up front — the official installer at [just.systems](https://just.systems/) is the reliable source (Ubuntu 24.04's apt `just` predates this justfile's `set quiet`).

The manual equivalent on Pop!_OS / Ubuntu, for reference:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libwayland-dev libfontconfig-dev libfreetype-dev libexpat1-dev
```

### Build and install

```sh
just build-all        # the release binary
sudo just install
```

`sudo just uninstall` removes the installed files again.

### On macOS

DropTerm installs on an Apple-Silicon Mac with the same one command as on Linux. The releases carry a macOS build — `dropterm-<version>-aarch64-macos.tar.gz`, Apple-Silicon only — once the macOS port is complete; until then the command says so, and building from source, below, is the path:

```sh
curl -fsSL https://raw.githubusercontent.com/l1br3-io/dropterm/main/scripts/install.sh | sh
```

It installs `~/.local/bin/dropterm` and seats the optional completions file under `~/Library/Application Support/io.github.l1br3_io.dropterm/`, where the binary reads it. No `.app`, DMG, signing, or notarization; [the portability plan](docs/docs/research/portability-plan.md) records the ruling.

To build from source you need Xcode's command-line tools with the Metal toolchain (`xcodebuild -downloadComponent MetalToolchain` fetches it when the shader build says it is missing) and Rust 1.98 or newer — the `gpui-pre` macOS snapshot's own floor:

```sh
cargo build --locked        # target/release/dropterm
./target/release/dropterm
```

`just check` runs the same gates it does on Linux (fmt, clippy, tests, docs). The settings, session, and completions files seat under `~/Library/Application Support/dropterm/` there ([configuration](docs/docs/configuration.md)). A native global summon key (`Alt+Space` by default, no Accessibility permission) registers at launch — see [keybindings](docs/docs/keybindings.md); the CLI verbs (`dropterm toggle` and friends) drive a running instance over its local socket.

## Setting up the shortcut

DropTerm needs a global key to summon it; on macOS and Windows it registers its own, rebindable in the [Keybindings editor](docs/docs/keybindings.md):

- **macOS**: nothing to do - DropTerm registers a native global summon key itself at launch, `Alt+Space` by default (no Accessibility permission needed).
- **Windows**: nothing to do either - DropTerm registers its own summon key, `` Ctrl+` `` by default.
- **Linux**: DropTerm never installs or seeds a shortcut on any desktop - the bind is always yours to make, binding the `dropterm` command through your desktop's own settings:
  - **COSMIC**: no XDG `GlobalShortcuts` portal there yet, so bind a COSMIC custom shortcut - **COSMIC Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts → Add shortcut**, command `dropterm`, key `F12`. DropTerm can do this for you: open settings and the Keybindings tab's **Global** group (or answer the setup wizard's summon page), take **Configure for me**, and press **Use F12** - or choose your own chord. DropTerm writes the custom shortcut itself (COSMIC Settings lists it as "DropTerm"), and the Global row's **Remove the key DropTerm set** undoes exactly that entry later.
  - **sway**: `bindsym F12 exec dropterm` in `~/.config/sway/config`
  - **Hyprland**: `bind = , F12, exec, dropterm` in `~/.config/hypr/hyprland.conf`
  - **KDE Plasma**: System Settings → Keyboard → Shortcuts → Add New → Command or Script, command `dropterm`, then assign it a key
  - **GNOME**: Settings → Keyboard → View and Customize Shortcuts → Custom Shortcuts → Add Shortcut, command `dropterm toggle`. GNOME has no layer-shell, so this summons a normal window instead of a drop-down - the experimental [window mode](docs/docs/known-issues.md). With the bundled GNOME Shell extension switched on (experimental), that window takes the drop-down's shape; the shortcut stays the same.
  - **Xfce**: Settings → Keyboard → Application Shortcuts → Add, command `dropterm toggle`, then press the key (labels per [Xfce's own documentation](https://docs.xfce.org/xfce/xfce4-settings/keyboard)). An X11 session has no layer-shell, so this summons the experimental [window mode](docs/docs/known-issues.md) too. This recipe has not been walked by hand.

Running the command again toggles the terminal (single-instance: the second launch just tells the first one to show/hide, then exits). You can also bind separate shortcuts to `dropterm show` / `dropterm hide` if you want dedicated show/hide keys instead of a toggle. On desktops that host status icons there is a tray icon too: left-click toggles the dropdown, and its menu adds Help and Quit.

For everything else the command line can do - scripting new tabs, the tab verbs, and `--is-visible` - see the [CLI reference](docs/docs/cli.md).

Prefer an unshifted key like `F12` over combinations like `Ctrl+Shift+<digit>` - see [Known risks](docs/docs/known-issues.md).

No shortcut configured yet? You can still open and dismiss the overlay from a local run - see [Running locally without a shortcut](docs/docs/development.md#running-locally-without-a-shortcut).

## Documentation

The details live in the `docs/` directory:

- [Common tasks](docs/docs/howto.md) - the task-shaped entry point: the exact key or verb for what you want to do, one hop from the detail
- [CLI reference](docs/docs/cli.md) - every verb and flag, with full semantics
- [The D-Bus contract](docs/docs/dbus.md) - the V1 surface for integrators: the address, both interfaces' members, the CLI verbs' wire encoding, and the stability promise
- [Configuration](docs/docs/configuration.md) - all 60 config keys, profiles, and direct editing
- [Keybindings](docs/docs/keybindings.md) - every default chord and how to rebind
- [Command palette](docs/docs/command-palette.md) - `Ctrl+Shift+P` over every app verb: fuzzy search, every action one keystroke away
- [Rich input](docs/docs/rich-input.md) - the suggestions over your shell's own line behind `input_mode`: a ghost for the rest of the command and a completion menu, with the shell's editing, history, and key bindings intact; `native` (the bare shell) the default
- [Shell integration](docs/docs/shell-integration.md) - DropTerm's own emitter scripts for bash, zsh, and fish, injected at spawn: prompt truth, exit codes, and cwd with no configuration, and the kill switch
- [Settings](docs/docs/settings.md) - the eleven pages and when each edit applies
- [Bands and chips](docs/docs/bands.md) - the chips band and any band a plugin declares: the chip's keys and its click, the ctx a chip reads, `dropterm.tabs`, `dropterm.tab_chips`, and `dropterm.tab_rows`
- [Session persistence](docs/docs/sessions.md) - what is saved, when, and how restore behaves
- [Theming](docs/docs/theming.md) - the Application theme pin, the 12 built-in color schemes, and your own scheme files under `~/.config/io.github.l1br3_io.dropterm/themes/`
- [Plugin authoring kit](plugin-kit/README.md) - the one path to hand an authoring agent: the loop (start from an example, edit against the schema and the stub, `plugin validate` to its bar, hand off the install), the offline verbs, the examples gallery with its generated corpus, and the loop as a skill under `plugin-kit/skills/`
- [Plugins](docs/docs/plugins.md) - your own Lua 5.4 scripts under `~/.config/io.github.l1br3_io.dropterm/plugins/`: the `dropterm.on`/`emit` event bus, hot reload, timeouts, and the full-trust model stated plainly
- [Plugin examples](plugin-kit/examples/README.md) - a folder of copy-paste starter plugins, one per surface: commands, menu rows, events, chips, panels, dialogs, progress, tab titles, and profiles, each with a README that walks its files
- [Script tab titles](docs/docs/tab-titles.md) - plugins deriving the tabs' names: `dropterm.tab_title`, the `{ tab, title }` ctx, the change-gated asks, and the stale ladder; a manual rename still wins in every mode
- [Script commands](docs/docs/script-commands.md) - plugins registering keybindable commands: `dropterm.command` rows beside the built-ins in the Keybindings editor, fire-and-forget dispatch with `{ tab }`, and `dropterm.send_text` as v1's one host verb
- [Styling](docs/docs/styling.md) - the CSS-convention style engine: quoted-kebab declarations, compound selectors, the specificity cascade over the whole surface, and the two sources (manifest `styles`, the `dropterm.styles` verb)
- [Script dialogs, panel views, output channels, state, progress, clipboard, and menu rows](docs/docs/plugins.md) - the typed-slots surfaces: `dropterm.dialog` opens a host-owned modal (buttons, a text field, or a pick list) and presses and answers return as `slot-event`s, `dropterm.panel_view` docks a titled view into either rail (`panel_rail_enabled` for the right, `left_rail_enabled` for the left), its rows pressing or, as text fields, taking the keyboard and reporting each change to the plugin alone, `dropterm.output` opens a titled log channel below the views, `dropterm.state` is a plugin's own key-value store that outlives reloads and restarts, `dropterm.progress` puts a plugin's own job progress chip in the chips band, `dropterm.clipboard` reads and writes the clipboard's text, or the primary selection, capped at 1 MiB, a plugin declaring the `clipboard-watch` permission hears each text copy as `clipboard-change`, a manifest's `menu` rows put a plugin's commands on the terminal's context menu, and [the panel containers](docs/docs/panel-containers.md) are the shell side
- [Slide animation](docs/docs/animation.md) - the 150 ms slide and its reversal rules: layer-shell desktops, GNOME window mode (the slide is pinned off there), and Windows
- [Bell notifications](docs/docs/bell.md) - hidden-terminal bells and the per-tab latch
- [Autosuggestions](docs/docs/autosuggestions.md) - fish-style ghost text from the tab's own history; Right accepts, Alt+Right takes a word
- [Inline images](docs/docs/images.md) - `imgcat` and OSC 1337: images render in the terminal and scroll away with the output
- [FAQ](docs/docs/faq.md) - the recurring questions, answered directly
- [Known issues](docs/docs/known-issues.md) - the rough edges, with upstream links
- [Memory diagnostics](docs/docs/memory-diagnostics.md) - the always-on RAM log: where it lives, how to read the curve, and the capture ladder for the day it climbs
- [Release notes](docs/docs/releases.md) - what each tagged release changed, curated and linked
- [Research & decision log](docs/docs/research/README.md) - why each non-trivial feature looks the way it does, with the rejected alternatives
- [Contributing](CONTRIBUTING.md) - the bar contributions answer to: scope, the feature gate, review and merging, and the AI policy
- [Development](docs/docs/development.md) - the dev loop and running without a shortcut
- [Testing](docs/docs/testing.md) - the manual test checklist every change answers to
- [Architecture](docs/docs/architecture.md) - the module map and the load-bearing seams

## Features

- **The drop-down core** - on Wayland, a layer-shell window anchored to the top (or bottom) edge, full width, above other windows and hidden from Alt-Tab and the dock; keyboard focus while shown, returned to the previous window on hide, and shared with other windows unless **Hide on focus loss** is switched on; the shell session stays alive while hidden (the PTY is never torn down - only the surface). Theme integration on COSMIC ([theming](docs/docs/theming.md)), copy/paste with primary-selection paste, scrollback, mouse reporting, `Ctrl`-click to open URLs, zoom, select-all and clear-scrollback.
- **Tabs and sessions** - open/close, duplicate, inline rename, drag reorder, a tab strip that scrolls once the tabs outgrow it and toggles with `Ctrl+Shift+J`, cycle and jump chords ([keybindings](docs/docs/keybindings.md)), and titles a plugin can derive ([script tab titles](docs/docs/tab-titles.md)); attention markers for bells and background output; sessions save and restore across shutdowns ([sessions](docs/docs/sessions.md)); drag-to-resize with remembered geometry; the 150 ms slide ([animation](docs/docs/animation.md)); and the [Settings](docs/docs/settings.md) popup with its eleven-page sidebar.
- **Profiles** - named presets like `ssh web-prod` as a first-class tab: each carries its own command, working directory, color scheme, font size, scrollback, and environment variables, and the context menu's Switch Profile respawns any tab under another profile in place ([configuration](docs/docs/configuration.md#profiles)). New tabs inherit the active tab's working directory, with a configurable default directory and editable spawn defaults.
- **The chips band** - a slim strip at the top or bottom edge of the drop-down narrating the active terminal: foreground process, working directory with git branch, the last command and its cost, the scrolled-back lines, and the clock; most chips copy their value on click and the scrolled chip jumps to the bottom; hide the band with `Ctrl+Shift+B`, move or resize it by hand, and replace any one chip with a plugin's own ([bands](docs/docs/bands.md)).
- **Desktop integration** - the per-tab context menu with pin/unpin; a close-confirmation guardrail for tabs running foreground processes; desktop notifications when the bell rings while hidden ([bell](docs/docs/bell.md)); remote control from the CLI - `new-tab` and the tab verbs over the single-instance D-Bus seam ([CLI reference](docs/docs/cli.md)); a status-area tray icon on desktops that host one (left-click toggles the dropdown, the menu carries Help/About and a first-class Quit; a session without an SNI host simply shows no icon - nothing else changes); and desktop integration end to end.
- **Window mode (experimental)** - on GNOME, which offers no layer-shell, and on X11 sessions, the same shortcut summons a normal terminal window: placed by the desktop, resizable with the size remembered for the session, and closed by its X button without ending the session. On GNOME the bundled Shell extension (experimental) gives the window the drop-down's shape instead: it lands at the `edge` side of the primary screen, aligned per `h_align`, above other windows, and on every workspace, inside the work area below the top bar. The terminal appears and leaves at once: the slide is not supported on GNOME - the walk found no animation - so `slide_animation_enabled` is pinned off there and the switch is disabled, as `respect_panel` is pinned on (limitations, [known issues](docs/docs/known-issues.md)). It is still listed in Alt-Tab and the dash while it is shown, and it needs a login after the install. On X11 there is no edge anchoring, always-on-top, or slide.

## Known risks

A few known rough edges — the surface recreate-on-hide workaround, Shift-modified custom shortcuts failing to fire, no GlobalShortcuts portal (on COSMIC the toggle must be a custom shortcut), no main-app Flatpak, and window mode on GNOME and X11 with its GNOME Shell extension, which is experimental and not yet fully walked by hand, and whose slide is not supported on GNOME (the settings pinned: slide animation off, respect panel on) — each detailed in [Known issues](docs/docs/known-issues.md).

## Non-goals

- Flatpak packaging (COSMIC does not expose layer-shell/toplevel protocols to sandboxed clients)
- Built-in global hotkey registration on Linux (no GlobalShortcuts portal on COSMIC yet; macOS and Windows register their own - `Alt+Space` and `` Ctrl+` `` by default)
- Wrapping an external terminal emulator (may be reconsidered later; see the ROADMAP)

## Contributing

Start from [CONTRIBUTING.md](CONTRIBUTING.md); the dev loop, the verification bar, and the module map: [Development](docs/docs/development.md), [Testing](docs/docs/testing.md), [Architecture](docs/docs/architecture.md). Runtime behavior is only testable on real desktop hardware - the Linux sessions and the Mac - so the manual checklist is the contract every change answers to.

## Support

If DropTerm earns its keep on your desktop, consider buying a coffee: [buymeacoffee.com/l1br3](https://www.buymeacoffee.com/l1br3). Donations fund the things the free release cannot - code-signing certificates for the Windows and macOS builds, and test hardware. GitHub's Sponsor button in the repo header leads to the same page.

## Credits

DropTerm's terminal engine originated from [cosmic-term](https://github.com/pop-os/cosmic-term) (Copyright System76, GPL-3.0-only) and has since diverged substantially; the origin is acknowledged per the file-level attributions in `dropterm/src/core/terminal/` and `dropterm/src/core/theme_source.rs`. The single-instance/toggle pattern was cross-checked against [cosmic-ext-quake-terminal](https://github.com/M0Rf30/cosmic-ext-quake-terminal).
