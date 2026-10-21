"use strict";
/* docsify plugin: the trail of a dive. Entering a page from the rabbit hole (a link of the map, the tooltip or the list) starts a trail kept for the
   session; each page reached the same way is added, and the bar lets you step back to any earlier page, or end the dive. Off until a hole is entered. */
(() => {
  const KEY = "ss-hole", NEXT = "ss-hole-next";
  const get = k => { try { return JSON.parse(sessionStorage.getItem(k) || "null"); } catch (e) { return null; } };
  const set = (k, v) => { try { v == null ? sessionStorage.removeItem(k) : sessionStorage.setItem(k, JSON.stringify(v)); } catch (e) { /* storage blocked */ } };
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };
  const here = () => { const [r, q] = location.hash.replace(/^#\/?/, "").split("?id="); return { r: r || "README", id: q || "" }; };
  const titleOf = () => { const h = document.querySelector(".markdown-section h1"); return (h ? h.textContent : document.title).replace(/^\s*\d+[a-z]?\s*[—:-]\s*/, "").split(":")[0].trim().slice(0, 40); };
  let bar = null, showAll = false;

  document.addEventListener("ss-dig-step", e => {
    const st = e.detail, h = here();
    let trail = get(KEY) || [{ r: h.r, t: titleOf(), s: "" }];
    const i = trail.findIndex(x => x.r === st.r);
    if (i >= 0) trail = trail.slice(0, i + 1);
    else trail.push(st);
    set(KEY, trail);
    render(trail);
  });

  const render = trail => {
    bar?.remove(); bar = null;
    if (!trail || trail.length < 2) return;
    bar = el("nav", "rb-hole");
    bar.setAttribute("aria-label", "Your path down the rabbit hole");
    bar.append(el("span", "rb-hole-l", "🐰 Path"));
    const cur = here().r;
    const fold = !showAll && trail.length > 5;
    trail.forEach((s, i) => {
      if (fold && i > 0 && i < trail.length - 3) {
        if (i === 1) { const m = el("button", "rb-hole-more", `… ${trail.length - 4} more`); m.type = "button"; m.title = "Show the whole path"; m.onclick = () => { showAll = true; render(trail); }; bar.append(el("span", "rb-hole-sep", "›"), m); }
        return;
      }
      if (i) bar.append(el("span", "rb-hole-sep", s.s ? `› ${s.s} ›` : "›"));
      const last = i === trail.length - 1, a = el(last ? "b" : "a", last ? "rb-hole-cur" : "rb-hole-step", (s.peek ? "👁 " : "") + s.t);
      if (!last) {
        a.href = "#/" + s.r + (s.id ? "?id=" + s.id : ""); a.title = s.peek ? "Read this section again" : "Back to this page";
        a.addEventListener("click", e => { set(KEY, trail.slice(0, i + 1)); if (s.peek) { e.preventDefault(); render(trail.slice(0, i + 1)); document.dispatchEvent(new CustomEvent("ss-dig-open", { detail: s })); } });
      } else if (s.peek) a.title = "Section open in the panel";
      bar.append(a);
    });
    const x = el("button", "rb-hole-x", "End"); x.type = "button"; x.title = "End the dive and hide this path";
    x.onclick = () => { set(KEY, null); render(null); };
    bar.append(x);
    document.body.append(bar);
  };

  const update = () => {
    const h = here(), next = get(NEXT);
    let trail = get(KEY);
    if (next) {
      set(NEXT, null);
      if (!trail) trail = [{ r: get("ss-hole-from") || "", t: get("ss-hole-from-t") || "", s: "" }].filter(s => s.r);
      const i = trail.findIndex(s => s.r === h.r);
      if (i >= 0) { trail = trail.slice(0, i + 1); trail[i].peek = false; }
      else trail.push({ r: h.r, id: h.id, t: titleOf(), s: next.subject });
      set(KEY, trail);
    } else if (trail) {
      const i = trail.findIndex(s => s.r === h.r);
      if (i >= 0 && i < trail.length - 1) { trail = trail.slice(0, i + 1); set(KEY, trail); }
    }
    set("ss-hole-from", h.r); set("ss-hole-from-t", titleOf());
    render(trail);
  };
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat(hook => hook.doneEach(() => setTimeout(update, 120)));
})();
