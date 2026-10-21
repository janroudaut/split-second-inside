"use strict";
/* Shared top bar of the hub, injected into the hub page, the docs and the data viewer.
   data-mode="fixed" (docsify) or "flow" (hub page, viewer: first flex child of body). */
(() => {
  const script = document.currentScript, root = new URL("..", script.src), mode = script.dataset.mode || "flow";
  const here = location.pathname.slice(root.pathname.length);
  const KEY = "hub:viewer";
  const store = {
    get: k => { try { return sessionStorage.getItem(k); } catch (e) { return null; } },
    set: (k, v) => { try { sessionStorage.setItem(k, v); } catch (e) { /* storage blocked */ } },
  };
  const SECTIONS = [
    ["hub", "Home", ""],
    ["papers", "Papers", "docs/#/blog"],
    ["viewer", "Viewer", "viewer-full/"],
    ["play", "Play", "docs/#/play"],
    ["guide", "Guide", "docs/#/guide"],
    ["review", "Review", "docs/#/review/00-plan"],
    ["notes", "Notes", "docs/#/README"],
  ];
  const current = () => {
    if (here.startsWith("viewer")) return "viewer";
    if (here.startsWith("play")) return "play";
    if (here.startsWith("extras")) return "";
    if (!here.startsWith("docs")) return "hub";
    const r = location.hash.replace(/^#\/?/, "");
    if (r === "" || r === "blog" || r.startsWith("post-")) return "papers";
    if (r === "play") return "play";
    if (r.startsWith("guide")) return "guide";
    if (r.startsWith("review")) return "review";
    return "notes";
  };

  const bar = document.createElement("header");
  bar.className = "hubnav";
  const brand = Object.assign(document.createElement("a"), { className: "hubnav-brand", href: root.href });
  brand.append("Split/Second ", Object.assign(document.createElement("span"), { textContent: "inside" }));
  const nav = Object.assign(document.createElement("div"), { className: "hubnav-links" });
  nav.setAttribute("role", "navigation");
  nav.setAttribute("aria-label", "Site sections");
  const links = SECTIONS.map(([id, label, path]) => {
    const a = Object.assign(document.createElement("a"), { textContent: label, href: new URL(path, root).href });
    a.dataset.section = id;
    nav.append(a);
    return a;
  });
  bar.append(brand, nav);

  const COLORS = { hub: "#d9480f", viewer: "#d9480f", papers: "#2a5bd7", guide: "#2f9e44", review: "#7048e8", notes: "#0c8599", play: "#e03131", "": "#f08c00" };
  const setIcon = id => {
    const piece = (clip, tf) => `<g clip-path='url(#${clip})' transform='${tf}'><rect x='.5' y='.5' width='14.5' height='14.5' rx='3' fill='${COLORS[id] || COLORS.hub}'/><path d='M4 5h8M4 8h8M4 11h5' stroke='white' stroke-width='1.6'/></g>`;
    // two halves of the square, split by a zigzag and slightly apart: "split second"
    const svg = `<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><defs><clipPath id='a'><path d='M0 0H9.2L6.4 4L10 8L6.4 12L9.2 16H0Z'/></clipPath><clipPath id='b'><path d='M9.2 0H16V16H9.2L6.4 12L10 8L6.4 4Z'/></clipPath></defs>${piece("a", "translate(-.5 -.3)")}${piece("b", "translate(.6 .5)")}</svg>`;
    let l = document.querySelector("link[rel~='icon']");
    if (!l) { l = document.createElement("link"); l.rel = "icon"; document.head.append(l); }
    l.href = "data:image/svg+xml," + encodeURIComponent(svg);
  };
  const refresh = () => {
    const cur = current();
    setIcon(cur);
    if (cur === "viewer") store.set(KEY, location.hash);
    for (const a of links) {
      if (a.dataset.section === cur) a.setAttribute("aria-current", "page"); else a.removeAttribute("aria-current");
      if (a.dataset.section === "viewer" && cur !== "viewer") a.href = new URL("viewer-full/", root).href + (store.get(KEY) || "");
    }
    document.documentElement.classList.toggle("hubnav-fixed", mode === "fixed");
    if (!bar.isConnected) document.body.prepend(bar);
  };
  if (!here.startsWith("viewer") && !here.startsWith("play")) document.head.append(Object.assign(document.createElement("script"), { src: new URL("assets/offline.js", root).href }));
  window.addEventListener("hashchange", refresh);
  document.addEventListener("DOMContentLoaded", refresh);
  if (document.readyState !== "loading") refresh();
  new MutationObserver(() => { if (!bar.isConnected) document.body.prepend(bar); }).observe(document.body || document.documentElement, { childList: true });
})();
