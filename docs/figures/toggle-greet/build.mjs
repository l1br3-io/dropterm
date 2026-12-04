import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/toggle-greet): Settings → Plugins shows four rows
// - Loud greetings (toggle), Flavor (choice strip: formal, casual, kernely),
// Extra lines and Signature (JSON text areas). Binding or palette-picking
// `greet` types the formal greeting "Good evening. The terminal awaits.",
// then each extra line ("Have a good one." by default), then the sign-off
// "-- you". The figure draws the typed result; the settings rows are the
// caption's story.

emit({
  name: "toggle-greet",
  alt: "The DropTerm window with the toggle-greet plugin's greeting typed into the pane: the formal greeting, the extra line Have a good one., and the sign-off -- you.",
  opts: {
    pane: {
      lines: [
        [["$ greet", "c-fg"]],
        [["Good evening. The terminal awaits.", "c-fg"]],
        [["Have a good one.", "c-fg"]],
        [["-- you", "c-fg"]],
      ],
      prompt: true,
      ghost: "",
    },
  },
});
