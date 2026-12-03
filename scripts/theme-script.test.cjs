"use strict";
// The color-mode script's behavior, tested under Node's built-in
// runner (SPEC-site-shell SS5). The include's <script> body is
// evaluated in a vm context with a stubbed document and four
// localStorage doubles — stored light, stored dark, absent, and one
// that throws, the way private modes refuse storage — plus a click on
// the toggle. The real script must pass every one of these without a
// browser.
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");

const INCLUDE = path.join(__dirname, "..", "docs", "_includes", "theme-script.html");

function scriptBody() {
  const html = fs.readFileSync(INCLUDE, "utf8");
  const match = html.match(/<script>([\s\S]*?)<\/script>/);
  assert.ok(match, "theme-script.html carries a <script> body");
  return match[1];
}

// The four storage doubles, each writing its setItem calls into the
// array makeContext hands back, so tests can assert what was stored.
function storageDouble(kind, writes) {
  const values = { light: "light", dark: "dark" };
  if (kind === "throwing") {
    return {
      getItem: () => {
        throw new Error("storage refused");
      },
      setItem: () => {
        throw new Error("storage refused");
      },
    };
  }
  return {
    getItem: (key) => (key === "dropterm-theme" ? values[kind] || null : null),
    setItem: (key, value) => writes.push([key, value]),
  };
}

// A context in the shape the script may touch: documentElement with
// its class list and attributes, a theme-toggle button that records
// its aria-labels, click listeners the tests fire by hand, and the
// storage double under window.
function makeContext(kind) {
  const attributes = new Map();
  const classes = new Set();
  const root = {
    classList: {
      add: (name) => classes.add(name),
    },
    setAttribute: (name, value) => attributes.set(name, value),
    removeAttribute: (name) => attributes.delete(name),
    getAttribute: (name) => (attributes.has(name) ? attributes.get(name) : null),
  };
  const buttonLabels = [];
  const button = {
    setAttribute: (name, value) => {
      if (name === "aria-label") {
        buttonLabels.push(value);
      }
    },
  };
  const listeners = {};
  const documentStub = {
    readyState: "complete",
    documentElement: root,
    getElementById: (id) => (id === "theme-toggle" ? button : null),
    addEventListener: (type, handler) => {
      if (!listeners[type]) {
        listeners[type] = [];
      }
      listeners[type].push(handler);
    },
  };
  const storageWrites = [];
  const context = vm.createContext({
    document: documentStub,
    window: {
      localStorage: storageDouble(kind, storageWrites),
    },
  });
  return { attributes, classes, listeners, buttonLabels, storageWrites, button, context };
}

function runScript(kind) {
  const ran = makeContext(kind);
  vm.runInContext(scriptBody(), ran.context);
  return ran;
}

function clickToggle(ran) {
  assert.ok(ran.listeners.click, "the script listens for clicks on the document");
  for (const handler of ran.listeners.click) {
    handler({
      target: {
        closest: (selector) => (selector === "#theme-toggle" ? ran.button : null),
      },
    });
  }
}

test("stored light sets data-theme=light and marks html with js", () => {
  const ran = runScript("light");
  assert.strictEqual(ran.attributes.get("data-theme"), "light");
  assert.ok(ran.classes.has("js"), "html carries the js class");
  assert.deepStrictEqual(ran.storageWrites, []);
});

test("stored dark sets no data-theme attribute", () => {
  const ran = runScript("dark");
  assert.strictEqual(ran.attributes.get("data-theme"), undefined);
  assert.ok(ran.classes.has("js"));
});

test("absent storage sets no data-theme attribute", () => {
  const ran = runScript("absent");
  assert.strictEqual(ran.attributes.get("data-theme"), undefined);
  assert.ok(ran.classes.has("js"));
});

test("a localStorage that throws is survived, dark default standing", () => {
  const ran = runScript("throwing");
  assert.strictEqual(ran.attributes.get("data-theme"), undefined);
  assert.ok(ran.classes.has("js"), "the js class lands even without storage");
});

test("a click flips to light, stores it, and names the next action", () => {
  const ran = runScript("absent");
  clickToggle(ran);
  assert.strictEqual(ran.attributes.get("data-theme"), "light", "the mode flips to light");
  assert.ok(
    ran.storageWrites.some(([key, value]) => key === "dropterm-theme" && value === "light"),
    "the choice is stored under dropterm-theme"
  );
  assert.strictEqual(
    ran.buttonLabels[ran.buttonLabels.length - 1],
    "Switch to dark theme",
    "the accessible name names the next action"
  );
});

test("a second click flips back to dark and stores that", () => {
  const ran = runScript("absent");
  clickToggle(ran);
  clickToggle(ran);
  assert.strictEqual(ran.attributes.get("data-theme"), undefined, "dark removes the attribute");
  assert.ok(
    ran.storageWrites.some(([key, value]) => key === "dropterm-theme" && value === "dark"),
    "the flip back is stored too"
  );
  assert.strictEqual(
    ran.buttonLabels[ran.buttonLabels.length - 1],
    "Switch to light theme"
  );
});

test("a click that is not on the toggle does nothing", () => {
  const ran = runScript("absent");
  for (const handler of ran.listeners.click) {
    handler({ target: { closest: () => null } });
  }
  assert.strictEqual(ran.attributes.get("data-theme"), undefined);
  assert.deepStrictEqual(ran.buttonLabels, ["Switch to light theme"]);
});

test("a stored light mode names the button for the way back", () => {
  const ran = runScript("light");
  assert.strictEqual(
    ran.buttonLabels[ran.buttonLabels.length - 1],
    "Switch to dark theme",
    "loaded light, the button offers dark"
  );
});
