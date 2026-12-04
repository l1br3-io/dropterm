import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/accent-styles): the manifest ships two rules —
// tab.active color accent (the scheme's bright blue) + bold; chip.scrolled
// color bright_yellow with an ↑ icon. The scrolled chip only stands when the
// pane is scrolled back, so the figure shows a scrolled session; style-red
// would retint the tab title to the scheme's red, style-restore re-asserts.

const CORE = [["○ zsh", "c-dim"], ["⌂ ~/dropterm4", "c-fg"], ["⎇ main", "c-fg"], ["⧗ build 2:41", "c-fg"]];

emit({
  name: "accent-styles",
  alt: "The DropTerm window with the accent-styles plugin's two rules applied: the active tab's title bold in the scheme's accent blue, and the scrolled-back chip in bright yellow with an up arrow.",
  opts: {
    tabs: [
      { label: "Terminal 1", active: true, accentText: true },
      { label: "Terminal 2" },
    ],
    chips: [...CORE.slice(0, 4), ["↑12", "c-yellow"], ["◷ 12:34", "c-fg"]],
    pane: {
      lines: [
        [["$ just check", "c-fg"]],
        [["ok", "c-green"], ["  fmt · clippy · test · docs-check", "c-dim"]],
        [["$ just build", "c-fg"]],
        [["wrote target/site/build", "c-dim"]],
      ],
      prompt: false,
    },
  },
});
