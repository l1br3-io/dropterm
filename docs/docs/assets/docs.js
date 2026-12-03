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

  // The contents list's nesting (DS8): h3 under the h2 before it, a
  // leading h3 promoted to the top level, everything in document
  // order. Pure — the DOM half collects, this only nests.
  function tocTree(headings) {
    var tree = [];
    var current = null;
    for (var i = 0; i < headings.length; i++) {
      var heading = headings[i];
      var entry = {
        level: heading.level,
        id: heading.id,
        text: heading.text,
        children: [],
      };
      if (heading.level <= 2 || !current) {
        tree.push(entry);
        current = entry;
      } else {
        current.children.push(entry);
      }
    }
    return tree;
  }

  var helpers = {
    languageOf: languageOf,
    copyText: copyText,
    tocTree: tocTree,
  };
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
    buildToc();
    upgradeMobileNav();
  }

  // ── the mobile navigation upgrade (DS9) ──

  // The static control is a checkbox and its label, which works with
  // no scripts. When scripts run, the label becomes a real button
  // carrying aria-expanded: it flips the same checkbox, so the
  // stylesheet's no-script rule keeps driving the sidebar; opening
  // moves focus into the sidebar, Escape closes and returns focus.
  // The behavior itself has no headless harness — it is walk
  // SITE-w1m's to prove.
  function upgradeMobileNav() {
    var checkbox = document.getElementById("nav-toggle");
    var label = document.querySelector('label[for="nav-toggle"]');
    if (!checkbox || !label) {
      return;
    }
    var button = document.createElement("button");
    button.type = "button";
    button.className = "nav-button";
    button.textContent = label.textContent;
    button.setAttribute("aria-label", "Toggle navigation");
    button.setAttribute("aria-expanded", checkbox.checked ? "true" : "false");
    button.addEventListener("click", function () {
      checkbox.checked = !checkbox.checked;
      button.setAttribute("aria-expanded", checkbox.checked ? "true" : "false");
      if (checkbox.checked) {
        var sidebar = document.querySelector(".sidebar");
        var first = sidebar && sidebar.querySelector("a");
        if (first) {
          first.focus();
        }
      }
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && checkbox.checked) {
        checkbox.checked = false;
        button.setAttribute("aria-expanded", "false");
        button.focus();
      }
    });
    checkbox.insertAdjacentElement("afterend", button);
    label.parentNode.removeChild(label);
  }

  // ── the contents list (DS8) ──

  var TOC_WIDE = "(min-width: 1200px)";

  function tocHeadings() {
    var article = document.querySelector("article");
    if (!article) {
      return [];
    }
    var heads = article.querySelectorAll("h2[id], h3[id]");
    var out = [];
    for (var i = 0; i < heads.length; i++) {
      out.push({
        level: heads[i].tagName === "H3" ? 3 : 2,
        id: heads[i].id,
        text: heads[i].textContent,
      });
    }
    return out;
  }

  function tocLink(entry) {
    var link = document.createElement("a");
    link.href = "#" + entry.id;
    link.textContent = entry.text;
    return link;
  }

  function tocList(tree) {
    var list = document.createElement("ul");
    for (var i = 0; i < tree.length; i++) {
      var item = document.createElement("li");
      item.appendChild(tocLink(tree[i]));
      if (tree[i].children.length) {
        item.appendChild(tocList(tree[i].children));
      }
      list.appendChild(item);
    }
    return list;
  }

  // The current section, while scrolling: the heading crossing the
  // band just under the navbar lights its link. Without observers,
  // the list still works — it just never lights.
  function watchSections(container, headings) {
    if (typeof IntersectionObserver === "undefined") {
      return;
    }
    var byId = {};
    var links = container.querySelectorAll("a[href^='#']");
    for (var i = 0; i < links.length; i++) {
      byId[links[i].hash.slice(1)] = links[i];
    }
    var observer = new IntersectionObserver(
      function (entries) {
        for (var j = 0; j < entries.length; j++) {
          if (!entries[j].isIntersecting) {
            continue;
          }
          var id = entries[j].target.id;
          for (var k = 0; k < links.length; k++) {
            links[k].removeAttribute("aria-current");
          }
          if (byId[id]) {
            byId[id].setAttribute("aria-current", "true");
          }
        }
      },
      { rootMargin: "-15% 0px -75% 0px" },
    );
    for (var n = 0; n < headings.length; n++) {
      var target = document.getElementById(headings[n].id);
      if (target) {
        observer.observe(target);
      }
    }
  }

  function buildToc() {
    var container = document.querySelector(".docs-toc");
    if (!container) {
      return;
    }
    container.textContent = "";
    var headings = tocHeadings();
    // Under three headings there is nothing worth a list.
    if (headings.length < 3) {
      return;
    }
    var tree = tocTree(headings);
    var wide = window.matchMedia(TOC_WIDE).matches;
    var box;
    if (wide) {
      box = container;
    } else {
      // A disclosure above the article; without scripts the page
      // never carries one.
      box = document.createElement("details");
      box.className = "docs-toc-box";
      var summary = document.createElement("summary");
      summary.textContent = "On this page";
      box.appendChild(summary);
    }
    box.appendChild(tocList(tree));
    container.appendChild(box);
    watchSections(container, headings);
    if (!wide && typeof window.matchMedia === "function") {
      var query = window.matchMedia(TOC_WIDE);
      var onChange = function () {
        if (query.matches) {
          buildToc();
          if (query.removeEventListener) {
            query.removeEventListener("change", onChange);
          } else if (query.removeListener) {
            query.removeListener(onChange);
          }
        }
      };
      if (query.addEventListener) {
        query.addEventListener("change", onChange);
      } else if (query.addListener) {
        query.addListener(onChange);
      }
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", main);
  } else {
    main();
  }
})();
