// A flat DropTerm window: tab strip, pane, chips band, right rail — drawn 2D.
// One figure per plugin; the plugin's own surface is the lit accent, wearing
// the plugin's own colors at the app's default scheme. Every visible string
// is verbatim from the plugin sources (see PLAN.md).

import { FIG_CLASSES, figStyle } from "./theme.mjs";

const MARGIN = 20;
const WIN_W = 720;
const WIN_H = 440;
const WIN_R = 10;
const STRIP_H = 32;
const BAND_H = 30;
const DOCK_H = 26;
const RAIL_W = 200;
const NOTIF_W = 200;
const NOTIF_H = 84;

const MONO = `ui-monospace,"SF Mono",Menlo,Consolas,"Liberation Mono",monospace`;
const esc = (str) =>
  String(str).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const adv = (size) => size * 0.6;

const rrect = (x, y, w, h, r, cls, extra = "") =>
  `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" class="${cls}" ${extra}/>`;
const frame = (x, y, w, h, r, cls, sw = 1) =>
  `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="none" stroke-width="${sw}" class="${cls}"/>`;
const text = (x, y, str, { size = 13, cls = "c-fg", weight, anchor = "start" } = {}) =>
  `<text x="${x}" y="${y}" font-size="${size}" text-anchor="${anchor}" xml:space="preserve"${weight ? ` font-weight="${weight}"` : ""} class="ft ${cls}">${esc(str)}</text>`;
// A printed close or plus glyph: both ends are meant to stop.
const cross = (cx, cy, s, cls) =>
  `<path class="iso-line ${cls}" stroke-width="1.3" fill="none" d="M${cx - s} ${cy - s}L${cx + s} ${cy + s}M${cx - s} ${cy + s}L${cx + s} ${cy - s}" data-free=""/>`;
const badge = (x, y, str, cls) => {
  const w = Math.round(str.length * adv(9.5) + 8);
  return rrect(x, y, w, 16, 4, "fl-chip") + text(x + 4, y + 11.5, str, { size: 9.5, cls });
};
const plus = (cx, cy, s, cls) =>
  `<path class="iso-line ${cls}" stroke-width="1.3" fill="none" d="M${cx - s} ${cy}L${cx + s} ${cy}M${cx} ${cy - s}L${cx} ${cy + s}" data-free=""/>`;

function defaultTabs() {
  return [
    { label: "Terminal 1", active: true },
    { label: "Terminal 2" },
  ];
}
function defaultChips() {
  return [["○ zsh", "c-dim"], ["⌂ ~/dropterm4", "c-fg"], ["⎇ main", "c-fg"], ["⧗ build 2:41", "c-fg"], ["◷ 12:34", "c-fg"]];
}
function defaultPane() {
  return {
    lines: [
      [["$ just check", "c-fg"]],
      [["ok", "c-green"], ["  fmt · clippy · test · docs-check", "c-dim"]],
    ],
    prompt: true,
    ghost: "just check",
  };
}

// The notification card's width fits its body line; the canvas widens to fit.
const notifWOf = (notif) =>
  notif === true || !notif ? NOTIF_W : Math.max(NOTIF_W, Math.round(notif.body.length * adv(12.5) + 28));
const canvasW = (opts) => (opts.notif ? MARGIN + WIN_W + 24 + notifWOf(opts.notif) + MARGIN : MARGIN + WIN_W + MARGIN);

