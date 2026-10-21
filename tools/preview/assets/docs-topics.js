"use strict";
/* docsify plugin: topic pictos. Chips under the page title, a small icon before each sidebar entry (topics.json next to the docs). */
(() => {
  const NS = "http://www.w3.org/2000/svg";
  const ICON = {
    formats: '<rect x="4" y="4" width="16" height="4"/><rect x="4" y="10" width="16" height="4"/><rect x="4" y="16" width="16" height="4"/>',
    re: '<circle cx="10" cy="10" r="6"/><path d="M14.5 14.5L20 20"/>',
    physics: '<path d="M3 20C6 4 14 4 21 20"/><circle cx="12" cy="7.5" r="2"/>',
    driving: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/><path d="M12 14.5V21M9.5 11L3.5 10M14.5 11L20.5 10"/>',
    render: '<path d="M12 3L20 7.5V16.5L12 21L4 16.5V7.5Z M4 7.5L12 12L20 7.5 M12 12V21"/>',
    audio: '<path d="M4 9h4l5-4v14l-5-4H4z M16 9a4 4 0 0 1 0 6 M18.5 6.5a8 8 0 0 1 0 11"/>',
    camera: '<rect x="3" y="7" width="18" height="13" rx="2"/><circle cx="12" cy="13.5" r="3.5"/><path d="M8 7l1.5-3h5L16 7"/>',
    ai: '<circle cx="6" cy="6" r="2.2"/><circle cx="18" cy="6" r="2.2"/><circle cx="12" cy="18" r="2.2"/><path d="M8 6h8M7 8l4 8M17 8l-4 8"/>',
    ui: '<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M3 9h18"/>',
    web: '<circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><path d="M3 12h18"/>',
    game: '<path d="M5 3v18 M5 4h12l-2.5 4L17 12H5"/>',
    method: '<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M8 12l3 3 5-6"/>',
  };
  const icon = (id, size) => {
    const s = document.createElementNS(NS, "svg");
    s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("width", size); s.setAttribute("height", size);
    s.setAttribute("fill", "none"); s.setAttribute("stroke", "currentColor"); s.setAttribute("stroke-width", "1.8");
    s.setAttribute("stroke-linecap", "round"); s.setAttribute("stroke-linejoin", "round"); s.setAttribute("aria-hidden", "true");
    s.innerHTML = ICON[id] || "";
    return s;
  };
  let data = null, loading = null;
  const load = () => loading || (loading = fetch("topics.json").then(r => r.ok ? r.json() : null).then(d => (data = d)).catch(() => null));

  const decorate = vm => {
    if (!data) return;
    const file = (vm.route && vm.route.file) || "";
    const mine = data.pages[file] || data.pages[file.replace(/\/[^/]+\.md$/, ".md")];
    const h1 = document.querySelector(".markdown-section h1");
    document.querySelectorAll(".topics-row").forEach(e => e.remove());
    if (h1 && mine && file !== "topics.md") {
      const row = document.createElement("div");
      row.className = "topics-row";
      for (const id of mine) {
        const t = data.topics[id];
        const a = Object.assign(document.createElement("a"), { className: "topic", href: "#/topics?id=" + id, title: t.desc });
        a.append(icon(id, 14), t.label);
        row.append(a);
      }
      h1.after(row);
    }
    sectionTags();
    for (const a of document.querySelectorAll(".sidebar-nav a[href^='#/']")) {
      if (a.querySelector(".topic-ico")) continue;
      if (a.getAttribute("href").includes("?id=")) continue;
      const m = decodeURIComponent(a.getAttribute("href").slice(2).split("?")[0]).replace(/\.md$/, "") + ".md";
      const ids = data.pages[m];
      if (!ids) continue;
      const span = document.createElement("span");
      span.className = "topic-ico";
      span.title = ids.map(i => data.topics[i].label).join(" · ");
      span.append(icon(ids[0], 13));
      a.prepend(span);
    }
  };

  // Section pictos: the topics a heading is about, by keyword on its text, so that a diagonal reading can skip to the topic it wants.
  let rx = null;
  const sectionTags = () => {
    if (!data.keywords) return;
    rx = rx || Object.fromEntries(Object.entries(data.keywords).map(([k, v]) => [k, new RegExp(v, "i")]));
    for (const h of document.querySelectorAll(".markdown-section h2, .markdown-section h3")) {
      if (h.querySelector(".sec-topics")) continue;
      const text = h.textContent;
      const ids = Object.keys(rx).filter(k => rx[k].test(text)).slice(0, 3);
      if (!ids.length) continue;
      const span = document.createElement("span");
      span.className = "sec-topics";
      for (const id of ids) {
        const a = Object.assign(document.createElement("a"), { href: "#/topics?id=" + id, title: data.topics[id].label });
        a.append(icon(id, 14));
        span.append(a);
      }
      h.append(span);
    }
  };

  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat((hook, vm) => {
    hook.doneEach(() => load().then(() => decorate(vm)));
  });
})();
