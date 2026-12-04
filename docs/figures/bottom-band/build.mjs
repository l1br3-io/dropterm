import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/bottom-band): a declared band { id: "dock",
// edge: "bottom" } with one chip, `❯ ` + the working directory's last path
// segment; here the pane's cwd is ~/dropterm4, so the chip reads ❯ dropterm4.

emit({
  name: "bottom-band",
  alt: "The DropTerm window with the bottom-band plugin's own dock strip below the chips band at the bottom edge, carrying one accent chip: greater-than sign, dropterm4.",
  opts: {
    dock: { text: "❯ dropterm4", cls: "c-acc" },
  },
});
