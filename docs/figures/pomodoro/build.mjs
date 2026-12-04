import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/pomodoro): chip `◐ %d:%02d` in the chips band,
// counting down beside the clock; at rest no chip; tip "Focus timer. Click to
// stop". The figure draws the running state.

const CORE = [["○ zsh", "c-dim"], ["⌂ ~/dropterm4", "c-fg"], ["⎇ main", "c-fg"], ["⧗ build 2:41", "c-fg"]];

emit({
  name: "pomodoro",
  alt: "The DropTerm window with the pomodoro plugin's chip in the chips band: a red ◐ 24:59 counting down between the git branch chip and the clock.",
  opts: {
    chips: [...CORE, ["◐ 24:59", "c-red"], ["◷ 12:34", "c-fg"]],
  },
});
