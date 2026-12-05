-- The tab-menu example: two rows on a tab's own right-click menu, each
-- acting on the clicked tab. The badge is the core labels plugin's
-- paint; this example only sets and clears the label.
--
-- A `tab-menu` row runs its command with the clicked tab's id in ctx,
-- active or not, so `p.tab` is the tab the menu opened on. A command
-- also runs from a chord or the palette, where the active tab's id
-- stands in the same key.

local dropterm = require('dropterm')

-- Mark the clicked tab, unless it already says `review`: one set is
-- enough, and a second press is a no-op.
dropterm.command('mark', 'Mark the clicked tab for review', function(p)
  if p.label and p.label.text == 'review' then return end
  dropterm.tabs.label(p.tab, 'review', 'yellow')
end)

-- Clear the clicked tab's label. An empty text is the clear.
dropterm.command('unmark', "Clear the clicked tab's label", function(p)
  dropterm.tabs.label(p.tab, '')
end)
