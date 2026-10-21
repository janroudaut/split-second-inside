"use strict";
/* docsify plugin: diagrams drawn at build time live in docs/diagrams/<id>-l.svg and -d.svg (light and dark); they are loaded here when they come near the
   screen, so that the page text and the search index stay small. */
(() => {
  const cache = new Map();
  const get = u => cache.get(u) || (cache.set(u, fetch(u).then(r => (r.ok ? r.text() : "")).catch(() => "")), cache.get(u));
  const load = async fig => {
    if (fig.dataset.loaded) return;
    fig.dataset.loaded = "1";
    const id = fig.dataset.dg;
    const [l, d] = await Promise.all([get(`diagrams/${id}-l.svg`), get(`diagrams/${id}-d.svg`)]);
    const a = Object.assign(document.createElement("div"), { className: "dg-l", innerHTML: l });
    const b = Object.assign(document.createElement("div"), { className: "dg-d", innerHTML: d });
    fig.replaceChildren(a, b);
  };
  const io = "IntersectionObserver" in window ? new IntersectionObserver(es => es.forEach(e => { if (e.isIntersecting) { load(e.target); io.unobserve(e.target); } }), { rootMargin: "600px 0px" }) : null;
  const decorate = () => document.querySelectorAll(".markdown-section .dg[data-dg]").forEach(f => (io ? io.observe(f) : load(f)));
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat(hook => hook.doneEach(() => setTimeout(decorate, 50)));
})();
