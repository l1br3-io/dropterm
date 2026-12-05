import { emit } from "../lib/emit.mjs";

// Truth (plugin-kit/examples/color-showcase): the candy palette, every color
// the manifest or the script paints. Strings are the script's own, verbatim:
// the swatch labels are the manifest's hexes, the name chip spells `Candy` a
// letter per ink token, the rail rows read `#hex - token`, the specimens are
// the six fixed spans, and the card is `Palette: Candy` with its three lines
// and its three buttons. Token hexes are the app's default schemes
// (theme_source.rs: GITHUB_DARK, GITHUB_LIGHT); fixed hexes hold in both.

const CANDY = {
  fills: ["#ff6b9d", "#ffd93d", "#3ddc97", "#7452f5"],
  ons: ["#1b1f24", "#1b1f24", "#1b1f24", "#ffffff"],
  inks: [
    { dark: "#D2A8FF", light: "#A475F9" }, // bright_magenta
    { dark: "#E3B341", light: "#633C01" }, // bright_yellow
    { dark: "#56D364", light: "#1A7F37" }, // bright_green
    { dark: "#56D4DD", light: "#3192AA" }, // bright_cyan
  ],
  labels: ["bright_magenta", "bright_yellow", "bright_green", "bright_cyan"],
};

const over = {
  "fill-1": CANDY.fills[0],
  "fill-2": CANDY.fills[1],
  "fill-3": CANDY.fills[2],
  "fill-4": CANDY.fills[3],
  "on-1": CANDY.ons[0],
  "on-2": CANDY.ons[1],
  "on-3": CANDY.ons[2],
  "on-4": CANDY.ons[3],
  "ink-1": CANDY.inks[0],
  "ink-2": CANDY.inks[1],
  "ink-3": CANDY.inks[2],
  "ink-4": CANDY.inks[3],
  spec: "#0969da", // the inline color specimen
  specbg: "#0969da", // the inline badge's background and its color
  specfg: "#ffffff",
  btn1: "#ff6b9d", // the card buttons: candy, ocean, sunset
  btn2: "#7cc7ff",
  btn3: "#ffd8a8",
  btnink: "#1b1f24",
};

const css = `
.fl-fill-1{fill:var(--fig-fill-1)}.fl-fill-2{fill:var(--fig-fill-2)}.fl-fill-3{fill:var(--fig-fill-3)}.fl-fill-4{fill:var(--fig-fill-4)}
.c-on-1{fill:var(--fig-on-1)}.c-on-2{fill:var(--fig-on-2)}.c-on-3{fill:var(--fig-on-3)}.c-on-4{fill:var(--fig-on-4)}
.c-ink-1{fill:var(--fig-ink-1)}.c-ink-2{fill:var(--fig-ink-2)}.c-ink-3{fill:var(--fig-ink-3)}.c-ink-4{fill:var(--fig-ink-4)}
.c-spec1{fill:var(--fig-spec)}.fl-specbg{fill:var(--fig-specbg)}.c-specfg{fill:var(--fig-specfg)}
.fl-btn1{fill:var(--fig-btn1)}.fl-btn2{fill:var(--fig-btn2)}.fl-btn3{fill:var(--fig-btn3)}.c-btnink{fill:var(--fig-btnink)}
.s-mark{stroke:var(--fig-fg)}
`;

const CORE = [["○ zsh", "c-dim"], ["⌂ ~/dropterm4", "c-fg"], ["⎇ main", "c-fg"], ["⧗ build 2:41", "c-fg"]];

const letters = [..."Candy"].map((letter, at) => [letter, `c-ink-${(at % 4) + 1}`]);

const swatches = CANDY.fills.map((fill, at) => ({
  fill: `fl-fill-${at + 1}`,
  runs: [[fill, `c-on-${at + 1}`]],
}));

