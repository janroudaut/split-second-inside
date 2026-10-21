"use strict";
/* docsify plugin: the "Provenance" box at the top of a note keeps its first paragraph and folds the lists of files, tests and checks behind a toggle. */
(() => {
  const fold = () => {
    for (const q of document.querySelectorAll(".markdown-section > blockquote")) {
      if (q.dataset.fold || !/^\s*Provenance/i.test(q.textContent)) continue;
      q.dataset.fold = "1";
      const ps = [...q.children];
      if (ps.length < 3) continue;
      const rest = document.createElement("div");
      rest.className = "prov-rest"; rest.hidden = true;
      ps.slice(1).forEach(x => rest.append(x));
      const b = document.createElement("button");
      b.type = "button"; b.className = "prov-more"; b.textContent = `Show the details (${ps.length - 1} more paragraphs)`;
      b.onclick = () => { rest.hidden = !rest.hidden; b.textContent = rest.hidden ? `Show the details (${ps.length - 1} more paragraphs)` : "Hide the details"; };
      q.append(b, rest);
    }
  };
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat(hook => hook.doneEach(() => setTimeout(fold, 60)));
})();
