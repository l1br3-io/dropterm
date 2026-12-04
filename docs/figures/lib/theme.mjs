// Per-figure accent tokens. Terminal colors are the app's own default scheme
// (GitHub Dark / GitHub Light, dropterm/src/core/theme_source.rs); chrome tints
// come from the docs site's tokens. Every value has a dark and a light form,
// keyed on the `data-theme` attribute figureSvg writes on the svg root.
//
// `over` lets a figure add or replace a token: a string holds in both themes
// (a fixed hex the plugin itself paints), `{ dark, light }` is per theme.

export const SCHEME = {
  dark: {
    fg: "#e6edf3",
    border: "#27272a",
    bg: "#0d1117",
    strip: "#161b22",
    band: "#0d0d0f",
    chip: "#1b1f24",
    dim: "#6e7681",
    acc: "#2f81f7",
    onAcc: "#0d1117",
    red: "#ff7b72",
    green: "#3fb950",
    yellow: "#e3b341",
    scrim: "rgba(0, 0, 0, 0.42)",
    card: "#f4f4f5",
    cardT: "#18181b",
  },
  light: {
    fg: "#1f2328",
    border: "#e4e4e7",
    bg: "#ffffff",
    strip: "#f4f4f5",
    band: "#f4f4f5",
    chip: "#e4e4e7",
    dim: "#52525b",
    acc: "#0969da",
    onAcc: "#ffffff",
    red: "#cf222e",
    green: "#116329",
    yellow: "#633c01",
    scrim: "rgba(0, 0, 0, 0.22)",
    card: "#18181b",
    cardT: "#f4f4f5",
  },
};

export const FIG_CLASSES = `.ft{font-family:var(--anatomy-mono);letter-spacing:0}
.c-fg{fill:var(--fig-fg)}.c-dim{fill:var(--fig-dim)}.c-acc{fill:var(--fig-acc)}.c-onacc{fill:var(--fig-onacc)}.c-red{fill:var(--fig-red)}.c-green{fill:var(--fig-green)}.c-yellow{fill:var(--fig-yellow)}.c-cardt{fill:var(--fig-cardt)}.c-rt{fill:var(--fig-rt)}
.fl-bg{fill:var(--fig-bg)}.fl-strip{fill:var(--fig-strip)}.fl-band{fill:var(--fig-band)}.fl-chip{fill:var(--fig-chip)}.fl-acc{fill:var(--fig-acc)}.fl-dim{fill:var(--fig-dim)}.fl-scrim{fill:var(--fig-scrim)}.fl-card{fill:var(--fig-card)}.fl-rbg{fill:var(--fig-rbg)}.fl-fg{fill:var(--fig-fg)}.fl-red{fill:var(--fig-red)}.fl-green{fill:var(--fig-green)}.fl-yellow{fill:var(--fig-yellow)}.fl-border{fill:var(--fig-border)}
.s-acc{stroke:var(--fig-acc)}.s-dim{stroke:var(--fig-dim)}.s-rt{stroke:var(--fig-rt)}.s-onacc{stroke:var(--fig-onacc)}.s-cardt{stroke:var(--fig-cardt)}.s-border{stroke:var(--fig-border)}`;

export function figStyle(theme, over = {}) {
  const value = (name, theme) =>
    over[name] === undefined ? SCHEME[theme][name] : typeof over[name] === "object" ? over[name][theme] : over[name];
  const names = Object.keys({ ...SCHEME.dark, ...over });
  const decls = names.map((name) => `--fig-${name.toLowerCase()}:${value(name, theme)};`).join("");
  return `<style>.iso[data-theme="${theme}"]{${decls}}${FIG_CLASSES}</style>`;
}
