"use strict";

// The pure helpers of docs/docs/assets/docs.js (DS7), under Node's
// built-in runner: no DOM, no framework, no install. Requiring the
// script runs its browser half nowhere — the IIFE returns its helpers
// through module.exports and touches the document only when one
// exists, so a browser sees nothing and these tests reach the same
// functions the page runs.
const test = require("node:test");
const assert = require("node:assert");

const docs = require("../docs/docs/assets/docs.js");

test("languageOf reads the language- class", () => {
  assert.strictEqual(
    docs.languageOf(["language-sh", "highlighter-rouge"]),
    "sh",
  );
});

test("languageOf reads lua", () => {
  assert.strictEqual(docs.languageOf(["highlight", "language-lua"]), "lua");
});

test("languageOf reads plaintext", () => {
  assert.strictEqual(docs.languageOf(["language-plaintext"]), "plaintext");
});

test("languageOf finds no language without a language- class", () => {
  assert.strictEqual(docs.languageOf(["highlight", "highlighter-rouge"]), null);
  assert.strictEqual(docs.languageOf([]), null);
});

test("languageOf does not match a class that merely contains the word", () => {
  assert.strictEqual(docs.languageOf(["languageish"]), null);
});

test("copyText returns the block's text exactly, newlines intact", () => {
  const pre = { textContent: "curl -LO dropterm.tar.gz\ntar -xzf dropterm.tar.gz\n" };
  assert.strictEqual(docs.copyText(pre), pre.textContent);
});

test("copyText adds nothing and strips nothing", () => {
  const pre = { textContent: "  indented\n\nblank line kept\n" };
  assert.strictEqual(docs.copyText(pre), "  indented\n\nblank line kept\n");
});

// ── tocTree (DS8): the contents list's nesting ──

test("tocTree nests a flat h2 list as siblings", () => {
  const tree = docs.tocTree([
    { level: 2, id: "one", text: "One" },
    { level: 2, id: "two", text: "Two" },
  ]);
  assert.deepStrictEqual(
    tree.map((h) => [h.level, h.id, h.text, h.children.length]),
    [
      [2, "one", "One", 0],
      [2, "two", "Two", 0],
    ],
  );
});

test("tocTree nests h3 under the h2 before it", () => {
  const tree = docs.tocTree([
    { level: 2, id: "one", text: "One" },
    { level: 3, id: "sub", text: "Sub" },
    { level: 3, id: "sub2", text: "Sub two" },
    { level: 2, id: "two", text: "Two" },
  ]);
  assert.strictEqual(tree.length, 2);
  assert.deepStrictEqual(
    tree[0].children.map((h) => h.id),
    ["sub", "sub2"],
  );
  assert.deepStrictEqual(tree[1].children, []);
});

test("tocTree returns nothing for no headings", () => {
  assert.deepStrictEqual(docs.tocTree([]), []);
});

test("tocTree promotes an h3 that arrives before any h2", () => {
  const tree = docs.tocTree([
    { level: 3, id: "orphan", text: "Orphan" },
    { level: 2, id: "one", text: "One" },
  ]);
  assert.strictEqual(tree.length, 2);
  assert.strictEqual(tree[0].id, "orphan");
  assert.deepStrictEqual(tree[0].children, []);
});

test("tocTree keeps two siblings of the same level in order", () => {
  const tree = docs.tocTree([
    { level: 2, id: "a", text: "A" },
    { level: 3, id: "a1", text: "A1" },
    { level: 2, id: "b", text: "B" },
    { level: 3, id: "b1", text: "B1" },
  ]);
  assert.deepStrictEqual(
    tree.map((h) => h.id),
    ["a", "b"],
  );
  assert.deepStrictEqual(
    tree.map((h) => h.children[0].id),
    ["a1", "b1"],
  );
});
