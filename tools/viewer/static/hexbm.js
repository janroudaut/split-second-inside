"use strict";
/* Hex view: named offset bookmarks, kept per entry in localStorage and in the URL hash (bm=offset.length.name~...). */
(V.hexExtras = V.hexExtras || []).push(extra => {
  const A = extra.api, h = V.h, key = `${A.m.ark}|${A.m.i}`, LS = "ssv-hexbm";
  const clean = x => x && Number.isFinite(x.o) && x.o >= 0 && x.o < A.total ? { o: x.o, len: Math.max(1, Math.min(x.len || 1, A.total - x.o)), n: String(x.n || "").slice(0, 60) } : null;
  const fromHash = () => (V.S.bm || "").split("~").filter(Boolean).map(s => { const [o, len, ...n] = s.split("."); return clean({ o: +o, len: +len, n: decodeURIComponent(n.join(".")) }); }).filter(Boolean);
  const stored = (A.store.get(LS, {})[key] || []).map(clean).filter(Boolean);
  const list = extra.bookmarks;
  [...stored, ...fromHash()].forEach(x => { if (!list.some(y => y.o === x.o && y.len === x.len)) list.push(x); });
  list.sort((x, y) => x.o - y.o);
  const save = () => {
    list.sort((x, y) => x.o - y.o);
    const all = A.store.get(LS, {}); if (list.length) all[key] = list; else delete all[key]; A.store.set(LS, all);
    count.textContent = list.length ? `Bookmarks ${list.length}` : "Bookmarks";
    A.stateTimer(); A.schedule(); A.call("bookmarks");
  };
  const defaultName = o => { const f = A.fields.find(f => o >= f.off && o < f.off + f.len); return f ? f.label : extra.sectionName?.(o) || "@0x" + o.toString(16); };
  const add = () => {
    const [a, b] = A.sel, o = a >= 0 ? a : Math.floor(A.firstF()) * A.W;
    if (list.some(x => x.o === o)) { V.toast("Already bookmarked"); return false; }
    list.push({ o, len: a >= 0 ? b - a : 1, n: defaultName(o) }); save(); return true;
  };
  extra.findName = q => list.find(x => x.n.toLowerCase() === q) || list.find(x => x.n.toLowerCase().includes(q));
  const count = h("span", { text: list.length ? `Bookmarks ${list.length}` : "Bookmarks" });
  let pop = null;
  const closePop = () => { pop?.remove(); pop = null; document.removeEventListener("pointerdown", out, true); };
  const out = e => { if (pop && !pop.contains(e.target) && !btn.contains(e.target)) closePop(); };
  const go = x => { A.select(x.o, x.o + x.len - 1, false); A.center(x.o); };
  function draw() {
    pop.textContent = "";
    pop.append(h("div", { class: "muted", text: list.length ? "Click an offset to go there; rename in place." : "No bookmark on this entry." }));
    list.forEach(x => {
      const inp = h("input", { type: "text", value: x.n, "aria-label": "Bookmark name", onchange: () => { x.n = inp.value.slice(0, 60); save(); }, onkeydown: e => e.stopPropagation() });
      pop.append(h("div", { class: "bmrow" }, h("button", { class: "btn go", title: `${x.len} byte${x.len > 1 ? "s" : ""}`, onclick: () => go(x) }, "0x" + x.o.toString(16)), inp,
        h("button", { class: "btn", "aria-label": "Delete bookmark", title: "Delete", onclick: () => { list.splice(list.indexOf(x), 1); save(); draw(); } }, "×")));
    });
    pop.append(h("button", { class: "btn", onclick: () => { add(); draw(); } }, A.sel[0] >= 0 ? "Add at the selection (b)" : "Add at the top of the view (b)"));
  }
  const btn = h("button", { class: "btn", "aria-haspopup": "dialog", title: "Named offsets, saved in this browser and in the URL", onclick: () => {
    if (pop) { closePop(); return; }
    pop = h("div", { class: "hexpop", role: "dialog", "aria-label": "Bookmarks", onkeydown: e => { if (e.key === "Escape") { e.stopPropagation(); closePop(); A.scroller.focus(); } } });
    document.body.append(pop); draw();
    const r = btn.getBoundingClientRect();
    pop.style.left = Math.max(4, Math.min(r.left, innerWidth - 340)) + "px"; pop.style.top = r.bottom + 4 + "px";
    document.addEventListener("pointerdown", out, true);
  } }, "★ ", count);
  extra.tool.append(btn);
  A.cleanups.push(closePop);
  extra.hook("hash", patch => { patch.bm = list.map(x => `${x.o}.${x.len}.${encodeURIComponent(x.n)}`).join("~"); });
  extra.hook("hexKey", e => { if (e.key === "b") { if (!add() && pop) draw(); return true; } return false; });
  extra.menuItems = () => [{ label: "Add bookmark here", hint: "b", run: add }];
});