// Tab strip across the top. Tabs read Terminal N; tab-rows fills the remote
// tab with its buttons, class and colors.
function tabStrip(opts, y) {
  const out = [rrect(0, y, WIN_W, STRIP_H, 0, "fl-strip")];
  const tabs = opts.tabs || defaultTabs();
  let x = 10;
  for (const tab of tabs) {
    const labelW = tab.label.length * adv(11.5);
    const chipW = tab.chips ? tab.chips.length * 22 + 4 : 0;
    const badgeW = tab.badge ? Math.round(tab.badge.length * adv(9.5) + 12) : 0;
    const w = Math.round(labelW + chipW + badgeW + 40);
    const ty = y + (STRIP_H - 24) / 2;
    if (tab.active && !tab.accentText) {
      out.push(rrect(x, ty, w, 24, 6, "fl-acc"));
      out.push(text(x + 10, ty + 16, tab.label, { size: 11.5, cls: tab.cls || "c-onacc" }));
      const bx = x + w - 14 - (tab.badge ? badgeW : 0) - 2;
      if (tab.badge) out.push(badge(bx + 2, ty + 4, tab.badge, "c-onacc"));
      out.push(cross(x + w - 14, ty + 12, 3.2, "s-onacc"));
    } else {
      out.push(rrect(x, ty, w, 24, 6, tab.fill || (tab.remote ? "fl-rbg" : "fl-chip")));
      const tc = tab.cls || (tab.remote ? "c-rt" : tab.active ? "c-acc" : "c-dim");
      const mc = tab.remote ? "s-rt" : "s-dim";
      let cx = x + 10;
      if (tab.chips) {
        for (const chip of tab.chips) {
          out.push(frame(cx, ty + 5, 18, 14, 4, mc, 0.9));
          out.push(text(cx + 9, ty + 15.5, chip, { size: 10.5, cls: tc, anchor: "middle" }));
          cx += 22;
        }
      }
      out.push(text(cx, ty + 16, tab.label, { size: 11.5, cls: tc, weight: tab.active && tab.accentText ? "600" : undefined }));
      const bx = x + w - 14 - (tab.badge ? tab.badge.length * adv(9.5) + 12 : 0);
      if (tab.badge) out.push(badge(bx + 2, ty + 4, tab.badge, tc));
      out.push(cross(x + w - 14, ty + 12, 3.2, mc));
    }
    x += w + 8;
  }
  out.push(plus(x + 14, y + STRIP_H / 2, 4, "s-dim"));
  return out.join("");
}

function chipRow(chips, x0, y, xEnd, out) {
  let x = x0;
  const h = 22;
  const py = y + (BAND_H - h) / 2;
  for (const chip of chips) {
    const runs = Array.isArray(chip) ? [[chip[0], chip[1]]] : chip.runs;
    const label = runs.map(([str]) => str).join("");
    const w = Math.round(label.length * adv(11) + 18);
    if (x + w > xEnd - 12) break;
    out.push(rrect(x, py, w, h, 6, (Array.isArray(chip) ? null : chip.fill) || "fl-chip"));
    let cx = x + 9;
    for (const [str, cls] of runs) {
      out.push(text(cx, py + 15, str, { size: 11, cls }));
      cx += str.length * adv(11);
    }
    x += w + 8;
  }
}

// The chips band at the bottom edge, with the plugin's dock strip below it
// when a band is declared (bottom-band).
function chipsBand(opts, bandY) {
  const out = [rrect(0, bandY, WIN_W, BAND_H, 0, "fl-band")];
  chipRow(opts.chips || defaultChips(), 10, bandY, WIN_W, out);
  if (opts.dock) {
    const dockY = bandY + BAND_H;
    out.push(rrect(0, dockY, WIN_W, DOCK_H, 0, "fl-band"));
    const w = Math.round(opts.dock.text.length * adv(11) + 18);
    out.push(rrect(10, dockY + 3, w, 20, 6, "fl-chip"));
    out.push(text(19, dockY + 17, opts.dock.text, { size: 11, cls: opts.dock.cls }));
  }
  return out.join("");
}

// The pane: history stacking upward toward the prompt (oldest highest, newest
// just above it), prompt with block cursor, the app's ghost suggestion.
function paneContent(pane, paneY, paneBottom) {
  const out = [rrect(0, paneY, WIN_W, paneBottom - paneY, 0, "fl-bg")];
  const n = pane.lines.length;
  const promptBase = paneBottom - 26;
  // A link hit draws underlined on the grid (the draw hooks in
  // engine/links.rs): a part may carry { u: true } for that line.
  const UNDER_OF = { "c-fg": "fl-fg", "c-dim": "fl-dim", "c-acc": "fl-acc", "c-red": "fl-red" };
  pane.lines.forEach((parts, index) => {
    const y = (pane.prompt ? promptBase - 24 : paneBottom - 20) - (n - 1 - index) * 20;
    let x = 16;
    for (const [str, cls, o] of parts) {
      out.push(text(x, y, str, { size: 13, cls }));
      if (o && o.u)
        out.push(`<rect x="${x}" y="${y + 3.5}" width="${str.length * adv(13)}" height="1" class="${UNDER_OF[cls] || "fl-fg"}"/>`);
      x += str.length * adv(13);
    }
  });
  if (pane.prompt) {
    const cursorX = 16 + 2 * adv(13) + (pane.typed ? pane.typed.length * adv(13) : 0);
    out.push(text(16, promptBase, "$", { size: 13, cls: "c-green" }));
    if (pane.typed) out.push(text(16 + 2 * adv(13), promptBase, pane.typed, { size: 13, cls: "c-fg" }));
    out.push(rrect(cursorX, promptBase - 12, 7.8, 15, 1.5, "fl-fg"));
    if (pane.ghost) out.push(text(cursorX + 11, promptBase, pane.ghost, { size: 13, cls: "c-dim" }));
  }
  return out.join("");
}

