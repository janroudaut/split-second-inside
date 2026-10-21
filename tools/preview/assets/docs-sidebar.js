"use strict";
/* docsify plugin: wrap the sidebar group labels so CSS can pin them under the pinned search box. */
(() => {
  const prepare = () => {
    const search = document.querySelector(".sidebar .search");
    if (search && !document.querySelector(".sidebar .sbmode")) {
      let mode = "themes";
      try { mode = localStorage.getItem("hub:sidebar") === "chapters" ? "chapters" : "themes"; } catch (e) { /* storage blocked */ }
      const bar = Object.assign(document.createElement("div"), { className: "sbmode" });
      bar.append(Object.assign(document.createElement("span"), { textContent: "Group by" }));
      for (const [id, label] of [["themes", "Theme"], ["chapters", "Chapter"]]) {
        const b = Object.assign(document.createElement("button"), { type: "button", textContent: label, className: id === mode ? "on" : "" });
        b.onclick = () => { try { localStorage.setItem("hub:sidebar", id); } catch (e) { /* storage blocked */ } location.reload(); };
        bar.append(b);
      }
      search.after(bar);
    }
    if (search) document.documentElement.style.setProperty("--sbsearch-h-search", search.offsetHeight + "px");
    if (search) document.documentElement.style.setProperty("--sbsearch-h", search.offsetHeight + (document.querySelector(".sidebar .sbmode")?.offsetHeight || 0) + "px");
    for (const li of document.querySelectorAll(".sidebar-nav > ul > li")) {
      const first = li.firstChild;
      if (first && first.nodeType === Node.TEXT_NODE && first.nodeValue.trim()) {
        const label = Object.assign(document.createElement("span"), { className: "grp", textContent: first.nodeValue.trim() });
        li.replaceChild(label, first);
      }
    }
  };
  /* Tablet portrait (769-1100 px): docsify keeps the 300 px sidebar open, so it starts closed and closes after each page change. */
  const tablet = () => innerWidth > 768 && innerWidth <= 1100;
  let wasTablet = false;
  const fold = () => { document.body.classList.toggle("close", tablet()); wasTablet = tablet(); };
  window.addEventListener("resize", () => { if (tablet() !== wasTablet) fold(); });
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat(hook => { hook.doneEach(prepare); hook.doneEach(() => { if (tablet()) fold(); }); });
  window.addEventListener("resize", prepare);
})();
