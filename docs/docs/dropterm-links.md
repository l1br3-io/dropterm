---
title: DropTerm links
sidebar_label: DropTerm links
hide_title: true
description: "Anything can print a dropterm:// link; opening one runs the palette row it names. The grammar, the namespaces, a link's arguments, and the guards."
---

# DropTerm links

A link can point at DropTerm itself. Anything that prints a `dropterm://` address makes it a link, spotted by its shape like a web address, and opening it runs what it names without the terminal going anywhere. It opens as every link does ([links](links.md)): a `Ctrl+click`, the menu's **Open link** row, or the keyboard picker.

The address is `dropterm://<namespace>.<rest>`, cut at the first dot, and the namespace says whose it is. Write the scheme and the namespace lowercase, the namespace a name of letters, digits and hyphens: with an uppercase letter in either, the address is plain text, never a link, and one a program tags itself is refused when clicked, never opened.

| Namespace | Whose it is | What opening it does |
|---|---|---|
| `dropterm` | DropTerm's own | runs the command palette's row the rest names |
| any other | a plugin's or another tool's | the first `link-open` handler to take it decides; with none, the verdict "No plugin handles this link" |

DropTerm never looks inside another namespace.

The rest of a `dropterm` link is a palette row's id, then an optional query:

```
dropterm://dropterm.toggle_status_bar
dropterm://dropterm.script/deploy?env=prod&dry=true
dropterm://dropterm.scheme:Solarized%20Dark
```

- **The name is the row's id**: a bound row's is the one the [keybindings](keybindings.md#the-defaults) table lists a chord under, `toggle_status_bar`; a dynamic row's is built the same way for all of them, `go-to-tab:3`, `new-tab:work` for a profile named `work`, `settings:keybindings`, `scheme:Dracula`, `script/deploy` for a script command. When no row carries the name, the verdict is "There is no action named `<name>`".
- **A character a link cannot carry is percent-encoded**, a space as `%20`: `scheme:Solarized Dark` is written `scheme:Solarized%20Dark`. A `+` is a plus, never a space.
- **The tooltip names the action** before you click, "DropTerm action: `toggle_status_bar`"; a link with a query adds the address as written on a second line.

**Arguments.** The query is `key=value` pairs, percent-encoded the same way, at most 16 keys and 256 bytes a value. They reach a script command that asked for them ([script commands](script-commands.md#link-arguments)) and no other row: a query sent to any other row gets the verdict "This action takes no arguments" and nothing runs. A malformed link, a bad escape or a query past the caps, gets "No plugin handles this link".

**Read the tooltip before you click.** Any output can print such a link, on a server you ssh into as much as on your own machine. Two things stand guard: a link opens only on a deliberate `Ctrl+click`, or on the menu's **Open link** row or the keyboard picker's `Enter`, never on a hover; and before you click, the tooltip shows what it will run. A link carries no argument unless a command asked for them. `quit` is a palette row like any other, so a user who wants it refused from links installs the [`link-guard`](https://github.com/l1br3-io/dropterm/tree/main/plugin-kit/examples/link-guard) example, a plugin whose `link-open` handler refuses that one address.
