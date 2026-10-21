"use strict";
/* docsify plugin: certainty tags ([obs] [inf] [?] [ctx] [ctx?] [run] [cad]) rendered as badges. */
(() => {
  const TAGS = {
    "obs": ["obs", "Observed: measured, ideally by a check in specs/checks/"],
    "inf": ["inf", "Inferred from names and structures, not measured"],
    "?": ["unk", "Unknown"],
    "ctx": ["ctx", "Period context: general historical knowledge, never measured here"],
    "ctx?": ["ctx", "Period context, uncertain"],
    "run": ["run", "Observed by running the original game"],
    "cad": ["run", "Measured over a cadence trace"],
  };
  const RE = /\[(obs|inf|\?|ctx\?|ctx|run|cad)\]/g, HAS = /\[(obs|inf|\?|ctx\?|ctx|run|cad)\]/;
  const SKIP = "code, pre, script, style, .mermaid, .tag";

  const badge = root => {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode: n => HAS.test(n.nodeValue) && !n.parentElement.closest(SKIP) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT,
    });
    const nodes = [];
    while (walker.nextNode()) nodes.push(walker.currentNode);
    for (const n of nodes) {
      const frag = document.createDocumentFragment();
      let last = 0;
      n.nodeValue.replace(RE, (m, key, at) => {
        frag.append(n.nodeValue.slice(last, at));
        const [cls, title] = TAGS[key];
        const s = Object.assign(document.createElement("span"), { className: "tag tag-" + cls + (key === "ctx?" ? " tag-weak" : ""), textContent: key, title });
        s.setAttribute("role", "note");
        frag.append(s);
        last = at + m.length;
        return m;
      });
      frag.append(n.nodeValue.slice(last));
      n.replaceWith(frag);
    }
  };

  window.$docsify = window.$docsify || {};
  const prev = window.$docsify.plugins || [];
  window.$docsify.plugins = prev.concat(hook => hook.doneEach(() => {
    for (const root of document.querySelectorAll(".markdown-section, .sidebar-nav")) badge(root);
  }));
})();
