/* docs.js — the docs pages' one script (SPEC-docs-shell DS7+). One
   classic, deferred file, an IIFE in strict mode, ES2017 at most, no
   dependency. Its features are each optional and each inert when the
   markup they enhance is absent; nothing here hides, moves, or builds
   content a reader needs — with scripts off every page still reads
   and every link still works (works-without-js holds).

   DS7 brings the copy buttons and the language labels; DS8 adds the
   contents list, DS9 the mobile navigation upgrade. The logic that
   turns values into answers — languageOf, copyText — stays free of
   DOM access and is exported through module.exports, which the Node
   tests require and a browser never sees. */
(function () {
  "use strict";

  // The language a Rouge wrapper announces: its language-<lang>
  // class, or null when the wrapper names none.
  function languageOf(classNames) {
    for (var i = 0; i < classNames.length; i++) {
      var match = /^language-(.+)$/.exec(classNames[i]);
      if (match) {
        return match[1];
      }
    }
    return null;
  }

  // The text a copy button must put on the clipboard: the block's
  // own, exactly — no prompt, no label, nothing added or stripped.
  function copyText(pre) {
    return pre.textContent;
  }

  var helpers = { languageOf: languageOf, copyText: copyText };
  if (typeof module !== "undefined" && module.exports) {
    module.exports = helpers;
    return;
  }

  // Only block wrappers carry the classes; kramdown stamps them on
  // inline <code> too, so the selector stays on the element name.
  var WRAPPER_SELECTOR = "div.highlighter-rouge";

  var live = null;

  // One hidden region per page announces the copy's outcome.
  function announcer() {
    if (!live) {
      live = document.createElement("div");
      live.className = "visually-hidden";
      live.setAttribute("aria-live", "polite");
      document.body.appendChild(live);
    }
    return live;
  }

  function announce(message) {
    var region = announcer();
    // Empty first: a second click re-announces even when the text
    // did not change.
    region.textContent = "";
    window.setTimeout(function () {
      region.textContent = message;
    }, 20);
  }

  function copyButtonClick(pre) {
    var text = copyText(pre);
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(
        function () {
          announce("Copied");
        },
        function () {
          announce("Copy failed");
        },
      );
    } else {
      announce("Copy failed");
    }
  }

  function decorate(wrapper) {
    var pre = wrapper.querySelector("pre");
    if (!pre || wrapper.querySelector(".highlight-copy")) {
      return;
    }
    var language = languageOf([].slice.call(wrapper.classList));
    if (language) {
      wrapper.setAttribute("data-lang", language);
    }
    var button = document.createElement("button");
    button.type = "button";
    button.className = "highlight-copy";
    button.setAttribute("aria-label", "Copy code to the clipboard");
    button.addEventListener("click", function () {
      copyButtonClick(pre);
    });
    wrapper.appendChild(button);
  }

  function main() {
    var wrappers = document.querySelectorAll(WRAPPER_SELECTOR);
    for (var i = 0; i < wrappers.length; i++) {
      decorate(wrappers[i]);
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", main);
  } else {
    main();
  }
})();
