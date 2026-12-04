import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/paste-uptime): one command, "Paste the system
// uptime into the pane"; the handler types `uptime -p`'s line plus a newline
// with send_text - the uptime lands in the pane as if you typed it, and the
// command runs. The figure draws the line just typed at the prompt
// (uptime -p format).

emit({
  name: "paste-uptime",
  alt: "The DropTerm window with paste-uptime's chord result: the system uptime typed at the prompt as if entered by hand, up 2 weeks, 3 days, 4 hours, 51 minutes.",
  opts: {
    pane: {
      lines: [
        [["$ just check", "c-fg"]],
        [["ok", "c-green"], ["  fmt · clippy · test · docs-check", "c-dim"]],
      ],
      prompt: true,
      typed: "up 2 weeks, 3 days, 4 hours, 51 minutes",
    },
  },
});
