"use strict";
// The download page's platform script (SPEC-download.md, task DL5),
// retargeted at DD9 of tasks/docs-docusaurus.md: the pure part now
// lives in docs/src/lib/detectPlatform.js, and the test requires it
// directly — no vm, no page to extract from. The DOM half is the
// walk's (SITE-w1g): it reorders and labels, hides nothing, creates
// no link, and download-hides-nothing holds the page's markup to
// that.
const assert = require("node:assert");
const path = require("node:path");
const test = require("node:test");

const { detectPlatform } = require(
  path.join(__dirname, "..", "docs", "src", "lib", "detectPlatform.js"),
);

test("a current Linux x86_64 desktop agent gets Linux x86_64", () => {
  const ua =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
  assert.deepStrictEqual(detectPlatform(ua, null), {
    os: "Linux",
    arch: "x86_64",
  });
  assert.deepStrictEqual(detectPlatform(ua, { platform: "Linux" }), {
    os: "Linux",
    arch: "x86_64",
  });
});

test("an ARM Linux agent gets Linux aarch64", () => {
  const ua =
    "Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
  assert.deepStrictEqual(detectPlatform(ua, null), {
    os: "Linux",
    arch: "aarch64",
  });
});

test("macOS agents get macOS with a null architecture", () => {
  const ua =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
  assert.deepStrictEqual(detectPlatform(ua, null), {
    os: "macOS",
    arch: null,
  });
  assert.deepStrictEqual(
    detectPlatform("Mozilla/5.0 (Macintosh) AppleWebKit/605.1.15", {
      platform: "macOS",
    }),
    { os: "macOS", arch: null },
  );
});

test("Windows agents get Windows with a null architecture", () => {
  const ua =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
  assert.deepStrictEqual(detectPlatform(ua, null), {
    os: "Windows",
    arch: null,
  });
  assert.deepStrictEqual(detectPlatform(ua, { platform: "Windows" }), {
    os: "Windows",
    arch: null,
  });
});

test("an empty agent string gets nulls", () => {
  assert.deepStrictEqual(detectPlatform("", null), { os: null, arch: null });
});
