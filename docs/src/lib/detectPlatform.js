// The download page's platform logic (DD-9, from SPEC-download DL5):
// recognise the visitor's operating system and architecture from the
// user agent, and say which of the page's buttons that reading puts
// first. Pure and synchronous, so the page's effect can call it and
// Node's test runner can require it directly. The architecture is
// read for Linux only, the one system with a tarball per
// architecture; a reading that matches no button gets nulls and the
// page stays as it renders.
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
  // Linux reading can match a tarball this page offers; macOS and
  // Windows each come in one build, matched on the operating system.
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

// The button a reading puts first, named by the data-arch value the
// page's buttons carry: the Linux tarball of the visitor's
// architecture, the one macOS build on a Mac, the one Windows build
// on a PC. Null when the reading matches no button.
function emphasizedButton(platform) {
  var reading = platform || {};
  if (reading.os === "Linux" && reading.arch) {
    return reading.arch;
  }
  if (reading.os === "macOS") {
    return "macos";
  }
  if (reading.os === "Windows") {
    return "windows";
  }
  return null;
}

module.exports = { detectPlatform, emphasizedButton };
