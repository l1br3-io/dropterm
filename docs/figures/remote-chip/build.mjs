import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/remote-chip): one chip in the chips band,
// text `⇅ <destination>` from ctx.ssh_destination, tip "SSH destination.
// Click to copy"; absent when local. The README's walkthrough runs
// `ssh somewhere`, so the chip reads ⇅ somewhere.

const CORE = [["○ zsh", "c-dim"], ["⌂ ~/dropterm4", "c-fg"], ["⎇ main", "c-fg"], ["⧗ build 2:41", "c-fg"], ["◷ 12:34", "c-fg"]];

emit({
  name: "remote-chip",
  alt: "The DropTerm window with the remote-chip plugin's chip in the chips band: ⇅ somewhere, the pane's SSH destination, sitting between the last-command chip and the clock.",
  opts: {
    chips: [...CORE.slice(0, 4), ["⇅ somewhere", "c-fg"], CORE[4]],
  },
});
