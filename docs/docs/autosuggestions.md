---
title: Autosuggestions
sidebar_label: Autosuggestions
hide_title: true
description: "Fish-style ghost text from the tab's own history."
---
# Autosuggestions

Typing a repeated command finishes itself: as you type, the rest of the most recent matching command from this tab's own history shows as dim ghost text after the cursor - fish's interaction, computed entirely terminal-side. The ghost shows in [`rich` mode](rich-input.md#the-two-modes) only; `native`, the default `input_mode`, is the bare shell and shows none of it. Nothing ever executes without an explicit accept: Right takes the whole suggestion, Alt+Right one word (leading spaces included), Escape clears it - it stays cleared until the line changes, which then suggests anew. Until an accept key sends it, the ghost is inert pixels.

## The sources

The history is this tab's own, scraped from the screen as commands finish - what you run lands on top as the more recent truth. A fresh tab seeds once at spawn from the shell's own history file (`~/.bash_history`, `~/.zsh_history`, or `~/.local/share/fish/fish_history`; on Windows, PowerShell's PSReadLine file under `%APPDATA%` - `Microsoft\PowerShell\PSReadLine\ConsoleHost_history.txt` for `pwsh`, `Microsoft\Windows\PowerShell\…` for Windows PowerShell - the default locations, read-only, nothing ever written, nothing leaves the machine). In a WSL tab the history is the distribution's own, seeded once through the `\\wsl$` path Windows exposes - a distribution too slow to answer seeds nothing, and nothing waits for it. A tab spawned with the ghost off (`input_ghost`) never touches the file; enabling it later seeds at the next respawn.

Prompt truth, integrated by default: the shells it injects into (`bash`, `zsh`, `fish`, and PowerShell on Windows - [shell integration](shell-integration.md), default on, `shell_integration` the kill switch) report their own prompt zones, so prompts a grid read cannot decide - the exotic, themed, multi-line ones - claim as prompts and the lane runs there (when each prompt re-read lands is [rich input's](rich-input.md#the-limits-of-the-screen-read)). Where the marks are absent (other shells, a remote shell over ssh, the kill switch off), the grid read stays the fallback with its honest-silence rules: typing `ssh` hands the foreground to the ssh client, so suggestions stay silent for the whole session; a tab spawned as ssh (a profile command) suggests from its own scraped history - the remote machine's commands, read off the grid.

Honest silence: no suggestion inside vim or htop (a child holds the foreground), on a `read -p` prompt (the marks still say command-running), or while scrolled back - and, where the marks are absent and the grid read is the truth, on a multi-line / right-side prompt (the line no longer matches the prompt anchor). Nothing suggests while text stands after the cursor, an autosuggestion your shell draws itself included. Uncertainty always degrades to no suggestion, never a wrong one. Width is the one exception: a ghost too wide for the columns left on the line clips to what fits with a trailing `…` - fish's own rule - and with fewer than three columns free nothing is drawn while the suggestion stays live for accepting. The clip is display-only: an accept always writes the full text.

## The delay

`autosuggestions_delay_ms` (default `0` - fish parity, today's behavior) holds a qualifying suggestion back until your typing has been stable for that many milliseconds: no ghost churning while you type, one ghost appearing at the pause. It changes *when* a suggestion is seen, never *which* suggestion wins. The knob's remaining behavior - the restart on any keystroke, the live apply - is [configuration](configuration.md#auto-complete)'s row.

## Paths

Beyond history, a typed path token completes itself from the filesystem: `~/sr` ghosts its completion when one is certain, `./do` ghosts `cs/`, `/usr/bi` ghosts `n/`. The same ghost, the same keys. History still outranks paths: a command you have run before wins over the directory listing.

- Any path-shaped token completes: rooted at `~`, `.`, `..`, or `/`, or carrying a `/` anywhere (`sr/x` too). A bare word like `src` never triggers it - that stays history's (and the command catalog's) territory.
- A unique match completes fully, directories suffixed `/` and stopping there - one completion, never a menu. An ambiguous field completes only what every match shares: with both `src` and `srv` present, `~/s` ghosts `r` and `~/sr` ghosts nothing - a guess between live alternatives is wrong half the time.
- Dotfiles (`.`-prefixed names) complete only when your typed component starts with the dot, matching the shell's own convention.
- Names the shell would mangle are backslash-escaped (`my file.txt` suggests `my\ file.txt`); a printable name past those rides whole inside single quotes (`café` suggests `'café'`); a name neither form can save - a newline, a control character, an embedded quote - suggests nothing rather than something wrong.
- Paths are *local-machine* knowledge, so they only run on a tab whose spawned program is a shell (bash, zsh, fish, sh, dash, ksh, csh, tcsh): on a tab spawned as ssh the working directory DropTerm can read is the wrong machine's, so paths stay silent there - history keeps suggesting, read off the screen; and typing `ssh` inside a tab is silent end-to-end.
- The working directory those providers read is the kernel's per-pid truth on both platforms - `/proc/{pid}/cwd` on Linux, the shell's current-directory vnode on macOS - always the tab's live cwd, so completions follow a `cd` without a re-spawn.

`autosuggestions_paths_enabled` (default `true`) turns paths off back to history-only; the flip lands at the next typed prefix.

## Command names

A fresh tab, an empty history: `gi` still finishes itself - to `git`, or whatever the shortest local match is. The command word at the command position completes from the executables on the tab's `$PATH`, snapshotted when the tab spawns and never rescanned; a profile's env-map `PATH` is the PATH it completes from.

- Only the command position: the first word of the line, leading spaces aside. Once an argument is open (`git che`), the catalog has nothing to say - that stays history's (and paths') territory.
- Among the names the typed word starts, the **shortest** match wins, ties broken alphabetically; the match must extend the word - typing `git` with `git` installed suggests nothing.
- The catalog stays silent below two typed characters - an accuracy ruling, not a toggle: at one character the shortest-match rule over every executable on `$PATH` is a coin flip among hundreds, so a fresh tab's `g` ghosts nothing, and `gi` → `git` is the floor's own threshold. History is untouched: on a lived-in tab `g` still completes from the tab's own history.
- History outranks the catalog always: run `git status` once and `gi` ghosts `t status` from then on. The handover is invisible; the catalog never replaces a suggestion your own past already answered.
- It is *local-machine* knowledge (it lists the spawn-time `$PATH`), so it rides the same shell gate as paths: silent on a tab spawned as ssh or any other non-shell program, while history keeps suggesting.
- Escaping as [paths](#paths): mangled names backslash-escaped, the printable past those single-quoted, a name neither form can save suggests nothing.

`autosuggestions_commands_enabled` (default `true`) turns it off back to history-only; the flip lands at the next typed prefix.

## Subcommands and flags

`git che` ghosts `ckout` - and `git commit --am` ghosts `end`, `docker compose u` ghosts `p`. The words after the command complete from the embedded core tier - ninety-two commands' trees derived once by maintainers from [withfig/autocomplete](https://github.com/withfig/autocomplete) at a pinned version (curated by rule-based audit), each command carrying its subcommands, each subcommand its own flags, each flag the argument it takes - walked word by word to the seat the line has reached. An installed data file, the extended tier (532 more commands), adds beside the floor while *Extended completions* is on (the default; `sudo just install` stages it), and your own `completions.toml` beside the config [replaces any command it re-declares, from either tier](configuration.md#the-completions-data-file). The same ghost, the same keys - and history still outranks every tier: a command you have run before wins over any entry.

- **Each subcommand answers its own flags**: `git commit --am` completes commit's `--amend` from commit's own list, not the command's whole table. A flag marked persistent in the file rides into every subcommand below it - and the built-in five's flat tables ride that way entirely (git accepts its flags before and after subcommands alike), so `git checkout --dr` still ghosts the same flag as `git --dr`.
- **A flag's argument takes the next seat**: after `--emit` - with `=` or a space - the next word completes from that flag's own suggestions (`rustc --emit=a` ghosts `sm`; accepting writes the bare value, never an `=`). A flag whose argument carries no suggestions is silent there (`mkdir -m ` ghosts nothing), and a file/folder argument hands the seat to [paths](#paths) (`git add src/` completes from the directory listing; `git add a b --` returns to add's own flags).
- **Subcommands nest to any depth**: `gh pr cre` ghosts `ate` - each complete word descends one level. A command argument restarts the walk on the named command's own tree, the sudo shape: `sudo apt ins` completes from apt.
- **An unknown flag mid-line is tolerated**: `git --whatever st` still ghosts `ash` - a flag the tree does not know is skipped, never fatal.
- **Short flags are recognized, never offered**: a short form you type is understood - its argument consumes, so `mkdir -m 755 ` reaches the folder seat - but short flags never complete. Collisions with bundled short flags are guesswork, and a single-choice ghost pays a wrong accept.
- A bare `--` ghosts nothing - an accuracy ruling, not a toggle: two dashes alone match every long flag in the table equally, so any pick is a guess without evidence. One character past the dashes (`--a`) is where a flag prefix starts discriminating, and the curated subcommand seat stays strong even at one character (`git a` ghosts `dd`).
- The match policy is the command catalog's: strict prefix, must extend, shortest match wins, ties broken alphabetically - unchanged; what grew is the pool under it. A flag already typed never completes again, and a flag another excludes (`exclusive_on` in the file) steps aside once its excluder is typed.
- Commands outside the table are silent - the provider never guesses. The table is universal knowledge (it describes git, not this machine), but it rides the same shell gate as paths and the catalog: silent on a tab spawned as ssh or any other non-shell program, while history keeps suggesting. `python3 wha` ghosts nothing.
- The tiers are data, not derivation: nothing runs `--help`, nothing reads man pages, nothing executes - every file's schema structurally rejects scripts. The extended tier's kill switch is `autosuggestions_completions_extended` (default on); an absent, unreadable, or invalid file answers the floor whatever the key says, and the core floor is always with the binary, wherever the shell gate holds.

## Aliases

`gc --dr` ghosts git's `--dry-run`: when the command word is an alias you declared, its completions come from the command the alias runs. Declared by you, in the config file - DropTerm never reads your shell's rc files, never runs `alias` in the session, and never guesses an alias it was not told. The map is authoritative for what you declare.

Declare aliases in `autosuggestions_aliases` (default empty - no alias re-targets anything), one expansion per alias, hand-edited in the config file:

```ron
// config.ron
(
    autosuggestions_aliases: {
        "gc": "git checkout",
    },
)
```

Re-target, never rewrite: the curated-table lookups run against the expansion's command - `gc che` ghosts `ckout`, the same merge order as typing `git che` - and an accept writes only the suggestion's suffix: your typed `gc` stays `gc`. History outranks the map always: after one real `gc checkout main`, `gc che` ghosts `ckout main` from the tab's own truth. Chains resolve: an alias may map to another alias (`a = "gc"` follows to git), depth-capped at three and cycle-safe (`a = "b"` with `b = "a"` terminates as unmapped - silence, never a guess). The map is *local-machine* truth you declared, so it rides the same shell gate as paths, the catalog, and the curated table. And it applies live: a map written, edited, or emptied takes effect at the next typed prefix - a running tab needs no respawn, and a fresh tab picks the map up at spawn.

## Git generators

`git checkout ma` ghosts `in` from the repository's `main`: when you type an argument where a branch, tag, or working-tree change belongs, the generator provider completes it from the repo the tab's shell sits in. `git switch` takes branches, `git checkout` branches and tags, `git add` and `git restore` take your changed files - and the completions menu lists the whole matching set where the ghost settles for one.

The names come from git itself, read under a contract stricter than any peer ships:

- **Fixed, reviewed, read-only commands**: DropTerm runs three exact `git` invocations of its own - local branches, tags, and the short status - the same argv in the source, reviewed and versioned like any code. Nothing you configure - no config key, no data file - can add, alter, or script a generator.
- **Nothing leaves the machine**: the commands read the repo in the tab's own working directory. No network, no telemetry, no external service - a branch name is not data that travels.
- **A scrubbed, reproducible environment**: the `git` binary is resolved once from the tab's spawn-time `$PATH` and run by absolute path in the tab's working directory, with an environment reduced to `HOME` and a pinned `C` locale - DropTerm's own environment never leaks into a generator, and the output stays parseable whatever your desktop locale.
- **Five seconds, then kill, then silence**: a hung generator is killed at the deadline and drops to no candidates. A missing git, a directory that is not a repo, a failing command - every failure is silence, never a dialog, never a wrong completion. VS Code warns; DropTerm stays quiet.
- **Never over ssh, and never in a WSL tab - neither do the other generated tiers**: the same gate is wider than git - paths, command names, and the curated table all check the spawned program against the local shells' list, and `wsl.exe` is not on it. A WSL tab suggests from history and the typed line alone: the distribution's own past comes through its seeded history, never through Windows-side generators reading the wrong repository. On ssh the readable working directory is the wrong machine's. Scraped history keeps suggesting in both.
- **Typing never spawns anything**: results cache and serve instantly; the cache refreshes when the completions menu opens and at the tab's spawn. A cached name suggests only when no live provider answers: your history always wins, and path and table completions outrank the cache.
- The ghost shows only the letters every matching name shares - the letters Tab types: `git switch fe` over `feature/blabla` and `feature/blue` ghosts `ature/bl`, and two names sharing no next letter ghost nothing. A unique name completes fully. (An earlier rule guessed the shortest name: right half the time.)

The generators are always on - there is no toggle. They ride the same silent, cached, spawn-on-trigger contract as the packaged completions: nothing runs while you type, so the only failure surface is the five-second silence above.

## The menu

The completion menu is [`rich` mode](rich-input.md#the-two-modes)'s other surface, drawn over your shell's prompt row: a candidate list built from every provider at once - every matching history line, path entry, `$PATH` name, curated subcommand and flag - where the ghost must settle for one. It exists only with [`input_mode = "rich"`](rich-input.md#the-two-modes) at a live prompt; `native` has neither. [Rich input](rich-input.md) owns the menu's keys, its layout, and its three ways of opening; [configuration](configuration.md#auto-complete) owns `input_menu` and `input_auto_popup`.

The list is scoped to your keyword: `git st` leads with the curated `stash` and `status` and carries the history line after them, and `~/s` over `src` and `srv` leads with both path entries, where the ghost settles for the shared `r`. A bare `git ` - the command typed, a space after it, nothing more - lists git's whole curated subcommand table above the history lines: the seat rules scope the menu the moment the command word completes, and where the single-choice ghost stays silent with nothing to match, the list itself is information. `git checkout ` - a later seat - lists no subcommands; the seat rules hold at every boundary. The order leans opposite the ghost's: the keyword's scope first - the command's own curated subcommands and flags, its cached git names, the typed token's own directory entries - then the matching history lines, with command names last at the command seat; the single-choice ghost leads with the tab's own truth, a list carrying the seat's scope leads with it. The list re-collects as your line changes and closes when nothing is left to insert.

In `native` mode Tab is the shell's own completion key, byte-for-byte - `\x09` bare, `\x1b[Z` with Shift - shell tab-completion intact in every state (bash lists its files and directories, zsh and fish run their own menus); DropTerm never claims it there. And the ghost never shows a description: single-choice text.

That is the whole feature: ghost and menu are overlays on your shell's own line - [rich input](rich-input.md) for the modes and the keys, [shell integration](shell-integration.md) for the prompt marks, [configuration](configuration.md#auto-complete) for every key behind them.
