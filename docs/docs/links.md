---
title: Links
sidebar_label: Links
hide_title: true
description: "Hover a link to see where it really points; Ctrl+click opens it, your plugins asked first."
redirect_from:
  - /links/
---

# Links

Text in the terminal becomes something you can act on. Three kinds of link exist today: one the program itself marked with OSC 8 - a hyperlink escape sequence, so the label may read `click me` while the address underneath is anything - one a spotting rule guessed: a web address printed as plain text, recognized by its shape, or a match of a rule of your own ([below](#custom-rules)); and one a file path that is on this machine ([below](#file-paths)). Tagged wins where two sit on the same cells; the program said what the link is, and the rule only guesses.

## Hovering a link

Hover a link and three things happen, all of them reversible by moving away:

- The link **underlines while the pointer is on it** - the whole link, across every row it wraps onto, and only while hovered. Move off and the underline is gone; scroll while hovered and the underline follows the text or disappears, never sticking to the row the link used to sit on.
- The pointer becomes a **pointing hand** over the link and the text cursor again over plain text. Nothing changes while the pointer is outside the pane.
- A **tooltip shows the address the link really points to** - the tagged address, never the label dressed up as one. It appears at once, beside the pointer, under the link's own row, and stays where the link was entered until you move to a different link.

Hovering on its own opens nothing. It is read-only: no mouse reporting reaches the program, and a hover never changes what the terminal sends. Opening is a click.

## Opening a link

Open a link with `Ctrl+click` on Linux and Windows, `Cmd+click` on macOS. Or right-click the link and pick **Open link**. Both go the same way: your plugins are asked first ([below](#what-a-plugin-can-change)), and when none of them takes the link the core rules decide.

- **The chord is fixed.** It is not a binding: it has no row on the Keybindings page, and `custom_key_binds` cannot change it ([keybindings](keybindings.md#why-some-bare-keys-stay-free)).
- **The press and the release must agree.** The press takes the link under the pointer, and the release opens it only when it lands on that same link. Press on a link, move over plain text, release: nothing opens and nothing is selected.
- **It works inside a program that takes the mouse** - vim with `set mouse=a`, tmux. A `Ctrl+click` on a link is the terminal's own and never reaches the program. A `Ctrl+click` on plain text, and every click without the modifier, reach the program as before.
- **A double `Ctrl+click` opens once.**
- **The two menu rows stand only over a link**, right after Paste: **Open link**, the same door the chord uses (a plugin sees it as `via = 'menu'`), and **Copy link address**, which puts the address on the clipboard the way Copy does. Right-click plain text and neither row is there.

### When no plugin of yours takes a link

Your plugins' `link-open` handlers are asked first, and the first decided answer wins: one may take the link, or refuse it with a message that shows as the verdict. A handler that passes hands the link on.

When none of yours decides, the core rules do: the embedded `core-links` plugin, asked last. It reads the address alone, in four branches:

| The address | What happens |
|---|---|
| `dropterm://dropterm.<name>` | the command palette's row `<name>` runs; when no row carries that name, the verdict is `There is no action named <name>` |
| any other `dropterm://` address | nothing opens; the verdict "No plugin handles this link" |
| a `file://` address on another machine, as `file://otherhost/etc/passwd` | nothing opens; the verdict "That file is on another machine" |
| anything else, web and `mailto:` addresses included | the system's own app for it opens, and the terminal gets out of its way once the launch lands, with `hide_on_focus_loss` on and with it off |

The same four branches are written a second time, in Rust, as the floor under the chain. The floor acts when the plugin host is gone, and when 100 ms have passed since the click without a decision; an answer that comes after that changes nothing. On the floor, an address the system's opener refuses shows the verdict "Nothing on this system opens this kind of link".

A verdict is one short line in the chips band, in the seat a refused paste uses, and it retires on its own after three seconds. Nothing else moves: the terminal stays where it is.

## The keyboard picker

`Ctrl+Shift+E` (`Cmd+Shift+E` on macOS) lists every link on the visible screen of the active tab, in reading order: each link's text, and its address dimmer beside it. It is a binding - the `link_picker` row on the Keybindings page ([keybindings](keybindings.md#the-defaults)) - so you can rebind it. Type to narrow the list over the text and the address, `Up` and `Down` to move, `Enter` to open the highlighted link, `Escape` to close it and give the keyboard back to the shell. On a screen with no link the list says `No links on this screen`. `Enter` opens the way a click does: your plugins are asked first and the core rules decide, the floor and the verdicts included. The chord again, or the command palette's own, closes it.

## What a plugin can change

Hovering tells a plugin where you point, and a plugin gets the first say on what a click does.

- **Watching.** A plugin that declares the `link-watch` permission is told each link the pointer comes onto - its address, its text, its kind - and once more when the pointer leaves. It cannot change the hover: the underline, the hand and the tooltip stay the terminal's.
- **Answering a click.** Before a link opens, the plugins' `link-open` handlers are asked in order. One may take the link (`{ handled = true }`), or refuse it with a message (`{ warn = 'text' }`) that shows as a brief verdict in the chips band. A handler that returns nothing passes the link on. A handler that needs a command's answer cannot wait for it here: its answer has to land inside the 100 ms, so one that calls out starts the command with `dropterm.spawn` and acts on the result when its event arrives ([background jobs](plugin-runtime.md#background-jobs)).
- **Replacing the core rules.** What a link does when no plugin of yours answers is itself a plugin, `core-links`, embedded in the app and asked after every plugin of your own. A folder in `plugins/` named `core-links` replaces it whole.

The events, their payloads and the three answers: [Link events](plugin-runtime.md#link-events).

## File paths

A file path in the output is a link once the terminal has checked that the file is on this machine: `/etc/hosts`, `~/Documents`, or one read from the tab's working directory (`src/main.rs`, `../Cargo.toml`), with an optional position after it (`src/main.rs:42`, `src/main.rs:42:7`). The tooltip shows the resolved path with its position. `Ctrl+click` opens the file in the system's usual app, a folder in the file manager; the position is ignored there and rides the payload to your plugins instead, so an editor that jumps to a line is a plugin's job ([Link events](plugin-runtime.md#link-events)).

- **Only a file that exists is a link.** The check runs away from the terminal's own thread: a dead disk delays only its own path. A path that is not there is plain text, and is asked about again two seconds later at the earliest, whenever the screen changes.
- **A path is one word:** a space ends it, so `my docs/x.txt` reads as `docs/x.txt`. A web address is never a path, a tagged or spotted link wins over a path on the same cells, and a path wrapped onto a second row is read as two pieces.
- **Another machine's files are not links.** In a tab whose shell reports a working directory on another host, an SSH tab's ([OSC 7](shell-integration.md#the-working-directory-osc-7)), no path is a link. A tab with no report is read as local, so a path of its output that exists on this machine is one: the known limit.
- **On Windows a path needs forward slashes** (`C:/Users/me/notes.txt`); one written with backslashes is not a link.

## Custom rules

The built-in scan knows one shape, a web address. `link_rules` in `config.ron` teaches it more: a pattern, and the address a match links to, written as data - no script runs to spot a link. An issue number can become a link to its page, a ticket ID a link to its tracker, and a word a `dropterm://` address a plugin of yours answers. The rules, the template's fill and the details are on the configuration page ([link rules](configuration.md#link-rules)).

```ron
link_rules: [
    (
        name: "issue",
        pattern: "#(\\d+)",
        template: "https://github.com/l1br3-io/dropterm/issues/$1",
    ),
    (
        name: "deploy-ticket",
        pattern: "DEP-([0-9]+)",
        template: "dropterm://agent.ticket?id=$1",
    ),
],
```

- **Rules add to the built-in scan and cannot remove one.** A web address is a link with or without rules; with rules it is one link among more.
- **A rule's link is hovered and opened like any other.** It underlines on hover, the tooltip shows the address the template filled, and `Ctrl+click` or the menu's **Open link** goes through your plugins first, exactly as above. `#123` reads as `#123` and opens its issue's page.
- **Where a match ends is the pattern's doing.** The built-in scan trims a trailing comma or period off a web address; a rule keeps whatever its pattern matched.
- **A capture goes into the address as the output wrote it.** Nothing is escaped on the way. `DEP-([0-9]+)` takes digits alone; a looser `DEP-(\S+)` would let a line of output add to the address, as `DEP-45&env=prod` adds a second argument to the ticket rule above. Keep a pattern closed.
- **Two links on the same cells: the longer match wins**, and at equal length the built-in scan's link, then the earlier rule in the list. A link the program tagged itself always wins over either.
- **A broken rule is skipped, never fatal.** One with an empty field or a pattern that does not compile costs one quiet `dropterm:` log line naming it; the other rules, and the rest of the config, load.
- **An edit applies live.** Save `config.ron` and the changed list is in use on the config echo's next view pass.

## Links from other apps

A link can also arrive from outside the terminal: a web page, a document, a script running `xdg-open`. On Linux the installed release answers to the `dropterm://` scheme ([DropTerm links](dropterm-links.md)), so anything that opens an address can hand DropTerm one. A link from outside has no hover and no `Ctrl+click` behind it, so a gate stands at the door: `outside_link_namespaces` in `config.ron` ([configuration](configuration.md#behavior-toggles)), empty until you fill it in.

```ron
// Namespaces other programs may send. Empty: nothing from outside runs.
outside_link_namespaces: ["agent"],
```

- **Nothing runs until its namespace is listed.** An empty list, or a namespace missing from it: the link is refused, at the cost of one `dropterm:` log line that names the address and the namespace (`Outside links from '<namespace>' are not allowed`), and nothing else moves. The terminal is usually hidden when a link arrives, so the log line is the record.
- **A listed link opens the way a click does**, from the tab that is active: your plugins are asked first, with `via = 'outside'`, and the core rules decide ([above](#when-no-plugin-of-yours-takes-a-link)). The terminal does not show for it. With no tab open the link is dropped with one log line, and with no DropTerm running the launch starts it plain and drops the links, one line each.
- **Listing `dropterm` allows the palette rows from outside, `quit` and the close sweeps included.** `dropterm://dropterm.toggle_status_bar` toggles the chips; `dropterm://dropterm.quit` quits, unless a plugin of yours refuses it, as the `link-guard` example does. `dropterm://dropterm.paste` puts the clipboard into that tab's shell, and `dropterm://dropterm.scheme:<name>` changes the color scheme. A row's arguments follow the rule a click follows: only a command that opted in receives them. List `dropterm` when you want that, and leave it off when you do not.
- **A web page asks first.** The browser asks on its own before it launches DropTerm for a scheme; the question is the browser's, and DropTerm draws nothing for it. A script's `xdg-open` asks nothing, so a link that comes that way meets the list and your plugins, and nothing else.
- **The authority is the one D-Bus already has.** A local process can already drive every verb over D-Bus, `new-tab --cmd` included ([the authority model](dbus.md#orgfreedesktopdbusactivation---the-verb-interface)); the scheme's door is the one web pages and documents use, and the list is what stands behind it.

Only an installed release answers the scheme. The dev identity, the `just dev` build, does not take it: two handlers for one scheme would shadow each other.