const rail = ({ x0, x1, y0, text, title }) => {
  const out = [];
  out.push(title("Palette"));
  out.push(text(x0 + 14, y0 + 52, "Candy", { size: 12.5, cls: "c-fg" }));
  CANDY.fills.forEach((fill, at) => {
    const top = y0 + 64 + at * 24;
    out.push(`<rect x="${x0}" y="${top}" width="${x1 - x0}" height="24" class="fl-fill-${at + 1}"/>`);
    out.push(text(x0 + 12, top + 16, `${fill} - ${CANDY.labels[at]}`, { size: 11, cls: `c-on-${at + 1}` }));
  });
  const specimens = [
    ["Bold", { size: 12, cls: "c-fg", weight: "bold" }],
    ["Italic", { size: 12, cls: "c-fg" }],
    ["Underline", { size: 12, cls: "c-fg" }],
    ["Struck", { size: 12, cls: "c-fg" }],
    ["Inline color", { size: 12, cls: "c-spec1" }],
    ["Inline badge", { size: 11, cls: "c-specfg" }],
  ];
  const mark = (x, y, w, cls = "") =>
    `<line x1="${x}" y1="${y}" x2="${x + w}" y2="${y}" stroke-width="1" class="s-mark ${cls}"/>`;
  specimens.forEach(([label, style], at) => {
    const top = y0 + 214 + at * 24;
    const base = top + 12;
    const x = x0 + 14;
    const w = Math.round(label.length * 7.1);
    if (label === "Italic") {
      out.push(`<text x="${x}" y="${base}" font-size="12" xml:space="preserve" font-style="italic" class="ft c-fg">${label}</text>`);
    } else if (label === "Underline") {
      out.push(text(x, base, label, { size: 12, cls: "c-fg" }) + mark(x, base + 3, w));
    } else if (label === "Struck") {
      out.push(text(x, base, label, { size: 12, cls: "c-fg" }) + mark(x, base - 4, w));
    } else if (label === "Inline badge") {
      out.push(`<rect x="${x - 5}" y="${base - 12}" width="${w + 16}" height="18" rx="4" class="fl-specbg"/>`);
      out.push(text(x + 3, base + 1, label, style));
    } else {
      out.push(text(x, base, label, style));
    }
  });
  return out.join("");
};

const dialog = ({ rrect, frame, text, x0, x1, y0, y1 }) => {
  const out = [];
  out.push(rrect(x0, y0, x1 - x0, y1 - y0, 0, "fl-scrim"));
  const w = 380;
  const h = 150;
  const x = Math.round((x1 - x0 - w) / 2);
  const y = y0 + 20;
  out.push(`<g filter="url(#fig-shadow)">`);
  out.push(rrect(x, y, w, h, 8, "fl-strip"));
  out.push(`</g>`);
  out.push(frame(x + 0.5, y + 0.5, w - 1, h - 1, 8, "s-border", 1));
  out.push(text(x + 16, y + 26, "Palette: Candy", { size: 12.5, cls: "c-fg", weight: "600" }));
  out.push(text(x + 16, y + 52, "One sheet recolors every classed element.", { size: 12, cls: "c-ink-1" }));
  out.push(text(x + 16, y + 74, "The fills and their inks are measured pairs.", { size: 12, cls: "c-ink-2" }));
  out.push(text(x + 16, y + 96, "A button flips the whole window at once.", { size: 12, cls: "c-ink-3" }));
  const bw = 109;
  ["Candy", "Ocean", "Sunset"].forEach((label, at) => {
    const bx = x + 16 + at * (bw + 10);
    out.push(rrect(bx, y + 112, bw, 26, 5, `fl-btn${at + 1}`));
    out.push(text(bx + bw / 2, y + 129, label, { size: 12, cls: "c-btnink", weight: "600", anchor: "middle" }));
  });
  return out.join("");
};

emit({
  name: "color-showcase",
  alt: "The DropTerm window with the color-showcase plugin painting its candy palette everywhere: swatch chips in the band, classed tabs, the Palette rail view, and the palette card.",
  opts: {
    chips: [
      ...CORE,
      ...swatches,
      { runs: letters },
    ],
    tabs: [
      { label: "Terminal 1 ●", active: true, cls: "c-on-1" },
      { label: "Terminal 2 ●", fill: "fl-fill-2", cls: "c-on-2" },
      { label: "Terminal 3 ●", fill: "fl-fill-3", cls: "c-on-3" },
    ],
    rail,
    dialog,
    css,
    over,
  },
});
