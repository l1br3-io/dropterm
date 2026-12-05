---
title: Links
sidebar_label: Links
hide_title: true
description: "Hover a link to see where it really points; opening comes later."
redirect_from:
  - /links/
---

# Links

Text in the terminal becomes something you can act on. Two kinds of link exist today: one the program itself marked with OSC 8 - a hyperlink escape sequence, so the label may read `click me` while the address underneath is anything - and one a spotting rule guessed: a web address printed as plain text, recognized by its shape. Tagged wins where both sit on the same cells; the program said what the link is, and the rule only guesses.

## Hovering a link

Hover a link and three things happen, all of them reversible by moving away:

- The link **underlines while the pointer is on it** - the whole link, across every row it wraps onto, and only while hovered. Move off and the underline is gone; scroll while hovered and the underline follows the text or disappears, never sticking to the row the link used to sit on.
- The pointer becomes a **pointing hand** over the link and the text cursor again over plain text. Nothing changes while the pointer is outside the pane.
- A **tooltip shows the address the link really points to** - the tagged address, never the label dressed up as one. It appears at once, beside the pointer, under the link's own row, and stays where the link was entered until you move to a different link.

Nothing is opened yet. Hovering is read-only: no mouse reporting reaches the program, no click opens anything, and a hover never changes what the terminal sends.
