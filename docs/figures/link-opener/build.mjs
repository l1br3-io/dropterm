import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/link-opener): Ctrl+click on a loopback address -
// localhost or 127.0.0.1, any port - is claimed with `{ handled = true }` and
// opened through `dropterm.open_url` with no options: the browser opens and
// the window stays put, the core rules never asked (they would have hidden
// the terminal). The figure draws the window staying put: the printed link
// underlined, the prompt alive below it.

emit({
  name: "link-opener",
  alt: "The DropTerm window with link-opener claiming a loopback link: http://localhost:3000 underlined in the pane, the window staying put while the browser opens.",
  opts: {
    pane: {
      lines: [
        [["$ just check", "c-fg"]],
        [["ok", "c-green"], ["  fmt · clippy · test · docs-check", "c-dim"]],
        [["http://localhost:3000", "c-fg", { u: true }]],
      ],
      prompt: true,
    },
  },
});
