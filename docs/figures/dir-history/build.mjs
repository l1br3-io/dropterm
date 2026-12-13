import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/dir-history): the `dir-back` command - "Return
// this tab to the directory it left" - writes `cd` with the directory the tab
// left, the path quoted (quoted() wraps it in single quotes), as if typed.
// The README's walkthrough: `cd /tmp`, then the command. The figure draws the
// paste-uptime idiom: the line just written at the prompt.

emit({
  name: "dir-history",
  alt: "The DropTerm window with dir-history's return trip: cd '/tmp' typed at the prompt, back to the directory the tab left.",
  opts: {
    pane: {
      lines: [
        [["$ just check", "c-fg"]],
        [["ok", "c-green"], ["  fmt · clippy · test · docs-check", "c-dim"]],
      ],
      prompt: true,
      typed: "cd '/tmp'",
    },
  },
});
