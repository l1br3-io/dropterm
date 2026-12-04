# SSH profiles

A plugin does not need a script. This folder is one `plugin.json` that
offers three shell profiles - hosts to ssh into - and DropTerm lists
the offers on Settings' Plugins page. Nothing runs until you add a
profile to your own; after that the hosts sit in every tab folder,
palette, and profile switcher, like profiles you made by hand. It
demonstrates the manifest's `profiles` list - an offer-only, zero-Lua
surface - and what a manifest-only plugin directory is.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the ssh-profiles plugin's offered profiles in the tab strip's plus folder: web-prod, db-staging and build-box, ready to open as profiles.">
</picture>

**What you should see:**

1. Open Settings → Plugins. Three cards stand under **SSH hosts**,
   each showing the command it would run - read it; it runs as you.
2. Pick **Add to profiles** on `web-prod`. The card reads **Added**.
3. The profile is yours now: it shows in the tab strip's `+` folder,
   the palette's **Switch Profile**, and the Profiles page - editable,
   removable, makeable default, like any profile of your own.
4. Edit `plugin.json` (say, change the host) and the card flips to
   **Update**, offering to replace your copy. Decline and nothing
   touches it - your profile went its own way the moment it was added.

## The files, one by one

**`plugin.json`** - the whole plugin, and the only file. Each row of
`profiles[]` is one offer:

```json
{
  "id": "web-prod",
  "name": "web-prod",
  "command": "ssh web-prod.example.com",
  "env": { "TERM": "xterm-256color" }
}
```

| Key | Meaning |
|---|---|
| `id` | the offer's slug on the Plugins page; never written to your profiles |
| `name` | the profile's name once added - its identity in the `+` folder, the palette, the switcher |
| `command` | the command line, split on whitespace, no quoting |
| `env`, `cwd`, `color-scheme`, `font-size`, `scrollback-lines` | optional extras, applied as the profile form's own fields |

The host checks shape at the scan (a wrong row costs one log line and
the row) and everything else - whether the name is free, whether the
scheme exists - when it lists the offer, with the profile form's own
reasons. **Adding is a snapshot**: the declared values copy into your
profiles through the same write the form's Save makes, and the plugin's
later changes never touch them.

There is no `plugin.lua` here, and none is needed: a manifest advertises
without running anything, and a directory with a manifest but no
`plugin.lua` loads all the same. The trust model still applies - read
the command on the card before you add it.

## Surfaces this demonstrates

- the `profiles` manifest key - the `id`, `name`, `command`, `env`,
  `cwd` and `scrollback-lines` row keys
- a manifest-only plugin: no `plugin.lua`, nothing to load but the offers
- the manifest's `name` key

## Customize

- Replace the hosts with your own; the `-J bastion` row shows the
  ProxyJump shape, the `env` row shows extra environment.
- Keep the folder as your private "profile library" across machines:
  copy it into `plugins/` anywhere, add selectively.
- Pair it with a script - one command per host calling
  `dropterm.tabs.new('<profile>')` opens a host in a new tab - and you
  have the full tour. That is [script commands](../../../docs/docs/script-commands.md)
  territory.

## Reading further

- [Profiles](../../../docs/docs/plugins.md#profiles) - the row keys, the card states, the snapshot rule
- [The Plugins page](../../../docs/docs/settings.md#plugins-page) - where offers and settings live
