# Tab menu

Two rows on a tab's own right-click menu, each acting on the clicked
tab: **Mark for review** sets a label, **Clear label** removes it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="figure.svg">
  <img src="figure-light.svg" alt="The DropTerm window with the tab-menu example's Plugins submenu open on a tab's right-click menu - Mark for review and Clear label - beside a tab wearing its review badge.">
</picture>

**What you should see:** right-click a tab and open **Plugins ▸** on
its menu: the example's **Mark for review** and **Clear label** stand
there, whatever tab you clicked and whether or not it is focused.
Pick **Mark for review** and the tab wears a yellow *review* badge
beside its title; its title is untouched, and nothing activates the
tab. Pick **Clear label** and the badge leaves. The badge itself is
the core labels plugin's paint (the `core-labels` plugin embedded in
the binary); this example only sets and clears the label.

## The files, one by one

**`plugin.json`** - the manifest. Two commands, `mark` and `unmark`,
and two `tab-menu` rows naming them. `activation: []` - nothing loads
until the first pick, then the registrations exist for the session.
The rows stand on every tab, with no condition.

**`plugin.lua`** - the script. `mark` calls
`dropterm.tabs.label(p.tab, 'review', 'yellow')`, skipped when the tab
already wears the `review` label; `unmark` calls
`dropterm.tabs.label(p.tab, '')`, an empty text being the clear.
`p.tab` is the clicked tab's id on a `tab-menu` pick, active or not;
a chord or palette run reaches the same key with the active tab.

## Surfaces this demonstrates

- the manifest's `tab-menu` rows - each a `label` and a `command` this
  manifest declares
- `dropterm.tabs.label` - the eighth tab verb, setting and clearing
  the clicked tab's label
- the `label` key on a command run's ctx - `p.label`, the clicked
  tab's standing label, here read to skip a repeat
- the core labels plugin's `tab_chips` paint and its manifest
  `tab-badge.<word>` rules - what draws the badge this example sets

## Reading further

- [Acting on tabs](../../../docs/docs/bands.md#acting-on-tabs-droptermtabs) -
  the eight verbs, the checks, the refusals
- [Tab menu rows](../../../docs/docs/plugin-manifest.md#tab-menu-rows) -
  the manifest key and its rows
- [Styling](../../../docs/docs/styling.md) - the addressable tree,
  `tab-badge` among it
