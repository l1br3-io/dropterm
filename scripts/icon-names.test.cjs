/* The vendored icons resolve by name (DD7 of
   tasks/docs-docusaurus.md): every icon name the site's data and its
   Jekyll templates use must resolve in docs/src/components/Icon.js,
   and the licence must travel beside the copies. node:test,
   CommonJS, standard library only. */

const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.join(__dirname, "..");
const ICONS_PATH = path.join(ROOT, "docs", "src", "components", "Icon.js");

const { ICONS } = require(ICONS_PATH);

// Every name the docs home's data names, plus every name the React
// pages and components request through the icons module.
function usedNames() {
  const nav = JSON.parse(
    fs.readFileSync(path.join(ROOT, "docs", "_data", "docs_nav.json"), "utf8")
  );
  const names = nav.home_cards.map((card) => card.icon);
  const sources = ["docs/src/pages", "docs/src/components"];
  for (const dir of sources) {
    for (const entry of fs.readdirSync(path.join(ROOT, dir), {
      recursive: true,
    })) {
      if (!entry.endsWith(".js")) continue;
      const text = fs.readFileSync(path.join(ROOT, dir, entry), "utf8");
      for (const match of text.matchAll(/ICONS\["([a-z-]+)"\]/g)) {
        names.push(match[1]);
      }
    }
  }
  return names.sort();
}

test("every icon name the site uses resolves in Icon.js", () => {
  const problems = usedNames().filter((name) => !(name in ICONS));
  assert.deepStrictEqual(problems, []);
});

test("every icon renders currentColor and is aria-hidden", () => {
  for (const [name, markup] of Object.entries(ICONS)) {
    assert.match(markup, /stroke="currentColor"/, `${name} keeps currentColor`);
    assert.match(markup, /aria-hidden="true"/, `${name} is aria-hidden`);
  }
});

test("the icons' licence travels beside Icon.js", () => {
  const licence = path.join(ROOT, "docs", "src", "components", "icon-LICENSE.txt");
  assert.ok(fs.existsSync(licence), `${licence} is present`);
});
