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
