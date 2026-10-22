"use strict";
/* docsify plugin: the history of a dive, kept as a tree. Entering a page or a section from the rabbit hole adds a node under the current one; stepping back
   to an earlier node keeps the branch you left, so a second dig from there opens a sibling. The bar shows the path from the root to where you are; the tree
   button opens the whole tree. Off until a hole is entered; stored for the session. */
(() => {
  const KEY = "ss-hole", NEXT = "ss-hole-next";
  const get = k => { try { return JSON.parse(sessionStorage.getItem(k) || "null"); } catch (e) { return null; } };
  const set = (k, v) => { try { v == null ? sessionStorage.removeItem(k) : sessionStorage.setItem(k, JSON.stringify(v)); } catch (e) { /* storage blocked */ } };
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };
  const here = () => { const [r, q] = location.hash.replace(/^#\/?/, "").split("?id="); return { r: r || "README", id: q || "" }; };
  const titleOf = () => { const h = document.querySelector(".markdown-section h1"); return (h ? h.textContent : document.title).replace(/^\s*\d+[a-z]?\s*[—:-]\s*/, "").split(":")[0].trim().slice(0, 40); };
  let bar = null, pop = null, showAll = false;

  // tree = { nodes: [{ p: parent index or -1, r, id, t, s, peek }], cur }; the old format was a flat array, which is a tree with one branch
  const load = () => {
    const t = get(KEY);
    if (!t) return null;
    if (Array.isArray(t)) return { nodes: t.map((s, i) => ({ ...s, p: i - 1 })), cur: t.length - 1 };
    return t.nodes ? t : null;
  };
  const save = tree => set(KEY, tree);
  const path = (tree, i = tree.cur) => { const out = []; for (; i >= 0; i = tree.nodes[i].p) out.unshift(i); return out; };
  const same = (a, b) => a.r === b.r && (a.id || "") === (b.id || "");
  const find = (tree, st, pred = () => true) => { const anc = path(tree); return [...anc].reverse().find(i => same(tree.nodes[i], st) && pred(i)) ?? tree.nodes.findIndex((n, i) => same(n, st) && pred(i)); };
  const add = (tree, st) => {
    if (same(tree.nodes[tree.cur], st)) { Object.assign(tree.nodes[tree.cur], { peek: st.peek }); return; }
    let i = tree.nodes.findIndex(n => n.p === tree.cur && same(n, st));
    if (i < 0) { tree.nodes.push({ p: tree.cur, r: st.r, id: st.id || "", t: st.t, s: st.s || "", peek: !!st.peek }); i = tree.nodes.length - 1; }
    tree.cur = i;
  };
  const root = () => { const f = get("ss-hole-from"); return f ? { nodes: [{ p: -1, r: f, id: "", t: get("ss-hole-from-t") || f, s: "", peek: false }], cur: 0 } : null; };

  document.addEventListener("ss-dig-step", e => {
    const h = here();
    const tree = load() || { nodes: [{ p: -1, r: h.r, id: "", t: titleOf(), s: "", peek: false }], cur: 0 };
    add(tree, e.detail);
    save(tree); render(tree);
  });

  document.addEventListener("ss-dig-to", e => {
    const tree = load();
    if (!tree) return;
    const i = find(tree, e.detail);
    if (i >= 0) { tree.cur = i; save(tree); render(tree); }
  });
  document.addEventListener("ss-tree-toggle", () => {
    const tree = load();
    if (pop) { pop.remove(); pop = null; return; }
    if (!tree || tree.nodes.length < 2) return;
    pop = el("div", "rb-treebox"); pop.append(treeList(tree, -1, 0)); document.body.append(pop);
  });
  const go = (tree, i) => {
    const n = tree.nodes[i];
    tree.cur = i; save(tree); pop?.remove(); pop = null; render(tree);
    if (n.peek) document.dispatchEvent(new CustomEvent("ss-dig-open", { detail: n }));
    else location.hash = "#/" + n.r + (n.id ? "?id=" + n.id : "");
  };
  const label = n => (n.peek ? "👁 " : "") + n.t;

  const treeList = (tree, parent, depth) => {
    const kids = tree.nodes.map((n, i) => [n, i]).filter(([n]) => n.p === parent);
    if (!kids.length) return null;
    const ul = el("ul", "rb-tree" + (depth ? "" : " root"));
    const onPath = new Set(path(tree));
    for (const [n, i] of kids) {
      const li = el("li"), b = el("button", "rb-tn" + (i === tree.cur ? " cur" : onPath.has(i) ? " on" : ""), (n.s && n.p >= 0 ? n.s + " › " : "") + label(n));
      b.type = "button"; b.title = n.peek ? "Read this section again" : "Back to this page"; b.onclick = () => go(tree, i);
      li.append(b);
      const sub = treeList(tree, i, depth + 1);
      if (sub) li.append(sub);
      ul.append(li);
    }
    return ul;
  };

  const render = tree => {
    bar?.remove(); bar = null;
    if (!tree || tree.nodes.length < 2) { pop?.remove(); pop = null; return; }
    bar = el("nav", "rb-hole");
    bar.setAttribute("aria-label", "Your path down the rabbit hole");
    bar.append(el("span", "rb-hole-l", "🐰 Path"));
    const p = path(tree), fold = !showAll && p.length > 5;
    p.forEach((ni, k) => {
      const s = tree.nodes[ni];
      if (fold && k > 0 && k < p.length - 3) {
        if (k === 1) { const m = el("button", "rb-hole-more", `… ${p.length - 4} more`); m.type = "button"; m.title = "Show the whole path"; m.onclick = () => { showAll = true; render(tree); }; bar.append(el("span", "rb-hole-sep", "›"), m); }
        return;
      }
      if (k) bar.append(el("span", "rb-hole-sep", s.s ? `› ${s.s} ›` : "›"));
      const last = k === p.length - 1, a = el(last ? "b" : "a", last ? "rb-hole-cur" : "rb-hole-step", label(s));
      if (!last) {
        a.href = "#/" + s.r + (s.id ? "?id=" + s.id : ""); a.title = s.peek ? "Read this section again" : "Back to this page";
        a.addEventListener("click", e => { e.preventDefault(); go(tree, ni); });
      } else if (s.peek) a.title = "Section open in the panel";
      bar.append(a);
    });
    const tb = el("button", "rb-hole-tree", `🌳 ${tree.nodes.length}`); tb.type = "button"; tb.title = "Show every step of this dive as a tree";
    tb.onclick = () => document.dispatchEvent(new CustomEvent("ss-tree-toggle"));
    const x = el("button", "rb-hole-x", "End"); x.type = "button"; x.title = "End the dive and hide this path";
    x.onclick = () => { set(KEY, null); pop?.remove(); pop = null; render(null); };
    bar.append(tb, x);
    document.body.append(bar);
    if (pop) { pop.replaceChildren(treeList(tree, -1, 0)); }
  };

  const update = () => {
    const h = here(), next = get(NEXT);
    let tree = load();
    if (next) {
      set(NEXT, null);
      tree = tree || root();
      if (tree) {
        const i = find(tree, { r: h.r, id: "" }, k => !tree.nodes[k].peek && path(tree).includes(k));
        if (i >= 0) { tree.cur = i; tree.nodes[i].peek = false; }
        else add(tree, { r: h.r, id: h.id, t: titleOf(), s: next.subject });
        save(tree);
      }
    } else if (tree) {
      const i = find(tree, { r: h.r, id: "" }, k => !tree.nodes[k].peek);
      if (i >= 0 && i !== tree.cur && path(tree).includes(i)) { tree.cur = i; save(tree); }
    }
    set("ss-hole-from", h.r); set("ss-hole-from-t", titleOf());
    render(tree);
  };
  document.addEventListener("keydown", e => { if (e.key === "Escape" && pop) { pop.remove(); pop = null; } });
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat(hook => hook.doneEach(() => setTimeout(update, 120)));
})();
