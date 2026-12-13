import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/command-watch): while a command runs - any tab,
// shown or hidden - the band view answers one chip, `▶ running` (tip "A
// command is running somewhere. It clears when the command ends"); `child-exit`
// clears it. The figure draws the start: sleep 30 typed at the prompt, the
// chip up. Plugin chips trail the shell's own chips, so the chip follows the
// clock.

const CORE = [["○ zsh", "c-dim"], ["⌂ ~/dropterm4", "c-fg"], ["⎇ main", "c-fg"], ["⧗ build 2:41", "c-fg"]];

emit({
  name: "command-watch",
  alt: "The DropTerm window with the command-watch plugin's ▶ running chip in the chips band while sleep 30 runs at the prompt.",
  opts: {
    chips: [...CORE, ["◷ 12:34", "c-fg"], ["▶ running", "c-fg"]],
    pane: {
      lines: [
        [["$ just check", "c-fg"]],
        [["ok", "c-green"], ["  fmt · clippy · test · docs-check", "c-dim"]],
      ],
      prompt: true,
      typed: "sleep 30",
    },
  },
});