// The right rail with the plugin's section (tasks-panel). The hook receives
// a painter bound to the rail's rect.
function railContent(opts, railX, railW, paneY, paneBottom) {
  if (!opts.rail) return "";
  const out = [
    rrect(railX, paneY, railW, paneBottom - paneY, 0, "fl-strip"),
    rrect(railX, paneY, 1, paneBottom - paneY, 0, "fl-border"),
    opts.rail({
      x0: railX, x1: railX + railW, y0: paneY, y1: paneBottom, rrect, frame, text,
      title: (str) => text(railX + 14, paneY + 28, str, { size: 12.5, cls: "c-fg", weight: "600" }),
    }),
  ];
  return out.join("");
}

// The desktop notification (bell-notify, job-exit): a card beside the
// window, away from the terminal.
function notification(x, y, notif) {
  const title = notif.title;
  const body = notif.body;
  const w = notifWOf(notif);
  const out = [];
  out.push(`<g filter="url(#fig-shadow)">`);
  out.push(rrect(x, y, w, NOTIF_H, 10, "fl-card"));
  out.push(`</g>`);
  out.push(text(x + 14, y + 28, title, { size: 12.5, cls: "c-cardt", weight: "600" }));
  out.push(cross(x + w - 16, y + 22, 3, "s-cardt"));
  out.push(text(x + 14, y + 52, body, { size: 12.5, cls: "c-cardt" }));
  return out.join("");
}

// The whole figure: one flat DropTerm window.
export function createFigure(opts = {}) {
  const theme = opts.theme || "dark";
  const W = canvasW(opts);
  const H = MARGIN + WIN_H + MARGIN;
  const rail = opts.rail ? RAIL_W : 0;
  const dockH = opts.dock ? DOCK_H : 0;
  const paneY = MARGIN + STRIP_H;
  const bandY = MARGIN + WIN_H - BAND_H - dockH;
  const paneBottom = bandY;

  const out = [];
  out.push(`<defs><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs>`);
  out.push(`<g clip-path="url(#fig-win)">`);
  out.push(rrect(0, MARGIN, WIN_W, WIN_H, WIN_R, "fl-strip"));
  out.push(tabStrip(opts, MARGIN));
  out.push(paneContent(opts.pane || defaultPane(), paneY, paneBottom));
  out.push(railContent(opts, WIN_W - rail, rail, paneY, paneBottom));
  out.push(chipsBand(opts, bandY));
  if (opts.dialog) out.push(opts.dialog({ rrect, frame, text, cross, x0: 0, x1: WIN_W - rail, y0: paneY, y1: paneBottom }));
  out.push(`</g>`);
  out.push(frame(0.5, MARGIN + 0.5, WIN_W - 1, WIN_H - 1, WIN_R, "s-border", 1));
  if (opts.notif) out.push(notification(MARGIN + WIN_W + 24, MARGIN + 40, opts.notif === true ? { title: "DropTerm", body: "Tab 3 rang the bell" } : opts.notif));

  const css = `.iso{--anatomy-mono:${MONO}}text{font-family:${MONO}}${FIG_CLASSES}${figStyle(theme, opts.over)}${opts.css || ""}`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" role="img" class="iso" data-theme="${theme}"><style>${css}</style><defs><clipPath id="fig-win"><rect x="0" y="${MARGIN}" width="${WIN_W}" height="${WIN_H}" rx="${WIN_R}"/></clipPath><filter id="fig-shadow" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="7" stdDeviation="10" flood-opacity="0.38"/></filter></defs>${out.join("")}</svg>`;
}

// Shared truth for captions: the core chips and the default tabs.
export const CHROME_FACTS = {
  chips: defaultChips(),
  tabs: defaultTabs(),
};
