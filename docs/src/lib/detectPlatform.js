// The download page's platform detection (DD-9, from SPEC-download
// DL5): recognise the visitor's operating system and architecture
// from the user agent. Pure and synchronous, so the page's effect can
// call it and Node's test runner can require it directly. Only a
// Linux reading can match a tarball this page offers; anything else
// gets nulls and the page stays as it renders.
"use strict";

function detectPlatform(userAgent, userAgentData) {
  var ua = typeof userAgent === "string" ? userAgent : "";
  var data = userAgentData || null;
  var platform =
    data && typeof data.platform === "string" ? data.platform : "";
  var os = null;
  if (/windows/i.test(platform) || /windows/i.test(ua)) {
    os = "Windows";
  } else if (/(mac os x|macos)/i.test(platform) || /mac os x/i.test(ua)) {
    os = "macOS";
  } else if (/^\s*linux\s*$/i.test(platform) || /\blinux\b/i.test(ua)) {
    os = "Linux";
  }
  // The architecture tokens ride the user-agent string, and only a
  // Linux reading can match a tarball this page offers.
  var arch = null;
  if (os === "Linux") {
    if (/(x86_64|amd64|x86-64)/i.test(ua)) {
      arch = "x86_64";
    } else if (/(aarch64|arm64)/i.test(ua)) {
      arch = "aarch64";
    }
  }
  return { os: os, arch: arch };
}

module.exports = { detectPlatform };
