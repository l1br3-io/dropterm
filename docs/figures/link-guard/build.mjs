import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/link-guard): Ctrl+click on the printed
// `dropterm://dropterm.quit` link meets the plugin's `link-open` handler,
// which answers `{ warn = 'quit is refused from a link' }`. The verdict
// renders as one chip in the refusal's own look - the scheme's attention
// red, leading the chips band (app_shell/bands.rs, the link-verdict chip).
// The link itself draws underlined; DropTerm stays open.

emit({
  name: "link-guard",
  alt: "The DropTerm window with link-guard refusing a quit link: the red verdict chip quit is refused from a link leading the band over the pane's dropterm://dropterm.quit.",
  opts: {
    chips: [["quit is refused from a link", "c-red"], ["○ zsh", "c-dim"], ["⌂ ~/dropterm4", "c-fg"], ["⎇ main", "c-fg"], ["⧗ build 2:41", "c-fg"], ["◷ 12:34", "c-fg"]],
    pane: {
      lines: [
        [["$ just check", "c-fg"]],
        [["ok", "c-green"], ["  fmt · clippy · test · docs-check", "c-dim"]],
        [["dropterm://dropterm.quit", "c-fg", { u: true }]],
      ],
      prompt: true,
    },
  },
});
