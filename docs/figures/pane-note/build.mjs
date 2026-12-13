import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/pane-note): a pane program sets the note with
// OSC 1337 SetUserVar (the README's printf); the band view answers one chip
// carrying the value, with `copy` so a click copies it. The figure draws the
// README's own walkthrough: NOTE = deploying.

const CORE = [["○ zsh", "c-dim"], ["⌂ ~/dropterm4", "c-fg"], ["⎇ main", "c-fg"], ["⧗ build 2:41", "c-fg"]];

emit({
  name: "pane-note",
  alt: "The DropTerm window with the pane-note plugin's deploying chip in the chips band, set by the printf at the prompt.",
  opts: {
    chips: [...CORE, ["◷ 12:34", "c-fg"], ["deploying", "c-fg"]],
    pane: {
      lines: [
        [["$ just check", "c-fg"]],
        [["ok", "c-green"], ["  fmt · clippy · test · docs-check", "c-dim"]],
      ],
      prompt: true,
      typed: `printf '\\033]1337;SetUserVar=NOTE=%s\\007' "$(printf 'deploying' | base64)"`,
    },
  },
});
