"use strict";
/* docsify plugin: a bar pinned under the top bar that says where you are (page, section, subsection) and carries what the section carries:
   technical level, topics, certainty tags, a progress line, and the viewer samples of the page. */
(() => {
  let bar = null, heads = [], raf = 0;
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };
  const clean = n => (n.textContent || "").replace(/\s+/g, " ").trim();
  const hText = h => { const c = h.cloneNode(true); c.querySelectorAll(".sec-topics, .tag, .lvl, svg").forEach(x => x.remove()); return clean(c); };

  const update = () => {
    raf = 0;
    const sec = document.querySelector(".markdown-section");
    if (!sec || !bar) return;
    const top = 46 + 44;
    const h1 = sec.querySelector("h1");
    const past = h1 ? h1.getBoundingClientRect().bottom < 46 : window.scrollY > 200;
    bar.classList.toggle("on", past);
    if (!past) return;
    let h2 = null, h3 = null;
    for (const h of heads) {
      if (h.getBoundingClientRect().top > top) break;
      if (h.tagName === "H2") { h2 = h; h3 = null; } else h3 = h;
    }
    const cur = h3 || h2;
    bar.querySelector(".sb-page").textContent = bar.dataset.page;
    bar.querySelector(".sb-sec").textContent = h2 ? hText(h2) : "";
    bar.querySelector(".sb-sub").textContent = h3 ? hText(h3) : "";
    const meta = bar.querySelector(".sb-meta");
    meta.replaceChildren();
    if (cur) {
      let n = cur.previousElementSibling, lvl = null;
      for (let g = cur; g && !lvl; g = g.previousElementSibling) if (g.classList?.contains("lvl")) lvl = g;
      if (!lvl) { let h = cur; while (h && !lvl) { h = h.previousElementSibling; if (h?.classList?.contains("lvl")) lvl = h; if (h?.tagName === "H2" && h !== cur) break; } }
      if (lvl) meta.append(lvl.cloneNode(true));
      cur.querySelectorAll(".tag").forEach(t => meta.append(t.cloneNode(true)));
      const tp = cur.querySelector(".sec-topics") || (h2 && h2.querySelector(".sec-topics"));
      if (tp) meta.append(tp.cloneNode(true));
    }
    const doc = document.documentElement, p = Math.max(0, Math.min(1, window.scrollY / Math.max(1, doc.scrollHeight - innerHeight)));
    bar.style.setProperty("--p", (p * 100).toFixed(1) + "%");
  };
  const onScroll = () => { if (!raf) raf = requestAnimationFrame(update); };

  const build = () => {
    const sec = document.querySelector(".markdown-section");
    if (!sec) return;
    sec.querySelector(".sticky-bar")?.remove();
    heads = [...sec.querySelectorAll("h2, h3")];
    const h1 = sec.querySelector("h1");
    bar = el("div", "sticky-bar");
    bar.dataset.page = h1 ? (h1.textContent || "").replace(/^\s*\d+[a-z]?\s*[—:-]\s*/, "").replace(/\s+/g, " ").trim().slice(0, 70) : document.title;
    bar.append(el("span", "sb-page"), el("span", "sb-sep", "›"), el("span", "sb-sec"), el("span", "sb-sub"), el("span", "sb-meta"));
    const up = el("button", "sb-up", "↑ top"); up.type = "button"; up.onclick = () => window.scrollTo({ top: 0, behavior: "smooth" });
    bar.append(up, el("i", "sb-prog"));
    sec.prepend(bar);
    update();
  };
  window.addEventListener("scroll", onScroll, { passive: true });
  window.addEventListener("resize", onScroll);
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat(hook => hook.doneEach(() => setTimeout(build, 450)));
})();
