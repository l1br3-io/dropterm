---
title: The D-Bus contract
sidebar_label: D-Bus contract
hide_title: true
description: "The V1 surface for integrators: the address, both interfaces' members, and the stability promise."
---
# The D-Bus contract

Everything an integrator needs to drive or query DropTerm from another program - a GNOME Shell extension, a KDE widget, a swaybar module - without reading Rust: the address, the two interfaces, the CLI's wire encoding, and the stability promise. Every member named below is pinned to the served surface by a wire test in the terminal's own suite: a member added to either interface without a row on this page fails `just check`.

## The address

All of it lives on the user's session bus, at one object path, owned by the running instance:

- **Bus name**: `io.github.l1br3_io.dropterm`
- **Object path**: `/io/github/l1br3_io/dropterm`
- **Interfaces**: `io.github.l1br3_io.dropterm.V1` (state) and `org.freedesktop.DbusActivation` (verbs), both served at that path, beside the standard `org.freedesktop.DBus` interfaces every object server adds (`Introspectable`, `Peer`, `Properties`)

The bus name is owned, not queued for: the first launch owns it for its lifetime, a second launch forwards through it and exits, and a name owned by a stale instance that no longer answers refuses the launch rather than spawning a duplicate. Development builds (`just dev`, the `dev-identity` feature - [Development](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/development.md#development-launcher)) answer at `io.github.l1br3_io.dropterm.Dev` and `/io/github/l1br3_io/dropterm/Dev` instead, so a dev build never collides with an installed one.

That is the Linux binding. On macOS the same contract is served over a local unix domain socket instead - [The macOS binding](#the-macos-binding).

## `io.github.l1br3_io.dropterm.V1` - the state interface

Read-only glance state: five properties, no methods. This is the surface to watch for an icon, a widget, a status line.

| Member | Signature | Meaning |
|---|---|---|
| `Visible` | `b`, read | `true` while the drop-down surface is shown or animating in; `false` once it is gone or animating out. Exactly one flip per show and per hide. |
| `TabCount` | `u`, read | Number of open tabs. |
| `Edge` | `s`, read | The edge the surface is anchored at, in the configuration file's own word: `Top` or `Bottom` ([configuration](configuration.md)). |
| `HAlign` | `s`, read | Horizontal placement within the output, in the configuration file's own word: `Left`, `Center`, or `Right`. |
| `SlideAnimationEnabled` | `b`, read | Whether show and hide animate with the slide: the configuration's `slide_animation_enabled` on a layer-shell desktop, and always `false` in window mode, where the slide is not supported ([configuration](configuration.md#behavior-toggles)). |

`Edge` and `HAlign` are the GNOME Shell extension's input (experimental): on a layer-shell desktop the compositor places the drop-down by them, and on GNOME the extension places the terminal window by them instead. They say what the configuration asks for, whatever desktop is running. `SlideAnimationEnabled` is the extension's third input (experimental): the extension animates a window's show and hide by it, and on every other desktop the app is its only reader, through the configuration itself. The walk on GNOME found the slide does not run there, so window mode serves `false` whatever the configuration asks ([known issues](known-issues.md)); on COSMIC and sway the configuration's value is served unchanged.

Changes arrive as the standard `org.freedesktop.DBus.Properties.PropertiesChanged` signal for the interface - emitted only when a value changes, so a no-op edit on the app side emits nothing. Reading a property is the standard `Properties.Get` call; that is all `dropterm --is-visible` does ([CLI reference](cli.md#querying-visibility)).

## `org.freedesktop.DbusActivation` - the verb interface

What a second launch - or your program, standing in for one - calls to make DropTerm act. Three methods, no properties, no reply payload:

| Member | Signature | Meaning |
|---|---|---|
| `Activate` | `(a{sv} platform_data) → ()` | Summon with no verb; the instance applies its default (a toggle). |
| `Open` | `(as uris, a{sv} platform_data) → ()` | Carried and ignored: DropTerm defines no openable target. Served for contract completeness - call it, get a normal reply, nothing happens. |
| `ActivateAction` | `(s action_name, as args, a{sv} platform_data) → ()` | Run a verb: `action_name` is the CLI verb's own name, `args` its argument words (the table below). The receiving instance re-parses both through the same definitions the CLI uses. |

The `a{sv} platform_data` dictionary (activation token, startup id) is accepted on the wire and dropped: DropTerm's surface is a layer surface, not the main window that token handling would unminimize.

Every member is fire-and-forget: the call always replies `Ok` - even when the verb's queue is full (bounded at 64 pending verbs; overflow is dropped with a server-side warning) or the receiver side has died. An `Ok` reply means the running instance's server accepted the call, never that the verb was applied - if you need to observe the effect, watch `Visible`/`TabCount`.

The authority model is the CLI's own: any process in the same session can drive every verb, including spawning a command through `new-tab --cmd`. That is exactly the authority a `dropterm --cmd ...` launch has always had; the seam's trust boundary is the session bus ([Architecture](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/architecture.md)).

## The CLI verbs over the wire

Each CLI verb is one `ActivateAction` call - the verb's own name plus its arguments as plain words, only the flags given. A bare `dropterm` is no exception: it sends `ActivateAction("toggle", [])`. The plain `Activate` member is served for the contract's completeness (a desktop-activation style caller), but DropTerm's own CLI never sends it.

| CLI | Wire call |
|---|---|
| `dropterm` / `dropterm toggle` | `ActivateAction("toggle", [])` |
| `dropterm show` | `ActivateAction("show", [])` |
| `dropterm hide` | `ActivateAction("hide", [])` |
| `dropterm new-tab [--cwd DIR] [--cmd COMMAND] [--profile NAME]` | `ActivateAction("new-tab", ["--cwd", DIR, "--cmd", COMMAND, "--profile", NAME])` - only the flags given |
| `dropterm close-tab [--tab-index N]` | `ActivateAction("close-tab", ["--tab-index", N])` when the index is given, else no args |
| `dropterm select-tab N` | `ActivateAction("select-tab", [N])` |
| `dropterm rename-tab TITLE [--tab-index N]` | `ActivateAction("rename-tab", [TITLE, "--tab-index", N])` - TITLE first, always |
| `dropterm duplicate-tab [--tab-index N]` | `ActivateAction("duplicate-tab", ["--tab-index", N])` when given |
| `dropterm switch-profile-tab --profile NAME [--tab-index N]` | `ActivateAction("switch-profile-tab", ["--profile", NAME, "--tab-index", N])` |
| `dropterm --is-visible` | not a member - a `Properties.Get` of `Visible` on the V1 interface |

Full verb semantics (indices 1-based, quiet vs. showing verbs, what each does at startup) are the [CLI reference](cli.md)'s; the wire carries exactly those verbs, nothing separate.

Two `busctl` lines to try it:

```sh
# toggle the overlay
busctl --user call io.github.l1br3_io.dropterm /io/github/l1br3_io/dropterm \
  org.freedesktop.DbusActivation ActivateAction sasa{sv} "toggle" 0 0
# read the glance state
busctl --user get-property io.github.l1br3_io.dropterm /io/github/l1br3_io/dropterm \
  io.github.l1br3_io.dropterm.V1 Visible
```

## The stability promise

The plan's ruling, stated exactly: **the V1 D-Bus contract is *the* API; D-Bus is its Linux binding.** For an integrator that means the members documented here - their names, signatures, and the semantics above - are the stable surface: a newer DropTerm keeps answering an older caller across an upgrade, which is the same rule the second launch itself obeys. The served surface is pinned by wire tests (`just check`), so a member cannot change shape quietly. Nothing beyond that is promised: no versioning scheme, no pre-announced members.

The contract grows only by addition. `Edge` and `HAlign` joined `V1` that way: no existing member changed its name, its signature, or its meaning, so a consumer written against the original two properties needs nothing. The duty falls on the newer consumer instead: a program that reads `Edge` or `HAlign` must take their absence from an older DropTerm as `Top` and `Center`, the configuration's defaults. The extension does. `SlideAnimationEnabled` joined the same way, later: its absence from an older DropTerm reads as `true`, the configuration's default.

## The macOS binding

The same contract, one different address: on macOS there is no session bus, so the running instance serves the two interfaces peer-to-peer over a local unix domain socket - no bus daemon, no new external service, nothing privileged. The members, signatures, object path, and the CLI's wire encoding are byte-identical to the tables above; only the transport differs, so the [stability promise](#the-stability-promise) covers both bindings equally.

- **Socket path**: `$TMPDIR/dropterm.sock` (launchd's per-user scratch directory), falling back to `/tmp/dropterm-<uid>.sock` when `$TMPDIR` is unset. The socket file is created user-only (`0600`).
- **Dev builds** answer at `$TMPDIR/dropterm-dev.sock` (fallback `/tmp/dropterm-dev-<uid>.sock`) - the same release/dev split the bus name carries on Linux, so the two identities coexist as two sockets instead of contending for one.
- **Single instance = bind success**: the first launch binds and serves every connecting client its own peer-to-peer connection at the same object path. A second launch connects, calls the same members - the destination field still names the bus name, a peer-to-peer convention your proxy library will ask for - and exits by the same table: a delivered verb is exit 0.
- **A stale socket** - the owner crashed and left the file behind - refuses the connect, is unlinked, and is retaken by the relaunch before serving. An owner that accepts but never answers (wedged) refuses the second launch after the same 5 s silence deadline as on Linux: exit 1, never a duplicate instance.
- **`platform_data`** rides empty from DropTerm's own second launch - the XDG activation tokens do not exist on macOS - and is accepted and dropped exactly as on Linux; the member's argument shape is unchanged for consumers.

The trust boundary is the socket file's `0600` mode in the user's own `$TMPDIR` - the same-session authority model the session bus carries on Linux ([Architecture](https://github.com/l1br3-io/dropterm/blob/main/docs/docs/architecture.md)).

## Writing a consumer

The CLI is the reference consumer: a second launch forwards its verb through `org.freedesktop.DBus` to the running instance, and the same one encoder/decoder pair (`cli.rs`) serves every word-carrying tab verb. An out-of-tree consumer needs only a D-Bus client; everything on this page is the whole contract, and the verbs' full semantics are one hop away in the [CLI reference](cli.md).
