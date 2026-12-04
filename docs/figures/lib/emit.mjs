// Shared emit for a figure build: builds the SVG for the current theme and
// writes the three artifacts (example README svg, site asset svg, verification
// page). Invoked once per theme via --light. No 3D geometry, so the audit
// hook is gone; verification is the captured PNG, read by a human.

import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createFigure } from "./terminal.mjs";

const LIB = dirname(fileURLToPath(import.meta.url));
const ROOT = join(LIB, "..", "..", "..");

export function emit({ name, opts = {}, alt, example = true }) {
  const theme = process.argv.includes("--light") ? "light" : "dark";
  const svg = createFigure({ theme, label: alt, ...opts });
  const suffix = theme === "light" ? "-light" : "";

  // The example-dir copy is for the README's dark/light picture. A
  // figure whose subject is not an example (the shipped core-chips
  // band) has no dir to write into - creating one would stand up a
  // manifest-less dir the gallery's pins read as a broken example.
  if (example) {
    const dir = join(ROOT, "plugin-kit", "examples", name);
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, `figure${suffix}.svg`), svg);
  }
  const assets = join(ROOT, "docs", "static", "docs", "assets", "figures");
  mkdirSync(assets, { recursive: true });
  writeFileSync(join(assets, `${name}${suffix}.svg`), svg);

  const page = `<!doctype html>\n<html><body style="margin:0;background:${theme === "dark" ? "#0a0a0b" : "#ffffff"}"><div style="width:${opts._pageW || 760}px;margin:40px auto">${svg}</div></body></html>`;
  mkdirSync(join(ROOT, "docs", "figures", "shots"), { recursive: true });
  writeFileSync(join(ROOT, "docs", "figures", "shots", `${name}${suffix}.html`), page);
  console.log(`wrote figure${suffix}.svg, ${name}${suffix}.svg, shots/${name}${suffix}.html`);
}
