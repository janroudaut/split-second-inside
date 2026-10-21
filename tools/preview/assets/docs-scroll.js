"use strict";
/* docsify plugin: back and forward return to the scroll position the page had (the browser cannot do it: the page is drawn after it tries). */
(() => {
  const KEY = "hub:scrollpos";
  let pos = {};
  try { pos = JSON.parse(sessionStorage.getItem(KEY) || "{}"); } catch (e) { pos = {}; }
  const save = () => { try { sessionStorage.setItem(KEY, JSON.stringify(pos)); } catch (e) { /* storage blocked */ } };
  const keyOf = () => location.hash.replace(/[?&]id=[^&]*/, "") || "#/";
  let cur = keyOf(), lastClick = 0, timers = [];
  const stopRestore = () => { timers.forEach(clearTimeout); timers = []; window.__hubRestore = false; };
  const restore = y => {
    stopRestore();
    window.__hubRestore = true;
    const go = () => { if (document.documentElement.scrollHeight - innerHeight >= y - 2) { window.scrollTo(0, y); } };
    timers = [80, 300, 700, 1300, 2200].map(t => setTimeout(go, t));
    timers.push(setTimeout(() => { window.__hubRestore = false; }, 2600));
  };
  document.addEventListener("click", e => { if (e.target.closest && e.target.closest("a, button")) lastClick = Date.now(); }, true);
  for (const ev of ["wheel", "touchstart", "keydown", "mousedown"]) window.addEventListener(ev, stopRestore, { passive: true });
  let deb = 0;
  window.addEventListener("scroll", () => { if (window.__hubRestore) return; clearTimeout(deb); deb = setTimeout(() => { pos[cur] = Math.round(window.scrollY); save(); }, 120); }, { passive: true });
  window.addEventListener("hashchange", () => {
    pos[cur] = pos[cur] ?? 0;
    const next = keyOf(), viaLink = Date.now() - lastClick < 700;
    cur = next;
    if (!viaLink && pos[next] > 0) restore(pos[next]);
  });
  const nav = performance.getEntriesByType && performance.getEntriesByType("navigation")[0];
  if (nav && nav.type === "back_forward" && pos[cur] > 0) restore(pos[cur]);
})();
