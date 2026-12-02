-- The job-done doorbell's other half: a desktop notification when a
-- pane's work ends, not just when it rings.
--
-- Two events cover the ending of things:
--
--   `child-exit` fires per finished command (the OSC 133;D report the
--   shell emits when a job wraps up), carrying `{ tab, code }`.
--
--   `exit` fires once, as the tab's whole shell tears down, carrying
--   `{ tab }`.
--
-- The manifest carries `activation: ["on_startup"]` for the same
-- reason bell-notify does: an event never activates a lazy plugin, so
-- a listener loads at host start or hears nothing.
--
-- notify-send is the usual desktop notification tool; where it is
-- missing the call just fails quietly and nothing else changes.

local dropterm = require('dropterm')

-- A command wrapped up. `code` is its exit status - the number every
-- script knows: zero was success.
dropterm.on('child-exit', function(p)
  os.execute(string.format(
    "notify-send 'DropTerm' 'Tab %d: job finished (exit %d)' 2>/dev/null",
    p.tab, p.code))
end)

-- The pane's shell itself is gone, as the pane tears down. One last
-- word from the plugin before the tab disappears.
dropterm.on('exit', function(p)
  os.execute(string.format(
    "notify-send 'DropTerm' 'Tab %d: shell exited' 2>/dev/null",
    p.tab))
end)
