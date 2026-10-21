"use strict";
/* docsify plugin: at the end of a note, "Down the rabbit hole": a mind map of the subjects the page touches and the pages where each one is discussed
   most (docs/graph.json, built from the glossary, a list of curated subjects and the names that recur across the notes). Also available as a list. */
(() => {
  const NS = "http://www.w3.org/2000/svg";
  const PAL = ["var(--lm0)", "var(--lm1)", "var(--lm2)", "var(--lm3)", "var(--lm5)", "var(--lm6)"];
  let data = null, loading = null;
  // the relation graph: page -- subject edges [page, subject, mentions, score, density]; the list of a page is derived here (its top subjects, and for each the pages that discuss it most)
  const load = () => loading || (loading = fetch("graph.json").then(r => (r.ok ? r.json() : null)).then(g => { if (g) { g.byPage = {}; g.bySubject = {}; for (const e of g.edges) { (g.byPage[e[0]] || (g.byPage[e[0]] = [])).push(e); (g.bySubject[e[1]] || (g.bySubject[e[1]] = [])).push(e); } } return (data = g); }).catch(() => null));
  const listFor = file => {
    const out = [];
    for (const e of (data.byPage[file] || []).slice().sort((a, b) => b[3] - a[3] || (a[1] < b[1] ? 1 : -1))) {
      const others = data.bySubject[e[1]].filter(o => o[0] !== file && o[2] >= 3).sort((a, b) => b[4] - a[4]).slice(0, 6);
      if (!others.length) continue;
      out.push({ t: e[1], m: data.subjects[e[1]] || "", n: e[2], r: others.map(o => ({ to: o[0], title: data.pages[o[0]], n: o[2] })) });
      if (out.length === 6) break;
    }
    return out;
  };
  let ctx = null, ctxLoading = null;
  const loadCtx = () => ctxLoading || (ctxLoading = fetch("graph-ctx.json").then(r => (r.ok ? r.json() : {})).then(d => (ctx = d)).catch(() => (ctx = {})));
  const hl = (text, term) => { const f = document.createDocumentFragment(), i = text.toLowerCase().indexOf(term.toLowerCase()); if (i < 0) { f.append(text); return f; } f.append(text.slice(0, i), el("mark", "", text.slice(i, i + term.length)), text.slice(i + term.length)); return f; };
  const describe = (caption, s) => caption.replaceChildren(el("b", "", s.t), ` · ${s.n} mentions here`, ...(s.m ? [document.createElement("br"), cut(s.m, 220)] : []));
  // one floating card for every view: a subject (its meaning and pages) or a subject on one page (where it comes up, as links with context)
  let tip = null, tipTimer = 0;
  const tipBody = (s, r) => {
    const f = document.createDocumentFragment();
    f.append(el("b", "rb-tt", r ? `${s.t} in ${r.title}` : s.t));
    if (!r && s.m) f.append(el("p", "rb-tm", cut(s.m, 200)));
    const ul = el("ul", "rb-ctx");
    f.append(ul);
    const fill = () => { for (const q of r ? [r] : s.r) { const li = el("li"), a = el("a", "", q.title); a.href = route(q.to); li.append(a, el("span", "rb-n", ` ×${q.n}`)); for (const [slug, head, snip] of ((ctx[s.t] || {})[q.to] || []).slice(0, r ? 4 : s.r.length > 3 ? 1 : 2)) { const l = el("a", "rb-q"); l.href = route(q.to) + "?id=" + slug; const sn = el("span", "rb-sn"); sn.append(hl(snip, s.t)); l.append(el("span", "rb-h", head.replace(/^\d+(\.\d+)*\.?\s*/, "")), sn); li.append(l); } ul.append(li); } };
    ctx ? fill() : loadCtx().then(fill);
    return f;
  };
  const hideTip = now => { clearTimeout(tipTimer); if (tip?._pin && !now) return; tipTimer = setTimeout(() => { tip?.remove(); tip = null; }, now ? 0 : 400); };
  const showTip = (node, s, r, pin = false) => {
    clearTimeout(tipTimer);
    if (tip && tip._pin && !pin) return;
    if (tip && tip._k === s.t + (r ? r.to : "")) { if (pin) tip._pin = true; return; }
    tip?.remove();
    tip = el("div", "rb-tip"); tip._k = s.t + (r ? r.to : ""); tip._pin = pin;
    tip.append(tipBody(s, r));
    tip.addEventListener("pointerenter", () => clearTimeout(tipTimer)); tip.addEventListener("pointerleave", () => hideTip());
    document.body.append(tip);
    for (let q; tip.getBoundingClientRect().height > innerHeight - 24 && (q = [...tip.querySelectorAll(".rb-q")].pop()); ) q.remove();
    const a = node.getBoundingClientRect(), t = tip.getBoundingClientRect();
    const x = Math.max(8, Math.min(innerWidth - t.width - 8, a.left + a.width / 2 - t.width / 2));
    const below = a.bottom + 8 + t.height < innerHeight || a.top - 8 - t.height < 0;
    tip.style.left = x + scrollX + "px"; tip.style.top = Math.max(8, below ? a.bottom + 8 : a.top - t.height - 8) + scrollY + "px";
  };
  const tipOn = (node, s, r) => { node.addEventListener("pointerenter", () => showTip(node, s, r)); node.addEventListener("focus", () => showTip(node, s, r)); node.addEventListener("pointerleave", () => hideTip()); node.addEventListener("blur", () => hideTip()); };
  addEventListener("pointerdown", e => { if (tip && !tip.contains(e.target) && !e.target.closest?.(".rb-count, .rb-link")) hideTip(true); }); addEventListener("keydown", e => e.key === "Escape" && hideTip(true));
  addEventListener("hashchange", () => hideTip(true));
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };
  const sv = (tag, attrs, ...kids) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, v); e.append(...kids); return e; };
  const cut = (s, n) => (s.length > n ? s.slice(0, n - 1).trimEnd() + "…" : s);
  const route = to => "#/" + to.replace(/\.md$/, "");

    const map = (here, list, caption, W, open, toggle) => {
    const tall = W < 640, ROW = 32, PAD = 14, cutN = tall ? 22 : 30;
    const tw = (t, badge) => Math.max(54, t.length * 6.6 + 18 + (badge ? 22 : 0));
    const title = cut(here, tall ? 22 : 28), subs = list.map((s, i) => ({ ...s, more: Math.max(0, s.r.length - 2), pages: s.r.slice(0, open.has(i) ? 2 : 6).map(r => ({ r, t: cut(r.title, cutN) })) }));
    const wC = tw(title) + 8, wS = Math.max(...subs.map(s => tw(s.t, s.more))), wP = Math.max(60, ...subs.flatMap(s => s.pages.map(p => tw(p.t, 1))));
    const leaves = subs.reduce((t, s) => t + Math.max(1, s.pages.length), 0);
    const gap = tall ? 0 : Math.max(36, Math.min(150, (W - 2 * PAD - wC - wS - wP - 16) / 2));
    const H = tall ? PAD * 2 + ROW * (1 + subs.length + subs.reduce((t, s) => t + s.pages.length, 0)) : PAD * 2 + ROW * leaves;
    const svg = sv("svg", { viewBox: `0 0 ${W} ${H}`, class: "rb-map", role: "img", "aria-label": `Mind map: ${subs.length} subjects of this page and where they are discussed`, style: `height:${H}px` });
    const box = (x, y, text, cls, w, extra = {}, badge = "", onBadge = null, bcls = "rb-more") => {
      const h = cls === "c" ? 40 : 28, bw = badge ? badge.length * 6.6 + 12 : 0;
      const g = sv("g", { class: "rb-n rb-" + cls, transform: `translate(${x},${y - h / 2})`, ...extra }, sv("rect", { width: w, height: h, rx: 3 }), sv("text", { x: (w - (badge ? 8 : 0)) / 2, y: h / 2 + 4, "text-anchor": "middle" }, text));
      if (badge) {
        const b = sv("g", { class: "rb-badge" + (onBadge ? " " + bcls : ""), transform: `translate(${w - bw / 2},${h / 2 - 9})` }, sv("rect", { width: bw, height: 18, rx: 9 }), sv("text", { x: bw / 2, y: 13, "text-anchor": "middle" }, badge));
        if (onBadge) { b.setAttribute("role", "button"); b.setAttribute("tabindex", 0); b.append(sv("title", {}, bcls === "rb-more" ? "Fold or unfold the other pages" : "Show where it comes up (click to keep open)")); b.addEventListener("click", e => { e.preventDefault(); e.stopPropagation(); onBadge(); }); b.addEventListener("keydown", e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onBadge(); } }); }
        g.append(b);
      }
      return { g, w, h };
    };
    const edge = (x1, y1, x2, y2) => tall ? `M${x1},${y1} V${y2} H${x2}` : `M${x1},${y1} C${(x1 + x2) / 2},${y1} ${(x1 + x2) / 2},${y2} ${x2},${y2}`;
    const edges = sv("g", { class: "rb-edges" }), nodes = sv("g");
    svg.append(edges, nodes);
    const xC = PAD, xS = tall ? PAD + 22 : PAD + wC + gap, xP = tall ? xS + 22 : xS + wS + gap;
    let row = 0;
    const placed = subs.map(s => {
      if (tall) { const sy = PAD + ROW * (++row + 0.5); const ps = s.pages.map(p => ({ ...p, y: PAD + ROW * (++row + 0.5) })); return { s, sy, ps }; }
      const k = Math.max(1, s.pages.length), ps = s.pages.map((p, j) => ({ ...p, y: PAD + ROW * (row + j + 0.5) }));
      const sy = PAD + ROW * (row + k / 2); row += k; return { s, sy, ps };
    });
    const cy = tall ? PAD + ROW * 0.5 : placed.reduce((t, q) => t + q.sy, 0) / placed.length;
    list.forEach((_, i) => {
      const { s, sy, ps } = placed[i], col = PAL[i % PAL.length];
      const branch = sv("g", { class: "rb-branch", style: `--c:${col}` });
      edges.append(branch);
      branch.append(sv("path", { d: tall ? edge(xC + 14, cy + 20, xS, sy) : edge(xC + wC, cy, xS, sy) }));
      const sub = box(xS, sy, s.t, "s", tall ? tw(s.t, s.more) : wS, { tabindex: 0, role: "button" }, s.more ? (open.has(i) ? `+${s.more}` : "−") : "", s.more ? () => toggle(i) : null);
      sub.g.style.setProperty("--c", col);
      const show = () => { svg.querySelectorAll(".rb-branch,.rb-n").forEach(x => x.classList.remove("on")); branch.classList.add("on"); sub.g.classList.add("on"); describe(caption, s); };
      sub.g.addEventListener("pointerenter", show); sub.g.addEventListener("focus", show); tipOn(sub.g, s);
      nodes.append(sub.g);
      ps.forEach(p => {
        branch.append(sv("path", { d: tall ? edge(xS + 14, sy + 14, xP, p.y) : edge(xS + wS, sy, xP, p.y) }));
        let link;
        const pg = box(xP, p.y, p.t, "p", tall ? tw(p.t, 1) : wP, {}, String(p.r.n), () => showTip(link, s, p.r, true), "rb-count");
        link = sv("a", { href: route(p.r.to), class: "rb-link" }, pg.g);
        link.addEventListener("click", e => { e.preventDefault(); showTip(link, s, p.r, true); });
        link.style.setProperty("--c", col);
        link.addEventListener("pointerenter", show); tipOn(link, s, p.r);
        nodes.append(link);
      });
    });
    nodes.append(box(xC, cy, title, "c", wC).g);
    return svg;
  };

  // the original mind map: the page in the middle, its subjects around it, the two pages that discuss each one most beyond
  const radial = (here, list, caption, W) => {
    const H = Math.round(Math.max(380, Math.min(W * 0.62, innerHeight * 0.85))), cx = W / 2, cy = H / 2, n = list.length, small = W < 560;
    const tw = (t, badge) => Math.max(54, t.length * 6.6 + 18 + (badge ? 22 : 0));
    const svg = sv("svg", { viewBox: `0 0 ${W} ${H}`, class: "rb-map", role: "img", "aria-label": `Mind map: ${n} subjects of this page and where they are discussed`, style: `height:${H}px` });
    const edges = sv("g", { class: "rb-edges" }), nodes = sv("g");
    svg.append(edges, nodes);
    const box = (x, y, text, cls, badge = "") => {
      const h = cls === "c" ? 40 : 28, w = tw(text, badge), bw = badge.length * 6.6 + 12;
      x = Math.max(w / 2 + 4, Math.min(W - w / 2 - 6 - bw / 2, x)); y = Math.max(h / 2 + 4, Math.min(H - h / 2 - 4, y));
      const g = sv("g", { class: "rb-n rb-" + cls, transform: `translate(${x - w / 2},${y - h / 2})` }, sv("rect", { width: w, height: h, rx: 3 }), sv("text", { x: (w - (badge ? 8 : 0)) / 2, y: h / 2 + 4, "text-anchor": "middle" }, text));
      if (badge) g.append(sv("g", { class: "rb-badge", transform: `translate(${w - bw / 2},${h / 2 - 9})` }, sv("rect", { width: bw, height: 18, rx: 9 }), sv("text", { x: bw / 2, y: 13, "text-anchor": "middle" }, badge)));
      return { g, x, y };
    };
    const c = box(cx, cy, cut(here, small ? 18 : 26), "c");
    list.forEach((s, i) => {
      const a = -Math.PI / 2 + (i / n) * 2 * Math.PI, col = PAL[i % PAL.length], dx = Math.cos(a), dy = Math.sin(a);
      const branch = sv("g", { class: "rb-branch", style: `--c:${col}` });
      edges.append(branch);
      const sub = box(cx + dx * W * 0.24, cy + dy * H * 0.28, s.t, "s");
      sub.g.style.setProperty("--c", col); sub.g.setAttribute("tabindex", 0); sub.g.setAttribute("role", "button");
      branch.append(sv("path", { d: `M${cx},${cy} Q${(cx + sub.x) / 2},${(cy + sub.y) / 2 - 10} ${sub.x},${sub.y}` }));
      const show = () => { svg.querySelectorAll(".rb-branch,.rb-n").forEach(x => x.classList.remove("on")); branch.classList.add("on"); sub.g.classList.add("on"); describe(caption, s); };
      sub.g.addEventListener("pointerenter", show); sub.g.addEventListener("focus", show); tipOn(sub.g, s);
      nodes.append(sub.g);
      s.r.slice(0, 2).forEach((r, j) => {
        const side = j ? 1 : -1, t = cut(r.title, small ? 18 : 26), pw = tw(t, 1), sw = tw(s.t), vertical = Math.abs(dy) > 0.6;
        const p = vertical ? box(sub.x + side * (pw / 2 + 6), sub.y + Math.sign(dy) * 62, t, "p", String(r.n)) : box(sub.x + Math.sign(dx) * (sw / 2 + pw / 2 + 24), sub.y + side * 24, t, "p", String(r.n));
        branch.append(sv("path", { d: `M${sub.x},${sub.y} L${p.x},${p.y}` }));
        const link = sv("a", { href: route(r.to), class: "rb-link" }, p.g);
        link.style.setProperty("--c", col);
        link.addEventListener("pointerenter", show); tipOn(link, s, r);
        link.addEventListener("click", e => { e.preventDefault(); showTip(link, s, r, true); });
        nodes.append(link);
      });
    });
    nodes.append(c.g);
    return svg;
  };

  const chapNo = to => { const m = /(?:^|\/)(\d+)([a-z]?)-/.exec(to); return m ? +m[1] + (m[2] ? (m[2].charCodeAt(0) - 96) / 10 : 0) : null; };
  const chapters = (here, file, list, caption, W) => {
    const PAD = 14, LAB = Math.min(170, W * 0.3), ROW = 40, top = 30, H = top + PAD + list.length * ROW + 8, MAXC = 52;
    const x = n => LAB + PAD + (n / MAXC) * (W - LAB - 2 * PAD - 30), extra = W - PAD - 12;
    const svg = sv("svg", { viewBox: `0 0 ${W} ${H}`, class: "rb-map rb-chap", role: "img", "aria-label": "Subjects against chapters: where each subject is discussed", style: `height:${H}px` });
    for (let n = 0; n <= MAXC; n += 10) svg.append(sv("line", { class: "rb-grid", x1: x(n), x2: x(n), y1: top - 6, y2: H - 4 }), sv("text", { class: "rb-tick", x: x(n), y: 14, "text-anchor": "middle" }, n));
    svg.append(sv("text", { class: "rb-tick", x: extra, y: 14, "text-anchor": "end" }, "extra"));
    const me = chapNo(file);
    if (me != null) svg.append(sv("line", { class: "rb-here", x1: x(me), x2: x(me), y1: top - 6, y2: H - 4 }), sv("text", { class: "rb-tick rb-hl", x: x(me), y: 26, "text-anchor": "middle" }, "you are here"));
    list.forEach((s, i) => {
      const y = top + PAD + i * ROW + ROW / 2 - 8, col = PAL[i % PAL.length], row = sv("g", { class: "rb-branch", style: `--c:${col}` });
      const dots = s.r.map(r => ({ r, n: chapNo(r.to) })), xs = dots.map(d => (d.n == null ? extra : x(d.n)));
      if (xs.length > 1) row.append(sv("line", { class: "rb-span", x1: Math.min(...xs), x2: Math.max(...xs), y1: y, y2: y }));
      const lab = sv("text", { class: "rb-rowlab", x: PAD, y: y + 4 }, cut(s.t, Math.floor(LAB / 6.6)));
      const show = () => { svg.querySelectorAll(".rb-branch").forEach(g => g.classList.remove("on")); row.classList.add("on"); describe(caption, s); };
      row.append(lab); row.addEventListener("pointerenter", show); tipOn(lab, s);
      dots.forEach((d, j) => {
        const r = 5 + Math.min(8, Math.sqrt(d.r.n)), a = sv("a", { href: route(d.r.to), class: "rb-link" }, sv("circle", { class: "rb-dot", cx: xs[j], cy: y, r }), sv("title", {}, `${d.r.title} ×${d.r.n}`));
        tipOn(a, s, d.r); a.addEventListener("click", e => { e.preventDefault(); showTip(a, s, d.r, true); }); a.append(sv("text", { class: "rb-dl", x: xs[j], y: y + r + 11, "text-anchor": "middle" }, d.n == null ? "" : String(Math.floor(d.n))));
        row.append(a);
      });
      svg.append(row);
    });
    return svg;
  };

  const decorate = vm => {
    const sec = document.querySelector(".markdown-section");
    if (!sec || !data) return;
    sec.querySelector(".rabbit")?.remove();
    document.querySelector(".hubnav-rb")?.remove();
    const file = (vm.route && vm.route.file) || "";
    const list = listFor(file) .length ? listFor(file) : listFor(file.replace(/\/[^/]+\.md$/, ".md"));
    if (!list || !list.length) return;
    const h1 = sec.querySelector("h1");
    const here = h1 ? (h1.textContent || "").replace(/^\s*\d+[a-z]?\s*[—:-]\s*/, "").split(":")[0].trim() : "this page";
    const box = el("aside", "rabbit");
    const head = el("div", "rb-head");
    const mapBtn = el("button", "rb-tab", "Paths"), radBtn = el("button", "rb-tab", "Overview"), chapBtn = el("button", "rb-tab", "By chapter"), listBtn = el("button", "rb-tab", "List");
    mapBtn.title = "Columns: this page, its subjects, then the pages that discuss each one (fold or unfold the extra pages)"; radBtn.title = "This page in the middle, its subjects around it, the two best pages for each"; chapBtn.title = "The same subjects laid along the chapter numbers: where in the story each one appears"; listBtn.title = "Plain text, one subject per line";
    mapBtn.type = radBtn.type = chapBtn.type = listBtn.type = "button";
    head.append(el("h4", "", "🐰 Down the rabbit hole"), el("span", "rb-lead", "The subjects this page touches, and where each is discussed most."), el("span", "rb-tabs", ""));
    head.lastChild.append(radBtn, mapBtn, chapBtn, listBtn);
    const caption = el("p", "rb-cap", "Hover a subject for its meaning, click a page to go there.");
    const body = el("div", "rb-body");
    let mode = "map";
    const width = () => Math.max(300, Math.round(body.clientWidth || 800));
    const opened = new Set() /* subjects folded back to two pages */, toggle = i => { opened.has(i) ? opened.delete(i) : opened.add(i); drawMap(); };
    const drawMap = () => { mode = "map"; body.replaceChildren(map(here, list, caption, width(), opened, toggle), caption); };
    const drawRad = () => { mode = "rad"; body.replaceChildren(radial(here, list, caption, width()), caption); };
    const drawChap = () => { mode = "chap"; body.replaceChildren(chapters(here, file, list, caption, width()), caption); };
    const drawList = () => {
      const ul = el("ul", "rb-list");
      for (const s of list) {
        const li = el("li"), tb = el("b", "", s.t); tipOn(tb, s); li.append(tb, el("span", "rb-n", ` · ${s.n}×`));
        if (s.m) li.append(el("span", "rb-m", " " + cut(s.m, 150)));
        const links = el("span", "rb-links");
        for (const r of s.r) { const a = el("a", "", `${r.title} ×${r.n}`); a.href = route(r.to); tipOn(a, s, r); links.append(a); }
        li.append(links); ul.append(li);
      }
      body.replaceChildren(ul);
    };
    const tab = (b, f) => () => { for (const t of [mapBtn, radBtn, chapBtn, listBtn]) t.classList.toggle("on", t === b); mode = b === listBtn ? "list" : mode; f(); };
    mapBtn.onclick = tab(mapBtn, drawMap); radBtn.onclick = tab(radBtn, drawRad); chapBtn.onclick = tab(chapBtn, drawChap); listBtn.onclick = tab(listBtn, drawList);
    let lastW = 0;
    new ResizeObserver(() => { const w = width(); if (Math.abs(w - lastW) < 24 || !box.isConnected) return; lastW = w; radBtn.hidden = w < 560; if (w < 560 && mode === "rad") { mapBtn.click(); return; } if (mode === "map") drawMap(); else if (mode === "rad") drawRad(); else if (mode === "chap") drawChap(); }).observe(body);
    const rnd = el("button", "rb-random", "🐰 Surprise me"); rnd.type = "button";
    rnd.onclick = () => { const keys = Object.keys(data.byPage); location.hash = "#/" + keys[Math.floor(Math.random() * keys.length)].replace(/\.md$/, ""); };
    box.append(head, body, rnd);
    sec.append(box);
    const nav = document.querySelector(".hubnav");
    if (nav) {
      const b = el("button", "hubnav-rb", "🐰"); b.type = "button"; b.title = "Down the rabbit hole: the subjects of this page and where they lead";
      b.onclick = () => { box.scrollIntoView({ behavior: "smooth", block: "start" }); box.classList.remove("rb-flash"); void box.offsetWidth; box.classList.add("rb-flash"); };
      nav.append(b);
    }
    radBtn.hidden = width() < 560;
    (radBtn.hidden ? mapBtn : radBtn).click();
  };
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat((hook, vm) => hook.doneEach(() => setTimeout(() => load().then(() => decorate(vm)), 500)));
})();
