import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/bell-notify): the plugin has no UI in DropTerm at
// all — it listens for the bell event and calls notify-send with title
// "DropTerm" and body "Tab <N> rang the bell". The figure draws that
// notification as a desktop card beside the window.

emit({
  name: "bell-notify",
  alt: "The DropTerm window, and beside it the bell-notify plugin's desktop notification: a card titled DropTerm reading Tab 3 rang the bell.",
  opts: {
    notif: true,
  },
});
