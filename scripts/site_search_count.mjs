#!/usr/bin/env node
// site_search_count.mjs — the search-scope count (docs-search SE1).
//
// Indexes a built site directory through Pagefind's Node API and
// prints `{"pages": N}` — how many pages the index holds for the
// directory as it stands right now. site_check.py's search-scope
// check compares that number against the pages carrying
// data-pagefind-body; an index larger than the scoped pages means the
// scope is not set and Pagefind swallowed the whole site.
//
// The version indexed with is read from the bundle's
// pagefind-entry.json — the version that built the index — so the
// Pagefind pin lives in exactly two places (the justfile variable and
// the pages.yml step) and this script can never drift from the bundle
// it is asked to count.
//
// Pagefind is ESM-only and cannot be reached through NODE_PATH, so the
// package is reached by dynamic import of its declared entry after a
// temporary install OUTSIDE the working tree: `npm install --prefix
// <cache> --ignore-scripts --no-audit --no-fund pagefind@<version>`,
// cached per version under the system temp dir (a warm install costs
// nothing and needs no network). No package.json or node_modules is
// ever created inside the repository.
//
// Usage: node scripts/site_search_count.mjs <build-dir>

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";

const build = path.resolve(process.argv[2] ?? "");
if (!process.argv[2] || !fs.existsSync(build)) {
  console.error("usage: site_search_count.mjs <build-dir>");
  process.exit(2);
}

const entry = path.join(build, "pagefind", "pagefind-entry.json");
let version;
try {
  version = JSON.parse(fs.readFileSync(entry, "utf8")).version;
} catch {
  // fallthrough — the message below names the file and the fix.
}
if (!version) {
  console.error(
    `site_search_count: ${entry} is missing or carries no version — run the index step (npx pagefind@<pin> --site <build>) first`
  );
  process.exit(1);
}

// One install per version, kept across runs so a gate run pays the
// download once per pin bump, never once per invocation.
const prefix = path.join(os.tmpdir(), "dropterm-pagefind", `pagefind-${version}`);
const entryJs = path.join(prefix, "node_modules", "pagefind", "lib", "index.js");
if (!fs.existsSync(entryJs)) {
  fs.mkdirSync(prefix, { recursive: true });
  const install = spawnSync(
    "npm",
    [
      "install",
      "--prefix",
      prefix,
      "--ignore-scripts",
      "--no-audit",
      "--no-fund",
      `pagefind@${version}`,
    ],
    { stdio: ["ignore", "ignore", "pipe"] }
  );
  if (install.status !== 0) {
    console.error(
      `site_search_count: npm install of pagefind@${version} failed:\n${install.stderr}`
    );
    process.exit(1);
  }
}

let pagefind;
try {
  pagefind = await import(pathToFileURL(entryJs).href);
} catch (err) {
  console.error(`site_search_count: cannot import pagefind@${version}: ${err}`);
  process.exit(1);
}

const created = await pagefind.createIndex();
if ((created.errors?.length ?? 0) > 0 || !created.index) {
  console.error(
    `site_search_count: createIndex failed: ${(created.errors ?? ["no index returned"]).join("; ")}`
  );
  await pagefind.close();
  process.exit(1);
}

// page_count counts what the index holds under this directory's own
// scoping (data-pagefind-body), not how many files the directory has.
const indexed = await created.index.addDirectory({ path: build });
await pagefind.close();
if ((indexed.errors?.length ?? 0) > 0) {
  console.error(`site_search_count: addDirectory failed: ${indexed.errors.join("; ")}`);
  process.exit(1);
}

console.log(JSON.stringify({ pages: indexed.page_count }));
